/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_KSWAPD_STATE_RUST_H
#define _LINUX_KSWAPD_STATE_RUST_H

#include <linux/gfp.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/sched/sysctl.h>
#include <linux/swap.h>
#include <linux/types.h>
#include <linux/vm_event_item.h>
#include <linux/wait.h>

struct mem_cgroup;
struct scan_control;
struct task_struct;

#ifdef CONFIG_RUST_KSWAPD_STATE

enum {
	RUST_KSWAPD_SWAP_CLUSTER_MAX = SWAP_CLUSTER_MAX,
	RUST_KSWAPD_DEF_PRIORITY = DEF_PRIORITY,
	RUST_KSWAPD_PAGE_ALLOC_COSTLY_ORDER = PAGE_ALLOC_COSTLY_ORDER,
	RUST_KSWAPD_MAX_NR_ZONES = MAX_NR_ZONES,
	RUST_KSWAPD_ZONE_NORMAL = ZONE_NORMAL,
	RUST_KSWAPD_GFP_KERNEL = GFP_KERNEL,
	RUST_KSWAPD_GFP_DIRECT_RECLAIM = __GFP_DIRECT_RECLAIM,
	RUST_KSWAPD_TASK_INTERRUPTIBLE = TASK_INTERRUPTIBLE,
	RUST_KSWAPD_LRU_INACTIVE_ANON = LRU_INACTIVE_ANON,
	RUST_KSWAPD_LRU_ACTIVE_ANON = LRU_ACTIVE_ANON,
	RUST_KSWAPD_PAGEOUTRUN = PAGEOUTRUN,
	RUST_KSWAPD_LOW_WMARK_HIT_QUICKLY = KSWAPD_LOW_WMARK_HIT_QUICKLY,
	RUST_KSWAPD_HIGH_WMARK_HIT_QUICKLY = KSWAPD_HIGH_WMARK_HIT_QUICKLY,
	RUST_KSWAPD_NR_FREE_PAGES = NR_FREE_PAGES,
	RUST_KSWAPD_NR_FREE_PAGES_BLOCKS = NR_FREE_PAGES_BLOCKS,
	RUST_KSWAPD_NUMA_TIERING = NUMA_BALANCING_MEMORY_TIERING,
	RUST_KSWAPD_CLEAR_OTHER = KSWAPD_CLEAR_HOPELESS_OTHER,
	RUST_KSWAPD_CLEAR_KSWAPD = KSWAPD_CLEAR_HOPELESS_KSWAPD,
	RUST_KSWAPD_CLEAR_DIRECT = KSWAPD_CLEAR_HOPELESS_DIRECT,
};

struct rust_kswapd_wait {
	wait_queue_entry_t entry;
};

typedef int (*rust_kswapd_thread_fn)(void *);

bool rust_helper_kswapd_zone_managed(struct zone *zone);
struct zone *rust_helper_kswapd_highest_zone(pg_data_t *pgdat);
int rust_helper_kswapd_zone_index(struct zone *zone);
pg_data_t *rust_helper_kswapd_zone_pgdat(struct zone *zone);
pg_data_t *rust_helper_kswapd_node_data(int nid);
bool rust_helper_kswapd_watermark_boosted(struct zone *zone);
unsigned long rust_helper_kswapd_watermark_boost(struct zone *zone);
void rust_helper_kswapd_reduce_boost(struct zone *zone, unsigned long amount);
unsigned long rust_helper_kswapd_zone_state(struct zone *zone, int item);
unsigned long rust_helper_kswapd_zone_state_snapshot(struct zone *zone,
						     int item);
unsigned long rust_helper_kswapd_zone_drift(struct zone *zone);
unsigned long rust_helper_kswapd_zone_high_wmark(struct zone *zone);
unsigned long rust_helper_kswapd_zone_promo_wmark(struct zone *zone);
bool rust_helper_kswapd_zone_watermark_ok(struct zone *zone, int order,
					  unsigned long mark,
					  int highest_zoneidx,
					  unsigned long free_pages);
int rust_helper_kswapd_numa_mode(void);
bool rust_helper_kswapd_defrag_mode(void);
void rust_helper_kswapd_zone_reclaim_active(struct zone *zone, bool active);

void rust_helper_kswapd_lru_gen_age(pg_data_t *pgdat, struct scan_control *sc);
void rust_helper_kswapd_sc_set_order(struct scan_control *sc, int order);
void rust_helper_kswapd_sc_set_nr_to_reclaim(struct scan_control *sc,
					     unsigned long value);
bool rust_helper_kswapd_can_age_anon(struct lruvec *lruvec,
				     struct scan_control *sc);
bool rust_helper_kswapd_inactive_is_low(struct lruvec *lruvec, int lru);
struct mem_cgroup *rust_helper_kswapd_memcg_next(struct mem_cgroup *root,
						 struct mem_cgroup *prev);
struct lruvec *rust_helper_kswapd_memcg_lruvec(struct mem_cgroup *memcg,
					       pg_data_t *pgdat);
void rust_helper_kswapd_shrink_active(struct lruvec *lruvec,
				      struct scan_control *sc);
void rust_helper_kswapd_clear_lruvec_congestion(struct lruvec *lruvec);
void rust_helper_kswapd_clear_pgdat_writeback(pg_data_t *pgdat);

int rust_helper_kswapd_read_order(pg_data_t *pgdat);
void rust_helper_kswapd_write_order(pg_data_t *pgdat, int order);
int rust_helper_kswapd_read_highest(pg_data_t *pgdat);
void rust_helper_kswapd_write_highest(pg_data_t *pgdat, int highest);
int rust_helper_kswapd_failure_count(pg_data_t *pgdat);
int rust_helper_kswapd_failure_inc(pg_data_t *pgdat);
int rust_helper_kswapd_failure_reset(pg_data_t *pgdat);
void rust_helper_kswapd_reset_writeback_throttled(pg_data_t *pgdat);
bool rust_helper_kswapd_wait_active(pg_data_t *pgdat);
void rust_helper_kswapd_wake_wait(pg_data_t *pgdat);
bool rust_helper_kswapd_pfmem_wait_active(pg_data_t *pgdat);
void rust_helper_kswapd_wake_pfmem_all(pg_data_t *pgdat);
void rust_helper_kswapd_lock(pg_data_t *pgdat);
void rust_helper_kswapd_unlock(pg_data_t *pgdat);
struct task_struct *rust_helper_kswapd_task(pg_data_t *pgdat);
void rust_helper_kswapd_set_task(pg_data_t *pgdat, struct task_struct *task);
struct task_struct *
rust_helper_kswapd_create_task(pg_data_t *pgdat, int nid,
			       rust_kswapd_thread_fn threadfn);
void rust_helper_kswapd_wake_task(struct task_struct *task);
void rust_helper_kswapd_stop_task(struct task_struct *task);
bool rust_helper_kswapd_task_is_err(const struct task_struct *task);
void rust_helper_kswapd_report_create_error(int nid,
					    const struct task_struct *task);
bool rust_helper_kswapd_system_running(void);
void rust_helper_kswapd_bug_boot(void);

void rust_helper_kswapd_set_task_flags(void);
void rust_helper_kswapd_clear_task_flags(void);
void rust_helper_kswapd_set_freezable(void);
bool rust_helper_kswapd_freezing(void);
bool rust_helper_kswapd_should_stop(void);
bool rust_helper_kswapd_freezable_should_stop(bool *was_frozen);
void rust_helper_kswapd_psi_enter(unsigned long *flags);
void rust_helper_kswapd_psi_leave(unsigned long *flags);
void rust_helper_kswapd_fs_acquire(void);
void rust_helper_kswapd_fs_release(void);
void rust_helper_kswapd_count_vm_event(int item);
void rust_helper_kswapd_trace_balance_begin(pg_data_t *pgdat, int order,
					    int highest);
void rust_helper_kswapd_trace_balance_fail(pg_data_t *pgdat, int failures);
void rust_helper_kswapd_trace_balance_end(pg_data_t *pgdat, int order,
					  int highest, unsigned long reclaimed);
void rust_helper_kswapd_trace_wake(pg_data_t *pgdat, int highest, int order);
void rust_helper_kswapd_trace_wakeup(pg_data_t *pgdat, int highest, int order,
				     gfp_t gfp_mask);
void rust_helper_kswapd_trace_sleep(pg_data_t *pgdat);
void rust_helper_kswapd_trace_clear_hopeless(pg_data_t *pgdat, int reason);
void rust_helper_kswapd_set_percpu_threshold(pg_data_t *pgdat, bool normal);
void rust_helper_kswapd_reset_isolation(pg_data_t *pgdat);
void rust_helper_kswapd_wakeup_compact(pg_data_t *pgdat, int order,
				       int highest);
void rust_helper_kswapd_wakeup_compact_blocks(pg_data_t *pgdat, int highest);
int rust_helper_kswapd_max_retries(void);
long rust_helper_kswapd_short_sleep(void);

void rust_helper_kswapd_wait_init(struct rust_kswapd_wait *wait);
void rust_helper_kswapd_prepare_wait(pg_data_t *pgdat,
				     struct rust_kswapd_wait *wait);
void rust_helper_kswapd_finish_wait(pg_data_t *pgdat,
				    struct rust_kswapd_wait *wait);
long rust_helper_kswapd_schedule_timeout(long timeout);
void rust_helper_kswapd_schedule(void);

#ifdef CONFIG_KSWAPD_STATE_KUNIT_TEST

#define RUST_KSWAPD_ENTRY_WAKEUP 1
#define RUST_KSWAPD_ENTRY_RUN 2
#define RUST_KSWAPD_ENTRY_STOP 3
#define RUST_KSWAPD_ENTRY_CLEAR 4
#define RUST_KSWAPD_ENTRY_TRY_CLEAR 5
#define RUST_KSWAPD_ENTRY_TEST_HOPELESS 6

#define RUST_KSWAPD_STAGE_ENTRY 0
#define RUST_KSWAPD_STAGE_PROGRESS 1
#define RUST_KSWAPD_STAGE_ROLLBACK 2
#define RUST_KSWAPD_STAGE_COMPLETE 3

void rust_kswapd_state_test_reset(void);
void rust_kswapd_state_test_fail_next(u32 entry);
void rust_kswapd_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_kswapd_state_test_failures(void);
u32 rust_kswapd_state_test_count(u32 entry, u32 stage);
s64 rust_kswapd_state_test_run(u32 entry, int nid, pg_data_t *pgdat,
			       struct zone *zone, int order, gfp_t gfp_mask,
			       int highest, int reason);
bool rust_kswapd_state_test_policy(void);
bool rust_kswapd_state_test_task_state_clear(void);

#endif /* CONFIG_KSWAPD_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_KSWAPD_STATE */

#endif /* _LINUX_KSWAPD_STATE_RUST_H */
