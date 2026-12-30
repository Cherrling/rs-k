// SPDX-License-Identifier: GPL-2.0
/*
 * This file contains the base functions to manage periodic tick
 * related events.
 *
 * Copyright(C) 2005-2006, Linutronix GmbH, Thomas Gleixner <tglx@kernel.org>
 * Copyright(C) 2005-2007, Red Hat, Inc., Ingo Molnar
 * Copyright(C) 2006-2007, Timesys Corp., Thomas Gleixner
 */
#include <linux/compiler.h>
#include <linux/cpu.h>
#include <linux/err.h>
#include <linux/hrtimer.h>
#include <linux/interrupt.h>
#include <linux/nmi.h>
#include <linux/percpu.h>
#include <linux/profile.h>
#include <linux/sched.h>
#include <linux/tick-device-state-rust.h>
#include <linux/module.h>
#include <trace/events/power.h>

#include <asm/irq_regs.h>

#include "tick-internal.h"

/*
 * Tick devices
 */
DEFINE_PER_CPU(struct tick_device, tick_cpu_device);
/*
 * Tick next event: keeps track of the tick time. It's updated by the
 * CPU which handles the tick and protected by jiffies_lock. There is
 * no requirement to write hold the jiffies seqcount for it.
 */
ktime_t tick_next_period;

/*
 * tick_do_timer_cpu is a timer core internal variable which holds the CPU NR
 * which is responsible for calling do_timer(), i.e. the timekeeping stuff. This
 * variable has two functions:
 *
 * 1) Prevent a thundering herd issue of a gazillion of CPUs trying to grab the
 *    timekeeping lock all at once. Only the CPU which is assigned to do the
 *    update is handling it.
 *
 * 2) Hand off the duty in the NOHZ idle case by setting the value to
 *    TICK_DO_TIMER_NONE, i.e. a non existing CPU. So the next cpu which looks
 *    at it will take over and keep the time keeping alive.  The handover
 *    procedure also covers cpu hotplug.
 */
int tick_do_timer_cpu __read_mostly = TICK_DO_TIMER_BOOT;
#ifdef CONFIG_NO_HZ_FULL
/*
 * tick_do_timer_boot_cpu indicates the boot CPU temporarily owns
 * tick_do_timer_cpu and it should be taken over by an eligible secondary
 * when one comes online.
 */
static int tick_do_timer_boot_cpu __read_mostly = -1;
#endif

/*
 * Debugging: see timer_list.c
 */
#ifndef CONFIG_RUST_TICK_DEVICE_STATE
struct tick_device *tick_get_device(int cpu)
{
	return &per_cpu(tick_cpu_device, cpu);
}

/**
 * tick_is_oneshot_available - check for a oneshot capable event device
 */
int tick_is_oneshot_available(void)
{
	struct clock_event_device *dev = __this_cpu_read(tick_cpu_device.evtdev);

	if (!dev || !(dev->features & CLOCK_EVT_FEAT_ONESHOT))
		return 0;
	if (!(dev->features & CLOCK_EVT_FEAT_C3STOP))
		return 1;
	return tick_broadcast_oneshot_available();
}

/*
 * Periodic tick
 */
static void tick_periodic(int cpu)
{
	if (READ_ONCE(tick_do_timer_cpu) == cpu) {
		raw_spin_lock(&jiffies_lock);
		write_seqcount_begin(&jiffies_seq);

		/* Keep track of the next tick event */
		tick_next_period = ktime_add_ns(tick_next_period, TICK_NSEC);

		do_timer(1);
		write_seqcount_end(&jiffies_seq);
		raw_spin_unlock(&jiffies_lock);
		update_wall_time();
	}

	update_process_times(user_mode(get_irq_regs()));
	profile_tick(CPU_PROFILING);
}

/*
 * Event handler for periodic ticks
 */
void tick_handle_periodic(struct clock_event_device *dev)
{
	int cpu = smp_processor_id();
	ktime_t next = dev->next_event;

	dev->next_event_forced = 0;
	tick_periodic(cpu);

	/*
	 * The cpu might have transitioned to HIGHRES or NOHZ mode via
	 * update_process_times() -> run_local_timers() ->
	 * hrtimer_run_queues().
	 */
	if (IS_ENABLED(CONFIG_TICK_ONESHOT) && dev->event_handler != tick_handle_periodic)
		return;

	if (!clockevent_state_oneshot(dev))
		return;
	for (;;) {
		/*
		 * Setup the next period for devices, which do not have
		 * periodic mode:
		 */
		next = ktime_add_ns(next, TICK_NSEC);

		if (!clockevents_program_event(dev, next, false))
			return;
		/*
		 * Have to be careful here. If we're in oneshot mode,
		 * before we call tick_periodic() in a loop, we need
		 * to be sure we're using a real hardware clocksource.
		 * Otherwise we could get trapped in an infinite
		 * loop, as the tick_periodic() increments jiffies,
		 * which then will increment time, possibly causing
		 * the loop to trigger again and again.
		 */
		if (timekeeping_valid_for_hres())
			tick_periodic(cpu);
	}
}

/*
 * Setup the device for a periodic tick
 */
void tick_setup_periodic(struct clock_event_device *dev, int broadcast)
{
	tick_set_periodic_handler(dev, broadcast);

	/* Broadcast setup ? */
	if (!tick_device_is_functional(dev))
		return;

	if ((dev->features & CLOCK_EVT_FEAT_PERIODIC) &&
	    !tick_broadcast_oneshot_active()) {
		clockevents_switch_state(dev, CLOCK_EVT_STATE_PERIODIC);
	} else {
		unsigned int seq;
		ktime_t next;

		do {
			seq = read_seqcount_begin(&jiffies_seq);
			next = tick_next_period;
		} while (read_seqcount_retry(&jiffies_seq, seq));

		clockevents_switch_state(dev, CLOCK_EVT_STATE_ONESHOT);

		for (;;) {
			if (!clockevents_program_event(dev, next, false))
				return;
			next = ktime_add_ns(next, TICK_NSEC);
		}
	}
}

/*
 * Setup the tick device
 */
static void tick_setup_device(struct tick_device *td,
			      struct clock_event_device *newdev, int cpu,
			      const struct cpumask *cpumask)
{
	void (*handler)(struct clock_event_device *) = NULL;
	ktime_t next_event = 0;

	/*
	 * First device setup ?
	 */
	if (!td->evtdev) {
		/*
		 * If no cpu took the do_timer update, assign it to
		 * this cpu:
		 */
		if (READ_ONCE(tick_do_timer_cpu) == TICK_DO_TIMER_BOOT) {
			WRITE_ONCE(tick_do_timer_cpu, cpu);
			tick_next_period = ktime_get();
#ifdef CONFIG_NO_HZ_FULL
			/*
			 * The boot CPU may be nohz_full, in which case the
			 * first housekeeping secondary will take do_timer()
			 * from it.
			 */
			if (tick_nohz_full_cpu(cpu))
				tick_do_timer_boot_cpu = cpu;

		} else if (tick_do_timer_boot_cpu != -1 && !tick_nohz_full_cpu(cpu)) {
			tick_do_timer_boot_cpu = -1;
			/*
			 * The boot CPU will stay in periodic (NOHZ disabled)
			 * mode until clocksource_done_booting() called after
			 * smp_init() selects a high resolution clocksource and
			 * timekeeping_notify() kicks the NOHZ stuff alive.
			 *
			 * So this WRITE_ONCE can only race with the READ_ONCE
			 * check in tick_periodic() but this race is harmless.
			 */
			WRITE_ONCE(tick_do_timer_cpu, cpu);
#endif
		}

		/*
		 * Startup in periodic mode first.
		 */
		td->mode = TICKDEV_MODE_PERIODIC;
	} else {
		handler = td->evtdev->event_handler;
		next_event = td->evtdev->next_event;
		td->evtdev->event_handler = clockevents_handle_noop;
	}

	td->evtdev = newdev;

	/*
	 * When the device is not per cpu, pin the interrupt to the
	 * current cpu:
	 */
	if (!cpumask_equal(newdev->cpumask, cpumask))
		irq_set_affinity(newdev->irq, cpumask);

	/*
	 * When global broadcasting is active, check if the current
	 * device is registered as a placeholder for broadcast mode.
	 * This allows us to handle this x86 misfeature in a generic
	 * way. This function also returns !=0 when we keep the
	 * current active broadcast state for this CPU.
	 */
	if (tick_device_uses_broadcast(newdev, cpu))
		return;

	if (td->mode == TICKDEV_MODE_PERIODIC)
		tick_setup_periodic(newdev, 0);
	else
		tick_setup_oneshot(newdev, handler, next_event);
}

void tick_install_replacement(struct clock_event_device *newdev)
{
	struct tick_device *td = this_cpu_ptr(&tick_cpu_device);
	int cpu = smp_processor_id();

	clockevents_exchange_device(td->evtdev, newdev);
	tick_setup_device(td, newdev, cpu, cpumask_of(cpu));
	if (newdev->features & CLOCK_EVT_FEAT_ONESHOT)
		tick_oneshot_notify();
}

static bool tick_check_percpu(struct clock_event_device *curdev,
			      struct clock_event_device *newdev, int cpu)
{
	if (!cpumask_test_cpu(cpu, newdev->cpumask))
		return false;
	if (cpumask_equal(newdev->cpumask, cpumask_of(cpu)))
		return true;
	/* Check if irq affinity can be set */
	if (newdev->irq >= 0 && !irq_can_set_affinity(newdev->irq))
		return false;
	/* Prefer an existing cpu local device */
	if (curdev && cpumask_equal(curdev->cpumask, cpumask_of(cpu)))
		return false;
	return true;
}

static bool tick_check_preferred(struct clock_event_device *curdev,
				 struct clock_event_device *newdev)
{
	/* Prefer oneshot capable device */
	if (!(newdev->features & CLOCK_EVT_FEAT_ONESHOT)) {
		if (curdev && (curdev->features & CLOCK_EVT_FEAT_ONESHOT))
			return false;
		if (tick_oneshot_mode_active())
			return false;
	}

	/*
	 * Use the higher rated one, but prefer a CPU local device with a lower
	 * rating than a non-CPU local device
	 */
	return !curdev ||
		newdev->rating > curdev->rating ||
	       !cpumask_equal(curdev->cpumask, newdev->cpumask);
}

/*
 * Check whether the new device is a better fit than curdev. curdev
 * can be NULL !
 */
bool tick_check_replacement(struct clock_event_device *curdev,
			    struct clock_event_device *newdev)
{
	if (!tick_check_percpu(curdev, newdev, smp_processor_id()))
		return false;

	return tick_check_preferred(curdev, newdev);
}

/*
 * Check, if the new registered device should be used. Called with
 * clockevents_lock held and interrupts disabled.
 */
void tick_check_new_device(struct clock_event_device *newdev)
{
	struct clock_event_device *curdev;
	struct tick_device *td;
	int cpu;

	cpu = smp_processor_id();
	td = &per_cpu(tick_cpu_device, cpu);
	curdev = td->evtdev;

	if (!tick_check_replacement(curdev, newdev))
		goto out_bc;

	if (!try_module_get(newdev->owner))
		return;

	/*
	 * Replace the eventually existing device by the new
	 * device. If the current device is the broadcast device, do
	 * not give it back to the clockevents layer !
	 */
	if (tick_is_broadcast_device(curdev)) {
		clockevents_shutdown(curdev);
		curdev = NULL;
	}
	clockevents_exchange_device(curdev, newdev);
	tick_setup_device(td, newdev, cpu, cpumask_of(cpu));
	if (newdev->features & CLOCK_EVT_FEAT_ONESHOT)
		tick_oneshot_notify();
	return;

out_bc:
	/*
	 * Can the new device be used as a broadcast device ?
	 */
	tick_install_broadcast_device(newdev, cpu);
}
#endif /* !CONFIG_RUST_TICK_DEVICE_STATE */

/**
 * tick_broadcast_oneshot_control - Enter/exit broadcast oneshot mode
 * @state:	The target state (enter/exit)
 *
 * The system enters/leaves a state, where affected devices might stop
 * Returns 0 on success, -EBUSY if the cpu is used to broadcast wakeups.
 *
 * Called with interrupts disabled, so clockevents_lock is not
 * required here because the local clock event device cannot go away
 * under us.
 */
#ifndef CONFIG_RUST_TICK_DEVICE_STATE
int tick_broadcast_oneshot_control(enum tick_broadcast_state state)
{
	struct tick_device *td = this_cpu_ptr(&tick_cpu_device);

	if (!(td->evtdev->features & CLOCK_EVT_FEAT_C3STOP))
		return 0;

	return __tick_broadcast_oneshot_control(state);
}
#endif /* !CONFIG_RUST_TICK_DEVICE_STATE */
EXPORT_SYMBOL_GPL(tick_broadcast_oneshot_control);

#ifdef CONFIG_HOTPLUG_CPU
void tick_assert_timekeeping_handover(void)
{
	WARN_ON_ONCE(tick_do_timer_cpu == smp_processor_id());
}

#ifndef CONFIG_RUST_TICK_DEVICE_STATE
/*
 * Stop the tick and transfer the timekeeping job away from a dying cpu.
 */
int tick_cpu_dying(unsigned int dying_cpu)
{
	/*
	 * If the current CPU is the timekeeper, it's the only one that can
	 * safely hand over its duty. Also all online CPUs are in stop
	 * machine, guaranteed not to be idle, therefore there is no
	 * concurrency and it's safe to pick any online successor.
	 */
	if (tick_do_timer_cpu == dying_cpu)
		tick_do_timer_cpu = cpumask_first(cpu_online_mask);

	/* Make sure the CPU won't try to retake the timekeeping duty */
	tick_sched_timer_dying(dying_cpu);

	/* Remove CPU from timer broadcasting */
	tick_offline_cpu(dying_cpu);

	return 0;
}

/*
 * Shutdown an event device on the outgoing CPU:
 *
 * Called by the dying CPU during teardown, with clockevents_lock held
 * and interrupts disabled.
 */
void tick_shutdown(void)
{
	struct tick_device *td = this_cpu_ptr(&tick_cpu_device);
	struct clock_event_device *dev = td->evtdev;

	td->mode = TICKDEV_MODE_PERIODIC;
	if (dev) {
		clockevents_exchange_device(dev, NULL);
		dev->event_handler = clockevents_handle_noop;
		td->evtdev = NULL;
	}
}
#endif /* !CONFIG_RUST_TICK_DEVICE_STATE */
#endif

#ifndef CONFIG_RUST_TICK_DEVICE_STATE
/**
 * tick_suspend_local - Suspend the local tick device
 *
 * Called from the local cpu for freeze with interrupts disabled.
 *
 * No locks required. Nothing can change the per cpu device.
 */
void tick_suspend_local(void)
{
	struct tick_device *td = this_cpu_ptr(&tick_cpu_device);

	clockevents_shutdown(td->evtdev);
}

/**
 * tick_resume_local - Resume the local tick device
 *
 * Called from the local CPU for unfreeze or XEN resume magic.
 *
 * No locks required. Nothing can change the per cpu device.
 */
void tick_resume_local(void)
{
	struct tick_device *td = this_cpu_ptr(&tick_cpu_device);
	bool broadcast = tick_resume_check_broadcast();

	clockevents_tick_resume(td->evtdev);
	if (!broadcast) {
		if (td->mode == TICKDEV_MODE_PERIODIC)
			tick_setup_periodic(td->evtdev, 0);
		else
			tick_resume_oneshot();
	}

	/*
	 * Ensure that hrtimers are up to date and the clockevents device
	 * is reprogrammed correctly when high resolution timers are
	 * enabled.
	 */
	hrtimers_resume_local();
}

/**
 * tick_suspend - Suspend the tick and the broadcast device
 *
 * Called from syscore_suspend() via timekeeping_suspend with only one
 * CPU online and interrupts disabled or from tick_unfreeze() under
 * tick_freeze_lock.
 *
 * No locks required. Nothing can change the per cpu device.
 */
void tick_suspend(void)
{
	tick_suspend_local();
	tick_suspend_broadcast();
}

/**
 * tick_resume - Resume the tick and the broadcast device
 *
 * Called from syscore_resume() via timekeeping_resume with only one
 * CPU online and interrupts disabled.
 *
 * No locks required. Nothing can change the per cpu device.
 */
void tick_resume(void)
{
	tick_resume_broadcast();
	tick_resume_local();
}
#endif /* !CONFIG_RUST_TICK_DEVICE_STATE */

#ifdef CONFIG_SUSPEND
static DEFINE_RAW_SPINLOCK(tick_freeze_lock);
static DEFINE_WAIT_OVERRIDE_MAP(tick_freeze_map, LD_WAIT_SLEEP);
static unsigned int tick_freeze_depth;

#ifndef CONFIG_RUST_TICK_DEVICE_STATE
/**
 * tick_freeze - Suspend the local tick and (possibly) timekeeping.
 *
 * Check if this is the last online CPU executing the function and if so,
 * suspend timekeeping.  Otherwise suspend the local tick.
 *
 * Call with interrupts disabled.  Must be balanced with %tick_unfreeze().
 * Interrupts must not be enabled before the subsequent %tick_unfreeze().
 */
void tick_freeze(void)
{
	raw_spin_lock(&tick_freeze_lock);

	tick_freeze_depth++;
	if (tick_freeze_depth == num_online_cpus()) {
		trace_suspend_resume(TPS("timekeeping_freeze"),
				     smp_processor_id(), true);
		/*
		 * All other CPUs have their interrupts disabled and are
		 * suspended to idle. Other tasks have been frozen so there
		 * is no scheduling happening. This means that there is no
		 * concurrency in the system at this point. Therefore it is
		 * okay to acquire a sleeping lock on PREEMPT_RT, such as a
		 * spinlock, because the lock cannot be held by other CPUs
		 * or threads and acquiring it cannot block.
		 *
		 * Inform lockdep about the situation.
		 */
		lock_map_acquire_try(&tick_freeze_map);
		system_state = SYSTEM_SUSPEND;
		sched_clock_suspend();
		timekeeping_suspend();
		lock_map_release(&tick_freeze_map);
	} else {
		tick_suspend_local();
	}

	raw_spin_unlock(&tick_freeze_lock);
}

/**
 * tick_unfreeze - Resume the local tick and (possibly) timekeeping.
 *
 * Check if this is the first CPU executing the function and if so, resume
 * timekeeping.  Otherwise resume the local tick.
 *
 * Call with interrupts disabled.  Must be balanced with %tick_freeze().
 * Interrupts must not be enabled after the preceding %tick_freeze().
 */
void tick_unfreeze(void)
{
	raw_spin_lock(&tick_freeze_lock);

	if (tick_freeze_depth == num_online_cpus()) {
		/*
		 * Similar to tick_freeze(). On resumption the first CPU may
		 * acquire uncontended sleeping locks while other CPUs block on
		 * tick_freeze_lock.
		 */
		lock_map_acquire_try(&tick_freeze_map);
		timekeeping_resume();
		sched_clock_resume();
		lock_map_release(&tick_freeze_map);

		system_state = SYSTEM_RUNNING;
		trace_suspend_resume(TPS("timekeeping_freeze"),
				     smp_processor_id(), false);
	} else {
		touch_softlockup_watchdog();
		tick_resume_local();
	}

	tick_freeze_depth--;

	raw_spin_unlock(&tick_freeze_lock);
}
#endif /* !CONFIG_RUST_TICK_DEVICE_STATE */
#endif /* CONFIG_SUSPEND */

/**
 * tick_init - initialize the tick control
 */
void __init tick_init(void)
{
	tick_broadcast_init();
	tick_nohz_init();
}

#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
static struct tick_device_state_test_context *tick_device_state_test_ctx;
static struct task_struct *tick_device_state_test_ctx_owner;

static inline struct tick_device_state_test_context *
tick_device_state_test_current_context(void)
{
	if (!in_task() ||
	    READ_ONCE(tick_device_state_test_ctx_owner) != current)
		return NULL;
	return READ_ONCE(tick_device_state_test_ctx);
}

void tick_device_state_test_set_context(
	struct tick_device_state_test_context *ctx)
{
	WRITE_ONCE(tick_device_state_test_ctx, ctx);
	WRITE_ONCE(tick_device_state_test_ctx_owner, current);
}

void tick_device_state_test_clear_context(void)
{
	WRITE_ONCE(tick_device_state_test_ctx_owner, NULL);
	WRITE_ONCE(tick_device_state_test_ctx, NULL);
}
#endif

#ifdef CONFIG_RUST_TICK_DEVICE_STATE

struct tick_device *rust_helper_tick_device_state_this(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->td;
#endif
	return this_cpu_ptr(&tick_cpu_device);
}

struct tick_device *rust_helper_tick_device_state_for_cpu(int cpu)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->td;
#endif
	return &per_cpu(tick_cpu_device, cpu);
}

struct clock_event_device *
rust_helper_tick_device_state_event(struct tick_device *td)
{
	return td->evtdev;
}

void rust_helper_tick_device_state_event_set(struct tick_device *td,
					     struct clock_event_device *dev)
{
	td->evtdev = dev;
}

unsigned int rust_helper_tick_device_state_mode(struct tick_device *td)
{
	return td->mode;
}

void rust_helper_tick_device_state_mode_set(struct tick_device *td,
					    unsigned int mode)
{
	td->mode = mode;
}

void (*rust_helper_tick_device_state_handler(struct clock_event_device *dev))(
	struct clock_event_device *)
{
	return dev->event_handler;
}

void rust_helper_tick_device_state_handler_set(
	struct clock_event_device *dev,
	void (*handler)(struct clock_event_device *))
{
	dev->event_handler = handler;
}

void rust_helper_tick_device_state_handler_noop_set(
	struct clock_event_device *dev)
{
	dev->event_handler = clockevents_handle_noop;
}

bool rust_helper_tick_device_state_handler_is_periodic(
	const struct clock_event_device *dev)
{
	return dev->event_handler == tick_handle_periodic;
}

int rust_helper_tick_device_state_rating(const struct clock_event_device *dev)
{
	return dev->rating;
}

int rust_helper_tick_device_state_irq(const struct clock_event_device *dev)
{
	return dev->irq;
}

bool rust_helper_tick_device_state_irq_can_set_affinity(
	const struct clock_event_device *dev)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()
			->irq_affinity_allowed;
#endif
	return dev->irq < 0 || irq_can_set_affinity(dev->irq);
}

void rust_helper_tick_device_state_irq_set_affinity(
	const struct clock_event_device *dev, const struct cpumask *mask)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->irq_affinity_calls++;
		return;
	}
#endif
	irq_set_affinity(dev->irq, mask);
}

bool rust_helper_tick_device_state_cpumask_equal(const struct cpumask *a,
						 const struct cpumask *b)
{
	return cpumask_equal(a, b);
}

bool rust_helper_tick_device_state_nohz_full_cpu(int cpu)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->nohz_full;
#endif
	return tick_nohz_full_cpu(cpu);
}

int rust_helper_tick_device_state_do_timer_cpu(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->do_timer_cpu;
#endif
	return READ_ONCE(tick_do_timer_cpu);
}

void rust_helper_tick_device_state_set_do_timer_cpu(int cpu)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->do_timer_cpu = cpu;
		return;
	}
#endif
	WRITE_ONCE(tick_do_timer_cpu, cpu);
}

#ifdef CONFIG_NO_HZ_FULL
int rust_helper_tick_device_state_do_timer_boot_cpu(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->boot_cpu;
#endif
	return READ_ONCE(tick_do_timer_boot_cpu);
}

void rust_helper_tick_device_state_set_do_timer_boot_cpu(int cpu)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->boot_cpu = cpu;
		return;
	}
#endif
	WRITE_ONCE(tick_do_timer_boot_cpu, cpu);
}
#endif

ktime_t rust_helper_tick_device_state_next_period(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->next_period;
#endif
	return READ_ONCE(tick_next_period);
}

void rust_helper_tick_device_state_set_next_period(ktime_t next)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->next_period = next;
		return;
	}
#endif
	WRITE_ONCE(tick_next_period, next);
}

ktime_t rust_helper_tick_device_state_advance_next_period(ktime_t next)
{
	return ktime_add_ns(next, TICK_NSEC);
}

ktime_t rust_helper_tick_device_state_now(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->now;
#endif
	return ktime_get();
}

bool rust_helper_tick_device_state_timekeeping_valid_for_hres(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()
			->timekeeping_valid;
#endif
	return timekeeping_valid_for_hres();
}

int rust_helper_tick_device_state_first_online_cpu(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()
			->first_online_cpu;
#endif
	return cpumask_first(cpu_online_mask);
}

unsigned int rust_helper_tick_device_state_num_online_cpus(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->online_cpus;
#endif
	return num_online_cpus();
}

void rust_helper_tick_device_state_lock_jiffies(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->jiffies_lock_calls++;
		return;
	}
#endif
	raw_spin_lock(&jiffies_lock);
}

void rust_helper_tick_device_state_unlock_jiffies(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->jiffies_unlock_calls++;
		return;
	}
#endif
	raw_spin_unlock(&jiffies_lock);
}

void rust_helper_tick_device_state_jiffies_seq_write_begin(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->seq_begin_calls++;
		return;
	}
#endif
	write_seqcount_begin(&jiffies_seq);
}

unsigned int rust_helper_tick_device_state_jiffies_seq_begin(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->seq_begin_calls++;
		return 1;
	}
#endif
	return read_seqcount_begin(&jiffies_seq);
}

bool rust_helper_tick_device_state_jiffies_seq_retry(unsigned int seq)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->seq_retry_calls++;
		return false;
	}
#endif
	return read_seqcount_retry(&jiffies_seq, seq);
}

void rust_helper_tick_device_state_jiffies_seq_end(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->seq_end_calls++;
		return;
	}
#endif
	write_seqcount_end(&jiffies_seq);
}

bool rust_helper_tick_device_state_user_mode(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->user_mode;
#endif
	return user_mode(get_irq_regs());
}

void rust_helper_tick_device_state_do_timer_once(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->do_timer_calls++;
		return;
	}
#endif
	do_timer(1);
}

void rust_helper_tick_device_state_update_wall_time(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->wall_time_calls++;
		return;
	}
#endif
	update_wall_time();
}

void rust_helper_tick_device_state_update_process_times(bool user)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->process_tick_calls++;
		return;
	}
#endif
	update_process_times(user);
}

void rust_helper_tick_device_state_profile_tick(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->profile_tick_calls++;
		return;
	}
#endif
	profile_tick(CPU_PROFILING);
}

void rust_helper_tick_device_state_tick_oneshot_notify(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->oneshot_notify_calls++;
		return;
	}
#endif
	tick_oneshot_notify();
}

void rust_helper_tick_device_state_tick_sched_timer_dying(unsigned int cpu)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->sched_timer_dying_calls++;
		return;
	}
#endif
	tick_sched_timer_dying(cpu);
}

void rust_helper_tick_device_state_hrtimers_resume_local(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->hrtimers_resume_calls++;
		return;
	}
#endif
	hrtimers_resume_local();
}

bool rust_helper_tick_device_state_module_get(struct clock_event_device *dev)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->module_get_calls++;
		return tick_device_state_test_current_context()
			->module_get_result;
	}
#endif
	return try_module_get(dev->owner);
}

#ifdef CONFIG_SUSPEND
void rust_helper_tick_device_state_lock_freeze(void)
{
	raw_spin_lock(&tick_freeze_lock);
}

void rust_helper_tick_device_state_unlock_freeze(void)
{
	raw_spin_unlock(&tick_freeze_lock);
}

unsigned int rust_helper_tick_device_state_freeze_depth(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context())
		return tick_device_state_test_current_context()->freeze_depth;
#endif
	return tick_freeze_depth;
}

void rust_helper_tick_device_state_freeze_depth_set(unsigned int depth)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->freeze_depth = depth;
		return;
	}
#endif
	tick_freeze_depth = depth;
}

void rust_helper_tick_device_state_trace_freeze(unsigned int cpu, bool entering)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->trace_freeze_calls++;
		return;
	}
#endif
	trace_suspend_resume(TPS("timekeeping_freeze"), cpu, entering);
}

void rust_helper_tick_device_state_lockdep_freeze(bool acquire)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->lockdep_calls++;
		return;
	}
#endif
	if (acquire)
		lock_map_acquire_try(&tick_freeze_map);
	else
		lock_map_release(&tick_freeze_map);
}

void rust_helper_tick_device_state_timekeeping_suspend(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->timekeeping_suspend_calls++;
		return;
	}
#endif
	timekeeping_suspend();
}

void rust_helper_tick_device_state_timekeeping_resume(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->timekeeping_resume_calls++;
		return;
	}
#endif
	timekeeping_resume();
}

void rust_helper_tick_device_state_sched_clock_suspend(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->sched_clock_suspend_calls++;
		return;
	}
#endif
	sched_clock_suspend();
}

void rust_helper_tick_device_state_sched_clock_resume(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()
			->sched_clock_resume_calls++;
		return;
	}
#endif
	sched_clock_resume();
}

void rust_helper_tick_device_state_touch_softlockup_watchdog(void)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->watchdog_calls++;
		return;
	}
#endif
	touch_softlockup_watchdog();
}

void rust_helper_tick_device_state_set_system_state(unsigned int state)
{
#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->system_state_calls++;
		return;
	}
#endif
	system_state = (enum system_states)state;
}
#endif /* CONFIG_SUSPEND */

void rust_helper_tick_device_state_report_switch_failure(void)
{
	pr_info("Clockevents: could not switch to one-shot mode:");
}

void rust_helper_tick_device_state_report_no_device(void)
{
	pr_cont(" no tick device\n");
}

void rust_helper_tick_device_state_report_not_functional(
	const struct clock_event_device *dev)
{
	pr_cont(" %s is not functional.\n", dev->name);
}

void rust_helper_tick_device_state_report_no_oneshot(
	const struct clock_event_device *dev)
{
	pr_cont(" %s does not support one-shot mode.\n", dev->name);
}

#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
bool tick_device_state_test_active(void)
{
	return tick_device_state_test_current_context();
}

void tick_device_state_test_clockevents_exchange(
	struct clock_event_device *olddev, struct clock_event_device *newdev)
{
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->exchange_calls++;
		tick_device_state_test_current_context()->olddev = olddev;
		tick_device_state_test_current_context()->newdev = newdev;
	}
}

int tick_device_state_test_device_uses_broadcast(struct clock_event_device *dev,
						 int cpu)
{
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->uses_broadcast_calls++;
		return tick_device_state_test_current_context()->broadcast_uses;
	}
	return 0;
}

void tick_device_state_test_install_broadcast_device(
	struct clock_event_device *dev, int cpu)
{
	if (tick_device_state_test_current_context())
		tick_device_state_test_current_context()
			->install_broadcast_calls++;
}

void tick_device_state_test_suspend_broadcast(void)
{
	if (tick_device_state_test_current_context())
		tick_device_state_test_current_context()
			->suspend_broadcast_calls++;
}

bool tick_device_state_test_resume_check_broadcast(void)
{
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->resume_check_calls++;
		return tick_device_state_test_current_context()
			->broadcast_resume_check;
	}
	return false;
}

void tick_device_state_test_resume_broadcast(void)
{
	if (tick_device_state_test_current_context())
		tick_device_state_test_current_context()
			->resume_broadcast_calls++;
}

void tick_device_state_test_broadcast_switch_to_oneshot(void)
{
	if (tick_device_state_test_current_context())
		tick_device_state_test_current_context()->switch_oneshot_calls++;
}

void tick_device_state_test_tick_offline_cpu(unsigned int cpu)
{
	if (tick_device_state_test_current_context())
		tick_device_state_test_current_context()->offline_calls++;
}

void tick_device_state_test_module_put(struct clock_event_device *dev)
{
	if (tick_device_state_test_current_context()) {
		tick_device_state_test_current_context()->module_put_calls++;
		return;
	}
	module_put(dev->owner);
}
#endif

#endif /* CONFIG_RUST_TICK_DEVICE_STATE */
