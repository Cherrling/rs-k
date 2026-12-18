/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PERCPU_RWSEM_STATE_RUST_H
#define _LINUX_PERCPU_RWSEM_STATE_RUST_H

#include <linux/types.h>

struct lock_class_key;
struct percpu_rw_semaphore;
struct wait_queue_entry;

#if defined(CONFIG_RUST_PERCPU_RWSEM_STATE) || \
	defined(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)
enum {
	RUST_PERCPU_RWSEM_ENTRY_INIT = 1,
	RUST_PERCPU_RWSEM_ENTRY_FREE = 2,
	RUST_PERCPU_RWSEM_ENTRY_DOWN_READ = 3,
	RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED = 4,
	RUST_PERCPU_RWSEM_ENTRY_DOWN_WRITE = 5,
	RUST_PERCPU_RWSEM_ENTRY_UP_WRITE = 6,
	RUST_PERCPU_RWSEM_ENTRY_UP_READ = 7,
	RUST_PERCPU_RWSEM_STAGE_ENTRY = 0,
	RUST_PERCPU_RWSEM_STAGE_PROGRESS = 1,
	RUST_PERCPU_RWSEM_STAGE_ROLLBACK = 2,
	RUST_PERCPU_RWSEM_STAGE_COMPLETE = 3,
};
#endif

#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE

int rust_percpu_rwsem_wake_function(struct wait_queue_entry *wq_entry,
				    unsigned int mode, int wake_flags,
				    void *key);

bool rust_helper_percpu_rwsem_alloc_read_count(struct percpu_rw_semaphore *sem);
bool rust_helper_percpu_rwsem_has_read_count(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_free_read_count(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_clear_read_count(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_sync_init(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_sync_dtor(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_wait_init(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_waiters_init(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_block_init(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_lockdep_init(struct percpu_rw_semaphore *sem,
					   const char *name,
					   struct lock_class_key *key);

int rust_helper_percpu_rwsem_block_read(struct percpu_rw_semaphore *sem);
int rust_helper_percpu_rwsem_block_acquire(struct percpu_rw_semaphore *sem);
int rust_helper_percpu_rwsem_block_try_set(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_block_clear(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_reader_inc(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_reader_dec(struct percpu_rw_semaphore *sem);
unsigned int
rust_helper_percpu_rwsem_reader_sum(struct percpu_rw_semaphore *sem);
unsigned int
rust_helper_percpu_rwsem_reader_sum_data_race(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_memory_barrier(void);

void rust_helper_percpu_rwsem_rcu_sync_enter(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_sync_exit(struct percpu_rw_semaphore *sem);
int rust_helper_percpu_rwsem_rcu_wait_active(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_wait_wake(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_wait_prep(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_rcu_wait_finish(struct percpu_rw_semaphore *sem);

void rust_helper_percpu_rwsem_waiters_lock(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_waiters_unlock(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_wait_entry_init(struct wait_queue_entry *entry);
void rust_helper_percpu_rwsem_wait_kind(struct wait_queue_entry *entry,
					bool reader);
bool rust_helper_percpu_rwsem_is_reader(struct wait_queue_entry *entry);
void rust_helper_percpu_rwsem_wait_add_tail(struct percpu_rw_semaphore *sem,
					    struct wait_queue_entry *entry);
bool rust_helper_percpu_rwsem_is_acquired(struct wait_queue_entry *entry);
void rust_helper_percpu_rwsem_wake_waiter(struct wait_queue_entry *entry);
void rust_helper_percpu_rwsem_waiters_wake(struct percpu_rw_semaphore *sem);
bool rust_helper_percpu_rwsem_has_sleeper(struct percpu_rw_semaphore *sem);

void rust_helper_percpu_rwsem_set_current_state(unsigned int state);
void rust_helper_percpu_rwsem_schedule(void);
void rust_helper_percpu_rwsem_preempt_disable(void);
void rust_helper_percpu_rwsem_preempt_enable(void);
void rust_helper_percpu_rwsem_preempt_assert(void);
void rust_helper_percpu_rwsem_might_sleep(void);
void rust_helper_percpu_rwsem_dep_acquire(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_dep_release(struct percpu_rw_semaphore *sem);

void rust_helper_percpu_rwsem_trace_read(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_trace_write(struct percpu_rw_semaphore *sem);
void rust_helper_percpu_rwsem_trace_end(struct percpu_rw_semaphore *sem);
bool rust_helper_percpu_rwsem_trace_release_enabled(void);
void rust_helper_percpu_rwsem_trace_release(struct percpu_rw_semaphore *sem);

#ifdef CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST

void rust_percpu_rwsem_state_test_reset(void);
void rust_percpu_rwsem_state_test_fail_next(u32 entry);
void rust_percpu_rwsem_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_percpu_rwsem_state_test_failures(void);
u32 rust_percpu_rwsem_state_test_count(u32 entry, u32 stage);
s64 rust_percpu_rwsem_state_test_run(u32 entry, struct percpu_rw_semaphore *sem,
				     const char *name,
				     struct lock_class_key *key);
bool rust_percpu_rwsem_state_test_state_clear(void);
bool rust_percpu_rwsem_state_test_observe_all(void);

#endif /* CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_PERCPU_RWSEM_STATE */

#ifdef CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST

bool rust_percpu_rwsem_state_test_active(void);
void rust_percpu_rwsem_state_test_flush(void);

#endif /* CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST */

#endif /* _LINUX_PERCPU_RWSEM_STATE_RUST_H */
