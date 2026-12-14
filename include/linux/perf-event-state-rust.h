/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PERF_EVENT_STATE_RUST_H
#define _LINUX_PERF_EVENT_STATE_RUST_H

#include <linux/perf_event.h>

#ifdef CONFIG_RUST_PERF_EVENT_STATE

typedef void (*rust_perf_event_state_cpu_fn)(struct perf_event *event,
					     struct perf_cpu_context *cpuctx,
					     struct perf_event_context *ctx,
					     void *data);

void rust_perf_event_state_set_state(struct perf_event *event, int state);
int rust_perf_event_state_event_sched_in(struct perf_event *event,
					 struct perf_event_context *ctx);
void rust_perf_event_state_event_sched_out(struct perf_event *event,
					   struct perf_event_context *ctx);
int rust_perf_event_state_group_sched_in(struct perf_event *group_event,
					 struct perf_event_context *ctx);
void rust_perf_event_state_group_sched_out(struct perf_event *group_event,
					   struct perf_event_context *ctx);
void rust_perf_event_state_disable_event(struct perf_event *event,
					 struct perf_event_context *ctx,
					 int state);
void rust_perf_event_state_disable_local(struct perf_event *event);
void rust_perf_event_state_disable_cpu(struct perf_event *event,
				       struct perf_cpu_context *cpuctx,
				       struct perf_event_context *ctx,
				       void *data);
void rust_perf_event_state_enable_local(struct perf_event *event);
void rust_perf_event_state_enable_cpu(struct perf_event *event,
				      struct perf_cpu_context *cpuctx,
				      struct perf_event_context *ctx,
				      void *data);
int rust_perf_event_state_refresh_local(struct perf_event *event, int refresh);
u64 rust_perf_event_state_read_value_locked(struct perf_event *event,
					    u64 *enabled, u64 *running);

struct perf_event_context *
rust_helper_perf_event_state_ctx_lock(struct perf_event *event);
void rust_helper_perf_event_state_ctx_unlock(struct perf_event *event,
					     struct perf_event_context *ctx);
void rust_helper_perf_event_state_ctx_spin_lock(struct perf_event *event);
void rust_helper_perf_event_state_ctx_spin_unlock(struct perf_event *event);
void rust_helper_perf_event_state_function_call(struct perf_event *event,
						rust_perf_event_state_cpu_fn fn,
						void *data);

int rust_helper_perf_event_state_read(struct perf_event *event);
void rust_helper_perf_event_state_write(struct perf_event *event, int state);
bool rust_helper_perf_event_state_ctx_matches(struct perf_event *event,
					      struct perf_event_context *ctx);
void rust_helper_perf_event_state_warn_ctx_mismatch(
	struct perf_event *event, struct perf_event_context *ctx);
void rust_helper_perf_event_state_update_time(struct perf_event *event);
void rust_helper_perf_event_state_update_context_time(
	struct perf_event_context *ctx, struct perf_event *event);
void rust_helper_perf_event_state_freeze_context_time(
	struct perf_cpu_context *cpuctx, struct perf_event_context *ctx);

struct perf_event *
rust_helper_perf_event_state_first_sibling(struct perf_event *event);
struct perf_event *
rust_helper_perf_event_state_next_sibling(struct perf_event *sibling);
bool rust_helper_perf_event_state_is_group_leader(struct perf_event *event);
int rust_helper_perf_event_state_event_caps(struct perf_event *event);
int rust_helper_perf_event_state_group_leader_state(struct perf_event *event);
struct pmu *rust_helper_perf_event_state_event_pmu(struct perf_event *event);
struct pmu *rust_helper_perf_event_state_pmu_ctx_pmu(struct perf_event *event);
bool rust_helper_perf_event_state_is_software(struct perf_event *event);
bool rust_helper_perf_event_state_is_freq_mode(struct perf_event *event);
bool rust_helper_perf_event_state_has_exclusive_attr(struct perf_event *event);

void rust_helper_perf_event_state_active_remove(struct perf_event *event);
void rust_helper_perf_event_state_set_oncpu(struct perf_event *event, int cpu);
int rust_helper_perf_event_state_this_cpu(void);
void rust_helper_perf_event_state_memory_barrier(void);
bool rust_helper_perf_event_state_pending_disable(struct perf_event *event);
void rust_helper_perf_event_state_clear_pending_disable(
	struct perf_event *event);
void rust_helper_perf_event_state_cgroup_enable(struct perf_event *event,
						struct perf_event_context *ctx);
void rust_helper_perf_event_state_cgroup_disable(
	struct perf_event *event, struct perf_event_context *ctx);
void rust_helper_perf_event_state_active_inc(struct perf_event *event);
void rust_helper_perf_event_state_active_dec(struct perf_event *event);
int rust_helper_perf_event_state_active_count(struct perf_event *event);
void rust_helper_perf_event_state_exclusive_set(struct perf_event *event);
void rust_helper_perf_event_state_exclusive_clear(struct perf_event *event);
void rust_helper_perf_event_state_freq_adjust(struct perf_event *event,
					      int delta);

void rust_helper_perf_event_state_pmu_del(struct perf_event *event);
int rust_helper_perf_event_state_pmu_add(struct perf_event *event);
void rust_helper_perf_event_state_pmu_start_txn(struct pmu *pmu);
int rust_helper_perf_event_state_pmu_commit_txn(struct pmu *pmu);
void rust_helper_perf_event_state_pmu_cancel_txn(struct pmu *pmu);
bool rust_helper_perf_event_state_is_throttled(struct perf_event *event);
void rust_helper_perf_event_state_unthrottle(struct perf_event *event);
void rust_helper_perf_event_state_log_itrace_start(struct perf_event *event);
void rust_helper_perf_event_state_assert_pmu_disabled(struct pmu *pmu);

bool rust_helper_perf_event_state_ctx_is_active(struct perf_event_context *ctx);
struct perf_event_context *
rust_helper_perf_event_state_cpuctx_task_ctx(struct perf_cpu_context *cpuctx);
void rust_helper_perf_event_state_warn_task_ctx_mismatch(
	struct perf_cpu_context *cpuctx, struct perf_event_context *ctx);
bool rust_helper_perf_event_state_event_filter_match(struct perf_event *event);
unsigned int rust_helper_perf_event_state_event_type(struct perf_event *event);
void rust_helper_perf_event_state_ctx_resched(
	struct perf_cpu_context *cpuctx, struct perf_event_context *task_ctx,
	struct pmu *pmu, unsigned int event_type);

bool rust_helper_perf_event_state_has_inherit(struct perf_event *event);
bool rust_helper_perf_event_state_is_sampling(struct perf_event *event);
void rust_helper_perf_event_state_event_limit_add(struct perf_event *event,
						  int refresh);
void rust_helper_perf_event_state_warn_pause_inherit(struct perf_event *event);
u64 rust_helper_perf_event_state_count(struct perf_event *event);
void rust_helper_perf_event_state_count_clear(struct perf_event *event);
u64 rust_helper_perf_event_state_count_with_children(struct perf_event *event);
void rust_helper_perf_event_state_child_mutex_lock(struct perf_event *event);
void rust_helper_perf_event_state_child_mutex_unlock(struct perf_event *event);
int rust_helper_perf_event_state_read_event(struct perf_event *event);
struct perf_event *
rust_helper_perf_event_state_first_child(struct perf_event *event);
struct perf_event *
rust_helper_perf_event_state_next_child(struct perf_event *child);
u64 rust_helper_perf_event_state_total_time_enabled(struct perf_event *event);
u64 rust_helper_perf_event_state_total_time_running(struct perf_event *event);
u64 rust_helper_perf_event_state_child_total_time_enabled(
	struct perf_event *event);
u64 rust_helper_perf_event_state_child_total_time_running(
	struct perf_event *event);

bool rust_helper_perf_event_state_has_addr_filter(struct perf_event *event);
struct perf_addr_filters_head *
rust_helper_perf_event_state_addr_filters_head(struct perf_event *event);
void rust_helper_perf_event_state_addr_filters_lock(
	struct perf_addr_filters_head *head);
void rust_helper_perf_event_state_addr_filters_unlock(
	struct perf_addr_filters_head *head);
unsigned long
rust_helper_perf_event_state_addr_filters_gen(struct perf_event *event);
unsigned long
rust_helper_perf_event_state_hw_addr_filters_gen(struct perf_event *event);
void rust_helper_perf_event_state_set_hw_addr_filters_gen(
	struct perf_event *event, unsigned long generation);
void rust_helper_perf_event_state_pmu_addr_filters_sync(
	struct perf_event *event);

#endif /* CONFIG_RUST_PERF_EVENT_STATE */

#ifdef CONFIG_PERF_EVENT_STATE_KUNIT_TEST

#define RUST_PERF_EVENT_STATE_TEST_DISABLE_ENTRY 1
#define RUST_PERF_EVENT_STATE_TEST_ENABLE_ENTRY 2
#define RUST_PERF_EVENT_STATE_TEST_REFRESH_ENTRY 3
#define RUST_PERF_EVENT_STATE_TEST_PAUSE_ENTRY 4
#define RUST_PERF_EVENT_STATE_TEST_READ_ENTRY 5
#define RUST_PERF_EVENT_STATE_TEST_FILTERS_ENTRY 6
#define RUST_PERF_EVENT_STATE_TEST_DISABLE_TRANSITION 7
#define RUST_PERF_EVENT_STATE_TEST_ENABLE_TRANSITION 8
#define RUST_PERF_EVENT_STATE_TEST_SCHEDULE_IN 9
#define RUST_PERF_EVENT_STATE_TEST_SCHEDULE_OUT 10
#define RUST_PERF_EVENT_STATE_TEST_STAGE_COUNT 10

void rust_perf_event_state_test_reset(void);
unsigned int rust_perf_event_state_test_count(unsigned int stage);
void rust_perf_event_state_test_group_sibling(struct perf_event *leader,
					      struct perf_event *sibling);

#endif /* CONFIG_PERF_EVENT_STATE_KUNIT_TEST */

#endif /* _LINUX_PERF_EVENT_STATE_RUST_H */
