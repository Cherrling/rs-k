// SPDX-License-Identifier: GPL-2.0-only

//! Native keyring link state.
//!
//! Rust directly defines the key control operations that link, unlink, move,
//! and clear keyring entries. C retains key lookup and reference primitives,
//! permission enforcement, the underlying associative-array edits, keyring
//! locks, quota accounting, notifications, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_long, c_uint, c_ulong};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
use crate::ffi::c_int;
#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Key = bindings::key;
type KeyRef = bindings::key_ref_t;
type Lookup = bindings::rust_keyring_lookup;

const KEY_LOOKUP_CREATE: c_ulong = bindings::key_lookup_flag_KEY_LOOKUP_CREATE as c_ulong;
const KEY_LOOKUP_PARTIAL: c_ulong = bindings::key_lookup_flag_KEY_LOOKUP_PARTIAL as c_ulong;
const KEY_NEED_WRITE: c_uint = bindings::key_need_perm_KEY_NEED_WRITE;
const KEY_NEED_LINK: c_uint = bindings::key_need_perm_KEY_NEED_LINK;
const KEY_NEED_UNLINK: c_uint = bindings::key_need_perm_KEY_NEED_UNLINK;
const KEY_SYSADMIN_OVERRIDE: c_uint = bindings::key_need_perm_KEY_SYSADMIN_OVERRIDE;
const KEYCTL_MOVE_EXCL: c_uint = bindings::RUST_KEYCTL_MOVE_EXCL;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    ClearEntry = 0,
    ClearLookup = 1,
    ClearOverride = 2,
    ClearKeep = 3,
    ClearCommit = 4,
    ClearCleanup = 5,
    LinkEntry = 6,
    LinkRingLookup = 7,
    LinkKeyLookup = 8,
    LinkCommit = 9,
    LinkCleanup = 10,
    UnlinkEntry = 11,
    UnlinkRingLookup = 12,
    UnlinkKeyLookup = 13,
    UnlinkKeep = 14,
    UnlinkCommit = 15,
    UnlinkCleanup = 16,
    MoveEntry = 17,
    MoveFlags = 18,
    MoveKeyLookup = 19,
    MoveFromLookup = 20,
    MoveToLookup = 21,
    MoveCommit = 22,
    MoveCleanup = 23,
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 24] = [
    Stage::ClearEntry,
    Stage::ClearLookup,
    Stage::ClearOverride,
    Stage::ClearKeep,
    Stage::ClearCommit,
    Stage::ClearCleanup,
    Stage::LinkEntry,
    Stage::LinkRingLookup,
    Stage::LinkKeyLookup,
    Stage::LinkCommit,
    Stage::LinkCleanup,
    Stage::UnlinkEntry,
    Stage::UnlinkRingLookup,
    Stage::UnlinkKeyLookup,
    Stage::UnlinkKeep,
    Stage::UnlinkCommit,
    Stage::UnlinkCleanup,
    Stage::MoveEntry,
    Stage::MoveFlags,
    Stage::MoveKeyLookup,
    Stage::MoveFromLookup,
    Stage::MoveToLookup,
    Stage::MoveCommit,
    Stage::MoveCleanup,
];

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 24;
#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_error() -> c_long {
    #[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_long)
}

fn lookup(id: bindings::key_serial_t, flags: c_ulong, need_perm: c_uint) -> Lookup {
    let mut lookup = MaybeUninit::<Lookup>::uninit();
    // SAFETY: The output is writable and C owns the lookup policy and
    // reference acquisition.
    unsafe { bindings::rust_helper_keyring_lookup(id, flags, need_perm, lookup.as_mut_ptr()) };
    // SAFETY: The helper initialized every output field.
    unsafe { lookup.assume_init() }
}

fn put(key_ref: KeyRef) {
    // SAFETY: The caller passes a live reference returned by `lookup()`.
    unsafe { bindings::rust_helper_keyring_ref_put(key_ref) };
}

fn is_keep(key: *const Key) -> bool {
    // SAFETY: The caller passes a live key reference.
    unsafe { bindings::rust_helper_keyring_is_keep(key) }
}

fn both_keep(first: *const Key, second: *const Key) -> bool {
    // SAFETY: The caller passes two live key references.
    unsafe { bindings::rust_helper_keyring_both_keep(first, second) }
}

fn capable_sys_admin() -> bool {
    // SAFETY: This query uses current task credentials.
    unsafe { bindings::rust_helper_keyring_capable_sys_admin() }
}

fn root_can_clear(key: *const Key) -> bool {
    // SAFETY: The caller passes a live key reference.
    unsafe { bindings::rust_helper_keyring_root_can_clear(key) }
}

/// Clears a keyring after enforcing write access and the retained KEEP state.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn keyctl_keyring_clear(ringid: bindings::key_serial_t) -> c_long {
    record(Stage::ClearEntry);
    if fail_requested(Stage::ClearEntry) {
        return injected_error();
    }

    record(Stage::ClearLookup);
    let mut keyring = lookup(ringid, KEY_LOOKUP_CREATE, KEY_NEED_WRITE);
    if fail_requested(Stage::ClearLookup) {
        if keyring.error == 0 {
            put(keyring.key_ref);
        }
        return injected_error();
    }

    if keyring.error != 0 {
        let original_error = keyring.error;
        record(Stage::ClearOverride);
        if fail_requested(Stage::ClearOverride) {
            return injected_error();
        }
        if !capable_sys_admin() {
            return original_error as c_long;
        }

        keyring = lookup(ringid, 0, KEY_SYSADMIN_OVERRIDE);
        if keyring.error != 0 {
            return original_error as c_long;
        }
        if !root_can_clear(keyring.key) {
            put(keyring.key_ref);
            return original_error as c_long;
        }
    }

    record(Stage::ClearKeep);
    if fail_requested(Stage::ClearKeep) {
        put(keyring.key_ref);
        return injected_error();
    }
    if is_keep(keyring.key) {
        put(keyring.key_ref);
        return -(bindings::EPERM as c_long);
    }

    record(Stage::ClearCommit);
    if fail_requested(Stage::ClearCommit) {
        put(keyring.key_ref);
        return injected_error();
    }
    // SAFETY: The lookup returned a live keyring reference.
    let result = unsafe { bindings::keyring_clear(keyring.key) } as c_long;
    put(keyring.key_ref);
    record(Stage::ClearCleanup);
    result
}

/// Links a key into a keyring after retaining the original lookup and error
/// order.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn keyctl_keyring_link(
    id: bindings::key_serial_t,
    ringid: bindings::key_serial_t,
) -> c_long {
    record(Stage::LinkEntry);
    if fail_requested(Stage::LinkEntry) {
        return injected_error();
    }

    record(Stage::LinkRingLookup);
    let keyring = lookup(ringid, KEY_LOOKUP_CREATE, KEY_NEED_WRITE);
    if fail_requested(Stage::LinkRingLookup) {
        if keyring.error == 0 {
            put(keyring.key_ref);
        }
        return injected_error();
    }
    if keyring.error != 0 {
        return keyring.error as c_long;
    }

    record(Stage::LinkKeyLookup);
    let key = lookup(id, KEY_LOOKUP_CREATE, KEY_NEED_LINK);
    if fail_requested(Stage::LinkKeyLookup) {
        put(keyring.key_ref);
        if key.error == 0 {
            put(key.key_ref);
        }
        return injected_error();
    }
    if key.error != 0 {
        put(keyring.key_ref);
        return key.error as c_long;
    }

    record(Stage::LinkCommit);
    if fail_requested(Stage::LinkCommit) {
        put(key.key_ref);
        put(keyring.key_ref);
        return injected_error();
    }
    // SAFETY: Both lookup references keep the objects live.
    let result = unsafe { bindings::key_link(keyring.key, key.key) } as c_long;
    put(key.key_ref);
    put(keyring.key_ref);
    record(Stage::LinkCleanup);
    result
}

/// Removes the first link to a key after retaining KEEP and error precedence.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn keyctl_keyring_unlink(
    id: bindings::key_serial_t,
    ringid: bindings::key_serial_t,
) -> c_long {
    record(Stage::UnlinkEntry);
    if fail_requested(Stage::UnlinkEntry) {
        return injected_error();
    }

    record(Stage::UnlinkRingLookup);
    let keyring = lookup(ringid, 0, KEY_NEED_WRITE);
    if fail_requested(Stage::UnlinkRingLookup) {
        if keyring.error == 0 {
            put(keyring.key_ref);
        }
        return injected_error();
    }
    if keyring.error != 0 {
        return keyring.error as c_long;
    }

    record(Stage::UnlinkKeyLookup);
    let key = lookup(id, KEY_LOOKUP_PARTIAL, KEY_NEED_UNLINK);
    if fail_requested(Stage::UnlinkKeyLookup) {
        put(keyring.key_ref);
        if key.error == 0 {
            put(key.key_ref);
        }
        return injected_error();
    }
    if key.error != 0 {
        put(keyring.key_ref);
        return key.error as c_long;
    }

    record(Stage::UnlinkKeep);
    if fail_requested(Stage::UnlinkKeep) {
        put(key.key_ref);
        put(keyring.key_ref);
        return injected_error();
    }
    if both_keep(keyring.key, key.key) {
        put(key.key_ref);
        put(keyring.key_ref);
        return -(bindings::EPERM as c_long);
    }

    record(Stage::UnlinkCommit);
    if fail_requested(Stage::UnlinkCommit) {
        put(key.key_ref);
        put(keyring.key_ref);
        return injected_error();
    }
    // SAFETY: Both lookup references keep the objects live.
    let result = unsafe { bindings::key_unlink(keyring.key, key.key) } as c_long;
    put(key.key_ref);
    put(keyring.key_ref);
    record(Stage::UnlinkCleanup);
    result
}

/// Moves a link between keyrings and retains MOVE_EXCL and unwind ordering.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn keyctl_keyring_move(
    id: bindings::key_serial_t,
    from_ringid: bindings::key_serial_t,
    to_ringid: bindings::key_serial_t,
    flags: c_uint,
) -> c_long {
    record(Stage::MoveEntry);
    if fail_requested(Stage::MoveEntry) {
        return injected_error();
    }

    record(Stage::MoveFlags);
    if fail_requested(Stage::MoveFlags) {
        return injected_error();
    }
    if flags & !KEYCTL_MOVE_EXCL != 0 {
        return -(bindings::EINVAL as c_long);
    }

    record(Stage::MoveKeyLookup);
    let key = lookup(id, KEY_LOOKUP_CREATE, KEY_NEED_LINK);
    if fail_requested(Stage::MoveKeyLookup) {
        if key.error == 0 {
            put(key.key_ref);
        }
        return injected_error();
    }
    if key.error != 0 {
        return key.error as c_long;
    }

    record(Stage::MoveFromLookup);
    let from = lookup(from_ringid, 0, KEY_NEED_WRITE);
    if fail_requested(Stage::MoveFromLookup) {
        put(key.key_ref);
        if from.error == 0 {
            put(from.key_ref);
        }
        return injected_error();
    }
    if from.error != 0 {
        put(key.key_ref);
        return from.error as c_long;
    }

    record(Stage::MoveToLookup);
    let to = lookup(to_ringid, KEY_LOOKUP_CREATE, KEY_NEED_WRITE);
    if fail_requested(Stage::MoveToLookup) {
        put(from.key_ref);
        put(key.key_ref);
        if to.error == 0 {
            put(to.key_ref);
        }
        return injected_error();
    }
    if to.error != 0 {
        put(from.key_ref);
        put(key.key_ref);
        return to.error as c_long;
    }

    record(Stage::MoveCommit);
    if fail_requested(Stage::MoveCommit) {
        put(to.key_ref);
        put(from.key_ref);
        put(key.key_ref);
        return injected_error();
    }
    // SAFETY: The three lookup references keep every key live.
    let result = unsafe { bindings::key_move(key.key, from.key, to.key, flags) } as c_long;
    put(to.key_ref);
    put(from.key_ref);
    put(key.key_ref);
    record(Stage::MoveCleanup);
    result
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_keyring_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_keyring_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_keyring_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_keyring_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_KEYRING_LINK_STATE_KUNIT_TEST)]
/// Simulates one operation-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_keyring_test_simulate_failure(stage: u32) -> c_int {
    if stage >= STAGE_COUNT as u32 {
        return -(bindings::EINVAL as c_int);
    }
    let stage = STAGE_VALUES[stage as usize];
    record(stage);
    if fail_requested(stage) {
        injected_error() as c_int
    } else {
        -(bindings::EINVAL as c_int)
    }
}
