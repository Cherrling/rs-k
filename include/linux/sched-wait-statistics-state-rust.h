/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_WAIT_STATISTICS_STATE_RUST_H
#define _LINUX_SCHED_WAIT_STATISTICS_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/types.h>

struct rq;
struct sched_statistics;
struct task_struct;

#define RUST_SCHED_WAIT_STATS_STAGE_ENTRY 0
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_SAMPLE 1
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_BRANCH 2
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_TRACE 3
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMMIT 4
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMPLETE 5
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_SAMPLE 6
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_BRANCH 7
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_MIGRATING 8
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_AGGREGATE 9
#define RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_COMPLETE 10
#define RUST_SCHED_WAIT_STATS_STAGE_SLEEPER_SNAPSHOT 11
#define RUST_SCHED_WAIT_STATS_STAGE_SLEEPER_BRANCH 12
#define RUST_SCHED_WAIT_STATS_STAGE_SLEEP_SAMPLE 13
#define RUST_SCHED_WAIT_STATS_STAGE_SLEEP_COMMIT 14
#define RUST_SCHED_WAIT_STATS_STAGE_SLEEP_TASK 15
#define RUST_SCHED_WAIT_STATS_STAGE_BLOCK_SAMPLE 16
#define RUST_SCHED_WAIT_STATS_STAGE_BLOCK_COMMIT 17
#define RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TASK 18
#define RUST_SCHED_WAIT_STATS_STAGE_IOWAIT 19
#define RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TRACE 20
#define RUST_SCHED_WAIT_STATS_STAGE_BLOCK_LATENCY 21
#define RUST_SCHED_WAIT_STATS_STAGE_COMPLETE 22
#define RUST_SCHED_WAIT_STATS_STAGE_ROLLBACK 23
#define RUST_SCHED_WAIT_STATS_STAGE_COUNT 24

#define RUST_SCHED_WAIT_STATS_FAIL_ADMISSION 0
#define RUST_SCHED_WAIT_STATS_FAIL_BRANCH 1
#define RUST_SCHED_WAIT_STATS_FAIL_COMMIT 2

#define RUST_SCHED_WAIT_STATS_CALL_WAIT_START 0
#define RUST_SCHED_WAIT_STATS_CALL_WAIT_END 1
#define RUST_SCHED_WAIT_STATS_CALL_ENQUEUE_SLEEPER 2

#ifdef CONFIG_SCHEDSTATS
void __update_stats_wait_start(struct rq *rq, struct task_struct *p,
			       struct sched_statistics *stats);
void __update_stats_wait_end(struct rq *rq, struct task_struct *p,
			     struct sched_statistics *stats);
void __update_stats_enqueue_sleeper(struct rq *rq, struct task_struct *p,
				    struct sched_statistics *stats);
#endif

#ifdef CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE
u64 rust_helper_sched_wait_stats_rq_clock(struct rq *rq);
bool rust_helper_sched_wait_stats_task_on_rq_migrating(
	const struct task_struct *task);
bool rust_helper_sched_wait_stats_task_in_iowait(const struct task_struct *task);

u64 rust_helper_sched_wait_stats_get_wait_start(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_wait_start(struct sched_statistics *stats,
						 u64 value);
u64 rust_helper_sched_wait_stats_get_wait_max(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_wait_max(struct sched_statistics *stats,
					       u64 value);
u64 rust_helper_sched_wait_stats_get_wait_count(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_wait_count(struct sched_statistics *stats,
						 u64 value);
u64 rust_helper_sched_wait_stats_get_wait_sum(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_wait_sum(struct sched_statistics *stats,
					       u64 value);

u64 rust_helper_sched_wait_stats_get_sleep_start(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_sleep_start(
	struct sched_statistics *stats, u64 value);
u64 rust_helper_sched_wait_stats_get_sleep_max(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_sleep_max(struct sched_statistics *stats,
						u64 value);
s64 rust_helper_sched_wait_stats_get_sleep_runtime(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_sleep_runtime(
	struct sched_statistics *stats, s64 value);

u64 rust_helper_sched_wait_stats_get_block_start(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_block_start(
	struct sched_statistics *stats, u64 value);
u64 rust_helper_sched_wait_stats_get_block_max(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_block_max(struct sched_statistics *stats,
						u64 value);
s64 rust_helper_sched_wait_stats_get_block_runtime(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_block_runtime(
	struct sched_statistics *stats, s64 value);

u64 rust_helper_sched_wait_stats_get_iowait_sum(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_iowait_sum(struct sched_statistics *stats,
						 u64 value);
u64 rust_helper_sched_wait_stats_get_iowait_count(
	const struct sched_statistics *stats);
void rust_helper_sched_wait_stats_set_iowait_count(
	struct sched_statistics *stats, u64 value);

void rust_helper_sched_wait_stats_trace_wait(struct task_struct *task,
					     u64 delta);
void rust_helper_sched_wait_stats_trace_sleep(struct task_struct *task,
					      u64 delta);
void rust_helper_sched_wait_stats_trace_iowait(struct task_struct *task,
					       u64 delta);
void rust_helper_sched_wait_stats_trace_blocked(struct task_struct *task,
						u64 delta);
void rust_helper_sched_wait_stats_account_latency(struct task_struct *task,
						  int usecs, bool sleep);

#ifdef CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST
void rust_sched_wait_stats_test_reset(struct sched_statistics *stats);
unsigned int rust_sched_wait_stats_test_count(unsigned int stage);
unsigned int rust_sched_wait_stats_test_failure_count(void);
void rust_sched_wait_stats_test_fail_next(unsigned int failure);
unsigned int rust_sched_wait_stats_test_last_stage(void);
bool rust_sched_wait_stats_test_should_fail(unsigned int failure);
unsigned int rust_sched_wait_stats_test_last_failure(void);
#endif
#endif

#ifdef CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST
u64 sched_wait_statistics_state_test_call(unsigned int call,
					  struct task_struct *task,
					  struct sched_statistics *stats);
#endif
#endif /* _LINUX_SCHED_WAIT_STATISTICS_STATE_RUST_H */
