/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_CLOCKSOURCE_SUSPEND_STATE_RUST_H
#define _LINUX_CLOCKSOURCE_SUSPEND_STATE_RUST_H

#include <linux/clocksource.h>
#include <linux/sched.h>
#include <linux/spinlock.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE

bool clocksource_is_suspend(struct clocksource *cs);
void __clocksource_suspend_select(struct clocksource *cs);
void clocksource_suspend_select(bool fallback);

struct clocksource *rust_helper_clocksource_suspend_state_current(void);
void rust_helper_clocksource_suspend_state_set_current(struct clocksource *cs);
u64 rust_helper_clocksource_suspend_state_start(void);
void rust_helper_clocksource_suspend_state_set_start(u64 start);

struct clocksource *rust_helper_clocksource_suspend_state_list_first(void);
struct clocksource *
rust_helper_clocksource_suspend_state_list_next(struct clocksource *cs);
struct clocksource *rust_helper_clocksource_suspend_state_list_last(void);
struct clocksource *
rust_helper_clocksource_suspend_state_list_prev(struct clocksource *cs);

bool rust_helper_clocksource_suspend_state_nonstop(struct clocksource *cs);
bool rust_helper_clocksource_suspend_state_has_suspend(struct clocksource *cs);
bool rust_helper_clocksource_suspend_state_has_resume(struct clocksource *cs);
bool rust_helper_clocksource_suspend_state_has_enable(struct clocksource *cs);
bool rust_helper_clocksource_suspend_state_has_disable(struct clocksource *cs);
int rust_helper_clocksource_suspend_state_rating(struct clocksource *cs);

bool rust_helper_clocksource_suspend_state_call_enable(struct clocksource *cs);
void rust_helper_clocksource_suspend_state_call_suspend(struct clocksource *cs);
void rust_helper_clocksource_suspend_state_call_resume(struct clocksource *cs);
void rust_helper_clocksource_suspend_state_call_disable(struct clocksource *cs);
u64 rust_helper_clocksource_suspend_state_call_read(struct clocksource *cs);
u64 rust_helper_clocksource_suspend_state_cycles_to_nsec(struct clocksource *cs,
							 u64 start, u64 end);
void rust_helper_clocksource_suspend_state_resume_watchdog(void);
void rust_helper_clocksource_suspend_state_warn_nonstop(struct clocksource *cs);
void rust_helper_clocksource_suspend_state_warn_enable_failed(void);

#endif /* CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE */

#ifdef CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST

struct clocksource_suspend_state_test_context {
	struct list_head list;
	struct clocksource *suspend_clocksource;
	u64 suspend_start;
	struct task_struct *owners[4];
	unsigned int suspend_order[8];
	unsigned int resume_order[8];
	unsigned int suspend_calls;
	unsigned int resume_calls;
	unsigned int watchdog_calls;
	unsigned int enable_calls;
	unsigned int disable_calls;
	unsigned int read_calls;
	unsigned int nonstop_warning_calls;
	unsigned int enable_warning_calls;
	u64 converted_nsecs;
	bool enable_result;
	bool active;
	raw_spinlock_t lock;
};

bool clocksource_suspend_state_test_active(void);
void clocksource_suspend_state_test_attach(
	struct clocksource_suspend_state_test_context *ctx);
void clocksource_suspend_state_test_detach(
	struct clocksource_suspend_state_test_context *ctx);
void clocksource_suspend_state_test_add_owner(struct task_struct *task);
void clocksource_suspend_state_test_clear_owner(struct task_struct *task);
void clocksource_suspend_state_test_clear_counts(
	struct clocksource_suspend_state_test_context *ctx);
void clocksource_suspend_state_test_suspend_select(bool fallback);
void clocksource_suspend_state_test_select_one(struct clocksource *cs);
bool clocksource_suspend_state_test_is_suspend(struct clocksource *cs);

#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_IS_SUSPEND 0
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ONE 1
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SELECT_ALL 2
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_START 3
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_STOP 4
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_SUSPEND 5
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_RESUME 6
#define CLOCKSOURCE_SUSPEND_STATE_TEST_ENTRY_COUNT 7

#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ENTRY 0
#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_PROGRESS 1
#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_ROLLBACK 2
#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COMPLETE 3
#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_FAILURE 4
#define CLOCKSOURCE_SUSPEND_STATE_TEST_STAGE_COUNT 5

#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SELECT_ONE 0
#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SELECT_ALL_AFTER_MUTATION 1
#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_START_AFTER_ENABLE 2
#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_STOP_BEFORE_DISABLE 3
#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_SUSPEND_BEFORE_CALLBACK 4
#define CLOCKSOURCE_SUSPEND_STATE_TEST_FAILURE_RESUME_BEFORE_CALLBACK 5

#endif /* CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST */

#if defined(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST) && \
	defined(CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE)

void rust_clocksource_suspend_state_test_reset(void);
void rust_clocksource_suspend_state_test_fail_next(unsigned int failure);
unsigned int rust_clocksource_suspend_state_test_failure_count(void);
unsigned int rust_clocksource_suspend_state_test_count(unsigned int entry,
						       unsigned int stage);

#endif /* KUnit tests and native clocksource suspend state */

#endif /* _LINUX_CLOCKSOURCE_SUSPEND_STATE_RUST_H */
