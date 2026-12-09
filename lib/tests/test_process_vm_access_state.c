// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/limits.h>
#include <linux/mm.h>
#include <linux/mman.h>
#include <linux/pidfd-operation-state-rust.h>
#include <linux/poll.h>
#include <linux/process-vm-access-state-rust.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <linux/uaccess.h>
#include <linux/uio.h>
#include <linux/workqueue.h>

#include <uapi/linux/pidfd.h>

#define PROCESS_VM_TEST_WORKERS 4
#define PROCESS_VM_TEST_TIMEOUT (5 * HZ)
#define PROCESS_VM_TEST_BATCH_PAGES 1025
#define PROCESS_VM_TEST_POLL_RETRIES 1000

struct process_vm_test_worker {
	struct work_struct work;
	struct completion done;
	pid_t target;
	void __user *remote;
	size_t length;
	char local[PAGE_SIZE];
	int retval;
};

struct process_vm_test_target {
	struct completion release;
	struct completion started;
	pid_t pid;
	int fd;
};

#ifdef CONFIG_RUST_PROCESS_VM_ACCESS_STATE
static u32 process_vm_test_count(u32 stage)
{
	return rust_process_vm_access_test_count(stage);
}

static int process_vm_test_simulate_failure(u32 stage)
{
	return rust_process_vm_access_test_simulate_failure(stage);
}
#endif

static int process_vm_test_hold(void *data)
{
	struct process_vm_test_target *target = data;

	complete(&target->started);
	wait_for_completion(&target->release);
	do_exit(0);
}

static void process_vm_test_stop_target(void *data)
{
	struct process_vm_test_target *target = data;
	struct file *file;
	unsigned int poll_flags = 0;
	int status;
	int ret;
	int index;

	if (target->pid <= 0)
		return;
	complete(&target->release);
	if (target->fd >= 0) {
		file = fget(target->fd);
		if (file) {
			for (index = 0; index < PROCESS_VM_TEST_POLL_RETRIES;
			     index++) {
				poll_flags = file->f_op->poll(file, NULL);
				if (poll_flags & EPOLLIN)
					break;
				schedule_timeout_uninterruptible(1);
			}
			fput(file);
		}
		close_fd(target->fd);
		target->fd = -1;
	}
	ret = kernel_wait(target->pid, &status);
	if (ret != target->pid && !(poll_flags & EPOLLIN))
		pr_warn("process_vm_access_state target %d did not reap: %d\n",
			target->pid, ret);
	kernel_sigaction(SIGCHLD, SIG_IGN);
}

static pid_t process_vm_test_start_target(struct kunit *test)
{
	struct process_vm_test_target *target;

	target = kunit_kzalloc(test, sizeof(*target), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, target);
	init_completion(&target->release);
	init_completion(&target->started);
	target->fd = -1;
	KUNIT_ASSERT_NOT_NULL(test, current->mm);
	kernel_sigaction(SIGCHLD, SIG_DFL);
	target->pid = user_mode_thread(process_vm_test_hold, target, SIGCHLD);
	KUNIT_ASSERT_GT(test, target->pid, 0);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, process_vm_test_stop_target,
					 target));
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(&target->started,
						    PROCESS_VM_TEST_TIMEOUT),
			0);
	target->fd = pidfd_open(target->pid, PIDFD_NONBLOCK);
	KUNIT_ASSERT_GE(test, target->fd, 0);
	return target->pid;
}

static void __user *process_vm_test_map(struct kunit *test, size_t length)
{
	unsigned long address;

	KUNIT_ASSERT_GT(test, length, 0);
	address = kunit_vm_mmap(test, NULL, 0, length, PROT_READ | PROT_WRITE,
				MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	KUNIT_ASSERT_LT(test, address, (unsigned long)TASK_SIZE);
	return (void __user *)address;
}

static void process_vm_test_copy_to_user(struct kunit *test, void __user *to,
					 const void *from, size_t length)
{
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(to, from, length));
}

static void process_vm_test_copy_from_user(struct kunit *test, void *to,
					   const void __user *from,
					   size_t length)
{
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(to, from, length));
}

static struct iovec __user *
process_vm_test_user_iovec(struct kunit *test, const struct iovec *vectors,
			   size_t count)
{
	struct iovec __user *user_vectors;

	KUNIT_ASSERT_GT(test, count, 0);
	user_vectors = process_vm_test_map(test, count * sizeof(*vectors));
	process_vm_test_copy_to_user(test, user_vectors, vectors,
				     count * sizeof(*vectors));
	return user_vectors;
}

static ssize_t process_vm_test_rw(struct kunit *test, pid_t pid,
				  const struct iovec *local, size_t local_count,
				  const struct iovec *remote,
				  size_t remote_count, unsigned long flags,
				  int vm_write)
{
	struct iovec __user *user_local;
	struct iovec __user *user_remote;

	user_local = process_vm_test_user_iovec(test, local, local_count);
	user_remote = remote_count ? process_vm_test_user_iovec(test, remote,
								remote_count) :
				     NULL;
	return process_vm_rw(pid, user_local, local_count, user_remote,
			     remote_count, flags, vm_write);
}

static void process_vm_test_fill_user(struct kunit *test, void __user *address,
				      size_t length, unsigned char value)
{
	void *buffer;

	buffer = kunit_kzalloc(test, length, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buffer);
	memset(buffer, value, length);
	process_vm_test_copy_to_user(test, address, buffer, length);
}

static void process_vm_test_expect_user(struct kunit *test,
					const void __user *address,
					size_t length, unsigned char value)
{
	void *buffer;
	size_t index;

	buffer = kunit_kzalloc(test, length, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buffer);
	process_vm_test_copy_from_user(test, buffer, address, length);
	for (index = 0; index < length; index++)
		KUNIT_ASSERT_EQ_MSG(test, value,
				    ((unsigned char *)buffer)[index],
				    "offset %zu", index);
}

static unsigned long process_vm_test_wait(struct completion *done)
{
	return wait_for_completion_timeout(done, PROCESS_VM_TEST_TIMEOUT);
}

static void process_vm_test_read_write(struct kunit *test)
{
	const size_t length = 2 * PAGE_SIZE + 37;
	unsigned long remote_offset = PAGE_SIZE - 19;
	struct iovec local_read;
	struct iovec local_write;
	struct iovec remote;
	void __user *local_read_address;
	void __user *local_write_address;
	void __user *remote_address;
	void __user *remote_base;
	void *expected;
	void *observed;
	pid_t target;
	ssize_t retval;

	remote_base = process_vm_test_map(test, 4 * PAGE_SIZE);
	target = process_vm_test_start_target(test);
	remote_address = remote_base + remote_offset;
	local_read_address = process_vm_test_map(test, length);
	local_write_address = process_vm_test_map(test, length);

	expected = kunit_kzalloc(test, length, GFP_KERNEL);
	observed = kunit_kzalloc(test, length, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, expected);
	KUNIT_ASSERT_NOT_NULL(test, observed);
	memset(expected, 0x6d, length);
	process_vm_test_copy_to_user(test, remote_address, expected, length);

	local_read.iov_base = local_read_address;
	local_read.iov_len = length;
	remote.iov_base = remote_address;
	remote.iov_len = length;
	retval = process_vm_test_rw(test, target, &local_read, 1, &remote, 1, 0,
				    0);
	KUNIT_EXPECT_EQ(test, length, retval);
	process_vm_test_copy_from_user(test, observed, local_read_address,
				       length);
	KUNIT_EXPECT_MEMEQ(test, expected, observed, length);

	memset(expected, 0xa4, length);
	process_vm_test_copy_to_user(test, local_write_address, expected,
				     length);
	local_write.iov_base = local_write_address;
	local_write.iov_len = length;
	retval = process_vm_test_rw(test, target, &local_write, 1, &remote, 1,
				    0, 1);
	KUNIT_EXPECT_EQ(test, length, retval);
	process_vm_test_copy_from_user(test, observed, remote_address, length);
	KUNIT_EXPECT_MEMEQ(test, expected, observed, length);
}

static void process_vm_test_partial(struct kunit *test)
{
	struct iovec local;
	struct iovec remote[2];
	void __user *local_address;
	void __user *remote_base;
	pid_t target;
	ssize_t retval;

	remote_base = process_vm_test_map(test, 2 * PAGE_SIZE);
	target = process_vm_test_start_target(test);
	local_address = process_vm_test_map(test, 2 * PAGE_SIZE);
	process_vm_test_fill_user(test, remote_base, 64, 0x3c);
	memset(&remote[1], 0, sizeof(remote[1]));

	local.iov_base = local_address;
	local.iov_len = 128;
	remote[0].iov_base = remote_base;
	remote[0].iov_len = 64;
	remote[1].iov_base = remote_base + 8 * PAGE_SIZE;
	remote[1].iov_len = 64;

	retval = process_vm_test_rw(test, target, &local, 1, remote, 2, 0, 0);
	KUNIT_EXPECT_EQ(test, 64, retval);
	process_vm_test_expect_user(test, local_address, 64, 0x3c);
	process_vm_test_expect_user(test, local_address + 64, 64, 0);
}

static void process_vm_test_batch_boundary(struct kunit *test)
{
	const size_t length = PROCESS_VM_TEST_BATCH_PAGES * PAGE_SIZE;
	struct iovec local;
	struct iovec remote;
	void __user *local_address;
	void __user *remote_address;
	unsigned char page_value;
	void *scratch;
	pid_t target;
	ssize_t retval;
	size_t index;
	void __user *page_address;

	remote_address = process_vm_test_map(test, length);
	target = process_vm_test_start_target(test);
	local_address = process_vm_test_map(test, length);
	scratch = kunit_kzalloc(test, PAGE_SIZE, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, scratch);

	for (index = 0; index < PROCESS_VM_TEST_BATCH_PAGES; index++) {
		page_value = index & 0xff;
		memset(scratch, page_value, PAGE_SIZE);
		process_vm_test_copy_to_user(test,
					     remote_address + index * PAGE_SIZE,
					     scratch, PAGE_SIZE);
	}

	local.iov_base = local_address;
	local.iov_len = length;
	remote.iov_base = remote_address;
	remote.iov_len = length;
	retval = process_vm_test_rw(test, target, &local, 1, &remote, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, length, retval);

	for (index = 0; index < PROCESS_VM_TEST_BATCH_PAGES; index++) {
		page_value = index & 0xff;
		page_address = local_address + index * PAGE_SIZE;
		process_vm_test_copy_from_user(test, scratch, page_address,
					       PAGE_SIZE);
		KUNIT_EXPECT_EQ_MSG(test, page_value,
				    ((unsigned char *)scratch)[0], "page %zu",
				    index);
		KUNIT_EXPECT_EQ_MSG(test, page_value,
				    ((unsigned char *)scratch)[PAGE_SIZE - 1],
				    "page %zu tail", index);
	}
}

static void process_vm_test_validation(struct kunit *test)
{
	struct iovec local[2] = {};
	struct iovec remote[2] = {};
	struct kvec local_vector;
	struct iov_iter iter;
	void __user *local_address;
	void __user *remote_address;
	void *kernel_local;
	pid_t target;
	ssize_t retval;

	remote_address = process_vm_test_map(test, PAGE_SIZE);
	target = process_vm_test_start_target(test);
	local_address = process_vm_test_map(test, PAGE_SIZE);
	kernel_local = kunit_kzalloc(test, PAGE_SIZE, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, kernel_local);

	local[0].iov_base = local_address;
	local[0].iov_len = PAGE_SIZE;
	local[1].iov_base = local_address;
	local[1].iov_len = PAGE_SIZE;
	remote[0].iov_base = remote_address;
	remote[0].iov_len = PAGE_SIZE;
	remote[1].iov_base = remote_address;
	remote[1].iov_len = PAGE_SIZE;

	retval = process_vm_test_rw(test, target, local, 1, remote, 1, 1, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, retval);
	retval = process_vm_test_rw(test, INT_MAX, local, 1, remote, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, -ESRCH, retval);

	local[0].iov_len = 0;
	retval = process_vm_test_rw(test, target, local, 1, remote, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, 0, retval);

	local[0].iov_len = PAGE_SIZE;
	retval = process_vm_test_rw(test, target, local, 1, remote, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, 0, retval);

	local_vector.iov_base = kernel_local;
	local_vector.iov_len = PAGE_SIZE;
	iov_iter_kvec(&iter, ITER_DEST, &local_vector, 1, PAGE_SIZE);
	remote[0].iov_len = SIZE_MAX;
	retval = process_vm_rw_core(target, &iter, remote, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, 0, retval);
}

#ifdef CONFIG_RUST_PROCESS_VM_ACCESS_STATE
static ssize_t process_vm_test_op(pid_t target,
				  struct iovec __user *local_vectors,
				  size_t local_count,
				  struct iovec __user *remote_vectors,
				  size_t remote_count)
{
	return process_vm_rw(target, local_vectors, local_count, remote_vectors,
			     remote_count, 0, 0);
}

static void process_vm_test_failure(struct kunit *test)
{
	const size_t large_length = 17 * PAGE_SIZE;
	struct iovec large_local_iov;
	struct iovec large_remote_iov;
	struct iovec local_iov;
	struct iovec remote_iov;
	struct iovec __user *large_local_vectors;
	struct iovec __user *large_remote_vectors;
	struct iovec __user *local_vectors;
	struct iovec __user *remote_vectors;
	void __user *large_local;
	void __user *large_remote;
	void __user *local;
	void __user *remote;
	unsigned int stage;
	pid_t target;
	ssize_t retval;

	local = process_vm_test_map(test, PAGE_SIZE);
	target = process_vm_test_start_target(test);
	remote = process_vm_test_map(test, PAGE_SIZE);
	local_iov.iov_base = local;
	local_iov.iov_len = 64;
	remote_iov.iov_base = remote;
	remote_iov.iov_len = 64;
	local_vectors = process_vm_test_user_iovec(test, &local_iov, 1);
	remote_vectors = process_vm_test_user_iovec(test, &remote_iov, 1);

	large_local = process_vm_test_map(test, large_length);
	large_remote = process_vm_test_map(test, large_length);
	large_local_iov.iov_base = large_local;
	large_local_iov.iov_len = large_length;
	large_remote_iov.iov_base = large_remote;
	large_remote_iov.iov_len = large_length;
	large_local_vectors =
		process_vm_test_user_iovec(test, &large_local_iov, 1);
	large_remote_vectors =
		process_vm_test_user_iovec(test, &large_remote_iov, 1);

	for (stage = 0; stage < RUST_PROCESS_VM_TEST_STAGE_COUNT; stage++) {
		u32 failures;

		rust_process_vm_access_test_reset();
		rust_process_vm_access_test_fail_next(stage);
		failures = rust_process_vm_access_test_failure_count();
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
				    process_vm_test_simulate_failure(stage),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_process_vm_access_test_failure_count(),
				    failures, "stage %u", stage);
	}

	for (stage = 0; stage < RUST_PROCESS_VM_TEST_STAGE_COUNT; stage++) {
		ssize_t expected = -ENOMEM;

		rust_process_vm_access_test_reset();
		rust_process_vm_access_test_fail_next(stage);
		if (stage == RUST_PROCESS_VM_TEST_ALLOCATE)
			retval = process_vm_test_op(target, large_local_vectors,
						    1, large_remote_vectors, 1);
		else
			retval = process_vm_test_op(target, local_vectors, 1,
						    remote_vectors, 1);
		if (stage == RUST_PROCESS_VM_TEST_UNPIN)
			expected = 64;
		KUNIT_EXPECT_EQ_MSG(test, expected, retval, "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, process_vm_test_count(stage), 0,
				    "stage %u", stage);
	}

	rust_process_vm_access_test_reset();
	process_vm_test_fill_user(test, remote, 64, 0x77);
	retval =
		process_vm_test_op(target, local_vectors, 1, remote_vectors, 1);
	KUNIT_EXPECT_EQ(test, 64, retval);
}
#endif

static void process_vm_test_worker(struct work_struct *work)
{
	struct process_vm_test_worker *worker =
		container_of(work, struct process_vm_test_worker, work);
	struct iovec remote = {
		.iov_base = worker->remote,
		.iov_len = worker->length,
	};
	struct kvec local = {
		.iov_base = worker->local,
		.iov_len = worker->length,
	};
	struct iov_iter iter;

	iov_iter_kvec(&iter, ITER_DEST, &local, 1, worker->length);
	worker->retval =
		process_vm_rw_core(worker->target, &iter, &remote, 1, 0, 0);
	complete(&worker->done);
}

static void process_vm_test_concurrent(struct kunit *test)
{
	struct process_vm_test_worker *workers;
	struct completion *done;
	void __user *remote;
	pid_t target;
	size_t workers_size;
	unsigned long wait_result;
	int index;

	workers_size = PROCESS_VM_TEST_WORKERS * sizeof(*workers);
	workers = kunit_kzalloc(test, workers_size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	remote = process_vm_test_map(test, PROCESS_VM_TEST_WORKERS * PAGE_SIZE);
	target = process_vm_test_start_target(test);
	for (index = 0; index < PROCESS_VM_TEST_WORKERS; index++) {
		workers[index].target = target;
		workers[index].remote = remote + index * PAGE_SIZE;
		workers[index].length = 512;
		workers[index].retval = -EINPROGRESS;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, process_vm_test_worker);
		process_vm_test_fill_user(test, workers[index].remote,
					  workers[index].length, 0x5a + index);
		KUNIT_ASSERT_TRUE(test, schedule_work(&workers[index].work));
	}

	for (index = 0; index < PROCESS_VM_TEST_WORKERS; index++) {
		done = &workers[index].done;
		wait_result = process_vm_test_wait(done);
		KUNIT_ASSERT_GT(test, wait_result, 0);
		flush_work(&workers[index].work);
		KUNIT_EXPECT_EQ(test, workers[index].length,
				workers[index].retval);
		KUNIT_EXPECT_EQ(test, 0x5a + index,
				(unsigned char)workers[index].local[0]);
		KUNIT_EXPECT_EQ(test, 0x5a + index,
				(unsigned char)workers[index]
					.local[workers[index].length - 1]);
	}
}

static struct kunit_case process_vm_test_cases[] = {
	KUNIT_CASE(process_vm_test_read_write),
	KUNIT_CASE(process_vm_test_partial),
	KUNIT_CASE(process_vm_test_batch_boundary),
	KUNIT_CASE(process_vm_test_validation),
#ifdef CONFIG_RUST_PROCESS_VM_ACCESS_STATE
	KUNIT_CASE(process_vm_test_failure),
#endif
	KUNIT_CASE(process_vm_test_concurrent),
	{}
};

static struct kunit_suite process_vm_test_suite = {
	.name = "process_vm_access_state",
	.test_cases = process_vm_test_cases,
};

kunit_test_suite(process_vm_test_suite);

MODULE_DESCRIPTION("KUnit tests for native process memory access state");
MODULE_LICENSE("GPL");
