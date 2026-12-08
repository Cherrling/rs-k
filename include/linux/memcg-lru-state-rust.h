/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native memory-cgroup LRU state.
 */

#ifndef _LINUX_MEMCG_LRU_STATE_RUST_H
#define _LINUX_MEMCG_LRU_STATE_RUST_H

#include <linux/list.h>
#include <linux/memcontrol.h>
#include <linux/mmzone.h>
#include <linux/types.h>

#define RUST_MEMCG_LRU_MAX_NR_GENS MAX_NR_GENS
#define RUST_MEMCG_LRU_MIN_NR_GENS MIN_NR_GENS
#define RUST_MEMCG_LRU_ANON_AND_FILE ANON_AND_FILE
#define RUST_MEMCG_LRU_MAX_NR_ZONES MAX_NR_ZONES
#define RUST_MEMCG_LRU_MEMCG_NR_GENS MEMCG_NR_GENS
#define RUST_MEMCG_LRU_NR_LISTS NR_LRU_LISTS
#define RUST_MEMCG_LRU_ACTIVE LRU_ACTIVE
#define RUST_MEMCG_LRU_INACTIVE_FILE LRU_INACTIVE_FILE

#define RUST_MEMCG_LRU_WARN_STATE 0
#define RUST_MEMCG_LRU_WARN_MONOTONIC 1
#define RUST_MEMCG_LRU_WARN_LOCAL 2
#define RUST_MEMCG_LRU_WARN_MOD 3

#define RUST_MEMCG_LRU_STAGE_READ 0
#define RUST_MEMCG_LRU_STAGE_READ_NODE 1
#define RUST_MEMCG_LRU_STAGE_READ_STATE 2
#define RUST_MEMCG_LRU_STAGE_WRITE 3
#define RUST_MEMCG_LRU_STAGE_WRITE_INDEX 4
#define RUST_MEMCG_LRU_STAGE_WRITE_CPU 5
#define RUST_MEMCG_LRU_STAGE_WRITE_ACCOUNT 6
#define RUST_MEMCG_LRU_STAGE_WRITE_RSTAT 7
#define RUST_MEMCG_LRU_STAGE_REPARENT_V2 8
#define RUST_MEMCG_LRU_STAGE_REPARENT_STATE 9
#define RUST_MEMCG_LRU_STAGE_LRU_SIZE 10
#define RUST_MEMCG_LRU_STAGE_LRU_SIZE_CHECK 11
#define RUST_MEMCG_LRU_STAGE_MGLRU_REPARENT 12
#define RUST_MEMCG_LRU_STAGE_MGLRU_GENERATION 13
#define RUST_MEMCG_LRU_STAGE_MGLRU_ZONE 14
#define RUST_MEMCG_LRU_STAGE_MGLRU_RELEASE 15
#define RUST_MEMCG_LRU_STAGE_MGLRU_RELEASE_NODE 16
#define RUST_MEMCG_LRU_STAGE_DONE 17
#define RUST_MEMCG_LRU_STAGE_COUNT 18

#ifdef CONFIG_RUST_MEMCG_LRU_STATE

void rust_memcg_lru_reparent_v2(struct mem_cgroup *memcg,
				struct mem_cgroup *parent);

bool rust_helper_memcg_lru_disabled(void);
int rust_helper_memcg_lru_stat_index(enum node_stat_item idx);
bool rust_helper_memcg_lru_warn_bad_stat(int index, enum node_stat_item idx,
					 unsigned int kind);
unsigned long rust_helper_memcg_lru_node_state(struct pglist_data *pgdat,
					       enum node_stat_item idx);
unsigned long
rust_helper_memcg_lru_node_state_monotonic(struct pglist_data *pgdat,
					   enum node_stat_item idx);
long rust_helper_memcg_lru_state(struct lruvec *lruvec, int index);
long rust_helper_memcg_lru_state_local(struct lruvec *lruvec, int index);
void rust_helper_memcg_lru_set_state_local(struct lruvec *lruvec, int index,
					   long value);
struct mem_cgroup_per_node *rust_helper_memcg_lru_pn(struct lruvec *lruvec);
struct mem_cgroup *
rust_helper_memcg_lru_pn_memcg(struct mem_cgroup_per_node *pn);
bool rust_helper_memcg_lru_is_dying(struct mem_cgroup *memcg);
struct mem_cgroup *rust_helper_memcg_lru_parent(struct mem_cgroup *memcg);
void rust_helper_memcg_lru_rcu_read_lock(void);
void rust_helper_memcg_lru_rcu_read_unlock(void);
struct pglist_data *rust_helper_memcg_lru_pgdat(struct lruvec *lruvec);
int rust_helper_memcg_lru_pgdat_node(struct lruvec *lruvec);
struct mem_cgroup_per_node *
rust_helper_memcg_lru_memcg_pn(struct mem_cgroup *memcg, int nid);
int rust_helper_memcg_lru_get_cpu(void);
void rust_helper_memcg_lru_put_cpu(void);
void rust_helper_memcg_lru_add_vmstate(struct mem_cgroup *memcg, int index,
				       long value);
void rust_helper_memcg_lru_add_state(struct mem_cgroup_per_node *pn, int index,
				     long value);
int rust_helper_memcg_lru_state_unit(int index);
void rust_helper_memcg_lru_rstat_updated(struct mem_cgroup *memcg, long value,
					 int cpu);
void rust_helper_memcg_lru_trace(struct mem_cgroup *memcg,
				 enum node_stat_item idx, long value);
unsigned int rust_helper_memcg_lru_node_count(void);
bool rust_helper_memcg_lru_node_possible(unsigned int nid);
struct pglist_data *rust_helper_memcg_lru_node_data(int nid);
struct lruvec *rust_helper_memcg_lru_memcg_lruvec(struct mem_cgroup *memcg,
						  struct pglist_data *pgdat);
long rust_helper_memcg_lru_zone_size(struct mem_cgroup_per_node *pn,
				     enum lru_list lru, int zid);
void rust_helper_memcg_lru_set_zone_size(struct mem_cgroup_per_node *pn,
					 enum lru_list lru, int zid,
					 long value);
bool rust_helper_memcg_lru_size_underflow(struct lruvec *lruvec,
					  enum lru_list lru, long nr_pages,
					  long size);
void rust_helper_memcg_lru_size_bug(void);

#ifdef CONFIG_LRU_GEN
struct lruvec *rust_helper_memcg_lru_get_lruvec(struct mem_cgroup *memcg,
						int nid);
bool rust_helper_memcg_lru_zone_managed(struct pglist_data *pgdat, int zid);
long rust_helper_memcg_lru_gen_pages(struct lruvec *lruvec, int gen, int type,
				     int zid);
void rust_helper_memcg_lru_set_gen_pages(struct lruvec *lruvec, int gen,
					 int type, int zid, long nr_pages);
bool rust_helper_memcg_lru_gen_active(struct lruvec *lruvec, int gen);
unsigned long rust_helper_memcg_lru_max_seq(struct lruvec *lruvec);
unsigned long rust_helper_memcg_lru_min_seq(struct lruvec *lruvec, int type);
void rust_helper_memcg_lru_splice(struct lruvec *child, struct lruvec *parent,
				  int gen, int type, int zid);
void rust_helper_memcg_lru_update_size(struct lruvec *lruvec, enum lru_list lru,
				       int zid, long nr_pages);
unsigned long rust_helper_memcg_lru_zone_lru_size(struct lruvec *lruvec,
						  enum lru_list lru, int zid);
void rust_helper_memcg_lru_lock(struct pglist_data *pgdat);
void rust_helper_memcg_lru_unlock(struct pglist_data *pgdat);
bool rust_helper_memcg_lru_unhashed(struct lruvec *lruvec);
int rust_helper_memcg_lru_gen(struct lruvec *lruvec);
void rust_helper_memcg_lru_del_init(struct lruvec *lruvec);
int rust_helper_memcg_lru_dec_memcg(struct pglist_data *pgdat, int gen);
int rust_helper_memcg_lru_seq(struct pglist_data *pgdat);
void rust_helper_memcg_lru_set_seq(struct pglist_data *pgdat, int seq);
#endif /* CONFIG_LRU_GEN */

#endif /* CONFIG_RUST_MEMCG_LRU_STATE */

#ifdef CONFIG_MEMCG_LRU_STATE_KUNIT_TEST

#ifdef CONFIG_RUST_MEMCG_LRU_STATE
void rust_memcg_lru_state_test_reset(void);
unsigned int rust_memcg_lru_state_test_count(unsigned int stage);
unsigned int rust_memcg_lru_state_test_failure_count(void);
void rust_memcg_lru_state_test_fail_next(unsigned int stage);
long rust_memcg_lru_test_normalize(enum node_stat_item idx, long value);
#endif

struct lruvec *rust_memcg_lru_test_lruvec_alloc(void);
void rust_memcg_lru_test_lruvec_free(struct lruvec *lruvec);
void rust_memcg_lru_test_set_stats(struct lruvec *lruvec,
				   enum node_stat_item idx, long state,
				   long local);
long rust_memcg_lru_test_local(struct lruvec *lruvec, int index);
void rust_memcg_lru_test_set_local(struct lruvec *lruvec, int index,
				   long local);
long rust_memcg_lru_test_zone_size(struct lruvec *lruvec, enum lru_list lru,
				   int zid);
void rust_memcg_lru_test_set_zone_size(struct lruvec *lruvec, enum lru_list lru,
				       int zid, long size);
struct lruvec *rust_memcg_lru_test_root_lruvec(int nid);
void rust_memcg_lru_test_flush_root(void);

#ifdef CONFIG_RUST_MEMCG_LRU_STATE
void rust_memcg_lru_test_reparent_pair(struct lruvec *child,
				       struct lruvec *parent,
				       enum node_stat_item idx);
#endif

#ifdef CONFIG_LRU_GEN
void rust_memcg_lru_test_lrugen(struct lruvec *lruvec, unsigned long max_seq,
				unsigned long min_anon, unsigned long min_file);
void rust_memcg_lru_test_set_gen_pages(struct lruvec *lruvec, int gen, int type,
				       int zid, long nr_pages);
long rust_memcg_lru_test_gen_pages(struct lruvec *lruvec, int gen, int type,
				   int zid);
void rust_memcg_lru_test_set_active_size(struct lruvec *lruvec,
					 enum lru_list lru, int zid, long size);
long rust_memcg_lru_test_active_size(struct lruvec *lruvec, enum lru_list lru,
				     int zid);
void rust_memcg_lru_test_add_marker(struct lruvec *lruvec, int gen, int type,
				    int zid, struct list_head *item);
bool rust_memcg_lru_test_marker_moved(struct lruvec *parent, int gen, int type,
				      int zid, struct list_head *item);
#ifdef CONFIG_RUST_MEMCG_LRU_STATE
void rust_memcg_lru_test_reparent_generation(struct lruvec *child,
					     struct lruvec *parent, int zid,
					     int type);
void rust_memcg_lru_test_release_init(struct pglist_data *pgdat,
				      struct lruvec *lruvec);
void rust_memcg_lru_test_release_one(struct pglist_data *pgdat,
				     struct lruvec *lruvec);
#endif
bool rust_memcg_lru_test_unhashed(struct lruvec *lruvec);
int rust_memcg_lru_test_seq(struct pglist_data *pgdat);
int rust_memcg_lru_test_release_count(struct pglist_data *pgdat, int gen);
#endif /* CONFIG_LRU_GEN */

#endif /* CONFIG_MEMCG_LRU_STATE_KUNIT_TEST */

#endif /* _LINUX_MEMCG_LRU_STATE_RUST_H */
