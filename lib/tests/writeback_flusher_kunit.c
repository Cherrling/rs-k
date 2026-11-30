// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/backing-dev.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/writeback-flusher-rust.h>
#include <linux/writeback.h>

#define WRITEBACK_FLUSHER_TEST_MAX_INODES 6
#define WRITEBACK_FLUSHER_TEST_SBS 4
#define WRITEBACK_FLUSHER_TEST_WORKERS 4

struct writeback_flusher_inode {
	struct file *file;
	struct inode *inode;
	struct super_block *original_sb;
};

struct writeback_flusher_fixture {
	struct bdi_writeback wb;
	struct backing_dev_info bdi;
	struct writeback_flusher_inode inodes[WRITEBACK_FLUSHER_TEST_MAX_INODES];
	struct super_block sbs[WRITEBACK_FLUSHER_TEST_SBS];
	unsigned int nr_inodes;
};

struct writeback_flusher_worker {
	struct bdi_writeback wb;
	struct backing_dev_info bdi;
	struct super_block sb;
	struct completion start;
	struct completion done;
	atomic_t errors;
	unsigned int id;
};

static int writeback_flusher_inode_list_index(struct inode *inode,
					      struct list_head *head)
{
	struct list_head *pos;
	int index = 0;

	list_for_each(pos, head) {
		if (pos == &inode->i_io_list)
			return index;
		index++;
	}
	return -1;
}

static bool writeback_flusher_inode_on_list(struct inode *inode,
					    struct list_head *head)
{
	return writeback_flusher_inode_list_index(inode, head) >= 0;
}

static bool writeback_flusher_inode_queued(struct inode *inode)
{
	bool queued;

	spin_lock(&inode->i_lock);
	queued = inode_state_read(inode) & I_SYNC_QUEUED;
	spin_unlock(&inode->i_lock);
	return queued;
}

static struct inode *writeback_flusher_list_inode(struct list_head *head,
						  int index)
{
	struct list_head *pos;

	list_for_each(pos, head) {
		struct inode *inode = list_entry(pos, struct inode, i_io_list);

		if (index-- == 0)
			return inode;
	}
	return NULL;
}

static void writeback_flusher_fixture_destroy(void *data)
{
	struct writeback_flusher_fixture *fixture = data;
	unsigned int index;

	spin_lock(&fixture->wb.list_lock);
	for (index = 0; index < fixture->nr_inodes; index++) {
		struct inode *inode = fixture->inodes[index].inode;

		if (!inode)
			continue;
		if (!list_empty(&inode->i_io_list))
			list_del_init(&inode->i_io_list);
		spin_lock(&inode->i_lock);
		inode_state_clear(inode, I_SYNC_QUEUED);
		spin_unlock(&inode->i_lock);
		inode->i_sb = fixture->inodes[index].original_sb;
	}
	spin_unlock(&fixture->wb.list_lock);

	for (index = 0; index < fixture->nr_inodes; index++)
		if (fixture->inodes[index].file)
			fput(fixture->inodes[index].file);
}

static int
writeback_flusher_fixture_init(struct writeback_flusher_fixture *fixture,
			       struct kunit *test, unsigned int nr_inodes)
{
	unsigned int index;

	spin_lock_init(&fixture->wb.list_lock);
	INIT_LIST_HEAD(&fixture->wb.b_dirty);
	INIT_LIST_HEAD(&fixture->wb.b_io);
	INIT_LIST_HEAD(&fixture->wb.b_more_io);
	INIT_LIST_HEAD(&fixture->wb.b_dirty_time);
	fixture->wb.avg_write_bandwidth = 1;
	fixture->wb.bdi = &fixture->bdi;
	atomic_long_set(&fixture->bdi.tot_write_bandwidth, 0);

	if (kunit_add_action(test, writeback_flusher_fixture_destroy, fixture))
		return -ENOMEM;
	fixture->nr_inodes = nr_inodes;
	for (index = 0; index < nr_inodes; index++) {
		struct writeback_flusher_inode *entry = &fixture->inodes[index];

		entry->file = shmem_file_setup("[writeback-flusher]", PAGE_SIZE,
					       EMPTY_VMA_FLAGS);
		if (IS_ERR_OR_NULL(entry->file)) {
			entry->file = NULL;
			return -ENOMEM;
		}
		entry->inode = file_inode(entry->file);
		entry->original_sb = entry->inode->i_sb;
		if (!list_empty(&entry->inode->i_io_list))
			return -EBUSY;
	}
	return 0;
}

static struct writeback_flusher_fixture *
writeback_flusher_fixture_create(struct kunit *test, unsigned int nr_inodes)
{
	struct writeback_flusher_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	ret = writeback_flusher_fixture_init(fixture, test, nr_inodes);
	KUNIT_ASSERT_EQ(test, 0, ret);
	return fixture;
}

static void
writeback_flusher_queue_inode(struct writeback_flusher_fixture *fixture,
			      unsigned int inode_index, struct list_head *head,
			      unsigned long dirtied_when, unsigned int sb_index)
{
	struct inode *inode = fixture->inodes[inode_index].inode;

	inode->i_sb = &fixture->sbs[sb_index];
	inode->dirtied_when = dirtied_when;
	list_add(&inode->i_io_list, head);
}

static void writeback_flusher_test_expired_boundary(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;
	struct inode *inode;
	bool on_list;
	int position;

	fixture = writeback_flusher_fixture_create(test, 3);
	writeback_flusher_queue_inode(fixture, 2, &fixture->wb.b_dirty, 50, 0);
	writeback_flusher_queue_inode(fixture, 1, &fixture->wb.b_dirty, 100, 0);
	writeback_flusher_queue_inode(fixture, 0, &fixture->wb.b_dirty, 101, 0);
	rust_wb_queue_io_for_test(&fixture->wb, 100, false);

	inode = fixture->inodes[0].inode;
	on_list = writeback_flusher_inode_on_list(inode, &fixture->wb.b_dirty);
	KUNIT_EXPECT_TRUE(test, on_list);
	position = writeback_flusher_inode_list_index(inode, &fixture->wb.b_io);
	KUNIT_EXPECT_EQ(test, -1, position);
	inode = fixture->inodes[1].inode;
	position = writeback_flusher_inode_list_index(inode, &fixture->wb.b_io);
	KUNIT_EXPECT_EQ(test, 0, position);
	inode = fixture->inodes[2].inode;
	position = writeback_flusher_inode_list_index(inode, &fixture->wb.b_io);
	KUNIT_EXPECT_EQ(test, 1, position);
	KUNIT_EXPECT_TRUE(test, wb_has_dirty_io(&fixture->wb));

	inode = fixture->inodes[2].inode;
	KUNIT_EXPECT_TRUE(test, writeback_flusher_inode_queued(inode));
	inode = fixture->inodes[1].inode;
	KUNIT_EXPECT_TRUE(test, writeback_flusher_inode_queued(inode));
	inode = fixture->inodes[0].inode;
	KUNIT_EXPECT_FALSE(test, writeback_flusher_inode_queued(inode));
}

static void writeback_flusher_test_more_io_order(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;

	fixture = writeback_flusher_fixture_create(test, 3);
	writeback_flusher_queue_inode(fixture, 2, &fixture->wb.b_dirty, 1, 0);
	writeback_flusher_queue_inode(fixture, 1, &fixture->wb.b_more_io, 1, 0);
	writeback_flusher_queue_inode(fixture, 0, &fixture->wb.b_io, 1, 0);
	rust_wb_queue_io_for_test(&fixture->wb, 1, false);

	KUNIT_EXPECT_PTR_EQ(test, fixture->inodes[2].inode,
			    writeback_flusher_list_inode(&fixture->wb.b_io, 0));
	KUNIT_EXPECT_PTR_EQ(test, fixture->inodes[1].inode,
			    writeback_flusher_list_inode(&fixture->wb.b_io, 1));
	KUNIT_EXPECT_PTR_EQ(test, fixture->inodes[0].inode,
			    writeback_flusher_list_inode(&fixture->wb.b_io, 2));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->wb.b_more_io));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->wb.b_dirty));
}

static void writeback_flusher_test_superblock_grouping(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;
	struct inode *inode;
	struct super_block *last_sb = NULL;
	bool seen[WRITEBACK_FLUSHER_TEST_SBS] = {};
	unsigned int groups = 0;
	int index;

	fixture = writeback_flusher_fixture_create(test, 4);
	writeback_flusher_queue_inode(fixture, 3, &fixture->wb.b_dirty, 1, 0);
	writeback_flusher_queue_inode(fixture, 2, &fixture->wb.b_dirty, 2, 1);
	writeback_flusher_queue_inode(fixture, 1, &fixture->wb.b_dirty, 3, 0);
	writeback_flusher_queue_inode(fixture, 0, &fixture->wb.b_dirty, 4, 1);
	rust_wb_queue_io_for_test(&fixture->wb, 4, false);

	for (index = 0; index < 4; index++) {
		unsigned int sb_index;

		inode = writeback_flusher_list_inode(&fixture->wb.b_io, index);
		KUNIT_ASSERT_NOT_NULL(test, inode);
		for (sb_index = 0; sb_index < WRITEBACK_FLUSHER_TEST_SBS;
		     sb_index++)
			if (inode->i_sb == &fixture->sbs[sb_index])
				break;
		KUNIT_ASSERT_LT(test, sb_index, WRITEBACK_FLUSHER_TEST_SBS);
		if (inode->i_sb == last_sb)
			continue;
		last_sb = inode->i_sb;
		groups++;
		KUNIT_EXPECT_FALSE(test, seen[sb_index]);
		seen[sb_index] = true;
	}
	KUNIT_EXPECT_EQ(test, 2U, groups);
	KUNIT_EXPECT_TRUE(test, seen[0]);
	KUNIT_EXPECT_TRUE(test, seen[1]);
}

static void writeback_flusher_test_dirty_time_boundary(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;
	struct inode *inode;
	struct list_head *dirty_time;
	unsigned long cutoff;
	bool on_list;

	fixture = writeback_flusher_fixture_create(test, 2);
	dirty_time = &fixture->wb.b_dirty_time;
	cutoff = rust_wb_dirty_time_cutoff_for_test();
	writeback_flusher_queue_inode(fixture, 1, dirty_time, cutoff - HZ, 0);
	writeback_flusher_queue_inode(fixture, 0, dirty_time, cutoff + HZ, 0);
	rust_wb_queue_io_for_test(&fixture->wb, jiffies, false);

	inode = fixture->inodes[1].inode;
	on_list = writeback_flusher_inode_on_list(inode, &fixture->wb.b_io);
	KUNIT_EXPECT_TRUE(test, on_list);
	inode = fixture->inodes[0].inode;
	on_list = writeback_flusher_inode_on_list(inode, dirty_time);
	KUNIT_EXPECT_TRUE(test, on_list);
}

static void writeback_flusher_test_sync_time_boundary(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;
	struct inode *inode;
	struct list_head *dirty_time;
	bool on_list;

	fixture = writeback_flusher_fixture_create(test, 2);
	dirty_time = &fixture->wb.b_dirty_time;
	writeback_flusher_queue_inode(fixture, 1, dirty_time, 100, 0);
	writeback_flusher_queue_inode(fixture, 0, dirty_time, 101, 0);
	rust_wb_queue_io_for_test(&fixture->wb, 100, true);

	inode = fixture->inodes[1].inode;
	on_list = writeback_flusher_inode_on_list(inode, &fixture->wb.b_io);
	KUNIT_EXPECT_TRUE(test, on_list);
	inode = fixture->inodes[0].inode;
	on_list = writeback_flusher_inode_on_list(inode, dirty_time);
	KUNIT_EXPECT_TRUE(test, on_list);
}

static void writeback_flusher_test_future_failure(struct kunit *test)
{
	struct writeback_flusher_fixture *fixture;
	struct inode *inode;
	struct list_head *dirty;
	unsigned int index;
	int position;

	fixture = writeback_flusher_fixture_create(test, 2);
	dirty = &fixture->wb.b_dirty;
	writeback_flusher_queue_inode(fixture, 1, &fixture->wb.b_dirty,
				      jiffies + 10, 0);
	writeback_flusher_queue_inode(fixture, 0, &fixture->wb.b_dirty,
				      jiffies + 20, 0);
	rust_wb_queue_io_for_test(&fixture->wb, jiffies, false);

	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->wb.b_io));
	KUNIT_EXPECT_FALSE(test, wb_has_dirty_io(&fixture->wb));
	for (index = 0; index < 2; index++) {
		inode = fixture->inodes[index].inode;
		KUNIT_EXPECT_FALSE(test, writeback_flusher_inode_queued(inode));
		position = writeback_flusher_inode_list_index(inode, dirty);
		KUNIT_EXPECT_NE(test, -1, position);
	}
}

static void
writeback_flusher_worker_init(struct writeback_flusher_worker *worker)
{
	spin_lock_init(&worker->wb.list_lock);
	INIT_LIST_HEAD(&worker->wb.b_dirty);
	INIT_LIST_HEAD(&worker->wb.b_io);
	INIT_LIST_HEAD(&worker->wb.b_more_io);
	INIT_LIST_HEAD(&worker->wb.b_dirty_time);
	worker->wb.avg_write_bandwidth = 1;
	worker->wb.bdi = &worker->bdi;
	atomic_long_set(&worker->bdi.tot_write_bandwidth, 0);
}

static int writeback_flusher_worker_thread(void *data)
{
	struct writeback_flusher_worker *worker = data;
	struct super_block *original_sb;
	struct inode *inode = NULL;
	struct file *file;

	wait_for_completion(&worker->start);
	file = shmem_file_setup("[writeback-flusher-worker]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	if (IS_ERR_OR_NULL(file)) {
		atomic_inc(&worker->errors);
		goto out;
	}

	inode = file_inode(file);
	original_sb = inode->i_sb;
	inode->i_sb = &worker->sb;
	inode->dirtied_when = jiffies - 1;
	spin_lock(&worker->wb.list_lock);
	list_add(&inode->i_io_list, &worker->wb.b_dirty);
	spin_unlock(&worker->wb.list_lock);

	rust_wb_queue_io_for_test(&worker->wb, jiffies, false);
	if (list_empty(&worker->wb.b_io) ||
	    worker->wb.b_io.next != &inode->i_io_list ||
	    !wb_has_dirty_io(&worker->wb))
		atomic_inc(&worker->errors);

	spin_lock(&worker->wb.list_lock);
	if (!list_empty(&inode->i_io_list))
		list_del_init(&inode->i_io_list);
	spin_lock(&inode->i_lock);
	inode_state_clear(inode, I_SYNC_QUEUED);
	spin_unlock(&inode->i_lock);
	inode->i_sb = original_sb;
	spin_unlock(&worker->wb.list_lock);
	fput(file);

out:
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void writeback_flusher_test_concurrent(struct kunit *test)
{
	struct writeback_flusher_worker *workers;
	struct task_struct *tasks[WRITEBACK_FLUSHER_TEST_WORKERS] = {};
	bool timed_out = false;
	size_t worker_bytes;
	unsigned int index;

	worker_bytes = sizeof(*workers) * WRITEBACK_FLUSHER_TEST_WORKERS;
	workers = kunit_kzalloc(test, worker_bytes, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < WRITEBACK_FLUSHER_TEST_WORKERS; index++) {
		workers[index].id = index;
		writeback_flusher_worker_init(&workers[index]);
		init_completion(&workers[index].start);
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(writeback_flusher_worker_thread,
					   &workers[index],
					   "writeback-flusher-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < WRITEBACK_FLUSHER_TEST_WORKERS; index++)
		complete(&workers[index].start);
	for (index = 0; index < WRITEBACK_FLUSHER_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done, 5 * HZ))
			timed_out = true;
	}
	for (index = 0; index < WRITEBACK_FLUSHER_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case writeback_flusher_test_cases[] = {
	KUNIT_CASE(writeback_flusher_test_expired_boundary),
	KUNIT_CASE(writeback_flusher_test_more_io_order),
	KUNIT_CASE(writeback_flusher_test_superblock_grouping),
	KUNIT_CASE(writeback_flusher_test_dirty_time_boundary),
	KUNIT_CASE(writeback_flusher_test_sync_time_boundary),
	KUNIT_CASE(writeback_flusher_test_future_failure),
	KUNIT_CASE(writeback_flusher_test_concurrent),
	{}
};

static struct kunit_suite writeback_flusher_test_suite = {
	.name = "writeback_flusher",
	.test_cases = writeback_flusher_test_cases,
};

kunit_test_suite(writeback_flusher_test_suite);

MODULE_DESCRIPTION("KUnit tests for writeback dirty-inode selection");
MODULE_LICENSE("GPL");
