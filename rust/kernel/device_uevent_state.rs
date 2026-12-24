// SPDX-License-Identifier: GPL-2.0-only

//! Native device uevent state.
//!
//! Rust owns kset lookup, suppression and filtering, subsystem selection,
//! environment assembly, caller variables, add and remove state, sequence
//! publication, broadcast selection, synthetic argument parsing, device
//! callback ordering, and failure cleanup. C retains shared layouts, locks,
//! allocation, variable formatting, netlink and usermode-helper delivery,
//! callback ABI, and logging primitives.

// This is a narrow C FFI boundary over audited kernel layouts and callbacks.
#![allow(clippy::cast_lossless)]
#![allow(clippy::cmp_null)]
#![allow(clippy::manual_c_str_literals)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint};
use macros::export;

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Action = bindings::kobject_action;
type Bus = bindings::bus_type;
type Class = bindings::class;
type Device = bindings::device;
type DeviceDriver = bindings::device_driver;
type DeviceType = bindings::device_type;
type Env = bindings::kobj_uevent_env;
type KObject = bindings::kobject;
type KObjType = bindings::kobj_type;
type KSet = bindings::kset;
type KSetOps = bindings::kset_uevent_ops;
type NsCommon = bindings::ns_common;
type NsOps = bindings::kobj_ns_type_operations;
type SubsystemPrivate = bindings::subsys_private;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const EIO: c_int = -(bindings::EIO as c_int);

const ACTION_ADD: Action = bindings::kobject_action_KOBJ_ADD;
const ACTION_REMOVE: Action = bindings::kobject_action_KOBJ_REMOVE;
const ACTION_CHANGE: Action = bindings::kobject_action_KOBJ_CHANGE;
const ACTION_MOVE: Action = bindings::kobject_action_KOBJ_MOVE;
const ACTION_ONLINE: Action = bindings::kobject_action_KOBJ_ONLINE;
const ACTION_OFFLINE: Action = bindings::kobject_action_KOBJ_OFFLINE;
const ACTION_BIND: Action = bindings::kobject_action_KOBJ_BIND;
const ACTION_UNBIND: Action = bindings::kobject_action_KOBJ_UNBIND;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    EnvAlloc = 0,
    PathAlloc = 1,
    ActionVar = 2,
    DevpathVar = 3,
    SubsystemVar = 4,
    CallerVar = 5,
    KsetEvent = 6,
    AddFlag = 7,
    UnbindZap = 8,
    Sequence = 9,
    NetBroadcast = 10,
    SynthEnvAlloc = 11,
    SynthUuidVar = 12,
    SynthArgVar = 13,
    SynthDispatch = 14,
    NetBroadcastUntagged = 15,
    NetBroadcastTagged = 16,
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 17;
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
static SCOPE: AtomicUsize = AtomicUsize::new(0);

fn record(_stage: Stage, _kobj: *const KObject) {
    #[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire)
        && (SCOPE.load(Ordering::Acquire) == 0 || SCOPE.load(Ordering::Acquire) == _kobj as usize)
    {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage, kobj: *const KObject) -> bool {
    if SCOPE.load(Ordering::Acquire) != 0 && SCOPE.load(Ordering::Acquire) != kobj as usize {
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

#[cfg(not(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage, _kobj: *const KObject) -> bool {
    false
}

#[inline]
fn check_stage(stage: Stage, kobj: *const KObject) -> bool {
    record(stage, kobj);
    stage_failure(stage, kobj)
}

fn env_alloc() -> *mut Env {
    // SAFETY: The helper allocates the retained zeroed uevent layout.
    unsafe { bindings::rust_helper_device_uevent_env_alloc() }
}

fn memory_free(ptr: *const core::ffi::c_void) {
    // SAFETY: The caller transfers one helper allocation or retained string.
    unsafe { bindings::rust_helper_device_uevent_memory_free(ptr) };
}

fn get_path(kobj: *const KObject) -> *mut c_char {
    // SAFETY: The caller supplies a live kobject for path allocation.
    unsafe { bindings::rust_helper_device_uevent_get_path(kobj) }
}

fn add_action(env: *mut Env, action: *const c_char) -> c_int {
    // SAFETY: The helper formats one fixed key into a live environment.
    unsafe { bindings::rust_helper_device_uevent_add_action(env, action) }
}

fn add_devpath(env: *mut Env, devpath: *const c_char) -> c_int {
    // SAFETY: The helper formats one fixed key into a live environment.
    unsafe { bindings::rust_helper_device_uevent_add_devpath(env, devpath) }
}

fn add_subsystem(env: *mut Env, subsystem: *const c_char) -> c_int {
    // SAFETY: The helper formats one fixed key into a live environment.
    unsafe { bindings::rust_helper_device_uevent_add_subsystem(env, subsystem) }
}

fn add_caller(env: *mut Env, value: *const c_char) -> c_int {
    // SAFETY: The caller supplies one NUL-terminated caller variable.
    unsafe { bindings::rust_helper_device_uevent_add_caller(env, value) }
}

fn add_seqnum(env: *mut Env, seqnum: u64) -> c_int {
    // SAFETY: The helper formats one fixed sequence key.
    unsafe { bindings::rust_helper_device_uevent_add_seqnum(env, seqnum) }
}

fn add_synth_uuid(env: *mut Env, buf: *const c_char) -> c_int {
    // SAFETY: Parsing verified at least UUID_STRING_LEN bytes at `buf`.
    unsafe { bindings::rust_helper_device_uevent_add_synth_uuid(env, buf) }
}

fn add_synth_arg(
    env: *mut Env,
    key: *const c_char,
    key_len: usize,
    value: *const c_char,
    value_len: usize,
) -> c_int {
    // SAFETY: Parsing verified both nonempty byte ranges before the call.
    unsafe {
        bindings::rust_helper_device_uevent_add_synth_arg(env, key, key_len, value, value_len)
    }
}

fn seqnum_next() -> u64 {
    // SAFETY: The retained atomic publishes one unique uevent sequence.
    unsafe { bindings::rust_helper_device_uevent_seqnum_next() }
}

fn kobj_kset(kobj: *const KObject) -> *mut KSet {
    // SAFETY: The caller supplies a live kobject before its kset lookup.
    unsafe { bindings::rust_helper_device_uevent_kobj_kset(kobj) }
}

fn kobj_parent(kobj: *const KObject) -> *mut KObject {
    // SAFETY: The caller supplies a live kobject while walking the hierarchy.
    unsafe { bindings::rust_helper_device_uevent_kobj_parent(kobj) }
}

fn kobj_ktype(kobj: *const KObject) -> *const KObjType {
    // SAFETY: The helper reads the retained type pointer from a live kobject.
    unsafe { bindings::rust_helper_device_uevent_kobj_ktype(kobj) }
}

fn kset_ops(kset: *const KSet) -> *const KSetOps {
    // SAFETY: The helper reads the retained callback table.
    unsafe { bindings::rust_helper_device_uevent_kset_ops(kset) }
}

fn kset_parent(kset: *const KSet) -> *mut KObject {
    // SAFETY: The helper reads the embedded kobject's retained parent.
    unsafe { bindings::rust_helper_device_uevent_kset_parent(kset) }
}

fn kset_name(kset: *const KSet) -> *const c_char {
    // SAFETY: The helper reads the embedded live kobject's retained name.
    unsafe { bindings::rust_helper_device_uevent_kset_name(kset) }
}

fn has_filter(ops: *const KSetOps) -> bool {
    // SAFETY: The helper checks one possibly null callback table.
    unsafe { bindings::rust_helper_device_uevent_has_filter(ops) }
}

fn call_filter(ops: *const KSetOps, kobj: *const KObject) -> c_int {
    // SAFETY: The caller checked that the filter callback exists.
    unsafe { bindings::rust_helper_device_uevent_call_filter(ops, kobj) }
}

fn has_name(ops: *const KSetOps) -> bool {
    // SAFETY: The helper checks one possibly null callback table.
    unsafe { bindings::rust_helper_device_uevent_has_name(ops) }
}

fn call_name(ops: *const KSetOps, kobj: *const KObject) -> *const c_char {
    // SAFETY: The caller checked that the name callback exists.
    unsafe { bindings::rust_helper_device_uevent_call_name(ops, kobj) }
}

fn has_uevent(ops: *const KSetOps) -> bool {
    // SAFETY: The helper checks one possibly null callback table.
    unsafe { bindings::rust_helper_device_uevent_has_uevent(ops) }
}

fn call_uevent(ops: *const KSetOps, kobj: *const KObject, env: *mut Env) -> c_int {
    // SAFETY: The caller checked that the uevent callback exists.
    unsafe { bindings::rust_helper_device_uevent_call_uevent(ops, kobj, env) }
}

fn ns_ops(kobj: *const KObject) -> *const NsOps {
    // SAFETY: The caller supplies a live kobject for namespace lookup.
    unsafe { bindings::rust_helper_device_uevent_ns_ops(kobj) }
}

fn ns_ops_type(ops: *const NsOps) -> bindings::kobj_ns_type {
    // SAFETY: The helper inspects one possibly null namespace operation table.
    unsafe { bindings::rust_helper_device_uevent_ns_ops_type(ops) }
}

fn ns_has_netlink(ops: *const NsOps) -> bool {
    // SAFETY: The helper inspects one possibly null namespace operation table.
    unsafe { bindings::rust_helper_device_uevent_ns_has_netlink(ops) }
}

fn kobject_namespace(kobj: *const KObject) -> *const NsCommon {
    // SAFETY: The helper invokes the retained kobject namespace callback.
    unsafe { bindings::rust_helper_device_uevent_kobject_namespace(kobj) }
}

fn add_major(env: *mut Env, major: c_uint) -> c_int {
    // SAFETY: The helper formats one device-number key.
    unsafe { bindings::rust_helper_device_uevent_add_major(env, major) }
}

fn add_minor(env: *mut Env, minor: c_uint) -> c_int {
    // SAFETY: The helper formats one device-number key.
    unsafe { bindings::rust_helper_device_uevent_add_minor(env, minor) }
}

fn add_devname(env: *mut Env, name: *const c_char) -> c_int {
    // SAFETY: The caller supplies one retained device-node name.
    unsafe { bindings::rust_helper_device_uevent_add_devname(env, name) }
}

fn add_devmode(env: *mut Env, mode: c_uint) -> c_int {
    // SAFETY: The helper formats one retained device-node mode key.
    unsafe { bindings::rust_helper_device_uevent_add_devmode(env, mode) }
}

fn add_devuid(env: *mut Env, uid: bindings::uid_t) -> c_int {
    // SAFETY: The helper formats one mapped device-node UID key.
    unsafe { bindings::rust_helper_device_uevent_add_devuid(env, uid) }
}

fn add_devgid(env: *mut Env, gid: bindings::gid_t) -> c_int {
    // SAFETY: The helper formats one mapped device-node GID key.
    unsafe { bindings::rust_helper_device_uevent_add_devgid(env, gid) }
}

fn add_devtype(env: *mut Env, name: *const c_char) -> c_int {
    // SAFETY: The caller supplies one retained device-type name.
    unsafe { bindings::rust_helper_device_uevent_add_devtype(env, name) }
}

fn add_driver(env: *mut Env, name: *const c_char) -> c_int {
    // SAFETY: The caller supplies one retained driver name under bus lock.
    unsafe { bindings::rust_helper_device_uevent_add_driver(env, name) }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn add_home(env: *mut Env) -> c_int {
    // SAFETY: The helper formats the retained usermode-helper HOME variable.
    unsafe { bindings::rust_helper_device_uevent_add_home(env) }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn add_path(env: *mut Env) -> c_int {
    // SAFETY: The helper formats the retained usermode-helper PATH variable.
    unsafe { bindings::rust_helper_device_uevent_add_path(env) }
}

fn log_no_kset(kobj: *const KObject) {
    // SAFETY: The helper only formats the supplied live kobject identity.
    unsafe { bindings::rust_helper_device_uevent_log_no_kset(kobj) };
}

fn log_suppressed(kobj: *const KObject) {
    // SAFETY: The helper only formats the supplied live kobject identity.
    unsafe { bindings::rust_helper_device_uevent_log_suppressed(kobj) };
}

fn log_filtered(kobj: *const KObject) {
    // SAFETY: The helper only formats the supplied live kobject identity.
    unsafe { bindings::rust_helper_device_uevent_log_filtered(kobj) };
}

fn log_unset_subsystem(kobj: *const KObject) {
    // SAFETY: The helper only formats the supplied live kobject identity.
    unsafe { bindings::rust_helper_device_uevent_log_unset_subsystem(kobj) };
}

fn log_event_error(kobj: *const KObject, error: c_int) {
    // SAFETY: The helper only formats the supplied identity and return value.
    unsafe { bindings::rust_helper_device_uevent_log_event_error(kobj, error) };
}

fn log_synth_error(devpath: *const c_char, message: *const c_char) {
    // SAFETY: Both arguments are null or retained NUL-terminated strings.
    unsafe { bindings::rust_helper_device_uevent_log_synth_error(devpath, message) };
}

#[cfg(CONFIG_NET)]
fn ns_sock(ns: *const NsCommon) -> *mut bindings::sock {
    // SAFETY: The helper resolves the retained net namespace socket.
    unsafe { bindings::rust_helper_device_uevent_ns_sock(ns) }
}

#[cfg(CONFIG_NET)]
fn broadcast_untagged(env: *mut Env, action: *const c_char, devpath: *const c_char) -> c_int {
    // SAFETY: The helper delivers one retained uevent environment.
    unsafe { bindings::rust_helper_device_uevent_broadcast_untagged(env, action, devpath) }
}

#[cfg(CONFIG_NET)]
fn broadcast_tagged(
    sock: *mut bindings::sock,
    env: *mut Env,
    action: *const c_char,
    devpath: *const c_char,
) -> c_int {
    // SAFETY: The helper delivers one retained uevent to a namespace socket.
    unsafe { bindings::rust_helper_device_uevent_broadcast_tagged(sock, env, action, devpath) }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn helper_enabled() -> bool {
    // SAFETY: The helper reads the retained helper-path publication.
    unsafe { bindings::rust_helper_device_uevent_helper_enabled() }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn usermode_argv(env: *mut Env, subsystem: *const c_char) -> c_int {
    // SAFETY: The helper supplies the retained subsystem argument.
    unsafe { bindings::rust_helper_device_uevent_usermode_argv(env, subsystem) }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn usermode_run(env: *mut Env, consumed: *mut bool) -> c_int {
    // SAFETY: The helper transfers environment ownership only when set.
    unsafe { bindings::rust_helper_device_uevent_usermode_run(env, consumed) }
}

fn device_ktype() -> *const KObjType {
    // SAFETY: The helper returns the retained private device type identity.
    unsafe { bindings::rust_helper_device_uevent_ktype() }
}

fn to_device(kobj: *const KObject) -> *const Device {
    // SAFETY: A successful ktype check proved this is a live device kobject.
    unsafe { bindings::rust_helper_device_uevent_to_device(kobj) }
}

fn device_bus(dev: *const Device) -> *const Bus {
    // SAFETY: The helper reads one field from a live device.
    unsafe { bindings::rust_helper_device_uevent_bus(dev) }
}

fn device_class(dev: *const Device) -> *const Class {
    // SAFETY: The helper reads one field from a live device.
    unsafe { bindings::rust_helper_device_uevent_class(dev) }
}

fn device_type(dev: *const Device) -> *const DeviceType {
    // SAFETY: The helper reads one field from a live device.
    unsafe { bindings::rust_helper_device_uevent_type(dev) }
}

fn bus_name(bus: *const Bus) -> *const c_char {
    // SAFETY: The helper reads the retained name from a live bus.
    unsafe { bindings::rust_helper_device_uevent_bus_name(bus) }
}

fn class_name(class: *const Class) -> *const c_char {
    // SAFETY: The helper reads the retained name from a live class.
    unsafe { bindings::rust_helper_device_uevent_class_name(class) }
}

fn type_name(device_type: *const DeviceType) -> *const c_char {
    // SAFETY: The helper reads the retained name from a live device type.
    unsafe { bindings::rust_helper_device_uevent_type_name(device_type) }
}

fn get_devnode(
    dev: *const Device,
    mode: *mut bindings::umode_t,
    uid: *mut bindings::kuid_t,
    gid: *mut bindings::kgid_t,
    tmp: *mut *const c_char,
) -> *const c_char {
    // SAFETY: The helper initializes ownership through `tmp` and returns a
    // retained or allocated device-node name.
    unsafe { bindings::rust_helper_device_uevent_get_devnode(dev, mode, uid, gid, tmp) }
}

fn root_uid() -> bindings::kuid_t {
    // SAFETY: The helper returns the retained initial-user-namespace root UID.
    unsafe { bindings::rust_helper_device_uevent_root_uid() }
}

fn root_gid() -> bindings::kgid_t {
    // SAFETY: The helper returns the retained initial-user-namespace root GID.
    unsafe { bindings::rust_helper_device_uevent_root_gid() }
}

fn uid_eq_root(uid: bindings::kuid_t) -> bool {
    // SAFETY: The helper compares one valid kuid with root.
    unsafe { bindings::rust_helper_device_uevent_uid_eq_root(uid) }
}

fn gid_eq_root(gid: bindings::kgid_t) -> bool {
    // SAFETY: The helper compares one valid kgid with root.
    unsafe { bindings::rust_helper_device_uevent_gid_eq_root(gid) }
}

fn from_kuid(uid: bindings::kuid_t) -> bindings::uid_t {
    // SAFETY: The helper maps one valid kuid into the initial user namespace.
    unsafe { bindings::rust_helper_device_uevent_from_kuid(uid) }
}

fn from_kgid(gid: bindings::kgid_t) -> bindings::gid_t {
    // SAFETY: The helper maps one valid kgid into the initial user namespace.
    unsafe { bindings::rust_helper_device_uevent_from_kgid(gid) }
}

fn get_bus_subsys(bus: *const Bus) -> *mut SubsystemPrivate {
    // SAFETY: The helper takes one subsystem reference when the bus exists.
    unsafe { bindings::rust_helper_device_uevent_get_bus_subsys(bus) }
}

fn put_bus_subsys(sp: *mut SubsystemPrivate) {
    // SAFETY: The caller releases the reference returned by `get_bus_subsys`.
    unsafe { bindings::rust_helper_device_uevent_put_bus_subsys(sp) };
}

fn drivers_lock(sp: *mut SubsystemPrivate) {
    // SAFETY: The caller owns one live bus subsystem reference.
    unsafe { bindings::rust_helper_device_uevent_drivers_lock(sp) };
}

fn drivers_unlock(sp: *mut SubsystemPrivate) {
    // SAFETY: The caller acquired this exact subsystem's driver-list lock.
    unsafe { bindings::rust_helper_device_uevent_drivers_unlock(sp) };
}

fn read_driver(dev: *const Device) -> *mut DeviceDriver {
    // SAFETY: The caller holds the bus driver-list lock during the READ_ONCE.
    unsafe { bindings::rust_helper_device_uevent_read_driver(dev) }
}

fn driver_name(driver: *const DeviceDriver) -> *const c_char {
    // SAFETY: The helper reads the retained name under the bus driver lock.
    unsafe { bindings::rust_helper_device_uevent_driver_name(driver) }
}

fn has_bus_callback(dev: *const Device) -> bool {
    // SAFETY: The helper checks one callback pointer in a live device.
    unsafe { bindings::rust_helper_device_uevent_has_bus_callback(dev) }
}

fn call_bus_callback(dev: *const Device, env: *mut Env) -> c_int {
    // SAFETY: The presence check established a non-null bus callback.
    unsafe { bindings::rust_helper_device_uevent_call_bus(dev, env) }
}

fn has_class_callback(dev: *const Device) -> bool {
    // SAFETY: The helper checks one callback pointer in a live device.
    unsafe { bindings::rust_helper_device_uevent_has_class_callback(dev) }
}

fn call_class_callback(dev: *const Device, env: *mut Env) -> c_int {
    // SAFETY: The presence check established a non-null class callback.
    unsafe { bindings::rust_helper_device_uevent_call_class(dev, env) }
}

fn has_type_callback(dev: *const Device) -> bool {
    // SAFETY: The helper checks one callback pointer in a live device.
    unsafe { bindings::rust_helper_device_uevent_has_type_callback(dev) }
}

fn call_type_callback(dev: *const Device, env: *mut Env) -> c_int {
    // SAFETY: The presence check established a non-null type callback.
    unsafe { bindings::rust_helper_device_uevent_call_type(dev, env) }
}

fn of_uevent(dev: *const Device, env: *mut Env) {
    // SAFETY: The helper invokes the retained OF callback for this device.
    unsafe { bindings::rust_helper_device_uevent_of(dev, env) };
}

fn log_bus_error(dev: *const Device, error: c_int) {
    // SAFETY: The helper formats the retained device identity and return value.
    unsafe { bindings::rust_helper_device_uevent_log_bus_error(dev, error) };
}

fn log_class_error(dev: *const Device, error: c_int) {
    // SAFETY: The helper formats the retained device identity and return value.
    unsafe { bindings::rust_helper_device_uevent_log_class_error(dev, error) };
}

fn log_type_error(dev: *const Device, error: c_int) {
    // SAFETY: The helper formats the retained device identity and return value.
    unsafe { bindings::rust_helper_device_uevent_log_type_error(dev, error) };
}

fn action_string(action: Action) -> *const c_char {
    match action {
        ACTION_ADD => b"add\0".as_ptr().cast(),
        ACTION_REMOVE => b"remove\0".as_ptr().cast(),
        ACTION_CHANGE => b"change\0".as_ptr().cast(),
        ACTION_MOVE => b"move\0".as_ptr().cast(),
        ACTION_ONLINE => b"online\0".as_ptr().cast(),
        ACTION_OFFLINE => b"offline\0".as_ptr().cast(),
        ACTION_BIND => b"bind\0".as_ptr().cast(),
        ACTION_UNBIND => b"unbind\0".as_ptr().cast(),
        _ => core::ptr::null(),
    }
}

fn action_word(action: Action) -> Option<&'static [u8]> {
    match action {
        ACTION_ADD => Some(b"add"),
        ACTION_REMOVE => Some(b"remove"),
        ACTION_CHANGE => Some(b"change"),
        ACTION_MOVE => Some(b"move"),
        ACTION_ONLINE => Some(b"online"),
        ACTION_OFFLINE => Some(b"offline"),
        ACTION_BIND => Some(b"bind"),
        ACTION_UNBIND => Some(b"unbind"),
        _ => None,
    }
}

struct ParsedAction {
    action: Action,
    args: *const c_char,
}

unsafe fn action_type(buf: *const c_char, count: usize) -> Option<ParsedAction> {
    unsafe {
        let mut count = count;

        if count != 0 {
            if buf.is_null() {
                return None;
            }
            let last = *buf.cast::<u8>().add(count - 1);
            if last == b'\n' || last == 0 {
                count -= 1;
            }
        }
        if count == 0 {
            return None;
        }

        let bytes = buf.cast::<u8>();
        let mut count_first = count;
        let mut args = core::ptr::null();

        for index in 0..count {
            if *bytes.add(index) == b' ' {
                count_first = index;
                args = buf.add(index + 1);
                break;
            }
        }

        for action in [
            ACTION_ADD,
            ACTION_REMOVE,
            ACTION_CHANGE,
            ACTION_MOVE,
            ACTION_ONLINE,
            ACTION_OFFLINE,
            ACTION_BIND,
            ACTION_UNBIND,
        ] {
            let Some(word) = action_word(action) else {
                continue;
            };
            if word.len() != count_first {
                continue;
            }
            let mut matches = true;
            for index in 0..count_first {
                if *bytes.add(index) != word[index] {
                    matches = false;
                    break;
                }
            }
            if matches {
                return Some(ParsedAction { action, args });
            }
        }

        None
    }
}

unsafe fn action_arg_word_end(
    buf: *const c_char,
    buf_end: *const c_char,
    delimiter: u8,
) -> *const c_char {
    unsafe {
        let mut next = buf;

        while next <= buf_end {
            let byte = *next.cast::<u8>();
            if byte == delimiter {
                break;
            }
            if !byte.is_ascii_alphanumeric() {
                return core::ptr::null();
            }
            next = next.add(1);
        }

        if next == buf {
            core::ptr::null()
        } else {
            next
        }
    }
}

unsafe fn action_args(
    kobj: *const KObject,
    buf: *const c_char,
    mut count: usize,
) -> Result<*mut Env, c_int> {
    unsafe {
        if count != 0 {
            if buf.is_null() {
                return Err(EINVAL);
            }
            let last = *buf.cast::<u8>().add(count - 1);
            if last == b'\n' || last == 0 {
                count -= 1;
            }
        }
        if count == 0 {
            return Err(EINVAL);
        }

        if check_stage(Stage::SynthEnvAlloc, kobj) {
            return Err(EIO);
        }
        let env = env_alloc();
        if env.is_null() {
            return Err(ENOMEM);
        }

        if count < bindings::UUID_STRING_LEN as usize || !bindings::uuid_is_valid(buf) {
            memory_free(env.cast());
            return Err(EINVAL);
        }
        if check_stage(Stage::SynthUuidVar, kobj) {
            memory_free(env.cast());
            return Err(EIO);
        }
        let ret = add_synth_uuid(env, buf);
        if ret != 0 {
            memory_free(env.cast());
            return Err(ret);
        }

        let mut next = buf.add(bindings::UUID_STRING_LEN as usize);
        let buf_end = buf.add(count - 1);

        while next <= buf_end {
            if *next.cast::<u8>() != b' ' {
                memory_free(env.cast());
                return Err(EINVAL);
            }

            let key = next.add(1);
            if key > buf_end {
                memory_free(env.cast());
                return Err(EINVAL);
            }

            let mut value_start = key;
            next = action_arg_word_end(value_start, buf_end, b'=');
            if next.is_null() || next > buf_end || *next.cast::<u8>() != b'=' {
                memory_free(env.cast());
                return Err(EINVAL);
            }
            let key_len = next.offset_from(value_start) as usize;

            next = next.add(1);
            if next > buf_end {
                memory_free(env.cast());
                return Err(EINVAL);
            }

            value_start = next;
            next = action_arg_word_end(value_start, buf_end, b' ');
            if next.is_null() {
                memory_free(env.cast());
                return Err(EINVAL);
            }
            let value_len = next.offset_from(value_start) as usize;

            if check_stage(Stage::SynthArgVar, kobj) {
                memory_free(env.cast());
                return Err(EIO);
            }
            let ret = add_synth_arg(env, key, key_len, value_start, value_len);
            if ret != 0 {
                memory_free(env.cast());
                return Err(ret);
            }
        }

        Ok(env)
    }
}

unsafe fn zap_modalias_env(env: *mut Env) {
    const PREFIX: &[u8] = b"MODALIAS=\0";

    if env.is_null() {
        return;
    }

    unsafe {
        let mut index = 0;
        while index < (*env).envp_idx {
            let entry = *(*env).envp.get_unchecked(index as usize);
            if entry.is_null()
                || bindings::strncmp(entry, PREFIX.as_ptr().cast(), PREFIX.len() - 1) != 0
            {
                index += 1;
                continue;
            }

            let len = bindings::strlen(entry) + 1;
            let current_count = (*env).envp_idx;
            if index != current_count - 1 {
                let first = *(*env).envp.get_unchecked(0);
                let next_entry = *(*env).envp.get_unchecked((index + 1) as usize);
                let bytes = (*env).buflen as usize - (next_entry as usize - first as usize);
                bindings::memmove(entry.cast(), next_entry.cast(), bytes);

                let mut current = index;
                while current < current_count - 1 {
                    let next_pointer = *(*env).envp.get_unchecked((current + 1) as usize);
                    *(*env).envp.get_unchecked_mut(current as usize) = next_pointer.sub(len).cast();
                    current += 1;
                }
            }

            (*env).envp_idx -= 1;
            (*env).buflen -= len as c_int;
        }
    }
}

fn net_broadcast(
    kobj: *const KObject,
    env: *mut Env,
    action: *const c_char,
    devpath: *const c_char,
) -> c_int {
    #[cfg(CONFIG_NET)]
    {
        let mut ops = ns_ops(kobj);
        if ops.is_null() {
            let kset = kobj_kset(kobj);
            let parent = if kset.is_null() {
                core::ptr::null_mut()
            } else {
                kset_parent(kset)
            };
            if !parent.is_null() {
                ops = ns_ops(parent);
            }
        }

        let mut ns = core::ptr::null();
        if !ops.is_null()
            && ns_has_netlink(ops)
            && ns_ops_type(ops) == bindings::kobj_ns_type_KOBJ_NS_TYPE_NET
        {
            ns = kobject_namespace(kobj);
        }

        if ns.is_null() {
            record(Stage::NetBroadcastUntagged, kobj);
            broadcast_untagged(env, action, devpath)
        } else {
            let sock = ns_sock(ns);
            if sock.is_null() {
                record(Stage::NetBroadcastUntagged, kobj);
                broadcast_untagged(env, action, devpath)
            } else {
                record(Stage::NetBroadcastTagged, kobj);
                broadcast_tagged(sock, env, action, devpath)
            }
        }
    }
    #[cfg(not(CONFIG_NET))]
    {
        let _ = (kobj, env, action, devpath);
        0
    }
}

#[cfg(CONFIG_UEVENT_HELPER)]
fn usermode_filtered(kobj: *const KObject) -> bool {
    let ops = ns_ops(kobj);
    if ops.is_null() {
        return false;
    }

    let ns = kobject_namespace(kobj);
    // SAFETY: The helper invokes the retained initial-namespace callback.
    let init_ns = unsafe { bindings::rust_helper_device_uevent_ns_initial(ops) };
    ns != init_ns
}

fn device_driver_uevent(dev: *const Device, env: *mut Env) {
    let bus = device_bus(dev);
    if bus.is_null() {
        return;
    }

    let sp = get_bus_subsys(bus);
    if sp.is_null() {
        return;
    }

    drivers_lock(sp);
    let driver = read_driver(dev);
    if !driver.is_null() {
        let name = driver_name(driver);
        if !name.is_null() {
            let _ = add_driver(env, name);
        }
    }
    drivers_unlock(sp);
    put_bus_subsys(sp);
}

unsafe fn dev_uevent_internal(kobj: *const KObject, env: *mut Env) -> c_int {
    let dev = to_device(kobj);
    let mut retval = 0;

    let major = unsafe { bindings::rust_helper_device_uevent_major(dev) };
    if major != 0 {
        let minor = unsafe { bindings::rust_helper_device_uevent_minor(dev) };
        let _ = add_major(env, major);
        let _ = add_minor(env, minor);

        let mut mode = 0;
        let mut uid = root_uid();
        let mut gid = root_gid();
        let mut tmp = core::ptr::null();
        let name = get_devnode(dev, &mut mode, &mut uid, &mut gid, &mut tmp);
        if !name.is_null() {
            let _ = add_devname(env, name);
            if mode != 0 {
                let _ = add_devmode(env, (mode & 0o777) as c_uint);
            }
            if !uid_eq_root(uid) {
                let _ = add_devuid(env, from_kuid(uid));
            }
            if !gid_eq_root(gid) {
                let _ = add_devgid(env, from_kgid(gid));
            }
            memory_free(tmp.cast());
        }
    }

    let device_type = device_type(dev);
    if !device_type.is_null() {
        let name = type_name(device_type);
        if !name.is_null() {
            let _ = add_devtype(env, name);
        }
    }

    device_driver_uevent(dev, env);
    of_uevent(dev, env);

    if has_bus_callback(dev) {
        retval = call_bus_callback(dev, env);
        if retval != 0 {
            log_bus_error(dev, retval);
        }
    }

    if has_class_callback(dev) {
        retval = call_class_callback(dev, env);
        if retval != 0 {
            log_class_error(dev, retval);
        }
    }

    if has_type_callback(dev) {
        retval = call_type_callback(dev, env);
        if retval != 0 {
            log_type_error(dev, retval);
        }
    }

    retval
}

unsafe fn event_env_inner(
    kobj: *mut KObject,
    action: Action,
    envp_ext: *mut *mut c_char,
    devpath_out: *mut *mut c_char,
    env_out: *mut *mut Env,
) -> c_int {
    unsafe {
        let action_string = action_string(action);
        if action_string.is_null() {
            return EINVAL;
        }

        /*
         * Mark "remove" event done regardless of result, for some subsystems
         * do not want to re-trigger "remove" event via automatic cleanup.
         */
        if action == ACTION_REMOVE {
            bindings::kobject::set_state_remove_uevent_sent_raw(kobj, 1);
        }

        let mut top_kobj = kobj;
        let kset;
        loop {
            let found = kobj_kset(top_kobj);
            if !found.is_null() {
                kset = found;
                break;
            }

            let parent = kobj_parent(top_kobj);
            if parent.is_null() {
                log_no_kset(kobj);
                return EINVAL;
            }
            top_kobj = parent;
        }

        let uevent_ops = kset_ops(kset);

        if bindings::kobject::uevent_suppress_raw(kobj) != 0 {
            log_suppressed(kobj);
            return 0;
        }

        if has_filter(uevent_ops) && call_filter(uevent_ops, kobj) == 0 {
            log_filtered(kobj);
            return 0;
        }

        let subsystem = if has_name(uevent_ops) {
            call_name(uevent_ops, kobj)
        } else {
            kset_name(kset)
        };
        if subsystem.is_null() {
            log_unset_subsystem(kobj);
            return 0;
        }

        if check_stage(Stage::EnvAlloc, kobj) {
            return EIO;
        }
        let env = env_alloc();
        if env.is_null() {
            return ENOMEM;
        }
        *env_out = env;

        if check_stage(Stage::PathAlloc, kobj) {
            return EIO;
        }
        let devpath = get_path(kobj);
        if devpath.is_null() {
            return ENOENT;
        }
        *devpath_out = devpath;

        if check_stage(Stage::ActionVar, kobj) {
            return EIO;
        }
        let retval = add_action(env, action_string);
        if retval != 0 {
            return retval;
        }

        if check_stage(Stage::DevpathVar, kobj) {
            return EIO;
        }
        let retval = add_devpath(env, devpath);
        if retval != 0 {
            return retval;
        }

        if check_stage(Stage::SubsystemVar, kobj) {
            return EIO;
        }
        let retval = add_subsystem(env, subsystem);
        if retval != 0 {
            return retval;
        }

        if !envp_ext.is_null() {
            if check_stage(Stage::CallerVar, kobj) {
                return EIO;
            }
            let mut index = 0;
            while *envp_ext.add(index) != core::ptr::null_mut() {
                let retval = add_caller(env, *envp_ext.add(index));
                if retval != 0 {
                    return retval;
                }
                index += 1;
            }
        }

        if has_uevent(uevent_ops) {
            if check_stage(Stage::KsetEvent, kobj) {
                return EIO;
            }
            let retval = call_uevent(uevent_ops, kobj, env);
            if retval != 0 {
                log_event_error(kobj, retval);
                return retval;
            }
        }

        if action == ACTION_ADD {
            if check_stage(Stage::AddFlag, kobj) {
                return EIO;
            }
            bindings::kobject::set_state_add_uevent_sent_raw(kobj, 1);
        } else if action == ACTION_UNBIND {
            if check_stage(Stage::UnbindZap, kobj) {
                return EIO;
            }
            zap_modalias_env(env);
        }

        if check_stage(Stage::Sequence, kobj) {
            return EIO;
        }
        let seqnum = seqnum_next();
        let retval = add_seqnum(env, seqnum);
        if retval != 0 {
            return retval;
        }

        if check_stage(Stage::NetBroadcast, kobj) {
            return EIO;
        }
        let retval = net_broadcast(kobj, env, action_string, devpath);

        #[cfg(CONFIG_UEVENT_HELPER)]
        if helper_enabled() && !usermode_filtered(kobj) {
            let ret = add_home(env);
            if ret != 0 {
                return ret;
            }
            let ret = add_path(env);
            if ret != 0 {
                return ret;
            }
            let ret = usermode_argv(env, subsystem);
            if ret != 0 {
                return ret;
            }

            let mut consumed = false;
            let helper_retval = usermode_run(env, &mut consumed);
            if consumed {
                *env_out = core::ptr::null_mut();
            }
            return helper_retval;
        }

        retval
    }
}

fn event_env(kobj: *mut KObject, action: Action, envp_ext: *mut *mut c_char) -> c_int {
    let mut devpath = core::ptr::null_mut();
    let mut env = core::ptr::null_mut();

    // SAFETY: The caller supplies the retained kobject and optional variable
    // array for the duration of one event publication.
    let retval = unsafe { event_env_inner(kobj, action, envp_ext, &mut devpath, &mut env) };

    memory_free(devpath.cast());
    memory_free(env.cast());
    retval
}

/// Publishes one kobject uevent with an optional caller environment.
///
/// # Safety
///
/// `kobj` must remain live for the call. Each entry in `envp_ext`, when
/// non-null, must be a live NUL-terminated string until the call returns.
#[export]
unsafe extern "C" fn kobject_uevent_env(
    kobj: *mut KObject,
    action: Action,
    envp_ext: *mut *mut c_char,
) -> c_int {
    event_env(kobj, action, envp_ext)
}

/// Publishes one kobject uevent without caller variables.
///
/// # Safety
///
/// `kobj` must remain live for the call.
#[export]
unsafe extern "C" fn kobject_uevent(kobj: *mut KObject, action: Action) -> c_int {
    event_env(kobj, action, core::ptr::null_mut())
}

/// Parses and publishes one synthetic kobject uevent.
///
/// # Safety
///
/// `kobj` must remain live for the call. `buf` must point to `count` readable
/// bytes when `count` is nonzero.
#[export]
unsafe extern "C" fn kobject_synth_uevent(
    kobj: *mut KObject,
    buf: *const c_char,
    count: usize,
) -> c_int {
    unsafe {
        let result;
        let mut no_uuid: [*mut c_char; 2] = [
            b"SYNTH_UUID=0\0".as_ptr().cast_mut().cast(),
            core::ptr::null_mut(),
        ];

        let Some(parsed) = action_type(buf, count) else {
            result = EINVAL;
            return synth_failure(
                kobj,
                result,
                b"unknown uevent action string\0".as_ptr().cast(),
            );
        };

        if parsed.args.is_null() {
            result = event_env(kobj, parsed.action, no_uuid.as_mut_ptr());
            return synth_failure(kobj, result, core::ptr::null());
        }

        let offset = parsed.args.offset_from(buf) as usize;
        let remaining = count - offset;
        let message = match action_args(kobj, parsed.args, remaining) {
            Ok(env) => {
                if check_stage(Stage::SynthDispatch, kobj) {
                    result = EIO;
                    memory_free(env.cast());
                    return synth_failure(kobj, result, core::ptr::null());
                }
                result = event_env(kobj, parsed.action, (*env).envp.as_mut_ptr());
                memory_free(env.cast());
                core::ptr::null()
            }
            Err(EINVAL) => {
                result = EINVAL;
                b"incorrect uevent action arguments\0".as_ptr().cast()
            }
            Err(error) => {
                result = error;
                core::ptr::null()
            }
        };

        synth_failure(kobj, result, message)
    }
}

fn synth_failure(kobj: *mut KObject, result: c_int, message: *const c_char) -> c_int {
    if result != 0 {
        let devpath = get_path(kobj);
        log_synth_error(devpath, message);
        memory_free(devpath.cast());
    }
    result
}

/// Filters one kobject using the native device uevent policy.
///
/// # Safety
///
/// `kobj` must remain live for the call.
#[export]
unsafe extern "C" fn dev_uevent_filter(kobj: *const KObject) -> c_int {
    if kobj_ktype(kobj) != device_ktype() {
        return 0;
    }

    let dev = to_device(kobj);
    if !device_bus(dev).is_null() || !device_class(dev).is_null() {
        return 1;
    }
    0
}

/// Selects the subsystem name for one device uevent.
///
/// # Safety
///
/// `kobj` must refer to a live device kobject.
#[export]
unsafe extern "C" fn dev_uevent_name(kobj: *const KObject) -> *const c_char {
    let dev = to_device(kobj);
    let bus = device_bus(dev);
    if !bus.is_null() {
        return bus_name(bus);
    }

    let class = device_class(dev);
    if !class.is_null() {
        return class_name(class);
    }
    core::ptr::null()
}

/// Adds device-specific fields to one uevent environment.
///
/// # Safety
///
/// `kobj` must refer to a live device kobject and `env` must remain live.
#[export]
unsafe extern "C" fn dev_uevent(kobj: *const KObject, env: *mut Env) -> c_int {
    unsafe { dev_uevent_internal(kobj, env) }
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
fn failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
fn trace_count() -> u32 {
    TRACE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
fn trace_at(index: u32) -> u32 {
    if (index as usize) < TRACE_LIMIT {
        TRACE[index as usize].load(Ordering::Relaxed)
    } else {
        u32::MAX
    }
}

#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
fn stage_count(stage: u32) -> u32 {
    if (stage as usize) < STAGE_COUNT {
        STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
    } else {
        0
    }
}

/// Resets focused uevent state observations.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_reset() {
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

/// Restricts capture to one test kobject.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_scope(kobj: *const KObject) {
    SCOPE.store(kobj as usize, Ordering::Release);
}

/// Enables or disables focused uevent trace capture.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

/// Returns one observed production-stage count.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_count(stage: c_uint) -> c_uint {
    stage_count(stage)
}

/// Returns the number of injected failures consumed by the native state.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_failure_count() -> c_uint {
    failure_count()
}

/// Selects the next production stage that fails.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the number of captured production-stage trace entries.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_trace_count() -> c_uint {
    trace_count()
}

/// Returns one captured production-stage trace entry.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_device_uevent_state_test_trace_at(index: c_uint) -> c_uint {
    trace_at(index)
}

/// Applies the native modalias-removal transaction to one test environment.
#[cfg(CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_device_uevent_state_test_zap_modalias_env(env: *mut Env) {
    unsafe { zap_modalias_env(env) }
}
