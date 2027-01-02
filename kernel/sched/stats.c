// SPDX-License-Identifier: GPL-2.0
/*
 * /proc/schedstat implementation
 */
#include "sched.h"
#include <linux/sched-wait-statistics-state-rust.h>

#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
u64 rust_helper_sched_wait_stats_rq_clock(struct rq *rq)
{
	return rq_clock(rq);
}

bool rust_helper_sched_wait_stats_task_on_rq_migrating(
	const struct task_struct *task)
{
	return task_on_rq_migrating((struct task_struct *)task);
}

bool rust_helper_sched_wait_stats_task_in_iowait(const struct task_struct *task)
{
	return task->in_iowait;
}

u64 rust_helper_sched_wait_stats_get_wait_start(
	const struct sched_statistics *stats)
{
	return stats->wait_start;
}

void rust_helper_sched_wait_stats_set_wait_start(struct sched_statistics *stats,
						 u64 value)
{
	stats->wait_start = value;
}

u64 rust_helper_sched_wait_stats_get_wait_max(
	const struct sched_statistics *stats)
{
	return stats->wait_max;
}

void rust_helper_sched_wait_stats_set_wait_max(struct sched_statistics *stats,
					       u64 value)
{
	stats->wait_max = value;
}

u64 rust_helper_sched_wait_stats_get_wait_count(
	const struct sched_statistics *stats)
{
	return stats->wait_count;
}

void rust_helper_sched_wait_stats_set_wait_count(struct sched_statistics *stats,
						 u64 value)
{
	stats->wait_count = value;
}

u64 rust_helper_sched_wait_stats_get_wait_sum(
	const struct sched_statistics *stats)
{
	return stats->wait_sum;
}

void rust_helper_sched_wait_stats_set_wait_sum(struct sched_statistics *stats,
					       u64 value)
{
	stats->wait_sum = value;
}

u64 rust_helper_sched_wait_stats_get_sleep_start(
	const struct sched_statistics *stats)
{
	return stats->sleep_start;
}

void rust_helper_sched_wait_stats_set_sleep_start(
	struct sched_statistics *stats, u64 value)
{
	stats->sleep_start = value;
}

u64 rust_helper_sched_wait_stats_get_sleep_max(
	const struct sched_statistics *stats)
{
	return stats->sleep_max;
}

void rust_helper_sched_wait_stats_set_sleep_max(struct sched_statistics *stats,
						u64 value)
{
	stats->sleep_max = value;
}

s64 rust_helper_sched_wait_stats_get_sleep_runtime(
	const struct sched_statistics *stats)
{
	return stats->sum_sleep_runtime;
}

void rust_helper_sched_wait_stats_set_sleep_runtime(
	struct sched_statistics *stats, s64 value)
{
	stats->sum_sleep_runtime = value;
}

u64 rust_helper_sched_wait_stats_get_block_start(
	const struct sched_statistics *stats)
{
	return stats->block_start;
}

void rust_helper_sched_wait_stats_set_block_start(
	struct sched_statistics *stats, u64 value)
{
	stats->block_start = value;
}

u64 rust_helper_sched_wait_stats_get_block_max(
	const struct sched_statistics *stats)
{
	return stats->block_max;
}

void rust_helper_sched_wait_stats_set_block_max(struct sched_statistics *stats,
						u64 value)
{
	stats->block_max = value;
}

s64 rust_helper_sched_wait_stats_get_block_runtime(
	const struct sched_statistics *stats)
{
	return stats->sum_block_runtime;
}

void rust_helper_sched_wait_stats_set_block_runtime(
	struct sched_statistics *stats, s64 value)
{
	stats->sum_block_runtime = value;
}

u64 rust_helper_sched_wait_stats_get_iowait_sum(
	const struct sched_statistics *stats)
{
	return stats->iowait_sum;
}

void rust_helper_sched_wait_stats_set_iowait_sum(struct sched_statistics *stats,
						 u64 value)
{
	stats->iowait_sum = value;
}

u64 rust_helper_sched_wait_stats_get_iowait_count(
	const struct sched_statistics *stats)
{
	return stats->iowait_count;
}

void rust_helper_sched_wait_stats_set_iowait_count(
	struct sched_statistics *stats, u64 value)
{
	stats->iowait_count = value;
}

void rust_helper_sched_wait_stats_trace_wait(struct task_struct *task,
					     u64 delta)
{
	trace_sched_stat_wait(task, delta);
}

void rust_helper_sched_wait_stats_trace_sleep(struct task_struct *task,
					      u64 delta)
{
	trace_sched_stat_sleep(task, delta);
}

void rust_helper_sched_wait_stats_trace_iowait(struct task_struct *task,
					       u64 delta)
{
	trace_sched_stat_iowait(task, delta);
}

void rust_helper_sched_wait_stats_trace_blocked(struct task_struct *task,
						u64 delta)
{
	trace_sched_stat_blocked(task, delta);
}

void rust_helper_sched_wait_stats_account_latency(struct task_struct *task,
						  int usecs, bool sleep)
{
	account_scheduler_latency(task, usecs, sleep);
}
#endif /* CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE */

#ifndef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
void __update_stats_wait_start(struct rq *rq, struct task_struct *p,
			       struct sched_statistics *stats)
{
	u64 wait_start, prev_wait_start;

	wait_start = rq_clock(rq);
	prev_wait_start = schedstat_val(stats->wait_start);

	if (p && likely(wait_start > prev_wait_start))
		wait_start -= prev_wait_start;

	__schedstat_set(stats->wait_start, wait_start);
}

void __update_stats_wait_end(struct rq *rq, struct task_struct *p,
			     struct sched_statistics *stats)
{
	u64 delta = rq_clock(rq) - schedstat_val(stats->wait_start);

	if (p) {
		if (task_on_rq_migrating(p)) {
			/*
			 * Preserve migrating task's wait time so wait_start
			 * time stamp can be adjusted to accumulate wait time
			 * prior to migration.
			 */
			__schedstat_set(stats->wait_start, delta);

			return;
		}

		trace_sched_stat_wait(p, delta);
	}

	__schedstat_set(stats->wait_max,
			max(schedstat_val(stats->wait_max), delta));
	__schedstat_inc(stats->wait_count);
	__schedstat_add(stats->wait_sum, delta);
	__schedstat_set(stats->wait_start, 0);
}

void __update_stats_enqueue_sleeper(struct rq *rq, struct task_struct *p,
				    struct sched_statistics *stats)
{
	u64 sleep_start, block_start;

	sleep_start = schedstat_val(stats->sleep_start);
	block_start = schedstat_val(stats->block_start);

	if (sleep_start) {
		u64 delta = rq_clock(rq) - sleep_start;

		if ((s64)delta < 0)
			delta = 0;

		if (unlikely(delta > schedstat_val(stats->sleep_max)))
			__schedstat_set(stats->sleep_max, delta);

		__schedstat_set(stats->sleep_start, 0);
		__schedstat_add(stats->sum_sleep_runtime, delta);

		if (p) {
			account_scheduler_latency(p, delta >> 10, 1);
			trace_sched_stat_sleep(p, delta);
		}
	}

	if (block_start) {
		u64 delta = rq_clock(rq) - block_start;

		if ((s64)delta < 0)
			delta = 0;

		if (unlikely(delta > schedstat_val(stats->block_max)))
			__schedstat_set(stats->block_max, delta);

		__schedstat_set(stats->block_start, 0);
		__schedstat_add(stats->sum_sleep_runtime, delta);
		__schedstat_add(stats->sum_block_runtime, delta);

		if (p) {
			if (p->in_iowait) {
				__schedstat_add(stats->iowait_sum, delta);
				__schedstat_inc(stats->iowait_count);
				trace_sched_stat_iowait(p, delta);
			}

			trace_sched_stat_blocked(p, delta);

			account_scheduler_latency(p, delta >> 10, 0);
		}
	}
}
#endif /* !CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE */

#ifdef CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST
u64 sched_wait_statistics_state_test_call(unsigned int call,
					  struct task_struct *task,
					  struct sched_statistics *stats)
{
	struct rq_flags rf;
	unsigned long flags;
	struct rq *rq;
	u64 clock;

	preempt_disable();
	local_irq_save(flags);
	rq = cpu_rq(smp_processor_id());
	rq_lock(rq, &rf);
	update_rq_clock(rq);
	clock = rq_clock(rq);

	switch (call) {
	case RUST_SCHED_WAIT_STATS_CALL_WAIT_START:
		__update_stats_wait_start(rq, task, stats);
		break;
	case RUST_SCHED_WAIT_STATS_CALL_WAIT_END:
		__update_stats_wait_end(rq, task, stats);
		break;
	case RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER:
		__update_stats_enqueue_sleeper(rq, task, stats);
		break;
	}

	rq_unlock(rq, &rf);
	local_irq_restore(flags);
	preempt_enable();

	return clock;
}
#endif

/*
 * Current schedstat API version.
 *
 * Bump this up when changing the output format or the meaning of an existing
 * format, so that tools can adapt (or abort)
 */
#define SCHEDSTAT_VERSION 17

static int show_schedstat(struct seq_file *seq, void *v)
{
	int cpu;

	if (v == (void *)1) {
		seq_printf(seq, "version %d\n", SCHEDSTAT_VERSION);
		seq_printf(seq, "timestamp %lu\n", jiffies);
	} else {
		struct rq *rq;
		struct sched_domain *sd;
		int dcount = 0;
		cpu = (unsigned long)(v - 2);
		rq = cpu_rq(cpu);

		/* runqueue-specific stats */
		seq_printf(seq,
		    "cpu%d %u 0 %u %u %u %u %llu %llu %lu",
		    cpu, rq->yld_count,
		    rq->sched_count, rq->sched_goidle,
		    rq->ttwu_count, rq->ttwu_local,
		    rq->rq_cpu_time,
		    rq->rq_sched_info.run_delay, rq->rq_sched_info.pcount);

		seq_printf(seq, "\n");

		/* domain-specific stats */
		rcu_read_lock();
		for_each_domain(cpu, sd) {
			enum cpu_idle_type itype;

			seq_printf(seq, "domain%d %s %*pb", dcount++, sd->name,
				   cpumask_pr_args(sched_domain_span(sd)));
			for (itype = 0; itype < CPU_MAX_IDLE_TYPES; itype++) {
				seq_printf(seq, " %u %u %u %u %u %u %u %u %u %u %u",
				    sd->lb_count[itype],
				    sd->lb_balanced[itype],
				    sd->lb_failed[itype],
				    sd->lb_imbalance_load[itype],
				    sd->lb_imbalance_util[itype],
				    sd->lb_imbalance_task[itype],
				    sd->lb_imbalance_misfit[itype],
				    sd->lb_gained[itype],
				    sd->lb_hot_gained[itype],
				    sd->lb_nobusyq[itype],
				    sd->lb_nobusyg[itype]);
			}
			seq_printf(seq,
				   " %u %u %u %u %u %u %u %u %u %u %u %u\n",
			    sd->alb_count, sd->alb_failed, sd->alb_pushed,
			    sd->sbe_count, sd->sbe_balanced, sd->sbe_pushed,
			    sd->sbf_count, sd->sbf_balanced, sd->sbf_pushed,
			    sd->ttwu_wake_remote, sd->ttwu_move_affine,
			    sd->ttwu_move_balance);
		}
		rcu_read_unlock();
	}
	return 0;
}

/*
 * This iterator needs some explanation.
 * It returns 1 for the header position.
 * This means 2 is cpu 0.
 * In a hotplugged system some CPUs, including cpu 0, may be missing so we have
 * to use cpumask_* to iterate over the CPUs.
 */
static void *schedstat_start(struct seq_file *file, loff_t *offset)
{
	unsigned long n = *offset;

	if (n == 0)
		return (void *) 1;

	n--;

	if (n > 0)
		n = cpumask_next(n - 1, cpu_online_mask);
	else
		n = cpumask_first(cpu_online_mask);

	*offset = n + 1;

	if (n < nr_cpu_ids)
		return (void *)(unsigned long)(n + 2);

	return NULL;
}

static void *schedstat_next(struct seq_file *file, void *data, loff_t *offset)
{
	(*offset)++;

	return schedstat_start(file, offset);
}

static void schedstat_stop(struct seq_file *file, void *data)
{
}

static const struct seq_operations schedstat_sops = {
	.start = schedstat_start,
	.next  = schedstat_next,
	.stop  = schedstat_stop,
	.show  = show_schedstat,
};

static int __init proc_schedstat_init(void)
{
	proc_create_seq("schedstat", 0, NULL, &schedstat_sops);
	return 0;
}
subsys_initcall(proc_schedstat_init);
