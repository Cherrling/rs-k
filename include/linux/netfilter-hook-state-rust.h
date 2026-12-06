/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust netfilter hook registration state.
 */

#ifndef _LINUX_NETFILTER_HOOK_STATE_RUST_H
#define _LINUX_NETFILTER_HOOK_STATE_RUST_H

struct net;
struct nf_hook_ops;

#ifdef CONFIG_RUST_NETFILTER_HOOK_STATE

#define RUST_NETFILTER_HOOK_STATE_TEST_FAIL_INET_V6 1
#define RUST_NETFILTER_HOOK_STATE_TEST_FAIL_BATCH 2

int rust_nf_register_net_hook_single(struct net *net, int pf,
				     const struct nf_hook_ops *reg);
void rust_nf_unregister_net_hook_single(struct net *net, int pf,
					const struct nf_hook_ops *reg);

#ifdef CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST
void rust_netfilter_hook_state_test_reset(void);
void rust_netfilter_hook_state_test_fail_next(unsigned int stage);
unsigned int rust_netfilter_hook_state_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_NETFILTER_HOOK_STATE */

#endif /* _LINUX_NETFILTER_HOOK_STATE_RUST_H */
