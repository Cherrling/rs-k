/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_PRIORITY_CHANGE_STATE_RUST_H
#define _LINUX_SCHED_PRIORITY_CHANGE_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/lockdep_types.h>
#include <linux/types.h>

struct rq;
struct rq_flags;
struct sched_class;
struct task_struct;

/*
 * C-owned bridge for the scheduler's private rq_flags layout. Rust uses this
 * only as opaque storage while a C primitive owns the corresponding runqueue
 * lock. The scheduler core verifies that every field and the total size match
 * struct rq_flags.
 */
struct rust_sched_priority_rq_flags {
	unsigned long flags;
	struct pin_cookie cookie;
	unsigned int clock_update_flags;
};

/*
 * Shared temporary state for sched_change_begin()/sched_change_end(). C owns
 * the per-CPU storage and layout; the selected implementation owns the
 * queued/running, priority, and callback decisions stored in it.
 */
struct sched_change_ctx {
	u64 prio;
	struct task_struct *p;
	const struct sched_class *class;
	int flags;
	bool queued;
	bool running;
};

void set_load_weight(struct task_struct *task, bool update_load);
struct sched_change_ctx *sched_change_begin(struct task_struct *task,
					    unsigned int flags);
void sched_change_end(struct sched_change_ctx *context);

#define RUST_SCHED_PRIORITY_WEIGHT_IDLE 3UL
#define RUST_SCHED_PRIORITY_WMULT_IDLE 1431655765U

#define RUST_SCHED_PRIORITY_DEQUEUE_SAVE 0x0002U
#define RUST_SCHED_PRIORITY_DEQUEUE_NOCLOCK 0x0008U
#define RUST_SCHED_PRIORITY_DEQUEUE_CLASS 0x0040U
#define RUST_SCHED_PRIORITY_INVALID_FLAGS 0xffff0000U

#define RUST_SCHED_PRIORITY_STAGE_NICE_ENTRY 0
#define RUST_SCHED_PRIORITY_STAGE_NICE_NOOP 1
#define RUST_SCHED_PRIORITY_STAGE_NICE_LOCKED 2
#define RUST_SCHED_PRIORITY_STAGE_NICE_RT_ONLY 3
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_ENTRY 4
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_CLOCK 5
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_RECORD 6
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_DEQUEUED 7
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_COMPLETE 8
#define RUST_SCHED_PRIORITY_STAGE_WEIGHT_ENTRY 9
#define RUST_SCHED_PRIORITY_STAGE_WEIGHT_SELECTED 10
#define RUST_SCHED_PRIORITY_STAGE_WEIGHT_CALLBACK 11
#define RUST_SCHED_PRIORITY_STAGE_WEIGHT_DIRECT 12
#define RUST_SCHED_PRIORITY_STAGE_WEIGHT_COMPLETE 13
#define RUST_SCHED_PRIORITY_STAGE_NICE_CHANGED 14
#define RUST_SCHED_PRIORITY_STAGE_NICE_EFFECTIVE 15
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_END_ENTRY 16
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_END_CLASS 17
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_END_ENQUEUED 18
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_END_RUNNING 19
#define RUST_SCHED_PRIORITY_STAGE_CHANGE_END_COMPLETE 20
#define RUST_SCHED_PRIORITY_STAGE_NICE_COMPLETE 21
#define RUST_SCHED_PRIORITY_STAGE_NICE_ROLLBACK 22
#define RUST_SCHED_PRIORITY_STAGE_COUNT 23

#define RUST_SCHED_PRIORITY_FAIL_NICE_STATIC 0
#define RUST_SCHED_PRIORITY_FAIL_NICE_WEIGHT 1
#define RUST_SCHED_PRIORITY_FAIL_NICE_EFFECTIVE 2
#define RUST_SCHED_PRIORITY_FAILURE_COUNT 3

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE

bool rust_helper_sched_priority_has_reweight_task(struct task_struct *task);
void rust_helper_sched_priority_reweight_task(struct rq *rq,
					      struct task_struct *task,
					      unsigned long weight,
					      unsigned int inv_weight);
unsigned long rust_helper_sched_priority_scale_load(unsigned long weight);
int rust_helper_sched_priority_weight(unsigned int index);
unsigned int rust_helper_sched_priority_wmult(unsigned int index);

int rust_helper_sched_priority_task_nice(struct task_struct *task);
int rust_helper_sched_priority_task_policy(struct task_struct *task);
int rust_helper_sched_priority_task_static_prio(struct task_struct *task);
void rust_helper_sched_priority_task_set_static_prio(struct task_struct *task,
						     int static_prio);
int rust_helper_sched_priority_task_rt_priority(struct task_struct *task);
int rust_helper_sched_priority_task_prio(struct task_struct *task);
void rust_helper_sched_priority_task_set_prio(struct task_struct *task,
					      int prio);
int rust_helper_sched_priority_task_normal_prio(struct task_struct *task);
void rust_helper_sched_priority_task_set_normal_prio(struct task_struct *task,
						     int normal_prio);
void rust_helper_sched_priority_task_set_weight(struct task_struct *task,
						unsigned long weight,
						unsigned int inv_weight);

struct rq *rust_helper_sched_priority_task_rq(struct task_struct *task);
struct rq *rust_helper_sched_priority_task_rq_lock(
	struct task_struct *task, struct rust_sched_priority_rq_flags *rf);
void rust_helper_sched_priority_task_rq_unlock(
	struct rq *rq, struct task_struct *task,
	struct rust_sched_priority_rq_flags *rf);
void rust_helper_sched_priority_update_rq_clock(struct rq *rq);

struct sched_change_ctx *rust_helper_sched_priority_change_ctx(void);
void rust_helper_sched_priority_assert_rq_held(struct rq *rq);
const struct sched_class *
rust_helper_sched_priority_task_class(struct task_struct *task);
bool rust_helper_sched_priority_task_queued(struct task_struct *task);
bool rust_helper_sched_priority_task_current_donor(struct rq *rq,
						   struct task_struct *task);
bool rust_helper_sched_priority_class_get_prio(struct rq *rq,
					       struct task_struct *task,
					       u64 *prio);
bool rust_helper_sched_priority_class_above(const struct sched_class *old_class,
					    const struct sched_class *new_class);

void rust_helper_sched_priority_switching_from(struct rq *rq,
					       struct task_struct *task);
void rust_helper_sched_priority_switched_from(struct rq *rq,
					      struct task_struct *task);
void rust_helper_sched_priority_switching_to(struct rq *rq,
					     struct task_struct *task);
void rust_helper_sched_priority_switched_to(struct rq *rq,
					    struct task_struct *task);
void rust_helper_sched_priority_prio_changed(struct rq *rq,
					     struct task_struct *task,
					     u64 old_prio);

void rust_helper_sched_priority_dequeue_task(struct rq *rq,
					     struct task_struct *task,
					     int flags);
void rust_helper_sched_priority_enqueue_task(struct rq *rq,
					     struct task_struct *task,
					     int flags);
void rust_helper_sched_priority_put_prev_task(struct rq *rq,
					      struct task_struct *task);
void rust_helper_sched_priority_set_next_task(struct rq *rq,
					      struct task_struct *task);
void rust_helper_sched_priority_wakeup_preempt(struct rq *rq,
					       struct task_struct *task,
					       int flags);
void rust_helper_sched_priority_resched_curr(struct rq *rq);
void rust_helper_sched_priority_warn_invalid_flags(void);
void rust_helper_sched_priority_warn_class_change(void);

#ifdef CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST
void rust_sched_priority_test_reset(void);
unsigned int rust_sched_priority_test_count(unsigned int stage);
unsigned int rust_sched_priority_test_failure_count(void);
void rust_sched_priority_test_fail_next(unsigned int failure);
unsigned int rust_sched_priority_test_last_transition(void);
#endif

#endif /* CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE */

#ifdef CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST

struct sched_priority_test_result {
	int policy;
	int static_prio;
	int nice;
	int retry_nice;
	int prio;
	int normal_prio;
	unsigned long weight;
	unsigned int inv_weight;
	bool queued_before;
	bool queued_ctx;
	bool queued_after;
	bool running_before;
	bool running_ctx;
	bool running_after;
};

void sched_priority_test_weight_probe(struct task_struct *task, int policy,
				      int static_prio,
				      struct sched_priority_test_result *result);
void sched_priority_test_nice_policy_probe(
	struct task_struct *task, int policy, long nice,
	struct sched_priority_test_result *result);
void sched_priority_test_nice_failure_probe(
	struct task_struct *task, int policy, long nice, unsigned int failure,
	struct sched_priority_test_result *result);
void sched_priority_test_transition_probe(
	struct task_struct *task, unsigned int flags,
	struct sched_priority_test_result *result);

#endif /* CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST */

#endif /* _LINUX_SCHED_PRIORITY_CHANGE_STATE_RUST_H */
