/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helper ABI for native Rust route and neighbour state.
 */

#ifndef _LINUX_ROUTE_NEIGHBOUR_STATE_RUST_H
#define _LINUX_ROUTE_NEIGHBOUR_STATE_RUST_H

#include <linux/types.h>

struct neighbour;
struct rtable;
struct sk_buff;

#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_INPUT 1
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_OUTPUT 2
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_KEY32 3
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_KEY128 4
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_CONFIRM 5
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_RELEASE 6
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_CLONE 7
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_EVENT_SEND 8

#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_ROUTE_INPUT 1
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_KEY_WORD 2
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_CONFIRM_READ 3
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_CONFIRM_WRITE 4
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_REF_INC 5
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_REF_DEC 6
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_DESTROY 7
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_USED_READ 8
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_USED_WRITE 9
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_STATE_READ 10
#define RUST_ROUTE_NEIGHBOUR_STATE_TEST_EVENT_EVENT_CORE 11

#ifdef CONFIG_RUST_ROUTE_NEIGHBOUR_STATE

#ifndef MODULE

bool rt_is_input_route(const struct rtable *rt);
bool rt_is_output_route(const struct rtable *rt);
bool neigh_key_eq32(const struct neighbour *n, const void *pkey);
bool neigh_key_eq128(const struct neighbour *n, const void *pkey);
void neigh_confirm(struct neighbour *n);
void neigh_release(struct neighbour *neigh);
struct neighbour *neigh_clone(struct neighbour *neigh);
int neigh_event_send(struct neighbour *neigh, struct sk_buff *skb);

#endif /* !MODULE */

bool rust_helper_route_neighbour_state_is_input(const struct rtable *rt);
u32 rust_helper_route_neigh_key_word(const struct neighbour *n,
				     unsigned int index);
unsigned long rust_helper_route_neighbour_state_jiffies(void);
unsigned long
rust_helper_route_neighbour_state_confirmed_read(const struct neighbour *n);
void rust_helper_route_neighbour_state_confirmed_write(struct neighbour *n,
						       unsigned long value);
void rust_helper_route_neighbour_state_ref_inc(struct neighbour *n);
bool rust_helper_route_neighbour_state_ref_dec_and_test(struct neighbour *n);
void rust_helper_route_neighbour_state_destroy(struct neighbour *n);
unsigned long
rust_helper_route_neighbour_state_used_read(const struct neighbour *n);
void rust_helper_route_neighbour_state_used_write(struct neighbour *n,
						  unsigned long value);
u8 rust_helper_route_neighbour_state_read(const struct neighbour *n);
int rust_helper_route_neighbour_state_event_core(struct neighbour *n,
						 struct sk_buff *skb);

#ifdef CONFIG_ROUTE_NEIGHBOUR_STATE_KUNIT_TEST

bool rust_helper_route_neighbour_state_test_failure(unsigned int stage);
void rust_route_neighbour_state_test_fail_next(unsigned int stage);
void rust_route_neighbour_state_test_reset(void);
unsigned int rust_route_neighbour_state_test_failure_count(void);
unsigned int rust_route_neighbour_state_test_event_count(void);
unsigned int rust_route_neighbour_state_test_event(unsigned int index);

#endif

#endif /* CONFIG_RUST_ROUTE_NEIGHBOUR_STATE */

#endif /* _LINUX_ROUTE_NEIGHBOUR_STATE_RUST_H */
