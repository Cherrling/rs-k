// SPDX-License-Identifier: GPL-2.0
/*
 * KUnit tests for direct native Maple Tree state entries.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/maple-tree-entry-state-rust.h>
#include <linux/maple_tree.h>
#include <linux/sched.h>
#include <linux/xarray.h>

#define MAPLE_ENTRY_STATE_WORKERS 4
#define MAPLE_ENTRY_STATE_ITERATIONS 32

enum maple_entry_state_test_stage {
	MT_ENTRY = RUST_MAPLE_TREE_ENTRY_STATE_STAGE_ENTRY,
	MT_COMPLETE = RUST_MAPLE_TREE_ENTRY_STATE_STAGE_COMPLETE,
};

enum maple_entry_state_test_entry {
	MT_NEXT = RUST_MAPLE_TREE_ENTRY_STATE_NEXT,
	MT_NEXT_RANGE = RUST_MAPLE_TREE_ENTRY_STATE_NEXT_RANGE,
	MT_PREV = RUST_MAPLE_TREE_ENTRY_STATE_PREV,
	MT_PREV_RANGE = RUST_MAPLE_TREE_ENTRY_STATE_PREV_RANGE,
	MT_FIND = RUST_MAPLE_TREE_ENTRY_STATE_FIND,
	MT_FIND_RANGE = RUST_MAPLE_TREE_ENTRY_STATE_FIND_RANGE,
	MT_FIND_REV = RUST_MAPLE_TREE_ENTRY_STATE_FIND_REV,
	MT_FIND_RANGE_REV = RUST_MAPLE_TREE_ENTRY_STATE_FIND_RANGE_REV,
	MT_PREALLOCATE = RUST_MAPLE_TREE_ENTRY_STATE_PREALLOCATE,
	MT_STORE = RUST_MAPLE_TREE_ENTRY_STATE_STORE,
	MT_STORE_GFP = RUST_MAPLE_TREE_ENTRY_STATE_STORE_GFP,
	MT_STORE_PREALLOC = RUST_MAPLE_TREE_ENTRY_STATE_STORE_PREALLOC,
	MT_ERASE = RUST_MAPLE_TREE_ENTRY_STATE_ERASE,
	MT_DESTROY = RUST_MAPLE_TREE_ENTRY_STATE_DESTROY,
};

static void maple_entry_state_destroy_tree(void *data)
{
	mtree_destroy(data);
}

static struct maple_tree *maple_entry_state_init(struct kunit *test)
{
	struct maple_tree *tree;

	tree = kunit_kzalloc(test, sizeof(*tree), GFP_KERNEL);
	if (!tree) {
		KUNIT_FAIL(test, "failed to allocate Maple tree");
		return NULL;
	}

	mt_init(tree);
	if (kunit_add_action_or_reset(test, maple_entry_state_destroy_tree,
				      tree)) {
		KUNIT_FAIL(test, "failed to register Maple tree cleanup");
		return NULL;
	}

	return tree;
}

static bool maple_entry_state_has_nodes(const struct ma_state *mas)
{
	return mas->alloc || mas->sheaf;
}

static u32 maple_count(u32 entry, u32 stage)
{
	return rust_maple_tree_entry_state_test_count(entry, stage);
}

static void maple_fail_next(u32 entry)
{
	rust_maple_tree_entry_state_test_fail_next(entry);
}

static void maple_entry_state_expect_count(struct kunit *test, u32 entry,
					   u32 completed)
{
	KUNIT_EXPECT_EQ(test, completed ? 2U : 1U,
			maple_count(entry, MT_ENTRY));
	KUNIT_EXPECT_EQ(test, completed, maple_count(entry, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, rust_maple_tree_entry_state_test_failures());
}

static void maple_entry_state_test_traversal(struct kunit *test)
{
	void *value_a = xa_mk_value(0x1001);
	void *value_b = xa_mk_value(0x1002);
	void *value_c = xa_mk_value(0x1003);
	void *value_d = xa_mk_value(0x1004);
	void *entry;
	struct maple_tree *tree = maple_entry_state_init(test);

	MA_STATE(next, tree, 0, 0);
	MA_STATE(next_range, tree, 10, 10);
	MA_STATE(prev, tree, 3000, 3000);
	MA_STATE(prev_range, tree, 1010, 1010);
	MA_STATE(find, tree, 11, 11);
	MA_STATE(find_range, tree, 11, 11);
	MA_STATE(find_rev, tree, 2500, 2500);
	MA_STATE(find_range_rev, tree, 1100, 1100);
	MA_STATE(destroy, tree, 0, 0);
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, tree);
	ret = mtree_store_range(tree, 10, 12, value_a, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = mtree_store_range(tree, 100, 105, value_b, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = mtree_store_range(tree, 1000, 1000, value_c, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = mtree_store_range(tree, 2000, 2000, value_d, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	rust_maple_tree_entry_state_test_reset();

	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, mas_next(&next, ULONG_MAX), value_a);
	KUNIT_ASSERT_EQ(test, next.index, 10);
	KUNIT_ASSERT_EQ(test, next.last, 12);
	mas_pause(&next);
	KUNIT_EXPECT_PTR_EQ(test, mas_next(&next, ULONG_MAX), value_b);

	KUNIT_EXPECT_NULL(test, mas_next_range(&next_range, ULONG_MAX));
	KUNIT_EXPECT_PTR_EQ(test, mas_next_range(&next_range, ULONG_MAX),
			    value_b);
	KUNIT_EXPECT_PTR_EQ(test, mas_prev(&prev, 0), value_d);
	KUNIT_EXPECT_PTR_EQ(test, mas_prev_range(&prev_range, 0), value_c);
	KUNIT_EXPECT_NULL(test, mas_prev_range(&prev_range, 0));
	KUNIT_EXPECT_PTR_EQ(test, mas_find(&find, ULONG_MAX), value_a);
	KUNIT_EXPECT_PTR_EQ(test, mas_find_range(&find_range, ULONG_MAX),
			    value_a);
	KUNIT_EXPECT_PTR_EQ(test, mas_find_rev(&find_rev, 0), value_d);
	KUNIT_EXPECT_PTR_EQ(test, mas_find_range_rev(&find_range_rev, 0),
			    value_c);
	KUNIT_EXPECT_NULL(test, mas_find_range_rev(&find_range_rev, 0));

	KUNIT_EXPECT_NULL(test, mas_next(&next, 50));
	KUNIT_EXPECT_EQ(test, next.status, ma_overflow);
	entry = mas_next(&next, ULONG_MAX);
	KUNIT_EXPECT_PTR_EQ(test, entry, value_c);
	rcu_read_unlock();

	mas_destroy(&destroy);
	KUNIT_EXPECT_EQ(test, 4U, maple_count(MT_NEXT, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2U, maple_count(MT_NEXT_RANGE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_PREV, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2U, maple_count(MT_PREV_RANGE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_FIND, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_FIND_RANGE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_FIND_REV, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2U, maple_count(MT_FIND_RANGE_REV, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_DESTROY, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U, rust_maple_tree_entry_state_test_failures());
}

static void maple_entry_state_test_store_paths(struct kunit *test)
{
	void *value_a = xa_mk_value(0x2001);
	void *value_b = xa_mk_value(0x2002);
	void *value_c = xa_mk_value(0x2003);
	void *entry;
	struct maple_tree *tree = maple_entry_state_init(test);

	MA_STATE(store, tree, 10, 20);
	MA_STATE(store_gfp, tree, 30, 40);
	MA_STATE(prealloc, tree, 50, 60);
	MA_STATE(erase, tree, 35, 35);
	MA_STATE(cleanup, tree, 70, 80);

	KUNIT_ASSERT_NOT_NULL(test, tree);
	rust_maple_tree_entry_state_test_reset();

	mtree_lock(tree);
	KUNIT_EXPECT_NULL(test, mas_store(&store, value_a));
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 10), value_a);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 20), value_a);
	KUNIT_EXPECT_EQ(test, mas_store_gfp(&store_gfp, value_b, GFP_KERNEL),
			0);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 30), value_b);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 40), value_b);

	KUNIT_ASSERT_EQ(test, mas_preallocate(&prealloc, value_c, GFP_KERNEL),
			0);
	KUNIT_EXPECT_TRUE(test, prealloc.mas_flags & 1);
	mas_store_prealloc(&prealloc, value_c);
	KUNIT_EXPECT_FALSE(test, prealloc.mas_flags & 1);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 50), value_c);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 60), value_c);

	entry = mas_erase(&erase);
	KUNIT_EXPECT_PTR_EQ(test, entry, value_b);
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 35));
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 30));
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 40));

	KUNIT_ASSERT_EQ(test, mas_preallocate(&cleanup, value_a, GFP_KERNEL),
			0);
	mas_destroy(&cleanup);
	KUNIT_EXPECT_FALSE(test, cleanup.mas_flags & 1);
	KUNIT_EXPECT_FALSE(test, maple_entry_state_has_nodes(&cleanup));
	mtree_unlock(tree);

	KUNIT_EXPECT_EQ(test, 0U, rust_maple_tree_entry_state_test_failures());
}

#ifdef CONFIG_DEBUG_MAPLE_TREE
static void maple_entry_state_test_invalid_store_debug(struct kunit *test)
{
	void *value = xa_mk_value(0x2101);
	struct maple_tree *tree = maple_entry_state_init(test);

	MA_STATE(store, tree, 20, 10);

	KUNIT_ASSERT_NOT_NULL(test, tree);
	rust_maple_tree_entry_state_test_reset();

	mtree_lock(tree);
	KUNIT_EXPECT_NULL(test, mas_store(&store, value));
	KUNIT_EXPECT_TRUE(test, mas_is_err(&store));
	KUNIT_EXPECT_EQ(test, ma_error, store.status);
	KUNIT_EXPECT_PTR_EQ(test, store.node, MA_ERROR(-EINVAL));
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 20));
	mtree_unlock(tree);

	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_STORE, MT_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U, maple_count(MT_STORE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U, rust_maple_tree_entry_state_test_failures());
}
#endif

static u32 maple_entry_state_sequence(struct ma_state *mas, u32 index)
{
	switch (index) {
	case MT_NEXT:
		return mas_next(mas, ULONG_MAX) ? 1 : 0;
	case MT_NEXT_RANGE:
		return mas_next_range(mas, ULONG_MAX) ? 1 : 0;
	case MT_PREV:
		return mas_prev(mas, 0) ? 1 : 0;
	case MT_PREV_RANGE:
		return mas_prev_range(mas, 0) ? 1 : 0;
	case MT_FIND:
		return mas_find(mas, ULONG_MAX) ? 1 : 0;
	case MT_FIND_RANGE:
		return mas_find_range(mas, ULONG_MAX) ? 1 : 0;
	case MT_FIND_REV:
		return mas_find_rev(mas, 0) ? 1 : 0;
	case MT_FIND_RANGE_REV:
		return mas_find_range_rev(mas, 0) ? 1 : 0;
	default:
		return 0;
	}
}

static void maple_entry_state_test_failure_entries(struct kunit *test)
{
	void *value = xa_mk_value(0x3001);
	struct maple_tree *tree = maple_entry_state_init(test);
	u32 entry;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, tree);
	ret = mtree_store_range(tree, 100, 110, value, GFP_KERNEL);
	KUNIT_ASSERT_EQ(test, ret, 0);

	for (entry = MT_NEXT; entry <= MT_FIND_RANGE_REV; entry++) {
		unsigned long index =
			entry == MT_PREV || entry == MT_PREV_RANGE ||
					entry == MT_FIND_REV ||
					entry == MT_FIND_RANGE_REV ?
				111 :
				100;
		MA_STATE(mas, tree, index, index);
		u32 before = mas.status;

		rust_maple_tree_entry_state_test_reset();
		maple_fail_next(entry);
		rcu_read_lock();
		KUNIT_EXPECT_EQ(test, 0U,
				maple_entry_state_sequence(&mas, entry));
		rcu_read_unlock();
		KUNIT_EXPECT_EQ(test, before, mas.status);
		KUNIT_EXPECT_EQ(test, index, mas.index);
		KUNIT_EXPECT_EQ(test, index, mas.last);
		maple_entry_state_expect_count(test, entry, 0);

		rcu_read_lock();
		maple_entry_state_sequence(&mas, entry);
		rcu_read_unlock();
		maple_entry_state_expect_count(test, entry, 1);
	}
}

static void maple_entry_state_test_failure_writes(struct kunit *test)
{
	void *value = xa_mk_value(0x4001);
	void *replacement = xa_mk_value(0x4002);
	struct maple_tree *tree = maple_entry_state_init(test);
	struct ma_state mas;

	KUNIT_ASSERT_NOT_NULL(test, tree);

	mas_init(&mas, tree, 1000);
	mas.last = 1010;
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_PREALLOCATE);
	mtree_lock(tree);
	KUNIT_EXPECT_EQ(test, -EIO, mas_preallocate(&mas, value, GFP_KERNEL));
	KUNIT_EXPECT_FALSE(test, mas.mas_flags & 1);
	maple_entry_state_expect_count(test, MT_PREALLOCATE, 0);
	KUNIT_ASSERT_EQ(test, mas_preallocate(&mas, value, GFP_KERNEL), 0);
	maple_entry_state_expect_count(test, MT_PREALLOCATE, 1);
	mas_destroy(&mas);
	mtree_unlock(tree);

	mas_init(&mas, tree, 2000);
	mas.last = 2010;
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_STORE);
	mtree_lock(tree);
	KUNIT_EXPECT_NULL(test, mas_store(&mas, value));
	mtree_unlock(tree);
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 2000));
	maple_entry_state_expect_count(test, MT_STORE, 0);
	mtree_lock(tree);
	KUNIT_EXPECT_NULL(test, mas_store(&mas, value));
	mtree_unlock(tree);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 2000), value);
	maple_entry_state_expect_count(test, MT_STORE, 1);

	mas_init(&mas, tree, 3000);
	mas.last = 3010;
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_STORE_GFP);
	mtree_lock(tree);
	KUNIT_EXPECT_EQ(test, -EIO,
			mas_store_gfp(&mas, replacement, GFP_KERNEL));
	mtree_unlock(tree);
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 3000));
	maple_entry_state_expect_count(test, MT_STORE_GFP, 0);
	mtree_lock(tree);
	KUNIT_EXPECT_EQ(test, 0, mas_store_gfp(&mas, replacement, GFP_KERNEL));
	mtree_unlock(tree);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 3000), replacement);
	maple_entry_state_expect_count(test, MT_STORE_GFP, 1);

	mas_init(&mas, tree, 4000);
	mas.last = 4010;
	mtree_lock(tree);
	KUNIT_ASSERT_EQ(test, mas_preallocate(&mas, value, GFP_KERNEL), 0);
	KUNIT_ASSERT_TRUE(test, mas.mas_flags & 1);
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_STORE_PREALLOC);
	mas_store_prealloc(&mas, value);
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 4000));
	KUNIT_EXPECT_TRUE(test, mas.mas_flags & 1);
	maple_entry_state_expect_count(test, MT_STORE_PREALLOC, 0);
	mas_store_prealloc(&mas, value);
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 4000), value);
	KUNIT_EXPECT_FALSE(test, mas.mas_flags & 1);
	maple_entry_state_expect_count(test, MT_STORE_PREALLOC, 1);

	mas_init(&mas, tree, 3005);
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_ERASE);
	KUNIT_EXPECT_NULL(test, mas_erase(&mas));
	KUNIT_EXPECT_PTR_EQ(test, mtree_load(tree, 3000), replacement);
	maple_entry_state_expect_count(test, MT_ERASE, 0);
	KUNIT_EXPECT_PTR_EQ(test, mas_erase(&mas), replacement);
	KUNIT_EXPECT_NULL(test, mtree_load(tree, 3005));
	maple_entry_state_expect_count(test, MT_ERASE, 1);

	mas_init(&mas, tree, 0);
	mas.last = ULONG_MAX;
	KUNIT_ASSERT_EQ(test, mas_preallocate(&mas, value, GFP_KERNEL), 0);
	KUNIT_ASSERT_TRUE(test, mas.mas_flags & 1);
	KUNIT_ASSERT_TRUE(test, maple_entry_state_has_nodes(&mas));
	rust_maple_tree_entry_state_test_reset();
	maple_fail_next(MT_DESTROY);
	mas_destroy(&mas);
	KUNIT_EXPECT_TRUE(test, mas.mas_flags & 1);
	KUNIT_EXPECT_TRUE(test, maple_entry_state_has_nodes(&mas));
	maple_entry_state_expect_count(test, MT_DESTROY, 0);
	mas_destroy(&mas);
	KUNIT_EXPECT_FALSE(test, mas.mas_flags & 1);
	KUNIT_EXPECT_FALSE(test, maple_entry_state_has_nodes(&mas));
	maple_entry_state_expect_count(test, MT_DESTROY, 1);
	mtree_unlock(tree);
}

struct maple_entry_state_worker {
	struct maple_tree *tree;
	unsigned long base;
	struct completion done;
	int error;
	atomic_t completed;
};

static int maple_entry_state_worker_fn(void *data)
{
	struct maple_entry_state_worker *worker = data;
	void *value = xa_mk_value(0x5001 + worker->base / 1000);
	unsigned int i;

	for (i = 0; i < MAPLE_ENTRY_STATE_ITERATIONS; i++) {
		MA_STATE(store, worker->tree, worker->base, worker->base + 7);
		MA_STATE(find, worker->tree, worker->base, worker->base + 7);
		MA_STATE(erase, worker->tree, worker->base, worker->base);
		MA_STATE(cleanup, worker->tree, worker->base + 64,
			 worker->base + 71);
		void *entry;
		int ret;

		mtree_lock(worker->tree);
		mas_store(&store, value);
		entry = mas_find(&find, worker->base + 7);
		if (entry != value) {
			worker->error = -EINVAL;
			mtree_unlock(worker->tree);
			break;
		}
		entry = mas_erase(&erase);
		if (entry != value) {
			worker->error = -EINVAL;
			mtree_unlock(worker->tree);
			break;
		}
		ret = mas_preallocate(&cleanup, value, GFP_KERNEL);
		if (ret) {
			worker->error = ret;
			mtree_unlock(worker->tree);
			break;
		}
		mas_destroy(&cleanup);
		mtree_unlock(worker->tree);
		atomic_inc(&worker->completed);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void maple_entry_state_test_concurrent(struct kunit *test)
{
	struct maple_entry_state_worker workers[MAPLE_ENTRY_STATE_WORKERS];
	struct task_struct *tasks[MAPLE_ENTRY_STATE_WORKERS];
	struct maple_tree *tree = maple_entry_state_init(test);
	unsigned int expected =
		MAPLE_ENTRY_STATE_WORKERS * MAPLE_ENTRY_STATE_ITERATIONS;
	unsigned int i;

	KUNIT_ASSERT_NOT_NULL(test, tree);
	for (i = 0; i < MAPLE_ENTRY_STATE_WORKERS; i++) {
		workers[i].tree = tree;
		workers[i].base = i * 1000;
		workers[i].error = 0;
		init_completion(&workers[i].done);
		atomic_set(&workers[i].completed, 0);
		KUNIT_ASSERT_EQ(test,
				mtree_store_range(tree, workers[i].base,
						  workers[i].base + 7,
						  xa_mk_value(0x5001 + i),
						  GFP_KERNEL),
				0);
	}

	rust_maple_tree_entry_state_test_reset();
	for (i = 0; i < MAPLE_ENTRY_STATE_WORKERS; i++) {
		tasks[i] = kthread_run(maple_entry_state_worker_fn, &workers[i],
				       "maple-entry-%u", i);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[i]));
	}
	for (i = 0; i < MAPLE_ENTRY_STATE_WORKERS; i++) {
		wait_for_completion(&workers[i].done);
		KUNIT_EXPECT_EQ(test, 0, workers[i].error);
		KUNIT_EXPECT_EQ(test, MAPLE_ENTRY_STATE_ITERATIONS,
				atomic_read(&workers[i].completed));
	}

	KUNIT_EXPECT_EQ(test, expected, maple_count(MT_STORE, MT_ENTRY));
	KUNIT_EXPECT_EQ(test, expected, maple_count(MT_STORE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, expected, maple_count(MT_FIND, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, expected, maple_count(MT_ERASE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, expected,
			maple_count(MT_PREALLOCATE, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, expected, maple_count(MT_DESTROY, MT_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U, rust_maple_tree_entry_state_test_failures());
}

static struct kunit_case maple_entry_state_test_cases[] = {
	KUNIT_CASE(maple_entry_state_test_traversal),
	KUNIT_CASE(maple_entry_state_test_store_paths),
#ifdef CONFIG_DEBUG_MAPLE_TREE
	KUNIT_CASE(maple_entry_state_test_invalid_store_debug),
#endif
	KUNIT_CASE(maple_entry_state_test_failure_entries),
	KUNIT_CASE(maple_entry_state_test_failure_writes),
	KUNIT_CASE(maple_entry_state_test_concurrent),
	{}
};

static struct kunit_suite maple_entry_state_test_suite = {
	.name = "maple-tree-entry-state",
	.test_cases = maple_entry_state_test_cases,
};

kunit_test_suite(maple_entry_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for direct native Maple Tree entries");
MODULE_LICENSE("GPL");
