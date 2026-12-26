/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_NETLINK_PORT_STATE_RUST_H
#define _LINUX_NETLINK_PORT_STATE_RUST_H

#include <linux/netlink.h>
#include <linux/types.h>

struct net;
struct socket;
struct sock;

#ifdef CONFIG_RUST_NETLINK_PORT_STATE

struct sock *netlink_lookup(struct net *net, int protocol, u32 portid);
int netlink_insert(struct sock *sk, u32 portid);
struct sock *netlink_getsockbyportid(struct sock *ssk, u32 portid);
int netlink_autobind(struct socket *sock);
void netlink_remove(struct sock *sk);

struct sock *rust_helper_netlink_port_lookup(struct net *net, int protocol,
					     u32 portid);
struct sock *rust_helper_netlink_port_probe(struct sock *sk, u32 portid);
struct net *rust_helper_netlink_port_sock_net(struct sock *sk);
int rust_helper_netlink_port_insert(struct sock *sk);
int rust_helper_netlink_port_remove_hash(struct sock *sk);
void rust_helper_netlink_port_lock_sock(struct sock *sk);
void rust_helper_netlink_port_release_sock(struct sock *sk);
void rust_helper_netlink_port_sock_hold(struct sock *sk);
void rust_helper_netlink_port_sock_put(struct sock *sk);
void rust_helper_netlink_port_sock_unref(struct sock *sk);
u32 rust_helper_netlink_port_portid(const struct sock *sk);
void rust_helper_netlink_port_set_portid(struct sock *sk, u32 portid);
bool rust_helper_netlink_port_bound(const struct sock *sk);
void rust_helper_netlink_port_set_bound(struct sock *sk, bool bound);
u32 rust_helper_netlink_port_protocol(const struct sock *sk);
u32 rust_helper_netlink_port_subscriptions(const struct sock *sk);
void rust_helper_netlink_port_rcu_read_lock(void);
void rust_helper_netlink_port_rcu_read_unlock(void);
void rust_helper_netlink_port_table_grab(void);
void rust_helper_netlink_port_table_ungrab(void);
void rust_helper_netlink_port_remove_bind(struct sock *sk);
void rust_helper_netlink_port_generic_count_inc(void);
u32 rust_helper_netlink_port_current_portid(void);
u32 rust_helper_netlink_port_random_below(u32 bound);
void rust_helper_netlink_port_cond_resched(void);
void rust_helper_netlink_port_smp_wmb(void);
u8 rust_helper_netlink_port_sock_state(const struct sock *sk);
u32 rust_helper_netlink_port_dst_portid(const struct sock *sk);
void *rust_helper_netlink_port_error_ptr(long error);

#ifdef CONFIG_NETLINK_PORT_STATE_KUNIT_TEST

void rust_netlink_port_state_test_reset(void);
u32 rust_netlink_port_state_test_count(u32 stage);
u32 rust_netlink_port_state_test_failure_count(void);
void rust_netlink_port_state_test_fail_next(u32 stage);
int rust_netlink_port_state_test_simulate_failure(u32 stage);

#endif /* CONFIG_NETLINK_PORT_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_NETLINK_PORT_STATE */

#ifdef CONFIG_NETLINK_PORT_STATE_KUNIT_TEST

#define NETLINK_PORT_STATE_TEST_LOOKUP_ENTRY 0
#define NETLINK_PORT_STATE_TEST_INSERT_ENTRY 1
#define NETLINK_PORT_STATE_TEST_GETSOCK_ENTRY 2
#define NETLINK_PORT_STATE_TEST_AUTOBIND_ENTRY 3
#define NETLINK_PORT_STATE_TEST_REMOVE_ENTRY 4
#define NETLINK_PORT_STATE_TEST_LOOKUP_RCU 5
#define NETLINK_PORT_STATE_TEST_LOOKUP_FOUND 6
#define NETLINK_PORT_STATE_TEST_LOOKUP_HELD 7
#define NETLINK_PORT_STATE_TEST_INSERT_LOCKED 8
#define NETLINK_PORT_STATE_TEST_INSERT_HELD 9
#define NETLINK_PORT_STATE_TEST_INSERT_HASHED 10
#define NETLINK_PORT_STATE_TEST_REMOVE_HASHED 11
#define NETLINK_PORT_STATE_TEST_AUTOBIND_PROBE 12
#define NETLINK_PORT_STATE_TEST_AUTOBIND_INSERT 13
#define NETLINK_PORT_STATE_TEST_GETSOCK_FOUND 14
#define NETLINK_PORT_STATE_TEST_GETSOCK_CHECKED 15
#define NETLINK_PORT_STATE_TEST_STAGE_COUNT 16

int netlink_port_state_test_insert(struct sock *sk, u32 portid);
struct sock *netlink_port_state_test_lookup(struct net *net, int protocol,
					    u32 portid);
struct sock *netlink_port_state_test_getsock(struct sock *ssk, u32 portid);
int netlink_port_state_test_autobind(struct socket *sock);
void netlink_port_state_test_remove(struct sock *sk);
u32 netlink_port_state_test_portid(const struct sock *sk);
bool netlink_port_state_test_bound(const struct sock *sk);
u32 netlink_port_state_test_protocol(const struct sock *sk);
int netlink_port_state_test_refcount(const struct sock *sk);
u32 netlink_port_state_test_subscriptions(const struct sock *sk);
void netlink_port_state_test_set_protocol(struct sock *sk, int protocol);
void netlink_port_state_test_set_connected(struct sock *sk, u32 dst_portid);
u32 netlink_port_state_test_listener_mask(u32 protocol, u32 index);
bool netlink_port_state_test_enable_subscription(struct sock *sk,
						 unsigned long mask);
int netlink_port_state_test_generic_count(void);
void netlink_port_state_test_drain_rcu(void);

#endif /* CONFIG_NETLINK_PORT_STATE_KUNIT_TEST */

#endif /* _LINUX_NETLINK_PORT_STATE_RUST_H */
