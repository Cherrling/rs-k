// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mprotect-entry-state-rust.h>
#include <linux/sched/mm.h>
#include <linux/uaccess.h>

#include <asm/tlb.h>

#define MPROTECT_TEST_WORKERS 4
#define MPROTECT_TEST_ITERATIONS 16
#define MPROTECT_TEST_TIMEOUT (10 * HZ)

struct mprotect_test_worker_context {
	struct mm_struct *mm;
	unsigned long addr;
	unsigned long value;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct mprotect_test_workers {
	struct task_struct *tasks[MPROTECT_TEST_WORKERS];
};

static void mprotect_test_reset(void)
{
	rust_mprotect_entry_state_test_reset();
}

static unsigned int mprotect_test_count(unsigned int stage)
{
	return rust_mprotect_entry_state_test_count(stage);
}

static unsigned int mprotect_test_do_count(void)
{
	return mprotect_test_count(RUST_MPROTECT_ENTRY_STATE_TEST_DO);
}

static unsigned int mprotect_test_fixup_count(void)
{
	return mprotect_test_count(RUST_MPROTECT_ENTRY_STATE_TEST_FIXUP);
}

static void mprotect_test_fail(unsigned int stage)
{
	rust_mprotect_entry_state_test_fail_next(stage);
}

static int mprotect_test_do(unsigned long start, size_t len, unsigned long prot,
			    int pkey)
{
	return do_mprotect_pkey(start, len, prot, pkey);
}

static unsigned long mprotect_test_map(size_t len, unsigned long prot)
{
	return vm_mmap(NULL, 0, len, prot, MAP_PRIVATE | MAP_ANONYMOUS, 0);
}

static unsigned long mprotect_test_map_count(struct mm_struct *mm)
{
	unsigned long count;

	mmap_read_lock(mm);
	count = mm->map_count;
	mmap_read_unlock(mm);

	return count;
}

static int mprotect_test_check_range(struct mm_struct *mm, unsigned long start,
				     size_t len, bool readable, bool writable)
{
	struct vm_area_struct *vma;
	bool matches;

	mmap_read_lock(mm);
	vma = find_vma(mm, start);
	matches = vma && vma->vm_start == start && vma->vm_end == start + len &&
		  vma_test(vma, VMA_READ_BIT) == readable &&
		  vma_test(vma, VMA_WRITE_BIT) == writable;
	mmap_read_unlock(mm);

	return matches ? 0 : -EINVAL;
}

static int mprotect_test_fixup(unsigned long start, size_t len, bool writable,
			       bool use_sentinel, bool *pprev_expected)
{
	struct vm_area_struct *vma;
	struct vm_area_struct *prev;
	struct vm_area_struct *sentinel;
	struct mm_struct *mm = current->mm;
	struct vma_iterator vmi;
	struct mmu_gather tlb;
	vma_flags_t new_vma_flags;
	vm_flags_t newflags;
	int ret;

	mmap_write_lock(mm);
	vma_iter_init(&vmi, mm, start);
	vma = vma_find(&vmi, start + len);
	if (!vma || vma->vm_start > start || vma->vm_end < start + len) {
		mmap_write_unlock(mm);
		return -ENOENT;
	}

	prev = vma_prev(&vmi);
	if (start > vma->vm_start)
		prev = vma;

	new_vma_flags = vma->flags;
	if (writable)
		vma_flags_set(&new_vma_flags, VMA_WRITE_BIT);
	else
		vma_flags_clear(&new_vma_flags, VMA_WRITE_BIT);
	newflags = vma_flags_to_legacy(new_vma_flags);

	sentinel = (struct vm_area_struct *)PAGE_SIZE;
	if (use_sentinel)
		prev = sentinel;

	tlb_gather_mmu(&tlb, mm);
	ret = mprotect_fixup(&vmi, &tlb, vma, &prev, start, start + len,
			     newflags);
	tlb_finish_mmu(&tlb);

	if (use_sentinel) {
		*pprev_expected = prev == sentinel;
	} else {
		*pprev_expected = !ret && prev && prev->vm_start == start &&
				  prev->vm_end == start + len &&
				  vma_test(prev, VMA_WRITE_BIT) == writable;
	}

	mmap_write_unlock(mm);
	return ret;
}

static void mprotect_test_invalid_requests(struct kunit *test)
{
	unsigned long base;
	unsigned long overflow_start;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(PAGE_SIZE, PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	mprotect_test_reset();

	ret = mprotect_test_do(base + 1, PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	ret = mprotect_test_do(base, PAGE_SIZE,
			       PROT_READ | PROT_GROWSDOWN | PROT_GROWSUP, -1);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	ret = mprotect_test_do(base, 0, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);

	overflow_start = 0UL - 2 * PAGE_SIZE;
	ret = mprotect_test_do(overflow_start, 3 * PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);

	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ | BIT_ULL(62), -1);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ | PROT_GROWSDOWN, -1);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	KUNIT_EXPECT_EQ(test, 6, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 0, mprotect_test_fixup_count());
	KUNIT_EXPECT_EQ(test, 0, rust_mprotect_entry_state_test_failures());
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, true));
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, PAGE_SIZE));
}

static void mprotect_test_in_place_transition(struct kunit *test)
{
	unsigned long base;
	unsigned long before;
	unsigned long value = 0x11223344;
	unsigned long expected;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(PAGE_SIZE, PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)base, &value,
				     sizeof(value)));
	before = mprotect_test_map_count(current->mm);
	mprotect_test_reset();

	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, false));
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));
	KUNIT_EXPECT_NE(test, 0,
			copy_to_user((void __user *)base, &value,
				     sizeof(value)));
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&expected, (void __user *)base,
				       sizeof(expected)));
	KUNIT_EXPECT_EQ(test, value, expected);

	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ | PROT_WRITE, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, true));
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)base, &value,
				     sizeof(value)));
	KUNIT_EXPECT_EQ(test, 2, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 0, rust_mprotect_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, PAGE_SIZE));
}

static void mprotect_test_middle_range_transition(struct kunit *test)
{
	unsigned long base;
	unsigned long before;
	unsigned long value;
	unsigned long middle;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(3 * PAGE_SIZE, PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	middle = base + PAGE_SIZE;

	for (value = 0; value < 3; value++) {
		unsigned long word = value + 1;

		ret = copy_to_user((void __user *)(base + value * PAGE_SIZE),
				   &word, sizeof(word));
		KUNIT_ASSERT_EQ(test, 0, ret);
	}

	before = mprotect_test_map_count(current->mm);
	mprotect_test_reset();
	ret = mprotect_test_do(middle, PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, true));
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, middle,
						  PAGE_SIZE, true, false));
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm,
						  middle + PAGE_SIZE, PAGE_SIZE,
						  true, true));
	KUNIT_EXPECT_GT(test, mprotect_test_map_count(current->mm), before);
	KUNIT_EXPECT_NE(test, 0,
			copy_to_user((void __user *)middle, &value,
				     sizeof(value)));

	ret = mprotect_test_do(middle, PAGE_SIZE, PROT_READ | PROT_WRITE, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base,
						  3 * PAGE_SIZE, true, true));
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)middle, &value,
				     sizeof(value)));
	KUNIT_EXPECT_EQ(test, 2, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 0, rust_mprotect_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 3 * PAGE_SIZE));
}

static void mprotect_test_direct_fixup(struct kunit *test)
{
	unsigned long base;
	bool pprev_expected = false;
	unsigned long value = 0x55667788;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(PAGE_SIZE, PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)base, &value,
				     sizeof(value)));
	mprotect_test_reset();

	ret = mprotect_test_fixup(base, PAGE_SIZE, false, false,
				  &pprev_expected);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, pprev_expected);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, false));
	KUNIT_EXPECT_NE(test, 0,
			copy_to_user((void __user *)base, &value,
				     sizeof(value)));
	KUNIT_EXPECT_EQ(test, 1, mprotect_test_fixup_count());
	KUNIT_EXPECT_EQ(test, 0, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 0, rust_mprotect_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, PAGE_SIZE));
}

static void mprotect_test_failure_injection(struct kunit *test)
{
	unsigned long base;
	unsigned long before;
	bool pprev_expected = false;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(PAGE_SIZE, PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	before = mprotect_test_map_count(current->mm);
	mprotect_test_reset();

	mprotect_test_fail(RUST_MPROTECT_ENTRY_STATE_TEST_FIXUP);
	ret = mprotect_test_fixup(base, PAGE_SIZE, false, true,
				  &pprev_expected);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_TRUE(test, pprev_expected);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, true));
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));

	mprotect_test_fail(RUST_MPROTECT_ENTRY_STATE_TEST_DO);
	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, true));
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));
	KUNIT_EXPECT_EQ(test, 2, rust_mprotect_entry_state_test_failures());
	KUNIT_EXPECT_EQ(test, 1, mprotect_test_fixup_count());
	KUNIT_EXPECT_EQ(test, 1, mprotect_test_do_count());

	ret = mprotect_test_do(base, PAGE_SIZE, PROT_READ, -1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0,
			mprotect_test_check_range(current->mm, base, PAGE_SIZE,
						  true, false));
	KUNIT_EXPECT_EQ(test, 2, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 2, rust_mprotect_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, PAGE_SIZE));
}

static int mprotect_test_worker(void *data)
{
	struct mprotect_test_worker_context *context = data;
	unsigned long expected;
	unsigned long prot;
	unsigned int iteration;
	int ret;

	kthread_use_mm(context->mm);
	for (iteration = 0; iteration < MPROTECT_TEST_ITERATIONS; iteration++) {
		prot = (iteration & 1) ? PROT_READ | PROT_WRITE : PROT_READ;
		ret = mprotect_test_do(context->addr, PAGE_SIZE, prot, -1);
		if (ret)
			goto failed;

		if (prot == PROT_READ) {
			if (!copy_to_user((void __user *)context->addr,
					  &context->value,
					  sizeof(context->value)))
				goto failed;
		} else if (copy_to_user((void __user *)context->addr,
					&context->value,
					sizeof(context->value))) {
			goto failed;
		}

		if (copy_from_user(&expected, (void __user *)context->addr,
				   sizeof(expected)) ||
		    expected != context->value)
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

static void mprotect_test_stop_workers(void *data)
{
	struct mprotect_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < MPROTECT_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void mprotect_test_concurrent_transitions(struct kunit *test)
{
	struct mprotect_test_worker_context *contexts;
	struct mprotect_test_workers *workers;
	unsigned int expected =
		MPROTECT_TEST_WORKERS * MPROTECT_TEST_ITERATIONS;
	unsigned long before;
	unsigned long base;
	unsigned long timeout;
	unsigned int index;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < MPROTECT_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mprotect_test_map(MPROTECT_TEST_WORKERS * PAGE_SIZE,
				 PROT_READ | PROT_WRITE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	for (index = 0; index < MPROTECT_TEST_WORKERS; index++) {
		unsigned long value = 0x1000 + index;

		ret = copy_to_user((void __user *)(base + index * PAGE_SIZE),
				   &value, sizeof(value));
		KUNIT_ASSERT_EQ(test, 0, ret);
	}
	before = mprotect_test_map_count(current->mm);
	mprotect_test_reset();

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	contexts = kunit_kcalloc(test, MPROTECT_TEST_WORKERS, sizeof(*contexts),
				 GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);

	ret = kunit_add_action_or_reset(test, mprotect_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	atomic_set(&done, 0);
	atomic_set(&errors, 0);
	for (index = 0; index < MPROTECT_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = current->mm;
		contexts[index].addr = base + index * PAGE_SIZE;
		contexts[index].value = 0x1000 + index;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(mprotect_test_worker,
						    &contexts[index],
						    "mprotect-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < MPROTECT_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      MPROTECT_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, MPROTECT_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	ret = mprotect_test_check_range(current->mm, base,
					MPROTECT_TEST_WORKERS * PAGE_SIZE, true,
					true);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, before, mprotect_test_map_count(current->mm));
	KUNIT_EXPECT_EQ(test, expected, mprotect_test_do_count());
	KUNIT_EXPECT_EQ(test, 0, mprotect_test_fixup_count());
	KUNIT_EXPECT_EQ(test, 0, rust_mprotect_entry_state_test_failures());

	kunit_remove_action(test, mprotect_test_stop_workers, workers);
	mprotect_test_stop_workers(workers);
	KUNIT_ASSERT_EQ(test, 0,
			vm_munmap(base, MPROTECT_TEST_WORKERS * PAGE_SIZE));
}

static struct kunit_case mprotect_entry_state_test_cases[] = {
	KUNIT_CASE(mprotect_test_invalid_requests),
	KUNIT_CASE(mprotect_test_in_place_transition),
	KUNIT_CASE(mprotect_test_middle_range_transition),
	KUNIT_CASE(mprotect_test_direct_fixup),
	KUNIT_CASE(mprotect_test_failure_injection),
	KUNIT_CASE(mprotect_test_concurrent_transitions),
	{}
};

static struct kunit_suite mprotect_entry_state_test_suite = {
	.name = "mprotect-entry-state",
	.test_cases = mprotect_entry_state_test_cases,
};

kunit_test_suite(mprotect_entry_state_test_suite);
