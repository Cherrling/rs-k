/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TIME_NAMESPACE_STATE_RUST_H
#define _LINUX_TIME_NAMESPACE_STATE_RUST_H

#include <linux/file.h>
#include <linux/ktime.h>
#include <linux/ns_common.h>
#include <linux/nsproxy.h>
#include <linux/proc_ns.h>
#include <linux/sched.h>
#include <linux/seq_file.h>
#include <linux/spinlock.h>
#include <linux/time64.h>
#include <linux/time_namespace.h>
#include <linux/user_namespace.h>

struct time_namespace_state_view {
	struct user_namespace *user_ns;
	struct ucounts *ucounts;
	struct timespec64 monotonic;
	struct timespec64 boottime;
	bool frozen_offsets;
};

struct time_namespace_state_metadata {
	struct user_namespace *user_ns;
	struct ucounts *ucounts;
};

struct time_namespace_state_offsets {
	struct timespec64 monotonic;
	struct timespec64 boottime;
};

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE

struct ns_common *timens_get(struct task_struct *task);
struct ns_common *timens_for_children_get(struct task_struct *task);
void timens_put(struct ns_common *ns);
int timens_install(struct nsset *nsset, struct ns_common *new);
struct user_namespace *timens_owner(struct ns_common *ns);

void rust_helper_time_namespace_state_metadata(
	const struct time_namespace *ns,
	struct time_namespace_state_metadata *metadata);
void rust_helper_time_namespace_state_offsets(
	const struct time_namespace *ns,
	struct time_namespace_state_offsets *offsets);
bool rust_helper_time_namespace_state_frozen(const struct time_namespace *ns);
void rust_helper_time_namespace_state_set_user_ns(
	struct time_namespace *ns, struct user_namespace *user_ns);
void rust_helper_time_namespace_state_set_ucounts(struct time_namespace *ns,
						  struct ucounts *ucounts);
void rust_helper_time_namespace_state_set_monotonic(
	struct time_namespace *ns, const struct timespec64 *offset);
void rust_helper_time_namespace_state_set_boottime(
	struct time_namespace *ns, const struct timespec64 *offset);
void rust_helper_time_namespace_state_set_frozen(struct time_namespace *ns,
						 bool frozen_offsets);

struct time_namespace *rust_helper_time_namespace_state_alloc(void);
void rust_helper_time_namespace_state_free(struct time_namespace *ns);
int rust_helper_time_namespace_state_common_init(struct time_namespace *ns);
void rust_helper_time_namespace_state_common_free(struct time_namespace *ns);
void rust_helper_time_namespace_state_tree_add(struct time_namespace *ns);
void rust_helper_time_namespace_state_tree_remove(struct time_namespace *ns);
struct ucounts *
rust_helper_time_namespace_state_inc_ucount(struct user_namespace *user_ns);
void rust_helper_time_namespace_state_dec_ucount(struct ucounts *ucounts);
struct user_namespace *
rust_helper_time_namespace_state_get_user_ns(struct user_namespace *user_ns);
void rust_helper_time_namespace_state_put_user_ns(
	struct user_namespace *user_ns);
int rust_helper_time_namespace_state_vdso_alloc(struct time_namespace *ns);
void rust_helper_time_namespace_state_vdso_free(struct time_namespace *ns);
void rust_helper_time_namespace_state_free_rcu(struct time_namespace *ns);

void rust_helper_time_namespace_state_ref_inc(struct time_namespace *ns);
bool rust_helper_time_namespace_state_ref_put(struct time_namespace *ns);
struct ns_common *
rust_helper_time_namespace_state_common(struct time_namespace *ns);
struct time_namespace *
rust_helper_time_namespace_state_from_common(struct ns_common *ns);

void rust_helper_time_namespace_state_task_lock(struct task_struct *task);
void rust_helper_time_namespace_state_task_unlock(struct task_struct *task);
struct nsproxy *
rust_helper_time_namespace_state_task_nsproxy(struct task_struct *task);
struct time_namespace *
rust_helper_time_namespace_state_nsproxy_current(struct nsproxy *nsproxy);
struct time_namespace *
rust_helper_time_namespace_state_nsproxy_children(struct nsproxy *nsproxy);
void rust_helper_time_namespace_state_set_nsproxy_current(
	struct nsproxy *nsproxy, struct time_namespace *ns);
void rust_helper_time_namespace_state_set_nsproxy_children(
	struct nsproxy *nsproxy, struct time_namespace *ns);
struct nsproxy *
rust_helper_time_namespace_state_nsset_nsproxy(struct nsset *nsset);
struct user_namespace *
rust_helper_time_namespace_state_nsset_cred_user_ns(struct nsset *nsset);
bool rust_helper_time_namespace_state_current_single_threaded(void);
bool rust_helper_time_namespace_state_ns_capable(struct user_namespace *user_ns,
						 int cap);
bool rust_helper_time_namespace_state_file_ns_capable(
	struct file *file, struct user_namespace *user_ns, int cap);
void rust_helper_time_namespace_state_timens_commit(struct task_struct *task,
						    struct time_namespace *ns);

void rust_helper_time_namespace_state_monotonic_now(struct timespec64 *ts);
void rust_helper_time_namespace_state_boottime_now(struct timespec64 *ts);
ktime_t
rust_helper_time_namespace_state_timespec_to_ktime(const struct timespec64 *ts);
void rust_helper_time_namespace_state_mutex_lock(void);
void rust_helper_time_namespace_state_mutex_unlock(void);
void rust_helper_time_namespace_state_seq_offset(struct seq_file *m,
						 const char *clock,
						 const struct timespec64 *ts);
struct time_namespace *rust_helper_time_namespace_state_err_ptr(long error);

#endif /* CONFIG_RUST_TIME_NAMESPACE_STATE */

#if defined(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST) && \
	defined(CONFIG_RUST_TIME_NAMESPACE_STATE)

struct time_namespace_state_test_context {
	struct time_namespace_state_view view;
	struct ns_common common;
	struct task_struct *owners[4];
	unsigned long current_ns_token;
	unsigned long child_ns_token;
	unsigned long allocated_ns_token;
	unsigned long user_token;
	unsigned long ucounts_token;
	unsigned long nsproxy_token;
	unsigned long nsset_token;
	unsigned long nsset_user_token;
	unsigned long returned_common_token;
	struct timespec64 monotonic_now;
	struct timespec64 boottime_now;
	struct timespec64 seq_values[8];
	unsigned int seq_clocks[8];
	unsigned int seq_calls;
	unsigned int alloc_calls;
	unsigned int free_calls;
	unsigned int common_init_calls;
	unsigned int common_free_calls;
	unsigned int tree_add_calls;
	unsigned int tree_remove_calls;
	unsigned int ucount_inc_calls;
	unsigned int ucount_dec_calls;
	unsigned int user_get_calls;
	unsigned int user_put_calls;
	unsigned int vdso_alloc_calls;
	unsigned int vdso_free_calls;
	unsigned int free_rcu_calls;
	unsigned int ref_inc_calls;
	unsigned int ref_put_calls;
	unsigned int task_lock_calls;
	unsigned int task_unlock_calls;
	unsigned int nsproxy_set_current_calls;
	unsigned int nsproxy_set_children_calls;
	unsigned int commit_calls;
	unsigned int mutex_lock_calls;
	unsigned int mutex_unlock_calls;
	unsigned int monotonic_now_calls;
	unsigned int boottime_now_calls;
	unsigned int release_count;
	unsigned int release_steps[8];
	unsigned int op_count;
	unsigned int op_steps[64];
	unsigned int capability_calls;
	unsigned int ref_put_result;
	bool active;
	bool single_threaded;
	bool namespace_admin;
	bool cred_admin;
	bool file_capability;
	raw_spinlock_t lock;
};

bool time_namespace_state_test_active(void);
void time_namespace_state_test_attach(
	struct time_namespace_state_test_context *ctx);
void time_namespace_state_test_detach(
	struct time_namespace_state_test_context *ctx);
void time_namespace_state_test_add_owner(struct task_struct *task);
void time_namespace_state_test_clear_owner(struct task_struct *task);
void time_namespace_state_test_clear_counts(
	struct time_namespace_state_test_context *ctx);
struct time_namespace *time_namespace_state_test_current_namespace(
	struct time_namespace_state_test_context *ctx);
struct time_namespace *time_namespace_state_test_child_namespace(
	struct time_namespace_state_test_context *ctx);
struct time_namespace *time_namespace_state_test_allocated_namespace(
	struct time_namespace_state_test_context *ctx);
struct nsproxy *time_namespace_state_test_nsproxy(
	struct time_namespace_state_test_context *ctx);
struct nsset *
time_namespace_state_test_nsset(struct time_namespace_state_test_context *ctx);

#define TIME_NAMESPACE_STATE_TEST_ENTRY_DO_TIMENS 0
#define TIME_NAMESPACE_STATE_TEST_ENTRY_COPY 1
#define TIME_NAMESPACE_STATE_TEST_ENTRY_FREE 2
#define TIME_NAMESPACE_STATE_TEST_ENTRY_FORK 3
#define TIME_NAMESPACE_STATE_TEST_ENTRY_PROC_SHOW 4
#define TIME_NAMESPACE_STATE_TEST_ENTRY_PROC_SET 5
#define TIME_NAMESPACE_STATE_TEST_ENTRY_INIT 6
#define TIME_NAMESPACE_STATE_TEST_ENTRY_GET 7
#define TIME_NAMESPACE_STATE_TEST_ENTRY_GET_CHILDREN 8
#define TIME_NAMESPACE_STATE_TEST_ENTRY_PUT 9
#define TIME_NAMESPACE_STATE_TEST_ENTRY_INSTALL 10
#define TIME_NAMESPACE_STATE_TEST_ENTRY_OWNER 11
#define TIME_NAMESPACE_STATE_TEST_ENTRY_COUNT 12

#define TIME_NAMESPACE_STATE_TEST_STAGE_ENTRY 0
#define TIME_NAMESPACE_STATE_TEST_STAGE_PROGRESS 1
#define TIME_NAMESPACE_STATE_TEST_STAGE_ROLLBACK 2
#define TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE 3
#define TIME_NAMESPACE_STATE_TEST_STAGE_FAILURE 4
#define TIME_NAMESPACE_STATE_TEST_STAGE_COUNT 5

#define TIME_NAMESPACE_STATE_TEST_FAILURE_UCOUNT 0
#define TIME_NAMESPACE_STATE_TEST_FAILURE_ALLOC 1
#define TIME_NAMESPACE_STATE_TEST_FAILURE_VDSO 2
#define TIME_NAMESPACE_STATE_TEST_FAILURE_COMMON 3

#define TIME_NAMESPACE_STATE_TEST_RELEASE_TREE 1
#define TIME_NAMESPACE_STATE_TEST_RELEASE_UCOUNT 2
#define TIME_NAMESPACE_STATE_TEST_RELEASE_USER 3
#define TIME_NAMESPACE_STATE_TEST_RELEASE_COMMON 4
#define TIME_NAMESPACE_STATE_TEST_RELEASE_VDSO 5
#define TIME_NAMESPACE_STATE_TEST_RELEASE_RCU 6

#define TIME_NAMESPACE_STATE_TEST_OP_TREE_ADD 1
#define TIME_NAMESPACE_STATE_TEST_OP_TREE_REMOVE 2
#define TIME_NAMESPACE_STATE_TEST_OP_ALLOC 3
#define TIME_NAMESPACE_STATE_TEST_OP_COMMON_INIT 4
#define TIME_NAMESPACE_STATE_TEST_OP_GET_USER 5
#define TIME_NAMESPACE_STATE_TEST_OP_SET_USER 6
#define TIME_NAMESPACE_STATE_TEST_OP_SET_UCOUNTS 7
#define TIME_NAMESPACE_STATE_TEST_OP_SET_MONOTONIC 8
#define TIME_NAMESPACE_STATE_TEST_OP_SET_BOOTTIME 9
#define TIME_NAMESPACE_STATE_TEST_OP_SET_FROZEN 10
#define TIME_NAMESPACE_STATE_TEST_OP_REF_INC 11
#define TIME_NAMESPACE_STATE_TEST_OP_REF_PUT 12
#define TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK 13
#define TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK 14
#define TIME_NAMESPACE_STATE_TEST_OP_SET_CURRENT 15
#define TIME_NAMESPACE_STATE_TEST_OP_SET_CHILDREN 16
#define TIME_NAMESPACE_STATE_TEST_OP_COMMIT 17
#define TIME_NAMESPACE_STATE_TEST_OP_MUTEX_LOCK 18
#define TIME_NAMESPACE_STATE_TEST_OP_MUTEX_UNLOCK 19
#define TIME_NAMESPACE_STATE_TEST_OP_SEQ 20
#define TIME_NAMESPACE_STATE_TEST_OP_GET_UCOUNTS 21
#define TIME_NAMESPACE_STATE_TEST_OP_PUT_UCOUNTS 22
#define TIME_NAMESPACE_STATE_TEST_OP_VDSO_ALLOC 23
#define TIME_NAMESPACE_STATE_TEST_OP_VDSO_FREE 24
#define TIME_NAMESPACE_STATE_TEST_OP_FREE_RCU 25
#define TIME_NAMESPACE_STATE_TEST_OP_FREE 26
#define TIME_NAMESPACE_STATE_TEST_OP_COMMON_FREE 27
#define TIME_NAMESPACE_STATE_TEST_OP_PUT_USER 28
#define TIME_NAMESPACE_STATE_TEST_OP_MONOTONIC_READ 29
#define TIME_NAMESPACE_STATE_TEST_OP_BOOTTIME_READ 30

void rust_time_namespace_state_test_reset(void);
void rust_time_namespace_state_test_fail_next(unsigned int failure);
unsigned int rust_time_namespace_state_test_failure_count(void);
unsigned int rust_time_namespace_state_test_count(unsigned int entry,
						  unsigned int stage);

#endif /* KUnit tests and native time namespace state */

#endif /* _LINUX_TIME_NAMESPACE_STATE_RUST_H */
