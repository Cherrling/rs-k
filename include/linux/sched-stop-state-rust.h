/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_STOP_STATE_RUST_H
#define _LINUX_SCHED_STOP_STATE_RUST_H

#include <linux/types.h>

struct rq;
struct rq_flags;
struct task_struct;

#if defined(CONFIG_RUST_SCHED_STOP_STATE) || \
	defined(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)

void sched_set_stop_task(int cpu, struct task_struct *stop);
bool sched_stop_runnable(struct rq *rq);

int select_task_rq_stop(struct task_struct *p, int cpu, int flags);
int balance_stop(struct rq *rq, struct rq_flags *rf);
void wakeup_preempt_stop(struct rq *rq, struct task_struct *p, int flags);
void set_next_task_stop(struct rq *rq, struct task_struct *stop, bool first);
void put_prev_task_stop(struct rq *rq, struct task_struct *prev,
			struct task_struct *next);
struct task_struct *pick_task_stop(struct rq *rq, struct rq_flags *rf);
void enqueue_task_stop(struct rq *rq, struct task_struct *p, int flags);
bool dequeue_task_stop(struct rq *rq, struct task_struct *p, int flags);
void task_tick_stop(struct rq *rq, struct task_struct *curr, int queued);
void switching_to_stop(struct rq *rq, struct task_struct *p);
void prio_changed_stop(struct rq *rq, struct task_struct *p, u64 oldprio);
void update_curr_stop(struct rq *rq);
void yield_task_stop(struct rq *rq);

#endif

#ifdef CONFIG_RUST_SCHED_STOP_STATE

#define RUST_SCHED_STOP_SETUP_SCHEDULER 1U
#define RUST_SCHED_STOP_SETUP_STOP_CLASS 2U
#define RUST_SCHED_STOP_SETUP_PI_CLASS 3U
#define RUST_SCHED_STOP_SETUP_PUBLISH 4U
#define RUST_SCHED_STOP_SETUP_RT_CLASS 5U
#define RUST_SCHED_STOP_SETUP_STEP_COUNT 6U

/*
 * Retained stop-task setup, layout, scheduler, clock, accounting, and
 * diagnostic primitives. No helper forwards a selected production entry to
 * C or chooses an installation, selection, enqueue, dequeue, or fatal path.
 */
struct task_struct *rust_helper_sched_stop_cpu_rq_stop(int cpu);
void rust_helper_sched_stop_set_cpu_rq_stop(int cpu, struct task_struct *stop);
void rust_helper_sched_stop_set_fifo_policy(struct task_struct *stop);
void rust_helper_sched_stop_set_stop_class(struct task_struct *stop);
void rust_helper_sched_stop_set_pi_lock_class(struct task_struct *stop);
void rust_helper_sched_stop_set_rt_class(struct task_struct *stop);

int rust_helper_sched_stop_task_cpu(const struct task_struct *task);
struct task_struct *rust_helper_sched_stop_rq_stop(const struct rq *rq);
bool rust_helper_sched_stop_task_on_rq_queued(struct task_struct *task);
u64 rust_helper_sched_stop_rq_clock_task(struct rq *rq);
void rust_helper_sched_stop_set_exec_start(struct task_struct *task, u64 now);
void rust_helper_sched_stop_add_nr_running(struct rq *rq, unsigned int count);
void rust_helper_sched_stop_sub_nr_running(struct rq *rq, unsigned int count);
void rust_helper_sched_stop_update_curr_common(struct rq *rq);
int rust_helper_sched_stop_task_prio(const struct task_struct *task);
void __noreturn rust_helper_sched_stop_bug(void);

#endif /* CONFIG_RUST_SCHED_STOP_STATE */

#ifdef CONFIG_SCHED_STOP_STATE_KUNIT_TEST

#define RUST_SCHED_STOP_TEST_STAGE_ENTRY 0U
#define RUST_SCHED_STOP_TEST_STAGE_PROGRESS 1U
#define RUST_SCHED_STOP_TEST_STAGE_ROLLBACK 2U
#define RUST_SCHED_STOP_TEST_STAGE_COMPLETE 3U
#define RUST_SCHED_STOP_TEST_STAGE_COUNT 4U

#define RUST_SCHED_STOP_TEST_ENTRY_SET_STOP 1U
#define RUST_SCHED_STOP_TEST_ENTRY_RUNNABLE 2U
#define RUST_SCHED_STOP_TEST_ENTRY_SELECT_RQ 3U
#define RUST_SCHED_STOP_TEST_ENTRY_BALANCE 4U
#define RUST_SCHED_STOP_TEST_ENTRY_WAKE_PREEMPT 5U
#define RUST_SCHED_STOP_TEST_ENTRY_SET_NEXT 6U
#define RUST_SCHED_STOP_TEST_ENTRY_PUT_PREV 7U
#define RUST_SCHED_STOP_TEST_ENTRY_PICK 8U
#define RUST_SCHED_STOP_TEST_ENTRY_ENQUEUE 9U
#define RUST_SCHED_STOP_TEST_ENTRY_DEQUEUE 10U
#define RUST_SCHED_STOP_TEST_ENTRY_TASK_TICK 11U
#define RUST_SCHED_STOP_TEST_ENTRY_SWITCHING 12U
#define RUST_SCHED_STOP_TEST_ENTRY_PRIO 13U
#define RUST_SCHED_STOP_TEST_ENTRY_UPDATE_CURR 14U
#define RUST_SCHED_STOP_TEST_ENTRY_YIELD 15U
#define RUST_SCHED_STOP_TEST_ENTRY_COUNT 15U

#define RUST_SCHED_STOP_PRIO_RETURN 0U
#define RUST_SCHED_STOP_PRIO_BUG 1U

struct rust_sched_stop_account_plan {
	s32 delta;
	bool subtract;
	bool returns_true;
};

#ifdef CONFIG_RUST_SCHED_STOP_STATE

void rust_sched_stop_test_reset(void);
void rust_sched_stop_test_scope(bool isolated);
void rust_sched_stop_test_capture(bool active);
void rust_sched_stop_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_stop_test_failure_count(void);
u32 rust_sched_stop_test_count(u32 entry, u32 stage);
bool rust_sched_stop_test_state_clear(void);
void rust_sched_stop_test_exercise(u32 entry);
void rust_sched_stop_test_observe_all(void);
u32 rust_sched_stop_test_setup_plan(bool install, bool restore_old,
				    u32 steps[RUST_SCHED_STOP_SETUP_STEP_COUNT]);
bool rust_sched_stop_test_runnable_plan(bool has_stop, bool queued);
bool rust_sched_stop_test_pick_plan(bool has_stop, bool queued);
u32 rust_sched_stop_test_prio_plan(int prio, u64 oldprio);
struct rust_sched_stop_account_plan
rust_sched_stop_test_account_plan(bool dequeue);

#endif /* CONFIG_RUST_SCHED_STOP_STATE */

#endif /* CONFIG_SCHED_STOP_STATE_KUNIT_TEST */

#endif /* _LINUX_SCHED_STOP_STATE_RUST_H */
