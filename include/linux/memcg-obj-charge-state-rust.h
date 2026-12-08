/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native memory-cgroup object charge state.
 */

#ifndef _LINUX_MEMCG_OBJ_CHARGE_STATE_RUST_H
#define _LINUX_MEMCG_OBJ_CHARGE_STATE_RUST_H

#include <linux/memcontrol.h>
#include <linux/mmzone.h>
#include <linux/types.h>

struct obj_stock_pcp;

#define RUST_MEMCG_OBJ_STOCK_SLOTS 5U

#define RUST_MEMCG_OBJ_CHARGE_STAGE_CONSUME 0
#define RUST_MEMCG_OBJ_CHARGE_STAGE_CHARGE_PAGES 1
#define RUST_MEMCG_OBJ_CHARGE_STAGE_REFILL 2
#define RUST_MEMCG_OBJ_CHARGE_STAGE_ACCOUNT 3
#define RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN_STATS 4
#define RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN_SLOT 5
#define RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN 6
#define RUST_MEMCG_OBJ_CHARGE_STAGE_FLUSH_CHECK 7
#define RUST_MEMCG_OBJ_CHARGE_STAGE_UNCHARGE_PAGES 8
#define RUST_MEMCG_OBJ_CHARGE_STAGE_DONE 9
#define RUST_MEMCG_OBJ_CHARGE_STAGE_COUNT 10

#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE

bool rust_memcg_obj_consume_stock_locked(struct obj_cgroup *objcg,
					 struct obj_stock_pcp *stock,
					 unsigned int nr_bytes);
void rust_memcg_obj_refill_stock_locked(struct obj_cgroup *objcg,
					struct obj_stock_pcp *stock,
					unsigned int nr_bytes,
					bool allow_uncharge);
void rust_memcg_obj_account_stock(struct obj_cgroup *objcg,
				  struct obj_stock_pcp *stock, int nr,
				  struct pglist_data *pgdat,
				  enum node_stat_item idx);
void rust_memcg_obj_drain_stock(struct obj_stock_pcp *stock);
bool rust_memcg_obj_stock_flush_required(struct obj_stock_pcp *stock,
					 struct mem_cgroup *root_memcg);
int rust_memcg_obj_charge_rounded(struct obj_cgroup *objcg, gfp_t gfp,
				  size_t size, size_t *remainder);

struct obj_stock_pcp *rust_helper_memcg_obj_stock_trylock(void);
void rust_helper_memcg_obj_stock_unlock(void);

struct obj_cgroup *
rust_helper_memcg_obj_stock_cached(struct obj_stock_pcp *stock,
				   unsigned int slot);
void rust_helper_memcg_obj_stock_set_cached(struct obj_stock_pcp *stock,
					    unsigned int slot,
					    struct obj_cgroup *objcg);
unsigned int rust_helper_memcg_obj_stock_nr_bytes(struct obj_stock_pcp *stock,
						  unsigned int slot);
void rust_helper_memcg_obj_stock_set_nr_bytes(struct obj_stock_pcp *stock,
					      unsigned int slot,
					      unsigned int nr_bytes);
unsigned int rust_helper_memcg_obj_stock_drain_idx(struct obj_stock_pcp *stock);
void rust_helper_memcg_obj_stock_set_drain_idx(struct obj_stock_pcp *stock,
					       unsigned int drain_idx);
int rust_helper_memcg_obj_stock_index(struct obj_stock_pcp *stock);
void rust_helper_memcg_obj_stock_set_index(struct obj_stock_pcp *stock,
					   int index);
int rust_helper_memcg_obj_stock_node_id(struct obj_stock_pcp *stock);
void rust_helper_memcg_obj_stock_set_node_id(struct obj_stock_pcp *stock,
					     int node_id);
int rust_helper_memcg_obj_stock_reclaimable(struct obj_stock_pcp *stock);
void rust_helper_memcg_obj_stock_set_reclaimable(struct obj_stock_pcp *stock,
						 int nr_bytes);
int rust_helper_memcg_obj_stock_unreclaimable(struct obj_stock_pcp *stock);
void rust_helper_memcg_obj_stock_set_unreclaimable(struct obj_stock_pcp *stock,
						   int nr_bytes);

struct pglist_data *rust_helper_memcg_obj_node_data(int node_id);
void rust_helper_memcg_obj_account_mlstate(struct obj_cgroup *objcg,
					   struct pglist_data *pgdat,
					   enum node_stat_item idx, int nr);
int rust_helper_memcg_obj_charge_pages(struct obj_cgroup *objcg, gfp_t gfp,
				       unsigned int nr_pages);
void rust_helper_memcg_obj_uncharge_pages(struct obj_cgroup *objcg,
					  unsigned int nr_pages);
void rust_helper_memcg_obj_uncharge_kmem(struct obj_cgroup *objcg,
					 unsigned int nr_pages);
unsigned int rust_helper_memcg_obj_charged_bytes(struct obj_cgroup *objcg);
unsigned int rust_helper_memcg_obj_xchg_charged_bytes(struct obj_cgroup *objcg);
void rust_helper_memcg_obj_add_charged_bytes(struct obj_cgroup *objcg,
					     unsigned int nr_bytes);
void rust_helper_memcg_obj_get(struct obj_cgroup *objcg);
void rust_helper_memcg_obj_put(struct obj_cgroup *objcg);
struct mem_cgroup *rust_helper_memcg_obj_memcg(struct obj_cgroup *objcg);
bool rust_helper_memcg_obj_is_descendant(struct mem_cgroup *memcg,
					 struct mem_cgroup *root_memcg);
void rust_helper_memcg_obj_rcu_read_lock(void);
void rust_helper_memcg_obj_rcu_read_unlock(void);

#ifdef CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST

void rust_memcg_obj_charge_state_test_reset(void);
unsigned int rust_memcg_obj_charge_state_test_count(unsigned int stage);
unsigned int rust_memcg_obj_charge_state_test_failure_count(void);
void rust_memcg_obj_charge_state_test_fail_next(unsigned int stage);

#endif /* CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE */

#ifdef CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST

struct obj_cgroup *rust_memcg_obj_charge_test_root_objcg(void);
struct mem_cgroup *rust_memcg_obj_charge_test_root_memcg(void);
struct obj_cgroup *rust_memcg_obj_charge_test_cached(unsigned int slot);
unsigned int rust_memcg_obj_charge_test_nr_bytes(unsigned int slot);
void rust_memcg_obj_charge_test_drain_current(void);
void rust_memcg_obj_charge_test_drain_all(void);

#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE

bool rust_memcg_obj_charge_test_install_fake_slot(unsigned int slot,
						  struct obj_cgroup *objcg);
void rust_memcg_obj_charge_test_clear_fake_slots(void);
bool rust_memcg_obj_charge_test_account(struct obj_cgroup *objcg, int nr,
					struct pglist_data *pgdat,
					enum node_stat_item idx);

struct memcg_obj_charge_test_stats {
	int index;
	int node_id;
	int reclaimable;
	int unreclaimable;
};

bool rust_memcg_obj_charge_test_stats(struct memcg_obj_charge_test_stats *stats);

#endif /* CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE */

#endif /* CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST */

#endif /* _LINUX_MEMCG_OBJ_CHARGE_STATE_RUST_H */
