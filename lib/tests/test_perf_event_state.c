// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/perf_event.h>
#include <linux/perf-event-state-rust.h>
#include <linux/wait.h>

#define PERF_EVENT_TEST_WORKERS 4
#define PERF_EVENT_TEST_ITERATIONS 64
#define PERF_EVENT_TEST_WAIT (10 * HZ)
#define PERF_EVENT_TEST_READ_DELTA 10

static struct pmu perf_event_test_pmu;

static atomic_t perf_event_test_add_calls;
static atomic_t perf_event_test_del_calls;
static atomic_t perf_event_test_read_calls;
static atomic_t perf_event_test_filter_calls;
static atomic_t perf_event_test_add_failures;
static atomic_t perf_event_test_txn_starts;
static atomic_t perf_event_test_txn_commits;
static atomic_t perf_event_test_txn_cancels;
static atomic_t perf_event_test_txn_commit_failure;
static struct perf_event *perf_event_test_fail_add_event;

static int perf_event_test_event_init(struct perf_event *event)
{
	return 0;
}

static int perf_event_test_pmu_add(struct perf_event *event, int flags)
{
	atomic_inc(&perf_event_test_add_calls);

	if (event == READ_ONCE(perf_event_test_fail_add_event)) {
		atomic_inc(&perf_event_test_add_failures);
		return -EBUSY;
	}

	return 0;
}

static void perf_event_test_pmu_del(struct perf_event *event, int flags)
{
	atomic_inc(&perf_event_test_del_calls);
}

static void perf_event_test_pmu_start(struct perf_event *event, int flags)
{
}

static void perf_event_test_pmu_stop(struct perf_event *event, int flags)
{
}

static void perf_event_test_pmu_read(struct perf_event *event)
{
	local64_add(PERF_EVENT_TEST_READ_DELTA, &event->count);
	atomic_inc(&perf_event_test_read_calls);
}

static void perf_event_test_pmu_addr_filters_sync(struct perf_event *event)
{
	atomic_inc(&perf_event_test_filter_calls);
}

static void perf_event_test_pmu_start_txn(struct pmu *pmu,
					  unsigned int txn_flags)
{
	atomic_inc(&perf_event_test_txn_starts);
}

static int perf_event_test_pmu_commit_txn(struct pmu *pmu)
{
	atomic_inc(&perf_event_test_txn_commits);
	if (atomic_read(&perf_event_test_txn_commit_failure))
		return -EINVAL;
	return 0;
}

static void perf_event_test_pmu_cancel_txn(struct pmu *pmu)
{
	atomic_inc(&perf_event_test_txn_cancels);
}

static void perf_event_test_reset(void)
{
	atomic_set(&perf_event_test_add_calls, 0);
	atomic_set(&perf_event_test_del_calls, 0);
	atomic_set(&perf_event_test_read_calls, 0);
	atomic_set(&perf_event_test_filter_calls, 0);
	atomic_set(&perf_event_test_add_failures, 0);
	atomic_set(&perf_event_test_txn_starts, 0);
	atomic_set(&perf_event_test_txn_commits, 0);
	atomic_set(&perf_event_test_txn_cancels, 0);
	atomic_set(&perf_event_test_txn_commit_failure, 0);
	WRITE_ONCE(perf_event_test_fail_add_event, NULL);
	rust_perf_event_state_test_reset();
}

static void perf_event_test_inject_add_failure(struct perf_event *event)
{
	WRITE_ONCE(perf_event_test_fail_add_event, event);
}

static void perf_event_test_release_action(void *data)
{
	struct perf_event *event = data;

	perf_event_release_kernel(event);
}

static struct perf_event *perf_event_test_create(struct kunit *test,
						 bool disabled,
						 u64 sample_period,
						 bool inherit)
{
	struct perf_event_attr attr = {
		.type = perf_event_test_pmu.type,
		.size = sizeof(attr),
		.sample_period = sample_period,
		.disabled = disabled,
		.inherit = inherit,
	};
	struct perf_event *event;
	int ret;

	event = perf_event_create_kernel_counter(&attr, -1, current, NULL,
						 NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR(event));
	if (IS_ERR(event))
		return NULL;

	ret = kunit_add_action_or_reset(test, perf_event_test_release_action,
					event);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return NULL;

	return event;
}

static int perf_event_test_state(struct perf_event *event)
{
	return READ_ONCE(event->state);
}

static void perf_event_test_enable_disable(struct kunit *test)
{
	struct perf_event *event;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 0, false);
	if (!event)
		return;

	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(event->oncpu));

	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, smp_processor_id(), READ_ONCE(event->oncpu));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_calls), 0);

	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(event));

	WRITE_ONCE(event->pending_disable, 1);
	perf_event_disable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(event->oncpu));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(event->pending_disable));

	perf_event_disable(event);
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_del_calls), 0);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&perf_event_test_add_failures));
	KUNIT_EXPECT_EQ(test, 2,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_ENABLE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_DISABLE_ENTRY));
	KUNIT_EXPECT_GT(test,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_SCHEDULE_IN),
			0);
	KUNIT_EXPECT_GT(test,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_SCHEDULE_OUT),
			0);
}

static void perf_event_test_group_scheduling(struct kunit *test)
{
	struct perf_event *leader;
	struct perf_event *sibling;

	perf_event_test_reset();
	leader = perf_event_test_create(test, true, 0, false);
	if (!leader)
		return;
	sibling = perf_event_test_create(test, true, 0, false);
	if (!sibling)
		return;

	KUNIT_ASSERT_PTR_EQ(test, leader->ctx, sibling->ctx);
	rust_perf_event_state_test_group_sibling(leader, sibling);
	mutex_lock(&leader->ctx->mutex);
	raw_spin_lock_irq(&leader->ctx->lock);
	rust_perf_event_state_set_state(sibling, PERF_EVENT_STATE_INACTIVE);
	raw_spin_unlock_irq(&leader->ctx->lock);
	mutex_unlock(&leader->ctx->mutex);
	KUNIT_EXPECT_PTR_EQ(test, leader, sibling->group_leader);
	KUNIT_EXPECT_EQ(test, 1, leader->nr_siblings);
	KUNIT_EXPECT_TRUE(test, RB_EMPTY_NODE(&sibling->group_node));

	perf_event_test_inject_add_failure(sibling);
	perf_event_enable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(sibling));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(leader->oncpu));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(sibling->oncpu));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_calls), 0);
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_failures), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls) +
				atomic_read(&perf_event_test_add_failures));

	WRITE_ONCE(perf_event_test_fail_add_event, NULL);
	perf_event_disable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(sibling));

	perf_event_enable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(sibling));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_calls), 2);

	perf_event_disable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(sibling));
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls) +
				atomic_read(&perf_event_test_add_failures));

	atomic_set(&perf_event_test_txn_commit_failure, 1);
	perf_event_enable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(sibling));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(leader->oncpu));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(sibling->oncpu));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_txn_commits), 0);
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_txn_cancels), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls) +
				atomic_read(&perf_event_test_add_failures));

	atomic_set(&perf_event_test_txn_commit_failure, 0);
	perf_event_disable(leader);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(leader));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(sibling));
}

static void perf_event_test_refresh_validation(struct kunit *test)
{
	struct perf_event *event;
	struct perf_event *non_sampling;
	struct perf_event *inherited;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 1, false);
	if (!event)
		return;

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&event->event_limit));
	KUNIT_EXPECT_EQ(test, 0, perf_event_refresh(event, 3));
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&event->event_limit));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, 0, perf_event_refresh(event, 2));
	KUNIT_EXPECT_EQ(test, 5, atomic_read(&event->event_limit));

	non_sampling = perf_event_test_create(test, true, 0, false);
	if (!non_sampling)
		return;
	KUNIT_EXPECT_EQ(test, -EINVAL, perf_event_refresh(non_sampling, 1));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&non_sampling->event_limit));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(non_sampling));

	inherited = perf_event_test_create(test, true, 1, true);
	if (!inherited)
		return;
	KUNIT_EXPECT_EQ(test, -EINVAL, perf_event_refresh(inherited, 1));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&inherited->event_limit));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(inherited));
	KUNIT_EXPECT_EQ(test, 4,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_REFRESH_ENTRY));
}

static void perf_event_test_pause_reset(struct kunit *test)
{
	struct perf_event *event;
	u64 enabled;
	u64 running;
	u64 count;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 1, false);
	if (!event)
		return;

	perf_event_enable(event);
	count = perf_event_read_value(event, &enabled, &running);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA, count);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA,
			perf_event_pause(event, false));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA,
			local64_read(&event->count));

	count = perf_event_read_value(event, &enabled, &running);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA, count);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA,
			perf_event_pause(event, true));
	KUNIT_EXPECT_EQ(test, 0, local64_read(&event->count));
	KUNIT_EXPECT_EQ(test, 0, perf_event_pause(event, true));
	KUNIT_EXPECT_EQ(test, 3,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_PAUSE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_READ_ENTRY));
}

struct perf_event_test_child_link {
	struct perf_event *parent;
	struct perf_event *child;
};

static void perf_event_test_detach_child(void *data)
{
	struct perf_event_test_child_link *link = data;

	if (!link->child || !link->parent)
		return;

	mutex_lock(&link->parent->child_mutex);
	if (link->child->parent == link->parent) {
		list_del_init(&link->child->child_list);
		WRITE_ONCE(link->child->parent, NULL);
	}
	mutex_unlock(&link->parent->child_mutex);
}

static struct perf_event_test_child_link *
perf_event_test_link_child(struct kunit *test, struct perf_event *parent,
			   struct perf_event *child)
{
	struct perf_event_test_child_link *link;
	int ret;

	link = kunit_kzalloc(test, sizeof(*link), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, link);
	if (!link)
		return NULL;

	link->parent = parent;
	link->child = child;
	mutex_lock(&parent->child_mutex);
	child->parent = parent;
	list_add_tail(&child->child_list, &parent->child_list);
	mutex_unlock(&parent->child_mutex);

	ret = kunit_add_action_or_reset(test, perf_event_test_detach_child,
					link);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return NULL;

	return link;
}

static void perf_event_test_child_aggregation(struct kunit *test)
{
	struct perf_event *parent;
	struct perf_event *child;
	u64 enabled;
	u64 running;
	u64 count;

	perf_event_test_reset();
	parent = perf_event_test_create(test, true, 0, false);
	if (!parent)
		return;
	child = perf_event_test_create(test, true, 0, false);
	if (!child)
		return;

	perf_event_enable(parent);
	perf_event_enable(child);
	KUNIT_ASSERT_NOT_NULL(test,
			      perf_event_test_link_child(test, parent, child));

	atomic64_set(&parent->child_count, 5);
	atomic64_set(&parent->child_total_time_enabled, 7);
	atomic64_set(&parent->child_total_time_running, 3);

	count = perf_event_read_value(parent, &enabled, &running);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_READ_DELTA * 2 + 5, count);
	KUNIT_EXPECT_GE(test, enabled, 7);
	KUNIT_EXPECT_GE(test, running, 3);
	KUNIT_EXPECT_GE(test, atomic_read(&perf_event_test_read_calls), 2);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(parent));
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(child));
}

static void perf_event_test_addr_filters(struct kunit *test)
{
	struct perf_event *event;
	struct perf_event *parent;
	struct perf_event *child;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 0, false);
	if (!event)
		return;

	event->addr_filters_gen = 1;
	event->hw.addr_filters_gen = 0;
	perf_event_addr_filters_sync(event);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&perf_event_test_filter_calls));
	KUNIT_EXPECT_EQ(test, 1, event->hw.addr_filters_gen);

	perf_event_addr_filters_sync(event);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&perf_event_test_filter_calls));

	event->addr_filters_gen = 2;
	perf_event_addr_filters_sync(event);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&perf_event_test_filter_calls));
	KUNIT_EXPECT_EQ(test, 2, event->hw.addr_filters_gen);

	parent = perf_event_test_create(test, true, 0, false);
	if (!parent)
		return;
	child = perf_event_test_create(test, true, 0, false);
	if (!child)
		return;
	KUNIT_ASSERT_NOT_NULL(test,
			      perf_event_test_link_child(test, parent, child));

	child->addr_filters_gen = 7;
	child->hw.addr_filters_gen = 0;
	perf_event_addr_filters_sync(child);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&perf_event_test_filter_calls));
	KUNIT_EXPECT_EQ(test, 7, child->hw.addr_filters_gen);
	KUNIT_EXPECT_EQ(test, 4,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_FILTERS_ENTRY));
}

static void perf_event_test_add_failure(struct kunit *test)
{
	struct perf_event *event;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 0, false);
	if (!event)
		return;

	perf_event_test_inject_add_failure(event);
	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_INACTIVE,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, -1, READ_ONCE(event->oncpu));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_failures), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_add_failures));

	perf_event_disable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&perf_event_test_del_calls));

	WRITE_ONCE(perf_event_test_fail_add_event, NULL);
	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(event));
	perf_event_disable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_add_failures));
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls) +
				atomic_read(&perf_event_test_add_failures));
}

static void perf_event_test_error_recovery(struct kunit *test)
{
	struct perf_event *event;
	int adds;
	int dels;

	perf_event_test_reset();
	event = perf_event_test_create(test, true, 0, false);
	if (!event)
		return;

	mutex_lock(&event->ctx->mutex);
	raw_spin_lock_irq(&event->ctx->lock);
	rust_perf_event_state_set_state(event, PERF_EVENT_STATE_ERROR);
	raw_spin_unlock_irq(&event->ctx->lock);
	mutex_unlock(&event->ctx->mutex);

	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ACTIVE,
			perf_event_test_state(event));
	perf_event_disable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_OFF,
			perf_event_test_state(event));

	mutex_lock(&event->ctx->mutex);
	raw_spin_lock_irq(&event->ctx->lock);
	event->event_caps |= PERF_EV_CAP_SIBLING;
	rust_perf_event_state_set_state(event, PERF_EVENT_STATE_ERROR);
	raw_spin_unlock_irq(&event->ctx->lock);
	mutex_unlock(&event->ctx->mutex);

	adds = atomic_read(&perf_event_test_add_calls);
	dels = atomic_read(&perf_event_test_del_calls);
	perf_event_enable(event);
	KUNIT_EXPECT_EQ(test, PERF_EVENT_STATE_ERROR,
			perf_event_test_state(event));
	KUNIT_EXPECT_EQ(test, adds, atomic_read(&perf_event_test_add_calls));
	KUNIT_EXPECT_EQ(test, dels, atomic_read(&perf_event_test_del_calls));

	mutex_lock(&event->ctx->mutex);
	raw_spin_lock_irq(&event->ctx->lock);
	event->event_caps &= ~PERF_EV_CAP_SIBLING;
	rust_perf_event_state_set_state(event, PERF_EVENT_STATE_OFF);
	raw_spin_unlock_irq(&event->ctx->lock);
	mutex_unlock(&event->ctx->mutex);
}

struct perf_event_test_worker_context {
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

static int perf_event_test_worker(void *data)
{
	struct perf_event_test_worker_context *context = data;
	struct perf_event_attr attr = {
		.type = perf_event_test_pmu.type,
		.size = sizeof(attr),
		.sample_period = 1,
		.disabled = true,
	};
	struct perf_event *event;
	unsigned int iteration;

	event = perf_event_create_kernel_counter(&attr, -1, current, NULL,
						 NULL);
	if (IS_ERR(event)) {
		atomic_inc(context->errors);
		goto done;
	}

	for (iteration = 0; iteration < PERF_EVENT_TEST_ITERATIONS;
	     iteration++) {
		u64 count;
		u64 enabled;
		u64 running;

		perf_event_enable(event);
		if (perf_event_refresh(event, 1)) {
			atomic_inc(context->errors);
			break;
		}
		count = perf_event_read_value(event, &enabled, &running);
		if (count > PERF_EVENT_TEST_READ_DELTA) {
			atomic_inc(context->errors);
			break;
		}
		if (perf_event_pause(event, true) >
			    PERF_EVENT_TEST_READ_DELTA ||
		    local64_read(&event->count)) {
			atomic_inc(context->errors);
			break;
		}
		perf_event_disable(event);
		if (READ_ONCE(event->state) != PERF_EVENT_STATE_OFF) {
			atomic_inc(context->errors);
			break;
		}
	}

	perf_event_release_kernel(event);

done:
	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

struct perf_event_test_workers {
	struct task_struct *tasks[PERF_EVENT_TEST_WORKERS];
};

static void perf_event_test_stop_workers(void *data)
{
	struct perf_event_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < PERF_EVENT_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void perf_event_test_concurrent(struct kunit *test)
{
	struct perf_event_test_worker_context *contexts;
	struct perf_event_test_workers *workers;
	atomic_t done;
	atomic_t errors;
	unsigned long timeout;
	unsigned int index;
	int ret;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	perf_event_test_reset();
	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	if (!workers)
		return;
	contexts = kunit_kcalloc(test, PERF_EVENT_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	if (!contexts)
		return;

	ret = kunit_add_action_or_reset(test, perf_event_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return;

	atomic_set(&done, 0);
	atomic_set(&errors, 0);

	for (index = 0; index < PERF_EVENT_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(perf_event_test_worker,
						    &contexts[index],
						    "perf-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < PERF_EVENT_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      PERF_EVENT_TEST_WAIT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, PERF_EVENT_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, atomic_read(&perf_event_test_add_calls),
			atomic_read(&perf_event_test_del_calls));
	KUNIT_EXPECT_GT(test, atomic_read(&perf_event_test_add_calls), 0);
	KUNIT_EXPECT_GT(test,
			rust_perf_event_state_test_count(
				RUST_PERF_EVENT_STATE_TEST_ENABLE_TRANSITION),
			0);

	kunit_remove_action(test, perf_event_test_stop_workers, workers);
	perf_event_test_stop_workers(workers);
}

static int perf_event_state_test_suite_init(struct kunit_suite *suite)
{
	perf_event_test_pmu.event_init = perf_event_test_event_init;
	perf_event_test_pmu.add = perf_event_test_pmu_add;
	perf_event_test_pmu.del = perf_event_test_pmu_del;
	perf_event_test_pmu.start = perf_event_test_pmu_start;
	perf_event_test_pmu.stop = perf_event_test_pmu_stop;
	perf_event_test_pmu.read = perf_event_test_pmu_read;
	perf_event_test_pmu.addr_filters_sync =
		perf_event_test_pmu_addr_filters_sync;
	perf_event_test_pmu.start_txn = perf_event_test_pmu_start_txn;
	perf_event_test_pmu.commit_txn = perf_event_test_pmu_commit_txn;
	perf_event_test_pmu.cancel_txn = perf_event_test_pmu_cancel_txn;
	perf_event_test_pmu.nr_addr_filters = 1;
	perf_event_test_pmu.task_ctx_nr = perf_hw_context;
	perf_event_test_pmu.capabilities = PERF_PMU_CAP_NO_INTERRUPT;

	return perf_pmu_register(&perf_event_test_pmu, "perf_event_state_test",
				 -1);
}

static void perf_event_state_test_suite_exit(struct kunit_suite *suite)
{
	perf_pmu_unregister(&perf_event_test_pmu);
}

static struct kunit_case perf_event_state_test_cases[] = {
	KUNIT_CASE(perf_event_test_enable_disable),
	KUNIT_CASE(perf_event_test_group_scheduling),
	KUNIT_CASE(perf_event_test_refresh_validation),
	KUNIT_CASE(perf_event_test_pause_reset),
	KUNIT_CASE(perf_event_test_child_aggregation),
	KUNIT_CASE(perf_event_test_addr_filters),
	KUNIT_CASE(perf_event_test_add_failure),
	KUNIT_CASE(perf_event_test_error_recovery),
	KUNIT_CASE(perf_event_test_concurrent),
	{}
};

static struct kunit_suite perf_event_state_test_suite = {
	.name = "perf-event-state",
	.suite_init = perf_event_state_test_suite_init,
	.suite_exit = perf_event_state_test_suite_exit,
	.test_cases = perf_event_state_test_cases,
};

kunit_test_suite(perf_event_state_test_suite);
