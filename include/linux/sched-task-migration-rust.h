/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_TASK_MIGRATION_RUST_H
#define _LINUX_SCHED_TASK_MIGRATION_RUST_H

#include <linux/types.h>

struct cpumask;
struct rq;
struct rq_flags;
struct task_struct;

#ifdef CONFIG_RUST_SCHED_TASK_MIGRATION_AFFINITY

#define RUST_SCHED_FALLBACK_CPUSET 0
#define RUST_SCHED_FALLBACK_POSSIBLE 1
#define RUST_SCHED_FALLBACK_FAIL 2
#define RUST_SCHED_FALLBACK_FORCE 0x80

#define RUST_SCHED_MIGRATION_STOP_FINISH 0x01
#define RUST_SCHED_MIGRATION_STOP_CLEAR_PENDING 0x02
#define RUST_SCHED_MIGRATION_STOP_COMPLETE 0x04
#define RUST_SCHED_MIGRATION_STOP_MOVE 0x08
#define RUST_SCHED_MIGRATION_STOP_WAKE 0x10
#define RUST_SCHED_MIGRATION_STOP_REARM 0x20

struct rust_migration_stop_state {
	struct rq *rq;
	struct rq_flags *rf;
	struct task_struct *task;
	void *pending;
	int dest_cpu;
	bool task_rq_matches;
	bool pending_mismatch;
	bool migration_disabled;
	bool task_cpu_in_cpus_mask;
	bool task_cpu_in_cpus_ptr;
	bool pending_stop_pending;
	bool task_on_rq_queued;
};

int select_fallback_rq(int cpu, struct task_struct *task);
int migration_cpu_stop(void *data);

int rust_helper_sched_fallback_cpu_to_node(int cpu);
const struct cpumask *rust_helper_sched_fallback_node_mask(int nid);
const struct cpumask *
rust_helper_sched_fallback_task_cpus(const struct task_struct *task);
int rust_helper_sched_fallback_first_cpu(const struct cpumask *mask);
int rust_helper_sched_fallback_next_cpu(const struct cpumask *mask, int cpu);
int rust_helper_sched_fallback_nr_cpu_ids(void);
bool rust_helper_sched_fallback_cpu_allowed(struct task_struct *task, int cpu);
bool rust_helper_sched_fallback_cpuset(struct task_struct *task);
void rust_helper_sched_fallback_set_fallback(struct task_struct *task);
bool rust_helper_sched_fallback_task_has_mm(const struct task_struct *task);
bool rust_helper_sched_fallback_rate_limit(void);
void rust_helper_sched_fallback_report(struct task_struct *task, int cpu);
__noreturn void rust_helper_sched_fallback_bug(void);

void rust_helper_migration_stop_begin(void *data,
				      struct rust_migration_stop_state *state,
				      struct rq_flags *rf);
void rust_helper_migration_stop_warn_pending(void);
void rust_helper_migration_stop_warn_no_rearm(void);
void rust_helper_migration_clear(struct rust_migration_stop_state *state);
void rust_helper_migration_stop_move(struct rust_migration_stop_state *state);
void rust_helper_migration_stop_wake(struct rust_migration_stop_state *state);
void rust_helper_migration_stop_rearm(struct rust_migration_stop_state *state);
void rust_helper_migration_stop_finish(struct rust_migration_stop_state *state,
				       bool complete);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_fallback_next(unsigned int stage,
				      bool cpuset_succeeded);
bool rust_fallback_report(unsigned int stage, bool task_has_mm,
			  bool rate_limit);
unsigned int
rust_sched_migration_stop_select(bool task_rq_matches, bool pending,
				 bool migration_disabled, bool cpu_in_cpus_mask,
				 bool cpu_in_cpus_ptr, bool task_on_rq_queued);
bool rust_sched_migration_stop_rearm_select(bool rearm,
					    bool pending_stop_pending);
#endif

#endif /* CONFIG_RUST_SCHED_TASK_MIGRATION_AFFINITY */

#endif /* _LINUX_SCHED_TASK_MIGRATION_RUST_H */
