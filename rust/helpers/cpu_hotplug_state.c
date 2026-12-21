// SPDX-License-Identifier: GPL-2.0

#include <linux/cpu-hotplug-state-rust.h>
#include <linux/cpu.h>
#include <linux/cpumask.h>
#include <linux/irq.h>
#include <linux/irqflags.h>
#include <linux/kasan.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/rcutree.h>
#include <linux/sched/isolation.h>
#include <linux/sched/smt.h>
#include <linux/scs.h>
#include <linux/stop_machine.h>
#include <linux/tick.h>

#include <asm/smp.h>

#include "../../kernel/smpboot.h"

extern cpumask_t cpus_booted_once_mask;

__rust_helper bool rust_helper_cpu_hotplug_state_warn_once(bool condition)
{
	WARN_ON_ONCE(condition);
	return condition;
}

__rust_helper void rust_helper_cpu_hotplug_state_warn(bool condition)
{
	WARN_ON(condition);
}

__rust_helper void rust_helper_cpu_hotplug_state_bug(bool condition)
{
	if (condition)
		BUG();
}

__rust_helper void rust_helper_cpu_hotplug_state_smp_mb(void)
{
	smp_mb(); /* Publish state before the AP observes should_run. */
}

__rust_helper int
rust_helper_cpu_hotplug_state_wake_process(struct task_struct *task)
{
	return wake_up_process(task);
}

__rust_helper bool rust_helper_cpu_hotplug_state_cpu_online(unsigned int cpu)
{
	return cpu_online(cpu);
}

__rust_helper bool rust_helper_cpu_hotplug_state_cpu_present(unsigned int cpu)
{
	return cpu_present(cpu);
}

__rust_helper bool rust_helper_cpu_hotplug_state_cpu_dying(unsigned int cpu)
{
	return cpu_dying(cpu);
}

__rust_helper void rust_helper_cpu_hotplug_state_set_cpu_dying(unsigned int cpu,
							       bool dying)
{
	set_cpu_dying(cpu, dying);
}

__rust_helper unsigned int rust_helper_cpu_hotplug_state_num_online_cpus(void)
{
	return num_online_cpus();
}

__rust_helper bool rust_helper_cpu_hotplug_state_housekeeping_online(void)
{
	return cpumask_any_and(cpu_online_mask,
			       housekeeping_cpumask(HK_TYPE_DOMAIN)) <
	       nr_cpu_ids;
}

__rust_helper void rust_helper_cpu_hotplug_state_cpus_write_lock(void)
{
	cpus_write_lock();
}

__rust_helper void rust_helper_cpu_hotplug_state_cpus_write_unlock(void)
{
	cpus_write_unlock();
}

__rust_helper void rust_helper_cpu_hotplug_state_arch_smt_update(void)
{
	arch_smt_update();
}

__rust_helper void rust_helper_cpu_hotplug_state_set_tasks_frozen(int frozen)
{
	cpuhp_tasks_frozen = frozen;
}

__rust_helper int rust_helper_cpu_hotplug_state_prepare_idle(unsigned int cpu)
{
	struct task_struct *idle = idle_thread_get(cpu);

	if (IS_ERR(idle))
		return PTR_ERR(idle);

	scs_task_reset(idle);
	kasan_unpoison_task_stack(idle);
	return 0;
}

__rust_helper unsigned int rust_helper_cpu_hotplug_state_current_cpu(void)
{
	return smp_processor_id();
}

__rust_helper int rust_helper_cpu_hotplug_state_cpu_disable(void)
{
	return __cpu_disable();
}

__rust_helper void
rust_helper_cpu_hotplug_state_stop_machine_park(unsigned int cpu)
{
	stop_machine_park(cpu);
}

__rust_helper void
rust_helper_cpu_hotplug_state_kthread_park(struct task_struct *task)
{
	kthread_park(task);
}

__rust_helper void
rust_helper_cpu_hotplug_state_kthread_unpark(struct task_struct *task)
{
	kthread_unpark(task);
}

__rust_helper void rust_helper_cpu_hotplug_state_irq_lock_sparse(void)
{
	irq_lock_sparse();
}

__rust_helper void rust_helper_cpu_hotplug_state_irq_unlock_sparse(void)
{
	irq_unlock_sparse();
}

__rust_helper void
rust_helper_cpu_hotplug_state_broadcast_tick_pull(unsigned int cpu)
{
	hotplug_cpu__broadcast_tick_pull(cpu);
}

__rust_helper void rust_helper_cpu_hotplug_state_cpu_die(unsigned int cpu)
{
	__cpu_die(cpu);
}

__rust_helper void
rust_helper_cpu_hotplug_state_lockdep_cleanup_dead_cpu(unsigned int cpu)
{
	lockdep_cleanup_dead_cpu(cpu, idle_thread_get(cpu));
}

__rust_helper void
rust_helper_cpu_hotplug_state_rcutree_migrate_callbacks(unsigned int cpu)
{
	rcutree_migrate_callbacks(cpu);
}

__rust_helper void
rust_helper_cpu_hotplug_state_tick_assert_timekeeping_handover(void)
{
	tick_assert_timekeeping_handover();
}

__rust_helper void rust_helper_cpu_hotplug_state_rcutree_report_cpu_dead(void)
{
	rcutree_report_cpu_dead();
}

__rust_helper void
rust_helper_cpu_hotplug_state_rcutree_report_cpu_starting(unsigned int cpu)
{
	rcutree_report_cpu_starting(cpu);
}

__rust_helper void
rust_helper_cpu_hotplug_state_set_booted_once(unsigned int cpu)
{
	cpumask_set_cpu(cpu, &cpus_booted_once_mask);
}

__rust_helper void
rust_helper_cpu_hotplug_state_stop_machine_unpark(unsigned int cpu)
{
	stop_machine_unpark(cpu);
}

__rust_helper unsigned int rust_helper_cpu_hotplug_state_first_present_cpu(void)
{
	return cpumask_first(cpu_present_mask);
}

__rust_helper unsigned int
rust_helper_cpu_hotplug_state_next_present_cpu(unsigned int cpu)
{
	return cpumask_next(cpu, cpu_present_mask);
}

__rust_helper void rust_helper_cpu_hotplug_state_local_irq_disable(void)
{
	local_irq_disable();
}

__rust_helper void rust_helper_cpu_hotplug_state_local_irq_enable(void)
{
	local_irq_enable();
}
