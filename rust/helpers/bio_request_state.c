// SPDX-License-Identifier: GPL-2.0-only

#include <linux/atomic.h>
#include <linux/bio.h>
#include <linux/bio-request-state-rust.h>
#include <linux/sched.h>

#ifdef CONFIG_BIO_REQUEST_STATE_KUNIT_TEST
static struct task_struct *rust_bio_request_state_test_owner;
static unsigned int rust_bio_request_state_test_failures;
static unsigned int rust_bio_request_state_test_failure_count_value;
static unsigned int rust_bio_request_state_test_events[8];
static unsigned int rust_bio_request_state_test_event_count_value;

void rust_helper_bio_event(unsigned int event)
{
	unsigned int index;

	if (READ_ONCE(rust_bio_request_state_test_owner) != current)
		return;

	index = READ_ONCE(rust_bio_request_state_test_event_count_value);
	if (index < ARRAY_SIZE(rust_bio_request_state_test_events))
		WRITE_ONCE(rust_bio_request_state_test_events[index], event);
	WRITE_ONCE(rust_bio_request_state_test_event_count_value, index + 1);
}
#else
void rust_helper_bio_event(unsigned int event)
{
	(void)event;
}
#endif

__rust_helper void rust_helper_bio_request_state_smp_mb_before_atomic(void)
{
	rust_helper_bio_event(RUST_BIO_REQUEST_STATE_TEST_EVENT_BARRIER);
	/*
	 * Make BIO_REFFED visible before the reference count can reach zero
	 * and take the counter-only release path in bio_put().
	 */
	smp_mb__before_atomic();
}

__rust_helper void rust_helper_bio_request_state_count_inc(struct bio *bio)
{
	rust_helper_bio_event(RUST_BIO_REQUEST_STATE_TEST_EVENT_COUNT_INC);
	atomic_inc(&bio->__bi_cnt);
}

#ifdef CONFIG_BIO_REQUEST_STATE_KUNIT_TEST
bool rust_helper_bio_request_state_test_failure(unsigned int stage)
{
	if (READ_ONCE(rust_bio_request_state_test_owner) != current ||
	    READ_ONCE(rust_bio_request_state_test_failures) != stage)
		return false;

	WRITE_ONCE(rust_bio_request_state_test_failures, 0);
	rust_bio_request_state_test_failure_count_value++;
	return true;
}

void rust_bio_request_state_test_fail_next(unsigned int stage)
{
	WRITE_ONCE(rust_bio_request_state_test_failures, stage);
	WRITE_ONCE(rust_bio_request_state_test_owner, current);
}

void rust_bio_request_state_test_reset(void)
{
	WRITE_ONCE(rust_bio_request_state_test_failures, 0);
	rust_bio_request_state_test_failure_count_value = 0;
	rust_bio_request_state_test_event_count_value = 0;
	WRITE_ONCE(rust_bio_request_state_test_owner, current);
}

unsigned int rust_bio_request_state_test_failure_count(void)
{
	return READ_ONCE(rust_bio_request_state_test_failure_count_value);
}

unsigned int rust_bio_request_state_test_event_count(void)
{
	return READ_ONCE(rust_bio_request_state_test_event_count_value);
}

unsigned int rust_bio_request_state_test_event(unsigned int index)
{
	if (index >= ARRAY_SIZE(rust_bio_request_state_test_events))
		return 0;

	return READ_ONCE(rust_bio_request_state_test_events[index]);
}
#endif
