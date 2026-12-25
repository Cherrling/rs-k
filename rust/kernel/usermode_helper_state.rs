// SPDX-License-Identifier: GPL-2.0-only

//! Native usermode-helper setup, execution, disable, and capability state.
//!
//! Rust directly defines the setup and execution API, asynchronous and
//! synchronous thread callbacks, work dispatch, completion ownership,
//! running-helper accounting, disable-depth transitions, read-lock waits, and
//! capability-mask policy. C retains layouts, allocator, workqueue, task,
//! credential, exec, signal, lock, waitqueue, completion, sysctl, and export
//! ABI primitives plus the complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Completion = bindings::completion;
type Cred = bindings::cred;
type CtlTable = bindings::ctl_table;
type KernelCap = bindings::kernel_cap_t;
type SubprocessInfo = bindings::subprocess_info;
type UmhDisableDepth = bindings::umh_disable_depth;
type WaitEntry = bindings::wait_queue_entry_t;
type WorkStruct = bindings::work_struct;

type InitCallback =
    Option<unsafe extern "C" fn(info: *mut SubprocessInfo, new: *mut Cred) -> c_int>;
type CleanupCallback = Option<unsafe extern "C" fn(info: *mut SubprocessInfo)>;

const UMH_NO_WAIT_VALUE: c_int = bindings::UMH_NO_WAIT as c_int;
const UMH_WAIT_PROC_VALUE: c_int = bindings::UMH_WAIT_PROC as c_int;
const UMH_KILLABLE_VALUE: c_int = bindings::UMH_KILLABLE as c_int;
const UMH_FREEZABLE_VALUE: c_int = bindings::UMH_FREEZABLE as c_int;

const UMH_ENABLED_VALUE: UmhDisableDepth = bindings::umh_disable_depth_UMH_ENABLED;

const PATH_NULL: c_int = bindings::UMH_PATH_NULL as c_int;
const PATH_EMPTY: c_int = bindings::UMH_PATH_EMPTY as c_int;

const GFP_ATOMIC_VALUE: bindings::gfp_t = bindings::GFP_ATOMIC;
const GFP_KERNEL_VALUE: bindings::gfp_t = bindings::GFP_KERNEL;

const EINVAL_VALUE: c_int = -(bindings::EINVAL as c_int);
const EIO_VALUE: c_int = -(bindings::EIO as c_int);
const ENOMEM_VALUE: c_int = -(bindings::ENOMEM as c_int);
const EBUSY_VALUE: c_int = -(bindings::EBUSY as c_int);
const EAGAIN_VALUE: c_int = -(bindings::EAGAIN as c_int);
const EPERM_VALUE: c_int = -(bindings::EPERM as c_int);

const TASK_UNINTERRUPTIBLE_VALUE: c_uint = bindings::TASK_UNINTERRUPTIBLE;
const TASK_FREEZABLE_VALUE: c_uint = bindings::TASK_FREEZABLE;
const TASK_KILLABLE_VALUE: c_uint = bindings::TASK_KILLABLE;

const CLONE_PARENT_VALUE: c_ulong = bindings::CLONE_PARENT as c_ulong;
const SIGCHLD_VALUE: c_ulong = bindings::SIGCHLD as c_ulong;

const DEFAULT_UMASK: u16 = 0o022;
const DEFAULT_NICE: c_int = 0;

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    ReadTrylock = 0,
    ReadLockWait = 1,
    ReadUnlock = 2,
    SetDisable = 3,
    Disable = 4,
    HelperLock = 5,
    HelperUnlock = 6,
    FreeInfo = 7,
    Complete = 8,
    ExecAsync = 9,
    ExecSync = 10,
    ExecWork = 11,
    Setup = 12,
    Exec = 13,
    Call = 14,
    ProcCap = 15,
    SetupAlloc = 16,
    ExecQueue = 17,
}

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
    COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[inline]
fn stage_failure(stage: Stage) -> bool {
    record(stage);
    #[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
    let failed = NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    #[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

unsafe fn completion_init(comp: *mut Completion) {
    unsafe { bindings::rust_helper_umh_completion_init(comp) };
}

unsafe fn completion_wait(comp: *mut Completion, state: c_uint) -> c_int {
    unsafe { bindings::rust_helper_umh_completion_wait(comp, state) }
}

unsafe fn completion_complete(comp: *mut Completion) {
    unsafe { bindings::rust_helper_umh_completion_complete(comp) };
}

unsafe fn alloc_info(gfp_mask: bindings::gfp_t) -> *mut SubprocessInfo {
    unsafe { bindings::rust_helper_umh_alloc_info(gfp_mask) }
}

unsafe fn free_info_memory(info: *mut SubprocessInfo) {
    unsafe { bindings::rust_helper_umh_free_info(info) };
}

unsafe fn init_work(info: *mut SubprocessInfo) {
    let callback = call_usermodehelper_exec_work as unsafe extern "C" fn(*mut WorkStruct);
    unsafe { bindings::rust_helper_umh_init_work(info, Some(callback)) };
}

unsafe fn set_path(info: *mut SubprocessInfo, path: *const c_char) {
    unsafe {
        bindings::rust_helper_umh_set_path(info, path.cast());
    }
}

unsafe fn set_argv(info: *mut SubprocessInfo, argv: *mut *mut c_char) {
    unsafe { bindings::rust_helper_umh_set_argv(info, argv.cast()) };
}

unsafe fn set_envp(info: *mut SubprocessInfo, envp: *mut *mut c_char) {
    unsafe { bindings::rust_helper_umh_set_envp(info, envp.cast()) };
}

unsafe fn set_init(info: *mut SubprocessInfo, callback: InitCallback) {
    unsafe { bindings::rust_helper_umh_set_init(info, callback) };
}

unsafe fn set_cleanup(info: *mut SubprocessInfo, callback: CleanupCallback) {
    unsafe { bindings::rust_helper_umh_set_cleanup(info, callback) };
}

unsafe fn set_data(info: *mut SubprocessInfo, data: *mut c_void) {
    unsafe { bindings::rust_helper_umh_set_data(info, data) };
}

unsafe fn path_state(info: *const SubprocessInfo) -> c_int {
    unsafe { bindings::rust_helper_umh_path_state(info) }
}

unsafe fn set_complete(info: *mut SubprocessInfo, comp: *mut Completion) {
    unsafe { bindings::rust_helper_umh_set_complete(info, comp) };
}

unsafe fn xchg_complete(info: *mut SubprocessInfo) -> *mut Completion {
    unsafe { bindings::rust_helper_umh_xchg_complete(info, ptr::null_mut()) }
}

unsafe fn get_wait(info: *const SubprocessInfo) -> c_int {
    unsafe { bindings::rust_helper_umh_get_wait(info) }
}

unsafe fn set_wait(info: *mut SubprocessInfo, wait: c_int) {
    unsafe { bindings::rust_helper_umh_set_wait(info, wait) };
}

unsafe fn get_retval(info: *const SubprocessInfo) -> c_int {
    unsafe { bindings::rust_helper_umh_get_retval(info) }
}

unsafe fn set_retval(info: *mut SubprocessInfo, retval: c_int) {
    unsafe { bindings::rust_helper_umh_set_retval(info, retval) };
}

unsafe fn invoke_init(info: *mut SubprocessInfo, new: *mut Cred) -> c_int {
    unsafe { bindings::rust_helper_umh_invoke_init(info, new) }
}

unsafe fn invoke_cleanup(info: *mut SubprocessInfo) {
    unsafe { bindings::rust_helper_umh_invoke_cleanup(info) };
}

unsafe fn flush_signals_current() {
    unsafe { bindings::rust_helper_umh_flush_signals_current() };
}

unsafe fn set_current_umask(umask: u16) {
    unsafe {
        bindings::rust_helper_umh_set_current_umask(umask);
    }
}

unsafe fn set_current_nice(nice: c_int) {
    unsafe {
        bindings::rust_helper_umh_set_current_nice(nice);
    }
}

unsafe fn prepare_kernel_cred() -> *mut Cred {
    unsafe { bindings::rust_helper_umh_prepare_kernel_cred() }
}

unsafe fn intersect_cred_caps(new: *mut Cred) {
    unsafe { bindings::rust_helper_umh_intersect_cred_caps(new) };
}

unsafe fn commit_creds(new: *mut Cred) {
    unsafe { bindings::rust_helper_umh_commit_creds(new) };
}

unsafe fn abort_creds(new: *mut Cred) {
    unsafe { bindings::rust_helper_umh_abort_creds(new) };
}

unsafe fn wait_for_initramfs() {
    unsafe { bindings::rust_helper_umh_wait_for_initramfs() };
}

unsafe fn kernel_execve_info(info: *mut SubprocessInfo) -> c_int {
    unsafe { bindings::rust_helper_umh_kernel_execve(info) }
}

unsafe fn do_exit_current() {
    unsafe { bindings::rust_helper_umh_do_exit() };
}

unsafe fn user_mode_thread(
    callback: unsafe extern "C" fn(*mut c_void) -> c_int,
    data: *mut c_void,
    flags: c_ulong,
) -> c_int {
    unsafe { bindings::rust_helper_umh_user_mode_thread(Some(callback), data, flags) }
}

unsafe fn kernel_wait(pid: c_int, retval: *mut c_int) {
    unsafe { bindings::rust_helper_umh_kernel_wait(pid, retval) };
}

unsafe fn set_sigchld(ignore: bool) {
    unsafe { bindings::rust_helper_umh_set_sigchld(ignore) };
}

unsafe fn queue_work(info: *mut SubprocessInfo) {
    unsafe { bindings::rust_helper_umh_queue_work(info) };
}

unsafe fn work_to_info(work: *mut WorkStruct) -> *mut SubprocessInfo {
    unsafe { bindings::rust_helper_umh_work_to_info(work) }
}

unsafe fn down_read_sem() {
    unsafe { bindings::rust_helper_umh_down_read_sem() };
}

unsafe fn up_read_sem() {
    unsafe { bindings::rust_helper_umh_up_read_sem() };
}

unsafe fn down_write_sem() {
    unsafe { bindings::rust_helper_umh_down_write_sem() };
}

unsafe fn up_write_sem() {
    unsafe { bindings::rust_helper_umh_up_write_sem() };
}

unsafe fn wait_init(wait: *mut WaitEntry) {
    unsafe { bindings::rust_helper_umh_wait_init(wait) };
}

unsafe fn prepare_wait(wait: *mut WaitEntry, state: c_uint) {
    unsafe { bindings::rust_helper_umh_prepare_wait(wait, state) };
}

unsafe fn finish_wait(wait: *mut WaitEntry) {
    unsafe { bindings::rust_helper_umh_finish_wait(wait) };
}

unsafe fn schedule() {
    unsafe { bindings::rust_helper_umh_schedule() };
}

unsafe fn try_to_freeze() {
    unsafe { bindings::rust_helper_umh_try_to_freeze() };
}

unsafe fn schedule_timeout(timeout: c_long) -> c_long {
    unsafe { bindings::rust_helper_umh_schedule_timeout(timeout) }
}

unsafe fn read_disable_depth() -> UmhDisableDepth {
    unsafe { bindings::rust_helper_umh_read_disable_depth() }
}

unsafe fn set_disable_depth(depth: UmhDisableDepth) {
    unsafe { bindings::rust_helper_umh_set_disable_depth(depth) };
}

unsafe fn wake_disable_waiters() {
    unsafe { bindings::rust_helper_umh_wake_disable_waiters() };
}

unsafe fn running_inc() {
    unsafe { bindings::rust_helper_umh_running_inc() };
}

unsafe fn running_dec_and_test() -> bool {
    unsafe { bindings::rust_helper_umh_running_dec_and_test() }
}

unsafe fn wake_running_waiters() {
    unsafe { bindings::rust_helper_umh_wake_running_waiters() };
}

unsafe fn wait_running_zero() -> c_long {
    unsafe { bindings::rust_helper_umh_wait_running_zero() }
}

unsafe fn cap_read(cap: *mut KernelCap) -> u64 {
    unsafe { bindings::rust_helper_umh_cap_read(cap) }
}

unsafe fn cap_intersect(cap: *mut KernelCap, value: u64) {
    unsafe { bindings::rust_helper_umh_cap_intersect(cap, value) };
}

unsafe fn ctl_table_data(table: *const CtlTable) -> *mut c_void {
    unsafe { bindings::rust_helper_umh_ctl_table_data(table) }
}

unsafe fn capable_for_caps() -> bool {
    unsafe { bindings::rust_helper_umh_capable_for_caps() }
}

unsafe fn proc_doulongvec_data(
    table: *const CtlTable,
    data: *mut c_void,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    unsafe {
        bindings::rust_helper_umh_proc_doulongvec_data(table, data, write, buffer, lenp, ppos)
    }
}

#[inline]
fn acquire_helper_slot() -> bool {
    if stage_failure(Stage::HelperLock) {
        return false;
    }
    unsafe { running_inc() };
    true
}

#[inline]
fn release_helper_slot() {
    if stage_failure(Stage::HelperUnlock) {
        return;
    }
    if unsafe { running_dec_and_test() } {
        unsafe { wake_running_waiters() };
    }
}

#[inline]
fn free_info(info: *mut SubprocessInfo) {
    if stage_failure(Stage::FreeInfo) {
        return;
    }
    unsafe { invoke_cleanup(info) };
    unsafe { free_info_memory(info) };
}

#[inline]
fn complete_request(info: *mut SubprocessInfo) {
    if stage_failure(Stage::Complete) {
        return;
    }
    let comp = unsafe { xchg_complete(info) };
    if !comp.is_null() {
        unsafe { completion_complete(comp) };
    } else {
        free_info(info);
    }
}

#[inline]
fn set_disable(depth: UmhDisableDepth) {
    if stage_failure(Stage::SetDisable) {
        return;
    }
    unsafe { down_write_sem() };
    unsafe { set_disable_depth(depth) };
    unsafe { wake_disable_waiters() };
    unsafe { up_write_sem() };
}

/// Acquires a usermode-helper read lock, rejecting permanently disabled helpers.
///
/// # Safety
///
/// This function may sleep and must be called from task context.
#[export]
unsafe extern "C" fn usermodehelper_read_trylock() -> c_int {
    if stage_failure(Stage::ReadTrylock) {
        return EIO_VALUE;
    }

    let mut wait = MaybeUninit::<WaitEntry>::uninit();
    let mut ret = 0;
    unsafe { wait_init(wait.as_mut_ptr()) };
    unsafe { down_read_sem() };
    loop {
        unsafe {
            prepare_wait(wait.as_mut_ptr(), bindings::TASK_INTERRUPTIBLE);
        }
        let depth = unsafe { read_disable_depth() };
        if depth == 0 {
            break;
        }
        if depth == bindings::umh_disable_depth_UMH_DISABLED {
            ret = EAGAIN_VALUE;
        }
        unsafe { up_read_sem() };
        if ret != 0 {
            break;
        }
        unsafe {
            schedule();
            try_to_freeze();
            down_read_sem();
        }
    }
    unsafe { finish_wait(wait.as_mut_ptr()) };
    ret
}

/// Waits for a read lock while allowed disable depths permit acquisition.
///
/// # Safety
///
/// `timeout >= 0` is required for successful acquisition and suspended waits.
#[export]
unsafe extern "C" fn usermodehelper_read_lock_wait(timeout: c_long) -> c_long {
    if stage_failure(Stage::ReadLockWait) {
        return EIO_VALUE as c_long;
    }
    if timeout < 0 {
        return EINVAL_VALUE as c_long;
    }

    let mut wait = MaybeUninit::<WaitEntry>::uninit();
    let mut remaining = timeout;
    unsafe { wait_init(wait.as_mut_ptr()) };
    unsafe { down_read_sem() };
    loop {
        unsafe {
            prepare_wait(wait.as_mut_ptr(), bindings::TASK_UNINTERRUPTIBLE);
        }
        if unsafe { read_disable_depth() } == 0 {
            break;
        }
        unsafe { up_read_sem() };
        remaining = unsafe { schedule_timeout(remaining) };
        if remaining == 0 {
            break;
        }
        unsafe { down_read_sem() };
    }
    unsafe { finish_wait(wait.as_mut_ptr()) };
    remaining
}

/// Releases the usermode-helper read lock.
///
/// # Safety
///
/// The caller must hold exactly one reader lock.
#[export]
unsafe extern "C" fn usermodehelper_read_unlock() {
    if stage_failure(Stage::ReadUnlock) {
        return;
    }
    unsafe { up_read_sem() };
}

/// Publishes a usermode-helper disable depth.
///
/// # Safety
///
/// The caller supplies a valid disable depth value.
#[export]
unsafe extern "C" fn __usermodehelper_set_disable_depth(depth: UmhDisableDepth) {
    set_disable(depth);
}

/// Publishes a disable depth and waits for all admitted helpers to finish.
///
/// # Safety
///
/// The caller supplies a valid disable depth value.
#[export]
unsafe extern "C" fn __usermodehelper_disable(depth: UmhDisableDepth) -> c_int {
    if stage_failure(Stage::Disable) {
        return EIO_VALUE;
    }
    if depth == 0 {
        return EINVAL_VALUE;
    }

    unsafe { down_write_sem() };
    unsafe { set_disable_depth(depth) };
    unsafe { up_write_sem() };
    if unsafe { wait_running_zero() } != 0 {
        return 0;
    }

    set_disable(UMH_ENABLED_VALUE);
    EAGAIN_VALUE
}

#[export]
unsafe extern "C" fn helper_lock() {
    let _ = acquire_helper_slot();
}

#[export]
unsafe extern "C" fn helper_unlock() {
    release_helper_slot();
}

#[export]
unsafe extern "C" fn call_usermodehelper_freeinfo(info: *mut SubprocessInfo) {
    free_info(info);
}

#[export]
unsafe extern "C" fn umh_complete(info: *mut SubprocessInfo) {
    complete_request(info);
}

#[export]
unsafe extern "C" fn call_usermodehelper_exec_async(data: *mut c_void) -> c_int {
    if stage_failure(Stage::ExecAsync) {
        return EIO_VALUE;
    }

    let info = data.cast::<SubprocessInfo>();
    unsafe { flush_signals_current() };
    unsafe { set_current_umask(DEFAULT_UMASK) };
    unsafe { set_current_nice(DEFAULT_NICE) };

    let new_cred = unsafe { prepare_kernel_cred() };
    let retval = if new_cred.is_null() {
        ENOMEM_VALUE
    } else {
        unsafe { intersect_cred_caps(new_cred) };
        let init_ret = unsafe { invoke_init(info, new_cred) };
        if init_ret != 0 {
            unsafe { abort_creds(new_cred) };
            init_ret
        } else {
            unsafe {
                commit_creds(new_cred);
                wait_for_initramfs();
            }
            unsafe { kernel_execve_info(info) }
        }
    };

    unsafe { set_retval(info, retval) };
    if unsafe { get_wait(info) } & UMH_WAIT_PROC_VALUE == 0 {
        complete_request(info);
    }
    if retval == 0 {
        return 0;
    }
    unsafe { do_exit_current() };
    0
}

#[export]
unsafe extern "C" fn call_usermodehelper_exec_sync(info: *mut SubprocessInfo) {
    if stage_failure(Stage::ExecSync) {
        return;
    }

    unsafe { set_sigchld(false) };
    let callback = call_usermodehelper_exec_async as unsafe extern "C" fn(*mut c_void) -> c_int;
    let pid = unsafe { user_mode_thread(callback, info.cast(), SIGCHLD_VALUE) };
    if pid < 0 {
        unsafe { set_retval(info, pid) };
    } else {
        let retval = unsafe { ptr::addr_of_mut!((*info).retval) };
        unsafe { kernel_wait(pid, retval) };
    }
    unsafe { set_sigchld(true) };
    complete_request(info);
}

#[export]
unsafe extern "C" fn call_usermodehelper_exec_work(work: *mut WorkStruct) {
    if stage_failure(Stage::ExecWork) {
        return;
    }

    let info = unsafe { work_to_info(work) };
    if unsafe { get_wait(info) } & UMH_WAIT_PROC_VALUE != 0 {
        unsafe { call_usermodehelper_exec_sync(info) };
        return;
    }

    let callback = call_usermodehelper_exec_async as unsafe extern "C" fn(*mut c_void) -> c_int;
    let pid =
        unsafe { user_mode_thread(callback, info.cast(), CLONE_PARENT_VALUE | SIGCHLD_VALUE) };
    if pid < 0 {
        unsafe { set_retval(info, pid) };
        complete_request(info);
    }
}

/// Allocates and initializes one usermode-helper request.
///
/// # Safety
///
/// Pointer and callback arguments follow the retained usermode-helper ABI.
#[export]
unsafe extern "C" fn call_usermodehelper_setup(
    path: *const u8,
    argv: *mut *mut u8,
    envp: *mut *mut u8,
    gfp_mask: bindings::gfp_t,
    init: InitCallback,
    cleanup: CleanupCallback,
    data: *mut c_void,
) -> *mut SubprocessInfo {
    if stage_failure(Stage::Setup) || stage_failure(Stage::SetupAlloc) {
        return ptr::null_mut();
    }

    let info = unsafe { alloc_info(gfp_mask) };
    if info.is_null() {
        return info;
    }
    unsafe { init_work(info) };
    unsafe { set_path(info, path) };
    unsafe { set_argv(info, argv) };
    unsafe { set_envp(info, envp) };
    unsafe { set_cleanup(info, cleanup) };
    unsafe { set_init(info, init) };
    unsafe { set_data(info, data) };
    info
}

/// Executes one prepared usermode-helper request.
///
/// # Safety
///
/// `info` must be a live request returned by setup and not previously executed.
#[export]
unsafe extern "C" fn call_usermodehelper_exec(info: *mut SubprocessInfo, wait: c_int) -> c_int {
    if stage_failure(Stage::Exec) {
        return EIO_VALUE;
    }

    let state = unsafe { path_state(info) };
    if state == PATH_NULL {
        free_info(info);
        return EINVAL_VALUE;
    }

    if !acquire_helper_slot() {
        return EIO_VALUE;
    }
    if unsafe { read_disable_depth() } != UMH_ENABLED_VALUE {
        free_info(info);
        release_helper_slot();
        return EBUSY_VALUE;
    }
    if state == PATH_EMPTY {
        free_info(info);
        release_helper_slot();
        return 0;
    }

    let mut done = MaybeUninit::<Completion>::uninit();
    unsafe { completion_init(done.as_mut_ptr()) };
    let complete = if wait == UMH_NO_WAIT_VALUE {
        ptr::null_mut()
    } else {
        done.as_mut_ptr()
    };
    unsafe {
        set_complete(info, complete);
        set_wait(info, wait);
    }

    if stage_failure(Stage::ExecQueue) {
        unsafe { set_complete(info, ptr::null_mut()) };
        free_info(info);
        release_helper_slot();
        return EIO_VALUE;
    }

    unsafe { queue_work(info) };
    if wait == UMH_NO_WAIT_VALUE {
        release_helper_slot();
        return 0;
    }

    let mut wait_state = TASK_UNINTERRUPTIBLE_VALUE;
    if wait & UMH_FREEZABLE_VALUE != 0 {
        wait_state |= TASK_FREEZABLE_VALUE;
    }
    if wait & UMH_KILLABLE_VALUE != 0 {
        let interrupted =
            unsafe { completion_wait(done.as_mut_ptr(), wait_state | TASK_KILLABLE_VALUE) };
        if interrupted == 0 {
            let retval = unsafe { get_retval(info) };
            free_info(info);
            release_helper_slot();
            return retval;
        }
        if !unsafe { xchg_complete(info) }.is_null() {
            release_helper_slot();
            return interrupted;
        }
    }
    let _ = unsafe { completion_wait(done.as_mut_ptr(), wait_state) };
    let retval = unsafe { get_retval(info) };
    free_info(info);
    release_helper_slot();
    retval
}

/// Prepares and executes one usermode helper in one call.
///
/// # Safety
///
/// Pointer arguments follow the retained usermode-helper ABI.
#[export]
unsafe extern "C" fn call_usermodehelper(
    path: *const c_char,
    argv: *mut *mut c_char,
    envp: *mut *mut c_char,
    wait: c_int,
) -> c_int {
    if stage_failure(Stage::Call) {
        return EIO_VALUE;
    }

    let gfp_mask = if wait == UMH_NO_WAIT_VALUE {
        GFP_ATOMIC_VALUE
    } else {
        GFP_KERNEL_VALUE
    };
    let info = unsafe {
        call_usermodehelper_setup(path, argv, envp, gfp_mask, None, None, ptr::null_mut())
    };
    if info.is_null() {
        return ENOMEM_VALUE;
    }
    unsafe { call_usermodehelper_exec(info, wait) }
}

#[cfg(CONFIG_SYSCTL)]
#[export]
unsafe extern "C" fn proc_cap_handler(
    table: *const CtlTable,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    if stage_failure(Stage::ProcCap) {
        return EIO_VALUE;
    }
    if write != 0 && !unsafe { capable_for_caps() } {
        return EPERM_VALUE;
    }

    let cap = unsafe { ctl_table_data(table) }.cast::<KernelCap>();
    let value = unsafe { cap_read(cap) };
    let mut cap_array: [c_ulong; 2] =
        [(value as u32) as c_ulong, ((value >> 32) as u32) as c_ulong];

    let err = unsafe {
        proc_doulongvec_data(
            table,
            cap_array.as_mut_ptr().cast(),
            write,
            buffer,
            lenp,
            ppos,
        )
    };
    if err < 0 {
        return err;
    }

    let new_value = u64::from(cap_array[0] as u32) | (cap_array[1] as u64) << 32;
    if write != 0 {
        unsafe { cap_intersect(cap, new_value) };
    }
    0
}

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_usermode_helper_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_usermode_helper_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Relaxed) as c_uint
}

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_usermode_helper_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_uint
}

#[cfg(CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_usermode_helper_state_test_fail_next(stage: c_uint) {
    if (stage as usize) < STAGE_COUNT {
        NEXT_FAILURE.store(stage, Ordering::Relaxed);
    }
}
