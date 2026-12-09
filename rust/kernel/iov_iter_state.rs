// SPDX-License-Identifier: GPL-2.0-only

//! Native `iov_iter` initialization and state-transition logic.
//!
//! Rust directly defines the iterator initializers, UBUF import, advance,
//! revert, single-segment completion, and restore entries. C retains the
//! iterator layouts, folio-queue slot primitives, user-address checks,
//! direction and range invariants, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::cmp::min;
use macros::export;

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type BioVec = bindings::bio_vec;
type FolioQueue = bindings::folio_queue;
type Iovec = bindings::iovec;
type Iter = bindings::iov_iter;
type IterState = bindings::iov_iter_state;
type Kvec = bindings::kvec;
type XArray = bindings::xarray;

const ITER_UBUF: u32 = bindings::iter_type_ITER_UBUF;
const ITER_IOVEC: u32 = bindings::iter_type_ITER_IOVEC;
const ITER_BVEC: u32 = bindings::iter_type_ITER_BVEC;
const ITER_KVEC: u32 = bindings::iter_type_ITER_KVEC;
const ITER_FOLIOQ: u32 = bindings::iter_type_ITER_FOLIOQ;
const ITER_XARRAY: u32 = bindings::iter_type_ITER_XARRAY;
const ITER_DISCARD: u32 = bindings::iter_type_ITER_DISCARD;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    InitEntry = 0,
    InitUser = 1,
    InitKvec = 2,
    InitBvec = 3,
    InitFolioq = 4,
    InitXarray = 5,
    InitDiscard = 6,
    InitUbuf = 7,
    ImportEntry = 8,
    ImportClamp = 9,
    ImportAccess = 10,
    ImportInit = 11,
    AdvanceEntry = 12,
    AdvanceClamp = 13,
    AdvanceUbuf = 14,
    AdvanceXarray = 15,
    AdvanceVec = 16,
    AdvanceBvec = 17,
    AdvanceFolioq = 18,
    AdvanceDiscard = 19,
    RevertEntry = 20,
    RevertZero = 21,
    RevertLimit = 22,
    RevertCount = 23,
    RevertDiscard = 24,
    RevertOffset = 25,
    RevertRange = 26,
    RevertVec = 27,
    RevertFolioq = 28,
    SingleEntry = 29,
    SingleVec = 30,
    SingleBvec = 31,
    SingleFolioq = 32,
    RestoreEntry = 33,
    RestoreType = 34,
    RestoreApply = 35,
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 36] = [
    Stage::InitEntry,
    Stage::InitUser,
    Stage::InitKvec,
    Stage::InitBvec,
    Stage::InitFolioq,
    Stage::InitXarray,
    Stage::InitDiscard,
    Stage::InitUbuf,
    Stage::ImportEntry,
    Stage::ImportClamp,
    Stage::ImportAccess,
    Stage::ImportInit,
    Stage::AdvanceEntry,
    Stage::AdvanceClamp,
    Stage::AdvanceUbuf,
    Stage::AdvanceXarray,
    Stage::AdvanceVec,
    Stage::AdvanceBvec,
    Stage::AdvanceFolioq,
    Stage::AdvanceDiscard,
    Stage::RevertEntry,
    Stage::RevertZero,
    Stage::RevertLimit,
    Stage::RevertCount,
    Stage::RevertDiscard,
    Stage::RevertOffset,
    Stage::RevertRange,
    Stage::RevertVec,
    Stage::RevertFolioq,
    Stage::SingleEntry,
    Stage::SingleVec,
    Stage::SingleBvec,
    Stage::SingleFolioq,
    Stage::RestoreEntry,
    Stage::RestoreType,
    Stage::RestoreApply,
];

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 36;
#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
fn injected_error() -> c_int {
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
fn error(error: u32) -> c_int {
    -(error as c_int)
}

/// Returns the iterator type.
///
/// # Safety
///
/// `i` must point to a live initialized iterator.
unsafe fn iter_type(i: *const Iter) -> u32 {
    // SAFETY: The caller guarantees a live initialized iterator.
    u32::from(unsafe { (*i).iter_type })
}

/// Returns the remaining segment count.
///
/// # Safety
///
/// `i` must point to a live vector-backed iterator.
unsafe fn nr_segs(i: *const Iter) -> c_ulong {
    // SAFETY: The caller guarantees a live vector-backed iterator.
    unsafe { (*i).__bindgen_anon_2.nr_segs }
}

/// Returns the remaining byte count.
///
/// # Safety
///
/// `i` must point to a live initialized iterator.
unsafe fn count(i: *const Iter) -> usize {
    // SAFETY: The caller guarantees a live initialized iterator.
    unsafe { (*i).__bindgen_anon_1.__bindgen_anon_1.as_ref().count }
}

/// Sets the remaining byte count.
///
/// # Safety
///
/// `i` must point to a live initialized iterator.
unsafe fn set_count(i: *mut Iter, value: usize) {
    // SAFETY: The caller guarantees a live initialized iterator.
    unsafe { (*i).__bindgen_anon_1.__bindgen_anon_1.as_mut().count = value };
}

/// Selects an iterator vector segment.
///
/// # Safety
///
/// `i` must point to a live initialized iterator. `index` must be no greater
/// than its remaining segment count.
unsafe fn select_vec(i: *mut Iter, index: c_ulong, offset: usize) {
    // SAFETY: The caller guarantees the iterator and segment index.
    unsafe { bindings::rust_helper_iov_iter_vec_select(i, index, offset) };
}

/// Advances an iovec, kvec, or bvec iterator.
///
/// # Safety
///
/// `i` must point to a live vector-backed iterator. `size` must not exceed
/// its remaining byte count.
unsafe fn advance_vec(i: *mut Iter, size: usize) {
    // SAFETY: The caller guarantees a live vector-backed iterator.
    if unsafe { count(i) } == 0 {
        return;
    }

    // SAFETY: The caller guarantees that `size` is no greater than `count()`.
    unsafe { set_count(i, count(i) - size) };
    // SAFETY: The caller guarantees a live vector-backed iterator.
    let mut offset = unsafe { (*i).iov_offset } + size;
    let mut index = 0;
    // SAFETY: The caller guarantees a live vector-backed iterator.
    let segments = unsafe { nr_segs(i) };
    loop {
        if index >= segments {
            offset = 0;
            break;
        }
        // SAFETY: The iterator count limits the selected segment range.
        let len = unsafe { bindings::rust_helper_iov_iter_vec_len(i, index) };
        if offset < len {
            break;
        }
        offset -= len;
        index += 1;
    }

    // SAFETY: The selected index is within the live segment array.
    unsafe { select_vec(i, index, offset) };
}

/// Reverts an iovec, kvec, or bvec iterator.
///
/// # Safety
///
/// `i` must point to a live vector-backed iterator. `unroll` must not cross
/// the beginning of its segment array.
unsafe fn revert_vec(i: *mut Iter, mut unroll: usize) {
    loop {
        // SAFETY: The caller guarantees that the previous segment exists.
        let len = unsafe { bindings::rust_helper_iov_iter_vec_prev_len(i) };
        if unroll <= len {
            // SAFETY: The helper moves to the previous valid segment.
            unsafe { bindings::rust_helper_iov_iter_vec_select_prev(i, len - unroll) };
            return;
        }
        // SAFETY: The helper moves to the previous valid segment.
        unsafe { bindings::rust_helper_iov_iter_vec_select_prev(i, 0) };
        unroll -= len;
    }
}

/// Initializes an iovec iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `iov` must remain valid for
/// the iterator lifetime.
#[export]
unsafe extern "C" fn iov_iter_init(
    i: *mut Iter,
    direction: c_uint,
    iov: *const Iovec,
    nr_segs: c_ulong,
    count: usize,
) {
    record(Stage::InitEntry);
    record(Stage::InitUser);
    // SAFETY: The caller supplies writable iterator storage and a stable
    // iovec array.
    unsafe { bindings::rust_helper_iov_iter_init(i, direction, iov, nr_segs, count) };
}

/// Initializes a kvec iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `kvec` must remain valid for
/// the iterator lifetime.
#[export]
unsafe extern "C" fn iov_iter_kvec(
    i: *mut Iter,
    direction: c_uint,
    kvec: *const Kvec,
    nr_segs: c_ulong,
    count: usize,
) {
    record(Stage::InitEntry);
    record(Stage::InitKvec);
    // SAFETY: The caller supplies writable iterator storage and a stable kvec
    // array.
    unsafe { bindings::rust_helper_iov_iter_init_kvec(i, direction, kvec, nr_segs, count) };
}

/// Initializes a bvec iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `bvec` must remain valid for
/// the iterator lifetime.
#[export]
unsafe extern "C" fn iov_iter_bvec(
    i: *mut Iter,
    direction: c_uint,
    bvec: *const BioVec,
    nr_segs: c_ulong,
    count: usize,
) {
    record(Stage::InitEntry);
    record(Stage::InitBvec);
    // SAFETY: The caller supplies writable iterator storage and a stable bvec
    // array.
    unsafe { bindings::rust_helper_iov_iter_init_bvec(i, direction, bvec, nr_segs, count) };
}

/// Initializes a folio-queue iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `folioq` must remain valid
/// and stable for the iterator lifetime.
#[export]
unsafe extern "C" fn iov_iter_folio_queue(
    i: *mut Iter,
    direction: c_uint,
    folioq: *const FolioQueue,
    first_slot: c_uint,
    offset: c_uint,
    count: usize,
) {
    record(Stage::InitEntry);
    record(Stage::InitFolioq);
    // SAFETY: The caller supplies writable iterator storage and a stable
    // folio queue.
    unsafe {
        bindings::rust_helper_iov_iter_init_folioq(i, direction, folioq, first_slot, offset, count)
    };
}

/// Initializes an xarray iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `xarray` must remain valid
/// and stable for the iterator lifetime.
#[export]
unsafe extern "C" fn iov_iter_xarray(
    i: *mut Iter,
    direction: c_uint,
    xarray: *mut XArray,
    start: bindings::loff_t,
    count: usize,
) {
    record(Stage::InitEntry);
    record(Stage::InitXarray);
    // SAFETY: The caller supplies writable iterator storage and a stable
    // xarray.
    unsafe { bindings::rust_helper_iov_iter_init_xarray(i, direction, xarray, start, count) };
}

/// Initializes a discard iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage.
#[export]
unsafe extern "C" fn iov_iter_discard(i: *mut Iter, direction: c_uint, count: usize) {
    record(Stage::InitEntry);
    record(Stage::InitDiscard);
    // SAFETY: The caller supplies writable iterator storage.
    unsafe { bindings::rust_helper_iov_iter_init_discard(i, direction, count) };
}

/// Imports a user buffer as an iterator.
///
/// # Safety
///
/// `i` must point to writable iterator storage. `buf` and `len` describe the
/// user range to validate and retain.
#[export]
unsafe extern "C" fn import_ubuf(
    rw: c_int,
    buf: *mut c_void,
    mut len: usize,
    i: *mut Iter,
) -> c_int {
    record(Stage::ImportEntry);
    // SAFETY: This helper returns the retained kernel cap.
    let max_count = unsafe { bindings::rust_helper_iov_iter_max_rw_count() };
    if len > max_count {
        record(Stage::ImportClamp);
        len = max_count;
    }

    record(Stage::ImportAccess);
    // SAFETY: The user range is checked by the retained access primitive.
    if !unsafe { bindings::rust_helper_iov_iter_access_ok(buf, len) } {
        return -(bindings::EFAULT as c_int);
    }

    record(Stage::ImportInit);
    record(Stage::InitUbuf);
    // SAFETY: The caller supplies writable iterator storage and a validated
    // user range.
    unsafe { bindings::rust_helper_iov_iter_init_ubuf(i, rw as c_uint, buf, len) };
    0
}

/// Advances an iterator.
///
/// # Safety
///
/// `i` must point to a live initialized iterator.
#[export]
unsafe extern "C" fn iov_iter_advance(i: *mut Iter, mut size: usize) {
    record(Stage::AdvanceEntry);
    // SAFETY: The caller guarantees a live initialized iterator.
    let count = unsafe { count(i) };
    if count < size {
        record(Stage::AdvanceClamp);
        size = count;
    }

    // SAFETY: The caller guarantees a live initialized iterator.
    match unsafe { iter_type(i) } {
        ITER_UBUF => {
            record(Stage::AdvanceUbuf);
            // SAFETY: The iterator is live and `size` is capped by its count.
            unsafe {
                (*i).iov_offset += size;
                set_count(i, count - size);
            }
        }
        ITER_XARRAY => {
            record(Stage::AdvanceXarray);
            // SAFETY: The iterator is live and `size` is capped by its count.
            unsafe {
                (*i).iov_offset += size;
                set_count(i, count - size);
            }
        }
        ITER_IOVEC | ITER_KVEC => {
            record(Stage::AdvanceVec);
            // SAFETY: The iterator is a live vector-backed iterator.
            unsafe { advance_vec(i, size) };
        }
        ITER_BVEC => {
            record(Stage::AdvanceBvec);
            // SAFETY: The iterator is a live vector-backed iterator.
            unsafe { advance_vec(i, size) };
        }
        ITER_FOLIOQ => {
            record(Stage::AdvanceFolioq);
            // SAFETY: The iterator is a live folio-queue iterator.
            unsafe {
                if count == 0 {
                    return;
                }
                set_count(i, count - size);
                bindings::rust_helper_iov_iter_folioq_advance_start(i);

                let mut offset = (*i).iov_offset + size;
                loop {
                    let folio_size = bindings::rust_helper_iov_iter_folioq_size(i);
                    if offset < folio_size {
                        break;
                    }
                    offset -= folio_size;
                    bindings::rust_helper_iov_iter_folioq_advance_slot(i);
                    if offset == 0 {
                        break;
                    }
                }
                (*i).iov_offset = offset;
            }
        }
        ITER_DISCARD => {
            record(Stage::AdvanceDiscard);
            // SAFETY: The iterator is live and `size` is capped by its count.
            unsafe { set_count(i, count - size) };
        }
        _ => {}
    }
}

/// Reverts iterator progress.
///
/// # Safety
///
/// `i` must point to a live initialized iterator. `unroll` must not cross the
/// beginning of the represented range.
#[export]
unsafe extern "C" fn iov_iter_revert(i: *mut Iter, mut unroll: usize) {
    record(Stage::RevertEntry);
    if unroll == 0 {
        record(Stage::RevertZero);
        return;
    }

    record(Stage::RevertLimit);
    // SAFETY: This retained invariant reports and rejects an oversized
    // unroll.
    if !unsafe { bindings::rust_helper_iov_iter_revert_limit_ok(unroll) } {
        return;
    }

    record(Stage::RevertCount);
    // SAFETY: The caller guarantees that the resulting count remains valid.
    unsafe { set_count(i, count(i) + unroll) };
    // SAFETY: The caller guarantees a live initialized iterator.
    let iter_type = unsafe { iter_type(i) };
    if iter_type == ITER_DISCARD {
        record(Stage::RevertDiscard);
        return;
    }

    // SAFETY: The caller guarantees a live initialized iterator.
    let offset = unsafe { (*i).iov_offset };
    if unroll <= offset {
        record(Stage::RevertOffset);
        // SAFETY: The iterator is live and the offset retains the unroll.
        unsafe { (*i).iov_offset -= unroll };
        return;
    }

    record(Stage::RevertRange);
    unroll -= offset;
    match iter_type {
        ITER_XARRAY | ITER_UBUF => {
            // SAFETY: C retains the impossible-range invariant.
            unsafe { bindings::rust_helper_iov_iter_revert_bug() };
        }
        ITER_BVEC => {
            record(Stage::RevertVec);
            // SAFETY: The iterator is a live vector-backed iterator.
            unsafe { revert_vec(i, unroll) };
        }
        ITER_FOLIOQ => {
            record(Stage::RevertFolioq);
            // SAFETY: The iterator is a live folio-queue iterator.
            unsafe {
                (*i).iov_offset = 0;
                loop {
                    let folio_size = bindings::rust_helper_iov_iter_folioq_revert_slot(i);
                    if unroll <= folio_size {
                        (*i).iov_offset = folio_size - unroll;
                        break;
                    }
                    unroll -= folio_size;
                }
            }
        }
        _ => {
            record(Stage::RevertVec);
            // SAFETY: The iterator is a live iovec or kvec iterator.
            unsafe { revert_vec(i, unroll) };
        }
    }
}

/// Returns the remaining bytes in the current segment.
///
/// # Safety
///
/// `i` must point to a live initialized iterator.
#[export]
unsafe extern "C" fn iov_iter_single_seg_count(i: *const Iter) -> usize {
    record(Stage::SingleEntry);
    // SAFETY: The caller guarantees a live initialized iterator.
    let iter_type = unsafe { iter_type(i) };
    // SAFETY: The caller guarantees a live initialized iterator.
    let nr_segs = unsafe { nr_segs(i) };
    // SAFETY: The caller guarantees a live initialized iterator.
    let count = unsafe { count(i) };

    if nr_segs > 1 {
        if iter_type == ITER_IOVEC || iter_type == ITER_KVEC {
            record(Stage::SingleVec);
            // SAFETY: The iterator has at least one vector segment.
            let len = unsafe { bindings::rust_helper_iov_iter_vec_len(i, 0) };
            // SAFETY: The caller guarantees a live initialized iterator.
            return min(count, len - unsafe { (*i).iov_offset });
        }
        if iter_type == ITER_BVEC {
            record(Stage::SingleBvec);
            // SAFETY: The iterator has at least one vector segment.
            let len = unsafe { bindings::rust_helper_iov_iter_vec_len(i, 0) };
            // SAFETY: The caller guarantees a live initialized iterator.
            return min(count, len - unsafe { (*i).iov_offset });
        }
    }

    if iter_type == ITER_FOLIOQ {
        record(Stage::SingleFolioq);
        if count == 0 {
            return 0;
        }
        // SAFETY: The iterator points at a live folio-queue slot.
        return min(
            unsafe { bindings::rust_helper_iov_iter_folioq_size(i) },
            count,
        );
    }
    count
}

/// Restores a saved iterator state.
///
/// # Safety
///
/// `i` must point to a live iterator initialized for the saved state type.
/// `state` must contain a snapshot from the same iterator.
#[export]
unsafe extern "C" fn iov_iter_restore(i: *mut Iter, state: *mut IterState) {
    record(Stage::RestoreEntry);
    // SAFETY: The caller guarantees a live initialized iterator.
    if !unsafe { bindings::rust_helper_iov_iter_restore_type_ok(i) } {
        return;
    }

    record(Stage::RestoreType);
    record(Stage::RestoreApply);
    // SAFETY: The retained helper restores layout fields and vector pointers.
    unsafe { bindings::rust_helper_iov_iter_restore_apply(i, state) };
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_iov_iter_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_iov_iter_state_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_iov_iter_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_iov_iter_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_IOV_ITER_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_iov_iter_state_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return error(bindings::EINVAL);
    };
    record(stage);
    if fail_requested(stage) {
        injected_error()
    } else {
        error(bindings::EINVAL)
    }
}
