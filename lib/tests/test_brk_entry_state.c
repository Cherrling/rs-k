// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <asm/ptrace.h>
#include <linux/brk-rust.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/mm.h>
#include <linux/sched/mm.h>

#define BRK_TEST_WORKERS 4
#define BRK_TEST_ITERATIONS 32
#define BRK_TEST_TIMEOUT (10 * HZ)

struct brk_test_worker_context {
	struct mm_struct *mm;
	unsigned long request[2];
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct brk_test_workers {
	struct task_struct *tasks[BRK_TEST_WORKERS];
};

static void brk_test_reset(void)
{
	rust_brk_entry_state_test_reset();
}

static unsigned int brk_test_count(unsigned int stage)
{
	return rust_brk_entry_state_test_count(stage);
}

static long brk_test_call(unsigned long requested)
{
	struct pt_regs regs = { };

	regs.di = requested;
	return __x64_sys_brk(&regs);
}

#ifdef CONFIG_IA32_EMULATION
static long brk_test_ia32_call(unsigned long requested)
{
	struct pt_regs regs = { };

	regs.bx = requested;
	return __ia32_sys_brk(&regs);
}
#endif

static unsigned long brk_test_current(struct mm_struct *mm)
{
	unsigned long brk;

	mmap_read_lock(mm);
	brk = mm->brk;
	mmap_read_unlock(mm);

	return brk;
}

static bool brk_test_intersects(struct mm_struct *mm, unsigned long addr,
				unsigned long len)
{
	struct vm_area_struct *vma;
	bool intersects;

	mmap_read_lock(mm);
	vma = find_vma_intersection(mm, addr, addr + len);
	intersects = !!vma;
	mmap_read_unlock(mm);

	return intersects;
}

static void brk_test_invalid_request(struct kunit *test)
{
	unsigned long saved_limit;
	unsigned long before;
	unsigned long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	brk_test_reset();
	before = brk_test_current(current->mm);

	saved_limit = current->signal->rlim[RLIMIT_DATA].rlim_cur;
	current->signal->rlim[RLIMIT_DATA].rlim_cur = 0;
	ret = brk_test_call(PAGE_SIZE);
	current->signal->rlim[RLIMIT_DATA].rlim_cur = saved_limit;
	KUNIT_EXPECT_EQ(test, before, ret);
	KUNIT_EXPECT_EQ(test, before, brk_test_current(current->mm));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_LOCK));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_VALIDATE));
	KUNIT_EXPECT_EQ(test, 0, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_SAME_PAGE));
}

static void brk_test_growth_and_shrink(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long original;
	unsigned long base;
	unsigned long grown;
	unsigned long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	brk_test_reset();
	original = brk_test_current(mm);
	base = PAGE_ALIGN(original);
	grown = base + 3 * PAGE_SIZE;

	ret = brk_test_call(grown);
	KUNIT_EXPECT_EQ(test, grown, ret);
	KUNIT_EXPECT_EQ(test, grown, brk_test_current(mm));
	KUNIT_EXPECT_TRUE(test, brk_test_intersects(mm, base, 3 * PAGE_SIZE));

	ret = brk_test_call(original);
	KUNIT_EXPECT_EQ(test, original, ret);
	KUNIT_EXPECT_EQ(test, original, brk_test_current(mm));
	KUNIT_EXPECT_FALSE(test,
			   brk_test_intersects(mm, base, 3 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_EXPAND));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_PUBLISH));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_SHRINK));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_UNMAP));
}

static void brk_test_failure_rollback(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long original;
	unsigned long base;
	unsigned long grown;
	unsigned long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	brk_test_reset();
	original = brk_test_current(mm);
	base = PAGE_ALIGN(original);
	grown = base + 3 * PAGE_SIZE;

	ret = brk_test_call(grown);
	KUNIT_EXPECT_EQ(test, grown, ret);

	rust_brk_entry_state_test_fail_next(
		RUST_BRK_ENTRY_STATE_TEST_UNMAP);
	ret = brk_test_call(original);
	KUNIT_EXPECT_EQ(test, grown, ret);
	KUNIT_EXPECT_EQ(test, grown, brk_test_current(mm));
	KUNIT_EXPECT_TRUE(test, brk_test_intersects(mm, base, 3 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 1, rust_brk_entry_state_test_failures());

	ret = brk_test_call(original);
	KUNIT_EXPECT_EQ(test, original, ret);
	KUNIT_EXPECT_EQ(test, original, brk_test_current(mm));
	KUNIT_EXPECT_FALSE(test,
			   brk_test_intersects(mm, base, 3 * PAGE_SIZE));

	rust_brk_entry_state_test_fail_next(
		RUST_BRK_ENTRY_STATE_TEST_EXPAND);
	ret = brk_test_call(grown);
	KUNIT_EXPECT_EQ(test, original, ret);
	KUNIT_EXPECT_EQ(test, original, brk_test_current(mm));
	KUNIT_EXPECT_FALSE(test,
			   brk_test_intersects(mm, base, 3 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 2, rust_brk_entry_state_test_failures());
}

#ifdef CONFIG_IA32_EMULATION
static void brk_test_ia32_entry(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long original;
	unsigned long base;
	unsigned long grown;
	unsigned long ret;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	brk_test_reset();
	original = brk_test_current(mm);
	base = PAGE_ALIGN(original);
	grown = base + PAGE_SIZE;

	ret = brk_test_ia32_call(grown | BIT_ULL(32));
	KUNIT_EXPECT_EQ(test, grown, ret);
	KUNIT_EXPECT_EQ(test, grown, brk_test_current(mm));
	KUNIT_EXPECT_TRUE(test, brk_test_intersects(mm, base, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 1, brk_test_count(
				RUST_BRK_ENTRY_STATE_TEST_EXPAND));

	ret = brk_test_ia32_call(original | BIT_ULL(32));
	KUNIT_EXPECT_EQ(test, original, ret);
	KUNIT_EXPECT_EQ(test, original, brk_test_current(mm));
	KUNIT_EXPECT_FALSE(test,
			   brk_test_intersects(mm, base, PAGE_SIZE));
}
#endif

static int brk_test_worker(void *data)
{
	struct brk_test_worker_context *context = data;
	unsigned int iteration;
	unsigned long requested;
	unsigned long ret;

	kthread_use_mm(context->mm);

	for (iteration = 0; iteration < BRK_TEST_ITERATIONS; iteration++) {
		requested = context->request[iteration & 1];
		ret = brk_test_call(requested);
		if (ret != requested) {
			atomic_inc(context->errors);
			break;
		}
	}

	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();

	kthread_unuse_mm(context->mm);
	return 0;
}

static void brk_test_stop_workers(void *data)
{
	struct brk_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < BRK_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void brk_test_concurrent(struct kunit *test)
{
	struct brk_test_worker_context *contexts;
	struct brk_test_workers *workers;
	struct mm_struct *mm;
	unsigned long original;
	unsigned long base;
	unsigned long grown;
	unsigned long timeout;
	unsigned int index;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < BRK_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	original = brk_test_current(mm);
	base = PAGE_ALIGN(original);
	grown = base + 2 * PAGE_SIZE;
	KUNIT_ASSERT_EQ(test, grown, brk_test_call(grown));
	brk_test_reset();

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	if (!workers)
		return;
	contexts = kunit_kcalloc(test, BRK_TEST_WORKERS, sizeof(*contexts),
				 GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	if (!contexts)
		return;

	ret = kunit_add_action_or_reset(test, brk_test_stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return;

	atomic_set(&done, 0);
	atomic_set(&errors, 0);

	for (index = 0; index < BRK_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = mm;
		contexts[index].request[0] = base;
		contexts[index].request[1] = grown;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(brk_test_worker,
						    &contexts[index],
						    "brk-entry-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < BRK_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      BRK_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, BRK_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, BRK_TEST_WORKERS * BRK_TEST_ITERATIONS,
			brk_test_count(RUST_BRK_ENTRY_STATE_TEST_ENTRY));

	KUNIT_ASSERT_EQ(test, original, brk_test_call(original));
	KUNIT_EXPECT_EQ(test, original, brk_test_current(mm));

	kunit_remove_action(test, brk_test_stop_workers, workers);
	brk_test_stop_workers(workers);
}

static struct kunit_case brk_entry_state_test_cases[] = {
	KUNIT_CASE(brk_test_invalid_request),
	KUNIT_CASE(brk_test_growth_and_shrink),
	KUNIT_CASE(brk_test_failure_rollback),
#ifdef CONFIG_IA32_EMULATION
	KUNIT_CASE(brk_test_ia32_entry),
#endif
	KUNIT_CASE(brk_test_concurrent),
	{}
};

static struct kunit_suite brk_entry_state_test_suite = {
	.name = "brk-entry-state",
	.test_cases = brk_entry_state_test_cases,
};

kunit_test_suite(brk_entry_state_test_suite);
