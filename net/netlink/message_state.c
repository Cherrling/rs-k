// SPDX-License-Identifier: GPL-2.0-only

#include <linux/netlink-message-state-rust.h>
#include <linux/refcount.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <net/netlink.h>

#include "af_netlink.h"

struct sk_buff *rust_helper_netlink_message_alloc_skb(size_t size, gfp_t flags)
{
	return alloc_skb(size, flags);
}

void *rust_helper_netlink_message_skb_put(struct sk_buff *skb, unsigned int len)
{
	return skb_put(skb, len);
}

void *rust_helper_netlink_message_skb_tail(struct sk_buff *skb)
{
	return skb_tail_pointer(skb);
}

unsigned int rust_helper_netlink_message_skb_len(const struct sk_buff *skb)
{
	return skb->len;
}

unsigned int rust_helper_netlink_message_skb_tailroom(const struct sk_buff *skb)
{
	return skb_tailroom(skb);
}

void *rust_helper_netlink_message_skb_pull(struct sk_buff *skb,
					   unsigned int len)
{
	return skb_pull(skb, len);
}

void rust_helper_netlink_message_skb_free(struct sk_buff *skb)
{
	kfree_skb(skb);
}

void rust_helper_netlink_message_skb_users_inc(struct sk_buff *skb)
{
	refcount_inc(&skb->users);
}

struct sock *rust_helper_netlink_message_skb_sock(const struct sk_buff *skb)
{
	return skb->sk;
}

struct sock *rust_helper_netlink_message_cb_sk(const struct sk_buff *skb)
{
	return NETLINK_CB(skb).sk;
}

u32 rust_helper_netlink_message_cb_portid(const struct sk_buff *skb)
{
	return NETLINK_CB(skb).portid;
}

struct nlmsghdr *rust_helper_netlink_message_hdr(const struct sk_buff *skb)
{
	return nlmsg_hdr(skb);
}

bool rust_helper_netlink_message_cap_ack(struct sock *sk)
{
	return test_bit(NETLINK_F_CAP_ACK, &nlk_sk(sk)->flags);
}

void rust_helper_netlink_message_set_error(struct sock *sk, int err)
{
	WRITE_ONCE(sk->sk_err, err);
	sk_error_report(sk);
}

int rust_helper_netlink_message_unicast(struct sock *sk, struct sk_buff *skb,
					u32 portid)
{
	return nlmsg_unicast(sk, skb, portid);
}

int rust_helper_netlink_message_multicast(struct sock *sk, struct sk_buff *skb,
					  u32 portid, unsigned int group,
					  gfp_t flags)
{
	return nlmsg_multicast(sk, skb, portid, group, flags);
}

#ifdef CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST

u32 rust_netlink_message_test_socket_portid(struct socket *sock)
{
	return nlk_sk(sock->sk)->portid;
}

void rust_netlink_message_test_set_cap_ack(struct socket *sock, bool enable)
{
	assign_bit(NETLINK_F_CAP_ACK, &nlk_sk(sock->sk)->flags, enable);
}

void rust_netlink_message_test_set_ext_ack(struct socket *sock, bool enable)
{
	assign_bit(NETLINK_F_EXT_ACK, &nlk_sk(sock->sk)->flags, enable);
}

void rust_netlink_message_test_set_input(struct sk_buff *skb,
					 struct socket *sock, u32 portid)
{
	skb->sk = sock->sk;
	NETLINK_CB(skb).sk = sock->sk;
	NETLINK_CB(skb).portid = portid;
}

#endif /* CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST */
