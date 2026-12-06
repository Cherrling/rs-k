// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bio.h>
#include <linux/bio-request-state-rust.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define BIO_REQUEST_TEST_TIMEOUT_MS 5000
#define BIO_REQUEST_TEST_WORKERS 4
#define BIO_REQUEST_TEST_ITERATIONS 4096

struct bio_request_context {
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static void bio_request_test_init(struct bio *bio, unsigned int op,
				  unsigned int size)
{
	memset(bio, 0, sizeof(*bio));
	bio->bi_opf = op;
	bio->bi_iter.bi_size = size;
	atomic_set(&bio->__bi_cnt, 1);
}

#ifdef CONFIG_RUST_BIO_REQUEST_STATE
static void bio_test_fail(unsigned int stage)
{
	rust_bio_request_state_test_fail_next(stage);
}
#endif

static void bio_request_test_flags_and_data(struct kunit *test)
{
	struct bio bio;

	bio_request_test_init(&bio, REQ_OP_READ, 4096);

	KUNIT_EXPECT_FALSE(test, bio_flagged(&bio, BIO_QUIET));
	bio_set_flag(&bio, BIO_QUIET);
	KUNIT_EXPECT_TRUE(test, bio_flagged(&bio, BIO_QUIET));
	bio_set_flag(&bio, BIO_QUIET);
	KUNIT_EXPECT_TRUE(test, bio_flagged(&bio, BIO_QUIET));
	bio_clear_flag(&bio, BIO_QUIET);
	KUNIT_EXPECT_FALSE(test, bio_flagged(&bio, BIO_QUIET));
	bio_clear_flag(&bio, BIO_QUIET);
	KUNIT_EXPECT_FALSE(test, bio_flagged(&bio, BIO_QUIET));

	KUNIT_EXPECT_TRUE(test, bio_has_data(&bio));
	KUNIT_EXPECT_FALSE(test, bio_has_data(NULL));
	bio.bi_iter.bi_size = 0;
	KUNIT_EXPECT_FALSE(test, bio_has_data(&bio));
	bio.bi_iter.bi_size = 1;
	bio.bi_opf = REQ_OP_DISCARD;
	KUNIT_EXPECT_FALSE(test, bio_has_data(&bio));
	bio.bi_opf = REQ_OP_SECURE_ERASE;
	KUNIT_EXPECT_FALSE(test, bio_has_data(&bio));
	bio.bi_opf = REQ_OP_WRITE_ZEROES;
	KUNIT_EXPECT_FALSE(test, bio_has_data(&bio));
	bio.bi_opf = REQ_OP_WRITE;
	KUNIT_EXPECT_TRUE(test, bio_has_data(&bio));
}

static void bio_request_test_get_order(struct kunit *test)
{
	struct bio bio;

	bio_request_test_init(&bio, REQ_OP_READ, 1);

#ifdef CONFIG_RUST_BIO_REQUEST_STATE
	rust_bio_request_state_test_reset();
#endif

	bio_get(&bio);
	KUNIT_EXPECT_TRUE(test, bio_flagged(&bio, BIO_REFFED));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&bio.__bi_cnt));

#ifdef CONFIG_RUST_BIO_REQUEST_STATE
	KUNIT_ASSERT_EQ(test, 2, rust_bio_request_state_test_event_count());
	KUNIT_EXPECT_EQ(test, RUST_BIO_REQUEST_STATE_TEST_EVENT_BARRIER,
			rust_bio_request_state_test_event(0));
	KUNIT_EXPECT_EQ(test, RUST_BIO_REQUEST_STATE_TEST_EVENT_COUNT_INC,
			rust_bio_request_state_test_event(1));
#endif
}

static void bio_request_test_list(struct kunit *test)
{
	struct bio bios[3];
	struct bio *bio;
	struct bio_list list = BIO_EMPTY_LIST;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(bios); index++)
		bio_request_test_init(&bios[index], REQ_OP_READ, 1);

	KUNIT_ASSERT_NULL(test, bio_list_pop(&list));
	bio_list_add(&list, &bios[1]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], list.head);
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], list.tail);
	bio_list_add(&list, &bios[2]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], list.head);
	KUNIT_EXPECT_PTR_EQ(test, &bios[2], list.tail);
	KUNIT_EXPECT_PTR_EQ(test, &bios[2], bios[1].bi_next);

	bio_list_add_head(&list, &bios[0]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], list.head);
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], bios[0].bi_next);
	KUNIT_EXPECT_PTR_EQ(test, &bios[2], list.tail);

	for (index = 0; index < ARRAY_SIZE(bios); index++) {
		bio = bio_list_pop(&list);
		KUNIT_EXPECT_PTR_EQ(test, &bios[index], bio);
		KUNIT_EXPECT_NULL(test, bio->bi_next);
	}
	KUNIT_EXPECT_NULL(test, list.head);
	KUNIT_EXPECT_NULL(test, list.tail);

	bio_list_add_head(&list, &bios[0]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], list.head);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], list.tail);
}

#ifdef CONFIG_RUST_BIO_REQUEST_STATE
static void bio_request_test_failure_recovery(struct kunit *test)
{
	struct bio bios[2];
	struct bio_list list = BIO_EMPTY_LIST;

	bio_request_test_init(&bios[0], REQ_OP_READ, 4096);
	bio_request_test_init(&bios[1], REQ_OP_READ, 4096);
	rust_bio_request_state_test_reset();

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_FLAGGED);
	KUNIT_EXPECT_FALSE(test, bio_flagged(&bios[0], BIO_QUIET));
	KUNIT_EXPECT_FALSE(test, bio_flagged(&bios[0], BIO_QUIET));

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_SET_FLAG);
	bio_set_flag(&bios[0], BIO_QUIET);
	KUNIT_EXPECT_FALSE(test, bios[0].bi_flags & (1U << BIO_QUIET));
	bio_set_flag(&bios[0], BIO_QUIET);
	KUNIT_EXPECT_TRUE(test, bios[0].bi_flags & (1U << BIO_QUIET));

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_CLEAR_FLAG);
	bio_clear_flag(&bios[0], BIO_QUIET);
	KUNIT_EXPECT_TRUE(test, bios[0].bi_flags & (1U << BIO_QUIET));
	bio_clear_flag(&bios[0], BIO_QUIET);
	KUNIT_EXPECT_FALSE(test, bios[0].bi_flags & (1U << BIO_QUIET));

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_HAS_DATA);
	KUNIT_EXPECT_FALSE(test, bio_has_data(&bios[0]));
	KUNIT_EXPECT_TRUE(test, bio_has_data(&bios[0]));

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_GET);
	bio_get(&bios[0]);
	KUNIT_EXPECT_FALSE(test, bios[0].bi_flags & (1U << BIO_REFFED));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&bios[0].__bi_cnt));
	bio_get(&bios[0]);
	KUNIT_EXPECT_TRUE(test, bios[0].bi_flags & (1U << BIO_REFFED));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&bios[0].__bi_cnt));

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD);
	bio_list_add(&list, &bios[0]);
	KUNIT_EXPECT_NULL(test, list.head);
	bio_list_add(&list, &bios[0]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], list.head);

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD_HEAD);
	bio_list_add_head(&list, &bios[1]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], list.head);
	bio_list_add_head(&list, &bios[1]);
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], list.head);
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], bios[1].bi_next);

	bio_test_fail(RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_POP);
	KUNIT_EXPECT_NULL(test, bio_list_pop(&list));
	KUNIT_EXPECT_PTR_EQ(test, &bios[1], bio_list_pop(&list));
	KUNIT_EXPECT_PTR_EQ(test, &bios[0], bio_list_pop(&list));

	KUNIT_EXPECT_EQ(test, 8, rust_bio_request_state_test_failure_count());
}
#endif

static int bio_request_test_worker(void *data)
{
	struct bio_request_context *context = data;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		struct bio_list list = BIO_EMPTY_LIST;
		struct bio first;
		struct bio second;
		struct bio *bio;

		bio_request_test_init(&first, REQ_OP_READ, 512);
		bio_request_test_init(&second, REQ_OP_WRITE, 1024);

		if (!bio_has_data(&first) || !bio_has_data(&second))
			atomic_inc(&context->errors);
		bio_set_flag(&first, BIO_QUIET);
		if (!bio_flagged(&first, BIO_QUIET))
			atomic_inc(&context->errors);
		bio_clear_flag(&first, BIO_QUIET);
		if (bio_flagged(&first, BIO_QUIET))
			atomic_inc(&context->errors);

		bio_list_add(&list, &first);
		bio_list_add(&list, &second);
		bio = bio_list_pop(&list);
		if (bio != &first || first.bi_next)
			atomic_inc(&context->errors);
		bio = bio_list_pop(&list);
		if (bio != &second || second.bi_next)
			atomic_inc(&context->errors);

		bio_get(&first);
		if (!bio_flagged(&first, BIO_REFFED) ||
		    atomic_read(&first.__bi_cnt) != 2)
			atomic_inc(&context->errors);

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 63))
			cond_resched();
	}

	complete(&context->done);
	return 0;
}

static void bio_request_test_concurrent(struct kunit *test)
{
	struct bio_request_context contexts[BIO_REQUEST_TEST_WORKERS] = {};
	struct task_struct *tasks[BIO_REQUEST_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}
	timeout = msecs_to_jiffies(BIO_REQUEST_TEST_TIMEOUT_MS);

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].iterations, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(bio_request_test_worker,
					   &contexts[index],
					   "bio-request-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		struct bio_request_context *context = &contexts[index];

		if (!wait_for_completion_timeout(&context->started, timeout))
			timed_out = true;
	}
	while (true) {
		bool complete = true;

		for (index = 0; index < ARRAY_SIZE(contexts); index++)
			complete &= atomic_read(&contexts[index].iterations) >=
				    BIO_REQUEST_TEST_ITERATIONS;
		if (complete)
			break;
		if (msleep_interruptible(1))
			break;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		struct bio_request_context *context = &contexts[index];

		if (!wait_for_completion_timeout(&context->done, timeout))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				BIO_REQUEST_TEST_ITERATIONS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case bio_request_test_cases[] = {
	KUNIT_CASE(bio_request_test_flags_and_data),
	KUNIT_CASE(bio_request_test_get_order),
	KUNIT_CASE(bio_request_test_list),
#ifdef CONFIG_RUST_BIO_REQUEST_STATE
	KUNIT_CASE(bio_request_test_failure_recovery),
#endif
	KUNIT_CASE(bio_request_test_concurrent),
	{}
};

static struct kunit_suite bio_request_test_suite = {
	.name = "bio_request_state",
	.test_cases = bio_request_test_cases,
};

kunit_test_suite(bio_request_test_suite);

MODULE_DESCRIPTION("KUnit tests for BIO request state");
MODULE_LICENSE("GPL");
