// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of compaction state.
 */

#include <kunit/test.h>

#include <linux/compaction.h>
#include <linux/compaction-state-rust.h>
#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/topology.h>

#define CS_WORKERS 4
#define CS_ITERATIONS 8
#define CS_WORK_TIMEOUT (10 * HZ)

enum cs_entry {
	CS_TRY_COMPACT = RUST_COMPACTION_ENTRY_TRY_TO_COMPACT,
	CS_RESET_ISOLATION = RUST_COMPACTION_ENTRY_RESET_ISOLATION,
	CS_SUITABLE = RUST_COMPACTION_ENTRY_SUITABLE,
	CS_DEFER_RESET = RUST_COMPACTION_ENTRY_DEFER_RESET,
	CS_ZONELIST_SUITABLE = RUST_COMPACTION_ENTRY_ZONELIST_SUITABLE,
	CS_WAKEUP_KCOMPACTD = RUST_COMPACTION_ENTRY_WAKEUP_KCOMPACTD,
	CS_KCOMPACTD_RUN = RUST_COMPACTION_ENTRY_KCOMPACTD_RUN,
	CS_KCOMPACTD_STOP = RUST_COMPACTION_ENTRY_KCOMPACTD_STOP,
};

struct cs_fixture {
	int nid;
	pg_data_t *pgdat;
	struct zone *zone;
};

struct cs_zone_snapshot {
	int considered;
	int defer_shift;
	int order_failed;
	unsigned long init_migrate_pfn;
	unsigned long init_free_pfn;
	unsigned long cached_migrate_pfn[2];
	unsigned long cached_free_pfn;
	bool blockskip_flush;
};

struct cs_worker {
	const struct cs_fixture *fixture;
	unsigned int error;
	struct completion done;
};

static u32 cs_count(u32 entry, u32 stage)
{
	return rust_compaction_state_test_count(entry, stage);
}

static struct cs_fixture cs_fixture(struct kunit *test)
{
	struct cs_fixture fixture;
	unsigned int index;

	fixture.nid = numa_node_id();
	fixture.pgdat = NODE_DATA(fixture.nid);
	KUNIT_ASSERT_NOT_NULL(test, fixture.pgdat);
	fixture.zone = NULL;

	for (index = 0; index < MAX_NR_ZONES; index++) {
		struct zone *zone = &fixture.pgdat->node_zones[index];

		if (!populated_zone(zone))
			continue;

		if (!fixture.zone || index <= ZONE_NORMAL)
			fixture.zone = zone;
	}

	KUNIT_ASSERT_NOT_NULL(test, fixture.zone);
	return fixture;
}

static struct cs_zone_snapshot cs_save_zone(const struct zone *zone)
{
	struct cs_zone_snapshot snapshot;

	snapshot.considered = zone->compact_considered;
	snapshot.defer_shift = zone->compact_defer_shift;
	snapshot.order_failed = zone->compact_order_failed;
	snapshot.init_migrate_pfn = zone->compact_init_migrate_pfn;
	snapshot.init_free_pfn = zone->compact_init_free_pfn;
	snapshot.cached_migrate_pfn[0] = zone->compact_cached_migrate_pfn[0];
	snapshot.cached_migrate_pfn[1] = zone->compact_cached_migrate_pfn[1];
	snapshot.cached_free_pfn = zone->compact_cached_free_pfn;
	snapshot.blockskip_flush = zone->compact_blockskip_flush;
	return snapshot;
}

static void cs_restore_zone(struct zone *zone,
			    const struct cs_zone_snapshot *snapshot)
{
	zone->compact_considered = snapshot->considered;
	zone->compact_defer_shift = snapshot->defer_shift;
	zone->compact_order_failed = snapshot->order_failed;
	zone->compact_init_migrate_pfn = snapshot->init_migrate_pfn;
	zone->compact_init_free_pfn = snapshot->init_free_pfn;
	zone->compact_cached_migrate_pfn[0] = snapshot->cached_migrate_pfn[0];
	zone->compact_cached_migrate_pfn[1] = snapshot->cached_migrate_pfn[1];
	zone->compact_cached_free_pfn = snapshot->cached_free_pfn;
	zone->compact_blockskip_flush = snapshot->blockskip_flush;
}

static s64 cs_run(const struct cs_fixture *fixture, u32 entry,
		  bool alloc_success)
{
	return rust_compaction_state_test_run(entry, fixture->nid,
					      fixture->pgdat, fixture->zone, 2,
					      GFP_KERNEL, 0, ZONE_NORMAL,
					      alloc_success);
}

static void cs_policy(struct kunit *test)
{
	struct cs_zone_snapshot snapshot;
	struct cs_fixture fixture;

	fixture = cs_fixture(test);
	snapshot = cs_save_zone(fixture.zone);
	KUNIT_EXPECT_TRUE(test, rust_compaction_state_test_policy());

	fixture.zone->compact_considered = 0;
	fixture.zone->compact_defer_shift = 0;
	fixture.zone->compact_order_failed = -1;
	compaction_defer_reset(fixture.zone, 3, true);
	KUNIT_EXPECT_EQ(test, 0, fixture.zone->compact_considered);
	KUNIT_EXPECT_EQ(test, 0, fixture.zone->compact_defer_shift);
	KUNIT_EXPECT_EQ(test, 4, fixture.zone->compact_order_failed);

	fixture.zone->compact_considered = 7;
	fixture.zone->compact_defer_shift = 3;
	compaction_defer_reset(fixture.zone, 2, false);
	KUNIT_EXPECT_EQ(test, 7, fixture.zone->compact_considered);
	KUNIT_EXPECT_EQ(test, 3, fixture.zone->compact_defer_shift);
	KUNIT_EXPECT_EQ(test, 4, fixture.zone->compact_order_failed);

	compaction_defer_reset(fixture.zone, 4, false);
	KUNIT_EXPECT_EQ(test, 7, fixture.zone->compact_considered);
	KUNIT_EXPECT_EQ(test, 3, fixture.zone->compact_defer_shift);
	KUNIT_EXPECT_EQ(test, 5, fixture.zone->compact_order_failed);
	KUNIT_EXPECT_TRUE(test, rust_compaction_state_test_task_state_clear());

	cs_restore_zone(fixture.zone, &snapshot);
}

static void cs_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		CS_TRY_COMPACT,	  CS_RESET_ISOLATION,	CS_SUITABLE,
		CS_DEFER_RESET,	  CS_ZONELIST_SUITABLE, CS_WAKEUP_KCOMPACTD,
		CS_KCOMPACTD_RUN, CS_KCOMPACTD_STOP,
	};
	struct cs_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	fixture = cs_fixture(test);
	rust_compaction_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = cs_count(entries[index], RUST_COMPACTION_STAGE_ENTRY);
		fail_before = rust_compaction_state_test_failures();
		rust_compaction_state_test_fail_next(entries[index]);
		ret = cs_run(&fixture, entries[index], false);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_compaction_state_test_failures());
		KUNIT_EXPECT_TRUE(
			test, rust_compaction_state_test_task_state_clear());
	}
}

static void cs_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		CS_TRY_COMPACT,	  CS_RESET_ISOLATION,	CS_SUITABLE,
		CS_DEFER_RESET,	  CS_ZONELIST_SUITABLE, CS_WAKEUP_KCOMPACTD,
		CS_KCOMPACTD_RUN, CS_KCOMPACTD_STOP,
	};
	struct cs_zone_snapshot snapshot;
	struct cs_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	struct task_struct *task_before;
	int order_before;
	int highest_before;
	u32 complete_before;
	u32 entry_before;
	u32 rollback_before;
	s64 ret;

	fixture = cs_fixture(test);
	rust_compaction_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		snapshot = cs_save_zone(fixture.zone);
		order_before = fixture.pgdat->kcompactd_max_order;
		highest_before = fixture.pgdat->kcompactd_highest_zoneidx;
		task_before = fixture.pgdat->kcompactd;
		entry_before =
			cs_count(entries[index], RUST_COMPACTION_STAGE_ENTRY);
		rollback_before = cs_count(entries[index],
					   RUST_COMPACTION_STAGE_ROLLBACK);
		complete_before = cs_count(entries[index],
					   RUST_COMPACTION_STAGE_COMPLETE);
		fail_before = rust_compaction_state_test_failures();

		rust_compaction_state_test_fail_stage(
			entries[index], RUST_COMPACTION_STAGE_PROGRESS);
		ret = cs_run(&fixture, entries[index], false);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_compaction_state_test_failures());
		KUNIT_EXPECT_EQ(test, order_before,
				fixture.pgdat->kcompactd_max_order);
		KUNIT_EXPECT_EQ(test, highest_before,
				fixture.pgdat->kcompactd_highest_zoneidx);
		KUNIT_EXPECT_PTR_EQ(test, task_before,
				    fixture.pgdat->kcompactd);

		ret = cs_run(&fixture, entries[index], true);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				cs_count(entries[index],
					 RUST_COMPACTION_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(
			test, rust_compaction_state_test_task_state_clear());
		KUNIT_EXPECT_PTR_EQ(test, task_before,
				    fixture.pgdat->kcompactd);

		cs_restore_zone(fixture.zone, &snapshot);
		fixture.pgdat->kcompactd_max_order = order_before;
		fixture.pgdat->kcompactd_highest_zoneidx = highest_before;
		fixture.pgdat->kcompactd = task_before;
	}
}

static int cs_worker_fn(void *data)
{
	struct cs_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < CS_ITERATIONS; iteration++) {
		ret = cs_run(worker->fixture, CS_SUITABLE, false);
		if (ret < 0) {
			worker->error = -EIO;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void cs_concurrent(struct kunit *test)
{
	struct cs_fixture fixture;
	struct cs_worker workers[CS_WORKERS];
	struct task_struct *tasks[CS_WORKERS];
	unsigned long timeout;
	unsigned int index;

	fixture = cs_fixture(test);
	rust_compaction_state_test_reset();

	for (index = 0; index < CS_WORKERS; index++) {
		workers[index].fixture = &fixture;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(cs_worker_fn, &workers[index],
					   "compaction-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < CS_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      CS_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, CS_WORKERS * CS_ITERATIONS,
			cs_count(CS_SUITABLE, RUST_COMPACTION_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, CS_WORKERS * CS_ITERATIONS,
			cs_count(CS_SUITABLE, RUST_COMPACTION_STAGE_ENTRY));
	KUNIT_EXPECT_TRUE(test, rust_compaction_state_test_task_state_clear());
}

/* clang-format off */
static struct kunit_case cs_test_cases[] = {
	KUNIT_CASE(cs_policy), KUNIT_CASE(cs_entry_failure_matrix),
	KUNIT_CASE(cs_rollback_and_retry), KUNIT_CASE(cs_concurrent),
	{}
};

/* clang-format on */

static struct kunit_suite cs_test_suite = {
	.name = "compaction-state",
	.test_cases = cs_test_cases,
};

kunit_test_suite(cs_test_suite);
MODULE_DESCRIPTION("KUnit tests for native compaction state");
MODULE_LICENSE("GPL");
