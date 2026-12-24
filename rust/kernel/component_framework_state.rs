// SPDX-License-Identifier: GPL-2.0-only

//! Native component framework state.
//!
//! Rust owns component match growth and release order, aggregate and component
//! registration, duplicate admission, devres group transactions, bind and
//! reverse unbind sequencing, rollback, and final component removal. C retains
//! shared layouts, lists, mutexes, devres, allocators, device-model and
//! callback primitives, debugfs, and diagnostics.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_void};
use macros::export;

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Aggregate = bindings::aggregate_device;
type Component = bindings::component;
type Device = bindings::device;
type Match = bindings::component_match;
type MasterOps = bindings::component_master_ops;
type ComponentOps = bindings::component_ops;

type Compare = Option<unsafe extern "C" fn(*mut Device, *mut c_void) -> c_int>;
type CompareTyped = Option<unsafe extern "C" fn(*mut Device, c_int, *mut c_void) -> c_int>;
type Release = Option<unsafe extern "C" fn(*mut Device, *mut c_void)>;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENXIO: c_int = -(bindings::ENXIO as c_int);
const EPROBE_DEFER: c_int = -(bindings::EPROBE_DEFER as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    MatchAlloc = 0,
    MatchResize = 1,
    MatchEntry = 2,
    AggregateAlloc = 3,
    AggregatePublish = 4,
    MasterSearch = 5,
    MasterGroup = 6,
    MasterBind = 7,
    ComponentAlloc = 8,
    ComponentAdd = 9,
    MasterTry = 10,
    ParentGroup = 11,
    DeviceGroup = 12,
    ComponentBind = 13,
    MasterUnbind = 14,
    ComponentUnbind = 15,
    ComponentRemove = 16,
    ComponentFree = 17,
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
static UNBIND_BLOCKED: AtomicBool = AtomicBool::new(false);

fn record(_stage: Stage) {
    #[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn check_stage(stage: Stage) -> bool {
    record(stage);
    stage_failure(stage)
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
fn set_unbind_blocked(blocked: bool) {
    UNBIND_BLOCKED.store(blocked, Ordering::Release);
}

#[cfg(not(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST))]
#[inline]
fn set_unbind_blocked(_blocked: bool) {}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
fn consume_unbind_blocked() -> bool {
    UNBIND_BLOCKED.swap(false, Ordering::AcqRel)
}

#[cfg(not(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST))]
#[inline]
fn consume_unbind_blocked() -> bool {
    false
}

fn match_alloc(release: Release) -> *mut Match {
    // SAFETY: The callback is a live C-compatible release entry and the
    // helper allocates the retained component_match layout.
    unsafe { bindings::rust_helper_component_framework_match_alloc(release) }
}

fn match_is_error(matchptr: *mut *mut Match) -> bool {
    // SAFETY: The caller supplies an initialized match pointer slot.
    unsafe { bindings::rust_helper_component_framework_match_is_error(matchptr) }
}

fn match_set_error(matchptr: *mut *mut Match, error: c_long) {
    // SAFETY: The caller supplies an initialized match pointer slot.
    unsafe { bindings::rust_helper_component_framework_match_set_error(matchptr, error) };
}

fn match_resize(match_: *mut Match, num: usize) -> c_int {
    // SAFETY: The caller supplies one live match allocation.
    unsafe { bindings::rust_helper_component_framework_match_resize(match_, num) }
}

fn match_free_compare(match_: *mut Match) {
    // SAFETY: Final match release owns the retained array.
    unsafe { bindings::rust_helper_component_framework_match_free_compare(match_) };
}

fn match_devres_add(parent: *mut Device, match_: *mut Match) {
    // SAFETY: The caller transfers the new match allocation to parent devres.
    unsafe { bindings::rust_helper_component_framework_match_devres_add(parent, match_) };
}

fn aggregate_alloc() -> *mut Aggregate {
    // SAFETY: The helper allocates the retained aggregate layout.
    unsafe { bindings::rust_helper_component_framework_aggregate_alloc() }
}

fn aggregate_free(adev: *mut Aggregate) {
    // SAFETY: The caller transfers one unreferenced aggregate allocation.
    unsafe { bindings::rust_helper_component_framework_aggregate_free(adev) };
}

fn component_alloc() -> *mut Component {
    // SAFETY: The helper allocates the retained component layout.
    unsafe { bindings::rust_helper_component_framework_component_alloc() }
}

fn component_free(component: *mut Component) {
    // SAFETY: The caller transfers one unreferenced component allocation.
    unsafe { bindings::rust_helper_component_framework_component_free(component) };
}

fn aggregate_list_add(adev: *mut Aggregate) {
    // SAFETY: The unpublished aggregate owns an integer list node.
    unsafe { bindings::rust_helper_component_framework_aggregate_list_add(adev) };
}

fn aggregate_list_del(adev: *mut Aggregate) {
    // SAFETY: The caller holds the component mutex and aggregate is listed.
    unsafe { bindings::rust_helper_component_framework_aggregate_list_del(adev) };
}

fn aggregate_first() -> *mut Aggregate {
    // SAFETY: The caller holds the mutex that protects the aggregate list.
    unsafe { bindings::rust_helper_component_framework_aggregate_first() }
}

fn aggregate_next(adev: *mut Aggregate) -> *mut Aggregate {
    // SAFETY: The caller holds the mutex and adev remains listed.
    unsafe { bindings::rust_helper_component_framework_aggregate_next(adev) }
}

fn component_list_add_tail(component: *mut Component) {
    // SAFETY: The unpublished component owns an unlinked list node.
    unsafe { bindings::rust_helper_component_framework_component_list_add_tail(component) };
}

fn component_list_del(component: *mut Component) {
    // SAFETY: The caller holds the mutex and component is listed.
    unsafe { bindings::rust_helper_component_framework_component_list_del(component) };
}

fn component_first() -> *mut Component {
    // SAFETY: The caller holds the mutex that protects the component list.
    unsafe { bindings::rust_helper_component_framework_component_first() }
}

fn component_next(component: *mut Component) -> *mut Component {
    // SAFETY: The caller holds the mutex and component remains listed.
    unsafe { bindings::rust_helper_component_framework_component_next(component) }
}

fn mutex_lock() {
    // SAFETY: The helper locks the framework's retained recursive mutex.
    unsafe { bindings::rust_helper_component_framework_mutex_lock() };
}

fn mutex_unlock() {
    // SAFETY: The caller holds the framework mutex.
    unsafe { bindings::rust_helper_component_framework_mutex_unlock() };
}

fn mutex_is_locked() -> bool {
    // SAFETY: The helper reads the retained mutex owner state.
    unsafe { bindings::rust_helper_component_framework_mutex_is_locked() }
}

fn warn(condition: bool) {
    // SAFETY: The diagnostic helper checks one boolean condition.
    unsafe { bindings::rust_helper_component_framework_warn(condition) };
}

fn devres_open_group(dev: *mut Device, id: *mut c_void) -> bool {
    // SAFETY: The live device owns devres storage and id is an optional token.
    unsafe { bindings::rust_helper_component_framework_devres_open_group(dev, id) }
}

fn devres_close_group(dev: *mut Device, id: *mut c_void) {
    // SAFETY: The caller opened the matching devres group.
    unsafe { bindings::rust_helper_component_framework_devres_close_group(dev, id) };
}

fn devres_remove_group(dev: *mut Device, id: *mut c_void) {
    // SAFETY: The caller owns the matching open devres group.
    unsafe { bindings::rust_helper_component_framework_devres_remove_group(dev, id) };
}

fn devres_release_group(dev: *mut Device, id: *mut c_void) {
    // SAFETY: The caller owns the matching open devres group.
    unsafe { bindings::rust_helper_component_framework_devres_release_group(dev, id) };
}

fn debugfs_add(adev: *mut Aggregate) {
    // SAFETY: The aggregate fields are initialized before publication.
    unsafe { bindings::rust_helper_component_framework_debugfs_add(adev) };
}

fn debugfs_del(adev: *mut Aggregate) {
    // SAFETY: The caller owns one published aggregate.
    unsafe { bindings::rust_helper_component_framework_debugfs_del(adev) };
}

fn master_bind(adev: *mut Aggregate) -> c_int {
    // SAFETY: The caller verified the aggregate operations and parent.
    unsafe { bindings::rust_helper_component_framework_master_bind(adev) }
}

fn master_unbind(adev: *mut Aggregate) {
    // SAFETY: The caller verified the aggregate operations and parent.
    unsafe { bindings::rust_helper_component_framework_master_unbind(adev) };
}

fn component_bind(component: *mut Component, adev: *mut Aggregate, data: *mut c_void) -> c_int {
    // SAFETY: The caller verified the component and aggregate callbacks.
    unsafe { bindings::rust_helper_component_framework_component_bind(component, adev, data) }
}

fn component_unbind(component: *mut Component, adev: *mut Aggregate, data: *mut c_void) {
    // SAFETY: The caller owns one bound component of adev.
    unsafe {
        bindings::rust_helper_component_framework_component_unbind(component, adev, data);
    }
}

fn match_compare_simple(match_: *mut Match, index: usize, dev: *mut Device) -> c_int {
    // SAFETY: The caller supplies a live match and entry index.
    unsafe { bindings::rust_helper_component_framework_match_compare_simple(match_, index, dev) }
}

fn match_compare_typed(
    match_: *mut Match,
    index: usize,
    dev: *mut Device,
    subcomponent: c_int,
) -> c_int {
    // SAFETY: The caller supplies a live match and entry index.
    unsafe {
        bindings::rust_helper_component_framework_match_compare_typed(
            match_,
            index,
            dev,
            subcomponent,
        )
    }
}

fn match_release(match_: *mut Match, index: usize, parent: *mut Device) {
    // SAFETY: Final release owns all entries in the live match.
    unsafe {
        bindings::rust_helper_component_framework_match_release(match_, index, parent);
    }
}

fn device_match_of_node(dev: *mut Device, data: *mut c_void) -> c_int {
    // SAFETY: The helper uses the retained device and firmware-node rules.
    unsafe { bindings::rust_helper_component_framework_device_match_of_node(dev, data) }
}

fn of_node_put(data: *mut c_void) {
    // SAFETY: The caller transfers one firmware-node reference.
    unsafe { bindings::rust_helper_component_framework_of_node_put(data) };
}

fn device_match_name(dev: *mut Device, name: *mut c_void) -> c_int {
    // SAFETY: The caller supplies a live device and optional name.
    unsafe { bindings::rust_helper_component_framework_device_match_name(dev, name) }
}

fn log_adding(dev: *mut Device, ops: *const ComponentOps) {
    // SAFETY: The caller supplies the device and component operations.
    unsafe { bindings::rust_helper_component_framework_log_adding(dev, ops) };
}

fn log_master_try(parent: *mut Device) {
    // SAFETY: The aggregate parent is live.
    unsafe { bindings::rust_helper_component_framework_log_master_try(parent) };
}

fn log_master_lookup(parent: *mut Device, index: usize) {
    // SAFETY: The aggregate parent is live.
    unsafe {
        bindings::rust_helper_component_framework_log_master_lookup(parent, index);
    }
}

fn log_master_found(parent: *mut Device, component: *mut Component) {
    // SAFETY: The caller supplies live parent and component objects.
    unsafe {
        bindings::rust_helper_component_framework_log_master_found(parent, component);
    }
}

fn log_master_incomplete(parent: *mut Device) {
    // SAFETY: The aggregate parent is live.
    unsafe {
        bindings::rust_helper_component_framework_log_master_incomplete(parent);
    }
}

fn log_master_mismatch(parent: *mut Device, component_dev: *mut Device) {
    // SAFETY: The caller supplies live master and component devices.
    unsafe {
        bindings::rust_helper_component_framework_log_master_mismatch(parent, component_dev);
    }
}

fn log_master_bind_failed(parent: *mut Device, ret: c_int) {
    // SAFETY: The aggregate parent is live.
    unsafe {
        bindings::rust_helper_component_framework_log_master_bind_failed(parent, ret);
    }
}

fn log_component_binding(parent: *mut Device, component: *mut Component) {
    // SAFETY: The caller supplies live parent and component objects.
    unsafe {
        bindings::rust_helper_component_framework_log_component_binding(parent, component);
    }
}

fn log_component_bound(parent: *mut Device, component: *mut Component) {
    // SAFETY: The caller supplies live bound parent and component objects.
    unsafe {
        bindings::rust_helper_component_framework_log_component_bound(parent, component);
    }
}

fn log_component_bind_failed(parent: *mut Device, component: *mut Component, ret: c_int) {
    // SAFETY: The caller supplies live parent and component objects.
    unsafe {
        bindings::rust_helper_component_framework_log_component_bind_failed(parent, component, ret);
    }
}

fn log_component_unbinding(parent: *mut Device, component: *mut Component) {
    // SAFETY: The caller supplies live parent and component objects.
    unsafe {
        bindings::rust_helper_component_framework_log_component_unbinding(parent, component);
    }
}

/// Releases all match data callbacks and the retained comparison array.
///
/// # Safety
///
/// `parent` and `res` are delivered by devres, and `res` must identify one
/// live component match allocation.
#[no_mangle]
unsafe extern "C" fn component_match_devres_release(parent: *mut Device, res: *mut c_void) {
    let match_ = res.cast::<Match>();
    // SAFETY: Devres transfers one live match allocation to this callback.
    let num = unsafe { (*match_).num };
    for index in 0..num {
        match_release(match_, index, parent);
    }
    match_free_compare(match_);
}

/// Resizes one match array.
///
/// # Safety
///
/// `match_` must be a live match allocation.
unsafe fn resize_match(match_: *mut Match, num: usize) -> c_int {
    if check_stage(Stage::MatchResize) {
        return ENOMEM;
    }
    match_resize(match_, num)
}

/// Adds one comparison entry to a match list.
///
/// # Safety
///
/// `parent` and `matchptr` must be live, and every non-null callback must
/// satisfy the component callback ABI.
unsafe fn match_add(
    parent: *mut Device,
    matchptr: *mut *mut Match,
    release: Release,
    compare: Compare,
    compare_typed: CompareTyped,
    data: *mut c_void,
) {
    if match_is_error(matchptr) {
        return;
    }

    // SAFETY: The caller supplies an initialized pointer slot.
    let mut match_ = unsafe { *matchptr };
    if match_.is_null() {
        if check_stage(Stage::MatchAlloc) {
            match_set_error(matchptr, ENOMEM as c_long);
            return;
        }
        match_ = match_alloc(Some(component_match_devres_release));
        if match_.is_null() {
            match_set_error(matchptr, ENOMEM as c_long);
            return;
        }
        match_devres_add(parent, match_);
        // SAFETY: The new allocation is published through the caller's slot.
        unsafe { *matchptr = match_ };
    }

    // SAFETY: The caller holds one live match allocation.
    let (alloc, num) = unsafe { ((*match_).alloc, (*match_).num) };
    if num == alloc {
        // SAFETY: `match_` is one live match allocation.
        let ret = unsafe { resize_match(match_, alloc.saturating_add(16)) };
        if ret != 0 {
            match_set_error(matchptr, ret as c_long);
            return;
        }
    }

    if check_stage(Stage::MatchEntry) {
        match_set_error(matchptr, ENOMEM as c_long);
        return;
    }

    // SAFETY: Match capacity was checked above and num is the next free slot.
    let entry = unsafe { (*match_).compare.add(num) };
    // SAFETY: The caller owns the unpublished entry slot.
    unsafe {
        (*entry).data = data;
        (*entry).compare = compare;
        (*entry).compare_typed = compare_typed;
        (*entry).release = release;
        (*entry).component = core::ptr::null_mut();
        (*entry).duplicate = false;
        (*match_).num += 1;
    }
}

fn aggregate_find(parent: *mut Device, ops: *const MasterOps) -> *mut Aggregate {
    let mut adev = aggregate_first();
    while !adev.is_null() {
        // SAFETY: The caller holds the component mutex and adev is live.
        let matches = unsafe { (*adev).parent == parent && (ops.is_null() || (*adev).ops == ops) };
        if matches {
            return adev;
        }
        adev = aggregate_next(adev);
    }
    core::ptr::null_mut()
}

/// Finds one available component for a match entry.
///
/// # Safety
///
/// The caller holds the component mutex, `adev` is among the aggregate list
/// entries, and its match array is live.
unsafe fn find_component(adev: *mut Aggregate, index: usize) -> *mut Component {
    let mut component = component_first();
    while !component.is_null() {
        // SAFETY: The component list is locked and component is live.
        let usable = unsafe { (*component).adev.is_null() || (*component).adev == adev };
        if usable {
            // SAFETY: The aggregate and component device are live.
            let (match_, dev) = unsafe { ((*adev).match_, (*component).dev) };
            if match_compare_simple(match_, index, dev) != 0 {
                return component;
            }
            // SAFETY: The component retains the published type identifier.
            let subcomponent = unsafe { (*component).subcomponent };
            if match_compare_typed(match_, index, dev, subcomponent) != 0 {
                return component;
            }
        }
        component = component_next(component);
    }
    core::ptr::null_mut()
}

/// Attaches all available components to an aggregate match.
///
/// # Safety
///
/// The caller holds the component mutex and `adev` and its match allocation
/// must remain live for the duration of the scan.
unsafe fn find_components(adev: *mut Aggregate) -> c_int {
    if check_stage(Stage::MasterSearch) {
        return ENOMEM;
    }

    // SAFETY: The aggregate and its match are live under the mutex.
    let (match_, parent) = unsafe { ((*adev).match_, (*adev).parent) };
    // SAFETY: The match owns a fixed number of live comparison entries.
    let num = unsafe { (*match_).num };
    let mut index = 0;
    while index < num {
        log_master_lookup(parent, index);
        // SAFETY: The index is below the published match count.
        let entry = unsafe { (*match_).compare.add(index) };
        // SAFETY: The caller holds the mutex that protects match entries.
        let existing = unsafe { (*entry).component };
        if existing.is_null() {
            // SAFETY: This scan owns admission of the empty match entry.
            let component = unsafe { find_component(adev, index) };
            if component.is_null() {
                return ENXIO;
            }
            log_master_found(parent, component);
            // SAFETY: The caller owns publication of this match entry.
            unsafe {
                (*entry).duplicate = !(*component).adev.is_null();
                (*entry).component = component;
                (*component).adev = adev;
            }
        }
        index += 1;
    }
    0
}

/// Removes one component from every aggregate match that still names it.
///
/// # Safety
///
/// The caller holds the component mutex, `component` must not be published
/// after this function returns, and all aggregate matches remain live.
unsafe fn detach_component(component: *mut Component) {
    let mut adev = aggregate_first();
    while !adev.is_null() {
        // SAFETY: The aggregate list and match remain live under the mutex.
        let (match_, num) = unsafe { ((*adev).match_, (*(*adev).match_).num) };
        for index in 0..num {
            // SAFETY: The index is below the published match count.
            let entry = unsafe { (*match_).compare.add(index) };
            // SAFETY: Removal owns clearing stale match ownership.
            if unsafe { (*entry).component == component } {
                // SAFETY: The caller owns the unpublished entry slot.
                unsafe {
                    (*entry).component = core::ptr::null_mut();
                    (*entry).duplicate = false;
                }
            }
        }
        // SAFETY: The caller owns clearing the component's aggregate pointer.
        unsafe {
            if (*component).adev == adev {
                (*component).adev = core::ptr::null_mut();
            }
        }
        adev = aggregate_next(adev);
    }
    // SAFETY: The caller owns clearing any remaining aggregate pointer.
    unsafe { (*component).adev = core::ptr::null_mut() };
}

/// Destroys one registered aggregate and clears all component ownership.
///
/// # Safety
///
/// The caller holds the component mutex and exclusively owns teardown of a
/// registered `adev`.
unsafe fn free_aggregate_device(adev: *mut Aggregate) {
    debugfs_del(adev);
    aggregate_list_del(adev);

    // SAFETY: Teardown owns the match association while the mutex is held.
    let match_ = unsafe { (*adev).match_ };
    if !match_.is_null() {
        // SAFETY: The match remains owned by its devres parent after teardown.
        let num = unsafe { (*match_).num };
        for index in 0..num {
            // SAFETY: The index is below the published match count.
            let entry = unsafe { (*match_).compare.add(index) };
            // SAFETY: Clearing stale ownership makes match reuse safe.
            let component = unsafe { (*entry).component };
            if !component.is_null() {
                // SAFETY: Teardown owns clearing stale ownership.
                unsafe {
                    if (*component).adev == adev {
                        (*component).adev = core::ptr::null_mut();
                    }
                    (*entry).component = core::ptr::null_mut();
                    (*entry).duplicate = false;
                }
            }
        }
    }
    aggregate_free(adev);
}

/// Starts one aggregate bring-up transaction.
///
/// # Safety
///
/// The caller holds the component mutex, `adev` is registered, and an optional
/// `component` must identify the newly added component that requested bring-up.
unsafe fn try_to_bring_up_aggregate_device(
    adev: *mut Aggregate,
    component: *mut Component,
) -> c_int {
    // SAFETY: The aggregate parent and match are live under the mutex.
    let parent = unsafe { (*adev).parent };
    log_master_try(parent);

    // SAFETY: The component list and aggregate are protected by the mutex.
    let search = unsafe { find_components(adev) };
    if search == ENXIO {
        log_master_incomplete(parent);
        return 0;
    }
    if search != 0 {
        return search;
    }

    if !component.is_null() {
        // SAFETY: The newly added component is live under the mutex.
        if unsafe { (*component).adev } != adev {
            // SAFETY: The component device remains live.
            log_master_mismatch(parent, unsafe { (*component).dev });
            return 0;
        }
    }

    let group_opened = if check_stage(Stage::MasterGroup) {
        false
    } else {
        devres_open_group(parent, adev.cast::<c_void>())
    };
    if !group_opened {
        return ENOMEM;
    }

    let ret = if check_stage(Stage::MasterBind) {
        ENOMEM
    } else {
        master_bind(adev)
    };
    if ret < 0 {
        devres_release_group(parent, core::ptr::null_mut());
        if ret != EPROBE_DEFER {
            log_master_bind_failed(parent, ret);
        }
        return ret;
    }

    devres_close_group(parent, core::ptr::null_mut());
    // SAFETY: Successful master bind publishes this aggregate as bound.
    unsafe { (*adev).bound = true };
    1
}

/// Tries all unbound aggregates in registration order.
///
/// # Safety
///
/// The caller holds the component mutex and every listed aggregate remains
/// live for the duration of the traversal.
unsafe fn try_to_bring_up_masters(component: *mut Component) -> c_int {
    if check_stage(Stage::MasterTry) {
        return ENOMEM;
    }

    let mut ret = 0;
    let mut adev = aggregate_first();
    while !adev.is_null() {
        // SAFETY: The aggregate list is locked and adev remains live.
        if unsafe { !(*adev).bound } {
            // SAFETY: The component is live and this mutex owns bring-up.
            ret = unsafe { try_to_bring_up_aggregate_device(adev, component) };
            if ret != 0 {
                break;
            }
        }
        adev = aggregate_next(adev);
    }
    ret
}

/// Takes down one bound aggregate.
///
/// # Safety
///
/// The caller holds the component mutex and exclusively owns whether `adev`
/// is taken down.
unsafe fn take_down_aggregate_device(adev: *mut Aggregate) -> bool {
    // SAFETY: The caller holds the mutex and adev is a live aggregate.
    if !unsafe { (*adev).bound } {
        return true;
    }
    if check_stage(Stage::MasterUnbind) {
        return false;
    }

    master_unbind(adev);
    if consume_unbind_blocked() {
        return false;
    }

    // SAFETY: The aggregate parent and opened group remain live.
    let parent = unsafe { (*adev).parent };
    devres_release_group(parent, adev.cast::<c_void>());
    // SAFETY: The completed master unbind releases aggregate state.
    unsafe { (*adev).bound = false };
    true
}

/// Unbinds one component, including its device-local devres group.
///
/// # Safety
///
/// The caller holds the component mutex and `component` must be one matched,
/// non-duplicate component of `adev`.
unsafe fn unbind_component(component: *mut Component, adev: *mut Aggregate, data: *mut c_void) {
    // SAFETY: The caller holds the component mutex.
    if unsafe { !(*component).bound } {
        warn(true);
        return;
    }

    // SAFETY: The component and aggregate remain live under the mutex.
    let parent = unsafe { (*adev).parent };
    log_component_unbinding(parent, component);
    component_unbind(component, adev, data);
    // SAFETY: Operations of the old component binding are now complete.
    unsafe {
        (*component).bound = false;
        let dev = (*component).dev;
        devres_release_group(dev, component.cast::<c_void>());
    }
}

/// Binds one component inside aggregate and device devres groups.
///
/// # Safety
///
/// The caller holds the component mutex and supplies one matched component and
/// aggregate with live devices and callbacks.
unsafe fn bind_component(
    component: *mut Component,
    adev: *mut Aggregate,
    data: *mut c_void,
) -> c_int {
    // SAFETY: The aggregate parent is live and the mutex serializes groups.
    let parent = unsafe { (*adev).parent };
    let parent_opened = if check_stage(Stage::ParentGroup) {
        false
    } else {
        devres_open_group(parent, core::ptr::null_mut())
    };
    if !parent_opened {
        return ENOMEM;
    }

    // SAFETY: The component device is live and its binding group is unused.
    let dev = unsafe { (*component).dev };
    let device_opened = if check_stage(Stage::DeviceGroup) {
        false
    } else {
        devres_open_group(dev, component.cast::<c_void>())
    };
    if !device_opened {
        devres_release_group(parent, core::ptr::null_mut());
        return ENOMEM;
    }

    log_component_binding(parent, component);
    let ret = if check_stage(Stage::ComponentBind) {
        ENOMEM
    } else {
        component_bind(component, adev, data)
    };
    if ret == 0 {
        // SAFETY: Successful bind owns the component's published state.
        unsafe { (*component).bound = true };
        devres_close_group(dev, core::ptr::null_mut());
        devres_remove_group(parent, core::ptr::null_mut());
        log_component_bound(parent, component);
    } else {
        devres_release_group(dev, core::ptr::null_mut());
        devres_release_group(parent, core::ptr::null_mut());
        if ret != EPROBE_DEFER {
            log_component_bind_failed(parent, component, ret);
        }
    }
    ret
}

/// Binds all unique components of an aggregate in match order.
///
/// # Safety
///
/// The caller holds the component mutex and `parent` must identify a live
/// registered aggregate.
unsafe fn bind_all_components(parent: *mut Device, data: *mut c_void) -> c_int {
    if !mutex_is_locked() {
        warn(true);
    }

    let adev = aggregate_find(parent, core::ptr::null());
    if adev.is_null() {
        return EINVAL;
    }

    // SAFETY: The aggregate and match are live under the mutex.
    let (match_, num) = unsafe { ((*adev).match_, (*(*adev).match_).num) };
    let mut index = 0;
    let mut ret = 0;
    while index < num {
        // SAFETY: The index is below the published match count.
        let entry = unsafe { (*match_).compare.add(index) };
        // SAFETY: The match entries remain live under the mutex.
        if unsafe { !(*entry).duplicate } {
            // SAFETY: Admission attached every non-duplicate match entry.
            let component = unsafe { (*entry).component };
            // SAFETY: The caller holds the mutex and the component is matched.
            ret = unsafe { bind_component(component, adev, data) };
            if ret != 0 {
                break;
            }
        }
        index += 1;
    }

    if ret != 0 {
        record(Stage::ComponentUnbind);
        let mut rollback = index;
        while rollback > 0 {
            rollback -= 1;
            // SAFETY: The index is below the published match count.
            let entry = unsafe { (*match_).compare.add(rollback) };
            // SAFETY: Earlier non-duplicate entries were bound successfully.
            if unsafe { !(*entry).duplicate } {
                // SAFETY: Admission attached each non-duplicate entry.
                let component = unsafe { (*entry).component };
                // SAFETY: Partial bind rollback owns each earlier binding.
                unsafe { unbind_component(component, adev, data) };
            }
        }
    }
    ret
}

/// Unbinds all unique components of an aggregate in reverse match order.
///
/// # Safety
///
/// The caller holds the component mutex and `parent` must identify a live
/// registered aggregate or no aggregate.
unsafe fn unbind_all_components(parent: *mut Device, data: *mut c_void) {
    if !mutex_is_locked() {
        warn(true);
    }

    let adev = aggregate_find(parent, core::ptr::null());
    if adev.is_null() {
        return;
    }

    let blocked = check_stage(Stage::ComponentUnbind);
    set_unbind_blocked(blocked);
    if blocked {
        return;
    }

    // SAFETY: The aggregate and match remain live under the mutex.
    let match_ = unsafe { (*adev).match_ };
    // SAFETY: The match owns a fixed number of live comparison entries.
    let mut index = unsafe { (*match_).num };
    while index > 0 {
        index -= 1;
        // SAFETY: The index is below the published match count.
        let entry = unsafe { (*match_).compare.add(index) };
        // SAFETY: Duplicate entries share an already-unbound component.
        if unsafe { !(*entry).duplicate } {
            // SAFETY: Admission attached every non-duplicate match entry.
            let component = unsafe { (*entry).component };
            // SAFETY: Reverse traversal owns every matched component binding.
            unsafe { unbind_component(component, adev, data) };
        }
    }
}

/// Adds one component under the global framework mutex.
///
/// # Safety
///
/// `dev` and `ops` must stay live until the component is deleted, and callers
/// must provide the component callback ABI.
unsafe fn add_component(dev: *mut Device, ops: *const ComponentOps, subcomponent: c_int) -> c_int {
    if check_stage(Stage::ComponentAlloc) {
        return ENOMEM;
    }

    let component = component_alloc();
    if component.is_null() {
        return ENOMEM;
    }
    // SAFETY: This new allocation exclusively owns its identity fields.
    unsafe {
        (*component).ops = ops;
        (*component).dev = dev;
        (*component).subcomponent = subcomponent;
    }
    log_adding(dev, ops);

    if check_stage(Stage::ComponentAdd) {
        component_free(component);
        return ENOMEM;
    }

    mutex_lock();
    component_list_add_tail(component);
    // SAFETY: The component is published and this call owns bring-up attempts.
    let ret = unsafe { try_to_bring_up_masters(component) };
    if ret < 0 {
        // SAFETY: Rollback owns removing the failed component from all
        // incomplete or failed aggregate matches.
        unsafe { detach_component(component) };
        component_list_del(component);
        component_free(component);
    }
    mutex_unlock();

    if ret < 0 {
        ret
    } else {
        0
    }
}

/// Removes one registered component and forces its aggregate to unbind.
///
/// # Safety
///
/// `dev` and `ops` identify the component ownership pair used at admission.
unsafe fn delete_component(dev: *mut Device, ops: *const ComponentOps) {
    let mut component = component_first();
    let mut found = core::ptr::null_mut();
    while !component.is_null() {
        // SAFETY: The component list is locked and each allocation is live.
        if unsafe { (*component).dev == dev && (*component).ops == ops } {
            found = component;
            break;
        }
        component = component_next(component);
    }

    if found.is_null() {
        mutex_unlock();
        warn(true);
        return;
    }

    // SAFETY: The found component retains its aggregate association.
    let adev = unsafe { (*found).adev };
    // SAFETY: A non-null associated aggregate remains registered under the mutex.
    if !adev.is_null() && !unsafe { take_down_aggregate_device(adev) } {
        mutex_unlock();
        return;
    }

    if check_stage(Stage::ComponentRemove) || check_stage(Stage::ComponentFree) {
        mutex_unlock();
        return;
    }

    component_list_del(found);
    // SAFETY: The component is delisted and teardown owns match cleanup.
    unsafe { detach_component(found) };
    mutex_unlock();
    component_free(found);
}

/// Registers a component match release callback.
///
/// # Safety
///
/// The caller supplies a live parent and an initialized match pointer slot.
/// All non-null callbacks must satisfy the component callback ABI.
#[export]
unsafe extern "C" fn component_match_add_release(
    parent: *mut Device,
    matchptr: *mut *mut Match,
    release: Release,
    compare: Compare,
    compare_data: *mut c_void,
) {
    // SAFETY: The caller contract supplies live match state and valid callbacks.
    unsafe {
        match_add(parent, matchptr, release, compare, None, compare_data);
    }
}

/// Registers a typed component match callback.
///
/// # Safety
///
/// The caller supplies a live parent and an initialized match pointer slot.
/// A non-null typed callback must satisfy the component callback ABI.
#[export]
unsafe extern "C" fn component_match_add_typed(
    parent: *mut Device,
    matchptr: *mut *mut Match,
    compare_typed: CompareTyped,
    compare_data: *mut c_void,
) {
    // SAFETY: The caller contract supplies live match state and a valid callback.
    unsafe {
        match_add(parent, matchptr, None, None, compare_typed, compare_data);
    }
}

/// Registers one aggregate driver and attempts immediate bring-up.
///
/// # Safety
///
/// `parent`, `ops`, and `match_` must remain live until the aggregate is
/// deleted, and match entries must carry valid callbacks.
#[export]
unsafe extern "C" fn component_master_add_with_match(
    parent: *mut Device,
    ops: *const MasterOps,
    match_: *mut Match,
) -> c_int {
    // SAFETY: The caller transfers a live match for exact-size compaction.
    let num = unsafe { (*match_).num };
    // SAFETY: The caller supplies one live match allocation.
    let ret = unsafe { resize_match(match_, num) };
    if ret != 0 {
        return ret;
    }

    if check_stage(Stage::AggregateAlloc) {
        return ENOMEM;
    }
    let adev = aggregate_alloc();
    if adev.is_null() {
        return ENOMEM;
    }
    // SAFETY: The new aggregate exclusively owns its initialization fields.
    unsafe {
        (*adev).parent = parent;
        (*adev).ops = ops;
        (*adev).match_ = match_;
    }

    if check_stage(Stage::AggregatePublish) {
        aggregate_free(adev);
        return ENOMEM;
    }

    debugfs_add(adev);
    mutex_lock();
    aggregate_list_add(adev);
    // SAFETY: The aggregate is registered and this call owns bring-up.
    let ret = unsafe { try_to_bring_up_aggregate_device(adev, core::ptr::null_mut()) };
    if ret < 0 {
        // SAFETY: Registration rollback owns destroying the failed aggregate.
        unsafe { free_aggregate_device(adev) };
    }
    mutex_unlock();

    if ret < 0 {
        ret
    } else {
        0
    }
}

/// Unregisters one aggregate driver.
///
/// # Safety
///
/// `parent` and a non-null `ops` identify one aggregate ownership pair.
#[export]
unsafe extern "C" fn component_master_del(parent: *mut Device, ops: *const MasterOps) {
    mutex_lock();
    let adev = aggregate_find(parent, ops);
    // SAFETY: A found aggregate is registered under the mutex.
    if !adev.is_null() && unsafe { take_down_aggregate_device(adev) } {
        // SAFETY: Successful take-down owns freeing the registered aggregate.
        unsafe { free_aggregate_device(adev) };
    }
    mutex_unlock();
}

/// Reports whether a registered aggregate is bound.
///
/// # Safety
///
/// `parent` and a non-null `ops` identify one live aggregate ownership pair.
#[export]
unsafe extern "C" fn component_master_is_bound(parent: *mut Device, ops: *const MasterOps) -> bool {
    mutex_lock();
    let adev = aggregate_find(parent, ops);
    let bound = if adev.is_null() {
        false
    } else {
        // SAFETY: A found aggregate remains live under the mutex.
        unsafe { (*adev).bound }
    };
    mutex_unlock();
    bound
}

/// Unbinds every component of a registered aggregate in reverse order.
///
/// # Safety
///
/// The caller must hold the component mutex, as required by
/// `component_master_ops::unbind`, and `parent` must be live.
#[export]
unsafe extern "C" fn component_unbind_all(parent: *mut Device, data: *mut c_void) {
    // SAFETY: The caller contract supplies the framework mutex context.
    unsafe { unbind_all_components(parent, data) };
}

/// Binds every unique component of a registered aggregate in match order.
///
/// # Safety
///
/// The caller must hold the component mutex, as required by
/// `component_master_ops::bind`, and `parent` must be live.
#[export]
unsafe extern "C" fn component_bind_all(parent: *mut Device, data: *mut c_void) -> c_int {
    // SAFETY: The caller contract supplies the framework mutex context.
    unsafe { bind_all_components(parent, data) }
}

/// Registers one typed component with a nonzero type identifier.
///
/// # Safety
///
/// `dev` and `ops` must remain live until component deletion.
#[export]
unsafe extern "C" fn component_add_typed(
    dev: *mut Device,
    ops: *const ComponentOps,
    subcomponent: c_int,
) -> c_int {
    if subcomponent == 0 {
        warn(true);
        return EINVAL;
    }
    // SAFETY: The caller supplies live component identity and callbacks.
    unsafe { add_component(dev, ops, subcomponent) }
}

/// Registers one untyped component.
///
/// # Safety
///
/// `dev` and `ops` must remain live until component deletion.
#[export]
unsafe extern "C" fn component_add(dev: *mut Device, ops: *const ComponentOps) -> c_int {
    // SAFETY: Untyped registration publishes zero as the type identifier.
    unsafe { add_component(dev, ops, 0) }
}

/// Unregisters one component and forces its aggregate to unbind.
///
/// # Safety
///
/// `dev` and `ops` must identify the ownership pair used at admission.
#[export]
unsafe extern "C" fn component_del(dev: *mut Device, ops: *const ComponentOps) {
    mutex_lock();
    // SAFETY: The caller owns the matching component identity.
    unsafe { delete_component(dev, ops) };
}

/// Common comparison callback for firmware-node match data.
///
/// # Safety
///
/// `data` has the firmware-node representation required by C's device match
/// interface.
#[export]
unsafe extern "C" fn component_compare_of(dev: *mut Device, data: *mut c_void) -> c_int {
    device_match_of_node(dev, data)
}

/// Common release callback for firmware-node match data.
///
/// # Safety
///
/// The caller transfers the firmware-node reference stored in `data`.
#[export]
unsafe extern "C" fn component_release_of(_dev: *mut Device, data: *mut c_void) {
    of_node_put(data);
}

/// Common comparison callback for exact device-pointer match data.
///
/// # Safety
///
/// `dev` is a live device and `data` may hold an opaque device pointer.
#[export]
unsafe extern "C" fn component_compare_dev(dev: *mut Device, data: *mut c_void) -> c_int {
    c_int::from(dev.cast::<c_void>() == data)
}

/// Common comparison callback for device-name match data.
///
/// # Safety
///
/// `dev` is live and `data` holds the C string representation expected by the
/// retained device-name comparison.
#[export]
unsafe extern "C" fn component_compare_dev_name(dev: *mut Device, data: *mut c_void) -> c_int {
    device_match_name(dev, data)
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Resets all component framework observation and failure controls.
#[export]
extern "C" fn rust_component_framework_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    for item in &TRACE {
        item.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
    CAPTURE.store(false, Ordering::Release);
    TRACE_COUNT.store(0, Ordering::Relaxed);
    UNBIND_BLOCKED.store(false, Ordering::Release);
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Enables or disables component framework trace capture.
#[export]
extern "C" fn rust_component_framework_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Returns the observation count for one component framework stage.
#[export]
extern "C" fn rust_component_framework_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Returns the number of consumed framework failures.
#[export]
extern "C" fn rust_component_framework_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Requests one failure at a component framework stage.
#[export]
extern "C" fn rust_component_framework_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Returns the number of captured framework trace entries.
#[export]
extern "C" fn rust_component_framework_state_test_trace_count() -> c_uint {
    let count = TRACE_COUNT.load(Ordering::Acquire);
    core::cmp::min(count, TRACE_LIMIT as u32)
}

#[cfg(CONFIG_COMPONENT_FRAMEWORK_STATE_KUNIT_TEST)]
/// Returns one captured component framework trace entry.
#[export]
extern "C" fn rust_component_framework_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
