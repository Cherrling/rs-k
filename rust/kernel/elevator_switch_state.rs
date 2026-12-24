// SPDX-License-Identifier: GPL-2.0-only

//! Native elevator registration, selection, switch, and rollback state.
//!
//! Rust owns elevator registry lookup, object initialization, sysfs selection,
//! scheduler switch publication, module-reference handoff, resource release,
//! rollback, and final object release. C retains shared layouts and narrow
//! registry, lock, bit, kobject, sysfs, allocator, cache, and diagnostic
//! primitives.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint};
use crate::str::CStrExt as _;
use core::ptr::{addr_of_mut, null_mut};
use macros::export;

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

type Attribute = bindings::attribute;
type ChangeCtx = bindings::elv_change_ctx;
type Elevator = bindings::elevator_queue;
type ElevatorEntry = bindings::elv_fs_entry;
type ElevatorResources = bindings::elevator_resources;
type ElevatorType = bindings::elevator_type;
type Gendisk = bindings::gendisk;
type Kobject = bindings::kobject;
type ListHead = bindings::list_head;
type Queue = bindings::request_queue;
type Set = bindings::blk_mq_tag_set;

const EIO: c_int = -(bindings::EIO as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);

const ELV_NAME_MAX: usize = bindings::ELV_NAME_MAX as usize;
const REGISTERED: c_uint = bindings::ELEVATOR_FLAG_REGISTERED as c_uint;
const DYING: c_uint = bindings::ELEVATOR_FLAG_DYING as c_uint;

const QUEUE_FLAG_DYING: c_uint = bindings::QUEUE_FLAG_DYING as c_uint;
const QUEUE_FLAG_REGISTERED: c_uint = bindings::QUEUE_FLAG_REGISTERED as c_uint;
const QUEUE_FLAG_SQ_SCHED: c_uint = bindings::QUEUE_FLAG_SQ_SCHED as c_uint;
const QUEUE_FLAG_NO_ELV_SWITCH: c_uint = bindings::QUEUE_FLAG_NO_ELV_SWITCH as c_uint;

const NO_SCHED_BY_DEFAULT: c_uint = bindings::BLK_MQ_F_NO_SCHED_BY_DEFAULT as c_uint;
const SHARED_TAGS: c_uint = bindings::BLK_MQ_F_TAG_HCTX_SHARED as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    QueueAlloc = 0,
    RegistryAdd = 1,
    RegistryDel = 2,
    IcqCache = 3,
    RcuBarrier = 4,
    CacheDestroy = 5,
    KobjectAdd = 6,
    SysfsAttr = 7,
    RegisterDebugfs = 8,
    RegisterUevent = 9,
    UnregisterUevent = 10,
    UnregisterKobject = 11,
    UnregisterDebugfs = 12,
    IocClear = 13,
    QueueFreeze = 14,
    QueueUnfreeze = 15,
    CancelWork = 16,
    QueueQuiesce = 17,
    QueueUnquiesce = 18,
    ResourceAlloc = 19,
    ResourceFree = 20,
    InitSched = 21,
    TraceSwitch = 22,
    ChangeDone = 23,
    OldResourceFree = 24,
    NewRegister = 25,
    ExitResourceFree = 26,
    UpdateSwitch = 27,
    UpdateUnfreeze = 28,
    UpdateDone = 29,
    UpdateResourceFree = 30,
    StoreTrylock = 31,
    ModuleRequest = 32,
    AttrShow = 33,
    AttrStore = 34,
    ElevatorExit = 35,
    QueueFree = 36,
    WarnOnce = 37,
    Warn = 38,
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 39;
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static FORCED_RESULTS: [AtomicI32; STAGE_COUNT] = [const { AtomicI32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static FORCED_ACTIVE: [AtomicBool; STAGE_COUNT] = [const { AtomicBool::new(false) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(not(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST))]
#[inline]
fn stage_action(_stage: Stage) -> Option<c_int> {
    None
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
#[inline]
fn stage_action(stage: Stage) -> Option<c_int> {
    if FORCED_ACTIVE[stage as usize].swap(false, Ordering::AcqRel) {
        return Some(FORCED_RESULTS[stage as usize].load(Ordering::Relaxed));
    }
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return Some(EIO);
    }
    None
}

#[inline]
fn check_stage(stage: Stage) -> Option<c_int> {
    #[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
    record(stage);
    stage_action(stage)
}

#[inline]
fn registry_head() -> *mut ListHead {
    // SAFETY: The helper returns the live global elevator registry head.
    unsafe { bindings::rust_helper_elevator_switch_registry_head() }
}

#[inline]
fn registry_lock() {
    // SAFETY: The helper acquires the retained global registry lock.
    unsafe { bindings::rust_helper_elevator_switch_registry_lock() };
}

#[inline]
fn registry_unlock() {
    // SAFETY: The caller holds the retained global registry lock.
    unsafe { bindings::rust_helper_elevator_switch_registry_unlock() };
}

#[inline]
fn registry_add(type_: *mut ElevatorType) {
    // SAFETY: The caller holds the registry lock and supplies a live type.
    unsafe {
        bindings::rust_helper_elevator_switch_registry_add_tail(type_);
    }
}

#[inline]
fn registry_del(type_: *mut ElevatorType) {
    // SAFETY: The caller holds the registry lock and supplies a linked type.
    unsafe {
        bindings::rust_helper_elevator_switch_registry_del_init(type_);
    }
}

#[inline]
fn type_from_list(node: *const ListHead) -> *mut ElevatorType {
    // SAFETY: The caller supplies a registry node owned by an elevator type.
    unsafe { bindings::rust_helper_elevator_switch_type_from_list(node) }
}

#[inline]
fn type_tryget(type_: *mut ElevatorType) -> bool {
    // SAFETY: The caller supplies a live registered elevator type.
    unsafe { bindings::rust_helper_elevator_switch_type_tryget(type_) }
}

#[inline]
fn type_get(type_: *mut ElevatorType) {
    // SAFETY: The caller supplies a live elevator type owner.
    unsafe { bindings::rust_helper_elevator_switch_type_get(type_) };
}

#[inline]
fn type_put(type_: *mut ElevatorType) {
    // SAFETY: The caller transfers a reference to a live elevator type.
    unsafe { bindings::rust_helper_elevator_switch_type_put(type_) };
}

#[inline]
fn alloc_queue(queue: *mut Queue) -> *mut Elevator {
    // SAFETY: The caller supplies a live queue whose NUMA node is initialized.
    unsafe { bindings::rust_helper_elevator_switch_alloc_queue(queue) }
}

#[inline]
fn ktype() -> *const bindings::kobj_type {
    // SAFETY: The helper returns the retained static elevator kobject type.
    unsafe { bindings::rust_helper_elevator_switch_ktype() }
}

#[inline]
fn init_sysfs_lock(elevator: *mut Elevator) {
    // SAFETY: The caller supplies newly allocated elevator storage.
    unsafe {
        bindings::rust_helper_elevator_switch_sysfs_lock_init(elevator);
    }
}

#[inline]
fn init_hash(elevator: *mut Elevator) {
    // SAFETY: The caller supplies newly allocated elevator storage.
    unsafe { bindings::rust_helper_elevator_switch_hash_init(elevator) };
}

#[inline]
fn queue_from_kobj(kobj: *mut Kobject) -> *mut Elevator {
    // SAFETY: The caller supplies the embedded kobject of an elevator.
    unsafe { bindings::rust_helper_elevator_switch_queue_from_kobj(kobj) }
}

#[inline]
fn entry_from_attribute(attribute: *const Attribute) -> *const ElevatorEntry {
    // SAFETY: The caller supplies the embedded attribute of a sysfs entry.
    unsafe { bindings::rust_helper_elevator_switch_entry_from_attribute(attribute) }
}

#[inline]
fn free_queue(elevator: *mut Elevator) {
    // SAFETY: The caller supplies an unreferenced elevator allocation.
    unsafe { bindings::rust_helper_elevator_switch_free_queue(elevator) };
}

#[inline]
fn test_flag(elevator: *mut Elevator, flag: c_uint) -> bool {
    // SAFETY: The caller supplies a live elevator and flag.
    unsafe { bindings::rust_helper_elevator_switch_test_flag(elevator, flag) }
}

#[inline]
fn test_and_clear_flag(elevator: *mut Elevator, flag: c_uint) -> bool {
    // SAFETY: The caller supplies a live elevator and flag.
    unsafe { bindings::rust_helper_elevator_switch_test_and_clear_flag(elevator, flag) }
}

#[inline]
fn set_flag(elevator: *mut Elevator, flag: c_uint) {
    // SAFETY: The caller supplies a live elevator and flag.
    unsafe {
        bindings::rust_helper_elevator_switch_set_flag(elevator, flag);
    }
}

#[inline]
fn ioc_clear_queue(queue: *mut Queue) {
    // SAFETY: The caller supplies a live request queue.
    unsafe {
        bindings::rust_helper_elevator_switch_ioc_clear_queue(queue);
    }
}

#[inline]
fn assert_queue_lock(queue: *mut Queue) {
    // SAFETY: The caller supplies a live request queue.
    unsafe {
        bindings::rust_helper_elevator_switch_assert_queue_lock(queue);
    }
}

#[inline]
fn assert_update_lock(set: *mut Set) {
    // SAFETY: The caller supplies a live tag set.
    unsafe {
        bindings::rust_helper_elevator_switch_assert_update_lock(set);
    }
}

#[inline]
fn warn_once(condition: bool) -> bool {
    if check_stage(Stage::WarnOnce).is_some() {
        return condition;
    }
    // SAFETY: The helper emits the retained conditional diagnostic.
    unsafe { bindings::rust_helper_elevator_switch_warn_once(condition) }
}

#[inline]
fn warn(condition: bool) -> bool {
    if check_stage(Stage::Warn).is_some() {
        return condition;
    }
    // SAFETY: The helper emits the retained conditional diagnostic.
    unsafe { bindings::rust_helper_elevator_switch_warn(condition) }
}

#[inline]
fn freeze_queue(queue: *mut Queue) -> c_uint {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_elevator_switch_freeze_queue(queue) }
}

#[inline]
fn unfreeze_queue(queue: *mut Queue, memflags: c_uint) {
    // SAFETY: The caller supplies the flags returned by `freeze_queue`.
    unsafe {
        bindings::rust_helper_elevator_switch_unfreeze_queue(queue, memflags);
    }
}

#[inline]
fn unfreeze_queue_nomemrestore(queue: *mut Queue) {
    // SAFETY: The caller supplies the frozen queue being restored.
    unsafe {
        bindings::rust_helper_elevator_switch_unfreeze_queue_nomemrestore(queue);
    }
}

#[inline]
fn queue_flag(queue: *mut Queue, flag: c_uint) -> bool {
    // SAFETY: The caller supplies a live queue and queue flag.
    unsafe { bindings::rust_helper_elevator_switch_queue_flag(queue, flag) }
}

#[inline]
fn icq_size() -> usize {
    // SAFETY: The helper reports the retained shared layout size.
    unsafe { bindings::rust_helper_elevator_switch_icq_size() }
}

#[inline]
fn icq_align() -> usize {
    // SAFETY: The helper reports the retained shared layout alignment.
    unsafe { bindings::rust_helper_elevator_switch_icq_align() }
}

#[inline]
fn format_icq_cache_name(type_: *mut ElevatorType) {
    // SAFETY: The caller supplies a live type with readable name.
    unsafe {
        bindings::rust_helper_elevator_switch_format_icq_cache_name(type_);
    }
}

#[inline]
fn create_icq_cache(type_: *mut ElevatorType) -> *mut bindings::kmem_cache {
    // SAFETY: The caller supplies a live type with requested cache state.
    unsafe { bindings::rust_helper_elevator_switch_create_icq_cache(type_) }
}

#[inline]
fn print_registered(type_: *const ElevatorType) {
    // SAFETY: The caller supplies a live registered type.
    unsafe {
        bindings::rust_helper_elevator_switch_print_registered(type_);
    }
}

#[inline]
fn add_kobject(queue: *mut Queue, elevator: *mut Elevator) -> c_int {
    // SAFETY: The caller supplies live queue, disk, and elevator layout.
    unsafe { bindings::rust_helper_elevator_switch_add_kobject(queue, elevator) }
}

#[inline]
fn create_elevator_attr(elevator: *mut Elevator, entry: *const ElevatorEntry) -> c_int {
    // SAFETY: The caller supplies live kobject and elevator attribute state.
    unsafe { bindings::rust_helper_elevator_switch_create_elevator_attr(elevator, entry) }
}

#[inline]
fn request_module(name: *const c_char) {
    // SAFETY: The caller supplies a valid NUL-terminated scheduler name.
    unsafe {
        bindings::rust_helper_elevator_switch_request_module(name);
    }
}

#[inline]
fn copy_and_strip_name(page: *const c_char, name: *mut c_char) -> *const c_char {
    // SAFETY: The caller supplies a writable name buffer and sysfs page.
    unsafe { bindings::rust_helper_elevator_switch_copy_and_strip_name(page, name) }
}

#[inline]
fn trace_switch(queue: *mut Queue, name: *const c_char) {
    // SAFETY: The caller supplies a live queue and valid scheduler name.
    unsafe {
        bindings::rust_helper_elevator_switch_trace_switch(queue, name);
    }
}

#[inline]
fn warn_switch(name: *const c_char) {
    // SAFETY: The caller supplies a valid registered scheduler name.
    unsafe { bindings::rust_helper_elevator_switch_warn_switch(name) };
}

#[inline]
fn warn_default(name: *const c_char, error: c_int) {
    // SAFETY: The caller supplies a valid scheduler name and result.
    unsafe {
        bindings::rust_helper_elevator_switch_warn_default(name, error);
    }
}

#[inline]
fn warn_none(error: c_int) {
    // SAFETY: The helper reports the retained set-none failure diagnostic.
    unsafe {
        bindings::rust_helper_elevator_switch_warn_none(error);
    }
}

#[inline]
fn format_none(page: *mut c_char, current: bool) -> c_int {
    // SAFETY: The caller supplies a writable sysfs output buffer.
    unsafe { bindings::rust_helper_elevator_switch_format_none(page, current) }
}

#[inline]
fn format_type(page: *mut c_char, name: *const c_char, current: bool) -> c_int {
    // SAFETY: The caller supplies writable output and a valid scheduler name.
    unsafe { bindings::rust_helper_elevator_switch_format_type(page, name, current) }
}

#[inline]
fn format_newline(page: *mut c_char) -> c_int {
    // SAFETY: The caller supplies writable sysfs output storage.
    unsafe { bindings::rust_helper_elevator_switch_format_newline(page) }
}

#[inline]
/// Compares two valid scheduler names for equality.
///
/// # Safety
///
/// `left` and `right` must point to valid NUL-terminated strings.
unsafe fn names_equal(left: *const c_char, right: *const c_char) -> bool {
    // SAFETY: Both names are valid NUL-terminated scheduler names.
    unsafe { bindings::strcmp(left, right) == 0 }
}

#[inline]
/// Tests whether a valid scheduler name has the retained `none` prefix.
///
/// # Safety
///
/// `name` must point to a valid NUL-terminated string.
unsafe fn none_prefix(name: *const c_char) -> bool {
    // SAFETY: The caller supplies a valid NUL-terminated scheduler name.
    unsafe { bindings::strncmp(name, c"none".as_char_ptr(), 4) == 0 }
}

/// Tests a live elevator type's canonical and alias names.
///
/// # Safety
///
/// `type_` and `name` must point to valid NUL-terminated strings.
#[inline]
unsafe fn elevator_match(type_: *const ElevatorType, name: *const c_char) -> bool {
    // SAFETY: The caller guarantees valid type and name pointers.
    if unsafe { names_equal((*type_).elevator_name, name) } {
        return true;
    }
    // SAFETY: The caller guarantees valid type and name pointers.
    let alias = unsafe { (*type_).elevator_alias };
    if alias.is_null() {
        return false;
    }
    // SAFETY: A non-null alias is a valid NUL-terminated scheduler name.
    unsafe { names_equal(alias, name) }
}

/// Looks up an elevator type while the caller holds the registry lock.
///
/// # Safety
///
/// The registry lock must be held and `name` must be valid.
unsafe fn find_type_locked(name: *const c_char) -> *mut ElevatorType {
    let head = registry_head();
    // SAFETY: The registry head and links remain live under its lock.
    let mut node = unsafe { (*head).next };
    while node != head {
        let type_ = type_from_list(node);
        // SAFETY: The caller guarantees a valid name.
        if unsafe { elevator_match(type_, name) } {
            return type_;
        }
        // SAFETY: The node belongs to the live registry list.
        node = unsafe { (*node).next };
    }
    null_mut()
}

/// Looks up an elevator type and acquires a module reference.
///
/// # Safety
///
/// `name` must point to a valid NUL-terminated scheduler name.
unsafe fn find_type_get(name: *const c_char) -> *mut ElevatorType {
    registry_lock();
    // SAFETY: The caller guarantees a valid name under the registry lock.
    let mut type_ = unsafe { find_type_locked(name) };
    if !type_.is_null() && !type_tryget(type_) {
        type_ = null_mut();
    }
    registry_unlock();
    type_
}

/// Initializes the retained elevator kobject, lock, hash, and resource fields.
///
/// # Safety
///
/// All arguments must point to live elevator state and prepared resources.
unsafe fn alloc_elevator(
    queue: *mut Queue,
    type_: *mut ElevatorType,
    resources: *mut ElevatorResources,
) -> *mut Elevator {
    if check_stage(Stage::QueueAlloc).is_some() {
        return null_mut();
    }
    let elevator = alloc_queue(queue);
    if elevator.is_null() {
        return null_mut();
    }

    type_get(type_);
    // SAFETY: The newly allocated elevator accepts its type pointer.
    unsafe {
        (*elevator).type_ = type_;
    }
    // SAFETY: The kobject storage is zeroed and owned by this elevator.
    unsafe {
        bindings::kobject_init(addr_of_mut!((*elevator).kobj), ktype());
    }
    init_sysfs_lock(elevator);
    init_hash(elevator);
    // SAFETY: The caller transfers live resource pointers to the elevator.
    unsafe {
        (*elevator).et = (*resources).et;
        (*elevator).elevator_data = (*resources).data;
    }
    elevator
}

/// Releases one elevator object after its final kobject reference.
///
/// # Safety
///
/// `kobj` must point to the embedded kobject of a live elevator.
#[export]
unsafe extern "C" fn rust_elevator_release(kobj: *mut Kobject) {
    let elevator = queue_from_kobj(kobj);
    // SAFETY: The live elevator owns one type reference until release.
    type_put(unsafe { (*elevator).type_ });
    record(Stage::QueueFree);
    free_queue(elevator);
}

/// Implements the elevator sysfs show callback.
///
/// # Safety
///
/// `kobj`, `attr`, and `page` must belong to a live sysfs operation.
#[export]
unsafe extern "C" fn rust_elevator_attr_show(
    kobj: *mut Kobject,
    attr: *mut Attribute,
    page: *mut c_char,
) -> isize {
    let entry = entry_from_attribute(attr);
    // SAFETY: The attribute owns its optional show callback.
    let Some(show) = (unsafe { (*entry).show }) else {
        return EIO as isize;
    };
    let elevator = queue_from_kobj(kobj);
    record(Stage::AttrShow);
    // SAFETY: The caller supplies live sysfs lock and callback arguments.
    unsafe { bindings::mutex_lock(addr_of_mut!((*elevator).sysfs_lock)) };
    let mut result = ENODEV as isize;
    if !test_flag(elevator, DYING) {
        // SAFETY: The show callback consumes live elevator and page pointers.
        result = unsafe { show(elevator, page) };
    }
    // SAFETY: The sysfs lock is held by this callback.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*elevator).sysfs_lock));
    }
    result
}

/// Implements the elevator sysfs store callback.
///
/// # Safety
///
/// `kobj`, `attr`, and `page` must belong to a live sysfs operation.
#[export]
unsafe extern "C" fn rust_elevator_attr_store(
    kobj: *mut Kobject,
    attr: *mut Attribute,
    page: *const c_char,
    length: usize,
) -> isize {
    let entry = entry_from_attribute(attr);
    // SAFETY: The attribute owns its optional store callback.
    let Some(store) = (unsafe { (*entry).store }) else {
        return EIO as isize;
    };
    let elevator = queue_from_kobj(kobj);
    record(Stage::AttrStore);
    // SAFETY: The caller supplies a live sysfs lock.
    unsafe { bindings::mutex_lock(addr_of_mut!((*elevator).sysfs_lock)) };
    let mut result = ENODEV as isize;
    if !test_flag(elevator, DYING) {
        // SAFETY: The store callback consumes all live sysfs arguments.
        result = unsafe { store(elevator, page, length) };
    }
    // SAFETY: The sysfs lock is held by this callback.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*elevator).sysfs_lock));
    }
    result
}

/// Retires one installed scheduler while its queue lock is held.
///
/// # Safety
///
/// `queue` must own a live elevator and the caller must hold
/// `queue->elevator_lock`.
unsafe fn elevator_exit(queue: *mut Queue) {
    assert_queue_lock(queue);
    if check_stage(Stage::IocClear).is_none() {
        ioc_clear_queue(queue);
    }
    // SAFETY: The caller supplies a live scheduler being retired.
    let elevator = unsafe { (*queue).elevator };
    record(Stage::ElevatorExit);
    // SAFETY: The live elevator owns its sysfs mutex.
    unsafe { bindings::mutex_lock(addr_of_mut!((*elevator).sysfs_lock)) };
    // SAFETY: The retained scheduler teardown consumes the live scheduler.
    unsafe { bindings::blk_mq_exit_sched(queue, elevator) };
    // SAFETY: The sysfs mutex remains held after scheduler teardown.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*elevator).sysfs_lock));
    }
}

/// Registers scheduler queue state in kobject, sysfs, and debugfs order.
///
/// # Safety
///
/// `queue` and `elevator` must point to live registered-layout state.
unsafe fn register_queue(queue: *mut Queue, elevator: *mut Elevator, uevent: bool) -> c_int {
    let result = check_stage(Stage::KobjectAdd).unwrap_or_else(|| add_kobject(queue, elevator));
    if result != 0 {
        return result;
    }

    // SAFETY: The registered type supplies its optional attribute array.
    let mut entry = unsafe { (*(*elevator).type_).elevator_attrs };
    while !entry.is_null() {
        // SAFETY: Non-null entries belong to the terminated attribute array.
        if unsafe { (*entry).attr.name.is_null() } {
            break;
        }
        if check_stage(Stage::SysfsAttr).unwrap_or_else(|| create_elevator_attr(elevator, entry))
            != 0
        {
            break;
        }
        // SAFETY: The loop advances inside a live terminated attribute array.
        entry = unsafe { entry.add(1) };
    }

    if uevent && check_stage(Stage::RegisterUevent).is_none() {
        // SAFETY: The newly added kobject supports an add notification.
        unsafe {
            bindings::kobject_uevent(
                addr_of_mut!((*elevator).kobj),
                bindings::kobject_action_KOBJ_ADD,
            );
        }
    }
    if check_stage(Stage::RegisterDebugfs).is_none() {
        // SAFETY: Scheduler registration consumes a live request queue.
        unsafe { bindings::blk_mq_sched_reg_debugfs(queue) };
    }
    set_flag(elevator, REGISTERED);
    result
}

/// Unregisters scheduler queue state in kobject then debugfs order.
///
/// # Safety
///
/// `elevator` must be null or point to a live registered-layout object.
unsafe fn unregister_queue(queue: *mut Queue, elevator: *mut Elevator) {
    if elevator.is_null() || !test_and_clear_flag(elevator, REGISTERED) {
        return;
    }
    if check_stage(Stage::UnregisterUevent).is_none() {
        // SAFETY: The registered elevator owns a live kobject.
        unsafe {
            bindings::kobject_uevent(
                addr_of_mut!((*elevator).kobj),
                bindings::kobject_action_KOBJ_REMOVE,
            );
        }
    }
    if check_stage(Stage::UnregisterKobject).is_none() {
        // SAFETY: The registered elevator owns its added kobject.
        unsafe { bindings::kobject_del(addr_of_mut!((*elevator).kobj)) };
    }
    if check_stage(Stage::UnregisterDebugfs).is_none() {
        // SAFETY: Scheduler unregistration consumes a live request queue.
        unsafe { bindings::blk_mq_sched_unreg_debugfs(queue) };
    }
}

/// Switches a frozen queue from its current scheduler to the requested one.
///
/// # Safety
///
/// `queue` and `ctx` must be live, the queue must be frozen, and the caller
/// must hold `queue->elevator_lock`.
unsafe fn elevator_switch(queue: *mut Queue, ctx: *mut ChangeCtx) -> c_int {
    // SAFETY: The caller supplies a live frozen queue.
    warn_once(unsafe { (*queue).mq_freeze_depth } == 0);
    assert_queue_lock(queue);

    let mut new_type = null_mut();
    // SAFETY: The caller supplies a valid scheduler name when the request is
    // not the retained "none" selector.
    if !unsafe { none_prefix((*ctx).name) } {
        // SAFETY: The caller's name is valid while lookup runs.
        new_type = unsafe { find_type_get((*ctx).name) };
        if new_type.is_null() {
            return EINVAL;
        }
    }

    if check_stage(Stage::QueueQuiesce).is_none() {
        // SAFETY: The queue is frozen and ready to quiesce.
        unsafe { bindings::blk_mq_quiesce_queue(queue) };
    }

    // SAFETY: The caller holds `queue->elevator_lock`.
    let current = unsafe { (*queue).elevator };
    if !current.is_null() {
        // SAFETY: The old scheduler moves to deferred cleanup.
        unsafe {
            (*ctx).old = current;
        }
        // SAFETY: Queue lock ownership permits scheduler retirement.
        unsafe { elevator_exit(queue) };
    }

    let mut result = 0;
    if !new_type.is_null() {
        result = check_stage(Stage::InitSched).unwrap_or_else(|| {
            // SAFETY: New scheduler resources and a live type initialize the
            // queue scheduler.
            unsafe { bindings::blk_mq_init_sched(queue, new_type, addr_of_mut!((*ctx).res)) }
        });
        if result != 0 {
            // SAFETY: The new scheduler initialization failed before a new
            // elevator was published.
            return unsafe { finish_switch(queue, ctx, new_type, result, false) };
        }
        // SAFETY: Queue lock ownership permits reading the new scheduler.
        unsafe {
            (*ctx).new = (*queue).elevator;
        }
    } else {
        // SAFETY: The caller supplies a live queue and tag set.
        let set = unsafe { (*queue).tag_set };
        // SAFETY: The none selector clears scheduler ownership and restores
        // the hardware depth on a frozen queue.
        unsafe {
            bindings::blk_queue_flag_clear(QUEUE_FLAG_SQ_SCHED, queue);
            (*queue).elevator = null_mut();
            (*queue).nr_requests = (*set).queue_depth;
            (*queue).async_depth = (*set).queue_depth;
        }
    }
    // SAFETY: The queue, context, and new type follow the switch contract.
    unsafe { finish_switch(queue, ctx, new_type, result, true) }
}

/// Completes common switch unquiesce, warning, and module-reference release.
///
/// # Safety
///
/// `queue`, `ctx`, and non-null `new_type` must remain live.
unsafe fn finish_switch(
    queue: *mut Queue,
    ctx: *mut ChangeCtx,
    new_type: *mut ElevatorType,
    result: c_int,
    trace_done: bool,
) -> c_int {
    if trace_done && check_stage(Stage::TraceSwitch).is_none() {
        // SAFETY: A successful selection remains live on the frozen queue.
        trace_switch(queue, unsafe { (*ctx).name });
    }
    if check_stage(Stage::QueueUnquiesce).is_none() {
        // SAFETY: The frozen queue remains quiesced from this switch.
        unsafe { bindings::blk_mq_unquiesce_queue(queue) };
    }
    if result != 0 {
        // SAFETY: A failed new-scheduler initialization retains its type.
        warn_switch(unsafe { (*new_type).elevator_name });
    }
    if !new_type.is_null() {
        type_put(new_type);
    }
    result
}

/// Completes switch cleanup while a scheduler is being discarded.
///
/// # Safety
///
/// `queue` and `ctx` must describe a live rollback with a published new
/// scheduler.
unsafe fn exit_and_release(queue: *mut Queue, ctx: *mut ChangeCtx) {
    let memflags = check_stage(Stage::QueueFreeze)
        .map(|value| value as c_uint)
        .unwrap_or_else(|| freeze_queue(queue));
    // SAFETY: The queue owns a live elevator being rolled back.
    unsafe { bindings::mutex_lock(addr_of_mut!((*queue).elevator_lock)) };
    // SAFETY: Queue lock ownership permits reading and retiring scheduler.
    let elevator = unsafe { (*queue).elevator };
    // SAFETY: Queue lock ownership permits scheduler retirement.
    unsafe { elevator_exit(queue) };
    // SAFETY: The queue elevator lock remains held after scheduler exit.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*queue).elevator_lock));
    }
    if check_stage(Stage::QueueUnfreeze).is_none() {
        unfreeze_queue(queue, memflags);
    }
    if !elevator.is_null() {
        if check_stage(Stage::ExitResourceFree).is_none() {
            // SAFETY: The rolled-back scheduler owns `ctx.res`.
            unsafe {
                bindings::blk_mq_free_sched_res(
                    addr_of_mut!((*ctx).res),
                    (*ctx).type_,
                    (*queue).tag_set,
                );
            }
        }
        // SAFETY: The dying elevator retains its final kobject reference.
        unsafe {
            bindings::kobject_put(addr_of_mut!((*elevator).kobj));
        }
    }
}

/// Completes post-switch unregistration and new registration.
///
/// # Safety
///
/// `queue` and `ctx` must describe a live committed switch.
unsafe fn change_done(queue: *mut Queue, ctx: *mut ChangeCtx) -> i32 {
    // SAFETY: The caller supplies a live committed switch context.
    if !unsafe { (*ctx).old }.is_null() {
        // SAFETY: The old scheduler stores its owned resources in its object.
        let old = unsafe { (*ctx).old };
        let mut resources = ElevatorResources::default();
        // SAFETY: The old scheduler still owns these resource pointers.
        unsafe {
            resources.et = (*old).et;
            resources.data = (*old).elevator_data;
        }
        // SAFETY: The old scheduler is installed on the live queue.
        unsafe { unregister_queue(queue, old) };
        if check_stage(Stage::OldResourceFree).is_none() {
            // SAFETY: The unregistered old scheduler owns these resources.
            unsafe {
                bindings::blk_mq_free_sched_res(&mut resources, (*old).type_, (*queue).tag_set);
            }
        }
        // SAFETY: The old scheduler retains its final kobject reference.
        unsafe { bindings::kobject_put(addr_of_mut!((*old).kobj)) };
    }

    let mut result = 0;
    // SAFETY: The caller supplies a live committed switch context.
    if !unsafe { (*ctx).new }.is_null() {
        result = check_stage(Stage::NewRegister).unwrap_or_else(|| {
            // SAFETY: The committed new scheduler is ready for registration.
            unsafe { register_queue(queue, (*ctx).new, !(*ctx).no_uevent) }
        });
        if result != 0 {
            // SAFETY: Registration failed after the new scheduler committed.
            unsafe { exit_and_release(queue, ctx) };
        }
    }
    result
}

/// Performs the two-stage elevator switch under the tag-set write lock.
///
/// # Safety
///
/// `queue` and `ctx` must be live and the caller must hold
/// `queue->tag_set->update_nr_hwq_lock`.
unsafe fn elevator_change(queue: *mut Queue, ctx: *mut ChangeCtx) -> c_int {
    // SAFETY: The caller supplies a live tag set.
    let set = unsafe { (*queue).tag_set };
    assert_update_lock(set);

    // SAFETY: The caller supplies a live scheduler selection context.
    if !unsafe { none_prefix((*ctx).name) } {
        let result = check_stage(Stage::ResourceAlloc).unwrap_or_else(|| {
            // SAFETY: Scheduler resources allocate from the live tag set and
            // owned context.
            unsafe {
                bindings::blk_mq_alloc_sched_res(
                    queue,
                    (*ctx).type_,
                    addr_of_mut!((*ctx).res),
                    (*set).nr_hw_queues,
                )
            }
        });
        if result != 0 {
            return result;
        }
    }

    let memflags = check_stage(Stage::QueueFreeze)
        .map(|value| value as c_uint)
        .unwrap_or_else(|| freeze_queue(queue));
    if check_stage(Stage::CancelWork).is_none() {
        // SAFETY: The frozen queue owns dispatch work being synchronized.
        unsafe { bindings::blk_mq_cancel_work_sync(queue) };
    }
    // SAFETY: The caller transfers queue protection to its elevator mutex.
    unsafe { bindings::mutex_lock(addr_of_mut!((*queue).elevator_lock)) };
    // SAFETY: The queue and elevator locks remain held in the transaction.
    let result = if unsafe {
        let current = (*queue).elevator;
        current.is_null() || !elevator_match((*current).type_, (*ctx).name)
    } {
        // SAFETY: Queue and elevator locks protect the switch transaction.
        unsafe { elevator_switch(queue, ctx) }
    } else {
        0
    };
    // SAFETY: The elevator lock remains held after the switch step.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*queue).elevator_lock));
    }
    if check_stage(Stage::QueueUnfreeze).is_none() {
        unfreeze_queue(queue, memflags);
    }

    let result = if result == 0 {
        check_stage(Stage::ChangeDone)
            // SAFETY: A successful switch leaves a live committed context.
            .unwrap_or_else(|| unsafe { change_done(queue, ctx) })
    } else {
        result
    };

    // SAFETY: An unpublished switch context retains allocator ownership.
    if unsafe { (*ctx).new }.is_null() && check_stage(Stage::ResourceFree).is_none() {
        // SAFETY: The unpublished context still owns its scheduler resources.
        unsafe {
            bindings::blk_mq_free_sched_res(addr_of_mut!((*ctx).res), (*ctx).type_, set);
        }
    }
    result
}

/// Reattaches elevator state after a hardware queue-count change.
///
/// # Safety
///
/// `queue` and `ctx` must be live and the queue must be frozen by the caller.
unsafe fn update_nr_hw_queues(queue: *mut Queue, ctx: *mut ChangeCtx) {
    // SAFETY: The caller supplies a live tag set.
    let set = unsafe { (*queue).tag_set };
    let mut result = ENODEV;
    // SAFETY: The caller supplies a frozen live request queue.
    warn_once(unsafe { (*queue).mq_freeze_depth } == 0);

    // SAFETY: The caller supplies a live scheduler selection context.
    if !unsafe { (*ctx).type_ }.is_null()
        && !queue_flag(queue, QUEUE_FLAG_DYING)
        && queue_flag(queue, QUEUE_FLAG_REGISTERED)
    {
        // SAFETY: The caller supplies a frozen queue for reattachment.
        unsafe { bindings::mutex_lock(addr_of_mut!((*queue).elevator_lock)) };
        result = check_stage(Stage::UpdateSwitch).unwrap_or_else(|| {
            // SAFETY: Queue and elevator locks protect switch state.
            unsafe { elevator_switch(queue, ctx) }
        });
        // SAFETY: The elevator lock remains held after reattachment.
        unsafe {
            bindings::mutex_unlock(addr_of_mut!((*queue).elevator_lock));
        }
    }
    if check_stage(Stage::UpdateUnfreeze).is_none() {
        unfreeze_queue_nomemrestore(queue);
    }
    if result == 0 {
        let done = check_stage(Stage::UpdateDone)
            // SAFETY: A successful reattachment leaves a committed context.
            .unwrap_or_else(|| unsafe { change_done(queue, ctx) });
        warn_once(done != 0);
    }

    // SAFETY: Reattachment either consumes or releases prepared resources.
    if unsafe { (*ctx).new }.is_null() && check_stage(Stage::UpdateResourceFree).is_none() {
        // SAFETY: The reattachment transaction still owns its resources.
        unsafe {
            bindings::blk_mq_free_sched_res(addr_of_mut!((*ctx).res), (*ctx).type_, set);
        }
    }
}

/// Loads an external scheduler module when the requested name is absent.
///
/// # Safety
///
/// `name` must point to a valid scheduler name.
unsafe fn load_module(name: *const c_char) {
    registry_lock();
    // SAFETY: The caller guarantees a valid name under the registry lock.
    let found = unsafe { find_type_locked(name) };
    registry_unlock();
    if found.is_null() && check_stage(Stage::ModuleRequest).is_none() {
        request_module(name);
    }
}

/// Initializes storage for a new scheduler selection context.
#[inline]
fn change_context() -> ChangeCtx {
    ChangeCtx::default()
}

/// Allocates and initializes one elevator queue object.
///
/// # Safety
///
/// `queue`, `type_`, and `resources` must remain live for initialization.
#[export]
unsafe extern "C" fn elevator_alloc(
    queue: *mut Queue,
    type_: *mut ElevatorType,
    resources: *mut ElevatorResources,
) -> *mut Elevator {
    // SAFETY: The caller supplies live queue, type, and resource state.
    unsafe { alloc_elevator(queue, type_, resources) }
}

/// Registers an elevator type in the global scheduler registry.
///
/// # Safety
///
/// `type_` must point to writable live scheduler type storage.
#[export]
unsafe extern "C" fn elv_register(type_: *mut ElevatorType) -> c_int {
    // SAFETY: The caller supplies all mandatory callback fields.
    if warn_once(
        // SAFETY: The caller supplies a valid live scheduler type.
        unsafe { (*type_).ops.finish_request }.is_none(),
    ) {
        return EINVAL;
    }
    // SAFETY: The caller supplies insert and dispatch callback fields.
    if warn_once(unsafe {
        (*type_).ops.insert_requests.is_none() || (*type_).ops.dispatch_request.is_none()
    }) {
        return EINVAL;
    }

    // SAFETY: The caller supplies optional cache sizing fields.
    if unsafe { (*type_).icq_size } != 0 {
        // SAFETY: The cache size and alignment must cover the shared layout.
        if warn(unsafe { (*type_).icq_size } < icq_size())
            // SAFETY: The caller supplies a valid live scheduler type.
            || warn(unsafe { (*type_).icq_align } < icq_align())
        {
            return EINVAL;
        }
        if check_stage(Stage::IcqCache).is_some() {
            return ENOMEM;
        }
        format_icq_cache_name(type_);
        let cache = create_icq_cache(type_);
        // SAFETY: The type field owns the newly created optional cache.
        unsafe {
            (*type_).icq_cache = cache;
        }
        if cache.is_null() {
            return ENOMEM;
        }
    }

    registry_lock();
    // SAFETY: The caller supplies a valid registered-name candidate.
    let duplicate = unsafe { !find_type_locked((*type_).elevator_name).is_null() };
    if duplicate {
        registry_unlock();
        // SAFETY: A failed duplicate registration destroys its optional cache.
        unsafe { bindings::kmem_cache_destroy((*type_).icq_cache) };
        return EBUSY;
    }
    record(Stage::RegistryAdd);
    registry_add(type_);
    registry_unlock();

    print_registered(type_);
    0
}

/// Unregisters an elevator type and retires its optional cache.
///
/// # Safety
///
/// `type_` must point to a currently registered elevator type.
#[export]
unsafe extern "C" fn elv_unregister(type_: *mut ElevatorType) {
    registry_lock();
    record(Stage::RegistryDel);
    registry_del(type_);
    registry_unlock();

    // SAFETY: The registered type owns its optional cache field.
    let cache = unsafe { (*type_).icq_cache };
    if !cache.is_null() {
        if check_stage(Stage::RcuBarrier).is_none() {
            // SAFETY: The cache retires only after pending RCU callbacks finish.
            unsafe { bindings::rcu_barrier() };
        }
        if check_stage(Stage::CacheDestroy).is_none() {
            // SAFETY: The cache no longer owns live objects.
            unsafe { bindings::kmem_cache_destroy(cache) };
        }
        // SAFETY: The retired cache pointer is cleared after destruction.
        unsafe {
            (*type_).icq_cache = null_mut();
        }
    }
}

/// Switches one request queue after a hardware queue-count change.
///
/// # Safety
///
/// `queue` and `ctx` must be live and `queue` must already be frozen.
#[export]
unsafe extern "C" fn elv_update_nr_hw_queues(queue: *mut Queue, ctx: *mut ChangeCtx) {
    // SAFETY: The caller supplies live queue and context state.
    unsafe { update_nr_hw_queues(queue, ctx) };
}

/// Selects the default scheduler and falls back to none on failure.
///
/// # Safety
///
/// `queue` must point to live request-queue state.
#[export]
unsafe extern "C" fn elevator_set_default(queue: *mut Queue) {
    let mut ctx = change_context();
    ctx.name = c"mq-deadline".as_char_ptr();
    ctx.no_uevent = true;
    // SAFETY: The live queue supports clearing its retained selector flag.
    unsafe {
        bindings::blk_queue_flag_clear(QUEUE_FLAG_NO_ELV_SWITCH, queue);
    }
    // SAFETY: The live queue owns a tag set with scheduler flags.
    let set = unsafe { (*queue).tag_set };
    // SAFETY: The caller supplies a live request queue with a valid tag set.
    if unsafe { (*set).flags } & NO_SCHED_BY_DEFAULT != 0 {
        return;
    }
    // SAFETY: The default name is a valid scheduler selector.
    let type_ = unsafe { find_type_get(ctx.name) };
    if type_.is_null() {
        return;
    }
    ctx.type_ = type_;
    // SAFETY: The queue depth fields and shared-tag flag are live.
    if unsafe { (*queue).nr_hw_queues == 1 || ((*set).flags & SHARED_TAGS) != 0 } {
        // SAFETY: The queue and context remain live during the switch.
        let result = unsafe { elevator_change(queue, addr_of_mut!(ctx)) };
        if result < 0 {
            warn_default(ctx.name, result);
        }
    }
    type_put(type_);
}

/// Selects the no-scheduler state for one request queue.
///
/// # Safety
///
/// `queue` must point to live request-queue state.
#[export]
unsafe extern "C" fn elevator_set_none(queue: *mut Queue) {
    let mut ctx = change_context();
    ctx.name = c"none".as_char_ptr();
    // SAFETY: The live queue is ready for the retained switch transaction.
    let result = unsafe { elevator_change(queue, addr_of_mut!(ctx)) };
    if result < 0 {
        warn_none(result);
    }
}

/// Stores a sysfs scheduler selection and switches the queue.
///
/// # Safety
///
/// `disk` and `page` must describe a live sysfs store operation.
#[export]
unsafe extern "C" fn elv_iosched_store(
    disk: *mut Gendisk,
    page: *const c_char,
    count: usize,
) -> isize {
    // SAFETY: The caller supplies a live disk and its request queue.
    let queue = unsafe { (*disk).queue };
    // SAFETY: The live queue owns a tag set.
    let set = unsafe { (*queue).tag_set };
    if !queue_flag(queue, QUEUE_FLAG_REGISTERED) {
        return ENOENT as isize;
    }

    let mut name = [0 as c_char; ELV_NAME_MAX];
    let selected = copy_and_strip_name(page, name.as_mut_ptr());
    let mut ctx = change_context();
    ctx.name = selected;

    // SAFETY: `selected` remains valid while the local name buffer is live.
    unsafe { load_module(selected) };
    // SAFETY: The selected name remains valid for registry lookup.
    ctx.type_ = unsafe { find_type_get(selected) };

    let mut acquired = false;
    let trylock = check_stage(Stage::StoreTrylock).unwrap_or_else(|| {
        // SAFETY: The tag-set rwsem is live and initialized.
        let result =
            unsafe { bindings::down_write_trylock(addr_of_mut!((*set).update_nr_hwq_lock)) };
        acquired = result != 0;
        result
    });
    let mut result;
    if trylock == 0 {
        result = EBUSY;
    } else {
        if !queue_flag(queue, QUEUE_FLAG_NO_ELV_SWITCH) {
            // SAFETY: The tag-set writer lock is held for the two-stage switch.
            result = unsafe { elevator_change(queue, addr_of_mut!(ctx)) };
            if result == 0 {
                result = count as c_int;
            }
        } else {
            result = ENOENT;
        }
        if acquired {
            // SAFETY: This store call acquired the tag-set writer lock.
            unsafe {
                bindings::up_write(addr_of_mut!((*set).update_nr_hwq_lock));
            }
        }
    }
    if !ctx.type_.is_null() {
        type_put(ctx.type_);
    }
    result as isize
}

/// Formats the available sysfs schedulers and current selection.
///
/// # Safety
///
/// `disk` and `page` must describe a live sysfs show operation.
#[export]
unsafe extern "C" fn elv_iosched_show(disk: *mut Gendisk, page: *mut c_char) -> isize {
    // SAFETY: The caller supplies a live disk and its request queue.
    let queue = unsafe { (*disk).queue };
    // SAFETY: The live queue owns a live elevator mutex.
    unsafe { bindings::mutex_lock(addr_of_mut!((*queue).elevator_lock)) };
    // SAFETY: Queue lock ownership permits reading the current scheduler.
    let current = unsafe { (*queue).elevator };
    let mut current_type = null_mut();
    let mut length;
    if current.is_null() {
        length = format_none(page, true);
    } else {
        length = format_none(page, false);
        // SAFETY: The live current scheduler owns its type pointer.
        current_type = unsafe { (*current).type_ };
    }

    registry_lock();
    let head = registry_head();
    // SAFETY: The registry lock keeps head and node links live.
    let mut node = unsafe { (*head).next };
    while node != head {
        let type_ = type_from_list(node);
        // SAFETY: The output pointer advances within retained sysfs capacity.
        let name = unsafe { (*type_).elevator_name };
        // SAFETY: The caller supplies retained sysfs output storage.
        let written =
            unsafe { format_type(page.add(length as usize), name, type_ == current_type) };
        length += written;
        // SAFETY: The live registry link advances to the next type.
        node = unsafe { (*node).next };
    }
    registry_unlock();
    // SAFETY: The active length remains within the sysfs output buffer.
    length += unsafe { format_newline(page.add(length as usize)) };
    // SAFETY: The queue elevator lock remains held by this show operation.
    unsafe {
        bindings::mutex_unlock(addr_of_mut!((*queue).elevator_lock));
    }
    length as isize
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Resets elevator switch-state observation controls.
#[export]
extern "C" fn rust_elevator_switch_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    for result in &FORCED_RESULTS {
        result.store(0, Ordering::Relaxed);
    }
    for active in &FORCED_ACTIVE {
        active.store(false, Ordering::Relaxed);
    }
    for item in &TRACE {
        item.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
    CAPTURE.store(false, Ordering::Release);
    TRACE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Enables or disables elevator switch-state trace capture.
#[export]
extern "C" fn rust_elevator_switch_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Returns the observation count for one elevator switch-state stage.
#[export]
extern "C" fn rust_elevator_switch_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Returns the number of consumed elevator switch-state failures.
#[export]
extern "C" fn rust_elevator_switch_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Requests one failure at an elevator switch-state stage.
#[export]
extern "C" fn rust_elevator_switch_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Sets one deterministic stage result and marks it active.
#[export]
extern "C" fn rust_elevator_switch_state_test_set_result(stage: c_uint, result: c_int) {
    if stage < STAGE_COUNT as c_uint {
        FORCED_RESULTS[stage as usize].store(result, Ordering::Relaxed);
        FORCED_ACTIVE[stage as usize].store(true, Ordering::Release);
    }
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Returns the number of captured elevator switch-state trace entries.
#[export]
extern "C" fn rust_elevator_switch_state_test_trace_count() -> c_uint {
    core::cmp::min(TRACE_COUNT.load(Ordering::Acquire), TRACE_LIMIT as u32)
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Returns one captured elevator switch-state trace entry.
#[export]
extern "C" fn rust_elevator_switch_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Invokes the retained internal two-stage elevator change for KUnit.
///
/// # Safety
///
/// `queue` and `ctx` must comprise live fixture state and lock ownership.
#[export]
unsafe extern "C" fn rust_elevator_switch_state_test_change(
    queue: *mut Queue,
    ctx: *mut ChangeCtx,
) -> c_int {
    // SAFETY: KUnit supplies live fixture state and lock ownership.
    unsafe { elevator_change(queue, ctx) }
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Invokes the retained internal one-stage elevator switch for KUnit.
///
/// # Safety
///
/// `queue` and `ctx` must comprise live frozen fixture state.
#[export]
unsafe extern "C" fn rust_elevator_switch_state_test_switch(
    queue: *mut Queue,
    ctx: *mut ChangeCtx,
) -> c_int {
    // SAFETY: KUnit supplies live frozen fixture state and elevator lock.
    unsafe { elevator_switch(queue, ctx) }
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Invokes retained post-switch cleanup for KUnit.
///
/// # Safety
///
/// `queue` and `ctx` must comprise a live committed switch fixture.
#[export]
unsafe extern "C" fn rust_elevator_switch_state_test_change_done(
    queue: *mut Queue,
    ctx: *mut ChangeCtx,
) -> c_int {
    // SAFETY: KUnit supplies a live committed switch context.
    unsafe { change_done(queue, ctx) }
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Invokes retained queue registration for KUnit.
///
/// # Safety
///
/// `queue` and `elevator` must comprise live registration fixture state.
#[export]
unsafe extern "C" fn rust_elevator_switch_state_test_register_queue(
    queue: *mut Queue,
    elevator: *mut Elevator,
    uevent: bool,
) -> c_int {
    // SAFETY: KUnit supplies live queue and elevator fixture state.
    unsafe { register_queue(queue, elevator, uevent) }
}

#[cfg(CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST)]
/// Invokes retained queue unregistration for KUnit.
///
/// # Safety
///
/// `queue` and `elevator` must comprise live unregistration fixture state.
#[export]
unsafe extern "C" fn rust_elevator_switch_state_test_unregister_queue(
    queue: *mut Queue,
    elevator: *mut Elevator,
) {
    // SAFETY: KUnit supplies live queue and elevator fixture state.
    unsafe { unregister_queue(queue, elevator) };
}
