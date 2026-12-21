/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_KTHREAD_LIFECYCLE_STATE_RUST_H
#define _LINUX_KTHREAD_LIFECYCLE_STATE_RUST_H

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/types.h>

struct cgroup_subsys_state;
struct cpumask;
struct task_struct;

struct kthread_create_info {
	/* Information passed to kthread() from kthreadd. */
	char *full_name;
	int (*threadfn)(void *data);
	void *data;
	int node;

	/* Result passed back to kthread_create() from kthreadd. */
	struct task_struct *result;
	struct completion *done;

	struct list_head list;
};

struct kthread {
	unsigned long flags;
	unsigned int cpu;
	unsigned int node;
	int started;
	int result;
	int (*threadfn)(void *data);
	void *data;
	struct completion parked;
	struct completion exited;
#ifdef CONFIG_BLK_CGROUP
	struct cgroup_subsys_state *blkcg_css;
#endif
	/* To store the full name if task comm is truncated. */
	char *full_name;
	struct task_struct *task;
	struct list_head affinity_node;
	struct cpumask *preferred_affinity;
};

enum kthread_bits {
	KTHREAD_IS_PER_CPU = 0,
	KTHREAD_SHOULD_STOP,
	KTHREAD_SHOULD_PARK,
};

/*
 * Internal direct-entry protocol. The public variadic
 * kthread_create_on_node() retains name formatting and passes ownership of the
 * formatted name to this prepared creation entry.
 */
struct task_struct *__kthread_create_on_node(int (*threadfn)(void *data),
					     void *data, int node,
					     char *full_name);
void create_kthread(struct kthread_create_info *create);
int kthread(void *create);

#ifdef CONFIG_RUST_KTHREAD_LIFECYCLE_STATE

#define RUST_KTHREAD_FLAG_IS_PER_CPU 0U
#define RUST_KTHREAD_FLAG_SHOULD_STOP 1U
#define RUST_KTHREAD_FLAG_SHOULD_PARK 2U

/*
 * Retained lifecycle layouts, atomic flag operations, allocation, request
 * publication, task primitives, affinity state, freezer query, and
 * diagnostics. No helper selects admission, rollback, park, stop, wakeup, or
 * completion order, or forwards a selected production entry to C.
 */
struct kthread *rust_helper_kthread_to(struct task_struct *task);
struct kthread *rust_helper_kthread_from_task(struct task_struct *task);
struct kthread *rust_helper_kthread_alloc(void);
struct kthread_create_info *rust_helper_kthread_create_info_alloc(void);
char *rust_helper_kthread_format_cpu_name(const char *format, unsigned int cpu);
void rust_helper_kthread_init_affinity_node(struct kthread *kthread);
void rust_helper_kthread_enqueue_create(struct kthread_create_info *create);
void rust_helper_kthread_wake_creator(void);
void *rust_helper_kthread_xchg_done(struct kthread_create_info *create,
				    void *done);
void rust_helper_kthread_set_pref_node(struct kthread_create_info *create);
int rust_helper_kthread_spawn(struct kthread_create_info *create);

int rust_helper_kthread_fork_node(struct task_struct *task);
struct completion *
rust_helper_kthread_parked_completion(struct kthread *kthread);
struct completion *
rust_helper_kthread_exited_completion(struct kthread *kthread);
void rust_helper_kthread_set_vfork_done(struct task_struct *task,
					struct kthread *kthread);
void rust_helper_kthread_publish_worker_private(struct task_struct *task,
						struct kthread *kthread);
void rust_helper_kthread_clear_worker_private(struct task_struct *task);
bool rust_helper_kthread_affinity_is_free(struct task_struct *task);
unsigned int rust_helper_kthread_cpu(struct kthread *kthread);
void rust_helper_kthread_free_preferred_affinity(struct kthread *kthread);

bool rust_helper_kthread_test_flag(struct kthread *kthread, unsigned int bit);
void rust_helper_kthread_set_flag(struct kthread *kthread, unsigned int bit);
void rust_helper_kthread_clear_flag(struct kthread *kthread, unsigned int bit);

bool rust_helper_kthread_warn_existing(struct task_struct *task);
bool rust_helper_kthread_warn_exiting(struct task_struct *task);
bool rust_helper_kthread_warn_parked(struct kthread *kthread);
bool rust_helper_kthread_warn_not_bound(struct task_struct *task);
bool rust_helper_kthread_warn_blkcg(struct kthread *kthread);

void rust_helper_kthread_affine_node(void);
void rust_helper_kthread_set_default_scheduler(void);
void rust_helper_kthread_cgroup_ready(void);
void rust_helper_kthread_set_current_state(long state);
void rust_helper_kthread_set_special_state(long state);
void rust_helper_kthread_schedule_preempt_disabled(void);
void rust_helper_kthread_preempt_disable(void);
void rust_helper_kthread_preempt_enable(void);
int rust_helper_kthread_wake_process(struct task_struct *task);
int rust_helper_kthread_wake_parked(struct task_struct *task);
bool rust_helper_kthread_wait_and_warn_parked(struct task_struct *task);
void rust_helper_kthread_set_notify_signal(struct task_struct *task);
void rust_helper_kthread_get_task_struct(struct task_struct *task);
void rust_helper_kthread_put_task_struct(struct task_struct *task);
void rust_helper_kthread_trace_stop(struct task_struct *task);
void rust_helper_kthread_trace_stop_ret(int result);

void rust_helper_kthread_affinity_lock(void);
void rust_helper_kthread_affinity_unlock(void);
bool rust_helper_kthread_affinity_empty(struct kthread *kthread);
void rust_helper_kthread_affinity_unlink(struct kthread *kthread);
void rust_helper_kthread_bind_cpu(struct task_struct *task, unsigned int cpu);
void rust_helper_kthread_bind_parked(struct task_struct *task,
				     unsigned int cpu);
int rust_helper_kthread_cpu_to_node(unsigned int cpu);
void rust_helper_kthread_set_cpu(struct task_struct *task, unsigned int cpu);
void rust_helper_kthread_might_sleep(void);
bool rust_helper_kthread_freezing(struct task_struct *task);
bool rust_helper_kthread_refrigerator(void);

#endif /* CONFIG_RUST_KTHREAD_LIFECYCLE_STATE */

#ifdef CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST

#define RUST_KTHREAD_TEST_STAGE_ENTRY 0U
#define RUST_KTHREAD_TEST_STAGE_PROGRESS 1U
#define RUST_KTHREAD_TEST_STAGE_ROLLBACK 2U
#define RUST_KTHREAD_TEST_STAGE_COMPLETE 3U
#define RUST_KTHREAD_TEST_STAGE_COUNT 4U

#define RUST_KTHREAD_TEST_ENTRY_CREATE_NODE 1U
#define RUST_KTHREAD_TEST_ENTRY_CREATE_KTHREAD 2U
#define RUST_KTHREAD_TEST_ENTRY_KTHREAD 3U
#define RUST_KTHREAD_TEST_ENTRY_SET_STRUCT 4U
#define RUST_KTHREAD_TEST_ENTRY_FREE_STRUCT 5U
#define RUST_KTHREAD_TEST_ENTRY_CREATE_CPU 6U
#define RUST_KTHREAD_TEST_ENTRY_SET_PER_CPU 7U
#define RUST_KTHREAD_TEST_ENTRY_IS_PER_CPU 8U
#define RUST_KTHREAD_TEST_ENTRY_PARK 9U
#define RUST_KTHREAD_TEST_ENTRY_UNPARK 10U
#define RUST_KTHREAD_TEST_ENTRY_STOP 11U
#define RUST_KTHREAD_TEST_ENTRY_STOP_PUT 12U
#define RUST_KTHREAD_TEST_ENTRY_PARKME 13U
#define RUST_KTHREAD_TEST_ENTRY_SHOULD_STOP 14U
#define RUST_KTHREAD_TEST_ENTRY_SHOULD_PARK 15U
#define RUST_KTHREAD_TEST_ENTRY_SHOULD_STOP_OR_PARK 16U
#define RUST_KTHREAD_TEST_ENTRY_FREEZABLE_SHOULD_STOP 17U
#define RUST_KTHREAD_TEST_ENTRY_DO_EXIT 18U
#define RUST_KTHREAD_TEST_ENTRY_COUNT 18U

#define RUST_KTHREAD_TEST_CREATE_INTERRUPTED 1U
#define RUST_KTHREAD_TEST_CREATE_WAIT 2U
#define RUST_KTHREAD_TEST_CREATE_RESULT 3U

#define RUST_KTHREAD_TEST_PARK_NOOP 0U
#define RUST_KTHREAD_TEST_PARK_SELF 1U
#define RUST_KTHREAD_TEST_PARK_REMOTE 2U

#define RUST_KTHREAD_TEST_UNPARK_SKIP 0U
#define RUST_KTHREAD_TEST_UNPARK_CLEAR 1U
#define RUST_KTHREAD_TEST_UNPARK_BIND 2U

#define RUST_KTHREAD_TEST_STOP_SKIP_UNPARK 0U
#define RUST_KTHREAD_TEST_STOP_UNPARK 1U

#define RUST_KTHREAD_TEST_CPU_REJECT 0U
#define RUST_KTHREAD_TEST_CPU_CLEAR 1U
#define RUST_KTHREAD_TEST_CPU_SET 2U

#define RUST_KTHREAD_TEST_EXIT_SKIP 0U
#define RUST_KTHREAD_TEST_EXIT_UNLINK 1U
#define RUST_KTHREAD_TEST_EXIT_FREE 2U

#ifdef CONFIG_RUST_KTHREAD_LIFECYCLE_STATE

void rust_kthread_test_reset(void);
void rust_kthread_test_scope(bool isolated);
void rust_kthread_test_capture(bool active);
void rust_kthread_test_fail_next(u32 entry, u32 stage);
u32 rust_kthread_test_failure_count(void);
u32 rust_kthread_test_count(u32 entry, u32 stage);
bool rust_kthread_test_state_clear(void);
void rust_kthread_test_exercise(u32 entry);
void rust_kthread_test_observe_all(void);
u32 rust_kthread_test_create_plan(bool interrupted, bool done_owned);
u32 rust_kthread_test_park_plan(bool exiting, bool parked, bool self);
u32 rust_kthread_test_unpark_plan(bool parked, bool per_cpu);
u32 rust_kthread_test_stop_plan(bool parked);
u32 rust_kthread_test_cpu_plan(bool kthread, bool bound, int cpu);
u32 rust_kthread_test_exit_plan(bool linked, bool preferred);

#endif /* CONFIG_RUST_KTHREAD_LIFECYCLE_STATE */

#endif /* CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST */

#endif /* _LINUX_KTHREAD_LIFECYCLE_STATE_RUST_H */
