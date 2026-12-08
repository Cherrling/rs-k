// SPDX-License-Identifier: GPL-2.0-only

//! Native page-fault validation, dispatch, and completion policy.
//!
//! Rust owns fault-flag validation, architecture-access rejection, user
//! memory-cgroup state, hugetlb versus ordinary fault selection, droppable
//! mapping OOM policy, lifecycle ordering, and completion accounting. C
//! retains the VMA and fault layouts, architecture access checks, page-table
//! traversal, architecture fault handlers, hugetlb handling, memory-cgroup
//! synchronization, task state, signals, and accounting primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

type Fault = bindings::vm_fault_t;
type PtRegs = bindings::pt_regs;
type Vma = bindings::vm_area_struct;

const FAULT_FLAG_WRITE: c_uint = bindings::RUST_PAGE_FAULT_FLAG_WRITE;
const FAULT_FLAG_RETRY_NOWAIT: c_uint = bindings::RUST_PAGE_FAULT_FLAG_RETRY_NOWAIT;
const FAULT_FLAG_USER: c_uint = bindings::RUST_PAGE_FAULT_FLAG_USER;
const FAULT_FLAG_REMOTE: c_uint = bindings::RUST_PAGE_FAULT_FLAG_REMOTE;
const FAULT_FLAG_INSTRUCTION: c_uint = bindings::RUST_PAGE_FAULT_FLAG_INSTRUCTION;
const FAULT_FLAG_UNSHARE: c_uint = bindings::RUST_PAGE_FAULT_FLAG_UNSHARE;
const FAULT_FLAG_VMA_LOCK: c_uint = bindings::RUST_PAGE_FAULT_FLAG_VMA_LOCK;

const VM_FAULT_OOM: Fault = bindings::RUST_PAGE_FAULT_VM_FAULT_OOM;
const VM_FAULT_SIGBUS: Fault = bindings::RUST_PAGE_FAULT_VM_FAULT_SIGBUS;
const VM_FAULT_SIGSEGV: Fault = bindings::RUST_PAGE_FAULT_VM_FAULT_SIGSEGV;

#[cfg(CONFIG_PAGE_FAULT_CORE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> Option<Fault> {
    // SAFETY: The helper reads and consumes the focused test-only state.
    let failure = unsafe { bindings::rust_helper_page_fault_test_failure(stage) };
    (failure != 0).then_some(failure)
}

#[inline]
fn prepare() {
    // SAFETY: The helper preserves the original entry state transition.
    unsafe { bindings::rust_helper_page_fault_prepare() };
}

#[inline]
fn mm(vma: *mut Vma) -> *mut bindings::mm_struct {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_mm(vma) }
}

#[inline]
fn vma_is_cow(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_vma_is_cow(vma) }
}

#[inline]
fn vma_is_hugetlb(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_vma_is_hugetlb(vma) }
}

#[inline]
fn vma_maywrite(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_vma_maywrite(vma) }
}

#[inline]
fn vma_write(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_vma_write(vma) }
}

#[inline]
fn vma_is_droppable(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_vma_is_droppable(vma) }
}

#[inline]
fn access_permitted(vma: *mut Vma, write: bool, instruction: bool, remote: bool) -> bool {
    // SAFETY: The caller holds the original VMA lock and supplies a live VMA.
    unsafe { bindings::rust_helper_page_fault_access_permitted(vma, write, instruction, remote) }
}

#[inline]
fn warn_once(condition: bool) -> bool {
    // SAFETY: The helper preserves the original one-time diagnostic.
    unsafe { bindings::rust_helper_page_fault_warn_once(condition) }
}

#[inline]
fn enter_user() {
    // SAFETY: The helper preserves the original current-task state transition.
    unsafe { bindings::rust_helper_page_fault_enter_user() };
}

#[inline]
fn exit_user() {
    // SAFETY: The helper matches `enter_user`.
    unsafe { bindings::rust_helper_page_fault_exit_user() };
}

#[inline]
fn enter_lru(vma: *mut Vma) {
    // SAFETY: The caller supplies a live VMA while its lock is still held.
    unsafe { bindings::rust_helper_page_fault_enter_lru(vma) };
}

#[inline]
fn exit_lru() {
    // SAFETY: The helper matches `enter_lru`.
    unsafe { bindings::rust_helper_page_fault_exit_lru() };
}

#[inline]
fn task_in_oom() -> bool {
    // SAFETY: The helper reads the current task memory-cgroup state.
    unsafe { bindings::rust_helper_page_fault_task_in_oom() }
}

#[inline]
fn sync_oom() {
    // SAFETY: The helper preserves the original peaceful OOM cleanup.
    unsafe { bindings::rust_helper_page_fault_sync_oom() };
}

#[inline]
fn hugetlb_fault(vma: *mut Vma, address: usize, flags: c_uint) -> Fault {
    // SAFETY: The caller holds the original VMA lock and supplies a hugetlb VMA.
    unsafe { bindings::rust_helper_page_fault_hugetlb(vma, address, flags) }
}

#[inline]
fn ordinary_fault(vma: *mut Vma, address: usize, flags: c_uint) -> Fault {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_page_fault_core(vma, address, flags) }
}

#[inline]
fn account(
    mm: *mut bindings::mm_struct,
    regs: *mut PtRegs,
    address: usize,
    flags: c_uint,
    ret: Fault,
) {
    // SAFETY: `mm` was captured before any backend could release the VMA lock.
    unsafe { bindings::rust_helper_page_fault_account(mm, regs, address, flags, ret) };
}

/// Validates and normalizes the fault request.
///
/// Returns a terminal SIGSEGV fault result, or zero after updating `flags`.
#[inline]
fn sanitize_fault_flags(vma: *mut Vma, flags: &mut c_uint) -> Fault {
    if *flags & FAULT_FLAG_UNSHARE != 0 {
        if warn_once(*flags & FAULT_FLAG_WRITE != 0) {
            return VM_FAULT_SIGSEGV;
        }
        if !vma_is_cow(vma) {
            *flags &= !FAULT_FLAG_UNSHARE;
        }
    } else if *flags & FAULT_FLAG_WRITE != 0 {
        if warn_once(!vma_maywrite(vma)) {
            return VM_FAULT_SIGSEGV;
        }
        if warn_once(!vma_write(vma) && !vma_is_cow(vma)) {
            return VM_FAULT_SIGSEGV;
        }
    }

    #[cfg(CONFIG_PER_VMA_LOCK)]
    if warn_once(
        *flags & (FAULT_FLAG_VMA_LOCK | FAULT_FLAG_RETRY_NOWAIT)
            == (FAULT_FLAG_VMA_LOCK | FAULT_FLAG_RETRY_NOWAIT),
    ) {
        return VM_FAULT_SIGSEGV;
    }

    0
}

/// Handles one memory-management page fault.
///
/// # Safety
///
/// The caller must hold the VMA lock or the mmap lock selected by `flags` and
/// satisfy the original `handle_mm_fault()` contract. A backend may release
/// that lock before this function returns.
#[export]
unsafe extern "C" fn handle_mm_fault(
    vma: *mut Vma,
    address: usize,
    flags: c_uint,
    regs: *mut PtRegs,
) -> Fault {
    // Capture this before the backend can drop the VMA lock.
    let mm = mm(vma);
    let mut flags = flags;

    prepare();

    let sanitized = sanitize_fault_flags(vma, &mut flags);
    if sanitized != 0 {
        account(mm, regs, address, flags, sanitized);
        return sanitized;
    }

    let permitted = access_permitted(
        vma,
        flags & FAULT_FLAG_WRITE != 0,
        flags & FAULT_FLAG_INSTRUCTION != 0,
        flags & FAULT_FLAG_REMOTE != 0,
    );
    #[cfg(CONFIG_PAGE_FAULT_CORE_KUNIT_TEST)]
    let injected_access = injected_failure(bindings::RUST_PAGE_FAULT_TEST_FAIL_ACCESS).is_some();
    #[cfg(not(CONFIG_PAGE_FAULT_CORE_KUNIT_TEST))]
    let injected_access = false;

    if injected_access || !permitted {
        account(mm, regs, address, flags, VM_FAULT_SIGSEGV);
        return VM_FAULT_SIGSEGV;
    }

    let droppable = vma_is_droppable(vma);
    let user = flags & FAULT_FLAG_USER != 0;
    if user {
        enter_user();
    }
    enter_lru(vma);

    #[cfg(CONFIG_PAGE_FAULT_CORE_KUNIT_TEST)]
    let injected = injected_failure(bindings::RUST_PAGE_FAULT_TEST_FAIL_FAULT);
    #[cfg(not(CONFIG_PAGE_FAULT_CORE_KUNIT_TEST))]
    let injected = None::<Fault>;

    let ret = if let Some(failure) = injected {
        failure
    } else if vma_is_hugetlb(vma) {
        hugetlb_fault(vma, address, flags)
    } else {
        ordinary_fault(vma, address, flags)
    };

    // The backend may have released the VMA lock. Do not access `vma` again.
    exit_lru();

    let ret = if droppable { ret & !VM_FAULT_OOM } else { ret };

    if user {
        exit_user();
        if task_in_oom() && ret & VM_FAULT_OOM == 0 {
            sync_oom();
        }
    }

    account(mm, regs, address, flags, ret);
    ret
}

const _: () = {
    assert!(FAULT_FLAG_RETRY_NOWAIT != 0);
    assert!(FAULT_FLAG_INSTRUCTION != 0);
    assert!(VM_FAULT_SIGBUS != 0);
    assert!(bindings::RUST_PAGE_FAULT_VM_FAULT_SIGBUS != 0);
    let _ = core::mem::size_of::<c_int>();
};
