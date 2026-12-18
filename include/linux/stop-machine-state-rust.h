/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_STOP_MACHINE_STATE_RUST_H
#define _LINUX_STOP_MACHINE_STATE_RUST_H

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/cpumask_types.h>
#include <linux/smp.h>
#include <linux/stop_machine.h>

#ifdef CONFIG_SMP

enum multi_stop_state {
	MULTI_STOP_NONE,
	MULTI_STOP_PREPARE,
	MULTI_STOP_DISABLE_IRQ,
	MULTI_STOP_RUN,
	MULTI_STOP_EXIT,
};

struct multi_stop_data {
	cpu_stop_fn_t		fn;
	void			*data;
	unsigned int		num_threads;
	const struct cpumask	*active_cpus;

	enum multi_stop_state	state;
	atomic_t		thread_ack;
};

struct cpu_stop_done {
	atomic_t		nr_todo;
	int			ret;
	struct completion	completion;
};

#ifdef CONFIG_RUST_STOP_MACHINE_STATE

int rust_stop_machine_multi_cpu_stop(void *data);

#ifdef CONFIG_STOP_MACHINE_STATE_KUNIT_TEST

enum {
	RUST_STOP_MACHINE_ENTRY_CPUSLOCKED = 1,
	RUST_STOP_MACHINE_ENTRY_STOP_MACHINE = 2,
	RUST_STOP_MACHINE_ENTRY_CORE_CPUSLOCKED = 3,
	RUST_STOP_MACHINE_ENTRY_INACTIVE = 4,
	RUST_STOP_MACHINE_STAGE_ENTRY = 0,
	RUST_STOP_MACHINE_STAGE_PROGRESS = 1,
	RUST_STOP_MACHINE_STAGE_ROLLBACK = 2,
	RUST_STOP_MACHINE_STAGE_COMPLETE = 3,
};

void rust_stop_machine_state_test_reset(void);
void rust_stop_machine_state_test_fail_next(u32 entry);
void rust_stop_machine_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_stop_machine_state_test_failures(void);
u32 rust_stop_machine_state_test_count(u32 entry, u32 stage);
void rust_stop_machine_state_test_force_early_boot(void);
void rust_stop_machine_state_test_force_inactive(void);
bool rust_stop_machine_state_test_state_clear(void);
bool rust_stop_machine_state_test_observe_all(void);

#endif /* CONFIG_STOP_MACHINE_STATE_KUNIT_TEST */

bool rust_helper_stop_machine_initialized(void);
unsigned int rust_helper_stop_machine_num_online_cpus(void);
unsigned int rust_helper_stop_machine_num_active_cpus(void);
unsigned int
rust_helper_stop_machine_cpumask_weight(const struct cpumask *mask);
const struct cpumask *rust_helper_stop_machine_online_mask(void);
const struct cpumask *rust_helper_stop_machine_active_mask(void);
#ifdef CONFIG_SCHED_SMT
const struct cpumask *rust_helper_stop_machine_smt_mask(unsigned int cpu);
#endif
int rust_helper_stop_machine_first_cpu(const struct cpumask *mask);
bool rust_helper_stop_machine_test_cpu(int cpu, const struct cpumask *mask);

void rust_helper_stop_machine_init_data(struct multi_stop_data *msdata,
					cpu_stop_fn_t fn, void *data,
					unsigned int num_threads,
					const struct cpumask *active_cpus);
const struct cpumask *
rust_helper_stop_machine_active_cpus(struct multi_stop_data *msdata);
void rust_helper_stop_machine_ack_reset(struct multi_stop_data *msdata);
bool rust_helper_stop_machine_ack_dec_test(struct multi_stop_data *msdata);
unsigned int
rust_helper_stop_machine_state_get(struct multi_stop_data *msdata);
void rust_helper_stop_machine_state_set(struct multi_stop_data *msdata,
					unsigned int state);
void rust_helper_stop_machine_wmb(void);

int rust_helper_stop_machine_cpu_id(void);
unsigned long rust_helper_stop_machine_save_flags(void);
void rust_helper_stop_machine_disable_irq(void);
void rust_helper_stop_machine_hard_irq_disable(void);
void rust_helper_stop_machine_restore_irq(unsigned long flags);
void rust_helper_stop_machine_yield(const struct cpumask *cpumask);
void rust_helper_stop_machine_touch_nmi_watchdog(void);
void rust_helper_stop_machine_rcu_momentary_eqs(void);
int rust_helper_stop_machine_invoke(cpu_stop_fn_t fn, void *data);
int rust_helper_stop_machine_invoke_state(struct multi_stop_data *msdata);

void rust_helper_stop_machine_warn_threads(unsigned int num_threads);
void rust_helper_stop_machine_lockdep_assert_cpus(void);
void rust_helper_stop_machine_assert_inactive(int cpu);

void rust_helper_stop_machine_done_init(struct cpu_stop_done *done,
					unsigned int nr_todo);
void rust_helper_stop_machine_done_wait(struct cpu_stop_done *done);
bool rust_helper_stop_machine_done_complete(struct cpu_stop_done *done);
int rust_helper_stop_machine_done_result(struct cpu_stop_done *done);
bool rust_helper_stop_machine_queue_cpus(const struct cpumask *mask,
					 cpu_stop_fn_t fn, void *arg,
					 struct cpu_stop_done *done);

void rust_helper_stop_machine_stop_cpus_lock(void);
bool rust_helper_stop_machine_stop_cpus_trylock(void);
void rust_helper_stop_machine_stop_cpus_unlock(void);
void rust_helper_stop_machine_cpu_relax(void);
void rust_helper_stop_machine_cpus_read_lock(void);
void rust_helper_stop_machine_cpus_read_unlock(void);

#endif /* CONFIG_RUST_STOP_MACHINE_STATE */

#ifdef CONFIG_RUST_STOP_MACHINE_STATE
#ifdef CONFIG_STOP_MACHINE_STATE_KUNIT_TEST

bool rust_stop_machine_state_test_active(void);
bool rust_stop_machine_state_test_active_mask(struct cpumask *mask, int cpu);
void rust_stop_machine_state_test_lock(void);
void rust_stop_machine_state_test_unlock(void);
u32 rust_stop_machine_state_test_trylock_failures(void);

#endif /* CONFIG_STOP_MACHINE_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_STOP_MACHINE_STATE */

#endif /* CONFIG_SMP */

#endif /* _LINUX_STOP_MACHINE_STATE_RUST_H */
