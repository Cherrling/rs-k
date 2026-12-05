// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler NUMA hotplug and isolation state.
//!
//! Rust directly defines `sched_update_numa()`,
//! `sched_domains_numa_masks_set()`, `sched_domains_numa_masks_clear()`,
//! `sched_numa_find_closest()`, `sched_numa_find_nth_cpu()`, and
//! `sched_domains_free_llc_id()`. Rust owns hotplug visibility, closest-hop
//! selection, nth-CPU ordering, and LLC identifier release decisions. C
//! retains topology construction, mask and distance storage, RCU, locks, and
//! per-CPU LLC storage.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
    sync::rcu,
};
use macros::export;

#[cfg(CONFIG_KUNIT)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cpumask = bindings::cpumask;

const NUMA_NO_NODE: c_int = -1;
const LLC_NOOP: u32 = bindings::RUST_SCHED_HOTPLUG_LLC_NOOP;
const LLC_KEEP: u32 = bindings::RUST_SCHED_HOTPLUG_LLC_KEEP;
const LLC_RELEASE: u32 = bindings::RUST_SCHED_HOTPLUG_LLC_RELEASE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    UpdateEntry = 0,
    UpdateNode = 1,
    UpdateFirstLast = 2,
    UpdateDecision = 3,
    UpdateReset = 4,
    UpdateInit = 5,
    UpdateReturn = 6,
    MaskSetEntry = 7,
    MaskSetLevels = 8,
    MaskSetNode = 9,
    MaskSetDistance = 10,
    MaskSetStore = 11,
    MaskSetReturn = 12,
    MaskClearEntry = 13,
    MaskClearLevels = 14,
    MaskClearExists = 15,
    MaskClearStore = 16,
    MaskClearReturn = 17,
    ClosestEntry = 18,
    ClosestRcu = 19,
    ClosestNode = 20,
    ClosestMasks = 21,
    ClosestHop = 22,
    ClosestReturn = 23,
    NthEntry = 24,
    NthNoNode = 25,
    NthNearest = 26,
    NthMasks = 27,
    NthSearch = 28,
    NthSelect = 29,
    NthReturn = 30,
    FreeEntry = 31,
    FreeLock = 32,
    FreeLid = 33,
    FreeScan = 34,
    FreeOwner = 35,
    FreeClearCurrent = 36,
    FreeBitClear = 37,
    FreeMax = 38,
    FreeUnlock = 39,
    FreeReturn = 40,
    Complete = 41,
}

#[cfg(CONFIG_KUNIT)]
const STAGE_COUNT: usize = 42;
#[cfg(CONFIG_KUNIT)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_KUNIT)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_KUNIT)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KUNIT)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record_index(stage: u32) {
    #[cfg(CONFIG_KUNIT)]
    if (stage as usize) < STAGE_COUNT {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_KUNIT))]
    let _ = stage;
}

fn record(stage: Stage) {
    record_index(stage as u32);
}

fn injected_failure_index(stage: u32) -> bool {
    #[cfg(CONFIG_KUNIT)]
    {
        if NEXT_FAILURE
            .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_KUNIT))]
    let _ = stage;

    false
}

fn injected_failure(stage: Stage) -> bool {
    injected_failure_index(stage as u32)
}

fn nr_cpu_ids() -> c_int {
    // SAFETY: The possible-CPU count is stable for scheduler hotplug paths.
    unsafe { bindings::nr_cpu_ids as c_int }
}

fn first_or_last_cpu(node_cpu_weight: c_uint) -> bool {
    node_cpu_weight == 1
}

fn find_hop<F>(levels: c_uint, nth: c_uint, mut weight: F) -> Option<(c_uint, c_uint)>
where
    F: FnMut(c_uint) -> Option<c_uint>,
{
    let mut low = 0;
    let mut high = levels;

    while low < high {
        let mid = low + (high - low) / 2;
        let current = weight(mid)?;

        if current <= nth {
            low = mid + 1;
            continue;
        }
        if mid == 0 {
            return Some((0, 0));
        }

        let previous = weight(mid - 1)?;
        if previous <= nth {
            return Some((mid, previous));
        }
        high = mid;
    }

    None
}

fn llc_decision(lid: c_int, nr_cpus: c_int, sibling_owner: bool) -> u32 {
    if lid < 0 || lid >= nr_cpus {
        return LLC_NOOP;
    }
    if sibling_owner {
        LLC_KEEP
    } else {
        LLC_RELEASE
    }
}

fn adjusted_max_lid(released: bool, last: c_uint, max_lid: c_int) -> c_int {
    if released && last < max_lid as c_uint {
        last as c_int
    } else {
        max_lid
    }
}

/// Refreshes scheduler NUMA topology when a node gains its first CPU or loses
/// its last CPU.
///
/// # Safety
///
/// The caller must hold the CPU hotplug lock.
#[export]
unsafe extern "C" fn sched_update_numa(cpu: c_int, online: bool) {
    record(Stage::UpdateEntry);
    if injected_failure(Stage::UpdateEntry) {
        return;
    }

    // SAFETY: The CPU is valid for this hotplug callback.
    let node = unsafe { bindings::rust_helper_sched_hotplug_cpu_node(cpu as c_uint) };
    record(Stage::UpdateNode);
    if injected_failure(Stage::UpdateNode) {
        return;
    }

    // SAFETY: The helper reads the node mask for the validated CPU.
    let weight = unsafe { bindings::rust_helper_sched_hotplug_node_cpu_weight(node) };
    record(Stage::UpdateFirstLast);
    if injected_failure(Stage::UpdateFirstLast) {
        return;
    }
    if !first_or_last_cpu(weight) {
        record(Stage::UpdateReturn);
        record(Stage::Complete);
        return;
    }
    record(Stage::UpdateDecision);
    if injected_failure(Stage::UpdateDecision) {
        return;
    }

    if injected_failure(Stage::UpdateReset) {
        return;
    }
    // SAFETY: Rust decided that the topology must be rebuilt, and the caller
    // holds the hotplug lock.
    unsafe { bindings::rust_helper_sched_hotplug_topology_reset() };
    record(Stage::UpdateReset);
    // SAFETY: Topology reset completed. Online events rebuild every CPU node;
    // offline events exclude the node that lost its last CPU.
    unsafe {
        bindings::rust_helper_sched_hotplug_topology_init(if online { NUMA_NO_NODE } else { node })
    };
    record(Stage::UpdateInit);
    record(Stage::UpdateReturn);
    record(Stage::Complete);
}

/// Publishes one CPU in every NUMA hop mask that contains its node.
///
/// # Safety
///
/// The caller must hold the CPU hotplug lock.
#[export]
unsafe extern "C" fn sched_domains_numa_masks_set(cpu: c_uint) {
    record(Stage::MaskSetEntry);
    if injected_failure(Stage::MaskSetEntry) {
        return;
    }

    // SAFETY: The helper reads the published topology level count.
    let levels = unsafe { bindings::rust_helper_sched_hotplug_numa_levels() };
    record(Stage::MaskSetLevels);
    if injected_failure(Stage::MaskSetLevels) || levels <= 0 {
        record(Stage::MaskSetReturn);
        record(Stage::Complete);
        return;
    }

    // SAFETY: The CPU is valid for this hotplug callback.
    let node = unsafe { bindings::rust_helper_sched_hotplug_cpu_node(cpu) };
    // SAFETY: The possible-node count is stable for scheduler topology.
    let nr_nodes = unsafe { bindings::nr_node_ids };

    for level in 0..levels as c_uint {
        // SAFETY: The helper reads the distance for a published level.
        let limit = unsafe { bindings::rust_helper_sched_hotplug_numa_distance(level) };
        record(Stage::MaskSetDistance);

        for remote in 0..nr_nodes {
            // SAFETY: The helper reads the node CPU state.
            if !unsafe { bindings::rust_helper_sched_hotplug_node_has_cpu(remote as c_int) } {
                continue;
            }
            record(Stage::MaskSetNode);

            // SAFETY: The scheduler distance primitive accepts two valid
            // node identifiers.
            if unsafe { bindings::arch_sched_node_distance(remote as c_int, node) } <= limit {
                // SAFETY: The remote node has CPUs, so its hop-mask entry is
                // initialized by topology construction.
                unsafe {
                    bindings::rust_helper_sched_hotplug_mask_set(cpu, level, remote as c_int)
                };
                record(Stage::MaskSetStore);
            }
        }
    }

    record(Stage::MaskSetReturn);
    record(Stage::Complete);
}

/// Removes one CPU from every initialized NUMA hop mask.
///
/// # Safety
///
/// The caller must hold the CPU hotplug lock.
#[export]
unsafe extern "C" fn sched_domains_numa_masks_clear(cpu: c_uint) {
    record(Stage::MaskClearEntry);
    if injected_failure(Stage::MaskClearEntry) {
        return;
    }

    // SAFETY: The helper reads the published topology level count.
    let levels = unsafe { bindings::rust_helper_sched_hotplug_numa_levels() };
    record(Stage::MaskClearLevels);
    if injected_failure(Stage::MaskClearLevels) || levels <= 0 {
        record(Stage::MaskClearReturn);
        record(Stage::Complete);
        return;
    }

    // SAFETY: The possible-node count is stable for scheduler topology.
    let nr_nodes = unsafe { bindings::nr_node_ids };
    for level in 0..levels as c_uint {
        for remote in 0..nr_nodes {
            // SAFETY: The helper checks whether this hop-mask entry exists.
            if !unsafe { bindings::rust_helper_sched_hotplug_mask_exists(level, remote as c_int) } {
                continue;
            }
            record(Stage::MaskClearExists);
            // SAFETY: The selected hop-mask entry exists.
            unsafe { bindings::rust_helper_sched_hotplug_mask_clear(cpu, level, remote as c_int) };
            record(Stage::MaskClearStore);
        }
    }

    record(Stage::MaskClearReturn);
    record(Stage::Complete);
}

/// Finds a CPU in `cpus` at the lowest NUMA hop from `cpu`.
///
/// # Safety
///
/// `cpus` must point to a valid cpumask for the duration of the call.
#[export]
unsafe extern "C" fn sched_numa_find_closest(cpus: *const Cpumask, cpu: c_int) -> c_int {
    record(Stage::ClosestEntry);
    if cpus.is_null() || injected_failure(Stage::ClosestEntry) {
        return nr_cpu_ids();
    }

    let guard = rcu::read_lock();
    record(Stage::ClosestRcu);
    if injected_failure(Stage::ClosestRcu) {
        return nr_cpu_ids();
    }

    // SAFETY: The CPU identifier comes from a live scheduler caller.
    let node = unsafe { bindings::rust_helper_sched_hotplug_cpu_node(cpu as c_uint) };
    record(Stage::ClosestNode);
    // SAFETY: The helper uses RCU to observe the published mask table.
    if !unsafe { bindings::rust_helper_sched_hotplug_masks_present() } {
        record(Stage::ClosestReturn);
        drop(guard);
        return nr_cpu_ids();
    }
    record(Stage::ClosestMasks);
    if injected_failure(Stage::ClosestMasks) {
        return nr_cpu_ids();
    }

    let nr_cpus = nr_cpu_ids();
    let mut found = nr_cpus;
    // SAFETY: The helper reads the published topology level count.
    let levels = unsafe { bindings::rust_helper_sched_hotplug_numa_levels() };

    for level in 0..levels.max(0) as c_uint {
        // SAFETY: The mask table is live under the RCU read-side section.
        let mask = unsafe { bindings::rust_helper_sched_hotplug_mask(level, node) };
        if mask.is_null() {
            break;
        }

        // SAFETY: Both masks are live and the source mask is caller-owned.
        let candidate =
            unsafe { bindings::rust_helper_sched_hotplug_any_and_distribute(cpus, mask) };
        record(Stage::ClosestHop);
        if candidate < nr_cpus as c_uint {
            found = candidate as c_int;
            break;
        }
    }

    record(Stage::ClosestReturn);
    record(Stage::Complete);
    found
}

/// Selects the nth CPU in NUMA-hop order, preserving the existing binary-search
/// ordering and the online-CPU path for an unspecified node.
///
/// # Safety
///
/// `cpus` must point to a valid cpumask for the duration of the call.
#[export]
unsafe extern "C" fn sched_numa_find_nth_cpu(
    cpus: *const Cpumask,
    cpu: c_int,
    node: c_int,
) -> c_int {
    record(Stage::NthEntry);
    let nr_cpus = nr_cpu_ids();
    if cpus.is_null() || cpu < 0 || injected_failure(Stage::NthEntry) {
        return nr_cpus;
    }

    if node == NUMA_NO_NODE {
        record(Stage::NthNoNode);
        if injected_failure(Stage::NthNoNode) {
            return nr_cpus;
        }
        // SAFETY: The helper intersects the caller mask with online CPUs.
        return unsafe {
            bindings::rust_helper_sched_hotplug_nth_online(cpu as c_uint, cpus) as c_int
        };
    }

    let guard = rcu::read_lock();
    // SAFETY: The helper maps a possibly CPU-less node to a CPU node.
    let node = unsafe { bindings::rust_helper_sched_hotplug_nearest_cpu_node(node) };
    record(Stage::NthNearest);
    if injected_failure(Stage::NthNearest) {
        return nr_cpus;
    }
    // SAFETY: The helper uses RCU to observe the published mask table.
    if !unsafe { bindings::rust_helper_sched_hotplug_masks_present() } {
        record(Stage::NthReturn);
        drop(guard);
        return nr_cpus;
    }
    record(Stage::NthMasks);
    if injected_failure(Stage::NthMasks) {
        return nr_cpus;
    }

    // SAFETY: The helper reads the published topology level count.
    let levels = unsafe { bindings::rust_helper_sched_hotplug_numa_levels() };
    record(Stage::NthSearch);
    let plan = find_hop(levels.max(0) as c_uint, cpu as c_uint, |level| {
        // SAFETY: The mask table is live under the RCU read-side section.
        let mask = unsafe { bindings::rust_helper_sched_hotplug_mask(level, node) };
        if mask.is_null() {
            return None;
        }
        // SAFETY: Both masks are live and the source mask is caller-owned.
        Some(unsafe { bindings::rust_helper_sched_hotplug_weight_and(cpus, mask) })
    });

    let Some((hop, previous_weight)) = plan else {
        record(Stage::NthReturn);
        drop(guard);
        return nr_cpus;
    };

    // SAFETY: The selected hop is within the live mask table.
    let current = unsafe { bindings::rust_helper_sched_hotplug_mask(hop, node) };
    if current.is_null() {
        record(Stage::NthReturn);
        drop(guard);
        return nr_cpus;
    }

    let selected = if hop == 0 {
        // SAFETY: The selected mask is live and the caller mask is valid.
        unsafe { bindings::rust_helper_sched_hotplug_nth_and(cpu as c_uint, cpus, current) }
    } else {
        // SAFETY: The previous hop is in range because `hop > 0`.
        let previous = unsafe { bindings::rust_helper_sched_hotplug_mask(hop - 1, node) };
        if previous.is_null() {
            record(Stage::NthReturn);
            drop(guard);
            return nr_cpus;
        }
        // SAFETY: Rust preserves the original previous-hop subtraction.
        unsafe {
            bindings::rust_helper_sched_hotplug_nth_and_andnot(
                cpu as c_uint - previous_weight,
                cpus,
                current,
                previous,
            )
        }
    };
    record(Stage::NthSelect);
    record(Stage::NthReturn);
    record(Stage::Complete);
    selected as c_int
}

/// Releases an LLC identifier when no sibling CPU has the same identifier.
///
/// # Safety
///
/// The caller must provide a CPU identifier that is valid for scheduler
/// topology teardown.
#[export]
unsafe extern "C" fn sched_domains_free_llc_id(cpu: c_int) {
    record(Stage::FreeEntry);
    if injected_failure(Stage::FreeEntry) {
        return;
    }
    if injected_failure(Stage::FreeLock) {
        return;
    }

    // SAFETY: The scheduler-domain mutex is the topology mutation primitive.
    unsafe { bindings::sched_domains_mutex_lock() };
    record(Stage::FreeLock);

    // SAFETY: The helper reads the target CPU's per-CPU LLC identifier.
    let lid = unsafe { bindings::rust_helper_sched_hotplug_llc_id(cpu as c_uint) };
    record(Stage::FreeLid);
    if injected_failure(Stage::FreeLid) {
        // SAFETY: The lock was acquired by this function.
        unsafe { bindings::sched_domains_mutex_unlock() };
        record(Stage::FreeUnlock);
        return;
    }

    let mut sibling_owner = false;
    // SAFETY: The helper returns the architecture LLC mask for this CPU.
    let mask = unsafe { bindings::rust_helper_sched_hotplug_llc_mask(cpu as c_uint) };
    if !mask.is_null() {
        // SAFETY: `cpumask_next(-1, mask)` selects the first bit.
        let mut sibling = unsafe { bindings::cpumask_next(-1, mask) };
        while sibling < nr_cpu_ids() as c_uint {
            if sibling != cpu as c_uint {
                // SAFETY: The sibling is in the valid per-CPU identifier array.
                let sibling_lid = unsafe { bindings::rust_helper_sched_hotplug_llc_id(sibling) };
                if sibling_lid == lid {
                    sibling_owner = true;
                    break;
                }
            }
            // SAFETY: The previous CPU index is below `nr_cpu_ids`.
            sibling = unsafe { bindings::cpumask_next(sibling as c_int, mask) };
        }
    }
    record(Stage::FreeScan);
    if injected_failure(Stage::FreeScan) {
        // SAFETY: The lock was acquired by this function.
        unsafe { bindings::sched_domains_mutex_unlock() };
        record(Stage::FreeUnlock);
        return;
    }

    let decision = llc_decision(lid, nr_cpu_ids(), sibling_owner);
    if decision == LLC_NOOP || injected_failure(Stage::FreeOwner) {
        // SAFETY: The lock was acquired by this function.
        unsafe { bindings::sched_domains_mutex_unlock() };
        record(Stage::FreeUnlock);
        record(Stage::FreeReturn);
        record(Stage::Complete);
        return;
    }

    // SAFETY: The identifier was validated and the topology mutex is held.
    unsafe { bindings::rust_helper_sched_hotplug_set_llc_id(cpu as c_uint, -1) };
    record(Stage::FreeClearCurrent);

    if decision == LLC_RELEASE {
        // SAFETY: No sibling owns this identifier, and the topology mutex is
        // held.
        unsafe { bindings::rust_helper_sched_hotplug_clear_llc_slot(lid as c_uint) };
        record(Stage::FreeBitClear);
        // SAFETY: The helper reads the allocation bitmap high-water mark.
        let last = unsafe { bindings::rust_helper_sched_hotplug_last_llc_slot() };
        // SAFETY: The helper reads the topology high-water counter.
        let max_lid = unsafe { bindings::rust_helper_sched_hotplug_max_lid() };
        let adjusted = adjusted_max_lid(true, last as c_uint, max_lid);
        // SAFETY: Rust selected the new high-water value while holding the
        // topology mutex.
        unsafe {
            bindings::rust_helper_sched_hotplug_set_max_lid(adjusted);
        }
        record(Stage::FreeMax);
    }

    // SAFETY: The lock was acquired by this function.
    unsafe { bindings::sched_domains_mutex_unlock() };
    record(Stage::FreeUnlock);
    record(Stage::FreeReturn);
    record(Stage::Complete);
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_edge(node_cpu_weight: c_uint) -> bool {
    record(Stage::Complete);
    first_or_last_cpu(node_cpu_weight)
}

#[cfg(CONFIG_KUNIT)]
/// Exposes the production hop search to focused KUnit arithmetic cases.
///
/// # Safety
///
/// `weights` must point to at least `levels` readable values.
#[export]
unsafe extern "C" fn rust_sched_hotplug_test_find_hop(
    weights: *const c_uint,
    levels: c_uint,
    nth: c_uint,
) -> bindings::rust_sched_hotplug_hop_state {
    record(Stage::NthSearch);
    let plan = if weights.is_null() {
        None
    } else {
        find_hop(levels, nth, |level| {
            // SAFETY: The test caller provides `levels` weight entries.
            Some(unsafe { *weights.add(level as usize) })
        })
    };

    match plan {
        Some((hop, weight)) => bindings::rust_sched_hotplug_hop_state {
            found: true,
            hop: hop as c_int,
            weight,
        },
        None => bindings::rust_sched_hotplug_hop_state {
            found: false,
            hop: 0,
            weight: 0,
        },
    }
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_llc_decision(
    lid: c_int,
    nr_cpus: c_int,
    sibling_owner: bool,
) -> c_uint {
    record(Stage::FreeOwner);
    llc_decision(lid, nr_cpus, sibling_owner)
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_adjust_max_lid(
    released: bool,
    last: c_uint,
    max_lid: c_int,
) -> c_int {
    record(Stage::FreeMax);
    adjusted_max_lid(released, last, max_lid)
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_observe_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }

    record_index(stage);
    !injected_failure_index(stage)
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_hotplug_test_should_fail(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    injected_failure_index(stage)
}
