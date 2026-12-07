// SPDX-License-Identifier: GPL-2.0-only

//! Native vmalloc address-space state.
//!
//! Rust directly defines free-space search, alignment admission, fit
//! classification, the allocation-search entry, busy-area lookup and removal,
//! immediate free-space publication, and lazy release publication. C retains
//! vmap layouts, rb-tree and list primitives, node locks, allocator caches,
//! KASAN, workqueues, CPU topology, tracing, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::ptr;
use macros::export;

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Area = bindings::vmap_area;
type Root = bindings::rb_root;

const PAGE_SHIFT: c_uint = bindings::PAGE_SHIFT;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    AllocEntry = bindings::RUST_VMALLOC_SPACE_STAGE_ALLOC_ENTRY,
    AllocSearch = bindings::RUST_VMALLOC_SPACE_STAGE_ALLOC_SEARCH,
    AllocMiss = bindings::RUST_VMALLOC_SPACE_STAGE_ALLOC_MISS,
    AllocClip = bindings::RUST_VMALLOC_SPACE_STAGE_ALLOC_CLIP,
    FindEntry = bindings::RUST_VMALLOC_SPACE_STAGE_FIND_ENTRY,
    FindNode = bindings::RUST_VMALLOC_SPACE_STAGE_FIND_NODE,
    FindHit = bindings::RUST_VMALLOC_SPACE_STAGE_FIND_HIT,
    FindMiss = bindings::RUST_VMALLOC_SPACE_STAGE_FIND_MISS,
    UnlinkEntry = bindings::RUST_VMALLOC_SPACE_STAGE_UNLINK_ENTRY,
    UnlinkHit = bindings::RUST_VMALLOC_SPACE_STAGE_UNLINK_HIT,
    UnlinkMiss = bindings::RUST_VMALLOC_SPACE_STAGE_UNLINK_MISS,
    FreeBusy = bindings::RUST_VMALLOC_SPACE_STAGE_FREE_BUSY,
    FreeMerge = bindings::RUST_VMALLOC_SPACE_STAGE_FREE_MERGE,
    LazyEntry = bindings::RUST_VMALLOC_SPACE_STAGE_LAZY_ENTRY,
    LazyQueue = bindings::RUST_VMALLOC_SPACE_STAGE_LAZY_QUEUE,
    LazySchedule = bindings::RUST_VMALLOC_SPACE_STAGE_LAZY_SCHEDULE,
    LazySkip = bindings::RUST_VMALLOC_SPACE_STAGE_LAZY_SKIP,
    Done = bindings::RUST_VMALLOC_SPACE_STAGE_DONE,
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_VMALLOC_SPACE_STAGE_COUNT as usize;
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
const NO_LAZY_MAX_OVERRIDE: usize = usize::MAX;
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static LAZY_MAX_OVERRIDE: AtomicUsize = AtomicUsize::new(NO_LAZY_MAX_OVERRIDE);
#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
static LAZY_MAX_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn error_ptr(error: c_int) -> c_ulong {
    error.wrapping_neg() as c_ulong
}

#[inline]
/// Returns the byte length of one live vmap area.
///
/// # Safety
///
/// `area` must identify a live vmap area.
unsafe fn area_size(area: *mut Area) -> c_ulong {
    // SAFETY: The caller supplies a live vmap area.
    unsafe { (*area).va_end.wrapping_sub((*area).va_start) }
}

/// Tests whether one free area satisfies the requested size, alignment, and
/// lower address bound.
///
/// # Safety
///
/// `va` must remain live for this call, and `align` must have the allocation
/// contract accepted by the vmap allocator.
#[export]
unsafe extern "C" fn is_within_this_va(
    va: *mut Area,
    size: c_ulong,
    align: c_ulong,
    vstart: c_ulong,
) -> bool {
    if va.is_null() {
        return false;
    }

    // SAFETY: The caller supplied a live free area.
    let base = if unsafe { (*va).va_start } > vstart {
        // SAFETY: The caller supplied a live free area.
        unsafe { (*va).va_start }
    } else {
        vstart
    };
    let mask = align.wrapping_sub(1);
    let start = base.wrapping_add(mask) & !mask;
    let end = start.wrapping_add(size);
    if end < start || start < vstart {
        return false;
    }

    // SAFETY: The caller supplied a live free area.
    end <= unsafe { (*va).va_end }
}

/// Finds the lowest-address free area that fits the request.
///
/// # Safety
///
/// `root` must remain locked and contain live augmented free-area nodes.
#[export]
unsafe extern "C" fn find_vmap_lowest_match(
    root: *mut Root,
    size: c_ulong,
    align: c_ulong,
    mut vstart: c_ulong,
    adjust_search_size: bool,
) -> *mut Area {
    if root.is_null() {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live, locked free-area tree.
    let mut node = unsafe { (*root).rb_node };
    let mut length = size;
    if adjust_search_size {
        length = size.wrapping_add(align).wrapping_sub(1);
    }

    'outer: while !node.is_null() {
        // SAFETY: The tree keeps every visited node live under its lock.
        let area = unsafe { bindings::rust_helper_vmalloc_space_va_from_node(node) };
        if area.is_null() {
            return ptr::null_mut();
        }

        // SAFETY: The node belongs to the live augmented free tree.
        let left_max = unsafe { bindings::rust_helper_vmalloc_space_left_max(node) };
        // SAFETY: The caller supplies a live free area.
        if left_max >= length && vstart < unsafe { (*area).va_start } {
            // SAFETY: The caller holds the tree lock.
            node = unsafe { (*node).rb_left };
            continue;
        }

        // SAFETY: The area belongs to the live, locked tree.
        if unsafe { is_within_this_va(area, size, align, vstart) } {
            return area;
        }

        // SAFETY: The node belongs to the live augmented free tree.
        let right_max = unsafe { bindings::rust_helper_vmalloc_space_right_max(node) };
        if right_max >= length {
            // SAFETY: The caller holds the tree lock.
            node = unsafe { (*node).rb_right };
            continue;
        }

        loop {
            // SAFETY: The parent query only follows the live tree.
            node = unsafe { bindings::rust_helper_vmalloc_space_parent(node) };
            if node.is_null() {
                break 'outer;
            }

            // SAFETY: The tree keeps the parent node live under its lock.
            let parent_area = unsafe { bindings::rust_helper_vmalloc_space_va_from_node(node) };
            if parent_area.is_null() {
                break 'outer;
            }

            // SAFETY: The parent belongs to the live, locked tree.
            if unsafe { is_within_this_va(parent_area, size, align, vstart) } {
                return parent_area;
            }

            // SAFETY: The node belongs to the live augmented free tree.
            let right_max = unsafe { bindings::rust_helper_vmalloc_space_right_max(node) };
            // SAFETY: The parent belongs to the live, locked tree.
            if right_max >= length && vstart <= unsafe { (*parent_area).va_start } {
                // SAFETY: The parent belongs to the live, locked tree.
                vstart = unsafe { (*parent_area).va_start }.wrapping_add(1);
                // SAFETY: The caller holds the tree lock.
                node = unsafe { (*node).rb_right };
                continue 'outer;
            }
        }
    }

    ptr::null_mut()
}

/// Classifies how an allocated request fits within one free area.
///
/// # Safety
///
/// `va` must remain live for this call.
#[export]
unsafe extern "C" fn classify_va_fit_type(va: *mut Area, start: c_ulong, size: c_ulong) -> c_int {
    if va.is_null() {
        return 0;
    }

    let end = start.wrapping_add(size);
    // SAFETY: The caller supplied a live free area.
    if start < unsafe { (*va).va_start } || end > unsafe { (*va).va_end } {
        return 0;
    }

    // SAFETY: The caller supplied a live free area.
    if start == unsafe { (*va).va_start } {
        // SAFETY: The caller supplied a live free area.
        if end == unsafe { (*va).va_end } {
            1
        } else {
            2
        }
    // SAFETY: The caller supplied a live free area.
    } else if end == unsafe { (*va).va_end } {
        3
    } else {
        4
    }
}

/// Selects a virtual address from the retained free-space tree.
///
/// # Safety
///
/// The free tree and address-sorted list must remain locked and live.
#[export]
unsafe extern "C" fn __alloc_vmap_area(
    root: *mut Root,
    head: *mut bindings::list_head,
    size: c_ulong,
    align: c_ulong,
    vstart: c_ulong,
    vend: c_ulong,
) -> c_ulong {
    record(Stage::AllocEntry);
    if root.is_null() || head.is_null() {
        record(Stage::AllocMiss);
        record(Stage::Done);
        return error_ptr(bindings::ENOENT as c_int);
    }

    let adjust = align > bindings::PAGE_SIZE && vend.wrapping_sub(vstart) != size;
    record(Stage::AllocSearch);
    let area = if injected_failure(Stage::AllocSearch) {
        ptr::null_mut()
    } else {
        // SAFETY: The free tree and list are locked for this search.
        unsafe { find_vmap_lowest_match(root, size, align, vstart, adjust) }
    };
    if area.is_null() {
        record(Stage::AllocMiss);
        record(Stage::Done);
        return error_ptr(bindings::ENOENT as c_int);
    }

    record(Stage::AllocClip);
    // SAFETY: The selected free area and tree are live and locked.
    let addr = unsafe {
        bindings::rust_helper_vmalloc_space_va_alloc(area, root, head, size, align, vstart, vend)
    };

    // SAFETY: The helper preserves the C error-value encoding.
    if !unsafe { bindings::rust_helper_vmalloc_space_is_error_value(addr) } {
        // SAFETY: The tree and list remain live and locked after allocation.
        unsafe { bindings::rust_helper_vmalloc_space_debug_check(root, head, size, align, vstart) };
    }
    record(Stage::Done);
    addr
}

/// Looks up a live area through every vmap node that can contain the address.
///
/// # Safety
///
/// The returned area has the original unlocked-lookup lifetime contract.
#[export]
unsafe extern "C" fn find_vmap_area(addr: c_ulong) -> *mut Area {
    record(Stage::FindEntry);
    // SAFETY: This helper reads the initialization flag.
    if !unsafe { bindings::rust_helper_vmalloc_space_initialized() } {
        record(Stage::FindMiss);
        record(Stage::Done);
        return ptr::null_mut();
    }

    // SAFETY: The helper reads the configured vmap-node count.
    let count = unsafe { bindings::rust_helper_vmalloc_space_node_count() };
    if count == 0 {
        record(Stage::FindMiss);
        record(Stage::Done);
        return ptr::null_mut();
    }

    // SAFETY: The helper maps the address to a valid node id.
    let start = unsafe { bindings::rust_helper_vmalloc_space_addr_node_id(addr) };
    let mut node_id = start;
    loop {
        record(Stage::FindNode);
        // SAFETY: The helper locks one live node and preserves its lifetime.
        let area = unsafe { bindings::rust_helper_vmalloc_space_busy_scan(addr, node_id, false) };
        if !area.is_null() {
            record(Stage::FindHit);
            record(Stage::Done);
            return area;
        }

        node_id = node_id.wrapping_add(count).wrapping_sub(1) % count;
        if node_id == start {
            break;
        }
    }
    record(Stage::FindMiss);
    record(Stage::Done);
    ptr::null_mut()
}

/// Finds and unlinks a live area through all possible vmap nodes.
///
/// # Safety
///
/// `addr` must have the original vmap-area lookup and removal contract.
#[export]
unsafe extern "C" fn find_unlink_vmap_area(addr: c_ulong) -> *mut Area {
    record(Stage::UnlinkEntry);
    // SAFETY: The helper reads the configured vmap-node count.
    let count = unsafe { bindings::rust_helper_vmalloc_space_node_count() };
    if count == 0 {
        record(Stage::UnlinkMiss);
        record(Stage::Done);
        return ptr::null_mut();
    }

    // SAFETY: The helper maps the address to a valid node id.
    let start = unsafe { bindings::rust_helper_vmalloc_space_addr_node_id(addr) };
    let mut node_id = start;
    loop {
        // SAFETY: The helper locks one live node and unlinks a match.
        let area = unsafe { bindings::rust_helper_vmalloc_space_busy_scan(addr, node_id, true) };
        if !area.is_null() {
            record(Stage::UnlinkHit);
            record(Stage::Done);
            return area;
        }

        node_id = node_id.wrapping_add(count).wrapping_sub(1) % count;
        if node_id == start {
            break;
        }
    }
    record(Stage::UnlinkMiss);
    record(Stage::Done);
    ptr::null_mut()
}

/// Moves an unlinked busy area back to the immediate free-space tree.
///
/// # Safety
///
/// `va` must identify a live busy area.
#[export]
unsafe extern "C" fn free_vmap_area(va: *mut Area) {
    if va.is_null() {
        return;
    }

    record(Stage::FreeBusy);
    // SAFETY: The helper locks the owning busy node and unlinks this area.
    unsafe { bindings::rust_helper_vmalloc_space_busy_unlink(va) };
    record(Stage::FreeMerge);
    // SAFETY: The area is detached and can merge into the free tree.
    unsafe { bindings::rust_helper_vmalloc_space_free_merge(va) };
    record(Stage::Done);
}

/// Publishes an unmapped area through the lazy free-space path.
///
/// # Safety
///
/// `va` must be unmapped, unlinked, and detached from every address-sorted
/// list before this call.
#[export]
unsafe extern "C" fn free_vmap_area_noflush(va: *mut Area) {
    record(Stage::LazyEntry);
    if va.is_null() {
        return;
    }

    #[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
    let lazy_max = {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        let override_value = LAZY_MAX_OVERRIDE.load(Ordering::Acquire);
        if LAZY_MAX_TASK.load(Ordering::Acquire) == current
            && override_value != NO_LAZY_MAX_OVERRIDE
        {
            override_value as c_ulong
        } else {
            // SAFETY: The helper reads the current lazy-release threshold.
            unsafe { bindings::rust_helper_vmalloc_space_lazy_max_pages() }
        }
    };
    #[cfg(not(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST))]
    // SAFETY: The helper reads the current lazy-release threshold.
    let lazy_max = unsafe { bindings::rust_helper_vmalloc_space_lazy_max_pages() };
    // SAFETY: The caller supplies a live detached area.
    let start = unsafe { (*va).va_start };
    // SAFETY: The caller supplies a live detached area.
    let node_id = unsafe { bindings::rust_helper_vmalloc_space_decode_node_id((*va).flags) };

    // SAFETY: The helper emits the original warning for an attached area.
    if unsafe { bindings::rust_helper_vmalloc_space_warn_on_nonempty_list(va) } {
        record(Stage::LazySkip);
        record(Stage::Done);
        return;
    }

    // SAFETY: The caller supplies a live detached area.
    let pages = unsafe { area_size(va) } >> PAGE_SHIFT;
    // SAFETY: The helper performs the original atomic accounting update.
    let lazy = unsafe { bindings::rust_helper_vmalloc_space_lazy_add(pages) };
    // SAFETY: The helper validates the encoded node id.
    let target = if unsafe { bindings::rust_helper_vmalloc_space_node_id_valid(node_id) } {
        node_id
    } else {
        // SAFETY: The helper maps the area start to the fallback node.
        unsafe { bindings::rust_helper_vmalloc_space_addr_node_id(start) }
    };

    record(Stage::LazyQueue);
    // SAFETY: The helper locks the selected lazy node and inserts the area.
    unsafe { bindings::rust_helper_vmalloc_space_lazy_insert(va, target) };
    // SAFETY: The helper emits the original trace event.
    unsafe { bindings::rust_helper_vmalloc_space_trace_free(start, lazy, lazy_max) };

    if lazy > lazy_max {
        record(Stage::LazySchedule);
        // SAFETY: The helper queues the original global drain work.
        unsafe { bindings::rust_helper_vmalloc_space_schedule_drain() };
    }
    record(Stage::Done);
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vmalloc_space_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
    LAZY_MAX_OVERRIDE.store(NO_LAZY_MAX_OVERRIDE, Ordering::Relaxed);
    LAZY_MAX_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vmalloc_space_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vmalloc_space_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vmalloc_space_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vmalloc_space_state_test_set_lazy_max(lazy_max: c_ulong) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    LAZY_MAX_TASK.store(current, Ordering::Release);
    LAZY_MAX_OVERRIDE.store(lazy_max, Ordering::Release);
}
