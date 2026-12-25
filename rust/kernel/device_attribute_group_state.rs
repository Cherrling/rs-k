// SPDX-License-Identifier: GPL-2.0-only

//! Native device attribute-group creation, visibility, and removal state.
//!
//! Rust owns group visibility callback selection, attribute and binary
//! admission, file creation, update, merge, reverse-order rollback, named
//! directory publication, batch removal, device attribute order, special
//! attribute admission, managed resource ownership, and final release. C
//! retains shared layouts, callback ABI, allocation, ownership, kernfs and
//! sysfs primitives, diagnostics, and complete fallback bodies.

#![allow(clippy::cast_lossless)]
#![allow(clippy::cmp_null)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Attribute = bindings::attribute;
type AttributeGroup = bindings::attribute_group;
type BinAttribute = bindings::bin_attribute;
type Device = bindings::device;
type Kgid = bindings::kgid_t;
type Kobject = bindings::kobject;
type Kuid = bindings::kuid_t;
type KernfsNode = bindings::kernfs_node;
type Umode = bindings::umode_t;

const EEXIST: c_int = -(bindings::EEXIST as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);

const GROUP_DIR_MODE: Umode = 0o755;
const ATTR_MODE_MASK: Umode = bindings::SYSFS_PREALLOC as Umode | 0o664;
const GROUP_INVISIBLE: Umode = bindings::SYSFS_GROUP_INVISIBLE as Umode;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Stage {
    FirstVisible = 0,
    RemoveGroupFiles = 1,
    CreateGroupFiles = 2,
    InternalCreateGroup = 3,
    InternalCreateGroups = 4,
    CreateGroup = 5,
    CreateGroups = 6,
    UpdateGroups = 7,
    UpdateGroup = 8,
    RemoveGroup = 9,
    RemoveGroups = 10,
    MergeGroup = 11,
    UnmergeGroup = 12,
    DeviceAddGroups = 13,
    DeviceRemoveGroups = 14,
    DevmAddGroup = 15,
    DevmRemoveGroup = 16,
    DeviceAddAttrs = 17,
    DeviceRemoveAttrs = 18,
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 19;
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 256;
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
static SCOPE: AtomicUsize = AtomicUsize::new(0);

fn record(_stage: Stage, _scope: usize) {
    #[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire)
        && (SCOPE.load(Ordering::Acquire) == 0 || SCOPE.load(Ordering::Acquire) == _scope)
    {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage, scope: usize) -> bool {
    if SCOPE.load(Ordering::Acquire) != 0 && SCOPE.load(Ordering::Acquire) != scope {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage, _scope: usize) -> bool {
    core::hint::black_box((_stage as u32, _scope));
    false
}

#[inline]
fn check_stage(stage: Stage, scope: usize) -> bool {
    record(stage, scope);
    stage_failure(stage, scope)
}

unsafe fn group_name(group: *const AttributeGroup) -> *const c_char {
    unsafe { bindings::rust_helper_device_attr_group_name(group) }
}

unsafe fn group_has_attrs(group: *const AttributeGroup) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_attrs(group) }
}

unsafe fn group_attrs(group: *const AttributeGroup) -> *const *const Attribute {
    unsafe { bindings::rust_helper_device_attr_group_attrs(group) }
}

unsafe fn group_has_bin_attrs(group: *const AttributeGroup) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_bin_attrs(group) }
}

unsafe fn group_bin_attrs(group: *const AttributeGroup) -> *const *const BinAttribute {
    unsafe { bindings::rust_helper_device_attr_group_bin_attrs(group) }
}

unsafe fn attr_name(attr: *const Attribute) -> *const c_char {
    unsafe { bindings::rust_helper_device_attr_group_attr_name(attr) }
}

unsafe fn attr_mode(attr: *const Attribute) -> Umode {
    unsafe { bindings::rust_helper_device_attr_group_attr_mode(attr) }
}

unsafe fn bin_name(attr: *const BinAttribute) -> *const c_char {
    unsafe { bindings::rust_helper_device_attr_group_bin_name(attr) }
}

unsafe fn bin_mode(attr: *const BinAttribute) -> Umode {
    unsafe { bindings::rust_helper_device_attr_group_bin_mode(attr) }
}

unsafe fn bin_attr_size(attr: *const BinAttribute) -> usize {
    unsafe { bindings::rust_helper_device_attr_group_bin_attr_size(attr) }
}

unsafe fn group_has_visible(group: *const AttributeGroup) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_visible(group) }
}

unsafe fn call_visible(
    group: *const AttributeGroup,
    kobj: *mut Kobject,
    attr: *mut Attribute,
    index: c_int,
) -> Umode {
    unsafe { bindings::rust_helper_device_attr_group_call_visible(group, kobj, attr, index) }
}

unsafe fn group_has_bin_visible(group: *const AttributeGroup) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_bin_visible(group) }
}

unsafe fn call_bin_visible(
    group: *const AttributeGroup,
    kobj: *mut Kobject,
    attr: *const BinAttribute,
    index: c_int,
) -> Umode {
    unsafe { bindings::rust_helper_device_attr_group_call_bin_visible(group, kobj, attr, index) }
}

unsafe fn group_has_bin_size(group: *const AttributeGroup) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_bin_size(group) }
}

unsafe fn call_bin_size(
    group: *const AttributeGroup,
    kobj: *mut Kobject,
    attr: *const BinAttribute,
    index: c_int,
) -> usize {
    unsafe { bindings::rust_helper_device_attr_group_call_bin_size(group, kobj, attr, index) }
}

unsafe fn warn_invalid_group(kobj: *const Kobject, update: c_int) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_warn_invalid_group(kobj, update) }
}

unsafe fn warn_invalid_mode(name: *const c_char, mode: Umode) {
    unsafe {
        bindings::rust_helper_device_attr_group_warn_invalid_mode(name, mode);
    }
}

unsafe fn warn_duplicate(parent: *mut KernfsNode, name: *const c_char) {
    unsafe {
        bindings::rust_helper_device_attr_group_warn_duplicate(parent, name);
    }
}

unsafe fn log_no_attrs(kobj: *const Kobject, name: *const c_char) {
    unsafe {
        bindings::rust_helper_device_attr_group_log_no_attrs(kobj, name);
    }
}

unsafe fn log_missing_node(kobj: *const Kobject, name: *const c_char) {
    unsafe {
        bindings::rust_helper_device_attr_group_log_missing_node(kobj, name);
    }
}

unsafe fn log_missing_group(kobj: *const Kobject, name: *const c_char) {
    unsafe {
        bindings::rust_helper_device_attr_group_log_missing_group(kobj, name);
    }
}

unsafe fn pointer_is_error(pointer: *const c_void) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_is_error(pointer) }
}

unsafe fn pointer_error(pointer: *const c_void) -> c_int {
    let error = unsafe { bindings::rust_helper_device_attr_group_ptr_error(pointer) };
    error as c_int
}

unsafe fn kobject_sd(kobj: *mut Kobject) -> *mut KernfsNode {
    unsafe { bindings::rust_helper_device_attr_group_kobject_sd(kobj) }
}

unsafe fn get_ownership(kobj: *mut Kobject) -> (Kuid, Kgid) {
    let mut uid = MaybeUninit::uninit();
    let mut gid = MaybeUninit::uninit();
    unsafe {
        bindings::rust_helper_device_attr_group_get_ownership(
            kobj,
            uid.as_mut_ptr(),
            gid.as_mut_ptr(),
        );
        (uid.assume_init(), gid.assume_init())
    }
}

unsafe fn add_file(
    parent: *mut KernfsNode,
    attr: *const Attribute,
    mode: Umode,
    uid: Kuid,
    gid: Kgid,
) -> c_int {
    unsafe { bindings::rust_helper_device_attr_group_add_file(parent, attr, mode, uid, gid) }
}

unsafe fn add_bin_file(
    parent: *mut KernfsNode,
    attr: *const BinAttribute,
    mode: Umode,
    size: usize,
    uid: Kuid,
    gid: Kgid,
) -> c_int {
    unsafe {
        bindings::rust_helper_device_attr_group_add_bin_file(parent, attr, mode, size, uid, gid)
    }
}

unsafe fn remove_by_name(parent: *mut KernfsNode, name: *const c_char) {
    unsafe {
        bindings::rust_helper_device_attr_group_remove_by_name(parent, name);
    }
}

unsafe fn remove_file_name(parent: *mut KernfsNode, attr: *const Attribute) {
    let name = unsafe { attr_name(attr) };
    unsafe { remove_by_name(parent, name) };
}

unsafe fn remove_bin_file_name(parent: *mut KernfsNode, attr: *const BinAttribute) {
    let name = unsafe { bin_name(attr) };
    unsafe { remove_by_name(parent, name) };
}

unsafe fn class_groups(dev: *const Device) -> *const *const AttributeGroup {
    unsafe { bindings::rust_helper_device_attr_group_class_groups(dev) }
}

unsafe fn type_groups(dev: *const Device) -> *const *const AttributeGroup {
    unsafe { bindings::rust_helper_device_attr_group_type_groups(dev) }
}

unsafe fn dev_groups(dev: *const Device) -> *const *const AttributeGroup {
    unsafe { bindings::rust_helper_device_attr_group_dev_groups(dev) }
}

unsafe fn needs_online(dev: *const Device) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_needs_online(dev) }
}

unsafe fn needs_waiting(dev: *const Device) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_needs_waiting_supplier(dev) }
}

unsafe fn needs_removable(dev: *const Device) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_needs_removable(dev) }
}

unsafe fn has_physical_location(dev: *const Device) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_has_physical_location(dev) }
}

unsafe fn add_physical_location(dev: *mut Device) -> bool {
    unsafe { bindings::rust_helper_device_attr_group_add_physical_location(dev) }
}

unsafe fn physical_location_group() -> *const AttributeGroup {
    unsafe { bindings::rust_helper_device_attr_group_physical_location_group() }
}

unsafe fn free_physical_location(dev: *mut Device) {
    unsafe {
        bindings::rust_helper_device_attr_group_free_physical_location(dev);
    }
}

unsafe fn add_online_file(dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_device_attr_group_add_online_file(dev) }
}

unsafe fn remove_online_file(dev: *mut Device) {
    unsafe {
        bindings::rust_helper_device_attr_group_remove_online_file(dev);
    }
}

unsafe fn add_waiting_file(dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_device_attr_group_add_waiting_file(dev) }
}

unsafe fn remove_waiting_file(dev: *mut Device) {
    unsafe {
        bindings::rust_helper_device_attr_group_remove_waiting_file(dev);
    }
}

unsafe fn add_removable_file(dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_device_attr_group_add_removable_file(dev) }
}

unsafe fn remove_removable_file(dev: *mut Device) {
    unsafe {
        bindings::rust_helper_device_attr_group_remove_removable_file(dev);
    }
}

unsafe fn devres_alloc(
    release: Option<unsafe extern "C" fn(dev: *mut Device, res: *mut c_void)>,
) -> *mut c_void {
    unsafe { bindings::rust_helper_device_attr_group_devres_alloc(release) }
}

unsafe fn devres_store_group(devres: *mut c_void, group: *const AttributeGroup) {
    unsafe {
        bindings::rust_helper_device_attr_group_devres_store_group(devres, group);
    }
}

unsafe fn devres_group(devres: *const c_void) -> *const AttributeGroup {
    unsafe { bindings::rust_helper_device_attr_group_devres_group(devres) }
}

unsafe fn devres_add(dev: *mut Device, devres: *mut c_void) {
    unsafe {
        bindings::rust_helper_device_attr_group_devres_add(dev, devres);
    }
}

unsafe fn devres_free(devres: *mut c_void) {
    unsafe {
        bindings::rust_helper_device_attr_group_devres_free(devres);
    }
}

unsafe fn log_remove_group(dev: *const Device, group: *const AttributeGroup) {
    unsafe {
        bindings::rust_helper_device_attr_group_log_remove(dev, group);
    }
}

/// Removes every regular and binary attribute owned by one group.
///
/// # Safety
///
/// The kobject and group must remain live. The parent node must identify the
/// directory that contains the selected group.
#[export]
unsafe extern "C" fn sysfs_remove_group_files(
    kobj: *mut Kobject,
    parent: *mut KernfsNode,
    group: *const AttributeGroup,
) {
    if check_stage(Stage::RemoveGroupFiles, kobj as usize) {
        return;
    }
    if unsafe { group_has_attrs(group) } {
        let attrs = unsafe { group_attrs(group) };
        let mut index = 0usize;
        loop {
            let attr = unsafe { *attrs.add(index) };
            if attr.is_null() {
                break;
            }
            unsafe { remove_file_name(parent, attr) };
            index += 1;
        }
    }
    if unsafe { group_has_bin_attrs(group) } {
        let attrs = unsafe { group_bin_attrs(group) };
        let mut index = 0usize;
        loop {
            let attr = unsafe { *attrs.add(index) };
            if attr.is_null() {
                break;
            }
            unsafe { remove_bin_file_name(parent, attr) };
            index += 1;
        }
    }
}

/// Selects whether a named group directory itself must remain visible.
///
/// # Safety
///
/// The group and kobject must remain live. The group callback must obey the
/// retained sysfs visibility ABI.
#[export]
unsafe extern "C" fn sysfs_first_visible(
    group: *const AttributeGroup,
    kobj: *mut Kobject,
) -> Umode {
    if check_stage(Stage::FirstVisible, kobj as usize) {
        return 0;
    }
    if unsafe { group_has_attrs(group) } {
        let attrs = unsafe { group_attrs(group) };
        let attr = unsafe { *attrs };
        if !attr.is_null() && unsafe { group_has_visible(group) } {
            return unsafe { call_visible(group, kobj, attr.cast_mut(), 0) };
        }
    }
    if unsafe { group_has_bin_attrs(group) } {
        let attrs = unsafe { group_bin_attrs(group) };
        let attr = unsafe { *attrs };
        if !attr.is_null() && unsafe { group_has_bin_visible(group) } {
            return unsafe { call_bin_visible(group, kobj, attr, 0) };
        }
    }
    0
}

/// Creates or updates every attribute in one group at its parent node.
///
/// # Safety
///
/// The parent, kobject, attributes, and callback table must remain live for
/// the complete operation. A failed operation removes all entries created by
/// this call.
#[export]
unsafe extern "C" fn sysfs_create_group_files(
    parent: *mut KernfsNode,
    kobj: *mut Kobject,
    uid: Kuid,
    gid: Kgid,
    group: *const AttributeGroup,
    update: c_int,
) -> c_int {
    if check_stage(Stage::CreateGroupFiles, kobj as usize) {
        return ENOMEM;
    }

    let mut error = 0;
    if unsafe { group_has_attrs(group) } {
        let attrs = unsafe { group_attrs(group) };
        let mut index = 0usize;
        while error == 0 {
            let attr = unsafe { *attrs.add(index) };
            if attr.is_null() {
                break;
            }
            let name = unsafe { attr_name(attr) };
            let mut mode = unsafe { attr_mode(attr) };

            if update != 0 {
                unsafe { remove_by_name(parent, name) };
            }
            if unsafe { group_has_visible(group) } {
                mode = unsafe { call_visible(group, kobj, attr.cast_mut(), index as c_int) };
                mode &= !GROUP_INVISIBLE;
                if mode == 0 {
                    index += 1;
                    continue;
                }
            }

            unsafe { warn_invalid_mode(name, mode) };
            mode &= ATTR_MODE_MASK;
            error = unsafe { add_file(parent, attr, mode, uid, gid) };
            if error != 0 {
                break;
            }
            index += 1;
        }
        if error != 0 {
            unsafe { sysfs_remove_group_files(kobj, parent, group) };
            return error;
        }
    }

    if unsafe { group_has_bin_attrs(group) } {
        let attrs = unsafe { group_bin_attrs(group) };
        let mut index = 0usize;
        loop {
            let attr = unsafe { *attrs.add(index) };
            if attr.is_null() {
                break;
            }
            let name = unsafe { bin_name(attr) };
            let mut mode = unsafe { bin_mode(attr) };
            let mut size = unsafe { bin_attr_size(attr) };

            if update != 0 {
                unsafe { remove_by_name(parent, name) };
            }
            if unsafe { group_has_bin_visible(group) } {
                mode = unsafe { call_bin_visible(group, kobj, attr, index as c_int) };
                mode &= !GROUP_INVISIBLE;
                if mode == 0 {
                    index += 1;
                    continue;
                }
            }
            if unsafe { group_has_bin_size(group) } {
                size = unsafe { call_bin_size(group, kobj, attr, index as c_int) };
            }

            unsafe { warn_invalid_mode(name, mode) };
            mode &= ATTR_MODE_MASK;
            error = unsafe { add_bin_file(parent, attr, mode, size, uid, gid) };
            if error != 0 {
                unsafe { sysfs_remove_group_files(kobj, parent, group) };
                break;
            }
            index += 1;
        }
    }

    error
}

/// Creates, updates, or removes one named or unnamed attribute group.
///
/// # Safety
///
/// The kobject, group, and callback table must remain live. A registered
/// sysfs node is required for creation and removal.
#[export]
unsafe extern "C" fn sysfs_internal_create_group(
    kobj: *mut Kobject,
    update: c_int,
    group: *const AttributeGroup,
) -> c_int {
    if check_stage(Stage::InternalCreateGroup, kobj as usize) {
        return ENOMEM;
    }
    if unsafe { warn_invalid_group(kobj, update) } {
        return EINVAL;
    }

    let root = unsafe { kobject_sd(kobj) };
    if update != 0 && root.is_null() {
        return EINVAL;
    }

    let name = unsafe { group_name(group) };
    if !unsafe { group_has_attrs(group) } && !unsafe { group_has_bin_attrs(group) } {
        unsafe { log_no_attrs(kobj, name) };
        return 0;
    }

    let (uid, gid) = unsafe { get_ownership(kobj) };
    let mut kn = ptr::null_mut();
    let mut update = update;

    if !name.is_null() {
        let first = unsafe { sysfs_first_visible(group, kobj) };
        let mode = if first & GROUP_INVISIBLE != 0 {
            0
        } else {
            GROUP_DIR_MODE
        };

        if update != 0 {
            kn = unsafe { bindings::kernfs_find_and_get_ns(root, name, ptr::null()) };
            if kn.is_null() {
                unsafe { log_missing_node(kobj, name) };
                update = 0;
            } else if mode == 0 {
                unsafe { sysfs_remove_group(kobj, group) };
                unsafe { bindings::kernfs_put(kn) };
                return 0;
            }
        }

        if update == 0 {
            if mode == 0 {
                return 0;
            }
            kn = unsafe {
                bindings::kernfs_create_dir_ns(root, name, mode, uid, gid, kobj.cast(), ptr::null())
            };
            if unsafe { pointer_is_error(kn.cast()) } {
                let error = unsafe { pointer_error(kn.cast()) };
                if error == EEXIST {
                    unsafe { warn_duplicate(root, name) };
                }
                return error;
            }
        }
    } else {
        kn = root;
    }

    unsafe { bindings::kernfs_get(kn) };
    let error = unsafe { sysfs_create_group_files(kn, kobj, uid, gid, group, update) };
    if error != 0 && !name.is_null() && update == 0 {
        unsafe { bindings::kernfs_remove(kn) };
    }
    unsafe { bindings::kernfs_put(kn) };
    if !name.is_null() && update != 0 {
        unsafe { bindings::kernfs_put(kn) };
    }
    error
}

/// Creates or updates a NULL-terminated list of attribute groups.
///
/// # Safety
///
/// The kobject and group list must remain live. A failed group causes reverse
/// removal of every preceding group in this call.
#[export]
unsafe extern "C" fn sysfs_internal_create_groups(
    kobj: *mut Kobject,
    update: c_int,
    groups: *const *const AttributeGroup,
) -> c_int {
    if check_stage(Stage::InternalCreateGroups, kobj as usize) {
        return ENOMEM;
    }
    if groups.is_null() {
        return 0;
    }

    let mut index = 0usize;
    let mut error = 0;
    loop {
        let group = unsafe { *groups.add(index) };
        if group.is_null() {
            break;
        }
        error = unsafe { sysfs_internal_create_group(kobj, update, group) };
        if error != 0 {
            while index > 0 {
                index -= 1;
                let previous = unsafe { *groups.add(index) };
                unsafe { sysfs_remove_group(kobj, previous) };
            }
            break;
        }
        index += 1;
    }
    error
}

/// Creates one sysfs attribute group.
///
/// # Safety
///
/// The kobject and group must remain live for the complete transaction.
#[export]
unsafe extern "C" fn sysfs_create_group(kobj: *mut Kobject, group: *const AttributeGroup) -> c_int {
    if check_stage(Stage::CreateGroup, kobj as usize) {
        return ENOMEM;
    }
    unsafe { sysfs_internal_create_group(kobj, 0, group) }
}

/// Creates a NULL-terminated sysfs attribute-group list.
///
/// # Safety
///
/// The kobject and group list must remain live for the complete transaction.
#[export]
unsafe extern "C" fn sysfs_create_groups(
    kobj: *mut Kobject,
    groups: *const *const AttributeGroup,
) -> c_int {
    if check_stage(Stage::CreateGroups, kobj as usize) {
        return ENOMEM;
    }
    unsafe { sysfs_internal_create_groups(kobj, 0, groups) }
}

/// Updates a NULL-terminated sysfs attribute-group list.
///
/// # Safety
///
/// The kobject and group list must remain live for the complete transaction.
#[export]
unsafe extern "C" fn sysfs_update_groups(
    kobj: *mut Kobject,
    groups: *const *const AttributeGroup,
) -> c_int {
    if check_stage(Stage::UpdateGroups, kobj as usize) {
        return ENOMEM;
    }
    unsafe { sysfs_internal_create_groups(kobj, 1, groups) }
}

/// Updates one sysfs attribute group.
///
/// # Safety
///
/// The kobject, group, and visibility callbacks must remain live.
#[export]
unsafe extern "C" fn sysfs_update_group(kobj: *mut Kobject, group: *const AttributeGroup) -> c_int {
    if check_stage(Stage::UpdateGroup, kobj as usize) {
        return ENOMEM;
    }
    unsafe { sysfs_internal_create_group(kobj, 1, group) }
}

/// Removes one named or unnamed attribute group.
///
/// # Safety
///
/// The kobject and group must remain live. The kobject must have a registered
/// sysfs node.
#[export]
unsafe extern "C" fn sysfs_remove_group(kobj: *mut Kobject, group: *const AttributeGroup) {
    if check_stage(Stage::RemoveGroup, kobj as usize) {
        return;
    }
    let parent = unsafe { kobject_sd(kobj) };
    let name = unsafe { group_name(group) };
    let kn;

    if !name.is_null() {
        kn = unsafe { bindings::kernfs_find_and_get_ns(parent, name, ptr::null()) };
        if kn.is_null() {
            unsafe { log_missing_group(kobj, name) };
            return;
        }
    } else {
        kn = parent;
        unsafe { bindings::kernfs_get(kn) };
    }

    unsafe { sysfs_remove_group_files(kobj, kn, group) };
    if !name.is_null() {
        unsafe { bindings::kernfs_remove(kn) };
    }
    unsafe { bindings::kernfs_put(kn) };
}

/// Removes a NULL-terminated list of attribute groups in source order.
///
/// # Safety
///
/// The kobject and group list must remain live.
#[export]
unsafe extern "C" fn sysfs_remove_groups(kobj: *mut Kobject, groups: *const *const AttributeGroup) {
    if check_stage(Stage::RemoveGroups, kobj as usize) {
        return;
    }
    if groups.is_null() {
        return;
    }
    let mut index = 0usize;
    loop {
        let group = unsafe { *groups.add(index) };
        if group.is_null() {
            break;
        }
        unsafe { sysfs_remove_group(kobj, group) };
        index += 1;
    }
}

/// Merges regular attributes into an existing named group.
///
/// # Safety
///
/// The kobject, group, attribute list, and existing group directory must
/// remain live during the merge.
#[export]
unsafe extern "C" fn sysfs_merge_group(kobj: *mut Kobject, group: *const AttributeGroup) -> c_int {
    if check_stage(Stage::MergeGroup, kobj as usize) {
        return ENOMEM;
    }
    let root = unsafe { kobject_sd(kobj) };
    let name = unsafe { group_name(group) };
    let parent = unsafe { bindings::kernfs_find_and_get_ns(root, name, ptr::null()) };
    if parent.is_null() {
        return ENOENT;
    }

    let (uid, gid) = unsafe { get_ownership(kobj) };
    let attrs = unsafe { group_attrs(group) };
    let mut current = attrs;
    let mut attempted = 0usize;
    let mut error = 0;
    loop {
        let attr = unsafe { *current };
        if attr.is_null() || error != 0 {
            break;
        }
        let mode = unsafe { attr_mode(attr) };
        error = unsafe { add_file(parent, attr, mode, uid, gid) };
        current = unsafe { current.add(1) };
        attempted += 1;
    }
    if error != 0 {
        for _ in 0..attempted {
            current = unsafe { current.sub(1) };
            let attr = unsafe { *current };
            unsafe { remove_file_name(parent, attr) };
        }
    }
    unsafe { bindings::kernfs_put(parent) };
    error
}

/// Removes regular attributes merged into an existing named group.
///
/// # Safety
///
/// The kobject and group must remain live.
#[export]
unsafe extern "C" fn sysfs_unmerge_group(kobj: *mut Kobject, group: *const AttributeGroup) {
    if check_stage(Stage::UnmergeGroup, kobj as usize) {
        return;
    }
    let root = unsafe { kobject_sd(kobj) };
    let name = unsafe { group_name(group) };
    let parent = unsafe { bindings::kernfs_find_and_get_ns(root, name, ptr::null()) };
    if parent.is_null() {
        return;
    }
    let attrs = unsafe { group_attrs(group) };
    let mut index = 0usize;
    loop {
        let attr = unsafe { *attrs.add(index) };
        if attr.is_null() {
            break;
        }
        unsafe { remove_file_name(parent, attr) };
        index += 1;
    }
    unsafe { bindings::kernfs_put(parent) };
}

/// Adds a NULL-terminated group list to a device.
///
/// # Safety
///
/// The device and group list must remain live.
#[export]
unsafe extern "C" fn device_add_groups(
    dev: *mut Device,
    groups: *const *const AttributeGroup,
) -> c_int {
    if check_stage(Stage::DeviceAddGroups, dev as usize) {
        return ENOMEM;
    }
    unsafe { bindings::sysfs_create_groups(ptr::addr_of_mut!((*dev).kobj), groups) }
}

/// Removes a NULL-terminated group list from a device.
///
/// # Safety
///
/// The device and group list must remain live.
#[export]
unsafe extern "C" fn device_remove_groups(dev: *mut Device, groups: *const *const AttributeGroup) {
    if check_stage(Stage::DeviceRemoveGroups, dev as usize) {
        return;
    }
    unsafe { bindings::sysfs_remove_groups(ptr::addr_of_mut!((*dev).kobj), groups) };
}

unsafe fn add_device_group(dev: *mut Device, group: *const AttributeGroup) -> c_int {
    let groups = [group, ptr::null()];
    unsafe { device_add_groups(dev, groups.as_ptr()) }
}

unsafe fn remove_device_group(dev: *mut Device, group: *const AttributeGroup) {
    let groups = [group, ptr::null()];
    unsafe { device_remove_groups(dev, groups.as_ptr()) };
}

/// Removes a managed attribute group during device-resource release.
///
/// # Safety
///
/// `dev` must be live and `res` must contain a group installed by
/// `devm_device_add_group()`.
#[export]
unsafe extern "C" fn devm_attr_group_remove(dev: *mut Device, res: *mut c_void) {
    let scope = dev as usize;
    if check_stage(Stage::DevmRemoveGroup, scope) {
        return;
    }
    let group = unsafe { devres_group(res) };
    unsafe { log_remove_group(dev, group) };
    unsafe {
        bindings::sysfs_remove_group(ptr::addr_of_mut!((*dev).kobj), group);
    }
}

/// Creates a managed attribute group and installs its release callback.
///
/// # Safety
///
/// The device and group must remain live until resource release.
#[export]
unsafe extern "C" fn devm_device_add_group(
    dev: *mut Device,
    group: *const AttributeGroup,
) -> c_int {
    let scope = dev as usize;
    if check_stage(Stage::DevmAddGroup, scope) {
        return ENOMEM;
    }
    let devres = unsafe { devres_alloc(Some(devm_attr_group_remove)) };
    if devres.is_null() {
        return ENOMEM;
    }

    let error = unsafe { bindings::sysfs_create_group(ptr::addr_of_mut!((*dev).kobj), group) };
    if error != 0 {
        unsafe { devres_free(devres) };
        return error;
    }

    unsafe { devres_store_group(devres, group) };
    unsafe { devres_add(dev, devres) };
    0
}

unsafe fn rollback_device_attrs(
    dev: *mut Device,
    class_added: bool,
    type_added: bool,
    device_added: bool,
    online_added: bool,
    waiting_added: bool,
    removable_added: bool,
) {
    if removable_added {
        unsafe { remove_removable_file(dev) };
    }
    if waiting_added {
        unsafe { remove_waiting_file(dev) };
    }
    if online_added {
        unsafe { remove_online_file(dev) };
    }
    if device_added {
        let groups = unsafe { dev_groups(dev) };
        unsafe { device_remove_groups(dev, groups) };
    }
    if type_added {
        let groups = unsafe { type_groups(dev) };
        unsafe { device_remove_groups(dev, groups) };
    }
    if class_added {
        let groups = unsafe { class_groups(dev) };
        unsafe { device_remove_groups(dev, groups) };
    }
}

/// Publishes all standard device attribute groups and special attributes.
///
/// # Safety
///
/// The device and every referenced group and callback must remain live.
/// A failed call removes every item added by this call.
#[export]
unsafe extern "C" fn device_add_attrs(dev: *mut Device) -> c_int {
    if check_stage(Stage::DeviceAddAttrs, dev as usize) {
        return ENOMEM;
    }

    let class = unsafe { (*dev).class };
    let type_ = unsafe { (*dev).type_ };
    let mut error;

    if !class.is_null() {
        let groups = unsafe { class_groups(dev) };
        error = unsafe { device_add_groups(dev, groups) };
        if error != 0 {
            return error;
        }
    }

    if !type_.is_null() {
        let groups = unsafe { type_groups(dev) };
        error = unsafe { device_add_groups(dev, groups) };
        if error != 0 {
            unsafe {
                rollback_device_attrs(dev, !class.is_null(), false, false, false, false, false)
            };
            return error;
        }
    }

    let groups = unsafe { dev_groups(dev) };
    error = unsafe { device_add_groups(dev, groups) };
    if error != 0 {
        unsafe {
            rollback_device_attrs(
                dev,
                !class.is_null(),
                !type_.is_null(),
                false,
                false,
                false,
                false,
            )
        };
        return error;
    }

    let mut online_added = false;
    if unsafe { needs_online(dev) } {
        error = unsafe { add_online_file(dev) };
        if error != 0 {
            unsafe {
                rollback_device_attrs(
                    dev,
                    !class.is_null(),
                    !type_.is_null(),
                    true,
                    false,
                    false,
                    false,
                )
            };
            return error;
        }
        online_added = true;
    }

    let mut waiting_added = false;
    if unsafe { needs_waiting(dev) } {
        error = unsafe { add_waiting_file(dev) };
        if error != 0 {
            unsafe {
                rollback_device_attrs(
                    dev,
                    !class.is_null(),
                    !type_.is_null(),
                    true,
                    online_added,
                    false,
                    false,
                )
            };
            return error;
        }
        waiting_added = true;
    }

    let mut removable_added = false;
    if unsafe { needs_removable(dev) } {
        error = unsafe { add_removable_file(dev) };
        if error != 0 {
            unsafe {
                rollback_device_attrs(
                    dev,
                    !class.is_null(),
                    !type_.is_null(),
                    true,
                    online_added,
                    waiting_added,
                    false,
                )
            };
            return error;
        }
        removable_added = true;
    }

    if unsafe { add_physical_location(dev) } {
        let physical = unsafe { physical_location_group() };
        error = unsafe { add_device_group(dev, physical) };
        if error != 0 {
            unsafe {
                rollback_device_attrs(
                    dev,
                    !class.is_null(),
                    !type_.is_null(),
                    true,
                    online_added,
                    waiting_added,
                    removable_added,
                )
            };
            return error;
        }
    }

    0
}

/// Removes every standard device attribute and frees physical-location data.
///
/// # Safety
///
/// The device and all installed groups must remain live for removal.
#[export]
unsafe extern "C" fn device_remove_attrs(dev: *mut Device) {
    if check_stage(Stage::DeviceRemoveAttrs, dev as usize) {
        return;
    }
    if unsafe { has_physical_location(dev) } {
        let physical = unsafe { physical_location_group() };
        unsafe { remove_device_group(dev, physical) };
        unsafe { free_physical_location(dev) };
    }

    unsafe { remove_removable_file(dev) };
    unsafe { remove_waiting_file(dev) };
    unsafe { remove_online_file(dev) };

    let groups = unsafe { dev_groups(dev) };
    unsafe { device_remove_groups(dev, groups) };

    let type_ = unsafe { (*dev).type_ };
    if !type_.is_null() {
        let groups = unsafe { type_groups(dev) };
        unsafe { device_remove_groups(dev, groups) };
    }

    let class = unsafe { (*dev).class };
    if !class.is_null() {
        let groups = unsafe { class_groups(dev) };
        unsafe { device_remove_groups(dev, groups) };
    }
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE.store(false, Ordering::Relaxed);
    TRACE_COUNT.store(0, Ordering::Relaxed);
    SCOPE.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_scope(object: *const c_void) {
    SCOPE.store(object as usize, Ordering::Relaxed);
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Relaxed);
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_fail_next(stage: u32) {
    if (stage as usize) < STAGE_COUNT {
        NEXT_FAILURE.store(stage, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_trace_count() -> u32 {
    TRACE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_attribute_group_state_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
