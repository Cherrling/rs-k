// SPDX-License-Identifier: GPL-2.0-only

//! Native audit rule mutation, update, and deferred-release state.
//!
//! Rust directly defines rule mutation, deletion, duplication, LSM refresh,
//! and RCU final release. C retains shared layouts, allocation, watches,
//! trees, executable marks, LSM callbacks, locks, RCU, diagnostics, and the
//! standalone rule-list query and netlink presentation boundary.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use crate::ffi::{c_char, c_int, c_long, c_void};
use crate::str::CStrExt as _;
use core::mem::size_of;
use core::ptr::{self, null_mut};
#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
use core::sync::atomic::AtomicU32;
use core::sync::atomic::{AtomicU64, Ordering};
use macros::export;

type Entry = bindings::audit_entry;
type Rule = bindings::audit_krule;
type Field = bindings::audit_field;
type RuleData = bindings::audit_rule_data;
type ListHead = bindings::list_head;
type RcuHead = bindings::callback_head;
type WatchCtx = bindings::audit_watch_ctx;
type Uid = bindings::kuid_t;
type Gid = bindings::kgid_t;

static PRIO_LOW: AtomicU64 = AtomicU64::new(u64::MAX / 2);
static PRIO_HIGH: AtomicU64 = AtomicU64::new(u64::MAX / 2 - 1);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    RuleChangeEntry = 0,
    DelEntry = 1,
    DupeEntry = 2,
    FreeRcuEntry = 3,
    UpdateEntry = 4,
    BuildCommon = 5,
    BuildFields = 6,
    BuildSecurity = 7,
    BuildWatch = 8,
    BuildTree = 9,
    BuildExec = 10,
    BuildFinalize = 11,
    AddFind = 12,
    AddWatch = 13,
    AddTree = 14,
    DeleteFind = 15,
    DupeInit = 16,
    DupeLsm = 17,
    DupeKey = 18,
    DupeExe = 19,
    UpdateDupe = 20,
    FreeStorage = 21,
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 22] = [
    Stage::RuleChangeEntry,
    Stage::DelEntry,
    Stage::DupeEntry,
    Stage::FreeRcuEntry,
    Stage::UpdateEntry,
    Stage::BuildCommon,
    Stage::BuildFields,
    Stage::BuildSecurity,
    Stage::BuildWatch,
    Stage::BuildTree,
    Stage::BuildExec,
    Stage::BuildFinalize,
    Stage::AddFind,
    Stage::AddWatch,
    Stage::AddTree,
    Stage::DeleteFind,
    Stage::DupeInit,
    Stage::DupeLsm,
    Stage::DupeKey,
    Stage::DupeExe,
    Stage::UpdateDupe,
    Stage::FreeStorage,
];

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 22;
#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

fn error_ptr<T>(error: c_int) -> *mut T {
    unsafe { bindings::rust_helper_audit_rule_error_ptr(error as c_long).cast::<T>() }
}

fn is_error<T>(ptr: *const T) -> bool {
    unsafe { bindings::rust_helper_audit_rule_is_error(ptr.cast::<c_void>()) }
}

fn ptr_err<T>(ptr: *const T) -> c_int {
    unsafe { bindings::rust_helper_audit_rule_ptr_err(ptr.cast::<c_void>()) as c_int }
}

unsafe fn string_dup(str: *const c_char) -> *mut c_char {
    unsafe { bindings::rust_helper_audit_rule_string_dup(str) }
}

unsafe fn string_free(str: *mut c_char) {
    unsafe { bindings::rust_helper_audit_rule_string_free(str) };
}

unsafe fn string_unpack(bufp: &mut *mut c_void, remain: &mut usize, len: usize) -> *mut c_char {
    unsafe { bindings::rust_helper_audit_rule_string_unpack(bufp, remain, len) }
}

unsafe fn string_equal(left: *const c_char, right: *const c_char) -> bool {
    unsafe { bindings::rust_helper_audit_rule_string_equal(left, right) }
}

fn is_lsm_type(field_type: u32) -> bool {
    matches!(
        field_type,
        bindings::AUDIT_SUBJ_USER
            | bindings::AUDIT_SUBJ_ROLE
            | bindings::AUDIT_SUBJ_TYPE
            | bindings::AUDIT_SUBJ_SEN
            | bindings::AUDIT_SUBJ_CLR
            | bindings::AUDIT_OBJ_USER
            | bindings::AUDIT_OBJ_ROLE
            | bindings::AUDIT_OBJ_TYPE
            | bindings::AUDIT_OBJ_LEV_LOW
            | bindings::AUDIT_OBJ_LEV_HIGH
    )
}

fn is_uid_type(field_type: u32) -> bool {
    matches!(
        field_type,
        bindings::AUDIT_UID
            | bindings::AUDIT_EUID
            | bindings::AUDIT_SUID
            | bindings::AUDIT_FSUID
            | bindings::AUDIT_LOGINUID
            | bindings::AUDIT_OBJ_UID
    )
}

fn is_gid_type(field_type: u32) -> bool {
    matches!(
        field_type,
        bindings::AUDIT_GID
            | bindings::AUDIT_EGID
            | bindings::AUDIT_SGID
            | bindings::AUDIT_FSGID
            | bindings::AUDIT_OBJ_GID
    )
}

fn audit_ops_to_op(flags: u32) -> u32 {
    match flags {
        bindings::AUDIT_EQUAL => bindings::Audit_equal,
        bindings::AUDIT_NOT_EQUAL => bindings::Audit_not_equal,
        bindings::AUDIT_BIT_MASK => bindings::Audit_bitmask,
        bindings::AUDIT_BIT_TEST => bindings::Audit_bittest,
        bindings::AUDIT_LESS_THAN => bindings::Audit_lt,
        bindings::AUDIT_GREATER_THAN => bindings::Audit_gt,
        bindings::AUDIT_LESS_THAN_OR_EQUAL => bindings::Audit_le,
        bindings::AUDIT_GREATER_THAN_OR_EQUAL => bindings::Audit_ge,
        _ => bindings::Audit_bad,
    }
}

unsafe fn field_value(field: *const Field) -> u32 {
    unsafe { (*field).__bindgen_anon_1.val }
}

unsafe fn field_set_value(field: *mut Field, value: u32) {
    unsafe { (*field).__bindgen_anon_1.val = value };
}

unsafe fn field_lsm_str(field: *mut Field) -> *mut c_char {
    unsafe { (*field).__bindgen_anon_1.__bindgen_anon_1.lsm_str }
}

unsafe fn field_set_lsm_str(field: *mut Field, value: *mut c_char) {
    unsafe { (*field).__bindgen_anon_1.__bindgen_anon_1.lsm_str = value };
}

unsafe fn field_set_uid(field: *mut Field, value: Uid) {
    unsafe { (*field).__bindgen_anon_1.uid = value };
}

unsafe fn field_set_gid(field: *mut Field, value: Gid) {
    unsafe { (*field).__bindgen_anon_1.gid = value };
}

unsafe fn field_uid_value(field: *const Field) -> u32 {
    unsafe { (*field).__bindgen_anon_1.uid.val }
}

unsafe fn field_gid_value(field: *const Field) -> u32 {
    unsafe { (*field).__bindgen_anon_1.gid.val }
}

unsafe fn rule_fields(rule: *mut Rule) -> *mut Field {
    unsafe { (*rule).fields }
}

unsafe fn fields_valid(fields: *const Field, count: u32) -> bool {
    if count == 0 {
        return true;
    }
    !fields.is_null()
}

unsafe fn free_rule(entry: *mut Entry) {
    if entry.is_null() {
        return;
    }
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    unsafe {
        if !(*rule).watch.is_null() {
            bindings::rust_helper_audit_rule_put_watch((*rule).watch);
        }
        if !(*rule).fields.is_null() {
            for index in 0..(*rule).field_count {
                if is_lsm_type((*(*rule).fields.add(index as usize)).type_) {
                    bindings::rust_helper_audit_rule_field_lsm_free(
                        (*rule).fields.add(index as usize),
                    );
                }
            }
        }
        bindings::rust_helper_audit_rule_entry_storage_free(entry);
    }
}

unsafe fn field_valid(entry: *mut Entry, field: *mut Field) -> c_int {
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    let field_type = unsafe { (*field).type_ };
    let op = unsafe { (*field).op };
    let listnr = unsafe { (*rule).listnr };

    if (field_type == bindings::AUDIT_MSGTYPE
        && listnr != bindings::AUDIT_FILTER_EXCLUDE
        && listnr != bindings::AUDIT_FILTER_USER)
        || (field_type == bindings::AUDIT_FSTYPE && listnr != bindings::AUDIT_FILTER_FS)
        || (field_type == bindings::AUDIT_PERM && listnr == bindings::AUDIT_FILTER_URING_EXIT)
    {
        return -(bindings::EINVAL as c_int);
    }

    if listnr == bindings::AUDIT_FILTER_FS
        && field_type != bindings::AUDIT_FSTYPE
        && field_type != bindings::AUDIT_FILTERKEY
    {
        return -(bindings::EINVAL as c_int);
    }

    match field_type {
        bindings::AUDIT_ARG0
        | bindings::AUDIT_ARG1
        | bindings::AUDIT_ARG2
        | bindings::AUDIT_ARG3
        | bindings::AUDIT_PERS
        | bindings::AUDIT_DEVMINOR => {}
        bindings::AUDIT_UID
        | bindings::AUDIT_EUID
        | bindings::AUDIT_SUID
        | bindings::AUDIT_FSUID
        | bindings::AUDIT_LOGINUID
        | bindings::AUDIT_OBJ_UID
        | bindings::AUDIT_GID
        | bindings::AUDIT_EGID
        | bindings::AUDIT_SGID
        | bindings::AUDIT_FSGID
        | bindings::AUDIT_OBJ_GID
        | bindings::AUDIT_PID
        | bindings::AUDIT_MSGTYPE
        | bindings::AUDIT_PPID
        | bindings::AUDIT_DEVMAJOR
        | bindings::AUDIT_EXIT
        | bindings::AUDIT_SUCCESS
        | bindings::AUDIT_INODE
        | bindings::AUDIT_SESSIONID
        | bindings::AUDIT_SUBJ_SEN
        | bindings::AUDIT_SUBJ_CLR
        | bindings::AUDIT_OBJ_LEV_LOW
        | bindings::AUDIT_OBJ_LEV_HIGH
        | bindings::AUDIT_SADDR_FAM => {
            if op == bindings::Audit_bitmask || op == bindings::Audit_bittest {
                return -(bindings::EINVAL as c_int);
            }
        }
        bindings::AUDIT_SUBJ_USER
        | bindings::AUDIT_SUBJ_ROLE
        | bindings::AUDIT_SUBJ_TYPE
        | bindings::AUDIT_OBJ_USER
        | bindings::AUDIT_OBJ_ROLE
        | bindings::AUDIT_OBJ_TYPE
        | bindings::AUDIT_WATCH
        | bindings::AUDIT_DIR
        | bindings::AUDIT_FILTERKEY
        | bindings::AUDIT_LOGINUID_SET
        | bindings::AUDIT_ARCH
        | bindings::AUDIT_FSTYPE
        | bindings::AUDIT_PERM
        | bindings::AUDIT_FILETYPE
        | bindings::AUDIT_FIELD_COMPARE
        | bindings::AUDIT_EXE => {
            if op != bindings::Audit_not_equal && op != bindings::Audit_equal {
                return -(bindings::EINVAL as c_int);
            }
        }
        _ => return -(bindings::EINVAL as c_int),
    }

    let value = unsafe { field_value(field) };
    match field_type {
        bindings::AUDIT_LOGINUID_SET if value > 1 => return -(bindings::EINVAL as c_int),
        bindings::AUDIT_PERM if value & !0xf != 0 => return -(bindings::EINVAL as c_int),
        bindings::AUDIT_FILETYPE if value & !bindings::S_IFMT != 0 => {
            return -(bindings::EINVAL as c_int)
        }
        bindings::AUDIT_FIELD_COMPARE if value > bindings::AUDIT_MAX_FIELD_COMPARE => {
            return -(bindings::EINVAL as c_int)
        }
        bindings::AUDIT_SADDR_FAM if value >= bindings::AF_MAX => {
            return -(bindings::EINVAL as c_int)
        }
        _ => {}
    }
    0
}

unsafe fn to_entry_common(data: *mut RuleData) -> *mut Entry {
    if gate(Stage::BuildCommon) {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    let flags = unsafe { (*data).flags };
    let listnr = flags & !bindings::AUDIT_FILTER_PREPEND;
    let valid_list = match listnr {
        bindings::AUDIT_FILTER_USER
        | bindings::AUDIT_FILTER_EXCLUDE
        | bindings::AUDIT_FILTER_FS
        | bindings::AUDIT_FILTER_EXIT
        | bindings::AUDIT_FILTER_URING_EXIT
        | bindings::AUDIT_FILTER_TASK => true,
        bindings::AUDIT_FILTER_ENTRY => {
            unsafe {
                bindings::rust_helper_audit_rule_warn_deprecated(
                    c"AUDIT_FILTER_ENTRY is deprecated".as_char_ptr(),
                )
            };
            false
        }
        _ => false,
    };
    if !valid_list {
        return error_ptr(-(bindings::EINVAL as c_int));
    }
    let action = unsafe { (*data).action };
    if action == bindings::AUDIT_POSSIBLE {
        unsafe {
            bindings::rust_helper_audit_rule_warn_deprecated(
                c"AUDIT_POSSIBLE is deprecated".as_char_ptr(),
            )
        };
        return error_ptr(-(bindings::EINVAL as c_int));
    }
    if action != bindings::AUDIT_NEVER && action != bindings::AUDIT_ALWAYS {
        return error_ptr(-(bindings::EINVAL as c_int));
    }
    let field_count = unsafe { (*data).field_count };
    if field_count > bindings::AUDIT_MAX_FIELDS {
        return error_ptr(-(bindings::EINVAL as c_int));
    }

    let entry = unsafe { bindings::rust_helper_audit_rule_entry_alloc(field_count) };
    if entry.is_null() {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    unsafe {
        (*rule).flags = flags & bindings::AUDIT_FILTER_PREPEND;
        (*rule).listnr = listnr;
        (*rule).action = action;
        (*rule).field_count = field_count;
    }
    for index in 0..bindings::AUDIT_BITMASK_SIZE as usize {
        unsafe { (*rule).mask[index] = (*data).mask[index] };
    }
    for class in 0..bindings::AUDIT_SYSCALL_CLASSES {
        let bit = bindings::AUDIT_BITMASK_SIZE * 32 - class - 1;
        let word = (bit / 32) as usize;
        let shift = bit % 32;
        let class_bit = 1u32 << shift;
        if unsafe { (*rule).mask[word] & class_bit } == 0 {
            continue;
        }
        unsafe { (*rule).mask[word] &= !class_bit };
        unsafe { bindings::rust_helper_audit_rule_merge_class(class, (*rule).mask.as_mut_ptr()) };
    }
    entry
}

unsafe fn data_to_entry(data: *mut RuleData, datasz: usize) -> *mut Entry {
    let base = size_of::<RuleData>();
    if datasz < base {
        return error_ptr(-(bindings::EINVAL as c_int));
    }
    let entry = unsafe { to_entry_common(data) };
    if is_error(entry) {
        return entry;
    }
    let mut bufp: *mut c_void = unsafe { data.cast::<u8>().add(base).cast() };
    let mut remain = datasz - base;
    let fields = unsafe { rule_fields(ptr::addr_of_mut!((*entry).rule)) };
    let count = unsafe { (*data).field_count };
    let mut error = 0;

    if gate(Stage::BuildFields) {
        unsafe { free_rule(entry) };
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    if !unsafe { fields_valid(fields, count) } {
        unsafe { free_rule(entry) };
        return error_ptr(-(bindings::ENOMEM as c_int));
    }

    for index in 0..count {
        let field = unsafe { fields.add(index as usize) };
        let operation = audit_ops_to_op(unsafe { (*data).fieldflags[index as usize] });
        if operation == bindings::Audit_bad {
            error = -(bindings::EINVAL as c_int);
            break;
        }
        unsafe {
            (*field).op = operation;
            (*field).type_ = (*data).fields[index as usize];
        }
        let mut value = unsafe { (*data).values[index as usize] };
        if unsafe { (*field).type_ } == bindings::AUDIT_LOGINUID && value == u32::MAX {
            unsafe {
                (*field).type_ = bindings::AUDIT_LOGINUID_SET;
                (*entry).rule.pflags |= bindings::AUDIT_LOGINUID_LEGACY;
            }
            value = 0;
        }
        unsafe { field_set_value(field, value) };
        error = unsafe { field_valid(entry, field) };
        if error != 0 {
            break;
        }

        match unsafe { (*field).type_ } {
            bindings::AUDIT_LOGINUID
            | bindings::AUDIT_UID
            | bindings::AUDIT_EUID
            | bindings::AUDIT_SUID
            | bindings::AUDIT_FSUID
            | bindings::AUDIT_OBJ_UID => {
                let mut uid = Uid::default();
                if !unsafe { bindings::rust_helper_audit_rule_uid_from_user(value, &mut uid) } {
                    error = -(bindings::EINVAL as c_int);
                    break;
                }
                unsafe { field_set_uid(field, uid) };
            }
            bindings::AUDIT_GID
            | bindings::AUDIT_EGID
            | bindings::AUDIT_SGID
            | bindings::AUDIT_FSGID
            | bindings::AUDIT_OBJ_GID => {
                let mut gid = Gid::default();
                if !unsafe { bindings::rust_helper_audit_rule_gid_from_user(value, &mut gid) } {
                    error = -(bindings::EINVAL as c_int);
                    break;
                }
                unsafe { field_set_gid(field, gid) };
            }
            bindings::AUDIT_ARCH => unsafe {
                field_set_value(field, value);
                (*entry).rule.arch_f = field;
            },
            bindings::AUDIT_SUBJ_USER
            | bindings::AUDIT_SUBJ_ROLE
            | bindings::AUDIT_SUBJ_TYPE
            | bindings::AUDIT_SUBJ_SEN
            | bindings::AUDIT_SUBJ_CLR
            | bindings::AUDIT_OBJ_USER
            | bindings::AUDIT_OBJ_ROLE
            | bindings::AUDIT_OBJ_TYPE
            | bindings::AUDIT_OBJ_LEV_LOW
            | bindings::AUDIT_OBJ_LEV_HIGH => {
                let str = unsafe { string_unpack(&mut bufp, &mut remain, value as usize) };
                if is_error(str) {
                    error = ptr_err(str);
                    break;
                }
                unsafe {
                    (*entry).rule.buflen += value;
                    field_set_lsm_str(field, str);
                }
                if gate(Stage::BuildSecurity) {
                    error = -(bindings::ENOMEM as c_int);
                    break;
                }
                let init = unsafe { bindings::rust_helper_audit_rule_lsm_init(field, str) };
                if init == -(bindings::EINVAL as c_int) {
                    unsafe { bindings::rust_helper_audit_rule_warn_invalid_lsm(str) };
                    error = 0;
                } else if init != 0 {
                    error = init;
                    break;
                }
            }
            bindings::AUDIT_WATCH => {
                let str = unsafe { string_unpack(&mut bufp, &mut remain, value as usize) };
                if is_error(str) {
                    error = ptr_err(str);
                    break;
                }
                if gate(Stage::BuildWatch) {
                    unsafe { string_free(str) };
                    error = -(bindings::ENOMEM as c_int);
                    break;
                }
                let result = unsafe {
                    bindings::rust_helper_audit_rule_to_watch(
                        ptr::addr_of_mut!((*entry).rule),
                        str,
                        value as c_int,
                        operation,
                    )
                };
                if result != 0 {
                    unsafe { string_free(str) };
                    error = result;
                    break;
                }
                unsafe { (*entry).rule.buflen += value };
            }
            bindings::AUDIT_DIR => {
                let str = unsafe { string_unpack(&mut bufp, &mut remain, value as usize) };
                if is_error(str) {
                    error = ptr_err(str);
                    break;
                }
                if gate(Stage::BuildTree) {
                    unsafe { string_free(str) };
                    error = -(bindings::ENOMEM as c_int);
                    break;
                }
                let result = unsafe {
                    bindings::rust_helper_audit_rule_make_tree(
                        ptr::addr_of_mut!((*entry).rule),
                        str,
                        operation,
                    )
                };
                unsafe { string_free(str) };
                if result != 0 {
                    error = result;
                    break;
                }
                unsafe { (*entry).rule.buflen += value };
            }
            bindings::AUDIT_INODE => {
                unsafe { field_set_value(field, value) };
                let invalid = unsafe {
                    ((*entry).rule.listnr != bindings::AUDIT_FILTER_EXIT
                        && (*entry).rule.listnr != bindings::AUDIT_FILTER_URING_EXIT)
                        || !(*entry).rule.inode_f.is_null()
                        || !(*entry).rule.watch.is_null()
                        || !(*entry).rule.tree.is_null()
                        || (operation != bindings::Audit_equal
                            && operation != bindings::Audit_not_equal)
                };
                if invalid {
                    error = -(bindings::EINVAL as c_int);
                    break;
                }
                unsafe { (*entry).rule.inode_f = field };
            }
            bindings::AUDIT_FILTERKEY => {
                let existing = unsafe { (*entry).rule.filterkey };
                if !existing.is_null() || value > bindings::AUDIT_MAX_KEY_LEN {
                    error = -(bindings::EINVAL as c_int);
                    break;
                }
                let str = unsafe { string_unpack(&mut bufp, &mut remain, value as usize) };
                if is_error(str) {
                    error = ptr_err(str);
                    break;
                }
                unsafe {
                    (*entry).rule.buflen += value;
                    (*entry).rule.filterkey = str;
                }
            }
            bindings::AUDIT_EXE => {
                let existing = unsafe { (*entry).rule.exe };
                if !existing.is_null() || value > bindings::PATH_MAX {
                    error = -(bindings::EINVAL as c_int);
                    break;
                }
                let str = unsafe { string_unpack(&mut bufp, &mut remain, value as usize) };
                if is_error(str) {
                    error = ptr_err(str);
                    break;
                }
                if gate(Stage::BuildExec) {
                    unsafe { string_free(str) };
                    error = -(bindings::ENOMEM as c_int);
                    break;
                }
                let mark = unsafe {
                    bindings::rust_helper_audit_rule_alloc_mark(
                        ptr::addr_of_mut!((*entry).rule),
                        str,
                        value as c_int,
                        null_mut(),
                    )
                };
                if is_error(mark) {
                    unsafe { string_free(str) };
                    error = ptr_err(mark);
                    break;
                }
                unsafe {
                    (*entry).rule.buflen += value;
                    (*entry).rule.exe = mark;
                }
            }
            _ => unsafe { field_set_value(field, value) },
        }
    }

    if error == 0 && gate(Stage::BuildFinalize) {
        error = -(bindings::ENOMEM as c_int);
    }
    if error != 0 {
        let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
        if unsafe { !(*rule).tree.is_null() } {
            unsafe { bindings::rust_helper_audit_rule_put_tree((*rule).tree) };
        }
        if unsafe { !(*rule).exe.is_null() } {
            unsafe { bindings::rust_helper_audit_rule_remove_mark((*rule).exe) };
        }
        unsafe { free_rule(entry) };
        return error_ptr(error);
    }

    let inode_not_equal = unsafe {
        !(*entry).rule.inode_f.is_null() && (*(*entry).rule.inode_f).op == bindings::Audit_not_equal
    };
    if inode_not_equal {
        unsafe { (*entry).rule.inode_f = null_mut() };
    }
    entry
}

unsafe fn compare_rules(left: *mut Rule, right: *mut Rule) -> c_int {
    if unsafe {
        (*left).flags != (*right).flags
            || (*left).pflags != (*right).pflags
            || (*left).listnr != (*right).listnr
            || (*left).action != (*right).action
            || (*left).field_count != (*right).field_count
    } {
        return 1;
    }
    for index in 0..unsafe { (*left).field_count } {
        let left_field = unsafe { (*left).fields.add(index as usize) };
        let right_field = unsafe { (*right).fields.add(index as usize) };
        if unsafe {
            (*left_field).type_ != (*right_field).type_ || (*left_field).op != (*right_field).op
        } {
            return 1;
        }
        let field_type = unsafe { (*left_field).type_ };
        let different = if is_lsm_type(field_type) {
            unsafe { !string_equal(field_lsm_str(left_field), field_lsm_str(right_field)) }
        } else {
            match field_type {
                bindings::AUDIT_WATCH => unsafe {
                    !string_equal(
                        bindings::rust_helper_audit_rule_watch_path(left),
                        bindings::rust_helper_audit_rule_watch_path(right),
                    )
                },
                bindings::AUDIT_DIR => unsafe {
                    !string_equal(
                        bindings::rust_helper_audit_rule_tree_path(left),
                        bindings::rust_helper_audit_rule_tree_path(right),
                    )
                },
                bindings::AUDIT_FILTERKEY => unsafe {
                    !string_equal((*left).filterkey, (*right).filterkey)
                },
                bindings::AUDIT_EXE => unsafe {
                    !string_equal(
                        bindings::rust_helper_audit_rule_mark_path(left),
                        bindings::rust_helper_audit_rule_mark_path(right),
                    )
                },
                _ if is_uid_type(field_type) => unsafe {
                    field_uid_value(left_field) != field_uid_value(right_field)
                },
                _ if is_gid_type(field_type) => unsafe {
                    field_gid_value(left_field) != field_gid_value(right_field)
                },
                _ => unsafe { field_value(left_field) != field_value(right_field) },
            }
        };
        if different {
            return 1;
        }
    }
    for index in 0..bindings::AUDIT_BITMASK_SIZE as usize {
        if unsafe { (*left).mask[index] != (*right).mask[index] } {
            return 1;
        }
    }
    0
}

unsafe fn dupe_lsm_field(new_field: *mut Field, old_field: *mut Field) -> c_int {
    let old_str = unsafe { field_lsm_str(old_field) };
    unsafe {
        field_set_lsm_str(new_field, null_mut());
        (*new_field).__bindgen_anon_1.__bindgen_anon_1.lsm_rule = null_mut();
    }
    if old_str.is_null() || gate(Stage::DupeLsm) {
        return -(bindings::ENOMEM as c_int);
    }
    let lsm_str = unsafe { string_dup(old_str) };
    if lsm_str.is_null() {
        return -(bindings::ENOMEM as c_int);
    }
    unsafe { field_set_lsm_str(new_field, lsm_str) };
    let mut result = unsafe { bindings::rust_helper_audit_rule_lsm_init(new_field, lsm_str) };
    if result == -(bindings::EINVAL as c_int) {
        unsafe { bindings::rust_helper_audit_rule_warn_invalid_lsm(lsm_str) };
        result = 0;
    }
    result
}

unsafe fn find_rule(entry: *mut Entry, list_out: &mut *mut ListHead) -> *mut Entry {
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    let inode_f = unsafe { (*rule).inode_f };
    if !inode_f.is_null() {
        let head =
            unsafe { bindings::rust_helper_audit_rule_inode_head(u64::from(field_value(inode_f))) };
        *list_out = head;
        let mut node = unsafe { (*head).next };
        while node != head {
            let current = unsafe { bindings::rust_helper_audit_rule_entry_from_list(node) };
            if unsafe { compare_rules(ptr::addr_of_mut!((*current).rule), rule) } == 0 {
                return current;
            }
            node = unsafe { (*node).next };
        }
        return null_mut();
    }
    let watch = unsafe { (*rule).watch };
    if !watch.is_null() {
        for bucket in 0..bindings::AUDIT_INODE_BUCKETS {
            let head = unsafe { bindings::rust_helper_audit_rule_inode_bucket(bucket) };
            let mut node = unsafe { (*head).next };
            while node != head {
                let current = unsafe { bindings::rust_helper_audit_rule_entry_from_list(node) };
                if unsafe { compare_rules(ptr::addr_of_mut!((*current).rule), rule) } == 0 {
                    return current;
                }
                node = unsafe { (*node).next };
            }
        }
        return null_mut();
    }
    let listnr = unsafe { (*rule).listnr };
    let head = unsafe { bindings::rust_helper_audit_rule_filter_head(listnr) };
    *list_out = head;
    let mut node = unsafe { (*head).next };
    while node != head {
        let current = unsafe { bindings::rust_helper_audit_rule_entry_from_list(node) };
        if unsafe { compare_rules(ptr::addr_of_mut!((*current).rule), rule) } == 0 {
            return current;
        }
        node = unsafe { (*node).next };
    }
    null_mut()
}

unsafe fn duplicate(old: *mut Rule, ctx: *mut WatchCtx) -> *mut Entry {
    let count = unsafe { (*old).field_count };
    if gate(Stage::DupeInit) {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    let entry = unsafe { bindings::rust_helper_audit_rule_entry_alloc(count) };
    if entry.is_null() {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    unsafe {
        (*rule).flags = (*old).flags;
        (*rule).pflags = (*old).pflags;
        (*rule).listnr = (*old).listnr;
        (*rule).action = (*old).action;
        for index in 0..bindings::AUDIT_BITMASK_SIZE as usize {
            (*rule).mask[index] = (*old).mask[index];
        }
        (*rule).prio = (*old).prio;
        (*rule).buflen = (*old).buflen;
        (*rule).inode_f = (*old).inode_f;
        (*rule).field_count = (*old).field_count;
        (*rule).tree = (*old).tree;
        if count != 0 {
            ptr::copy_nonoverlapping((*old).fields, (*rule).fields, count as usize);
        }
    }

    for index in 0..count {
        let new_field = unsafe { (*rule).fields.add(index as usize) };
        let old_field = unsafe { (*old).fields.add(index as usize) };
        let field_type = unsafe { (*new_field).type_ };
        let mut error = 0;
        if is_lsm_type(field_type) {
            unsafe {
                field_set_lsm_str(new_field, null_mut());
                (*new_field).__bindgen_anon_1.__bindgen_anon_1.lsm_rule = null_mut();
            }
            error = unsafe { dupe_lsm_field(new_field, old_field) };
        } else if field_type == bindings::AUDIT_FILTERKEY {
            if gate(Stage::DupeKey) {
                error = -(bindings::ENOMEM as c_int);
            } else {
                let key = unsafe { string_dup((*old).filterkey) };
                if key.is_null() {
                    error = -(bindings::ENOMEM as c_int);
                } else {
                    unsafe { (*rule).filterkey = key };
                }
            }
        } else if field_type == bindings::AUDIT_EXE {
            if gate(Stage::DupeExe) {
                error = -(bindings::ENOMEM as c_int);
            } else {
                error = unsafe { bindings::rust_helper_audit_rule_dupe_exe(rule, old, ctx) };
            }
        }
        if error != 0 {
            if unsafe { !(*rule).exe.is_null() } {
                unsafe { bindings::rust_helper_audit_rule_remove_mark((*rule).exe) };
            }
            unsafe { free_rule(entry) };
            return error_ptr(error);
        }
    }

    let old_watch = unsafe { (*old).watch };
    if !old_watch.is_null() {
        unsafe {
            bindings::rust_helper_audit_rule_get_watch(old_watch);
            (*rule).watch = old_watch;
        }
    }
    entry
}

fn match_signal(entry: *mut Entry) -> bool {
    let rule = unsafe { &(*entry).rule };
    let arch = rule.arch_f;
    if arch.is_null() {
        let mask = rule.mask.as_ptr();
        let signal = unsafe {
            bindings::rust_helper_audit_rule_class_bits(bindings::AUDIT_CLASS_SIGNAL, mask)
        };
        let signal32 = unsafe {
            bindings::rust_helper_audit_rule_class_bits(bindings::AUDIT_CLASS_SIGNAL_32, mask)
        };
        return signal != 0 && signal32 != 0;
    }
    let classification = unsafe {
        bindings::rust_helper_audit_rule_classify_arch((*arch).__bindgen_anon_1.val as c_int)
    };
    let class = match classification {
        0 => bindings::AUDIT_CLASS_SIGNAL,
        1 => bindings::AUDIT_CLASS_SIGNAL_32,
        _ => return true,
    };
    unsafe { bindings::rust_helper_audit_rule_class_bits(class, rule.mask.as_ptr()) != 0 }
}

fn dont_count(listnr: u32) -> bool {
    matches!(
        listnr,
        bindings::AUDIT_FILTER_USER | bindings::AUDIT_FILTER_EXCLUDE | bindings::AUDIT_FILTER_FS
    )
}

unsafe fn account_add(entry: *mut Entry) {
    let listnr = unsafe { (*entry).rule.listnr };
    if !dont_count(listnr) {
        unsafe { bindings::rust_helper_audit_rule_count_inc() };
    }
    if !match_signal(entry) {
        unsafe { bindings::rust_helper_audit_rule_signal_count_inc() };
    }
}

unsafe fn account_del(entry: *mut Entry) {
    let listnr = unsafe { (*entry).rule.listnr };
    if !dont_count(listnr) {
        unsafe { bindings::rust_helper_audit_rule_count_dec() };
    }
    if !match_signal(entry) {
        unsafe { bindings::rust_helper_audit_rule_signal_count_dec() };
    }
}

unsafe fn add_rule(entry: *mut Entry) -> c_int {
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    let watch = unsafe { (*rule).watch };
    let tree = unsafe { (*rule).tree };
    if gate(Stage::AddFind) {
        if !tree.is_null() {
            unsafe { bindings::rust_helper_audit_rule_put_tree(tree) };
        }
        return -(bindings::ENOMEM as c_int);
    }
    unsafe { bindings::rust_helper_audit_rule_lock() };
    let mut list: *mut ListHead = null_mut();
    let duplicate = unsafe { find_rule(entry, &mut list) };
    if !duplicate.is_null() {
        unsafe { bindings::rust_helper_audit_rule_unlock() };
        if !tree.is_null() {
            unsafe { bindings::rust_helper_audit_rule_put_tree(tree) };
        }
        return -(bindings::EEXIST as c_int);
    }
    if !watch.is_null() {
        if gate(Stage::AddWatch) {
            unsafe {
                bindings::rust_helper_audit_rule_unlock();
                if !tree.is_null() {
                    bindings::rust_helper_audit_rule_put_tree(tree);
                }
            }
            return -(bindings::ENOMEM as c_int);
        }
        let result = unsafe { bindings::rust_helper_audit_rule_add_watch(rule, &mut list) };
        if result != 0 {
            unsafe { bindings::rust_helper_audit_rule_unlock() };
            if !tree.is_null() {
                unsafe { bindings::rust_helper_audit_rule_put_tree(tree) };
            }
            return result;
        }
    }
    if !tree.is_null() {
        if gate(Stage::AddTree) {
            unsafe {
                bindings::rust_helper_audit_rule_unlock();
                bindings::rust_helper_audit_rule_put_tree(tree);
            }
            return -(bindings::ENOMEM as c_int);
        }
        let result = unsafe { bindings::rust_helper_audit_rule_add_tree_rule(rule) };
        if result != 0 {
            unsafe { bindings::rust_helper_audit_rule_unlock() };
            return result;
        }
    }

    let listnr = unsafe { (*rule).listnr };
    let prepend = unsafe { (*rule).flags & bindings::AUDIT_FILTER_PREPEND } != 0;
    unsafe { (*rule).prio = u64::MAX };
    if listnr == bindings::AUDIT_FILTER_EXIT || listnr == bindings::AUDIT_FILTER_URING_EXIT {
        let priority = if prepend {
            PRIO_HIGH.fetch_add(1, Ordering::Relaxed) + 1
        } else {
            PRIO_LOW.fetch_sub(1, Ordering::Relaxed) - 1
        };
        unsafe { (*rule).prio = priority };
    }

    let rules_head = unsafe { bindings::rust_helper_audit_rule_rules_head(listnr) };
    if prepend {
        unsafe {
            bindings::rust_helper_audit_rule_list_add(ptr::addr_of_mut!((*rule).list), rules_head);
            bindings::rust_helper_audit_rule_list_add_rcu(ptr::addr_of_mut!((*entry).list), list);
            (*rule).flags &= !bindings::AUDIT_FILTER_PREPEND;
        }
    } else {
        unsafe {
            bindings::rust_helper_audit_rule_list_add_tail(
                ptr::addr_of_mut!((*rule).list),
                rules_head,
            );
            bindings::rust_helper_audit_rule_list_add_tail_rcu(
                ptr::addr_of_mut!((*entry).list),
                list,
            );
        }
    }
    unsafe {
        account_add(entry);
        bindings::rust_helper_audit_rule_unlock();
    }
    0
}

unsafe fn delete_rule(entry: *mut Entry) -> c_int {
    if gate(Stage::DeleteFind) {
        return -(bindings::ENOMEM as c_int);
    }
    unsafe { bindings::rust_helper_audit_rule_lock() };
    let mut list: *mut ListHead = null_mut();
    let existing = unsafe { find_rule(entry, &mut list) };
    if existing.is_null() {
        unsafe { bindings::rust_helper_audit_rule_unlock() };
        return -(bindings::ENOENT as c_int);
    }
    let existing_rule = unsafe { ptr::addr_of_mut!((*existing).rule) };
    unsafe {
        bindings::rust_helper_audit_rule_list_del_rcu(ptr::addr_of_mut!((*existing).list));
        bindings::rust_helper_audit_rule_list_del(ptr::addr_of_mut!((*existing_rule).list));
        bindings::rust_helper_audit_rule_synchronize_rcu();
        if !(*existing_rule).watch.is_null() {
            bindings::rust_helper_audit_rule_remove_watch_rule(existing_rule);
        }
        if !(*existing_rule).tree.is_null() {
            bindings::rust_helper_audit_rule_remove_tree_rule(existing_rule);
        }
        if !(*existing_rule).exe.is_null() {
            bindings::rust_helper_audit_rule_remove_mark_rule(existing_rule);
        }
        account_del(entry);
        bindings::rust_helper_audit_rule_call_rcu(existing);
        bindings::rust_helper_audit_rule_unlock();
    }
    0
}

fn update_entry(rule: *mut Rule) -> c_int {
    if unsafe { !bindings::rust_helper_audit_rule_lsm_known(&*rule) } {
        return 0;
    }
    if gate(Stage::UpdateDupe) {
        return -(bindings::ENOMEM as c_int);
    }
    let entry = unsafe { bindings::rust_helper_audit_rule_entry_from_rule(rule) };
    let new_entry = unsafe { duplicate(rule, null_mut()) };
    let exe = unsafe { (*rule).exe };
    if !exe.is_null() {
        unsafe { bindings::rust_helper_audit_rule_remove_mark(exe) };
    }
    let mut error = 0;
    if is_error(new_entry) {
        error = ptr_err(new_entry);
        unsafe {
            bindings::rust_helper_audit_rule_panic_update();
            if !(*rule).watch.is_null() {
                bindings::rust_helper_audit_rule_remove_watch_rule(rule);
            } else if !(*rule).tree.is_null() {
                bindings::rust_helper_audit_rule_remove_tree_rule(rule);
            }
            bindings::rust_helper_audit_rule_list_del_rcu(ptr::addr_of_mut!((*entry).list));
            bindings::rust_helper_audit_rule_list_del(ptr::addr_of_mut!((*rule).list));
        }
    } else {
        let new_rule = unsafe { ptr::addr_of_mut!((*new_entry).rule) };
        unsafe {
            if !(*rule).watch.is_null() || !(*rule).tree.is_null() {
                bindings::rust_helper_audit_rule_list_replace_init(
                    ptr::addr_of_mut!((*rule).rlist),
                    ptr::addr_of_mut!((*new_rule).rlist),
                );
            }
            bindings::rust_helper_audit_rule_list_replace_rcu(
                ptr::addr_of_mut!((*entry).list),
                ptr::addr_of_mut!((*new_entry).list),
            );
            bindings::rust_helper_audit_rule_list_replace(
                ptr::addr_of_mut!((*rule).list),
                ptr::addr_of_mut!((*new_rule).list),
            );
        }
    }
    unsafe { bindings::rust_helper_audit_rule_call_rcu(entry) };
    error
}

/// Applies an audit rule add or delete request.
///
/// # Safety
///
/// `data` must contain a readable `struct audit_rule_data` payload of at
/// least `datasz` bytes when the add or delete operation is selected.
#[export]
unsafe extern "C" fn audit_rule_change(
    type_: c_int,
    _seq: c_int,
    data: *mut c_void,
    datasz: usize,
) -> c_int {
    if gate(Stage::RuleChangeEntry) {
        return -(bindings::ENOMEM as c_int);
    }
    let entry: *mut Entry;
    let action: &[u8];
    let error;
    match type_ as u32 {
        bindings::AUDIT_ADD_RULE => {
            entry = unsafe { data_to_entry(data.cast::<RuleData>(), datasz) };
            if is_error(entry) {
                return ptr_err(entry);
            }
            error = unsafe { add_rule(entry) };
            action = b"add_rule\0";
        }
        bindings::AUDIT_DEL_RULE => {
            entry = unsafe { data_to_entry(data.cast::<RuleData>(), datasz) };
            if is_error(entry) {
                return ptr_err(entry);
            }
            error = unsafe { delete_rule(entry) };
            action = b"remove_rule\0";
        }
        _ => {
            unsafe { bindings::rust_helper_audit_rule_warn_bad_type() };
            return -(bindings::EINVAL as c_int);
        }
    }
    let rule = unsafe { ptr::addr_of_mut!((*entry).rule) };
    unsafe {
        bindings::rust_helper_audit_rule_log_change(
            action.as_ptr().cast(),
            rule,
            c_int::from(error == 0),
        );
    }
    if error != 0 || type_ as u32 == bindings::AUDIT_DEL_RULE {
        unsafe {
            if type_ as u32 == bindings::AUDIT_DEL_RULE && !(*rule).tree.is_null() {
                bindings::rust_helper_audit_rule_put_tree((*rule).tree);
            }
            if !(*rule).exe.is_null() {
                bindings::rust_helper_audit_rule_remove_mark((*rule).exe);
            }
            free_rule(entry);
        }
    }
    error
}

/// Deletes an existing audit rule entry.
///
/// # Safety
///
/// `entry` must be a temporary rule entry owned by the caller and match at
/// most one published rule. The caller retains ownership of `entry`.
#[export]
unsafe extern "C" fn audit_del_rule(entry: *mut Entry) -> c_int {
    if gate(Stage::DelEntry) {
        return -(bindings::ENOMEM as c_int);
    }
    unsafe { delete_rule(entry) }
}

/// Duplicates an audit rule with deep ownership of mutable fields.
///
/// # Safety
///
/// `old` must remain live until the returned entry is published or freed. A
/// non-null `ctx` must remain valid for executable-mark duplication.
#[export]
unsafe extern "C" fn audit_dupe_rule(old: *mut Rule, ctx: *mut WatchCtx) -> *mut Entry {
    if gate(Stage::DupeEntry) {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    unsafe { duplicate(old, ctx) }
}

/// Completes deferred release of an audit rule entry.
///
/// # Safety
///
/// `head` must be the embedded RCU head of an unlinked `struct audit_entry`.
#[export]
unsafe extern "C" fn audit_free_rule_rcu(head: *mut RcuHead) {
    if gate(Stage::FreeRcuEntry) {
        return;
    }
    let entry = unsafe { bindings::rust_helper_audit_rule_entry_from_rcu(head) };
    if gate(Stage::FreeStorage) {
        return;
    }
    unsafe { free_rule(entry) };
}

/// Refreshes LSM-owned state in all published audit rules.
///
/// # Safety
///
/// This entry must run from process context. It acquires the retained
/// `audit_filter_mutex` before reading or replacing published rules.
#[export]
unsafe extern "C" fn audit_update_lsm_rules() -> c_int {
    if gate(Stage::UpdateEntry) {
        return -(bindings::ENOMEM as c_int);
    }
    let mut first_error = 0;
    unsafe { bindings::rust_helper_audit_rule_lock() };
    for listnr in 0..bindings::AUDIT_NR_FILTERS {
        let head = unsafe { bindings::rust_helper_audit_rule_rules_head(listnr) };
        let mut node = unsafe { (*head).next };
        while node != head {
            let rule = unsafe { bindings::rust_helper_audit_rule_rule_from_list(node) };
            node = unsafe { (*node).next };
            let error = update_entry(rule);
            if first_error == 0 {
                first_error = error;
            }
        }
    }
    unsafe { bindings::rust_helper_audit_rule_unlock() };
    first_error
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
/// Resets native audit-rule stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_rule_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_rule_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_rule_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_rule_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)]
/// Observes one declared stage without running a production entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_rule_state_test_simulate_failure(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return -(bindings::EINVAL as c_int);
    }
    record(STAGE_VALUES[stage as usize]);
    if failure_requested(STAGE_VALUES[stage as usize]) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        -(bindings::ENOMEM as c_int)
    } else {
        -(bindings::EINVAL as c_int)
    }
}
