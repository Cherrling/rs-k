/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_RCU_TASKS_STATE_RUST_H
#define _LINUX_RCU_TASKS_STATE_RUST_H

#include <linux/types.h>

struct list_head;
struct rcu_head;
struct rcu_synchronize;
struct rcu_tasks;
struct rcu_tasks_percpu;
struct task_struct;
struct timer_list;
struct work_struct;

struct task_struct *get_rcu_tasks_gp_kthread(void);
void rcu_tasks_get_gp_data(int *flags, unsigned long *gp_seq);
void show_rcu_tasks_classic_gp_kthread(void);

#ifdef CONFIG_RUST_RCU_TASKS_STATE

#include <linux/rcupdate.h>

enum {
	RUST_RCU_TASKS_ENTRY_CALL = 1,
	RUST_RCU_TASKS_ENTRY_SYNCHRONIZE = 2,
	RUST_RCU_TASKS_ENTRY_BARRIER = 3,
	RUST_RCU_TASKS_ENTRY_SHOW = 4,
	RUST_RCU_TASKS_ENTRY_TORTURE = 5,
	RUST_RCU_TASKS_ENTRY_GET_KTHREAD = 6,
	RUST_RCU_TASKS_ENTRY_GET_DATA = 7,
	RUST_RCU_TASKS_ENTRY_EXIT_START = 8,
	RUST_RCU_TASKS_ENTRY_EXIT_FINISH = 9,
	RUST_RCU_TASKS_STAGE_ENTRY = 0,
	RUST_RCU_TASKS_STAGE_PROGRESS = 1,
	RUST_RCU_TASKS_STAGE_ROLLBACK = 2,
	RUST_RCU_TASKS_STAGE_COMPLETE = 3,
	RUST_RCU_TASKS_STATE_INIT = 0,
	RUST_RCU_TASKS_STATE_WAIT_WAIT_CBS = 1,
	RUST_RCU_TASKS_STATE_WAIT_GP = 2,
	RUST_RCU_TASKS_STATE_PRE_WAIT_GP = 3,
	RUST_RCU_TASKS_STATE_SCAN_TASKLIST = 4,
	RUST_RCU_TASKS_STATE_POST_SCAN_TASKLIST = 5,
	RUST_RCU_TASKS_STATE_WAIT_SCAN_HOLDOUTS = 6,
	RUST_RCU_TASKS_STATE_SCAN_HOLDOUTS = 7,
	RUST_RCU_TASKS_STATE_POST_GP = 8,
	RUST_RCU_TASKS_STATE_WAIT_READERS = 9,
	RUST_RCU_TASKS_STATE_INVOKE_CBS = 10,
	RUST_RCU_TASKS_STATE_WAIT_CBS = 11,
};

/*
 * C-owned iteration state for the per-CPU do_exit() task list. Rust owns
 * the loop and holdout decision. C retains list-layout safety and locking.
 */
struct rcu_tasks_exit_iter {
	struct rcu_tasks_percpu *rtpcp;
	struct task_struct *task;
	struct task_struct *next;
	struct list_head marker;
	unsigned long flags;
	bool locked;
};

/*
 * C-owned temporary callback list used after extraction from a per-CPU
 * segmented callback list. Rust owns dequeue order, callback accounting,
 * and final publication.
 */
struct rcu_tasks_done_ctx {
	struct rcu_head *head;
	struct rcu_head **tail;
	long len;
};

/* Classic Tasks RCU instance and retained state access. */
struct rcu_tasks *rust_helper_rcu_tasks_state(void);
void rust_helper_rcu_tasks_set_state(struct rcu_tasks *rtp, int state);
unsigned long rust_helper_rcu_tasks_jiffies(void);
unsigned long rust_helper_rcu_tasks_gp_sleep(struct rcu_tasks *rtp);
unsigned long rust_helper_rcu_tasks_init_fract(struct rcu_tasks *rtp);
unsigned long rust_helper_rcu_tasks_lazy_jiffies(struct rcu_tasks *rtp);
unsigned long rust_helper_rcu_tasks_hz(void);
void rust_helper_rcu_tasks_set_gp_start(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_seq_start(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_seq_end(struct rcu_tasks *rtp);
bool rust_helper_rcu_tasks_scheduler_inactive(void);
void rust_helper_rcu_tasks_warn_too_soon(struct rcu_tasks *rtp);
struct task_struct *rust_helper_rcu_tasks_kthread(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_publish_kthread(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_housekeeping_affine(void);

/* Callback enqueue and wakeup state primitives. */
void rust_helper_rcu_tasks_callback_init(struct rcu_head *rhp,
					 rcu_callback_t func);
void rust_helper_rcu_tasks_irq_save(unsigned long *flags);
void rust_helper_rcu_tasks_irq_restore(unsigned long flags);
void rust_helper_rcu_tasks_read_lock(void);
void rust_helper_rcu_tasks_read_unlock(void);
int rust_helper_rcu_tasks_enqueue_cpu(struct rcu_tasks *rtp);
struct rcu_tasks_percpu *rust_helper_rcu_tasks_percpu(struct rcu_tasks *rtp,
						      int cpu);
struct rcu_tasks *
rust_helper_rcu_tasks_percpu_rtp(struct rcu_tasks_percpu *rtpcp);
struct rcu_tasks_percpu *
rust_helper_rcu_tasks_timer_percpu(struct timer_list *tlp);
struct rcu_tasks_percpu *
rust_helper_rcu_tasks_work_percpu(struct work_struct *work);
bool rust_helper_rcu_tasks_percpu_trylock(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_percpu_lock_irqsave(struct rcu_tasks_percpu *rtpcp,
					       unsigned long *flags);
unsigned long
rust_helper_rcu_tasks_enqueue_lock(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_percpu_unlock(struct rcu_tasks_percpu *rtpcp,
					 unsigned long flags);
bool rust_helper_rcu_tasks_cblist_enabled(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_cblist_init(struct rcu_tasks_percpu *rtpcp);
bool rust_helper_rcu_tasks_cblist_empty(struct rcu_tasks_percpu *rtpcp);
long rust_helper_rcu_tasks_cblist_count(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_cblist_enqueue(struct rcu_tasks_percpu *rtpcp,
					  struct rcu_head *rhp);
bool rust_helper_rcu_tasks_is_wake_callback(rcu_callback_t func);
rcu_callback_t rust_helper_rcu_tasks_wake_callback(void);
bool rust_helper_rcu_tasks_timer_pending(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_timer_start(struct rcu_tasks *rtp,
				       struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_timer_setup(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_urgent_set(struct rcu_tasks_percpu *rtpcp,
				      unsigned int value);
bool rust_helper_rcu_tasks_adjust_enabled(void);
int rust_helper_rcu_tasks_cpu_ids(void);
int rust_helper_rcu_tasks_enqueue_limit(struct rcu_tasks *rtp);
int rust_helper_rcu_tasks_dequeue_limit_read(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_cbs_lock(struct rcu_tasks *rtp,
				    unsigned long *flags);
void rust_helper_rcu_tasks_cbs_unlock(struct rcu_tasks *rtp,
				      unsigned long flags);
int rust_helper_rcu_tasks_contend_limit(void);
int rust_helper_rcu_tasks_lazy_limit(void);
void rust_helper_rcu_tasks_switch_per_cpu(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_switch_cpu0_enqueue(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_finish_cpu0_dequeue(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_warn_nonzero_cbs(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_irq_work_queue(struct rcu_tasks_percpu *rtpcp);

/* Grace-period detection, callback invocation, and callback fanout. */
int rust_helper_rcu_tasks_possible_first(void);
int rust_helper_rcu_tasks_possible_next(int cpu);
bool rust_helper_rcu_tasks_cpu_possible(int cpu);
int rust_helper_rcu_tasks_dequeue_limit(struct rcu_tasks *rtp);
unsigned long rust_helper_rcu_tasks_dequeue_gpseq(struct rcu_tasks *rtp);
unsigned int rust_helper_rcu_tasks_urgent_get(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_urgent_dec(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_urgent_reset(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_cblist_advance(struct rcu_tasks *rtp,
					  struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_cblist_accelerate(struct rcu_tasks *rtp,
					     struct rcu_tasks_percpu *rtpcp);
bool rust_helper_rcu_tasks_cblist_pending(struct rcu_tasks_percpu *rtpcp);
bool rust_helper_rcu_tasks_cblist_ready(struct rcu_tasks_percpu *rtpcp);
bool rust_helper_rcu_tasks_sync_rcu_done(unsigned long cookie);
int rust_helper_rcu_tasks_collapse_limit(void);
int rust_helper_rcu_tasks_work_candidate(struct rcu_tasks *rtp,
					 struct rcu_tasks_percpu *rtpcp);
int rust_helper_rcu_tasks_possible_count(void);
void rust_helper_rcu_tasks_cbs_wait_wake(struct rcu_tasks *rtp);
struct rcu_tasks_percpu *rust_helper_rcu_tasks_array_item(struct rcu_tasks *rtp,
							  int index);
int rust_helper_rcu_tasks_rtpcp_cpu(struct rcu_tasks_percpu *rtpcp);
int rust_helper_rcu_tasks_work_cpu(int cpu);
void rust_helper_rcu_tasks_queue_work(struct rcu_tasks_percpu *rtpcp, int cpu);
void rust_helper_rcu_tasks_done_init(struct rcu_tasks_done_ctx *ctx);
long rust_helper_rcu_tasks_done_extract(struct rcu_tasks_percpu *rtpcp,
					struct rcu_tasks_done_ctx *ctx);
struct rcu_head *
rust_helper_rcu_tasks_done_dequeue(struct rcu_tasks_done_ctx *ctx);
void rust_helper_rcu_tasks_invoke_callback(struct rcu_head *rhp);
void rust_helper_rcu_tasks_cblist_add_len(struct rcu_tasks_percpu *rtpcp,
					  long len);

/* Wait, stall, holdout, task-list, and callback primitive operations. */
void rust_helper_rcu_tasks_mutex_lock(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_mutex_unlock(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_cbs_wait_prepare(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_set_current_idle(void);
void rust_helper_rcu_tasks_schedule(void);
void rust_helper_rcu_tasks_cbs_wait_finish(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_schedule_timeout_idle(unsigned long timeout);
void rust_helper_rcu_tasks_schedule_hrtimer_idle(unsigned long timeout);
void rust_helper_rcu_tasks_warn_signal_pending(void);
void rust_helper_rcu_tasks_cond_resched(void);
void rust_helper_rcu_tasks_rcu_sync(void);
void rust_helper_rcu_tasks_holdouts_init(struct list_head *holdouts);
bool rust_helper_rcu_tasks_holdouts_empty(struct list_head *holdouts);
struct task_struct *
rust_helper_rcu_tasks_holdouts_first(struct list_head *holdouts);
struct task_struct *
rust_helper_rcu_tasks_holdouts_next(struct task_struct *task,
				    struct list_head *holdouts);
struct task_struct *rust_helper_rcu_tasks_process_first(void);
struct task_struct *rust_helper_rcu_tasks_process_next(struct task_struct *g);
struct task_struct *rust_helper_rcu_tasks_thread_first(struct task_struct *g);
struct task_struct *rust_helper_rcu_tasks_thread_next(struct task_struct *t);
bool rust_helper_rcu_tasks_is_current(struct task_struct *task);
bool rust_helper_rcu_tasks_is_holdout(struct task_struct *task);
bool rust_helper_rcu_tasks_task_holdout_list_empty(struct task_struct *task);
bool rust_helper_rcu_tasks_task_holdout_flag(struct task_struct *task);
bool rust_helper_rcu_tasks_task_nvcsw_changed(struct task_struct *task);
bool rust_helper_rcu_tasks_task_nohz_idle(struct task_struct *task);
void rust_helper_rcu_tasks_holdout_pin(struct task_struct *task,
				       struct list_head *holdouts);
void rust_helper_rcu_tasks_holdout_remove(struct task_struct *task);
void rust_helper_rcu_tasks_holdout_request_qs(struct task_struct *task);
void rust_helper_rcu_tasks_holdout_report(struct task_struct *task,
					  bool *firstreport);
void rust_helper_rcu_tasks_exit_timer_add(void);
void rust_helper_rcu_tasks_exit_timer_delete(void);
bool rust_helper_rcu_tasks_exit_iter_begin(struct rcu_tasks *rtp, int cpu,
					   struct rcu_tasks_exit_iter *iter);
struct task_struct *
rust_helper_rcu_tasks_exit_iter_task(struct rcu_tasks_exit_iter *iter);
void rust_helper_rcu_tasks_exit_iter_advance(struct rcu_tasks_exit_iter *iter);
void rust_helper_rcu_tasks_exit_iter_pause(struct rcu_tasks_exit_iter *iter);
void rust_helper_rcu_tasks_exit_iter_end(struct rcu_tasks_exit_iter *iter);
int rust_helper_rcu_tasks_stall_timeout(void);
int rust_helper_rcu_tasks_stall_info(void);
int rust_helper_rcu_tasks_stall_info_mult(void);
void rust_helper_rcu_tasks_print_stall_info(struct rcu_tasks *rtp);

/* Barrier, synchronous wait, diagnostics, and exit integration primitives. */
unsigned long rust_helper_rcu_tasks_barrier_snapshot(struct rcu_tasks *rtp);
bool rust_helper_rcu_tasks_barrier_done(struct rcu_tasks *rtp,
					unsigned long cookie);
void rust_helper_rcu_tasks_memory_barrier(void);
void rust_helper_rcu_tasks_barrier_lock(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_barrier_unlock(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_barrier_start(struct rcu_tasks *rtp);
bool rust_helper_rcu_tasks_barrier_queue(struct rcu_tasks *rtp, int cpu);
bool rust_helper_rcu_tasks_barrier_subtract(struct rcu_tasks *rtp, int value);
void rust_helper_rcu_tasks_barrier_complete(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_barrier_wait(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_barrier_end(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_sync_init(struct rcu_synchronize *rs);
unsigned int rust_helper_rcu_tasks_wait_state(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_sync_wait(struct rcu_synchronize *rs,
				     unsigned int state);
void rust_helper_rcu_tasks_sync_end(struct rcu_synchronize *rs);
void rust_helper_rcu_tasks_show(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_torture(struct rcu_tasks *rtp, char *tt, char *tf);
void rust_helper_rcu_tasks_get_data(struct rcu_tasks *rtp, int *flags,
				    unsigned long *gp_seq);
void rust_helper_rcu_tasks_preempt_disable(void);
void rust_helper_rcu_tasks_preempt_enable(void);
bool rust_helper_rcu_tasks_current_exit_empty(void);
void rust_helper_rcu_tasks_current_exit_duplicate_warn(void);
void rust_helper_rcu_tasks_exit_cpu_set(void);
bool rust_helper_rcu_tasks_exit_list_ready(struct rcu_tasks_percpu *rtpcp);
void rust_helper_rcu_tasks_exit_task_add(struct rcu_tasks_percpu *rtpcp);
bool rust_helper_rcu_tasks_current_exit_empty_warn(void);
struct rcu_tasks_percpu *
rust_helper_rcu_tasks_exit_rtpcp(struct rcu_tasks *rtp);
void rust_helper_rcu_tasks_exit_task_remove(void);

int rust_rcu_tasks_kthread_entry(void *arg);
void rust_rcu_tasks_timer_entry(struct timer_list *tlp);
void rust_rcu_tasks_work_entry(struct work_struct *work);

#ifdef CONFIG_RCU_TASKS_STATE_KUNIT_TEST

void rust_rcu_tasks_state_test_reset(void);
void rust_rcu_tasks_state_test_fail_next(u32 entry);
void rust_rcu_tasks_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_rcu_tasks_state_test_failures(void);
u32 rust_rcu_tasks_state_test_count(u32 entry, u32 stage);
s64 rust_rcu_tasks_state_test_run(u32 entry, struct rcu_head *head,
				  rcu_callback_t func);
bool rust_rcu_tasks_state_test_state_clear(void);
bool rust_rcu_tasks_state_test_observe_all(void);

#endif /* CONFIG_RCU_TASKS_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_RCU_TASKS_STATE */

#ifdef CONFIG_RCU_TASKS_STATE_KUNIT_TEST

bool rust_rcu_tasks_state_test_active(void);
void rust_rcu_tasks_state_test_flush(void);

#endif /* CONFIG_RCU_TASKS_STATE_KUNIT_TEST */

#endif /* _LINUX_RCU_TASKS_STATE_RUST_H */
