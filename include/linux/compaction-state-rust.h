/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_COMPACTION_STATE_RUST_H
#define _LINUX_COMPACTION_STATE_RUST_H

#include <linux/compaction.h>
#include <linux/gfp.h>
#include <linux/migrate_mode.h>
#include <linux/mmzone.h>
#include <linux/swap.h>
#include <linux/types.h>

struct alloc_context;
struct capture_control;
struct compact_control;
struct node;
struct page;
struct task_struct;

#ifdef CONFIG_RUST_COMPACTION_STATE

enum {
	RUST_COMPACTION_NOT_SUITABLE_ZONE = COMPACT_NOT_SUITABLE_ZONE,
	RUST_COMPACTION_SKIPPED = COMPACT_SKIPPED,
	RUST_COMPACTION_DEFERRED = COMPACT_DEFERRED,
	RUST_COMPACTION_NO_SUITABLE_PAGE = COMPACT_NO_SUITABLE_PAGE,
	RUST_COMPACTION_CONTINUE = COMPACT_CONTINUE,
	RUST_COMPACTION_COMPLETE = COMPACT_COMPLETE,
	RUST_COMPACTION_PARTIAL_SKIPPED = COMPACT_PARTIAL_SKIPPED,
	RUST_COMPACTION_CONTENDED = COMPACT_CONTENDED,
	RUST_COMPACTION_SUCCESS = COMPACT_SUCCESS,
	RUST_COMPACTION_PRIO_SYNC_FULL = COMPACT_PRIO_SYNC_FULL,
	RUST_COMPACTION_PRIO_SYNC_LIGHT = COMPACT_PRIO_SYNC_LIGHT,
	RUST_COMPACTION_PRIO_ASYNC = COMPACT_PRIO_ASYNC,
	RUST_COMPACTION_MIGRATE_ASYNC = MIGRATE_ASYNC,
	RUST_COMPACTION_MIGRATE_SYNC_LIGHT = MIGRATE_SYNC_LIGHT,
	RUST_COMPACTION_MIGRATE_SYNC = MIGRATE_SYNC,
	RUST_COMPACTION_NR_PAGE_ORDERS = NR_PAGE_ORDERS,
	RUST_COMPACTION_MAX_NR_ZONES = MAX_NR_ZONES,
	RUST_COMPACTION_PAGE_ALLOC_COSTLY_ORDER = PAGE_ALLOC_COSTLY_ORDER,
	RUST_COMPACTION_COMPACT_MAX_DEFER_SHIFT = 6,
	RUST_COMPACTION_HPAGE_FRAG_CHECK_INTERVAL_MSEC = 500,
	RUST_COMPACTION_GFP_KERNEL = GFP_KERNEL,
	RUST_COMPACTION_NR_FREE_PAGES = NR_FREE_PAGES,
	RUST_COMPACTION_NR_FREE_PAGES_BLOCKS = NR_FREE_PAGES_BLOCKS,
};

typedef int (*rust_compaction_thread_fn)(void *);
typedef bool (*rust_compaction_wait_condition)(void *);

int rust_compaction_compact_node(pg_data_t *pgdat, bool proactive);

int rust_helper_compaction_hpage_order(void);
unsigned int rust_helper_compaction_alloc_wmark_min(void);
unsigned int rust_helper_compaction_alloc_wmark_high(void);
unsigned int rust_helper_compaction_alloc_wmark_mask(void);
unsigned int rust_helper_compaction_alloc_cma(void);
long rust_helper_compaction_max_schedule_timeout(void);
unsigned long rust_helper_compaction_msecs_to_jiffies(unsigned int msecs);
unsigned long rust_helper_compaction_compact_gap(int order);
unsigned long rust_helper_compaction_mul_div(unsigned long value,
					     unsigned long factor,
					     unsigned long divisor);

struct zone *rust_helper_compaction_zone_at(pg_data_t *pgdat, int index);
bool rust_helper_compaction_populated_zone(struct zone *zone);
unsigned long rust_helper_compaction_zone_start_pfn(struct zone *zone);
unsigned long rust_helper_compaction_zone_end_pfn(struct zone *zone);
pg_data_t *rust_helper_compaction_zone_pgdat(struct zone *zone);
int rust_helper_compaction_pgdat_nr_zones(pg_data_t *pgdat);
int rust_helper_compaction_pgdat_id(pg_data_t *pgdat);
unsigned long rust_helper_compaction_zone_present_pages(struct zone *zone);
unsigned long rust_helper_compaction_node_present_pages(pg_data_t *pgdat);
unsigned long rust_helper_compaction_min_wmark_pages(struct zone *zone);
unsigned long rust_helper_compaction_low_wmark_pages(struct zone *zone);
unsigned long rust_helper_compaction_high_wmark_pages(struct zone *zone);
unsigned long rust_helper_compaction_wmark_pages(struct zone *zone,
						 unsigned int alloc_flags);
bool rust_helper_compaction_zone_watermark_ok(struct zone *zone, int order,
					      unsigned long mark,
					      int highest_zoneidx,
					      unsigned int alloc_flags,
					      unsigned long free_pages);
unsigned long rust_helper_compaction_zone_page_state(struct zone *zone,
						     int item);
unsigned long rust_helper_compaction_zone_page_state_snapshot(struct zone *zone,
							      int item);
unsigned long rust_helper_compaction_zone_reclaimable_pages(struct zone *zone);
bool rust_helper_compaction_defrag_mode(void);
bool rust_helper_compaction_cpuset_zone_allowed(struct zone *zone,
						unsigned int alloc_flags,
						gfp_t gfp_mask);
bool rust_helper_compaction_kswapd_running(pg_data_t *pgdat);
struct zone *
rust_helper_compaction_zonelist_zone(const struct alloc_context *ac,
				     unsigned int position);
int rust_helper_compaction_alloc_context_highest(const struct alloc_context *ac);
bool rust_helper_compaction_gfp_allowed(gfp_t gfp_mask);
int rust_helper_compaction_gfp_migratetype(gfp_t gfp_mask);
bool rust_helper_compaction_need_resched(void);
bool rust_helper_compaction_fatal_signal_pending(void);
bool rust_helper_compaction_free_area_suitable(struct zone *zone, int order,
					       int migratetype);
int rust_helper_compaction_fragmentation_index(struct zone *zone, int order);
unsigned int rust_helper_compaction_extfrag_for_order(struct zone *zone,
						      unsigned int order);
int rust_helper_compaction_extfrag_threshold(void);
unsigned int rust_helper_compaction_proactiveness(void);

int rust_helper_compaction_compact_considered(struct zone *zone);
void rust_helper_compaction_set_compact_considered(struct zone *zone,
						   int value);
int rust_helper_compaction_compact_defer_shift(struct zone *zone);
void rust_helper_compaction_set_compact_defer_shift(struct zone *zone,
						    int value);
int rust_helper_compaction_compact_order_failed(struct zone *zone);
void rust_helper_compaction_set_compact_order_failed(struct zone *zone,
						     int value);
unsigned long rust_helper_compaction_cached_migrate(struct zone *zone,
						    bool sync);
void rust_helper_compaction_set_cached_migrate(struct zone *zone, bool sync,
					       unsigned long pfn);
unsigned long rust_helper_compaction_cached_free(struct zone *zone);
void rust_helper_compaction_set_cached_free(struct zone *zone,
					    unsigned long pfn);
unsigned long rust_helper_compaction_init_migrate(struct zone *zone);
bool rust_helper_compaction_blockskip_flush(struct zone *zone);
void rust_helper_compaction_set_blockskip_flush(struct zone *zone, bool flush);
void rust_helper_compaction_reset_zone_isolation(struct zone *zone);
void rust_helper_compaction_reset_cached_positions(struct zone *zone);
void rust_helper_compaction_trace_defer(struct zone *zone, int order);
void rust_helper_compaction_trace_deferred(struct zone *zone, int order);
void rust_helper_compaction_trace_defer_reset(struct zone *zone, int order);

void rust_helper_compaction_control_init(
	struct compact_control *cc, struct zone *zone, int order,
	int search_order, gfp_t gfp_mask, int mode, unsigned int alloc_flags,
	int highest_zoneidx, bool direct_compaction, bool proactive_compaction,
	bool whole_zone, bool ignore_skip_hint, bool ignore_block_suitable,
	bool alloc_contig);
void rust_helper_compaction_prepare_scan(struct compact_control *cc,
					 struct zone *zone, int migratetype);
struct zone *
rust_helper_compaction_control_zone(const struct compact_control *cc);
void rust_helper_compaction_set_control_zone(struct compact_control *cc,
					     struct zone *zone);
int rust_helper_compaction_control_order(const struct compact_control *cc);
int rust_helper_compaction_control_mode(const struct compact_control *cc);
gfp_t rust_helper_compaction_control_gfp(const struct compact_control *cc);
unsigned int
rust_helper_compaction_control_alloc_flags(const struct compact_control *cc);
int rust_helper_compaction_control_highest(const struct compact_control *cc);
bool rust_helper_compaction_control_direct(const struct compact_control *cc);
bool rust_helper_compaction_control_ignore_skip(
	const struct compact_control *cc);
bool rust_helper_compaction_control_proactive(const struct compact_control *cc);
bool rust_helper_compaction_control_whole(const struct compact_control *cc);
void rust_helper_compaction_set_control_whole(struct compact_control *cc,
					      bool whole);
bool rust_helper_compaction_control_finish(const struct compact_control *cc);
void rust_helper_compaction_set_control_finish(struct compact_control *cc,
					       bool finish);
bool rust_helper_compaction_control_contended(const struct compact_control *cc);
unsigned int
rust_helper_compaction_control_nr_migrate(const struct compact_control *cc);
void rust_helper_compaction_set_control_nr_migrate(struct compact_control *cc,
						   unsigned int value);
unsigned int
rust_helper_compaction_control_nr_free(const struct compact_control *cc);
void rust_helper_compaction_set_control_nr_free(struct compact_control *cc,
						unsigned int value);
unsigned long
rust_helper_compaction_control_migrate_pfn(const struct compact_control *cc);
void rust_helper_compaction_set_control_migrate_pfn(struct compact_control *cc,
						    unsigned long value);
void rust_helper_compaction_set_control_free_pfn(struct compact_control *cc,
						 unsigned long value);
unsigned long
rust_helper_compaction_control_total_migrate(const struct compact_control *cc);
unsigned long
rust_helper_compaction_control_total_free(const struct compact_control *cc);
void rust_helper_compaction_set_control_fast_start(struct compact_control *cc,
						   unsigned long pfn);
int rust_helper_compaction_control_migratetype(const struct compact_control *cc);
bool rust_helper_compaction_control_migrate_empty(
	const struct compact_control *cc);

bool rust_helper_compaction_scanners_met(const struct compact_control *cc);
unsigned long rust_helper_compaction_pageblock_start(unsigned long pfn);
unsigned long rust_helper_compaction_block_start(unsigned long pfn, int order);
bool rust_helper_compaction_pageblock_aligned(unsigned long pfn);
int rust_helper_compaction_isolate_migrate(struct compact_control *cc);
int rust_helper_compaction_migrate_pages(struct compact_control *cc,
					 unsigned int *nr_succeeded);
void rust_helper_compaction_putback_pages(struct compact_control *cc);
unsigned long
rust_helper_compaction_release_free_pages(struct compact_control *cc);
void rust_helper_compaction_vm_bug_on(bool condition);
void rust_helper_compaction_trace_begin(struct compact_control *cc,
					unsigned long start_pfn,
					unsigned long end_pfn, bool sync);
void rust_helper_compaction_trace_end(struct compact_control *cc,
				      unsigned long start_pfn,
				      unsigned long end_pfn, bool sync,
				      int result);
void rust_helper_compaction_trace_migrate(unsigned int nr_migratepages,
					  unsigned int nr_succeeded);
void rust_helper_compaction_trace_finished(struct zone *zone, int order,
					   int result);
void rust_helper_compaction_trace_suitable(struct zone *zone, int order,
					   int result);
void rust_helper_compaction_trace_try(int order, gfp_t gfp_mask, int priority);
void rust_helper_compaction_lru_add_drain(void);
void rust_helper_compaction_lru_add_drain_zone(struct zone *zone);
void rust_helper_compaction_drain_all_pages(struct zone *zone);
void rust_helper_compaction_set_capture_zone(struct capture_control *capc,
					     struct zone *zone);
struct page *
rust_helper_compaction_capture_page(const struct capture_control *capc);
void rust_helper_compaction_count_migrate_scanned(unsigned long delta);
void rust_helper_compaction_count_free_scanned(unsigned long delta);
void rust_helper_compaction_count_kcompactd_wake(void);
void rust_helper_compaction_count_kcompactd_migrate(unsigned long delta);
void rust_helper_compaction_count_kcompactd_free(unsigned long delta);

int rust_helper_compaction_request_order(pg_data_t *pgdat);
void rust_helper_compaction_set_request_order(pg_data_t *pgdat, int order);
int rust_helper_compaction_request_highest(pg_data_t *pgdat);
void rust_helper_compaction_set_request_highest(pg_data_t *pgdat, int highest);
bool rust_helper_compaction_request_trigger(pg_data_t *pgdat);
void rust_helper_compaction_set_request_trigger(pg_data_t *pgdat, bool trigger);
struct task_struct *rust_helper_compaction_task(pg_data_t *pgdat);
void rust_helper_compaction_set_task(pg_data_t *pgdat,
				     struct task_struct *task);
pg_data_t *rust_helper_compaction_node_data(int nid);
struct task_struct *
rust_helper_compaction_create_task(pg_data_t *pgdat, int nid,
				   rust_compaction_thread_fn threadfn);
void rust_helper_compaction_wake_task(struct task_struct *task);
void rust_helper_compaction_stop_task(struct task_struct *task);
bool rust_helper_compaction_task_is_err(const struct task_struct *task);
void rust_helper_compaction_report_create_error(int nid,
						const struct task_struct *task);

void rust_helper_compaction_set_task_flags(void);
void rust_helper_compaction_clear_task_flags(void);
bool rust_helper_compaction_task_has_flags(void);
void rust_helper_compaction_set_freezable(void);
bool rust_helper_compaction_should_stop(void);
long rust_helper_compaction_wait_freezable(
	pg_data_t *pgdat, long timeout,
	rust_compaction_wait_condition condition, void *data);
bool rust_helper_compaction_wait_has_sleeper(pg_data_t *pgdat);
void rust_helper_compaction_wake_wait(pg_data_t *pgdat);
void rust_helper_compaction_psi_enter(unsigned long *flags);
void rust_helper_compaction_psi_leave(unsigned long *flags);
void rust_helper_compaction_trace_kcompactd_wake(int nid, int order,
						 int highest);
void rust_helper_compaction_trace_kcompactd_sleep(int nid);
void rust_helper_compaction_trace_wakeup_kcompactd(int nid, int order,
						   int highest);

#ifdef CONFIG_COMPACTION_STATE_KUNIT_TEST

#define RUST_COMPACTION_ENTRY_TRY_TO_COMPACT 1
#define RUST_COMPACTION_ENTRY_RESET_ISOLATION 2
#define RUST_COMPACTION_ENTRY_SUITABLE 3
#define RUST_COMPACTION_ENTRY_DEFER_RESET 4
#define RUST_COMPACTION_ENTRY_ZONELIST_SUITABLE 5
#define RUST_COMPACTION_ENTRY_WAKEUP_KCOMPACTD 6
#define RUST_COMPACTION_ENTRY_KCOMPACTD_RUN 7
#define RUST_COMPACTION_ENTRY_KCOMPACTD_STOP 8

#define RUST_COMPACTION_STAGE_ENTRY 0
#define RUST_COMPACTION_STAGE_PROGRESS 1
#define RUST_COMPACTION_STAGE_ROLLBACK 2
#define RUST_COMPACTION_STAGE_COMPLETE 3

void rust_compaction_state_test_reset(void);
void rust_compaction_state_test_fail_next(u32 entry);
void rust_compaction_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_compaction_state_test_failures(void);
u32 rust_compaction_state_test_count(u32 entry, u32 stage);
s64 rust_compaction_state_test_run(u32 entry, int nid, pg_data_t *pgdat,
				   struct zone *zone, int order, gfp_t gfp_mask,
				   int alloc_flags, int highest,
				   bool alloc_success);
bool rust_compaction_state_test_policy(void);
bool rust_compaction_state_test_task_state_clear(void);

#endif /* CONFIG_COMPACTION_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_COMPACTION_STATE */

#endif /* _LINUX_COMPACTION_STATE_RUST_H */
