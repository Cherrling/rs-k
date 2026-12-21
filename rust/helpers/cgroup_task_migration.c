// SPDX-License-Identifier: GPL-2.0

#include <linux/cgroup-task-migration-state-rust.h>
#include <linux/err.h>
#include <linux/kernel.h>
#include <linux/list.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>

#include "../../kernel/cgroup/cgroup-internal.h"

__rust_helper void
rust_helper_cgroup_migration_init_mgctx(struct cgroup_mgctx *mgctx)
{
	memset(mgctx, 0, sizeof(*mgctx));
	INIT_LIST_HEAD(&mgctx->preloaded_src_csets);
	INIT_LIST_HEAD(&mgctx->preloaded_dst_csets);
	INIT_LIST_HEAD(&mgctx->tset.src_csets);
	INIT_LIST_HEAD(&mgctx->tset.dst_csets);
	mgctx->tset.csets = &mgctx->tset.src_csets;
}

__rust_helper bool
rust_helper_cgroup_migration_list_empty(const struct list_head *head)
{
	return list_empty(head);
}

__rust_helper void
rust_helper_cgroup_migration_list_add_tail(struct list_head *entry,
					   struct list_head *head)
{
	list_add_tail(entry, head);
}

__rust_helper void
rust_helper_cgroup_migration_list_move_tail(struct list_head *entry,
					    struct list_head *head)
{
	list_move_tail(entry, head);
}

__rust_helper void
rust_helper_cgroup_migration_list_del_init(struct list_head *entry)
{
	list_del_init(entry);
}

__rust_helper void
rust_helper_cgroup_migration_list_splice_init(struct list_head *list,
					      struct list_head *head)
{
	list_splice_init(list, head);
}

__rust_helper void
rust_helper_cgroup_migration_list_splice_tail_init(struct list_head *list,
						   struct list_head *head)
{
	list_splice_tail_init(list, head);
}

__rust_helper struct css_set *
rust_helper_cgroup_migration_first_cset(struct list_head *head, u32 link)
{
	if (list_empty(head))
		return NULL;

	switch (link) {
	case RUST_CGROUP_MIGRATION_LINK_MG_NODE:
		return list_first_entry(head, struct css_set, mg_node);
	case RUST_CGROUP_MIGRATION_LINK_SRC_PRELOAD:
		return list_first_entry(head, struct css_set,
					mg_src_preload_node);
	case RUST_CGROUP_MIGRATION_LINK_DST_PRELOAD:
		return list_first_entry(head, struct css_set,
					mg_dst_preload_node);
	default:
		return NULL;
	}
}

__rust_helper struct css_set *
rust_helper_cgroup_migration_next_cset(struct css_set *cset,
				       struct list_head *head, u32 link)
{
	switch (link) {
	case RUST_CGROUP_MIGRATION_LINK_MG_NODE:
		if (list_is_last(&cset->mg_node, head))
			return NULL;
		return list_next_entry(cset, mg_node);
	case RUST_CGROUP_MIGRATION_LINK_SRC_PRELOAD:
		if (list_is_last(&cset->mg_src_preload_node, head))
			return NULL;
		return list_next_entry(cset, mg_src_preload_node);
	case RUST_CGROUP_MIGRATION_LINK_DST_PRELOAD:
		if (list_is_last(&cset->mg_dst_preload_node, head))
			return NULL;
		return list_next_entry(cset, mg_dst_preload_node);
	default:
		return NULL;
	}
}

__rust_helper struct css_set *
rust_helper_cgroup_migration_prev_cset(struct css_set *cset,
				       struct list_head *head, u32 link)
{
	switch (link) {
	case RUST_CGROUP_MIGRATION_LINK_MG_NODE:
		if (list_is_first(&cset->mg_node, head))
			return NULL;
		return list_prev_entry(cset, mg_node);
	case RUST_CGROUP_MIGRATION_LINK_SRC_PRELOAD:
		if (list_is_first(&cset->mg_src_preload_node, head))
			return NULL;
		return list_prev_entry(cset, mg_src_preload_node);
	case RUST_CGROUP_MIGRATION_LINK_DST_PRELOAD:
		if (list_is_first(&cset->mg_dst_preload_node, head))
			return NULL;
		return list_prev_entry(cset, mg_dst_preload_node);
	default:
		return NULL;
	}
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_first_task(struct css_set *cset)
{
	if (list_empty(&cset->mg_tasks))
		return NULL;

	return list_first_entry(&cset->mg_tasks, struct task_struct, cg_list);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_next_task(struct task_struct *task,
				       struct css_set *cset)
{
	if (list_is_last(&task->cg_list, &cset->mg_tasks))
		return NULL;

	return list_next_entry(task, cg_list);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_prev_task(struct task_struct *task,
				       struct css_set *cset)
{
	if (list_is_first(&task->cg_list, &cset->mg_tasks))
		return NULL;

	return list_prev_entry(task, cg_list);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_last_task(struct css_set *cset)
{
	if (list_empty(&cset->mg_tasks))
		return NULL;

	return list_last_entry(&cset->mg_tasks, struct task_struct, cg_list);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_next_thread(struct task_struct *task)
{
	if (list_is_last(&task->thread_node, &task->signal->thread_head))
		return NULL;

	return list_next_entry(task, thread_node);
}

__rust_helper void rust_helper_cgroup_migration_assert_css_set_lock(void)
{
	lockdep_assert_held(&css_set_lock);
}

__rust_helper void rust_helper_cgroup_migration_assert_cgroup_mutex(void)
{
	lockdep_assert_held(&cgroup_mutex);
}

__rust_helper void rust_helper_cgroup_migration_warn_once(bool condition)
{
	WARN_ON_ONCE(condition);
}

__rust_helper void rust_helper_cgroup_migration_lock_csets(void)
{
	spin_lock_irq(&css_set_lock);
}

__rust_helper void rust_helper_cgroup_migration_unlock_csets(void)
{
	spin_unlock_irq(&css_set_lock);
}

__rust_helper struct cgroup_subsys *
rust_helper_cgroup_migration_subsys(u32 ssid)
{
	if (ssid >= CGROUP_SUBSYS_COUNT)
		return NULL;

	return cgroup_subsys[ssid];
}

__rust_helper struct css_set *
rust_helper_cgroup_migration_task_css_set(struct task_struct *task)
{
	return task_css_set(task);
}

__rust_helper void
rust_helper_cgroup_migration_get_css_set(struct css_set *cset)
{
	get_css_set(cset);
}

__rust_helper void
rust_helper_cgroup_migration_put_css_set_locked(struct css_set *cset)
{
	put_css_set_locked(cset);
}

__rust_helper void
rust_helper_cgroup_migration_put_css_set(struct css_set *cset)
{
	put_css_set(cset);
}

__rust_helper void rust_helper_cgroup_migration_freezer_migrate_task(
	struct task_struct *task, struct cgroup *from, struct cgroup *to)
{
	cgroup_freezer_migrate_task(task, from, to);
}

__rust_helper bool
rust_helper_cgroup_migration_on_dfl(const struct cgroup *cgrp)
{
	return cgroup_on_dfl(cgrp);
}

__rust_helper bool rust_helper_cgroup_migration_per_threadgroup_enabled(void)
{
	return cgroup_enable_per_threadgroup_rwsem;
}

__rust_helper bool
rust_helper_cgroup_migration_thread_group_leader(struct task_struct *task)
{
	return thread_group_leader(task);
}

__rust_helper int rust_helper_cgroup_migration_parse_pid(char *buf, int *pid)
{
	return kstrtoint(strstrip(buf), 0, pid);
}

__rust_helper void rust_helper_cgroup_migration_rcu_read_lock(void)
{
	rcu_read_lock();
}

__rust_helper void rust_helper_cgroup_migration_rcu_read_unlock(void)
{
	rcu_read_unlock();
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_find_task_by_vpid(int pid)
{
	return find_task_by_vpid(pid);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_current_task(void)
{
	return current;
}

__rust_helper void
rust_helper_cgroup_migration_get_task(struct task_struct *task)
{
	get_task_struct(task);
}

__rust_helper void
rust_helper_cgroup_migration_put_task(struct task_struct *task)
{
	put_task_struct(task);
}

__rust_helper struct task_struct *
rust_helper_cgroup_migration_error_task(int err)
{
	return ERR_PTR(err);
}

__rust_helper void
rust_helper_cgroup_migration_attach_lock(int mode, struct task_struct *task)
{
	cgroup_attach_lock((enum cgroup_attach_lock_mode)mode, task);
}

__rust_helper void
rust_helper_cgroup_migration_attach_unlock(int mode, struct task_struct *task)
{
	cgroup_attach_unlock((enum cgroup_attach_lock_mode)mode, task);
}
