/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_XDP_ACTION_STATE_RUST_H
#define _LINUX_XDP_ACTION_STATE_RUST_H

#include <linux/types.h>

struct bpf_net_context;
struct bpf_prog;
struct net_device;
struct netdev_queue;
struct sk_buff;
struct xdp_buff;

#ifdef CONFIG_RUST_XDP_ACTION_STATE

struct bpf_net_context *
rust_helper_xdp_action_net_ctx_set(struct bpf_net_context *bpf_net_ctx);
void rust_helper_xdp_action_net_ctx_clear(struct bpf_net_context *bpf_net_ctx);
u32 rust_helper_xdp_action_receive(struct sk_buff **pskb, struct xdp_buff *xdp,
				   const struct bpf_prog *xdp_prog);
int rust_helper_xdp_action_generic_redirect(struct net_device *dev,
					    struct sk_buff *skb,
					    struct xdp_buff *xdp,
					    const struct bpf_prog *xdp_prog);
struct net_device *rust_helper_xdp_action_skb_dev(const struct sk_buff *skb);
void rust_helper_xdp_action_warn(const struct net_device *dev,
				 const struct bpf_prog *xdp_prog, u32 act);
void rust_helper_xdp_action_trace_exception(const struct net_device *dev,
					    const struct bpf_prog *xdp_prog,
					    u32 act);
void rust_helper_xdp_action_drop(struct sk_buff *skb, unsigned int reason);

struct netdev_queue *rust_helper_xdp_action_tx_pick(struct net_device *dev,
						    struct sk_buff *skb);
int rust_helper_xdp_action_tx_cpu(void);
void rust_helper_xdp_action_tx_lock(struct net_device *dev,
				    struct netdev_queue *txq, int cpu);
void rust_helper_xdp_action_tx_unlock(struct net_device *dev,
				      struct netdev_queue *txq);
bool rust_helper_xdp_action_tx_ready(const struct netdev_queue *txq);
int rust_helper_xdp_action_tx_start(struct sk_buff *skb, struct net_device *dev,
				    struct netdev_queue *txq);
bool rust_helper_xdp_action_tx_complete(int rc);
void rust_helper_xdp_action_tx_drop(struct net_device *dev, struct sk_buff *skb,
				    const struct bpf_prog *xdp_prog);

#endif /* CONFIG_RUST_XDP_ACTION_STATE */

#ifdef CONFIG_XDP_ACTION_STATE_KUNIT_TEST

#define RUST_XDP_ACTION_TEST_PASS 0
#define RUST_XDP_ACTION_TEST_DROP 1
#define RUST_XDP_ACTION_TEST_REDIRECT 2
#define RUST_XDP_ACTION_TEST_TRANSMIT 3

struct rust_xdp_action_test_plan {
	u32 final_action;
	u32 disposition;
	bool free_owned;
	bool warn;
	bool exception;
};

bool rust_xdp_action_test_plan(u32 act, int redirect_error,
			       struct rust_xdp_action_test_plan *plan);
void rust_xdp_action_test_drop(struct sk_buff **pskb,
			       const struct bpf_prog *xdp_prog, u32 act);

#endif /* CONFIG_XDP_ACTION_STATE_KUNIT_TEST */

#endif /* _LINUX_XDP_ACTION_STATE_RUST_H */
