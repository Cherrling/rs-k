/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CGROUP_EXIT_SEQUENCE_RUST_H
#define _LINUX_CGROUP_EXIT_SEQUENCE_RUST_H

#include <linux/types.h>

struct cgroup_subsys;
struct css_set;
struct task_struct;

#ifdef CONFIG_RUST_CGROUP_EXIT_SEQUENCE

u32 rust_helper_cgroup_exit_mask(void);
u32 rust_helper_cgroup_release_mask(void);
struct cgroup_subsys *rust_helper_cgroup_subsys(u32 ssid);

void rust_helper_cgroup_get_task(struct task_struct *task);
void rust_helper_cgroup_dead_enqueue(struct task_struct *task);
void rust_helper_cgroup_dead_queue(void);

unsigned long rust_helper_cgroup_dead_lock(void);
void rust_helper_cgroup_dead_unlock(unsigned long flags);
bool rust_helper_cgroup_dead_list_empty(struct task_struct *task);
struct css_set *rust_helper_cgroup_task_css_set(struct task_struct *task);
void rust_helper_cgroup_css_set_move_task(struct task_struct *task,
					  struct css_set *cset);
void rust_helper_cgroup_css_set_dec_tasks(struct css_set *cset);
bool rust_helper_cgroup_thread_group_leader(struct task_struct *task);
bool rust_helper_cgroup_signal_live(struct task_struct *task);
void rust_helper_cgroup_add_dying(struct task_struct *task,
				  struct css_set *cset);
bool rust_helper_cgroup_dl_task(struct task_struct *task);
void rust_helper_cgroup_dec_dl_tasks(struct task_struct *task);
void rust_helper_cgroup_warn_frozen(struct task_struct *task);
bool rust_helper_cgroup_is_kthread(struct task_struct *task);
bool rust_helper_cgroup_default_frozen(struct task_struct *task);
void rust_helper_cgroup_update_frozen(struct task_struct *task);

bool rust_helper_cgroup_free_list_empty(struct task_struct *task);
void rust_helper_cgroup_free_lock(void);
void rust_helper_cgroup_free_skip_task_iters(struct task_struct *task);
void rust_helper_cgroup_free_list_del(struct task_struct *task);
void rust_helper_cgroup_free_unlock(void);
void rust_helper_cgroup_put_css_set(struct css_set *cset);

void rust_cgroup_task_dead_sync(struct task_struct *task);

#ifdef CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST
u32 rust_cgroup_exit_test_exit_count(void);
u32 rust_cgroup_exit_test_exit_callback_count(void);
u32 rust_cgroup_exit_test_dead_count(void);
u32 rust_cgroup_exit_test_deferred_count(void);
u32 rust_cgroup_exit_test_dead_sync_count(void);
u32 rust_cgroup_exit_test_dying_published_count(void);
u32 rust_cgroup_exit_test_release_count(void);
u32 rust_cgroup_exit_test_release_callback_count(void);
u32 rust_cgroup_exit_test_free_count(void);
u32 rust_cgroup_exit_test_free_list_count(void);
#endif

#endif /* CONFIG_RUST_CGROUP_EXIT_SEQUENCE */

#endif /* _LINUX_CGROUP_EXIT_SEQUENCE_RUST_H */
