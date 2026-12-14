// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/errno.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/page_owner.h>
#include <linux/page-owner-state-rust.h>
#include <linux/sched.h>
#include <linux/string.h>

#define PAGE_OWNER_TEST_ORDER 2
#define PAGE_OWNER_TEST_WORKERS 4
#define PAGE_OWNER_TEST_ITERATIONS 32
#define PAGE_OWNER_TEST_OBSERVATIONS 64

static atomic_t workers_done;
static atomic_t worker_errors;
static struct completion workers_complete;

static noinline void
page_owner_set_trace_a(struct page *page, unsigned short order, gfp_t gfp_mask)
{
	__set_page_owner(page, order, gfp_mask);
	barrier();
}

static noinline void
page_owner_set_trace_b(struct page *page, unsigned short order, gfp_t gfp_mask)
{
	__set_page_owner(page, order, gfp_mask);
	barrier();
}

static bool page_owner_observe(struct kunit *test, const struct page *page,
			       struct page_owner_view *observation)
{
	bool available;

	available = rust_page_owner_test_observe(page, observation);
	KUNIT_ASSERT_TRUE(test, available);
	return available;
}

static void page_owner_expect_stage(struct kunit *test, u32 stage, u32 expected)
{
	KUNIT_EXPECT_EQ(test, expected, rust_page_owner_test_count(stage));
}

static void page_owner_test_publication(struct kunit *test)
{
	const gfp_t gfp_mask = GFP_KERNEL | __GFP_MOVABLE;
	struct page_owner_view observation;
	struct page *page;

	KUNIT_ASSERT_TRUE(test, static_branch_likely(&page_owner_inited));
	page = alloc_pages(gfp_mask | __GFP_NOWARN, PAGE_OWNER_TEST_ORDER);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_page_owner_test_reset();

	__reset_page_owner(page, PAGE_OWNER_TEST_ORDER);
	page_owner_observe(test, page, &observation);
	KUNIT_EXPECT_TRUE(test, observation.owner_present);
	KUNIT_EXPECT_FALSE(test, observation.allocated);
	KUNIT_EXPECT_NE(test, 0, observation.free_handle);
	KUNIT_EXPECT_GT(test, observation.free_ts_nsec, 0);
	KUNIT_EXPECT_EQ(test, current->pid, observation.free_pid);
	KUNIT_EXPECT_EQ(test, current->tgid, observation.free_tgid);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_RESET, 1);

	page_owner_set_trace_a(page, PAGE_OWNER_TEST_ORDER, gfp_mask);
	page_owner_observe(test, page, &observation);
	KUNIT_EXPECT_TRUE(test, observation.owner_present);
	KUNIT_EXPECT_TRUE(test, observation.allocated);
	KUNIT_EXPECT_EQ(test, PAGE_OWNER_TEST_ORDER, observation.order);
	KUNIT_EXPECT_EQ(test, gfp_mask, observation.gfp_mask);
	KUNIT_EXPECT_EQ(test, MR_NEVER, observation.last_migrate_reason);
	KUNIT_EXPECT_EQ(test, current->pid, observation.pid);
	KUNIT_EXPECT_EQ(test, current->tgid, observation.tgid);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(current->comm, observation.comm, TASK_COMM_LEN));
	KUNIT_EXPECT_NE(test, 0, observation.handle);
	KUNIT_EXPECT_GT(test, observation.ts_nsec, 0);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SET, 1);

	__free_pages(page, PAGE_OWNER_TEST_ORDER);
}

static void page_owner_test_split_order(struct kunit *test)
{
	struct page_owner_view head;
	struct page_owner_view observation;
	struct page *page;
	int index;

	page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_NOWARN,
			   PAGE_OWNER_TEST_ORDER);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_page_owner_test_reset();

	__reset_page_owner(page, PAGE_OWNER_TEST_ORDER);
	page_owner_set_trace_a(page, PAGE_OWNER_TEST_ORDER,
			       GFP_KERNEL | __GFP_MOVABLE);
	__split_page_owner(page, PAGE_OWNER_TEST_ORDER, 0);

	page_owner_observe(test, page, &head);
	KUNIT_EXPECT_TRUE(test, head.allocated);
	KUNIT_EXPECT_EQ(test, 0, head.order);
	for (index = 1; index < (1 << PAGE_OWNER_TEST_ORDER); index++) {
		page_owner_observe(test, page + index, &observation);
		KUNIT_EXPECT_TRUE(test, observation.allocated);
		KUNIT_EXPECT_EQ(test, 0, observation.order);
		KUNIT_EXPECT_EQ(test, head.handle, observation.handle);
	}
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SPLIT, 1);

	__free_pages(page, PAGE_OWNER_TEST_ORDER);
}

static void page_owner_test_migrate_reason(struct kunit *test)
{
	struct page_owner_view observation;
	struct page *page;

	page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_NOWARN, 1);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_page_owner_test_reset();

	__reset_page_owner(page, 1);
	page_owner_set_trace_a(page, 1, GFP_KERNEL | __GFP_MOVABLE);
	__folio_set_owner_migrate_reason(page_folio(page), MR_SYSCALL);
	page_owner_observe(test, page, &observation);
	KUNIT_EXPECT_EQ(test, MR_SYSCALL, observation.last_migrate_reason);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON,
				1);

	__free_pages(page, 1);
}

static void page_owner_test_copy_owner(struct kunit *test)
{
	struct page_owner_view old_original;
	struct page_owner_view new_original;
	struct page_owner_view old_after;
	struct page_owner_view new_after;
	struct page *old_page;
	struct page *new_page;

	old_page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_NOWARN, 1);
	KUNIT_ASSERT_NOT_NULL(test, old_page);
	new_page = alloc_pages(GFP_KERNEL | __GFP_MOVABLE | __GFP_NOWARN, 1);
	if (!new_page) {
		__free_pages(old_page, 1);
		KUNIT_FAIL(test, "failed to allocate migration destination");
		return;
	}
	rust_page_owner_test_reset();

	__reset_page_owner(old_page, 1);
	__reset_page_owner(new_page, 1);
	page_owner_set_trace_a(old_page, 1, GFP_KERNEL | __GFP_MOVABLE);
	page_owner_set_trace_b(new_page, 1, GFP_HIGHUSER_MOVABLE);
	__folio_set_owner_migrate_reason(page_folio(old_page), MR_SYSCALL);
	__folio_set_owner_migrate_reason(page_folio(new_page), MR_COMPACTION);

	page_owner_observe(test, old_page, &old_original);
	page_owner_observe(test, new_page, &new_original);
	KUNIT_ASSERT_NE(test, old_original.handle, new_original.handle);

	__folio_copy_owner(page_folio(new_page), page_folio(old_page));
	page_owner_observe(test, old_page, &old_after);
	page_owner_observe(test, new_page, &new_after);

	KUNIT_EXPECT_EQ(test, new_original.handle, old_after.handle);
	KUNIT_EXPECT_EQ(test, old_original.handle, new_after.handle);
	KUNIT_EXPECT_EQ(test, old_original.order, new_after.order);
	KUNIT_EXPECT_EQ(test, old_original.gfp_mask, new_after.gfp_mask);
	KUNIT_EXPECT_EQ(test, MR_SYSCALL, new_after.last_migrate_reason);
	KUNIT_EXPECT_TRUE(test, new_after.allocated);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_COPY, 1);

	__free_pages(old_page, 1);
	__free_pages(new_page, 1);
}

static void page_owner_test_failure_injection(struct kunit *test)
{
	struct page_owner_view before;
	struct page_owner_view after;
	u32 stage;
	struct page *old_page;
	struct page *new_page;

	old_page = alloc_pages(GFP_KERNEL | __GFP_NOWARN, 0);
	KUNIT_ASSERT_NOT_NULL(test, old_page);
	new_page = alloc_pages(GFP_KERNEL | __GFP_NOWARN, 0);
	if (!new_page) {
		__free_pages(old_page, 0);
		KUNIT_FAIL(test, "failed to allocate failure-test page");
		return;
	}
	rust_page_owner_test_reset();
	page_owner_observe(test, old_page, &before);

	rust_page_owner_test_fail_next(RUST_PAGE_OWNER_TEST_STAGE_RESET);
	__reset_page_owner(old_page, 0);
	page_owner_observe(test, old_page, &after);
	KUNIT_EXPECT_EQ(test, before.handle, after.handle);
	KUNIT_EXPECT_TRUE(test, after.allocated);

	rust_page_owner_test_fail_next(RUST_PAGE_OWNER_TEST_STAGE_SET);
	__set_page_owner(old_page, 0, GFP_KERNEL);
	page_owner_observe(test, old_page, &after);
	KUNIT_EXPECT_EQ(test, before.handle, after.handle);
	KUNIT_EXPECT_EQ(test, before.gfp_mask, after.gfp_mask);

	stage = RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON;
	rust_page_owner_test_fail_next(stage);
	__folio_set_owner_migrate_reason(page_folio(old_page), MR_SYSCALL);
	page_owner_observe(test, old_page, &after);
	KUNIT_EXPECT_EQ(test, MR_NEVER, after.last_migrate_reason);

	rust_page_owner_test_fail_next(RUST_PAGE_OWNER_TEST_STAGE_SPLIT);
	__split_page_owner(old_page, 0, 1);
	page_owner_observe(test, old_page, &after);
	KUNIT_EXPECT_EQ(test, 0, after.order);

	rust_page_owner_test_fail_next(RUST_PAGE_OWNER_TEST_STAGE_COPY);
	__folio_copy_owner(page_folio(new_page), page_folio(old_page));
	page_owner_observe(test, old_page, &after);
	KUNIT_EXPECT_EQ(test, before.handle, after.handle);

	KUNIT_EXPECT_EQ(test, RUST_PAGE_OWNER_TEST_STAGE_COUNT,
			rust_page_owner_test_failure_count());
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SET, 1);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_RESET, 1);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON,
				1);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SPLIT, 1);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_COPY, 1);

	__free_pages(new_page, 0);
	__free_pages(old_page, 0);
}

static void page_owner_test_stage_controls(struct kunit *test)
{
	u32 stage;

	rust_page_owner_test_reset();
	for (stage = 0; stage < RUST_PAGE_OWNER_TEST_STAGE_COUNT; stage++) {
		KUNIT_EXPECT_FALSE(test, rust_page_owner_test_stage(stage));
		KUNIT_EXPECT_EQ(test, 1, rust_page_owner_test_count(stage));
	}

	KUNIT_EXPECT_EQ(test, 0, rust_page_owner_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_page_owner_test_stage(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_page_owner_test_stage(stage));

	stage = RUST_PAGE_OWNER_TEST_STAGE_SPLIT;
	rust_page_owner_test_fail_next(stage);
	KUNIT_EXPECT_TRUE(test, rust_page_owner_test_stage(stage));
	KUNIT_EXPECT_FALSE(test, rust_page_owner_test_stage(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_page_owner_test_failure_count());

	rust_page_owner_test_reset();
	KUNIT_EXPECT_EQ(test, 0, rust_page_owner_test_failure_count());
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SPLIT, 0);
}

static void page_owner_test_stack_balance(struct kunit *test)
{
	struct page_owner_view observation;
	struct page *page;
	int count_after_set;
	int count_after_reset;

	page = alloc_pages(GFP_KERNEL | __GFP_NOWARN, PAGE_OWNER_TEST_ORDER);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_page_owner_test_reset();

	__reset_page_owner(page, PAGE_OWNER_TEST_ORDER);
	page_owner_set_trace_a(page, PAGE_OWNER_TEST_ORDER, GFP_KERNEL);
	page_owner_observe(test, page, &observation);
	KUNIT_ASSERT_NE(test, 0, observation.handle);
	count_after_set = rust_page_owner_test_stack_count(observation.handle);
	KUNIT_ASSERT_GT(test, count_after_set, 0);

	__reset_page_owner(page, PAGE_OWNER_TEST_ORDER);
	count_after_reset =
		rust_page_owner_test_stack_count(observation.handle);
	KUNIT_EXPECT_EQ(test, 1 << PAGE_OWNER_TEST_ORDER,
			count_after_set - count_after_reset);

	page_owner_set_trace_b(page, PAGE_OWNER_TEST_ORDER, GFP_KERNEL);
	__free_pages(page, PAGE_OWNER_TEST_ORDER);
}

static void page_owner_test_recursion_fallback(struct kunit *test)
{
	struct page_owner_view observation;
	struct page *page;

	page = alloc_pages(GFP_KERNEL | __GFP_NOWARN, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	rust_page_owner_test_reset();

	__reset_page_owner(page, 0);
	current->in_page_owner = 1;
	page_owner_set_trace_a(page, 0, GFP_KERNEL);
	current->in_page_owner = 0;

	page_owner_observe(test, page, &observation);
	KUNIT_EXPECT_EQ(test, rust_page_owner_test_dummy_handle(),
			observation.handle);
	page_owner_expect_stage(test, RUST_PAGE_OWNER_TEST_STAGE_SET, 1);

	__free_pages(page, 0);
}

static int page_owner_state_worker(void *data)
{
	const gfp_t gfp_mask = GFP_KERNEL | __GFP_MOVABLE | __GFP_NOWARN;
	struct page_owner_view observation;
	struct page *old_page;
	struct page *new_page;
	int iteration;

	for (iteration = 0; iteration < PAGE_OWNER_TEST_ITERATIONS;
	     iteration++) {
		old_page = alloc_pages(gfp_mask, 0);
		if (!old_page)
			goto error;
		new_page = alloc_pages(gfp_mask, 0);
		if (!new_page) {
			__free_pages(old_page, 0);
			goto error;
		}

		__reset_page_owner(old_page, 0);
		__reset_page_owner(new_page, 0);
		page_owner_set_trace_a(old_page, 0, GFP_KERNEL);
		page_owner_set_trace_b(new_page, 0, GFP_HIGHUSER_MOVABLE);
		__folio_set_owner_migrate_reason(page_folio(old_page),
						 MR_SYSCALL);
		__split_page_owner(old_page, 0, 0);
		__folio_copy_owner(page_folio(new_page), page_folio(old_page));

		if (!rust_page_owner_test_observe(old_page, &observation) ||
		    !observation.allocated ||
		    !rust_page_owner_test_observe(new_page, &observation) ||
		    !observation.allocated) {
			__free_pages(old_page, 0);
			__free_pages(new_page, 0);
			goto error;
		}

		__free_pages(old_page, 0);
		__free_pages(new_page, 0);
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;

error:
	atomic_inc(&worker_errors);
	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static int page_owner_observer_worker(void *data)
{
	int iteration;

	for (iteration = 0; iteration < PAGE_OWNER_TEST_OBSERVATIONS;
	     iteration++)
		rust_page_owner_test_observe_concurrent();

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void page_owner_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[PAGE_OWNER_TEST_WORKERS];
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	atomic_set(&workers_done, 0);
	atomic_set(&worker_errors, 0);
	init_completion(&workers_complete);
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(page_owner_state_worker, NULL,
					   "page-owner-state-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_complete);
	rust_page_owner_test_stop();

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker_errors));
}

static void page_owner_test_concurrent_observers(struct kunit *test)
{
	struct task_struct *tasks[PAGE_OWNER_TEST_WORKERS];
	u32 stage;
	u32 expected;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	rust_page_owner_test_reset();
	rust_page_owner_test_stop();
	atomic_set(&workers_done, 0);
	init_completion(&workers_complete);
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(page_owner_observer_worker, NULL,
					   "page-owner-observe-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_complete);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&workers_done));
	expected = PAGE_OWNER_TEST_WORKERS * PAGE_OWNER_TEST_OBSERVATIONS;
	for (stage = 0; stage < RUST_PAGE_OWNER_TEST_STAGE_COUNT; stage++)
		page_owner_expect_stage(test, stage, expected);
}

static struct kunit_case page_owner_state_test_cases[] = {
	KUNIT_CASE(page_owner_test_publication),
	KUNIT_CASE(page_owner_test_split_order),
	KUNIT_CASE(page_owner_test_migrate_reason),
	KUNIT_CASE(page_owner_test_copy_owner),
	KUNIT_CASE(page_owner_test_failure_injection),
	KUNIT_CASE(page_owner_test_stage_controls),
	KUNIT_CASE(page_owner_test_stack_balance),
	KUNIT_CASE(page_owner_test_recursion_fallback),
	KUNIT_CASE(page_owner_test_concurrent),
	KUNIT_CASE(page_owner_test_concurrent_observers),
	{}
};

static struct kunit_suite page_owner_state_test_suite = {
	.name = "page-owner-state",
	.test_cases = page_owner_state_test_cases,
};

kunit_test_suite(page_owner_state_test_suite);
