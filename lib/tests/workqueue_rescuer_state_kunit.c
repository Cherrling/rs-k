// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/workqueue.h>
#include <linux/workqueue-rescuer-state-rust.h>

#define WQ_RESC_TIMEOUT (3 * HZ)
#define WQ_RESC_POLL_MS 5
#define WQ_RESC_WORKERS 4
#define WQ_RESC_ITERATIONS 4

#define WQ_RESC_FLAGS (WQ_UNBOUND | WQ_MEM_RECLAIM)

struct wq_resc_work {
	struct work_struct work;
	struct completion done;
	atomic_t runs;
};

struct wq_resc_worker {
	struct completion done;
	unsigned int index;
	bool success;
};

static void wq_resc_workfn(struct work_struct *work)
{
	struct wq_resc_work *test_work =
		container_of(work, struct wq_resc_work, work);

	atomic_inc(&test_work->runs);
	complete(&test_work->done);
}

static int wq_resc_workerfn(void *data)
{
	struct wq_resc_worker *worker = data;
	unsigned int iteration;

	worker->success = true;
	for (iteration = 0; iteration < WQ_RESC_ITERATIONS; iteration++) {
		struct wq_resc_work work;
		struct workqueue_struct *wq;

		wq = alloc_workqueue("wq-resc-worker-%u-%u", WQ_RESC_FLAGS, 0,
				     worker->index, iteration);
		if (!wq) {
			worker->success = false;
			break;
		}

		memset(&work, 0, sizeof(work));
		INIT_WORK(&work.work, wq_resc_workfn);
		init_completion(&work.done);
		atomic_set(&work.runs, 0);
		if (!queue_work(wq, &work.work) ||
		    !wait_for_completion_timeout(&work.done, WQ_RESC_TIMEOUT)) {
			worker->success = false;
		}
		flush_workqueue(wq);
		destroy_workqueue(wq);
		if (!worker->success)
			break;
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static bool wq_resc_wait_drained(struct workqueue_struct *wq)
{
	unsigned long deadline = jiffies + WQ_RESC_TIMEOUT;

	do {
		if (workqueue_rescuer_state_test_drained(wq))
			return true;
		msleep(WQ_RESC_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static bool wq_resc_wait_ref(struct workqueue_struct *wq, int expected)
{
	unsigned long deadline = jiffies + WQ_RESC_TIMEOUT;

	do {
		if (workqueue_rescuer_state_test_drained(wq) &&
		    workqueue_rescuer_state_test_pwq_refcnt(wq) == expected)
			return true;
		msleep(WQ_RESC_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE

static bool wq_resc_wait_failure(void)
{
	unsigned long deadline = jiffies + WQ_RESC_TIMEOUT;

	do {
		if (rust_workqueue_rescuer_state_test_failures() != 0)
			return true;
		msleep(WQ_RESC_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static u32 wq_resc_count(u32 entry, u32 stage)
{
	return rust_workqueue_rescuer_state_test_count(entry, stage);
}

static bool wq_resc_wait_thread_entry(void)
{
	unsigned long deadline = jiffies + WQ_RESC_TIMEOUT;

	do {
		if (wq_resc_count(RUST_WORKQUEUE_RESCUER_ENTRY_THREAD,
				  RUST_WORKQUEUE_RESCUER_STAGE_ENTRY) > 0)
			return true;
		msleep(WQ_RESC_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static void wq_resc_test_lifecycle(struct kunit *test)
{
	struct wq_resc_work work;
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-life", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_EXPECT_TRUE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_thread_entry());

	memset(&work, 0, sizeof(work));
	INIT_WORK(&work.work, wq_resc_workfn);
	init_completion(&work.done);
	atomic_set(&work.runs, 0);
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &work.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&work.done,
							    WQ_RESC_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&work.runs));
	flush_workqueue(wq);
	destroy_workqueue(wq);

	KUNIT_EXPECT_GT(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_INIT,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_RELEASE,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_THREAD,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
}

static void wq_resc_test_mayday(struct kunit *test)
{
	struct workqueue_struct *wq;
	int baseline;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-mayday", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	baseline = workqueue_rescuer_state_test_pwq_refcnt(wq);
	KUNIT_ASSERT_GE(test, baseline, 0);

	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));

	destroy_workqueue(wq);
	KUNIT_EXPECT_GE(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_MAYDAY,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			2);
	KUNIT_EXPECT_GE(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_ASSIGN,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			2);
}

static void wq_resc_test_timer(struct kunit *test)
{
	rust_workqueue_rescuer_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
	KUNIT_EXPECT_GE(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_TIMER,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			2);
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
}

static void wq_resc_test_rebind_release(struct kunit *test)
{
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-release", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_drained(wq));

	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_rebind(wq));
	workqueue_rescuer_state_test_release(wq);
	KUNIT_EXPECT_FALSE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	destroy_workqueue(wq);

	KUNIT_EXPECT_GT(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_REBIND,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_RELEASE,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
}

static void wq_resc_fail_init(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_INIT, stage);
	wq = alloc_workqueue("wq-resc-fail-init", WQ_RESC_FLAGS, 0);
	KUNIT_EXPECT_NULL(test, wq);
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_rescuer_state_test_failures());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-fail-init", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_EXPECT_TRUE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	destroy_workqueue(wq);
}

static void wq_resc_fail_release(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-fail-release", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_drained(wq));

	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_RELEASE, stage);
	workqueue_rescuer_state_test_release(wq);
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_rescuer_state_test_failures());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
	KUNIT_EXPECT_TRUE(test, workqueue_rescuer_state_test_has_rescuer(wq));

	rust_workqueue_rescuer_state_test_reset();
	workqueue_rescuer_state_test_release(wq);
	KUNIT_EXPECT_FALSE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	destroy_workqueue(wq);
}

static void wq_resc_fail_rebind(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-fail-rebind", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_drained(wq));

	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_REBIND, stage);
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_rebind(wq));
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_rescuer_state_test_failures());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());

	rust_workqueue_rescuer_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_rebind(wq));
	destroy_workqueue(wq);
}

static void wq_resc_fail_mayday(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;
	int baseline;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-fail-mayday", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	baseline = workqueue_rescuer_state_test_pwq_refcnt(wq);
	KUNIT_ASSERT_GE(test, baseline, 0);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));

	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_MAYDAY, stage);
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_rescuer_state_test_failures());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_ref(wq, baseline));

	rust_workqueue_rescuer_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	destroy_workqueue(wq);
}

static void wq_resc_fail_timer(struct kunit *test, unsigned int stage)
{
	rust_workqueue_rescuer_state_test_reset();
	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_TIMER, stage);
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
	KUNIT_EXPECT_EQ(test, 1, rust_workqueue_rescuer_state_test_failures());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());

	rust_workqueue_rescuer_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
}

static void wq_resc_fail_assign(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;
	int baseline;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-fail-assign", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	baseline = workqueue_rescuer_state_test_pwq_refcnt(wq);
	KUNIT_ASSERT_GE(test, baseline, 0);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));

	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_ASSIGN, stage);
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_failure());
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_ref(wq, baseline));

	rust_workqueue_rescuer_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	destroy_workqueue(wq);
}

static void wq_resc_fail_thread(struct kunit *test, unsigned int stage)
{
	struct workqueue_struct *wq;

	rust_workqueue_rescuer_state_test_reset();
	rust_workqueue_rescuer_state_test_fail_stage(
		RUST_WORKQUEUE_RESCUER_ENTRY_THREAD, stage);
	wq = alloc_workqueue("wq-resc-fail-thread", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_EXPECT_TRUE(test, wq_resc_wait_failure());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());

	rust_workqueue_rescuer_state_test_reset();
	workqueue_rescuer_state_test_release(wq);
	KUNIT_EXPECT_FALSE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	destroy_workqueue(wq);
}

static void wq_resc_test_failure_matrix(struct kunit *test, unsigned int stage)
{
	wq_resc_fail_init(test, stage);
	wq_resc_fail_release(test, stage);
	wq_resc_fail_rebind(test, stage);
	wq_resc_fail_mayday(test, stage);
	wq_resc_fail_timer(test, stage);
	wq_resc_fail_assign(test, stage);
	wq_resc_fail_thread(test, stage);
}

static void wq_resc_test_entry_failures(struct kunit *test)
{
	wq_resc_test_failure_matrix(test, RUST_WORKQUEUE_RESCUER_STAGE_ENTRY);
}

static void wq_resc_test_progress_failures(struct kunit *test)
{
	wq_resc_test_failure_matrix(test,
				    RUST_WORKQUEUE_RESCUER_STAGE_PROGRESS);
}

static void wq_resc_test_observe_all(struct kunit *test)
{
	struct workqueue_struct *wq;
	int baseline;

	rust_workqueue_rescuer_state_test_reset();
	wq = alloc_workqueue("wq-resc-observe", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	baseline = workqueue_rescuer_state_test_pwq_refcnt(wq);
	KUNIT_ASSERT_GE(test, baseline, 0);

	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_rebind(wq));
	workqueue_rescuer_state_test_release(wq);
	destroy_workqueue(wq);

	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test,
			  rust_workqueue_rescuer_state_test_state_clear());
}

#endif /* CONFIG_RUST_WORKQUEUE_RESCUER_STATE */

#ifndef CONFIG_RUST_WORKQUEUE_RESCUER_STATE
static void wq_resc_test_common_lifecycle(struct kunit *test)
{
	struct wq_resc_work work;
	struct workqueue_struct *wq;

	wq = alloc_workqueue("wq-resc-life", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_EXPECT_TRUE(test, workqueue_rescuer_state_test_has_rescuer(wq));

	memset(&work, 0, sizeof(work));
	INIT_WORK(&work.work, wq_resc_workfn);
	init_completion(&work.done);
	atomic_set(&work.runs, 0);
	KUNIT_EXPECT_TRUE(test, queue_work(wq, &work.work));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&work.done,
							    WQ_RESC_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&work.runs));
	flush_workqueue(wq);
	destroy_workqueue(wq);
}

static void wq_resc_test_common_mayday(struct kunit *test)
{
	struct workqueue_struct *wq;
	int baseline;

	wq = alloc_workqueue("wq-resc-mayday", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	baseline = workqueue_rescuer_state_test_pwq_refcnt(wq);
	KUNIT_ASSERT_GE(test, baseline, 0);

	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_send_mayday(wq));
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_ref(wq, baseline));
	destroy_workqueue(wq);
}

static void wq_resc_test_common_timer(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_run_timer());
}

static void wq_resc_test_common_rebind_release(struct kunit *test)
{
	struct workqueue_struct *wq;

	wq = alloc_workqueue("wq-resc-release", WQ_RESC_FLAGS, 0);
	KUNIT_ASSERT_NOT_NULL(test, wq);
	KUNIT_ASSERT_TRUE(test, wq_resc_wait_drained(wq));
	KUNIT_EXPECT_EQ(test, 0, workqueue_rescuer_state_test_rebind(wq));
	workqueue_rescuer_state_test_release(wq);
	KUNIT_EXPECT_FALSE(test, workqueue_rescuer_state_test_has_rescuer(wq));
	destroy_workqueue(wq);
}
#endif /* !CONFIG_RUST_WORKQUEUE_RESCUER_STATE */

static void wq_resc_test_concurrent(struct kunit *test)
{
	struct wq_resc_worker workers[WQ_RESC_WORKERS];
	struct task_struct *tasks[WQ_RESC_WORKERS];
	unsigned int index;

#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE
	rust_workqueue_rescuer_state_test_reset();
#endif
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		workers[index].index = index;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(wq_resc_workerfn, &workers[index],
					   "wq-resc-test-%u", index);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		KUNIT_EXPECT_TRUE(
			test, wait_for_completion_timeout(&workers[index].done,
							  WQ_RESC_TIMEOUT));
		KUNIT_EXPECT_TRUE(test, workers[index].success);
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));

#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE
	KUNIT_EXPECT_GE(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_INIT,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			WQ_RESC_WORKERS * WQ_RESC_ITERATIONS);
	KUNIT_EXPECT_GE(test,
			rust_workqueue_rescuer_state_test_count(
				RUST_WORKQUEUE_RESCUER_ENTRY_RELEASE,
				RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE),
			WQ_RESC_WORKERS * WQ_RESC_ITERATIONS);
#endif
}

/* clang-format off */
static struct kunit_case wq_resc_test_cases[] = {
#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE
	KUNIT_CASE(wq_resc_test_lifecycle),
	KUNIT_CASE(wq_resc_test_mayday),
	KUNIT_CASE(wq_resc_test_timer),
	KUNIT_CASE(wq_resc_test_rebind_release),
#else
	KUNIT_CASE(wq_resc_test_common_lifecycle),
	KUNIT_CASE(wq_resc_test_common_mayday),
	KUNIT_CASE(wq_resc_test_common_timer),
	KUNIT_CASE(wq_resc_test_common_rebind_release),
#endif
	KUNIT_CASE(wq_resc_test_concurrent),
#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE
	KUNIT_CASE(wq_resc_test_entry_failures),
	KUNIT_CASE(wq_resc_test_progress_failures),
	KUNIT_CASE(wq_resc_test_observe_all),
#endif
	{}
};

static struct kunit_suite wq_resc_test_suite = {
	.name = "workqueue-rescuer-state",
	.test_cases = wq_resc_test_cases,
};

kunit_test_suite(wq_resc_test_suite);
