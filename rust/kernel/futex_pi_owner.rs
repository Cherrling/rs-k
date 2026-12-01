// SPDX-License-Identifier: GPL-2.0-only

//! Native futex PI owner state machine.
//!
//! Rust directly defines `futex_lock_pi_atomic()`. It owns user-value
//! validation, deadlock and failure decisions, existing PI-state validation,
//! owner lookup and lifecycle checks, exit-race recovery, cross-MM rejection,
//! new PI-state owner establishment, takeover, and terminal result selection.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type FutexHashBucket = bindings::futex_hash_bucket;
type FutexKey = bindings::futex_key;
type FutexPiState = bindings::futex_pi_state;
type Task = bindings::task_struct;

const TID_MASK: u32 = bindings::FUTEX_TID_MASK;
const OWNER_DIED: u32 = bindings::FUTEX_OWNER_DIED;
const WAITERS: u32 = bindings::FUTEX_WAITERS;

const STATE_OK: c_uint = bindings::FUTEX_STATE_OK;
const STATE_EXITING: c_uint = bindings::FUTEX_STATE_EXITING;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Read = 1,
    FaultCheck = 2,
    Deadlock = 3,
    ExistingState = 4,
    Takeover = 5,
    Update = 6,
    FirstWaiter = 7,
    OwnerLookup = 8,
    OwnerState = 9,
    ExitRace = 10,
    AttachOwner = 11,
    Complete = 12,
}

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum AttachAction {
    Attach = bindings::RUST_FUTEX_PI_OWNER_ATTACH,
    Invalid = bindings::RUST_FUTEX_PI_OWNER_INVALID,
}

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum OwnerStateAction {
    Continue = bindings::RUST_FUTEX_PI_OWNER_STATE_CONTINUE,
    Exiting = bindings::RUST_FUTEX_PI_OWNER_STATE_EXITING,
    ExitRace = bindings::RUST_FUTEX_PI_OWNER_STATE_EXIT_RACE,
}

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST))]
    let _ = stage;
}

fn attach_action(uval: u32, has_owner: bool, owner_tid: c_int) -> AttachAction {
    let pid = uval & TID_MASK;
    let owner_died = uval & OWNER_DIED != 0;

    if owner_died {
        if !has_owner {
            return if pid == 0 {
                AttachAction::Attach
            } else {
                AttachAction::Invalid
            };
        }
        if pid == 0 {
            return AttachAction::Attach;
        }
    } else if !has_owner {
        return AttachAction::Invalid;
    }

    if pid == owner_tid as u32 {
        AttachAction::Attach
    } else {
        AttachAction::Invalid
    }
}

fn owner_state_action(state: c_uint) -> OwnerStateAction {
    if state == STATE_OK {
        OwnerStateAction::Continue
    } else if state == STATE_EXITING {
        OwnerStateAction::Exiting
    } else {
        OwnerStateAction::ExitRace
    }
}

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
fn update_action(ret: c_int, current: u32, expected: u32) -> AttachAction {
    if ret == 0 && current == expected {
        AttachAction::Attach
    } else {
        AttachAction::Invalid
    }
}

/// Resets native futex PI-owner counters and failure selection.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native futex PI-owner stage counter.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one futex PI-owner stage for the next injected failure.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the validation action for an existing PI-state owner.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_attach_action(
    uval: u32,
    has_owner: bool,
    owner_tid: c_int,
) -> c_uint {
    attach_action(uval, has_owner, owner_tid) as c_uint
}

/// Returns the action for one owner futex lifecycle state.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_state_action(state: c_uint) -> c_uint {
    owner_state_action(state) as c_uint
}

/// Returns the action for one atomic update result.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_owner_test_update_action(
    ret: c_int,
    current: u32,
    expected: u32,
) -> c_uint {
    update_action(ret, current, expected) as c_uint
}

/// Performs one locked futex compare-and-exchange.
///
/// # Safety
///
/// `uaddr` must be writable and the caller must hold its hash bucket lock.
unsafe fn update_atomic(uaddr: *mut u32, expected: u32, new: u32) -> c_int {
    let mut current = MaybeUninit::<u32>::uninit();
    // SAFETY: The caller holds the hash bucket lock and supplies writable
    // output storage.
    let ret = unsafe {
        bindings::rust_helper_futex_pi_owner_cmpxchg(uaddr, expected, new, current.as_mut_ptr())
    };
    record(Stage::Update);
    if ret != 0 {
        return ret;
    }
    // SAFETY: The helper initializes the value on success.
    if unsafe { current.assume_init() } != expected {
        -(bindings::EAGAIN as c_int)
    } else {
        0
    }
}

/// Performs a futex compare-and-exchange after the fault-injection check.
///
/// # Safety
///
/// `uaddr` must be writable and the caller must hold its hash bucket lock.
unsafe fn lock_pi_update_atomic(uaddr: *mut u32, expected: u32, new: u32) -> c_int {
    // SAFETY: This helper samples the configured futex failure injection.
    if unsafe { bindings::rust_helper_futex_pi_owner_should_fail() } {
        return -(bindings::EFAULT as c_int);
    }
    // SAFETY: The caller holds the hash bucket lock.
    unsafe { update_atomic(uaddr, expected, new) }
}

/// Revalidates one user value after an owner exit race.
///
/// # Safety
///
/// `uaddr` must be readable and the caller must serialize the owner state.
unsafe fn handle_exit_race(uaddr: *mut u32, expected: u32) -> c_int {
    record(Stage::ExitRace);
    let mut current = MaybeUninit::<u32>::uninit();
    // SAFETY: The caller supplies a readable futex address and writable output.
    let ret =
        unsafe { bindings::rust_helper_futex_pi_owner_read_locked(uaddr, current.as_mut_ptr()) };
    if ret != 0 {
        return ret;
    }
    // SAFETY: The read helper initialized the value on success.
    if unsafe { current.assume_init() } != expected {
        -(bindings::EAGAIN as c_int)
    } else {
        -(bindings::ESRCH as c_int)
    }
}

/// Creates and publishes a new PI-state owned by `task`.
///
/// # Safety
///
/// `task`, `key`, and `output` must be valid. The caller must hold `task`'s
/// pi_lock and have a prepared PI-state cache.
unsafe fn create_pi_state(
    task: *mut Task,
    key: *mut FutexKey,
    output: *mut *mut FutexPiState,
) -> c_int {
    // SAFETY: The caller holds the owner's pi_lock. The current task has a
    // prepared PI-state cache.
    let state = unsafe { bindings::rust_helper_futex_pi_owner_alloc() };
    if state.is_null() {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The state has no concurrent observer before publication.
    unsafe {
        bindings::rust_helper_futex_pi_owner_init_proxy(state, task);
        bindings::rust_helper_futex_pi_owner_store_key(state, key);
        bindings::rust_helper_futex_pi_owner_attach_new(state, task);
        *output = state;
    }
    record(Stage::AttachOwner);
    0
}

/// Looks up and attaches a new PI-state to the user-visible owner.
///
/// # Safety
///
/// `uaddr`, `key`, `output`, and `exiting` must be valid. The caller must hold
/// the hash bucket lock and have a prepared PI-state cache.
unsafe fn attach_to_pi_owner(
    uaddr: *mut u32,
    uval: u32,
    key: *mut FutexKey,
    output: *mut *mut FutexPiState,
    exiting: *mut *mut Task,
) -> c_int {
    let pid = uval & TID_MASK;
    if pid == 0 {
        return -(bindings::EAGAIN as c_int);
    }

    // SAFETY: The TID encodes a positive user-visible task identifier.
    let task = unsafe { bindings::rust_helper_futex_pi_owner_find_task(pid as c_int) };
    record(Stage::OwnerLookup);
    if task.is_null() {
        // SAFETY: The address remains readable under the hash bucket lock.
        return unsafe { handle_exit_race(uaddr, uval) };
    }

    // SAFETY: `find_get_task_by_vpid()` returned a referenced live task.
    if unsafe { bindings::rust_helper_futex_pi_owner_task_is_kthread(task) } {
        // SAFETY: Drop the reference returned by task lookup.
        unsafe { bindings::rust_helper_futex_pi_owner_put_task(task) };
        return -(bindings::EPERM as c_int);
    }

    // SAFETY: The task reference keeps the task alive while pi_lock is held.
    unsafe { bindings::rust_helper_futex_pi_owner_task_pi_lock(task) };
    // SAFETY: The helper reads p->futex.state under pi_lock.
    let state = unsafe { bindings::rust_helper_futex_pi_owner_task_state(task) };
    record(Stage::OwnerState);

    match owner_state_action(state) {
        OwnerStateAction::Exiting => {
            // SAFETY: Keep the task reference for the caller's owner-exit wait.
            unsafe {
                bindings::rust_helper_futex_pi_owner_task_pi_unlock(task);
                *exiting = task;
            }
            return -(bindings::EBUSY as c_int);
        }
        OwnerStateAction::ExitRace => {
            // SAFETY: The task is referenced and the owner state is immutable
            // while pi_lock is held.
            let ret = unsafe { handle_exit_race(uaddr, uval) };
            // SAFETY: Release pi_lock held above and drop the looked-up reference.
            unsafe {
                bindings::rust_helper_futex_pi_owner_task_pi_unlock(task);
                bindings::rust_helper_futex_pi_owner_put_task(task);
            }
            return ret;
        }
        OwnerStateAction::Continue => {}
    }

    // SAFETY: The task and key remain valid under pi_lock.
    if !unsafe { bindings::rust_helper_futex_pi_owner_key_matches_task(task, key) } {
        // SAFETY: Release pi_lock held above and drop the looked-up reference.
        unsafe {
            bindings::rust_helper_futex_pi_owner_task_pi_unlock(task);
            bindings::rust_helper_futex_pi_owner_put_task(task);
        }
        return -(bindings::EPERM as c_int);
    }

    // SAFETY: The owner is alive and its pi_lock protects state attachment.
    let ret = unsafe { create_pi_state(task, key, output) };
    // SAFETY: Release pi_lock held above and drop the looked-up reference.
    unsafe {
        bindings::rust_helper_futex_pi_owner_task_pi_unlock(task);
        bindings::rust_helper_futex_pi_owner_put_task(task);
    }
    ret
}

/// Attaches to an existing queued PI-state after value validation.
///
/// # Safety
///
/// `uaddr` must be readable, `pi_state` must be live, and `output` must be
/// writable. The caller must hold the hash bucket lock.
unsafe fn attach_to_pi_state(
    uaddr: *mut u32,
    uval: u32,
    pi_state: *mut FutexPiState,
    output: *mut *mut FutexPiState,
) -> c_int {
    if pi_state.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The queued waiter holds a live PI-state reference.
    unsafe { bindings::rust_helper_futex_pi_owner_validate_ref(pi_state) };
    // SAFETY: The PI-state reference keeps pi_mutex alive.
    unsafe { bindings::rust_helper_futex_pi_owner_wait_lock(pi_state) };

    let mut current = MaybeUninit::<u32>::uninit();
    // SAFETY: The caller holds the hash bucket lock and the address is readable.
    let ret =
        unsafe { bindings::rust_helper_futex_pi_owner_read_locked(uaddr, current.as_mut_ptr()) };
    if ret != 0 {
        // SAFETY: Release the wait_lock acquired above.
        unsafe { bindings::rust_helper_futex_pi_owner_wait_unlock(pi_state) };
        return ret;
    }
    // SAFETY: The read helper initialized the value on success.
    if unsafe { current.assume_init() } != uval {
        // SAFETY: Release the wait_lock acquired above.
        unsafe { bindings::rust_helper_futex_pi_owner_wait_unlock(pi_state) };
        return -(bindings::EAGAIN as c_int);
    }

    // SAFETY: wait_lock serializes owner publication with this read.
    let owner = unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) };
    let has_owner = !owner.is_null();
    let owner_tid = if has_owner {
        // SAFETY: A non-null owner is stable while wait_lock is held.
        unsafe { bindings::rust_helper_futex_pi_owner_task_pid(owner) }
    } else {
        0
    };

    match attach_action(uval, has_owner, owner_tid) {
        AttachAction::Attach => {
            // SAFETY: The queued waiter keeps the PI-state alive.
            unsafe {
                bindings::rust_helper_futex_pi_owner_get(pi_state);
                *output = pi_state;
            }
            // SAFETY: Release the wait_lock acquired above.
            unsafe { bindings::rust_helper_futex_pi_owner_wait_unlock(pi_state) };
            0
        }
        AttachAction::Invalid => {
            // SAFETY: Release the wait_lock acquired above.
            unsafe { bindings::rust_helper_futex_pi_owner_wait_unlock(pi_state) };
            -(bindings::EINVAL as c_int)
        }
    }
}

/// Defines the production futex PI atomic owner entry.
///
/// # Safety
///
/// `uaddr` must identify a readable and writable futex address. `hb`, `key`,
/// `output`, and `exiting` must be valid. The caller must hold the hash bucket
/// lock and must have prepared the current task's PI-state cache.
#[export]
unsafe extern "C" fn futex_lock_pi_atomic(
    uaddr: *mut u32,
    hb: *mut FutexHashBucket,
    key: *mut FutexKey,
    output: *mut *mut FutexPiState,
    task: *mut Task,
    exiting: *mut *mut Task,
    set_waiters: c_int,
) -> c_int {
    record(Stage::Entry);
    let mut value = MaybeUninit::<u32>::uninit();
    // SAFETY: The caller holds the hash bucket lock and supplies output.
    let ret =
        unsafe { bindings::rust_helper_futex_pi_owner_read_locked(uaddr, value.as_mut_ptr()) };
    if ret != 0 {
        return ret;
    }
    // SAFETY: The read helper initialized the value on success.
    let uval = unsafe { value.assume_init() };
    record(Stage::Read);

    // SAFETY: This helper samples the configured futex failure injection.
    if unsafe { bindings::rust_helper_futex_pi_owner_should_fail() } {
        record(Stage::FaultCheck);
        return -(bindings::EFAULT as c_int);
    }

    // SAFETY: The task remains valid for this operation.
    let task_tid = unsafe { bindings::rust_helper_futex_pi_owner_task_pid(task) };
    if uval & TID_MASK == task_tid as u32 {
        record(Stage::Deadlock);
        return -(bindings::EDEADLK as c_int);
    }

    // SAFETY: This helper samples the configured futex failure injection.
    if unsafe { bindings::rust_helper_futex_pi_owner_should_fail() } {
        record(Stage::Deadlock);
        return -(bindings::EDEADLK as c_int);
    }

    // SAFETY: The caller holds the hash bucket lock.
    let top = unsafe { bindings::rust_helper_futex_pi_owner_top_waiter(hb, key) };
    if !top.is_null() {
        record(Stage::ExistingState);
        // SAFETY: The top waiter remains stable under the bucket lock.
        let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(top) };
        // SAFETY: The top waiter holds a live PI-state reference.
        return unsafe { attach_to_pi_state(uaddr, uval, pi_state, output) };
    }

    let tid = uval & TID_MASK;
    if tid == 0 {
        record(Stage::Takeover);
        let mut newval = uval & OWNER_DIED;
        newval |= task_tid as u32;
        if set_waiters != 0 {
            newval |= WAITERS;
        }

        // SAFETY: The caller holds the hash bucket lock.
        let ret = unsafe { lock_pi_update_atomic(uaddr, uval, newval) };
        if ret != 0 {
            return ret;
        }

        if set_waiters != 0 {
            // SAFETY: The task is alive and remains stable during this atomic
            // owner attachment.
            unsafe { bindings::rust_helper_futex_pi_owner_task_pi_lock(task) };
            // SAFETY: pi_lock protects publication of the new PI-state.
            let ret = unsafe { create_pi_state(task, key, output) };
            // SAFETY: Release the pi_lock acquired above.
            unsafe { bindings::rust_helper_futex_pi_owner_task_pi_unlock(task) };
            if ret != 0 {
                return ret;
            }
        }
        record(Stage::Complete);
        return 1;
    }

    record(Stage::FirstWaiter);
    let newval = uval | WAITERS;
    // SAFETY: The caller holds the hash bucket lock.
    let ret = unsafe { lock_pi_update_atomic(uaddr, uval, newval) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The hash bucket lock protects the first-waiter attachment.
    let ret = unsafe { attach_to_pi_owner(uaddr, newval, key, output, exiting) };
    if ret == 0 {
        record(Stage::Complete);
    }
    ret
}
