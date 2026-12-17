// SPDX-License-Identifier: GPL-2.0

//! Native ownership of memory-locking admission and state transitions.
//!
//! Rust owns permission policy, local and remote batch drain decisions,
//! folio classification and transition order, publication and rollback, and
//! shared-memory quota admission and release. C retains task queries, folio
//! and LRU layout, flags, locks, batches, accounting, and callbacks.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use core::ptr;
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Folio = bindings::folio;
type FolioBatch = bindings::folio_batch;
type Lruvec = bindings::lruvec;
type Ucounts = bindings::ucounts;

const LRU_FOLIO: usize = 1;
const NEW_FOLIO: usize = 2;
const FOLIO_TAG_MASK: usize = LRU_FOLIO | NEW_FOLIO;

const ENTRY_CAN_DO: u32 = 1;
const ENTRY_DRAIN_LOCAL: u32 = 2;
const ENTRY_DRAIN_REMOTE: u32 = 3;
const ENTRY_NEED_DRAIN: u32 = 4;
const ENTRY_MLOCK_FOLIO: u32 = 5;
const ENTRY_MLOCK_NEW_FOLIO: u32 = 6;
const ENTRY_MUNLOCK_FOLIO: u32 = 7;
const ENTRY_USER_LOCK: u32 = 8;
const ENTRY_USER_UNLOCK: u32 = 9;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 9;
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    CanDo = ENTRY_CAN_DO,
    DrainLocal = ENTRY_DRAIN_LOCAL,
    DrainRemote = ENTRY_DRAIN_REMOTE,
    NeedDrain = ENTRY_NEED_DRAIN,
    MlockFolio = ENTRY_MLOCK_FOLIO,
    MlockNewFolio = ENTRY_MLOCK_NEW_FOLIO,
    MunlockFolio = ENTRY_MUNLOCK_FOLIO,
    UserLock = ENTRY_USER_LOCK,
    UserUnlock = ENTRY_USER_UNLOCK,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatchAction {
    MlockLru,
    MlockNew,
    Munlock,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MlockPlan {
    Keep,
    Increment,
    Pull(bool),
    Rescue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NewPlan {
    AddOnly,
    Unevictable(bool),
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
static BYPASS: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_MLOCK_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, arm_bypass: bool) -> bool {
    #[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
    {
        if FAIL_STAGE.load(Ordering::Relaxed) != stage
            || FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            false
        } else {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            ABORT.store(1, Ordering::Relaxed);
            if arm_bypass {
                BYPASS.store(1, Ordering::Relaxed);
            }
            true
        }
    }

    #[cfg(not(CONFIG_MLOCK_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, arm_bypass);
        false
    }
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    fail_point(entry, STAGE_ENTRY, false)
}

#[inline]
fn check_progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    fail_point(entry, STAGE_PROGRESS, true)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[inline]
fn take_bypass() -> bool {
    #[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
    {
        loop {
            let count = BYPASS.load(Ordering::Relaxed);
            if count == 0 {
                return false;
            }
            if BYPASS
                .compare_exchange(count, count - 1, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
        }
    }

    #[cfg(not(CONFIG_MLOCK_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn can_mlock_policy(limit: c_ulong, capable: bool) -> bool {
    limit != 0 || capable
}

#[inline]
fn rounded_pages(size: usize) -> c_ulong {
    let page_size = page_size();
    let page_shift = page_shift();
    let pages = size.wrapping_add(page_size.wrapping_sub(1));
    (pages >> page_shift) as c_ulong
}

#[inline]
fn batch_policy(tag: usize) -> BatchAction {
    if tag & LRU_FOLIO != 0 {
        BatchAction::MlockLru
    } else if tag & NEW_FOLIO != 0 {
        BatchAction::MlockNew
    } else {
        BatchAction::Munlock
    }
}

#[inline]
fn mlock_policy(evictable: bool, unevictable: bool, mlocked: bool) -> MlockPlan {
    if evictable {
        if unevictable {
            MlockPlan::Rescue
        } else {
            MlockPlan::Keep
        }
    } else if unevictable {
        if mlocked {
            MlockPlan::Increment
        } else {
            MlockPlan::Keep
        }
    } else {
        MlockPlan::Pull(mlocked)
    }
}

#[inline]
fn new_folio_policy(evictable: bool, mlocked: bool) -> NewPlan {
    if evictable {
        NewPlan::AddOnly
    } else {
        NewPlan::Unevictable(mlocked)
    }
}

#[inline]
fn tag_lru(folio: *mut Folio) -> *mut Folio {
    ((folio as usize) | LRU_FOLIO) as *mut Folio
}

#[inline]
fn tag_new(folio: *mut Folio) -> *mut Folio {
    ((folio as usize) | NEW_FOLIO) as *mut Folio
}

#[inline]
fn tag_mask(tagged: *mut Folio) -> usize {
    (tagged as usize) & FOLIO_TAG_MASK
}

#[inline]
fn untag(tagged: *mut Folio) -> *mut Folio {
    ((tagged as usize) & !FOLIO_TAG_MASK) as *mut Folio
}

#[inline]
fn memlock_limit() -> c_ulong {
    // SAFETY: This reads the current task's retained memlock limit.
    unsafe { bindings::rust_helper_mlock_memlock_limit() }
}

#[inline]
fn limit_is_unlimited(limit: c_ulong) -> bool {
    // SAFETY: This compares the supplied limit with the retained sentinel.
    unsafe { bindings::rust_helper_mlock_limit_is_unlimited(limit) }
}

#[inline]
fn capable_ipc_lock() -> bool {
    // SAFETY: This queries the current task's retained capability state.
    unsafe { bindings::rust_helper_mlock_capable_ipc_lock() }
}

#[inline]
fn long_is_max(value: c_long) -> bool {
    // SAFETY: This compares a plain value with the retained long sentinel.
    unsafe { bindings::rust_helper_mlock_long_is_max(value) }
}

#[inline]
fn page_size() -> usize {
    // SAFETY: This reads the compile-time page size.
    unsafe { bindings::rust_helper_mlock_page_size() as usize }
}

#[inline]
fn page_shift() -> u32 {
    // SAFETY: This reads the compile-time page shift.
    unsafe { bindings::rust_helper_mlock_page_shift() }
}

#[inline]
fn local_lock() {
    // SAFETY: The caller holds no competing local batch lock.
    unsafe { bindings::rust_helper_mlock_local_lock() }
}

#[inline]
fn local_unlock() {
    // SAFETY: The caller acquired the matching local batch lock.
    unsafe { bindings::rust_helper_mlock_local_unlock() }
}

#[inline]
fn this_batch() -> *mut FolioBatch {
    // SAFETY: The caller holds the matching local batch lock.
    unsafe { bindings::rust_helper_mlock_this_batch() }
}

#[inline]
fn remote_batch(cpu: c_int) -> *mut FolioBatch {
    // SAFETY: The caller supplies a per-CPU index for the retained storage.
    unsafe { bindings::rust_helper_mlock_remote_batch(cpu) }
}

#[inline]
fn batch_count(batch: *const FolioBatch) -> u32 {
    // SAFETY: batch remains live while Rust owns its batch transition.
    unsafe { bindings::rust_helper_mlock_batch_count(batch) }
}

#[inline]
fn batch_add(batch: *mut FolioBatch, tagged: *mut Folio) -> bool {
    // SAFETY: batch remains live under the retained lock or drain ownership.
    unsafe { bindings::rust_helper_mlock_batch_add(batch, tagged) }
}

#[inline]
fn batch_get(batch: *const FolioBatch, index: u32) -> *mut Folio {
    // SAFETY: index is below the retained batch count.
    unsafe { bindings::rust_helper_mlock_batch_get(batch, index) }
}

#[inline]
fn batch_replace(batch: *mut FolioBatch, index: u32, folio: *mut Folio) {
    // SAFETY: index is below the retained batch count.
    unsafe {
        bindings::rust_helper_mlock_batch_replace(batch, index, folio);
    }
}

#[inline]
fn batch_put(batch: *mut FolioBatch) {
    // SAFETY: Rust owns the complete drain and its folio references.
    unsafe { bindings::rust_helper_mlock_batch_put(batch) }
}

#[inline]
fn may_be_lru_cached(folio: *const Folio) -> bool {
    // SAFETY: The live folio supplies its retained cache eligibility.
    unsafe { bindings::rust_helper_mlock_may_be_lru_cached(folio) }
}

#[inline]
fn lru_cache_disabled() -> bool {
    // SAFETY: This reads retained global LRU cache state.
    unsafe { bindings::rust_helper_mlock_lru_cache_disabled() }
}

#[inline]
fn test_clear_lru(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns the folio transition while its LRU flag is read.
    unsafe { bindings::rust_helper_mlock_test_clear_lru(folio) }
}

#[inline]
fn relock_lru(folio: *mut Folio, lruvec: *mut Lruvec) -> *mut Lruvec {
    // SAFETY: lruvec is either null, held by Rust, or corresponds to folio.
    unsafe { bindings::rust_helper_mlock_relock_lru(folio, lruvec) }
}

#[inline]
fn folio_evictable(folio: *mut Folio) -> bool {
    // SAFETY: The folio remains live during this state classification.
    unsafe { bindings::rust_helper_mlock_evictable(folio) }
}

#[inline]
fn folio_unevictable(folio: *const Folio) -> bool {
    // SAFETY: The folio remains live during this state classification.
    unsafe { bindings::rust_helper_mlock_unevictable(folio) }
}

#[inline]
fn set_unevictable(folio: *mut Folio) {
    // SAFETY: Rust owns the folio transition that publishes this state.
    unsafe { bindings::rust_helper_mlock_set_unevictable(folio) }
}

#[inline]
fn clear_unevictable(folio: *mut Folio) {
    // SAFETY: Rust owns the folio transition that clears this state.
    unsafe { bindings::rust_helper_mlock_clear_unevictable(folio) }
}

#[inline]
fn folio_mlocked(folio: *const Folio) -> bool {
    // SAFETY: The folio remains live during this state classification.
    unsafe { bindings::rust_helper_mlock_mlocked(folio) }
}

#[inline]
fn set_mlocked(folio: *mut Folio) {
    // SAFETY: Rust owns the publication of a newly allocated folio.
    unsafe { bindings::rust_helper_mlock_set_mlocked(folio) }
}

#[inline]
fn test_set_mlocked(folio: *mut Folio) -> bool {
    // SAFETY: Rust owns the atomic flag publication for this folio.
    unsafe { bindings::rust_helper_mlock_test_set_mlocked(folio) }
}

#[inline]
fn test_clear_mlocked(folio: *mut Folio) -> bool {
    // SAFETY: Rust owns the atomic flag clearing for this folio.
    unsafe { bindings::rust_helper_mlock_test_clear_mlocked(folio) }
}

#[inline]
fn folio_count(folio: *const Folio) -> c_int {
    // SAFETY: The folio remains live while Rust maintains its count.
    unsafe { bindings::rust_helper_mlock_count(folio) }
}

#[inline]
fn set_folio_count(folio: *mut Folio, count: c_int) {
    // SAFETY: The folio remains live while Rust publishes its count.
    unsafe { bindings::rust_helper_mlock_set_count(folio, count) }
}

#[inline]
fn increment_folio_count(folio: *mut Folio) {
    // SAFETY: The folio remains live while Rust increments its count.
    unsafe { bindings::rust_helper_mlock_inc_count(folio) }
}

#[inline]
fn clear_active(folio: *mut Folio) {
    // SAFETY: Rust owns the active-to-unevictable transition.
    unsafe { bindings::rust_helper_mlock_clear_active(folio) }
}

#[inline]
fn set_lru(folio: *mut Folio) {
    // SAFETY: Rust owns publication after reinserting the folio into the LRU.
    unsafe { bindings::rust_helper_mlock_set_lru(folio) }
}

#[inline]
fn nr_pages(folio: *const Folio) -> c_ulong {
    // SAFETY: The folio remains live during its size query.
    unsafe { bindings::rust_helper_mlock_nr_pages(folio) }
}

#[inline]
fn folio_get(folio: *mut Folio) {
    // SAFETY: Rust acquires one reference for the queued batch entry.
    unsafe { bindings::rust_helper_mlock_folio_get(folio) }
}

#[inline]
fn lruvec_del(lruvec: *mut Lruvec, folio: *mut Folio) {
    // SAFETY: The retained LRU lock is held for the matching lruvec.
    unsafe { bindings::rust_helper_mlock_lruvec_del(lruvec, folio) }
}

#[inline]
fn lruvec_add(lruvec: *mut Lruvec, folio: *mut Folio) {
    // SAFETY: The retained LRU lock is held for the matching lruvec.
    unsafe { bindings::rust_helper_mlock_lruvec_add(lruvec, folio) }
}

#[inline]
fn lruvec_unlock_irq(lruvec: *mut Lruvec) {
    // SAFETY: Rust acquired the matching retained LRU interrupt lock.
    unsafe { bindings::rust_helper_mlock_lruvec_unlock_irq(lruvec) }
}

#[inline]
fn zone_stat(folio: *mut Folio, delta: c_long) {
    // SAFETY: The live folio identifies the retained zone counter.
    unsafe { bindings::rust_helper_mlock_zone_stat(folio, delta) }
}

#[inline]
fn count_rescued(pages: c_ulong) {
    // SAFETY: This adds a retained VM event count.
    unsafe { bindings::rust_helper_mlock_count_rescued(pages) }
}

#[inline]
fn count_pulled(pages: c_ulong) {
    // SAFETY: This adds a retained VM event count.
    unsafe { bindings::rust_helper_mlock_count_pulled(pages) }
}

#[inline]
fn count_mlocked(pages: c_ulong) {
    // SAFETY: This adds a retained VM event count.
    unsafe { bindings::rust_helper_mlock_count_mlocked(pages) }
}

#[inline]
fn count_munlocked(pages: c_ulong) {
    // SAFETY: This adds a retained VM event count.
    unsafe { bindings::rust_helper_mlock_count_munlocked(pages) }
}

#[inline]
fn count_stranded(pages: c_ulong) {
    // SAFETY: This adds a retained VM event count.
    unsafe { bindings::rust_helper_mlock_count_stranded(pages) }
}

#[inline]
fn warn_cpu_online(cpu: c_int) {
    // SAFETY: This runs the retained online-state warning check.
    unsafe { bindings::rust_helper_mlock_warn_online(cpu) }
}

#[inline]
fn bug_on_new_lru(folio: *mut Folio) {
    // SAFETY: This runs the retained invariant check for a new folio.
    unsafe { bindings::rust_helper_mlock_bug_on_new_lru(folio) }
}

#[inline]
fn shm_lock() {
    // SAFETY: The caller has not already acquired the retained spinlock.
    unsafe { bindings::rust_helper_mlock_shm_lock() }
}

#[inline]
fn shm_unlock() {
    // SAFETY: The caller acquired the matching retained spinlock.
    unsafe { bindings::rust_helper_mlock_shm_unlock() }
}

#[inline]
fn ucounts_inc(ucounts: *mut Ucounts, count: c_long) -> c_long {
    // SAFETY: ucounts is live under the retained shared-memory spinlock.
    unsafe { bindings::rust_helper_mlock_ucounts_inc(ucounts, count) }
}

#[inline]
fn ucounts_dec(ucounts: *mut Ucounts, count: c_long) {
    // SAFETY: ucounts is live under the retained shared-memory spinlock.
    unsafe { bindings::rust_helper_mlock_ucounts_dec(ucounts, count) }
}

#[inline]
fn ucounts_get(ucounts: *mut Ucounts) -> bool {
    // SAFETY: ucounts is live under the retained shared-memory spinlock.
    unsafe { bindings::rust_helper_mlock_ucounts_get(ucounts) }
}

#[inline]
fn ucounts_put(ucounts: *mut Ucounts) {
    // SAFETY: The caller releases the reference retained by user_shm_lock.
    unsafe { bindings::rust_helper_mlock_ucounts_put(ucounts) }
}

fn mlock_one(folio: *mut Folio, mut lruvec: *mut Lruvec) -> *mut Lruvec {
    if !test_clear_lru(folio) {
        return lruvec;
    }

    lruvec = relock_lru(folio, lruvec);
    let evictable = folio_evictable(folio);
    let unevictable = folio_unevictable(folio);
    let mlocked = folio_mlocked(folio);
    let pages = nr_pages(folio);

    match mlock_policy(evictable, unevictable, mlocked) {
        MlockPlan::Keep => {}
        MlockPlan::Increment => increment_folio_count(folio),
        MlockPlan::Pull(mlocked) => {
            lruvec_del(lruvec, folio);
            clear_active(folio);
            set_unevictable(folio);
            set_folio_count(folio, c_int::from(mlocked));
            lruvec_add(lruvec, folio);
            count_pulled(pages);
        }
        MlockPlan::Rescue => {
            lruvec_del(lruvec, folio);
            clear_unevictable(folio);
            lruvec_add(lruvec, folio);
            count_rescued(pages);
        }
    }

    set_lru(folio);
    lruvec
}

fn mlock_new_one(folio: *mut Folio, mut lruvec: *mut Lruvec) -> *mut Lruvec {
    bug_on_new_lru(folio);
    lruvec = relock_lru(folio, lruvec);

    if let NewPlan::Unevictable(mlocked) =
        new_folio_policy(folio_evictable(folio), folio_mlocked(folio))
    {
        set_unevictable(folio);
        set_folio_count(folio, c_int::from(mlocked));
        count_pulled(nr_pages(folio));
    }

    lruvec_add(lruvec, folio);
    set_lru(folio);
    lruvec
}

fn munlock_one(folio: *mut Folio, mut lruvec: *mut Lruvec) -> *mut Lruvec {
    let pages = nr_pages(folio);
    let mut isolated = false;

    if test_clear_lru(folio) {
        isolated = true;
        lruvec = relock_lru(folio, lruvec);

        if folio_unevictable(folio) {
            let count = folio_count(folio);
            if count != 0 {
                let remaining = count - 1;
                set_folio_count(folio, remaining);
                if remaining != 0 {
                    set_lru(folio);
                    return lruvec;
                }
            }
        }
    }

    if test_clear_mlocked(folio) {
        let nr = pages as c_long;
        zone_stat(folio, nr.wrapping_neg());
        if isolated || !folio_unevictable(folio) {
            count_munlocked(pages);
        } else {
            count_stranded(pages);
        }
    }

    if isolated && folio_unevictable(folio) && folio_evictable(folio) {
        lruvec_del(lruvec, folio);
        clear_unevictable(folio);
        lruvec_add(lruvec, folio);
        count_rescued(pages);
    }

    if isolated {
        set_lru(folio);
    }
    lruvec
}

fn drain_batch(batch: *mut FolioBatch) {
    let count = batch_count(batch);
    let mut lruvec = ptr::null_mut();

    for index in 0..count {
        let tagged = batch_get(batch, index);
        let tag = tag_mask(tagged);
        let folio = untag(tagged);

        batch_replace(batch, index, folio);
        lruvec = match batch_policy(tag) {
            BatchAction::MlockLru => mlock_one(folio, lruvec),
            BatchAction::MlockNew => mlock_new_one(folio, lruvec),
            BatchAction::Munlock => munlock_one(folio, lruvec),
        };
    }

    if !lruvec.is_null() {
        lruvec_unlock_irq(lruvec);
    }
    batch_put(batch);
}

/// # Safety
///
/// This reads only retained current-task policy and has no pointer contract.
#[export]
unsafe extern "C" fn can_do_mlock() -> bool {
    if enter(Entry::CanDo) {
        return false;
    }
    if check_progress(Entry::CanDo) {
        rollback(Entry::CanDo);
        return false;
    }
    if take_bypass() {
        complete(Entry::CanDo);
        return false;
    }

    let limit = memlock_limit();
    let result = can_mlock_policy(limit, limit == 0 && capable_ipc_lock());
    complete(Entry::CanDo);
    result
}

/// # Safety
///
/// The caller must not hold the retained local batch lock.
#[export]
unsafe extern "C" fn mlock_drain_local() {
    if enter(Entry::DrainLocal) {
        return;
    }

    local_lock();
    if check_progress(Entry::DrainLocal) {
        rollback(Entry::DrainLocal);
        local_unlock();
        return;
    }
    if take_bypass() {
        local_unlock();
        complete(Entry::DrainLocal);
        return;
    }

    let batch = this_batch();
    if batch_count(batch) != 0 {
        drain_batch(batch);
    }
    local_unlock();
    complete(Entry::DrainLocal);
}

/// # Safety
///
/// `cpu` must select retained per-CPU batch storage.
#[export]
unsafe extern "C" fn mlock_drain_remote(cpu: c_int) {
    if enter(Entry::DrainRemote) {
        return;
    }
    if check_progress(Entry::DrainRemote) {
        rollback(Entry::DrainRemote);
        return;
    }
    if take_bypass() {
        complete(Entry::DrainRemote);
        return;
    }

    warn_cpu_online(cpu);
    let batch = remote_batch(cpu);
    if batch_count(batch) != 0 {
        drain_batch(batch);
    }
    complete(Entry::DrainRemote);
}

/// # Safety
///
/// `cpu` must select retained per-CPU batch storage.
#[export]
unsafe extern "C" fn need_mlock_drain(cpu: c_int) -> bool {
    if enter(Entry::NeedDrain) {
        return false;
    }
    if check_progress(Entry::NeedDrain) {
        rollback(Entry::NeedDrain);
        return false;
    }
    if take_bypass() {
        complete(Entry::NeedDrain);
        return false;
    }

    let batch = remote_batch(cpu);
    let result = batch_count(batch) != 0;
    complete(Entry::NeedDrain);
    result
}

/// # Safety
///
/// `folio` must remain live until the retained batch releases its reference.
#[export]
unsafe extern "C" fn mlock_folio(folio: *mut Folio) {
    if enter(Entry::MlockFolio) {
        return;
    }

    local_lock();
    if check_progress(Entry::MlockFolio) {
        rollback(Entry::MlockFolio);
        local_unlock();
        return;
    }
    if take_bypass() {
        local_unlock();
        complete(Entry::MlockFolio);
        return;
    }

    let batch = this_batch();
    if !test_set_mlocked(folio) {
        let pages = nr_pages(folio);
        zone_stat(folio, pages as c_long);
        count_mlocked(pages);
    }

    folio_get(folio);
    if !batch_add(batch, tag_lru(folio)) || !may_be_lru_cached(folio) || lru_cache_disabled() {
        drain_batch(batch);
    }
    local_unlock();
    complete(Entry::MlockFolio);
}

/// # Safety
///
/// `folio` must remain live until the retained batch releases its reference.
#[export]
unsafe extern "C" fn mlock_new_folio(folio: *mut Folio) {
    if enter(Entry::MlockNewFolio) {
        return;
    }

    local_lock();
    if check_progress(Entry::MlockNewFolio) {
        rollback(Entry::MlockNewFolio);
        local_unlock();
        return;
    }
    if take_bypass() {
        local_unlock();
        complete(Entry::MlockNewFolio);
        return;
    }

    let batch = this_batch();
    let pages = nr_pages(folio);
    set_mlocked(folio);
    zone_stat(folio, pages as c_long);
    count_mlocked(pages);

    folio_get(folio);
    if !batch_add(batch, tag_new(folio)) || !may_be_lru_cached(folio) || lru_cache_disabled() {
        drain_batch(batch);
    }
    local_unlock();
    complete(Entry::MlockNewFolio);
}

/// # Safety
///
/// `folio` must remain live until the retained batch releases its reference.
#[export]
unsafe extern "C" fn munlock_folio(folio: *mut Folio) {
    if enter(Entry::MunlockFolio) {
        return;
    }

    local_lock();
    if check_progress(Entry::MunlockFolio) {
        rollback(Entry::MunlockFolio);
        local_unlock();
        return;
    }
    if take_bypass() {
        local_unlock();
        complete(Entry::MunlockFolio);
        return;
    }

    let batch = this_batch();
    folio_get(folio);
    if !batch_add(batch, folio) || !may_be_lru_cached(folio) || lru_cache_disabled() {
        drain_batch(batch);
    }
    local_unlock();
    complete(Entry::MunlockFolio);
}

/// # Safety
///
/// `ucounts` must remain live through the retained quota spinlock.
#[export]
unsafe extern "C" fn user_shm_lock(size: usize, ucounts: *mut Ucounts) -> c_int {
    if enter(Entry::UserLock) {
        return 0;
    }

    let locked = rounded_pages(size);
    let mut limit = memlock_limit();
    if !limit_is_unlimited(limit) {
        limit >>= page_shift();
    }

    shm_lock();
    if check_progress(Entry::UserLock) {
        rollback(Entry::UserLock);
        shm_unlock();
        return 0;
    }
    if take_bypass() {
        shm_unlock();
        complete(Entry::UserLock);
        return 0;
    }

    let memlock = ucounts_inc(ucounts, locked as c_long);
    let denied = (long_is_max(memlock) || memlock as c_ulong > limit) && !capable_ipc_lock()
        || !ucounts_get(ucounts);
    let allowed = if denied {
        ucounts_dec(ucounts, locked as c_long);
        false
    } else {
        true
    };
    shm_unlock();
    complete(Entry::UserLock);
    c_int::from(allowed)
}

/// # Safety
///
/// `ucounts` must own the reference acquired by user_shm_lock().
#[export]
unsafe extern "C" fn user_shm_unlock(size: usize, ucounts: *mut Ucounts) {
    if enter(Entry::UserUnlock) {
        return;
    }

    let locked = rounded_pages(size);
    shm_lock();
    if check_progress(Entry::UserUnlock) {
        rollback(Entry::UserUnlock);
        shm_unlock();
        return;
    }
    if take_bypass() {
        shm_unlock();
        complete(Entry::UserUnlock);
        return;
    }

    ucounts_dec(ucounts, locked as c_long);
    shm_unlock();
    ucounts_put(ucounts);
    complete(Entry::UserUnlock);
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    ABORT.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_schedule_bypass(count: u32) {
    BYPASS.store(count, Ordering::Relaxed);
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_fail_next(entry: u32) {
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_fail_stage(entry: u32, stage: u32) {
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_run(entry: u32) -> i64 {
    if FAIL_ENTRY.load(Ordering::Relaxed) != entry && BYPASS.load(Ordering::Relaxed) == 0 {
        FAILURES.fetch_add(1, Ordering::Relaxed);
        return -1;
    }

    match entry {
        ENTRY_CAN_DO => {
            // SAFETY: Failure injection returns before policy queries.
            unsafe {
                let _ = can_do_mlock();
            }
        }
        ENTRY_DRAIN_LOCAL => {
            // SAFETY: Failure injection returns after local-lock rollback.
            unsafe {
                mlock_drain_local();
            }
        }
        ENTRY_DRAIN_REMOTE => {
            // SAFETY: Failure injection returns before per-CPU lookup.
            unsafe {
                mlock_drain_remote(0);
            }
        }
        ENTRY_NEED_DRAIN => {
            // SAFETY: Failure injection returns before per-CPU lookup.
            unsafe {
                let _ = need_mlock_drain(0);
            }
        }
        ENTRY_MLOCK_FOLIO => {
            // SAFETY: Failure injection returns before the folio dereference.
            unsafe {
                mlock_folio(ptr::null_mut());
            }
        }
        ENTRY_MLOCK_NEW_FOLIO => {
            // SAFETY: Failure injection returns before the folio dereference.
            unsafe {
                mlock_new_folio(ptr::null_mut());
            }
        }
        ENTRY_MUNLOCK_FOLIO => {
            // SAFETY: Failure injection returns before the folio dereference.
            unsafe {
                munlock_folio(ptr::null_mut());
            }
        }
        ENTRY_USER_LOCK => {
            // SAFETY: Failure injection returns before the ucount dereference.
            unsafe {
                let _ = user_shm_lock(0, ptr::null_mut());
            }
        }
        ENTRY_USER_UNLOCK => {
            // SAFETY: Failure injection returns before the ucount dereference.
            unsafe {
                user_shm_unlock(0, ptr::null_mut());
            }
        }
        _ => {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return -1;
        }
    }

    if clear_abort() {
        TEST_ABORT_RESULT
    } else {
        0
    }
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_policy() -> bool {
    let page_size = page_size();
    let page_shift = page_shift();

    !can_mlock_policy(0, false)
        && can_mlock_policy(1, false)
        && can_mlock_policy(0, true)
        && rounded_pages(0) == 0
        && rounded_pages(page_size) == 1
        && rounded_pages((page_size << 1) + 1) == 3
        && batch_policy(FOLIO_TAG_MASK & !NEW_FOLIO) == BatchAction::MlockLru
        && batch_policy(NEW_FOLIO) == BatchAction::MlockNew
        && batch_policy(0) == BatchAction::Munlock
        && mlock_policy(true, true, false) == MlockPlan::Rescue
        && mlock_policy(true, false, true) == MlockPlan::Keep
        && mlock_policy(false, true, true) == MlockPlan::Increment
        && mlock_policy(false, false, true) == MlockPlan::Pull(true)
        && new_folio_policy(true, true) == NewPlan::AddOnly
        && new_folio_policy(false, true) == NewPlan::Unevictable(true)
        && page_shift < usize::BITS
        && long_is_max(c_long::MAX)
        && !long_is_max(0)
}

#[cfg(CONFIG_MLOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mlock_state_test_state_clear() -> bool {
    ABORT.load(Ordering::Relaxed) == 0 && BYPASS.load(Ordering::Relaxed) == 0
}
