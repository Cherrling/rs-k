// SPDX-License-Identifier: GPL-2.0-only

//! Native memory-cgroup LRU state.
//!
//! Rust directly defines LRU statistic readers, statistic updates, v1 and v2
//! reparent transitions, zone LRU size accounting, and MGLRU generation
//! reparent and release transitions. C retains the memcg, lruvec, and
//! per-CPU-stat layouts, per-CPU updates, page statistics, rstat propagation,
//! node and zone iteration primitives, MGLRU lists, locks, and the complete
//! fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
use macros::export;

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Memcg = bindings::mem_cgroup;
type Lruvec = bindings::lruvec;
type Pgdata = bindings::pglist_data;
type NodeStat = bindings::node_stat_item;
type LruList = bindings::lru_list;

const PAGE_SIZE: c_long = bindings::PAGE_SIZE as c_long;
const NR_LRU_LISTS: usize = bindings::lru_list_LRU_UNEVICTABLE as usize + 1;
const NR_LRU_BASE: NodeStat = bindings::node_stat_item_NR_LRU_BASE;
const NR_SLAB_RECLAIMABLE_B: NodeStat = bindings::node_stat_item_NR_SLAB_RECLAIMABLE_B;
const NR_SLAB_UNRECLAIMABLE_B: NodeStat = bindings::node_stat_item_NR_SLAB_UNRECLAIMABLE_B;

const WARN_STATE: c_uint = bindings::RUST_MEMCG_LRU_WARN_STATE;
const WARN_MONOTONIC: c_uint = bindings::RUST_MEMCG_LRU_WARN_MONOTONIC;
const WARN_LOCAL: c_uint = bindings::RUST_MEMCG_LRU_WARN_LOCAL;
const WARN_MOD: c_uint = bindings::RUST_MEMCG_LRU_WARN_MOD;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Read = bindings::RUST_MEMCG_LRU_STAGE_READ,
    ReadNode = bindings::RUST_MEMCG_LRU_STAGE_READ_NODE,
    ReadState = bindings::RUST_MEMCG_LRU_STAGE_READ_STATE,
    Write = bindings::RUST_MEMCG_LRU_STAGE_WRITE,
    WriteIndex = bindings::RUST_MEMCG_LRU_STAGE_WRITE_INDEX,
    WriteCpu = bindings::RUST_MEMCG_LRU_STAGE_WRITE_CPU,
    WriteAccount = bindings::RUST_MEMCG_LRU_STAGE_WRITE_ACCOUNT,
    WriteRstat = bindings::RUST_MEMCG_LRU_STAGE_WRITE_RSTAT,
    ReparentV2 = bindings::RUST_MEMCG_LRU_STAGE_REPARENT_V2,
    ReparentState = bindings::RUST_MEMCG_LRU_STAGE_REPARENT_STATE,
    LruSize = bindings::RUST_MEMCG_LRU_STAGE_LRU_SIZE,
    LruSizeCheck = bindings::RUST_MEMCG_LRU_STAGE_LRU_SIZE_CHECK,
    #[cfg(CONFIG_LRU_GEN)]
    MglruReparent = bindings::RUST_MEMCG_LRU_STAGE_MGLRU_REPARENT,
    #[cfg(CONFIG_LRU_GEN)]
    MglruGeneration = bindings::RUST_MEMCG_LRU_STAGE_MGLRU_GENERATION,
    #[cfg(CONFIG_LRU_GEN)]
    MglruZone = bindings::RUST_MEMCG_LRU_STAGE_MGLRU_ZONE,
    #[cfg(CONFIG_LRU_GEN)]
    MglruRelease = bindings::RUST_MEMCG_LRU_STAGE_MGLRU_RELEASE,
    #[cfg(CONFIG_LRU_GEN)]
    MglruReleaseNode = bindings::RUST_MEMCG_LRU_STAGE_MGLRU_RELEASE_NODE,
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_MEMCG_LRU_STAGE_COUNT as usize;
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    if EXPECTED_TASK.load(Ordering::Acquire) != current {
        return false;
    }

    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        EXPECTED_TASK.store(0, Ordering::Release);
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn stat_index(idx: NodeStat) -> c_int {
    // SAFETY: The helper performs the retained memcg index lookup.
    unsafe { bindings::rust_helper_memcg_lru_stat_index(idx) }
}

#[inline]
fn warn_bad_stat(index: c_int, idx: NodeStat, kind: c_uint) -> bool {
    // SAFETY: The helper performs the retained diagnostic.
    unsafe { bindings::rust_helper_memcg_lru_warn_bad_stat(index, idx, kind) }
}

#[inline]
fn disabled() -> bool {
    // SAFETY: The helper reads the global memcg enable state.
    unsafe { bindings::rust_helper_memcg_lru_disabled() }
}

#[inline]
/// # Safety
///
/// `lruvec` must point to a live lruvec.
unsafe fn pgdat(lruvec: *mut Lruvec) -> *mut Pgdata {
    // SAFETY: The caller supplies a live lruvec.
    unsafe { bindings::rust_helper_memcg_lru_pgdat(lruvec) }
}

/// Reads one aggregated LRU statistic.
///
/// # Safety
///
/// `lruvec` must remain live for the duration of the call.
unsafe fn read_state(lruvec: *mut Lruvec, idx: NodeStat, kind: c_uint) -> c_ulong {
    record(Stage::Read);
    if injected_failure(Stage::Read) {
        return 0;
    }

    if disabled() {
        record(Stage::ReadNode);
        // SAFETY: The caller guarantees a live lruvec and therefore pgdat.
        let pgdat = unsafe { pgdat(lruvec) };
        return match kind {
            WARN_MONOTONIC =>
            // SAFETY: The pgdat remains live with the caller's lruvec.
            unsafe { bindings::rust_helper_memcg_lru_node_state_monotonic(pgdat, idx) },
            _ =>
            // SAFETY: The pgdat remains live with the caller's lruvec.
            unsafe { bindings::rust_helper_memcg_lru_node_state(pgdat, idx) },
        };
    }

    record(Stage::ReadState);
    let index = stat_index(idx);
    if warn_bad_stat(index, idx, kind) {
        return 0;
    }

    let value = match kind {
        WARN_LOCAL => {
            // SAFETY: The caller supplies a live lruvec and `index` passed validation.
            unsafe { bindings::rust_helper_memcg_lru_state_local(lruvec, index) }
        }
        _ => {
            // SAFETY: The caller supplies a live lruvec and `index` passed validation.
            unsafe { bindings::rust_helper_memcg_lru_state(lruvec, index) }
        }
    };

    #[cfg(CONFIG_SMP)]
    if kind != WARN_MONOTONIC && value < 0 {
        return 0;
    }

    value as c_ulong
}

/// Converts a byte statistic update to the page unit used by rstat.
fn state_val_in_pages(idx: NodeStat, value: c_long) -> c_long {
    // SAFETY: The helper performs the retained statistic-unit lookup.
    let unit = unsafe { bindings::rust_helper_memcg_lru_state_unit(idx as c_int) } as c_long;
    if value == 0 || unit == PAGE_SIZE {
        return value;
    }

    let magnitude = value.unsigned_abs() as u128;
    let scaled = magnitude * unit as u128 / PAGE_SIZE as u128;
    let pages = scaled.max(1) as c_long;
    if value < 0 {
        pages.wrapping_neg()
    } else {
        pages
    }
}

/// Applies one memcg and per-node LRU statistic update.
///
/// # Safety
///
/// `lruvec` must identify a live memcg node and the caller must preserve the
/// original memcg lifetime rules.
unsafe fn update_state(lruvec: *mut Lruvec, idx: NodeStat, value: c_long) {
    record(Stage::Write);
    if injected_failure(Stage::Write) {
        return;
    }

    record(Stage::WriteIndex);
    let index = stat_index(idx);
    if warn_bad_stat(index, idx, WARN_MOD) {
        return;
    }

    // SAFETY: The caller supplies a live lruvec.
    let pn = unsafe { bindings::rust_helper_memcg_lru_pn(lruvec) };
    // SAFETY: The helper reads the owning memcg from a live node.
    let memcg = unsafe { bindings::rust_helper_memcg_lru_pn_memcg(pn) };

    record(Stage::WriteCpu);
    // SAFETY: This pins the current CPU until the matching put below.
    let cpu = unsafe { bindings::rust_helper_memcg_lru_get_cpu() };

    record(Stage::WriteAccount);
    // SAFETY: The memcg remains live under its caller-provided reference.
    unsafe { bindings::rust_helper_memcg_lru_add_vmstate(memcg, index, value) };
    // SAFETY: The node belongs to the live memcg and the CPU remains pinned.
    unsafe { bindings::rust_helper_memcg_lru_add_state(pn, index, value) };

    let pages = state_val_in_pages(idx, value);
    record(Stage::WriteRstat);
    // SAFETY: The memcg remains live and the CPU is pinned.
    unsafe { bindings::rust_helper_memcg_lru_rstat_updated(memcg, pages, cpu) };
    // SAFETY: The tracepoint observes the same live memcg and normalized value.
    unsafe { bindings::rust_helper_memcg_lru_trace(memcg, idx, pages) };

    // SAFETY: This releases the CPU pin acquired above.
    unsafe { bindings::rust_helper_memcg_lru_put_cpu() };
}

type StateUpdater = unsafe fn(*mut Lruvec, NodeStat, c_long);

/// Transfers one non-hierarchical statistic between two LRU vectors.
///
/// # Safety
///
/// Both LRU vectors and their owners must remain live for the duration.
unsafe fn reparent_one(
    child: *mut Lruvec,
    parent: *mut Lruvec,
    idx: NodeStat,
    update: StateUpdater,
) {
    // SAFETY: The caller supplies a live child LRU vector.
    let value = unsafe { read_state(child, idx, WARN_LOCAL) };
    // SAFETY: The supplied updater preserves the caller's lifetime contract.
    unsafe { update(child, idx, value.wrapping_neg() as c_long) };
    // SAFETY: The supplied updater preserves the caller's lifetime contract.
    unsafe { update(parent, idx, value as c_long) };
}

/// Reparents one non-hierarchical statistic across all NUMA nodes.
///
/// # Safety
///
/// Both memcgs must remain live and the caller must preserve the original
/// reparenting and lru-lock contract.
unsafe fn reparent_stat(memcg: *mut Memcg, parent: *mut Memcg, idx: NodeStat) {
    // SAFETY: The helper reports the retained node-table bound.
    let node_count = unsafe { bindings::rust_helper_memcg_lru_node_count() };
    for nid in 0..node_count {
        // SAFETY: The node index is below the retained node-table bound.
        if !unsafe { bindings::rust_helper_memcg_lru_node_possible(nid) } {
            continue;
        }

        // SAFETY: The node index was checked against the live node table.
        let pgdat = unsafe { bindings::rust_helper_memcg_lru_node_data(nid as c_int) };
        // SAFETY: Both memcgs are live and have node information for this node.
        let child = unsafe { bindings::rust_helper_memcg_lru_memcg_lruvec(memcg, pgdat) };
        // SAFETY: Both memcgs are live and have node information for this node.
        let parent = unsafe { bindings::rust_helper_memcg_lru_memcg_lruvec(parent, pgdat) };
        // SAFETY: Both LRU vectors remain live for this reparent transition.
        unsafe { reparent_one(child, parent, idx, update_state) };
    }
}

/// Reads an aggregated LRU statistic.
///
/// # Safety
///
/// `lruvec` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn lruvec_page_state(lruvec: *mut Lruvec, idx: NodeStat) -> c_ulong {
    // SAFETY: The caller guarantees a live LRU vector.
    unsafe { read_state(lruvec, idx, WARN_STATE) }
}

/// Reads an aggregated LRU statistic without clamping negative values.
///
/// # Safety
///
/// `lruvec` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn lruvec_page_state_monotonic(lruvec: *mut Lruvec, idx: NodeStat) -> c_ulong {
    // SAFETY: The caller guarantees a live LRU vector.
    unsafe { read_state(lruvec, idx, WARN_MONOTONIC) }
}

/// Reads a non-hierarchical LRU statistic.
///
/// # Safety
///
/// `lruvec` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn lruvec_page_state_local(lruvec: *mut Lruvec, idx: NodeStat) -> c_ulong {
    // SAFETY: The caller guarantees a live LRU vector.
    unsafe { read_state(lruvec, idx, WARN_LOCAL) }
}

/// Updates the memcg and per-node LRU statistics.
///
/// # Safety
///
/// `lruvec` must remain live and its owning memcg must satisfy the original
/// reference and locking contract.
#[no_mangle]
unsafe extern "C" fn mod_memcg_lruvec_state(lruvec: *mut Lruvec, idx: NodeStat, value: c_int) {
    // SAFETY: The caller supplies a live LRU vector.
    let original_pn = unsafe { bindings::rust_helper_memcg_lru_pn(lruvec) };
    // SAFETY: The helper reads the owning memcg from a live node.
    let mut memcg = unsafe { bindings::rust_helper_memcg_lru_pn_memcg(original_pn) };
    let mut rcu_locked = false;

    // SAFETY: The helper reads the memcg CSS lifecycle state.
    if unsafe { bindings::rust_helper_memcg_lru_is_dying(memcg) } {
        // SAFETY: This protects the forced ancestry walk below.
        unsafe { bindings::rust_helper_memcg_lru_rcu_read_lock() };
        rcu_locked = true;

        loop {
            // SAFETY: RCU keeps the dying memcg and its parent stable.
            if !unsafe { bindings::rust_helper_memcg_lru_is_dying(memcg) } {
                break;
            }
            // SAFETY: A dying memcg has a parent while RCU is held.
            memcg = unsafe { bindings::rust_helper_memcg_lru_parent(memcg) };
        }
    }

    // SAFETY: The lruvec is live and identifies its pgdat.
    // SAFETY: The retained helper reads the live pgdat node identifier.
    let nid = unsafe { bindings::rust_helper_memcg_lru_pgdat_node(lruvec) };
    // SAFETY: The selected live memcg owns node information for this node.
    let pn = unsafe { bindings::rust_helper_memcg_lru_memcg_pn(memcg, nid) };
    // SAFETY: The node's lruvec is embedded in this memcg node.
    let target = unsafe { core::ptr::addr_of_mut!((*pn).lruvec) };
    // SAFETY: The selected memcg node and lruvec remain live.
    unsafe { update_state(target, idx, value as c_long) };

    if rcu_locked {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_memcg_lru_rcu_read_unlock() };
    }
}

/// Reparents one non-hierarchical statistic across all NUMA nodes.
///
/// # Safety
///
/// Both memcgs must remain live and the caller must preserve the original
/// reparenting and lru-lock contract.
#[no_mangle]
unsafe extern "C" fn reparent_memcg_lruvec_state_local(
    memcg: *mut Memcg,
    parent: *mut Memcg,
    idx: c_int,
) {
    record(Stage::ReparentState);
    if injected_failure(Stage::ReparentState) {
        return;
    }

    // SAFETY: The caller supplies the original reparenting lifetime contract.
    unsafe { reparent_stat(memcg, parent, idx as NodeStat) };
}

/// Reparents all cgroup-v2 non-hierarchical LRU statistics.
///
/// # Safety
///
/// Both memcgs must remain live and the caller must preserve the original
/// reparenting and lru-lock contract.
#[no_mangle]
unsafe extern "C" fn rust_memcg_lru_reparent_v2(memcg: *mut Memcg, parent: *mut Memcg) {
    record(Stage::ReparentV2);
    if injected_failure(Stage::ReparentV2) {
        return;
    }

    for lru in 0..NR_LRU_LISTS {
        // SAFETY: The caller supplies the original reparenting contract.
        unsafe { reparent_stat(memcg, parent, NR_LRU_BASE + lru as NodeStat) };
    }
    // SAFETY: The caller supplies the original reparenting contract.
    unsafe {
        reparent_stat(memcg, parent, NR_SLAB_RECLAIMABLE_B);
        reparent_stat(memcg, parent, NR_SLAB_UNRECLAIMABLE_B);
    }
}

#[cfg(CONFIG_MEMCG_V1)]
/// Reparents all cgroup-v1 non-hierarchical LRU statistics.
///
/// # Safety
///
/// Both memcgs must remain live and the caller must preserve the original
/// reparenting and lru-lock contract.
#[no_mangle]
unsafe extern "C" fn reparent_memcg1_lruvec_state_local(memcg: *mut Memcg, parent: *mut Memcg) {
    for idx in 0..NR_LRU_LISTS {
        // SAFETY: The caller supplies the original reparenting contract.
        unsafe { reparent_stat(memcg, parent, idx as NodeStat) };
    }
}

/// Adds or removes pages from one zone and LRU size.
///
/// # Safety
///
/// The caller must hold the lruvec lock and `lruvec` must remain live.
#[no_mangle]
unsafe extern "C" fn mem_cgroup_update_lru_size(
    lruvec: *mut Lruvec,
    lru: LruList,
    zid: c_int,
    nr_pages: c_long,
) {
    record(Stage::LruSize);
    if injected_failure(Stage::LruSize) || disabled() {
        return;
    }

    // SAFETY: The caller supplies a live LRU vector.
    let pn = unsafe { bindings::rust_helper_memcg_lru_pn(lruvec) };
    if nr_pages < 0 {
        // SAFETY: The caller holds the lru lock for this live node.
        let size = unsafe { bindings::rust_helper_memcg_lru_zone_size(pn, lru, zid) };
        // SAFETY: The caller holds the lru lock for this live node.
        unsafe {
            bindings::rust_helper_memcg_lru_set_zone_size(pn, lru, zid, size.wrapping_add(nr_pages))
        };
    }

    // SAFETY: The caller holds the lru lock for this live node.
    let size = unsafe { bindings::rust_helper_memcg_lru_zone_size(pn, lru, zid) };
    record(Stage::LruSizeCheck);
    // SAFETY: The helpers inspect and diagnose the locked zone size.
    if unsafe { bindings::rust_helper_memcg_lru_size_underflow(lruvec, lru, nr_pages, size) } {
        // SAFETY: This preserves the original VM_BUG_ON invariant.
        unsafe { bindings::rust_helper_memcg_lru_size_bug() };
        // SAFETY: The caller holds the lru lock for this live node.
        unsafe { bindings::rust_helper_memcg_lru_set_zone_size(pn, lru, zid, 0) };
    }

    if nr_pages > 0 {
        // SAFETY: The caller holds the lru lock for this live node.
        let size = unsafe { bindings::rust_helper_memcg_lru_zone_size(pn, lru, zid) };
        // SAFETY: The caller holds the lru lock for this live node.
        unsafe {
            bindings::rust_helper_memcg_lru_set_zone_size(pn, lru, zid, size.wrapping_add(nr_pages))
        };
    }
}

#[cfg(CONFIG_LRU_GEN)]
const MAX_NR_GENS: usize = bindings::RUST_MEMCG_LRU_MAX_NR_GENS as usize;
#[cfg(CONFIG_LRU_GEN)]
const ANON_AND_FILE: usize = bindings::RUST_MEMCG_LRU_ANON_AND_FILE as usize;
#[cfg(CONFIG_LRU_GEN)]
const MAX_NR_ZONES: usize = bindings::RUST_MEMCG_LRU_MAX_NR_ZONES as usize;
#[cfg(CONFIG_LRU_GEN)]
const MEMCG_NR_GENS: c_int = bindings::RUST_MEMCG_LRU_MEMCG_NR_GENS as c_int;
#[cfg(CONFIG_LRU_GEN)]
const LRU_ACTIVE: LruList = bindings::RUST_MEMCG_LRU_ACTIVE;
#[cfg(CONFIG_LRU_GEN)]
const LRU_INACTIVE_FILE: LruList = bindings::lru_list_LRU_INACTIVE_FILE;

#[cfg(CONFIG_LRU_GEN)]
type ActiveUpdater = unsafe fn(*mut Lruvec, LruList, c_int, c_long);

#[cfg(CONFIG_LRU_GEN)]
#[inline]
/// # Safety
///
/// `lruvec` must point to a live lruvec with initialized MGLRU state.
unsafe fn generation_count(lruvec: *mut Lruvec, type_index: c_int) -> usize {
    // SAFETY: The caller supplies a live lruvec.
    let max_seq = unsafe { bindings::rust_helper_memcg_lru_max_seq(lruvec) };
    // SAFETY: The caller supplies a live lruvec and valid type index.
    let min_seq = unsafe { bindings::rust_helper_memcg_lru_min_seq(lruvec, type_index) };
    (max_seq.wrapping_sub(min_seq).wrapping_add(1)) as usize
}

#[cfg(CONFIG_LRU_GEN)]
#[inline]
/// # Safety
///
/// `lruvec` must point to a live lruvec with initialized MGLRU state.
unsafe fn lru_gen_active(lruvec: *mut Lruvec, gen: c_int) -> bool {
    // SAFETY: The caller supplies a live lruvec and generation index.
    unsafe { bindings::rust_helper_memcg_lru_gen_active(lruvec, gen) }
}

#[cfg(CONFIG_LRU_GEN)]
#[inline]
/// # Safety
///
/// The caller must hold the lru lock and both LRU vectors must remain live.
unsafe fn update_lru_size(lruvec: *mut Lruvec, lru: LruList, zid: c_int, nr_pages: c_long) {
    // SAFETY: The caller holds the required lru lock.
    unsafe { bindings::rust_helper_memcg_lru_update_size(lruvec, lru, zid, nr_pages) };
}

#[cfg(CONFIG_LRU_GEN)]
/// Reparents one generation between two MGLRU vectors.
///
/// # Safety
///
/// The caller must hold the original reparenting locks and keep both vectors
/// live for the duration.
unsafe fn reparent_generation(
    child: *mut Lruvec,
    parent: *mut Lruvec,
    zid: c_int,
    type_index: c_int,
    update: ActiveUpdater,
) {
    record(Stage::MglruGeneration);
    // SAFETY: The caller supplies a live child lruvec.
    let generations = unsafe { generation_count(child, type_index) };
    for offset in 0..generations {
        // SAFETY: The caller supplies live LRU vectors.
        let max_seq = unsafe { bindings::rust_helper_memcg_lru_max_seq(child) };
        let gen = max_seq.wrapping_sub(offset as c_ulong) as usize % MAX_NR_GENS;
        // SAFETY: The generated slot is in range and both vectors are live.
        let nr_pages = unsafe {
            bindings::rust_helper_memcg_lru_gen_pages(child, gen as c_int, type_index, zid)
        };
        // SAFETY: The generated slot is valid in both live vectors.
        let child_active = unsafe { lru_gen_active(child, gen as c_int) };
        // SAFETY: The generated slot is valid in both live vectors.
        let parent_active = unsafe { lru_gen_active(parent, gen as c_int) };

        // SAFETY: Both generation lists belong to the live vectors.
        unsafe {
            bindings::rust_helper_memcg_lru_splice(child, parent, gen as c_int, type_index, zid)
        };
        // SAFETY: The generated slot is valid in the live child vector.
        unsafe {
            bindings::rust_helper_memcg_lru_set_gen_pages(child, gen as c_int, type_index, zid, 0)
        };
        // SAFETY: The generated slot is valid in the live parent vector.
        let parent_pages = unsafe {
            bindings::rust_helper_memcg_lru_gen_pages(parent, gen as c_int, type_index, zid)
        };
        // SAFETY: The generated slot is valid in the live parent vector.
        unsafe {
            bindings::rust_helper_memcg_lru_set_gen_pages(
                parent,
                gen as c_int,
                type_index,
                zid,
                parent_pages.wrapping_add(nr_pages),
            )
        };

        if child_active != parent_active {
            let mut lru = type_index as LruList * LRU_INACTIVE_FILE;
            if child_active {
                lru += LRU_ACTIVE;
            }
            // SAFETY: The caller supplies the active-size updater.
            unsafe { update(child, lru, zid, nr_pages.wrapping_neg()) };

            lru = type_index as LruList * LRU_INACTIVE_FILE;
            if parent_active {
                lru += LRU_ACTIVE;
            }
            // SAFETY: The caller supplies the active-size updater.
            unsafe { update(parent, lru, zid, nr_pages) };
        }
    }
}

#[cfg(CONFIG_LRU_GEN)]
/// Reparents both MGLRU types for one zone.
///
/// # Safety
///
/// The caller must hold the original reparenting locks and keep both vectors
/// live for the duration.
unsafe fn reparent_zone(
    child: *mut Lruvec,
    parent: *mut Lruvec,
    zid: c_int,
    update: ActiveUpdater,
) {
    record(Stage::MglruZone);
    for type_index in 0..ANON_AND_FILE {
        // SAFETY: Both vectors are live and `type_index` is valid.
        unsafe { reparent_generation(child, parent, zid, type_index as c_int, update) };
    }
}

#[cfg(CONFIG_LRU_GEN)]
/// Reparents all MGLRU generation and zone-size state for one memcg node.
///
/// # Safety
///
/// Both memcgs must remain live and the caller must hold the original
/// reparenting locks.
#[no_mangle]
unsafe extern "C" fn lru_gen_reparent_memcg(memcg: *mut Memcg, parent: *mut Memcg, nid: c_int) {
    record(Stage::MglruReparent);
    if injected_failure(Stage::MglruReparent) {
        return;
    }

    // SAFETY: Both memcgs are live and have state for this node.
    let child = unsafe { bindings::rust_helper_memcg_lru_get_lruvec(memcg, nid) };
    // SAFETY: Both memcgs are live and have state for this node.
    let parent = unsafe { bindings::rust_helper_memcg_lru_get_lruvec(parent, nid) };
    // SAFETY: The node index is valid for the live node table.
    let pgdat = unsafe { bindings::rust_helper_memcg_lru_node_data(nid) };

    for zid in 0..MAX_NR_ZONES {
        // SAFETY: The live pgdat owns this zone slot.
        if !unsafe { bindings::rust_helper_memcg_lru_zone_managed(pgdat, zid as c_int) } {
            continue;
        }
        // SAFETY: Both LRU vectors and the zone remain live.
        unsafe { reparent_zone(child, parent, zid as c_int, update_lru_size) };
    }

    for lru in 0..NR_LRU_LISTS {
        for zid in 0..MAX_NR_ZONES {
            // SAFETY: The live pgdat owns this zone slot.
            if !unsafe { bindings::rust_helper_memcg_lru_zone_managed(pgdat, zid as c_int) } {
                continue;
            }
            // SAFETY: The child LRU vector remains live.
            let size = unsafe {
                bindings::rust_helper_memcg_lru_zone_lru_size(child, lru as LruList, zid as c_int)
            };
            if size == 0 {
                continue;
            }

            // SAFETY: The caller holds the original reparenting lru locks.
            unsafe {
                mem_cgroup_update_lru_size(parent, lru as LruList, zid as c_int, size as c_long)
            };
            // SAFETY: The caller holds the original reparenting lru locks.
            unsafe {
                mem_cgroup_update_lru_size(
                    child,
                    lru as LruList,
                    zid as c_int,
                    (size as c_long).wrapping_neg(),
                )
            };
        }
    }
}

#[cfg(CONFIG_LRU_GEN)]
/// Releases one MGLRU generation-list entry.
///
/// # Safety
///
/// `pgdat` and `lruvec` must remain live for the duration.
unsafe fn release_lruvec(pgdat: *mut Pgdata, lruvec: *mut Lruvec) {
    // SAFETY: The caller supplies live node state.
    unsafe { bindings::rust_helper_memcg_lru_lock(pgdat) };
    // SAFETY: The lruvec and its generation list remain live under the lock.
    if !unsafe { bindings::rust_helper_memcg_lru_unhashed(lruvec) } {
        // SAFETY: The lruvec is hashed and protected by the memcg LRU lock.
        let gen = unsafe { bindings::rust_helper_memcg_lru_gen(lruvec) };
        // SAFETY: The lruvec is hashed and protected by the memcg LRU lock.
        unsafe { bindings::rust_helper_memcg_lru_del_init(lruvec) };
        // SAFETY: The generation index came from the live lruvec.
        let count = unsafe { bindings::rust_helper_memcg_lru_dec_memcg(pgdat, gen) };
        // SAFETY: The memcg LRU sequence is protected by the same lock.
        let seq = unsafe { bindings::rust_helper_memcg_lru_seq(pgdat) };
        if count == 0 && gen == seq % MEMCG_NR_GENS {
            // SAFETY: The memcg LRU sequence is protected by the same lock.
            unsafe { bindings::rust_helper_memcg_lru_set_seq(pgdat, seq.wrapping_add(1)) };
        }
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_memcg_lru_unlock(pgdat) };
}

#[cfg(CONFIG_LRU_GEN)]
/// Releases all MGLRU generation-list entries for one memcg.
///
/// # Safety
///
/// `memcg` must satisfy the original release lifetime contract.
#[no_mangle]
unsafe extern "C" fn lru_gen_release_memcg(memcg: *mut Memcg) {
    record(Stage::MglruRelease);
    if injected_failure(Stage::MglruRelease) {
        return;
    }

    // SAFETY: The helper reports the retained node-table bound.
    let node_count = unsafe { bindings::rust_helper_memcg_lru_node_count() };
    for nid in 0..node_count {
        // SAFETY: The node index is below the retained node-table bound.
        if !unsafe { bindings::rust_helper_memcg_lru_node_possible(nid) } {
            continue;
        }
        record(Stage::MglruReleaseNode);
        // SAFETY: The node index was checked against the live node table.
        let pgdat = unsafe { bindings::rust_helper_memcg_lru_node_data(nid as c_int) };
        // SAFETY: The memcg is live for this release transition.
        let lruvec = unsafe { bindings::rust_helper_memcg_lru_get_lruvec(memcg, nid as c_int) };
        // SAFETY: Both the node and lruvec remain live for this release.
        unsafe { release_lruvec(pgdat, lruvec) };
    }
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_lru_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_lru_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_lru_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_lru_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_lru_test_normalize(idx: NodeStat, value: c_long) -> c_long {
    state_val_in_pages(idx, value)
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
/// Adds one value to an isolated test statistic.
///
/// # Safety
///
/// `lruvec` must point to a live test LRU vector with writable statistics.
unsafe fn update_test_state(lruvec: *mut Lruvec, idx: NodeStat, value: c_long) {
    let index = stat_index(idx);
    // SAFETY: The test fixture supplies a live lruvec.
    let old = unsafe { bindings::rust_helper_memcg_lru_state_local(lruvec, index) };
    // SAFETY: The test fixture supplies a writable live lruvec.
    unsafe {
        bindings::rust_helper_memcg_lru_set_state_local(lruvec, index, old.wrapping_add(value))
    };
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
/// Reparents one isolated statistic pair for the native test.
///
/// # Safety
///
/// Both pointers must identify live test LRU vectors.
#[export]
unsafe extern "C" fn rust_memcg_lru_test_reparent_pair(
    child: *mut Lruvec,
    parent: *mut Lruvec,
    idx: NodeStat,
) {
    record(Stage::ReparentState);
    // SAFETY: The test supplies live isolated LRU vectors.
    unsafe { reparent_one(child, parent, idx, update_test_state) };
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[cfg(CONFIG_LRU_GEN)]
unsafe fn update_test_size(lruvec: *mut Lruvec, lru: LruList, zid: c_int, value: c_long) {
    // SAFETY: The test supplies a live isolated LRU vector.
    let old = unsafe { bindings::rust_memcg_lru_test_active_size(lruvec, lru, zid) };
    // SAFETY: The test supplies a writable isolated LRU vector.
    unsafe {
        bindings::rust_memcg_lru_test_set_active_size(lruvec, lru, zid, old.wrapping_add(value))
    };
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[cfg(CONFIG_LRU_GEN)]
/// Reparents one isolated MGLRU generation pair for the native test.
///
/// # Safety
///
/// Both pointers must identify live test LRU vectors.
#[export]
unsafe extern "C" fn rust_memcg_lru_test_reparent_generation(
    child: *mut Lruvec,
    parent: *mut Lruvec,
    zid: c_int,
    type_index: c_int,
) {
    // SAFETY: The test supplies live isolated LRU vectors.
    unsafe { reparent_generation(child, parent, zid, type_index, update_test_size) };
}

#[cfg(CONFIG_MEMCG_LRU_STATE_KUNIT_TEST)]
#[cfg(CONFIG_LRU_GEN)]
/// Releases one isolated MGLRU entry for the native test.
///
/// # Safety
///
/// Both pointers must identify live isolated test state.
#[export]
unsafe extern "C" fn rust_memcg_lru_test_release_one(pgdat: *mut Pgdata, lruvec: *mut Lruvec) {
    record(Stage::MglruRelease);
    // SAFETY: The test supplies live isolated node state.
    unsafe { release_lruvec(pgdat, lruvec) };
}
