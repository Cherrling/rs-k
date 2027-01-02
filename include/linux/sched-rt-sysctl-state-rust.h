/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_RT_SYSCTL_STATE_RUST_H
#define _LINUX_SCHED_RT_SYSCTL_STATE_RUST_H

#include <linux/types.h>
#include <linux/sysctl.h>

/*
 * Test-only direct callback bridge. The selected production callback is
 * resolved through the actual sched_rt_sysctls[] entry.
 */
#ifdef CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST

#define SCHED_RT_SYSCTL_TEST_CALL_RT_PERIOD 0
#define SCHED_RT_SYSCTL_TEST_CALL_RT_RUNTIME 1
#define SCHED_RT_SYSCTL_TEST_CALL_RR 2

struct sched_rt_sysctl_test_state {
	int rt_period;
	int rt_runtime;
	int rr_sysctl_ms;
	int rr_timeslice;
#ifdef CONFIG_RT_GROUP_SCHED
	bool rt_group_enabled;
	long rt_group_runtime_us;
#endif
};

int sched_rt_sysctl_state_test_call(int call, int write, void *buffer,
				    size_t *lenp, loff_t *ppos);
const struct ctl_table *sched_rt_sysctl_state_test_table(int call);
void sched_rt_sysctl_state_test_snapshot(
	struct sched_rt_sysctl_test_state *state);
void sched_rt_sysctl_state_test_restore(
	const struct sched_rt_sysctl_test_state *state);

#ifdef CONFIG_RT_GROUP_SCHED
struct task_group;
int sched_group_set_rt_runtime(struct task_group *tg, long rt_runtime_us);
long sched_group_rt_runtime(struct task_group *tg);
#endif

#endif /* CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST */

#ifdef CONFIG_RUST_SCHED_RT_SYSCTL_STATE

/*
 * Stage and failure identifiers are part of the production Rust source's
 * closed transition vocabulary. Only the corresponding state and controls
 * are test-only.
 */
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_ENTRY 0
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_LOCK 1
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_DOMAINS_LOCK 2
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_SNAPSHOT 3
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_PARSE 4
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_RT 5
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_DL 6
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_COMMIT 7
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK 8
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK_DOMAINS 9
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK 10
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_REBUILD 11
#define RUST_SCHED_RT_SYSCTL_STAGE_RT_COMPLETE 12
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_ENTRY 13
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_LOCK 14
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_PARSE 15
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_BRANCH 16
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_CONVERT 17
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_ROLLBACK 18
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_COMMIT 19
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_UNLOCK 20
#define RUST_SCHED_RT_SYSCTL_STAGE_RR_COMPLETE 21
#define RUST_SCHED_RT_SYSCTL_STAGE_COUNT 22

#define RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION 0
#define RUST_SCHED_RT_SYSCTL_FAIL_RT_PARSE 1
#define RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_RT 2
#define RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_DL 3
#define RUST_SCHED_RT_SYSCTL_FAIL_RR_BRANCH 4
#define RUST_SCHED_RT_SYSCTL_FAIL_RR_COMMIT 5

int sched_rt_handler(const struct ctl_table *table, int write, void *buffer,
		     size_t *lenp, loff_t *ppos);
int sched_rr_handler(const struct ctl_table *table, int write, void *buffer,
		     size_t *lenp, loff_t *ppos);

/*
 * Frozen deadline-bandwidth and scheduler-domain consumers called directly
 * by Rust. They are not helpers and are not package production entries.
 */
int sched_dl_global_validate(void);
void sched_dl_do_global(void);

void rust_helper_sched_rt_sysctl_rt_lock(void);
void rust_helper_sched_rt_sysctl_rt_unlock(void);
int rust_helper_sched_rt_sysctl_get_rt_period(void);
void rust_helper_sched_rt_sysctl_set_rt_period(int value);
int rust_helper_sched_rt_sysctl_get_rt_runtime(void);
void rust_helper_sched_rt_sysctl_set_rt_runtime(int value);
int rust_helper_sched_rt_sysctl_proc_dointvec_minmax(
	const struct ctl_table *table, int write, void *buffer, size_t *lenp,
	loff_t *ppos);
int rust_helper_sched_rt_sysctl_validate_rt(void);
void rust_helper_sched_rt_sysctl_rebuild_domains(void);

void rust_helper_sched_rt_sysctl_rr_lock(void);
void rust_helper_sched_rt_sysctl_rr_unlock(void);
int rust_helper_sched_rt_sysctl_get_rr_sysctl(void);
void rust_helper_sched_rt_sysctl_set_rr_sysctl(int value);
void rust_helper_sched_rt_sysctl_set_rr_timeslice(int value);
int rust_helper_sched_rt_sysctl_proc_dointvec(const struct ctl_table *table,
					      int write, void *buffer,
					      size_t *lenp, loff_t *ppos);
int rust_helper_sched_rt_sysctl_rr_msecs_to_jiffies(int msecs);
int rust_helper_sched_rt_sysctl_rr_default_jiffies(void);
int rust_helper_sched_rt_sysctl_rr_default_msecs(void);

#ifdef CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST

void rust_sched_rt_sysctl_test_reset(const struct ctl_table *table);
u32 rust_sched_rt_sysctl_test_count(u32 stage);
u32 rust_sched_rt_sysctl_test_failure_count(void);
void rust_sched_rt_sysctl_test_fail_next(u32 failure);
u32 rust_sched_rt_sysctl_test_last_stage(void);
bool rust_sched_rt_sysctl_test_should_fail(u32 failure);
u32 rust_sched_rt_sysctl_test_last_failure(void);

#endif /* CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SCHED_RT_SYSCTL_STATE */

#endif /* _LINUX_SCHED_RT_SYSCTL_STATE_RUST_H */
