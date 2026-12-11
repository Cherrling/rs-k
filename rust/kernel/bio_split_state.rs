// SPDX-License-Identifier: GPL-2.0-only

//! Native BIO split-boundary and submission state.
//!
//! Rust owns queue-limit boundary selection, request segment accounting,
//! discard and write-zeroes split calculation, zone append validation,
//! operation dispatch, split allocation, chaining, tracing, throttling, and
//! submission. C retains the shared layouts and low-level block primitives.

use crate::bindings;
use crate::bio_block_lifecycle::{
    chain_bio, endio_with_status, operation, sector_count, split_bio, BLK_STS_IOERR, REQ_ATOMIC,
    REQ_NOWAIT, REQ_OP_DISCARD, REQ_OP_READ, REQ_OP_SECURE_ERASE, REQ_OP_WRITE,
    REQ_OP_WRITE_ZEROES, REQ_OP_ZONE_APPEND,
};
use crate::ffi::{c_int, c_uint};
use core::cmp::min;
use core::ptr;
use macros::export;

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Bio = bindings::bio;
type BioSet = bindings::bio_set;
type Cursor = bindings::rust_bio_split_cursor;
type Limits = bindings::queue_limits;

const BIO_MAX_SIZE: c_uint = bindings::BIO_MAX_SIZE as c_uint;
const EAGAIN: c_int = bindings::EAGAIN as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const SECTOR_SHIFT: c_uint = bindings::SECTOR_SHIFT as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    IoEntry = 0,
    CryptoMask = 1,
    IoIter = 2,
    IoAlign = 3,
    IoGap = 4,
    IoFit = 5,
    IoSegments = 6,
    IoAtomic = 7,
    IoNowait = 8,
    IoAlignDown = 9,
    IoPublish = 10,
    SubmitEntry = 11,
    SubmitError = 12,
    SubmitChain = 13,
    SubmitTrace = 14,
    SubmitFail = 15,
    SubmitThrottle = 16,
    SubmitDispatch = 17,
    DispatchIo = 18,
    DispatchZone = 19,
    DispatchDiscard = 20,
    DispatchZeroes = 21,
    DispatchOther = 22,
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 23] = [
    Stage::IoEntry,
    Stage::CryptoMask,
    Stage::IoIter,
    Stage::IoAlign,
    Stage::IoGap,
    Stage::IoFit,
    Stage::IoSegments,
    Stage::IoAtomic,
    Stage::IoNowait,
    Stage::IoAlignDown,
    Stage::IoPublish,
    Stage::SubmitEntry,
    Stage::SubmitError,
    Stage::SubmitChain,
    Stage::SubmitTrace,
    Stage::SubmitFail,
    Stage::SubmitThrottle,
    Stage::SubmitDispatch,
    Stage::DispatchIo,
    Stage::DispatchZone,
    Stage::DispatchDiscard,
    Stage::DispatchZeroes,
    Stage::DispatchOther,
];

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 23;
#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn op(bio: *const Bio) -> c_uint {
    operation(bio)
}

#[inline]
fn sectors(bio: *const Bio) -> c_uint {
    sector_count(bio)
}

#[inline]
fn round_down(value: c_uint, align: c_uint) -> c_uint {
    value - value % align
}

#[inline]
fn is_power_of_two(value: c_uint) -> bool {
    value.is_power_of_two()
}

#[inline]
fn max_allowed_sectors(lim: *const Limits) -> c_uint {
    // SAFETY: The caller supplies live queue limits.
    let block_size = unsafe { (*lim).logical_block_size };
    round_down(BIO_MAX_SIZE, block_size) >> SECTOR_SHIFT
}

#[inline]
fn boundary_sectors(lim: *const Limits, is_atomic: bool) -> c_uint {
    // SAFETY: The caller supplies live queue limits.
    let atomic = unsafe { (*lim).atomic_write_boundary_sectors };
    if is_atomic && atomic != 0 {
        return atomic;
    }
    // SAFETY: The caller supplies live queue limits.
    unsafe { (*lim).chunk_sectors }
}

#[inline]
fn boundary_sectors_left(offset: u64, boundary: c_uint) -> c_uint {
    if !is_power_of_two(boundary) {
        return boundary - (offset % u64::from(boundary)) as c_uint;
    }
    boundary - (offset as c_uint & (boundary - 1))
}

fn max_io_size(bio: *const Bio, lim: *const Limits) -> c_uint {
    // SAFETY: The caller supplies live queue limits.
    let pbs = unsafe { (*lim).physical_block_size } >> SECTOR_SHIFT;
    // SAFETY: The caller supplies live queue limits.
    let lbs = unsafe { (*lim).logical_block_size } >> SECTOR_SHIFT;
    // SAFETY: The caller supplies a live BIO.
    let is_atomic = unsafe { (*bio).bi_opf & REQ_ATOMIC != 0 };
    let boundary_sectors = boundary_sectors(lim, is_atomic);
    // SAFETY: The caller supplies a live BIO.
    let sector = unsafe { (*bio).bi_iter.bi_sector };

    let max_sectors = match op(bio) {
        REQ_OP_WRITE_ZEROES => {
            // SAFETY: The caller supplies live queue limits.
            unsafe { (*lim).max_write_zeroes_sectors }
        }
        _ if is_atomic => {
            // SAFETY: The caller supplies live queue limits.
            unsafe { (*lim).atomic_write_max_sectors }
        }
        _ => {
            // SAFETY: The caller supplies live queue limits.
            unsafe { (*lim).max_sectors }
        }
    };
    let max_sectors = if boundary_sectors != 0 {
        min(max_sectors, boundary_sectors_left(sector, boundary_sectors))
    } else {
        max_sectors
    };

    let start = sector as c_uint & (pbs - 1);
    let end = (start + max_sectors) & !(pbs - 1);
    if end > start {
        end - start
    } else {
        max_sectors & !(lbs - 1)
    }
}

fn bvec_split_segs(
    lim: *const Limits,
    bv: *const bindings::bio_vec,
    nsegs: &mut c_uint,
    bytes: &mut c_uint,
    max_segs: c_uint,
    max_bytes: c_uint,
) -> bool {
    let max_len = max_bytes - *bytes;
    // SAFETY: The caller supplies a live vector.
    let bv_len = unsafe { (*bv).bv_len };
    let mut len = min(bv_len, max_len);
    let mut total_len = 0;

    while len != 0 && *nsegs < max_segs {
        // SAFETY: The caller supplies a live vector.
        let paddr = unsafe { bindings::rust_helper_bio_split_bvec_phys(bv) };
        // SAFETY: The retained operation has no additional preconditions.
        let seg_size = unsafe {
            bindings::rust_helper_bio_split_max_segment_size(lim, paddr + u64::from(total_len), len)
        };
        *nsegs += 1;
        total_len += seg_size;
        len -= seg_size;
        // SAFETY: The caller supplies live queue limits and a live vector.
        if (unsafe { (*bv).bv_offset + total_len }) & unsafe { (*lim).virt_boundary_mask } as c_uint
            != 0
        {
            break;
        }
    }

    *bytes += total_len;
    len != 0 || bv_len > max_len
}

fn split_alignment(bio: *const Bio, lim: *const Limits) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    let write = unsafe { bindings::rust_helper_bio_split_op_is_write(bio) };
    // SAFETY: The caller supplies live queue limits.
    let granularity = unsafe { (*lim).zone_write_granularity };
    if write && granularity != 0 {
        return granularity;
    }
    // SAFETY: The caller supplies live queue limits.
    unsafe { (*lim).logical_block_size }
}

/// Calculates a split boundary from BIO vectors and queue limits.
///
/// # Safety
///
/// The BIO and queue limits must remain live and `segs` must be writable.
unsafe fn split_io_at(
    bio: *mut Bio,
    lim: *const Limits,
    segs: *mut c_uint,
    max_bytes: c_uint,
    mut len_align_mask: c_uint,
) -> c_int {
    record(Stage::IoEntry);
    if stage_failure(Stage::IoEntry) {
        return -EAGAIN;
    }

    record(Stage::CryptoMask);
    // SAFETY: The caller supplies a live BIO.
    let crypto_mask = unsafe { bindings::rust_helper_bio_split_crypto_mask(bio) };
    // SAFETY: The caller supplies live queue limits.
    let mut start_align_mask = unsafe { (*lim).dma_alignment };
    start_align_mask |= crypto_mask;
    len_align_mask |= crypto_mask;

    let mut cursor = Cursor {
        iter: bindings::bvec_iter::default(),
        bv: bindings::bio_vec::default(),
    };
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_split_cursor_init(bio, &mut cursor) };
    let mut nsegs = 0;
    let mut bytes = 0;
    let mut gaps = 0;
    let mut previous = bindings::bio_vec::default();
    let mut has_previous = false;

    loop {
        // SAFETY: The caller supplies a live BIO.
        if !unsafe { bindings::rust_helper_bio_split_cursor_next(bio, &mut cursor) } {
            break;
        }
        record(Stage::IoIter);
        if (cursor.bv.bv_offset & start_align_mask) != 0 || (cursor.bv.bv_len & len_align_mask) != 0
        {
            record(Stage::IoAlign);
            return -EINVAL;
        }

        if has_previous {
            // SAFETY: The retained operation has no additional preconditions.
            if unsafe {
                bindings::rust_helper_bio_split_gap_to_prev(lim, &mut previous, cursor.bv.bv_offset)
            } {
                record(Stage::IoGap);
                // SAFETY: The caller supplies a live BIO and output pointer.
                return unsafe { split_decision(bio, lim, segs, nsegs, bytes, gaps) };
            }
            gaps |= cursor.bv.bv_offset | (previous.bv_offset + previous.bv_len);
        }

        // SAFETY: The caller supplies live queue limits.
        // SAFETY: The caller supplies live queue limits.
        let max_segments = c_uint::from(unsafe { (*lim).max_segments });
        // SAFETY: The caller supplies live queue limits.
        let max_fast_segment_size = unsafe { (*lim).max_fast_segment_size };
        if nsegs < max_segments
            && bytes + cursor.bv.bv_len <= max_bytes
            && cursor.bv.bv_offset + cursor.bv.bv_len <= max_fast_segment_size
        {
            nsegs += 1;
            bytes += cursor.bv.bv_len;
        } else {
            record(Stage::IoFit);
            if bvec_split_segs(
                lim,
                &cursor.bv,
                &mut nsegs,
                &mut bytes,
                max_segments,
                max_bytes,
            ) {
                // SAFETY: The caller supplies a live BIO and output pointer.
                return unsafe { split_decision(bio, lim, segs, nsegs, bytes, gaps) };
            }
        }
        record(Stage::IoSegments);
        previous = cursor.bv;
        has_previous = true;
    }

    // SAFETY: The caller supplies a writable output pointer.
    unsafe {
        *segs = nsegs;
        (*bio).bi_bvec_gap_bit = gap_bit(gaps);
    }
    record(Stage::IoPublish);
    0
}

/// Publishes a split decision or returns its restriction error.
///
/// # Safety
///
/// The BIO and queue limits must remain live and `segs` must be writable.
unsafe fn split_decision(
    bio: *mut Bio,
    lim: *const Limits,
    segs: *mut c_uint,
    nsegs: c_uint,
    bytes: c_uint,
    gaps: c_uint,
) -> c_int {
    // SAFETY: The caller supplies a live BIO.
    let flags = unsafe { (*bio).bi_opf };
    if flags & REQ_ATOMIC != 0 {
        record(Stage::IoAtomic);
        return -EINVAL;
    }
    if flags & REQ_NOWAIT != 0 {
        record(Stage::IoNowait);
        return -EAGAIN;
    }

    // SAFETY: The caller supplies a writable output pointer.
    unsafe { *segs = nsegs };
    record(Stage::IoAlignDown);
    let bytes = round_down(bytes, split_alignment(bio, lim));
    if bytes == 0 || stage_failure(Stage::IoAlignDown) {
        return -EINVAL;
    }
    // SAFETY: The caller supplies a live BIO.
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_split_clear_polled(bio) };
    // SAFETY: The caller supplies a live BIO.
    unsafe { (*bio).bi_bvec_gap_bit = gap_bit(gaps) };
    record(Stage::IoPublish);
    (bytes >> SECTOR_SHIFT) as c_int
}

fn gap_bit(gaps: c_uint) -> u8 {
    if gaps == 0 {
        0
    } else {
        (gaps.trailing_zeros() + 1) as u8
    }
}

/// Checks and calculates one BIO split boundary.
///
/// # Safety
///
/// The BIO and queue limits must remain live and `segs` must be writable.
#[export]
unsafe extern "C" fn bio_split_io_at(
    bio: *mut Bio,
    lim: *const Limits,
    segs: *mut c_uint,
    max_bytes: c_uint,
    len_align_mask: c_uint,
) -> c_int {
    // SAFETY: Forward the caller's live object and output contracts.
    unsafe { split_io_at(bio, lim, segs, max_bytes, len_align_mask) }
}

/// Splits, chains, and submits the leading part of a BIO.
///
/// # Safety
///
/// The BIO and BIO set must remain live until the split part completes.
#[export]
unsafe extern "C" fn bio_submit_split_bioset(
    bio: *mut Bio,
    split_sectors: c_uint,
    bs: *mut BioSet,
) -> *mut Bio {
    record(Stage::SubmitEntry);
    if stage_failure(Stage::SubmitEntry) {
        endio_with_status(bio, BLK_STS_IOERR);
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live BIO and BIO set.
    // SAFETY: The helper exposes the retained allocation mask.
    let gfp = unsafe { bindings::rust_helper_bio_split_gfp_noio() };
    // SAFETY: The caller supplies a live BIO and BIO set.
    let split = unsafe { split_bio(bio, split_sectors as c_int, gfp, bs) };
    // SAFETY: The helper inspects an error pointer or a live split BIO.
    if unsafe { bindings::rust_helper_bio_split_is_error(split) } {
        record(Stage::SubmitError);
        // SAFETY: The helper converts the split error.
        let status = unsafe { bindings::rust_helper_bio_split_error_status(split) };
        endio_with_status(bio, status);
        return ptr::null_mut();
    }

    record(Stage::SubmitChain);
    // SAFETY: The split and parent own linked completion references.
    unsafe { chain_bio(split, bio) };
    record(Stage::SubmitTrace);
    // SAFETY: The split and parent remain live for tracing.
    unsafe { bindings::rust_helper_bio_split_trace(split, bio) };
    // SAFETY: The callback inspects the parent zone state.
    crate::warn_on!(unsafe { bindings::rust_helper_bio_split_zone_plugging(bio) });

    record(Stage::SubmitFail);
    // SAFETY: The callback inspects the parent fault state.
    if unsafe { bindings::rust_helper_bio_split_should_fail(bio) } {
        endio_with_status(bio, BLK_STS_IOERR);
    } else {
        record(Stage::SubmitThrottle);
        // SAFETY: The callback inspects throttle state.
        if !unsafe { bindings::rust_helper_bio_split_throttle(bio) } {
            record(Stage::SubmitDispatch);
            // SAFETY: The parent is validated and owns one submission.
            unsafe { bindings::rust_helper_bio_split_submit_noacct(bio) };
        }
    }
    split
}

/// Allocates, chains, and submits a positive split boundary.
///
/// # Safety
///
/// The BIO and its BIO set must remain live until completion.
unsafe fn submit_split_linked(bio: *mut Bio, split_sectors: c_int) -> *mut Bio {
    if split_sectors < 0 {
        // SAFETY: The retained operation has no additional preconditions.
        let status = unsafe { bindings::rust_helper_bio_split_errno_status(split_sectors) };
        endio_with_status(bio, status);
        return ptr::null_mut();
    }
    if split_sectors == 0 {
        return bio;
    }

    // SAFETY: The helper selects the standard split BIO set.
    let bs = unsafe { bindings::rust_helper_bio_split_standard_bioset(bio) };
    // SAFETY: The source device supplies the standard split BIO set.
    let split = unsafe { bio_submit_split_bioset(bio, split_sectors as c_uint, bs) };
    if !split.is_null() {
        // SAFETY: The returned split BIO is live.
        unsafe { bindings::rust_helper_bio_split_set_nomerge(split) };
    }
    split
}

/// Splits a read or write BIO to queue limits.
///
/// # Safety
///
/// The BIO, queue limits, and segment output must remain live.
#[export]
unsafe extern "C" fn bio_split_rw(
    bio: *mut Bio,
    lim: *const Limits,
    nr_segs: *mut c_uint,
) -> *mut Bio {
    let max_bytes = max_io_size(bio, lim) << SECTOR_SHIFT;
    // SAFETY: The caller supplies a live BIO, limits, and output.
    // SAFETY: The caller supplies live queue limits.
    let alignment = unsafe { (*lim).dma_alignment };
    // SAFETY: The caller supplies a live BIO, limits, and output.
    let split_sectors = unsafe { split_io_at(bio, lim, nr_segs, max_bytes, alignment) };
    // SAFETY: Forward the split decision to the submission state.
    unsafe { submit_split_linked(bio, split_sectors) }
}

/// Validates a zone-append BIO without splitting it.
///
/// # Safety
///
/// The BIO, queue limits, and segment output must remain live.
#[export]
unsafe extern "C" fn bio_split_zone_append(
    bio: *mut Bio,
    lim: *const Limits,
    nr_segs: *mut c_uint,
) -> *mut Bio {
    // SAFETY: The caller supplies live queue limits.
    let max_bytes = unsafe { (*lim).max_zone_append_sectors } << SECTOR_SHIFT;
    // SAFETY: The caller supplies a live BIO, limits, and output.
    // SAFETY: The caller supplies live queue limits.
    let alignment = unsafe { (*lim).dma_alignment };
    // SAFETY: The caller supplies a live BIO, limits, and output.
    let mut split_sectors = unsafe { split_io_at(bio, lim, nr_segs, max_bytes, alignment) };
    crate::warn_on!(split_sectors > 0);
    if split_sectors > 0 {
        split_sectors = -EINVAL;
    }
    // SAFETY: Forward the validated split state.
    unsafe { submit_split_linked(bio, split_sectors) }
}

/// Splits a discard or secure erase BIO at an aligned boundary.
///
/// # Safety
///
/// The BIO, queue limits, and segment output must remain live.
#[export]
unsafe extern "C" fn bio_split_discard(
    bio: *mut Bio,
    lim: *const Limits,
    nsegs: *mut c_uint,
) -> *mut Bio {
    // SAFETY: The caller supplies a writable segment count.
    unsafe { *nsegs = 1 };
    let max_sectors = if op(bio) == REQ_OP_SECURE_ERASE {
        // SAFETY: The caller supplies live queue limits.
        unsafe { (*lim).max_secure_erase_sectors }
    } else {
        // SAFETY: The caller supplies live queue limits.
        unsafe { (*lim).max_discard_sectors }
    };
    // SAFETY: The caller supplies live queue limits.
    let mut granularity = unsafe { (*lim).discard_granularity } >> SECTOR_SHIFT;
    granularity = granularity.max(1);
    let mut max_discard_sectors = min(max_sectors, max_allowed_sectors(lim));
    max_discard_sectors -= max_discard_sectors % granularity;
    if max_discard_sectors == 0 || sectors(bio) <= max_discard_sectors {
        return bio;
    }

    let mut split_sectors = max_discard_sectors;
    // SAFETY: The caller supplies a live BIO and queue limits.
    let (bio_sector, alignment) = unsafe {
        (
            (*bio).bi_iter.bi_sector,
            (*lim).discard_alignment >> SECTOR_SHIFT,
        )
    };
    let mut tmp = bio_sector + u64::from(split_sectors) - u64::from(alignment % granularity);
    tmp %= u64::from(granularity);
    if split_sectors > tmp as c_uint {
        split_sectors -= tmp as c_uint;
    }
    // SAFETY: Forward the aligned discard split state.
    unsafe { submit_split_linked(bio, split_sectors as c_int) }
}

/// Splits a write-zeroes BIO to its queue limit.
///
/// # Safety
///
/// The BIO, queue limits, and segment output must remain live.
#[export]
unsafe extern "C" fn bio_split_write_zeroes(
    bio: *mut Bio,
    lim: *const Limits,
    nsegs: *mut c_uint,
) -> *mut Bio {
    let max_sectors = max_io_size(bio, lim);
    // SAFETY: The caller supplies a writable segment count.
    unsafe { *nsegs = 0 };
    if max_sectors == 0 || sectors(bio) <= max_sectors {
        return bio;
    }
    // SAFETY: Forward the write-zeroes split state.
    unsafe { submit_split_linked(bio, max_sectors as c_int) }
}

/// Dispatches a BIO through operation-specific split logic.
///
/// # Safety
///
/// The BIO and queue limits must remain live and `nr_segs` must be writable.
unsafe fn split_to_limits(bio: *mut Bio, lim: *const Limits, nr_segs: *mut c_uint) -> *mut Bio {
    match op(bio) {
        REQ_OP_READ | REQ_OP_WRITE => {
            record(Stage::DispatchIo);
            // SAFETY: The callback inspects the live BIO and limits.
            if unsafe { bindings::rust_helper_bio_split_may_need(bio, lim) } {
                // SAFETY: The BIO and limits are live.
                unsafe { bio_split_rw(bio, lim, nr_segs) }
            } else {
                // SAFETY: The caller supplies a writable segment output.
                unsafe { *nr_segs = 1 };
                bio
            }
        }
        REQ_OP_ZONE_APPEND => {
            record(Stage::DispatchZone);
            // SAFETY: The BIO and limits are live.
            unsafe { bio_split_zone_append(bio, lim, nr_segs) }
        }
        REQ_OP_DISCARD | REQ_OP_SECURE_ERASE => {
            record(Stage::DispatchDiscard);
            // SAFETY: The BIO and limits are live.
            unsafe { bio_split_discard(bio, lim, nr_segs) }
        }
        REQ_OP_WRITE_ZEROES => {
            record(Stage::DispatchZeroes);
            // SAFETY: The BIO and limits are live.
            unsafe { bio_split_write_zeroes(bio, lim, nr_segs) }
        }
        _ => {
            record(Stage::DispatchOther);
            // SAFETY: The caller supplies a writable segment output.
            unsafe { *nr_segs = 0 };
            bio
        }
    }
}

/// Dispatches a BIO through queue-limit splitting.
///
/// # Safety
///
/// The BIO, queue limits, and segment output must remain live.
#[export]
unsafe extern "C" fn __bio_split_to_limits(
    bio: *mut Bio,
    lim: *const Limits,
    nr_segs: *mut c_uint,
) -> *mut Bio {
    // SAFETY: Forward the caller's live object and output contracts.
    unsafe { split_to_limits(bio, lim, nr_segs) }
}

/// Splits a BIO to the limits of its block device.
///
/// # Safety
///
/// The BIO and its device must remain live through submission.
#[export]
unsafe extern "C" fn bio_split_to_limits(bio: *mut Bio) -> *mut Bio {
    // SAFETY: The helper reads the live BIO device.
    let lim = unsafe { bindings::rust_helper_bio_split_bdev_limits(bio) };
    let mut nr_segs = 0;
    // SAFETY: The BIO and derived limits are live.
    unsafe { split_to_limits(bio, lim, &mut nr_segs) }
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_split_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_split_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_split_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_split_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BIO_SPLIT_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_split_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return -EINVAL;
    };
    record(stage);
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        -EAGAIN
    } else {
        -EINVAL
    }
}
