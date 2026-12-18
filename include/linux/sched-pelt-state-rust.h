/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_PELT_STATE_RUST_H
#define _LINUX_SCHED_PELT_STATE_RUST_H

#include <linux/types.h>

struct sched_avg;
struct sched_entity;
struct cfs_rq;
struct rq;
struct task_struct;

#ifdef CONFIG_RUST_SCHED_PELT_STATE

#ifdef CONFIG_SCHED_HW_PRESSURE
#include <linux/sched-pelt-hw-rust.h>
#endif

unsigned long rust_helper_sched_pelt_se_weight(const struct sched_entity *se);
unsigned long rust_helper_sched_pelt_se_runnable(const struct sched_entity *se);
unsigned long rust_helper_sched_pelt_scale_load_down(unsigned long weight);
bool rust_helper_sched_pelt_entity_is_task(const struct sched_entity *se);
bool rust_helper_sched_pelt_util_est_enabled(void);

struct sched_avg *rust_helper_sched_pelt_cfs_avg(struct cfs_rq *cfs_rq);
unsigned long
rust_helper_sched_pelt_cfs_load_weight(const struct cfs_rq *cfs_rq);
unsigned long
rust_helper_sched_pelt_cfs_h_nr_runnable(const struct cfs_rq *cfs_rq);
bool rust_helper_sched_pelt_cfs_running(const struct cfs_rq *cfs_rq);
bool rust_helper_sched_pelt_se_running(const struct cfs_rq *cfs_rq,
				       const struct sched_entity *se);

struct sched_avg *rust_helper_sched_pelt_rq_avg_rt(struct rq *rq);
struct sched_avg *rust_helper_sched_pelt_rq_avg_dl(struct rq *rq);
#ifdef CONFIG_HAVE_SCHED_AVG_IRQ
struct sched_avg *rust_helper_sched_pelt_rq_avg_irq(struct rq *rq);
#endif
bool rust_helper_sched_pelt_rq_runs_rt(const struct rq *rq);
bool rust_helper_sched_pelt_rq_runs_dl(const struct rq *rq);
u64 rust_helper_sched_pelt_rq_clock_pelt(struct rq *rq);
u64 rust_helper_sched_pelt_rq_clock_task(struct rq *rq);
u64 rust_helper_sched_pelt_rq_clock(struct rq *rq);
u64 rust_helper_sched_pelt_rq_hw_pressure(const struct rq *rq);
u64 rust_helper_sched_pelt_rq_irq_time(const struct rq *rq, u64 running);
void rust_helper_sched_pelt_assert_rq_held(struct rq *rq);

void rust_helper_sched_pelt_trace_se(struct sched_entity *se);
void rust_helper_sched_pelt_trace_cfs(struct cfs_rq *cfs_rq);
void rust_helper_sched_pelt_trace_rt(struct rq *rq);
void rust_helper_sched_pelt_trace_dl(struct rq *rq);
void rust_helper_sched_pelt_trace_hw(struct rq *rq);
void rust_helper_sched_pelt_trace_irq(struct rq *rq);

struct sched_entity *rust_helper_sched_pelt_task_se(struct task_struct *p);
struct cfs_rq *rust_helper_sched_pelt_task_cfs_rq(struct task_struct *p);
bool rust_helper_sched_pelt_task_is_fair(const struct task_struct *p);
u64 rust_helper_sched_pelt_cfs_clock(struct cfs_rq *cfs_rq);
long rust_helper_sched_pelt_cfs_cpu_capacity(const struct cfs_rq *cfs_rq);

#endif /* CONFIG_RUST_SCHED_PELT_STATE */

#endif /* _LINUX_SCHED_PELT_STATE_RUST_H */
