// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cgroup-task-migration-state-rust.h>
#include <linux/cgroup.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>

#include "../../kernel/cgroup/cgroup-internal.h"

#define CGROUP_MIGRATION_WORKERS 4
#define CGROUP_MIGRATION_REPEATS 64
#define CGROUP_MIGRATION_TIMEOUT (5 * HZ)

struct cgroup_migration_iter_fixture {
	struct cgroup_taskset tset;
	struct css_set src;
	struct css_set dst;
	struct cgroup_subsys_state src_css;
	struct cgroup_subsys_state dst_css;
	struct task_struct task[2];
};

struct cgroup_migration_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	struct cgroup_migration_iter_fixture fixture;
	struct cgroup cgrp;
	int loops;
	int errors;
};

static void cgroup_migration_init_iter_fixture(
	struct cgroup_migration_iter_fixture *fixture)
{
	memset(fixture, 0, sizeof(*fixture));
	INIT_LIST_HEAD(&fixture->tset.src_csets);
	INIT_LIST_HEAD(&fixture->tset.dst_csets);
	fixture->tset.csets = &fixture->tset.src_csets;

	INIT_LIST_HEAD(&fixture->src.mg_tasks);
	INIT_LIST_HEAD(&fixture->src.mg_node);
	INIT_LIST_HEAD(&fixture->dst.mg_tasks);
	INIT_LIST_HEAD(&fixture->dst.mg_node);
	fixture->src.mg_dst_cset = &fixture->dst;

	fixture->src.subsys[0] = &fixture->src_css;
	fixture->dst.subsys[0] = &fixture->dst_css;
	INIT_LIST_HEAD(&fixture->task[0].cg_list);
	INIT_LIST_HEAD(&fixture->task[1].cg_list);
	list_add_tail(&fixture->task[0].cg_list, &fixture->src.mg_tasks);
	list_add_tail(&fixture->task[1].cg_list, &fixture->src.mg_tasks);
	list_add_tail(&fixture->src.mg_node, &fixture->tset.src_csets);
	list_add_tail(&fixture->dst.mg_node, &fixture->tset.dst_csets);
}

static struct css_set *cgroup_migration_current_css(void)
{
	struct css_set *cset;

	spin_lock_irq(&css_set_lock);
	cset = task_css_set(current);
	spin_unlock_irq(&css_set_lock);

	return cset;
}

static struct cgroup *cgroup_migration_current_dfl_cgroup(void)
{
	struct cgroup *cgrp;

	spin_lock_irq(&css_set_lock);
	cgrp = task_dfl_cgroup(current);
	spin_unlock_irq(&css_set_lock);

	return cgrp;
}

static struct cgroup *cgroup_migration_test_cgrp(struct kunit *test)
{
	struct cgroup *cgrp;
	struct cgroup *threaded;

	cgrp = kunit_kzalloc(test, sizeof(*cgrp), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, cgrp);
	threaded = kunit_kzalloc(test, sizeof(*threaded), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, threaded);

	cgrp->root = &cgrp_dfl_root;
	cgrp->dom_cgrp = cgrp;
	cgrp->self.parent = &cgrp_dfl_root.cgrp.self;

	KUNIT_EXPECT_EQ(test, 0, cgroup_migrate_vet_dst(&cgrp_dfl_root.cgrp));
	KUNIT_EXPECT_EQ(test, 0, cgroup_migrate_vet_dst(cgrp));

	cgrp->nr_populated_domain_children = 1;
	cgrp->subtree_control = 1;
	KUNIT_EXPECT_EQ(test, -EBUSY, cgroup_migrate_vet_dst(cgrp));

	cgrp->nr_populated_domain_children = 0;
	cgrp->root = NULL;
	KUNIT_EXPECT_EQ(test, 0, cgroup_migrate_vet_dst(cgrp));

	cgrp->root = &cgrp_dfl_root;
	cgrp->nr_populated_domain_children = 1;
	threaded->dom_cgrp = cgrp;
	cgrp->dom_cgrp = threaded;
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, cgroup_migrate_vet_dst(cgrp));

	return cgrp;
}

static void cgroup_task_migration_vet_dst(struct kunit *test)
{
	cgroup_migration_test_cgrp(test);
}

static void cgroup_task_migration_taskset_iter(struct kunit *test)
{
	struct cgroup_migration_iter_fixture *fixture;
	struct cgroup_subsys_state *css;
	struct task_struct *task;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	cgroup_migration_init_iter_fixture(fixture);
	fixture->tset.ssid = 0;

	css = NULL;
	task = cgroup_taskset_first(&fixture->tset, &css);
	KUNIT_EXPECT_PTR_EQ(test, task, &fixture->task[0]);
	KUNIT_EXPECT_PTR_EQ(test, css, &fixture->dst_css);

	css = NULL;
	task = cgroup_taskset_next(&fixture->tset, &css);
	KUNIT_EXPECT_PTR_EQ(test, task, &fixture->task[1]);
	KUNIT_EXPECT_PTR_EQ(test, css, &fixture->dst_css);

	KUNIT_EXPECT_NULL(test, cgroup_taskset_next(&fixture->tset, &css));

	fixture->src.mg_dst_cset = NULL;
	css = NULL;
	task = cgroup_taskset_first(&fixture->tset, &css);
	KUNIT_EXPECT_PTR_EQ(test, task, &fixture->task[0]);
	KUNIT_EXPECT_PTR_EQ(test, css, &fixture->src_css);
}

static void cgroup_task_migration_source_lifecycle(struct kunit *test)
{
	DEFINE_CGROUP_MGCTX(mgctx);
	DEFINE_CGROUP_MGCTX(prepare_ctx);
	struct css_set *source;
	struct cgroup *destination;
	int ret;

	source = cgroup_migration_current_css();
	destination = cgroup_migration_current_dfl_cgroup();

	cgroup_lock();
	spin_lock_irq(&css_set_lock);
	cgroup_migrate_add_src(source, destination, &mgctx);
	spin_unlock_irq(&css_set_lock);
	KUNIT_EXPECT_PTR_EQ(test, source->mg_src_cgrp, destination);
	KUNIT_EXPECT_PTR_EQ(test, source->mg_dst_cgrp, destination);
	KUNIT_EXPECT_TRUE(test, !list_empty(&mgctx.preloaded_src_csets));
	cgroup_migrate_finish(&mgctx);
	KUNIT_EXPECT_NULL(test, source->mg_src_cgrp);
	KUNIT_EXPECT_NULL(test, source->mg_dst_cgrp);
	KUNIT_EXPECT_NULL(test, source->mg_dst_cset);
	KUNIT_EXPECT_TRUE(test, list_empty(&source->mg_src_preload_node));

	spin_lock_irq(&css_set_lock);
	cgroup_migrate_add_src(source, destination, &prepare_ctx);
	spin_unlock_irq(&css_set_lock);
	ret = cgroup_migrate_prepare_dst(&prepare_ctx);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, list_empty(&prepare_ctx.preloaded_src_csets));
	KUNIT_EXPECT_TRUE(test, list_empty(&prepare_ctx.preloaded_dst_csets));
	cgroup_migrate_finish(&prepare_ctx);

	cgroup_attach_lock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	ret = cgroup_attach_task(destination, current, false);
	cgroup_attach_unlock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	cgroup_unlock();
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, cgroup_migration_current_css(), source);
}

static void cgroup_task_migration_procs_roundtrip(struct kunit *test)
{
	enum cgroup_attach_lock_mode mode = CGRP_ATTACH_LOCK_NONE;
	struct task_struct *task;
	char invalid[] = "not-a-pid";
	char current_pid[24];
	unsigned int saved_flags = current->flags;
	unsigned long no_migration = current->no_cgroup_migration;

	task = cgroup_procs_write_start(invalid, false, &mode);
	KUNIT_EXPECT_TRUE(test, IS_ERR(task));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(task));

	current->flags &= ~PF_NO_SETAFFINITY;
	current->no_cgroup_migration = 0;
	snprintf(current_pid, sizeof(current_pid), "%d", task_pid_vnr(current));

	cgroup_lock();
	task = cgroup_procs_write_start(current_pid, false, &mode);
	KUNIT_EXPECT_FALSE(test, IS_ERR(task));
	if (!IS_ERR(task)) {
		KUNIT_EXPECT_PTR_EQ(test, task, current);
		KUNIT_EXPECT_TRUE(
			test, mode == CGRP_ATTACH_LOCK_GLOBAL ||
				      mode == CGRP_ATTACH_LOCK_PER_THREADGROUP);
		cgroup_procs_write_finish(task, mode);
	}

	task = cgroup_procs_write_start(current_pid, true, &mode);
	KUNIT_EXPECT_FALSE(test, IS_ERR(task));
	if (!IS_ERR(task)) {
		KUNIT_EXPECT_PTR_EQ(test, task, current->group_leader);
		cgroup_procs_write_finish(task, mode);
	}
	cgroup_unlock();

	current->flags = saved_flags;
	current->no_cgroup_migration = no_migration;
}

static int cgroup_task_migration_worker(void *data)
{
	struct cgroup_migration_worker *worker = data;
	struct cgroup_migration_iter_fixture *fixture = &worker->fixture;
	struct cgroup_subsys_state *css;
	struct task_struct *task;
	int round;

	cgroup_migration_init_iter_fixture(fixture);
	fixture->tset.ssid = 0;
	worker->cgrp.root = NULL;
	complete(&worker->ready);
	wait_for_completion(&worker->go);

	for (round = 0; round < CGROUP_MIGRATION_REPEATS; round++) {
		task = cgroup_taskset_first(&fixture->tset, &css);
		if (task != &fixture->task[0])
			worker->errors++;
		task = cgroup_taskset_next(&fixture->tset, &css);
		if (task != &fixture->task[1])
			worker->errors++;
		task = cgroup_taskset_next(&fixture->tset, &css);
		if (task)
			worker->errors++;
		if (cgroup_migrate_vet_dst(&worker->cgrp))
			worker->errors++;
		worker->loops++;
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void cgroup_task_migration_concurrent(struct kunit *test)
{
	struct cgroup_migration_worker *workers;
	struct task_struct *tasks[CGROUP_MIGRATION_WORKERS] = {};
	unsigned long timeout;
	int started = 0;
	int i;

	workers = kunit_kcalloc(test, CGROUP_MIGRATION_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (i = 0; i < CGROUP_MIGRATION_WORKERS; i++) {
		init_completion(&workers[i].ready);
		init_completion(&workers[i].go);
		init_completion(&workers[i].done);
		tasks[i] = kthread_run(cgroup_task_migration_worker,
				       &workers[i], "cgroup-migration-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started++;
	}

	KUNIT_EXPECT_EQ(test, CGROUP_MIGRATION_WORKERS, started);
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].ready,
						      CGROUP_MIGRATION_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
		complete(&workers[i].go);
	}
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].done,
						      CGROUP_MIGRATION_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}
	for (i = 0; i < started; i++)
		kthread_stop(tasks[i]);
	for (i = 0; i < started; i++) {
		KUNIT_EXPECT_EQ(test, workers[i].loops,
				CGROUP_MIGRATION_REPEATS);
		KUNIT_EXPECT_EQ(test, 0, workers[i].errors);
	}
}

static void cgroup_task_migration_repeat(struct kunit *test)
{
	struct cgroup *destination = cgroup_migration_current_dfl_cgroup();
	struct css_set *source = cgroup_migration_current_css();
	int ret;
	int round;

	cgroup_lock();
	cgroup_attach_lock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	for (round = 0; round < CGROUP_MIGRATION_REPEATS; round++) {
		ret = cgroup_attach_task(destination, current,
					 (round & 1) != 0);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_PTR_EQ(test, cgroup_migration_current_css(),
				    source);
	}
	cgroup_attach_unlock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	cgroup_unlock();
}

#ifdef CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE
static struct cgroup_migration_iter_fixture *
cgroup_migration_alloc_iter_fixture(struct kunit *test)
{
	struct cgroup_migration_iter_fixture *fixture;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	cgroup_migration_init_iter_fixture(fixture);
	fixture->tset.ssid = 0;
	return fixture;
}

static void cgroup_migration_exercise_add_task(struct kunit *test)
{
	struct cgroup_migration_iter_fixture *fixture;
	struct cgroup_mgctx mgctx;
	unsigned long flags;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	memset(fixture, 0, sizeof(*fixture));
	INIT_LIST_HEAD(&fixture->src.tasks);
	INIT_LIST_HEAD(&fixture->src.mg_tasks);
	INIT_LIST_HEAD(&fixture->src.task_iters);
	INIT_LIST_HEAD(&fixture->src.mg_node);
	INIT_LIST_HEAD(&fixture->dst.mg_node);
	INIT_LIST_HEAD(&fixture->task[0].cg_list);
	fixture->src.mg_src_cgrp = &cgrp_dfl_root.cgrp;
	fixture->src.mg_dst_cset = &fixture->dst;
	rcu_assign_pointer(fixture->task[0].cgroups, &fixture->src);
	list_add_tail(&fixture->task[0].cg_list, &fixture->src.tasks);
	rust_helper_cgroup_migration_init_mgctx(&mgctx);

	spin_lock_irqsave(&css_set_lock, flags);
	cgroup_migrate_add_task(&fixture->task[0], &mgctx);
	spin_unlock_irqrestore(&css_set_lock, flags);

	KUNIT_EXPECT_EQ(test, 1, mgctx.tset.nr_tasks);
	KUNIT_EXPECT_TRUE(test, !list_empty(&fixture->task[0].cg_list));
	KUNIT_EXPECT_TRUE(test, !list_empty(&fixture->src.mg_tasks));
	KUNIT_EXPECT_TRUE(test, !list_empty(&fixture->src.mg_node));
	KUNIT_EXPECT_TRUE(test, !list_empty(&fixture->dst.mg_node));

	list_del_init(&fixture->task[0].cg_list);
	list_del_init(&fixture->src.mg_node);
	list_del_init(&fixture->dst.mg_node);
}

static void cgroup_task_migration_direct_entries(struct kunit *test)
{
	struct cgroup_migration_iter_fixture *fixture;
	DEFINE_CGROUP_MGCTX(mgctx);
	DEFINE_CGROUP_MGCTX(finish_ctx);
	struct css_set *source = cgroup_migration_current_css();
	struct cgroup *destination = cgroup_migration_current_dfl_cgroup();
	struct cgroup_mgctx empty_ctx;
	enum cgroup_attach_lock_mode mode = CGRP_ATTACH_LOCK_NONE;
	struct cgroup_subsys_state *css;
	struct task_struct *task;
	unsigned long no_migration = current->no_cgroup_migration;
	unsigned int saved_flags = current->flags;
	u32 entry;
	int ret;

	fixture = cgroup_migration_alloc_iter_fixture(test);
	rust_cgroup_migration_test_scope(true);
	rust_cgroup_migration_test_reset();
	rust_cgroup_migration_test_capture(true);

	task = cgroup_taskset_first(&fixture->tset, &css);
	KUNIT_EXPECT_PTR_EQ(test, task, &fixture->task[0]);
	task = cgroup_taskset_next(&fixture->tset, &css);
	KUNIT_EXPECT_PTR_EQ(test, task, &fixture->task[1]);
	cgroup_migrate_vet_dst(&cgrp_dfl_root.cgrp);

	cgroup_migration_exercise_add_task(test);
	rust_helper_cgroup_migration_init_mgctx(&empty_ctx);
	KUNIT_EXPECT_EQ(test, 0, cgroup_migrate_execute(&empty_ctx));

	cgroup_lock();
	spin_lock_irq(&css_set_lock);
	cgroup_migrate_add_src(source, destination, &finish_ctx);
	spin_unlock_irq(&css_set_lock);
	cgroup_migrate_finish(&finish_ctx);

	spin_lock_irq(&css_set_lock);
	cgroup_migrate_add_src(source, destination, &mgctx);
	spin_unlock_irq(&css_set_lock);
	ret = cgroup_migrate_prepare_dst(&mgctx);
	KUNIT_EXPECT_EQ(test, 0, ret);
	ret = cgroup_migrate(current, false, &mgctx);
	KUNIT_EXPECT_EQ(test, 0, ret);
	cgroup_migrate_finish(&mgctx);

	cgroup_attach_lock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	ret = cgroup_attach_task(destination, current, false);
	cgroup_attach_unlock(CGRP_ATTACH_LOCK_GLOBAL, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);

	current->flags &= ~PF_NO_SETAFFINITY;
	current->no_cgroup_migration = 0;
	{
		char pid[] = "0";

		task = cgroup_procs_write_start(pid, false, &mode);
		KUNIT_EXPECT_FALSE(test, IS_ERR(task));
		cgroup_procs_write_finish(task, mode);
	}
	current->flags = saved_flags;
	current->no_cgroup_migration = no_migration;
	cgroup_unlock();

	rust_cgroup_migration_test_capture(false);
	for (entry = RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_TASK;
	     entry <= RUST_CGROUP_MIGRATION_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT_MSG(
			test,
			rust_cgroup_migration_test_count(
				entry,
				RUST_CGROUP_MIGRATION_TEST_STAGE_COMPLETE),
			0, "entry %u", entry);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_cgroup_migration_test_failure_count());
}

static void cgroup_task_migration_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;

	rust_cgroup_migration_test_scope(true);
	for (entry = RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_TASK;
	     entry <= RUST_CGROUP_MIGRATION_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_CGROUP_MIGRATION_TEST_STAGE_ENTRY;
		     stage <= RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS;
		     stage++) {
			rust_cgroup_migration_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_cgroup_migration_test_state_clear());
			rust_cgroup_migration_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_cgroup_migration_test_state_clear());
			rust_cgroup_migration_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_cgroup_migration_test_failure_count());
			KUNIT_EXPECT_GT(
				test,
				rust_cgroup_migration_test_count(
					entry,
					RUST_CGROUP_MIGRATION_TEST_STAGE_ENTRY),
				0);
			KUNIT_EXPECT_GT(
				test,
				rust_cgroup_migration_test_count(
					entry,
					RUST_CGROUP_MIGRATION_TEST_STAGE_ROLLBACK),
				0);
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_cgroup_migration_test_count(
					entry,
					RUST_CGROUP_MIGRATION_TEST_STAGE_COMPLETE));
		}
	}
}

static void cgroup_task_migration_rollback(struct kunit *test)
{
	DEFINE_CGROUP_MGCTX(mgctx);
	struct css_set *source = cgroup_migration_current_css();
	struct cgroup *destination = cgroup_migration_current_dfl_cgroup();
	struct cgroup_mgctx empty_ctx;
	enum cgroup_attach_lock_mode mode = CGRP_ATTACH_LOCK_NONE;
	struct task_struct *task;
	unsigned long no_migration = current->no_cgroup_migration;
	unsigned int saved_flags = current->flags;
	char pid[] = "0";

	rust_cgroup_migration_test_scope(true);
	rust_cgroup_migration_test_reset();
	rust_cgroup_migration_test_fail_next(
		RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_SRC,
		RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS);
	rust_cgroup_migration_test_capture(true);
	cgroup_migrate_add_src(source, destination, &mgctx);
	rust_cgroup_migration_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_migration_test_failure_count());
	KUNIT_EXPECT_TRUE(test, list_empty(&mgctx.preloaded_src_csets));
	KUNIT_EXPECT_NULL(test, source->mg_src_cgrp);
	KUNIT_EXPECT_GT(test,
			rust_cgroup_migration_test_count(
				RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_SRC,
				RUST_CGROUP_MIGRATION_TEST_STAGE_ROLLBACK),
			0);

	rust_cgroup_migration_test_reset();
	rust_cgroup_migration_test_fail_next(
		RUST_CGROUP_MIGRATION_TEST_ENTRY_PROCS_START,
		RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS);
	rust_cgroup_migration_test_capture(true);
	current->flags &= ~PF_NO_SETAFFINITY;
	current->no_cgroup_migration = 0;
	cgroup_lock();
	task = cgroup_procs_write_start(pid, false, &mode);
	cgroup_unlock();
	rust_cgroup_migration_test_capture(false);
	KUNIT_EXPECT_TRUE(test, IS_ERR(task));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(task));
	current->flags = saved_flags;
	current->no_cgroup_migration = no_migration;
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_migration_test_failure_count());

	rust_cgroup_migration_test_reset();
	rust_helper_cgroup_migration_init_mgctx(&empty_ctx);
	rust_cgroup_migration_test_fail_next(
		RUST_CGROUP_MIGRATION_TEST_ENTRY_EXECUTE,
		RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS);
	rust_cgroup_migration_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EIO, cgroup_migrate_execute(&empty_ctx));
	rust_cgroup_migration_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_cgroup_migration_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, empty_ctx.tset.nr_tasks);
	KUNIT_EXPECT_TRUE(test, list_empty(&empty_ctx.tset.src_csets));
}

static void cgroup_task_migration_stage_order(struct kunit *test)
{
	u32 entry;

	rust_cgroup_migration_test_scope(true);
	rust_cgroup_migration_test_reset();
	rust_cgroup_migration_test_observe_all();
	for (entry = RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_TASK;
	     entry <= RUST_CGROUP_MIGRATION_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GT(test,
				rust_cgroup_migration_test_count(
					entry,
					RUST_CGROUP_MIGRATION_TEST_STAGE_ENTRY),
				0);
		KUNIT_EXPECT_GT(
			test,
			rust_cgroup_migration_test_count(
				entry,
				RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS),
			0);
		KUNIT_EXPECT_GT(
			test,
			rust_cgroup_migration_test_count(
				entry,
				RUST_CGROUP_MIGRATION_TEST_STAGE_COMPLETE),
			0);
		KUNIT_EXPECT_EQ(
			test, 0,
			rust_cgroup_migration_test_count(
				entry,
				RUST_CGROUP_MIGRATION_TEST_STAGE_ROLLBACK));
	}
	KUNIT_EXPECT_EQ(test, 0, rust_cgroup_migration_test_failure_count());
}
#endif

static struct kunit_case cgroup_task_migration_state_cases[] = {
	KUNIT_CASE(cgroup_task_migration_vet_dst),
	KUNIT_CASE(cgroup_task_migration_taskset_iter),
	KUNIT_CASE(cgroup_task_migration_source_lifecycle),
	KUNIT_CASE(cgroup_task_migration_procs_roundtrip),
	KUNIT_CASE(cgroup_task_migration_concurrent),
	KUNIT_CASE(cgroup_task_migration_repeat),
#ifdef CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE
	KUNIT_CASE(cgroup_task_migration_direct_entries),
	KUNIT_CASE(cgroup_task_migration_failure_matrix),
	KUNIT_CASE(cgroup_task_migration_rollback),
	KUNIT_CASE(cgroup_task_migration_stage_order),
#endif
	{}
};

static struct kunit_suite cgroup_task_migration_state_suite = {
	.name = "cgroup_task_migration_state",
	.test_cases = cgroup_task_migration_state_cases,
};

kunit_test_suite(cgroup_task_migration_state_suite);
