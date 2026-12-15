// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/limits.h>
#include <linux/mman.h>
#include <linux/mmap-entry-rust.h>
#include <linux/mm.h>
#include <linux/sched/mm.h>
#include <linux/kthread.h>

#define MMAP_ENTRY_TEST_WORKERS 4
#define MMAP_ENTRY_TEST_ITERATIONS 64
#define MMAP_ENTRY_TEST_TIMEOUT (10 * HZ)

struct mmap_entry_test_worker_context {
	struct mm_struct *mm;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct mmap_entry_test_workers {
	struct task_struct *tasks[MMAP_ENTRY_TEST_WORKERS];
};

static void mmap_entry_test_reset(void)
{
	rust_mmap_entry_state_test_reset();
}

static unsigned int mmap_entry_test_count(unsigned int stage)
{
	return rust_mmap_entry_state_test_count(stage);
}

static unsigned long mmap_entry_test_call(struct file *file, unsigned long addr,
					  unsigned long len, unsigned long prot,
					  unsigned long flags,
					  unsigned long pgoff,
					  unsigned long *populate)
{
	unsigned long ret;

	mmap_write_lock(current->mm);
	ret = do_mmap(file, addr, len, prot, flags, EMPTY_VMA_FLAGS, pgoff,
		      populate, NULL);
	mmap_write_unlock(current->mm);

	return ret;
}

static unsigned long mmap_entry_test_map(unsigned long flags,
					 unsigned long *populate)
{
	*populate = ULONG_MAX;
	return mmap_entry_test_call(NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
				    MAP_PRIVATE | MAP_ANONYMOUS | flags, 0,
				    populate);
}

static unsigned int mmap_entry_test_map_count(struct mm_struct *mm)
{
	unsigned int map_count;

	mmap_read_lock(mm);
	map_count = mm->map_count;
	mmap_read_unlock(mm);

	return map_count;
}

static bool mmap_entry_test_intersects(struct mm_struct *mm, unsigned long addr,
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

static void mmap_entry_test_invalid_requests(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long populate;
	unsigned long ret;
	unsigned int before;
	unsigned int count;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	mmap_entry_test_reset();
	before = mmap_entry_test_map_count(mm);

	populate = ULONG_MAX;
	ret = mmap_entry_test_call(NULL, 0, 0, PROT_READ | PROT_WRITE,
				   MAP_PRIVATE | MAP_ANONYMOUS, 0, &populate);
	KUNIT_EXPECT_EQ(test, -EINVAL, (long)ret);
	KUNIT_EXPECT_EQ(test, 0, populate);

	populate = ULONG_MAX;
	ret = mmap_entry_test_call(NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
				   MAP_PRIVATE | MAP_ANONYMOUS, ULONG_MAX,
				   &populate);
	KUNIT_EXPECT_EQ(test, -EOVERFLOW, (long)ret);
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_ENTRY);
	KUNIT_EXPECT_EQ(test, 2, count);
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_VALIDATE);
	KUNIT_EXPECT_EQ(test, 2, count);
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_REGION);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void mmap_entry_test_mapping_lifecycle(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long addr;
	unsigned long populate;
	unsigned long ret;
	unsigned int before;
	unsigned int count;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	mmap_entry_test_reset();
	before = mmap_entry_test_map_count(mm);

	ret = mmap_entry_test_map(0, &populate);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(ret));
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_EXPECT_EQ(test, before + 1, mmap_entry_test_map_count(mm));
	addr = ret;

	populate = ULONG_MAX;
	ret = mmap_entry_test_call(NULL, addr, PAGE_SIZE,
				   PROT_READ | PROT_WRITE,
				   MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS, 0,
				   &populate);
	KUNIT_EXPECT_EQ(test, addr, ret);
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_EXPECT_EQ(test, before + 1, mmap_entry_test_map_count(mm));
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(addr, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));

	ret = mmap_entry_test_map(MAP_POPULATE | MAP_NONBLOCK, &populate);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(ret));
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(ret, PAGE_SIZE));

	ret = mmap_entry_test_map(MAP_POPULATE, &populate);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(ret));
	KUNIT_EXPECT_EQ(test, PAGE_ALIGN(PAGE_SIZE), populate);
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(ret, PAGE_SIZE));

	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_REGION);
	KUNIT_EXPECT_EQ(test, 4, count);
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_ANONYMOUS);
	KUNIT_EXPECT_EQ(test, 4, count);
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));
}

static void mmap_entry_test_region_failure_rollback(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long addr;
	unsigned long populate;
	unsigned long ret;
	unsigned int before;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	mmap_entry_test_reset();
	before = mmap_entry_test_map_count(mm);

	ret = mmap_entry_test_map(0, &populate);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(ret));
	addr = ret;
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(addr, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));

	rust_mmap_entry_state_test_fail_next(RUST_MMAP_ENTRY_STATE_TEST_REGION);
	populate = ULONG_MAX;
	ret = mmap_entry_test_call(NULL, addr, PAGE_SIZE,
				   PROT_READ | PROT_WRITE,
				   MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS, 0,
				   &populate);
	KUNIT_EXPECT_EQ(test, -ENOMEM, (long)ret);
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));
	KUNIT_EXPECT_FALSE(test,
			   mmap_entry_test_intersects(mm, addr, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 1, rust_mmap_entry_state_test_failures());

	ret = mmap_entry_test_call(NULL, addr, PAGE_SIZE,
				   PROT_READ | PROT_WRITE,
				   MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS, 0,
				   &populate);
	KUNIT_EXPECT_EQ(test, addr, ret);
	KUNIT_EXPECT_EQ(test, 0, populate);
	KUNIT_EXPECT_TRUE(test,
			  mmap_entry_test_intersects(mm, addr, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before + 1, mmap_entry_test_map_count(mm));
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(addr, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(mm));
}

static int mmap_entry_test_worker(void *data)
{
	struct mmap_entry_test_worker_context *context = data;
	unsigned int iteration;
	unsigned long populate;
	unsigned long ret;

	kthread_use_mm(context->mm);

	for (iteration = 0; iteration < MMAP_ENTRY_TEST_ITERATIONS;
	     iteration++) {
		populate = ULONG_MAX;
		mmap_write_lock(context->mm);
		ret = do_mmap(NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			      MAP_PRIVATE | MAP_ANONYMOUS, EMPTY_VMA_FLAGS, 0,
			      &populate, NULL);
		mmap_write_unlock(context->mm);
		if (IS_ERR_VALUE(ret) || populate ||
		    vm_munmap(ret, PAGE_SIZE)) {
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

static void mmap_entry_test_stop_workers(void *data)
{
	struct mmap_entry_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < MMAP_ENTRY_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void mmap_entry_test_concurrent(struct kunit *test)
{
	struct mmap_entry_test_worker_context *contexts;
	struct mmap_entry_test_workers *workers;
	unsigned long timeout;
	unsigned int before;
	unsigned int index;
	unsigned int count;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < MMAP_ENTRY_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	before = mmap_entry_test_map_count(current->mm);
	mmap_entry_test_reset();

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	if (!workers)
		return;
	contexts = kunit_kcalloc(test, MMAP_ENTRY_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	if (!contexts)
		return;

	ret = kunit_add_action_or_reset(test, mmap_entry_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	if (ret)
		return;

	atomic_set(&done, 0);
	atomic_set(&errors, 0);

	for (index = 0; index < MMAP_ENTRY_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = current->mm;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(mmap_entry_test_worker,
						    &contexts[index],
						    "mmap-entry-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < MMAP_ENTRY_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      MMAP_ENTRY_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, MMAP_ENTRY_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, before, mmap_entry_test_map_count(current->mm));
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_ENTRY);
	KUNIT_EXPECT_EQ(test,
			MMAP_ENTRY_TEST_WORKERS * MMAP_ENTRY_TEST_ITERATIONS,
			count);
	count = mmap_entry_test_count(RUST_MMAP_ENTRY_STATE_TEST_REGION);
	KUNIT_EXPECT_EQ(test,
			MMAP_ENTRY_TEST_WORKERS * MMAP_ENTRY_TEST_ITERATIONS,
			count);

	kunit_remove_action(test, mmap_entry_test_stop_workers, workers);
	mmap_entry_test_stop_workers(workers);
}

static struct kunit_case mmap_entry_state_test_cases[] = {
	KUNIT_CASE(mmap_entry_test_invalid_requests),
	KUNIT_CASE(mmap_entry_test_mapping_lifecycle),
	KUNIT_CASE(mmap_entry_test_region_failure_rollback),
	KUNIT_CASE(mmap_entry_test_concurrent),
	{}
};

static struct kunit_suite mmap_entry_state_test_suite = {
	.name = "mmap-entry-state",
	.test_cases = mmap_entry_state_test_cases,
};

kunit_test_suite(mmap_entry_state_test_suite);
