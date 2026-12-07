// SPDX-License-Identifier: GPL-2.0-only

//! Native per-CPU allocator batch and drain state.
//!
//! Rust directly defines `rmqueue_bulk()`, `rmqueue_pcplist()`,
//! `decay_pcp_high()`, `drain_pages_zone()`, and `drain_zone_pages()`.
//! Rust owns zone-lock selection, batch refill order, high-watermark decay,
//! per-CPU locking, drain batching, and accounting order. C retains page,
//! zone, and per-CPU page layouts, lock and CPU-pinning primitives, buddy
//! selection, page-list primitives, VM events, NUMA layout access, and the
//! complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::cmp::{max, min};
use core::ptr;
use macros::export;

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type ListHead = bindings::list_head;
type Page = bindings::page;
type Pcp = bindings::per_cpu_pages;
type Zone = bindings::zone;

const ALLOC_NOLOCK: c_uint = bindings::RUST_PERCPU_ALLOC_ALLOC_NOLOCK as c_uint;
const RMQUEUE_NORMAL: c_int = bindings::RUST_PERCPU_ALLOC_RMQUEUE_NORMAL as c_int;
const LIST_COUNT: usize = bindings::RUST_PERCPU_ALLOC_LIST_COUNT as usize;
const BATCH_SCALE: c_int = bindings::CONFIG_PCP_BATCH_SCALE_MAX as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    BulkEntry = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_ENTRY,
    BulkLock = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_LOCK,
    BulkAllocate = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_ALLOCATE,
    BulkAdd = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_ADD,
    BulkEmpty = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_EMPTY,
    BulkDone = bindings::RUST_PERCPU_ALLOC_STAGE_BULK_DONE,
    AllocEntry = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_ENTRY,
    AllocTryLock = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_TRY_LOCK,
    AllocLock = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_LOCK,
    AllocList = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_LIST,
    AllocRefill = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_REFILL,
    AllocMiss = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_MISS,
    AllocAccount = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_ACCOUNT,
    AllocDone = bindings::RUST_PERCPU_ALLOC_STAGE_ALLOC_DONE,
    DecayEntry = bindings::RUST_PERCPU_ALLOC_STAGE_DECAY_ENTRY,
    DecayHigh = bindings::RUST_PERCPU_ALLOC_STAGE_DECAY_HIGH,
    DecayDrain = bindings::RUST_PERCPU_ALLOC_STAGE_DECAY_DRAIN,
    DecayDone = bindings::RUST_PERCPU_ALLOC_STAGE_DECAY_DONE,
    ZoneEntry = bindings::RUST_PERCPU_ALLOC_STAGE_ZONE_ENTRY,
    ZoneDrain = bindings::RUST_PERCPU_ALLOC_STAGE_ZONE_DRAIN,
    ZoneDone = bindings::RUST_PERCPU_ALLOC_STAGE_ZONE_DONE,
    CpuEntry = bindings::RUST_PERCPU_ALLOC_STAGE_CPU_ENTRY,
    CpuDrain = bindings::RUST_PERCPU_ALLOC_STAGE_CPU_DRAIN,
    CpuDone = bindings::RUST_PERCPU_ALLOC_STAGE_CPU_DONE,
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_PERCPU_ALLOC_STAGE_COUNT as usize;
#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

/// Refills a caller list from the buddy allocator under one zone-lock hold.
///
/// # Safety
///
/// `zone` and `list` must remain live. The zone lock must not be held.
#[export]
unsafe extern "C" fn rmqueue_bulk(
    zone: *mut Zone,
    order: c_uint,
    count: c_ulong,
    list: *mut ListHead,
    migratetype: c_int,
    alloc_flags: c_uint,
) -> c_int {
    record(Stage::BulkEntry);
    if zone.is_null() || list.is_null() || count > c_int::MAX as c_ulong {
        return 0;
    }

    let mut flags: c_ulong = 0;
    let mut mode = RMQUEUE_NORMAL;
    record(Stage::BulkLock);
    if alloc_flags & ALLOC_NOLOCK != 0 {
        // SAFETY: The caller supplies a live zone and an unlocked zone lock.
        if !unsafe { bindings::rust_helper_percpu_zone_trylock(zone, &mut flags) } {
            record(Stage::BulkEmpty);
            record(Stage::BulkDone);
            return 0;
        }
    } else {
        // SAFETY: The caller supplies a live zone and an unlocked zone lock.
        flags = unsafe { bindings::rust_helper_percpu_zone_lock(zone) };
    }

    let mut allocated: c_ulong = 0;
    while allocated < count {
        record(Stage::BulkAllocate);
        let page = if injected_failure(Stage::BulkAllocate) {
            ptr::null_mut()
        } else {
            // SAFETY: The zone lock is held and the mode state is writable.
            unsafe {
                bindings::rust_helper_percpu_rmqueue_one(
                    zone,
                    order,
                    migratetype,
                    alloc_flags,
                    &mut mode,
                )
            }
        };
        if page.is_null() {
            record(Stage::BulkEmpty);
            break;
        }

        // SAFETY: The buddy allocator returned a detached page.
        unsafe { bindings::rust_helper_percpu_list_add_tail(page, list) };
        allocated += 1;
        record(Stage::BulkAdd);
    }

    // SAFETY: This releases the zone lock acquired above.
    unsafe { bindings::rust_helper_percpu_zone_unlock(zone, flags) };
    record(Stage::BulkDone);
    allocated as c_int
}

/// Allocates one PCP page after locking the current CPU's page list.
///
/// # Safety
///
/// `preferred_zone` and `zone` must remain live. The per-CPU page lock must
/// not be held by this caller.
#[export]
unsafe extern "C" fn rmqueue_pcplist(
    preferred_zone: *mut Zone,
    zone: *mut Zone,
    order: c_uint,
    migratetype: c_int,
    alloc_flags: c_uint,
) -> *mut Page {
    record(Stage::AllocEntry);
    if zone.is_null() {
        record(Stage::AllocMiss);
        record(Stage::AllocDone);
        return ptr::null_mut();
    }

    record(Stage::AllocTryLock);
    let pcp = if injected_failure(Stage::AllocTryLock) {
        ptr::null_mut()
    } else {
        // SAFETY: The caller supplies a live zone and does not hold its PCP lock.
        unsafe { bindings::rust_helper_percpu_pcp_trylock_zone(zone) }
    };
    if pcp.is_null() {
        record(Stage::AllocMiss);
        record(Stage::AllocDone);
        return ptr::null_mut();
    }
    record(Stage::AllocLock);

    // SAFETY: The PCP lock pins the current CPU and protects this field.
    unsafe { (*pcp).free_count >>= 1 };
    // SAFETY: The helper only maps a valid migration type and order.
    let pindex = unsafe { bindings::rust_helper_percpu_order_to_pindex(migratetype, order) };
    if !(0..LIST_COUNT as c_int).contains(&pindex) {
        record(Stage::AllocMiss);
        // SAFETY: This releases the PCP lock acquired above.
        unsafe { bindings::rust_helper_percpu_pcp_unlock(pcp) };
        record(Stage::AllocDone);
        return ptr::null_mut();
    }
    record(Stage::AllocList);

    record(Stage::AllocRefill);
    let page = if injected_failure(Stage::AllocRefill) {
        ptr::null_mut()
    } else {
        // SAFETY: The PCP lock protects the selected list and count.
        unsafe {
            let list = ptr::addr_of_mut!((*pcp).lists[pindex as usize]);
            bindings::rust_helper_percpu_rmqueue_pcplist_raw(
                zone,
                order,
                migratetype,
                alloc_flags,
                pcp,
                list,
            )
        }
    };

    // SAFETY: The raw helper preserves the caller-held PCP lock.
    unsafe { bindings::rust_helper_percpu_pcp_unlock(pcp) };
    if !page.is_null() {
        record(Stage::AllocAccount);
        // SAFETY: The returned page belongs to the live zone.
        unsafe {
            bindings::rust_helper_percpu_account_alloc(preferred_zone, zone, page, order);
        }
    } else {
        record(Stage::AllocMiss);
    }
    record(Stage::AllocDone);
    page
}

/// Decays one PCP high watermark and drains excess pages in bounded batches.
///
/// # Safety
///
/// `zone` and `pcp` must remain live. The PCP lock must not be held.
#[export]
unsafe extern "C" fn decay_pcp_high(zone: *mut Zone, pcp: *mut Pcp) -> bool {
    record(Stage::DecayEntry);
    if zone.is_null() || pcp.is_null() {
        record(Stage::DecayDone);
        return false;
    }

    // SAFETY: The caller supplies a live per-CPU page list.
    let high_min = unsafe { bindings::rust_helper_percpu_read_int(&(*pcp).high_min) };
    // SAFETY: The caller supplies a live per-CPU page list.
    let batch = unsafe { bindings::rust_helper_percpu_read_int(&(*pcp).batch) };
    // SAFETY: The caller supplies a live per-CPU page list.
    let count = unsafe { (*pcp).count };
    // SAFETY: The caller supplies a live per-CPU page list.
    let mut high = unsafe { (*pcp).high };
    let mut todo = false;

    if high > high_min {
        let count_floor = count.wrapping_sub(batch.wrapping_shl(BATCH_SCALE as u32));
        let decayed = high.wrapping_sub(high >> 3);
        high = max(count_floor, max(decayed, high_min));
        // SAFETY: The caller permits the high-watermark update.
        unsafe { (*pcp).high = high };
        todo = high > high_min;
    }
    record(Stage::DecayHigh);

    let mut to_drain = count.wrapping_sub(high);
    while to_drain > 0 {
        record(Stage::DecayDrain);
        if injected_failure(Stage::DecayDrain) {
            break;
        }

        let batched = min(to_drain, batch);
        // SAFETY: The caller supplies a live PCP and does not hold its lock.
        unsafe {
            bindings::rust_helper_percpu_pcp_lock_nopin(pcp);
            bindings::rust_helper_percpu_free_bulk(zone, batched, pcp, 0);
            bindings::rust_helper_percpu_pcp_unlock_nopin(pcp);
        }
        todo = true;
        to_drain = to_drain.wrapping_sub(batched);
    }

    record(Stage::DecayDone);
    todo
}

#[cfg(CONFIG_NUMA)]
/// Drains one expired remote-zone PCP batch on the current processor.
///
/// # Safety
///
/// `zone` and `pcp` must remain live. The PCP lock must not be held.
#[export]
unsafe extern "C" fn drain_zone_pages(zone: *mut Zone, pcp: *mut Pcp) {
    record(Stage::ZoneEntry);
    if zone.is_null() || pcp.is_null() {
        record(Stage::ZoneDone);
        return;
    }

    // SAFETY: The caller supplies a live per-CPU page list.
    let batch = unsafe { bindings::rust_helper_percpu_read_int(&(*pcp).batch) };
    // SAFETY: The caller supplies a live per-CPU page list.
    let to_drain = min(unsafe { (*pcp).count }, batch);
    if to_drain > 0 {
        record(Stage::ZoneDrain);
        // SAFETY: The caller supplies a live PCP and does not hold its lock.
        unsafe {
            bindings::rust_helper_percpu_pcp_lock_nopin(pcp);
            bindings::rust_helper_percpu_free_bulk(zone, to_drain, pcp, 0);
            bindings::rust_helper_percpu_pcp_unlock_nopin(pcp);
        }
    }
    record(Stage::ZoneDone);
}

/// Drains all PCP batches for one CPU and zone.
///
/// # Safety
///
/// `zone` must remain live and `cpu` must identify an online or offline PCP
/// slot that remains allocated for `zone`.
#[export]
unsafe extern "C" fn drain_pages_zone(cpu: c_uint, zone: *mut Zone) {
    record(Stage::CpuEntry);
    if zone.is_null() {
        record(Stage::CpuDone);
        return;
    }

    // SAFETY: The caller guarantees the per-CPU page-list slot is live.
    let pcp = unsafe { bindings::rust_helper_percpu_pcp_for_cpu(zone, cpu) };
    if pcp.is_null() {
        record(Stage::CpuDone);
        return;
    }

    loop {
        // SAFETY: The selected PCP slot is live and currently unlocked.
        unsafe { bindings::rust_helper_percpu_pcp_lock_nopin(pcp) };
        // SAFETY: The PCP lock protects the page count.
        let mut count = unsafe { (*pcp).count };
        if count != 0 {
            // SAFETY: The PCP lock protects batch and count.
            let batch = unsafe { (*pcp).batch };
            let to_drain = min(count, batch.wrapping_shl(BATCH_SCALE as u32));
            record(Stage::CpuDrain);
            // SAFETY: The PCP lock protects its lists and count.
            unsafe { bindings::rust_helper_percpu_free_bulk(zone, to_drain, pcp, 0) };
            count = count.wrapping_sub(to_drain);
        }
        // SAFETY: This releases the PCP lock acquired above.
        unsafe { bindings::rust_helper_percpu_pcp_unlock_nopin(pcp) };
        if count == 0 {
            break;
        }
    }
    record(Stage::CpuDone);
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_percpu_allocator_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_percpu_allocator_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_percpu_allocator_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_percpu_allocator_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
