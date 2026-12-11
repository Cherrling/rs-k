// SPDX-License-Identifier: GPL-2.0-only

//! Native BIO allocation, chaining, submission, waiting, and completion.
//!
//! Rust owns allocation-cache policy, allocation rollback, BIO references,
//! cloning and chaining transitions, request validation, dispatch selection,
//! synchronous completion, split arithmetic, trimming, and final release.
//! C retains the BIO and request layouts, slab and mempool storage, per-CPU
//! cache storage, completion primitives, device predicates, cgroup operations,
//! integrity and crypto operations, tracing, accounting, and driver dispatch.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_void},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type Bio = bindings::bio;
type BioSet = bindings::bio_set;
type BioVec = bindings::bio_vec;
type BlockDevice = bindings::block_device;
type Completion = bindings::completion;
type Gfp = bindings::gfp_t;
type BlkOpf = bindings::blk_opf_t;
type BlkStatus = bindings::blk_status_t;

const ALLOC_CACHE_THRESHOLD: c_uint = 16;
const ALLOC_CACHE_MAX: c_uint = 256;
const BIO_INLINE_VECS: u16 = bindings::RUST_BIO_INLINE_VECS as u16;
const BIO_MAX_VECS: u16 = bindings::RUST_BIO_MAX_VECS as u16;
const BIO_MAX_INLINE_VECS: u16 = bindings::RUST_BIO_MAX_INLINE_VECS as u16;
const BIO_MAX_SECTORS: u64 = (u32::MAX >> 9) as u64;

const BIO_CLONED: c_uint = bindings::BIO_CLONED;
const BIO_CHAIN: c_uint = bindings::BIO_CHAIN;
const BIO_REFFED: c_uint = bindings::BIO_REFFED;
const BIO_TRACE_COMPLETION: c_uint = bindings::BIO_TRACE_COMPLETION;
const BIO_REMAPPED: c_uint = bindings::BIO_REMAPPED;
const BIO_COMPLETE_IN_TASK: c_uint = bindings::BIO_COMPLETE_IN_TASK;

const REQ_SYNC: BlkOpf = 1 << 11;
const REQ_FUA: BlkOpf = 1 << 17;
const REQ_PREFLUSH: BlkOpf = 1 << 18;
pub(crate) const REQ_NOWAIT: BlkOpf = 1 << 21;
const REQ_ALLOC_CACHE: BlkOpf = 1 << 23;
pub(crate) const REQ_ATOMIC: BlkOpf = 1 << 27;

pub(crate) const REQ_OP_READ: c_uint = bindings::req_op_REQ_OP_READ;
pub(crate) const REQ_OP_WRITE: c_uint = bindings::req_op_REQ_OP_WRITE;
const REQ_OP_FLUSH: c_uint = bindings::req_op_REQ_OP_FLUSH;
pub(crate) const REQ_OP_DISCARD: c_uint = bindings::req_op_REQ_OP_DISCARD;
pub(crate) const REQ_OP_SECURE_ERASE: c_uint = bindings::req_op_REQ_OP_SECURE_ERASE;
pub(crate) const REQ_OP_ZONE_APPEND: c_uint = bindings::req_op_REQ_OP_ZONE_APPEND;
pub(crate) const REQ_OP_WRITE_ZEROES: c_uint = bindings::req_op_REQ_OP_WRITE_ZEROES;
const REQ_OP_ZONE_OPEN: c_uint = bindings::req_op_REQ_OP_ZONE_OPEN;
const REQ_OP_ZONE_CLOSE: c_uint = bindings::req_op_REQ_OP_ZONE_CLOSE;
const REQ_OP_ZONE_FINISH: c_uint = bindings::req_op_REQ_OP_ZONE_FINISH;
const REQ_OP_ZONE_RESET: c_uint = bindings::req_op_REQ_OP_ZONE_RESET;
const REQ_OP_ZONE_RESET_ALL: c_uint = bindings::req_op_REQ_OP_ZONE_RESET_ALL;

const BLK_STS_OK: BlkStatus = bindings::BLK_STS_OK as BlkStatus;
const BLK_STS_NOTSUPP: BlkStatus = 1;
pub(crate) const BLK_STS_IOERR: BlkStatus = 10;
const BLK_QC_T_NONE: u32 = bindings::BLK_QC_T_NONE as u32;
const BLKDEV_ZERO_KILLABLE: c_uint = bindings::BLKDEV_ZERO_KILLABLE;

const EINVAL: c_int = bindings::EINVAL as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;
const EINTR: c_int = bindings::EINTR as c_int;

type SubmitFn = Option<unsafe extern "C" fn(*mut Bio, *mut c_void)>;

#[cfg(CONFIG_BIO_BLOCK_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_bio_test_failure(stage) }
}

#[cfg(not(CONFIG_BIO_BLOCK_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn flag(bio: *const Bio, bit: c_uint) -> bool {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_flag(bio, bit) }
}

#[inline]
fn set_flag(bio: *mut Bio, bit: c_uint) {
    // SAFETY: The caller owns the BIO state transition.
    unsafe { bindings::rust_helper_bio_set_flag(bio, bit) };
}

#[inline]
fn clear_flag(bio: *mut Bio, bit: c_uint) {
    // SAFETY: The caller owns the BIO state transition.
    unsafe { bindings::rust_helper_bio_clear_flag(bio, bit) };
}

#[inline]
fn bio_op(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_op(bio) }
}

#[inline]
fn sectors(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_sectors(bio) }
}

#[inline]
fn err_ptr(error: c_int) -> *mut Bio {
    // SAFETY: The helper constructs a canonical kernel error pointer.
    unsafe { bindings::rust_helper_bio_err_ptr(error) }
}

#[inline]
fn endio_status(bio: *mut Bio, status: BlkStatus) {
    // SAFETY: The caller owns the BIO completion contract.
    unsafe {
        (*bio).bi_status = status;
        bio_endio(bio);
    }
}

#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
pub(crate) fn endio_with_status(bio: *mut Bio, status: BlkStatus) {
    endio_status(bio, status);
}

#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
pub(crate) fn operation(bio: *const Bio) -> c_uint {
    bio_op(bio)
}

#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
pub(crate) fn sector_count(bio: *const Bio) -> c_uint {
    sectors(bio)
}

/// Initializes the unconditional and configuration-dependent layout fields.
///
/// # Safety
///
/// `bio` must name writable storage and the optional fields must be unowned.
unsafe fn init_layout(
    bio: *mut Bio,
    bdev: *mut BlockDevice,
    table: *mut BioVec,
    max_vecs: u16,
    opf: BlkOpf,
) {
    // SAFETY: The caller supplies writable BIO storage.
    unsafe {
        (*bio).bi_next = ptr::null_mut();
        (*bio).bi_bdev = bdev;
        (*bio).bi_opf = opf;
        (*bio).bi_flags = 0;
        (*bio).bi_ioprio = 0;
        (*bio).bi_write_hint = 0;
        (*bio).bi_write_stream = 0;
        (*bio).bi_status = 0;
        (*bio).bi_bvec_gap_bit = 0;
        (*bio).bi_iter = bindings::bvec_iter::default();
        (*bio).bi_end_io = None;
        (*bio).bi_private = ptr::null_mut();
        (*bio).bi_vcnt = 0;
        (*bio).bi_max_vecs = max_vecs;
        (*bio).bi_io_vec = table;
        (*bio).bi_pool = ptr::null_mut();
        (*bio).__bindgen_anon_1.bi_cookie = BLK_QC_T_NONE;
        bindings::rust_helper_bio_clear_optional_fields(bio);
        bindings::rust_helper_bio_set_remaining(bio, 1);
        bindings::rust_helper_bio_set_count(bio, 1);
    }

    if !bdev.is_null() {
        // SAFETY: A non-null device remains live for association.
        unsafe { bindings::rust_helper_bio_associate_blkg(bio) };
    }
}

/// Frees a BIO and the bvec storage selected by its allocation policy.
///
/// # Safety
///
/// `bio` must own the final reference and have a valid `bi_pool`.
unsafe fn free_bio(bio: *mut Bio) {
    // SAFETY: The caller transfers final ownership.
    let bs = unsafe { (*bio).bi_pool };
    // SAFETY: The caller supplies the final live BIO object.
    crate::warn_on!(unsafe { bs.is_null() || (*bio).bi_max_vecs > BIO_MAX_VECS });

    // SAFETY: The caller owns all protocol contexts.
    unsafe {
        bio_uninit(bio);
    }

    // SAFETY: The final BIO no longer owns the bvec storage or object.
    unsafe {
        if (*bio).bi_max_vecs == BIO_MAX_VECS {
            bindings::rust_helper_bio_free_bvecs_to_pool(bs, (*bio).bi_io_vec.cast());
        } else if (*bio).bi_max_vecs > BIO_INLINE_VECS {
            bindings::rust_helper_bio_free_bvecs_to_slab(
                (*bio).bi_max_vecs,
                (*bio).bi_io_vec.cast(),
            );
        }
        bindings::rust_helper_bio_free_to_pool(bs, bio);
    }
}

/// Allocates a BIO from the allocation cache or the slab fast path.
///
/// # Safety
///
/// `bs` must remain live and the caller owns allocation-side state.
unsafe fn alloc_cached_or_slab(bs: *mut BioSet, gfp: Gfp, fail_slab: bool) -> *mut Bio {
    let mut cpu = 0;
    // SAFETY: The caller owns allocation-side cache state.
    let cache = unsafe { bindings::rust_helper_bio_alloc_cache_get(bs, &mut cpu) };
    // SAFETY: The current CPU remains pinned until the matching put.
    let mut bio = unsafe { bindings::rust_helper_bio_alloc_cache_pop(cache) };
    if bio.is_null() {
        // SAFETY: The current CPU remains pinned and task-side callers own the list.
        if unsafe { bindings::rust_helper_bio_alloc_cache_nr_irq(cache) } >= ALLOC_CACHE_THRESHOLD {
            // SAFETY: A task-side caller owns the ordinary free list.
            unsafe {
                bindings::rust_helper_bio_alloc_cache_splice_irq(cache);
                bio = bindings::rust_helper_bio_alloc_cache_pop(cache);
            }
        }
    }
    // SAFETY: This releases the preemption guard acquired above.
    unsafe { bindings::rust_helper_bio_alloc_cache_put(cpu) };

    if !bio.is_null() {
        // SAFETY: The cache entry is now owned by this allocation.
        unsafe {
            (*bio).bi_pool = bs;
            bindings::rust_helper_bio_kmemleak_alloc(bio);
        }
        return bio;
    }

    if fail_slab {
        return ptr::null_mut();
    }
    // SAFETY: The helper returns a slab object with the BIO front pad applied.
    unsafe { bindings::rust_helper_bio_alloc_slab(bs, gfp) }
}

/// Makes a failed allocation return through the caller's normal release path.
///
/// # Safety
///
/// `bio` must be a fresh object allocated from `bs`.
unsafe fn free_failed_allocation(bs: *mut BioSet, bio: *mut Bio) {
    if bio.is_null() {
        return;
    }
    // SAFETY: The fresh object has no protocol contexts and is not visible.
    unsafe { bindings::rust_helper_bio_free_to_pool(bs, bio) };
}

/// Releases a BIO through the per-CPU cache when its context permits it.
///
/// # Safety
///
/// The caller must own the final BIO reference.
unsafe fn put_percpu_cache(bio: *mut Bio) {
    let mut cpu = 0;
    // SAFETY: The final reference implies the BIO set and cache remain live.
    let cache = unsafe { bindings::rust_helper_bio_alloc_cache_get((*bio).bi_pool, &mut cpu) };
    // SAFETY: The count is advisory and the current CPU remains pinned.
    let full = unsafe {
        bindings::rust_helper_bio_alloc_cache_nr(cache)
            + bindings::rust_helper_bio_alloc_cache_nr_irq(cache)
            > ALLOC_CACHE_MAX
    };
    if full {
        // SAFETY: This releases the preemption guard acquired above.
        unsafe { bindings::rust_helper_bio_alloc_cache_put(cpu) };
        // SAFETY: The final reference transfers to the ordinary free path.
        unsafe { free_bio(bio) };
        return;
    }

    // SAFETY: The context helper reads the current execution state.
    if unsafe { bindings::rust_helper_bio_in_task() } {
        // SAFETY: The caller owns the final object and protocol contexts.
        unsafe {
            bio_uninit(bio);
            bindings::rust_helper_bio_cache_push_task(cache, bio);
            bindings::rust_helper_bio_kmemleak_free(bio);
        }
    // SAFETY: The context helper reads the current execution state.
    } else if unsafe { bindings::rust_helper_bio_in_hardirq() } {
        // SAFETY: The cache requires IRQ-disabled hardirq context.
        unsafe {
            bindings::rust_helper_bio_assert_irqs_disabled();
            bio_uninit(bio);
            bindings::rust_helper_bio_cache_push_irq(cache, bio);
            bindings::rust_helper_bio_kmemleak_free(bio);
        }
    } else {
        // SAFETY: Other contexts cannot use either lockless list.
        unsafe {
            bindings::rust_helper_bio_alloc_cache_put(cpu);
            free_bio(bio);
        }
        return;
    }

    // SAFETY: This releases the preemption guard acquired above.
    unsafe { bindings::rust_helper_bio_alloc_cache_put(cpu) };
}

/// Clones shared BIO state after the destination layout is initialized.
///
/// # Safety
///
/// Both BIOs must remain live and `bio` must not own bvec storage.
unsafe fn clone_state(bio: *mut Bio, bio_src: *mut Bio, gfp: Gfp) -> c_int {
    // SAFETY: The caller supplies initialized storage and live source state.
    unsafe {
        set_flag(bio, BIO_CLONED);
        (*bio).bi_ioprio = (*bio_src).bi_ioprio;
        (*bio).bi_write_hint = (*bio_src).bi_write_hint;
        (*bio).bi_write_stream = (*bio_src).bi_write_stream;
        (*bio).bi_bvec_gap_bit = (*bio_src).bi_bvec_gap_bit;
        (*bio).bi_iter = (*bio_src).bi_iter;
        (*bio).bi_io_vec = (*bio_src).bi_io_vec;
    }

    // SAFETY: Both devices are live for the duration of the clone.
    unsafe {
        if !(*bio).bi_bdev.is_null() {
            if (*bio).bi_bdev == (*bio_src).bi_bdev && flag(bio_src, BIO_REMAPPED) {
                set_flag(bio, BIO_REMAPPED);
            }
            bindings::rust_helper_bio_clone_blkg_association(bio, bio_src);
        }
    }

    // SAFETY: The caller owns crypto and integrity clone rollback.
    unsafe {
        if bindings::rust_helper_bio_crypt_clone(bio, bio_src, gfp) < 0 {
            return -ENOMEM;
        }
        if bindings::rust_helper_bio_has_integrity(bio_src)
            && bindings::rust_helper_bio_integrity_clone(bio, bio_src, gfp) < 0
        {
            return -ENOMEM;
        }
    }
    0
}

/// Returns whether one chained BIO has drained the remaining chain count.
///
/// # Safety
///
/// `bio` must be live and the caller must own a completion reference.
unsafe fn remaining_done(bio: *mut Bio) -> bool {
    if !flag(bio, BIO_CHAIN) {
        return true;
    }
    // SAFETY: A chained BIO must have a positive remaining count.
    if unsafe { bindings::rust_helper_bio_remaining_read(bio) <= 0 } {
        // SAFETY: Invalid chain accounting is a kernel bug.
        unsafe { bindings::rust_helper_bio_bug() };
    }
    // SAFETY: The caller owns one completion reference.
    if unsafe { bindings::rust_helper_bio_remaining_dec_test(bio) } {
        clear_flag(bio, BIO_CHAIN);
        true
    } else {
        false
    }
}

#[export]
/// Handles an invalid direct invocation of the chain marker.
///
/// # Safety
///
/// This callback must never receive a live completion.
unsafe extern "C" fn bio_chain_endio(_bio: *mut Bio) {
    // SAFETY: This callback is a marker and must never execute.
    unsafe { bindings::rust_helper_bio_bug() };
}

#[export]
/// Signals the stack completion installed by `bio_await`.
///
/// # Safety
///
/// `bio` must be live and `bi_private` must name that completion.
unsafe extern "C" fn rust_bio_wait_endio(bio: *mut Bio) {
    // SAFETY: The wait path installs a live stack completion in `bi_private`.
    unsafe {
        bindings::rust_helper_bio_completion_complete((*bio).bi_private.cast());
    }
}

#[export]
/// Completes a BIO from a custom synchronous submit callback.
///
/// # Safety
///
/// The callback must transfer one completion reference to `bio`.
unsafe extern "C" fn rust_bio_endio_cb(bio: *mut Bio, _priv: *mut c_void) {
    // SAFETY: The submit callback transfers one completion to the BIO.
    unsafe { bio_endio(bio) };
}

/// Frees a BIO after its final reference.
///
/// # Safety
///
/// `bio` must own the final reference and have a valid `bi_pool`.
#[export]
unsafe extern "C" fn bio_free(bio: *mut Bio) {
    // SAFETY: Forward the final-release contract.
    unsafe { free_bio(bio) };
}

/// Removes cgroup, integrity, and crypto contexts from a completed BIO.
///
/// # Safety
///
/// `bio` must be live and the caller must own all protocol contexts.
#[export]
unsafe extern "C" fn bio_uninit(bio: *mut Bio) {
    // SAFETY: The caller transfers all protocol contexts for release.
    unsafe {
        bindings::rust_helper_bio_put_blkg(bio);
        if bindings::rust_helper_bio_has_integrity(bio) {
            bindings::rust_helper_bio_integrity_free(bio);
        }
        bindings::rust_helper_bio_crypt_free_ctx(bio);
    }
}

/// Initializes a caller-provided BIO object.
///
/// # Safety
///
/// `bio` must be writable and `table` must cover `max_vecs`.
#[export]
unsafe extern "C" fn bio_init(
    bio: *mut Bio,
    bdev: *mut BlockDevice,
    table: *mut BioVec,
    max_vecs: u16,
    opf: BlkOpf,
) {
    // SAFETY: Forward the caller's storage and table contract.
    unsafe { init_layout(bio, bdev, table, max_vecs, opf) };
}

/// Resets a BIO while retaining its allocation and bvec identity.
///
/// # Safety
///
/// The caller must own an initialized, non-in-flight BIO.
#[export]
unsafe extern "C" fn bio_reset(bio: *mut Bio, bdev: *mut BlockDevice, opf: BlkOpf) {
    // SAFETY: The initialized BIO owns its protocol contexts.
    unsafe { bio_uninit(bio) };
    // SAFETY: The caller supplies an initialized BIO.
    let table = unsafe { (*bio).bi_io_vec };
    // SAFETY: The caller allows reset of the entire mutable prefix.
    unsafe {
        bindings::rust_helper_bio_clear_reset(bio);
        bindings::rust_helper_bio_set_remaining(bio, 1);
        (*bio).bi_io_vec = table;
        (*bio).bi_bdev = bdev;
        (*bio).bi_opf = opf;
    }
    if !bdev.is_null() {
        // SAFETY: The caller supplies a live device.
        unsafe { bindings::rust_helper_bio_associate_blkg(bio) };
    }
}

/// Reuses a BIO payload with a new operation and the original callback.
///
/// # Safety
///
/// The caller must own a completed, non-cloned BIO without protocol contexts.
#[export]
unsafe extern "C" fn bio_reuse(bio: *mut Bio, opf: BlkOpf) {
    // SAFETY: The caller supplies a live BIO.
    let (vcnt, end_io, private, bdev) = unsafe {
        (
            (*bio).bi_vcnt,
            (*bio).bi_end_io,
            (*bio).bi_private,
            (*bio).bi_bdev,
        )
    };
    let cloned = flag(bio, BIO_CLONED);
    // SAFETY: The helper inspects the live BIO integrity state.
    let has_integrity = unsafe { bindings::rust_helper_bio_has_integrity(bio) };
    // SAFETY: The helper inspects the live BIO crypto state.
    let has_crypt = unsafe { bindings::rust_helper_bio_has_crypt_ctx(bio) };
    crate::warn_on!(cloned || has_integrity || has_crypt);

    // SAFETY: The caller supplies a live BIO and its original bvec table.
    unsafe {
        bio_reset(bio, bdev, opf);
        let mut size = 0;
        let mut index = 0;
        while index < vcnt {
            size += bindings::rust_helper_bio_bvec_len(bio, index);
            index += 1;
        }
        (*bio).bi_iter.bi_size = size;
        (*bio).bi_vcnt = vcnt;
        (*bio).bi_private = private;
        (*bio).bi_end_io = end_io;
    }
}

/// Chains one BIO completion into its parent.
///
/// # Safety
///
/// Both BIOs must be live and `bio` must not already have a callback.
#[export]
unsafe extern "C" fn bio_chain(bio: *mut Bio, parent: *mut Bio) {
    // SAFETY: The caller guarantees the chaining preconditions.
    unsafe {
        if !(*bio).bi_private.is_null() || (*bio).bi_end_io.is_some() {
            bindings::rust_helper_bio_bug();
        }
        (*bio).bi_private = parent.cast();
        (*bio).bi_end_io = Some(bio_chain_endio);
        bindings::rust_helper_bio_inc_remaining(parent);
    }
}

#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
/// Chains one BIO completion into its parent.
///
/// # Safety
///
/// Both BIOs must be live and `bio` must not already have a callback.
pub(crate) unsafe fn chain_bio(bio: *mut Bio, parent: *mut Bio) {
    // SAFETY: Forward the caller's chaining ownership.
    unsafe { bio_chain(bio, parent) };
}

/// Chains and submits the previous BIO, then returns the new BIO.
///
/// # Safety
///
/// `prev` may be null. A non-null BIO must be ready to submit.
#[export]
unsafe extern "C" fn bio_chain_and_submit(prev: *mut Bio, new: *mut Bio) -> *mut Bio {
    if !prev.is_null() {
        // SAFETY: The caller supplies an unsubmitted previous BIO.
        unsafe {
            bio_chain(prev, new);
            submit_bio(prev);
        }
    }
    new
}

/// Allocates the next BIO in a multi-BIO sequence.
///
/// # Safety
///
/// A non-null `bio` must be ready to submit. `bdev` must remain live.
#[export]
unsafe extern "C" fn blk_next_bio(
    bio: *mut Bio,
    bdev: *mut BlockDevice,
    nr_pages: c_uint,
    opf: BlkOpf,
    gfp: Gfp,
) -> *mut Bio {
    // SAFETY: The inline helper selects the general BIO set.
    let new = unsafe {
        let nr_vecs = nr_pages as u16;
        bio_alloc_bioset(bdev, nr_vecs, opf, gfp, &raw mut bindings::fs_bio_set)
    };
    // SAFETY: Forward the sequence contract.
    unsafe { bio_chain_and_submit(bio, new) }
}

/// Allocates a BIO by selecting cache, slab, or mempool fallback.
///
/// # Safety
///
/// `bs` must remain live. `bdev` may be null and must remain live otherwise.
#[export]
unsafe extern "C" fn bio_alloc_bioset(
    bdev: *mut BlockDevice,
    mut nr_vecs: u16,
    mut opf: BlkOpf,
    gfp: Gfp,
    bs: *mut BioSet,
) -> *mut Bio {
    if injected_failure(bindings::RUST_BIO_TEST_FAIL_MEMPOOL) {
        return ptr::null_mut();
    }

    // SAFETY: The BIO set must be initialized for data BIOs.
    if nr_vecs != 0 && !unsafe { bindings::rust_helper_bio_bvec_pool_initialized(bs) } {
        crate::warn_on!(true);
        return ptr::null_mut();
    }

    let saved_gfp = gfp;
    // SAFETY: The helper inspects only the supplied GFP value.
    let try_gfp = if unsafe { bindings::rust_helper_bio_has_direct_reclaim(gfp) } {
        // SAFETY: The helper preserves the original optimistic GFP policy.
        unsafe { bindings::rust_helper_bio_try_alloc_gfp(gfp) }
    } else {
        gfp
    };

    // SAFETY: The caller supplies a live BIO set.
    let cache_enabled = unsafe { bindings::rust_helper_bio_cache_enabled(bs) };
    let use_cache = cache_enabled && nr_vecs <= BIO_INLINE_VECS;
    let fail_slab = injected_failure(bindings::RUST_BIO_TEST_FAIL_SLAB);
    let fail_bvec = injected_failure(bindings::RUST_BIO_TEST_FAIL_BVECS);
    if use_cache {
        opf |= REQ_ALLOC_CACHE;
    } else {
        opf &= !REQ_ALLOC_CACHE;
    }

    let mut bio = if use_cache {
        // SAFETY: Cache allocation uses the caller-owned BIO set.
        unsafe { alloc_cached_or_slab(bs, try_gfp, fail_slab) }
    } else if fail_slab {
        ptr::null_mut()
    } else {
        // SAFETY: Slab allocation uses the caller-owned BIO set.
        unsafe { bindings::rust_helper_bio_alloc_slab(bs, try_gfp) }
    };

    if !bio.is_null() && nr_vecs > BIO_INLINE_VECS {
        // SAFETY: The size table is a compile-time allocation policy.
        let upgraded = unsafe { bindings::rust_helper_bio_bvec_nr(nr_vecs) };
        let bvecs = if fail_bvec {
            ptr::null_mut()
        } else {
            // SAFETY: The slab allocation covers the upgraded vector count.
            unsafe { bindings::rust_helper_bio_alloc_bvecs(nr_vecs, try_gfp) }
        };
        if bvecs.is_null() {
            // SAFETY: The BIO object has not been initialized.
            unsafe { bindings::rust_helper_bio_free_slab_bio(bs, bio) };
            bio = ptr::null_mut();
        } else {
            nr_vecs = upgraded;
            // SAFETY: The allocation is transferred to the BIO below.
            unsafe { (*bio).bi_io_vec = bvecs.cast() };
        }
    }

    if bio.is_null() {
        // SAFETY: The helper inspects only the saved GFP value.
        if !unsafe { bindings::rust_helper_bio_has_direct_reclaim(saved_gfp) } {
            return ptr::null_mut();
        }

        // SAFETY: A sleeping caller may punt blocked stacking I/O.
        unsafe {
            bindings::rust_helper_bio_punt_to_rescuer(bs);
        }
        opf &= !REQ_ALLOC_CACHE;
        // SAFETY: Direct reclaim permits the mempool fallback.
        bio = unsafe { bindings::rust_helper_bio_mempool_alloc(bs, saved_gfp) };

        if nr_vecs > BIO_INLINE_VECS {
            nr_vecs = BIO_MAX_VECS;
            let bvecs = if fail_bvec {
                ptr::null_mut()
            } else {
                // SAFETY: The mempool supplies the maximum-sized bvec object.
                unsafe { bindings::rust_helper_bio_mempool_alloc_bvecs(bs, saved_gfp) }
            };
            if bvecs.is_null() {
                // SAFETY: Roll back the BIO object selected immediately above.
                unsafe { free_failed_allocation(bs, bio) };
                return ptr::null_mut();
            }
            // SAFETY: The allocation is transferred to the BIO below.
            unsafe { (*bio).bi_io_vec = bvecs.cast() };
        }
    }

    // SAFETY: The object and optional bvec allocation are now owned.
    unsafe {
        if nr_vecs != 0 && nr_vecs <= BIO_INLINE_VECS {
            bio_init(
                bio,
                bdev,
                bindings::rust_helper_bio_inline_vecs(bio),
                nr_vecs,
                opf,
            );
        } else {
            let table = if nr_vecs == 0 {
                ptr::null_mut()
            } else {
                (*bio).bi_io_vec
            };
            bio_init(bio, bdev, table, nr_vecs, opf);
        }
        (*bio).bi_pool = bs;
    }
    bio
}

/// Allocates a BIO and inline vectors from kmalloc.
///
/// # Safety
///
/// The caller must later call `bio_uninit()` and `kfree()`.
#[export]
unsafe extern "C" fn bio_kmalloc(nr_vecs: u16, gfp: Gfp) -> *mut Bio {
    if nr_vecs > BIO_MAX_INLINE_VECS {
        return ptr::null_mut();
    }
    // SAFETY: The helper computes the shared layout size.
    unsafe { bindings::rust_helper_bio_kmalloc(nr_vecs, gfp).cast() }
}

/// Releases one BIO reference and frees the final object.
///
/// # Safety
///
/// The caller must own one reference to `bio`.
#[export]
unsafe extern "C" fn bio_put(bio: *mut Bio) {
    // SAFETY: The caller transfers one reference.
    unsafe {
        if flag(bio, BIO_REFFED) {
            if bindings::rust_helper_bio_count_read(bio) == 0 {
                bindings::rust_helper_bio_bug();
            }
            if !bindings::rust_helper_bio_count_dec_test(bio) {
                return;
            }
        }

        if (*bio).bi_opf & REQ_ALLOC_CACHE != 0 {
            put_percpu_cache(bio);
        } else {
            free_bio(bio);
        }
    }
}

#[used]
static BIO_FREE_C_ENTRY: unsafe extern "C" fn(*mut Bio) = bio_free;

/// Allocates a BIO that shares the source bvecs and iterator.
///
/// # Safety
///
/// The source bvec storage must outlive the clone.
#[export]
unsafe extern "C" fn bio_alloc_clone(
    bdev: *mut BlockDevice,
    bio_src: *mut Bio,
    gfp: Gfp,
    bs: *mut BioSet,
) -> *mut Bio {
    // SAFETY: The source remains live and supplies the operation.
    let opf = unsafe { (*bio_src).bi_opf };
    // SAFETY: Forward the shared bvec allocation contract.
    let bio = unsafe { bio_alloc_bioset(bdev, 0, opf, gfp, bs) };
    if bio.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The destination owns rollback if cloning fails.
    if unsafe { clone_state(bio, bio_src, gfp) } < 0 {
        // SAFETY: The new clone owns one BIO reference after initialization.
        unsafe { bio_put(bio) };
        return ptr::null_mut();
    }
    bio
}

/// Initializes a caller-provided BIO as a clone.
///
/// # Safety
///
/// The destination must be writable and source bvec storage must outlive it.
#[export]
unsafe extern "C" fn bio_init_clone(
    bdev: *mut BlockDevice,
    bio: *mut Bio,
    bio_src: *mut Bio,
    gfp: Gfp,
) -> c_int {
    // SAFETY: The source remains live and supplies the operation.
    let opf = unsafe { (*bio_src).bi_opf };
    // SAFETY: The destination is caller-provided storage.
    unsafe { bio_init(bio, bdev, ptr::null_mut(), 0, opf) };
    // SAFETY: The initialized destination owns rollback.
    let ret = unsafe { clone_state(bio, bio_src, gfp) };
    if ret != 0 {
        // SAFETY: Cloning preserved a valid partial initialization.
        unsafe { bio_uninit(bio) };
    }
    ret
}

/// Submits or otherwise completes a BIO, then waits for completion.
///
/// # Safety
///
/// `bio` must be ready for submission. A non-null submit callback must
/// eventually complete the BIO.
#[export]
unsafe extern "C" fn bio_await(bio: *mut Bio, priv_: *mut c_void, submit: SubmitFn) {
    let mut done = MaybeUninit::<Completion>::uninit();
    // SAFETY: The stack completion is writable and live for this call.
    unsafe {
        bindings::rust_helper_bio_completion_init(done.as_mut_ptr());
        (*bio).bi_private = done.as_mut_ptr().cast();
        (*bio).bi_end_io = Some(rust_bio_wait_endio);
        (*bio).bi_opf |= REQ_SYNC;
        if let Some(submit) = submit {
            submit(bio, priv_);
        } else {
            submit_bio(bio);
        }
        bindings::rust_helper_bio_wait_io(done.as_mut_ptr());
    }
}

/// Submits a BIO and returns its completion status as an errno.
///
/// # Safety
///
/// `bio` must remain live until this function returns.
#[export]
unsafe extern "C" fn submit_bio_wait(bio: *mut Bio) -> c_int {
    // SAFETY: The default submit path consumes no ownership.
    unsafe { bio_await(bio, ptr::null_mut(), None) };
    // SAFETY: Completion stored the final block status in the live BIO.
    unsafe { bindings::rust_helper_bio_status_to_errno((*bio).bi_status) }
}

/// Submits synchronously unless a fatal signal cancels a killable request.
///
/// # Safety
///
/// `bio` must be ready for submission.
#[export]
unsafe extern "C" fn bio_submit_or_kill(bio: *mut Bio, flags: c_uint) -> c_int {
    let killable = flags & BLKDEV_ZERO_KILLABLE != 0;
    // SAFETY: The helper reads the current task signal state.
    let signal_pending = unsafe { bindings::rust_helper_bio_fatal_signal_pending() };
    if killable && signal_pending {
        // SAFETY: The callback consumes the BIO through normal completion.
        unsafe { bio_await(bio, ptr::null_mut(), Some(rust_bio_endio_cb)) };
        return -EINTR;
    }
    // SAFETY: Forward the synchronous submission contract.
    unsafe { submit_bio_wait(bio) }
}

/// Completes a BIO, draining chained children before parent callbacks.
///
/// # Safety
///
/// The caller must own one completion reference to `bio`.
#[export]
unsafe extern "C" fn bio_endio(mut bio: *mut Bio) {
    loop {
        // SAFETY: The caller owns one completion reference.
        if !unsafe { remaining_done(bio) } {
            return;
        }
        // SAFETY: Integrity completion can defer the final callback.
        if !unsafe { bindings::rust_helper_bio_integrity_endio(bio) } {
            return;
        }

        // SAFETY: Completion hooks retain all resources they consume.
        unsafe {
            bindings::rust_helper_blk_zone_bio_endio(bio);
            bindings::rust_helper_rq_qos_done_bio(bio);
        }

        // SAFETY: The caller supplies a live BIO.
        if !unsafe { (*bio).bi_bdev.is_null() } && flag(bio, BIO_TRACE_COMPLETION) {
            // SAFETY: A live device supplies the queue used by the tracepoint.
            unsafe {
                bindings::rust_helper_bio_trace_complete(bio);
                clear_flag(bio, BIO_TRACE_COMPLETION);
            }
        }

        // SAFETY: The caller supplies a live BIO.
        let end_io = unsafe { (*bio).bi_end_io };
        if let Some(callback) = end_io {
            let marker = bio_chain_endio as unsafe extern "C" fn(*mut Bio);
            if core::ptr::fn_addr_eq(callback, marker) {
                // SAFETY: The child owns one reference and stores a live parent.
                unsafe {
                    let parent = (*bio).bi_private.cast::<Bio>();
                    if (*bio).bi_status != BLK_STS_OK && (*parent).bi_status == BLK_STS_OK {
                        (*parent).bi_status = (*bio).bi_status;
                    }
                    bio_put(bio);
                    bio = parent;
                }
                continue;
            }
        }

        // SAFETY: Completion releases any remaining cgroup association.
        unsafe { bindings::rust_helper_bio_put_blkg(bio) };

        let complete_in_task = flag(bio, BIO_COMPLETE_IN_TASK);
        // SAFETY: The helper reads the current execution context.
        if complete_in_task && unsafe { bindings::rust_helper_bio_in_atomic() } {
            // SAFETY: Deferred completion consumes the callback invocation.
            unsafe { bindings::rust_helper_bio_defer_completion(bio) };
        } else if let Some(end_io) = end_io {
            // SAFETY: The callback belongs to this live BIO.
            unsafe { end_io(bio) };
        }
        return;
    }
}

/// Splits a BIO without changing the source bvec storage.
///
/// # Safety
///
/// `bio` and `bs` must remain live through the split lifetime.
#[export]
unsafe extern "C" fn bio_split(
    bio: *mut Bio,
    split_sectors: c_int,
    gfp: Gfp,
    bs: *mut BioSet,
) -> *mut Bio {
    if split_sectors <= 0
        || split_sectors as c_uint >= sectors(bio)
        || bio_op(bio) == REQ_OP_ZONE_APPEND
    {
        crate::warn_on!(true);
        return err_ptr(-EINVAL);
    }

    // SAFETY: The caller supplies a live BIO.
    if unsafe { (*bio).bi_opf & REQ_ATOMIC != 0 } {
        return err_ptr(-EINVAL);
    }

    // SAFETY: The source and allocation set remain live for the clone.
    let split = unsafe { bio_alloc_clone((*bio).bi_bdev, bio, gfp, bs) };
    if split.is_null() {
        return err_ptr(-ENOMEM);
    }

    // SAFETY: The source and clone are live and share bvec storage.
    unsafe {
        (*split).bi_iter.bi_size = (split_sectors as u32) << 9;
        if bindings::rust_helper_bio_has_integrity(split) {
            bindings::rust_helper_bio_integrity_trim(split);
        }
        bindings::rust_helper_bio_advance(bio, (*split).bi_iter.bi_size);
        (*bio).bi_bvec_gap_bit = 0;
        if flag(bio, BIO_TRACE_COMPLETION) {
            set_flag(split, BIO_TRACE_COMPLETION);
        }
    }
    split
}

#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
/// Splits the leading part from a BIO.
///
/// # Safety
///
/// The BIO and BIO set must remain live until the split part completes.
pub(crate) unsafe fn split_bio(
    bio: *mut Bio,
    split_sectors: c_int,
    gfp: Gfp,
    bs: *mut BioSet,
) -> *mut Bio {
    // SAFETY: Forward the caller's split ownership.
    unsafe { bio_split(bio, split_sectors, gfp, bs) }
}

/// Trims a cloned BIO to a sector offset and size.
///
/// # Safety
///
/// `bio` must be live and must not own bvec storage.
#[export]
unsafe extern "C" fn bio_trim(bio: *mut Bio, offset: u64, mut size: u64) {
    let valid_size = match offset.checked_add(size) {
        Some(end) => end <= u64::from(sectors(bio)),
        None => false,
    };
    // SAFETY: The caller supplies a live BIO.
    if (unsafe { (*bio).bi_opf & REQ_ATOMIC != 0 } && size != 0)
        || offset > BIO_MAX_SECTORS
        || size > BIO_MAX_SECTORS
        || !valid_size
    {
        crate::warn_on!(true);
        return;
    }

    size <<= 9;
    // SAFETY: The caller owns the live trimmed BIO.
    unsafe {
        if offset == 0 && size == u64::from((*bio).bi_iter.bi_size) {
            return;
        }
        bindings::rust_helper_bio_advance(bio, (offset << 9) as c_uint);
        (*bio).bi_iter.bi_size = size as c_uint;
        if bindings::rust_helper_bio_has_integrity(bio) {
            bindings::rust_helper_bio_integrity_trim(bio);
        }
    }
}

/// Validates and dispatches a BIO submitted by a stacking driver.
///
/// # Safety
///
/// `bio` must be ready for submission and remain live until completion.
#[export]
unsafe extern "C" fn submit_bio_noacct(bio: *mut Bio) {
    if injected_failure(bindings::RUST_BIO_TEST_FAIL_SUBMIT) {
        endio_status(bio, BLK_STS_IOERR);
        return;
    }

    // SAFETY: The helper supplies the original sleep-context assertion.
    unsafe { bindings::rust_helper_bio_might_sleep() };

    let mut status = BLK_STS_IOERR;
    let op = bio_op(bio);
    // SAFETY: The caller supplies a live BIO.
    let mut opf = unsafe { (*bio).bi_opf };

    // SAFETY: The helper inspects the live device and queue limits.
    if opf & REQ_NOWAIT != 0 && !unsafe { bindings::rust_helper_bio_bdev_nowait(bio) } {
        status = BLK_STS_NOTSUPP;
        endio_status(bio, status);
        return;
    }

    // SAFETY: The helper inspects protocol state on the live BIO.
    if unsafe { bindings::rust_helper_bio_has_crypt_ctx(bio) } {
        // SAFETY: The caller supplies a live BIO.
        if unsafe { (*bio).bi_iter.bi_size == 0 } {
            crate::warn_on!(true);
            endio_status(bio, status);
            return;
        }
        // SAFETY: The helper inspects the live device and crypto state.
        if !unsafe { bindings::rust_helper_bio_crypto_supported(bio) } {
            endio_status(bio, BLK_STS_NOTSUPP);
            return;
        }
    }

    // SAFETY: Fault injection and device validation inspect live state.
    unsafe {
        if bindings::rust_helper_bio_should_fail(bio) {
            endio_status(bio, status);
            return;
        }
        bindings::rust_helper_bio_check_ro(bio);
    }

    if !flag(bio, BIO_REMAPPED) {
        // SAFETY: Device and partition validation can complete the BIO.
        unsafe {
            if bindings::rust_helper_bio_check_eod(bio)
                || (bindings::rust_helper_bio_bdev_is_partition(bio)
                    && bindings::rust_helper_bio_partition_remap(bio) != 0)
            {
                endio_status(bio, status);
                return;
            }
        }
    }

    // SAFETY: The helper inspects operation flags on the live BIO.
    if unsafe { bindings::rust_helper_bio_op_is_flush(bio) } {
        if op != REQ_OP_WRITE && op != REQ_OP_ZONE_APPEND {
            crate::warn_on!(true);
            endio_status(bio, status);
            return;
        }
        // SAFETY: The helper inspects the live device write cache.
        if !unsafe { bindings::rust_helper_bio_bdev_write_cache(bio) } {
            opf &= !(REQ_PREFLUSH | REQ_FUA);
            // SAFETY: This caller exclusively owns the BIO operation flags.
            unsafe { (*bio).bi_opf = opf };
            if sectors(bio) == 0 {
                endio_status(bio, BLK_STS_OK);
                return;
            }
        }
    }

    match op {
        REQ_OP_READ => {}
        REQ_OP_WRITE => {
            if opf & REQ_ATOMIC != 0 {
                // SAFETY: The helper applies the queue's atomic-write limits.
                status = unsafe { bindings::rust_helper_bio_validate_atomic_write(bio) };
                if status != BLK_STS_OK {
                    endio_status(bio, status);
                    return;
                }
            }
        }
        REQ_OP_FLUSH => {
            endio_status(bio, BLK_STS_NOTSUPP);
            return;
        }
        REQ_OP_DISCARD => {
            // SAFETY: The helper inspects the live device limits.
            if !unsafe { bindings::rust_helper_bio_bdev_has_discard(bio) } {
                endio_status(bio, BLK_STS_NOTSUPP);
                return;
            }
        }
        REQ_OP_SECURE_ERASE => {
            // SAFETY: The helper inspects the live device limits.
            if !unsafe { bindings::rust_helper_bio_bdev_has_secure_erase(bio) } {
                endio_status(bio, BLK_STS_NOTSUPP);
                return;
            }
        }
        REQ_OP_ZONE_APPEND => {
            // SAFETY: The helper validates zone alignment and append limits.
            status = unsafe { bindings::rust_helper_bio_check_zone_append(bio) };
            if status != BLK_STS_OK {
                endio_status(bio, status);
                return;
            }
        }
        REQ_OP_WRITE_ZEROES => {
            // SAFETY: The helper inspects the live device limits.
            if !unsafe { bindings::rust_helper_bio_bdev_has_write_zeroes(bio) } {
                endio_status(bio, BLK_STS_NOTSUPP);
                return;
            }
        }
        REQ_OP_ZONE_OPEN | REQ_OP_ZONE_CLOSE | REQ_OP_ZONE_RESET | REQ_OP_ZONE_FINISH => {
            // SAFETY: The helper inspects the live device zone state.
            if !unsafe { bindings::rust_helper_bio_bdev_zone_is_seq(bio) } {
                endio_status(bio, BLK_STS_IOERR);
                return;
            }
        }
        REQ_OP_ZONE_RESET_ALL => {
            // SAFETY: The helper inspects the live device zone state.
            if !unsafe { bindings::rust_helper_bio_bdev_is_zoned(bio) } {
                endio_status(bio, BLK_STS_NOTSUPP);
                return;
            }
        }
        _ => {
            endio_status(bio, BLK_STS_NOTSUPP);
            return;
        }
    }

    // SAFETY: Throttling can take ownership and defer dispatch.
    if unsafe { bindings::rust_helper_bio_throttled(bio) } {
        return;
    }
    // SAFETY: Validation completed and the BIO transfers to dispatch.
    unsafe { bindings::rust_helper_bio_submit_noacct_nocheck(bio) };
}

/// Applies accounting and priority policy before top-level submission.
///
/// # Safety
///
/// `bio` must be ready to submit and remain live until completion.
#[export]
unsafe extern "C" fn submit_bio(bio: *mut Bio) {
    let op = bio_op(bio);
    let nr_sectors = sectors(bio);
    if op == REQ_OP_READ {
        // SAFETY: The BIO remains live during accounting.
        unsafe {
            bindings::rust_helper_bio_account_read((*bio).bi_iter.bi_size);
            bindings::rust_helper_bio_vm_count_read(nr_sectors);
        }
    } else if op == REQ_OP_WRITE {
        // SAFETY: The BIO remains live during accounting.
        unsafe { bindings::rust_helper_bio_vm_count_write(nr_sectors) };
    }

    // SAFETY: The caller owns BIO priority state until dispatch.
    unsafe {
        if bindings::rust_helper_bio_ioprio_unset(bio) {
            bindings::rust_helper_bio_set_ioprio(bio, bindings::rust_helper_bio_current_ioprio());
        }
        bindings::rust_helper_bio_blkcg_set_ioprio(bio);
        submit_bio_noacct(bio);
    }
}
