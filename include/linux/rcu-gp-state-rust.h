/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_RCU_GP_STATE_RUST_H
#define _LINUX_RCU_GP_STATE_RUST_H

#include <linux/rcupdate.h>
#include <linux/types.h>

struct rcu_data;
struct rcu_node;

#ifdef CONFIG_RUST_RCU_GP_STATE

#include <linux/rcupdate_wait.h>
#include <linux/rcutree.h>

enum {
	RUST_RCU_GP_ENTRY_SYNCHRONIZE = 1,
	RUST_RCU_GP_ENTRY_GET_COMPLETED_FULL = 2,
	RUST_RCU_GP_ENTRY_GET_STATE = 3,
	RUST_RCU_GP_ENTRY_GET_STATE_FULL = 4,
	RUST_RCU_GP_ENTRY_START_POLL = 5,
	RUST_RCU_GP_ENTRY_START_POLL_FULL = 6,
	RUST_RCU_GP_ENTRY_POLL_STATE = 7,
	RUST_RCU_GP_ENTRY_POLL_STATE_FULL = 8,
	RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE = 9,
	RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_FULL = 10,
	RUST_RCU_GP_ENTRY_SYNCHRONIZE_EXPEDITED = 11,
	RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED = 12,
	RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED_FULL = 13,
	RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_EXPEDITED = 14,
	RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_EXPEDITED_FULL = 15,
	RUST_RCU_GP_STAGE_ENTRY = 0,
	RUST_RCU_GP_STAGE_PROGRESS = 1,
	RUST_RCU_GP_STAGE_ROLLBACK = 2,
	RUST_RCU_GP_STAGE_COMPLETE = 3,
	RUST_RCU_GP_STATE_COMPLETED = 0x1,
	RUST_RCU_GP_STATE_NOT_TRACKED = 0x2,
};

/*
 * A locked grace-period request context. Rust owns the decision to commit
 * or abort the request. C retains IRQ state, per-CPU data, and the node lock.
 */
struct rust_rcu_gp_start_context {
	struct rcu_node *rnp;
	struct rcu_data *rdp;
	unsigned long flags;
	bool locked;
};

/*
 * A prepared expedited polled-grace-period request. Rust owns completion
 * classification and the decision to arm or skip the queued request.
 */
struct rust_rcu_gp_poll_ctx {
	struct rcu_node *rnp;
	unsigned long flags;
	bool invoked;
};

void rust_helper_rcu_gp_mb(void);
bool rust_helper_rcu_gp_blocking(void);
bool rust_helper_rcu_gp_is_normal(void);
bool rust_helper_rcu_gp_is_expedited(void);
void rust_helper_rcu_gp_check_read_side(bool expedited);
void rust_helper_rcu_gp_vacuous_polled(bool expedited);
void rust_helper_rcu_gp_vacuous_advance(bool expedited);
unsigned long rust_helper_rcu_gp_polled_snapshot(void);
unsigned long rust_helper_rcu_gp_state_snapshot(void);
unsigned long rust_helper_rcu_gp_exp_sequence_snapshot(void);
unsigned long rust_helper_rcu_gp_exp_snapshot(void);
bool rust_helper_rcu_gp_polled_done(unsigned long oldstate);
bool rust_helper_rcu_gp_root_done(unsigned long oldstate);
bool rust_helper_rcu_gp_exp_done(unsigned long oldstate);
void rust_helper_rcu_gp_seq_set(struct rcu_gp_seq *gsp, unsigned long norm,
				unsigned long exp);
unsigned long rust_helper_rcu_gp_seq_norm(const struct rcu_gp_seq *gsp);
unsigned long rust_helper_rcu_gp_seq_exp(const struct rcu_gp_seq *gsp);

void rust_helper_rcu_gp_sync_begin(struct rcu_synchronize *rs);
void rust_helper_rcu_gp_sync_end(struct rcu_synchronize *rs);
bool rust_helper_rcu_gp_sync_direct(void);
void rust_helper_rcu_gp_wait_callback(void);
void rust_helper_rcu_gp_sync_wait_init(struct rcu_synchronize *rs);
void rust_helper_rcu_gp_sync_capture_oldstate(struct rcu_synchronize *rs);
void rust_helper_rcu_gp_sync_publish(struct rcu_synchronize *rs);
void rust_helper_rcu_gp_sync_wait(struct rcu_synchronize *rs);

void rust_helper_rcu_gp_start_begin(struct rust_rcu_gp_start_context *context);
bool rust_helper_rcu_gp_start_commit(struct rust_rcu_gp_start_context *context);
void rust_helper_rcu_gp_start_abort(struct rust_rcu_gp_start_context *context);
void rust_helper_rcu_gp_kthread_wake(void);

void rust_helper_rcu_gp_exp_poll_prepare(struct rust_rcu_gp_poll_ctx *context);
void rust_helper_rcu_gp_exp_poll_arm(struct rust_rcu_gp_poll_ctx *context,
				     unsigned long oldstate);
void rust_helper_rcu_gp_exp_poll_unlock(struct rust_rcu_gp_poll_ctx *context);

bool rust_helper_rcu_gp_exp_funnel(unsigned long oldstate);
bool rust_helper_rcu_gp_exp_direct_needed(void);
void rust_helper_rcu_gp_exp_direct_run(unsigned long oldstate);
void rust_helper_rcu_gp_exp_queue_wait(unsigned long oldstate);
void rust_helper_rcu_gp_exp_unlock(void);

#ifdef CONFIG_RCU_GP_STATE_KUNIT_TEST

void rust_rcu_gp_state_test_reset(void);
void rust_rcu_gp_state_test_fail_next(u32 entry);
void rust_rcu_gp_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_rcu_gp_state_test_failures(void);
u32 rust_rcu_gp_state_test_count(u32 entry, u32 stage);
s64 rust_rcu_gp_state_test_run(u32 entry);
bool rust_rcu_gp_state_test_policy(void);
bool rust_rcu_gp_state_test_state_clear(void);
bool rust_rcu_gp_state_test_observe_all(void);

#endif /* CONFIG_RCU_GP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_RCU_GP_STATE */

#ifdef CONFIG_RCU_GP_STATE_KUNIT_TEST

bool rust_rcu_gp_state_test_active(void);
void rust_rcu_gp_state_test_flush_work(void);

#endif /* CONFIG_RCU_GP_STATE_KUNIT_TEST */

#endif /* _LINUX_RCU_GP_STATE_RUST_H */
