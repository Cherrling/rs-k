// SPDX-License-Identifier: GPL-2.0-only

//! Native folio migration state machine.
//!
//! Rust owns page-list partitioning, huge and ordinary folio retries, batch
//! sizing, source and destination lock policy, writeback handling, reverse-map
//! unmap selection, migration-info encoding, move and rollback order,
//! deferred-split restoration, per-pass statistics, tracing, and final list
//! cleanup. C retains folio, list, anon_vma, address-space, and callback
//! layouts. C also retains locks, flags, references, page-table and rmap
//! transactions, allocation and filesystem move callbacks, writeback waits,
//! hugetlb hardware serialization, counters, trace-point delivery, and the
//! complete fallback.

// The helpers document their callers' migration and locking invariants next to
// each call. Clippy cannot model those kernel contracts.
#![allow(clippy::unnecessary_safety_comment)]
#![allow(clippy::too_many_arguments)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AnonVma = bindings::anon_vma;
type AddressSpace = bindings::address_space;
type Folio = bindings::folio;
type ListHead = bindings::list_head;
type Mode = bindings::migrate_mode;
type Reason = bindings::migrate_reason;
type NewFolio = unsafe extern "C" fn(*mut Folio, usize) -> *mut Folio;
type PutFolio = unsafe extern "C" fn(*mut Folio, usize);

const MIGRATE_ASYNC: Mode = bindings::migrate_mode_MIGRATE_ASYNC;
const MIGRATE_SYNC_LIGHT: Mode = bindings::migrate_mode_MIGRATE_SYNC_LIGHT;
const MIGRATE_SYNC: Mode = bindings::migrate_mode_MIGRATE_SYNC;

const MR_LONGTERM_PIN: Reason = bindings::migrate_reason_MR_LONGTERM_PIN;
const MR_NUMA_MISPLACED: Reason = bindings::migrate_reason_MR_NUMA_MISPLACED;

const WAS_MAPPED: c_int = bindings::RUST_FOLIO_MIGRATION_WAS_MAPPED as c_int;
const WAS_MLOCKED: c_int = bindings::RUST_FOLIO_MIGRATION_WAS_MLOCKED as c_int;
const OLD_STATES: usize = bindings::RUST_FOLIO_MIGRATION_OLD_STATES as usize;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);

const MAX_PAGES_RETRY: usize = 10;
const MAX_ASYNC_RETRY: usize = 3;
const MAX_SYNC_RETRY: usize = MAX_PAGES_RETRY - MAX_ASYNC_RETRY;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    HugeSupport = bindings::RUST_FOLIO_MIG_HUGE_SUPPORT,
    HugeLastRef = bindings::RUST_FOLIO_MIG_HUGE_LAST_REF,
    HugeAlloc = bindings::RUST_FOLIO_MIG_HUGE_ALLOC,
    HugeSrcLock = bindings::RUST_FOLIO_MIG_HUGE_SRC_LOCK,
    HugeDstLock = bindings::RUST_FOLIO_MIG_HUGE_DST_LOCK,
    HugeMove = bindings::RUST_FOLIO_MIG_HUGE_MOVE,
    BatchSplit = bindings::RUST_FOLIO_MIG_BATCH_SPLIT,
    BatchLastRef = bindings::RUST_FOLIO_MIG_BATCH_LAST_REF,
    UnmapAlloc = bindings::RUST_FOLIO_MIG_UNMAP_ALLOC,
    UnmapSrcLock = bindings::RUST_FOLIO_MIG_UNMAP_SRC_LOCK,
    UnmapWriteback = bindings::RUST_FOLIO_MIG_UNMAP_WRITEBACK,
    UnmapAnonVma = bindings::RUST_FOLIO_MIG_UNMAP_ANON_VMA,
    UnmapDstLock = bindings::RUST_FOLIO_MIG_UNMAP_DST_LOCK,
    UnmapMovable = bindings::RUST_FOLIO_MIG_UNMAP_MOVABLE,
    UnmapPrivate = bindings::RUST_FOLIO_MIG_UNMAP_PRIVATE,
    UnmapMapped = bindings::RUST_FOLIO_MIG_UNMAP_MAPPED,
    MoveExtract = bindings::RUST_FOLIO_MIG_MOVE_EXTRACT,
    MoveMovable = bindings::RUST_FOLIO_MIG_MOVE_MOVABLE,
    MoveMapping = bindings::RUST_FOLIO_MIG_MOVE_MAPPING,
    MoveDeferred = bindings::RUST_FOLIO_MIG_MOVE_DEFERRED,
    MoveLru = bindings::RUST_FOLIO_MIG_MOVE_LRU,
    MovePtes = bindings::RUST_FOLIO_MIG_MOVE_PTES,
    MoveFinish = bindings::RUST_FOLIO_MIG_MOVE_FINISH,
    UndoSrc = bindings::RUST_FOLIO_MIG_UNDO_SRC,
    UndoDst = bindings::RUST_FOLIO_MIG_UNDO_DST,
    Outer = bindings::RUST_FOLIO_MIG_OUTER,
    HugeDone = bindings::RUST_FOLIO_MIG_HUGE_DONE,
}

#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_FOLIO_MIG_STAGE_COUNT as usize;
#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_FOLIO_MIGRATION_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes focused test-only failure state.
    if unsafe { bindings::rust_helper_folio_mig_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_FOLIO_MIGRATION_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[derive(Clone, Copy)]
struct Stats {
    nr_succeeded: c_int,
    nr_failed_pages: c_int,
    nr_thp_succeeded: c_int,
    nr_thp_failed: c_int,
    nr_thp_split: c_int,
    nr_split: c_int,
}

impl Stats {
    const fn new() -> Self {
        Self {
            nr_succeeded: 0,
            nr_failed_pages: 0,
            nr_thp_succeeded: 0,
            nr_thp_failed: 0,
            nr_thp_split: 0,
            nr_split: 0,
        }
    }
}

#[inline]
fn max_batched() -> usize {
    // SAFETY: The helper returns compile-time migration constants.
    unsafe { bindings::rust_helper_folio_mig_max_batched() as usize }
}

#[inline]
fn current_memalloc() -> bool {
    // SAFETY: The helper reads the current task's PF_MEMALLOC state.
    unsafe { bindings::rust_helper_folio_mig_current_memalloc() }
}

#[inline]
fn cond_resched() {
    // SAFETY: The caller is in migration context and may yield.
    unsafe { bindings::rust_helper_folio_mig_cond_resched() };
}

#[inline]
fn cond_resched_tasks_rcu_qs() {
    // SAFETY: The caller is in migration context and may report a quiescent state.
    unsafe { bindings::rust_helper_folio_mig_cond_resched_tasks_rcu_qs() };
}

#[inline]
fn thp_supported() -> bool {
    // SAFETY: The helper reads the architecture and THP migration policy.
    unsafe { bindings::rust_helper_folio_mig_thp_supported() }
}

#[inline]
fn huge_supported(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live hugetlb folio.
    unsafe { bindings::rust_helper_folio_mig_huge_supported(folio) }
}

#[inline]
fn warn_batch_mode(mode: Mode, empty: bool, singular: bool) {
    // SAFETY: The helper emits the original batching diagnostic.
    unsafe { bindings::rust_helper_folio_mig_warn_batch_mode(mode, empty, singular) };
}

#[inline]
fn first_folio(head: *mut ListHead) -> *mut Folio {
    // SAFETY: The caller owns the list and its contents.
    unsafe { bindings::rust_helper_folio_mig_first_folio(head) }
}

#[inline]
fn next_folio(head: *mut ListHead, folio: *mut Folio) -> *mut Folio {
    // SAFETY: The caller owns `head` and `folio` is currently on that list.
    unsafe { bindings::rust_helper_folio_mig_next_folio(head, folio) }
}

#[inline]
fn prev_lru(folio: *mut Folio) -> *mut ListHead {
    // SAFETY: The caller owns a linked destination folio.
    unsafe { bindings::rust_helper_folio_mig_prev_lru(folio) }
}

#[inline]
fn list_empty(head: *mut ListHead) -> bool {
    // SAFETY: The caller provides a live list head.
    unsafe { bindings::rust_helper_folio_mig_list_empty(head) }
}

#[inline]
fn list_singular(head: *mut ListHead) -> bool {
    // SAFETY: The caller provides a live list head.
    unsafe { bindings::rust_helper_folio_mig_list_singular(head) }
}

#[inline]
fn list_init(head: *mut ListHead) {
    // SAFETY: The caller provides uninitialized list storage.
    unsafe { bindings::rust_helper_folio_mig_list_init(head) };
}

#[inline]
fn list_add(folio: *mut Folio, head: *mut ListHead) {
    // SAFETY: The caller owns `folio` and provides a linked insertion point.
    unsafe { bindings::rust_helper_folio_mig_list_add(folio, head) };
}

#[inline]
fn list_add_tail(folio: *mut Folio, head: *mut ListHead) {
    // SAFETY: The caller owns `folio` and the destination list.
    unsafe { bindings::rust_helper_folio_mig_list_add_tail(folio, head) };
}

#[inline]
fn list_move(folio: *mut Folio, head: *mut ListHead) {
    // SAFETY: The caller owns the source and destination lists.
    unsafe { bindings::rust_helper_folio_mig_list_move(folio, head) };
}

#[inline]
fn list_move_tail(folio: *mut Folio, head: *mut ListHead) {
    // SAFETY: The caller owns the source and destination lists.
    unsafe { bindings::rust_helper_folio_mig_list_move_tail(folio, head) };
}

#[inline]
fn list_del(folio: *mut Folio) {
    // SAFETY: The caller owns a linked folio.
    unsafe { bindings::rust_helper_folio_mig_list_del(folio) };
}

#[inline]
fn list_splice(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller owns both lists and transfers their entries.
    unsafe { bindings::rust_helper_folio_mig_list_splice(list, head) };
}

#[inline]
fn list_splice_tail(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller owns both lists and transfers their entries.
    unsafe { bindings::rust_helper_folio_mig_list_splice_tail(list, head) };
}

#[inline]
fn list_splice_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller owns both lists and transfers their entries.
    unsafe { bindings::rust_helper_folio_mig_list_splice_init(list, head) };
}

#[inline]
fn list_splice_tail_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller owns both lists and transfers their entries.
    unsafe { bindings::rust_helper_folio_mig_list_splice_tail_init(list, head) };
}

#[inline]
fn list_cut_through(list: *mut ListHead, head: *mut ListHead, last: *mut Folio) {
    // SAFETY: `last` is on `head` and marks the final transferred entry.
    unsafe { bindings::rust_helper_folio_mig_list_cut_through(list, head, last) };
}

#[inline]
fn test_hugetlb(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_hugetlb(folio) }
}

#[inline]
fn test_large(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_large(folio) }
}

#[inline]
fn test_pmd_mappable(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_pmd_mappable(folio) }
}

#[inline]
fn test_mlocked(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_mlocked(folio) }
}

#[inline]
fn test_writeback(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_writeback(folio) }
}

#[inline]
fn test_uptodate(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_uptodate(folio) }
}

#[inline]
fn test_anon(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_anon(folio) }
}

#[inline]
fn test_ksm(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_ksm(folio) }
}

#[inline]
fn test_private(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_private(folio) }
}

#[inline]
fn test_mapped(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_mapped(folio) }
}

#[inline]
fn test_partially_mapped(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_partially_mapped(folio) }
}

#[inline]
fn test_movable(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_test_movable(folio) }
}

#[inline]
fn has_mapping(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_has_mapping(folio) }
}

#[inline]
fn ref_count(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_ref_count(folio) }
}

#[inline]
fn nr_pages(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_nr_pages(folio) as c_int }
}

#[inline]
fn order(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_order(folio) }
}

#[inline]
fn trylock(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_trylock(folio) }
}

#[inline]
fn lock(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_mig_lock(folio) };
}

#[inline]
fn unlock(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock.
    unsafe { bindings::rust_helper_folio_mig_unlock(folio) };
}

#[inline]
fn wait_writeback(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock and writeback state.
    unsafe { bindings::rust_helper_folio_mig_wait_writeback(folio) };
}

#[inline]
fn clear_active(folio: *mut Folio) {
    // SAFETY: The caller owns the isolated folio.
    unsafe { bindings::rust_helper_folio_mig_clear_active(folio) };
}

#[inline]
fn clear_unevictable(folio: *mut Folio) {
    // SAFETY: The caller owns the isolated folio.
    unsafe { bindings::rust_helper_folio_mig_clear_unevictable(folio) };
}

#[inline]
fn get_anon_vma(folio: *mut Folio) -> *mut AnonVma {
    // SAFETY: The caller holds the source folio lock.
    unsafe { bindings::rust_helper_folio_mig_get_anon_vma(folio) }
}

#[inline]
fn put_anon_vma(anon_vma: *mut AnonVma) {
    // SAFETY: The caller owns the recorded anon_vma reference.
    unsafe { bindings::rust_helper_folio_mig_put_anon_vma(anon_vma) };
}

#[inline]
fn set_migrate_info(folio: *mut Folio, info: usize) {
    // SAFETY: The caller owns the destination folio's migration-private field.
    unsafe { bindings::rust_helper_folio_mig_set_migrate_info(folio, info) };
}

#[inline]
fn migrate_info(folio: *mut Folio) -> usize {
    // SAFETY: The caller owns the destination folio's migration-private field.
    unsafe { bindings::rust_helper_folio_mig_migrate_info(folio) }
}

#[inline]
fn check_anon_mapping(folio: *mut Folio, anon_vma: *mut AnonVma) {
    // SAFETY: The caller holds the source lock at the original check point.
    unsafe { bindings::rust_helper_folio_mig_check_anon_mapping(folio, anon_vma) };
}

#[inline]
fn try_to_migrate(folio: *mut Folio, async_mode: bool) {
    // SAFETY: The caller owns the source folio lock and mapping references.
    unsafe { bindings::rust_helper_folio_mig_try_to_migrate(folio, async_mode) };
}

#[inline]
fn try_to_free_buffers(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns the locked source folio.
    unsafe { bindings::rust_helper_folio_mig_try_to_free_buffers(folio) }
}

#[inline]
fn add_lru(folio: *mut Folio) {
    // SAFETY: The caller owns the newly migrated destination folio.
    unsafe { bindings::rust_helper_folio_mig_add_lru(folio) };
}

#[inline]
fn lru_add_drain() {
    // SAFETY: The caller is in migration context.
    unsafe { bindings::rust_helper_folio_mig_lru_add_drain() };
}

#[inline]
fn deferred_split(dst: *mut Folio, src: *mut Folio, partially_mapped: bool) {
    // SAFETY: The caller owns both folios and recorded the source split state.
    unsafe { bindings::rust_helper_folio_mig_deferred_split(dst, src, partially_mapped) };
}

#[inline]
fn remove_migration_ptes(src: *mut Folio, dst: *mut Folio) {
    // SAFETY: The caller owns the migration completion transition.
    unsafe { bindings::rust_helper_folio_mig_remove_migration_ptes(src, dst) };
}

#[inline]
fn set_owner_reason(dst: *mut Folio, reason: Reason) {
    // SAFETY: The caller owns the completed destination folio.
    unsafe { bindings::rust_helper_folio_mig_set_owner_reason(dst, reason) };
}

#[inline]
fn put_folio(folio: *mut Folio) {
    // SAFETY: The caller owns a folio reference.
    unsafe { bindings::rust_helper_folio_mig_put_folio(folio) };
}

#[inline]
fn migrate_done(folio: *mut Folio, reason: Reason) {
    // SAFETY: The caller owns the isolated reference and migration lifecycle.
    unsafe { bindings::rust_helper_folio_mig_done(folio, reason) };
}

#[inline]
fn putback_hugetlb(folio: *mut Folio) {
    // SAFETY: The caller owns the isolated hugetlb folio.
    unsafe { bindings::rust_helper_folio_mig_putback_hugetlb(folio) };
}

#[inline]
fn hugetlb_has_subpool(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the hugetlb source lock.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_has_subpool(folio) }
}

#[inline]
fn hugetlb_has_mapping(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the hugetlb source lock.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_has_mapping(folio) }
}

#[inline]
fn hugetlb_lock_mapping(folio: *mut Folio) -> *mut AddressSpace {
    // SAFETY: The caller holds the hugetlb source lock.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_lock_mapping(folio) }
}

#[inline]
fn hugetlb_unlock_mapping(mapping: *mut AddressSpace) {
    // SAFETY: This release matches `hugetlb_lock_mapping()`.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_unlock_mapping(mapping) };
}

#[inline]
fn hugetlb_try_to_migrate(folio: *mut Folio, rmap_locked: bool) {
    // SAFETY: The caller holds the hugetlb source lock.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_try_to_migrate(folio, rmap_locked) };
}

#[inline]
fn hugetlb_remove_ptes(src: *mut Folio, dst: *mut Folio, rmap_locked: bool) {
    // SAFETY: The caller owns the hugetlb migration transaction.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_remove_ptes(src, dst, rmap_locked) };
}

#[inline]
fn hugetlb_move_state(src: *mut Folio, dst: *mut Folio, reason: Reason) {
    // SAFETY: The caller completed a successful hugetlb move.
    unsafe { bindings::rust_helper_folio_mig_hugetlb_move_state(src, dst, reason) };
}

#[inline]
fn move_to_new(dst: *mut Folio, src: *mut Folio, mode: Mode) -> c_int {
    // SAFETY: Both folios are locked and the source is unmapped.
    unsafe { bindings::rust_helper_folio_mig_move_to_new(dst, src, mode) }
}

#[inline]
fn move_movable_ops(dst: *mut Folio, src: *mut Folio, mode: Mode) -> c_int {
    // SAFETY: Both folios are locked and the source is unmapped.
    unsafe { bindings::rust_helper_folio_mig_move_movable_ops(dst, src, mode) }
}

#[inline]
fn try_split(folio: *mut Folio, split_folios: *mut ListHead, mode: Mode) -> c_int {
    // SAFETY: The caller owns the isolated folio and split list.
    unsafe { bindings::rust_helper_folio_mig_try_split(folio, split_folios, mode) }
}

#[inline]
fn flush_unmap() {
    // SAFETY: The caller has completed a migration unmap batch.
    unsafe { bindings::rust_helper_folio_mig_flush_unmap() };
}

#[inline]
fn undo_src(
    src: *mut Folio,
    was_mapped: bool,
    anon_vma: *mut AnonVma,
    locked: bool,
    ret_folios: *mut ListHead,
) {
    // SAFETY: The caller owns the recorded migration source state.
    unsafe {
        bindings::rust_helper_folio_mig_undo_src(src, was_mapped, anon_vma, locked, ret_folios)
    };
}

#[inline]
fn undo_dst(dst: *mut Folio, locked: bool, put_new_folio: Option<PutFolio>, private: usize) {
    // SAFETY: The caller owns the destination and its recorded lock state.
    unsafe { bindings::rust_helper_folio_mig_undo_dst(dst, locked, put_new_folio, private) };
}

#[inline]
fn count_vm_events(stats: &Stats) {
    // SAFETY: The caller provides final migration statistics.
    unsafe {
        bindings::rust_helper_folio_mig_count_vm_events(
            stats.nr_succeeded as usize,
            stats.nr_failed_pages as usize,
            stats.nr_thp_succeeded as usize,
            stats.nr_thp_failed as usize,
            stats.nr_thp_split as usize,
        )
    };
}

#[inline]
fn trace_start(mode: Mode, reason: Reason) {
    // SAFETY: The caller provides the original migration request.
    unsafe { bindings::rust_helper_folio_mig_trace_start(mode, reason) };
}

#[inline]
fn trace(stats: &Stats, mode: Mode, reason: Reason) {
    // SAFETY: The caller provides final migration statistics.
    unsafe {
        bindings::rust_helper_folio_mig_trace(
            stats.nr_succeeded as usize,
            stats.nr_failed_pages as usize,
            stats.nr_thp_succeeded as usize,
            stats.nr_thp_failed as usize,
            stats.nr_thp_split as usize,
            stats.nr_split as usize,
            mode,
            reason,
        )
    };
}

#[inline]
fn allocate(get_new_folio: Option<NewFolio>, src: *mut Folio, private: usize) -> *mut Folio {
    match get_new_folio {
        // SAFETY: The original caller supplied this allocation callback.
        Some(callback) => unsafe { callback(src, private) },
        None => ptr::null_mut(),
    }
}

#[inline]
fn release_destination(put_new_folio: Option<PutFolio>, dst: *mut Folio, private: usize) {
    match put_new_folio {
        // SAFETY: The original caller supplied this release callback.
        Some(callback) => unsafe { callback(dst, private) },
        // SAFETY: The destination owns the reference acquired by allocation.
        None => put_folio(dst),
    }
}

#[inline]
fn record_state(dst: *mut Folio, old_state: c_int, anon_vma: *mut AnonVma) {
    set_migrate_info(dst, anon_vma as usize | old_state as usize);
}

#[inline]
fn extract_state(dst: *mut Folio) -> (c_int, *mut AnonVma) {
    let info = migrate_info(dst);
    set_migrate_info(dst, 0);
    (
        (info & OLD_STATES) as c_int,
        (info & !OLD_STATES) as *mut AnonVma,
    )
}

struct UnmapResult {
    rc: c_int,
    dst: *mut Folio,
}

/// Obtains both folio locks, rejects blocking migration, records the source
/// state, and unmaps all reverse mappings.
///
/// # Safety
///
/// `src` must be an isolated folio owned by the caller. `ret_folios` must be a
/// valid list or null for an `-EAGAIN` retry.
unsafe fn migrate_folio_unmap(
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    src: *mut Folio,
    mode: Mode,
    ret_folios: *mut ListHead,
) -> UnmapResult {
    let mut rc = EAGAIN;
    let mut old_state = 0;
    let mut anon_vma = ptr::null_mut();
    let mut dst_locked = false;
    let dst = if inject_failure(Stage::UnmapAlloc) {
        ptr::null_mut()
    } else {
        allocate(get_new_folio, src, private)
    };
    record(Stage::UnmapAlloc);

    if dst.is_null() {
        return UnmapResult { rc: ENOMEM, dst };
    }

    set_migrate_info(dst, 0);

    // SAFETY: `src` is the isolated source owned by the caller.
    let forced_src_failure = inject_failure(Stage::UnmapSrcLock);
    record(Stage::UnmapSrcLock);
    let locked = if forced_src_failure || !trylock(src) {
        if mode == MIGRATE_ASYNC
            || current_memalloc()
            || (mode == MIGRATE_SYNC_LIGHT && !test_uptodate(src))
        {
            // SAFETY: No lock has been acquired yet.
            return unsafe {
                fail_unmap(
                    src,
                    dst,
                    rc,
                    old_state,
                    anon_vma,
                    false,
                    false,
                    put_new_folio,
                    private,
                    ret_folios,
                )
            };
        } else {
            lock(src);
            true
        }
    } else {
        true
    };

    if test_mlocked(src) {
        old_state |= WAS_MLOCKED;
    }

    let writeback = test_writeback(src);
    if writeback || inject_failure(Stage::UnmapWriteback) {
        record(Stage::UnmapWriteback);
        if mode != MIGRATE_SYNC {
            rc = EBUSY;
            // SAFETY: The source and destination are locked as recorded.
            return unsafe {
                fail_unmap(
                    src,
                    dst,
                    rc,
                    old_state,
                    anon_vma,
                    locked,
                    dst_locked,
                    put_new_folio,
                    private,
                    ret_folios,
                )
            };
        }
        wait_writeback(src);
    }

    if test_anon(src) && !test_ksm(src) {
        record(Stage::UnmapAnonVma);
        if inject_failure(Stage::UnmapAnonVma) {
            anon_vma = ptr::null_mut();
        } else {
            anon_vma = get_anon_vma(src);
        }
    }

    // SAFETY: The caller owns the newly allocated destination.
    let forced_dst_failure = inject_failure(Stage::UnmapDstLock);
    record(Stage::UnmapDstLock);
    if forced_dst_failure || !trylock(dst) {
        // SAFETY: Source state is recorded and destination remains unlocked.
        return unsafe {
            fail_unmap(
                src,
                dst,
                rc,
                old_state,
                anon_vma,
                locked,
                dst_locked,
                put_new_folio,
                private,
                ret_folios,
            )
        };
    }
    dst_locked = true;

    if inject_failure(Stage::UnmapMovable) || test_movable(src) {
        record(Stage::UnmapMovable);
        record_state(dst, old_state, anon_vma);
        return UnmapResult { rc: 0, dst };
    }

    if !has_mapping(src) {
        if test_private(src) {
            if !inject_failure(Stage::UnmapPrivate) {
                try_to_free_buffers(src);
            }
            // SAFETY: The original private-buffer failure path restores both folios.
            return unsafe {
                fail_unmap(
                    src,
                    dst,
                    rc,
                    old_state,
                    anon_vma,
                    locked,
                    dst_locked,
                    put_new_folio,
                    private,
                    ret_folios,
                )
            };
        }
    } else if test_mapped(src) {
        record(Stage::UnmapMapped);
        if inject_failure(Stage::UnmapMapped) {
            // SAFETY: The source remains mapped and the normal rollback restores it.
            return unsafe {
                fail_unmap(
                    src,
                    dst,
                    rc,
                    old_state,
                    anon_vma,
                    locked,
                    dst_locked,
                    put_new_folio,
                    private,
                    ret_folios,
                )
            };
        }
        check_anon_mapping(src, anon_vma);
        try_to_migrate(src, mode == MIGRATE_ASYNC);
        old_state |= WAS_MAPPED;
    }

    if !test_mapped(src) {
        record_state(dst, old_state, anon_vma);
        return UnmapResult { rc: 0, dst };
    }

    // SAFETY: The source remains mapped and all recorded state is live.
    unsafe {
        fail_unmap(
            src,
            dst,
            rc,
            old_state,
            anon_vma,
            locked,
            dst_locked,
            put_new_folio,
            private,
            ret_folios,
        )
    }
}

/// Restores the source and destination after an unmap failure.
///
/// # Safety
///
/// `src` and `dst` must be the live folios owned by the caller. All boolean
/// and pointer state must describe the locks and references currently held.
unsafe fn fail_unmap(
    src: *mut Folio,
    dst: *mut Folio,
    rc: c_int,
    old_state: c_int,
    anon_vma: *mut AnonVma,
    locked: bool,
    dst_locked: bool,
    put_new_folio: Option<PutFolio>,
    private: usize,
    ret_folios: *mut ListHead,
) -> UnmapResult {
    let ret = if rc == EAGAIN {
        ptr::null_mut()
    } else {
        ret_folios
    };

    record(Stage::UndoSrc);
    undo_src(src, old_state & WAS_MAPPED != 0, anon_vma, locked, ret);
    record(Stage::UndoDst);
    undo_dst(dst, dst_locked, put_new_folio, private);
    UnmapResult {
        rc,
        dst: ptr::null_mut(),
    }
}

/// Finishes a movable-operations move with the original terminal cleanup path.
///
/// # Safety
///
/// `src` and `dst` must be locked. The caller must own the destination
/// reference, source isolation reference, and optional `anon_vma` reference.
unsafe fn finish_move(
    src: *mut Folio,
    dst: *mut Folio,
    anon_vma: *mut AnonVma,
    reason: Reason,
    rc: c_int,
) -> c_int {
    unlock(dst);
    set_owner_reason(dst, reason);
    put_folio(dst);
    list_del(src);
    if !anon_vma.is_null() {
        put_anon_vma(anon_vma);
    }
    unlock(src);
    migrate_done(src, reason);
    record(Stage::MoveFinish);
    rc
}

/// Finishes a successful move and releases the source and destination state.
///
/// # Safety
///
/// `src` and `dst` must be locked. The caller must own the destination
/// reference, source isolation reference, and optional `anon_vma` reference.
unsafe fn complete_move(
    src: *mut Folio,
    dst: *mut Folio,
    anon_vma: *mut AnonVma,
    reason: Reason,
) -> c_int {
    unlock(dst);
    set_owner_reason(dst, reason);
    put_folio(dst);
    list_del(src);
    if !anon_vma.is_null() {
        put_anon_vma(anon_vma);
    }
    unlock(src);
    migrate_done(src, reason);
    record(Stage::MoveFinish);
    0
}

/// Moves a previously unmapped folio to its recorded destination.
///
/// # Safety
///
/// `src` and `dst` must be the paired folios produced by
/// `migrate_folio_unmap()`. The caller must own the migration lists.
unsafe fn migrate_folio_move(
    put_new_folio: Option<PutFolio>,
    private: usize,
    src: *mut Folio,
    dst: *mut Folio,
    mode: Mode,
    reason: Reason,
    ret_folios: *mut ListHead,
) -> c_int {
    record(Stage::MoveExtract);
    let (old_state, anon_vma) = extract_state(dst);
    let prev = prev_lru(dst);
    list_del(dst);

    let mut src_deferred_split = false;
    let mut src_partially_mapped = false;
    let rc;

    if test_movable(src) {
        rc = if inject_failure(Stage::MoveMovable) {
            EINVAL
        } else {
            move_movable_ops(dst, src, mode)
        };
        if rc != 0 {
            // SAFETY: Both folios are locked and all recorded state belongs to this move.
            return unsafe { finish_move(src, dst, anon_vma, reason, rc) };
        }
        // SAFETY: Both folios are locked and the movable-operations move succeeded.
        return unsafe { complete_move(src, dst, anon_vma, reason) };
    }

    if order(src) > 1
        && !list_empty({
            // SAFETY: Large folios expose the deferred-split list in this union arm.
            unsafe { ptr::addr_of_mut!((*src).__bindgen_anon_3.__bindgen_anon_1._deferred_list) }
        })
    {
        src_deferred_split = true;
        src_partially_mapped = test_partially_mapped(src);
    }

    rc = if inject_failure(Stage::MoveMapping) {
        EINVAL
    } else {
        move_to_new(dst, src, mode)
    };
    if rc != 0 {
        if rc == EAGAIN {
            list_add(dst, prev);
            record_state(dst, old_state, anon_vma);
            return rc;
        }

        record(Stage::UndoSrc);
        undo_src(src, old_state & WAS_MAPPED != 0, anon_vma, true, ret_folios);
        record(Stage::UndoDst);
        undo_dst(dst, true, put_new_folio, private);
        return rc;
    }

    if src_deferred_split {
        deferred_split(dst, src, src_partially_mapped);
        record(Stage::MoveDeferred);
    }
    add_lru(dst);
    record(Stage::MoveLru);
    if old_state & WAS_MLOCKED != 0 {
        lru_add_drain();
    }
    if old_state & WAS_MAPPED != 0 {
        remove_migration_ptes(src, dst);
        record(Stage::MovePtes);
    }

    // SAFETY: Both folios are locked and all migration references are recorded.
    unsafe { complete_move(src, dst, anon_vma, reason) }
}

/// Moves every source and destination pair for one retry pass.
///
/// # Safety
///
/// The two lists must contain the same number of paired folios. The caller
/// must own both lists and every callback and reference contract.
unsafe fn move_folios(
    src_folios: *mut ListHead,
    dst_folios: *mut ListHead,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    ret_folios: *mut ListHead,
    stats: &mut Stats,
    retry: &mut c_int,
    thp_retry: &mut c_int,
    nr_failed: &mut c_int,
    nr_retry_pages: &mut c_int,
) {
    let mut dst = first_folio(dst_folios);
    let mut folio = first_folio(src_folios);

    while !folio.is_null() {
        let next = next_folio(src_folios, folio);
        let dst_next = if dst.is_null() {
            ptr::null_mut()
        } else {
            next_folio(dst_folios, dst)
        };
        let is_thp = test_large(folio) && test_pmd_mappable(folio);
        let pages = nr_pages(folio);

        cond_resched();
        // SAFETY: The source and destination lists remain paired at this position.
        let rc = unsafe {
            migrate_folio_move(put_new_folio, private, folio, dst, mode, reason, ret_folios)
        };
        match rc {
            EAGAIN => {
                *retry += 1;
                *thp_retry += c_int::from(is_thp);
                *nr_retry_pages += pages;
            }
            0 => {
                stats.nr_succeeded += pages;
                stats.nr_thp_succeeded += c_int::from(is_thp);
            }
            _ => {
                *nr_failed += 1;
                stats.nr_thp_failed += c_int::from(is_thp);
                stats.nr_failed_pages += pages;
            }
        }

        folio = next;
        dst = dst_next;
    }
}

/// Restores all remaining source and destination pairs.
///
/// # Safety
///
/// The two lists must contain the same number of paired folios. The caller
/// must own both lists and every callback and reference contract.
unsafe fn undo_folios(
    src_folios: *mut ListHead,
    dst_folios: *mut ListHead,
    put_new_folio: Option<PutFolio>,
    private: usize,
    ret_folios: *mut ListHead,
) {
    let mut dst = first_folio(dst_folios);
    let mut folio = first_folio(src_folios);

    while !folio.is_null() {
        let next = next_folio(src_folios, folio);
        let dst_next = if dst.is_null() {
            ptr::null_mut()
        } else {
            next_folio(dst_folios, dst)
        };
        let (old_state, anon_vma) = extract_state(dst);

        record(Stage::UndoSrc);
        undo_src(
            folio,
            old_state & WAS_MAPPED != 0,
            anon_vma,
            true,
            ret_folios,
        );
        list_del(dst);
        record(Stage::UndoDst);
        undo_dst(dst, true, put_new_folio, private);

        folio = next;
        dst = dst_next;
    }
}

/// Runs the native unmap and move phases for one migration batch.
///
/// # Safety
///
/// `from` must contain isolated folios. `ret_folios` must be a live list, and
/// `split_folios` must be a live list or null. All callbacks must obey their C
/// contracts.
unsafe fn migrate_pages_batch(
    from: *mut ListHead,
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    ret_folios: *mut ListHead,
    split_folios: *mut ListHead,
    stats: &mut Stats,
    nr_pass: usize,
) -> c_int {
    let mut retry: c_int = 1;
    let mut thp_retry: c_int = 1;
    let mut nr_failed: c_int = 0;
    let mut nr_retry_pages: c_int = 0;
    let mut rc_saved: c_int = 0;
    let mut unmap_folios = MaybeUninit::<ListHead>::uninit();
    let mut dst_folios = MaybeUninit::<ListHead>::uninit();
    let unmap = unmap_folios.as_mut_ptr();
    let dsts = dst_folios.as_mut_ptr();
    let nosplit = reason == MR_NUMA_MISPLACED;
    let mut move_phase = true;
    let mut short_circuit = false;

    list_init(unmap);
    list_init(dsts);

    let empty = list_empty(from);
    let singular = list_singular(from);
    warn_batch_mode(mode, empty, singular);
    if mode != MIGRATE_ASYNC && !empty && !singular {
        record(Stage::Outer);
    }

    'passes: for _ in 0..nr_pass {
        if retry == 0 {
            break;
        }
        retry = 0;
        thp_retry = 0;
        nr_retry_pages = 0;

        let mut folio = first_folio(from);
        while !folio.is_null() {
            let next = next_folio(from, folio);
            let is_large = test_large(folio);
            let is_thp = test_pmd_mappable(folio);
            let pages = nr_pages(folio);

            cond_resched_tasks_rcu_qs();

            if pages > 2
                && !list_empty({
                    // SAFETY: Large folios expose the deferred-split list in this union arm.
                    unsafe {
                        ptr::addr_of_mut!((*folio).__bindgen_anon_3.__bindgen_anon_1._deferred_list)
                    }
                })
                && test_partially_mapped(folio)
            {
                let split_rc = if inject_failure(Stage::BatchSplit) || split_folios.is_null() {
                    EAGAIN
                } else {
                    try_split(folio, split_folios, mode)
                };
                if split_rc == 0 {
                    nr_failed += 1;
                    stats.nr_thp_failed += c_int::from(is_thp);
                    stats.nr_thp_split += c_int::from(is_thp);
                    stats.nr_split += 1;
                    folio = next;
                    continue;
                }
            }

            if !thp_supported() && is_thp {
                nr_failed += 1;
                stats.nr_thp_failed += 1;
                let split_rc = if inject_failure(Stage::BatchSplit) || split_folios.is_null() {
                    EAGAIN
                } else {
                    try_split(folio, split_folios, mode)
                };
                if split_rc == 0 {
                    stats.nr_thp_split += 1;
                    stats.nr_split += 1;
                    folio = next;
                    continue;
                }
                stats.nr_failed_pages += pages;
                list_move_tail(folio, ret_folios);
                folio = next;
                continue;
            }

            if !test_movable(folio) && ref_count(folio) == 1 {
                record(Stage::BatchLastRef);
                clear_active(folio);
                clear_unevictable(folio);
                list_del(folio);
                migrate_done(folio, reason);
                stats.nr_succeeded += pages;
                stats.nr_thp_succeeded += c_int::from(is_thp);
                folio = next;
                continue;
            }

            // SAFETY: `folio` is isolated and `ret_folios` is a live failure list.
            let unmapped = unsafe {
                migrate_folio_unmap(
                    get_new_folio,
                    put_new_folio,
                    private,
                    folio,
                    mode,
                    ret_folios,
                )
            };
            match unmapped.rc {
                ENOMEM => {
                    nr_failed += 1;
                    stats.nr_thp_failed += c_int::from(is_thp);
                    if is_large && !nosplit {
                        let split_rc =
                            if inject_failure(Stage::BatchSplit) || split_folios.is_null() {
                                EAGAIN
                            } else {
                                try_split(folio, split_folios, mode)
                            };
                        if split_rc == 0 {
                            stats.nr_thp_split += c_int::from(is_thp);
                            stats.nr_split += 1;
                            folio = next;
                            continue;
                        } else if reason == MR_LONGTERM_PIN && split_rc == EAGAIN {
                            retry += 1;
                            thp_retry += c_int::from(is_thp);
                            nr_retry_pages += pages;
                            nr_failed -= 1;
                            stats.nr_thp_failed -= c_int::from(is_thp);
                            folio = next;
                            continue;
                        }
                    }

                    stats.nr_failed_pages += pages + nr_retry_pages;
                    stats.nr_thp_failed += thp_retry;
                    rc_saved = ENOMEM;
                    short_circuit = true;
                    move_phase = !list_empty(unmap);
                    break 'passes;
                }
                EAGAIN => {
                    retry += 1;
                    thp_retry += c_int::from(is_thp);
                    nr_retry_pages += pages;
                }
                0 => {
                    list_move_tail(folio, unmap);
                    list_add_tail(unmapped.dst, dsts);
                }
                _ => {
                    nr_failed += 1;
                    stats.nr_thp_failed += c_int::from(is_thp);
                    stats.nr_failed_pages += pages;
                }
            }
            folio = next;
        }
    }

    if !short_circuit {
        nr_failed += retry;
        stats.nr_thp_failed += thp_retry;
        stats.nr_failed_pages += nr_retry_pages;
    }

    if move_phase {
        flush_unmap();
        retry = 1;
        for _ in 0..nr_pass {
            if retry == 0 {
                break;
            }
            retry = 0;
            thp_retry = 0;
            nr_retry_pages = 0;
            // SAFETY: The unmap and destination lists contain paired folios.
            unsafe {
                move_folios(
                    unmap,
                    dsts,
                    put_new_folio,
                    private,
                    mode,
                    reason,
                    ret_folios,
                    stats,
                    &mut retry,
                    &mut thp_retry,
                    &mut nr_failed,
                    &mut nr_retry_pages,
                )
            };
        }
        nr_failed += retry;
        stats.nr_thp_failed += thp_retry;
        stats.nr_failed_pages += nr_retry_pages;
    }

    // SAFETY: Any remaining unmap and destination entries are still paired.
    unsafe {
        undo_folios(unmap, dsts, put_new_folio, private, ret_folios);
    }

    if rc_saved != 0 { rc_saved } else { nr_failed }
}

/// Retries failed folios synchronously after the initial asynchronous batch.
///
/// # Safety
///
/// `from` must contain isolated folios. The failure and split lists must be
/// live, and all callbacks must obey their C contracts.
unsafe fn migrate_pages_sync(
    from: *mut ListHead,
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    ret_folios: *mut ListHead,
    split_folios: *mut ListHead,
    stats: &mut Stats,
) -> c_int {
    let mut folios = MaybeUninit::<ListHead>::uninit();
    let list = folios.as_mut_ptr();
    let mut async_stats = Stats::new();
    let mut nr_failed = 0;

    list_init(list);
    // SAFETY: All lists and callbacks belong to the synchronous migration request.
    let mut rc = unsafe {
        migrate_pages_batch(
            from,
            get_new_folio,
            put_new_folio,
            private,
            MIGRATE_ASYNC,
            reason,
            list,
            split_folios,
            &mut async_stats,
            MAX_ASYNC_RETRY,
        )
    };
    stats.nr_succeeded += async_stats.nr_succeeded;
    stats.nr_thp_succeeded += async_stats.nr_thp_succeeded;
    stats.nr_thp_split += async_stats.nr_thp_split;
    stats.nr_split += async_stats.nr_split;
    if rc < 0 {
        stats.nr_failed_pages += async_stats.nr_failed_pages;
        stats.nr_thp_failed += async_stats.nr_thp_failed;
        list_splice_tail(list, ret_folios);
        return rc;
    }
    stats.nr_thp_failed += async_stats.nr_thp_split;
    nr_failed += async_stats.nr_split;

    list_splice_tail_init(list, from);
    while !list_empty(from) {
        let folio = first_folio(from);
        list_move(folio, list);
        // SAFETY: The temporary list contains one isolated folio and all state is live.
        rc = unsafe {
            migrate_pages_batch(
                list,
                get_new_folio,
                put_new_folio,
                private,
                mode,
                reason,
                ret_folios,
                split_folios,
                stats,
                MAX_SYNC_RETRY,
            )
        };
        list_splice_tail_init(list, ret_folios);
        if rc < 0 {
            return rc;
        }
        nr_failed += rc;
    }

    nr_failed
}

/// Migrates one hugetlb folio and rolls back every failed lock or move.
///
/// # Safety
///
/// `src` must be an isolated hugetlb folio. The failure list and callbacks
/// must be live and must obey their C contracts.
unsafe fn migrate_hugetlb_folio(
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    ret_folios: *mut ListHead,
    src: *mut Folio,
    force: bool,
) -> c_int {
    record(Stage::HugeLastRef);
    if ref_count(src) == 1 {
        if inject_failure(Stage::HugeLastRef) {
            return EAGAIN;
        }
        putback_hugetlb(src);
        return 0;
    }

    if inject_failure(Stage::HugeAlloc) {
        return ENOMEM;
    }
    let dst = allocate(get_new_folio, src, private);
    if dst.is_null() {
        return ENOMEM;
    }

    let mut rc = EAGAIN;
    let mut dst_locked = false;
    let mut anon_vma = ptr::null_mut();
    let mut mapping = ptr::null_mut();
    let mut rmap_locked = false;
    let mut was_mapped = false;
    let mut release = put_new_folio;
    let forced_src_failure = inject_failure(Stage::HugeSrcLock);

    record(Stage::HugeSrcLock);
    if forced_src_failure || !trylock(src) {
        if !force || mode != MIGRATE_SYNC {
            release_destination(release, dst, private);
            return rc;
        }
        lock(src);
    }

    if !hugetlb_has_subpool(src) || hugetlb_has_mapping(src) {
        if test_anon(src) {
            anon_vma = get_anon_vma(src);
        }

        let forced_dst_failure = inject_failure(Stage::HugeDstLock);
        record(Stage::HugeDstLock);
        if !forced_dst_failure && trylock(dst) {
            dst_locked = true;
            if test_mapped(src) {
                if !test_anon(src) {
                    mapping = hugetlb_lock_mapping(src);
                    if !mapping.is_null() {
                        rmap_locked = true;
                    }
                }
                if test_anon(src) || rmap_locked {
                    hugetlb_try_to_migrate(src, rmap_locked);
                    was_mapped = true;
                }
            }

            if !test_mapped(src) {
                record(Stage::HugeMove);
                rc = if inject_failure(Stage::HugeMove) {
                    EINVAL
                } else {
                    move_to_new(dst, src, mode)
                };
            }

            if was_mapped {
                let destination = if rc == 0 { dst } else { src };
                hugetlb_remove_ptes(src, destination, rmap_locked);
            }
            if rmap_locked {
                hugetlb_unlock_mapping(mapping);
            }
        }

        if dst_locked {
            unlock(dst);
        }
        if !anon_vma.is_null() {
            put_anon_vma(anon_vma);
        }
    } else {
        rc = EBUSY;
    }

    if rc == 0 {
        hugetlb_move_state(src, dst, reason);
        release = None;
    }
    unlock(src);

    if rc == 0 {
        putback_hugetlb(src);
    } else if rc != EAGAIN {
        list_move_tail(src, ret_folios);
    }
    release_destination(release, dst, private);
    rc
}

/// Runs all hugetlb migration passes for the caller's list.
///
/// # Safety
///
/// `from` must contain isolated folios, `ret_folios` must be live, and all
/// callbacks must obey their C contracts.
unsafe fn migrate_hugetlbs(
    from: *mut ListHead,
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    stats: &mut Stats,
    ret_folios: *mut ListHead,
) -> c_int {
    let mut retry: c_int = 1;
    let mut nr_failed: c_int = 0;
    let mut nr_retry_pages: c_int = 0;

    for pass in 0..MAX_PAGES_RETRY {
        if retry == 0 {
            break;
        }
        retry = 0;
        nr_retry_pages = 0;

        let mut folio = first_folio(from);
        while !folio.is_null() {
            let next = next_folio(from, folio);
            if !test_hugetlb(folio) {
                folio = next;
                continue;
            }

            let pages = nr_pages(folio);
            cond_resched();

            if inject_failure(Stage::HugeSupport) || !huge_supported(folio) {
                nr_failed += 1;
                stats.nr_failed_pages += pages;
                list_move_tail(folio, ret_folios);
                folio = next;
                continue;
            }

            // SAFETY: `folio` is an isolated hugetlb folio on the caller's list.
            let rc = unsafe {
                migrate_hugetlb_folio(
                    get_new_folio,
                    put_new_folio,
                    private,
                    mode,
                    reason,
                    ret_folios,
                    folio,
                    pass > 2,
                )
            };
            match rc {
                ENOMEM => {
                    stats.nr_failed_pages += pages + nr_retry_pages;
                    return ENOMEM;
                }
                EAGAIN => {
                    retry += 1;
                    nr_retry_pages += pages;
                }
                0 => stats.nr_succeeded += pages,
                _ => {
                    nr_failed += 1;
                    stats.nr_failed_pages += pages;
                }
            }
            folio = next;
        }
    }

    nr_failed += retry;
    stats.nr_failed_pages += nr_retry_pages;
    record(Stage::HugeDone);
    nr_failed
}

/// Migrates the folios on a caller-owned list.
///
/// # Safety
///
/// `from` must contain isolated movable folios. The allocation and release
/// callbacks, when present, must obey `new_folio_t` and `free_folio_t`.
#[export]
unsafe extern "C" fn migrate_pages(
    from: *mut ListHead,
    get_new_folio: Option<NewFolio>,
    put_new_folio: Option<PutFolio>,
    private: usize,
    mode: Mode,
    reason: Reason,
    ret_succeeded: *mut c_uint,
) -> c_int {
    let mut folios = MaybeUninit::<ListHead>::uninit();
    let mut ret_folios = MaybeUninit::<ListHead>::uninit();
    let mut split_folios = MaybeUninit::<ListHead>::uninit();
    let batch = folios.as_mut_ptr();
    let ret = ret_folios.as_mut_ptr();
    let split = split_folios.as_mut_ptr();
    let mut stats = Stats::new();
    let mut rc_gather;

    list_init(batch);
    list_init(ret);
    list_init(split);
    trace_start(mode, reason);

    // SAFETY: The caller owns every hugetlb source and the temporary lists.
    rc_gather = unsafe {
        migrate_hugetlbs(
            from,
            get_new_folio,
            put_new_folio,
            private,
            mode,
            reason,
            &mut stats,
            ret,
        )
    };

    if rc_gather >= 0 {
        loop {
            let mut total_pages = 0usize;
            let mut cut = false;
            let mut last = ptr::null_mut();
            let mut folio = first_folio(from);

            while !folio.is_null() {
                let next = next_folio(from, folio);
                if test_hugetlb(folio) {
                    list_move_tail(folio, ret);
                    folio = next;
                    continue;
                }

                total_pages += nr_pages(folio) as usize;
                last = folio;
                if total_pages >= max_batched() {
                    cut = true;
                    break;
                }
                folio = next;
            }

            if cut {
                list_cut_through(batch, from, last);
            } else {
                list_splice_init(from, batch);
            }

            let rc = if mode == MIGRATE_ASYNC {
                // SAFETY: `batch` contains isolated folios and all lists are live.
                unsafe {
                    migrate_pages_batch(
                        batch,
                        get_new_folio,
                        put_new_folio,
                        private,
                        mode,
                        reason,
                        ret,
                        split,
                        &mut stats,
                        MAX_PAGES_RETRY,
                    )
                }
            } else {
                // SAFETY: `batch` contains isolated folios and all lists are live.
                unsafe {
                    migrate_pages_sync(
                        batch,
                        get_new_folio,
                        put_new_folio,
                        private,
                        mode,
                        reason,
                        ret,
                        split,
                        &mut stats,
                    )
                }
            };

            list_splice_tail_init(batch, ret);
            if rc < 0 {
                rc_gather = rc;
                list_splice_tail(split, ret);
                break;
            }

            if !list_empty(split) {
                // SAFETY: Split folios remain isolated and need no new split list.
                unsafe {
                    migrate_pages_batch(
                        split,
                        get_new_folio,
                        put_new_folio,
                        private,
                        MIGRATE_ASYNC,
                        reason,
                        ret,
                        ptr::null_mut(),
                        &mut stats,
                        1,
                    )
                };
                list_splice_tail_init(split, ret);
            }

            rc_gather += rc;
            if list_empty(from) {
                break;
            }
        }
    }

    list_splice(ret, from);
    if list_empty(from) {
        rc_gather = 0;
    }

    count_vm_events(&stats);
    trace(&stats, mode, reason);
    if !ret_succeeded.is_null() {
        // SAFETY: The caller supplied optional output storage.
        unsafe { *ret_succeeded = stats.nr_succeeded as c_uint };
    }

    rc_gather
}

#[cfg(CONFIG_FOLIO_MIGRATION_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_folio_mig_reset() {
        // SAFETY: The helper resets focused test-only failure control.
        unsafe { bindings::rust_helper_folio_mig_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_folio_mig_stage_count(stage: c_uint) -> c_int {
        if stage as usize >= STAGE_COUNT {
            return -1;
        }
        STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
    }

    #[export]
    extern "C" fn rust_folio_mig_failure_count() -> c_int {
        FAILURE_COUNT.load(Ordering::Acquire) as c_int
    }
}
