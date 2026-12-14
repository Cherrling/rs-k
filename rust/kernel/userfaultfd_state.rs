// SPDX-License-Identifier: GPL-2.0-only

//! Native userfaultfd context lifecycle and operation state.
//!
//! Rust owns context creation, initial fd publication, reference acquisition,
//! final release, feature negotiation, release ordering, poll readiness, and
//! ioctl admission and dispatch. C retains the context layout, file and fd
//! tables, waitqueues, slab cache, user copies, VMA and page-table operations,
//! registration and unregistration, fault delivery, and feature draining.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Context = bindings::userfaultfd_ctx;
type File = bindings::file;
type Inode = bindings::inode;
type PollTable = bindings::poll_table;
type PollResult = bindings::__poll_t;
type UffdioApi = bindings::uffdio_api;

const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const EPOLLIN: PollResult = 0x001;
const EPOLLERR: PollResult = 0x008;

const INITIALIZED: c_uint = bindings::RUST_USERFAULTFD_FEATURE_INITIALIZED as c_uint;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Create,
    Publish,
    Api,
    Release,
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_USERFAULTFD_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_USERFAULTFD_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
fn inject_index(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_USERFAULTFD_STATE_KUNIT_TEST))]
#[inline]
fn inject_index(_stage: u32) -> bool {
    false
}

#[inline]
fn injected_failure(stage: Stage) -> bool {
    inject_index(stage as u32)
}

/// Allocates one slab-backed context.
#[inline]
fn ctx_alloc() -> *mut Context {
    // SAFETY: The helper allocates from the retained userfaultfd cache.
    unsafe { bindings::rust_helper_userfaultfd_ctx_alloc() }
}

/// Frees one unpublished context.
///
/// # Safety
///
/// The context must have no references or retained mm reference.
#[inline]
unsafe fn ctx_free(ctx: *mut Context) {
    // SAFETY: The context was allocated from the userfaultfd cache.
    unsafe { bindings::rust_helper_userfaultfd_ctx_free(ctx) };
}

#[inline]
fn current_mm() -> *mut bindings::mm_struct {
    // SAFETY: The helper reads the current task mm.
    unsafe { bindings::rust_helper_userfaultfd_current_mm() }
}

/// Initializes the initial context reference.
///
/// # Safety
///
/// `ctx` must be a live unpublished allocation.
#[inline]
unsafe fn init_ref(ctx: *mut Context) {
    // SAFETY: The context belongs to this construction path.
    unsafe { bindings::rust_helper_userfaultfd_init_ref(ctx) };
}

/// Initializes the map-changing lock.
///
/// # Safety
///
/// `ctx` must be a live unpublished allocation.
#[inline]
unsafe fn init_map_lock(ctx: *mut Context) {
    // SAFETY: The context belongs to this construction path.
    unsafe { bindings::rust_helper_userfaultfd_init_map_lock(ctx) };
}

/// Initializes the map-changing atomic.
///
/// # Safety
///
/// `ctx` must be a live unpublished allocation.
#[inline]
unsafe fn init_mmap_changing(ctx: *mut Context) {
    // SAFETY: The context belongs to this construction path.
    unsafe { bindings::rust_helper_userfaultfd_init_mmap_changing(ctx) };
}

/// Wraps one initialized context in an anonymous inode file.
///
/// # Safety
///
/// `ctx` must be fully initialized and unpublished.
#[inline]
unsafe fn file_create(ctx: *mut Context, flags: c_int) -> *mut File {
    // SAFETY: The helper creates the retained anonymous inode wrapper.
    unsafe { bindings::rust_helper_userfaultfd_file_create(ctx, flags) }
}

/// Converts a file creation result to an error code.
///
/// # Safety
///
/// `file` must be an anon-inode file pointer or an error pointer.
#[inline]
unsafe fn file_error(file: *mut File) -> c_int {
    // SAFETY: The helper decodes an ERR_PTR or returns zero.
    unsafe { bindings::rust_helper_userfaultfd_file_error(file) }
}

/// Marks a userfaultfd file as supporting nonblocking operations.
///
/// # Safety
///
/// `file` must be a live anonymous inode file.
#[inline]
unsafe fn file_mark_nowait(file: *mut File) {
    // SAFETY: The file was created for this userfaultfd context.
    unsafe { bindings::rust_helper_userfaultfd_file_mark_nowait(file) };
}

/// Keeps the address space alive for the context.
///
/// # Safety
///
/// `ctx` must contain a live current mm.
#[inline]
unsafe fn mm_grab(ctx: *mut Context) {
    // SAFETY: The context holds the current task mm.
    unsafe { bindings::rust_helper_userfaultfd_mm_grab(ctx) };
}

/// Publishes a userfaultfd file in the current fd table.
///
/// # Safety
///
/// `file` must be a live unpublished anonymous inode file.
#[inline]
unsafe fn file_publish(file: *mut File, flags: c_int) -> c_int {
    // SAFETY: The helper owns the file on every return path.
    unsafe { bindings::rust_helper_userfaultfd_file_publish(file, flags) }
}

/// Acquires one context reference.
///
/// # Safety
///
/// `ctx` must own at least one live reference.
#[inline]
unsafe fn ref_inc(ctx: *mut Context) {
    // SAFETY: The caller holds a live reference.
    unsafe { bindings::rust_helper_userfaultfd_ref_inc(ctx) };
}

/// Drops one context reference and reports the final transition.
///
/// # Safety
///
/// The caller must own one live reference.
#[inline]
unsafe fn ref_tryput(ctx: *mut Context) -> bool {
    // SAFETY: The caller transfers one live reference to this operation.
    unsafe { bindings::rust_helper_userfaultfd_ref_tryput(ctx) }
}

/// Checks the retained waitqueue release diagnostics.
///
/// # Safety
///
/// `ctx` must have reached its final reference.
#[inline]
unsafe fn warn_waitqueues(ctx: *mut Context) {
    // SAFETY: No new user can access the final context.
    unsafe { bindings::rust_helper_userfaultfd_warn_waitqueues(ctx) };
}

/// Drops the address-space reference held by a final context.
///
/// # Safety
///
/// `ctx` must still contain its retained mm reference.
#[inline]
unsafe fn mm_drop(ctx: *mut Context) {
    // SAFETY: The final context still owns the mm reference.
    unsafe { bindings::rust_helper_userfaultfd_mm_drop(ctx) };
}

/// Publishes the released transition.
///
/// # Safety
///
/// `ctx` must be live during file release.
#[inline]
unsafe fn mark_released(ctx: *mut Context) {
    // SAFETY: The file owns the initial context reference.
    unsafe { bindings::rust_helper_userfaultfd_mark_released(ctx) };
}

/// Removes this context from every registered VMA.
///
/// # Safety
///
/// `ctx` must be live and called from file release.
#[inline]
unsafe fn release_all(ctx: *mut Context) {
    // SAFETY: Release is the only caller of the retained VMA cleanup.
    unsafe { bindings::rust_helper_userfaultfd_release_all(ctx) };
}

/// Wakes every pending fault.
///
/// # Safety
///
/// `ctx` must no longer admit new faults.
#[inline]
unsafe fn wake_faults_all(ctx: *mut Context) {
    // SAFETY: Release removed all VMA registration before this call.
    unsafe { bindings::rust_helper_userfaultfd_wake_faults_all(ctx) };
}

/// Wakes every pending event.
///
/// # Safety
///
/// `ctx` must still own its initial reference.
#[inline]
unsafe fn wake_events(ctx: *mut Context) {
    // SAFETY: The initial reference keeps the event queue live.
    unsafe { bindings::rust_helper_userfaultfd_wake_events(ctx) };
}

/// Wakes poll waiters with the hangup state.
///
/// # Safety
///
/// `ctx` must still own its initial reference.
#[inline]
unsafe fn wake_poll_hup(ctx: *mut Context) {
    // SAFETY: The initial reference keeps the fd queue live.
    unsafe { bindings::rust_helper_userfaultfd_wake_poll_hup(ctx) };
}

#[inline]
fn features(ctx: *mut Context) -> c_uint {
    if ctx.is_null() {
        return 0;
    }
    // SAFETY: The helper performs a READ_ONCE on the live context.
    unsafe { bindings::rust_helper_userfaultfd_read_features(ctx) }
}

#[inline]
fn is_initialized(ctx: *mut Context) -> bool {
    features(ctx) & INITIALIZED != 0
}

/// Reads one negotiated API request.
///
/// # Safety
///
/// `arg` must identify a writable user buffer.
#[inline]
unsafe fn api_copy_from(api: *mut UffdioApi, arg: c_ulong) -> c_int {
    // SAFETY: The caller supplies the retained userspace ABI buffer.
    unsafe { bindings::rust_helper_userfaultfd_api_copy_from(api, arg) }
}

/// Writes one successful API response.
///
/// # Safety
///
/// `arg` must identify a user buffer of the API size.
#[inline]
unsafe fn api_copy_to(api: *mut UffdioApi, arg: c_ulong) -> c_int {
    // SAFETY: The caller supplies the retained userspace ABI buffer.
    unsafe { bindings::rust_helper_userfaultfd_api_copy_to(api, arg) }
}

/// Clears an API response after negotiation failure.
///
/// # Safety
///
/// `arg` must identify a user buffer of the API size.
#[inline]
unsafe fn api_clear_copy_to(arg: c_ulong) -> c_int {
    // SAFETY: The caller supplies the retained userspace ABI buffer.
    unsafe { bindings::rust_helper_userfaultfd_api_clear_copy_to(arg) }
}

#[inline]
fn available_features() -> u64 {
    // SAFETY: The helper evaluates retained arch and page-table support.
    unsafe { bindings::rust_helper_userfaultfd_api_available_features() }
}

#[inline]
fn capable_ptrace() -> bool {
    // SAFETY: The helper checks the current task capability.
    unsafe { bindings::rust_helper_userfaultfd_capable_ptrace() }
}

#[inline]
fn context_features(requested: u64) -> c_uint {
    // SAFETY: The helper converts the accepted request to context flags.
    unsafe { bindings::rust_helper_userfaultfd_ctx_features(requested) }
}

/// Performs the one-time feature initialization.
///
/// # Safety
///
/// `ctx` must have an uninitialized feature word.
#[inline]
unsafe fn cmpxchg_features(ctx: *mut Context, expected: c_uint, new_value: c_uint) -> c_uint {
    // SAFETY: The context feature word is initialized and live.
    unsafe { bindings::rust_helper_userfaultfd_cmpxchg_features(ctx, expected, new_value) }
}

/// Registers a wakeup source for poll.
///
/// # Safety
///
/// `file` and `ctx` must be live, and `wait` must follow the poll contract.
#[inline]
unsafe fn poll_wait(file: *mut File, ctx: *mut Context, wait: *mut PollTable) {
    // SAFETY: The caller enters through the retained poll file operation.
    unsafe { bindings::rust_helper_userfaultfd_poll_wait(file, ctx, wait) };
}

#[inline]
fn file_nonblock(file: *const File) -> bool {
    // SAFETY: The caller supplies the live file operation file.
    unsafe { bindings::rust_helper_userfaultfd_file_nonblock(file) }
}

#[inline]
fn poll_memory_barrier() {
    // SAFETY: The helper emits the retained waitqueue-ordering barrier.
    unsafe { bindings::rust_helper_userfaultfd_poll_memory_barrier() };
}

#[inline]
fn fault_pending_active(ctx: *mut Context) -> bool {
    // SAFETY: The caller observes a live context without taking the lock.
    unsafe { bindings::rust_helper_userfaultfd_fault_pending_active(ctx) }
}

#[inline]
fn event_active(ctx: *mut Context) -> bool {
    // SAFETY: The caller observes a live context without taking the lock.
    unsafe { bindings::rust_helper_userfaultfd_event_active(ctx) }
}

fn api_error(arg: c_ulong, error: c_int) -> c_int {
    // SAFETY: The caller supplies a writable API response buffer.
    if unsafe { api_clear_copy_to(arg) } != 0 {
        EFAULT
    } else {
        error
    }
}

/// Creates one userfaultfd context and publishes its descriptor.
///
/// # Safety
///
/// This entry is called from the userfaultfd syscall or retained device path.
#[inline(never)]
#[export]
unsafe extern "C" fn new_userfaultfd(flags: c_int) -> c_int {
    record(Stage::Create);
    if injected_failure(Stage::Create) {
        return ENOMEM;
    }
    let allowed = bindings::UFFD_SHARED_FCNTL_FLAGS | bindings::UFFD_USER_MODE_ONLY;
    if flags & !(allowed as c_int) != 0 {
        return EINVAL;
    }

    let mm = current_mm();
    if mm.is_null() {
        return ENODEV;
    }

    let ctx = ctx_alloc();
    if ctx.is_null() {
        return ENOMEM;
    }

    // SAFETY: The slab allocation is unpublished and exclusively owned.
    unsafe {
        (*ctx).flags = flags as c_uint;
        (*ctx).features = 0;
        (*ctx).released = false;
        (*ctx).mm = mm;
        init_ref(ctx);
        init_map_lock(ctx);
        init_mmap_changing(ctx);
    }

    record(Stage::Publish);
    if injected_failure(Stage::Publish) {
        // SAFETY: No fd or mm reference was taken.
        unsafe { ctx_free(ctx) };
        return ENOMEM;
    }

    // SAFETY: The context is fully initialized and unpublished.
    let file = unsafe { file_create(ctx, flags) };
    // SAFETY: The helper accepts either a live file or an error pointer.
    let file_error = unsafe { file_error(file) };
    if file_error != 0 {
        // SAFETY: File creation did not take ownership of the context.
        unsafe { ctx_free(ctx) };
        return file_error;
    }

    // SAFETY: The file is live and owns the only context reference path.
    unsafe {
        file_mark_nowait(file);
        mm_grab(ctx);
    }
    // SAFETY: The publication helper consumes the live file on every path.
    unsafe { file_publish(file, flags) }
}

/// Acquires one internal userfaultfd context reference.
///
/// # Safety
///
/// `ctx` must own a live reference.
#[export]
unsafe extern "C" fn userfaultfd_ctx_get(ctx: *mut Context) {
    if !ctx.is_null() {
        // SAFETY: The caller holds a live context reference.
        unsafe { ref_inc(ctx) };
    }
}

/// Releases one internal userfaultfd context reference.
///
/// # Safety
///
/// The caller must own one live context reference.
#[export]
unsafe extern "C" fn userfaultfd_ctx_put(ctx: *mut Context) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: The caller transfers one live reference.
    if unsafe { ref_tryput(ctx) } {
        // SAFETY: No new user can acquire the final context.
        unsafe {
            warn_waitqueues(ctx);
            mm_drop(ctx);
            ctx_free(ctx);
        }
    }
}

/// Returns the current feature word.
///
/// # Safety
///
/// `ctx` must be live for the duration of this read.
#[export]
unsafe extern "C" fn userfaultfd_features(ctx: *mut Context) -> c_uint {
    features(ctx)
}

/// Checks whether UFFDIO_API completed.
///
/// # Safety
///
/// `ctx` must be live for the duration of this read.
#[export]
unsafe extern "C" fn userfaultfd_is_initialized(ctx: *mut Context) -> bool {
    is_initialized(ctx)
}

/// Checks whether write-protect asynchronous mode is active.
///
/// # Safety
///
/// A non-null `ctx` must be live for the duration of this read.
#[export]
unsafe extern "C" fn userfaultfd_wp_async_ctx(ctx: *mut Context) -> bool {
    !ctx.is_null() && features(ctx) & bindings::UFFD_FEATURE_WP_ASYNC != 0
}

/// Checks whether read-write-protect asynchronous mode is active.
///
/// # Safety
///
/// A non-null `ctx` must be live for the duration of this read.
#[export]
unsafe extern "C" fn userfaultfd_rwp_async_ctx(ctx: *mut Context) -> bool {
    !ctx.is_null() && features(ctx) & bindings::UFFD_FEATURE_RWP_ASYNC != 0
}

/// Negotiates and publishes the userfaultfd API feature set.
///
/// # Safety
///
/// `ctx` must be live and `arg` must identify its userspace request buffer.
#[inline(never)]
#[export]
unsafe extern "C" fn userfaultfd_api(ctx: *mut Context, arg: c_ulong) -> c_int {
    record(Stage::Api);
    if injected_failure(Stage::Api) {
        return EIO;
    }
    if ctx.is_null() || arg == 0 {
        return EFAULT;
    }

    // SAFETY: The ABI value is fully initialized by the helper.
    let mut api: UffdioApi = unsafe { core::mem::zeroed() };
    // SAFETY: The caller supplies the retained userspace API buffer.
    if unsafe { api_copy_from(&mut api, arg) } != 0 {
        return EFAULT;
    }

    if api.api != u64::from(bindings::RUST_USERFAULTFD_API) {
        return api_error(arg, EINVAL);
    }

    let mut requested = api.features;
    if requested & u64::from(bindings::UFFD_FEATURE_EVENT_FORK) != 0 && !capable_ptrace() {
        return api_error(arg, EPERM);
    }

    if requested & u64::from(bindings::UFFD_FEATURE_WP_ASYNC) != 0 {
        requested |= u64::from(bindings::UFFD_FEATURE_WP_UNPOPULATED);
    }

    if requested & u64::from(bindings::UFFD_FEATURE_RWP_ASYNC) != 0
        && requested & u64::from(bindings::UFFD_FEATURE_RWP) == 0
    {
        return api_error(arg, EINVAL);
    }

    api.features = available_features();
    if requested & !api.features != 0 {
        return api_error(arg, EINVAL);
    }
    api.ioctls = bindings::RUST_USERFAULTFD_API_IOCTLS as u64;

    // SAFETY: The successful response is copied to the same user buffer.
    if unsafe { api_copy_to(&mut api, arg) } != 0 {
        return EFAULT;
    }

    let context_features = context_features(requested);
    // SAFETY: The feature word starts at zero and this is the only initializer.
    if unsafe { cmpxchg_features(ctx, 0, context_features) } != 0 {
        return api_error(arg, EINVAL);
    }
    0
}

/// Releases the fd after removing registrations and waking all waiters.
///
/// # Safety
///
/// This entry is called through the retained file operations table.
#[inline(never)]
#[export]
unsafe extern "C" fn userfaultfd_release(_inode: *mut Inode, file: *mut File) -> c_int {
    if file.is_null() {
        return 0;
    }
    // SAFETY: The file owns a userfaultfd context in private data.
    let ctx = unsafe { (*file).private_data.cast::<Context>() };
    if ctx.is_null() {
        return 0;
    }
    record(Stage::Release);

    // SAFETY: The file owns the initial context reference.
    unsafe {
        mark_released(ctx);
        release_all(ctx);
        wake_faults_all(ctx);
        wake_events(ctx);
        wake_poll_hup(ctx);
        userfaultfd_ctx_put(ctx);
    }
    0
}

/// Reports current fd and waitqueue readiness.
///
/// # Safety
///
/// This entry is called through the retained file operations table.
#[export]
unsafe extern "C" fn userfaultfd_poll(file: *mut File, wait: *mut PollTable) -> PollResult {
    if file.is_null() {
        return EPOLLERR;
    }
    // SAFETY: The file owns a userfaultfd context in private data.
    let ctx = unsafe { (*file).private_data.cast::<Context>() };
    if ctx.is_null() {
        return EPOLLERR;
    }

    // SAFETY: The file and context are live during poll.
    unsafe { poll_wait(file, ctx, wait) };
    if !is_initialized(ctx) || !file_nonblock(file) {
        return EPOLLERR;
    }

    poll_memory_barrier();
    if fault_pending_active(ctx) || event_active(ctx) {
        EPOLLIN
    } else {
        0
    }
}

/// Dispatches one userfaultfd ioctl after the initialization gate.
///
/// # Safety
///
/// This entry is called through the retained file operations table.
#[export]
unsafe extern "C" fn userfaultfd_ioctl(file: *mut File, cmd: c_uint, arg: c_ulong) -> c_long {
    if file.is_null() {
        return EINVAL as c_long;
    }
    // SAFETY: The file owns a userfaultfd context in private data.
    let ctx = unsafe { (*file).private_data.cast::<Context>() };
    if ctx.is_null() {
        return EINVAL as c_long;
    }

    // SAFETY: The helper decodes the retained ioctl ABI without dispatching.
    let kind = unsafe { bindings::rust_helper_userfaultfd_ioctl_kind(cmd) };
    let is_api = kind == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_API;
    if !is_api && !is_initialized(ctx) {
        return EINVAL as c_long;
    }

    // SAFETY: Each helper receives the live context and its original ABI arg.
    (unsafe {
        match kind {
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_API => {
                userfaultfd_api(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_REGISTER => {
                bindings::rust_helper_userfaultfd_register(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_UNREGISTER => {
                bindings::rust_helper_userfaultfd_unregister(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_WAKE => {
                bindings::rust_helper_userfaultfd_wake(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_COPY => {
                bindings::rust_helper_userfaultfd_copy(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_ZEROPAGE => {
                bindings::rust_helper_userfaultfd_zeropage(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_MOVE => {
                bindings::rust_helper_userfaultfd_move(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_WRITEPROTECT => {
                bindings::rust_helper_userfaultfd_writeprotect(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_CONTINUE => {
                bindings::rust_helper_userfaultfd_continue(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_POISON => {
                bindings::rust_helper_userfaultfd_poison(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_RWPROTECT => {
                bindings::rust_helper_userfaultfd_rwprotect(ctx, arg)
            }
            x if x == bindings::rust_userfaultfd_ioctl_kind_RUST_USERFAULTFD_IOCTL_SET_MODE => {
                bindings::rust_helper_userfaultfd_set_mode(ctx, arg)
            }
            _ => EINVAL,
        }
    }) as c_long
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_userfaultfd_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_userfaultfd_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_userfaultfd_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_userfaultfd_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_USERFAULTFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_userfaultfd_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    record(match stage {
        bindings::RUST_USERFAULTFD_TEST_STAGE_CREATE => Stage::Create,
        bindings::RUST_USERFAULTFD_TEST_STAGE_PUBLISH => Stage::Publish,
        bindings::RUST_USERFAULTFD_TEST_STAGE_API => Stage::Api,
        _ => Stage::Release,
    });
    inject_index(stage)
}
