/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust gendisk lifecycle state.
 */

#ifndef _LINUX_GENDISK_LIFECYCLE_STATE_RUST_H
#define _LINUX_GENDISK_LIFECYCLE_STATE_RUST_H

#include <linux/blkdev.h>
#include <linux/device.h>
#include <linux/types.h>

struct attribute_group;
struct backing_dev_info;
struct fwnode_handle;

#ifdef CONFIG_RUST_GENDISK_LIFECYCLE_STATE

void add_disk_final(struct gendisk *disk);
int __add_disk(struct device *parent, struct gendisk *disk,
	       const struct attribute_group **groups,
	       struct fwnode_handle *fwnode);
void blk_report_disk_dead(struct gendisk *disk, bool surprise);
bool __blk_mark_disk_dead(struct gendisk *disk);
void __del_gendisk(struct gendisk *disk);
void disable_elv_switch(struct request_queue *q);
void disk_release(struct device *dev);

struct gendisk *rust_helper_gendisk_lifecycle_alloc_disk(gfp_t gfp, int node);
void rust_helper_gendisk_lifecycle_free_disk(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_bioset_init(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_bioset_exit(struct gendisk *disk);
struct backing_dev_info *rust_helper_gendisk_lifecycle_bdi_alloc(int node);
void rust_helper_gendisk_lifecycle_bdi_put(struct backing_dev_info *bdi);
struct block_device *
rust_helper_gendisk_lifecycle_bdev_alloc(struct gendisk *disk,
					 unsigned int partno);
void rust_helper_gendisk_lifecycle_bdev_drop(struct block_device *bdev);
void rust_helper_gendisk_lifecycle_clear_part_disk(struct block_device *bdev);
void rust_helper_gendisk_lifecycle_init_open_mutex(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_xa_init(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_xa_insert_part0(struct gendisk *disk,
						  struct block_device *part0);
void rust_helper_gendisk_lifecycle_xa_erase_part0(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_xa_destroy(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_blkcg_init(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_blkcg_exit(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_zone_init(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_zone_release(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_random_init(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_random_free(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_classify_device(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_device_initialize(struct device *dev);
void rust_helper_gendisk_lifecycle_inc_diskseq(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_init_completion_map(
	struct gendisk *disk, struct lock_class_key *key);
void rust_helper_gendisk_lifecycle_init_optional_state(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_init_queue_kobject(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_log_part_limit(void);

struct request_queue *
rust_helper_gendisk_lifecycle_alloc_queue(struct queue_limits *lim, int node);
bool rust_helper_gendisk_lifecycle_queue_is_error(const struct request_queue *q);
struct gendisk *
rust_helper_gendisk_lifecycle_queue_error_ptr(const struct request_queue *q);
struct gendisk *rust_helper_gendisk_lifecycle_gendisk_error_ptr(int errno);
void rust_helper_gendisk_lifecycle_put_queue(struct request_queue *q);
void rust_helper_gendisk_lifecycle_set_queue_disk(struct request_queue *q,
						  struct gendisk *disk);
void rust_helper_gendisk_lifecycle_clear_queue_disk(struct request_queue *q);
bool rust_helper_gendisk_lifecycle_is_mq(struct request_queue *q);
bool rust_helper_gendisk_lifecycle_is_zoned(struct request_queue *q);
void rust_helper_gendisk_lifecycle_set_queue_flag(struct request_queue *q,
						  unsigned int flag);
bool rust_helper_gendisk_lifecycle_start_drain(struct request_queue *q);
void rust_helper_gendisk_lifecycle_freeze_acquire(struct request_queue *q);
void rust_helper_gendisk_lifecycle_freeze_wait(struct request_queue *q);
void rust_helper_gendisk_lifecycle_cancel_mq_work(struct request_queue *q);
void rust_helper_gendisk_lifecycle_sync_queue(struct request_queue *q);
void rust_helper_gendisk_lifecycle_flush_integrity(void);
void rust_helper_gendisk_lifecycle_exit_mq_queue(struct request_queue *q);
void rust_helper_gendisk_lifecycle_unfreeze_queue(struct request_queue *q);
void rust_helper_gendisk_lifecycle_unfreeze_release(struct request_queue *q);
void rust_helper_gendisk_lifecycle_rq_qos_exit(struct request_queue *q);
int rust_helper_gendisk_lifecycle_register_queue(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_unregister_queue(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_cancel_throttle(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_trace_remove(struct request_queue *q);
void rust_helper_gendisk_lifecycle_queue_kobject_put(struct gendisk *disk);

int rust_helper_gendisk_lifecycle_alloc_events(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_add_events(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_del_events(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_release_events(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_prepare_device(
	struct gendisk *disk, struct device *parent,
	const struct attribute_group **groups, struct fwnode_handle *fwnode,
	bool hidden);
int rust_helper_gendisk_lifecycle_device_add(struct device *dev);
void rust_helper_gendisk_lifecycle_device_del(struct device *dev);
void rust_helper_gendisk_lifecycle_put_device(struct device *dev);
void rust_helper_gendisk_lifecycle_pm_runtime_memalloc_noio(struct device *dev,
							    bool enable);
void rust_helper_gendisk_lifecycle_enable_uevent(struct device *dev);
int rust_helper_gendisk_lifecycle_block_link(struct device *dev);
void rust_helper_gendisk_lifecycle_remove_block_link(struct device *dev);
int rust_helper_gendisk_lifecycle_create_holder_dir(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_put_holder_dir(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_create_slave_dir(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_put_slave_dir(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_alloc_ext_minor(void);
void rust_helper_gendisk_lifecycle_free_ext_minor(unsigned int minor);

void rust_helper_gendisk_lifecycle_apply_bdi_limits(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_register_bdi(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_unregister_bdi(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_set_bdi_owner(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_create_bdi_link(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_remove_bdi_link(struct gendisk *disk);

void rust_helper_gendisk_lifecycle_bdev_add(struct block_device *part,
					    dev_t dev);
unsigned long long
rust_helper_gendisk_lifecycle_bdev_nr_sectors(struct block_device *part);
void rust_helper_gendisk_lifecycle_bdev_set_submit_bio(
	struct block_device *part);
dev_t rust_helper_gendisk_lifecycle_make_dev(unsigned int major,
					     unsigned int minor);
sector_t rust_helper_gendisk_lifecycle_capacity(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_set_zero_capacity(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_lock_open_mutex(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_unlock_open_mutex(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_unhash_parts(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_drop_parts(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_report_parts(struct gendisk *disk,
						bool surprise);
void rust_helper_gendisk_lifecycle_clear_part_stats(struct gendisk *disk);
void rust_helper_gendisk_lifecycle_reset_part_stamp(struct gendisk *disk);
bool rust_helper_gendisk_lifecycle_disk_live(struct gendisk *disk);
struct device *
rust_helper_gendisk_lifecycle_disk_to_device(struct gendisk *disk);
struct gendisk *
rust_helper_gendisk_lifecycle_disk_from_device(struct device *dev);
bool rust_helper_gendisk_lifecycle_state_test(struct gendisk *disk,
					      unsigned int bit);
void rust_helper_gendisk_lifecycle_state_set(struct gendisk *disk,
					     unsigned int bit);
bool rust_helper_gendisk_lifecycle_state_test_and_set(struct gendisk *disk,
						      unsigned int bit);
void rust_helper_gendisk_lifecycle_warn_once(bool condition);
void rust_helper_gendisk_lifecycle_might_sleep(void);
void rust_helper_gendisk_lifecycle_assert_open_mutex_not_held(
	struct gendisk *disk);
void rust_helper_gendisk_lifecycle_disk_uevent_add(struct gendisk *disk);
int rust_helper_gendisk_lifecycle_scan_partitions(struct gendisk *disk);

void rust_helper_gendisk_lifecycle_update_nr_hwq_read_lock(
	struct request_queue *q);
void rust_helper_gendisk_lifecycle_update_nr_hwq_read_unlock(
	struct request_queue *q);
void rust_helper_gendisk_lifecycle_update_nr_hwq_write_lock(
	struct request_queue *q);
void rust_helper_gendisk_lifecycle_update_nr_hwq_write_unlock(
	struct request_queue *q);
unsigned int rust_helper_gendisk_lifecycle_memalloc_noio_save(void);
void rust_helper_gendisk_lifecycle_memalloc_noio_restore(unsigned int flags);

#ifdef CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST

#define RUST_GENDISK_LIFECYCLE_TEST_DISK_ALLOC 0
#define RUST_GENDISK_LIFECYCLE_TEST_BIOSET_INIT 1
#define RUST_GENDISK_LIFECYCLE_TEST_BDI_ALLOC 2
#define RUST_GENDISK_LIFECYCLE_TEST_BDEV_ALLOC 3
#define RUST_GENDISK_LIFECYCLE_TEST_XARRAY_INSERT 4
#define RUST_GENDISK_LIFECYCLE_TEST_BLKCG_INIT 5
#define RUST_GENDISK_LIFECYCLE_TEST_QUEUE_ALLOC 6
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_VALIDATE 7
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_MINOR 8
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_DEVICE 9
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_EVENTS 10
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_BLOCK_LINK 11
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_HOLDER 12
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_SLAVE 13
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_QUEUE 14
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_BDI 15
#define RUST_GENDISK_LIFECYCLE_TEST_ADD_BDI_LINK 16
#define RUST_GENDISK_LIFECYCLE_TEST_FINAL_SCAN 17
#define RUST_GENDISK_LIFECYCLE_TEST_FINAL_UEVENT 18
#define RUST_GENDISK_LIFECYCLE_TEST_APPLY_LIMITS 19
#define RUST_GENDISK_LIFECYCLE_TEST_FINAL_EVENTS 20
#define RUST_GENDISK_LIFECYCLE_TEST_FINAL_PUBLISH 21
#define RUST_GENDISK_LIFECYCLE_TEST_REPORT_DEAD 22
#define RUST_GENDISK_LIFECYCLE_TEST_MARK_DEAD 23
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_EVENTS 24
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_UNHASH 25
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_REPORT 26
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_DEATH 27
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_PARTITIONS 28
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_BDI 29
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_QUEUE 30
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_LINKS 31
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_DEVICE 32
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_QUEUE_CLEANUP 33
#define RUST_GENDISK_LIFECYCLE_TEST_DEL_FINISH 34
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_TRACE 35
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_MQ 36
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_RESOURCES 37
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_QUEUE 38
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_CALLBACK 39
#define RUST_GENDISK_LIFECYCLE_TEST_RELEASE_PART 40
#define RUST_GENDISK_LIFECYCLE_TEST_DISABLE_ELV 41
#define RUST_GENDISK_LIFECYCLE_TEST_PUT_DISK 42

void rust_gendisk_lifecycle_test_reset(void);
void rust_gendisk_lifecycle_test_capture(bool enable);
unsigned int rust_gendisk_lifecycle_test_count(unsigned int stage);
unsigned int rust_gendisk_lifecycle_test_failure_count(void);
void rust_gendisk_lifecycle_test_fail_next(unsigned int stage);
unsigned int rust_gendisk_lifecycle_test_trace_count(void);
unsigned int rust_gendisk_lifecycle_test_trace_at(unsigned int index);

#endif /* CONFIG_GENDISK_LIFECYCLE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_GENDISK_LIFECYCLE_STATE */

#endif /* _LINUX_GENDISK_LIFECYCLE_STATE_RUST_H */
