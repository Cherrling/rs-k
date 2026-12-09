/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_AUDIT_SYSCALL_STATE_RUST_H
#define _LINUX_AUDIT_SYSCALL_STATE_RUST_H

#include <linux/audit.h>
#include <linux/types.h>

struct audit_context;

#define RUST_AUDIT_STATE_DISABLED 0
#define RUST_AUDIT_STATE_BUILD 1
#define RUST_AUDIT_STATE_RECORD 2

#define RUST_AUDIT_CTX_UNUSED 0
#define RUST_AUDIT_CTX_SYSCALL 1
#define RUST_AUDIT_CTX_URING 2

struct rust_audit_context_snapshot {
	int kind;
	int state;
	int current_state;
	int dummy;
	int major;
	int arch;
	unsigned long argv[4];
	u64 prio;
	long return_code;
	int return_valid;
	unsigned int name_count;
	s64 stamp_sec;
	long stamp_nsec;
};

#ifdef CONFIG_RUST_AUDIT_SYSCALL_STATE

struct audit_context *rust_helper_audit_current_context(void);
bool rust_helper_audit_enabled(void);
int rust_helper_audit_context_kind(const struct audit_context *context);
unsigned int
rust_helper_audit_context_name_count(const struct audit_context *context);
int rust_helper_audit_context_state(const struct audit_context *context);
int rust_helper_audit_context_current_state(const struct audit_context *context);
int rust_helper_audit_rule_count(void);
void rust_helper_audit_context_set_dummy(struct audit_context *context,
					 bool dummy);
void rust_helper_audit_context_clear_prio(struct audit_context *context);
bool rust_helper_auditd_test_current(void);
void rust_helper_audit_invalid_entry(void);
void rust_helper_audit_prepare_entry(struct audit_context *context, int major,
				     unsigned long a1, unsigned long a2,
				     unsigned long a3, unsigned long a4,
				     int state);
bool rust_helper_audit_context_dummy(const struct audit_context *context);
bool rust_helper_audit_context_killed_trees(const struct audit_context *context);
void rust_helper_audit_kill_trees(struct audit_context *context);
void rust_helper_audit_return_fixup(struct audit_context *context, int success,
				    long return_code);
void rust_helper_audit_filter_syscall(struct audit_context *context);
void rust_helper_audit_filter_inodes(struct audit_context *context);
void rust_helper_audit_log_exit(void);
void rust_helper_audit_reset_context(struct audit_context *context);

#endif /* CONFIG_RUST_AUDIT_SYSCALL_STATE */

#ifdef CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST

struct audit_context *rust_audit_test_context_new(int state);
void rust_audit_test_context_free(struct audit_context *context);
void rust_audit_test_set_context(struct audit_context *context);
struct audit_context *rust_audit_test_get_context(void);
void rust_audit_test_set_enabled(bool enabled);
void rust_audit_test_set_rules(int rules);
void rust_audit_test_snapshot(const struct audit_context *context,
			      struct rust_audit_context_snapshot *snapshot);
void rust_audit_test_context_reset(struct audit_context *context);

#define RUST_AUDIT_TEST_ENTRY 0
#define RUST_AUDIT_TEST_ENTRY_CONTEXT 1
#define RUST_AUDIT_TEST_ENTRY_ENABLED 2
#define RUST_AUDIT_TEST_ENTRY_INVALID 3
#define RUST_AUDIT_TEST_ENTRY_STATE 4
#define RUST_AUDIT_TEST_ENTRY_DISABLED 5
#define RUST_AUDIT_TEST_ENTRY_DUMMY 6
#define RUST_AUDIT_TEST_ENTRY_RULES 7
#define RUST_AUDIT_TEST_ENTRY_AUDITD 8
#define RUST_AUDIT_TEST_ENTRY_PREPARE 9
#define RUST_AUDIT_TEST_EXIT 10
#define RUST_AUDIT_TEST_EXIT_CONTEXT 11
#define RUST_AUDIT_TEST_EXIT_SKIP 12
#define RUST_AUDIT_TEST_EXIT_TREES 13
#define RUST_AUDIT_TEST_EXIT_KILL_TREES 14
#define RUST_AUDIT_TEST_EXIT_RETURN_FIXUP 15
#define RUST_AUDIT_TEST_EXIT_FILTER_SYSCALL 16
#define RUST_AUDIT_TEST_EXIT_FILTER_INODES 17
#define RUST_AUDIT_TEST_EXIT_RECORD 18
#define RUST_AUDIT_TEST_EXIT_LOG 19
#define RUST_AUDIT_TEST_EXIT_RESET 20
#define RUST_AUDIT_TEST_STAGE_COUNT 21

void rust_audit_syscall_state_test_reset(void);
u32 rust_audit_syscall_state_test_count(u32 stage);
u32 rust_audit_syscall_state_test_failure_count(void);
void rust_audit_syscall_state_test_fail_next(u32 stage);
int rust_audit_syscall_state_test_simulate_failure(u32 stage);

#endif /* CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST */

#endif /* _LINUX_AUDIT_SYSCALL_STATE_RUST_H */
