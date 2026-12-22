// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/fs.h>
#include <linux/file.h>
#include <linux/fsnotify_backend.h>
#include <linux/fsnotify-group-state-rust.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/module.h>
#include <linux/sched.h>

#define FSNOTIFY_GROUP_TEST_TIMEOUT (5 * HZ)
#define FSNOTIFY_GROUP_TEST_WORKERS 4

struct fsnotify_group_test_context {
	atomic_t seq;
	atomic_t free_group_priv;
	atomic_t free_event;
	atomic_t free_mark;
	atomic_t flush_seq;
	atomic_t overflow_seq;
	atomic_t mark_seq;
	atomic_t final_seq;
};

struct fsnotify_group_test_event {
	struct fsnotify_event event;
};

static atomic_t fsnotify_group_free_group_priv_calls;
static atomic_t fsnotify_group_free_event_calls;
static atomic_t fsnotify_group_free_mark_calls;

static int fsnotify_group_next_seq(struct fsnotify_group_test_context *context)
{
	return atomic_inc_return(&context->seq);
}

static void fsnotify_group_test_free_group_priv(struct fsnotify_group *group)
{
	struct fsnotify_group_test_context *context = group->private;

	atomic_inc(&fsnotify_group_free_group_priv_calls);
	atomic_inc(&context->free_group_priv);
	atomic_set(&context->final_seq, fsnotify_group_next_seq(context));
}

static void fsnotify_group_test_free_event(struct fsnotify_group *group,
					   struct fsnotify_event *event)
{
	struct fsnotify_group_test_context *context = group->private;
	int seq;

	seq = fsnotify_group_next_seq(context);
	atomic_inc(&fsnotify_group_free_event_calls);
	atomic_inc(&context->free_event);
	if (event == group->overflow_event)
		atomic_set(&context->overflow_seq, seq);
	else
		atomic_set(&context->flush_seq, seq);
}

static void fsnotify_group_test_free_mark(struct fsnotify_mark *mark)
{
	struct fsnotify_group *group = mark->group;
	struct fsnotify_group_test_context *context = group->private;

	atomic_inc(&fsnotify_group_free_mark_calls);
	atomic_inc(&context->free_mark);
	atomic_set(&context->mark_seq, fsnotify_group_next_seq(context));
}

static const struct fsnotify_ops fsnotify_group_test_ops = {
	.free_group_priv = fsnotify_group_test_free_group_priv,
	.free_event = fsnotify_group_test_free_event,
	.free_mark = fsnotify_group_test_free_mark,
};

static const struct fsnotify_ops fsnotify_group_test_empty_ops = {};

static const struct file_operations fsnotify_group_test_file_ops = {};

static void
fsnotify_group_test_reset_context(struct fsnotify_group_test_context *context)
{
	memset(context, 0, sizeof(*context));
	atomic_set(&fsnotify_group_free_group_priv_calls, 0);
	atomic_set(&fsnotify_group_free_event_calls, 0);
	atomic_set(&fsnotify_group_free_mark_calls, 0);
}

static struct fsnotify_group *
fsnotify_group_test_alloc(struct kunit *test,
			  struct fsnotify_group_test_context *context,
			  const struct fsnotify_ops *ops, int flags)
{
	struct fsnotify_group *group;

	group = fsnotify_alloc_group(ops, flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(group));
	group->private = context;
	return group;
}

static struct file *fsnotify_group_test_file(struct kunit *test,
					     struct fsnotify_group *group)
{
	struct file *file;

	file = anon_inode_create_getfile("fsnotify-group-state",
					 &fsnotify_group_test_file_ops, group,
					 O_RDWR, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	return file;
}

static void fsnotify_group_test_attach_mark(struct kunit *test,
					    struct fsnotify_group *group,
					    struct fsnotify_mark *mark,
					    struct inode *inode)
{
	int ret;

	memset(mark, 0, sizeof(*mark));
	fsnotify_init_mark(mark, group);
	mark->mask = FS_ACCESS;
	ret = fsnotify_add_mark(mark, inode, FSNOTIFY_OBJ_TYPE_INODE, 0);
	KUNIT_ASSERT_EQ(test, 0, ret);
	/* Drop the reference returned by fsnotify_init_mark(). */
	fsnotify_put_mark(mark);
}

#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
static void fsnotify_group_test_expect_stages(struct kunit *test, u32 entry,
					      u32 entry_count,
					      u32 progress_count,
					      u32 rollback_count,
					      u32 complete_count)
{
	KUNIT_EXPECT_EQ(test, entry_count,
			rust_fsnotify_group_test_count(
				entry, RUST_FSNOTIFY_GROUP_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, progress_count,
			rust_fsnotify_group_test_count(
				entry,
				RUST_FSNOTIFY_GROUP_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, rollback_count,
			rust_fsnotify_group_test_count(
				entry,
				RUST_FSNOTIFY_GROUP_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, complete_count,
			rust_fsnotify_group_test_count(
				entry,
				RUST_FSNOTIFY_GROUP_TEST_STAGE_COMPLETE));
}

static void fsnotify_group_test_expect_trace_after(struct kunit *test, u32 code,
						   u32 *cursor)
{
	u32 count = rust_fsnotify_group_test_trace_count();
	u32 index;

	for (index = *cursor; index < count; index++) {
		if (rust_fsnotify_group_test_trace_at(index) == code) {
			*cursor = index + 1;
			return;
		}
	}

	KUNIT_FAIL(test, "missing trace %u after index %u", code, *cursor);
}
#endif

static void fsnotify_group_test_alloc_init(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group *user;
	struct fsnotify_group *plain;

	fsnotify_group_test_reset_context(&context);
#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
	rust_fsnotify_group_test_reset();
	rust_fsnotify_group_test_capture(true);
#endif

	user = fsnotify_group_test_alloc(
		test, &context, &fsnotify_group_test_ops,
		FSNOTIFY_GROUP_USER | FSNOTIFY_GROUP_DUPS);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&user->refcnt));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&user->user_waits));
	KUNIT_EXPECT_TRUE(test, list_empty(&user->notification_list));
	KUNIT_EXPECT_TRUE(test, list_empty(&user->marks_list));
	KUNIT_EXPECT_TRUE(test, list_empty(&user->notification_waitq.head));
	KUNIT_EXPECT_EQ(test, 0U, user->q_len);
	KUNIT_EXPECT_EQ(test, UINT_MAX, user->max_events);
	KUNIT_EXPECT_EQ(test, 0, user->priority);
	KUNIT_EXPECT_FALSE(test, user->shutdown);
	KUNIT_EXPECT_PTR_EQ(test, &fsnotify_group_test_ops, user->ops);
	KUNIT_EXPECT_EQ(test, FSNOTIFY_GROUP_USER | FSNOTIFY_GROUP_DUPS,
			user->flags);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&user->mark_mutex));
#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
	KUNIT_EXPECT_EQ(test, (u32)GFP_KERNEL_ACCOUNT,
			rust_fsnotify_group_test_last_gfp());
#endif

	fsnotify_put_group(user);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));

	plain = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_empty_ops, 0);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&plain->refcnt));
#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
	KUNIT_EXPECT_EQ(test, (u32)GFP_KERNEL,
			rust_fsnotify_group_test_last_gfp());
#endif
	fsnotify_put_group(plain);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));

#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
	rust_fsnotify_group_test_capture(false);
#endif
}

static void fsnotify_group_test_reference_lifecycle(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group *group;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);

	KUNIT_EXPECT_EQ(test, 1, refcount_read(&group->refcnt));
	fsnotify_get_group(group);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&group->refcnt));
	fsnotify_put_group(group);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&group->refcnt));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.free_group_priv));

	fsnotify_put_group(group);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&fsnotify_group_free_group_priv_calls));
}

struct fsnotify_group_test_stop_worker {
	struct completion started;
	struct completion go;
	struct completion done;
	struct fsnotify_group *group;
};

static int fsnotify_group_test_stop_thread(void *data)
{
	struct fsnotify_group_test_stop_worker *worker = data;

	complete(&worker->started);
	wait_for_completion(&worker->go);
	fsnotify_group_stop_queueing(worker->group);
	complete(&worker->done);
	return 0;
}

static void fsnotify_group_test_stop_queueing(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group_test_stop_worker worker;
	struct fsnotify_group *group;
	struct task_struct *task;
	unsigned long ready;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);
	KUNIT_EXPECT_FALSE(test, group->shutdown);

	init_completion(&worker.started);
	init_completion(&worker.go);
	init_completion(&worker.done);
	worker.group = group;
	task = kthread_run(fsnotify_group_test_stop_thread, &worker,
			   "fsnotify-group-stop");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	get_task_struct(task);

	ready = wait_for_completion_timeout(&worker.started,
					    FSNOTIFY_GROUP_TEST_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0UL, ready);
	spin_lock(&group->notification_lock);
	complete(&worker.go);
	mdelay(10);
	KUNIT_EXPECT_FALSE(test, completion_done(&worker.done));
	KUNIT_EXPECT_FALSE(test, group->shutdown);
	spin_unlock(&group->notification_lock);

	ready = wait_for_completion_timeout(&worker.done,
					    FSNOTIFY_GROUP_TEST_TIMEOUT);
	KUNIT_EXPECT_NE(test, 0UL, ready);
	KUNIT_EXPECT_TRUE(test, group->shutdown);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	fsnotify_put_group(group);
}

struct fsnotify_group_test_destroy_worker {
	struct completion started;
	struct completion done;
	struct fsnotify_group *group;
};

static int fsnotify_group_test_destroy_thread(void *data)
{
	struct fsnotify_group_test_destroy_worker *worker = data;

	complete(&worker->started);
	fsnotify_destroy_group(worker->group);
	complete(&worker->done);
	return 0;
}

static void fsnotify_group_test_destroy_order(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group_test_event overflow;
	struct fsnotify_group_test_event queued;
	struct fsnotify_mark mark;
	struct fsnotify_group *group;
	struct file *file;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);
	file = fsnotify_group_test_file(test, group);
	fsnotify_group_test_attach_mark(test, group, &mark, file->f_inode);

	memset(&overflow, 0, sizeof(overflow));
	fsnotify_init_event(&overflow.event);
	group->overflow_event = &overflow.event;
	memset(&queued, 0, sizeof(queued));
	fsnotify_init_event(&queued.event);
	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(group, &queued.event, NULL,
					      NULL));

	fsnotify_destroy_group(group);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_mark));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.free_event));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.mark_seq) <
					atomic_read(&context.flush_seq));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.flush_seq) <
					atomic_read(&context.overflow_seq));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.overflow_seq) <
					atomic_read(&context.final_seq));
	fput(file);
}

static void fsnotify_group_test_destroy_waits(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group_test_destroy_worker worker;
	struct fsnotify_group_test_event overflow;
	struct fsnotify_group_test_event queued;
	struct fsnotify_mark mark;
	struct fsnotify_group *group;
	struct task_struct *task;
	struct file *file;
	unsigned long ready;
	bool shutdown = false;
	unsigned int attempt;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);
	file = fsnotify_group_test_file(test, group);
	fsnotify_group_test_attach_mark(test, group, &mark, file->f_inode);
	memset(&overflow, 0, sizeof(overflow));
	fsnotify_init_event(&overflow.event);
	group->overflow_event = &overflow.event;
	memset(&queued, 0, sizeof(queued));
	fsnotify_init_event(&queued.event);
	KUNIT_ASSERT_EQ(test, 0,
			fsnotify_insert_event(group, &queued.event, NULL,
					      NULL));
	atomic_set(&group->user_waits, 1);

	init_completion(&worker.started);
	init_completion(&worker.done);
	worker.group = group;
	task = kthread_run(fsnotify_group_test_destroy_thread, &worker,
			   "fsnotify-group-destroy");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	get_task_struct(task);
	ready = wait_for_completion_timeout(&worker.started,
					    FSNOTIFY_GROUP_TEST_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0UL, ready);

	for (attempt = 0; attempt < 100; attempt++) {
		if (READ_ONCE(group->shutdown)) {
			shutdown = true;
			break;
		}
		usleep_range(1000, 2000);
	}
	KUNIT_ASSERT_TRUE(test, shutdown);
	msleep(20);
	KUNIT_EXPECT_FALSE(test, completion_done(&worker.done));
	KUNIT_EXPECT_LE(test, atomic_read(&context.free_mark), 1);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.free_event));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.free_group_priv));

	atomic_set(&group->user_waits, 0);
	wake_up(&group->notification_waitq);
	ready = wait_for_completion_timeout(&worker.done,
					    FSNOTIFY_GROUP_TEST_TIMEOUT);
	KUNIT_EXPECT_NE(test, 0UL, ready);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_mark));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&context.free_event));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.mark_seq) <
					atomic_read(&context.flush_seq));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.flush_seq) <
					atomic_read(&context.overflow_seq));
	KUNIT_EXPECT_TRUE(test, atomic_read(&context.overflow_seq) <
					atomic_read(&context.final_seq));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	fput(file);
}

static void fsnotify_group_test_fasync(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group *group;
	struct file file = {};
	struct fasync_struct *first;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);
	spin_lock_init(&file.f_lock);
	file.private_data = group;

	KUNIT_EXPECT_EQ(test, 0, fsnotify_fasync(7, &file, 1));
	first = group->fsn_fa;
	KUNIT_EXPECT_NOT_NULL(test, first);
	KUNIT_EXPECT_TRUE(test, file.f_flags & FASYNC);
	KUNIT_EXPECT_EQ(test, 0, fsnotify_fasync(7, &file, 1));
	KUNIT_EXPECT_PTR_EQ(test, first, group->fsn_fa);
	KUNIT_EXPECT_EQ(test, 0, fsnotify_fasync(7, &file, 0));
	KUNIT_EXPECT_NULL(test, group->fsn_fa);
	fsnotify_put_group(group);
}

struct fsnotify_group_test_ref_worker {
	struct completion ready;
	struct completion start;
	struct completion done;
	struct fsnotify_group *group;
	atomic_t errors;
};

static int fsnotify_group_test_ref_thread(void *data)
{
	struct fsnotify_group_test_ref_worker *worker = data;

	fsnotify_get_group(worker->group);
	complete(&worker->ready);
	wait_for_completion(&worker->start);
	fsnotify_put_group(worker->group);
	complete(&worker->done);
	return 0;
}

static void fsnotify_group_test_concurrent_refs(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group_test_ref_worker
		workers[FSNOTIFY_GROUP_TEST_WORKERS] = {};
	struct fsnotify_group *group;
	struct task_struct *tasks[FSNOTIFY_GROUP_TEST_WORKERS];
	unsigned long ready;
	bool timed_out = false;
	unsigned int index;

	fsnotify_group_test_reset_context(&context);
	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);

	for (index = 0; index < FSNOTIFY_GROUP_TEST_WORKERS; index++) {
		init_completion(&workers[index].ready);
		init_completion(&workers[index].start);
		init_completion(&workers[index].done);
		workers[index].group = group;
		tasks[index] = kthread_run(fsnotify_group_test_ref_thread,
					   &workers[index],
					   "fsnotify-group-ref-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FSNOTIFY_GROUP_TEST_WORKERS; index++) {
		ready = wait_for_completion_timeout(
			&workers[index].ready, FSNOTIFY_GROUP_TEST_TIMEOUT);
		if (!ready)
			timed_out = true;
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 1 + FSNOTIFY_GROUP_TEST_WORKERS,
			refcount_read(&group->refcnt));
	fsnotify_put_group(group);
	for (index = 0; index < FSNOTIFY_GROUP_TEST_WORKERS; index++)
		complete(&workers[index].start);
	for (index = 0; index < FSNOTIFY_GROUP_TEST_WORKERS; index++) {
		ready = wait_for_completion_timeout(
			&workers[index].done, FSNOTIFY_GROUP_TEST_TIMEOUT);
		if (!ready)
			timed_out = true;
	}
	for (index = 0; index < FSNOTIFY_GROUP_TEST_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.free_group_priv));
}

#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
static void fsnotify_group_test_direct_order(struct kunit *test)
{
	struct fsnotify_group_test_context context;
	struct fsnotify_group *group;
	struct file file = {};
	u32 cursor = 0;

	fsnotify_group_test_reset_context(&context);
	rust_fsnotify_group_test_reset();
	rust_fsnotify_group_test_capture(true);

	group = fsnotify_group_test_alloc(test, &context,
					  &fsnotify_group_test_ops, 0);
	fsnotify_get_group(group);
	fsnotify_group_stop_queueing(group);

	spin_lock_init(&file.f_lock);
	file.private_data = group;
	KUNIT_EXPECT_EQ(test, 0, fsnotify_fasync(3, &file, 0));
	fsnotify_put_group(group);
	fsnotify_destroy_group(group);

	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC, 1, 1, 0, 1);
	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_STOP_QUEUEING, 1, 1, 0, 1);
	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_DESTROY, 1, 1, 0, 1);
	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_GET, 1, 1, 0, 1);
	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_PUT, 1, 1, 0, 1);
	fsnotify_group_test_expect_stages(
		test, RUST_FSNOTIFY_GROUP_TEST_ENTRY_FASYNC, 1, 1, 0, 1);
	KUNIT_EXPECT_EQ(test, 0U, rust_fsnotify_group_test_failure_count());
	KUNIT_EXPECT_EQ(test, (u32)GFP_KERNEL,
			rust_fsnotify_group_test_last_gfp());

	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_GFP_SELECTED, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_ALLOC, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_REFCOUNT_SET, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_USER_WAITS_RESET, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LOCK_INIT,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LIST_INIT,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_WAITQ_INIT,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_MAX_EVENTS_SET, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_MARK_MUTEX_INIT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_MARKS_LIST_INIT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_OPS_SET, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FLAGS_SET, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_GET_INCREMENT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_LOCK, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_SHUTDOWN, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_UNLOCK, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_GROUP, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_HELPER, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_RESULT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_DECREMENT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_STOP, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_LOCK, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_SHUTDOWN, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_UNLOCK, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_CLEAR_MARKS,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_USER_WAITS,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_MARKS,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_FLUSH, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_OVERFLOW_CHECK,
		&cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_PUT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_DECREMENT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_FINAL, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FREE_GROUP_PRIV, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_MEMCG_PUT, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_MUTEX_DESTROY, &cursor);
	fsnotify_group_test_expect_trace_after(
		test, RUST_FSNOTIFY_GROUP_TEST_TRACE_GROUP_FREE, &cursor);

	rust_fsnotify_group_test_capture(false);
}

static void fsnotify_group_test_failure_matrix(struct kunit *test)
{
	const u32 stages[] = {
		RUST_FSNOTIFY_GROUP_TEST_STAGE_ENTRY,
		RUST_FSNOTIFY_GROUP_TEST_STAGE_PROGRESS,
	};
	u32 entry;
	unsigned int stage_index;

	for (entry = RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC;
	     entry <= RUST_FSNOTIFY_GROUP_TEST_ENTRY_COUNT; entry++) {
		for (stage_index = 0; stage_index < ARRAY_SIZE(stages);
		     stage_index++) {
			struct fsnotify_group_test_context context;
			struct fsnotify_group_test_event overflow = {};
			struct fsnotify_group *group = NULL;
			struct file file = {};
			u32 stage = stages[stage_index];
			u32 progress_count =
				stage ==
				RUST_FSNOTIFY_GROUP_TEST_STAGE_PROGRESS;

			fsnotify_group_test_reset_context(&context);
			if (entry != RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC) {
				group = fsnotify_group_test_alloc(
					test, &context,
					&fsnotify_group_test_ops, 0);
				spin_lock_init(&file.f_lock);
				file.private_data = group;
			}

			rust_fsnotify_group_test_reset();
			rust_fsnotify_group_test_capture(true);
			rust_fsnotify_group_test_fail_next(entry, stage);

			if (entry == RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC) {
				group = fsnotify_alloc_group(
					&fsnotify_group_test_ops, 0);
				KUNIT_EXPECT_TRUE(test, IS_ERR(group));
				KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(group));
				group = NULL;
			} else if (entry ==
				   RUST_FSNOTIFY_GROUP_TEST_ENTRY_STOP_QUEUEING) {
				fsnotify_group_stop_queueing(group);
				KUNIT_EXPECT_FALSE(test,
						   READ_ONCE(group->shutdown));
			} else if (entry ==
				   RUST_FSNOTIFY_GROUP_TEST_ENTRY_DESTROY) {
				fsnotify_init_event(&overflow.event);
				group->overflow_event = &overflow.event;
				fsnotify_destroy_group(group);
				KUNIT_EXPECT_FALSE(test,
						   READ_ONCE(group->shutdown));
				KUNIT_EXPECT_EQ(test, 1,
						refcount_read(&group->refcnt));
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&context.free_event));
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&context.free_group_priv));
			} else if (entry ==
				   RUST_FSNOTIFY_GROUP_TEST_ENTRY_GET) {
				fsnotify_get_group(group);
				KUNIT_EXPECT_EQ(test, 1,
						refcount_read(&group->refcnt));
			} else if (entry ==
				   RUST_FSNOTIFY_GROUP_TEST_ENTRY_PUT) {
				fsnotify_put_group(group);
				KUNIT_EXPECT_EQ(test, 1,
						refcount_read(&group->refcnt));
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&context.free_group_priv));
			} else {
				KUNIT_EXPECT_EQ(test, -EIO,
						fsnotify_fasync(9, &file, 1));
				KUNIT_EXPECT_NULL(test, group->fsn_fa);
				KUNIT_EXPECT_FALSE(test, file.f_flags & FASYNC);
			}

			fsnotify_group_test_expect_stages(test, entry, 1,
							  progress_count, 1, 0);
			KUNIT_EXPECT_EQ(
				test, 1U,
				rust_fsnotify_group_test_failure_count());
			rust_fsnotify_group_test_capture(false);
			if (group)
				fsnotify_put_group(group);
		}
	}
}

static void fsnotify_group_test_fasync_conversion(struct kunit *test)
{
	rust_fsnotify_group_test_reset();
	rust_fsnotify_group_test_capture(true);

	KUNIT_EXPECT_EQ(test, -EIO,
			rust_fsnotify_group_test_fasync_result(-ENOMEM));
	KUNIT_EXPECT_EQ(test, -EIO, rust_fsnotify_group_test_fasync_result(-1));
	KUNIT_EXPECT_EQ(test, 0, rust_fsnotify_group_test_fasync_result(0));
	KUNIT_EXPECT_EQ(test, 0, rust_fsnotify_group_test_fasync_result(1));
	KUNIT_EXPECT_EQ(test, 4U, rust_fsnotify_group_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_RESULT,
			rust_fsnotify_group_test_trace_at(0));

	rust_fsnotify_group_test_capture(false);
}
#endif

static struct kunit_case fsnotify_group_state_test_cases[] = {
	KUNIT_CASE(fsnotify_group_test_alloc_init),
	KUNIT_CASE(fsnotify_group_test_reference_lifecycle),
	KUNIT_CASE(fsnotify_group_test_stop_queueing),
	KUNIT_CASE(fsnotify_group_test_destroy_order),
	KUNIT_CASE(fsnotify_group_test_destroy_waits),
	KUNIT_CASE(fsnotify_group_test_fasync),
	KUNIT_CASE(fsnotify_group_test_concurrent_refs),
#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE
	KUNIT_CASE(fsnotify_group_test_direct_order),
	KUNIT_CASE(fsnotify_group_test_failure_matrix),
	KUNIT_CASE(fsnotify_group_test_fasync_conversion),
#endif
	{}
};

static struct kunit_suite fsnotify_group_state_test_suite = {
	.name = "fsnotify_group_state",
	.test_cases = fsnotify_group_state_test_cases,
};

kunit_test_suite(fsnotify_group_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for fsnotify group lifecycle state");
