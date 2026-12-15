// SPDX-License-Identifier: GPL-2.0

//! Native orchestration for creating one VMA region.
//!
//! Rust owns the preparation, error selection, writable-file cleanup, core
//! operation dispatch, and final validation order. C retains the existing
//! region implementation and low-level predicates and address-space
//! operations.

use crate::bindings;
use crate::ffi::c_ulong;
use core::ffi::c_int;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type State = bindings::rust_mmap_region_state;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 1,
    Lock,
    DenyWriteExec,
    ArchValidate,
    WritableMap,
    Create,
    WritableUnmap,
    Finalize,
}

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_VMA_REGION_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_VMA_REGION_STATE_KUNIT_TEST))]
    let _ = stage;

    false
}

fn error_value(error: c_int) -> usize {
    error as usize
}

fn errno(error: u32) -> c_int {
    error as c_int
}

/// Creates one mapping region.
///
/// # Safety
///
/// The caller must hold the mmap write lock. The state, file, VMA iterator,
/// userfaultfd list, and address space must remain valid until this function
/// returns.
unsafe fn do_mmap_region(state: *mut State) -> usize {
    // SAFETY: The caller supplies a live region state. Each helper performs one
    // narrow projection, predicate, accounting transition, or existing
    // operation.
    unsafe {
        record(Stage::Lock);
        bindings::rust_helper_mmap_region_assert_write_locked(state);

        record(Stage::DenyWriteExec);
        if bindings::rust_helper_mmap_region_deny_write_exec(state) {
            return error_value(-errno(bindings::EACCES));
        }

        record(Stage::ArchValidate);
        if !bindings::rust_helper_mmap_region_arch_valid(state) {
            return error_value(-errno(bindings::EINVAL));
        }

        let writable_file_mapping = bindings::rust_helper_mmap_region_shared_maywrite(state);
        if writable_file_mapping {
            record(Stage::WritableMap);
            let error = bindings::rust_helper_mmap_region_map_writable(state);
            if error != 0 {
                return error as usize;
            }
        }

        record(Stage::Create);
        let ret = if inject_failure(Stage::Create) {
            error_value(-errno(bindings::ENOMEM))
        } else {
            bindings::rust_helper_mmap_region_create(state);
            bindings::rust_helper_mmap_region_ret(state)
        };

        if writable_file_mapping {
            record(Stage::WritableUnmap);
            bindings::rust_helper_mmap_region_unmap_writable(state);
        }

        record(Stage::Finalize);
        bindings::rust_helper_mmap_region_validate_mm(state);

        ret
    }
}

/// Creates one mapping region.
///
/// # Safety
///
/// The caller must hold the mmap write lock. The file, userfaultfd list, and
/// address space must remain valid until this function returns. The address
/// must be aligned, and the length must be aligned and non-zero.
#[export]
unsafe extern "C" fn mmap_region(
    file: *mut bindings::file,
    addr: c_ulong,
    len: c_ulong,
    vma_flags: bindings::vma_flags_t,
    pgoff: c_ulong,
    uf: *mut bindings::list_head,
) -> c_ulong {
    record(Stage::Entry);

    let mut storage = MaybeUninit::<State>::zeroed();

    // SAFETY: The caller satisfies the mmap region entry contract. The local
    // state remains live until the operation completes.
    unsafe {
        let state = storage.as_mut_ptr();
        (*state).mm = bindings::rust_helper_mmap_region_current_mm();
        (*state).file = file;
        (*state).addr = addr;
        (*state).len = len;
        (*state).vma_flags = vma_flags;
        (*state).pgoff = pgoff;
        (*state).uf = uf;
        do_mmap_region(state) as c_ulong
    }
}

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_region_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_region_state_test_fail_next(stage: u32) {
    FAIL_NEXT.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_region_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_VMA_REGION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_region_state_test_count(stage: u32) -> u32 {
    let Some(index) = (stage as usize).checked_sub(1) else {
        return 0;
    };

    STAGE_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
