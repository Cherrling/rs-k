// SPDX-License-Identifier: GPL-2.0+
/*
 * Based on clocksource code. See commit 74d23cc704d1
 */
#include <linux/export.h>
#include <linux/timecounter.h>
#include <linux/timecounter-state-rust.h>

#ifndef CONFIG_RUST_TIMECOUNTER_STATE
void timecounter_init(struct timecounter *tc,
		      struct cyclecounter *cc,
		      u64 start_tstamp)
{
	tc->cc = cc;
	tc->cycle_last = cc->read(cc);
	tc->nsec = start_tstamp;
	tc->mask = (1ULL << cc->shift) - 1;
	tc->frac = 0;
}

/**
 * timecounter_read_delta - get nanoseconds since last call of this function
 * @tc:         Pointer to time counter
 *
 * When the underlying cycle counter runs over, this will be handled
 * correctly as long as it does not run over more than once between
 * calls.
 *
 * The first call to this function for a new time counter initializes
 * the time tracking and returns an undefined result.
 */
static noinline u64 timecounter_read_delta(struct timecounter *tc)
{
	u64 cycle_now, cycle_delta;
	u64 ns_offset;

	/* read cycle counter: */
	cycle_now = tc->cc->read(tc->cc);

	/* calculate the delta since the last timecounter_read_delta(): */
	cycle_delta = (cycle_now - tc->cycle_last) & tc->cc->mask;

	/* convert to nanoseconds: */
	ns_offset = cyclecounter_cyc2ns(tc->cc, cycle_delta,
					tc->mask, &tc->frac);

	/* update time stamp of timecounter_read_delta() call: */
	tc->cycle_last = cycle_now;

	return ns_offset;
}

u64 timecounter_read(struct timecounter *tc)
{
	u64 nsec;

	/* increment time by nanoseconds since last call */
	nsec = timecounter_read_delta(tc);
	nsec += tc->nsec;
	tc->nsec = nsec;

	return nsec;
}
#endif /* !CONFIG_RUST_TIMECOUNTER_STATE */

/* Export metadata remains in C so both entries keep their GPL-only class. */
EXPORT_SYMBOL_GPL(timecounter_init);
EXPORT_SYMBOL_GPL(timecounter_read);

#ifdef CONFIG_RUST_TIMECOUNTER_STATE

u64 rust_helper_timecounter_state_cycle_mask(struct cyclecounter *cc)
{
	return cc->mask;
}

u32 rust_helper_timecounter_state_cycle_mult(struct cyclecounter *cc)
{
	return cc->mult;
}

u32 rust_helper_timecounter_state_cycle_shift(struct cyclecounter *cc)
{
	return cc->shift;
}

u64 rust_helper_timecounter_state_cycle_read(struct cyclecounter *cc)
{
	return cc->read(cc);
}

struct cyclecounter *
rust_helper_timecounter_state_time_cc(struct timecounter *tc)
{
	return tc->cc;
}

void rust_helper_timecounter_state_time_set_cc(struct timecounter *tc,
					       struct cyclecounter *cc)
{
	tc->cc = cc;
}

u64 rust_helper_timecounter_state_time_cycle_last(struct timecounter *tc)
{
	return tc->cycle_last;
}

void rust_helper_timecounter_state_time_set_cycle_last(struct timecounter *tc,
						       u64 cycle_last)
{
	tc->cycle_last = cycle_last;
}

u64 rust_helper_timecounter_state_time_nsec(struct timecounter *tc)
{
	return tc->nsec;
}

void rust_helper_timecounter_state_time_set_nsec(struct timecounter *tc,
						 u64 nsec)
{
	tc->nsec = nsec;
}

u64 rust_helper_timecounter_state_time_mask(struct timecounter *tc)
{
	return tc->mask;
}

void rust_helper_timecounter_state_time_set_mask(struct timecounter *tc,
						 u64 mask)
{
	tc->mask = mask;
}

u64 rust_helper_timecounter_state_time_frac(struct timecounter *tc)
{
	return tc->frac;
}

void rust_helper_timecounter_state_time_set_frac(struct timecounter *tc,
						 u64 frac)
{
	tc->frac = frac;
}

#endif /* CONFIG_RUST_TIMECOUNTER_STATE */

#ifdef CONFIG_TIMECOUNTER_STATE_KUNIT_TEST

u64 timecounter_state_test_read_delta(struct timecounter *tc)
{
	return timecounter_read_delta(tc);
}

#endif /* CONFIG_TIMECOUNTER_STATE_KUNIT_TEST */
