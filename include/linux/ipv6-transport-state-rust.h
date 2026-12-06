/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust IPv6 transport dispatcher state.
 */

#ifndef _LINUX_IPV6_TRANSPORT_STATE_RUST_H
#define _LINUX_IPV6_TRANSPORT_STATE_RUST_H

#include <net/protocol.h>

#ifdef CONFIG_RUST_IPV6_TRANSPORT_STATE

#define RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_PROTOCOL 1
#define RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_OFFLOAD 2

const struct inet6_protocol *
rust_inet6_protocol_cmpxchg(unsigned char protocol,
			    const struct inet6_protocol *old,
			    const struct inet6_protocol *new);
const struct net_offload *
rust_inet6_offload_cmpxchg(unsigned char protocol,
			   const struct net_offload *old,
			   const struct net_offload *new);
void rust_inet6_transport_synchronize_net(void);

#ifdef CONFIG_KUNIT
void rust_ipv6_transport_state_test_reset(void);
void rust_ipv6_transport_state_test_fail_next(unsigned int stage);
unsigned int rust_ipv6_transport_state_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_IPV6_TRANSPORT_STATE */

#endif /* _LINUX_IPV6_TRANSPORT_STATE_RUST_H */
