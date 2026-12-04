/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TASKLET_RUST_H
#define _LINUX_TASKLET_RUST_H

#include <linux/interrupt.h>
#include <linux/types.h>

struct tasklet_head {
	struct tasklet_struct *head;
	struct tasklet_struct **tail;
};

#ifdef CONFIG_RUST_TASKLET_LIFECYCLE

#define RUST_TASKLET_STAGE_SETUP 0
#define RUST_TASKLET_STAGE_LEGACY_INIT 1
#define RUST_TASKLET_STAGE_SCHEDULE_ENTRY 2
#define RUST_TASKLET_STAGE_SCHEDULE_IRQ 3
#define RUST_TASKLET_STAGE_SCHEDULE_HEAD 4
#define RUST_TASKLET_STAGE_SCHEDULE_APPEND 5
#define RUST_TASKLET_STAGE_SCHEDULE_RAISE 6
#define RUST_TASKLET_STAGE_SCHEDULE_DONE 7
#define RUST_TASKLET_STAGE_ACTION_ENTRY 8
#define RUST_TASKLET_STAGE_ACTION_BEGIN 9
#define RUST_TASKLET_STAGE_ACTION_HEAD 10
#define RUST_TASKLET_STAGE_ACTION_EXTRACT 11
#define RUST_TASKLET_STAGE_ACTION_ITEM 12
#define RUST_TASKLET_STAGE_ACTION_TRY_LOCK 13
#define RUST_TASKLET_STAGE_ACTION_LOCKED 14
#define RUST_TASKLET_STAGE_ACTION_DISABLED 15
#define RUST_TASKLET_STAGE_ACTION_CLEAR_SCHED 16
#define RUST_TASKLET_STAGE_ACTION_INVOKE 17
#define RUST_TASKLET_STAGE_ACTION_UNLOCK 18
#define RUST_TASKLET_STAGE_ACTION_REQUEUE 19
#define RUST_TASKLET_STAGE_ACTION_SYNC 20
#define RUST_TASKLET_STAGE_ACTION_DONE 21
#define RUST_TASKLET_STAGE_KILL_ENTRY 22
#define RUST_TASKLET_STAGE_KILL_WARN 23
#define RUST_TASKLET_STAGE_KILL_WAIT_SCHED 24
#define RUST_TASKLET_STAGE_KILL_WAIT_RUN 25
#define RUST_TASKLET_STAGE_KILL_CLEAR 26
#define RUST_TASKLET_STAGE_KILL_DONE 27
#define RUST_TASKLET_STAGE_UNLOCK 28
#define RUST_TASKLET_STAGE_UNLOCK_WAIT 29
#define RUST_TASKLET_STAGE_UNLOCK_SPIN_ENTRY 30
#define RUST_TASKLET_STAGE_UNLOCK_SPIN_RELAX 31
#define RUST_TASKLET_STAGE_COUNT 32

void tasklet_action(void);
void tasklet_hi_action(void);

unsigned long rust_helper_tasklet_irq_save(void);
void rust_helper_tasklet_irq_restore(unsigned long flags);
struct tasklet_head *rust_helper_tasklet_head(bool high);
void rust_helper_tasklet_action_begin(bool high);
void rust_helper_tasklet_raise(unsigned int softirq_nr);
void rust_helper_tasklet_atomic_set(struct tasklet_struct *t, int value);
int rust_helper_tasklet_atomic_read(struct tasklet_struct *t);
bool rust_helper_tasklet_trylock(struct tasklet_struct *t);
#ifdef CONFIG_RUST_TASKLET_SOFTIRQ_STATE
bool rust_helper_tasklet_claim_sched(struct tasklet_struct *t);
void rust_helper_tasklet_count_inc(struct tasklet_struct *t);
void rust_helper_tasklet_count_dec(struct tasklet_struct *t);
void rust_helper_tasklet_mb_before_atomic(void);
void rust_helper_tasklet_mb_after_atomic(void);
void rust_helper_tasklet_mb(void);
#endif
bool rust_helper_tasklet_clear_sched(struct tasklet_struct *t);
void rust_helper_tasklet_invoke(struct tasklet_struct *t);
void rust_helper_tasklet_callback_lock(void);
void rust_helper_tasklet_callback_unlock(void);
void rust_helper_tasklet_callback_sync_wait_running(void);
void rust_helper_tasklet_callback_cancel_wait_running(void);
bool rust_helper_tasklet_in_interrupt(void);
void rust_helper_tasklet_warn_kill_interrupt(void);
void rust_helper_tasklet_wait_sched_lock(struct tasklet_struct *t);
void rust_helper_tasklet_wait_run(struct tasklet_struct *t);
void rust_helper_tasklet_clear_run(struct tasklet_struct *t);
bool rust_helper_tasklet_test_run(struct tasklet_struct *t);
void rust_helper_tasklet_spin_relax(void);

#ifdef CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST
void rust_tasklet_test_reset(void);
unsigned int rust_tasklet_test_count(unsigned int stage);
#endif

#endif /* CONFIG_RUST_TASKLET_LIFECYCLE */

#endif /* _LINUX_TASKLET_RUST_H */
