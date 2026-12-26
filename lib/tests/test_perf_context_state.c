// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mutex.h>
#include <linux/perf-context-state-rust.h>
#include <linux/perf_event.h>
#include <linux/percpu.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/slab.h>

#define PERF_CONTEXT_TEST_WORKERS 4
#define PERF_CONTEXT_TEST_ROUNDS 32
#define PERF_CONTEXT_TEST_TIMEOUT (20 * HZ)

static struct pmu perf_context_test_pmu;

static int perf_context_test_event_init(struct perf_event *event)
{
	return 0;
}

static int perf_context_test_pmu_add(struct perf_event *event, int flags)
{
	return 0;
}

static void perf_context_test_pmu_del(struct perf_event *event, int flags)
{
}

static void perf_context_test_pmu_start(struct perf_event *event, int flags)
{
}

static void perf_context_test_pmu_stop(struct perf_event *event, int flags)
{
}

static void perf_context_test_pmu_read(struct perf_event *event)
{
}

static void perf_context_test_drain_rcu(void)
{
	perf_context_state_test_rcu_barrier();
}

static struct perf_event *perf_context_test_create_event(bool inherit,
							 bool pinned)
{
	struct perf_event_attr attr = {
		.type = perf_context_test_pmu.type,
		.size = sizeof(attr),
		.disabled = true,
		.inherit = inherit,
		.pinned = pinned,
	};

	return perf_event_create_kernel_counter(&attr, -1, current, NULL, NULL);
}

static void perf_context_test_context_init_and_refs(struct kunit *test)
{
	struct perf_event_context *ctx;
	struct task_struct *task;

	ctx = kzalloc_obj(*ctx, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	if (!ctx)
		return;

	perf_context_state_test_context_init(ctx);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));
	KUNIT_EXPECT_TRUE(
		test, perf_context_state_test_context_lists_initialized(ctx));
	perf_context_state_test_get_context(ctx);
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(ctx));
	perf_context_state_test_put_context(ctx);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));
	perf_context_state_test_context_free(ctx);

	task = perf_context_state_test_task_create();
	KUNIT_ASSERT_NOT_NULL(test, task);
	if (!task)
		return;

	ctx = perf_context_state_test_context_alloc(task);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	if (ctx) {
		KUNIT_EXPECT_EQ(test, 1U,
				perf_context_state_test_refcount(ctx));
		KUNIT_EXPECT_EQ(test,
				PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS + 1,
				perf_context_state_test_task_refcount(task));
		KUNIT_EXPECT_PTR_EQ(test, task,
				    perf_context_state_test_context_task(ctx));
		KUNIT_EXPECT_TRUE(
			test,
			perf_context_state_test_context_lists_initialized(ctx));
		perf_context_state_test_put_context(ctx);
		perf_context_test_drain_rcu();
		KUNIT_EXPECT_EQ(test,
				PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS,
				perf_context_state_test_task_refcount(task));
	}

	perf_context_state_test_task_destroy(task);
}

static void perf_context_test_lock_and_clone(struct kunit *test)
{
	struct perf_event_context *first;
	struct perf_event_context *second;
	struct perf_event_context *parent;
	struct perf_event *event;
	unsigned long flags;

	first = kzalloc_obj(*first, GFP_KERNEL);
	second = kzalloc_obj(*second, GFP_KERNEL);
	event = perf_context_state_test_event_alloc(NULL, -1);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_ASSERT_NOT_NULL(test, event);
	if (!first || !second || !event)
		goto out;

	perf_context_state_test_context_init(first);
	perf_context_state_test_context_init(second);
	perf_context_state_test_set_event_context(event, first);

	KUNIT_EXPECT_PTR_EQ(test, first,
			    perf_context_state_test_ctx_lock_nested(event, 1));
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(first));
	perf_context_state_test_ctx_unlock(event, first);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(first));

	perf_context_state_test_attach_parent_context(second, first, 7);
	second->generation = 7;
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(first));
	raw_spin_lock_irqsave(&second->lock, flags);
	parent = perf_context_state_test_unclone_context(second);
	raw_spin_unlock_irqrestore(&second->lock, flags);
	KUNIT_EXPECT_PTR_EQ(test, first, parent);
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    perf_context_state_test_context_parent(second));
	KUNIT_EXPECT_EQ(test, 8ULL, perf_context_state_test_generation(second));
	perf_context_state_test_put_context(parent);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(first));

	perf_context_state_test_set_event_context(event, second);
	KUNIT_EXPECT_PTR_EQ(test, second,
			    perf_context_state_test_ctx_lock_nested(event, 1));
	perf_context_state_test_ctx_unlock(event, second);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(second));

out:
	if (event)
		perf_context_state_test_event_free(event);
	if (first)
		perf_context_state_test_context_free(first);
	if (first && second)
		perf_context_state_test_context_free(second);
}

static void perf_context_test_task_pin_and_free(struct kunit *test)
{
	struct task_struct *task;
	struct perf_event_context *ctx;
	struct perf_event_context *pin;

	task = perf_context_state_test_task_create();
	KUNIT_ASSERT_NOT_NULL(test, task);
	if (!task)
		return;

	ctx = perf_context_state_test_context_alloc(task);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	if (!ctx) {
		perf_context_state_test_task_destroy(task);
		return;
	}

	perf_context_state_test_attach_task_context(task, ctx);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));
	KUNIT_EXPECT_EQ(test, PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS + 1,
			perf_context_state_test_task_refcount(task));
	KUNIT_EXPECT_FALSE(test,
			   perf_context_state_test_task_ctx_is_null(task));

	pin = perf_context_state_test_pin_task_context(task);
	KUNIT_EXPECT_PTR_EQ(test, ctx, pin);
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(ctx));
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_pin_count(ctx));
	perf_context_state_test_get_context(pin);
	KUNIT_EXPECT_EQ(test, 3U, perf_context_state_test_refcount(ctx));
	perf_context_state_test_unpin_context(pin);
	KUNIT_EXPECT_EQ(test, 0U, perf_context_state_test_pin_count(ctx));
	perf_context_state_test_put_context(pin);
	perf_context_state_test_put_context(ctx);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));

	perf_context_state_test_free_task(task);
	perf_context_test_drain_rcu();
	KUNIT_EXPECT_TRUE(test, perf_context_state_test_task_ctx_is_null(task));
	KUNIT_EXPECT_EQ(test, PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS,
			perf_context_state_test_task_refcount(task));
	perf_context_state_test_task_destroy(task);
}

static void perf_context_test_pmu_lifecycle(struct kunit *test)
{
	struct perf_event_context *ctx;
	struct perf_event_context *cpu_ctx;
	struct perf_event *event;
	struct perf_event_pmu_context *epc;
	struct perf_cpu_pmu_context *cpc;
	struct perf_cpu_pmu_context **percpu_cpc;
	struct pmu task_pmu = { .type = 0x5100 };
	struct pmu cpu_pmu = { .type = 0x5101 };
	int cpu = smp_processor_id();

	ctx = kzalloc_obj(*ctx, GFP_KERNEL);
	cpu_ctx = kzalloc_obj(*cpu_ctx, GFP_KERNEL);
	event = perf_context_state_test_event_alloc(NULL, cpu);
	cpc = kzalloc_obj(*cpc, GFP_KERNEL);
	percpu_cpc = alloc_percpu(struct perf_cpu_pmu_context *);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_ASSERT_NOT_NULL(test, cpu_ctx);
	KUNIT_ASSERT_NOT_NULL(test, event);
	KUNIT_ASSERT_NOT_NULL(test, cpc);
	KUNIT_ASSERT_NOT_NULL(test, percpu_cpc);
	if (!ctx || !cpu_ctx || !event || !cpc || !percpu_cpc)
		goto out;

	perf_context_state_test_context_init(ctx);
	ctx->task = perf_context_state_test_task_tombstone();
	perf_context_state_test_context_init(cpu_ctx);
	perf_context_state_test_set_event_cpu(event, 0);

	epc = perf_context_state_test_find_get_pmu_context(&task_pmu, ctx,
							   event);
	KUNIT_ASSERT_FALSE(test, IS_ERR(epc));
	if (IS_ERR(epc))
		goto out;

	KUNIT_EXPECT_EQ(test, 1ULL,
			perf_context_state_test_pmu_ctx_refcount(epc));
	KUNIT_EXPECT_TRUE(test,
			  perf_context_state_test_pmu_ctx_has_context(epc));
	KUNIT_EXPECT_TRUE(test, perf_context_state_test_pmu_ctx_in_list(epc));
	KUNIT_EXPECT_FALSE(test, perf_context_state_test_pmu_ctx_embedded(epc));
	perf_context_state_test_put_pmu_context(epc);
	perf_context_test_drain_rcu();

	cpc->epc.pmu = &cpu_pmu;
	cpc->epc.ctx = NULL;
	INIT_LIST_HEAD(&cpc->epc.pmu_ctx_entry);
	INIT_LIST_HEAD(&cpc->epc.pinned_active);
	INIT_LIST_HEAD(&cpc->epc.flexible_active);
	cpu_pmu.cpu_pmu_context = percpu_cpc;
	*per_cpu_ptr(percpu_cpc, 0) = cpc;

	epc = perf_context_state_test_find_get_pmu_context_cpu(&cpu_pmu,
							       cpu_ctx, event);
	KUNIT_ASSERT_FALSE(test, IS_ERR(epc));
	if (IS_ERR(epc))
		goto out;

	KUNIT_EXPECT_EQ(test, 2ULL,
			perf_context_state_test_pmu_ctx_refcount(epc));
	KUNIT_EXPECT_TRUE(test, perf_context_state_test_pmu_ctx_embedded(epc));
	KUNIT_EXPECT_TRUE(test, perf_context_state_test_pmu_ctx_in_list(epc));
	perf_context_state_test_put_pmu_context(epc);
	KUNIT_EXPECT_EQ(test, 1ULL,
			perf_context_state_test_pmu_ctx_refcount(epc));
	KUNIT_EXPECT_TRUE(test,
			  perf_context_state_test_pmu_ctx_has_context(epc));
	perf_context_state_test_put_pmu_context(epc);
	perf_context_test_drain_rcu();
	cpu_pmu.cpu_pmu_context = NULL;
	free_percpu(percpu_cpc);
	percpu_cpc = NULL;
	cpc = NULL;

	perf_context_state_test_put_context(cpu_ctx);
	perf_context_state_test_put_context(ctx);
	perf_context_test_drain_rcu();
	ctx = NULL;
	cpu_ctx = NULL;

out:
	if (event)
		perf_context_state_test_event_free(event);
	if (percpu_cpc)
		free_percpu(percpu_cpc);
	kfree(cpc);
	kfree(cpu_ctx);
	kfree(ctx);
}

struct perf_context_test_exit_data {
	struct completion complete;
	atomic_t errors;
};

static int perf_context_test_exit_worker(void *data)
{
	struct perf_context_test_exit_data *result = data;
	struct task_struct *child;
	struct perf_event_context *child_ctx;
	struct perf_event *parent_event;
	struct perf_event *owner_event;
	struct perf_event_context *parent_ctx;
	int ret;

	parent_event = perf_context_test_create_event(true, false);
	if (IS_ERR(parent_event)) {
		atomic_inc(&result->errors);
		goto done;
	}

	parent_ctx = READ_ONCE(current->perf_event_ctxp);
	if (!parent_ctx) {
		atomic_inc(&result->errors);
		perf_event_release_kernel(parent_event);
		goto done;
	}

	child = perf_context_state_test_task_create();
	if (!child) {
		atomic_inc(&result->errors);
		perf_event_release_kernel(parent_event);
		goto done;
	}

	ret = perf_context_state_test_init_task(child, CLONE_THREAD);
	if (ret) {
		atomic_inc(&result->errors);
		goto child_done;
	}

	child_ctx = READ_ONCE(child->perf_event_ctxp);
	if (!child_ctx || child_ctx->parent_ctx != parent_ctx ||
	    child_ctx->parent_gen != parent_ctx->generation ||
	    list_empty(&child_ctx->event_list))
		atomic_inc(&result->errors);

	perf_context_state_test_free_task(child);
	perf_context_test_drain_rcu();
	if (child->perf_event_ctxp ||
	    perf_context_state_test_task_refcount(child) !=
		    PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS)
		atomic_inc(&result->errors);

child_done:
	perf_context_state_test_task_destroy(child);
	perf_event_release_kernel(parent_event);

	owner_event = perf_context_state_test_event_alloc(NULL, -1);
	if (!owner_event) {
		atomic_inc(&result->errors);
		goto done;
	}
	owner_event->owner = current;
	mutex_lock(&current->perf_event_mutex);
	list_add_tail(&owner_event->owner_entry, &current->perf_event_list);
	mutex_unlock(&current->perf_event_mutex);

	perf_context_state_test_run_exit_task(NULL);
	if (current->perf_event_ctxp || owner_event->owner ||
	    !list_empty(&owner_event->owner_entry))
		atomic_inc(&result->errors);
	perf_context_state_test_event_free(owner_event);
	perf_context_test_drain_rcu();

done:
	complete(&result->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void perf_context_test_inherit_and_exit(struct kunit *test)
{
	struct perf_context_test_exit_data result;
	struct task_struct *task;
	unsigned long timeout;

	init_completion(&result.complete);
	atomic_set(&result.errors, 0);
	task = kthread_run(perf_context_test_exit_worker, &result,
			   "perf-context-exit");
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	if (IS_ERR(task))
		return;

	timeout = wait_for_completion_timeout(&result.complete,
					      PERF_CONTEXT_TEST_TIMEOUT);
	KUNIT_ASSERT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&result.errors));
	kthread_stop(task);
	perf_context_test_drain_rcu();
}

struct perf_context_test_worker {
	struct completion complete;
	struct task_struct *task;
	struct perf_event_context *ctx;
	atomic_t *done;
	atomic_t *errors;
};

static int perf_context_test_concurrent_worker(void *data)
{
	struct perf_context_test_worker *worker = data;
	struct pmu pmu = { .type = 0x5200 + smp_processor_id() };
	struct perf_event *event;
	unsigned int iteration;

	event = perf_context_state_test_event_alloc(NULL, 0);
	if (!event) {
		atomic_inc(worker->errors);
		goto done;
	}

	for (iteration = 0; iteration < PERF_CONTEXT_TEST_ROUNDS; iteration++) {
		struct perf_event_context *pin;
		struct perf_event_pmu_context *epc;

		pin = perf_context_state_test_pin_task_context(worker->task);
		if (pin != worker->ctx) {
			atomic_inc(worker->errors);
			break;
		}
		perf_context_state_test_get_context(pin);
		epc = perf_context_state_test_find_get_pmu_context(
			&pmu, worker->ctx, event);
		if (IS_ERR(epc)) {
			atomic_inc(worker->errors);
			perf_context_state_test_unpin_context(pin);
			perf_context_state_test_put_context(pin);
			perf_context_state_test_put_context(pin);
			break;
		}
		perf_context_state_test_put_pmu_context(epc);
		perf_context_state_test_unpin_context(pin);
		perf_context_state_test_put_context(pin);
		perf_context_state_test_put_context(pin);
	}

	perf_context_state_test_event_free(event);
done:
	atomic_inc(worker->done);
	complete(&worker->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void perf_context_test_stop_workers(void *data)
{
	struct task_struct **tasks = data;
	unsigned int index;

	for (index = 0; index < PERF_CONTEXT_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(tasks[index]))
			kthread_stop(tasks[index]);
	}
}

static void perf_context_test_concurrent(struct kunit *test)
{
	struct perf_context_test_worker *workers;
	struct task_struct **tasks;
	struct task_struct *task;
	struct perf_event_context *ctx;
	atomic_t done;
	atomic_t errors;
	unsigned long timeout;
	unsigned int index;
	int ret;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	task = perf_context_state_test_task_create();
	KUNIT_ASSERT_NOT_NULL(test, task);
	if (!task)
		return;
	ctx = perf_context_state_test_context_alloc(task);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	if (!ctx) {
		perf_context_state_test_task_destroy(task);
		return;
	}
	perf_context_state_test_attach_task_context(task, ctx);

	workers = kunit_kcalloc(test, PERF_CONTEXT_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	tasks = kunit_kcalloc(test, PERF_CONTEXT_TEST_WORKERS, sizeof(*tasks),
			      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	KUNIT_ASSERT_NOT_NULL(test, tasks);
	if (!workers || !tasks)
		goto out;

	ret = kunit_add_action_or_reset(test, perf_context_test_stop_workers,
					tasks);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		goto out;

	atomic_set(&done, 0);
	atomic_set(&errors, 0);
	for (index = 0; index < PERF_CONTEXT_TEST_WORKERS; index++) {
		init_completion(&workers[index].complete);
		workers[index].task = task;
		workers[index].ctx = ctx;
		workers[index].done = &done;
		workers[index].errors = &errors;
		tasks[index] = kthread_run(perf_context_test_concurrent_worker,
					   &workers[index], "perf-context-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < PERF_CONTEXT_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(
			&workers[index].complete, PERF_CONTEXT_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, PERF_CONTEXT_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, 0U, perf_context_state_test_pin_count(ctx));
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));

	kunit_remove_action(test, perf_context_test_stop_workers, tasks);
	perf_context_test_stop_workers(tasks);

out:
	if (task) {
		perf_context_state_test_free_task(task);
		perf_context_test_drain_rcu();
		perf_context_state_test_task_destroy(task);
	}
}

#ifdef CONFIG_RUST_PERF_CONTEXT_STATE

struct perf_context_test_failure_worker_data {
	struct completion complete;
	atomic_t errors;
};

static int perf_context_test_failure_worker(void *data)
{
	struct perf_context_test_failure_worker_data *result = data;
	unsigned int stage;

	for (stage = PERF_CONTEXT_STATE_TEST_CHILD_CONTEXT_ALLOC_FAIL;
	     stage <= PERF_CONTEXT_STATE_TEST_CLONE_PUBLISH_FAIL; stage++) {
		struct perf_event *event;
		struct task_struct *failed_child;
		struct task_struct *child;
		struct perf_event_context *parent_ctx;
		int ret;

		parent_ctx = READ_ONCE(current->perf_event_ctxp);
		if (parent_ctx)
			perf_context_state_test_exit_task_context(current);

		event = perf_context_test_create_event(
			true,
			stage == PERF_CONTEXT_STATE_TEST_INHERIT_PINNED_FAIL);
		if (IS_ERR(event)) {
			atomic_inc(&result->errors);
			continue;
		}
		parent_ctx = READ_ONCE(current->perf_event_ctxp);
		if (!parent_ctx) {
			atomic_inc(&result->errors);
			perf_event_release_kernel(event);
			continue;
		}

		failed_child = perf_context_state_test_task_create();
		if (!failed_child) {
			atomic_inc(&result->errors);
			perf_event_release_kernel(event);
			continue;
		}
		rust_perf_context_state_test_fail_next(stage);
		ret = perf_context_state_test_init_task(failed_child,
							CLONE_THREAD);
		if (ret != -ENOMEM || failed_child->perf_event_ctxp ||
		    perf_context_state_test_task_refcount(failed_child) !=
			    PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS ||
		    perf_context_state_test_rotate_disable(parent_ctx) != 0)
			atomic_inc(&result->errors);
		perf_context_test_drain_rcu();
		perf_context_state_test_task_destroy(failed_child);

		child = perf_context_state_test_task_create();
		if (!child) {
			atomic_inc(&result->errors);
			perf_event_release_kernel(event);
			continue;
		}
		ret = perf_context_state_test_init_task(child, CLONE_THREAD);
		if (ret || !child->perf_event_ctxp) {
			atomic_inc(&result->errors);
		} else {
			struct perf_event_context *child_ctx =
				READ_ONCE(child->perf_event_ctxp);

			if (child_ctx->parent_ctx != parent_ctx ||
			    list_empty(&child_ctx->event_list))
				atomic_inc(&result->errors);
			perf_context_state_test_free_task(child);
			perf_context_test_drain_rcu();
			if (child->perf_event_ctxp ||
			    perf_context_state_test_task_refcount(child) !=
				    PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS)
				atomic_inc(&result->errors);
		}
		perf_context_test_drain_rcu();
		perf_context_state_test_task_destroy(child);
		perf_event_release_kernel(event);
		perf_context_test_drain_rcu();
	}

	if (READ_ONCE(current->perf_event_ctxp))
		perf_context_state_test_exit_task_context(current);
	perf_context_test_drain_rcu();
	complete(&result->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void perf_context_test_failure_context_alloc(struct kunit *test,
						    unsigned int stage)
{
	struct perf_event_context *ctx;

	(void)stage;
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    perf_context_state_test_context_alloc(NULL));
	ctx = perf_context_state_test_context_alloc(NULL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	perf_context_state_test_put_context(ctx);
	perf_context_test_drain_rcu();
}

static void perf_context_test_failure_cpu_permission(struct kunit *test,
						     unsigned int stage)
{
	struct perf_event_context *ctx;
	struct perf_event *event;
	int error;

	(void)stage;
	event = perf_context_state_test_event_alloc(NULL, 0);
	KUNIT_ASSERT_NOT_NULL(test, event);
	error = perf_context_state_test_find_get_context_cpu(event, &ctx);
	KUNIT_EXPECT_EQ(test, -EACCES, error);
	error = perf_context_state_test_find_get_context_cpu(event, &ctx);
	KUNIT_ASSERT_EQ(test, 0, error);
	perf_context_state_test_unpin_context(ctx);
	perf_context_state_test_put_context(ctx);
	perf_context_state_test_event_free(event);
}

static void perf_context_test_failure_task_context(struct kunit *test,
						   unsigned int stage)
{
	struct perf_event_context *ctx;
	struct perf_event *event;
	struct task_struct *task;
	struct perf_event_context *found;

	task = perf_context_state_test_task_create();
	KUNIT_ASSERT_NOT_NULL(test, task);
	event = perf_context_state_test_event_alloc(NULL, -1);
	KUNIT_ASSERT_NOT_NULL(test, event);

	if (stage == PERF_CONTEXT_STATE_TEST_TASK_EXITING_FAIL) {
		found = perf_context_state_test_find_get_context(task, event);
		KUNIT_EXPECT_TRUE(test, IS_ERR(found));
		if (IS_ERR(found))
			KUNIT_EXPECT_EQ(test, -ESRCH, PTR_ERR(found));
		KUNIT_EXPECT_TRUE(
			test, perf_context_state_test_task_ctx_is_null(task));
		perf_context_test_drain_rcu();
		found = perf_context_state_test_find_get_context(task, event);
		KUNIT_ASSERT_FALSE(test, IS_ERR(found));
		perf_context_state_test_unpin_context(found);
		perf_context_state_test_put_context(found);
	} else {
		ctx = perf_context_state_test_context_alloc(task);
		KUNIT_ASSERT_NOT_NULL(test, ctx);
		perf_context_state_test_attach_task_context(task, ctx);
		found = perf_context_state_test_find_get_context(task, event);
		KUNIT_ASSERT_FALSE(test, IS_ERR(found));
		KUNIT_EXPECT_PTR_EQ(test, ctx, found);
		perf_context_state_test_unpin_context(found);
		perf_context_state_test_put_context(found);
	}

	perf_context_state_test_free_task(task);
	perf_context_test_drain_rcu();
	KUNIT_EXPECT_EQ(test, PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS,
			perf_context_state_test_task_refcount(task));
	perf_context_state_test_task_destroy(task);
	perf_context_state_test_event_free(event);
}

static void perf_context_test_failure_pmu(struct kunit *test,
					  unsigned int stage)
{
	struct perf_event_context *ctx;
	struct perf_event *event;
	struct perf_event_pmu_context *epc;
	struct pmu *pmu;

	ctx = kzalloc_obj(*ctx, GFP_KERNEL);
	event = perf_context_state_test_event_alloc(NULL, 0);
	pmu = kzalloc_obj(*pmu, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_ASSERT_NOT_NULL(test, event);
	KUNIT_ASSERT_NOT_NULL(test, pmu);
	pmu->type = 0x5300 + stage;
	perf_context_state_test_context_init(ctx);
	ctx->task = perf_context_state_test_task_tombstone();

	epc = perf_context_state_test_find_get_pmu_context(pmu, ctx, event);
	KUNIT_EXPECT_TRUE(test, IS_ERR(epc));
	if (IS_ERR(epc))
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(epc));
	epc = perf_context_state_test_find_get_pmu_context(pmu, ctx, event);
	KUNIT_ASSERT_FALSE(test, IS_ERR(epc));
	perf_context_state_test_put_pmu_context(epc);
	perf_context_test_drain_rcu();
	perf_context_state_test_put_context(ctx);
	perf_context_test_drain_rcu();
	perf_context_state_test_event_free(event);
	kfree(pmu);
}

static void perf_context_test_failure_context_lock(struct kunit *test,
						   unsigned int stage)
{
	struct perf_event_context *ctx;
	struct perf_event *event;
	struct perf_event_context *found;

	(void)stage;
	ctx = kzalloc_obj(*ctx, GFP_KERNEL);
	event = perf_context_state_test_event_alloc(NULL, -1);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_ASSERT_NOT_NULL(test, event);
	perf_context_state_test_context_init(ctx);
	perf_context_state_test_set_event_context(event, ctx);
	found = perf_context_state_test_ctx_lock_nested(event, 0);
	KUNIT_EXPECT_PTR_EQ(test, ctx, found);
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(ctx));
	perf_context_state_test_ctx_unlock(event, found);
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_refcount(ctx));
	perf_context_state_test_context_free(ctx);
	perf_context_state_test_event_free(event);
}

static void perf_context_test_failure_task_lock(struct kunit *test,
						unsigned int stage)
{
	struct perf_event_context *ctx;
	struct task_struct *task;
	struct perf_event_context *found;

	task = perf_context_state_test_task_create();
	ctx = perf_context_state_test_context_alloc(task);
	KUNIT_ASSERT_NOT_NULL(test, task);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	perf_context_state_test_attach_task_context(task, ctx);
	found = perf_context_state_test_pin_task_context(task);
	if (stage == PERF_CONTEXT_STATE_TEST_TASK_LOCK_VALIDATE_RETRY) {
		KUNIT_EXPECT_PTR_EQ(test, ctx, found);
	} else {
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		found = perf_context_state_test_pin_task_context(task);
		KUNIT_EXPECT_PTR_EQ(test, ctx, found);
	}
	KUNIT_EXPECT_EQ(test, 2U, perf_context_state_test_refcount(ctx));
	KUNIT_EXPECT_EQ(test, 1U, perf_context_state_test_pin_count(ctx));
	perf_context_state_test_unpin_context(found);
	perf_context_state_test_put_context(found);
	perf_context_state_test_free_task(task);
	perf_context_test_drain_rcu();
	perf_context_state_test_task_destroy(task);
}

static void perf_context_test_failure_check_stage(struct kunit *test,
						  unsigned int stage)
{
	static const unsigned int failure_stages[] = {
		[PERF_CONTEXT_STATE_TEST_CONTEXT_ALLOC_FAIL] =
			RUST_PERF_CONTEXT_STATE_TEST_ALLOC_CONTEXT_STAGE,
		[PERF_CONTEXT_STATE_TEST_CPU_PERMISSION_FAIL] = 15,
		[PERF_CONTEXT_STATE_TEST_TASK_EXITING_FAIL] = 15,
		[PERF_CONTEXT_STATE_TEST_EXISTING_CONTEXT_RETRY] = 15,
		[PERF_CONTEXT_STATE_TEST_PMU_ALLOC_FAIL] = 12,
		[PERF_CONTEXT_STATE_TEST_PMU_INSERT_FAIL] = 12,
		[PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_REF_RETRY] = 4,
		[PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_VALIDATE_RETRY] = 4,
		[PERF_CONTEXT_STATE_TEST_TASK_LOCK_VALIDATE_RETRY] = 8,
		[PERF_CONTEXT_STATE_TEST_TASK_LOCK_REF_RETRY] = 8,
	};

	KUNIT_EXPECT_LT(test, stage, ARRAY_SIZE(failure_stages));
	if (stage >= ARRAY_SIZE(failure_stages))
		return;
	KUNIT_EXPECT_GE(
		test, rust_perf_context_state_test_count(failure_stages[stage]),
		1U);
}

typedef void (*perf_context_test_failure_fn)(struct kunit *, unsigned int);

struct perf_context_test_failure_case {
	unsigned int stage;
	perf_context_test_failure_fn run;
};

static const struct perf_context_test_failure_case
	perf_context_test_failure_early_cases[] = {
		{ PERF_CONTEXT_STATE_TEST_CONTEXT_ALLOC_FAIL,
		  perf_context_test_failure_context_alloc },
		{ PERF_CONTEXT_STATE_TEST_CPU_PERMISSION_FAIL,
		  perf_context_test_failure_cpu_permission },
		{ PERF_CONTEXT_STATE_TEST_TASK_EXITING_FAIL,
		  perf_context_test_failure_task_context },
		{ PERF_CONTEXT_STATE_TEST_EXISTING_CONTEXT_RETRY,
		  perf_context_test_failure_task_context },
		{ PERF_CONTEXT_STATE_TEST_PMU_ALLOC_FAIL,
		  perf_context_test_failure_pmu },
		{ PERF_CONTEXT_STATE_TEST_PMU_INSERT_FAIL,
		  perf_context_test_failure_pmu },
	};

static const struct perf_context_test_failure_case
	perf_context_test_failure_late_cases[] = {
		{ PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_REF_RETRY,
		  perf_context_test_failure_context_lock },
		{ PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_VALIDATE_RETRY,
		  perf_context_test_failure_context_lock },
		{ PERF_CONTEXT_STATE_TEST_TASK_LOCK_VALIDATE_RETRY,
		  perf_context_test_failure_task_lock },
		{ PERF_CONTEXT_STATE_TEST_TASK_LOCK_REF_RETRY,
		  perf_context_test_failure_task_lock },
	};

static void perf_context_test_failure_run(
	struct kunit *test,
	const struct perf_context_test_failure_case *failure)
{
	rust_perf_context_state_test_reset();
	rust_perf_context_state_test_fail_next(failure->stage);
	failure->run(test, failure->stage);
	KUNIT_EXPECT_EQ(test, 1U, rust_perf_context_state_test_failure_count());
	perf_context_test_failure_check_stage(test, failure->stage);
}

static void perf_context_test_failure_rollback(struct kunit *test)
{
	struct perf_context_test_failure_worker_data result;
	struct task_struct *worker;
	unsigned int index;
	unsigned long timeout;

	for (index = 0;
	     index < ARRAY_SIZE(perf_context_test_failure_early_cases); index++)
		perf_context_test_failure_run(
			test, &perf_context_test_failure_early_cases[index]);

	rust_perf_context_state_test_reset();
	init_completion(&result.complete);
	atomic_set(&result.errors, 0);
	worker = kthread_run(perf_context_test_failure_worker, &result,
			     "perf-context-fail");
	KUNIT_ASSERT_FALSE(test, IS_ERR(worker));
	if (IS_ERR(worker))
		return;

	timeout = wait_for_completion_timeout(&result.complete,
					      PERF_CONTEXT_TEST_TIMEOUT);
	KUNIT_ASSERT_GT(test, timeout, 0);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&result.errors));
	KUNIT_EXPECT_EQ(test, 4U, rust_perf_context_state_test_failure_count());
	kthread_stop(worker);
	perf_context_test_drain_rcu();

	for (index = 0;
	     index < ARRAY_SIZE(perf_context_test_failure_late_cases); index++)
		perf_context_test_failure_run(
			test, &perf_context_test_failure_late_cases[index]);
}

static void perf_context_test_direct_entries(struct kunit *test)
{
	struct perf_event_context *ctx;
	struct task_struct *task;

	rust_perf_context_state_test_reset();
	ctx = perf_context_state_test_context_alloc(NULL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	perf_context_state_test_get_context(ctx);
	perf_context_state_test_put_context(ctx);
	perf_context_state_test_put_context(ctx);
	perf_context_test_drain_rcu();

	task = perf_context_state_test_task_create();
	KUNIT_ASSERT_NOT_NULL(test, task);
	perf_context_state_test_free_task(task);
	perf_context_state_test_delayed_put(task);
	perf_context_test_drain_rcu();
	perf_context_state_test_task_destroy(task);

	KUNIT_EXPECT_GE(
		test,
		rust_perf_context_state_test_count(
			RUST_PERF_CONTEXT_STATE_TEST_ALLOC_CONTEXT_STAGE),
		1U);
	KUNIT_EXPECT_GE(test,
			rust_perf_context_state_test_count(
				RUST_PERF_CONTEXT_STATE_TEST_DELAYED_PUT_STAGE),
			1U);
}

#endif /* CONFIG_RUST_PERF_CONTEXT_STATE */

static struct kunit_case perf_context_state_test_cases[] = {
	KUNIT_CASE(perf_context_test_context_init_and_refs),
	KUNIT_CASE(perf_context_test_lock_and_clone),
	KUNIT_CASE(perf_context_test_task_pin_and_free),
	KUNIT_CASE(perf_context_test_pmu_lifecycle),
	KUNIT_CASE(perf_context_test_inherit_and_exit),
	KUNIT_CASE(perf_context_test_concurrent),
#ifdef CONFIG_RUST_PERF_CONTEXT_STATE
	KUNIT_CASE(perf_context_test_direct_entries),
	KUNIT_CASE(perf_context_test_failure_rollback),
#endif
	{}
};

static int perf_context_state_test_suite_init(struct kunit_suite *suite)
{
	perf_context_test_pmu.event_init = perf_context_test_event_init;
	perf_context_test_pmu.add = perf_context_test_pmu_add;
	perf_context_test_pmu.del = perf_context_test_pmu_del;
	perf_context_test_pmu.start = perf_context_test_pmu_start;
	perf_context_test_pmu.stop = perf_context_test_pmu_stop;
	perf_context_test_pmu.read = perf_context_test_pmu_read;
	perf_context_test_pmu.task_ctx_nr = perf_sw_context;
	perf_context_test_pmu.capabilities = PERF_PMU_CAP_NO_INTERRUPT;

	return perf_pmu_register(&perf_context_test_pmu,
				 "perf_context_state_test", -1);
}

static void perf_context_state_test_suite_exit(struct kunit_suite *suite)
{
	perf_pmu_unregister(&perf_context_test_pmu);
	perf_context_test_drain_rcu();
}

static struct kunit_suite perf_context_state_test_suite = {
	.name = "perf-context-state",
	.suite_init = perf_context_state_test_suite_init,
	.suite_exit = perf_context_state_test_suite_exit,
	.test_cases = perf_context_state_test_cases,
};

kunit_test_suite(perf_context_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native performance-event context state");
MODULE_LICENSE("GPL");
