// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/clocksource-suspend-state-rust.h>
#include <linux/clocksource.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/irqflags.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/sched.h>
#include <linux/smp.h>

#define CLOCKSOURCE_SUSPEND_TEST_SOURCES 5
#define CLOCKSOURCE_SUSPEND_TEST_WORKERS 4
#define CLOCKSOURCE_SUSPEND_TEST_ROUNDS 32
#define CLOCKSOURCE_SUSPEND_TEST_TIMEOUT (30 * HZ)

struct clocksource_suspend_state_test_fixture;

struct clocksource_suspend_state_test_source {
	struct clocksource cs;
	struct clocksource_suspend_state_test_fixture *fixture;
	unsigned int index;
	u64 read_value;
};

struct clocksource_suspend_state_test_fixture {
	struct clocksource_suspend_state_test_context context;
	struct clocksource_suspend_state_test_source
		sources[CLOCKSOURCE_SUSPEND_TEST_SOURCES];
	struct task_struct *owner;
	unsigned long irq_flags;
	bool irq_saved;
	bool current_owner;
};

enum clocksource_suspend_test_worker_stage {
	CLOCKSOURCE_SUSPEND_TEST_WORKER_READY,
	CLOCKSOURCE_SUSPEND_TEST_WORKER_ROUND,
	CLOCKSOURCE_SUSPEND_TEST_WORKER_COMPLETE,
};

struct clocksource_suspend_test_worker {
	struct completion started;
	struct completion done;
	struct completion *start_gate;
	struct clocksource_suspend_state_test_fixture *fixture;
	unsigned int index;
	unsigned int expected_cpu;
	atomic_t stage;
	atomic_t result;
	atomic_t loops;
	atomic_t errors;
	atomic_t cpu;
};

struct clocksource_suspend_test_workers {
	struct completion start_gate;
	struct clocksource_suspend_test_worker
		workers[CLOCKSOURCE_SUSPEND_TEST_WORKERS];
	struct task_struct *tasks[CLOCKSOURCE_SUSPEND_TEST_WORKERS];
	bool task_refs[CLOCKSOURCE_SUSPEND_TEST_WORKERS];
};

static const char *const
	clocksource_suspend_test_names[CLOCKSOURCE_SUSPEND_TEST_SOURCES] = {
		"clocksource-suspend-test-0", "clocksource-suspend-test-1",
		"clocksource-suspend-test-2", "clocksource-suspend-test-3",
		"clocksource-suspend-test-4",
	};

static const char *const
	clocksource_suspend_worker_names[CLOCKSOURCE_SUSPEND_TEST_WORKERS] = {
		"clocksource-suspend-worker-0",
		"clocksource-suspend-worker-1",
		"clocksource-suspend-worker-2",
		"clocksource-suspend-worker-3",
	};

static u64 clocksource_suspend_test_read(struct clocksource *cs)
{
	struct clocksource_suspend_state_test_source *source = container_of(
		cs, struct clocksource_suspend_state_test_source, cs);
	struct clocksource_suspend_state_test_context *ctx =
		&source->fixture->context;

	ctx->read_calls++;
	return READ_ONCE(source->read_value);
}

static int clocksource_suspend_test_enable(struct clocksource *cs)
{
	struct clocksource_suspend_state_test_source *source = container_of(
		cs, struct clocksource_suspend_state_test_source, cs);
	struct clocksource_suspend_state_test_context *ctx =
		&source->fixture->context;

	ctx->enable_calls++;
	return READ_ONCE(ctx->enable_result);
}

static void clocksource_suspend_test_disable(struct clocksource *cs)
{
	struct clocksource_suspend_state_test_source *source = container_of(
		cs, struct clocksource_suspend_state_test_source, cs);
	struct clocksource_suspend_state_test_context *ctx =
		&source->fixture->context;

	ctx->disable_calls++;
}

static void clocksource_suspend_test_suspend(struct clocksource *cs)
{
	struct clocksource_suspend_state_test_source *source = container_of(
		cs, struct clocksource_suspend_state_test_source, cs);
	struct clocksource_suspend_state_test_context *ctx =
		&source->fixture->context;
	unsigned int index = ctx->suspend_calls;

	if (index < ARRAY_SIZE(ctx->suspend_order))
		ctx->suspend_order[index] = source->index;
	ctx->suspend_calls = index + 1;
}

static void clocksource_suspend_test_resume(struct clocksource *cs)
{
	struct clocksource_suspend_state_test_source *source = container_of(
		cs, struct clocksource_suspend_state_test_source, cs);
	struct clocksource_suspend_state_test_context *ctx =
		&source->fixture->context;
	unsigned int index = ctx->resume_calls;

	if (index < ARRAY_SIZE(ctx->resume_order))
		ctx->resume_order[index] = source->index;
	ctx->resume_calls = index + 1;
}

static void clocksource_suspend_test_clear_observations(
	struct clocksource_suspend_state_test_fixture *fixture)
{
	clocksource_suspend_state_test_clear_counts(&fixture->context);
#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	rust_clocksource_suspend_state_test_reset();
#endif
}

static void clocksource_suspend_test_reset(
	struct clocksource_suspend_state_test_fixture *fixture)
{
	struct clocksource_suspend_state_test_context *ctx = &fixture->context;

	clocksource_suspend_test_clear_observations(fixture);
	WRITE_ONCE(ctx->suspend_clocksource, NULL);
	WRITE_ONCE(ctx->suspend_start, 0);
	WRITE_ONCE(ctx->converted_nsecs, 0);
	WRITE_ONCE(ctx->enable_result, false);
}

static void clocksource_suspend_test_source_init(
	struct clocksource_suspend_state_test_fixture *fixture,
	unsigned int index)
{
	struct clocksource_suspend_state_test_source *source =
		&fixture->sources[index];
	struct clocksource *cs = &source->cs;

	source->fixture = fixture;
	source->index = index;
	source->read_value = 0;
	cs->name = clocksource_suspend_test_names[index];
	cs->rating = (index + 1) * 100;
	cs->flags = CLOCK_SOURCE_SUSPEND_NONSTOP;
	cs->read = clocksource_suspend_test_read;
	INIT_LIST_HEAD(&cs->list);
}

static void clocksource_suspend_test_finish(void *data)
{
	struct clocksource_suspend_state_test_fixture *fixture = data;

	if (fixture->current_owner) {
		clocksource_suspend_state_test_clear_owner(fixture->owner);
		fixture->current_owner = false;
	}
	if (fixture->irq_saved) {
		clocksource_suspend_state_test_detach(&fixture->context);
		local_irq_restore(fixture->irq_flags);
		fixture->irq_saved = false;
	}
}

static struct clocksource_suspend_state_test_fixture *
clocksource_suspend_test_prepare(struct kunit *test, bool add_current)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;
	unsigned int index;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_SOURCES; index++)
		clocksource_suspend_test_source_init(fixture, index);

	ret = kunit_add_action_or_reset(test, clocksource_suspend_test_finish,
					fixture);
	KUNIT_ASSERT_EQ(test, 0, ret);

	local_irq_save(fixture->irq_flags);
	fixture->irq_saved = true;
	clocksource_suspend_state_test_attach(&fixture->context);
	ctx = &fixture->context;
	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_SOURCES; index++)
		list_add_tail(&fixture->sources[index].cs.list, &ctx->list);
	if (add_current) {
		clocksource_suspend_state_test_add_owner(current);
		fixture->owner = current;
		fixture->current_owner = true;
	}
	clocksource_suspend_test_reset(fixture);
	return fixture;
}

static void clocksource_suspend_test_cleanup(
	struct kunit *test,
	struct clocksource_suspend_state_test_fixture *fixture)
{
	clocksource_suspend_test_finish(fixture);
	kunit_remove_action(test, clocksource_suspend_test_finish, fixture);
}

static void clocksource_suspend_state_test_selection(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;

	fixture = clocksource_suspend_test_prepare(test, true);
	ctx = &fixture->context;

	fixture->sources[0].cs.rating = 900;
	fixture->sources[0].cs.flags = 0;
	fixture->sources[1].cs.rating = 200;
	fixture->sources[2].cs.rating = 400;
	fixture->sources[3].cs.rating = 300;
	fixture->sources[3].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[3].cs.resume = clocksource_suspend_test_resume;
	fixture->sources[4].cs.rating = 100;

	clocksource_suspend_state_test_suspend_select(false);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[2].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 1, ctx->nonstop_warning_calls);
	KUNIT_EXPECT_TRUE(test, clocksource_suspend_state_test_is_suspend(
					&fixture->sources[2].cs));
	KUNIT_EXPECT_FALSE(test, clocksource_suspend_state_test_is_suspend(
					 &fixture->sources[1].cs));

	fixture->sources[1].cs.rating = 600;
	clocksource_suspend_state_test_select_one(&fixture->sources[1].cs);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[1].cs,
			    ctx->suspend_clocksource);

	clocksource_suspend_state_test_suspend_select(true);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[2].cs,
			    ctx->suspend_clocksource);

	ctx->suspend_clocksource = &fixture->sources[4].cs;
	for (unsigned int index = 0; index < CLOCKSOURCE_SUSPEND_TEST_SOURCES;
	     index++)
		fixture->sources[index].cs.flags = 0;
	clocksource_suspend_state_test_suspend_select(true);
	KUNIT_EXPECT_NULL(test, ctx->suspend_clocksource);

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_IS_SUSPEND,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ONE,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ALL,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static void clocksource_suspend_state_test_enable_rollout(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;

	fixture = clocksource_suspend_test_prepare(test, true);
	ctx = &fixture->context;

	fixture->sources[0].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[0].cs.resume = clocksource_suspend_test_resume;
	clocksource_suspend_state_test_select_one(&fixture->sources[0].cs);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[0].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 1, ctx->nonstop_warning_calls);

	clocksource_suspend_test_reset(fixture);
	fixture->sources[0].cs.suspend = NULL;
	fixture->sources[0].cs.resume = NULL;
	clocksource_suspend_state_test_select_one(&fixture->sources[0].cs);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[0].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 0, ctx->nonstop_warning_calls);

	clocksource_suspend_test_reset(fixture);
	ctx->suspend_clocksource = &fixture->sources[2].cs;
	fixture->sources[2].cs.enable = clocksource_suspend_test_enable;
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;
	fixture->sources[2].read_value = 222;
	ctx->suspend_start = 55;
	ctx->enable_result = true;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_warning_calls);
	KUNIT_EXPECT_EQ(test, 55, READ_ONCE(ctx->suspend_start));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->enable_result = false;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->enable_warning_calls);
	KUNIT_EXPECT_EQ(test, 222, READ_ONCE(ctx->suspend_start));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_clocksource = &fixture->sources[3].cs;
	fixture->sources[3].read_value = 333;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 0, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 333, READ_ONCE(ctx->suspend_start));

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_START,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static void clocksource_suspend_state_test_timing(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;
	u64 elapsed;

	fixture = clocksource_suspend_test_prepare(test, true);
	ctx = &fixture->context;
	fixture->sources[2].cs.enable = clocksource_suspend_test_enable;
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;

	ctx->suspend_clocksource = &fixture->sources[2].cs;
	clocksource_start_suspend_timing(&fixture->sources[2].cs, 123);
	KUNIT_EXPECT_EQ(test, 0, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 123, READ_ONCE(ctx->suspend_start));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->enable_result = false;
	fixture->sources[2].read_value = 200;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 200, READ_ONCE(ctx->suspend_start));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_start = 100;
	ctx->converted_nsecs = 321;
	elapsed = clocksource_stop_suspend_timing(&fixture->sources[2].cs, 120);
	KUNIT_EXPECT_EQ(test, 321, elapsed);
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_start = 100;
	fixture->sources[2].read_value = 130;
	ctx->converted_nsecs = 444;
	elapsed = clocksource_stop_suspend_timing(&fixture->sources[0].cs, 0);
	KUNIT_EXPECT_EQ(test, 444, elapsed);
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->disable_calls);

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_start = 130;
	fixture->sources[2].read_value = 130;
	KUNIT_EXPECT_EQ(test, 0,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->disable_calls);

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_start = 130;
	fixture->sources[2].read_value = 129;
	KUNIT_EXPECT_EQ(test, 0,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->disable_calls);

	clocksource_suspend_test_clear_observations(fixture);
	fixture->sources[2].cs.disable = NULL;
	ctx->suspend_start = 100;
	fixture->sources[2].read_value = 200;
	ctx->converted_nsecs = 555;
	KUNIT_EXPECT_EQ(test, 555,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);

	clocksource_suspend_test_clear_observations(fixture);
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;
	ctx->suspend_start = 1;
	fixture->sources[2].read_value = 2;
	ctx->converted_nsecs = U64_MAX;
	KUNIT_EXPECT_EQ(test, U64_MAX,
			clocksource_stop_suspend_timing(&fixture->sources[2].cs,
							2));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_start = U64_MAX;
	fixture->sources[2].read_value = 0;
	KUNIT_EXPECT_EQ(test, 0,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));

	clocksource_suspend_test_clear_observations(fixture);
	ctx->suspend_clocksource = NULL;
	ctx->suspend_start = 77;
	fixture->sources[2].read_value = 400;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 88);
	KUNIT_EXPECT_EQ(test, 77, READ_ONCE(ctx->suspend_start));
	KUNIT_EXPECT_EQ(test, 0,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_START,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_STOP,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static void clocksource_suspend_state_test_callbacks(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;
	unsigned int index;

	fixture = clocksource_suspend_test_prepare(test, true);
	ctx = &fixture->context;

	fixture->sources[1].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[3].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[4].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[0].cs.resume = clocksource_suspend_test_resume;
	fixture->sources[2].cs.resume = clocksource_suspend_test_resume;
	fixture->sources[4].cs.resume = clocksource_suspend_test_resume;

	clocksource_suspend();
	KUNIT_EXPECT_EQ(test, 3, ctx->suspend_calls);
	KUNIT_EXPECT_EQ(test, 4, ctx->suspend_order[0]);
	KUNIT_EXPECT_EQ(test, 3, ctx->suspend_order[1]);
	KUNIT_EXPECT_EQ(test, 1, ctx->suspend_order[2]);
	KUNIT_EXPECT_EQ(test, 0, ctx->resume_calls);

	clocksource_resume();
	KUNIT_EXPECT_EQ(test, 3, ctx->resume_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->resume_order[0]);
	KUNIT_EXPECT_EQ(test, 2, ctx->resume_order[1]);
	KUNIT_EXPECT_EQ(test, 4, ctx->resume_order[2]);
	KUNIT_EXPECT_EQ(test, 1, ctx->watchdog_calls);

	clocksource_suspend_test_clear_observations(fixture);
	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_SOURCES; index++) {
		fixture->sources[index].cs.suspend = NULL;
		fixture->sources[index].cs.resume = NULL;
	}
	clocksource_suspend();
	KUNIT_EXPECT_EQ(test, 0, ctx->suspend_calls);
	clocksource_resume();
	KUNIT_EXPECT_EQ(test, 0, ctx->resume_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->watchdog_calls);

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SUSPEND,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_RESUME,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static void clocksource_suspend_state_test_failure_recovery(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;

	fixture = clocksource_suspend_test_prepare(test, true);
	ctx = &fixture->context;
	fixture->sources[2].cs.enable = clocksource_suspend_test_enable;
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;
	fixture->sources[2].read_value = 300;
	ctx->suspend_clocksource = &fixture->sources[2].cs;
	ctx->suspend_start = 42;
	ctx->enable_result = true;
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 42, READ_ONCE(ctx->suspend_start));
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_warning_calls);

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	clocksource_suspend_test_reset(fixture);
	fixture->sources[1].cs.rating = 900;
	ctx->suspend_clocksource = &fixture->sources[4].cs;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SELECT_ONE);
	clocksource_suspend_state_test_select_one(&fixture->sources[1].cs);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[4].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ONE,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ONE,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_state_test_select_one(&fixture->sources[1].cs);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[1].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());

	clocksource_suspend_test_reset(fixture);
	fixture->sources[1].cs.rating = 200;
	ctx->suspend_clocksource = &fixture->sources[4].cs;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SELECT_ALL_AFTER_MUTATION);
	clocksource_suspend_state_test_suspend_select(true);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[4].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ALL,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ALL,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_state_test_suspend_select(true);
	KUNIT_EXPECT_PTR_EQ(test, &fixture->sources[3].cs,
			    ctx->suspend_clocksource);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());

	clocksource_suspend_test_reset(fixture);
	fixture->sources[2].cs.enable = clocksource_suspend_test_enable;
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;
	fixture->sources[2].read_value = 999;
	ctx->suspend_clocksource = &fixture->sources[2].cs;
	ctx->suspend_start = 55;
	ctx->enable_result = false;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_START_AFTER_ENABLE);
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 55, READ_ONCE(ctx->suspend_start));
	KUNIT_EXPECT_EQ(test, 1, ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_START,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_START,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_test_clear_observations(fixture);
	clocksource_start_suspend_timing(&fixture->sources[0].cs, 99);
	KUNIT_EXPECT_EQ(test, 999, READ_ONCE(ctx->suspend_start));
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());

	clocksource_suspend_test_reset(fixture);
	fixture->sources[2].cs.disable = clocksource_suspend_test_disable;
	fixture->sources[2].read_value = 50;
	ctx->suspend_clocksource = &fixture->sources[2].cs;
	ctx->suspend_start = 10;
	ctx->converted_nsecs = 777;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_STOP_BEFORE_DISABLE);
	KUNIT_EXPECT_EQ(test, 0,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 1, ctx->read_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_STOP,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_STOP,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_test_clear_observations(fixture);
	KUNIT_EXPECT_EQ(test, 777,
			clocksource_stop_suspend_timing(&fixture->sources[0].cs,
							0));
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());

	clocksource_suspend_test_reset(fixture);
	fixture->sources[1].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[3].cs.suspend = clocksource_suspend_test_suspend;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SUSPEND_BEFORE_CALLBACK);
	clocksource_suspend();
	KUNIT_EXPECT_EQ(test, 0, ctx->suspend_calls);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SUSPEND,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SUSPEND,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_test_clear_observations(fixture);
	clocksource_suspend();
	KUNIT_EXPECT_EQ(test, 2, ctx->suspend_calls);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());

	clocksource_suspend_test_reset(fixture);
	fixture->sources[0].cs.resume = clocksource_suspend_test_resume;
	fixture->sources[2].cs.resume = clocksource_suspend_test_resume;
	rust_clocksource_suspend_state_test_fail_next(
		CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_RESUME_BEFORE_CALLBACK);
	clocksource_resume();
	KUNIT_EXPECT_EQ(test, 0, ctx->resume_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->watchdog_calls);
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_RESUME,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_clocksource_suspend_state_test_count(
				CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_RESUME,
				CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK));
	rust_clocksource_suspend_state_test_reset();
	clocksource_suspend_test_clear_observations(fixture);
	clocksource_resume();
	KUNIT_EXPECT_EQ(test, 2, ctx->resume_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->watchdog_calls);
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static int clocksource_suspend_test_worker_round(
	struct clocksource_suspend_state_test_fixture *fixture)
{
	struct clocksource_suspend_state_test_context *ctx = &fixture->context;
	struct clocksource_suspend_state_test_source *source0 =
		&fixture->sources[0];
	struct clocksource_suspend_state_test_source *source3 =
		&fixture->sources[3];
	struct clocksource_suspend_state_test_source *source4 =
		&fixture->sources[4];
	unsigned int before;
	unsigned int read_before;
	int ret = 0;

	raw_spin_lock(&ctx->lock);
	WRITE_ONCE(ctx->suspend_clocksource, &source0->cs);
	clocksource_suspend_state_test_suspend_select(false);
	if (ctx->suspend_clocksource != &source4->cs ||
	    !clocksource_suspend_state_test_is_suspend(&source4->cs) ||
	    clocksource_suspend_state_test_is_suspend(&source3->cs)) {
		ret = -EINVAL;
		goto out;
	}

	before = ctx->enable_calls;
	read_before = ctx->read_calls;
	WRITE_ONCE(ctx->suspend_clocksource, &source4->cs);
	WRITE_ONCE(ctx->suspend_start, 0);
	WRITE_ONCE(ctx->enable_result, false);
	WRITE_ONCE(source4->read_value, 40);
	clocksource_start_suspend_timing(&source0->cs, 0);
	if (READ_ONCE(ctx->suspend_start) != 40 ||
	    ctx->enable_calls != before + 1 ||
	    ctx->read_calls != read_before + 1) {
		ret = -EINVAL;
		goto out;
	}

	before = ctx->disable_calls;
	read_before = ctx->read_calls;
	WRITE_ONCE(source4->read_value, 50);
	WRITE_ONCE(ctx->converted_nsecs, 99);
	if (clocksource_stop_suspend_timing(&source0->cs, 0) != 99 ||
	    ctx->read_calls != read_before + 1 ||
	    ctx->disable_calls != before + 1) {
		ret = -EINVAL;
		goto out;
	}

	before = ctx->suspend_calls;
	clocksource_suspend();
	if (ctx->suspend_calls != before + 1)
		ret = -EINVAL;
	before = ctx->resume_calls;
	clocksource_resume();
	if (ctx->resume_calls != before + 1)
		ret = -EINVAL;

	WRITE_ONCE(ctx->suspend_clocksource, &source4->cs);
	clocksource_suspend_state_test_suspend_select(true);
	if (ctx->suspend_clocksource != &source3->cs)
		ret = -EINVAL;
out:
	raw_spin_unlock(&ctx->lock);
	return ret;
}

static int clocksource_suspend_test_worker(void *data)
{
	struct clocksource_suspend_test_worker *worker = data;
	unsigned long flags;
	unsigned int round;
	int ret = 0;
	int cpu;

	atomic_set(&worker->stage, CLOCKSOURCE_SUSPEND_TEST_WORKER_READY);
	complete(&worker->started);
	wait_for_completion(worker->start_gate);

	local_irq_save(flags);
	cpu = smp_processor_id();
	atomic_set(&worker->cpu, cpu);
	if (cpu != worker->expected_cpu) {
		atomic_set(&worker->errors, 1);
		atomic_set(&worker->result, -EINVAL);
		ret = -EINVAL;
		goto out;
	}

	for (round = 0; round < CLOCKSOURCE_SUSPEND_TEST_ROUNDS; round++) {
		atomic_set(&worker->stage,
			   CLOCKSOURCE_SUSPEND_TEST_WORKER_ROUND);
		ret = clocksource_suspend_test_worker_round(worker->fixture);
		if (ret) {
			atomic_set(&worker->errors, 1);
			atomic_set(&worker->result, ret);
			break;
		}
		atomic_inc(&worker->loops);
	}
	if (!ret) {
		atomic_set(&worker->stage,
			   CLOCKSOURCE_SUSPEND_TEST_WORKER_COMPLETE);
		atomic_set(&worker->result, 0);
	}
out:
	local_irq_restore(flags);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return ret;
}

static void clocksource_suspend_test_stop_workers(void *data)
{
	struct clocksource_suspend_test_workers *workers = data;
	unsigned int index;
	struct task_struct *task;

	complete_all(&workers->start_gate);
	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_WORKERS; index++) {
		if (!workers->task_refs[index])
			continue;
		task = workers->tasks[index];
		kthread_stop(task);
		clocksource_suspend_state_test_clear_owner(task);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void
clocksource_suspend_state_test_concurrent_four_workers(struct kunit *test)
{
	struct clocksource_suspend_state_test_fixture *fixture;
	struct clocksource_suspend_state_test_context *ctx;
	struct clocksource_suspend_test_workers *workers;
	struct task_struct *task;
	unsigned int index;
	int ret;

	if (num_online_cpus() < CLOCKSOURCE_SUSPEND_TEST_WORKERS)
		kunit_skip(test,
			   "four-worker concurrency requires four online CPUs");

	fixture = clocksource_suspend_test_prepare(test, false);
	ctx = &fixture->context;
	fixture->sources[4].cs.enable = clocksource_suspend_test_enable;
	fixture->sources[4].cs.disable = clocksource_suspend_test_disable;
	fixture->sources[4].cs.suspend = clocksource_suspend_test_suspend;
	fixture->sources[4].cs.resume = clocksource_suspend_test_resume;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->start_gate);
	ret = kunit_add_action_or_reset(
		test, clocksource_suspend_test_stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_WORKERS; index++) {
		struct clocksource_suspend_test_worker *worker =
			&workers->workers[index];

		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->start_gate = &workers->start_gate;
		worker->fixture = fixture;
		worker->index = index;
		worker->expected_cpu = index % num_online_cpus();
		atomic_set(&worker->stage,
			   CLOCKSOURCE_SUSPEND_TEST_WORKER_READY);
		atomic_set(&worker->result, 0);
		atomic_set(&worker->loops, 0);
		atomic_set(&worker->errors, 0);
		atomic_set(&worker->cpu, -1);
		task = kthread_create_on_cpu(
			clocksource_suspend_test_worker, worker,
			worker->expected_cpu,
			clocksource_suspend_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
		clocksource_suspend_state_test_add_owner(task);
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	}

	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_WORKERS; index++)
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(
					&workers->workers[index].started,
					CLOCKSOURCE_SUSPEND_TEST_TIMEOUT),
				0);
	complete_all(&workers->start_gate);

	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_WORKERS; index++) {
		struct clocksource_suspend_test_worker *worker =
			&workers->workers[index];

		if (!wait_for_completion_timeout(
			    &worker->done, CLOCKSOURCE_SUSPEND_TEST_TIMEOUT)) {
			KUNIT_FAIL(
				test,
				"worker %u timed out at stage %d with result %d after %d rounds and %d errors\n",
				index, atomic_read(&worker->stage),
				atomic_read(&worker->result),
				atomic_read(&worker->loops),
				atomic_read(&worker->errors));
			return;
		}
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker->errors));
		KUNIT_EXPECT_EQ(test, CLOCKSOURCE_SUSPEND_TEST_ROUNDS,
				atomic_read(&worker->loops));
		KUNIT_EXPECT_EQ(test, CLOCKSOURCE_SUSPEND_TEST_WORKER_COMPLETE,
				atomic_read(&worker->stage));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker->result));
		KUNIT_EXPECT_EQ(test, worker->expected_cpu,
				atomic_read(&worker->cpu));
	}

	for (index = 0; index < CLOCKSOURCE_SUSPEND_TEST_WORKERS; index++) {
		task = workers->tasks[index];
		ret = kthread_stop(task);
		clocksource_suspend_state_test_clear_owner(task);
		put_task_struct(task);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	kunit_remove_action(test, clocksource_suspend_test_stop_workers,
			    workers);

	KUNIT_EXPECT_EQ(test,
			CLOCKSOURCE_SUSPEND_TEST_WORKERS *
				CLOCKSOURCE_SUSPEND_TEST_ROUNDS,
			ctx->enable_calls);
	KUNIT_EXPECT_EQ(test, ctx->enable_calls, ctx->disable_calls);
	KUNIT_EXPECT_EQ(test, ctx->enable_calls, ctx->suspend_calls);
	KUNIT_EXPECT_EQ(test, ctx->enable_calls, ctx->resume_calls);
	KUNIT_EXPECT_EQ(test, ctx->enable_calls, ctx->watchdog_calls);
	KUNIT_EXPECT_EQ(test, ctx->enable_calls * 2, ctx->read_calls);

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE
	KUNIT_EXPECT_EQ(test, 0,
			rust_clocksource_suspend_state_test_failure_count());
#endif
	clocksource_suspend_test_cleanup(test, fixture);
}

static struct kunit_case clocksource_suspend_state_test_cases[] = {
	KUNIT_CASE(clocksource_suspend_state_test_selection),
	KUNIT_CASE(clocksource_suspend_state_test_enable_rollout),
	KUNIT_CASE(clocksource_suspend_state_test_timing),
	KUNIT_CASE(clocksource_suspend_state_test_callbacks),
	KUNIT_CASE(clocksource_suspend_state_test_failure_recovery),
	KUNIT_CASE(clocksource_suspend_state_test_concurrent_four_workers),
	{}
};

static struct kunit_suite clocksource_suspend_state_test_suite = {
	.name = "clocksource_suspend_state",
	.test_cases = clocksource_suspend_state_test_cases,
};

kunit_test_suite(clocksource_suspend_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for clocksource suspend state");
MODULE_LICENSE("GPL");
