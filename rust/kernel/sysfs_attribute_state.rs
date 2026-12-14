// SPDX-License-Identifier: GPL-2.0-only

//! Native sysfs attribute creation, callback, and removal state.
//!
//! Rust owns regular and binary attribute admission, callback table
//! selection, show and store length handling, ownership transfer, batch
//! rollback, group lookup, mode changes, active protection, self removal, and
//! final reference release. C retains the kobject and kernfs layouts,
//! operation tables, RCU and lock assertions, callback ABI, kernfs and
//! kobject primitives, diagnostics, and the complete fallback.

#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Attribute = bindings::attribute;
type BinAttribute = bindings::bin_attribute;
type KernfsNode = bindings::kernfs_node;
type KernfsOpenFile = bindings::kernfs_open_file;
type Kobject = bindings::kobject;
type SequenceFile = bindings::seq_file;
type Ssize = isize;
type SysfsOps = bindings::sysfs_ops;

const PAGE_SIZE: usize = bindings::PAGE_SIZE;

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[repr(u32)]
enum Stage {
    FileAdd = 0,
    BinAdd = 1,
    CreateFile = 2,
    CreateFiles = 3,
    AddToGroup = 4,
    Chmod = 5,
    BreakProtection = 6,
    UnbreakProtection = 7,
    RemoveFile = 8,
    RemoveSelf = 9,
    RemoveFiles = 10,
    RemoveFromGroup = 11,
    CreateBin = 12,
    RemoveBin = 13,
    SequenceShow = 14,
    Read = 15,
    Write = 16,
    BinRead = 17,
    BinWrite = 18,
    #[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
    Concurrent = 19,
}

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[inline]
fn inject_failure(_stage: Stage) -> bool {
    #[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
    if FAIL_STAGE
        .compare_exchange(_stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    false
}

const fn errno(code: u32) -> c_int {
    -(code as c_int)
}

unsafe fn file_kobject(kn: *mut KernfsNode) -> *mut Kobject {
    // SAFETY: The caller holds an active reference to the kernfs node.
    unsafe { bindings::rust_helper_sysfs_file_kobj(kn) }
}

unsafe fn file_ops(kn: *mut KernfsNode) -> *const SysfsOps {
    // SAFETY: The caller holds an active reference to the kernfs node.
    let kobj = unsafe { file_kobject(kn) };
    // SAFETY: The active reference makes the kobject and lock class stable.
    unsafe { bindings::rust_helper_sysfs_lockdep_assert_held(kn) };
    // SAFETY: The active reference keeps the kobject type and operations live.
    unsafe { bindings::rust_helper_sysfs_kobject_ops(kobj) }
}

#[no_mangle]
unsafe extern "C" fn rust_sysfs_kf_seq_show(sf: *mut SequenceFile, _v: *mut c_void) -> c_int {
    record(Stage::SequenceShow);
    // SAFETY: kernfs initializes seq_file.private with its open file.
    let of = unsafe { (*sf).private.cast::<KernfsOpenFile>() };
    // SAFETY: The open file stays live for the complete callback.
    let kn = unsafe { (*of).kn };
    // SAFETY: kernfs invokes a seq callback with an active node reference.
    let ops = unsafe { file_ops(kn) };
    if ops.is_null() {
        // SAFETY: The diagnostic does not access callback state.
        unsafe { bindings::rust_helper_sysfs_warn_missing_show() };
        return errno(bindings::EINVAL);
    }
    // SAFETY: The selected operations belong to the live kobject type.
    if !unsafe { bindings::rust_helper_sysfs_ops_has_show(ops) } {
        // SAFETY: The diagnostic does not access callback state.
        unsafe { bindings::rust_helper_sysfs_warn_missing_show() };
        return errno(bindings::EINVAL);
    }

    let mut buf = ptr::null_mut();
    // SAFETY: The buffer output pointer is writable and the seq state is live.
    let count = unsafe { bindings::rust_helper_sysfs_seq_get_buf(sf, &mut buf) };
    if count < PAGE_SIZE as isize {
        // SAFETY: The seq state is live and a negative count cancels the buffer.
        unsafe { bindings::rust_helper_sysfs_seq_commit(sf, -1) };
        return 0;
    }
    // SAFETY: seq_get_buf returned a buffer of at least PAGE_SIZE bytes.
    unsafe { ptr::write_bytes(buf, 0, PAGE_SIZE) };

    // SAFETY: The active node owns its private attribute and the kobject.
    let kobj = unsafe { file_kobject(kn) };
    // SAFETY: The open file stays live and the callback receives a full page.
    let mut count = unsafe { bindings::rust_helper_sysfs_ops_show(ops, kobj, (*kn).priv_, buf) };
    if count < 0 {
        return count as c_int;
    }
    if count >= PAGE_SIZE as isize {
        // SAFETY: The helper only emits the original diagnostic.
        unsafe { bindings::rust_helper_sysfs_warn_bad_show_count(count, ops) };
        count = PAGE_SIZE as isize - 1;
    }
    // SAFETY: The seq state remains live and count is bounded by the buffer.
    unsafe { bindings::rust_helper_sysfs_seq_commit(sf, count) };
    0
}

#[no_mangle]
unsafe extern "C" fn rust_sysfs_kf_bin_read(
    of: *mut KernfsOpenFile,
    buf: *mut c_char,
    count: usize,
    pos: bindings::loff_t,
) -> Ssize {
    record(Stage::BinRead);
    if count == 0 {
        return 0;
    }
    // SAFETY: The open file stays live for the callback.
    let kn = unsafe { (*of).kn };
    // SAFETY: The node private field points to the registered bin attribute.
    let battr = unsafe { (*kn).priv_.cast::<BinAttribute>() };
    // SAFETY: The opened file owns a live inode during the callback.
    let size = unsafe { bindings::rust_helper_sysfs_file_size(of) };
    let mut count = count;
    if size != 0 {
        if pos >= size {
            return 0;
        }
        let available = (size - pos) as usize;
        if count > available {
            count = available;
        }
    }
    // SAFETY: The node private field points to the registered bin attribute.
    if !unsafe { bindings::rust_helper_sysfs_bin_has_read(battr) } {
        return errno(bindings::EIO) as Ssize;
    }
    // SAFETY: The bounded buffer and live callback state belong to this read.
    unsafe { bindings::rust_helper_sysfs_bin_read(of, buf, count, pos) }
}

#[no_mangle]
unsafe extern "C" fn rust_sysfs_kf_read(
    of: *mut KernfsOpenFile,
    buf: *mut c_char,
    count: usize,
    pos: bindings::loff_t,
) -> Ssize {
    record(Stage::Read);
    // SAFETY: The open file stays live for the callback.
    let kn = unsafe { (*of).kn };
    // SAFETY: kernfs invokes a read callback with an active node reference.
    let ops = unsafe { file_ops(kn) };
    if ops.is_null() {
        // SAFETY: The diagnostics do not access callback state.
        unsafe {
            bindings::rust_helper_sysfs_warn_bad_read_buffer();
        }
        return 0;
    }
    // SAFETY: The selected operations belong to the live kobject type.
    if !unsafe { bindings::rust_helper_sysfs_ops_has_show(ops) } {
        return errno(bindings::EINVAL) as Ssize;
    }
    // SAFETY: The prealloc buffer pointer is read-only for this comparison.
    let prealloc = unsafe { bindings::rust_helper_sysfs_prealloc_buf(of) };
    if buf != prealloc {
        // SAFETY: The diagnostic reports the original buffer contract warning.
        unsafe { bindings::rust_helper_sysfs_warn_bad_read_buffer() };
        return 0;
    }
    // SAFETY: The active node owns its private attribute and the kobject.
    let kobj = unsafe { file_kobject(kn) };
    // SAFETY: The open file holds the preallocated page required by the show ABI.
    let mut len = unsafe { bindings::rust_helper_sysfs_ops_show(ops, kobj, (*kn).priv_, buf) };
    if len < 0 {
        return len;
    }
    if len >= PAGE_SIZE as isize {
        // SAFETY: The helper only emits the original diagnostic.
        unsafe { bindings::rust_helper_sysfs_warn_bad_read_count(len as usize, ops) };
        len = PAGE_SIZE as isize - 1;
    }
    if pos > 0 {
        if (len as bindings::loff_t) <= pos {
            return 0;
        }
        let offset = pos as usize;
        let remaining = len as usize - offset;
        // SAFETY: The source and destination are in the preallocated page and
        // ptr::copy permits the overlap used by the original memmove.
        unsafe { ptr::copy(buf.add(offset), buf, remaining) };
        len = remaining as isize;
    }
    core::cmp::min(count, len as usize) as Ssize
}

#[no_mangle]
unsafe extern "C" fn rust_sysfs_kf_write(
    of: *mut KernfsOpenFile,
    buf: *mut c_char,
    count: usize,
    _pos: bindings::loff_t,
) -> Ssize {
    record(Stage::Write);
    if count == 0 {
        return 0;
    }
    // SAFETY: The open file stays live for the callback.
    let kn = unsafe { (*of).kn };
    // SAFETY: kernfs invokes a write callback with an active node reference.
    let ops = unsafe { file_ops(kn) };
    if ops.is_null() {
        return errno(bindings::EINVAL) as Ssize;
    }
    // SAFETY: The selected operations belong to the live kobject type.
    if !unsafe { bindings::rust_helper_sysfs_ops_has_store(ops) } {
        return errno(bindings::EINVAL) as Ssize;
    }
    // SAFETY: The active node owns its private attribute and the kobject.
    let kobj = unsafe { file_kobject(kn) };
    // SAFETY: The buffer and count describe the complete kernfs write.
    unsafe { bindings::rust_helper_sysfs_ops_store(ops, kobj, (*kn).priv_, buf, count) }
}

#[no_mangle]
unsafe extern "C" fn rust_sysfs_kf_bin_write(
    of: *mut KernfsOpenFile,
    buf: *mut c_char,
    count: usize,
    pos: bindings::loff_t,
) -> Ssize {
    record(Stage::BinWrite);
    // SAFETY: The open file stays live for the callback.
    let kn = unsafe { (*of).kn };
    // SAFETY: The node private field points to the registered bin attribute.
    let battr = unsafe { (*kn).priv_.cast::<BinAttribute>() };
    // SAFETY: The opened file owns a live inode during the callback.
    let size = unsafe { bindings::rust_helper_sysfs_file_size(of) };
    let mut count = count;
    if size != 0 {
        if size <= pos {
            return errno(bindings::EFBIG) as Ssize;
        }
        let available = (size - pos) as usize;
        if count > available {
            count = available;
        }
    }
    if count == 0 {
        return 0;
    }
    // SAFETY: The node private field points to the registered bin attribute.
    if !unsafe { bindings::rust_helper_sysfs_bin_has_write(battr) } {
        return errno(bindings::EIO) as Ssize;
    }
    // SAFETY: The bounded buffer and live callback state belong to this write.
    unsafe { bindings::rust_helper_sysfs_bin_write(of, buf, count, pos) }
}

unsafe fn add_file(
    parent: *mut KernfsNode,
    attr: *const Attribute,
    mode: bindings::umode_t,
    uid: bindings::kuid_t,
    gid: bindings::kgid_t,
    ns: *const bindings::ns_common,
) -> c_int {
    record(Stage::FileAdd);
    if inject_failure(Stage::FileAdd) {
        return errno(bindings::ENOMEM);
    }
    // SAFETY: The parent private field points to the registered kobject.
    let kobj = unsafe { (*parent).priv_.cast::<Kobject>() };
    // SAFETY: The caller holds the parent kobject registration reference.
    let sysfs_ops = unsafe { bindings::rust_helper_sysfs_kobject_ops(kobj) };
    if sysfs_ops.is_null() {
        // SAFETY: The helper emits the original missing-operation diagnostic.
        unsafe { bindings::rust_helper_sysfs_warn_missing_ops(kobj) };
        return errno(bindings::EINVAL);
    }
    // SAFETY: The selected operations belong to the registered kobject type.
    let has_show = unsafe { bindings::rust_helper_sysfs_ops_has_show(sysfs_ops) };
    // SAFETY: The selected operations belong to the registered kobject type.
    let has_store = unsafe { bindings::rust_helper_sysfs_ops_has_store(sysfs_ops) };
    // SAFETY: The helper selects one immutable operation table.
    let ops = unsafe { bindings::rust_helper_sysfs_select_file_ops(mode, has_show, has_store) };
    // SAFETY: The attribute remains live for the registered file lifetime.
    let key = unsafe { bindings::rust_helper_sysfs_attribute_lock_key(attr) };
    // SAFETY: All pointers remain valid and ownership was supplied by the caller.
    let kn = unsafe {
        bindings::__kernfs_create_file(
            parent,
            bindings::rust_helper_sysfs_attr_name(attr),
            mode & 0o777,
            uid,
            gid,
            PAGE_SIZE as bindings::loff_t,
            ops,
            attr.cast_mut().cast(),
            ns,
            key,
        )
    };
    // SAFETY: The helper preserves the create-file error-pointer contract.
    if !unsafe { bindings::rust_helper_sysfs_is_error(kn.cast()) } {
        return 0;
    }
    // SAFETY: The helper preserves the create-file error-pointer contract.
    let error = unsafe { bindings::rust_helper_sysfs_ptr_error(kn.cast()) } as c_int;
    if error == errno(bindings::EEXIST) {
        // SAFETY: The original diagnostic applies to duplicate attributes.
        unsafe { bindings::rust_helper_sysfs_warn_duplicate(parent, attr) };
    }
    error
}

unsafe fn add_bin_file(
    parent: *mut KernfsNode,
    battr: *const BinAttribute,
    mode: bindings::umode_t,
    size: usize,
    uid: bindings::kuid_t,
    gid: bindings::kgid_t,
    ns: *const bindings::ns_common,
) -> c_int {
    record(Stage::BinAdd);
    if inject_failure(Stage::BinAdd) {
        return errno(bindings::ENOMEM);
    }
    // SAFETY: The bin attribute remains live for the registered file lifetime.
    let has_read = unsafe { bindings::rust_helper_sysfs_bin_has_read(battr) };
    // SAFETY: The bin attribute remains live for the registered file lifetime.
    let has_write = unsafe { bindings::rust_helper_sysfs_bin_has_write(battr) };
    // SAFETY: The bin attribute remains live for the registered file lifetime.
    let has_mmap = unsafe { bindings::rust_helper_sysfs_bin_has_mmap(battr) };
    // SAFETY: The helper selects one immutable operation table.
    let ops = unsafe { bindings::rust_helper_sysfs_select_bin_ops(has_read, has_write, has_mmap) };
    // SAFETY: The bin attribute remains live for the registered file lifetime.
    let attr = unsafe { ptr::addr_of!((*battr).attr) };
    // SAFETY: The attribute remains live for the registered file lifetime.
    let key = unsafe { bindings::rust_helper_sysfs_attribute_lock_key(attr) };
    // SAFETY: All pointers remain valid and ownership was supplied by the caller.
    let kn = unsafe {
        bindings::__kernfs_create_file(
            parent,
            bindings::rust_helper_sysfs_bin_name(battr),
            mode & 0o777,
            uid,
            gid,
            size as bindings::loff_t,
            ops,
            battr.cast_mut().cast(),
            ns,
            key,
        )
    };
    // SAFETY: The helper preserves the create-file error-pointer contract.
    if !unsafe { bindings::rust_helper_sysfs_is_error(kn.cast()) } {
        return 0;
    }
    // SAFETY: The helper preserves the create-file error-pointer contract.
    let error = unsafe { bindings::rust_helper_sysfs_ptr_error(kn.cast()) } as c_int;
    if error == errno(bindings::EEXIST) {
        // SAFETY: The original diagnostic applies to duplicate attributes.
        unsafe { bindings::rust_helper_sysfs_warn_duplicate(parent, attr) };
    }
    error
}

unsafe fn attribute_name(attr: *const Attribute) -> *const c_char {
    // SAFETY: Attribute storage is live for the complete operation.
    unsafe { bindings::rust_helper_sysfs_attr_name(attr) }
}

unsafe fn bin_attribute_name(attr: *const BinAttribute) -> *const c_char {
    // SAFETY: Attribute storage is live for the complete operation.
    unsafe { bindings::rust_helper_sysfs_bin_name(attr) }
}

#[no_mangle]
unsafe extern "C" fn sysfs_add_file_mode_ns(
    parent: *mut KernfsNode,
    attr: *const Attribute,
    mode: bindings::umode_t,
    uid: bindings::kuid_t,
    gid: bindings::kgid_t,
    ns: *const bindings::ns_common,
) -> c_int {
    // SAFETY: The internal caller supplies one live parent and attribute.
    unsafe { add_file(parent, attr, mode, uid, gid, ns) }
}

#[no_mangle]
unsafe extern "C" fn sysfs_add_bin_file_mode_ns(
    parent: *mut KernfsNode,
    battr: *const BinAttribute,
    mode: bindings::umode_t,
    size: usize,
    uid: bindings::kuid_t,
    gid: bindings::kgid_t,
    ns: *const bindings::ns_common,
) -> c_int {
    // SAFETY: The internal caller supplies one live parent and bin attribute.
    unsafe { add_bin_file(parent, battr, mode, size, uid, gid, ns) }
}

unsafe fn group_parent(kobj: *mut Kobject, group: *const c_char) -> *mut KernfsNode {
    // SAFETY: The caller holds a kobject reference and a registered sysfs node.
    let root = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    if !group.is_null() {
        // SAFETY: The root and group name remain valid for the lookup.
        return unsafe { bindings::kernfs_find_and_get_ns(root, group, ptr::null()) };
    }
    // SAFETY: The caller holds the kobject reference and the root can be null
    // only for an unregistered object, which kernfs_get accepts.
    unsafe { bindings::kernfs_get(root) };
    root
}

#[no_mangle]
unsafe extern "C" fn sysfs_create_file_ns(
    kobj: *mut Kobject,
    attr: *const Attribute,
    ns: *const bindings::ns_common,
) -> c_int {
    record(Stage::CreateFile);
    if inject_failure(Stage::CreateFile) {
        return errno(bindings::ENOMEM);
    }
    if kobj.is_null() || attr.is_null() {
        // SAFETY: The helper emits the original validation diagnostic.
        unsafe { bindings::rust_helper_sysfs_warn_invalid_create(kobj, attr) };
        return errno(bindings::EINVAL);
    }
    // SAFETY: The helper emits the original validation diagnostic.
    unsafe { bindings::rust_helper_sysfs_warn_invalid_create(kobj, attr) };
    // SAFETY: The valid kobject owns a registered sysfs node.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    if parent.is_null() {
        return errno(bindings::EINVAL);
    }
    let mut uid = MaybeUninit::uninit();
    let mut gid = MaybeUninit::uninit();
    // SAFETY: Both output pointers are writable and the kobject is registered.
    unsafe { bindings::rust_helper_sysfs_get_ownership(kobj, uid.as_mut_ptr(), gid.as_mut_ptr()) };
    // SAFETY: The attribute remains live for the complete operation.
    let mode = unsafe { bindings::rust_helper_sysfs_attr_mode(attr) };
    // SAFETY: All pointers are valid for the complete add operation.
    unsafe { add_file(parent, attr, mode, uid.assume_init(), gid.assume_init(), ns) }
}

#[no_mangle]
unsafe extern "C" fn sysfs_create_files(
    kobj: *mut Kobject,
    attrs: *const *const Attribute,
) -> c_int {
    record(Stage::CreateFiles);
    if inject_failure(Stage::CreateFiles) {
        return errno(bindings::ENOMEM);
    }
    let mut index = 0usize;
    let mut error = 0;
    // SAFETY: The caller supplies a NULL-terminated attribute list.
    while !unsafe { *attrs.add(index) }.is_null() && error == 0 {
        // SAFETY: The current attribute pointer was checked for non-null.
        let attr = unsafe { *attrs.add(index) };
        // SAFETY: The kobject and attribute list remain live for the operation.
        error = unsafe { sysfs_create_file_ns(kobj, attr, ptr::null()) };
        index += 1;
    }
    if error != 0 {
        while index > 0 {
            index -= 1;
            // SAFETY: The current attribute pointer belongs to the input list.
            let attr = unsafe { *attrs.add(index) };
            // SAFETY: Rollback removes exactly the entries created above.
            unsafe { sysfs_remove_file_ns(kobj, attr, ptr::null()) };
        }
    }
    error
}

#[no_mangle]
unsafe extern "C" fn sysfs_add_file_to_group(
    kobj: *mut Kobject,
    attr: *const Attribute,
    group: *const c_char,
) -> c_int {
    record(Stage::AddToGroup);
    if inject_failure(Stage::AddToGroup) {
        return errno(bindings::ENOMEM);
    }
    // SAFETY: The kobject and group name remain live for the lookup.
    let parent = unsafe { group_parent(kobj, group) };
    if parent.is_null() {
        return errno(bindings::ENOENT);
    }
    let mut uid = MaybeUninit::uninit();
    let mut gid = MaybeUninit::uninit();
    // SAFETY: Both output pointers are writable and the kobject is registered.
    unsafe { bindings::rust_helper_sysfs_get_ownership(kobj, uid.as_mut_ptr(), gid.as_mut_ptr()) };
    // SAFETY: The attribute remains live for the complete operation.
    let mode = unsafe { bindings::rust_helper_sysfs_attr_mode(attr) };
    // SAFETY: All pointers remain valid until the acquired parent is dropped.
    let error = unsafe {
        add_file(
            parent,
            attr,
            mode,
            uid.assume_init(),
            gid.assume_init(),
            ptr::null(),
        )
    };
    // SAFETY: The lookup acquired exactly one parent reference.
    unsafe { bindings::kernfs_put(parent) };
    error
}

#[no_mangle]
unsafe extern "C" fn sysfs_chmod_file(
    kobj: *mut Kobject,
    attr: *const Attribute,
    mode: bindings::umode_t,
) -> c_int {
    record(Stage::Chmod);
    // SAFETY: The caller holds the registered kobject reference.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    // SAFETY: The parent, name, and null namespace remain valid for lookup.
    let name = unsafe { attribute_name(attr) };
    // SAFETY: The registered parent owns the lookup domain.
    let kn = unsafe { bindings::kernfs_find_and_get_ns(parent, name, ptr::null()) };
    if kn.is_null() {
        return errno(bindings::ENOENT);
    }
    // SAFETY: The lookup acquired one node reference.
    let old_mode = unsafe { bindings::rust_helper_sysfs_node_mode(kn) };
    let new_mode = (mode & 0o7777) | (old_mode & !0o7777);
    // SAFETY: The node reference remains live and the new mode is complete.
    let error = unsafe { bindings::rust_helper_sysfs_set_node_mode(kn, new_mode) };
    // SAFETY: The lookup acquired exactly one node reference.
    unsafe { bindings::kernfs_put(kn) };
    error
}

#[no_mangle]
unsafe extern "C" fn sysfs_break_active_protection(
    kobj: *mut Kobject,
    attr: *const Attribute,
) -> *mut KernfsNode {
    record(Stage::BreakProtection);
    // SAFETY: The caller holds a kobject reference.
    unsafe { bindings::kobject_get(kobj) };
    // SAFETY: The acquired kobject reference keeps its sysfs node live.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    // SAFETY: The attribute name remains live for the lookup.
    let name = unsafe { attribute_name(attr) };
    // SAFETY: The registered parent owns the lookup domain.
    let kn = unsafe { bindings::kernfs_find_and_get_ns(parent, name, ptr::null()) };
    if !kn.is_null() {
        // SAFETY: The acquired node reference owns the active protection.
        unsafe { bindings::kernfs_break_active_protection(kn) };
    } else {
        // SAFETY: The temporary kobject reference is not transferred to a node.
        unsafe { bindings::kobject_put(kobj) };
    }
    kn
}

#[no_mangle]
unsafe extern "C" fn sysfs_unbreak_active_protection(kn: *mut KernfsNode) {
    record(Stage::UnbreakProtection);
    // SAFETY: The caller passes the node returned by break_active_protection.
    let kobj = unsafe { file_kobject(kn) };
    // SAFETY: The node still owns the active protection acquired above.
    unsafe { bindings::kernfs_unbreak_active_protection(kn) };
    // SAFETY: The paired break operation transferred one node and kobject
    // reference into this cleanup.
    unsafe {
        bindings::kernfs_put(kn);
        bindings::kobject_put(kobj);
    }
}

#[no_mangle]
unsafe extern "C" fn sysfs_remove_file_ns(
    kobj: *mut Kobject,
    attr: *const Attribute,
    ns: *const bindings::ns_common,
) {
    record(Stage::RemoveFile);
    // SAFETY: The caller holds the registered kobject reference.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    // SAFETY: The attribute name remains live for the removal.
    let name = unsafe { attribute_name(attr) };
    // SAFETY: The parent, name, and namespace describe one removal target.
    unsafe { bindings::kernfs_remove_by_name_ns(parent, name, ns) };
}

#[no_mangle]
unsafe extern "C" fn sysfs_remove_file_self(kobj: *mut Kobject, attr: *const Attribute) -> bool {
    record(Stage::RemoveSelf);
    // SAFETY: The caller holds the registered kobject reference.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    // SAFETY: The attribute name remains live for the lookup.
    let name = unsafe { attribute_name(attr) };
    // SAFETY: The registered parent owns the lookup domain.
    let kn = unsafe { bindings::kernfs_find_and_get_ns(parent, name, ptr::null()) };
    if kn.is_null() {
        // SAFETY: The helper emits the original missing-node warning.
        unsafe { bindings::rust_helper_sysfs_warn_missing_self() };
        return false;
    }
    // SAFETY: The lookup acquired the active node reference used by removal.
    let removed = unsafe { bindings::kernfs_remove_self(kn) };
    // SAFETY: The lookup acquired exactly one node reference.
    unsafe { bindings::kernfs_put(kn) };
    removed
}

#[no_mangle]
unsafe extern "C" fn sysfs_remove_files(kobj: *mut Kobject, attrs: *const *const Attribute) {
    record(Stage::RemoveFiles);
    let mut index = 0usize;
    // SAFETY: The caller supplies a NULL-terminated attribute list.
    while !unsafe { *attrs.add(index) }.is_null() {
        // SAFETY: The current attribute pointer was checked for non-null.
        let attr = unsafe { *attrs.add(index) };
        // SAFETY: The kobject and attribute list remain live for the operation.
        unsafe { sysfs_remove_file_ns(kobj, attr, ptr::null()) };
        index += 1;
    }
}

#[no_mangle]
unsafe extern "C" fn sysfs_remove_file_from_group(
    kobj: *mut Kobject,
    attr: *const Attribute,
    group: *const c_char,
) {
    record(Stage::RemoveFromGroup);
    // SAFETY: The kobject and group name remain live for the lookup.
    let parent = unsafe { group_parent(kobj, group) };
    if !parent.is_null() {
        // SAFETY: The attribute name remains live for the removal.
        let name = unsafe { attribute_name(attr) };
        // SAFETY: The parent and name describe one removal target.
        unsafe { bindings::kernfs_remove_by_name_ns(parent, name, ptr::null()) };
        // SAFETY: The lookup acquired exactly one parent reference.
        unsafe { bindings::kernfs_put(parent) };
    }
}

#[no_mangle]
unsafe extern "C" fn sysfs_create_bin_file(
    kobj: *mut Kobject,
    battr: *const BinAttribute,
) -> c_int {
    record(Stage::CreateBin);
    if inject_failure(Stage::CreateBin) {
        return errno(bindings::ENOMEM);
    }
    if kobj.is_null() || battr.is_null() {
        // SAFETY: The helper emits the original validation diagnostic.
        unsafe { bindings::rust_helper_sysfs_warn_invalid_bin(kobj, battr) };
        return errno(bindings::EINVAL);
    }
    // SAFETY: The helper emits the original validation diagnostic.
    unsafe { bindings::rust_helper_sysfs_warn_invalid_bin(kobj, battr) };
    // SAFETY: The valid kobject owns a registered sysfs node.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    if parent.is_null() {
        return errno(bindings::EINVAL);
    }
    let mut uid = MaybeUninit::uninit();
    let mut gid = MaybeUninit::uninit();
    // SAFETY: Both output pointers are writable and the kobject is registered.
    unsafe { bindings::rust_helper_sysfs_get_ownership(kobj, uid.as_mut_ptr(), gid.as_mut_ptr()) };
    // SAFETY: The bin attribute remains live for the complete operation.
    let mode = unsafe { bindings::rust_helper_sysfs_bin_mode(battr) };
    // SAFETY: The bin attribute remains live for the complete operation.
    let size = unsafe { bindings::rust_helper_sysfs_bin_size(battr) };
    // SAFETY: All pointers are valid for the complete add operation.
    unsafe {
        add_bin_file(
            parent,
            battr,
            mode,
            size,
            uid.assume_init(),
            gid.assume_init(),
            ptr::null(),
        )
    }
}

#[no_mangle]
unsafe extern "C" fn sysfs_remove_bin_file(kobj: *mut Kobject, battr: *const BinAttribute) {
    record(Stage::RemoveBin);
    // SAFETY: The caller holds the registered kobject reference.
    let parent = unsafe { bindings::rust_helper_sysfs_kobject_sd(kobj) };
    // SAFETY: The bin attribute name remains live for the removal.
    let name = unsafe { bin_attribute_name(battr) };
    // SAFETY: The parent and name describe one removal target.
    unsafe { bindings::kernfs_remove_by_name_ns(parent, name, ptr::null()) };
}

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_sysfs_attribute_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_sysfs_attribute_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_sysfs_attribute_test_fail_next(stage: u32) {
    FAIL_STAGE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_sysfs_attribute_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_sysfs_attribute_test_observe_concurrent() {
    record(Stage::Concurrent);
}
