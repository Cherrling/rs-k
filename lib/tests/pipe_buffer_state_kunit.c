// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/err.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/pipe_fs_i.h>
#include <linux/pipe-buffer-state-rust.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/uio.h>

extern const struct file_operations pipefifo_fops;

#define PIPE_BUFFER_TEST_WORKERS 4
#define PIPE_BUFFER_TEST_ROUNDS 32
#define PIPE_BUFFER_TEST_WORKER_BYTES 64
#define PIPE_BUFFER_TEST_TIMEOUT (5 * HZ)
#define PIPE_BUFFER_TEST_INPUT_LEN 15
#define PIPE_BUFFER_TEST_OUTPUT_LEN 16

typedef ssize_t (*pipe_buffer_io_fn)(struct kiocb *, struct iov_iter *);

static noinline struct pipe_inode_info *pipe_buffer_test_pipe(void)
{
	struct pipe_inode_info *pipe = alloc_pipe_info();

	if (!pipe)
		return NULL;
	pipe->readers = 1;
	pipe->writers = 1;
	pipe->files = 2;
	return pipe;
}

static noinline ssize_t pipe_buffer_test_call(pipe_buffer_io_fn fn,
					      struct pipe_inode_info *pipe,
					      struct file *file, void *buffer,
					      size_t length, bool read)
{
	struct kvec iov = {
		.iov_base = buffer,
		.iov_len = length,
	};
	struct iov_iter iter;
	struct kiocb kiocb = {};
	unsigned int direction = read ? ITER_DEST : ITER_SOURCE;

	file->private_data = pipe;
	kiocb.ki_filp = file;
	iov_iter_kvec(&iter, direction, &iov, 1, length);
	return fn(&kiocb, &iter);
}

static noinline ssize_t
pipe_buffer_test_anon_write(struct pipe_inode_info *pipe, struct file *file,
			    const void *data, size_t length)
{
	return pipe_buffer_test_call(anon_pipe_write, pipe, file, (void *)data,
				     length, false);
}

static noinline ssize_t pipe_buffer_test_anon_read(struct pipe_inode_info *pipe,
						   struct file *file,
						   void *data, size_t length)
{
	return pipe_buffer_test_call(anon_pipe_read, pipe, file, data, length,
				     true);
}

static void pipe_buffer_test_alloc_fcntl(struct kunit *test)
{
	struct pipe_inode_info *pipe;
	struct file file = {};
	unsigned int original_size;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	file.private_data = pipe;
	file.f_op = &pipefifo_fops;

	KUNIT_EXPECT_EQ(test, 1U, pipe->r_counter);
	KUNIT_EXPECT_EQ(test, 1U, pipe->w_counter);
	KUNIT_EXPECT_EQ(test, pipe->ring_size, pipe->max_usage);
	KUNIT_EXPECT_EQ(test, pipe->ring_size, pipe->nr_accounted);
	KUNIT_EXPECT_TRUE(test, is_power_of_2(pipe->ring_size));
	KUNIT_EXPECT_NOT_NULL(test, pipe->bufs);
	KUNIT_EXPECT_NOT_NULL(test, pipe->user);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&pipe->mutex));

	KUNIT_EXPECT_PTR_EQ(test, pipe, get_pipe_info(&file, false));
	KUNIT_EXPECT_PTR_EQ(test, pipe, get_pipe_info(&file, true));
	file.f_op = NULL;
	KUNIT_EXPECT_NULL(test, get_pipe_info(&file, false));
	file.f_op = &pipefifo_fops;

	original_size = pipe_fcntl(&file, F_GETPIPE_SZ, 0);
	KUNIT_EXPECT_EQ(test, pipe->max_usage * PAGE_SIZE, original_size);
	KUNIT_EXPECT_EQ(test, 8U * PAGE_SIZE,
			pipe_fcntl(&file, F_SETPIPE_SZ, 8U * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 8U, pipe->ring_size);
	KUNIT_EXPECT_EQ(test, 8U, pipe->max_usage);
	KUNIT_EXPECT_EQ(test, 8U, pipe->nr_accounted);
	KUNIT_EXPECT_EQ(test, -EINVAL, pipe_fcntl(&file, 0xdead, 0));

	KUNIT_EXPECT_EQ(test, PAGE_SIZE, round_pipe_size(0));
	KUNIT_EXPECT_EQ(test, 4U * PAGE_SIZE, round_pipe_size(3U * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 0U, round_pipe_size((1U << 31) + 1));

	file.private_data = NULL;
	free_pipe_info(pipe);
}

static void pipe_buffer_test_merge_read(struct kunit *test)
{
	static const char first[] = "hello ";
	static const char second[] = "world";
	char output[16] = {};
	struct pipe_inode_info *pipe;
	struct pipe_buffer *buf;
	struct file file = {};
	ssize_t ret;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);

	ret = pipe_buffer_test_anon_write(pipe, &file, first,
					  sizeof(first) - 1);
	KUNIT_EXPECT_EQ(test, sizeof(first) - 1, ret);
	ret = pipe_buffer_test_anon_write(pipe, &file, second,
					  sizeof(second) - 1);
	KUNIT_EXPECT_EQ(test, sizeof(second) - 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, pipe->head);
	KUNIT_EXPECT_EQ(test, 0U, pipe->tail);

	buf = pipe_buf(pipe, pipe->tail);
	KUNIT_EXPECT_EQ(test, sizeof(first) + sizeof(second) - 2, buf->len);
	KUNIT_EXPECT_EQ(test, PIPE_BUF_FLAG_CAN_MERGE, buf->flags);

	ret = pipe_buffer_test_anon_read(pipe, &file, output,
					 sizeof(first) + sizeof(second) - 2);
	KUNIT_EXPECT_EQ(test, sizeof(first) + sizeof(second) - 2, ret);
	KUNIT_EXPECT_MEMEQ(test, "hello world", output,
			   sizeof(first) + sizeof(second) - 2);
	KUNIT_EXPECT_TRUE(test, pipe_is_empty(pipe));
	KUNIT_EXPECT_EQ(test, 0U, pipe->head - pipe->tail);

	file.private_data = NULL;
	free_pipe_info(pipe);
}

static void pipe_buffer_test_packet_read(struct kunit *test)
{
	static const char first[] = "ab";
	static const char second[] = "cd";
	char output[8] = {};
	struct pipe_inode_info *pipe;
	struct file file = {};
	ssize_t ret;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	file.f_flags = O_DIRECT;

	ret = pipe_buffer_test_anon_write(pipe, &file, first,
					  sizeof(first) - 1);
	KUNIT_EXPECT_EQ(test, sizeof(first) - 1, ret);
	ret = pipe_buffer_test_anon_write(pipe, &file, second,
					  sizeof(second) - 1);
	KUNIT_EXPECT_EQ(test, sizeof(second) - 1, ret);
	KUNIT_EXPECT_EQ(test, 2U, pipe->head);
	KUNIT_EXPECT_EQ(test, PIPE_BUF_FLAG_PACKET, pipe_buf(pipe, 0)->flags);
	KUNIT_EXPECT_EQ(test, PIPE_BUF_FLAG_PACKET, pipe_buf(pipe, 1)->flags);
	KUNIT_EXPECT_EQ(test, sizeof(first) - 1, pipe_buf(pipe, 0)->len);
	KUNIT_EXPECT_EQ(test, sizeof(second) - 1, pipe_buf(pipe, 1)->len);

	ret = pipe_buffer_test_anon_read(pipe, &file, output, sizeof(output));
	KUNIT_EXPECT_EQ(test, sizeof(first) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, first, output, sizeof(first) - 1);
	KUNIT_EXPECT_EQ(test, 2U, pipe->head);
	KUNIT_EXPECT_EQ(test, 1U, pipe->tail);

	memset(output, 0, sizeof(output));
	ret = pipe_buffer_test_anon_read(pipe, &file, output, sizeof(output));
	KUNIT_EXPECT_EQ(test, sizeof(second) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, second, output, sizeof(second) - 1);
	KUNIT_EXPECT_EQ(test, 2U, pipe->tail);

	file.private_data = NULL;
	free_pipe_info(pipe);
}

static void pipe_buffer_test_resize_ring(struct kunit *test)
{
	struct pipe_inode_info *pipe;
	struct file file = {};
	char *input;
	char *output;
	size_t length = PAGE_SIZE + 16;
	unsigned int index;
	ssize_t ret;

	input = kunit_kmalloc(test, length, GFP_KERNEL);
	output = kunit_kzalloc(test, length, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, input);
	KUNIT_ASSERT_NOT_NULL(test, output);
	for (index = 0; index < length; index++)
		input[index] = index;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	ret = pipe_buffer_test_anon_write(pipe, &file, input, length);
	KUNIT_ASSERT_EQ(test, length, ret);
	KUNIT_EXPECT_EQ(test, 2U, pipe->head);

	pipe_lock(pipe);
	ret = pipe_resize_ring(pipe, 4);
	pipe_unlock(pipe);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 4U, pipe->ring_size);
	KUNIT_EXPECT_EQ(test, 2U, pipe->head);
	KUNIT_EXPECT_EQ(test, 0U, pipe->tail);

	pipe_lock(pipe);
	ret = pipe_resize_ring(pipe, 1);
	pipe_unlock(pipe);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_EQ(test, 4U, pipe->ring_size);
	KUNIT_EXPECT_EQ(test, 2U, pipe->head);
	KUNIT_EXPECT_EQ(test, 0U, pipe->tail);

	ret = pipe_buffer_test_anon_read(pipe, &file, output, length);
	KUNIT_EXPECT_EQ(test, length, ret);
	KUNIT_EXPECT_MEMEQ(test, input, output, length);

	file.private_data = NULL;
	free_pipe_info(pipe);
}

static void pipe_buffer_test_generic_ops(struct kunit *test)
{
	struct pipe_buffer buf = {};
	struct pipe_inode_info *pipe;
	struct page *page;
	unsigned int before;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	buf.page = page;
	KUNIT_EXPECT_TRUE(test, generic_pipe_buf_get(pipe, &buf));
	KUNIT_EXPECT_EQ(test, 2, page_count(page));
	KUNIT_EXPECT_FALSE(test, generic_pipe_buf_try_steal(pipe, &buf));
	generic_pipe_buf_release(pipe, &buf);
	KUNIT_EXPECT_EQ(test, 1, page_count(page));
	generic_pipe_buf_release(pipe, &buf);

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	buf.page = page;
	KUNIT_EXPECT_TRUE(test, generic_pipe_buf_try_steal(pipe, &buf));
	KUNIT_EXPECT_TRUE(test, PageLocked(page));
	unlock_page(page);
	put_page(page);

	before = pipe->prealloc.count;
	page = alloc_page(GFP_KERNEL_ACCOUNT);
	KUNIT_ASSERT_NOT_NULL(test, page);
	buf.page = page;
	anon_pipe_buf_release(pipe, &buf);
	KUNIT_EXPECT_EQ(test, before + 1, pipe->prealloc.count);

	page = alloc_page(GFP_KERNEL_ACCOUNT);
	KUNIT_ASSERT_NOT_NULL(test, page);
	buf.page = page;
	KUNIT_EXPECT_TRUE(test, anon_pipe_buf_try_steal(pipe, &buf));
	KUNIT_EXPECT_TRUE(test, PageLocked(page));
	unlock_page(page);
	put_page(page);

	free_pipe_info(pipe);
}

static void pipe_buffer_test_accounting(struct kunit *test)
{
	struct pipe_inode_info *pipe;
	struct user_struct *user;
	unsigned long before;
	unsigned long old;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	user = pipe->user;
	KUNIT_ASSERT_NOT_NULL(test, user);

	old = pipe->nr_accounted;
	before = atomic_long_read(&user->pipe_bufs);
	KUNIT_EXPECT_EQ(test, before + 2,
			account_pipe_buffers(user, old, old + 2));
	KUNIT_EXPECT_EQ(test, before + 2, atomic_long_read(&user->pipe_bufs));
	KUNIT_EXPECT_EQ(test, before, account_pipe_buffers(user, old + 2, old));
	KUNIT_EXPECT_EQ(test, before, atomic_long_read(&user->pipe_bufs));

	KUNIT_EXPECT_FALSE(test, too_many_pipe_buffers_soft(0));
	KUNIT_EXPECT_TRUE(test, too_many_pipe_buffers_soft(ULONG_MAX));
	KUNIT_EXPECT_FALSE(test, too_many_pipe_buffers_hard(0));
	KUNIT_EXPECT_EQ(test,
			!capable(CAP_SYS_RESOURCE) && !capable(CAP_SYS_ADMIN),
			pipe_is_unprivileged_user());

	free_pipe_info(pipe);
}

static void pipe_buffer_test_fifo_wrappers(struct kunit *test)
{
	static const char input[] = "fifo buffer";
	char output[sizeof(input)] = {};
	struct pipe_inode_info *pipe;
	struct file *file;
	ssize_t ret;

	pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	file = shmem_file_setup("[pipe-buffer-fifo]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	file->private_data = pipe;

	ret = pipe_buffer_test_call(fifo_pipe_write, pipe, file, (void *)input,
				    sizeof(input) - 1, false);
	KUNIT_EXPECT_EQ(test, sizeof(input) - 1, ret);
	ret = pipe_buffer_test_call(fifo_pipe_read, pipe, file, output,
				    sizeof(output) - 1, true);
	KUNIT_EXPECT_EQ(test, sizeof(input) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, input, output, sizeof(input) - 1);

	file->private_data = NULL;
	fput(file);
	free_pipe_info(pipe);
}

struct pipe_buffer_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned char value;
};

struct pipe_buffer_test_concurrent {
	struct pipe_inode_info *pipe;
	struct pipe_buffer_test_worker workers[PIPE_BUFFER_TEST_WORKERS];
	struct task_struct *tasks[PIPE_BUFFER_TEST_WORKERS];
};

/*
 * Each worker owns only immutable shared context pointers. The per-worker
 * structure includes no backpointer so the context is passed separately.
 */
struct pipe_buffer_test_worker_args {
	struct pipe_buffer_test_worker *worker;
	struct pipe_buffer_test_concurrent *context;
};

static int pipe_buffer_test_worker(void *data)
{
	struct pipe_buffer_test_worker_args *args = data;
	struct pipe_buffer_test_worker *worker = args->worker;
	struct pipe_buffer_test_concurrent *context = args->context;
	struct file file = {
		.private_data = context->pipe,
	};
	unsigned char input[PIPE_BUFFER_TEST_WORKER_BYTES];
	unsigned int round;

	memset(input, worker->value, sizeof(input));
	for (round = 0; round < PIPE_BUFFER_TEST_ROUNDS; round++) {
		ssize_t ret;

		ret = pipe_buffer_test_call(anon_pipe_write, context->pipe,
					    &file, input, sizeof(input), false);
		if (ret != sizeof(input)) {
			atomic_inc(&worker->errors);
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void pipe_buffer_test_concurrent_writes(struct kunit *test)
{
	struct pipe_buffer_test_concurrent context = {};
	struct pipe_buffer_test_worker_args args[PIPE_BUFFER_TEST_WORKERS] = {};
	struct file file = {};
	unsigned char *output;
	size_t total = PIPE_BUFFER_TEST_WORKERS * PIPE_BUFFER_TEST_ROUNDS *
		       PIPE_BUFFER_TEST_WORKER_BYTES;
	unsigned int counts[PIPE_BUFFER_TEST_WORKERS] = {};
	unsigned int index;
	unsigned int byte;
	ssize_t ret;
	bool timed_out = false;

	output = kunit_kzalloc(test, total, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, output);
	context.pipe = pipe_buffer_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, context.pipe);
	file.private_data = context.pipe;

	for (index = 0; index < PIPE_BUFFER_TEST_WORKERS; index++) {
		init_completion(&context.workers[index].done);
		atomic_set(&context.workers[index].errors, 0);
		context.workers[index].value = 0x40 + index;
		args[index].worker = &context.workers[index];
		args[index].context = &context;
		context.tasks[index] =
			kthread_run(pipe_buffer_test_worker, &args[index],
				    "pipe-buffer-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(context.tasks[index]));
		get_task_struct(context.tasks[index]);
	}

	for (index = 0; index < PIPE_BUFFER_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&context.workers[index].done,
						 PIPE_BUFFER_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < PIPE_BUFFER_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop_put(context.tasks[index]));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&context.workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	ret = pipe_buffer_test_anon_read(context.pipe, &file, output, total);
	KUNIT_EXPECT_EQ(test, total, ret);
	for (index = 0; index < total; index++) {
		KUNIT_EXPECT_GE(test, output[index], 0x40);
		KUNIT_EXPECT_LT(test, output[index],
				0x40 + PIPE_BUFFER_TEST_WORKERS);
		if (output[index] >= 0x40 &&
		    output[index] < 0x40 + PIPE_BUFFER_TEST_WORKERS)
			counts[output[index] - 0x40]++;
	}
	for (byte = 0; byte < PIPE_BUFFER_TEST_WORKERS; byte++)
		KUNIT_EXPECT_EQ(test,
				PIPE_BUFFER_TEST_ROUNDS *
					PIPE_BUFFER_TEST_WORKER_BYTES,
				counts[byte]);

	file.private_data = NULL;
	free_pipe_info(context.pipe);
}

#ifdef CONFIG_RUST_PIPE_BUFFER_STATE

static void pipe_buffer_test_expect_count(struct kunit *test, u32 entry,
					  u32 entry_count, u32 progress_count,
					  u32 rollback_count,
					  u32 complete_count)
{
	static const u32 stages[] = {
		RUST_PIPE_BUFFER_TEST_STAGE_ENTRY,
		RUST_PIPE_BUFFER_TEST_STAGE_PROGRESS,
		RUST_PIPE_BUFFER_TEST_STAGE_ROLLBACK,
		RUST_PIPE_BUFFER_TEST_STAGE_COMPLETE,
	};
	const u32 expected[] = {
		entry_count,
		progress_count,
		rollback_count,
		complete_count,
	};
	u32 count;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		count = rust_pipe_buffer_test_count(entry, stages[index]);
		KUNIT_EXPECT_EQ(test, expected[index], count);
	}
}

static void pipe_buffer_test_expect_trace_after(struct kunit *test, u32 code,
						u32 *cursor)
{
	u32 count = rust_pipe_buffer_test_trace_count();
	u32 index;

	for (index = *cursor; index < count; index++) {
		if (rust_pipe_buffer_test_trace_at(index) == code) {
			*cursor = index + 1;
			return;
		}
	}

	KUNIT_FAIL(test, "missing trace %u after index %u", code, *cursor);
}

static noinline void
pipe_buffer_test_rust_finish(struct kunit *test, u32 entry, bool inject,
			     u32 stage, struct pipe_inode_info *pipe,
			     struct pipe_buffer *buf, struct file *fifo_file,
			     struct page *page, bool pipe_freed)
{
	rust_pipe_buffer_test_capture(false);
	if (inject) {
		bool progressed;

		KUNIT_EXPECT_EQ(test, 1U,
				rust_pipe_buffer_test_failure_count());
		progressed = stage == RUST_PIPE_BUFFER_TEST_STAGE_PROGRESS;
		pipe_buffer_test_expect_count(test, entry, 1, progressed, 1, 0);
	} else {
		KUNIT_EXPECT_EQ(test, 0U,
				rust_pipe_buffer_test_failure_count());
		pipe_buffer_test_expect_count(test, entry, 1, 1, 0, 1);
	}

	switch (entry) {
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_TRY_STEAL:
		if (!inject) {
			KUNIT_EXPECT_TRUE(test, PageLocked(page));
			unlock_page(page);
		}
		put_page(page);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_GET:
		if (inject) {
			put_page(page);
		} else {
			put_page(page);
			put_page(page);
		}
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_RELEASE:
		if (inject)
			put_page(page);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL:
		if (!inject) {
			KUNIT_EXPECT_TRUE(test, PageLocked(page));
			unlock_page(page);
		}
		put_page(page);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE:
		if (inject)
			put_page(page);
		break;
	default:
		break;
	}

	if (fifo_file) {
		fifo_file->private_data = NULL;
		fput(fifo_file);
	}
	if (pipe && !pipe_freed)
		free_pipe_info(pipe);
}

static void pipe_buffer_test_rust_invoke(struct kunit *test, u32 entry,
					 bool inject, u32 stage)
{
	struct pipe_inode_info *pipe = NULL;
	struct pipe_buffer *buf;
	struct file *file;
	struct file *fifo_file = NULL;
	struct page *page = NULL;
	char *input;
	char *output;
	unsigned long old;
	unsigned long before;
	bool pipe_freed = false;
	ssize_t ret;
	int error;

	buf = kunit_kzalloc(test, sizeof(*buf), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buf);
	file = kunit_kzalloc(test, sizeof(*file), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, file);
	input = kunit_kzalloc(test, PIPE_BUFFER_TEST_OUTPUT_LEN, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, input);
	output = kunit_kzalloc(test, PIPE_BUFFER_TEST_OUTPUT_LEN, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, output);
	memcpy(input, "failure", sizeof("failure"));

	switch (entry) {
	case RUST_PIPE_BUFFER_TEST_ENTRY_ACCOUNT:
	case RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC:
	case RUST_PIPE_BUFFER_TEST_ENTRY_FREE:
	case RUST_PIPE_BUFFER_TEST_ENTRY_RESIZE:
	case RUST_PIPE_BUFFER_TEST_ENTRY_GET_INFO:
	case RUST_PIPE_BUFFER_TEST_ENTRY_FCNTL:
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_READ:
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_WRITE:
		if (entry != RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC) {
			pipe = pipe_buffer_test_pipe();
			KUNIT_ASSERT_NOT_NULL(test, pipe);
		}
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL:
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE:
		pipe = pipe_buffer_test_pipe();
		KUNIT_ASSERT_NOT_NULL(test, pipe);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_READ:
	case RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_WRITE:
		pipe = pipe_buffer_test_pipe();
		KUNIT_ASSERT_NOT_NULL(test, pipe);
		fifo_file = shmem_file_setup("[pipe-buffer-call]", PAGE_SIZE,
					     EMPTY_VMA_FLAGS);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(fifo_file));
		fifo_file->private_data = pipe;
		break;
	default:
		break;
	}

	switch (entry) {
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_TRY_STEAL:
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_GET:
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_RELEASE:
		page = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, page);
		buf->page = page;
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL:
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE:
		page = alloc_page(GFP_KERNEL_ACCOUNT);
		KUNIT_ASSERT_NOT_NULL(test, page);
		buf->page = page;
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GET_INFO:
	case RUST_PIPE_BUFFER_TEST_ENTRY_FCNTL:
		file->private_data = pipe;
		file->f_op = &pipefifo_fops;
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_READ:
		ret = pipe_buffer_test_anon_write(pipe, file, input,
						  PIPE_BUFFER_TEST_INPUT_LEN);
		KUNIT_ASSERT_EQ(test, PIPE_BUFFER_TEST_INPUT_LEN, ret);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_READ:
		file->private_data = pipe;
		ret = pipe_buffer_test_anon_write(pipe, file, input,
						  PIPE_BUFFER_TEST_INPUT_LEN);
		KUNIT_ASSERT_EQ(test, PIPE_BUFFER_TEST_INPUT_LEN, ret);
		break;
	default:
		break;
	}

	rust_pipe_buffer_test_reset();
	if (inject)
		rust_pipe_buffer_test_fail_next(entry, stage);
	rust_pipe_buffer_test_capture(true);

	switch (entry) {
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_TRY_STEAL:
		KUNIT_EXPECT_EQ(test, !inject,
				generic_pipe_buf_try_steal(pipe, buf));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_GET:
		KUNIT_EXPECT_EQ(test, !inject, generic_pipe_buf_get(pipe, buf));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_RELEASE:
		generic_pipe_buf_release(pipe, buf);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL:
		KUNIT_EXPECT_EQ(test, !inject,
				anon_pipe_buf_try_steal(pipe, buf));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE:
		anon_pipe_buf_release(pipe, buf);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ACCOUNT:
		old = pipe->nr_accounted;
		before = atomic_long_read(&pipe->user->pipe_bufs);
		KUNIT_EXPECT_EQ(test, inject ? 0UL : before + 1,
				account_pipe_buffers(pipe->user, old, old + 1));
		if (!inject)
			atomic_long_sub(1, &pipe->user->pipe_bufs);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_SOFT_LIMIT:
		KUNIT_EXPECT_FALSE(test, too_many_pipe_buffers_soft(0));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_HARD_LIMIT:
		KUNIT_EXPECT_FALSE(test, too_many_pipe_buffers_hard(0));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_UNPRIVILEGED:
		if (inject) {
			KUNIT_EXPECT_FALSE(test, pipe_is_unprivileged_user());
		} else {
			KUNIT_EXPECT_EQ(test,
					!capable(CAP_SYS_RESOURCE) &&
						!capable(CAP_SYS_ADMIN),
					pipe_is_unprivileged_user());
		}
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC:
		pipe = alloc_pipe_info();
		KUNIT_EXPECT_EQ(test, inject, !pipe);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FREE:
		free_pipe_info(pipe);
		pipe_freed = !inject;
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ROUND:
		KUNIT_EXPECT_EQ(test, inject ? 0U : PAGE_SIZE,
				round_pipe_size(PAGE_SIZE));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_RESIZE:
		error = pipe_resize_ring(pipe, 8);
		KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, error);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_GET_INFO:
		KUNIT_EXPECT_EQ(test, inject, !get_pipe_info(file, false));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FCNTL:
		KUNIT_EXPECT_EQ(test,
				inject ? -ENOMEM :
					 (ssize_t)(pipe->max_usage * PAGE_SIZE),
				pipe_fcntl(file, F_GETPIPE_SZ, 0));
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_READ:
		ret = pipe_buffer_test_anon_read(pipe, file, output,
						 PIPE_BUFFER_TEST_OUTPUT_LEN);
		KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 15, ret);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_ANON_WRITE:
		ret = pipe_buffer_test_anon_write(pipe, file, input,
						  PIPE_BUFFER_TEST_INPUT_LEN);
		KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 15, ret);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_READ:
		ret = pipe_buffer_test_call(fifo_pipe_read, pipe, fifo_file,
					    output, PIPE_BUFFER_TEST_OUTPUT_LEN,
					    true);
		KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 15, ret);
		break;
	case RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_WRITE:
		ret = pipe_buffer_test_call(fifo_pipe_write, pipe, fifo_file,
					    input, PIPE_BUFFER_TEST_INPUT_LEN,
					    false);
		KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 15, ret);
		break;
	}

	pipe_buffer_test_rust_finish(test, entry, inject, stage, pipe, buf,
				     fifo_file, page, pipe_freed);
}

static void pipe_buffer_test_native_entries(struct kunit *test)
{
	u32 entry;

	for (entry = 1; entry <= RUST_PIPE_BUFFER_TEST_ENTRY_COUNT; entry++)
		pipe_buffer_test_rust_invoke(test, entry, false, 0);
}

static void pipe_buffer_test_native_failures(struct kunit *test)
{
	u32 entry;
	u32 stage;

	for (entry = 1; entry <= RUST_PIPE_BUFFER_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_PIPE_BUFFER_TEST_STAGE_ENTRY;
		     stage <= RUST_PIPE_BUFFER_TEST_STAGE_PROGRESS; stage++)
			pipe_buffer_test_rust_invoke(test, entry, true, stage);
	}
}

static void pipe_buffer_test_native_order(struct kunit *test)
{
	static const u32 expected_trace[] = {
		RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_OBJECT,
		RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_BUFS,
		RUST_PIPE_BUFFER_TEST_TRACE_INIT_RD_WAIT,
		RUST_PIPE_BUFFER_TEST_TRACE_INIT_WR_WAIT,
		RUST_PIPE_BUFFER_TEST_TRACE_INIT_MUTEX,
		RUST_PIPE_BUFFER_TEST_TRACE_LOCK,
		RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_PAGE,
		RUST_PIPE_BUFFER_TEST_TRACE_COPY,
		RUST_PIPE_BUFFER_TEST_TRACE_PUBLISH,
		RUST_PIPE_BUFFER_TEST_TRACE_TRIM,
		RUST_PIPE_BUFFER_TEST_TRACE_UNLOCK,
		RUST_PIPE_BUFFER_TEST_TRACE_WAKE_READER,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_ALLOC,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_LOCK,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_COPY,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_PUBLISH,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_UNLOCK,
		RUST_PIPE_BUFFER_TEST_TRACE_RING_WAKE,
	};
	struct pipe_inode_info *pipe;
	struct file file = {};
	u32 entry;
	u32 cursor = 0;
	unsigned int index;
	ssize_t ret;

	rust_pipe_buffer_test_reset();
	rust_pipe_buffer_test_capture(true);

	pipe = alloc_pipe_info();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	pipe->readers = 1;
	pipe->writers = 1;
	pipe->files = 2;
	ret = pipe_buffer_test_anon_write(pipe, &file, "x", 1);
	KUNIT_ASSERT_EQ(test, 1, ret);
	pipe_lock(pipe);
	ret = pipe_resize_ring(pipe, 8);
	pipe_unlock(pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	rust_pipe_buffer_test_capture(false);

	for (index = 0; index < ARRAY_SIZE(expected_trace); index++)
		pipe_buffer_test_expect_trace_after(test, expected_trace[index],
						    &cursor);

	pipe_buffer_test_expect_count(test, RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC,
				      1, 1, 0, 1);
	entry = RUST_PIPE_BUFFER_TEST_ENTRY_ANON_WRITE;
	pipe_buffer_test_expect_count(test, entry, 1, 1, 0, 1);
	pipe_buffer_test_expect_count(test, RUST_PIPE_BUFFER_TEST_ENTRY_RESIZE,
				      1, 1, 0, 1);

	file.private_data = NULL;
	free_pipe_info(pipe);
}

#endif /* CONFIG_RUST_PIPE_BUFFER_STATE */

static struct kunit_case pipe_buffer_test_cases[] = {
	KUNIT_CASE(pipe_buffer_test_alloc_fcntl),
	KUNIT_CASE(pipe_buffer_test_merge_read),
	KUNIT_CASE(pipe_buffer_test_packet_read),
	KUNIT_CASE(pipe_buffer_test_resize_ring),
	KUNIT_CASE(pipe_buffer_test_generic_ops),
	KUNIT_CASE(pipe_buffer_test_accounting),
	KUNIT_CASE(pipe_buffer_test_fifo_wrappers),
	KUNIT_CASE(pipe_buffer_test_concurrent_writes),
#ifdef CONFIG_RUST_PIPE_BUFFER_STATE
	KUNIT_CASE(pipe_buffer_test_native_entries),
	KUNIT_CASE(pipe_buffer_test_native_failures),
	KUNIT_CASE(pipe_buffer_test_native_order),
#endif
	{}
};

static struct kunit_suite pipe_buffer_test_suite = {
	.name = "pipe_buffer_state",
	.test_cases = pipe_buffer_test_cases,
};

kunit_test_suite(pipe_buffer_test_suite);
