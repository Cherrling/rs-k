/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_PSI_STATE_RUST_H
#define _LINUX_SCHED_PSI_STATE_RUST_H

#include <linux/poll.h>
#include <linux/psi_types.h>
#include <linux/types.h>

struct cgroup;
struct css_set;
struct file;
struct kernfs_open_file;
struct list_head;
struct poll_table_struct;
struct rq;
struct rq_flags;
struct seq_file;
struct task_struct;
struct timer_list;
struct work_struct;

#ifdef CONFIG_RUST_SCHED_PSI_STATE

void psi_task_change(struct task_struct *task, int clear, int set);
void psi_task_switch(struct task_struct *prev, struct task_struct *next,
		     bool sleep);
#ifdef CONFIG_IRQ_TIME_ACCOUNTING
void psi_account_irqtime(struct rq *rq, struct task_struct *curr,
			 struct task_struct *prev);
#endif

#define RUST_SCHED_PSI_NR_IOWAIT 0U
#define RUST_SCHED_PSI_NR_MEMSTALL 1U
#define RUST_SCHED_PSI_NR_RUNNING 2U
#define RUST_SCHED_PSI_NR_MEMSTALL_RUNNING 3U
#define RUST_SCHED_PSI_NR_TASK_COUNTS 4U

#define RUST_SCHED_PSI_TSK_IOWAIT 0x1U
#define RUST_SCHED_PSI_TSK_MEMSTALL 0x2U
#define RUST_SCHED_PSI_TSK_RUNNING 0x4U
#define RUST_SCHED_PSI_TSK_MEMSTALL_RUNNING 0x8U
#define RUST_SCHED_PSI_TSK_ONCPU 0x10U

#define RUST_SCHED_PSI_RES_IO 0U
#define RUST_SCHED_PSI_RES_MEM 1U
#define RUST_SCHED_PSI_RES_CPU 2U
#ifdef CONFIG_IRQ_TIME_ACCOUNTING
#define RUST_SCHED_PSI_RES_IRQ 3U
#define RUST_SCHED_PSI_NR_RESOURCES 4U
#else
#define RUST_SCHED_PSI_NR_RESOURCES 3U
#endif

#define RUST_SCHED_PSI_STATE_IO_SOME 0U
#define RUST_SCHED_PSI_STATE_IO_FULL 1U
#define RUST_SCHED_PSI_STATE_MEM_SOME 2U
#define RUST_SCHED_PSI_STATE_MEM_FULL 3U
#define RUST_SCHED_PSI_STATE_CPU_SOME 4U
#define RUST_SCHED_PSI_STATE_CPU_FULL 5U
#ifdef CONFIG_IRQ_TIME_ACCOUNTING
#define RUST_SCHED_PSI_STATE_IRQ_FULL 6U
#define RUST_SCHED_PSI_STATE_NONIDLE 7U
#define RUST_SCHED_PSI_NR_STATES 8U
#define RUST_SCHED_PSI_ONCPU_MASK 0x100U
#define RUST_SCHED_PSI_STATE_RESCHEDULE 0x200U
#else
#define RUST_SCHED_PSI_STATE_NONIDLE 6U
#define RUST_SCHED_PSI_NR_STATES 7U
#define RUST_SCHED_PSI_ONCPU_MASK 0x80U
#define RUST_SCHED_PSI_STATE_RESCHEDULE 0x100U
#endif

#define RUST_SCHED_PSI_AVGS 0U
#define RUST_SCHED_PSI_POLL 1U
#define RUST_SCHED_PSI_NR_AGGREGATORS 2U

#define RUST_SCHED_PSI_EXP_10S 1677UL
#define RUST_SCHED_PSI_EXP_60S 1981UL
#define RUST_SCHED_PSI_EXP_300S 2034UL
#define RUST_SCHED_PSI_WINDOW_MAX_US 10000000UL
#define RUST_SCHED_PSI_UPDATES_PER_WINDOW 10U
#define RUST_SCHED_PSI_UNPRIV_WINDOW_US 2000000UL
#define RUST_SCHED_PSI_DEFAULT_POLLMASK 0x145U
#define RUST_SCHED_PSI_EPOLLERR 0x8U
#define RUST_SCHED_PSI_EPOLLPRI 0x2U

/*
 * Retained PSI storage, primitive operations, callbacks, allocation, user
 * parsing, and output. No helper chooses a PSI state, sampling plan, trigger
 * admission, window transition, lifecycle transition, or completion result.
 */
bool rust_helper_sched_psi_disabled(void);
bool rust_helper_sched_psi_cgroups_enabled(void);
bool rust_helper_sched_psi_enabled(void);
bool rust_helper_sched_psi_cgroup_enabled(void);
void rust_helper_sched_psi_enable_disabled(void);
void rust_helper_sched_psi_disable_cgroups(void);
struct psi_group *rust_helper_sched_psi_system_group(void);

u64 rust_helper_sched_psi_sched_clock(void);
u64 rust_helper_sched_psi_cpu_clock(int cpu);
int rust_helper_sched_psi_current_cpu(void);
int rust_helper_sched_psi_nr_cpu_ids(void);
bool rust_helper_sched_psi_cpu_possible(int cpu);
unsigned long rust_helper_sched_psi_jiffies_to_nsecs(unsigned long jiffies);
unsigned long rust_helper_sched_psi_nsecs_to_jiffies(u64 nsecs);
void rust_helper_sched_psi_memory_barrier(void);
bool rust_helper_sched_psi_irqtime_enabled(void);
u64 rust_helper_sched_psi_irq_time_read(int cpu);
u64 rust_helper_sched_psi_rq_psi_irq_time(const struct rq *rq);
void rust_helper_sched_psi_set_rq_psi_irq_time(struct rq *rq, u64 value);

void rust_helper_sched_psi_write_begin(int cpu);
void rust_helper_sched_psi_write_end(int cpu);
u32 rust_helper_sched_psi_read_begin(int cpu);
bool rust_helper_sched_psi_read_retry(int cpu, u32 seq);
struct psi_group_cpu *rust_helper_sched_psi_group_cpu(struct psi_group *group,
						      int cpu);
struct psi_group_cpu __percpu *
rust_helper_sched_psi_group_pcpu(const struct psi_group *group);
u32 rust_helper_sched_psi_group_cpu_tasks(const struct psi_group_cpu *groupc,
					  unsigned int index);
void rust_helper_sched_psi_set_group_cpu_tasks(struct psi_group_cpu *groupc,
					       unsigned int index, u32 value);
u32 rust_helper_sched_psi_group_cpu_state_mask(
	const struct psi_group_cpu *groupc);
void rust_helper_sched_psi_set_group_cpu_state_mask(
	struct psi_group_cpu *groupc, u32 value);
u32 rust_helper_sched_psi_group_cpu_time(const struct psi_group_cpu *groupc,
					 unsigned int state);
void rust_helper_sched_psi_set_group_cpu_time(struct psi_group_cpu *groupc,
					      unsigned int state, u32 value);
u32 rust_helper_sched_psi_group_cpu_time_prev(const struct psi_group_cpu *groupc,
					      unsigned int aggregator,
					      unsigned int state);
void rust_helper_sched_psi_set_group_cpu_time_prev(struct psi_group_cpu *groupc,
						   unsigned int aggregator,
						   unsigned int state,
						   u32 value);
u64 rust_helper_sched_psi_group_cpu_state_start(
	const struct psi_group_cpu *groupc);
void rust_helper_sched_psi_set_group_cpu_state_start(
	struct psi_group_cpu *groupc, u64 value);

struct psi_group *
rust_helper_sched_psi_group_parent(const struct psi_group *group);
void rust_helper_sched_psi_set_group_parent(struct psi_group *group,
					    struct psi_group *parent);
bool rust_helper_sched_psi_group_enabled(const struct psi_group *group);
void rust_helper_sched_psi_set_group_enabled(struct psi_group *group,
					     bool enabled);
void rust_helper_sched_psi_set_group_pcpu(struct psi_group *group,
					  struct psi_group_cpu __percpu *pcpu);
struct list_head *rust_helper_sched_psi_trigger_list(struct psi_group *group,
						     unsigned int aggregator);
void rust_helper_sched_psi_list_init(struct list_head *head);
void rust_helper_sched_psi_list_add_trigger(struct psi_trigger *trigger,
					    struct list_head *head);
void rust_helper_sched_psi_list_del_trigger(struct psi_trigger *trigger);
bool rust_helper_sched_psi_trigger_linked(const struct psi_trigger *trigger);
struct psi_trigger *
rust_helper_sched_psi_list_first_trigger(struct list_head *head);
struct psi_trigger *
rust_helper_sched_psi_list_next_trigger(struct psi_trigger *trigger,
					struct list_head *head);

u64 rust_helper_sched_psi_group_total(const struct psi_group *group,
				      unsigned int aggregator,
				      unsigned int state);
void rust_helper_sched_psi_set_group_total(struct psi_group *group,
					   unsigned int aggregator,
					   unsigned int state, u64 value);
u64 rust_helper_sched_psi_group_agg_total(const struct psi_group *group,
					  unsigned int aggregator,
					  unsigned int state);
void rust_helper_sched_psi_set_group_agg_total(struct psi_group *group,
					       unsigned int aggregator,
					       unsigned int state, u64 value);
u64 rust_helper_sched_psi_group_avg_total(const struct psi_group *group,
					  unsigned int state);
void rust_helper_sched_psi_set_group_avg_total(struct psi_group *group,
					       unsigned int state, u64 value);
unsigned long rust_helper_sched_psi_group_avg(const struct psi_group *group,
					      unsigned int state,
					      unsigned int window);
void rust_helper_sched_psi_set_group_avg(struct psi_group *group,
					 unsigned int state,
					 unsigned int window,
					 unsigned long value);
u32 rust_helper_sched_psi_group_nr_triggers(const struct psi_group *group,
					    unsigned int aggregator,
					    unsigned int state);
void rust_helper_sched_psi_set_group_nr_triggers(struct psi_group *group,
						 unsigned int aggregator,
						 unsigned int state, u32 value);
u64 rust_helper_sched_psi_group_avg_last_update(const struct psi_group *group);
void rust_helper_sched_psi_set_group_avg_last_update(struct psi_group *group,
						     u64 value);
u64 rust_helper_sched_psi_group_avg_next_update(const struct psi_group *group);
void rust_helper_sched_psi_set_group_avg_next_update(struct psi_group *group,
						     u64 value);
u64 rust_helper_sched_psi_group_rtpoll_min_period(const struct psi_group *group);
void rust_helper_sched_psi_set_group_rtpoll_min_period(struct psi_group *group,
						       u64 value);
u64 rust_helper_sched_psi_group_rtpoll_next_update(
	const struct psi_group *group);
void rust_helper_sched_psi_set_group_rtpoll_next_update(struct psi_group *group,
							u64 value);
u64 rust_helper_sched_psi_group_rtpoll_until(const struct psi_group *group);
void rust_helper_sched_psi_set_group_rtpoll_until(struct psi_group *group,
						  u64 value);
u32 rust_helper_sched_psi_group_rtpoll_states(const struct psi_group *group);
void rust_helper_sched_psi_set_group_rtpoll_states(struct psi_group *group,
						   u32 value);

void rust_helper_sched_psi_init_avgs_lock(struct psi_group *group);
void rust_helper_sched_psi_lock_avgs(struct psi_group *group);
void rust_helper_sched_psi_unlock_avgs(struct psi_group *group);
void rust_helper_sched_psi_init_rtpoll_lock(struct psi_group *group);
void rust_helper_sched_psi_lock_rtpoll(struct psi_group *group);
void rust_helper_sched_psi_unlock_rtpoll(struct psi_group *group);

void rust_helper_sched_psi_init_avgs_work(
	struct psi_group *group, void (*function)(struct work_struct *));
void rust_helper_sched_psi_schedule_avgs_work(struct psi_group *group,
					      unsigned long delay);
bool rust_helper_sched_psi_avgs_work_pending(const struct psi_group *group);
bool rust_helper_sched_psi_current_work_is_avgs(const struct psi_group *group);
void rust_helper_sched_psi_cancel_avgs_work_sync(struct psi_group *group);
struct psi_group *
rust_helper_sched_psi_group_from_avgs_work(struct work_struct *work);
void rust_helper_sched_psi_init_rtpoll_timer(
	struct psi_group *group, void (*function)(struct timer_list *));
void rust_helper_sched_psi_mod_rtpoll_timer(struct psi_group *group,
					    unsigned long delay);
void rust_helper_sched_psi_delete_rtpoll_timer(struct psi_group *group);
void rust_helper_sched_psi_shutdown_rtpoll_timer(struct psi_group *group);
struct psi_group *
rust_helper_sched_psi_group_from_rtpoll_timer(struct timer_list *timer);
void rust_helper_sched_psi_init_rtpoll_wait(struct psi_group *group);

void rust_helper_sched_psi_atomic_set_rtpoll_scheduled(struct psi_group *group,
						       int value);
int rust_helper_sched_psi_atomic_xchg_rtpoll_scheduled(struct psi_group *group,
						       int value);
int rust_helper_sched_psi_atomic_cmpxchg_rtpoll_wakeup(struct psi_group *group,
						       int old, int new);
void rust_helper_sched_psi_atomic_set_rtpoll_wakeup(struct psi_group *group,
						    int value);
void rust_helper_sched_psi_wake_rtpoll_wait(struct psi_group *group);
int rust_helper_sched_psi_wait_event_interruptible(struct psi_group *group,
						   bool (*condition)(void *));

struct task_struct *
rust_helper_sched_psi_rcu_access_rtpoll_task(const struct psi_group *group);
struct task_struct *
rust_helper_sched_psi_rcu_deref_rtpoll_task_locked(struct psi_group *group);
void rust_helper_sched_psi_rcu_assign_rtpoll_task(struct psi_group *group,
						  struct task_struct *task);
void rust_helper_sched_psi_rcu_read_lock(void);
void rust_helper_sched_psi_rcu_read_unlock(void);
void rust_helper_sched_psi_synchronize_rcu(void);

struct task_struct *
rust_helper_sched_psi_kthread_create(int (*function)(void *), void *data);
bool rust_helper_sched_psi_is_err(const void *pointer);
long rust_helper_sched_psi_ptr_err(const void *pointer);
int rust_helper_sched_psi_wake_up_process(struct task_struct *task);
void rust_helper_sched_psi_kthread_stop(struct task_struct *task);
bool rust_helper_sched_psi_kthread_should_stop(void);
void rust_helper_sched_psi_sched_fifo_low(void);

struct psi_trigger *rust_helper_sched_psi_alloc_trigger(void);
void rust_helper_sched_psi_free_trigger(struct psi_trigger *trigger);
void rust_helper_sched_psi_init_event_wait(struct psi_trigger *trigger);
void *rust_helper_sched_psi_err_ptr(int error);
struct psi_group *
rust_helper_sched_psi_trigger_group(const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_group(struct psi_trigger *trigger,
					     struct psi_group *group);
u32 rust_helper_sched_psi_trigger_state(const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_state(struct psi_trigger *trigger,
					     u32 state);
u64 rust_helper_sched_psi_trigger_threshold(const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_threshold(struct psi_trigger *trigger,
						 u64 threshold);
struct psi_window *
rust_helper_sched_psi_trigger_window(struct psi_trigger *trigger);
struct kernfs_open_file *
rust_helper_sched_psi_trigger_of(const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_of(struct psi_trigger *trigger,
					  struct kernfs_open_file *of);
void rust_helper_sched_psi_set_trigger_event(struct psi_trigger *trigger,
					     int event);
int rust_helper_sched_psi_cmpxchg_trigger_event(struct psi_trigger *trigger,
						int old, int new);
u64 rust_helper_sched_psi_trigger_last_event_time(
	const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_last_event_time(
	struct psi_trigger *trigger, u64 value);
bool rust_helper_sched_psi_trigger_pending_event(
	const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_pending_event(
	struct psi_trigger *trigger, bool value);
u32 rust_helper_sched_psi_trigger_aggregator(const struct psi_trigger *trigger);
void rust_helper_sched_psi_set_trigger_aggregator(struct psi_trigger *trigger,
						  u32 aggregator);
void rust_helper_sched_psi_notify_kernfs(struct kernfs_open_file *of);
void rust_helper_sched_psi_wake_event_wait(struct psi_trigger *trigger);
void rust_helper_sched_psi_kernfs_poll(struct kernfs_open_file *of,
				       struct poll_table_struct *wait);
void rust_helper_sched_psi_poll_event_wait(struct file *file,
					   struct psi_trigger *trigger,
					   struct poll_table_struct *wait);
struct psi_trigger *
rust_helper_sched_psi_rcu_access_trigger(void **trigger_ptr);

u64 rust_helper_sched_psi_window_size(const struct psi_window *window);
void rust_helper_sched_psi_set_window_size(struct psi_window *window,
					   u64 value);
u64 rust_helper_sched_psi_window_start_time(const struct psi_window *window);
void rust_helper_sched_psi_set_window_start_time(struct psi_window *window,
						 u64 value);
u64 rust_helper_sched_psi_window_start_value(const struct psi_window *window);
void rust_helper_sched_psi_set_window_start_value(struct psi_window *window,
						  u64 value);
u64 rust_helper_sched_psi_window_prev_growth(const struct psi_window *window);
void rust_helper_sched_psi_set_window_prev_growth(struct psi_window *window,
						  u64 value);

struct psi_group *rust_helper_sched_psi_alloc_group(void);
void rust_helper_sched_psi_free_group(struct psi_group *group);
struct psi_group_cpu __percpu *rust_helper_sched_psi_alloc_group_pcpu(void);
void rust_helper_sched_psi_free_group_pcpu(struct psi_group_cpu __percpu *pcpu);

struct task_struct *rust_helper_sched_psi_current_task(void);
pid_t rust_helper_sched_psi_task_pid(const struct task_struct *task);
int rust_helper_sched_psi_task_cpu(const struct task_struct *task);
unsigned int rust_helper_sched_psi_task_flags(const struct task_struct *task);
int rust_helper_sched_psi_task_psi_flags(const struct task_struct *task);
void rust_helper_sched_psi_set_task_psi_flags(struct task_struct *task,
					      int flags);
bool rust_helper_sched_psi_task_in_memstall(const struct task_struct *task);
void rust_helper_sched_psi_set_task_in_memstall(struct task_struct *task,
						bool value);
bool rust_helper_sched_psi_task_in_iowait(const struct task_struct *task);
struct cgroup *rust_helper_sched_psi_task_dfl_cgroup(struct task_struct *task);
unsigned long rust_helper_sched_psi_cgroup_ino(struct cgroup *cgroup);
struct psi_group *rust_helper_sched_psi_cgroup_psi(const struct cgroup *cgroup);
void rust_helper_sched_psi_set_cgroup_psi(struct cgroup *cgroup,
					  struct psi_group *group);
struct cgroup *rust_helper_sched_psi_cgroup_parent(struct cgroup *cgroup);
void rust_helper_sched_psi_assign_task_cgroups(struct task_struct *task,
					       struct css_set *to);
bool rust_helper_sched_psi_wq_last_func_is(
	const struct task_struct *task, void (*function)(struct work_struct *));

struct rq *rust_helper_sched_psi_task_rq_lock(struct task_struct *task,
					      struct rq_flags *flags);
void rust_helper_sched_psi_task_rq_unlock(struct rq *rq,
					  struct task_struct *task,
					  struct rq_flags *flags);
struct rq *rust_helper_sched_psi_this_rq_lock_irq(struct rq_flags *flags);
void rust_helper_sched_psi_rq_unlock_irq(struct rq *rq, struct rq_flags *flags);
struct rq *rust_helper_sched_psi_cpu_rq_lock_irq(int cpu,
						 struct rq_flags *flags);
void rust_helper_sched_psi_assert_cpu_rq_held(int cpu);
void rust_helper_sched_psi_assert_rq_held(struct rq *rq);
struct task_struct *rust_helper_sched_psi_cpu_curr(int cpu);

void rust_helper_sched_psi_report_task_underflow(
	const struct psi_group_cpu *groupc, int cpu, unsigned int index,
	unsigned int clear, unsigned int set);
void rust_helper_sched_psi_report_task_mismatch(const struct task_struct *task,
						int clear, int set);
void rust_helper_sched_psi_warn_trigger_leak(void);

bool rust_helper_sched_psi_file_sys_resource(const struct file *file);
int rust_helper_sched_psi_parse_trigger(const char *buffer, u32 *threshold_us,
					u32 *window_us, bool *full);
void rust_helper_sched_psi_seq_show_line(struct seq_file *m, const char *name,
					 const unsigned long avg[3], u64 total);

#endif /* CONFIG_RUST_SCHED_PSI_STATE */

#ifdef CONFIG_SCHED_PSI_STATE_KUNIT_TEST

#define RUST_SCHED_PSI_TEST_STAGE_ENTRY 0U
#define RUST_SCHED_PSI_TEST_STAGE_PROGRESS 1U
#define RUST_SCHED_PSI_TEST_STAGE_ROLLBACK 2U
#define RUST_SCHED_PSI_TEST_STAGE_COMPLETE 3U
#define RUST_SCHED_PSI_TEST_STAGE_COUNT 4U

#define RUST_SCHED_PSI_TEST_ENTRY_INIT 1U
#define RUST_SCHED_PSI_TEST_ENTRY_TASK_CHANGE 2U
#define RUST_SCHED_PSI_TEST_ENTRY_TASK_SWITCH 3U
#define RUST_SCHED_PSI_TEST_ENTRY_ACCOUNT_IRQ 4U
#define RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_ENTER 5U
#define RUST_SCHED_PSI_TEST_ENTRY_MEMSTALL_LEAVE 6U
#define RUST_SCHED_PSI_TEST_ENTRY_CGROUP_ALLOC 7U
#define RUST_SCHED_PSI_TEST_ENTRY_CGROUP_FREE 8U
#define RUST_SCHED_PSI_TEST_ENTRY_CGROUP_MOVE 9U
#define RUST_SCHED_PSI_TEST_ENTRY_CGROUP_RESTART 10U
#define RUST_SCHED_PSI_TEST_ENTRY_SHOW 11U
#define RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_WORKER 12U
#define RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_CREATE 13U
#define RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_DESTROY 14U
#define RUST_SCHED_PSI_TEST_ENTRY_TRIGGER_POLL 15U
#define RUST_SCHED_PSI_TEST_ENTRY_COUNT 15U

struct rust_sched_psi_test_average_plan {
	u64 next_update;
	u64 period;
	unsigned long missed_periods;
};

#ifdef CONFIG_RUST_SCHED_PSI_STATE

void rust_sched_psi_test_reset(void);
void rust_sched_psi_test_scope(bool isolated);
void rust_sched_psi_test_capture(bool active);
void rust_sched_psi_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_psi_test_failure_count(void);
u32 rust_sched_psi_test_count(u32 entry, u32 stage);
bool rust_sched_psi_test_state_clear(void);
void rust_sched_psi_test_exercise(u32 entry);
void rust_sched_psi_test_observe_all(void);
u32 rust_sched_psi_test_states(u32 iowait, u32 memstall, u32 running,
			       u32 memstall_running, u32 state_mask);
u64 rust_sched_psi_test_window_update(struct psi_window *window, u64 now,
				      u64 value);
void rust_sched_psi_test_calc_avgs(unsigned long avg[3], int missed_periods,
				   u64 time, u64 period);
void rust_sched_psi_test_average_plan(
	u64 now, u64 last_update, u64 next_update, u64 psi_period,
	struct rust_sched_psi_test_average_plan *plan);
int rust_sched_psi_test_trigger_plan(enum psi_res res, bool privileged,
				     bool full, u32 threshold_us, u32 window_us,
				     enum psi_states *state,
				     enum psi_aggregators *aggregator);

#endif /* CONFIG_RUST_SCHED_PSI_STATE */

#endif /* CONFIG_SCHED_PSI_STATE_KUNIT_TEST */

#endif /* _LINUX_SCHED_PSI_STATE_RUST_H */
