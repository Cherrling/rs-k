// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/backing-dev.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/gendisk-lifecycle-state-rust.h>
#include <linux/kobject.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/workqueue.h>

#include "../../block/blk.h"

#define GENDISK_LIFECYCLE_TEST_WORKERS 4
#define GENDISK_LIFECYCLE_TEST_ITERATIONS 8
#define GENDISK_LIFECYCLE_TEST_TIMEOUT_MS 30000

static struct lock_class_key gendisk_lifecycle_test_key;

struct gendisk_lifecycle_test_state {
	atomic_t frees;
};

struct gendisk_lifecycle_test_worker {
	struct work_struct work;
	unsigned int index;
	struct completion done;
	int error;
};

static void gendisk_lifecycle_test_submit_bio(struct bio *bio)
{
	bio_io_error(bio);
}

static void gendisk_lifecycle_test_free_disk(struct gendisk *disk)
{
	struct gendisk_lifecycle_test_state *state = disk->private_data;

	atomic_inc(&state->frees);
}

static const struct block_device_operations gendisk_lifecycle_test_fops = {
	.submit_bio = gendisk_lifecycle_test_submit_bio,
	.free_disk = gendisk_lifecycle_test_free_disk,
};

static const struct block_device_operations gendisk_lifecycle_test_mq_fops = {
	.free_disk = gendisk_lifecycle_test_free_disk,
};

static blk_status_t
gendisk_lifecycle_test_queue_rq(struct blk_mq_hw_ctx *hctx,
				const struct blk_mq_queue_data *bd)
{
	return BLK_STS_NOTSUPP;
}

static const struct blk_mq_ops gendisk_lifecycle_test_mq_ops = {
	.queue_rq = gendisk_lifecycle_test_queue_rq,
};

static void
gendisk_lifecycle_test_prepare(struct gendisk *disk,
			       struct gendisk_lifecycle_test_state *state,
			       const char *name, bool hidden,
			       const struct block_device_operations *fops)
{
	disk->major = 0;
	disk->first_minor = 0;
	disk->minors = 0;
	strscpy(disk->disk_name, name, sizeof(disk->disk_name));
	disk->flags = hidden ? GENHD_FL_HIDDEN : 0;
	disk->fops = fops;
	disk->private_data = state;
}

static struct gendisk *
gendisk_test_alloc(struct gendisk_lifecycle_test_state *state, const char *name,
		   bool hidden)
{
	struct gendisk *disk;

	disk = __blk_alloc_disk(NULL, NUMA_NO_NODE,
				&gendisk_lifecycle_test_key);
	if (IS_ERR_OR_NULL(disk))
		return disk;
	gendisk_lifecycle_test_prepare(disk, state, name, hidden,
				       &gendisk_lifecycle_test_fops);
	return disk;
}

static void gendisk_lifecycle_test_release_disk(struct gendisk *disk)
{
	put_disk(disk);
}

static void gendisk_lifecycle_test_remove_disk(struct gendisk *disk)
{
	del_gendisk(disk);
	gendisk_lifecycle_test_release_disk(disk);
}

static void gendisk_lifecycle_test_alloc_owned(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct request_queue *queue;
	struct queue_limits limits = {};
	struct gendisk *owned;
	struct gendisk *external;

	atomic_set(&state.frees, 0);
	owned = gendisk_test_alloc(&state, "kunit-gendisk-owned", true);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(owned));
	KUNIT_EXPECT_TRUE(test, test_bit(GD_OWNS_QUEUE, &owned->state));
	KUNIT_EXPECT_PTR_EQ(test, owned->queue->disk, owned);
	KUNIT_EXPECT_PTR_EQ(test, owned->part0->bd_disk, owned);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(&owned->part_tbl, 0), owned->part0);
	KUNIT_EXPECT_PTR_EQ(test, disk_to_dev(owned)->class, &block_class);
	KUNIT_EXPECT_PTR_EQ(test, disk_to_dev(owned)->type, &disk_type);
	KUNIT_EXPECT_EQ(test, 1, kref_read(&owned->queue_kobj.kref));
	gendisk_lifecycle_test_release_disk(owned);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&state.frees));

	queue = blk_alloc_queue(&limits, NUMA_NO_NODE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(queue));
	external = __alloc_disk_node(queue, NUMA_NO_NODE,
				     &gendisk_lifecycle_test_key);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(external));
	KUNIT_EXPECT_FALSE(test, test_bit(GD_OWNS_QUEUE, &external->state));
	KUNIT_EXPECT_PTR_EQ(test, external->queue, queue);
	KUNIT_EXPECT_PTR_EQ(test, queue->disk, external);
	KUNIT_EXPECT_PTR_EQ(test, external->part0->bd_disk, external);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(&external->part_tbl, 0),
			    external->part0);
	gendisk_lifecycle_test_prepare(external, &state,
				       "kunit-gendisk-external", true,
				       &gendisk_lifecycle_test_fops);
	KUNIT_EXPECT_PTR_EQ(test, external->part0->bd_disk, external);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&state.frees));
	gendisk_lifecycle_test_release_disk(external);
}

static void gendisk_lifecycle_test_register_nonhidden(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct gendisk *disk;
	struct request_queue *queue;
	const char *name = "kunit-gendisk-register";
	int ret;

	atomic_set(&state.frees, 0);
	disk = gendisk_test_alloc(&state, name, false);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
	queue = disk->queue;
	ret = add_disk_fwnode(NULL, disk, NULL, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &disk->state));
	KUNIT_EXPECT_TRUE(test, disk_live(disk));
	KUNIT_EXPECT_TRUE(test, blk_queue_registered(queue));
	KUNIT_EXPECT_EQ(test, 1, kref_read(&disk->queue_kobj.kref));
	KUNIT_EXPECT_TRUE(test, disk->part0->bd_holder_dir);
	KUNIT_EXPECT_TRUE(test, disk->slave_dir);
	KUNIT_EXPECT_TRUE(test, disk->bdi->dev);
	KUNIT_EXPECT_EQ(test, disk_to_dev(disk)->devt, disk_devt(disk));

	del_gendisk(disk);
	KUNIT_EXPECT_FALSE(test, disk_live(disk));
	KUNIT_EXPECT_TRUE(test, test_bit(GD_DEAD, &disk->state));
	KUNIT_EXPECT_TRUE(test, blk_queue_dying(queue));
	KUNIT_EXPECT_FALSE(test, blk_queue_registered(queue));
	KUNIT_EXPECT_EQ(test, 1, kref_read(&disk->queue_kobj.kref));
	KUNIT_EXPECT_EQ(test, 0, get_capacity(disk));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&state.frees));
	gendisk_lifecycle_test_release_disk(disk);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
}

static void gendisk_lifecycle_test_hidden_lifecycle(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct gendisk *disk;
	const char *name = "kunit-gendisk-hidden";
	int ret;

	atomic_set(&state.frees, 0);
	disk = gendisk_test_alloc(&state, name, true);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
	ret = device_add_disk(NULL, disk, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &disk->state));
	KUNIT_EXPECT_FALSE(test, disk_live(disk));
	KUNIT_EXPECT_EQ(test, disk->part0->bd_dev, disk_devt(disk));
	KUNIT_EXPECT_NULL(test, disk->bdi->dev);
	gendisk_lifecycle_test_remove_disk(disk);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
}

static void gendisk_lifecycle_test_rollback_duplicate(struct kunit *test)
{
	struct gendisk_lifecycle_test_state first_state;
	struct gendisk_lifecycle_test_state second_state;
	struct gendisk *first;
	struct gendisk *second;
	int ret;

	atomic_set(&first_state.frees, 0);
	atomic_set(&second_state.frees, 0);
	first = gendisk_test_alloc(&first_state, "kunit-gendisk-duplicate",
				   true);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(first));
	ret = device_add_disk(NULL, first, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);

	second = gendisk_test_alloc(&second_state, "kunit-gendisk-duplicate",
				    true);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(second));
	ret = device_add_disk(NULL, second, NULL);
	KUNIT_ASSERT_LT(test, ret, 0);
	KUNIT_EXPECT_FALSE(test, test_bit(GD_ADDED, &second->state));
	KUNIT_EXPECT_FALSE(test, blk_queue_registered(second->queue));

	second->major = 0;
	second->first_minor = 0;
	second->minors = 0;
	strscpy(second->disk_name, "kunit-gendisk-recovered",
		sizeof(second->disk_name));
	ret = device_add_disk(NULL, second, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &second->state));

	gendisk_lifecycle_test_remove_disk(first);
	gendisk_lifecycle_test_remove_disk(second);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&first_state.frees));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&second_state.frees));
}

static void gendisk_lifecycle_test_death_state(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct gendisk *disk;
	const char *name = "kunit-gendisk-death";
	int ret;

	atomic_set(&state.frees, 0);
	disk = gendisk_test_alloc(&state, name, false);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
	ret = device_add_disk(NULL, disk, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	set_capacity(disk, 4096);
	KUNIT_EXPECT_EQ(test, 4096, get_capacity(disk));

	blk_mark_disk_dead(disk);
	KUNIT_EXPECT_TRUE(test, test_bit(GD_DEAD, &disk->state));
	KUNIT_EXPECT_EQ(test, 0, get_capacity(disk));
	KUNIT_EXPECT_TRUE(test, blk_queue_dying(disk->queue));
	blk_mark_disk_dead(disk);
	KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &disk->state));
	gendisk_lifecycle_test_remove_disk(disk);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
}

static void gendisk_lifecycle_test_mq_lifecycle(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct blk_mq_tag_set set;
	struct gendisk *disk;
	int ret;

	atomic_set(&state.frees, 0);
	ret = blk_mq_alloc_sq_tag_set(&set, &gendisk_lifecycle_test_mq_ops, 8,
				      BLK_MQ_F_NO_SCHED_BY_DEFAULT);
	KUNIT_ASSERT_EQ(test, 0, ret);
	disk = __blk_mq_alloc_disk(&set, NULL, NULL,
				   &gendisk_lifecycle_test_key);
	if (IS_ERR_OR_NULL(disk)) {
		blk_mq_free_tag_set(&set);
		KUNIT_FAIL(test, "failed to allocate an mq gendisk");
		return;
	}
	gendisk_lifecycle_test_prepare(disk, &state, "kunit-gendisk-mq", true,
				       &gendisk_lifecycle_test_mq_fops);
	ret = device_add_disk(NULL, disk, NULL);
	if (ret) {
		gendisk_lifecycle_test_release_disk(disk);
		blk_mq_free_tag_set(&set);
		KUNIT_FAIL(test, "failed to register an mq gendisk: %d", ret);
		return;
	}
	KUNIT_ASSERT_TRUE(test, queue_is_mq(disk->queue));

	del_gendisk(disk);
	KUNIT_EXPECT_TRUE(test, test_bit(QUEUE_FLAG_NO_ELV_SWITCH,
					 &disk->queue->queue_flags));
	KUNIT_EXPECT_TRUE(test, test_bit(GD_DEAD, &disk->state));
	KUNIT_EXPECT_FALSE(test, blk_queue_registered(disk->queue));
	gendisk_lifecycle_test_release_disk(disk);
	blk_mq_free_tag_set(&set);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
}

static void gendisk_lifecycle_test_worker(struct work_struct *work)
{
	struct gendisk_lifecycle_test_worker *worker =
		container_of(work, struct gendisk_lifecycle_test_worker, work);
	unsigned int iteration;

	for (iteration = 0; iteration < GENDISK_LIFECYCLE_TEST_ITERATIONS;
	     iteration++) {
		struct gendisk_lifecycle_test_state state;
		struct gendisk *disk;
		char name[32];
		int ret;

		atomic_set(&state.frees, 0);
		snprintf(name, sizeof(name), "kunit-gendisk-%u-%u",
			 worker->index, iteration);
		disk = gendisk_test_alloc(&state, name, true);
		if (IS_ERR_OR_NULL(disk)) {
			worker->error = IS_ERR(disk) ? PTR_ERR(disk) : -ENOMEM;
			goto out;
		}
		ret = device_add_disk(NULL, disk, NULL);
		if (ret) {
			worker->error = ret;
			gendisk_lifecycle_test_release_disk(disk);
			goto out;
		}
		gendisk_lifecycle_test_remove_disk(disk);
		if (atomic_read(&state.frees) != 1) {
			worker->error = -EUCLEAN;
			goto out;
		}
	}
out:
	complete(&worker->done);
}

static void gendisk_lifecycle_test_concurrent(struct kunit *test)
{
	struct gendisk_lifecycle_test_worker *workers;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	workers = kunit_kcalloc(test, GENDISK_LIFECYCLE_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < GENDISK_LIFECYCLE_TEST_WORKERS; index++) {
		workers[index].index = index;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, gendisk_lifecycle_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < GENDISK_LIFECYCLE_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(GENDISK_LIFECYCLE_TEST_TIMEOUT_MS);

		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done, timeout));
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

#ifdef CONFIG_RUST_GENDISK_LIFECYCLE_STATE
static const unsigned int gendisk_lifecycle_alloc_failures[] = {
	RUST_GENDISK_LIFECYCLE_TEST_DISK_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_BIOSET_INIT,
	RUST_GENDISK_LIFECYCLE_TEST_BDI_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_BDEV_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_XARRAY_INSERT,
	RUST_GENDISK_LIFECYCLE_TEST_BLKCG_INIT,
	RUST_GENDISK_LIFECYCLE_TEST_QUEUE_ALLOC,
};

static const unsigned int gendisk_lifecycle_register_failures[] = {
	RUST_GENDISK_LIFECYCLE_TEST_ADD_VALIDATE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_MINOR,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_DEVICE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_EVENTS,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_BLOCK_LINK,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_HOLDER,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_SLAVE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_QUEUE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_BDI,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_BDI_LINK,
};

static void gendisk_lifecycle_test_failure_recovery(struct kunit *test)
{
	unsigned int consumed = 0;
	unsigned int index;

	rust_gendisk_lifecycle_test_reset();
	for (index = 0; index < ARRAY_SIZE(gendisk_lifecycle_alloc_failures);
	     index++) {
		struct gendisk *disk;

		rust_gendisk_lifecycle_test_fail_next(
			gendisk_lifecycle_alloc_failures[index]);
		disk = __blk_alloc_disk(NULL, NUMA_NO_NODE,
					&gendisk_lifecycle_test_key);
		KUNIT_ASSERT_TRUE(test, IS_ERR(disk));
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(disk));
		consumed++;
		KUNIT_EXPECT_EQ(test, consumed,
				rust_gendisk_lifecycle_test_failure_count());
	}

	for (index = 0; index < ARRAY_SIZE(gendisk_lifecycle_register_failures);
	     index++) {
		struct gendisk_lifecycle_test_state state;
		struct gendisk *disk;
		char name[32];
		unsigned int stage = gendisk_lifecycle_register_failures[index];
		int expected = -ENOMEM;
		int ret;

		if (stage == RUST_GENDISK_LIFECYCLE_TEST_ADD_VALIDATE)
			expected = -EINVAL;
		else if (stage == RUST_GENDISK_LIFECYCLE_TEST_ADD_MINOR)
			expected = -EBUSY;
		atomic_set(&state.frees, 0);
		snprintf(name, sizeof(name), "kunit-gendisk-rollback-%u",
			 index);
		disk = gendisk_test_alloc(&state, name, false);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
		rust_gendisk_lifecycle_test_fail_next(stage);
		ret = device_add_disk(NULL, disk, NULL);
		KUNIT_EXPECT_EQ(test, expected, ret);
		KUNIT_EXPECT_FALSE(test, test_bit(GD_ADDED, &disk->state));
		KUNIT_EXPECT_FALSE(test, blk_queue_registered(disk->queue));
		consumed++;
		KUNIT_EXPECT_EQ(test, consumed,
				rust_gendisk_lifecycle_test_failure_count());
		gendisk_lifecycle_test_release_disk(disk);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&state.frees));
	}

	{
		struct gendisk_lifecycle_test_state state;
		struct gendisk *disk;
		int ret;

		atomic_set(&state.frees, 0);
		disk = gendisk_test_alloc(&state, "kunit-gendisk-del-put",
					  false);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
		ret = device_add_disk(NULL, disk, NULL);
		KUNIT_ASSERT_EQ(test, 0, ret);

		rust_gendisk_lifecycle_test_fail_next(
			RUST_GENDISK_LIFECYCLE_TEST_DEL_EVENTS);
		del_gendisk(disk);
		KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &disk->state));
		KUNIT_EXPECT_TRUE(test, disk_live(disk));
		KUNIT_EXPECT_TRUE(test, blk_queue_registered(disk->queue));
		consumed++;
		KUNIT_EXPECT_EQ(test, consumed,
				rust_gendisk_lifecycle_test_failure_count());

		del_gendisk(disk);
		KUNIT_EXPECT_FALSE(test, disk_live(disk));
		rust_gendisk_lifecycle_test_fail_next(
			RUST_GENDISK_LIFECYCLE_TEST_PUT_DISK);
		gendisk_lifecycle_test_release_disk(disk);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&state.frees));
		consumed++;
		KUNIT_EXPECT_EQ(test, consumed,
				rust_gendisk_lifecycle_test_failure_count());
		gendisk_lifecycle_test_release_disk(disk);
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
	}

	{
		struct gendisk_lifecycle_test_state state;
		struct blk_mq_tag_set set;
		struct gendisk *disk;
		int ret;

		atomic_set(&state.frees, 0);
		ret = blk_mq_alloc_sq_tag_set(&set,
					      &gendisk_lifecycle_test_mq_ops, 8,
					      BLK_MQ_F_NO_SCHED_BY_DEFAULT);
		KUNIT_ASSERT_EQ(test, 0, ret);
		disk = __blk_mq_alloc_disk(&set, NULL, NULL,
					   &gendisk_lifecycle_test_key);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
		gendisk_lifecycle_test_prepare(disk, &state,
					       "kunit-gendisk-fail-elv", true,
					       &gendisk_lifecycle_test_mq_fops);
		ret = device_add_disk(NULL, disk, NULL);
		KUNIT_ASSERT_EQ(test, 0, ret);

		rust_gendisk_lifecycle_test_fail_next(
			RUST_GENDISK_LIFECYCLE_TEST_DISABLE_ELV);
		del_gendisk(disk);
		KUNIT_EXPECT_TRUE(test, test_bit(GD_ADDED, &disk->state));
		KUNIT_EXPECT_FALSE(test, disk_live(disk));
		KUNIT_EXPECT_TRUE(test, blk_queue_registered(disk->queue));
		KUNIT_EXPECT_FALSE(test, test_bit(QUEUE_FLAG_NO_ELV_SWITCH,
						  &disk->queue->queue_flags));
		consumed++;
		KUNIT_EXPECT_EQ(test, consumed,
				rust_gendisk_lifecycle_test_failure_count());

		del_gendisk(disk);
		KUNIT_EXPECT_FALSE(test, blk_queue_registered(disk->queue));
		gendisk_lifecycle_test_release_disk(disk);
		blk_mq_free_tag_set(&set);
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));
	}
	rust_gendisk_lifecycle_test_reset();
}

static const unsigned int gendisk_lifecycle_expected_trace[] = {
	RUST_GENDISK_LIFECYCLE_TEST_QUEUE_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_DISK_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_BIOSET_INIT,
	RUST_GENDISK_LIFECYCLE_TEST_BDI_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_BDEV_ALLOC,
	RUST_GENDISK_LIFECYCLE_TEST_XARRAY_INSERT,
	RUST_GENDISK_LIFECYCLE_TEST_BLKCG_INIT,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_VALIDATE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_MINOR,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_DEVICE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_EVENTS,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_BLOCK_LINK,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_HOLDER,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_SLAVE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_QUEUE,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_REGISTER_BDI,
	RUST_GENDISK_LIFECYCLE_TEST_ADD_BDI_LINK,
	RUST_GENDISK_LIFECYCLE_TEST_FINAL_UEVENT,
	RUST_GENDISK_LIFECYCLE_TEST_APPLY_LIMITS,
	RUST_GENDISK_LIFECYCLE_TEST_FINAL_EVENTS,
	RUST_GENDISK_LIFECYCLE_TEST_FINAL_PUBLISH,
	RUST_GENDISK_LIFECYCLE_TEST_MARK_DEAD,
	RUST_GENDISK_LIFECYCLE_TEST_REPORT_DEAD,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_EVENTS,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_UNHASH,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_DEATH,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_PARTITIONS,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_BDI,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_QUEUE,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_LINKS,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_DEVICE,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_QUEUE_CLEANUP,
	RUST_GENDISK_LIFECYCLE_TEST_DEL_FINISH,
	RUST_GENDISK_LIFECYCLE_TEST_PUT_DISK,
	RUST_GENDISK_LIFECYCLE_TEST_RELEASE_TRACE,
	RUST_GENDISK_LIFECYCLE_TEST_RELEASE_RESOURCES,
	RUST_GENDISK_LIFECYCLE_TEST_RELEASE_QUEUE,
	RUST_GENDISK_LIFECYCLE_TEST_RELEASE_CALLBACK,
	RUST_GENDISK_LIFECYCLE_TEST_RELEASE_PART,
};

static void gendisk_lifecycle_test_trace(struct kunit *test)
{
	struct gendisk_lifecycle_test_state state;
	struct gendisk *disk;
	unsigned int index;
	int ret;

	rust_gendisk_lifecycle_test_reset();
	rust_gendisk_lifecycle_test_capture(true);
	atomic_set(&state.frees, 0);
	disk = gendisk_test_alloc(&state, "kunit-gendisk-trace", false);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(disk));
	ret = device_add_disk(NULL, disk, NULL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	blk_mark_disk_dead(disk);
	del_gendisk(disk);
	gendisk_lifecycle_test_release_disk(disk);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&state.frees));

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(gendisk_lifecycle_expected_trace),
			rust_gendisk_lifecycle_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(gendisk_lifecycle_expected_trace);
	     index++) {
		KUNIT_EXPECT_EQ(test, gendisk_lifecycle_expected_trace[index],
				rust_gendisk_lifecycle_test_trace_at(index));
		KUNIT_EXPECT_EQ(
			test, 1,
			rust_gendisk_lifecycle_test_count(
				gendisk_lifecycle_expected_trace[index]));
	}
	rust_gendisk_lifecycle_test_reset();
}
#endif

static struct kunit_case gendisk_lifecycle_state_test_cases[] = {
	KUNIT_CASE(gendisk_lifecycle_test_alloc_owned),
	KUNIT_CASE(gendisk_lifecycle_test_register_nonhidden),
	KUNIT_CASE(gendisk_lifecycle_test_hidden_lifecycle),
	KUNIT_CASE(gendisk_lifecycle_test_rollback_duplicate),
	KUNIT_CASE(gendisk_lifecycle_test_death_state),
	KUNIT_CASE(gendisk_lifecycle_test_mq_lifecycle),
	KUNIT_CASE(gendisk_lifecycle_test_concurrent),
#ifdef CONFIG_RUST_GENDISK_LIFECYCLE_STATE
	KUNIT_CASE(gendisk_lifecycle_test_failure_recovery),
	KUNIT_CASE(gendisk_lifecycle_test_trace),
#endif
	{}
};

static struct kunit_suite gendisk_lifecycle_state_test_suite = {
	.name = "gendisk_lifecycle_state",
	.test_cases = gendisk_lifecycle_state_test_cases,
};

kunit_test_suite(gendisk_lifecycle_state_test_suite);
