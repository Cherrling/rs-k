// SPDX-License-Identifier: GPL-2.0-only

#include <linux/jiffies.h>
#include <linux/route-neighbour-state-rust.h>
#include <linux/sched.h>
#include <net/neighbour.h>
#include <net/route.h>

#define ROUTE_EVENT_INPUT RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_ROUTE_INPUT
#define ROUTE_EVENT_KEY_WORD RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_KEY_WORD
#define ROUTE_EVENT_CONFIRM_READ \
	RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_CONFIRM_READ
#define ROUTE_EVENT_CONFIRM_WRITE \
	RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_CONFIRM_WRITE
#define ROUTE_EVENT_REF_INC RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_REF_INC
#define ROUTE_EVENT_REF_DEC RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_REF_DEC
#define ROUTE_EVENT_DESTROY RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_DESTROY
#define ROUTE_EVENT_USED_READ RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_USED_READ
#define ROUTE_EVENT_USED_WRITE RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_USED_WRITE
#define ROUTE_EVENT_STATE_READ RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_STATE_READ
#define ROUTE_EVENT_EVENT_CORE RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_EVENT_CORE

#ifdef CONFIG_ROUTE_NEIGHBOUR_STATE_KUNIT_TEST
static struct task_struct *rust_route_neighbour_state_test_owner;
static unsigned int rust_route_neighbour_state_test_failures;
static unsigned int rust_route_neighbour_state_test_failure_count_value;
static unsigned int rust_route_neighbour_state_test_events[16];
static unsigned int rust_route_neighbour_state_test_event_count_value;

static bool rust_route_neighbour_state_test_active(void)
{
	return READ_ONCE(rust_route_neighbour_state_test_owner) == current;
}

void rust_route_neighbour_state_test_record_event(unsigned int event)
{
	unsigned int index;

	if (!rust_route_neighbour_state_test_active())
		return;

	index = READ_ONCE(rust_route_neighbour_state_test_event_count_value);
	if (index < ARRAY_SIZE(rust_route_neighbour_state_test_events))
		WRITE_ONCE(rust_route_neighbour_state_test_events[index],
			   event);
	WRITE_ONCE(rust_route_neighbour_state_test_event_count_value,
		   index + 1);
}

#define ROUTE_EVENT(event) rust_route_neighbour_state_test_record_event(event)
#else
#define ROUTE_EVENT(event) ((void)(event))
#endif

__rust_helper bool
rust_helper_route_neighbour_state_is_input(const struct rtable *rt)
{
	ROUTE_EVENT(ROUTE_EVENT_INPUT);
	return rt->rt_is_input != 0;
}

__rust_helper u32 rust_helper_route_neigh_key_word(const struct neighbour *n,
						   unsigned int index)
{
	ROUTE_EVENT(ROUTE_EVENT_KEY_WORD);
	return ((const u32 *)n->primary_key)[index];
}

__rust_helper unsigned long rust_helper_route_neighbour_state_jiffies(void)
{
	return jiffies;
}

__rust_helper unsigned long
rust_helper_route_neighbour_state_confirmed_read(const struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_CONFIRM_READ);
	return READ_ONCE(n->confirmed);
}

__rust_helper void
rust_helper_route_neighbour_state_confirmed_write(struct neighbour *n,
						  unsigned long value)
{
	ROUTE_EVENT(ROUTE_EVENT_CONFIRM_WRITE);
	WRITE_ONCE(n->confirmed, value);
}

__rust_helper void
rust_helper_route_neighbour_state_ref_inc(struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_REF_INC);
	refcount_inc(&n->refcnt);
}

__rust_helper bool
rust_helper_route_neighbour_state_ref_dec_and_test(struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_REF_DEC);
	return refcount_dec_and_test(&n->refcnt);
}

__rust_helper void
rust_helper_route_neighbour_state_destroy(struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_DESTROY);
	neigh_destroy(n);
}

__rust_helper unsigned long
rust_helper_route_neighbour_state_used_read(const struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_USED_READ);
	return READ_ONCE(n->used);
}

__rust_helper void
rust_helper_route_neighbour_state_used_write(struct neighbour *n,
					     unsigned long value)
{
	ROUTE_EVENT(ROUTE_EVENT_USED_WRITE);
	WRITE_ONCE(n->used, value);
}

__rust_helper u8
rust_helper_route_neighbour_state_read(const struct neighbour *n)
{
	ROUTE_EVENT(ROUTE_EVENT_STATE_READ);
	return READ_ONCE(n->nud_state);
}

__rust_helper int
rust_helper_route_neighbour_state_event_core(struct neighbour *n,
					     struct sk_buff *skb)
{
	ROUTE_EVENT(ROUTE_EVENT_EVENT_CORE);
	return __neigh_event_send(n, skb, true);
}

#ifdef CONFIG_ROUTE_NEIGHBOUR_STATE_KUNIT_TEST
bool rust_helper_route_neighbour_state_test_failure(unsigned int stage)
{
	if (READ_ONCE(rust_route_neighbour_state_test_owner) != current ||
	    READ_ONCE(rust_route_neighbour_state_test_failures) != stage)
		return false;

	WRITE_ONCE(rust_route_neighbour_state_test_failures, 0);
	rust_route_neighbour_state_test_failure_count_value++;
	return true;
}

void rust_route_neighbour_state_test_fail_next(unsigned int stage)
{
	WRITE_ONCE(rust_route_neighbour_state_test_failures, stage);
	WRITE_ONCE(rust_route_neighbour_state_test_owner, current);
}

void rust_route_neighbour_state_test_reset(void)
{
	WRITE_ONCE(rust_route_neighbour_state_test_failures, 0);
	rust_route_neighbour_state_test_failure_count_value = 0;
	rust_route_neighbour_state_test_event_count_value = 0;
	WRITE_ONCE(rust_route_neighbour_state_test_owner, current);
}

unsigned int rust_route_neighbour_state_test_failure_count(void)
{
	return READ_ONCE(rust_route_neighbour_state_test_failure_count_value);
}

unsigned int rust_route_neighbour_state_test_event_count(void)
{
	return READ_ONCE(rust_route_neighbour_state_test_event_count_value);
}

unsigned int rust_route_neighbour_state_test_event(unsigned int index)
{
	if (index >= ARRAY_SIZE(rust_route_neighbour_state_test_events))
		return 0;

	return READ_ONCE(rust_route_neighbour_state_test_events[index]);
}
#endif
