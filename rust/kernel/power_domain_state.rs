// SPDX-License-Identifier: GPL-2.0-only

//! Native generic power-domain state.
//!
//! Rust owns device admission, rollback, CPU-mask propagation, subdomain
//! linkage, domain removal, wakeup and hardware-mode state, runtime-always-on
//! state, and synchronous suspend and resume hierarchy ordering. C retains the
//! shared layouts, locks, allocators, device-model, QoS, OPP, callback,
//! debugfs, workqueue, counter, and logging primitives.

use crate::bindings;
use crate::ffi::c_int;
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use macros::export;

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Device = bindings::device;
type Domain = bindings::generic_pm_domain;
type DomainData = bindings::generic_pm_domain_data;
type Link = bindings::gpd_link;
type ListHead = bindings::list_head;
type Ktime = bindings::ktime_t;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const SINGLE_DEPTH_NESTING: u32 = 1;

const GENPD_STATE_ON: bindings::gpd_status = bindings::gpd_status_GENPD_STATE_ON;
const GENPD_STATE_OFF: bindings::gpd_status = bindings::gpd_status_GENPD_STATE_OFF;
const KTIME_MAX: Ktime = Ktime::MAX;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    DeviceData = 0,
    DeviceAttach = 1,
    DeviceCpuMask = 2,
    DevicePublish = 3,
    DeviceQos = 4,
    LinkAlloc = 5,
    LinkAdmission = 6,
    LinkPublish = 7,
    LinkCounter = 8,
    RemoveQos = 9,
    DomainCleanup = 10,
    WakeupPublish = 11,
    HwmodeCallback = 12,
    HwmodePublish = 13,
    SyncOffGate = 14,
    SyncOffPower = 15,
    SyncOnParent = 16,
    SyncOnPower = 17,
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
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

#[cfg(not(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn check_stage(stage: Stage) -> bool {
    record(stage);
    stage_failure(stage)
}

fn invalid_genpd(genpd: *mut Domain) -> bool {
    // SAFETY: The helper only inspects the pointer encoding.
    unsafe { bindings::rust_helper_power_domain_is_err_or_null(genpd.cast()) }
}

fn invalid_device(dev: *mut Device) -> bool {
    // SAFETY: The helper only inspects the pointer encoding.
    unsafe { bindings::rust_helper_power_domain_is_err_or_null(dev.cast()) }
}

fn dev_to_domain_safe(dev: *mut Device) -> *mut Domain {
    // SAFETY: The C primitive validates the live device and PM-domain pointer.
    unsafe { bindings::rust_helper_power_domain_dev_to_safe(dev) }
}

fn device_data(dev: *mut Device) -> *mut DomainData {
    // SAFETY: The helper validates the device subsystem pointer before cast.
    unsafe { bindings::rust_helper_power_domain_dev_data(dev) }
}

fn domain_is_on(genpd: *mut Domain) -> bool {
    // SAFETY: The caller holds a live domain or its lock.
    unsafe { (*genpd).status == GENPD_STATE_ON }
}

fn set_domain_on(genpd: *mut Domain) {
    // SAFETY: The caller owns the unlocked status transition.
    unsafe { (*genpd).status = GENPD_STATE_ON };
}

fn set_domain_off(genpd: *mut Domain) {
    // SAFETY: The caller owns the unlocked status transition.
    unsafe { (*genpd).status = GENPD_STATE_OFF };
}

fn global_lock() {
    // SAFETY: The caller enters one global genpd-list critical section.
    unsafe { bindings::rust_helper_power_domain_global_lock() };
}

fn global_unlock() {
    // SAFETY: The caller holds the global genpd-list mutex.
    unsafe { bindings::rust_helper_power_domain_global_unlock() };
}

fn lock_domain(genpd: *mut Domain) {
    // SAFETY: The domain has initialized lock operations and remains live.
    unsafe { bindings::rust_helper_power_domain_lock(genpd) };
}

fn lock_domain_nested(genpd: *mut Domain, depth: u32) {
    // SAFETY: The caller follows the genpd parent-before-child lock order.
    unsafe { bindings::rust_helper_power_domain_lock_nested(genpd, depth as c_int) };
}

fn unlock_domain(genpd: *mut Domain) {
    // SAFETY: The caller acquired the same domain lock.
    unsafe { bindings::rust_helper_power_domain_unlock(genpd) };
}

fn is_cpu_domain(genpd: *mut Domain) -> bool {
    // SAFETY: The caller supplies one live domain.
    unsafe { bindings::rust_helper_power_domain_is_cpu_domain(genpd) }
}

fn is_irq_safe(genpd: *mut Domain) -> bool {
    // SAFETY: The caller supplies one live domain.
    unsafe { bindings::rust_helper_power_domain_is_irq_safe(genpd) }
}

fn is_always_on(genpd: *mut Domain) -> bool {
    // SAFETY: The caller supplies one live domain.
    unsafe { bindings::rust_helper_power_domain_is_always_on(genpd) }
}

fn get_cpu(genpd: *mut Domain, dev: *mut Device) -> c_int {
    // SAFETY: The caller supplies live domain and base-device pointers.
    unsafe { bindings::rust_helper_power_domain_get_cpu(genpd, dev) }
}

fn set_cpumask(genpd: *mut Domain, cpu: c_int) {
    // SAFETY: A CPU domain owns an allocated genpd CPU mask.
    unsafe { bindings::rust_helper_power_domain_set_cpumask(genpd, cpu) };
}

fn clear_cpumask(genpd: *mut Domain, cpu: c_int) {
    // SAFETY: A CPU domain owns an allocated genpd CPU mask.
    unsafe { bindings::rust_helper_power_domain_clear_cpumask(genpd, cpu) };
}

fn link_alloc() -> *mut Link {
    // SAFETY: The helper allocates the retained gpd_link layout.
    unsafe { bindings::rust_helper_power_domain_link_alloc() }
}

fn link_free(link: *mut Link) {
    // SAFETY: The caller owns unlinked link storage.
    unsafe { bindings::rust_helper_power_domain_link_free(link) };
}

fn list_add_tail(new: *mut ListHead, head: *mut ListHead) {
    // SAFETY: Both nodes belong to retained list layouts under the domain lock.
    unsafe { bindings::rust_helper_power_domain_list_add_tail(new, head) };
}

fn list_del(entry: *mut ListHead) {
    // SAFETY: The caller holds the lock protecting a linked list node.
    unsafe { bindings::rust_helper_power_domain_list_del(entry) };
}

fn list_del_init(entry: *mut ListHead) {
    // SAFETY: The caller holds the lock protecting a linked list node.
    unsafe { bindings::rust_helper_power_domain_list_del_init(entry) };
}

fn list_empty(head: *mut ListHead) -> bool {
    // SAFETY: The caller supplies a live list head under its protecting lock.
    unsafe { bindings::rust_helper_power_domain_list_empty(head) }
}

fn parent_link_first(genpd: *mut Domain) -> *mut Link {
    // SAFETY: The caller holds the domain lock for the parent-link list.
    unsafe { bindings::rust_helper_power_domain_parent_link_first(genpd) }
}

fn parent_link_next(link: *mut Link) -> *mut Link {
    // SAFETY: The caller retains a linked entry while advancing the parent list.
    unsafe { bindings::rust_helper_power_domain_parent_link_next(link) }
}

fn child_link_first(genpd: *mut Domain) -> *mut Link {
    // SAFETY: The caller holds the domain lock for the child-link list.
    unsafe { bindings::rust_helper_power_domain_child_link_first(genpd) }
}

fn child_link_next(link: *mut Link) -> *mut Link {
    // SAFETY: The caller retains a linked entry while advancing the child list.
    unsafe { bindings::rust_helper_power_domain_child_link_next(link) }
}

fn sd_count(genpd: *mut Domain) -> c_int {
    // SAFETY: The helper performs one atomic read of the retained count.
    unsafe { bindings::rust_helper_power_domain_sd_count_read(genpd) }
}

fn sd_count_inc(genpd: *mut Domain) {
    // SAFETY: The caller holds a live parent domain with atomic count storage.
    unsafe { bindings::rust_helper_power_domain_sd_count_inc(genpd) };
}

fn sd_count_dec(genpd: *mut Domain) -> bool {
    // SAFETY: The caller releases one live subdomain's parent count.
    unsafe { bindings::rust_helper_power_domain_sd_count_dec(genpd) }
}

fn alloc_dev_data(dev: *mut Device, has_governor: bool) -> (*mut DomainData, c_int) {
    let mut data = core::ptr::null_mut();
    // SAFETY: The helper allocates and publishes one device's retained data.
    let ret =
        unsafe { bindings::rust_helper_power_domain_alloc_dev_data(dev, has_governor, &mut data) };
    (data, ret)
}

fn free_dev_data(dev: *mut Device, data: *mut DomainData) {
    // SAFETY: The caller owns the attached data and has cleared its publication.
    unsafe { bindings::rust_helper_power_domain_free_dev_data(dev, data) };
}

fn qos_add(dev: *mut Device, data: *mut DomainData) -> c_int {
    // SAFETY: The caller transferred one live device-data notifier.
    unsafe { bindings::rust_helper_power_domain_qos_add(dev, data) }
}

fn qos_remove(dev: *mut Device, data: *mut DomainData) -> c_int {
    // SAFETY: The caller owns a device-data notifier eligible for removal.
    unsafe { bindings::rust_helper_power_domain_qos_remove(dev, data) }
}

fn set_device_domain(dev: *mut Device, genpd: *mut Domain) {
    // SAFETY: The caller publishes or clears one validated domain association.
    unsafe { bindings::rust_helper_power_domain_set_device_domain(dev, genpd) };
}

fn has_attach_dev(genpd: *mut Domain) -> bool {
    // SAFETY: The helper reads one callback pointer in a live domain.
    unsafe { bindings::rust_helper_power_domain_has_attach_dev(genpd) }
}

fn call_attach_dev(genpd: *mut Domain, dev: *mut Device) -> c_int {
    // SAFETY: The presence check established a non-null callback.
    unsafe { bindings::rust_helper_power_domain_call_attach_dev(genpd, dev) }
}

fn has_detach_dev(genpd: *mut Domain) -> bool {
    // SAFETY: The helper reads one callback pointer in a live domain.
    unsafe { bindings::rust_helper_power_domain_has_detach_dev(genpd) }
}

fn call_detach_dev(genpd: *mut Domain, dev: *mut Device) {
    // SAFETY: The presence check established a non-null callback.
    unsafe { bindings::rust_helper_power_domain_call_detach_dev(genpd, dev) };
}

fn has_get_hwmode_dev(genpd: *mut Domain) -> bool {
    // SAFETY: The helper reads one callback pointer in a live domain.
    unsafe { bindings::rust_helper_power_domain_has_get_hwmode_dev(genpd) }
}

fn call_get_hwmode_dev(genpd: *mut Domain, dev: *mut Device) -> bool {
    // SAFETY: The presence check established a non-null callback.
    unsafe { bindings::rust_helper_power_domain_call_get_hwmode_dev(genpd, dev) }
}

fn has_set_hwmode_dev(genpd: *mut Domain) -> bool {
    // SAFETY: The helper reads one callback pointer in a live domain.
    unsafe { bindings::rust_helper_power_domain_has_set_hwmode_dev(genpd) }
}

fn call_set_hwmode_dev(genpd: *mut Domain, dev: *mut Device, enable: bool) -> c_int {
    // SAFETY: The presence check established a non-null callback.
    unsafe { bindings::rust_helper_power_domain_call_set_hwmode_dev(genpd, dev, enable) }
}

fn has_system_power_down_ok(genpd: *mut Domain) -> bool {
    // SAFETY: The helper reads the retained governor callback pointer.
    unsafe { bindings::rust_helper_power_domain_has_system_power_down_ok(genpd) }
}

fn call_system_power_down_ok(genpd: *mut Domain) -> bool {
    // SAFETY: The presence check established a non-null governor callback.
    unsafe { bindings::rust_helper_power_domain_call_system_power_down_ok(genpd) }
}

fn power_off_callback(genpd: *mut Domain) -> c_int {
    // SAFETY: The caller owns a live domain transition under its lock.
    unsafe { bindings::rust_helper_power_domain_power_off(genpd) }
}

fn power_on_callback(genpd: *mut Domain) -> c_int {
    // SAFETY: The caller owns a live domain transition under its lock.
    unsafe { bindings::rust_helper_power_domain_power_on(genpd) }
}

fn debug_remove(genpd: *mut Domain) {
    // SAFETY: The domain has already left the registered global list.
    unsafe { bindings::rust_helper_power_domain_debug_remove(genpd) };
}

fn cancel_work(genpd: *mut Domain) {
    // SAFETY: The domain no longer accepts power-off work.
    unsafe { bindings::rust_helper_power_domain_cancel_work(genpd) };
}

fn free_domain_data(genpd: *mut Domain) {
    // SAFETY: The caller has removed every association and repaired debugfs/work.
    unsafe { bindings::rust_helper_power_domain_free_domain_data(genpd) };
}

fn warn(condition: bool) {
    // SAFETY: The diagnostic helper checks one boolean condition.
    unsafe { bindings::rust_helper_power_domain_warn(condition) };
}

fn log_add_device(dev: *mut Device) {
    // SAFETY: The caller supplies one live device for a diagnostic.
    unsafe { bindings::rust_helper_power_domain_log_add_device(dev) };
}

fn log_remove_device(dev: *mut Device) {
    // SAFETY: The caller supplies one live device for a diagnostic.
    unsafe { bindings::rust_helper_power_domain_log_remove_device(dev) };
}

fn log_subdomain_irq(genpd: *mut Domain, subdomain: *mut Domain) {
    // SAFETY: Both live domains supply retained identity strings.
    unsafe { bindings::rust_helper_power_domain_log_subdomain_irq(genpd, subdomain) };
}

fn log_subdomain_busy(genpd: *mut Domain, subdomain: *mut Domain) {
    // SAFETY: Both live domains supply retained identity strings.
    unsafe { bindings::rust_helper_power_domain_log_subdomain_busy(genpd, subdomain) };
}

fn log_domain_provider(genpd: *mut Domain) {
    // SAFETY: The domain supplies one retained device name.
    unsafe { bindings::rust_helper_power_domain_log_domain_provider(genpd) };
}

fn log_domain_busy(genpd: *mut Domain) {
    // SAFETY: The domain supplies one retained device name.
    unsafe { bindings::rust_helper_power_domain_log_domain_busy(genpd) };
}

fn log_domain_removed(genpd: *mut Domain) {
    // SAFETY: The domain still supplies one retained device name.
    unsafe { bindings::rust_helper_power_domain_log_domain_removed(genpd) };
}

fn update_cpumask(genpd: *mut Domain, cpu: c_int, set: bool, depth: u32) {
    if !is_cpu_domain(genpd) {
        return;
    }

    let mut link = child_link_first(genpd);
    while !link.is_null() {
        let next = child_link_next(link);
        // SAFETY: A published link retains its parent pointer.
        let parent = unsafe { (*link).parent };
        lock_domain_nested(parent, depth + 1);
        update_cpumask(parent, cpu, set, depth + 1);
        unlock_domain(parent);
        link = next;
    }

    if set {
        set_cpumask(genpd, cpu);
    } else {
        clear_cpumask(genpd, cpu);
    }
}

fn update_cpumask_if_cpu(genpd: *mut Domain, cpu: c_int, set: bool) {
    if cpu >= 0 {
        update_cpumask(genpd, cpu, set, 0);
    }
}

fn rollback_published_device(genpd: *mut Domain, dev: *mut Device, data: *mut DomainData) {
    // SAFETY: The data contains the CPU assigned during this admission.
    let cpu = unsafe { (*data).cpu };
    lock_domain(genpd);
    update_cpumask_if_cpu(genpd, cpu, false);
    // SAFETY: The domain lock protects live domain and device-data fields.
    unsafe {
        if (*genpd).device_count != 0 {
            (*genpd).device_count -= 1;
        }
        if !(*genpd).gd.is_null() {
            (*(*genpd).gd).max_off_time_changed = true;
        }
        list_del_init(&mut (*data).base.list_node);
    }
    unlock_domain(genpd);
    set_device_domain(dev, core::ptr::null_mut());
    if has_detach_dev(genpd) {
        call_detach_dev(genpd, dev);
    }
    free_dev_data(dev, data);
}

fn add_device_locked(genpd: *mut Domain, dev: *mut Device, base_dev: *mut Device) -> c_int {
    if invalid_genpd(genpd) || invalid_device(dev) {
        return EINVAL;
    }

    log_add_device(dev);
    if check_stage(Stage::DeviceData) {
        return EIO;
    }

    // SAFETY: `genpd` is a live domain supplied under the global mutex.
    let has_governor = unsafe { !(*genpd).gd.is_null() };
    let (data, ret) = alloc_dev_data(dev, has_governor);
    if ret != 0 {
        return ret;
    }

    let cpu = get_cpu(genpd, base_dev);
    // SAFETY: Allocation returned live device data retained by this call.
    unsafe {
        (*data).cpu = cpu;
        (*data).hw_mode = if has_get_hwmode_dev(genpd) {
            call_get_hwmode_dev(genpd, dev)
        } else {
            false
        };
    }

    if check_stage(Stage::DeviceAttach) {
        free_dev_data(dev, data);
        return EIO;
    }
    if has_attach_dev(genpd) {
        let attach_ret = call_attach_dev(genpd, dev);
        if attach_ret != 0 {
            free_dev_data(dev, data);
            return attach_ret;
        }
    }

    if check_stage(Stage::DeviceCpuMask) {
        if has_detach_dev(genpd) {
            call_detach_dev(genpd, dev);
        }
        free_dev_data(dev, data);
        return EIO;
    }

    lock_domain(genpd);
    update_cpumask_if_cpu(genpd, cpu, true);
    if check_stage(Stage::DevicePublish) {
        update_cpumask_if_cpu(genpd, cpu, false);
        unlock_domain(genpd);
        if has_detach_dev(genpd) {
            call_detach_dev(genpd, dev);
        }
        free_dev_data(dev, data);
        return EIO;
    }

    // SAFETY: The domain lock protects live domain and data publication fields.
    unsafe {
        (*genpd).device_count += 1;
        if !(*genpd).gd.is_null() {
            (*(*genpd).gd).max_off_time_changed = true;
        }
        list_add_tail(&mut (*data).base.list_node, &mut (*genpd).dev_list);
    }
    unlock_domain(genpd);
    set_device_domain(dev, genpd);

    if check_stage(Stage::DeviceQos) {
        rollback_published_device(genpd, dev, data);
        return EIO;
    }

    let qos_ret = qos_add(dev, data);
    if qos_ret != 0 {
        rollback_published_device(genpd, dev, data);
        return qos_ret;
    }

    0
}

fn remove_device(genpd: *mut Domain, dev: *mut Device) -> c_int {
    if invalid_genpd(genpd) || invalid_device(dev) {
        return EINVAL;
    }

    log_remove_device(dev);
    let data = device_data(dev);
    if data.is_null() {
        return EINVAL;
    }

    if check_stage(Stage::RemoveQos) {
        return EIO;
    }
    qos_remove(dev, data);

    lock_domain(genpd);
    // SAFETY: The domain lock protects the live domain's prepared count.
    if unsafe { (*genpd).prepared_count > 0 } {
        unlock_domain(genpd);
        qos_add(dev, data);
        return EAGAIN;
    }

    // SAFETY: The live device retains the domain data until this call releases it.
    let cpu = unsafe { (*data).cpu };
    update_cpumask_if_cpu(genpd, cpu, false);
    // SAFETY: The domain lock protects live domain and data list state.
    unsafe {
        if (*genpd).device_count != 0 {
            (*genpd).device_count -= 1;
        } else {
            warn(true);
        }
        if !(*genpd).gd.is_null() {
            (*(*genpd).gd).max_off_time_changed = true;
        }
        list_del_init(&mut (*data).base.list_node);
    }
    unlock_domain(genpd);

    set_device_domain(dev, core::ptr::null_mut());
    if has_detach_dev(genpd) {
        call_detach_dev(genpd, dev);
    }
    free_dev_data(dev, data);
    0
}

fn add_subdomain_locked(genpd: *mut Domain, subdomain: *mut Domain) -> c_int {
    if invalid_genpd(genpd) || invalid_genpd(subdomain) || genpd == subdomain {
        return EINVAL;
    }

    if !is_irq_safe(genpd) && is_irq_safe(subdomain) {
        log_subdomain_irq(genpd, subdomain);
        return EINVAL;
    }

    if check_stage(Stage::LinkAlloc) {
        return EIO;
    }
    let link = link_alloc();
    if link.is_null() {
        return ENOMEM;
    }

    if check_stage(Stage::LinkAdmission) {
        link_free(link);
        return EIO;
    }

    lock_domain(subdomain);
    lock_domain_nested(genpd, SINGLE_DEPTH_NESTING);

    if !domain_is_on(genpd) && domain_is_on(subdomain) {
        unlock_domain(genpd);
        unlock_domain(subdomain);
        link_free(link);
        return EINVAL;
    }

    let mut current = parent_link_first(genpd);
    while !current.is_null() {
        // SAFETY: Both domain locks protect every retained parent-link field.
        let duplicate = unsafe { (*current).child == subdomain && (*current).parent == genpd };
        if duplicate {
            unlock_domain(genpd);
            unlock_domain(subdomain);
            link_free(link);
            return EINVAL;
        }
        current = parent_link_next(current);
    }

    if check_stage(Stage::LinkPublish) {
        unlock_domain(genpd);
        unlock_domain(subdomain);
        link_free(link);
        return EIO;
    }

    // SAFETY: The new link and live domains are exclusive under both domain locks.
    unsafe {
        (*link).parent = genpd;
        list_add_tail(&mut (*link).parent_node, &mut (*genpd).parent_links);
        (*link).child = subdomain;
        list_add_tail(&mut (*link).child_node, &mut (*subdomain).child_links);
    }

    if check_stage(Stage::LinkCounter) {
        // SAFETY: Both link endpoints were published while both locks remain held.
        unsafe {
            list_del(&mut (*link).child_node);
            list_del(&mut (*link).parent_node);
        }
        unlock_domain(genpd);
        unlock_domain(subdomain);
        link_free(link);
        return EIO;
    }

    if domain_is_on(subdomain) {
        sd_count_inc(genpd);
    }
    unlock_domain(genpd);
    unlock_domain(subdomain);
    0
}

fn remove_subdomain_locked(genpd: *mut Domain, subdomain: *mut Domain) -> c_int {
    if invalid_genpd(genpd) || invalid_genpd(subdomain) {
        return EINVAL;
    }

    lock_domain(subdomain);
    lock_domain_nested(genpd, SINGLE_DEPTH_NESTING);

    // SAFETY: The subdomain and parent locks protect both checked domain fields.
    unsafe {
        if !list_empty(&mut (*subdomain).parent_links) || (*subdomain).device_count != 0 {
            unlock_domain(genpd);
            unlock_domain(subdomain);
            log_subdomain_busy(genpd, subdomain);
            return EBUSY;
        }
    }

    let mut found = core::ptr::null_mut();
    let mut link = parent_link_first(genpd);
    while !link.is_null() {
        // SAFETY: The parent-link list is read under both required locks.
        if unsafe { (*link).child == subdomain } {
            found = link;
            break;
        }
        link = parent_link_next(link);
    }

    if found.is_null() {
        unlock_domain(genpd);
        unlock_domain(subdomain);
        return EINVAL;
    }

    // SAFETY: Both domain locks keep the found link and both endpoints live.
    unsafe {
        list_del(&mut (*found).parent_node);
        list_del(&mut (*found).child_node);
    }
    link_free(found);
    if domain_is_on(subdomain) {
        sd_count_dec(genpd);
    }

    unlock_domain(genpd);
    unlock_domain(subdomain);
    0
}

fn remove_domain_locked(genpd: *mut Domain) -> c_int {
    if invalid_genpd(genpd) {
        return EINVAL;
    }

    lock_domain(genpd);
    // SAFETY: The domain lock protects provider state on this live domain.
    if unsafe { (*genpd).has_provider } {
        unlock_domain(genpd);
        log_domain_provider(genpd);
        return EBUSY;
    }

    // SAFETY: The domain lock protects link and device counts on this live domain.
    unsafe {
        if !list_empty(&mut (*genpd).parent_links) || (*genpd).device_count != 0 {
            unlock_domain(genpd);
            log_domain_busy(genpd);
            return EBUSY;
        }
    }

    if check_stage(Stage::DomainCleanup) {
        unlock_domain(genpd);
        return EIO;
    }

    let mut link = child_link_first(genpd);
    while !link.is_null() {
        let next = child_link_next(link);
        // SAFETY: The domain lock keeps this child link and both endpoint lists live.
        unsafe {
            list_del(&mut (*link).parent_node);
            list_del(&mut (*link).child_node);
        }
        link_free(link);
        link = next;
    }

    // SAFETY: The global list mutex and domain lock keep this node linked.
    unsafe { list_del(&mut (*genpd).gpd_list_node) };
    unlock_domain(genpd);
    debug_remove(genpd);
    cancel_work(genpd);
    free_domain_data(genpd);
    log_domain_removed(genpd);
    0
}

fn system_power_down_allows(genpd: *mut Domain) -> bool {
    if has_system_power_down_ok(genpd) {
        call_system_power_down_ok(genpd)
    } else {
        // SAFETY: Initialization guarantees at least one default power state.
        unsafe {
            let last = (*genpd).state_count - 1;
            (*genpd).state_idx = last;
        }
        true
    }
}

fn child_states_are_deepest(genpd: *mut Domain) -> bool {
    let mut link = parent_link_first(genpd);
    while !link.is_null() {
        // SAFETY: A parent link retains one live child domain.
        let child = unsafe { (*link).child };
        // SAFETY: The child's state index is read under the parent hierarchy lock.
        if unsafe { (*child).state_idx < (*child).state_count - 1 } {
            return false;
        }
        link = parent_link_next(link);
    }
    true
}

fn sync_power_off(genpd: *mut Domain, use_lock: bool, depth: u32, top_level: bool) -> c_int {
    if !domain_is_on(genpd) || is_always_on(genpd) {
        return 0;
    }

    if top_level && check_stage(Stage::SyncOffGate) {
        return EIO;
    }

    // SAFETY: The hierarchy lock protects both checked domain counters.
    unsafe {
        if (*genpd).suspended_count != (*genpd).device_count || sd_count(genpd) > 0 {
            return 0;
        }
    }
    if !child_states_are_deepest(genpd) {
        return 0;
    }
    if !system_power_down_allows(genpd) {
        return 0;
    }

    if top_level && check_stage(Stage::SyncOffPower) {
        return EIO;
    }

    if power_off_callback(genpd) != 0 {
        // SAFETY: Initialization retained a live power-state array and valid index.
        unsafe {
            let state_index = (*genpd).state_idx as usize;
            (*(*genpd).states.add(state_index)).rejected += 1;
        }
        return 0;
    }

    // SAFETY: Initialization retained a live power-state array and valid index.
    unsafe {
        let state_index = (*genpd).state_idx as usize;
        (*(*genpd).states.add(state_index)).usage += 1;
        if has_system_power_down_ok(genpd) {
            (*(*genpd).states.add(state_index)).usage_s2idle += 1;
        }
    }
    set_domain_off(genpd);

    let mut link = child_link_first(genpd);
    while !link.is_null() {
        let next = child_link_next(link);
        // SAFETY: A live child link retains its parent.
        let parent = unsafe { (*link).parent };
        sd_count_dec(parent);
        if use_lock {
            lock_domain_nested(parent, depth + 1);
        }
        sync_power_off(parent, use_lock, depth + 1, false);
        if use_lock {
            unlock_domain(parent);
        }
        link = next;
    }
    0
}

fn sync_power_on(genpd: *mut Domain, use_lock: bool, depth: u32, top_level: bool) -> c_int {
    if domain_is_on(genpd) {
        return 0;
    }

    if top_level && check_stage(Stage::SyncOnParent) {
        return EIO;
    }
    if top_level && check_stage(Stage::SyncOnPower) {
        return EIO;
    }

    let mut link = child_link_first(genpd);
    while !link.is_null() {
        let next = child_link_next(link);
        // SAFETY: A live child link retains its parent.
        let parent = unsafe { (*link).parent };
        sd_count_inc(parent);
        if use_lock {
            lock_domain_nested(parent, depth + 1);
        }
        sync_power_on(parent, use_lock, depth + 1, false);
        if use_lock {
            unlock_domain(parent);
        }
        link = next;
    }

    power_on_callback(genpd);
    set_domain_on(genpd);
    0
}

fn sync_suspend(genpd: *mut Domain, use_lock: bool) -> c_int {
    // SAFETY: The caller owns this live domain and serializes its suspended count.
    unsafe { (*genpd).suspended_count += 1 };
    let ret = sync_power_off(genpd, use_lock, 0, true);
    if ret != 0 {
        // SAFETY: This call incremented the same live suspended count above.
        unsafe { (*genpd).suspended_count -= 1 };
    }
    ret
}

fn sync_resume(genpd: *mut Domain, use_lock: bool) -> c_int {
    let ret = sync_power_on(genpd, use_lock, 0, true);
    if ret == 0 {
        // SAFETY: The caller owns this live domain and serializes its suspended count.
        unsafe {
            if (*genpd).suspended_count != 0 {
                (*genpd).suspended_count -= 1;
            } else {
                warn(true);
            }
        }
    }
    ret
}

/// Adds one device from the retained OF attachment path.
///
/// # Safety
///
/// The C caller must hold the global genpd-list mutex and supply live domains.
#[export]
unsafe extern "C" fn rust_power_domain_state_add_device_locked(
    genpd: *mut Domain,
    dev: *mut Device,
    base_dev: *mut Device,
) -> c_int {
    add_device_locked(genpd, dev, base_dev)
}

/// Removes one device from the retained OF attachment path.
///
/// # Safety
///
/// The C caller must supply one live attached domain and device.
#[export]
unsafe extern "C" fn rust_power_domain_state_remove_device(
    genpd: *mut Domain,
    dev: *mut Device,
) -> c_int {
    remove_device(genpd, dev)
}

/// Adds one subdomain from the retained OF linkage path.
///
/// # Safety
///
/// The C caller must hold the global genpd-list mutex and supply live domains.
#[export]
unsafe extern "C" fn rust_power_domain_state_add_subdomain_locked(
    genpd: *mut Domain,
    subdomain: *mut Domain,
) -> c_int {
    add_subdomain_locked(genpd, subdomain)
}

/// Removes one subdomain from the retained OF linkage path.
///
/// # Safety
///
/// The C caller must hold the global genpd-list mutex and supply live domains.
#[export]
unsafe extern "C" fn rust_power_domain_state_remove_subdomain_locked(
    genpd: *mut Domain,
    subdomain: *mut Domain,
) -> c_int {
    remove_subdomain_locked(genpd, subdomain)
}

/// Removes one domain from the retained OF provider path.
///
/// # Safety
///
/// The C caller must hold the global genpd-list mutex and supply a live domain.
#[export]
unsafe extern "C" fn rust_power_domain_state_remove_domain_locked(genpd: *mut Domain) -> c_int {
    remove_domain_locked(genpd)
}

/// Suspends one domain from the retained system-power path.
///
/// # Safety
///
/// The C caller must hold the live domain's selected lock.
#[export]
unsafe extern "C" fn rust_power_domain_state_sync_suspend_locked(genpd: *mut Domain) -> c_int {
    sync_suspend(genpd, true)
}

/// Resumes one domain from the retained system-power path.
///
/// # Safety
///
/// The C caller must hold the live domain's selected lock.
#[export]
unsafe extern "C" fn rust_power_domain_state_sync_resume_locked(genpd: *mut Domain) -> c_int {
    sync_resume(genpd, true)
}

/// Adds one device to a generic power domain.
///
/// # Safety
///
/// `genpd` and `dev` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn pm_genpd_add_device(genpd: *mut Domain, dev: *mut Device) -> c_int {
    if invalid_genpd(genpd) || invalid_device(dev) {
        return EINVAL;
    }
    global_lock();
    let ret = add_device_locked(genpd, dev, dev);
    global_unlock();
    ret
}

/// Removes one device from its generic power domain.
///
/// # Safety
///
/// `dev` must name a live device attached to a live generic power domain.
#[export]
unsafe extern "C" fn pm_genpd_remove_device(dev: *mut Device) -> c_int {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return EINVAL;
    }
    remove_device(genpd, dev)
}

/// Adds one subdomain below a parent generic power domain.
///
/// # Safety
///
/// Both domains must remain live until the relationship is removed.
#[export]
unsafe extern "C" fn pm_genpd_add_subdomain(genpd: *mut Domain, subdomain: *mut Domain) -> c_int {
    if invalid_genpd(genpd) || invalid_genpd(subdomain) {
        return EINVAL;
    }
    global_lock();
    let ret = add_subdomain_locked(genpd, subdomain);
    global_unlock();
    ret
}

/// Removes one subdomain relationship from a parent power domain.
///
/// # Safety
///
/// The domains must identify one existing or absent relationship.
#[export]
unsafe extern "C" fn pm_genpd_remove_subdomain(
    genpd: *mut Domain,
    subdomain: *mut Domain,
) -> c_int {
    if invalid_genpd(genpd) || invalid_genpd(subdomain) {
        return EINVAL;
    }
    global_lock();
    let ret = remove_subdomain_locked(genpd, subdomain);
    global_unlock();
    ret
}

/// Removes one registered generic power domain and releases its retained data.
///
/// # Safety
///
/// `genpd` must remain live until every association has been removed.
#[export]
unsafe extern "C" fn pm_genpd_remove(genpd: *mut Domain) -> c_int {
    if invalid_genpd(genpd) {
        return EINVAL;
    }
    global_lock();
    let ret = remove_domain_locked(genpd);
    global_unlock();
    ret
}

/// Sets the next wakeup timestamp for one attached device.
///
/// # Safety
///
/// `dev` must remain live and attached to a generic power domain.
#[export]
unsafe extern "C" fn dev_pm_genpd_set_next_wakeup(dev: *mut Device, next: Ktime) {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return;
    }
    let data = device_data(dev);
    if data.is_null() {
        return;
    }
    // SAFETY: A live timing-data pointer belongs to the attached device data.
    let timing = unsafe { (*data).td };
    if timing.is_null() || check_stage(Stage::WakeupPublish) {
        return;
    }
    // SAFETY: The timing structure is owned by this device association.
    unsafe { (*timing).next_wakeup = next };
}

/// Gets the next aggregated high-resolution timer timestamp.
///
/// # Safety
///
/// `dev` must remain live while the generic-domain association is inspected.
#[export]
unsafe extern "C" fn dev_pm_genpd_get_next_hrtimer(dev: *mut Device) -> Ktime {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return KTIME_MAX;
    }
    // SAFETY: The governor data pointer is stable while the domain is attached.
    unsafe {
        let governor = (*genpd).gd;
        if governor.is_null() {
            KTIME_MAX
        } else {
            (*governor).next_hrtimer
        }
    }
}

/// Requests synchronous power-off for the next domain transition.
///
/// # Safety
///
/// `dev` must remain live while the generic-domain state is updated.
#[export]
unsafe extern "C" fn dev_pm_genpd_synced_poweroff(dev: *mut Device) {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return;
    }
    lock_domain(genpd);
    // SAFETY: The domain lock protects this live domain's synchronous-off flag.
    unsafe { (*genpd).synced_poweroff = true };
    unlock_domain(genpd);
}

/// Sets or clears hardware mode for an attached device.
///
/// # Safety
///
/// `dev` must remain live and attached to a compatible generic power domain.
#[export]
unsafe extern "C" fn dev_pm_genpd_set_hwmode(dev: *mut Device, enable: bool) -> c_int {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return ENODEV;
    }
    if !has_set_hwmode_dev(genpd) {
        return EOPNOTSUPP;
    }

    lock_domain(genpd);
    let data = device_data(dev);
    if data.is_null() {
        unlock_domain(genpd);
        return EINVAL;
    }

    // SAFETY: The domain lock protects the attached device's cached hardware mode.
    let previous = unsafe { (*data).hw_mode };
    if previous == enable {
        unlock_domain(genpd);
        return 0;
    }

    if check_stage(Stage::HwmodeCallback) {
        unlock_domain(genpd);
        return EIO;
    }

    let ret = call_set_hwmode_dev(genpd, dev, enable);
    if ret != 0 {
        unlock_domain(genpd);
        return ret;
    }

    if check_stage(Stage::HwmodePublish) {
        let restore = call_set_hwmode_dev(genpd, dev, previous);
        unlock_domain(genpd);
        return if restore == 0 { EIO } else { restore };
    }

    // SAFETY: The domain lock protects the attached device's cached hardware mode.
    unsafe { (*data).hw_mode = enable };
    unlock_domain(genpd);
    0
}

/// Gets the cached hardware-mode state for an attached device.
///
/// # Safety
///
/// `dev` must name a live device attached to a generic power domain.
#[export]
unsafe extern "C" fn dev_pm_genpd_get_hwmode(dev: *mut Device) -> bool {
    let data = device_data(dev);
    if data.is_null() {
        false
    } else {
        // SAFETY: The live device association owns the cached mode field.
        unsafe { (*data).hw_mode }
    }
}

/// Controls runtime always-on behavior for one attached device.
///
/// # Safety
///
/// `dev` must remain live and attached to a generic power domain.
#[export]
unsafe extern "C" fn dev_pm_genpd_rpm_always_on(dev: *mut Device, on: bool) -> c_int {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return ENODEV;
    }

    lock_domain(genpd);
    let data = device_data(dev);
    if data.is_null() {
        unlock_domain(genpd);
        return EINVAL;
    }
    // SAFETY: The domain lock protects the attached device's runtime flag.
    unsafe { (*data).rpm_always_on = on };
    unlock_domain(genpd);
    0
}

/// Reports whether the associated generic power domain is currently on.
///
/// # Safety
///
/// `dev` may be null, but a non-null device must remain live for the call.
#[export]
unsafe extern "C" fn dev_pm_genpd_is_on(dev: *mut Device) -> bool {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return false;
    }
    lock_domain(genpd);
    let is_on = domain_is_on(genpd);
    unlock_domain(genpd);
    is_on
}

/// Attempts one synchronous generic-domain suspend transition.
///
/// # Safety
///
/// `dev` may be null, but a non-null attached device must remain live.
#[export]
unsafe extern "C" fn dev_pm_genpd_suspend(dev: *mut Device) {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return;
    }

    let use_lock = is_irq_safe(genpd);
    if use_lock {
        lock_domain(genpd);
    }
    sync_suspend(genpd, use_lock);
    if use_lock {
        unlock_domain(genpd);
    }
}

/// Attempts one synchronous generic-domain resume transition.
///
/// # Safety
///
/// `dev` may be null, but a non-null attached device must remain live.
#[export]
unsafe extern "C" fn dev_pm_genpd_resume(dev: *mut Device) {
    let genpd = dev_to_domain_safe(dev);
    if genpd.is_null() {
        return;
    }

    let use_lock = is_irq_safe(genpd);
    if use_lock {
        lock_domain(genpd);
    }
    sync_resume(genpd, use_lock);
    if use_lock {
        unlock_domain(genpd);
    }
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Resets all power-domain observation and failure controls.
#[export]
extern "C" fn rust_power_domain_state_test_reset() {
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
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Enables or disables power-domain trace capture.
#[export]
extern "C" fn rust_power_domain_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Returns the observation count for one power-domain stage.
#[export]
extern "C" fn rust_power_domain_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Returns the number of consumed power-domain failures.
#[export]
extern "C" fn rust_power_domain_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Requests one failure at a power-domain stage.
#[export]
extern "C" fn rust_power_domain_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Returns the number of captured power-domain trace entries.
#[export]
extern "C" fn rust_power_domain_state_test_trace_count() -> c_uint {
    core::cmp::min(TRACE_COUNT.load(Ordering::Acquire), TRACE_LIMIT as u32)
}

#[cfg(CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST)]
/// Returns one captured power-domain trace entry.
#[export]
extern "C" fn rust_power_domain_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
