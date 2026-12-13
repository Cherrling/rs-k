/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TIMEKEEPING_READ_STATE_RUST_H
#define _LINUX_TIMEKEEPING_READ_STATE_RUST_H

#include <linux/time.h>
#include <linux/timekeeper_internal.h>
#include <linux/timekeeping.h>
#include <linux/types.h>

struct tk_read_base;

#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
struct timekeeper *rust_helper_tk_timekeeper(void);
struct tk_read_base *rust_helper_tk_read_base(bool raw);
ktime_t rust_helper_tk_offset(enum tk_offsets offs);

unsigned int rust_helper_tk_fast_seq_begin(bool raw_clock, bool raw_seq);
bool rust_helper_tk_fast_seq_retry(bool raw_clock, bool raw_seq,
				   unsigned int seq);
struct tk_read_base *rust_helper_tk_fast_base(bool raw_clock, unsigned int seq);
unsigned int rust_helper_tk_seq_begin(void);
bool rust_helper_tk_seq_retry(unsigned int seq);

u64 rust_helper_timekeeping_get_ns(const struct tk_read_base *tkr);
struct timespec64 rust_helper_tk_xtime_coarse(void);
void rust_helper_timekeeping_warn(bool warn);
bool rust_helper_timekeeping_suspended(void);
u64 noinstr rust_helper_tk_real_seconds(void);

ktime_t rust_helper_tk_mg_floor_read(void);
bool rust_helper_tk_mg_floor_try_update(ktime_t *old, ktime_t new);
void rust_helper_timekeeping_inc_mg_floor_swaps(void);

ktime_t rust_helper_tk_timespec_to_ktime(struct timespec64 ts);
struct timespec64 rust_helper_tk_ktime_to_timespec(ktime_t kt);
void rust_helper_tk_set_normalized_timespec(struct timespec64 *ts, time64_t sec,
					    s64 nsec);
#endif

#ifdef CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST
#define RUST_TIMEKEEPING_READ_STAGE_FAST 0
#define RUST_TIMEKEEPING_READ_STAGE_REALTIME 1
#define RUST_TIMEKEEPING_READ_STAGE_MONOTONIC 2
#define RUST_TIMEKEEPING_READ_STAGE_OFFSET 3
#define RUST_TIMEKEEPING_READ_STAGE_RAW 4
#define RUST_TIMEKEEPING_READ_STAGE_SECONDS 5
#define RUST_TIMEKEEPING_READ_STAGE_COARSE 6
#define RUST_TIMEKEEPING_READ_STAGE_MULTIGRAIN 7
#define RUST_TIMEKEEPING_READ_STAGE_UPDATE 8
#define RUST_TIMEKEEPING_READ_STAGE_COUNT 9

ktime_t ktime_get_update_offsets_now(u32 *cwsseq, ktime_t *offs_real,
				     ktime_t *offs_boot, ktime_t *offs_tai);
u64 timekeeping_read_test_offset_time(u64 base, ktime_t offset);
ktime_t timekeeping_read_test_leap_offset(ktime_t base, ktime_t next_leap,
					  ktime_t offs_real);
ktime_t timekeeping_read_test_multigrain_pick(ktime_t floor, ktime_t offset,
					      struct timespec64 coarse);

#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
void rust_timekeeping_read_test_reset(void);
unsigned int rust_timekeeping_read_test_count(unsigned int stage);
unsigned int rust_timekeeping_read_test_failure_count(void);
void rust_timekeeping_read_test_fail_next(unsigned int stage);
void rust_timekeeping_read_test_observe_all(void);
#endif
#endif

#endif /* _LINUX_TIMEKEEPING_READ_STATE_RUST_H */
