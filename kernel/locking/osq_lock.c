// SPDX-License-Identifier: GPL-2.0
#include <linux/percpu.h>
#include <linux/sched.h>
#include <linux/osq_lock.h>
#include <linux/osq-lock-rust.h>

/*
 * An MCS like lock especially tailored for optimistic spinning for sleeping
 * lock implementations (mutex, rwsem, etc).
 *
 * Using a single mcs node per CPU is safe because sleeping locks should not be
 * called from interrupt context and we have preemption disabled while
 * spinning.
 */

struct optimistic_spin_node {
	struct optimistic_spin_node *next, *prev;
	int locked; /* 1 if lock acquired */
	int cpu; /* encoded CPU # + 1 value */
};

static DEFINE_PER_CPU_SHARED_ALIGNED(struct optimistic_spin_node, osq_node);

/*
 * We use the value 0 to represent "no CPU", thus the encoded value
 * will be the CPU number incremented by 1.
 */
static inline int encode_cpu(int cpu_nr)
{
	return cpu_nr + 1;
}

static inline int node_cpu(struct optimistic_spin_node *node)
{
	return node->cpu - 1;
}

static inline struct optimistic_spin_node *decode_cpu(int encoded_cpu_val)
{
	int cpu_nr = encoded_cpu_val - 1;

	return per_cpu_ptr(&osq_node, cpu_nr);
}

#ifdef CONFIG_RUST_OSQ_WAIT_QUEUE_STATE

int rust_helper_osq_current_encoded_cpu(void)
{
	return encode_cpu(smp_processor_id());
}

struct optimistic_spin_node *rust_helper_osq_current_node(void)
{
	return this_cpu_ptr(&osq_node);
}

struct optimistic_spin_node *rust_helper_osq_decode_cpu(int encoded_cpu_val)
{
	return decode_cpu(encoded_cpu_val);
}

void rust_helper_osq_init_node(struct optimistic_spin_node *node,
			       int encoded_cpu_val)
{
	node->locked = 0;
	node->next = NULL;
	node->cpu = encoded_cpu_val;
}

int rust_helper_osq_exchange_tail(struct optimistic_spin_queue *lock,
				  int encoded_cpu)
{
	return atomic_xchg(&lock->tail, encoded_cpu);
}

void rust_helper_osq_set_prev(struct optimistic_spin_node *node,
			      struct optimistic_spin_node *prev)
{
	node->prev = prev;
}

void rust_helper_osq_write_memory_barrier(void)
{
	/*
	 * Publish `node` and its predecessor before linking the node into the
	 * per-CPU successor chain.
	 */
	smp_wmb();
}

void rust_helper_osq_link_next(struct optimistic_spin_node *prev,
			       struct optimistic_spin_node *node)
{
	WRITE_ONCE(prev->next, node);
}

static inline bool osq_wait_cancelled(struct optimistic_spin_node *node,
				      bool cancel)
{
	return cancel || need_resched() ||
	       vcpu_is_preempted(node_cpu(node->prev));
}

bool rust_helper_osq_wait_locked(struct optimistic_spin_node *node, bool cancel)
{
	return smp_cond_load_relaxed(&node->locked,
				     VAL || osq_wait_cancelled(node, cancel));
}

bool rust_helper_osq_prev_next_is(struct optimistic_spin_node *prev,
				  struct optimistic_spin_node *node)
{
	/*
	 * The successor link is intentionally read without locking before the
	 * matching compare-exchange below attempts to remove this node.
	 */
	return data_race(prev->next) == node;
}

bool rust_helper_osq_try_unlink_prev_next(struct optimistic_spin_node *prev,
					  struct optimistic_spin_node *node)
{
	return cmpxchg(&prev->next, node, NULL) == node;
}

bool rust_helper_osq_load_locked_acquire(struct optimistic_spin_node *node)
{
	/*
	 * This acquire load pairs with the predecessor's release handoff.
	 */
	return smp_load_acquire(&node->locked);
}

struct optimistic_spin_node *
rust_helper_osq_read_prev(struct optimistic_spin_node *node)
{
	return READ_ONCE(node->prev);
}

int rust_helper_osq_read_node_cpu(struct optimistic_spin_node *node)
{
	return node->cpu;
}

int rust_helper_osq_read_tail(struct optimistic_spin_queue *lock)
{
	return atomic_read(&lock->tail);
}

bool rust_helper_osq_try_claim_tail(struct optimistic_spin_queue *lock,
				    int encoded_cpu, int old_cpu)
{
	return atomic_cmpxchg_acquire(&lock->tail, encoded_cpu, old_cpu) ==
	       encoded_cpu;
}

struct optimistic_spin_node *
rust_helper_osq_take_next(struct optimistic_spin_node *node)
{
	if (node->next)
		return xchg(&node->next, NULL);
	return NULL;
}

void rust_helper_osq_relax(void)
{
	cpu_relax();
}

void rust_helper_osq_write_next_prev(struct optimistic_spin_node *next,
				     struct optimistic_spin_node *prev)
{
	WRITE_ONCE(next->prev, prev);
}

bool rust_helper_osq_try_unlock_tail(struct optimistic_spin_queue *lock,
				     int encoded_cpu)
{
	return atomic_try_cmpxchg_release(&lock->tail, &encoded_cpu,
					  OSQ_UNLOCKED_VAL);
}

void rust_helper_osq_mark_next_locked(struct optimistic_spin_node *next)
{
	WRITE_ONCE(next->locked, 1);
}

#else /* CONFIG_RUST_OSQ_WAIT_QUEUE_STATE */

/*
 * Get a stable @node->next pointer, either for unlock() or unqueue() purposes.
 * Can return NULL in case we were the last queued and we updated @lock instead.
 *
 * If osq_lock() is being cancelled there must be a previous node
 * and 'old_cpu' is its CPU #.
 * For osq_unlock() there is never a previous node and old_cpu is
 * set to OSQ_UNLOCKED_VAL.
 */
static inline struct optimistic_spin_node *
osq_wait_next(struct optimistic_spin_queue *lock,
	      struct optimistic_spin_node *node,
	      int old_cpu)
{
	int curr = encode_cpu(smp_processor_id());

	for (;;) {
		if (atomic_read(&lock->tail) == curr &&
		    atomic_cmpxchg_acquire(&lock->tail, curr, old_cpu) == curr) {
			/*
			 * We were the last queued, we moved @lock back. @prev
			 * will now observe @lock and will complete its
			 * unlock()/unqueue().
			 */
			return NULL;
		}

		/*
		 * We must xchg() the @node->next value, because if we were to
		 * leave it in, a concurrent unlock()/unqueue() from
		 * @node->next might complete Step-A and think its @prev is
		 * still valid.
		 *
		 * If the concurrent unlock()/unqueue() wins the race, we'll
		 * wait for either @lock to point to us, through its Step-B, or
		 * wait for a new @node->next from its Step-C.
		 */
		if (node->next) {
			struct optimistic_spin_node *next;

			next = xchg(&node->next, NULL);
			if (next)
				return next;
		}

		cpu_relax();
	}
}

bool osq_lock(struct optimistic_spin_queue *lock)
{
	struct optimistic_spin_node *node = this_cpu_ptr(&osq_node);
	struct optimistic_spin_node *prev, *next;
	int curr = encode_cpu(smp_processor_id());
	int old;

	node->locked = 0;
	node->next = NULL;
	node->cpu = curr;

	/*
	 * We need both ACQUIRE (pairs with corresponding RELEASE in
	 * unlock() uncontended, or fastpath) and RELEASE (to publish
	 * the node fields we just initialised) semantics when updating
	 * the lock tail.
	 */
	old = atomic_xchg(&lock->tail, curr);
	if (old == OSQ_UNLOCKED_VAL)
		return true;

	prev = decode_cpu(old);
	node->prev = prev;

	/*
	 * osq_lock()			unqueue
	 *
	 * node->prev = prev		osq_wait_next()
	 * WMB				MB
	 * prev->next = node		next->prev = prev // unqueue-C
	 *
	 * Here 'node->prev' and 'next->prev' are the same variable and we need
	 * to ensure these stores happen in-order to avoid corrupting the list.
	 */
	smp_wmb();

	WRITE_ONCE(prev->next, node);

	/*
	 * Normally @prev is untouchable after the above store; because at that
	 * moment unlock can proceed and wipe the node element from stack.
	 *
	 * However, since our nodes are static per-cpu storage, we're
	 * guaranteed their existence -- this allows us to apply
	 * cmpxchg in an attempt to undo our queueing.
	 */

	/*
	 * Wait to acquire the lock or cancellation. Note that need_resched()
	 * will come with an IPI, which will wake smp_cond_load_relaxed() if it
	 * is implemented with a monitor-wait. vcpu_is_preempted() relies on
	 * polling, be careful.
	 */
	if (smp_cond_load_relaxed(&node->locked, VAL || need_resched() ||
				  vcpu_is_preempted(node_cpu(node->prev))))
		return true;

	/* unqueue */
	/*
	 * Step - A  -- stabilize @prev
	 *
	 * Undo our @prev->next assignment; this will make @prev's
	 * unlock()/unqueue() wait for a next pointer since @lock points to us
	 * (or later).
	 */

	for (;;) {
		/*
		 * cpu_relax() below implies a compiler barrier which would
		 * prevent this comparison being optimized away.
		 */
		if (data_race(prev->next) == node &&
		    cmpxchg(&prev->next, node, NULL) == node)
			break;

		/*
		 * We can only fail the cmpxchg() racing against an unlock(),
		 * in which case we should observe @node->locked becoming
		 * true.
		 */
		if (smp_load_acquire(&node->locked))
			return true;

		cpu_relax();

		/*
		 * Or we race against a concurrent unqueue()'s step-B, in which
		 * case its step-C will write us a new @node->prev pointer.
		 */
		prev = READ_ONCE(node->prev);
	}

	/*
	 * Step - B -- stabilize @next
	 *
	 * Similar to unlock(), wait for @node->next or move @lock from @node
	 * back to @prev.
	 */

	next = osq_wait_next(lock, node, prev->cpu);
	if (!next)
		return false;

	/*
	 * Step - C -- unlink
	 *
	 * @prev is stable because its still waiting for a new @prev->next
	 * pointer, @next is stable because our @node->next pointer is NULL and
	 * it will wait in Step-A.
	 */

	WRITE_ONCE(next->prev, prev);
	WRITE_ONCE(prev->next, next);

	return false;
}

void osq_unlock(struct optimistic_spin_queue *lock)
{
	struct optimistic_spin_node *node, *next;
	int curr = encode_cpu(smp_processor_id());

	/*
	 * Fast path for the uncontended case.
	 */
	if (atomic_try_cmpxchg_release(&lock->tail, &curr, OSQ_UNLOCKED_VAL))
		return;

	/*
	 * Second most likely case.
	 */
	node = this_cpu_ptr(&osq_node);
	next = xchg(&node->next, NULL);
	if (next) {
		WRITE_ONCE(next->locked, 1);
		return;
	}

	next = osq_wait_next(lock, node, OSQ_UNLOCKED_VAL);
	if (next)
		WRITE_ONCE(next->locked, 1);
}

#endif /* CONFIG_RUST_OSQ_WAIT_QUEUE_STATE */
