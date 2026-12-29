// SPDX-License-Identifier: GPL-2.0

//! Native dynamic POSIX clock lifetime and ABI state machine.
//!
//! Rust directly defines registration, unregistration, the dynamic clock
//! character-device file operations, and the four POSIX clock callbacks. C
//! helpers retain the shared layouts, locking, device and file primitives,
//! allocation, time validation, and driver callback ABI.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

type File = bindings::file;
type Inode = bindings::inode;
type PosixClock = bindings::posix_clock;
type PosixContext = bindings::posix_clock_context;
type TimeSpec = bindings::timespec64;
type Timex = bindings::__kernel_timex;
type IoctlCommand = c_uint;
type Device = bindings::device;

const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EACCES: c_int = -(bindings::EACCES as c_int);
const ENOTTY: c_int = -(bindings::ENOTTY as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const EPOLLERR: c_uint = 0x008;
// `FMODE_WRITE` is a file-layout ABI bit inherited from the public file API.
const FMODE_WRITE: c_uint = 1 << 1;

const FAILURE_REGISTER_ADD: c_uint = bindings::RUST_POSIX_CLOCK_FAILURE_REGISTER_ADD as c_uint;
const FAILURE_OPEN_ALLOC: c_uint = bindings::RUST_POSIX_CLOCK_FAILURE_OPEN_ALLOC as c_uint;
const FAILURE_OPEN_DEVICE_REF: c_uint =
    bindings::RUST_POSIX_CLOCK_FAILURE_OPEN_DEVICE_REF as c_uint;
const FAILURE_OPEN_PUBLISH: c_uint = bindings::RUST_POSIX_CLOCK_FAILURE_OPEN_PUBLISH as c_uint;
const FAILURE_DESCRIPTOR_LOOKUP: c_uint =
    bindings::RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_LOOKUP as c_uint;
const FAILURE_DESCRIPTOR_CALLBACK: c_uint =
    bindings::RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_CALLBACK as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    RegisterEntry = 0,
    RegisterInit,
    RegisterAdd,
    RegisterPublished,
    RegisterFailure,
    UnregisterEntry,
    UnregisterRemoved,
    UnregisterZombie,
    UnregisterReleased,
    OpenEntry,
    OpenGuardAcquired,
    OpenZombieRejected,
    OpenAllocated,
    OpenCallback,
    OpenCallbackFailure,
    OpenDeviceRef,
    OpenRollbackDeviceRef,
    OpenPublished,
    FileEntry,
    FileGuardAcquired,
    FileGuardRejected,
    FileCallback,
    FileGuardReleased,
    ReleaseEntry,
    ReleaseCallback,
    ReleaseDevicePut,
    ReleaseFreed,
    DescriptorEntry,
    DescriptorFileRef,
    DescriptorClockGuard,
    DescriptorCallback,
    DescriptorGuardReleased,
    DescriptorFileReleased,
    #[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
    FailureInjected,
}

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; 34] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
#[inline(always)]
fn record(stage: Stage) {
    if let Some(counter) = STAGE_COUNTS.get(stage as usize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST))]
#[inline(always)]
fn record(_stage: Stage) {}

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
#[inline(always)]
fn take_failure(failure: c_uint) -> bool {
    let armed =
        NEXT_FAILURE.compare_exchange(failure, u32::MAX, Ordering::AcqRel, Ordering::Relaxed);
    if armed.is_ok() {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        record(Stage::FailureInjected);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST))]
#[inline(always)]
fn take_failure(_failure: c_uint) -> bool {
    false
}

/// Acquires a dynamic clock read guard and reports whether the clock is live.
///
/// # Safety
///
/// `file` must be an open POSIX clock file whose published context and clock
/// remain live for the duration of this call.
unsafe fn acquire_clock_read(file: *mut File) -> *mut PosixClock {
    // SAFETY: The caller guarantees live file storage and its published
    // context pointer for this lookup.
    let private = unsafe { (*file).private_data };
    if private.is_null() {
        return core::ptr::null_mut();
    }
    let context = private.cast::<PosixContext>();
    // SAFETY: The published context is live and stores the clock pointer.
    let clk = unsafe { (*context).clk };
    // SAFETY: `file` owns a published context whose clock remains live through
    // the associated device reference.
    unsafe { bindings::rust_helper_posix_clock_rwsem_down_read(clk) };
    record(Stage::FileGuardAcquired);
    // SAFETY: The acquired read guard keeps the clock live for this check.
    if !unsafe { (*clk).zombie } {
        clk
    } else {
        record(Stage::FileGuardRejected);
        // SAFETY: This read guard was acquired above.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        core::ptr::null_mut()
    }
}

/// Releases one matching dynamic clock read guard.
///
/// # Safety
///
/// `clk` must identify the live clock for a read guard acquired by this path,
/// and this call must release that guard exactly once.
unsafe fn release_clock_read(clk: *mut PosixClock) {
    // SAFETY: The caller acquired the matching read guard.
    unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
    record(Stage::FileGuardReleased);
}

/// Registers a dynamic POSIX clock and publishes its device identity.
///
/// # Safety
///
/// `clk` and `dev` must identify initialized, live storage. Registration for
/// one clock must be serialized by the caller until it completes.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_register(
    clk: *mut PosixClock,
    dev: *mut Device,
) -> c_int {
    record(Stage::RegisterEntry);
    // SAFETY: The caller supplied initialized clock storage.
    unsafe { bindings::rust_helper_posix_clock_rwsem_init(clk) };
    // SAFETY: The same live clock supplies the embedded cdev storage.
    unsafe { bindings::rust_helper_posix_clock_cdev_init(clk) };
    record(Stage::RegisterInit);

    record(Stage::RegisterAdd);
    let error = if take_failure(FAILURE_REGISTER_ADD) {
        record(Stage::RegisterFailure);
        ENOMEM
    } else {
        // SAFETY: The caller supplied the initialized device intended for this
        // clock; the helper preserves the cdev/device add primitive.
        let add_error = unsafe { bindings::rust_helper_posix_clock_device_add(clk, dev) };
        if add_error != 0 {
            record(Stage::RegisterFailure);
            // SAFETY: The original diagnostic receives the same live device.
            unsafe { bindings::rust_helper_posix_clock_report_add_failure(dev) };
        }
        add_error
    };
    if error != 0 {
        return error;
    }

    // SAFETY: Successful device publication is the only path that transfers
    // the module owner and device pointer into this clock instance.
    unsafe {
        (*clk).cdev.owner = (*clk).ops.owner;
        (*clk).dev = dev;
    }
    record(Stage::RegisterPublished);
    0
}

/// Unregisters a dynamic POSIX clock and publishes its zombie state.
///
/// # Safety
///
/// `clk` must be a live clock successfully passed to
/// `posix_clock_register()`, and this call must be the matching unregister.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_unregister(clk: *mut PosixClock) {
    record(Stage::UnregisterEntry);
    // SAFETY: The clock is registered and its embedded cdev is live.
    unsafe { bindings::rust_helper_posix_clock_device_del(clk) };
    record(Stage::UnregisterRemoved);

    // SAFETY: The device remains live until the final registration reference
    // is dropped after zombie publication.
    unsafe { bindings::rust_helper_posix_clock_rwsem_down_write(clk) };
    // SAFETY: The write guard excludes every established reader, and no new
    // reader may observe the zombie state before this publication.
    unsafe { (*clk).zombie = true };
    record(Stage::UnregisterZombie);
    // SAFETY: This unlocks the write guard acquired above.
    unsafe { bindings::rust_helper_posix_clock_rwsem_up_write(clk) };

    // SAFETY: Successful registration owns this one reference, and open
    // contexts retain independent references until release.
    unsafe { bindings::rust_helper_posix_clock_device_put((*clk).dev) };
    record(Stage::UnregisterReleased);
}

/// Reads from an open dynamic POSIX clock.
///
/// # Safety
///
/// `file` must identify an open POSIX clock file for the duration of the call.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_read(
    file: *mut File,
    buf: *mut u8,
    count: usize,
    _ppos: *mut i64,
) -> isize {
    record(Stage::FileEntry);
    // SAFETY: The caller supplied an open file whose context and clock are
    // live until this callback returns.
    let clk = unsafe { acquire_clock_read(file) };
    if clk.is_null() {
        return ENODEV as isize;
    }
    // SAFETY: `clk` is live under the acquired read guard, and a non-null
    // private-data field identifies the published context.
    let context = unsafe { (*file).private_data.cast::<PosixContext>() };
    // SAFETY: The live clock and its read guard make the operation field
    // stable for this optional-callback test.
    let error = if unsafe { (*clk).ops.read.is_some() } {
        record(Stage::FileCallback);
        // SAFETY: The callback ABI points to the installed driver operation.
        // The original C implementation converts its ssize_t result through an
        // int temporary before returning it.
        (unsafe {
            bindings::rust_helper_posix_clock_invoke_read(context, (*file).f_flags, buf, count)
        }) as c_int
    } else {
        EINVAL
    };
    // SAFETY: The matching read guard remains held after the callback returns.
    unsafe { release_clock_read(clk) };
    error as isize
}

/// Polls an open dynamic POSIX clock.
///
/// # Safety
///
/// `file` and `wait` must obey the file-operation callback contract.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_poll(
    file: *mut File,
    wait: *mut bindings::poll_table,
) -> c_uint {
    record(Stage::FileEntry);
    // SAFETY: The caller supplied an open POSIX clock file.
    let clk = unsafe { acquire_clock_read(file) };
    if clk.is_null() {
        return EPOLLERR;
    }
    // SAFETY: `clk` is live under the acquired read guard, and a non-null
    // private-data field identifies the published context.
    let context = unsafe { (*file).private_data.cast::<PosixContext>() };
    // SAFETY: The live clock and its read guard make the operation field
    // stable for this optional-callback test.
    let result = if unsafe { (*clk).ops.poll.is_some() } {
        record(Stage::FileCallback);
        // SAFETY: The poll callback receives the same live arguments as the
        // original call through the file-operation table.
        unsafe { bindings::rust_helper_posix_clock_invoke_poll(context, file, wait) }
    } else {
        0
    };
    // SAFETY: The matching read guard remains held after the callback returns.
    unsafe { release_clock_read(clk) };
    result
}

/// Performs an ioctl on an open dynamic POSIX clock.
///
/// # Safety
///
/// `file` must identify an open POSIX clock file and `arg` must obey the
/// selected driver command's existing ABI.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_ioctl(
    file: *mut File,
    cmd: IoctlCommand,
    arg: usize,
) -> isize {
    record(Stage::FileEntry);
    // SAFETY: The caller supplied an open POSIX clock file.
    let clk = unsafe { acquire_clock_read(file) };
    if clk.is_null() {
        return ENODEV as isize;
    }
    // SAFETY: `clk` is live under the acquired read guard, and a non-null
    // private-data field identifies the published context.
    let context = unsafe { (*file).private_data.cast::<PosixContext>() };
    // SAFETY: The live clock and its read guard make the operation field
    // stable for this optional-callback test.
    let error = if unsafe { (*clk).ops.ioctl.is_some() } {
        record(Stage::FileCallback);
        // SAFETY: The original ioctl implementation converts the callback's
        // long result through an int temporary before returning it.
        (unsafe { bindings::rust_helper_posix_clock_invoke_ioctl(context, cmd, arg) }) as c_int
    } else {
        ENOTTY
    };
    // SAFETY: The matching read guard remains held after the callback returns.
    unsafe { release_clock_read(clk) };
    error as isize
}

/// Opens a dynamic POSIX clock file and publishes its context.
///
/// # Safety
///
/// `inode` must embed the registered clock's cdev, and `file` must be live
/// writable file storage whose private-data field is not yet published.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_open(inode: *mut Inode, file: *mut File) -> c_int {
    record(Stage::OpenEntry);
    // SAFETY: The inode's cdev is embedded in the registered clock layout.
    let clk = unsafe { bindings::rust_helper_posix_clock_from_inode(inode) };
    // SAFETY: Registration remains live at least through its caller's
    // serialization or until the matching device removal.
    unsafe { bindings::rust_helper_posix_clock_rwsem_down_read(clk) };
    record(Stage::OpenGuardAcquired);
    // SAFETY: The read guard makes the clock's zombie field stable here.
    if unsafe { (*clk).zombie } {
        record(Stage::OpenZombieRejected);
        // SAFETY: This releases the read guard acquired above.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        return ENODEV;
    }

    if take_failure(FAILURE_OPEN_ALLOC) {
        record(Stage::OpenCallbackFailure);
        // SAFETY: This releases the read guard acquired above.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        return ENOMEM;
    }
    // SAFETY: The helper allocates one zeroed context for this open call.
    let context = unsafe { bindings::rust_helper_posix_clock_alloc_context() };
    if context.is_null() {
        record(Stage::OpenCallbackFailure);
        // SAFETY: This releases the read guard acquired above.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        return ENOMEM;
    }
    // SAFETY: Both pointers come from live open and clock storage.
    unsafe {
        (*context).clk = clk;
        (*context).fp = file;
    }
    record(Stage::OpenAllocated);

    // SAFETY: The acquired read guard makes the optional callback field stable.
    if unsafe { (*clk).ops.open.is_some() } {
        record(Stage::OpenCallback);
        // SAFETY: The context is initialized before the optional driver open
        // callback receives it and its mode.
        let open_error =
            unsafe { bindings::rust_helper_posix_clock_invoke_open(context, (*file).f_mode) };
        if open_error != 0 {
            record(Stage::OpenCallbackFailure);
            // SAFETY: A failed open callback returns ownership of the
            // unpublished context to this rollback path.
            unsafe { bindings::rust_helper_posix_clock_free_context(context) };
            // SAFETY: No device reference was acquired before this callback.
            unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
            return open_error;
        }
    }

    if take_failure(FAILURE_OPEN_DEVICE_REF) {
        record(Stage::OpenCallbackFailure);
        // A successful driver open owns any driver-private state until its
        // matching release callback. Undo that callback before freeing the
        // unpublished context when the simulated device-reference step fails.
        // SAFETY: The clock and initialized context remain live and unpublished
        // while the optional release callback is present.
        if unsafe { (*clk).ops.release.is_some() } {
            // SAFETY: The present callback receives the live open context and
            // restores any driver-private state created by the successful open.
            let _ = unsafe { bindings::rust_helper_posix_clock_invoke_release(context) };
        }
        // SAFETY: The context is unpublished and still owned by this path.
        unsafe { bindings::rust_helper_posix_clock_free_context(context) };
        // SAFETY: The matching clock read guard is still held.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        return ENOMEM;
    }

    // SAFETY: A successful driver open transfers one device reference to the
    // context until the matching release callback.
    unsafe { bindings::rust_helper_posix_clock_device_get((*clk).dev) };
    record(Stage::OpenDeviceRef);

    if take_failure(FAILURE_OPEN_PUBLISH) {
        record(Stage::OpenRollbackDeviceRef);
        // The driver open already succeeded. Preserve normal release ordering
        // by undoing driver-private state before dropping the device reference
        // and freeing the still-unpublished context.
        // SAFETY: The clock and initialized context remain live and unpublished
        // while the optional release callback is present.
        if unsafe { (*clk).ops.release.is_some() } {
            // SAFETY: The present callback receives the live open context and
            // restores any driver-private state created by the successful open.
            let _ = unsafe { bindings::rust_helper_posix_clock_invoke_release(context) };
        }
        // SAFETY: The device reference was acquired above and the context has
        // not been published to the file.
        unsafe { bindings::rust_helper_posix_clock_device_put((*clk).dev) };
        // SAFETY: The unpublished context is owned by this rollback path.
        unsafe { bindings::rust_helper_posix_clock_free_context(context) };
        // SAFETY: The matching read guard remains held.
        unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
        return ENOMEM;
    }

    // SAFETY: Only the final success path publishes the context into the
    // caller-owned file, after both the callback and device reference succeed.
    unsafe { (*file).private_data = context.cast() };
    record(Stage::OpenPublished);
    // SAFETY: This releases the read guard after context publication.
    unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(clk) };
    0
}

/// Releases one dynamic POSIX clock file context.
///
/// # Safety
///
/// `file` must own one successfully opened context, and this call must be its
/// matching VFS release operation.
#[export]
pub(crate) unsafe extern "C" fn posix_clock_release(_inode: *mut Inode, file: *mut File) -> c_int {
    record(Stage::ReleaseEntry);
    // SAFETY: The caller guarantees live file storage for this release.
    let private = unsafe { (*file).private_data };
    if private.is_null() {
        return ENODEV;
    }
    let context = private.cast::<PosixContext>();
    // SAFETY: A non-null published context stores its live clock pointer.
    let clk = unsafe { (*context).clk };
    let mut error = 0;
    // SAFETY: The clock remains live through its device reference and the
    // optional callback field is stable for this release.
    if unsafe { (*clk).ops.release.is_some() } {
        record(Stage::ReleaseCallback);
        // SAFETY: The context and clock remain live through this callback.
        error = unsafe { bindings::rust_helper_posix_clock_invoke_release(context) };
    }

    // SAFETY: The matching open acquired one device reference for this
    // context and the driver release callback has completed.
    unsafe { bindings::rust_helper_posix_clock_device_put((*clk).dev) };
    record(Stage::ReleaseDevicePut);
    // SAFETY: No callback or other path retains ownership of the context after
    // the device release above.
    unsafe { bindings::rust_helper_posix_clock_free_context(context) };
    // SAFETY: The file remains live until this release callback returns.
    unsafe { (*file).private_data = core::ptr::null_mut() };
    record(Stage::ReleaseFreed);
    error
}

struct ClockDesc {
    file: *mut File,
    clk: *mut PosixClock,
}

/// Acquires one dynamic clock descriptor and its clock read guard.
///
/// # Safety
///
/// `id` must be a clockid suitable for the retained file-descriptor conversion.
/// A returned descriptor owns both its file reference and clock read guard.
unsafe fn get_clock_desc(id: c_int) -> Result<ClockDesc, c_int> {
    record(Stage::DescriptorEntry);
    // SAFETY: The helper performs one fget() lookup for the supplied dynamic
    // clockid and returns an owned file reference or null.
    let file = unsafe { bindings::rust_helper_posix_clock_get_file(id) };
    if file.is_null() {
        return Err(EINVAL);
    }
    record(Stage::DescriptorFileRef);

    if take_failure(FAILURE_DESCRIPTOR_LOOKUP) {
        // SAFETY: This releases the file reference acquired above.
        unsafe { bindings::rust_helper_posix_clock_file_put(file) };
        return Err(ENOMEM);
    }

    // SAFETY: The helper retains the original file-operation identity check
    // and reads the private-data publication together with that identity.
    if !unsafe { bindings::rust_helper_posix_clock_is_clock_file(file) } {
        // SAFETY: This releases the file reference after the failed identity
        // check and before returning.
        unsafe { bindings::rust_helper_posix_clock_file_put(file) };
        return Err(EINVAL);
    }

    // SAFETY: The validated file owns a published clock context for as long
    // as the file reference remains held.
    let clk = unsafe { acquire_clock_read(file) };
    if clk.is_null() {
        // SAFETY: No clock guard remains when zombie state rejected the file;
        // only the owned file reference is left to release.
        unsafe { bindings::rust_helper_posix_clock_file_put(file) };
        return Err(ENODEV);
    }
    record(Stage::DescriptorClockGuard);
    Ok(ClockDesc { file, clk })
}

/// Releases both guards owned by a validated dynamic clock descriptor.
///
/// # Safety
///
/// `desc` must own a matching file reference and clock read guard and must be
/// passed here exactly once.
unsafe fn put_clock_desc(desc: &ClockDesc) {
    // SAFETY: The descriptor owns the matching clock read guard.
    unsafe { bindings::rust_helper_posix_clock_rwsem_up_read(desc.clk) };
    record(Stage::DescriptorGuardReleased);
    // SAFETY: The descriptor owns the matching fget() file reference.
    unsafe { bindings::rust_helper_posix_clock_file_put(desc.file) };
    record(Stage::DescriptorFileReleased);
}

/// Exercises the descriptor callback failure point and releases its guards.
///
/// # Safety
///
/// `desc` must own both descriptor guards for the current test configuration.
unsafe fn descriptor_callback_failure(desc: &ClockDesc) -> Result<(), c_int> {
    if !take_failure(FAILURE_DESCRIPTOR_CALLBACK) {
        return Ok(());
    }
    // SAFETY: Both guards are owned by the validated descriptor.
    unsafe { put_clock_desc(desc) };
    Err(ENOMEM)
}

/// Adjusts a dynamic POSIX clock through its file-backed clockid.
///
/// # Safety
///
/// `tx` must point to live writable timex storage accepted by the existing
/// clock_adjtime ABI.
#[export]
pub(crate) unsafe extern "C" fn pc_clock_adjtime(id: c_int, tx: *mut Timex) -> c_int {
    // SAFETY: The helper owns the complete dynamic clock descriptor acquisition.
    let desc = match unsafe { get_clock_desc(id) } {
        Ok(desc) => desc,
        Err(error) => return error,
    };
    // SAFETY: The validated descriptor owns live file and timex operands.
    if unsafe { (*tx).modes != 0 && ((*desc.file).f_mode & FMODE_WRITE) == 0 } {
        // SAFETY: The descriptor guards remain owned on this error path.
        unsafe { put_clock_desc(&desc) };
        return EACCES;
    }
    // SAFETY: The descriptor guards remain held across every descriptor
    // failure injection check.
    if let Err(error) = unsafe { descriptor_callback_failure(&desc) } {
        return error;
    }
    record(Stage::DescriptorCallback);
    // SAFETY: The held clock guard makes the optional callback field stable.
    let error = if unsafe { (*desc.clk).ops.clock_adjtime.is_some() } {
        // SAFETY: The optional callback receives its unchanged clock and
        // timespec ABI operands under the retained clock guard.
        unsafe { bindings::rust_helper_posix_clock_invoke_adjtime(desc.clk, tx) }
    } else {
        EOPNOTSUPP
    };
    // SAFETY: The driver callback completed before both descriptor guards are
    // released in the original clock/file order.
    unsafe { put_clock_desc(&desc) };
    error
}

/// Reads a dynamic POSIX clock time through its file-backed clockid.
///
/// # Safety
///
/// `ts` must point to live writable timespec storage.
#[export]
pub(crate) unsafe extern "C" fn pc_clock_gettime(id: c_int, ts: *mut TimeSpec) -> c_int {
    // SAFETY: The helper owns the complete dynamic clock descriptor acquisition.
    let desc = match unsafe { get_clock_desc(id) } {
        Ok(desc) => desc,
        Err(error) => return error,
    };
    // SAFETY: Both descriptor guards are held at this callback failure point.
    if let Err(error) = unsafe { descriptor_callback_failure(&desc) } {
        return error;
    }
    record(Stage::DescriptorCallback);
    // SAFETY: The held clock guard makes the optional callback field stable.
    let error = if unsafe { (*desc.clk).ops.clock_gettime.is_some() } {
        // SAFETY: The optional callback receives its unchanged operands.
        unsafe { bindings::rust_helper_posix_clock_invoke_gettime(desc.clk, ts) }
    } else {
        EOPNOTSUPP
    };
    // SAFETY: The callback completed before guard release.
    unsafe { put_clock_desc(&desc) };
    error
}

/// Reads a dynamic POSIX clock resolution through its file-backed clockid.
///
/// # Safety
///
/// `ts` must point to live writable timespec storage.
#[export]
pub(crate) unsafe extern "C" fn pc_clock_getres(id: c_int, ts: *mut TimeSpec) -> c_int {
    // SAFETY: The helper owns the complete dynamic clock descriptor acquisition.
    let desc = match unsafe { get_clock_desc(id) } {
        Ok(desc) => desc,
        Err(error) => return error,
    };
    // SAFETY: Both descriptor guards are held at this callback failure point.
    if let Err(error) = unsafe { descriptor_callback_failure(&desc) } {
        return error;
    }
    record(Stage::DescriptorCallback);
    // SAFETY: The held clock guard makes the optional callback field stable.
    let error = if unsafe { (*desc.clk).ops.clock_getres.is_some() } {
        // SAFETY: The optional callback receives its unchanged operands.
        unsafe { bindings::rust_helper_posix_clock_invoke_getres(desc.clk, ts) }
    } else {
        EOPNOTSUPP
    };
    // SAFETY: The callback completed before guard release.
    unsafe { put_clock_desc(&desc) };
    error
}

/// Sets a dynamic POSIX clock time through its file-backed clockid.
///
/// # Safety
///
/// `ts` must point to live timespec storage accepted by the existing clock
/// settime ABI.
#[export]
pub(crate) unsafe extern "C" fn pc_clock_settime(id: c_int, ts: *const TimeSpec) -> c_int {
    // SAFETY: The caller supplied the retained time validation operand.
    if !unsafe { bindings::rust_helper_posix_clock_timespec_valid(ts) } {
        return EINVAL;
    }
    // SAFETY: The helper owns the complete dynamic clock descriptor acquisition.
    let desc = match unsafe { get_clock_desc(id) } {
        Ok(desc) => desc,
        Err(error) => return error,
    };
    // SAFETY: The validated descriptor owns a live file whose mode remains
    // stable while both descriptor guards are held.
    if unsafe { ((*desc.file).f_mode & FMODE_WRITE) == 0 } {
        // SAFETY: The descriptor guards remain owned on this error path.
        unsafe { put_clock_desc(&desc) };
        return EACCES;
    }
    // SAFETY: Both descriptor guards are held at this callback failure point.
    if let Err(error) = unsafe { descriptor_callback_failure(&desc) } {
        return error;
    }
    record(Stage::DescriptorCallback);
    // SAFETY: The held clock guard makes the optional callback field stable.
    let error = if unsafe { (*desc.clk).ops.clock_settime.is_some() } {
        // SAFETY: The optional callback receives its unchanged operands.
        unsafe { bindings::rust_helper_posix_clock_invoke_settime(desc.clk, ts) }
    } else {
        EOPNOTSUPP
    };
    // SAFETY: The callback completed before guard release.
    unsafe { put_clock_desc(&desc) };
    error
}

#[cfg(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native dynamic POSIX clock test observations.
    #[export]
    pub(crate) extern "C" fn rust_posix_clock_state_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native dynamic POSIX clock stage count.
    #[export]
    pub(crate) extern "C" fn rust_posix_clock_state_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native dynamic POSIX clock failures.
    #[export]
    pub(crate) extern "C" fn rust_posix_clock_state_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native dynamic POSIX clock failure point.
    #[export]
    pub(crate) extern "C" fn rust_posix_clock_state_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
