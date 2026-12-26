// SPDX-License-Identifier: GPL-2.0-only

//! Native BPF map reference and final-release state.
//!
//! Rust directly defines map and user reference arithmetic, conditional
//! acquisition, fd admission, ID iteration, user-reference release, exported
//! final put, RCU and work callbacks, and final map cleanup. C retains shared
//! layouts, IDR and fd publication, security, memcg, BTF, map-operation
//! callbacks, workqueue, RCU, allocator, and complete fallback boundaries.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint};
use macros::export;

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type FdHandle = bindings::rust_bpf_map_fd_handle;
type File = bindings::file;
type Inode = bindings::inode;
type Map = bindings::bpf_map;
type RcuHead = bindings::callback_head;
type Work = bindings::work_struct;

const EBADF: c_int = bindings::EBADF as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const ENOENT: c_int = bindings::ENOENT as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    PutEntry = 0,
    PutWithUrefEntry = 1,
    ReleaseEntry = 2,
    FreeDeferredEntry = 3,
    FreeRcuGpEntry = 4,
    FreeEntry = 5,
    IncEntry = 6,
    IncWithUrefEntry = 7,
    GetEntry = 8,
    GetWithUrefEntry = 9,
    IncNotZeroEntry = 10,
    IncNotZeroInnerEntry = 11,
    GetCurrOrNextEntry = 12,
    GetFdRollback = 13,
    GetIncRollback = 14,
    GetUrefRollback = 15,
    CurrLockRollback = 16,
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 17;
#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[inline]
fn error_ptr(error: c_int) -> *mut Map {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_from_error(-(error as c_long)) }
}

#[inline]
fn is_error(map: *const Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_is_error(map) }
}

unsafe fn ref_inc(map: *mut Map) {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_ref_inc(map) };
}

unsafe fn user_inc(map: *mut Map) {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_user_inc(map) };
}

unsafe fn ref_fetch_add_unless(map: *mut Map, value: i64, unless: i64) -> i64 {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_ref_fetch_add_unless(map, value, unless) }
}

unsafe fn ref_dec_and_test(map: *mut Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_ref_dec_and_test(map) }
}

unsafe fn user_dec_and_test(map: *mut Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_user_dec_and_test(map) }
}

unsafe fn sleepable_refcount(map: *const Map) -> i64 {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_sleepable_refcount(map) }
}

unsafe fn map_work(map: *mut Map) -> *mut Work {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_map_work(map) }
}

unsafe fn work_map(work: *const Work) -> *mut Map {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_work_map(work) }
}

unsafe fn rcu_map(rcu: *const RcuHead) -> *mut Map {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_rcu_map(rcu) }
}

unsafe fn free_after_mult_rcu_gp(map: *const Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_free_after_mult_rcu_gp(map) }
}

unsafe fn free_after_rcu_gp(map: *const Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_free_after_rcu_gp(map) }
}

unsafe fn has_release(map: *const Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_has_release(map) }
}

unsafe fn invoke_release(map: *mut Map, file: *mut File) {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_release(map, file) };
}

unsafe fn has_release_uref(map: *const Map) -> bool {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_has_release_uref(map) }
}

unsafe fn invoke_release_uref(map: *mut Map) {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_release_uref(map) };
}

unsafe fn init_work(work: *mut Work, func: unsafe extern "C" fn(*mut Work)) {
    unsafe { bindings::rust_helper_bpf_map_lifecycle_init_work(work, Some(func)) };
}

/// Adds one map reference.
///
/// # Safety
///
/// `map` must own a live reference.
#[export]
unsafe extern "C" fn bpf_map_inc(map: *mut Map) {
    if gate(Stage::IncEntry) {
        return;
    }
    unsafe { ref_inc(map) };
}

/// Adds one map and one user reference.
///
/// # Safety
///
/// `map` must own a live reference and user-reference state.
#[export]
unsafe extern "C" fn bpf_map_inc_with_uref(map: *mut Map) {
    if gate(Stage::IncWithUrefEntry) {
        return;
    }
    unsafe {
        ref_inc(map);
        user_inc(map);
    }
}

unsafe fn inc_not_zero_inner(map: *mut Map, uref: bool) -> *mut Map {
    let old = unsafe { ref_fetch_add_unless(map, 1, 0) };
    if old == 0 {
        return error_ptr(ENOENT);
    }
    if uref {
        unsafe { user_inc(map) };
    }
    map
}

/// Acquires a map reference through zero-to-one admission.
///
/// # Safety
///
/// The caller must hold a matching RCU read-side critical section and consume
/// the returned reference or error pointer.
#[export]
unsafe extern "C" fn __bpf_map_inc_not_zero(map: *mut Map, uref: bool) -> *mut Map {
    if gate(Stage::IncNotZeroInnerEntry) {
        return error_ptr(ENOMEM);
    }
    unsafe { inc_not_zero_inner(map, uref) }
}

/// Acquires a map reference under the RCU read-side contract.
///
/// # Safety
///
/// The caller must hold a matching RCU read-side critical section and consume
/// the returned reference or error pointer.
#[export]
unsafe extern "C" fn bpf_map_inc_not_zero(map: *mut Map) -> *mut Map {
    if gate(Stage::IncNotZeroEntry) {
        return error_ptr(ENOMEM);
    }
    unsafe { bindings::rust_helper_bpf_map_lifecycle_assert_rcu_read_lock_held() };
    unsafe { inc_not_zero_inner(map, false) }
}

unsafe fn get_from_fd(ufd: u32, uref: bool, rollback: Stage) -> *mut Map {
    let mut handle = FdHandle { word: 0 };
    unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_get(ufd, &mut handle) };
    if gate(Stage::GetFdRollback) {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_put(&mut handle) };
        return error_ptr(ENOMEM);
    }
    if unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_empty(&handle) } {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_put(&mut handle) };
        return error_ptr(EBADF);
    }
    if !unsafe { bindings::rust_helper_bpf_map_lifecycle_file_is_map(&handle) } {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_put(&mut handle) };
        return error_ptr(EINVAL);
    }
    let map = unsafe { bindings::rust_helper_bpf_map_lifecycle_file_private(&handle) };
    if gate(rollback) {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_fd_put(&mut handle) };
        return error_ptr(ENOMEM);
    }
    unsafe {
        ref_inc(map);
        if uref {
            user_inc(map);
        }
        bindings::rust_helper_bpf_map_lifecycle_fd_put(&mut handle);
    }
    map
}

/// Gets a map reference from an fd.
///
/// # Safety
///
/// The caller must consume the returned reference or error pointer.
#[export]
unsafe extern "C" fn bpf_map_get(ufd: u32) -> *mut Map {
    if gate(Stage::GetEntry) {
        return error_ptr(ENOMEM);
    }
    unsafe { get_from_fd(ufd, false, Stage::GetIncRollback) }
}

/// Gets a map and user reference from an fd.
///
/// # Safety
///
/// The caller must consume the returned references or error pointer.
#[export]
unsafe extern "C" fn bpf_map_get_with_uref(ufd: u32) -> *mut Map {
    if gate(Stage::GetWithUrefEntry) {
        return error_ptr(ENOMEM);
    }
    unsafe { get_from_fd(ufd, true, Stage::GetUrefRollback) }
}

/// Returns the next live map at or after the requested ID and advances it.
///
/// # Safety
///
/// `id` must point to writable caller storage.
#[export]
unsafe extern "C" fn bpf_map_get_curr_or_next(id: *mut c_uint) -> *mut Map {
    if gate(Stage::GetCurrOrNextEntry) {
        return error_ptr(ENOMEM);
    }
    unsafe { bindings::rust_helper_bpf_map_lifecycle_lock_idr() };
    if gate(Stage::CurrLockRollback) {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_unlock_idr() };
        return error_ptr(ENOMEM);
    }

    loop {
        let map = unsafe { bindings::rust_helper_bpf_map_lifecycle_idr_get_next(id) };
        if map.is_null() {
            unsafe { bindings::rust_helper_bpf_map_lifecycle_unlock_idr() };
            return map;
        }
        let acquired = unsafe { inc_not_zero_inner(map, false) };
        if !is_error(acquired) {
            unsafe { bindings::rust_helper_bpf_map_lifecycle_unlock_idr() };
            return acquired;
        }
        unsafe { *id = (*id).wrapping_add(1) };
    }
}

unsafe fn put_uref_inner(map: *mut Map) {
    if unsafe { user_dec_and_test(map) } && unsafe { has_release_uref(map) } {
        unsafe { invoke_release_uref(map) };
    }
}

unsafe fn free_in_work(map: *mut Map) {
    let work = unsafe { map_work(map) };
    unsafe {
        init_work(work, bpf_map_free_deferred);
        bindings::rust_helper_bpf_map_lifecycle_queue_work_system_dfl(work);
    }
}

unsafe fn put_inner(map: *mut Map) {
    if unsafe { ref_dec_and_test(map) } {
        unsafe { bindings::rust_helper_bpf_map_lifecycle_remove_id(map) };
        unsafe { bindings::rust_helper_bpf_map_lifecycle_warn_once(sleepable_refcount(map) != 0) };
        if unsafe { free_after_mult_rcu_gp(map) } {
            unsafe {
                bindings::rust_helper_bpf_map_lifecycle_call_rcu_tasks_trace(
                    map,
                    Some(bpf_map_free_rcu_gp),
                )
            };
        } else if unsafe { free_after_rcu_gp(map) } {
            unsafe {
                bindings::rust_helper_bpf_map_lifecycle_call_rcu(map, Some(bpf_map_free_rcu_gp))
            };
        } else {
            unsafe { free_in_work(map) };
        }
    }
}

/// Consumes one map reference and schedules final release.
///
/// # Safety
///
/// `map` must own a live reference.
#[export]
unsafe extern "C" fn bpf_map_put(map: *mut Map) {
    if gate(Stage::PutEntry) {
        return;
    }
    unsafe { put_inner(map) };
}

unsafe fn put_with_uref_inner(map: *mut Map) {
    unsafe {
        put_uref_inner(map);
        put_inner(map);
    }
}

/// Consumes one map and one user reference.
///
/// # Safety
///
/// `map` must own live map and user references.
#[export]
unsafe extern "C" fn bpf_map_put_with_uref(map: *mut Map) {
    if gate(Stage::PutWithUrefEntry) {
        return;
    }
    unsafe { put_with_uref_inner(map) };
}

/// Releases the references owned by a BPF map file.
///
/// # Safety
///
/// `file` must carry a map with live user and map references.
#[export]
unsafe extern "C" fn bpf_map_release(_inode: *mut Inode, file: *mut File) -> c_int {
    if gate(Stage::ReleaseEntry) {
        return 0;
    }
    let map = unsafe { (*file).private_data.cast::<Map>() };
    if unsafe { has_release(map) } {
        unsafe { invoke_release(map, file) };
    }
    unsafe { put_with_uref_inner(map) };
    0
}

unsafe fn free_map_inner(map: *mut Map) {
    let record = unsafe { bindings::rust_helper_bpf_map_lifecycle_record(map) };
    let btf = unsafe { bindings::rust_helper_bpf_map_lifecycle_btf(map) };
    let excl_prog_sha = unsafe { bindings::rust_helper_bpf_map_lifecycle_excl_prog_sha(map) };
    unsafe { bindings::rust_helper_bpf_map_lifecycle_free_excl_prog_sha(excl_prog_sha) };
    unsafe { bindings::rust_helper_bpf_map_lifecycle_migrate_disable() };
    unsafe { bindings::rust_helper_bpf_map_lifecycle_map_free_ops(map) };
    unsafe { bindings::rust_helper_bpf_map_lifecycle_migrate_enable() };
    unsafe {
        bindings::rust_helper_bpf_map_lifecycle_free_record(record);
        bindings::rust_helper_bpf_map_lifecycle_put_btf(btf);
    }
}

/// Releases the map implementation and its retained metadata.
///
/// # Safety
///
/// `map` must be unreferenced and ready for final allocation release.
#[export]
unsafe extern "C" fn bpf_map_free(map: *mut Map) {
    if gate(Stage::FreeEntry) {
        return;
    }
    unsafe { free_map_inner(map) };
}

/// Finishes security, accounting, owner, and map-specific release.
///
/// # Safety
///
/// `work` must be embedded in a dead map queued for final release.
#[export]
unsafe extern "C" fn bpf_map_free_deferred(work: *mut Work) {
    if gate(Stage::FreeDeferredEntry) {
        return;
    }
    let map = unsafe { work_map(work) };
    unsafe {
        bindings::rust_helper_bpf_map_lifecycle_security_free(map);
        bindings::rust_helper_bpf_map_lifecycle_memcg_release(map);
        bindings::rust_helper_bpf_map_lifecycle_owner_free(map);
        free_map_inner(map);
    }
}

/// Completes an RCU grace period and queues deferred map release.
///
/// # Safety
///
/// `rcu` must be embedded in an unreferenced map.
#[export]
unsafe extern "C" fn bpf_map_free_rcu_gp(rcu: *mut RcuHead) {
    if gate(Stage::FreeRcuGpEntry) {
        return;
    }
    let map = unsafe { rcu_map(rcu) };
    unsafe { free_in_work(map) };
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; STAGE_COUNT] = [
    Stage::PutEntry,
    Stage::PutWithUrefEntry,
    Stage::ReleaseEntry,
    Stage::FreeDeferredEntry,
    Stage::FreeRcuGpEntry,
    Stage::FreeEntry,
    Stage::IncEntry,
    Stage::IncWithUrefEntry,
    Stage::GetEntry,
    Stage::GetWithUrefEntry,
    Stage::IncNotZeroEntry,
    Stage::IncNotZeroInnerEntry,
    Stage::GetCurrOrNextEntry,
    Stage::GetFdRollback,
    Stage::GetIncRollback,
    Stage::GetUrefRollback,
    Stage::CurrLockRollback,
];

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_map_lifecycle_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_map_lifecycle_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_map_lifecycle_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_map_lifecycle_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
/// Observes one declared stage without running a production entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_map_lifecycle_test_simulate_failure(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return -EINVAL;
    }
    record(STAGE_VALUES[stage as usize]);
    if failure_requested(STAGE_VALUES[stage as usize]) {
        #[cfg(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        -ENOMEM
    } else {
        -EINVAL
    }
}
