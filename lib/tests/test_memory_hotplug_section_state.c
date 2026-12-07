// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/memory.h>
#include <linux/memory_hotplug.h>
#include <linux/memory-hotplug-section-state-rust.h>
#include <linux/mm.h>
#include <linux/mmzone.h>
#include <linux/page-isolation.h>
#include <linux/pfn.h>
#include <linux/sched.h>

#include "../mm/page_alloc.h"

#define MHS_TEST_TIMEOUT (30 * HZ)
#define MHS_TEST_WORKERS 4
#define MHS_TEST_ITERATIONS 128
#define MHS_TEST_ISOLATION_BLOCKS 3
#define MHS_TEST_ACTIVE_ISOLATION_BLOCKS 128

struct mhs_test_worker {
	struct completion done;
	struct page *page;
	struct memory_group group;
	atomic_t errors;
};

static void mhs_test_reset(void)
{
#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE
	rust_mhs_test_reset();
#endif
}

static void mhs_expect_count(struct kunit *test, unsigned int stage,
			     unsigned int minimum)
{
#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE
	KUNIT_EXPECT_GE(test, rust_mhs_test_count(stage), minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static unsigned long mhs_section_pfn(struct page *page)
{
	return section_nr_to_pfn(pfn_to_section_nr(page_to_pfn(page)));
}

static bool mhs_pageblock_online(unsigned long start_pfn, unsigned long end_pfn)
{
	unsigned long pfn;

	for (pfn = start_pfn; pfn < end_pfn; pfn++) {
		if (!pfn_to_online_page(pfn))
			return false;
	}
	return true;
}

#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE
static bool mhs_find_dry_run_range(unsigned long hint, unsigned long *start,
				   unsigned long *end)
{
	unsigned long pfn;

	for (pfn = pageblock_start_pfn(hint); pfn < max_pfn;
	     pfn += pageblock_nr_pages) {
		unsigned long range_end =
			pfn + MHS_TEST_ISOLATION_BLOCKS * pageblock_nr_pages;
		unsigned int block;
		bool valid = true;

		if (range_end < pfn || range_end > max_pfn)
			break;
		for (block = 0; block < MHS_TEST_ISOLATION_BLOCKS; block++) {
			if (!pfn_valid(pfn + block * pageblock_nr_pages)) {
				valid = false;
				break;
			}
		}
		if (!valid)
			continue;
		*start = pfn;
		*end = range_end;
		return true;
	}

	return false;
}
#endif

static void mhs_test_section_flags(struct kunit *test)
{
	struct mem_section *section;
	unsigned long section_pfn;
	bool was_online;
	unsigned int expected_offline;
	unsigned int expected_online;
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	section_pfn = mhs_section_pfn(page);
	section = __pfn_to_section(section_pfn);
	was_online = online_section(section);
	expected_online = was_online ? 2 : 1;
	expected_offline = was_online ? 1 : 2;

	mhs_test_reset();
	mem_hotplug_begin();
	preempt_disable();
	offline_mem_sections(section_pfn, section_pfn + PAGES_PER_SECTION);
	KUNIT_EXPECT_FALSE(test, online_section(section));
	online_mem_sections(section_pfn, section_pfn + PAGES_PER_SECTION);
	KUNIT_EXPECT_TRUE(test, online_section(section));
	preempt_enable();
	if (was_online)
		online_mem_sections(section_pfn,
				    section_pfn + PAGES_PER_SECTION);
	else
		offline_mem_sections(section_pfn,
				     section_pfn + PAGES_PER_SECTION);
	mem_hotplug_done();

	mhs_expect_count(test, RUST_MHS_STAGE_SECTION_ONLINE_ENTRY,
			 expected_online);
	mhs_expect_count(test, RUST_MHS_STAGE_SECTION_OFFLINE_ENTRY,
			 expected_offline);
	__free_pages(page, 0);
}

static void mhs_test_present_accounting(struct kunit *test)
{
	struct memory_group group = {};
	unsigned long group_before;
	unsigned long node_before;
	unsigned long zone_before;
	unsigned long early_before = 0;
	struct zone *zone;
	struct page *page;
	bool movable;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	zone = page_zone(page);
	movable = zone_idx(zone) == ZONE_MOVABLE;
	if (early_section(__pfn_to_section(page_to_pfn(page))))
		early_before = zone->present_early_pages;
	zone_before = zone->present_pages;
	node_before = zone->zone_pgdat->node_present_pages;

	mhs_test_reset();
	mem_hotplug_begin();
	adjust_present_page_count(page, &group, 1);
	if (early_section(__pfn_to_section(page_to_pfn(page))))
		KUNIT_EXPECT_EQ(test, early_before + 1,
				zone->present_early_pages);
	KUNIT_EXPECT_EQ(test, zone_before + 1, zone->present_pages);
	KUNIT_EXPECT_EQ(test, node_before + 1,
			zone->zone_pgdat->node_present_pages);
	group_before = movable ? group.present_movable_pages :
				 group.present_kernel_pages;
	KUNIT_EXPECT_EQ(test, 1UL, group_before);

	adjust_present_page_count(page, &group, -1);
	KUNIT_EXPECT_EQ(test, zone_before, zone->present_pages);
	KUNIT_EXPECT_EQ(test, node_before,
			zone->zone_pgdat->node_present_pages);
	KUNIT_EXPECT_EQ(test, 0UL,
			movable ? group.present_movable_pages :
				  group.present_kernel_pages);
	mem_hotplug_done();

	mhs_expect_count(test, RUST_MHS_STAGE_PRESENT_ENTRY, 2);
	mhs_expect_count(test, RUST_MHS_STAGE_PRESENT_ZONE, 2);
	__free_pages(page, 0);
}

static void mhs_test_isolation_negative(struct kunit *test)
{
	unsigned long start_pfn;
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	start_pfn = pageblock_start_pfn(page_to_pfn(page));
	KUNIT_ASSERT_FALSE(test,
			   is_migrate_isolate_page(pfn_to_page(start_pfn)));

	mhs_test_reset();
	mem_hotplug_begin();
	undo_isolate_page_range(start_pfn, start_pfn + pageblock_nr_pages);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			test_pages_isolated(start_pfn,
					    start_pfn + pageblock_nr_pages,
					    PB_ISOLATE_MODE_MEM_OFFLINE));
	mem_hotplug_done();

	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_ENTRY, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_TEST_ENTRY, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_TEST_BUSY, 1);
	__free_pages(page, 0);
}

static void mhs_test_isolation_lifecycle(struct kunit *test)
{
	unsigned long start_pfn;
	unsigned long end_pfn;
	unsigned int attempts;
	bool tested = false;
	struct page *anchor;

	anchor = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, anchor);
	start_pfn = pageblock_align(page_to_pfn(anchor) + 1);

	mhs_test_reset();
	mem_hotplug_begin();
	for (attempts = 0; attempts < MHS_TEST_ACTIVE_ISOLATION_BLOCKS;
	     attempts++, start_pfn += pageblock_nr_pages) {
		end_pfn = start_pfn + pageblock_nr_pages;
		if (end_pfn < start_pfn || end_pfn > max_pfn)
			break;
		if (!mhs_pageblock_online(start_pfn, end_pfn))
			continue;
		if (start_isolate_page_range(start_pfn, end_pfn,
					     PB_ISOLATE_MODE_MEM_OFFLINE))
			continue;
		KUNIT_EXPECT_TRUE(
			test, is_migrate_isolate_page(pfn_to_page(start_pfn)));
		drain_all_pages(NULL);
		if (test_pages_isolated(start_pfn, end_pfn,
					PB_ISOLATE_MODE_MEM_OFFLINE)) {
			undo_isolate_page_range(start_pfn, end_pfn);
			continue;
		}
		KUNIT_EXPECT_TRUE(
			test, is_migrate_isolate_page(pfn_to_page(start_pfn)));
		undo_isolate_page_range(start_pfn, end_pfn);
		KUNIT_EXPECT_FALSE(
			test, is_migrate_isolate_page(pfn_to_page(start_pfn)));
		tested = true;
		break;
	}

	if (!tested) {
		mem_hotplug_done();
		mhs_test_reset();
		__free_pages(anchor, 0);
		KUNIT_FAIL(test, "failed to validate an online pageblock");
		return;
	}

	mem_hotplug_done();

	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_FIRST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_LAST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_ENTRY, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_UNSET, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_TEST_ENTRY, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_TEST_ISOLATE, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_TEST_SCAN, 1);
	mhs_test_reset();
	__free_pages(anchor, 0);
}

#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE
static void mhs_test_taint(struct kunit *test)
{
	unsigned long old_map;
	unsigned long pfn;
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	pfn = mhs_section_pfn(page);
	old_map = rust_mhs_test_section_map_get(pfn);

	mhs_test_reset();
	mem_hotplug_begin();
	section_taint_zone_device(pfn);
#ifdef CONFIG_ZONE_DEVICE
	KUNIT_EXPECT_EQ(test, old_map | SECTION_TAINT_ZONE_DEVICE,
			rust_mhs_test_section_map_get(pfn));
#else
	KUNIT_EXPECT_EQ(test, old_map, rust_mhs_test_section_map_get(pfn));
#endif
	rust_mhs_test_section_map_set(pfn, old_map);
	mem_hotplug_done();

	mhs_expect_count(test, RUST_MHS_STAGE_TAINT_ENTRY, 1);
	__free_pages(page, 0);
}

static void mhs_test_isolation_orchestration(struct kunit *test)
{
	unsigned long start_pfn;
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	start_pfn = pageblock_start_pfn(page_to_pfn(page));

	mhs_test_reset();
	mem_hotplug_begin();
	rust_mhs_test_set_dry_run(true);
	rust_mhs_test_fail_next(RUST_MHS_STAGE_ISOLATE_LAST);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			start_isolate_page_range(start_pfn,
						 start_pfn + pageblock_nr_pages,
						 PB_ISOLATE_MODE_MEM_OFFLINE));
	KUNIT_EXPECT_EQ(test, 1U, rust_mhs_test_failure_count());
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_FIRST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_LAST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_ROLLBACK, 1);

	mhs_test_reset();
	rust_mhs_test_set_dry_run(true);
	KUNIT_EXPECT_EQ(test, 0,
			start_isolate_page_range(start_pfn,
						 start_pfn + pageblock_nr_pages,
						 PB_ISOLATE_MODE_MEM_OFFLINE));
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_FIRST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_LAST, 1);
	undo_isolate_page_range(start_pfn, start_pfn + pageblock_nr_pages);
	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_ENTRY, 1);
	rust_mhs_test_set_dry_run(false);
	mem_hotplug_done();

	mhs_test_reset();
	__free_pages(page, 0);
}

static void mhs_test_isolation_middle_rollback(struct kunit *test)
{
	unsigned long start_pfn;
	unsigned long end_pfn;
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_ASSERT_TRUE(test, mhs_find_dry_run_range(page_to_pfn(page),
						       &start_pfn, &end_pfn));

	mhs_test_reset();
	mem_hotplug_begin();
	rust_mhs_test_set_dry_run(true);
	rust_mhs_test_fail_next(RUST_MHS_STAGE_ISOLATE_MIDDLE);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			start_isolate_page_range(start_pfn, end_pfn,
						 PB_ISOLATE_MODE_MEM_OFFLINE));
	KUNIT_EXPECT_EQ(test, 1U, rust_mhs_test_failure_count());
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_FIRST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_MIDDLE, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_LAST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_ROLLBACK, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_ENTRY, 1);

	mhs_test_reset();
	rust_mhs_test_set_dry_run(true);
	KUNIT_EXPECT_EQ(test, 0,
			start_isolate_page_range(start_pfn, end_pfn,
						 PB_ISOLATE_MODE_MEM_OFFLINE));
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_FIRST, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_MIDDLE, 1);
	mhs_expect_count(test, RUST_MHS_STAGE_ISOLATE_LAST, 1);
	undo_isolate_page_range(start_pfn, end_pfn);
	mhs_expect_count(test, RUST_MHS_STAGE_UNDO_ENTRY, 1);
	rust_mhs_test_set_dry_run(false);
	mem_hotplug_done();

	mhs_test_reset();
	__free_pages(page, 0);
}
#endif

static int mhs_test_worker(void *data)
{
	struct mhs_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < MHS_TEST_ITERATIONS; iteration++) {
		mem_hotplug_begin();
		adjust_present_page_count(worker->page, &worker->group, 1);
		if (READ_ONCE(worker->group.present_kernel_pages) +
			    READ_ONCE(worker->group.present_movable_pages) !=
		    1) {
			atomic_inc(&worker->errors);
			mem_hotplug_done();
			break;
		}
		adjust_present_page_count(worker->page, &worker->group, -1);
		if (READ_ONCE(worker->group.present_kernel_pages) +
			    READ_ONCE(worker->group.present_movable_pages) !=
		    0)
			atomic_inc(&worker->errors);
		mem_hotplug_done();
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void mhs_test_concurrent(struct kunit *test)
{
	struct mhs_test_worker workers[MHS_TEST_WORKERS] = {};
	struct task_struct *tasks[MHS_TEST_WORKERS] = {};
	struct page *page;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent accounting checks need two CPUs");

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	for (index = 0; index < MHS_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		workers[index].page = page;
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(mhs_test_worker, &workers[index],
					   "mhs-section-%u", index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			unsigned int started = index;

			while (started) {
				int stop_result;

				started--;
				stop_result = kthread_stop_put(tasks[started]);
				KUNIT_EXPECT_EQ(test, 0, stop_result);
			}
			__free_pages(page, 0);
			KUNIT_FAIL(test, "failed to start worker %u", index);
			return;
		}
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < MHS_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 MHS_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < MHS_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	__free_pages(page, 0);
}

static struct kunit_case mhs_test_cases[] = {
	KUNIT_CASE(mhs_test_section_flags),
	KUNIT_CASE(mhs_test_present_accounting),
	KUNIT_CASE(mhs_test_isolation_negative),
	KUNIT_CASE(mhs_test_isolation_lifecycle),
#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE
	KUNIT_CASE(mhs_test_taint),
	KUNIT_CASE(mhs_test_isolation_orchestration),
	KUNIT_CASE(mhs_test_isolation_middle_rollback),
#endif
	KUNIT_CASE(mhs_test_concurrent),
	{}
};

static struct kunit_suite mhs_test_suite = {
	.name = "memory_hotplug_section_state",
	.test_cases = mhs_test_cases,
};

kunit_test_suite(mhs_test_suite);

MODULE_DESCRIPTION("KUnit tests for memory-hotplug section state");
MODULE_LICENSE("GPL");
