// SPDX-License-Identifier: GPL-2.0-only

//! Native POSIX CPU timer state.
//!
//! Rust owns CPU clock resolution and reads, POSIX CPU timer creation, expiry
//! conversion, queue insertion and removal, timer replacement, remaining-time
//! calculation, cancellation, periodic rearming, process-wide accounting
//! activation, RLIMIT_CPU updates, and task-work teardown. C retains the task
//! and signal layouts, sighand locking, cputime architecture operations, signal
//! delivery, task-work scheduling, nanosleep, and the complete fallback.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Itimer = bindings::k_itimer;
type Base = bindings::posix_cputimer_base;
type Pct = bindings::posix_cputimers;
type Task = bindings::task_struct;
type Timespec = bindings::timespec64;
type ItimerSpec = bindings::itimerspec64;

const CPUCLOCK_PROF: usize = bindings::CPUCLOCK_PROF as usize;
const CPUCLOCK_MAX: usize = bindings::CPUCLOCK_MAX as usize;
const CPUCLOCK_SCHED: c_uint = bindings::CPUCLOCK_SCHED;
const CPUCLOCK_CLOCK_MASK: c_uint = bindings::CPUCLOCK_CLOCK_MASK;
const CPUCLOCK_PERTHREAD_MASK: c_uint = bindings::CPUCLOCK_PERTHREAD_MASK;
const POSIX_TIMER_ARMED: c_int = 1;
const TIMER_RETRY: c_int = 1;

#[derive(Clone, Copy)]
enum Stage {
    Clock = 0,
    Create = 1,
    Set = 2,
    Get = 3,
    Del = 4,
    Rearm = 5,
    Exit = 6,
    Work = 7,
    Process = 8,
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_POSIX_CPU_STAGE_COUNT as usize;
#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn clock_index(clock: c_int) -> c_uint {
    clock as c_uint & CPUCLOCK_CLOCK_MASK
}

fn clock_is_thread(clock: c_int) -> bool {
    clock as c_uint & CPUCLOCK_PERTHREAD_MASK != 0
}

fn ns_to_timespec(nsec: i64) -> Timespec {
    // SAFETY: The helper only converts a scalar time value.
    unsafe { bindings::ns_to_timespec64(nsec) }
}

fn timespec_to_ktime(ts: &Timespec) -> i64 {
    // SAFETY: The caller supplies a live timespec.
    unsafe { bindings::rust_helper_posix_cpu_timespec_to_ktime(ts) }
}

/// Samples one validated CPU clock.
///
/// # Safety
///
/// `task` must be live for the duration of the call. A process clock sample
/// that enables accounting must be protected by the task sighand lock.
unsafe fn sample(clock: c_int, task: *mut Task, start: bool) -> u64 {
    let index = clock_index(clock);
    if clock_is_thread(clock) {
        // SAFETY: The caller supplies a live task and validated clock.
        unsafe { bindings::rust_helper_posix_cpu_sample_task(index as c_int, task) }
    } else {
        // SAFETY: The caller supplies a live task and validated process clock.
        unsafe { bindings::rust_helper_posix_cpu_sample_group(index as c_int, task, start) }
    }
}

/// Returns the process or thread timer base for one validated clock.
///
/// # Safety
///
/// `task` and its signal state must be live and the sighand lock must be held.
unsafe fn timer_base(timer: *mut Itimer, task: *mut Task) -> *mut Base {
    // SAFETY: The caller supplies a live timer.
    let clock = unsafe { (*timer).it_clock };
    // SAFETY: The caller holds the sighand lock for a live task.
    let pct = unsafe {
        if clock_is_thread(clock) {
            ptr::addr_of_mut!((*task).posix_cputimers)
        } else {
            ptr::addr_of_mut!((*(*task).signal).posix_cputimers)
        }
    };
    // SAFETY: A validated CPU clock maps to one timer base.
    unsafe { ptr::addr_of_mut!((*pct).bases[clock_index(clock) as usize]) }
}

fn bump_timer(timer: *mut Itimer, now: u64) -> u64 {
    // SAFETY: The caller supplies a live timer whose lock is held.
    let cpu = unsafe { ptr::addr_of_mut!((*timer).it.cpu) };
    // SAFETY: The caller guarantees timer ownership and lock protection.
    let interval = unsafe { (*timer).it_interval as u64 };
    // SAFETY: The caller guarantees timer ownership and lock protection.
    let mut expires = unsafe { (*cpu).node.expires } as u64;

    if interval == 0 || now < expires {
        return expires;
    }

    let mut incr = interval;
    let mut delta = now.wrapping_add(incr).wrapping_sub(expires);
    let mut bit = 0u32;

    while incr < delta.wrapping_sub(incr) {
        incr <<= 1;
        bit += 1;
    }

    loop {
        if delta >= incr {
            expires = expires.wrapping_add(incr);
            // SAFETY: The caller guarantees exclusive timer access.
            unsafe {
                (*cpu).node.expires = expires as i64;
                (*timer).it_overrun = (*timer).it_overrun.wrapping_add(1i64 << bit);
            }
            delta -= incr;
        }
        if bit == 0 {
            break;
        }
        incr >>= 1;
        bit -= 1;
    }

    expires
}

/// Returns the remaining value of a CPU timer.
///
/// # Safety
///
/// `timer` must be live and protected by its timer lock.
unsafe fn timer_value(timer: *mut Itimer, output: *mut ItimerSpec, now: u64) {
    // SAFETY: The caller supplies a live timer and output storage.
    let sigev_none = unsafe { (*timer).it_sigev_notify as c_uint == bindings::SIGEV_NONE };
    // SAFETY: The caller supplies a live timer.
    let interval = unsafe { (*timer).it_interval as u64 };
    // SAFETY: The caller supplies a live timer.
    let status = unsafe { (*timer).it_status };
    let expires = if interval != 0 && status != POSIX_TIMER_ARMED {
        bump_timer(timer, now)
    } else {
        // SAFETY: The caller supplies a live timer.
        unsafe { (*timer).it.cpu.node.expires as u64 }
    };

    if now < expires {
        // SAFETY: The output pointer is valid.
        unsafe {
            (*output).it_value = ns_to_timespec(expires.wrapping_sub(now) as i64);
        }
    } else if !sigev_none {
        // SAFETY: The output pointer is valid.
        unsafe {
            (*output).it_value.tv_nsec = 1;
        }
    }
}

/// Arms one CPU timer in its expiration queue.
///
/// # Safety
///
/// `timer` and `task` must be live and the task sighand lock must be held.
unsafe fn arm_timer(timer: *mut Itimer, task: *mut Task) {
    // SAFETY: The caller holds the sighand lock for a live task.
    let base = unsafe { timer_base(timer, task) };
    // SAFETY: The caller supplies a live timer.
    let expires = unsafe { (*timer).it.cpu.node.expires as u64 };

    // SAFETY: The caller holds the sighand lock for a live timer.
    unsafe { (*timer).it_status = POSIX_TIMER_ARMED };
    // SAFETY: The helper inserts the timer in the base's ordered queue.
    if unsafe { !bindings::rust_helper_posix_cpu_timer_enqueue(timer, base) } {
        return;
    }

    // SAFETY: The sighand lock protects the expiration cache.
    if expires < unsafe { (*base).nextevt } {
        // SAFETY: The sighand lock protects the expiration cache.
        unsafe { (*base).nextevt = expires };
    }

    // SAFETY: The timer is live and the sighand lock is held.
    unsafe {
        bindings::rust_helper_posix_cpu_tick_dep_set(task, clock_is_thread((*timer).it_clock))
    };
}

/// Disarms one CPU timer.
///
/// # Safety
///
/// `timer` must be live and the task sighand lock must be held.
unsafe fn disarm_timer(timer: *mut Itimer, task: *mut Task) {
    // SAFETY: The helper removes the timer from its ordered queue.
    if unsafe { !bindings::rust_helper_posix_cpu_timer_dequeue(timer) } {
        return;
    }

    // SAFETY: The caller holds the sighand lock for a live task.
    let base = unsafe { timer_base(timer, task) };
    // SAFETY: The caller supplies a live timer.
    let expires = unsafe { (*timer).it.cpu.node.expires as u64 };
    // SAFETY: The sighand lock protects the expiration cache.
    if expires == unsafe { (*base).nextevt } {
        // SAFETY: The sighand lock protects the expiration cache.
        unsafe { (*base).nextevt = 0 };
    }
}

/// Fires one expired CPU timer.
///
/// # Safety
///
/// `timer` must be live and protected by its timer lock.
unsafe fn fire_timer(timer: *mut Itimer) {
    // SAFETY: The caller owns the timer lock.
    unsafe { (*timer).it_status = 0 };

    // SAFETY: The caller owns the timer lock.
    if unsafe { (*timer).it.cpu.nanosleep } {
        // SAFETY: A nanosleep timer owns a live sleeping task reference.
        unsafe { bindings::rust_helper_posix_cpu_timer_wake(timer) };
        // SAFETY: The caller owns the timer lock.
        unsafe { (*timer).it.cpu.node.expires = 0 };
    } else {
        // SAFETY: The caller owns the timer lock.
        unsafe { bindings::rust_helper_posix_cpu_timer_queue_signal(timer) };
        // SAFETY: The caller owns the timer lock.
        if unsafe { (*timer).it_interval == 0 } {
            // SAFETY: The caller owns the timer lock.
            unsafe { (*timer).it.cpu.node.expires = 0 };
        }
    }
}

/// Initializes process-wide CPU timer state.
///
/// # Safety
///
/// `pct` must point to writable timer state.
#[no_mangle]
unsafe extern "C" fn posix_cputimers_group_init(pct: *mut Pct, cpu_limit: u64) {
    // SAFETY: The caller supplies writable timer state.
    unsafe { bindings::rust_helper_posix_cpu_cputimers_init(pct) };
    if cpu_limit != u64::MAX {
        // SAFETY: The caller supplies writable timer state.
        unsafe {
            (*pct).bases[CPUCLOCK_PROF].nextevt =
                cpu_limit.wrapping_mul(u64::from(bindings::NSEC_PER_SEC));
            (*pct).timers_active = 1;
        }
    }
}

/// Updates the process CPU timer used by `RLIMIT_CPU`.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn update_rlimit_cpu(task: *mut Task, rlim_new: usize) -> c_int {
    if fail_requested(Stage::Process) {
        failure();
        return -(bindings::ESRCH as c_int);
    }
    let mut nsecs = (rlim_new as u64).wrapping_mul(u64::from(bindings::NSEC_PER_SEC));
    let mut flags = 0usize;
    // SAFETY: The caller supplies a live task and writable lock flags.
    if unsafe { bindings::rust_helper_posix_cpu_lock_task_sighand(task, &mut flags) } {
        // SAFETY: The sighand lock is held and process CPU timers are live.
        unsafe {
            set_process_cpu_timer(task, CPUCLOCK_PROF as c_uint, &mut nsecs, ptr::null_mut())
        };
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_posix_cpu_unlock_task_sighand(task, flags) };
        0
    } else {
        -(bindings::ESRCH as c_int)
    }
}

/// Samples atomic process CPU time.
///
/// # Safety
///
/// `task` must be live and its sighand lock must be held.
#[no_mangle]
unsafe extern "C" fn thread_group_sample_cputime(task: *mut Task, samples: *mut u64) {
    // SAFETY: The caller holds the task sighand lock.
    unsafe { bindings::rust_helper_posix_cpu_group_sample(task, samples) };
}

/// Returns the resolution of one CPU clock.
///
/// # Safety
///
/// `tp` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn posix_cpu_clock_getres(clock: c_int, tp: *mut Timespec) -> c_int {
    record(Stage::Clock);
    if fail_requested(Stage::Clock) {
        failure();
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The helper validates a scalar clock identifier.
    if !unsafe { bindings::rust_helper_posix_cpu_validate_clock(clock, false) } {
        failure();
        return -(bindings::EINVAL as c_int);
    }

    let nsec = if clock_index(clock) == CPUCLOCK_SCHED {
        1
    } else {
        // SAFETY: The helper returns a scalar computed with the target HZ.
        unsafe { bindings::rust_helper_posix_cpu_clock_resolution() as c_int }
    };
    // SAFETY: The caller supplies writable output storage.
    unsafe {
        (*tp).tv_sec = 0;
        (*tp).tv_nsec = nsec as isize;
    }
    0
}

/// Rejects attempts to set one CPU clock.
///
/// # Safety
///
/// This function has no pointer arguments.
#[no_mangle]
unsafe extern "C" fn posix_cpu_clock_set(clock: c_int, _tp: *const Timespec) -> c_int {
    record(Stage::Clock);
    // SAFETY: The helper checks that the clock can target a permitted task.
    if unsafe { bindings::rust_helper_posix_cpu_validate_clock(clock, false) } {
        -(bindings::EPERM as c_int)
    } else {
        -(bindings::EINVAL as c_int)
    }
}

/// Reads one process or thread CPU clock.
///
/// # Safety
///
/// `tp` must point to writable output storage.
#[no_mangle]
unsafe extern "C" fn posix_cpu_clock_get(clock: c_int, tp: *mut Timespec) -> c_int {
    record(Stage::Clock);
    // SAFETY: The helper enters RCU and returns a borrowed live task.
    let task = unsafe { bindings::rust_helper_posix_cpu_task_rcu(clock, true) };
    if task.is_null() {
        // SAFETY: This balances the RCU read lock acquired by the helper.
        unsafe { bindings::rust_helper_posix_cpu_rcu_unlock() };
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The helper acquired RCU and returned a live task.
    let now = unsafe { sample(clock, task, false) };
    // SAFETY: This balances the RCU read lock acquired by the helper.
    unsafe { bindings::rust_helper_posix_cpu_rcu_unlock() };
    // SAFETY: The caller supplies writable output storage.
    unsafe { *tp = ns_to_timespec(now as i64) };
    0
}

/// Creates one POSIX CPU timer.
///
/// # Safety
///
/// `timer` must point to writable, initialized POSIX timer storage.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timer_create(timer: *mut Itimer) -> c_int {
    record(Stage::Create);
    if fail_requested(Stage::Create) {
        failure();
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The caller supplies writable timer storage.
    let clock = unsafe { (*timer).it_clock };
    // SAFETY: The helper validates the clock and takes one PID reference.
    let pid = unsafe { bindings::rust_helper_posix_cpu_timer_pid(clock) };
    if pid.is_null() {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The PID reference and timer storage are live and writable.
    unsafe { bindings::rust_helper_posix_cpu_timer_prepare(timer, pid) };
    0
}

/// Sets or replaces one POSIX CPU timer.
///
/// # Safety
///
/// `timer` must be live and locked. `new` must be valid, and `old` must be
/// writable when non-null.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timer_set(
    timer: *mut Itimer,
    timer_flags: c_int,
    new: *mut ItimerSpec,
    old: *mut ItimerSpec,
) -> c_int {
    record(Stage::Set);
    if fail_requested(Stage::Set) {
        failure();
        return TIMER_RETRY;
    }

    let mut flags = 0usize;
    // SAFETY: The helper looks up the target and locks its sighand.
    let task = unsafe { bindings::rust_helper_posix_cpu_lock_sighand(timer, &mut flags) };
    if task.is_null() {
        return -(bindings::ESRCH as c_int);
    }

    // SAFETY: The caller supplies valid timer and output storage.
    let new_expires = unsafe { timespec_to_ktime(&(*new).it_value) as u64 };
    // SAFETY: The caller supplies a live timer.
    let old_expires = unsafe { (*timer).it.cpu.node.expires as u64 };
    // SAFETY: The caller supplies a live timer.
    let sigev_none = unsafe { (*timer).it_sigev_notify as c_uint == bindings::SIGEV_NONE };

    let mut ret = 0;
    // SAFETY: The timer lock and sighand lock are held.
    if unsafe { bindings::rust_helper_posix_cpu_timer_on_expiry(timer) } {
        ret = TIMER_RETRY;
    } else {
        // SAFETY: The sighand lock protects the timer queue.
        unsafe {
            bindings::rust_helper_posix_cpu_timer_dequeue(timer);
            (*timer).it_status = 0;
        }
    }

    // SAFETY: The helper samples the clock under the required task lock.
    let now = unsafe { sample((*timer).it_clock, task, !sigev_none) };

    if !old.is_null() {
        // SAFETY: The caller supplies writable output storage.
        unsafe { *old = ItimerSpec::default() };
        if old_expires != 0 {
            // SAFETY: The timer lock and sighand lock are held.
            unsafe { timer_value(timer, old, now) };
        }
    }

    if ret != 0 {
        // SAFETY: This releases the sighand lock acquired above.
        unsafe { bindings::rust_helper_posix_cpu_unlock_sighand(task, flags) };
        return ret;
    }

    let new_expires = if new_expires != 0 && timer_flags & bindings::TIMER_ABSTIME as c_int == 0 {
        new_expires.wrapping_add(now)
    } else {
        new_expires
    };
    // SAFETY: The sighand lock protects timer state.
    unsafe { (*timer).it.cpu.node.expires = new_expires as i64 };

    if !sigev_none {
        if new_expires != 0 && now < new_expires {
            // SAFETY: The timer lock and sighand lock are held.
            unsafe { arm_timer(timer, task) };
        } else {
            // SAFETY: The sighand lock protects the deadline cache.
            let base = unsafe { timer_base(timer, task) };
            // SAFETY: The sighand lock protects the deadline cache.
            unsafe { (*base).nextevt = 0 };
        }
    }

    // SAFETY: This releases the sighand lock acquired above.
    unsafe { bindings::rust_helper_posix_cpu_unlock_sighand(task, flags) };
    // SAFETY: The caller owns the timer lock.
    unsafe { bindings::rust_helper_posix_cpu_timer_set_common(timer, new) };

    if !sigev_none && new_expires != 0 && now >= new_expires {
        // SAFETY: The caller owns the timer lock.
        unsafe { fire_timer(timer) };
    }
    ret
}

/// Reads one POSIX CPU timer.
///
/// # Safety
///
/// `timer` must be live and protected by its timer lock. `itp` must be
/// writable.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timer_get(timer: *mut Itimer, itp: *mut ItimerSpec) {
    record(Stage::Get);
    // SAFETY: The helper enters RCU and returns a borrowed live timer target.
    let task = unsafe { bindings::rust_helper_posix_cpu_timer_task_rcu(timer) };
    // SAFETY: The caller supplies a live timer.
    let expires = unsafe { (*timer).it.cpu.node.expires };
    if !task.is_null() && expires != 0 {
        // SAFETY: The timer lock protects the interval.
        unsafe { (*itp).it_interval = ns_to_timespec((*timer).it_interval) };
        // SAFETY: The task is live under RCU and the clock is validated.
        let now = unsafe { sample((*timer).it_clock, task, false) };
        // SAFETY: The timer lock protects timer state.
        unsafe { timer_value(timer, itp, now) };
    }
    // SAFETY: This balances the RCU read lock acquired by the helper.
    unsafe { bindings::rust_helper_posix_cpu_rcu_unlock() };
}

/// Destroys one POSIX CPU timer.
///
/// # Safety
///
/// `timer` must be live and locked.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timer_del(timer: *mut Itimer) -> c_int {
    record(Stage::Del);
    if fail_requested(Stage::Del) {
        failure();
        return TIMER_RETRY;
    }

    let mut flags = 0usize;
    // SAFETY: The helper looks up the target and locks its sighand.
    let task = unsafe { bindings::rust_helper_posix_cpu_lock_sighand(timer, &mut flags) };
    let mut ret = 0;

    if !task.is_null() {
        // SAFETY: The timer lock and sighand lock are held.
        if unsafe { bindings::rust_helper_posix_cpu_timer_on_expiry(timer) } {
            ret = TIMER_RETRY;
        } else {
            // SAFETY: The timer lock and sighand lock are held.
            unsafe { disarm_timer(timer, task) };
        }
        // SAFETY: This releases the sighand lock acquired above.
        unsafe { bindings::rust_helper_posix_cpu_unlock_sighand(task, flags) };
    }

    if ret == 0 {
        // SAFETY: The caller owns the timer and its target PID reference.
        unsafe {
            bindings::put_pid((*timer).it.cpu.pid);
            (*timer).it_status = 0;
        }
    }
    ret
}

/// Rearms one periodic POSIX CPU timer.
///
/// # Safety
///
/// `timer` must be live and locked.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timer_rearm(timer: *mut Itimer) -> bool {
    record(Stage::Rearm);
    if fail_requested(Stage::Rearm) {
        failure();
        return true;
    }

    let mut flags = 0usize;
    // SAFETY: The helper looks up the target and locks its sighand.
    let task = unsafe { bindings::rust_helper_posix_cpu_lock_sighand(timer, &mut flags) };
    if task.is_null() {
        return true;
    }

    // SAFETY: The task is live and its sighand lock is held.
    let now = unsafe { sample((*timer).it_clock, task, true) };
    bump_timer(timer, now);
    // SAFETY: The timer lock and sighand lock are held.
    unsafe { arm_timer(timer, task) };
    // SAFETY: This releases the sighand lock acquired above.
    unsafe { bindings::rust_helper_posix_cpu_unlock_sighand(task, flags) };
    true
}

/// Removes all queued timers from one CPU timer container.
///
/// # Safety
///
/// `pct` must be live and its sighand lock must be held.
unsafe fn cleanup_timers(pct: *mut Pct) {
    for index in 0..CPUCLOCK_MAX {
        // SAFETY: The sighand lock protects every timer queue in the container.
        unsafe { bindings::rust_helper_posix_cpu_cleanup_timerqueue(pct, index as c_uint) };
    }
}

/// Removes timers queued for one exiting task.
///
/// # Safety
///
/// `task` must be live and its sighand lock must be held.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timers_exit(task: *mut Task) {
    record(Stage::Exit);
    // SAFETY: The caller holds the task sighand lock.
    unsafe { cleanup_timers(ptr::addr_of_mut!((*task).posix_cputimers)) };
}

/// Removes timers queued for one exiting thread group.
///
/// # Safety
///
/// `task` must be live and its sighand lock must be held.
#[no_mangle]
unsafe extern "C" fn posix_cpu_timers_exit_group(task: *mut Task) {
    record(Stage::Exit);
    // SAFETY: The caller holds the task group sighand lock.
    unsafe { cleanup_timers(ptr::addr_of_mut!((*(*task).signal).posix_cputimers)) };
}

/// Clears stale task-work state copied from a parent task.
///
/// # Safety
///
/// `task` must be live and exclusively initialized by the caller.
#[no_mangle]
unsafe extern "C" fn clear_posix_cputimers_work(task: *mut Task) {
    record(Stage::Work);
    // SAFETY: The helper resets the task-work callback and mutex.
    unsafe {
        bindings::rust_helper_posix_cpu_clear_work_entry(task);
        bindings::rust_helper_posix_cpu_init_work_mutex(task);
        (*task).posix_cputimers_work.scheduled = 0;
    }
}

/// Initializes task work for the init task.
///
/// # Safety
///
/// This runs during initialization for the current task.
#[no_mangle]
unsafe extern "C" fn posix_cputimers_init_work() {
    record(Stage::Work);
    // SAFETY: The helper returns the live current init task.
    let task = unsafe { bindings::rust_helper_posix_cpu_current() };
    // SAFETY: The Rust entry resets the current task's copied work state.
    unsafe { clear_posix_cputimers_work(task) };
}

/// Sets one process-wide special CPU timer.
///
/// # Safety
///
/// `task` must be live and its sighand lock must be held. `newval` must be
/// valid, and `oldval` must be writable when non-null.
#[no_mangle]
unsafe extern "C" fn set_process_cpu_timer(
    task: *mut Task,
    clock: c_uint,
    newval: *mut u64,
    oldval: *mut u64,
) {
    record(Stage::Process);
    if clock >= CPUCLOCK_SCHED {
        return;
    }

    // SAFETY: The caller holds the sighand lock for a live task.
    let next = unsafe {
        ptr::addr_of_mut!((*(*task).signal).posix_cputimers.bases[clock as usize].nextevt)
    };
    // SAFETY: The task is live and its sighand lock is held.
    let now = unsafe { sample(clock as c_int, task, true) };

    if !oldval.is_null() {
        // SAFETY: The caller supplies a writable old value.
        unsafe {
            if *oldval != 0 {
                if *oldval <= now {
                    *oldval = u64::from(bindings::TICK_NSEC);
                } else {
                    *oldval -= now;
                }
            }
            if *newval != 0 {
                *newval = newval.read().wrapping_add(now);
            }
        }
    }

    // SAFETY: The sighand lock protects the deadline cache.
    unsafe {
        if *newval < *next {
            *next = *newval;
        }
        bindings::rust_helper_posix_cpu_tick_dep_set(task, false);
    }
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_posix_cpu_timer_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_posix_cpu_timer_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_posix_cpu_timer_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_posix_cpu_timer_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
/// Exercises the native periodic overrun conversion.
///
/// # Safety
///
/// This test entry uses scalar values and local initialized storage only.
#[no_mangle]
unsafe extern "C" fn rust_posix_cpu_timer_state_test_bump(
    expires: u64,
    interval: u64,
    now: u64,
) -> bindings::rust_posix_cpu_timer_value {
    let mut timer = Itimer {
        it_interval: interval as i64,
        it_overrun: -1,
        ..Itimer::default()
    };
    timer.it.cpu.node.expires = expires as i64;
    let remaining = bump_timer(&mut timer, now);
    bindings::rust_posix_cpu_timer_value {
        remaining,
        overrun: timer.it_overrun,
    }
}

#[cfg(CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_posix_cpu_timer_state_test_observe_all() {
    for stage in [
        Stage::Clock,
        Stage::Create,
        Stage::Set,
        Stage::Get,
        Stage::Del,
        Stage::Rearm,
        Stage::Exit,
        Stage::Work,
        Stage::Process,
    ] {
        record(stage);
    }
}
