/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SOFTIRQ_ACTION_STATE_RUST_H
#define _LINUX_SOFTIRQ_ACTION_STATE_RUST_H

#include <linux/interrupt.h>
#include <linux/types.h>

struct task_struct;

#ifdef CONFIG_RUST_SOFTIRQ_ACTION_STATE

void invoke_softirq(void);
void handle_softirqs(bool ksirqd);
int ksoftirqd_should_run(unsigned int cpu);
void run_ksoftirqd(unsigned int cpu);
void ktimerd_setup(unsigned int cpu);
int ktimerd_should_run(unsigned int cpu);
void run_ktimerd(unsigned int cpu);

struct softirq_action *rust_helper_softirq_action_state_action(unsigned int nr);
void rust_helper_softirq_action_state_set_action(unsigned int nr,
						 void (*action)(void));
void rust_helper_softirq_action_state_invoke_action(void (*action)(void));
unsigned int rust_helper_softirq_action_state_pending(void);
void rust_helper_softirq_action_state_set_pending(unsigned int pending);
void rust_helper_softirq_action_state_or_pending(unsigned int pending);

bool rust_helper_softirq_action_state_in_interrupt(void);
unsigned long rust_helper_softirq_action_state_irq_save(void);
void rust_helper_softirq_action_state_irq_restore(unsigned long flags);
void rust_helper_softirq_action_state_irq_enable(void);
void rust_helper_softirq_action_state_irq_disable(void);
void rust_helper_softirq_action_state_assert_irqs_disabled(void);
void rust_helper_softirq_action_state_do_own_stack(void);

void rust_helper_softirq_action_state_handle_begin(void);
void rust_helper_softirq_action_state_handle_end(void);
bool rust_helper_softirq_action_state_lockdep_start(void);
void rust_helper_softirq_action_state_lockdep_end(bool in_hardirq);
void rust_helper_softirq_action_state_account_enter(void);
void rust_helper_softirq_action_state_account_exit(void);
unsigned long rust_helper_softirq_action_state_current_flags(void);
void rust_helper_softirq_action_state_clear_memalloc(void);
void rust_helper_softirq_action_state_restore_memalloc(unsigned long flags);
int rust_helper_softirq_action_state_preempt_count(void);
void rust_helper_softirq_action_state_set_preempt_count(int count);

void rust_helper_softirq_action_state_kstat(unsigned int nr);
void rust_helper_softirq_action_state_trace_raise(unsigned int nr);
void rust_helper_softirq_action_state_trace_entry(unsigned int nr);
void rust_helper_softirq_action_state_trace_exit(unsigned int nr);
void rust_helper_softirq_action_state_report_preempt(unsigned int nr,
						     void (*action)(void),
						     int previous,
						     int current_count);

unsigned long rust_helper_softirq_action_state_jiffies(void);
unsigned long rust_helper_softirq_action_state_max_time(void);
bool rust_helper_softirq_action_state_time_before(unsigned long now,
						  unsigned long end);
bool rust_helper_softirq_action_state_need_resched(void);
void rust_helper_softirq_action_state_rcu_qs(void);

bool rust_helper_softirq_action_state_force_irqthreads(void);
struct task_struct *rust_helper_softirq_action_state_ksoftirqd(void);
void rust_helper_softirq_action_state_wake(struct task_struct *task);
void rust_helper_softirq_action_state_run_begin(void);
void rust_helper_softirq_action_state_run_end(void);
void rust_helper_softirq_action_state_cond_resched(void);

unsigned long rust_helper_softirq_action_state_timer_pending(void);
void rust_helper_softirq_action_state_timer_set(unsigned long pending);
void rust_helper_softirq_action_state_timer_or(unsigned long pending);
void rust_helper_softirq_action_state_ktimerd_fifo(void);

void rust_helper_softirq_action_state_init_tasklet_queues(void);
struct softirq_action rust_helper_softirq_action_state_tasklet_action(void);
struct softirq_action rust_helper_softirq_action_state_tasklet_hi_action(void);

#endif /* CONFIG_RUST_SOFTIRQ_ACTION_STATE */

#if defined(CONFIG_RUST_SOFTIRQ_ACTION_STATE) && \
	defined(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)

#define RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_ENTRY 0U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_PUBLISH 1U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_ROLLBACK 2U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_OPEN_COMPLETE 3U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RAISE_ENTRY 4U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RAISE_PUBLISH 5U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RAISE_ROLLBACK 6U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RAISE_COMPLETE 7U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ENTRY 8U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_SNAPSHOT 9U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_CLEAR 10U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ENABLE 11U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ACTION 12U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_DISABLE 13U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_RESTART 14U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_WAKE 15U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_CLEANUP 16U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_FAILURE 17U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_ROLLBACK 18U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DISPATCH_COMPLETE 19U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RUN_BEGIN 20U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_RUN_END 21U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_COND_RESCHED 22U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_TIMER_TRANSFER 23U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_ENTRY 24U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_CHECK 25U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_OWN_STACK 26U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_RESTORE 27U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_INVOKE_DIRECT 28U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_INVOKE_OWN_STACK 29U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_INVOKE_WAKE 30U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_DO_BLOCKED 31U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_BEGIN 32U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_CONTEXT_END 33U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_LOCKDEP_BEGIN 34U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_LOCKDEP_END 35U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_ACCOUNT_BEGIN 36U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_ACCOUNT_END 37U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_FLAG_CLEAR 38U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_FLAG_RESTORE 39U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_PREEMPT_REPAIR 40U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_TRACE_RAISE 41U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_TRACE_ENTRY 42U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_TRACE_EXIT 43U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_KSTAT 44U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_FAILURE 45U
#define RUST_SOFTIRQ_ACTION_STATE_STAGE_COUNT 46U

#define RUST_SOFTIRQ_ACTION_STATE_FAILURE_OPEN_AFTER_PUBLISH 0U
#define RUST_SOFTIRQ_ACTION_STATE_FAILURE_RAISE_AFTER_PENDING 1U
#define RUST_SOFTIRQ_ACTION_STATE_FAILURE_DISPATCH_AFTER_CLEAR 2U

struct softirq_action_state_test_context {
	struct softirq_action actions[NR_SOFTIRQS];
	unsigned int pending;
	unsigned int saved_pending;
	int preempt_count;
	unsigned long current_flags;
	unsigned int saved_irq_flags;
	bool irqs_enabled;
	bool need_resched;
	unsigned long jiffies;
	unsigned long max_time;
	unsigned int max_restart;
	bool in_interrupt;
	bool force_irqthreads;
	bool has_ksoftirqd;
	unsigned int wake_ksoftirqd;
	unsigned int wake_ktimerd;
	unsigned int rcu_qs;
	unsigned int cond_resched;
	unsigned int timer_pending;
	unsigned int action_calls[NR_SOFTIRQS];
	unsigned int action_order[32];
	unsigned int action_order_count;
	unsigned int callback_next_mask;
	unsigned int callback_next_calls;
	int callback_preempt_delta;
	unsigned int diagnostics;
	unsigned int preempt_repairs;
	unsigned int irq_saves;
	unsigned int irq_restores;
	unsigned int irq_enables;
	unsigned int irq_disables;
	unsigned int stage_counts[RUST_SOFTIRQ_ACTION_STATE_STAGE_COUNT];
	unsigned int failure_point;
	unsigned int failure_count;
};

void rust_softirq_action_state_test_open(
	struct softirq_action_state_test_context *context, unsigned int nr,
	void (*action)(void));
void rust_softirq_action_state_test_raise_irqoff(
	struct softirq_action_state_test_context *context, unsigned int nr);
void rust_softirq_action_state_test_raise(
	struct softirq_action_state_test_context *context, unsigned int nr);
void rust_softirq_action_state_test_do(
	struct softirq_action_state_test_context *context);
void rust_softirq_action_state_test_handle(
	struct softirq_action_state_test_context *context, bool ksirqd);
unsigned int rust_softirq_action_state_test_invoke(
	struct softirq_action_state_test_context *context);
void rust_softirq_action_state_test_run_ksoftirqd(
	struct softirq_action_state_test_context *context);
void rust_softirq_action_state_test_run_ktimerd(
	struct softirq_action_state_test_context *context);

#endif /* KUnit tests and native softirq action state */

#endif /* _LINUX_SOFTIRQ_ACTION_STATE_RUST_H */
