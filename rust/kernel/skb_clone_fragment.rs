// SPDX-License-Identifier: GPL-2.0

//! Native skb clone and fragment ownership.
//!
//! Rust defines private-head copies, head expansion, full-copy expansion,
//! fragment split and shift transitions, and shared-head uncloning. C retains
//! shared layouts, allocation, page references, zero-copy conversion,
//! checksum state, and page-pool recycling.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
use macros::export;

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Gfp = bindings::gfp_t;
type Skb = bindings::sk_buff;
type SharedInfo = bindings::skb_shared_info;
type Frag = bindings::skb_frag_t;

const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE;
const SKB_ALLOC_FCLONE: c_int = bindings::SKB_ALLOC_FCLONE as c_int;
const SKB_CONSUMED: c_uint = bindings::skb_drop_reason_SKB_CONSUMED as c_uint;
const MAX_SKB_FRAGS: usize = bindings::MAX_SKB_FRAGS as usize;

const SKBFL_SHARED_FRAG: u8 = bindings::SKBFL_SHARED_FRAG as u8;
const SKBFL_PURE_ZEROCOPY: u8 = bindings::SKBFL_PURE_ZEROCOPY as u8;
const SKB_GSO_FRAGLIST: u32 = bindings::SKB_GSO_FRAGLIST as u32;
const CHECKSUM_PARTIAL: c_int = bindings::CHECKSUM_PARTIAL as c_int;

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    CopyEntry = 0,
    CopySize,
    CopyAlloc,
    CopyReserve,
    CopyPut,
    CopyLinear,
    CopyAccounting,
    CopyOrphan,
    CopyZcopy,
    CopyFrags,
    CopyFragRef,
    CopyFragFlags,
    CopyFragList,
    CopyFragListRef,
    CopyHeader,
    CopyPublish,
    ExpandEntry,
    ExpandValidate,
    ExpandDowngrade,
    ExpandPfmemalloc,
    ExpandSize,
    ExpandAlloc,
    ExpandLinearCopy,
    ExpandShinfoCopy,
    ExpandCloned,
    ExpandOrphan,
    ExpandZcopy,
    ExpandFragRef,
    ExpandFragListRef,
    ExpandReleaseData,
    ExpandFreeHead,
    ExpandTruesize,
    CopyExpandEntry,
    CopyExpandReadable,
    CopyExpandGso,
    CopyExpandAlloc,
    CopyExpandReserve,
    CopyExpandPut,
    CopyExpandHeadCopy,
    CopyExpandDataCopy,
    CopyExpandHeader,
    CopyExpandOffsets,
    CopyExpandPublish,
    CopyExpandRollback,
    SplitEntry,
    SplitDowngrade,
    SplitFlags,
    SplitZcopy,
    SplitHeaderDecision,
    SplitHeaderCopy,
    SplitHeaderFrags,
    SplitHeaderPublish,
    SplitPagedDecision,
    SplitPagedScan,
    SplitPagedFull,
    SplitPagedPartialRef,
    SplitPagedPartialAdjust,
    SplitPagedCounts,
    SplitPagedUnreadable,
    SplitPublish,
    ShiftEntry,
    ShiftHeadlen,
    ShiftZcopy,
    ShiftSnapshot,
    ShiftCoalesce,
    ShiftPartialUnclone,
    ShiftPartialAdjust,
    ShiftCapacity,
    ShiftUnclone,
    ShiftTransferLoop,
    ShiftFullFrag,
    ShiftPartialFrag,
    ShiftTargetPublish,
    ShiftMerge,
    ShiftCompact,
    ShiftInvariant,
    ShiftChecksum,
    ShiftSharedFlags,
    ShiftLengths,
    ShiftPublish,
}

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::ShiftPublish as usize + 1;

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
fn reach(stage: Stage) -> bool {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

#[inline]
/// Returns the shared-info pointer for a live skb.
///
/// # Safety
///
/// `skb` must point to a live skb whose head allocation remains valid.
unsafe fn shinfo(skb: *const Skb) -> *const SharedInfo {
    // SAFETY: The caller supplies a live skb.
    unsafe { bindings::rust_helper_skb_clone_frag_shinfo(skb) }
}

#[inline]
/// Returns the exclusively writable shared-info pointer for a live skb.
///
/// # Safety
///
/// `skb` must point to a live skb with no other shared-info references.
unsafe fn shinfo_mut(skb: *mut Skb) -> *mut SharedInfo {
    // SAFETY: The caller supplies a live, exclusively mutable skb.
    unsafe { bindings::rust_helper_skb_clone_frag_shinfo_mut(skb) }
}

#[inline]
/// Returns the linear head length of a live skb.
///
/// # Safety
///
/// `skb` must point to a live skb.
unsafe fn headlen(skb: *const Skb) -> c_uint {
    // SAFETY: The caller supplies a live skb.
    unsafe { bindings::rust_helper_skb_clone_frag_headlen(skb) }
}

#[inline]
/// Returns the receive allocation flag for a live skb.
///
/// # Safety
///
/// `skb` must point to a live skb.
unsafe fn alloc_rx_flag(skb: *const Skb) -> c_int {
    // SAFETY: The caller supplies a live skb.
    unsafe { bindings::rust_helper_skb_clone_frag_alloc_rx_flag(skb) }
}

#[inline]
/// Tests whether a live skb owns paged fragments.
///
/// # Safety
///
/// `skb` must point to a live skb whose shared-info object is valid.
unsafe fn has_frags(skb: *const Skb) -> bool {
    // SAFETY: The caller supplies a live skb.
    unsafe { (*shinfo(skb)).nr_frags != 0 }
}

#[inline]
/// Tests whether a live skb owns a fragment list.
///
/// # Safety
///
/// `skb` must point to a live skb whose shared-info object is valid.
unsafe fn has_frag_list(skb: *const Skb) -> bool {
    // SAFETY: The caller supplies a live skb.
    unsafe { bindings::rust_helper_skb_clone_frag_has_frag_list(skb) }
}

/// Releases one live skb reference.
///
/// # Safety
///
/// The caller must transfer one live reference to `skb`.
unsafe fn consume(skb: *mut Skb) {
    // SAFETY: The caller transfers one live reference.
    unsafe { bindings::consume_skb(skb) };
}

/// Copies one fragment descriptor.
///
/// # Safety
///
/// Both indices must be below `MAX_SKB_FRAGS`. The caller must exclusively
/// own the destination slot.
unsafe fn copy_frag(
    destination: *mut SharedInfo,
    destination_index: usize,
    source: *const SharedInfo,
    source_index: usize,
) {
    // SAFETY: Both indices are below the configured maximum and the caller
    // owns the destination slot.
    unsafe {
        (*destination).frags[destination_index] = (*source).frags[source_index];
    }
}

/// Returns one fragment descriptor address.
///
/// # Safety
///
/// `index` must be below `MAX_SKB_FRAGS` and `destination` must be valid.
unsafe fn frag(destination: *mut SharedInfo, index: usize) -> *mut Frag {
    // SAFETY: The caller supplies a valid fragment index.
    unsafe { (*destination).frags.as_mut_ptr().add(index) }
}

/// Acquires shell references for every member of a fragment list.
///
/// # Safety
///
/// `first` must be null or start a live fragment list.
unsafe fn copy_frag_list_refs(first: *mut Skb) {
    let mut list = first;
    while !list.is_null() {
        // SAFETY: The list link is live and gains a shell reference.
        unsafe { bindings::rust_helper_skb_clone_frag_skb_get(list) };
        // SAFETY: The current list entry is live.
        list = unsafe { bindings::rust_helper_skb_next(list) };
    }
}

/// Creates a private linear head while sharing paged data.
///
/// # Safety
///
/// `skb` must remain live through the copy transition. The caller receives
/// one reference to the returned skb.
#[export]
unsafe extern "C" fn __pskb_copy_fclone(
    skb: *mut Skb,
    headroom: c_int,
    gfp_mask: Gfp,
    fclone: bool,
) -> *mut Skb {
    if reach(Stage::CopyEntry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live source skb.
    let source_headlen = unsafe { headlen(skb) };
    let size = source_headlen.wrapping_add(headroom as u32);
    if reach(Stage::CopySize) {
        return ptr::null_mut();
    }
    if reach(Stage::CopyAlloc) {
        return ptr::null_mut();
    }

    // SAFETY: The helper only selects the receive allocation flag.
    let mut flags = unsafe { alloc_rx_flag(skb) };
    if fclone {
        flags |= SKB_ALLOC_FCLONE;
    }
    // SAFETY: The source allocation contract supplies both policy values.
    let new = unsafe { bindings::__alloc_skb(size, gfp_mask, flags, NUMA_NO_NODE) };
    if new.is_null() {
        return new;
    }

    if reach(Stage::CopyReserve) {
        // SAFETY: The new skb owns one reference and has no shared additions.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    // SAFETY: The new skb has enough tailroom for the copied linear extent.
    unsafe {
        bindings::rust_helper_skb_clone_frag_prepare_copy(new, headroom as u32, source_headlen)
    };
    if reach(Stage::CopyPut) {
        // SAFETY: The new skb remains the sole owner.
        unsafe { consume(new) };
        return ptr::null_mut();
    }

    // SAFETY: The destination has the copied linear extent.
    unsafe {
        bindings::rust_helper_skb_clone_frag_copy_linear(skb, (*new).data.cast(), source_headlen)
    };
    if reach(Stage::CopyLinear) {
        // SAFETY: No shared-data references have been acquired.
        unsafe { consume(new) };
        return ptr::null_mut();
    }

    // SAFETY: Both skbs are live and `new` is exclusively owned.
    unsafe {
        (*new).truesize += (*skb).data_len;
        (*new).data_len = (*skb).data_len;
        (*new).len = (*skb).len;
    }
    if reach(Stage::CopyAccounting) {
        // SAFETY: No shared-data references have been acquired.
        unsafe { consume(new) };
        return ptr::null_mut();
    }

    // SAFETY: The source is live.
    if unsafe { has_frags(skb) } {
        if reach(Stage::CopyOrphan) {
            // SAFETY: No shared-data references have been acquired.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        // SAFETY: The helper retains the fragment-orphaning policy.
        if unsafe { bindings::rust_helper_skb_clone_frag_orphan(skb, gfp_mask) } != 0 {
            // SAFETY: No shared-data references have been acquired.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        if reach(Stage::CopyZcopy) {
            // SAFETY: No fragment references have been acquired.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        // SAFETY: The helper retains zero-copy sharing and conversion.
        if unsafe { bindings::rust_helper_skb_clone_frag_zcopy_clone(new, skb, gfp_mask) } != 0 {
            // SAFETY: The failed conversion did not retain new fragment state.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        if reach(Stage::CopyFrags) {
            // SAFETY: The new skb owns any zero-copy state attached above.
            unsafe { consume(new) };
            return ptr::null_mut();
        }

        // SAFETY: The shared-info pointers remain live because no head is
        // released in this transition.
        let source_info = unsafe { shinfo(skb) };
        // SAFETY: The new skb is live and no head release occurs before use.
        let new_info = unsafe { shinfo_mut(new) };
        // SAFETY: The source count is within the fixed fragment array.
        let count = unsafe { (*source_info).nr_frags as usize };
        for index in 0..count {
            if index == 0 && reach(Stage::CopyFragRef) {
                // SAFETY: The destination owns every slot published so far.
                unsafe { consume(new) };
                return ptr::null_mut();
            }
            // SAFETY: Both indices are valid and the destination slot is
            // exclusively owned.
            unsafe {
                copy_frag(new_info, index, source_info, index);
                bindings::rust_helper_skb_clone_frag_ref_index(skb, index as c_int);
                (*new_info).nr_frags = (index + 1) as u8;
            }
        }
        if reach(Stage::CopyFragFlags) {
            // SAFETY: The destination owns the copied fragment references.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        // SAFETY: Both shared-info objects are live.
        unsafe {
            (*new_info).flags |= (*source_info).flags & SKBFL_SHARED_FRAG;
        }
    }

    // SAFETY: The source is live.
    if unsafe { has_frag_list(skb) } {
        if reach(Stage::CopyFragList) {
            // SAFETY: The destination owns any copied fragment references.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        if reach(Stage::CopyFragListRef) {
            // SAFETY: The destination owns only references accounted for above.
            unsafe { consume(new) };
            return ptr::null_mut();
        }
        // SAFETY: Both shared-info objects are live.
        let first = unsafe { (*shinfo(skb)).frag_list };
        // SAFETY: The destination has exclusive fragment-list storage.
        unsafe { (*shinfo_mut(new)).frag_list = first };
        // SAFETY: Every list member holds a live shell reference.
        unsafe { copy_frag_list_refs(first) };
    }

    if reach(Stage::CopyHeader) {
        // SAFETY: The destination owns every acquired data and list
        // reference.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    // SAFETY: Both skbs are live.
    unsafe { bindings::skb_copy_header(new, skb) };
    let _ = reach(Stage::CopyPublish);
    new
}

/// Reallocates an skb head and publishes private shared state.
///
/// # Safety
///
/// `skb` must hold one user reference and must not be shared.
#[export]
unsafe extern "C" fn pskb_expand_head(
    skb: *mut Skb,
    nhead: c_int,
    ntail: c_int,
    mut gfp_mask: Gfp,
) -> c_int {
    if reach(Stage::ExpandEntry) {
        return -(bindings::ENOMEM as c_int);
    }
    if nhead < 0 {
        // SAFETY: Preserve the original invalid-argument contract.
        unsafe { bindings::BUG() };
    }
    if reach(Stage::ExpandValidate) {
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The helper retains the original shared skb diagnostic.
    if unsafe { bindings::rust_helper_skb_shared(skb) } {
        // SAFETY: Preserve the original caller contract.
        unsafe { bindings::BUG() };
    }
    // SAFETY: The helper only changes zero-copy ownership state.
    unsafe { bindings::rust_helper_skb_clone_frag_downgrade_managed(skb) };
    if reach(Stage::ExpandDowngrade) {
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The helper only reads pfmemalloc state.
    if unsafe { bindings::rust_helper_skb_pfmemalloc(skb) } {
        // SAFETY: The helper adds the retained reserve allocation flag.
        gfp_mask = unsafe { bindings::rust_helper_skb_gfp_memalloc(gfp_mask) };
    }
    if reach(Stage::ExpandPfmemalloc) {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The source is live.
    let old_size = unsafe { bindings::rust_helper_skb_clone_frag_end_offset(skb) };
    let mut allocation_size = old_size
        .wrapping_add(nhead as u32)
        .wrapping_add(ntail as u32);
    if reach(Stage::ExpandSize) {
        return -(bindings::ENOMEM as c_int);
    }
    if reach(Stage::ExpandAlloc) {
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The caller supplies a live skb for reserve-accounting policy.
    let data = unsafe {
        bindings::rust_helper_skb_clone_frag_alloc_head(
            &mut allocation_size,
            gfp_mask,
            NUMA_NO_NODE,
            skb,
        )
    };
    if data.is_null() {
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The helper only strips the shared-info extent.
    let size = unsafe { bindings::rust_helper_skb_clone_frag_with_overhead(allocation_size) };

    if reach(Stage::ExpandLinearCopy) {
        // SAFETY: The new allocation is exclusively owned and unpublished.
        unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The new allocation has sufficient head extent.
    unsafe { bindings::rust_helper_skb_clone_frag_copy_head(skb, data, nhead as u32) };
    if reach(Stage::ExpandShinfoCopy) {
        // SAFETY: The new allocation is unpublished.
        unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The source shared-info object is live.
    let source_info = unsafe { shinfo(skb) };
    // SAFETY: The source count is within the fixed fragment array.
    let nr_frags = unsafe { (*source_info).nr_frags as usize };
    // SAFETY: The fragment count determines the copied prefix size.
    let prefix = unsafe { bindings::rust_helper_skb_clone_frag_shinfo_prefix(nr_frags as c_uint) };
    // SAFETY: The shared-info extent starts at the published end offset.
    let new_info = unsafe { data.cast::<u8>().add(size as usize).cast::<SharedInfo>() };
    // SAFETY: The new allocation reserves the complete shared-info extent.
    unsafe {
        ptr::copy_nonoverlapping(
            source_info.cast::<u8>(),
            new_info.cast::<u8>(),
            prefix as usize,
        )
    };
    if reach(Stage::ExpandCloned) {
        // SAFETY: The new allocation is unpublished.
        unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
        return -(bindings::ENOMEM as c_int);
    }

    if reach(Stage::ExpandFreeHead) {
        // SAFETY: The new allocation is unpublished.
        unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The source is live.
    if unsafe { Skb::cloned_raw(skb) != 0 } {
        if reach(Stage::ExpandOrphan) {
            // SAFETY: The new allocation is unpublished.
            unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
            return -(bindings::ENOMEM as c_int);
        }
        // SAFETY: The helper retains the original fragment-orphaning policy.
        if unsafe { bindings::rust_helper_skb_clone_frag_orphan(skb, gfp_mask) } != 0 {
            // SAFETY: The new allocation is unpublished.
            unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
            return -(bindings::ENOMEM as c_int);
        }
        if reach(Stage::ExpandZcopy) {
            // SAFETY: The new allocation is unpublished.
            unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
            return -(bindings::ENOMEM as c_int);
        }
        // SAFETY: The source owns the zero-copy user argument.
        if unsafe { bindings::rust_helper_skb_clone_frag_has_zcopy(skb) } {
            // SAFETY: The helper retains the user-argument reference.
            unsafe { bindings::rust_helper_skb_clone_frag_get_net_zcopy(skb) };
        }
        if reach(Stage::ExpandFragRef) {
            // SAFETY: The new allocation is unpublished and has no references.
            unsafe { bindings::rust_helper_skb_clone_frag_free_head(data) };
            return -(bindings::ENOMEM as c_int);
        }
        for index in 0..nr_frags {
            // SAFETY: The source shared info remains live and the index is
            // valid.
            unsafe { bindings::rust_helper_skb_clone_frag_ref_index(skb, index as c_int) };
        }
        if reach(Stage::ExpandFragListRef) {
            // The new allocation is replaced by references on the source.
            // Publish the references so releasing the old data remains
            // balanced only when the complete transition succeeds. The
            // checkpoint is observational at this internal boundary.
        }
        // SAFETY: The source shared-info object remains live.
        if unsafe { has_frag_list(skb) } {
            // SAFETY: Every list member remains live.
            unsafe { copy_frag_list_refs((*source_info).frag_list) };
        }
        let _ = reach(Stage::ExpandReleaseData);
        // SAFETY: New fragment, list, and zero-copy references are held.
        unsafe { bindings::rust_helper_skb_release_data(skb, SKB_CONSUMED) };
    } else {
        // SAFETY: The source owns its old head exclusively.
        unsafe { bindings::rust_helper_skb_clone_frag_free_old_head(skb) };
    }

    // SAFETY: The caller supplies a live skb.
    let old_head = unsafe { (*skb).head };
    // SAFETY: The allocation has at least `nhead` bytes before the data.
    let new_start = unsafe { data.cast::<u8>().add(nhead as usize) };
    let data_offset = new_start as isize - old_head as isize;
    // SAFETY: The old data references were transferred or released above.
    unsafe {
        (*skb).head = data.cast();
        Skb::set_head_frag_raw(skb, 0);
        bindings::rust_helper_skb_clone_frag_add_offsets(skb, data_offset, nhead as u32);
    }
    // SAFETY: The new head extent is published.
    unsafe {
        bindings::rust_helper_skb_clone_frag_set_end_offset(skb, size);
    }
    // SAFETY: Header offsets move with the published head.
    unsafe {
        bindings::rust_helper_skb_clone_frag_headers_update(skb, nhead);
    }
    // SAFETY: The new shared info starts with one data reference.
    unsafe {
        Skb::set_cloned_raw(skb, 0);
        (*skb).hdr_len = 0;
        Skb::set_nohdr_raw(skb, 0);
    }
    // SAFETY: The new shared info starts with one data reference.
    unsafe {
        bindings::rust_helper_skb_clone_frag_set_dataref(skb);
    }
    if reach(Stage::ExpandTruesize) {
        // Publication is complete. This checkpoint intentionally records the
        // injected stage without splitting an atomic head transition.
        return 0;
    }
    // SAFETY: The helper applies the original socket-ownership condition.
    if unsafe { bindings::rust_helper_skb_clone_frag_adjust_truesize(skb) } {
        // SAFETY: The new head extent is published.
        unsafe { (*skb).truesize = (*skb).truesize.wrapping_add(size.wrapping_sub(old_size)) };
    }
    0
}

/// Reallocates a private head while preserving the original truesize.
///
/// # Safety
///
/// `skb` must remain live and must permit uncloning.
#[export]
unsafe extern "C" fn __skb_unclone_keeptruesize(skb: *mut Skb, pri: Gfp) -> c_int {
    // SAFETY: The source is live.
    let saved_end = unsafe { bindings::rust_helper_skb_clone_frag_end_offset(skb) };
    // SAFETY: The source is live.
    let saved_truesize = unsafe { (*skb).truesize };
    // SAFETY: The caller supplies the original unclone contract.
    let result = unsafe { pskb_expand_head(skb, 0, 0, pri) };
    if result != 0 {
        return result;
    }
    // SAFETY: The expand transition succeeded.
    unsafe { (*skb).truesize = saved_truesize };
    // SAFETY: The source is live.
    if unsafe { bindings::rust_helper_skb_clone_frag_end_offset(skb) } == saved_end {
        return 0;
    }

    // SAFETY: The current shared-info object is live.
    let source_info = unsafe { shinfo(skb) };
    // SAFETY: The fragment count is within the fixed array.
    let nr_frags = unsafe { (*source_info).nr_frags as usize };
    // SAFETY: The fragment count determines the copied prefix size.
    let prefix = unsafe { bindings::rust_helper_skb_clone_frag_shinfo_prefix(nr_frags as c_uint) };
    // SAFETY: The destination lies within the current head allocation.
    unsafe {
        let destination = (*skb).head.add(saved_end as usize).cast::<SharedInfo>();
        ptr::copy(
            source_info.cast::<u8>(),
            destination.cast::<u8>(),
            prefix as usize,
        );
        bindings::rust_helper_skb_clone_frag_set_end_offset(skb, saved_end);
    }
    0
}

/// Copies and expands an skb into exclusive storage.
///
/// # Safety
///
/// `skb` must remain live through the copy. The caller receives one
/// reference to the returned skb.
#[export]
unsafe extern "C" fn skb_copy_expand(
    skb: *const Skb,
    newheadroom: c_int,
    newtailroom: c_int,
    gfp_mask: Gfp,
) -> *mut Skb {
    if reach(Stage::CopyExpandEntry) {
        return ptr::null_mut();
    }
    // SAFETY: The source is live.
    if !unsafe { bindings::rust_helper_skb_clone_frag_is_readable(skb) } {
        return ptr::null_mut();
    }
    if reach(Stage::CopyExpandReadable) {
        return ptr::null_mut();
    }
    // SAFETY: The source shared info is live.
    if unsafe { (*shinfo(skb)).gso_type & SKB_GSO_FRAGLIST } != 0 {
        // SAFETY: Preserve the original unsupported-layout diagnostic.
        crate::warn_on!(true);
        return ptr::null_mut();
    }
    if reach(Stage::CopyExpandGso) {
        return ptr::null_mut();
    }

    // SAFETY: The source is live.
    let oldheadroom = unsafe { bindings::rust_helper_skb_clone_frag_headroom(skb) };
    // SAFETY: The source is live.
    let len = unsafe { (*skb).len };
    let size = (newheadroom as u32)
        .wrapping_add(len)
        .wrapping_add(newtailroom as u32);
    if reach(Stage::CopyExpandAlloc) {
        return ptr::null_mut();
    }
    // SAFETY: The helper only selects the receive allocation flag.
    let flags = unsafe { alloc_rx_flag(skb) };
    // SAFETY: The caller supplies the allocation policy.
    let new = unsafe { bindings::__alloc_skb(size, gfp_mask, flags, NUMA_NO_NODE) };
    if new.is_null() {
        return new;
    }
    if reach(Stage::CopyExpandReserve) {
        // SAFETY: The destination owns one reference.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    // SAFETY: The allocation includes both requested extents.
    unsafe { bindings::rust_helper_skb_clone_frag_prepare_copy(new, newheadroom as u32, len) };
    if reach(Stage::CopyExpandPut) {
        // SAFETY: No data references have been shared.
        unsafe { consume(new) };
        return ptr::null_mut();
    }

    let (head_copy_len, head_copy_off) = if newheadroom <= oldheadroom as c_int {
        (newheadroom as u32, 0)
    } else {
        (oldheadroom, newheadroom as u32 - oldheadroom)
    };
    if reach(Stage::CopyExpandHeadCopy) {
        // SAFETY: No data references have been shared.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    if reach(Stage::CopyExpandDataCopy) {
        // SAFETY: No data references have been shared.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    let copy_len = len.wrapping_add(head_copy_len);
    // SAFETY: The destination head has headroom and the source is live.
    let error = unsafe {
        bindings::skb_copy_bits(
            skb,
            -(head_copy_len as c_int),
            (*new).head.add(head_copy_off as usize).cast(),
            copy_len as c_int,
        )
    };
    if error != 0 {
        // SAFETY: Preserve the original complete-copy contract.
        unsafe { bindings::BUG() };
    }
    if reach(Stage::CopyExpandHeader) {
        // SAFETY: The destination owns all copied bytes.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    // SAFETY: Both skbs are live.
    unsafe { bindings::skb_copy_header(new, skb) };
    if reach(Stage::CopyExpandOffsets) {
        // SAFETY: The header copy has no external references.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    // SAFETY: The destination header offsets must move with its headroom.
    unsafe {
        bindings::rust_helper_skb_clone_frag_headers_update(new, newheadroom - oldheadroom as c_int)
    };
    if reach(Stage::CopyExpandRollback) {
        // SAFETY: Roll back the complete private copy.
        unsafe { consume(new) };
        return ptr::null_mut();
    }
    let _ = reach(Stage::CopyExpandPublish);
    new
}

/// Splits an skb at a linear or paged boundary.
///
/// # Safety
///
/// `skb` and `skb1` must be distinct live skbs. `skb1` receives the tail
/// ownership from `skb`.
#[export]
unsafe extern "C" fn skb_split(skb: *mut Skb, skb1: *mut Skb, len: c_uint) {
    if reach(Stage::SplitEntry) {
        return;
    }
    // SAFETY: The source is live.
    let position = unsafe { headlen(skb) as usize };
    // SAFETY: The helper retains the managed zero-copy downgrade.
    unsafe { bindings::rust_helper_skb_clone_frag_downgrade_managed(skb) };
    if reach(Stage::SplitDowngrade) {
        return;
    }

    // SAFETY: Both skbs are live.
    unsafe {
        (*shinfo_mut(skb1)).flags |=
            (*shinfo(skb)).flags & (SKBFL_SHARED_FRAG | SKBFL_PURE_ZEROCOPY);
    }
    if reach(Stage::SplitFlags) {
        return;
    }
    // SAFETY: The helper retains zero-copy sharing policy.
    unsafe { bindings::rust_helper_skb_clone_frag_zcopy_clone(skb1, skb, 0) };
    if reach(Stage::SplitZcopy) {
        return;
    }

    if (len as usize) < position {
        if reach(Stage::SplitHeaderDecision) {
            return;
        }
        if reach(Stage::SplitHeaderCopy) {
            return;
        }
        let copy_len = position - len as usize;
        // SAFETY: The caller allocated enough tailroom in `skb1`.
        unsafe {
            bindings::rust_helper_skb_clone_frag_put(skb1, copy_len as u32);
            bindings::rust_helper_skb_clone_frag_copy_linear_offset(
                skb,
                len,
                (*skb1).data.cast(),
                copy_len as u32,
            );
        }
        if reach(Stage::SplitHeaderFrags) {
            // The copied destination remains a valid partial split.
            return;
        }
        // SAFETY: Both shared-info objects are live.
        let source_info = unsafe { shinfo_mut(skb) };
        // SAFETY: The destination shared-info object is live and exclusively
        // owned by this split transition.
        let destination_info = unsafe { shinfo_mut(skb1) };
        // SAFETY: The source count is within the fixed array.
        let count = unsafe { (*source_info).nr_frags as usize };
        for index in 0..count {
            // SAFETY: The destination starts with an empty fragment list and
            // receives ownership of the source metadata.
            unsafe { copy_frag(destination_info, index, source_info, index) };
        }
        // SAFETY: Both skbs are live and ownership moves to the destination.
        unsafe {
            (*destination_info).nr_frags = count as u8;
            if bindings::rust_helper_skb_clone_frag_unreadable(skb) {
                bindings::rust_helper_skb_clone_frag_set_unreadable(skb1);
            }
            (*source_info).nr_frags = 0;
            (*skb1).data_len = (*skb).data_len;
            (*skb1).len += (*skb1).data_len;
            (*skb).data_len = 0;
            (*skb).len = len;
            bindings::rust_helper_skb_clone_frag_set_tail_pointer(skb, len);
        }
        if reach(Stage::SplitHeaderPublish) {
            return;
        }
        let _ = reach(Stage::SplitPublish);
        return;
    }

    if reach(Stage::SplitPagedDecision) {
        return;
    }
    if reach(Stage::SplitPagedScan) {
        return;
    }
    // SAFETY: Both shared-info objects are live.
    let source_info = unsafe { shinfo_mut(skb) };
    // SAFETY: The destination shared-info object is live and exclusively
    // owned by this split transition.
    let destination_info = unsafe { shinfo_mut(skb1) };
    // SAFETY: The source count is within the fixed array.
    let count = unsafe { (*source_info).nr_frags as usize };
    // SAFETY: The source remains live through metadata transfer.
    let source_len = unsafe { (*skb).len };
    // SAFETY: Both shared-info objects are live and exclusively owned by this
    // split transition.
    unsafe {
        (*source_info).nr_frags = 0;
        (*destination_info).nr_frags = 0;
        (*skb1).len = source_len.wrapping_sub(len);
        (*skb1).data_len = (*skb1).len;
        (*skb).len = len;
        (*skb).data_len = len.wrapping_sub(position as u32);
    }

    let mut scan = position;
    let mut destination_count = 0usize;
    for index in 0..count {
        // SAFETY: The index is valid.
        let size = unsafe { (*source_info).frags[index].len as usize };
        if scan.wrapping_add(size) > len as usize {
            if reach(Stage::SplitPagedFull) {
                // No reference has been acquired for this fragment yet.
            }
            // SAFETY: The destination slot and source slot are valid.
            unsafe { copy_frag(destination_info, destination_count, source_info, index) };
            if scan < len as usize {
                let split = (len as usize) - scan;
                if reach(Stage::SplitPagedPartialRef) {
                    // The source retains ownership of the first extent. The
                    // second extent needs a reference before metadata split.
                }
                // SAFETY: The source fragment remains live.
                unsafe { bindings::rust_helper_skb_clone_frag_ref_index(skb, index as c_int) };
                if reach(Stage::SplitPagedPartialAdjust) {
                    // The destination already owns the new reference and the
                    // source remains unchanged until metadata publication.
                }
                // SAFETY: Both fragment descriptors are valid and disjoint.
                unsafe {
                    let destination_frag = frag(destination_info, destination_count);
                    (*destination_frag).offset =
                        (*destination_frag).offset.wrapping_add(split as u32);
                    (*destination_frag).len = (*destination_frag).len.wrapping_sub(split as u32);
                    (*source_info).frags[index].len = split as u32;
                    (*source_info).nr_frags += 1;
                }
            }
            destination_count += 1;
        } else {
            // SAFETY: The source slot remains valid.
            unsafe { (*source_info).nr_frags += 1 };
        }
        scan = scan.wrapping_add(size);
    }
    if reach(Stage::SplitPagedCounts) {
        // Fragment counts are published below with the unreadable state.
    }
    // SAFETY: Both skbs are live and the destination starts empty.
    unsafe {
        (*destination_info).nr_frags = destination_count as u8;
        if bindings::rust_helper_skb_clone_frag_unreadable(skb) {
            bindings::rust_helper_skb_clone_frag_set_unreadable(skb1);
        }
    }
    if reach(Stage::SplitPagedUnreadable) {
        // The complete metadata transition is valid before this observation.
    }
    let _ = reach(Stage::SplitPublish);
}

/// Adjusts metadata for a coalesced partial shift.
///
/// # Safety
///
/// Both skbs must remain live with private shared-info objects. `merge` must
/// name the final target fragment.
unsafe fn shift_adjust_partial(source: *mut Skb, target: *mut Skb, merge: usize, shiftlen: c_int) {
    // SAFETY: Both heads are unshared and their shared-info pointers are live.
    unsafe {
        let source_info = shinfo_mut(source);
        let target_info = shinfo_mut(target);
        (*target_info).frags[merge].len = (*target_info).frags[merge]
            .len
            .wrapping_add(shiftlen as u32);
        (*source_info).frags[0].len = (*source_info).frags[0].len.wrapping_sub(shiftlen as u32);
        (*source_info).frags[0].offset =
            (*source_info).frags[0].offset.wrapping_add(shiftlen as u32);
    }
}

/// Shifts paged data from one skb to another.
///
/// # Safety
///
/// Both skbs must remain live. `source` must contain only paged data and the
/// caller must not retain shared-info pointers across this call.
#[export]
unsafe extern "C" fn skb_shift(target: *mut Skb, source: *mut Skb, shiftlen: c_int) -> c_int {
    if reach(Stage::ShiftEntry) {
        return 0;
    }
    // SAFETY: The source is live.
    if unsafe { (*source).len } < shiftlen as u32 {
        // SAFETY: Preserve the original invalid-length contract.
        unsafe { bindings::BUG() };
    }
    if reach(Stage::ShiftHeadlen) {
        return 0;
    }
    // SAFETY: The source is live.
    if unsafe { headlen(source) } != 0 {
        return 0;
    }
    if reach(Stage::ShiftZcopy) {
        return 0;
    }
    // SAFETY: Both skbs are live.
    if unsafe {
        bindings::rust_helper_skb_clone_frag_has_zcopy(target)
            || bindings::rust_helper_skb_clone_frag_has_zcopy(source)
    } {
        return 0;
    }
    if reach(Stage::ShiftSnapshot) {
        return 0;
    }
    // SAFETY: The helper emits the retained diagnostics only.
    unsafe { bindings::rust_helper_skb_clone_frag_check_shift(target, source) };

    let mut todo = shiftlen;
    let mut from = 0usize;
    // SAFETY: The target is live and its shared-info object is valid.
    let mut to = unsafe { (*shinfo(target)).nr_frags as usize };
    let merge;
    let mut only_merged = false;

    // SAFETY: Source and target shared-info objects are live.
    let source_info = unsafe { shinfo(source) };
    // SAFETY: The caller supplies paged source data and a non-empty first
    // fragment when shifting bytes.
    let first = unsafe { (*source_info).frags[0] };
    if reach(Stage::ShiftCoalesce) {
        // The checkpoint occurs before any ownership transfer.
    }
    // SAFETY: The helper only inspects target state.
    let coalesce = unsafe {
        bindings::rust_helper_skb_clone_frag_can_coalesce(
            target,
            to as c_int,
            first.netmem,
            first.offset as c_int,
        )
    };
    if !coalesce {
        merge = -1;
    } else {
        merge = to as isize - 1;
        todo = todo.wrapping_sub(first.len as c_int);
        if todo < 0 {
            if reach(Stage::ShiftPartialUnclone) {
                return 0;
            }
            // SAFETY: Both skbs permit the retained unclone transition.
            if unsafe { bindings::rust_helper_skb_clone_frag_unclone_keep(source) } != 0 {
                return 0;
            }
            // SAFETY: The target is live and permits the retained unclone.
            if unsafe { bindings::rust_helper_skb_clone_frag_unclone_keep(target) } != 0 {
                return 0;
            }
            if reach(Stage::ShiftPartialAdjust) {
                // The transition below is one atomic metadata adjustment.
            }
            // SAFETY: Both heads now have private shared info.
            unsafe {
                shift_adjust_partial(source, target, merge as usize, shiftlen);
            }
            only_merged = true;
        } else {
            from += 1;
        }
    }

    if !only_merged {
        // SAFETY: The source is live throughout the shift transition.
        let source_len = unsafe { (*source).len };
        // SAFETY: The source shared-info object is live.
        let source_count = unsafe { (*shinfo(source)).nr_frags as usize };
        if shiftlen == source_len as c_int
            && source_count.saturating_sub(from) > MAX_SKB_FRAGS.saturating_sub(to)
        {
            return 0;
        }
        if reach(Stage::ShiftCapacity) {
            return 0;
        }
        if reach(Stage::ShiftUnclone) {
            return 0;
        }
        // SAFETY: Both skbs permit the retained unclone transition.
        if unsafe { bindings::rust_helper_skb_clone_frag_unclone_keep(source) } != 0 {
            return 0;
        }
        // SAFETY: The target is live and permits the retained unclone.
        if unsafe { bindings::rust_helper_skb_clone_frag_unclone_keep(target) } != 0 {
            return 0;
        }

        loop {
            // SAFETY: Both heads are private after uncloning.
            let source_info = unsafe { shinfo_mut(source) };
            // SAFETY: The target is private and no other pointer aliases it.
            let target_info = unsafe { shinfo_mut(target) };
            // SAFETY: Current counts come from the private shared info.
            let source_count = unsafe { (*source_info).nr_frags as usize };
            if todo <= 0 || from >= source_count {
                break;
            }
            if to == MAX_SKB_FRAGS {
                return 0;
            }
            if reach(Stage::ShiftTransferLoop) {
                // The loop has no allocator or external failure boundary.
            }
            // SAFETY: `from` is below the private source count.
            let source_size = unsafe { (*source_info).frags[from].len as c_int };
            if todo >= source_size {
                if reach(Stage::ShiftFullFrag) {
                    // Ownership is transferred without a reference change.
                }
                // SAFETY: Both fragment indices are valid.
                unsafe { copy_frag(target_info, to, source_info, from) };
                todo -= source_size;
                from += 1;
                to += 1;
            } else {
                if reach(Stage::ShiftPartialFrag) {
                    // A new reference protects the split destination extent.
                }
                // SAFETY: The source fragment remains live.
                unsafe { bindings::rust_helper_skb_clone_frag_ref_index(source, from as c_int) };
                // SAFETY: Both fragment indices are valid.
                unsafe {
                    copy_frag(target_info, to, source_info, from);
                    (*target_info).frags[to].len = todo as u32;
                    (*source_info).frags[from].offset =
                        (*source_info).frags[from].offset.wrapping_add(todo as u32);
                    (*source_info).frags[from].len =
                        (*source_info).frags[from].len.wrapping_sub(todo as u32);
                }
                todo = 0;
                to += 1;
                break;
            }
        }

        if reach(Stage::ShiftTargetPublish) {
            // The target count is committed below.
        }
        // SAFETY: The target head is private and `to` is within its array.
        unsafe { (*shinfo_mut(target)).nr_frags = to as u8 };

        if merge >= 0 {
            if reach(Stage::ShiftMerge) {
                // Merge metadata and the obsolete first fragment reference
                // are committed together below.
            }
            // SAFETY: Both heads are private and the indices are valid.
            unsafe {
                let source_info = shinfo_mut(source);
                let target_info = shinfo_mut(target);
                (*target_info).frags[merge as usize].len = (*target_info).frags[merge as usize]
                    .len
                    .wrapping_add((*source_info).frags[0].len);
                bindings::rust_helper_skb_clone_frag_unref_pointer(
                    (*source_info).frags.as_mut_ptr(),
                    Skb::pp_recycle_raw(source) != 0,
                );
            }
        }

        if reach(Stage::ShiftCompact) {
            // Compaction publishes no external ownership.
        }
        // SAFETY: Both heads are private and source compaction is in-place.
        unsafe {
            let source_info = shinfo_mut(source);
            let count = (*source_info).nr_frags as usize;
            let mut destination = 0usize;
            while from < count {
                copy_frag(source_info, destination, source_info, from);
                from += 1;
                destination += 1;
            }
            (*source_info).nr_frags = destination as u8;
        }
        if reach(Stage::ShiftInvariant) {
            // The invariant below applies to the compacted source.
        }
        // SAFETY: The source head is private after uncloning.
        if unsafe { todo > 0 && (*shinfo(source)).nr_frags == 0 } {
            // SAFETY: Preserve the original state invariant.
            unsafe { bindings::BUG() };
        }
    }

    if reach(Stage::ShiftChecksum) {
        // Checksum publication occurs below.
    }
    // SAFETY: Both heads remain live.
    unsafe {
        bindings::rust_helper_skb_clone_frag_set_ip_summed(target, CHECKSUM_PARTIAL);
        bindings::rust_helper_skb_clone_frag_set_ip_summed(source, CHECKSUM_PARTIAL);
    }
    if reach(Stage::ShiftSharedFlags) {
        // Shared-fragment propagation occurs below.
    }
    // SAFETY: Both shared-info objects remain live.
    unsafe {
        (*shinfo_mut(target)).flags |= (*shinfo(source)).flags & SKBFL_SHARED_FRAG;
    }
    if reach(Stage::ShiftLengths) {
        // Length publication occurs below.
    }
    // SAFETY: The helper retains the original length accounting.
    unsafe {
        bindings::rust_helper_skb_clone_frag_len_add(source, -shiftlen);
        bindings::rust_helper_skb_clone_frag_len_add(target, shiftlen);
    }
    let _ = reach(Stage::ShiftPublish);
    shiftlen
}

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_clone_fragment_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
/// Arms the next native failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage. The caller must
/// serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_clone_fragment_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
/// Returns one native stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_clone_fragment_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST)]
/// Returns the native injected-failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_clone_fragment_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
