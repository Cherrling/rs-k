/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PID_NAMESPACE_STATE_RUST_H
#define _LINUX_PID_NAMESPACE_STATE_RUST_H

#include <linux/ns_common.h>
#include <linux/pid_namespace.h>
#include <linux/proc_ns.h>
#include <uapi/linux/reboot.h>
#include <linux/user_namespace.h>
#include <linux/workqueue.h>

#define RUST_PID_NAMESPACE_REBOOT_RESTART LINUX_REBOOT_CMD_RESTART
#define RUST_PID_NAMESPACE_REBOOT_RESTART2 LINUX_REBOOT_CMD_RESTART2
#define RUST_PID_NAMESPACE_REBOOT_HALT LINUX_REBOOT_CMD_HALT
#define RUST_PID_NAMESPACE_REBOOT_POWER_OFF LINUX_REBOOT_CMD_POWER_OFF

#ifdef CONFIG_RUST_PID_NAMESPACE_STATE

struct pid_namespace *create_pid_namespace(struct user_namespace *user_ns,
					   struct pid_namespace *parent_pid_ns);
void delayed_free_pidns(struct rcu_head *head);
void destroy_pid_namespace(struct pid_namespace *ns);
void destroy_pid_namespace_work(struct work_struct *work);

struct ns_common *pidns_get(struct task_struct *task);
struct ns_common *pidns_for_children_get(struct task_struct *task);
void pidns_put(struct ns_common *ns);
int pidns_install(struct nsset *nsset, struct ns_common *ns);
struct ns_common *pidns_get_parent(struct ns_common *ns);
struct user_namespace *pidns_owner(struct ns_common *ns);

bool rust_helper_pid_namespace_in_userns(
	const struct user_namespace *parent_user_ns,
	struct user_namespace *user_ns);
struct ucounts *
rust_helper_pid_namespace_inc_ucount(struct user_namespace *user_ns);
void rust_helper_pid_namespace_dec_ucount(struct ucounts *ucounts);
struct pid_namespace *rust_helper_pid_namespace_alloc(void);
void rust_helper_pid_namespace_idr_init(struct pid_namespace *ns);
struct kmem_cache *rust_helper_pid_namespace_create_cache(unsigned int level);
int rust_helper_pid_namespace_common_init(struct pid_namespace *ns);
void rust_helper_pid_namespace_set_default_pid_max(struct pid_namespace *ns);
int rust_helper_pid_namespace_register_sysctls(struct pid_namespace *ns);
void rust_helper_pid_namespace_init_work(
	struct pid_namespace *ns, void (*callback)(struct work_struct *work));
void rust_helper_pid_namespace_inherit_memfd_scope(struct pid_namespace *parent,
						   struct pid_namespace *ns);
void rust_helper_pid_namespace_tree_add(struct pid_namespace *ns);
void rust_helper_pid_namespace_unregister_sysctls(struct pid_namespace *ns);
void rust_helper_pid_namespace_common_free(struct pid_namespace *ns);
void rust_helper_pid_namespace_idr_destroy(struct pid_namespace *ns);
void rust_helper_pid_namespace_cache_free(struct pid_namespace *ns);
void rust_helper_pid_namespace_tree_remove(struct pid_namespace *ns);

struct pid_namespace *
rust_helper_pid_namespace_get_ref(struct pid_namespace *ns);
bool rust_helper_pid_namespace_ref_put(struct pid_namespace *ns);
struct user_namespace *
rust_helper_pid_namespace_get_user_ns(struct user_namespace *user_ns);
void rust_helper_pid_namespace_put_user_ns(struct user_namespace *user_ns);
void rust_helper_pid_namespace_call_rcu(struct pid_namespace *ns,
					rcu_callback_t callback);
struct pid_namespace *rust_helper_pid_namespace_from_rcu(struct rcu_head *head);
struct pid_namespace *
rust_helper_pid_namespace_from_work(struct work_struct *work);
struct pid_namespace *rust_helper_pid_namespace_current_active(void);
void rust_helper_pid_namespace_schedule_destroy(struct pid_namespace *ns);
bool rust_helper_pid_namespace_is_init(const struct pid_namespace *ns);
bool rust_helper_pid_namespace_ns_capable(struct user_namespace *user_ns);

struct task_struct *rust_helper_pid_namespace_current(void);
bool rust_helper_pid_namespace_thread_group_leader(struct task_struct *task);
void rust_helper_pid_namespace_ignore_sigchld(void);
void rust_helper_pid_namespace_rcu_read_lock(void);
void rust_helper_pid_namespace_rcu_read_unlock(void);
void rust_helper_pid_namespace_tasklist_read_lock(void);
void rust_helper_pid_namespace_tasklist_read_unlock(void);
struct pid *rust_helper_pid_namespace_idr_next(struct pid_namespace *ns,
					       int *nr);
struct task_struct *rust_helper_pid_namespace_pid_task(struct pid *pid);
bool rust_helper_pid_namespace_fatal_signal_pending(struct task_struct *task);
void rust_helper_pid_namespace_group_kill(struct task_struct *task);
unsigned int rust_helper_pid_namespace_no_notify_save(void);
void rust_helper_pid_namespace_no_notify_restore(unsigned int flags);
void rust_helper_pid_namespace_clear_sigpending(void);
long rust_helper_pid_namespace_reap_one(void);
void rust_helper_pid_namespace_set_current_state(long state);
void rust_helper_pid_namespace_acct_exit(struct pid_namespace *ns);
void rust_helper_pid_namespace_set_group_exit_code(struct task_struct *task,
						   int code);
void rust_helper_pid_namespace_send_signal(struct task_struct *task);
void rust_helper_pid_namespace_task_lock(struct task_struct *task);
void rust_helper_pid_namespace_task_unlock(struct task_struct *task);

#ifdef CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST
#define RUST_PID_NAMESPACE_TEST_STAGE_ENTRY 0
#define RUST_PID_NAMESPACE_TEST_STAGE_PROGRESS 1
#define RUST_PID_NAMESPACE_TEST_STAGE_ROLLBACK 2
#define RUST_PID_NAMESPACE_TEST_STAGE_COMPLETE 3
#define RUST_PID_NAMESPACE_TEST_STAGE_COUNT 4

#define RUST_PID_NAMESPACE_TEST_ENTRY_CREATE_NAMESPACE 1
#define RUST_PID_NAMESPACE_TEST_ENTRY_DELAYED_FREE 2
#define RUST_PID_NAMESPACE_TEST_ENTRY_DESTROY_NAMESPACE 3
#define RUST_PID_NAMESPACE_TEST_ENTRY_DESTROY_WORK 4
#define RUST_PID_NAMESPACE_TEST_ENTRY_COPY 5
#define RUST_PID_NAMESPACE_TEST_ENTRY_PUT 6
#define RUST_PID_NAMESPACE_TEST_ENTRY_ZAP 7
#define RUST_PID_NAMESPACE_TEST_ENTRY_REBOOT 8
#define RUST_PID_NAMESPACE_TEST_ENTRY_PROCESS_GET 9
#define RUST_PID_NAMESPACE_TEST_ENTRY_CHILDREN_GET 10
#define RUST_PID_NAMESPACE_TEST_ENTRY_PROC_PUT 11
#define RUST_PID_NAMESPACE_TEST_ENTRY_ANCESTOR 12
#define RUST_PID_NAMESPACE_TEST_ENTRY_INSTALL 13
#define RUST_PID_NAMESPACE_TEST_ENTRY_PARENT 14
#define RUST_PID_NAMESPACE_TEST_ENTRY_OWNER 15
#define RUST_PID_NAMESPACE_TEST_ENTRY_COUNT 15

#define RUST_PID_NAMESPACE_TEST_COPY_SAME 1
#define RUST_PID_NAMESPACE_TEST_COPY_REJECT 2
#define RUST_PID_NAMESPACE_TEST_COPY_CREATE 3

#define RUST_PID_NAMESPACE_TEST_INSTALL_BAD_NEW_CAP 1
#define RUST_PID_NAMESPACE_TEST_INSTALL_BAD_CRED_CAP 2
#define RUST_PID_NAMESPACE_TEST_INSTALL_BAD_ANCESTOR 3
#define RUST_PID_NAMESPACE_TEST_INSTALL_OK 4

#define RUST_PID_NAMESPACE_TEST_REBOOT_NOOP 0
#define RUST_PID_NAMESPACE_TEST_REBOOT_RESTART 1
#define RUST_PID_NAMESPACE_TEST_REBOOT_HALT 2
#define RUST_PID_NAMESPACE_TEST_REBOOT_INVALID 3

void rust_pid_namespace_test_reset(void);
void rust_pid_namespace_test_scope(bool isolated);
void rust_pid_namespace_test_capture(bool active);
void rust_pid_namespace_test_fail_next(u32 entry, u32 stage);
u32 rust_pid_namespace_test_failure_count(void);
u32 rust_pid_namespace_test_count(u32 entry, u32 stage);
bool rust_pid_namespace_test_state_clear(void);
void rust_pid_namespace_test_exercise(u32 entry);
void rust_pid_namespace_test_observe_all(void);
u32 rust_pid_namespace_test_destroyed_count(void);
u32 rust_pid_namespace_test_copy_plan(u64 flags, bool active_matches);
u32 rust_pid_namespace_test_install_plan(bool new_capable, bool cred_capable,
					 bool ancestor);
u32 rust_pid_namespace_test_reboot_plan(bool is_init, int cmd);
#endif

#endif /* CONFIG_RUST_PID_NAMESPACE_STATE */

#endif /* _LINUX_PID_NAMESPACE_STATE_RUST_H */
