// SPDX-License-Identifier: GPL-2.0-only

//! Native superblock synchronization state.
//!
//! Rust owns read-only admission, two-phase metadata synchronization,
//! block-device synchronization, global and per-type superblock traversal,
//! passive and active lock ordering, emergency work lifecycle, rollback, and
//! completion. C retains writeback, block-device, workqueue, superblock-list,
//! lock, refcount, callback, diagnostic, and complete fallback boundaries.

#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_void};
use core::ptr;
use macros::export;

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type FileSystemType = bindings::file_system_type;
type SuperBlock = bindings::super_block;
type WorkStruct = bindings::work_struct;

type SuperCallback = Option<unsafe extern "C" fn(*mut SuperBlock, *mut c_void)>;

const STAGE_ENTRY: u32 = bindings::RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SUPERBLOCK_SYNC_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SUPERBLOCK_SYNC_TEST_STAGE_COMPLETE;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    SyncFilesystem = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM,
    IterateSupers = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS,
    IterateSupersType = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS_TYPE,
    KsysSync = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_KSYS_SYNC,
    EmergencySync = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_EMERGENCY_SYNC,
}

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SUPERBLOCK_SYNC_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32
    {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

/// Resets all KUnit state.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

/// Selects task isolation and capture state for the KUnit harness.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops records for the current KUnit task.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_super_sync_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Runs the common callback while a superblock is held under the shared lock.
unsafe fn invoke_super_callback(
    superblock: *mut SuperBlock,
    callback: SuperCallback,
    arg: *mut c_void,
) {
    if let Some(callback) = callback {
        // SAFETY: The iterator owns the required superblock lock and lifetime.
        unsafe { callback(superblock, arg) };
    }
}

/// Iterates over the global superblock list.
///
/// # Safety
///
/// `callback` and `arg` must remain valid for every callback invocation. The
/// caller must not hold the global superblock lock.
unsafe fn iterate_supers_internal(callback: SuperCallback, arg: *mut c_void) {
    // SAFETY: The caller does not hold the global superblock lock.
    unsafe { bindings::rust_helper_super_sync_lock_global() };
    // SAFETY: The global lock protects the superblock list.
    let mut superblock = unsafe { bindings::rust_helper_super_sync_global_first() };
    let mut previous: *mut SuperBlock = ptr::null_mut();

    while !superblock.is_null() {
        let retained = !unsafe { bindings::rust_helper_super_sync_is_dying(superblock) }
            && unsafe { bindings::rust_helper_super_sync_passive_get(superblock) };

        if retained {
            // SAFETY: This path acquired the global superblock lock and owns
            // one passive reference.
            unsafe { bindings::rust_helper_super_sync_unlock_global() };
            // SAFETY: The passive reference keeps this superblock and its
            // list node live while the global lock is released.
            let locked = unsafe { bindings::rust_helper_super_sync_lock_shared(superblock) };
            if locked {
                // SAFETY: The shared lock is held and the passive reference
                // keeps the superblock live.
                unsafe {
                    invoke_super_callback(superblock, callback, arg);
                    bindings::rust_helper_super_sync_unlock_shared(superblock);
                }
            }

            if !previous.is_null() {
                // SAFETY: The previous iteration transferred this passive
                // reference and the global lock is not held.
                unsafe {
                    bindings::rust_helper_super_sync_put(previous);
                }
            }
            previous = superblock;
            // SAFETY: The global lock protects iteration advancement.
            unsafe { bindings::rust_helper_super_sync_lock_global() };
        }

        // SAFETY: The global lock is held and the current passive reference,
        // when acquired, keeps the current list node live.
        superblock = unsafe { bindings::rust_helper_super_sync_global_next(superblock) };
    }

    // SAFETY: This path acquired the global superblock lock.
    unsafe { bindings::rust_helper_super_sync_unlock_global() };
    if !previous.is_null() {
        // SAFETY: This path owns the final retained passive reference and
        // does not hold the global lock.
        unsafe {
            bindings::rust_helper_super_sync_put(previous);
        }
    }
}

/// Iterates over one filesystem type's superblock list.
///
/// # Safety
///
/// `filesystem_type`, `callback`, and `arg` must remain valid for the call.
unsafe fn iterate_supers_type_internal(
    filesystem_type: *mut FileSystemType,
    callback: SuperCallback,
    arg: *mut c_void,
) {
    // SAFETY: The caller does not hold the global superblock lock.
    unsafe { bindings::rust_helper_super_sync_lock_global() };
    // SAFETY: The global lock protects the filesystem instance list.
    let mut superblock = unsafe { bindings::rust_helper_super_sync_type_first(filesystem_type) };
    let mut previous: *mut SuperBlock = ptr::null_mut();

    while !superblock.is_null() {
        if !unsafe { bindings::rust_helper_super_sync_is_dying(superblock) }
            && unsafe { bindings::rust_helper_super_sync_passive_get(superblock) }
        {
            // SAFETY: This path acquired the global superblock lock and owns
            // one passive reference.
            unsafe { bindings::rust_helper_super_sync_unlock_global() };
            // SAFETY: The passive reference keeps this superblock and its
            // instance-list node live while the global lock is released.
            if unsafe { bindings::rust_helper_super_sync_lock_shared(superblock) } {
                // SAFETY: The shared lock is held and the passive reference
                // keeps the superblock live.
                unsafe {
                    invoke_super_callback(superblock, callback, arg);
                    bindings::rust_helper_super_sync_unlock_shared(superblock);
                }
            }

            if !previous.is_null() {
                // SAFETY: The previous iteration transferred this passive
                // reference and the global lock is not held.
                unsafe {
                    bindings::rust_helper_super_sync_put(previous);
                }
            }
            previous = superblock;
            // SAFETY: The global lock protects iteration advancement.
            unsafe { bindings::rust_helper_super_sync_lock_global() };
        }

        // SAFETY: The global lock is held and the current passive reference,
        // when acquired, keeps the current instance-list node live.
        superblock = unsafe { bindings::rust_helper_super_sync_type_next(superblock) };
    }

    // SAFETY: This path acquired the global superblock lock.
    unsafe { bindings::rust_helper_super_sync_unlock_global() };
    if !previous.is_null() {
        // SAFETY: This path owns the final retained passive reference and
        // does not hold the global lock.
        unsafe {
            bindings::rust_helper_super_sync_put(previous);
        }
    }
}

/// Synchronizes inodes on one superblock.
///
/// # Safety
///
/// `superblock` must be a live superblock held under the required lock.
unsafe extern "C" fn sync_inodes_one_sb(superblock: *mut SuperBlock, _arg: *mut c_void) {
    if superblock.is_null() {
        return;
    }
    // SAFETY: The iterator holds the required superblock lock.
    if unsafe { bindings::rust_helper_super_sync_is_rdonly(superblock) } {
        return;
    }
    // SAFETY: The iterator holds the required superblock lock.
    unsafe { bindings::rust_helper_super_sync_inodes(superblock) };
}

/// Synchronizes metadata on one superblock.
///
/// # Safety
///
/// `superblock` must be a live locked superblock and `arg` must point to an
/// integer wait value.
unsafe extern "C" fn sync_fs_one_sb(superblock: *mut SuperBlock, arg: *mut c_void) {
    if superblock.is_null() || arg.is_null() {
        return;
    }
    // SAFETY: The iterator holds the required superblock lock.
    if unsafe { bindings::rust_helper_super_sync_is_rdonly(superblock) }
        || unsafe { bindings::rust_helper_super_sync_is_skip_sync(superblock) }
        || !unsafe { bindings::rust_helper_super_sync_has_sync_fs(superblock) }
    {
        return;
    }
    // SAFETY: The caller supplies a non-null pointer to an initialized wait
    // value for the duration of the callback.
    let wait = unsafe { ptr::read(arg.cast::<c_int>()) };
    // SAFETY: A filesystem sync callback exists and the superblock is locked.
    let _ = unsafe { bindings::rust_helper_super_sync_call_sync_fs(superblock, wait) };
}

/// Runs all synchronization phases performed by normal `sync()`.
///
/// # Safety
///
/// C global synchronization primitives must be initialized.
unsafe fn ksys_sync_internal() {
    let mut nowait: c_int = 0;
    let mut wait: c_int = 1;

    // SAFETY: This is the wakeup primitive for a normal global sync.
    unsafe { bindings::rust_helper_super_sync_wakeup_flushers() };
    // SAFETY: The callback is valid for a global superblock traversal.
    unsafe {
        iterate_supers_internal(Some(sync_inodes_one_sb), ptr::null_mut());
    }
    // SAFETY: The callback receives a live wait value during the traversal.
    unsafe {
        iterate_supers_internal(Some(sync_fs_one_sb), ptr::addr_of_mut!(nowait).cast());
    }
    // SAFETY: The callback receives a live wait value during the traversal.
    unsafe {
        iterate_supers_internal(Some(sync_fs_one_sb), ptr::addr_of_mut!(wait).cast());
    }
    // SAFETY: The block-device synchronization primitive is initialized.
    unsafe { bindings::rust_helper_super_sync_bdevs(false) };
    // SAFETY: The block-device synchronization primitive is initialized.
    unsafe { bindings::rust_helper_super_sync_bdevs(true) };
}

/// Runs the emergency synchronization work item.
///
/// # Safety
///
/// `work` must be a standalone work item allocated for this callback.
unsafe extern "C" fn do_sync_work(work: *mut WorkStruct) {
    let mut nowait: c_int = 0;
    let mut wait: c_int = 1;

    // SAFETY: The callback is valid for a global superblock traversal.
    unsafe {
        iterate_supers_internal(Some(sync_inodes_one_sb), ptr::null_mut());
    }
    // SAFETY: The callback receives a live wait value during the traversal.
    unsafe {
        iterate_supers_internal(Some(sync_fs_one_sb), ptr::addr_of_mut!(nowait).cast());
    }
    // SAFETY: The block-device synchronization primitive is initialized.
    unsafe { bindings::rust_helper_super_sync_bdevs(false) };
    // SAFETY: The callback is valid for a global superblock traversal.
    unsafe {
        iterate_supers_internal(Some(sync_inodes_one_sb), ptr::null_mut());
    }
    // SAFETY: The callback receives a live wait value during the traversal.
    unsafe {
        iterate_supers_internal(Some(sync_fs_one_sb), ptr::addr_of_mut!(wait).cast());
    }
    // SAFETY: The block-device synchronization primitive is initialized.
    unsafe { bindings::rust_helper_super_sync_bdevs(false) };
    // SAFETY: This callback owns construction of the emergency diagnostic.
    unsafe { bindings::rust_helper_super_sync_print_emergency() };
    // SAFETY: This work callback owns the standalone emergency work object.
    unsafe { bindings::rust_helper_super_sync_free_work(work) };
}

/// Synchronizes one superblock.
///
/// # Safety
///
/// `superblock` must be live and protected by `s_umount`.
#[export]
unsafe extern "C" fn sync_filesystem(superblock: *mut SuperBlock) -> c_int {
    let entry = Entry::SyncFilesystem;
    if !admit(entry) || !progress(entry) {
        return EIO;
    }
    if superblock.is_null() {
        rollback(entry);
        return EINVAL;
    }

    // SAFETY: The caller supplies a valid superblock under `s_umount`.
    unsafe { bindings::rust_helper_super_sync_warn_unlocked(superblock) };
    // SAFETY: The caller supplies a valid superblock under `s_umount`.
    if unsafe { bindings::rust_helper_super_sync_is_rdonly(superblock) } {
        complete(entry);
        return 0;
    }

    // SAFETY: The caller supplies a writable locked superblock.
    unsafe { bindings::rust_helper_super_sync_writeback_inodes(superblock) };
    // SAFETY: The caller supplies a locked superblock and valid callback data.
    if unsafe { bindings::rust_helper_super_sync_has_sync_fs(superblock) } {
        // SAFETY: A filesystem sync callback exists and the superblock is
        // locked. `wait` is the first metadata phase.
        let result = unsafe { bindings::rust_helper_super_sync_call_sync_fs(superblock, 0) };
        if result != 0 {
            rollback(entry);
            return result;
        }
    }
    // SAFETY: The caller supplies a locked superblock.
    let result = unsafe { bindings::rust_helper_super_sync_blockdev_nowait(superblock) };
    if result != 0 {
        rollback(entry);
        return result;
    }

    // SAFETY: The caller supplies a locked superblock.
    unsafe { bindings::rust_helper_super_sync_inodes(superblock) };
    // SAFETY: The caller supplies a locked superblock and valid callback data.
    if unsafe { bindings::rust_helper_super_sync_has_sync_fs(superblock) } {
        // SAFETY: A filesystem sync callback exists and the superblock is
        // locked. `wait` is the final metadata phase.
        let result = unsafe { bindings::rust_helper_super_sync_call_sync_fs(superblock, 1) };
        if result != 0 {
            rollback(entry);
            return result;
        }
    }
    // SAFETY: The caller supplies a locked superblock.
    let result = unsafe { bindings::rust_helper_super_sync_blockdev(superblock) };
    if result != 0 {
        rollback(entry);
        return result;
    }

    complete(entry);
    0
}

/// Calls one callback for every live superblock.
///
/// # Safety
///
/// `f` and `arg` must remain valid for the call.
#[export]
unsafe extern "C" fn iterate_supers(callback: SuperCallback, arg: *mut c_void) {
    let entry = Entry::IterateSupers;
    if !admit(entry) || !progress(entry) {
        return;
    }
    // SAFETY: The caller supplies callbacks and data that remain valid for
    // the call.
    unsafe { iterate_supers_internal(callback, arg) };
    complete(entry);
}

/// Calls one callback for every live superblock of one filesystem type.
///
/// # Safety
///
/// `filesystem_type`, `callback`, and `arg` must remain valid for the call.
#[export]
unsafe extern "C" fn iterate_supers_type(
    filesystem_type: *mut FileSystemType,
    callback: SuperCallback,
    arg: *mut c_void,
) {
    let entry = Entry::IterateSupersType;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if filesystem_type.is_null() {
        rollback(entry);
        return;
    }
    // SAFETY: The caller supplies a live type, callback, and argument.
    unsafe { iterate_supers_type_internal(filesystem_type, callback, arg) };
    complete(entry);
}

/// Performs a complete global synchronization.
///
/// # Safety
///
/// C global synchronization primitives must be initialized.
#[export]
unsafe extern "C" fn ksys_sync() {
    let entry = Entry::KsysSync;
    if !admit(entry) || !progress(entry) {
        return;
    }
    // SAFETY: The caller runs after the global synchronization primitives are
    // initialized.
    unsafe { ksys_sync_internal() };
    complete(entry);
}

/// Schedules an emergency global synchronization.
///
/// # Safety
///
/// The emergency workqueue is initialized and may allocate the work object.
#[export]
unsafe extern "C" fn emergency_sync() {
    let entry = Entry::EmergencySync;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The workqueue allocation primitive is initialized.
    let work = unsafe { bindings::rust_helper_super_sync_alloc_work() };
    if work.is_null() {
        rollback(entry);
        return;
    }
    // SAFETY: This path owns the newly allocated standalone work item.
    unsafe {
        bindings::rust_helper_super_sync_init_work(work, Some(do_sync_work));
    }
    // SAFETY: The initialized work item and its callback own one object.
    unsafe { bindings::rust_helper_super_sync_schedule_work(work) };
    complete(entry);
}
