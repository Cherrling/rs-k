/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SRCU_GP_STATE_RUST_H
#define _LINUX_SRCU_GP_STATE_RUST_H

#include <linux/types.h>

struct rcu_synchronize;
struct srcu_struct;
struct srcu_data;

unsigned long srcu_batches_completed(struct srcu_struct *ssp);

#ifdef CONFIG_RUST_SRCU_GP_STATE

#include <linux/rcupdate.h>
#include <linux/rcupdate_wait.h>
#include <linux/srcu.h>

enum {
	RUST_SRCU_GP_ENTRY_SYNCHRONIZE_EXPEDITED = 1,
	RUST_SRCU_GP_ENTRY_SYNCHRONIZE = 2,
	RUST_SRCU_GP_ENTRY_GET_STATE = 3,
	RUST_SRCU_GP_ENTRY_START_POLL = 4,
	RUST_SRCU_GP_ENTRY_POLL_STATE = 5,
	RUST_SRCU_GP_ENTRY_EXPEDITE_CURRENT = 6,
	RUST_SRCU_GP_ENTRY_BATCHES_COMPLETED = 7,
	RUST_SRCU_GP_STAGE_ENTRY = 0,
	RUST_SRCU_GP_STAGE_PROGRESS = 1,
	RUST_SRCU_GP_STAGE_ROLLBACK = 2,
	RUST_SRCU_GP_STAGE_COMPLETE = 3,
	RUST_SRCU_GP_SIZE_WAIT_CALL = SRCU_SIZE_WAIT_CALL,
	RUST_SRCU_GP_SIZE_WAIT_BARRIER = SRCU_SIZE_WAIT_BARRIER,
	RUST_SRCU_GP_EC_IDLE = SRCU_EC_IDLE,
	RUST_SRCU_GP_EC_PENDING = SRCU_EC_PENDING,
	RUST_SRCU_GP_EC_REPOST = SRCU_EC_REPOST,
	RUST_SRCU_GP_COMPLETED = SRCU_GET_STATE_COMPLETED,
};

/*
 * A locked per-CPU grace-period request context. Rust owns snapshot and
 * request-update policy. C retains per-CPU layout, rcu_node locking, and
 * IRQ-state ownership.
 */
struct srcu_gp_start_ctx {
	struct srcu_data *sdp;
	unsigned long flags;
	bool locked;
};

/*
 * A locked per-CPU expedited-current context. Rust owns the three-state
 * transition and callback decision. C retains the lock and callback ABI.
 */
struct srcu_ec_ctx {
	struct srcu_data *sdp;
	unsigned long flags;
	bool locked;
};

void rust_helper_srcu_gp_check_read_side(struct srcu_struct *ssp);
bool rust_helper_srcu_gp_is_normal(void);
bool rust_helper_srcu_gp_is_expedited(void);
bool rust_helper_srcu_gp_should_expedite(struct srcu_struct *ssp);
bool rust_helper_srcu_gp_scheduler_inactive(void);
void rust_helper_srcu_gp_might_sleep(void);
void rust_helper_srcu_gp_check_init(struct srcu_struct *ssp);
void rust_helper_srcu_gp_mb(void);
unsigned long rust_helper_srcu_gp_snapshot(struct srcu_struct *ssp);
bool rust_helper_srcu_gp_done(struct srcu_struct *ssp, unsigned long cookie);

void rust_helper_srcu_gp_sync_init(struct rcu_synchronize *rs);
void rust_helper_srcu_gp_sync_enqueue(struct srcu_struct *ssp,
				      struct rcu_synchronize *rs, bool do_norm);
void rust_helper_srcu_gp_sync_wait(struct rcu_synchronize *rs);
void rust_helper_srcu_gp_sync_end(struct rcu_synchronize *rs);

int rust_helper_srcu_gp_start_lock_begin(struct srcu_struct *ssp);
int rust_helper_srcu_gp_size_state(struct srcu_struct *ssp);
bool rust_helper_srcu_gp_cpu_online(void);
void rust_helper_srcu_gp_start_data_begin(struct srcu_struct *ssp,
					  struct srcu_gp_start_ctx *context,
					  bool use_local);
void rust_helper_srcu_gp_start_unlock(struct srcu_gp_start_ctx *context);
unsigned long
rust_helper_srcu_gp_needed(const struct srcu_gp_start_ctx *context);
void rust_helper_srcu_gp_set_needed(struct srcu_gp_start_ctx *context,
				    unsigned long seq);
void rust_helper_srcu_gp_funnel_start(struct srcu_struct *ssp,
				      const struct srcu_gp_start_ctx *context,
				      unsigned long seq);
void rust_helper_srcu_gp_start_lock_end(struct srcu_struct *ssp, int idx);

void rust_helper_srcu_gp_migrate_disable(void);
void rust_helper_srcu_gp_migrate_enable(void);
void rust_helper_srcu_gp_ec_begin(struct srcu_struct *ssp,
				  struct srcu_ec_ctx *context);
int rust_helper_srcu_gp_ec_state(const struct srcu_ec_ctx *context);
void rust_helper_srcu_gp_ec_state_set(struct srcu_ec_ctx *context, int state);
void rust_helper_srcu_gp_ec_unlock(struct srcu_ec_ctx *context);
void rust_helper_srcu_gp_ec_enqueue(struct srcu_struct *ssp,
				    const struct srcu_ec_ctx *context);
void rust_helper_srcu_gp_ec_warn_unexpected(const struct srcu_ec_ctx *context);

unsigned long rust_helper_srcu_gp_batches(struct srcu_struct *ssp);

#ifdef CONFIG_SRCU_GP_STATE_KUNIT_TEST

void rust_srcu_gp_state_test_reset(void);
void rust_srcu_gp_state_test_fail_next(u32 entry);
void rust_srcu_gp_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_srcu_gp_state_test_failures(void);
u32 rust_srcu_gp_state_test_count(u32 entry, u32 stage);
s64 rust_srcu_gp_state_test_run(u32 entry, struct srcu_struct *ssp);
bool rust_srcu_gp_state_test_policy(struct srcu_struct *ssp);
bool rust_srcu_gp_state_test_state_clear(void);
bool rust_srcu_gp_state_test_observe_all(void);

#endif /* CONFIG_SRCU_GP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SRCU_GP_STATE */

#ifdef CONFIG_SRCU_GP_STATE_KUNIT_TEST

bool rust_srcu_gp_state_test_active(void);
void rust_srcu_gp_state_test_flush(struct srcu_struct *ssp);

#endif /* CONFIG_SRCU_GP_STATE_KUNIT_TEST */

#endif /* _LINUX_SRCU_GP_STATE_RUST_H */
