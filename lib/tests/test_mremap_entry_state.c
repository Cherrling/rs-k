// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <asm/ptrace.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mremap-entry-state-rust.h>
#include <linux/sched/mm.h>
#include <linux/uaccess.h>

#define MREMAP_TEST_WORKERS 4
#define MREMAP_TEST_ITERATIONS 16
#define MREMAP_TEST_TIMEOUT (10 * HZ)

struct mremap_test_worker_context {
	struct mm_struct *mm;
	unsigned long source;
	unsigned long destination;
	unsigned long value;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct mremap_test_workers {
	struct task_struct *tasks[MREMAP_TEST_WORKERS];
};

static void mremap_test_reset(void)
{
	rust_mremap_entry_state_test_reset();
}

static unsigned int mremap_test_count(unsigned int stage)
{
	return rust_mremap_entry_state_test_count(stage);
}

static void mremap_test_fail(unsigned int stage)
{
	rust_mremap_entry_state_test_fail_next(stage);
}

static long mremap_test_call(unsigned long addr, unsigned long old_len,
			     unsigned long new_len, unsigned long flags,
			     unsigned long new_addr)
{
	struct pt_regs regs = {};

	regs.di = addr;
	regs.si = old_len;
	regs.dx = new_len;
	regs.r10 = flags;
	regs.r8 = new_addr;

	return __x64_sys_mremap(&regs);
}

static unsigned long mremap_test_reserve(unsigned long len)
{
	unsigned long addr;

	addr = vm_mmap(NULL, 0, len, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, 0);
	if (IS_ERR_VALUE(addr))
		return addr;
	if (vm_munmap(addr, len))
		return -ENOMEM;

	return addr;
}

static unsigned long mremap_test_reserve_aligned(unsigned long len,
						 unsigned long align)
{
	unsigned long raw;
	unsigned long span = len + align;
	unsigned long aligned;
	unsigned int attempt;

	for (attempt = 0; attempt < 4; attempt++) {
		raw = vm_mmap(NULL, 0, span, PROT_NONE,
			      MAP_PRIVATE | MAP_ANONYMOUS, 0);
		if (IS_ERR_VALUE(raw))
			return raw;

		aligned = ALIGN(raw, align);
		if (aligned >= raw && aligned + len <= raw + span) {
			if (vm_munmap(raw, span))
				return -ENOMEM;
			return aligned;
		}
		if (vm_munmap(raw, span))
			return -ENOMEM;
	}

	return -ENOMEM;
}

static unsigned long mremap_test_map(unsigned long addr, unsigned long len,
				     unsigned long prot, unsigned long flags)
{
	return vm_mmap(NULL, addr, len, prot, MAP_FIXED | flags, 0);
}

static bool mremap_test_range(struct mm_struct *mm, unsigned long addr,
			      unsigned long len)
{
	struct vm_area_struct *vma;
	bool matches;

	mmap_read_lock(mm);
	vma = find_vma(mm, addr);
	matches = vma && vma->vm_start == addr && vma->vm_end == addr + len;
	mmap_read_unlock(mm);

	return matches;
}

static bool mremap_test_absent(struct mm_struct *mm, unsigned long addr,
			       unsigned long len)
{
	struct vm_area_struct *vma;

	mmap_read_lock(mm);
	vma = find_vma_intersection(mm, addr, addr + len);
	mmap_read_unlock(mm);

	return !vma;
}

static int mremap_test_write(unsigned long addr, unsigned long value)
{
	return copy_to_user((void __user *)addr, &value, sizeof(value));
}

static int mremap_test_read(unsigned long addr, unsigned long expected)
{
	unsigned long value;

	if (copy_from_user(&value, (void __user *)addr, sizeof(value)))
		return -EFAULT;
	return value == expected ? 0 : -EINVAL;
}

static void mremap_test_invalid_requests(struct kunit *test)
{
	unsigned long base;
	long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mremap_test_reserve(PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, base,
			mremap_test_map(base, PAGE_SIZE, PROT_READ | PROT_WRITE,
					MAP_PRIVATE | MAP_ANONYMOUS));
	mremap_test_reset();

	ret = mremap_test_call(base + 1, PAGE_SIZE, PAGE_SIZE, 0, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, base, PAGE_SIZE));

	ret = mremap_test_call(base, PAGE_SIZE, PAGE_SIZE, ~0UL, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	ret = mremap_test_call(base, PAGE_SIZE, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	ret = mremap_test_call(base, PAGE_SIZE, PAGE_SIZE, MREMAP_FIXED, 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	KUNIT_EXPECT_EQ(test, 4,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 0, rust_mremap_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, PAGE_SIZE));
}

static void mremap_test_resize(struct kunit *test)
{
	unsigned long base;
	long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mremap_test_reserve(4 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	KUNIT_ASSERT_EQ(test, base,
			mremap_test_map(base, 3 * PAGE_SIZE,
					PROT_READ | PROT_WRITE,
					MAP_PRIVATE | MAP_ANONYMOUS));
	mremap_test_reset();

	ret = mremap_test_call(base, 3 * PAGE_SIZE, 2 * PAGE_SIZE, 0, 0);
	KUNIT_EXPECT_EQ(test, base, ret);
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, base, 2 * PAGE_SIZE));

	ret = mremap_test_call(base, 2 * PAGE_SIZE, 2 * PAGE_SIZE, 0, 0);
	KUNIT_EXPECT_EQ(test, base, ret);

	ret = mremap_test_call(base, 2 * PAGE_SIZE, 3 * PAGE_SIZE,
			       MREMAP_MAYMOVE, 0);
	KUNIT_EXPECT_EQ(test, base, ret);
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, base, 3 * PAGE_SIZE));

	KUNIT_EXPECT_EQ(test, 3,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 3,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 0, rust_mremap_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 3 * PAGE_SIZE));
}

static void mremap_test_fixed_pmd_move(struct kunit *test)
{
	const unsigned long len = 2 * PMD_SIZE;
	const unsigned long first = 0x1122334455667788UL;
	const unsigned long second = 0x8877665544332211UL;
	unsigned long destination;
	unsigned long source;
	unsigned int count;
	long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	source = mremap_test_reserve_aligned(len, PMD_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(source));
	KUNIT_ASSERT_EQ(test, source,
			mremap_test_map(source, len, PROT_READ | PROT_WRITE,
					MAP_PRIVATE | MAP_ANONYMOUS));
	destination = mremap_test_reserve_aligned(len, PMD_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(destination));
	KUNIT_ASSERT_EQ(test, 0, mremap_test_write(source, first));
	KUNIT_ASSERT_EQ(test, 0, mremap_test_write(source + PMD_SIZE, second));

	mremap_test_reset();
	ret = mremap_test_call(source, len, len, MREMAP_MAYMOVE | MREMAP_FIXED,
			       destination);
	KUNIT_EXPECT_EQ(test, destination, ret);
	KUNIT_EXPECT_TRUE(test, mremap_test_absent(current->mm, source, len));
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, destination, len));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(destination, first));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_read(destination + PMD_SIZE, second));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_REMAP_MOVE));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_TO));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES));
	count = mremap_test_count(MREMAP_TEST_STAGE_MOVE_PGT_ENTRY);
	KUNIT_EXPECT_TRUE(test, count >= 2);

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_MOVE_PGT_ENTRY);
	ret = mremap_test_call(destination, len, len,
			       MREMAP_MAYMOVE | MREMAP_FIXED, source);
	KUNIT_EXPECT_EQ(test, source, ret);
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_absent(current->mm, destination, len));
	KUNIT_EXPECT_TRUE(test, mremap_test_range(current->mm, source, len));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(source, first));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(source + PMD_SIZE, second));
	count = mremap_test_count(MREMAP_TEST_STAGE_MOVE_PGT_ENTRY);
	KUNIT_EXPECT_TRUE(test, count >= 2);
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(source, len));
}

static void mremap_test_entry_failures(struct kunit *test)
{
	unsigned long base;
	unsigned long source;
	unsigned long free;
	long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mremap_test_reserve(4 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	source = base;
	KUNIT_ASSERT_EQ(test, source,
			mremap_test_map(source, PAGE_SIZE,
					PROT_READ | PROT_WRITE,
					MAP_PRIVATE | MAP_ANONYMOUS));
	KUNIT_ASSERT_EQ(test, source + PAGE_SIZE,
			mremap_test_map(source + PAGE_SIZE, PAGE_SIZE,
					PROT_READ | PROT_WRITE,
					MAP_SHARED | MAP_ANONYMOUS));
	free = mremap_test_reserve(2 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(free));

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_DO_MREMAP);
	ret = mremap_test_call(source, PAGE_SIZE, PAGE_SIZE, 0, 0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_MREMAP_AT);
	ret = mremap_test_call(source, PAGE_SIZE, PAGE_SIZE, 0, 0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_REMAP_MOVE);
	ret = mremap_test_call(source, PAGE_SIZE, PAGE_SIZE,
			       MREMAP_MAYMOVE | MREMAP_FIXED, free);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_REMAP_MOVE));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_TO));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_MREMAP_TO);
	ret = mremap_test_call(source, PAGE_SIZE, 2 * PAGE_SIZE,
			       MREMAP_MAYMOVE | MREMAP_FIXED, free);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_TO));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_MOVE_VMA);
	ret = mremap_test_call(source, PAGE_SIZE, 2 * PAGE_SIZE, MREMAP_MAYMOVE,
			       0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_COPY);
	ret = mremap_test_call(source, PAGE_SIZE, 2 * PAGE_SIZE, MREMAP_MAYMOVE,
			       0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, source, PAGE_SIZE));
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_range(current->mm, source + PAGE_SIZE,
					    PAGE_SIZE));
	KUNIT_EXPECT_TRUE(test,
			  mremap_test_absent(current->mm, free, 2 * PAGE_SIZE));
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(base, 4 * PAGE_SIZE));
}

static void mremap_test_page_table_rollback(struct kunit *test)
{
	const unsigned long first = 0x123456789abcdef0UL;
	const unsigned long second = 0xfedcba9876543210UL;
	unsigned long destination;
	unsigned long source;
	long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	source = mremap_test_reserve(2 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(source));
	KUNIT_ASSERT_EQ(test, source,
			mremap_test_map(source, 2 * PAGE_SIZE,
					PROT_READ | PROT_WRITE,
					MAP_PRIVATE | MAP_ANONYMOUS));
	destination = mremap_test_reserve(2 * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(destination));
	KUNIT_ASSERT_EQ(test, 0, mremap_test_write(source, first));
	KUNIT_ASSERT_EQ(test, 0, mremap_test_write(source + PAGE_SIZE, second));

	mremap_test_reset();
	mremap_test_fail(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES);
	ret = mremap_test_call(source, 2 * PAGE_SIZE, 2 * PAGE_SIZE,
			       MREMAP_MAYMOVE | MREMAP_FIXED, destination);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_TRUE(test, mremap_test_range(current->mm, source,
						  2 * PAGE_SIZE));
	KUNIT_EXPECT_TRUE(test, mremap_test_absent(current->mm, destination,
						   2 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(source, first));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(source + PAGE_SIZE, second));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_REMAP_MOVE));
	KUNIT_EXPECT_EQ(test, 1,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_TO));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, 1, mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, 2,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PGT_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());

	ret = mremap_test_call(source, 2 * PAGE_SIZE, 2 * PAGE_SIZE,
			       MREMAP_MAYMOVE | MREMAP_FIXED, destination);
	KUNIT_EXPECT_EQ(test, destination, ret);
	KUNIT_EXPECT_TRUE(test, mremap_test_absent(current->mm, source,
						   2 * PAGE_SIZE));
	KUNIT_EXPECT_TRUE(test, mremap_test_range(current->mm, destination,
						  2 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 0, mremap_test_read(destination, first));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_read(destination + PAGE_SIZE, second));
	KUNIT_EXPECT_EQ(test, 2, mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, 3,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES));
	KUNIT_EXPECT_EQ(test, 1, rust_mremap_entry_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(destination, 2 * PAGE_SIZE));
}

static int mremap_test_worker(void *data)
{
	struct mremap_test_worker_context *context = data;
	unsigned long source = context->source;
	unsigned long destination = context->destination;
	unsigned int iteration;
	long ret;

	kthread_use_mm(context->mm);
	if (mremap_test_write(source, context->value))
		goto failed;

	for (iteration = 0; iteration < MREMAP_TEST_ITERATIONS; iteration++) {
		ret = mremap_test_call(source, PAGE_SIZE, PAGE_SIZE,
				       MREMAP_MAYMOVE | MREMAP_FIXED,
				       destination);
		if (ret != destination)
			goto failed;
		swap(source, destination);
		if (mremap_test_read(source, context->value))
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

static void mremap_test_stop_workers(void *data)
{
	struct mremap_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < MREMAP_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void mremap_test_concurrent(struct kunit *test)
{
	struct mremap_test_worker_context *contexts;
	struct mremap_test_workers *workers;
	unsigned int expected = MREMAP_TEST_WORKERS * MREMAP_TEST_ITERATIONS;
	unsigned long base;
	unsigned long timeout;
	unsigned int before;
	unsigned int index;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < MREMAP_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = mremap_test_reserve(4 * MREMAP_TEST_WORKERS * PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));

	for (index = 0; index < MREMAP_TEST_WORKERS; index++) {
		unsigned long addr = base + index * 4 * PAGE_SIZE;

		KUNIT_ASSERT_EQ(test, addr,
				mremap_test_map(addr, PAGE_SIZE,
						PROT_READ | PROT_WRITE,
						MAP_PRIVATE | MAP_ANONYMOUS));
	}
	before = current->mm->map_count;
	mremap_test_reset();

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	contexts = kunit_kcalloc(test, MREMAP_TEST_WORKERS, sizeof(*contexts),
				 GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);

	ret = kunit_add_action_or_reset(test, mremap_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	atomic_set(&done, 0);
	atomic_set(&errors, 0);

	for (index = 0; index < MREMAP_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = current->mm;
		contexts[index].source = base + index * 4 * PAGE_SIZE;
		contexts[index].destination =
			contexts[index].source + 2 * PAGE_SIZE;
		contexts[index].value = 0x1000 + index;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(mremap_test_worker,
						    &contexts[index],
						    "mremap-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < MREMAP_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      MREMAP_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, MREMAP_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, before, current->mm->map_count);
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_DO_MREMAP));
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_REMAP_MOVE));
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_TO));
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_VMA));
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_COPY));
	KUNIT_EXPECT_EQ(test, expected,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PAGE_TABLES));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MREMAP_AT));
	KUNIT_EXPECT_EQ(test, 0,
			mremap_test_count(MREMAP_TEST_STAGE_MOVE_PGT_ENTRY));

	kunit_remove_action(test, mremap_test_stop_workers, workers);
	mremap_test_stop_workers(workers);
	KUNIT_ASSERT_EQ(test, 0,
			vm_munmap(base, 4 * MREMAP_TEST_WORKERS * PAGE_SIZE));
}

static struct kunit_case mremap_entry_state_test_cases[] = {
	KUNIT_CASE(mremap_test_invalid_requests),
	KUNIT_CASE(mremap_test_resize),
	KUNIT_CASE(mremap_test_fixed_pmd_move),
	KUNIT_CASE(mremap_test_entry_failures),
	KUNIT_CASE(mremap_test_page_table_rollback),
	KUNIT_CASE(mremap_test_concurrent),
	{}
};

static struct kunit_suite mremap_entry_state_test_suite = {
	.name = "mremap-entry-state",
	.test_cases = mremap_entry_state_test_cases,
};

kunit_test_suite(mremap_entry_state_test_suite);
