/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SECCOMP_FILTER_STATE_RUST_H
#define _LINUX_SECCOMP_FILTER_STATE_RUST_H

#include <linux/err.h>
#include <linux/seccomp.h>
#include <linux/types.h>

struct file;
struct seccomp_data;
struct seccomp_filter;
struct sock_fprog;

#define RUST_SECCOMP_MODE_DEAD (SECCOMP_MODE_FILTER + 1)
#define RUST_SECCOMP_MAX_INSNS_PER_PATH ((1 << 18) / 8)
#define RUST_SECCOMP_MAX_ERRNO MAX_ERRNO

#define RUST_SECCOMP_TRACE_SKIP 0
#define RUST_SECCOMP_TRACE_RECHECK 1
#define RUST_SECCOMP_TRACE_ENOSYS (-ENOSYS)

struct rust_seccomp_filter_result {
	struct seccomp_filter *filter;
	long error;
};

struct rust_seccomp_listener {
	struct file *file;
	int fd;
	long error;
};

#ifdef CONFIG_RUST_SECCOMP_FILTER_STATE

long do_seccomp(unsigned int op, unsigned int flags, void __user *uargs);

bool rust_helper_seccomp_ptrace_suspended(void);
int rust_helper_seccomp_mode(void);
int rust_helper_seccomp_syscall_number(void);
void rust_helper_seccomp_read_barrier(void);
void rust_helper_seccomp_populate_data(struct seccomp_data *sd);
u32 rust_helper_seccomp_run_filters(const struct seccomp_data *sd,
				    struct seccomp_filter **match);
void rust_helper_seccomp_set_errno(u32 data);
void rust_helper_seccomp_force_trap(int this_syscall, u32 data);
int rust_helper_seccomp_trace(int this_syscall, u32 data, int *next_syscall);
int rust_helper_seccomp_user_notification(int this_syscall,
					  struct seccomp_filter *match,
					  const struct seccomp_data *sd);
void rust_helper_seccomp_log(int this_syscall, long signr, u32 action,
			     bool requested);
bool rust_helper_seccomp_filter_log(const struct seccomp_filter *filter);
void rust_helper_seccomp_kill(int this_syscall, u32 data, u32 action);
void rust_helper_seccomp_strict(int this_syscall);
void __noreturn rust_helper_seccomp_dead_mode(void);
void __noreturn rust_helper_seccomp_invalid_mode(void);

int rust_helper_seccomp_copy_user_filter(const char __user *user_filter,
					 struct sock_fprog *fprog);
bool rust_helper_seccomp_filter_allowed(void);
/* clang-format off */
void rust_helper_seccomp_build_filter(struct sock_fprog *fprog,
				      struct rust_seccomp_filter_result *result);
/* clang-format on */
void rust_helper_seccomp_free_filter(struct seccomp_filter *filter);
u32 rust_helper_seccomp_filter_program_len(const struct seccomp_filter *filter);
struct seccomp_filter *rust_helper_seccomp_current_filter(void);
/* clang-format off */
struct seccomp_filter *
rust_helper_seccomp_filter_prev(const struct seccomp_filter *filter);
/* clang-format on */
void rust_helper_seccomp_filter_set_flags(struct seccomp_filter *filter,
					  bool log, bool wait_killable_recv);
void rust_helper_seccomp_filter_attach_prepare(struct seccomp_filter *filter,
					       struct seccomp_filter *prev);
void rust_helper_seccomp_filter_attach_cancel(struct seccomp_filter *filter);
void rust_helper_seccomp_filter_publish(struct seccomp_filter *filter);

void rust_helper_seccomp_sighand_lock(void);
void rust_helper_seccomp_sighand_unlock(void);
bool rust_helper_seccomp_may_assign_mode(unsigned long mode);
void rust_helper_seccomp_assign_mode(unsigned long mode, unsigned long flags);
void rust_helper_seccomp_assign_strict_mode(void);
int rust_helper_seccomp_cred_guard_lock(void);
void rust_helper_seccomp_cred_guard_unlock(void);
bool rust_helper_seccomp_duplicate_listener(const struct seccomp_filter *filter);
long rust_helper_seccomp_can_sync_threads(void);
void rust_helper_seccomp_sync_threads(unsigned long flags);

/* clang-format off */
void rust_helper_seccomp_prepare_listener(struct seccomp_filter *filter,
					  struct rust_seccomp_listener *listener);
/* clang-format on */
void rust_helper_seccomp_abort_listener(struct rust_seccomp_listener *listener,
					struct seccomp_filter *filter);
long rust_helper_seccomp_commit_listener(struct rust_seccomp_listener *listener);
long rust_helper_seccomp_get_action_avail(const void __user *uaction);
long rust_helper_seccomp_get_notif_sizes(void __user *usizes);

#ifdef CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST
#define RUST_SECCOMP_TEST_OP_ENTRY 0
#define RUST_SECCOMP_TEST_OP_STRICT_FLAGS 1
#define RUST_SECCOMP_TEST_OP_STRICT 2
#define RUST_SECCOMP_TEST_OP_FILTER 3
#define RUST_SECCOMP_TEST_OP_ACTION_AVAIL 4
#define RUST_SECCOMP_TEST_OP_NOTIF_SIZES 5
#define RUST_SECCOMP_TEST_STRICT_MAY_ASSIGN 6
#define RUST_SECCOMP_TEST_STRICT_ASSIGN 7
#define RUST_SECCOMP_TEST_FILTER_FLAGS 8
#define RUST_SECCOMP_TEST_FILTER_TSYNC_LISTENER 9
#define RUST_SECCOMP_TEST_FILTER_WAIT 10
#define RUST_SECCOMP_TEST_FILTER_COPY 11
#define RUST_SECCOMP_TEST_LISTENER_PREPARE 12
#define RUST_SECCOMP_TEST_CRED_GUARD 13
#define RUST_SECCOMP_TEST_SIGHAND_LOCK 14
#define RUST_SECCOMP_TEST_FILTER_MAY_ASSIGN 15
#define RUST_SECCOMP_TEST_FILTER_DUPLICATE 16
#define RUST_SECCOMP_TEST_FILTER_PATH 17
#define RUST_SECCOMP_TEST_FILTER_SYNC_CHECK 18
#define RUST_SECCOMP_TEST_FILTER_FLAGS_STORE 19
#define RUST_SECCOMP_TEST_FILTER_ATTACH 20
#define RUST_SECCOMP_TEST_FILTER_PUBLISH 21
#define RUST_SECCOMP_TEST_FILTER_SYNC 22
#define RUST_SECCOMP_TEST_FILTER_MODE_ASSIGN 23
#define RUST_SECCOMP_TEST_LISTENER_COMMIT 24
#define RUST_SECCOMP_TEST_FILTER_CLEANUP 25
#define RUST_SECCOMP_TEST_FILTER_FREE 26
#define RUST_SECCOMP_TEST_ACTION_ENTRY 27
#define RUST_SECCOMP_TEST_ACTION_SUSPENDED 28
#define RUST_SECCOMP_TEST_ACTION_SYSCALL 29
#define RUST_SECCOMP_TEST_ACTION_STRICT 30
#define RUST_SECCOMP_TEST_ACTION_FILTER 31
#define RUST_SECCOMP_TEST_ACTION_READ 32
#define RUST_SECCOMP_TEST_ACTION_POPULATE 33
#define RUST_SECCOMP_TEST_ACTION_RUN 34
#define RUST_SECCOMP_TEST_ACTION_ERRNO 35
#define RUST_SECCOMP_TEST_ACTION_TRAP 36
#define RUST_SECCOMP_TEST_ACTION_TRACE_NO_TRACER 37
#define RUST_SECCOMP_TEST_ACTION_TRACE_EVENT 38
#define RUST_SECCOMP_TEST_ACTION_TRACE_RECHECK 39
#define RUST_SECCOMP_TEST_ACTION_USER_NOTIF 40
#define RUST_SECCOMP_TEST_ACTION_LOG 41
#define RUST_SECCOMP_TEST_ACTION_ALLOW 42
#define RUST_SECCOMP_TEST_ACTION_KILL 43
#define RUST_SECCOMP_TEST_ACTION_SKIP 44
#define RUST_SECCOMP_TEST_ACTION_DEAD 45
#define RUST_SECCOMP_TEST_ACTION_INVALID 46
#define RUST_SECCOMP_TEST_FILTER_LENGTH 47
#define RUST_SECCOMP_TEST_FILTER_PRIVILEGE 48
#define RUST_SECCOMP_TEST_FILTER_BUILD 49
#define RUST_SECCOMP_TEST_STAGE_COUNT 50

#define RUST_SECCOMP_TEST_ACTION_ERRNO_CLASS 0
#define RUST_SECCOMP_TEST_ACTION_TRAP_CLASS 1
#define RUST_SECCOMP_TEST_ACTION_TRACE_CLASS 2
#define RUST_SECCOMP_TEST_ACTION_USER_NOTIF_CLASS 3
#define RUST_SECCOMP_TEST_ACTION_LOG_CLASS 4
#define RUST_SECCOMP_TEST_ACTION_ALLOW_CLASS 5
#define RUST_SECCOMP_TEST_ACTION_KILL_CLASS 6

void rust_seccomp_filter_state_test_reset(void);
u32 rust_seccomp_filter_state_test_count(u32 stage);
u32 rust_seccomp_filter_state_test_failure_count(void);
void rust_seccomp_filter_state_test_fail_next(u32 stage);
int rust_seccomp_filter_state_test_simulate_failure(u32 stage);
u32 rust_seccomp_filter_state_test_classify(u32 action);
u32 rust_seccomp_filter_state_test_filter_data(u32 data);
#endif

#endif /* CONFIG_RUST_SECCOMP_FILTER_STATE */

#endif /* _LINUX_SECCOMP_FILTER_STATE_RUST_H */
