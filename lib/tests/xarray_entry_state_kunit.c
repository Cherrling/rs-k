// SPDX-License-Identifier: GPL-2.0
/*
 * KUnit tests for direct native XArray state entries.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/xarray-entry-state-rust.h>
#include <linux/xarray.h>

#define XARRAY_ENTRY_STATE_WORKERS 4
#define XARRAY_ENTRY_STATE_ITERATIONS 64

enum xarray_entry_state_test_stage {
	XE_ENTRY = RUST_XARRAY_ENTRY_STATE_STAGE_ENTRY,
	XE_COMPLETE = RUST_XARRAY_ENTRY_STATE_STAGE_COMPLETE,
};

enum xarray_entry_state_test_entry {
	XE_LOAD = RUST_XARRAY_ENTRY_STATE_LOAD,
	XE_LOAD_ADVANCED = RUST_XARRAY_ENTRY_STATE_LOAD_ADVANCED,
	XE_DESTROY = RUST_XARRAY_ENTRY_STATE_DESTROY,
	XE_NOMEM = RUST_XARRAY_ENTRY_STATE_NOMEM,
	XE_CREATE_RANGE = RUST_XARRAY_ENTRY_STATE_CREATE_RANGE,
	XE_STORE = RUST_XARRAY_ENTRY_STATE_STORE,
	XE_GET_MARK = RUST_XARRAY_ENTRY_STATE_GET_MARK,
	XE_SET_MARK = RUST_XARRAY_ENTRY_STATE_SET_MARK,
	XE_CLEAR_MARK = RUST_XARRAY_ENTRY_STATE_CLEAR_MARK,
	XE_INIT_MARKS = RUST_XARRAY_ENTRY_STATE_INIT_MARKS,
	XE_SPLIT_ALLOC = RUST_XARRAY_ENTRY_STATE_SPLIT_ALLOC,
	XE_SPLIT = RUST_XARRAY_ENTRY_STATE_SPLIT,
	XE_TRY_SPLIT_MIN = RUST_XARRAY_ENTRY_STATE_TRY_SPLIT_MIN_ORDER,
	XE_TRY_SPLIT = RUST_XARRAY_ENTRY_STATE_TRY_SPLIT,
	XE_PAUSE = RUST_XARRAY_ENTRY_STATE_PAUSE,
	XE_PREV = RUST_XARRAY_ENTRY_STATE_PREV,
	XE_NEXT = RUST_XARRAY_ENTRY_STATE_NEXT,
	XE_FIND = RUST_XARRAY_ENTRY_STATE_FIND,
	XE_FIND_MARKED = RUST_XARRAY_ENTRY_STATE_FIND_MARKED,
	XE_FIND_CONFLICT = RUST_XARRAY_ENTRY_STATE_FIND_CONFLICT,
	XE_STORE_RANGE = RUST_XARRAY_ENTRY_STATE_STORE_RANGE,
	XE_XAS_GET_ORDER = RUST_XARRAY_ENTRY_STATE_XAS_GET_ORDER,
	XE_XA_GET_ORDER = RUST_XARRAY_ENTRY_STATE_XA_GET_ORDER,
	XE_DESTROY_TREE = RUST_XARRAY_ENTRY_STATE_DESTROY_TREE,
};

static void xarray_entry_state_destroy(void *data)
{
	xa_destroy(data);
}

static struct xarray *xarray_entry_state_init(struct kunit *test)
{
	struct xarray *xa;

	xa = kunit_kzalloc(test, sizeof(*xa), GFP_KERNEL);
	if (!xa) {
		KUNIT_FAIL(test, "failed to allocate XArray");
		return NULL;
	}

	xa_init(xa);
	if (kunit_add_action_or_reset(test, xarray_entry_state_destroy, xa)) {
		KUNIT_FAIL(test, "failed to register XArray cleanup");
		return NULL;
	}

	return xa;
}

static u32 xe_count(u32 entry, u32 stage)
{
	return rust_xarray_entry_state_test_count(entry, stage);
}

static void xe_reset(void)
{
	rust_xarray_entry_state_test_reset();
}

static void xe_fail_next(u32 entry)
{
	rust_xarray_entry_state_test_fail_next(entry);
}

static void xe_expect_retry(struct kunit *test, u32 entry)
{
	KUNIT_EXPECT_EQ(test, 2U, xe_count(entry, XE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U, xe_count(entry, XE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static bool xe_state_equal(const struct xa_state *left,
			   const struct xa_state *right)
{
	return left->xa == right->xa && left->xa_index == right->xa_index &&
	       left->xa_shift == right->xa_shift &&
	       left->xa_sibs == right->xa_sibs &&
	       left->xa_offset == right->xa_offset &&
	       left->xa_node == right->xa_node &&
	       left->xa_alloc == right->xa_alloc &&
	       left->xa_update == right->xa_update &&
	       left->xa_lru == right->xa_lru;
}

static void xarray_entry_state_store_order(struct kunit *test,
					   struct xarray *xa,
					   unsigned long index,
					   unsigned int order, void *entry)
{
	XA_STATE_ORDER(xas, xa, index, order);
	void *old;

	do {
		xas_lock(&xas);
		old = xas_store(&xas, entry);
		xas_unlock(&xas);
	} while (xas_nomem(&xas, GFP_KERNEL));

	KUNIT_ASSERT_NULL(test, old);
}

static void xarray_entry_state_test_load_store(struct kunit *test)
{
	void *first = xa_mk_value(0x11001);
	void *second = xa_mk_value(0x11002);
	void *range = xa_mk_value(0x11003);
	struct xarray *xa = xarray_entry_state_init(test);
	struct xa_state before;
	XA_STATE(store, NULL, 100);
	XA_STATE(load, NULL, 2);

	KUNIT_ASSERT_NOT_NULL(test, xa);
	KUNIT_ASSERT_NULL(test, xa_store(xa, 2, first, GFP_KERNEL));

	xe_reset();
	xe_fail_next(XE_LOAD);
	KUNIT_EXPECT_NULL(test, xa_load(xa, 2));
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, 2), first);
	xe_expect_retry(test, XE_LOAD);

	load.xa = xa;
	before = load;
	xe_reset();
	xe_fail_next(XE_LOAD_ADVANCED);
	rcu_read_lock();
	KUNIT_EXPECT_NULL(test, xas_load(&load));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&load, &before));
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&load), first);
	rcu_read_unlock();
	xe_expect_retry(test, XE_LOAD_ADVANCED);

	store.xa = xa;
	xas_lock(&store);
	before = store;
	xe_reset();
	xe_fail_next(XE_STORE);
	KUNIT_EXPECT_NULL(test, xas_store(&store, second));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&store, &before));
	KUNIT_EXPECT_NULL(test, xa_load(xa, 100));
	KUNIT_EXPECT_NULL(test, xas_store(&store, second));
	xas_unlock(&store);
	xe_expect_retry(test, XE_STORE);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, 100), second);

	xe_reset();
	xe_fail_next(XE_STORE_RANGE);
	KUNIT_EXPECT_NULL(test, xa_store_range(xa, XA_CHUNK_SIZE * 8,
					       XA_CHUNK_SIZE * 8 + 7, range,
					       GFP_KERNEL));
	KUNIT_EXPECT_NULL(test, xa_load(xa, XA_CHUNK_SIZE * 8));
	KUNIT_EXPECT_NULL(test, xa_store_range(xa, XA_CHUNK_SIZE * 8,
					       XA_CHUNK_SIZE * 8 + 7, range,
					       GFP_KERNEL));
	xe_expect_retry(test, XE_STORE_RANGE);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, XA_CHUNK_SIZE * 8), range);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, XA_CHUNK_SIZE * 8 + 7), range);

	load.xa = xa;
	load.xa_index = XA_CHUNK_SIZE * 8 + 3;
	load.xa_node = XAS_RESTART;
	before = load;
	xe_reset();
	xe_fail_next(XE_XAS_GET_ORDER);
	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&load), range);
	before = load;
	KUNIT_EXPECT_EQ(test, 0, xas_get_order(&load));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&load, &before));
	KUNIT_EXPECT_EQ(test, 3, xas_get_order(&load));
	rcu_read_unlock();
	xe_expect_retry(test, XE_XAS_GET_ORDER);

	xe_reset();
	xe_fail_next(XE_XA_GET_ORDER);
	KUNIT_EXPECT_EQ(test, 0, xa_get_order(xa, XA_CHUNK_SIZE * 8 + 3));
	KUNIT_EXPECT_EQ(test, 3, xa_get_order(xa, XA_CHUNK_SIZE * 8 + 3));
	xe_expect_retry(test, XE_XA_GET_ORDER);

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static void xarray_entry_state_test_preallocation(struct kunit *test)
{
	void *entry = xa_mk_value(0x12001);
	struct xarray *xa = xarray_entry_state_init(test);
	struct xa_state before;
	XA_STATE(nomem, NULL, 0);
	XA_STATE_ORDER(range, NULL, 128, 3);
	struct xa_node *created;
	unsigned int i;
	bool stores_valid = true;

	KUNIT_ASSERT_NOT_NULL(test, xa);

	nomem.xa = xa;
	xas_set_err(&nomem, -ENOMEM);
	before = nomem;
	xe_reset();
	xe_fail_next(XE_NOMEM);
	KUNIT_EXPECT_FALSE(test, xas_nomem(&nomem, GFP_KERNEL));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&nomem, &before));
	KUNIT_EXPECT_TRUE(test, xas_nomem(&nomem, GFP_KERNEL));
	xe_expect_retry(test, XE_NOMEM);
	KUNIT_EXPECT_NOT_NULL(test, nomem.xa_alloc);

	before = nomem;
	xe_reset();
	xe_fail_next(XE_DESTROY);
	xas_destroy(&nomem);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&nomem, &before));
	KUNIT_EXPECT_NOT_NULL(test, nomem.xa_alloc);
	xas_destroy(&nomem);
	xe_expect_retry(test, XE_DESTROY);
	KUNIT_EXPECT_NULL(test, nomem.xa_alloc);

	range.xa = xa;
	xas_lock(&range);
	before = range;
	xe_reset();
	xe_fail_next(XE_CREATE_RANGE);
	xas_create_range(&range);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&range, &before));
	created = range.xa_node;
	xas_create_range(&range);
	for (i = 0; i < (1U << 3); i++) {
		if (xas_store(&range, entry))
			stores_valid = false;
		if (i + 1 < (1U << 3))
			xas_next(&range);
	}
	xas_unlock(&range);
	xe_expect_retry(test, XE_CREATE_RANGE);
	KUNIT_EXPECT_NOT_NULL(test, created);
	KUNIT_EXPECT_TRUE(test, stores_valid);
	KUNIT_EXPECT_EQ(test, 0, xas_error(&range));
	KUNIT_EXPECT_EQ(test, 0U, range.xa_shift);
	KUNIT_EXPECT_EQ(test, 0U, range.xa_sibs);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, 128), entry);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, 135), entry);

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static void xarray_entry_state_test_splits(struct kunit *test)
{
	void *old = xa_mk_value(0x13001);
	void *replacement = xa_mk_value(0x13002);
	void *try_old = xa_mk_value(0x13003);
	unsigned int old_order = 2 * XA_CHUNK_SHIFT;
	unsigned int new_order = XA_CHUNK_SHIFT;
	unsigned long try_index = 1UL << 14;
	unsigned long try_last = try_index + (1UL << (new_order + 1)) - 1;
	struct xarray *xa = xarray_entry_state_init(test);
	struct xa_state before;
	XA_STATE_ORDER(split_alloc, NULL, 0, new_order);
	XA_STATE_ORDER(try_split, NULL, try_index, new_order);

	KUNIT_ASSERT_NOT_NULL(test, xa);
	xarray_entry_state_store_order(test, xa, 0, old_order, old);

	split_alloc.xa = xa;
	before = split_alloc;
	xe_reset();
	xe_fail_next(XE_SPLIT_ALLOC);
	xas_split_alloc(&split_alloc, replacement, old_order, GFP_KERNEL);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&split_alloc, &before));
	KUNIT_EXPECT_NULL(test, split_alloc.xa_alloc);
	xas_split_alloc(&split_alloc, replacement, old_order, GFP_KERNEL);
	xe_expect_retry(test, XE_SPLIT_ALLOC);
	KUNIT_EXPECT_NOT_NULL(test, split_alloc.xa_alloc);
	KUNIT_EXPECT_EQ(test, 0, xas_error(&split_alloc));

	before = split_alloc;
	xas_lock(&split_alloc);
	xe_reset();
	xe_fail_next(XE_SPLIT);
	xas_split(&split_alloc, replacement, old_order);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&split_alloc, &before));
	xas_split(&split_alloc, replacement, old_order);
	xas_unlock(&split_alloc);
	xe_expect_retry(test, XE_SPLIT);
	KUNIT_EXPECT_NULL(test, split_alloc.xa_alloc);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, 0), replacement);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, XA_CHUNK_SIZE - 1), replacement);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, XA_CHUNK_SIZE), replacement);

	xe_reset();
	xe_fail_next(XE_TRY_SPLIT_MIN);
	KUNIT_EXPECT_EQ(test, 0U, xas_try_split_min_order(XA_CHUNK_SHIFT));
	KUNIT_EXPECT_EQ(test, XA_CHUNK_SHIFT - 1,
			xas_try_split_min_order(XA_CHUNK_SHIFT));
	xe_expect_retry(test, XE_TRY_SPLIT_MIN);

	xarray_entry_state_store_order(test, xa, try_index, new_order + 1,
				       try_old);
	try_split.xa = xa;
	before = try_split;
	xas_lock(&try_split);
	xe_reset();
	xe_fail_next(XE_TRY_SPLIT);
	xas_try_split(&try_split, try_old, new_order + 1);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&try_split, &before));
	xas_try_split(&try_split, try_old, new_order + 1);
	xas_unlock(&try_split);
	xe_expect_retry(test, XE_TRY_SPLIT);
	KUNIT_EXPECT_EQ(test, 0, xas_error(&try_split));
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, try_index), try_old);
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, try_last), try_old);

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static void xarray_entry_state_test_marks(struct kunit *test)
{
	void *entry = xa_mk_value(0x14001);
	struct xarray *xa = xarray_entry_state_init(test);
	struct xa_state before;
	XA_STATE(mark, NULL, 8);
	bool marked;

	KUNIT_ASSERT_NOT_NULL(test, xa);
	KUNIT_ASSERT_NULL(test, xa_store(xa, 8, entry, GFP_KERNEL));

	mark.xa = xa;
	xas_lock(&mark);
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&mark), entry);
	before = mark;
	xe_reset();
	xe_fail_next(XE_SET_MARK);
	xas_set_mark(&mark, XA_MARK_1);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&mark, &before));
	xas_set_mark(&mark, XA_MARK_1);
	xas_unlock(&mark);
	xe_expect_retry(test, XE_SET_MARK);
	KUNIT_EXPECT_TRUE(test, xa_get_mark(xa, 8, XA_MARK_1));

	xas_lock(&mark);
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&mark), entry);
	before = mark;
	xe_reset();
	xe_fail_next(XE_GET_MARK);
	marked = xas_get_mark(&mark, XA_MARK_1);
	KUNIT_EXPECT_FALSE(test, marked);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&mark, &before));
	marked = xas_get_mark(&mark, XA_MARK_1);
	xas_unlock(&mark);
	xe_expect_retry(test, XE_GET_MARK);
	KUNIT_EXPECT_TRUE(test, marked);

	xas_lock(&mark);
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&mark), entry);
	before = mark;
	xe_reset();
	xe_fail_next(XE_CLEAR_MARK);
	xas_clear_mark(&mark, XA_MARK_1);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&mark, &before));
	xas_clear_mark(&mark, XA_MARK_1);
	xas_unlock(&mark);
	xe_expect_retry(test, XE_CLEAR_MARK);
	KUNIT_EXPECT_FALSE(test, xa_get_mark(xa, 8, XA_MARK_1));

	xa_set_mark(xa, 8, XA_MARK_2);
	xas_lock(&mark);
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&mark), entry);
	before = mark;
	xe_reset();
	xe_fail_next(XE_INIT_MARKS);
	xas_init_marks(&mark);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&mark, &before));
	xas_init_marks(&mark);
	xas_unlock(&mark);
	xe_expect_retry(test, XE_INIT_MARKS);
	KUNIT_EXPECT_FALSE(test, xa_get_mark(xa, 8, XA_MARK_2));

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static void xarray_entry_state_test_iterators(struct kunit *test)
{
	void *low = xa_mk_value(0x15001);
	void *middle = xa_mk_value(0x15002);
	void *range = xa_mk_value(0x15003);
	void *below = xa_mk_value(0x15004);
	void *above = xa_mk_value(0x15005);
	unsigned long range_first = XA_CHUNK_SIZE * 4;
	struct xarray *xa = xarray_entry_state_init(test);
	struct xa_state before;
	XA_STATE(pause, NULL, 8);
	XA_STATE(prev, NULL, 200);
	XA_STATE(next, NULL, 8);
	XA_STATE(find, NULL, 0);
	XA_STATE(marked_find, NULL, 0);
	XA_STATE_ORDER(conflict, NULL, (range_first + 1), 0);
	void *result;

	KUNIT_ASSERT_NOT_NULL(test, xa);
	KUNIT_ASSERT_NULL(test, xa_store(xa, 8, low, GFP_KERNEL));
	KUNIT_ASSERT_NULL(test, xa_store(xa, 9, above, GFP_KERNEL));
	KUNIT_ASSERT_NULL(test, xa_store(xa, 199, below, GFP_KERNEL));
	KUNIT_ASSERT_NULL(test, xa_store(xa, 200, middle, GFP_KERNEL));
	xa_set_mark(xa, 200, XA_MARK_0);
	KUNIT_ASSERT_NULL(test, xa_store_range(xa, range_first, range_first + 7,
					       range, GFP_KERNEL));

	pause.xa = xa;
	before = pause;
	xe_reset();
	xe_fail_next(XE_PAUSE);
	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&pause), low);
	before = pause;
	xas_pause(&pause);
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&pause, &before));
	xas_pause(&pause);
	rcu_read_unlock();
	xe_expect_retry(test, XE_PAUSE);
	KUNIT_EXPECT_PTR_EQ(test, pause.xa_node, XAS_RESTART);
	KUNIT_EXPECT_EQ(test, 9UL, pause.xa_index);

	prev.xa = xa;
	before = prev;
	xe_reset();
	xe_fail_next(XE_PREV);
	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&prev), middle);
	before = prev;
	KUNIT_EXPECT_NULL(test, __xas_prev(&prev));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&prev, &before));
	result = __xas_prev(&prev);
	rcu_read_unlock();
	xe_expect_retry(test, XE_PREV);
	KUNIT_EXPECT_PTR_EQ(test, result, below);
	KUNIT_EXPECT_EQ(test, 199UL, prev.xa_index);

	next.xa = xa;
	before = next;
	xe_reset();
	xe_fail_next(XE_NEXT);
	rcu_read_lock();
	KUNIT_EXPECT_PTR_EQ(test, xas_load(&next), low);
	before = next;
	KUNIT_EXPECT_NULL(test, __xas_next(&next));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&next, &before));
	result = __xas_next(&next);
	rcu_read_unlock();
	xe_expect_retry(test, XE_NEXT);
	KUNIT_EXPECT_PTR_EQ(test, result, above);
	KUNIT_EXPECT_EQ(test, 9UL, next.xa_index);

	find.xa = xa;
	before = find;
	xe_reset();
	xe_fail_next(XE_FIND);
	rcu_read_lock();
	KUNIT_EXPECT_NULL(test, xas_find(&find, ULONG_MAX));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&find, &before));
	result = xas_find(&find, ULONG_MAX);
	rcu_read_unlock();
	xe_expect_retry(test, XE_FIND);
	KUNIT_EXPECT_PTR_EQ(test, result, low);
	KUNIT_EXPECT_EQ(test, 8UL, find.xa_index);

	marked_find.xa = xa;
	before = marked_find;
	xe_reset();
	xe_fail_next(XE_FIND_MARKED);
	rcu_read_lock();
	KUNIT_EXPECT_NULL(test,
			  xas_find_marked(&marked_find, ULONG_MAX, XA_MARK_0));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&marked_find, &before));
	result = xas_find_marked(&marked_find, ULONG_MAX, XA_MARK_0);
	rcu_read_unlock();
	xe_expect_retry(test, XE_FIND_MARKED);
	KUNIT_EXPECT_PTR_EQ(test, result, middle);
	KUNIT_EXPECT_EQ(test, 200UL, marked_find.xa_index);

	conflict.xa = xa;
	xas_lock(&conflict);
	before = conflict;
	xe_reset();
	xe_fail_next(XE_FIND_CONFLICT);
	KUNIT_EXPECT_NULL(test, xas_find_conflict(&conflict));
	KUNIT_EXPECT_TRUE(test, xe_state_equal(&conflict, &before));
	result = xas_find_conflict(&conflict);
	xas_unlock(&conflict);
	xe_expect_retry(test, XE_FIND_CONFLICT);
	KUNIT_EXPECT_PTR_EQ(test, result, range);
	KUNIT_EXPECT_EQ(test, range_first + 1, conflict.xa_index);

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

static void xarray_entry_state_test_teardown(struct kunit *test)
{
	unsigned long index = XA_CHUNK_SIZE * XA_CHUNK_SIZE + 17;
	void *entry = xa_mk_value(0x16001);
	struct xarray *xa = xarray_entry_state_init(test);
	void *head;

	KUNIT_ASSERT_NOT_NULL(test, xa);
	KUNIT_ASSERT_NULL(test, xa_store(xa, index, entry, GFP_KERNEL));

	xe_reset();
	xe_fail_next(XE_DESTROY_TREE);
	xa_destroy(xa);
	rcu_read_lock();
	head = xa_head(xa);
	rcu_read_unlock();
	KUNIT_EXPECT_TRUE(test, xa_is_node(head));
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, index), entry);
	xa_destroy(xa);
	xe_expect_retry(test, XE_DESTROY_TREE);
	rcu_barrier();
	KUNIT_EXPECT_TRUE(test, xa_empty(xa));
	KUNIT_EXPECT_NULL(test, xa_load(xa, index));
	KUNIT_ASSERT_NULL(test, xa_store(xa, index + 1, entry, GFP_KERNEL));
	KUNIT_EXPECT_PTR_EQ(test, xa_load(xa, index + 1), entry);

	KUNIT_EXPECT_EQ(test, 1U, rust_xarray_entry_state_test_failures());
}

struct xarray_entry_state_worker {
	struct xarray *xa;
	unsigned long base;
	void *value;
	struct completion done;
	int error;
};

static int xarray_entry_state_worker_fn(void *data)
{
	struct xarray_entry_state_worker *worker = data;
	unsigned int i;

	for (i = 0; i < XARRAY_ENTRY_STATE_ITERATIONS; i++) {
		XA_STATE(find, worker->xa, worker->base);
		void *entry;

		if (xa_store_range(worker->xa, worker->base, worker->base + 3,
				   worker->value, GFP_KERNEL)) {
			worker->error = -EIO;
			break;
		}
		entry = xa_load(worker->xa, worker->base + i % 4);
		if (entry != worker->value) {
			worker->error = -EINVAL;
			break;
		}

		rcu_read_lock();
		entry = xas_find(&find, worker->base + 3);
		rcu_read_unlock();
		if (entry != worker->value) {
			worker->error = -ENOENT;
			break;
		}

		if (xa_store_range(worker->xa, worker->base, worker->base + 3,
				   NULL, GFP_KERNEL)) {
			worker->error = -EBUSY;
			break;
		}
		if (xa_load(worker->xa, worker->base)) {
			worker->error = -EINVAL;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void xarray_entry_state_test_concurrent(struct kunit *test)
{
	struct xarray_entry_state_worker workers[XARRAY_ENTRY_STATE_WORKERS];
	struct task_struct *tasks[XARRAY_ENTRY_STATE_WORKERS];
	u32 iterations =
		XARRAY_ENTRY_STATE_WORKERS * XARRAY_ENTRY_STATE_ITERATIONS;
	struct xarray *xa = xarray_entry_state_init(test);
	unsigned int i;

	KUNIT_ASSERT_NOT_NULL(test, xa);
	for (i = 0; i < XARRAY_ENTRY_STATE_WORKERS; i++) {
		workers[i].xa = xa;
		workers[i].base = i * XA_CHUNK_SIZE * 4;
		workers[i].value = xa_mk_value(0x17001 + i);
		workers[i].error = 0;
		init_completion(&workers[i].done);
	}

	xe_reset();
	for (i = 0; i < XARRAY_ENTRY_STATE_WORKERS; i++) {
		tasks[i] = kthread_run(xarray_entry_state_worker_fn,
				       &workers[i], "xarray-entry-%u", i);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[i]));
	}
	for (i = 0; i < XARRAY_ENTRY_STATE_WORKERS; i++) {
		wait_for_completion(&workers[i].done);
		KUNIT_EXPECT_EQ(test, 0, workers[i].error);
	}

	KUNIT_EXPECT_EQ(test, 2 * iterations, xe_count(XE_LOAD, XE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2 * iterations, xe_count(XE_LOAD, XE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2 * iterations,
			xe_count(XE_STORE_RANGE, XE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2 * iterations,
			xe_count(XE_STORE_RANGE, XE_COMPLETE));
	KUNIT_EXPECT_EQ(test, iterations, xe_count(XE_FIND, XE_ENTRY));
	KUNIT_EXPECT_EQ(test, iterations, xe_count(XE_FIND, XE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U, rust_xarray_entry_state_test_failures());
}

static struct kunit_case xarray_entry_state_test_cases[] = {
	KUNIT_CASE(xarray_entry_state_test_load_store),
	KUNIT_CASE(xarray_entry_state_test_preallocation),
	KUNIT_CASE(xarray_entry_state_test_splits),
	KUNIT_CASE(xarray_entry_state_test_marks),
	KUNIT_CASE(xarray_entry_state_test_iterators),
	KUNIT_CASE(xarray_entry_state_test_teardown),
	KUNIT_CASE(xarray_entry_state_test_concurrent),
	{}
};

static struct kunit_suite xarray_entry_state_test_suite = {
	.name = "xarray-entry-state",
	.test_cases = xarray_entry_state_test_cases,
};

kunit_test_suite(xarray_entry_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for direct native XArray state entries");
MODULE_LICENSE("GPL");
