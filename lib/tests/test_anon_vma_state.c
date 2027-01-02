// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/anon-vma-state-rust.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/sched.h>

#define ANON_VMA_TEST_BASE 0x10000000UL
#define ANON_VMA_TEST_WORKERS 4
#define ANON_VMA_TEST_ITERATIONS 32
#define ANON_VMA_TEST_TIMEOUT (10 * HZ)

struct anon_vma_state_test_worker_context {
	struct vm_area_struct *vma;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct anon_vma_state_test_workers {
	struct task_struct *tasks[ANON_VMA_TEST_WORKERS];
};

static struct mm_struct *anon_vma_state_test_mm(struct kunit *test)
{
	struct mm_struct *mm = mm_alloc();

	KUNIT_ASSERT_NOT_NULL(test, mm);
	return mm;
}

static struct vm_area_struct *anon_vma_state_test_add(struct kunit *test,
						      struct mm_struct *mm,
						      unsigned long start,
						      unsigned long pgoff,
						      unsigned long anon_pgoff)
{
	const unsigned long flags = VM_READ | VM_WRITE | VM_MAYREAD |
				    VM_MAYWRITE;
	struct vm_area_struct *vma;
	int ret;

	ret = anon_vma_state_test_add_vma(mm, start, start + PAGE_SIZE, flags,
					  pgoff, anon_pgoff, &vma);
	KUNIT_ASSERT_EQ(test, 0, ret);
	return vma;
}

static struct anon_vma_state_test_snapshot
anon_vma_state_test_get_snapshot(struct vm_area_struct *vma)
{
	struct anon_vma_state_test_snapshot snapshot;

	anon_vma_state_test_snapshot(vma, &snapshot);
	return snapshot;
}

static void anon_vma_state_test_public_lifecycle(struct kunit *test)
{
	struct anon_vma_state_test_snapshot before;
	struct anon_vma_state_test_snapshot shared;
	struct anon_vma_state_test_snapshot alone;
	struct vm_area_struct *first;
	struct vm_area_struct *second;
	struct vm_area_struct *third;
	struct mm_struct *mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;

	first = anon_vma_state_test_add(test, mm, base, page, page);
	second = anon_vma_state_test_add(test, mm, base + PAGE_SIZE, page + 1,
					 page + 1);
	third = anon_vma_state_test_add(test, mm, base + 2 * PAGE_SIZE,
					page + 2, page + 2);

	before = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_NULL(test, before.active);
	KUNIT_EXPECT_EQ(test, 0UL, before.chain_count);

	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(first));
	alone = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_NOT_NULL(test, alone.active);
	KUNIT_EXPECT_PTR_EQ(test, alone.active, alone.root);
	KUNIT_EXPECT_TRUE(test, alone.root_is_self);
	KUNIT_EXPECT_EQ(test, 1UL, alone.chain_count);
	KUNIT_EXPECT_EQ(test, 1UL, alone.num_children);
	KUNIT_EXPECT_EQ(test, 1UL, alone.num_active_vmas);
	KUNIT_EXPECT_EQ(test, 1, alone.refcount);
	KUNIT_EXPECT_FALSE(test, alone.tree_empty);

	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(second));
	shared = anon_vma_state_test_get_snapshot(second);
	KUNIT_EXPECT_PTR_EQ(test, shared.active, alone.active);
	KUNIT_EXPECT_EQ(test, 1UL, shared.chain_count);
	KUNIT_EXPECT_EQ(test, 2UL, shared.num_active_vmas);
	KUNIT_EXPECT_EQ(test, 1UL, shared.num_children);

	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(third));
	shared = anon_vma_state_test_get_snapshot(third);
	KUNIT_EXPECT_PTR_EQ(test, shared.active, alone.active);
	KUNIT_EXPECT_EQ(test, 3UL, shared.num_active_vmas);

	anon_vma_state_test_unlink(second);
	shared = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_EQ(test, 2UL, shared.num_active_vmas);
	before = anon_vma_state_test_get_snapshot(second);
	KUNIT_EXPECT_NULL(test, before.active);
	KUNIT_EXPECT_EQ(test, 0UL, before.chain_count);

	anon_vma_state_test_unlink(first);
	shared = anon_vma_state_test_get_snapshot(third);
	KUNIT_EXPECT_EQ(test, 1UL, shared.num_active_vmas);
	KUNIT_EXPECT_EQ(test, 1UL, shared.num_children);

	anon_vma_state_test_unlink(third);
	before = anon_vma_state_test_get_snapshot(third);
	KUNIT_EXPECT_NULL(test, before.active);
	KUNIT_EXPECT_EQ(test, 0UL, before.chain_count);

	mmput(mm);
}

static void anon_vma_state_test_find_and_reuse(struct kunit *test)
{
	struct anon_vma_state_test_snapshot a;
	struct anon_vma_state_test_snapshot b;
	struct anon_vma_state_test_snapshot c;
	struct anon_vma_state_test_snapshot d;
	struct vm_area_struct *first;
	struct vm_area_struct *middle;
	struct vm_area_struct *last;
	struct vm_area_struct *incompatible;
	struct anon_vma *selected;
	struct mm_struct *mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;

	first = anon_vma_state_test_add(test, mm, base, page, page);
	middle = anon_vma_state_test_add(test, mm, base + PAGE_SIZE, page + 1,
					 page + 1);
	last = anon_vma_state_test_add(test, mm, base + 2 * PAGE_SIZE, page + 2,
				       page + 2);

	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(first));
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(last));
	a = anon_vma_state_test_get_snapshot(first);
	c = anon_vma_state_test_get_snapshot(last);
	KUNIT_EXPECT_PTR_NE(test, a.active, c.active);

	selected = anon_vma_state_test_find_mergeable(middle);
	KUNIT_EXPECT_PTR_EQ(test, c.active, selected);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(middle));
	b = anon_vma_state_test_get_snapshot(middle);
	KUNIT_EXPECT_PTR_EQ(test, b.active, c.active);
	KUNIT_EXPECT_EQ(test, 2UL, b.num_active_vmas);

	/*
	 * Adjacent/page offsets match, but the anonymous mapping offset is
	 * deliberately discontinuous. The previous neighbour cannot be reused.
	 */
	incompatible = anon_vma_state_test_add(test, mm, base + 3 * PAGE_SIZE,
					       page + 3, page + 19);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(incompatible));
	d = anon_vma_state_test_get_snapshot(incompatible);
	KUNIT_EXPECT_NOT_NULL(test, d.active);
	KUNIT_EXPECT_PTR_NE(test, d.active, c.active);
	KUNIT_EXPECT_TRUE(test, d.root_is_self);

	mmput(mm);
}

static void anon_vma_state_test_clone_and_fork(struct kunit *test)
{
	struct anon_vma_state_test_snapshot source;
	struct anon_vma_state_test_snapshot child_snapshot;
	struct anon_vma_state_test_snapshot clone_snapshot;
	struct vm_area_struct *source_vma;
	struct vm_area_struct *child;
	struct vm_area_struct *clone;
	struct vm_area_struct *child_clone;
	struct mm_struct *root_mm = anon_vma_state_test_mm(test);
	struct mm_struct *child_mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;

	source_vma = anon_vma_state_test_add(test, root_mm, base, page, page);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(source_vma));
	source = anon_vma_state_test_get_snapshot(source_vma);

	clone = anon_vma_state_test_clone(source_vma,
					  RUST_ANON_VMA_STATE_OP_SPLIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(clone));
	clone_snapshot = anon_vma_state_test_get_snapshot(clone);
	KUNIT_EXPECT_PTR_EQ(test, clone_snapshot.active, source.active);
	KUNIT_EXPECT_EQ(test, 1UL, clone_snapshot.chain_count);
	KUNIT_EXPECT_EQ(test, 2UL, clone_snapshot.num_active_vmas);
	KUNIT_EXPECT_FALSE(test, clone_snapshot.tree_empty);
	anon_vma_state_test_unlink(clone);
	anon_vma_state_test_free_vma(clone);

	child = anon_vma_state_test_fork(source_vma, child_mm);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(child));
	child_snapshot = anon_vma_state_test_get_snapshot(child);
	KUNIT_EXPECT_NOT_NULL(test, child_snapshot.active);
	KUNIT_EXPECT_PTR_NE(test, child_snapshot.active, source.active);
	KUNIT_EXPECT_PTR_EQ(test, child_snapshot.root, source.root);
	KUNIT_EXPECT_PTR_EQ(test, child_snapshot.parent, source.active);
	KUNIT_EXPECT_FALSE(test, child_snapshot.root_is_self);
	KUNIT_EXPECT_EQ(test, 2UL, child_snapshot.chain_count);
	KUNIT_EXPECT_EQ(test, 1UL, child_snapshot.num_active_vmas);
	KUNIT_EXPECT_FALSE(test, child_snapshot.tree_empty);

	source = anon_vma_state_test_get_snapshot(source_vma);
	KUNIT_EXPECT_EQ(test, 2UL, source.num_children);
	KUNIT_EXPECT_EQ(test, 1UL, source.num_active_vmas);
	KUNIT_EXPECT_EQ(test, 2, source.refcount);

	child_clone =
		anon_vma_state_test_clone(child, RUST_ANON_VMA_STATE_OP_SPLIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(child_clone));
	clone_snapshot = anon_vma_state_test_get_snapshot(child_clone);
	KUNIT_EXPECT_PTR_EQ(test, clone_snapshot.active, child_snapshot.active);
	KUNIT_EXPECT_EQ(test, 2UL, clone_snapshot.chain_count);
	KUNIT_EXPECT_EQ(test, 2UL, clone_snapshot.num_active_vmas);
	anon_vma_state_test_unlink(child_clone);
	anon_vma_state_test_free_vma(child_clone);

	anon_vma_state_test_unlink(child);
	anon_vma_state_test_free_vma(child);
	source = anon_vma_state_test_get_snapshot(source_vma);
	KUNIT_EXPECT_EQ(test, 1UL, source.num_children);
	KUNIT_EXPECT_EQ(test, 1UL, source.num_active_vmas);
	KUNIT_EXPECT_EQ(test, 1, source.refcount);

	mmput(child_mm);
	mmput(root_mm);
}

static int anon_vma_state_test_worker(void *data)
{
	struct anon_vma_state_test_worker_context *context = data;
	unsigned int iteration;

	for (iteration = 0; iteration < ANON_VMA_TEST_ITERATIONS; iteration++) {
		struct vm_area_struct *clone;

		clone = anon_vma_state_test_clone(context->vma,
						  RUST_ANON_VMA_STATE_OP_SPLIT);
		if (IS_ERR_OR_NULL(clone)) {
			atomic_inc(context->errors);
			break;
		}
		anon_vma_state_test_unlink(clone);
		anon_vma_state_test_free_vma(clone);
	}

	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void anon_vma_state_test_stop_workers(void *data)
{
	struct anon_vma_state_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < ANON_VMA_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void anon_vma_state_test_four_workers(struct kunit *test)
{
	struct anon_vma_state_test_worker_context *contexts;
	struct anon_vma_state_test_workers *workers;
	struct vm_area_struct *root_vma;
	struct vm_area_struct *children[ANON_VMA_TEST_WORKERS];
	struct mm_struct *child_mms[ANON_VMA_TEST_WORKERS];
	struct mm_struct *root_mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;
	unsigned long timeout;
	atomic_t done;
	atomic_t errors;
	unsigned int index;
	int ret;

	if (num_online_cpus() < ANON_VMA_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	root_vma = anon_vma_state_test_add(test, root_mm, base, page, page);
	KUNIT_ASSERT_EQ(test, 0, anon_vma_state_test_prepare(root_vma));

	for (index = 0; index < ANON_VMA_TEST_WORKERS; index++) {
		child_mms[index] = anon_vma_state_test_mm(test);
		children[index] =
			anon_vma_state_test_fork(root_vma, child_mms[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(children[index]));
	}

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	contexts = kunit_kcalloc(test, ANON_VMA_TEST_WORKERS, sizeof(*contexts),
				 GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);

	ret = kunit_add_action_or_reset(test, anon_vma_state_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	atomic_set(&done, 0);
	atomic_set(&errors, 0);
	for (index = 0; index < ANON_VMA_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].vma = children[index];
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(anon_vma_state_test_worker,
						    &contexts[index],
						    "anon-vma-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < ANON_VMA_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      ANON_VMA_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, ANON_VMA_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));

	kunit_remove_action(test, anon_vma_state_test_stop_workers, workers);
	anon_vma_state_test_stop_workers(workers);

	for (index = 0; index < ANON_VMA_TEST_WORKERS; index++) {
		anon_vma_state_test_unlink(children[index]);
		anon_vma_state_test_free_vma(children[index]);
		mmput(child_mms[index]);
	}
	mmput(root_mm);
}

#ifdef CONFIG_RUST_ANON_VMA_STATE

static void anon_vma_state_test_stage_order(struct kunit *test)
{
	struct anon_vma_state_test_snapshot child_snapshot;
	struct vm_area_struct *source;
	struct vm_area_struct *child;
	struct vm_area_struct *clone;
	struct mm_struct *root_mm = anon_vma_state_test_mm(test);
	struct mm_struct *child_mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;

	rust_anon_vma_state_test_reset();
	source = anon_vma_state_test_add(test, root_mm, base, page, page);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(source));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_CHAIN_ALLOC));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_FIND));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_ANON_ALLOC));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_PUBLISH));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_PREPARE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, RUST_ANON_VMA_STATE_STAGE_PREPARE_DONE,
			rust_anon_vma_state_test_last_stage());

	child = anon_vma_state_test_fork(source, child_mm);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(child));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_FORK_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_FORK_ANON_ALLOC));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_FORK_CHAIN_ALLOC));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_CLONE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_CLONE_PUBLISH));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_FORK_PUBLISHED));
	KUNIT_EXPECT_EQ(test, RUST_ANON_VMA_STATE_STAGE_FORK_DONE,
			rust_anon_vma_state_test_last_stage());

	clone = anon_vma_state_test_clone(child, RUST_ANON_VMA_STATE_OP_SPLIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(clone));
	KUNIT_EXPECT_EQ(test, 2U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_CLONE_ENTRY));
	KUNIT_EXPECT_EQ(test, 3U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_CLONE_PUBLISH));
	KUNIT_EXPECT_EQ(test, RUST_ANON_VMA_STATE_STAGE_CLONE_DONE,
			rust_anon_vma_state_test_last_stage());

	anon_vma_state_test_unlink(clone);
	KUNIT_EXPECT_EQ(test, 2U,
			rust_anon_vma_state_test_count(
				RUST_ANON_VMA_STATE_STAGE_UNLINK_REMOVE));
	KUNIT_EXPECT_EQ(test, RUST_ANON_VMA_STATE_STAGE_UNLINK_DONE,
			rust_anon_vma_state_test_last_stage());
	anon_vma_state_test_free_vma(clone);

	anon_vma_state_test_unlink(child);
	child_snapshot = anon_vma_state_test_get_snapshot(child);
	KUNIT_EXPECT_NULL(test, child_snapshot.active);
	KUNIT_EXPECT_EQ(test, 0UL, child_snapshot.chain_count);
	anon_vma_state_test_free_vma(child);
	mmput(child_mm);
	mmput(root_mm);
}

static void anon_vma_state_test_failure_rollback(struct kunit *test)
{
	struct anon_vma_state_test_snapshot before;
	struct anon_vma_state_test_snapshot after;
	struct anon_vma_state_test_snapshot source;
	struct vm_area_struct *first;
	struct vm_area_struct *incompatible;
	struct vm_area_struct *child;
	struct vm_area_struct *clone;
	struct mm_struct *root_mm = anon_vma_state_test_mm(test);
	struct mm_struct *child_mm = anon_vma_state_test_mm(test);
	unsigned long base = ANON_VMA_TEST_BASE;
	unsigned long page = base >> PAGE_SHIFT;

	first = anon_vma_state_test_add(test, root_mm, base, page, page);
	before = anon_vma_state_test_get_snapshot(first);
	rust_anon_vma_state_test_fail_next(
		RUST_ANON_VMA_STATE_FAIL_PREPARE_CHAIN, first);
	KUNIT_EXPECT_EQ(test, -ENOMEM, anon_vma_state_test_prepare(first));
	after = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_PTR_EQ(test, before.active, after.active);
	KUNIT_EXPECT_EQ(test, before.chain_count, after.chain_count);
	KUNIT_EXPECT_NULL(test, after.active);
	KUNIT_EXPECT_EQ(test, 0UL, after.chain_count);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(first));

	incompatible = anon_vma_state_test_add(test, root_mm, base + PAGE_SIZE,
					       page + 1, page + 17);
	rust_anon_vma_state_test_fail_next(
		RUST_ANON_VMA_STATE_FAIL_PREPARE_ANON, incompatible);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			anon_vma_state_test_prepare(incompatible));
	after = anon_vma_state_test_get_snapshot(incompatible);
	KUNIT_EXPECT_NULL(test, after.active);
	KUNIT_EXPECT_EQ(test, 0UL, after.chain_count);
	KUNIT_EXPECT_EQ(test, 0, anon_vma_state_test_prepare(incompatible));

	source = anon_vma_state_test_get_snapshot(first);
	rust_anon_vma_state_test_fail_next(RUST_ANON_VMA_STATE_FAIL_FORK_ANON,
					   first);
	KUNIT_EXPECT_TRUE(test,
			  IS_ERR(anon_vma_state_test_fork(first, child_mm)));
	after = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_EQ(test, source.num_children, after.num_children);
	KUNIT_EXPECT_EQ(test, source.num_active_vmas, after.num_active_vmas);
	KUNIT_EXPECT_EQ(test, source.refcount, after.refcount);

	rust_anon_vma_state_test_fail_next(RUST_ANON_VMA_STATE_FAIL_FORK_CHAIN,
					   first);
	KUNIT_EXPECT_TRUE(test,
			  IS_ERR(anon_vma_state_test_fork(first, child_mm)));
	after = anon_vma_state_test_get_snapshot(first);
	KUNIT_EXPECT_EQ(test, source.num_children, after.num_children);
	KUNIT_EXPECT_EQ(test, source.num_active_vmas, after.num_active_vmas);
	KUNIT_EXPECT_EQ(test, source.refcount, after.refcount);

	child = anon_vma_state_test_fork(first, child_mm);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(child));
	source = anon_vma_state_test_get_snapshot(child);
	rust_anon_vma_state_test_fail_next(
		RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_FIRST, child);
	KUNIT_EXPECT_TRUE(test, IS_ERR(anon_vma_state_test_clone(
					child, RUST_ANON_VMA_STATE_OP_SPLIT)));
	after = anon_vma_state_test_get_snapshot(child);
	KUNIT_EXPECT_EQ(test, source.chain_count, after.chain_count);
	KUNIT_EXPECT_EQ(test, source.num_active_vmas, after.num_active_vmas);
	KUNIT_EXPECT_EQ(test, source.num_children, after.num_children);

	rust_anon_vma_state_test_fail_next(
		RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_SECOND, child);
	KUNIT_EXPECT_TRUE(test, IS_ERR(anon_vma_state_test_clone(
					child, RUST_ANON_VMA_STATE_OP_SPLIT)));
	after = anon_vma_state_test_get_snapshot(child);
	KUNIT_EXPECT_EQ(test, source.chain_count, after.chain_count);
	KUNIT_EXPECT_EQ(test, source.num_active_vmas, after.num_active_vmas);
	KUNIT_EXPECT_EQ(test, source.num_children, after.num_children);

	clone = anon_vma_state_test_clone(child, RUST_ANON_VMA_STATE_OP_SPLIT);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(clone));
	after = anon_vma_state_test_get_snapshot(clone);
	KUNIT_EXPECT_EQ(test, source.chain_count, after.chain_count);
	anon_vma_state_test_unlink(clone);
	anon_vma_state_test_free_vma(clone);

	KUNIT_EXPECT_EQ(test, 6U, rust_anon_vma_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_SECOND,
			rust_anon_vma_state_test_last_failure());
	KUNIT_EXPECT_NOT_NULL(test, first->anon_vma);

	anon_vma_state_test_unlink(child);
	anon_vma_state_test_free_vma(child);
	mmput(child_mm);
	mmput(root_mm);
}

#endif /* CONFIG_RUST_ANON_VMA_STATE */

static struct kunit_case anon_vma_state_test_cases[] = {
	KUNIT_CASE(anon_vma_state_test_public_lifecycle),
	KUNIT_CASE(anon_vma_state_test_find_and_reuse),
	KUNIT_CASE(anon_vma_state_test_clone_and_fork),
	KUNIT_CASE(anon_vma_state_test_four_workers),
#ifdef CONFIG_RUST_ANON_VMA_STATE
	KUNIT_CASE(anon_vma_state_test_stage_order),
	KUNIT_CASE(anon_vma_state_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite anon_vma_state_test_suite = {
	.name = "anon-vma-state",
	.test_cases = anon_vma_state_test_cases,
};

kunit_test_suite(anon_vma_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native anonymous-VMA lifecycle state");
MODULE_LICENSE("GPL");
