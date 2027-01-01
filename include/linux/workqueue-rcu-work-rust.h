/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_WORKQUEUE_RCU_WORK_RUST_H
#define _LINUX_WORKQUEUE_RCU_WORK_RUST_H

#include <linux/types.h>

struct rcu_head;
struct rcu_work;
struct work_struct;
struct workqueue_struct;

#ifdef CONFIG_RUST_RCU_WORK_STATE

void rcu_work_rcufn(struct rcu_head *rcu);

bool rust_helper_rcu_work_claim_pending(struct work_struct *work);
unsigned long rust_helper_rcu_work_data(struct work_struct *work);
void rust_helper_rcu_work_restore_data(struct work_struct *work,
				       unsigned long data);
bool rust_helper_rcu_work_reject_if_disabled(struct work_struct *work);
bool rust_helper_rcu_work_pending(struct work_struct *work);

struct work_struct *rust_helper_rcu_work_work(struct rcu_work *rwork);
void rust_helper_rcu_work_set_wq(struct rcu_work *rwork,
				 struct workqueue_struct *wq);
struct workqueue_struct *rust_helper_rcu_work_get_wq(struct rcu_work *rwork);
struct rcu_work *rust_helper_rcu_work_from_rcu(struct rcu_head *rcu);

void rust_helper_rcu_work_call_rcu_hurry(struct rcu_work *rwork,
					 rcu_callback_t func);
void rust_helper_rcu_work_irq_disable(void);
void rust_helper_rcu_work_irq_enable(void);
void rust_helper_rcu_work_queue(struct workqueue_struct *wq,
				struct work_struct *work);
bool rust_helper_rcu_work_flush(struct work_struct *work);
void rust_helper_rcu_work_barrier(void);

#define RUST_RCU_WORK_STATE_STAGE_QUEUE_ENTRY 0U
#define RUST_RCU_WORK_STATE_STAGE_QUEUE_CLAIMED 1U
#define RUST_RCU_WORK_STATE_STAGE_QUEUE_DISABLED 2U
#define RUST_RCU_WORK_STATE_STAGE_QUEUE_DUPLICATE 3U
#define RUST_RCU_WORK_STATE_STAGE_QUEUE_PUBLISHED 4U
#define RUST_RCU_WORK_STATE_STAGE_FLUSH_ENTRY 5U
#define RUST_RCU_WORK_STATE_STAGE_FLUSH_PENDING 6U
#define RUST_RCU_WORK_STATE_STAGE_FLUSH_WAIT 7U
#define RUST_RCU_WORK_STATE_STAGE_FLUSH_BARRIER 8U
#define RUST_RCU_WORK_STATE_STAGE_FLUSH_IDLE 9U
#define RUST_RCU_WORK_STATE_STAGE_CALLBACK_ENTRY 10U
#define RUST_RCU_WORK_STATE_STAGE_CALLBACK_QUEUED 11U
#define RUST_RCU_WORK_STATE_STAGE_COUNT 12U

#define RUST_RCU_WORK_STATE_FAIL_QUEUE_ENTRY 0U
#define RUST_RCU_WORK_STATE_FAIL_QUEUE_CLAIMED 1U
#define RUST_RCU_WORK_STATE_FAIL_FLUSH_WAIT 7U
#define RUST_RCU_WORK_STATE_FAIL_COUNT 8U

#ifdef CONFIG_RCU_WORK_STATE_KUNIT_TEST

void rust_rcu_work_test_reset(void);
unsigned int rust_rcu_work_test_count(unsigned int stage);
unsigned int rust_rcu_work_test_failure_count(void);
void rust_rcu_work_test_fail_next(unsigned int stage);

#endif /* RCU_WORK_STATE_KUNIT_TEST */

#endif /* RUST_RCU_WORK_STATE */

#endif /* _LINUX_WORKQUEUE_RCU_WORK_RUST_H */
