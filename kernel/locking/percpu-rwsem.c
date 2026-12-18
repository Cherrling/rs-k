// SPDX-License-Identifier: GPL-2.0-only
#include <linux/atomic.h>
#include <linux/percpu.h>
#include <linux/wait.h>
#include <linux/lockdep.h>
#include <linux/percpu-rwsem.h>
#include <linux/percpu-rwsem-state-rust.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/sched/debug.h>
#include <linux/string.h>
#include <linux/errno.h>
#include <trace/events/lock.h>

#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE

bool rust_helper_percpu_rwsem_alloc_read_count(struct percpu_rw_semaphore *sem)
{
	sem->read_count = alloc_percpu(unsigned int);
	return sem->read_count;
}

bool rust_helper_percpu_rwsem_has_read_count(struct percpu_rw_semaphore *sem)
{
	return !!sem->read_count;
}

void rust_helper_percpu_rwsem_free_read_count(struct percpu_rw_semaphore *sem)
{
	free_percpu(sem->read_count);
}

void rust_helper_percpu_rwsem_clear_read_count(struct percpu_rw_semaphore *sem)
{
	sem->read_count = NULL;
}

void rust_helper_percpu_rwsem_rcu_sync_init(struct percpu_rw_semaphore *sem)
{
	rcu_sync_init(&sem->rss);
}

void rust_helper_percpu_rwsem_rcu_sync_dtor(struct percpu_rw_semaphore *sem)
{
	rcu_sync_dtor(&sem->rss);
}

void rust_helper_percpu_rwsem_rcu_wait_init(struct percpu_rw_semaphore *sem)
{
	rcuwait_init(&sem->writer);
}

void rust_helper_percpu_rwsem_waiters_init(struct percpu_rw_semaphore *sem)
{
	init_waitqueue_head(&sem->waiters);
}

void rust_helper_percpu_rwsem_block_init(struct percpu_rw_semaphore *sem)
{
	atomic_set(&sem->block, 0);
}

void rust_helper_percpu_rwsem_lockdep_init(struct percpu_rw_semaphore *sem,
					   const char *name,
					   struct lock_class_key *key)
{
#ifdef CONFIG_DEBUG_LOCK_ALLOC
	debug_check_no_locks_freed((void *)sem, sizeof(*sem));
	lockdep_init_map(&sem->dep_map, name, key, 0);
#endif
}

int rust_helper_percpu_rwsem_block_read(struct percpu_rw_semaphore *sem)
{
	return atomic_read(&sem->block);
}

int rust_helper_percpu_rwsem_block_acquire(struct percpu_rw_semaphore *sem)
{
	return atomic_read_acquire(&sem->block);
}

int rust_helper_percpu_rwsem_block_try_set(struct percpu_rw_semaphore *sem)
{
	return atomic_xchg(&sem->block, 1);
}

void rust_helper_percpu_rwsem_block_clear(struct percpu_rw_semaphore *sem)
{
	atomic_set_release(&sem->block, 0);
}

void rust_helper_percpu_rwsem_reader_inc(struct percpu_rw_semaphore *sem)
{
	this_cpu_inc(*sem->read_count);
}

void rust_helper_percpu_rwsem_reader_dec(struct percpu_rw_semaphore *sem)
{
	this_cpu_dec(*sem->read_count);
}

static unsigned int
__percpu_rwsem_read_count_sum(struct percpu_rw_semaphore *sem)
{
	unsigned int sum = 0;
	int cpu;

	compiletime_assert_atomic_type(sum);
	for_each_possible_cpu(cpu)
		sum += per_cpu(*sem->read_count, cpu);

	return sum;
}

unsigned int
rust_helper_percpu_rwsem_reader_sum(struct percpu_rw_semaphore *sem)
{
	return __percpu_rwsem_read_count_sum(sem);
}

unsigned int
rust_helper_percpu_rwsem_reader_sum_data_race(struct percpu_rw_semaphore *sem)
{
	unsigned int sum = 0;
	int cpu;

	compiletime_assert_atomic_type(sum);
	for_each_possible_cpu(cpu) {
		/*
		 * The sum is a lockless diagnostic while a writer owns the block flag.
		 * Readers that miss the block still decrement on the same CPU.
		 */
		sum += data_race(per_cpu(*sem->read_count, cpu));
	}

	return sum;
}

void rust_helper_percpu_rwsem_memory_barrier(void)
{
	/* Order reader decrements before the writer observes the count sum. */
	smp_mb();
}

void rust_helper_percpu_rwsem_rcu_sync_enter(struct percpu_rw_semaphore *sem)
{
	rcu_sync_enter(&sem->rss);
}

void rust_helper_percpu_rwsem_rcu_sync_exit(struct percpu_rw_semaphore *sem)
{
	rcu_sync_exit(&sem->rss);
}

int rust_helper_percpu_rwsem_rcu_wait_active(struct percpu_rw_semaphore *sem)
{
	return rcuwait_active(&sem->writer);
}

void rust_helper_percpu_rwsem_rcu_wait_wake(struct percpu_rw_semaphore *sem)
{
	rcuwait_wake_up(&sem->writer);
}

void rust_helper_percpu_rwsem_rcu_wait_prep(struct percpu_rw_semaphore *sem)
{
	prepare_to_rcuwait(&sem->writer);
}

void rust_helper_percpu_rwsem_rcu_wait_finish(struct percpu_rw_semaphore *sem)
{
	finish_rcuwait(&sem->writer);
}

void rust_helper_percpu_rwsem_waiters_lock(struct percpu_rw_semaphore *sem)
{
	spin_lock_irq(&sem->waiters.lock);
}

void rust_helper_percpu_rwsem_waiters_unlock(struct percpu_rw_semaphore *sem)
{
	spin_unlock_irq(&sem->waiters.lock);
}

void rust_helper_percpu_rwsem_wait_entry_init(struct wait_queue_entry *entry)
{
	init_wait_func(entry, rust_percpu_rwsem_wake_function);
}

void rust_helper_percpu_rwsem_wait_kind(struct wait_queue_entry *entry,
					bool reader)
{
	entry->flags = WQ_FLAG_EXCLUSIVE | (reader ? WQ_FLAG_CUSTOM : 0);
}

bool rust_helper_percpu_rwsem_is_reader(struct wait_queue_entry *entry)
{
	return entry->flags & WQ_FLAG_CUSTOM;
}

void rust_helper_percpu_rwsem_wait_add_tail(struct percpu_rw_semaphore *sem,
					    struct wait_queue_entry *entry)
{
	__add_wait_queue_entry_tail(&sem->waiters, entry);
}

bool rust_helper_percpu_rwsem_is_acquired(struct wait_queue_entry *entry)
{
	/* Pair with the release store in rust_percpu_rwsem_wake_function(). */
	return !!smp_load_acquire(&entry->private);
}

void rust_helper_percpu_rwsem_wake_waiter(struct wait_queue_entry *entry)
{
	struct task_struct *p;

	p = get_task_struct(entry->private);
	list_del_init(&entry->entry);
	/* Publish the waiter's removal before it observes wakeup completion. */
	smp_store_release(&entry->private, NULL);
	wake_up_process(p);
	put_task_struct(p);
}

void rust_helper_percpu_rwsem_waiters_wake(struct percpu_rw_semaphore *sem)
{
	__wake_up(&sem->waiters, TASK_NORMAL, 1, sem);
}

bool rust_helper_percpu_rwsem_has_sleeper(struct percpu_rw_semaphore *sem)
{
	return wq_has_sleeper(&sem->waiters);
}

void rust_helper_percpu_rwsem_set_current_state(unsigned int state)
{
	set_current_state(state);
}

void rust_helper_percpu_rwsem_schedule(void)
{
	schedule();
}

void rust_helper_percpu_rwsem_preempt_disable(void)
{
	preempt_disable();
}

void rust_helper_percpu_rwsem_preempt_enable(void)
{
	preempt_enable();
}

void rust_helper_percpu_rwsem_preempt_assert(void)
{
	lockdep_assert_preemption_disabled();
}

void rust_helper_percpu_rwsem_might_sleep(void)
{
	might_sleep();
}

void rust_helper_percpu_rwsem_dep_acquire(struct percpu_rw_semaphore *sem)
{
	rwsem_acquire(&sem->dep_map, 0, 0, _RET_IP_);
}

void rust_helper_percpu_rwsem_dep_release(struct percpu_rw_semaphore *sem)
{
	rwsem_release(&sem->dep_map, _RET_IP_);
}

void rust_helper_percpu_rwsem_trace_read(struct percpu_rw_semaphore *sem)
{
	trace_contention_begin(sem, LCB_F_PERCPU | LCB_F_READ);
}

void rust_helper_percpu_rwsem_trace_write(struct percpu_rw_semaphore *sem)
{
	trace_contention_begin(sem, LCB_F_PERCPU | LCB_F_WRITE);
}

void rust_helper_percpu_rwsem_trace_end(struct percpu_rw_semaphore *sem)
{
	trace_contention_end(sem, 0);
}

bool rust_helper_percpu_rwsem_trace_release_enabled(void)
{
	return trace_contended_release_enabled();
}

void rust_helper_percpu_rwsem_trace_release(struct percpu_rw_semaphore *sem)
{
	trace_call__contended_release(sem);
}

#endif /* CONFIG_RUST_PERCPU_RWSEM_STATE */

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE

int __percpu_init_rwsem(struct percpu_rw_semaphore *sem,
			const char *name, struct lock_class_key *key)
{
	sem->read_count = alloc_percpu(int);
	if (unlikely(!sem->read_count))
		return -ENOMEM;

	rcu_sync_init(&sem->rss);
	rcuwait_init(&sem->writer);
	init_waitqueue_head(&sem->waiters);
	atomic_set(&sem->block, 0);
#ifdef CONFIG_DEBUG_LOCK_ALLOC
	debug_check_no_locks_freed((void *)sem, sizeof(*sem));
	lockdep_init_map(&sem->dep_map, name, key, 0);
#endif
	return 0;
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(__percpu_init_rwsem);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
void percpu_free_rwsem(struct percpu_rw_semaphore *sem)
{
	/*
	 * XXX: temporary kludge. The error path in alloc_super()
	 * assumes that percpu_free_rwsem() is safe after kzalloc().
	 */
	if (!sem->read_count)
		return;

	rcu_sync_dtor(&sem->rss);
	free_percpu(sem->read_count);
	sem->read_count = NULL; /* catch use after free bugs */
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(percpu_free_rwsem);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
static bool __percpu_down_read_trylock(struct percpu_rw_semaphore *sem)
{
	this_cpu_inc(*sem->read_count);

	/*
	 * Due to having preemption disabled the decrement happens on
	 * the same CPU as the increment, avoiding the
	 * increment-on-one-CPU-and-decrement-on-another problem.
	 *
	 * If the reader misses the writer's assignment of sem->block, then the
	 * writer is guaranteed to see the reader's increment.
	 *
	 * Conversely, any readers that increment their sem->read_count after
	 * the writer looks are guaranteed to see the sem->block value, which
	 * in turn means that they are guaranteed to immediately decrement
	 * their sem->read_count, so that it doesn't matter that the writer
	 * missed them.
	 */

	smp_mb(); /* A matches D */

	/*
	 * If !sem->block the critical section starts here, matched by the
	 * release in percpu_up_write().
	 */
	if (likely(!atomic_read_acquire(&sem->block)))
		return true;

	this_cpu_dec(*sem->read_count);

	/* Prod writer to re-evaluate readers_active_check() */
	rcuwait_wake_up(&sem->writer);

	return false;
}

static inline bool __percpu_down_write_trylock(struct percpu_rw_semaphore *sem)
{
	if (atomic_read(&sem->block))
		return false;

	return atomic_xchg(&sem->block, 1) == 0;
}

static bool __percpu_rwsem_trylock(struct percpu_rw_semaphore *sem, bool reader)
{
	if (reader) {
		bool ret;

		preempt_disable();
		ret = __percpu_down_read_trylock(sem);
		preempt_enable();

		return ret;
	}
	return __percpu_down_write_trylock(sem);
}

/*
 * The return value of wait_queue_entry::func means:
 *
 *  <0 - error, wakeup is terminated and the error is returned
 *   0 - no wakeup, a next waiter is tried
 *  >0 - woken, if EXCLUSIVE, counted towards @nr_exclusive.
 *
 * We use EXCLUSIVE for both readers and writers to preserve FIFO order,
 * and play games with the return value to allow waking multiple readers.
 *
 * Specifically, we wake readers until we've woken a single writer, or until a
 * trylock fails.
 */
static int percpu_rwsem_wake_function(struct wait_queue_entry *wq_entry,
				      unsigned int mode, int wake_flags,
				      void *key)
{
	bool reader = wq_entry->flags & WQ_FLAG_CUSTOM;
	struct percpu_rw_semaphore *sem = key;
	struct task_struct *p;

	/* concurrent against percpu_down_write(), can get stolen */
	if (!__percpu_rwsem_trylock(sem, reader))
		return 1;

	p = get_task_struct(wq_entry->private);
	list_del_init(&wq_entry->entry);
	smp_store_release(&wq_entry->private, NULL);

	wake_up_process(p);
	put_task_struct(p);

	return !reader; /* wake (readers until) 1 writer */
}

static void percpu_rwsem_wait(struct percpu_rw_semaphore *sem, bool reader,
			      bool freeze)
{
	DEFINE_WAIT_FUNC(wq_entry, percpu_rwsem_wake_function);
	bool wait;

	spin_lock_irq(&sem->waiters.lock);
	/*
	 * Serialize against the wakeup in percpu_up_write(), if we fail
	 * the trylock, the wakeup must see us on the list.
	 */
	wait = !__percpu_rwsem_trylock(sem, reader);
	if (wait) {
		wq_entry.flags |= WQ_FLAG_EXCLUSIVE | reader * WQ_FLAG_CUSTOM;
		__add_wait_queue_entry_tail(&sem->waiters, &wq_entry);
	}
	spin_unlock_irq(&sem->waiters.lock);

	while (wait) {
		set_current_state(TASK_UNINTERRUPTIBLE |
				  (freeze ? TASK_FREEZABLE : 0));
		if (!smp_load_acquire(&wq_entry.private))
			break;
		schedule();
	}
	__set_current_state(TASK_RUNNING);
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
bool __sched __percpu_down_read(struct percpu_rw_semaphore *sem, bool try,
				bool freeze)
{
	if (__percpu_down_read_trylock(sem))
		return true;

	if (try)
		return false;

	trace_contention_begin(sem, LCB_F_PERCPU | LCB_F_READ);
	preempt_enable();
	percpu_rwsem_wait(sem, /* .reader = */ true, freeze);
	preempt_disable();
	trace_contention_end(sem, 0);

	return true;
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(__percpu_down_read);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
#define per_cpu_sum(var)						\
({									\
	TYPEOF_UNQUAL(var) __sum = 0;					\
	int cpu;							\
	compiletime_assert_atomic_type(__sum);				\
	for_each_possible_cpu(cpu)					\
		__sum += per_cpu(var, cpu);				\
	__sum;								\
})

bool percpu_is_read_locked(struct percpu_rw_semaphore *sem)
{
	return per_cpu_sum(*sem->read_count) != 0 && !atomic_read(&sem->block);
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(percpu_is_read_locked);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
/*
 * Return true if the modular sum of the sem->read_count per-CPU variable is
 * zero.  If this sum is zero, then it is stable due to the fact that if any
 * newly arriving readers increment a given counter, they will immediately
 * decrement that same counter.
 *
 * Assumes sem->block is set.
 */
static bool readers_active_check(struct percpu_rw_semaphore *sem)
{
	if (data_race(per_cpu_sum(*sem->read_count)) != 0)
		return false;

	/*
	 * If we observed the decrement; ensure we see the entire critical
	 * section.
	 */

	smp_mb(); /* C matches B */

	return true;
}

void __sched percpu_down_write(struct percpu_rw_semaphore *sem)
{
	bool contended = false;

	might_sleep();
	rwsem_acquire(&sem->dep_map, 0, 0, _RET_IP_);

	/* Notify readers to take the slow path. */
	rcu_sync_enter(&sem->rss);

	/*
	 * Try set sem->block; this provides writer-writer exclusion.
	 * Having sem->block set makes new readers block.
	 */
	if (!__percpu_down_write_trylock(sem)) {
		trace_contention_begin(sem, LCB_F_PERCPU | LCB_F_WRITE);
		percpu_rwsem_wait(sem, /* .reader = */ false, false);
		contended = true;
	}

	/* smp_mb() implied by __percpu_down_write_trylock() on success -- D matches A */

	/*
	 * If they don't see our store of sem->block, then we are guaranteed to
	 * see their sem->read_count increment, and therefore will wait for
	 * them.
	 */

	/* Wait for all active readers to complete. */
	rcuwait_wait_event(&sem->writer, readers_active_check(sem), TASK_UNINTERRUPTIBLE);
	if (contended)
		trace_contention_end(sem, 0);
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(percpu_down_write);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
void percpu_up_write(struct percpu_rw_semaphore *sem)
{
	rwsem_release(&sem->dep_map, _RET_IP_);

	if (trace_contended_release_enabled() && wq_has_sleeper(&sem->waiters))
		trace_call__contended_release(sem);

	/*
	 * Signal the writer is done, no fast path yet.
	 *
	 * One reason that we cannot just immediately flip to readers_fast is
	 * that new readers might fail to see the results of this writer's
	 * critical section.
	 *
	 * Therefore we force it through the slow path which guarantees an
	 * acquire and thereby guarantees the critical section's consistency.
	 */
	atomic_set_release(&sem->block, 0);

	/*
	 * Prod any pending reader/writer to make progress.
	 */
	__wake_up(&sem->waiters, TASK_NORMAL, 1, sem);

	/*
	 * Once this completes (at least one RCU-sched grace period hence) the
	 * reader fast path will be available again. Safe to use outside the
	 * exclusive write lock because its counting.
	 */
	rcu_sync_exit(&sem->rss);
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(percpu_up_write);

#ifndef CONFIG_RUST_PERCPU_RWSEM_STATE
void __percpu_up_read(struct percpu_rw_semaphore *sem)
{
	lockdep_assert_preemption_disabled();
	/*
	 * After percpu_up_write() completes, rcu_sync_is_idle() can still
	 * return false during the grace period, forcing readers into this
	 * slowpath. Only trace when a writer is actually waiting for
	 * readers to drain.
	 */
	if (trace_contended_release_enabled() && rcuwait_active(&sem->writer))
		trace_call__contended_release(sem);
	/*
	 * slowpath; reader will only ever wake a single blocked
	 * writer.
	 */
	smp_mb(); /* B matches C */
	/*
	 * In other words, if they see our decrement (presumably to
	 * aggregate zero, as that is the only time it matters) they
	 * will also see our critical section.
	 */
	this_cpu_dec(*sem->read_count);
	rcuwait_wake_up(&sem->writer);
}
#endif /* !CONFIG_RUST_PERCPU_RWSEM_STATE */
EXPORT_SYMBOL_GPL(__percpu_up_read);

#ifdef CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST

bool rust_percpu_rwsem_state_test_active(void)
{
	return in_task() &&
	       (!strncmp(current->comm, "kunit_try_catch", TASK_COMM_LEN) ||
		!strncmp(current->comm, "percpu-rwsem-",
			 sizeof("percpu-rwsem-") - 1));
}

void rust_percpu_rwsem_state_test_flush(void)
{
	rcu_barrier();
}

#endif /* CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST */
