/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_UNSHARE_SETNS_STATE_RUST_H
#define _LINUX_UNSHARE_SETNS_STATE_RUST_H

#include <linux/types.h>

struct cred;
struct cgroup_namespace;
struct files_struct;
struct file;
struct fs_struct;
struct ipc_namespace;
struct mnt_namespace;
struct net;
struct ns_common;
struct nsproxy;
struct nsset;
struct pid;
struct pid_namespace;
struct task_struct;
struct time_namespace;
struct user_namespace;
struct uts_namespace;

int ksys_setns(struct file *file, int flags);
int ksys_unshare(unsigned long unshare_flags);
int check_setns_flags(unsigned long flags);

#ifdef CONFIG_RUST_UNSHARE_SETNS_STATE

int prepare_nsset(unsigned int flags, struct nsset *nsset);
int validate_nsset(struct nsset *nsset, struct pid *pid);
void commit_nsset(struct nsset *nsset);
void put_nsset(struct nsset *nsset);

int rust_helper_unshare_check_flags(unsigned long flags);
void rust_helper_unshare_check_fs_state(unsigned long flags);
int rust_helper_unshare_prepare_fs(unsigned long flags,
				   struct fs_struct **new_fs);
int rust_helper_unshare_prepare_fd(unsigned long flags,
				   struct files_struct **new_fd);
int rust_helper_unshare_set_cred_ucounts(struct cred *cred);
void rust_helper_unshare_exit_sem(struct task_struct *task);
void rust_helper_unshare_exit_shm(struct task_struct *task);
void rust_helper_unshare_init_shm(struct task_struct *task);
struct fs_struct *rust_helper_unshare_switch_fs(struct fs_struct *new_fs);
void rust_helper_unshare_free_fs(struct fs_struct *fs);
void rust_helper_unshare_switch_files(struct task_struct *task,
				      struct files_struct **new_files);
void rust_helper_unshare_put_files(struct files_struct *files);
void rust_helper_unshare_commit_creds(struct cred *cred);
void rust_helper_unshare_put_cred(struct cred *cred);
void rust_helper_unshare_perf_event_namespaces(struct task_struct *task);
struct task_struct *rust_helper_unshare_current(void);

unsigned long rust_helper_setns_supported_flags(void);
unsigned long rust_helper_setns_all_flags(void);
int rust_helper_setns_file_kind(struct file *file, struct ns_common **ns,
				struct pid **pid);
unsigned int rust_helper_setns_ns_type(const struct ns_common *ns);

#define RUST_SETNS_FILE_INVALID 0
#define RUST_SETNS_FILE_PROC_NS 1
#define RUST_SETNS_FILE_PIDFD 2

void rust_helper_setns_init_nsset(struct nsset *nsset);
void rust_helper_setns_set_flags(struct nsset *nsset, unsigned int flags);
unsigned int rust_helper_setns_flags(const struct nsset *nsset);
void rust_helper_setns_set_proxy(struct nsset *nsset, struct nsproxy *proxy);
struct nsproxy *rust_helper_setns_proxy(const struct nsset *nsset);
void rust_helper_setns_set_cred(struct nsset *nsset, const struct cred *cred);
struct cred *rust_helper_setns_cred(struct nsset *nsset);
void rust_helper_setns_set_fs(struct nsset *nsset, struct fs_struct *fs);
struct fs_struct *rust_helper_setns_fs(const struct nsset *nsset);

struct cred *rust_helper_setns_prepare_creds(void);
struct cred *rust_helper_setns_current_cred(void);
void rust_helper_setns_put_cred(const struct cred *cred);
struct fs_struct *rust_helper_setns_current_fs(void);
struct fs_struct *rust_helper_setns_copy_fs(struct fs_struct *fs);
void rust_helper_setns_free_fs(struct fs_struct *fs);
struct task_struct *rust_helper_setns_current(void);

int rust_helper_setns_install(struct nsset *nsset, struct ns_common *ns);
void rust_helper_setns_rcu_read_lock(void);
void rust_helper_setns_rcu_read_unlock(void);
struct task_struct *rust_helper_setns_pid_task(struct pid *pid);
bool rust_helper_setns_ptrace_may_access(struct task_struct *task);
struct nsproxy *rust_helper_setns_get_target_proxy(struct task_struct *task);
struct pid_namespace *
rust_helper_setns_get_target_pid_ns(struct task_struct *task);
struct user_namespace *
rust_helper_setns_get_target_user_ns(struct task_struct *task);
void rust_helper_setns_put_pid_ns(struct pid_namespace *ns);
void rust_helper_setns_put_user_ns(struct user_namespace *ns);
struct ns_common *rust_helper_setns_mnt_common(struct mnt_namespace *ns);
struct ns_common *rust_helper_setns_user_common(struct user_namespace *ns);
struct ns_common *rust_helper_setns_uts_common(struct uts_namespace *ns);
struct ns_common *rust_helper_setns_ipc_common(struct ipc_namespace *ns);
struct ns_common *rust_helper_setns_pid_common(struct pid_namespace *ns);
struct ns_common *rust_helper_setns_cgroup_common(struct cgroup_namespace *ns);
struct ns_common *rust_helper_setns_net_common(struct net *ns);
struct ns_common *rust_helper_setns_time_common(struct time_namespace *ns);

void rust_helper_setns_commit_creds(struct cred *cred);
void rust_helper_setns_set_fs_root(struct fs_struct *fs,
				   const struct fs_struct *new_fs);
void rust_helper_setns_set_fs_pwd(struct fs_struct *fs,
				  const struct fs_struct *new_fs);
void rust_helper_setns_exit_sem(struct task_struct *task);
void rust_helper_setns_timens_commit(struct task_struct *task,
				     struct time_namespace *ns);
void rust_helper_setns_perf_event_namespaces(struct task_struct *task);

#ifdef CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST
#define RUST_UNSHARE_SETNS_TEST_SETNS_ENTRY 0
#define RUST_UNSHARE_SETNS_TEST_SETNS_FILE 1
#define RUST_UNSHARE_SETNS_TEST_SETNS_FLAGS 2
#define RUST_UNSHARE_SETNS_TEST_SETNS_PREPARE_PROXY 3
#define RUST_UNSHARE_SETNS_TEST_SETNS_PREPARE_CRED 4
#define RUST_UNSHARE_SETNS_TEST_SETNS_PREPARE_FS 5
#define RUST_UNSHARE_SETNS_TEST_SETNS_VALIDATE_TARGET 6
#define RUST_UNSHARE_SETNS_TEST_SETNS_VALIDATE_NS 7
#define RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_CRED 8
#define RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_FS 9
#define RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_IPC 10
#define RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_TIME 11
#define RUST_UNSHARE_SETNS_TEST_SETNS_COMMIT_PROXY 12
#define RUST_UNSHARE_SETNS_TEST_SETNS_CLEANUP 13
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_ENTRY 14
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_FLAGS 15
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_FS 16
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_FD 17
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_USER_NS 18
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_NSPROXY 19
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_UCOUNTS 20
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_SEM 21
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_IPC 22
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_FS 23
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_PROXY 24
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_FD 25
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMMIT_CRED 26
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_COMPLETE 27
#define RUST_UNSHARE_SETNS_TEST_UNSHARE_CLEANUP 28
#define RUST_UNSHARE_SETNS_TEST_STAGE_COUNT 29

void rust_unshare_setns_test_reset(void);
u32 rust_unshare_setns_test_count(u32 stage);
u32 rust_unshare_setns_test_failure_count(void);
void rust_unshare_setns_test_fail_next(u32 stage);
int rust_unshare_setns_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_UNSHARE_SETNS_STATE */

#endif /* _LINUX_UNSHARE_SETNS_STATE_RUST_H */
