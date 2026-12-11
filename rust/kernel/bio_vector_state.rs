// SPDX-License-Identifier: GPL-2.0-only

//! Native BIO vector publication and cleanup state.
//!
//! Rust owns page, folio, direct-mapping, and vmalloc vector admission,
//! merging, iterator-backed construction, page extraction and alignment,
//! vector copying, page release, dirty checking, and BIO advancement. C
//! retains the object layouts, mapping and allocation primitives, locking,
//! workqueue delivery, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_void};
use core::cmp::min;
use macros::export;

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Bio = bindings::bio;
type BioVec = bindings::bio_vec;
type BvecIter = bindings::bvec_iter;
type Folio = bindings::folio;
type IovIter = bindings::iov_iter;
type Page = bindings::page;

const BIO_MAX_SIZE: c_uint = bindings::BIO_MAX_SIZE as c_uint;
const BIO_CLONED: c_uint = bindings::BIO_CLONED;
const BIO_PAGE_PINNED: c_uint = bindings::BIO_PAGE_PINNED;

const EFAULT: c_int = bindings::EFAULT as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const EIO: c_int = bindings::EIO as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    AddEntry = 0,
    AddValidate = 1,
    AddMerge = 2,
    AddAppend = 3,
    Virt = 4,
    Folio = 5,
    Vmalloc = 6,
    Release = 7,
    IovSet = 8,
    IovGetEntry = 9,
    IovBvec = 10,
    IovExtract = 11,
    IovAlign = 12,
    Copy = 13,
    FreePages = 14,
    Dirty = 15,
    CheckDirty = 16,
    Advance = 17,
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 18] = [
    Stage::AddEntry,
    Stage::AddValidate,
    Stage::AddMerge,
    Stage::AddAppend,
    Stage::Virt,
    Stage::Folio,
    Stage::Vmalloc,
    Stage::Release,
    Stage::IovSet,
    Stage::IovGetEntry,
    Stage::IovBvec,
    Stage::IovExtract,
    Stage::IovAlign,
    Stage::Copy,
    Stage::FreePages,
    Stage::Dirty,
    Stage::CheckDirty,
    Stage::Advance,
];

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn injected_error() -> c_int {
    -(bindings::ENOMEM as c_int)
}

#[inline]
fn bio_size(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { (*bio).bi_iter.bi_size }
}

#[inline]
fn set_bio_size(bio: *mut Bio, size: c_uint) {
    // SAFETY: The caller owns the BIO size transition.
    unsafe {
        (*bio).bi_iter.bi_size = size;
    }
}

#[inline]
fn set_flag(bio: *mut Bio, flag: c_uint) {
    // SAFETY: The caller owns the BIO state transition.
    unsafe {
        (*bio).bi_flags |= 1u16 << flag;
    }
}

#[inline]
/// Returns one published vector slot.
///
/// # Safety
///
/// The caller must supply a live BIO and an index below its vector capacity.
unsafe fn bvec(bio: *mut Bio, index: c_uint) -> *mut BioVec {
    // SAFETY: The caller supplies a live vector slot.
    unsafe { bindings::rust_helper_bio_vector_bvec(bio, index) }
}

#[inline]
fn is_cloned(bio: *const Bio) -> bool {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_vector_is_cloned(bio) }
}

#[inline]
fn is_full(bio: *const Bio, len: c_uint) -> bool {
    // SAFETY: The caller supplies a live BIO and a candidate length.
    unsafe { bindings::rust_helper_bio_vector_is_full(bio, len) }
}

/// Publishes one vector without merging or capacity checks.
///
/// # Safety
///
/// The BIO must own a free vector slot and the page range must remain live.
unsafe fn add_page_unchecked(bio: *mut Bio, page: *mut Page, len: c_uint, off: c_uint) {
    // SAFETY: The caller checks the retained invariants and owns the slot.
    if unsafe { bindings::rust_helper_bio_vector_page_is_p2pdma(page) } {
        // SAFETY: The BIO owns the request-flag transition.
        unsafe {
            bindings::rust_helper_bio_vector_set_nomerge(bio);
        }
    }
    // SAFETY: The BIO owns the selected vector slot.
    let slot = unsafe { bvec(bio, (*bio).bi_vcnt.into()) };
    // SAFETY: The selected slot is writable.
    unsafe {
        bindings::rust_helper_bio_vector_set_page(slot, page, len, off);
        (*bio).bi_iter.bi_size += len;
        (*bio).bi_vcnt += 1;
    }
}

/// Defines the exported no-failure page publication entry.
///
/// # Safety
///
/// The BIO must own a vector slot and the caller must satisfy the C contract.
#[export]
unsafe extern "C" fn __bio_add_page(bio: *mut Bio, page: *mut Page, len: c_uint, off: c_uint) {
    crate::warn_on!(is_cloned(bio));
    crate::warn_on!(is_full(bio, len));
    record(Stage::AddAppend);
    if stage_failure(Stage::AddAppend) {
        return;
    }
    // SAFETY: The caller supplies a free slot and a live page range.
    unsafe { add_page_unchecked(bio, page, len, off) };
}

/// Defines the exported direct-mapping no-failure entry.
///
/// # Safety
///
/// The BIO must own a vector slot and `vaddr` must cover `len` bytes.
#[export]
unsafe extern "C" fn bio_add_virt_nofail(bio: *mut Bio, vaddr: *mut c_void, len: c_uint) {
    record(Stage::Virt);
    if stage_failure(Stage::Virt) {
        return;
    }
    // SAFETY: The caller supplies a direct-mapped live range.
    let page = unsafe { bindings::rust_helper_bio_vector_virt_page(vaddr) };
    let offset = vaddr as usize & (bindings::PAGE_SIZE - 1);
    // SAFETY: The caller supplies a free vector slot.
    unsafe { add_page_unchecked(bio, page, len, offset as c_uint) };
}

/// Attempts to merge or publish one page range.
///
/// # Safety
///
/// The BIO must be initialized and the page range must remain live.
#[export]
unsafe extern "C" fn bio_add_page(
    bio: *mut Bio,
    page: *mut Page,
    len: c_uint,
    offset: c_uint,
) -> c_int {
    record(Stage::AddEntry);
    record(Stage::AddValidate);
    if stage_failure(Stage::AddValidate)
        || is_cloned(bio)
        || len == 0
        || bio_size(bio) > BIO_MAX_SIZE - len
    {
        return 0;
    }

    // SAFETY: A non-empty BIO has a live final vector.
    if unsafe { (*bio).bi_vcnt > 0 } {
        // SAFETY: The final vector index is below the current count.
        let last = unsafe { bvec(bio, u32::from((*bio).bi_vcnt - 1)) };
        // SAFETY: The final vector and candidate page are live.
        if !unsafe { bindings::rust_helper_bio_vector_pages_compatible((*last).bv_page, page) } {
            return 0;
        }
        // SAFETY: The final vector and candidate page are live.
        let same_pgmap =
            unsafe { bindings::rust_helper_bio_vector_same_pgmap((*last).bv_page, page) };
        // SAFETY: The final vector and candidate range are live.
        let can_merge = same_pgmap
            && unsafe { bindings::rust_helper_bio_vector_try_merge_page(last, page, len, offset) };
        if can_merge {
            record(Stage::AddMerge);
            set_bio_size(bio, bio_size(bio) + len);
            return len as c_int;
        }
    }

    // SAFETY: The BIO is initialized.
    if unsafe { (*bio).bi_vcnt >= (*bio).bi_max_vecs } {
        return 0;
    }
    record(Stage::AddAppend);
    if stage_failure(Stage::AddAppend) {
        return 0;
    }
    // SAFETY: Capacity and page-range preconditions are satisfied.
    unsafe { add_page_unchecked(bio, page, len, offset) };
    len as c_int
}

/// Defines the exported folio no-failure entry.
///
/// # Safety
///
/// The BIO must own a vector slot and the folio range must remain live.
#[export]
unsafe extern "C" fn bio_add_folio_nofail(
    bio: *mut Bio,
    folio: *mut Folio,
    len: usize,
    off: usize,
) {
    crate::warn_on!(len > BIO_MAX_SIZE as usize);
    record(Stage::Folio);
    if stage_failure(Stage::Folio) {
        return;
    }
    // SAFETY: The caller supplies a live folio range.
    let page = unsafe { bindings::rust_helper_bio_vector_folio_page(folio, off) };
    // SAFETY: The caller supplies a free vector slot.
    unsafe {
        add_page_unchecked(
            bio,
            page,
            len as c_uint,
            (off % bindings::PAGE_SIZE) as c_uint,
        )
    };
}

/// Attempts to add a folio range.
///
/// # Safety
///
/// The BIO must be initialized and the folio range must remain live.
#[export]
unsafe extern "C" fn bio_add_folio(
    bio: *mut Bio,
    folio: *mut Folio,
    len: usize,
    off: usize,
) -> bool {
    if len > BIO_MAX_SIZE as usize {
        return false;
    }
    // SAFETY: The caller supplies a live folio range.
    let page = unsafe { bindings::rust_helper_bio_vector_folio_page(folio, off) };
    // SAFETY: The BIO and folio range satisfy the add-page contract.
    unsafe {
        bio_add_page(
            bio,
            page,
            len as c_uint,
            (off % bindings::PAGE_SIZE) as c_uint,
        ) > 0
    }
}

/// Adds one page-bounded vmalloc chunk.
///
/// # Safety
///
/// `vaddr` must name a live vmalloc range of at least the returned length.
unsafe fn add_vmalloc_chunk(bio: *mut Bio, vaddr: *mut c_void, len: c_uint) -> c_uint {
    let page_size = bindings::PAGE_SIZE;
    let offset = vaddr as usize & (page_size - 1);
    let len = min(len as usize, page_size - offset) as c_uint;
    record(Stage::Vmalloc);
    if stage_failure(Stage::Vmalloc) {
        return 0;
    }
    // SAFETY: The caller supplies a live vmalloc range.
    let page = unsafe { bindings::rust_helper_bio_vector_vmalloc_page(vaddr) };
    // SAFETY: The BIO and vmalloc range satisfy the add-page contract.
    if unsafe { bio_add_page(bio, page, len, offset as c_uint) } < len as c_int {
        return 0;
    }
    // SAFETY: The BIO describes the published operation and range.
    if unsafe { bindings::rust_helper_bio_vector_op_is_write(bio) } {
        // SAFETY: The operation covers the live vmalloc range.
        unsafe { bindings::rust_helper_bio_vector_flush_vmap(vaddr, len) };
    }
    len
}

/// Defines the exported vmalloc-chunk entry.
///
/// # Safety
///
/// `vaddr` must name a live vmalloc range of at least `len` bytes.
#[export]
unsafe extern "C" fn bio_add_vmalloc_chunk(
    bio: *mut Bio,
    vaddr: *mut c_void,
    len: c_uint,
) -> c_uint {
    // SAFETY: Forward the caller's vmalloc range contract.
    unsafe { add_vmalloc_chunk(bio, vaddr, len) }
}

/// Defines the exported whole-vmalloc entry.
///
/// # Safety
///
/// `vaddr` must name a live vmalloc range of at least `len` bytes.
#[export]
unsafe extern "C" fn bio_add_vmalloc(
    bio: *mut Bio,
    mut vaddr: *mut c_void,
    mut len: c_uint,
) -> bool {
    loop {
        // SAFETY: Each iteration preserves the remaining vmalloc range.
        let added = unsafe { add_vmalloc_chunk(bio, vaddr, len) };
        if added == 0 {
            return false;
        }
        // SAFETY: The added length is bounded by the remaining range.
        vaddr = unsafe { vaddr.add(added as usize) };
        len -= added;
        if len == 0 {
            return true;
        }
    }
}

/// Defines the exported pinned-folio release entry.
///
/// # Safety
///
/// The BIO must own pinned user folios when `BIO_PAGE_PINNED` is set.
#[export]
unsafe extern "C" fn __bio_release_pages(bio: *mut Bio, mark_dirty: bool) {
    record(Stage::Release);
    if stage_failure(Stage::Release) {
        return;
    }
    // SAFETY: The caller transfers release ownership for all vectors.
    for index in 0..unsafe { (*bio).bi_vcnt } {
        // SAFETY: The index is below the published vector count.
        let vec = unsafe { bvec(bio, index.into()) };
        // SAFETY: The vector owns a live folio.
        let folio = unsafe { bindings::rust_helper_bio_vector_bvec_folio(vec) };
        if mark_dirty {
            // SAFETY: The release path owns the folio transition.
            unsafe { bindings::rust_helper_bio_vector_folio_mark_dirty_lock(folio) };
        }
        let page_size = bindings::PAGE_SIZE as c_uint;
        // SAFETY: The vector owns a live offset and length.
        let first = unsafe { (*vec).bv_offset / page_size };
        // SAFETY: The vector owns a live offset and length.
        let end = (unsafe { (*vec).bv_offset + (*vec).bv_len } - 1) / page_size;
        // SAFETY: The page range is covered by the live bvec.
        unsafe {
            bindings::rust_helper_bio_vector_unpin_user_folio(folio, (end - first + 1) as usize);
        }
    }
}

/// Forwards a bvec iterator into a BIO.
///
/// # Safety
///
/// The BIO must be initialized and the iterator must remain live.
unsafe fn iov_iter_set_internal(bio: *mut Bio, iter: *const IovIter) -> bool {
    record(Stage::IovSet);
    // SAFETY: The caller supplies a live iterator.
    let is_bvec = unsafe { bindings::rust_helper_bio_vector_iov_iter_is_bvec(iter) };
    if stage_failure(Stage::IovSet) || !is_bvec {
        return false;
    }
    // SAFETY: The caller supplies an initialized BIO.
    crate::warn_on!(unsafe { (*bio).bi_max_vecs != 0 });
    // SAFETY: The caller supplies a live bvec iterator.
    unsafe {
        (*bio).bi_io_vec = bindings::rust_helper_bio_vector_iov_iter_bvec(iter).cast_mut();
        (*bio).bi_iter.bi_idx = 0;
        (*bio).bi_iter.bi_offset = (*iter).iov_offset as c_uint;
        (*bio).bi_iter.bi_size = bindings::rust_helper_bio_vector_iov_iter_count(iter) as c_uint;
    }
    set_flag(bio, BIO_CLONED);
    true
}

/// Defines the exported bvec iterator publication entry.
///
/// # Safety
///
/// The BIO and iterator must remain live for the published vector lifetime.
#[export]
unsafe extern "C" fn bio_iov_iter_set(bio: *mut Bio, iter: *const IovIter) -> bool {
    // SAFETY: Forward the caller's iterator lifetime contract.
    unsafe { iov_iter_set_internal(bio, iter) }
}

/// Reverts a partial extracted vector to the alignment boundary.
///
/// # Safety
///
/// The BIO must contain the vectors inserted for `iter`.
unsafe fn align_down(bio: *mut Bio, iter: *mut IovIter, len_align_mask: c_uint) -> c_int {
    let nbytes = bio_size(bio) & len_align_mask;
    if nbytes == 0 {
        return 0;
    }
    // SAFETY: The caller owns the extracted iterator progress.
    unsafe {
        bindings::rust_helper_bio_vector_iov_iter_revert(iter, nbytes as usize);
    }
    set_bio_size(bio, bio_size(bio) - nbytes);
    record(Stage::IovAlign);
    if stage_failure(Stage::IovAlign) {
        return injected_error();
    }

    // SAFETY: A successful extraction leaves a published final vector.
    let mut vec = unsafe { bvec(bio, u32::from((*bio).bi_vcnt - 1)) };
    // SAFETY: The BIO flag field is live.
    let pinned = unsafe { (*bio).bi_flags & (1u16 << BIO_PAGE_PINNED) != 0 };
    let mut nbytes = nbytes;
    // SAFETY: The final published vector is live.
    while nbytes >= unsafe { (*vec).bv_len } {
        if pinned {
            // SAFETY: The vector owns a pinned page.
            unsafe { bindings::rust_helper_bio_vector_unpin_user_page((*vec).bv_page) };
        }
        // SAFETY: The loop only removes published vectors.
        unsafe {
            (*bio).bi_vcnt -= 1;
        }
        // SAFETY: The BIO count field is live.
        if unsafe { (*bio).bi_vcnt == 0 } {
            return -EFAULT;
        }
        // SAFETY: The selected vector remains live.
        nbytes -= unsafe { (*vec).bv_len };
        // SAFETY: A non-zero remaining count has a preceding vector.
        vec = unsafe { vec.sub(1) };
    }
    // SAFETY: The final vector remains published.
    unsafe { (*vec).bv_len -= nbytes };
    0
}

/// Extracts iterator-backed pages into a BIO.
///
/// # Safety
///
/// The BIO must be initialized and the iterator must remain live.
#[export]
unsafe extern "C" fn bio_iov_iter_get_pages(
    bio: *mut Bio,
    iter: *mut IovIter,
    mem_align_mask: c_uint,
    len_align_mask: c_uint,
) -> c_int {
    record(Stage::IovGetEntry);
    if stage_failure(Stage::IovGetEntry) || is_cloned(bio) {
        return -EIO;
    }
    // SAFETY: The caller supplies a live iterator.
    if unsafe { iov_iter_set_internal(bio, iter) } {
        record(Stage::IovBvec);
        // SAFETY: A bvec iterator supplies stable segments.
        if !unsafe { bindings::rust_helper_bio_vector_bvec_aligned(bio, mem_align_mask) } {
            return -EINVAL;
        }
        // SAFETY: The published BIO size describes the consumed iterator.
        unsafe {
            bindings::rust_helper_bio_vector_iov_iter_advance(iter, bio_size(bio) as usize);
        }
        return 0;
    }

    let mut flags = 0;
    // SAFETY: The iterator remains live during extraction.
    if unsafe { bindings::rust_helper_bio_vector_iov_extract_will_pin(iter) } {
        set_flag(bio, BIO_PAGE_PINNED);
    }
    // SAFETY: The BIO owns a live optional device.
    if unsafe { bindings::rust_helper_bio_vector_queue_p2pdma(bio) } {
        // SAFETY: The retained flag operation has no additional preconditions.
        flags = unsafe { bindings::rust_helper_bio_vector_p2pdma_flag() };
    }

    loop {
        record(Stage::IovExtract);
        if stage_failure(Stage::IovExtract) {
            return injected_error();
        }
        // SAFETY: The BIO owns the destination vector array.
        let ret = unsafe {
            bindings::rust_helper_bio_vector_extract(
                iter,
                (*bio).bi_io_vec,
                (BIO_MAX_SIZE - bio_size(bio)) as usize,
                &mut (*bio).bi_vcnt,
                (*bio).bi_max_vecs,
                mem_align_mask,
                flags,
            )
        };
        if ret <= 0 {
            if ret == EINVAL as isize {
                // SAFETY: The failed extraction owns only published vectors.
                unsafe {
                    bindings::rust_helper_bio_vector_release_pages(bio, false);
                    bindings::rust_helper_bio_vector_clear_pinned(bio);
                    (*bio).bi_vcnt = 0;
                }
            }
            // SAFETY: The BIO count field is live.
            if unsafe { (*bio).bi_vcnt == 0 } {
                return ret as c_int;
            }
            break;
        }
        set_bio_size(bio, bio_size(bio) + ret as c_uint);
        // SAFETY: The iterator and BIO remain live for each iteration.
        if unsafe { bindings::rust_helper_bio_vector_iov_iter_count(iter) } == 0 || is_full(bio, 0)
        {
            break;
        }
    }

    // SAFETY: A successful extraction publishes at least one vector.
    if unsafe { bindings::rust_helper_bio_vector_first_bvec_is_p2pdma(bio) } {
        // SAFETY: The BIO owns the request-flag transition.
        unsafe {
            bindings::rust_helper_bio_vector_set_nomerge(bio);
        }
    }
    // SAFETY: The final vector is published and owned by this extraction.
    unsafe { align_down(bio, iter, len_align_mask) }
}

/// Defines the exported full-vector copy entry.
///
/// # Safety
///
/// Both BIOs must contain live vectors and must not alias by ownership.
#[export]
unsafe extern "C" fn bio_copy_data(dst: *mut Bio, src: *mut Bio) {
    record(Stage::Copy);
    if stage_failure(Stage::Copy) {
        return;
    }
    // SAFETY: The caller supplies two initialized BIOs.
    let mut dst_iter: BvecIter = unsafe { (*dst).bi_iter };
    // SAFETY: The caller supplies two initialized BIOs.
    let mut src_iter: BvecIter = unsafe { (*src).bi_iter };

    while dst_iter.bi_size != 0 && src_iter.bi_size != 0 {
        // SAFETY: Both iterators name live vector ranges.
        unsafe {
            bindings::rust_helper_bio_vector_copy_step(dst, src, &mut dst_iter, &mut src_iter);
        }
    }
}

/// Defines the exported allocated-page release entry.
///
/// # Safety
///
/// The BIO must own one allocated page for each published vector.
#[export]
unsafe extern "C" fn bio_free_pages(bio: *mut Bio) {
    record(Stage::FreePages);
    if stage_failure(Stage::FreePages) {
        return;
    }
    // SAFETY: The caller transfers all allocated pages.
    for index in 0..unsafe { (*bio).bi_vcnt } {
        // SAFETY: The index is below the published vector count.
        let vec = unsafe { bvec(bio, index.into()) };
        // SAFETY: The vector owns one allocated page.
        unsafe { bindings::rust_helper_bio_vector_free_page((*vec).bv_page) };
    }
}

/// Defines the exported dirty-page publication entry.
///
/// # Safety
///
/// The BIO must reference live folios that permit dirty publication.
#[export]
unsafe extern "C" fn bio_set_pages_dirty(bio: *mut Bio) {
    record(Stage::Dirty);
    if stage_failure(Stage::Dirty) {
        return;
    }
    // SAFETY: The caller owns dirty publication for all vectors.
    for index in 0..unsafe { (*bio).bi_vcnt } {
        // SAFETY: The index is below the published vector count.
        let vec = unsafe { bvec(bio, index.into()) };
        // SAFETY: The vector owns a live folio.
        let folio = unsafe { bindings::rust_helper_bio_vector_bvec_folio(vec) };
        // SAFETY: The caller owns the dirty transition.
        unsafe { bindings::rust_helper_bio_vector_folio_mark_dirty_lock(folio) };
    }
}

/// Defines the exported deferred dirty-page check.
///
/// # Safety
///
/// The caller must transfer one BIO completion reference.
#[export]
unsafe extern "C" fn bio_check_pages_dirty(bio: *mut Bio) {
    record(Stage::CheckDirty);
    if stage_failure(Stage::CheckDirty) {
        return;
    }
    // SAFETY: The caller owns all vectors and one completion reference.
    for index in 0..unsafe { (*bio).bi_vcnt } {
        // SAFETY: The index is below the published vector count.
        let vec = unsafe { bvec(bio, index.into()) };
        // SAFETY: The vector owns a live folio.
        let folio = unsafe { bindings::rust_helper_bio_vector_bvec_folio(vec) };
        // SAFETY: The folio remains live during the dirty-state check.
        if !unsafe { bindings::rust_helper_bio_vector_folio_test_dirty(folio) } {
            // SAFETY: Clean folios require deferred task-context release.
            unsafe { bindings::rust_helper_bio_vector_defer_dirty(bio) };
            return;
        }
    }
    // SAFETY: All folios are dirty and the BIO owns the completion.
    unsafe {
        bindings::rust_helper_bio_vector_release_pages(bio, false);
        bindings::bio_put(bio);
    }
}

/// Defines the exported BIO advancement entry.
///
/// # Safety
///
/// The BIO must contain at least `bytes` bytes.
#[export]
unsafe extern "C" fn __bio_advance(bio: *mut Bio, bytes: c_uint) {
    record(Stage::Advance);
    if stage_failure(Stage::Advance) {
        return;
    }
    // SAFETY: The caller owns the matching context advancement.
    unsafe {
        if bindings::rust_helper_bio_vector_has_integrity(bio) {
            bindings::rust_helper_bio_vector_advance_integrity(bio, bytes);
        }
        bindings::rust_helper_bio_vector_advance_crypt(bio, bytes);
        bindings::rust_helper_bio_vector_advance_iter(bio, bytes);
    }
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_vector_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_vector_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_vector_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_vector_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BIO_VECTOR_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_vector_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return -EINVAL;
    };
    record(stage);
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        injected_error()
    } else {
        -EINVAL
    }
}
