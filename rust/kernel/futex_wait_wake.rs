// SPDX-License-Identifier: GPL-2.0-only

//! Native futex wait and wake state machines.
//!
//! Rust directly defines `futex_wake()`, `__futex_wait()`, and `futex_wait()`.
//! It owns wake matching, priority-inheritance rejection, wake limits, wait
//! setup retry, timeout and signal selection, timer lifecycle, restart packet
//! selection, and terminal return values. C keeps futex keys and hash buckets,
//! queue layout, locks, user access, timers, wake queues, wake callbacks, and
//! the complete fallback implementations.

use crate::{
    bindings,
    ffi::{c_int, c_uint, c_void},
};
use core::{mem::MaybeUninit, pin::Pin};
use macros::export;

#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type BucketRef = bindings::futex_bucket_ref;
type FutexKey = bindings::futex_key;
type FutexQ = bindings::futex_q;
type HashBucket = bindings::futex_hash_bucket;
type HrtimerSleeper = bindings::hrtimer_sleeper;
type WakeQHead = bindings::wake_q_head;
type WakeIter = bindings::rust_futex_wake_iter;

const FLAGS_STRICT: c_uint = bindings::RUST_FUTEX_FLAGS_STRICT as c_uint;
const FLAGS_SHARED: c_uint = bindings::RUST_FUTEX_WAIT_WAKE_FLAGS_SHARED as c_uint;

const WAKE_SKIP: u32 = bindings::RUST_FUTEX_WAKE_SKIP;
const WAKE_REJECT: u32 = bindings::RUST_FUTEX_WAKE_REJECT;
const WAKE_TASK: u32 = bindings::RUST_FUTEX_WAKE_TASK;

const WAIT_RETRY: u32 = bindings::RUST_FUTEX_WAIT_RETRY;
const WAIT_WOKEN: u32 = bindings::RUST_FUTEX_WAIT_WOKEN;
const WAIT_TIMEOUT: u32 = bindings::RUST_FUTEX_WAIT_TIMEOUT;
const WAIT_SIGNAL: u32 = bindings::RUST_FUTEX_WAIT_SIGNAL;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    WakeEarly = 1,
    WakeKey = 2,
    WakeBucket = 3,
    WakePending = 4,
    WakeLocked = 5,
    WakeCommit = 6,
    WakeComplete = 7,
    WaitSetup = 8,
    WaitSleep = 9,
    WaitWoken = 10,
    WaitTimeout = 11,
    WaitSignal = 12,
    WaitRetry = 13,
    WaitComplete = 14,
    Timer = 15,
    Restart = 16,
    WakeOpEntry = 17,
    WakeOpKey = 18,
    WakeOpLocked = 19,
    WakeOpAtomic = 20,
    WakeOpRetryPrivate = 21,
    WakeOpRetryShared = 22,
    WakeOpWake1 = 23,
    WakeOpWake2 = 24,
    WakeOpCommit = 25,
    WakeOpComplete = 26,
}

#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
const STAGE_COUNT: usize = 27;
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST))]
    let _ = stage;
}

fn wake_action(matches: bool, has_pi: bool, bitset_matches: bool) -> u32 {
    if !matches {
        WAKE_SKIP
    } else if has_pi {
        WAKE_REJECT
    } else if !bitset_matches {
        WAKE_SKIP
    } else {
        WAKE_TASK
    }
}

fn wake_limit_reached(woken: c_int, limit: c_int) -> bool {
    woken >= limit
}

fn wait_step(woken: bool, timed_out: bool, signal_pending: bool) -> u32 {
    if woken {
        WAIT_WOKEN
    } else if timed_out {
        WAIT_TIMEOUT
    } else if signal_pending {
        WAIT_SIGNAL
    } else {
        WAIT_RETRY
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
        unsafe { bindings::rust_helper_futex_hash(key, value.as_mut_ptr()) };
        Self {
            // SAFETY: The helper initialized the complete bucket reference.
            value: unsafe { value.assume_init() },
        }
    }

    fn hash_bucket(&mut self) -> *mut HashBucket {
        // SAFETY: The bucket reference remains live for this guard.
        unsafe { bindings::rust_helper_futex_bucket_hb(&raw mut self.value) }
    }

    fn put(&mut self) {
        // SAFETY: This guard owns the reference returned by `futex_hash`.
        unsafe { bindings::rust_helper_futex_bucket_put(&raw mut self.value) };
    }
}

struct WakeOpBuckets {
    first: BucketGuard,
    second: BucketGuard,
}

impl WakeOpBuckets {
    /// Resolves both hash buckets for a wake-op request.
    ///
    /// # Safety
    ///
    /// Both keys must remain valid until this object is released.
    unsafe fn new(first: *mut FutexKey, second: *mut FutexKey) -> Self {
        Self {
            // SAFETY: The caller supplies two valid key objects.
            first: unsafe { BucketGuard::new(first) },
            // SAFETY: The caller supplies two valid key objects.
            second: unsafe { BucketGuard::new(second) },
        }
    }

    fn lock(&mut self) {
        // SAFETY: Both bucket references keep their buckets live.
        unsafe {
            bindings::rust_helper_futex_double_lock(
                self.first.hash_bucket(),
                self.second.hash_bucket(),
            )
        };
    }

    fn unlock(&mut self) {
        // SAFETY: This object acquired both bucket locks.
        unsafe {
            bindings::rust_helper_futex_double_unlock(
                self.first.hash_bucket(),
                self.second.hash_bucket(),
            )
        };
    }

    fn put(&mut self) {
        self.first.put();
        self.second.put();
    }

    fn finish(&mut self) {
        self.unlock();
        self.put();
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
        unsafe { bindings::rust_helper_futex_wake_q_init(this.value.as_mut_ptr()) };
    }

    fn flush(self: Pin<&mut Self>) {
        // SAFETY: The caller initialized this pinned object before use.
        let this = unsafe { self.get_unchecked_mut() };
        // SAFETY: Initialization completed before the first callback.
        let value = unsafe { this.value.assume_init_mut() };
        // SAFETY: This queue owns every task added by the configured callbacks.
        unsafe { bindings::rust_helper_futex_wake_q_flush(value) };
    }
}

/// Resets native futex counters and failure injection.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native futex stage counter.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machines.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one futex stage for the next injected failure.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the action for one matching futex waiter.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_wake_entry(matches: bool, has_pi: bool, bitset: bool) -> c_uint {
    wake_action(matches, has_pi, bitset)
}

/// Returns whether a wake operation reached its limit.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_wake_limit(woken: c_int, limit: c_int) -> bool {
    wake_limit_reached(woken, limit)
}

/// Returns the next action after one futex wait unqueue.
#[cfg(CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_futex_test_wait_step(woken: bool, timed_out: bool, signal: bool) -> c_uint {
    wait_step(woken, timed_out, signal)
}

/// Defines the production futex wake entry.
///
/// # Safety
///
/// `uaddr` must identify a readable futex address. `pop` must follow the
/// robust-list contract for the supplied flags.
#[export]
unsafe extern "C" fn futex_wake(
    uaddr: *mut u32,
    flags: c_uint,
    pop: *mut c_void,
    nr_wake: c_int,
    bitset: u32,
) -> c_int {
    record(Stage::Entry);
    if bitset == 0 {
        record(Stage::WakeEarly);
        record(Stage::WakeComplete);
        return -(bindings::EINVAL as c_int);
    }

    let mut key = MaybeUninit::<FutexKey>::uninit();
    // SAFETY: The output storage is writable and receives a complete key.
    unsafe { bindings::rust_helper_futex_key_init(key.as_mut_ptr()) };
    // SAFETY: The caller guarantees a readable futex address.
    let ret = unsafe { bindings::rust_helper_futex_get_key(uaddr, flags, key.as_mut_ptr()) };
    if ret != 0 {
        record(Stage::WakeKey);
        record(Stage::WakeComplete);
        return ret;
    }

    // SAFETY: The caller supplies the robust-list contract for these flags.
    if !unsafe { bindings::rust_helper_futex_robust_unlock(uaddr, flags, pop) } {
        record(Stage::WakeKey);
        record(Stage::WakeComplete);
        return -(bindings::EFAULT as c_int);
    }

    if flags & FLAGS_STRICT != 0 && nr_wake == 0 {
        record(Stage::WakeEarly);
        record(Stage::WakeComplete);
        return 0;
    }

    // SAFETY: The key was initialized successfully above.
    let mut bucket = unsafe { BucketGuard::new(key.as_mut_ptr()) };
    let hb = bucket.hash_bucket();
    record(Stage::WakeBucket);
    // SAFETY: The bucket reference keeps the hash bucket live.
    if !unsafe { bindings::rust_helper_futex_waiters_pending(hb) } {
        bucket.put();
        record(Stage::WakePending);
        record(Stage::WakeComplete);
        return 0;
    }

    // SAFETY: The bucket reference remains live and the queue is unpublished.
    unsafe { bindings::rust_helper_futex_bucket_lock(hb) };
    record(Stage::WakeLocked);

    let mut wake_q = WakeQueue::new();
    // SAFETY: `wake_q` stays in this stack slot until it is flushed below.
    let mut wake_q = unsafe { Pin::new_unchecked(&mut wake_q) };
    wake_q.as_mut().init();
    let mut iter = MaybeUninit::<WakeIter>::uninit();
    // SAFETY: The bucket lock is held and the iterator output is writable.
    unsafe { bindings::rust_helper_futex_wake_iter_init(iter.as_mut_ptr(), hb) };
    // SAFETY: The helper initialized the complete iterator.
    let mut iter = unsafe { iter.assume_init() };
    let mut woken = 0;
    let mut rejected = false;

    loop {
        // SAFETY: The bucket lock is held and the iterator captures the next
        // stable entry before the current entry can be removed.
        let q = unsafe { bindings::rust_helper_futex_wake_iter_next(&raw mut iter) };
        if q.is_null() {
            break;
        }

        // SAFETY: `q` is linked from the locked bucket and remains live until
        // this iteration decides to wake or skip it.
        let matches = unsafe { bindings::rust_helper_futex_q_matches(q, key.as_mut_ptr()) };
        // SAFETY: The entry belongs to the locked bucket.
        let has_pi = unsafe { bindings::rust_helper_futex_q_has_pi(q) };
        // SAFETY: The entry belongs to the locked bucket.
        let waiter_bitset = unsafe { bindings::rust_helper_futex_q_bitset(q) };
        let action = wake_action(matches, has_pi, waiter_bitset & bitset != 0);

        match action {
            WAKE_SKIP => {}
            WAKE_REJECT => {
                rejected = true;
                break;
            }
            WAKE_TASK => {
                // SAFETY: The callback follows the locked-bucket contract and
                // moves the task into the wake queue.
                // SAFETY: The pinned queue remains initialized and live.
                unsafe {
                    let wake_q_head = wake_q.as_mut().get_unchecked_mut().value.as_mut_ptr();
                    bindings::rust_helper_futex_q_wake(wake_q_head, q)
                };
                woken += 1;
                if wake_limit_reached(woken, nr_wake) {
                    break;
                }
            }
            _ => {}
        }
    }

    // SAFETY: This function acquired the bucket lock.
    unsafe { bindings::rust_helper_futex_bucket_unlock(hb) };
    wake_q.as_mut().flush();
    bucket.put();
    record(Stage::WakeCommit);
    record(Stage::WakeComplete);

    if rejected {
        -(bindings::EINVAL as c_int)
    } else {
        woken
    }
}

/// Defines the production atomic-wake entry.
///
/// # Safety
///
/// `uaddr1` must identify a readable futex address. `uaddr2` must identify a
/// writable futex address. The encoded operation must follow the futex ABI.
#[export]
unsafe extern "C" fn futex_wake_op(
    uaddr1: *mut u32,
    flags: c_uint,
    uaddr2: *mut u32,
    nr_wake: c_int,
    nr_wake2: c_int,
    op: c_int,
) -> c_int {
    record(Stage::WakeOpEntry);

    let mut key1 = MaybeUninit::<FutexKey>::uninit();
    let mut key2 = MaybeUninit::<FutexKey>::uninit();
    // SAFETY: Both output objects have writable storage.
    unsafe {
        bindings::rust_helper_futex_key_init(key1.as_mut_ptr());
        bindings::rust_helper_futex_key_init(key2.as_mut_ptr());
    }

    let mut refresh_keys = true;
    loop {
        if refresh_keys {
            // SAFETY: The caller guarantees readable and writable futex
            // addresses for the respective key lookups.
            let ret =
                unsafe { bindings::rust_helper_futex_get_key(uaddr1, flags, key1.as_mut_ptr()) };
            if ret != 0 {
                record(Stage::WakeOpKey);
                record(Stage::WakeOpComplete);
                return ret;
            }

            // SAFETY: The caller guarantees a writable second address.
            let ret = unsafe {
                bindings::rust_helper_futex_get_key_write(uaddr2, flags, key2.as_mut_ptr())
            };
            if ret != 0 {
                record(Stage::WakeOpKey);
                record(Stage::WakeOpComplete);
                return ret;
            }
        }

        // SAFETY: Both keys were initialized successfully above.
        let mut buckets = unsafe { WakeOpBuckets::new(key1.as_mut_ptr(), key2.as_mut_ptr()) };
        let hb1 = buckets.first.hash_bucket();
        let hb2 = buckets.second.hash_bucket();
        buckets.lock();
        record(Stage::WakeOpLocked);

        // SAFETY: The second bucket lock serializes the user atomic operation.
        let op_ret = unsafe { bindings::rust_helper_futex_wake_op_atomic(uaddr2, op as c_uint) };
        record(Stage::WakeOpAtomic);
        if op_ret < 0 {
            buckets.finish();
            if op_ret != -(bindings::EFAULT as c_int) && op_ret != -(bindings::EAGAIN as c_int) {
                record(Stage::WakeOpComplete);
                return op_ret;
            }

            if op_ret == -(bindings::EFAULT as c_int) {
                // SAFETY: The caller guarantees a writable futex address.
                let ret = unsafe { bindings::rust_helper_futex_fault_in_user_writeable(uaddr2) };
                if ret != 0 {
                    record(Stage::WakeOpComplete);
                    return ret;
                }
            }

            // SAFETY: This helper only yields the current task.
            unsafe { bindings::rust_helper_futex_cond_resched() };
            if flags & FLAGS_SHARED != 0 {
                record(Stage::WakeOpRetryShared);
                refresh_keys = true;
            } else {
                record(Stage::WakeOpRetryPrivate);
                refresh_keys = false;
            }
            continue;
        }

        let mut wake_q = WakeQueue::new();
        // SAFETY: `wake_q` stays in this stack slot until it is flushed below.
        let mut wake_q = unsafe { Pin::new_unchecked(&mut wake_q) };
        wake_q.as_mut().init();

        let mut woken = 0;
        let mut rejected = false;
        let mut iter = MaybeUninit::<WakeIter>::uninit();
        // SAFETY: The first bucket lock is held and the iterator is writable.
        unsafe { bindings::rust_helper_futex_wake_iter_init(iter.as_mut_ptr(), hb1) };
        // SAFETY: The helper initialized the complete iterator.
        let mut iter = unsafe { iter.assume_init() };

        loop {
            // SAFETY: The bucket lock is held and the iterator preserves the
            // next entry before the current entry can be removed.
            let q = unsafe { bindings::rust_helper_futex_wake_iter_next(&raw mut iter) };
            if q.is_null() {
                break;
            }

            // SAFETY: The entry belongs to the locked first bucket.
            let matches = unsafe { bindings::rust_helper_futex_q_matches(q, key1.as_mut_ptr()) };
            if !matches {
                continue;
            }
            // SAFETY: The entry belongs to the locked first bucket.
            if unsafe { bindings::rust_helper_futex_q_has_pi(q) } {
                rejected = true;
                break;
            }

            // SAFETY: The callback follows the locked-bucket contract.
            unsafe {
                let wake_q_head = wake_q.as_mut().get_unchecked_mut().value.as_mut_ptr();
                bindings::rust_helper_futex_q_wake(wake_q_head, q);
            }
            woken += 1;
            if wake_limit_reached(woken, nr_wake) {
                break;
            }
        }
        record(Stage::WakeOpWake1);

        if op_ret != 0 && !rejected {
            let mut second_woken = 0;
            let mut iter = MaybeUninit::<WakeIter>::uninit();
            // SAFETY: The second bucket lock is held and the iterator is
            // writable.
            unsafe { bindings::rust_helper_futex_wake_iter_init(iter.as_mut_ptr(), hb2) };
            // SAFETY: The helper initialized the complete iterator.
            let mut iter = unsafe { iter.assume_init() };

            loop {
                // SAFETY: The bucket lock is held and the iterator preserves
                // the next entry before the current entry can be removed.
                let q = unsafe { bindings::rust_helper_futex_wake_iter_next(&raw mut iter) };
                if q.is_null() {
                    break;
                }

                // SAFETY: The entry belongs to the locked second bucket.
                let matches =
                    unsafe { bindings::rust_helper_futex_q_matches(q, key2.as_mut_ptr()) };
                if !matches {
                    continue;
                }
                // SAFETY: The entry belongs to the locked second bucket.
                if unsafe { bindings::rust_helper_futex_q_has_pi(q) } {
                    rejected = true;
                    break;
                }

                // SAFETY: The callback follows the locked-bucket contract.
                unsafe {
                    let wake_q_head = wake_q.as_mut().get_unchecked_mut().value.as_mut_ptr();
                    bindings::rust_helper_futex_q_wake(wake_q_head, q);
                }
                second_woken += 1;
                if wake_limit_reached(second_woken, nr_wake2) {
                    break;
                }
            }
            woken += second_woken;
        }
        record(Stage::WakeOpWake2);

        buckets.finish();
        wake_q.as_mut().flush();
        record(Stage::WakeOpCommit);
        record(Stage::WakeOpComplete);

        return if rejected {
            -(bindings::EINVAL as c_int)
        } else {
            woken
        };
    }
}

/// Defines the production futex setup and wait loop entry.
///
/// # Safety
///
/// `uaddr` must identify a readable futex address. `to` must be a prepared
/// timer or null. The caller must permit sleeping.
#[export]
unsafe extern "C" fn __futex_wait(
    uaddr: *mut u32,
    flags: c_uint,
    val: u32,
    to: *mut HrtimerSleeper,
    bitset: u32,
) -> c_int {
    record(Stage::Entry);
    if bitset == 0 {
        record(Stage::WaitComplete);
        return -(bindings::EINVAL as c_int);
    }

    let mut q = MaybeUninit::<FutexQ>::uninit();
    // SAFETY: The helper initializes the complete queue entry.
    unsafe { bindings::rust_helper_futex_wait_init(q.as_mut_ptr(), bitset) };
    // SAFETY: The helper initialized the complete queue entry.
    let mut q = unsafe { q.assume_init() };
    // SAFETY: The current task remains live for this wait operation.
    let task = unsafe { bindings::get_current() };

    loop {
        // SAFETY: The caller guarantees a readable futex address and permits
        // the locking and user access performed by setup.
        let ret = unsafe {
            bindings::rust_helper_futex_wait_setup(
                uaddr,
                val,
                flags,
                &raw mut q,
                core::ptr::null_mut(),
                task,
            )
        };
        record(Stage::WaitSetup);
        if ret != 0 {
            record(Stage::WaitComplete);
            return ret;
        }

        // SAFETY: Setup queued `q` and the caller permits sleeping.
        unsafe { bindings::rust_helper_futex_do_wait(&raw mut q, to) };
        record(Stage::WaitSleep);

        // SAFETY: Setup queued this entry and wait completion permits one
        // paired unqueue operation.
        let still_queued = unsafe { bindings::rust_helper_futex_unqueue(&raw mut q) } != 0;
        // SAFETY: The timer remains live for the complete wait operation.
        let timed_out = unsafe { bindings::rust_helper_futex_timer_expired(to) };
        // SAFETY: The helper samples the current task signal state.
        let signal_pending = unsafe { bindings::rust_helper_futex_signal_pending() };
        let action = wait_step(!still_queued, timed_out, signal_pending);

        match action {
            WAIT_WOKEN => {
                record(Stage::WaitWoken);
                record(Stage::WaitComplete);
                return 0;
            }
            WAIT_TIMEOUT => {
                record(Stage::WaitTimeout);
                record(Stage::WaitComplete);
                return -(bindings::ETIMEDOUT as c_int);
            }
            WAIT_SIGNAL => {
                record(Stage::WaitSignal);
                record(Stage::WaitComplete);
                return -(bindings::ERESTARTSYS as c_int);
            }
            _ => record(Stage::WaitRetry),
        }
    }
}

/// Defines the production futex wait and restart preparation entry.
///
/// # Safety
///
/// `uaddr` must identify a readable futex address. `abs_time` must be valid
/// when non-null. The caller must permit sleeping.
#[export]
unsafe extern "C" fn futex_wait(
    uaddr: *mut u32,
    flags: c_uint,
    val: u32,
    abs_time: *mut i64,
    bitset: u32,
) -> c_int {
    let mut timeout = MaybeUninit::<HrtimerSleeper>::uninit();
    // SAFETY: The helper either initializes the complete timer or returns null.
    let to = unsafe {
        bindings::rust_helper_futex_setup_timer(abs_time.cast(), timeout.as_mut_ptr(), flags)
    };
    // SAFETY: The caller supplies the wait-address and sleep contract.
    let ret = unsafe { __futex_wait(uaddr, flags, val, to, bitset) };

    if to.is_null() {
        return ret;
    }

    // SAFETY: Setup initialized the timer and wait completion ended its use.
    unsafe { bindings::rust_helper_futex_destroy_timer(to) };
    record(Stage::Timer);

    if ret == -(bindings::ERESTARTSYS as c_int) {
        // SAFETY: The current task and restart inputs remain live.
        let task = unsafe { bindings::get_current() };
        record(Stage::Restart);
        // SAFETY: The helper fills the current task restart block and installs
        // the matching restart callback.
        return unsafe {
            bindings::rust_helper_futex_set_restart(
                task,
                uaddr,
                flags,
                val,
                abs_time.cast(),
                bitset,
            )
        } as c_int;
    }

    ret
}
