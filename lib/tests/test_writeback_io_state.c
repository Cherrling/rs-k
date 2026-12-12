// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/backing-dev.h>
#include <linux/completion.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/wait.h>
#include <linux/workqueue.h>
#include <linux/writeback-io-state-rust.h>
#include <linux/writeback.h>

#define WRITEBACK_IO_TEST_WORKERS 4

struct writeback_io_fixture {
	struct bdi_writeback *wb;
	struct backing_dev_info bdi;
	struct wb_completion done;
	struct wait_queue_head waitq;
	unsigned int stats_initialized;
};

struct writeback_io_worker {
	struct writeback_io_fixture fixture;
	struct wb_writeback_work work;
	struct completion start;
	struct completion finished;
	atomic_t errors;
};

static void writeback_io_work_init(struct wb_writeback_work *work,
				   struct wb_completion *done)
{
	memset(work, 0, sizeof(*work));
	INIT_LIST_HEAD(&work->list);
	work->sync_mode = WB_SYNC_NONE;
	work->range_cyclic = 1;
	work->reason = WB_REASON_SYNC;
	work->done = done;
}

static void writeback_io_fixture_init(struct kunit *test,
				      struct writeback_io_fixture *fixture)
{
	memset(fixture, 0, sizeof(*fixture));
	fixture->wb = &fixture->bdi.wb;
	init_waitqueue_head(&fixture->waitq);
	spin_lock_init(&fixture->wb->list_lock);
	spin_lock_init(&fixture->wb->work_lock);
	INIT_LIST_HEAD(&fixture->wb->b_dirty);
	INIT_LIST_HEAD(&fixture->wb->b_io);
	INIT_LIST_HEAD(&fixture->wb->b_more_io);
	INIT_LIST_HEAD(&fixture->wb->b_dirty_time);
	INIT_LIST_HEAD(&fixture->wb->work_list);
	INIT_LIST_HEAD(&fixture->wb->bdi_node);
	INIT_LIST_HEAD(&fixture->bdi.wb_list);
	INIT_LIST_HEAD(&fixture->bdi.bdi_list);
	fixture->wb->last_old_flush = jiffies;
	fixture->wb->avg_write_bandwidth = 1;
	fixture->wb->bdi = &fixture->bdi;
	atomic_long_set(&fixture->bdi.tot_write_bandwidth, 0);
	for (fixture->stats_initialized = 0;
	     fixture->stats_initialized < NR_WB_STAT_ITEMS;
	     fixture->stats_initialized++) {
		struct percpu_counter *counter;
		int ret;

		counter = &fixture->wb->stat[fixture->stats_initialized];
		ret = percpu_counter_init(counter, 0, GFP_KERNEL);
		KUNIT_ASSERT_EQ(test, 0, ret);
	}
	list_add_tail(&fixture->wb->bdi_node, &fixture->bdi.wb_list);
	atomic_set(&fixture->done.cnt, 1);
	fixture->done.waitq = &fixture->waitq;
	KUNIT_ASSERT_NOT_NULL(test, fixture->wb->bdi);
}

static void writeback_io_fixture_destroy(void *data)
{
	struct writeback_io_fixture *fixture = data;
	unsigned int index;

	if (!list_empty(&fixture->wb->bdi_node))
		list_del_init(&fixture->wb->bdi_node);
	for (index = 0; index < fixture->stats_initialized; index++)
		percpu_counter_destroy(&fixture->wb->stat[index]);
}

static void writeback_io_test_completion_immediate(struct kunit *test)
{
	struct wb_completion done;
	struct wait_queue_head waitq;

	init_waitqueue_head(&waitq);
	atomic_set(&done.cnt, 1);
	done.waitq = &waitq;
	done.progress_stamp = 0;
	done.wait_start = 0;

	wb_wait_for_completion(&done);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&done.cnt));
	/* Completion must not leave a waiter queued. */
	KUNIT_EXPECT_TRUE(test, !waitqueue_active(&waitq));
}

static void writeback_io_test_background_start(struct kunit *test)
{
	struct writeback_io_fixture *fixture;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));

	wb_start_background_writeback(fixture->wb);
	KUNIT_EXPECT_FALSE(test, test_bit(WB_start_all, &fixture->wb->state));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(WB_writeback_running, &fixture->wb->state));
}

static void writeback_io_test_workfn(struct kunit *test)
{
	struct writeback_io_fixture *fixture;
	struct wb_writeback_work works[2];

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));

	writeback_io_work_init(&works[0], &fixture->done);
	writeback_io_work_init(&works[1], &fixture->done);
	atomic_set(&fixture->done.cnt, 3);
	list_add_tail(&works[0].list, &fixture->wb->work_list);
	list_add_tail(&works[1].list, &fixture->wb->work_list);

	wb_workfn(&fixture->wb->dwork.work);
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->wb->work_list));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->done.cnt));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(WB_writeback_running, &fixture->wb->state));

	wb_wait_for_completion(&fixture->done);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->done.cnt));
}

static void writeback_io_test_inode_sync(struct kunit *test)
{
	struct file *file;
	struct inode *inode;

	file = shmem_file_setup("[writeback-io-state]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	inode = file_inode(file);

	KUNIT_EXPECT_EQ(test, 0, write_inode_now(inode, 0));
	KUNIT_EXPECT_EQ(test, 0, sync_inode_metadata(inode, 0));
	KUNIT_EXPECT_EQ(test, 0, sync_inode_metadata(inode, 1));
	fput(file);
}

static void writeback_io_test_empty_bdi(struct kunit *test)
{
	struct backing_dev_info bdi;

	memset(&bdi, 0, sizeof(bdi));
	INIT_LIST_HEAD(&bdi.bdi_list);
	INIT_LIST_HEAD(&bdi.wb_list);
	atomic_long_set(&bdi.tot_write_bandwidth, 0);

	wakeup_flusher_threads_bdi(&bdi, WB_REASON_SYNC);
}

static int writeback_io_worker_thread(void *data)
{
	struct writeback_io_worker *worker = data;

	wait_for_completion(&worker->start);
	wb_workfn(&worker->fixture.wb->dwork.work);
	if (!list_empty(&worker->fixture.wb->work_list) ||
	    test_bit(WB_writeback_running, &worker->fixture.wb->state) ||
	    atomic_read(&worker->fixture.done.cnt) != 1)
		atomic_inc(&worker->errors);
	complete(&worker->finished);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void writeback_io_test_concurrent(struct kunit *test)
{
	struct writeback_io_worker *workers;
	struct task_struct *tasks[WRITEBACK_IO_TEST_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;
	size_t workers_size;

	workers_size = sizeof(*workers) * WRITEBACK_IO_TEST_WORKERS;
	workers = kunit_kzalloc(test, workers_size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < WRITEBACK_IO_TEST_WORKERS; index++) {
		struct writeback_io_worker *worker = &workers[index];

		writeback_io_fixture_init(test, &worker->fixture);
		KUNIT_ASSERT_EQ(test, 0,
				kunit_add_action(test,
						 writeback_io_fixture_destroy,
						 &worker->fixture));
		writeback_io_work_init(&worker->work, &worker->fixture.done);
		atomic_set(&worker->fixture.done.cnt, 2);
		list_add_tail(&worker->work.list,
			      &worker->fixture.wb->work_list);
		init_completion(&worker->start);
		init_completion(&worker->finished);
		atomic_set(&worker->errors, 0);
		tasks[index] = kthread_run(writeback_io_worker_thread, worker,
					   "writeback-io-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < WRITEBACK_IO_TEST_WORKERS; index++)
		complete(&workers[index].start);
	for (index = 0; index < WRITEBACK_IO_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].finished,
						 5 * HZ))
			timed_out = true;
	}
	for (index = 0; index < WRITEBACK_IO_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_WRITEBACK_IO_STATE

static void writeback_io_test_start_policy(struct kunit *test)
{
	struct writeback_io_fixture *fixture;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));

	wb_start_writeback(fixture->wb, WB_REASON_SYNC);
	KUNIT_EXPECT_FALSE(test, test_bit(WB_start_all, &fixture->wb->state));

	set_bit(WB_has_dirty_io, &fixture->wb->state);
	atomic_long_set(&fixture->bdi.tot_write_bandwidth, 1);
	wb_start_writeback(fixture->wb, WB_REASON_SYNC);
	KUNIT_EXPECT_TRUE(test, test_bit(WB_start_all, &fixture->wb->state));
	KUNIT_EXPECT_EQ(test, WB_REASON_SYNC, fixture->wb->start_all_reason);

	fixture->wb->start_all_reason = WB_REASON_PERIODIC;
	wb_start_writeback(fixture->wb, WB_REASON_BACKGROUND);
	KUNIT_EXPECT_EQ(test, WB_REASON_PERIODIC,
			fixture->wb->start_all_reason);
}

static void writeback_io_test_next_item(struct kunit *test)
{
	struct writeback_io_fixture *fixture;
	struct wb_writeback_work works[3];
	unsigned int index;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));

	for (index = 0; index < ARRAY_SIZE(works); index++) {
		writeback_io_work_init(&works[index], NULL);
		list_add_tail(&works[index].list, &fixture->wb->work_list);
	}
	for (index = 0; index < ARRAY_SIZE(works); index++)
		KUNIT_EXPECT_PTR_EQ(test, &works[index],
				    get_next_work_item(fixture->wb));
	KUNIT_EXPECT_NULL(test, get_next_work_item(fixture->wb));
}

static void writeback_io_test_finish_completion(struct kunit *test)
{
	struct writeback_io_fixture *fixture;
	struct wb_writeback_work work;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));
	writeback_io_work_init(&work, &fixture->done);
	atomic_set(&fixture->done.cnt, 2);

	finish_writeback_work(&work);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->done.cnt));
	finish_writeback_work(&work);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->done.cnt));
}

static void writeback_io_test_do_writeback(struct kunit *test)
{
	struct writeback_io_fixture *fixture;
	struct wb_writeback_work works[2];

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	writeback_io_fixture_init(test, fixture);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, writeback_io_fixture_destroy,
					 fixture));

	writeback_io_work_init(&works[0], &fixture->done);
	writeback_io_work_init(&works[1], &fixture->done);
	atomic_set(&fixture->done.cnt, 3);
	list_add_tail(&works[0].list, &fixture->wb->work_list);
	list_add_tail(&works[1].list, &fixture->wb->work_list);

	KUNIT_EXPECT_EQ(test, 0, wb_do_writeback(fixture->wb));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->wb->work_list));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->done.cnt));
	KUNIT_EXPECT_FALSE(test,
			   test_bit(WB_writeback_running, &fixture->wb->state));
}

#endif /* CONFIG_RUST_WRITEBACK_IO_STATE */

static struct kunit_case writeback_io_test_cases[] = {
	KUNIT_CASE(writeback_io_test_completion_immediate),
	KUNIT_CASE(writeback_io_test_background_start),
	KUNIT_CASE(writeback_io_test_workfn),
	KUNIT_CASE(writeback_io_test_inode_sync),
	KUNIT_CASE(writeback_io_test_empty_bdi),
	KUNIT_CASE(writeback_io_test_concurrent),
#ifdef CONFIG_RUST_WRITEBACK_IO_STATE
	KUNIT_CASE(writeback_io_test_start_policy),
	KUNIT_CASE(writeback_io_test_next_item),
	KUNIT_CASE(writeback_io_test_finish_completion),
	KUNIT_CASE(writeback_io_test_do_writeback),
#endif
	{}
};

static struct kunit_suite writeback_io_test_suite = {
	.name = "writeback_io_state",
	.test_cases = writeback_io_test_cases,
};

kunit_test_suite(writeback_io_test_suite);

MODULE_DESCRIPTION("KUnit tests for writeback work state");
MODULE_LICENSE("GPL");
