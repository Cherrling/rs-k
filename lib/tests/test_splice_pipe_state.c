// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/highmem.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/pipe_fs_i.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/splice.h>
#include <linux/splice-pipe-state-rust.h>

#define SPLICE_TEST_WORKERS 4
#define SPLICE_TEST_ROUNDS 32
#define SPLICE_TEST_TIMEOUT (5 * HZ)
#define SPLICE_TEST_FILE_SIZE (4 * PAGE_SIZE)

struct splice_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static struct pipe_inode_info *splice_test_pipe(void)
{
	struct pipe_inode_info *pipe = alloc_pipe_info();

	if (!pipe)
		return NULL;
	pipe->readers = 1;
	pipe->writers = 1;
	pipe->files = 2;
	return pipe;
}

static int splice_test_publish(struct pipe_inode_info *pipe, const void *data,
			       size_t len)
{
	struct pipe_buffer *buf;
	struct page *page;

	if (WARN_ON_ONCE(len > PAGE_SIZE))
		return -EINVAL;

	page = alloc_page(GFP_KERNEL);
	if (!page)
		return -ENOMEM;
	if (data)
		memcpy(page_address(page), data, len);

	buf = pipe_buf(pipe, pipe->head);
	*buf = (struct pipe_buffer){
		.page = page,
		.len = len,
		.ops = &default_pipe_buf_ops,
	};
	pipe->head++;
	return 0;
}

static struct file *splice_test_file(const char *name, const void *data,
				     size_t len)
{
	struct file *file;
	loff_t pos = 0;
	ssize_t ret;

	file = shmem_file_setup(name, SPLICE_TEST_FILE_SIZE, EMPTY_VMA_FLAGS);
	if (IS_ERR_OR_NULL(file))
		return file;
	if (data) {
		ret = kernel_write(file, data, len, &pos);
		if (ret != len) {
			fput(file);
			return ERR_PTR(ret < 0 ? ret : -EIO);
		}
	}
	file->f_pos = 0;
	return file;
}

static int splice_test_actor(struct pipe_inode_info *pipe,
			     struct pipe_buffer *buf, struct splice_desc *sd)
{
	return min_t(unsigned int, buf->len, sd->len);
}

static void splice_test_spd_release(struct splice_pipe_desc *spd,
				    unsigned int index)
{
	put_page(spd->pages[index]);
}

static void splice_test_add(struct kunit *test)
{
	struct pipe_inode_info *pipe;
	struct pipe_buffer buf = {};
	ssize_t ret;

	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);

	pipe->readers = 0;
	buf.page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buf.page);
	buf.len = 7;
	buf.ops = &default_pipe_buf_ops;
	ret = add_to_pipe(pipe, &buf);
	KUNIT_EXPECT_EQ(test, -EPIPE, ret);
	KUNIT_EXPECT_EQ(test, 0U, pipe->head);

	pipe->readers = 1;
	buf.page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buf.page);
	buf.len = 9;
	buf.ops = &default_pipe_buf_ops;
	ret = add_to_pipe(pipe, &buf);
	KUNIT_EXPECT_EQ(test, 9, ret);
	KUNIT_EXPECT_EQ(test, 1U, pipe->head);
	KUNIT_EXPECT_EQ(test, 0U, pipe->tail);
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(pipe));

	free_pipe_info(pipe);
}

static void splice_test_to_pipe(struct kunit *test)
{
	struct splice_pipe_desc spd = {
		.spd_release = splice_test_spd_release,
	};
	struct pipe_inode_info *pipe;
	unsigned int index;
	ssize_t ret;

	spd.pages = kunit_kcalloc(test, 3, sizeof(*spd.pages), GFP_KERNEL);
	spd.partial = kunit_kcalloc(test, 3, sizeof(*spd.partial), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, spd.pages);
	KUNIT_ASSERT_NOT_NULL(test, spd.partial);

	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	for (index = 0; index < 3; index++) {
		spd.pages[index] = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, spd.pages[index]);
		spd.partial[index].len = 5 + index;
	}
	spd.nr_pages = 3;
	spd.ops = &default_pipe_buf_ops;

	pipe->readers = 0;
	ret = splice_to_pipe(pipe, &spd);
	KUNIT_EXPECT_EQ(test, -EPIPE, ret);
	KUNIT_EXPECT_EQ(test, 0U, pipe->head);

	for (index = 0; index < 3; index++) {
		spd.pages[index] = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, spd.pages[index]);
		spd.partial[index].len = 5 + index;
	}
	spd.nr_pages = 3;
	pipe->readers = 1;
	pipe->max_usage = 1;
	ret = splice_to_pipe(pipe, &spd);
	KUNIT_EXPECT_EQ(test, 5, ret);
	KUNIT_EXPECT_EQ(test, 1U, pipe->head);
	KUNIT_EXPECT_EQ(test, 2, spd.nr_pages);

	free_pipe_info(pipe);
}

static void splice_test_actor_progress(struct kunit *test)
{
	struct splice_desc sd = {
		.total_len = 8,
	};
	struct pipe_inode_info *pipe;
	ssize_t ret;

	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	KUNIT_ASSERT_EQ(test, 0, splice_test_publish(pipe, "abcd", 4));
	KUNIT_ASSERT_EQ(test, 0, splice_test_publish(pipe, "efgh", 4));

	ret = __splice_from_pipe(pipe, &sd, splice_test_actor);
	KUNIT_EXPECT_EQ(test, 8, ret);
	KUNIT_EXPECT_EQ(test, 8U, sd.num_spliced);
	KUNIT_EXPECT_EQ(test, 0U, sd.total_len);
	KUNIT_EXPECT_TRUE(test, pipe_is_empty(pipe));

	free_pipe_info(pipe);
}

static void splice_test_copy_read(struct kunit *test)
{
	static const char data[] = "splice";
	struct pipe_inode_info *pipe;
	struct file *file;
	struct pipe_buffer *buf;
	loff_t pos = 0;
	char *page;
	ssize_t ret;

	file = splice_test_file("[splice-copy-read]", data, sizeof(data) - 1);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);

	pipe_lock(pipe);
	ret = vfs_splice_read(file, &pos, pipe, sizeof(data) - 1, 0);
	pipe_unlock(pipe);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, pos);
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(pipe));

	buf = pipe_buf(pipe, pipe->tail);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, buf->len);
	page = kmap_local_page(buf->page);
	KUNIT_EXPECT_MEMEQ(test, data, page, sizeof(data) - 1);
	kunmap_local(page);

	fput(file);
	free_pipe_info(pipe);
}

static void splice_test_iter_write(struct kunit *test)
{
	static const char data[] = "vectored";
	struct pipe_inode_info *pipe;
	struct file *file;
	loff_t pos = 0;
	char output[sizeof(data)] = {};
	ssize_t ret;

	file = splice_test_file("[splice-iter-write]", NULL, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	KUNIT_ASSERT_EQ(test, 0,
			splice_test_publish(pipe, data, sizeof(data) - 1));

	ret = iter_file_splice_write(pipe, file, &pos, sizeof(data) - 1, 0);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, pos);
	KUNIT_EXPECT_TRUE(test, pipe_is_empty(pipe));

	pos = 0;
	ret = kernel_read(file, output, sizeof(data) - 1, &pos);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, data, output, sizeof(data) - 1);

	fput(file);
	free_pipe_info(pipe);
}

static void splice_test_direct(struct kunit *test)
{
	static const char data[] = "direct splice";
	struct file *input;
	struct file *output;
	loff_t input_pos = 0;
	loff_t output_pos = 0;
	loff_t verify_pos = 0;
	char result[sizeof(data)] = {};
	ssize_t ret;

	input = splice_test_file("[splice-direct-input]", data,
				 sizeof(data) - 1);
	KUNIT_ASSERT_FALSE(test, IS_ERR(input));
	output = splice_test_file("[splice-direct-output]", NULL, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(output));

	ret = do_splice_direct(input, &input_pos, output, &output_pos,
			       sizeof(data) - 1, 0);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, input_pos);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, output_pos);

	ret = kernel_read(output, result, sizeof(data) - 1, &verify_pos);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, data, result, sizeof(data) - 1);

	fput(output);
	fput(input);
}

static void splice_test_file_range(struct kunit *test)
{
	static const char data[] = "copy range";
	struct file *input;
	struct file *output;
	loff_t input_pos = 0;
	loff_t output_pos = 0;
	loff_t verify_pos = 0;
	char result[sizeof(data)] = {};
	ssize_t ret;

	input = splice_test_file("[splice-range-input]", data,
				 sizeof(data) - 1);
	KUNIT_ASSERT_FALSE(test, IS_ERR(input));
	output = splice_test_file("[splice-range-output]", NULL, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(output));

	file_start_write(output);
	ret = splice_file_range(input, &input_pos, output, &output_pos,
				sizeof(data) - 1);
	file_end_write(output);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, output_pos);

	ret = kernel_read(output, result, sizeof(data) - 1, &verify_pos);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_MEMEQ(test, data, result, sizeof(data) - 1);

	fput(output);
	fput(input);
}

static void splice_test_route_and_tee(struct kunit *test)
{
	static const char data[] = "pipe route";
	struct file *input;
	struct file *first[2];
	struct file *second[2];
	struct pipe_inode_info *ipipe;
	struct pipe_inode_info *opipe;
	ssize_t ret;

	input = splice_test_file("[splice-route-input]", data,
				 sizeof(data) - 1);
	KUNIT_ASSERT_FALSE(test, IS_ERR(input));
	KUNIT_ASSERT_EQ(test, 0, create_pipe_files(first, O_CLOEXEC));
	KUNIT_ASSERT_EQ(test, 0, create_pipe_files(second, O_CLOEXEC));
	ipipe = get_pipe_info(first[1], true);
	opipe = get_pipe_info(second[1], true);
	KUNIT_ASSERT_NOT_NULL(test, ipipe);
	KUNIT_ASSERT_NOT_NULL(test, opipe);

	ret = do_splice(input, NULL, first[1], NULL, sizeof(data) - 1, 0);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(ipipe));

	ret = do_tee(first[0], second[1], sizeof(data) - 1, 0);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(ipipe));
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(opipe));

	fput(second[1]);
	fput(second[0]);
	fput(first[1]);
	fput(first[0]);
	fput(input);
}

static int splice_test_worker(void *data)
{
	static const char payload[] = "worker splice";
	struct splice_test_worker *worker = data;
	unsigned int round;

	for (round = 0; round < SPLICE_TEST_ROUNDS; round++) {
		struct file *input;
		struct file *output;
		loff_t input_pos = 0;
		loff_t output_pos = 0;
		ssize_t ret;

		input = splice_test_file("[splice-worker-input]", payload,
					 sizeof(payload) - 1);
		if (IS_ERR_OR_NULL(input)) {
			atomic_inc(&worker->errors);
			break;
		}
		output = splice_test_file("[splice-worker-output]", NULL, 0);
		if (IS_ERR_OR_NULL(output)) {
			fput(input);
			atomic_inc(&worker->errors);
			break;
		}
		ret = do_splice_direct(input, &input_pos, output, &output_pos,
				       sizeof(payload) - 1, 0);
		if (ret != sizeof(payload) - 1 ||
		    input_pos != sizeof(payload) - 1 ||
		    output_pos != sizeof(payload) - 1)
			atomic_inc(&worker->errors);
		fput(output);
		fput(input);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void splice_test_concurrent(struct kunit *test)
{
	struct splice_test_worker workers[SPLICE_TEST_WORKERS];
	struct task_struct *tasks[SPLICE_TEST_WORKERS];
	bool timed_out = false;
	unsigned int index;

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < SPLICE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		tasks[index] = kthread_run(splice_test_worker, &workers[index],
					   "splice-pipe-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < SPLICE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 SPLICE_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < SPLICE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_SPLICE_PIPE_STATE
static void splice_test_native_controls(struct kunit *test)
{
	static const char data[] = "failure";
	struct pipe_inode_info *pipe;
	struct file *file;
	loff_t pos = 0;
	unsigned int stage;
	int result;

	for (stage = 0; stage < RUST_SPLICE_TEST_STAGE_COUNT; stage++) {
		rust_splice_pipe_test_reset();
		rust_splice_pipe_test_fail_next(stage);
		result = rust_splice_pipe_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U,
				    rust_splice_pipe_test_failure_count(),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_splice_pipe_test_count(stage), 0,
				    "stage %u", stage);
	}

	file = splice_test_file("[splice-failure-input]", data,
				sizeof(data) - 1);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	pipe = splice_test_pipe();
	KUNIT_ASSERT_NOT_NULL(test, pipe);
	rust_splice_pipe_test_reset();
	rust_splice_pipe_test_fail_next(RUST_SPLICE_TEST_COPY_ALLOC);
	pipe_lock(pipe);
	result = copy_splice_read(file, &pos, pipe, sizeof(data) - 1, 0);
	pipe_unlock(pipe);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 1U, rust_splice_pipe_test_failure_count());

	pos = 0;
	pipe_lock(pipe);
	result = copy_splice_read(file, &pos, pipe, sizeof(data) - 1, 0);
	pipe_unlock(pipe);
	KUNIT_EXPECT_EQ(test, sizeof(data) - 1, result);
	KUNIT_EXPECT_EQ(test, 1U, pipe_buf_usage(pipe));

	fput(file);
	free_pipe_info(pipe);
}
#endif

static struct kunit_case splice_test_cases[] = {
	KUNIT_CASE(splice_test_add),
	KUNIT_CASE(splice_test_to_pipe),
	KUNIT_CASE(splice_test_actor_progress),
	KUNIT_CASE(splice_test_copy_read),
	KUNIT_CASE(splice_test_iter_write),
	KUNIT_CASE(splice_test_direct),
	KUNIT_CASE(splice_test_file_range),
	KUNIT_CASE(splice_test_route_and_tee),
	KUNIT_CASE(splice_test_concurrent),
#ifdef CONFIG_RUST_SPLICE_PIPE_STATE
	KUNIT_CASE(splice_test_native_controls),
#endif
	{}
};

static struct kunit_suite splice_test_suite = {
	.name = "splice_pipe_state",
	.test_cases = splice_test_cases,
};

kunit_test_suite(splice_test_suite);
