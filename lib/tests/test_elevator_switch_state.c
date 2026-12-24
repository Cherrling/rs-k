// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/blk-mq.h>
#include <linux/blkdev.h>
#include <linux/completion.h>
#include <linux/elevator-switch-state-rust.h>
#include <linux/iocontext.h>
#include <linux/kobject.h>
#include <linux/list.h>
#include <linux/mutex.h>
#include <linux/rwsem.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/workqueue.h>

#include "../../block/blk.h"
#include "../../block/blk-mq-sched.h"
#include "../../block/elevator.h"

#define ELEVATOR_TEST_WORKERS 4
#define ELEVATOR_TEST_ITERATIONS 16
#define ELEVATOR_TEST_TIMEOUT_MS 30000

struct elevator_switch_test {
	struct gendisk disk;
	struct request_queue queue;
	struct blk_mq_tag_set set;
	struct elevator_type old_type;
	struct elevator_type new_type;
	struct elevator_queue synthetic;
};

struct elevator_switch_worker {
	struct work_struct work;
	struct elevator_switch_test *fixture;
	struct elevator_type type;
	struct completion done;
	char name[32];
	char output[1024];
	int error;
};

static void elevator_test_finish_request(struct request *rq)
{
}

static void elevator_test_insert_requests(struct blk_mq_hw_ctx *hctx,
					  struct list_head *list,
					  blk_insert_t flags)
{
}

static struct request *
elevator_test_dispatch_request(struct blk_mq_hw_ctx *hctx)
{
	return NULL;
}

#ifdef CONFIG_RUST_ELEVATOR_SWITCH_STATE

static int elevator_test_init_sched(struct request_queue *q,
				    struct elevator_queue *e)
{
	q->elevator = e;
	return 0;
}

static ssize_t elevator_test_show(struct elevator_queue *e, char *page)
{
	return 17;
}

static ssize_t elevator_test_store(struct elevator_queue *e, const char *page,
				   size_t length)
{
	return 19;
}

#endif /* CONFIG_RUST_ELEVATOR_SWITCH_STATE */

static void elevator_test_init_type(struct elevator_type *type,
				    const char *name)
{
	memset(type, 0, sizeof(*type));
	type->elevator_name = name;
	type->ops.finish_request = elevator_test_finish_request;
	type->ops.insert_requests = elevator_test_insert_requests;
	type->ops.dispatch_request = elevator_test_dispatch_request;
}

static struct elevator_switch_test *elevator_test_fixture(struct kunit *test)
{
	struct elevator_switch_test *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);

	ctx->queue.node = 0;
	ctx->queue.disk = &ctx->disk;
	ctx->queue.tag_set = &ctx->set;
	ctx->queue.mq_freeze_depth = 1;
	ctx->disk.queue = &ctx->queue;
	ctx->set.queue_depth = 128;

	mutex_init(&ctx->queue.elevator_lock);
	mutex_init(&ctx->queue.sysfs_lock);
	mutex_init(&ctx->queue.debugfs_mutex);
	init_rwsem(&ctx->set.update_nr_hwq_lock);

	return ctx;
}

#ifdef CONFIG_RUST_ELEVATOR_SWITCH_STATE

static struct elevator_tags *elevator_test_alloc_tags(unsigned int requests)
{
	struct elevator_tags *tags;

	tags = kmalloc_obj(*tags, GFP_KERNEL);
	if (!tags)
		return NULL;
	tags->nr_hw_queues = 0;
	tags->nr_requests = requests;
	return tags;
}

static void elevator_test_release_queue(struct elevator_switch_test *ctx,
					struct elevator_queue *elevator,
					struct elevator_resources *resources,
					struct elevator_type *type)
{
	if (elevator) {
		blk_mq_free_sched_res(resources, type, &ctx->set);
		kobject_put(&elevator->kobj);
	}
}

#endif /* CONFIG_RUST_ELEVATOR_SWITCH_STATE */

static void elevator_test_alloc_release(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources resources = {
		.data = (void *)0x1234,
	};
	struct elevator_queue *elevator;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-alloc");

	elevator = elevator_alloc(&ctx->queue, &ctx->new_type, &resources);
	KUNIT_ASSERT_NOT_NULL(test, elevator);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->new_type, elevator->type);
	KUNIT_EXPECT_NULL(test, elevator->et);
	KUNIT_EXPECT_PTR_EQ(test, resources.data, elevator->elevator_data);
	kobject_put(&elevator->kobj);
}

static void elevator_test_register_registry(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_type duplicate;
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-register");
	ctx->new_type.icq_size = sizeof(struct io_cq);
	ctx->new_type.icq_align = __alignof__(struct io_cq);
	elevator_test_init_type(&duplicate, "kunit-elevator-register");
	duplicate.icq_size = sizeof(struct io_cq);
	duplicate.icq_align = __alignof__(struct io_cq);

	ret = elv_register(&ctx->new_type);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_NOT_NULL(test, ctx->new_type.icq_cache);

	ret = elv_register(&duplicate);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);

	elv_unregister(&ctx->new_type);
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->new_type.list));
	KUNIT_EXPECT_NULL(test, ctx->new_type.icq_cache);
}

static void elevator_test_iosched_show(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	char expected[64];
	char *page;
	ssize_t length;
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-show");
	ctx->synthetic.type = &ctx->new_type;
	ctx->queue.elevator = &ctx->synthetic;

	ret = elv_register(&ctx->new_type);
	KUNIT_ASSERT_EQ(test, 0, ret);

	page = kunit_kzalloc(test, 4096, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	length = elv_iosched_show(&ctx->disk, page);
	snprintf(expected, sizeof(expected), "[%s] ",
		 ctx->new_type.elevator_name);

	KUNIT_EXPECT_GT(test, length, 0);
	KUNIT_EXPECT_TRUE(test, strstr(page, "none "));
	KUNIT_EXPECT_TRUE(test, strstr(page, expected));
	KUNIT_EXPECT_EQ(test, '\n', page[length - 1]);

	ctx->queue.elevator = NULL;
	elv_unregister(&ctx->new_type);
}

static void elevator_test_iosched_store_errors(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	ssize_t ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-store");
	KUNIT_ASSERT_EQ(test, 0, elv_register(&ctx->new_type));

	ret = elv_iosched_store(&ctx->disk, "kunit-elevator-store", 18);
	KUNIT_EXPECT_EQ(test, -ENOENT, ret);

	set_bit(QUEUE_FLAG_REGISTERED, &ctx->queue.queue_flags);
	set_bit(QUEUE_FLAG_NO_ELV_SWITCH, &ctx->queue.queue_flags);
	ret = elv_iosched_store(&ctx->disk, "kunit-elevator-store", 18);
	KUNIT_EXPECT_EQ(test, -ENOENT, ret);

	clear_bit(QUEUE_FLAG_NO_ELV_SWITCH, &ctx->queue.queue_flags);
	down_write(&ctx->set.update_nr_hwq_lock);
	ret = elv_iosched_store(&ctx->disk, "kunit-elevator-store", 18);
	up_write(&ctx->set.update_nr_hwq_lock);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);

	elv_unregister(&ctx->new_type);
}

static void elevator_test_default_flag_gate(struct kunit *test)
{
	struct elevator_switch_test *ctx;

	ctx = elevator_test_fixture(test);
	ctx->set.flags = BLK_MQ_F_NO_SCHED_BY_DEFAULT;
	set_bit(QUEUE_FLAG_NO_ELV_SWITCH, &ctx->queue.queue_flags);

	elevator_set_default(&ctx->queue);

	KUNIT_EXPECT_FALSE(test, test_bit(QUEUE_FLAG_NO_ELV_SWITCH,
					  &ctx->queue.queue_flags));
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
}

static void elevator_test_worker(struct work_struct *work)
{
	struct elevator_switch_worker *worker =
		container_of(work, struct elevator_switch_worker, work);
	unsigned int index;

	for (index = 0; index < ELEVATOR_TEST_ITERATIONS; index++) {
		ssize_t length;
		int ret;

		ret = elv_register(&worker->type);
		if (ret) {
			worker->error = ret;
			break;
		}
		length = elv_iosched_show(&worker->fixture->disk,
					  worker->output);
		elv_unregister(&worker->type);
		if (length <= 0) {
			worker->error = length ? (int)length : -EINVAL;
			break;
		}
	}
	complete(&worker->done);
}

static void elevator_test_concurrent(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_switch_worker *workers;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	ctx = elevator_test_fixture(test);
	workers = kunit_kcalloc(test, ELEVATOR_TEST_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < ELEVATOR_TEST_WORKERS; index++) {
		snprintf(workers[index].name, sizeof(workers[index].name),
			 "kunit-elevator-worker-%u", index);
		elevator_test_init_type(&workers[index].type,
					workers[index].name);
		workers[index].fixture = ctx;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, elevator_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < ELEVATOR_TEST_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(ELEVATOR_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

#ifdef CONFIG_RUST_ELEVATOR_SWITCH_STATE

static void elevator_test_reset_controls(void)
{
	rust_elevator_switch_state_test_reset();
	rust_elevator_switch_state_test_capture(true);
}

static void elevator_test_arm(unsigned int stage, int result)
{
	rust_elevator_switch_state_test_set_result(stage, result);
}

static void elevator_test_attr_callbacks_native(struct kunit *test)
{
	struct elevator_queue elevator = {
		.flags = 0,
	};
	struct elv_fs_entry entry = {
		.attr.name = "value",
	};
	char page[32] = "input";

	memset(&elevator, 0, sizeof(elevator));
	mutex_init(&elevator.sysfs_lock);

	KUNIT_EXPECT_EQ(test, -EIO,
			rust_elevator_attr_show(&elevator.kobj, &entry.attr,
						page));
	KUNIT_EXPECT_EQ(test, -EIO,
			rust_elevator_attr_store(&elevator.kobj, &entry.attr,
						 page, sizeof(page)));

	entry.show = elevator_test_show;
	entry.store = elevator_test_store;
	set_bit(ELEVATOR_FLAG_DYING, &elevator.flags);
	KUNIT_EXPECT_EQ(test, -ENODEV,
			rust_elevator_attr_show(&elevator.kobj, &entry.attr,
						page));
	KUNIT_EXPECT_EQ(test, -ENODEV,
			rust_elevator_attr_store(&elevator.kobj, &entry.attr,
						 page, sizeof(page)));

	clear_bit(ELEVATOR_FLAG_DYING, &elevator.flags);
	KUNIT_EXPECT_EQ(test, 17,
			rust_elevator_attr_show(&elevator.kobj, &entry.attr,
						page));
	KUNIT_EXPECT_EQ(test, 19,
			rust_elevator_attr_store(&elevator.kobj, &entry.attr,
						 page, sizeof(page)));
}

static void elevator_test_registration_failures(struct kunit *test)
{
	struct elevator_switch_test *ctx;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-validation");
	elevator_test_reset_controls();

	ctx->new_type.ops.finish_request = NULL;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_WARN_ONCE, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, elv_register(&ctx->new_type));
	ctx->new_type.ops.finish_request = elevator_test_finish_request;
	ctx->new_type.ops.insert_requests = NULL;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_WARN_ONCE, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, elv_register(&ctx->new_type));
	ctx->new_type.ops.insert_requests = elevator_test_insert_requests;
	ctx->new_type.ops.dispatch_request = NULL;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_WARN_ONCE, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, elv_register(&ctx->new_type));
	ctx->new_type.ops.dispatch_request = elevator_test_dispatch_request;

	ctx->new_type.icq_size = sizeof(struct io_cq) - 1;
	ctx->new_type.icq_align = __alignof__(struct io_cq);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_WARN, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, elv_register(&ctx->new_type));

	ctx->new_type.icq_size = sizeof(struct io_cq);
	ctx->new_type.icq_align = 0;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_WARN, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, elv_register(&ctx->new_type));

	ctx->new_type.icq_align = __alignof__(struct io_cq);
	rust_elevator_switch_state_test_fail_next(
		RUST_ELEVATOR_SWITCH_STATE_TEST_ICQ_CACHE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, elv_register(&ctx->new_type));
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_ICQ_CACHE));
}

static void elevator_test_queue_registration_native(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources resources = {};
	struct elv_fs_entry attrs[2] = {
		{ .attr.name = "value" },
		{},
	};
	struct elevator_queue *elevator;
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type,
				"kunit-elevator-queue-register");
	ctx->new_type.elevator_attrs = attrs;

	elevator = elevator_alloc(&ctx->queue, &ctx->new_type, &resources);
	KUNIT_ASSERT_NOT_NULL(test, elevator);

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_SYSFS_ATTR, -EIO);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_UEVENT, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_DEBUGFS, 0);

	ret = rust_elevator_switch_state_test_register_queue(&ctx->queue,
							     elevator, true);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test,
			  test_bit(ELEVATOR_FLAG_REGISTERED, &elevator->flags));
	KUNIT_EXPECT_EQ(test, 4, rust_elevator_switch_state_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD,
			rust_elevator_switch_state_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_ELEVATOR_SWITCH_STATE_TEST_SYSFS_ATTR,
			rust_elevator_switch_state_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_UEVENT,
			rust_elevator_switch_state_test_trace_at(2));
	KUNIT_EXPECT_EQ(test, RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_DEBUGFS,
			rust_elevator_switch_state_test_trace_at(3));

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_UEVENT, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_KOBJECT,
			  0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_DEBUGFS,
			  0);
	rust_elevator_switch_state_test_unregister_queue(&ctx->queue, elevator);
	KUNIT_EXPECT_FALSE(test, test_bit(ELEVATOR_FLAG_REGISTERED,
					  &elevator->flags));
	KUNIT_EXPECT_EQ(test, 3, rust_elevator_switch_state_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_UEVENT,
			rust_elevator_switch_state_test_trace_at(0));
	KUNIT_EXPECT_EQ(test,
			RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_KOBJECT,
			rust_elevator_switch_state_test_trace_at(1));
	KUNIT_EXPECT_EQ(test,
			RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_DEBUGFS,
			rust_elevator_switch_state_test_trace_at(2));

	elevator_test_reset_controls();
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD, -ENOMEM);
	ret = rust_elevator_switch_state_test_register_queue(&ctx->queue,
							     elevator, true);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_FALSE(test, test_bit(ELEVATOR_FLAG_REGISTERED,
					  &elevator->flags));

	kobject_put(&elevator->kobj);
}

static void elevator_test_switch_to_none(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources old_resources = {
		.et = elevator_test_alloc_tags(64),
	};
	struct elv_change_ctx change = {};
	struct elevator_queue *old;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->old_type, "kunit-elevator-old-none");
	KUNIT_ASSERT_NOT_NULL(test, old_resources.et);
	old = elevator_alloc(&ctx->queue, &ctx->old_type, &old_resources);
	KUNIT_ASSERT_NOT_NULL(test, old);
	ctx->queue.elevator = old;

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_CANCEL_WORK, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE, 0);
	change.name = "none";

	down_write(&ctx->set.update_nr_hwq_lock);
	KUNIT_EXPECT_EQ(test, 0,
			rust_elevator_switch_state_test_change(&ctx->queue,
							       &change));
	up_write(&ctx->set.update_nr_hwq_lock);

	KUNIT_EXPECT_PTR_EQ(test, old, change.old);
	KUNIT_EXPECT_NULL(test, change.new);
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
	KUNIT_EXPECT_EQ(test, 128, ctx->queue.nr_requests);
	KUNIT_EXPECT_EQ(test, 128, ctx->queue.async_depth);
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_TRACE_SWITCH));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_OLD_RESOURCE_FREE));
}

static void elevator_test_switch_to_new(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources old_resources = {
		.et = elevator_test_alloc_tags(64),
	};
	struct elv_change_ctx change = {};
	struct elevator_queue *old;
	struct elevator_queue *new;
	struct elevator_resources new_resources;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->old_type, "kunit-elevator-old-new");
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-new");
	ctx->new_type.ops.init_sched = elevator_test_init_sched;
	KUNIT_ASSERT_EQ(test, 0, elv_register(&ctx->new_type));
	KUNIT_ASSERT_NOT_NULL(test, old_resources.et);

	old = elevator_alloc(&ctx->queue, &ctx->old_type, &old_resources);
	KUNIT_ASSERT_NOT_NULL(test, old);
	ctx->queue.elevator = old;

	change.name = ctx->new_type.elevator_name;
	change.type = &ctx->new_type;
	change.res.et = elevator_test_alloc_tags(32);
	KUNIT_ASSERT_NOT_NULL(test, change.res.et);

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_ALLOC, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_CANCEL_WORK, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_UEVENT, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_DEBUGFS, 0);

	down_write(&ctx->set.update_nr_hwq_lock);
	KUNIT_EXPECT_EQ(test, 0,
			rust_elevator_switch_state_test_change(&ctx->queue,
							       &change));
	up_write(&ctx->set.update_nr_hwq_lock);

	new = ctx->queue.elevator;
	KUNIT_EXPECT_NOT_NULL(test, new);
	KUNIT_EXPECT_PTR_EQ(test, new, change.new);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->new_type, new->type);
	KUNIT_EXPECT_EQ(test, 32, ctx->queue.nr_requests);
	KUNIT_EXPECT_TRUE(test,
			  test_bit(ELEVATOR_FLAG_REGISTERED, &new->flags));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_OLD_RESOURCE_FREE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD));

	elevator_test_reset_controls();
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_UEVENT, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_KOBJECT,
			  0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_DEBUGFS,
			  0);
	rust_elevator_switch_state_test_unregister_queue(&ctx->queue, new);

	mutex_lock(&ctx->queue.elevator_lock);
	blk_mq_exit_sched(&ctx->queue, new);
	mutex_unlock(&ctx->queue.elevator_lock);
	new_resources.et = new->et;
	new_resources.data = new->elevator_data;
	elevator_test_release_queue(ctx, new, &new_resources, &ctx->new_type);
	elv_unregister(&ctx->new_type);
}

static void elevator_test_switch_failure(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources old_resources = {
		.et = elevator_test_alloc_tags(64),
	};
	struct elv_change_ctx change = {};
	struct elevator_queue *old;
	struct elevator_resources cleanup;
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->old_type, "kunit-elevator-old-failure");
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-failure");
	ctx->new_type.ops.init_sched = elevator_test_init_sched;
	KUNIT_ASSERT_EQ(test, 0, elv_register(&ctx->new_type));
	KUNIT_ASSERT_NOT_NULL(test, old_resources.et);

	old = elevator_alloc(&ctx->queue, &ctx->old_type, &old_resources);
	KUNIT_ASSERT_NOT_NULL(test, old);
	ctx->queue.elevator = old;

	change.name = ctx->new_type.elevator_name;
	change.type = &ctx->new_type;
	change.res.et = elevator_test_alloc_tags(32);
	KUNIT_ASSERT_NOT_NULL(test, change.res.et);

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_ALLOC, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_CANCEL_WORK, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE, 0);
	rust_elevator_switch_state_test_fail_next(
		RUST_ELEVATOR_SWITCH_STATE_TEST_INIT_SCHED);

	down_write(&ctx->set.update_nr_hwq_lock);
	ret = rust_elevator_switch_state_test_change(&ctx->queue, &change);
	up_write(&ctx->set.update_nr_hwq_lock);

	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
	KUNIT_EXPECT_PTR_EQ(test, old, change.old);
	KUNIT_EXPECT_NULL(test, change.new);
	KUNIT_EXPECT_NULL(test, change.res.et);
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_TRACE_SWITCH));

	cleanup.et = old->et;
	cleanup.data = old->elevator_data;
	elevator_test_release_queue(ctx, old, &cleanup, &ctx->old_type);
	elv_unregister(&ctx->new_type);
}

static void elevator_test_resource_failure(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elv_change_ctx change = {};
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-resource-fail");
	elevator_test_reset_controls();
	change.name = ctx->new_type.elevator_name;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_ALLOC,
			  -ENOMEM);

	down_write(&ctx->set.update_nr_hwq_lock);
	ret = rust_elevator_switch_state_test_change(&ctx->queue, &change);
	up_write(&ctx->set.update_nr_hwq_lock);

	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_ALLOC));
}

static void elevator_test_register_rollback(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elevator_resources resources = {
		.et = elevator_test_alloc_tags(32),
	};
	struct elevator_queue *elevator;
	struct elv_change_ctx change = {};
	int ret;

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-rollback");
	KUNIT_ASSERT_NOT_NULL(test, resources.et);
	elevator = elevator_alloc(&ctx->queue, &ctx->new_type, &resources);
	KUNIT_ASSERT_NOT_NULL(test, elevator);
	ctx->queue.elevator = elevator;

	change.new = elevator;
	change.type = &ctx->new_type;
	change.res = resources;
	elevator_test_reset_controls();
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD, -ENOMEM);

	ret = rust_elevator_switch_state_test_change_done(&ctx->queue, &change);

	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
	KUNIT_EXPECT_NULL(test, change.res.et);
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_EXIT_RESOURCE_FREE));
}

static void elevator_test_update_nr_hw_queues(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	struct elv_change_ctx change = {};

	ctx = elevator_test_fixture(test);
	elevator_test_init_type(&ctx->new_type, "kunit-elevator-update");
	change.name = "none";
	change.type = &ctx->new_type;
	change.res.et = elevator_test_alloc_tags(32);
	KUNIT_ASSERT_NOT_NULL(test, change.res.et);

	elevator_test_reset_controls();
	rust_elevator_switch_state_test_capture(true);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_UNFREEZE, 0);
	elv_update_nr_hw_queues(&ctx->queue, &change);
	KUNIT_EXPECT_EQ(test, 0,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_SWITCH));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_UNFREEZE));
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_elevator_switch_state_test_count(
			RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_RESOURCE_FREE));

	elevator_test_reset_controls();
	set_bit(QUEUE_FLAG_REGISTERED, &ctx->queue.queue_flags);
	change.res.et = NULL;
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_UNFREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elv_update_nr_hw_queues(&ctx->queue, &change);
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_SWITCH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_elevator_switch_state_test_count(
				RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_DONE));
	KUNIT_EXPECT_EQ(test, 128, ctx->queue.nr_requests);
}

static void elevator_test_store_success(struct kunit *test)
{
	struct elevator_switch_test *ctx;
	ssize_t ret;

	ctx = elevator_test_fixture(test);
	set_bit(QUEUE_FLAG_REGISTERED, &ctx->queue.queue_flags);
	elevator_test_reset_controls();
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_MODULE_REQUEST, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_CANCEL_WORK, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE, 0);
	elevator_test_arm(RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE, 0);

	ret = elv_iosched_store(&ctx->disk, "none", 8);
	KUNIT_EXPECT_EQ(test, 8, ret);
	KUNIT_EXPECT_NULL(test, ctx->queue.elevator);
	KUNIT_EXPECT_EQ(test, 128, ctx->queue.nr_requests);
}

#endif /* CONFIG_RUST_ELEVATOR_SWITCH_STATE */

static struct kunit_case elevator_switch_state_test_cases[] = {
	KUNIT_CASE(elevator_test_alloc_release),
	KUNIT_CASE(elevator_test_register_registry),
	KUNIT_CASE(elevator_test_iosched_show),
	KUNIT_CASE(elevator_test_iosched_store_errors),
	KUNIT_CASE(elevator_test_default_flag_gate),
	KUNIT_CASE(elevator_test_concurrent),
#ifdef CONFIG_RUST_ELEVATOR_SWITCH_STATE
	KUNIT_CASE(elevator_test_attr_callbacks_native),
	KUNIT_CASE(elevator_test_registration_failures),
	KUNIT_CASE(elevator_test_queue_registration_native),
	KUNIT_CASE(elevator_test_switch_to_none),
	KUNIT_CASE(elevator_test_switch_to_new),
	KUNIT_CASE(elevator_test_switch_failure),
	KUNIT_CASE(elevator_test_resource_failure),
	KUNIT_CASE(elevator_test_register_rollback),
	KUNIT_CASE(elevator_test_update_nr_hw_queues),
	KUNIT_CASE(elevator_test_store_success),
#endif
	{}
};

static struct kunit_suite elevator_switch_state_test_suite = {
	.name = "elevator_switch_state",
	.test_cases = elevator_switch_state_test_cases,
};

kunit_test_suite(elevator_switch_state_test_suite);
