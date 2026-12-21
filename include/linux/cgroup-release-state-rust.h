/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CGROUP_RELEASE_STATE_RUST_H
#define _LINUX_CGROUP_RELEASE_STATE_RUST_H

#include <linux/types.h>

struct cgroup;
struct cgroup_root;
struct cgroup_subsys;
struct cgroup_subsys_state;
struct css_set;
struct kernfs_node;
struct kernfs_root;
struct percpu_ref;
struct rcu_work;
struct work_struct;

#define RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT 1
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_ROOT 2
#define RUST_CGROUP_RELEASE_TEST_ENTRY_OFFLINE_CSS 3
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE 4
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_KILLED_REF 5
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_KILLED_WORK 6
#define RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_SYNC 7
#define RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_FINISH 8
#define RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_FINISH_WORK 9
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE_WORK 10
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_FREE_WORK 11
#define RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_LOCKED 12
#define RUST_CGROUP_RELEASE_TEST_ENTRY_COUNT 12

#define RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY 0
#define RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS 1
#define RUST_CGROUP_RELEASE_TEST_STAGE_ROLLBACK 2
#define RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE 3

#ifdef CONFIG_RUST_CGROUP_RELEASE_STATE

void cgroup_free_root(struct cgroup_root *root);
void cgroup_destroy_root(struct cgroup_root *root);
void offline_css(struct cgroup_subsys_state *css);
void css_release(struct percpu_ref *ref);
void css_killed_ref_fn(struct percpu_ref *ref);
void css_killed_work_fn(struct work_struct *work);
void kill_css_sync(struct cgroup_subsys_state *css);
void kill_css_finish(struct cgroup_subsys_state *css);
void kill_css_finish_work_fn(struct work_struct *work);
void css_release_work_fn(struct work_struct *work);
void css_free_rwork_fn(struct work_struct *work);
int cgroup_destroy_locked(struct cgroup *cgrp);

void rust_helper_cgroup_release_state_assert_cgroup_mutex(void);
void rust_helper_cgroup_release_state_lock_cgroup(void);
void rust_helper_cgroup_release_state_unlock_cgroup(void);
void rust_helper_cgroup_release_state_smp_mb(void);
void rust_helper_cgroup_release_state_lock_cset(void);
void rust_helper_cgroup_release_state_unlock_cset(void);
bool rust_helper_cgroup_release_state_warn(bool condition);
void rust_helper_cgroup_release_state_bug(bool condition);

bool rust_helper_cgroup_release_state_css_is_self(
	struct cgroup_subsys_state *css);
bool rust_helper_cgroup_release_state_css_is_dying(
	struct cgroup_subsys_state *css);
bool rust_helper_cgroup_release_state_css_is_online(
	struct cgroup_subsys_state *css);
bool rust_helper_cgroup_release_state_css_is_populated(
	struct cgroup_subsys_state *css);
bool rust_helper_cgroup_release_state_css_has_online_children(
	struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_css_clear_dir(
	struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_css_rstat_exit(
	struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_css_rstat_flush(
	struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_css_get(struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_css_put(struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_cgroup_put(struct cgroup *cgrp);
struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_at(struct cgroup *cgrp, u32 ssid);
struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_ref(struct percpu_ref *ref);
struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_destroy_work(struct work_struct *work);
struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_free_work(struct work_struct *work);
struct cgroup_subsys_state *
rust_helper_cgroup_release_state_css_from_finish_work(struct work_struct *work);

struct cgroup *
rust_helper_cgroup_release_state_cgroup_parent(struct cgroup *cgrp);
bool rust_helper_cgroup_release_state_on_dfl(const struct cgroup *cgrp);
bool rust_helper_cgroup_release_state_is_threaded(struct cgroup *cgrp);
bool rust_helper_cgroup_release_state_css_children_empty(
	struct cgroup_subsys_state *css);
bool rust_helper_cgroup_release_state_root_list_empty(struct cgroup_root *root);
bool rust_helper_cgroup_release_state_have_favordynmods(void);

bool rust_helper_cgroup_release_state_has_tasks(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_mark_csets_dead(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_clear_subsys(struct cgroup *cgrp,
						   u32 ssid);
void rust_helper_cgroup_release_state_wake_offline(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_dec_dying_subsys(struct cgroup *cgrp,
						       u32 ssid);
void rust_helper_cgroup_release_state_inc_dying_subsys(struct cgroup *cgrp,
						       u32 ssid);
void rust_helper_cgroup_release_state_dec_descendants(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_inc_dying_descendants(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_dec_dying_descendants(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_dec_frozen_descendants(
	struct cgroup *cgrp);
void rust_helper_cgroup_release_state_dec_threaded_children(struct cgroup *cgrp);
bool rust_helper_cgroup_release_state_root_nr_cgrps_nonzero(
	struct cgroup_root *root);
void rust_helper_cgroup_release_state_dec_root_nr_cgrps(
	struct cgroup_root *root);
void rust_helper_cgroup_release_state_clear_kn_priv(struct cgroup *cgrp);

void rust_helper_cgroup_release_state_list_del_rcu_css(
	struct cgroup_subsys_state *css);
void rust_helper_cgroup_release_state_list_del_rcu_root(
	struct cgroup_root *root);
void rust_helper_cgroup_release_state_root_links(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_root_count_dec(void);
void rust_helper_cgroup_release_state_exit_root_id(struct cgroup_root *root);
void rust_helper_cgroup_release_state_trace_destroy_root(
	struct cgroup_root *root);
void rust_helper_cgroup_release_state_trace_release(struct cgroup *cgrp);
int rust_helper_cgroup_release_state_lifetime_notifier(struct cgroup *cgrp);
int rust_helper_cgroup_release_state_rebind_root_subsystems(
	struct cgroup_root *root);
void rust_helper_cgroup_release_state_favor_dynmods(struct cgroup_root *root,
						    bool favor);
void rust_helper_cgroup_release_state_lock_drain_offline(struct cgroup *cgrp);

void rust_helper_cgroup_release_state_percpu_ref_exit(struct percpu_ref *ref);
bool rust_helper_cgroup_release_state_percpu_ref_dying(struct percpu_ref *ref);
void rust_helper_cgroup_release_state_percpu_ref_kill_confirm(
	struct percpu_ref *ref, void (*confirm)(struct percpu_ref *));
void rust_helper_cgroup_release_state_percpu_ref_kill(struct percpu_ref *ref);
bool rust_helper_cgroup_release_state_atomic_dec_online_cnt(
	struct cgroup_subsys_state *css);

void rust_helper_cgroup_release_state_queue_release_work(
	struct cgroup_subsys_state *css,
	void (*callback)(struct work_struct *work));
void rust_helper_cgroup_release_state_queue_killed_work(
	struct cgroup_subsys_state *css,
	void (*callback)(struct work_struct *work));
void rust_helper_cgroup_release_state_queue_free_work(
	struct cgroup_subsys_state *css,
	void (*callback)(struct work_struct *work));

void rust_helper_cgroup_release_state_css_idr_remove(struct cgroup_subsys *ss,
						     int id);
void rust_helper_cgroup_release_state_css_idr_replace(struct cgroup_subsys *ss,
						      int id);
void rust_helper_cgroup_release_state_check_for_release(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_cgroup1_pidlist_destroy(
	struct cgroup *cgrp);
void rust_helper_cgroup_release_state_cancel_release_agent(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_bpf_cgrp_storage(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_kernfs_put(struct kernfs_node *kn);
void rust_helper_cgroup_release_state_kernfs_remove(struct kernfs_node *kn);
void rust_helper_cgroup_release_state_kernfs_destroy_root(
	struct kernfs_root *root);
void rust_helper_cgroup_release_state_psi_cgroup(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_kfree_cgroup(struct cgroup *cgrp);
void rust_helper_cgroup_release_state_kfree_rcu_root(struct cgroup_root *root);

#ifdef CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST
void rust_cgroup_release_test_reset(void);
void rust_cgroup_release_test_scope(bool isolated);
void rust_cgroup_release_test_capture(bool active);
void rust_cgroup_release_test_fail_next(u32 entry, u32 stage);
u32 rust_cgroup_release_test_failure_count(void);
u32 rust_cgroup_release_test_count(u32 entry, u32 stage);
bool rust_cgroup_release_test_state_clear(void);
void rust_cgroup_release_test_exercise(u32 entry);
void rust_cgroup_release_test_observe_all(void);
#endif

#endif /* CONFIG_RUST_CGROUP_RELEASE_STATE */

#ifdef CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST
#ifndef CONFIG_RUST_CGROUP_RELEASE_STATE
void offline_css(struct cgroup_subsys_state *css);
void kill_css_sync(struct cgroup_subsys_state *css);
void kill_css_finish(struct cgroup_subsys_state *css);
int cgroup_destroy_locked(struct cgroup *cgrp);
#endif
#endif

#endif /* _LINUX_CGROUP_RELEASE_STATE_RUST_H */
