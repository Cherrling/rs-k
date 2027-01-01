// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched-autogroup-state-rust.h>
#include <linux/sched.h>
#include <linux/sched/autogroup.h>
#include <linux/sched/signal.h>
#include <linux/seq_file.h>
#include <linux/string.h>

#define SCHED_AUTOGROUP_TEST_WORKERS 4
#define SCHED_AUTOGROUP_TEST_ITERATIONS 8
#define SCHED_AUTOGROUP_TEST_TIMEOUT (30 * HZ)

static int sched_autogroup_test_path(struct task_group *tg, char *buf, int size)
{
	if (!tg)
		return 0;

	return autogroup_path(tg, buf, size);
}

static void sched_autogroup_test_show(struct seq_file *m, char *buf,
				      size_t size)
{
	memset(m, 0, sizeof(*m));
	memset(buf, 0, size);
	m->buf = buf;
	m->size = size;
	proc_sched_autogroup_show_task(current, m);
}

static bool sched_autogroup_test_wait_free(unsigned int before)
{
	unsigned int index;

	for (index = 0; index < 100; index++) {
		rcu_barrier();
		rcu_barrier();
#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
		if (rust_sched_autogroup_test_count(
			    RUST_SCHED_AUTOGROUP_STAGE_FREE) > before)
			return true;
#else
		/*
		 * The complete C fallback has no stage counter; two grace
		 * barriers drain the scheduler release callbacks.
		 */
		return true;
#endif
		usleep_range(1000, 2000);
	}

	return false;
}

static void sched_autogroup_test_public_lifecycle(struct kunit *test)
{
	struct task_group *tg, *root;
	struct signal_struct *signal;
	struct seq_file m;
	char path[64];
	char show[128];
	int err;

	sched_autogroup_test_set_enabled(true);
	sched_autogroup_detach(current);

	sched_autogroup_create_attach(current);
	tg = sched_autogroup_test_current_task_group(current);
	root = sched_autogroup_test_root_task_group();
	KUNIT_EXPECT_NOT_NULL(test, tg);
	KUNIT_EXPECT_PTR_NE(test, tg, root);
	KUNIT_EXPECT_GT(test, sched_autogroup_test_path(tg, path, sizeof(path)),
			0);
	KUNIT_EXPECT_TRUE(test, strstarts(path, "/autogroup-"));

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
	sched_autogroup_test_reset_rate();
#endif
	err = proc_sched_autogroup_set_nice(current, 7);
	KUNIT_EXPECT_EQ(test, 0, err);
	sched_autogroup_test_show(&m, show, sizeof(show));
	KUNIT_EXPECT_TRUE(test, strstr(show, "/autogroup-"));
	KUNIT_EXPECT_TRUE(test, strstr(show, "nice 7"));

	signal = kunit_kzalloc(test, sizeof(*signal), GFP_KERNEL);
	KUNIT_EXPECT_NOT_NULL(test, signal);
	if (signal) {
		sched_autogroup_fork(signal);
		KUNIT_EXPECT_NOT_NULL(
			test, sched_autogroup_test_signal_task_group(signal));
		sched_autogroup_exit(signal);
	}

	sched_autogroup_exit_task(current);
	sched_autogroup_detach(current);
	tg = sched_autogroup_test_current_task_group(current);
	KUNIT_EXPECT_EQ(test, 0,
			sched_autogroup_test_path(tg, path, sizeof(path)));
	sched_autogroup_test_show(&m, show, sizeof(show));
	KUNIT_EXPECT_EQ(test, 0U, m.count);
	KUNIT_EXPECT_TRUE(test, sched_autogroup_test_wait_free(0));
}

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE

static void sched_autogroup_test_reference_state(struct kunit *test)
{
	struct signal_struct *signal;
	struct task_group *tg, *signal_tg, *root;
	char path[64];
	unsigned int before;

	rust_sched_autogroup_test_reset();
	sched_autogroup_test_set_enabled(true);
	sched_autogroup_detach(current);
	sched_autogroup_create_attach(current);
	tg = sched_autogroup_test_current_task_group(current);
	root = sched_autogroup_test_root_task_group();
	KUNIT_ASSERT_NOT_NULL(test, tg);
	KUNIT_ASSERT_PTR_NE(test, tg, root);

	signal = kunit_kzalloc(test, sizeof(*signal), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, signal);
	sched_autogroup_fork(signal);
	signal_tg = sched_autogroup_test_signal_task_group(signal);
	KUNIT_ASSERT_PTR_EQ(test, signal_tg, tg);
	KUNIT_EXPECT_GT(test, autogroup_path(tg, path, sizeof(path)), 0);

	sched_autogroup_detach(current);
	before = rust_sched_autogroup_test_count(
		RUST_SCHED_AUTOGROUP_STAGE_FREE);
	rcu_barrier();
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, before,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_FREE));
	KUNIT_EXPECT_GT(test, autogroup_path(signal_tg, path, sizeof(path)), 0);

	sched_autogroup_exit(signal);
	KUNIT_EXPECT_TRUE(test, sched_autogroup_test_wait_free(before));
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_FORK_PUBLISHED),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_EXIT_DROPPED),
			1U);
}

static void sched_autogroup_test_selection_state(struct kunit *test)
{
	struct task_struct *exiting;
	struct task_group *root, *selected, *autogroup_tg;
	struct task_group *nonselected;
	char path[64];

	rust_sched_autogroup_test_reset();
	sched_autogroup_test_set_enabled(true);
	sched_autogroup_detach(current);
	root = sched_autogroup_test_root_task_group();
	KUNIT_EXPECT_TRUE(test, rust_sched_autogroup_test_initialized());
	KUNIT_EXPECT_TRUE(test, task_wants_autogroup(current, root));
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));

	exiting = kunit_kzalloc(test, sizeof(*exiting), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, exiting);
	exiting->flags = PF_EXITING;
	KUNIT_EXPECT_FALSE(test, task_wants_autogroup(exiting, root));

	sched_autogroup_create_attach(current);
	autogroup_tg = sched_autogroup_test_current_task_group(current);
	KUNIT_ASSERT_PTR_NE(test, autogroup_tg, root);
	KUNIT_EXPECT_FALSE(test, task_wants_autogroup(current, autogroup_tg));
	selected = autogroup_task_group(current, root);
	KUNIT_EXPECT_PTR_EQ(test, autogroup_tg, selected);
	KUNIT_EXPECT_GT(test,
			sched_autogroup_test_path(selected, path, sizeof(path)),
			0);

	setup_autogroup(NULL);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	sched_autogroup_test_set_enabled(true);
	KUNIT_EXPECT_PTR_EQ(test, autogroup_tg,
			    autogroup_task_group(current, root));
	sched_autogroup_detach(current);
	nonselected = sched_autogroup_test_current_task_group(current);
	KUNIT_EXPECT_PTR_EQ(test, root, nonselected);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_SETUP),
			1U);
	sched_autogroup_test_wait_free(0);
}

static void sched_autogroup_test_nice_update_state(struct kunit *test)
{
	struct seq_file m;
	struct task_group *tg, *root;
	char show[128];
	char path[64];
	int err;

	rust_sched_autogroup_test_reset();
	sched_autogroup_test_set_enabled(true);
	sched_autogroup_detach(current);
	sched_autogroup_create_attach(current);
	tg = sched_autogroup_test_current_task_group(current);
	root = sched_autogroup_test_root_task_group();
	KUNIT_ASSERT_PTR_NE(test, tg, root);

	sched_autogroup_test_reset_rate();
	err = proc_sched_autogroup_set_nice(current, 5);
	KUNIT_EXPECT_EQ(test, 0, err);
	sched_autogroup_test_show(&m, show, sizeof(show));
	KUNIT_EXPECT_TRUE(test, strstr(show, "nice 5"));

	rust_sched_autogroup_test_fail_next(
		RUST_SCHED_AUTOGROUP_FAIL_NICE_SHARES);
	sched_autogroup_test_reset_rate();
	err = proc_sched_autogroup_set_nice(current, 6);
	KUNIT_EXPECT_EQ(test, -ENOMEM, err);
	sched_autogroup_test_show(&m, show, sizeof(show));
	KUNIT_EXPECT_TRUE(test, strstr(show, "nice 5"));
	KUNIT_EXPECT_FALSE(test, strstr(show, "nice 6"));
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_autogroup_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_NICE_ROLLBACK));

	sched_autogroup_test_reset_rate();
	err = proc_sched_autogroup_set_nice(current, 6);
	KUNIT_EXPECT_EQ(test, 0, err);
	sched_autogroup_test_show(&m, show, sizeof(show));
	KUNIT_EXPECT_TRUE(test, strstr(show, "nice 6"));
	KUNIT_EXPECT_GT(test, autogroup_path(tg, path, sizeof(path)), 0);
	sched_autogroup_detach(current);
	sched_autogroup_test_wait_free(0);
}

static void sched_autogroup_test_failure_rollback(struct kunit *test)
{
	struct task_group *root;
	char path[64];
	unsigned int index;

	rust_sched_autogroup_test_reset();
	sched_autogroup_test_set_enabled(true);
	sched_autogroup_detach(current);
	root = sched_autogroup_test_root_task_group();

	rust_sched_autogroup_test_fail_next(RUST_SCHED_AUTOGROUP_FAIL_ALLOC);
	sched_autogroup_create_attach(current);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	KUNIT_EXPECT_EQ(
		test, 0,
		autogroup_path(sched_autogroup_test_current_task_group(current),
			       path, sizeof(path)));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_CREATE_ALLOC));

	rust_sched_autogroup_test_fail_next(
		RUST_SCHED_AUTOGROUP_FAIL_GROUP_CREATE);
	sched_autogroup_create_attach(current);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_CREATE_GROUP));

	rust_sched_autogroup_test_fail_next(
		RUST_SCHED_AUTOGROUP_FAIL_ATTACH_PUBLISH);
	sched_autogroup_create_attach(current);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_ATTACH_LOCKED),
			1U);

	rust_sched_autogroup_test_fail_next(
		RUST_SCHED_AUTOGROUP_FAIL_THREAD_MOVE);
	sched_autogroup_create_attach(current);
	KUNIT_EXPECT_PTR_EQ(test, root, autogroup_task_group(current, root));
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_ATTACH_ROLLBACK),
			1U);
	KUNIT_EXPECT_GE(test,
			rust_sched_autogroup_test_count(
				RUST_SCHED_AUTOGROUP_STAGE_THREAD_MOVE),
			2U);
	KUNIT_EXPECT_EQ(test, 4U, rust_sched_autogroup_test_failure_count());

	for (index = 0; index < 4; index++) {
		sched_autogroup_test_reset_rate();
		sched_autogroup_create_attach(current);
		KUNIT_EXPECT_PTR_NE(test, root,
				    autogroup_task_group(current, root));
		sched_autogroup_detach(current);
		KUNIT_EXPECT_PTR_EQ(test, root,
				    autogroup_task_group(current, root));
	}
	KUNIT_EXPECT_TRUE(test, sched_autogroup_test_wait_free(0));
}

struct sched_autogroup_test_worker {
	struct completion *gate;
	struct completion started;
	struct completion done;
	unsigned int errors;
};

struct sched_autogroup_test_workers {
	struct completion gate;
	struct sched_autogroup_test_worker workers[SCHED_AUTOGROUP_TEST_WORKERS];
	struct task_struct *tasks[SCHED_AUTOGROUP_TEST_WORKERS];
};

static const char *const
	sched_autogroup_test_worker_names[SCHED_AUTOGROUP_TEST_WORKERS] = {
		"sched-autogroup-test-0",
		"sched-autogroup-test-1",
		"sched-autogroup-test-2",
		"sched-autogroup-test-3",
	};

static int sched_autogroup_test_worker_fn(void *data)
{
	struct sched_autogroup_test_worker *worker = data;
	struct task_group *tg;
	char path[64];
	unsigned int index;

	complete(&worker->started);
	wait_for_completion(worker->gate);

	for (index = 0; index < SCHED_AUTOGROUP_TEST_ITERATIONS; index++) {
		sched_autogroup_create_attach(current);
		tg = sched_autogroup_test_current_task_group(current);
		if (autogroup_path(tg, path, sizeof(path)) <= 0 ||
		    !strstarts(path, "/autogroup-")) {
			worker->errors++;
			break;
		}
		sched_autogroup_detach(current);
		tg = sched_autogroup_test_current_task_group(current);
		if (autogroup_path(tg, path, sizeof(path))) {
			worker->errors++;
			break;
		}
	}
	sched_autogroup_detach(current);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void sched_autogroup_test_concurrent_four_workers(struct kunit *test)
{
	struct sched_autogroup_test_workers *workers;
	struct task_struct *task;
	unsigned int index;

	if (num_online_cpus() < SCHED_AUTOGROUP_TEST_WORKERS) {
		kunit_skip(test,
			   "four-worker autogroup state requires four CPUs");
		return;
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->gate);
	sched_autogroup_test_set_enabled(true);

	for (index = 0; index < SCHED_AUTOGROUP_TEST_WORKERS; index++) {
		struct sched_autogroup_test_worker *worker =
			&workers->workers[index];
		unsigned int cpu = index % num_online_cpus();

		worker->gate = &workers->gate;
		init_completion(&worker->started);
		init_completion(&worker->done);
		worker->errors = 0;
		task = kthread_create_on_cpu(
			sched_autogroup_test_worker_fn, worker, cpu,
			sched_autogroup_test_worker_names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		workers->tasks[index] = task;
		wake_up_process(task);
	}
	for (index = 0; index < SCHED_AUTOGROUP_TEST_WORKERS; index++)
		KUNIT_ASSERT_TRUE(test,
				  wait_for_completion_timeout(
					  &workers->workers[index].started,
					  SCHED_AUTOGROUP_TEST_TIMEOUT));
	complete_all(&workers->gate);
	for (index = 0; index < SCHED_AUTOGROUP_TEST_WORKERS; index++) {
		struct sched_autogroup_test_worker *worker =
			&workers->workers[index];

		KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
						&worker->done,
						SCHED_AUTOGROUP_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0U, READ_ONCE(worker->errors));
		kthread_stop(workers->tasks[index]);
		workers->tasks[index] = NULL;
	}
	sched_autogroup_test_wait_free(0);
}

#endif /* CONFIG_RUST_SCHED_AUTOGROUP_STATE */

static struct kunit_case sched_autogroup_state_test_cases[] = {
	KUNIT_CASE(sched_autogroup_test_public_lifecycle),
#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
	KUNIT_CASE(sched_autogroup_test_reference_state),
	KUNIT_CASE(sched_autogroup_test_selection_state),
	KUNIT_CASE(sched_autogroup_test_nice_update_state),
	KUNIT_CASE(sched_autogroup_test_failure_rollback),
	KUNIT_CASE(sched_autogroup_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite sched_autogroup_state_test_suite = {
	.name = "sched-autogroup-state",
	.test_cases = sched_autogroup_state_test_cases,
};

kunit_test_suite(sched_autogroup_state_test_suite);
