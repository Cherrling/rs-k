// SPDX-License-Identifier: GPL-2.0-only

//! Native filesystem-context creation, parsing, and teardown state.
//!
//! Rust directly defines context creation, parameter parsing, common flag and
//! source selection, monolithic parsing, duplication, root handoff, cleanup,
//! reinitialization, and final release. C retains the shared layouts, ordinary
//! allocation and reference primitives, callback and security boundaries, the
//! complete fallback, and the variadic logging entry.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use macros::export;

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Context = bindings::fs_context;
type Cred = bindings::cred;
type Dentry = bindings::dentry;
type FileSystemType = bindings::file_system_type;
type Gfp = bindings::gfp_t;
type Log = bindings::fc_log;
type Net = bindings::net;
type Parameter = bindings::fs_parameter;
type Qstr = bindings::qstr;
type Separator = unsafe extern "C" fn(options: *mut *mut c_char) -> *mut c_char;
type UserNamespace = bindings::user_namespace;

const GFP_KERNEL: Gfp = bindings::GFP_KERNEL;
const GFP_KERNEL_ACCOUNT: Gfp = bindings::GFP_KERNEL_ACCOUNT;
const SB_NOUSER: usize = bindings::RUST_FS_CONTEXT_SB_NOUSER as usize;

const PURPOSE_MOUNT: bindings::fs_context_purpose =
    bindings::fs_context_purpose_FS_CONTEXT_FOR_MOUNT;
const PURPOSE_SUBMOUNT: bindings::fs_context_purpose =
    bindings::fs_context_purpose_FS_CONTEXT_FOR_SUBMOUNT;
const PURPOSE_RECONFIGURE: bindings::fs_context_purpose =
    bindings::fs_context_purpose_FS_CONTEXT_FOR_RECONFIGURE;

const PHASE_AWAITING_RECONF: bindings::fs_context_phase =
    bindings::fs_context_phase_FS_CONTEXT_AWAITING_RECONF;
const PHASE_RECONF_PARAMS: bindings::fs_context_phase =
    bindings::fs_context_phase_FS_CONTEXT_RECONF_PARAMS;
const PHASE_FAILED: bindings::fs_context_phase = bindings::fs_context_phase_FS_CONTEXT_FAILED;

const VALUE_STRING: bindings::fs_value_type = bindings::fs_value_type_fs_value_is_string;
const VALUE_FLAG: bindings::fs_value_type = bindings::fs_value_type_fs_value_is_flag;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const ENOPARAM: c_int = -(bindings::ENOPARAM as c_int);

const SOURCE: &[u8] = b"source\0";
const UNNAMED_PARAMETER: &[u8] = b"Unnamed parameter\n\0";
const NON_STRING_SOURCE: &[u8] = b"Non-string source\0";
const MULTIPLE_SOURCES: &[u8] = b"Multiple sources\0";
const COMMA: &[u8] = b",\0";

const STAGE_ENTRY: u32 = bindings::RUST_FS_CONTEXT_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_FS_CONTEXT_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_FS_CONTEXT_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_FS_CONTEXT_TEST_STAGE_COMPLETE;

const TRACE_ALLOC_OBJECT: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_ALLOC_OBJECT;
const TRACE_INIT_MUTEX: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_INIT_MUTEX;
const TRACE_CURRENT_CRED: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_CURRENT_CRED;
const TRACE_CURRENT_NET: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_CURRENT_NET;
const TRACE_GET_FILESYSTEM: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_GET_FILESYSTEM;
const TRACE_GET_USER_NS: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_GET_USER_NS;
const TRACE_INC_ACTIVE: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_INC_ACTIVE;
const TRACE_GET_DENTRY: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_GET_DENTRY;
const TRACE_INIT_CALLBACK: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_INIT_CALLBACK;
const TRACE_DUP_OBJECT: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_DUP_OBJECT;
const TRACE_GET_CRED: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_GET_CRED;
const TRACE_GET_LOG_REF: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_GET_LOG_REF;
const TRACE_DUP_CALLBACK: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_DUP_CALLBACK;
const TRACE_SECURITY_DUP: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_SECURITY_DUP;
const TRACE_SOURCE_TAKE: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_SOURCE_TAKE;
const TRACE_INVALID_LOG: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_INVALID_LOG;
const TRACE_LSM_OPTIONS: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_LSM_OPTIONS;
const TRACE_PARSE_PARAM: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_PARSE_PARAM;
const TRACE_SOURCE_FALLBACK: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_SOURCE_FALLBACK;
const TRACE_ROOT_RELEASE: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_ROOT_RELEASE;
const TRACE_FREE_CALLBACK: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_FREE_CALLBACK;
const TRACE_SECURITY_FREE: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_SECURITY_FREE;
const TRACE_PUT_REFS: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_PUT_REFS;
const TRACE_PUT_LOG: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_PUT_LOG;
const TRACE_FINAL_FREE: u32 = bindings::RUST_FS_CONTEXT_TEST_TRACE_FINAL_FREE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Source = bindings::RUST_FS_CONTEXT_TEST_ENTRY_SOURCE,
    Param = bindings::RUST_FS_CONTEXT_TEST_ENTRY_PARAM,
    Qstr = bindings::RUST_FS_CONTEXT_TEST_ENTRY_QSTR,
    MonolithicSep = bindings::RUST_FS_CONTEXT_TEST_ENTRY_MONOLITHIC_SEP,
    GenericMonolithic = bindings::RUST_FS_CONTEXT_TEST_ENTRY_GENERIC_MONOLITHIC,
    ForMount = bindings::RUST_FS_CONTEXT_TEST_ENTRY_FOR_MOUNT,
    ForReconfigure = bindings::RUST_FS_CONTEXT_TEST_ENTRY_FOR_RECONFIGURE,
    ForSubmount = bindings::RUST_FS_CONTEXT_TEST_ENTRY_FOR_SUBMOUNT,
    DropLocked = bindings::RUST_FS_CONTEXT_TEST_ENTRY_DROP_LOCKED,
    Dup = bindings::RUST_FS_CONTEXT_TEST_ENTRY_DUP,
    Put = bindings::RUST_FS_CONTEXT_TEST_ENTRY_PUT,
    ParseMountData = bindings::RUST_FS_CONTEXT_TEST_ENTRY_PARSE_MOUNT_DATA,
    Clean = bindings::RUST_FS_CONTEXT_TEST_ENTRY_CLEAN,
    Finish = bindings::RUST_FS_CONTEXT_TEST_ENTRY_FINISH,
}

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_FS_CONTEXT_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_FS_CONTEXT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 256;
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: Reading the current task address is valid in task context.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !capture_matches() || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32 {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

fn allocation_error(error: c_int) -> *mut Context {
    // SAFETY: Constructing an ERR_PTR value does not dereference memory.
    unsafe { bindings::ERR_PTR(error as c_long).cast() }
}

unsafe fn alloc_object(gfp: Gfp) -> *mut Context {
    // SAFETY: The caller supplies a valid allocation policy in process context.
    unsafe { bindings::rust_helper_fs_context_alloc_object(gfp) }
}

unsafe fn dup_object(src: *const Context, gfp: Gfp) -> *mut Context {
    // SAFETY: The caller holds a live context and supplies a valid GFP policy.
    unsafe { bindings::rust_helper_fs_context_dup_object(src, gfp) }
}

unsafe fn free_memory(ptr: *mut c_void) {
    // SAFETY: The caller transfers one allocation or a null pointer.
    unsafe { bindings::rust_helper_fs_context_free_memory(ptr) };
}

unsafe fn init_mutex(fc: *mut Context) {
    // SAFETY: The caller supplies a newly allocated, live context.
    unsafe { bindings::rust_helper_fs_context_init_mutex(fc) };
}

unsafe fn current_cred() -> *const Cred {
    // SAFETY: The caller runs in task context.
    unsafe { bindings::rust_helper_fs_context_get_current_cred() }
}

unsafe fn get_cred(cred: *const Cred) {
    // SAFETY: The caller holds one live credential reference.
    unsafe { bindings::rust_helper_fs_context_get_cred(cred) };
}

unsafe fn put_cred(cred: *const Cred) {
    // SAFETY: The caller transfers one live credential reference.
    unsafe { bindings::rust_helper_fs_context_put_cred(cred) };
}

unsafe fn current_net() -> *mut Net {
    // SAFETY: The caller runs in task context with a live network namespace.
    unsafe { bindings::rust_helper_fs_context_get_current_net() }
}

unsafe fn get_net(net: *mut Net) {
    // SAFETY: The caller holds one live network namespace reference.
    unsafe { bindings::rust_helper_fs_context_get_net(net) };
}

unsafe fn put_net(net: *mut Net) {
    // SAFETY: The caller transfers one live network namespace reference.
    unsafe { bindings::rust_helper_fs_context_put_net(net) };
}

unsafe fn get_user_ns(ns: *mut UserNamespace) -> *mut UserNamespace {
    // SAFETY: The caller holds one live user namespace reference.
    unsafe { bindings::rust_helper_fs_context_get_user_ns(ns) }
}

unsafe fn put_user_ns(ns: *mut UserNamespace) {
    // SAFETY: The caller transfers one live user namespace reference.
    unsafe { bindings::rust_helper_fs_context_put_user_ns(ns) };
}

unsafe fn get_dentry(dentry: *mut Dentry) -> *mut Dentry {
    // SAFETY: The caller supplies a live dentry.
    unsafe { bindings::rust_helper_fs_context_get_dentry(dentry) }
}

unsafe fn inc_super_active(reference: *mut Dentry) {
    // SAFETY: The caller supplies a live dentry with a live superblock.
    unsafe { bindings::rust_helper_fs_context_inc_super_active(reference) };
}

unsafe fn get_log_ref(log: *mut Log) {
    // SAFETY: The caller holds one live fc_log reference.
    unsafe { bindings::rust_helper_fs_context_get_log_ref(log) };
}

unsafe fn dec_log_ref(log: *mut Log) -> bool {
    // SAFETY: The caller transfers one live fc_log reference.
    unsafe { bindings::rust_helper_fs_context_dec_log_ref(log) }
}

unsafe fn set_flag_token(key: *const c_char) -> c_uint {
    // SAFETY: The caller supplies a live NUL-terminated parameter key.
    unsafe { bindings::rust_helper_fs_context_set_flag_token(key) }
}

unsafe fn clear_flag_token(key: *const c_char) -> c_uint {
    // SAFETY: The caller supplies a live NUL-terminated parameter key.
    unsafe { bindings::rust_helper_fs_context_clear_flag_token(key) }
}

unsafe fn dup_qstr(value: *const Qstr, gfp: Gfp) -> *mut c_char {
    // SAFETY: The caller supplies a live qstr and valid allocation policy.
    unsafe { bindings::rust_helper_fs_context_dup_qstr(value, gfp) }
}

unsafe fn value_qstr(value: *const c_char) -> Qstr {
    // SAFETY: The caller supplies a live NUL-terminated parameter value.
    unsafe { bindings::rust_helper_fs_context_value_qstr(value) }
}

unsafe fn log_invalid(fc: *mut Context, message: *const c_char) {
    trace(TRACE_INVALID_LOG);
    // SAFETY: The caller supplies a live context and NUL-terminated message.
    unsafe { bindings::rust_helper_fs_context_log_invalid(fc, message) };
}

unsafe fn log_unknown(fc: *mut Context, param: *mut Parameter) {
    trace(TRACE_INVALID_LOG);
    // SAFETY: The caller supplies a live context and named parameter.
    unsafe { bindings::rust_helper_fs_context_log_unknown(fc, param) };
}

unsafe fn call_free_callback(fc: *mut Context) {
    if !unsafe { (*fc).need_free() } {
        return;
    }
    let ops = unsafe { (*fc).ops };
    if ops.is_null() {
        return;
    }
    // SAFETY: The context owns this callback contract while need_free is set.
    if let Some(callback) = unsafe { (*ops).free } {
        trace(TRACE_FREE_CALLBACK);
        // SAFETY: The callback accepts the live context being cleaned or freed.
        unsafe { callback(fc) };
    }
}

unsafe fn call_init_callback(fc: *mut Context) -> c_int {
    let fs_type = unsafe { (*fc).fs_type };
    if fs_type.is_null() {
        return EINVAL;
    }
    // SAFETY: A live filesystem type supplies the retained initialization ABI.
    if let Some(callback) = unsafe { (*fs_type).init_fs_context } {
        trace(TRACE_INIT_CALLBACK);
        // SAFETY: The callback accepts a newly allocated live context.
        return unsafe { callback(fc) };
    }
    EINVAL
}

unsafe fn parse_param_callback(fc: *mut Context, param: *mut Parameter) -> Option<c_int> {
    let ops = unsafe { (*fc).ops };
    if ops.is_null() {
        return None;
    }
    // SAFETY: Operations remain valid for the live context lifetime.
    let callback = unsafe { (*ops).parse_param }?;
    trace(TRACE_PARSE_PARAM);
    // SAFETY: The callback accepts the live context and parameter.
    Some(unsafe { callback(fc, param) })
}

unsafe fn dup_callback(fc: *mut Context, src_fc: *mut Context) -> Option<c_int> {
    let ops = unsafe { (*fc).ops };
    if ops.is_null() {
        return None;
    }
    // SAFETY: Operations remain valid for the copied context lifetime.
    let callback = unsafe { (*ops).dup }?;
    trace(TRACE_DUP_CALLBACK);
    // SAFETY: The callback accepts the copied and source live contexts.
    Some(unsafe { callback(fc, src_fc) })
}

unsafe fn put_context_log(fc: *mut Context) {
    let log = unsafe { (*fc).log.log };
    if log.is_null() {
        return;
    }
    trace(TRACE_PUT_LOG);
    if !unsafe { dec_log_ref(log) } {
        return;
    }
    unsafe { (*fc).log.log = ptr::null_mut() };
    for index in 0..8 {
        let mask = 1u8 << index;
        // SAFETY: The final log owner drains entries marked as allocated.
        if unsafe { (*log).need_free & mask != 0 } {
            let buffer = unsafe { (*log).buffer[index] };
            unsafe { free_memory(buffer.cast()) };
        }
    }
    unsafe { free_memory(log.cast()) };
}

unsafe fn release_root(fc: *mut Context) {
    let root = unsafe { (*fc).root };
    if root.is_null() {
        return;
    }
    let sb = unsafe { (*root).d_sb };
    trace(TRACE_ROOT_RELEASE);
    // SAFETY: The context owns the dentry reference and superblock activation.
    unsafe {
        bindings::dput(root);
        (*fc).root = ptr::null_mut();
        bindings::deactivate_super(sb);
    };
}

unsafe fn put_context_inner(fc: *mut Context) {
    unsafe { release_root(fc) };
    unsafe { call_free_callback(fc) };
    trace(TRACE_SECURITY_FREE);
    // SAFETY: The context owns its LSM option pointer.
    unsafe {
        bindings::security_free_mnt_opts(ptr::addr_of_mut!((*fc).security));
    };
    trace(TRACE_PUT_REFS);
    unsafe {
        put_net((*fc).net_ns);
        put_user_ns((*fc).user_ns);
        put_cred((*fc).cred);
    };
    unsafe { put_context_log(fc) };
    unsafe {
        bindings::put_filesystem((*fc).fs_type);
        let source = (*fc).source;
        if !source.is_null() {
            free_memory(source as *mut c_void);
        }
        (*fc).source = ptr::null();
        trace(TRACE_FINAL_FREE);
        free_memory(fc.cast());
    };
}

unsafe fn parse_source_inner(fc: *mut Context, param: *mut Parameter) -> c_int {
    let key = unsafe { (*param).key };
    if key.is_null() {
        unsafe {
            log_invalid(fc, UNNAMED_PARAMETER.as_ptr().cast());
        };
        return EINVAL;
    }
    // SAFETY: Both pointers are live NUL-terminated C strings.
    if unsafe { bindings::strcmp(key, SOURCE.as_ptr().cast()) } != 0 {
        return ENOPARAM;
    }
    // SAFETY: The caller supplies a live parameter.
    if unsafe { (*param).type_() } != VALUE_STRING {
        unsafe {
            log_invalid(fc, NON_STRING_SOURCE.as_ptr().cast());
        };
        return EINVAL;
    }
    // SAFETY: The caller holds a live source field and parameter.
    if !unsafe { (*fc).source }.is_null() {
        unsafe {
            log_invalid(fc, MULTIPLE_SOURCES.as_ptr().cast());
        };
        return EINVAL;
    }
    trace(TRACE_SOURCE_TAKE);
    // SAFETY: The context takes the parameter's string ownership.
    unsafe {
        (*fc).source = (*param).__bindgen_anon_1.string.cast_const();
        (*param).__bindgen_anon_1.string = ptr::null_mut();
    };
    0
}

unsafe fn parse_param_inner(fc: *mut Context, param: *mut Parameter) -> c_int {
    let key = unsafe { (*param).key };
    if key.is_null() {
        unsafe {
            log_invalid(fc, UNNAMED_PARAMETER.as_ptr().cast());
        };
        return EINVAL;
    }

    let token = unsafe { set_flag_token(key) };
    if token != 0 {
        // SAFETY: The caller supplies a live context for common flag parsing.
        unsafe {
            (*fc).sb_flags |= token;
            (*fc).sb_flags_mask |= token;
        };
        return 0;
    }

    let token = unsafe { clear_flag_token(key) };
    if token != 0 {
        // SAFETY: The caller supplies a live context for common flag parsing.
        unsafe {
            (*fc).sb_flags &= !token;
            (*fc).sb_flags_mask |= token;
        };
        return 0;
    }

    // SAFETY: The active LSM hooks accept the live context and parameter.
    let ret = unsafe { bindings::security_fs_context_parse_param(fc, param) };
    if ret != ENOPARAM {
        return ret;
    }

    if let Some(ret) = unsafe { parse_param_callback(fc, param) } {
        if ret != ENOPARAM {
            return ret;
        }
    }

    trace(TRACE_SOURCE_FALLBACK);
    let ret = unsafe { parse_source_inner(fc, param) };
    if ret != ENOPARAM {
        return ret;
    }

    unsafe { log_unknown(fc, param) };
    EINVAL
}

unsafe fn parse_qstr_inner(fc: *mut Context, key: *const c_char, value: *const Qstr) -> c_int {
    let mut param = Parameter {
        key,
        size: 0,
        ..Default::default()
    };

    if value.is_null() {
        param.set_type(VALUE_FLAG);
    } else {
        let len = unsafe { (*value).__bindgen_anon_1.__bindgen_anon_1.len as usize };
        let string = unsafe { dup_qstr(value, GFP_KERNEL) };
        if string.is_null() {
            return ENOMEM;
        }
        param.set_type(VALUE_STRING);
        param.size = len;
        param.__bindgen_anon_1.string = string;
    }

    let ret = unsafe { parse_param_inner(fc, &mut param) };
    // SAFETY: A transferred string is cleared by the source parser. Any
    // remaining allocation belongs to this temporary parameter.
    unsafe {
        free_memory(param.__bindgen_anon_1.string.cast());
    };
    ret
}

unsafe fn parse_string_inner(fc: *mut Context, key: *const c_char, value: *const c_char) -> c_int {
    if value.is_null() {
        return unsafe { parse_qstr_inner(fc, key, ptr::null()) };
    }
    let qstr = unsafe { value_qstr(value) };
    unsafe { parse_qstr_inner(fc, key, &qstr) }
}

unsafe fn parse_monolithic_inner(fc: *mut Context, data: *mut c_void, sep: Separator) -> c_int {
    let mut options = data.cast::<c_char>();
    if options.is_null() {
        return 0;
    }

    trace(TRACE_LSM_OPTIONS);
    // SAFETY: The caller supplies a live context and mutable option string.
    let ret =
        unsafe { bindings::security_sb_eat_lsm_opts(options, ptr::addr_of_mut!((*fc).security)) };
    if ret != 0 {
        return ret;
    }

    let mut ret = 0;
    loop {
        // SAFETY: The retained separator owns the mutable option pointer.
        let key = unsafe { sep(&mut options) };
        if key.is_null() {
            break;
        }
        // SAFETY: The separator returns a live option string or null.
        if unsafe { *key } == 0 {
            continue;
        }

        // SAFETY: The option string is a live NUL-terminated mutable buffer.
        let equal = unsafe { bindings::strchr(key, c_int::from(b'=')) };
        let mut value = ptr::null_mut();
        if !equal.is_null() {
            if equal == key {
                continue;
            }
            // SAFETY: The equal sign belongs to this caller-owned option string.
            unsafe {
                *equal = 0;
                value = equal.add(1);
            };
        }
        ret = unsafe { parse_string_inner(fc, key, value) };
        if ret < 0 {
            break;
        }
    }
    ret
}

unsafe extern "C" fn comma_separator(options: *mut *mut c_char) -> *mut c_char {
    // SAFETY: The caller supplies a mutable option pointer and separator.
    unsafe { bindings::strsep(options, COMMA.as_ptr().cast()) }
}

unsafe fn parse_mount_data_inner(fc: *mut Context, data: *mut c_void) -> c_int {
    let ops = unsafe { (*fc).ops };
    if !ops.is_null() {
        // SAFETY: Operations remain valid for the live context lifetime.
        if let Some(callback) = unsafe { (*ops).parse_monolithic } {
            // SAFETY: The callback accepts the live context and mount data.
            return unsafe { callback(fc, data) };
        }
    }
    unsafe { parse_monolithic_inner(fc, data, comma_separator) }
}

unsafe fn alloc_context(
    fs_type: *mut FileSystemType,
    reference: *mut Dentry,
    sb_flags: c_uint,
    sb_flags_mask: c_uint,
    purpose: bindings::fs_context_purpose,
    entry: Entry,
) -> *mut Context {
    trace(TRACE_ALLOC_OBJECT);
    let fc = unsafe { alloc_object(GFP_KERNEL_ACCOUNT) };
    if fc.is_null() {
        rollback(entry);
        return allocation_error(ENOMEM);
    }
    if !progress(entry) {
        unsafe { free_memory(fc.cast()) };
        return allocation_error(ENOMEM);
    }

    unsafe {
        (*fc).set_purpose(purpose);
        (*fc).sb_flags = sb_flags;
        (*fc).sb_flags_mask = sb_flags_mask;
    }

    trace(TRACE_GET_FILESYSTEM);
    // SAFETY: The caller supplies a live filesystem type.
    let fs = unsafe { bindings::get_filesystem(fs_type) };
    unsafe { (*fc).fs_type = fs };

    trace(TRACE_CURRENT_CRED);
    let cred = unsafe { current_cred() };
    unsafe { (*fc).cred = cred };

    trace(TRACE_CURRENT_NET);
    let net = unsafe { current_net() };
    unsafe { (*fc).net_ns = net };
    unsafe { (*fc).log.prefix = (*fs_type).name };

    trace(TRACE_INIT_MUTEX);
    unsafe { init_mutex(fc) };

    match purpose {
        PURPOSE_MOUNT => {
            trace(TRACE_GET_USER_NS);
            // SAFETY: The freshly acquired credential owns a live user namespace.
            let user_ns = unsafe { get_user_ns((*cred).user_ns) };
            unsafe { (*fc).user_ns = user_ns };
        }
        PURPOSE_SUBMOUNT => {
            trace(TRACE_GET_USER_NS);
            // SAFETY: The caller supplies a live reference dentry and superblock.
            let user_ns = unsafe { get_user_ns((*(*reference).d_sb).s_user_ns) };
            unsafe { (*fc).user_ns = user_ns };
        }
        PURPOSE_RECONFIGURE => {
            trace(TRACE_INC_ACTIVE);
            unsafe { inc_super_active(reference) };
            trace(TRACE_GET_USER_NS);
            let user_ns = unsafe { get_user_ns((*(*reference).d_sb).s_user_ns) };
            trace(TRACE_GET_DENTRY);
            let root = unsafe { get_dentry(reference) };
            unsafe {
                (*fc).user_ns = user_ns;
                (*fc).root = root;
            };
        }
        _ => {}
    }

    let ret = unsafe { call_init_callback(fc) };
    if ret < 0 {
        unsafe { put_context_inner(fc) };
        rollback(entry);
        return allocation_error(ret);
    }

    unsafe { (*fc).set_need_free(true) };
    fc
}

unsafe fn clean_context_inner(fc: *mut Context) {
    unsafe { call_free_callback(fc) };
    // SAFETY: The caller owns one live context and can reset its state.
    unsafe {
        (*fc).set_need_free(false);
        (*fc).fs_private = ptr::null_mut();
        (*fc).s_fs_info = ptr::null_mut();
        (*fc).sb_flags = 0;
    };
    trace(TRACE_SECURITY_FREE);
    unsafe {
        bindings::security_free_mnt_opts(ptr::addr_of_mut!((*fc).security));
        let source = (*fc).source;
        if !source.is_null() {
            free_memory(source as *mut c_void);
        }
        (*fc).source = ptr::null();
        (*fc).set_exclusive(false);
        (*fc).set_purpose(PURPOSE_RECONFIGURE);
        (*fc).set_phase(PHASE_AWAITING_RECONF);
    };
}

unsafe fn finish_context_inner(fc: *mut Context) -> c_int {
    if unsafe { (*fc).phase() } != PHASE_AWAITING_RECONF {
        return 0;
    }
    let ret = unsafe { call_init_callback(fc) };
    if ret != 0 {
        unsafe { (*fc).set_phase(PHASE_FAILED) };
        return ret;
    }
    // SAFETY: Successful reinitialization permits the callback free contract.
    unsafe {
        (*fc).set_need_free(true);
        (*fc).set_phase(PHASE_RECONF_PARAMS);
    };
    0
}

/// Parses a filesystem-context `source` parameter.
///
/// # Safety
///
/// `fc` and `param` must be live for the duration of this call.
#[export]
unsafe extern "C" fn vfs_parse_fs_param_source(fc: *mut Context, param: *mut Parameter) -> c_int {
    let entry = Entry::Source;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { parse_source_inner(fc, param) };
    complete(entry);
    ret
}

/// Parses one filesystem-context parameter.
///
/// # Safety
///
/// `fc` and `param` must be live for the duration of this call.
#[export]
unsafe extern "C" fn vfs_parse_fs_param(fc: *mut Context, param: *mut Parameter) -> c_int {
    let entry = Entry::Param;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { parse_param_inner(fc, param) };
    if ret == ENOMEM {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Parses one filesystem-context parameter from a qstr value.
///
/// # Safety
///
/// `fc`, `key`, and a non-null `value` must be live for this call.
#[export]
unsafe extern "C" fn vfs_parse_fs_qstr(
    fc: *mut Context,
    key: *const c_char,
    value: *const Qstr,
) -> c_int {
    let entry = Entry::Qstr;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { parse_qstr_inner(fc, key, value) };
    if ret == ENOMEM {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Parses monolithic filesystem options with a retained separator callback.
///
/// # Safety
///
/// `fc`, mutable `data`, and `sep` must satisfy the original mount-data
/// parsing contract.
#[export]
unsafe extern "C" fn vfs_parse_monolithic_sep(
    fc: *mut Context,
    data: *mut c_void,
    sep: Option<Separator>,
) -> c_int {
    let entry = Entry::MonolithicSep;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let sep = match sep {
        Some(sep) => sep,
        None => {
            rollback(entry);
            return EINVAL;
        }
    };
    let ret = unsafe { parse_monolithic_inner(fc, data, sep) };
    if ret == ENOMEM {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Parses comma-separated monolithic filesystem options.
///
/// # Safety
///
/// `fc` and mutable `data` must satisfy the original mount-data contract.
#[export]
unsafe extern "C" fn generic_parse_monolithic(fc: *mut Context, data: *mut c_void) -> c_int {
    let entry = Entry::GenericMonolithic;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { parse_monolithic_inner(fc, data, comma_separator) };
    if ret == ENOMEM {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Creates a mount filesystem context.
///
/// # Safety
///
/// `fs_type` must remain valid with a retained initialization callback.
#[export]
unsafe extern "C" fn fs_context_for_mount(
    fs_type: *mut FileSystemType,
    sb_flags: c_uint,
) -> *mut Context {
    let entry = Entry::ForMount;
    if !admit(entry) {
        return allocation_error(ENOMEM);
    }
    let fc = unsafe { alloc_context(fs_type, ptr::null_mut(), sb_flags, 0, PURPOSE_MOUNT, entry) };
    if unsafe { bindings::IS_ERR(fc.cast()) } {
        return fc;
    }
    complete(entry);
    fc
}

/// Creates a reconfiguration filesystem context.
///
/// # Safety
///
/// `dentry` and its live superblock must satisfy the original reconfiguration
/// contract.
#[export]
unsafe extern "C" fn fs_context_for_reconfigure(
    dentry: *mut Dentry,
    sb_flags: c_uint,
    sb_flags_mask: c_uint,
) -> *mut Context {
    let entry = Entry::ForReconfigure;
    if !admit(entry) {
        return allocation_error(ENOMEM);
    }
    let sb = unsafe { (*dentry).d_sb };
    if unsafe { (*sb).s_flags & SB_NOUSER } != 0 {
        rollback(entry);
        return allocation_error(EINVAL);
    }
    let fc = unsafe {
        alloc_context(
            (*sb).s_type,
            dentry,
            sb_flags,
            sb_flags_mask,
            PURPOSE_RECONFIGURE,
            entry,
        )
    };
    if unsafe { bindings::IS_ERR(fc.cast()) } {
        return fc;
    }
    complete(entry);
    fc
}

/// Creates a submount filesystem context.
///
/// # Safety
///
/// `type` and `reference` must remain live with valid filesystem and
/// superblock references.
#[export]
unsafe extern "C" fn fs_context_for_submount(
    fs_type: *mut FileSystemType,
    reference: *mut Dentry,
) -> *mut Context {
    let entry = Entry::ForSubmount;
    if !admit(entry) {
        return allocation_error(ENOMEM);
    }
    let fc = unsafe { alloc_context(fs_type, reference, 0, 0, PURPOSE_SUBMOUNT, entry) };
    if unsafe { bindings::IS_ERR(fc.cast()) } {
        return fc;
    }

    // SAFETY: The reference dentry owns a live superblock for this boundary.
    let ret = unsafe { bindings::security_fs_context_submount(fc, (*reference).d_sb) };
    if ret != 0 {
        unsafe { put_context_inner(fc) };
        rollback(entry);
        return allocation_error(ret);
    }
    complete(entry);
    fc
}

/// Drops a locked reconfiguration root and releases the superblock activation.
///
/// # Safety
///
/// `fc` must own a live root and the caller must hold the superblock exclusive
/// lock required by the original handoff contract.
#[export]
unsafe extern "C" fn fc_drop_locked(fc: *mut Context) {
    let entry = Entry::DropLocked;
    if !admit(entry) || !progress(entry) {
        return;
    }
    let root = unsafe { (*fc).root };
    if root.is_null() {
        rollback(entry);
        return;
    }
    let sb = unsafe { (*root).d_sb };
    trace(TRACE_ROOT_RELEASE);
    // SAFETY: The caller transfers the context root and its activation.
    unsafe {
        bindings::dput(root);
        (*fc).root = ptr::null_mut();
        bindings::deactivate_locked_super(sb);
    };
    complete(entry);
}

/// Duplicates a filesystem context.
///
/// # Safety
///
/// `src_fc` must remain live and its operations must provide the original
/// duplication contract.
#[export]
unsafe extern "C" fn vfs_dup_fs_context(src_fc: *mut Context) -> *mut Context {
    let entry = Entry::Dup;
    if !admit(entry) {
        return allocation_error(ENOMEM);
    }

    let ops = unsafe { (*src_fc).ops };
    if ops.is_null() || unsafe { (*ops).dup }.is_none() {
        rollback(entry);
        return allocation_error(EOPNOTSUPP);
    }

    trace(TRACE_DUP_OBJECT);
    let fc = unsafe { dup_object(src_fc, GFP_KERNEL) };
    if fc.is_null() {
        rollback(entry);
        return allocation_error(ENOMEM);
    }
    if !progress(entry) {
        unsafe { free_memory(fc.cast()) };
        return allocation_error(ENOMEM);
    }

    trace(TRACE_INIT_MUTEX);
    unsafe {
        init_mutex(fc);
        (*fc).fs_private = ptr::null_mut();
        (*fc).s_fs_info = ptr::null_mut();
        (*fc).source = ptr::null();
        (*fc).security = ptr::null_mut();
    };

    trace(TRACE_GET_FILESYSTEM);
    // SAFETY: The copied context owns a live filesystem-type reference.
    unsafe {
        bindings::get_filesystem((*fc).fs_type);
    };
    trace(TRACE_CURRENT_NET);
    unsafe { get_net((*fc).net_ns) };
    trace(TRACE_GET_USER_NS);
    unsafe { get_user_ns((*fc).user_ns) };
    trace(TRACE_GET_CRED);
    unsafe { get_cred((*fc).cred) };
    let log = unsafe { (*fc).log.log };
    if !log.is_null() {
        trace(TRACE_GET_LOG_REF);
        unsafe { get_log_ref(log) };
    }

    let ret = unsafe { dup_callback(fc, src_fc) }.unwrap_or(EOPNOTSUPP);
    if ret < 0 {
        unsafe { put_context_inner(fc) };
        rollback(entry);
        return allocation_error(ret);
    }

    trace(TRACE_SECURITY_DUP);
    // SAFETY: The copied and source contexts are live for the security ABI.
    let ret = unsafe { bindings::security_fs_context_dup(fc, src_fc) };
    if ret < 0 {
        unsafe { put_context_inner(fc) };
        rollback(entry);
        return allocation_error(ret);
    }

    complete(entry);
    fc
}

/// Disposes of a filesystem context.
///
/// # Safety
///
/// The caller transfers ownership of one live context.
#[export]
unsafe extern "C" fn put_fs_context(fc: *mut Context) {
    let entry = Entry::Put;
    if !admit(entry) || !progress(entry) {
        return;
    }
    unsafe { put_context_inner(fc) };
    complete(entry);
}

/// Dispatches retained or generic monolithic mount-data parsing.
///
/// # Safety
///
/// `fc` and mutable `data` must satisfy the original mount-data contract.
#[export]
unsafe extern "C" fn parse_monolithic_mount_data(fc: *mut Context, data: *mut c_void) -> c_int {
    let entry = Entry::ParseMountData;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { parse_mount_data_inner(fc, data) };
    if ret == ENOMEM {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Cleans a context for later reconfiguration.
///
/// # Safety
///
/// The caller owns a live context and no concurrent user accesses it.
#[export]
unsafe extern "C" fn vfs_clean_context(fc: *mut Context) {
    let entry = Entry::Clean;
    if !admit(entry) || !progress(entry) {
        return;
    }
    unsafe { clean_context_inner(fc) };
    complete(entry);
}

/// Reinitializes a cleaned context for reconfiguration.
///
/// # Safety
///
/// `fc` must remain live and follow the original clean-to-reconfigure
/// contract.
#[export]
unsafe extern "C" fn finish_clean_context(fc: *mut Context) -> c_int {
    let entry = Entry::Finish;
    if !admit(entry) || !progress(entry) {
        return ENOMEM;
    }
    let ret = unsafe { finish_context_inner(fc) };
    if ret < 0 {
        rollback(entry);
    } else {
        complete(entry);
    }
    ret
}

/// Resets all KUnit state.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    for trace_entry in &TRACE_LOG {
        trace_entry.store(0, Ordering::Relaxed);
    }
}

/// Selects task isolation for the KUnit harness.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops records for the current KUnit task.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_FS_CONTEXT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fs_context_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
