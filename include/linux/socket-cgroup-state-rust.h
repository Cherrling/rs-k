/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_CGROUP_STATE_RUST_H
#define _LINUX_SOCKET_CGROUP_STATE_RUST_H

#include <linux/cgroup.h>
#include <linux/types.h>
#include <net/sock.h>

struct cgroup;
struct file;
struct sock;
struct sock_cgroup_data;
struct socket;

#define RUST_SOCKET_CGROUP_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_CGROUP_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_CGROUP_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_CGROUP_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_CGROUP_TEST_STAGE_COUNT 4

#define RUST_SOCKET_CGROUP_TEST_ENTRY_ALLOC 1
#define RUST_SOCKET_CGROUP_TEST_ENTRY_CLONE 2
#define RUST_SOCKET_CGROUP_TEST_ENTRY_FREE 3
#define RUST_SOCKET_CGROUP_TEST_ENTRY_RECEIVE 4
#define RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT 4

#define RUST_SOCKET_CGROUP_TEST_TRACE_RCU_LOCK 1
#define RUST_SOCKET_CGROUP_TEST_TRACE_INTERRUPT_CHECK 2
#define RUST_SOCKET_CGROUP_TEST_TRACE_DEFAULT_ROOT 3
#define RUST_SOCKET_CGROUP_TEST_TRACE_CURRENT_CGROUP 4
#define RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_TRYGET 5
#define RUST_SOCKET_CGROUP_TEST_TRACE_CPU_RELAX 6
#define RUST_SOCKET_CGROUP_TEST_TRACE_GET_CGROUP 7
#define RUST_SOCKET_CGROUP_TEST_TRACE_PUBLISH_CGROUP 8
#define RUST_SOCKET_CGROUP_TEST_TRACE_BPF_GET 9
#define RUST_SOCKET_CGROUP_TEST_TRACE_RCU_UNLOCK 10
#define RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PTR 11
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLONE_CGROUP_GET 12
#define RUST_SOCKET_CGROUP_TEST_TRACE_BPF_PUT 13
#define RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PUT 14
#define RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_FROM_FILE 15
#define RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_DATA 16
#define RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_INTERRUPT_CHECK 17
#define RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_LOCK 18
#define RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_READ 19
#define RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_WRITE 20
#define RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_UNLOCK 21
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_INTERRUPT_CHECK 22
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_LOCK 23
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_READ 24
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_WRITE 25
#define RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_UNLOCK 26

#ifdef CONFIG_RUST_SOCKET_CGROUP_STATE

void rust_helper_socket_cgroup_rcu_read_lock(void);
void rust_helper_socket_cgroup_rcu_read_unlock(void);
bool rust_helper_socket_cgroup_in_interrupt(void);
struct cgroup *rust_helper_socket_cgroup_default_root(void);
struct cgroup *rust_helper_socket_cgroup_current_default_cgroup(void);
bool rust_helper_socket_cgroup_cgroup_tryget(struct cgroup *cgrp);
void rust_helper_socket_cgroup_cgroup_get(struct cgroup *cgrp);
void rust_helper_socket_cgroup_cgroup_put(struct cgroup *cgrp);
void rust_helper_socket_cgroup_bpf_get(struct cgroup *cgrp);
void rust_helper_socket_cgroup_bpf_put(struct cgroup *cgrp);
void rust_helper_socket_cgroup_cpu_relax(void);
void rust_helper_socket_cgroup_publish_cgroup(struct sock_cgroup_data *skcd,
					      struct cgroup *cgrp);
struct cgroup *
rust_helper_socket_cgroup_cgroup_ptr(struct sock_cgroup_data *skcd);
struct sock_cgroup_data *rust_helper_socket_cgroup_sock_data(struct sock *sk);
struct sock_cgroup_data *
rust_helper_socket_cgroup_socket_data(struct socket *sock);
struct socket *rust_helper_socket_cgroup_socket_from_file(struct file *file);
u16 rust_helper_socket_cgroup_current_netprio_index(void);
void rust_helper_socket_cgroup_publish_prioidx(struct sock_cgroup_data *skcd,
					       u16 prioidx);
u32 rust_helper_socket_cgroup_current_classid(void);
void rust_helper_socket_cgroup_publish_classid(struct sock_cgroup_data *skcd,
					       u32 classid);

#ifdef CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST

void rust_socket_cgroup_test_reset(void);
void rust_socket_cgroup_test_scope(bool isolated);
void rust_socket_cgroup_test_capture(bool active);
void rust_socket_cgroup_test_in_interrupt(bool in_interrupt);
void rust_socket_cgroup_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_cgroup_test_failure_count(void);
u32 rust_socket_cgroup_test_count(u32 entry, u32 stage);
u32 rust_socket_cgroup_test_trace_count(void);
u32 rust_socket_cgroup_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_CGROUP_STATE */

#endif /* _LINUX_SOCKET_CGROUP_STATE_RUST_H */
