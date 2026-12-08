// SPDX-License-Identifier: GPL-2.0-only

//! Native pidfd operation state.
//!
//! Rust owns pidfd validation, descriptor and PID reference lifetime, open and
//! preparation order, signal scope, poll state, and notification decisions. C
//! retains descriptor tables, pidfs file allocation, PID and task layouts,
//! waitqueue and RCU primitives, user copying, and signal delivery.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Fd = bindings::fd;
type File = bindings::file;
type KernelSiginfo = bindings::kernel_siginfo_t;
type Pid = bindings::pid;
type PollTable = bindings::poll_table_struct;
type Siginfo = bindings::siginfo_t;
type Task = bindings::task_struct;

const PIDTYPE_PID: c_int = bindings::pid_type_PIDTYPE_PID as c_int;
const PIDTYPE_TGID: c_int = bindings::pid_type_PIDTYPE_TGID as c_int;
const PIDTYPE_PGID: c_int = bindings::pid_type_PIDTYPE_PGID as c_int;

const PIDFD_SELF_THREAD: c_int = bindings::PIDFD_SELF_THREAD;
const PIDFD_SELF_THREAD_GROUP: c_int = bindings::PIDFD_SELF_THREAD_GROUP;

const PIDFD_NONBLOCK: c_uint = bindings::O_NONBLOCK;
const PIDFD_THREAD: c_uint = bindings::O_EXCL;
const PIDFD_STALE: c_uint = bindings::CLONE_PIDFD;

const PIDFD_SIGNAL_THREAD: c_uint = 1;
const PIDFD_SIGNAL_THREAD_GROUP: c_uint = 2;
const PIDFD_SIGNAL_PROCESS_GROUP: c_uint = 4;
const PIDFD_SIGNAL_FLAGS: c_uint =
    PIDFD_SIGNAL_THREAD | PIDFD_SIGNAL_THREAD_GROUP | PIDFD_SIGNAL_PROCESS_GROUP;

const O_RDWR: c_uint = bindings::O_RDWR;

const EPOLLIN: c_uint = 0x0001;
const EPOLLERR: c_uint = 0x0008;
const EPOLLHUP: c_uint = 0x0010;
const EPOLLRDNORM: c_uint = 0x0040;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Validate = 0,
    Lookup = 1,
    PrepareLock = 2,
    FdReserve = 3,
    FileAlloc = 4,
    Install = 5,
    GetData = 6,
    GetTask = 7,
    SignalLookup = 8,
    SignalInfo = 9,
    SignalSend = 10,
    Poll = 11,
    Notify = 12,
    Complete = 13,
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 14;
#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_int {
    #[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn error_ptr<T>(error: c_int) -> *mut T {
    // SAFETY: An integer in the kernel error-pointer range is a valid encoded
    // error for this ABI.
    unsafe { bindings::ERR_PTR(error as isize) }.cast()
}

fn ptr_error<T>(value: *mut T) -> c_int {
    // SAFETY: Only call this after `IS_ERR()` accepted the pointer.
    unsafe { bindings::PTR_ERR(value.cast()) as c_int }
}

fn is_err<T>(value: *mut T) -> bool {
    // SAFETY: Error-pointer classification is defined for any kernel pointer.
    unsafe { bindings::IS_ERR(value.cast()) }
}

fn fdget(fd: c_uint) -> (Fd, *mut File) {
    let mut held = MaybeUninit::<Fd>::uninit();
    // SAFETY: The output storage is valid and the descriptor number is the
    // caller-provided lookup key.
    let file = unsafe { bindings::rust_helper_pidfd_fdget(fd, held.as_mut_ptr()) };
    // SAFETY: The helper initializes the held descriptor on every call.
    (unsafe { held.assume_init() }, file)
}

fn fdput(held: &mut Fd) {
    // SAFETY: The held descriptor was returned by `fdget()` and is released
    // exactly once by this call.
    unsafe { bindings::rust_helper_pidfd_fdput(held) };
}

/// Identifies a pidfd file and returns its PID without acquiring a reference.
///
/// # Safety
///
/// `file` must be a live file pointer.
#[export]
unsafe extern "C" fn pidfd_pid(file: *const File) -> *mut Pid {
    if file.is_null()
        // SAFETY: The caller supplied a live file pointer.
        || unsafe { !bindings::rust_helper_pidfd_file_is_pidfs(file) }
    {
        return error_ptr(-(bindings::EBADF as c_int));
    }

    // SAFETY: The file is a live pidfs file.
    unsafe { bindings::rust_helper_pidfd_file_pid(file) }
}

/// Reserves a pidfd and allocates its pidfs file.
///
/// # Safety
///
/// `pid` must be live and `ret_file` must point to writable pointer storage.
#[export]
unsafe extern "C" fn pidfd_prepare(
    pid: *mut Pid,
    flags: c_uint,
    ret_file: *mut *mut File,
) -> c_int {
    record(Stage::Validate);
    if fail_requested(Stage::Validate) {
        return failure();
    }

    if flags & PIDFD_STALE == 0 {
        // SAFETY: The PID is live for this operation.
        unsafe { bindings::rust_helper_pidfd_wait_lock(pid) };
        record(Stage::PrepareLock);
        if fail_requested(Stage::PrepareLock) {
            // SAFETY: This path owns the waitqueue lock acquired above.
            unsafe { bindings::rust_helper_pidfd_wait_unlock(pid) };
            return failure();
        }

        // SAFETY: The PID remains live under its waitqueue lock.
        if unsafe { !bindings::rust_helper_pidfd_has_task(pid, PIDTYPE_PID) } {
            // SAFETY: This path owns the waitqueue lock acquired above.
            unsafe { bindings::rust_helper_pidfd_wait_unlock(pid) };
            return -(bindings::ESRCH as c_int);
        }

        if flags & PIDFD_THREAD == 0
            // SAFETY: The PID remains live under its waitqueue lock.
            && unsafe { !bindings::rust_helper_pidfd_has_task(pid, PIDTYPE_TGID) }
        {
            // SAFETY: This path owns the waitqueue lock acquired above.
            unsafe { bindings::rust_helper_pidfd_wait_unlock(pid) };
            return -(bindings::ENOENT as c_int);
        }

        // SAFETY: This path owns the waitqueue lock acquired above.
        unsafe { bindings::rust_helper_pidfd_wait_unlock(pid) };
    }

    record(Stage::FdReserve);
    if fail_requested(Stage::FdReserve) {
        return failure();
    }
    // SAFETY: The helper reserves one descriptor with the original cloexec
    // flag.
    let fd = unsafe { bindings::rust_helper_pidfd_get_unused_fd() };
    if fd < 0 {
        return fd;
    }

    record(Stage::FileAlloc);
    if fail_requested(Stage::FileAlloc) {
        // SAFETY: This path owns the reserved descriptor.
        unsafe { bindings::rust_helper_pidfd_put_unused_fd(fd as c_uint) };
        return failure();
    }
    // SAFETY: The PID and reserved descriptor remain live for file
    // allocation.
    let file = unsafe { bindings::rust_helper_pidfd_alloc_file(pid, flags | O_RDWR) };
    if is_err(file) {
        // SAFETY: This path owns the reserved descriptor.
        unsafe { bindings::rust_helper_pidfd_put_unused_fd(fd as c_uint) };
        return ptr_error(file);
    }

    // SAFETY: The live file is published to caller-owned output storage.
    unsafe { bindings::rust_helper_pidfd_store_file(ret_file, file) };
    record(Stage::Complete);
    fd
}

/// Creates and installs a pidfd.
///
/// # Safety
///
/// `pid` must remain live for the duration of this call.
#[export]
unsafe extern "C" fn pidfd_create(pid: *mut Pid, flags: c_uint) -> c_int {
    let mut file = MaybeUninit::<*mut File>::uninit();
    // SAFETY: The PID is live and the output storage is valid.
    let fd = unsafe { pidfd_prepare(pid, flags, file.as_mut_ptr()) };
    if fd < 0 {
        return fd;
    }

    record(Stage::Install);
    if fail_requested(Stage::Install) {
        // SAFETY: Preparation initialized the output pointer.
        let file = unsafe { file.assume_init() };
        // SAFETY: This path owns the file and reserved descriptor after
        // preparation succeeds.
        unsafe {
            bindings::rust_helper_pidfd_put_file(file);
            bindings::rust_helper_pidfd_put_unused_fd(fd as c_uint);
        }
        return failure();
    }

    // SAFETY: Preparation initialized the output pointer and installed file.
    let file = unsafe { file.assume_init() };
    // SAFETY: The reserved descriptor and live file transfer to the fd table.
    unsafe { bindings::rust_helper_pidfd_fd_install(fd as c_uint, file) };
    record(Stage::Complete);
    fd
}

/// Opens a pidfd for a numeric PID.
///
/// # Safety
///
/// This function uses only the supplied scalar arguments.
#[export]
unsafe extern "C" fn pidfd_open(pid: bindings::pid_t, flags: c_uint) -> c_int {
    record(Stage::Validate);
    if flags & !(PIDFD_NONBLOCK | PIDFD_THREAD) != 0 || pid <= 0 {
        return -(bindings::EINVAL as c_int);
    }
    if fail_requested(Stage::Validate) {
        return failure();
    }

    record(Stage::Lookup);
    if fail_requested(Stage::Lookup) {
        return failure();
    }
    // SAFETY: The positive PID is a valid lookup key.
    let pid_ref = unsafe { bindings::rust_helper_pidfd_find_get_pid(pid) };
    if pid_ref.is_null() {
        return -(bindings::ESRCH as c_int);
    }

    // SAFETY: The acquired PID reference remains live for creation.
    let fd = unsafe { pidfd_create(pid_ref, flags) };
    // SAFETY: The reference belongs to this function.
    unsafe { bindings::rust_helper_pidfd_put_pid(pid_ref) };
    record(Stage::Complete);
    fd
}

/// Looks up the PID referenced by a pidfd and acquires a PID reference.
///
/// # Safety
///
/// `flags` must point to writable storage.
#[export]
unsafe extern "C" fn pidfd_get_pid(fd: c_uint, flags: *mut c_uint) -> *mut Pid {
    record(Stage::GetData);
    if fail_requested(Stage::GetData) {
        return error_ptr(failure());
    }

    let (mut held, file) = fdget(fd);
    if file.is_null() {
        fdput(&mut held);
        return error_ptr(-(bindings::EBADF as c_int));
    }

    // SAFETY: The held descriptor owns the live file.
    let pid = unsafe { pidfd_pid(file) };
    if !is_err(pid) {
        // SAFETY: The live pidfd carries a PID that can acquire a reference.
        let acquired = unsafe { bindings::rust_helper_pidfd_get_pid_ref(pid) };
        // SAFETY: The caller supplied writable flag storage.
        unsafe { ptr::write(flags, bindings::rust_helper_pidfd_file_flags(file)) };
        fdput(&mut held);
        return acquired;
    }

    fdput(&mut held);
    pid
}

/// Looks up the task referenced by a pidfd and acquires a task reference.
///
/// # Safety
///
/// `flags` must point to writable storage.
#[export]
unsafe extern "C" fn pidfd_get_task(pidfd: c_int, flags: *mut c_uint) -> *mut Task {
    record(Stage::GetTask);
    if fail_requested(Stage::GetTask) {
        return error_ptr(failure());
    }

    let (pid, pid_type, f_flags) = match pidfd {
        PIDFD_SELF_THREAD => {
            // SAFETY: Current is live.
            let current = unsafe { bindings::rust_helper_pidfd_current() };
            // SAFETY: Current owns both selected PID types.
            let pid = unsafe { bindings::rust_helper_pidfd_get_task_pid(current, PIDTYPE_PID) };
            (pid, PIDTYPE_PID, 0)
        }
        PIDFD_SELF_THREAD_GROUP => {
            // SAFETY: Current is live.
            let current = unsafe { bindings::rust_helper_pidfd_current() };
            // SAFETY: Current owns both selected PID types.
            let pid = unsafe { bindings::rust_helper_pidfd_get_task_pid(current, PIDTYPE_TGID) };
            (pid, PIDTYPE_TGID, 0)
        }
        _ => {
            let mut f_flags = 0;
            // SAFETY: The flag output is valid and the numeric fd is the
            // caller-provided lookup key.
            let pid = unsafe { pidfd_get_pid(pidfd as c_uint, &mut f_flags) };
            if is_err(pid) {
                return pid.cast();
            }
            (pid, PIDTYPE_TGID, f_flags)
        }
    };

    // SAFETY: The acquired PID reference remains live for this lookup.
    let task = unsafe { bindings::rust_helper_pidfd_get_pid_task(pid, pid_type) };
    // SAFETY: The reference belongs to this function.
    unsafe { bindings::rust_helper_pidfd_put_pid(pid) };
    if task.is_null() {
        return error_ptr(-(bindings::ESRCH as c_int));
    }

    // SAFETY: The caller supplied writable flag storage.
    unsafe { ptr::write(flags, f_flags) };
    record(Stage::Complete);
    task
}

/// Computes pidfd readiness from the task exit state.
///
/// # Safety
///
/// `file` and `pts` must obey their original poll callback contracts.
#[export]
unsafe extern "C" fn pidfd_poll(file: *mut File, pts: *mut PollTable) -> c_uint {
    // SAFETY: The poll callback receives a live file.
    let pid = unsafe { pidfd_pid(file) };
    if is_err(pid) {
        return EPOLLERR;
    }

    record(Stage::Poll);
    if fail_requested(Stage::Poll) {
        failure();
        return EPOLLERR;
    }
    // SAFETY: The PID and poll table obey the callback contract.
    unsafe { bindings::rust_helper_pidfd_poll_wait(file, pid, pts) };

    // SAFETY: The poll query holds an RCU read lock.
    unsafe { bindings::rust_helper_pidfd_rcu_read_lock() };
    // SAFETY: The PID remains live during the poll callback.
    let task = unsafe { bindings::rust_helper_pidfd_pid_task(pid, PIDTYPE_PID) };
    let poll_flags = if task.is_null() {
        EPOLLIN | EPOLLRDNORM | EPOLLHUP
    } else {
        // SAFETY: The task is live under RCU.
        let exit_state = unsafe { bindings::rust_helper_pidfd_task_exit_state(task) };
        if exit_state != 0
            // SAFETY: The task is live under RCU.
            && unsafe { !bindings::rust_helper_pidfd_delay_group_leader(task) }
        {
            EPOLLIN | EPOLLRDNORM
        } else {
            0
        }
    };
    // SAFETY: This path owns the RCU read lock acquired above.
    unsafe { bindings::rust_helper_pidfd_rcu_read_unlock() };

    record(Stage::Complete);
    poll_flags
}

/// Wakes waiters on the pidfd exit waitqueue.
///
/// # Safety
///
/// `task` must be a live task.
#[export]
unsafe extern "C" fn do_notify_pidfd(task: *mut Task) {
    record(Stage::Notify);
    if fail_requested(Stage::Notify) {
        failure();
        return;
    }

    // SAFETY: The task is live for this notification.
    unsafe { bindings::rust_helper_pidfd_warn_not_exited(task) };
    // SAFETY: The task is live for this notification.
    let pid = unsafe { bindings::rust_helper_pidfd_task_pid(task) };
    if pid.is_null() {
        return;
    }

    // SAFETY: The task owns a live PID reference for this notification.
    unsafe { bindings::rust_helper_pidfd_wake_notify(pid) };
    record(Stage::Complete);
}

/// Checks whether a PID namespace is visible from the active namespace.
///
/// # Safety
///
/// `pid` must carry a live PID reference.
unsafe fn access_pidfd_pidns(pid: *mut Pid) -> bool {
    // SAFETY: Current is live and supplies the active namespace.
    let active = unsafe { bindings::rust_helper_pidfd_active_ns() };
    // SAFETY: The pidfd-owned PID is live.
    let mut namespace = unsafe { bindings::rust_helper_pidfd_pid_ns(pid) };

    loop {
        if namespace.is_null() {
            return false;
        }
        if namespace == active {
            return true;
        }
        // SAFETY: The namespace is live in the PID namespace hierarchy.
        namespace = unsafe { bindings::rust_helper_pidfd_ns_parent(namespace) };
    }
}

/// Dispatches one validated pidfd signal operation.
///
/// # Safety
///
/// `pid` must remain live and `info` must obey its original pointer contract.
unsafe fn send_signal(
    pid: *mut Pid,
    sig: c_int,
    mut pid_type: c_int,
    info: *mut Siginfo,
    flags: c_uint,
) -> c_int {
    match flags {
        PIDFD_SIGNAL_THREAD => pid_type = PIDTYPE_PID,
        PIDFD_SIGNAL_THREAD_GROUP => pid_type = PIDTYPE_TGID,
        PIDFD_SIGNAL_PROCESS_GROUP => pid_type = PIDTYPE_PGID,
        _ => {}
    }

    record(Stage::SignalInfo);
    if fail_requested(Stage::SignalInfo) {
        return failure();
    }

    let mut kinfo = MaybeUninit::<KernelSiginfo>::uninit();
    if !info.is_null() {
        // SAFETY: The destination and user pointer obey the original syscall
        // pointer contracts.
        let ret = unsafe { bindings::rust_helper_pidfd_copy_siginfo(kinfo.as_mut_ptr(), info) };
        if ret != 0 {
            return ret;
        }
        // SAFETY: The copy helper initialized the kernel signal information.
        let mut kinfo = unsafe { kinfo.assume_init() };
        if sig != kinfo.__bindgen_anon_1.si_signo {
            return -(bindings::EINVAL as c_int);
        }

        // SAFETY: The copied signal information and live PID are stable.
        if (!unsafe { bindings::rust_helper_pidfd_current_pid_is(pid) }
            || pid_type > PIDTYPE_TGID)
            // SAFETY: The copied signal code is available.
            && unsafe {
                bindings::rust_helper_pidfd_si_code_reserved(
                    kinfo.__bindgen_anon_1.si_code,
                )
            }
        {
            return -(bindings::EPERM as c_int);
        }

        record(Stage::SignalSend);
        if fail_requested(Stage::SignalSend) {
            return failure();
        }
        if pid_type == PIDTYPE_PGID {
            // SAFETY: The PID and signal information remain live.
            return unsafe {
                bindings::rust_helper_pidfd_kill_pgrp_info(sig, ptr::from_mut(&mut kinfo), pid)
            };
        }
        // SAFETY: The PID and signal information remain live.
        return unsafe {
            bindings::rust_helper_pidfd_kill_pid_info_type(
                sig,
                ptr::from_mut(&mut kinfo),
                pid,
                pid_type,
            )
        };
    }

    // SAFETY: The kernel signal information output is valid.
    unsafe { bindings::rust_helper_pidfd_prepare_kill_siginfo(sig, kinfo.as_mut_ptr(), pid_type) };
    // SAFETY: The helper initialized the kernel signal information.
    let mut kinfo = unsafe { kinfo.assume_init() };

    record(Stage::SignalSend);
    if fail_requested(Stage::SignalSend) {
        return failure();
    }
    if pid_type == PIDTYPE_PGID {
        // SAFETY: The live PID and initialized signal information are stable.
        return unsafe {
            bindings::rust_helper_pidfd_kill_pgrp_info(sig, ptr::from_mut(&mut kinfo), pid)
        };
    }
    // SAFETY: The live PID and initialized signal information are stable.
    unsafe {
        bindings::rust_helper_pidfd_kill_pid_info_type(
            sig,
            ptr::from_mut(&mut kinfo),
            pid,
            pid_type,
        )
    }
}

/// Sends a signal through a pidfd.
///
/// # Safety
///
/// `info` must obey the original user-pointer contract.
#[export]
unsafe extern "C" fn pidfd_send_signal(
    pidfd: c_int,
    sig: c_int,
    info: *mut Siginfo,
    flags: c_uint,
) -> isize {
    record(Stage::Validate);
    if flags & !PIDFD_SIGNAL_FLAGS != 0 || (flags & PIDFD_SIGNAL_FLAGS).count_ones() > 1 {
        return -(bindings::EINVAL as c_int) as isize;
    }
    if fail_requested(Stage::Validate) {
        return failure() as isize;
    }

    record(Stage::SignalLookup);
    if fail_requested(Stage::SignalLookup) {
        return failure() as isize;
    }

    let (pid, pid_type) = match pidfd {
        PIDFD_SELF_THREAD => {
            // SAFETY: Current is live.
            let current = unsafe { bindings::rust_helper_pidfd_current() };
            // SAFETY: Current owns the selected PID type.
            let pid = unsafe { bindings::rust_helper_pidfd_get_task_pid(current, PIDTYPE_PID) };
            (pid, PIDTYPE_PID)
        }
        PIDFD_SELF_THREAD_GROUP => {
            // SAFETY: Current is live.
            let current = unsafe { bindings::rust_helper_pidfd_current() };
            // SAFETY: Current owns the selected PID type.
            let pid = unsafe { bindings::rust_helper_pidfd_get_task_pid(current, PIDTYPE_TGID) };
            (pid, PIDTYPE_TGID)
        }
        _ => {
            let (mut held, file) = fdget(pidfd as c_uint);
            if file.is_null() {
                return -(bindings::EBADF as c_int) as isize;
            }

            // SAFETY: The held descriptor owns the live file.
            let mut pid = unsafe { pidfd_pid(file) };
            if is_err(pid) {
                // SAFETY: The held file may use the legacy pidfd inode ABI.
                pid = unsafe { bindings::rust_helper_pidfd_tgid_to_pid(file) };
            }
            if is_err(pid) {
                let ret = ptr_error(pid);
                fdput(&mut held);
                return ret as isize;
            }

            // SAFETY: The held file owns the PID for this lookup.
            if unsafe { !access_pidfd_pidns(pid) } {
                fdput(&mut held);
                return -(bindings::EINVAL as c_int) as isize;
            }
            // SAFETY: The held file remains live.
            let pid_type =
                if unsafe { bindings::rust_helper_pidfd_file_flags(file) } & PIDFD_THREAD != 0 {
                    PIDTYPE_PID
                } else {
                    PIDTYPE_TGID
                };
            // SAFETY: The held file and user pointer remain live for delivery.
            let ret = unsafe { send_signal(pid, sig, pid_type, info, flags) };
            fdput(&mut held);
            record(Stage::Complete);
            return ret as isize;
        }
    };

    // SAFETY: The acquired current-task PID reference remains live.
    let ret = unsafe { send_signal(pid, sig, pid_type, info, flags) };
    // SAFETY: The reference belongs to this function.
    unsafe { bindings::rust_helper_pidfd_put_pid(pid) };
    record(Stage::Complete);
    ret as isize
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pidfd_operation_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pidfd_operation_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pidfd_operation_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pidfd_operation_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pidfd_operation_state_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Validate,
        1 => Stage::Lookup,
        2 => Stage::PrepareLock,
        3 => Stage::FdReserve,
        4 => Stage::FileAlloc,
        5 => Stage::Install,
        6 => Stage::GetData,
        7 => Stage::GetTask,
        8 => Stage::SignalLookup,
        9 => Stage::SignalInfo,
        10 => Stage::SignalSend,
        11 => Stage::Poll,
        12 => Stage::Notify,
        13 => Stage::Complete,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if !fail_requested(stage) {
        return 0;
    }
    failure()
}

const _: () = {
    assert!(Stage::Complete as u32 + 1 == 14);
};
