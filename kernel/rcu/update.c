// SPDX-License-Identifier: GPL-2.0+
/*
 * Read-Copy Update mechanism for mutual exclusion
 *
 * Copyright IBM Corporation, 2001
 *
 * Authors: Dipankar Sarma <dipankar@in.ibm.com>
 *	    Manfred Spraul <manfred@colorfullife.com>
 *
 * Based on the original work by Paul McKenney <paulmck@linux.ibm.com>
 * and inputs from Rusty Russell, Andrea Arcangeli and Andi Kleen.
 * Papers:
 * http://www.rdrop.com/users/paulmck/paper/rclockpdcsproof.pdf
 * http://lse.sourceforge.net/locking/rclock_OLS.2001.05.01c.sc.pdf (OLS2001)
 *
 * For detailed explanation of Read-Copy Update mechanism see -
 *		http://lse.sourceforge.net/locking/rcupdate.html
 *
 */
#include <linux/types.h>
#include <linux/kernel.h>
#include <linux/init.h>
#include <linux/spinlock.h>
#include <linux/smp.h>
#include <linux/interrupt.h>
#include <linux/sched/signal.h>
#include <linux/sched/debug.h>
#include <linux/torture.h>
#include <linux/atomic.h>
#include <linux/bitops.h>
#include <linux/percpu.h>
#include <linux/notifier.h>
#include <linux/cpu.h>
#include <linux/mutex.h>
#include <linux/export.h>
#include <linux/hardirq.h>
#include <linux/delay.h>
#include <linux/moduleparam.h>
#include <linux/kthread.h>
#include <linux/tick.h>
#include <linux/rcupdate_wait.h>
#include <linux/rcuwait.h>
#include <linux/sched/isolation.h>
#include <linux/kprobes.h>
#include <linux/slab.h>
#include <linux/irq_work.h>
#include <linux/rcupdate_trace.h>

#define CREATE_TRACE_POINTS

#include "rcu.h"

#ifdef MODULE_PARAM_PREFIX
#undef MODULE_PARAM_PREFIX
#endif
#define MODULE_PARAM_PREFIX "rcupdate."

#ifndef CONFIG_TINY_RCU
module_param(rcu_expedited, int, 0444);
module_param(rcu_normal, int, 0444);
static int rcu_normal_after_boot = IS_ENABLED(CONFIG_PREEMPT_RT);
#if !defined(CONFIG_PREEMPT_RT) || defined(CONFIG_NO_HZ_FULL)
module_param(rcu_normal_after_boot, int, 0444);
#endif
#endif /* #ifndef CONFIG_TINY_RCU */

#ifdef CONFIG_DEBUG_LOCK_ALLOC
/**
 * rcu_read_lock_held_common() - might we be in RCU-sched read-side critical section?
 * @ret:	Best guess answer if lockdep cannot be relied on
 *
 * Returns true if lockdep must be ignored, in which case ``*ret`` contains
 * the best guess described below.  Otherwise returns false, in which
 * case ``*ret`` tells the caller nothing and the caller should instead
 * consult lockdep.
 *
 * If CONFIG_DEBUG_LOCK_ALLOC is selected, set ``*ret`` to nonzero iff in an
 * RCU-sched read-side critical section.  In absence of
 * CONFIG_DEBUG_LOCK_ALLOC, this assumes we are in an RCU-sched read-side
 * critical section unless it can prove otherwise.  Note that disabling
 * of preemption (including disabling irqs) counts as an RCU-sched
 * read-side critical section.  This is useful for debug checks in functions
 * that required that they be called within an RCU-sched read-side
 * critical section.
 *
 * Check debug_lockdep_rcu_enabled() to prevent false positives during boot
 * and while lockdep is disabled.
 *
 * Note that if the CPU is in the idle loop from an RCU point of view (ie:
 * that we are in the section between ct_idle_enter() and ct_idle_exit())
 * then rcu_read_lock_held() sets ``*ret`` to false even if the CPU did an
 * rcu_read_lock().  The reason for this is that RCU ignores CPUs that are
 * in such a section, considering these as in extended quiescent state,
 * so such a CPU is effectively never in an RCU read-side critical section
 * regardless of what RCU primitives it invokes.  This state of affairs is
 * required --- we need to keep an RCU-free window in idle where the CPU may
 * possibly enter into low power mode. This way we can notice an extended
 * quiescent state to other CPUs that started a grace period. Otherwise
 * we would delay any grace period as long as we run in the idle task.
 *
 * Similarly, we avoid claiming an RCU read lock held if the current
 * CPU is offline.
 */
static bool rcu_read_lock_held_common(bool *ret)
{
	if (!debug_lockdep_rcu_enabled()) {
		*ret = true;
		return true;
	}
	if (!rcu_is_watching()) {
		*ret = false;
		return true;
	}
	if (!rcu_lockdep_current_cpu_online()) {
		*ret = false;
		return true;
	}
	return false;
}

int notrace rcu_read_lock_sched_held(void)
{
	bool ret;

	if (rcu_read_lock_held_common(&ret))
		return ret;
	return lock_is_held(&rcu_sched_lock_map) || !preemptible();
}
EXPORT_SYMBOL(rcu_read_lock_sched_held);
#endif

#ifndef CONFIG_TINY_RCU

/*
 * Should expedited grace-period primitives always fall back to their
 * non-expedited counterparts?  Intended for use within RCU.  Note
 * that if the user specifies both rcu_expedited and rcu_normal, then
 * rcu_normal wins.  (Except during the time period during boot from
 * when the first task is spawned until the rcu_set_runtime_mode()
 * core_initcall() is invoked, at which point everything is expedited.)
 */
bool rcu_gp_is_normal(void)
{
	return READ_ONCE(rcu_normal) &&
	       rcu_scheduler_active != RCU_SCHEDULER_INIT;
}
EXPORT_SYMBOL_GPL(rcu_gp_is_normal);

static atomic_t rcu_async_hurry_nesting = ATOMIC_INIT(1);
/*
 * Should call_rcu() callbacks be processed with urgency or are
 * they OK being executed with arbitrary delays?
 */
bool rcu_async_should_hurry(void)
{
	return !IS_ENABLED(CONFIG_RCU_LAZY) ||
	       atomic_read(&rcu_async_hurry_nesting);
}
EXPORT_SYMBOL_GPL(rcu_async_should_hurry);

/**
 * rcu_async_hurry - Make future async RCU callbacks not lazy.
 *
 * After a call to this function, future calls to call_rcu()
 * will be processed in a timely fashion.
 */
void rcu_async_hurry(void)
{
	if (IS_ENABLED(CONFIG_RCU_LAZY))
		atomic_inc(&rcu_async_hurry_nesting);
}
EXPORT_SYMBOL_GPL(rcu_async_hurry);

/**
 * rcu_async_relax - Make future async RCU callbacks lazy.
 *
 * After a call to this function, future calls to call_rcu()
 * will be processed in a lazy fashion.
 */
void rcu_async_relax(void)
{
	if (IS_ENABLED(CONFIG_RCU_LAZY))
		atomic_dec(&rcu_async_hurry_nesting);
}
EXPORT_SYMBOL_GPL(rcu_async_relax);

static atomic_t rcu_expedited_nesting = ATOMIC_INIT(1);
/*
 * Should normal grace-period primitives be expedited?  Intended for
 * use within RCU.  Note that this function takes the rcu_expedited
 * sysfs/boot variable and rcu_scheduler_active into account as well
 * as the rcu_expedite_gp() nesting.  So looping on rcu_unexpedite_gp()
 * until rcu_gp_is_expedited() returns false is a -really- bad idea.
 */
bool rcu_gp_is_expedited(void)
{
	return rcu_expedited || atomic_read(&rcu_expedited_nesting);
}
EXPORT_SYMBOL_GPL(rcu_gp_is_expedited);

/**
 * rcu_expedite_gp - Expedite future RCU grace periods
 *
 * After a call to this function, future calls to synchronize_rcu() and
 * friends act as the corresponding synchronize_rcu_expedited() function
 * had instead been called.
 */
void rcu_expedite_gp(void)
{
	atomic_inc(&rcu_expedited_nesting);
}
EXPORT_SYMBOL_GPL(rcu_expedite_gp);

/**
 * rcu_unexpedite_gp - Cancel prior rcu_expedite_gp() invocation
 *
 * Undo a prior call to rcu_expedite_gp().  If all prior calls to
 * rcu_expedite_gp() are undone by a subsequent call to rcu_unexpedite_gp(),
 * and if the rcu_expedited sysfs/boot parameter is not set, then all
 * subsequent calls to synchronize_rcu() and friends will return to
 * their normal non-expedited behavior.
 */
void rcu_unexpedite_gp(void)
{
	atomic_dec(&rcu_expedited_nesting);
}
EXPORT_SYMBOL_GPL(rcu_unexpedite_gp);

static bool rcu_boot_ended __read_mostly;

/*
 * Inform RCU of the end of the in-kernel boot sequence.
 */
void rcu_end_inkernel_boot(void)
{
	rcu_unexpedite_gp();
	rcu_async_relax();
	if (rcu_normal_after_boot)
		WRITE_ONCE(rcu_normal, 1);
	rcu_boot_ended = true;
}

/*
 * Let rcutorture know when it is OK to turn it up to eleven.
 */
bool rcu_inkernel_boot_has_ended(void)
{
	return rcu_boot_ended;
}
EXPORT_SYMBOL_GPL(rcu_inkernel_boot_has_ended);

#endif /* #ifndef CONFIG_TINY_RCU */

/*
 * Test each non-SRCU synchronous grace-period wait API.  This is
 * useful just after a change in mode for these primitives, and
 * during early boot.
 */
void rcu_test_sync_prims(void)
{
	if (!IS_ENABLED(CONFIG_PROVE_RCU))
		return;
	pr_info("Running RCU synchronous self tests\n");
	synchronize_rcu();
	synchronize_rcu_expedited();
}

#if !defined(CONFIG_TINY_RCU)

/*
 * Switch to run-time mode once RCU has fully initialized.
 */
static int __init rcu_set_runtime_mode(void)
{
	rcu_test_sync_prims();
	rcu_scheduler_active = RCU_SCHEDULER_RUNNING;
	kfree_rcu_scheduler_running();
	rcu_test_sync_prims();
	return 0;
}
core_initcall(rcu_set_runtime_mode);

#endif /* #if !defined(CONFIG_TINY_RCU) */

#ifdef CONFIG_DEBUG_LOCK_ALLOC
static struct lock_class_key rcu_lock_key;
struct lockdep_map rcu_lock_map = {
	.name = "rcu_read_lock",
	.key = &rcu_lock_key,
	.wait_type_outer = LD_WAIT_FREE,
	.wait_type_inner = LD_WAIT_CONFIG, /* PREEMPT_RT implies PREEMPT_RCU */
};
EXPORT_SYMBOL_GPL(rcu_lock_map);

static struct lock_class_key rcu_bh_lock_key;
struct lockdep_map rcu_bh_lock_map = {
	.name = "rcu_read_lock_bh",
	.key = &rcu_bh_lock_key,
	.wait_type_outer = LD_WAIT_FREE,
	.wait_type_inner = LD_WAIT_CONFIG, /* PREEMPT_RT makes BH preemptible. */
};
EXPORT_SYMBOL_GPL(rcu_bh_lock_map);

static struct lock_class_key rcu_sched_lock_key;
struct lockdep_map rcu_sched_lock_map = {
	.name = "rcu_read_lock_sched",
	.key = &rcu_sched_lock_key,
	.wait_type_outer = LD_WAIT_FREE,
	.wait_type_inner = LD_WAIT_SPIN,
};
EXPORT_SYMBOL_GPL(rcu_sched_lock_map);

// Tell lockdep when RCU callbacks are being invoked.
static struct lock_class_key rcu_callback_key;
struct lockdep_map rcu_callback_map =
	STATIC_LOCKDEP_MAP_INIT("rcu_callback", &rcu_callback_key);
EXPORT_SYMBOL_GPL(rcu_callback_map);

noinstr int notrace debug_lockdep_rcu_enabled(void)
{
	return rcu_scheduler_active != RCU_SCHEDULER_INACTIVE && READ_ONCE(debug_locks) &&
	       current->lockdep_recursion == 0;
}
EXPORT_SYMBOL_GPL(debug_lockdep_rcu_enabled);

/**
 * rcu_read_lock_held() - might we be in RCU read-side critical section?
 *
 * If CONFIG_DEBUG_LOCK_ALLOC is selected, returns nonzero iff in an RCU
 * read-side critical section.  In absence of CONFIG_DEBUG_LOCK_ALLOC,
 * this assumes we are in an RCU read-side critical section unless it can
 * prove otherwise.  This is useful for debug checks in functions that
 * require that they be called within an RCU read-side critical section.
 *
 * Checks debug_lockdep_rcu_enabled() to prevent false positives during boot
 * and while lockdep is disabled.
 *
 * Note that rcu_read_lock() and the matching rcu_read_unlock() must
 * occur in the same context, for example, it is illegal to invoke
 * rcu_read_unlock() in process context if the matching rcu_read_lock()
 * was invoked from within an irq handler.
 *
 * Note that rcu_read_lock() is disallowed if the CPU is either idle or
 * offline from an RCU perspective, so check for those as well.
 */
int notrace rcu_read_lock_held(void)
{
	bool ret;

	if (rcu_read_lock_held_common(&ret))
		return ret;
	return lock_is_held(&rcu_lock_map);
}
EXPORT_SYMBOL_GPL(rcu_read_lock_held);

/**
 * rcu_read_lock_bh_held() - might we be in RCU-bh read-side critical section?
 *
 * Check for bottom half being disabled, which covers both the
 * CONFIG_PROVE_RCU and not cases.  Note that if someone uses
 * rcu_read_lock_bh(), but then later enables BH, lockdep (if enabled)
 * will show the situation.  This is useful for debug checks in functions
 * that require that they be called within an RCU read-side critical
 * section.
 *
 * Check debug_lockdep_rcu_enabled() to prevent false positives during boot.
 *
 * Note that rcu_read_lock_bh() is disallowed if the CPU is either idle or
 * offline from an RCU perspective, so check for those as well.
 */
int notrace rcu_read_lock_bh_held(void)
{
	bool ret;

	if (rcu_read_lock_held_common(&ret))
		return ret;
	return in_softirq() || irqs_disabled();
}
EXPORT_SYMBOL_GPL(rcu_read_lock_bh_held);

int notrace rcu_read_lock_any_held(void)
{
	bool ret;

	if (rcu_read_lock_held_common(&ret))
		return ret;
	if (lock_is_held(&rcu_lock_map) ||
	    lock_is_held(&rcu_bh_lock_map) ||
	    lock_is_held(&rcu_sched_lock_map))
		return 1;
	return !preemptible();
}
EXPORT_SYMBOL_GPL(rcu_read_lock_any_held);

#endif /* #ifdef CONFIG_DEBUG_LOCK_ALLOC */

/**
 * wakeme_after_rcu() - Callback function to awaken a task after grace period
 * @head: Pointer to rcu_head member within rcu_synchronize structure
 *
 * Awaken the corresponding task now that a grace period has elapsed.
 */
void wakeme_after_rcu(struct rcu_head *head)
{
	struct rcu_synchronize *rcu;

	rcu = container_of(head, struct rcu_synchronize, head);
	complete(&rcu->completion);
}
EXPORT_SYMBOL_GPL(wakeme_after_rcu);

void __wait_rcu_gp(bool checktiny, unsigned int state, int n, call_rcu_func_t *crcu_array,
		   struct rcu_synchronize *rs_array)
{
	int i;
	int j;

	/* Initialize and register callbacks for each crcu_array element. */
	for (i = 0; i < n; i++) {
		if (checktiny &&
		    (crcu_array[i] == call_rcu)) {
			might_sleep();
			continue;
		}
		for (j = 0; j < i; j++)
			if (crcu_array[j] == crcu_array[i])
				break;
		if (j == i) {
			init_rcu_head_on_stack(&rs_array[i].head);
			init_completion(&rs_array[i].completion);
			(crcu_array[i])(&rs_array[i].head, wakeme_after_rcu);
		}
	}

	/* Wait for all callbacks to be invoked. */
	for (i = 0; i < n; i++) {
		if (checktiny &&
		    (crcu_array[i] == call_rcu))
			continue;
		for (j = 0; j < i; j++)
			if (crcu_array[j] == crcu_array[i])
				break;
		if (j == i) {
			wait_for_completion_state(&rs_array[i].completion, state);
			destroy_rcu_head_on_stack(&rs_array[i].head);
		}
	}
}
EXPORT_SYMBOL_GPL(__wait_rcu_gp);

#ifndef CONFIG_RUST_RCUWAIT
void finish_rcuwait(struct rcuwait *w)
{
	rcu_assign_pointer(w->task, NULL);
	__set_current_state(TASK_RUNNING);
}
#endif /* !CONFIG_RUST_RCUWAIT */
EXPORT_SYMBOL_GPL(finish_rcuwait);

#ifdef CONFIG_DEBUG_OBJECTS_RCU_HEAD
void init_rcu_head(struct rcu_head *head)
{
	debug_object_init(head, &rcuhead_debug_descr);
}
EXPORT_SYMBOL_GPL(init_rcu_head);

void destroy_rcu_head(struct rcu_head *head)
{
	debug_object_free(head, &rcuhead_debug_descr);
}
EXPORT_SYMBOL_GPL(destroy_rcu_head);

static bool rcuhead_is_static_object(void *addr)
{
	return true;
}

/**
 * init_rcu_head_on_stack() - initialize on-stack rcu_head for debugobjects
 * @head: pointer to rcu_head structure to be initialized
 *
 * This function informs debugobjects of a new rcu_head structure that
 * has been allocated as an auto variable on the stack.  This function
 * is not required for rcu_head structures that are statically defined or
 * that are dynamically allocated on the heap.  This function has no
 * effect for !CONFIG_DEBUG_OBJECTS_RCU_HEAD kernel builds.
 */
void init_rcu_head_on_stack(struct rcu_head *head)
{
	debug_object_init_on_stack(head, &rcuhead_debug_descr);
}
EXPORT_SYMBOL_GPL(init_rcu_head_on_stack);

/**
 * destroy_rcu_head_on_stack() - destroy on-stack rcu_head for debugobjects
 * @head: pointer to rcu_head structure to be initialized
 *
 * This function informs debugobjects that an on-stack rcu_head structure
 * is about to go out of scope.  As with init_rcu_head_on_stack(), this
 * function is not required for rcu_head structures that are statically
 * defined or that are dynamically allocated on the heap.  Also as with
 * init_rcu_head_on_stack(), this function has no effect for
 * !CONFIG_DEBUG_OBJECTS_RCU_HEAD kernel builds.
 */
void destroy_rcu_head_on_stack(struct rcu_head *head)
{
	debug_object_free(head, &rcuhead_debug_descr);
}
EXPORT_SYMBOL_GPL(destroy_rcu_head_on_stack);

const struct debug_obj_descr rcuhead_debug_descr = {
	.name = "rcu_head",
	.is_static_object = rcuhead_is_static_object,
};
EXPORT_SYMBOL_GPL(rcuhead_debug_descr);
#endif /* #ifdef CONFIG_DEBUG_OBJECTS_RCU_HEAD */

#if defined(CONFIG_TREE_RCU) || defined(CONFIG_RCU_TRACE)
void do_trace_rcu_torture_read(const char *rcutorturename, struct rcu_head *rhp,
			       unsigned long secs,
			       unsigned long c_old, unsigned long c)
{
	trace_rcu_torture_read(rcutorturename, rhp, secs, c_old, c);
}
EXPORT_SYMBOL_GPL(do_trace_rcu_torture_read);
#else
#define do_trace_rcu_torture_read(rcutorturename, rhp, secs, c_old, c) \
	do { } while (0)
#endif

#if IS_ENABLED(CONFIG_RCU_TORTURE_TEST) || IS_MODULE(CONFIG_RCU_TORTURE_TEST) || IS_ENABLED(CONFIG_LOCK_TORTURE_TEST) || IS_MODULE(CONFIG_LOCK_TORTURE_TEST)
/* Get rcutorture access to sched_setaffinity(). */
long torture_sched_setaffinity(pid_t pid, const struct cpumask *in_mask, bool dowarn)
{
	int ret;

	ret = sched_setaffinity(pid, in_mask);
	WARN_ONCE(dowarn && ret, "%s: sched_setaffinity(%d) returned %d\n", __func__, pid, ret);
	return ret;
}
EXPORT_SYMBOL_GPL(torture_sched_setaffinity);
#endif

#if IS_ENABLED(CONFIG_TRIVIAL_PREEMPT_RCU)
// Trivial and stupid grace-period wait.  Defined here so that lockdep
// kernels can find tasklist_lock.
void synchronize_rcu_trivial_preempt(void)
{
	struct task_struct *g;
	struct task_struct *t;

	smp_mb(); // Order prior accesses before grace-period start.
	rcu_read_lock(); // Protect task list.
	for_each_process_thread(g, t) {
		if (t == current)
			continue;  // Don't deadlock on ourselves!
		// Order later rcu_read_lock() on other tasks after QS.
		while (smp_load_acquire(&t->rcu_trivial_preempt_nesting))
			continue;
	}
	rcu_read_unlock();
}
EXPORT_SYMBOL_GPL(synchronize_rcu_trivial_preempt);
#endif // #if IS_ENABLED(CONFIG_TRIVIAL_PREEMPT_RCU)

int rcu_cpu_stall_notifiers __read_mostly; // !0 = provide stall notifiers (rarely useful)
EXPORT_SYMBOL_GPL(rcu_cpu_stall_notifiers);

#ifdef CONFIG_RCU_STALL_COMMON
int rcu_cpu_stall_ftrace_dump __read_mostly;
module_param(rcu_cpu_stall_ftrace_dump, int, 0644);
#ifdef CONFIG_RCU_CPU_STALL_NOTIFIER
module_param(rcu_cpu_stall_notifiers, int, 0444);
#endif // #ifdef CONFIG_RCU_CPU_STALL_NOTIFIER
int rcu_cpu_stall_suppress __read_mostly; // !0 = suppress stall warnings.
EXPORT_SYMBOL_GPL(rcu_cpu_stall_suppress);
module_param(rcu_cpu_stall_suppress, int, 0644);
int rcu_cpu_stall_timeout __read_mostly = CONFIG_RCU_CPU_STALL_TIMEOUT;
module_param(rcu_cpu_stall_timeout, int, 0644);
int rcu_exp_cpu_stall_timeout __read_mostly = CONFIG_RCU_EXP_CPU_STALL_TIMEOUT;
module_param(rcu_exp_cpu_stall_timeout, int, 0644);
int rcu_cpu_stall_cputime __read_mostly = IS_ENABLED(CONFIG_RCU_CPU_STALL_CPUTIME);
module_param(rcu_cpu_stall_cputime, int, 0644);
bool rcu_exp_stall_task_details __read_mostly;
module_param(rcu_exp_stall_task_details, bool, 0644);
#endif /* #ifdef CONFIG_RCU_STALL_COMMON */

// Suppress boot-time RCU CPU stall warnings and rcutorture writer stall
// warnings.  Also used by rcutorture even if stall warnings are excluded.
int rcu_cpu_stall_suppress_at_boot __read_mostly; // !0 = suppress boot stalls.
EXPORT_SYMBOL_GPL(rcu_cpu_stall_suppress_at_boot);
module_param(rcu_cpu_stall_suppress_at_boot, int, 0444);

/**
 * get_completed_synchronize_rcu - Return a pre-completed polled state cookie
 *
 * Returns a value that will always be treated by functions like
 * poll_state_synchronize_rcu() as a cookie whose grace period has already
 * completed.
 */
unsigned long get_completed_synchronize_rcu(void)
{
	return RCU_GET_STATE_COMPLETED;
}
EXPORT_SYMBOL_GPL(get_completed_synchronize_rcu);

#ifdef CONFIG_PROVE_RCU

/*
 * Early boot self test parameters.
 */
static bool rcu_self_test;
module_param(rcu_self_test, bool, 0444);

static int rcu_self_test_counter;

static void test_callback(struct rcu_head *r)
{
	rcu_self_test_counter++;
	pr_info("RCU test callback executed %d\n", rcu_self_test_counter);
}

DEFINE_STATIC_SRCU(early_srcu);
static unsigned long early_srcu_cookie;

struct early_boot_kfree_rcu {
	struct rcu_head rh;
};

static void early_boot_test_call_rcu(void)
{
	static struct rcu_head head;
	int idx;
	static struct rcu_head shead;
	struct early_boot_kfree_rcu *rhp;

	idx = srcu_down_read(&early_srcu);
	srcu_up_read(&early_srcu, idx);
	call_rcu(&head, test_callback);
	early_srcu_cookie = start_poll_synchronize_srcu(&early_srcu);
	call_srcu(&early_srcu, &shead, test_callback);
	rhp = kmalloc_obj(*rhp);
	if (!WARN_ON_ONCE(!rhp))
		kfree_rcu(rhp, rh);
}

void rcu_early_boot_tests(void)
{
	pr_info("Running RCU self tests\n");

	if (rcu_self_test)
		early_boot_test_call_rcu();
	rcu_test_sync_prims();
}

static int rcu_verify_early_boot_tests(void)
{
	int ret = 0;
	int early_boot_test_counter = 0;

	if (rcu_self_test) {
		early_boot_test_counter++;
		rcu_barrier();
		early_boot_test_counter++;
		srcu_barrier(&early_srcu);
		WARN_ON_ONCE(!poll_state_synchronize_srcu(&early_srcu, early_srcu_cookie));
		cleanup_srcu_struct(&early_srcu);
	}
	if (rcu_self_test_counter != early_boot_test_counter) {
		WARN_ON(1);
		ret = -1;
	}

	return ret;
}
late_initcall(rcu_verify_early_boot_tests);
#else
void rcu_early_boot_tests(void) {}
#endif /* CONFIG_PROVE_RCU */

#include "tasks.h"

#ifdef CONFIG_RUST_RCU_TASKS_STATE

struct rcu_tasks *rust_helper_rcu_tasks_state(void)
{
	return &rcu_tasks;
}

void rust_helper_rcu_tasks_set_state(struct rcu_tasks *rtp, int state)
{
	set_tasks_gp_state(rtp, state);
}

unsigned long rust_helper_rcu_tasks_jiffies(void)
{
	return jiffies;
}

unsigned long rust_helper_rcu_tasks_gp_sleep(struct rcu_tasks *rtp)
{
	return rtp->gp_sleep;
}

unsigned long rust_helper_rcu_tasks_init_fract(struct rcu_tasks *rtp)
{
	return rtp->init_fract;
}

unsigned long rust_helper_rcu_tasks_lazy_jiffies(struct rcu_tasks *rtp)
{
	return rtp->lazy_jiffies;
}

unsigned long rust_helper_rcu_tasks_hz(void)
{
	return HZ;
}

void rust_helper_rcu_tasks_set_gp_start(struct rcu_tasks *rtp)
{
	rtp->gp_start = jiffies;
}

void rust_helper_rcu_tasks_seq_start(struct rcu_tasks *rtp)
{
	rcu_seq_start(&rtp->tasks_gp_seq);
}

void rust_helper_rcu_tasks_seq_end(struct rcu_tasks *rtp)
{
	rcu_seq_end(&rtp->tasks_gp_seq);
}

bool rust_helper_rcu_tasks_scheduler_inactive(void)
{
	return rcu_scheduler_active == RCU_SCHEDULER_INACTIVE;
}

void rust_helper_rcu_tasks_warn_too_soon(struct rcu_tasks *rtp)
{
	WARN_ONCE(1, "synchronize_%s() called too soon", rtp->name);
}

struct task_struct *rust_helper_rcu_tasks_kthread(struct rcu_tasks *rtp)
{
	/* Pair with the release publication of the kthread pointer. */
	return smp_load_acquire(&rtp->kthread_ptr);
}

void rust_helper_rcu_tasks_publish_kthread(struct rcu_tasks *rtp)
{
	/* Publish the fully initialized kthread to concurrent enqueue paths. */
	smp_store_release(&rtp->kthread_ptr, current);
}

void rust_helper_rcu_tasks_housekeeping_affine(void)
{
	housekeeping_affine(current, HK_TYPE_RCU);
}

void rust_helper_rcu_tasks_callback_init(struct rcu_head *rhp,
					 rcu_callback_t func)
{
	rhp->next = NULL;
	rhp->func = func;
}

void rust_helper_rcu_tasks_irq_save(unsigned long *flags)
{
	local_irq_save(*flags);
}

void rust_helper_rcu_tasks_irq_restore(unsigned long flags)
{
	local_irq_restore(flags);
}

void rust_helper_rcu_tasks_read_lock(void)
{
	rcu_read_lock();
}

void rust_helper_rcu_tasks_read_unlock(void)
{
	rcu_read_unlock();
}

int rust_helper_rcu_tasks_enqueue_cpu(struct rcu_tasks *rtp)
{
	int ideal_cpu;
	int chosen_cpu;

	ideal_cpu = smp_processor_id() >> READ_ONCE(rtp->percpu_enqueue_shift);
	chosen_cpu = cpumask_next(ideal_cpu - 1, cpu_possible_mask);
	WARN_ON_ONCE(chosen_cpu >= rcu_task_cpu_ids);
	return chosen_cpu;
}

struct rcu_tasks_percpu *rust_helper_rcu_tasks_percpu(struct rcu_tasks *rtp,
						      int cpu)
{
	return per_cpu_ptr(rtp->rtpcpu, cpu);
}

struct rcu_tasks *
rust_helper_rcu_tasks_percpu_rtp(struct rcu_tasks_percpu *rtpcp)
{
	return rtpcp->rtpp;
}

struct rcu_tasks_percpu *
rust_helper_rcu_tasks_timer_percpu(struct timer_list *tlp)
{
	return container_of(tlp, struct rcu_tasks_percpu, lazy_timer);
}

struct rcu_tasks_percpu *
rust_helper_rcu_tasks_work_percpu(struct work_struct *work)
{
	return container_of(work, struct rcu_tasks_percpu, rtp_work);
}

bool rust_helper_rcu_tasks_percpu_trylock(struct rcu_tasks_percpu *rtpcp)
{
	return raw_spin_trylock_rcu_node(rtpcp);
}

void rust_helper_rcu_tasks_percpu_lock_irqsave(struct rcu_tasks_percpu *rtpcp,
					       unsigned long *flags)
{
	raw_spin_lock_irqsave_rcu_node(rtpcp, *flags);
}

unsigned long rust_helper_rcu_tasks_enqueue_lock(struct rcu_tasks_percpu *rtpcp)
{
	unsigned long j;

	raw_spin_lock_rcu_node(rtpcp);
	j = jiffies;
	if (rtpcp->rtp_jiffies != j) {
		rtpcp->rtp_jiffies = j;
		rtpcp->rtp_n_lock_retries = 0;
	}
	return ++rtpcp->rtp_n_lock_retries;
}

void rust_helper_rcu_tasks_percpu_unlock(struct rcu_tasks_percpu *rtpcp,
					 unsigned long flags)
{
	raw_spin_unlock_irqrestore_rcu_node(rtpcp, flags);
}

bool rust_helper_rcu_tasks_cblist_enabled(struct rcu_tasks_percpu *rtpcp)
{
	bool enabled = rcu_segcblist_is_enabled(&rtpcp->cblist);

	WARN_ON_ONCE(!enabled);
	return enabled;
}

void rust_helper_rcu_tasks_cblist_init(struct rcu_tasks_percpu *rtpcp)
{
	rcu_segcblist_init(&rtpcp->cblist);
}

bool rust_helper_rcu_tasks_cblist_empty(struct rcu_tasks_percpu *rtpcp)
{
	return rcu_segcblist_empty(&rtpcp->cblist);
}

long rust_helper_rcu_tasks_cblist_count(struct rcu_tasks_percpu *rtpcp)
{
	return rcu_segcblist_n_cbs(&rtpcp->cblist);
}

void rust_helper_rcu_tasks_cblist_enqueue(struct rcu_tasks_percpu *rtpcp,
					  struct rcu_head *rhp)
{
	rcu_segcblist_enqueue(&rtpcp->cblist, rhp);
}

bool rust_helper_rcu_tasks_is_wake_callback(rcu_callback_t func)
{
	return func == wakeme_after_rcu;
}

rcu_callback_t rust_helper_rcu_tasks_wake_callback(void)
{
	return wakeme_after_rcu;
}

bool rust_helper_rcu_tasks_timer_pending(struct rcu_tasks_percpu *rtpcp)
{
	return timer_pending(&rtpcp->lazy_timer);
}

void rust_helper_rcu_tasks_timer_start(struct rcu_tasks *rtp,
				       struct rcu_tasks_percpu *rtpcp)
{
	mod_timer(&rtpcp->lazy_timer, rcu_tasks_lazy_time(rtp));
}

void rust_helper_rcu_tasks_timer_setup(struct rcu_tasks_percpu *rtpcp)
{
	timer_setup(&rtpcp->lazy_timer, call_rcu_tasks_generic_timer, 0);
}

void rust_helper_rcu_tasks_urgent_set(struct rcu_tasks_percpu *rtpcp,
				      unsigned int value)
{
	rtpcp->urgent_gp = value;
}

bool rust_helper_rcu_tasks_adjust_enabled(void)
{
	return rcu_task_cb_adjust;
}

int rust_helper_rcu_tasks_cpu_ids(void)
{
	return rcu_task_cpu_ids;
}

int rust_helper_rcu_tasks_enqueue_limit(struct rcu_tasks *rtp)
{
	return READ_ONCE(rtp->percpu_enqueue_lim);
}

int rust_helper_rcu_tasks_dequeue_limit_read(struct rcu_tasks *rtp)
{
	return READ_ONCE(rtp->percpu_dequeue_lim);
}

void rust_helper_rcu_tasks_cbs_lock(struct rcu_tasks *rtp, unsigned long *flags)
{
	raw_spin_lock_irqsave(&rtp->cbs_gbl_lock, *flags);
}

void rust_helper_rcu_tasks_cbs_unlock(struct rcu_tasks *rtp,
				      unsigned long flags)
{
	raw_spin_unlock_irqrestore(&rtp->cbs_gbl_lock, flags);
}

int rust_helper_rcu_tasks_contend_limit(void)
{
	return rcu_task_contend_lim;
}

int rust_helper_rcu_tasks_lazy_limit(void)
{
	return rcu_task_lazy_lim;
}

void rust_helper_rcu_tasks_switch_per_cpu(struct rcu_tasks *rtp)
{
	WRITE_ONCE(rtp->percpu_enqueue_shift, 0);
	WRITE_ONCE(rtp->percpu_dequeue_lim, rcu_task_cpu_ids);
	/* Publish per-CPU dequeue policy to concurrent callback workers. */
	smp_store_release(&rtp->percpu_enqueue_lim, rcu_task_cpu_ids);
	pr_info("Switching %s to per-CPU callback queuing.\n", rtp->name);
}

void rust_helper_rcu_tasks_switch_cpu0_enqueue(struct rcu_tasks *rtp)
{
	WRITE_ONCE(rtp->percpu_enqueue_shift, order_base_2(rcu_task_cpu_ids));
	/* Restrict enqueue policy before publishing the shift update. */
	smp_store_release(&rtp->percpu_enqueue_lim, 1);
	rtp->percpu_dequeue_gpseq = get_state_synchronize_rcu();
	pr_info("Starting switch %s to CPU-0 callback queuing.\n", rtp->name);
}

void rust_helper_rcu_tasks_finish_cpu0_dequeue(struct rcu_tasks *rtp)
{
	WRITE_ONCE(rtp->percpu_dequeue_lim, 1);
	pr_info("Completing switch %s to CPU-0 callback queuing.\n", rtp->name);
}

void rust_helper_rcu_tasks_warn_nonzero_cbs(struct rcu_tasks_percpu *rtpcp)
{
	WARN_ON_ONCE(rcu_segcblist_n_cbs(&rtpcp->cblist));
}

void rust_helper_rcu_tasks_irq_work_queue(struct rcu_tasks_percpu *rtpcp)
{
	irq_work_queue(&rtpcp->rtp_irq_work);
}

int rust_helper_rcu_tasks_possible_first(void)
{
	int cpu = cpumask_first(cpu_possible_mask);

	return cpu >= nr_cpu_ids ? -1 : cpu;
}

int rust_helper_rcu_tasks_possible_next(int cpu)
{
	int next = cpumask_next(cpu, cpu_possible_mask);

	return next >= nr_cpu_ids ? -1 : next;
}

bool rust_helper_rcu_tasks_cpu_possible(int cpu)
{
	return cpu_possible(cpu);
}

int rust_helper_rcu_tasks_dequeue_limit(struct rcu_tasks *rtp)
{
	/* Pair with the release update of the retained dequeue limit. */
	return smp_load_acquire(&rtp->percpu_dequeue_lim);
}

unsigned long rust_helper_rcu_tasks_dequeue_gpseq(struct rcu_tasks *rtp)
{
	return rtp->percpu_dequeue_gpseq;
}

unsigned int rust_helper_rcu_tasks_urgent_get(struct rcu_tasks_percpu *rtpcp)
{
	return rtpcp->urgent_gp;
}

void rust_helper_rcu_tasks_urgent_dec(struct rcu_tasks_percpu *rtpcp)
{
	rtpcp->urgent_gp--;
}

void rust_helper_rcu_tasks_urgent_reset(struct rcu_tasks_percpu *rtpcp)
{
	rtpcp->urgent_gp = 0;
}

void rust_helper_rcu_tasks_cblist_advance(struct rcu_tasks *rtp,
					  struct rcu_tasks_percpu *rtpcp)
{
	srcu_segcblist_advance(&rtpcp->cblist,
			       rcu_seq_current(&rtp->tasks_gp_seq));
}

void rust_helper_rcu_tasks_cblist_accelerate(struct rcu_tasks *rtp,
					     struct rcu_tasks_percpu *rtpcp)
{
	(void)srcu_segcblist_accelerate(&rtpcp->cblist,
					rcu_seq_snap(&rtp->tasks_gp_seq));
}

bool rust_helper_rcu_tasks_cblist_pending(struct rcu_tasks_percpu *rtpcp)
{
	return rcu_segcblist_pend_cbs(&rtpcp->cblist);
}

bool rust_helper_rcu_tasks_cblist_ready(struct rcu_tasks_percpu *rtpcp)
{
	return rcu_segcblist_ready_cbs(&rtpcp->cblist);
}

bool rust_helper_rcu_tasks_sync_rcu_done(unsigned long cookie)
{
	return poll_state_synchronize_rcu(cookie);
}

int rust_helper_rcu_tasks_collapse_limit(void)
{
	return rcu_task_collapse_lim;
}

int rust_helper_rcu_tasks_work_candidate(struct rcu_tasks *rtp,
					 struct rcu_tasks_percpu *rtpcp)
{
	(void)rtp;
	return rtpcp->index * 2 + 1;
}

int rust_helper_rcu_tasks_possible_count(void)
{
	return num_possible_cpus();
}

void rust_helper_rcu_tasks_cbs_wait_wake(struct rcu_tasks *rtp)
{
	rcuwait_wake_up(&rtp->cbs_wait);
}

struct rcu_tasks_percpu *rust_helper_rcu_tasks_array_item(struct rcu_tasks *rtp,
							  int index)
{
	return rtp->rtpcp_array[index];
}

int rust_helper_rcu_tasks_rtpcp_cpu(struct rcu_tasks_percpu *rtpcp)
{
	return rtpcp->cpu;
}

int rust_helper_rcu_tasks_work_cpu(int cpu)
{
	return rcu_cpu_beenfullyonline(cpu) ? cpu : WORK_CPU_UNBOUND;
}

void rust_helper_rcu_tasks_queue_work(struct rcu_tasks_percpu *rtpcp, int cpu)
{
	queue_work_on(cpu, system_percpu_wq, &rtpcp->rtp_work);
}

void rust_helper_rcu_tasks_done_init(struct rcu_tasks_done_ctx *ctx)
{
	ctx->head = NULL;
	ctx->tail = &ctx->head;
	ctx->len = 0;
}

long rust_helper_rcu_tasks_done_extract(struct rcu_tasks_percpu *rtpcp,
					struct rcu_tasks_done_ctx *ctx)
{
	struct rcu_cblist *rcl = (struct rcu_cblist *)ctx;

	BUILD_BUG_ON(sizeof(*ctx) != sizeof(*rcl));
	rcu_segcblist_extract_done_cbs(&rtpcp->cblist, rcl);
	return rcl->len;
}

struct rcu_head *
rust_helper_rcu_tasks_done_dequeue(struct rcu_tasks_done_ctx *ctx)
{
	return rcu_cblist_dequeue((struct rcu_cblist *)ctx);
}

void rust_helper_rcu_tasks_invoke_callback(struct rcu_head *rhp)
{
	debug_rcu_head_callback(rhp);
	local_bh_disable();
	rhp->func(rhp);
	local_bh_enable();
	cond_resched();
}

void rust_helper_rcu_tasks_cblist_add_len(struct rcu_tasks_percpu *rtpcp,
					  long len)
{
	rcu_segcblist_add_len(&rtpcp->cblist, -len);
}

void rust_helper_rcu_tasks_mutex_lock(struct rcu_tasks *rtp)
{
	mutex_lock(&rtp->tasks_gp_mutex);
}

void rust_helper_rcu_tasks_mutex_unlock(struct rcu_tasks *rtp)
{
	mutex_unlock(&rtp->tasks_gp_mutex);
}

void rust_helper_rcu_tasks_cbs_wait_prepare(struct rcu_tasks *rtp)
{
	prepare_to_rcuwait(&rtp->cbs_wait);
}

void rust_helper_rcu_tasks_set_current_idle(void)
{
	set_current_state(TASK_IDLE);
}

void rust_helper_rcu_tasks_schedule(void)
{
	schedule();
}

void rust_helper_rcu_tasks_cbs_wait_finish(struct rcu_tasks *rtp)
{
	finish_rcuwait(&rtp->cbs_wait);
}

void rust_helper_rcu_tasks_schedule_timeout_idle(unsigned long timeout)
{
	schedule_timeout_idle(timeout);
}

void rust_helper_rcu_tasks_schedule_hrtimer_idle(unsigned long timeout)
{
	ktime_t exp = jiffies_to_nsecs(timeout);

	__set_current_state(TASK_IDLE);
	schedule_hrtimeout_range(&exp, jiffies_to_nsecs(HZ / 2),
				 HRTIMER_MODE_REL_HARD);
}

void rust_helper_rcu_tasks_warn_signal_pending(void)
{
	WARN_ON(signal_pending(current));
}

void rust_helper_rcu_tasks_cond_resched(void)
{
	cond_resched();
}

void rust_helper_rcu_tasks_rcu_sync(void)
{
	synchronize_rcu();
}

void rust_helper_rcu_tasks_holdouts_init(struct list_head *holdouts)
{
	INIT_LIST_HEAD(holdouts);
}

bool rust_helper_rcu_tasks_holdouts_empty(struct list_head *holdouts)
{
	return list_empty(holdouts);
}

struct task_struct *
rust_helper_rcu_tasks_holdouts_first(struct list_head *holdouts)
{
	if (list_empty(holdouts))
		return NULL;
	return list_first_entry(holdouts, struct task_struct,
				rcu_tasks_holdout_list);
}

struct task_struct *
rust_helper_rcu_tasks_holdouts_next(struct task_struct *task,
				    struct list_head *holdouts)
{
	struct list_head *next = task->rcu_tasks_holdout_list.next;

	if (next == holdouts)
		return NULL;
	return list_entry(next, struct task_struct, rcu_tasks_holdout_list);
}

struct task_struct *rust_helper_rcu_tasks_process_first(void)
{
	struct list_head *next = init_task.tasks.next;

	if (next == &init_task.tasks)
		return NULL;
	return list_entry_rcu(next, struct task_struct, tasks);
}

struct task_struct *rust_helper_rcu_tasks_process_next(struct task_struct *g)
{
	struct list_head *next = g->tasks.next;

	if (next == &init_task.tasks)
		return NULL;
	return list_entry_rcu(next, struct task_struct, tasks);
}

struct task_struct *rust_helper_rcu_tasks_thread_first(struct task_struct *g)
{
	struct list_head *head = &g->signal->thread_head;

	if (list_empty(head))
		return NULL;
	return list_entry_rcu(head->next, struct task_struct, thread_node);
}

struct task_struct *rust_helper_rcu_tasks_thread_next(struct task_struct *t)
{
	struct list_head *head = &t->signal->thread_head;
	struct list_head *next = t->thread_node.next;

	if (next == head)
		return NULL;
	return list_entry_rcu(next, struct task_struct, thread_node);
}

bool rust_helper_rcu_tasks_is_current(struct task_struct *task)
{
	return task == current;
}

bool rust_helper_rcu_tasks_is_holdout(struct task_struct *task)
{
	return rcu_tasks_is_holdout(task);
}

bool rust_helper_rcu_tasks_task_holdout_list_empty(struct task_struct *task)
{
	return list_empty(&task->rcu_tasks_holdout_list);
}

bool rust_helper_rcu_tasks_task_holdout_flag(struct task_struct *task)
{
	return READ_ONCE(task->rcu_tasks_holdout);
}

bool rust_helper_rcu_tasks_task_nvcsw_changed(struct task_struct *task)
{
	return task->rcu_tasks_nvcsw != READ_ONCE(task->nvcsw);
}

bool rust_helper_rcu_tasks_task_nohz_idle(struct task_struct *task)
{
	return IS_ENABLED(CONFIG_NO_HZ_FULL) && !is_idle_task(task) &&
	       READ_ONCE(task->rcu_tasks_idle_cpu) >= 0;
}

void rust_helper_rcu_tasks_holdout_pin(struct task_struct *task,
				       struct list_head *holdouts)
{
	get_task_struct(task);
	task->rcu_tasks_nvcsw = READ_ONCE(task->nvcsw);
	WRITE_ONCE(task->rcu_tasks_holdout, true);
	list_add(&task->rcu_tasks_holdout_list, holdouts);
}

void rust_helper_rcu_tasks_holdout_remove(struct task_struct *task)
{
	WRITE_ONCE(task->rcu_tasks_holdout, false);
	list_del_init(&task->rcu_tasks_holdout_list);
	put_task_struct(task);
}

void rust_helper_rcu_tasks_holdout_request_qs(struct task_struct *task)
{
	rcu_request_urgent_qs_task(task);
}

void rust_helper_rcu_tasks_holdout_report(struct task_struct *task,
					  bool *firstreport)
{
	int cpu;

	if (*firstreport) {
		pr_err("INFO: rcu_tasks detected stalls on tasks:\n");
		*firstreport = false;
	}
	cpu = task_cpu(task);
	pr_alert("%p: %c%c nvcsw: %lu/%lu holdout: %d idle_cpu: %d/%d\n", task,
		 ".I"[is_idle_task(task)],
		 "N."[cpu < 0 || !tick_nohz_full_cpu(cpu)],
		 task->rcu_tasks_nvcsw, task->nvcsw, task->rcu_tasks_holdout,
		 /* Diagnostic reads race with the scheduler but do not guide policy. */
		 data_race(task->rcu_tasks_idle_cpu), cpu);
	sched_show_task(task);
}

void rust_helper_rcu_tasks_exit_timer_add(void)
{
	if (!IS_ENABLED(CONFIG_TINY_RCU)) {
		tasks_rcu_exit_stall_timer.expires =
			jiffies + READ_ONCE(rcu_task_stall_info);
		add_timer(&tasks_rcu_exit_stall_timer);
	}
}

void rust_helper_rcu_tasks_exit_timer_delete(void)
{
	if (!IS_ENABLED(CONFIG_TINY_RCU))
		timer_delete_sync(&tasks_rcu_exit_stall_timer);
}

static struct task_struct *rcu_tasks_exit_first(struct rcu_tasks_percpu *rtpcp)
{
	if (list_empty(&rtpcp->rtp_exit_list))
		return NULL;
	return list_first_entry(&rtpcp->rtp_exit_list, struct task_struct,
				rcu_tasks_exit_list);
}

static struct task_struct *rcu_tasks_exit_next(struct rcu_tasks_percpu *rtpcp,
					       struct task_struct *task)
{
	struct list_head *next = task->rcu_tasks_exit_list.next;

	if (next == &rtpcp->rtp_exit_list)
		return NULL;
	return list_entry(next, struct task_struct, rcu_tasks_exit_list);
}

bool rust_helper_rcu_tasks_exit_iter_begin(struct rcu_tasks *rtp, int cpu,
					   struct rcu_tasks_exit_iter *iter)
{
	iter->rtpcp = per_cpu_ptr(rtp->rtpcpu, cpu);
	raw_spin_lock_irqsave_rcu_node(iter->rtpcp, iter->flags);
	iter->locked = true;
	iter->task = rcu_tasks_exit_first(iter->rtpcp);
	if (!iter->task) {
		raw_spin_unlock_irqrestore_rcu_node(iter->rtpcp, iter->flags);
		iter->locked = false;
		iter->next = NULL;
		return false;
	}
	iter->next = rcu_tasks_exit_next(iter->rtpcp, iter->task);
	return true;
}

struct task_struct *
rust_helper_rcu_tasks_exit_iter_task(struct rcu_tasks_exit_iter *iter)
{
	return iter->task;
}

void rust_helper_rcu_tasks_exit_iter_advance(struct rcu_tasks_exit_iter *iter)
{
	iter->task = iter->next;
	if (!iter->task) {
		iter->next = NULL;
		return;
	}
	iter->next = rcu_tasks_exit_next(iter->rtpcp, iter->task);
}

void rust_helper_rcu_tasks_exit_iter_pause(struct rcu_tasks_exit_iter *iter)
{
	struct list_head *next;

	list_add(&iter->marker, &iter->task->rcu_tasks_exit_list);
	raw_spin_unlock_irqrestore_rcu_node(iter->rtpcp, iter->flags);
	cond_resched();
	raw_spin_lock_irqsave_rcu_node(iter->rtpcp, iter->flags);
	next = iter->marker.next;
	if (next == &iter->rtpcp->rtp_exit_list) {
		iter->task = NULL;
		iter->next = NULL;
	} else {
		iter->task = list_entry(next, struct task_struct,
					rcu_tasks_exit_list);
		iter->next = rcu_tasks_exit_next(iter->rtpcp, iter->task);
	}
	list_del(&iter->marker);
}

void rust_helper_rcu_tasks_exit_iter_end(struct rcu_tasks_exit_iter *iter)
{
	if (!iter->locked)
		return;
	raw_spin_unlock_irqrestore_rcu_node(iter->rtpcp, iter->flags);
	iter->locked = false;
}

int rust_helper_rcu_tasks_stall_timeout(void)
{
	return READ_ONCE(rcu_task_stall_timeout);
}

int rust_helper_rcu_tasks_stall_info(void)
{
	return READ_ONCE(rcu_task_stall_info);
}

int rust_helper_rcu_tasks_stall_info_mult(void)
{
	return rcu_task_stall_info_mult;
}

void rust_helper_rcu_tasks_print_stall_info(struct rcu_tasks *rtp)
{
	pr_info("rcu_tasks_wait_gp: %s grace period number %lu (since boot) is %lu jiffies old.\n",
		rtp->kname, rtp->tasks_gp_seq, jiffies - rtp->gp_start);
}

unsigned long rust_helper_rcu_tasks_barrier_snapshot(struct rcu_tasks *rtp)
{
	return rcu_seq_snap(&rtp->barrier_q_seq);
}

bool rust_helper_rcu_tasks_barrier_done(struct rcu_tasks *rtp,
					unsigned long cookie)
{
	return rcu_seq_done(&rtp->barrier_q_seq, cookie);
}

void rust_helper_rcu_tasks_memory_barrier(void)
{
	/* Order retained callback publication before callback extraction. */
	smp_mb();
}

void rust_helper_rcu_tasks_barrier_lock(struct rcu_tasks *rtp)
{
	mutex_lock(&rtp->barrier_q_mutex);
}

void rust_helper_rcu_tasks_barrier_unlock(struct rcu_tasks *rtp)
{
	mutex_unlock(&rtp->barrier_q_mutex);
}

void rust_helper_rcu_tasks_barrier_start(struct rcu_tasks *rtp)
{
	rtp->barrier_q_start = jiffies;
	rcu_seq_start(&rtp->barrier_q_seq);
	init_completion(&rtp->barrier_q_completion);
	atomic_set(&rtp->barrier_q_count, 2);
}

bool rust_helper_rcu_tasks_barrier_queue(struct rcu_tasks *rtp, int cpu)
{
	struct rcu_tasks_percpu *rtpcp = per_cpu_ptr(rtp->rtpcpu, cpu);
	unsigned long flags;
	bool queued;

	rtpcp->barrier_q_head.func = rcu_barrier_tasks_generic_cb;
	raw_spin_lock_irqsave_rcu_node(rtpcp, flags);
	queued = rcu_segcblist_entrain(&rtpcp->cblist, &rtpcp->barrier_q_head);
	if (queued)
		atomic_inc(&rtp->barrier_q_count);
	raw_spin_unlock_irqrestore_rcu_node(rtpcp, flags);
	return queued;
}

bool rust_helper_rcu_tasks_barrier_subtract(struct rcu_tasks *rtp, int value)
{
	return atomic_sub_and_test(value, &rtp->barrier_q_count);
}

void rust_helper_rcu_tasks_barrier_complete(struct rcu_tasks *rtp)
{
	complete(&rtp->barrier_q_completion);
}

void rust_helper_rcu_tasks_barrier_wait(struct rcu_tasks *rtp)
{
	wait_for_completion(&rtp->barrier_q_completion);
}

void rust_helper_rcu_tasks_barrier_end(struct rcu_tasks *rtp)
{
	rcu_seq_end(&rtp->barrier_q_seq);
}

void rust_helper_rcu_tasks_sync_init(struct rcu_synchronize *rs)
{
	init_completion(&rs->completion);
	init_rcu_head_on_stack(&rs->head);
}

unsigned int rust_helper_rcu_tasks_wait_state(struct rcu_tasks *rtp)
{
	return rtp->wait_state;
}

void rust_helper_rcu_tasks_sync_wait(struct rcu_synchronize *rs,
				     unsigned int state)
{
	wait_for_completion_state(&rs->completion, state);
}

void rust_helper_rcu_tasks_sync_end(struct rcu_synchronize *rs)
{
	destroy_rcu_head_on_stack(&rs->head);
}

void rust_helper_rcu_tasks_show(struct rcu_tasks *rtp)
{
	show_rcu_tasks_generic_gp_kthread(rtp, "");
}

void rust_helper_rcu_tasks_torture(struct rcu_tasks *rtp, char *tt, char *tf)
{
	rcu_tasks_torture_stats_print_generic(rtp, tt, tf, "");
}

void rust_helper_rcu_tasks_get_data(struct rcu_tasks *rtp, int *flags,
				    unsigned long *gp_seq)
{
	*flags = 0;
	*gp_seq = rcu_seq_current(&rtp->tasks_gp_seq);
}

void rust_helper_rcu_tasks_preempt_disable(void)
{
	preempt_disable();
}

void rust_helper_rcu_tasks_preempt_enable(void)
{
	preempt_enable();
}

bool rust_helper_rcu_tasks_current_exit_empty(void)
{
	return list_empty(&current->rcu_tasks_exit_list);
}

void rust_helper_rcu_tasks_current_exit_duplicate_warn(void)
{
	WARN_ON_ONCE(!list_empty(&current->rcu_tasks_exit_list));
}

void rust_helper_rcu_tasks_exit_cpu_set(void)
{
	current->rcu_tasks_exit_cpu = smp_processor_id();
}

struct rcu_tasks_percpu *rust_helper_rcu_tasks_exit_rtpcp(struct rcu_tasks *rtp)
{
	return per_cpu_ptr(rtp->rtpcpu, current->rcu_tasks_exit_cpu);
}

bool rust_helper_rcu_tasks_exit_list_ready(struct rcu_tasks_percpu *rtpcp)
{
	bool ready = !!rtpcp->rtp_exit_list.next;

	WARN_ON_ONCE(!ready);
	return ready;
}

void rust_helper_rcu_tasks_exit_task_add(struct rcu_tasks_percpu *rtpcp)
{
	list_add(&current->rcu_tasks_exit_list, &rtpcp->rtp_exit_list);
}

bool rust_helper_rcu_tasks_current_exit_empty_warn(void)
{
	bool empty = list_empty(&current->rcu_tasks_exit_list);

	WARN_ON_ONCE(empty);
	return empty;
}

void rust_helper_rcu_tasks_exit_task_remove(void)
{
	list_del_init(&current->rcu_tasks_exit_list);
}

#endif /* CONFIG_RUST_RCU_TASKS_STATE */

#ifdef CONFIG_RCU_TASKS_STATE_KUNIT_TEST

bool rust_rcu_tasks_state_test_active(void)
{
	return in_task() &&
	       (!strncmp(current->comm, "kunit_try_catch", TASK_COMM_LEN) ||
		!strncmp(current->comm, "rcu-tasks-test-",
			 sizeof("rcu-tasks-test-") - 1));
}

void rust_rcu_tasks_state_test_flush(void)
{
	rcu_barrier_tasks();
	synchronize_rcu_tasks();
}

#endif /* CONFIG_RCU_TASKS_STATE_KUNIT_TEST */

#ifndef CONFIG_TINY_RCU

/*
 * Print any significant non-default boot-time settings.
 */
void __init rcupdate_announce_bootup_oddness(void)
{
	if (rcu_normal)
		pr_info("\tNo expedited grace period (rcu_normal).\n");
	else if (rcu_normal_after_boot)
		pr_info("\tNo expedited grace period (rcu_normal_after_boot).\n");
	else if (rcu_expedited)
		pr_info("\tAll grace periods are expedited (rcu_expedited).\n");
	if (rcu_cpu_stall_suppress)
		pr_info("\tRCU CPU stall warnings suppressed (rcu_cpu_stall_suppress).\n");
	if (rcu_cpu_stall_timeout != CONFIG_RCU_CPU_STALL_TIMEOUT)
		pr_info("\tRCU CPU stall warnings timeout set to %d (rcu_cpu_stall_timeout).\n", rcu_cpu_stall_timeout);
	rcu_tasks_bootup_oddness();
}

#endif /* #ifndef CONFIG_TINY_RCU */
