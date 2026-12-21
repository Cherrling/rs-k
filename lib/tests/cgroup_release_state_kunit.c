// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/cgroup-release-state-rust.h>
#include <linux/cgroup.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/percpu-refcount.h>
#include <linux/sched.h>

#define CGROUP_RELEASE_WORKERS 4
#define CGROUP_RELEASE_REPEATS 64
#define CGROUP_RELEASE_TIMEOUT (5 * HZ)

struct cgroup_release_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	int loops;
	int errors;
};

static void cgroup_release_assert_root_busy(struct kunit *test)
{
	int ret;

	cgroup_lock();
	ret = cgroup_destroy_locked(&cgrp_dfl_root.cgrp);
	cgroup_unlock();
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
}

static void cgroup_release_state_destroy_locked_busy(struct kunit *test)
{
	cgroup_release_assert_root_busy(test);
}

static void cgroup_release_state_offline_idempotent(struct kunit *test)
{
	struct cgroup_subsys_state css = {};

	cgroup_lock();
	offline_css(&css);
	cgroup_unlock();

	KUNIT_EXPECT_EQ(test, 0, css.flags);
}

static void cgroup_release_state_kill_sync_idempotent(struct kunit *test)
{
	struct cgroup_subsys_state css = {
		.flags = CSS_DYING,
	};

	cgroup_lock();
	kill_css_sync(&css);
	cgroup_unlock();

	KUNIT_EXPECT_EQ(test, CSS_DYING, css.flags);
}

static void cgroup_release_state_kill_finish_dying(struct kunit *test)
{
	struct cgroup_subsys_state css = {};
	int ret;

	ret = percpu_ref_init(&css.refcnt, NULL, PERCPU_REF_INIT_DEAD,
			      GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, percpu_ref_is_dying(&css.refcnt));

	cgroup_lock();
	kill_css_finish(&css);
	cgroup_unlock();

	percpu_ref_exit(&css.refcnt);
}

static int cgroup_release_worker(void *data)
{
	struct cgroup_release_worker *worker = data;
	struct cgroup_subsys_state nononline = {};
	struct cgroup_subsys_state dying_css = {
		.flags = CSS_DYING,
	};
	int round;

	complete(&worker->ready);
	wait_for_completion(&worker->go);

	for (round = 0; round < CGROUP_RELEASE_REPEATS; round++) {
		cgroup_lock();
		offline_css(&nononline);
		kill_css_sync(&dying_css);
		if (cgroup_destroy_locked(&cgrp_dfl_root.cgrp) != -EBUSY)
			worker->errors++;
		cgroup_unlock();
		worker->loops++;
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void cgroup_release_state_concurrent(struct kunit *test)
{
	struct cgroup_release_worker *workers;
	struct task_struct *tasks[CGROUP_RELEASE_WORKERS] = {};
	unsigned long timeout;
	int started = 0;
	int i;

	workers = kunit_kcalloc(test, CGROUP_RELEASE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (i = 0; i < CGROUP_RELEASE_WORKERS; i++) {
		init_completion(&workers[i].ready);
		init_completion(&workers[i].go);
		init_completion(&workers[i].done);
		tasks[i] = kthread_run(cgroup_release_worker, &workers[i],
				       "cgroup-release-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started++;
	}

	KUNIT_EXPECT_EQ(test, CGROUP_RELEASE_WORKERS, started);
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].ready,
						      CGROUP_RELEASE_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
		complete(&workers[i].go);
	}
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].done,
						      CGROUP_RELEASE_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}
	for (i = 0; i < started; i++)
		kthread_stop(tasks[i]);
	for (i = 0; i < started; i++) {
		KUNIT_EXPECT_EQ(test, workers[i].loops, CGROUP_RELEASE_REPEATS);
		KUNIT_EXPECT_EQ(test, 0, workers[i].errors);
	}
}

static void cgroup_release_state_repeat(struct kunit *test)
{
	struct cgroup_subsys_state nononline = {};
	struct cgroup_subsys_state dying_css = {
		.flags = CSS_DYING,
	};
	int round;

	for (round = 0; round < CGROUP_RELEASE_REPEATS; round++) {
		cgroup_lock();
		offline_css(&nononline);
		kill_css_sync(&dying_css);
		KUNIT_EXPECT_EQ(test, -EBUSY,
				cgroup_destroy_locked(&cgrp_dfl_root.cgrp));
		cgroup_unlock();
	}
}

#ifdef CONFIG_RUST_CGROUP_RELEASE_STATE
static void cgroup_release_state_direct_entries(struct kunit *test)
{
	struct cgroup_subsys_state nononline = {};
	struct cgroup_subsys_state dying_css = {
		.flags = CSS_DYING,
	};
	struct cgroup_subsys_state finish_css = {};
	int ret;

	ret = percpu_ref_init(&finish_css.refcnt, NULL, PERCPU_REF_INIT_DEAD,
			      GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, 0, ret);

	rust_cgroup_release_test_scope(true);
	rust_cgroup_release_test_reset();
	rust_cgroup_release_test_capture(true);
	cgroup_lock();
	KUNIT_EXPECT_EQ(test, -EBUSY,
			cgroup_destroy_locked(&cgrp_dfl_root.cgrp));
	offline_css(&nononline);
	kill_css_sync(&dying_css);
	kill_css_finish(&finish_css);
	cgroup_unlock();
	rust_cgroup_release_test_capture(false);
	percpu_ref_exit(&finish_css.refcnt);

	KUNIT_EXPECT_GT(test,
			rust_cgroup_release_test_count(
				RUST_CGROUP_RELEASE_TEST_ENTRY_OFFLINE_CSS,
				RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cgroup_release_test_count(
				RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_SYNC,
				RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			rust_cgroup_release_test_count(
				RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_FINISH,
				RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(
		test,
		rust_cgroup_release_test_count(
			RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_LOCKED,
			RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE),
		0);
	KUNIT_EXPECT_EQ(test, 0, rust_cgroup_release_test_failure_count());
}

static void cgroup_release_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;

	rust_cgroup_release_test_scope(true);
	for (entry = RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT;
	     entry <= RUST_CGROUP_RELEASE_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY;
		     stage <= RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS;
		     stage++) {
			rust_cgroup_release_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_cgroup_release_test_state_clear());
			rust_cgroup_release_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_cgroup_release_test_state_clear());
			rust_cgroup_release_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_cgroup_release_test_failure_count());
			KUNIT_EXPECT_GT(
				test,
				rust_cgroup_release_test_count(
					entry,
					RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY),
				0);
			KUNIT_EXPECT_GT(
				test,
				rust_cgroup_release_test_count(
					entry,
					RUST_CGROUP_RELEASE_TEST_STAGE_ROLLBACK),
				0);
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_cgroup_release_test_count(
					entry,
					RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE));
		}
	}
}

static void cgroup_release_state_rollback(struct kunit *test)
{
	rust_cgroup_release_test_scope(true);

	rust_cgroup_release_test_reset();
	rust_cgroup_release_test_fail_next(
		RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT,
		RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS);
	rust_cgroup_release_test_capture(true);
	cgroup_free_root(NULL);
	rust_cgroup_release_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_release_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_cgroup_release_test_count(
				RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT,
				RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE));

	rust_cgroup_release_test_reset();
	rust_cgroup_release_test_fail_next(
		RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_LOCKED,
		RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS);
	rust_cgroup_release_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EIO, cgroup_destroy_locked(NULL));
	rust_cgroup_release_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_release_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		rust_cgroup_release_test_count(
			RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_LOCKED,
			RUST_CGROUP_RELEASE_TEST_STAGE_ROLLBACK),
		0);

	rust_cgroup_release_test_reset();
	rust_cgroup_release_test_fail_next(
		RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE_WORK,
		RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY);
	rust_cgroup_release_test_capture(true);
	css_release_work_fn(NULL);
	rust_cgroup_release_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_release_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_cgroup_release_test_count(
				RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE_WORK,
				RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE));
}

static void cgroup_release_state_stage_order(struct kunit *test)
{
	u32 entry;

	rust_cgroup_release_test_scope(true);
	rust_cgroup_release_test_reset();
	rust_cgroup_release_test_observe_all();
	for (entry = RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT;
	     entry <= RUST_CGROUP_RELEASE_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT(test,
				rust_cgroup_release_test_count(
					entry,
					RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY),
				0);
		KUNIT_EXPECT_GT(
			test,
			rust_cgroup_release_test_count(
				entry, RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS),
			0);
		KUNIT_EXPECT_GT(
			test,
			rust_cgroup_release_test_count(
				entry, RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE),
			0);
		KUNIT_EXPECT_EQ(
			test, 0,
			rust_cgroup_release_test_count(
				entry,
				RUST_CGROUP_RELEASE_TEST_STAGE_ROLLBACK));
	}
	KUNIT_EXPECT_EQ(test, 0, rust_cgroup_release_test_failure_count());
}
#endif

static struct kunit_case cgroup_release_state_cases[] = {
	KUNIT_CASE(cgroup_release_state_destroy_locked_busy),
	KUNIT_CASE(cgroup_release_state_offline_idempotent),
	KUNIT_CASE(cgroup_release_state_kill_sync_idempotent),
	KUNIT_CASE(cgroup_release_state_kill_finish_dying),
	KUNIT_CASE(cgroup_release_state_concurrent),
	KUNIT_CASE(cgroup_release_state_repeat),
#ifdef CONFIG_RUST_CGROUP_RELEASE_STATE
	KUNIT_CASE(cgroup_release_state_direct_entries),
	KUNIT_CASE(cgroup_release_state_failure_matrix),
	KUNIT_CASE(cgroup_release_state_rollback),
	KUNIT_CASE(cgroup_release_state_stage_order),
#endif
	{}
};

static struct kunit_suite cgroup_release_state_suite = {
	.name = "cgroup_release_state",
	.test_cases = cgroup_release_state_cases,
};

kunit_test_suite(cgroup_release_state_suite);
