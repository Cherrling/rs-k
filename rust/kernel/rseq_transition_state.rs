// SPDX-License-Identifier: GPL-2.0-only

//! Native restartable-sequence registration and transition state.
//!
//! Rust owns syscall dispatch, registration validation, version and feature
//! selection, state publication, reset ordering, and failure recovery. C
//! retains the rseq and task layouts, user access, signal delivery, event
//! primitives, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint};
use core::ptr;
use macros::export;

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Registration = bindings::rust_rseq_registration;
type Rseq = bindings::rseq;
type Task = bindings::task_struct;

const ORIG_RSEQ_SIZE: u32 = 32;

const RSEQ_FLAG_UNREGISTER: c_int = 1;
const RSEQ_FLAG_SLICE_EXT_DEFAULT_ON: c_int = 1 << 1;
const RSEQ_FLAGS_SUPPORTED: c_int = RSEQ_FLAG_SLICE_EXT_DEFAULT_ON;

const RSEQ_CS_FLAG_SLICE_EXT_AVAILABLE: c_uint = 1 << 4;
const RSEQ_CS_FLAG_SLICE_EXT_ENABLED: c_uint = 1 << 5;

const RSEQ_HAS_RSEQ_VERSION_MASK: u8 = 0xff;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Dispatch = 0,
    Flags = 1,
    Access = 2,
    Initialize = 3,
    Publish = 4,
    Lookup = 5,
    ResetIds = 6,
    Reset = 7,
    Complete = 8,
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 9;
#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_long {
    #[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_long)
}

fn current() -> *mut Task {
    // SAFETY: The current task is live for the complete operation.
    unsafe { bindings::rust_helper_rseq_current() }
}

fn registered() -> Registration {
    let mut registration = Registration {
        usrptr: ptr::null_mut(),
        len: 0,
        sig: 0,
        version: 0,
    };
    // SAFETY: The task is live and the output layout is valid.
    unsafe { bindings::rust_helper_rseq_get_registration(&mut registration) };
    registration
}

fn publish(registration: &Registration) {
    // SAFETY: The current task is live and the registration snapshot was
    // validated by the caller.
    unsafe { bindings::rust_helper_rseq_set_registration(registration) };
}

fn aligned(value: *mut Rseq, alignment: usize) -> bool {
    value as usize & (alignment - 1) == 0
}

fn version(rseq_len: u32) -> u8 {
    // SAFETY: The architecture query reflects this kernel build.
    let generic_irq = unsafe { bindings::rust_helper_rseq_generic_irq_entry() };
    if generic_irq && rseq_len > ORIG_RSEQ_SIZE {
        2
    } else {
        1
    }
}

fn feature_flags(version: u8, flags: c_int) -> c_uint {
    let mut feature_flags = 0;
    if version > 1 {
        // SAFETY: The query reflects the compiled feature and runtime key.
        if unsafe { bindings::rust_helper_rseq_slice_extension_enabled() } {
            feature_flags |= RSEQ_CS_FLAG_SLICE_EXT_AVAILABLE;
            if flags & RSEQ_FLAG_SLICE_EXT_DEFAULT_ON != 0 {
                feature_flags |= RSEQ_CS_FLAG_SLICE_EXT_ENABLED;
            }
        }
    }
    feature_flags
}

fn reset_ids(rseq: *mut Rseq) -> bool {
    // SAFETY: The registered user area remains live and access was validated
    // when the registration was installed.
    unsafe { bindings::rust_helper_rseq_reset_ids(rseq) }
}

fn force_sigsegv() {
    // SAFETY: The caller selected the original unrecoverable user-access
    // failure path.
    unsafe { bindings::rust_helper_rseq_force_sigsegv() };
}

/// Registers a user restartable-sequence area.
///
/// # Safety
///
/// `rseq` must obey the user pointer contract.
#[export]
unsafe extern "C" fn rseq_register(
    rseq: *mut Rseq,
    rseq_len: u32,
    flags: c_int,
    sig: u32,
) -> c_long {
    record(Stage::Access);
    if fail_requested(Stage::Access) {
        return failure();
    }
    // SAFETY: The user access helper receives the original syscall pointer and
    // length.
    if unsafe { !bindings::rust_helper_rseq_access_ok(rseq, rseq_len) } {
        return -(bindings::EFAULT as c_long);
    }

    let task = current();
    let version = version(rseq_len);
    let feature_flags = feature_flags(version, flags);

    record(Stage::Initialize);
    if fail_requested(Stage::Initialize) {
        return failure();
    }
    // SAFETY: The user area passed the access check and the helper writes the
    // original registration fields.
    if unsafe { !bindings::rust_helper_rseq_initialize_user(rseq, feature_flags, version) } {
        return -(bindings::EFAULT as c_long);
    }

    let registration = Registration {
        usrptr: rseq,
        len: rseq_len,
        sig,
        version,
    };
    record(Stage::Publish);
    if fail_requested(Stage::Publish) {
        return failure();
    }
    publish(&registration);
    // SAFETY: The task is live and the feature state follows registration.
    unsafe {
        bindings::rust_helper_rseq_set_slice_enabled(
            task,
            feature_flags & RSEQ_CS_FLAG_SLICE_EXT_ENABLED != 0,
        )
    };
    // SAFETY: The registration fields and slice state are published before
    // the event bit makes the registration observable.
    unsafe { bindings::rust_helper_rseq_set_version(task, version) };
    // SAFETY: The published registration requires an exit-to-user update.
    unsafe { bindings::rust_helper_rseq_force_update() };
    record(Stage::Complete);
    0
}

/// Unregisters the current restartable-sequence area.
///
/// # Safety
///
/// `rseq` must obey the user pointer contract or match no registration.
#[export]
unsafe extern "C" fn rseq_unregister(
    rseq: *mut Rseq,
    rseq_len: u32,
    flags: c_int,
    sig: u32,
) -> c_long {
    record(Stage::Flags);
    if fail_requested(Stage::Flags) {
        return failure();
    }
    if flags & !RSEQ_FLAG_UNREGISTER != 0 {
        return -(bindings::EINVAL as c_long);
    }

    record(Stage::Lookup);
    if fail_requested(Stage::Lookup) {
        return failure();
    }
    let task = current();
    let registration = registered();
    if registration.usrptr != rseq || registration.usrptr.is_null() {
        return -(bindings::EINVAL as c_long);
    }
    if registration.len != rseq_len {
        return -(bindings::EINVAL as c_long);
    }
    if registration.sig != sig {
        return -(bindings::EPERM as c_long);
    }

    record(Stage::ResetIds);
    if fail_requested(Stage::ResetIds) {
        return failure();
    }
    if !reset_ids(registration.usrptr) {
        force_sigsegv();
        return -(bindings::EFAULT as c_long);
    }

    let reset_failure = fail_requested(Stage::Reset);
    // SAFETY: The current task is live and the registration belongs to it.
    unsafe { bindings::rust_helper_rseq_reset(task) };
    record(Stage::Complete);
    if reset_failure {
        failure()
    } else {
        0
    }
}

/// Checks whether an existing registration can be reused.
///
/// # Safety
///
/// `rseq` must obey the user pointer contract or match no registration.
#[export]
unsafe extern "C" fn rseq_reregister(rseq: *mut Rseq, rseq_len: u32, sig: u32) -> c_long {
    record(Stage::Lookup);
    if fail_requested(Stage::Lookup) {
        return failure();
    }
    let registration = registered();
    if registration.usrptr != rseq || registration.len != rseq_len {
        return -(bindings::EINVAL as c_long);
    }
    if registration.sig != sig {
        return -(bindings::EPERM as c_long);
    }
    -(bindings::EBUSY as c_long)
}

/// Validates the user area length and alignment.
///
/// # Safety
///
/// The pointer value is used only for alignment classification.
#[export]
unsafe extern "C" fn rseq_length_valid(rseq: *mut Rseq, rseq_len: u32) -> bool {
    if rseq_len < ORIG_RSEQ_SIZE {
        return false;
    }
    if rseq_len == ORIG_RSEQ_SIZE {
        return aligned(rseq, ORIG_RSEQ_SIZE as usize);
    }

    // SAFETY: Both queries are compile-time values for the running kernel.
    let alignment = unsafe { bindings::rust_helper_rseq_alloc_align() };
    // SAFETY: The feature size depends only on the shared rseq layout.
    let feature_size = unsafe { bindings::rust_helper_rseq_feature_size() };
    aligned(rseq, alignment as usize) && rseq_len >= feature_size
}

/// Dispatches one restartable-sequence registration operation.
///
/// # Safety
///
/// The pointer and scalar arguments must obey the rseq syscall ABI.
#[export]
unsafe extern "C" fn rseq_transition_operation(
    rseq: *mut Rseq,
    rseq_len: u32,
    flags: c_int,
    sig: u32,
) -> c_long {
    record(Stage::Dispatch);
    if fail_requested(Stage::Dispatch) {
        return failure();
    }

    if flags & RSEQ_FLAG_UNREGISTER != 0 {
        // SAFETY: The original operation selected the unregister transition.
        return unsafe { rseq_unregister(rseq, rseq_len, flags, sig) };
    }
    if flags & !RSEQ_FLAGS_SUPPORTED != 0 {
        return -(bindings::EINVAL as c_long);
    }

    let registration = registered();
    if !registration.usrptr.is_null() {
        // SAFETY: The current registration remains live for this comparison.
        return unsafe { rseq_reregister(rseq, rseq_len, sig) };
    }
    // SAFETY: The pointer value is the original syscall argument.
    if unsafe { !rseq_length_valid(rseq, rseq_len) } {
        return -(bindings::EINVAL as c_long);
    }
    // SAFETY: The arguments passed validation and the caller owns the user
    // pointer contract.
    unsafe { rseq_register(rseq, rseq_len, flags, sig) }
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rseq_transition_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rseq_transition_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rseq_transition_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rseq_transition_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rseq_transition_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Dispatch,
        1 => Stage::Flags,
        2 => Stage::Access,
        3 => Stage::Initialize,
        4 => Stage::Publish,
        5 => Stage::Lookup,
        6 => Stage::ResetIds,
        7 => Stage::Reset,
        8 => Stage::Complete,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if !fail_requested(stage) {
        return 0;
    }
    failure() as c_int
}

const _: () = {
    assert!(Stage::Complete as u32 + 1 == 9);
    assert!(RSEQ_HAS_RSEQ_VERSION_MASK == 0xff);
};
