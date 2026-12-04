// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cgroup.h>
#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/percpu-refcount.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <uapi/linux/wait.h>

#define CGROUP_CSS_TEST_WORKERS 4
#define CGROUP_CSS_TEST_ROUNDS 1000
#define CGROUP_CSS_TEST_TIMEOUT_MS 30000

struct cgroup_css_test_context {
	struct cgroup_subsys_state css;
	struct completion released;
	atomic_t releases;
};

struct cgroup_css_test_worker {
	struct cgroup_subsys_state *css;
	atomic_t *ready;
	atomic_t *go;
	atomic_t *done;
	atomic_t *successes;
	atomic_t *errors;
	unsigned long deadline;
};

static void cgroup_css_test_release(struct percpu_ref *ref)
{
	struct cgroup_css_test_context *ctx =
		container_of(ref, struct cgroup_css_test_context, css.refcnt);

	atomic_inc(&ctx->releases);
	complete(&ctx->released);
}

static struct cgroup_css_test_context *cgroup_css_test_init(struct kunit *test,
							    unsigned int flags)
{
	struct cgroup_css_test_context *ctx;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	init_completion(&ctx->released);
	atomic_set(&ctx->releases, 0);
	ret = percpu_ref_init(&ctx->css.refcnt, cgroup_css_test_release, flags,
			      GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	return ctx;
}

static bool cgroup_css_test_wait(struct completion *completion)
{
	unsigned long timeout;

	timeout = msecs_to_jiffies(CGROUP_CSS_TEST_TIMEOUT_MS);
	return wait_for_completion_timeout(completion, timeout);
}

static void cgroup_css_test_finish(struct kunit *test,
				   struct cgroup_css_test_context *ctx)
{
	if (!percpu_ref_is_dying(&ctx->css.refcnt))
		percpu_ref_kill(&ctx->css.refcnt);
	if (!percpu_ref_is_zero(&ctx->css.refcnt))
		KUNIT_EXPECT_TRUE(test, cgroup_css_test_wait(&ctx->released));
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->releases), 1);
	KUNIT_EXPECT_TRUE(test, percpu_ref_is_zero(&ctx->css.refcnt));

	rcu_barrier();
	percpu_ref_exit(&ctx->css.refcnt);
}

static void cgroup_css_test_dispatch(struct kunit *test)
{
	struct cgroup_css_test_context *ctx;
	bool tryget;
	bool online;

	ctx = cgroup_css_test_init(test, PERCPU_REF_INIT_ATOMIC);

	css_get(&ctx->css);
	css_get_many(&ctx->css, 3);
	tryget = css_tryget(&ctx->css);
	KUNIT_EXPECT_TRUE(test, tryget);
	if (tryget)
		css_put(&ctx->css);
	online = css_tryget_online(&ctx->css);
	KUNIT_EXPECT_TRUE(test, online);
	if (online)
		css_put(&ctx->css);
	css_put_many(&ctx->css, 3);
	css_put(&ctx->css);

	percpu_ref_kill(&ctx->css.refcnt);
	KUNIT_EXPECT_TRUE(test, cgroup_css_test_wait(&ctx->released));
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->releases), 1);
	KUNIT_EXPECT_TRUE(test, percpu_ref_is_zero(&ctx->css.refcnt));
	KUNIT_EXPECT_FALSE(test, css_tryget(&ctx->css));
	KUNIT_EXPECT_FALSE(test, css_tryget_online(&ctx->css));

	rcu_barrier();
	percpu_ref_exit(&ctx->css.refcnt);
}

static void cgroup_css_test_no_ref(struct kunit *test)
{
	struct cgroup_css_test_context *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->css.flags = CSS_NO_REF;

	css_get(&ctx->css);
	css_get_many(&ctx->css, 7);
	KUNIT_EXPECT_TRUE(test, css_tryget(&ctx->css));
	KUNIT_EXPECT_TRUE(test, css_tryget_online(&ctx->css));
	css_put_many(&ctx->css, 7);
	css_put(&ctx->css);

	KUNIT_EXPECT_EQ(test, ctx->css.flags, CSS_NO_REF);
	KUNIT_EXPECT_EQ(test, atomic_read(&ctx->releases), 0);
}

static int cgroup_css_test_worker_fn(void *data)
{
	struct cgroup_css_test_worker *worker = data;
	int i;

	atomic_inc(worker->ready);
	while (!atomic_read(worker->go)) {
		if (kthread_should_stop())
			return 0;
		cond_resched();
	}

	for (i = 0; i < CGROUP_CSS_TEST_ROUNDS;) {
		bool tryget;
		bool online;

		if (time_after_eq(jiffies, worker->deadline))
			break;
		css_get(worker->css);
		css_get_many(worker->css, 2);
		tryget = css_tryget(worker->css);
		online = css_tryget_online(worker->css);
		if (tryget)
			css_put(worker->css);
		if (online)
			css_put(worker->css);
		css_put_many(worker->css, 2);
		css_put(worker->css);

		if (!tryget || !online) {
			atomic_inc(worker->errors);
			break;
		}
		atomic_inc(worker->successes);
		i++;
		cond_resched();
	}
	if (i != CGROUP_CSS_TEST_ROUNDS)
		atomic_inc(worker->errors);

	atomic_inc(worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void cgroup_css_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[CGROUP_CSS_TEST_WORKERS] = {};
	struct cgroup_css_test_worker workers[CGROUP_CSS_TEST_WORKERS];
	struct cgroup_css_test_context *ctx;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t go = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t successes = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	unsigned long deadline;
	bool all_ready;
	int started = 0;
	int i;

	ctx = cgroup_css_test_init(test, PERCPU_REF_INIT_ATOMIC);
	deadline = jiffies + msecs_to_jiffies(CGROUP_CSS_TEST_TIMEOUT_MS);
	for (i = 0; i < CGROUP_CSS_TEST_WORKERS; i++) {
		workers[i].css = &ctx->css;
		workers[i].ready = &ready;
		workers[i].go = &go;
		workers[i].done = &done;
		workers[i].successes = &successes;
		workers[i].errors = &errors;
		workers[i].deadline = deadline;
		tasks[i] = kthread_run(cgroup_css_test_worker_fn, &workers[i],
				       "cgroup-css-worker-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started++;
	}

	while (atomic_read(&ready) != CGROUP_CSS_TEST_WORKERS &&
	       time_before(jiffies, deadline))
		cond_resched();

	all_ready = atomic_read(&ready) == CGROUP_CSS_TEST_WORKERS;
	if (started == CGROUP_CSS_TEST_WORKERS && all_ready) {
		atomic_set(&go, 1);
		while (atomic_read(&done) != CGROUP_CSS_TEST_WORKERS &&
		       time_before(jiffies, deadline))
			cond_resched();
	} else if (started != CGROUP_CSS_TEST_WORKERS) {
		KUNIT_FAIL(test, "failed to start all cgroup CSS workers");
	} else {
		KUNIT_FAIL(test, "cgroup CSS workers did not become ready");
	}

	atomic_set(&go, 1);
	for (i = 0; i < started; i++)
		kthread_stop(tasks[i]);

	if (started == CGROUP_CSS_TEST_WORKERS && all_ready) {
		KUNIT_EXPECT_EQ(test, atomic_read(&done),
				CGROUP_CSS_TEST_WORKERS);
		KUNIT_EXPECT_EQ(test, atomic_read(&successes),
				CGROUP_CSS_TEST_WORKERS *
					CGROUP_CSS_TEST_ROUNDS);
		KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);
	}

	cgroup_css_test_finish(test, ctx);
}

static struct kunit_case cgroup_css_test_cases[] = {
	KUNIT_CASE(cgroup_css_test_dispatch),
	KUNIT_CASE(cgroup_css_test_no_ref),
	KUNIT_CASE(cgroup_css_test_concurrent),
	{}
};

static struct kunit_suite cgroup_css_test_suite = {
	.name = "cgroup_css",
	.test_cases = cgroup_css_test_cases,
};

kunit_test_suite(cgroup_css_test_suite);
