// SPDX-License-Identifier: GPL-2.0
/*
 * stop-task scheduling class.
 *
 * The stop task is the highest priority task in the system, it preempts
 * everything and will be preempted by nothing.
 *
 * See kernel/stop_machine.c
 */
#include "sched.h"
#include <linux/sched-stop-state-rust.h>

#ifndef CONFIG_RUST_SCHED_STOP_STATE

#ifdef CONFIG_SCHED_STOP_STATE_KUNIT_TEST
#define STOP_CLASS_FN
#else
#define STOP_CLASS_FN static
#endif

bool sched_stop_runnable(struct rq *rq)
{
	return rq->stop && task_on_rq_queued(rq->stop);
}

STOP_CLASS_FN int select_task_rq_stop(struct task_struct *p, int cpu, int flags)
{
	return task_cpu(p); /* stop tasks as never migrate */
}

STOP_CLASS_FN int balance_stop(struct rq *rq, struct rq_flags *rf)
{
	return sched_stop_runnable(rq);
}

STOP_CLASS_FN void wakeup_preempt_stop(struct rq *rq, struct task_struct *p,
				       int flags)
{
	/* we're never preempted */
}

STOP_CLASS_FN void set_next_task_stop(struct rq *rq, struct task_struct *stop,
				      bool first)
{
	stop->se.exec_start = rq_clock_task(rq);
}

STOP_CLASS_FN struct task_struct *pick_task_stop(struct rq *rq,
						 struct rq_flags *rf)
{
	if (!sched_stop_runnable(rq))
		return NULL;

	return rq->stop;
}

STOP_CLASS_FN void enqueue_task_stop(struct rq *rq, struct task_struct *p,
				     int flags)
{
	add_nr_running(rq, 1);
}

STOP_CLASS_FN bool dequeue_task_stop(struct rq *rq, struct task_struct *p,
				     int flags)
{
	sub_nr_running(rq, 1);
	return true;
}

STOP_CLASS_FN void yield_task_stop(struct rq *rq)
{
	BUG(); /* the stop task should never yield, its pointless. */
}

STOP_CLASS_FN void put_prev_task_stop(struct rq *rq, struct task_struct *prev,
				      struct task_struct *next)
{
	update_curr_common(rq);
}

/*
 * scheduler tick hitting a task of our scheduling class.
 *
 * NOTE: This function can be called remotely by the tick offload that
 * goes along full dynticks. Therefore no local assumption can be made
 * and everything must be accessed through the @rq and @curr passed in
 * parameters.
 */
STOP_CLASS_FN void task_tick_stop(struct rq *rq, struct task_struct *curr,
				  int queued)
{
}

STOP_CLASS_FN void switching_to_stop(struct rq *rq, struct task_struct *p)
{
	BUG(); /* its impossible to change to this class */
}

STOP_CLASS_FN void prio_changed_stop(struct rq *rq, struct task_struct *p,
				     u64 oldprio)
{
	if (p->prio == oldprio)
		return;

	BUG(); /* how!?, what priority? */
}

STOP_CLASS_FN void update_curr_stop(struct rq *rq)
{
}

#undef STOP_CLASS_FN

#endif /* !CONFIG_RUST_SCHED_STOP_STATE */

/*
 * Simple, special scheduling class for the per-CPU stop tasks:
 */
DEFINE_SCHED_CLASS(stop) = {
	.enqueue_task		= enqueue_task_stop,
	.dequeue_task		= dequeue_task_stop,
	.yield_task		= yield_task_stop,

	.wakeup_preempt		= wakeup_preempt_stop,

	.pick_task		= pick_task_stop,
	.put_prev_task		= put_prev_task_stop,
	.set_next_task          = set_next_task_stop,

	.balance		= balance_stop,
	.select_task_rq		= select_task_rq_stop,
	.set_cpus_allowed	= set_cpus_allowed_common,

	.task_tick		= task_tick_stop,

	.prio_changed		= prio_changed_stop,
	.switching_to		= switching_to_stop,
	.update_curr		= update_curr_stop,
};

#ifdef CONFIG_RUST_SCHED_STOP_STATE

int rust_helper_sched_stop_task_cpu(const struct task_struct *task)
{
	return task_cpu(task);
}

struct task_struct *rust_helper_sched_stop_rq_stop(const struct rq *rq)
{
	return rq->stop;
}

bool rust_helper_sched_stop_task_on_rq_queued(struct task_struct *task)
{
	return task_on_rq_queued(task);
}

u64 rust_helper_sched_stop_rq_clock_task(struct rq *rq)
{
	return rq_clock_task(rq);
}

void rust_helper_sched_stop_set_exec_start(struct task_struct *task, u64 now)
{
	task->se.exec_start = now;
}

void rust_helper_sched_stop_add_nr_running(struct rq *rq, unsigned int count)
{
	add_nr_running(rq, count);
}

void rust_helper_sched_stop_sub_nr_running(struct rq *rq, unsigned int count)
{
	sub_nr_running(rq, count);
}

void rust_helper_sched_stop_update_curr_common(struct rq *rq)
{
	update_curr_common(rq);
}

int rust_helper_sched_stop_task_prio(const struct task_struct *task)
{
	return task->prio;
}

void rust_helper_sched_stop_bug(void)
{
	BUG();
}

#endif /* CONFIG_RUST_SCHED_STOP_STATE */
