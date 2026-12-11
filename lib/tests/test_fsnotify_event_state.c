// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/fsnotify_backend.h>
#include <linux/fsnotify-event-state-rust.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/wait.h>

#define FSNOTIFY_TEST_WORKERS 4
#define FSNOTIFY_TEST_ROUNDS 32
#define FSNOTIFY_TEST_TIMEOUT (5 * HZ)

struct fsnotify_test_context {
	atomic_t inserted;
	atomic_t freed;
	atomic_t merge_calls;
	u32 merge_result;
};

struct fsnotify_test_event {
	struct fsnotify_event fse;
	u32 value;
	bool heap;
};

static void fsnotify_test_free_event(struct fsnotify_group *group,
				     struct fsnotify_event *event)
{
	struct fsnotify_test_context *context = group->private;
	struct fsnotify_test_event *test_event;

	test_event = container_of(event, struct fsnotify_test_event, fse);
	atomic_inc(&context->freed);
	if (test_event->heap)
		kfree(test_event);
}

static int fsnotify_test_merge_cb(struct fsnotify_group *group,
				  struct fsnotify_event *event)
{
	struct fsnotify_test_context *context = group->private;

	atomic_inc(&context->merge_calls);
	return context->merge_result;
}

static void fsnotify_test_insert(struct fsnotify_group *group,
				 struct fsnotify_event *event)
{
	struct fsnotify_test_context *context = group->private;

	atomic_inc(&context->inserted);
}

static const struct fsnotify_ops fsnotify_test_ops = {
	.free_event = fsnotify_test_free_event,
};

static void fsnotify_test_event_init(struct fsnotify_test_event *event,
				     u32 value)
{
	memset(event, 0, sizeof(*event));
	fsnotify_init_event(&event->fse);
	event->value = value;
}

static void fsnotify_test_group_init(struct fsnotify_group *group,
				     struct fsnotify_test_context *context)
{
	memset(group, 0, sizeof(*group));
	memset(context, 0, sizeof(*context));
	group->ops = &fsnotify_test_ops;
	group->private = context;
	group->max_events = 16;
	spin_lock_init(&group->notification_lock);
	INIT_LIST_HEAD(&group->notification_list);
	init_waitqueue_head(&group->notification_waitq);
}

static void fsnotify_test_group_cleanup(struct fsnotify_group *group)
{
	fsnotify_flush_notify(group);
	if (group->overflow_event) {
		group->ops->free_event(group, group->overflow_event);
		group->overflow_event = NULL;
	}
}

static void fsnotify_test_cookie(struct kunit *test)
{
	u32 first = fsnotify_get_cookie();
	u32 second = fsnotify_get_cookie();
	u32 third = fsnotify_get_cookie();

	KUNIT_EXPECT_EQ(test, (u32)(first + 1U), second);
	KUNIT_EXPECT_EQ(test, (u32)(second + 1U), third);
}

static void fsnotify_test_empty_and_remove(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event event;
	struct fsnotify_group group;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&event, 1);

	spin_lock(&group.notification_lock);
	KUNIT_EXPECT_NULL(test, fsnotify_peek_first_event(&group));
	KUNIT_EXPECT_NULL(test, fsnotify_remove_first_event(&group));
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);
	spin_unlock(&group.notification_lock);

	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &event.fse, NULL, NULL));
	spin_lock(&group.notification_lock);
	KUNIT_EXPECT_PTR_EQ(test, &event.fse,
			    fsnotify_peek_first_event(&group));
	fsnotify_remove_queued_event(&group, &event.fse);
	spin_unlock(&group.notification_lock);
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);
	KUNIT_EXPECT_TRUE(test, list_empty(&group.notification_list));
	fsnotify_destroy_event(&group, &event.fse);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.freed));

	fsnotify_test_group_cleanup(&group);
}

static void fsnotify_test_insert_order(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event first_event;
	struct fsnotify_test_event second_event;
	struct fsnotify_group group;
	struct fsnotify_event *event;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&first_event, 1);
	fsnotify_test_event_init(&second_event, 2);

	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &first_event.fse, NULL,
					      fsnotify_test_insert));
	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &second_event.fse, NULL,
					      fsnotify_test_insert));
	KUNIT_EXPECT_EQ(test, 2U, group.q_len);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.inserted));

	spin_lock(&group.notification_lock);
	event = fsnotify_remove_first_event(&group);
	spin_unlock(&group.notification_lock);
	KUNIT_EXPECT_PTR_EQ(test, &first_event.fse, event);
	fsnotify_destroy_event(&group, event);

	spin_lock(&group.notification_lock);
	event = fsnotify_remove_first_event(&group);
	spin_unlock(&group.notification_lock);
	KUNIT_EXPECT_PTR_EQ(test, &second_event.fse, event);
	fsnotify_destroy_event(&group, event);
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);

	fsnotify_test_group_cleanup(&group);
}

static void fsnotify_test_merge(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event first_event;
	struct fsnotify_test_event merged_event;
	struct fsnotify_group group;
	int ret;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&first_event, 1);
	fsnotify_test_event_init(&merged_event, 2);

	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &first_event.fse, NULL,
					      fsnotify_test_insert));
	context.merge_result = 1;
	ret = fsnotify_insert_event(&group, &merged_event.fse,
				    fsnotify_test_merge_cb,
				    fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, group.q_len);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.merge_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.inserted));

	fsnotify_destroy_event(&group, &merged_event.fse);
	fsnotify_test_group_cleanup(&group);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.freed));
}

static void fsnotify_test_overflow(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event first_event;
	struct fsnotify_test_event second_event;
	struct fsnotify_test_event overflow_event;
	struct fsnotify_group group;
	int ret;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&first_event, 1);
	fsnotify_test_event_init(&second_event, 2);
	fsnotify_test_event_init(&overflow_event, 0xff);
	group.overflow_event = &overflow_event.fse;
	group.max_events = 1;

	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &first_event.fse, NULL,
					      fsnotify_test_insert));
	ret = fsnotify_insert_event(&group, &second_event.fse, NULL,
				    fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, 2, ret);
	KUNIT_EXPECT_EQ(test, 2U, group.q_len);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.inserted));

	ret = fsnotify_insert_event(&group, &second_event.fse, NULL,
				    fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, 2, ret);
	KUNIT_EXPECT_EQ(test, 2U, group.q_len);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.inserted));

	fsnotify_destroy_event(&group, &overflow_event.fse);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.freed));
	fsnotify_destroy_event(&group, &second_event.fse);
	fsnotify_test_group_cleanup(&group);
}

static void fsnotify_test_shutdown(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event event;
	struct fsnotify_group group;
	int ret;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&event, 1);
	fsnotify_group_stop_queueing(&group);

	ret = fsnotify_insert_event(&group, &event.fse, NULL,
				    fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, 2, ret);
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.inserted));
	fsnotify_destroy_event(&group, &event.fse);
	fsnotify_test_group_cleanup(&group);
}

struct fsnotify_test_waiter {
	struct completion ready;
	struct completion woke;
	struct fsnotify_group *group;
};

static int fsnotify_test_waiter_thread(void *data)
{
	struct fsnotify_test_waiter *waiter = data;
	DEFINE_WAIT(wait);

	add_wait_queue(&waiter->group->notification_waitq, &wait);
	set_current_state(TASK_INTERRUPTIBLE);
	complete(&waiter->ready);
	schedule();
	__set_current_state(TASK_RUNNING);
	remove_wait_queue(&waiter->group->notification_waitq, &wait);
	complete(&waiter->woke);
	return 0;
}

static void fsnotify_test_wake(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event event;
	struct fsnotify_test_waiter waiter = {};
	struct fsnotify_group group;
	struct task_struct *task;
	bool ready;
	bool woke;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&event, 1);
	init_completion(&waiter.ready);
	init_completion(&waiter.woke);
	waiter.group = &group;

	task = kthread_run(fsnotify_test_waiter_thread, &waiter,
			   "fsnotify-event-waiter");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	get_task_struct(task);
	ready = wait_for_completion_timeout(&waiter.ready,
					    FSNOTIFY_TEST_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0U, ready);
	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(&group, &event.fse, NULL, NULL));
	woke = wait_for_completion_timeout(&waiter.woke, FSNOTIFY_TEST_TIMEOUT);
	KUNIT_EXPECT_NE(test, 0U, woke);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	fsnotify_test_group_cleanup(&group);
}

static void fsnotify_test_flush(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event events[3];
	struct fsnotify_test_event overflow_event;
	struct fsnotify_group group;
	unsigned int index;

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&overflow_event, 0xff);
	group.overflow_event = &overflow_event.fse;
	for (index = 0; index < ARRAY_SIZE(events); index++) {
		fsnotify_test_event_init(&events[index], index + 1);
		KUNIT_ASSERT_EQ(test, 0,
				fsnotify_insert_event(&group,
						      &events[index].fse, NULL,
						      NULL));
	}
	KUNIT_EXPECT_EQ(test, 3U, group.q_len);

	fsnotify_flush_notify(&group);
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&context.freed));
	fsnotify_test_group_cleanup(&group);
	KUNIT_EXPECT_EQ(test, 4, atomic_read(&context.freed));
}

struct fsnotify_test_worker {
	struct completion done;
	struct fsnotify_group *group;
	atomic_t errors;
};

static int fsnotify_test_worker_thread(void *data)
{
	struct fsnotify_test_worker *worker = data;
	struct fsnotify_test_event *event;
	unsigned int round;

	for (round = 0; round < FSNOTIFY_TEST_ROUNDS; round++) {
		event = kzalloc_obj(*event);
		if (!event) {
			atomic_inc(&worker->errors);
			break;
		}
		fsnotify_init_event(&event->fse);
		event->value = round;
		event->heap = true;
		if (fsnotify_insert_event(worker->group, &event->fse, NULL,
					  NULL)) {
			atomic_inc(&worker->errors);
			kfree(event);
			break;
		}
	}
	complete(&worker->done);
	return 0;
}

static void fsnotify_test_concurrent(struct kunit *test)
{
	struct fsnotify_test_worker workers[FSNOTIFY_TEST_WORKERS] = {};
	struct fsnotify_test_context context;
	struct fsnotify_group group;
	struct task_struct *tasks[FSNOTIFY_TEST_WORKERS];
	bool timed_out = false;
	unsigned int index;

	fsnotify_test_group_init(&group, &context);
	group.max_events = FSNOTIFY_TEST_WORKERS * FSNOTIFY_TEST_ROUNDS;
	for (index = 0; index < FSNOTIFY_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		workers[index].group = &group;
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(fsnotify_test_worker_thread,
					   &workers[index], "fsnotify-event-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FSNOTIFY_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 FSNOTIFY_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < FSNOTIFY_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, FSNOTIFY_TEST_WORKERS * FSNOTIFY_TEST_ROUNDS,
			group.q_len);
	fsnotify_test_group_cleanup(&group);
	KUNIT_EXPECT_EQ(test, FSNOTIFY_TEST_WORKERS * FSNOTIFY_TEST_ROUNDS,
			atomic_read(&context.freed));
}

#ifdef CONFIG_RUST_FSNOTIFY_EVENT_STATE
static void fsnotify_test_native_controls(struct kunit *test)
{
	struct fsnotify_test_context context;
	struct fsnotify_test_event event;
	struct fsnotify_group group;
	unsigned int stage;
	int result;

	for (stage = 0; stage < RUST_FSNOTIFY_TEST_STAGE_COUNT; stage++) {
		rust_fsnotify_event_test_reset();
		rust_fsnotify_event_test_fail_next(stage);
		result = rust_fsnotify_event_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U,
				    rust_fsnotify_event_test_failure_count(),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_fsnotify_event_test_count(stage),
				    0U, "stage %u", stage);
	}

	fsnotify_test_group_init(&group, &context);
	fsnotify_test_event_init(&event, 1);
	rust_fsnotify_event_test_reset();
	rust_fsnotify_event_test_fail_next(RUST_FSNOTIFY_TEST_QUEUE);
	result = fsnotify_insert_event(&group, &event.fse, NULL,
				       fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 0U, group.q_len);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.inserted));
	KUNIT_EXPECT_EQ(test, 1U, rust_fsnotify_event_test_failure_count());

	result = fsnotify_insert_event(&group, &event.fse, NULL,
				       fsnotify_test_insert);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 1U, group.q_len);
	fsnotify_test_group_cleanup(&group);
}
#endif

static struct kunit_case fsnotify_test_cases[] = {
	KUNIT_CASE(fsnotify_test_cookie),
	KUNIT_CASE(fsnotify_test_empty_and_remove),
	KUNIT_CASE(fsnotify_test_insert_order),
	KUNIT_CASE(fsnotify_test_merge),
	KUNIT_CASE(fsnotify_test_overflow),
	KUNIT_CASE(fsnotify_test_shutdown),
	KUNIT_CASE(fsnotify_test_wake),
	KUNIT_CASE(fsnotify_test_flush),
	KUNIT_CASE(fsnotify_test_concurrent),
#ifdef CONFIG_RUST_FSNOTIFY_EVENT_STATE
	KUNIT_CASE(fsnotify_test_native_controls),
#endif
	{}
};

static struct kunit_suite fsnotify_test_suite = {
	.name = "fsnotify_event_state",
	.test_cases = fsnotify_test_cases,
};

kunit_test_suite(fsnotify_test_suite);
