// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for memory protection operations.
//!
//! Rust owns the entry symbols, request state construction, and result
//! propagation. The existing protection-change module retains ownership of
//! request validation, the VMA loop, and per-VMA permission transitions.

use crate::bindings;
use crate::mprotect as mprotect_impl;
use core::ffi::c_int;
use core::mem::MaybeUninit;
#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type MmuGather = bindings::mmu_gather;
type State = bindings::rust_mprotect_state;
type Vma = bindings::vm_area_struct;
type VmaIterator = bindings::vma_iterator;
type VmFlags = bindings::vm_flags_t;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Fixup = 1,
    DoMprotect,
}

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST))]
    let _ = stage;

    false
}

fn errno(error: u32) -> c_int {
    error as c_int
}

/// Applies prepared protection changes to one VMA range.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply live iterator, TLB,
/// VMA, output pointer, and state storage.
#[export]
unsafe extern "C" fn mprotect_fixup(
    vmi: *mut VmaIterator,
    tlb: *mut MmuGather,
    vma: *mut Vma,
    pprev: *mut *mut Vma,
    start: usize,
    end: usize,
    newflags: VmFlags,
) -> c_int {
    record(Stage::Fixup);

    let mut state = MaybeUninit::<State>::uninit();

    // SAFETY: The helper initializes the retained layout in caller-owned
    // storage. That storage remains live for the state-machine call.
    unsafe {
        bindings::rust_helper_mprotect_entry_state_fx(
            state.as_mut_ptr(),
            vmi,
            tlb,
            vma,
            pprev,
            newflags,
        );
    }

    if inject_failure(Stage::Fixup) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The helper initialized the live state, and the caller upholds
    // the iterator, TLB, lock, range, and VMA requirements.
    let ret = unsafe { mprotect_impl::fixup(state.as_mut_ptr(), vma, start, end) };

    if ret == 0 {
        // SAFETY: The helper initialized the state and the successful fixup
        // published its previous-VMA result in that state.
        unsafe { *pprev = state.assume_init_ref().prev };
    }

    ret
}

/// Validates and executes one `mprotect` or `pkey_mprotect` request.
///
/// # Safety
///
/// The caller supplies valid request arguments for the current address space.
#[export]
unsafe extern "C" fn do_mprotect_pkey(start: usize, len: usize, prot: usize, pkey: c_int) -> c_int {
    record(Stage::DoMprotect);

    let mut state = MaybeUninit::<State>::uninit();
    let mut vmi = MaybeUninit::<VmaIterator>::uninit();
    let mut tlb = MaybeUninit::<MmuGather>::uninit();

    // SAFETY: The helper initializes the retained layout in caller-owned
    // storage. The iterator and TLB storage remain live while the state
    // machine initializes and uses them.
    unsafe {
        bindings::rust_helper_mprotect_entry_state_do(
            state.as_mut_ptr(),
            start,
            len,
            prot,
            pkey,
            vmi.as_mut_ptr(),
            tlb.as_mut_ptr(),
        );
    }

    if inject_failure(Stage::DoMprotect) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The helper initialized the live state for the current address
    // space, and the protection-change implementation acquires the mmap lock.
    unsafe { mprotect_impl::do_mprotect(state.as_mut_ptr()) as c_int }
}

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mprotect_entry_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mprotect_entry_state_test_fail_next(stage: u32) {
    FAIL_NEXT.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mprotect_entry_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mprotect_entry_state_test_count(stage: u32) -> u32 {
    let Some(index) = (stage as usize).checked_sub(1) else {
        return 0;
    };

    STAGE_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
