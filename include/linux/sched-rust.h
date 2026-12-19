/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_RUST_H
#define _LINUX_SCHED_RUST_H

#include <linux/types.h>

struct task_struct;
struct rq;
struct rq_flags;
struct cpumask;
struct sched_class;
struct sched_domain;
struct sched_entity;
struct sched_avg;
struct cfs_rq;
struct cfs_bandwidth;
struct rt_rq;
struct rt_bandwidth;
struct task_group;
struct sched_attr;
struct sched_dl_entity;
struct dl_bw;
struct wake_q_head;
struct wake_q_node;
struct uclamp_se;
struct cgroup_subsys_state;

void resched_curr(struct rq *rq);

#ifdef CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE

#define RUST_SCHED_RQ_LOCK_ON_RQ_MASK 0xffU
#define RUST_SCHED_RQ_LOCK_DELAYED_FLAG 0x100U
#define RUST_SCHED_RQ_LOCK_TASK_ON_RQ_QUEUED 1
#define RUST_SCHED_RQ_LOCK_TASK_ON_RQ_MIGRATING 2

#define RUST_SCHED_RQ_LOCK_WARN_BLOCKED 0x01U
#define RUST_SCHED_RQ_LOCK_WARN_FAIR_STATE 0x02U
#define RUST_SCHED_RQ_LOCK_WARN_LOCK 0x04U
#define RUST_SCHED_RQ_LOCK_WARN_OFFLINE 0x08U
#define RUST_SCHED_RQ_LOCK_WARN_MIGRATION_DISABLED 0x10U
#define RUST_SCHED_RQ_LOCK_PLAN_MIGRATE 0x100U

struct sched_rq_lock_state {
	unsigned int state;
	unsigned int task_cpu;
	unsigned int wake_cpu;
	int on_rq;
	bool on_rq_migrating;
	bool sched_delayed;
	bool fair_class;
	bool blocked;
	bool proxy_exec;
	bool migration_disabled;
	bool lockdep_enabled;
	bool lock_held;
	bool cpu_online;
	struct rq *rq;
	struct task_struct *curr;
	struct task_struct *idle;
	unsigned int nr_running;
	bool ttwu_pending;
};

struct sched_rq_lock_idle_state {
	struct task_struct *curr;
	struct task_struct *idle;
	unsigned int nr_running;
	bool ttwu_pending;
};

unsigned int rust_helper_sched_rq_lock_task_cpu(const struct task_struct *task);
unsigned int
rust_helper_sched_rq_lock_task_state(const struct task_struct *task);
struct task_struct *rust_helper_sched_rq_lock_cpu_curr(int cpu);
void rust_helper_sched_rq_lock_idle_snapshot(
	int cpu, struct sched_rq_lock_idle_state *state);
void rust_helper_sched_rq_lock_snapshot(const struct task_struct *task,
					unsigned int new_cpu,
					struct sched_rq_lock_state *state);
void rust_helper_sched_rq_lock_warn_blocked(void);
void rust_helper_sched_rq_lock_warn_fair_state(void);
void rust_helper_sched_rq_lock_warn_lock(void);
void rust_helper_sched_rq_lock_warn_offline(void);
void rust_helper_sched_rq_lock_warn_migration_disabled(void);
void rust_helper_sched_rq_lock_trace(struct task_struct *task,
				     unsigned int new_cpu);
void rust_helper_sched_rq_lock_migrate_class(struct task_struct *task,
					     unsigned int new_cpu);
void rust_helper_sched_rq_lock_account_migration(struct task_struct *task);
void rust_helper_sched_rq_lock_commit(struct task_struct *task,
				      unsigned int new_cpu);

#ifdef CONFIG_KUNIT

#define RUST_SCHED_RQ_LOCK_STAGE_ENTRY 0
#define RUST_SCHED_RQ_LOCK_STAGE_SNAPSHOT 1
#define RUST_SCHED_RQ_LOCK_STAGE_VALIDATE 2
#define RUST_SCHED_RQ_LOCK_STAGE_TRACE 3
#define RUST_SCHED_RQ_LOCK_STAGE_MIGRATE 4
#define RUST_SCHED_RQ_LOCK_STAGE_CLASS 5
#define RUST_SCHED_RQ_LOCK_STAGE_ACCOUNT 6
#define RUST_SCHED_RQ_LOCK_STAGE_SAME_CPU 7
#define RUST_SCHED_RQ_LOCK_STAGE_COMMIT 8
#define RUST_SCHED_RQ_LOCK_STAGE_COMPLETE 9
#define RUST_SCHED_RQ_LOCK_STAGE_COUNT 10

#define RUST_SCHED_RQ_LOCK_TEST_RUNNABLE 0x01U
#define RUST_SCHED_RQ_LOCK_TEST_QUEUED 0x02U

unsigned int
rust_sched_rq_lock_test_plan(const struct sched_rq_lock_state *state,
			     unsigned int new_cpu);
bool rust_sched_rq_lock_test_idle(bool curr_is_idle, unsigned int nr_running,
				  bool ttwu_pending);
unsigned int rust_sched_rq_lock_test_task_state(unsigned int state);
void rust_sched_rq_lock_test_reset(void);
unsigned int rust_sched_rq_lock_test_count(unsigned int stage);
unsigned int rust_sched_rq_lock_test_failure_count(void);
void rust_sched_rq_lock_test_fail_next(unsigned int stage);
bool rust_sched_rq_lock_test_should_fail(unsigned int stage);
void rust_sched_rq_lock_test_record(unsigned int stage);

#endif /* CONFIG_KUNIT */

#endif /* CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE */

#ifdef CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE

#define RUST_SCHED_WAKE_PROXY_SET_TRACE 0x01U
#define RUST_SCHED_WAKE_PROXY_SET_FLAG 0x02U

struct task_struct *rust_helper_sched_wake_proxy_current(void);
bool rust_helper_sched_wake_proxy_trace_enabled(void);
void rust_helper_sched_wake_proxy_trace(struct task_struct *task, int flag);
bool rust_helper_sched_wake_proxy_test_flag(struct task_struct *task, int flag);
void rust_helper_sched_wake_proxy_set_flag(struct task_struct *task, int flag);
void rust_helper_sched_wake_proxy_clear_need_resched(struct task_struct *task);
bool rust_helper_sched_wake_proxy_on_cpu(struct task_struct *task);
unsigned int rust_helper_sched_wake_proxy_task_cpu(struct task_struct *task);
bool rust_helper_sched_wake_proxy_vcpu_preempted(int cpu);
void rust_helper_sched_wake_proxy_assert_irqs_disabled(void);
void rust_helper_sched_wake_proxy_set_preempt_need_resched(void);
bool rust_helper_sched_wake_proxy_static_branch(void);

#ifdef CONFIG_KUNIT

#define RUST_SCHED_WAKE_PROXY_STAGE_ENTRY 0
#define RUST_SCHED_WAKE_PROXY_STAGE_INSPECT 1
#define RUST_SCHED_WAKE_PROXY_STAGE_TRACE 2
#define RUST_SCHED_WAKE_PROXY_STAGE_SET_FLAG 3
#define RUST_SCHED_WAKE_PROXY_STAGE_ASSERT_IRQ 4
#define RUST_SCHED_WAKE_PROXY_STAGE_SNAPSHOT 5
#define RUST_SCHED_WAKE_PROXY_STAGE_SET_PREEMPT 6
#define RUST_SCHED_WAKE_PROXY_STAGE_COMPLETE 7
#define RUST_SCHED_WAKE_PROXY_STAGE_COUNT 8

unsigned int rust_sched_wake_proxy_test_set_plan(bool trace_enabled,
						 bool flag_set);
bool rust_sched_wake_proxy_test_owner_plan(bool on_cpu, bool vcpu_preempted);
bool rust_sched_wake_proxy_test_proxy_plan(bool raw);
void rust_sched_wake_proxy_test_reset(void);
unsigned int rust_sched_wake_proxy_test_count(unsigned int stage);
unsigned int rust_sched_wake_proxy_test_failure_count(void);
void rust_sched_wake_proxy_test_fail_next(unsigned int stage);
bool rust_sched_wake_proxy_test_should_fail(unsigned int stage);

#endif /* CONFIG_KUNIT */

#endif /* CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE */

#ifdef CONFIG_RUST_SCHED_WAKE_Q

#define RUST_SCHED_WAKE_Q_TAIL 1UL

bool rust_helper_sched_wake_q_claim(struct wake_q_node *node);
struct wake_q_node *rust_helper_sched_wake_q_node(struct task_struct *task);
struct task_struct *rust_helper_sched_wake_q_task(struct wake_q_node *node);

#endif /* CONFIG_RUST_SCHED_WAKE_Q */

#ifdef CONFIG_RUST_SCHED_WAKE_API

#define RUST_SCHED_TASK_NORMAL			3U
#define RUST_SCHED_WF_SYNC			0x10
#define RUST_SCHED_WF_CURRENT_CPU		0x40

void rust_helper_sched_wake_api_warn_invalid(void);

#ifdef CONFIG_KUNIT
bool rust_sched_wake_api_default_flags_select(int wake_flags);
#endif

#endif /* CONFIG_RUST_SCHED_WAKE_API */

#ifdef CONFIG_RUST_SCHED_RESCHED_CURR
void resched_curr_lazy(struct rq *rq);
#endif

#ifdef CONFIG_RUST_SCHED_RESCHED_CPU
void resched_cpu(int cpu);
#endif

#if defined(CONFIG_LOCKDEP)
#if defined(CONFIG_RUST_SCHED_RESCHED_CURR) || \
	defined(CONFIG_RUST_SCHED_RESCHED_CPU) || \
	defined(CONFIG_RUST_SCHED_WAKE_IF_IDLE) || \
	defined(CONFIG_RUST_SCHED_RQ_OPS) || \
	defined(CONFIG_RUST_SCHED_RQ_TRANSITION) || \
	defined(CONFIG_RUST_SCHED_TTWU_RUNNABLE) || \
	defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_BLOCK_TASK)
void rust_helper_sched_resched_assert_locked(struct rq *rq);
#endif
#endif

#if defined(CONFIG_RUST_SCHED_TTWU_RUNNABLE) || \
	defined(CONFIG_RUST_SCHED_RQ_TRANSITION) || \
	defined(CONFIG_RUST_SCHED_WAKE_PREEMPT)

#define RUST_SCHED_TASK_ON_RQ_QUEUED		1

#endif

#ifdef CONFIG_RUST_SCHED_RQ_TRANSITION
#define RUST_SCHED_TASK_ON_RQ_MIGRATING		2
#endif

#ifdef CONFIG_RUST_SCHED_WAKE_STATE

void rust_helper_sched_warn_ttwu_state(unsigned int state);

unsigned long rust_helper_sched_pi_lock_irqsave(struct task_struct *task);
void rust_helper_sched_pi_unlock_irqrestore(struct task_struct *task,
					    unsigned long flags);

int task_state_match(struct task_struct *task, unsigned int state);
bool ttwu_state_match(struct task_struct *task, unsigned int state,
		      int *success);

#ifdef CONFIG_KUNIT
int rust_sched_state_match_select(unsigned int task_state,
				  unsigned int saved_state,
				  unsigned int requested_state);
#endif

#endif /* CONFIG_RUST_SCHED_WAKE_STATE */

#ifdef CONFIG_RUST_SCHED_TRY_WAKEUP

#define RUST_SCHED_WF_TTWU			0x08

void rust_helper_sched_try_wakeup_preempt_disable(void);
void rust_helper_sched_try_wakeup_preempt_enable(void);
void rust_helper_sched_try_wakeup_current_preamble(struct task_struct *task);
void rust_helper_sched_try_wakeup_mb_after_spinlock(void);
void rust_helper_sched_try_wakeup_rmb(void);
void rust_helper_sched_try_wakeup_acquire_after_ctrl_dep(void);
void rust_helper_sched_try_wakeup_wait_on_cpu(struct task_struct *task);
void rust_helper_sched_try_wakeup_trace_waking(struct task_struct *task);
void rust_helper_sched_try_wakeup_psi_dequeue(struct task_struct *task);
struct rq *rust_helper_sched_try_wakeup_task_rq(struct task_struct *task);
bool rust_helper_sched_try_wakeup_queue_wakelist(struct task_struct *task,
						 int cpu, int wake_flags);
void rust_helper_sched_try_wakeup_queue(struct task_struct *task, int cpu,
					int wake_flags);
void rust_helper_sched_try_wakeup_stat(struct task_struct *task, int cpu,
				       int wake_flags);

#endif /* CONFIG_RUST_SCHED_TRY_WAKEUP */

#if defined(CONFIG_RUST_SCHED_TRY_WAKEUP) || \
	defined(CONFIG_RUST_SCHED_WAKE_API)
int try_to_wake_up(struct task_struct *task, unsigned int state, int wake_flags);
#endif

#ifdef CONFIG_RUST_SCHED_WAKE_PREEMPT

#define RUST_SCHED_WAKE_PREEMPT_CLASS_SAME	0
#define RUST_SCHED_WAKE_PREEMPT_CLASS_ABOVE	1
#define RUST_SCHED_WAKE_PREEMPT_CLASS_BELOW	2
#define RUST_SCHED_WAKE_PREEMPT_CALL		0x01
#define RUST_SCHED_WAKE_PREEMPT_RESCHED		0x02
#define RUST_SCHED_WAKE_PREEMPT_UPDATE_NEXT	0x04
#define RUST_SCHED_WAKE_PREEMPT_SKIP_CLOCK	0x08
#define RUST_SCHED_RQCF_REQ_SKIP		0x01

#ifdef CONFIG_KUNIT
unsigned int rust_sched_wakeup_preempt_select(unsigned int class_relation,
					      bool donor_queued,
					      bool need_resched);
#endif

#endif /* CONFIG_RUST_SCHED_WAKE_PREEMPT */

#ifdef CONFIG_RUST_SCHED_RESCHED_CURR

#define RUST_SCHED_RESCHED_LOCAL_SET	0x01
#define RUST_SCHED_RESCHED_LOCAL_PREEMPT	0x02
#define RUST_SCHED_RESCHED_REMOTE_SET	0x04
#define RUST_SCHED_RESCHED_SEND_IPI	0x08
#define RUST_SCHED_RESCHED_WAKE_IDLE	0x10

void rust_helper_sched_resched_trace(struct task_struct *task, int cpu,
				     int tif);
int rust_helper_sched_resched_current_cpu(void);
void rust_helper_sched_resched_set_local(struct task_struct *task, int tif);
void rust_helper_sched_resched_set_preempt(void);
bool rust_helper_sched_resched_set_remote(struct task_struct *task, int tif);
void rust_helper_sched_resched_send_ipi(int cpu);
void rust_helper_sched_resched_trace_wake_idle(int cpu);
int rust_helper_sched_resched_lazy_tif(void);

#ifdef CONFIG_KUNIT
int rust_sched_resched_tif_select(bool idle, int tif);
unsigned int rust_sched_resched_plan_select(int tif, unsigned long flags,
					    bool local);
unsigned int rust_sched_resched_remote_select(bool atomic_set, int tif);
#endif

#endif /* CONFIG_RUST_SCHED_RESCHED_CURR */

#ifdef CONFIG_RUST_SCHED_RESCHED_CPU

bool rust_helper_sched_resched_cpu_online(int cpu);
int rust_helper_sched_resched_cpu_current(void);
struct rq *rust_helper_sched_resched_rq(int cpu);
unsigned long rust_helper_sched_resched_lock(struct rq *rq);
void rust_helper_sched_resched_unlock(struct rq *rq, unsigned long flags);

#ifdef CONFIG_KUNIT
bool rust_sched_resched_cpu_select(bool cpu_online, bool cpu_local);
#endif

#endif /* CONFIG_RUST_SCHED_RESCHED_CPU */

#ifdef CONFIG_RUST_SCHED_WAKE_IF_IDLE

#define RUST_SCHED_WAKE_IF_IDLE_LOCK		0x01
#define RUST_SCHED_WAKE_IF_IDLE_RESCHED		0x02

struct task_struct *rust_helper_sched_wake_if_idle_curr(struct rq *rq);
struct rq *rust_helper_sched_wake_if_idle_rq(int cpu);
void rust_helper_sched_wake_if_idle_rcu_read_lock(void);
void rust_helper_sched_wake_if_idle_rcu_read_unlock(void);
void rust_helper_sched_wake_if_idle_lock(struct rq *rq, struct rq_flags *rf);
void rust_helper_sched_wake_if_idle_unlock(struct rq *rq, struct rq_flags *rf);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_wake_if_idle_select(bool curr_idle,
					    bool locked_idle);
#endif

#endif /* CONFIG_RUST_SCHED_WAKE_IF_IDLE */

#if defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_SELECT_TASK_RQ)

#define RUST_SCHED_WF_RQ_SELECTED		0x80

#endif

#ifdef CONFIG_RUST_SCHED_SELECT_TASK_RQ

#define RUST_SCHED_SELECT_TASK_RQ_CLASS		0x01
#define RUST_SCHED_SELECT_TASK_RQ_SINGLE	0x02

int select_task_rq(struct task_struct *task, int cpu, int *wake_flags);

int rust_helper_sched_select_task_rq_cpumask_any(const struct cpumask *mask);
bool rust_helper_sched_select_task_rq_cpu_allowed(struct task_struct *task,
						  int cpu);
int rust_helper_sched_select_task_rq_task_cpu(const struct task_struct *task);
int rust_helper_sched_select_task_rq_fallback(int cpu,
					      struct task_struct *task);

#ifdef CONFIG_LOCKDEP
void rust_helper_sched_select_task_rq_assert_locked(struct task_struct *task);
#endif

#ifdef CONFIG_KUNIT
typedef int (*rust_sched_select_task_rq_fn)(struct task_struct *task, int cpu,
					    int flags);

unsigned int rust_sched_select_task_rq_path_select(int nr_cpus_allowed,
						   bool migration_disabled);
int rust_sched_select_task_rq_test(struct task_struct *task, int cpu,
				   int *wake_flags,
				   rust_sched_select_task_rq_fn callback);
#endif

#endif /* CONFIG_RUST_SCHED_SELECT_TASK_RQ */

#ifdef CONFIG_RUST_SCHED_TTWU_RUNNABLE

#define RUST_SCHED_TTWU_TASK_IS_BLOCKED		0x01
#define RUST_SCHED_TTWU_TASK_ON_CPU		0x02
#define RUST_SCHED_TTWU_TASK_DELAYED		0x04

bool rust_helper_sched_ttwu_proxy_return(struct rq *rq,
					 struct task_struct *task);

void update_rq_clock(struct rq *rq);

struct rq *rust_helper_sched_ttwu_lock(struct task_struct *task,
				       struct rq_flags *rf);
void rust_helper_sched_ttwu_unlock(struct rq *rq, struct task_struct *task,
				   struct rq_flags *rf);

int ttwu_runnable(struct task_struct *task, int wake_flags);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_ttwu_task_flags_select(struct task_struct *task);
int rust_sched_ttwu_delayed_enqueue_flags_select(void);
#endif

#endif /* CONFIG_RUST_SCHED_TTWU_RUNNABLE */

#ifdef CONFIG_RUST_SCHED_TTWU_RUNNABLE

#define RUST_SCHED_ENQUEUE_DELAYED		0x0020

#endif

#if defined(CONFIG_RUST_SCHED_TTWU_RUNNABLE) || \
	defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_RQ_TRANSITION) || \
	defined(CONFIG_RUST_SCHED_RQ_OPS)

void enqueue_task(struct rq *rq, struct task_struct *task, int flags);

#endif

#if defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_RQ_TRANSITION)

void activate_task(struct rq *rq, struct task_struct *task, int flags);

#endif

#if defined(CONFIG_RUST_SCHED_TTWU_RUNNABLE) || \
	defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_RQ_OPS)

#define RUST_SCHED_ENQUEUE_NOCLOCK		0x0008

#endif

#if defined(CONFIG_RUST_SCHED_TTWU_RUNNABLE) || \
	defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE)

void rust_helper_sched_ttwu_trace_wakeup(struct task_struct *task);

void wakeup_preempt(struct rq *rq, struct task_struct *task, int wake_flags);

#ifdef CONFIG_KUNIT
void rust_sched_ttwu_wakeup_state_select(struct task_struct *task);
#endif

#endif

#if defined(CONFIG_RUST_SCHED_TTWU_ACTIVATE) || \
	defined(CONFIG_RUST_SCHED_RQ_TRANSITION)

#define RUST_SCHED_ENQUEUE_MIGRATED		0x00040000

#endif

#ifdef CONFIG_RUST_SCHED_TTWU_ACTIVATE

#define RUST_SCHED_TTWU_ACTIVATE_DEC_LOAD	0x01
#define RUST_SCHED_TTWU_ACTIVATE_RQ_SELECTED	0x02
#define RUST_SCHED_TTWU_ACTIVATE_MIGRATED	0x04
#define RUST_SCHED_TTWU_ACTIVATE_IO_WAIT	0x08
#define RUST_SCHED_WF_MIGRATED			0x20
#define RUST_SCHED_ENQUEUE_WAKEUP		0x0001
#define RUST_SCHED_ENQUEUE_RQ_SELECTED		0x00100000

void rust_helper_sched_ttwu_delayacct_blkio_end(struct task_struct *task);
void rust_helper_sched_rq_unpin_lock(struct rq *rq, struct rq_flags *rf);
void rust_helper_sched_rq_repin_lock(struct rq *rq, struct rq_flags *rf);

void ttwu_do_activate(struct rq *rq, struct task_struct *task, int wake_flags,
		      struct rq_flags *rf);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_ttwu_activate_select(bool contributes_load,
					     bool rq_selected, bool migrated,
					    bool in_iowait);
unsigned int rust_sched_ttwu_task_activate_flags_select(struct task_struct *task);
unsigned int rust_sched_ttwu_wake_flags_select(int wake_flags);
int rust_sched_ttwu_activate_flags_select(bool rq_selected,
					  bool migrated);
unsigned long rust_sched_ttwu_dec_uninterruptible_select(unsigned long initial);
int rust_sched_ttwu_dec_iowait_select(int initial);
#endif

#endif /* CONFIG_RUST_SCHED_TTWU_ACTIVATE */

#ifdef CONFIG_RUST_SCHED_BLOCK_TASK

#define RUST_SCHED_BLOCK_CONTRIBUTES_LOAD	0x01
#define RUST_SCHED_BLOCK_SPECIAL		0x02

bool rust_helper_sched_block_dequeue(struct rq *rq,
				     struct task_struct *task, bool special);
void rust_helper_sched_block_finish(struct rq *rq,
				    struct task_struct *task);

void block_task(struct rq *rq, struct task_struct *task,
		unsigned long task_state);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_block_task_select(unsigned int task_state);
void rust_sched_block_task_set_contributes_load_select(struct task_struct *task,
						       bool contributes_load);
#endif

#endif /* CONFIG_RUST_SCHED_BLOCK_TASK */

#ifdef CONFIG_RUST_SCHED_RQ_TRANSITION

#define RUST_SCHED_RQ_ADD_MIGRATED		0x01
#define RUST_SCHED_RQ_WARN_DEQUEUE_SLEEP	0x02
#define RUST_SCHED_DEQUEUE_SLEEP		0x0001

bool dequeue_task(struct rq *rq, struct task_struct *task, int flags);
void deactivate_task(struct rq *rq, struct task_struct *task, int flags);

void rust_helper_sched_rq_assert_exclusive_writer(struct task_struct *task);
void rust_helper_sched_rq_warn_dequeue_sleep(void);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_rq_transition_select(bool migrating,
					     int deactivate_flags);
#endif

#endif /* CONFIG_RUST_SCHED_RQ_TRANSITION */

#ifdef CONFIG_RUST_SCHED_RQ_OPS

#define RUST_SCHED_RQ_OP_UPDATE_CLOCK		0x01
#define RUST_SCHED_RQ_OP_INFO			0x02
#define RUST_SCHED_RQ_OP_CORE			0x04
#define RUST_SCHED_ENQUEUE_RESTORE		0x0002
#define RUST_SCHED_DEQUEUE_SAVE			0x0002
#define RUST_SCHED_DEQUEUE_NOCLOCK		0x0008

void update_rq_clock(struct rq *rq);

bool dequeue_task(struct rq *rq, struct task_struct *task, int flags);

void rust_helper_sched_rq_enqueue_uclamp(struct rq *rq,
					 struct task_struct *task, int flags);
void rust_helper_sched_rq_enqueue_psi(struct task_struct *task, int flags);
void rust_helper_sched_rq_enqueue_info(struct rq *rq,
				       struct task_struct *task);
bool rust_helper_sched_rq_core_enabled(struct rq *rq);
void rust_helper_sched_rq_core_enqueue(struct rq *rq,
				       struct task_struct *task);

void rust_helper_sched_rq_dequeue_uclamp(struct rq *rq,
					 struct task_struct *task);
void rust_helper_sched_rq_dequeue_psi(struct task_struct *task, int flags);
void rust_helper_sched_rq_dequeue_info(struct rq *rq,
				       struct task_struct *task);
void rust_helper_sched_rq_core_dequeue(struct rq *rq,
				       struct task_struct *task, int flags);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_enqueue_task_plan_select(int flags,
						 bool core_enabled);
unsigned int rust_sched_dequeue_task_plan_select(int flags,
						 bool core_enabled);
#endif

#endif /* CONFIG_RUST_SCHED_RQ_OPS */

#ifdef CONFIG_RUST_SCHED_CLASS_TRANSITION

#define RUST_SCHED_CLASS_TRANSITION_WARN	0x01
#define RUST_SCHED_CLASS_TRANSITION_SERVER	0x02
#define RUST_SCHED_CLASS_TRANSITION_PUT		0x04
#define RUST_SCHED_CLASS_TRANSITION_SET		0x08

void rust_helper_sched_class_warn_donor_mismatch(void);

void put_prev_task(struct rq *rq, struct task_struct *prev);
void set_next_task(struct rq *rq, struct task_struct *next);
void put_prev_set_next_task(struct rq *rq, struct task_struct *prev,
			    struct task_struct *next);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_class_put_prev_plan_select(bool donor_matches);
unsigned int rust_sched_class_put_prev_set_next_plan_select(bool donor_matches,
							    bool same_task);
#endif

#endif /* CONFIG_RUST_SCHED_CLASS_TRANSITION */

#if defined(CONFIG_RUST_SCHED_PREV_BALANCE) || \
	defined(CONFIG_RUST_SCHED_PICK_NEXT_TASK) || \
	defined(CONFIG_RUST_SCHED_CORE_PICK_TASK)

#define RUST_SCHED_SCX_ENABLED			0x01
#define RUST_SCHED_SCX_SWITCHED_ALL		0x02

#define RUST_SCHED_NEXT_ACTIVE_ADVANCE		0x01
#define RUST_SCHED_NEXT_ACTIVE_SKIP_FAIR	0x02
#define RUST_SCHED_NEXT_ACTIVE_SKIP_EXT		0x04

const struct sched_class *rust_helper_sched_fair_class(void);
const struct sched_class *rust_helper_sched_idle_class(void);
const struct sched_class *rust_helper_sched_ext_class(void);
const struct sched_class *rust_helper_sched_class_highest(void);
const struct sched_class *rust_helper_sched_class_lowest(void);
unsigned long rust_helper_sched_class_size(void);
unsigned int rust_helper_sched_scx_state(void);
struct task_struct *rust_helper_sched_retry_task(void);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_next_active_plan_select(unsigned int scx_state,
						bool at_fair,
						bool at_ext);
#endif

#endif /* RUST_SCHED_PREV_BALANCE || RUST_SCHED_PICK_NEXT_TASK || RUST_SCHED_CORE_PICK_TASK */

#ifdef CONFIG_RUST_SCHED_PREV_BALANCE

#define RUST_SCHED_BALANCE_CALL			0x01
#define RUST_SCHED_BALANCE_STOP			0x02

void prev_balance(struct rq *rq, struct rq_flags *rf);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_prev_balance_plan_select(bool has_callback,
						 int result);
#endif

#endif /* CONFIG_RUST_SCHED_PREV_BALANCE */

#ifdef CONFIG_RUST_SCHED_FAIR_PICK

#define RUST_SCHED_FAIR_PICK_ACTION_AGAIN 0x01
#define RUST_SCHED_FAIR_PICK_ACTION_RETRY 0x02
#define RUST_SCHED_FAIR_PICK_ACTION_IDLE 0x04
#define RUST_SCHED_FAIR_PICK_ACTION_TASK 0x08

bool rust_helper_sched_fair_cfs_empty(struct rq *rq);
bool rust_helper_sched_fair_curr_on_rq(struct rq *rq);
void rust_helper_sched_fair_update_curr(struct rq *rq);
struct sched_entity *rust_helper_sched_fair_pick_entity(struct rq *rq);
struct task_struct *rust_helper_sched_fair_task_of(struct sched_entity *se);
bool rust_helper_sched_fair_core_enabled(struct rq *rq);
int rust_helper_sched_fair_newidle(struct rq *rq, struct rq_flags *rf);
struct task_struct *rust_helper_sched_fair_retry_task(void);
struct task_struct *pick_task_fair(struct rq *rq, struct rq_flags *rf);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_fair_pick_idle_select(bool core_enabled, int new_tasks);
unsigned int rust_sched_fair_pick_entity_select(bool has_entity);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_PICK */

#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE

#define RUST_SCHED_FAIR_ENQUEUE_WAKEUP 0x0001
#define RUST_SCHED_FAIR_ENQUEUE_DELAYED 0x0020
#define RUST_SCHED_FAIR_ENQUEUE_QUEUED 0x00200000

#define RUST_SCHED_FAIR_ENQUEUE_ACTION_CONTINUE 0x01
#define RUST_SCHED_FAIR_ENQUEUE_ACTION_THROTTLED 0x02
#define RUST_SCHED_FAIR_ENQUEUE_ACTION_DELAYED 0x04

#define RUST_SCHED_FAIR_ENTITY_ENQUEUE 0x01
#define RUST_SCHED_FAIR_ENTITY_UPDATE 0x02
#define RUST_SCHED_FAIR_ENTITY_REQUEUE 0x04

#define RUST_SCHED_FAIR_POST_REWEIGHT 0x01
#define RUST_SCHED_FAIR_POST_PLACE 0x02
#define RUST_SCHED_FAIR_POST_ENQUEUE 0x04
#define RUST_SCHED_FAIR_POST_DL_SERVER 0x08
#define RUST_SCHED_FAIR_POST_OVERUTILIZED 0x10
#define RUST_SCHED_FAIR_POST_ACCOUNT 0x20
#define RUST_SCHED_FAIR_POST_FINALIZE 0x40

#define RUST_SCHED_FAIR_ENQUEUE_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_ENQUEUE_STAGE_THROTTLE_RETURN 2
#define RUST_SCHED_FAIR_ENQUEUE_STAGE_DELAYED_RETURN 5
#define RUST_SCHED_FAIR_ENQUEUE_STAGE_HIERARCHY 9
#define RUST_SCHED_FAIR_ENQUEUE_STAGE_COMPLETE 23
#define RUST_SCHED_FAIR_ENQUEUE_STAGE_COUNT 24

void enqueue_task_fair(struct rq *rq, struct task_struct *p, int flags);

bool rust_helper_sched_fair_enqueue_task_throttled(struct task_struct *p);
bool rust_helper_sched_fair_enqueue_throttled_task(struct task_struct *p);
int rust_helper_sched_fair_enqueue_count(const struct rq *rq);
struct sched_entity *
rust_helper_sched_fair_enqueue_task_entity(struct task_struct *p);
struct cfs_rq *rust_helper_sched_fair_enqueue_rq_cfs(struct rq *rq);
bool rust_helper_sched_fair_enqueue_delayed(const struct sched_entity *se);
void rust_helper_sched_fair_enqueue_util_est(struct rq *rq,
					     struct task_struct *p);
void rust_helper_sched_fair_enqueue_update_cfs(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_enqueue_update_curr_eevdf(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_enqueue_requeue_delayed(struct cfs_rq *cfs_rq,
						    struct sched_entity *se);
bool rust_helper_sched_fair_enqueue_task_iowait(const struct task_struct *p);
void rust_helper_sched_fair_enqueue_cpufreq_iowait(struct rq *rq);
bool rust_helper_sched_fair_enqueue_is_curr(const struct cfs_rq *cfs_rq,
					    const struct sched_entity *se);
void rust_helper_sched_fair_enqueue_place(struct cfs_rq *cfs_rq,
					  struct sched_entity *se, int flags);
bool rust_helper_sched_fair_enqueue_entity_on_rq(const struct sched_entity *se);
void rust_helper_sched_fair_enqueue_entity(struct cfs_rq *cfs_rq,
					   struct sched_entity *se, int flags);
void rust_helper_sched_fair_enqueue_existing(struct cfs_rq *cfs_rq,
					     struct sched_entity *se);
unsigned long rust_helper_sched_fair_enqueue_initial_weight(void);
int rust_helper_sched_fair_enqueue_task_idle(struct task_struct *p);
bool rust_helper_sched_fair_enqueue_cfs_idle(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_enqueue_account(struct cfs_rq *cfs_rq,
					    int h_nr_runnable, int h_nr_idle);
unsigned long rust_helper_sched_fair_enqueue_weight(struct cfs_rq *cfs_rq,
						    struct sched_entity *se,
						    unsigned long weight);
struct cfs_rq *
rust_helper_sched_fair_enqueue_entity_cfs(struct sched_entity *se);
struct sched_entity *
rust_helper_sched_fair_enqueue_entity_parent(struct sched_entity *se);
void rust_helper_sched_fair_enqueue_reweight(struct cfs_rq *cfs_rq,
					     struct sched_entity *se,
					     unsigned long weight);
void rust_helper_sched_fair_enqueue_entity_tree(struct cfs_rq *cfs_rq,
						struct sched_entity *se);
void rust_helper_sched_fair_enqueue_dl_start(struct rq *rq);
void rust_helper_sched_fair_enqueue_add_nr(struct rq *rq);
void rust_helper_sched_fair_enqueue_update_overutilized(struct rq *rq);
void rust_helper_sched_fair_enqueue_assert_leaf(struct rq *rq);
void rust_helper_sched_fair_enqueue_hrtick(struct rq *rq);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_fair_enqueue_test_start_plan(bool throttled,
						     bool enqueue_result,
						     bool delayed);
unsigned int rust_sched_fair_enqueue_test_entity_plan(bool on_rq, bool delayed);
unsigned int rust_sched_fair_enqueue_test_post_plan(bool curr, int old_count,
						    int new_count,
						    bool task_new);
bool rust_sched_fair_enqueue_test_util_est(bool delayed, bool enqueue_delayed);
void rust_sched_fair_enqueue_test_reset(void);
unsigned int rust_sched_fair_enqueue_test_count(unsigned int stage);
unsigned int rust_sched_fair_enqueue_test_failure_count(void);
void rust_sched_fair_enqueue_test_fail_next(unsigned int stage);
bool rust_sched_fair_enqueue_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_ENQUEUE */

#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE

#define RUST_SCHED_FAIR_DEQUEUE_SLEEP 0x0001
#define RUST_SCHED_FAIR_DEQUEUE_DELAYED 0x0020
#define RUST_SCHED_FAIR_DEQUEUE_SPECIAL 0x00010000
#define RUST_SCHED_FAIR_DEQUEUE_THROTTLE 0x00020000

#define RUST_SCHED_FAIR_DEQUEUE_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_THROTTLE_RETURN 2
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_DEFER 13
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_HIERARCHY 14
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_COMPLETE 26
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_RETURN 27
#define RUST_SCHED_FAIR_DEQUEUE_STAGE_COUNT 28

bool dequeue_task_fair(struct rq *rq, struct task_struct *p, int flags);
bool __dequeue_task(struct rq *rq, struct task_struct *p, int flags);

bool rust_helper_sched_fair_dequeue_task_throttled(struct task_struct *p);
void rust_helper_sched_fair_dequeue_throttled_task(struct task_struct *p,
						   int flags);
struct sched_entity *
rust_helper_sched_fair_dequeue_task_entity(struct task_struct *p);
int rust_helper_sched_fair_dequeue_task_idle(struct task_struct *p);
struct cfs_rq *rust_helper_sched_fair_dequeue_rq_cfs(struct rq *rq);
bool rust_helper_sched_fair_dequeue_delayed(const struct sched_entity *se);
void rust_helper_sched_fair_dequeue_util_est(struct rq *rq,
					     struct task_struct *p);
bool rust_helper_sched_fair_dequeue_sched_idle_rq(struct rq *rq);
void rust_helper_sched_fair_dequeue_clear_buddies(struct cfs_rq *cfs_rq,
						  struct sched_entity *se);
void rust_helper_sched_fair_dequeue_update_curr_eevdf(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_dequeue_update_entity_lag(struct cfs_rq *cfs_rq,
						      struct sched_entity *se);
void rust_helper_sched_fair_dequeue_warn_delayed_missing(void);
void rust_helper_sched_fair_dequeue_warn_delayed_present(void);
bool rust_helper_sched_fair_dequeue_delay_feature(void);
bool rust_helper_sched_fair_dequeue_entity_eligible(struct cfs_rq *cfs_rq,
						    struct sched_entity *se);
void rust_helper_sched_fair_dequeue_update_util_est(struct cfs_rq *cfs_rq,
						    struct sched_entity *se);
void rust_helper_sched_fair_dequeue_set_delayed(struct sched_entity *se);
void rust_helper_sched_fair_dequeue_update_cfs(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_dequeue_entity(struct cfs_rq *cfs_rq,
					   struct sched_entity *se, int flags);
bool rust_helper_sched_fair_dequeue_cfs_has_load(const struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_dequeue_existing(struct cfs_rq *cfs_rq,
					     struct sched_entity *se);
void rust_helper_sched_fair_dequeue_account(struct cfs_rq *cfs_rq,
					    int h_nr_runnable, int h_nr_idle);
bool rust_helper_sched_fair_dequeue_cfs_idle(struct cfs_rq *cfs_rq);
bool rust_helper_sched_fair_dequeue_throttled_hierarchy(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_dequeue_record_throttle_clock(struct cfs_rq *cfs_rq);
struct cfs_rq *
rust_helper_sched_fair_dequeue_entity_cfs(struct sched_entity *se);
struct sched_entity *
rust_helper_sched_fair_dequeue_entity_parent(struct sched_entity *se);
bool rust_helper_sched_fair_dequeue_place_rel_deadline(void);
void rust_helper_sched_fair_dequeue_update_rel_deadline(struct sched_entity *se);
bool rust_helper_sched_fair_dequeue_is_curr(const struct cfs_rq *cfs_rq,
					    const struct sched_entity *se);
void rust_helper_sched_fair_dequeue_remove_entity(struct cfs_rq *cfs_rq,
						  struct sched_entity *se);
void rust_helper_sched_fair_dequeue_sub_nr(struct rq *rq);
void rust_helper_sched_fair_dequeue_set_next_balance_now(struct rq *rq);
void rust_helper_sched_fair_dequeue_clear_delayed(struct sched_entity *se);
void rust_helper_sched_fair_dequeue_warn_delayed_not_sleep(void);
int rust_helper_sched_fair_dequeue_task_on_rq(const struct task_struct *p);
void rust_helper_sched_fair_dequeue_warn_delayed_on_rq(void);
void rust_helper_sched_fair_dequeue_block_task(struct rq *rq,
					       struct task_struct *p);

#ifdef CONFIG_KUNIT
bool rust_sched_fair_dequeue_test_candidate(bool task_sleep, bool restricted);
bool rust_sched_fair_dequeue_test_delay(bool candidate, bool feature,
					bool eligible);
bool rust_sched_fair_dequeue_test_hierarchy(bool dequeue, bool has_load);
bool rust_sched_fair_dequeue_test_rel(bool feature, bool task_sleep);
bool rust_sched_fair_dequeue_test_idle(bool was_idle, bool now_idle);
void rust_sched_fair_dequeue_test_reset(void);
unsigned int rust_sched_fair_dequeue_test_count(unsigned int stage);
unsigned int rust_sched_fair_dequeue_test_failure_count(void);
void rust_sched_fair_dequeue_test_fail_next(unsigned int stage);
bool rust_sched_fair_dequeue_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_DEQUEUE */

#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING

#define RUST_SCHED_FAIR_RUNTIME_ACTION_ACCOUNT_RUNTIME 0x01
#define RUST_SCHED_FAIR_RUNTIME_ACTION_ROOT 0x02
#define RUST_SCHED_FAIR_RUNTIME_ACTION_VRUNTIME 0x04
#define RUST_SCHED_FAIR_RUNTIME_ACTION_DEADLINE 0x08
#define RUST_SCHED_FAIR_RUNTIME_ACTION_DL_SERVER 0x10
#define RUST_SCHED_FAIR_RUNTIME_ACTION_QUEUE_CHECK 0x20
#define RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED 0x40
#define RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES 0x80

#define RUST_SCHED_FAIR_RUNTIME_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_RUNTIME_STAGE_CURRENT 1
#define RUST_SCHED_FAIR_RUNTIME_STAGE_DELTA 2
#define RUST_SCHED_FAIR_RUNTIME_STAGE_RUNTIME 3
#define RUST_SCHED_FAIR_RUNTIME_STAGE_GROUP_RETURN 4
#define RUST_SCHED_FAIR_RUNTIME_STAGE_ROOT 5
#define RUST_SCHED_FAIR_RUNTIME_STAGE_VRUNTIME 6
#define RUST_SCHED_FAIR_RUNTIME_STAGE_DEADLINE 7
#define RUST_SCHED_FAIR_RUNTIME_STAGE_DL_SERVER 8
#define RUST_SCHED_FAIR_RUNTIME_STAGE_QUEUE_CHECK 9
#define RUST_SCHED_FAIR_RUNTIME_STAGE_QUEUE_RETURN 10
#define RUST_SCHED_FAIR_RUNTIME_STAGE_RESCHED 11
#define RUST_SCHED_FAIR_RUNTIME_STAGE_BUDDIES 12
#define RUST_SCHED_FAIR_RUNTIME_STAGE_COMPLETE 13
#define RUST_SCHED_FAIR_RUNTIME_STAGE_HIERARCHY 14
#define RUST_SCHED_FAIR_RUNTIME_STAGE_HIERARCHY_RETURN 15
#define RUST_SCHED_FAIR_RUNTIME_STAGE_COUNT 16

void update_curr(struct cfs_rq *cfs_rq);
void update_curr_fair(struct rq *rq);

struct cfs_rq *rust_helper_sched_fair_runtime_rq_cfs(struct rq *rq);
struct sched_entity *
rust_helper_sched_fair_runtime_h_curr(struct cfs_rq *cfs_rq);
struct rq *rust_helper_sched_fair_runtime_rq_of(struct cfs_rq *cfs_rq);
s64 rust_helper_sched_fair_runtime_update_se(struct rq *rq,
					     struct sched_entity *se);
void rust_helper_sched_fair_runtime_account(struct cfs_rq *cfs_rq,
					    s64 delta_exec);
bool rust_helper_sched_fair_runtime_entity_is_task(struct sched_entity *se);
void rust_helper_sched_fair_runtime_add_vruntime(struct sched_entity *se,
						 s64 delta_exec);
bool rust_helper_sched_fair_runtime_update_deadline(struct cfs_rq *cfs_rq,
						    struct sched_entity *se);
void rust_helper_sched_fair_runtime_dl_server(struct rq *rq, s64 delta_exec);
int rust_helper_sched_fair_runtime_nr_queued(struct cfs_rq *cfs_rq);
bool rust_helper_sched_fair_runtime_protect_slice(struct sched_entity *se);
void rust_helper_sched_fair_runtime_resched(struct rq *rq);
void rust_helper_sched_fair_runtime_clear_buddies(struct cfs_rq *cfs_rq,
						  struct sched_entity *se);
struct sched_entity *rust_helper_sched_fair_runtime_donor(struct rq *rq);
struct cfs_rq *
rust_helper_sched_fair_runtime_entity_cfs(struct sched_entity *se);
struct sched_entity *
rust_helper_sched_fair_runtime_entity_parent(struct sched_entity *se);

#ifdef CONFIG_KUNIT
u32 rust_sched_fair_runtime_test_plan(bool entity_is_task, int nr_queued,
				      bool resched, bool protected);
bool rust_sched_fair_runtime_test_delta(s64 delta_exec);
void rust_sched_fair_runtime_test_reset(void);
u32 rust_sched_fair_runtime_test_count(u32 stage);
u32 rust_sched_fair_runtime_test_failure_count(void);
void rust_sched_fair_runtime_test_fail_next(u32 stage);
bool rust_sched_fair_runtime_test_should_fail(u32 stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING */

#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE

#define RUST_SCHED_CFS_BANDWIDTH_RUNTIME_INF ((u64)U64_MAX)
#define RUST_SCHED_CFS_BANDWIDTH_MIN_RQ_RUNTIME ((u64)1000000ULL)
#define RUST_SCHED_CFS_BANDWIDTH_MIN_EXPIRATION ((u64)2000000ULL)
#define RUST_SCHED_CFS_BANDWIDTH_SLACK_PERIOD ((u64)5000000ULL)

#define RUST_SCHED_CFS_BANDWIDTH_ASSIGN_START 0x01
#define RUST_SCHED_CFS_BANDWIDTH_ASSIGN_CONSUME 0x02
#define RUST_SCHED_CFS_BANDWIDTH_ASSIGN_INFINITE 0x04

#define RUST_SCHED_CFS_BANDWIDTH_PERIOD_REFILL 0x01
#define RUST_SCHED_CFS_BANDWIDTH_PERIOD_DEACTIVATE 0x02
#define RUST_SCHED_CFS_BANDWIDTH_PERIOD_IDLE 0x04
#define RUST_SCHED_CFS_BANDWIDTH_PERIOD_DISTRIBUTE 0x08

#define RUST_SCHED_CFS_BANDWIDTH_RETURN_LOCK 0x01
#define RUST_SCHED_CFS_BANDWIDTH_RETURN_BURST 0x02
#define RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK 0x04

#define RUST_SCHED_CFS_BANDWIDTH_STAGE_REFILL_ENTRY 0
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_REFILL_QUOTA 1
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_REFILL_ADD 2
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_REFILL_SNAP 3
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_REFILL_CLAMP 4
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ASSIGN_ENTRY 5
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ASSIGN_AMOUNT 6
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ASSIGN_START 7
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ASSIGN_COMPLETE 8
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ACCOUNT_ENTRY 9
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ACCOUNT_DOCK 10
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_ACCOUNT_THROTTLE 11
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_ENTRY 12
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_TARGET 13
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_ASSIGN 14
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_LIST 15
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_HIERARCHY 16
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_THROTTLE_COMMIT 17
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_UNTHROTTLE_ENTRY 18
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_UNTHROTTLE_RUNTIME 19
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_UNTHROTTLE_LIST 20
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_UNTHROTTLE_HIERARCHY 21
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_UNTHROTTLE_FINISH 22
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_ENTRY 23
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_REFILL 24
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_DISTRIBUTE 25
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_COMPLETE 26
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_SLACK_ENTRY 27
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_SLACK_REFRESH 28
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_SLACK_DISTRIBUTE 29
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_RETURN_ENTRY 30
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_RETURN_LOCK 31
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_RETURN_SLACK 32
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_START_ENTRY 33
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_START_TIMER 34
#define RUST_SCHED_CFS_BANDWIDTH_STAGE_COUNT 35

void __refill_cfs_bandwidth_runtime(struct cfs_bandwidth *cfs_b);
void start_cfs_bandwidth(struct cfs_bandwidth *cfs_b);
bool account_cfs_rq_runtime(struct cfs_rq *cfs_rq, u64 delta_exec);
bool throttle_cfs_rq(struct cfs_rq *cfs_rq);
void unthrottle_cfs_rq(struct cfs_rq *cfs_rq);
int do_sched_cfs_period_timer(struct cfs_bandwidth *cfs_b, int overrun,
			      unsigned long flags);
void do_sched_cfs_slack_timer(struct cfs_bandwidth *cfs_b);
void return_cfs_rq_runtime(struct cfs_rq *cfs_rq);

bool rust_helper_cfsb_used(void);
u64 rust_helper_cfsb_slice(void);
struct cfs_bandwidth *rust_helper_cfsb_instance(struct cfs_rq *cfs_rq);
u64 rust_helper_cfsb_quota(struct cfs_bandwidth *cfs_b);
u64 rust_helper_cfsb_runtime(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_runtime(struct cfs_bandwidth *cfs_b, u64 runtime);
u64 rust_helper_cfsb_burst(struct cfs_bandwidth *cfs_b);
u64 rust_helper_cfsb_runtime_snap(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_runtime_snap(struct cfs_bandwidth *cfs_b,
				       u64 runtime_snap);
u64 rust_helper_cfsb_burst_time(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_burst_time(struct cfs_bandwidth *cfs_b,
				     u64 burst_time);
int rust_helper_cfsb_nr_burst(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_nr_burst(struct cfs_bandwidth *cfs_b, int nr_burst);
int rust_helper_cfsb_nr_periods(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_nr_periods(struct cfs_bandwidth *cfs_b,
				     int nr_periods);
int rust_helper_cfsb_nr_throttled(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_nr_throttled(struct cfs_bandwidth *cfs_b,
				       int nr_throttled);
void rust_helper_cfsb_add_throttled_time(struct cfs_bandwidth *cfs_b,
					 u64 delta);
u8 rust_helper_cfsb_idle(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_idle(struct cfs_bandwidth *cfs_b, u8 idle);
u8 rust_helper_cfsb_period_active(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_period_active(struct cfs_bandwidth *cfs_b, u8 active);
u8 rust_helper_cfsb_slack_started(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_set_slack_started(struct cfs_bandwidth *cfs_b,
					u8 started);
void rust_helper_cfsb_lock(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_unlock(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_lock_irqsave(struct cfs_bandwidth *cfs_b,
				   unsigned long *flags);
void rust_helper_cfsb_unlock_irqrestore(struct cfs_bandwidth *cfs_b,
					unsigned long flags);
void rust_helper_cfsb_start_period_timer(struct cfs_bandwidth *cfs_b);
bool rust_helper_cfsb_period_timer_running(struct cfs_bandwidth *cfs_b);
s64 rust_helper_cfsb_period_timer_remaining(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_start_slack_timer(struct cfs_bandwidth *cfs_b);
bool rust_helper_cfsb_list_empty(struct cfs_bandwidth *cfs_b);
void rust_helper_cfsb_throttle_list_add(struct cfs_bandwidth *cfs_b,
					struct cfs_rq *cfs_rq);
void rust_helper_cfsb_throttle_list_del(struct cfs_bandwidth *cfs_b,
					struct cfs_rq *cfs_rq);
bool rust_helper_cfsb_distribute(struct cfs_bandwidth *cfs_b);
bool rust_helper_cfsb_distribute_cycle(struct cfs_bandwidth *cfs_b,
				       unsigned long *flags);
bool rust_helper_cfsb_runtime_enabled(struct cfs_rq *cfs_rq);
s64 rust_helper_cfsb_runtime_remaining(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_set_runtime_remaining(struct cfs_rq *cfs_rq,
					    s64 remaining);
bool rust_helper_cfsb_throttled(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_set_throttled(struct cfs_rq *cfs_rq, bool throttled);
bool rust_helper_cfsb_h_curr_on_rq(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_update_curr(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_walk_throttle(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_walk_unthrottle(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_throttle_setup_work(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_warn_throttle_clock(struct cfs_rq *cfs_rq);
u64 rust_helper_cfsb_throttle_clock(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_clear_throttle_clock(struct cfs_rq *cfs_rq);
u64 rust_helper_cfsb_rq_clock(struct cfs_rq *cfs_rq);
bool rust_helper_cfsb_load_empty(struct cfs_rq *cfs_rq);
bool rust_helper_cfsb_on_list(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_add_unthrottle_leaf(struct cfs_rq *cfs_rq);
void rust_helper_cfsb_finish_unthrottle(struct cfs_rq *cfs_rq);
int rust_helper_cfsb_nr_queued(struct cfs_rq *cfs_rq);

#ifdef CONFIG_KUNIT
struct rust_sched_cfs_bandwidth_refill_result {
	u64 runtime;
	u64 runtime_snap;
	u64 burst_time;
	int nr_burst;
};

struct rust_sched_cfs_bandwidth_assign_result {
	u64 runtime;
	s64 runtime_remaining;
	u32 actions;
};

struct rust_sched_cfs_bandwidth_period_result {
	u32 actions;
	int nr_periods;
	int nr_throttled;
	u8 idle;
};

struct rust_sched_cfs_bandwidth_return_result {
	u64 runtime;
	s64 runtime_remaining;
	u32 actions;
};

struct rust_sched_cfs_bandwidth_refill_result
rust_cfsb_test_refill(u64 quota, u64 runtime, u64 runtime_snap, u64 burst,
		      u64 burst_time, int nr_burst);
struct rust_sched_cfs_bandwidth_assign_result
rust_cfsb_test_assign(u64 quota, u64 runtime, u64 target_runtime,
		      s64 runtime_remaining);
s64 rust_cfsb_test_account(s64 runtime_remaining, u64 delta_exec,
			   bool throttled);
struct rust_sched_cfs_bandwidth_period_result
rust_cfsb_test_period(u64 quota, bool throttled, bool idle, int overrun,
		      int nr_periods, int nr_throttled);
bool rust_cfsb_test_period_distribute(bool throttled, u64 runtime);
u32 rust_cfsb_test_slack(u64 quota, u64 runtime, u64 slice, bool refresh,
			 bool slack_started);
struct rust_sched_cfs_bandwidth_return_result
rust_cfsb_test_return(u64 quota, u64 runtime, s64 runtime_remaining, u64 slice,
		      bool list_empty, bool refresh_soon, bool slack_started);
bool rust_cfsb_test_start(bool period_active);
u32 rust_cfsb_test_leaf(bool load_empty, bool on_list);
void rust_cfsb_test_observe_all(void);
void rust_cfsb_test_reset(void);
unsigned int rust_cfsb_test_count(unsigned int stage);
unsigned int rust_cfsb_test_failure_count(void);
void rust_cfsb_test_fail_next(unsigned int stage);
bool rust_cfsb_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE */

#ifdef CONFIG_RUST_SCHED_PELT_STATE

#define RUST_SCHED_PELT_LOAD_AVG_PERIOD 32U
#define RUST_SCHED_PELT_LOAD_AVG_MAX 47742U
#define RUST_SCHED_PELT_MIN_DIVIDER (RUST_SCHED_PELT_LOAD_AVG_MAX - 1024U)

int __update_load_avg_blocked_se(u64 now, struct sched_entity *se);
int __update_load_avg_se(u64 now, struct cfs_rq *cfs_rq,
			 struct sched_entity *se);
int __update_load_avg_cfs_rq(u64 now, struct cfs_rq *cfs_rq);
int update_rt_rq_load_avg(u64 now, struct rq *rq, int running);
int update_dl_rq_load_avg(u64 now, struct rq *rq, int running);
bool update_other_load_avgs(struct rq *rq);

#ifdef CONFIG_SCHED_HW_PRESSURE
int update_hw_load_avg(u64 now, struct rq *rq, u64 capacity);
#endif

#ifdef CONFIG_HAVE_SCHED_AVG_IRQ
int update_irq_load_avg(struct rq *rq, u64 running);
#endif

void init_entity_runnable_average(struct sched_entity *se);
void post_init_entity_util_avg(struct task_struct *p);

#include <linux/sched-pelt-state-rust.h>

#ifdef CONFIG_SCHED_PELT_STATE_KUNIT_TEST

#define RUST_SCHED_PELT_STATE_STAGE_ENTRY 0U
#define RUST_SCHED_PELT_STATE_STAGE_PROGRESS 1U
#define RUST_SCHED_PELT_STATE_STAGE_ROLLBACK 2U
#define RUST_SCHED_PELT_STATE_STAGE_COMPLETE 3U
#define RUST_SCHED_PELT_STATE_STAGE_COUNT 4U

#define RUST_SCHED_PELT_STATE_ENTRY_BLOCKED 1U
#define RUST_SCHED_PELT_STATE_ENTRY_ENTITY 2U
#define RUST_SCHED_PELT_STATE_ENTRY_CFS 3U
#define RUST_SCHED_PELT_STATE_ENTRY_RT 4U
#define RUST_SCHED_PELT_STATE_ENTRY_DL 5U
#define RUST_SCHED_PELT_STATE_ENTRY_HW 6U
#define RUST_SCHED_PELT_STATE_ENTRY_IRQ 7U
#define RUST_SCHED_PELT_STATE_ENTRY_OTHER 8U
#define RUST_SCHED_PELT_STATE_ENTRY_INIT 9U
#define RUST_SCHED_PELT_STATE_ENTRY_POST_INIT 10U
#define RUST_SCHED_PELT_STATE_ENTRY_COUNT 10U

struct rust_sched_pelt_test_state {
	u64 last_update_time;
	u64 load_sum;
	u64 runnable_sum;
	u32 util_sum;
	u32 period_contrib;
	unsigned long load_avg;
	unsigned long runnable_avg;
	unsigned long util_avg;
};

struct rust_sched_pelt_test_post_init {
	u64 last_update_time;
	unsigned long util_avg;
	unsigned long runnable_avg;
};

u32 sched_pelt_state_test_decay_coefficient(u32 index);
u64 rust_sched_pelt_state_test_decay(u64 value, u64 periods);
u32 rust_sched_pelt_state_test_update(struct rust_sched_pelt_test_state *state,
				      u64 now, unsigned long load,
				      unsigned long runnable, int running,
				      bool update_avg, unsigned long weight,
				      u32 entry);
unsigned long rust_sched_pelt_state_test_init(bool task, unsigned long weight);
struct rust_sched_pelt_test_post_init rust_sched_pelt_state_test_post_init(
	bool fair, unsigned long cfs_util_avg, unsigned long cfs_load_avg,
	unsigned long weight, long cpu_scale, u64 cfs_clock);
void rust_sched_pelt_state_test_reset(void);
void rust_sched_pelt_state_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_pelt_state_test_failure_count(void);
u32 rust_sched_pelt_state_test_count(u32 entry, u32 stage);
bool rust_sched_pelt_state_test_state_clear(void);
void rust_sched_pelt_state_test_observe_all(void);

#endif /* CONFIG_SCHED_PELT_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SCHED_PELT_STATE */

#ifdef CONFIG_RUST_SCHED_IDLE_STATE

#include <linux/sched-idle-state-rust.h>

#endif /* CONFIG_RUST_SCHED_IDLE_STATE */

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE

#include <linux/sched-dl-bandwidth-state-rust.h>

#endif /* CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE */

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE

#include <linux/sched-numa-balance-state-rust.h>

#endif /* CONFIG_RUST_SCHED_NUMA_BALANCE_STATE */

#ifdef CONFIG_RUST_SCHED_PSI_STATE

#include <linux/sched-psi-state-rust.h>

#endif /* CONFIG_RUST_SCHED_PSI_STATE */

#ifdef CONFIG_RUST_SCHED_STOP_STATE

#include <linux/sched-stop-state-rust.h>

#endif /* CONFIG_RUST_SCHED_STOP_STATE */

#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE

#define RUST_SCHED_FAIR_WAKE_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_WAKE_STAGE_WIDE_ENTRY 1
#define RUST_SCHED_FAIR_WAKE_STAGE_WIDE_COMPLETE 2
#define RUST_SCHED_FAIR_WAKE_STAGE_IDLE_FEATURE 3
#define RUST_SCHED_FAIR_WAKE_STAGE_IDLE_COMPLETE 4
#define RUST_SCHED_FAIR_WAKE_STAGE_WEIGHT_FEATURE 5
#define RUST_SCHED_FAIR_WAKE_STAGE_WEIGHT_COMPLETE 6
#define RUST_SCHED_FAIR_WAKE_STAGE_ATTEMPT 7
#define RUST_SCHED_FAIR_WAKE_STAGE_PREV_RETURN 8
#define RUST_SCHED_FAIR_WAKE_STAGE_THIS_RETURN 9
#define RUST_SCHED_FAIR_WAKE_STAGE_COUNT 10

int wake_wide(struct task_struct *p);
int wake_affine(struct sched_domain *sd, struct task_struct *p, int this_cpu,
		int prev_cpu, int sync);

unsigned int rust_helper_sched_fair_wake_current_flips(void);
unsigned int rust_helper_sched_fair_wake_task_flips(struct task_struct *p);
int rust_helper_sched_fair_wake_llc_size(void);
bool rust_helper_sched_fair_wake_idle_feature(void);
bool rust_helper_sched_fair_wake_weight_feature(void);
bool rust_helper_sched_fair_wake_bias_feature(void);
int rust_helper_sched_fair_wake_nr_cpumask_bits(void);
bool rust_helper_sched_fair_wake_idle_cpu(int cpu);
bool rust_helper_sched_fair_wake_share_cache(int this_cpu, int prev_cpu);
bool rust_helper_sched_fair_wake_sync_runnable(int cpu);
u64 rust_helper_sched_fair_wake_cpu_load(int cpu);
u64 rust_helper_sched_fair_wake_current_load(void);
u64 rust_helper_sched_fair_wake_task_load(struct task_struct *p);
u64 rust_helper_sched_fair_wake_capacity(int cpu);
u32 rust_helper_sched_fair_wake_imbalance_pct(struct sched_domain *sd);
void rust_helper_sched_fair_wake_stats_attempt(struct task_struct *p);
void rust_helper_sched_fair_wake_stats_move(struct sched_domain *sd,
					    struct task_struct *p);

#ifdef CONFIG_KUNIT
bool rust_sched_fair_wake_test_wide(unsigned int master, unsigned int slave,
				    int factor);
int rust_sched_fair_wake_test_idle(bool this_idle, bool shared, bool prev_idle,
				   bool sync, bool sync_runnable, int this_cpu,
				   int prev_cpu, int no_cpu);
int rust_sched_fair_wake_test_weight(u64 this_load, u64 prev_load,
				     u64 current_load, u64 task_load,
				     u64 this_capacity, u64 prev_capacity,
				     u32 imbalance_pct, bool bias, bool sync,
				     int this_cpu, int no_cpu);
int rust_sched_fair_wake_test_choice(int target, int this_cpu, int prev_cpu);
void rust_sched_fair_wake_test_record(unsigned int stage);
void rust_sched_fair_wake_test_reset(void);
unsigned int rust_sched_fair_wake_test_count(unsigned int stage);
unsigned int rust_sched_fair_wake_test_failure_count(void);
void rust_sched_fair_wake_test_fail_next(unsigned int stage);
bool rust_sched_fair_wake_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE */

#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK

#define RUST_SCHED_FAIR_TICK_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_TICK_STAGE_ON_RQ 1
#define RUST_SCHED_FAIR_TICK_STAGE_ENTITY_TICK 2
#define RUST_SCHED_FAIR_TICK_STAGE_WEIGHT 3
#define RUST_SCHED_FAIR_TICK_STAGE_REWEIGHT 4
#define RUST_SCHED_FAIR_TICK_STAGE_QUEUED_RETURN 5
#define RUST_SCHED_FAIR_TICK_STAGE_NUMA_CHECK 6
#define RUST_SCHED_FAIR_TICK_STAGE_NUMA_TICK 7
#define RUST_SCHED_FAIR_TICK_STAGE_CACHE_TICK 8
#define RUST_SCHED_FAIR_TICK_STAGE_MISFIT 9
#define RUST_SCHED_FAIR_TICK_STAGE_OVERUTILIZED 10
#define RUST_SCHED_FAIR_TICK_STAGE_CORE_TICK 11
#define RUST_SCHED_FAIR_TICK_STAGE_DONE 12
#define RUST_SCHED_FAIR_TICK_STAGE_COUNT 13

void task_tick_fair(struct rq *rq, struct task_struct *curr, int queued);

bool rust_helper_sched_fair_tick_on_rq(const struct task_struct *p);
struct sched_entity *
rust_helper_sched_fair_tick_task_entity(struct task_struct *p);
struct sched_entity *
rust_helper_sched_fair_tick_parent(const struct sched_entity *se);
struct cfs_rq *rust_helper_sched_fair_tick_cfs_rq(struct sched_entity *se);
unsigned long rust_helper_sched_fair_tick_nice_zero_load(void);
void rust_helper_sched_fair_tick_entity(struct cfs_rq *cfs_rq,
					struct sched_entity *se, int queued);
unsigned long rust_helper_sched_fair_tick_weight(struct cfs_rq *cfs_rq,
						 struct sched_entity *se,
						 unsigned long weight);
void rust_helper_sched_fair_tick_reweight(struct cfs_rq *cfs_rq,
					  struct sched_entity *se,
					  unsigned long weight);
bool rust_helper_sched_fair_tick_numa_enabled(void);
void rust_helper_sched_fair_tick_numa(struct rq *rq, struct task_struct *p);
void rust_helper_sched_fair_tick_cache(struct rq *rq, struct task_struct *p);
void rust_helper_sched_fair_tick_misfit(struct task_struct *p, struct rq *rq);
void rust_helper_sched_fair_tick_overutilized(struct rq *rq);
void rust_helper_sched_fair_tick_core(struct rq *rq, struct task_struct *p);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_fair_tick_test_plan(bool on_rq, bool queued,
					    bool numa);
void rust_sched_fair_tick_test_observe_all(void);
void rust_sched_fair_tick_test_reset(void);
unsigned int rust_sched_fair_tick_test_count(unsigned int stage);
unsigned int rust_sched_fair_tick_test_failure_count(void);
void rust_sched_fair_tick_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_TASK_TICK */

#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING

#define RUST_SCHED_FAIR_IDLE_STAGE_ENTRY 0
#define RUST_SCHED_FAIR_IDLE_STAGE_TARGET 1
#define RUST_SCHED_FAIR_IDLE_STAGE_PREV 2
#define RUST_SCHED_FAIR_IDLE_STAGE_STACK 3
#define RUST_SCHED_FAIR_IDLE_STAGE_RECENT 4
#define RUST_SCHED_FAIR_IDLE_STAGE_ASYM 5
#define RUST_SCHED_FAIR_IDLE_STAGE_LLC 6
#define RUST_SCHED_FAIR_IDLE_STAGE_SMT 7
#define RUST_SCHED_FAIR_IDLE_STAGE_SCAN 8
#define RUST_SCHED_FAIR_IDLE_STAGE_FALLBACK 9
#define RUST_SCHED_FAIR_IDLE_STAGE_TARGET_RETURN 10
#define RUST_SCHED_FAIR_IDLE_STAGE_PREV_RETURN 11
#define RUST_SCHED_FAIR_IDLE_STAGE_STACK_RETURN 12
#define RUST_SCHED_FAIR_IDLE_STAGE_RECENT_RETURN 13
#define RUST_SCHED_FAIR_IDLE_STAGE_ASYM_RETURN 14
#define RUST_SCHED_FAIR_IDLE_STAGE_SMT_RETURN 15
#define RUST_SCHED_FAIR_IDLE_STAGE_SCAN_RETURN 16
#define RUST_SCHED_FAIR_IDLE_STAGE_COMPLETE 17
#define RUST_SCHED_FAIR_IDLE_STAGE_COUNT 18

#define RUST_SCHED_FAIR_IDLE_PREV_REJECT 0
#define RUST_SCHED_FAIR_IDLE_PREV_RETURN 1
#define RUST_SCHED_FAIR_IDLE_PREV_AFFINE 2

#define RUST_SCHED_FAIR_IDLE_RECENT_REJECT 0
#define RUST_SCHED_FAIR_IDLE_RECENT_RETURN 1
#define RUST_SCHED_FAIR_IDLE_RECENT_FALLBACK 2

int select_idle_sibling(struct task_struct *p, int prev, int target);

void rust_helper_sched_fair_idle_assert_irqs_disabled(void);
int rust_helper_sched_fair_idle_nr_cpumask_bits(void);
bool rust_helper_sched_fair_idle_asym_active(void);
void rust_helper_sched_fair_idle_sync_entity(struct task_struct *p);
u64 rust_helper_sched_fair_idle_task_util(struct task_struct *p);
u64 rust_helper_sched_fair_idle_util_min(struct task_struct *p);
u64 rust_helper_sched_fair_idle_util_max(struct task_struct *p);
bool rust_helper_sched_fair_idle_available(int cpu);
bool rust_helper_sched_fair_idle_sched_idle(int cpu, struct task_struct *p);
bool rust_helper_sched_fair_idle_choose(int cpu, struct task_struct *p);
bool rust_helper_sched_fair_idle_cookie(int cpu, struct task_struct *p);
bool rust_helper_sched_fair_idle_share_cache(int cpu, int target);
bool rust_helper_sched_fair_idle_share_resources(int cpu, int target);
bool rust_helper_sched_fair_idle_per_cpu_kthread(void);
bool rust_helper_sched_fair_idle_in_task(void);
int rust_helper_sched_fair_idle_this_cpu(void);
int rust_helper_sched_fair_idle_this_nr_running(void);
int rust_helper_sched_fair_idle_recent_used(struct task_struct *p);
void rust_helper_sched_fair_idle_set_recent_used(struct task_struct *p,
						 int cpu);
bool rust_helper_sched_fair_idle_allowed(struct task_struct *p, int cpu);
struct sched_domain *rust_helper_sched_fair_idle_asym_domain(int cpu);
struct sched_domain *rust_helper_sched_fair_idle_llc_domain(int cpu);
bool rust_helper_sched_fair_idle_smt_active(void);
bool rust_helper_sched_fair_idle_test_idle_cores(int cpu);
void rust_helper_sched_fair_idle_set_idle_cores(int cpu, bool value);
bool rust_helper_sched_fair_idle_core_idle(int cpu);
int rust_helper_sched_fair_idle_util_fits(u64 util, u64 util_min, u64 util_max,
					  int cpu);
u64 rust_helper_sched_fair_idle_capacity(int cpu);
u64 rust_helper_sched_fair_idle_actual_capacity(int cpu);
bool rust_helper_sched_fair_idle_sis_util(void);
bool rust_helper_sched_fair_idle_cluster_active(void);
bool rust_helper_sched_fair_idle_has_shared(struct sched_domain *sd);
int rust_helper_sched_fair_idle_idle_scan(struct sched_domain *sd);
bool rust_helper_sched_fair_idle_group_cluster(struct sched_domain *sd);
struct cpumask *rust_helper_sched_fair_idle_group_span(struct sched_domain *sd);
struct cpumask *
rust_helper_sched_fair_idle_domain_span(struct sched_domain *sd);
struct cpumask *
rust_helper_sched_fair_idle_prepare_mask(struct task_struct *p,
					 struct sched_domain *sd);
const struct cpumask *rust_helper_sched_fair_idle_smt_mask(int cpu);
int rust_helper_sched_fair_idle_mask_next(const struct cpumask *mask, int cpu);
int rust_helper_sched_fair_idle_mask_next_wrap(const struct cpumask *mask,
					       int start, int prior_cpu);
bool rust_helper_sched_fair_idle_mask_test(const struct cpumask *mask, int cpu);
void rust_helper_sched_fair_idle_mask_clear_smt(struct cpumask *mask, int cpu);
void rust_helper_sched_fair_idle_mask_clear_group(struct cpumask *mask,
						  struct sched_domain *sd);

#ifdef CONFIG_KUNIT
int rust_sched_fair_idle_test_budget(bool sis_util, bool has_shared,
				     int nr_idle_scan);
int rust_sched_fair_idle_test_prev(bool cache, bool idle, bool fit,
				   bool cluster, bool resources);
int rust_sched_fair_idle_test_stack(bool per_cpu, bool in_task, bool same_cpu,
				    bool runnable, bool fit);
int rust_sched_fair_idle_test_recent(bool same_prev, bool same_target,
				     bool cache, bool idle, bool allowed,
				     bool fit, bool cluster, bool resources);
int rust_sched_fair_idle_test_rank(bool preferred, int fits);
bool rust_sched_fair_idle_test_better(int fits, u64 capacity, int best_fits,
				      u64 best_capacity);
int rust_sched_fair_idle_test_fallback(int prev_aff, int recent, int target,
				       int nr);
void rust_sched_fair_idle_test_record(unsigned int stage);
void rust_sched_fair_idle_test_reset(void);
unsigned int rust_sched_fair_idle_test_count(unsigned int stage);
unsigned int rust_sched_fair_idle_test_failure_count(void);
void rust_sched_fair_idle_test_fail_next(unsigned int stage);
bool rust_sched_fair_idle_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING */

#ifdef CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE

#define RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_ENTRY 0
#define RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_CURRENT 1
#define RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_COMPUTE 2
#define RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_UPDATE 3
#define RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_RETURN 4
#define RUST_SCHED_FAIR_ENTITY_STAGE_ZERO_ENTRY 5
#define RUST_SCHED_FAIR_ENTITY_STAGE_ZERO_COMPUTE 6
#define RUST_SCHED_FAIR_ENTITY_STAGE_ZERO_STORE 7
#define RUST_SCHED_FAIR_ENTITY_STAGE_ELIGIBLE_ENTRY 8
#define RUST_SCHED_FAIR_ENTITY_STAGE_ELIGIBLE_CURRENT 9
#define RUST_SCHED_FAIR_ENTITY_STAGE_ELIGIBLE_COMPARE 10
#define RUST_SCHED_FAIR_ENTITY_STAGE_ELIGIBLE_RETURN 11
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_ENTRY 12
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_AVERAGE 13
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_BOUND 14
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_DELAY 15
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_STORE 16
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_CHANGED 17
#define RUST_SCHED_FAIR_ENTITY_STAGE_LAG_RETURN 18
#define RUST_SCHED_FAIR_ENTITY_STAGE_COMPLETE 19
#define RUST_SCHED_FAIR_ENTITY_STAGE_COUNT 20

u64 avg_vruntime(struct cfs_rq *cfs_rq);
void update_zero_vruntime(struct cfs_rq *cfs_rq, s64 delta);
int entity_eligible(struct cfs_rq *cfs_rq, struct sched_entity *se);
bool update_entity_lag(struct cfs_rq *cfs_rq, struct sched_entity *se);
bool rust_sched_fair_entity_vruntime_eligible(struct cfs_rq *cfs_rq,
					      u64 vruntime);

struct sched_entity *
rust_helper_sched_fair_entity_current(struct cfs_rq *cfs_rq);
s64 rust_helper_sched_fair_entity_sum_w_vruntime(struct cfs_rq *cfs_rq);
u64 rust_helper_sched_fair_entity_sum_weight(struct cfs_rq *cfs_rq);
u64 rust_helper_sched_fair_entity_zero_vruntime(struct cfs_rq *cfs_rq);
void rust_helper_sched_fair_entity_set_sum_w_vruntime(struct cfs_rq *cfs_rq,
						      s64 value);
void rust_helper_sched_fair_entity_set_zero_vruntime(struct cfs_rq *cfs_rq,
						     u64 value);
unsigned int rust_helper_sched_fair_entity_sum_shift(struct cfs_rq *cfs_rq);
s64 rust_helper_sched_fair_entity_lag_bound(struct cfs_rq *cfs_rq,
					    struct sched_entity *se);
bool rust_helper_sched_fair_entity_delay_zero(void);

#ifdef CONFIG_KUNIT

struct rust_sched_fair_entity_average_result {
	s64 delta;
	u64 zero_vruntime;
};

struct rust_sched_fair_entity_zero_result {
	s64 sum_w_vruntime;
	u64 zero_vruntime;
};

struct rust_sched_fair_entity_lag_result {
	s64 vlag;
	bool changed;
};

struct rust_sched_fair_entity_average_result
rust_sched_fair_entity_test_average_state(u64 sum_weight, s64 sum_w_vruntime,
					  bool has_current, u64 current_weight,
					  s64 current_key, u64 current_vruntime,
					  u64 zero_vruntime);
u64 rust_sched_fair_entity_test_average_weight(unsigned int sum_shift,
					       u64 weight);
struct rust_sched_fair_entity_zero_result
rust_sched_fair_entity_test_zero_state(u64 sum_weight, s64 sum_w_vruntime,
				       u64 zero_vruntime, s64 delta);
bool rust_sched_fair_entity_test_eligible_state(
	u64 sum_weight, s64 sum_w_vruntime, bool has_current,
	u64 current_weight, s64 current_key, u64 vruntime, u64 zero_vruntime);
struct rust_sched_fair_entity_lag_result
rust_sched_fair_entity_test_lag_state(u64 average_vruntime, u64 vruntime,
				      s64 limit, bool delayed, s64 old_vlag,
				      bool delay_zero);
void rust_sched_fair_entity_test_observe_all(void);
void rust_sched_fair_entity_test_reset(void);
unsigned int rust_sched_fair_entity_test_count(unsigned int stage);
unsigned int rust_sched_fair_entity_test_failure_count(void);
void rust_sched_fair_entity_test_fail_next(unsigned int stage);
bool rust_sched_fair_entity_test_should_fail(unsigned int stage);

#endif /* CONFIG_KUNIT */

#endif /* CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE */

#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK

#define RUST_SCHED_RT_WAKE_TTWU 0x08
#define RUST_SCHED_RT_WAKE_FORK 0x04

#define RUST_SCHED_RT_PICK_IDLE 0x01
#define RUST_SCHED_RT_PICK_DESCEND 0x02
#define RUST_SCHED_RT_PICK_TASK 0x04

#define RUST_SCHED_RT_STAGE_ENTRY 0
#define RUST_SCHED_RT_STAGE_WAKE_DEFAULT 1
#define RUST_SCHED_RT_STAGE_WAKE_SNAPSHOT 2
#define RUST_SCHED_RT_STAGE_WAKE_SEARCH 3
#define RUST_SCHED_RT_STAGE_WAKE_TARGET 4
#define RUST_SCHED_RT_STAGE_WAKE_COMPLETE 5
#define RUST_SCHED_RT_STAGE_PICK_ENTRY 6
#define RUST_SCHED_RT_STAGE_PICK_RUNNABLE 7
#define RUST_SCHED_RT_STAGE_PICK_ENTITY 8
#define RUST_SCHED_RT_STAGE_PICK_DESCEND 9
#define RUST_SCHED_RT_STAGE_PICK_TASK 10
#define RUST_SCHED_RT_STAGE_PICK_IDLE 11
#define RUST_SCHED_RT_STAGE_COMPLETE 12
#define RUST_SCHED_RT_STAGE_COUNT 13

struct rust_sched_rt_wakeup_state {
	struct task_struct *curr;
	bool donor_rt;
	int curr_nr_cpus_allowed;
	int donor_prio;
	int task_prio;
};

int select_task_rq_rt(struct task_struct *p, int cpu, int flags);
struct task_struct *pick_task_rt(struct rq *rq, struct rq_flags *rf);

struct rq *rust_helper_sched_rt_rq(int cpu);
void rust_helper_sched_rt_rcu_read_lock(void);
void rust_helper_sched_rt_rcu_read_unlock(void);
void rust_helper_sched_rt_wakeup_state(struct rq *rq, struct task_struct *p,
				       struct rust_sched_rt_wakeup_state *state);
bool rust_helper_sched_rt_task_fits(struct task_struct *p, int cpu);
int rust_helper_sched_rt_find_lowest_rq(struct task_struct *p);
int rust_helper_sched_rt_highest_prio(int cpu);
bool rust_helper_sched_rt_runnable(struct rq *rq);
struct sched_rt_entity *rust_helper_sched_rt_root_entity(struct rq *rq);
struct sched_rt_entity *
rust_helper_sched_rt_next_group_entity(struct sched_rt_entity *rt_se);
struct rt_rq *rust_helper_sched_rt_entity_group(struct sched_rt_entity *rt_se);
struct task_struct *
rust_helper_sched_rt_entity_task(struct sched_rt_entity *rt_se);

#ifdef CONFIG_KUNIT
bool rust_sched_rt_test_wake_search(bool wakeup, bool curr_present,
				    bool donor_rt, int curr_nr_cpus_allowed,
				    int donor_prio, int task_prio,
				    bool target_fits);
int rust_sched_rt_test_target(bool test, int target, bool target_fits,
			      int task_prio, int target_highest, int cpu);
unsigned int rust_sched_rt_test_pick_plan(bool runnable, bool entity,
					  bool group);
void rust_sched_rt_test_record(unsigned int stage);
void rust_sched_rt_test_reset(void);
unsigned int rust_sched_rt_test_count(unsigned int stage);
unsigned int rust_sched_rt_test_failure_count(void);
void rust_sched_rt_test_fail_next(unsigned int stage);
bool rust_sched_rt_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_RT_PLACE_PICK */

#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK

#define RUST_SCHED_DL_WAKE_TTWU 0x08

#define RUST_SCHED_DL_ADMISSION_REJECT 0
#define RUST_SCHED_DL_ADMISSION_ENTER 1
#define RUST_SCHED_DL_ADMISSION_CHANGE 2
#define RUST_SCHED_DL_ADMISSION_LEAVE 3

#define RUST_SCHED_DL_PICK_IDLE 0
#define RUST_SCHED_DL_PICK_TASK 1
#define RUST_SCHED_DL_PICK_RETRY 2

#define RUST_SCHED_DL_STAGE_ENTRY 0
#define RUST_SCHED_DL_STAGE_ADMISSION_EARLY 1
#define RUST_SCHED_DL_STAGE_ADMISSION_LOCKED 2
#define RUST_SCHED_DL_STAGE_ADMISSION_COMMIT 3
#define RUST_SCHED_DL_STAGE_ADMISSION_REJECT 4
#define RUST_SCHED_DL_STAGE_WAKE_SNAPSHOT 5
#define RUST_SCHED_DL_STAGE_WAKE_SEARCH 6
#define RUST_SCHED_DL_STAGE_WAKE_TARGET 7
#define RUST_SCHED_DL_STAGE_WAKE_COMPLETE 8
#define RUST_SCHED_DL_STAGE_PICK_ENTRY 9
#define RUST_SCHED_DL_STAGE_PICK_RUNNABLE 10
#define RUST_SCHED_DL_STAGE_PICK_ENTITY 11
#define RUST_SCHED_DL_STAGE_PICK_SERVER 12
#define RUST_SCHED_DL_STAGE_PICK_TASK 13
#define RUST_SCHED_DL_STAGE_PICK_RETRY 14
#define RUST_SCHED_DL_STAGE_COMPLETE 15
#define RUST_SCHED_DL_STAGE_COUNT 16

struct rust_sched_dl_admission {
	bool special;
	bool unchanged;
	bool policy_is_dl;
	bool task_has_dl;
	bool root_infinite;
	bool inactive_active;
	int cpu;
	int cpus;
	u64 old_bw;
	u64 new_bw;
	u64 root_total_bw;
	u64 root_capacity_bw;
	struct dl_bw *root_bw;
};

struct rust_sched_dl_wakeup_state {
	bool donor_is_dl;
	bool task_preempts_donor;
	bool asym_cpucap;
	bool task_fits;
	int curr_nr_cpus_allowed;
	int task_nr_cpus_allowed;
};

int sched_dl_overflow(struct task_struct *p, int policy,
		      const struct sched_attr *attr);
int select_task_rq_dl(struct task_struct *p, int cpu, int flags);
struct task_struct *pick_task_dl(struct rq *rq, struct rq_flags *rf);

void rust_helper_sched_dl_admission_snapshot(
	struct task_struct *p, int policy, const struct sched_attr *attr,
	struct rust_sched_dl_admission *state);
void rust_helper_sched_dl_admission_lock(struct task_struct *p,
					 struct rust_sched_dl_admission *state);
void rust_helper_sched_dl_admission_unlock(
	struct rust_sched_dl_admission *state);
void rust_helper_sched_dl_admission_sub(struct rust_sched_dl_admission *state,
					u64 bw);
void rust_helper_sched_dl_admission_add(struct rust_sched_dl_admission *state,
					u64 bw);
void rust_helper_sched_dl_change_utilization(struct task_struct *p, u64 new_bw);
struct rq *rust_helper_sched_dl_rq(int cpu);
void rust_helper_sched_dl_rcu_read_lock(void);
void rust_helper_sched_dl_rcu_read_unlock(void);
void rust_helper_sched_dl_wakeup_state(struct rq *rq, struct task_struct *p,
				       int cpu,
				       struct rust_sched_dl_wakeup_state *state);
int rust_helper_sched_dl_find_later_rq(struct task_struct *p);
bool rust_helper_sched_dl_target_earliest(struct task_struct *p, int cpu);
bool rust_helper_sched_dl_runnable(struct rq *rq);
struct sched_dl_entity *rust_helper_sched_dl_root_entity(struct rq *rq);
bool rust_helper_sched_dl_is_server(struct sched_dl_entity *dl_se);
struct task_struct *
rust_helper_sched_dl_server_pick(struct sched_dl_entity *dl_se,
				 struct rq_flags *rf);
void rust_helper_sched_dl_server_stop(struct sched_dl_entity *dl_se);
void rust_helper_sched_dl_set_server(struct rq *rq,
				     struct sched_dl_entity *dl_se);
struct task_struct *
rust_helper_sched_dl_entity_task(struct sched_dl_entity *dl_se);

#ifdef CONFIG_KUNIT
bool rust_sched_dl_test_overflow(bool infinite, u64 capacity, u64 total,
				 u64 old_bw, u64 new_bw);
unsigned int rust_sched_dl_test_admission(bool policy_dl, bool task_has_dl,
					  bool overflow);
bool rust_sched_dl_test_wake(bool donor_dl, bool curr_exclusive,
			     bool task_preempts, bool task_migratable,
			     bool asym_cpucap, bool task_fits);
unsigned int rust_sched_dl_test_pick(bool runnable, bool entity, bool server,
				     bool server_task);
void rust_sched_dl_test_record(unsigned int stage);
void rust_sched_dl_test_reset(void);
unsigned int rust_sched_dl_test_count(unsigned int stage);
unsigned int rust_sched_dl_test_failure_count(void);
void rust_sched_dl_test_fail_next(unsigned int stage);
bool rust_sched_dl_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_DL_ADMIT_PICK */

#ifdef CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE

#define RUST_SCHED_RT_DL_STAGE_ENTRY 0
#define RUST_SCHED_RT_DL_STAGE_RANGE 1
#define RUST_SCHED_RT_DL_STAGE_TASK_PRIORITY 2
#define RUST_SCHED_RT_DL_STAGE_POLICY 3
#define RUST_SCHED_RT_DL_STAGE_DEADLINE_DELTA 4
#define RUST_SCHED_RT_DL_STAGE_DEADLINE_COMPARE 5
#define RUST_SCHED_RT_DL_STAGE_RETURN 6
#define RUST_SCHED_RT_DL_STAGE_COMPLETE 7
#define RUST_SCHED_RT_DL_STAGE_COUNT 8

#ifdef CONFIG_KUNIT
void rust_sched_rt_dl_test_observe_all(void);
void rust_sched_rt_dl_test_reset(void);
unsigned int rust_sched_rt_dl_test_count(unsigned int stage);
unsigned int rust_sched_rt_dl_test_failure_count(void);
void rust_sched_rt_dl_test_fail_next(unsigned int stage);
bool rust_sched_rt_dl_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE */

#if defined(CONFIG_RUST_SCHED_PICK_NEXT_TASK) || \
	defined(CONFIG_RUST_SCHED_IDLE_STATE)
struct task_struct *pick_task_idle(struct rq *rq, struct rq_flags *rf);
#endif

#ifdef CONFIG_RUST_SCHED_PICK_NEXT_TASK

#define RUST_SCHED_PICK_ACTION_RESTART		0x01
#define RUST_SCHED_PICK_ACTION_IDLE		0x02
#define RUST_SCHED_PICK_ACTION_CONTINUE		0x04
#define RUST_SCHED_PICK_ACTION_TRANSITION	0x08

struct task_struct *rust_helper_sched_pick_task_fair(struct rq *rq,
						     struct rq_flags *rf);
#ifndef CONFIG_RUST_SCHED_PREV_BALANCE
void rust_helper_sched_pick_prev_balance(struct rq *rq,
					 struct rq_flags *rf);
#endif
void rust_helper_sched_pick_transition(struct rq *rq,
				       struct task_struct *prev,
				       struct task_struct *next);

struct task_struct *rust_sched_pick_next_task(struct rq *rq,
					      struct rq_flags *rf);

#ifdef CONFIG_KUNIT
bool rust_sched_pick_fast_counts_select(unsigned int nr_running,
					unsigned int cfs_h_nr_queued);
unsigned int rust_sched_pick_fast_result_select(bool retry, bool has_task);
unsigned int rust_sched_pick_class_result_select(bool retry, bool has_task);
#endif

#endif /* CONFIG_RUST_SCHED_PICK_NEXT_TASK */

#ifdef CONFIG_RUST_SCHED_CORE_PICK_TASK

#define RUST_SCHED_CORE_PICK_ACTION_RETURN	0x01
#define RUST_SCHED_CORE_PICK_ACTION_CONTINUE	0x02

struct task_struct *pick_task(struct rq *rq, struct rq_flags *rf);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_core_pick_result_select(bool retry, bool has_task);
#endif

#endif /* CONFIG_RUST_SCHED_CORE_PICK_TASK */

#ifdef CONFIG_RUST_SCHED_RT_GROUP_STATE

#define RUST_RTG_EXCEED_KEEP 0
#define RUST_RTG_EXCEED_THROTTLE 0x01
#define RUST_RTG_EXCEED_ZERO_RUNTIME 0x02
#define RUST_RTG_EXCEED_REQUEUE 0x04

#define RUST_RTG_STAGE_ENTRY 0
#define RUST_RTG_STAGE_START_DECISION 1
#define RUST_RTG_STAGE_START_COMMIT 2
#define RUST_RTG_STAGE_BALANCE_DECISION 3
#define RUST_RTG_STAGE_BALANCE_COMMIT 4
#define RUST_RTG_STAGE_PERIOD_ENTRY 5
#define RUST_RTG_STAGE_PERIOD_SKIP 6
#define RUST_RTG_STAGE_PERIOD_RUNTIME 7
#define RUST_RTG_STAGE_PERIOD_UNTHROTTLE 8
#define RUST_RTG_STAGE_PERIOD_ENQUEUE 9
#define RUST_RTG_STAGE_PERIOD_IDLE 10
#define RUST_RTG_STAGE_EXCEED_ENTRY 11
#define RUST_RTG_STAGE_EXCEED_THROTTLED 12
#define RUST_RTG_STAGE_EXCEED_BALANCE 13
#define RUST_RTG_STAGE_EXCEED_ZERO_RUNTIME 14
#define RUST_RTG_STAGE_EXCEED_COMMIT 15
#define RUST_RTG_STAGE_ACCOUNT_ENTRY 16
#define RUST_RTG_STAGE_SCHED_ENTRY 17
#define RUST_RTG_STAGE_SCHED_RUNTIME 18
#define RUST_RTG_STAGE_SCHED_TOTAL 19
#define RUST_RTG_STAGE_SCHED_CHILDREN 20
#define RUST_RTG_STAGE_CONFIG_ENTRY 21
#define RUST_RTG_STAGE_CONFIG_VALIDATE 22
#define RUST_RTG_STAGE_CONFIG_SCHEDULABLE 23
#define RUST_RTG_STAGE_CONFIG_COMMIT 24
#define RUST_RTG_STAGE_ATTACH_ENTRY 25
#define RUST_RTG_STAGE_ATTACH_DECISION 26
#define RUST_RTG_STAGE_COUNT 27

void do_start_rt_bandwidth(struct rt_bandwidth *rt_b);
void start_rt_bandwidth(struct rt_bandwidth *rt_b);
bool sched_rt_bandwidth_account(struct rt_rq *rt_rq);
void balance_runtime(struct rt_rq *rt_rq);
int do_sched_rt_period_timer(struct rt_bandwidth *rt_b, int overrun);
int sched_rt_runtime_exceeded(struct rt_rq *rt_rq);
int tg_rt_schedulable(struct task_group *tg, void *data);
int __rt_schedulable(struct task_group *tg, u64 period, u64 runtime);
int tg_set_rt_bandwidth(struct task_group *tg, u64 period, u64 runtime);
int sched_group_set_rt_runtime(struct task_group *tg, long rt_runtime_us);
long sched_group_rt_runtime(struct task_group *tg);
int sched_group_set_rt_period(struct task_group *tg, u64 rt_period_us);
long sched_group_rt_period(struct task_group *tg);
int sched_rt_can_attach(struct task_group *tg, struct task_struct *tsk);

bool rust_helper_rtg_enabled(void);
u64 rust_helper_rtg_max_runtime(void);
u64 rust_helper_rtg_bandwidth_period(struct rt_bandwidth *rt_b);
u64 rust_helper_rtg_bandwidth_runtime(struct rt_bandwidth *rt_b);
bool rust_helper_rtg_bandwidth_active(struct rt_bandwidth *rt_b);
void rust_helper_rtg_start_timer(struct rt_bandwidth *rt_b);
void rust_helper_rtg_lock(struct rt_bandwidth *rt_b);
void rust_helper_rtg_unlock(struct rt_bandwidth *rt_b);
bool rust_helper_rtg_share_enabled(void);
struct rt_bandwidth *rust_helper_rtg_bandwidth_of(struct rt_rq *rt_rq);
u64 rust_helper_rtg_rt_runtime(struct rt_rq *rt_rq);
void rust_helper_rtg_set_rt_runtime(struct rt_rq *rt_rq, u64 runtime);
u64 rust_helper_rtg_rt_time(struct rt_rq *rt_rq);
void rust_helper_rtg_set_rt_time(struct rt_rq *rt_rq, u64 time);
unsigned int rust_helper_rtg_rt_nr_running(struct rt_rq *rt_rq);
unsigned int rust_helper_rtg_rt_nr_boosted(struct rt_rq *rt_rq);
bool rust_helper_rtg_rt_throttled(struct rt_rq *rt_rq);
void rust_helper_rtg_set_rt_throttled(struct rt_rq *rt_rq, bool throttled);
void rust_helper_rtg_lock_runtime(struct rt_rq *rt_rq);
void rust_helper_rtg_unlock_runtime(struct rt_rq *rt_rq);
void rust_helper_rtg_balance_cycle(struct rt_rq *rt_rq);
const struct cpumask *rust_helper_rtg_period_span(struct rt_bandwidth *rt_b);
int rust_helper_rtg_cpumask_first(const struct cpumask *span);
int rust_helper_rtg_cpumask_next(int cpu, const struct cpumask *span);
struct rt_rq *rust_helper_rtg_period_rt_rq(struct rt_bandwidth *rt_b, int cpu);
struct rq *rust_helper_rtg_rq_of(struct rt_rq *rt_rq);
void rust_helper_rtg_rq_lock(struct rq *rq, struct rq_flags *rf);
void rust_helper_rtg_rq_unlock(struct rq *rq, struct rq_flags *rf);
void rust_helper_rtg_update_rq_clock(struct rq *rq);
bool rust_helper_rtg_curr_idle(struct rq *rq);
void rust_helper_rtg_cancel_skipupdate(struct rq *rq);
void rust_helper_rtg_enqueue_rq(struct rt_rq *rt_rq);
void rust_helper_rtg_dequeue_rq(struct rt_rq *rt_rq);
void rust_helper_rtg_printk_throttle(void);
bool rust_helper_rtg_timer_active(struct rt_bandwidth *rt_b);
bool rust_helper_rtg_tg_is_root(struct task_group *tg);
struct rt_bandwidth *rust_helper_rtg_tg_bandwidth(struct task_group *tg);
void rust_helper_rtg_constraints_lock(void);
void rust_helper_rtg_constraints_unlock(void);
int rust_helper_rtg_schedulable_walk(struct task_group *tg, void *data);
struct task_group *rust_helper_rtg_first_child(struct task_group *tg);
struct task_group *rust_helper_rtg_next_child(struct task_group *tg,
					      struct task_group *child);
u64 rust_helper_rtg_to_ratio(u64 period, u64 runtime);
u64 rust_helper_rtg_global_ratio(void);
bool rust_helper_rtg_tg_has_rt_tasks(struct task_group *tg);
void rust_helper_rtg_set_storage(struct task_group *tg, u64 period,
				 u64 runtime);
bool rust_helper_rtg_group_enabled(void);
bool rust_helper_rtg_task_is_rt(struct task_struct *task);

#ifdef CONFIG_KUNIT
struct rust_rtg_runtime_us_result {
	u64 runtime;
	u8 valid;
};

struct rust_rtg_runtime_us_result rust_rtg_test_runtime_us(s64 runtime_us);
bool rust_rtg_test_set_valid(bool root, u64 period, u64 runtime,
			     u64 max_runtime);
u32 rust_rtg_test_exceeded(bool throttled, bool boosted, u64 runtime,
			   u64 period, u64 time, u64 pool_runtime);
bool rust_rtg_test_balance(bool share, u64 time, u64 runtime);
bool rust_rtg_test_can_attach(bool group_enabled, bool rt_task,
			      u64 group_runtime);
void rust_rtg_test_observe_all(void);
void rust_rtg_test_reset(void);
unsigned int rust_rtg_test_count(unsigned int stage);
unsigned int rust_rtg_test_failure_count(void);
void rust_rtg_test_fail_next(unsigned int stage);
bool rust_rtg_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_RT_GROUP_STATE */

#ifdef CONFIG_RUST_SCHED_UCLAMP_STATE

#define RUST_UCLAMP_MIN 0
#define RUST_UCLAMP_MAX 1
#define RUST_UCLAMP_CNT 2
#define RUST_UCLAMP_CAPACITY_SCALE 1024
#define RUST_UCLAMP_BUCKETS CONFIG_UCLAMP_BUCKETS_COUNT
#define RUST_UCLAMP_ENQUEUE_DELAYED 0x20

#define RUST_UCLAMP_STAGE_VALIDATE_ENTRY 0
#define RUST_UCLAMP_STAGE_VALIDATE_RANGE 1
#define RUST_UCLAMP_STAGE_VALIDATE_ORDER 2
#define RUST_UCLAMP_STAGE_VALIDATE_ENABLE 3
#define RUST_UCLAMP_STAGE_REQUEST_RESET 4
#define RUST_UCLAMP_STAGE_REQUEST_SET 5
#define RUST_UCLAMP_STAGE_DEFAULT_ENTRY 6
#define RUST_UCLAMP_STAGE_DEFAULT_UPDATE 7
#define RUST_UCLAMP_STAGE_EFFECTIVE_RESTRICT 8
#define RUST_UCLAMP_STAGE_EFFECTIVE_DEFAULT 9
#define RUST_UCLAMP_STAGE_RQ_INC_ENTRY 10
#define RUST_UCLAMP_STAGE_RQ_INC_BUCKET 11
#define RUST_UCLAMP_STAGE_RQ_INC_AGGREGATE 12
#define RUST_UCLAMP_STAGE_RQ_DEC_ENTRY 13
#define RUST_UCLAMP_STAGE_RQ_DEC_INACTIVE 14
#define RUST_UCLAMP_STAGE_RQ_DEC_RELEASE 15
#define RUST_UCLAMP_STAGE_RQ_DEC_REFRESH 16
#define RUST_UCLAMP_STAGE_RQ_OUTER 17
#define RUST_UCLAMP_STAGE_ACTIVE_REINC 18
#define RUST_UCLAMP_STAGE_FORK_RESET 19
#define RUST_UCLAMP_STAGE_INIT_RQ 20
#define RUST_UCLAMP_STAGE_INIT_TASK 21
#define RUST_UCLAMP_STAGE_INIT_DEFAULT 22
#define RUST_UCLAMP_STAGE_GROUP_EFFECTIVE 23
#define RUST_UCLAMP_STAGE_GROUP_ACTIVE 24
#define RUST_UCLAMP_STAGE_GROUP_ALLOC 25
#define RUST_UCLAMP_STAGE_COUNT 26

int uclamp_validate(struct task_struct *p, const struct sched_attr *attr);
bool uclamp_reset(const struct sched_attr *attr, unsigned int clamp_id,
		  struct uclamp_se *uc_se);
void __setscheduler_uclamp(struct task_struct *p,
			   const struct sched_attr *attr);
unsigned int uclamp_idle_value(struct rq *rq, unsigned int clamp_id,
			       unsigned int clamp_value);
unsigned int uclamp_rq_max_value(struct rq *rq, unsigned int clamp_id,
				 unsigned int clamp_value);
void __uclamp_update_util_min_rt_default(struct task_struct *p);
void uclamp_update_util_min_rt_default(struct task_struct *p);
unsigned long uclamp_eff_value(struct task_struct *p, unsigned int clamp_id);
void uclamp_rq_inc_id(struct rq *rq, struct task_struct *p,
		      unsigned int clamp_id);
void uclamp_rq_dec_id(struct rq *rq, struct task_struct *p,
		      unsigned int clamp_id);
void uclamp_rq_inc(struct rq *rq, struct task_struct *p, int flags);
void uclamp_rq_dec(struct rq *rq, struct task_struct *p);
void uclamp_rq_reinc_id(struct rq *rq, struct task_struct *p,
			unsigned int clamp_id);
void uclamp_update_active(struct task_struct *p);
void uclamp_fork(struct task_struct *p);
void uclamp_post_fork(struct task_struct *p);
void init_uclamp_rq(struct rq *rq);
void init_uclamp(void);

#ifdef CONFIG_UCLAMP_TASK_GROUP
void uclamp_update_active_tasks(struct cgroup_subsys_state *css);
void cpu_util_update_eff(struct cgroup_subsys_state *css);
void alloc_uclamp_sched_group(struct task_group *tg, struct task_group *parent);
#endif

unsigned int rust_helper_uclamp_attr_flags(const struct sched_attr *attr);
int rust_helper_uclamp_attr_min(const struct sched_attr *attr);
int rust_helper_uclamp_attr_max(const struct sched_attr *attr);
struct uclamp_se *rust_helper_uclamp_task_req(struct task_struct *task,
					      unsigned int clamp_id);
struct uclamp_se *rust_helper_uclamp_task_eff(struct task_struct *task,
					      unsigned int clamp_id);
struct uclamp_se *rust_helper_uclamp_tg_req(struct task_group *tg,
					    unsigned int clamp_id);
struct uclamp_se *rust_helper_uclamp_tg_eff(struct task_group *tg,
					    unsigned int clamp_id);
struct uclamp_se *rust_helper_uclamp_tg_parent_eff(struct task_group *tg,
						   unsigned int clamp_id);
unsigned int rust_helper_uclamp_se_value(const struct uclamp_se *uc_se);
unsigned int rust_helper_uclamp_se_bucket(const struct uclamp_se *uc_se);
bool rust_helper_uclamp_se_active(const struct uclamp_se *uc_se);
bool rust_helper_uclamp_se_user_defined(const struct uclamp_se *uc_se);
void rust_helper_uclamp_se_set(struct uclamp_se *uc_se, unsigned int value,
			       bool user_defined);
void rust_helper_uclamp_se_set_value(struct uclamp_se *uc_se,
				     unsigned int value);
void rust_helper_uclamp_se_set_active(struct uclamp_se *uc_se, bool active);
bool rust_helper_uclamp_used(void);
void rust_helper_uclamp_enable(void);
bool rust_helper_uclamp_class_enabled(struct task_struct *task);
bool rust_helper_uclamp_task_delayed(struct task_struct *task);
bool rust_helper_uclamp_reset_on_fork(struct task_struct *task);
bool rust_helper_uclamp_task_is_rt(struct task_struct *task);
struct task_group *rust_helper_uclamp_task_group(struct task_struct *task);
bool rust_helper_uclamp_group_is_autogroup(struct task_group *tg);
bool rust_helper_uclamp_group_is_root(struct task_group *tg);
unsigned int rust_helper_uclamp_default_value(unsigned int clamp_id);
void rust_helper_uclamp_set_default(unsigned int clamp_id, unsigned int value);
unsigned int rust_helper_uclamp_min_rt_default(void);
unsigned int rust_helper_uclamp_rq_value(struct rq *rq, unsigned int clamp_id);
void rust_helper_uclamp_rq_set_value(struct rq *rq, unsigned int clamp_id,
				     unsigned int value);
bool rust_helper_uclamp_rq_is_idle(struct rq *rq);
void rust_helper_uclamp_set_rq_idle(struct rq *rq, bool idle);
unsigned int rust_helper_uclamp_bucket_tasks(struct rq *rq,
					     unsigned int clamp_id,
					     unsigned int bucket_id);
void rust_helper_uclamp_bucket_set_tasks(struct rq *rq, unsigned int clamp_id,
					 unsigned int bucket_id,
					 unsigned int tasks);
unsigned int rust_helper_uclamp_bucket_value(struct rq *rq,
					     unsigned int clamp_id,
					     unsigned int bucket_id);
void rust_helper_uclamp_bucket_set_value(struct rq *rq, unsigned int clamp_id,
					 unsigned int bucket_id,
					 unsigned int value);
void rust_helper_uclamp_assert_rq_held(struct rq *rq);
void rust_helper_uclamp_assert_pi_lock(struct task_struct *task);
void rust_helper_uclamp_warn_empty_bucket(void);
void rust_helper_uclamp_warn_bucket_above_rq(void);
struct rq *rust_helper_uclamp_task_rq_lock(struct task_struct *task,
					   struct rq_flags *rf);
void rust_helper_uclamp_task_rq_unlock(struct rq *rq, struct task_struct *task,
				       struct rq_flags *rf);
int rust_helper_uclamp_cpumask_first(void);
int rust_helper_uclamp_cpumask_next(int cpu);
struct rq *rust_helper_uclamp_rq_of_cpu(int cpu);
struct task_struct *rust_helper_uclamp_init_task(void);
#ifdef CONFIG_UCLAMP_TASK_GROUP
struct cgroup_subsys_state *rust_helper_uclamp_root_css(void);
struct task_group *
rust_helper_uclamp_tg_of_css(struct cgroup_subsys_state *css);
struct cgroup_subsys_state *
rust_helper_uclamp_css_first_descendant(struct cgroup_subsys_state *css);
struct cgroup_subsys_state *
rust_helper_uclamp_css_next_descendant(struct cgroup_subsys_state *css,
				       struct cgroup_subsys_state *top);
struct cgroup_subsys_state *
rust_helper_uclamp_css_rightmost_descendant(struct cgroup_subsys_state *css);
void rust_helper_uclamp_group_assert_locked(void);
void rust_helper_uclamp_active_tasks_walk(struct cgroup_subsys_state *css);
#endif

#ifdef CONFIG_KUNIT
struct rust_uclamp_effective_result {
	unsigned int value;
	unsigned int bucket_id;
	bool user_defined;
};

struct rust_uclamp_bucket_result {
	unsigned int value;
	unsigned int bucket_tasks;
	unsigned int bucket_value;
	bool idle;
};

int rust_uclamp_test_validate(int util_min, int util_max, unsigned int flags,
			      int attr_min, int attr_max);
bool rust_uclamp_test_reset(unsigned int flags, unsigned int clamp_id,
			    bool user_defined, int attr_value);
unsigned int rust_uclamp_test_request(unsigned int clamp_id, bool rt,
				      bool reset, unsigned int current_value,
				      int attr_value);
struct rust_uclamp_effective_result
rust_uclamp_test_effective(unsigned int value, bool user_defined,
			   bool group_restricts, unsigned int tg_min,
			   unsigned int tg_max, unsigned int default_max);
struct rust_uclamp_bucket_result
rust_uclamp_test_bucket_add(unsigned int clamp_id, bool idle,
			    unsigned int tasks, unsigned int bucket_value,
			    unsigned int rq_value, unsigned int task_value);
/* clang-format off */
struct rust_uclamp_bucket_result
rust_uclamp_test_bucket_remove(unsigned int clamp_id, unsigned int tasks,
			       unsigned int bucket_value, unsigned int rq_value,
			       unsigned int task_value,
			       unsigned int next_bucket_tasks,
			       unsigned int next_bucket_value);
/* clang-format on */
void rust_uclamp_test_enable(void);
void rust_uclamp_test_observe_all(void);
void rust_uclamp_test_reset_counters(void);
unsigned int rust_uclamp_test_count(unsigned int stage);
unsigned int rust_uclamp_test_failure_count(void);
void rust_uclamp_test_fail_next(unsigned int stage);
bool rust_uclamp_test_should_fail(unsigned int stage);
#endif

#endif /* CONFIG_RUST_SCHED_UCLAMP_STATE */

#endif /* _LINUX_SCHED_RUST_H */
