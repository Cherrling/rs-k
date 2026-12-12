// SPDX-License-Identifier: GPL-2.0-only

//! Native futex requeue state machine.
//!
//! Rust directly defines `futex_requeue()`. It owns argument validation,
//! compare-value checks, retry selection, wake and move budgets, PI proxy-lock
//! coordination, waiter traversal, and terminal result selection. C keeps
//! futex keys, hash buckets, plist layout, locks, user access, PI state,
//! proxy wake callbacks, wake queues, and the complete fallback implementation.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
};
use core::{mem::MaybeUninit, pin::Pin};
use macros::export;

#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type BucketRef = bindings::futex_bucket_ref;
type FutexKey = bindings::futex_key;
type FutexPiState = bindings::futex_pi_state;
type FutexQ = bindings::futex_q;
type HashBucket = bindings::futex_hash_bucket;
type HrtimerSleeper = bindings::hrtimer_sleeper;
type RequeueIter = bindings::rust_futex_requeue_iter;
type RtMutexWaiter = bindings::rt_mutex_waiter;
type Task = bindings::task_struct;
type WakeQHead = bindings::wake_q_head;

const RT_WAITER_SIZE: usize = bindings::RUST_FUTEX_REQUEUE_RT_MUTEX_WAITER_SIZE as usize;

#[repr(C, align(16))]
struct RtMutexWaiterStorage {
    _bytes: [u8; RT_WAITER_SIZE],
}

const FLAGS_SHARED: c_uint = bindings::RUST_FUTEX_FLAGS_SHARED as c_uint;

const ACTION_WAKE: u32 = bindings::RUST_FUTEX_REQUEUE_WAKE;
const ACTION_MOVE: u32 = bindings::RUST_FUTEX_REQUEUE_MOVE;

const Q_PLAIN: u32 = bindings::RUST_FUTEX_REQUEUE_PLAIN;
const Q_PI: u32 = bindings::RUST_FUTEX_REQUEUE_PI;

const PROXY_CONTINUE: u32 = bindings::RUST_FUTEX_REQUEUE_PROXY_CONTINUE;
const PROXY_WOKEN: u32 = bindings::RUST_FUTEX_REQUEUE_PROXY_WOKEN;
const PROXY_FAULT: u32 = bindings::RUST_FUTEX_REQUEUE_PROXY_FAULT;
const PROXY_RETRY: u32 = bindings::RUST_FUTEX_REQUEUE_PROXY_RETRY;

const WAIT_EARLY: u32 = bindings::RUST_FUTEX_REQUEUE_WAIT_EARLY;
const WAIT_LOCKED: u32 = bindings::RUST_FUTEX_REQUEUE_WAIT_LOCKED;
const WAIT_DONE: u32 = bindings::RUST_FUTEX_REQUEUE_WAIT_DONE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Validate = 1,
    PiPrepare = 2,
    Key1 = 3,
    Key2 = 4,
    Buckets = 5,
    Locked = 6,
    Compare = 7,
    Proxy = 8,
    Wake = 9,
    Move = 10,
    Complete = 11,
    RetryPrivate = 12,
    RetryShared = 13,
    Flush = 14,
    WaitEntry = 15,
    WaitValidate = 16,
    WaitTimer = 17,
    WaitKey = 18,
    WaitWaiter = 19,
    WaitSetup = 20,
    WaitSleep = 21,
    WaitSync = 22,
    WaitEarly = 23,
    WaitEarlyResult = 24,
    WaitLocked = 25,
    WaitDone = 26,
    WaitFixup = 27,
    WaitDrop = 28,
    WaitInvalid = 29,
    WaitComplete = 30,
}

#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
const STAGE_COUNT: usize = 31;
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_FUTEX_REQUEUE_KUNIT_TEST))]
    let _ = stage;
}

fn plain_action(task_count: c_int, nr_wake: c_int) -> u32 {
    if task_count <= nr_wake {
        ACTION_WAKE
    } else {
        ACTION_MOVE
    }
}

fn requeue_limit_reached(task_count: c_int, nr_wake: c_int, nr_requeue: c_int) -> bool {
    task_count - nr_wake >= nr_requeue
}

fn proxy_step(ret: c_int) -> u32 {
    match ret {
        0 => PROXY_CONTINUE,
        1 => PROXY_WOKEN,
        value if value == -(bindings::EFAULT as c_int) => PROXY_FAULT,
        value if value == -(bindings::EBUSY as c_int) || value == -(bindings::EAGAIN as c_int) => {
            PROXY_RETRY
        }
        _ => bindings::RUST_FUTEX_REQUEUE_PROXY_STOP,
    }
}

struct BucketGuard {
    value: BucketRef,
}

impl BucketGuard {
    /// Resolves the hash bucket for one futex key.
    ///
    /// # Safety
    ///
    /// `key` must remain valid for the duration of this call.
    unsafe fn new(key: *mut FutexKey) -> Self {
        let mut value = MaybeUninit::<BucketRef>::uninit();
        // SAFETY: The caller supplies a valid key and writable output storage.
        unsafe { bindings::rust_helper_futex_requeue_hash(key, value.as_mut_ptr()) };
        Self {
            // SAFETY: The helper initialized the complete bucket reference.
            value: unsafe { value.assume_init() },
        }
    }

    fn hash_bucket(&mut self) -> *mut HashBucket {
        // SAFETY: The bucket reference remains live for this guard.
        unsafe { bindings::rust_helper_futex_requeue_bucket_hb(&raw mut self.value) }
    }

    fn put(&mut self) {
        // SAFETY: This guard owns the reference returned by `futex_hash`.
        unsafe { bindings::rust_helper_futex_requeue_bucket_put(&raw mut self.value) };
    }
}

struct WakeQueue {
    value: MaybeUninit<WakeQHead>,
}

impl WakeQueue {
    fn new() -> Self {
        Self {
            value: MaybeUninit::uninit(),
        }
    }

    fn init(self: Pin<&mut Self>) {
        // SAFETY: The caller pins this object before initialization. The value
        // remains at this address until the queue is flushed.
        let this = unsafe { self.get_unchecked_mut() };
        // SAFETY: The helper initializes the complete wake queue.
        unsafe { bindings::rust_helper_futex_requeue_wake_q_init(this.value.as_mut_ptr()) };
    }

    fn flush(self: Pin<&mut Self>) {
        // SAFETY: The caller initialized this pinned object before use.
        let this = unsafe { self.get_unchecked_mut() };
        // SAFETY: Initialization completed before the first callback.
        let value = unsafe { this.value.assume_init_mut() };
        // SAFETY: This queue owns every task added by the configured callbacks.
        unsafe { bindings::rust_helper_futex_requeue_wake_q_flush(value) };
    }

    fn head(self: Pin<&mut Self>) -> *mut WakeQHead {
        // SAFETY: The caller initialized this pinned object before use.
        let this = unsafe { self.get_unchecked_mut() };
        this.value.as_mut_ptr()
    }
}

/// Releases the hash bucket references and locks acquired by one attempt.
///
/// # Safety
///
/// The bucket pointers must come from the two referenced guards. The lock and
/// waiter flags must describe every acquisition completed for this attempt.
unsafe fn release_buckets(
    bucket1: &mut BucketGuard,
    bucket2: &mut BucketGuard,
    hb1: *mut HashBucket,
    hb2: *mut HashBucket,
    locked: bool,
    waiters: bool,
) {
    if locked {
        // SAFETY: The caller completed the matching double-lock operation.
        unsafe { bindings::rust_helper_futex_requeue_double_unlock(hb1, hb2) };
    }
    if waiters {
        // SAFETY: The caller completed the matching target waiter increment.
        unsafe { bindings::rust_helper_futex_requeue_waiters_dec(hb2) };
    }
    bucket1.put();
    bucket2.put();
}

/// Resets native futex requeue counters and failure injection.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native futex requeue stage counter.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one futex requeue stage for the next injected failure.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the plain-futex action for one counted waiter.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_action(task_count: c_int, nr_wake: c_int) -> c_uint {
    plain_action(task_count, nr_wake)
}

/// Returns whether a requeue operation reached its traversal limit.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_limit(
    task_count: c_int,
    nr_wake: c_int,
    nr_requeue: c_int,
) -> bool {
    requeue_limit_reached(task_count, nr_wake, nr_requeue)
}

/// Returns the recovery step for one PI proxy-lock result.
#[cfg(CONFIG_FUTEX_REQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_requeue_test_proxy_step(ret: c_int) -> c_uint {
    proxy_step(ret)
}

/// Defines the production wait and PI-requeue completion entry.
///
/// # Safety
///
/// `uaddr` must identify a readable non-PI futex. `uaddr2` must identify a
/// writable PI futex. `abs_time` must be valid when non-null. The caller must
/// permit sleeping.
#[export]
unsafe extern "C" fn futex_wait_requeue_pi(
    uaddr: *mut u32,
    flags: c_uint,
    val: u32,
    abs_time: *mut i64,
    bitset: u32,
    uaddr2: *mut u32,
) -> c_int {
    record(Stage::WaitEntry);

    // SAFETY: This helper samples compile-time futex capability.
    if !unsafe { bindings::rust_helper_futex_requeue_pi_capable() } {
        record(Stage::WaitValidate);
        record(Stage::WaitComplete);
        return -(bindings::ENOSYS as c_int);
    }
    if uaddr == uaddr2 || bitset == 0 {
        record(Stage::WaitValidate);
        record(Stage::WaitComplete);
        return -(bindings::EINVAL as c_int);
    }

    let mut q = MaybeUninit::<FutexQ>::uninit();
    // SAFETY: The helper initializes the complete queue entry.
    unsafe { bindings::rust_helper_futex_requeue_wait_q_init(q.as_mut_ptr()) };

    let mut timeout = MaybeUninit::<HrtimerSleeper>::uninit();
    // SAFETY: The helper either initializes the complete timer or returns null.
    let to = unsafe {
        bindings::rust_helper_futex_wait_timer(abs_time.cast(), timeout.as_mut_ptr(), flags)
    };
    record(Stage::WaitTimer);

    let mut rt_waiter = MaybeUninit::<RtMutexWaiterStorage>::uninit();
    let rt_waiter_ptr = rt_waiter.as_mut_ptr().cast::<RtMutexWaiter>();
    // SAFETY: The helper initializes the complete rtmutex waiter.
    unsafe { bindings::rust_helper_futex_requeue_rt_waiter_init(rt_waiter_ptr) };
    record(Stage::WaitWaiter);

    let mut key2 = MaybeUninit::<FutexKey>::uninit();
    // SAFETY: The output object has writable storage.
    unsafe { bindings::rust_helper_futex_requeue_key_init(key2.as_mut_ptr()) };
    // SAFETY: The caller guarantees a writable target futex address.
    let ret = unsafe {
        bindings::rust_helper_futex_requeue_get_key(uaddr2, flags, key2.as_mut_ptr(), true)
    };
    record(Stage::WaitKey);
    if ret != 0 {
        if !to.is_null() {
            // SAFETY: Timer setup completed and the wait did not start.
            unsafe { bindings::rust_helper_futex_requeue_destroy_timer(to) };
        }
        record(Stage::WaitComplete);
        return ret;
    }

    // SAFETY: The initialized queue, waiter, and key remain live for the wait.
    unsafe {
        bindings::rust_helper_futex_requeue_q_configure(
            q.as_mut_ptr(),
            bitset,
            rt_waiter_ptr,
            key2.as_mut_ptr(),
        )
    };
    // SAFETY: The current task remains live for the complete operation.
    let task = unsafe { bindings::get_current() };
    // SAFETY: The caller supplies the wait setup, locking, and user-access
    // contract.
    let ret = unsafe {
        bindings::rust_helper_futex_requeue_wait_setup(
            uaddr,
            val,
            flags,
            q.as_mut_ptr(),
            key2.as_mut_ptr(),
            task,
        )
    };
    record(Stage::WaitSetup);
    if ret != 0 {
        if !to.is_null() {
            // SAFETY: Timer setup completed and the wait did not start.
            unsafe { bindings::rust_helper_futex_requeue_destroy_timer(to) };
        }
        record(Stage::WaitComplete);
        return ret;
    }

    // SAFETY: Setup queued the entry and the caller permits sleeping.
    unsafe { bindings::rust_helper_futex_requeue_do_wait(q.as_mut_ptr(), to) };
    record(Stage::WaitSleep);

    // SAFETY: Wait completion permits one synchronized requeue state read.
    let state = unsafe { bindings::rust_helper_futex_requeue_wait_state(q.as_mut_ptr()) };
    record(Stage::WaitSync);

    let ret = match state {
        WAIT_EARLY => {
            record(Stage::WaitEarly);
            // SAFETY: The early-wake state leaves the entry on its original
            // source key.
            let key = unsafe { bindings::rust_helper_futex_requeue_wait_q_key(q.as_mut_ptr()) };
            // SAFETY: The queue keeps its source key live in this state.
            let mut bucket = unsafe { BucketGuard::new(key) };
            let hb = bucket.hash_bucket();
            // SAFETY: The bucket reference keeps the bucket live.
            unsafe { bindings::rust_helper_futex_requeue_bucket_lock(hb) };
            // SAFETY: The source bucket lock serializes early unqueue.
            unsafe { bindings::rust_helper_futex_requeue_early_unqueue(q.as_mut_ptr(), hb) };
            // SAFETY: The configured timer remains live.
            let timed_out = unsafe { bindings::rust_helper_futex_requeue_timer_expired(to) };
            // SAFETY: This helper samples the current task signal state.
            let signal = unsafe { bindings::rust_helper_futex_requeue_signal_pending() };
            // SAFETY: This function acquired the source bucket lock.
            unsafe { bindings::rust_helper_futex_requeue_bucket_unlock(hb) };
            bucket.put();
            record(Stage::WaitEarlyResult);

            if timed_out {
                -(bindings::ETIMEDOUT as c_int)
            } else if signal {
                -(bindings::ERESTARTNOINTR as c_int)
            } else {
                -(bindings::EWOULDBLOCK as c_int)
            }
        }
        WAIT_LOCKED => {
            record(Stage::WaitLocked);
            // SAFETY: The synchronized state makes PI owner inspection valid.
            if unsafe { bindings::rust_helper_futex_requeue_wait_q_fixup_needed(q.as_mut_ptr()) } {
                // SAFETY: The queued PI entry owns a stable lock pointer.
                unsafe { bindings::rust_helper_futex_requeue_wait_q_lock(q.as_mut_ptr()) };
                // SAFETY: The requeue acquired the target for this waiter.
                let ret = unsafe {
                    bindings::rust_helper_futex_requeue_fixup_pi_owner(uaddr2, q.as_mut_ptr(), true)
                };
                // SAFETY: The queued entry owns the initial PI-state reference.
                unsafe { bindings::rust_helper_futex_requeue_wait_q_put_pi_state(q.as_mut_ptr()) };
                // SAFETY: This branch acquired the queue lock pointer.
                unsafe { bindings::rust_helper_futex_requeue_wait_q_unlock(q.as_mut_ptr()) };
                record(Stage::WaitFixup);
                if ret < 0 {
                    ret
                } else {
                    0
                }
            } else {
                0
            }
        }
        WAIT_DONE => {
            record(Stage::WaitDone);
            // SAFETY: The synchronized state owns a live PI mutex.
            let pi_mutex =
                unsafe { bindings::rust_helper_futex_requeue_wait_q_pi_mutex(q.as_mut_ptr()) };
            // SAFETY: The waiter is queued on this PI mutex.
            let mut ret = unsafe {
                bindings::rust_helper_futex_requeue_wait_proxy_lock(pi_mutex, to, rt_waiter_ptr)
            };
            if ret != 0 {
                // SAFETY: A failed proxy wait permits one paired cleanup.
                let cleanup = unsafe {
                    bindings::rust_helper_futex_requeue_proxy_cleanup(pi_mutex, rt_waiter_ptr)
                };
                if !cleanup {
                    ret = 0;
                }
            }

            // SAFETY: The waiter is no longer queued on the PI mutex.
            unsafe { bindings::rust_helper_futex_requeue_wait_q_lock(q.as_mut_ptr()) };
            // SAFETY: The rtmutex waiter storage remains live.
            unsafe { bindings::rust_helper_futex_requeue_free_waiter(rt_waiter_ptr) };
            // SAFETY: The locked queue permits owner repair.
            let res = unsafe {
                bindings::rust_helper_futex_requeue_fixup_pi_owner(uaddr2, q.as_mut_ptr(), ret == 0)
            };
            if res != 0 {
                ret = if res < 0 { res } else { 0 };
            }
            // SAFETY: The queue still owns a PI waiter entry.
            unsafe { bindings::rust_helper_futex_requeue_unqueue_pi(q.as_mut_ptr()) };
            // SAFETY: This branch acquired the queue lock pointer.
            unsafe { bindings::rust_helper_futex_requeue_wait_q_unlock(q.as_mut_ptr()) };
            record(Stage::WaitFixup);

            if ret == -(bindings::EINTR as c_int) {
                -(bindings::EWOULDBLOCK as c_int)
            } else {
                ret
            }
        }
        _ => {
            record(Stage::WaitInvalid);
            -(bindings::EINVAL as c_int)
        }
    };

    // SAFETY: Any wake-side transition that retained a private-hash reference
    // transfers its release to this completion path.
    unsafe { bindings::rust_helper_futex_requeue_put_drop_fph(q.as_mut_ptr()) };
    record(Stage::WaitDrop);

    if !to.is_null() {
        // SAFETY: The wait completed and timer setup owns this stack timer.
        unsafe { bindings::rust_helper_futex_requeue_destroy_timer(to) };
    }
    record(Stage::WaitComplete);

    ret
}

/// Defines the production futex requeue entry.
///
/// # Safety
///
/// `uaddr1` and `uaddr2` must identify readable futex addresses. `uaddr2`
/// must also permit an atomic write when `requeue_pi` is nonzero. `cmpval`
/// must be null or point to a valid expected value.
#[export]
unsafe extern "C" fn futex_requeue(
    uaddr1: *mut u32,
    flags1: c_uint,
    uaddr2: *mut u32,
    flags2: c_uint,
    nr_wake: c_int,
    nr_requeue: c_int,
    cmpval: *mut u32,
    requeue_pi: c_int,
) -> c_int {
    record(Stage::Entry);
    if nr_wake < 0 || nr_requeue < 0 {
        record(Stage::Validate);
        return -(bindings::EINVAL as c_int);
    }

    let requeue_pi = requeue_pi != 0;
    if requeue_pi {
        // SAFETY: This helper samples compile-time futex capability.
        if !unsafe { bindings::rust_helper_futex_requeue_pi_capable() } {
            record(Stage::Validate);
            return -(bindings::ENOSYS as c_int);
        }
        if uaddr1 == uaddr2 || nr_wake != 1 {
            record(Stage::Validate);
            return -(bindings::EINVAL as c_int);
        }
        // SAFETY: This reserves the current task's PI state cache.
        if unsafe { bindings::rust_helper_futex_requeue_refill_pi_state() } != 0 {
            record(Stage::PiPrepare);
            return -(bindings::ENOMEM as c_int);
        }
    }

    let mut wake_q = WakeQueue::new();
    // SAFETY: `wake_q` stays in this stack slot until it is flushed below.
    let mut wake_q = unsafe { Pin::new_unchecked(&mut wake_q) };
    wake_q.as_mut().init();

    let mut task_count = 0;
    let mut pi_state = core::ptr::null_mut::<FutexPiState>();
    let mut ret: c_int;

    'retry: loop {
        let mut key1 = MaybeUninit::<FutexKey>::uninit();
        let mut key2 = MaybeUninit::<FutexKey>::uninit();
        // SAFETY: Both outputs are writable and receive complete keys.
        unsafe {
            bindings::rust_helper_futex_requeue_key_init(key1.as_mut_ptr());
            bindings::rust_helper_futex_requeue_key_init(key2.as_mut_ptr());
        }
        // SAFETY: The caller guarantees readable source and target addresses.
        let key_ret = unsafe {
            bindings::rust_helper_futex_requeue_get_key(uaddr1, flags1, key1.as_mut_ptr(), false)
        };
        record(Stage::Key1);
        if key_ret != 0 {
            return key_ret;
        }
        // SAFETY: The caller guarantees target access for the selected mode.
        let key_ret = unsafe {
            bindings::rust_helper_futex_requeue_get_key(
                uaddr2,
                flags2,
                key2.as_mut_ptr(),
                requeue_pi,
            )
        };
        record(Stage::Key2);
        if key_ret != 0 {
            return key_ret;
        }

        if requeue_pi {
            // SAFETY: Both keys were initialized successfully above.
            if unsafe {
                bindings::rust_helper_futex_requeue_key_match(key1.as_mut_ptr(), key2.as_mut_ptr())
            } {
                record(Stage::Validate);
                return -(bindings::EINVAL as c_int);
            }
        }

        'private: loop {
            // SAFETY: Both keys remain initialized and valid for this attempt.
            let mut bucket1 = unsafe { BucketGuard::new(key1.as_mut_ptr()) };
            // SAFETY: Both keys remain initialized and valid for this attempt.
            let mut bucket2 = unsafe { BucketGuard::new(key2.as_mut_ptr()) };
            let hb1 = bucket1.hash_bucket();
            let hb2 = bucket2.hash_bucket();
            record(Stage::Buckets);

            // SAFETY: Both bucket references remain live for this attempt.
            unsafe {
                bindings::rust_helper_futex_requeue_waiters_inc(hb2);
                bindings::rust_helper_futex_requeue_double_lock(hb1, hb2);
            }
            record(Stage::Locked);
            ret = 0;

            if !cmpval.is_null() {
                let mut curval = MaybeUninit::<u32>::uninit();
                // SAFETY: The source address is readable and both locks are held.
                let read_ret = unsafe {
                    bindings::rust_helper_futex_requeue_value_locked(uaddr1, curval.as_mut_ptr())
                };
                record(Stage::Compare);
                if read_ret != 0 {
                    // SAFETY: This attempt acquired both locks and incremented
                    // the target waiter count.
                    unsafe { release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true) };

                    let mut user_value = MaybeUninit::<u32>::uninit();
                    // SAFETY: The caller guarantees a readable source address.
                    let user_ret = unsafe {
                        bindings::rust_helper_futex_requeue_user_value(
                            uaddr1,
                            user_value.as_mut_ptr(),
                        )
                    };
                    if user_ret != 0 {
                        return user_ret;
                    }

                    if flags1 & FLAGS_SHARED == 0 {
                        record(Stage::RetryPrivate);
                        continue 'private;
                    }
                    record(Stage::RetryShared);
                    continue 'retry;
                }

                // SAFETY: The helper initialized the value on success.
                let curval = unsafe { curval.assume_init() };
                // SAFETY: A non-null `cmpval` points to a valid expected value.
                if curval != unsafe { *cmpval } {
                    ret = -(bindings::EAGAIN as c_int);
                    // SAFETY: This attempt acquired both locks and incremented
                    // the target waiter count.
                    unsafe { release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true) };
                    wake_q.as_mut().flush();
                    record(Stage::Flush);
                    return ret;
                }
            }

            if requeue_pi {
                record(Stage::Proxy);
                let mut exiting = core::ptr::null_mut::<Task>();
                let mut top_value = MaybeUninit::<u32>::uninit();
                // SAFETY: The target address is writable for PI requeue.
                let value_ret = unsafe {
                    bindings::rust_helper_futex_requeue_value_locked(uaddr2, top_value.as_mut_ptr())
                };
                // SAFETY: This helper samples the configured fault injection.
                let should_fail = unsafe { bindings::rust_helper_futex_requeue_should_fail_pi() };
                if value_ret != 0 || should_fail {
                    ret = -(bindings::EFAULT as c_int);
                } else {
                    // SAFETY: The source bucket lock is held.
                    let top = unsafe {
                        bindings::rust_helper_futex_requeue_top_waiter(hb1, key1.as_mut_ptr())
                    };
                    if top.is_null() {
                        ret = 0;
                    } else {
                        // SAFETY: `top` belongs to the locked source bucket.
                        let kind = unsafe { bindings::rust_helper_futex_requeue_q_kind(top) };
                        // SAFETY: The target key remains initialized.
                        let target_matches = unsafe {
                            bindings::rust_helper_futex_requeue_q_target_matches(
                                top,
                                key2.as_mut_ptr(),
                            )
                        };
                        if kind != Q_PI || !target_matches {
                            ret = -(bindings::EINVAL as c_int);
                        } else {
                            // SAFETY: This marks or ignores an early wakeup
                            // before the proxy-lock transition.
                            if !unsafe {
                                bindings::rust_helper_futex_requeue_pi_prepare(
                                    top,
                                    core::ptr::null_mut(),
                                )
                            } {
                                // SAFETY: The source bucket lock is held and
                                // the top waiter remains linked.
                                unsafe { bindings::rust_helper_futex_requeue_drop_top(top, hb1) };
                                ret = -(bindings::EAGAIN as c_int);
                            } else {
                                let mut next_pi_state = pi_state;
                                // SAFETY: Both bucket locks are held, the target
                                // key is valid, and the top waiter is prepared.
                                let lock_ret = unsafe {
                                    bindings::rust_helper_futex_requeue_lock_pi_atomic(
                                        uaddr2,
                                        hb2,
                                        key2.as_mut_ptr(),
                                        &raw mut next_pi_state,
                                        bindings::rust_helper_futex_requeue_q_task(top),
                                        &raw mut exiting,
                                        nr_requeue,
                                    )
                                };
                                pi_state = next_pi_state;
                                ret = lock_ret;

                                match proxy_step(lock_ret) {
                                    PROXY_WOKEN => {
                                        // SAFETY: The proxy acquired the target
                                        // for the prepared top waiter.
                                        unsafe {
                                            bindings::rust_helper_futex_requeue_pi_wake(
                                                top,
                                                key2.as_mut_ptr(),
                                                hb2,
                                            )
                                        };
                                        task_count += 1;
                                        ret = 0;
                                    }
                                    PROXY_CONTINUE => {}
                                    _ => {
                                        // SAFETY: A failed proxy transition
                                        // must rewind the waiter's state.
                                        unsafe {
                                            bindings::rust_helper_futex_requeue_pi_complete(
                                                top, lock_ret,
                                            )
                                        };
                                    }
                                }
                            }
                        }
                    }
                }

                match proxy_step(ret) {
                    PROXY_FAULT => {
                        // SAFETY: This attempt acquired both locks and
                        // incremented the target waiter count.
                        unsafe {
                            release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true)
                        };
                        // SAFETY: The target address is writable for PI requeue.
                        let fault_ret = unsafe {
                            bindings::rust_helper_futex_requeue_fault_in_writeable(uaddr2)
                        };
                        if fault_ret != 0 {
                            return fault_ret;
                        }
                        record(Stage::RetryShared);
                        continue 'retry;
                    }
                    PROXY_RETRY => {
                        // SAFETY: This attempt acquired both locks and
                        // incremented the target waiter count.
                        unsafe {
                            release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true)
                        };
                        // SAFETY: `exiting` is null or owns a task reference
                        // created by `futex_lock_pi_atomic`.
                        unsafe {
                            bindings::rust_helper_futex_requeue_wait_owner(ret, exiting);
                            bindings::rust_helper_futex_requeue_cond_resched();
                        }
                        record(Stage::RetryShared);
                        continue 'retry;
                    }
                    PROXY_CONTINUE | PROXY_WOKEN => {}
                    _ => {
                        // SAFETY: This attempt acquired both locks and
                        // incremented the target waiter count.
                        unsafe {
                            release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true)
                        };
                        // SAFETY: A non-null PI state owns an initial reference.
                        unsafe { bindings::rust_helper_futex_requeue_put_pi_state(pi_state) };
                        wake_q.as_mut().flush();
                        record(Stage::Flush);
                        return ret;
                    }
                }
            }

            let mut iter = MaybeUninit::<RequeueIter>::uninit();
            // SAFETY: The source bucket lock is held and output is writable.
            unsafe { bindings::rust_helper_futex_requeue_iter_init(iter.as_mut_ptr(), hb1) };
            // SAFETY: The helper initialized the complete iterator.
            let mut iter = unsafe { iter.assume_init() };

            loop {
                if requeue_limit_reached(task_count, nr_wake, nr_requeue) {
                    break;
                }

                // SAFETY: The source bucket lock is held and the iterator
                // captures the next stable entry before removal.
                let q = unsafe { bindings::rust_helper_futex_requeue_iter_next(&raw mut iter) };
                if q.is_null() {
                    break;
                }
                // SAFETY: `q` belongs to the locked source bucket.
                if !unsafe { bindings::rust_helper_futex_requeue_q_matches(q, key1.as_mut_ptr()) } {
                    continue;
                }

                // SAFETY: `q` remains linked while the source lock is held.
                let kind = unsafe { bindings::rust_helper_futex_requeue_q_kind(q) };
                if (requeue_pi && kind != Q_PI) || (!requeue_pi && kind != Q_PLAIN) {
                    ret = -(bindings::EINVAL as c_int);
                    break;
                }

                if !requeue_pi {
                    task_count += 1;
                    if plain_action(task_count, nr_wake) == ACTION_WAKE {
                        // SAFETY: The callback follows the locked-bucket
                        // contract and moves the task into the wake queue.
                        unsafe {
                            bindings::rust_helper_futex_requeue_q_wake(wake_q.as_mut().head(), q)
                        };
                        record(Stage::Wake);
                    } else {
                        // SAFETY: Both bucket locks are held and both bucket
                        // references keep the queues live.
                        unsafe {
                            bindings::rust_helper_futex_requeue_move(q, hb1, hb2, key2.as_mut_ptr())
                        };
                        record(Stage::Move);
                    }
                    continue;
                }

                // SAFETY: The target key remains initialized and the entry
                // still belongs to the locked source bucket.
                if !unsafe {
                    bindings::rust_helper_futex_requeue_q_target_matches(q, key2.as_mut_ptr())
                } {
                    ret = -(bindings::EINVAL as c_int);
                    break;
                }

                // SAFETY: The source entry references live PI state.
                unsafe { bindings::rust_helper_futex_requeue_get_pi_state(pi_state) };
                // SAFETY: The entry remains stable under the source lock.
                if !unsafe { bindings::rust_helper_futex_requeue_pi_prepare(q, pi_state) } {
                    // SAFETY: Drop the extra reference because the waiter is
                    // already leaving and accepts no requeue.
                    unsafe { bindings::rust_helper_futex_requeue_put_pi_state(pi_state) };
                    continue;
                }

                // SAFETY: The prepared entry references live PI state.
                ret = unsafe { bindings::rust_helper_futex_requeue_start_proxy_lock(pi_state, q) };
                match ret {
                    1 => {
                        // SAFETY: The waiter owns the rtmutex and receives the
                        // target key and bucket lock transition.
                        unsafe {
                            bindings::rust_helper_futex_requeue_pi_wake(q, key2.as_mut_ptr(), hb2)
                        };
                        task_count += 1;
                        record(Stage::Complete);
                    }
                    0 => {
                        // SAFETY: Both bucket locks are held and the waiter is
                        // queued on the target rtmutex.
                        unsafe {
                            bindings::rust_helper_futex_requeue_move(
                                q,
                                hb1,
                                hb2,
                                key2.as_mut_ptr(),
                            );
                            bindings::rust_helper_futex_requeue_pi_complete(q, 0);
                        };
                        task_count += 1;
                        record(Stage::Move);
                        record(Stage::Complete);
                    }
                    _ => {
                        // SAFETY: The failed proxy transition owns the extra
                        // PI-state reference stored in this queue entry.
                        unsafe {
                            bindings::rust_helper_futex_requeue_clear_q_pi_state(q);
                            bindings::rust_helper_futex_requeue_put_pi_state(pi_state);
                            bindings::rust_helper_futex_requeue_pi_complete(q, ret);
                        };
                        record(Stage::Complete);
                        break;
                    }
                }
            }

            // SAFETY: This function owns the initial proxy-lock reference.
            unsafe { bindings::rust_helper_futex_requeue_put_pi_state(pi_state) };
            // SAFETY: This attempt acquired both locks and incremented the
            // target waiter count.
            unsafe { release_buckets(&mut bucket1, &mut bucket2, hb1, hb2, true, true) };
            wake_q.as_mut().flush();
            record(Stage::Flush);

            if ret != 0 {
                return ret;
            }
            return task_count;
        }
    }
}
