/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DIRECT_RECLAIM_STATE_RUST_H
#define _LINUX_DIRECT_RECLAIM_STATE_RUST_H

#include <linux/gfp.h>
#include <linux/mmzone.h>
#include <linux/swap.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_DIRECT_RECLAIM_STATE

struct mem_cgroup;
struct scan_control;

enum {
	RUST_DIRECT_RECLAIM_SWAP_CLUSTER_MAX = SWAP_CLUSTER_MAX,
	RUST_DIRECT_RECLAIM_DEF_PRIORITY = DEF_PRIORITY,
	RUST_DIRECT_RECLAIM_PAGE_ALLOC_COSTLY_ORDER = PAGE_ALLOC_COSTLY_ORDER,
	RUST_DIRECT_RECLAIM_MAX_PAGE_ORDER = MAX_PAGE_ORDER,
	RUST_DIRECT_RECLAIM_ZONE_NORMAL = ZONE_NORMAL,
	RUST_DIRECT_RECLAIM_MAX_NR_ZONES = MAX_NR_ZONES,
	RUST_DIRECT_RECLAIM_GFP_HIGHMEM = __GFP_HIGHMEM,
	RUST_DIRECT_RECLAIM_GFP_FS = __GFP_FS,
	RUST_DIRECT_RECLAIM_DEACTIVATE_ANON = 1,
	RUST_DIRECT_RECLAIM_DEACTIVATE_FILE = 2,
	RUST_DIRECT_RECLAIM_STAT_NR_FREE_PAGES = NR_FREE_PAGES,
	RUST_DIRECT_RECLAIM_STAT_NR_LRU_BASE = NR_LRU_BASE,
	RUST_DIRECT_RECLAIM_STAT_NR_ACTIVE_ANON = NR_ACTIVE_ANON,
	RUST_DIRECT_RECLAIM_STAT_NR_ACTIVE_FILE = NR_ACTIVE_FILE,
	RUST_DIRECT_RECLAIM_STAT_NR_INACTIVE_ANON = NR_INACTIVE_ANON,
	RUST_DIRECT_RECLAIM_STAT_NR_INACTIVE_FILE = NR_INACTIVE_FILE,
	RUST_DIRECT_RECLAIM_STAT_PGROTATE_ANON = PGROTATE_ANON,
	RUST_DIRECT_RECLAIM_STAT_WORKINGSET_RESTORE_ANON =
		WORKINGSET_RESTORE_BASE,
	RUST_DIRECT_RECLAIM_STAT_NR_VMSCAN_WRITE = NR_VMSCAN_WRITE,
	RUST_DIRECT_RECLAIM_STAT_WORKINGSET_ACTIVATE_ANON =
		WORKINGSET_ACTIVATE_ANON,
	RUST_DIRECT_RECLAIM_STAT_WORKINGSET_ACTIVATE_FILE =
		WORKINGSET_ACTIVATE_FILE,
	RUST_DIRECT_RECLAIM_WORKINGSET_ANON = WORKINGSET_ANON,
	RUST_DIRECT_RECLAIM_WORKINGSET_FILE = WORKINGSET_FILE,
	RUST_DIRECT_RECLAIM_LRU_INACTIVE_ANON = LRU_INACTIVE_ANON,
	RUST_DIRECT_RECLAIM_LRU_ACTIVE_ANON = LRU_ACTIVE_ANON,
	RUST_DIRECT_RECLAIM_LRU_INACTIVE_FILE = LRU_INACTIVE_FILE,
	RUST_DIRECT_RECLAIM_LRU_ACTIVE_FILE = LRU_ACTIVE_FILE,
	RUST_DIRECT_RECLAIM_THROTTLE_WRITEBACK = VMSCAN_THROTTLE_WRITEBACK,
	RUST_DIRECT_RECLAIM_THROTTLE_NOPROGRESS = VMSCAN_THROTTLE_NOPROGRESS,
	RUST_DIRECT_RECLAIM_THROTTLE_CONGESTED = VMSCAN_THROTTLE_CONGESTED,
};

enum {
	RUST_DIRECT_RECLAIM_FLAG_FORCE_DEACTIVATE,
	RUST_DIRECT_RECLAIM_FLAG_SKIPPED_DEACTIVATE,
	RUST_DIRECT_RECLAIM_FLAG_MAY_WRITEPAGE,
	RUST_DIRECT_RECLAIM_FLAG_MAY_UNMAP,
	RUST_DIRECT_RECLAIM_FLAG_MAY_SWAP,
	RUST_DIRECT_RECLAIM_FLAG_NO_CACHE_TRIM_MODE,
	RUST_DIRECT_RECLAIM_FLAG_CACHE_TRIM_MODE_FAILED,
	RUST_DIRECT_RECLAIM_FLAG_PROACTIVE,
	RUST_DIRECT_RECLAIM_FLAG_MEMCG_LOW_RECLAIM,
	RUST_DIRECT_RECLAIM_FLAG_MEMCG_LOW_SKIPPED,
	RUST_DIRECT_RECLAIM_FLAG_MEMCG_FULL_WALK,
	RUST_DIRECT_RECLAIM_FLAG_HIBERNATION_MODE,
	RUST_DIRECT_RECLAIM_FLAG_COMPACTION_READY,
	RUST_DIRECT_RECLAIM_FLAG_CACHE_TRIM_MODE,
	RUST_DIRECT_RECLAIM_FLAG_FILE_IS_TINY,
	RUST_DIRECT_RECLAIM_FLAG_NO_DEMOTION,
};

enum {
	RUST_DIRECT_RECLAIM_NR_DIRTY,
	RUST_DIRECT_RECLAIM_NR_CONGESTED,
	RUST_DIRECT_RECLAIM_NR_WRITEBACK,
	RUST_DIRECT_RECLAIM_NR_IMMEDIATE,
	RUST_DIRECT_RECLAIM_NR_TAKEN,
};

struct rust_direct_reclaim_cursor {
	pg_data_t *pgdat;
	int generation;
};

typedef unsigned long (*rust_direct_reclaim_scan_cb)(void *,
						     struct scan_control *);

bool allow_direct_reclaim(pg_data_t *pgdat);
bool throttle_direct_reclaim(gfp_t gfp_mask, struct zonelist *zonelist,
			     const nodemask_t *nodemask);
void shrink_node(pg_data_t *pgdat, struct scan_control *sc);
void shrink_zones(struct zonelist *zonelist, struct scan_control *sc);
unsigned long do_try_to_free_pages(struct zonelist *zonelist,
				   struct scan_control *sc);
void flush_reclaim_state(struct scan_control *sc);
void snapshot_refaults(struct mem_cgroup *target, pg_data_t *pgdat);
unsigned long try_to_free_pages(struct zonelist *zonelist, int order,
				gfp_t gfp_mask, const nodemask_t *nodemask);

unsigned long
rust_helper_direct_reclaim_run(void *data,
			       rust_direct_reclaim_scan_cb callback);
void rust_helper_direct_reclaim_init(struct scan_control *sc,
				     unsigned long nr_to_reclaim,
				     const nodemask_t *nodemask, gfp_t gfp_mask,
				     int reclaim_idx, int order, int priority,
				     bool may_writepage, bool may_unmap,
				     bool may_swap);
unsigned long
rust_helper_direct_reclaim_sc_nr_to_reclaim(struct scan_control *sc);
const nodemask_t *
rust_helper_direct_reclaim_sc_nodemask(struct scan_control *sc);
struct mem_cgroup *
rust_helper_direct_reclaim_sc_target_memcg(struct scan_control *sc);
int rust_helper_direct_reclaim_sc_order(struct scan_control *sc);
int rust_helper_direct_reclaim_sc_priority(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_priority(struct scan_control *sc,
						int priority);
int rust_helper_direct_reclaim_sc_reclaim_idx(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_reclaim_idx(struct scan_control *sc,
						   int reclaim_idx);
gfp_t rust_helper_direct_reclaim_sc_gfp_mask(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_gfp_mask(struct scan_control *sc,
						gfp_t gfp_mask);
unsigned long rust_helper_direct_reclaim_sc_nr_scanned(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_nr_scanned(struct scan_control *sc,
						  unsigned long nr_scanned);
unsigned long
rust_helper_direct_reclaim_sc_nr_reclaimed(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_nr_reclaimed(struct scan_control *sc,
						    unsigned long nr_reclaimed);
unsigned int rust_helper_direct_reclaim_sc_nr_stat(struct scan_control *sc,
						   int stat);
void rust_helper_direct_reclaim_sc_clear_nr_stats(struct scan_control *sc);
bool rust_helper_direct_reclaim_sc_flag(struct scan_control *sc, int flag);
void rust_helper_direct_reclaim_sc_set_flag(struct scan_control *sc, int flag,
					    bool value);
unsigned int
rust_helper_direct_reclaim_sc_may_deactivate(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_may_deactivate(struct scan_control *sc,
						      unsigned int value);
unsigned long rust_helper_direct_reclaim_sc_anon_cost(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_anon_cost(struct scan_control *sc,
						 unsigned long value);
unsigned long rust_helper_direct_reclaim_sc_file_cost(struct scan_control *sc);
void rust_helper_direct_reclaim_sc_set_file_cost(struct scan_control *sc,
						 unsigned long value);

bool rust_helper_direct_reclaim_current_is_kswapd(void);
bool rust_helper_direct_reclaim_current_is_kthread(void);
bool rust_helper_direct_reclaim_current_may_throttle(void);
bool rust_helper_direct_reclaim_fatal_signal_pending(void);
gfp_t rust_helper_direct_reclaim_current_gfp_context(gfp_t gfp_mask);
int rust_helper_direct_reclaim_gfp_zone(gfp_t gfp_mask);
bool rust_helper_direct_reclaim_gfp_compaction_allowed(gfp_t gfp_mask);
void rust_helper_direct_reclaim_task_state_bind(struct scan_control *sc,
						bool enable);
bool rust_helper_direct_reclaim_current_has_reclaim_state(void);
unsigned long rust_helper_direct_reclaim_current_take_reclaimed(void);
void rust_helper_direct_reclaim_delayacct_start(void);
void rust_helper_direct_reclaim_delayacct_end(void);
void rust_helper_direct_reclaim_account_allocstall(struct scan_control *sc);
void rust_helper_direct_reclaim_vmpressure_prio(struct scan_control *sc);
void rust_helper_direct_reclaim_vmpressure(gfp_t gfp_mask, int order,
					   struct mem_cgroup *memcg, bool tree,
					   unsigned long scanned,
					   unsigned long reclaimed);
bool rust_helper_direct_reclaim_sc_is_cgroup(struct scan_control *sc);
bool rust_helper_direct_reclaim_sc_is_root(struct scan_control *sc);
bool rust_helper_direct_reclaim_wb_sane(struct scan_control *sc);
void rust_helper_direct_reclaim_trace_begin(struct scan_control *sc, int order);
void rust_helper_direct_reclaim_trace_end(unsigned long nr_reclaimed);
bool rust_helper_direct_reclaim_lru_gen_enabled(void);
bool rust_helper_direct_reclaim_lru_gen_switching(void);
void rust_helper_direct_reclaim_lru_gen_shrink_node(pg_data_t *pgdat,
						    struct scan_control *sc);

void rust_helper_direct_reclaim_flush_memcg(struct mem_cgroup *memcg);
struct lruvec *
rust_helper_direct_reclaim_mem_cgroup_lruvec(struct mem_cgroup *memcg,
					     pg_data_t *pgdat);
unsigned long
rust_helper_direct_reclaim_lruvec_page_state(struct lruvec *lruvec, int item);
unsigned long
rust_helper_direct_reclaim_lruvec_page_state_monotonic(struct lruvec *lruvec,
						       int item);
void rust_helper_direct_reclaim_lruvec_cost_lock(struct lruvec *lruvec);
void rust_helper_direct_reclaim_lruvec_cost_unlock(struct lruvec *lruvec);
unsigned long
rust_helper_direct_reclaim_lruvec_get_refaults(struct lruvec *lruvec,
					       bool file);
void rust_helper_direct_reclaim_lruvec_set_refaults(struct lruvec *lruvec,
						    bool file,
						    unsigned long value);
unsigned long rust_helper_direct_reclaim_int_sqrt(unsigned long value);

unsigned long rust_helper_direct_reclaim_node_page_state(pg_data_t *pgdat,
							 int item);
unsigned long
rust_helper_direct_reclaim_sum_zone_node_page_state(pg_data_t *pgdat, int item);
unsigned long rust_helper_direct_reclaim_zone_high_wmark(struct zone *zone);
unsigned long rust_helper_direct_reclaim_zone_min_wmark(struct zone *zone);
unsigned long rust_helper_direct_reclaim_zone_free_snapshot(struct zone *zone);
unsigned long
rust_helper_direct_reclaim_zone_reclaimable_pages(struct zone *zone);
struct zone *rust_helper_direct_reclaim_next_managed_zone(pg_data_t *pgdat,
							  int *index,
							  int highest_zoneidx);
int rust_helper_direct_reclaim_pgdat_node_id(pg_data_t *pgdat);

void rust_helper_direct_reclaim_count_direct_throttle_event(void);
void rust_helper_direct_reclaim_mark_pgdat_writeback(pg_data_t *pgdat);
void rust_helper_direct_reclaim_reclaim_throttle(pg_data_t *pgdat, int reason);
void rust_helper_direct_reclaim_set_cg_cong(struct lruvec *lruvec);
void rust_helper_direct_reclaim_lruvec_set_node_congested(struct lruvec *lruvec);
void rust_helper_direct_reclaim_clear_cg_cong(struct lruvec *lruvec);
bool rust_helper_direct_reclaim_test_cg_cong(struct lruvec *lruvec);
bool rust_helper_direct_reclaim_test_node_cong(struct lruvec *lruvec);

struct zone *rust_helper_direct_reclaim_next_zl(struct zonelist *zonelist,
						struct zoneref **cursor,
						int highest_zoneidx,
						const nodemask_t *nodemask,
						bool first);
pg_data_t *rust_helper_direct_reclaim_zone_pgdat(struct zone *zone);
int rust_helper_direct_reclaim_zone_index(struct zone *zone);
bool rust_helper_direct_reclaim_cpuset_zone_allowed(struct zone *zone);
bool rust_helper_direct_reclaim_buffer_heads_over_limit(void);
bool rust_helper_direct_reclaim_zone_watermark_ok(struct zone *zone, int order,
						  unsigned long watermark,
						  int reclaim_idx);
bool rust_helper_direct_reclaim_compaction_suitable(struct zone *zone,
						    int order,
						    unsigned long watermark,
						    int reclaim_idx);
unsigned long rust_helper_direct_reclaim_compact_gap(int order);
unsigned long rust_helper_direct_reclaim_soft_scan(pg_data_t *pgdat, int order,
						   gfp_t gfp_mask,
						   unsigned long *nr_scanned);

long rust_helper_direct_reclaim_get_nr_swap_pages(void);
long rust_helper_direct_reclaim_cg_swaps(struct mem_cgroup *memcg);
bool rust_helper_direct_reclaim_can_demote(int nid, struct scan_control *sc,
					   struct mem_cgroup *memcg);

bool rust_helper_direct_reclaim_kswapd_wait_active(pg_data_t *pgdat);
void rust_helper_direct_reclaim_wakeup_kswapd_wait(pg_data_t *pgdat);
int rust_helper_direct_reclaim_kswapd_highest_zoneidx(pg_data_t *pgdat);
void rust_helper_direct_reclaim_set_kswapd_highest_zoneidx(pg_data_t *pgdat,
							   int zoneidx);
bool rust_helper_direct_reclaim_noprog_wait_active(pg_data_t *pgdat);
void rust_helper_direct_reclaim_wakeup_noprog_wait(pg_data_t *pgdat);
bool rust_helper_direct_reclaim_kswapd_test_hopeless(pg_data_t *pgdat);
void rust_helper_direct_reclaim_kswapd_try_clear_hopeless(pg_data_t *pgdat,
							  unsigned int order,
							  int reclaim_idx);
int rust_helper_direct_reclaim_wait(pg_data_t *pgdat, bool timeout,
				    bool (*allow)(pg_data_t *pgdat));

void rust_helper_direct_reclaim_iter(struct rust_direct_reclaim_cursor *cursor,
				     pg_data_t *pgdat);
struct mem_cgroup *
rust_helper_direct_reclaim_next(struct mem_cgroup *target,
				struct mem_cgroup *previous, bool partial,
				struct rust_direct_reclaim_cursor *cursor);
void rust_helper_direct_reclaim_memcg_iter_break(struct mem_cgroup *target,
						 struct mem_cgroup *memcg);
void rust_helper_direct_reclaim_cond_resched(void);
void rust_helper_direct_reclaim_calc_protect(struct mem_cgroup *target,
					     struct mem_cgroup *memcg);
bool rust_helper_direct_reclaim_mem_cgroup_below_min(struct mem_cgroup *target,
						     struct mem_cgroup *memcg);
bool rust_helper_direct_reclaim_mem_cgroup_below_low(struct mem_cgroup *target,
						     struct mem_cgroup *memcg);
void rust_helper_direct_reclaim_memcg_memory_event_low(struct mem_cgroup *memcg);
void rust_helper_direct_reclaim_shrink_lruvec(struct lruvec *lruvec,
					      struct scan_control *sc);
void rust_helper_direct_reclaim_shrink_slab(gfp_t gfp_mask, int nid,
					    struct mem_cgroup *memcg,
					    int priority);

#ifdef CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST

#define RUST_DIRECT_RECLAIM_ENTRY_ALLOW 1
#define RUST_DIRECT_RECLAIM_ENTRY_THROTTLE 2
#define RUST_DIRECT_RECLAIM_ENTRY_SHRINK_NODE 3
#define RUST_DIRECT_RECLAIM_ENTRY_SHRINK_ZONES 4
#define RUST_DIRECT_RECLAIM_ENTRY_DO_TRY 5
#define RUST_DIRECT_RECLAIM_ENTRY_TRY_TO 6

#define RUST_DIRECT_RECLAIM_STAGE_ENTRY 0
#define RUST_DIRECT_RECLAIM_STAGE_PROGRESS 1
#define RUST_DIRECT_RECLAIM_STAGE_ROLLBACK 2
#define RUST_DIRECT_RECLAIM_STAGE_COMPLETE 3

void rust_direct_reclaim_state_test_reset(void);
void rust_direct_reclaim_state_test_fail_next(u32 entry);
void rust_direct_reclaim_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_direct_reclaim_state_test_failures(void);
u32 rust_direct_reclaim_state_test_count(u32 entry, u32 stage);
s64 rust_direct_reclaim_state_test_run(u32 entry, struct zonelist *zonelist,
				       pg_data_t *pgdat, int order,
				       gfp_t gfp_mask,
				       unsigned long nr_to_reclaim,
				       int priority);
bool rust_direct_reclaim_state_test_policy(void);
u32 rust_direct_reclaim_state_test_last_gfp_mask(void);
bool rust_direct_reclaim_state_test_task_state_clear(void);

#endif /* CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_DIRECT_RECLAIM_STATE */

#endif /* _LINUX_DIRECT_RECLAIM_STATE_RUST_H */
