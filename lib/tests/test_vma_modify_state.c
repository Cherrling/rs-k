// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/pagemap.h>
#include <linux/sched/mm.h>
#include <linux/vma-modify-state-rust.h>

#include "../../mm/vma.h"

#define VMA_MODIFY_TEST_WORKERS 4
#define VMA_MODIFY_TEST_ITERATIONS 32
#define VMA_MODIFY_TEST_TIMEOUT (10 * HZ)

struct vma_modify_test_worker_context {
	struct mm_struct *mm;
	unsigned long base;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct vma_modify_test_workers {
	struct task_struct *tasks[VMA_MODIFY_TEST_WORKERS];
};

static void vma_modify_test_reset(void)
{
	rust_vma_modify_state_test_reset();
}

static unsigned int vma_modify_test_count(unsigned int stage)
{
	return rust_vma_modify_state_test_count(stage);
}

static void vma_modify_test_fail(unsigned int stage)
{
	rust_vma_modify_state_test_fail_next(stage);
}

static unsigned int vma_modify_test_map_count(struct mm_struct *mm)
{
	unsigned int count;

	mmap_read_lock(mm);
	count = mm->map_count;
	mmap_read_unlock(mm);

	return count;
}

static unsigned long vma_modify_test_reserve(unsigned long len)
{
	unsigned long addr;

	addr = vm_mmap(NULL, 0, len, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	if (IS_ERR_VALUE(addr))
		return addr;
	if (vm_munmap(addr, len))
		return -ENOMEM;

	return addr;
}

static unsigned long vma_modify_test_map(unsigned long addr, unsigned long len)
{
	return vm_mmap(NULL, addr, len, PROT_READ | PROT_WRITE,
		       MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS, 0);
}

static bool vma_modify_test_range(struct mm_struct *mm, unsigned long start,
				  unsigned long end)
{
	struct vm_area_struct *vma;
	bool matches;

	mmap_read_lock(mm);
	vma = find_vma(mm, start);
	matches = vma && vma->vm_start == start && vma->vm_end == end;
	mmap_read_unlock(mm);

	return matches;
}

static bool vma_modify_test_empty_gap(struct mm_struct *mm, unsigned long addr)
{
	struct vm_area_struct *vma;
	bool empty;

	mmap_read_lock(mm);
	vma = find_vma(mm, addr);
	empty = !vma || vma->vm_start > addr;
	mmap_read_unlock(mm);

	return empty;
}

/*
 * Change the middle page of one three-page VMA. This splits on entry and
 * merges all three pages again on exit through the direct vma_modify() entry.
 */
static int vma_modify_test_toggle(struct mm_struct *mm, unsigned long base,
				  bool writable)
{
	struct vm_area_struct *vma;
	struct vm_area_struct *prev;
	struct vm_area_struct *ret;
	vma_flags_t new_flags;

	VMA_ITERATOR(vmi, mm, base + PAGE_SIZE);

	mmap_write_lock(mm);
	vma = find_vma_prev(mm, base + PAGE_SIZE, &prev);
	if (!vma || vma->vm_start > base + PAGE_SIZE ||
	    vma->vm_end < base + 2 * PAGE_SIZE) {
		mmap_write_unlock(mm);
		return -EINVAL;
	}

	new_flags = vma->flags;
	if (writable)
		vma_flags_set(&new_flags, VMA_WRITE_BIT);
	else
		vma_flags_clear(&new_flags, VMA_WRITE_BIT);

	ret = vma_modify_flags(&vmi, prev, vma, base + PAGE_SIZE,
			       base + 2 * PAGE_SIZE, &new_flags);
	if (IS_ERR(ret)) {
		mmap_write_unlock(mm);
		return PTR_ERR(ret);
	}

	vma_start_write(ret);
	ret->flags = new_flags;
	mmap_write_unlock(mm);

	return 0;
}

static void vma_modify_test_split_and_shrink(struct kunit *test)
{
	struct vm_area_struct *vma;
	struct vm_area_struct *tail;
	unsigned long base;
	unsigned int before;
	unsigned int count;
	bool empty;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = vma_modify_test_reserve(4 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, base, vma_modify_test_map(base, 4 * PAGE_SIZE));
	before = vma_modify_test_map_count(current->mm);
	vma_modify_test_reset();

	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, base + 2 * PAGE_SIZE);
	KUNIT_EXPECT_NOT_NULL(test, vma);
	if (!vma) {
		mmap_write_unlock(current->mm);
		return;
	}
	KUNIT_EXPECT_EQ(test, base, vma->vm_start);
	KUNIT_EXPECT_EQ(test, base + 4 * PAGE_SIZE, vma->vm_end);

	{
		VMA_ITERATOR(vmi, current->mm, vma->vm_start);

		vma_modify_test_fail(RUST_VMA_MODIFY_STATE_TEST_SPLIT);
		ret = split_vma(&vmi, vma, base + PAGE_SIZE, 0);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(test, base, vma->vm_start);
		KUNIT_EXPECT_EQ(test, base + 4 * PAGE_SIZE, vma->vm_end);
		KUNIT_EXPECT_EQ(test, before, current->mm->map_count);

		ret = split_vma(&vmi, vma, base + PAGE_SIZE, 0);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}

	tail = find_vma(current->mm, base + 2 * PAGE_SIZE);
	KUNIT_EXPECT_NOT_NULL(test, tail);
	if (!tail) {
		mmap_write_unlock(current->mm);
		return;
	}
	KUNIT_EXPECT_EQ(test, base + PAGE_SIZE, tail->vm_start);
	KUNIT_EXPECT_EQ(test, base + 4 * PAGE_SIZE, tail->vm_end);

	{
		VMA_ITERATOR(vmi, current->mm, tail->vm_start);

		ret = __split_vma(&vmi, tail, base + 3 * PAGE_SIZE, 0);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}

	KUNIT_EXPECT_EQ(test, before + 2, current->mm->map_count);
	vma = find_vma(current->mm, base + PAGE_SIZE);
	KUNIT_EXPECT_NOT_NULL(test, vma);
	if (!vma) {
		mmap_write_unlock(current->mm);
		return;
	}
	KUNIT_EXPECT_EQ(test, base + PAGE_SIZE, vma->vm_start);
	KUNIT_EXPECT_EQ(test, base + 3 * PAGE_SIZE, vma->vm_end);

	vma_modify_test_fail(RUST_VMA_MODIFY_STATE_TEST_SHRINK);
	{
		VMA_ITERATOR(vmi, current->mm, vma->vm_start);

		ret = vma_shrink(&vmi, vma, base + 2 * PAGE_SIZE);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(test, base + PAGE_SIZE, vma->vm_start);
		KUNIT_EXPECT_EQ(test, base + 3 * PAGE_SIZE, vma->vm_end);

		ret = vma_shrink(&vmi, vma, base + 2 * PAGE_SIZE);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}

	KUNIT_EXPECT_EQ(test, base + PAGE_SIZE, vma->vm_start);
	KUNIT_EXPECT_EQ(test, base + 2 * PAGE_SIZE, vma->vm_end);
	KUNIT_EXPECT_EQ(test, before + 2, current->mm->map_count);
	mmap_write_unlock(current->mm);

	empty = vma_modify_test_empty_gap(current->mm, base + 2 * PAGE_SIZE);
	KUNIT_EXPECT_TRUE(test, empty);
	KUNIT_EXPECT_EQ(test, 2, rust_vma_modify_state_test_failures());
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_SPLIT);
	KUNIT_EXPECT_EQ(test, 3, count);
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_SHRINK);
	KUNIT_EXPECT_EQ(test, 2, count);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 4 * PAGE_SIZE));
}

static void vma_modify_test_modify_expand_commit(struct kunit *test)
{
	unsigned long base;
	unsigned int before;
	unsigned int count;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = vma_modify_test_reserve(3 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, base, vma_modify_test_map(base, 3 * PAGE_SIZE));
	before = vma_modify_test_map_count(current->mm);
	vma_modify_test_reset();

	vma_modify_test_fail(RUST_VMA_MODIFY_STATE_TEST_MODIFY);
	ret = vma_modify_test_toggle(current->mm, base, false);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, before, vma_modify_test_map_count(current->mm));
	KUNIT_EXPECT_TRUE(test, vma_modify_test_range(current->mm, base,
						      base + 3 * PAGE_SIZE));

	ret = vma_modify_test_toggle(current->mm, base, false);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, before + 2,
			vma_modify_test_map_count(current->mm));
	KUNIT_EXPECT_TRUE(test,
			  vma_modify_test_range(current->mm, base + PAGE_SIZE,
						base + 2 * PAGE_SIZE));

	ret = vma_modify_test_toggle(current->mm, base, true);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, before, vma_modify_test_map_count(current->mm));
	KUNIT_EXPECT_TRUE(test, vma_modify_test_range(current->mm, base,
						      base + 3 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 1, rust_vma_modify_state_test_failures());
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_MODIFY);
	KUNIT_EXPECT_EQ(test, 3, count);
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_SPLIT);
	KUNIT_EXPECT_EQ(test, 2, count);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 3 * PAGE_SIZE));

	base = vma_modify_test_reserve(2 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	vma_modify_test_reset();
	KUNIT_ASSERT_EQ(test, base, vma_modify_test_map(base, PAGE_SIZE));
	KUNIT_ASSERT_EQ(test, base + PAGE_SIZE,
			vma_modify_test_map(base + PAGE_SIZE, PAGE_SIZE));
	KUNIT_EXPECT_TRUE(test, vma_modify_test_range(current->mm, base,
						      base + 2 * PAGE_SIZE));
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_EXPAND);
	KUNIT_EXPECT_GT(test, count, 0);
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_COMMIT);
	KUNIT_EXPECT_GT(test, count, 0);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 2 * PAGE_SIZE));
}

static void vma_modify_test_copy_rollback(struct kunit *test)
{
	struct vm_area_struct *vma;
	struct vm_area_struct *found;
	struct vm_area_struct *new_vma;
	unsigned long source;
	unsigned long destination;
	unsigned long pgoff;
	unsigned long anon_pgoff;
	unsigned int before;
	unsigned int count;
	bool need_rmap_locks = false;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	source = vma_modify_test_reserve(2 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(source));
	destination = source + PAGE_SIZE;
	KUNIT_ASSERT_EQ(test, source, vma_modify_test_map(source, PAGE_SIZE));
	before = vma_modify_test_map_count(current->mm);
	vma_modify_test_reset();

	mmap_write_lock(current->mm);
	vma = find_vma(current->mm, source);
	KUNIT_EXPECT_NOT_NULL(test, vma);
	if (!vma) {
		mmap_write_unlock(current->mm);
		return;
	}
	pgoff = linear_page_index(vma, source);
	anon_pgoff = __linear_anon_page_index(vma, source);

	vma_modify_test_fail(RUST_VMA_MODIFY_STATE_TEST_COPY);
	new_vma = copy_vma(&vma, destination, PAGE_SIZE, pgoff, anon_pgoff,
			   &need_rmap_locks, true);
	KUNIT_EXPECT_NULL(test, new_vma);
	KUNIT_EXPECT_EQ(test, before, current->mm->map_count);
	found = find_vma(current->mm, destination);
	KUNIT_EXPECT_TRUE(test, !found || found->vm_start > destination);

	vma_modify_test_fail(RUST_VMA_MODIFY_STATE_TEST_COPY_LINK);
	new_vma = copy_vma(&vma, destination, PAGE_SIZE, pgoff, anon_pgoff,
			   &need_rmap_locks, true);
	KUNIT_EXPECT_NULL(test, new_vma);
	KUNIT_EXPECT_EQ(test, before, current->mm->map_count);
	found = find_vma(current->mm, destination);
	KUNIT_EXPECT_TRUE(test, !found || found->vm_start > destination);
	vma = find_vma(current->mm, source);
	KUNIT_EXPECT_NOT_NULL(test, vma);
	if (vma) {
		KUNIT_EXPECT_EQ(test, source, vma->vm_start);
		KUNIT_EXPECT_EQ(test, source + PAGE_SIZE, vma->vm_end);
	}

	new_vma = copy_vma(&vma, destination, PAGE_SIZE, pgoff, anon_pgoff,
			   &need_rmap_locks, true);
	KUNIT_EXPECT_NOT_NULL(test, new_vma);
	mmap_write_unlock(current->mm);

	KUNIT_EXPECT_EQ(test, before + 1,
			vma_modify_test_map_count(current->mm));
	KUNIT_EXPECT_TRUE(test, vma_modify_test_range(current->mm, destination,
						      destination + PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 2, rust_vma_modify_state_test_failures());
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_COPY);
	KUNIT_EXPECT_EQ(test, 3, count);
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_COPY_LINK);
	KUNIT_EXPECT_EQ(test, 2, count);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(source, 2 * PAGE_SIZE));
}

static int vma_modify_test_worker(void *data)
{
	struct vma_modify_test_worker_context *context = data;
	unsigned int iteration;
	int ret;

	kthread_use_mm(context->mm);

	for (iteration = 0; iteration < VMA_MODIFY_TEST_ITERATIONS;
	     iteration++) {
		ret = vma_modify_test_toggle(context->mm, context->base, false);
		if (ret)
			goto failed;
		ret = vma_modify_test_toggle(context->mm, context->base, true);
		if (ret)
			goto failed;
	}

	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();

	kthread_unuse_mm(context->mm);
	return 0;

failed:
	atomic_inc(context->errors);
	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();

	kthread_unuse_mm(context->mm);
	return 0;
}

static void vma_modify_test_stop_workers(void *data)
{
	struct vma_modify_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < VMA_MODIFY_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void vma_modify_test_concurrent(struct kunit *test)
{
	struct vma_modify_test_worker_context *contexts;
	struct vma_modify_test_workers *workers;
	unsigned long base;
	unsigned long timeout;
	unsigned int before;
	unsigned int count;
	unsigned int expected;
	unsigned int index;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < VMA_MODIFY_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = vma_modify_test_reserve(4 * 4 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));

	for (index = 0; index < VMA_MODIFY_TEST_WORKERS; index++) {
		unsigned long addr = base + index * 4 * PAGE_SIZE;

		KUNIT_ASSERT_EQ(test, addr,
				vma_modify_test_map(addr, 3 * PAGE_SIZE));
	}
	before = vma_modify_test_map_count(current->mm);
	vma_modify_test_reset();

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	if (!workers)
		return;
	contexts = kunit_kcalloc(test, VMA_MODIFY_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	if (!contexts)
		return;

	ret = kunit_add_action_or_reset(test, vma_modify_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return;

	atomic_set(&done, 0);
	atomic_set(&errors, 0);

	for (index = 0; index < VMA_MODIFY_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = current->mm;
		contexts[index].base = base + index * 4 * PAGE_SIZE;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(vma_modify_test_worker,
						    &contexts[index],
						    "vma-modify-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < VMA_MODIFY_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      VMA_MODIFY_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, VMA_MODIFY_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, before, vma_modify_test_map_count(current->mm));
	expected = VMA_MODIFY_TEST_WORKERS * VMA_MODIFY_TEST_ITERATIONS * 2;
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_MODIFY);
	KUNIT_EXPECT_EQ(test, expected, count);
	count = vma_modify_test_count(RUST_VMA_MODIFY_STATE_TEST_SPLIT);
	KUNIT_EXPECT_EQ(test, expected, count);

	kunit_remove_action(test, vma_modify_test_stop_workers, workers);
	vma_modify_test_stop_workers(workers);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 4 * 4 * PAGE_SIZE));
}

static struct kunit_case vma_modify_state_test_cases[] = {
	KUNIT_CASE(vma_modify_test_split_and_shrink),
	KUNIT_CASE(vma_modify_test_modify_expand_commit),
	KUNIT_CASE(vma_modify_test_copy_rollback),
	KUNIT_CASE(vma_modify_test_concurrent),
	{}
};

static struct kunit_suite vma_modify_state_test_suite = {
	.name = "vma-modify-state",
	.test_cases = vma_modify_state_test_cases,
};

kunit_test_suite(vma_modify_state_test_suite);
