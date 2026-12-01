/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FUTEX_RUST_H
#define _LINUX_FUTEX_RUST_H

#include <linux/ktime.h>
#include <linux/types.h>
#include <linux/uaccess.h>

struct futex_bucket_ref;
struct futex_hash_bucket;
struct futex_q;
struct hrtimer_sleeper;
struct restart_block;
struct task_struct;
struct wake_q_head;
union futex_key;

#ifdef CONFIG_FUTEX
int futex_wake(u32 __user *uaddr, unsigned int flags, void __user *pop,
	       int nr_wake, u32 bitset);
int __futex_wait(u32 __user *uaddr, unsigned int flags, u32 val,
		 struct hrtimer_sleeper *to, u32 bitset);
int futex_wait(u32 __user *uaddr, unsigned int flags, u32 val,
	       ktime_t *abs_time, u32 bitset);
#endif

#ifdef CONFIG_RUST_FUTEX_WAIT_WAKE

#define RUST_FUTEX_FLAGS_STRICT 0x0100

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
#define RUST_FUTEX_STAGE_COUNT 17

struct rust_futex_wake_iter {
	struct futex_hash_bucket *hb;
	struct futex_q *next;
};

void rust_helper_futex_key_init(union futex_key *key);
int rust_helper_futex_get_key(u32 __user *uaddr, unsigned int flags,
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

#endif /* _LINUX_FUTEX_RUST_H */
