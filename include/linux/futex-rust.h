/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FUTEX_RUST_H
#define _LINUX_FUTEX_RUST_H

#include <linux/ktime.h>
#include <linux/types.h>
#include <linux/uaccess.h>

struct futex_bucket_ref;
struct futex_hash_bucket;
struct futex_pi_state;
struct futex_q;
struct hrtimer_sleeper;
struct restart_block;
struct rt_mutex_base;
struct rt_mutex_waiter;
struct task_struct;
struct wake_q_head;
union futex_key;

#ifdef CONFIG_FUTEX
int futex_wake(u32 __user *uaddr, unsigned int flags, void __user *pop,
	       int nr_wake, u32 bitset);
int futex_wake_op(u32 __user *uaddr1, unsigned int flags, u32 __user *uaddr2,
		  int nr_wake, int nr_wake2, int op);
int __futex_wait(u32 __user *uaddr, unsigned int flags, u32 val,
		 struct hrtimer_sleeper *to, u32 bitset);
int futex_wait(u32 __user *uaddr, unsigned int flags, u32 val,
	       ktime_t *abs_time, u32 bitset);
int futex_wait_requeue_pi(u32 __user *uaddr, unsigned int flags, u32 val,
			  ktime_t *abs_time, u32 bitset, u32 __user *uaddr2);
int futex_requeue(u32 __user *uaddr1, unsigned int flags1, u32 __user *uaddr2,
		  unsigned int flags2, int nr_wake, int nr_requeue, u32 *cmpval,
		  int requeue_pi);
int futex_lock_pi(u32 __user *uaddr, unsigned int flags, ktime_t *time,
		  int trylock);
int futex_unlock_pi(u32 __user *uaddr, unsigned int flags, void __user *pop);
#endif

#ifdef CONFIG_RUST_FUTEX_WAIT_WAKE

#define RUST_FUTEX_FLAGS_STRICT 0x0100
#define RUST_FUTEX_WAIT_WAKE_FLAGS_SHARED 0x0010

#define RUST_FUTEX_WAKE_SKIP 0
#define RUST_FUTEX_WAKE_REJECT 1
#define RUST_FUTEX_WAKE_TASK 2

#define RUST_FUTEX_WAIT_RETRY 0
#define RUST_FUTEX_WAIT_WOKEN 1
#define RUST_FUTEX_WAIT_TIMEOUT 2
#define RUST_FUTEX_WAIT_SIGNAL 3

#define RUST_FUTEX_STAGE_ENTRY 0
#define RUST_FUTEX_STAGE_WAKE_EARLY 1
#define RUST_FUTEX_STAGE_WAKE_KEY 2
#define RUST_FUTEX_STAGE_WAKE_BUCKET 3
#define RUST_FUTEX_STAGE_WAKE_PENDING 4
#define RUST_FUTEX_STAGE_WAKE_LOCKED 5
#define RUST_FUTEX_STAGE_WAKE_COMMIT 6
#define RUST_FUTEX_STAGE_WAKE_COMPLETE 7
#define RUST_FUTEX_STAGE_WAIT_SETUP 8
#define RUST_FUTEX_STAGE_WAIT_SLEEP 9
#define RUST_FUTEX_STAGE_WAIT_WOKEN 10
#define RUST_FUTEX_STAGE_WAIT_TIMEOUT 11
#define RUST_FUTEX_STAGE_WAIT_SIGNAL 12
#define RUST_FUTEX_STAGE_WAIT_RETRY 13
#define RUST_FUTEX_STAGE_WAIT_COMPLETE 14
#define RUST_FUTEX_STAGE_TIMER 15
#define RUST_FUTEX_STAGE_RESTART 16
#define RUST_FUTEX_STAGE_WAKE_OP_ENTRY 17
#define RUST_FUTEX_STAGE_WAKE_OP_KEY 18
#define RUST_FUTEX_STAGE_WAKE_OP_LOCKED 19
#define RUST_FUTEX_STAGE_WAKE_OP_ATOMIC 20
#define RUST_FUTEX_STAGE_WAKE_OP_RETRY_PRIVATE 21
#define RUST_FUTEX_STAGE_WAKE_OP_RETRY_SHARED 22
#define RUST_FUTEX_STAGE_WAKE_OP_WAKE1 23
#define RUST_FUTEX_STAGE_WAKE_OP_WAKE2 24
#define RUST_FUTEX_STAGE_WAKE_OP_COMMIT 25
#define RUST_FUTEX_STAGE_WAKE_OP_COMPLETE 26
#define RUST_FUTEX_STAGE_COUNT 27

struct rust_futex_wake_iter {
	struct futex_hash_bucket *hb;
	struct futex_q *next;
};

void rust_helper_futex_key_init(union futex_key *key);
int rust_helper_futex_get_key(u32 __user *uaddr, unsigned int flags,
			      union futex_key *key);
int rust_helper_futex_get_key_write(u32 __user *uaddr, unsigned int flags,
				    union futex_key *key);
bool rust_helper_futex_robust_unlock(u32 __user *uaddr, unsigned int flags,
				     void __user *pop);
void rust_helper_futex_hash(union futex_key *key,
			    struct futex_bucket_ref *bucket);
struct futex_hash_bucket *
rust_helper_futex_bucket_hb(struct futex_bucket_ref *bucket);
void rust_helper_futex_bucket_put(struct futex_bucket_ref *bucket);
bool rust_helper_futex_waiters_pending(struct futex_hash_bucket *hb);
void rust_helper_futex_bucket_lock(struct futex_hash_bucket *hb);
void rust_helper_futex_bucket_unlock(struct futex_hash_bucket *hb);
void rust_helper_futex_double_lock(struct futex_hash_bucket *hb1,
				   struct futex_hash_bucket *hb2);
void rust_helper_futex_double_unlock(struct futex_hash_bucket *hb1,
				     struct futex_hash_bucket *hb2);
int rust_helper_futex_wake_op_atomic(u32 __user *uaddr, unsigned int op);
int rust_helper_futex_fault_in_user_writeable(u32 __user *uaddr);
void rust_helper_futex_cond_resched(void);
void rust_helper_futex_wake_q_init(struct wake_q_head *wake_q);
void rust_helper_futex_wake_q_flush(struct wake_q_head *wake_q);
void rust_helper_futex_wake_iter_init(struct rust_futex_wake_iter *iter,
				      struct futex_hash_bucket *hb);
struct futex_q *
rust_helper_futex_wake_iter_next(struct rust_futex_wake_iter *iter);
bool rust_helper_futex_q_matches(struct futex_q *q, union futex_key *key);
bool rust_helper_futex_q_has_pi(struct futex_q *q);
u32 rust_helper_futex_q_bitset(struct futex_q *q);
void rust_helper_futex_q_wake(struct wake_q_head *wake_q, struct futex_q *q);
void rust_helper_futex_wait_init(struct futex_q *q, u32 bitset);
int rust_helper_futex_wait_setup(u32 __user *uaddr, u32 val, unsigned int flags,
				 struct futex_q *q, union futex_key *key2,
				 struct task_struct *task);
void rust_helper_futex_do_wait(struct futex_q *q,
			       struct hrtimer_sleeper *timeout);
int rust_helper_futex_unqueue(struct futex_q *q);
bool rust_helper_futex_signal_pending(void);
bool rust_helper_futex_timer_expired(struct hrtimer_sleeper *timeout);
struct hrtimer_sleeper *rust_helper_futex_setup_timer(
	ktime_t *abs_time, struct hrtimer_sleeper *timeout, unsigned int flags);
void rust_helper_futex_destroy_timer(struct hrtimer_sleeper *timeout);
int rust_helper_futex_set_restart(struct task_struct *task, u32 __user *uaddr,
				  unsigned int flags, u32 val,
				  ktime_t *abs_time, u32 bitset);

#ifdef CONFIG_KUNIT
unsigned int rust_futex_test_wake_entry(bool match, bool pi, bool bitset_match);
bool rust_futex_test_wake_limit(int woken, int limit);
unsigned int rust_futex_test_wait_step(bool woken, bool timed_out,
				       bool signal_pending);
void rust_futex_test_reset(void);
unsigned int rust_futex_test_count(unsigned int stage);
unsigned int rust_futex_test_failure_count(void);
void rust_futex_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_FUTEX_WAIT_WAKE */

#ifdef CONFIG_FUTEX_REQUEUE_KUNIT_TEST
unsigned int futex_requeue_test_waiter_count(u32 __user *uaddr,
					     unsigned int flags);
#endif

#ifdef CONFIG_RUST_FUTEX_REQUEUE

#define RUST_FUTEX_FLAGS_SHARED 0x0010

#define RUST_FUTEX_REQUEUE_RT_MUTEX_WAITER_SIZE 256

#define RUST_FUTEX_REQUEUE_WAKE 0
#define RUST_FUTEX_REQUEUE_MOVE 1

#define RUST_FUTEX_REQUEUE_PLAIN 0
#define RUST_FUTEX_REQUEUE_PI 1
#define RUST_FUTEX_REQUEUE_INVALID 2

#define RUST_FUTEX_REQUEUE_PROXY_CONTINUE 0
#define RUST_FUTEX_REQUEUE_PROXY_WOKEN 1
#define RUST_FUTEX_REQUEUE_PROXY_FAULT 2
#define RUST_FUTEX_REQUEUE_PROXY_RETRY 3
#define RUST_FUTEX_REQUEUE_PROXY_STOP 4

#define RUST_FUTEX_REQUEUE_STAGE_ENTRY 0
#define RUST_FUTEX_REQUEUE_STAGE_VALIDATE 1
#define RUST_FUTEX_REQUEUE_STAGE_PI_PREPARE 2
#define RUST_FUTEX_REQUEUE_STAGE_KEY1 3
#define RUST_FUTEX_REQUEUE_STAGE_KEY2 4
#define RUST_FUTEX_REQUEUE_STAGE_BUCKETS 5
#define RUST_FUTEX_REQUEUE_STAGE_LOCKED 6
#define RUST_FUTEX_REQUEUE_STAGE_COMPARE 7
#define RUST_FUTEX_REQUEUE_STAGE_PROXY 8
#define RUST_FUTEX_REQUEUE_STAGE_WAKE 9
#define RUST_FUTEX_REQUEUE_STAGE_MOVE 10
#define RUST_FUTEX_REQUEUE_STAGE_COMPLETE 11
#define RUST_FUTEX_REQUEUE_STAGE_RETRY_PRIVATE 12
#define RUST_FUTEX_REQUEUE_STAGE_RETRY_SHARED 13
#define RUST_FUTEX_REQUEUE_STAGE_FLUSH 14
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_ENTRY 15
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_VALIDATE 16
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_TIMER 17
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_KEY 18
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_WAITER 19
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_SETUP 20
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_SLEEP 21
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_SYNC 22
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_EARLY 23
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_EARLY_RESULT 24
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_LOCKED 25
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_DONE 26
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_FIXUP 27
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_DROP 28
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_INVALID 29
#define RUST_FUTEX_REQUEUE_STAGE_WAIT_COMPLETE 30
#define RUST_FUTEX_REQUEUE_STAGE_COUNT 31

#define RUST_FUTEX_REQUEUE_WAIT_EARLY 0
#define RUST_FUTEX_REQUEUE_WAIT_LOCKED 1
#define RUST_FUTEX_REQUEUE_WAIT_DONE 2
#define RUST_FUTEX_REQUEUE_WAIT_INVALID 3

struct rust_futex_requeue_iter {
	struct futex_hash_bucket *hb;
	struct futex_q *next;
};

void rust_helper_futex_requeue_key_init(union futex_key *key);
int rust_helper_futex_requeue_get_key(u32 __user *uaddr, unsigned int flags,
				      union futex_key *key, bool write);
bool rust_helper_futex_requeue_key_match(union futex_key *key1,
					 union futex_key *key2);
void rust_helper_futex_requeue_hash(union futex_key *key,
				    struct futex_bucket_ref *bucket);
struct futex_hash_bucket *
rust_helper_futex_requeue_bucket_hb(struct futex_bucket_ref *bucket);
void rust_helper_futex_requeue_bucket_put(struct futex_bucket_ref *bucket);
void rust_helper_futex_requeue_waiters_inc(struct futex_hash_bucket *hb);
void rust_helper_futex_requeue_waiters_dec(struct futex_hash_bucket *hb);
void rust_helper_futex_requeue_double_lock(struct futex_hash_bucket *hb1,
					   struct futex_hash_bucket *hb2);
void rust_helper_futex_requeue_double_unlock(struct futex_hash_bucket *hb1,
					     struct futex_hash_bucket *hb2);
int rust_helper_futex_requeue_value_locked(u32 __user *uaddr, u32 *value);
int rust_helper_futex_requeue_user_value(u32 __user *uaddr, u32 *value);
int rust_helper_futex_requeue_fault_in_writeable(u32 __user *uaddr);
void rust_helper_futex_requeue_wait_owner(int ret, struct task_struct *exiting);
void rust_helper_futex_requeue_cond_resched(void);
bool rust_helper_futex_requeue_pi_capable(void);
int rust_helper_futex_requeue_refill_pi_state(void);
bool rust_helper_futex_requeue_should_fail_pi(void);
struct futex_q *
rust_helper_futex_requeue_top_waiter(struct futex_hash_bucket *hb,
				     union futex_key *key);
void rust_helper_futex_requeue_iter_init(struct rust_futex_requeue_iter *iter,
					 struct futex_hash_bucket *hb);
struct futex_q *
rust_helper_futex_requeue_iter_next(struct rust_futex_requeue_iter *iter);
bool rust_helper_futex_requeue_q_matches(struct futex_q *q,
					 union futex_key *key);
unsigned int rust_helper_futex_requeue_q_kind(struct futex_q *q);
bool rust_helper_futex_requeue_q_target_matches(struct futex_q *q,
						union futex_key *key);
void rust_helper_futex_requeue_q_wake(struct wake_q_head *wake_q,
				      struct futex_q *q);
void rust_helper_futex_requeue_move(struct futex_q *q,
				    struct futex_hash_bucket *hb1,
				    struct futex_hash_bucket *hb2,
				    union futex_key *key2);
bool rust_helper_futex_requeue_pi_prepare(struct futex_q *q,
					  struct futex_pi_state *pi_state);
void rust_helper_futex_requeue_pi_complete(struct futex_q *q, int locked);
void rust_helper_futex_requeue_drop_top(struct futex_q *q,
					struct futex_hash_bucket *hb);
struct task_struct *rust_helper_futex_requeue_q_task(struct futex_q *q);
void rust_helper_futex_requeue_get_pi_state(struct futex_pi_state *pi_state);
void rust_helper_futex_requeue_put_pi_state(struct futex_pi_state *pi_state);
int rust_helper_futex_requeue_lock_pi_atomic(
	u32 __user *uaddr, struct futex_hash_bucket *hb, union futex_key *key,
	struct futex_pi_state **pi_state, struct task_struct *task,
	struct task_struct **exiting, int set_waiters);
int rust_helper_futex_requeue_start_proxy_lock(struct futex_pi_state *pi_state,
					       struct futex_q *q);
void rust_helper_futex_requeue_clear_q_pi_state(struct futex_q *q);
void rust_helper_futex_requeue_pi_wake(struct futex_q *q, union futex_key *key,
				       struct futex_hash_bucket *hb);
void rust_helper_futex_requeue_wake_q_init(struct wake_q_head *wake_q);
void rust_helper_futex_requeue_wake_q_flush(struct wake_q_head *wake_q);
void rust_helper_futex_requeue_rt_waiter_init(struct rt_mutex_waiter *waiter);
void rust_helper_futex_requeue_wait_q_init(struct futex_q *q);
void rust_helper_futex_requeue_q_configure(struct futex_q *q, u32 bitset,
					   struct rt_mutex_waiter *rt_waiter,
					   union futex_key *key2);
struct hrtimer_sleeper *
rust_helper_futex_wait_timer(ktime_t *abs_time, struct hrtimer_sleeper *timeout,
			     unsigned int flags);
void rust_helper_futex_requeue_destroy_timer(struct hrtimer_sleeper *timeout);
int rust_helper_futex_requeue_wait_setup(u32 __user *uaddr, u32 val,
					 unsigned int flags, struct futex_q *q,
					 union futex_key *key2,
					 struct task_struct *task);
void rust_helper_futex_requeue_do_wait(struct futex_q *q,
				       struct hrtimer_sleeper *timeout);
unsigned int rust_helper_futex_requeue_wait_state(struct futex_q *q);
union futex_key *rust_helper_futex_requeue_wait_q_key(struct futex_q *q);
void rust_helper_futex_requeue_bucket_lock(struct futex_hash_bucket *hb);
void rust_helper_futex_requeue_bucket_unlock(struct futex_hash_bucket *hb);
void rust_helper_futex_requeue_early_unqueue(struct futex_q *q,
					     struct futex_hash_bucket *hb);
bool rust_helper_futex_requeue_timer_expired(struct hrtimer_sleeper *timeout);
bool rust_helper_futex_requeue_signal_pending(void);
bool rust_helper_futex_requeue_wait_q_fixup_needed(struct futex_q *q);
void rust_helper_futex_requeue_wait_q_lock(struct futex_q *q);
void rust_helper_futex_requeue_wait_q_unlock(struct futex_q *q);
int rust_helper_futex_requeue_fixup_pi_owner(u32 __user *uaddr,
					     struct futex_q *q, bool locked);
void rust_helper_futex_requeue_wait_q_put_pi_state(struct futex_q *q);
struct rt_mutex_base *
rust_helper_futex_requeue_wait_q_pi_mutex(struct futex_q *q);
int rust_helper_futex_requeue_wait_proxy_lock(struct rt_mutex_base *pi_mutex,
					      struct hrtimer_sleeper *timeout,
					      struct rt_mutex_waiter *rt_waiter);
bool rust_helper_futex_requeue_proxy_cleanup(struct rt_mutex_base *pi_mutex,
					     struct rt_mutex_waiter *rt_waiter);
void rust_helper_futex_requeue_free_waiter(struct rt_mutex_waiter *rt_waiter);
void rust_helper_futex_requeue_unqueue_pi(struct futex_q *q);
void rust_helper_futex_requeue_put_drop_fph(struct futex_q *q);

#ifdef CONFIG_FUTEX_REQUEUE_KUNIT_TEST
unsigned int rust_futex_requeue_test_action(int task_count, int nr_wake);
bool rust_futex_requeue_test_limit(int task_count, int nr_wake, int nr_requeue);
unsigned int rust_futex_requeue_test_proxy_step(int ret);
void rust_futex_requeue_test_reset(void);
unsigned int rust_futex_requeue_test_count(unsigned int stage);
unsigned int rust_futex_requeue_test_failure_count(void);
void rust_futex_requeue_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_FUTEX_REQUEUE */

#ifdef CONFIG_RUST_FUTEX_PI_OWNER

#define RUST_FUTEX_PI_OWNER_ATTACH 0
#define RUST_FUTEX_PI_OWNER_INVALID 1

#define RUST_FUTEX_PI_OWNER_STATE_CONTINUE 0
#define RUST_FUTEX_PI_OWNER_STATE_EXITING 1
#define RUST_FUTEX_PI_OWNER_STATE_EXIT_RACE 2

#define RUST_FUTEX_PI_OWNER_STAGE_ENTRY 0
#define RUST_FUTEX_PI_OWNER_STAGE_READ 1
#define RUST_FUTEX_PI_OWNER_STAGE_FAULT_CHECK 2
#define RUST_FUTEX_PI_OWNER_STAGE_DEADLOCK 3
#define RUST_FUTEX_PI_OWNER_STAGE_EXISTING_STATE 4
#define RUST_FUTEX_PI_OWNER_STAGE_TAKEOVER 5
#define RUST_FUTEX_PI_OWNER_STAGE_UPDATE 6
#define RUST_FUTEX_PI_OWNER_STAGE_FIRST_WAITER 7
#define RUST_FUTEX_PI_OWNER_STAGE_OWNER_LOOKUP 8
#define RUST_FUTEX_PI_OWNER_STAGE_OWNER_STATE 9
#define RUST_FUTEX_PI_OWNER_STAGE_EXIT_RACE 10
#define RUST_FUTEX_PI_OWNER_STAGE_ATTACH_OWNER 11
#define RUST_FUTEX_PI_OWNER_STAGE_COMPLETE 12
#define RUST_FUTEX_PI_OWNER_STAGE_COUNT 13

int rust_helper_futex_pi_owner_read_locked(u32 __user *uaddr, u32 *value);
bool rust_helper_futex_pi_owner_should_fail(void);
int rust_helper_futex_pi_owner_task_pid(struct task_struct *task);
struct futex_q *
rust_helper_futex_pi_owner_top_waiter(struct futex_hash_bucket *hb,
				      union futex_key *key);
struct futex_pi_state *rust_helper_futex_pi_owner_q_state(struct futex_q *q);
void rust_helper_futex_pi_owner_validate_ref(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_owner_wait_lock(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_owner_wait_unlock(struct futex_pi_state *pi_state);
struct task_struct *
rust_helper_futex_pi_owner_pi_owner(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_owner_get(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_owner_put(struct futex_pi_state *pi_state);
struct task_struct *rust_helper_futex_pi_owner_find_task(int pid);
void rust_helper_futex_pi_owner_put_task(struct task_struct *task);
bool rust_helper_futex_pi_owner_task_is_kthread(struct task_struct *task);
void rust_helper_futex_pi_owner_task_pi_lock(struct task_struct *task);
void rust_helper_futex_pi_owner_task_pi_unlock(struct task_struct *task);
unsigned int rust_helper_futex_pi_owner_task_state(struct task_struct *task);
bool rust_helper_futex_pi_owner_key_matches_task(struct task_struct *task,
						 union futex_key *key);
struct futex_pi_state *rust_helper_futex_pi_owner_alloc(void);
void rust_helper_futex_pi_owner_init_proxy(struct futex_pi_state *pi_state,
					   struct task_struct *task);
void rust_helper_futex_pi_owner_store_key(struct futex_pi_state *pi_state,
					  union futex_key *key);
void rust_helper_futex_pi_owner_attach_new(struct futex_pi_state *pi_state,
					   struct task_struct *task);
int rust_helper_futex_pi_owner_cmpxchg(u32 __user *uaddr, u32 expected, u32 new,
				       u32 *curval);

#ifdef CONFIG_FUTEX_PI_OWNER_KUNIT_TEST
unsigned int rust_futex_pi_owner_test_attach_action(u32 uval, bool has_owner,
						    int owner_tid);
unsigned int rust_futex_pi_owner_test_state_action(unsigned int state);
unsigned int rust_futex_pi_owner_test_update_action(int ret, u32 curval,
						    u32 expected);
void rust_futex_pi_owner_test_reset(void);
unsigned int rust_futex_pi_owner_test_count(unsigned int stage);
unsigned int rust_futex_pi_owner_test_failure_count(void);
void rust_futex_pi_owner_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_FUTEX_PI_OWNER */

#ifdef CONFIG_RUST_FUTEX_PI_STATE

#define RUST_FUTEX_PI_STATE_RT_MUTEX_WAITER_SIZE 256

#define RUST_FUTEX_PI_STATE_FLAG_SHARED 0x0010
#define RUST_FUTEX_PI_STATE_FLAG_ROBUST_UNLOCK 0x0400

#define RUST_FUTEX_PI_STATE_HANDOFF_OK 0
#define RUST_FUTEX_PI_STATE_HANDOFF_RETRY 1
#define RUST_FUTEX_PI_STATE_HANDOFF_INVALID 2

#define RUST_FUTEX_PI_STATE_LOCK_ENTRY 0
#define RUST_FUTEX_PI_STATE_LOCK_VALIDATE 1
#define RUST_FUTEX_PI_STATE_LOCK_CACHE 2
#define RUST_FUTEX_PI_STATE_LOCK_TIMER 3
#define RUST_FUTEX_PI_STATE_LOCK_KEY 4
#define RUST_FUTEX_PI_STATE_LOCK_BUCKET 5
#define RUST_FUTEX_PI_STATE_LOCK_ATOMIC 6
#define RUST_FUTEX_PI_STATE_LOCK_ACQUIRE 7
#define RUST_FUTEX_PI_STATE_LOCK_QUEUE 8
#define RUST_FUTEX_PI_STATE_LOCK_TRYLOCK 9
#define RUST_FUTEX_PI_STATE_LOCK_WAITER 10
#define RUST_FUTEX_PI_STATE_LOCK_PROXY 11
#define RUST_FUTEX_PI_STATE_LOCK_WAIT 12
#define RUST_FUTEX_PI_STATE_LOCK_CLEANUP 13
#define RUST_FUTEX_PI_STATE_LOCK_FIXUP 14
#define RUST_FUTEX_PI_STATE_LOCK_RELEASE 15
#define RUST_FUTEX_PI_STATE_LOCK_FAULT 16
#define RUST_FUTEX_PI_STATE_LOCK_RETRY 17
#define RUST_FUTEX_PI_STATE_UNLOCK_ENTRY 18
#define RUST_FUTEX_PI_STATE_UNLOCK_READ 19
#define RUST_FUTEX_PI_STATE_UNLOCK_KEY 20
#define RUST_FUTEX_PI_STATE_UNLOCK_BUCKET 21
#define RUST_FUTEX_PI_STATE_UNLOCK_TOP 22
#define RUST_FUTEX_PI_STATE_UNLOCK_STATE 23
#define RUST_FUTEX_PI_STATE_UNLOCK_WAIT 24
#define RUST_FUTEX_PI_STATE_UNLOCK_STALE 25
#define RUST_FUTEX_PI_STATE_UNLOCK_HANDOFF 26
#define RUST_FUTEX_PI_STATE_UNLOCK_MODE 27
#define RUST_FUTEX_PI_STATE_UNLOCK_RETRY 28
#define RUST_FUTEX_PI_STATE_UNLOCK_FAULT 29
#define RUST_FUTEX_PI_STATE_UNLOCK_ROBUST 30
#define RUST_FUTEX_PI_STATE_UNLOCK_COMPLETE 31
#define RUST_FUTEX_PI_STATE_STAGE_COUNT 32

bool rust_helper_futex_pi_state_capable(void);
int rust_helper_futex_pi_state_refill(void);
void rust_helper_futex_pi_state_key_init(union futex_key *key);
int rust_helper_futex_pi_state_get_key(u32 __user *uaddr, unsigned int flags,
				       union futex_key *key);
union futex_key *rust_helper_futex_pi_state_q_key(struct futex_q *q);
void rust_helper_futex_pi_state_bucket_get(struct futex_bucket_ref *bucket,
					   union futex_key *key);
void rust_helper_futex_pi_state_bucket_put(struct futex_bucket_ref *bucket);
struct futex_hash_bucket *
rust_helper_futex_pi_state_bucket_hb(struct futex_bucket_ref *bucket);
void rust_helper_futex_pi_state_bucket_put_fph(struct futex_bucket_ref *bucket);
void rust_helper_futex_pi_state_bucket_lock(struct futex_hash_bucket *hb);
void rust_helper_futex_pi_state_bucket_unlock(struct futex_hash_bucket *hb);
void rust_helper_futex_pi_state_q_init(struct futex_q *q);
void rust_helper_futex_pi_state_q_lock(struct futex_q *q,
				       struct futex_hash_bucket *hb);
void rust_helper_futex_pi_state_q_unlock(struct futex_hash_bucket *hb);
void rust_helper_futex_pi_state_q_lockptr_lock(struct futex_q *q);
void rust_helper_futex_pi_state_q_lockptr_unlock(struct futex_q *q);
void rust_helper_futex_pi_state_q_queue(struct futex_q *q,
					struct futex_hash_bucket *hb,
					struct task_struct *task);
struct futex_pi_state **
rust_helper_futex_pi_state_q_pi_state_ptr(struct futex_q *q);
void rust_helper_futex_pi_state_q_set_drop_fph(struct futex_q *q,
					       union futex_key *key);
void rust_helper_futex_pi_state_q_put_drop_fph(struct futex_q *q);
void rust_helper_futex_pi_state_q_unqueue_pi(struct futex_q *q);
void rust_helper_futex_pi_state_wait_owner(int ret,
					   struct task_struct *exiting);
void rust_helper_futex_pi_state_cond_resched(void);
int rust_helper_futex_pi_state_fault_in_writeable(u32 __user *uaddr);
struct hrtimer_sleeper *
rust_helper_futex_pi_state_timer(ktime_t *time, struct hrtimer_sleeper *timeout,
				 unsigned int flags);
void rust_helper_futex_pi_state_destroy_timer(struct hrtimer_sleeper *timeout);
void rust_helper_futex_pi_state_start_timer(struct hrtimer_sleeper *timeout);
void rust_helper_futex_pi_state_rt_waiter_init(struct rt_mutex_waiter *waiter);
int rust_helper_futex_pi_state_proxy_start(struct futex_pi_state *pi_state,
					   struct rt_mutex_waiter *waiter,
					   struct task_struct *task);
int rust_helper_futex_pi_state_wait_proxy(struct futex_pi_state *pi_state,
					  struct hrtimer_sleeper *timeout,
					  struct rt_mutex_waiter *waiter);
bool rust_helper_futex_pi_state_cleanup_proxy(struct futex_pi_state *pi_state,
					      struct rt_mutex_waiter *waiter);
void rust_helper_futex_pi_state_wait_lock(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_state_wait_unlock(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_state_finish_handoff(struct futex_pi_state *pi_state,
					       struct task_struct *new_owner);
struct rt_mutex_waiter *
rust_helper_futex_pi_state_rt_top_waiter(struct futex_pi_state *pi_state);
struct task_struct *
rust_helper_futex_pi_state_rt_owner(struct futex_pi_state *pi_state);
struct task_struct *
rust_helper_futex_pi_state_rt_waiter_task(struct rt_mutex_waiter *waiter);
int rust_helper_futex_pi_state_rt_trylock(struct futex_pi_state *pi_state);
int rust_helper_futex_pi_state_trylock_held(struct futex_pi_state *pi_state);
void rust_helper_futex_pi_state_update_owner(struct futex_pi_state *pi_state,
					     struct task_struct *new_owner);
int rust_helper_futex_pi_state_read_user(u32 __user *uaddr, u32 *value);
void rust_helper_futex_pi_state_warn_once(void);
bool rust_helper_futex_pi_state_robust_clear(void __user *pop,
					     unsigned int flags);

#ifdef CONFIG_FUTEX_PI_OWNER_KUNIT_TEST
unsigned int rust_futex_pi_state_test_handoff_action(u32 curval, u32 uval);
void rust_futex_pi_state_test_reset(void);
unsigned int rust_futex_pi_state_test_count(unsigned int stage);
unsigned int rust_futex_pi_state_test_failure_count(void);
void rust_futex_pi_state_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_FUTEX_PI_STATE */

#ifdef CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT

#define RUST_FUTEX_ROBUST_STAGE_ENTRY 0
#define RUST_FUTEX_ROBUST_STAGE_HEAD 1
#define RUST_FUTEX_ROBUST_STAGE_HEAD_NULL 2
#define RUST_FUTEX_ROBUST_STAGE_ENTRY_FETCH 3
#define RUST_FUTEX_ROBUST_STAGE_OFFSET_FETCH 4
#define RUST_FUTEX_ROBUST_STAGE_PENDING_FETCH 5
#define RUST_FUTEX_ROBUST_STAGE_LOOP 6
#define RUST_FUTEX_ROBUST_STAGE_NEXT_FETCH 7
#define RUST_FUTEX_ROBUST_STAGE_PENDING_SKIP 8
#define RUST_FUTEX_ROBUST_STAGE_DEATH 9
#define RUST_FUTEX_ROBUST_STAGE_DEATH_RETURN 10
#define RUST_FUTEX_ROBUST_STAGE_ADVANCE 11
#define RUST_FUTEX_ROBUST_STAGE_LIMIT 12
#define RUST_FUTEX_ROBUST_STAGE_RESCHED 13
#define RUST_FUTEX_ROBUST_STAGE_PENDING_DEATH 14
#define RUST_FUTEX_ROBUST_STAGE_DONE 15
#define RUST_FUTEX_ROBUST_STAGE_COUNT 16

struct rust_futex_robust_fetch {
	void *entry;
	unsigned int mod;
	bool ok;
};

struct rust_futex_robust_offset {
	long value;
	bool ok;
};

void exit_robust_list(struct task_struct *curr);
#ifdef CONFIG_COMPAT
void compat_exit_robust_list(struct task_struct *curr);
#endif

void *rust_helper_futex_robust_native_head(struct task_struct *curr);
void *rust_helper_futex_robust_native_head_list(void *head);
unsigned long __user *
rust_helper_futex_robust_native_head_next(void *head);
unsigned long __user *
rust_helper_futex_robust_native_head_pending(void *head);
unsigned long __user *
rust_helper_futex_robust_native_entry_next(void *entry);
bool rust_helper_futex_robust_native_fetch(unsigned long __user *link,
					   struct rust_futex_robust_fetch *out);
bool rust_helper_futex_robust_native_offset(void *head,
					    struct rust_futex_robust_offset *out);
void *rust_helper_futex_robust_native_uaddr(void *entry, long offset);
unsigned int rust_helper_futex_robust_limit(void);
void rust_helper_futex_robust_resched(void);
int rust_helper_futex_robust_death(void __user *uaddr,
				   struct task_struct *curr, unsigned int mod,
				   bool pending);

#ifdef CONFIG_COMPAT
void *rust_helper_futex_robust_compat_head(struct task_struct *curr);
void *rust_helper_futex_robust_compat_head_list(void *head);
unsigned int __user *
rust_helper_futex_robust_compat_head_next(void *head);
unsigned int __user *
rust_helper_futex_robust_compat_head_pending(void *head);
unsigned int __user *
rust_helper_futex_robust_compat_entry_next(void *entry);
bool rust_helper_futex_robust_compat_fetch(unsigned int __user *link,
					   struct rust_futex_robust_fetch *out);
bool rust_helper_futex_robust_compat_offset(void *head,
					    struct rust_futex_robust_offset *out);
void *rust_helper_futex_robust_compat_uaddr(void *entry, long offset);
#endif

#ifdef CONFIG_KUNIT
unsigned int rust_futex_robust_test_plan(unsigned int limit,
					 unsigned int entries,
					 bool pending_on_list,
					 unsigned int next_fault,
					 unsigned int death_fault,
					 unsigned int *list_calls,
					 unsigned int *pending_calls);
void rust_futex_robust_test_observe_all(void);
void rust_futex_robust_test_reset(void);
unsigned int rust_futex_robust_test_count(unsigned int stage);
unsigned int rust_futex_robust_test_failure_count(void);
void rust_futex_robust_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT */

#ifdef CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST
void rust_futex_robust_test_exit_native(struct task_struct *task);
#ifdef CONFIG_COMPAT
void rust_futex_robust_test_exit_compat(struct task_struct *task);
#endif
#endif

#endif /* _LINUX_FUTEX_RUST_H */
