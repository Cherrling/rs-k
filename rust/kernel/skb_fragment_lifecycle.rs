// SPDX-License-Identifier: GPL-2.0

//! Native skb fragment lifecycle and page-pool copy policy.
//!
//! Rust defines RX fragment coalescing, socket page-fragment refill,
//! page-fragment append, paged skb allocation, page-pool copy-on-write, and
//! XDP copy-on-write admission. C retains shared layouts, allocation, page
//! references, page-pool recycling, copies, DMA, and hardware boundaries.

use crate::bindings;
use core::{
    cmp::min,
    ffi::{c_int, c_uint},
    ptr,
};
use macros::export;

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Gfp = bindings::gfp_t;
type Page = bindings::page;
type PageFrag = bindings::page_frag;
type Pool = bindings::page_pool;
type Prog = bindings::bpf_prog;
type Skb = bindings::sk_buff;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOBUFS: c_int = -(bindings::ENOBUFS as c_int);
const EMSGSIZE: c_int = -(bindings::EMSGSIZE as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    CoalesceEntry = 0,
    CoalesceWarn,
    CoalesceFrag,
    CoalesceLengths,
    CoalescePublish,
    RefillEntry,
    RefillExisting,
    RefillReset,
    RefillHighDecision,
    RefillHighAlloc,
    RefillHighSuccess,
    RefillZeroAlloc,
    RefillZeroSuccess,
    AppendEntry,
    AppendCoalesce,
    AppendDowngrade,
    AppendGetPage,
    AppendFill,
    AppendPublish,
    AppendLimit,
    AllocEntry,
    AllocValidate,
    AllocSkb,
    AllocHighTrial,
    AllocHighFailure,
    AllocZero,
    AllocFill,
    AllocPublish,
    CowEntry,
    CowValidate,
    CowHeadAlloc,
    CowBuildSkb,
    CowReserve,
    CowCopyHeader,
    CowCopyLinear,
    CowHeaders,
    CowFragDecision,
    CowFragAlloc,
    CowFragAdd,
    CowFragCopy,
    CowPublish,
    XdpEntry,
    XdpCapability,
    XdpReject,
    XdpDispatch,
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::XdpDispatch as usize + 1;

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
static FORCE_HIGH_ORDER_FAILURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
static FORCE_XDP_FRAGS: AtomicBool = AtomicBool::new(false);

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn force_high_order_failure() -> bool {
    FORCE_HIGH_ORDER_FAILURE.load(Ordering::Relaxed)
}

#[cfg(not(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn force_high_order_failure() -> bool {
    false
}

#[inline]
fn xdp_has_frags(prog: *const Prog) -> bool {
    #[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
    if FORCE_XDP_FRAGS.load(Ordering::Relaxed) {
        return true;
    }

    if prog.is_null() {
        return false;
    }

    // SAFETY: A non-null program satisfies the BPF program contract.
    unsafe { bindings::rust_helper_skb_fragment_xdp_has_frags(prog) }
}

/// Increases an existing RX fragment and its skb accounting.
///
/// # Safety
///
/// `skb` must be live, writable, and own fragment index `i`.
#[export]
unsafe extern "C" fn skb_coalesce_rx_frag(skb: *mut Skb, i: c_int, size: c_int, truesize: c_uint) {
    let _ = reach(Stage::CoalesceEntry);
    let _ = reach(Stage::CoalesceWarn);
    if size as u32 > truesize {
        // SAFETY: The helper reports the original invalid accounting.
        unsafe { bindings::rust_helper_skb_fragment_check_size(size, truesize) };
    }
    if reach(Stage::CoalesceFrag) {
        return;
    }

    // SAFETY: The caller owns the selected fragment slot.
    unsafe { bindings::rust_helper_skb_fragment_size_add(skb, i, size) };
    let _ = reach(Stage::CoalesceLengths);
    // SAFETY: The caller supplies an exclusively writable live skb.
    unsafe {
        (*skb).len = (*skb).len.wrapping_add(size as u32);
        (*skb).data_len = (*skb).data_len.wrapping_add(size as u32);
        (*skb).truesize = (*skb).truesize.wrapping_add(truesize);
    }
    let _ = reach(Stage::CoalescePublish);
}

/// Refills a socket page-fragment descriptor.
///
/// # Safety
///
/// `pfrag` must be live and writable. The caller must serialize all users of
/// the descriptor.
#[export]
unsafe extern "C" fn skb_page_frag_refill(sz: c_uint, pfrag: *mut PageFrag, gfp: Gfp) -> bool {
    let _ = reach(Stage::RefillEntry);

    // SAFETY: The caller owns and serializes the page-fragment descriptor.
    let page = unsafe { bindings::rust_helper_skb_fragment_pfrag_page(pfrag) };
    if !page.is_null() {
        let _ = reach(Stage::RefillExisting);
        // SAFETY: The descriptor owns a live page.
        if unsafe { bindings::rust_helper_skb_fragment_page_ref_count(page) } == 1 {
            let _ = reach(Stage::RefillReset);
            // SAFETY: The caller owns and serializes the descriptor.
            unsafe { bindings::rust_helper_skb_fragment_pfrag_set_offset(pfrag, 0) };
            return true;
        }

        // SAFETY: The descriptor owns a live page.
        let offset = unsafe { bindings::rust_helper_skb_fragment_pfrag_offset(pfrag) };
        // SAFETY: The descriptor owns a live page.
        let size = unsafe { bindings::rust_helper_skb_fragment_pfrag_size(pfrag) };
        if offset.wrapping_add(sz) <= size {
            return true;
        }

        // SAFETY: The descriptor transfers its old page reference here.
        unsafe { bindings::rust_helper_skb_fragment_put_page(page) };
    }

    // SAFETY: The caller owns and serializes the descriptor.
    unsafe { bindings::rust_helper_skb_fragment_pfrag_set_offset(pfrag, 0) };

    // SAFETY: The helper returns the build-time page order.
    let order = unsafe { bindings::rust_helper_skb_fragment_page_order() };
    let mut new_page = ptr::null_mut();
    if order != 0 {
        let _ = reach(Stage::RefillHighDecision);
        // SAFETY: The helper returns the static-key state.
        if !unsafe { bindings::rust_helper_skb_fragment_high_order_disabled() }
            && !force_high_order_failure()
        {
            // SAFETY: The helper returns the pressure-safe allocation flags.
            let allocation_gfp = unsafe { bindings::rust_helper_skb_fragment_refill_gfp(gfp) };
            let injected = reach(Stage::RefillHighAlloc);
            if !injected {
                // SAFETY: The allocation uses the original page allocator
                // contract and the selected high order.
                new_page = unsafe {
                    bindings::rust_helper_skb_fragment_refill_pages(allocation_gfp, order)
                };
            }
        }

        if !new_page.is_null() {
            let _ = reach(Stage::RefillHighSuccess);
            // SAFETY: The descriptor exclusively owns both fields.
            unsafe {
                bindings::rust_helper_skb_fragment_pfrag_set_page(pfrag, new_page);
                bindings::rust_helper_skb_fragment_pfrag_set_size(
                    pfrag,
                    bindings::PAGE_SIZE.wrapping_shl(order) as c_uint,
                );
            }
            return true;
        }
    }

    let injected = reach(Stage::RefillZeroAlloc);
    if !injected {
        // SAFETY: The order-zero allocation uses the caller flags.
        new_page = unsafe { bindings::rust_helper_skb_fragment_refill_page(gfp) };
    }
    if new_page.is_null() {
        return false;
    }

    let _ = reach(Stage::RefillZeroSuccess);
    // SAFETY: The descriptor exclusively owns both fields.
    unsafe {
        bindings::rust_helper_skb_fragment_pfrag_set_page(pfrag, new_page);
        bindings::rust_helper_skb_fragment_pfrag_set_size(pfrag, bindings::PAGE_SIZE as c_uint);
    }
    true
}

/// Appends a page extent or coalesces it with the final fragment.
///
/// # Safety
///
/// `skb` must be live and writable. `page` must be live and the caller must
/// permit a new fragment reference.
#[export]
unsafe extern "C" fn skb_append_pagefrags(
    skb: *mut Skb,
    page: *mut Page,
    offset: c_int,
    size: usize,
    max_frags: usize,
) -> c_int {
    let _ = reach(Stage::AppendEntry);
    // SAFETY: The caller supplies a live skb.
    let index = unsafe { bindings::rust_helper_skb_fragment_nr_frags(skb) };

    // SAFETY: The caller supplies a live skb and page.
    if unsafe { bindings::rust_helper_skb_fragment_can_coalesce(skb, index, page, offset) } {
        if !reach(Stage::AppendCoalesce) {
            // SAFETY: The previous fragment already owns the page extent.
            unsafe { bindings::rust_helper_skb_fragment_size_add(skb, index - 1, size as c_int) };
        }
        let _ = reach(Stage::AppendPublish);
        return 0;
    }

    if (index as usize) < max_frags {
        if !reach(Stage::AppendDowngrade) {
            // SAFETY: The caller supplies a live writable skb.
            unsafe { bindings::rust_helper_skb_fragment_downgrade(skb) };
        }
        if reach(Stage::AppendGetPage) {
            return ENOMEM;
        }

        // SAFETY: The new fragment consumes the acquired page reference.
        unsafe { bindings::rust_helper_skb_fragment_get_page(page) };
        if reach(Stage::AppendFill) {
            // SAFETY: The failed publication releases the acquired reference.
            unsafe { bindings::rust_helper_skb_fragment_put_page(page) };
            return ENOMEM;
        }

        // SAFETY: The caller owns fragment slot `index`.
        unsafe { bindings::rust_helper_skb_fragment_fill(skb, index, page, offset, size as c_int) };
        let _ = reach(Stage::AppendPublish);
        return 0;
    }

    let _ = reach(Stage::AppendLimit);
    EMSGSIZE
}

/// Allocates a linear skb head and a bounded set of paged fragments.
///
/// # Safety
///
/// `errcode` must be writable. The returned skb must be released by a normal
/// skb release path.
#[export]
unsafe extern "C" fn alloc_skb_with_frags(
    header_len: usize,
    mut data_len: usize,
    mut order: c_int,
    errcode: *mut c_int,
    gfp_mask: Gfp,
) -> *mut Skb {
    let _ = reach(Stage::AllocEntry);
    // SAFETY: The caller supplies a writable error result.
    unsafe {
        *errcode = EMSGSIZE;
    }

    // SAFETY: The helper returns the build-time fragment limit.
    let max_frags = unsafe { bindings::rust_helper_skb_fragment_max_frags() } as usize;
    // SAFETY: The caller supplies the current allocation order.
    let maximum = unsafe { bindings::rust_helper_skb_fragment_max_data(order) };
    if data_len > maximum {
        let _ = reach(Stage::AllocValidate);
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a writable error result.
    unsafe {
        *errcode = ENOBUFS;
    }
    if reach(Stage::AllocSkb) {
        return ptr::null_mut();
    }

    // SAFETY: The allocation uses the caller header length and flags.
    let skb = unsafe { bindings::rust_helper_skb_fragment_alloc_skb(header_len, gfp_mask) };
    if skb.is_null() {
        return ptr::null_mut();
    }

    let mut nr_frags = 0usize;
    while data_len != 0 {
        if nr_frags == max_frags {
            // SAFETY: The private skb allocation failed publication.
            unsafe { bindings::rust_helper_skb_fragment_kfree_skb(skb) };
            return ptr::null_mut();
        }

        loop {
            if order == 0 {
                break;
            }
            // SAFETY: The helper evaluates the current order.
            let aligned = unsafe { bindings::rust_helper_skb_fragment_page_align(data_len) };
            // SAFETY: The helper evaluates the current order.
            let order_size = unsafe { bindings::rust_helper_skb_fragment_order_size(order) };
            if aligned >= order_size {
                break;
            }
            order -= 1;
        }

        let page;
        if order != 0 {
            if reach(Stage::AllocHighTrial) || force_high_order_failure() {
                let _ = reach(Stage::AllocHighFailure);
                order -= 1;
                continue;
            }

            // SAFETY: The helper returns the pressure-safe high-order flags.
            let high_gfp = unsafe { bindings::rust_helper_skb_fragment_high_order_gfp(gfp_mask) };
            // SAFETY: The allocation uses a non-negative order.
            page = unsafe {
                bindings::rust_helper_skb_fragment_alloc_pages(high_gfp, order as c_uint)
            };
            if page.is_null() {
                let _ = reach(Stage::AllocHighFailure);
                order -= 1;
                continue;
            }
        } else {
            let injected = reach(Stage::AllocZero);
            if injected {
                // SAFETY: The private skb allocation failed publication.
                unsafe { bindings::rust_helper_skb_fragment_kfree_skb(skb) };
                return ptr::null_mut();
            }
            // SAFETY: The allocation uses the caller flags and order zero.
            page = unsafe { bindings::rust_helper_skb_fragment_alloc_page(gfp_mask) };
            if page.is_null() {
                // SAFETY: The private skb allocation failed publication.
                unsafe { bindings::rust_helper_skb_fragment_kfree_skb(skb) };
                return ptr::null_mut();
            }
        }

        // SAFETY: The helper evaluates the selected allocation order.
        let order_size = unsafe { bindings::rust_helper_skb_fragment_order_size(order) };
        let chunk = min(data_len, order_size);
        if reach(Stage::AllocFill) {
            // SAFETY: The failed fragment publication releases the page.
            unsafe { bindings::rust_helper_skb_fragment_put_page(page) };
            // SAFETY: The private skb allocation failed publication.
            unsafe { bindings::rust_helper_skb_fragment_kfree_skb(skb) };
            return ptr::null_mut();
        }

        // SAFETY: The fragment slot is below `MAX_SKB_FRAGS`.
        unsafe {
            bindings::rust_helper_skb_fragment_fill(
                skb,
                nr_frags as c_int,
                page,
                0,
                chunk as c_int,
            );
        }
        nr_frags += 1;
        // SAFETY: The skb exclusively owns the new fragment charge.
        unsafe { bindings::rust_helper_skb_fragment_truesize_add(skb, order_size) };
        data_len -= chunk;
        let _ = reach(Stage::AllocPublish);
    }

    skb
}

/// Executes the page-pool copy-on-write path.
///
/// # Safety
///
/// `pool` must be live. `pskb` must point to a live skb pointer owned by the
/// caller. The caller must serialize all uses of the source skb.
#[cfg(CONFIG_PAGE_POOL)]
unsafe fn cow_supported(pool: *mut Pool, pskb: *mut *mut Skb, headroom: c_uint) -> c_int {
    let _ = reach(Stage::CowEntry);
    // SAFETY: The caller supplies a live skb pointer.
    let skb = unsafe { *pskb };
    // SAFETY: The caller supplies a live skb.
    let skb_len = unsafe { (*skb).len };

    // SAFETY: The helpers return build-time layout constants.
    let max_head = unsafe { bindings::rust_helper_skb_fragment_max_head(headroom) };
    // SAFETY: The helper returns the build-time fragment limit.
    let max_frags = unsafe { bindings::rust_helper_skb_fragment_max_frags() };
    let page_size = bindings::PAGE_SIZE as c_uint;
    let maximum = max_head.wrapping_add(max_frags.wrapping_mul(page_size));
    if skb_len > maximum {
        let _ = reach(Stage::CowValidate);
        return ENOMEM;
    }

    let size = min(skb_len, max_head);
    // SAFETY: The helper returns the aligned head allocation size.
    let aligned = unsafe { bindings::rust_helper_skb_fragment_head_align(size) };
    let mut truesize = aligned.wrapping_add(headroom);
    if reach(Stage::CowHeadAlloc) {
        return ENOMEM;
    }

    // SAFETY: The page-pool allocation uses the caller-owned pool.
    let data =
        unsafe { bindings::rust_helper_skb_fragment_page_pool_alloc_va(pool, &mut truesize) };
    if data.is_null() {
        return ENOMEM;
    }

    if reach(Stage::CowBuildSkb) {
        // SAFETY: The unpublished page-pool head returns to its pool.
        unsafe {
            bindings::rust_helper_skb_fragment_page_pool_free_va(pool, data);
        }
        return ENOMEM;
    }

    // SAFETY: The page-pool head and size form a complete skb allocation.
    let nskb = unsafe { bindings::rust_helper_skb_fragment_build_pool_skb(data, truesize) };
    if nskb.is_null() {
        // SAFETY: The unpublished page-pool head returns to its pool.
        unsafe {
            bindings::rust_helper_skb_fragment_page_pool_free_va(pool, data);
        }
        return ENOMEM;
    }

    if reach(Stage::CowReserve) {
        // SAFETY: The new skb owns the complete page-pool allocation.
        unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
        return ENOMEM;
    }
    // SAFETY: The new skb owns the complete page-pool allocation.
    unsafe { bindings::rust_helper_skb_fragment_reserve(nskb, headroom) };

    if reach(Stage::CowCopyHeader) {
        // SAFETY: The new skb owns the complete page-pool allocation.
        unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
        return ENOMEM;
    }
    // SAFETY: Both skbs are live and have distinct storage.
    unsafe {
        bindings::rust_helper_skb_fragment_copy_header(nskb, skb);
        bindings::rust_helper_skb_fragment_mark_recycle(nskb);
    }

    if reach(Stage::CowCopyLinear) {
        // SAFETY: The new skb owns the complete page-pool allocation.
        unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
        return ENOMEM;
    }
    // SAFETY: The destination has at least `size` writable bytes.
    let err =
        unsafe { bindings::rust_helper_skb_fragment_copy_bits(skb, 0, (*nskb).data.cast(), size) };
    if err != 0 {
        // SAFETY: The new skb owns the complete page-pool allocation.
        unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
        return err;
    }
    // SAFETY: The copied linear extent is now valid.
    unsafe { bindings::rust_helper_skb_fragment_put(nskb, size) };

    // SAFETY: Both skbs are live.
    let new_headroom = unsafe { bindings::rust_helper_skb_fragment_headroom(nskb) };
    // SAFETY: The source skb is live.
    let old_headroom = unsafe { bindings::rust_helper_skb_fragment_headroom(skb) };
    let head_offset = new_headroom.wrapping_sub(old_headroom);
    // SAFETY: The new skb owns all private header offsets.
    unsafe { bindings::rust_helper_skb_fragment_headers_update(nskb, head_offset) };
    let _ = reach(Stage::CowHeaders);

    let mut off = size;
    let mut len = skb_len.wrapping_sub(off);
    let mut index = 0;
    let _ = reach(Stage::CowFragDecision);
    while index < max_frags && off < skb_len {
        let frag_size = min(len, page_size);
        let mut page_offset = 0;
        let mut frag_truesize = frag_size;
        if reach(Stage::CowFragAlloc) {
            // SAFETY: The new skb owns all published allocations.
            unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
            return ENOMEM;
        }

        // SAFETY: The page-pool allocation uses the caller-owned pool.
        let page = unsafe {
            bindings::rust_helper_skb_fragment_page_pool_alloc(
                pool,
                &mut page_offset,
                &mut frag_truesize,
            )
        };
        if page.is_null() {
            // SAFETY: The new skb owns all published allocations.
            unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
            return ENOMEM;
        }

        // SAFETY: The page-pool allocation is published in the next slot.
        unsafe {
            bindings::rust_helper_skb_fragment_add_rx_frag(
                nskb,
                index as c_int,
                page,
                page_offset as c_int,
                frag_size as c_int,
                frag_truesize,
            );
        }
        if reach(Stage::CowFragAdd) {
            // SAFETY: The new skb owns all published allocations.
            unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
            return ENOMEM;
        }

        if reach(Stage::CowFragCopy) {
            // SAFETY: The new skb owns all published allocations.
            unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
            return ENOMEM;
        }
        // SAFETY: The allocated page-pool extent is writable.
        let destination = unsafe {
            bindings::rust_helper_skb_fragment_page_address(page)
                .cast::<u8>()
                .add(page_offset as usize)
        };
        // SAFETY: The source extent and destination extent have `frag_size`.
        let err = unsafe {
            bindings::rust_helper_skb_fragment_copy_bits(skb, off, destination.cast(), frag_size)
        };
        if err != 0 {
            // SAFETY: The new skb owns all published allocations.
            unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
            return err;
        }

        index += 1;
        off = off.wrapping_add(frag_size);
        len = len.wrapping_sub(frag_size);
    }

    if reach(Stage::CowPublish) {
        // SAFETY: The new skb owns all published allocations.
        unsafe { bindings::rust_helper_skb_fragment_consume_skb(nskb) };
        return ENOMEM;
    }

    // SAFETY: The original skb transfers its caller-owned reference.
    unsafe { bindings::rust_helper_skb_fragment_consume_skb(skb) };
    // SAFETY: The caller supplied a writable skb pointer.
    unsafe {
        *pskb = nskb;
    }
    0
}

/// Returns the unsupported error when page pools are disabled.
///
/// # Safety
///
/// The input pointers are not accessed.
#[cfg(not(CONFIG_PAGE_POOL))]
unsafe fn cow_supported(_pool: *mut Pool, _pskb: *mut *mut Skb, _headroom: c_uint) -> c_int {
    EOPNOTSUPP
}

/// Copies an skb into page-pool backed storage.
///
/// # Safety
///
/// `pool` must be live when page pools are enabled. `pskb` must point to a
/// live skb pointer owned by the caller.
#[export]
unsafe extern "C" fn skb_pp_cow_data(
    pool: *mut Pool,
    pskb: *mut *mut Skb,
    headroom: c_uint,
) -> c_int {
    // SAFETY: The caller supplies the page-pool and skb contracts.
    unsafe { cow_supported(pool, pskb, headroom) }
}

/// Copies an XDP-capable skb into page-pool backed storage.
///
/// # Safety
///
/// `pool` must be live when page pools are enabled. `pskb` must point to a
/// live skb pointer owned by the caller. `prog` must identify a live BPF
/// program.
#[export]
unsafe extern "C" fn skb_cow_data_for_xdp(
    pool: *mut Pool,
    pskb: *mut *mut Skb,
    prog: *const Prog,
) -> c_int {
    let _ = reach(Stage::XdpEntry);
    let has_frags = xdp_has_frags(prog);
    if reach(Stage::XdpCapability) {
        return EINVAL;
    }
    if !has_frags {
        let _ = reach(Stage::XdpReject);
        return EINVAL;
    }

    if !cfg!(CONFIG_PAGE_POOL) {
        return EOPNOTSUPP;
    }
    if reach(Stage::XdpDispatch) {
        return ENOMEM;
    }

    // SAFETY: The capability check opened the page-pool path and the caller
    // supplied its contracts.
    unsafe {
        skb_pp_cow_data(
            pool,
            pskb,
            // SAFETY: The helper returns the build-time XDP headroom.
            bindings::rust_helper_skb_fragment_xdp_headroom(),
        )
    }
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    FORCE_HIGH_ORDER_FAILURE.store(false, Ordering::Relaxed);
    FORCE_XDP_FRAGS.store(false, Ordering::Relaxed);
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Arms the next native failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native stage. The caller must serialize with
/// other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Forces high-order allocation to fail in the current test.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_force_high_order_failure() {
    FORCE_HIGH_ORDER_FAILURE.store(true, Ordering::Release);
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Forces the XDP capability check to succeed in the current test.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_force_xdp_frags() {
    FORCE_XDP_FRAGS.store(true, Ordering::Release);
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Returns one native stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST)]
/// Returns the native injected-failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_skb_fragment_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
