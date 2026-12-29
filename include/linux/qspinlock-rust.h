/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef _LINUX_QSPINLOCK_RUST_H
#define _LINUX_QSPINLOCK_RUST_H

#include <asm-generic/mcs_spinlock.h>
#include <asm/qspinlock.h>
#include <linux/types.h>

#ifndef _Q_MAX_NODES
#define _Q_MAX_NODES 4
#endif

#ifndef _Q_PENDING_LOOPS
#define _Q_PENDING_LOOPS 1
#endif

#ifdef CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE

/*
 * Narrow C helpers used by the native qspinlock slow-path state machine.
 */
bool rust_helper_qspinlock_virt_spin(struct qspinlock *lock);
u32 rust_helper_qspinlock_wait_pending_relaxed(struct qspinlock *lock,
					       int *count);
u32 rust_helper_qspinlock_fetch_set_pending_acquire(struct qspinlock *lock);
void rust_helper_qspinlock_clear_pending(struct qspinlock *lock);
void rust_helper_qspinlock_wait_locked_release_acquire(struct qspinlock *lock);
void rust_helper_qspinlock_clear_pending_set_locked(struct qspinlock *lock);
void rust_helper_qspinlock_set_locked(struct qspinlock *lock);
u32 rust_helper_qspinlock_read_val(struct qspinlock *lock);
bool rust_helper_qspinlock_try_cmpxchg_acquire(struct qspinlock *lock, u32 *old,
					       u32 new);
u32 rust_helper_qspinlock_wait_locked_pending_acquire(struct qspinlock *lock);
bool rust_helper_qspinlock_try_cmpxchg_relaxed(struct qspinlock *lock, u32 *old,
					       u32 new);
u32 rust_helper_qspinlock_xchg_tail(struct qspinlock *lock, u32 tail);
struct mcs_spinlock *rust_helper_qspinlock_node_begin(int *index);
void rust_helper_qspinlock_node_end(void);
struct mcs_spinlock *rust_helper_qspinlock_grab_node(struct mcs_spinlock *base,
						     int index);
u32 rust_helper_qspinlock_encode_tail(int index);
struct mcs_spinlock *rust_helper_qspinlock_decode_tail(u32 tail);
void rust_helper_qspinlock_barrier(void);
void rust_helper_qspinlock_init_mcs(struct mcs_spinlock *node);
void rust_helper_qspinlock_write_memory_barrier(void);
void rust_helper_qspinlock_link_next(struct mcs_spinlock *prev,
				     struct mcs_spinlock *node);
struct mcs_spinlock *rust_helper_qspinlock_read_next(struct mcs_spinlock *node);
void rust_helper_qspinlock_wait_mcs_locked(struct mcs_spinlock *node);
void rust_helper_qspinlock_prefetch(const struct mcs_spinlock *node);
struct mcs_spinlock *
rust_helper_qspinlock_wait_next_relaxed(struct mcs_spinlock *node);
void rust_helper_qspinlock_release_next(struct mcs_spinlock *next);
void rust_helper_qspinlock_relax(void);
void rust_helper_qspinlock_event_pending(void);
void rust_helper_qspinlock_event_slowpath(void);
void rust_helper_qspinlock_event_no_node(void);
void rust_helper_qspinlock_event_use_node(int index);
void rust_helper_qspinlock_trace_begin(struct qspinlock *lock);
void rust_helper_qspinlock_trace_end(struct qspinlock *lock);

#ifdef CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST
#define RUST_QSPINLOCK_TEST_STAGE_SLOWPATH_ENTRY 0
#define RUST_QSPINLOCK_TEST_STAGE_PENDING_WAIT 1
#define RUST_QSPINLOCK_TEST_STAGE_PENDING_CLAIM 2
#define RUST_QSPINLOCK_TEST_STAGE_PENDING_ROLLBACK 3
#define RUST_QSPINLOCK_TEST_STAGE_QUEUE_PATH 4
#define RUST_QSPINLOCK_TEST_STAGE_NODE_EXHAUSTION 5
#define RUST_QSPINLOCK_TEST_STAGE_NODE_INITIALIZED 6
#define RUST_QSPINLOCK_TEST_STAGE_TAIL_PUBLISHED 7
#define RUST_QSPINLOCK_TEST_STAGE_PREVIOUS_LINKED 8
#define RUST_QSPINLOCK_TEST_STAGE_LOCAL_WAIT 9
#define RUST_QSPINLOCK_TEST_STAGE_NEXT_WAIT 10
#define RUST_QSPINLOCK_TEST_STAGE_HANDOFF 11
#define RUST_QSPINLOCK_TEST_STAGE_DIRECT_TRY 12
#define RUST_QSPINLOCK_TEST_STAGE_DIRECT_ACQUIRE 13
#define RUST_QSPINLOCK_TEST_STAGE_FINAL_CMPXCHG 14
#define RUST_QSPINLOCK_TEST_STAGE_SET_LOCKED 15
#define RUST_QSPINLOCK_TEST_STAGE_NODE_RELEASED 16
#define RUST_QSPINLOCK_TEST_STAGE_COUNT 17

#define RUST_QSPINLOCK_TEST_FAILURE_NODE_EXHAUSTION 0

void rust_qspinlock_slowpath_test_reset(void);
u32 rust_qspinlock_slowpath_test_count(u32 stage);
u32 rust_qspinlock_slowpath_test_failure_count(void);
void rust_qspinlock_slowpath_test_fail_next(u32 failure);
#endif /* CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE */

#endif /* _LINUX_QSPINLOCK_RUST_H */
