// SPDX-License-Identifier: GPL-2.0-only

//! Native tracepoint probe and iterator state.
//!
//! Rust owns priority ordering, duplicate detection, allocation rollback,
//! stub degradation, static-key and static-call publication order, RCU and
//! SRCU transition state, and kernel tracepoint iteration. C retains the
//! tracepoint layouts, allocation, locking, RCU release, static call, and
//! extension callbacks.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_void};
use core::ptr;
use macros::export;

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Tracepoint = bindings::tracepoint;
type TracepointFunc = bindings::tracepoint_func;

type TracepointIterator = Option<unsafe extern "C" fn(tp: *mut Tracepoint, priv_data: *mut c_void)>;

const EEXIST: c_int = -(bindings::EEXIST as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);

const DEFAULT_PRIO: c_int = bindings::TRACEPOINT_DEFAULT_PRIO as c_int;
const SYNC_1_0_1: c_uint = bindings::RUST_TP_TRANSITION_SYNC_1_0_1 as c_uint;
const SYNC_N_2_1: c_uint = bindings::RUST_TP_TRANSITION_SYNC_N_2_1 as c_uint;

#[repr(u32)]
#[derive(Clone, Copy, Eq, PartialEq)]
enum FuncState {
    Zero,
    One,
    Two,
    Many,
}

#[repr(u32)]
#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
enum FailureStage {
    AddAlloc = bindings::RUST_TRACEPOINT_TEST_FAIL_ADD_ALLOC,
    RemoveAlloc = bindings::RUST_TRACEPOINT_TEST_FAIL_REMOVE_ALLOC,
}

#[cfg(not(CONFIG_TRACEPOINT_STATE_KUNIT_TEST))]
enum FailureStage {
    AddAlloc,
    RemoveAlloc,
}

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

fn injected_failure(stage: FailureStage) -> bool {
    #[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
    if FAIL_STAGE
        .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    let _ = stage;
    false
}

fn state_lock() {
    // SAFETY: The top-level tracepoint entry acquires the global mutex.
    unsafe { bindings::rust_helper_tracepoint_state_mutex_lock() };
}

fn state_unlock() {
    // SAFETY: This pairs with the matching top-level tracepoint entry.
    unsafe { bindings::rust_helper_tracepoint_state_mutex_unlock() };
}

fn needs_reg(tp: *mut Tracepoint) -> bool {
    // SAFETY: The caller holds the tracepoint mutex.
    unsafe { bindings::rust_helper_tracepoint_state_needs_reg(tp) }
}

fn call_reg(tp: *mut Tracepoint) -> c_int {
    // SAFETY: The helper checked the extension-owned registration callback.
    unsafe { bindings::rust_helper_tracepoint_state_reg(tp) }
}

fn needs_unreg(tp: *mut Tracepoint) -> bool {
    // SAFETY: The caller holds the tracepoint mutex.
    unsafe { bindings::rust_helper_tracepoint_state_needs_unreg(tp) }
}

fn call_unreg(tp: *mut Tracepoint) {
    // SAFETY: The helper checked the extension-owned removal callback.
    unsafe { bindings::rust_helper_tracepoint_state_unreg(tp) };
}

fn rollback_reg(tp: *mut Tracepoint) {
    // SAFETY: This path reverses a successful extension registration before
    // the tracepoint becomes enabled.
    unsafe { bindings::rust_helper_tracepoint_state_rollback_reg(tp) };
}

fn get_funcs(tp: *mut Tracepoint) -> *mut TracepointFunc {
    // SAFETY: The caller holds the tracepoint mutex.
    unsafe { bindings::rust_helper_tracepoint_state_get_funcs(tp) }
}

fn set_funcs(tp: *mut Tracepoint, funcs: *mut TracepointFunc) {
    // SAFETY: The caller holds the tracepoint mutex and prepared the complete
    // replacement array.
    unsafe { bindings::rust_helper_tracepoint_state_set_funcs(tp, funcs) };
}

fn alloc_probes(count: usize) -> Option<*mut TracepointFunc> {
    let count = c_uint::try_from(count).ok()?;
    // SAFETY: The caller assembled a nonzero bounded probe count.
    let funcs = unsafe { bindings::rust_helper_tracepoint_state_alloc_probes(count) };
    (!funcs.is_null()).then_some(funcs)
}

fn release_probes(tp: *mut Tracepoint, old: *mut TracepointFunc) {
    if !old.is_null() {
        // SAFETY: The old array was replaced under the tracepoint mutex and is
        // no longer published.
        unsafe { bindings::rust_helper_tracepoint_state_release_probes(tp, old) };
    }
}

fn stub_func() -> *mut c_void {
    // SAFETY: The tracepoint helper returns the permanent stub callback.
    unsafe { bindings::rust_helper_tracepoint_state_stub() }
}

fn set_stub(funcs: *mut TracepointFunc, index: usize) {
    let index = c_uint::try_from(index).unwrap_or(c_uint::MAX);
    // SAFETY: The caller holds the mutex and the index is inside the existing
    // published array.
    unsafe { bindings::rust_helper_tracepoint_state_set_stub(funcs, index) };
}

fn update_static_call(tp: *mut Tracepoint, target: *mut c_void) {
    // SAFETY: The caller holds the tracepoint mutex and selected the complete
    // static-call target.
    unsafe { bindings::rust_helper_tracepoint_state_update_call(tp, target) };
}

fn enable_tracepoint(tp: *mut Tracepoint) {
    // SAFETY: The caller published the first callback array under the mutex.
    unsafe { bindings::rust_helper_tracepoint_state_enable(tp) };
}

fn disable_tracepoint(tp: *mut Tracepoint) {
    // SAFETY: The caller removed the last callback under the mutex.
    unsafe { bindings::rust_helper_tracepoint_state_disable(tp) };
}

fn get_transition(sync: c_uint) {
    // SAFETY: The caller holds the mutex and supplies a defined transition.
    unsafe { bindings::rust_helper_tracepoint_state_get_transition(sync) };
}

fn sync_transition(sync: c_uint) {
    // SAFETY: The caller holds the mutex and supplies a defined transition.
    unsafe { bindings::rust_helper_tracepoint_state_sync_transition(sync) };
}

fn warn_once() {
    // SAFETY: This reports a caller or state-machine invariant violation.
    unsafe { bindings::rust_helper_tracepoint_state_warn() };
}

/// Counts entries in one null-terminated probe array.
///
/// # Safety
///
/// `funcs` must be null or point to one complete null-terminated array.
unsafe fn func_count(funcs: *const TracepointFunc) -> usize {
    if funcs.is_null() {
        return 0;
    }

    let mut count = 0;
    // SAFETY: The caller guarantees a null-terminated array.
    while !unsafe { (*funcs.add(count)).func }.is_null() {
        count += 1;
    }
    count
}

/// Copies one probe descriptor between retained C-layout arrays.
///
/// # Safety
///
/// Both pointers must permit access to one `tracepoint_func`.
unsafe fn copy_func(dst: *mut TracepointFunc, src: *const TracepointFunc) {
    // SAFETY: The caller supplies valid source and destination descriptors.
    unsafe {
        (*dst).func = (*src).func;
        (*dst).data = (*src).data;
        (*dst).prio = (*src).prio;
    }
}

/// Builds one priority-ordered replacement probe array.
///
/// # Safety
///
/// `old` must be null or point to one complete null-terminated array under the
/// tracepoint mutex.
unsafe fn func_add(
    old: *mut TracepointFunc,
    probe: *mut c_void,
    data: *mut c_void,
    prio: c_int,
) -> Result<*mut TracepointFunc, c_int> {
    if probe.is_null() {
        warn_once();
        return Err(EINVAL);
    }

    let mut non_stub = 0usize;
    // SAFETY: The caller supplies a complete null-terminated array.
    let old_count = unsafe { func_count(old) };
    let stub = stub_func();
    for index in 0..old_count {
        // SAFETY: `index` is below the count of the complete old array.
        let func = unsafe { (*old.add(index)).func };
        if func == stub {
            continue;
        }
        // SAFETY: `index` is below the count of the complete old array.
        if func == probe && unsafe { (*old.add(index)).data } == data {
            return Err(EEXIST);
        }
        non_stub += 1;
    }

    if injected_failure(FailureStage::AddAlloc) {
        return Err(ENOMEM);
    }
    let Some(new) = alloc_probes(non_stub + 2) else {
        return Err(ENOMEM);
    };

    let mut position = None;
    let mut new_count = 0usize;
    if !old.is_null() {
        // SAFETY: The caller supplies a complete old array and `new` has room
        // for every non-stub entry plus the new probe and terminator.
        unsafe {
            for index in 0..old_count {
                let func = (*old.add(index)).func;
                if func == stub {
                    continue;
                }
                if position.is_none() && (*old.add(index)).prio < prio {
                    position = Some(new_count);
                    new_count += 1;
                }
                copy_func(new.add(new_count), old.add(index));
                new_count += 1;
            }
        }
    }
    let position = position.unwrap_or_else(|| {
        let position = new_count;
        new_count += 1;
        position
    });

    // SAFETY: `position` is inside the allocated array.
    unsafe {
        (*new.add(position)).func = probe;
        (*new.add(position)).data = data;
        (*new.add(position)).prio = prio;
        (*new.add(new_count)).func = ptr::null_mut();
        (*new.add(new_count)).data = ptr::null_mut();
        (*new.add(new_count)).prio = 0;
    }
    Ok(new)
}

/// Removes one probe or changes it to the permanent stub.
///
/// # Safety
///
/// `old` must be null or point to one complete null-terminated array under the
/// tracepoint mutex.
unsafe fn func_remove(
    old: *mut TracepointFunc,
    probe: *mut c_void,
    data: *mut c_void,
) -> Result<*mut TracepointFunc, c_int> {
    if old.is_null() {
        return Err(ENOENT);
    }

    let stub = stub_func();
    let mut probe_count = 0usize;
    let mut delete_count = 0usize;
    if !probe.is_null() {
        // SAFETY: The caller supplies a complete old array.
        unsafe {
            while !(*old.add(probe_count)).func.is_null() {
                let entry = &*old.add(probe_count);
                if (entry.func == probe && entry.data == data) || entry.func == stub {
                    delete_count += 1;
                }
                probe_count += 1;
            }
        }
    }

    let remaining = probe_count.saturating_sub(delete_count);
    if remaining == 0 {
        return Ok(ptr::null_mut());
    }

    let new = if injected_failure(FailureStage::RemoveAlloc) {
        None
    } else {
        alloc_probes(remaining + 1)
    };
    let Some(new) = new else {
        // SAFETY: Failed allocation changes each selected entry to the
        // published no-op callback.
        unsafe {
            for index in 0..probe_count {
                let entry = &*old.add(index);
                if entry.func == probe && entry.data == data {
                    set_stub(old, index);
                }
            }
        }
        return Ok(old);
    };

    let mut new_count = 0usize;
    // SAFETY: `new` retains one slot for every non-deleted probe and a
    // terminator.
    unsafe {
        for index in 0..probe_count {
            let entry = &*old.add(index);
            if (entry.func != probe || entry.data != data) && entry.func != stub {
                copy_func(new.add(new_count), old.add(index));
                new_count += 1;
            }
        }
        (*new.add(new_count)).func = ptr::null_mut();
        (*new.add(new_count)).data = ptr::null_mut();
        (*new.add(new_count)).prio = 0;
    }
    Ok(new)
}

/// Classifies the first, second, or later callback slot.
///
/// # Safety
///
/// `funcs` must be null or point to one valid null-terminated array.
unsafe fn func_state(funcs: *const TracepointFunc) -> FuncState {
    if funcs.is_null() {
        return FuncState::Zero;
    }
    // SAFETY: Every nonempty tracepoint array has a second slot for either a
    // callback or the terminator.
    if unsafe { (*funcs.add(1)).func }.is_null() {
        return FuncState::One;
    }
    // SAFETY: A two-entry array has a third slot for the terminator.
    if unsafe { (*funcs.add(2)).func }.is_null() {
        return FuncState::Two;
    }
    FuncState::Many
}

/// Selects the static-call target for the published callback count.
///
/// # Safety
///
/// `tp` and `funcs` must describe the same live tracepoint state under the
/// mutex.
unsafe fn update_call(tp: *mut Tracepoint, funcs: *const TracepointFunc) {
    // SAFETY: The caller supplies one complete live callback array.
    let target = if unsafe { func_state(funcs) } == FuncState::One {
        // SAFETY: The one-callback state guarantees the first entry is live.
        unsafe { (*funcs).func }
    } else {
        // SAFETY: The caller supplies a live tracepoint.
        unsafe { (*tp).iterator }
    };
    update_static_call(tp, target);
}

/// Adds one callback and publishes all resulting tracepoint state.
///
/// # Safety
///
/// `tp` must be live and the caller must hold the tracepoint mutex.
unsafe fn add_func(
    tp: *mut Tracepoint,
    probe: *mut c_void,
    data: *mut c_void,
    prio: c_int,
    warn: bool,
) -> c_int {
    let registered = needs_reg(tp);
    if registered {
        let ret = call_reg(tp);
        if ret < 0 {
            return ret;
        }
    }

    let old = get_funcs(tp);
    // SAFETY: The old array is protected by the mutex.
    let funcs = match unsafe { func_add(old, probe, data, prio) } {
        Ok(funcs) => funcs,
        Err(err) => {
            if registered {
                rollback_reg(tp);
            }
            if warn && err != ENOMEM {
                warn_once();
            }
            return err;
        }
    };

    // SAFETY: `func_add()` returns one complete replacement array.
    match unsafe { func_state(funcs) } {
        FuncState::One => {
            sync_transition(SYNC_1_0_1);
            // SAFETY: The replacement array has one live callback.
            unsafe { update_call(tp, funcs) };
            set_funcs(tp, funcs);
            enable_tracepoint(tp);
        }
        FuncState::Two => {
            // SAFETY: The replacement array has two live callbacks.
            unsafe { update_call(tp, funcs) };
            set_funcs(tp, funcs);
            // SAFETY: Both arrays are complete and nonempty.
            if unsafe { (*funcs).data != (*old).data } {
                get_transition(SYNC_N_2_1);
            }
        }
        FuncState::Many => {
            set_funcs(tp, funcs);
            // SAFETY: Adding a third or later callback guarantees both arrays
            // contain a first entry.
            if unsafe { (*funcs).data != (*old).data } {
                get_transition(SYNC_N_2_1);
            }
        }
        FuncState::Zero => warn_once(),
    }

    release_probes(tp, old);
    0
}

/// Removes one callback and publishes all resulting tracepoint state.
///
/// # Safety
///
/// `tp` must be live and the caller must hold the tracepoint mutex.
unsafe fn remove_func(tp: *mut Tracepoint, probe: *mut c_void, data: *mut c_void) -> c_int {
    let old = get_funcs(tp);
    // SAFETY: The old array is protected by the mutex.
    let funcs = match unsafe { func_remove(old, probe, data) } {
        Ok(funcs) => funcs,
        Err(err) => {
            warn_once();
            return err;
        }
    };

    if funcs == old {
        return 0;
    }

    // SAFETY: `func_remove()` returns one complete replacement array.
    match unsafe { func_state(funcs) } {
        FuncState::Zero => {
            if needs_unreg(tp) {
                call_unreg(tp);
            }
            disable_tracepoint(tp);
            // SAFETY: A zero state has no live callback target.
            unsafe { update_call(tp, funcs) };
            set_funcs(tp, ptr::null_mut());
            get_transition(SYNC_1_0_1);
        }
        FuncState::One => {
            set_funcs(tp, funcs);
            // SAFETY: Both arrays retain a first callback.
            if unsafe { (*funcs).data != (*old).data } {
                get_transition(SYNC_N_2_1);
            }
            sync_transition(SYNC_N_2_1);
            // SAFETY: The replacement array has one live callback.
            unsafe { update_call(tp, funcs) };
        }
        FuncState::Two | FuncState::Many => {
            set_funcs(tp, funcs);
            // SAFETY: Both arrays retain a first callback.
            if unsafe { (*funcs).data != (*old).data } {
                get_transition(SYNC_N_2_1);
            }
        }
    }

    release_probes(tp, old);
    0
}

/// Registers one probe without a duplicate-registration warning.
///
/// # Safety
///
/// `tp` must remain live for the call. `probe` must remain valid while
/// registered.
#[export]
unsafe extern "C" fn tracepoint_probe_register_prio_may_exist(
    tp: *mut Tracepoint,
    probe: *mut c_void,
    data: *mut c_void,
    prio: c_int,
) -> c_int {
    if tp.is_null() {
        return EINVAL;
    }
    state_lock();
    // SAFETY: The mutex protects the complete tracepoint transition.
    let ret = unsafe { add_func(tp, probe, data, prio, false) };
    state_unlock();
    ret
}

/// Registers one prioritized probe.
///
/// # Safety
///
/// `tp` must remain live for the call. `probe` must remain valid while
/// registered.
#[export]
unsafe extern "C" fn tracepoint_probe_register_prio(
    tp: *mut Tracepoint,
    probe: *mut c_void,
    data: *mut c_void,
    prio: c_int,
) -> c_int {
    if tp.is_null() {
        return EINVAL;
    }
    state_lock();
    // SAFETY: The mutex protects the complete tracepoint transition.
    let ret = unsafe { add_func(tp, probe, data, prio, true) };
    state_unlock();
    ret
}

/// Registers one probe at the default priority.
///
/// # Safety
///
/// `tp` must remain live for the call. `probe` must remain valid while
/// registered.
#[export]
unsafe extern "C" fn tracepoint_probe_register(
    tp: *mut Tracepoint,
    probe: *mut c_void,
    data: *mut c_void,
) -> c_int {
    // SAFETY: The arguments retain the production registration contract.
    unsafe { tracepoint_probe_register_prio(tp, probe, data, DEFAULT_PRIO) }
}

/// Unregisters one probe.
///
/// # Safety
///
/// `tp` must remain live for the call.
#[export]
unsafe extern "C" fn tracepoint_probe_unregister(
    tp: *mut Tracepoint,
    probe: *mut c_void,
    data: *mut c_void,
) -> c_int {
    if tp.is_null() {
        return EINVAL;
    }
    state_lock();
    // SAFETY: The mutex protects callback removal and publication.
    let ret = unsafe { remove_func(tp, probe, data) };
    state_unlock();
    ret
}

/// Iterates all built-in kernel tracepoints in linker-section order.
///
/// # Safety
///
/// `callback` must remain valid for the duration of the call.
#[export]
unsafe extern "C" fn for_each_kernel_tracepoint(
    callback: TracepointIterator,
    priv_data: *mut c_void,
) {
    let Some(callback) = callback else {
        return;
    };
    // SAFETY: Linker section helpers return the complete built-in range.
    let mut iter = unsafe { bindings::rust_helper_tracepoint_state_iter_begin() };
    // SAFETY: Linker section helpers return the complete built-in range.
    let end = unsafe { bindings::rust_helper_tracepoint_state_iter_end() };
    if iter.is_null() {
        return;
    }

    while iter < end {
        // SAFETY: `iter` addresses one entry inside the tracepoint pointer
        // section.
        let tp = unsafe { bindings::rust_helper_tracepoint_state_iter_deref(iter) };
        if !tp.is_null() {
            // SAFETY: The caller supplies a valid tracepoint callback.
            unsafe { callback(tp, priv_data) };
        }
        // SAFETY: The loop remains within the same pointer section.
        iter = unsafe { iter.add(1) };
    }
}

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tracepoint_test_fail_next(stage: u32) {
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tracepoint_test_reset() {
    FAIL_STAGE.store(0, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TRACEPOINT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tracepoint_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}
