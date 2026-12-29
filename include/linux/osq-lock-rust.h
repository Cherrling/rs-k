/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_OSQ_LOCK_RUST_H
#define _LINUX_OSQ_LOCK_RUST_H

#include <linux/osq_lock.h>
#include <linux/types.h>

struct optimistic_spin_node;

#ifdef CONFIG_RUST_OSQ_WAIT_QUEUE_STATE

/*
 * Narrow C helpers used by the native optimistic-spin queue state machine.
 */
int rust_helper_osq_current_encoded_cpu(void);
struct optimistic_spin_node *rust_helper_osq_current_node(void);
struct optimistic_spin_node *rust_helper_osq_decode_cpu(int encoded_cpu);
void rust_helper_osq_init_node(struct optimistic_spin_node *node,
			       int encoded_cpu);
int rust_helper_osq_exchange_tail(struct optimistic_spin_queue *lock,
				  int encoded_cpu);
void rust_helper_osq_set_prev(struct optimistic_spin_node *node,
			      struct optimistic_spin_node *prev);
void rust_helper_osq_write_memory_barrier(void);
void rust_helper_osq_link_next(struct optimistic_spin_node *prev,
			       struct optimistic_spin_node *node);
bool rust_helper_osq_wait_locked(struct optimistic_spin_node *node,
				 bool cancel);
bool rust_helper_osq_prev_next_is(struct optimistic_spin_node *prev,
				  struct optimistic_spin_node *node);
bool rust_helper_osq_try_unlink_prev_next(struct optimistic_spin_node *prev,
					  struct optimistic_spin_node *node);
bool rust_helper_osq_load_locked_acquire(struct optimistic_spin_node *node);
struct optimistic_spin_node *
rust_helper_osq_read_prev(struct optimistic_spin_node *node);
int rust_helper_osq_read_node_cpu(struct optimistic_spin_node *node);
int rust_helper_osq_read_tail(struct optimistic_spin_queue *lock);
bool rust_helper_osq_try_claim_tail(struct optimistic_spin_queue *lock,
				    int encoded_cpu, int old_cpu);
struct optimistic_spin_node *
rust_helper_osq_take_next(struct optimistic_spin_node *node);
void rust_helper_osq_relax(void);
void rust_helper_osq_write_next_prev(struct optimistic_spin_node *next,
				     struct optimistic_spin_node *prev);
bool rust_helper_osq_try_unlock_tail(struct optimistic_spin_queue *lock,
				     int encoded_cpu);
void rust_helper_osq_mark_next_locked(struct optimistic_spin_node *next);

#ifdef CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST
#define RUST_OSQ_TEST_STAGE_LOCK_ENTRY 0
#define RUST_OSQ_TEST_STAGE_FAST_ACQUIRE 1
#define RUST_OSQ_TEST_STAGE_QUEUE_LINK 2
#define RUST_OSQ_TEST_STAGE_WAIT_ACQUIRE 3
#define RUST_OSQ_TEST_STAGE_CANCEL_START 4
#define RUST_OSQ_TEST_STAGE_CANCEL_RETRY 5
#define RUST_OSQ_TEST_STAGE_CANCEL_STABILIZED 6
#define RUST_OSQ_TEST_STAGE_WAIT_TAIL_CLAIM 7
#define RUST_OSQ_TEST_STAGE_WAIT_NEXT_FOUND 8
#define RUST_OSQ_TEST_STAGE_CANCEL_TAIL_MOVED 9
#define RUST_OSQ_TEST_STAGE_CANCEL_UNLINKED 10
#define RUST_OSQ_TEST_STAGE_UNLOCK_ENTRY 11
#define RUST_OSQ_TEST_STAGE_UNLOCK_FAST 12
#define RUST_OSQ_TEST_STAGE_UNLOCK_NEXT 13
#define RUST_OSQ_TEST_STAGE_UNLOCK_WAIT_TAIL 14
#define RUST_OSQ_TEST_STAGE_UNLOCK_HANDOFF 15
#define RUST_OSQ_TEST_STAGE_COUNT 16

#define RUST_OSQ_TEST_FAILURE_CANCEL_WAIT 0

void rust_osq_wait_queue_test_reset(void);
u32 rust_osq_wait_queue_test_count(u32 stage);
u32 rust_osq_wait_queue_test_failure_count(void);
void rust_osq_wait_queue_test_fail_next(u32 failure);
#endif /* CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_OSQ_WAIT_QUEUE_STATE */

#endif /* _LINUX_OSQ_LOCK_RUST_H */
