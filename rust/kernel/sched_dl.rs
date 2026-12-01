// SPDX-License-Identifier: GPL-2.0-only

//! Native deadline admission, wake placement, and earliest-deadline pickup.
//!
//! Rust directly defines `sched_dl_overflow()`, `select_task_rq_dl()`, and
//! `pick_task_dl()`. It owns admission classification and accounting order,
//! wake placement decisions, the earliest-deadline destination test, the
//! runnable gate, DL server retry policy, and terminal task selection. C keeps
//! bandwidth storage, root-domain and capacity primitives, CPUDL placement,
//! runqueue and deadline-tree layout, root-entity lookup, RCU, locks, server
//! callbacks, and the complete fallback implementations.

use crate::bindings;
use crate::ffi::c_int;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Admission = bindings::rust_sched_dl_admission;
type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type SchedAttr = bindings::sched_attr;
type Task = bindings::task_struct;
type WakeupState = bindings::rust_sched_dl_wakeup_state;

const NO_CPU: c_int = -1;
const WAKE_TTWU: c_int = bindings::RUST_SCHED_DL_WAKE_TTWU as c_int;

const ADMISSION_REJECT: u32 = bindings::RUST_SCHED_DL_ADMISSION_REJECT;
const ADMISSION_ENTER: u32 = bindings::RUST_SCHED_DL_ADMISSION_ENTER;
const ADMISSION_CHANGE: u32 = bindings::RUST_SCHED_DL_ADMISSION_CHANGE;
const ADMISSION_LEAVE: u32 = bindings::RUST_SCHED_DL_ADMISSION_LEAVE;

#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
const PICK_IDLE: u32 = bindings::RUST_SCHED_DL_PICK_IDLE;
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
const PICK_TASK: u32 = bindings::RUST_SCHED_DL_PICK_TASK;
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
const PICK_RETRY: u32 = bindings::RUST_SCHED_DL_PICK_RETRY;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    AdmissionEarly = 1,
    AdmissionLocked = 2,
    AdmissionCommit = 3,
    AdmissionReject = 4,
    WakeSnapshot = 5,
    WakeSearch = 6,
    WakeTarget = 7,
    WakeComplete = 8,
    PickEntry = 9,
    PickRunnable = 10,
    PickEntity = 11,
    PickServer = 12,
    PickTask = 13,
    PickRetry = 14,
    Complete = 15,
}

#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST))]
    let _ = stage;
}

fn overflow_pending(infinite: bool, capacity: u64, total: u64, old_bw: u64, new_bw: u64) -> bool {
    !infinite && capacity < total.wrapping_sub(old_bw).wrapping_add(new_bw)
}

fn admission_action(policy_is_dl: bool, task_has_dl: bool, overflow: bool) -> u32 {
    if policy_is_dl {
        if overflow {
            ADMISSION_REJECT
        } else if task_has_dl {
            ADMISSION_CHANGE
        } else {
            ADMISSION_ENTER
        }
    } else if task_has_dl {
        ADMISSION_LEAVE
    } else {
        ADMISSION_REJECT
    }
}

fn wakeup_search_needed(
    donor_is_dl: bool,
    curr_exclusive: bool,
    task_preempts: bool,
    task_migratable: bool,
    asym_cpucap: bool,
    task_fits: bool,
) -> bool {
    (donor_is_dl && (curr_exclusive || !task_preempts) && task_migratable)
        || (asym_cpucap && !task_fits)
}

/// Resets native deadline counters and failure injection.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native deadline stage counter.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machines.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one deadline stage for the next injected failure.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns whether deadline bandwidth accounting would overflow.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_overflow(
    infinite: bool,
    capacity: u64,
    total: u64,
    old_bw: u64,
    new_bw: u64,
) -> bool {
    overflow_pending(infinite, capacity, total, old_bw, new_bw)
}

/// Returns the admission action for explicit policy and capacity state.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_admission(
    policy_is_dl: bool,
    task_has_dl: bool,
    overflow: bool,
) -> u32 {
    admission_action(policy_is_dl, task_has_dl, overflow)
}

/// Returns whether a deadline wake must search another runqueue.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_wake(
    donor_dl: bool,
    curr_exclusive: bool,
    task_preempts: bool,
    task_migratable: bool,
    asym_cpucap: bool,
    task_fits: bool,
) -> bool {
    wakeup_search_needed(
        donor_dl,
        curr_exclusive,
        task_preempts,
        task_migratable,
        asym_cpucap,
        task_fits,
    )
}

/// Returns the next deadline pickup action for explicit queue state.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
fn pick_plan(runnable: bool, entity: bool, server: bool, server_task: bool) -> u32 {
    if !runnable || !entity {
        PICK_IDLE
    } else if server && !server_task {
        PICK_RETRY
    } else {
        PICK_TASK
    }
}

/// Returns the next deadline pickup action for explicit queue state.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_pick(
    runnable: bool,
    entity: bool,
    server: bool,
    server_task: bool,
) -> u32 {
    pick_plan(runnable, entity, server, server_task)
}

/// Records one native deadline stage for explicit injection coverage.
#[cfg(CONFIG_SCHED_DL_ADMIT_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_dl_test_record(stage: u32) {
    if stage < STAGE_COUNT as u32 {
        record(match stage {
            0 => Stage::Entry,
            1 => Stage::AdmissionEarly,
            2 => Stage::AdmissionLocked,
            3 => Stage::AdmissionCommit,
            4 => Stage::AdmissionReject,
            5 => Stage::WakeSnapshot,
            6 => Stage::WakeSearch,
            7 => Stage::WakeTarget,
            8 => Stage::WakeComplete,
            9 => Stage::PickEntry,
            10 => Stage::PickRunnable,
            11 => Stage::PickEntity,
            12 => Stage::PickServer,
            13 => Stage::PickTask,
            14 => Stage::PickRetry,
            _ => Stage::Complete,
        });
    }
}

/// Defines the production deadline bandwidth admission entry.
///
/// # Safety
///
/// `p` must remain live and its runqueue lock must be held. `attr` must remain
/// valid for this call.
#[export]
unsafe extern "C" fn sched_dl_overflow(
    p: *mut Task,
    policy: c_int,
    attr: *const SchedAttr,
) -> c_int {
    let mut admission = MaybeUninit::<Admission>::uninit();
    let admission_ptr = admission.as_mut_ptr();

    record(Stage::Entry);
    // SAFETY: The caller keeps the task and attribute live for this admission.
    unsafe { bindings::rust_helper_sched_dl_admission_snapshot(p, policy, attr, admission_ptr) };
    // SAFETY: The helper initialized the complete admission snapshot.
    let mut admission = unsafe { admission.assume_init() };
    if admission.special || admission.unchanged {
        record(Stage::AdmissionEarly);
        record(Stage::Complete);
        return 0;
    }

    let admission_ptr = &raw mut admission;
    // SAFETY: The caller holds the task runqueue lock. The helper acquires the
    // root-domain bandwidth lock and initializes the locked fields.
    unsafe { bindings::rust_helper_sched_dl_admission_lock(p, admission_ptr) };
    record(Stage::AdmissionLocked);

    let overflow = overflow_pending(
        admission.root_infinite,
        admission.root_capacity_bw,
        admission.root_total_bw,
        admission.old_bw,
        admission.new_bw,
    );
    let action = admission_action(admission.policy_is_dl, admission.task_has_dl, overflow);

    match action {
        ADMISSION_ENTER => {
            if admission.inactive_active {
                // SAFETY: The bandwidth lock is held and this task owns the
                // old reservation.
                unsafe {
                    bindings::rust_helper_sched_dl_admission_sub(admission_ptr, admission.old_bw)
                };
            }
            // SAFETY: The bandwidth lock is held and admission succeeded.
            unsafe {
                bindings::rust_helper_sched_dl_admission_add(admission_ptr, admission.new_bw)
            };
        }
        ADMISSION_CHANGE => {
            // SAFETY: The bandwidth lock is held and this task owns the old
            // reservation.
            unsafe {
                bindings::rust_helper_sched_dl_admission_sub(admission_ptr, admission.old_bw)
            };
            // SAFETY: The bandwidth lock is held and admission succeeded.
            unsafe {
                bindings::rust_helper_sched_dl_admission_add(admission_ptr, admission.new_bw)
            };
            // SAFETY: The new bandwidth applies to the live deadline task.
            unsafe { bindings::rust_helper_sched_dl_change_utilization(p, admission.new_bw) };
        }
        ADMISSION_LEAVE => {}
        _ => {
            // SAFETY: This releases the bandwidth lock acquired above.
            unsafe { bindings::rust_helper_sched_dl_admission_unlock(admission_ptr) };
            record(Stage::AdmissionReject);
            record(Stage::Complete);
            return -1;
        }
    }

    // SAFETY: This releases the bandwidth lock acquired above.
    unsafe { bindings::rust_helper_sched_dl_admission_unlock(admission_ptr) };
    record(Stage::AdmissionCommit);
    record(Stage::Complete);
    0
}

/// Defines the production deadline wake placement entry.
///
/// # Safety
///
/// `p` must remain live for the wake placement. `cpu` must identify the
/// requested runqueue. The caller supplies scheduler wake-lock serialization.
#[export]
unsafe extern "C" fn select_task_rq_dl(p: *mut Task, cpu: c_int, flags: c_int) -> c_int {
    record(Stage::Entry);
    if flags & WAKE_TTWU == 0 {
        record(Stage::WakeComplete);
        record(Stage::Complete);
        return cpu;
    }

    // SAFETY: The CPU identifier selects a live runqueue for this wake.
    let rq = unsafe { bindings::rust_helper_sched_dl_rq(cpu) };
    let mut state = MaybeUninit::<WakeupState>::uninit();

    // SAFETY: The RCU read-side section keeps the sampled runqueue state live.
    unsafe { bindings::rust_helper_sched_dl_rcu_read_lock() };
    // SAFETY: The helper samples current, donor, affinity, and capacity state
    // under RCU.
    unsafe { bindings::rust_helper_sched_dl_wakeup_state(rq, p, cpu, state.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete wakeup state.
    let state = unsafe { state.assume_init_ref() };
    record(Stage::WakeSnapshot);

    let search = wakeup_search_needed(
        state.donor_is_dl,
        state.curr_nr_cpus_allowed < 2,
        state.task_preempts_donor,
        state.task_nr_cpus_allowed > 1,
        state.asym_cpucap,
        state.task_fits,
    );
    let mut selected = cpu;

    if search {
        record(Stage::WakeSearch);
        // SAFETY: The wakee remains live and CPUDL is consulted under RCU.
        let target = unsafe { bindings::rust_helper_sched_dl_find_later_rq(p) };
        if target != NO_CPU {
            // SAFETY: A valid target selects a live destination runqueue.
            let earliest = unsafe { bindings::rust_helper_sched_dl_target_earliest(p, target) };
            if earliest {
                selected = target;
            }
        }
        record(Stage::WakeTarget);
    }

    // SAFETY: This closes the read-side section opened above.
    unsafe { bindings::rust_helper_sched_dl_rcu_read_unlock() };
    record(Stage::WakeComplete);
    record(Stage::Complete);
    selected
}

/// Defines the production earliest-deadline task pickup entry.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
#[export]
unsafe extern "C" fn pick_task_dl(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    loop {
        record(Stage::PickEntry);
        // SAFETY: The caller holds the runqueue lock across this pickup.
        if !unsafe { bindings::rust_helper_sched_dl_runnable(rq) } {
            record(Stage::Complete);
            return core::ptr::null_mut();
        }
        record(Stage::PickRunnable);

        // SAFETY: The caller holds the runqueue lock and the root queue is
        // live.
        let entity = unsafe { bindings::rust_helper_sched_dl_root_entity(rq) };
        if entity.is_null() {
            record(Stage::Complete);
            return core::ptr::null_mut();
        }
        record(Stage::PickEntity);

        // SAFETY: The selected entity belongs to the locked deadline queue.
        if unsafe { bindings::rust_helper_sched_dl_is_server(entity) } {
            record(Stage::PickServer);
            // SAFETY: The server callback follows its runqueue-lock contract.
            let task = unsafe { bindings::rust_helper_sched_dl_server_pick(entity, rf) };
            if task.is_null() {
                // SAFETY: The selected server has no task and remains live.
                unsafe { bindings::rust_helper_sched_dl_server_stop(entity) };
                record(Stage::PickRetry);
                continue;
            }
            // SAFETY: The live server remains owned by this runqueue.
            unsafe { bindings::rust_helper_sched_dl_set_server(rq, entity) };
            record(Stage::PickTask);
            record(Stage::Complete);
            return task;
        }

        // SAFETY: A non-server entity belongs to a live deadline task.
        let task = unsafe { bindings::rust_helper_sched_dl_entity_task(entity) };
        record(Stage::PickTask);
        record(Stage::Complete);
        return task;
    }
}
