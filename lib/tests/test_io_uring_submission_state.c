// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/err.h>
#include <linux/io_uring.h>
#include <linux/io_uring_types.h>
#include <linux/io-uring-submission-state-rust.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/string.h>

#define IO_URING_SUBMISSION_TEST_WORKERS 4
#define IO_URING_SUBMISSION_TEST_ROUNDS 16
#define IO_URING_SUBMISSION_TEST_TIMEOUT (20 * HZ)

static atomic_t workers_done;
static atomic_t workers_errors;
static struct completion workers_complete;

static struct io_uring_sqe *
io_uring_submission_test_add_sqe(struct io_ring_ctx *ctx, u8 opcode, u8 flags,
				 u64 user_data)
{
	struct io_rings *rings = ctx->rings;
	unsigned int tail = READ_ONCE(rings->sq.tail);
	unsigned int index = tail & (ctx->sq_entries - 1);
	struct io_uring_sqe *sqe = &ctx->sq_sqes[index];

	memset(sqe, 0, sizeof(*sqe));
	sqe->opcode = opcode;
	sqe->flags = flags;
	sqe->user_data = user_data;
	if (!(ctx->flags & IORING_SETUP_NO_SQARRAY))
		ctx->sq_array[index] = index;
	WRITE_ONCE(rings->sq.tail, tail + 1);
	return sqe;
}

static void io_uring_submission_test_expect_cqe(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object, u64 user_data,
	s32 result)
{
	struct io_ring_ctx *ctx = object->ctx;
	struct io_uring_cqe *cqe;
	unsigned int tail = ctx->cached_cq_tail;
	unsigned int head = READ_ONCE(ctx->rings->cq.head);
	unsigned int index;

	if (!tail || head >= tail) {
		KUNIT_FAIL(test, "no unread completion is available");
		return;
	}
	index = head & (ctx->cq_entries - 1);
	cqe = &ctx->rings->cqes[index];
	KUNIT_EXPECT_EQ_MSG(test, user_data, cqe->user_data, NULL);
	KUNIT_EXPECT_EQ_MSG(test, result, cqe->res, "user_data=0x%llx",
			    user_data);
	KUNIT_EXPECT_EQ(test, tail, READ_ONCE(ctx->rings->cq.tail));
	WRITE_ONCE(ctx->rings->cq.head, head + 1);
}

static struct io_kiocb *io_uring_submission_test_alloc_request(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object)
{
	struct io_kiocb *req = io_uring_submission_state_test_alloc_req(object);

	if (!req) {
		KUNIT_FAIL(test, "failed to allocate request");
		return NULL;
	}
	memset(req, 0, sizeof(*req));
	req->ctx = object->ctx;
	return req;
}

static void io_uring_submission_test_batch(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_ring_ctx *ctx;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	ctx = object.ctx;
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x101);

	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x101, 0);
	KUNIT_EXPECT_EQ(test, 1U, ctx->cached_sq_head);
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_sq_selection(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_ring_ctx *ctx;
	const struct io_uring_sqe *sqe;
	unsigned int dropped;
	bool selected;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	ctx = object.ctx;
	ctx->sq_array[0] = ctx->sq_entries;
	dropped = READ_ONCE(ctx->rings->sq_dropped);

	selected = io_uring_submission_state_test_get_sqe(ctx, &sqe);
	KUNIT_EXPECT_FALSE(test, selected);
	KUNIT_EXPECT_EQ(test, 1U, ctx->cached_sq_head);
	KUNIT_EXPECT_EQ(test, dropped + 1, READ_ONCE(ctx->rings->sq_dropped));

	ctx->sq_array[1] = 1;
	selected = io_uring_submission_state_test_get_sqe(ctx, &sqe);
	KUNIT_EXPECT_TRUE(test, selected);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->sq_sqes[1], sqe);
	KUNIT_EXPECT_EQ(test, 2U, ctx->cached_sq_head);

	io_uring_submission_state_test_commit(ctx);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_mixed_sqes(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_ring_ctx *ctx;
	struct io_uring_sqe *sqe;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 16,
						    IORING_SETUP_SQE_MIXED);
	if (ret) {
		KUNIT_FAIL(test, "failed to create mixed-SQE ring: %d", ret);
		return;
	}
	ctx = object.ctx;
	sqe = io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP128, 0,
					       0x1281);
	sqe = io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0);
	KUNIT_EXPECT_NOT_NULL(test, sqe);

	ret = io_uring_submission_state_test_submit(&object, 2);
	KUNIT_EXPECT_EQ(test, 2, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x1281, 0);
	KUNIT_EXPECT_EQ(test, 2U, ctx->cached_sq_head);
	io_uring_submission_state_test_destroy(&object);

	ret = io_uring_submission_state_test_create(&object, 8,
						    IORING_SETUP_SQE128);
	if (ret) {
		KUNIT_FAIL(test, "failed to create 128b-SQE ring: %d", ret);
		return;
	}
	ctx = object.ctx;
	memset(&ctx->sq_sqes[0], 0, sizeof(ctx->sq_sqes[0]));
	ctx->sq_sqes[0].opcode = IORING_OP_NOP128;
	ctx->sq_sqes[0].user_data = 0x1282;
	ctx->sq_array[0] = 0;
	memset(&ctx->sq_sqes[2], 0, sizeof(ctx->sq_sqes[2]));
	ctx->sq_sqes[2].opcode = IORING_OP_NOP128;
	ctx->sq_sqes[2].user_data = 0x1283;
	ctx->sq_array[1] = 1;
	WRITE_ONCE(ctx->rings->sq.tail, 2);

	ret = io_uring_submission_state_test_submit(&object, 2);
	KUNIT_EXPECT_EQ(test, 2, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x1282, 0);
	io_uring_submission_test_expect_cqe(test, &object, 0x1283, 0);
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_restriction(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_ring_ctx *ctx;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	ctx = object.ctx;

	io_uring_submission_test_add_sqe(ctx, 255, 0, 0x201);
	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x201, -EINVAL);

	ctx->int_flags |= IO_RING_F_OP_RESTRICTED;
	set_bit(IORING_OP_NOP, ctx->restrictions.sqe_op);
	ctx->restrictions.sqe_flags_allowed = 0;
	ctx->restrictions.sqe_flags_required = 0;
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP,
					 IOSQE_CQE_SKIP_SUCCESS, 0x202);
	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x202, -EACCES);

	ctx->int_flags &= ~IO_RING_F_OP_RESTRICTED;
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x203);
	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x203, 0);
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_drain(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_kiocb *head, *req;
	struct io_uring_sqe sqe = {};
	unsigned int left = 1;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	head = io_uring_submission_test_alloc_request(test, &object);
	req = io_uring_submission_test_alloc_request(test, &object);
	if (!head || !req)
		goto out_recycle;

	object.ctx->submit_state.link.head = head;
	object.ctx->submit_state.link.last = head;
	sqe.opcode = IORING_OP_NOP;
	sqe.flags = IOSQE_IO_DRAIN;
	ret = io_uring_submission_state_test_init_req(&object, req, &sqe,
						      &left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, object.ctx->int_flags & IO_RING_F_DRAIN_ACTIVE);
	KUNIT_EXPECT_TRUE(test, object.ctx->int_flags & IO_RING_F_DRAIN_NEXT);
	KUNIT_EXPECT_TRUE(test,
			  head->flags & (REQ_F_IO_DRAIN | REQ_F_FORCE_ASYNC));
	KUNIT_EXPECT_TRUE(test, req->flags & REQ_F_FORCE_ASYNC);

	object.ctx->submit_state.link.head = NULL;
	object.ctx->submit_state.link.last = NULL;
	object.ctx->int_flags = 0;
	head->link = NULL;
	req->link = NULL;
	io_uring_submission_state_test_recycle_req(&object, head);
	io_uring_submission_state_test_recycle_req(&object, req);

	head = io_uring_submission_test_alloc_request(test, &object);
	if (!head)
		goto out;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.flags = IOSQE_CQE_SKIP_SUCCESS;
	ret = io_uring_submission_state_test_init_req(&object, head, &sqe,
						      &left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test,
			  object.ctx->int_flags & IO_RING_F_DRAIN_DISABLED);
	io_uring_submission_state_test_recycle_req(&object, head);

	head = io_uring_submission_test_alloc_request(test, &object);
	if (!head)
		goto out;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.flags = IOSQE_IO_DRAIN;
	ret = io_uring_submission_state_test_init_req(&object, head, &sqe,
						      &left);
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, ret);
	io_uring_submission_state_test_recycle_req(&object, head);
	object.ctx->int_flags = 0;

	head = io_uring_submission_test_alloc_request(test, &object);
	if (!head)
		goto out;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	ret = io_uring_submission_state_test_init_req(&object, head, &sqe,
						      &left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	io_uring_submission_state_test_recycle_req(&object, head);
	goto out;

out_recycle:
	if (head)
		io_uring_submission_state_test_recycle_req(&object, head);
	if (req)
		io_uring_submission_state_test_recycle_req(&object, req);
out:
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_links(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_kiocb *first, *second, *failed;
	struct io_uring_sqe *sqe;
	unsigned int left;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	first = io_uring_submission_test_alloc_request(test, &object);
	second = io_uring_submission_test_alloc_request(test, &object);
	if (!first || !second)
		goto out_recycle_links;

	sqe = io_uring_submission_test_add_sqe(object.ctx, IORING_OP_NOP,
					       IOSQE_IO_LINK, 0x301);
	left = 2;
	ret = io_uring_submission_state_test_submit_sqe(&object, first, sqe,
							&left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, first, object.ctx->submit_state.link.head);
	KUNIT_EXPECT_PTR_EQ(test, first, object.ctx->submit_state.link.last);

	sqe = io_uring_submission_test_add_sqe(object.ctx, IORING_OP_NOP,
					       IOSQE_IO_LINK, 0);
	left = 1;
	ret = io_uring_submission_state_test_submit_sqe(&object, second, sqe,
							&left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, second, first->link);
	KUNIT_EXPECT_PTR_EQ(test, second, object.ctx->submit_state.link.last);

	object.ctx->submit_state.link.head = NULL;
	object.ctx->submit_state.link.last = NULL;
	first->link = NULL;
	second->link = NULL;
	io_uring_submission_state_test_recycle_req(&object, first);
	io_uring_submission_state_test_recycle_req(&object, second);

	failed = io_uring_submission_test_alloc_request(test, &object);
	if (!failed)
		goto out;
	sqe = io_uring_submission_test_add_sqe(object.ctx, 255, 0, 0x302);
	left = 1;
	ret = io_uring_submission_state_test_submit_sqe(&object, failed, sqe,
							&left);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	io_uring_submission_state_test_flush(&object);
	io_uring_submission_test_expect_cqe(test, &object, 0x302, -EINVAL);
	goto out;

out_recycle_links:
	if (first)
		io_uring_submission_state_test_recycle_req(&object, first);
	if (second)
		io_uring_submission_state_test_recycle_req(&object, second);
out:
	io_uring_submission_state_test_destroy(&object);
}

static void io_uring_submission_test_partial_batch(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	struct io_ring_ctx *ctx;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8,
						    IORING_SETUP_NO_SQARRAY);
	if (ret) {
		KUNIT_FAIL(test, "failed to create direct-SQE ring: %d", ret);
		return;
	}
	ctx = object.ctx;
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x401);
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x402);

	ret = io_uring_submission_state_test_submit(&object, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx->rings->sq.head));

	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x401, 0);

	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, &object, 0x402, 0);

	ret = io_uring_submission_state_test_submit(&object, 1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	io_uring_submission_state_test_destroy(&object);
}

static int io_uring_submission_test_worker(void *data)
{
	struct io_uring_submission_state_test_object object;
	unsigned int round, index;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8,
						    IORING_SETUP_NO_SQARRAY);
	if (ret) {
		atomic_inc(&workers_errors);
		goto out;
	}

	for (round = 0; round < IO_URING_SUBMISSION_TEST_ROUNDS; round++) {
		struct io_uring_sqe *sqe;

		index = round & (object.ctx->sq_entries - 1);
		sqe = &object.ctx->sq_sqes[index];
		memset(sqe, 0, sizeof(*sqe));
		sqe->opcode = IORING_OP_NOP;
		sqe->user_data = 0x5000 + round;
		WRITE_ONCE(object.ctx->rings->sq.tail, round + 1);

		ret = io_uring_submission_state_test_submit(&object, 1);
		if (ret != 1 ||
		    READ_ONCE(object.ctx->rings->sq.head) != round + 1 ||
		    READ_ONCE(object.ctx->rings->cq.tail) != round + 1) {
			atomic_inc(&workers_errors);
			break;
		}
		WRITE_ONCE(object.ctx->rings->cq.head, round + 1);
	}

	io_uring_submission_state_test_destroy(&object);
out:
	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void io_uring_submission_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[IO_URING_SUBMISSION_TEST_WORKERS] = {};
	const unsigned long timeout = IO_URING_SUBMISSION_TEST_TIMEOUT;
	unsigned long completed;
	int index;

	if (num_online_cpus() < IO_URING_SUBMISSION_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	atomic_set(&workers_done, 0);
	atomic_set(&workers_errors, 0);
	init_completion(&workers_complete);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(io_uring_submission_test_worker,
					   NULL, "io-uring-submission-%d",
					   index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			tasks[index] = NULL;
			goto out_stop;
		}
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		completed =
			wait_for_completion_timeout(&workers_complete, timeout);
		if (!completed) {
			KUNIT_FAIL(test, "worker completion timed out");
			goto out_stop;
		}
	}
	KUNIT_EXPECT_EQ(test, IO_URING_SUBMISSION_TEST_WORKERS,
			atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers_errors));
out_stop:
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		if (!IS_ERR_OR_NULL(tasks[index]))
			kthread_stop(tasks[index]);
	}
}

#ifdef CONFIG_RUST_IO_URING_SUBMISSION_STATE

static void io_uring_submission_test_stage_controls(struct kunit *test)
{
	const u32 stage_count = IO_URING_SUBMISSION_STATE_TEST_STAGE_COUNT;
	u32 stage;

	rust_io_uring_submission_state_test_reset();
	for (stage = 0; stage < stage_count; stage++) {
		int ret;

		ret = rust_io_uring_submission_state_test_simulate_failure(
			stage);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_io_uring_submission_state_test_count(stage));
		rust_io_uring_submission_state_test_fail_next(stage);
		ret = rust_io_uring_submission_state_test_simulate_failure(
			stage);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(
			test, 2U,
			rust_io_uring_submission_state_test_count(stage));
		KUNIT_EXPECT_EQ(
			test, stage + 1,
			rust_io_uring_submission_state_test_failure_count());
	}
	KUNIT_EXPECT_EQ(test, stage_count,
			rust_io_uring_submission_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U,
			rust_io_uring_submission_state_test_count(U32_MAX));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rust_io_uring_submission_state_test_simulate_failure(
				stage_count));
}

static noinline void
io_uring_submission_test_expect_failure_count(struct kunit *test,
					      unsigned int *expected_failures)
{
	(*expected_failures)++;
	KUNIT_EXPECT_EQ(test, *expected_failures,
			rust_io_uring_submission_state_test_failure_count());
}

static noinline void
io_uring_submission_test_expect_failure(struct kunit *test,
					unsigned int *expected_failures,
					int result, int expected)
{
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, expected, result);
}

static noinline int io_uring_submission_test_prepare_req(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	struct io_kiocb **req, struct io_uring_sqe *sqe, u8 op, u8 flags,
	u64 user_data)
{
	unsigned int left = 1;
	int ret;

	memset(sqe, 0, sizeof(*sqe));
	sqe->opcode = op;
	sqe->flags = flags;
	sqe->user_data = user_data;
	*req = io_uring_submission_test_alloc_request(test, object);
	if (!*req)
		return -ENOMEM;
	ret = io_uring_submission_state_test_init_req(object, *req, sqe, &left);
	if (ret) {
		KUNIT_FAIL(test, "request init failed: %d", ret);
		io_uring_submission_state_test_recycle_req(object, *req);
		*req = NULL;
	}
	return ret;
}

static noinline bool io_uring_submission_test_copy_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_kiocb *req;
	int ret;

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	req->opcode = IORING_OP_NOP;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_REQ_COPY_ENTRY);
	ret = io_uring_submission_state_test_copy_sqe(req, IO_URING_F_INLINE);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 0U, req->flags);
	ret = io_uring_submission_state_test_copy_sqe(req, IO_URING_F_INLINE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, req->flags & REQ_F_SQE_COPIED);
	io_uring_submission_state_test_recycle_req(object, req);

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	req->opcode = IORING_OP_URING_CMD;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_REQ_COPY_CALLBACK);
	ret = io_uring_submission_state_test_copy_sqe(req, IO_URING_F_INLINE);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 0U, req->flags);
	req->opcode = IORING_OP_NOP;
	ret = io_uring_submission_state_test_copy_sqe(req, IO_URING_F_INLINE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, req->flags & REQ_F_SQE_COPIED);
	io_uring_submission_state_test_recycle_req(object, req);

	return true;
}

static noinline bool io_uring_submission_test_queue_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_uring_sqe sqe;
	struct io_kiocb *req;
	int ret;

	ret = io_uring_submission_test_prepare_req(test, object, &req, &sqe,
						   IORING_OP_NOP, 0, 0x1002);
	if (ret)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_QUEUE_ASYNC_ENTRY);
	io_uring_submission_state_test_queue_async(req, IO_URING_F_INLINE,
						   -EAGAIN);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1002, -ENOMEM);

	ret = io_uring_submission_test_prepare_req(test, object, &req, &sqe,
						   IORING_OP_NOP, 0, 0x1003);
	if (ret)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_QUEUE_SQE_ENTRY);
	io_uring_submission_state_test_queue_sqe(req, 0);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1003, -ENOMEM);

	ret = io_uring_submission_test_prepare_req(test, object, &req, &sqe,
						   IORING_OP_NOP, 0, 0x1004);
	if (ret)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_QUEUE_FALLBACK_ENTRY);
	io_uring_submission_state_test_queue_fallback(req);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1004, -ENOMEM);

	return true;
}

static noinline bool io_uring_submission_test_init_entry_and_drain_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	struct io_uring_sqe sqe = {};
	struct io_kiocb *head, *req;
	unsigned int left = 1;
	int ret;

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	sqe.opcode = IORING_OP_NOP;
	sqe.user_data = 0x1005;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_INIT_ENTRY);
	ret = io_uring_submission_state_test_init_req(object, req, &sqe, &left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_recycle_req(object, req);

	head = io_uring_submission_test_alloc_request(test, object);
	if (!head)
		return false;
	req = io_uring_submission_test_alloc_request(test, object);
	if (!req) {
		io_uring_submission_state_test_recycle_req(object, head);
		return false;
	}
	ctx->submit_state.link.head = head;
	ctx->submit_state.link.last = head;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.flags = IOSQE_IO_DRAIN;
	left = 1;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_INIT_DRAIN);
	ret = io_uring_submission_state_test_init_req(object, req, &sqe, &left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 0U,
			ctx->int_flags & (IO_RING_F_DRAIN_ACTIVE |
					  IO_RING_F_DRAIN_NEXT));
	KUNIT_EXPECT_EQ(test, 0U,
			head->flags & (REQ_F_IO_DRAIN | REQ_F_FORCE_ASYNC));
	ctx->submit_state.link.head = NULL;
	ctx->submit_state.link.last = NULL;
	io_uring_submission_state_test_recycle_req(object, head);
	io_uring_submission_state_test_recycle_req(object, req);

	head = io_uring_submission_test_alloc_request(test, object);
	if (!head)
		return false;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.flags = IOSQE_IO_DRAIN;
	left = 1;
	ret = io_uring_submission_state_test_init_req(object, head, &sqe,
						      &left);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, ctx->int_flags & IO_RING_F_DRAIN_ACTIVE);
	ctx->int_flags = 0;
	io_uring_submission_state_test_recycle_req(object, head);

	return true;
}

static noinline bool io_uring_submission_test_init_plug_creds_prep_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	struct io_uring_sqe sqe = {};
	struct io_kiocb *req;
	const struct cred *cred;
	void *xa_ret;
	unsigned int left = 1;
	int ret;

	ctx->submit_state.need_plug = true;
	ctx->submit_state.plug_started = false;
	ctx->submit_state.submit_nr = 4;
	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_READ;
	sqe.fd = -1;
	sqe.user_data = 0x1007;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_INIT_PLUG);
	ret = io_uring_submission_state_test_init_req(object, req, &sqe, &left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_FALSE(test, ctx->submit_state.plug_started);
	KUNIT_EXPECT_TRUE(test, ctx->submit_state.need_plug);
	io_uring_submission_state_test_recycle_req(object, req);
	ctx->submit_state.need_plug = false;

	cred = get_cred(current_cred());
	xa_ret = xa_store(&ctx->personalities, 1, (void *)cred, GFP_KERNEL);
	if (xa_is_err(xa_ret)) {
		put_cred(cred);
		KUNIT_FAIL(test, "failed to install test credential");
		return false;
	}
	req = io_uring_submission_test_alloc_request(test, object);
	if (!req) {
		xa_erase(&ctx->personalities, 1);
		put_cred(cred);
		return false;
	}
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.personality = 1;
	sqe.user_data = 0x1008;
	left = 1;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_INIT_CREDS);
	ret = io_uring_submission_state_test_init_req(object, req, &sqe, &left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_FALSE(test, req->flags & REQ_F_CREDS);
	KUNIT_EXPECT_NULL(test, req->creds);
	io_uring_submission_state_test_recycle_req(object, req);
	xa_erase(&ctx->personalities, 1);
	put_cred(cred);

	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.user_data = 0x1009;
	left = 1;
	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_INIT_PREP);
	ret = io_uring_submission_state_test_init_req(object, req, &sqe, &left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_recycle_req(object, req);

	return true;
}

static noinline bool io_uring_submission_test_submit_fail_init_sqe_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	struct io_uring_sqe sqe;
	struct io_kiocb *req;
	unsigned int left = 1, cq_tail;
	int ret;

	ret = io_uring_submission_test_prepare_req(test, object, &req, &sqe,
						   IORING_OP_NOP, 0, 0x1010);
	if (ret)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_FAIL_ENTRY);
	ret = io_uring_submission_state_test_fail_init(req, &sqe, -EINVAL);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1010, -ENOMEM);

	ret = io_uring_submission_test_prepare_req(test, object, &req, &sqe,
						   IORING_OP_NOP, 0, 0x1011);
	if (ret)
		return false;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_FAIL_MARKED);
	ret = io_uring_submission_state_test_fail_init(req, &sqe, -EINVAL);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1011, -EINVAL);

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.user_data = 0x1012;
	left = 1;
	cq_tail = ctx->cached_cq_tail;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_ENTRY);
	ret = io_uring_submission_state_test_submit_sqe(object, req, &sqe,
							&left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, cq_tail, ctx->cached_cq_tail);

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.user_data = 0x1013;
	left = 1;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_INITIALIZED);
	ret = io_uring_submission_state_test_submit_sqe(object, req, &sqe,
							&left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1013, -ENOMEM);

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	memset(&sqe, 0, sizeof(sqe));
	sqe.opcode = IORING_OP_NOP;
	sqe.user_data = 0x1014;
	left = 1;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_LINKED);
	ret = io_uring_submission_state_test_submit_sqe(object, req, &sqe,
							&left);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	io_uring_submission_state_test_flush(object);
	io_uring_submission_test_expect_cqe(test, object, 0x1014, -ENOMEM);

	return true;
}

static noinline bool io_uring_submission_test_state_control_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;

	ctx->submit_state.plug_started = true;
	ctx->submit_state.need_plug = false;
	ctx->submit_state.submit_nr = 7;
	ctx->submit_state.link.head = NULL;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_STATE_START_ENTRY);
	io_uring_submission_state_test_state_start(ctx, 4);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_TRUE(test, ctx->submit_state.plug_started);
	KUNIT_EXPECT_FALSE(test, ctx->submit_state.need_plug);
	KUNIT_EXPECT_EQ(test, 7, ctx->submit_state.submit_nr);
	io_uring_submission_state_test_state_start(ctx, 4);
	KUNIT_EXPECT_FALSE(test, ctx->submit_state.plug_started);
	KUNIT_EXPECT_TRUE(test, ctx->submit_state.need_plug);
	KUNIT_EXPECT_EQ(test, 4, ctx->submit_state.submit_nr);

	ctx->submit_state.cq_flush = true;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_STATE_END_ENTRY);
	io_uring_submission_state_test_state_end(ctx);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_TRUE(test, ctx->submit_state.cq_flush);
	io_uring_submission_state_test_state_end(ctx);
	KUNIT_EXPECT_FALSE(test, ctx->submit_state.cq_flush);

	return true;
}

static noinline bool io_uring_submission_test_get_sqe_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	const struct io_uring_sqe *selected;
	unsigned int dropped;
	int ret;

	ctx->cached_sq_head = 0;
	ctx->sq_array[0] = 0;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_GET_SQE_ENTRY);
	ret = io_uring_submission_state_test_get_sqe(ctx, &selected);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0U, ctx->cached_sq_head);
	ret = io_uring_submission_state_test_get_sqe(ctx, &selected);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->sq_sqes[0], selected);
	KUNIT_EXPECT_EQ(test, 1U, ctx->cached_sq_head);

	ctx->cached_sq_head = 0;
	ctx->sq_array[0] = ctx->sq_entries;
	dropped = READ_ONCE(ctx->rings->sq_dropped);
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_GET_SQE_INVALID);
	ret = io_uring_submission_state_test_get_sqe(ctx, &selected);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, ctx->cached_sq_head);
	KUNIT_EXPECT_EQ(test, dropped + 1, READ_ONCE(ctx->rings->sq_dropped));
	ctx->sq_array[1] = 1;
	ret = io_uring_submission_state_test_get_sqe(ctx, &selected);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_PTR_EQ(test, &ctx->sq_sqes[1], selected);
	KUNIT_EXPECT_EQ(test, 2U, ctx->cached_sq_head);

	return true;
}

static noinline bool io_uring_submission_test_restriction_and_commit_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	struct io_kiocb *req;
	int ret;

	req = io_uring_submission_test_alloc_request(test, object);
	if (!req)
		return false;
	req->opcode = IORING_OP_NOP;
	ctx->int_flags |= IO_RING_F_OP_RESTRICTED;
	set_bit(IORING_OP_NOP, ctx->restrictions.sqe_op);
	ctx->restrictions.sqe_flags_allowed = 0;
	ctx->restrictions.sqe_flags_required = 0;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_RESTRICTION_ENTRY);
	ret = io_uring_submission_state_test_restriction(ctx, req, 0);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, 0, ret);
	ret = io_uring_submission_state_test_restriction(ctx, req, 0);
	KUNIT_EXPECT_EQ(test, 1, ret);
	ctx->int_flags &= ~IO_RING_F_OP_RESTRICTED;
	io_uring_submission_state_test_recycle_req(object, req);

	ctx->cached_sq_head = 3;
	WRITE_ONCE(ctx->rings->sq.head, 0);
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_COMMIT_ENTRY);
	io_uring_submission_state_test_commit(ctx);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_state_test_commit(ctx);
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx->rings->sq.head));

	return true;
}

static noinline bool io_uring_submission_test_batch_entry_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	unsigned int refs;
	int ret;

	ctx->cached_sq_head = 0;
	WRITE_ONCE(ctx->rings->sq.head, 0);
	WRITE_ONCE(ctx->rings->sq.tail, 0);
	ctx->sq_array[0] = 0;
	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x1021);
	refs = object->tctx->cached_refs;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_ENTRY);
	ret = io_uring_submission_state_test_submit(object, 1);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(ctx->rings->sq.head));
	KUNIT_EXPECT_EQ(test, refs, object->tctx->cached_refs);
	ret = io_uring_submission_state_test_submit(object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, object, 0x1021, 0);

	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x1022);
	refs = object->tctx->cached_refs;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_STARTED);
	ret = io_uring_submission_state_test_submit(object, 1);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 1U, READ_ONCE(ctx->rings->sq.head));
	KUNIT_EXPECT_EQ(test, 1U, ctx->cached_sq_head);
	KUNIT_EXPECT_EQ(test, refs, object->tctx->cached_refs);
	ret = io_uring_submission_state_test_submit(object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, object, 0x1022, 0);

	return true;
}

static noinline bool io_uring_submission_test_batch_completion_failures(
	struct kunit *test,
	struct io_uring_submission_state_test_object *object,
	unsigned int *expected_failures)
{
	struct io_ring_ctx *ctx = object->ctx;
	unsigned int refs;
	int ret;

	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x1023);
	refs = object->tctx->cached_refs;
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_ALLOCATED);
	ret = io_uring_submission_state_test_submit(object, 1);
	io_uring_submission_test_expect_failure_count(test, expected_failures);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, READ_ONCE(ctx->rings->sq.head));
	KUNIT_EXPECT_EQ(test, 2U, ctx->cached_sq_head);
	KUNIT_EXPECT_EQ(test, refs, object->tctx->cached_refs);
	ret = io_uring_submission_state_test_submit(object, 1);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 3U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, object, 0x1023, 0);

	io_uring_submission_test_add_sqe(ctx, IORING_OP_NOP, 0, 0x1024);
	rust_io_uring_submission_state_test_fail_next(
		IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_END);
	ret = io_uring_submission_state_test_submit(object, 1);
	io_uring_submission_test_expect_failure(test, expected_failures, ret,
						-ENOMEM);
	KUNIT_EXPECT_EQ(test, 4U, READ_ONCE(ctx->rings->sq.head));
	io_uring_submission_test_expect_cqe(test, object, 0x1024, 0);
	ret = io_uring_submission_state_test_submit(object, 1);
	KUNIT_EXPECT_EQ(test, 0, ret);

	return true;
}

static void io_uring_submission_test_failures(struct kunit *test)
{
	struct io_uring_submission_state_test_object object;
	unsigned int expected_failures = 0;
	int ret;

	ret = io_uring_submission_state_test_create(&object, 8, 0);
	if (ret) {
		KUNIT_FAIL(test, "failed to create ring: %d", ret);
		return;
	}
	rust_io_uring_submission_state_test_reset();

	if (!io_uring_submission_test_copy_failures(test, &object,
						    &expected_failures) ||
	    !io_uring_submission_test_queue_failures(test, &object,
						     &expected_failures) ||
	    !io_uring_submission_test_init_entry_and_drain_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_init_plug_creds_prep_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_submit_fail_init_sqe_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_state_control_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_get_sqe_failures(test, &object,
						       &expected_failures) ||
	    !io_uring_submission_test_restriction_and_commit_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_batch_entry_failures(
		    test, &object, &expected_failures) ||
	    !io_uring_submission_test_batch_completion_failures(
		    test, &object, &expected_failures))
		goto out;

	KUNIT_EXPECT_EQ(test, 25U,
			rust_io_uring_submission_state_test_failure_count());

out:
	io_uring_submission_state_test_destroy(&object);
}

#endif /* CONFIG_RUST_IO_URING_SUBMISSION_STATE */

static struct kunit_case io_uring_submission_state_test_cases[] = {
	KUNIT_CASE(io_uring_submission_test_batch),
	KUNIT_CASE(io_uring_submission_test_sq_selection),
	KUNIT_CASE(io_uring_submission_test_mixed_sqes),
	KUNIT_CASE(io_uring_submission_test_restriction),
	KUNIT_CASE(io_uring_submission_test_drain),
	KUNIT_CASE(io_uring_submission_test_links),
	KUNIT_CASE(io_uring_submission_test_partial_batch),
	KUNIT_CASE(io_uring_submission_test_concurrent),
#ifdef CONFIG_RUST_IO_URING_SUBMISSION_STATE
	KUNIT_CASE(io_uring_submission_test_stage_controls),
	KUNIT_CASE(io_uring_submission_test_failures),
#endif
	{}
};

static struct kunit_suite io_uring_submission_state_test_suite = {
	.name = "io_uring_submission_state",
	.test_cases = io_uring_submission_state_test_cases,
};

kunit_test_suite(io_uring_submission_state_test_suite);
