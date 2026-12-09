// SPDX-License-Identifier: GPL-2.0-only

//! Native remote process-memory access state.
//!
//! Rust owns iovec import order, temporary page-array selection, task and mm
//! lifetime, remote pinning, partial-copy semantics, and cleanup. C retains
//! user copying, mmap locking, page pinning and copying, and shared layouts.

use crate::alloc::{flags::GFP_KERNEL, KVec};
use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::{size_of, MaybeUninit};
use core::ptr;
use macros::export;

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Iovec = bindings::iovec;
type IovIter = bindings::iov_iter;
type Mm = bindings::mm_struct;
type Page = bindings::page;
type Task = bindings::task_struct;

const PVM_MAX_KMALLOC_PAGES: usize = 2;
const PVM_MAX_PP_ARRAY_COUNT: usize = 16;
const PVM_MAX_USER_PAGES: usize =
    PVM_MAX_KMALLOC_PAGES * bindings::PAGE_SIZE / size_of::<*mut Page>();

const ITER_DEST: c_int = bindings::ITER_DEST as c_int;
const ITER_SOURCE: c_int = bindings::ITER_SOURCE as c_int;
const FOLL_WRITE: c_uint = bindings::FOLL_WRITE as c_uint;
const PTRACE_MODE_ATTACH_REALCREDS: c_uint = bindings::PTRACE_MODE_ATTACH_REALCREDS as c_uint;
const UIO_FASTIOV: u32 = bindings::UIO_FASTIOV;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Validate = 0,
    ImportLocal = 1,
    ImportRemote = 2,
    PageCount = 3,
    Allocate = 4,
    TaskLookup = 5,
    MmAccess = 6,
    Vector = 7,
    Pin = 8,
    Copy = 9,
    Unpin = 10,
    Partial = 11,
    Cleanup = 12,
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_int {
    #[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn iter_count(iter: *const IovIter) -> usize {
    // SAFETY: The iterator belongs to the current process-memory operation.
    unsafe { bindings::rust_helper_process_vm_iov_iter_count(iter) }
}

fn is_err<T>(value: *mut T) -> bool {
    // SAFETY: Error-pointer classification is defined for any kernel pointer.
    unsafe { bindings::IS_ERR(value.cast()) }
}

fn ptr_error<T>(value: *mut T) -> c_int {
    // SAFETY: Only call this after `IS_ERR()` accepted the pointer.
    unsafe { bindings::PTR_ERR(value.cast()) as c_int }
}

/// Copies data between pinned remote pages and the local iterator.
///
/// # Safety
///
/// `pages` must contain initialized page pointers and `iter` must be live.
#[export]
unsafe extern "C" fn process_vm_rw_pages(
    mut pages: *mut *mut Page,
    mut offset: c_uint,
    mut len: usize,
    iter: *mut IovIter,
    vm_write: c_int,
) -> c_int {
    while len != 0 && iter_count(iter) != 0 {
        // SAFETY: The caller supplied at least one initialized page pointer.
        let page = unsafe { *pages };
        // SAFETY: The caller supplied an array large enough for this iteration.
        pages = unsafe { pages.add(1) };
        let mut copy = bindings::PAGE_SIZE - offset as usize;
        if copy > len {
            copy = len;
        }

        record(Stage::Copy);
        if fail_requested(Stage::Copy) {
            return failure();
        }

        let copied = if vm_write != 0 {
            // SAFETY: The live page and iterator obey the original copying
            // contracts.
            unsafe { bindings::copy_page_from_iter(page, offset as usize, copy, iter) }
        } else {
            // SAFETY: The live page and iterator obey the original copying
            // contracts.
            unsafe { bindings::copy_page_to_iter(page, offset as usize, copy, iter) }
        };

        len -= copied;
        if copied < copy && iter_count(iter) != 0 {
            return -(bindings::EFAULT as c_int);
        }
        offset = 0;
    }
    0
}

/// Pins and processes one remote address range.
///
/// # Safety
///
/// `mm` must be live and `process_pages` must contain enough page-pointer
/// storage for the largest pin request.
#[export]
unsafe extern "C" fn process_vm_rw_single_vec(
    addr: usize,
    mut len: usize,
    iter: *mut IovIter,
    process_pages: *mut *mut Page,
    mm: *mut Mm,
    _task: *mut Task,
    vm_write: c_int,
) -> c_int {
    let mut pa = addr & !(bindings::PAGE_SIZE - 1);
    let mut start_offset = addr - pa;
    if len == 0 {
        return 0;
    }

    let mut nr_pages =
        addr.wrapping_add(len - 1) / bindings::PAGE_SIZE - addr / bindings::PAGE_SIZE + 1;
    let flags = if vm_write != 0 { FOLL_WRITE } else { 0 };
    let mut rc = 0;

    while rc == 0 && nr_pages != 0 && iter_count(iter) != 0 {
        record(Stage::Pin);
        if fail_requested(Stage::Pin) {
            return failure();
        }

        let mut pinned_pages = core::cmp::min(nr_pages, PVM_MAX_USER_PAGES);
        let mut locked = 1;

        // SAFETY: The caller holds a live mm reference and a page-array large
        // enough for `PVM_MAX_USER_PAGES` entries.
        unsafe { bindings::rust_helper_process_vm_mmap_read_lock(mm) };
        // SAFETY: The live mm, address, and page-array obey the original
        // remote pinning contract.
        let pinned = unsafe {
            bindings::pin_user_pages_remote(mm, pa, pinned_pages, flags, process_pages, &mut locked)
        };
        if locked != 0 {
            // SAFETY: This path still owns the mmap read lock.
            unsafe { bindings::rust_helper_process_vm_mmap_read_unlock(mm) };
        }
        if pinned <= 0 {
            return -(bindings::EFAULT as c_int);
        }
        pinned_pages = pinned as usize;

        let mut bytes = pinned as usize * bindings::PAGE_SIZE - start_offset;
        if bytes > len {
            bytes = len;
        }

        // SAFETY: Pinning initialized the requested page pointers and the
        // iterator remains live for the copy.
        rc = unsafe {
            process_vm_rw_pages(process_pages, start_offset as c_uint, bytes, iter, vm_write)
        };
        len -= bytes;
        start_offset = 0;
        nr_pages -= pinned_pages;
        pa = pa.wrapping_add(pinned_pages * bindings::PAGE_SIZE);

        // SAFETY: This operation owns the pinned pages and publishes remote
        // writes before unpinning.
        unsafe {
            bindings::unpin_user_pages_dirty_lock(process_pages, pinned_pages, vm_write != 0)
        };
        record(Stage::Unpin);
        if fail_requested(Stage::Unpin) {
            rc = failure();
        }
    }

    rc
}

fn page_array(vma_pages: usize) -> Option<KVec<*mut Page>> {
    let mut pages = KVec::<*mut Page>::with_capacity(vma_pages, GFP_KERNEL).ok()?;
    for _ in 0..vma_pages {
        if pages.push_within_capacity(ptr::null_mut()).is_err() {
            return None;
        }
    }
    Some(pages)
}

/// Performs one remote process-memory request.
///
/// # Safety
///
/// `iter` must be live, `rvec` must contain `riovcnt` initialized vectors,
/// and the task selected by `pid` must be safe to access.
#[export]
unsafe extern "C" fn process_vm_rw_core(
    pid: bindings::pid_t,
    iter: *mut IovIter,
    rvec: *const Iovec,
    riovcnt: usize,
    _flags: usize,
    vm_write: c_int,
) -> isize {
    let total_len = iter_count(iter);
    let mut nr_pages = 0usize;

    for index in 0..riovcnt {
        // SAFETY: The caller supplied `riovcnt` initialized vectors.
        let vector = unsafe { &*rvec.add(index) };
        // The C contract treats a length above `SSIZE_MAX` as negative.
        let iov_len = vector.iov_len as isize;
        if iov_len > 0 {
            let nr_pages_iov = (vector.iov_base as usize).wrapping_add(iov_len as usize - 1)
                / bindings::PAGE_SIZE
                - (vector.iov_base as usize) / bindings::PAGE_SIZE
                + 1;
            nr_pages = nr_pages.max(nr_pages_iov);
        }
    }

    record(Stage::PageCount);
    if fail_requested(Stage::PageCount) {
        return failure() as isize;
    }
    if nr_pages == 0 {
        return 0;
    }

    let array_pages = core::cmp::min(nr_pages, PVM_MAX_USER_PAGES);
    let mut stack_pages = [ptr::null_mut::<Page>(); PVM_MAX_PP_ARRAY_COUNT];
    let mut heap_pages = None;
    let process_pages = if nr_pages > PVM_MAX_PP_ARRAY_COUNT {
        record(Stage::Allocate);
        if fail_requested(Stage::Allocate) {
            return failure() as isize;
        }
        match page_array(array_pages) {
            Some(mut pages) => {
                let pointer = pages.as_mut_ptr();
                heap_pages = Some(pages);
                pointer
            }
            None => return -(bindings::ENOMEM as isize),
        }
    } else {
        stack_pages.as_mut_ptr()
    };

    record(Stage::TaskLookup);
    if fail_requested(Stage::TaskLookup) {
        return failure() as isize;
    }
    // SAFETY: The PID is the caller-provided lookup key.
    let task = unsafe { bindings::find_get_task_by_vpid(pid) };
    if task.is_null() {
        return -(bindings::ESRCH as isize);
    }

    record(Stage::MmAccess);
    if fail_requested(Stage::MmAccess) {
        // SAFETY: The task reference belongs to this function.
        unsafe { bindings::rust_helper_process_vm_put_task_struct(task) };
        return failure() as isize;
    }
    // SAFETY: The task reference remains live for the access request.
    let mm = unsafe { bindings::mm_access(task, PTRACE_MODE_ATTACH_REALCREDS) };
    if is_err(mm) {
        let mut rc = ptr_error(mm);
        if rc == -(bindings::EACCES as c_int) {
            rc = -(bindings::EPERM as c_int);
        }
        // SAFETY: The task reference belongs to this function.
        unsafe { bindings::rust_helper_process_vm_put_task_struct(task) };
        return rc as isize;
    }

    let mut rc = 0;
    for index in 0..riovcnt {
        if iter_count(iter) == 0 || rc != 0 {
            break;
        }
        record(Stage::Vector);
        if fail_requested(Stage::Vector) {
            rc = failure();
            break;
        }
        // SAFETY: The vector array and task-owned mm remain live.
        let vector = unsafe { &*rvec.add(index) };
        // SAFETY: The task, mm, page array, and iterator remain live.
        rc = unsafe {
            process_vm_rw_single_vec(
                vector.iov_base as usize,
                vector.iov_len,
                iter,
                process_pages,
                mm,
                task,
                vm_write,
            )
        };
    }

    let copied = total_len - iter_count(iter);
    record(Stage::Partial);
    if fail_requested(Stage::Partial) {
        rc = failure();
    } else if copied != 0 {
        rc = copied as c_int;
    }

    record(Stage::Cleanup);
    let cleanup_failure = fail_requested(Stage::Cleanup);
    // SAFETY: The mm reference belongs to this function.
    unsafe { bindings::mmput(mm) };
    // SAFETY: The task reference belongs to this function.
    unsafe { bindings::rust_helper_process_vm_put_task_struct(task) };
    drop(heap_pages);

    if cleanup_failure {
        failure() as isize
    } else {
        rc as isize
    }
}

fn free_iov(iov: *mut Iovec) {
    // SAFETY: `iov` is null, a stack array that import code replaced with null,
    // or a live heap allocation from the iovec import helpers.
    unsafe { bindings::kfree(iov.cast()) };
}

/// Validates and executes a process-memory read or write request.
///
/// # Safety
///
/// The user vector pointers must obey the original syscall contracts.
#[export]
unsafe extern "C" fn process_vm_rw(
    pid: bindings::pid_t,
    lvec: *const Iovec,
    liovcnt: usize,
    rvec: *const Iovec,
    riovcnt: usize,
    flags: usize,
    vm_write: c_int,
) -> isize {
    record(Stage::Validate);
    if flags != 0 {
        return -(bindings::EINVAL as isize);
    }
    if fail_requested(Stage::Validate) {
        return failure() as isize;
    }

    let mut local_stack = [const { MaybeUninit::<Iovec>::uninit() }; UIO_FASTIOV as usize];
    let mut local_iov = local_stack.as_mut_ptr().cast::<Iovec>();
    let mut local_iter = MaybeUninit::<IovIter>::uninit();
    let direction = if vm_write != 0 {
        ITER_SOURCE
    } else {
        ITER_DEST
    };

    record(Stage::ImportLocal);
    if fail_requested(Stage::ImportLocal) {
        return failure() as isize;
    }
    // SAFETY: The user vector obeys the import contract and both output
    // storage objects are valid.
    let rc = unsafe {
        bindings::import_iovec(
            direction,
            lvec,
            liovcnt as c_uint,
            UIO_FASTIOV,
            &mut local_iov,
            local_iter.as_mut_ptr(),
        )
    };
    if rc < 0 {
        return rc;
    }
    // SAFETY: A successful import initialized the iterator.
    let mut local_iter = unsafe { local_iter.assume_init() };
    if iter_count(&local_iter) == 0 {
        free_iov(local_iov);
        return 0;
    }

    record(Stage::ImportRemote);
    if fail_requested(Stage::ImportRemote) {
        free_iov(local_iov);
        return failure() as isize;
    }
    let mut remote_stack = [const { MaybeUninit::<Iovec>::uninit() }; UIO_FASTIOV as usize];
    // SAFETY: The compatibility query reflects the original syscall context.
    let compat = unsafe { bindings::rust_helper_process_vm_in_compat_syscall() };
    // SAFETY: The user vector obeys the import contract and the stack output
    // storage is valid.
    let remote_iov = unsafe {
        bindings::iovec_from_user(
            rvec,
            riovcnt,
            UIO_FASTIOV as usize,
            remote_stack.as_mut_ptr().cast::<Iovec>(),
            compat,
        )
    };
    if is_err(remote_iov) {
        let rc = ptr_error(remote_iov);
        free_iov(local_iov);
        return rc as isize;
    }

    // SAFETY: The imported iterator, remote vectors, and PID remain valid for
    // the complete request.
    let result =
        unsafe { process_vm_rw_core(pid, &mut local_iter, remote_iov, riovcnt, flags, vm_write) };

    if remote_iov != remote_stack.as_mut_ptr().cast::<Iovec>() {
        free_iov(remote_iov);
    }
    free_iov(local_iov);
    result
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_process_vm_access_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_process_vm_access_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_process_vm_access_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_process_vm_access_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_process_vm_access_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Validate,
        1 => Stage::ImportLocal,
        2 => Stage::ImportRemote,
        3 => Stage::PageCount,
        4 => Stage::Allocate,
        5 => Stage::TaskLookup,
        6 => Stage::MmAccess,
        7 => Stage::Vector,
        8 => Stage::Pin,
        9 => Stage::Copy,
        10 => Stage::Unpin,
        11 => Stage::Partial,
        12 => Stage::Cleanup,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if !fail_requested(stage) {
        return 0;
    }
    failure()
}

const _: () = {
    assert!(Stage::Cleanup as u32 + 1 == 13);
};
