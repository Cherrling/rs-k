/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_AFFINITY_CHANGE_STATE_RUST_H
#define _LINUX_SCHED_AFFINITY_CHANGE_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/completion.h>
#include <linux/cpumask_types.h>
#include <linux/lockdep_types.h>
#include <linux/refcount.h>
#include <linux/stop_machine.h>
#include <linux/types.h>

struct affinity_context;
struct rq;
struct rq_flags;
struct task_struct;

/*
 * C-owned storage for private scheduler layouts. The scheduler core verifies
 * every field offset and the total size against the private C types.
 */
struct rust_sched_affinity_rq_flags {
	unsigned long flags;
	struct pin_cookie cookie;
	unsigned int clock_update_flags;
};

struct rust_sched_affinity_context {
	const struct cpumask *new_mask;
	struct cpumask *user_mask;
	unsigned int flags;
};

struct rust_sched_affinity_pending {
	refcount_t refs;
	unsigned int stop_pending;
	struct completion done;
	struct cpu_stop_work stop_work;
	struct task_struct *task;
	int dest_cpu;
	struct rust_sched_affinity_pending *pending;
};

struct rust_sched_affinity_snapshot {
	cpumask_t cpus_mask;
	const struct cpumask *cpus_ptr;
	struct cpumask *user_cpus_ptr;
	int nr_cpus_allowed;
};

struct rust_sched_affinity_task_state {
	struct task_struct *task;
	const struct cpumask *cpus_mask;
	const struct cpumask *cpus_ptr;
	struct cpumask *user_cpus_ptr;
	struct task_struct *migration_pending;
	int task_cpu;
	int nr_cpus_allowed;
	bool kthread;
	bool no_setaffinity;
	bool migration_disabled;
	bool task_current;
	bool current_donor;
	bool on_cpu;
	bool waking;
	bool queued;
	bool migration_push;
	bool push_busy;
};

struct rust_sched_affinity_context_state {
	const struct cpumask *new_mask;
	struct cpumask *user_mask;
	unsigned int flags;
};

struct rust_sched_affinity_mask_sources {
	const struct cpumask *possible;
	const struct cpumask *active;
	const struct cpumask *online;
	int nr_cpu_ids;
};

#define RUST_SCHED_AFFINITY_SCA_CHECK 0x01U
#define RUST_SCHED_AFFINITY_SCA_MIGRATE_DISABLE 0x02U
#define RUST_SCHED_AFFINITY_SCA_MIGRATE_ENABLE 0x04U
#define RUST_SCHED_AFFINITY_SCA_USER 0x08U
#define RUST_SCHED_AFFINITY_MIGRATE_FLAGS         \
	(RUST_SCHED_AFFINITY_SCA_MIGRATE_ENABLE | \
	 RUST_SCHED_AFFINITY_SCA_MIGRATE_DISABLE)

#define RUST_SCHED_AFFINITY_EINVAL (-22)
#define RUST_SCHED_AFFINITY_EBUSY (-16)
#define RUST_SCHED_AFFINITY_ENOMEM (-12)

#define RUST_SCHED_AFFINITY_STAGE_ENTRY 0
#define RUST_SCHED_AFFINITY_STAGE_CONTEXT 1
#define RUST_SCHED_AFFINITY_STAGE_INTERSECT 2
#define RUST_SCHED_AFFINITY_STAGE_VALIDATED 3
#define RUST_SCHED_AFFINITY_STAGE_SNAPSHOT 4
#define RUST_SCHED_AFFINITY_STAGE_PUBLISHED 5
#define RUST_SCHED_AFFINITY_STAGE_PENDING 6
#define RUST_SCHED_AFFINITY_STAGE_COMPLETE 7
#define RUST_SCHED_AFFINITY_STAGE_WAIT 8
#define RUST_SCHED_AFFINITY_STAGE_RELEASED 9
#define RUST_SCHED_AFFINITY_STAGE_ROLLBACK 10
#define RUST_SCHED_AFFINITY_STAGE_COUNT 11

#define RUST_SCHED_AFFINITY_FAIL_ADMISSION 0
#define RUST_SCHED_AFFINITY_FAIL_PUBLISH 1
#define RUST_SCHED_AFFINITY_FAIL_PENDING 2

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE

int __set_cpus_allowed_ptr(struct task_struct *task,
			   struct affinity_context *ctx);
void set_cpus_allowed_common(struct task_struct *task,
			     struct affinity_context *ctx);
int set_cpus_allowed_ptr(struct task_struct *task,
			 const struct cpumask *new_mask);
int __set_cpus_allowed_ptr_locked(struct task_struct *task,
				  struct affinity_context *ctx, struct rq *rq,
				  struct rq_flags *rf);

int rust_helper_sched_affinity_probe_task(
	struct task_struct *task, struct rq *rq,
	struct rust_sched_affinity_task_state *state);
void rust_helper_sched_affinity_probe_context(
	struct affinity_context *ctx,
	struct rust_sched_affinity_context_state *state);
bool rust_helper_sched_affinity_intersect_user(struct rq *rq,
					       struct task_struct *task,
					       struct affinity_context *ctx);
void rust_helper_sched_affinity_valid_masks(
	const struct rust_sched_affinity_task_state *state,
	struct rust_sched_affinity_mask_sources *masks);
bool rust_helper_sched_affinity_mask_subset(const struct cpumask *mask,
					    const struct cpumask *set);
bool rust_helper_sched_affinity_mask_equal(const struct cpumask *left,
					   const struct cpumask *right);
int rust_helper_sched_affinity_choose_destination(
	const struct cpumask *valid, const struct cpumask *requested);
bool rust_helper_sched_affinity_task_mask_contains_cpu(
	const struct rust_sched_affinity_task_state *state, int cpu);

void rust_helper_sched_affinity_publish_context_mask(
	struct task_struct *task, struct affinity_context *ctx);
void rust_helper_sched_affinity_snapshot_mask(
	struct task_struct *task,
	struct rust_sched_affinity_snapshot *snapshot);
void rust_helper_sched_affinity_restore_mask(
	struct task_struct *task, struct affinity_context *ctx,
	const struct rust_sched_affinity_snapshot *snapshot);
void rust_helper_sched_affinity_swap_user_mask(struct task_struct *task,
					       struct affinity_context *ctx);
void rust_helper_sched_affinity_publish_common_mask(
	struct task_struct *task, struct affinity_context *ctx);
void rust_helper_sched_affinity_set_cpus_ptr(struct task_struct *task,
					     const struct cpumask *mask);

struct rq *rust_helper_sched_affinity_lock_task_rq(
	struct task_struct *task, struct rust_sched_affinity_rq_flags *rf);
void rust_helper_sched_affinity_unlock_task_rq(
	struct rq *rq, struct task_struct *task,
	struct rust_sched_affinity_rq_flags *rf);
void rust_helper_sched_affinity_enter_push(struct rq *rq,
					   struct task_struct *task);
void rust_helper_sched_affinity_finish_immediate(
	struct rq *rq, struct task_struct *task,
	struct rust_sched_affinity_rq_flags *rf, bool push);
void rust_helper_sched_affinity_finish_stop(
	struct rq *rq, struct task_struct *task,
	struct rust_sched_affinity_rq_flags *rf, bool queue,
	struct rust_sched_affinity_pending *pending);

void rust_helper_sched_affinity_pending_init(
	struct rust_sched_affinity_pending *pending, struct task_struct *task,
	int dest_cpu);
void rust_helper_sched_affinity_pending_install(
	struct task_struct *task, struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_update(
	struct rust_sched_affinity_pending *pending, int dest_cpu);
bool rust_helper_sched_affinity_pending_stop_pending(
	const struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_set_stop_pending(
	struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_clear(struct task_struct *task);
void rust_helper_sched_affinity_pending_complete(
	struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_wait(
	struct rust_sched_affinity_pending *pending);
bool rust_helper_sched_affinity_pending_ref_dec(
	struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_ref_wake(
	struct rust_sched_affinity_pending *pending);
void rust_helper_sched_affinity_pending_wait_refs(
	struct rust_sched_affinity_pending *pending);
struct rq *
rust_helper_sched_affinity_move_queued(struct rq *rq,
				       struct rust_sched_affinity_rq_flags *rf,
				       struct task_struct *task, int dest_cpu);
void rust_helper_sched_affinity_clear_migration_push(struct task_struct *task);
void rust_helper_sched_affinity_warn_migrate_disabled(void);
void rust_helper_sched_affinity_warn_missing_pending(void);
void rust_helper_sched_affinity_warn_stop_pending(void);

#ifdef CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST
void rust_sched_affinity_test_reset(void);
unsigned int rust_sched_affinity_test_count(unsigned int stage);
unsigned int rust_sched_affinity_test_failure_count(void);
void rust_sched_affinity_test_fail_next(unsigned int failure);
unsigned int rust_sched_affinity_test_last_plan(void);
#endif

#endif /* CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE */

#endif /* _LINUX_SCHED_AFFINITY_CHANGE_STATE_RUST_H */
