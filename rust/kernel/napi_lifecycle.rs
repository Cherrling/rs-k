// SPDX-License-Identifier: GPL-2.0-only

//! Native NAPI registration, scheduling, polling, completion, and teardown.
//!
//! Rust owns NAPI state transitions, miss and deferred-interrupt handling,
//! busy-poll selection, budget decisions, rescheduling, configuration restore,
//! and teardown order. C retains the NAPI, softnet, timer, GRO, interrupt, and
//! kthread primitives used by these decisions.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

type Napi = bindings::napi_struct;
type NetDevice = bindings::net_device;
type PollFn = Option<unsafe extern "C" fn(*mut Napi, c_int) -> c_int>;
type State = usize;

const STATE_SCHED: c_uint = bindings::NAPI_STATE_SCHED as c_uint;
const STATE_DISABLE: c_uint = bindings::NAPI_STATE_DISABLE as c_uint;
const STATE_NPSVC: c_uint = bindings::NAPI_STATE_NPSVC as c_uint;
const STATE_LISTED: c_uint = bindings::NAPI_STATE_LISTED as c_uint;
const STATE_PREFER_BUSY_POLL: c_uint = bindings::NAPI_STATE_PREFER_BUSY_POLL as c_uint;

const MASK_SCHED: State = bindings::NAPIF_STATE_SCHED as State;
const MASK_MISSED: State = bindings::NAPIF_STATE_MISSED as State;
const MASK_NPSVC: State = bindings::NAPIF_STATE_NPSVC as State;
const MASK_IN_BUSY_POLL: State = bindings::NAPIF_STATE_IN_BUSY_POLL as State;
const MASK_PREFER_BUSY_POLL: State = bindings::NAPIF_STATE_PREFER_BUSY_POLL as State;
const MASK_THREADED: State = bindings::NAPIF_STATE_THREADED as State;
const MASK_SCHED_THREADED: State = bindings::NAPIF_STATE_SCHED_THREADED as State;
const MASK_THREADED_BUSY_POLL: State = bindings::NAPIF_STATE_THREADED_BUSY_POLL as State;
const MASK_DISABLE: State = bindings::NAPIF_STATE_DISABLE as State;

const POLL_WEIGHT: c_int = bindings::NAPI_POLL_WEIGHT as c_int;

#[cfg(CONFIG_NAPI_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_napi_test_failure(stage) }
}

#[cfg(not(CONFIG_NAPI_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn state_read(napi: *const Napi) -> State {
    // SAFETY: The caller supplies a live NAPI object.
    unsafe { bindings::rust_helper_napi_state_read(napi) }
}

#[inline]
fn try_state_cmpxchg(napi: *mut Napi, old: &mut State, new: State) -> bool {
    // SAFETY: The caller supplies a live NAPI object and a writable old value.
    unsafe { bindings::rust_helper_napi_state_try_cmpxchg(napi, old, new) }
}

/// Schedules one NAPI instance on the current CPU after masking hard IRQs.
///
/// # Safety
///
/// `napi` must be live, and the caller must own the scheduling transition.
#[export]
unsafe extern "C" fn __napi_schedule(napi: *mut Napi) {
    // SAFETY: The helper retains the IRQ masking and per-CPU queue contract.
    unsafe { bindings::rust_helper_napi_schedule_irq_save(napi) };
}

/// Reserves the exclusive scheduled state for one NAPI instance.
///
/// # Safety
///
/// `napi` must remain live for the duration of this call.
#[export]
unsafe extern "C" fn napi_schedule_prep(napi: *mut Napi) -> bool {
    let mut state = state_read(napi);

    loop {
        if state & MASK_DISABLE != 0 {
            return false;
        }

        let mut new = state | MASK_SCHED;
        if state & MASK_SCHED != 0 {
            new |= MASK_MISSED;
        }

        if try_state_cmpxchg(napi, &mut state, new) {
            return state & MASK_SCHED == 0;
        }
    }
}

/// Schedules one NAPI instance while hard IRQs are already masked.
///
/// # Safety
///
/// `napi` must be live, and the caller must own the scheduling transition.
#[export]
unsafe extern "C" fn __napi_schedule_irqoff(napi: *mut Napi) {
    if cfg!(CONFIG_PREEMPT_RT) {
        // SAFETY: The RT fallback masks hard IRQs around the queue operation.
        unsafe { __napi_schedule(napi) };
    } else {
        // SAFETY: The caller guarantees that hard IRQs are masked.
        unsafe { bindings::rust_helper_napi_schedule_irqoff(napi) };
    }
}

/// Schedules one NAPI instance after reserving its scheduled state.
///
/// # Safety
///
/// `napi` must remain live, and the caller must own the scheduling attempt.
#[inline]
unsafe fn napi_schedule(napi: *mut Napi) -> bool {
    // SAFETY: The caller owns a live NAPI instance.
    if unsafe { napi_schedule_prep(napi) } {
        // SAFETY: This call owns the newly reserved scheduling transition.
        unsafe { __napi_schedule(napi) };
        true
    } else {
        false
    }
}

/// Completes one NAPI polling round and selects interrupt rearming.
///
/// # Safety
///
/// `napi` must be live and scheduled by `napi_schedule_prep()`.
#[export]
unsafe extern "C" fn napi_complete_done(napi: *mut Napi, work_done: c_int) -> bool {
    let state = state_read(napi);
    if state & (MASK_NPSVC | MASK_IN_BUSY_POLL) != 0 {
        return false;
    }

    let mut timeout = 0;
    let mut ret = true;
    if work_done != 0 {
        // SAFETY: The live NAPI owns its GRO state and deferred-IRQ counter.
        unsafe {
            if bindings::rust_helper_napi_gro_pending(napi) {
                timeout = bindings::rust_helper_napi_gro_flush_timeout(napi);
            }
            (*napi).defer_hard_irqs_count = bindings::rust_helper_napi_defer_hard_irqs(napi);
        }
    }

    // SAFETY: The live NAPI owns its deferred-IRQ counter and timer policy.
    unsafe {
        if (*napi).defer_hard_irqs_count > 0 {
            (*napi).defer_hard_irqs_count -= 1;
            timeout = bindings::rust_helper_napi_gro_flush_timeout(napi);
            if timeout != 0 {
                ret = false;
            }
        }

        bindings::rust_helper_napi_gro_flush(napi, timeout != 0);
        if !bindings::rust_helper_napi_poll_list_empty(napi) {
            bindings::rust_helper_napi_poll_list_del(napi);
        }
        bindings::rust_helper_napi_set_list_owner(napi, -1);
    }

    let mut state = state_read(napi);
    loop {
        // SAFETY: The helper retains the original once-only diagnostic.
        unsafe { bindings::rust_helper_napi_warn_unscheduled(state) };

        let mut new =
            state & !(MASK_MISSED | MASK_SCHED | MASK_SCHED_THREADED | MASK_PREFER_BUSY_POLL);
        if state & MASK_MISSED != 0 {
            new |= MASK_SCHED;
        }

        if try_state_cmpxchg(napi, &mut state, new) {
            break;
        }
    }

    if state & MASK_MISSED != 0 {
        // SAFETY: The completion transition retained the scheduled state.
        unsafe { __napi_schedule(napi) };
        return false;
    }

    if timeout != 0 {
        // SAFETY: The live NAPI owns its initialized timer.
        unsafe { bindings::rust_helper_napi_timer_start(napi, timeout) };
    }
    ret
}

/// Initializes one NAPI instance and adds it to a network device.
///
/// # Safety
///
/// `dev` and `napi` must remain live. The caller must hold the device lock.
#[export]
unsafe extern "C" fn netif_napi_add_weight_locked(
    dev: *mut NetDevice,
    napi: *mut Napi,
    poll: PollFn,
    weight: c_int,
) {
    // SAFETY: The caller holds the device lock and supplies live objects.
    unsafe { bindings::rust_helper_napi_assert_locked(dev) };
    // SAFETY: The live NAPI owns listing and initialization state.
    if unsafe { bindings::rust_helper_napi_warn_listed(napi) } {
        return;
    }

    // SAFETY: Listing succeeded and the NAPI is exclusively owned here.
    unsafe {
        bindings::rust_helper_napi_init(napi, dev, poll, weight);
        if weight > POLL_WEIGHT {
            bindings::rust_helper_napi_warn_weight(dev, weight);
        }
        bindings::rust_helper_napi_set_bit(napi, STATE_SCHED);
        bindings::rust_helper_napi_set_bit(napi, STATE_NPSVC);
        bindings::rust_helper_napi_dev_list_add(dev, napi);
        bindings::rust_helper_napi_set_defaults(napi);
        bindings::rust_helper_napi_get_frags_check(napi);
    }

    // SAFETY: The device and NAPI remain live under the device lock.
    if unsafe { bindings::rust_helper_napi_get_threaded_config(dev, napi) } {
        let failed = injected_failure(bindings::RUST_NAPI_TEST_FAIL_THREAD as c_uint)
            // SAFETY: The listed NAPI owns its optional kthread state.
            || unsafe { bindings::rust_helper_napi_kthread_create(napi) } != 0;
        if failed {
            // SAFETY: The thread policy belongs to this listed NAPI.
            unsafe { bindings::rust_helper_napi_disable_threaded(dev) };
        }
    }

    // SAFETY: The listed NAPI owns its interrupt association state.
    unsafe { bindings::rust_helper_napi_set_irq(napi, -1) };
}

/// Disables one locked NAPI instance and saves its persistent state.
///
/// # Safety
///
/// `napi` must be live, and the caller must hold its device lock.
#[export]
unsafe extern "C" fn napi_disable_locked(napi: *mut Napi) {
    // SAFETY: The caller holds the device lock and process context.
    unsafe { bindings::rust_helper_napi_disable_context(napi) };
    // SAFETY: The caller owns the disable transition.
    unsafe { bindings::rust_helper_napi_set_bit(napi, STATE_DISABLE) };

    let mut state = state_read(napi);
    loop {
        while state & (MASK_SCHED | MASK_NPSVC) != 0 {
            // SAFETY: The device lock is held while polling waits for completion.
            unsafe { bindings::rust_helper_napi_sleep_disable_wait() };
            state = state_read(napi);
        }

        let new = (state | MASK_SCHED | MASK_NPSVC)
            & !(MASK_THREADED | MASK_THREADED_BUSY_POLL | MASK_PREFER_BUSY_POLL);
        if try_state_cmpxchg(napi, &mut state, new) {
            break;
        }
    }

    // SAFETY: The live NAPI owns its timer, hash entry, and saved configuration.
    unsafe {
        bindings::rust_helper_napi_cancel_timer(napi);
        if bindings::rust_helper_napi_has_config(napi) {
            bindings::rust_helper_napi_save_config(napi);
        } else {
            bindings::rust_helper_napi_hash_del(napi);
        }
        bindings::rust_helper_napi_clear_bit(napi, STATE_DISABLE);
    }
}

/// Disables one NAPI instance under its device lock.
///
/// # Safety
///
/// `napi` and its network device must remain live.
#[export]
unsafe extern "C" fn napi_disable(napi: *mut Napi) {
    // SAFETY: The live NAPI supplies its associated device.
    let dev = unsafe { (*napi).dev };
    // SAFETY: The device remains live with the NAPI.
    unsafe { bindings::rust_helper_napi_dev_lock(dev) };
    // SAFETY: The device lock is held for the disable transition.
    unsafe { napi_disable_locked(napi) };
    // SAFETY: This releases the lock acquired immediately above.
    unsafe { bindings::rust_helper_napi_dev_unlock(dev) };
}

/// Enables one locked NAPI instance and restores its persistent state.
///
/// # Safety
///
/// `napi` must be live, and the caller must hold its device lock.
#[export]
unsafe extern "C" fn napi_enable_locked(napi: *mut Napi) {
    // SAFETY: The live NAPI owns its configuration and hash state.
    unsafe {
        if bindings::rust_helper_napi_has_config(napi) {
            bindings::rust_helper_napi_restore_config(napi);
        } else {
            bindings::rust_helper_napi_hash_add(napi);
        }
    }

    let mut state = state_read(napi);
    loop {
        // SAFETY: The helper retains the original fatal state check.
        unsafe { bindings::rust_helper_napi_assert_scheduled(state) };
        let mut new = state & !(MASK_SCHED | MASK_NPSVC);
        // SAFETY: The live NAPI and device supply stable thread policy.
        if unsafe { bindings::rust_helper_napi_dev_threaded_with_thread(napi) } {
            new |= MASK_THREADED;
        }

        if try_state_cmpxchg(napi, &mut state, new) {
            break;
        }
    }
}

/// Enables one NAPI instance under its device lock.
///
/// # Safety
///
/// `napi` and its network device must remain live.
#[export]
unsafe extern "C" fn napi_enable(napi: *mut Napi) {
    // SAFETY: The live NAPI supplies its associated device.
    let dev = unsafe { (*napi).dev };
    // SAFETY: The device remains live with the NAPI.
    unsafe { bindings::rust_helper_napi_dev_lock(dev) };
    // SAFETY: The device lock is held for the enable transition.
    unsafe { napi_enable_locked(napi) };
    // SAFETY: This releases the lock acquired immediately above.
    unsafe { bindings::rust_helper_napi_dev_unlock(dev) };
}

/// Removes one locked NAPI instance from its device and hash state.
///
/// # Safety
///
/// `napi` must be live, disabled, and protected by its device lock.
#[export]
unsafe extern "C" fn __netif_napi_del_locked(napi: *mut Napi) {
    // SAFETY: The caller holds the device lock.
    unsafe { bindings::rust_helper_napi_assert_locked((*napi).dev) };
    // SAFETY: The caller owns the listed transition.
    if !unsafe { bindings::rust_helper_napi_test_and_clear_bit(napi, STATE_LISTED) } {
        return;
    }

    // SAFETY: The listed NAPI owns all of the resources released below.
    unsafe {
        bindings::rust_helper_napi_warn_missing_scheduled(napi);
        bindings::rust_helper_napi_clear_notifier(napi);
        if bindings::rust_helper_napi_has_config(napi) {
            bindings::rust_helper_napi_clear_config(napi);
        }
        bindings::rust_helper_napi_del_dev_list(napi);
        bindings::rust_helper_napi_free_frags(napi);
        bindings::rust_helper_napi_gro_cleanup(napi);
        bindings::rust_helper_napi_stop_thread(napi);
    }
}

/// Runs one NAPI poll and decides whether the poll must run again.
///
/// # Safety
///
/// `napi` must be scheduled and `repoll` must be valid writable storage.
#[export]
unsafe extern "C" fn __napi_poll(napi: *mut Napi, repoll: *mut bool) -> c_int {
    // SAFETY: The live NAPI supplies its budget and poll callback.
    let weight = unsafe { bindings::rust_helper_napi_weight(napi) };
    let mut work = 0;

    // SAFETY: The scheduled state protects the driver callback.
    if unsafe { bindings::rust_helper_napi_scheduled(napi) } {
        // SAFETY: The scheduled NAPI owns its driver callback invocation.
        work = unsafe { bindings::rust_helper_napi_call_poll(napi) };
    }

    if work > weight {
        // SAFETY: The live NAPI and device supply diagnostic state.
        unsafe { bindings::rust_helper_napi_warn_budget(napi, work, weight) };
    }

    if work < weight {
        return work;
    }

    // SAFETY: The live NAPI owns its disable state.
    if unsafe { bindings::rust_helper_napi_test_bit(napi, STATE_DISABLE) } {
        // SAFETY: A pending disable owns completion of the current poll.
        unsafe { napi_complete_done(napi, 0) };
        return work;
    }

    // SAFETY: The live NAPI owns its busy-poll preference state.
    if unsafe { bindings::rust_helper_napi_test_bit(napi, STATE_PREFER_BUSY_POLL) } {
        // SAFETY: The poll owns the completion and reschedule transition.
        if unsafe { napi_complete_done(napi, work) } {
            // SAFETY: The live NAPI can receive one more poll.
            unsafe { napi_schedule(napi) };
        }
        return work;
    }

    // SAFETY: The live NAPI owns its GRO state.
    unsafe {
        bindings::rust_helper_napi_gro_flush(napi, bindings::HZ >= 1000);
    }
    // SAFETY: The live NAPI owns its poll-list membership.
    if unsafe { bindings::rust_helper_napi_poll_list_empty(napi) } {
        // SAFETY: The caller supplied writable repoll storage.
        unsafe { *repoll = true };
    } else {
        // SAFETY: The live NAPI and device supply diagnostic state.
        unsafe { bindings::rust_helper_napi_warn_rescheduled(napi) };
    }
    work
}
