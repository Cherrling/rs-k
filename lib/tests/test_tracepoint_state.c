// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/static_key.h>
#include <linux/tracepoint.h>
#include <linux/tracepoint-state-rust.h>

#define TRACEPOINT_TEST_WORKERS 4
#define TRACEPOINT_TEST_ITERATIONS 64
#define TRACEPOINT_TEST_WAIT (10 * HZ)

static atomic_t tracepoint_test_calls_a;
static atomic_t tracepoint_test_calls_b;
static atomic_t tracepoint_test_calls_c;
static atomic_t tracepoint_test_calls_d;

static void tracepoint_test_probe_a(void)
{
	atomic_inc(&tracepoint_test_calls_a);
}

static void tracepoint_test_probe_b(void)
{
	atomic_inc(&tracepoint_test_calls_b);
}

static void tracepoint_test_probe_c(void)
{
	atomic_inc(&tracepoint_test_calls_c);
}

static void tracepoint_test_probe_d(void)
{
	atomic_inc(&tracepoint_test_calls_d);
}

static int tracepoint_test_data_a;
static int tracepoint_test_data_b;
static int tracepoint_test_data_c;
static int tracepoint_test_data_d;

enum tracepoint_test_probe_id {
	TRACEPOINT_TEST_PROBE_A,
	TRACEPOINT_TEST_PROBE_B,
	TRACEPOINT_TEST_PROBE_C,
	TRACEPOINT_TEST_PROBE_D,
};

static void *tracepoint_test_probe_func(enum tracepoint_test_probe_id id)
{
	switch (id) {
	case TRACEPOINT_TEST_PROBE_A:
		return (void *)tracepoint_test_probe_a;
	case TRACEPOINT_TEST_PROBE_B:
		return (void *)tracepoint_test_probe_b;
	case TRACEPOINT_TEST_PROBE_C:
		return (void *)tracepoint_test_probe_c;
	case TRACEPOINT_TEST_PROBE_D:
		return (void *)tracepoint_test_probe_d;
	}

	return NULL;
}

static void *tracepoint_test_probe_data(enum tracepoint_test_probe_id id)
{
	switch (id) {
	case TRACEPOINT_TEST_PROBE_A:
		return &tracepoint_test_data_a;
	case TRACEPOINT_TEST_PROBE_B:
		return &tracepoint_test_data_b;
	case TRACEPOINT_TEST_PROBE_C:
		return &tracepoint_test_data_c;
	case TRACEPOINT_TEST_PROBE_D:
		return &tracepoint_test_data_d;
	}

	return NULL;
}

static int tracepoint_test_register(struct tracepoint *tp,
				    enum tracepoint_test_probe_id id)
{
	return tracepoint_probe_register(tp, tracepoint_test_probe_func(id),
					 tracepoint_test_probe_data(id));
}

static int tracepoint_test_register_prio(struct tracepoint *tp,
					 enum tracepoint_test_probe_id id,
					 int prio)
{
	return tracepoint_probe_register_prio(tp,
					      tracepoint_test_probe_func(id),
					      tracepoint_test_probe_data(id),
					      prio);
}

static int tracepoint_test_may_exist(struct tracepoint *tp,
				     enum tracepoint_test_probe_id id)
{
	void *func = tracepoint_test_probe_func(id);
	void *data = tracepoint_test_probe_data(id);

	/* clang-format off */
	return tracepoint_probe_register_prio_may_exist(tp, func, data,
							TRACEPOINT_DEFAULT_PRIO);
	/* clang-format on */
}

static int tracepoint_test_register_null(struct tracepoint *tp)
{
	/* clang-format off */
	return tracepoint_probe_register_prio_may_exist(tp, NULL, NULL,
							TRACEPOINT_DEFAULT_PRIO);
	/* clang-format on */
}

static int tracepoint_test_unregister(struct tracepoint *tp,
				      enum tracepoint_test_probe_id id)
{
	return tracepoint_probe_unregister(tp, tracepoint_test_probe_func(id),
					   tracepoint_test_probe_data(id));
}

#define DEFINE_TRACEPOINT_TEST(symbol)        \
	static struct tracepoint symbol = {   \
		.name = #symbol,              \
		.key = STATIC_KEY_FALSE_INIT, \
	}

DEFINE_TRACEPOINT_TEST(tracepoint_test_basic);
DEFINE_TRACEPOINT_TEST(tracepoint_test_priority);
DEFINE_TRACEPOINT_TEST(tracepoint_test_extension);
DEFINE_TRACEPOINT_TEST(tracepoint_test_rollback);
DEFINE_TRACEPOINT_TEST(tracepoint_test_failure);
DEFINE_TRACEPOINT_TEST(tracepoint_test_errors);

DECLARE_TRACE(tracepoint_state_test_event, TP_PROTO(int value), TP_ARGS(value));
DEFINE_TRACE(tracepoint_state_test_event_tp, TP_PROTO(int value),
	     TP_ARGS(value));

static struct tracepoint
	tracepoint_test_concurrent_points[TRACEPOINT_TEST_WORKERS] = {
		{
			.name = "tracepoint-test-concurrent-0",
			.key = STATIC_KEY_FALSE_INIT,
		},
		{
			.name = "tracepoint-test-concurrent-1",
			.key = STATIC_KEY_FALSE_INIT,
		},
		{
			.name = "tracepoint-test-concurrent-2",
			.key = STATIC_KEY_FALSE_INIT,
		},
		{
			.name = "tracepoint-test-concurrent-3",
			.key = STATIC_KEY_FALSE_INIT,
		},
	};

static atomic_t tracepoint_test_reg_calls;
static atomic_t tracepoint_test_unreg_calls;
static atomic_t tracepoint_test_reg_error;

static int tracepoint_test_regfunc(void)
{
	atomic_inc(&tracepoint_test_reg_calls);
	return atomic_read(&tracepoint_test_reg_error);
}

static void tracepoint_test_unregfunc(void)
{
	atomic_inc(&tracepoint_test_unreg_calls);
}

static struct tracepoint_ext tracepoint_test_ext = {
	.regfunc = tracepoint_test_regfunc,
	.unregfunc = tracepoint_test_unregfunc,
};

struct tracepoint_test_event_context {
	int marker;
};

static struct tracepoint_test_event_context tracepoint_test_event_a = {
	.marker = 1,
};

static struct tracepoint_test_event_context tracepoint_test_event_b = {
	.marker = 2,
};

static int tracepoint_test_event_values[4];
static int tracepoint_test_event_count;

static void tracepoint_test_event_probe_a(void *data, int value)
{
	struct tracepoint_test_event_context *context = data;

	if (tracepoint_test_event_count <
	    ARRAY_SIZE(tracepoint_test_event_values))
		tracepoint_test_event_values[tracepoint_test_event_count++] =
			context->marker * 100 + value;
}

static void tracepoint_test_event_probe_b(void *data, int value)
{
	struct tracepoint_test_event_context *context = data;

	if (tracepoint_test_event_count <
	    ARRAY_SIZE(tracepoint_test_event_values))
		tracepoint_test_event_values[tracepoint_test_event_count++] =
			context->marker * 100 + value;
}

static struct tracepoint_func *tracepoint_test_funcs(struct tracepoint *tp)
{
	return rcu_dereference_raw(tp->funcs);
}

static unsigned int tracepoint_test_func_count(struct tracepoint *tp)
{
	struct tracepoint_func *funcs = tracepoint_test_funcs(tp);
	unsigned int count = 0;

	while (funcs && funcs[count].func)
		count++;
	return count;
}

static void tracepoint_test_cleanup(void *data)
{
	struct tracepoint *tp = data;

	if (tracepoint_test_funcs(tp))
		tracepoint_probe_unregister(tp, NULL, NULL);
	tp->ext = NULL;
}

static void tracepoint_test_prepare(struct kunit *test, struct tracepoint *tp,
				    struct tracepoint_ext *ext)
{
	KUNIT_ASSERT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
	KUNIT_ASSERT_FALSE(test, static_key_enabled(&tp->key));
	tp->ext = ext;
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(test, tracepoint_test_cleanup,
						  tp));
}

static void tracepoint_test_expect_func(struct kunit *test,
					struct tracepoint *tp,
					unsigned int index,
					enum tracepoint_test_probe_id id,
					int prio)
{
	struct tracepoint_func *funcs = tracepoint_test_funcs(tp);

	KUNIT_ASSERT_NOT_NULL(test, funcs);
	KUNIT_EXPECT_PTR_EQ(test, tracepoint_test_probe_func(id),
			    READ_ONCE(funcs[index].func));
	KUNIT_EXPECT_PTR_EQ(test, tracepoint_test_probe_data(id),
			    READ_ONCE(funcs[index].data));
	KUNIT_EXPECT_EQ(test, prio, READ_ONCE(funcs[index].prio));
}

static void tracepoint_test_register_unregister(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_basic;
	int ret;

	tracepoint_test_prepare(test, tp, NULL);

	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_TRUE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_EQ(test, 1, tracepoint_test_func_count(tp));
	tracepoint_test_expect_func(test, tp, 0, TRACEPOINT_TEST_PROBE_A,
				    TRACEPOINT_DEFAULT_PRIO);

	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_B, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2, tracepoint_test_func_count(tp));
	tracepoint_test_expect_func(test, tp, 0, TRACEPOINT_TEST_PROBE_B, 20);
	tracepoint_test_expect_func(test, tp, 1, TRACEPOINT_TEST_PROBE_A,
				    TRACEPOINT_DEFAULT_PRIO);

	kunit_warning_suppress(test)
	{
		ret = tracepoint_test_may_exist(tp, TRACEPOINT_TEST_PROBE_A);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 0);
	}
	KUNIT_EXPECT_EQ(test, -EEXIST, ret);
	KUNIT_EXPECT_EQ(test, 2, tracepoint_test_func_count(tp));

	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_B);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_EQ(test, 1, tracepoint_test_func_count(tp));
	tracepoint_test_expect_func(test, tp, 0, TRACEPOINT_TEST_PROBE_A,
				    TRACEPOINT_DEFAULT_PRIO);

	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
}

static void tracepoint_test_priority_order(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_priority;
	int ret;

	tracepoint_test_prepare(test, tp, NULL);

	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_A, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_B, 5);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_C, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_D, 1);
	KUNIT_ASSERT_EQ(test, 0, ret);

	KUNIT_ASSERT_EQ(test, 4, tracepoint_test_func_count(tp));
	tracepoint_test_expect_func(test, tp, 0, TRACEPOINT_TEST_PROBE_A, 20);
	tracepoint_test_expect_func(test, tp, 1, TRACEPOINT_TEST_PROBE_C, 20);
	tracepoint_test_expect_func(test, tp, 2, TRACEPOINT_TEST_PROBE_B, 5);
	tracepoint_test_expect_func(test, tp, 3, TRACEPOINT_TEST_PROBE_D, 1);

	ret = tracepoint_test_may_exist(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_EXPECT_EQ(test, -EEXIST, ret);
	KUNIT_EXPECT_EQ(test, 4, tracepoint_test_func_count(tp));
}

static void tracepoint_test_real_tracepoint_execution(struct kunit *test)
{
	struct tracepoint *tp = &__tracepoint_tracepoint_state_test_event_tp;
	int ret;

	tracepoint_test_prepare(test, tp, NULL);
	tracepoint_test_event_count = 0;
	memset(tracepoint_test_event_values, 0,
	       sizeof(tracepoint_test_event_values));

	ret = tracepoint_probe_register_prio(tp, tracepoint_test_event_probe_a,
					     &tracepoint_test_event_a, 10);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = tracepoint_probe_register_prio(tp, tracepoint_test_event_probe_b,
					     &tracepoint_test_event_b, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);

	trace_tracepoint_state_test_event_tp(7);
	KUNIT_ASSERT_EQ(test, 2, tracepoint_test_event_count);
	KUNIT_EXPECT_EQ(test, 207, tracepoint_test_event_values[0]);
	KUNIT_EXPECT_EQ(test, 107, tracepoint_test_event_values[1]);

	tracepoint_test_event_count = 0;
	ret = tracepoint_probe_unregister(tp, tracepoint_test_event_probe_b,
					  &tracepoint_test_event_b);
	KUNIT_ASSERT_EQ(test, 0, ret);
	trace_tracepoint_state_test_event_tp(9);
	KUNIT_ASSERT_EQ(test, 1, tracepoint_test_event_count);
	KUNIT_EXPECT_EQ(test, 109, tracepoint_test_event_values[0]);

	tracepoint_test_event_count = 0;
	ret = tracepoint_probe_unregister(tp, tracepoint_test_event_probe_a,
					  &tracepoint_test_event_a);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	trace_tracepoint_state_test_event_tp(11);
	KUNIT_EXPECT_EQ(test, 0, tracepoint_test_event_count);
}

static void tracepoint_test_extension_lifecycle(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_extension;
	int ret;

	atomic_set(&tracepoint_test_reg_calls, 0);
	atomic_set(&tracepoint_test_unreg_calls, 0);
	atomic_set(&tracepoint_test_reg_error, 0);
	tracepoint_test_prepare(test, tp, &tracepoint_test_ext);

	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_reg_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&tracepoint_test_unreg_calls));
	KUNIT_EXPECT_TRUE(test, static_key_enabled(&tp->key));

	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_B);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_reg_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&tracepoint_test_unreg_calls));

	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&tracepoint_test_unreg_calls));
	KUNIT_EXPECT_TRUE(test, static_key_enabled(&tp->key));

	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_B);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_unreg_calls));
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
}

static void tracepoint_test_extension_rollback(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_rollback;
	int ret;

	atomic_set(&tracepoint_test_reg_calls, 0);
	atomic_set(&tracepoint_test_unreg_calls, 0);
	atomic_set(&tracepoint_test_reg_error, 0);
	tracepoint_test_prepare(test, tp, &tracepoint_test_ext);

	rust_tracepoint_test_reset();
	rust_tracepoint_test_fail_next(RUST_TRACEPOINT_TEST_FAIL_ADD_ALLOC);
	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_reg_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_unreg_calls));
	KUNIT_EXPECT_EQ(test, 1, rust_tracepoint_test_failure_count());
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));

	atomic_set(&tracepoint_test_reg_error, -EIO);
	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&tracepoint_test_reg_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&tracepoint_test_unreg_calls));
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
}

static void tracepoint_test_allocation_failures(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_failure;
	struct tracepoint_func *old;
	int ret;

	tracepoint_test_prepare(test, tp, NULL);
	rust_tracepoint_test_reset();

	rust_tracepoint_test_fail_next(RUST_TRACEPOINT_TEST_FAIL_ADD_ALLOC);
	ret = tracepoint_test_register(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_tracepoint_test_failure_count());
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));

	rust_tracepoint_test_reset();
	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_A, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);
	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_B, 10);
	KUNIT_ASSERT_EQ(test, 0, ret);
	old = tracepoint_test_funcs(tp);
	KUNIT_ASSERT_NOT_NULL(test, old);

	rust_tracepoint_test_fail_next(RUST_TRACEPOINT_TEST_FAIL_REMOVE_ALLOC);
	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_tracepoint_test_failure_count());
	KUNIT_EXPECT_PTR_EQ(test, old, tracepoint_test_funcs(tp));
	KUNIT_EXPECT_EQ(test, 2, tracepoint_test_func_count(tp));
	KUNIT_EXPECT_PTR_NE(test, (void *)tracepoint_test_probe_a,
			    READ_ONCE(tracepoint_test_funcs(tp)[0].func));
	KUNIT_EXPECT_TRUE(test, static_key_enabled(&tp->key));

	ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_A, 20);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2, tracepoint_test_func_count(tp));
	tracepoint_test_expect_func(test, tp, 0, TRACEPOINT_TEST_PROBE_A, 20);
	tracepoint_test_expect_func(test, tp, 1, TRACEPOINT_TEST_PROBE_B, 10);

	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, static_key_enabled(&tp->key));
	ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_B);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, static_key_enabled(&tp->key));
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
}

static void tracepoint_test_error_paths(struct kunit *test)
{
	struct tracepoint *tp = &tracepoint_test_errors;
	int ret;

	tracepoint_test_prepare(test, tp, NULL);
	rust_tracepoint_test_reset();

	ret = tracepoint_test_register(NULL, TRACEPOINT_TEST_PROBE_A);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	ret = tracepoint_test_unregister(NULL, TRACEPOINT_TEST_PROBE_A);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	kunit_warning_suppress(test)
	{
		ret = tracepoint_test_register_null(tp);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));

		ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
		KUNIT_EXPECT_EQ(test, -ENOENT, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 2);
	}
	KUNIT_EXPECT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
}

static void tracepoint_test_iteration_callback(struct tracepoint *tp,
					       void *data)
{
	unsigned int *count = data;

	if (tp)
		(*count)++;
}

static void tracepoint_test_builtin_iteration(struct kunit *test)
{
	unsigned int count = 0;

	for_each_kernel_tracepoint(tracepoint_test_iteration_callback, &count);
	KUNIT_EXPECT_GT(test, count, 0);
}

struct tracepoint_test_worker_context {
	struct tracepoint *tp;
	atomic_t *errors;
	atomic_t *done;
	struct completion *complete;
};

static int tracepoint_test_worker(void *data)
{
	struct tracepoint_test_worker_context *context = data;
	struct tracepoint *tp = context->tp;
	int iteration;

	for (iteration = 0; iteration < TRACEPOINT_TEST_ITERATIONS;
	     iteration++) {
		struct tracepoint_func *funcs;
		int ret;

		ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_A,
						    5);
		if (ret)
			goto out_error;
		ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_B,
						    15);
		if (ret)
			goto out_error;
		ret = tracepoint_test_register_prio(tp, TRACEPOINT_TEST_PROBE_C,
						    10);
		if (ret)
			goto out_error;

		funcs = tracepoint_test_funcs(tp);
		if (!funcs ||
		    funcs[0].func != (void *)tracepoint_test_probe_b ||
		    funcs[1].func != (void *)tracepoint_test_probe_c ||
		    funcs[2].func != (void *)tracepoint_test_probe_a ||
		    funcs[3].func)
			goto out_error;

		ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_C);
		if (ret)
			goto out_error;
		ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_A);
		if (ret)
			goto out_error;
		ret = tracepoint_test_unregister(tp, TRACEPOINT_TEST_PROBE_B);
		if (ret)
			goto out_error;
	}

	goto out;

out_error:
	atomic_inc(context->errors);

out:
	if (tracepoint_test_funcs(tp))
		tracepoint_probe_unregister(tp, NULL, NULL);
	atomic_inc(context->done);
	complete(context->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

struct tracepoint_test_workers {
	struct task_struct *tasks[TRACEPOINT_TEST_WORKERS];
};

static void tracepoint_test_stop_workers(void *data)
{
	struct tracepoint_test_workers *workers = data;
	int index;

	for (index = 0; index < TRACEPOINT_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void tracepoint_test_concurrent(struct kunit *test)
{
	struct tracepoint_test_workers *workers;
	struct tracepoint_test_worker_context *contexts;
	struct completion complete;
	atomic_t errors;
	atomic_t done;
	unsigned long timeout;
	int index;
	int ret;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	contexts = kunit_kcalloc(test, TRACEPOINT_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	ret = kunit_add_action_or_reset(test, tracepoint_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	atomic_set(&errors, 0);
	atomic_set(&done, 0);
	init_completion(&complete);

	for (index = 0; index < TRACEPOINT_TEST_WORKERS; index++) {
		struct tracepoint *tp =
			&tracepoint_test_concurrent_points[index];

		KUNIT_ASSERT_PTR_EQ(test, NULL, tracepoint_test_funcs(tp));
		KUNIT_ASSERT_FALSE(test, static_key_enabled(&tp->key));
		contexts[index].tp = tp;
		contexts[index].errors = &errors;
		contexts[index].done = &done;
		contexts[index].complete = &complete;
		workers->tasks[index] =
			kthread_run(tracepoint_test_worker, &contexts[index],
				    "tracepoint-state-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < TRACEPOINT_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&complete,
						      TRACEPOINT_TEST_WAIT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, TRACEPOINT_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));

	kunit_remove_action(test, tracepoint_test_stop_workers, workers);
	tracepoint_test_stop_workers(workers);
}

static struct kunit_case tracepoint_state_test_cases[] = {
	KUNIT_CASE(tracepoint_test_register_unregister),
	KUNIT_CASE(tracepoint_test_priority_order),
	KUNIT_CASE(tracepoint_test_real_tracepoint_execution),
	KUNIT_CASE(tracepoint_test_extension_lifecycle),
	KUNIT_CASE(tracepoint_test_extension_rollback),
	KUNIT_CASE(tracepoint_test_allocation_failures),
	KUNIT_CASE(tracepoint_test_error_paths),
	KUNIT_CASE(tracepoint_test_builtin_iteration),
	KUNIT_CASE(tracepoint_test_concurrent),
	{}
};

static struct kunit_suite tracepoint_state_test_suite = {
	.name = "tracepoint-state",
	.test_cases = tracepoint_state_test_cases,
};

kunit_test_suite(tracepoint_state_test_suite);
