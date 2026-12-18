/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IRQ_THREAD_STATE_RUST_H
#define _LINUX_IRQ_THREAD_STATE_RUST_H

#include <linux/irqreturn.h>
#include <linux/types.h>

struct callback_head;
struct irqaction;
struct irq_desc;
struct task_struct;

int irq_thread(void *data);
void irq_thread_check_affinity(struct irq_desc *desc, struct irqaction *action);
int irq_wait_for_interrupt(struct irq_desc *desc, struct irqaction *action);
irqreturn_t irq_thread_fn(struct irq_desc *desc, struct irqaction *action);
irqreturn_t irq_forced_thread_fn(struct irq_desc *desc,
				 struct irqaction *action);
void irq_finalize_oneshot(struct irq_desc *desc, struct irqaction *action);
void irq_wake_secondary(struct irq_desc *desc, struct irqaction *action);
void irq_thread_set_ready(struct irq_desc *desc, struct irqaction *action);
void wake_threads_waitq(struct irq_desc *desc);
void wake_up_and_wait_for_irq_thread_ready(struct irq_desc *desc,
					   struct irqaction *action);
int irq_setup_forced_threading(struct irqaction *new);
int setup_irq_thread(struct irqaction *new, unsigned int irq, bool secondary);
void irq_thread_dtor(struct callback_head *work);
void irq_stop_thread(struct irqaction *action);

#if defined(CONFIG_RUST_IRQ_THREAD_STATE) || \
	defined(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)
enum {
	RUST_IRQ_THREAD_ENTRY_WAKE_PUBLIC = 1,
	RUST_IRQ_THREAD_ENTRY_THREAD = 2,
	RUST_IRQ_THREAD_ENTRY_WAIT = 3,
	RUST_IRQ_THREAD_ENTRY_CHECK_AFFINITY = 4,
	RUST_IRQ_THREAD_ENTRY_THREAD_FN = 5,
	RUST_IRQ_THREAD_ENTRY_FORCED_FN = 6,
	RUST_IRQ_THREAD_ENTRY_FINALIZE_ONESHOT = 7,
	RUST_IRQ_THREAD_ENTRY_WAKE_SECONDARY = 8,
	RUST_IRQ_THREAD_ENTRY_READY = 9,
	RUST_IRQ_THREAD_ENTRY_WAKE_WAITQ = 10,
	RUST_IRQ_THREAD_ENTRY_WAIT_READY = 11,
	RUST_IRQ_THREAD_ENTRY_SETUP_FORCED = 12,
	RUST_IRQ_THREAD_ENTRY_SETUP_THREAD = 13,
	RUST_IRQ_THREAD_ENTRY_DTOR = 14,
	RUST_IRQ_THREAD_ENTRY_STOP = 15,
	RUST_IRQ_THREAD_STAGE_ENTRY = 0,
	RUST_IRQ_THREAD_STAGE_PROGRESS = 1,
	RUST_IRQ_THREAD_STAGE_ROLLBACK = 2,
	RUST_IRQ_THREAD_STAGE_COMPLETE = 3,
};
#endif

#ifdef CONFIG_RUST_IRQ_THREAD_STATE

void __irq_wake_thread(struct irq_desc *desc, struct irqaction *action);

struct irq_desc *rust_helper_irq_thread_state_desc(unsigned int irq);
struct irq_desc *
rust_helper_irq_thread_state_action_desc(const struct irqaction *action);
bool rust_helper_irq_thread_state_desc_per_cpu_devid(struct irq_desc *desc);

bool rust_helper_irq_thread_state_action_is_forced_secondary(
	const struct irqaction *action);
bool rust_helper_irq_thread_state_action_is_default_primary(
	const struct irqaction *action);
bool rust_helper_irq_thread_state_action_has_handler(
	const struct irqaction *action);
bool rust_helper_irq_thread_state_action_has_thread_fn(
	const struct irqaction *action);
struct irqaction *
rust_helper_irq_thread_state_action_secondary(const struct irqaction *action);
void rust_helper_irq_thread_state_set_action_secondary(
	struct irqaction *action, struct irqaction *secondary);
struct irqaction *
rust_helper_irq_thread_state_action_next(const struct irqaction *action);
void *
rust_helper_irq_thread_state_action_dev_id(const struct irqaction *action);
struct task_struct *
rust_helper_irq_thread_state_action_thread(const struct irqaction *action);
void rust_helper_irq_thread_state_set_action_thread(struct irqaction *action,
						    struct task_struct *thread);
unsigned int
rust_helper_irq_thread_state_action_flags(const struct irqaction *action);
void rust_helper_irq_thread_state_action_add_oneshot(struct irqaction *action);
unsigned long
rust_helper_irq_thread_state_action_thread_mask(const struct irqaction *action);
irqreturn_t
rust_helper_irq_thread_state_call_thread_fn(struct irqaction *action);
void rust_helper_irq_thread_state_set_default_primary_handler(
	struct irqaction *action);
void rust_helper_irq_thread_state_move_handler_to_thread_fn(
	struct irqaction *action);

bool rust_helper_irq_thread_state_action_test_and_clear_affinity(
	struct irqaction *action);
void rust_helper_irq_thread_state_action_set_affinity(struct irqaction *action);
void rust_helper_irq_thread_state_action_set_forced_thread(
	struct irqaction *action);
bool rust_helper_irq_thread_state_action_test_and_clear_runthread(
	struct irqaction *action);
bool rust_helper_irq_thread_state_action_test_runthread(
	const struct irqaction *action);
bool rust_helper_irq_thread_state_action_test_forced_thread(
	const struct irqaction *action);
void rust_helper_irq_thread_state_action_set_ready(struct irqaction *action);
void rust_helper_irq_thread_state_action_set_exit_work(struct irqaction *action);
void rust_helper_irq_thread_state_action_clear_wake_exit_work(
	struct irqaction *action);

struct irqaction *
rust_helper_irq_thread_state_desc_first_action(const struct irq_desc *desc);
bool rust_helper_irq_thread_state_desc_has_oneshot(const struct irq_desc *desc);
bool rust_helper_irq_thread_state_desc_inprogress(struct irq_desc *desc);
bool rust_helper_irq_thread_state_desc_irq_disabled(struct irq_desc *desc);
bool rust_helper_irq_thread_state_desc_irq_masked(struct irq_desc *desc);
void rust_helper_irq_thread_state_desc_clear_oneshot(struct irq_desc *desc,
						     unsigned long mask);
bool rust_helper_irq_thread_state_desc_oneshot_empty(
	const struct irq_desc *desc);
void rust_helper_irq_thread_state_desc_inc_threads_handled(
	struct irq_desc *desc);
bool rust_helper_irq_thread_state_desc_dec_threads_active(struct irq_desc *desc);
void rust_helper_irq_thread_state_desc_wake_thread_waiters(
	struct irq_desc *desc);
void rust_helper_irq_thread_state_desc_wait_thread_ready(
	struct irq_desc *desc, const struct irqaction *action);
void rust_helper_irq_thread_state_desc_unmask_threaded(struct irq_desc *desc);
void rust_helper_irq_thread_state_chip_bus_lock(struct irq_desc *desc);
void rust_helper_irq_thread_state_chip_bus_sync_unlock(struct irq_desc *desc);
void rust_helper_irq_thread_state_cpu_relax(void);

void rust_helper_irq_thread_state_lock_desc_irqsave(struct irq_desc *desc,
						    unsigned long *flags);
void rust_helper_irq_thread_state_unlock_desc_irqrestore(struct irq_desc *desc,
							 unsigned long flags);
void rust_helper_irq_thread_state_lock_desc_irq(struct irq_desc *desc);
void rust_helper_irq_thread_state_unlock_desc_irq(struct irq_desc *desc);

bool rust_helper_irq_thread_state_kthread_should_stop(void);
void rust_helper_irq_thread_state_set_current_interruptible(void);
void rust_helper_irq_thread_state_set_current_running(void);
void rust_helper_irq_thread_state_schedule(void);
void rust_helper_irq_thread_state_local_bh_disable(void);
void rust_helper_irq_thread_state_local_bh_enable(void);
void rust_helper_irq_thread_state_local_irq_disable(void);
void rust_helper_irq_thread_state_local_irq_enable(void);
bool rust_helper_irq_thread_state_force_irqthreads(void);
void rust_helper_irq_thread_state_sched_fifo(void);
void rust_helper_irq_thread_state_sched_fifo_secondary(void);
bool rust_helper_irq_thread_state_refresh_thread_affinity(struct irq_desc *desc);
bool rust_helper_irq_thread_state_current_exiting(void);
void rust_helper_irq_thread_state_warn_unexpected_dtor(void);
void rust_helper_irq_thread_state_report_dying_action(
	const struct irqaction *action);
void rust_helper_irq_thread_state_warn_no_secondary(void);
void rust_helper_irq_thread_state_warn_per_cpu_devid(void);

void rust_helper_irq_thread_state_init_dtor_work(struct irqaction *action);
void rust_helper_irq_thread_state_task_work_add(struct irqaction *action);
void rust_helper_irq_thread_state_task_work_cancel_dtor_current(void);
struct irqaction *
rust_helper_irq_thread_state_task_work_action(const struct callback_head *work);
void rust_helper_irq_thread_state_wake_task(struct task_struct *task);

struct task_struct *
rust_helper_irq_thread_state_create_thread_primary(struct irqaction *action,
						   unsigned int irq, int *err);
struct task_struct *rust_helper_irq_thread_state_create_thread_secondary(
	struct irqaction *action, unsigned int irq, int *err);
void rust_helper_irq_thread_state_get_task_ref(struct task_struct *task);
void rust_helper_irq_thread_state_bind_thread(struct task_struct *task);
struct irqaction *rust_helper_irq_thread_state_alloc_secondary_action(void);
void rust_helper_irq_thread_state_init_secondary_action(
	struct irqaction *secondary, const struct irqaction *source);
void rust_helper_irq_thread_state_stop_thread_put(struct task_struct *thread);
void rust_helper_irq_thread_state_wait_exit_work(struct irqaction *action);

#ifdef CONFIG_IRQ_THREAD_STATE_KUNIT_TEST
void rust_irq_thread_state_test_reset(void);
void rust_irq_thread_state_test_fail_next(u32 entry);
void rust_irq_thread_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_irq_thread_state_test_failures(void);
u32 rust_irq_thread_state_test_count(u32 entry, u32 stage);
bool rust_irq_thread_state_test_state_clear(void);
bool rust_irq_thread_state_test_observe_all(void);
#endif /* CONFIG_IRQ_THREAD_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_IRQ_THREAD_STATE */

#ifdef CONFIG_IRQ_THREAD_STATE_KUNIT_TEST

bool irq_thread_state_test_active_action(const struct irqaction *action);
bool irq_thread_state_test_active_desc(const struct irq_desc *desc);
void irq_thread_state_test_set_force(bool enable);
void irq_thread_state_test_set_exiting(bool exiting);

#endif /* CONFIG_IRQ_THREAD_STATE_KUNIT_TEST */

#endif /* _LINUX_IRQ_THREAD_STATE_RUST_H */
