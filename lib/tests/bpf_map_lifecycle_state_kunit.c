// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/anon_inodes.h>
#include <linux/bpf-map-lifecycle-rust.h>
#include <linux/bpf.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/fdtable.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/workqueue.h>

#define BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS 4
#define BPF_MAP_LIFECYCLE_STATE_TEST_ROUNDS 128
#define BPF_MAP_LIFECYCLE_STATE_TEST_TIMEOUT (5 * HZ)

static const struct file_operations bpf_map_lifecycle_state_test_fops = {};
static atomic_t bpf_map_lifecycle_state_test_release_count;
static atomic_t bpf_map_lifecycle_state_test_release_uref_count;
static atomic_t bpf_map_lifecycle_state_test_free_count;
static atomic_t bpf_map_lifecycle_state_test_order;
static atomic_t bpf_map_lifecycle_state_test_expected_free_count;
static DECLARE_COMPLETION(bpf_map_lifecycle_state_test_free_done);

static void bpf_map_lifecycle_state_test_observe_reset(int expected_free)
{
	atomic_set(&bpf_map_lifecycle_state_test_release_count, 0);
	atomic_set(&bpf_map_lifecycle_state_test_release_uref_count, 0);
	atomic_set(&bpf_map_lifecycle_state_test_free_count, 0);
	atomic_set(&bpf_map_lifecycle_state_test_order, 0);
	atomic_set(&bpf_map_lifecycle_state_test_expected_free_count,
		   expected_free);
	init_completion(&bpf_map_lifecycle_state_test_free_done);
}

static void bpf_map_lifecycle_state_test_map_release(struct bpf_map *map,
						     struct file *file)
{
	atomic_inc(&bpf_map_lifecycle_state_test_release_count);
	atomic_set(&bpf_map_lifecycle_state_test_order, 1);
}

static void bpf_map_lifecycle_state_test_map_release_uref(struct bpf_map *map)
{
	atomic_inc(&bpf_map_lifecycle_state_test_release_uref_count);
	atomic_set(&bpf_map_lifecycle_state_test_order, 2);
}

static void bpf_map_lifecycle_state_test_map_free(struct bpf_map *map)
{
	atomic_inc(&bpf_map_lifecycle_state_test_free_count);
	atomic_set(&bpf_map_lifecycle_state_test_order, 3);
	if (atomic_read(&bpf_map_lifecycle_state_test_free_count) >=
	    atomic_read(&bpf_map_lifecycle_state_test_expected_free_count))
		complete(&bpf_map_lifecycle_state_test_free_done);
	kfree(map);
}

static const struct bpf_map_ops bpf_map_lifecycle_state_test_ops = {
	.map_release = bpf_map_lifecycle_state_test_map_release,
	.map_release_uref = bpf_map_lifecycle_state_test_map_release_uref,
	.map_free = bpf_map_lifecycle_state_test_map_free,
};

static struct bpf_map *bpf_map_lifecycle_state_test_alloc(s64 refs, s64 users)
{
	struct bpf_map *map;

	map = kzalloc_obj(*map, GFP_KERNEL);
	if (!map)
		return NULL;

	map->ops = &bpf_map_lifecycle_state_test_ops;
	atomic64_set(&map->refcnt, refs);
	atomic64_set(&map->usercnt, users);
	return map;
}

static s64 bpf_map_lifecycle_state_test_ref(const struct bpf_map *map)
{
	return atomic64_read(&map->refcnt);
}

static s64 bpf_map_lifecycle_state_test_user(const struct bpf_map *map)
{
	return atomic64_read(&map->usercnt);
}

static bool bpf_map_lifecycle_state_test_drain(void)
{
	bpf_map_lifecycle_state_test_drain_tasks_trace();
	rcu_barrier();
	return wait_for_completion_timeout(
		&bpf_map_lifecycle_state_test_free_done,
		BPF_MAP_LIFECYCLE_STATE_TEST_TIMEOUT);
}

static noinline void
bpf_map_lifecycle_state_test_expect_error(struct kunit *test,
					  struct bpf_map *map, int error)
{
	KUNIT_EXPECT_TRUE(test, IS_ERR(map));
	if (IS_ERR(map))
		KUNIT_EXPECT_EQ(test, error, PTR_ERR(map));
}

#ifdef CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE

static noinline void
bpf_map_lifecycle_state_test_expect_ref(struct kunit *test,
					const struct bpf_map *map, s64 expected)
{
	KUNIT_EXPECT_EQ(test, expected, bpf_map_lifecycle_state_test_ref(map));
}

static noinline void bpf_map_lifecycle_state_test_expect_user(
	struct kunit *test, const struct bpf_map *map, s64 expected)
{
	KUNIT_EXPECT_EQ(test, expected, bpf_map_lifecycle_state_test_user(map));
}

static noinline void
bpf_map_lifecycle_state_test_expect_free(struct kunit *test, int expected)
{
	KUNIT_EXPECT_EQ(test, expected,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));
}

#endif /* CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE */

static void bpf_map_lifecycle_state_test_ref_arithmetic(struct kunit *test)
{
	struct bpf_map *map, *got;

	bpf_map_lifecycle_state_test_observe_reset(1);
	map = bpf_map_lifecycle_state_test_alloc(0, 0);
	KUNIT_ASSERT_NOT_NULL(test, map);

	rcu_read_lock();
	got = bpf_map_inc_not_zero(map);
	rcu_read_unlock();
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOENT);
	KUNIT_EXPECT_EQ(test, 0, bpf_map_lifecycle_state_test_ref(map));

	atomic64_set(&map->refcnt, 1);
	atomic64_set(&map->usercnt, 1);
	bpf_map_inc(map);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(map));
	bpf_map_inc_with_uref(map);
	KUNIT_EXPECT_EQ(test, 3, bpf_map_lifecycle_state_test_ref(map));
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_user(map));
	bpf_map_put(map);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(map));
	bpf_map_put_with_uref(map);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(map));
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_user(map));

	rcu_read_lock();
	got = bpf_map_inc_not_zero(map);
	rcu_read_unlock();
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(map));
	bpf_map_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(map));

	bpf_map_put_with_uref(map);
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&bpf_map_lifecycle_state_test_release_uref_count));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));
}

static void bpf_map_lifecycle_state_test_fd_admission(struct kunit *test)
{
	struct bpf_map *map, *got, *error;
	int fd, bad_fd;

	bpf_map_lifecycle_state_test_observe_reset(1);
	map = bpf_map_lifecycle_state_test_alloc(1, 1);
	KUNIT_ASSERT_NOT_NULL(test, map);
	fd = anon_inode_getfd("bpf-map", &bpf_map_fops, map,
			      O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);

	got = bpf_map_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, map, got);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(map));
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_user(map));
	bpf_map_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(map));

	got = bpf_map_get_with_uref(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, map, got);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(map));
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_user(map));
	bpf_map_put_with_uref(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(map));
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_user(map));

	error = bpf_map_get(INT_MAX);
	bpf_map_lifecycle_state_test_expect_error(test, error, -EBADF);
	bad_fd = anon_inode_getfd("not-bpf-map",
				  &bpf_map_lifecycle_state_test_fops, NULL,
				  O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, bad_fd, 0);
	error = bpf_map_get(bad_fd);
	bpf_map_lifecycle_state_test_expect_error(test, error, -EINVAL);
	KUNIT_EXPECT_EQ(test, 0, close_fd(bad_fd));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&bpf_map_lifecycle_state_test_release_count));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&bpf_map_lifecycle_state_test_release_uref_count));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));
}

static void bpf_map_lifecycle_state_test_idr_lookup(struct kunit *test)
{
	struct bpf_map *first, *second, *got;
	u32 first_id, second_id, cursor;

	bpf_map_lifecycle_state_test_observe_reset(2);
	first = bpf_map_lifecycle_state_test_alloc(1, 0);
	second = bpf_map_lifecycle_state_test_alloc(1, 0);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_ASSERT_EQ(test, 0,
			bpf_map_lifecycle_state_test_publish_id(first));
	KUNIT_ASSERT_EQ(test, 0,
			bpf_map_lifecycle_state_test_publish_id(second));
	first_id = first->id;
	second_id = second->id;
	KUNIT_ASSERT_NE(test, 0, first_id);
	KUNIT_ASSERT_NE(test, 0, second_id);
	KUNIT_ASSERT_LT(test, first_id, second_id);

	cursor = first_id;
	got = bpf_map_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, first, got);
	KUNIT_EXPECT_EQ(test, first_id, cursor);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(first));
	bpf_map_put(got);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(first));

	atomic64_set(&first->refcnt, 0);
	cursor = first_id;
	got = bpf_map_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	KUNIT_EXPECT_PTR_EQ(test, second, got);
	KUNIT_EXPECT_EQ(test, second_id, cursor);
	KUNIT_EXPECT_EQ(test, 2, bpf_map_lifecycle_state_test_ref(second));
	bpf_map_put(got);

	atomic64_set(&first->refcnt, 1);
	bpf_map_put(first);
	bpf_map_put(second);
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	KUNIT_EXPECT_EQ(test, 2,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));

	cursor = 0;
	KUNIT_EXPECT_TRUE(test, !bpf_map_get_curr_or_next(&cursor));
}

static void bpf_map_lifecycle_state_test_final_put(struct kunit *test)
{
	struct bpf_map *normal, *rcu_gp, *tasks_trace;

	bpf_map_lifecycle_state_test_observe_reset(3);
	normal = bpf_map_lifecycle_state_test_alloc(1, 0);
	rcu_gp = bpf_map_lifecycle_state_test_alloc(1, 0);
	tasks_trace = bpf_map_lifecycle_state_test_alloc(1, 0);
	KUNIT_ASSERT_NOT_NULL(test, normal);
	KUNIT_ASSERT_NOT_NULL(test, rcu_gp);
	KUNIT_ASSERT_NOT_NULL(test, tasks_trace);

	rcu_gp->free_after_rcu_gp = true;
	tasks_trace->free_after_mult_rcu_gp = true;
	bpf_map_put(normal);
	bpf_map_put(rcu_gp);
	bpf_map_put(tasks_trace);
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	KUNIT_EXPECT_EQ(test, 3,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));
	KUNIT_EXPECT_EQ(
		test, 0,
		atomic_read(&bpf_map_lifecycle_state_test_release_count));
	KUNIT_EXPECT_EQ(
		test, 0,
		atomic_read(&bpf_map_lifecycle_state_test_release_uref_count));
}

static noinline void
bpf_map_lifecycle_state_test_release_order(struct kunit *test)
{
	struct bpf_map *map;
	int fd;

	bpf_map_lifecycle_state_test_observe_reset(1);
	map = bpf_map_lifecycle_state_test_alloc(1, 1);
	KUNIT_ASSERT_NOT_NULL(test, map);
	fd = anon_inode_getfd("bpf-map", &bpf_map_fops, map,
			      O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&bpf_map_lifecycle_state_test_release_count));
	KUNIT_EXPECT_EQ(
		test, 1,
		atomic_read(&bpf_map_lifecycle_state_test_release_uref_count));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&bpf_map_lifecycle_state_test_free_count));
	KUNIT_EXPECT_EQ(test, 3,
			atomic_read(&bpf_map_lifecycle_state_test_order));
}

struct bpf_map_lifecycle_state_test_worker {
	struct completion done;
	atomic_t errors;
	struct bpf_map *shared;
	unsigned int index;
};

static int bpf_map_lifecycle_state_test_worker_fn(void *data)
{
	struct bpf_map_lifecycle_state_test_worker *worker = data;
	struct bpf_map *got;
	unsigned int round;

	for (round = 0; round < BPF_MAP_LIFECYCLE_STATE_TEST_ROUNDS; round++) {
		rcu_read_lock();
		got = bpf_map_inc_not_zero(worker->shared);
		rcu_read_unlock();
		if (IS_ERR(got)) {
			atomic_inc(&worker->errors);
			break;
		}
		bpf_map_inc(worker->shared);
		bpf_map_put(worker->shared);
		bpf_map_put(got);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void bpf_map_lifecycle_state_test_concurrent(struct kunit *test)
{
	struct bpf_map_lifecycle_state_test_worker
		workers[BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS];
	struct task_struct *tasks[BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS];
	struct bpf_map *shared;
	bool timed_out = false;
	int index;

	if (num_online_cpus() < BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	bpf_map_lifecycle_state_test_observe_reset(1);
	shared = bpf_map_lifecycle_state_test_alloc(1, 0);
	KUNIT_ASSERT_NOT_NULL(test, shared);

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].shared = shared;
		workers[index].index = index;
		tasks[index] =
			kthread_run(bpf_map_lifecycle_state_test_worker_fn,
				    &workers[index], "bpf-map-life-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    BPF_MAP_LIFECYCLE_STATE_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < BPF_MAP_LIFECYCLE_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 1, bpf_map_lifecycle_state_test_ref(shared));

	bpf_map_put(shared);
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
}

#ifdef CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE

static void bpf_map_lifecycle_state_test_arm_failure(unsigned int stage)
{
	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(stage);
}

static noinline void
bpf_map_lifecycle_state_test_expect_failure(struct kunit *test,
					    unsigned int stage)
{
	KUNIT_EXPECT_EQ(test, 1, rust_bpf_map_lifecycle_test_failure_count());
	KUNIT_EXPECT_GT(test, rust_bpf_map_lifecycle_test_count(stage), 0);
}

static noinline void
bpf_map_lifecycle_state_test_entry_gates(struct kunit *test,
					 struct bpf_map *map)
{
	struct bpf_map *got;
	struct file file = { .private_data = map };
	unsigned int stage;

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_PUT_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_put(map);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_PUT_WITH_UREF_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_put_with_uref(map);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_user(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_RELEASE_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	KUNIT_EXPECT_EQ(test, 0, bpf_map_release(NULL, &file));
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_user(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_FREE_DEFERRED_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_free_deferred(&map->work);
	bpf_map_lifecycle_state_test_expect_free(test, 0);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_FREE_RCU_GP_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_free_rcu_gp(&map->rcu);
	bpf_map_lifecycle_state_test_expect_free(test, 0);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_FREE_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_free(map);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_free(test, 0);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_INC_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_inc(map);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_INC_WITH_UREF_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	bpf_map_inc_with_uref(map);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_user(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_GET_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	got = bpf_map_get(INT_MAX);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_GET_WITH_UREF_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	got = bpf_map_get_with_uref(INT_MAX);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_INC_NOT_ZERO_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	rcu_read_lock();
	got = bpf_map_inc_not_zero(map);
	rcu_read_unlock();
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_INC_NOT_ZERO_INNER_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	got = __bpf_map_inc_not_zero(map, true);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 4);
	bpf_map_lifecycle_state_test_expect_user(test, map, 4);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);

	stage = BPF_MAP_LIFECYCLE_STATE_TEST_GET_CURR_OR_NEXT_ENTRY;
	bpf_map_lifecycle_state_test_arm_failure(stage);
	{
		u32 id = 0;

		got = bpf_map_get_curr_or_next(&id);
	}
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_failure(test, stage);
}

static void bpf_map_lifecycle_state_test_failure_gates(struct kunit *test)
{
	struct bpf_map *map;

	bpf_map_lifecycle_state_test_observe_reset(1);
	map = bpf_map_lifecycle_state_test_alloc(4, 4);
	KUNIT_ASSERT_NOT_NULL(test, map);
	bpf_map_lifecycle_state_test_entry_gates(test, map);

	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(
		BPF_MAP_LIFECYCLE_STATE_TEST_FREE_ENTRY);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			rust_bpf_map_lifecycle_test_simulate_failure(
				BPF_MAP_LIFECYCLE_STATE_TEST_FREE_ENTRY));
	bpf_map_lifecycle_state_test_expect_failure(
		test, BPF_MAP_LIFECYCLE_STATE_TEST_FREE_ENTRY);

	atomic64_set(&map->refcnt, 1);
	atomic64_set(&map->usercnt, 1);
	bpf_map_put_with_uref(map);
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
}

static void bpf_map_lifecycle_state_test_rollback_recovery(struct kunit *test)
{
	struct bpf_map *map, *got;
	u32 cursor;
	int fd;

	bpf_map_lifecycle_state_test_observe_reset(1);
	map = bpf_map_lifecycle_state_test_alloc(1, 1);
	KUNIT_ASSERT_NOT_NULL(test, map);
	KUNIT_ASSERT_EQ(test, 0, bpf_map_lifecycle_state_test_publish_id(map));
	fd = anon_inode_getfd("bpf-map", &bpf_map_fops, map,
			      O_RDWR | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);

	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(
		BPF_MAP_LIFECYCLE_STATE_TEST_GET_FD_ROLLBACK);
	got = bpf_map_get(fd);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);
	bpf_map_lifecycle_state_test_expect_user(test, map, 1);
	bpf_map_lifecycle_state_test_expect_failure(
		test, BPF_MAP_LIFECYCLE_STATE_TEST_GET_FD_ROLLBACK);

	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(
		BPF_MAP_LIFECYCLE_STATE_TEST_GET_INC_ROLLBACK);
	got = bpf_map_get(fd);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);
	bpf_map_lifecycle_state_test_expect_failure(
		test, BPF_MAP_LIFECYCLE_STATE_TEST_GET_INC_ROLLBACK);

	got = bpf_map_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	bpf_map_lifecycle_state_test_expect_ref(test, map, 2);
	bpf_map_put(got);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);

	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(
		BPF_MAP_LIFECYCLE_STATE_TEST_GET_UREF_ROLLBACK);
	got = bpf_map_get_with_uref(fd);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);
	bpf_map_lifecycle_state_test_expect_user(test, map, 1);
	bpf_map_lifecycle_state_test_expect_failure(
		test, BPF_MAP_LIFECYCLE_STATE_TEST_GET_UREF_ROLLBACK);

	got = bpf_map_get_with_uref(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	bpf_map_lifecycle_state_test_expect_ref(test, map, 2);
	bpf_map_lifecycle_state_test_expect_user(test, map, 2);
	bpf_map_put_with_uref(got);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);
	bpf_map_lifecycle_state_test_expect_user(test, map, 1);

	rust_bpf_map_lifecycle_test_reset();
	rust_bpf_map_lifecycle_test_fail_next(
		BPF_MAP_LIFECYCLE_STATE_TEST_CURR_LOCK_ROLLBACK);
	cursor = 0;
	got = bpf_map_get_curr_or_next(&cursor);
	bpf_map_lifecycle_state_test_expect_error(test, got, -ENOMEM);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);
	bpf_map_lifecycle_state_test_expect_failure(
		test, BPF_MAP_LIFECYCLE_STATE_TEST_CURR_LOCK_ROLLBACK);

	cursor = 0;
	got = bpf_map_get_curr_or_next(&cursor);
	KUNIT_ASSERT_FALSE(test, IS_ERR(got));
	bpf_map_lifecycle_state_test_expect_ref(test, map, 2);
	bpf_map_put(got);
	bpf_map_lifecycle_state_test_expect_ref(test, map, 1);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	KUNIT_ASSERT_TRUE(test, bpf_map_lifecycle_state_test_drain());
	cursor = 0;
	KUNIT_EXPECT_TRUE(test, !bpf_map_get_curr_or_next(&cursor));
}

#endif /* CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE */

static struct kunit_case bpf_map_lifecycle_state_test_cases[] = {
	KUNIT_CASE(bpf_map_lifecycle_state_test_ref_arithmetic),
	KUNIT_CASE(bpf_map_lifecycle_state_test_fd_admission),
	KUNIT_CASE(bpf_map_lifecycle_state_test_idr_lookup),
	KUNIT_CASE(bpf_map_lifecycle_state_test_final_put),
	KUNIT_CASE(bpf_map_lifecycle_state_test_release_order),
	KUNIT_CASE(bpf_map_lifecycle_state_test_concurrent),
#ifdef CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE
	KUNIT_CASE(bpf_map_lifecycle_state_test_failure_gates),
	KUNIT_CASE(bpf_map_lifecycle_state_test_rollback_recovery),
#endif
	{}
};

static struct kunit_suite bpf_map_lifecycle_state_test_suite = {
	.name = "bpf_map_lifecycle_state",
	.test_cases = bpf_map_lifecycle_state_test_cases,
};

kunit_test_suite(bpf_map_lifecycle_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for BPF map lifecycle state");
MODULE_LICENSE("GPL");
