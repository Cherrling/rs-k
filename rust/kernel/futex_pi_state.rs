// SPDX-License-Identifier: GPL-2.0-only

//! Native futex PI lock and unlock state machine.
//!
//! Rust directly defines `futex_lock_pi()` and `futex_unlock_pi()`. It owns
//! trylock and blocking selection, proxy wait cleanup, owner repair, waiter
//! handoff, stale-waiter removal, retry selection, and robust completion.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type BucketRef = bindings::futex_bucket_ref;
type FutexHashBucket = bindings::futex_hash_bucket;
type FutexKey = bindings::futex_key;
type FutexPiState = bindings::futex_pi_state;
type FutexQ = bindings::futex_q;
type HrtimerSleeper = bindings::hrtimer_sleeper;
type RtMutexWaiter = bindings::rt_mutex_waiter;
type Task = bindings::task_struct;

const RT_WAITER_SIZE: usize = bindings::RUST_FUTEX_PI_STATE_RT_MUTEX_WAITER_SIZE as usize;

#[repr(C, align(16))]
struct RtMutexWaiterStorage {
    _bytes: [u8; RT_WAITER_SIZE],
}

const FLAG_SHARED: c_uint = bindings::RUST_FUTEX_PI_STATE_FLAG_SHARED as c_uint;
const FLAG_ROBUST_UNLOCK: c_uint = bindings::RUST_FUTEX_PI_STATE_FLAG_ROBUST_UNLOCK as c_uint;

const TID_MASK: u32 = bindings::FUTEX_TID_MASK;
const OWNER_DIED: u32 = bindings::FUTEX_OWNER_DIED;
const WAITERS: u32 = bindings::FUTEX_WAITERS;

const HANDOFF_OK: c_uint = bindings::RUST_FUTEX_PI_STATE_HANDOFF_OK;
const HANDOFF_RETRY: c_uint = bindings::RUST_FUTEX_PI_STATE_HANDOFF_RETRY;
const HANDOFF_INVALID: c_uint = bindings::RUST_FUTEX_PI_STATE_HANDOFF_INVALID;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    LockEntry = 0,
    LockValidate = 1,
    LockCache = 2,
    LockTimer = 3,
    LockKey = 4,
    LockBucket = 5,
    LockAtomic = 6,
    LockAcquire = 7,
    LockQueue = 8,
    LockTrylock = 9,
    LockWaiter = 10,
    LockProxy = 11,
    LockWait = 12,
    LockCleanup = 13,
    LockFixup = 14,
    LockRelease = 15,
    LockFault = 16,
    LockRetry = 17,
    UnlockEntry = 18,
    UnlockRead = 19,
    UnlockKey = 20,
    UnlockBucket = 21,
    UnlockTop = 22,
    UnlockState = 23,
    UnlockWait = 24,
    UnlockStale = 25,
    UnlockHandoff = 26,
    UnlockMode = 27,
    UnlockRetry = 28,
    UnlockFault = 29,
    UnlockRobust = 30,
    UnlockComplete = 31,
}

#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
const STAGE_COUNT: usize = 32;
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
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
    {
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
            return true;
        }
    }
    #[cfg(not(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST))]
    let _ = stage;
    false
}

fn handoff_action(curval: u32, uval: u32) -> c_uint {
    if curval == uval {
        HANDOFF_OK
    } else if (curval & TID_MASK) == uval {
        HANDOFF_RETRY
    } else {
        HANDOFF_INVALID
    }
}

/// Resets native futex PI-state counters and failure selection.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native futex PI-state stage counter.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected native futex PI-state failures.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one futex PI-state stage for the next injected failure.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the action for a changed unlock compare-and-exchange value.
#[cfg(CONFIG_FUTEX_PI_OWNER_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_pi_state_test_handoff_action(curval: u32, uval: u32) -> c_uint {
    handoff_action(curval, uval)
}

struct BucketGuard {
    bucket: MaybeUninit<BucketRef>,
}

impl BucketGuard {
    /// Acquires the bucket reference for a futex key.
    ///
    /// # Safety
    ///
    /// The caller must pass a key that stays valid for this constructor.
    unsafe fn new(key: *mut FutexKey) -> Self {
        let mut bucket = MaybeUninit::<BucketRef>::uninit();
        // SAFETY: The key is valid and the helper initializes the complete
        // bucket reference.
        unsafe { bindings::rust_helper_futex_pi_state_bucket_get(bucket.as_mut_ptr(), key) };
        Self { bucket }
    }

    fn hash_bucket(&mut self) -> *mut FutexHashBucket {
        // SAFETY: The helper initialized the bucket reference.
        unsafe { bindings::rust_helper_futex_pi_state_bucket_hb(self.bucket.as_mut_ptr()) }
    }

    fn put_fph(&mut self) {
        // SAFETY: The helper releases and clears the private-hash reference.
        unsafe { bindings::rust_helper_futex_pi_state_bucket_put_fph(self.bucket.as_mut_ptr()) };
    }
}

impl Drop for BucketGuard {
    fn drop(&mut self) {
        // SAFETY: The helper initialized the bucket reference exactly once.
        unsafe { bindings::rust_helper_futex_pi_state_bucket_put(self.bucket.as_mut_ptr()) };
    }
}

/// Repairs PI ownership after a proxy acquisition or lock steal.
///
/// # Safety
///
/// `uaddr` must be writable, `q` must own a live PI state, and the caller
/// must hold the hash bucket lock.
unsafe fn fixup_pi_owner(uaddr: *mut u32, q: *mut FutexQ, locked: bool) -> c_int {
    // SAFETY: The current task remains valid while this operation runs.
    let current = unsafe { bindings::get_current() };

    if locked {
        // SAFETY: The queue owns a live PI state under the bucket lock.
        let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(q) };
        // SAFETY: The queue keeps its PI state live under the bucket lock.
        if unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) } != current {
            // SAFETY: The queue owns a live PI state and the bucket lock is held.
            return unsafe { fixup_pi_state_owner(uaddr, q, current) };
        }
        return 1;
    }

    // SAFETY: The queue owns a live PI state under the bucket lock.
    let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(q) };
    // SAFETY: The queue keeps its PI state live under the bucket lock.
    if unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) } == current {
        // SAFETY: The queue owns a live PI state and the bucket lock is held.
        return unsafe { fixup_pi_state_owner(uaddr, q, core::ptr::null_mut()) };
    }
    // SAFETY: A non-null PI state has a live proxy mutex.
    if unsafe { bindings::rust_helper_futex_pi_state_rt_owner(pi_state) } == current {
        // SAFETY: The helper only records this invariant violation.
        unsafe { bindings::rust_helper_futex_pi_state_warn_once() };
        // SAFETY: The queue owns a live PI state and the bucket lock is held.
        return unsafe { fixup_pi_state_owner(uaddr, q, current) };
    }
    0
}

/// Repairs a PI-state owner while holding the hash bucket lock.
///
/// # Safety
///
/// `uaddr` must be writable and `q` must own a live PI state and lock pointer.
unsafe fn fixup_pi_state_owner(uaddr: *mut u32, q: *mut FutexQ, argowner: *mut Task) -> c_int {
    // SAFETY: The queue owns a live PI state under the bucket lock.
    let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(q) };
    // SAFETY: The queue owns a live PI state.
    unsafe { bindings::rust_helper_futex_pi_state_wait_lock(pi_state) };
    // SAFETY: This path holds the queue lock and the PI wait lock.
    let ret = unsafe { fixup_pi_state_owner_locked(uaddr, q, pi_state, argowner) };
    // SAFETY: This path acquired the PI wait lock.
    unsafe { bindings::rust_helper_futex_pi_state_wait_unlock(pi_state) };
    ret
}

/// Repairs a PI-state owner while holding both required locks.
///
/// # Safety
///
/// The caller must hold the queue lock pointer and PI wait lock.
unsafe fn fixup_pi_state_owner_locked(
    uaddr: *mut u32,
    q: *mut FutexQ,
    pi_state: *mut FutexPiState,
    argowner: *mut Task,
) -> c_int {
    // SAFETY: The current task remains valid while this operation runs.
    let current = unsafe { bindings::get_current() };
    // SAFETY: The caller holds the PI wait lock for this live PI state.
    let mut old_owner = unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) };
    let mut err = 0;

    loop {
        let new_owner = if argowner.is_null() {
            if old_owner != current {
                return 0;
            }
            // SAFETY: The PI wait lock is held by this path.
            if unsafe { bindings::rust_helper_futex_pi_state_trylock_held(pi_state) } != 0 {
                return 1;
            }
            // SAFETY: The PI wait lock is held by this path.
            let owner = unsafe { bindings::rust_helper_futex_pi_state_rt_owner(pi_state) };
            if owner.is_null() {
                err = -(bindings::EAGAIN as c_int);
                None
            } else {
                Some(owner)
            }
        } else {
            if argowner != current {
                // SAFETY: The helper only records this invariant violation.
                unsafe { bindings::rust_helper_futex_pi_state_warn_once() };
            }
            if old_owner == current {
                return 1;
            }
            Some(argowner)
        };

        if let Some(new_owner) = new_owner {
            // SAFETY: The new owner is the live rtmutex owner or caller task.
            let mut new_tid = unsafe { bindings::rust_helper_futex_pi_owner_task_pid(new_owner) }
                as u32
                | WAITERS;
            // SAFETY: The caller holds the PI wait lock for this live PI state.
            if unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) }.is_null() {
                new_tid |= OWNER_DIED;
            }

            let mut uval = MaybeUninit::<u32>::uninit();
            // SAFETY: The caller holds the hash bucket lock and supplies
            // writable output storage.
            let ret = unsafe {
                bindings::rust_helper_futex_pi_owner_read_locked(uaddr, uval.as_mut_ptr())
            };
            if ret != 0 {
                err = ret;
            } else {
                // SAFETY: The user read succeeded and initialized this value.
                let mut uval = unsafe { uval.assume_init() };
                loop {
                    let newval = (uval & OWNER_DIED) | new_tid;
                    let mut curval = MaybeUninit::<u32>::uninit();
                    // SAFETY: The caller holds the hash bucket lock and supplies
                    // writable output storage.
                    let ret = unsafe {
                        bindings::rust_helper_futex_pi_owner_cmpxchg(
                            uaddr,
                            uval,
                            newval,
                            curval.as_mut_ptr(),
                        )
                    };
                    if ret != 0 {
                        err = ret;
                        break;
                    }
                    // SAFETY: The compare-and-exchange succeeded and initialized
                    // the current value.
                    let curval = unsafe { curval.assume_init() };
                    if curval == uval {
                        // SAFETY: The PI wait lock is held and the user value is
                        // published before the owner changes.
                        unsafe {
                            bindings::rust_helper_futex_pi_state_update_owner(pi_state, new_owner)
                        };
                        return if argowner == current { 1 } else { 0 };
                    }
                    uval = curval;
                }
            }
        }

        // SAFETY: This path holds both the queue lock pointer and PI wait lock.
        unsafe {
            bindings::rust_helper_futex_pi_state_wait_unlock(pi_state);
            bindings::rust_helper_futex_pi_state_q_lockptr_unlock(q);
        }

        if err == -(bindings::EFAULT as c_int) {
            // SAFETY: The caller supplied futex storage for a write fault repair.
            err = unsafe { bindings::rust_helper_futex_pi_state_fault_in_writeable(uaddr) };
        } else if err == -(bindings::EAGAIN as c_int) {
            // SAFETY: The caller permits blocking and rescheduling.
            unsafe { bindings::rust_helper_futex_pi_state_cond_resched() };
            err = 0;
        } else {
            // SAFETY: The helper only records an unexpected error.
            unsafe { bindings::rust_helper_futex_pi_state_warn_once() };
        }

        // SAFETY: Reacquire locks in the existing queue and wait-lock order.
        unsafe {
            bindings::rust_helper_futex_pi_state_q_lockptr_lock(q);
            bindings::rust_helper_futex_pi_state_wait_lock(pi_state);
        }

        // SAFETY: This path reacquired the PI wait lock for the live PI state.
        if unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) } != old_owner {
            return if argowner == current { 1 } else { 0 };
        }
        if err == 0 {
            // SAFETY: This path still holds the PI wait lock.
            old_owner = unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) };
            continue;
        }

        // SAFETY: This path still holds the PI wait lock.
        let owner = unsafe { bindings::rust_helper_futex_pi_state_rt_owner(pi_state) };
        // SAFETY: The PI wait lock is held and the replacement owner is the
        // rtmutex owner.
        unsafe { bindings::rust_helper_futex_pi_state_update_owner(pi_state, owner) };
        return err;
    }
}

/// Hands an unlocked PI futex to the highest-priority waiter.
///
/// # Safety
///
/// The caller must hold the PI wait lock and a PI-state reference.
unsafe fn wake_futex_pi(
    uaddr: *mut u32,
    uval: u32,
    pi_state: *mut FutexPiState,
    top_waiter: *mut RtMutexWaiter,
) -> c_int {
    // SAFETY: The caller supplies the live top rtmutex waiter.
    let new_owner = unsafe { bindings::rust_helper_futex_pi_state_rt_waiter_task(top_waiter) };
    let newval =
        // SAFETY: The top waiter names a live rtmutex owner task.
        WAITERS | (unsafe { bindings::rust_helper_futex_pi_owner_task_pid(new_owner) } as u32);

    // SAFETY: The caller holds a PI-state reference and the wait lock.
    if unsafe { bindings::rust_helper_futex_pi_owner_should_fail() } {
        // SAFETY: This path holds the PI wait lock.
        unsafe { bindings::rust_helper_futex_pi_state_wait_unlock(pi_state) };
        return -(bindings::EFAULT as c_int);
    }

    let mut curval = MaybeUninit::<u32>::uninit();
    // SAFETY: The caller holds the wait lock and supplies output storage.
    let ret = unsafe {
        bindings::rust_helper_futex_pi_owner_cmpxchg(uaddr, uval, newval, curval.as_mut_ptr())
    };
    if ret != 0 {
        // SAFETY: This path holds the PI wait lock.
        unsafe { bindings::rust_helper_futex_pi_state_wait_unlock(pi_state) };
        return ret;
    }

    // SAFETY: The compare-and-exchange succeeded and initialized the current value.
    let action = handoff_action(unsafe { curval.assume_init() }, uval);
    if action == HANDOFF_OK {
        // SAFETY: This publishes the owner, unlocks the rtmutex, releases the
        // wait lock, and completes any dependent wake.
        unsafe { bindings::rust_helper_futex_pi_state_finish_handoff(pi_state, new_owner) };
        0
    } else {
        // SAFETY: This path holds the PI wait lock.
        unsafe { bindings::rust_helper_futex_pi_state_wait_unlock(pi_state) };
        if action == HANDOFF_RETRY {
            -(bindings::EAGAIN as c_int)
        } else {
            -(bindings::EINVAL as c_int)
        }
    }
}

/// Defines the production futex PI lock entry.
///
/// # Safety
///
/// `uaddr` must identify a writable PI futex. `time` must be valid when
/// non-null. The caller must permit sleeping unless `trylock` is non-zero.
#[export]
unsafe extern "C" fn futex_lock_pi(
    uaddr: *mut u32,
    flags: c_uint,
    time: *mut i64,
    trylock: c_int,
) -> c_int {
    record(Stage::LockEntry);
    // SAFETY: This helper samples compile-time futex capability.
    if !unsafe { bindings::rust_helper_futex_pi_state_capable() } {
        return -(bindings::ENOSYS as c_int);
    }
    record(Stage::LockValidate);
    if inject_failure(Stage::LockValidate) {
        return -(bindings::EAGAIN as c_int);
    }
    // SAFETY: The helper clears the current task's PI-state cache state.
    if unsafe { bindings::rust_helper_futex_pi_state_refill() } != 0 {
        return -(bindings::ENOMEM as c_int);
    }
    record(Stage::LockCache);

    let mut timeout = MaybeUninit::<HrtimerSleeper>::uninit();
    // SAFETY: The helper either initializes the complete timer or returns null.
    let to = unsafe {
        bindings::rust_helper_futex_pi_state_timer(time.cast(), timeout.as_mut_ptr(), flags)
    };
    record(Stage::LockTimer);

    let mut q = MaybeUninit::<FutexQ>::uninit();
    // SAFETY: The helper initializes the complete queue entry.
    unsafe { bindings::rust_helper_futex_pi_state_q_init(q.as_mut_ptr()) };
    // SAFETY: The current task remains live for this operation.
    let current = unsafe { bindings::get_current() };

    let mut retry_private = false;
    let ret = loop {
        let mut exiting: *mut Task = core::ptr::null_mut();
        if !retry_private {
            // SAFETY: The caller supplies a writable key inside the queue.
            let ret = unsafe {
                bindings::rust_helper_futex_pi_state_get_key(
                    uaddr,
                    flags,
                    bindings::rust_helper_futex_pi_state_q_key(q.as_mut_ptr()),
                )
            };
            record(Stage::LockKey);
            if ret != 0 {
                break ret;
            }
        }

        // SAFETY: The queue owns a valid key and the helper initializes the
        // complete bucket reference.
        let mut bucket =
            unsafe { BucketGuard::new(bindings::rust_helper_futex_pi_state_q_key(q.as_mut_ptr())) };
        let hb = bucket.hash_bucket();
        // SAFETY: The bucket reference keeps the hash bucket live.
        unsafe { bindings::rust_helper_futex_pi_state_q_lock(q.as_mut_ptr(), hb) };
        record(Stage::LockBucket);

        // SAFETY: The caller holds the queue lock and prepared the cache.
        let ret = unsafe {
            bindings::futex_lock_pi_atomic(
                uaddr,
                hb,
                bindings::rust_helper_futex_pi_state_q_key(q.as_mut_ptr()),
                bindings::rust_helper_futex_pi_state_q_pi_state_ptr(q.as_mut_ptr()),
                current,
                &mut exiting,
                0,
            )
        };
        record(Stage::LockAtomic);
        if ret != 0 {
            match ret {
                1 => {
                    record(Stage::LockAcquire);
                    // SAFETY: The atomic operation never queued this entry.
                    unsafe { bindings::rust_helper_futex_pi_state_q_unlock(hb) };
                    break 0;
                }
                value if value == -(bindings::EFAULT as c_int) => {
                    // SAFETY: The atomic operation never queued this entry.
                    unsafe { bindings::rust_helper_futex_pi_state_q_unlock(hb) };
                    // SAFETY: The caller supplies writable futex storage.
                    let ret =
                        unsafe { bindings::rust_helper_futex_pi_state_fault_in_writeable(uaddr) };
                    record(Stage::LockFault);
                    if ret != 0 {
                        break ret;
                    }
                    retry_private = (flags & FLAG_SHARED) == 0;
                    record(Stage::LockRetry);
                    continue;
                }
                value
                    if value == -(bindings::EBUSY as c_int)
                        || value == -(bindings::EAGAIN as c_int) =>
                {
                    // SAFETY: The atomic operation never queued this entry.
                    unsafe { bindings::rust_helper_futex_pi_state_q_unlock(hb) };
                    // SAFETY: The helper consumes a referenced exiting task.
                    unsafe { bindings::rust_helper_futex_pi_state_wait_owner(ret, exiting) };
                    // SAFETY: The caller permits rescheduling.
                    unsafe { bindings::rust_helper_futex_pi_state_cond_resched() };
                    retry_private = false;
                    record(Stage::LockRetry);
                    continue;
                }
                _ => {
                    // SAFETY: The atomic operation never queued this entry.
                    unsafe { bindings::rust_helper_futex_pi_state_q_unlock(hb) };
                    break ret;
                }
            }
        }

        // SAFETY: The atomic operation queued a live PI state under the queue lock.
        let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(q.as_mut_ptr()) };
        if pi_state.is_null() {
            // SAFETY: The helper only records this invariant violation.
            unsafe { bindings::rust_helper_futex_pi_state_warn_once() };
        }

        // SAFETY: The queue owns a ready-to-block PI state and lock pointer.
        unsafe { bindings::rust_helper_futex_pi_state_q_queue(q.as_mut_ptr(), hb, current) };
        record(Stage::LockQueue);

        let mut ret;
        if trylock != 0 {
            // SAFETY: The queued entry holds a live PI state and queue lock.
            ret = if unsafe { bindings::rust_helper_futex_pi_state_rt_trylock(pi_state) } != 0 {
                0
            } else {
                -(bindings::EWOULDBLOCK as c_int)
            };
            record(Stage::LockTrylock);
        } else {
            bucket.put_fph();
            let mut waiter = MaybeUninit::<RtMutexWaiterStorage>::uninit();
            let waiter_ptr = waiter.as_mut_ptr().cast::<RtMutexWaiter>();
            // SAFETY: The helper initializes the complete rtmutex waiter.
            unsafe { bindings::rust_helper_futex_pi_state_rt_waiter_init(waiter_ptr) };
            record(Stage::LockWaiter);

            // SAFETY: The queue and PI-state reference keep these objects live.
            unsafe { bindings::rust_helper_futex_pi_state_wait_lock(pi_state) };
            // SAFETY: The wait lock is held, so the hb lock can be released
            // before proxy queueing on PREEMPT_RT.
            unsafe { bindings::rust_helper_futex_pi_state_q_lockptr_unlock(q.as_mut_ptr()) };
            // SAFETY: The helper starts the proxy under the wait lock and
            // releases it with dependent wake processing.
            ret = unsafe {
                bindings::rust_helper_futex_pi_state_proxy_start(pi_state, waiter_ptr, current)
            };
            record(Stage::LockProxy);

            if ret != 0 {
                if ret == 1 {
                    ret = 0;
                }
            } else {
                if !to.is_null() {
                    // SAFETY: Timer setup completed but has not started.
                    unsafe { bindings::rust_helper_futex_pi_state_start_timer(to) };
                }
                // SAFETY: The waiter is queued on this PI mutex.
                ret = unsafe {
                    bindings::rust_helper_futex_pi_state_wait_proxy(pi_state, to, waiter_ptr)
                };
                record(Stage::LockWait);
            }

            if ret != 0 {
                // SAFETY: A failed proxy wait permits one paired cleanup.
                if !unsafe {
                    bindings::rust_helper_futex_pi_state_cleanup_proxy(pi_state, waiter_ptr)
                } {
                    ret = 0;
                }
            }
            record(Stage::LockCleanup);

            // SAFETY: The waiter is dequeued, so the queue lock is safe to
            // acquire again.
            unsafe { bindings::rust_helper_futex_pi_state_q_lockptr_lock(q.as_mut_ptr()) };
        }

        // SAFETY: The queue lock is held and the PI state remains live.
        let res = unsafe { fixup_pi_owner(uaddr, q.as_mut_ptr(), ret == 0) };
        if res != 0 {
            ret = if res < 0 { res } else { 0 };
        }
        record(Stage::LockFixup);

        // SAFETY: The queue owns a PI entry and the queue lock pointer.
        unsafe {
            bindings::rust_helper_futex_pi_state_q_unqueue_pi(q.as_mut_ptr());
            bindings::rust_helper_futex_pi_state_q_lockptr_unlock(q.as_mut_ptr());
            bindings::rust_helper_futex_pi_state_q_put_drop_fph(q.as_mut_ptr());
        }
        record(Stage::LockRelease);
        break ret;
    };

    if !to.is_null() {
        // SAFETY: The wait completed and timer setup owns this timer.
        unsafe { bindings::rust_helper_futex_pi_state_destroy_timer(to) };
    }

    if ret == -(bindings::EINTR as c_int) {
        -(bindings::ERESTARTNOINTR as c_int)
    } else {
        ret
    }
}

/// Defines the production futex PI unlock entry.
///
/// # Safety
///
/// `uaddr` must identify a writable PI futex. `pop` must be valid when robust
/// unlock is requested.
#[export]
unsafe extern "C" fn futex_unlock_pi(
    uaddr: *mut u32,
    flags: c_uint,
    pop: *mut core::ffi::c_void,
) -> c_int {
    record(Stage::UnlockEntry);
    // SAFETY: This helper samples compile-time futex capability.
    if !unsafe { bindings::rust_helper_futex_pi_state_capable() } {
        return -(bindings::ENOSYS as c_int);
    }

    // SAFETY: The current task remains live for this operation.
    let current = unsafe { bindings::get_current() };
    // SAFETY: The current task remains live for this operation.
    let current_tid = unsafe { bindings::rust_helper_futex_pi_owner_task_pid(current) } as u32;
    let mut key = MaybeUninit::<FutexKey>::uninit();
    // SAFETY: The helper initializes the complete key.
    unsafe { bindings::rust_helper_futex_pi_state_key_init(key.as_mut_ptr()) };

    let ret = loop {
        let mut uval = MaybeUninit::<u32>::uninit();
        // SAFETY: The helper performs the ordinary user read.
        let ret =
            unsafe { bindings::rust_helper_futex_pi_state_read_user(uaddr, uval.as_mut_ptr()) };
        if ret != 0 {
            break ret;
        }
        // SAFETY: The user read succeeded and initialized this value.
        let uval = unsafe { uval.assume_init() };
        record(Stage::UnlockRead);
        if uval & TID_MASK != current_tid {
            break -(bindings::EPERM as c_int);
        }

        // SAFETY: The caller supplies writable futex storage.
        let ret =
            unsafe { bindings::rust_helper_futex_pi_state_get_key(uaddr, flags, key.as_mut_ptr()) };
        record(Stage::UnlockKey);
        if ret != 0 {
            break ret;
        }

        // SAFETY: The helper initializes the complete bucket reference.
        let mut bucket = unsafe { BucketGuard::new(key.as_mut_ptr()) };
        let hb = bucket.hash_bucket();
        // SAFETY: The bucket reference keeps the hash bucket live.
        unsafe { bindings::rust_helper_futex_pi_state_bucket_lock(hb) };
        record(Stage::UnlockBucket);

        let mut retry_handoff = false;
        let ret = 'bucket: loop {
            // SAFETY: The hash bucket lock protects the waiter list.
            let top =
                unsafe { bindings::rust_helper_futex_pi_owner_top_waiter(hb, key.as_mut_ptr()) };
            if top.is_null() {
                record(Stage::UnlockMode);
                let mut curval = MaybeUninit::<u32>::uninit();
                // SAFETY: The hash bucket lock is held and output is writable.
                let ret = unsafe {
                    bindings::rust_helper_futex_pi_owner_cmpxchg(
                        uaddr,
                        uval,
                        0,
                        curval.as_mut_ptr(),
                    )
                };
                if ret != 0 {
                    // SAFETY: This path acquired the bucket lock.
                    unsafe { bindings::rust_helper_futex_pi_state_bucket_unlock(hb) };
                    break 'bucket ret;
                }
                // SAFETY: The compare-and-exchange succeeded and initialized
                // the current value.
                let ret = if unsafe { curval.assume_init() } == uval {
                    0
                } else {
                    -(bindings::EAGAIN as c_int)
                };
                // SAFETY: This path acquired the bucket lock.
                unsafe { bindings::rust_helper_futex_pi_state_bucket_unlock(hb) };
                break 'bucket ret;
            }

            record(Stage::UnlockTop);
            // SAFETY: The top waiter remains stable under the bucket lock.
            let pi_state = unsafe { bindings::rust_helper_futex_pi_owner_q_state(top) };
            if pi_state.is_null()
                // SAFETY: The top waiter remains stable under the bucket lock.
                || unsafe { bindings::rust_helper_futex_pi_owner_pi_owner(pi_state) } != current
            {
                record(Stage::UnlockState);
                // SAFETY: This path acquired the bucket lock.
                unsafe { bindings::rust_helper_futex_pi_state_bucket_unlock(hb) };
                break 'bucket -(bindings::EINVAL as c_int);
            }

            // SAFETY: The queue holds a live PI-state reference.
            unsafe { bindings::rust_helper_futex_pi_state_wait_lock(pi_state) };
            record(Stage::UnlockWait);
            // SAFETY: The wait lock is held and the PI state remains live.
            let rt_waiter = unsafe { bindings::rust_helper_futex_pi_state_rt_top_waiter(pi_state) };
            if rt_waiter.is_null() {
                // SAFETY: The hash bucket and wait lock keep the stale entry
                // stable.
                unsafe {
                    bindings::rust_helper_futex_pi_state_q_set_drop_fph(top, key.as_mut_ptr());
                    bindings::rust_helper_futex_pi_state_q_unqueue_pi(top);
                    bindings::rust_helper_futex_pi_state_wait_unlock(pi_state);
                }
                record(Stage::UnlockStale);
                continue 'bucket;
            }

            // SAFETY: The top waiter holds a live PI-state reference.
            unsafe { bindings::rust_helper_futex_pi_owner_get(pi_state) };
            // SAFETY: This path acquired the bucket lock.
            unsafe { bindings::rust_helper_futex_pi_state_bucket_unlock(hb) };
            // SAFETY: The wait lock is held and the PI-state reference is live.
            let ret = unsafe { wake_futex_pi(uaddr, uval, pi_state, rt_waiter) };
            record(Stage::UnlockHandoff);
            retry_handoff = ret == -(bindings::EAGAIN as c_int);
            // SAFETY: Drop the reference acquired for the handoff.
            unsafe { bindings::rust_helper_futex_pi_owner_put(pi_state) };
            break 'bucket ret;
        };

        match ret {
            0 => break 0,
            value if value == -(bindings::EFAULT as c_int) => {
                // SAFETY: The caller supplies writable futex storage.
                let ret = unsafe { bindings::rust_helper_futex_pi_state_fault_in_writeable(uaddr) };
                record(Stage::UnlockFault);
                if ret != 0 {
                    break ret;
                }
            }
            value if value == -(bindings::EAGAIN as c_int) => {
                if !retry_handoff {
                    break ret;
                }
                // SAFETY: The caller permits rescheduling.
                unsafe { bindings::rust_helper_futex_pi_state_cond_resched() };
                record(Stage::UnlockRetry);
            }
            _ => {
                // SAFETY: The helper only records an unexpected error.
                unsafe { bindings::rust_helper_futex_pi_state_warn_once() };
                break ret;
            }
        }
    };

    if ret == 0 && flags & FLAG_ROBUST_UNLOCK != 0 {
        // SAFETY: Robust unlock requires a valid pending-owner pointer.
        if !unsafe { bindings::rust_helper_futex_pi_state_robust_clear(pop, flags) } {
            return -(bindings::EFAULT as c_int);
        }
        record(Stage::UnlockRobust);
    }
    record(Stage::UnlockComplete);
    ret
}
