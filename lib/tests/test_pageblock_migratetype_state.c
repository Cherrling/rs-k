// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mmzone.h>
#include <linux/page-isolation.h>
#include <linux/pageblock-migratetype-state-rust.h>
#include <linux/sched.h>

#define PAGEBLOCK_TEST_TIMEOUT (30 * HZ)
#define PAGEBLOCK_TEST_WORKERS 4
#define PAGEBLOCK_TEST_ITERATIONS 256

struct pageblock_fixture {
	struct page *page;
	unsigned long pfn;
};

#ifdef CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE
struct pageblock_block_fixture {
	struct page *page;
	unsigned long pfn;
	int migratetype;
};
#endif

struct pageblock_worker {
	struct completion done;
	atomic_t errors;
	struct page *page;
	unsigned long pfn;
};

static int pageblock_fixture_init(struct pageblock_fixture *fixture)
{
	fixture->page = alloc_pages(GFP_KERNEL, 0);
	if (!fixture->page)
		return -ENOMEM;

	fixture->pfn = page_to_pfn(fixture->page);
	return 0;
}

static void pageblock_fixture_exit(struct pageblock_fixture *fixture)
{
	__free_pages(fixture->page, 0);
}

#ifdef CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE
static int pageblock_block_fixture_init(struct pageblock_block_fixture *fixture)
{
	fixture->page = alloc_pages(GFP_KERNEL, pageblock_order);
	if (!fixture->page)
		return -ENOMEM;

	fixture->pfn = page_to_pfn(fixture->page);
	if (!pageblock_aligned(fixture->pfn)) {
		__free_pages(fixture->page, pageblock_order);
		return -EINVAL;
	}

	fixture->migratetype =
		get_pfnblock_migratetype(fixture->page, fixture->pfn);
#ifdef CONFIG_MEMORY_ISOLATION
	if (fixture->migratetype == MIGRATE_ISOLATE) {
		__free_pages(fixture->page, pageblock_order);
		return -EBUSY;
	}
#endif

	return 0;
}

static void
pageblock_block_fixture_exit(struct pageblock_block_fixture *fixture)
{
	set_pageblock_migratetype(fixture->page, fixture->migratetype);
	__free_pages(fixture->page, pageblock_order);
}
#endif

static void pageblock_test_access(struct kunit *test)
{
	struct pageblock_fixture fixture;
	int migratetype;
	bool original;

	KUNIT_ASSERT_EQ(test, 0, pageblock_fixture_init(&fixture));

	migratetype = get_pfnblock_migratetype(fixture.page, fixture.pfn);
	KUNIT_EXPECT_GE(test, migratetype, 0);
	KUNIT_EXPECT_LT(test, migratetype, MIGRATE_TYPES);

	original = get_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_TRUE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						 PB_compact_skip));
	clear_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_FALSE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						  PB_compact_skip));

	if (original)
		set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);

	KUNIT_EXPECT_EQ(test, original,
			get_pfnblock_bit(fixture.page, fixture.pfn,
					 PB_compact_skip));
	pageblock_fixture_exit(&fixture);
}

#ifdef CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE
static void pageblock_test_policy(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_pageblock_migratetype_state_test_is_standalone(
				   PB_migrate_0));
	KUNIT_EXPECT_FALSE(test,
			   rust_pageblock_migratetype_state_test_is_standalone(
				   PB_migrate_1));
	KUNIT_EXPECT_FALSE(test,
			   rust_pageblock_migratetype_state_test_is_standalone(
				   PB_migrate_2));
	KUNIT_EXPECT_TRUE(test,
			  rust_pageblock_migratetype_state_test_is_standalone(
				  PB_compact_skip));
#ifdef CONFIG_MEMORY_ISOLATION
	KUNIT_EXPECT_TRUE(test,
			  rust_pageblock_migratetype_state_test_is_standalone(
				  PB_migrate_isolate));
#endif
	KUNIT_EXPECT_FALSE(test,
			   rust_pageblock_migratetype_state_test_is_standalone(
				   __NR_PAGEBLOCK_BITS));

	KUNIT_EXPECT_EQ(test, MIGRATE_MOVABLE,
			rust_pageblock_migratetype_state_test_normalize(
				MIGRATE_MOVABLE, false));
	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE,
			rust_pageblock_migratetype_state_test_normalize(
				MIGRATE_MOVABLE, true));
	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE,
			rust_pageblock_migratetype_state_test_normalize(
				MIGRATE_RECLAIMABLE, true));
	KUNIT_EXPECT_EQ(test, MIGRATE_HIGHATOMIC,
			rust_pageblock_migratetype_state_test_normalize(
				MIGRATE_HIGHATOMIC, true));
}

static void pageblock_test_set_type(struct kunit *test)
{
	struct pageblock_block_fixture fixture;
	int migratetype;
	int result;

	result = pageblock_block_fixture_init(&fixture);
	if (result == -EBUSY)
		kunit_skip(test, "allocated pageblock is isolated");
	KUNIT_ASSERT_EQ(test, 0, result);

	migratetype = fixture.migratetype == MIGRATE_HIGHATOMIC ?
			      MIGRATE_UNMOVABLE :
			      MIGRATE_HIGHATOMIC;
	set_pageblock_migratetype(fixture.page, migratetype);
	KUNIT_EXPECT_EQ(test, migratetype,
			get_pfnblock_migratetype(fixture.page, fixture.pfn));

	pageblock_block_fixture_exit(&fixture);
}

static void pageblock_test_decode_merge(struct kunit *test)
{
	unsigned long mask = RUST_PAGEBLOCK_MIGRATETYPE_MASK;

	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE,
			rust_pageblock_migratetype_state_test_decode(0));
	KUNIT_EXPECT_EQ(test, MIGRATE_MOVABLE,
			rust_pageblock_migratetype_state_test_decode(1));
	KUNIT_EXPECT_EQ(test, MIGRATE_RECLAIMABLE,
			rust_pageblock_migratetype_state_test_decode(
				MIGRATE_RECLAIMABLE));
	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE,
			rust_pageblock_migratetype_state_test_decode(BIT(10)));
#ifdef CONFIG_MEMORY_ISOLATION
	KUNIT_EXPECT_EQ(test, MIGRATE_ISOLATE,
			rust_pageblock_migratetype_state_test_decode(
				RUST_PAGEBLOCK_ISO_BIT));
#endif

	KUNIT_EXPECT_EQ(test, 0x90UL,
			rust_pageblock_migratetype_state_test_merge(
				0xf0UL, MIGRATE_MOVABLE, mask, 4));
	KUNIT_EXPECT_EQ(test, 0xf1UL,
			rust_pageblock_migratetype_state_test_merge(
				0xf0UL, MIGRATE_MOVABLE, mask, 0));
	KUNIT_EXPECT_EQ(test, 0x90UL,
			rust_pageblock_migratetype_state_test_update(
				0xf0UL, 4, MIGRATE_MOVABLE, mask));
	KUNIT_EXPECT_EQ(test, 0xf1UL,
			rust_pageblock_migratetype_state_test_update(
				0xf0UL, 0, MIGRATE_MOVABLE, mask));
}

static void pageblock_test_failure_injection(struct kunit *test)
{
	struct pageblock_fixture fixture;
	bool original;
	int migratetype;

	KUNIT_ASSERT_EQ(test, 0, pageblock_fixture_init(&fixture));
	original = get_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	rust_pageblock_migratetype_state_test_reset();

	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_MAP);
	KUNIT_EXPECT_FALSE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						  PB_compact_skip));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, original,
			get_pfnblock_bit(fixture.page, fixture.pfn,
					 PB_compact_skip));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_BIT));

	rust_pageblock_migratetype_state_test_reset();
	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_BIT);
	KUNIT_EXPECT_FALSE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						  PB_compact_skip));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_BIT));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_failure_count());

	rust_pageblock_migratetype_state_test_reset();
	clear_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_WRITE));

	rust_pageblock_migratetype_state_test_reset();
	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_WRITE);
	set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_FALSE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						  PB_compact_skip));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_failure_count());
	rust_pageblock_migratetype_state_test_reset();
	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_WRITE);
	set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_WRITE));
	set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_WRITE));
	KUNIT_EXPECT_TRUE(test, get_pfnblock_bit(fixture.page, fixture.pfn,
						 PB_compact_skip));

	rust_pageblock_migratetype_state_test_reset();
	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_READ);
	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE,
			get_pfnblock_migratetype(fixture.page, fixture.pfn));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_failure_count());
	migratetype = get_pfnblock_migratetype(fixture.page, fixture.pfn);
	KUNIT_EXPECT_GE(test, migratetype, 0);
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 2,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_READ));

	rust_pageblock_migratetype_state_test_reset();
	rust_pageblock_migratetype_state_test_fail_next(
		RUST_PAGEBLOCK_STAGE_WRITE);
	set_pageblock_migratetype(fixture.page, migratetype);
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_NORMALIZE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_MAP));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_WRITE));
#ifdef CONFIG_MEMORY_ISOLATION
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_count(
				RUST_PAGEBLOCK_STAGE_READ));
#endif
	set_pageblock_migratetype(fixture.page, migratetype);
	KUNIT_EXPECT_EQ(test, migratetype,
			get_pfnblock_migratetype(fixture.page, fixture.pfn));
	KUNIT_EXPECT_EQ(test, 1,
			rust_pageblock_migratetype_state_test_failure_count());

	if (original)
		set_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	else
		clear_pfnblock_bit(fixture.page, fixture.pfn, PB_compact_skip);
	pageblock_fixture_exit(&fixture);
}
#endif

static int pageblock_worker(void *data)
{
	struct pageblock_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < PAGEBLOCK_TEST_ITERATIONS;
	     iteration++) {
		int migratetype;

		migratetype =
			get_pfnblock_migratetype(worker->page, worker->pfn);
		if (migratetype < 0 || migratetype >= MIGRATE_TYPES)
			atomic_inc(&worker->errors);
		get_pfnblock_bit(worker->page, worker->pfn, PB_compact_skip);
	}

	complete(&worker->done);
	return 0;
}

static void pageblock_test_concurrent(struct kunit *test)
{
	struct pageblock_worker workers[PAGEBLOCK_TEST_WORKERS];
	struct task_struct *tasks[PAGEBLOCK_TEST_WORKERS];
	struct pageblock_fixture fixture;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent pageblock checks need two online CPUs");

	KUNIT_ASSERT_EQ(test, 0, pageblock_fixture_init(&fixture));
	memset(workers, 0, sizeof(workers));
	memset(tasks, 0, sizeof(tasks));
	for (index = 0; index < PAGEBLOCK_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].page = fixture.page;
		workers[index].pfn = fixture.pfn;
		tasks[index] = kthread_run(pageblock_worker, &workers[index],
					   "pageblock-state-%u", index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			unsigned int started = index;

			while (started) {
				started--;
				KUNIT_EXPECT_EQ(
					test, 0,
					kthread_stop_put(tasks[started]));
			}
			pageblock_fixture_exit(&fixture);
			KUNIT_FAIL(test, "failed to start worker %u", index);
			return;
		}
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < PAGEBLOCK_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].done;

		if (!wait_for_completion_timeout(done, PAGEBLOCK_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < PAGEBLOCK_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	pageblock_fixture_exit(&fixture);
}

static struct kunit_case pageblock_test_cases[] = {
	KUNIT_CASE(pageblock_test_access),
#ifdef CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE
	KUNIT_CASE(pageblock_test_policy),
	KUNIT_CASE(pageblock_test_set_type),
	KUNIT_CASE(pageblock_test_decode_merge),
	KUNIT_CASE(pageblock_test_failure_injection),
#endif
	KUNIT_CASE(pageblock_test_concurrent),
	{}
};

static struct kunit_suite pageblock_test_suite = {
	.name = "pageblock_migratetype_state",
	.test_cases = pageblock_test_cases,
};

kunit_test_suite(pageblock_test_suite);

MODULE_DESCRIPTION("KUnit tests for pageblock migratetype state");
MODULE_LICENSE("GPL");
