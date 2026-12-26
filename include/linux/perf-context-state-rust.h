/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PERF_CONTEXT_STATE_RUST_H
#define _LINUX_PERF_CONTEXT_STATE_RUST_H

#include <linux/perf_event.h>
#include <linux/rcupdate.h>

#ifdef CONFIG_RUST_PERF_CONTEXT_STATE

struct perf_event_context *alloc_perf_context(struct task_struct *task);
void __perf_event_init_context(struct perf_event_context *ctx);
void get_ctx(struct perf_event_context *ctx);
void put_ctx(struct perf_event_context *ctx);
struct perf_event_context *perf_event_ctx_lock_nested(struct perf_event *event,
						      int nesting);
struct perf_event_context *perf_event_ctx_lock(struct perf_event *event);
void perf_event_ctx_unlock(struct perf_event *event,
			   struct perf_event_context *ctx);
struct perf_event_context *unclone_ctx(struct perf_event_context *ctx);
struct perf_event_context *perf_lock_task_context(struct task_struct *task,
						  unsigned long *flags);
struct perf_event_context *perf_pin_task_context(struct task_struct *task);
void perf_unpin_context(struct perf_event_context *ctx);

void __perf_init_event_pmu_context(struct perf_event_pmu_context *epc,
				   struct pmu *pmu);
struct perf_event_pmu_context *
find_get_pmu_context(struct pmu *pmu, struct perf_event_context *ctx,
		     struct perf_event *event);
void get_pmu_ctx(struct perf_event_pmu_context *epc);
void put_pmu_ctx(struct perf_event_pmu_context *epc);

struct perf_event_context *find_get_context(struct task_struct *task,
					    struct perf_event *event);
int inherit_task_group(struct perf_event *event, struct task_struct *parent,
		       struct perf_event_context *parent_ctx,
		       struct task_struct *child, u64 clone_flags,
		       int *inherited_all);
int perf_event_init_context(struct task_struct *child, u64 clone_flags);
int perf_event_init_task(struct task_struct *child, u64 clone_flags);
void perf_event_exit_task_context(struct task_struct *task, bool exit);
void perf_event_exit_task(struct task_struct *task);
void perf_event_free_task(struct task_struct *task);
void perf_event_delayed_put(struct task_struct *task);

void rust_perf_context_free_ctx_rcu(struct rcu_head *head);
void rust_perf_context_free_epc_rcu(struct rcu_head *head);
void rust_perf_context_free_cpc_rcu(struct rcu_head *head);

void *rust_helper_perf_context_alloc_ctx(void);
void rust_helper_perf_context_free_ctx(struct perf_event_context *ctx);
void *rust_helper_perf_context_alloc_epc(void);
void rust_helper_perf_context_free_epc(struct perf_event_pmu_context *epc);
void rust_helper_perf_context_free_cpc(struct perf_cpu_pmu_context *cpc);
struct perf_event_context *
rust_helper_perf_context_ctx_from_rcu(struct rcu_head *head);
struct perf_event_pmu_context *
rust_helper_perf_context_epc_from_rcu(struct rcu_head *head);
struct perf_cpu_pmu_context *
rust_helper_perf_context_cpc_from_rcu(struct rcu_head *head);
struct task_struct *rust_helper_perf_context_task_tombstone(void);
struct task_struct *rust_helper_perf_context_current_task(void);
struct perf_cpu_context *rust_helper_perf_context_per_cpu_context(int cpu);
struct perf_event_pmu_context *
rust_helper_perf_context_pmu_cpu_context(struct pmu *pmu, int cpu);
struct perf_event_context *
rust_helper_perf_context_cpuctx_ctx(struct perf_cpu_context *cpuctx);
void *rust_helper_perf_context_error_ptr(int error);

void rust_helper_perf_context_task_get(struct task_struct *task);
void rust_helper_perf_context_task_put(struct task_struct *task);
void rust_helper_perf_context_task_clear_perf_recursion(
	struct task_struct *task);
void rust_helper_perf_context_task_set_ctx_null(struct task_struct *task);
void rust_helper_perf_context_task_init_perf_mutex(struct task_struct *task);
void rust_helper_perf_context_task_init_owner_list(struct task_struct *task);
void rust_helper_perf_context_task_set_ctx_data_null(struct task_struct *task);
bool rust_helper_perf_context_task_is_exiting(struct task_struct *task);
struct perf_event_context *
rust_helper_perf_context_task_ctx_deref(struct task_struct *task);
struct perf_event_context *
rust_helper_perf_context_task_ctx_read(struct task_struct *task);
void rust_helper_perf_context_task_ctx_assign_rcu(
	struct task_struct *task, struct perf_event_context *ctx);
void rust_helper_perf_context_task_ctx_store(struct task_struct *task,
					     struct perf_event_context *ctx);
void rust_helper_perf_context_task_perf_mutex_lock(struct task_struct *task);
void rust_helper_perf_context_task_perf_mutex_unlock(struct task_struct *task);
struct perf_event *
rust_helper_perf_context_task_owner_first(struct task_struct *task);
struct perf_event *
rust_helper_perf_context_task_owner_next(struct task_struct *task,
					 struct perf_event *event);

void rust_helper_perf_context_ref_set(struct perf_event_context *ctx,
				      int value);
void rust_helper_perf_context_ref_inc(struct perf_event_context *ctx);
bool rust_helper_perf_context_ref_dec_and_test(struct perf_event_context *ctx);
bool rust_helper_perf_context_ref_inc_not_zero(struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_lock_init(struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_mutex_init(struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_pmu_list_init(struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_pinned_groups_init(
	struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_flexible_groups_init(
	struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_event_list_init(
	struct perf_event_context *ctx);
struct task_struct *
rust_helper_perf_context_ctx_task(const struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_set_task(struct perf_event_context *ctx,
					   struct task_struct *task);
struct perf_event_context *
rust_helper_perf_context_ctx_parent(const struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_set_parent(struct perf_event_context *ctx,
					     struct perf_event_context *parent);
u64 rust_helper_perf_context_ctx_parent_gen(
	const struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_set_parent_gen(struct perf_event_context *ctx,
						 u64 generation);
u64 rust_helper_perf_context_ctx_generation(
	const struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_set_generation(struct perf_event_context *ctx,
						 u64 generation);
int rust_helper_perf_context_ctx_pin_count(const struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_set_pin_count(struct perf_event_context *ctx,
						int count);
void rust_helper_perf_context_ctx_set_rotate_disable(
	struct perf_event_context *ctx, int value);

void rust_helper_perf_context_mutex_lock(struct perf_event_context *ctx);
void rust_helper_perf_context_mutex_lock_nested(struct perf_event_context *ctx,
						int nesting);
void rust_helper_perf_context_mutex_unlock(struct perf_event_context *ctx);
void rust_helper_perf_context_spin_lock(struct perf_event_context *ctx);
void rust_helper_perf_context_spin_unlock(struct perf_event_context *ctx);
void rust_helper_perf_context_spin_lock_irq(struct perf_event_context *ctx);
void rust_helper_perf_context_spin_unlock_irq(struct perf_event_context *ctx);
unsigned long
rust_helper_perf_context_spin_lock_irqsave(struct perf_event_context *ctx);
void rust_helper_perf_context_spin_unlock_irqrestore(
	struct perf_event_context *ctx, unsigned long flags);
unsigned long rust_helper_perf_context_local_irq_save(void);
void rust_helper_perf_context_local_irq_restore(unsigned long flags);
void rust_helper_perf_context_rcu_read_lock(void);
void rust_helper_perf_context_rcu_read_unlock(void);
void rust_helper_perf_context_smp_mb_after_atomic(void);
void rust_helper_perf_context_wake_refcount(struct perf_event_context *ctx);
void rust_helper_perf_context_wait_refcount_one(struct perf_event_context *ctx);
void rust_helper_perf_context_ctx_call_rcu(struct perf_event_context *ctx);
void rust_helper_perf_context_epc_call_rcu_epc(
	struct perf_event_pmu_context *epc);
void rust_helper_perf_context_epc_call_rcu_cpc(
	struct perf_event_pmu_context *epc);

struct perf_event *
rust_helper_perf_context_ctx_group_first(struct perf_event_context *ctx,
					 bool pinned);
struct perf_event *
rust_helper_perf_context_group_next(struct perf_event *event);
struct perf_event *
rust_helper_perf_context_ctx_event_first(struct perf_event_context *ctx);
struct perf_event *
rust_helper_perf_context_ctx_event_next(struct perf_event_context *ctx,
					struct perf_event *event);
bool rust_helper_perf_context_event_inherit(struct perf_event *event);
bool rust_helper_perf_context_event_inherit_thread(struct perf_event *event);
bool rust_helper_perf_context_event_sigtrap(struct perf_event *event);
int rust_helper_perf_context_inherit_group(
	struct perf_event *parent_event, struct task_struct *parent,
	struct perf_event_context *parent_ctx, struct task_struct *child,
	struct perf_event_context *child_ctx);
void rust_helper_perf_context_task_ctx_sched_out(struct perf_event_context *ctx);
void rust_helper_perf_context_task_event(struct task_struct *task,
					 struct perf_event_context *ctx);
void rust_helper_perf_context_event_exit(struct perf_event *event,
					 struct perf_event_context *ctx,
					 struct task_struct *task);
void rust_helper_perf_context_detach_task_ctx_data(struct task_struct *task);
void rust_helper_perf_context_event_owner_del_init(struct perf_event *event);
void rust_helper_perf_context_event_owner_store_release_null(
	struct perf_event *event);
void rust_helper_perf_context_warn_once(bool condition);

int rust_helper_perf_context_event_cpu(const struct perf_event *event);
struct perf_event_context *
rust_helper_perf_context_event_ctx_read(const struct perf_event *event);
int rust_helper_perf_context_perf_allow_cpu(void);
unsigned int rust_helper_perf_context_pmu_type(const struct pmu *pmu);
void rust_helper_perf_context_pmu_ctx_set_pmu(
	struct perf_event_pmu_context *epc, struct pmu *pmu);
void rust_helper_perf_context_pmu_ctx_entry_init(
	struct perf_event_pmu_context *epc);
void rust_helper_perf_context_pmu_ctx_pinned_init(
	struct perf_event_pmu_context *epc);
void rust_helper_perf_context_pmu_ctx_flexible_init(
	struct perf_event_pmu_context *epc);
struct pmu *
rust_helper_perf_context_pmu_ctx_pmu(const struct perf_event_pmu_context *epc);
struct perf_event_context *
rust_helper_perf_context_pmu_ctx_ctx(const struct perf_event_pmu_context *epc);
void rust_helper_perf_context_pmu_ctx_set_ctx(
	struct perf_event_pmu_context *epc, struct perf_event_context *ctx);
bool rust_helper_perf_context_pmu_ctx_embedded(
	const struct perf_event_pmu_context *epc);
void rust_helper_perf_context_pmu_ctx_set_embedded(
	struct perf_event_pmu_context *epc, bool embedded);
void rust_helper_perf_context_pmu_ctx_ref_set(
	struct perf_event_pmu_context *epc, int value);
void rust_helper_perf_context_pmu_ctx_ref_inc(
	struct perf_event_pmu_context *epc);
bool rust_helper_perf_context_pmu_ctx_ref_inc_not_zero(
	struct perf_event_pmu_context *epc);
bool rust_helper_perf_context_pmu_ctx_dec_and_lock_irqsave(
	struct perf_event_pmu_context *epc, struct perf_event_context *ctx,
	unsigned long *flags);
bool rust_helper_perf_context_pmu_ctx_entry_empty(
	const struct perf_event_pmu_context *epc);
bool rust_helper_perf_context_pmu_ctx_pinned_empty(
	const struct perf_event_pmu_context *epc);
bool rust_helper_perf_context_pmu_ctx_flexible_empty(
	const struct perf_event_pmu_context *epc);
struct perf_event_pmu_context *
rust_helper_perf_context_ctx_pmu_first(struct perf_event_context *ctx);
struct perf_event_pmu_context *
rust_helper_perf_context_ctx_pmu_next(struct perf_event_context *ctx,
				      struct perf_event_pmu_context *epc);
void rust_helper_perf_context_ctx_pmu_add_tail(
	struct perf_event_context *ctx, struct perf_event_pmu_context *epc);
void rust_helper_perf_context_ctx_pmu_add_before(
	struct perf_event_pmu_context *position,
	struct perf_event_pmu_context *epc);
void rust_helper_perf_context_pmu_ctx_del_init(
	struct perf_event_pmu_context *epc);

#endif /* CONFIG_RUST_PERF_CONTEXT_STATE */

#ifdef CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST

#define PERF_CONTEXT_STATE_TEST_TASK_SENTINEL_REFS 2

#define PERF_CONTEXT_STATE_TEST_CONTEXT_ALLOC_FAIL 0
#define PERF_CONTEXT_STATE_TEST_CPU_PERMISSION_FAIL 1
#define PERF_CONTEXT_STATE_TEST_TASK_EXITING_FAIL 2
#define PERF_CONTEXT_STATE_TEST_EXISTING_CONTEXT_RETRY 3
#define PERF_CONTEXT_STATE_TEST_PMU_ALLOC_FAIL 4
#define PERF_CONTEXT_STATE_TEST_PMU_INSERT_FAIL 5
#define PERF_CONTEXT_STATE_TEST_CHILD_CONTEXT_ALLOC_FAIL 6
#define PERF_CONTEXT_STATE_TEST_INHERIT_PINNED_FAIL 7
#define PERF_CONTEXT_STATE_TEST_INHERIT_FLEXIBLE_FAIL 8
#define PERF_CONTEXT_STATE_TEST_CLONE_PUBLISH_FAIL 9
#define PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_REF_RETRY 10
#define PERF_CONTEXT_STATE_TEST_CONTEXT_LOCK_VALIDATE_RETRY 11
#define PERF_CONTEXT_STATE_TEST_TASK_LOCK_VALIDATE_RETRY 12
#define PERF_CONTEXT_STATE_TEST_TASK_LOCK_REF_RETRY 13
#define PERF_CONTEXT_STATE_TEST_STAGE_COUNT 14

#define RUST_PERF_CONTEXT_STATE_TEST_INIT_CONTEXT_STAGE 0
#define RUST_PERF_CONTEXT_STATE_TEST_ALLOC_CONTEXT_STAGE 1
#define RUST_PERF_CONTEXT_STATE_TEST_DELAYED_PUT_STAGE 22

void rust_perf_context_state_test_reset(void);
unsigned int rust_perf_context_state_test_count(unsigned int stage);
unsigned int rust_perf_context_state_test_failure_count(void);
void rust_perf_context_state_test_fail_next(unsigned int stage);

struct task_struct *perf_context_state_test_task_create(void);
void perf_context_state_test_task_destroy(struct task_struct *task);
struct perf_event_context *
perf_context_state_test_context_alloc(struct task_struct *task);
void perf_context_state_test_context_free(struct perf_event_context *ctx);
void perf_context_state_test_context_init(struct perf_event_context *ctx);
void perf_context_state_test_get_context(struct perf_event_context *ctx);
void perf_context_state_test_attach_task_context(
	struct task_struct *task, struct perf_event_context *ctx);
void perf_context_state_test_attach_parent_context(
	struct perf_event_context *child, struct perf_event_context *parent,
	u64 generation);
struct task_struct *perf_context_state_test_task_tombstone(void);
unsigned int
perf_context_state_test_refcount(const struct perf_event_context *ctx);
unsigned int
perf_context_state_test_pin_count(const struct perf_event_context *ctx);
int perf_context_state_test_rotate_disable(const struct perf_event_context *ctx);
void perf_context_state_test_set_rotate_disable(struct perf_event_context *ctx,
						int value);
struct perf_event_context *
perf_context_state_test_context_parent(const struct perf_event_context *ctx);
u64 perf_context_state_test_generation(const struct perf_event_context *ctx);
struct task_struct *
perf_context_state_test_context_task(const struct perf_event_context *ctx);
unsigned int
perf_context_state_test_task_refcount(const struct task_struct *task);
bool perf_context_state_test_task_ctx_is_null(const struct task_struct *task);
bool perf_context_state_test_context_lists_initialized(
	const struct perf_event_context *ctx);

struct perf_event_context *
perf_context_state_test_ctx_lock_nested(struct perf_event *event, int nesting);
void perf_context_state_test_ctx_unlock(struct perf_event *event,
					struct perf_event_context *ctx);
struct perf_event_context *
perf_context_state_test_pin_task_context(struct task_struct *task);
void perf_context_state_test_unpin_context(struct perf_event_context *ctx);
struct perf_event_context *
perf_context_state_test_unclone_context(struct perf_event_context *ctx);
struct perf_event_context *
perf_context_state_test_find_get_context(struct task_struct *task,
					 struct perf_event *event);
int perf_context_state_test_find_get_context_cpu(
	struct perf_event *event, struct perf_event_context **ctx);
void perf_context_state_test_put_context(struct perf_event_context *ctx);

struct perf_event_pmu_context *
perf_context_state_test_find_get_pmu_context(struct pmu *pmu,
					     struct perf_event_context *ctx,
					     struct perf_event *event);
struct perf_event_pmu_context *
perf_context_state_test_find_get_pmu_context_cpu(struct pmu *pmu,
						 struct perf_event_context *ctx,
						 struct perf_event *event);
void perf_context_state_test_put_pmu_context(struct perf_event_pmu_context *epc);
u64 perf_context_state_test_pmu_ctx_refcount(
	const struct perf_event_pmu_context *epc);
bool perf_context_state_test_pmu_ctx_has_context(
	const struct perf_event_pmu_context *epc);
bool perf_context_state_test_pmu_ctx_in_list(
	const struct perf_event_pmu_context *epc);
bool perf_context_state_test_pmu_ctx_embedded(
	const struct perf_event_pmu_context *epc);

void perf_context_state_test_set_event_context(struct perf_event *event,
					       struct perf_event_context *ctx);
void perf_context_state_test_set_event_cpu(struct perf_event *event, int cpu);
int perf_context_state_test_init_context(struct task_struct *parent,
					 struct task_struct *child,
					 u64 clone_flags);
int perf_context_state_test_init_task(struct task_struct *child,
				      u64 clone_flags);
int perf_context_state_test_inherit_task_group(
	struct perf_event *event, struct task_struct *parent,
	struct perf_event_context *parent_ctx, struct task_struct *child,
	u64 clone_flags, int *inherited_all);
void perf_context_state_test_exit_task_context(struct task_struct *task);
void perf_context_state_test_free_task(struct task_struct *task);
void perf_context_state_test_delayed_put(struct task_struct *task);
int perf_context_state_test_run_exit_task(void *data);
int perf_context_state_test_wait_exit_task(void *data);
void perf_context_state_test_rcu_barrier(void);
void perf_context_state_test_warn_task_not_current(struct task_struct *task);

struct perf_event *
perf_context_state_test_event_alloc(struct perf_event_context *ctx, int cpu);
void perf_context_state_test_event_free(struct perf_event *event);
struct task_struct *perf_context_state_test_current_task(void);

unsigned int perf_context_state_test_stage_count(void);

#endif /* CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST */

#endif /* _LINUX_PERF_CONTEXT_STATE_RUST_H */
