/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust request-queue entry state.
 */

#ifndef _LINUX_BLOCK_REQUEST_QUEUE_STATE_RUST_H
#define _LINUX_BLOCK_REQUEST_QUEUE_STATE_RUST_H

#include <linux/blk-mq.h>
#include <linux/types.h>

struct request_queue;

bool blk_queue_start_drain(struct request_queue *q);

#ifdef CONFIG_KUNIT
bool rust_blk_queue_test_unfreeze(struct request_queue *q);
#endif

#ifdef CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE

#define RUST_BLOCK_REQUEST_QUEUE_STATE_TEST_FAIL_ENTER 1

bool rust_blk_queue_is_mq(struct request_queue *q);
bool rust_blk_queue_freeze_current(struct request_queue *q);
bool rust_blk_queue_try_enter(struct request_queue *q, bool pm);
bool rust_blk_queue_dying(struct request_queue *q);
void rust_blk_queue_wake_enter(struct request_queue *q);
void rust_blk_queue_mq_wake_waiters(struct request_queue *q);
void rust_blk_queue_smp_rmb(void);
void rust_blk_queue_wait_enter(struct request_queue *q, bool pm);
void rust_blk_queue_lockdep_enter(struct request_queue *q);
void rust_blk_queue_put(struct request_queue *q);

#ifdef CONFIG_KUNIT
void rust_block_request_queue_state_test_reset(void);
void rust_block_request_queue_state_test_fail_next(unsigned int stage);
unsigned int rust_block_request_queue_state_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE */

#endif /* _LINUX_BLOCK_REQUEST_QUEUE_STATE_RUST_H */
