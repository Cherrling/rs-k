/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_AUTOGROUP_STATE_RUST_H
#define _LINUX_SCHED_AUTOGROUP_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/types.h>

struct autogroup;
struct seq_file;
struct signal_struct;
struct task_group;
struct task_struct;

#define RUST_SCHED_AUTOGROUP_STAGE_INIT 0
#define RUST_SCHED_AUTOGROUP_STAGE_FREE 1
#define RUST_SCHED_AUTOGROUP_STAGE_SELECT_ENTRY 2
#define RUST_SCHED_AUTOGROUP_STAGE_SELECT_DEFAULT 3
#define RUST_SCHED_AUTOGROUP_STAGE_SELECTED 4
#define RUST_SCHED_AUTOGROUP_STAGE_CREATE_ALLOC 5
#define RUST_SCHED_AUTOGROUP_STAGE_CREATE_GROUP 6
#define RUST_SCHED_AUTOGROUP_STAGE_CREATE_ONLINE 7
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_ENTRY 8
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_LOCKED 9
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_SAME 10
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_PUBLISHED 11
#define RUST_SCHED_AUTOGROUP_STAGE_THREAD_MOVE 12
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_COMPLETE 13
#define RUST_SCHED_AUTOGROUP_STAGE_ATTACH_ROLLBACK 14
#define RUST_SCHED_AUTOGROUP_STAGE_FORK_PUBLISHED 15
#define RUST_SCHED_AUTOGROUP_STAGE_EXIT_DROPPED 16
#define RUST_SCHED_AUTOGROUP_STAGE_NICE_COMPLETE 17
#define RUST_SCHED_AUTOGROUP_STAGE_NICE_ROLLBACK 18
#define RUST_SCHED_AUTOGROUP_STAGE_SHOW_COMPLETE 19
#define RUST_SCHED_AUTOGROUP_STAGE_PATH_COMPLETE 20
#define RUST_SCHED_AUTOGROUP_STAGE_SETUP 21
#define RUST_SCHED_AUTOGROUP_STAGE_DESTROY 22
#define RUST_SCHED_AUTOGROUP_STAGE_COUNT 23

#define RUST_SCHED_AUTOGROUP_FAIL_ALLOC 0
#define RUST_SCHED_AUTOGROUP_FAIL_GROUP_CREATE 1
#define RUST_SCHED_AUTOGROUP_FAIL_ATTACH_PUBLISH 2
#define RUST_SCHED_AUTOGROUP_FAIL_THREAD_MOVE 3
#define RUST_SCHED_AUTOGROUP_FAIL_NICE_SHARES 4
#define RUST_SCHED_AUTOGROUP_FAILURE_COUNT 5

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
void autogroup_init(struct task_struct *init_task);
void autogroup_free(struct task_group *tg);
bool task_wants_autogroup(struct task_struct *task, struct task_group *tg);
struct task_group *autogroup_task_group(struct task_struct *task,
					struct task_group *tg);
void sched_autogroup_exit_task(struct task_struct *task);
void sched_autogroup_create_attach(struct task_struct *task);
void sched_autogroup_detach(struct task_struct *task);
void sched_autogroup_fork(struct signal_struct *signal);
void sched_autogroup_exit(struct signal_struct *signal);
int setup_autogroup(char *str);
void proc_sched_autogroup_show_task(struct task_struct *task,
				    struct seq_file *m);
int proc_sched_autogroup_set_nice(struct task_struct *task, int nice);
#endif

#ifdef CONFIG_SCHED_AUTOGROUP
int autogroup_path(struct task_group *tg, char *buf, int buflen);
#endif

struct autogroup *rust_helper_sched_autogroup_default(void);
struct task_group *rust_helper_sched_autogroup_root_group(void);
struct autogroup *rust_helper_sched_autogroup_alloc(void);
void rust_helper_sched_autogroup_free(struct autogroup *ag);
struct task_group *
rust_helper_sched_autogroup_autogroup_group(struct autogroup *ag);
void rust_helper_sched_autogroup_autogroup_set_group(struct autogroup *ag,
						     struct task_group *tg);
unsigned long rust_helper_sched_autogroup_id(struct autogroup *ag);
void rust_helper_sched_autogroup_set_id(struct autogroup *ag, unsigned long id);
int rust_helper_sched_autogroup_nice(struct autogroup *ag);
void rust_helper_sched_autogroup_set_nice(struct autogroup *ag, int nice);

void rust_helper_sched_autogroup_kref_init(struct autogroup *ag);
void rust_helper_sched_autogroup_kref_get(struct autogroup *ag);
bool rust_helper_sched_autogroup_kref_put_dec(struct autogroup *ag);
void rust_helper_sched_autogroup_lock_init(struct autogroup *ag);
void rust_helper_sched_autogroup_read_lock(struct autogroup *ag);
void rust_helper_sched_autogroup_read_unlock(struct autogroup *ag);
void rust_helper_sched_autogroup_write_lock(struct autogroup *ag);
void rust_helper_sched_autogroup_write_unlock(struct autogroup *ag);

bool rust_helper_sched_autogroup_task_lock(struct task_struct *task,
					   unsigned long *flags);
void rust_helper_sched_autogroup_task_unlock(struct task_struct *task,
					     unsigned long flags);
struct task_struct *rust_helper_sched_autogroup_current(void);
struct autogroup *
rust_helper_sched_autogroup_task_signal_autogroup(struct task_struct *task);
void rust_helper_sched_autogroup_task_set_signal_autogroup(
	struct task_struct *task, struct autogroup *ag);
struct autogroup *
rust_helper_sched_autogroup_signal_autogroup(struct signal_struct *signal);
void rust_helper_sched_autogroup_signal_set_autogroup(
	struct signal_struct *signal, struct autogroup *ag);
bool rust_helper_sched_autogroup_task_exiting(struct task_struct *task);
struct task_group *
rust_helper_sched_autogroup_task_autogroup_group(struct task_struct *task);
struct task_struct *
rust_helper_sched_autogroup_next_thread(struct task_struct *task);

struct task_group *rust_helper_sched_autogroup_create_group(void);
void rust_helper_sched_autogroup_online_group(struct task_group *tg);
void rust_helper_sched_autogroup_attach_rt_resources(struct task_group *tg);
void rust_helper_sched_autogroup_clear_rt_aliases(struct task_group *tg);
struct autogroup *
rust_helper_sched_autogroup_task_group_autogroup(struct task_group *tg);
void rust_helper_sched_autogroup_task_group_set_autogroup(struct task_group *tg,
							  struct autogroup *ag);
void rust_helper_sched_autogroup_release_group(struct task_group *tg);
void rust_helper_sched_autogroup_destroy_group(struct task_group *tg);
void rust_helper_sched_autogroup_move_task(struct task_struct *task);
int rust_helper_sched_autogroup_set_shares(struct task_group *tg,
					   unsigned long shares);

bool rust_helper_sched_autogroup_get_enabled(void);
void rust_helper_sched_autogroup_set_enabled_zero(void);
void __init rust_helper_sched_autogroup_sysctl_init(void);
void rust_helper_sched_autogroup_warn_create(bool allocation_failed);
void rust_helper_sched_autogroup_warn_move_lock(void);

int rust_helper_sched_autogroup_security_setnice(int nice);
bool rust_helper_sched_autogroup_can_nice(int nice);
bool rust_helper_sched_autogroup_capable_admin(void);
unsigned long rust_helper_sched_autogroup_jiffies(void);
unsigned long rust_helper_sched_autogroup_hz(void);
unsigned long rust_helper_sched_autogroup_rate_next(void);
bool rust_helper_sched_autogroup_time_before(unsigned long before,
					     unsigned long after);
void rust_helper_sched_autogroup_rate_set(unsigned long next);
unsigned long rust_helper_sched_autogroup_shares_for_nice(int nice);
void rust_helper_sched_autogroup_seq_show(struct seq_file *m, unsigned long id,
					  int nice);
int rust_helper_sched_autogroup_format_path(char *buf, int len,
					    unsigned long id);

#ifdef CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST
void sched_autogroup_test_set_enabled(bool enabled);
struct task_group *
sched_autogroup_test_current_task_group(struct task_struct *task);
struct task_group *sched_autogroup_test_root_task_group(void);
struct task_group *
sched_autogroup_test_signal_task_group(struct signal_struct *signal);

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
void sched_autogroup_test_reset_rate(void);
void rust_sched_autogroup_test_reset(void);
unsigned int rust_sched_autogroup_test_count(unsigned int stage);
unsigned int rust_sched_autogroup_test_failure_count(void);
void rust_sched_autogroup_test_fail_next(unsigned int failure);
bool rust_sched_autogroup_test_initialized(void);
#endif
#endif

#endif /* _LINUX_SCHED_AUTOGROUP_STATE_RUST_H */
