// SPDX-License-Identifier: GPL-2.0-only

//! Native network-device allocation, registration, unregistration, and release.
//!
//! Rust owns allocation rollback, registration validation and retry order,
//! device state transitions, multi-device unregister phases, list movement,
//! close and teardown sequencing, reference handoff, and final release.
//! C retains net-device and queue layouts, RTNL and device locks, kobjects,
//! notifier delivery, NAPI removal, class and driver callbacks, queue storage,
//! netlink message construction, and the ordinary primitives used below.

use crate::{bindings, str::CStrExt as _};
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type ListHead = bindings::list_head;
type Net = bindings::net;
type NetDevice = bindings::net_device;
type NetDeviceFeatures = bindings::netdev_features_t;
type Nlmsg = bindings::nlmsghdr;
type SetupFn = Option<unsafe extern "C" fn(*mut NetDevice)>;

const fn feature(bit: u32) -> NetDeviceFeatures {
    1 << bit
}

const F_SG: NetDeviceFeatures = feature(bindings::NETIF_F_SG_BIT);
const F_HIGHDMA: NetDeviceFeatures = feature(bindings::NETIF_F_HIGHDMA_BIT);
const F_GSO: NetDeviceFeatures = feature(bindings::NETIF_F_GSO_BIT);
const F_GRO: NetDeviceFeatures = feature(bindings::NETIF_F_GRO_BIT);
const F_TSO: NetDeviceFeatures = feature(bindings::NETIF_F_TSO_BIT);
const F_TSO_MANGLEID: NetDeviceFeatures = feature(bindings::NETIF_F_TSO_MANGLEID_BIT);
const F_GSO_PARTIAL: NetDeviceFeatures = feature(bindings::NETIF_F_GSO_PARTIAL_BIT);
const F_NOCACHE_COPY: NetDeviceFeatures = feature(bindings::NETIF_F_NOCACHE_COPY_BIT);
const F_RX_UDP_TUNNEL_PORT: NetDeviceFeatures = feature(bindings::NETIF_F_RX_UDP_TUNNEL_PORT_BIT);
const F_GRO_FRAGLIST: NetDeviceFeatures = feature(bindings::NETIF_F_GRO_FRAGLIST_BIT);
const F_GRO_UDP_FWD: NetDeviceFeatures = feature(bindings::NETIF_F_GRO_UDP_FWD_BIT);
const F_SOFT_FEATURES: NetDeviceFeatures = F_GSO | F_GRO;
const F_SOFT_FEATURES_OFF: NetDeviceFeatures = F_GRO_FRAGLIST | F_GRO_UDP_FWD;

const IFF_LOOPBACK: c_uint = bindings::net_device_flags_IFF_LOOPBACK as c_uint;
const STATE_UNINITIALIZED: c_uint = bindings::netdev_reg_state_NETREG_UNINITIALIZED as c_uint;
const STATE_REGISTERED: c_uint = bindings::netdev_reg_state_NETREG_REGISTERED as c_uint;
const STATE_UNREGISTERING: c_uint = bindings::netdev_reg_state_NETREG_UNREGISTERING as c_uint;
const STATE_UNREGISTERED: c_uint = bindings::netdev_reg_state_NETREG_UNREGISTERED as c_uint;
const STATE_DUMMY: c_uint = bindings::netdev_reg_state_NETREG_DUMMY as c_uint;
const NAME_UNKNOWN: u8 = bindings::NET_NAME_UNKNOWN as u8;

const EIO: c_int = bindings::EIO as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const EINTR: c_int = bindings::EINTR as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;

#[cfg(CONFIG_NETDEV_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_netdev_test_failure(stage) }
}

#[cfg(not(CONFIG_NETDEV_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn reg_state(dev: *const NetDevice) -> c_uint {
    // SAFETY: The caller supplies a valid network-device allocation.
    unsafe { bindings::rust_helper_netdev_reg_state(dev) }
}

#[inline]
fn netdev_net(dev: *const NetDevice) -> *mut Net {
    // SAFETY: The caller supplies a valid network-device allocation.
    unsafe { bindings::rust_helper_netdev_net(dev) }
}

/// Releases the initialized driver side of a failed registration.
///
/// # Safety
///
/// `dev` must own a successfully completed `ndo_init()` call and a name node.
unsafe fn registration_uninit(dev: *mut NetDevice) {
    // SAFETY: The caller transfers the initialized driver and private state.
    unsafe {
        bindings::rust_helper_netdev_ndo_uninit(dev);
        bindings::rust_helper_netdev_priv_destructor(dev);
        bindings::rust_helper_netdev_free_name_node(dev);
    }
}

/// Rolls back resources acquired through the device-index phase.
///
/// # Safety
///
/// `dev` must own the populated per-CPU statistics and initialized driver.
unsafe fn registration_rollback_after_index(dev: *mut NetDevice) {
    // SAFETY: The caller owns every resource released in this sequence.
    unsafe {
        bindings::rust_helper_netdev_release_ifindex(dev);
        bindings::rust_helper_netdev_free_pcpu_stats(dev);
        registration_uninit(dev);
    }
}

/// Allocates a network device and its queue and configuration storage.
///
/// # Safety
///
/// `name` must be a valid NUL-terminated device-name format. A non-null setup
/// callback must initialize the supplied device.
#[export]
unsafe extern "C" fn alloc_netdev_mqs(
    sizeof_priv: c_int,
    name: *const u8,
    name_assign_type: u8,
    setup: SetupFn,
    txqs: c_uint,
    rxqs: c_uint,
) -> *mut NetDevice {
    // SAFETY: The helper retains the original C-string and fatal length check.
    unsafe { bindings::rust_helper_netdev_assert_name(name.cast()) };
    if txqs == 0 {
        // SAFETY: The helper retains the original diagnostic.
        unsafe { bindings::rust_helper_netdev_warn_zero_txq() };
        return ptr::null_mut();
    }
    if rxqs == 0 {
        // SAFETY: The helper retains the original diagnostic.
        unsafe { bindings::rust_helper_netdev_warn_zero_rxq() };
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_ALLOC as c_uint) {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies the original private-data size contract.
    let dev = unsafe { bindings::rust_helper_netdev_alloc_mem(sizeof_priv) };
    if dev.is_null() {
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_REFS as c_uint)
        // SAFETY: The new allocation owns reference-tracker initialization.
        || unsafe { bindings::rust_helper_netdev_ref_init(dev) } != 0
    {
        // SAFETY: Only the raw object and reference tracker require release.
        unsafe { bindings::rust_helper_netdev_ref_exit_raw(dev) };
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_ADDRS as c_uint)
        // SAFETY: The new allocation owns address-list initialization.
        || unsafe { bindings::rust_helper_netdev_addr_init(dev) } != 0
    {
        // SAFETY: Address initialization failed before any resource was retained.
        unsafe { bindings::rust_helper_netdev_ref_exit_raw(dev) };
        return ptr::null_mut();
    }

    // SAFETY: The new allocation owns layout initialization.
    unsafe { bindings::rust_helper_netdev_init_layout(dev) };
    if let Some(setup) = setup {
        // SAFETY: The caller requires the callback to initialize this device.
        unsafe { setup(dev) };
    }

    // SAFETY: The setup callback completed before this size query.
    if unsafe { bindings::rust_helper_netdev_tx_queue_len(dev) } == 0 {
        // SAFETY: The new allocation owns the queue defaults.
        unsafe { bindings::rust_helper_netdev_disable_queue(dev) };
    }

    // SAFETY: The setup callback completed before queue initialization.
    unsafe { bindings::rust_helper_netdev_set_queue_counts(dev, txqs, rxqs) };
    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_TXQ as c_uint)
        // SAFETY: The new device owns transmit-queue initialization.
        || unsafe { bindings::rust_helper_netdev_alloc_tx_queues(dev) } != 0
    {
        // SAFETY: The device owns every resource initialized so far.
        unsafe { free_netdev(dev) };
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_RXQ as c_uint)
        // SAFETY: The new device owns receive-queue initialization.
        || unsafe { bindings::rust_helper_netdev_alloc_rx_queues(dev) } != 0
    {
        // SAFETY: The device owns every resource initialized so far.
        unsafe { free_netdev(dev) };
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_ETHTOOL as c_uint)
        // SAFETY: The new device owns ethtool-state initialization.
        || unsafe { bindings::rust_helper_netdev_alloc_ethtool(dev) } != 0
    {
        // SAFETY: The device owns every resource initialized so far.
        unsafe { free_netdev(dev) };
        return ptr::null_mut();
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_CFG as c_uint)
        // SAFETY: The new device owns configuration-state initialization.
        || unsafe { bindings::rust_helper_netdev_alloc_cfg(dev) } != 0
    {
        // SAFETY: The device owns every resource initialized so far.
        unsafe { free_netdev(dev) };
        return ptr::null_mut();
    }

    let maxqs = txqs.max(rxqs);
    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_NAPI as c_uint)
        // SAFETY: The new device owns NAPI-configuration initialization.
        || unsafe { bindings::rust_helper_netdev_alloc_napi_config(dev, maxqs) } != 0
    {
        // SAFETY: The device owns every resource initialized so far.
        unsafe { free_netdev(dev) };
        return ptr::null_mut();
    }

    // SAFETY: The caller supplied a valid name and all required storage exists.
    unsafe { bindings::rust_helper_netdev_finish_alloc(dev, name, name_assign_type) };
    dev
}

/// Registers one prepared network device while RTNL is held.
///
/// # Safety
///
/// `dev` must be a live unregistered device. The caller must hold RTNL.
#[export]
unsafe extern "C" fn register_netdevice(dev: *mut NetDevice) -> c_int {
    // SAFETY: The helper enforces the original registration preconditions.
    unsafe { bindings::rust_helper_netdev_check_registration(dev) };

    // SAFETY: The helper validates the initialized ethtool operation table.
    let ret = unsafe { bindings::rust_helper_netdev_ethtool_check(dev) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The new device owns ethtool and address-lock initialization.
    unsafe { bindings::rust_helper_netdev_init_ethtool_addr(dev) };

    let net = netdev_net(dev);
    // SAFETY: The device owns its name buffer and the namespace remains live.
    let ret = unsafe { bindings::rust_helper_netdev_valid_name(net, dev) };
    if ret < 0 {
        return ret;
    }

    if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_NAME_NODE as c_uint)
        // SAFETY: The device owns name-node allocation.
        || unsafe { bindings::rust_helper_netdev_alloc_name_node(dev) } != 0
    {
        return -ENOMEM;
    }

    // SAFETY: The prepared device supplies its optional initialization callback.
    let ret = unsafe { bindings::rust_helper_netdev_ndo_init(dev) };
    if ret != 0 {
        // SAFETY: The name node was allocated and no driver resource was retained.
        unsafe { bindings::rust_helper_netdev_free_name_node(dev) };
        return if ret > 0 { -EIO } else { ret };
    }

    // SAFETY: The initialized device supplies stable feature and operation state.
    if unsafe { bindings::rust_helper_netdev_vlan_accel_invalid(dev) } {
        crate::warn_on!(true);
        // SAFETY: The driver initialized above owns no retained registration state.
        unsafe { registration_uninit(dev) };
        return -EINVAL;
    }

    // SAFETY: The initialized device supplies stable operation state.
    if unsafe { bindings::rust_helper_netdev_ops_lock_async_missing(dev) } {
        crate::warn_on!(true);
    }

    let ret = if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_PCPU_STATS as c_uint) {
        -ENOMEM
    } else {
        // SAFETY: The initialized driver and statistics type select this allocation.
        unsafe { bindings::rust_helper_netdev_alloc_pcpu_stats(dev) }
    };
    if ret != 0 {
        // SAFETY: The driver initialization and name node require rollback.
        unsafe { registration_uninit(dev) };
        return ret;
    }

    // SAFETY: The device remains live during this registration transition.
    let requested_ifindex = unsafe { (*dev).ifindex };
    let ifindex = if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_INDEX as c_uint) {
        -ENOMEM
    } else {
        // SAFETY: The namespace and requested index belong to this registration.
        unsafe { bindings::rust_helper_netdev_reserve_ifindex(net, requested_ifindex) }
    };
    if ifindex < 0 {
        // SAFETY: Per-CPU statistics and driver state require rollback.
        unsafe {
            bindings::rust_helper_netdev_free_pcpu_stats(dev);
            registration_uninit(dev);
        }
        return ifindex;
    }
    // SAFETY: The helper reserved this index for the exclusively owned device.
    unsafe { (*dev).ifindex = ifindex };

    // SAFETY: The device has completed setup and owns its feature state.
    unsafe {
        let mut hw_features = (*dev).hw_features | F_SOFT_FEATURES | F_SOFT_FEATURES_OFF;
        let mut features = (*dev).features | F_SOFT_FEATURES;
        if !(*dev).udp_tunnel_nic_info.is_null() {
            features |= F_RX_UDP_TUNNEL_PORT;
            hw_features |= F_RX_UDP_TUNNEL_PORT;
        }
        if (*dev).flags & IFF_LOOPBACK == 0 {
            hw_features |= F_NOCACHE_COPY;
        }
        if hw_features & F_TSO != 0 {
            hw_features |= F_TSO_MANGLEID;
        }
        if (*dev).vlan_features & F_TSO != 0 {
            (*dev).vlan_features |= F_TSO_MANGLEID;
        }
        if (*dev).mpls_features & F_TSO != 0 {
            (*dev).mpls_features |= F_TSO_MANGLEID;
        }
        if (*dev).hw_enc_features & F_TSO != 0 {
            (*dev).hw_enc_features |= F_TSO_MANGLEID;
        }
        (*dev).hw_features = hw_features;
        (*dev).features = features;
        (*dev).wanted_features = features & hw_features;
        (*dev).mangleid_features |= F_TSO_MANGLEID;
        (*dev).vlan_features |= F_HIGHDMA;
        (*dev).hw_enc_features |= F_SG | F_GSO_PARTIAL;
        (*dev).mpls_features |= F_SG;
    }

    let ret = if injected_failure(bindings::RUST_NETDEV_TEST_FAIL_POST_INIT as c_uint) {
        -ENOMEM
    } else {
        // SAFETY: The fully initialized device owns this notifier phase.
        unsafe { bindings::rust_helper_netdev_post_init_notifier(dev) }
    };
    if ret != 0 {
        // SAFETY: Index, statistics, driver state, and name node are owned here.
        unsafe { registration_rollback_after_index(dev) };
        return ret;
    }

    // SAFETY: The registered name and queues supply kobject initialization.
    let ret = unsafe { bindings::rust_helper_netdev_register_kobject(dev) };
    // SAFETY: The caller owns the registration state transition.
    unsafe {
        bindings::rust_helper_netdev_set_reg_state(
            dev,
            if ret == 0 {
                STATE_REGISTERED
            } else {
                STATE_UNREGISTERED
            },
        )
    };
    if ret != 0 {
        // SAFETY: The kobject phase failed after all earlier registration work.
        unsafe {
            bindings::rust_helper_netdev_notify_pre_uninit(dev);
            registration_rollback_after_index(dev);
        }
        return ret;
    }

    // SAFETY: Registration reached the globally visible feature phase.
    unsafe {
        bindings::rust_helper_netdev_update_features(dev);
        bindings::rust_helper_netdev_mark_present(dev);
        bindings::rust_helper_netdev_linkwatch_init(dev);
        bindings::rust_helper_netdev_init_scheduler(dev);
        bindings::rust_helper_netdev_registered_hold(dev);
        bindings::rust_helper_netdev_list_device(dev);
        bindings::rust_helper_netdev_add_randomness(dev);
        bindings::rust_helper_netdev_copy_perm_addr(dev);
    }

    // SAFETY: The device is globally listed and owns the registration tracker.
    let ret = unsafe { bindings::rust_helper_netdev_register_notifier(dev) };
    if ret != 0 {
        // SAFETY: The failed registration path transfers teardown to unregister.
        unsafe {
            bindings::rust_helper_netdev_disable_auto_free(dev);
            unregister_netdevice_queue(dev, ptr::null_mut());
        }
        return ret;
    }

    // SAFETY: Registration completed and these helpers publish the new device.
    unsafe {
        bindings::rust_helper_netdev_uevent_add(dev);
        bindings::rust_helper_netdev_rtmsg_newlink(dev);
    }
    0
}

/// Registers a device after acquiring its network-namespace RTNL lock.
///
/// # Safety
///
/// `dev` must be a live unregistered device.
#[export]
unsafe extern "C" fn register_netdev(dev: *mut NetDevice) -> c_int {
    let net = netdev_net(dev);
    // SAFETY: The namespace remains live while the device is unregistered.
    if unsafe { bindings::rust_helper_netdev_rtnl_net_lock_killable(net) } {
        return -EINTR;
    }
    // SAFETY: RTNL is held for the registration transition.
    let ret = unsafe { register_netdevice(dev) };
    // SAFETY: This releases the lock acquired immediately above.
    unsafe { bindings::rust_helper_netdev_rtnl_net_unlock(net) };
    ret
}

/// Releases the last registration-owned stage of a network device.
///
/// # Safety
///
/// `dev` must be in process context and own the final release state.
#[export]
unsafe extern "C" fn free_netdev(dev: *mut NetDevice) {
    // SAFETY: The helper retains the original process-context requirement.
    unsafe { bindings::rust_helper_netdev_might_sleep() };

    if reg_state(dev) == STATE_UNREGISTERING {
        // SAFETY: Unregister completion owns the eventual free.
        unsafe {
            bindings::rust_helper_netdev_assert_rtnl();
            bindings::rust_helper_netdev_defer_free(dev);
        }
        return;
    }

    // SAFETY: The caller owns the final device allocation and all its contents.
    unsafe {
        bindings::rust_helper_netdev_warn_cfg_mismatch(dev);
        bindings::rust_helper_netdev_free_config(dev);
        bindings::rust_helper_netdev_free_tx_queues(dev);
        bindings::rust_helper_netdev_free_rx_queues(dev);
        bindings::rust_helper_netdev_free_ingress(dev);
        bindings::rust_helper_netdev_flush_addrs(dev);
        bindings::rust_helper_netdev_napi_exit(dev);
        bindings::rust_helper_netdev_del_cpu_rmap(dev);
        bindings::rust_helper_netdev_ref_tracker_exit(dev);
        bindings::rust_helper_netdev_free_pcpu_refcnt(dev);
        bindings::rust_helper_netdev_free_core_stats(dev);
        bindings::rust_helper_netdev_free_xdp_bulkq(dev);
        bindings::rust_helper_netdev_free_phy_topology(dev);
        bindings::rust_helper_netdev_destroy_lock(dev);
    }

    let state = reg_state(dev);
    if state == STATE_UNINITIALIZED || state == STATE_DUMMY {
        // SAFETY: These states own no embedded kobject lifetime.
        unsafe { bindings::rust_helper_netdev_raw_free(dev) };
        return;
    }

    // SAFETY: A fully unregistered device is the only remaining valid state.
    unsafe {
        bindings::rust_helper_netdev_assert_released_state(dev);
        bindings::rust_helper_netdev_mark_released(dev);
        bindings::rust_helper_netdev_put_device(dev);
    }
}

/// Allocates a dummy network device with the supplied private-data size.
///
/// # Safety
///
/// `sizeof_priv` must satisfy the original dummy-device allocation contract.
#[export]
unsafe extern "C" fn alloc_netdev_dummy(sizeof_priv: c_int) -> *mut NetDevice {
    // SAFETY: The fixed dummy contract supplies every allocation argument.
    unsafe {
        alloc_netdev_mqs(
            sizeof_priv,
            c"dummy#".as_char_ptr(),
            NAME_UNKNOWN,
            Some(rust_netdev_dummy_setup),
            1,
            1,
        )
    }
}

/// Applies the dummy-device state after allocation setup.
///
/// # Safety
///
/// `dev` must be the exclusively owned device passed by `alloc_netdev_mqs`.
unsafe extern "C" fn rust_netdev_dummy_setup(dev: *mut NetDevice) {
    // SAFETY: The allocation owns the device during setup.
    unsafe { bindings::rust_helper_netdev_init_dummy(dev) };
}

/// Queues one device for unregistration.
///
/// # Safety
///
/// `dev` must be live and RTNL must be held. `head` may be null.
#[export]
unsafe extern "C" fn unregister_netdevice_queue(dev: *mut NetDevice, head: *mut ListHead) {
    // SAFETY: The helper retains the RTNL precondition and small-RTNL diagnostic.
    unsafe {
        bindings::rust_helper_netdev_assert_rtnl();
        bindings::rust_helper_netdev_check_unreg_queue(dev);
    }

    if !head.is_null() {
        // SAFETY: The caller supplies a live unregistration queue.
        unsafe { bindings::rust_helper_netdev_queue_move(dev, head) };
        return;
    }

    let mut single = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The stack list is writable storage for initialization.
    unsafe {
        bindings::rust_helper_netdev_list_init(single.as_mut_ptr());
        bindings::rust_helper_netdev_list_add(dev, single.as_mut_ptr());
    }
    // SAFETY: The stack list now owns all queued device links.
    unsafe { unregister_netdevice_many(single.as_mut_ptr()) };
}

/// Unregisters a list of devices without a netlink reply context.
///
/// # Safety
///
/// `head` must be a live device unregister list and RTNL must be held.
#[export]
unsafe extern "C" fn unregister_netdevice_many(head: *mut ListHead) {
    // SAFETY: The caller supplies the original list and notification contract.
    unsafe { unregister_netdevice_many_notify(head, 0, ptr::null()) };
}

/// Unregisters a list of devices and builds an optional delete notification.
///
/// # Safety
///
/// `head` must be a live unregister list and RTNL must be held. `nlh` may be
/// null or must remain valid for netlink message construction.
#[export]
unsafe extern "C" fn unregister_netdevice_many_notify(
    head: *mut ListHead,
    portid: u32,
    nlh: *const Nlmsg,
) {
    // SAFETY: The helper retains the boot-phase and RTNL assertions.
    unsafe { bindings::rust_helper_netdev_check_unregister() };

    // SAFETY: The caller supplies a live list head.
    if unsafe { bindings::rust_helper_netdev_list_empty(head) } {
        return;
    }

    // Reject devices that never reached registration and remain on the list.
    // SAFETY: Each iteration follows the live unregister list.
    let mut dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before a possible list deletion.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        if reg_state(dev) == STATE_UNINITIALIZED {
            // SAFETY: This invalid queued device is the current live list entry.
            unsafe {
                bindings::rust_helper_netdev_never_registered(dev);
                bindings::rust_helper_netdev_delete_unreg(dev);
            }
        } else {
            // SAFETY: The current device is registered and owns this transition.
            unsafe { bindings::rust_helper_netdev_mark_dismantle(dev) };
        }
        dev = next;
    }

    let mut close_head = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The stack close list is writable storage for initialization.
    unsafe { bindings::rust_helper_netdev_list_init(close_head.as_mut_ptr()) };

    // First close devices that require the operations lock.
    // SAFETY: Each iteration follows the live unregister list.
    dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before the close phase changes the list.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        // SAFETY: The current device remains on the unregister list.
        if unsafe { bindings::rust_helper_netdev_is_up(dev) }
            // SAFETY: The helper reads the current operation-lock policy.
            && unsafe { bindings::rust_helper_netdev_needs_ops_lock(dev) }
        {
            // SAFETY: The device is UP and needs the close operations lock.
            unsafe {
                bindings::rust_helper_netdev_close_prepare(dev, close_head.as_mut_ptr());
                bindings::rust_helper_netdev_close_ops_cond(close_head.as_mut_ptr());
            }
        }
        dev = next;
    }
    // SAFETY: The first close phase owns every queued close and operations lock.
    unsafe { bindings::rust_helper_netdev_close_ops_final(close_head.as_mut_ptr()) };

    // Remaining devices use the close path without the operations lock.
    // SAFETY: Each iteration follows the live unregister list.
    dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before the close phase changes the list.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        // SAFETY: The helper reads the current operation-lock policy.
        if !unsafe { bindings::rust_helper_netdev_needs_ops_lock(dev) } {
            // SAFETY: The device uses the lock-free close path.
            unsafe {
                bindings::rust_helper_netdev_close_prepare_other(dev, close_head.as_mut_ptr())
            };
        }
        dev = next;
    }
    // SAFETY: This closes and unlinks all remaining prepared devices.
    unsafe { bindings::rust_helper_netdev_close_unlink(close_head.as_mut_ptr()) };

    // SAFETY: Each iteration follows the live unregister list.
    dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before the unlist phase changes the list.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        // SAFETY: The current device owns its global and state transitions.
        unsafe {
            bindings::rust_helper_netdev_unlist(dev);
            bindings::rust_helper_netdev_set_reg_state(dev, STATE_UNREGISTERING);
        }
        dev = next;
    }

    // SAFETY: No device can enqueue receive work before teardown continues.
    unsafe {
        bindings::rust_helper_netdev_flush_all_backlogs();
        bindings::rust_helper_netdev_synchronize_net();
    }

    // SAFETY: Each iteration follows the live unregister list.
    dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before teardown changes the list.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        // SAFETY: The device operations lock protects its shutdown sequence.
        unsafe {
            bindings::rust_helper_netdev_lock_ops(dev);
            bindings::rust_helper_netdev_shutdown(dev);
            bindings::rust_helper_netdev_tcx_uninstall(dev);
            bindings::rust_helper_netdev_xdp_uninstall(dev);
            bindings::rust_helper_netdev_memory_provider_uninstall(dev);
            bindings::rust_helper_netdev_cancel_work(dev);
            bindings::rust_helper_netdev_unlock_ops(dev);
            bindings::rust_helper_netdev_bpf_unregister(dev);
            bindings::rust_helper_netdev_disable_xstats(dev);
            bindings::rust_helper_netdev_notify_unregister(dev);
        }

        // SAFETY: The unregister notification context remains valid.
        let skb = unsafe { bindings::rust_helper_netdev_build_dellink(dev, portid, nlh) };

        // SAFETY: The device owns every address and RSS resource released here.
        unsafe {
            bindings::rust_helper_netdev_flush_uc_mc(dev);
            bindings::rust_helper_netdev_free_rss(dev);
            bindings::rust_helper_netdev_notify_pre_uninit(dev);
            bindings::rust_helper_netdev_ndo_uninit(dev);
            bindings::rust_helper_netdev_destroy_rss_lock(dev);
            bindings::rust_helper_netdev_shaper_flush(dev);
        }
        if !skb.is_null() {
            // SAFETY: Message construction transferred the skb to this path.
            unsafe { bindings::rust_helper_netdev_send_dellink(skb, dev, portid, nlh) };
        }

        // SAFETY: The notifier chain must have removed every adjacent link.
        unsafe { bindings::rust_helper_netdev_warn_links(dev) };

        // SAFETY: The remaining kobject and XPS state belongs to this device.
        unsafe {
            bindings::rust_helper_netdev_unregister_kobject(dev);
            bindings::rust_helper_netdev_reset_xps(dev);
        }
        dev = next;
    }

    // SAFETY: A second grace period covers deferred device teardown.
    unsafe { bindings::rust_helper_netdev_synchronize_net() };

    let mut count: c_uint = 0;
    // SAFETY: Each iteration follows the still-live unregister list.
    dev = unsafe { bindings::rust_helper_netdev_unreg_first(head) };
    while !dev.is_null() {
        // SAFETY: Capture the successor before completion changes the list.
        let next = unsafe { bindings::rust_helper_netdev_unreg_next(dev, head) };
        // SAFETY: Completion transfers the registered reference to the todo list.
        unsafe {
            bindings::rust_helper_netdev_debug_remove_unreg_net(dev);
            bindings::rust_helper_netdev_drop_registered_tracker(dev);
            bindings::rust_helper_netdev_set_todo(dev);
        }
        count += 1;
        dev = next;
    }
    // SAFETY: The count covers every device transferred to the todo list.
    unsafe { bindings::rust_helper_netdev_add_unreg_count(count) };
    // SAFETY: The caller-supplied list no longer owns any device links.
    unsafe { bindings::rust_helper_netdev_list_del(head) };
}

/// Unregisters one device under its network-namespace RTNL lock.
///
/// # Safety
///
/// `dev` must be a live registered device.
#[export]
unsafe extern "C" fn unregister_netdev(dev: *mut NetDevice) {
    // SAFETY: The device remains live while unregistration is queued.
    unsafe { bindings::rust_helper_netdev_rtnl_net_dev_lock(dev) };
    // SAFETY: The caller transfers unregistration ownership under RTNL.
    unsafe { unregister_netdevice_queue(dev, ptr::null_mut()) };
    // SAFETY: This releases the lock acquired immediately above.
    unsafe { bindings::rust_helper_netdev_rtnl_net_dev_unlock(dev) };
}
