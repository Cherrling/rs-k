/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_LOAD_BALANCE_RUST_H
#define _LINUX_SCHED_LOAD_BALANCE_RUST_H

#include <linux/types.h>

struct rq;
struct rq_flags;
struct sched_domain;

#ifdef CONFIG_RUST_SCHED_LOAD_BALANCE

#define RUST_SCHED_BALANCE_DOMAIN_STOP 0x01
#define RUST_SCHED_BALANCE_DOMAIN_DECAY 0x02
#define RUST_SCHED_BALANCE_DOMAIN_ADVANCE 0x04
#define RUST_SCHED_BALANCE_DOMAIN_RUN 0x08

#define RUST_SCHED_BALANCE_NEWIDLE_RETURN 0x01
#define RUST_SCHED_BALANCE_NEWIDLE_CHECK_DOMAIN 0x02

struct rust_balance_state {
	int cpu;
	unsigned int cfs_h_nr_queued;
	unsigned long next_balance;
	u64 avg_idle;
	u64 max_idle_balance_cost;
	bool ttwu_pending;
};

void sched_balance_domains(struct rq *rq, int idle);
int sched_balance_newidle(struct rq *rq, struct rq_flags *rf);

void rust_helper_balance_state(struct rq *rq, struct rust_balance_state *st);
void rust_helper_sched_balance_set_idle_stamp(struct rq *rq);
void rust_helper_sched_balance_clear_idle_stamp(struct rq *rq);
void rust_helper_sched_balance_set_max_idle_cost(struct rq *rq, u64 cost);
void rust_helper_sched_balance_advance_next_balance(struct rq *rq,
						    unsigned long next_balance);
u64 rust_helper_sched_balance_migration_cost(void);

void rust_helper_sched_balance_rcu_read_lock(void);
void rust_helper_sched_balance_rcu_read_unlock(void);

unsigned long rust_helper_sched_balance_jiffies(void);
unsigned long rust_helper_sched_balance_jiffies_after(unsigned int seconds);
bool rust_helper_sched_balance_time_after_eq(unsigned long a, unsigned long b);
bool rust_helper_sched_balance_time_after(unsigned long a, unsigned long b);

struct sched_domain *rust_helper_sched_balance_first_domain(struct rq *rq);
struct sched_domain *
rust_helper_sched_balance_next_domain(struct sched_domain *sd);
bool rust_helper_sched_balance_update_newidle_cost_zero(struct sched_domain *sd);
u64 rust_helper_sched_balance_max_newidle_cost(struct sched_domain *sd);
unsigned long rust_helper_sched_balance_interval(struct sched_domain *sd,
						 bool busy);
int rust_helper_sched_balance_rq(int this_cpu, struct rq *this_rq,
				 struct sched_domain *sd, int idle,
				 int *continue_balancing);
bool rust_helper_sched_balance_idle_cpu(int cpu);
bool rust_helper_sched_balance_sched_idle_rq(struct rq *rq);

void rust_helper_sched_balance_update_misfit(struct rq *rq);
bool rust_helper_sched_balance_cpu_active(int cpu);
bool rust_helper_sched_balance_is_idle(int idle);
int rust_helper_sched_balance_newly_idle(void);
void rust_helper_sched_balance_unpin(struct rq *rq, struct rq_flags *rf);
void rust_helper_sched_balance_repin(struct rq *rq, struct rq_flags *rf);
bool rust_helper_sched_balance_rd_overloaded(struct rq *rq);
u64 rust_helper_sched_balance_avg_idle(struct rq *rq);
unsigned long
rust_helper_sched_balance_domain_last_balance(struct sched_domain *sd);
void rust_helper_sched_balance_record_domain_balance(struct sched_domain *sd);
u64 rust_helper_sched_balance_clock_cpu(int cpu);
void rust_helper_sched_balance_update_blocked_averages(struct rq *rq);
void rust_helper_sched_balance_modified_begin(struct rq *rq);
void rust_helper_sched_balance_raw_unlock(struct rq *rq);
void rust_helper_sched_balance_raw_lock(struct rq *rq);
bool rust_helper_sched_balance_domain_newidle(struct sched_domain *sd);
bool rust_helper_sched_balance_newidle_random_enabled(void);
u32 rust_helper_sched_balance_newidle_ratio(struct sched_domain *sd);
u32 rust_helper_sched_balance_rng(void);
void rust_helper_sched_balance_update_newidle_stats(struct sched_domain *sd,
						    u32 success);
bool rust_helper_sched_balance_update_newidle_cost(struct sched_domain *sd,
						   u64 cost, u32 success);
bool rust_helper_sched_balance_modified_above(struct rq *rq);
void rust_helper_sched_balance_nohz_newidle(struct rq *rq);

#ifdef CONFIG_KUNIT
unsigned int rust_sched_balance_domain_select(bool continuing, bool need_decay,
					      bool due);
unsigned int rust_sched_balance_newidle_entry_select(bool ttwu_pending,
						     bool cpu_active);
unsigned int rust_sched_balance_newidle_throttle_select(bool overloaded,
							bool avg_idle_low);
int rust_sched_balance_newidle_result_select(bool cfs_queued,
					     bool modified_above,
					     int pulled_task);
unsigned int rust_sched_balance_newidle_random_select(bool enabled, u32 ratio,
						      u32 roll);
u32 rust_sched_balance_newidle_random_weight(bool enabled, u32 ratio, u32 roll);
#endif

#endif /* CONFIG_RUST_SCHED_LOAD_BALANCE */

#endif /* _LINUX_SCHED_LOAD_BALANCE_RUST_H */
