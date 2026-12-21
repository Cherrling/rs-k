/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CPU_HOTPLUG_STATE_RUST_H
#define _LINUX_CPU_HOTPLUG_STATE_RUST_H

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpuhotplug.h>
#include <linux/list.h>
#include <linux/types.h>

struct task_struct;

struct cpuhp_cpu_state {
	enum cpuhp_state state;
	enum cpuhp_state target;
	enum cpuhp_state fail;
#ifdef CONFIG_SMP
	struct task_struct *thread;
	bool should_run;
	bool rollback;
	bool single;
	bool bringup;
	struct hlist_node *node;
	struct hlist_node *last;
	enum cpuhp_state cb_state;
	int result;
	atomic_t ap_sync_state;
	struct completion done_up;
	struct completion done_down;
#endif
};

#define RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE 1
#define RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_CALLBACK 2
#define RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_AP_CALLBACK 3
#define RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP 4
#define RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP_WORK 5
#define RUST_CPU_HOTPLUG_TEST_ENTRY_THREAD_FUN 6
#define RUST_CPU_HOTPLUG_TEST_ENTRY_UP_CALLBACKS 7
#define RUST_CPU_HOTPLUG_TEST_ENTRY_DOWN_CALLBACKS 8
#define RUST_CPU_HOTPLUG_TEST_ENTRY_ISSUE_CALL 9
#define RUST_CPU_HOTPLUG_TEST_ENTRY_ROLLBACK_INSTALL 10
#define RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_UP 11
#define RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_DOWN 12
#define RUST_CPU_HOTPLUG_TEST_ENTRY_TAKE_CPU_DOWN 13
#define RUST_CPU_HOTPLUG_TEST_ENTRY_TAKEDOWN_CPU 14
#define RUST_CPU_HOTPLUG_TEST_ENTRY_REPORT_IDLE_DEAD 15
#define RUST_CPU_HOTPLUG_TEST_ENTRY_NOTIFY_CPU_STARTING 16
#define RUST_CPU_HOTPLUG_TEST_ENTRY_ONLINE_IDLE 17
#define RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_RANGE 18
#define RUST_CPU_HOTPLUG_TEST_ENTRY_COUNT 18

#define RUST_CPU_HOTPLUG_TEST_STAGE_ENTRY 0
#define RUST_CPU_HOTPLUG_TEST_STAGE_PROGRESS 1
#define RUST_CPU_HOTPLUG_TEST_STAGE_ROLLBACK 2
#define RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE 3

#ifdef CONFIG_RUST_CPU_HOTPLUG_STATE

bool cpuhp_next_state(bool bringup, enum cpuhp_state *state_to_run,
		      struct cpuhp_cpu_state *st, enum cpuhp_state target);
int cpuhp_invoke_callback(unsigned int cpu, enum cpuhp_state state,
			  bool bringup, struct hlist_node *node,
			  struct hlist_node **lastp);
int cpuhp_invoke_ap_callback(int cpu, enum cpuhp_state state, bool bringup,
			     struct hlist_node *node);
int cpuhp_kick_ap(int cpu, struct cpuhp_cpu_state *st, enum cpuhp_state target);
int cpuhp_kick_ap_work(unsigned int cpu);
void cpuhp_thread_fun(unsigned int cpu);
int cpuhp_up_callbacks(unsigned int cpu, struct cpuhp_cpu_state *st,
		       enum cpuhp_state target);
int cpuhp_down_callbacks(unsigned int cpu, struct cpuhp_cpu_state *st,
			 enum cpuhp_state target);
int cpuhp_issue_call(int cpu, enum cpuhp_state state, bool bringup,
		     struct hlist_node *node);
void cpuhp_rollback_install(int failedcpu, enum cpuhp_state state,
			    struct hlist_node *node);
int _cpu_up(unsigned int cpu, int tasks_frozen, enum cpuhp_state target);
int _cpu_down(unsigned int cpu, int tasks_frozen, enum cpuhp_state target);
int take_cpu_down(void *param);
int takedown_cpu(unsigned int cpu);
void cpuhp_report_idle_dead(void);
void notify_cpu_starting(unsigned int cpu);
void cpuhp_online_idle(enum cpuhp_state state);
int __cpuhp_invoke_callback_range(bool bringup, unsigned int cpu,
				  struct cpuhp_cpu_state *st,
				  enum cpuhp_state target, bool nofail);

struct cpuhp_cpu_state *
rust_helper_cpu_hotplug_state_per_cpu_state(unsigned int cpu);
struct cpuhp_cpu_state *rust_helper_cpu_hotplug_state_this_cpu_state(void);
int (*rust_helper_cpu_hotplug_state_step_startup_single(
	enum cpuhp_state state))(unsigned int cpu);
int (*rust_helper_cpu_hotplug_state_step_teardown_single(
	enum cpuhp_state state))(unsigned int cpu);
int (*rust_helper_cpu_hotplug_state_step_startup_multi(enum cpuhp_state state))(
	unsigned int cpu, struct hlist_node *node);
int (*rust_helper_cpu_hotplug_state_step_teardown_multi(
	enum cpuhp_state state))(unsigned int cpu, struct hlist_node *node);
bool rust_helper_cpu_hotplug_state_step_multi_instance(enum cpuhp_state state);
struct hlist_node *
rust_helper_cpu_hotplug_state_step_first_node(enum cpuhp_state state);
void rust_helper_cpu_hotplug_state_cpuhp_lock_acquire(bool bringup);
void rust_helper_cpu_hotplug_state_cpuhp_lock_release(bool bringup);
void rust_helper_cpu_hotplug_state_lockdep_cpus_acquire(void);
void rust_helper_cpu_hotplug_state_lockdep_cpus_release(void);
void rust_helper_cpu_hotplug_state_wait_ap_thread(struct cpuhp_cpu_state *st,
						  bool bringup);
void rust_helper_cpu_hotplug_state_complete_ap_thread(
	struct cpuhp_cpu_state *st, bool bringup);
void rust_helper_cpu_hotplug_state_trace_enter(
	unsigned int cpu, int target, int state,
	int (*callback)(unsigned int cpu));
void rust_helper_cpu_hotplug_state_trace_multi_enter(
	unsigned int cpu, int target, int state,
	int (*callback)(unsigned int cpu, struct hlist_node *node),
	struct hlist_node *node);
void rust_helper_cpu_hotplug_state_trace_exit(unsigned int cpu, int state,
					      int step, int ret);
void rust_helper_cpu_hotplug_state_bp_sync_dead(unsigned int cpu);
void rust_helper_cpu_hotplug_state_complete_idle_dead(
	struct cpuhp_cpu_state *st);
void rust_helper_cpu_hotplug_state_ap_update_sync_online(void);
int rust_helper_cpu_hotplug_state_stop_machine_take_cpu_down(unsigned int cpu);
void rust_helper_cpu_hotplug_state_report_debug(unsigned int cpu, bool bringup,
						int ret, int state);
void rust_helper_cpu_hotplug_state_report_nofail(unsigned int cpu, bool bringup,
						 int state, int err);
void rust_helper_cpu_hotplug_state_report_dead_callback(unsigned int cpu);

bool rust_helper_cpu_hotplug_state_warn_once(bool condition);
void rust_helper_cpu_hotplug_state_warn(bool condition);
void rust_helper_cpu_hotplug_state_bug(bool condition);
void rust_helper_cpu_hotplug_state_smp_mb(void);
int rust_helper_cpu_hotplug_state_wake_process(struct task_struct *task);
bool rust_helper_cpu_hotplug_state_cpu_online(unsigned int cpu);
bool rust_helper_cpu_hotplug_state_cpu_present(unsigned int cpu);
bool rust_helper_cpu_hotplug_state_cpu_dying(unsigned int cpu);
void rust_helper_cpu_hotplug_state_set_cpu_dying(unsigned int cpu, bool dying);
unsigned int rust_helper_cpu_hotplug_state_num_online_cpus(void);
bool rust_helper_cpu_hotplug_state_housekeeping_online(void);
void rust_helper_cpu_hotplug_state_cpus_write_lock(void);
void rust_helper_cpu_hotplug_state_cpus_write_unlock(void);
void rust_helper_cpu_hotplug_state_arch_smt_update(void);
void rust_helper_cpu_hotplug_state_set_tasks_frozen(int frozen);
int rust_helper_cpu_hotplug_state_prepare_idle(unsigned int cpu);
unsigned int rust_helper_cpu_hotplug_state_current_cpu(void);
int rust_helper_cpu_hotplug_state_cpu_disable(void);
void rust_helper_cpu_hotplug_state_stop_machine_park(unsigned int cpu);
void rust_helper_cpu_hotplug_state_kthread_park(struct task_struct *task);
void rust_helper_cpu_hotplug_state_kthread_unpark(struct task_struct *task);
void rust_helper_cpu_hotplug_state_irq_lock_sparse(void);
void rust_helper_cpu_hotplug_state_irq_unlock_sparse(void);
void rust_helper_cpu_hotplug_state_broadcast_tick_pull(unsigned int cpu);
void rust_helper_cpu_hotplug_state_cpu_die(unsigned int cpu);
void rust_helper_cpu_hotplug_state_lockdep_cleanup_dead_cpu(unsigned int cpu);
void rust_helper_cpu_hotplug_state_rcutree_migrate_callbacks(unsigned int cpu);
void rust_helper_cpu_hotplug_state_tick_assert_timekeeping_handover(void);
void rust_helper_cpu_hotplug_state_rcutree_report_cpu_dead(void);
void rust_helper_cpu_hotplug_state_rcutree_report_cpu_starting(unsigned int cpu);
void rust_helper_cpu_hotplug_state_set_booted_once(unsigned int cpu);
void rust_helper_cpu_hotplug_state_stop_machine_unpark(unsigned int cpu);
unsigned int rust_helper_cpu_hotplug_state_first_present_cpu(void);
unsigned int rust_helper_cpu_hotplug_state_next_present_cpu(unsigned int cpu);
void rust_helper_cpu_hotplug_state_local_irq_disable(void);
void rust_helper_cpu_hotplug_state_local_irq_enable(void);

#ifdef CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST
void rust_cpu_hotplug_test_reset(void);
void rust_cpu_hotplug_test_scope(bool isolated);
void rust_cpu_hotplug_test_capture(bool active);
void rust_cpu_hotplug_test_fail_next(u32 entry, u32 stage);
u32 rust_cpu_hotplug_test_failure_count(void);
u32 rust_cpu_hotplug_test_count(u32 entry, u32 stage);
bool rust_cpu_hotplug_test_state_clear(void);
void rust_cpu_hotplug_test_exercise(u32 entry);
void rust_cpu_hotplug_test_observe_all(void);
bool rust_cpu_hotplug_test_multi_rollback(void);
#endif

#endif /* CONFIG_RUST_CPU_HOTPLUG_STATE */

#ifdef CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST
#ifndef CONFIG_RUST_CPU_HOTPLUG_STATE
bool cpuhp_next_state(bool bringup, enum cpuhp_state *state_to_run,
		      struct cpuhp_cpu_state *st, enum cpuhp_state target);
int cpuhp_issue_call(int cpu, enum cpuhp_state state, bool bringup,
		     struct hlist_node *node);
void cpuhp_rollback_install(int failedcpu, enum cpuhp_state state,
			    struct hlist_node *node);
int cpuhp_up_callbacks(unsigned int cpu, struct cpuhp_cpu_state *st,
		       enum cpuhp_state target);
int cpuhp_down_callbacks(unsigned int cpu, struct cpuhp_cpu_state *st,
			 enum cpuhp_state target);
int _cpu_up(unsigned int cpu, int tasks_frozen, enum cpuhp_state target);
int _cpu_down(unsigned int cpu, int tasks_frozen, enum cpuhp_state target);
void cpuhp_online_idle(enum cpuhp_state state);
#endif
#endif

#endif /* _LINUX_CPU_HOTPLUG_STATE_RUST_H */
