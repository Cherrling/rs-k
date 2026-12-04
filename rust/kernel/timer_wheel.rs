// SPDX-License-Identifier: GPL-2.0

//! Native timer wheel state, insertion, cancellation, expiry, and migration.
//!
//! Rust owns wheel bucket selection, update shortcuts, timer-base migration,
//! pending removal, cancellation retry, next-expiry recalculation, expiry
//! collection, callback sequencing, CPU-hotplug migration, pending state,
//! stack timer lifetime order, and jiffy rounding.

use crate::{bindings, ffi::c_char};
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type HListHead = bindings::hlist_head;
type TimerBase = bindings::timer_base;
type TimerList = bindings::timer_list;
type WheelLock = bindings::timer_wheel_lock;

const MOD_TIMER_PENDING_ONLY: c_uint = 0x01;
const MOD_TIMER_REDUCE: c_uint = 0x02;
const MOD_TIMER_NOTPENDING: c_uint = 0x04;

const LVL_CLK_SHIFT: c_uint = 3;
const LVL_CLK_DIV: usize = 1 << LVL_CLK_SHIFT;
const LVL_CLK_MASK: usize = LVL_CLK_DIV - 1;
const LVL_BITS: c_uint = 6;
const LVL_SIZE: usize = 1 << LVL_BITS;
const LVL_MASK: usize = LVL_SIZE - 1;
const LVL_DEPTH: c_uint = if bindings::CONFIG_HZ > 100 { 9 } else { 8 };
const WHEEL_SIZE: c_uint = (LVL_SIZE * LVL_DEPTH as usize) as c_uint;
const NR_BASES: c_uint = if cfg!(CONFIG_NO_HZ_COMMON) { 3 } else { 1 };

const fn lvl_shift(level: c_uint) -> c_uint {
    level * LVL_CLK_SHIFT
}

const fn lvl_gran(level: c_uint) -> usize {
    1 << lvl_shift(level)
}

const fn lvl_offs(level: c_uint) -> usize {
    level as usize * LVL_SIZE
}

const fn lvl_start(level: c_uint) -> usize {
    (LVL_SIZE - 1) << ((level - 1) * LVL_CLK_SHIFT)
}

const WHEEL_TIMEOUT_CUTOFF: usize = lvl_start(LVL_DEPTH);
const WHEEL_TIMEOUT_MAX: usize = WHEEL_TIMEOUT_CUTOFF - lvl_gran(LVL_DEPTH - 1);
const TIMER_NEXT_MAX_DELTA: usize = bindings::TIMER_NEXT_MAX_DELTA as usize;

#[inline]
fn time_before(left: usize, right: usize) -> bool {
    (left.wrapping_sub(right) as isize) < 0
}

#[inline]
fn time_before_eq(left: usize, right: usize) -> bool {
    (left.wrapping_sub(right) as isize) <= 0
}

#[inline]
fn time_after(left: usize, right: usize) -> bool {
    time_before(right, left)
}

#[inline]
fn time_after_eq(left: usize, right: usize) -> bool {
    time_before_eq(right, left)
}

const JIFFY_SKEW_PER_CPU: usize = 3;

/// Rounds an absolute jiffies value using one supplied observation time.
fn round_jiffies_at(j: usize, cpu: c_int, force_up: bool, now: usize) -> usize {
    let original = j;
    let skew = (cpu as isize).wrapping_mul(JIFFY_SKEW_PER_CPU as isize) as usize;
    let skewed = j.wrapping_add(skew);
    let hz = bindings::CONFIG_HZ as usize;
    let rem = skewed % hz;
    let rounded = if rem < hz / 4 && !force_up {
        skewed.wrapping_sub(rem)
    } else {
        skewed.wrapping_sub(rem).wrapping_add(hz)
    };
    let result = rounded.wrapping_sub(skew);

    if time_after(result, now) {
        result
    } else {
        original
    }
}

/// Rounds an absolute jiffies value against the current observation time.
fn round_jiffies_common(j: usize, cpu: c_int, force_up: bool) -> usize {
    round_jiffies_at(j, cpu, force_up, current_jiffies())
}

#[inline]
fn current_jiffies() -> usize {
    // SAFETY: The helper returns the current global jiffies value.
    unsafe { bindings::rust_helper_timer_wheel_jiffies() }
}

#[inline]
fn current_cpu() -> c_int {
    // SAFETY: The helper returns the current preemption-safe CPU number.
    unsafe { bindings::raw_smp_processor_id() as c_int }
}

/// Rounds a relative jiffy delay for an explicit CPU.
#[export]
extern "C" fn __round_jiffies_relative(j: usize, cpu: c_int) -> usize {
    let now = current_jiffies();
    round_jiffies_at(j.wrapping_add(now), cpu, false, current_jiffies()).wrapping_sub(now)
}

/// Rounds an absolute jiffies value for the current CPU.
#[export]
extern "C" fn round_jiffies(j: usize) -> usize {
    round_jiffies_common(j, current_cpu(), false)
}

/// Rounds a relative jiffy delay for the current CPU.
#[export]
extern "C" fn round_jiffies_relative(j: usize) -> usize {
    __round_jiffies_relative(j, current_cpu())
}

/// Rounds a relative jiffy delay up for an explicit CPU.
#[export]
extern "C" fn __round_jiffies_up_relative(j: usize, cpu: c_int) -> usize {
    let now = current_jiffies();
    round_jiffies_at(j.wrapping_add(now), cpu, true, current_jiffies()).wrapping_sub(now)
}

/// Rounds an absolute jiffies value up for the current CPU.
#[export]
extern "C" fn round_jiffies_up(j: usize) -> usize {
    round_jiffies_common(j, current_cpu(), true)
}

/// Rounds a relative jiffy delay up for the current CPU.
#[export]
extern "C" fn round_jiffies_up_relative(j: usize) -> usize {
    __round_jiffies_up_relative(j, current_cpu())
}

/// Initializes a debug-object-tracked timer stored on the stack.
///
/// # Safety
///
/// `timer` must identify writable timer storage that remains live until the
/// matching `timer_destroy_on_stack()` call.
#[export]
unsafe extern "C" fn timer_init_key_on_stack(
    timer: *mut TimerList,
    function: Option<unsafe extern "C" fn(*mut TimerList)>,
    flags: c_uint,
    name: *const c_char,
    key: *mut bindings::lock_class_key,
) {
    // SAFETY: The caller supplies writable timer storage and matching key
    // storage for the initializer contract.
    unsafe {
        bindings::rust_helper_timer_wheel_debug_init_on_stack(timer);
        bindings::rust_helper_timer_wheel_init_common(timer, function, flags, name, key);
    }
}

/// Releases the debug-object state of a stack timer.
///
/// # Safety
///
/// `timer` must identify a live timer initialized by
/// `timer_init_key_on_stack()`.
#[export]
unsafe extern "C" fn timer_destroy_on_stack(timer: *mut TimerList) {
    // SAFETY: The caller keeps the initialized timer live for this call.
    unsafe { bindings::rust_helper_timer_wheel_debug_destroy_on_stack(timer) };
}

/// Converts an absolute expiry and level into a wheel index and bucket expiry.
fn calc_index(expires: usize, level: c_uint) -> (c_uint, usize) {
    let shifted = (expires >> lvl_shift(level)).wrapping_add(1);
    let bucket_expiry = shifted << lvl_shift(level);
    let index = lvl_offs(level) + (shifted & LVL_MASK);
    (index as c_uint, bucket_expiry)
}

/// Selects the timer wheel level and bucket for an absolute expiry.
fn calc_wheel_index(expires: usize, clk: usize) -> (c_uint, usize) {
    let mut expires = expires;
    let delta = expires.wrapping_sub(clk);

    if delta < lvl_start(1) {
        calc_index(expires, 0)
    } else if delta < lvl_start(2) {
        calc_index(expires, 1)
    } else if delta < lvl_start(3) {
        calc_index(expires, 2)
    } else if delta < lvl_start(4) {
        calc_index(expires, 3)
    } else if delta < lvl_start(5) {
        calc_index(expires, 4)
    } else if delta < lvl_start(6) {
        calc_index(expires, 5)
    } else if delta < lvl_start(7) {
        calc_index(expires, 6)
    } else if LVL_DEPTH > 8 && delta < lvl_start(8) {
        calc_index(expires, 7)
    } else if (delta as isize) < 0 {
        ((clk & LVL_MASK) as c_uint, clk)
    } else {
        if delta >= WHEEL_TIMEOUT_CUTOFF {
            expires = clk.wrapping_add(WHEEL_TIMEOUT_MAX);
        }
        calc_index(expires, LVL_DEPTH - 1)
    }
}

#[inline]
fn timer_is_pending(timer: *const TimerList) -> bool {
    // SAFETY: The caller supplies a live timer.
    unsafe { !bindings::rust_helper_timer_wheel_entry_pprev(timer).is_null() }
}

/// Tests whether a timer is currently queued.
///
/// # Safety
///
/// `timer` must identify a live timer. The caller must serialize the query
/// with other operations on the timer.
#[export]
unsafe extern "C" fn timer_pending(timer: *const TimerList) -> c_int {
    c_int::from(timer_is_pending(timer))
}

#[inline]
fn timer_idx(timer: *const TimerList) -> c_uint {
    // SAFETY: The caller supplies a live timer.
    ((unsafe { (*timer).flags } & bindings::TIMER_ARRAYMASK) >> bindings::TIMER_ARRAYSHIFT)
        as c_uint
}

/// Acquires the lock for a timer's current base.
///
/// # Safety
///
/// `timer` must be initialized and remain live.
unsafe fn lock_timer_base(timer: *mut TimerList) -> WheelLock {
    let mut lock = MaybeUninit::<WheelLock>::uninit();
    // SAFETY: The helper initializes the lock context and returns with the
    // timer base lock held.
    unsafe { bindings::rust_helper_timer_wheel_lock(timer, lock.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    unsafe { lock.assume_init() }
}

/// Releases a timer base lock.
///
/// # Safety
///
/// `lock` must come from a matching `lock_timer_base()` call.
unsafe fn unlock_timer_base(lock: *const WheelLock) {
    // SAFETY: The lock context was initialized by the matching helper.
    unsafe { bindings::rust_helper_timer_wheel_unlock(lock) };
}

/// Advances a timer base without rewinding its wheel clock.
fn forward_timer_base(base: *mut TimerBase) {
    // SAFETY: The caller holds the base lock.
    let basej = unsafe { bindings::rust_helper_timer_wheel_jiffies() };
    // SAFETY: The caller holds the base lock.
    let clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
    if time_before_eq(basej, clk) {
        return;
    }

    // SAFETY: The caller holds the base lock.
    let next_expiry = unsafe { bindings::rust_helper_timer_wheel_base_next_expiry(base) };
    if time_after(next_expiry, basej) {
        // SAFETY: The caller holds the base lock.
        unsafe { bindings::rust_helper_timer_wheel_set_base_clk(base, basej) };
        return;
    }

    if time_before(next_expiry, clk) {
        // SAFETY: This reports the original scheduler-independent invariant.
        unsafe { bindings::rust_helper_timer_wheel_forward_warn() };
        return;
    }
    // SAFETY: The caller holds the base lock.
    unsafe { bindings::rust_helper_timer_wheel_set_base_clk(base, next_expiry) };
}

/// Publishes a timer into one selected bucket.
fn enqueue_timer(base: *mut TimerBase, timer: *mut TimerList, idx: c_uint, bucket_expiry: usize) {
    // SAFETY: The base lock is held, and both objects remain live.
    unsafe { bindings::rust_helper_timer_wheel_link(base, timer, idx, bucket_expiry) };
    // SAFETY: The base lock is held.
    let next_expiry = unsafe { bindings::rust_helper_timer_wheel_base_next_expiry(base) };
    if time_before(bucket_expiry, next_expiry) {
        // SAFETY: The base lock is held and the timer remains live.
        unsafe { bindings::rust_helper_timer_wheel_publish_first(base, timer, bucket_expiry) };
    }
}

/// Recalculates and inserts a timer into its selected bucket.
fn internal_add_timer(base: *mut TimerBase, timer: *mut TimerList) {
    // SAFETY: The base lock is held.
    let clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
    // SAFETY: The base lock is held and the timer remains live.
    let (idx, bucket_expiry) = calc_wheel_index(unsafe { (*timer).expires }, clk);
    enqueue_timer(base, timer, idx, bucket_expiry);
}

/// Removes a timer from its current bucket.
fn detach_if_pending(timer: *mut TimerList, base: *mut TimerBase, clear_pending: bool) -> c_int {
    if !timer_is_pending(timer) {
        return 0;
    }

    let idx = timer_idx(timer);
    // SAFETY: The base and timer are live and the base lock is held.
    if unsafe { bindings::rust_helper_timer_wheel_bucket_singular(base, timer, idx) } {
        // SAFETY: The base lock is held.
        unsafe {
            bindings::rust_helper_timer_wheel_clear_bucket(base, idx);
            bindings::rust_helper_timer_wheel_set_base_recalc(base, true);
        }
    }
    // SAFETY: The base lock is held and the timer is queued.
    unsafe { bindings::rust_helper_timer_wheel_detach(timer, clear_pending) };
    1
}

/// Modifies or inserts a timer under its selected timer base lock.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the duration of the call.
#[export]
unsafe extern "C" fn __mod_timer(timer: *mut TimerList, expires: usize, options: c_uint) -> c_int {
    let mut clk = 0;
    let mut bucket_expiry = 0;
    let mut idx = c_uint::MAX;

    // SAFETY: The caller supplied an initialized timer.
    unsafe { bindings::rust_helper_timer_wheel_debug_assert_init(timer) };

    let mut lock = if options & MOD_TIMER_NOTPENDING == 0 && timer_is_pending(timer) {
        // SAFETY: The timer is live.
        let diff = unsafe { (*timer).expires.wrapping_sub(expires) } as isize;
        if diff == 0 || options & MOD_TIMER_REDUCE != 0 && diff <= 0 {
            return 1;
        }

        // SAFETY: The timer is initialized and live.
        let lock = unsafe { lock_timer_base(timer) };
        let base = lock.base;
        // SAFETY: The base lock is held.
        if unsafe { (*timer).function.is_none() } {
            // SAFETY: The matching lock helper acquired this lock.
            unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
            return 0;
        }
        forward_timer_base(base);

        if timer_is_pending(timer)
            && options & MOD_TIMER_REDUCE != 0
            // SAFETY: The base lock is held.
            && time_before_eq(unsafe { (*timer).expires }, expires)
        {
            // SAFETY: The matching lock helper acquired this lock.
            unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
            return 1;
        }

        // SAFETY: The base lock is held.
        clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
        (idx, bucket_expiry) = calc_wheel_index(expires, clk);
        if idx == timer_idx(timer) {
            // SAFETY: The timer is live and the base lock is held.
            unsafe {
                if options & MOD_TIMER_REDUCE == 0 || time_after((*timer).expires, expires) {
                    (*timer).expires = expires;
                }
                unlock_timer_base(ptr::from_ref(&lock));
            }
            return 1;
        }
        lock
    } else {
        // SAFETY: The timer is initialized and live.
        let lock = unsafe { lock_timer_base(timer) };
        // SAFETY: The base lock is held.
        if unsafe { (*timer).function.is_none() } {
            // SAFETY: The matching lock helper acquired this lock.
            unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
            return 0;
        }
        forward_timer_base(lock.base);
        lock
    };

    let mut base = lock.base;
    let mut ret = detach_if_pending(timer, base, false);
    if ret == 0 && options & MOD_TIMER_PENDING_ONLY != 0 {
        // SAFETY: The matching lock helper acquired this lock.
        unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
        return 0;
    }

    // SAFETY: The timer is live.
    let new_base = unsafe { bindings::rust_helper_timer_wheel_this_cpu_base((*timer).flags) };
    if base != new_base {
        // SAFETY: The base lock is held and keeps the running pointer stable.
        if unsafe { bindings::rust_helper_timer_wheel_base_running(base) } != timer {
            // SAFETY: The helper transfers this lock context to the new base.
            unsafe {
                (*timer).flags |= bindings::TIMER_MIGRATING;
                bindings::rust_helper_timer_wheel_switch_base(&mut lock, new_base);
            }
            base = new_base;
            // SAFETY: The timer is live and the switch helper published the
            // destination base CPU.
            unsafe {
                (*timer).flags = ((*timer).flags & !bindings::TIMER_BASEMASK)
                    | bindings::rust_helper_timer_wheel_base_cpu(base) as u32
            };
            forward_timer_base(base);
        }
    }

    // SAFETY: The timer is live and the selected base lock is held.
    unsafe {
        bindings::rust_helper_timer_wheel_debug_activate(timer);
        (*timer).expires = expires;
    }
    // SAFETY: The base lock is held.
    let base_clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
    if idx != c_uint::MAX && clk == base_clk {
        enqueue_timer(base, timer, idx, bucket_expiry);
    } else {
        internal_add_timer(base, timer);
    }
    // SAFETY: The matching lock helper acquired this lock.
    unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
    ret = i32::from(ret != 0);
    ret
}

/// Starts a timer on an explicit CPU.
///
/// # Safety
///
/// `timer` must be initialized, inactive, and remain live for the call.
#[export]
unsafe extern "C" fn add_timer_on(timer: *mut TimerList, cpu: c_int) {
    // SAFETY: The caller supplied an initialized timer.
    unsafe { bindings::rust_helper_timer_wheel_debug_assert_init(timer) };
    if timer_is_pending(timer) {
        // SAFETY: This preserves the timer API's warning behavior.
        unsafe { bindings::rust_helper_timer_wheel_warn_pending() };
        return;
    }

    // SAFETY: The timer is live.
    unsafe { (*timer).flags |= bindings::TIMER_PINNED };
    // SAFETY: The timer is live.
    let new_base = unsafe { bindings::rust_helper_timer_wheel_cpu_base((*timer).flags, cpu) };
    // SAFETY: The timer is initialized and live.
    let mut lock = unsafe { lock_timer_base(timer) };
    let mut base = lock.base;
    // SAFETY: The base lock is held.
    if unsafe { (*timer).function.is_none() } {
        // SAFETY: The matching lock helper acquired this lock.
        unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
        return;
    }

    if base != new_base {
        // SAFETY: The timer is inactive, so no callback can pin the old base.
        unsafe {
            (*timer).flags |= bindings::TIMER_MIGRATING;
            bindings::rust_helper_timer_wheel_switch_base(&mut lock, new_base);
        }
        base = new_base;
        // SAFETY: The switch helper published the destination CPU.
        unsafe {
            (*timer).flags = ((*timer).flags & !bindings::TIMER_BASEMASK)
                | bindings::rust_helper_timer_wheel_base_cpu(base) as u32
        };
    }
    forward_timer_base(base);

    // SAFETY: The timer is live and the base lock is held.
    unsafe {
        bindings::rust_helper_timer_wheel_debug_activate(timer);
        internal_add_timer(base, timer);
        unlock_timer_base(ptr::from_ref(&lock));
    }
}

/// Deactivates a timer, optionally preventing future rearm.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
unsafe fn timer_delete_inner(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller supplied an initialized timer.
    unsafe { bindings::rust_helper_timer_wheel_debug_assert_init(timer) };
    if !timer_is_pending(timer) && !shutdown {
        return 0;
    }

    // SAFETY: The timer is initialized and live.
    let lock = unsafe { lock_timer_base(timer) };
    let ret = detach_if_pending(timer, lock.base, true);
    if shutdown {
        // SAFETY: The base lock serializes shutdown and rearm.
        unsafe { (*timer).function = None };
    }
    // SAFETY: The matching lock helper acquired this lock.
    unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
    ret
}

/// Deactivates a pending timer.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
#[export]
unsafe extern "C" fn __timer_delete(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller satisfies the timer lifetime contract.
    unsafe { timer_delete_inner(timer, shutdown) }
}

/// Deactivates a timer and prevents future rearm.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
#[export]
unsafe extern "C" fn timer_shutdown(timer: *mut TimerList) -> c_int {
    // SAFETY: The caller satisfies the timer lifetime contract.
    unsafe { timer_delete_inner(timer, true) }
}

/// Attempts a synchronous deletion without waiting for a running callback.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
unsafe fn try_delete_sync(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller supplied an initialized timer.
    unsafe { bindings::rust_helper_timer_wheel_debug_assert_init(timer) };
    // SAFETY: The timer is initialized and live.
    let lock = unsafe { lock_timer_base(timer) };
    // SAFETY: The base lock is held.
    let running = unsafe { bindings::rust_helper_timer_wheel_base_running(lock.base) };
    let ret = if running == timer {
        -1
    } else {
        let ret = detach_if_pending(timer, lock.base, true);
        if shutdown {
            // SAFETY: The base lock serializes shutdown and rearm.
            unsafe { (*timer).function = None };
        }
        ret
    };
    // SAFETY: The matching lock helper acquired this lock.
    unsafe { unlock_timer_base(ptr::from_ref(&lock)) };
    ret
}

/// Attempts to deactivate a timer synchronously.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
#[export]
unsafe extern "C" fn __try_to_del_timer_sync(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller satisfies the timer lifetime contract.
    unsafe { try_delete_sync(timer, shutdown) }
}

/// Deactivates a timer and waits until its callback is not running.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call. The caller must
/// follow the synchronization rules of `timer_delete_sync()`.
unsafe fn timer_delete_sync_inner(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller satisfies the synchronization and lifetime contract.
    unsafe { bindings::rust_helper_timer_wheel_sync_precheck(timer) };
    loop {
        // SAFETY: The caller keeps the timer live.
        let ret = unsafe { try_delete_sync(timer, shutdown) };
        if ret >= 0 {
            return ret;
        }
        // SAFETY: The caller follows the timer synchronization rules.
        unsafe {
            bindings::rust_helper_timer_wheel_wait_running(timer);
            bindings::rust_helper_timer_wheel_cpu_relax();
        }
    }
}

/// Deactivates a timer and waits for its callback.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
#[export]
unsafe extern "C" fn __timer_delete_sync(timer: *mut TimerList, shutdown: bool) -> c_int {
    // SAFETY: The caller satisfies the synchronization and lifetime contract.
    unsafe { timer_delete_sync_inner(timer, shutdown) }
}

/// Deactivates a timer, waits for its callback, and prevents rearm.
///
/// # Safety
///
/// `timer` must be initialized and remain live for the call.
#[export]
unsafe extern "C" fn timer_shutdown_sync(timer: *mut TimerList) -> c_int {
    // SAFETY: The caller satisfies the synchronization and lifetime contract.
    unsafe { timer_delete_sync_inner(timer, true) }
}

/// Finds the next pending bucket in one wheel level.
fn next_pending_bucket(base: *mut TimerBase, offset: c_uint, clk: c_uint) -> Option<c_uint> {
    let start = offset + clk;
    let end = offset + LVL_SIZE as c_uint;
    // SAFETY: The base lock is held.
    let pos =
        unsafe { bindings::rust_helper_timer_wheel_next_bit(base, end as usize, start as usize) }
            as c_uint;
    if pos < end {
        return Some(pos - start);
    }

    // SAFETY: The base lock is held.
    let pos = unsafe {
        bindings::rust_helper_timer_wheel_next_bit(base, start as usize, offset as usize)
    } as c_uint;
    if pos < start {
        Some(pos + LVL_SIZE as c_uint - start)
    } else {
        None
    }
}

/// Determines whether a level search proves the first next expiry.
fn recalc_stop(level: c_uint, pos: c_uint, clk: usize) -> bool {
    let level_clock = clk & LVL_CLK_MASK;
    pos <= (LVL_CLK_MASK.wrapping_sub(level_clock) & LVL_CLK_MASK) as c_uint && level < LVL_DEPTH
}

/// Recalculates the first pending timer expiry.
fn recalc_next_expiry(base: *mut TimerBase) {
    // SAFETY: The base lock is held.
    let mut clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
    let base_clk = clk;
    let mut next = clk.wrapping_add(TIMER_NEXT_MAX_DELTA);
    let mut offset = 0;

    for level in 0..LVL_DEPTH {
        if let Some(pos) = next_pending_bucket(base, offset, (clk & LVL_MASK) as c_uint) {
            let mut tmp = (clk as c_uint).wrapping_add(pos) as usize;
            tmp <<= lvl_shift(level);
            if time_before(tmp, next) {
                next = tmp;
            }
            if recalc_stop(level, pos, clk) {
                break;
            }
        }

        let adjustment = if clk & LVL_CLK_MASK != 0 { 1 } else { 0 };
        clk = (clk >> LVL_CLK_SHIFT).wrapping_add(adjustment);
        offset += LVL_SIZE as c_uint;
    }

    // SAFETY: The base lock is held.
    unsafe {
        bindings::rust_helper_timer_wheel_set_base_next_expiry(base, next);
        bindings::rust_helper_timer_wheel_set_base_recalc(base, false);
        bindings::rust_helper_timer_wheel_set_base_pending(
            base,
            next != base_clk.wrapping_add(TIMER_NEXT_MAX_DELTA),
        );
    }
}

/// Collects expired buckets and advances the base wheel clock.
fn collect_expired_timers(
    base: *mut TimerBase,
    heads: &mut [HListHead; LVL_DEPTH as usize],
) -> c_uint {
    // SAFETY: The base lock is held.
    let clk = unsafe { bindings::rust_helper_timer_wheel_base_next_expiry(base) };
    // SAFETY: The base lock is held.
    unsafe { bindings::rust_helper_timer_wheel_set_base_clk(base, clk) };
    let mut shifted = clk;
    let mut levels = 0;

    for level in 0..LVL_DEPTH {
        let idx = ((shifted & LVL_MASK) + lvl_offs(level)) as c_uint;
        // SAFETY: The base lock is held.
        if unsafe { bindings::rust_helper_timer_wheel_clear_bucket(base, idx) } {
            // SAFETY: The base lock is held and the destination is unique.
            unsafe {
                bindings::rust_helper_timer_wheel_move_bucket(
                    base,
                    idx,
                    ptr::addr_of_mut!(heads[levels as usize]),
                )
            };
            levels += 1;
        }
        if shifted & LVL_CLK_MASK != 0 {
            break;
        }
        shifted >>= LVL_CLK_SHIFT;
    }
    levels
}

/// Runs all currently expired timers for one base.
fn run_timers(base: *mut TimerBase) {
    // SAFETY: The base lock is held.
    if !unsafe { bindings::rust_helper_timer_wheel_base_running(base) }.is_null() {
        return;
    }

    loop {
        // SAFETY: The base lock is held.
        let now = unsafe { bindings::rust_helper_timer_wheel_jiffies() };
        // SAFETY: The base lock is held.
        let clk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
        // SAFETY: The base lock is held.
        let next_expiry = unsafe { bindings::rust_helper_timer_wheel_base_next_expiry(base) };
        if !time_after_eq(now, clk) || !time_after_eq(now, next_expiry) {
            break;
        }

        let mut heads = [HListHead::default(); LVL_DEPTH as usize];
        let levels = collect_expired_timers(base, &mut heads);
        // SAFETY: The base lock is held.
        let recalc = unsafe { bindings::rust_helper_timer_wheel_base_recalc(base) };
        // SAFETY: The base lock is held.
        let pending = unsafe { bindings::rust_helper_timer_wheel_base_pending(base) };
        if levels == 0 && !recalc && pending {
            // SAFETY: This reports the original timer-wheel invariant.
            unsafe { bindings::rust_helper_timer_wheel_warn_empty() };
        }

        // SAFETY: The base lock is held.
        let baseclk = unsafe { bindings::rust_helper_timer_wheel_base_clk(base) };
        // SAFETY: The base lock is held.
        unsafe { bindings::rust_helper_timer_wheel_set_base_clk(base, baseclk.wrapping_add(1)) };
        recalc_next_expiry(base);

        let mut remaining = levels;
        while remaining != 0 {
            remaining -= 1;
            loop {
                // SAFETY: The base lock is held and the head is live.
                if !unsafe {
                    bindings::rust_helper_timer_wheel_expire_one(
                        base,
                        ptr::addr_of_mut!(heads[remaining as usize]),
                        baseclk,
                    )
                } {
                    break;
                }
            }
        }
    }
}

/// Runs expired timers for one timer base.
///
/// # Safety
///
/// `base` must identify a live per-CPU timer base.
#[export]
unsafe extern "C" fn __run_timer_base(base: *mut TimerBase) {
    // SAFETY: The caller supplies a live timer base.
    let now = unsafe { bindings::rust_helper_timer_wheel_jiffies() };
    // SAFETY: The caller supplies a live timer base.
    let next_expiry = unsafe { bindings::rust_helper_timer_wheel_base_next_expiry(base) };
    if time_before(now, next_expiry) {
        return;
    }

    // SAFETY: The helper acquires the expiry and base locks.
    unsafe { bindings::rust_helper_timer_wheel_run_lock(base) };
    run_timers(base);
    // SAFETY: The matching run helper acquired both locks.
    unsafe { bindings::rust_helper_timer_wheel_run_unlock(base) };
}

/// Resets timer-wheel state for a CPU entering the online state.
///
/// # Safety
///
/// The hotplug core serializes this call against timer wheel access.
#[cfg(CONFIG_HOTPLUG_CPU)]
#[export]
unsafe extern "C" fn timers_prepare_cpu(cpu: c_uint) -> c_int {
    for index in 0..NR_BASES {
        // SAFETY: The target CPU's timer bases exist for every possible CPU.
        let base = unsafe { bindings::rust_helper_timer_wheel_cpu_base_index(cpu, index) };
        // SAFETY: The hotplug core serializes this reset.
        unsafe { bindings::rust_helper_timer_wheel_reset_base(base) };
    }
    0
}

/// Migrates all timers away from a CPU entering the dead state.
///
/// # Safety
///
/// The hotplug core globally serializes this call against timer wheel access.
#[cfg(CONFIG_HOTPLUG_CPU)]
#[export]
unsafe extern "C" fn timers_dead_cpu(cpu: c_uint) -> c_int {
    for index in 0..NR_BASES {
        let mut lock = MaybeUninit::<bindings::timer_wheel_hotplug_lock>::uninit();
        // SAFETY: The helper selects and locks the old and destination bases.
        unsafe { bindings::rust_helper_timer_hp_begin(cpu, index as c_int, lock.as_mut_ptr()) };
        // SAFETY: The helper initialized every field and retained both locks.
        let lock = unsafe { lock.assume_init_mut() };
        forward_timer_base(lock.new_base);
        // SAFETY: Both base locks are held.
        unsafe {
            bindings::rust_helper_timer_wheel_warn_old_running(lock.old_base);
            bindings::rust_helper_timer_wheel_set_base_running(lock.old_base, ptr::null_mut());
        }
        for idx in 0..WHEEL_SIZE {
            // SAFETY: Both base locks are held and every bucket is live.
            unsafe {
                bindings::rust_helper_timer_wheel_migrate_bucket(lock.old_base, lock.new_base, idx)
            };
        }
        // SAFETY: The matching begin helper acquired both locks.
        unsafe { bindings::rust_helper_timer_hp_end(lock) };
    }
    0
}

/// Returns a wheel index and bucket expiry for the focused KUnit checks.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_timer_wheel_index(
    expires: usize,
    clk: usize,
    bucket_expiry: *mut usize,
) -> c_uint {
    let (index, expiry) = calc_wheel_index(expires, clk);
    // SAFETY: The KUnit caller supplies writable storage.
    unsafe { *bucket_expiry = expiry };
    index
}

/// Returns the jiffy rounding result for a supplied observation time.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_timer_wheel_round_jiffies(
    j: usize,
    cpu: c_int,
    force_up: bool,
    now: usize,
) -> usize {
    round_jiffies_at(j, cpu, force_up, now)
}

/// Returns whether a pending modification can keep its current timer node.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_timer_wheel_same_bucket_select(
    timer_expires: usize,
    expires: usize,
    options: c_uint,
    old_idx: c_uint,
    new_idx: c_uint,
) -> bool {
    let diff = timer_expires.wrapping_sub(expires) as isize;
    diff == 0
        || options & MOD_TIMER_REDUCE != 0 && diff <= 0
        || options & MOD_TIMER_REDUCE == 0 && old_idx == new_idx
}

/// Returns whether a level search proves the next expiry.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_timer_wheel_recalc_stop_select(level: c_uint, pos: c_int, clk: usize) -> bool {
    pos >= 0 && recalc_stop(level, pos as c_uint, clk)
}
