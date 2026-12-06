/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust signal task and freezer state.
 */

#ifndef _LINUX_SIGNAL_TASK_FREEZER_RUST_H
#define _LINUX_SIGNAL_TASK_FREEZER_RUST_H

#include <linux/types.h>

struct task_struct;

#define RUST_SIGNAL_TASK_FREEZER_TEST_FAIL_PENDING_STATE 1

#ifdef CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE

#ifndef MODULE

void clear_notify_signal(void);
bool __set_notify_signal(struct task_struct *task);
void set_notify_signal(struct task_struct *task);
int task_sigpending(struct task_struct *task);
int signal_pending(struct task_struct *task);
int __fatal_signal_pending(struct task_struct *task);
int fatal_signal_pending(struct task_struct *task);
int signal_pending_state(unsigned int state, struct task_struct *task);

#endif /* !MODULE */

void rust_helper_signal_task_freezer_clear_notify(void);
void rust_helper_signal_task_freezer_after_atomic(void);
bool rust_helper_signal_task_freezer_test_and_set_notify(
	struct task_struct *task);
bool rust_helper_signal_task_freezer_wake_interruptible(
	struct task_struct *task);
void rust_helper_signal_task_freezer_kick(struct task_struct *task);
bool rust_helper_signal_task_freezer_test_sigpending(struct task_struct *task);
bool rust_helper_signal_task_freezer_test_notify_signal(
	struct task_struct *task);
unsigned int
rust_helper_signal_task_freezer_read_flags(struct task_struct *task);

#ifdef CONFIG_SIGNAL_TASK_FREEZER_STATE_KUNIT_TEST

bool rust_helper_signal_task_freezer_test_failure(unsigned int stage);
void rust_signal_task_freezer_test_fail_next(unsigned int stage);
void rust_signal_task_freezer_test_reset(void);
unsigned int rust_signal_task_freezer_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE */

#endif /* _LINUX_SIGNAL_TASK_FREEZER_RUST_H */
