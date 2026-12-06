// SPDX-License-Identifier: GPL-2.0-only

#include <linux/list-lru-memcg-state-rust.h>
#include <linux/memcontrol.h>
#include <linux/mmdebug.h>
#include <linux/rcupdate.h>

#ifdef CONFIG_RUST_LIST_LRU_MEMCG_STATE

bool rust_list_lru_memcg_aware(const struct list_lru *lru)
{
#ifdef CONFIG_MEMCG
	return lru->memcg_aware;
#else
	return false;
#endif
}

int rust_list_lru_memcg_id(struct mem_cgroup *memcg)
{
	return memcg_kmem_id(memcg);
}

struct mem_cgroup *rust_list_lru_parent_memcg(struct mem_cgroup *memcg)
{
	return parent_mem_cgroup(memcg);
}

bool rust_list_lru_memcg_dying(struct mem_cgroup *memcg)
{
#ifdef CONFIG_MEMCG
	return css_is_dying(&memcg->css);
#else
	return true;
#endif
}

void rust_list_lru_warn_live_memcg(struct mem_cgroup *memcg)
{
	VM_WARN_ON(!rust_list_lru_memcg_dying(memcg));
}

struct list_lru_one *rust_list_lru_from_memcg_idx(struct list_lru *lru, int nid,
						  int idx)
{
#ifdef CONFIG_MEMCG
	if (rust_list_lru_memcg_aware(lru) && idx >= 0) {
		struct list_lru_memcg *mlru = xa_load(&lru->xa, idx);

		return mlru ? &mlru->node[nid] : NULL;
	}
#endif
	return &lru->node[nid].lru;
}

bool rust_list_lru_slice_live(const struct list_lru_one *l)
{
	return READ_ONCE(l->nr_items) != LONG_MIN;
}

void rust_list_lru_memcg_rcu_lock(void)
{
	rcu_read_lock();
}

void rust_list_lru_memcg_rcu_unlock(void)
{
	rcu_read_unlock();
}

void rust_list_lru_lock_slice(struct list_lru_one *l, bool irq,
			      unsigned long *flags)
{
	if (flags)
		spin_lock_irqsave(&l->lock, *flags);
	else if (irq)
		spin_lock_irq(&l->lock);
	else
		spin_lock(&l->lock);
}

void rust_list_lru_unlock_slice(struct list_lru_one *l, bool irq,
				unsigned long *flags)
{
	if (flags)
		spin_unlock_irqrestore(&l->lock, *flags);
	else if (irq)
		spin_unlock_irq(&l->lock);
	else
		spin_unlock(&l->lock);
}

#endif /* CONFIG_RUST_LIST_LRU_MEMCG_STATE */
