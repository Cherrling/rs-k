// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/anon_inodes.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/file-lock-state-rust.h>
#include <linux/filelock.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define FILE_LOCK_TEST_WORKERS 4
#define FILE_LOCK_TEST_ROUNDS 512
#define FILE_LOCK_TEST_TIMEOUT (10 * HZ)

static char file_lock_test_owner_tokens[9];

struct file_lock_test_callback {
	unsigned int calls;
	unsigned int last_cmd;
	int test_result;
	int lock_result;
	int cancel_result;
};

struct file_lock_test_region {
	fl_owner_t owner;
	loff_t start;
	loff_t end;
	unsigned char type;
};

struct file_lock_test_worker {
	struct completion started;
	struct completion *gate;
	struct completion done;
	struct file *file;
	unsigned int index;
	atomic_t errors;
};

static const struct file_operations file_lock_test_empty_fops;

static struct file_lock *file_lock_test_init(struct file_lock *lock,
					     struct file *file,
					     fl_owner_t owner,
					     unsigned char type, loff_t start,
					     loff_t end, unsigned int flags)
{
	locks_init_lock(lock);
	lock->c.flc_file = file;
	lock->c.flc_owner = owner;
	lock->c.flc_pid = current->tgid;
	lock->c.flc_flags = FL_POSIX | flags;
	lock->c.flc_type = type;
	lock->fl_start = start;
	lock->fl_end = end;
	return lock;
}

static int file_lock_test_apply(struct file *file, fl_owner_t owner,
				unsigned char type, loff_t start, loff_t end,
				unsigned int flags)
{
	struct file_lock lock;

	file_lock_test_init(&lock, file, owner, type, start, end, flags);
	return posix_lock_file(file, &lock, NULL);
}

static int file_lock_test_unlock_all(struct file *file, fl_owner_t owner)
{
	return file_lock_test_apply(file, owner, F_UNLCK, 0, OFFSET_MAX, 0);
}

static struct file *file_lock_test_create(const struct file_operations *fops,
					  void *private)
{
	if (!fops)
		fops = &file_lock_test_empty_fops;

	return anon_inode_create_getfile("file-lock-state", fops, private,
					 O_RDWR, NULL);
}

static size_t file_lock_test_snapshot(struct inode *inode,
				      struct file_lock_test_region *regions,
				      size_t capacity)
{
	struct file_lock_context *context = locks_inode_context(inode);
	struct file_lock *lock;
	size_t count = 0;

	if (!context)
		return 0;

	spin_lock(&context->flc_lock);
	list_for_each_entry(lock, &context->flc_posix, c.flc_list) {
		if (count < capacity) {
			regions[count].owner = lock->c.flc_owner;
			regions[count].start = lock->fl_start;
			regions[count].end = lock->fl_end;
			regions[count].type = lock->c.flc_type;
		}
		count++;
	}
	spin_unlock(&context->flc_lock);
	return count;
}

static int file_lock_test_callback(struct file *file, int cmd,
				   struct file_lock *lock)
{
	struct file_lock_test_callback *callback = file->private_data;

	callback->calls++;
	callback->last_cmd = cmd;

	switch (cmd) {
	case F_GETLK:
		return callback->test_result;
	case F_CANCELLK:
		return callback->cancel_result;
	default:
		return callback->lock_result;
	}
}

static const struct file_operations file_lock_test_callback_fops = {
	.lock = file_lock_test_callback,
};

static void file_lock_test_read_write(struct kunit *test)
{
	const fl_owner_t owner_a = &file_lock_test_owner_tokens[0];
	const fl_owner_t owner_b = &file_lock_test_owner_tokens[1];
	const fl_owner_t owner_c = &file_lock_test_owner_tokens[2];
	struct file_lock conflict;
	struct file *file;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner_a, F_RDLCK, 0, 9, 0));
	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner_b, F_RDLCK, 0, 9, 0));
	KUNIT_EXPECT_TRUE(test, vfs_inode_has_locks(file_inode(file)));

	file_lock_test_init(&conflict, file, owner_c, F_WRLCK, 0, 9, 0);
	KUNIT_EXPECT_EQ(test, -EAGAIN, posix_lock_file(file, &conflict, NULL));
	KUNIT_EXPECT_EQ(test, -EAGAIN,
			file_lock_test_apply(file, owner_c, F_WRLCK, 0, 9, 0));

	file_lock_test_init(&conflict, file, owner_c, F_WRLCK, 0, 9, 0);
	posix_test_lock(file, &conflict);
	KUNIT_EXPECT_EQ(test, F_RDLCK, conflict.c.flc_type);
	KUNIT_EXPECT_EQ(test, 0, conflict.fl_start);
	KUNIT_EXPECT_EQ(test, 9, conflict.fl_end);

	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner_a));
	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner_b));
	KUNIT_EXPECT_FALSE(test, vfs_inode_has_locks(file_inode(file)));
	fput(file);
}

static void file_lock_test_merge_split(struct kunit *test)
{
	const fl_owner_t owner = &file_lock_test_owner_tokens[0];
	struct file_lock_test_region regions[3];
	struct file *file;
	size_t count;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner, F_WRLCK, 10, 19, 0));
	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner, F_WRLCK, 20, 29, 0));
	count = file_lock_test_snapshot(file_inode(file), regions, 3);
	KUNIT_ASSERT_EQ(test, 1, count);
	KUNIT_EXPECT_EQ(test, 10, regions[0].start);
	KUNIT_EXPECT_EQ(test, 29, regions[0].end);

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner, F_RDLCK, 15, 20, 0));
	count = file_lock_test_snapshot(file_inode(file), regions, 3);
	KUNIT_ASSERT_EQ(test, 3, count);
	KUNIT_EXPECT_EQ(test, F_WRLCK, regions[0].type);
	KUNIT_EXPECT_EQ(test, 10, regions[0].start);
	KUNIT_EXPECT_EQ(test, 14, regions[0].end);
	KUNIT_EXPECT_EQ(test, F_RDLCK, regions[1].type);
	KUNIT_EXPECT_EQ(test, 15, regions[1].start);
	KUNIT_EXPECT_EQ(test, 20, regions[1].end);
	KUNIT_EXPECT_EQ(test, F_WRLCK, regions[2].type);
	KUNIT_EXPECT_EQ(test, 21, regions[2].start);
	KUNIT_EXPECT_EQ(test, 29, regions[2].end);

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner, F_WRLCK, 15, 20, 0));
	count = file_lock_test_snapshot(file_inode(file), regions, 3);
	KUNIT_ASSERT_EQ(test, 1, count);
	KUNIT_EXPECT_EQ(test, F_WRLCK, regions[0].type);
	KUNIT_EXPECT_EQ(test, 10, regions[0].start);
	KUNIT_EXPECT_EQ(test, 29, regions[0].end);

	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner));
	KUNIT_EXPECT_FALSE(test, vfs_inode_has_locks(file_inode(file)));
	fput(file);
}

static void file_lock_test_blocked_removal(struct kunit *test)
{
	const fl_owner_t owner_a = &file_lock_test_owner_tokens[0];
	const fl_owner_t owner_b = &file_lock_test_owner_tokens[1];
	struct file_lock blocked;
	struct file *file;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner_a, F_WRLCK, 0, 9, 0));
	file_lock_test_init(&blocked, file, owner_b, F_RDLCK, 0, 9, FL_SLEEP);
	KUNIT_EXPECT_EQ(test, FILE_LOCK_DEFERRED,
			posix_lock_file(file, &blocked, NULL));
	/* Pairs with the release store after blocked removal. */
	KUNIT_EXPECT_NOT_NULL(test, smp_load_acquire(&blocked.c.flc_blocker));
	KUNIT_EXPECT_EQ(test, 0, locks_delete_block(&blocked));
	/* Pairs with the release store in locks_delete_block(). */
	KUNIT_EXPECT_NULL(test, smp_load_acquire(&blocked.c.flc_blocker));
	KUNIT_EXPECT_EQ(test, -ENOENT, locks_delete_block(&blocked));

	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner_a));
	fput(file);
}

static void file_lock_test_deadlock_admission(struct kunit *test)
{
	const fl_owner_t owner_a = &file_lock_test_owner_tokens[0];
	const fl_owner_t owner_b = &file_lock_test_owner_tokens[1];
	struct file_lock a_wait;
	struct file_lock b_wait;
	struct file *file;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner_a, F_WRLCK, 0, 9, 0));
	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner_b, F_WRLCK, 10, 19,
					     0));

	file_lock_test_init(&b_wait, file, owner_b, F_WRLCK, 0, 9, FL_SLEEP);
	KUNIT_EXPECT_EQ(test, FILE_LOCK_DEFERRED,
			posix_lock_file(file, &b_wait, NULL));

	file_lock_test_init(&a_wait, file, owner_a, F_WRLCK, 10, 19, FL_SLEEP);
	KUNIT_EXPECT_EQ(test, -EDEADLK, posix_lock_file(file, &a_wait, NULL));
	KUNIT_EXPECT_EQ(test, -ENOENT, locks_delete_block(&a_wait));
	KUNIT_EXPECT_EQ(test, 0, locks_delete_block(&b_wait));

	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner_a));
	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner_b));
	fput(file);
}

static void file_lock_test_vfs_dispatch(struct kunit *test)
{
	struct file_lock_test_callback callback = {
		.test_result = -EIO,
		.lock_result = -ENOLCK,
		.cancel_result = -EROFS,
	};
	struct file_lock lock;
	struct file *file;

	file = file_lock_test_create(&file_lock_test_callback_fops, &callback);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	file_lock_test_init(&lock, file, file, F_RDLCK, 0, OFFSET_MAX, 0);
	KUNIT_EXPECT_EQ(test, -EIO, vfs_test_lock(file, &lock));
	KUNIT_EXPECT_EQ(test, 1U, callback.calls);
	KUNIT_EXPECT_EQ(test, F_GETLK, callback.last_cmd);

	KUNIT_EXPECT_EQ(test, -ENOLCK,
			vfs_lock_file(file, F_SETLK, &lock, NULL));
	KUNIT_EXPECT_EQ(test, 2U, callback.calls);
	KUNIT_EXPECT_EQ(test, F_SETLK, callback.last_cmd);

	KUNIT_EXPECT_EQ(test, -EROFS, vfs_cancel_lock(file, &lock));
	KUNIT_EXPECT_EQ(test, 3U, callback.calls);
	KUNIT_EXPECT_EQ(test, F_CANCELLK, callback.last_cmd);
	KUNIT_EXPECT_FALSE(test, vfs_inode_has_locks(file_inode(file)));
	fput(file);
}

#ifdef CONFIG_RUST_FILE_LOCK_STATE
static void file_lock_test_failure_recovery(struct kunit *test)
{
	const fl_owner_t owner = &file_lock_test_owner_tokens[0];
	struct file *file;
	unsigned int context_count;
	unsigned int context_stage;
	unsigned int entry_count;
	unsigned int entry_stage;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	context_stage = RUST_FILE_LOCK_STAGE_POSIX_LOCK_CONTEXT;
	entry_stage = RUST_FILE_LOCK_STAGE_POSIX_LOCK_ENTRY;

	rust_file_lock_state_test_reset();
	rust_file_lock_state_test_fail_next(entry_stage);
	KUNIT_EXPECT_EQ(test, -ENOLCK,
			file_lock_test_apply(file, owner, F_WRLCK, 0, 9, 0));
	KUNIT_EXPECT_EQ(test, 1U, rust_file_lock_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			file_lock_test_apply(file, owner, F_WRLCK, 0, 9, 0));
	KUNIT_EXPECT_EQ(test, 0, file_lock_test_unlock_all(file, owner));
	entry_count = rust_file_lock_state_test_count(entry_stage);
	context_count = rust_file_lock_state_test_count(context_stage);
	KUNIT_EXPECT_EQ(test, 3U, entry_count);
	KUNIT_EXPECT_EQ(test, 2U, context_count);
	KUNIT_EXPECT_FALSE(test, vfs_inode_has_locks(file_inode(file)));
	fput(file);
}
#endif

static int file_lock_test_worker(void *data)
{
	struct file_lock_test_worker *worker = data;
	const fl_owner_t owner = &file_lock_test_owner_tokens[worker->index];
	loff_t start = 1000 + worker->index * 100;
	loff_t end = start + 99;
	unsigned int round;

	complete(&worker->started);
	wait_for_completion(worker->gate);

	for (round = 0; round < FILE_LOCK_TEST_ROUNDS && !kthread_should_stop();
	     round++) {
		if (file_lock_test_apply(worker->file, owner, F_WRLCK, start,
					 end, 0))
			atomic_inc(&worker->errors);
		if (file_lock_test_apply(worker->file, owner, F_UNLCK, start,
					 end, 0))
			atomic_inc(&worker->errors);
	}

	complete(&worker->done);
	set_current_state(TASK_INTERRUPTIBLE);
	while (!kthread_should_stop())
		schedule();
	__set_current_state(TASK_RUNNING);
	return 0;
}

static void file_lock_test_concurrent(struct kunit *test)
{
	struct file_lock_test_worker workers[FILE_LOCK_TEST_WORKERS];
	struct task_struct *tasks[FILE_LOCK_TEST_WORKERS];
	struct completion gate;
	struct file *file;
	bool timed_out = false;
	unsigned int started = 0;
	unsigned int index;

	file = file_lock_test_create(NULL, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	init_completion(&gate);

	for (index = 0; index < FILE_LOCK_TEST_WORKERS; index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		init_completion(&workers[index].started);
		init_completion(&workers[index].done);
		workers[index].gate = &gate;
		workers[index].file = file;
		workers[index].index = index;
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(file_lock_test_worker,
					   &workers[index], "file-lock-test-%u",
					   index);
		if (IS_ERR(tasks[index])) {
			timed_out = true;
			break;
		}
		started++;
	}

	for (index = 0; index < started; index++) {
		if (!wait_for_completion_timeout(&workers[index].started,
						 FILE_LOCK_TEST_TIMEOUT)) {
			timed_out = true;
			break;
		}
	}

	complete_all(&gate);
	for (index = 0; index < started; index++) {
		if (!timed_out &&
		    !wait_for_completion_timeout(&workers[index].done,
						 FILE_LOCK_TEST_TIMEOUT))
			timed_out = true;
		kthread_stop(tasks[index]);
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
	for (index = 0; index < started; index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	KUNIT_EXPECT_FALSE(test, vfs_inode_has_locks(file_inode(file)));
	fput(file);
}

static struct kunit_case file_lock_test_cases[] = {
	KUNIT_CASE(file_lock_test_read_write),
	KUNIT_CASE(file_lock_test_merge_split),
	KUNIT_CASE(file_lock_test_blocked_removal),
	KUNIT_CASE(file_lock_test_deadlock_admission),
	KUNIT_CASE(file_lock_test_vfs_dispatch),
#ifdef CONFIG_RUST_FILE_LOCK_STATE
	KUNIT_CASE(file_lock_test_failure_recovery),
#endif
	KUNIT_CASE(file_lock_test_concurrent),
	{}
};

static struct kunit_suite file_lock_test_suite = {
	.name = "file_lock_state",
	.test_cases = file_lock_test_cases,
};

kunit_test_suite(file_lock_test_suite);
