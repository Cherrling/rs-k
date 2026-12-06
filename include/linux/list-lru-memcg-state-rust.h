/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust list_lru memcg lock state.
 */

#ifndef _LINUX_LIST_LRU_MEMCG_STATE_RUST_H
#define _LINUX_LIST_LRU_MEMCG_STATE_RUST_H

#include <linux/list_lru.h>

#ifdef CONFIG_RUST_LIST_LRU_MEMCG_STATE

#define RUST_LIST_LRU_MEMCG_STATE_TEST_FAIL_SLICE_LIVE 1

bool rust_list_lru_memcg_aware(const struct list_lru *lru);
int rust_list_lru_memcg_id(struct mem_cgroup *memcg);
struct mem_cgroup *rust_list_lru_parent_memcg(struct mem_cgroup *memcg);
bool rust_list_lru_memcg_dying(struct mem_cgroup *memcg);
void rust_list_lru_warn_live_memcg(struct mem_cgroup *memcg);
struct list_lru_one *rust_list_lru_from_memcg_idx(struct list_lru *lru, int nid,
						  int idx);
bool rust_list_lru_slice_live(const struct list_lru_one *l);
void rust_list_lru_memcg_rcu_lock(void);
void rust_list_lru_memcg_rcu_unlock(void);
void rust_list_lru_lock_slice(struct list_lru_one *l, bool irq,
			      unsigned long *flags);
void rust_list_lru_unlock_slice(struct list_lru_one *l, bool irq,
				unsigned long *flags);

#ifdef CONFIG_KUNIT
void rust_list_lru_memcg_state_test_reset(void);
void rust_list_lru_memcg_state_test_fail_next(unsigned int stage);
unsigned int rust_list_lru_memcg_state_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_LIST_LRU_MEMCG_STATE */

#endif /* _LINUX_LIST_LRU_MEMCG_STATE_RUST_H */
