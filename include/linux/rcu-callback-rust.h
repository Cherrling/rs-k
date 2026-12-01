/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_RCU_CALLBACK_RUST_H
#define _LINUX_RCU_CALLBACK_RUST_H

#include <linux/rcupdate.h>
#include <linux/rcu_segcblist.h>
#include <linux/types.h>

struct rcu_data;

#ifdef CONFIG_RUST_RCU_CALLBACK_LIFECYCLE

#define RUST_RCU_CALLBACK_STAGE_QUEUE_ENTRY 0
#define RUST_RCU_CALLBACK_STAGE_QUEUE_ALIGN 1
#define RUST_RCU_CALLBACK_STAGE_QUEUE_FUNC 2
#define RUST_RCU_CALLBACK_STAGE_QUEUE_DEBUG 3
#define RUST_RCU_CALLBACK_STAGE_QUEUE_PREPARE 4
#define RUST_RCU_CALLBACK_STAGE_QUEUE_LAZY 5
#define RUST_RCU_CALLBACK_STAGE_QUEUE_IRQ 6
#define RUST_RCU_CALLBACK_STAGE_QUEUE_RDP 7
#define RUST_RCU_CALLBACK_STAGE_QUEUE_ENABLED 8
#define RUST_RCU_CALLBACK_STAGE_QUEUE_OVERLOAD 9
#define RUST_RCU_CALLBACK_STAGE_QUEUE_OFFLOAD 10
#define RUST_RCU_CALLBACK_STAGE_QUEUE_CORE 11
#define RUST_RCU_CALLBACK_STAGE_QUEUE_COMPLETE 12
#define RUST_RCU_CALLBACK_STAGE_BATCH_ENTRY 13
#define RUST_RCU_CALLBACK_STAGE_BATCH_EMPTY 14
#define RUST_RCU_CALLBACK_STAGE_BATCH_EXTRACT 15
#define RUST_RCU_CALLBACK_STAGE_BATCH_INVOKE 16
#define RUST_RCU_CALLBACK_STAGE_BATCH_BREAK 17
#define RUST_RCU_CALLBACK_STAGE_BATCH_FINISH 18
#define RUST_RCU_CALLBACK_STAGE_BATCH_COMPLETE 19
#define RUST_RCU_CALLBACK_STAGE_COUNT 20

struct rust_rcu_batch_context {
	struct rcu_cblist rcl;
	unsigned long flags;
	long bl;
	long tlimit;
	unsigned long jlimit;
	bool jlimit_check;
};

void rcu_do_batch(struct rcu_data *rdp);

void rust_helper_rcu_head_misaligned(struct rcu_head *head);
bool rust_helper_rcu_callback_missing(rcu_callback_t func);
bool rust_helper_rcu_debug_head_queue(struct rcu_head *head);
void rust_helper_rcu_report_double_free(struct rcu_head *head);
void rust_helper_rcu_prepare_head(struct rcu_head *head, rcu_callback_t func);
bool rust_helper_rcu_default_lazy(void);
bool rust_helper_rcu_lazy_for(bool lazy_in);
unsigned long rust_helper_rcu_irq_save(void);
void rust_helper_rcu_irq_restore(unsigned long flags);
struct rcu_data *rust_helper_rcu_current_rdp(void);
void rust_helper_rcu_check_online(struct rcu_data *rdp);
bool rust_helper_rcu_cblist_enabled(struct rcu_data *rdp);
void rust_helper_rcu_prepare_cblist(struct rcu_data *rdp);
void rust_helper_rcu_check_overload(struct rcu_data *rdp);
bool rust_helper_rcu_rdp_offloaded(struct rcu_data *rdp);
void rust_helper_rcu_call_nocb(struct rcu_data *rdp, struct rcu_head *head,
			       unsigned long flags, bool lazy);
void rust_helper_rcu_call_core(struct rcu_data *rdp, struct rcu_head *head,
			       unsigned long flags);

bool rust_helper_rcu_batch_ready(struct rcu_data *rdp);
void rust_helper_rcu_batch_empty(struct rcu_data *rdp);
void rust_helper_rcu_batch_extract(struct rcu_data *rdp,
				   struct rust_rcu_batch_context *context);
struct rcu_head *
rust_helper_rcu_batch_dequeue(struct rust_rcu_batch_context *context);
rcu_callback_t rust_helper_rcu_batch_callback_begin(struct rcu_data *rdp,
						    struct rcu_head *head);
void rust_helper_rcu_batch_callback_end(void);
bool rust_helper_rcu_batch_should_break(struct rcu_data *rdp,
					struct rust_rcu_batch_context *context,
					long count);
void rust_helper_rcu_batch_finish(struct rcu_data *rdp,
				  struct rust_rcu_batch_context *context,
				  long count);

#ifdef CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST
void rust_rcu_callback_test_reset(void);
unsigned int rust_rcu_callback_test_count(unsigned int stage);
unsigned int rust_rcu_callback_test_failure_count(void);
void rust_rcu_callback_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_RCU_CALLBACK_LIFECYCLE */

#endif /* _LINUX_RCU_CALLBACK_RUST_H */
