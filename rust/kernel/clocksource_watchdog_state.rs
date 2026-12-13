// SPDX-License-Identifier: GPL-2.0-only

//! Native clocksource watchdog state.
//!
//! Rust owns watchdog selection, frequency and inter-CPU validation, unstable
//! demotion, timer and work callbacks, reset sequencing, and stop-and-restart
//! policy. C retains the clocksource and watchdog layouts, raw and
//! interrupt-safe locking, timer and workqueue primitives, CPU and NUMA topology,
//! clocksource reads, logging, and the complete fallback.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type ClockSource = bindings::clocksource;
type CpuData = bindings::watchdog_cpu_data;

const WD_SUCCESS: c_uint = bindings::wd_result_WD_SUCCESS;
const WD_FREQ_NO_WATCHDOG: c_uint = bindings::wd_result_WD_FREQ_NO_WATCHDOG;
const WD_FREQ_TIMEOUT: c_uint = bindings::wd_result_WD_FREQ_TIMEOUT;
const WD_FREQ_RESET: c_uint = bindings::wd_result_WD_FREQ_RESET;
const WD_FREQ_SKEWED: c_uint = bindings::wd_result_WD_FREQ_SKEWED;
const WD_CPU_TIMEOUT: c_uint = bindings::wd_result_WD_CPU_TIMEOUT;
const WD_CPU_SKEWED: c_uint = bindings::wd_result_WD_CPU_SKEWED;

const CLOCK_SOURCE_IS_CONTINUOUS: usize = bindings::CLOCK_SOURCE_IS_CONTINUOUS as usize;
const CLOCK_SOURCE_MUST_VERIFY: usize = bindings::CLOCK_SOURCE_MUST_VERIFY as usize;
const CLOCK_SOURCE_CALIBRATED: usize = bindings::CLOCK_SOURCE_CALIBRATED as usize;
const CLOCK_SOURCE_WATCHDOG: usize = bindings::CLOCK_SOURCE_WATCHDOG as usize;
const CLOCK_SOURCE_VALID_FOR_HRES: usize = bindings::CLOCK_SOURCE_VALID_FOR_HRES as usize;
const CLOCK_SOURCE_UNSTABLE: usize = bindings::CLOCK_SOURCE_UNSTABLE as usize;
const CLOCK_SOURCE_RESELECT: usize = bindings::CLOCK_SOURCE_RESELECT as usize;
const CLOCK_SOURCE_WDTEST: usize = bindings::CLOCK_SOURCE_WDTEST as usize;
const CLOCK_SOURCE_WDTEST_PERCPU: usize = bindings::CLOCK_SOURCE_WDTEST_PERCPU as usize;

const WATCHDOG_READOUT_MAX_NS: u64 = 50_000;
const WATCHDOG_DEFAULT_TIMEOUT_NS: u64 = 50_000;
const WATCHDOG_NUMA_MULTIPLIER_NS: u64 = WATCHDOG_DEFAULT_TIMEOUT_NS / 10;
const WATCHDOG_NUMA_MAX_TIMEOUT_NS: u64 = 500_000;
const SHIFT_500PPM: u32 = 11;
const SHIFT_4000PPM: u32 = 8;
const WATCHDOG_FREQ_RETRIES: u32 = 3;
const WATCHDOG_REMOTE_MAX_SEQ: c_int = 10;

#[derive(Clone, Copy)]
enum Stage {
    Enqueue = 0,
    Start = 1,
    Stop = 2,
    Select = 3,
    Frequency = 4,
    CpuSkew = 5,
    Result = 6,
    Unstable = 7,
    Kthread = 8,
}

#[derive(Clone, Copy)]
enum Action {
    Stable = 0,
    Ignore = 1,
    Retry = 2,
    Unstable = 3,
    RemoteRetry = 4,
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_CLOCKSOURCE_WD_STAGE_COUNT as usize;
#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn ppm_shift(watchdog_calibrated: bool, source_calibrated: bool) -> u32 {
    if watchdog_calibrated && source_calibrated {
        SHIFT_500PPM
    } else {
        SHIFT_4000PPM
    }
}

fn frequency_matches(
    readout: u64,
    watchdog_delta: u64,
    source_delta: u64,
    source_max_idle: u64,
    watchdog_max_idle: u64,
    shift: u32,
) -> bool {
    if readout > WATCHDOG_READOUT_MAX_NS {
        return false;
    }

    let max_delta = watchdog_delta.max(source_delta);
    if max_delta > source_max_idle || max_delta > watchdog_max_idle {
        return false;
    }

    watchdog_delta.abs_diff(source_delta) < (max_delta >> shift).wrapping_add(readout)
}

fn remote_timeout(nr_nodes: c_uint, distance: c_uint) -> u64 {
    if nr_nodes == 1 {
        return WATCHDOG_DEFAULT_TIMEOUT_NS;
    }

    u64::from(distance)
        .wrapping_mul(WATCHDOG_NUMA_MULTIPLIER_NS)
        .min(WATCHDOG_NUMA_MAX_TIMEOUT_NS)
}

fn result_action(result: c_uint) -> Action {
    match result {
        WD_SUCCESS => Action::Stable,
        WD_FREQ_NO_WATCHDOG | WD_FREQ_RESET => Action::Ignore,
        WD_FREQ_TIMEOUT => Action::Retry,
        WD_FREQ_SKEWED | WD_CPU_SKEWED => Action::Unstable,
        WD_CPU_TIMEOUT => Action::RemoteRetry,
        _ => Action::Retry,
    }
}

fn invalidate_reference(cs: *mut ClockSource) {
    // SAFETY: The caller supplies a live clocksource.
    unsafe { (*cs).flags &= !CLOCK_SOURCE_WATCHDOG };
}

fn reset_reference(cs: *mut ClockSource) {
    // SAFETY: The caller supplies a live clocksource.
    unsafe { (*cs).flags |= CLOCK_SOURCE_WATCHDOG };
}

/// Marks one remote CPU result unless another CPU already reported one.
///
/// # Safety
///
/// `wd` must remain live and belong to one per-CPU watchdog slot.
unsafe fn set_result(wd: *mut CpuData, result: c_uint) {
    // SAFETY: This lock protects remote result publication.
    unsafe { bindings::rust_helper_clocksource_wd_lock() };
    // SAFETY: The lock above protects the remote result.
    unsafe {
        if (*wd).result == WD_SUCCESS {
            bindings::rust_helper_clocksource_wd_set_seq(wd, WATCHDOG_REMOTE_MAX_SEQ);
            (*wd).result = result;
        }
        bindings::rust_helper_clocksource_wd_unlock();
    }
}

/// Waits for a peer CPU to advance the handoff sequence.
///
/// # Safety
///
/// `wd` must remain live during the handoff.
unsafe fn wait_seq(wd: *mut CpuData, start: u64, seq: c_int) -> bool {
    let mut count = 0;

    // SAFETY: The caller supplies a live per-CPU watchdog slot.
    while unsafe { bindings::rust_helper_clocksource_wd_seq(wd) } < seq {
        // SAFETY: The peer publishes this field with READ_ONCE() semantics.
        if unsafe { (*wd).result } != WD_SUCCESS {
            return false;
        }

        if count == 5000 {
            // SAFETY: The helper returns a monotonic scalar time value.
            if unsafe { bindings::rust_helper_clocksource_wd_now() }.wrapping_sub(start)
                // SAFETY: The caller supplies a live watchdog slot.
                >= unsafe { (*wd).timeout_ns }
            {
                // SAFETY: The slot is live and result publication is serialized.
                unsafe { set_result(wd, WD_CPU_TIMEOUT) };
                return false;
            }
            count = 0;
        }

        // SAFETY: The helper emits the architecture pause instruction.
        unsafe { bindings::rust_helper_clocksource_wd_cpu_relax() };
        count += 1;
    }

    seq < WATCHDOG_REMOTE_MAX_SEQ
}

/// Runs one side of an inter-CPU sequence handoff.
///
/// # Safety
///
/// `wd` must remain live and `wd->cs` must point to a live clocksource.
#[no_mangle]
unsafe extern "C" fn watchdog_check_skew(wd: *mut CpuData, index: c_int) {
    // SAFETY: The helper returns a scalar monotonic start time.
    let start = unsafe { bindings::rust_helper_clocksource_wd_now() };
    let local = index as usize;
    let remote = local ^ 1;
    // SAFETY: The caller guarantees that the slot owns a live clocksource.
    let cs = unsafe { (*wd).cs };

    // SAFETY: The caller guarantees that the slot and clocksource are live.
    unsafe {
        (*wd).cpu_ts[local] = bindings::rust_helper_clocksource_read_one(cs);
        bindings::rust_helper_clocksource_wd_seq_inc(wd);
    }

    let mut seq = index + 2;
    while seq < WATCHDOG_REMOTE_MAX_SEQ {
        // SAFETY: The caller guarantees a live slot for the handoff.
        if !unsafe { wait_seq(wd, start, seq) } {
            return;
        }

        // SAFETY: The clocksource is live during the handoff.
        let now = unsafe { bindings::rust_helper_clocksource_read_one(cs) };
        // SAFETY: The local timestamp is owned by this sequence side.
        unsafe {
            (*wd).cpu_ts[local] = now;
        }
        // SAFETY: The peer stores the opposite timestamp under the handoff protocol.
        let prev = unsafe { (*wd).cpu_ts[remote] };
        // SAFETY: The clocksource mask defines modular cycle subtraction.
        let delta = now.wrapping_sub(prev) & unsafe { (*cs).mask };

        // SAFETY: The clocksource is live.
        if delta > unsafe { (*cs).max_raw_delta } {
            // SAFETY: The slot is live and result publication is serialized.
            unsafe { set_result(wd, WD_CPU_SKEWED) };
            return;
        }

        // SAFETY: The slot is live and the peer waits for this increment.
        unsafe {
            bindings::rust_helper_clocksource_wd_seq_inc(wd);
        }
        seq += 2;
    }
}

/// Handles the remote side of one inter-CPU skew check.
///
/// # Safety
///
/// This callback runs on the target CPU with a live per-CPU watchdog slot.
#[no_mangle]
unsafe extern "C" fn watchdog_check_skew_remote(_unused: *mut core::ffi::c_void) {
    // SAFETY: The helper returns this CPU's live watchdog slot.
    let wd = unsafe { bindings::rust_helper_clocksource_wd_this_cpu_data() };
    // SAFETY: The slot is live and the matching decrement follows.
    unsafe {
        bindings::rust_helper_clocksource_wd_remote_inc(wd);
        watchdog_check_skew(wd, 1);
        bindings::rust_helper_clocksource_wd_remote_dec(wd);
    }
}

/// Runs the skew check for one selected remote CPU.
///
/// # Safety
///
/// `cs` must be a live watched clocksource.
unsafe fn check_cpu_skew_remote(cs: *mut ClockSource, cpu: c_uint) {
    // SAFETY: The helper returns the live slot for the selected CPU.
    let wd = unsafe { bindings::rust_helper_clocksource_wd_cpu_data(cpu) };
    // SAFETY: The helper returns the global watchdog state.
    let data = unsafe { bindings::rust_helper_clocksource_wd_data() };

    // SAFETY: The slot and global state are live.
    if unsafe {
        bindings::rust_helper_clocksource_wd_remote_inprogress(wd) != 0
            || bindings::rust_helper_clocksource_wd_csd_locked(wd)
    } {
        // SAFETY: The global result is published to the watchdog loop.
        unsafe { (*data).result = WD_CPU_TIMEOUT };
        return;
    }

    // SAFETY: The helper returns the current CPU identifier.
    let current = unsafe { bindings::rust_helper_clocksource_wd_current_cpu() };
    // SAFETY: The helper returns the local NUMA node.
    let local_node = unsafe { bindings::rust_helper_clocksource_wd_cpu_node(current) };
    // SAFETY: The helper returns the remote NUMA node.
    let remote_node = unsafe { bindings::rust_helper_clocksource_wd_cpu_node(cpu) };
    // SAFETY: The helper returns the live node distance.
    let distance =
        unsafe { bindings::rust_helper_clocksource_wd_node_distance(local_node, remote_node) };
    // SAFETY: The helper returns the number of online NUMA nodes.
    let nr_nodes = unsafe { bindings::rust_helper_clocksource_wd_nr_nodes() };

    // SAFETY: The selected per-CPU slot is live.
    unsafe {
        bindings::rust_helper_clocksource_wd_set_seq(wd, 0);
        (*wd).result = WD_SUCCESS;
        (*wd).cs = cs;
        (*cs).wd_cpu = current;
        (*wd).timeout_ns = remote_timeout(nr_nodes, distance);
    }

    // SAFETY: The selected slot owns a live call-single-data object.
    if unsafe { bindings::rust_helper_clocksource_wd_dispatch(wd, cpu) } {
        // SAFETY: The global result is published to the watchdog loop.
        unsafe { (*data).result = WD_CPU_TIMEOUT };
        return;
    }

    // SAFETY: The local skew path runs with interrupts disabled.
    unsafe { bindings::rust_helper_clocksource_wd_local_skew(wd) };
    // SAFETY: The local result is copied atomically into global state.
    unsafe { bindings::rust_helper_clocksource_wd_copy_result(wd) };
}

/// Selects the next online CPU and runs an inter-CPU skew check.
///
/// # Safety
///
/// `cs` must be a live watched clocksource.
unsafe fn check_cpu_skew(cs: *mut ClockSource) {
    record(Stage::CpuSkew);
    // SAFETY: The helper returns the global watchdog state.
    let data = unsafe { bindings::rust_helper_clocksource_wd_data() };
    // SAFETY: The caller holds the watchdog lock.
    let cpu = unsafe { (*data).curr_cpu };
    // SAFETY: The helper wraps to the next online CPU.
    let cpu = unsafe { bindings::rust_helper_clocksource_wd_next_cpu(cpu) };
    // SAFETY: The caller holds the watchdog lock.
    unsafe { (*data).curr_cpu = cpu };
    // SAFETY: The helper returns the current CPU identifier.
    if cpu == unsafe { bindings::rust_helper_clocksource_wd_current_cpu() } {
        return;
    }

    // SAFETY: The clocksource is live.
    let flags = unsafe { (*cs).flags };
    if flags & CLOCK_SOURCE_WDTEST != 0 && flags & CLOCK_SOURCE_WDTEST_PERCPU == 0 {
        return;
    }

    // SAFETY: The selected clocksource remains live under the watchdog lock.
    unsafe { check_cpu_skew_remote(cs, cpu) };
}

/// Validates one watched clocksource against the reference watchdog.
///
/// # Safety
///
/// `cs` must be a live watched clocksource and the watchdog lock must be held.
unsafe fn check_frequency(cs: *mut ClockSource, reset_pending: bool) -> bool {
    record(Stage::Frequency);
    if fail_requested(Stage::Frequency) {
        failure();
        // SAFETY: The caller holds the watchdog lock.
        unsafe { (*bindings::rust_helper_clocksource_wd_data()).result = WD_FREQ_TIMEOUT };
        return false;
    }

    // SAFETY: The helper returns the selected live watchdog.
    let watchdog = unsafe { bindings::rust_helper_clocksource_watchdog_current() };
    // SAFETY: The helper returns the global watchdog state.
    let data = unsafe { bindings::rust_helper_clocksource_wd_data() };
    // SAFETY: The caller holds the watchdog lock.
    unsafe { (*data).result = WD_SUCCESS };
    if watchdog.is_null() {
        // SAFETY: The caller holds the watchdog lock.
        unsafe { (*data).result = WD_FREQ_NO_WATCHDOG };
        return false;
    }

    // SAFETY: Both clocksources are live under the watchdog lock.
    let source_flags = unsafe { (*cs).flags };
    if source_flags & CLOCK_SOURCE_WDTEST_PERCPU != 0 {
        return true;
    }
    // SAFETY: The watchdog is live.
    let watchdog_flags = unsafe { (*watchdog).flags };
    let shift = ppm_shift(
        watchdog_flags & CLOCK_SOURCE_CALIBRATED != 0,
        source_flags & CLOCK_SOURCE_CALIBRATED != 0,
    );

    for _ in 0..WATCHDOG_FREQ_RETRIES {
        let mut watchdog_start = 0;
        let mut source_sample = 0;
        let mut watchdog_end = 0;
        // SAFETY: The helper reads both live clocksources with interrupts disabled.
        unsafe {
            bindings::rust_helper_clocksource_read_triplet(
                cs,
                watchdog,
                &mut watchdog_start,
                &mut source_sample,
                &mut watchdog_end,
            )
        };

        // SAFETY: Both clocksources are live.
        let source_last = unsafe { (*cs).wd_last };
        // SAFETY: Both clocksources are live.
        let watchdog_last = unsafe { (*cs).cs_last };
        // SAFETY: The reference clocksource is live.
        let readout = unsafe {
            bindings::rust_helper_clocksource_cycles_to_nsec_safe(
                watchdog,
                watchdog_start,
                watchdog_end,
            )
        };
        if readout > WATCHDOG_READOUT_MAX_NS {
            // SAFETY: The caller holds the watchdog lock.
            unsafe { (*data).wd_seq = readout };
            continue;
        }

        // SAFETY: The caller holds the watchdog lock.
        unsafe {
            (*cs).wd_last = watchdog_start;
            (*cs).cs_last = source_sample;
        }

        if source_flags & CLOCK_SOURCE_WATCHDOG == 0 || reset_pending {
            // SAFETY: The caller holds the watchdog lock.
            unsafe {
                reset_reference(cs);
                (*data).result = WD_FREQ_RESET;
            }
            return false;
        }

        // SAFETY: Both clocksources are live.
        let watchdog_delta = unsafe {
            bindings::rust_helper_clocksource_cycles_to_nsec_safe(
                watchdog,
                watchdog_last,
                watchdog_start,
            )
        };
        // SAFETY: Both clocksources are live.
        let source_delta = unsafe {
            bindings::rust_helper_clocksource_cycles_to_nsec_safe(cs, source_last, source_sample)
        };
        // SAFETY: The caller holds the watchdog lock.
        unsafe {
            (*data).wd_delta = watchdog_delta;
            (*data).cs_delta = source_delta;
        }

        // SAFETY: Both clocksources are live.
        let source_max_idle = unsafe { (*cs).max_idle_ns };
        // SAFETY: Both clocksources are live.
        let watchdog_max_idle = unsafe { (*watchdog).max_idle_ns };
        if watchdog_delta.max(source_delta) > source_max_idle
            || watchdog_delta.max(source_delta) > watchdog_max_idle
        {
            // SAFETY: The caller holds the watchdog lock.
            unsafe {
                reset_reference(cs);
                (*data).result = WD_FREQ_RESET;
            }
            return false;
        }
        if frequency_matches(
            readout,
            watchdog_delta,
            source_delta,
            source_max_idle,
            watchdog_max_idle,
            shift,
        ) {
            return true;
        }

        // SAFETY: The caller holds the watchdog lock.
        unsafe { (*data).result = WD_FREQ_SKEWED };
        return false;
    }

    // SAFETY: The caller holds the watchdog lock.
    unsafe { (*data).result = WD_FREQ_TIMEOUT };
    false
}

fn tick_stable(cs: *mut ClockSource) {
    // SAFETY: The caller supplies a live clocksource.
    if unsafe { bindings::rust_helper_clocksource_current() } != cs {
        return;
    }
    // SAFETY: The clocksource is live.
    if let Some(callback) = unsafe { (*cs).tick_stable } {
        // SAFETY: The callback belongs to the live clocksource.
        unsafe { callback(cs) };
    }
}

fn enable_highres(cs: *mut ClockSource) {
    // SAFETY: The caller supplies a live clocksource.
    let flags = unsafe { (*cs).flags };
    // SAFETY: The helper returns the selected live watchdog.
    let watchdog = unsafe { bindings::rust_helper_clocksource_watchdog_current() };
    if flags & CLOCK_SOURCE_VALID_FOR_HRES != 0
        || flags & CLOCK_SOURCE_IS_CONTINUOUS == 0
        || watchdog.is_null()
        // SAFETY: The selected watchdog is live.
        || unsafe { (*watchdog).flags & CLOCK_SOURCE_IS_CONTINUOUS == 0 }
    {
        return;
    }

    // SAFETY: The caller supplies a live clocksource.
    unsafe { (*cs).flags |= CLOCK_SOURCE_VALID_FOR_HRES };
    // SAFETY: The helper reads the boot completion flag.
    if !unsafe { bindings::rust_helper_clocksource_finished_booting() }
        // SAFETY: The clocksource is live.
        || unsafe { (*cs).flags & CLOCK_SOURCE_WDTEST != 0 }
    {
        return;
    }

    // SAFETY: The helper returns the current clocksource.
    if unsafe { bindings::rust_helper_clocksource_current() } != cs {
        // SAFETY: The clocksource is live.
        unsafe { (*cs).flags |= CLOCK_SOURCE_RESELECT };
        // SAFETY: The helper schedules the watchdog work item.
        unsafe { bindings::rust_helper_clocksource_schedule_work() };
    } else {
        // SAFETY: The helper notifies the tick subsystem.
        unsafe { bindings::rust_helper_clocksource_tick_clock_notify() };
    }
}

fn handle_result(cs: *mut ClockSource) {
    record(Stage::Result);
    // SAFETY: The helper returns global watchdog state.
    let data = unsafe { bindings::rust_helper_clocksource_wd_data() };
    // SAFETY: The caller holds the watchdog lock.
    let result = unsafe { (*data).result };

    match result_action(result) {
        Action::Stable => {
            tick_stable(cs);
            enable_highres(cs);
        }
        Action::Ignore => {}
        Action::Retry => {
            // SAFETY: The clocksource is live.
            unsafe { bindings::rust_helper_clocksource_wd_print_freq_timeout(cs) };
            invalidate_reference(cs);
        }
        Action::RemoteRetry => {
            // SAFETY: The clocksource is live.
            unsafe { bindings::rust_helper_clocksource_wd_print_remote_timeout(cs) };
        }
        Action::Unstable => {
            if result == WD_FREQ_SKEWED {
                // SAFETY: The clocksource is live.
                unsafe { bindings::rust_helper_clocksource_wd_print_freq_skew(cs) };
            } else {
                // SAFETY: The clocksource is live.
                unsafe { bindings::rust_helper_clocksource_wd_print_remote_skew(cs) };
            }
            // SAFETY: The caller holds the watchdog lock.
            unsafe { mark_unstable_locked(cs) };
        }
    }
}

/// Demotes one clocksource while the watchdog lock is held.
///
/// # Safety
///
/// `cs` must be a live clocksource and the watchdog lock must be held.
unsafe fn mark_unstable_locked(cs: *mut ClockSource) {
    // SAFETY: The caller supplies a live clocksource.
    unsafe { (*cs).flags &= !(CLOCK_SOURCE_VALID_FOR_HRES | CLOCK_SOURCE_WATCHDOG) };
    // SAFETY: The caller supplies a live clocksource.
    unsafe { (*cs).flags |= CLOCK_SOURCE_UNSTABLE };

    // SAFETY: The helper checks whether the clocksource is registered.
    if !unsafe { bindings::rust_helper_clocksource_registered(cs) } {
        // SAFETY: The caller supplies a live clocksource.
        unsafe { (*cs).rating = 0 };
        return;
    }

    // SAFETY: The clocksource is live.
    if let Some(callback) = unsafe { (*cs).mark_unstable } {
        // SAFETY: The callback belongs to the live clocksource.
        unsafe { callback(cs) };
    }

    // SAFETY: The helper checks the boot completion flag.
    if unsafe { bindings::rust_helper_clocksource_finished_booting() } {
        // SAFETY: The helper schedules the watchdog work item.
        unsafe { bindings::rust_helper_clocksource_schedule_work() };
    }
}

/// Runs the periodic clocksource watchdog scan.
///
/// # Safety
///
/// This timer callback receives a live timer and runs in timer context.
#[no_mangle]
unsafe extern "C" fn clocksource_watchdog(_unused: *mut bindings::timer_list) {
    // SAFETY: The helper acquires the watchdog spinlock.
    unsafe { bindings::rust_helper_clocksource_wd_lock() };
    // SAFETY: The helper reads the running flag.
    if unsafe { bindings::rust_helper_clocksource_wd_running() } == 0 {
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_clocksource_wd_unlock() };
        return;
    }

    // SAFETY: The helper reads the reset sequence.
    let reset_pending = unsafe { bindings::rust_helper_clocksource_wd_reset_pending() } != 0;
    // SAFETY: The helper returns the first watched clocksource.
    let mut cs = unsafe { bindings::rust_helper_clocksource_wd_list_first() };
    while !cs.is_null() {
        // SAFETY: The next entry remains live under the watchdog lock.
        let next = unsafe { bindings::rust_helper_clocksource_wd_list_next(cs) };
        // SAFETY: The clocksource is live under the watchdog lock.
        if unsafe { (*cs).flags & CLOCK_SOURCE_UNSTABLE != 0 } {
            // SAFETY: The helper checks the boot completion flag.
            if unsafe { bindings::rust_helper_clocksource_finished_booting() } {
                // SAFETY: The helper schedules the watchdog work item.
                unsafe { bindings::rust_helper_clocksource_schedule_work() };
            }
        } else {
            // SAFETY: The clocksource is live under the watchdog lock.
            if unsafe { check_frequency(cs, reset_pending) } {
                // SAFETY: The clocksource is live under the watchdog lock.
                unsafe { check_cpu_skew(cs) };
            }
            handle_result(cs);
        }
        cs = next;
    }

    if reset_pending {
        // SAFETY: The helper decrements the reset sequence.
        unsafe { bindings::rust_helper_clocksource_wd_reset_pending_dec() };
    }

    // SAFETY: The helper checks timer state under the watchdog lock.
    if !unsafe { bindings::rust_helper_clocksource_wd_timer_pending() } {
        // SAFETY: The helper updates the timer expiry.
        unsafe {
            bindings::rust_helper_clocksource_wd_timer_set_next();
            bindings::rust_helper_clocksource_wd_timer_add_local();
        }
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_clocksource_wd_unlock() };
}

/// Starts the watchdog timer when watched clocksources are present.
///
/// # Safety
///
/// The watchdog lock must be held and clocksource state must be initialized.
unsafe fn start_watchdog() {
    record(Stage::Start);
    if fail_requested(Stage::Start) {
        failure();
        return;
    }

    // SAFETY: The helper reads the running flag under the watchdog lock.
    if unsafe { bindings::rust_helper_clocksource_wd_running() } != 0
        // SAFETY: The helper checks the watched list.
        || unsafe { bindings::rust_helper_clocksource_wd_list_empty() }
    {
        return;
    }

    // SAFETY: The helpers initialize and arm the global watchdog timer.
    unsafe {
        bindings::rust_helper_clocksource_wd_timer_setup();
        bindings::rust_helper_clocksource_wd_timer_set_next();
        bindings::rust_helper_clocksource_wd_timer_add_boot_cpu();
        bindings::rust_helper_clocksource_wd_running_set(1);
    }
}

/// Stops the watchdog timer when no watched clocksources remain.
///
/// # Safety
///
/// The watchdog lock must be held and clocksource state must be initialized.
unsafe fn stop_watchdog() {
    record(Stage::Stop);
    // SAFETY: The helper reads the running flag under the watchdog lock.
    if unsafe { bindings::rust_helper_clocksource_wd_running() } == 0
        // SAFETY: The helper checks the watched list.
        || !unsafe { bindings::rust_helper_clocksource_wd_list_empty() }
    {
        return;
    }

    // SAFETY: The helpers stop the global watchdog timer.
    unsafe {
        bindings::rust_helper_clocksource_wd_timer_delete();
        bindings::rust_helper_clocksource_wd_running_set(0);
    }
}

/// Requests a reference-time reset on the next watchdog scan.
///
/// # Safety
///
/// The watchdog subsystem must be initialized.
#[no_mangle]
unsafe extern "C" fn clocksource_resume_watchdog() {
    // SAFETY: The helper increments the reset sequence.
    unsafe { bindings::rust_helper_clocksource_wd_reset_pending_inc() };
}

/// Adds one clocksource to the watchdog lifecycle.
///
/// # Safety
///
/// `cs` must be live and the watchdog lock must be held.
#[no_mangle]
unsafe extern "C" fn clocksource_enqueue_watchdog(cs: *mut ClockSource) {
    record(Stage::Enqueue);
    if fail_requested(Stage::Enqueue) {
        failure();
        return;
    }

    // SAFETY: The helper initializes the live clocksource watchdog node.
    unsafe { bindings::rust_helper_clocksource_wd_list_init(cs) };
    // SAFETY: The clocksource is live under the watchdog lock.
    let flags = unsafe { (*cs).flags };
    if flags & CLOCK_SOURCE_MUST_VERIFY != 0 {
        // SAFETY: The caller holds the watchdog lock.
        unsafe {
            bindings::rust_helper_clocksource_wd_list_add(cs);
            (*cs).flags &= !CLOCK_SOURCE_WATCHDOG;
        }
    } else if flags & CLOCK_SOURCE_IS_CONTINUOUS != 0 {
        // SAFETY: The clocksource is live.
        unsafe { (*cs).flags |= CLOCK_SOURCE_VALID_FOR_HRES };
    }
}

/// Selects or replaces the reference watchdog clocksource.
///
/// # Safety
///
/// The clocksource list must be stable and the watchdog subsystem initialized.
#[no_mangle]
unsafe extern "C" fn clocksource_select_watchdog(fallback: bool) {
    record(Stage::Select);
    if fail_requested(Stage::Select) {
        failure();
        return;
    }

    // SAFETY: The helper acquires the watchdog spinlock with IRQs disabled.
    let irq_flags = unsafe { bindings::rust_helper_clocksource_wd_lock_irqsave() };
    // SAFETY: The helper returns the current watchdog.
    let old_watchdog = unsafe { bindings::rust_helper_clocksource_watchdog_current() };
    if fallback {
        // SAFETY: The caller holds the watchdog lock.
        unsafe { bindings::rust_helper_clocksource_watchdog_set_current(core::ptr::null_mut()) };
    }

    // SAFETY: The helper returns the first registered clocksource.
    let mut cs = unsafe { bindings::rust_helper_clocksource_list_first() };
    while !cs.is_null() {
        // SAFETY: The next entry remains live under the clocksource mutex.
        let next = unsafe { bindings::rust_helper_clocksource_list_next(cs) };
        // SAFETY: The clocksource is live.
        let cs_flags = unsafe { (*cs).flags };
        // SAFETY: The helper returns the current watchdog.
        let watchdog = unsafe { bindings::rust_helper_clocksource_watchdog_current() };
        // SAFETY: The clocksource is live.
        let rating = unsafe { (*cs).rating };
        if cs_flags & CLOCK_SOURCE_MUST_VERIFY == 0
            && cs_flags & CLOCK_SOURCE_IS_CONTINUOUS != 0
            && (!fallback || cs != old_watchdog)
            // SAFETY: A non-null watchdog selected from the live list is valid.
            && (watchdog.is_null() || rating > unsafe { (*watchdog).rating })
        {
            // SAFETY: The caller holds the watchdog lock.
            unsafe { bindings::rust_helper_clocksource_watchdog_set_current(cs) };
        }
        cs = next;
    }

    // SAFETY: The helper returns the current watchdog.
    if unsafe { bindings::rust_helper_clocksource_watchdog_current() }.is_null() {
        // SAFETY: The caller holds the watchdog lock.
        unsafe { bindings::rust_helper_clocksource_watchdog_set_current(old_watchdog) };
    }

    // SAFETY: The helper returns the current watchdog.
    if unsafe { bindings::rust_helper_clocksource_watchdog_current() } != old_watchdog {
        // SAFETY: The caller holds the watchdog lock.
        unsafe { clocksource_reset_watchdog() };
    }
    // SAFETY: The caller holds the watchdog lock.
    unsafe { start_watchdog() };
    // SAFETY: This restores the interrupt state saved above.
    unsafe { bindings::rust_helper_clocksource_wd_unlock_irqrestore(irq_flags) };
}

/// Removes one clocksource from the watchdog lifecycle.
///
/// # Safety
///
/// `cs` must be live and the watchdog lock must be held.
#[no_mangle]
unsafe extern "C" fn clocksource_dequeue_watchdog(cs: *mut ClockSource) {
    // SAFETY: The helper returns the current watchdog.
    if unsafe { bindings::rust_helper_clocksource_watchdog_current() } == cs {
        return;
    }
    // SAFETY: The clocksource is live.
    if unsafe { (*cs).flags & CLOCK_SOURCE_MUST_VERIFY != 0 } {
        // SAFETY: The caller holds the watchdog lock.
        unsafe {
            bindings::rust_helper_clocksource_wd_list_del_init(cs);
            stop_watchdog();
        }
    }
}

/// Clears reference timestamps after a watchdog replacement.
///
/// # Safety
///
/// The watchdog lock must be held and all watched clocksources must be live.
#[no_mangle]
unsafe extern "C" fn clocksource_reset_watchdog() {
    // SAFETY: The helper returns the first watched clocksource.
    let mut cs = unsafe { bindings::rust_helper_clocksource_wd_list_first() };
    while !cs.is_null() {
        // SAFETY: The next entry remains live under the watchdog lock.
        let next = unsafe { bindings::rust_helper_clocksource_wd_list_next(cs) };
        // SAFETY: The clocksource is live.
        unsafe { (*cs).flags &= !CLOCK_SOURCE_WATCHDOG };
        cs = next;
    }
}

/// Scans watched clocksources for demotion and reselection requests.
///
/// # Safety
///
/// The clocksource mutex must not be held and all watchdog state must be live.
#[no_mangle]
unsafe extern "C" fn __clocksource_watchdog_kthread() -> c_int {
    record(Stage::Kthread);
    if fail_requested(Stage::Kthread) {
        failure();
        return 0;
    }

    // SAFETY: The helper acquires the watchdog spinlock with IRQs disabled.
    let irq_flags = unsafe { bindings::rust_helper_clocksource_wd_lock_irqsave() };
    let mut select = 0;
    // SAFETY: The helper returns the first watched clocksource.
    let mut cs = unsafe { bindings::rust_helper_clocksource_wd_list_first() };
    while !cs.is_null() {
        // SAFETY: The next entry remains live after the current entry is removed.
        let next = unsafe { bindings::rust_helper_clocksource_wd_list_next(cs) };
        // SAFETY: The clocksource is live under the watchdog lock.
        if unsafe { (*cs).flags & CLOCK_SOURCE_UNSTABLE != 0 } {
            // SAFETY: The caller holds the watchdog lock.
            unsafe {
                bindings::rust_helper_clocksource_wd_list_del_init(cs);
                bindings::rust_helper_clocksource_change_rating(cs, 0);
            }
            select = 1;
        }
        // SAFETY: The clocksource is live under the watchdog lock.
        if unsafe { (*cs).flags & CLOCK_SOURCE_RESELECT != 0 } {
            // SAFETY: The clocksource is live under the watchdog lock.
            unsafe { (*cs).flags &= !CLOCK_SOURCE_RESELECT };
            select = 1;
        }
        cs = next;
    }
    // SAFETY: The caller holds the watchdog lock.
    unsafe { stop_watchdog() };
    // SAFETY: This restores the interrupt state saved above.
    unsafe { bindings::rust_helper_clocksource_wd_unlock_irqrestore(irq_flags) };
    select
}

/// Runs the asynchronous watchdog demotion and reselection pass.
///
/// # Safety
///
/// This kthread callback runs with a null private argument.
#[no_mangle]
unsafe extern "C" fn clocksource_watchdog_kthread(_data: *mut core::ffi::c_void) -> c_int {
    // SAFETY: The helper acquires the global clocksource mutex.
    unsafe { bindings::rust_helper_clocksource_lock() };
    // SAFETY: The helper runs the scan under the mutex.
    let select = unsafe { __clocksource_watchdog_kthread() };
    if select != 0 {
        // SAFETY: The helper selects a clocksource under the mutex.
        unsafe { bindings::rust_helper_clocksource_select() };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_clocksource_unlock() };
    0
}

/// Schedules the watchdog kthread.
///
/// # Safety
///
/// This work callback runs in process context with a live work item.
#[no_mangle]
unsafe extern "C" fn clocksource_watchdog_work(_work: *mut bindings::work_struct) {
    // SAFETY: The helper starts the fixed watchdog kthread.
    unsafe { bindings::rust_helper_clocksource_start_kthread() };
}

/// Returns whether one clocksource is the selected watchdog.
///
/// # Safety
///
/// `cs` must be a live clocksource.
#[no_mangle]
unsafe extern "C" fn clocksource_is_watchdog(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper returns the selected live watchdog.
    unsafe { bindings::rust_helper_clocksource_watchdog_current() == cs }
}

/// Marks one clocksource unstable and requests demotion.
///
/// # Safety
///
/// `cs` must remain live during the call.
#[no_mangle]
unsafe extern "C" fn clocksource_mark_unstable(cs: *mut ClockSource) {
    record(Stage::Unstable);
    if fail_requested(Stage::Unstable) {
        failure();
        return;
    }

    // SAFETY: The helper acquires the watchdog spinlock with IRQs disabled.
    let irq_flags = unsafe { bindings::rust_helper_clocksource_wd_lock_irqsave() };
    // SAFETY: The clocksource is live under the watchdog lock.
    let cs_flags = unsafe { (*cs).flags };
    if cs_flags & CLOCK_SOURCE_UNSTABLE == 0 {
        // SAFETY: The helper checks the watched list.
        if unsafe { bindings::rust_helper_clocksource_registered(cs) }
            // SAFETY: The helper checks the watchdog node.
            && unsafe { bindings::rust_helper_clocksource_wd_node_empty(cs) }
        {
            // SAFETY: The caller holds the watchdog lock.
            unsafe { bindings::rust_helper_clocksource_wd_list_add(cs) };
        }
        // SAFETY: The clocksource is live under the watchdog lock.
        unsafe { mark_unstable_locked(cs) };
    }
    // SAFETY: This restores the interrupt state saved above.
    unsafe { bindings::rust_helper_clocksource_wd_unlock_irqrestore(irq_flags) };
}

/// Requests a watchdog reference reset after an exception context.
///
/// # Safety
///
/// This public entry has no pointer arguments.
#[no_mangle]
unsafe extern "C" fn clocksource_touch_watchdog() {
    // SAFETY: The Rust entry owns reset request publication.
    unsafe { clocksource_resume_watchdog() };
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_take_failure(stage: u32) -> bool {
    let requested = NEXT_FAILURE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok();
    if requested {
        failure();
    }
    requested
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_clocksource_wd_test_observe_all() {
    for stage in [
        Stage::Enqueue,
        Stage::Start,
        Stage::Stop,
        Stage::Select,
        Stage::Frequency,
        Stage::CpuSkew,
        Stage::Result,
        Stage::Unstable,
        Stage::Kthread,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn clocksource_watchdog_test_frequency(
    readout: u64,
    watchdog_delta: u64,
    source_delta: u64,
    source_max_idle: u64,
    watchdog_max_idle: u64,
    shift: u32,
) -> bool {
    frequency_matches(
        readout,
        watchdog_delta,
        source_delta,
        source_max_idle,
        watchdog_max_idle,
        shift,
    )
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
/// Checks whether a test clocksource is absent from the watchdog list.
///
/// # Safety
///
/// `cs` must point to a live clocksource with an initialized watchdog node.
unsafe extern "C" fn clocksource_watchdog_test_node_empty(cs: *mut ClockSource) -> bool {
    // SAFETY: The test supplies a live clocksource node.
    unsafe { bindings::rust_helper_clocksource_wd_node_empty(cs) }
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
/// Replaces a stale result and validates one test clocksource.
///
/// # Safety
///
/// `cs` must point to a live clocksource that does not require a raw read.
unsafe extern "C" fn clocksource_watchdog_test_frequency_result(cs: *mut ClockSource) -> c_uint {
    // SAFETY: The test receives the watchdog lock with IRQs disabled.
    let irq_flags = unsafe { bindings::rust_helper_clocksource_wd_lock_irqsave() };
    // SAFETY: The caller holds the watchdog lock.
    unsafe { (*bindings::rust_helper_clocksource_wd_data()).result = WD_FREQ_SKEWED };
    // SAFETY: The caller holds the watchdog lock and supplies a live clocksource.
    unsafe { check_frequency(cs, false) };
    // SAFETY: The caller still holds the watchdog lock.
    let result = unsafe { (*bindings::rust_helper_clocksource_wd_data()).result };
    // SAFETY: This restores the interrupt state saved above.
    unsafe { bindings::rust_helper_clocksource_wd_unlock_irqrestore(irq_flags) };
    result
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn clocksource_watchdog_test_result(result: c_uint) -> c_uint {
    result_action(result) as c_uint
}

#[cfg(CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn clocksource_watchdog_test_remote_timeout(nr_nodes: c_uint, distance: c_uint) -> u64 {
    remote_timeout(nr_nodes, distance)
}
