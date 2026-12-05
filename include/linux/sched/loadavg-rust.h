/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_LOADAVG_RUST_H
#define _LINUX_SCHED_LOADAVG_RUST_H

#include <linux/types.h>
#include <linux/sched/loadavg.h>

struct rq;

#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE

struct rust_sched_load_rq_state {
	unsigned int nr_running;
	unsigned long nr_uninterruptible;
	long calc_load_active;
	unsigned long calc_load_update;
};

struct rust_sched_load_fold_result {
	long delta;
	long active;
};

struct rust_sched_load_global_result {
	unsigned long avenrun[3];
	unsigned long update;
};

struct rust_sched_load_catchup_result {
	bool updated;
	unsigned long periods;
	unsigned long avenrun[3];
	unsigned long update;
};

struct rust_sched_load_tick_result {
	bool due;
	long delta;
	long active;
	unsigned long update;
};

unsigned long rust_helper_sched_load_now(void);
unsigned long rust_helper_sched_load_period(void);
void rust_helper_sched_load_rq_snapshot(struct rq *rq,
					struct rust_sched_load_rq_state *state);
void rust_helper_sched_load_rq_set_active(struct rq *rq, long active);
void rust_helper_sched_load_rq_set_update(struct rq *rq, unsigned long update);
long rust_helper_sched_load_tasks_read(void);
void rust_helper_sched_load_tasks_add(long delta);
unsigned long rust_helper_sched_load_update_read(void);
void rust_helper_sched_load_update_write(unsigned long update);
unsigned long rust_helper_sched_load_avenrun_read(unsigned int index);
void rust_helper_sched_load_avenrun_write(unsigned int index,
					  unsigned long load);
long rust_helper_sched_load_nohz_take(void);
void rust_helper_sched_load_nohz_finish(void);

#ifdef CONFIG_KUNIT

#define RUST_SCHED_LOAD_STAGE_GET_ENTRY 0
#define RUST_SCHED_LOAD_STAGE_GET_READ 1
#define RUST_SCHED_LOAD_STAGE_GET_COMPUTE 2
#define RUST_SCHED_LOAD_STAGE_GET_WRITE 3
#define RUST_SCHED_LOAD_STAGE_GET_RETURN 4
#define RUST_SCHED_LOAD_STAGE_FOLD_ENTRY 5
#define RUST_SCHED_LOAD_STAGE_FOLD_SNAPSHOT 6
#define RUST_SCHED_LOAD_STAGE_FOLD_COMPUTE 7
#define RUST_SCHED_LOAD_STAGE_FOLD_STORE 8
#define RUST_SCHED_LOAD_STAGE_FOLD_RETURN 9
#define RUST_SCHED_LOAD_STAGE_GLOBAL_ENTRY 10
#define RUST_SCHED_LOAD_STAGE_GLOBAL_TIME 11
#define RUST_SCHED_LOAD_STAGE_GLOBAL_NOHZ_TAKE 12
#define RUST_SCHED_LOAD_STAGE_GLOBAL_NOHZ_ADD 13
#define RUST_SCHED_LOAD_STAGE_GLOBAL_TASKS 14
#define RUST_SCHED_LOAD_STAGE_GLOBAL_COMPUTE 15
#define RUST_SCHED_LOAD_STAGE_GLOBAL_STORE 16
#define RUST_SCHED_LOAD_STAGE_GLOBAL_UPDATE 17
#define RUST_SCHED_LOAD_STAGE_GLOBAL_NOHZ_CHECK 18
#define RUST_SCHED_LOAD_STAGE_GLOBAL_CATCHUP 19
#define RUST_SCHED_LOAD_STAGE_GLOBAL_FLIP 20
#define RUST_SCHED_LOAD_STAGE_GLOBAL_RETURN 21
#define RUST_SCHED_LOAD_STAGE_TICK_ENTRY 22
#define RUST_SCHED_LOAD_STAGE_TICK_SNAPSHOT 23
#define RUST_SCHED_LOAD_STAGE_TICK_TIME 24
#define RUST_SCHED_LOAD_STAGE_TICK_FOLD 25
#define RUST_SCHED_LOAD_STAGE_TICK_TASKS 26
#define RUST_SCHED_LOAD_STAGE_TICK_UPDATE 27
#define RUST_SCHED_LOAD_STAGE_TICK_STORE 28
#define RUST_SCHED_LOAD_STAGE_TICK_RETURN 29
#define RUST_SCHED_LOAD_STAGE_CATCHUP_TIME 30
#define RUST_SCHED_LOAD_STAGE_COMPLETE 31
#define RUST_SCHED_LOAD_STAGE_COUNT 32

unsigned long rust_sched_load_test_calc_load(unsigned long load,
					     unsigned long exp,
					     unsigned long active);
unsigned long rust_sched_load_test_calc_load_n(unsigned long load,
					       unsigned long exp,
					       unsigned long active,
					       unsigned int periods);
bool rust_sched_load_test_time_before(unsigned long now, unsigned long target);
struct rust_sched_load_fold_result
rust_sched_load_test_fold(unsigned int nr_running,
			  unsigned long nr_uninterruptible, long adjust,
			  long active);
struct rust_sched_load_global_result
rust_sched_load_test_global(unsigned long sample_window, long tasks,
			    const unsigned long avenrun[3]);
struct rust_sched_load_catchup_result
rust_sched_load_test_catchup(unsigned long sample_window, unsigned long now,
			     long tasks, const unsigned long avenrun[3]);
struct rust_sched_load_tick_result
rust_sched_load_test_tick(unsigned long now, unsigned long update,
			  unsigned int nr_running,
			  unsigned long nr_uninterruptible, long active);
bool rust_sched_load_test_observe_stage(unsigned int stage);
void rust_sched_load_test_reset(void);
unsigned int rust_sched_load_test_count(unsigned int stage);
unsigned int rust_sched_load_test_failure_count(void);
void rust_sched_load_test_fail_next(unsigned int stage);
bool rust_sched_load_test_should_fail(unsigned int stage);

#endif /* CONFIG_KUNIT */

#endif /* CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE */

#ifdef CONFIG_SCHED_LOADAVG_KUNIT_TEST

struct rq *sched_loadavg_test_rq_alloc(unsigned int nr_running,
				       unsigned long nr_uninterruptible,
				       long active, unsigned long update);
void sched_loadavg_test_rq_free(struct rq *rq);
long sched_loadavg_test_rq_active(const struct rq *rq);
unsigned long sched_loadavg_test_rq_update(const struct rq *rq);
void sched_loadavg_test_snapshot(unsigned long loads[3], long *tasks,
				 unsigned long *update);

#endif /* CONFIG_SCHED_LOADAVG_KUNIT_TEST */

#endif /* _LINUX_SCHED_LOADAVG_RUST_H */
