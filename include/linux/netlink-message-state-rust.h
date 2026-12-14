/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_NETLINK_MESSAGE_STATE_RUST_H
#define _LINUX_NETLINK_MESSAGE_STATE_RUST_H

#include <linux/gfp_types.h>
#include <linux/types.h>

struct netlink_ext_ack;
struct nlmsghdr;
struct sk_buff;
struct sock;

struct nlmsghdr *__nlmsg_put(struct sk_buff *skb, u32 portid, u32 seq, int type,
			     int len, int flags);
void netlink_ack(struct sk_buff *in_skb, struct nlmsghdr *nlh, int err,
		 const struct netlink_ext_ack *extack);
int netlink_rcv_skb(struct sk_buff *skb,
		    int (*cb)(struct sk_buff *, struct nlmsghdr *,
			      struct netlink_ext_ack *));
int nlmsg_notify(struct sock *sk, struct sk_buff *skb, u32 portid,
		 unsigned int group, int report, gfp_t flags);

#ifdef CONFIG_RUST_NETLINK_MESSAGE_STATE

struct sk_buff *rust_helper_netlink_message_alloc_skb(size_t size, gfp_t flags);
void *rust_helper_netlink_message_skb_put(struct sk_buff *skb,
					  unsigned int len);
void *rust_helper_netlink_message_skb_tail(struct sk_buff *skb);
unsigned int rust_helper_netlink_message_skb_len(const struct sk_buff *skb);
unsigned int
rust_helper_netlink_message_skb_tailroom(const struct sk_buff *skb);
void *rust_helper_netlink_message_skb_pull(struct sk_buff *skb,
					   unsigned int len);
void rust_helper_netlink_message_skb_free(struct sk_buff *skb);
void rust_helper_netlink_message_skb_users_inc(struct sk_buff *skb);
struct sock *rust_helper_netlink_message_skb_sock(const struct sk_buff *skb);
struct sock *rust_helper_netlink_message_cb_sk(const struct sk_buff *skb);
u32 rust_helper_netlink_message_cb_portid(const struct sk_buff *skb);
struct nlmsghdr *rust_helper_netlink_message_hdr(const struct sk_buff *skb);
bool rust_helper_netlink_message_cap_ack(struct sock *sk);
size_t
rust_helper_netlink_message_ack_tlv_len(const struct sk_buff *in_skb, int err,
					const struct netlink_ext_ack *extack);
void rust_helper_netlink_message_ack_fill(struct sk_buff *skb,
					  const struct nlmsghdr *nlh, int err,
					  const struct netlink_ext_ack *extack);
void rust_helper_netlink_message_set_error(struct sock *sk, int err);
int rust_helper_netlink_message_unicast(struct sock *sk, struct sk_buff *skb,
					u32 portid);
int rust_helper_netlink_message_multicast(struct sock *sk, struct sk_buff *skb,
					  u32 portid, unsigned int group,
					  gfp_t flags);

#endif /* CONFIG_RUST_NETLINK_MESSAGE_STATE */

#ifdef CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST

#define RUST_NETLINK_MESSAGE_TEST_PUT 0
#define RUST_NETLINK_MESSAGE_TEST_ACK 1
#define RUST_NETLINK_MESSAGE_TEST_RECEIVE 2
#define RUST_NETLINK_MESSAGE_TEST_NOTIFY 3
#define RUST_NETLINK_MESSAGE_TEST_STAGE_COUNT 4
#define RUST_NETLINK_MESSAGE_TEST_FAIL_ACK_ROLLBACK 4

struct socket;

u32 rust_netlink_message_test_count(u32 stage);
u32 rust_netlink_message_test_failure_count(void);
void rust_netlink_message_test_fail_next(u32 stage);
void rust_netlink_message_test_reset(void);
bool rust_netlink_message_test_stage(u32 stage);
u32 rust_netlink_message_test_socket_portid(struct socket *sock);
void rust_netlink_message_test_set_cap_ack(struct socket *sock, bool enable);
void rust_netlink_message_test_set_ext_ack(struct socket *sock, bool enable);
void rust_netlink_message_test_set_input(struct sk_buff *skb,
					 struct socket *sock, u32 portid);

#endif /* CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST */

#endif /* _LINUX_NETLINK_MESSAGE_STATE_RUST_H */
