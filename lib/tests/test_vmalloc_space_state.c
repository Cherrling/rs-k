// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/vmalloc.h>
#include <linux/vmalloc-space-state-rust.h>

#define VMALLOC_SPACE_TEST_TIMEOUT (30 * HZ)
#define VMALLOC_SPACE_TEST_WORKERS 4
#define VMALLOC_SPACE_TEST_ITERATIONS 128

struct vmalloc_space_worker {
	struct completion done;
	atomic_t errors;
};

static void vmalloc_space_test_reset(void)
{
#ifdef CONFIG_RUST_VMALLOC_SPACE_STATE
	rust_vmalloc_space_state_test_reset();
#endif
}

static void vmalloc_space_expect_count(struct kunit *test, unsigned int stage,
				       unsigned int minimum)
{
#ifdef CONFIG_RUST_VMALLOC_SPACE_STATE
	KUNIT_EXPECT_GE(test, rust_vmalloc_space_state_test_count(stage),
			minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void vmalloc_space_test_lookup(struct kunit *test)
{
	struct vm_struct *area;
	void *addr;

	vmalloc_space_test_reset();
	addr = vmalloc(PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, addr);

	area = find_vm_area(addr);
	KUNIT_ASSERT_NOT_NULL(test, area);
	KUNIT_EXPECT_PTR_EQ(test, addr, area->addr);
	KUNIT_EXPECT_GE(test, area->size, PAGE_SIZE);

	vfree(addr);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_FIND_HIT, 1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_UNLINK_HIT,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_LAZY_ENTRY,
				   1);
}

#ifdef CONFIG_RUST_VMALLOC_SPACE_STATE
static void vmalloc_space_test_fit_classification(struct kunit *test)
{
	struct vmap_area va = {
		.va_start = 0x4000,
		.va_end = 0xc000,
	};
	int fit;

	fit = classify_va_fit_type(&va, va.va_start, va.va_end - va.va_start);
	KUNIT_EXPECT_EQ(test, 1, fit);
	fit = classify_va_fit_type(&va, va.va_start,
				   va.va_end - va.va_start - PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 2, fit);
	fit = classify_va_fit_type(&va, va.va_start + PAGE_SIZE,
				   va.va_end - va.va_start - PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 3, fit);
	fit = classify_va_fit_type(&va, va.va_start + PAGE_SIZE, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 4, fit);
	fit = classify_va_fit_type(&va, va.va_start - PAGE_SIZE, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0, fit);
	fit = classify_va_fit_type(&va, va.va_end, PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0, fit);
}

static void vmalloc_space_test_alignment(struct kunit *test)
{
	struct vmap_area va = {
		.va_start = 0x4000,
		.va_end = 0xc000,
	};

	KUNIT_EXPECT_TRUE(test,
			  is_within_this_va(&va, PAGE_SIZE, PAGE_SIZE, 0));
	KUNIT_EXPECT_TRUE(test,
			  is_within_this_va(&va, 4 * PAGE_SIZE, 4 * PAGE_SIZE,
					    2 * PAGE_SIZE));
	KUNIT_EXPECT_FALSE(test,
			   is_within_this_va(&va, 9 * PAGE_SIZE, 4 * PAGE_SIZE,
					     2 * PAGE_SIZE));
	KUNIT_EXPECT_FALSE(test, is_within_this_va(&va, PAGE_SIZE, PAGE_SIZE,
						   va.va_end));
	KUNIT_EXPECT_FALSE(test, is_within_this_va(&va, ULONG_MAX, 1, 0));
	KUNIT_EXPECT_FALSE(test,
			   is_within_this_va(NULL, PAGE_SIZE, PAGE_SIZE, 0));
}

static void vmalloc_space_test_misses(struct kunit *test)
{
	vmalloc_space_test_reset();
	KUNIT_EXPECT_NULL(test, find_vmap_area(0));
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_FIND_ENTRY,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_FIND_MISS, 1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_DONE, 1);

	vmalloc_space_test_reset();
	KUNIT_EXPECT_NULL(test, find_unlink_vmap_area(0));
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_UNLINK_ENTRY,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_UNLINK_MISS,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_DONE, 1);
}

static void vmalloc_space_test_free_merge(struct kunit *test)
{
	vmalloc_space_test_reset();
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE,
			rust_vmalloc_space_state_test_merge());
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_FREE_BUSY, 4);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_FREE_MERGE,
				   4);
}

static void vmalloc_space_test_lazy_schedule(struct kunit *test)
{
	void *addr;

	vmalloc_space_test_reset();
	rust_vmalloc_space_state_test_set_lazy_max(0);
	addr = vmalloc(PAGE_SIZE);
	if (!addr) {
		vmalloc_space_test_reset();
		KUNIT_FAIL(test, "vmalloc allocation failed");
		return;
	}

	vfree(addr);
	rust_vmalloc_space_state_test_wait_for_drain();
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_LAZY_ENTRY,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_LAZY_QUEUE,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_LAZY_SCHEDULE,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_DONE, 1);
	vmalloc_space_test_reset();
}

static void vmalloc_space_test_failure_recovery(struct kunit *test)
{
	const unsigned int stage = RUST_VMALLOC_SPACE_STAGE_ALLOC_SEARCH;
	const unsigned long end = VMALLOC_END - PAGE_SIZE;
	void *failed;
	void *addr;

	vmalloc_space_test_reset();
	rust_vmalloc_space_state_test_fail_next(stage);
	failed = __vmalloc_node_range_noprof(PAGE_SIZE, PAGE_SIZE,
					     VMALLOC_START, end, GFP_NOWAIT,
					     PAGE_KERNEL, 0, NUMA_NO_NODE,
					     __func__);
	KUNIT_EXPECT_NULL(test, failed);
	KUNIT_EXPECT_EQ(test, 1, rust_vmalloc_space_state_test_failure_count());
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_ALLOC_SEARCH,
				   1);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_ALLOC_MISS,
				   1);

	vmalloc_space_test_reset();
	addr = __vmalloc_node_range_noprof(PAGE_SIZE, PAGE_SIZE, VMALLOC_START,
					   end, GFP_KERNEL, PAGE_KERNEL, 0,
					   NUMA_NO_NODE, __func__);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	vmalloc_space_expect_count(test, RUST_VMALLOC_SPACE_STAGE_ALLOC_CLIP,
				   1);
	vfree(addr);
}
#endif

static int vmalloc_space_test_worker(void *data)
{
	struct vmalloc_space_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < VMALLOC_SPACE_TEST_ITERATIONS;
	     iteration++) {
		void *addr = vmalloc(PAGE_SIZE);

		if (!addr) {
			atomic_inc(&worker->errors);
			break;
		}
		vfree(addr);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void vmalloc_space_test_concurrent(struct kunit *test)
{
	struct vmalloc_space_worker workers[VMALLOC_SPACE_TEST_WORKERS] = {};
	struct task_struct *tasks[VMALLOC_SPACE_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent vmalloc checks need two online CPUs");

	for (index = 0; index < VMALLOC_SPACE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(vmalloc_space_test_worker,
					   &workers[index], "vmalloc-space-%u",
					   index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			unsigned int started = index;

			while (started) {
				int stop_result;

				started--;
				stop_result = kthread_stop_put(tasks[started]);
				KUNIT_EXPECT_EQ(test, 0, stop_result);
			}
			KUNIT_FAIL(test, "failed to start worker %u", index);
			return;
		}
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < VMALLOC_SPACE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 VMALLOC_SPACE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < VMALLOC_SPACE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case vmalloc_space_state_test_cases[] = {
	KUNIT_CASE(vmalloc_space_test_lookup),
#ifdef CONFIG_RUST_VMALLOC_SPACE_STATE
	KUNIT_CASE(vmalloc_space_test_fit_classification),
	KUNIT_CASE(vmalloc_space_test_alignment),
	KUNIT_CASE(vmalloc_space_test_misses),
	KUNIT_CASE(vmalloc_space_test_free_merge),
	KUNIT_CASE(vmalloc_space_test_lazy_schedule),
	KUNIT_CASE(vmalloc_space_test_failure_recovery),
#endif
	KUNIT_CASE(vmalloc_space_test_concurrent),
	{}
};

static struct kunit_suite vmalloc_space_state_test_suite = {
	.name = "vmalloc_space_state",
	.test_cases = vmalloc_space_state_test_cases,
};

kunit_test_suite(vmalloc_space_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for vmalloc space state");
MODULE_LICENSE("GPL");
