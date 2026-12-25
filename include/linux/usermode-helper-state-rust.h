/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_USERMODE_HELPER_STATE_RUST_H
#define _LINUX_USERMODE_HELPER_STATE_RUST_H

#include <linux/capability.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/gfp.h>
#include <linux/rwsem.h>
#include <linux/sched.h>
#include <linux/sysctl.h>
#include <linux/umh.h>
#include <linux/wait.h>

#define UMH_PATH_NULL 0
#define UMH_PATH_EMPTY 1
#define UMH_PATH_SET 2

#ifdef CONFIG_RUST_USERMODE_HELPER_STATE

void helper_lock(void);
void helper_unlock(void);
void call_usermodehelper_freeinfo(struct subprocess_info *info);
void umh_complete(struct subprocess_info *info);
int call_usermodehelper_exec_async(void *data);
void call_usermodehelper_exec_sync(struct subprocess_info *info);
void call_usermodehelper_exec_work(struct work_struct *work);

void rust_helper_umh_completion_init(struct completion *comp);
int rust_helper_umh_completion_wait(struct completion *comp,
				    unsigned int state);
void rust_helper_umh_completion_complete(struct completion *comp);

struct subprocess_info *rust_helper_umh_alloc_info(gfp_t gfp_mask);
void rust_helper_umh_free_info(struct subprocess_info *info);
void rust_helper_umh_init_work(struct subprocess_info *info,
			       void (*fn)(struct work_struct *));
void rust_helper_umh_set_path(struct subprocess_info *info, const char *path);
void rust_helper_umh_set_argv(struct subprocess_info *info, char **argv);
void rust_helper_umh_set_envp(struct subprocess_info *info, char **envp);
void rust_helper_umh_set_init(struct subprocess_info *info,
			      int (*fn)(struct subprocess_info *info,
					struct cred *new));
void rust_helper_umh_set_cleanup(struct subprocess_info *info,
				 void (*fn)(struct subprocess_info *info));
void rust_helper_umh_set_data(struct subprocess_info *info, void *data);
int rust_helper_umh_path_state(const struct subprocess_info *info);
void rust_helper_umh_set_complete(struct subprocess_info *info,
				  struct completion *comp);
struct completion *rust_helper_umh_xchg_complete(struct subprocess_info *info,
						 struct completion *comp);
int rust_helper_umh_get_wait(const struct subprocess_info *info);
void rust_helper_umh_set_wait(struct subprocess_info *info, int wait);
int rust_helper_umh_get_retval(const struct subprocess_info *info);
void rust_helper_umh_set_retval(struct subprocess_info *info, int retval);
int rust_helper_umh_invoke_init(struct subprocess_info *info, struct cred *new);
void rust_helper_umh_invoke_cleanup(struct subprocess_info *info);

void rust_helper_umh_flush_signals_current(void);
void rust_helper_umh_set_current_umask(unsigned short umask);
void rust_helper_umh_set_current_nice(int nice);
struct cred *rust_helper_umh_prepare_kernel_cred(void);
void rust_helper_umh_intersect_cred_caps(struct cred *new);
void rust_helper_umh_commit_creds(struct cred *new);
void rust_helper_umh_abort_creds(struct cred *new);
void rust_helper_umh_wait_for_initramfs(void);
int rust_helper_umh_kernel_execve(struct subprocess_info *info);
void __noreturn rust_helper_umh_do_exit(void);
int rust_helper_umh_user_mode_thread(int (*fn)(void *), void *data,
				     unsigned long flags);
void rust_helper_umh_kernel_wait(int pid, int *retval);
void rust_helper_umh_set_sigchld(bool ignore);
void rust_helper_umh_queue_work(struct subprocess_info *info);
struct subprocess_info *rust_helper_umh_work_to_info(struct work_struct *work);

void rust_helper_umh_down_read_sem(void);
void rust_helper_umh_up_read_sem(void);
void rust_helper_umh_down_write_sem(void);
void rust_helper_umh_up_write_sem(void);
void rust_helper_umh_wait_init(wait_queue_entry_t *wait);
void rust_helper_umh_prepare_wait(wait_queue_entry_t *wait, unsigned int state);
void rust_helper_umh_finish_wait(wait_queue_entry_t *wait);
void rust_helper_umh_schedule(void);
void rust_helper_umh_try_to_freeze(void);
long rust_helper_umh_schedule_timeout(long timeout);
unsigned int rust_helper_umh_read_disable_depth(void);
void rust_helper_umh_set_disable_depth(unsigned int depth);
void rust_helper_umh_wake_disable_waiters(void);
void rust_helper_umh_running_inc(void);
bool rust_helper_umh_running_dec_and_test(void);
void rust_helper_umh_wake_running_waiters(void);
long rust_helper_umh_wait_running_zero(void);

u64 rust_helper_umh_cap_read(kernel_cap_t *cap);
void rust_helper_umh_cap_intersect(kernel_cap_t *cap, u64 value);
void *rust_helper_umh_ctl_table_data(const struct ctl_table *table);
bool rust_helper_umh_capable_for_caps(void);
int rust_helper_umh_proc_doulongvec_data(const struct ctl_table *source,
					 void *data, int write, void *buffer,
					 size_t *lenp, loff_t *ppos);

#ifdef CONFIG_SYSCTL
int proc_cap_handler(const struct ctl_table *table, int write, void *buffer,
		     size_t *lenp, loff_t *ppos);
#endif

#endif /* CONFIG_RUST_USERMODE_HELPER_STATE */

#ifdef CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST

#define RUST_UMH_TEST_STAGE_READ_TRYLOCK 0
#define RUST_UMH_TEST_STAGE_READ_LOCK_WAIT 1
#define RUST_UMH_TEST_STAGE_READ_UNLOCK 2
#define RUST_UMH_TEST_STAGE_SET_DISABLE 3
#define RUST_UMH_TEST_STAGE_DISABLE 4
#define RUST_UMH_TEST_STAGE_HELPER_LOCK 5
#define RUST_UMH_TEST_STAGE_HELPER_UNLOCK 6
#define RUST_UMH_TEST_STAGE_FREE_INFO 7
#define RUST_UMH_TEST_STAGE_COMPLETE 8
#define RUST_UMH_TEST_STAGE_EXEC_ASYNC 9
#define RUST_UMH_TEST_STAGE_EXEC_SYNC 10
#define RUST_UMH_TEST_STAGE_EXEC_WORK 11
#define RUST_UMH_TEST_STAGE_SETUP 12
#define RUST_UMH_TEST_STAGE_EXEC 13
#define RUST_UMH_TEST_STAGE_CALL 14
#define RUST_UMH_TEST_STAGE_PROC_CAP 15
#define RUST_UMH_TEST_STAGE_SETUP_ALLOC 16
#define RUST_UMH_TEST_STAGE_EXEC_QUEUE 17
#define RUST_UMH_TEST_STAGE_COUNT 18

#define RUST_UMH_TEST_ENTRY_COUNT 16

#define UMH_TEST_BRIDGE_RESET 0
#define UMH_TEST_BRIDGE_ENABLE 1
#define UMH_TEST_BRIDGE_SET_DISABLED 2
#define UMH_TEST_BRIDGE_GET_DISABLED 3
#define UMH_TEST_BRIDGE_GET_RUNNING 4
#define UMH_TEST_BRIDGE_SET_RUNNING 5
#define UMH_TEST_BRIDGE_SET_TIMEOUT 6
#define UMH_TEST_BRIDGE_CALL_BSET 7
#define UMH_TEST_BRIDGE_CALL_INHERITABLE 8
#define UMH_TEST_BRIDGE_GET_BSET 9
#define UMH_TEST_BRIDGE_GET_INHERITABLE 10
#define UMH_TEST_BRIDGE_SET_BSET 11
#define UMH_TEST_BRIDGE_SET_INHERITABLE 12
#define UMH_TEST_BRIDGE_CAN_WRITE_CAPS 13
#define UMH_TEST_BRIDGE_HELPER_LOCK 14
#define UMH_TEST_BRIDGE_HELPER_UNLOCK 15
#define UMH_TEST_BRIDGE_EXEC_WORK 16
#define UMH_TEST_BRIDGE_FREE_INFO 17

struct umh_proc_call {
	int write;
	char *buffer;
	size_t len;
	loff_t pos;
};

long usermode_helper_state_test_bridge(int command, unsigned long arg0,
				       unsigned long arg1, unsigned long arg2);

#ifdef CONFIG_RUST_USERMODE_HELPER_STATE
void rust_usermode_helper_state_test_reset(void);
unsigned int rust_usermode_helper_state_test_count(unsigned int stage);
unsigned int rust_usermode_helper_state_test_failure_count(void);
void rust_usermode_helper_state_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST */

#endif /* _LINUX_USERMODE_HELPER_STATE_RUST_H */
