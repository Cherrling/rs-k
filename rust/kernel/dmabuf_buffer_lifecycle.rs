// SPDX-License-Identifier: GPL-2.0-only

//! Native DMA-buf shared-buffer lifecycle state.
//!
//! Rust directly defines export creation, publication, file-descriptor and
//! reference transfer, global iteration, removal, and final release. C
//! retains the shared layouts, VFS and fd-table primitives, module
//! references, list locking, reservation and callback ABIs, allocation,
//! tracing, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_void};
use macros::export;

#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Dentry = bindings::dentry;
type DmaBuf = bindings::dma_buf;
type DmaBufExportInfo = bindings::dma_buf_export_info;
type DmaResv = bindings::dma_resv;
type File = bindings::file;
type Inode = bindings::inode;
type Module = bindings::module;

const EBADF: c_int = -(bindings::EBADF as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    ExportEntry = 0,
    ExportModule,
    ExportFile,
    ExportBuffer,
    ExportReady,
    FdEntry,
    FdReserve,
    FdInstallEntry,
    GetEntry,
    GetFile,
    PutEntry,
    IterBeginEntry,
    IterNextEntry,
    ListAddEntry,
    ListDelEntry,
    FileReleaseEntry,
    BufferReleaseEntry,
    ExportTrace,
    FdTrace,
    GetTrace,
    PutTrace,
    ExportPublished,
    FileReleaseRemoved,
    BufferReleaseCalled,
    BufferReleaseFinal,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    ExportModule = 0,
    ExportFile,
    ExportBuffer,
    FdReserve,
    GetFile,
}

#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 25;
#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn gate(failure: Failure) -> bool {
    #[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
    if NEXT_FAILURE
        .compare_exchange(
            failure as u32,
            u32::MAX,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    #[cfg(not(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST))]
    let _ = failure;

    false
}

fn error_ptr<T>(error: c_int) -> *mut T {
    unsafe { bindings::rust_helper_dmabuf_buffer_error_ptr(error) }.cast()
}

fn is_error<T>(ptr: *const T) -> bool {
    unsafe { bindings::rust_helper_dmabuf_buffer_is_error(ptr.cast()) }
}

fn error_value<T>(ptr: *const T) -> c_int {
    unsafe { bindings::rust_helper_dmabuf_buffer_error_value(ptr.cast()) }
}

unsafe fn warn(condition: bool) {
    unsafe { bindings::rust_helper_dmabuf_buffer_warn(condition) };
}

unsafe fn bug(condition: bool) {
    unsafe { bindings::rust_helper_dmabuf_buffer_bug(condition) };
}

unsafe fn try_module_get(owner: *mut Module) -> bool {
    unsafe { bindings::rust_helper_dmabuf_buffer_try_module_get(owner) }
}

unsafe fn module_put(owner: *mut Module) {
    unsafe { bindings::rust_helper_dmabuf_buffer_module_put(owner) };
}

unsafe fn create_file(size: usize, flags: c_int) -> *mut File {
    unsafe { bindings::rust_helper_dmabuf_buffer_create_file(size, flags) }
}

unsafe fn allocate(size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_dmabuf_buffer_alloc(size) }
}

unsafe fn free(ptr: *mut c_void) {
    unsafe { bindings::rust_helper_dmabuf_buffer_free(ptr) };
}

unsafe fn free_file(file: *mut File) {
    unsafe { bindings::rust_helper_dmabuf_buffer_free_file(file) };
}

unsafe fn init_state(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_init_state(dmabuf) };
}

unsafe fn bind_file(dmabuf: *mut DmaBuf, file: *mut File) {
    unsafe { bindings::rust_helper_dmabuf_buffer_bind_file(dmabuf, file) };
}

unsafe fn resv_init(resv: *mut DmaResv) {
    unsafe { bindings::rust_helper_dmabuf_buffer_resv_init(resv) };
}

unsafe fn resv_fini(resv: *mut DmaResv) {
    unsafe { bindings::rust_helper_dmabuf_buffer_resv_fini(resv) };
}

unsafe fn list_lock() {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_lock() };
}

unsafe fn list_unlock() {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_unlock() };
}

unsafe fn list_add(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_add(dmabuf) };
}

unsafe fn list_del(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_del(dmabuf) };
}

unsafe fn list_empty(head: *const bindings::list_head) -> bool {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_empty(head) }
}

unsafe fn list_first() -> *mut DmaBuf {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_first() }
}

unsafe fn list_next(dmabuf: *mut DmaBuf) -> *mut DmaBuf {
    unsafe { bindings::rust_helper_dmabuf_buffer_list_next(dmabuf) }
}

unsafe fn file_ref_get(file: *mut File) -> bool {
    unsafe { bindings::rust_helper_dmabuf_buffer_file_ref_get(file) }
}

unsafe fn fget(fd: c_int) -> *mut File {
    unsafe { bindings::rust_helper_dmabuf_buffer_fget(fd) }
}

unsafe fn fput(file: *mut File) {
    unsafe { bindings::rust_helper_dmabuf_buffer_fput(file) };
}

unsafe fn fd_reserve(flags: c_int) -> c_int {
    unsafe { bindings::rust_helper_dmabuf_buffer_fd_reserve(flags) }
}

unsafe fn fd_install(fd: c_int, file: *mut File) {
    unsafe { bindings::rust_helper_dmabuf_buffer_fd_install(fd, file) };
}

unsafe fn is_dma_buf_file(file: *const File) -> bool {
    unsafe { bindings::rust_helper_dmabuf_buffer_is_file(file) }
}

unsafe fn ops_release(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_ops_release(dmabuf) };
}

unsafe fn trace_export(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_trace_export(dmabuf) };
}

unsafe fn trace_fd(dmabuf: *mut DmaBuf, fd: c_int) {
    unsafe { bindings::rust_helper_dmabuf_buffer_trace_fd(dmabuf, fd) };
}

unsafe fn trace_get(dmabuf: *mut DmaBuf, fd: c_int) {
    unsafe { bindings::rust_helper_dmabuf_buffer_trace_get(dmabuf, fd) };
}

unsafe fn trace_put(dmabuf: *mut DmaBuf) {
    unsafe { bindings::rust_helper_dmabuf_buffer_trace_put(dmabuf) };
}

unsafe fn export_info_valid(info: *const DmaBufExportInfo) -> bool {
    if info.is_null() {
        return false;
    }

    let ops = unsafe { (*info).ops };
    if unsafe { (*info).priv_.is_null() } || ops.is_null() {
        return false;
    }

    let ops = unsafe { &*ops };
    ops.map_dma_buf.is_some() && ops.unmap_dma_buf.is_some() && ops.release.is_some()
}

unsafe fn pin_pair_valid(info: *const DmaBufExportInfo) -> bool {
    let ops = unsafe { &*(*info).ops };
    ops.pin.is_some() == ops.unpin.is_some()
}

/// Creates and publishes a shared DMA-buf object and its backing file.
///
/// # Safety
///
/// `info` must contain valid exporter callbacks and remain readable for the
/// duration of the call. Successful return transfers one live buffer
/// reference to the caller.
#[export]
unsafe extern "C" fn dma_buf_export(info: *const DmaBufExportInfo) -> *mut DmaBuf {
    record(Stage::ExportEntry);
    if !unsafe { export_info_valid(info) } {
        unsafe { warn(true) };
        return error_ptr(EINVAL);
    }
    if !unsafe { pin_pair_valid(info) } {
        unsafe { warn(true) };
        return error_ptr(EINVAL);
    }

    let owner = unsafe { (*info).owner };
    record(Stage::ExportModule);
    if gate(Failure::ExportModule) || !unsafe { try_module_get(owner) } {
        return error_ptr(ENOENT);
    }

    record(Stage::ExportFile);
    if gate(Failure::ExportFile) {
        unsafe { module_put(owner) };
        return error_ptr(ENOMEM);
    }
    let file = unsafe { create_file((*info).size, (*info).flags) };
    if is_error(file) {
        let ret = error_value(file);
        unsafe { module_put(owner) };
        return error_ptr(ret);
    }

    record(Stage::ExportBuffer);
    if gate(Failure::ExportBuffer) {
        unsafe { free_file(file) };
        unsafe { module_put(owner) };
        return error_ptr(ENOMEM);
    }

    let supplied_resv = unsafe { (*info).resv };
    let extra = if supplied_resv.is_null() {
        core::mem::size_of::<DmaResv>()
    } else {
        1
    };
    let alloc_size = core::mem::size_of::<DmaBuf>() + extra;
    let dmabuf = unsafe { allocate(alloc_size) }.cast::<DmaBuf>();
    if dmabuf.is_null() {
        unsafe { free_file(file) };
        unsafe { module_put(owner) };
        return error_ptr(ENOMEM);
    }

    unsafe {
        (*dmabuf).priv_ = (*info).priv_;
        (*dmabuf).ops = (*info).ops;
        (*dmabuf).size = (*info).size;
        (*dmabuf).exp_name = (*info).exp_name;
        (*dmabuf).owner = owner;
        init_state(dmabuf);

        if supplied_resv.is_null() {
            let resv = dmabuf.add(1).cast::<DmaResv>();
            (*dmabuf).resv = resv;
            resv_init(resv);
        } else {
            (*dmabuf).resv = supplied_resv;
        }
        bind_file(dmabuf, file);
    }
    record(Stage::ExportReady);

    unsafe { __dma_buf_list_add(dmabuf) };
    record(Stage::ExportPublished);
    record(Stage::ExportTrace);
    unsafe { trace_export(dmabuf) };
    dmabuf
}

/// Reserves and installs an fd for an existing live DMA-buf file.
///
/// # Safety
///
/// `dmabuf` must own a live file reference. On success the caller must not
/// separately drop that reference because the installed fd now owns it.
#[export]
unsafe extern "C" fn dma_buf_fd(dmabuf: *mut DmaBuf, flags: c_int) -> c_int {
    record(Stage::FdEntry);
    if dmabuf.is_null() || unsafe { (*dmabuf).file.is_null() } {
        return EINVAL;
    }

    record(Stage::FdReserve);
    if gate(Failure::FdReserve) {
        return ENOMEM;
    }
    let fd = unsafe { fd_reserve(flags) };
    if fd < 0 {
        return fd;
    }

    record(Stage::FdTrace);
    unsafe { trace_fd(dmabuf, fd) };
    unsafe { fd_install(fd, (*dmabuf).file) };
    fd
}

/// Installs a caller-reserved fd after all fallible preparation succeeded.
///
/// # Safety
///
/// `fd` must be a live reserved fd and `dmabuf` must own the file reference
/// transferred to that fd. Publication cannot be undone.
#[export]
unsafe extern "C" fn dma_buf_fd_install(dmabuf: *mut DmaBuf, fd: c_int) {
    record(Stage::FdInstallEntry);
    record(Stage::FdTrace);
    unsafe { trace_fd(dmabuf, fd) };
    unsafe { fd_install(fd, (*dmabuf).file) };
}

/// Acquires an owned DMA-buf reference through a userspace fd.
///
/// # Safety
///
/// `fd` must identify a live file-table entry in the current task.
#[export]
unsafe extern "C" fn dma_buf_get(fd: c_int) -> *mut DmaBuf {
    record(Stage::GetEntry);
    record(Stage::GetFile);
    if gate(Failure::GetFile) {
        return error_ptr(EBADF);
    }

    let file = unsafe { fget(fd) };
    if file.is_null() {
        return error_ptr(EBADF);
    }
    if !unsafe { is_dma_buf_file(file) } {
        unsafe { fput(file) };
        return error_ptr(EINVAL);
    }

    let dmabuf = unsafe { (*file).private_data }.cast::<DmaBuf>();
    if dmabuf.is_null() {
        unsafe { fput(file) };
        return error_ptr(EINVAL);
    }

    record(Stage::GetTrace);
    unsafe { trace_get(dmabuf, fd) };
    dmabuf
}

/// Drops one caller-owned DMA-buf file reference.
///
/// # Safety
///
/// `dmabuf` must be null or own one live reference previously returned by
/// export, `dma_buf_get()`, or iteration. The reference is consumed.
#[export]
unsafe extern "C" fn dma_buf_put(dmabuf: *mut DmaBuf) {
    record(Stage::PutEntry);
    if dmabuf.is_null() || unsafe { (*dmabuf).file.is_null() } {
        unsafe { warn(true) };
        return;
    }

    record(Stage::PutTrace);
    unsafe { trace_put(dmabuf) };
    unsafe { fput((*dmabuf).file) };
}

unsafe fn acquire_first_live() -> *mut DmaBuf {
    let mut current = unsafe { list_first() };
    while !current.is_null() {
        if unsafe { file_ref_get((*current).file) } {
            return current;
        }
        current = unsafe { list_next(current) };
    }
    core::ptr::null_mut()
}

unsafe fn acquire_next_live(current: *mut DmaBuf) -> *mut DmaBuf {
    let mut current = unsafe { list_next(current) };
    while !current.is_null() {
        if unsafe { file_ref_get((*current).file) } {
            return current;
        }
        current = unsafe { list_next(current) };
    }
    core::ptr::null_mut()
}

/// Starts locked traversal of live global DMA-buf objects.
///
/// # Safety
///
/// Each returned non-null pointer owns one reference that must be passed to
/// `dma_buf_iter_next()` or released with `dma_buf_put()`.
#[export]
unsafe extern "C" fn dma_buf_iter_begin() -> *mut DmaBuf {
    record(Stage::IterBeginEntry);
    unsafe { list_lock() };
    let result = unsafe { acquire_first_live() };
    unsafe { list_unlock() };
    result
}

/// Releases the current traversal reference and acquires the next live one.
///
/// # Safety
///
/// `dmabuf` must own the reference returned by `dma_buf_iter_begin()` or a
/// previous `dma_buf_iter_next()` call.
#[export]
unsafe extern "C" fn dma_buf_iter_next(dmabuf: *mut DmaBuf) -> *mut DmaBuf {
    record(Stage::IterNextEntry);
    unsafe { list_lock() };
    if dmabuf.is_null() {
        let result = unsafe { acquire_first_live() };
        unsafe { list_unlock() };
        return result;
    }

    unsafe { dma_buf_put(dmabuf) };
    let result = unsafe { acquire_next_live(dmabuf) };
    unsafe { list_unlock() };
    result
}

/// Publishes a fully initialized buffer under the retained global list lock.
///
/// # Safety
///
/// `dmabuf` must be fully initialized and uniquely owned for publication.
#[export]
unsafe extern "C" fn __dma_buf_list_add(dmabuf: *mut DmaBuf) {
    record(Stage::ListAddEntry);
    unsafe { list_lock() };
    unsafe { list_add(dmabuf) };
    unsafe { list_unlock() };
}

/// Removes a live buffer from the retained global list lock.
///
/// # Safety
///
/// `dmabuf` must be null or currently published in the global list and must
/// not be removed concurrently by another caller.
#[export]
unsafe extern "C" fn __dma_buf_list_del(dmabuf: *mut DmaBuf) {
    record(Stage::ListDelEntry);
    if dmabuf.is_null() {
        return;
    }

    unsafe { list_lock() };
    unsafe { list_del(dmabuf) };
    unsafe { list_unlock() };
    record(Stage::FileReleaseRemoved);
}

/// Handles the VFS file release callback and removes the buffer from the list.
///
/// # Safety
///
/// VFS supplies a live file pointer while its file table entry is being
/// destroyed.
#[export]
unsafe extern "C" fn dma_buf_file_release(_inode: *mut Inode, file: *mut File) -> c_int {
    record(Stage::FileReleaseEntry);
    if !unsafe { is_dma_buf_file(file) } {
        return EINVAL;
    }

    let dmabuf = unsafe { (*file).private_data }.cast::<DmaBuf>();
    unsafe { __dma_buf_list_del(dmabuf) };
    0
}

/// Runs the final exporter, reservation, module, name, and buffer release.
///
/// # Safety
///
/// VFS invokes this only after the last file reference has entered final
/// release and the dentry carries either null or a live DMA-buf pointer.
#[export]
unsafe extern "C" fn dma_buf_release(dentry: *mut Dentry) {
    record(Stage::BufferReleaseEntry);
    let dmabuf = unsafe { (*dentry).d_fsdata }.cast::<DmaBuf>();
    if dmabuf.is_null() {
        return;
    }

    unsafe {
        bug((*dmabuf).vmapping_counter != 0);
        bug((*dmabuf).cb_in.active != 0);
        bug((*dmabuf).cb_out.active != 0);
    }

    record(Stage::BufferReleaseCalled);
    unsafe { ops_release(dmabuf) };

    let embedded = unsafe { dmabuf.add(1).cast::<DmaResv>() };
    if unsafe { (*dmabuf).resv == embedded } {
        unsafe { resv_fini(embedded) };
    }

    let attachments = unsafe { core::ptr::addr_of!((*dmabuf).attachments) };
    if !unsafe { list_empty(attachments) } {
        unsafe { bindings::rust_helper_dmabuf_buffer_warn(true) };
    }

    unsafe {
        module_put((*dmabuf).owner);
        free((*dmabuf).name.cast_mut().cast());
        free(dmabuf.cast());
    }
    record(Stage::BufferReleaseFinal);
}

#[cfg(CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native DMA-buf lifecycle test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_dmabuf_buffer_lifecycle_test_reset() {
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native DMA-buf lifecycle stage count.
    ///
    /// # Safety
    ///
    /// `stage` is accepted as a u32 value and is bounds-checked before use.
    #[export]
    unsafe extern "C" fn rust_dmabuf_buffer_lifecycle_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    unsafe extern "C" fn rust_dmabuf_buffer_lifecycle_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native DMA-buf lifecycle failure stage.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_dmabuf_buffer_lifecycle_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
