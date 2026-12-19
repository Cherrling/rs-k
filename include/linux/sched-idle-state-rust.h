/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_IDLE_STATE_RUST_H
#define _LINUX_SCHED_IDLE_STATE_RUST_H

#include <linux/cpu.h>
#include <linux/cpuidle.h>
#include <linux/hrtimer_types.h>
#include <linux/types.h>

struct rq;
struct rq_flags;
struct sched_entity;
struct task_struct;

#ifdef CONFIG_RUST_SCHED_IDLE_STATE

/*
 * Retained idle-injection timer storage. The Rust idle-injection lifecycle
 * owns this stack object, callback, done transition, and completion ordering.
 */
struct rust_sched_idle_inject_timer {
	struct hrtimer timer;
	int done;
};

struct rust_sched_idle_task_snapshot {
	int policy;
	int nr_cpus_allowed;
	unsigned int flags;
	bool has_mm;
};

#define RUST_SCHED_IDLE_PLAN_RETURN 0U
#define RUST_SCHED_IDLE_PLAN_DEFAULT 1U
#define RUST_SCHED_IDLE_PLAN_S2IDLE 2U
#define RUST_SCHED_IDLE_PLAN_FORCED 3U
#define RUST_SCHED_IDLE_PLAN_GOVERNOR 4U
#define RUST_SCHED_IDLE_PLAN_SINGLE 5U

#define RUST_SCHED_IDLE_TICK_RETAIN 0U
#define RUST_SCHED_IDLE_TICK_STOP 1U

int call_cpuidle_s2idle(struct cpuidle_driver *drv, struct cpuidle_device *dev,
			u64 max_latency_ns);
int call_cpuidle(struct cpuidle_driver *drv, struct cpuidle_device *dev,
		 int next_state);
void idle_call_stop_or_retain_tick(bool stop_tick);
void cpuidle_idle_call(bool stop_tick);
void do_idle(void);
enum hrtimer_restart idle_inject_timer_fn(struct hrtimer *timer);

int select_task_rq_idle(struct task_struct *p, int cpu, int flags);
int balance_idle(struct rq *rq, struct rq_flags *rf);
void wakeup_preempt_idle(struct rq *rq, struct task_struct *p, int flags);
void update_curr_idle(struct rq *rq);
void put_prev_task_idle(struct rq *rq, struct task_struct *prev,
			struct task_struct *next);
void set_next_task_idle(struct rq *rq, struct task_struct *next, bool first);
struct task_struct *pick_task_idle(struct rq *rq, struct rq_flags *rf);
bool dequeue_task_idle(struct rq *rq, struct task_struct *p, int flags);
void task_tick_idle(struct rq *rq, struct task_struct *curr, int queued);
void switching_to_idle(struct rq *rq, struct task_struct *p);
void prio_changed_idle(struct rq *rq, struct task_struct *p, u64 oldprio);

/* Retained scheduler completion primitives used by the Rust state machine. */
void update_rq_avg_idle(struct rq *rq);
void schedule_idle(void);

struct task_struct *rust_helper_sched_idle_current(void);
struct rust_sched_idle_task_snapshot
rust_helper_sched_idle_task_snapshot(const struct task_struct *task);
void rust_helper_sched_idle_task_set_flags(struct task_struct *task,
					   unsigned int flags);
struct sched_entity *rust_helper_sched_idle_task_se(struct task_struct *task);
unsigned int rust_helper_sched_idle_task_cpu(const struct task_struct *task);
int rust_helper_sched_idle_task_prio(const struct task_struct *task);
bool rust_helper_sched_idle_is_idle_task(const struct task_struct *task);

struct task_struct *rust_helper_sched_idle_rq_idle(struct rq *rq);
struct task_struct *rust_helper_sched_idle_rq_curr(struct rq *rq);
u64 rust_helper_sched_idle_rq_clock_task(struct rq *rq);
void rust_helper_sched_idle_set_rq_state(struct cpuidle_state *state);
void rust_helper_sched_idle_account_goidle(struct rq *rq);
void rust_helper_sched_idle_update_idle_core(struct rq *rq);
void rust_helper_sched_idle_update_rq_clock_pelt(struct rq *rq);
bool rust_helper_sched_idle_scx_enabled(void);
void rust_helper_sched_idle_scx_update(struct rq *rq, bool idle, bool notify);
void rust_helper_sched_idle_dl_server_fair(struct rq *rq, s64 delta);
bool rust_helper_sched_idle_dl_server_ext_enabled(void);
void rust_helper_sched_idle_dl_server_ext(struct rq *rq, s64 delta);
void rust_helper_sched_idle_rq_unlock_irq(struct rq *rq);
void rust_helper_sched_idle_rq_lock_irq(struct rq *rq);

int rust_helper_sched_idle_force_poll_read(void);
void rust_helper_sched_idle_force_poll_write(int value);
unsigned long rust_helper_sched_idle_cpuidle_text_start(void);
unsigned long rust_helper_sched_idle_cpuidle_text_end(void);

struct cpuidle_device *rust_helper_sched_idle_cpuidle_device(void);
u64 rust_helper_sched_idle_forced_idle_latency(const struct cpuidle_device *dev);
void rust_helper_sched_idle_set_last_residency_zero(struct cpuidle_device *dev);
int rust_helper_sched_idle_driver_state_count(const struct cpuidle_driver *drv);
void rust_helper_sched_idle_inject_timer_setup(
	struct rust_sched_idle_inject_timer *it,
	enum hrtimer_restart (*function)(struct hrtimer *));
void rust_helper_sched_idle_inject_timer_start(
	struct rust_sched_idle_inject_timer *it, u64 duration_ns);

void rust_helper_sched_idle_warn(bool condition);
void __noreturn rust_helper_sched_idle_bug(void);
void rust_helper_sched_idle_bad_dequeue(void);
bool rust_helper_sched_idle_need_resched(void);
void rust_helper_sched_idle_set_current_need_resched(void);
void rust_helper_sched_idle_set_polling(void);
void rust_helper_sched_idle_clear_polling(void);
bool rust_helper_sched_idle_clear_polling_and_test(void);
void rust_helper_sched_idle_preempt_set_need_resched(void);
void rust_helper_sched_idle_preempt_fold_need_resched(void);
void rust_helper_sched_idle_preempt_disable(void);
void rust_helper_sched_idle_preempt_enable(void);
void rust_helper_sched_idle_smp_mb_after_atomic(void);
int rust_helper_sched_idle_smp_processor_id(void);
bool rust_helper_sched_idle_cpu_is_offline(int cpu);
void rust_helper_sched_idle_local_irq_disable(void);
void rust_helper_sched_idle_local_irq_enable(void);
bool rust_helper_sched_idle_irqs_disabled(void);
void rust_helper_sched_idle_rcu_sleep_check(void);

void rust_helper_sched_idle_nohz_idle_balance(int cpu);
void rust_helper_sched_idle_cpuhp_report_dead(void);
void rust_helper_sched_idle_cpuhp_online_idle(enum cpuhp_state state);
bool rust_helper_sched_idle_tick_stopped(void);
void rust_helper_sched_idle_tick_stop(void);
void rust_helper_sched_idle_tick_retain(void);
void rust_helper_sched_idle_tick_restart(void);
void rust_helper_sched_idle_tick_enter(void);
void rust_helper_sched_idle_tick_exit(void);
bool rust_helper_sched_idle_tick_got(void);
bool rust_helper_sched_idle_tick_broadcast_expired(void);
void rust_helper_sched_idle_rcu_nocb_flush(void);
void rust_helper_sched_idle_flush_smp_calls(void);
bool rust_helper_sched_idle_livepatch_pending(struct task_struct *task);
void rust_helper_sched_idle_livepatch_update(struct task_struct *task);
bool rust_helper_sched_idle_idle_should_enter_s2idle(void);
int rust_helper_sched_idle_cpu_wakeup_latency_us(void);
int rust_helper_sched_idle_cpu_idle_poll(void);

#endif /* CONFIG_RUST_SCHED_IDLE_STATE */

#ifdef CONFIG_SCHED_IDLE_STATE_KUNIT_TEST

#define RUST_SCHED_IDLE_STAGE_ENTRY 0U
#define RUST_SCHED_IDLE_STAGE_PROGRESS 1U
#define RUST_SCHED_IDLE_STAGE_ROLLBACK 2U
#define RUST_SCHED_IDLE_STAGE_COMPLETE 3U
#define RUST_SCHED_IDLE_STAGE_COUNT 4U

#define RUST_SCHED_IDLE_ENTRY_STATE 1U
#define RUST_SCHED_IDLE_ENTRY_POLL_CTRL 2U
#define RUST_SCHED_IDLE_ENTRY_CALL_S2IDLE 3U
#define RUST_SCHED_IDLE_ENTRY_CALL 4U
#define RUST_SCHED_IDLE_ENTRY_TICK_POLICY 5U
#define RUST_SCHED_IDLE_ENTRY_CPUIDLE_CALL 6U
#define RUST_SCHED_IDLE_ENTRY_DO_IDLE 7U
#define RUST_SCHED_IDLE_ENTRY_CPU_IN_IDLE 8U
#define RUST_SCHED_IDLE_ENTRY_INJECT_TIMER 9U
#define RUST_SCHED_IDLE_ENTRY_PLAY 10U
#define RUST_SCHED_IDLE_ENTRY_STARTUP 11U
#define RUST_SCHED_IDLE_ENTRY_SELECT_RQ 12U
#define RUST_SCHED_IDLE_ENTRY_BALANCE 13U
#define RUST_SCHED_IDLE_ENTRY_WAKE_PREEMPT 14U
#define RUST_SCHED_IDLE_ENTRY_PUT_PREV 15U
#define RUST_SCHED_IDLE_ENTRY_SET_NEXT 16U
#define RUST_SCHED_IDLE_ENTRY_PICK 17U
#define RUST_SCHED_IDLE_ENTRY_DEQUEUE 18U
#define RUST_SCHED_IDLE_ENTRY_TASK_TICK 19U
#define RUST_SCHED_IDLE_ENTRY_SWITCHING 20U
#define RUST_SCHED_IDLE_ENTRY_PRIO 21U
#define RUST_SCHED_IDLE_ENTRY_UPDATE_CURR 22U
#define RUST_SCHED_IDLE_ENTRY_COUNT 22U

#define RUST_SCHED_IDLE_PLAY_POLICY 0x01U
#define RUST_SCHED_IDLE_PLAY_AFFINITY 0x02U
#define RUST_SCHED_IDLE_PLAY_KTHREAD 0x04U
#define RUST_SCHED_IDLE_PLAY_NO_SETAFFINITY 0x08U
#define RUST_SCHED_IDLE_PLAY_DURATION 0x10U
#define RUST_SCHED_IDLE_PLAY_MM 0x20U

struct rust_sched_idle_plan {
	unsigned int mode;
	bool stop_tick;
	u64 max_latency_ns;
};

struct rust_sched_idle_delta {
	bool positive;
	s64 delta;
};

#ifdef CONFIG_RUST_SCHED_IDLE_STATE

u32 rust_sched_idle_state_test_play_plan(
	const struct rust_sched_idle_task_snapshot *state, u64 duration_ns);
struct rust_sched_idle_plan
rust_sched_idle_state_test_plan(bool need_resched, bool unavailable,
				bool s2idle, bool forced_latency,
				u64 forced_latency_ns, int state_count,
				bool stop_tick, int qos_latency_us);
u32 rust_sched_idle_state_test_tick_policy(bool stop_tick, bool stopped);
struct rust_sched_idle_delta rust_sched_idle_state_test_delta(u64 now,
							      u64 exec_start);

void rust_sched_idle_state_test_reset(void);
void rust_sched_idle_state_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_idle_state_test_failure_count(void);
u32 rust_sched_idle_state_test_count(u32 entry, u32 stage);
bool rust_sched_idle_state_test_state_clear(void);
void rust_sched_idle_state_test_exercise(u32 entry);
void rust_sched_idle_state_test_observe_all(void);

#endif /* CONFIG_RUST_SCHED_IDLE_STATE */

#endif /* CONFIG_SCHED_IDLE_STATE_KUNIT_TEST */

#endif /* _LINUX_SCHED_IDLE_STATE_RUST_H */
