// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/anon_inodes.h>
#include <linux/completion.h>
#include <linux/fdtable.h>
#include <linux/fd-file-rcu-rust.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/mutex.h>
#include <linux/sched.h>
#include <linux/task_work.h>

#define FD_FILE_TEST_TIMEOUT_MS 5000
#define FD_FILE_TEST_WORKERS 4

struct fd_file_reader_context {
	struct completion started;
	struct completion done;
	struct files_struct *files;
	struct file *file;
	unsigned int fd;
	atomic_t stop;
	atomic_t lookups;
	atomic_t errors;
};

static atomic_t fd_file_release_count;

static int fd_file_test_release(struct inode *inode, struct file *file)
{
	atomic_inc(&fd_file_release_count);
	return 0;
}

static const struct file_operations fd_file_test_fops = {
	.release = fd_file_test_release,
};

static struct file *fd_file_test_create(void)
{
	return anon_inode_getfile("fd-file-rcu-state", &fd_file_test_fops, NULL,
				  O_RDONLY);
}

static void fd_file_test_install(struct kunit *test, struct file *file,
				 unsigned int *fd)
{
	int installed;

	installed = get_unused_fd_flags(0);
	KUNIT_ASSERT_GE(test, installed, 0);
	*fd = installed;
	fd_install(*fd, file);
}

static void fd_file_test_close(struct kunit *test, unsigned int fd)
{
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	task_work_run();
	flush_delayed_fput();
}

static bool fd_file_test_wait(struct completion *completion)
{
	unsigned long timeout = msecs_to_jiffies(FD_FILE_TEST_TIMEOUT_MS);

	return wait_for_completion_timeout(completion, timeout);
}

static void fd_file_test_lookup(struct kunit *test)
{
	struct files_struct *files = current->files;
	struct file *file;
	struct file *looked_up;
	unsigned int fd;
	unsigned int max_fds;

	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	fd_file_test_install(test, file, &fd);

	rcu_read_lock();
	max_fds = files_fdtable(files)->max_fds;
	looked_up = files_lookup_fd_raw(files, fd);
	rcu_read_unlock();
	KUNIT_EXPECT_PTR_EQ(test, file, looked_up);

	spin_lock(&files->file_lock);
	looked_up = files_lookup_fd_locked(files, fd);
	spin_unlock(&files->file_lock);
	KUNIT_EXPECT_PTR_EQ(test, file, looked_up);

	rcu_read_lock();
	looked_up = files_lookup_fd_raw(files, max_fds);
	rcu_read_unlock();
	KUNIT_EXPECT_NULL(test, looked_up);

	spin_lock(&files->file_lock);
	looked_up = files_lookup_fd_locked(files, max_fds);
	spin_unlock(&files->file_lock);
	KUNIT_EXPECT_NULL(test, looked_up);

	atomic_set(&fd_file_release_count, 0);
	fd_file_test_close(test, fd);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}

static void fd_file_test_close_on_exec(struct kunit *test)
{
	struct file *file;
	unsigned int fd;

	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	fd_file_test_install(test, file, &fd);

	rcu_read_lock();
	KUNIT_EXPECT_FALSE(test, close_on_exec(fd, current->files));
	rcu_read_unlock();
	set_close_on_exec(fd, 1);
	rcu_read_lock();
	KUNIT_EXPECT_TRUE(test, close_on_exec(fd, current->files));
	rcu_read_unlock();
	set_close_on_exec(fd, 0);
	rcu_read_lock();
	KUNIT_EXPECT_FALSE(test, close_on_exec(fd, current->files));
	rcu_read_unlock();

	atomic_set(&fd_file_release_count, 0);
	fd_file_test_close(test, fd);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}

static void fd_file_test_light_state(struct kunit *test)
{
	struct fd borrowed;
	struct fd cloned;
	struct fd empty = EMPTY_FD;
	struct file *file;

	atomic_set(&fd_file_release_count, 0);
	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_EXPECT_TRUE(test, fd_empty(empty));
	KUNIT_EXPECT_EQ(test, 0UL, empty.word);

	borrowed = BORROWED_FD(file);
	KUNIT_EXPECT_FALSE(test, fd_empty(borrowed));
	KUNIT_EXPECT_PTR_EQ(test, file, fd_file(borrowed));
	KUNIT_EXPECT_EQ(test, 0UL, borrowed.word & FDPUT_FPUT);
	fdput(borrowed);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fd_file_release_count));

	cloned = CLONED_FD(file);
	KUNIT_EXPECT_FALSE(test, fd_empty(cloned));
	KUNIT_EXPECT_PTR_EQ(test, file, fd_file(cloned));
	KUNIT_EXPECT_EQ(test, FDPUT_FPUT, cloned.word & FDPUT_FPUT);
	KUNIT_EXPECT_EQ(test, 0UL, cloned.word & FDPUT_POS_UNLOCK);
	fdput(cloned);
	task_work_run();
	flush_delayed_fput();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}

static void fd_file_test_fdput_pos(struct kunit *test)
{
	struct fd fd;
	struct file *file;

	atomic_set(&fd_file_release_count, 0);
	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

#ifdef CONFIG_RUST_FD_FILE_RCU_STATE
	rust_fd_file_rcu_test_reset();
#endif

	mutex_lock(&file->f_pos_lock);
	fd = CLONED_FD(file);
	fd.word |= FDPUT_POS_UNLOCK;
	fdput_pos(fd);

	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&file->f_pos_lock));
#ifdef CONFIG_RUST_FD_FILE_RCU_STATE
	KUNIT_ASSERT_EQ(test, 2, rust_fd_file_rcu_test_event_count());
	KUNIT_EXPECT_EQ(test, RUST_FD_FILE_RCU_TEST_EVENT_POS_UNLOCK,
			rust_fd_file_rcu_test_event(0));
	KUNIT_EXPECT_EQ(test, RUST_FD_FILE_RCU_TEST_EVENT_FPUT,
			rust_fd_file_rcu_test_event(1));
#endif

	task_work_run();
	flush_delayed_fput();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}

#ifdef CONFIG_RUST_FD_FILE_RCU_STATE
static void fd_file_test_failure_recovery(struct kunit *test)
{
	struct files_struct *files = current->files;
	struct file *file;
	struct file *looked_up;
	unsigned int fd;
	unsigned int max_fds;

	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	fd_file_test_install(test, file, &fd);

	rust_fd_file_rcu_test_reset();
	rust_fd_file_rcu_test_fail_next(RUST_FD_FILE_RCU_TEST_FAIL_LOOKUP);
	rcu_read_lock();
	max_fds = files_fdtable(files)->max_fds;
	looked_up = files_lookup_fd_raw(files, fd);
	rcu_read_unlock();
	KUNIT_ASSERT_FALSE(test, fd >= max_fds);
	KUNIT_EXPECT_NULL(test, looked_up);
	KUNIT_ASSERT_EQ(test, 1, rust_fd_file_rcu_test_failure_count());

	rcu_read_lock();
	looked_up = files_lookup_fd_raw(files, fd);
	rcu_read_unlock();
	KUNIT_EXPECT_PTR_EQ(test, file, looked_up);

	rust_fd_file_rcu_test_reset();
	atomic_set(&fd_file_release_count, 0);
	fd_file_test_close(test, fd);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}
#endif

static int fd_file_test_reader(void *data)
{
	struct fd_file_reader_context *context = data;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		struct fd borrowed;
		struct fd cloned;
		struct fd empty = EMPTY_FD;
		struct file *looked_up;

		rcu_read_lock();
		looked_up = files_lookup_fd_raw(context->files, context->fd);
		rcu_read_unlock();
		if (looked_up != context->file)
			atomic_inc(&context->errors);

		spin_lock(&context->files->file_lock);
		looked_up = files_lookup_fd_locked(context->files, context->fd);
		spin_unlock(&context->files->file_lock);
		if (looked_up != context->file)
			atomic_inc(&context->errors);

		borrowed = BORROWED_FD(context->file);
		cloned = CLONED_FD(context->file);
		if (fd_empty(borrowed) || fd_empty(cloned) ||
		    !fd_empty(empty) || fd_file(borrowed) != context->file ||
		    fd_file(cloned) != context->file ||
		    (cloned.word & FDPUT_FPUT) == 0)
			atomic_inc(&context->errors);

		count++;
		if (!(count & 63))
			cond_resched();
	}

	atomic_set(&context->lookups, count);
	complete(&context->done);
	return 0;
}

static void fd_file_test_concurrent(struct kunit *test)
{
	struct fd_file_reader_context contexts[FD_FILE_TEST_WORKERS] = {};
	struct task_struct *tasks[FD_FILE_TEST_WORKERS] = {};
	struct files_struct *files;
	struct file *file;
	unsigned int fd;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	atomic_set(&fd_file_release_count, 0);
	file = fd_file_test_create();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	fd_file_test_install(test, file, &fd);
	files = dup_fd(current->files, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(files));

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].files = files;
		contexts[index].file = file;
		contexts[index].fd = fd;
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].lookups, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(fd_file_test_reader,
					   &contexts[index],
					   "fd-file-reader-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!fd_file_test_wait(&contexts[index].started))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!fd_file_test_wait(&contexts[index].done))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GT(test, atomic_read(&contexts[index].lookups), 0);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
	put_files_struct(files);
	fd_file_test_close(test, fd);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fd_file_release_count));
}

static struct kunit_case fd_file_test_cases[] = {
	KUNIT_CASE(fd_file_test_lookup),
	KUNIT_CASE(fd_file_test_close_on_exec),
	KUNIT_CASE(fd_file_test_light_state),
	KUNIT_CASE(fd_file_test_fdput_pos),
#ifdef CONFIG_RUST_FD_FILE_RCU_STATE
	KUNIT_CASE(fd_file_test_failure_recovery),
#endif
	KUNIT_CASE(fd_file_test_concurrent),
	{}
};

static struct kunit_suite fd_file_test_suite = {
	.name = "fd_file_rcu_state",
	.test_cases = fd_file_test_cases,
};

kunit_test_suite(fd_file_test_suite);

MODULE_DESCRIPTION("KUnit tests for fd lookup and light file state");
MODULE_LICENSE("GPL");
