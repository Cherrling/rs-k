// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/refcount.h>
#include <linux/route-neighbour-state-rust.h>
#include <net/neighbour.h>
#include <net/route.h>

#define ROUTE_NEIGHBOUR_TEST_TIMEOUT_MS 5000
#define ROUTE_NEIGHBOUR_TEST_WORKERS 4
#define ROUTE_NEIGHBOUR_TEST_ITERATIONS 4096

struct route_neighbour_test_context {
	struct rtable *rt;
	struct neighbour *n;
	struct completion started;
	struct completion done;
	atomic_t stop;
	atomic_t iterations;
	atomic_t errors;
};

static struct neighbour *route_neighbour_test_alloc(struct kunit *test)
{
	return kunit_kzalloc(test, sizeof(struct neighbour) + 16, GFP_KERNEL);
}

static struct rtable *route_neighbour_test_alloc_rt(struct kunit *test)
{
	return kunit_kzalloc(test, sizeof(struct rtable), GFP_KERNEL);
}

#ifdef CONFIG_RUST_ROUTE_NEIGHBOUR_STATE
static void route_neighbour_test_fail(unsigned int stage)
{
	rust_route_neighbour_state_test_fail_next(stage);
}

#define ROUTE_NEIGHBOUR_TEST_FAIL(name) \
	route_neighbour_test_fail(RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_##name)
#endif

static void route_neighbour_test_direction_and_keys(struct kunit *test)
{
	struct neighbour *n = route_neighbour_test_alloc(test);
	struct rtable *rt = kunit_kzalloc(test, sizeof(*rt), GFP_KERNEL);
	u32 key32 = 0x12345678;
	u32 key128[4] = { 1, 2, 3, 4 };

	KUNIT_ASSERT_NOT_NULL(test, n);
	KUNIT_ASSERT_NOT_NULL(test, rt);

	rt->rt_is_input = 1;
	KUNIT_EXPECT_TRUE(test, rt_is_input_route(rt));
	KUNIT_EXPECT_FALSE(test, rt_is_output_route(rt));
	rt->rt_is_input = 0;
	KUNIT_EXPECT_FALSE(test, rt_is_input_route(rt));
	KUNIT_EXPECT_TRUE(test, rt_is_output_route(rt));

	memcpy(n->primary_key, &key32, sizeof(key32));
	KUNIT_EXPECT_TRUE(test, neigh_key_eq32(n, &key32));
	key32++;
	KUNIT_EXPECT_FALSE(test, neigh_key_eq32(n, &key32));

	memcpy(n->primary_key, key128, sizeof(key128));
	KUNIT_EXPECT_TRUE(test, neigh_key_eq128(n, key128));
	key128[3]++;
	KUNIT_EXPECT_FALSE(test, neigh_key_eq128(n, key128));
}

static void route_neighbour_test_confirm_and_refs(struct kunit *test)
{
	struct neighbour *n = route_neighbour_test_alloc(test);
	struct neighbour *clone;
	unsigned long first;

	KUNIT_ASSERT_NOT_NULL(test, n);
	n->confirmed = 1;
	neigh_confirm(n);
	first = READ_ONCE(n->confirmed);
	KUNIT_EXPECT_NE(test, 1UL, first);
	neigh_confirm(n);
	KUNIT_EXPECT_EQ(test, first, READ_ONCE(n->confirmed));
	neigh_confirm(NULL);

	refcount_set(&n->refcnt, 2);
	clone = neigh_clone(n);
	KUNIT_EXPECT_PTR_EQ(test, n, clone);
	KUNIT_EXPECT_EQ(test, 3, refcount_read(&n->refcnt));
	KUNIT_EXPECT_NULL(test, neigh_clone(NULL));
	neigh_release(n);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&n->refcnt));
	neigh_release(n);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&n->refcnt));
}

static void route_neighbour_test_event_state(struct kunit *test)
{
	struct neighbour *n = route_neighbour_test_alloc(test);

	KUNIT_ASSERT_NOT_NULL(test, n);
	n->nud_state = NUD_NOARP;
	n->used = 1;
	KUNIT_EXPECT_EQ(test, 0, neigh_event_send(n, NULL));
	KUNIT_EXPECT_EQ(test, jiffies, READ_ONCE(n->used));

	n->nud_state = NUD_DELAY;
	n->used = 1;
	KUNIT_EXPECT_EQ(test, 0, neigh_event_send(n, NULL));
	KUNIT_EXPECT_EQ(test, jiffies, READ_ONCE(n->used));

	n->nud_state = NUD_PROBE;
	n->used = 1;
	KUNIT_EXPECT_EQ(test, 0, neigh_event_send(n, NULL));
	KUNIT_EXPECT_EQ(test, jiffies, READ_ONCE(n->used));
}

#ifdef CONFIG_RUST_ROUTE_NEIGHBOUR_STATE
static void route_neighbour_test_failure_recovery(struct kunit *test)
{
	struct neighbour *n = route_neighbour_test_alloc(test);
	struct rtable *rt = kunit_kzalloc(test, sizeof(*rt), GFP_KERNEL);
	u32 key32 = 0x12345678;
	u32 key128[4] = { 1, 2, 3, 4 };

	KUNIT_ASSERT_NOT_NULL(test, n);
	KUNIT_ASSERT_NOT_NULL(test, rt);
	rust_route_neighbour_state_test_reset();

	rt->rt_is_input = 1;
	ROUTE_NEIGHBOUR_TEST_FAIL(INPUT);
	KUNIT_EXPECT_FALSE(test, rt_is_input_route(rt));
	KUNIT_EXPECT_TRUE(test, rt_is_input_route(rt));

	rt->rt_is_input = 0;
	ROUTE_NEIGHBOUR_TEST_FAIL(OUTPUT);
	KUNIT_EXPECT_FALSE(test, rt_is_output_route(rt));
	KUNIT_EXPECT_TRUE(test, rt_is_output_route(rt));

	memcpy(n->primary_key, &key32, sizeof(key32));
	ROUTE_NEIGHBOUR_TEST_FAIL(KEY32);
	KUNIT_EXPECT_FALSE(test, neigh_key_eq32(n, &key32));
	KUNIT_EXPECT_TRUE(test, neigh_key_eq32(n, &key32));

	memcpy(n->primary_key, key128, sizeof(key128));
	ROUTE_NEIGHBOUR_TEST_FAIL(KEY128);
	KUNIT_EXPECT_FALSE(test, neigh_key_eq128(n, key128));
	KUNIT_EXPECT_TRUE(test, neigh_key_eq128(n, key128));

	n->confirmed = 1;
	ROUTE_NEIGHBOUR_TEST_FAIL(CONFIRM);
	neigh_confirm(n);
	KUNIT_EXPECT_EQ(test, 1UL, READ_ONCE(n->confirmed));
	neigh_confirm(n);
	KUNIT_EXPECT_EQ(test, jiffies, READ_ONCE(n->confirmed));

	refcount_set(&n->refcnt, 2);
	ROUTE_NEIGHBOUR_TEST_FAIL(RELEASE);
	neigh_release(n);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&n->refcnt));
	neigh_release(n);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&n->refcnt));

	ROUTE_NEIGHBOUR_TEST_FAIL(CLONE);
	KUNIT_EXPECT_NULL(test, neigh_clone(n));
	KUNIT_EXPECT_PTR_EQ(test, n, neigh_clone(n));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&n->refcnt));

	n->nud_state = NUD_STALE;
	n->used = 1;
	ROUTE_NEIGHBOUR_TEST_FAIL(EVENT_SEND);
	KUNIT_EXPECT_EQ(test, 1, neigh_event_send(n, NULL));
	KUNIT_EXPECT_EQ(test, 1UL, READ_ONCE(n->used));
	n->nud_state = NUD_NOARP;
	KUNIT_EXPECT_EQ(test, 0, neigh_event_send(n, NULL));
	KUNIT_EXPECT_EQ(test, jiffies, READ_ONCE(n->used));

	KUNIT_EXPECT_EQ(test, 8,
			rust_route_neighbour_state_test_failure_count());
}
#endif

static int route_neighbour_test_worker(void *data)
{
	struct route_neighbour_test_context *context = data;
	unsigned int count = 0;

	complete(&context->started);
	while (!atomic_read(&context->stop)) {
		context->rt->rt_is_input = count & 1;
		if (rt_is_input_route(context->rt) != (count & 1) ||
		    rt_is_output_route(context->rt) != !(count & 1))
			atomic_inc(&context->errors);

		refcount_set(&context->n->refcnt, 2);
		if (neigh_clone(context->n) != context->n ||
		    refcount_read(&context->n->refcnt) != 3)
			atomic_inc(&context->errors);
		neigh_release(context->n);
		if (refcount_read(&context->n->refcnt) != 2)
			atomic_inc(&context->errors);

		context->n->nud_state = NUD_NOARP;
		context->n->used = 1;
		if (neigh_event_send(context->n, NULL) != 0 ||
		    READ_ONCE(context->n->used) == 1)
			atomic_inc(&context->errors);

		count++;
		atomic_set(&context->iterations, count);
		if (!(count & 63))
			cond_resched();
	}

	complete(&context->done);
	return 0;
}

static void route_neighbour_test_concurrent(struct kunit *test)
{
	struct route_neighbour_test_context
		contexts[ROUTE_NEIGHBOUR_TEST_WORKERS] = {};
	struct task_struct *tasks[ROUTE_NEIGHBOUR_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;
	bool timed_out = false;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}
	timeout = msecs_to_jiffies(ROUTE_NEIGHBOUR_TEST_TIMEOUT_MS);

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		contexts[index].rt = route_neighbour_test_alloc_rt(test);
		contexts[index].n = route_neighbour_test_alloc(test);
		KUNIT_ASSERT_NOT_NULL(test, contexts[index].rt);
		KUNIT_ASSERT_NOT_NULL(test, contexts[index].n);
		atomic_set(&contexts[index].stop, 0);
		atomic_set(&contexts[index].iterations, 0);
		atomic_set(&contexts[index].errors, 0);
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		tasks[index] = kthread_run(route_neighbour_test_worker,
					   &contexts[index],
					   "route-neigh-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!wait_for_completion_timeout(&contexts[index].started,
						 timeout))
			timed_out = true;
	}
	while (true) {
		bool complete = true;

		for (index = 0; index < ARRAY_SIZE(contexts); index++)
			complete &= atomic_read(&contexts[index].iterations) >=
				    ROUTE_NEIGHBOUR_TEST_ITERATIONS;
		if (complete)
			break;
		if (msleep_interruptible(1))
			break;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		atomic_set(&contexts[index].stop, 1);
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!wait_for_completion_timeout(&contexts[index].done,
						 timeout))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_GE(test, atomic_read(&contexts[index].iterations),
				ROUTE_NEIGHBOUR_TEST_ITERATIONS);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case route_neighbour_test_cases[] = {
	KUNIT_CASE(route_neighbour_test_direction_and_keys),
	KUNIT_CASE(route_neighbour_test_confirm_and_refs),
	KUNIT_CASE(route_neighbour_test_event_state),
#ifdef CONFIG_RUST_ROUTE_NEIGHBOUR_STATE
	KUNIT_CASE(route_neighbour_test_failure_recovery),
#endif
	KUNIT_CASE(route_neighbour_test_concurrent),
	{}
};

static struct kunit_suite route_neighbour_test_suite = {
	.name = "route_neighbour_state",
	.test_cases = route_neighbour_test_cases,
};

kunit_test_suite(route_neighbour_test_suite);

MODULE_DESCRIPTION("KUnit tests for route and neighbour state");
MODULE_LICENSE("GPL");
