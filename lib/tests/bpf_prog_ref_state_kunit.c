// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/anon_inodes.h>
#include <linux/bpf-prog-ref-state-rust.h>
#include <linux/bpf.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/fdtable.h>
#include <linux/filter.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/workqueue.h>

#define BPF_PROG_REF_STATE_TEST_WORKERS 4
#define BPF_PROG_REF_STATE_TEST_ROUNDS 128
#define BPF_PROG_REF_STATE_TEST_TIMEOUT (5 * HZ)

static const struct file_operations bpf_prog_ref_state_test_fops = {};

static struct bpf_prog *bpf_prog_ref_state_test_alloc(void)
{
	return bpf_prog_alloc(bpf_prog_size(1), GFP_KERNEL);
}

static s64 bpf_prog_ref_state_test_ref(const struct bpf_prog *prog)
{
	return atomic64_read(&prog->aux->refcnt);
}

static void bpf_prog_ref_state_test_drain(void)
{
	synchronize_rcu();
	rcu_barrier();
	rcu_barrier_tasks();
	bpf_prog_ref_state_test_drain_tasks_trace();
	flush_workqueue(system_wq);
	synchronize_rcu();
	rcu_barrier();
	flush_workqueue(system_wq);
}

static void bpf_prog_ref_state_test_expect_error(struct kunit *test,
						 struct bpf_prog *prog,
						 int error)
{
	KUNIT_EXPECT_TRUE(test, IS_ERR(prog));
	if (IS_ERR(prog))
		KUNIT_EXPECT_EQ(test, error, PTR_ERR(prog));
}

static void bpf_prog_ref_state_test_ref_arithmetic(struct kunit *test)
{
	struct bpf_prog *prog;
	struct bpf_prog *got;

	prog = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, prog);
	atomic64_set(&prog->aux->refcnt, 0);

	KUNIT_EXPECT_EQ(test, 0, bpf_prog_ref_state_test_ref(prog));
	got = bpf_prog_inc_not_zero(prog);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOENT);
	KUNIT_EXPECT_EQ(test, 0, bpf_prog_ref_state_test_ref(prog));

	bpf_prog_add(prog, 2);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_inc(prog);
	KUNIT_EXPECT_EQ(test, 3, bpf_prog_ref_state_test_ref(prog));
	got = bpf_prog_inc_not_zero(prog);
	KUNIT_EXPECT_PTR_EQ(test, prog, got);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_sub(prog, 2);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));

	bpf_prog_put(prog);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(prog);
	bpf_prog_ref_state_test_drain();
}

static void bpf_prog_ref_state_test_fd_admission(struct kunit *test)
{
	struct bpf_prog *prog, *got, *error;
	enum bpf_prog_type type = BPF_PROG_TYPE_SOCKET_FILTER;
	int fd, bad_fd;

	prog = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, prog);
	prog->type = type;
	atomic64_set(&prog->aux->refcnt, 1);

	fd = anon_inode_getfd("bpf-prog", &bpf_prog_fops, prog,
			      O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);

	got = bpf_prog_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, prog, got);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);

	KUNIT_EXPECT_TRUE(test, bpf_prog_get_ok(prog, NULL, false));
	KUNIT_EXPECT_TRUE(test, bpf_prog_get_ok(prog, &type, false));
	type = BPF_PROG_TYPE_XDP;
	KUNIT_EXPECT_FALSE(test, bpf_prog_get_ok(prog, &type, false));
	type = BPF_PROG_TYPE_SOCKET_FILTER;

	got = bpf_prog_get_type_dev(fd, type, false);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));

	error = bpf_prog_get_type_dev(fd, BPF_PROG_TYPE_XDP, false);
	bpf_prog_ref_state_test_expect_error(test, error, -EINVAL);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));

	prog->aux->offload_requested = true;
	error = bpf_prog_get_type_dev(fd, type, false);
	bpf_prog_ref_state_test_expect_error(test, error, -EINVAL);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	got = bpf_prog_get_type_dev(fd, type, true);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);
	prog->aux->offload_requested = false;

	error = bpf_prog_get(INT_MAX);
	bpf_prog_ref_state_test_expect_error(test, error, -EBADF);

	bad_fd = anon_inode_getfd("not-bpf-prog", &bpf_prog_ref_state_test_fops,
				  NULL, O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, bad_fd, 0);
	error = bpf_prog_get(bad_fd);
	bpf_prog_ref_state_test_expect_error(test, error, -EINVAL);
	KUNIT_EXPECT_EQ(test, 0, close_fd(bad_fd));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	bpf_prog_ref_state_test_drain();
}

static void bpf_prog_ref_state_test_idr_lookup(struct kunit *test)
{
	struct bpf_prog *first, *second, *got, *error;
	u32 first_id, second_id, cursor;

	first = bpf_prog_ref_state_test_alloc();
	second = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	atomic64_set(&first->aux->refcnt, 1);
	atomic64_set(&second->aux->refcnt, 1);
	KUNIT_ASSERT_EQ(test, 0, bpf_prog_ref_state_test_publish_id(first));
	KUNIT_ASSERT_EQ(test, 0, bpf_prog_ref_state_test_publish_id(second));
	first_id = first->aux->id;
	second_id = second->aux->id;
	KUNIT_ASSERT_NE(test, 0, first_id);
	KUNIT_ASSERT_NE(test, 0, second_id);
	KUNIT_ASSERT_LT(test, first_id, second_id);

	error = bpf_prog_by_id(0);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);

	got = bpf_prog_by_id(first_id);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, first, got);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(first));
	bpf_prog_put(got);

	cursor = first_id;
	got = bpf_prog_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, first, got);
	KUNIT_EXPECT_EQ(test, first_id, cursor);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(first));
	bpf_prog_put(got);

	/*
	 * Leave the lower IDR entry allocated but dead.  The iterator must
	 * advance and retry instead of returning the failed acquisition.
	 */
	atomic64_set(&first->aux->refcnt, 0);
	cursor = first_id;
	got = bpf_prog_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, second, got);
	KUNIT_EXPECT_EQ(test, second_id, cursor);
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(second));
	bpf_prog_put(got);

	bpf_prog_free_id(first);
	bpf_prog_free(first);
	bpf_prog_put(second);
	bpf_prog_ref_state_test_drain();

	error = bpf_prog_by_id(first_id);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);
	error = bpf_prog_by_id(second_id);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);
}

static void bpf_prog_ref_state_test_final_put(struct kunit *test)
{
	struct bpf_prog *normal, *hardirq, *got, *error;
	u32 normal_id, hardirq_id;

	normal = bpf_prog_ref_state_test_alloc();
	hardirq = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, normal);
	KUNIT_ASSERT_NOT_NULL(test, hardirq);
	atomic64_set(&normal->aux->refcnt, 2);
	atomic64_set(&hardirq->aux->refcnt, 1);
	KUNIT_ASSERT_EQ(test, 0, bpf_prog_ref_state_test_publish_id(normal));
	KUNIT_ASSERT_EQ(test, 0, bpf_prog_ref_state_test_publish_id(hardirq));
	normal_id = normal->aux->id;
	hardirq_id = hardirq->aux->id;

	bpf_prog_put(normal);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(normal));
	got = bpf_prog_by_id(normal_id);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, normal, got);
	bpf_prog_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(normal));
	bpf_prog_put(normal);

	local_irq_disable();
	bpf_prog_put(hardirq);
	local_irq_enable();
	bpf_prog_ref_state_test_drain();

	error = bpf_prog_by_id(normal_id);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);
	error = bpf_prog_by_id(hardirq_id);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);
}

static noinline void bpf_prog_ref_state_test_release_order(struct kunit *test)
{
	struct bpf_prog *free_only, *parent, *child;
	struct bpf_prog *sleepable, *tramp;

	free_only = bpf_prog_ref_state_test_alloc();
	parent = bpf_prog_ref_state_test_alloc();
	child = bpf_prog_ref_state_test_alloc();
	sleepable = bpf_prog_ref_state_test_alloc();
	tramp = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, free_only);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, sleepable);
	KUNIT_ASSERT_NOT_NULL(test, tramp);

	atomic64_set(&free_only->aux->refcnt, 0);
	bpf_prog_free(free_only);
	bpf_prog_ref_state_test_drain();

	atomic64_set(&child->aux->refcnt, 0);
	bpf_prog_inc(child);
	parent->aux->dst_prog = child;
	atomic64_set(&parent->aux->refcnt, 0);
	bpf_prog_free(parent);
	KUNIT_EXPECT_EQ(test, 0, bpf_prog_ref_state_test_ref(child));
	bpf_prog_ref_state_test_drain();

	sleepable->sleepable = 1;
	atomic64_set(&sleepable->aux->refcnt, 1);
	bpf_prog_put(sleepable);
	bpf_prog_ref_state_test_drain();

	tramp->aux->tramp_linked = true;
	atomic64_set(&tramp->aux->refcnt, 1);
	bpf_prog_put(tramp);
	bpf_prog_ref_state_test_drain();
}

struct bpf_prog_ref_state_test_worker {
	struct completion done;
	atomic_t errors;
	struct bpf_prog *shared;
	unsigned int index;
};

static int bpf_prog_ref_state_test_worker_fn(void *data)
{
	struct bpf_prog_ref_state_test_worker *worker = data;
	struct bpf_prog *got;
	unsigned int round;
	enum bpf_prog_type type = BPF_PROG_TYPE_SOCKET_FILTER;

	for (round = 0; round < BPF_PROG_REF_STATE_TEST_ROUNDS; round++) {
		if (!bpf_prog_get_ok(worker->shared, &type, false)) {
			atomic_inc(&worker->errors);
			break;
		}
		got = bpf_prog_inc_not_zero(worker->shared);
		if (IS_ERR(got)) {
			atomic_inc(&worker->errors);
			break;
		}
		bpf_prog_add(worker->shared, 2);
		bpf_prog_sub(worker->shared, 2);
		bpf_prog_put(got);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void bpf_prog_ref_state_test_concurrent(struct kunit *test)
{
	struct bpf_prog_ref_state_test_worker
		workers[BPF_PROG_REF_STATE_TEST_WORKERS];
	struct task_struct *tasks[BPF_PROG_REF_STATE_TEST_WORKERS];
	struct bpf_prog *shared;
	bool timed_out = false;
	int index;

	if (num_online_cpus() < BPF_PROG_REF_STATE_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	shared = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, shared);
	shared->type = BPF_PROG_TYPE_SOCKET_FILTER;
	atomic64_set(&shared->aux->refcnt, 1);

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < BPF_PROG_REF_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].shared = shared;
		workers[index].index = index;
		tasks[index] = kthread_run(bpf_prog_ref_state_test_worker_fn,
					   &workers[index], "bpf-prog-ref-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < BPF_PROG_REF_STATE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    BPF_PROG_REF_STATE_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < BPF_PROG_REF_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(shared));

	bpf_prog_put(shared);
	bpf_prog_ref_state_test_drain();
}

#ifdef CONFIG_RUST_BPF_PROG_REF_STATE

static void bpf_prog_ref_state_test_arm_failure(unsigned int stage)
{
	rust_bpf_prog_ref_state_test_reset();
	rust_bpf_prog_ref_state_test_fail_next(stage);
}

static void bpf_prog_ref_state_test_expect_failure(struct kunit *test,
						   unsigned int stage)
{
	KUNIT_EXPECT_EQ(test, 1, rust_bpf_prog_ref_state_test_failure_count());
	KUNIT_EXPECT_GT(test, rust_bpf_prog_ref_state_test_count(stage), 0);
}

static noinline void
bpf_prog_ref_state_test_ref_entry_gates(struct kunit *test,
					struct bpf_prog *prog)
{
	struct bpf_prog *got;
	unsigned int stage;

	stage = BPF_PROG_REF_STATE_TEST_ADD_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_add(prog, 3);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_SUB_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_sub(prog, 2);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_INC_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_inc(prog);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_INC_NOT_ZERO_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_inc_not_zero(prog);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_GET_TYPE_DEV_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_get_type_dev(INT_MAX, BPF_PROG_TYPE_SOCKET_FILTER,
				    false);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	bpf_prog_ref_state_test_expect_failure(test, stage);
}

static noinline void
bpf_prog_ref_state_test_put_free_entry_gates(struct kunit *test,
					     struct bpf_prog *prog)
{
	struct bpf_prog *got;
	unsigned int stage;

	stage = BPF_PROG_REF_STATE_TEST_PUT_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_put(prog);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_FREE_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_free(prog);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_GET_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_get(INT_MAX);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_GET_OK_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	KUNIT_EXPECT_FALSE(test, bpf_prog_get_ok(prog, NULL, false));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_GET_CURR_OR_NEXT_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	{
		u32 id = 0;

		got = bpf_prog_get_curr_or_next(&id);
	}
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	bpf_prog_ref_state_test_expect_failure(test, stage);
}

static noinline void bpf_prog_ref_state_test_lookup_release_gates(
	struct kunit *test, struct bpf_prog *prog, struct inode *inode,
	struct file *file)
{
	struct bpf_prog *got;
	unsigned int stage;

	stage = BPF_PROG_REF_STATE_TEST_BY_ID_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_by_id(0);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_RELEASE_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	KUNIT_EXPECT_EQ(test, 0, bpf_prog_release(inode, file));
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_PUT_INNER_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	__bpf_prog_put(prog);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_PUT_NOREF_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	__bpf_prog_put_noref(prog, true);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);
}

static noinline void
bpf_prog_ref_state_test_callback_gates(struct kunit *test,
				       struct bpf_prog *prog)
{
	unsigned int stage;

	stage = BPF_PROG_REF_STATE_TEST_PUT_RCU_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	__bpf_prog_put_rcu(&prog->aux->rcu);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_PUT_RCU_TASKS_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	__bpf_prog_put_rcu_tasks(&prog->aux->rcu);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_PUT_DEFERRED_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_put_deferred(&prog->aux->work);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_FREE_DEFERRED_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	bpf_prog_free_deferred(&prog->aux->work);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_CORE_FREE_ENTRY;
	bpf_prog_ref_state_test_arm_failure(stage);
	__bpf_prog_free(prog);
	KUNIT_EXPECT_EQ(test, 4, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);
}

static noinline void bpf_prog_ref_state_test_fd_rollbacks(struct kunit *test,
							  int fd,
							  struct bpf_prog *prog)
{
	struct bpf_prog *got;
	unsigned int stage;

	stage = BPF_PROG_REF_STATE_TEST_GET_FD_ROLLBACK;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_get(fd);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_GET_INC_ROLLBACK;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_get(fd);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	got = bpf_prog_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
}

static noinline void
bpf_prog_ref_state_test_idr_rollbacks(struct kunit *test, struct bpf_prog *prog)
{
	struct bpf_prog *got;
	unsigned int stage;
	u32 cursor;

	stage = BPF_PROG_REF_STATE_TEST_CURR_LOCK_ROLLBACK;
	bpf_prog_ref_state_test_arm_failure(stage);
	cursor = 0;
	got = bpf_prog_get_curr_or_next(&cursor);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	stage = BPF_PROG_REF_STATE_TEST_BY_ID_LOCK_ROLLBACK;
	bpf_prog_ref_state_test_arm_failure(stage);
	got = bpf_prog_by_id(prog->aux->id);
	bpf_prog_ref_state_test_expect_error(test, got, -ENOMEM);
	KUNIT_EXPECT_EQ(test, 1, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_ref_state_test_expect_failure(test, stage);

	cursor = 0;
	got = bpf_prog_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);

	got = bpf_prog_by_id(prog->aux->id);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_prog_ref_state_test_ref(prog));
	bpf_prog_put(got);
}

static void bpf_prog_ref_state_test_failure_gates(struct kunit *test)
{
	struct bpf_prog *prog;
	struct inode inode = {};
	struct file file = {};

	prog = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, prog);
	atomic64_set(&prog->aux->refcnt, 4);
	file.private_data = prog;

	bpf_prog_ref_state_test_ref_entry_gates(test, prog);
	bpf_prog_ref_state_test_put_free_entry_gates(test, prog);
	bpf_prog_ref_state_test_lookup_release_gates(test, prog, &inode, &file);
	bpf_prog_ref_state_test_callback_gates(test, prog);

	rust_bpf_prog_ref_state_test_reset();
	rust_bpf_prog_ref_state_test_fail_next(
		BPF_PROG_REF_STATE_TEST_CORE_FREE_ENTRY);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			rust_bpf_prog_ref_state_test_simulate_failure(
				BPF_PROG_REF_STATE_TEST_CORE_FREE_ENTRY));
	bpf_prog_ref_state_test_expect_failure(
		test, BPF_PROG_REF_STATE_TEST_CORE_FREE_ENTRY);

	atomic64_set(&prog->aux->refcnt, 0);
	bpf_prog_free(prog);
	bpf_prog_ref_state_test_drain();
}

static void bpf_prog_ref_state_test_rollback_recovery(struct kunit *test)
{
	struct bpf_prog *prog, *error;
	u32 id;
	int fd;

	prog = bpf_prog_ref_state_test_alloc();
	KUNIT_ASSERT_NOT_NULL(test, prog);
	atomic64_set(&prog->aux->refcnt, 1);
	KUNIT_ASSERT_EQ(test, 0, bpf_prog_ref_state_test_publish_id(prog));
	id = prog->aux->id;
	fd = anon_inode_getfd("bpf-prog", &bpf_prog_fops, prog,
			      O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);

	bpf_prog_ref_state_test_fd_rollbacks(test, fd, prog);
	bpf_prog_ref_state_test_idr_rollbacks(test, prog);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	bpf_prog_ref_state_test_drain();
	error = bpf_prog_by_id(id);
	bpf_prog_ref_state_test_expect_error(test, error, -ENOENT);
}

#endif /* CONFIG_RUST_BPF_PROG_REF_STATE */

static struct kunit_case bpf_prog_ref_state_test_cases[] = {
	KUNIT_CASE(bpf_prog_ref_state_test_ref_arithmetic),
	KUNIT_CASE(bpf_prog_ref_state_test_fd_admission),
	KUNIT_CASE(bpf_prog_ref_state_test_idr_lookup),
	KUNIT_CASE(bpf_prog_ref_state_test_final_put),
	KUNIT_CASE(bpf_prog_ref_state_test_release_order),
	KUNIT_CASE(bpf_prog_ref_state_test_concurrent),
#ifdef CONFIG_RUST_BPF_PROG_REF_STATE
	KUNIT_CASE(bpf_prog_ref_state_test_failure_gates),
	KUNIT_CASE(bpf_prog_ref_state_test_rollback_recovery),
#endif
	{}
};

static struct kunit_suite bpf_prog_ref_state_test_suite = {
	.name = "bpf_prog_ref_state",
	.test_cases = bpf_prog_ref_state_test_cases,
};

kunit_test_suite(bpf_prog_ref_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for BPF program reference state");
MODULE_LICENSE("GPL");
