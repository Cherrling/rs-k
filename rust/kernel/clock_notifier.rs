// SPDX-License-Identifier: GPL-2.0-only

//! Native common-clock rate-change notifier lifecycle state.
//!
//! Rust directly defines notifier registration, unregistration, device-managed
//! lifetime, and rate-change dispatch. C retains the private clock-core
//! layout, reentrant prepare lock, global list and SRCU primitives,
//! allocation, callback ABIs, devres release callback, export metadata, and
//! complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_ulong, c_void};
use macros::export;

#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Clock = bindings::clk;
type ClockCore = bindings::clk_core;
type ClockNotifier = bindings::clk_notifier;
type ClockNotifierData = bindings::clk_notifier_data;
type Device = bindings::device;
type NotifierBlock = bindings::notifier_block;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const NOTIFY_DONE: c_int = bindings::NOTIFY_DONE as c_int;
const NOTIFY_STOP_MASK: u32 = bindings::NOTIFY_STOP_MASK;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    RegisterEntry = 0,
    RegisterMatch,
    RegisterAlloc,
    RegisterLink,
    RegisterChain,
    RegisterPublished,
    UnregisterEntry,
    UnregisterMatch,
    UnregisterChain,
    UnregisterFinal,
    DevmEntry,
    DevmAlloc,
    DevmRegister,
    DevmPublished,
    NotifyEntry,
    NotifyMatch,
    NotifyCall,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    RegisterAlloc = 0,
    RegisterChain,
    UnregisterChain,
    DevmAlloc,
}

#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 17;
#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn gate(failure: Failure) -> bool {
    #[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
    if NEXT_FAILURE
        .compare_exchange(
            failure as u32,
            u32::MAX,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    #[cfg(not(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST))]
    let _ = failure;

    false
}

unsafe fn lock() {
    unsafe { bindings::rust_helper_clock_notifier_lock() };
}

unsafe fn unlock() {
    unsafe { bindings::rust_helper_clock_notifier_unlock() };
}

unsafe fn list_first() -> *mut ClockNotifier {
    unsafe { bindings::rust_helper_clock_notifier_list_first() }
}

unsafe fn list_next(notifier: *mut ClockNotifier) -> *mut ClockNotifier {
    unsafe { bindings::rust_helper_clock_notifier_list_next(notifier) }
}

unsafe fn list_add(notifier: *mut ClockNotifier) {
    unsafe { bindings::rust_helper_clock_notifier_list_add(notifier) };
}

unsafe fn list_del(notifier: *mut ClockNotifier) {
    unsafe { bindings::rust_helper_clock_notifier_list_del(notifier) };
}

unsafe fn allocate(size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_clock_notifier_alloc(size) }
}

unsafe fn free(ptr: *mut c_void) {
    unsafe { bindings::rust_helper_clock_notifier_free(ptr) };
}

unsafe fn init_head(notifier: *mut ClockNotifier) {
    unsafe { bindings::rust_helper_clock_notifier_init_head(notifier) };
}

unsafe fn register_chain(notifier: *mut ClockNotifier, nb: *mut NotifierBlock) -> c_int {
    unsafe { bindings::rust_helper_clock_notifier_register_chain(notifier, nb) }
}

unsafe fn unregister_chain(notifier: *mut ClockNotifier, nb: *mut NotifierBlock) -> c_int {
    unsafe { bindings::rust_helper_clock_notifier_unregister_chain(notifier, nb) }
}

unsafe fn call_chain(notifier: *mut ClockNotifier, msg: c_ulong, data: *mut c_void) -> c_int {
    unsafe { bindings::rust_helper_clock_notifier_call_chain(notifier, msg, data) }
}

unsafe fn head_empty(notifier: *mut ClockNotifier) -> bool {
    unsafe { bindings::rust_helper_clock_notifier_head_empty(notifier) }
}

unsafe fn cleanup_head(notifier: *mut ClockNotifier) {
    unsafe { bindings::rust_helper_clock_notifier_cleanup_head(notifier) };
}

unsafe fn core_matches(notifier: *mut ClockNotifier, core: *mut ClockCore) -> bool {
    unsafe { bindings::rust_helper_clock_notifier_core_matches(notifier, core) }
}

#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
unsafe fn count(clk: *mut Clock) -> u32 {
    unsafe { bindings::rust_helper_clock_notifier_count(clk) }
}

unsafe fn count_inc(clk: *mut Clock) {
    unsafe { bindings::rust_helper_clock_notifier_count_inc(clk) };
}

unsafe fn count_dec(clk: *mut Clock) {
    unsafe { bindings::rust_helper_clock_notifier_count_dec(clk) };
}

unsafe fn devres_allocate() -> *mut c_void {
    unsafe { bindings::rust_helper_clock_notifier_devres_alloc() }
}

unsafe fn devres_set(res: *mut c_void, clk: *mut Clock, nb: *mut NotifierBlock) {
    unsafe { bindings::rust_helper_clock_notifier_devres_set(res, clk, nb) };
}

unsafe fn devres_add(dev: *mut Device, res: *mut c_void) {
    unsafe { bindings::rust_helper_clock_notifier_devres_add(dev, res) };
}

unsafe fn devres_free(res: *mut c_void) {
    unsafe { bindings::rust_helper_clock_notifier_devres_free(res) };
}

unsafe fn find_notifier(clk: *mut Clock) -> *mut ClockNotifier {
    let mut current = unsafe { list_first() };
    while !current.is_null() {
        if unsafe { (*current).clk == clk } {
            return current;
        }
        current = unsafe { list_next(current) };
    }
    core::ptr::null_mut()
}

/// Registers a block for rate-change notifications on a clock.
///
/// # Safety
///
/// `clk` must remain a registered clock while referenced by a live
/// registration, and `nb` must remain valid until unregistered.
#[export]
unsafe extern "C" fn clk_notifier_register(clk: *mut Clock, nb: *mut NotifierBlock) -> c_int {
    record(Stage::RegisterEntry);
    if clk.is_null() || nb.is_null() {
        return EINVAL;
    }

    unsafe { lock() };
    let mut notifier = unsafe { find_notifier(clk) };
    let mut created = false;

    if notifier.is_null() {
        record(Stage::RegisterAlloc);
        if gate(Failure::RegisterAlloc) {
            unsafe { unlock() };
            return ENOMEM;
        }

        notifier = unsafe { allocate(core::mem::size_of::<ClockNotifier>()) }.cast();
        if notifier.is_null() {
            unsafe { unlock() };
            return ENOMEM;
        }

        unsafe {
            (*notifier).clk = clk;
            init_head(notifier);
        }
        record(Stage::RegisterLink);
        unsafe {
            list_add(notifier);
        }
        created = true;
    } else {
        record(Stage::RegisterMatch);
    }

    record(Stage::RegisterChain);
    let ret = if gate(Failure::RegisterChain) {
        EIO
    } else {
        unsafe { register_chain(notifier, nb) }
    };
    if ret != 0 {
        if created {
            unsafe {
                cleanup_head(notifier);
                list_del(notifier);
                free(notifier.cast());
            }
        }
        unsafe { unlock() };
        return ret;
    }

    unsafe { count_inc(clk) };
    record(Stage::RegisterPublished);
    unsafe { unlock() };
    0
}

/// Removes a rate-change notification block from a clock.
///
/// # Safety
///
/// `clk` and `nb` must identify a live registered pair. Removal is permitted
/// only after all callbacks that could re-enter the clock API have completed.
#[export]
unsafe extern "C" fn clk_notifier_unregister(clk: *mut Clock, nb: *mut NotifierBlock) -> c_int {
    record(Stage::UnregisterEntry);
    if clk.is_null() || nb.is_null() {
        return EINVAL;
    }

    unsafe { lock() };
    let notifier = unsafe { find_notifier(clk) };
    if notifier.is_null() {
        unsafe { unlock() };
        return ENOENT;
    }

    record(Stage::UnregisterMatch);
    record(Stage::UnregisterChain);
    let ret = if gate(Failure::UnregisterChain) {
        EIO
    } else {
        unsafe { unregister_chain(notifier, nb) }
    };
    if ret != 0 {
        unsafe { unlock() };
        return ret;
    }

    unsafe { count_dec(clk) };
    if unsafe { head_empty(notifier) } {
        unsafe {
            cleanup_head(notifier);
            list_del(notifier);
            free(notifier.cast());
        }
        record(Stage::UnregisterFinal);
    }

    unsafe { unlock() };
    0
}

/// Registers a rate-change notification block whose lifetime is managed by a
/// device.
///
/// # Safety
///
/// `dev` must remain live for the managed resource lifetime, while `clk` and
/// `nb` must obey the same contracts as `clk_notifier_register()`.
#[export]
unsafe extern "C" fn devm_clk_notifier_register(
    dev: *mut Device,
    clk: *mut Clock,
    nb: *mut NotifierBlock,
) -> c_int {
    record(Stage::DevmEntry);
    record(Stage::DevmAlloc);
    if gate(Failure::DevmAlloc) {
        return ENOMEM;
    }

    let res = unsafe { devres_allocate() };
    if res.is_null() {
        return ENOMEM;
    }

    record(Stage::DevmRegister);
    let ret = unsafe { clk_notifier_register(clk, nb) };
    if ret != 0 {
        unsafe { devres_free(res) };
        return ret;
    }

    unsafe {
        devres_set(res, clk, nb);
        devres_add(dev, res);
    }
    record(Stage::DevmPublished);
    0
}

/// Dispatches one rate-change notification through a clock's SRCU chain.
///
/// # Safety
///
/// The caller must hold the common-clock prepare lock and `core` must remain
/// live for the duration of dispatch.
#[export]
unsafe extern "C" fn __clk_notify(
    core: *mut ClockCore,
    msg: c_ulong,
    old_rate: c_ulong,
    new_rate: c_ulong,
) -> c_int {
    record(Stage::NotifyEntry);
    let mut data = ClockNotifierData {
        clk: core::ptr::null_mut(),
        old_rate,
        new_rate,
    };
    let mut ret = NOTIFY_DONE;
    let mut current = unsafe { list_first() };

    while !current.is_null() {
        if unsafe { core_matches(current, core) } {
            record(Stage::NotifyMatch);
            data.clk = unsafe { (*current).clk };
            record(Stage::NotifyCall);
            ret = unsafe { call_chain(current, msg, core::ptr::addr_of_mut!(data).cast()) };
            if (ret as u32) & NOTIFY_STOP_MASK != 0 {
                return ret;
            }
        }
        current = unsafe { list_next(current) };
    }

    ret
}

#[cfg(CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native common-clock notifier test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_clock_notifier_test_reset() {
        for value in &STAGE_COUNTS {
            value.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native common-clock notifier lifecycle stage count.
    ///
    /// # Safety
    ///
    /// `stage` is bounds-checked before indexing.
    #[export]
    unsafe extern "C" fn rust_clock_notifier_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |value| value.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    unsafe extern "C" fn rust_clock_notifier_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native common-clock notifier failure stage.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_clock_notifier_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }

    /// Reads the notifier count for a native clock.
    ///
    /// # Safety
    ///
    /// `clk` must be a live registered clock.
    #[export]
    unsafe extern "C" fn rust_clock_notifier_test_notifier_count(clk: *mut Clock) -> c_uint {
        unsafe { count(clk) }
    }
}
