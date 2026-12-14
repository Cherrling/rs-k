// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/err.h>
#include <linux/io_uring_types.h>
#include <linux/io-uring-request-state-rust.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/string.h>

#define IO_URING_REQUEST_TEST_WORKERS 4
#define IO_URING_REQUEST_TEST_ITERATIONS 128
#define IO_URING_REQUEST_TEST_TIMEOUT (5 * HZ)

static atomic_t workers_done;
static atomic_t workers_errors;
static struct completion workers_complete;

static void io_uring_request_test_init(struct io_kiocb *req, int count)
{
	memset(req, 0, sizeof(*req));
	atomic_set(&req->refs, count);
	req->flags = REQ_F_REFCOUNT;
}

static void io_uring_request_test_unmarked(struct kunit *test)
{
	struct io_kiocb req = {};

	atomic_set(&req.refs, 7);
	KUNIT_EXPECT_TRUE(test, io_req_ref_put_and_test(&req));
	KUNIT_EXPECT_EQ(test, 7, atomic_read(&req.refs));
	KUNIT_EXPECT_EQ(test, 0, req.flags & REQ_F_REFCOUNT);
}

static void io_uring_request_test_set_once(struct kunit *test)
{
	struct io_kiocb req = {};

	io_req_set_refcount(&req);
	KUNIT_EXPECT_TRUE(test, req.flags & REQ_F_REFCOUNT);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&req.refs));

	__io_req_set_refcount(&req, 9);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&req.refs));

	atomic_set(&req.refs, 3);
	__io_req_set_refcount(&req, 9);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&req.refs));
}

static void io_uring_request_test_acquire_release(struct kunit *test)
{
	struct io_kiocb req;

	io_uring_request_test_init(&req, 1);
	KUNIT_EXPECT_TRUE(test, io_req_ref_inc_not_zero(&req));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&req.refs));
	io_req_ref_get(&req);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&req.refs));
	io_req_ref_put(&req);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&req.refs));
	KUNIT_EXPECT_FALSE(test, io_req_ref_put_and_test_atomic(&req));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&req.refs));
	KUNIT_EXPECT_TRUE(test, io_req_ref_put_and_test(&req));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&req.refs));
}

static void io_uring_request_test_zero_acquisition(struct kunit *test)
{
	struct io_kiocb req;

	io_uring_request_test_init(&req, 0);
	KUNIT_EXPECT_FALSE(test, io_req_ref_inc_not_zero(&req));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&req.refs));

	atomic_set(&req.refs, 1);
	KUNIT_EXPECT_TRUE(test, io_req_ref_put_and_test_atomic(&req));
}

static int io_uring_request_ref_worker(void *data)
{
	struct io_kiocb *req = data;
	int iteration;

	for (iteration = 0; iteration < IO_URING_REQUEST_TEST_ITERATIONS;
	     iteration++) {
		io_req_ref_get(req);
		io_req_ref_put(req);
		if (io_req_ref_inc_not_zero(req) &&
		    io_req_ref_put_and_test_atomic(req))
			atomic_inc(&workers_errors);
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void io_uring_request_test_stop_workers(struct task_struct **tasks)
{
	int index;

	for (index = 0; index < IO_URING_REQUEST_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(tasks[index]))
			kthread_stop(tasks[index]);
	}
}

static void io_uring_request_test_concurrent(struct kunit *test)
{
	struct io_kiocb req;
	struct task_struct *tasks[IO_URING_REQUEST_TEST_WORKERS] = {};
	struct completion *done = &workers_complete;
	const unsigned long timeout = IO_URING_REQUEST_TEST_TIMEOUT;
	unsigned long completed;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	io_uring_request_test_init(&req, 1);
	atomic_set(&workers_done, 0);
	atomic_set(&workers_errors, 0);
	init_completion(&workers_complete);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(io_uring_request_ref_worker, &req,
					   "io-uring-ref-%d", index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			tasks[index] = NULL;
			goto out_stop;
		}
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		completed = wait_for_completion_timeout(done, timeout);
		if (!completed) {
			KUNIT_FAIL(test, "worker completion timed out");
			goto out_stop;
		}
	}

	KUNIT_EXPECT_EQ(test, IO_URING_REQUEST_TEST_WORKERS,
			atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers_errors));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&req.refs));
	KUNIT_EXPECT_TRUE(test, io_req_ref_put_and_test(&req));

out_stop:
	io_uring_request_test_stop_workers(tasks);
}

static void io_uring_request_test_stages(struct kunit *test)
{
	struct io_kiocb req;
	u32 stage;
	u32 stage_count = RUST_IO_URING_REQUEST_TEST_STAGE_COUNT;

	io_uring_request_test_init(&req, 2);
	rust_io_uring_request_test_reset();
	io_req_ref_inc_not_zero(&req);
	io_req_ref_put_and_test_atomic(&req);
	io_req_ref_put_and_test(&req);
	io_req_ref_get(&req);
	io_req_ref_put(&req);
	__io_req_set_refcount(&req, 2);
	io_req_set_refcount(&req);

	for (stage = 0; stage < stage_count; stage++) {
		KUNIT_EXPECT_EQ(test, 1,
				rust_io_uring_request_test_count(stage));
		KUNIT_EXPECT_TRUE(test,
				  rust_io_uring_request_test_stage(stage));
	}
	KUNIT_EXPECT_EQ(test, 0, rust_io_uring_request_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_io_uring_request_test_stage(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_io_uring_request_test_stage(stage_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&req.refs));
	KUNIT_EXPECT_TRUE(test, io_req_ref_put_and_test(&req));
}

static struct kunit_case io_uring_request_state_test_cases[] = {
	KUNIT_CASE(io_uring_request_test_unmarked),
	KUNIT_CASE(io_uring_request_test_set_once),
	KUNIT_CASE(io_uring_request_test_acquire_release),
	KUNIT_CASE(io_uring_request_test_zero_acquisition),
	KUNIT_CASE(io_uring_request_test_stages),
	KUNIT_CASE(io_uring_request_test_concurrent),
	{}
};

static struct kunit_suite io_uring_request_state_test_suite = {
	.name = "io-uring-request-state",
	.test_cases = io_uring_request_state_test_cases,
};

kunit_test_suite(io_uring_request_state_test_suite);
