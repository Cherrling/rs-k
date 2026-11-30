// SPDX-License-Identifier: GPL-2.0-only

//! Native periodic and new-idle scheduler balancing control.
//!
//! Rust directly defines `sched_balance_domains()` and
//! `sched_balance_newidle()`. It owns domain traversal, balance deadlines,
//! new-idle cost decay, idle-entry admission, randomized domain admission,
//! retained runqueue lock ordering, and final pull-result interpretation. C
//! retains scheduling-domain and runqueue layouts, task migration, topology
//! and time primitives, locks, RCU, clocks, statistics, and complete
//! fallbacks.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use macros::export;

type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type SchedDomain = bindings::sched_domain;
type RqState = bindings::rust_balance_state;

const DOMAIN_STOP: u32 = bindings::RUST_SCHED_BALANCE_DOMAIN_STOP;
const DOMAIN_DECAY: u32 = bindings::RUST_SCHED_BALANCE_DOMAIN_DECAY;
const DOMAIN_ADVANCE: u32 = bindings::RUST_SCHED_BALANCE_DOMAIN_ADVANCE;
const DOMAIN_RUN: u32 = bindings::RUST_SCHED_BALANCE_DOMAIN_RUN;

const NEWIDLE_RETURN: u32 = bindings::RUST_SCHED_BALANCE_NEWIDLE_RETURN;
const NEWIDLE_CHECK_DOMAIN: u32 = bindings::RUST_SCHED_BALANCE_NEWIDLE_CHECK_DOMAIN;

/// Selects the next action for one scheduling domain.
fn domain_plan(continuing: bool, need_decay: bool, due: bool) -> u32 {
    if !continuing {
        if need_decay {
            DOMAIN_DECAY
        } else {
            DOMAIN_STOP
        }
    } else if due {
        DOMAIN_RUN | DOMAIN_ADVANCE
    } else {
        DOMAIN_ADVANCE
    }
}

/// Selects the early new-idle entry action.
fn newidle_entry_plan(ttwu_pending: bool, cpu_active: bool) -> u32 {
    if ttwu_pending || !cpu_active {
        NEWIDLE_RETURN
    } else {
        NEWIDLE_CHECK_DOMAIN
    }
}

/// Selects whether new-idle balancing may inspect scheduling domains.
fn newidle_throttle_plan(root_overloaded: bool, avg_idle_low: bool) -> u32 {
    if root_overloaded && !avg_idle_low {
        NEWIDLE_CHECK_DOMAIN
    } else {
        NEWIDLE_RETURN
    }
}

/// Computes the randomized admission weight for a new-idle domain.
fn newidle_random_weight(enabled: bool, ratio: u32, roll: u32) -> Option<u32> {
    if !enabled || ratio >= 1024 {
        return Some(1);
    }

    let weight = 1 + ratio;
    if roll % 1024 > weight {
        return None;
    }

    Some((1024 + weight / 2) / weight)
}

/// Selects the final new-idle result after retained balancing completes.
fn newidle_result_plan(cfs_queued: bool, modified_above: bool, pulled_task: c_int) -> c_int {
    if modified_above {
        -1
    } else if cfs_queued {
        1
    } else {
        pulled_task
    }
}

/// Reads the runqueue fields used by the balancing control state machines.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
unsafe fn read_rq_state(rq: *mut Rq) -> RqState {
    let mut state = core::mem::MaybeUninit::<RqState>::uninit();

    // SAFETY: The helper initializes every field and the lock contract keeps
    // the runqueue live.
    unsafe { bindings::rust_helper_balance_state(rq, state.as_mut_ptr()) };

    // SAFETY: The helper initialized the complete structure.
    unsafe { state.assume_init() }
}

/// Moves an earliest-deadline candidate backward when it is earlier.
///
/// # Safety
///
/// The scheduling-domain pointer must remain valid under RCU.
unsafe fn update_next_balance(sd: *mut SchedDomain, next_balance: &mut c_ulong) {
    // SAFETY: The caller holds RCU and supplied a live scheduling domain.
    let interval = unsafe { bindings::rust_helper_sched_balance_interval(sd, false) };
    // SAFETY: The caller holds RCU and supplied a live scheduling domain.
    let last_balance = unsafe { bindings::rust_helper_sched_balance_domain_last_balance(sd) };
    let next = last_balance.wrapping_add(interval);

    // SAFETY: The time comparison helper has no pointer arguments.
    if unsafe { bindings::rust_helper_sched_balance_time_after(*next_balance, next) } {
        *next_balance = next;
    }
}

/// Implements the periodic scheduling-domain traversal.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
unsafe fn balance_domains_locked(rq: *mut Rq, mut idle: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    let state = unsafe { read_rq_state(rq) };
    let cpu = state.cpu;
    // SAFETY: The idle classification helper has no pointer arguments.
    let mut busy = !unsafe { bindings::rust_helper_sched_balance_is_idle(idle) }
        // SAFETY: The caller holds the runqueue lock.
        && !unsafe { bindings::rust_helper_sched_balance_sched_idle_rq(rq) };
    let mut continue_balancing = 1;
    // SAFETY: The time helper has no pointer arguments.
    let mut next_balance = unsafe { bindings::rust_helper_sched_balance_jiffies_after(60) };
    let mut update_next_balance = false;
    let mut need_decay = false;
    let mut max_cost = 0_u64;

    // SAFETY: The scheduler domain tree uses RCU protection.
    unsafe { bindings::rust_helper_sched_balance_rcu_read_lock() };
    // SAFETY: The caller holds the runqueue lock and RCU is active.
    let mut sd = unsafe { bindings::rust_helper_sched_balance_first_domain(rq) };

    while !sd.is_null() {
        // SAFETY: The scheduling domain is live under RCU.
        need_decay = unsafe { bindings::rust_helper_sched_balance_update_newidle_cost_zero(sd) };
        // SAFETY: The scheduling domain is live under RCU.
        max_cost = max_cost
            .wrapping_add(unsafe { bindings::rust_helper_sched_balance_max_newidle_cost(sd) });

        let interval = if continue_balancing != 0 {
            // SAFETY: The scheduling domain is live under RCU.
            unsafe { bindings::rust_helper_sched_balance_interval(sd, busy) }
        } else {
            0
        };
        // SAFETY: The time helper has no pointer arguments.
        let now = unsafe { bindings::rust_helper_sched_balance_jiffies() };
        // SAFETY: The scheduling domain is live under RCU.
        let last_balance = unsafe { bindings::rust_helper_sched_balance_domain_last_balance(sd) };
        // SAFETY: The time comparison helper has no pointer arguments.
        let due = continue_balancing != 0
            && unsafe {
                bindings::rust_helper_sched_balance_time_after_eq(
                    now,
                    last_balance.wrapping_add(interval),
                )
            };
        let plan = domain_plan(continue_balancing != 0, need_decay, due);

        if plan & DOMAIN_DECAY != 0 {
            // SAFETY: The next domain is live under RCU.
            sd = unsafe { bindings::rust_helper_sched_balance_next_domain(sd) };
            continue;
        }
        if plan & DOMAIN_STOP != 0 {
            break;
        }
        debug_assert_ne!(plan & DOMAIN_ADVANCE, 0);

        if plan & DOMAIN_RUN != 0 {
            // SAFETY: The caller holds the runqueue lock across this retained
            // balancing pass.
            if unsafe {
                bindings::rust_helper_sched_balance_rq(cpu, rq, sd, idle, &mut continue_balancing)
            } != 0
            {
                // SAFETY: The CPU identifier came from the live runqueue.
                idle = c_int::from(unsafe { bindings::rust_helper_sched_balance_idle_cpu(cpu) });
                // SAFETY: The caller holds the runqueue lock.
                busy =
                    idle == 0 && !unsafe { bindings::rust_helper_sched_balance_sched_idle_rq(rq) };
            }
            // SAFETY: The scheduling domain is live under RCU.
            unsafe { bindings::rust_helper_sched_balance_record_domain_balance(sd) };
            // SAFETY: The scheduling domain is live under RCU.
            let updated_interval =
                unsafe { bindings::rust_helper_sched_balance_interval(sd, busy) };
            // SAFETY: The scheduling domain is live under RCU.
            let updated_last =
                unsafe { bindings::rust_helper_sched_balance_domain_last_balance(sd) };
            let next = updated_last.wrapping_add(updated_interval);
            // SAFETY: The time comparison helper has no pointer arguments.
            if unsafe { bindings::rust_helper_sched_balance_time_after(next_balance, next) } {
                next_balance = next;
                update_next_balance = true;
            }
        } else {
            // SAFETY: The scheduling domain is live under RCU.
            let current_interval =
                unsafe { bindings::rust_helper_sched_balance_interval(sd, busy) };
            // SAFETY: The scheduling domain is live under RCU.
            let current_last =
                unsafe { bindings::rust_helper_sched_balance_domain_last_balance(sd) };
            let next = current_last.wrapping_add(current_interval);
            // SAFETY: The time comparison helper has no pointer arguments.
            if unsafe { bindings::rust_helper_sched_balance_time_after(next_balance, next) } {
                next_balance = next;
                update_next_balance = true;
            }
        }

        // SAFETY: The next domain is live under RCU.
        sd = unsafe { bindings::rust_helper_sched_balance_next_domain(sd) };
    }

    if need_decay {
        // SAFETY: The helper reads an integer scheduler tunable.
        let migration_cost = unsafe { bindings::rust_helper_sched_balance_migration_cost() };
        // SAFETY: The caller holds the runqueue lock.
        unsafe {
            bindings::rust_helper_sched_balance_set_max_idle_cost(
                rq,
                core::cmp::max(migration_cost, max_cost),
            )
        };
    }
    // SAFETY: This releases the lock acquired by this function.
    unsafe { bindings::rust_helper_sched_balance_rcu_read_unlock() };

    if update_next_balance {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_balance_advance_next_balance(rq, next_balance) };
    }
}

/// Implements the retained-lock new-idle balancing state machine.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
unsafe fn balance_newidle_locked(rq: *mut Rq, rf: *mut RqFlags) -> c_int {
    // SAFETY: The time helper has no pointer arguments.
    let mut next_balance = unsafe { bindings::rust_helper_sched_balance_jiffies_after(1) };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_balance_update_misfit(rq) };
    // SAFETY: The caller holds the runqueue lock.
    let initial = unsafe { read_rq_state(rq) };

    if newidle_entry_plan(initial.ttwu_pending, true) & NEWIDLE_RETURN != 0 {
        return 0;
    }

    // SAFETY: The caller holds the runqueue lock and this is measured before
    // the retained balancing work can run.
    unsafe { bindings::rust_helper_sched_balance_set_idle_stamp(rq) };

    // SAFETY: The CPU identifier came from the live runqueue.
    if newidle_entry_plan(false, unsafe {
        bindings::rust_helper_sched_balance_cpu_active(initial.cpu)
    }) & NEWIDLE_RETURN
        != 0
    {
        return 0;
    }

    // SAFETY: The caller holds the runqueue lock and will repin at exit.
    unsafe { bindings::rust_helper_sched_balance_unpin(rq, rf) };

    // SAFETY: The scheduler domain tree is protected by RCU here.
    let first_sd = unsafe { bindings::rust_helper_sched_balance_first_domain(rq) };

    if first_sd.is_null() {
        // SAFETY: The caller holds the runqueue lock and unpinned it above.
        return unsafe { finish_newidle(rq, rf, next_balance, 0) };
    }

    // SAFETY: The caller holds the runqueue lock.
    let avg_idle = unsafe { bindings::rust_helper_sched_balance_avg_idle(rq) };
    // SAFETY: The scheduling domain is live under RCU.
    let max_cost = unsafe { bindings::rust_helper_sched_balance_max_newidle_cost(first_sd) };
    // SAFETY: The caller holds the runqueue lock.
    let root_overloaded = unsafe { bindings::rust_helper_sched_balance_rd_overloaded(rq) };
    if newidle_throttle_plan(root_overloaded, avg_idle < max_cost) & NEWIDLE_RETURN != 0 {
        // SAFETY: The scheduling domain is live under RCU.
        unsafe { update_next_balance(first_sd, &mut next_balance) };
        // SAFETY: The caller holds the runqueue lock and unpinned it above.
        return unsafe { finish_newidle(rq, rf, next_balance, 0) };
    }

    // SAFETY: The CPU identifier came from the live runqueue.
    let mut t0 = unsafe { bindings::rust_helper_sched_balance_clock_cpu(initial.cpu) };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_balance_update_blocked_averages(rq) };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_balance_modified_begin(rq) };
    // SAFETY: This releases the raw runqueue lock that is reacquired below.
    unsafe { bindings::rust_helper_sched_balance_raw_unlock(rq) };

    let mut pulled_task = 0;
    let mut continue_balancing = 1;
    let mut curr_cost = 0_u64;
    // SAFETY: The scheduler domain tree is protected by RCU here.
    let mut sd = unsafe { bindings::rust_helper_sched_balance_first_domain(rq) };

    while !sd.is_null() {
        // SAFETY: The scheduling domain is live under RCU.
        unsafe { update_next_balance(sd, &mut next_balance) };

        // SAFETY: The runqueue remains live while its lock is retained by the
        // caller even though it is temporarily raw-unlocked.
        let avg_idle = unsafe { bindings::rust_helper_sched_balance_avg_idle(rq) };
        // SAFETY: The scheduling domain is live under RCU.
        let max_cost = unsafe { bindings::rust_helper_sched_balance_max_newidle_cost(sd) };
        if avg_idle < curr_cost.wrapping_add(max_cost) {
            break;
        }

        // SAFETY: The scheduling domain is live under RCU.
        if unsafe { bindings::rust_helper_sched_balance_domain_newidle(sd) } {
            // SAFETY: The feature query has no pointer arguments.
            let random_enabled =
                unsafe { bindings::rust_helper_sched_balance_newidle_random_enabled() };
            // SAFETY: The scheduling domain is live under RCU.
            let ratio = unsafe { bindings::rust_helper_sched_balance_newidle_ratio(sd) };
            // SAFETY: The random-number helper has no pointer arguments.
            let roll = unsafe { bindings::rust_helper_sched_balance_rng() };

            let Some(weight) = newidle_random_weight(random_enabled, ratio, roll) else {
                // SAFETY: The scheduling domain is live under RCU.
                unsafe { bindings::rust_helper_sched_balance_update_newidle_stats(sd, 0) };
                // SAFETY: The next domain is live under RCU.
                sd = unsafe { bindings::rust_helper_sched_balance_next_domain(sd) };
                continue;
            };

            // SAFETY: The idle-classification helper has no pointer arguments.
            let newly_idle = unsafe { bindings::rust_helper_sched_balance_newly_idle() };
            // SAFETY: The runqueue remains live and balancing serializes its
            // own lock acquisition.
            pulled_task = unsafe {
                bindings::rust_helper_sched_balance_rq(
                    initial.cpu,
                    rq,
                    sd,
                    newly_idle,
                    &mut continue_balancing,
                )
            };

            // SAFETY: The CPU identifier came from the live runqueue.
            let t1 = unsafe { bindings::rust_helper_sched_balance_clock_cpu(initial.cpu) };
            let domain_cost = t1.wrapping_sub(t0);
            curr_cost = curr_cost.wrapping_add(domain_cost);
            t0 = t1;

            // SAFETY: The scheduling domain is live under RCU.
            unsafe {
                bindings::rust_helper_sched_balance_update_newidle_cost(
                    sd,
                    domain_cost,
                    weight * u32::from(pulled_task != 0),
                )
            };
        }

        if pulled_task != 0 || continue_balancing == 0 {
            break;
        }

        // SAFETY: The next domain is live under RCU.
        sd = unsafe { bindings::rust_helper_sched_balance_next_domain(sd) };
    }

    // SAFETY: This reacquires the raw runqueue lock released above.
    unsafe { bindings::rust_helper_sched_balance_raw_lock(rq) };

    // SAFETY: The runqueue lock is held after reacquisition.
    let final_state = unsafe { read_rq_state(rq) };
    if curr_cost > final_state.max_idle_balance_cost {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_balance_set_max_idle_cost(rq, curr_cost) };
    }

    // SAFETY: The caller holds the runqueue lock.
    let modified_above = unsafe { bindings::rust_helper_sched_balance_modified_above(rq) };
    pulled_task = newidle_result_plan(
        final_state.cfs_h_nr_queued != 0,
        modified_above,
        pulled_task,
    );

    // SAFETY: The runqueue lock is held and was unpinned above.
    unsafe { finish_newidle(rq, rf, next_balance, pulled_task) }
}

/// Completes the new-idle lock, deadline, idle-stamp, and NOHZ sequence.
///
/// # Safety
///
/// `rq` and `rf` must remain live and `rq` must be held when called.
unsafe fn finish_newidle(
    rq: *mut Rq,
    rf: *mut RqFlags,
    next_balance: c_ulong,
    pulled_task: c_int,
) -> c_int {
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_balance_advance_next_balance(rq, next_balance) };

    if pulled_task != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_balance_clear_idle_stamp(rq) };
    } else {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_balance_nohz_newidle(rq) };
    }

    // SAFETY: This restores the lock pinning removed by this state machine.
    unsafe { bindings::rust_helper_sched_balance_repin(rq, rf) };
    pulled_task
}

/// Defines the production periodic scheduler-balancing entry.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
#[export]
unsafe extern "C" fn sched_balance_domains(rq: *mut Rq, idle: c_int) {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { balance_domains_locked(rq, idle) }
}

/// Defines the production new-idle scheduler-balancing entry.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[export]
unsafe extern "C" fn sched_balance_newidle(rq: *mut Rq, rf: *mut RqFlags) -> c_int {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { balance_newidle_locked(rq, rf) }
}

/// Returns the per-domain periodic action.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_domain_select(
    continuing: bool,
    need_decay: bool,
    due: bool,
) -> u32 {
    domain_plan(continuing, need_decay, due)
}

/// Returns the early new-idle entry action.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_newidle_entry_select(ttwu_pending: bool, cpu_active: bool) -> u32 {
    newidle_entry_plan(ttwu_pending, cpu_active)
}

/// Returns the new-idle throttling action.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_newidle_throttle_select(
    overloaded: bool,
    avg_idle_low: bool,
) -> u32 {
    newidle_throttle_plan(overloaded, avg_idle_low)
}

/// Returns the final new-idle result.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_newidle_result_select(
    cfs_queued: bool,
    modified_above: bool,
    pulled_task: c_int,
) -> c_int {
    newidle_result_plan(cfs_queued, modified_above, pulled_task)
}

/// Returns zero for randomized skip and one for randomized admission.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_newidle_random_select(
    enabled: bool,
    ratio: u32,
    roll: u32,
) -> u32 {
    u32::from(newidle_random_weight(enabled, ratio, roll).is_some())
}

/// Returns the admission weight used by new-idle cost statistics.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_balance_newidle_random_weight(
    enabled: bool,
    ratio: u32,
    roll: u32,
) -> u32 {
    newidle_random_weight(enabled, ratio, roll).unwrap_or(0)
}
