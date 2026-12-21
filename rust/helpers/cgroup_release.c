// SPDX-License-Identifier: GPL-2.0

#include <linux/cgroup-release-state-rust.h>
#include <linux/bpf-cgroup.h>
#include <linux/cgroup.h>
#include <linux/cgroup-defs.h>
#include <linux/kernel.h>
#include <linux/kernfs.h>
#include <linux/list.h>
#include <linux/percpu-refcount.h>
#include <linux/psi.h>
#include <linux/rcupdate.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#include "../../kernel/cgroup/cgroup-internal.h"

__rust_helper void rust_helper_cgroup_release_state_assert_cgroup_mutex(void)
{
	lockdep_assert_held(&cgroup_mutex);
}

__rust_helper void rust_helper_cgroup_release_state_lock_cgroup(void)
{
	cgroup_lock();
}

__rust_helper void rust_helper_cgroup_release_state_unlock_cgroup(void)
{
	cgroup_unlock();
}

__rust_helper void rust_helper_cgroup_release_state_smp_mb(void)
{
	smp_mb(); /* Pairs with css_update_populated() */
}

__rust_helper void rust_helper_cgroup_release_state_lock_cset(void)
{
	spin_lock_irq(&css_set_lock);
}

__rust_helper void rust_helper_cgroup_release_state_unlock_cset(void)
{
	spin_unlock_irq(&css_set_lock);
}

__rust_helper bool rust_helper_cgroup_release_state_warn(bool condition)
{
	WARN_ON_ONCE(condition);
	return condition;
}

__rust_helper void rust_helper_cgroup_release_state_bug(bool condition)
{
	if (condition)
		BUG();
}

__rust_helper bool
rust_helper_cgroup_release_state_css_is_self(struct cgroup_subsys_state *css)
{
	return css_is_self(css);
}

__rust_helper bool
rust_helper_cgroup_release_state_css_is_dying(struct cgroup_subsys_state *css)
{
	return css_is_dying(css);
}

__rust_helper bool
rust_helper_cgroup_release_state_css_is_online(struct cgroup_subsys_state *css)
{
	return css_is_online(css);
}

__rust_helper bool rust_helper_cgroup_release_state_css_is_populated(
	struct cgroup_subsys_state *css)
{
	return css_is_populated(css);
}

__rust_helper bool rust_helper_cgroup_release_state_css_has_online_children(
	struct cgroup_subsys_state *css)
{
	return css_has_online_children(css);
}

__rust_helper void
rust_helper_cgroup_release_state_css_rstat_exit(struct cgroup_subsys_state *css)
{
	css_rstat_exit(css);
}

__rust_helper void rust_helper_cgroup_release_state_css_rstat_flush(
	struct cgroup_subsys_state *css)
{
	css_rstat_flush(css);
}

__rust_helper void
rust_helper_cgroup_release_state_css_get(struct cgroup_subsys_state *css)
{
	css_get(css);
}

__rust_helper void
rust_helper_cgroup_release_state_css_put(struct cgroup_subsys_state *css)
{
	css_put(css);
}

__rust_helper void
rust_helper_cgroup_release_state_cgroup_put(struct cgroup *cgrp)
{
	cgroup_put(cgrp);
}

__rust_helper struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_at(struct cgroup *cgrp, u32 ssid)
{
	return cgroup_css(cgrp, cgroup_subsys[ssid]);
}

__rust_helper struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_ref(struct percpu_ref *ref)
{
	return container_of(ref, struct cgroup_subsys_state, refcnt);
}

__rust_helper struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_destroy_work(struct work_struct *work)
{
	return container_of(work, struct cgroup_subsys_state, destroy_work);
}

__rust_helper struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_free_work(struct work_struct *work)
{
	return container_of(to_rcu_work(work), struct cgroup_subsys_state,
			    destroy_rwork);
}

__rust_helper struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_finish_work(struct work_struct *work)
{
	return container_of(work, struct cgroup_subsys_state, kill_finish_work);
}

__rust_helper struct cgroup *
rust_helper_cgroup_release_state_cgroup_parent(struct cgroup *cgrp)
{
	return cgroup_parent(cgrp);
}

__rust_helper bool
rust_helper_cgroup_release_state_on_dfl(const struct cgroup *cgrp)
{
	return cgroup_on_dfl(cgrp);
}

__rust_helper bool rust_helper_cgroup_release_state_css_children_empty(
	struct cgroup_subsys_state *css)
{
	return list_empty(&css->children);
}

__rust_helper bool
rust_helper_cgroup_release_state_root_list_empty(struct cgroup_root *root)
{
	return list_empty(&root->root_list);
}

__rust_helper bool
rust_helper_cgroup_release_state_has_tasks(struct cgroup *cgrp)
{
	struct css_task_iter it;
	struct task_struct *task;

	css_task_iter_start(&cgrp->self, 0, &it);
	task = css_task_iter_next(&it);
	css_task_iter_end(&it);
	return task;
}

__rust_helper void
rust_helper_cgroup_release_state_mark_csets_dead(struct cgroup *cgrp)
{
	struct cgrp_cset_link *link;

	spin_lock_irq(&css_set_lock);
	list_for_each_entry(link, &cgrp->cset_links, cset_link)
		link->cset->dead = true;
	spin_unlock_irq(&css_set_lock);
}

__rust_helper void
rust_helper_cgroup_release_state_clear_subsys(struct cgroup *cgrp, u32 ssid)
{
	RCU_INIT_POINTER(cgrp->subsys[ssid], NULL);
}

__rust_helper void
rust_helper_cgroup_release_state_wake_offline(struct cgroup *cgrp)
{
	wake_up_all(&cgrp->offline_waitq);
}

__rust_helper void
rust_helper_cgroup_release_state_dec_dying_subsys(struct cgroup *cgrp, u32 ssid)
{
	cgrp->nr_dying_subsys[ssid]--;
}

__rust_helper void
rust_helper_cgroup_release_state_inc_dying_subsys(struct cgroup *cgrp, u32 ssid)
{
	cgrp->nr_dying_subsys[ssid]++;
}

__rust_helper void
rust_helper_cgroup_release_state_dec_descendants(struct cgroup *cgrp)
{
	cgrp->nr_descendants--;
}

__rust_helper void
rust_helper_cgroup_release_state_inc_dying_descendants(struct cgroup *cgrp)
{
	cgrp->nr_dying_descendants++;
}

__rust_helper void
rust_helper_cgroup_release_state_dec_dying_descendants(struct cgroup *cgrp)
{
	cgrp->nr_dying_descendants--;
}

__rust_helper void
rust_helper_cgroup_release_state_dec_frozen_descendants(struct cgroup *cgrp)
{
	cgrp->freezer.nr_frozen_descendants--;
}

__rust_helper void
rust_helper_cgroup_release_state_dec_threaded_children(struct cgroup *cgrp)
{
	cgrp->nr_threaded_children--;
}

__rust_helper bool
rust_helper_cgroup_release_state_root_nr_cgrps_nonzero(struct cgroup_root *root)
{
	return atomic_read(&root->nr_cgrps) != 0;
}

__rust_helper void
rust_helper_cgroup_release_state_dec_root_nr_cgrps(struct cgroup_root *root)
{
	atomic_dec(&root->nr_cgrps);
}

__rust_helper void
rust_helper_cgroup_release_state_clear_kn_priv(struct cgroup *cgrp)
{
	RCU_INIT_POINTER(*(void __rcu __force **)&cgrp->kn->priv, NULL);
}

__rust_helper void rust_helper_cgroup_release_state_list_del_rcu_css(
	struct cgroup_subsys_state *css)
{
	list_del_rcu(&css->sibling);
}

__rust_helper void
rust_helper_cgroup_release_state_list_del_rcu_root(struct cgroup_root *root)
{
	list_del_rcu(&root->root_list);
}

__rust_helper void
rust_helper_cgroup_release_state_root_links(struct cgroup *cgrp)
{
	struct cgrp_cset_link *link, *tmp;

	spin_lock_irq(&css_set_lock);
	list_for_each_entry_safe(link, tmp, &cgrp->cset_links, cset_link) {
		list_del(&link->cset_link);
		list_del(&link->cgrp_link);
		kfree(link);
	}
	spin_unlock_irq(&css_set_lock);
}

__rust_helper void
rust_helper_cgroup_release_state_lock_drain_offline(struct cgroup *cgrp)
{
	cgroup_lock_and_drain_offline(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_percpu_ref_exit(struct percpu_ref *ref)
{
	percpu_ref_exit(ref);
}

__rust_helper bool
rust_helper_cgroup_release_state_percpu_ref_dying(struct percpu_ref *ref)
{
	return percpu_ref_is_dying(ref);
}

__rust_helper void rust_helper_cgroup_release_state_percpu_ref_kill_confirm(
	struct percpu_ref *ref, void (*confirm)(struct percpu_ref *))
{
	percpu_ref_kill_and_confirm(ref, confirm);
}

__rust_helper void
rust_helper_cgroup_release_state_percpu_ref_kill(struct percpu_ref *ref)
{
	percpu_ref_kill(ref);
}

__rust_helper bool rust_helper_cgroup_release_state_atomic_dec_online_cnt(
	struct cgroup_subsys_state *css)
{
	return atomic_dec_and_test(&css->online_cnt);
}

__rust_helper void
rust_helper_cgroup_release_state_check_for_release(struct cgroup *cgrp)
{
	cgroup1_check_for_release(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_cgroup1_pidlist_destroy(struct cgroup *cgrp)
{
	cgroup1_pidlist_destroy_all(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_cancel_release_agent(struct cgroup *cgrp)
{
	cancel_work_sync(&cgrp->release_agent_work);
}

__rust_helper void
rust_helper_cgroup_release_state_bpf_cgrp_storage(struct cgroup *cgrp)
{
	bpf_cgrp_storage_free(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_kernfs_put(struct kernfs_node *kn)
{
	kernfs_put(kn);
}

__rust_helper void
rust_helper_cgroup_release_state_kernfs_remove(struct kernfs_node *kn)
{
	kernfs_remove(kn);
}

__rust_helper void
rust_helper_cgroup_release_state_kernfs_destroy_root(struct kernfs_root *root)
{
	kernfs_destroy_root(root);
}

__rust_helper void
rust_helper_cgroup_release_state_psi_cgroup(struct cgroup *cgrp)
{
	psi_cgroup_free(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_kfree_cgroup(struct cgroup *cgrp)
{
	kfree(cgrp);
}

__rust_helper void
rust_helper_cgroup_release_state_kfree_rcu_root(struct cgroup_root *root)
{
	kfree_rcu(root, rcu);
}
