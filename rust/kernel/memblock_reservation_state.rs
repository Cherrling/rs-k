// SPDX-License-Identifier: GPL-2.0-only

//! Native memblock reservation, release, and marking state.
//!
//! Rust owns reservation admission, free dispatch, reserved-range flag
//! selection, and post-boot release policy. C retains the memblock region
//! arrays, range splitting and merging, array growth, page-array conversion,
//! buddy release, kmemleak integration, logging, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong, c_void};
#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type PhysAddr = bindings::phys_addr_t;
type MemblockType = bindings::memblock_type;
type MemblockFlags = bindings::memblock_flags;

const ENOMEM: c_int = bindings::ENOMEM as c_int;
const MEMBLOCK_RSRV_NOINIT: MemblockFlags = bindings::memblock_flags_MEMBLOCK_RSRV_NOINIT;
const MEMBLOCK_RSRV_KERN: MemblockFlags = bindings::memblock_flags_MEMBLOCK_RSRV_KERN;

#[repr(u32)]
enum Stage {
    Reserve = 0,
    PhysFree = 1,
    Free = 2,
    MarkNoinit = 3,
    MarkKern = 4,
    RemoveRange = 5,
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 6;
#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
fn inject_index(index: u32) -> bool {
    if index as usize >= STAGE_COUNT {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(index, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST))]
fn inject_index(_index: u32) -> bool {
    false
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    inject_index(stage as u32)
}

fn should_remove_reserved(slab_available: bool, keep: bool) -> bool {
    !slab_available || keep
}

fn should_release_reserved(slab_available: bool) -> bool {
    slab_available
}

/// Adds one range to a live synthetic or production memblock type.
///
/// # Safety
///
/// `type_` must identify initialized memblock state with a writable region
/// array. The caller must satisfy the retained range-add overlap contract.
unsafe fn reserve_into(
    type_: *mut MemblockType,
    base: PhysAddr,
    size: PhysAddr,
    nid: c_int,
    flags: MemblockFlags,
) -> c_int {
    // SAFETY: The caller supplies one live memblock type and a valid range.
    unsafe { bindings::rust_helper_memblock_add_range(type_, base, size, nid, flags) }
}

/// Removes one range from a live synthetic or production memblock type.
///
/// # Safety
///
/// `type_` must identify initialized memblock state with a writable region
/// array. The caller must satisfy the retained range-remove contract.
unsafe fn remove_from(type_: *mut MemblockType, base: PhysAddr, size: PhysAddr) -> c_int {
    record(Stage::RemoveRange);
    // SAFETY: The caller supplies one live memblock type and a valid range.
    unsafe { bindings::rust_helper_memblock_remove_range(type_, base, size) }
}

/// Sets one reserved flag on a live synthetic or production memblock type.
///
/// # Safety
///
/// `type_` must identify initialized memblock state with a writable region
/// array. The caller must satisfy the retained flag-update contract.
unsafe fn mark_in(
    type_: *mut MemblockType,
    base: PhysAddr,
    size: PhysAddr,
    flag: MemblockFlags,
) -> c_int {
    // SAFETY: The caller supplies one live memblock type and a valid range.
    unsafe { bindings::rust_helper_memblock_set_reserved_flag(type_, base, size, flag) }
}

/// Reserves one physical range in the memblock reserved type.
#[cfg_attr(
    not(any(
        CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST,
        CONFIG_MEMORY_HOTPLUG,
        CONFIG_ARCH_KEEP_MEMBLOCK
    )),
    link_section = ".init.text"
)]
#[no_mangle]
extern "C" fn __memblock_reserve(
    base: PhysAddr,
    size: PhysAddr,
    nid: c_int,
    flags: MemblockFlags,
) -> c_int {
    record(Stage::Reserve);
    if inject_failure(Stage::Reserve) {
        return -ENOMEM;
    }

    // Preserve the original allocation caller in the memblock diagnostic.
    let caller = core::intrinsics::return_address() as c_ulong;
    // SAFETY: The log helper formats the supplied early-boot range.
    unsafe { bindings::rust_helper_memblock_reserve_log(base, size, nid, flags, caller) };
    // SAFETY: The reserved type is initialized during early boot.
    let type_ = unsafe { bindings::rust_helper_memblock_reserved_type() };
    // SAFETY: The helper returned the live reserved type.
    unsafe { reserve_into(type_, base, size, nid, flags) }
}

/// Frees one virtual boot-memory allocation.
///
/// # Safety
///
/// `ptr` must identify a memblock boot allocation, or be null.
#[cfg_attr(
    not(any(
        CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST,
        CONFIG_MEMORY_HOTPLUG,
        CONFIG_ARCH_KEEP_MEMBLOCK
    )),
    link_section = ".init.text"
)]
#[no_mangle]
unsafe extern "C" fn memblock_free(ptr: *mut c_void, size: usize) {
    record(Stage::Free);
    if inject_failure(Stage::Free) || ptr.is_null() {
        return;
    }

    // SAFETY: The caller supplies one live boot-memory allocation.
    let base = unsafe { bindings::rust_helper_memblock_virt_to_phys(ptr) };
    memblock_phys_free(base, size as PhysAddr);
}

/// Frees one physical boot-memory range.
#[cfg_attr(
    not(any(
        CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST,
        CONFIG_MEMORY_HOTPLUG,
        CONFIG_ARCH_KEEP_MEMBLOCK
    )),
    link_section = ".init.text"
)]
#[no_mangle]
extern "C" fn memblock_phys_free(base: PhysAddr, size: PhysAddr) -> c_int {
    record(Stage::PhysFree);
    if inject_failure(Stage::PhysFree) {
        return -ENOMEM;
    }

    // Preserve the original allocation caller in the memblock diagnostic.
    let caller = core::intrinsics::return_address() as c_ulong;
    // SAFETY: The free helper formats the supplied early-boot range.
    unsafe { bindings::rust_helper_memblock_free_log(base, size, caller) };
    // SAFETY: The range belongs to one boot-memory allocation.
    unsafe { bindings::rust_helper_memblock_kmemleak_free_part_phys(base, size) };

    // SAFETY: The helpers expose retained allocator state.
    let slab_available = unsafe { bindings::rust_helper_memblock_slab_available() };
    // SAFETY: The helper exposes the architecture retention policy.
    let keep = unsafe { bindings::rust_helper_memblock_keep() };
    let mut ret = 0;
    if should_remove_reserved(slab_available, keep) {
        // SAFETY: The reserved type is live for the retained architecture.
        let type_ = unsafe { bindings::rust_helper_memblock_reserved_type() };
        // SAFETY: The free range belongs to the reserved type.
        ret = unsafe { remove_from(type_, base, size) };
    }
    if should_release_reserved(slab_available) {
        // SAFETY: The physical range is live and ready for buddy release.
        unsafe { bindings::rust_helper_memblock_free_reserved_area(base, size) };
    }

    ret
}

/// Marks one reserved range with the no-init policy.
#[cfg_attr(
    not(any(
        CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST,
        CONFIG_MEMORY_HOTPLUG,
        CONFIG_ARCH_KEEP_MEMBLOCK
    )),
    link_section = ".init.text"
)]
#[no_mangle]
extern "C" fn memblock_reserved_mark_noinit(base: PhysAddr, size: PhysAddr) -> c_int {
    record(Stage::MarkNoinit);
    if inject_failure(Stage::MarkNoinit) {
        return -ENOMEM;
    }

    // SAFETY: The reserved type is initialized during early boot.
    let type_ = unsafe { bindings::rust_helper_memblock_reserved_type() };
    // SAFETY: The range belongs to the live reserved type.
    unsafe { mark_in(type_, base, size, MEMBLOCK_RSRV_NOINIT) }
}

/// Marks one reserved range with the kernel-reservation policy.
#[cfg_attr(
    not(any(
        CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST,
        CONFIG_MEMORY_HOTPLUG,
        CONFIG_ARCH_KEEP_MEMBLOCK
    )),
    link_section = ".init.text"
)]
#[no_mangle]
extern "C" fn memblock_reserved_mark_kern(base: PhysAddr, size: PhysAddr) -> c_int {
    record(Stage::MarkKern);
    if inject_failure(Stage::MarkKern) {
        return -ENOMEM;
    }

    // SAFETY: The reserved type is initialized during early boot.
    let type_ = unsafe { bindings::rust_helper_memblock_reserved_type() };
    // SAFETY: The range belongs to the live reserved type.
    unsafe { mark_in(type_, base, size, MEMBLOCK_RSRV_KERN) }
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_reserve(
    type_: *mut MemblockType,
    base: PhysAddr,
    size: PhysAddr,
    nid: c_int,
    flags: MemblockFlags,
) -> c_int {
    // SAFETY: The test supplies one initialized synthetic type.
    unsafe { reserve_into(type_, base, size, nid, flags) }
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_remove(
    type_: *mut MemblockType,
    base: PhysAddr,
    size: PhysAddr,
) -> c_int {
    // SAFETY: The test supplies one initialized synthetic type.
    unsafe { remove_from(type_, base, size) }
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_mark(
    type_: *mut MemblockType,
    base: PhysAddr,
    size: PhysAddr,
    flag: MemblockFlags,
) -> c_int {
    // SAFETY: The test supplies one initialized synthetic type.
    unsafe { mark_in(type_, base, size, flag) }
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_should_remove(slab_available: bool, keep: bool) -> bool {
    should_remove_reserved(slab_available, keep)
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_should_release(slab_available: bool) -> bool {
    should_release_reserved(slab_available)
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    let index = stage as usize;
    STAGE_COUNTS[index].fetch_add(1, Ordering::Relaxed);
    inject_index(stage)
}

#[cfg(CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_memblock_test_observe_concurrent() {
    record(Stage::Reserve);
    record(Stage::PhysFree);
    record(Stage::Free);
    record(Stage::MarkNoinit);
    record(Stage::MarkKern);
    record(Stage::RemoveRange);
}
