/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CGROUP_TASK_MIGRATION_STATE_RUST_H
#define _LINUX_CGROUP_TASK_MIGRATION_STATE_RUST_H

#include <linux/types.h>

struct cgroup;
struct cgroup_mgctx;
struct cgroup_root;
struct cgroup_subsys;
struct cgroup_taskset;
struct css_set;
struct list_head;
struct task_struct;

#define RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_TASK 1
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_TASKSET_FIRST 2
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_TASKSET_NEXT 3
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_EXECUTE 4
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_VET_DST 5
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_FINISH 6
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_SRC 7
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_PREPARE_DST 8
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_MIGRATE 9
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_ATTACH_TASK 10
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_PROCS_START 11
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_PROCS_FINISH 12
#define RUST_CGROUP_MIGRATION_TEST_ENTRY_COUNT 12

#define RUST_CGROUP_MIGRATION_TEST_STAGE_ENTRY 0
#define RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS 1
#define RUST_CGROUP_MIGRATION_TEST_STAGE_ROLLBACK 2
#define RUST_CGROUP_MIGRATION_TEST_STAGE_COMPLETE 3

#define RUST_CGROUP_MIGRATION_LINK_MG_NODE 1
#define RUST_CGROUP_MIGRATION_LINK_SRC_PRELOAD 2
#define RUST_CGROUP_MIGRATION_LINK_DST_PRELOAD 3

#ifdef CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE

void cgroup_migrate_add_task(struct task_struct *task,
			     struct cgroup_mgctx *mgctx);
int cgroup_migrate_execute(struct cgroup_mgctx *mgctx);

void rust_helper_cgroup_migration_init_mgctx(struct cgroup_mgctx *mgctx);
bool rust_helper_cgroup_migration_list_empty(const struct list_head *head);
void rust_helper_cgroup_migration_list_add_tail(struct list_head *entry,
						struct list_head *head);
void rust_helper_cgroup_migration_list_move_tail(struct list_head *entry,
						 struct list_head *head);
void rust_helper_cgroup_migration_list_del_init(struct list_head *entry);
void rust_helper_cgroup_migration_list_splice_init(struct list_head *list,
						   struct list_head *head);
void rust_helper_cgroup_migration_list_splice_tail_init(struct list_head *list,
							struct list_head *head);
struct css_set *rust_helper_cgroup_migration_first_cset(struct list_head *head,
							u32 link);
struct css_set *rust_helper_cgroup_migration_next_cset(struct css_set *cset,
						       struct list_head *head,
						       u32 link);
struct css_set *rust_helper_cgroup_migration_prev_cset(struct css_set *cset,
						       struct list_head *head,
						       u32 link);
struct task_struct *
rust_helper_cgroup_migration_first_task(struct css_set *cset);
struct task_struct *
rust_helper_cgroup_migration_next_task(struct task_struct *task,
				       struct css_set *cset);
struct task_struct *
rust_helper_cgroup_migration_prev_task(struct task_struct *task,
				       struct css_set *cset);
struct task_struct *
rust_helper_cgroup_migration_last_task(struct css_set *cset);
struct task_struct *
rust_helper_cgroup_migration_next_thread(struct task_struct *task);

void rust_helper_cgroup_migration_assert_css_set_lock(void);
void rust_helper_cgroup_migration_assert_cgroup_mutex(void);
void rust_helper_cgroup_migration_warn_once(bool condition);
void rust_helper_cgroup_migration_lock_csets(void);
void rust_helper_cgroup_migration_unlock_csets(void);
struct cgroup_subsys *rust_helper_cgroup_migration_subsys(u32 ssid);
struct css_set *
rust_helper_cgroup_migration_task_css_set(struct task_struct *task);
void rust_helper_cgroup_migration_skip_task_iters(struct css_set *cset,
						  struct task_struct *task);
struct css_set *
rust_helper_cgroup_migration_find_css_set(struct css_set *src_cset,
					  struct cgroup *dst_cgrp);
void rust_helper_cgroup_migration_get_css_set(struct css_set *cset);
void rust_helper_cgroup_migration_put_css_set_locked(struct css_set *cset);
void rust_helper_cgroup_migration_put_css_set(struct css_set *cset);
void rust_helper_cgroup_migration_move_task(struct task_struct *task,
					    struct css_set *from_cset,
					    struct css_set *to_cset,
					    bool use_mg_tasks);
void rust_helper_cgroup_migration_freezer_migrate_task(struct task_struct *task,
						       struct cgroup *from,
						       struct cgroup *to);
int rust_helper_cgroup_migration_notify_migrating(struct task_struct *task,
						  struct cgroup *from,
						  struct cgroup *to);
void rust_helper_cgroup_migration_notify_canceled(struct task_struct *task,
						  struct cgroup *from,
						  struct cgroup *to);
void rust_helper_cgroup_migration_notify_migrated(struct task_struct *task,
						  struct cgroup *to);
struct cgroup *
rust_helper_cgroup_migration_cset_cgroup_from_root(struct css_set *cset,
						   struct cgroup_root *root);
void rust_helper_cgroup_migration_trace_attach(struct cgroup *cgrp,
					       struct task_struct *leader,
					       bool threadgroup);

bool rust_helper_cgroup_migration_on_dfl(const struct cgroup *cgrp);
bool rust_helper_cgroup_migration_valid_domain(struct cgroup *cgrp);
bool rust_helper_cgroup_migration_can_be_thread_root(struct cgroup *cgrp);
bool rust_helper_cgroup_migration_is_threaded(struct cgroup *cgrp);

bool rust_helper_cgroup_migration_per_threadgroup_enabled(void);
bool rust_helper_cgroup_migration_thread_group_leader(struct task_struct *task);
int rust_helper_cgroup_migration_parse_pid(char *buf, int *pid);
void rust_helper_cgroup_migration_rcu_read_lock(void);
void rust_helper_cgroup_migration_rcu_read_unlock(void);
struct task_struct *rust_helper_cgroup_migration_find_task_by_vpid(int pid);
struct task_struct *rust_helper_cgroup_migration_current_task(void);
void rust_helper_cgroup_migration_get_task(struct task_struct *task);
void rust_helper_cgroup_migration_put_task(struct task_struct *task);
struct task_struct *rust_helper_cgroup_migration_error_task(int err);
void rust_helper_cgroup_migration_attach_lock(int mode,
					      struct task_struct *task);
void rust_helper_cgroup_migration_attach_unlock(int mode,
						struct task_struct *task);

#ifdef CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST
void rust_cgroup_migration_test_reset(void);
void rust_cgroup_migration_test_scope(bool isolated);
void rust_cgroup_migration_test_capture(bool active);
void rust_cgroup_migration_test_fail_next(u32 entry, u32 stage);
u32 rust_cgroup_migration_test_failure_count(void);
u32 rust_cgroup_migration_test_count(u32 entry, u32 stage);
bool rust_cgroup_migration_test_state_clear(void);
void rust_cgroup_migration_test_exercise(u32 entry);
void rust_cgroup_migration_test_observe_all(void);
#endif

#endif /* CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE */

#endif /* _LINUX_CGROUP_TASK_MIGRATION_STATE_RUST_H */
