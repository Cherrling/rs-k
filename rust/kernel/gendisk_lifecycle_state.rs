// SPDX-License-Identifier: GPL-2.0-only

//! Native gendisk lifecycle state.
//!
//! Rust owns disk allocation, registration, rollback, death admission,
//! removal ordering, queue-switch locking, reference release, and final
//! cleanup. C retains shared layouts and block, device, xarray, reference,
//! lock, allocator, callback, and diagnostic primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type BlockDevice = bindings::block_device;
type Device = bindings::device;
type Disk = bindings::gendisk;
type LockClassKey = bindings::lock_class_key;
type Queue = bindings::request_queue;
type QueueLimits = bindings::queue_limits;

const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);

const BLK_DEV_MAX_SECTORS: u64 = (i64::MAX >> 9) as u64;
const DISK_MAX_PARTS: c_int = bindings::DISK_MAX_PARTS as c_int;
const MINOR_MASK: i64 = bindings::MINORMASK as i64;
const BLOCK_EXT_MAJOR: c_int = bindings::BLOCK_EXT_MAJOR as c_int;

const GENHD_FL_HIDDEN: c_int = bindings::GENHD_FL_HIDDEN as c_int;
const GENHD_FL_NO_PART: c_int = bindings::GENHD_FL_NO_PART as c_int;

const GD_DEAD: c_uint = bindings::GD_DEAD;
const GD_ADDED: c_uint = bindings::GD_ADDED;
const GD_OWNS_QUEUE: c_uint = bindings::GD_OWNS_QUEUE;

const QUEUE_FLAG_DYING: c_uint = bindings::QUEUE_FLAG_DYING as c_uint;
const QUEUE_FLAG_NO_ELV_SWITCH: c_uint = bindings::QUEUE_FLAG_NO_ELV_SWITCH as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    DiskAlloc = 0,
    BiosetInit = 1,
    BdiAlloc = 2,
    BdevAlloc = 3,
    XarrayInit = 4,
    BlkcgInit = 5,
    QueueAlloc = 6,
    AddValidate = 7,
    AddMinor = 8,
    AddDevice = 9,
    AddEvents = 10,
    AddBlockLink = 11,
    AddHolder = 12,
    AddSlave = 13,
    AddRegisterQueue = 14,
    AddRegisterBdi = 15,
    AddBdiLink = 16,
    FinalScan = 17,
    FinalUevent = 18,
    ApplyLimits = 19,
    FinalEvents = 20,
    FinalPublish = 21,
    ReportDead = 22,
    MarkDead = 23,
    DelEvents = 24,
    DelUnhash = 25,
    DelReport = 26,
    DelDeath = 27,
    DelPartitions = 28,
    DelBdi = 29,
    DelQueue = 30,
    DelLinks = 31,
    DelDevice = 32,
    DelQueueCleanup = 33,
    DelFinish = 34,
    ReleaseTrace = 35,
    ReleaseMq = 36,
    ReleaseResources = 37,
    ReleaseQueue = 38,
    ReleaseCallback = 39,
    ReleasePart = 40,
    DisableElv = 41,
    PutDisk = 42,
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 43;
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn check_stage(stage: Stage) -> bool {
    record(stage);
    stage_failure(stage)
}

#[inline]
fn observe_stage(stage: Stage) {
    record(stage);
}

fn alloc_disk(gfp: c_uint, node: c_int) -> *mut Disk {
    // SAFETY: The helper allocates the retained gendisk layout.
    unsafe { bindings::rust_helper_gendisk_lifecycle_alloc_disk(gfp, node) }
}

fn free_disk(disk: *mut Disk) {
    // SAFETY: The caller transfers one unreferenced disk allocation.
    unsafe { bindings::rust_helper_gendisk_lifecycle_free_disk(disk) };
}

fn bioset_init(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies zeroed disk storage.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bioset_init(disk) }
}

fn bioset_exit(disk: *mut Disk) {
    // SAFETY: The disk owns one initialized bio split bioset.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bioset_exit(disk) };
}

fn bdi_alloc(node: c_int) -> *mut bindings::backing_dev_info {
    // SAFETY: The helper uses the retained NUMA allocation rules.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bdi_alloc(node) }
}

fn bdi_put(bdi: *mut bindings::backing_dev_info) {
    // SAFETY: The caller transfers one backing-device reference.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bdi_put(bdi) };
}

fn bdev_alloc(disk: *mut Disk, partno: c_uint) -> *mut BlockDevice {
    // SAFETY: The caller supplies a live disk and part number.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bdev_alloc(disk, partno) }
}

fn bdev_drop(bdev: *mut BlockDevice) {
    // SAFETY: The caller supplies one live block-device inode.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bdev_drop(bdev) };
}

fn clear_part_disk(bdev: *mut BlockDevice) {
    // SAFETY: Allocation rollback still owns the partial block device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_clear_part_disk(bdev) };
}

fn init_open_mutex(disk: *mut Disk) {
    // SAFETY: Disk storage is zeroed and not published yet.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_init_open_mutex(disk);
    }
}

fn xa_init(disk: *mut Disk) {
    // SAFETY: The caller owns the unpublished partition table.
    unsafe { bindings::rust_helper_gendisk_lifecycle_xa_init(disk) };
}

fn xa_insert_part0(disk: *mut Disk, part0: *mut BlockDevice) -> c_int {
    // SAFETY: The partition table is initialized and part0 is live.
    unsafe { bindings::rust_helper_gendisk_lifecycle_xa_insert_part0(disk, part0) }
}

fn xa_erase_part0(disk: *mut Disk) {
    // SAFETY: The live partition table contains part0 at index zero.
    unsafe { bindings::rust_helper_gendisk_lifecycle_xa_erase_part0(disk) };
}

fn xa_destroy(disk: *mut Disk) {
    // SAFETY: The caller releases an initialized partition table.
    unsafe { bindings::rust_helper_gendisk_lifecycle_xa_destroy(disk) };
}

fn blkcg_init(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live allocated disk.
    unsafe { bindings::rust_helper_gendisk_lifecycle_blkcg_init(disk) }
}

fn blkcg_exit(disk: *mut Disk) {
    // SAFETY: The disk owns one initialized block-cgroup state.
    unsafe { bindings::rust_helper_gendisk_lifecycle_blkcg_exit(disk) };
}

fn zone_init(disk: *mut Disk) {
    // SAFETY: The disk is live and zone resources are unused.
    unsafe { bindings::rust_helper_gendisk_lifecycle_zone_init(disk) };
}

fn zone_release(disk: *mut Disk) {
    // SAFETY: Final release owns the disk zone resources.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_zone_release(disk);
    }
}

fn random_init(disk: *mut Disk) {
    // SAFETY: The caller supplies a live zeroed disk.
    unsafe { bindings::rust_helper_gendisk_lifecycle_random_init(disk) };
}

fn random_free(disk: *mut Disk) {
    // SAFETY: Final release owns the optional random state allocation.
    unsafe { bindings::rust_helper_gendisk_lifecycle_random_free(disk) };
}

fn classify_device(disk: *mut Disk) {
    // SAFETY: The caller owns the unpublished embedded device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_classify_device(disk);
    }
}

fn device_initialize(dev: *mut Device) {
    // SAFETY: The embedded device storage is zeroed and unpublished.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_device_initialize(dev);
    }
}

fn inc_diskseq(disk: *mut Disk) {
    // SAFETY: The caller owns the unpublished disk.
    unsafe { bindings::rust_helper_gendisk_lifecycle_inc_diskseq(disk) };
}

fn init_completion_map(disk: *mut Disk, key: *mut LockClassKey) {
    // SAFETY: The caller supplies the retained lock class key.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_init_completion_map(disk, key);
    }
}

fn init_optional_state(disk: *mut Disk) {
    // SAFETY: The caller owns unpublished optional disk fields.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_init_optional_state(disk);
    }
}

fn init_queue_kobject(disk: *mut Disk) {
    // SAFETY: The caller owns the unpublished queue kobject storage.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_init_queue_kobject(disk);
    }
}

fn log_part_limit() {
    // SAFETY: The diagnostic helper has no pointer operands.
    unsafe { bindings::rust_helper_gendisk_lifecycle_log_part_limit() };
}

fn alloc_queue(limits: *mut QueueLimits, node: c_int) -> *mut Queue {
    // SAFETY: The optional limits and node are forwarded to block allocation.
    unsafe { bindings::rust_helper_gendisk_lifecycle_alloc_queue(limits, node) }
}

fn queue_is_error(queue: *mut Queue) -> bool {
    // SAFETY: The encoded pointer is not dereferenced.
    unsafe { bindings::rust_helper_gendisk_lifecycle_queue_is_error(queue.cast_const()) }
}

fn queue_error_ptr(queue: *mut Queue) -> *mut Disk {
    // SAFETY: The encoded pointer preserves a kernel error code.
    unsafe { bindings::rust_helper_gendisk_lifecycle_queue_error_ptr(queue.cast_const()) }
}

fn error_ptr(error: c_int) -> *mut Disk {
    // SAFETY: The helper encodes a kernel error pointer.
    unsafe { bindings::rust_helper_gendisk_lifecycle_gendisk_error_ptr(error) }
}

fn put_queue(queue: *mut Queue) {
    // SAFETY: The caller transfers one request-queue reference.
    unsafe { bindings::rust_helper_gendisk_lifecycle_put_queue(queue) };
}

fn set_queue_disk(queue: *mut Queue, disk: *mut Disk) {
    // SAFETY: Both objects are live and the queue is unpublished.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_set_queue_disk(queue, disk);
    }
}

fn clear_queue_disk(queue: *mut Queue) {
    // SAFETY: Final release still owns the queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_clear_queue_disk(queue);
    }
}

fn is_mq(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_gendisk_lifecycle_is_mq(queue) }
}

fn is_zoned(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_gendisk_lifecycle_is_zoned(queue) }
}

fn set_queue_flag(queue: *mut Queue, flag: c_uint) {
    // SAFETY: The caller supplies a live request queue and a queue flag.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_set_queue_flag(queue, flag);
    }
}

fn start_drain(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_gendisk_lifecycle_start_drain(queue) }
}

fn freeze_acquire(queue: *mut Queue) {
    // SAFETY: The caller has not yet released the queue drain serialization.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_freeze_acquire(queue);
    }
}

fn freeze_wait(queue: *mut Queue) {
    // SAFETY: The queue is live and frozen for final teardown.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_freeze_wait(queue);
    }
}

fn cancel_mq_work(queue: *mut Queue) {
    // SAFETY: The caller owns final teardown of a multi-queue request queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_cancel_mq_work(queue);
    }
}

fn sync_queue(queue: *mut Queue) {
    // SAFETY: The caller owns synchronized request-queue teardown.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_sync_queue(queue);
    }
}

fn flush_integrity() {
    // SAFETY: The integrity helper has no pointer operands.
    unsafe { bindings::rust_helper_gendisk_lifecycle_flush_integrity() };
}

fn exit_mq_queue(queue: *mut Queue) {
    // SAFETY: Final release owns the unfrozen, unregistered multi-queue state.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_exit_mq_queue(queue);
    }
}

fn unfreeze_queue(queue: *mut Queue) {
    // SAFETY: The caller releases its final teardown freeze.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unfreeze_queue(queue);
    }
}

fn unfreeze_release(queue: *mut Queue) {
    // SAFETY: The caller acquired a drain serialization freeze.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unfreeze_release(queue);
    }
}

fn rq_qos_exit(queue: *mut Queue) {
    // SAFETY: The caller owns queue rq-qos teardown.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_rq_qos_exit(queue);
    }
}

fn register_queue(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live registered device and queue.
    unsafe { bindings::rust_helper_gendisk_lifecycle_register_queue(disk) }
}

fn unregister_queue(disk: *mut Disk) {
    // SAFETY: The caller owns one registered queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unregister_queue(disk);
    }
}

fn cancel_throttle(disk: *mut Disk) {
    // SAFETY: The queue is frozen and the disk remains live.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_cancel_throttle(disk);
    }
}

fn trace_remove(queue: *mut Queue) {
    // SAFETY: The disk still owns the queue during final release.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_trace_remove(queue);
    }
}

fn queue_kobject_put(disk: *mut Disk) {
    // SAFETY: Final release owns the initialized queue kobject reference.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_queue_kobject_put(disk);
    }
}

fn alloc_events(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live disk with an added device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_alloc_events(disk) }
}

fn add_events(disk: *mut Disk) {
    // SAFETY: The caller owns one allocated disk-events state.
    unsafe { bindings::rust_helper_gendisk_lifecycle_add_events(disk) };
}

fn del_events(disk: *mut Disk) {
    // SAFETY: The disk is added and owns its disk-events state.
    unsafe { bindings::rust_helper_gendisk_lifecycle_del_events(disk) };
}

fn release_events(disk: *mut Disk) {
    // SAFETY: Final release owns the optional disk-events state.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_release_events(disk);
    }
}

fn prepare_device(
    disk: *mut Disk,
    parent: *mut Device,
    groups: *mut *const bindings::attribute_group,
    fwnode: *mut bindings::fwnode_handle,
    hidden: bool,
) {
    // SAFETY: The caller provides live optional registration inputs.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_prepare_device(
            disk, parent, groups, fwnode, hidden,
        );
    }
}

fn device_add(dev: *mut Device) -> c_int {
    // SAFETY: The embedded device is initialized and unpublished.
    unsafe { bindings::rust_helper_gendisk_lifecycle_device_add(dev) }
}

fn device_del(dev: *mut Device) {
    // SAFETY: The caller owns one successfully added device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_device_del(dev) };
}

fn device_put(dev: *mut Device) {
    // SAFETY: The caller transfers one initialized device reference.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_put_device(dev);
    }
}

fn set_memalloc_noio(dev: *mut Device, enable: bool) {
    // SAFETY: The caller supplies a live embedded device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_pm_runtime_memalloc_noio(dev, enable);
    }
}

fn enable_uevent(dev: *mut Device) {
    // SAFETY: The caller supplies a live registered device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_enable_uevent(dev);
    }
}

fn block_link(dev: *mut Device) -> c_int {
    // SAFETY: The block class and device are initialized.
    unsafe { bindings::rust_helper_gendisk_lifecycle_block_link(dev) }
}

fn remove_block_link(dev: *mut Device) {
    // SAFETY: The caller owns the corresponding block-class link.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_remove_block_link(dev);
    }
}

fn create_holder_dir(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live added device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_create_holder_dir(disk) }
}

fn put_holder_dir(disk: *mut Disk) {
    // SAFETY: The caller owns the created holder-directory reference.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_put_holder_dir(disk);
    }
}

fn create_slave_dir(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live added device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_create_slave_dir(disk) }
}

fn put_slave_dir(disk: *mut Disk) {
    // SAFETY: The caller owns the created slave-directory reference.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_put_slave_dir(disk);
    }
}

fn alloc_ext_minor() -> c_int {
    // SAFETY: The global extended-minor ID allocator is retained by C.
    unsafe { bindings::rust_helper_gendisk_lifecycle_alloc_ext_minor() }
}

fn free_ext_minor(minor: c_uint) {
    // SAFETY: The caller owns the corresponding extended minor.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_free_ext_minor(minor);
    }
}

fn apply_bdi_limits(disk: *mut Disk) {
    // SAFETY: The disk owns a live bdi and request queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_apply_bdi_limits(disk);
    }
}

fn register_bdi(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a registered device and live bdi.
    unsafe { bindings::rust_helper_gendisk_lifecycle_register_bdi(disk) }
}

fn unregister_bdi(disk: *mut Disk) {
    // SAFETY: The caller owns a registered bdi.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unregister_bdi(disk);
    }
}

fn set_bdi_owner(disk: *mut Disk) {
    // SAFETY: The disk owns a live bdi and added device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_set_bdi_owner(disk);
    }
}

fn create_bdi_link(disk: *mut Disk) -> c_int {
    // SAFETY: The disk owns a registered bdi and added device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_create_bdi_link(disk) }
}

fn remove_bdi_link(disk: *mut Disk) {
    // SAFETY: The caller owns the created bdi sysfs link.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_remove_bdi_link(disk);
    }
}

fn bdev_add(part: *mut BlockDevice, dev: u32) {
    // SAFETY: The caller owns the unpublished whole-disk block device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_bdev_add(part, dev);
    }
}

fn bdev_nr_sectors(part: *mut BlockDevice) -> u64 {
    // SAFETY: The caller supplies a live whole-disk block device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_bdev_nr_sectors(part) }
}

fn bdev_set_submit_bio(part: *mut BlockDevice) {
    // SAFETY: The caller owns the unpublished whole-disk block device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_bdev_set_submit_bio(part);
    }
}

fn make_dev(major: c_uint, minor: c_uint) -> u32 {
    // SAFETY: The helper only performs retained device-number encoding.
    unsafe { bindings::rust_helper_gendisk_lifecycle_make_dev(major, minor) }
}

fn capacity(disk: *mut Disk) -> bindings::sector_t {
    // SAFETY: The caller supplies a live disk.
    unsafe { bindings::rust_helper_gendisk_lifecycle_capacity(disk) }
}

fn set_zero_capacity(disk: *mut Disk) {
    // SAFETY: The caller owns the live whole-disk capacity.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_set_zero_capacity(disk);
    }
}

fn lock_open_mutex(disk: *mut Disk) {
    // SAFETY: The caller supplies the disk whose open mutex is live.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_lock_open_mutex(disk);
    }
}

fn unlock_open_mutex(disk: *mut Disk) {
    // SAFETY: The caller holds the disk open mutex.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unlock_open_mutex(disk);
    }
}

fn unhash_parts(disk: *mut Disk) {
    // SAFETY: The caller holds the open mutex on a live disk.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_unhash_parts(disk);
    }
}

fn drop_parts(disk: *mut Disk) {
    // SAFETY: The caller holds the open mutex and owns partition teardown.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_drop_parts(disk);
    }
}

fn report_parts(disk: *mut Disk, surprise: bool) {
    // SAFETY: The caller guarantees no open mutex is held and for tenure.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_report_parts(disk, surprise);
    }
}

fn clear_part_stats(disk: *mut Disk) {
    // SAFETY: The caller owns whole-disk statistics during teardown.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_clear_part_stats(disk);
    }
}

fn reset_part_stamp(disk: *mut Disk) {
    // SAFETY: The caller owns the live whole-disk block device.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_reset_part_stamp(disk);
    }
}

fn disk_live(disk: *mut Disk) -> bool {
    // SAFETY: The caller supplies a live disk.
    unsafe { bindings::rust_helper_gendisk_lifecycle_disk_live(disk) }
}

fn disk_to_device(disk: *mut Disk) -> *mut Device {
    // SAFETY: Every allocated gendisk owns an embedded part0 device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_disk_to_device(disk) }
}

fn disk_from_device(dev: *mut Device) -> *mut Disk {
    // SAFETY: The release callback receives the embedded whole-disk device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_disk_from_device(dev) }
}

fn state_test(disk: *mut Disk, bit: c_uint) -> bool {
    // SAFETY: The caller supplies a live disk and state bit.
    unsafe { bindings::rust_helper_gendisk_lifecycle_state_test(disk, bit) }
}

fn state_set(disk: *mut Disk, bit: c_uint) {
    // SAFETY: The caller owns publication of the disk state bit.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_state_set(disk, bit);
    }
}

fn state_test_and_set(disk: *mut Disk, bit: c_uint) -> bool {
    // SAFETY: The caller owns the transition of the disk state bit.
    unsafe { bindings::rust_helper_gendisk_lifecycle_state_test_and_set(disk, bit) }
}

fn warn_once(condition: bool) {
    // SAFETY: The diagnostic helper has no pointer operands.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_warn_once(condition);
    }
}

fn might_sleep() {
    // SAFETY: The context helper has no pointer operands.
    unsafe { bindings::rust_helper_gendisk_lifecycle_might_sleep() };
}

fn assert_open_mutex_not_held(disk: *mut Disk) {
    // SAFETY: The caller supplies a live disk to lockdep.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_assert_open_mutex_not_held(disk);
    }
}

fn disk_uevent_add(disk: *mut Disk) {
    // SAFETY: The whole-disk device is live and registered.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_disk_uevent_add(disk);
    }
}

fn scan_disk(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live registered whole-disk device.
    unsafe { bindings::rust_helper_gendisk_lifecycle_scan_partitions(disk) }
}

fn update_read_lock(queue: *mut Queue) {
    // SAFETY: The caller supplies a multi-queue request queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_update_nr_hwq_read_lock(queue);
    }
}

fn update_read_unlock(queue: *mut Queue) {
    // SAFETY: The caller holds the tag-set update read lock.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_update_nr_hwq_read_unlock(queue);
    }
}

fn update_write_lock(queue: *mut Queue) {
    // SAFETY: The caller supplies a multi-queue request queue.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_update_nr_hwq_write_lock(queue);
    }
}

fn update_write_unlock(queue: *mut Queue) {
    // SAFETY: The caller holds the tag-set update write lock.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_update_nr_hwq_write_unlock(queue);
    }
}

fn memalloc_noio_save() -> c_uint {
    // SAFETY: The allocator context helper has no pointer operands.
    unsafe { bindings::rust_helper_gendisk_lifecycle_memalloc_noio_save() }
}

fn memalloc_noio_restore(saved: c_uint) {
    // SAFETY: The saved allocator flags came from the matching helper.
    unsafe {
        bindings::rust_helper_gendisk_lifecycle_memalloc_noio_restore(saved);
    }
}

/// Frees an unpublished partially initialized disk.
///
/// # Safety
///
/// The allocation must own the initialized bioset, whole-disk block device,
/// and backing-device pointer, and none of those resources may be published.
unsafe fn free_partial_disk(
    disk: *mut Disk,
    part0: *mut BlockDevice,
    bdi: *mut bindings::backing_dev_info,
) {
    clear_part_disk(part0);
    bdev_drop(part0);
    bdi_put(bdi);
    bioset_exit(disk);
    free_disk(disk);
}

/// Allocates and initializes an unpublished disk.
///
/// # Safety
///
/// `queue` must own a live reference and `key` must remain valid for the
/// lifetime of the allocation.
unsafe fn alloc_disk_node_impl(
    queue: *mut Queue,
    node_id: c_int,
    key: *mut LockClassKey,
) -> *mut Disk {
    if check_stage(Stage::DiskAlloc) {
        return core::ptr::null_mut();
    }

    let disk = alloc_disk(bindings::GFP_KERNEL, node_id);
    if disk.is_null() {
        return disk;
    }

    if check_stage(Stage::BiosetInit) {
        free_disk(disk);
        return core::ptr::null_mut();
    }
    if bioset_init(disk) != 0 {
        free_disk(disk);
        return core::ptr::null_mut();
    }

    if check_stage(Stage::BdiAlloc) {
        bioset_exit(disk);
        free_disk(disk);
        return core::ptr::null_mut();
    }
    let bdi = bdi_alloc(node_id);
    if bdi.is_null() {
        bioset_exit(disk);
        free_disk(disk);
        return core::ptr::null_mut();
    }
    // SAFETY: The newly allocated disk owns this backing device.
    unsafe { (*disk).bdi = bdi };

    // SAFETY: The caller owns the unpublished disk and queue.
    unsafe { (*disk).queue = queue };

    if check_stage(Stage::BdevAlloc) {
        bdi_put(bdi);
        bioset_exit(disk);
        free_disk(disk);
        return core::ptr::null_mut();
    }
    let part0 = bdev_alloc(disk, 0);
    if part0.is_null() {
        bdi_put(bdi);
        bioset_exit(disk);
        free_disk(disk);
        return core::ptr::null_mut();
    }
    // SAFETY: The newly allocated whole-disk partition becomes part0.
    unsafe { (*disk).part0 = part0 };

    // SAFETY: The new disk owns its unpublished initialization fields.
    unsafe {
        (*disk).node_id = node_id;
        init_open_mutex(disk);
        xa_init(disk);
    }

    if check_stage(Stage::XarrayInit) {
        // SAFETY: The unpublished disk owns its initialized xarray and partial resources.
        unsafe {
            xa_destroy(disk);
            free_partial_disk(disk, part0, bdi);
        }
        return core::ptr::null_mut();
    }
    if xa_insert_part0(disk, part0) != 0 {
        // SAFETY: The unpublished disk owns its xarray and partial resources.
        unsafe {
            xa_destroy(disk);
            free_partial_disk(disk, part0, bdi);
        }
        return core::ptr::null_mut();
    }

    if check_stage(Stage::BlkcgInit) {
        // SAFETY: The unpublished disk owns its xarray and partial resources.
        unsafe {
            xa_erase_part0(disk);
            xa_destroy(disk);
            free_partial_disk(disk, part0, bdi);
        }
        return core::ptr::null_mut();
    }
    if blkcg_init(disk) != 0 {
        // SAFETY: Block-cgroup initialization failed, so the disk still owns these resources.
        unsafe {
            xa_erase_part0(disk);
            xa_destroy(disk);
            free_partial_disk(disk, part0, bdi);
        }
        return core::ptr::null_mut();
    }

    zone_init(disk);
    random_init(disk);
    classify_device(disk);
    device_initialize(disk_to_device(disk));
    inc_diskseq(disk);
    set_queue_disk(queue, disk);
    init_completion_map(disk, key);
    init_optional_state(disk);
    init_queue_kobject(disk);
    disk
}

/// Publishes the final state of a successfully registered disk.
///
/// # Safety
///
/// `disk` must have completed all fallible registration steps.
unsafe fn add_disk_final_impl(disk: *mut Disk) {
    let dev = disk_to_device(disk);
    // SAFETY: The live disk has a valid flag layout.
    let hidden = unsafe { (*disk).flags & GENHD_FL_HIDDEN != 0 };

    if !hidden {
        // SAFETY: The whole-disk block device and device are live.
        let devt = unsafe { (*dev).devt };
        // SAFETY: The whole-disk block device is registered for the first time.
        unsafe {
            let part0 = (*disk).part0;
            bdev_add(part0, devt);
        }
        if capacity(disk) != 0 {
            observe_stage(Stage::FinalScan);
            // Scanning may fail; registration still publishes the disk.
            let _ = scan_disk(disk);
        }
        enable_uevent(dev);
        observe_stage(Stage::FinalUevent);
        disk_uevent_add(disk);
    }

    observe_stage(Stage::ApplyLimits);
    apply_bdi_limits(disk);
    observe_stage(Stage::FinalEvents);
    add_events(disk);
    observe_stage(Stage::FinalPublish);
    state_set(disk, GD_ADDED);
}

/// Rolls back the resources created by an unpublished registration.
///
/// # Safety
///
/// `disk` must own the registration transaction and each boolean must match
/// the resource that the transaction created.
unsafe fn rollback_add(
    disk: *mut Disk,
    device_added: bool,
    block_linked: bool,
    holder_created: bool,
    slave_created: bool,
    queue_registered: bool,
    bdi_registered: bool,
) {
    if bdi_registered {
        unregister_bdi(disk);
    }
    if queue_registered {
        // SAFETY: The queue was registered by this transaction.
        unsafe {
            let queue = (*disk).queue;
            bindings::rust_helper_gendisk_lifecycle_unregister_queue(disk);
            bindings::rust_helper_gendisk_lifecycle_rq_qos_exit(queue);
        }
    }
    if slave_created {
        put_slave_dir(disk);
    }
    if holder_created {
        put_holder_dir(disk);
    }
    if block_linked {
        let dev = disk_to_device(disk);
        remove_block_link(dev);
        set_memalloc_noio(dev, false);
    }
    if device_added {
        device_del(disk_to_device(disk));
    }
    // SAFETY: The disk's major number decides extended-minor cleanup.
    if unsafe { (*disk).major == BLOCK_EXT_MAJOR } {
        // SAFETY: The minor is stored in the whole-disk field.
        let minor = unsafe { (*disk).first_minor } as c_uint;
        free_ext_minor(minor);
    }
}

/// Registers an unpublished disk and all of its auxiliary state.
///
/// # Safety
///
/// `disk` must be a live unpublished allocation and optional arguments must
/// remain valid for the registration transaction.
unsafe fn add_disk_impl(
    parent: *mut Device,
    disk: *mut Disk,
    groups: *mut *const bindings::attribute_group,
    fwnode: *mut bindings::fwnode_handle,
) -> c_int {
    if check_stage(Stage::AddValidate) {
        return EINVAL;
    }

    // SAFETY: The disk and its part0 block device are live.
    unsafe {
        let part0 = (*disk).part0;
        if bdev_nr_sectors(part0) > BLK_DEV_MAX_SECTORS {
            warn_once(true);
            return EINVAL;
        }
    }

    // SAFETY: The disk owns a live queue and fops table.
    let (queue, fops) = unsafe { ((*disk).queue, (*disk).fops) };
    if fops.is_null() {
        return EINVAL;
    }
    if is_mq(queue) {
        // SAFETY: The non-null fops table owns optional submit and poll hooks.
        let invalid = unsafe { (*fops).submit_bio.is_some() || (*fops).poll_bio.is_some() };
        if invalid {
            return EINVAL;
        }
    } else {
        // SAFETY: The non-null fops table owns the required submit hook.
        if unsafe { (*fops).submit_bio.is_none() } {
            return EINVAL;
        }
        // SAFETY: The whole disk supports bio submission.
        unsafe { bdev_set_submit_bio((*disk).part0) };
    }

    if is_zoned(queue) {
        // SAFETY: The disk flags are writable during registration.
        unsafe { (*disk).flags |= GENHD_FL_NO_PART };
    }

    // SAFETY: Registration exclusively owns these layout fields.
    let (major, first_minor) = unsafe { ((*disk).major, (*disk).first_minor) };
    // SAFETY: Registration exclusively owns the partition-count field.
    let mut minors = unsafe { (*disk).minors };
    if major != 0 {
        if minors == 0 {
            warn_once(true);
            return EINVAL;
        }
        if minors > DISK_MAX_PARTS {
            log_part_limit();
            // SAFETY: Registration clamps excessive partition counts.
            unsafe { (*disk).minors = DISK_MAX_PARTS };
            minors = DISK_MAX_PARTS;
        }
        let first = i64::from(first_minor);
        let count = i64::from(minors);
        if first > MINOR_MASK
            || count > MINOR_MASK + 1
            || first.saturating_add(count) > MINOR_MASK + 1
        {
            return EINVAL;
        }
    } else {
        if minors != 0 {
            warn_once(true);
            return EINVAL;
        }
        if check_stage(Stage::AddMinor) {
            return EBUSY;
        }
        let minor = alloc_ext_minor();
        if minor < 0 {
            return minor;
        }
        // SAFETY: Registration owns these newly published device-number fields.
        unsafe {
            (*disk).major = bindings::BLOCK_EXT_MAJOR as c_int;
            (*disk).first_minor = minor;
        }
    }

    // SAFETY: Registration fields reflect the final major and minor values.
    let hidden = unsafe { (*disk).flags & GENHD_FL_HIDDEN != 0 };
    let dev = disk_to_device(disk);
    prepare_device(disk, parent, groups, fwnode, hidden);

    if check_stage(Stage::AddDevice) {
        // SAFETY: The disk owns an unpublished transaction with no added device.
        unsafe {
            rollback_add(disk, false, false, false, false, false, false);
        }
        return ENOMEM;
    }
    let ret = device_add(dev);
    if ret != 0 {
        // SAFETY: The disk owns an unpublished transaction with no added device.
        unsafe {
            rollback_add(disk, false, false, false, false, false, false);
        }
        return ret;
    }

    if check_stage(Stage::AddEvents) {
        // SAFETY: The transaction owns the added device and no later resources.
        unsafe {
            rollback_add(disk, true, false, false, false, false, false);
        }
        return ENOMEM;
    }
    let ret = alloc_events(disk);
    if ret != 0 {
        // SAFETY: The transaction owns the added device and no later resources.
        unsafe {
            rollback_add(disk, true, false, false, false, false, false);
        }
        return ret;
    }

    if check_stage(Stage::AddBlockLink) {
        // SAFETY: The transaction owns the added device and no block link.
        unsafe {
            rollback_add(disk, true, false, false, false, false, false);
        }
        return ENOMEM;
    }
    let ret = block_link(dev);
    if ret != 0 {
        // SAFETY: The transaction owns the added device and failed block link.
        unsafe {
            rollback_add(disk, true, false, false, false, false, false);
        }
        return ret;
    }
    set_memalloc_noio(dev, true);

    if check_stage(Stage::AddHolder) {
        // SAFETY: The transaction owns the device and block link only.
        unsafe {
            rollback_add(disk, true, true, false, false, false, false);
        }
        return ENOMEM;
    }
    let ret = create_holder_dir(disk);
    if ret != 0 {
        // SAFETY: The transaction owns the device and block link only.
        unsafe {
            rollback_add(disk, true, true, false, false, false, false);
        }
        return ret;
    }

    if check_stage(Stage::AddSlave) {
        // SAFETY: The transaction owns the device, block link, and holder.
        unsafe {
            rollback_add(disk, true, true, true, false, false, false);
        }
        return ENOMEM;
    }
    let ret = create_slave_dir(disk);
    if ret != 0 {
        // SAFETY: The transaction owns the device, block link, and holder.
        unsafe {
            rollback_add(disk, true, true, true, false, false, false);
        }
        return ret;
    }

    if check_stage(Stage::AddRegisterQueue) {
        // SAFETY: The transaction owns the device, links, holder, and slave.
        unsafe {
            rollback_add(disk, true, true, true, true, false, false);
        }
        return ENOMEM;
    }
    let ret = register_queue(disk);
    if ret != 0 {
        // SAFETY: The transaction owns the device, links, holder, and slave.
        unsafe {
            rollback_add(disk, true, true, true, true, false, false);
        }
        return ret;
    }

    if !hidden {
        if check_stage(Stage::AddRegisterBdi) {
            // SAFETY: The transaction owns all resources registered before bdi.
            unsafe {
                rollback_add(disk, true, true, true, true, true, false);
            }
            return ENOMEM;
        }
        let ret = register_bdi(disk);
        if ret != 0 {
            // SAFETY: The transaction owns the queue and failed bdi registration.
            unsafe {
                rollback_add(disk, true, true, true, true, true, false);
            }
            return ret;
        }
        set_bdi_owner(disk);

        if check_stage(Stage::AddBdiLink) {
            // SAFETY: The transaction owns every resource except the bdi link.
            unsafe {
                rollback_add(disk, true, true, true, true, true, true);
            }
            return ENOMEM;
        }
        let ret = create_bdi_link(disk);
        if ret != 0 {
            // SAFETY: The transaction owns every resource except the failed bdi link.
            unsafe {
                rollback_add(disk, true, true, true, true, true, true);
            }
            return ret;
        }
    } else {
        // SAFETY: A hidden whole disk still records its owned device number.
        unsafe {
            let major = (*disk).major as c_uint;
            let minor = (*disk).first_minor as c_uint;
            (*(*disk).part0).bd_dev = make_dev(major, minor);
        }
    }
    0
}

/// Registers an unpublished disk and publishes its final state.
///
/// # Safety
///
/// `disk` must be a live unpublished allocation and optional arguments must
/// remain valid for the registration transaction.
unsafe fn add_disk_fwnode_impl(
    parent: *mut Device,
    disk: *mut Disk,
    groups: *mut *const bindings::attribute_group,
    fwnode: *mut bindings::fwnode_handle,
) -> c_int {
    // SAFETY: The disk owns a live request queue.
    let queue = unsafe { (*disk).queue };
    let ret;
    if is_mq(queue) {
        let memflags = memalloc_noio_save();
        update_read_lock(queue);
        // SAFETY: The tag-set update lock stabilizes queue registration.
        ret = unsafe { add_disk_impl(parent, disk, groups, fwnode) };
        update_read_unlock(queue);
        memalloc_noio_restore(memflags);
    } else {
        // SAFETY: The caller owns the unpublished disk registration.
        ret = unsafe { add_disk_impl(parent, disk, groups, fwnode) };
    }
    if ret == 0 {
        // SAFETY: Successful registration still owns final publication.
        unsafe { add_disk_final_impl(disk) };
    }
    ret
}

fn mark_dead_transition(disk: *mut Disk) -> bool {
    if state_test_and_set(disk, GD_DEAD) {
        return false;
    }
    if state_test(disk, GD_OWNS_QUEUE) {
        // SAFETY: The live disk owns a live queue.
        let queue = unsafe { (*disk).queue };
        set_queue_flag(queue, QUEUE_FLAG_DYING);
    }
    set_zero_capacity(disk);
    // SAFETY: The live disk owns a live queue.
    let queue = unsafe { (*disk).queue };
    start_drain(queue)
}

fn report_disk_dead_impl(disk: *mut Disk, surprise: bool, stage: Stage) {
    assert_open_mutex_not_held(disk);
    observe_stage(stage);
    report_parts(disk, surprise);
}

/// Removes a disk after its multi-queue update serialization is complete.
///
/// # Safety
///
/// `disk` must be live and own its removal transaction.
unsafe fn del_gendisk_impl(disk: *mut Disk) {
    might_sleep();

    // SAFETY: The caller owns a live disk and its state and flags.
    let (live, hidden) = unsafe { (disk_live(disk), (*disk).flags & GENHD_FL_HIDDEN != 0) };
    if !live && !hidden {
        warn_once(true);
        return;
    }

    if check_stage(Stage::DelEvents) {
        return;
    }
    del_events(disk);

    observe_stage(Stage::DelUnhash);
    lock_open_mutex(disk);
    unhash_parts(disk);
    unlock_open_mutex(disk);

    if !state_test(disk, GD_DEAD) {
        report_disk_dead_impl(disk, false, Stage::DelReport);
    }

    lock_open_mutex(disk);
    observe_stage(Stage::DelDeath);
    let drain = mark_dead_transition(disk);
    // SAFETY: The live disk owns a live queue.
    let queue = unsafe { (*disk).queue };
    if drain {
        freeze_acquire(queue);
    }
    observe_stage(Stage::DelPartitions);
    drop_parts(disk);
    unlock_open_mutex(disk);

    if !hidden {
        observe_stage(Stage::DelBdi);
        remove_bdi_link(disk);
        unregister_bdi(disk);
    }

    observe_stage(Stage::DelQueue);
    unregister_queue(disk);
    // SAFETY: A live registered whole-disk device owns its holder directory pointer.
    let holder_created = unsafe { !(*(*disk).part0).bd_holder_dir.is_null() };
    if holder_created {
        put_holder_dir(disk);
    }
    // SAFETY: A successful non-hidden registration created a slave directory.
    let slave_created = unsafe { !(*disk).slave_dir.is_null() };
    if slave_created {
        put_slave_dir(disk);
    }
    clear_part_stats(disk);
    reset_part_stamp(disk);

    observe_stage(Stage::DelLinks);
    let dev = disk_to_device(disk);
    remove_block_link(dev);
    set_memalloc_noio(dev, false);

    observe_stage(Stage::DelDevice);
    device_del(dev);

    observe_stage(Stage::DelQueueCleanup);
    freeze_wait(queue);
    cancel_throttle(disk);
    sync_queue(queue);
    flush_integrity();
    if is_mq(queue) {
        cancel_mq_work(queue);
    }
    rq_qos_exit(queue);

    if !state_test(disk, GD_OWNS_QUEUE) {
        unfreeze_queue(queue);
    } else if is_mq(queue) {
        exit_mq_queue(queue);
    }
    if drain {
        unfreeze_release(queue);
    }
    observe_stage(Stage::DelFinish);
}

fn disable_elv_switch_impl(queue: *mut Queue) -> bool {
    if check_stage(Stage::DisableElv) {
        return false;
    }
    warn_once(!is_mq(queue));
    update_write_lock(queue);
    set_queue_flag(queue, QUEUE_FLAG_NO_ELV_SWITCH);
    update_write_unlock(queue);
    true
}

/// Serializes multi-queue updates and removes a disk.
///
/// # Safety
///
/// `disk` must be live and own its removal transaction.
unsafe fn del_gendisk_wrapper_impl(disk: *mut Disk) {
    // SAFETY: The caller supplies a live disk with a request queue.
    let queue = unsafe { (*disk).queue };
    if !is_mq(queue) {
        // SAFETY: The caller owns the complete disk teardown.
        unsafe { del_gendisk_impl(disk) };
        return;
    }
    if !disable_elv_switch_impl(queue) {
        return;
    }
    let memflags = memalloc_noio_save();
    update_read_lock(queue);
    // SAFETY: The read lock stabilizes queue removal while teardown runs.
    unsafe { del_gendisk_impl(disk) };
    update_read_unlock(queue);
    memalloc_noio_restore(memflags);
}

fn release_disk(dev: *mut Device) {
    let disk = disk_from_device(dev);
    observe_stage(Stage::ReleaseTrace);
    might_sleep();
    warn_once(disk_live(disk));

    // SAFETY: The disk still owns a live queue during final release.
    let queue = unsafe { (*disk).queue };
    trace_remove(queue);

    if is_mq(queue) && state_test(disk, GD_OWNS_QUEUE) && !state_test(disk, GD_ADDED) {
        observe_stage(Stage::ReleaseMq);
        sync_queue(queue);
        cancel_mq_work(queue);
        exit_mq_queue(queue);
    }

    observe_stage(Stage::ReleaseResources);
    blkcg_exit(disk);
    bioset_exit(disk);
    release_events(disk);
    random_free(disk);
    zone_release(disk);
    xa_destroy(disk);

    observe_stage(Stage::ReleaseQueue);
    queue_kobject_put(disk);
    clear_queue_disk(queue);
    put_queue(queue);

    if state_test(disk, GD_ADDED) {
        observe_stage(Stage::ReleaseCallback);
        // SAFETY: Registered disks own a valid fops table and optional callback.
        unsafe {
            let fops = (*disk).fops;
            if !fops.is_null() {
                if let Some(callback) = (*fops).free_disk {
                    callback(disk);
                }
            }
        }
    }
    observe_stage(Stage::ReleasePart);
    // SAFETY: Dropping the whole-disk block device completes gendisk release.
    unsafe {
        bdev_drop((*disk).part0);
    }
}

fn put_reference(disk: *mut Disk) {
    if check_stage(Stage::PutDisk) || disk.is_null() {
        return;
    }
    device_put(disk_to_device(disk));
}

/// Allocates and initializes a gendisk for an existing request queue.
///
/// # Safety
///
/// `queue` must own one live reference and `key` must remain valid for the
/// lifetime of the allocation.
#[export]
unsafe extern "C" fn __alloc_disk_node(
    queue: *mut Queue,
    node_id: c_int,
    key: *mut LockClassKey,
) -> *mut Disk {
    // SAFETY: The caller contract requires a live queue and valid lock key.
    unsafe { alloc_disk_node_impl(queue, node_id, key) }
}

/// Allocates and initializes a disk and its owned request queue.
///
/// # Safety
///
/// `limits` may be null, and `key` must remain valid for the disk lifetime.
#[export]
unsafe extern "C" fn __blk_alloc_disk(
    limits: *mut QueueLimits,
    node: c_int,
    key: *mut LockClassKey,
) -> *mut Disk {
    if check_stage(Stage::QueueAlloc) {
        return error_ptr(ENOMEM);
    }
    let queue = alloc_queue(limits, node);
    if queue_is_error(queue) {
        return queue_error_ptr(queue);
    }
    // SAFETY: The new queue reference is stable and the caller supplied a valid key.
    let disk = unsafe { alloc_disk_node_impl(queue, node, key) };
    if disk.is_null() {
        put_queue(queue);
        return error_ptr(ENOMEM);
    }
    state_set(disk, GD_OWNS_QUEUE);
    disk
}

/// Publishes the final state of a successfully registered gendisk.
///
/// # Safety
///
/// `disk` must have completed all fallible registration steps.
#[export]
unsafe extern "C" fn add_disk_final(disk: *mut Disk) {
    // SAFETY: The caller contract requires completed fallible registration.
    unsafe { add_disk_final_impl(disk) };
}

/// Registers a disk device and all of its fallible auxiliary state.
///
/// # Safety
///
/// `disk` must be a live unpublished allocation and optional arguments must
/// remain valid for the registration transaction.
#[export]
unsafe extern "C" fn __add_disk(
    parent: *mut Device,
    disk: *mut Disk,
    groups: *mut *const bindings::attribute_group,
    fwnode: *mut bindings::fwnode_handle,
) -> c_int {
    // SAFETY: The caller contract requires a live unpublished disk and valid arguments.
    unsafe { add_disk_impl(parent, disk, groups, fwnode) }
}

/// Registers a disk and publishes its final state.
///
/// # Safety
///
/// `disk` must be a live unpublished allocation and optional arguments must
/// remain valid for the registration transaction.
#[export]
unsafe extern "C" fn add_disk_fwnode(
    parent: *mut Device,
    disk: *mut Disk,
    groups: *mut *const bindings::attribute_group,
    fwnode: *mut bindings::fwnode_handle,
) -> c_int {
    // SAFETY: The caller contract requires a live unpublished disk and valid arguments.
    unsafe { add_disk_fwnode_impl(parent, disk, groups, fwnode) }
}

/// Registers a disk without an attached firmware node.
///
/// # Safety
///
/// `disk` must be a live unpublished allocation.
#[export]
unsafe extern "C" fn device_add_disk(
    parent: *mut Device,
    disk: *mut Disk,
    groups: *mut *const bindings::attribute_group,
) -> c_int {
    // SAFETY: The caller contract requires a live unpublished disk.
    unsafe { add_disk_fwnode_impl(parent, disk, groups, core::ptr::null_mut()) }
}

/// Reports that all partitions of a gendisk have become unavailable.
///
/// # Safety
///
/// `disk` must be live and its open mutex must not be held.
#[export]
unsafe extern "C" fn blk_report_disk_dead(disk: *mut Disk, surprise: bool) {
    report_disk_dead_impl(disk, surprise, Stage::ReportDead);
}

/// Transitions one disk to the dead state and starts queue draining.
///
/// # Safety
///
/// `disk` must be live and exclusively own this lifecycle transition.
#[export]
unsafe extern "C" fn __blk_mark_disk_dead(disk: *mut Disk) -> bool {
    if check_stage(Stage::MarkDead) {
        return false;
    }
    mark_dead_transition(disk)
}

/// Marks a gendisk dead and reports that fact to every partition.
///
/// # Safety
///
/// `disk` must be live and its open mutex must not be held.
#[export]
unsafe extern "C" fn blk_mark_disk_dead(disk: *mut Disk) {
    if check_stage(Stage::MarkDead) {
        return;
    }
    // SAFETY: The live disk owns a live queue.
    unsafe {
        let queue = (*disk).queue;
        set_queue_flag(queue, QUEUE_FLAG_DYING);
    }
    let _ = mark_dead_transition(disk);
    report_disk_dead_impl(disk, true, Stage::ReportDead);
}

/// Serializes elv-switch state against queue removal.
///
/// # Safety
///
/// `queue` must be a live multi-queue request queue.
#[export]
unsafe extern "C" fn disable_elv_switch(queue: *mut Queue) {
    let _ = disable_elv_switch_impl(queue);
}

/// Removes a gendisk registration and all auxiliary state.
///
/// # Safety
///
/// `disk` must be live and own its removal transaction.
#[export]
unsafe extern "C" fn __del_gendisk(disk: *mut Disk) {
    // SAFETY: The caller contract requires a live disk that owns removal.
    unsafe { del_gendisk_impl(disk) };
}

/// Removes a gendisk while serializing multi-queue queue updates.
///
/// # Safety
///
/// `disk` must be live and own its removal transaction.
#[export]
unsafe extern "C" fn del_gendisk(disk: *mut Disk) {
    // SAFETY: The caller contract requires a live disk that owns removal.
    unsafe { del_gendisk_wrapper_impl(disk) };
}

/// Releases a disk device after its final reference reaches zero.
///
/// # Safety
///
/// `dev` must be the embedded device of a gendisk whose lifecycle has ended.
#[export]
unsafe extern "C" fn disk_release(dev: *mut Device) {
    release_disk(dev);
}

/// Drops one gendisk device reference.
///
/// # Safety
///
/// `disk` may be null or must own one initialized device reference.
#[export]
unsafe extern "C" fn put_disk(disk: *mut Disk) {
    put_reference(disk);
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Resets gendisk lifecycle observation controls.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_reset() {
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

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Enables or disables gendisk lifecycle trace capture.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the observation count for one gendisk lifecycle stage.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the number of consumed lifecycle failures.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Requests one failure at a gendisk lifecycle stage.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the number of captured lifecycle trace entries.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_trace_count() -> c_uint {
    let count = TRACE_COUNT.load(Ordering::Acquire);
    core::cmp::min(count, TRACE_LIMIT as u32)
}

#[cfg(CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns one captured gendisk lifecycle trace entry.
#[export]
extern "C" fn rust_gendisk_lifecycle_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
