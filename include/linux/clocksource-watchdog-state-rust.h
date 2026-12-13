/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_CLOCKSOURCE_WATCHDOG_STATE_RUST_H
#define _LINUX_CLOCKSOURCE_WATCHDOG_STATE_RUST_H

#include <linux/clocksource.h>
#include <linux/percpu.h>
#include <linux/smp.h>
#include <linux/timer.h>
#include <linux/types.h>
#include <linux/workqueue.h>

#ifdef CONFIG_CLOCKSOURCE_WATCHDOG

enum wd_result {
	WD_SUCCESS,
	WD_FREQ_NO_WATCHDOG,
	WD_FREQ_TIMEOUT,
	WD_FREQ_RESET,
	WD_FREQ_SKEWED,
	WD_CPU_TIMEOUT,
	WD_CPU_SKEWED,
};

struct watchdog_cpu_data {
	/* Keep first as it is 32 byte aligned */
	call_single_data_t csd;
	atomic_t remote_inprogress;
	enum wd_result result;
	u64 cpu_ts[2];
	struct clocksource *cs;
	/* Ensure that the sequence is in a separate cache line */
	atomic_t seq ____cacheline_aligned;
	/* Set by the control CPU according to NUMA distance */
	u64 timeout_ns;
};

struct watchdog_data {
	raw_spinlock_t lock;
	enum wd_result result;

	u64 wd_seq;
	u64 wd_delta;
	u64 cs_delta;
	u64 cpu_ts[2];

	unsigned int curr_cpu;
} ____cacheline_aligned_in_smp;

#ifdef CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE
void watchdog_check_skew_remote(void *unused);
void watchdog_check_skew(struct watchdog_cpu_data *wd, int index);
void clocksource_watchdog(struct timer_list *unused);
void clocksource_watchdog_work(struct work_struct *work);
void clocksource_reset_watchdog(void);
void clocksource_resume_watchdog(void);
void clocksource_enqueue_watchdog(struct clocksource *cs);
void clocksource_select_watchdog(bool fallback);
void clocksource_dequeue_watchdog(struct clocksource *cs);
int __clocksource_watchdog_kthread(void);
int clocksource_watchdog_kthread(void *data);
bool clocksource_is_watchdog(struct clocksource *cs);

struct watchdog_data *rust_helper_clocksource_wd_data(void);
struct watchdog_cpu_data *rust_helper_clocksource_wd_cpu_data(unsigned int cpu);
struct watchdog_cpu_data *rust_helper_clocksource_wd_this_cpu_data(void);

void rust_helper_clocksource_wd_lock(void);
void rust_helper_clocksource_wd_unlock(void);
unsigned long rust_helper_clocksource_wd_lock_irqsave(void);
void rust_helper_clocksource_wd_unlock_irqrestore(unsigned long flags);
void rust_helper_clocksource_wd_copy_result(struct watchdog_cpu_data *wd);
int rust_helper_clocksource_wd_seq(struct watchdog_cpu_data *wd);
void rust_helper_clocksource_wd_seq_inc(struct watchdog_cpu_data *wd);
void rust_helper_clocksource_wd_set_seq(struct watchdog_cpu_data *wd, int seq);
int rust_helper_clocksource_wd_remote_inprogress(struct watchdog_cpu_data *wd);
void rust_helper_clocksource_wd_remote_inc(struct watchdog_cpu_data *wd);
void rust_helper_clocksource_wd_remote_dec(struct watchdog_cpu_data *wd);
bool rust_helper_clocksource_wd_csd_locked(struct watchdog_cpu_data *wd);
bool rust_helper_clocksource_wd_dispatch(struct watchdog_cpu_data *wd,
					 unsigned int cpu);

void rust_helper_clocksource_wd_list_init(struct clocksource *cs);
bool rust_helper_clocksource_wd_list_empty(void);
bool rust_helper_clocksource_wd_node_empty(struct clocksource *cs);
void rust_helper_clocksource_wd_list_add(struct clocksource *cs);
void rust_helper_clocksource_wd_list_del_init(struct clocksource *cs);
struct clocksource *rust_helper_clocksource_wd_list_first(void);
struct clocksource *
rust_helper_clocksource_wd_list_next(struct clocksource *cs);

bool rust_helper_clocksource_registered(struct clocksource *cs);
void rust_helper_clocksource_change_rating(struct clocksource *cs, int rating);
struct clocksource *rust_helper_clocksource_list_first(void);
struct clocksource *rust_helper_clocksource_list_next(struct clocksource *cs);
struct clocksource *rust_helper_clocksource_current(void);
struct clocksource *rust_helper_clocksource_watchdog_current(void);
void rust_helper_clocksource_watchdog_set_current(struct clocksource *cs);
bool rust_helper_clocksource_finished_booting(void);
void rust_helper_clocksource_schedule_work(void);
int rust_helper_clocksource_start_kthread(void);
void rust_helper_clocksource_select(void);
void rust_helper_clocksource_lock(void);
void rust_helper_clocksource_unlock(void);
void rust_helper_clocksource_tick_clock_notify(void);

u64 rust_helper_clocksource_cycles_to_nsec_safe(struct clocksource *cs,
						u64 start, u64 end);
u64 rust_helper_clocksource_read_one(struct clocksource *cs);
void rust_helper_clocksource_read_triplet(struct clocksource *cs,
					  struct clocksource *watchdog,
					  u64 *watchdog_start, u64 *cs_sample,
					  u64 *watchdog_end);

int rust_helper_clocksource_wd_reset_pending(void);
void rust_helper_clocksource_wd_reset_pending_inc(void);
void rust_helper_clocksource_wd_reset_pending_dec(void);
int rust_helper_clocksource_wd_running(void);
void rust_helper_clocksource_wd_running_set(int running);
bool rust_helper_clocksource_wd_timer_pending(void);
void rust_helper_clocksource_wd_timer_setup(void);
void rust_helper_clocksource_wd_timer_set_next(void);
void rust_helper_clocksource_wd_timer_add_local(void);
void rust_helper_clocksource_wd_timer_add_boot_cpu(void);
void rust_helper_clocksource_wd_timer_delete(void);

u64 rust_helper_clocksource_wd_now(void);
void rust_helper_clocksource_wd_cpu_relax(void);
unsigned int rust_helper_clocksource_wd_current_cpu(void);
unsigned int rust_helper_clocksource_wd_next_cpu(unsigned int cpu);
unsigned int rust_helper_clocksource_wd_nr_nodes(void);
unsigned int rust_helper_clocksource_wd_cpu_node(unsigned int cpu);
unsigned int rust_helper_clocksource_wd_node_distance(unsigned int local,
						      unsigned int remote);
void rust_helper_clocksource_wd_local_skew(struct watchdog_cpu_data *wd);

void rust_helper_clocksource_wd_print_freq_timeout(struct clocksource *cs);
void rust_helper_clocksource_wd_print_freq_skew(struct clocksource *cs);
void rust_helper_clocksource_wd_print_remote_timeout(struct clocksource *cs);
void rust_helper_clocksource_wd_print_remote_skew(struct clocksource *cs);
#endif /* CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE */

#endif /* CONFIG_CLOCKSOURCE_WATCHDOG */

#ifdef CONFIG_CLOCKSOURCE_WATCHDOG_STATE_KUNIT_TEST
#define RUST_CLOCKSOURCE_WD_STAGE_COUNT 9

bool clocksource_watchdog_test_frequency(u64 readout, u64 wd_delta,
					 u64 cs_delta, u64 max_cs_idle,
					 u64 max_wd_idle,
					 unsigned int ppm_shift);
bool clocksource_watchdog_test_node_empty(struct clocksource *cs);
unsigned int clocksource_watchdog_test_frequency_result(struct clocksource *cs);
unsigned int clocksource_watchdog_test_result(enum wd_result result);
u64 clocksource_watchdog_test_remote_timeout(unsigned int nr_nodes,
					     unsigned int distance);
#ifdef CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE
void rust_clocksource_wd_test_reset(void);
unsigned int rust_clocksource_wd_test_count(unsigned int stage);
unsigned int rust_clocksource_wd_test_failure_count(void);
void rust_clocksource_wd_test_fail_next(unsigned int stage);
bool rust_clocksource_wd_test_take_failure(unsigned int stage);
void rust_clocksource_wd_test_observe_all(void);
#endif
#endif

#endif /* _LINUX_CLOCKSOURCE_WATCHDOG_STATE_RUST_H */
