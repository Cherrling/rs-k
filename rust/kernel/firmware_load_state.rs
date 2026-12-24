// SPDX-License-Identifier: GPL-2.0-only

//! Native firmware loader state.
//!
//! Rust owns firmware request state, completion and wait-result selection,
//! lookup batching, reference publication and release order, fallback
//! admission, pending-request abortion, sysfs loading order, timeout
//! restoration, and failure rollback. C retains shared layouts, locking,
//! allocation, filesystem and sysfs operations, usermode-helper locking,
//! security callbacks, device-model operations, and diagnostics.

// This is a narrow C FFI boundary over audited kernel layouts and callbacks.
#![allow(clippy::cast_lossless)]
#![allow(clippy::cmp_null)]
#![allow(clippy::manual_c_str_literals)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::needless_return)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long};
use macros::export;

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Device = bindings::device;
type Firmware = bindings::firmware;
type FirmwareCache = bindings::firmware_cache;
type FwPriv = bindings::fw_priv;
type FwStatus = bindings::fw_status;
type FwSysfs = bindings::fw_sysfs;
type Kref = bindings::kref;
type ListHead = bindings::list_head;

const ENOENT: c_int = -(bindings::ENOENT as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EINTR: c_int = -(bindings::EINTR as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ERESTARTSYS: c_int = -(bindings::ERESTARTSYS as c_int);

const STATUS_UNKNOWN: FwStatus = bindings::fw_status_FW_STATUS_UNKNOWN;
const STATUS_LOADING: FwStatus = bindings::fw_status_FW_STATUS_LOADING;
const STATUS_DONE: FwStatus = bindings::fw_status_FW_STATUS_DONE;
const STATUS_ABORTED: FwStatus = bindings::fw_status_FW_STATUS_ABORTED;

const OPT_UEVENT: u32 = bindings::fw_opt_FW_OPT_UEVENT;
const OPT_NOWAIT: u32 = bindings::fw_opt_FW_OPT_NOWAIT;
const OPT_USERHELPER: u32 = bindings::fw_opt_FW_OPT_USERHELPER;
const OPT_NO_WARN: u32 = bindings::fw_opt_FW_OPT_NO_WARN;
const OPT_NOCACHE: u32 = bindings::fw_opt_FW_OPT_NOCACHE;
const OPT_NOFALLBACK_SYSFS: u32 = bindings::fw_opt_FW_OPT_NOFALLBACK_SYSFS;
const OPT_PARTIAL: u32 = bindings::fw_opt_FW_OPT_PARTIAL;

const FW_LOADER_START_CACHE: c_int = 1;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    LookupExisting = 0,
    LookupAllocate = 1,
    LookupPublish = 2,
    AssignDevres = 3,
    AssignPiggyback = 4,
    AssignPublish = 5,
    AbortBatch = 6,
    AbortPending = 7,
    FallbackSaveTimeout = 8,
    FallbackSetTimeout = 9,
    FallbackRestoreTimeout = 10,
    PolicySecurity = 11,
    PolicyLogIgnore = 12,
    UmhWait = 13,
    UmhTrylock = 14,
    InstanceCreate = 15,
    FallbackLoad = 16,
    FallbackAssign = 17,
    SysfsSuppress = 18,
    SysfsDeviceAdd = 19,
    SysfsAbortCheck = 20,
    SysfsPendingAdd = 21,
    SysfsUeventSet = 22,
    SysfsUeventPublish = 23,
    SysfsWait = 24,
    SysfsCleanup = 25,
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 26;
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
static SCOPE: AtomicUsize = AtomicUsize::new(0);

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn in_scope(key: usize) -> bool {
    let scope = SCOPE.load(Ordering::Acquire);

    scope == 0 || key == 0 || scope == key
}

fn record(_stage: Stage, _key: usize) {
    #[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) && in_scope(_key) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage, key: usize) -> bool {
    if !in_scope(key) {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage, _key: usize) -> bool {
    false
}

#[inline]
fn gate(stage: Stage, key: usize) -> bool {
    record(stage, key);
    stage_failure(stage, key)
}

fn state_completion_init(fw_priv: *mut FwPriv) {
    // SAFETY: The caller supplies one allocated firmware request object.
    unsafe { bindings::rust_helper_firmware_load_state_completion_init(fw_priv) };
}

fn state_status_get(fw_priv: *const FwPriv) -> c_int {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_state_status_get(fw_priv) }
}

fn state_status_set(fw_priv: *mut FwPriv, status: c_int) {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_state_status_set(fw_priv, status) };
}

fn state_wait_raw(fw_priv: *mut FwPriv, timeout: c_long) -> c_long {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_state_wait_raw(fw_priv, timeout) }
}

fn state_complete(fw_priv: *mut FwPriv) {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_state_complete(fw_priv) };
}

fn priv_is_paged_get(fw_priv: *const FwPriv) -> bool {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_is_paged_get(fw_priv) }
}

fn priv_is_paged_set(fw_priv: *mut FwPriv, is_paged: bool) {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe {
        bindings::rust_helper_firmware_load_priv_is_paged_set(fw_priv, is_paged);
    }
}

fn priv_need_uevent_get(fw_priv: *const FwPriv) -> bool {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_need_uevent_get(fw_priv) }
}

fn priv_need_uevent_set(fw_priv: *mut FwPriv, need_uevent: bool) {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe {
        bindings::rust_helper_firmware_load_priv_need_uevent_set(fw_priv, need_uevent);
    }
}

fn priv_size_get(fw_priv: *const FwPriv) -> usize {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_size_get(fw_priv) }
}

fn priv_data_get(fw_priv: *const FwPriv) -> *mut core::ffi::c_void {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_data_get(fw_priv) }
}

fn priv_opt_flags_get(fw_priv: *const FwPriv) -> u32 {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_opt_flags_get(fw_priv) }
}

fn priv_allocated_size_get(fw_priv: *const FwPriv) -> usize {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_allocated_size_get(fw_priv) }
}

fn priv_name_get(fw_priv: *const FwPriv) -> *const c_char {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_name_get(fw_priv) }
}

fn priv_fwc_get(fw_priv: *mut FwPriv) -> *mut FirmwareCache {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_fwc_get(fw_priv) }
}

fn priv_kref_get(fw_priv: *mut FwPriv) {
    // SAFETY: The caller owns one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_kref_get(fw_priv) };
}

fn priv_kref_put(fw_priv: *mut FwPriv, release: unsafe extern "C" fn(*mut Kref)) -> c_int {
    // SAFETY: The caller supplies one live reference and its release callback.
    unsafe { bindings::rust_helper_firmware_load_priv_kref_put(fw_priv, Some(release)) }
}

fn priv_from_kref(reference: *mut Kref) -> *mut FwPriv {
    // SAFETY: The helper maps one live fw_priv reference to its containing object.
    unsafe { bindings::rust_helper_firmware_load_priv_from_kref(reference) }
}

fn priv_alloc(
    name: *const c_char,
    fwc: *mut FirmwareCache,
    dbuf: *mut core::ffi::c_void,
    size: usize,
    offset: usize,
    opt_flags: u32,
) -> *mut FwPriv {
    // SAFETY: The caller supplies a live name and retained allocation fields.
    unsafe {
        bindings::rust_helper_firmware_load_priv_alloc(name, fwc, dbuf, size, offset, opt_flags)
    }
}

fn priv_free_paged_payload(fw_priv: *mut FwPriv) {
    // SAFETY: The caller has removed the object from every public list.
    unsafe { bindings::rust_helper_firmware_load_priv_free_paged_payload(fw_priv) };
}

fn priv_free_raw_payload(fw_priv: *mut FwPriv) {
    // SAFETY: The caller owns the vmalloc payload selected for this release.
    unsafe { bindings::rust_helper_firmware_load_priv_free_raw_payload(fw_priv) };
}

fn priv_free_name(fw_priv: *mut FwPriv) {
    // SAFETY: The caller owns the name of this unreferenced object.
    unsafe { bindings::rust_helper_firmware_load_priv_free_name(fw_priv) };
}

fn priv_free_struct(fw_priv: *mut FwPriv) {
    // SAFETY: The caller owns this final unreferenced object allocation.
    unsafe { bindings::rust_helper_firmware_load_priv_free_struct(fw_priv) };
}

fn cache_head(fwc: *mut FirmwareCache) -> *mut ListHead {
    // SAFETY: The caller supplies the retained firmware cache layout.
    unsafe { bindings::rust_helper_firmware_load_cache_head(fwc) }
}

fn cache_lock(fwc: *mut FirmwareCache) {
    // SAFETY: The caller holds one live cache object.
    unsafe { bindings::rust_helper_firmware_load_cache_lock(fwc) };
}

fn cache_unlock(fwc: *mut FirmwareCache) {
    // SAFETY: The caller acquired this exact cache lock.
    unsafe { bindings::rust_helper_firmware_load_cache_unlock(fwc) };
}

fn priv_list(fw_priv: *mut FwPriv) -> *mut ListHead {
    // SAFETY: The caller supplies can access one live request object.
    unsafe { bindings::rust_helper_firmware_load_priv_list(fw_priv) }
}

fn priv_from_list(node: *mut ListHead) -> *mut FwPriv {
    // SAFETY: The caller supplies one cache-link node.
    unsafe { bindings::rust_helper_firmware_load_priv_from_list(node) }
}

fn pending_head() -> *mut ListHead {
    // SAFETY: The helper returns the retained global pending list.
    unsafe { bindings::rust_helper_firmware_load_pending_head() }
}

fn priv_pending(fw_priv: *mut FwPriv) -> *mut ListHead {
    // SAFETY: The caller supplies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_priv_pending(fw_priv) }
}

fn priv_from_pending(node: *mut ListHead) -> *mut FwPriv {
    // SAFETY: The caller supplies one pending-list node.
    unsafe { bindings::rust_helper_firmware_load_priv_from_pending(node) }
}

fn list_next(node: *mut ListHead) -> *mut ListHead {
    // SAFETY: The caller supplies a live list node.
    unsafe { bindings::rust_helper_firmware_load_list_next(node) }
}

fn list_init(node: *mut ListHead) {
    // SAFETY: The caller supplies storage owned by this operation.
    unsafe { bindings::rust_helper_firmware_load_list_init(node) };
}

fn list_add(node: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller supplies one unlinked node and its exact list head.
    unsafe { bindings::rust_helper_firmware_load_list_add(node, head) };
}

fn list_del(node: *mut ListHead) {
    // SAFETY: The caller supplies one linked or self-initialized node.
    unsafe { bindings::rust_helper_firmware_load_list_del(node) };
}

fn list_del_init(node: *mut ListHead) {
    // SAFETY: The caller supplies one linked or self-initialized node.
    unsafe { bindings::rust_helper_firmware_load_list_del_init(node) };
}

fn priv_name_equal(fw_priv: *const FwPriv, name: *const c_char) -> bool {
    // SAFETY: The caller supplies one live object and NUL-terminated name.
    unsafe { bindings::rust_helper_firmware_load_priv_name_equal(fw_priv, name) }
}

fn global_mutex_lock() {
    // SAFETY: The helper acquires the retained serialization mutex.
    unsafe { bindings::rust_helper_firmware_load_global_mutex_lock() };
}

fn global_mutex_unlock() {
    // SAFETY: The caller acquired this exact global mutex.
    unsafe { bindings::rust_helper_firmware_load_global_mutex_unlock() };
}

fn global_abort_get() -> bool {
    // SAFETY: The helper reads the retained global abort state.
    unsafe { bindings::rust_helper_firmware_load_global_abort_get() }
}

fn global_abort_set(abort_all: bool) {
    // SAFETY: The caller owns the transition that publishes global abort state.
    unsafe { bindings::rust_helper_firmware_load_global_abort_set(abort_all) };
}

fn global_cache_get() -> *mut FirmwareCache {
    // SAFETY: The helper returns the retained process-wide firmware cache.
    unsafe { bindings::rust_helper_firmware_load_global_cache_get() }
}

fn cache_state_get(fwc: *mut FirmwareCache) -> c_int {
    // SAFETY: The caller supplies the retained firmware cache layout.
    unsafe { bindings::rust_helper_firmware_load_cache_state_get(fwc) }
}

fn cache_piggyback(fw_priv: *mut FwPriv) {
    // SAFETY: The caller specifies one live firmware request object.
    unsafe { bindings::rust_helper_firmware_load_cache_piggyback(fw_priv) };
}

fn add_devm_name(device: *mut Device, name: *const c_char) -> c_int {
    // SAFETY: The caller supplies live device and firmware-name pointers.
    unsafe { bindings::rust_helper_firmware_load_add_devm_name(device, name) }
}

fn set_page_data(fw_priv: *mut FwPriv, fw: *mut Firmware) {
    // SAFETY: The caller transfers the retained page information last.
    unsafe { bindings::rust_helper_firmware_load_set_page_data(fw_priv, fw) };
}

fn fallback_force_get() -> c_int {
    // SAFETY: The helper reads the retained sysctl configuration.
    unsafe { bindings::rust_helper_firmware_load_fallback_force_get() }
}

fn fallback_ignore_get() -> c_int {
    // SAFETY: The helper reads the retained sysctl configuration.
    unsafe { bindings::rust_helper_firmware_load_fallback_ignore_get() }
}

fn fallback_old_timeout_get() -> c_int {
    // SAFETY: The helper reads the retained fallback timeout backup.
    unsafe { bindings::rust_helper_firmware_load_fallback_old_timeout_get() }
}

fn fallback_old_timeout_set(timeout: c_int) {
    // SAFETY: The caller owns the timeout-backup transition.
    unsafe { bindings::rust_helper_firmware_load_fallback_old_timeout_set(timeout) };
}

fn fallback_timeout_get() -> c_int {
    // SAFETY: The helper reads the retained fallback timeout.
    unsafe { bindings::rust_helper_firmware_load_fallback_timeout_get() }
}

fn fallback_timeout_set(timeout: c_int) {
    // SAFETY: The caller owns the fallback-timeout transition.
    unsafe { bindings::rust_helper_firmware_load_fallback_timeout_set(timeout) };
}

fn timeout_max() -> c_long {
    // SAFETY: The helper returns the retained maximum jiffy value.
    unsafe { bindings::rust_helper_firmware_load_timeout_max() }
}

fn timeout_schedule() -> c_long {
    // SAFETY: The helper returns the retained schedule timeout value.
    unsafe { bindings::rust_helper_firmware_load_timeout_schedule() }
}

fn timeout_hz() -> c_long {
    // SAFETY: The helper returns the retained timer frequency.
    unsafe { bindings::rust_helper_firmware_load_timeout_hz() }
}

fn security_load_data() -> c_int {
    // SAFETY: The helper invokes the retained security callback with its ABI.
    unsafe { bindings::rust_helper_firmware_load_security_load_data() }
}

fn umh_read_lock_wait(timeout: c_long) -> c_long {
    // SAFETY: The helper invokes the retained usermode-helper lock primitive.
    unsafe { bindings::rust_helper_firmware_load_umh_read_lock_wait(timeout) }
}

fn umh_read_trylock() -> c_int {
    // SAFETY: The helper invokes the retained usermode-helper lock primitive.
    unsafe { bindings::rust_helper_firmware_load_umh_read_trylock() }
}

fn umh_read_unlock() {
    // SAFETY: The caller acquired the retained usermode-helper read lock.
    unsafe { bindings::rust_helper_firmware_load_umh_read_unlock() };
}

fn create_instance(
    firmware: *mut Firmware,
    name: *const c_char,
    device: *mut Device,
    opt_flags: u32,
) -> *mut FwSysfs {
    // SAFETY: The caller supplies the retained firmware publication inputs.
    unsafe {
        bindings::rust_helper_firmware_load_create_instance(firmware, name, device, opt_flags)
    }
}

fn instance_error(instance: *mut FwSysfs) -> c_int {
    // SAFETY: The helper recognizes either a live instance or an ERR_PTR.
    unsafe { bindings::rust_helper_firmware_load_instance_error(instance) }
}

fn instance_set_priv(instance: *mut FwSysfs, fw_priv: *mut FwPriv) {
    // SAFETY: The caller owns one live instance and firmware request.
    unsafe {
        bindings::rust_helper_firmware_load_instance_set_priv(instance, fw_priv);
    }
}

fn instance_priv_get(instance: *mut FwSysfs) -> *mut FwPriv {
    // SAFETY: The caller supplies one live firmware sysfs instance.
    unsafe { bindings::rust_helper_firmware_load_instance_priv_get(instance) }
}

fn device_add(device: *mut Device) -> c_int {
    // SAFETY: The caller supplies one initialized firmware device.
    unsafe { bindings::rust_helper_firmware_load_device_add(device) }
}

fn device_del(device: *mut Device) {
    // SAFETY: The caller added this exact firmware device.
    unsafe { bindings::rust_helper_firmware_load_device_del(device) };
}

fn device_put(device: *mut Device) {
    // SAFETY: The caller owns one reference to this firmware device.
    unsafe { bindings::rust_helper_firmware_load_device_put(device) };
}

fn device_uevent_suppress(device: *mut Device, suppress: bool) {
    // SAFETY: The caller supplies one live firmware device.
    unsafe {
        bindings::rust_helper_firmware_load_device_uevent_suppress(device, suppress);
    }
}

fn device_uevent_add(device: *mut Device) -> c_int {
    // SAFETY: The caller published this firmware device and requests ADD.
    unsafe { bindings::rust_helper_firmware_load_device_uevent_add(device) }
}

fn log_priv_alloc(name: *const c_char, fw_priv: *const FwPriv) {
    // SAFETY: The caller supplies the retained allocation identity.
    unsafe {
        bindings::rust_helper_firmware_load_log_priv_alloc(name, fw_priv);
    }
}

fn log_priv_batched() {
    // SAFETY: The helper formats the retained batched-request diagnostic.
    unsafe { bindings::rust_helper_firmware_load_log_priv_batched() };
}

fn log_priv_free(fw_priv: *const FwPriv) {
    // SAFETY: The caller still owns the object before final removal.
    unsafe { bindings::rust_helper_firmware_load_log_priv_free(fw_priv) };
}

fn log_device_add(device: *mut Device) {
    // SAFETY: The caller supplies the failed firmware device.
    unsafe { bindings::rust_helper_firmware_load_log_device_add(device) };
}

fn log_timeout(device: *mut Device, name: *const c_char) {
    // SAFETY: The caller supplies the retained request identity.
    unsafe { bindings::rust_helper_firmware_load_log_timeout(device, name) };
}

fn log_locked(device: *mut Device, name: *const c_char, error: c_int) {
    // SAFETY: The caller supplies the retained locked-helper diagnostic.
    unsafe {
        bindings::rust_helper_firmware_load_log_locked(device, name, error);
    }
}

fn warn_locked(error: c_int) -> c_int {
    // SAFETY: The helper reports one nonzero lock result without changing it.
    unsafe { bindings::rust_helper_firmware_load_warn_locked(error) }
}

fn log_device_request(device: *mut Device, name: *const c_char) {
    // SAFETY: The caller supplies the published firmware request.
    unsafe {
        bindings::rust_helper_firmware_load_log_device_request(device, name);
    }
}

fn log_fallback_warn(device: *mut Device, name: *const c_char) {
    // SAFETY: The caller selected the warning fallback diagnostic.
    unsafe {
        bindings::rust_helper_firmware_load_log_fallback_warn(device, name);
    }
}

fn log_fallback_debug(device: *mut Device, name: *const c_char) {
    // SAFETY: The caller selected the debug fallback diagnostic.
    unsafe {
        bindings::rust_helper_firmware_load_log_fallback_debug(device, name);
    }
}

fn log_ignore_once() {
    // SAFETY: The helper formats the retained ignore-once diagnostic.
    unsafe { bindings::rust_helper_firmware_load_log_ignore_once() };
}

fn is_status(fw_priv: *mut FwPriv, status: FwStatus) -> bool {
    state_status_get(fw_priv) == status as c_int
}

fn wait_common(fw_priv: *mut FwPriv, timeout: c_long) -> c_int {
    let result = state_wait_raw(fw_priv, timeout);

    if result != 0 && is_status(fw_priv, STATUS_ABORTED) {
        return ENOENT;
    }
    if result == 0 {
        return -(bindings::ETIMEDOUT as c_int);
    }
    if result < 0 {
        return result as c_int;
    }
    0
}

fn set_state(fw_priv: *mut FwPriv, status: FwStatus) {
    state_status_set(fw_priv, status as c_int);

    if status == STATUS_DONE || status == STATUS_ABORTED {
        list_del_init(priv_pending(fw_priv));
        state_complete(fw_priv);
    }
}

fn allocate_fw_priv(
    fw_name: *const c_char,
    fwc: *mut FirmwareCache,
    dbuf: *mut core::ffi::c_void,
    size: usize,
    offset: usize,
    opt_flags: u32,
) -> *mut FwPriv {
    if opt_flags & OPT_PARTIAL != 0 && dbuf.is_null() {
        return core::ptr::null_mut();
    }
    if offset != 0 && opt_flags & OPT_PARTIAL == 0 {
        return core::ptr::null_mut();
    }

    if gate(Stage::LookupAllocate, 0) {
        return core::ptr::null_mut();
    }

    let fw_priv = priv_alloc(fw_name, fwc, dbuf, size, offset, opt_flags);
    if fw_priv.is_null() {
        return fw_priv;
    }

    state_completion_init(fw_priv);
    state_status_set(fw_priv, STATUS_UNKNOWN as c_int);
    list_init(priv_list(fw_priv));
    list_init(priv_pending(fw_priv));
    log_priv_alloc(fw_name, fw_priv);
    fw_priv
}

fn lookup_fw_priv(fw_name: *const c_char) -> *mut FwPriv {
    let fwc = global_cache_get();
    let head = cache_head(fwc);
    let mut node = list_next(head);

    while node != head {
        let fw_priv = priv_from_list(node);

        if priv_name_equal(fw_priv, fw_name) {
            return fw_priv;
        }
        node = list_next(node);
    }
    core::ptr::null_mut()
}

fn release_unlinked_priv(fw_priv: *mut FwPriv) {
    if priv_is_paged_get(fw_priv) {
        priv_free_paged_payload(fw_priv);
    } else if priv_allocated_size_get(fw_priv) == 0 {
        priv_free_raw_payload(fw_priv);
    }
    priv_free_name(fw_priv);
    priv_free_struct(fw_priv);
}

fn alloc_lookup_inner(
    fw_name: *const c_char,
    fwc: *mut FirmwareCache,
    fw_priv_out: *mut *mut FwPriv,
    dbuf: *mut core::ffi::c_void,
    size: usize,
    offset: usize,
    opt_flags: u32,
) -> c_int {
    cache_lock(fwc);

    if opt_flags & (OPT_NOCACHE | OPT_PARTIAL) == 0 {
        let existing = lookup_fw_priv(fw_name);
        if !existing.is_null() {
            if gate(Stage::LookupExisting, existing as usize) {
                cache_unlock(fwc);
                // SAFETY: The caller supplies one writable result slot.
                unsafe {
                    *fw_priv_out = core::ptr::null_mut();
                }
                return EIO;
            }
            priv_kref_get(existing);
            cache_unlock(fwc);
            // SAFETY: The caller supplies one writable result slot.
            unsafe {
                *fw_priv_out = existing;
            }
            log_priv_batched();
            return 1;
        }
    }

    let fresh = allocate_fw_priv(fw_name, fwc, dbuf, size, offset, opt_flags);
    if !fresh.is_null() && opt_flags & OPT_NOCACHE == 0 {
        if gate(Stage::LookupPublish, fresh as usize) {
            cache_unlock(fwc);
            // SAFETY: The caller supplies one writable result slot.
            unsafe {
                *fw_priv_out = core::ptr::null_mut();
            }
            release_unlinked_priv(fresh);
            return EIO;
        }
        list_add(priv_list(fresh), cache_head(fwc));
    }
    cache_unlock(fwc);

    // SAFETY: The caller supplies one writable result slot.
    unsafe {
        *fw_priv_out = fresh;
    }
    if fresh.is_null() {
        -(bindings::ENOMEM as c_int)
    } else {
        0
    }
}

fn assign_inner(fw: *mut Firmware, device: *mut Device) -> c_int {
    let fw_priv = if fw.is_null() {
        return -(bindings::EINVAL as c_int);
    } else {
        // SAFETY: The caller supplies one retained firmware result.
        unsafe { (*fw).priv_.cast::<FwPriv>() }
    };

    if fw_priv.is_null() {
        return ENOENT;
    }

    global_mutex_lock();
    if priv_size_get(fw_priv) == 0 || is_status(fw_priv, STATUS_ABORTED) {
        global_mutex_unlock();
        return ENOENT;
    }

    let opt_flags = priv_opt_flags_get(fw_priv);

    if !device.is_null() && opt_flags & OPT_UEVENT != 0 && opt_flags & OPT_NOCACHE == 0 {
        if gate(Stage::AssignDevres, fw_priv as usize) {
            global_mutex_unlock();
            return EIO;
        }
        let ret = add_devm_name(device, priv_name_get(fw_priv));
        if ret != 0 {
            global_mutex_unlock();
            return ret;
        }
    }

    if opt_flags & OPT_NOCACHE == 0
        && cache_state_get(priv_fwc_get(fw_priv)) == FW_LOADER_START_CACHE
    {
        if gate(Stage::AssignPiggyback, fw_priv as usize) {
            global_mutex_unlock();
            return EIO;
        }
        cache_piggyback(fw_priv);
    }

    if gate(Stage::AssignPublish, fw_priv as usize) {
        global_mutex_unlock();
        return EIO;
    }

    set_page_data(fw_priv, fw);
    global_mutex_unlock();
    0
}

fn abort_batch_inner(fw: *mut Firmware) {
    if fw.is_null() {
        return;
    }

    // SAFETY: The caller supplies one firmware result.
    let fw_priv = unsafe { (*fw).priv_.cast::<FwPriv>() };
    if fw_priv.is_null() {
        return;
    }

    global_mutex_lock();
    if gate(Stage::AbortBatch, fw_priv as usize) {
        global_mutex_unlock();
        return;
    }
    if !is_status(fw_priv, STATUS_ABORTED) {
        set_state(fw_priv, STATUS_ABORTED);
    }
    global_mutex_unlock();
}

fn abort_load(fw_priv: *mut FwPriv) {
    if is_status(fw_priv, STATUS_ABORTED) || is_status(fw_priv, STATUS_DONE) {
        return;
    }
    set_state(fw_priv, STATUS_ABORTED);
}

fn load_timeout() -> c_long {
    let timeout = fallback_timeout_get();

    if timeout > 0 {
        timeout as c_long * timeout_hz()
    } else {
        timeout_max()
    }
}

fn kill_pending_inner(kill_all: bool) {
    global_mutex_lock();
    if gate(Stage::AbortPending, 0) {
        global_mutex_unlock();
        return;
    }

    let head = pending_head();
    let mut node = list_next(head);

    while node != head {
        let fw_priv = priv_from_pending(node);
        let next = list_next(node);

        if kill_all || !priv_need_uevent_get(fw_priv) {
            abort_load(fw_priv);
        }
        node = next;
    }

    if kill_all {
        global_abort_set(true);
    }
    global_mutex_unlock();
}

fn force_policy(opt_flags: u32) -> bool {
    fallback_force_get() != 0 || opt_flags & OPT_USERHELPER != 0
}

fn run_policy(opt_flags: u32) -> bool {
    if fallback_ignore_get() != 0 {
        if !gate(Stage::PolicyLogIgnore, 0) {
            log_ignore_once();
        }
        return false;
    }

    if opt_flags & OPT_NOFALLBACK_SYSFS != 0 {
        return false;
    }

    if gate(Stage::PolicySecurity, 0) {
        return false;
    }
    if security_load_data() < 0 {
        return false;
    }
    force_policy(opt_flags)
}

fn sysfs_cleanup(instance: *mut FwSysfs, added: bool) {
    let device = if instance.is_null() {
        core::ptr::null_mut()
    } else {
        // SAFETY: The caller owns one live fw_sysfs instance.
        unsafe { &raw mut (*instance).dev }
    };

    if added {
        device_del(device);
    }
    device_put(device);
}

fn load_sysfs_fallback_inner(instance: *mut FwSysfs, mut timeout: c_long) -> c_int {
    let fw_priv = instance_priv_get(instance);
    // SAFETY: The caller supplies one live firmware sysfs instance.
    let device = unsafe { &raw mut (*instance).dev };

    if priv_data_get(fw_priv).is_null() {
        priv_is_paged_set(fw_priv, true);
    }

    if gate(Stage::SysfsSuppress, fw_priv as usize) {
        sysfs_cleanup(instance, false);
        return EIO;
    }
    device_uevent_suppress(device, true);

    if gate(Stage::SysfsDeviceAdd, fw_priv as usize) {
        sysfs_cleanup(instance, false);
        return EIO;
    }

    let ret = device_add(device);
    if ret != 0 {
        log_device_add(device);
        sysfs_cleanup(instance, false);
        return ret;
    }

    global_mutex_lock();
    if gate(Stage::SysfsAbortCheck, fw_priv as usize) {
        global_mutex_unlock();
        sysfs_cleanup(instance, true);
        return EIO;
    }

    if global_abort_get() || is_status(fw_priv, STATUS_ABORTED) {
        global_mutex_unlock();
        sysfs_cleanup(instance, true);
        return EINTR;
    }

    if is_status(fw_priv, STATUS_DONE) {
        global_mutex_unlock();
        sysfs_cleanup(instance, true);
        return 0;
    }

    if gate(Stage::SysfsPendingAdd, fw_priv as usize) {
        global_mutex_unlock();
        sysfs_cleanup(instance, true);
        return EIO;
    }

    list_add(priv_pending(fw_priv), pending_head());
    global_mutex_unlock();

    let opt_flags = priv_opt_flags_get(fw_priv);
    if opt_flags & OPT_UEVENT != 0 {
        if gate(Stage::SysfsUeventSet, fw_priv as usize) {
            abort_load(fw_priv);
            sysfs_cleanup(instance, true);
            return EIO;
        }
        priv_need_uevent_set(fw_priv, true);
        device_uevent_suppress(device, false);
        log_device_request(device, priv_name_get(fw_priv));
        if gate(Stage::SysfsUeventPublish, fw_priv as usize) {
            abort_load(fw_priv);
            sysfs_cleanup(instance, true);
            return EIO;
        }
        let _ = device_uevent_add(device);
    } else {
        timeout = timeout_max();
    }

    if gate(Stage::SysfsWait, fw_priv as usize) {
        abort_load(fw_priv);
        sysfs_cleanup(instance, true);
        return EIO;
    }

    let mut retval = wait_common(fw_priv, timeout);
    if retval < 0 && retval != ENOENT {
        global_mutex_lock();
        abort_load(fw_priv);
        global_mutex_unlock();
    }

    if is_status(fw_priv, STATUS_ABORTED) {
        if retval == ERESTARTSYS {
            retval = EINTR;
        }
    } else if priv_is_paged_get(fw_priv) && priv_data_get(fw_priv).is_null() {
        retval = ENOMEM;
    }

    if gate(Stage::SysfsCleanup, fw_priv as usize) {
        retval = EIO;
    }
    sysfs_cleanup(instance, true);
    retval
}

fn load_from_user_helper_inner(
    firmware: *mut Firmware,
    name: *const c_char,
    device: *mut Device,
    opt_flags: u32,
) -> c_int {
    let mut timeout = load_timeout();

    if opt_flags & OPT_NOWAIT != 0 {
        if gate(Stage::UmhWait, 0) {
            return EIO;
        }
        timeout = umh_read_lock_wait(timeout);
        if timeout == 0 {
            log_timeout(device, name);
            return EBUSY;
        }
    } else {
        if gate(Stage::UmhTrylock, 0) {
            return EIO;
        }
        let ret = umh_read_trylock();
        if ret != 0 {
            let ret = warn_locked(ret);
            log_locked(device, name, ret);
            return ret;
        }
    }

    if gate(Stage::InstanceCreate, 0) {
        umh_read_unlock();
        return EIO;
    }

    let instance = create_instance(firmware, name, device, opt_flags);
    let ret = instance_error(instance);
    if ret != 0 {
        umh_read_unlock();
        return ret;
    }

    // SAFETY: The caller supplies one live firmware result.
    let fw_priv = unsafe { (*firmware).priv_.cast::<FwPriv>() };
    instance_set_priv(instance, fw_priv);

    if gate(Stage::FallbackLoad, fw_priv as usize) {
        // SAFETY: The newly allocated instance remains initialized and unreported.
        let fw_device = unsafe { &raw mut (*instance).dev };
        device_put(fw_device);
        umh_read_unlock();
        return EIO;
    }

    let mut ret = load_sysfs_fallback_inner(instance, timeout);
    if ret == 0 {
        if gate(Stage::FallbackAssign, fw_priv as usize) {
            umh_read_unlock();
            return EIO;
        }
        ret = assign_inner(firmware, device);
    }

    umh_read_unlock();
    ret
}

fn cache_timeout_inner() {
    if gate(Stage::FallbackSaveTimeout, 0) {
        return;
    }
    let old = fallback_timeout_get();
    if gate(Stage::FallbackSetTimeout, 0) {
        return;
    }
    fallback_old_timeout_set(old);
    fallback_timeout_set(10);
}

fn default_timeout_inner() {
    if gate(Stage::FallbackRestoreTimeout, 0) {
        return;
    }
    fallback_timeout_set(fallback_old_timeout_get());
}

/// Initializes one firmware request state.
#[export]
unsafe extern "C" fn fw_state_init(fw_priv: *mut FwPriv) {
    state_completion_init(fw_priv);
    state_status_set(fw_priv, STATUS_UNKNOWN as c_int);
}

/// Checks whether a firmware request has one exact status.
#[export]
unsafe extern "C" fn __fw_state_check(fw_priv: *mut FwPriv, status: FwStatus) -> bool {
    state_status_get(fw_priv) == status as c_int
}

/// Waits for one firmware request and selects the kernel result.
#[export]
unsafe extern "C" fn __fw_state_wait_common(fw_priv: *mut FwPriv, timeout: c_long) -> c_int {
    wait_common(fw_priv, timeout)
}

/// Applies one firmware state transition and completes terminal states.
#[export]
unsafe extern "C" fn __fw_state_set(fw_priv: *mut FwPriv, status: FwStatus) {
    set_state(fw_priv, status);
}

/// Aborts one firmware request.
#[export]
unsafe extern "C" fn fw_state_aborted(fw_priv: *mut FwPriv) {
    set_state(fw_priv, STATUS_ABORTED);
}

/// Checks whether one firmware request is aborted.
#[export]
unsafe extern "C" fn fw_state_is_aborted(fw_priv: *mut FwPriv) -> bool {
    is_status(fw_priv, STATUS_ABORTED)
}

/// Starts one firmware request load.
#[export]
unsafe extern "C" fn fw_state_start(fw_priv: *mut FwPriv) {
    set_state(fw_priv, STATUS_LOADING);
}

/// Completes one firmware request load.
#[export]
unsafe extern "C" fn fw_state_done(fw_priv: *mut FwPriv) {
    set_state(fw_priv, STATUS_DONE);
}

/// Checks whether one firmware request is complete.
#[export]
unsafe extern "C" fn fw_state_is_done(fw_priv: *mut FwPriv) -> bool {
    is_status(fw_priv, STATUS_DONE)
}

/// Checks whether one firmware request is loading.
#[export]
unsafe extern "C" fn fw_state_is_loading(fw_priv: *mut FwPriv) -> bool {
    is_status(fw_priv, STATUS_LOADING)
}

/// Waits indefinitely for one firmware request.
#[export]
unsafe extern "C" fn fw_state_wait(fw_priv: *mut FwPriv) -> c_int {
    wait_common(fw_priv, timeout_schedule())
}

/// Allocates and initializes one firmware request object.
#[export]
unsafe extern "C" fn __allocate_fw_priv(
    fw_name: *const c_char,
    fwc: *mut FirmwareCache,
    dbuf: *mut core::ffi::c_void,
    size: usize,
    offset: usize,
    opt_flags: u32,
) -> *mut FwPriv {
    allocate_fw_priv(fw_name, fwc, dbuf, size, offset, opt_flags)
}

/// Looks up one request in the retained cache list.
#[export]
unsafe extern "C" fn __lookup_fw_priv(fw_name: *const c_char) -> *mut FwPriv {
    lookup_fw_priv(fw_name)
}

/// Admits one request to the cache lookup or allocates a new request.
#[export]
unsafe extern "C" fn alloc_lookup_fw_priv(
    fw_name: *const c_char,
    fwc: *mut FirmwareCache,
    fw_priv: *mut *mut FwPriv,
    dbuf: *mut core::ffi::c_void,
    size: usize,
    offset: usize,
    opt_flags: u32,
) -> c_int {
    alloc_lookup_inner(fw_name, fwc, fw_priv, dbuf, size, offset, opt_flags)
}

/// Releases the last reference and removes one request in policy order.
#[export]
unsafe extern "C" fn __free_fw_priv(reference: *mut Kref) {
    let fw_priv = priv_from_kref(reference);
    let fwc = priv_fwc_get(fw_priv);

    log_priv_free(fw_priv);
    list_del(priv_list(fw_priv));
    cache_unlock(fwc);

    release_unlinked_priv(fw_priv);
}

/// Drops one firmware request reference.
#[export]
unsafe extern "C" fn free_fw_priv(fw_priv: *mut FwPriv) {
    let fwc = priv_fwc_get(fw_priv);

    cache_lock(fwc);
    if priv_kref_put(fw_priv, __free_fw_priv) == 0 {
        cache_unlock(fwc);
    }
}

/// Publishes one loaded firmware result under the global mutex.
#[export]
unsafe extern "C" fn assign_fw(fw: *mut Firmware, device: *mut Device) -> c_int {
    assign_inner(fw, device)
}

/// Aborts a failed batched request once.
#[export]
unsafe extern "C" fn fw_abort_batch_reqs(fw: *mut Firmware) {
    abort_batch_inner(fw);
}

/// Aborts one active request unless it is already terminal.
#[export]
unsafe extern "C" fn __fw_load_abort(fw_priv: *mut FwPriv) {
    abort_load(fw_priv);
}

/// Aborts the request owned by one sysfs instance.
#[export]
unsafe extern "C" fn fw_load_abort(instance: *mut FwSysfs) {
    let fw_priv = instance_priv_get(instance);

    if !fw_priv.is_null() {
        abort_load(fw_priv);
    }
}

/// Saves the configured timeout and selects the cache timeout.
#[export]
extern "C" fn fw_fallback_set_cache_timeout() {
    cache_timeout_inner();
}

/// Restores the configured timeout after cache loading.
#[export]
extern "C" fn fw_fallback_set_default_timeout() {
    default_timeout_inner();
}

/// Selects the fallback loading timeout in jiffies.
#[export]
extern "C" fn firmware_loading_timeout() -> c_long {
    load_timeout()
}

/// Waits for one fallback request with the supplied timeout.
#[export]
unsafe extern "C" fn fw_sysfs_wait_timeout(fw_priv: *mut FwPriv, timeout: c_long) -> c_int {
    // Keep the fallback entry distinct from the shared wait entry.
    wait_common(fw_priv, core::hint::black_box(timeout))
}

/// Aborts selected pending fallback requests.
#[export]
unsafe extern "C" fn kill_pending_fw_fallback_reqs(kill_all: bool) {
    kill_pending_inner(kill_all);
}

/// Publishes, requests, waits for, and cleans up one sysfs fallback request.
#[export]
unsafe extern "C" fn fw_load_sysfs_fallback(instance: *mut FwSysfs, timeout: c_long) -> c_int {
    load_sysfs_fallback_inner(instance, timeout)
}

/// Creates, loads, and assigns one usermode-helper fallback request.
#[export]
unsafe extern "C" fn fw_load_from_user_helper(
    firmware: *mut Firmware,
    name: *const c_char,
    device: *mut Device,
    opt_flags: u32,
) -> c_int {
    load_from_user_helper_inner(firmware, name, device, opt_flags)
}

/// Decides whether the configuration or caller forces sysfs fallback.
#[export]
extern "C" fn fw_force_sysfs_fallback(opt_flags: u32) -> bool {
    force_policy(opt_flags)
}

/// Applies sysctl, option, security, and force fallback admission.
#[export]
extern "C" fn fw_run_sysfs_fallback(opt_flags: u32) -> bool {
    run_policy(opt_flags)
}

/// Runs sysfs fallback after direct loading has failed.
#[export]
unsafe extern "C" fn firmware_fallback_sysfs(
    fw: *mut Firmware,
    name: *const c_char,
    device: *mut Device,
    opt_flags: u32,
    ret: c_int,
) -> c_int {
    if !run_policy(opt_flags) {
        return ret;
    }

    if opt_flags & OPT_NO_WARN == 0 {
        log_fallback_warn(device, name);
    } else {
        log_fallback_debug(device, name);
    }
    load_from_user_helper_inner(fw, name, device, opt_flags)
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn trace_count() -> u32 {
    TRACE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn trace_at(index: u32) -> u32 {
    if (index as usize) < TRACE_LIMIT {
        TRACE[index as usize].load(Ordering::Relaxed)
    } else {
        u32::MAX
    }
}

#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
fn stage_count(stage: u32) -> u32 {
    if (stage as usize) < STAGE_COUNT {
        STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
    } else {
        0
    }
}

/// Resets focused firmware-loader state observations.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE.store(false, Ordering::Relaxed);
    TRACE_COUNT.store(0, Ordering::Relaxed);
    SCOPE.store(0, Ordering::Relaxed);
    for entry in &TRACE {
        entry.store(0, Ordering::Relaxed);
    }
}

/// Enables or disables focused firmware-loader trace capture.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

/// Restricts capture to one firmware request object.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_scope(fw_priv: *const FwPriv) {
    SCOPE.store(fw_priv as usize, Ordering::Release);
}

/// Selects the next production stage that fails.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the number of injected failures consumed by native Rust.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_failure_count() -> u32 {
    failure_count()
}

/// Returns one observed production-stage count.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_stage_count(stage: u32) -> u32 {
    stage_count(stage)
}

/// Returns the number of captured production-stage trace entries.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_trace_count() -> u32 {
    trace_count()
}

/// Returns one captured production-stage trace entry.
#[cfg(CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_firmware_load_state_test_trace_at(index: u32) -> u32 {
    trace_at(index)
}
