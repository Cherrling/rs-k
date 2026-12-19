/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_DL_BANDWIDTH_STATE_RUST_H
#define _LINUX_SCHED_DL_BANDWIDTH_STATE_RUST_H

#include <linux/types.h>

struct cpumask;
struct dl_bw;
struct dl_rq;
struct hrtimer;
struct root_domain;
struct rq;
struct sched_dl_entity;
struct task_struct;

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE

#define RUST_SCHED_DL_BW_BW_SHIFT		20U
#define RUST_SCHED_DL_BW_RATIO_SHIFT		8U
#define RUST_SCHED_DL_BW_DL_SCALE		10U
#define RUST_SCHED_DL_BW_RUNTIME_INF		((u64)~0ULL)

#define RUST_SCHED_DL_BW_ENQUEUE_WAKEUP		0x0001U
#define RUST_SCHED_DL_BW_ENQUEUE_RESTORE		0x0002U
#define RUST_SCHED_DL_BW_ENQUEUE_MOVE		0x0004U
#define RUST_SCHED_DL_BW_ENQUEUE_MIGRATING	0x0010U
#define RUST_SCHED_DL_BW_ENQUEUE_REPLENISH	0x00020000U
#define RUST_SCHED_DL_BW_ENQUEUE_MIGRATED	0x00040000U

#define RUST_SCHED_DL_BW_DEQUEUE_SLEEP		0x0001U
#define RUST_SCHED_DL_BW_DEQUEUE_SAVE		0x0002U
#define RUST_SCHED_DL_BW_DEQUEUE_MIGRATING	0x0010U

bool dl_bw_visited(int cpu, u64 cookie);
void init_dl_bw(struct dl_bw *dl_b);
int sched_dl_global_validate(void);
void init_dl_rq_bw_ratio(struct dl_rq *dl_rq);
void sched_dl_do_global(void);
int dl_cpuset_cpumask_can_shrink(const struct cpumask *cur,
				 const struct cpumask *trial);
int dl_bw_manage(int request, int cpu, u64 dl_bw);
int dl_bw_deactivate(int cpu);
int dl_bw_alloc(int cpu, u64 dl_bw);
void dl_bw_free(int cpu, u64 dl_bw);

void replenish_dl_new_period(struct sched_dl_entity *dl_se,
			     struct rq *rq);
void setup_new_dl_entity(struct sched_dl_entity *dl_se);
bool dl_entity_overflow(struct sched_dl_entity *dl_se, u64 t);
void replenish_dl_entity(struct sched_dl_entity *dl_se);
void update_dl_revised_wakeup(struct sched_dl_entity *dl_se,
			      struct rq *rq);
void update_dl_entity(struct sched_dl_entity *dl_se);
u64 dl_next_period(struct sched_dl_entity *dl_se);
int start_dl_timer(struct sched_dl_entity *dl_se);
void dl_check_constrained_dl(struct sched_dl_entity *dl_se);
int dl_runtime_exceeded(struct sched_dl_entity *dl_se);
void task_contending(struct sched_dl_entity *dl_se, int flags);
void task_non_contending(struct sched_dl_entity *dl_se, bool dl_task);
void enqueue_dl_entity(struct sched_dl_entity *dl_se, int flags);
void dequeue_dl_entity(struct sched_dl_entity *dl_se, int flags);
void enqueue_task_dl(struct rq *rq, struct task_struct *p, int flags);
bool dequeue_task_dl(struct rq *rq, struct task_struct *p, int flags);
void task_tick_dl(struct rq *rq, struct task_struct *p, int queued);
void update_curr_dl_se(struct rq *rq, struct sched_dl_entity *dl_se,
		       s64 delta_exec);
void update_curr_dl(struct rq *rq);

/*
 * Retained scheduler, runqueue, bandwidth, timer, task, and diagnostic
 * primitives used by the Rust state machines. No helper forwards a
 * selected production entry to C or selects a replenishment, throttle,
 * enqueue, dequeue, or bandwidth transition.
 */
struct root_domain *rust_helper_sched_dl_bw_root_of_cpu(int cpu);
struct dl_rq *rust_helper_sched_dl_bw_dl_rq(int cpu);
struct dl_rq *
rust_helper_sched_dl_bw_dl_rq_of_entity(const struct sched_dl_entity *dl_se);
struct rq *
rust_helper_sched_dl_bw_rq_of_entity(const struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_set_rq_bw_ratio(struct dl_rq *dl_rq,
					     u64 bw_ratio);
void rust_helper_sched_dl_bw_set_rq_max_bw(struct dl_rq *dl_rq, u64 max_bw);
void rust_helper_sched_dl_bw_set_rq_extra_bw(struct dl_rq *dl_rq, u64 extra_bw);
bool rust_helper_sched_dl_bw_is_boosted(const struct sched_dl_entity *dl_se);
bool rust_helper_sched_dl_bw_is_special(const struct sched_dl_entity *dl_se);
bool rust_helper_sched_dl_bw_time_before(u64 a, u64 b);
u64 rust_helper_sched_dl_bw_rq_clock(struct rq *rq);
void rust_helper_sched_dl_bw_assert_rq_held(struct rq *rq);

int rust_helper_sched_dl_bw_nr_cpu_ids(void);
bool rust_helper_sched_dl_bw_cpu_online(int cpu);
bool rust_helper_sched_dl_bw_cpu_possible(int cpu);
int rust_helper_sched_dl_bw_cpus(int cpu);
unsigned long rust_helper_sched_dl_bw_capacity(int cpu);
unsigned long rust_helper_sched_dl_bw_cpu_capacity(int cpu);
unsigned long
rust_helper_sched_dl_bw_capacity_of_mask(const struct cpumask *mask);
int rust_helper_sched_dl_bw_cpumask_any(const struct cpumask *mask);
u64 rust_helper_sched_dl_bw_cap_scale(u64 value, unsigned long scale);
u64 rust_helper_sched_dl_bw_global_period(void);
u64 rust_helper_sched_dl_bw_global_runtime(void);
u64 rust_helper_sched_dl_bw_to_ratio(u64 period, u64 runtime);
u64 rust_helper_sched_dl_bw_next_cookie(void);
u64 rust_helper_sched_dl_bw_server_read_bw(int cpu);

u64 rust_helper_sched_dl_bw_root_visit_cookie(
	const struct root_domain *rd);
void rust_helper_sched_dl_bw_set_root_visit_cookie(struct root_domain *rd,
						   u64 cookie);
struct dl_bw *rust_helper_sched_dl_bw_of(int cpu);
void rust_helper_sched_dl_bw_init_lock(struct dl_bw *dl_b);
void rust_helper_sched_dl_bw_lock_irqsave(struct dl_bw *dl_b,
					  unsigned long *flags);
void rust_helper_sched_dl_bw_unlock_irqrestore(struct dl_bw *dl_b,
					       unsigned long flags);
void rust_helper_sched_dl_bw_lock(struct dl_bw *dl_b);
void rust_helper_sched_dl_bw_unlock(struct dl_bw *dl_b);
u64 rust_helper_sched_dl_bw_limit(const struct dl_bw *dl_b);
u64 rust_helper_sched_dl_bw_total(const struct dl_bw *dl_b);
void rust_helper_sched_dl_bw_set_limit(struct dl_bw *dl_b, u64 limit);
void rust_helper_sched_dl_bw_set_total(struct dl_bw *dl_b, u64 total);
void rust_helper_sched_dl_bw_account_add(struct dl_bw *dl_b, u64 bw,
					 int cpus);
void rust_helper_sched_dl_bw_account_sub(struct dl_bw *dl_b, u64 bw,
					 int cpus);
void rust_helper_sched_dl_bw_rcu_lock_sched(void);
void rust_helper_sched_dl_bw_rcu_unlock_sched(void);

void rust_helper_sched_dl_bw_warn_once(bool condition);
void rust_helper_sched_dl_bw_warn(bool condition);
void rust_helper_sched_dl_bw_print_deboost_missing(int pid);
void rust_helper_sched_dl_bw_print_replenish_lagged(void);
void rust_helper_sched_dl_bw_trace_replenish(
	const struct sched_dl_entity *dl_se, struct rq *rq);
void rust_helper_sched_dl_bw_trace_throttle(
	const struct sched_dl_entity *dl_se, struct rq *rq);
void rust_helper_sched_dl_bw_trace_update(
	const struct sched_dl_entity *dl_se, struct rq *rq);

struct task_struct *
rust_helper_sched_dl_bw_task_of(const struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_get_task(struct task_struct *p);
bool rust_helper_sched_dl_bw_hrtimer_active(const struct hrtimer *timer);
bool rust_helper_sched_dl_bw_hrtimer_queued(const struct hrtimer *timer);
int rust_helper_sched_dl_bw_hrtimer_try_cancel(struct hrtimer *timer);
void rust_helper_sched_dl_bw_hrtimer_start_abs(struct hrtimer *timer,
					       s64 expires);
void rust_helper_sched_dl_bw_start_inactive(struct sched_dl_entity *dl_se,
					    s64 expires);
s64 rust_helper_sched_dl_bw_now_ns(void);
s64 rust_helper_sched_dl_bw_ktime_us_delta(s64 left, s64 right);
void rust_helper_sched_dl_bw_cancel_replenish(
	struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_cancel_inactive(
	struct sched_dl_entity *dl_se);

void rust_helper_sched_dl_bw_add_rq(struct sched_dl_entity *dl_se,
				    struct dl_rq *dl_rq);
void rust_helper_sched_dl_bw_sub_rq(struct sched_dl_entity *dl_se,
				    struct dl_rq *dl_rq);
void rust_helper_sched_dl_bw_add_running(struct sched_dl_entity *dl_se,
					 struct dl_rq *dl_rq);
void rust_helper_sched_dl_bw_sub_running(struct sched_dl_entity *dl_se,
					 struct dl_rq *dl_rq);
s64 rust_helper_sched_dl_bw_zerolag_point(
	const struct sched_dl_entity *dl_se);
bool rust_helper_sched_dl_bw_on_dl_rq(const struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_enqueue_tree(struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_dequeue_tree(struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_stats_enqueue(struct dl_rq *dl_rq,
					   struct sched_dl_entity *dl_se,
					   int flags);
void rust_helper_sched_dl_bw_stats_wait_start(struct dl_rq *dl_rq,
					      struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_stats_dequeue(struct dl_rq *dl_rq,
					   struct sched_dl_entity *dl_se,
					   int flags);
void rust_helper_sched_dl_bw_enqueue_pushable(struct rq *rq,
					      struct task_struct *p);
void rust_helper_sched_dl_bw_dequeue_pushable(struct rq *rq,
					      struct task_struct *p);

bool rust_helper_sched_dl_bw_dl_task(const struct task_struct *p);
bool rust_helper_sched_dl_bw_dl_prio(int prio);
void rust_helper_sched_dl_bw_check_schedstat_required(void);
int rust_helper_sched_dl_bw_task_normal_prio(const struct task_struct *p);
int rust_helper_sched_dl_bw_task_pid(const struct task_struct *p);
bool rust_helper_sched_dl_bw_task_is_dead(const struct task_struct *p);
bool rust_helper_sched_dl_bw_task_on_rq_migrating(
	const struct task_struct *p);
bool rust_helper_sched_dl_bw_task_is_blocked(const struct task_struct *p);
bool rust_helper_sched_dl_bw_task_is_current(struct rq *rq,
					     const struct task_struct *p);
int rust_helper_sched_dl_bw_task_cpu(const struct task_struct *p);
int rust_helper_sched_dl_bw_task_nr_cpus_allowed(
	const struct task_struct *p);
struct task_struct *rust_helper_sched_dl_bw_rq_donor(struct rq *rq);
struct sched_dl_entity *
rust_helper_sched_dl_bw_task_dl_entity(struct task_struct *p);
s64 rust_helper_sched_dl_bw_update_curr_common(struct rq *rq);
bool rust_helper_sched_dl_bw_is_leftmost(const struct sched_dl_entity *dl_se,
					 const struct dl_rq *dl_rq);
bool rust_helper_sched_dl_bw_rq_curr_is(const struct dl_rq *dl_rq,
					const struct sched_dl_entity *dl_se);
bool rust_helper_sched_dl_bw_hrtick_enabled(const struct rq *rq);
void rust_helper_sched_dl_bw_start_hrtick(struct rq *rq,
					  const struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_bw_update_dl_load_avg(struct rq *rq);
s64 rust_helper_sched_dl_bw_scale_delta(struct rq *rq,
					struct sched_dl_entity *dl_se,
					s64 delta_exec);
bool rust_helper_sched_dl_bw_rq_idle(const struct rq *rq);
void rust_helper_sched_dl_bw_rt_account(struct rq *rq, s64 delta_exec);

#endif /* CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE */

#ifdef CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST

#define RUST_SCHED_DL_BW_STAGE_ENTRY 0U
#define RUST_SCHED_DL_BW_STAGE_PROGRESS 1U
#define RUST_SCHED_DL_BW_STAGE_ROLLBACK 2U
#define RUST_SCHED_DL_BW_STAGE_COMPLETE 3U
#define RUST_SCHED_DL_BW_STAGE_COUNT 4U

#define RUST_SCHED_DL_BW_ENTRY_VISITED 1U
#define RUST_SCHED_DL_BW_ENTRY_INIT_BW 2U
#define RUST_SCHED_DL_BW_ENTRY_GLOBAL_VALIDATE 3U
#define RUST_SCHED_DL_BW_ENTRY_INIT_RQ_RATIO 4U
#define RUST_SCHED_DL_BW_ENTRY_DO_GLOBAL 5U
#define RUST_SCHED_DL_BW_ENTRY_CPUMASK_SHRINK 6U
#define RUST_SCHED_DL_BW_ENTRY_MANAGE 7U
#define RUST_SCHED_DL_BW_ENTRY_DEACTIVATE 8U
#define RUST_SCHED_DL_BW_ENTRY_ALLOC 9U
#define RUST_SCHED_DL_BW_ENTRY_FREE 10U
#define RUST_SCHED_DL_BW_ENTRY_REPLENISH_PERIOD 11U
#define RUST_SCHED_DL_BW_ENTRY_SETUP 12U
#define RUST_SCHED_DL_BW_ENTRY_OVERFLOW 13U
#define RUST_SCHED_DL_BW_ENTRY_REPLENISH 14U
#define RUST_SCHED_DL_BW_ENTRY_REVISED_WAKEUP 15U
#define RUST_SCHED_DL_BW_ENTRY_UPDATE 16U
#define RUST_SCHED_DL_BW_ENTRY_NEXT_PERIOD 17U
#define RUST_SCHED_DL_BW_ENTRY_START_TIMER 18U
#define RUST_SCHED_DL_BW_ENTRY_CONSTRAINED 19U
#define RUST_SCHED_DL_BW_ENTRY_RUNTIME_EXCEEDED 20U
#define RUST_SCHED_DL_BW_ENTRY_TASK_CONTENDING 21U
#define RUST_SCHED_DL_BW_ENTRY_TASK_NON_CONTENDING 22U
#define RUST_SCHED_DL_BW_ENTRY_ENQUEUE_ENTITY 23U
#define RUST_SCHED_DL_BW_ENTRY_DEQUEUE_ENTITY 24U
#define RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK 25U
#define RUST_SCHED_DL_BW_ENTRY_DEQUEUE_TASK 26U
#define RUST_SCHED_DL_BW_ENTRY_TASK_TICK 27U
#define RUST_SCHED_DL_BW_ENTRY_UPDATE_CURR_SE 28U
#define RUST_SCHED_DL_BW_ENTRY_UPDATE_CURR 29U
#define RUST_SCHED_DL_BW_ENTRY_COUNT 29U

#define RUST_SCHED_DL_BW_PLAN_TOUCH		0x01U
#define RUST_SCHED_DL_BW_PLAN_LAGGED		0x02U
#define RUST_SCHED_DL_BW_PLAN_CLEAR_ARMED	0x04U
#define RUST_SCHED_DL_BW_PLAN_ARM_DEFER		0x08U

#define RUST_SCHED_DL_BW_ACTION_RETURN	0x01U
#define RUST_SCHED_DL_BW_ACTION_WAKEUP	0x02U
#define RUST_SCHED_DL_BW_ACTION_FILL	0x04U
#define RUST_SCHED_DL_BW_ACTION_RESET	0x08U
#define RUST_SCHED_DL_BW_ACTION_WAIT	0x10U
#define RUST_SCHED_DL_BW_ACTION_COMMIT	0x20U

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE

struct rust_sched_dl_bw_replenish_plan {
	u64 deadline;
	s64 runtime;
	u32 actions;
};

bool rust_sched_dl_bw_test_overflow(bool infinite, u64 limit, u64 total,
				    u64 old_bw, u64 new_bw);
bool rust_sched_dl_bw_test_deactivate(bool infinite, u64 limit, u64 total,
				      u64 server_bw, int remaining_cpus);
struct rust_sched_dl_bw_replenish_plan
rust_sched_dl_bw_test_replenish(s64 runtime, u64 deadline,
				u64 relative_deadline, u64 inherited_runtime,
				u64 inherited_deadline, u64 inherited_period,
				u64 now, bool yielded, bool armed, bool defer,
				bool defer_running, bool boosted);
bool rust_sched_dl_bw_test_constrained(bool deadline_before_now,
				       bool now_before_next, bool boosted,
				       bool timer_started);
u32 rust_sched_dl_bw_test_enqueue(int flags, bool throttled, bool defer,
				  bool boosted, bool deadline_before_now,
				  bool timer_started);
int rust_sched_dl_bw_test_dequeue(int flags, bool migrating,
				  bool throttled, bool server);

void rust_sched_dl_bw_test_reset(void);
void rust_sched_dl_bw_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_dl_bw_test_failure_count(void);
u32 rust_sched_dl_bw_test_count(u32 entry, u32 stage);
bool rust_sched_dl_bw_test_state_clear(void);
void rust_sched_dl_bw_test_exercise(u32 entry);
void rust_sched_dl_bw_test_observe_all(void);

#endif /* CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE */

#endif /* CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST */

#endif /* _LINUX_SCHED_DL_BANDWIDTH_STATE_RUST_H */
