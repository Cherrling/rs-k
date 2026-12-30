/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TIMECOUNTER_STATE_RUST_H
#define _LINUX_TIMECOUNTER_STATE_RUST_H

#include <linux/timecounter.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_TIMECOUNTER_STATE

u64 timecounter_read_delta(struct timecounter *tc);

u64 rust_helper_timecounter_state_cycle_mask(struct cyclecounter *cc);
u32 rust_helper_timecounter_state_cycle_mult(struct cyclecounter *cc);
u32 rust_helper_timecounter_state_cycle_shift(struct cyclecounter *cc);
u64 rust_helper_timecounter_state_cycle_read(struct cyclecounter *cc);

struct cyclecounter *
rust_helper_timecounter_state_time_cc(struct timecounter *tc);
void rust_helper_timecounter_state_time_set_cc(struct timecounter *tc,
					       struct cyclecounter *cc);
u64 rust_helper_timecounter_state_time_cycle_last(struct timecounter *tc);
void rust_helper_timecounter_state_time_set_cycle_last(struct timecounter *tc,
						       u64 cycle_last);
u64 rust_helper_timecounter_state_time_nsec(struct timecounter *tc);
void rust_helper_timecounter_state_time_set_nsec(struct timecounter *tc,
						 u64 nsec);
u64 rust_helper_timecounter_state_time_mask(struct timecounter *tc);
void rust_helper_timecounter_state_time_set_mask(struct timecounter *tc,
						 u64 mask);
u64 rust_helper_timecounter_state_time_frac(struct timecounter *tc);
void rust_helper_timecounter_state_time_set_frac(struct timecounter *tc,
						 u64 frac);

#endif /* CONFIG_RUST_TIMECOUNTER_STATE */

#ifdef CONFIG_TIMECOUNTER_STATE_KUNIT_TEST

u64 timecounter_state_test_read_delta(struct timecounter *tc);

#define TIMECOUNTER_STATE_TEST_ENTRY_INIT 0
#define TIMECOUNTER_STATE_TEST_ENTRY_READ_DELTA 1
#define TIMECOUNTER_STATE_TEST_ENTRY_READ 2
#define TIMECOUNTER_STATE_TEST_ENTRY_COUNT 3

#define TIMECOUNTER_STATE_TEST_STAGE_ENTRY 0
#define TIMECOUNTER_STATE_TEST_STAGE_CALLBACK 1
#define TIMECOUNTER_STATE_TEST_STAGE_PROGRESS 2
#define TIMECOUNTER_STATE_TEST_STAGE_ROLLBACK 3
#define TIMECOUNTER_STATE_TEST_STAGE_COMPLETE 4
#define TIMECOUNTER_STATE_TEST_STAGE_FAILURE 5
#define TIMECOUNTER_STATE_TEST_STAGE_COUNT 6

#define TIMECOUNTER_STATE_TEST_FAILURE_INIT_AFTER_CALLBACK 0
#define TIMECOUNTER_STATE_TEST_FAILURE_READ_DELTA 1
#define TIMECOUNTER_STATE_TEST_FAILURE_READ 2

#endif /* CONFIG_TIMECOUNTER_STATE_KUNIT_TEST */

#if defined(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST) && \
	defined(CONFIG_RUST_TIMECOUNTER_STATE)

void rust_timecounter_state_test_reset(void);
void rust_timecounter_state_test_fail_next(unsigned int failure);
unsigned int rust_timecounter_state_test_failure_count(void);
unsigned int rust_timecounter_state_test_count(unsigned int entry,
					       unsigned int stage);

#endif /* KUnit tests and native timecounter state */

#endif /* _LINUX_TIMECOUNTER_STATE_RUST_H */
