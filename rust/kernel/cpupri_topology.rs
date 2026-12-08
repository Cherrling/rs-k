// SPDX-License-Identifier: GPL-2.0-only

//! Native CPU-priority topology and mask state.
//!
//! Rust directly defines `cpupri_init()` and `cpupri_cleanup()`. It owns
//! priority-vector construction, possible-CPU map initialization, partial
//! allocation rollback, and teardown order. C retains cpumask allocation and
//! primitives, atomic count resets, possible-CPU topology, scheduler locks,
//! and the complete fallback definitions.

use crate::{
    alloc::{flags::GFP_KERNEL, KVec},
    bindings,
    ffi::c_int,
};
use core::ptr;
use macros::export;

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cpupri = bindings::cpupri;

const INVALID: c_int = bindings::CPUPRI_INVALID as c_int;
const NR_PRIORITIES: usize = bindings::CPUPRI_NR_PRIORITIES as usize;
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    InitEntry = 0,
    VectorReset = 1,
    MaskAlloc = 2,
    CpuArray = 3,
    CpuPopulate = 4,
    InitReturn = 5,
    CleanupEntry = 6,
    MaskFree = 7,
    CpuArrayFree = 8,
    CleanupReturn = 9,
}

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_CPUPRI_KUNIT_TEST))]
    let _ = stage;
}

fn injected_failure(_stage: Stage) -> bool {
    #[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(
                _stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    false
}

/// Frees priority-vector masks allocated before an initialization failure.
///
/// # Safety
///
/// `cp` must point to writable cpupri storage, and the first `count` vectors
/// must own initialized cpumask storage.
unsafe fn free_masks(cp: *mut Cpupri, count: usize) {
    for index in 0..count {
        // SAFETY: The caller guarantees that this vector owns a mask.
        unsafe {
            bindings::rust_cpupri_free_mask(ptr::addr_of_mut!((*cp).pri_to_cpu[index]));
        }
        record(Stage::MaskFree);
    }
}

/// Rolls back a partial initialization and returns `-ENOMEM`.
///
/// # Safety
///
/// The caller must provide the contracts of [`free_masks`].
unsafe fn fail_init(cp: *mut Cpupri, mask_count: usize) -> c_int {
    // SAFETY: The caller provides the rollback contract.
    unsafe { free_masks(cp, mask_count) };
    record(Stage::InitReturn);
    ENOMEM
}

/// Initializes CPU-priority vectors and the CPU-to-vector map.
///
/// # Safety
///
/// `cp` must point to writable cpupri storage that is not initialized.
#[export]
unsafe extern "C" fn cpupri_init(cp: *mut Cpupri) -> c_int {
    record(Stage::InitEntry);
    // SAFETY: The caller provides writable cpupri storage.
    unsafe { (*cp).cpu_to_pri = ptr::null_mut() };

    if injected_failure(Stage::InitEntry) {
        // SAFETY: No resource has been allocated.
        return unsafe { fail_init(cp, 0) };
    }

    for index in 0..NR_PRIORITIES {
        // SAFETY: The caller provides writable vector storage.
        let vector = unsafe { ptr::addr_of_mut!((*cp).pri_to_cpu[index]) };

        // SAFETY: The vector belongs to the writable cpupri storage.
        unsafe { bindings::rust_cpupri_reset_count(vector) };
        record(Stage::VectorReset);

        if injected_failure(Stage::MaskAlloc) {
            // SAFETY: Only the vectors before `index` allocated masks.
            return unsafe { fail_init(cp, index) };
        }

        // SAFETY: The vector belongs to the writable cpupri storage.
        if !unsafe { bindings::rust_cpupri_alloc_mask(vector) } {
            // SAFETY: Only the vectors before `index` allocated masks.
            return unsafe { fail_init(cp, index) };
        }
        record(Stage::MaskAlloc);
    }

    record(Stage::CpuArray);
    if injected_failure(Stage::CpuArray) {
        // SAFETY: Every priority vector allocated a mask.
        return unsafe { fail_init(cp, NR_PRIORITIES) };
    }

    // SAFETY: The CPU count is stable while scheduler topology is built.
    let nr_cpu_ids = unsafe { bindings::nr_cpu_ids as usize };
    let Ok(mut cpu_to_pri) = KVec::<c_int>::zeroed(nr_cpu_ids, GFP_KERNEL) else {
        // SAFETY: Every priority vector allocated a mask.
        return unsafe { fail_init(cp, NR_PRIORITIES) };
    };

    // The possible-CPU mask is stable while scheduler topology is built.
    let possible = ptr::addr_of_mut!(bindings::__cpu_possible_mask);
    for (cpu, priority) in cpu_to_pri.iter_mut().enumerate() {
        // SAFETY: `cpu` is below `nr_cpu_ids`, and `possible` contains that
        // many valid bits.
        if unsafe { bindings::cpumask_test_cpu(cpu as c_int, possible) } {
            *priority = INVALID;
        }
    }
    record(Stage::CpuPopulate);

    let (raw, length, capacity) = cpu_to_pri.into_raw_parts();
    debug_assert_eq!(length, nr_cpu_ids);
    debug_assert_eq!(capacity, nr_cpu_ids);

    // SAFETY: No concurrent reader can observe `cp` before initialization
    // completes.
    unsafe { (*cp).cpu_to_pri = raw };
    record(Stage::InitReturn);
    0
}

/// Releases the CPU-to-vector map and all priority-vector masks.
///
/// # Safety
///
/// `cp` must point to initialized cpupri storage, and this function must run
/// after all concurrent users have stopped.
#[export]
unsafe extern "C" fn cpupri_cleanup(cp: *mut Cpupri) {
    record(Stage::CleanupEntry);

    // SAFETY: The caller guarantees initialized cpupri storage.
    let raw = unsafe { (*cp).cpu_to_pri };
    if !raw.is_null() {
        // SAFETY: The CPU count is stable for the lifetime of the map.
        let nr_cpu_ids = unsafe { bindings::nr_cpu_ids as usize };
        // SAFETY: `raw` was published by `cpupri_init()` from a zeroed KVec
        // with exactly `nr_cpu_ids` elements and capacity.
        drop(unsafe { KVec::<c_int>::from_raw_parts(raw, nr_cpu_ids, nr_cpu_ids) });
        // SAFETY: The caller gives exclusive access to the cpupri storage.
        unsafe { (*cp).cpu_to_pri = ptr::null_mut() };
    }
    record(Stage::CpuArrayFree);

    // SAFETY: The caller guarantees that every vector owns a mask.
    unsafe { free_masks(cp, NR_PRIORITIES) };
    record(Stage::CleanupReturn);
}

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
#[export]
extern "C" fn rust_cpupri_topology_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
#[export]
extern "C" fn rust_cpupri_topology_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
#[export]
extern "C" fn rust_cpupri_topology_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_CPUPRI_KUNIT_TEST)]
#[export]
extern "C" fn rust_cpupri_topology_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
