// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class idle sibling selection.
//!
//! Rust directly defines `select_idle_sibling()`. It owns target, previous,
//! stacked-kthread, recent, asymmetric-capacity, LLC, idle-core, SMT-sibling,
//! idle-CPU, cluster-group, scan-budget, and fallback candidate selection. C
//! keeps CPU topology, scheduler-domain and group layout, cpumask primitives,
//! idle and cookie predicates, capacity and utilization fits, runqueue reads,
//! and the complete fallback implementation.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cpumask = bindings::cpumask;
type SchedDomain = bindings::sched_domain;
type Task = bindings::task_struct;

const NO_CPU: c_int = -1;
const ASYM_IDLE_COMPLETE_MISFIT: c_int = -3;
const ASYM_IDLE_THREAD_FITS: c_int = -2;

const PREV_REJECT: c_int = bindings::RUST_SCHED_FAIR_IDLE_PREV_REJECT as c_int;
const PREV_RETURN: c_int = bindings::RUST_SCHED_FAIR_IDLE_PREV_RETURN as c_int;
const PREV_AFFINE: c_int = bindings::RUST_SCHED_FAIR_IDLE_PREV_AFFINE as c_int;
const RECENT_REJECT: c_int = bindings::RUST_SCHED_FAIR_IDLE_RECENT_REJECT as c_int;
const RECENT_RETURN: c_int = bindings::RUST_SCHED_FAIR_IDLE_RECENT_RETURN as c_int;
const RECENT_FALLBACK: c_int = bindings::RUST_SCHED_FAIR_IDLE_RECENT_FALLBACK as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Target = 1,
    Prev = 2,
    Stack = 3,
    Recent = 4,
    Asym = 5,
    Llc = 6,
    Smt = 7,
    Scan = 8,
    Fallback = 9,
    TargetReturn = 10,
    PrevReturn = 11,
    StackReturn = 12,
    RecentReturn = 13,
    AsymReturn = 14,
    SmtReturn = 15,
    ScanReturn = 16,
    Complete = 17,
}

#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST))]
    let _ = stage;
}

struct TaskUtil {
    value: u64,
    min: u64,
    max: u64,
}

fn scan_budget(sis_util: bool, has_shared: bool, nr_idle_scan: c_int) -> c_int {
    if sis_util && has_shared {
        nr_idle_scan.wrapping_add(1)
    } else {
        c_int::MAX
    }
}

fn prev_decision(cache: bool, idle: bool, fit: bool, cluster: bool, resources: bool) -> c_int {
    if !cache || !idle || !fit {
        PREV_REJECT
    } else if !cluster || resources {
        PREV_RETURN
    } else {
        PREV_AFFINE
    }
}

fn stack_decision(per_cpu: bool, in_task: bool, same_cpu: bool, runnable: bool, fit: bool) -> bool {
    per_cpu && in_task && same_cpu && runnable && fit
}

#[allow(clippy::too_many_arguments)]
fn recent_decision(
    same_prev: bool,
    same_target: bool,
    cache: bool,
    idle: bool,
    allowed: bool,
    fit: bool,
    cluster: bool,
    resources: bool,
) -> c_int {
    if same_prev || same_target || !cache || !idle || !allowed || !fit {
        RECENT_REJECT
    } else if !cluster || resources {
        RECENT_RETURN
    } else {
        RECENT_FALLBACK
    }
}

fn capacity_rank(preferred: bool, fits: c_int) -> c_int {
    if preferred {
        fits + ASYM_IDLE_COMPLETE_MISFIT
    } else {
        fits
    }
}

fn better_capacity_candidate(
    fits: c_int,
    capacity: u64,
    best_fits: c_int,
    best_capacity: u64,
) -> bool {
    fits < best_fits || (fits == best_fits && capacity > best_capacity)
}

fn valid_cpu(cpu: c_int, nr: c_int) -> bool {
    cpu >= 0 && cpu < nr
}

fn fallback_choice(prev_aff: c_int, recent: c_int, target: c_int, nr: c_int) -> c_int {
    if valid_cpu(prev_aff, nr) {
        prev_aff
    } else if valid_cpu(recent, nr) {
        recent
    } else {
        target
    }
}

/// Returns the live CPU-mask bound.
///
/// # Safety
///
/// The caller must hold scheduler topology state that keeps CPU identifiers
/// stable for the current wake decision.
unsafe fn nr_cpumask_bits() -> c_int {
    // SAFETY: The CPU mask bound is immutable scheduler topology state.
    unsafe { bindings::rust_helper_sched_fair_idle_nr_cpumask_bits() }
}

/// Returns whether the CPU fits the wakee utilization and SMT state.
///
/// # Safety
///
/// `cpu` must identify a live CPU, and `util` must belong to the live wakee.
unsafe fn asym_fits(util: &TaskUtil, cpu: c_int) -> bool {
    // SAFETY: The asymmetric-capacity key is process-global topology state.
    if !unsafe { bindings::rust_helper_sched_fair_idle_asym_active() } {
        return true;
    }

    // SAFETY: The SMT key is process-global topology state.
    let smt_active = unsafe { bindings::rust_helper_sched_fair_idle_smt_active() };
    // SAFETY: CPU identifiers are bounded by the live CPU mask.
    let core_idle = !smt_active || unsafe { bindings::rust_helper_sched_fair_idle_core_idle(cpu) };
    // SAFETY: The wakee and CPU topology remain live for this decision.
    let fits = unsafe {
        bindings::rust_helper_sched_fair_idle_util_fits(util.value, util.min, util.max, cpu)
    };

    core_idle && fits > 0
}

/// Returns whether the CPU can accept the wakee as idle placement.
///
/// # Safety
///
/// `cpu` must be live, and `task` must remain live for the predicate.
unsafe fn choose_idle(cpu: c_int, task: *mut Task) -> bool {
    // SAFETY: The CPU and wakee remain live for this predicate.
    unsafe { bindings::rust_helper_sched_fair_idle_choose(cpu, task) }
}

/// Returns whether idle and cookie checks accept the CPU for the wakee.
///
/// # Safety
///
/// `cpu` must be live, and `task` must remain live for both predicates.
unsafe fn idle_candidate(cpu: c_int, task: *mut Task) -> bool {
    // SAFETY: The CPU and wakee remain live for these predicates.
    unsafe { choose_idle(cpu, task) && bindings::rust_helper_sched_fair_idle_cookie(cpu, task) }
}

/// Returns the next ascending CPU in `mask`, or `nr` when none remains.
///
/// # Safety
///
/// `mask` must remain live, and every CPU identifier must be below `nr`.
unsafe fn next_cpu(mask: *const Cpumask, cpu: c_int, nr: c_int) -> c_int {
    // SAFETY: The mask remains live for the caller's scan and CPU identifiers
    // are bounded by the live CPU mask.
    unsafe { bindings::rust_helper_sched_fair_idle_mask_next(mask, cpu) }.min(nr)
}

/// Returns the next CPU in one wrapping scan, or `nr` after the full pass.
///
/// # Safety
///
/// `mask` must remain live, and every CPU identifier must be below `nr`.
unsafe fn next_cpu_wrap(mask: *const Cpumask, start: c_int, prior_cpu: c_int, nr: c_int) -> c_int {
    // SAFETY: The mask remains live for the caller's scan and CPU identifiers
    // are bounded by the live CPU mask.
    unsafe { bindings::rust_helper_sched_fair_idle_mask_next_wrap(mask, start, prior_cpu) }.min(nr)
}

/// Scans one SMT core and records one eligible idle sibling.
///
/// # Safety
///
/// `task` and `cpus` must remain live. `core` and `nr` must describe the live
/// topology. The caller must have exclusive use of the per-CPU scan mask.
unsafe fn scan_idle_core(
    task: *mut Task,
    core: c_int,
    cpus: *mut Cpumask,
    idle_cpu: &mut c_int,
    nr: c_int,
) -> c_int {
    // SAFETY: The core has a live SMT mask at the caller's scheduler context.
    let smt = unsafe { bindings::rust_helper_sched_fair_idle_smt_mask(core) };
    let mut idle = true;
    let mut seen = 0;
    // SAFETY: The SMT mask remains live for the complete scan.
    let mut cpu = unsafe { next_cpu(smt, 0, nr) };

    while cpu < nr && seen < nr {
        // SAFETY: The CPU remains online for this topology-protected scan.
        if !unsafe { bindings::rust_helper_sched_fair_idle_available(cpu) } {
            idle = false;
            if *idle_cpu == NO_CPU {
                // SAFETY: The wakee and scheduler CPU remain live.
                if unsafe { bindings::rust_helper_sched_fair_idle_sched_idle(cpu, task) }
                    // SAFETY: The scan mask remains live and mutable on this CPU.
                    && unsafe { bindings::rust_helper_sched_fair_idle_mask_test(cpus, cpu) }
                {
                    *idle_cpu = cpu;
                    break;
                }
                seen += 1;
                // SAFETY: The SMT mask remains live for the complete scan.
                cpu = unsafe { next_cpu(smt, cpu.wrapping_add(1), nr) };
                continue;
            }
            break;
        }

        if *idle_cpu == NO_CPU {
            // SAFETY: The scan mask remains live and mutable on this CPU.
            if unsafe { bindings::rust_helper_sched_fair_idle_mask_test(cpus, cpu) } {
                *idle_cpu = cpu;
            }
        }

        seen += 1;
        // SAFETY: The SMT mask remains live for the complete scan.
        cpu = unsafe { next_cpu(smt, cpu.wrapping_add(1), nr) };
    }

    if idle {
        return core;
    }

    // SAFETY: The scan mask belongs to this CPU and the SMT mask remains live.
    unsafe { bindings::rust_helper_sched_fair_idle_mask_clear_smt(cpus, core) };
    NO_CPU
}

/// Scans the target SMT siblings for an idle LLC-domain CPU.
///
/// # Safety
///
/// `task` and `sd` must remain live under the caller's scheduler-domain
/// lifetime. `target` and `nr` must describe the live topology.
unsafe fn select_idle_smt(
    task: *mut Task,
    sd: *mut SchedDomain,
    target: c_int,
    nr: c_int,
) -> c_int {
    // SAFETY: The target has a live SMT mask at the caller's scheduler context.
    let smt = unsafe { bindings::rust_helper_sched_fair_idle_smt_mask(target) };
    // SAFETY: The scheduler domain remains live under the caller's domain
    // lifetime.
    let span = unsafe { bindings::rust_helper_sched_fair_idle_domain_span(sd) };
    let mut seen = 0;
    // SAFETY: The SMT mask remains live for the complete scan.
    let mut cpu = unsafe { next_cpu(smt, 0, nr) };

    while cpu < nr && seen < nr {
        // SAFETY: The wakee and CPU remain live.
        let allowed = unsafe { bindings::rust_helper_sched_fair_idle_allowed(task, cpu) };
        // SAFETY: The domain span and CPU remain live.
        let in_span = unsafe { bindings::rust_helper_sched_fair_idle_mask_test(span, cpu) };
        // SAFETY: The CPU and wakee remain live.
        let idle = unsafe { choose_idle(cpu, task) };
        if cpu != target && allowed && in_span && idle {
            return cpu;
        }
        seen += 1;
        // SAFETY: The SMT mask remains live for the complete scan.
        cpu = unsafe { next_cpu(smt, cpu.wrapping_add(1), nr) };
    }

    NO_CPU
}

/// Scans cluster and LLC domains for an idle core or idle CPU.
///
/// # Safety
///
/// `task` and `sd` must remain live under the caller's scheduler-domain
/// lifetime. `target` and `nr` must describe the live topology. Interrupts
/// must be disabled to reserve the per-CPU scan mask.
unsafe fn select_idle_cpu(
    task: *mut Task,
    sd: *mut SchedDomain,
    has_idle_core: bool,
    target: c_int,
    nr: c_int,
) -> c_int {
    // SAFETY: Scheduling features and domain sharing are stable topology
    // state for this scan.
    let sis_util = unsafe { bindings::rust_helper_sched_fair_idle_sis_util() };
    // SAFETY: The scheduler domain remains live for this scan.
    let has_shared = unsafe { bindings::rust_helper_sched_fair_idle_has_shared(sd) };
    let scan_hint = if sis_util && has_shared {
        // SAFETY: The shared scan hint remains live with the scheduler domain.
        unsafe { bindings::rust_helper_sched_fair_idle_idle_scan(sd) }
    } else {
        0
    };
    let mut budget = scan_budget(sis_util, has_shared, scan_hint);
    if sis_util && has_shared && budget == 1 {
        return NO_CPU;
    }

    // SAFETY: The scheduler domain and wakee affinity remain live.
    let cpus = unsafe { bindings::rust_helper_sched_fair_idle_prepare_mask(task, sd) };
    // SAFETY: The prepared per-CPU mask remains live for this scan.
    let mut cpu = unsafe { next_cpu_wrap(cpus, target.wrapping_add(1), NO_CPU, nr) };
    if !valid_cpu(cpu, nr) {
        return NO_CPU;
    }

    // This candidate remains live across the cluster and domain scans, as in
    // the C implementation.
    let mut idle_cpu = NO_CPU;
    // SAFETY: The cluster key is process-global immutable topology state.
    if unsafe { bindings::rust_helper_sched_fair_idle_cluster_active() }
        // SAFETY: The first scheduler group remains live with the domain.
        && unsafe { bindings::rust_helper_sched_fair_idle_group_cluster(sd) }
    {
        // SAFETY: The first scheduler group remains live with the domain.
        let group = unsafe { bindings::rust_helper_sched_fair_idle_group_span(sd) };
        let mut seen = 0;
        // SAFETY: The group mask remains live for the complete scan.
        let mut group_cpu = unsafe { next_cpu_wrap(group, target.wrapping_add(1), NO_CPU, nr) };

        while group_cpu < nr && seen < nr {
            // SAFETY: The scan and group masks remain live.
            if unsafe { bindings::rust_helper_sched_fair_idle_mask_test(cpus, group_cpu) } {
                if has_idle_core {
                    // SAFETY: The scan mask is per-CPU mutable state and all
                    // topology objects remain live.
                    let candidate =
                        unsafe { scan_idle_core(task, group_cpu, cpus, &mut idle_cpu, nr) };
                    if valid_cpu(candidate, nr) {
                        return candidate;
                    }
                } else {
                    budget -= 1;
                    if budget <= 0 {
                        return NO_CPU;
                    }
                    // SAFETY: The CPU and wakee remain live for this scan.
                    if unsafe { idle_candidate(group_cpu, task) } {
                        return group_cpu;
                    }
                }
            }
            seen += 1;
            // SAFETY: The group mask remains live for the complete scan.
            group_cpu = unsafe { next_cpu_wrap(group, target.wrapping_add(1), group_cpu, nr) };
        }

        // SAFETY: The scan and group masks remain live.
        unsafe { bindings::rust_helper_sched_fair_idle_mask_clear_group(cpus, sd) };
    }

    let mut seen = 0;
    // SAFETY: The scan mask remains live and can shrink during core scans.
    cpu = unsafe { next_cpu_wrap(cpus, target.wrapping_add(1), NO_CPU, nr) };
    while cpu < nr && seen < nr {
        if has_idle_core {
            // SAFETY: The scan mask is per-CPU mutable state and all topology
            // objects remain live.
            let candidate = unsafe { scan_idle_core(task, cpu, cpus, &mut idle_cpu, nr) };
            if valid_cpu(candidate, nr) {
                return candidate;
            }
        } else {
            budget -= 1;
            if budget <= 0 {
                return NO_CPU;
            }
            // SAFETY: The CPU and wakee remain live for this scan.
            idle_cpu = if unsafe { idle_candidate(cpu, task) } {
                cpu
            } else {
                NO_CPU
            };
            if idle_cpu >= 0 {
                break;
            }
        }
        seen += 1;
        // SAFETY: The scan mask remains live and can shrink during core scans.
        cpu = unsafe { next_cpu_wrap(cpus, target.wrapping_add(1), cpu, nr) };
    }

    if has_idle_core {
        // SAFETY: The target domain remains live and the shared state belongs
        // to this scheduler topology.
        unsafe { bindings::rust_helper_sched_fair_idle_set_idle_cores(target, false) };
    }

    idle_cpu
}

/// Scans the asymmetric-capacity domain for the best idle CPU.
///
/// # Safety
///
/// `task` and `sd` must remain live under the caller's scheduler-domain
/// lifetime. `target` and `nr` must describe the live topology. `util` must
/// belong to the wakee under the caller's `pi_lock`.
unsafe fn select_idle_capacity(
    task: *mut Task,
    sd: *mut SchedDomain,
    target: c_int,
    util: &TaskUtil,
    nr: c_int,
) -> c_int {
    // SAFETY: The SMT key and shared idle-core state remain live for the scan.
    let has_idle_core = unsafe { bindings::rust_helper_sched_fair_idle_smt_active() }
        && unsafe { bindings::rust_helper_sched_fair_idle_test_idle_cores(target) };
    let mut best_fits = 0;
    let mut best_capacity = 0;
    let mut best_cpu = NO_CPU;

    // SAFETY: Scheduling features and domain sharing are stable topology
    // state for this scan.
    let sis_util = unsafe { bindings::rust_helper_sched_fair_idle_sis_util() };
    // SAFETY: The scheduler domain remains live for this scan.
    let has_shared = unsafe { bindings::rust_helper_sched_fair_idle_has_shared(sd) };
    let scan_hint = if sis_util && has_shared {
        // SAFETY: The shared scan hint remains live with the scheduler domain.
        unsafe { bindings::rust_helper_sched_fair_idle_idle_scan(sd) }
    } else {
        0
    };
    let mut budget = scan_budget(sis_util, has_shared, scan_hint);
    if sis_util && has_shared && budget == 1 {
        return NO_CPU;
    }

    // SAFETY: The scheduler domain and wakee affinity remain live.
    let cpus = unsafe { bindings::rust_helper_sched_fair_idle_prepare_mask(task, sd) };
    let mut seen = 0;
    // SAFETY: The scan mask remains live for the complete capacity scan.
    let mut cpu = unsafe { next_cpu_wrap(cpus, target, NO_CPU, nr) };

    while cpu < nr && seen < nr {
        // SAFETY: The SMT key, core topology, and CPU remain live.
        let preferred_core = !has_idle_core
            || !unsafe { bindings::rust_helper_sched_fair_idle_smt_active() }
            || unsafe { bindings::rust_helper_sched_fair_idle_core_idle(cpu) };
        // SAFETY: The CPU remains live during this scan.
        let mut cpu_capacity = unsafe { bindings::rust_helper_sched_fair_idle_capacity(cpu) };

        if !has_idle_core {
            budget -= 1;
            if budget <= 0 {
                return best_cpu;
            }
        }

        // SAFETY: The CPU and wakee remain live for this scan.
        if !unsafe { choose_idle(cpu, task) } {
            seen += 1;
            // SAFETY: The scan mask remains live for the complete scan.
            cpu = unsafe { next_cpu_wrap(cpus, target, cpu, nr) };
            continue;
        }

        // SAFETY: The CPU remains live and the utilization input belongs to
        // the wakee under the caller's pi_lock.
        let mut fits = unsafe {
            bindings::rust_helper_sched_fair_idle_util_fits(util.value, util.min, util.max, cpu)
        };

        if fits > 0 && preferred_core {
            return cpu;
        } else if fits < 0 {
            // SAFETY: The CPU remains live during this scan.
            cpu_capacity = unsafe { bindings::rust_helper_sched_fair_idle_actual_capacity(cpu) };
        } else if fits > 0 {
            fits = ASYM_IDLE_THREAD_FITS;
        }

        fits = capacity_rank(preferred_core, fits);
        if better_capacity_candidate(fits, cpu_capacity, best_fits, best_capacity) {
            best_fits = fits;
            best_capacity = cpu_capacity;
            best_cpu = cpu;
        }

        seen += 1;
        // SAFETY: The scan mask remains live for the complete scan.
        cpu = unsafe { next_cpu_wrap(cpus, target, cpu, nr) };
    }

    if has_idle_core && best_fits > ASYM_IDLE_COMPLETE_MISFIT {
        // SAFETY: The target domain remains live and the shared state belongs
        // to this scheduler topology.
        unsafe { bindings::rust_helper_sched_fair_idle_set_idle_cores(target, false) };
    }

    best_cpu
}

fn target_return(target: c_int) -> c_int {
    record(Stage::TargetReturn);
    target
}

fn prev_return(prev: c_int) -> c_int {
    record(Stage::PrevReturn);
    prev
}

fn stack_return(prev: c_int) -> c_int {
    record(Stage::StackReturn);
    prev
}

fn recent_return(cpu: c_int) -> c_int {
    record(Stage::RecentReturn);
    cpu
}

fn asym_return(cpu: c_int, target: c_int, nr: c_int) -> c_int {
    record(Stage::AsymReturn);
    if valid_cpu(cpu, nr) {
        cpu
    } else {
        target
    }
}

fn smt_return(cpu: c_int) -> c_int {
    record(Stage::SmtReturn);
    cpu
}

fn scan_return(cpu: c_int) -> c_int {
    record(Stage::ScanReturn);
    cpu
}

/// Resets native fair-idle counters and failure injection.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native fair-idle stage counter.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one fair-idle stage for the next injected plan failure.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns the scan budget for explicit feature and domain state.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_budget(
    sis_util: bool,
    has_shared: bool,
    nr_idle_scan: c_int,
) -> c_int {
    scan_budget(sis_util, has_shared, nr_idle_scan)
}

/// Returns the previous-CPU candidate decision for explicit state.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_prev(
    cache: bool,
    idle: bool,
    fit: bool,
    cluster: bool,
    resources: bool,
) -> c_int {
    prev_decision(cache, idle, fit, cluster, resources)
}

/// Returns the per-CPU-kthread stacking decision for explicit state.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_stack(
    per_cpu: bool,
    in_task: bool,
    same_cpu: bool,
    runnable: bool,
    fit: bool,
) -> c_int {
    stack_decision(per_cpu, in_task, same_cpu, runnable, fit).into()
}

/// Returns the recent-CPU candidate decision for explicit state.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[allow(clippy::too_many_arguments)]
#[export]
extern "C" fn rust_sched_fair_idle_test_recent(
    same_prev: bool,
    same_target: bool,
    cache: bool,
    idle: bool,
    allowed: bool,
    fit: bool,
    cluster: bool,
    resources: bool,
) -> c_int {
    recent_decision(
        same_prev,
        same_target,
        cache,
        idle,
        allowed,
        fit,
        cluster,
        resources,
    )
}

/// Returns the asymmetric-capacity rank for explicit fit state.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_rank(preferred: bool, fits: c_int) -> c_int {
    capacity_rank(preferred, fits)
}

/// Returns whether a capacity candidate replaces the current candidate.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_better(
    fits: c_int,
    capacity: u64,
    best_fits: c_int,
    best_capacity: u64,
) -> bool {
    better_capacity_candidate(fits, capacity, best_fits, best_capacity)
}

/// Returns the final previous, recent, or target fallback.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_fallback(
    prev_aff: c_int,
    recent: c_int,
    target: c_int,
    nr: c_int,
) -> c_int {
    fallback_choice(prev_aff, recent, target, nr)
}

/// Records one native fair-idle stage for single-CPU injection coverage.
#[cfg(CONFIG_SCHED_FAIR_IDLE_SIBLING_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_idle_test_record(stage: u32) {
    if stage < STAGE_COUNT as u32 {
        record(match stage {
            0 => Stage::Entry,
            1 => Stage::Target,
            2 => Stage::Prev,
            3 => Stage::Stack,
            4 => Stage::Recent,
            5 => Stage::Asym,
            6 => Stage::Llc,
            7 => Stage::Smt,
            8 => Stage::Scan,
            9 => Stage::Fallback,
            10 => Stage::TargetReturn,
            11 => Stage::PrevReturn,
            12 => Stage::StackReturn,
            13 => Stage::RecentReturn,
            14 => Stage::AsymReturn,
            15 => Stage::SmtReturn,
            16 => Stage::ScanReturn,
            _ => Stage::Complete,
        });
    }
}

/// Defines the production LLC, SMT, and asymmetric idle-sibling selection.
///
/// # Safety
///
/// `p` must remain live under its `pi_lock`. `prev` and `target` must be valid
/// CPUs in the wakee affinity mask. Interrupts must be disabled so the per-CPU
/// scan mask has exclusive use.
#[export]
unsafe extern "C" fn select_idle_sibling(p: *mut Task, prev: c_int, target: c_int) -> c_int {
    record(Stage::Entry);
    // SAFETY: The caller satisfies the interrupt-disabled scan contract.
    unsafe { bindings::rust_helper_sched_fair_idle_assert_irqs_disabled() };
    // SAFETY: CPU identifiers are bounded by the live CPU mask.
    let nr = unsafe { nr_cpumask_bits() };

    // SAFETY: The asymmetric-capacity key is process-global topology state.
    let asym_active = unsafe { bindings::rust_helper_sched_fair_idle_asym_active() };
    let util = if asym_active {
        // SAFETY: The wakee remains live under `pi_lock`.
        unsafe { bindings::rust_helper_sched_fair_idle_sync_entity(p) };
        TaskUtil {
            // SAFETY: The wakee remains live under `pi_lock`.
            value: unsafe { bindings::rust_helper_sched_fair_idle_task_util(p) },
            // SAFETY: The wakee remains live under `pi_lock`.
            min: unsafe { bindings::rust_helper_sched_fair_idle_util_min(p) },
            // SAFETY: The wakee remains live under `pi_lock`.
            max: unsafe { bindings::rust_helper_sched_fair_idle_util_max(p) },
        }
    } else {
        TaskUtil {
            value: 0,
            min: 0,
            max: 0,
        }
    };

    record(Stage::Target);
    // SAFETY: The target and wakee remain live for this wake placement.
    if unsafe { choose_idle(target, p) } && unsafe { asym_fits(&util, target) } {
        return target_return(target);
    }

    record(Stage::Prev);
    let mut prev_aff = NO_CPU;
    if prev != target
        // SAFETY: Both CPU identifiers are valid for this wake placement.
        && unsafe { bindings::rust_helper_sched_fair_idle_share_cache(prev, target) }
        // SAFETY: The previous CPU and wakee remain live.
        && unsafe { choose_idle(prev, p) }
        // SAFETY: The wakee utilization belongs to the live wakee.
        && unsafe { asym_fits(&util, prev) }
    {
        // SAFETY: The cluster key is process-global topology state.
        let cluster = unsafe { bindings::rust_helper_sched_fair_idle_cluster_active() };
        // SAFETY: Both CPU identifiers are valid for this wake placement.
        let resources = !cluster
            || unsafe { bindings::rust_helper_sched_fair_idle_share_resources(prev, target) };
        match prev_decision(true, true, true, cluster, resources) {
            PREV_RETURN => return prev_return(prev),
            PREV_AFFINE => prev_aff = prev,
            _ => {}
        }
    }

    record(Stage::Stack);
    // SAFETY: The current task remains live.
    let per_cpu = unsafe { bindings::rust_helper_sched_fair_idle_per_cpu_kthread() };
    // SAFETY: The current task remains live.
    let in_task = unsafe { bindings::rust_helper_sched_fair_idle_in_task() };
    // SAFETY: This CPU is stable while interrupts are disabled.
    let this_cpu = unsafe { bindings::rust_helper_sched_fair_idle_this_cpu() };
    // SAFETY: This runqueue remains live while interrupts are disabled.
    let runnable = unsafe { bindings::rust_helper_sched_fair_idle_this_nr_running() } <= 1;
    let stack_fits = if per_cpu && in_task && prev == this_cpu && runnable {
        // SAFETY: The previous CPU and wakee remain live.
        unsafe { asym_fits(&util, prev) }
    } else {
        false
    };
    if stack_decision(per_cpu, in_task, prev == this_cpu, runnable, stack_fits) {
        return stack_return(prev);
    }

    record(Stage::Recent);
    // SAFETY: The wakee remains live under `pi_lock`.
    let recent = unsafe { bindings::rust_helper_sched_fair_idle_recent_used(p) };
    // SAFETY: The wakee remains live under `pi_lock`.
    unsafe { bindings::rust_helper_sched_fair_idle_set_recent_used(p, prev) };
    let recent_choice = if recent == prev || recent == target {
        RECENT_REJECT
    } else {
        // SAFETY: The recent and target CPU identifiers are valid.
        let cache = unsafe { bindings::rust_helper_sched_fair_idle_share_cache(recent, target) };
        // SAFETY: The recent CPU and wakee remain live.
        let idle = cache && unsafe { choose_idle(recent, p) };
        // SAFETY: The wakee affinity remains live under `pi_lock`.
        let allowed = idle && unsafe { bindings::rust_helper_sched_fair_idle_allowed(p, recent) };
        // SAFETY: The wakee utilization belongs to the live wakee.
        let fit = allowed && unsafe { asym_fits(&util, recent) };
        // SAFETY: The cluster key is process-global topology state.
        let cluster = unsafe { bindings::rust_helper_sched_fair_idle_cluster_active() };
        // SAFETY: The recent and target CPU identifiers are valid.
        let resources = fit
            && (!cluster
                || unsafe {
                    bindings::rust_helper_sched_fair_idle_share_resources(recent, target)
                });
        recent_decision(false, false, cache, idle, allowed, fit, cluster, resources)
    };

    match recent_choice {
        RECENT_RETURN => return recent_return(recent),
        RECENT_REJECT => {}
        _ => {}
    }

    if asym_active {
        record(Stage::Asym);
        // SAFETY: The target's asymmetric domain remains live for this
        // scheduler context.
        let sd = unsafe { bindings::rust_helper_sched_fair_idle_asym_domain(target) };
        if !sd.is_null() {
            // SAFETY: The scheduler domain and wakee remain live for the scan.
            let cpu = unsafe { select_idle_capacity(p, sd, target, &util, nr) };
            return asym_return(cpu, target, nr);
        }
    }

    record(Stage::Llc);
    // SAFETY: The target's LLC domain remains live for this scheduler context.
    let sd = unsafe { bindings::rust_helper_sched_fair_idle_llc_domain(target) };
    if sd.is_null() {
        record(Stage::Fallback);
        return target_return(target);
    }

    record(Stage::Smt);
    let mut has_idle_core = false;
    // SAFETY: The SMT key is process-global topology state.
    if unsafe { bindings::rust_helper_sched_fair_idle_smt_active() } {
        // SAFETY: The target's shared topology state remains live.
        has_idle_core = unsafe { bindings::rust_helper_sched_fair_idle_test_idle_cores(target) };
        // SAFETY: The previous and target CPU identifiers are valid.
        let share_prev = unsafe { bindings::rust_helper_sched_fair_idle_share_cache(prev, target) };
        if !has_idle_core && share_prev {
            // SAFETY: The LLC domain and wakee remain live.
            let cpu = unsafe { select_idle_smt(p, sd, prev, nr) };
            if valid_cpu(cpu, nr) {
                return smt_return(cpu);
            }
        }
    }

    record(Stage::Scan);
    // SAFETY: The LLC domain and wakee remain live for the scan.
    let cpu = unsafe { select_idle_cpu(p, sd, has_idle_core, target, nr) };
    if valid_cpu(cpu, nr) {
        return scan_return(cpu);
    }

    record(Stage::Fallback);
    let recent = if recent_choice == RECENT_FALLBACK {
        recent
    } else {
        NO_CPU
    };
    let result = fallback_choice(prev_aff, recent, target, nr);
    record(Stage::Complete);
    result
}
