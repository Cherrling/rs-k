/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_FILTER_STATE_RUST_H
#define _LINUX_SOCKET_FILTER_STATE_RUST_H

#include <linux/filter.h>
#include <linux/types.h>
#include <net/sock.h>

#define RUST_SOCKET_FILTER_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_FILTER_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_FILTER_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_FILTER_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_FILTER_TEST_STAGE_COUNT 4

#define RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_BASE 1
#define RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_RCU 2
#define RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE 3
#define RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE_BASE 4
#define RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE 5
#define RUST_SOCKET_FILTER_TEST_ENTRY_UNCHARGE 6
#define RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_PROG 7
#define RUST_SOCKET_FILTER_TEST_ENTRY_TRIM 8
#define RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_FILTER 9
#define RUST_SOCKET_FILTER_TEST_ENTRY_DETACH 10
#define RUST_SOCKET_FILTER_TEST_ENTRY_COUNT 10

#define RUST_SOCKET_FILTER_TEST_TRACE_PFMEMALLOC_CHECK 1
#define RUST_SOCKET_FILTER_TEST_TRACE_PFMEMALLOC_STAT 2
#define RUST_SOCKET_FILTER_TEST_TRACE_CGROUP_INGRESS 3
#define RUST_SOCKET_FILTER_TEST_TRACE_SECURITY_HOOK 4
#define RUST_SOCKET_FILTER_TEST_TRACE_RCU_LOCK 5
#define RUST_SOCKET_FILTER_TEST_TRACE_FILTER_READ 6
#define RUST_SOCKET_FILTER_TEST_TRACE_FILTER_RUN 7
#define RUST_SOCKET_FILTER_TEST_TRACE_ZERO_RESULT 8
#define RUST_SOCKET_FILTER_TEST_TRACE_TRIM 9
#define RUST_SOCKET_FILTER_TEST_TRACE_RCU_UNLOCK 10
#define RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_PROGRAM 11
#define RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_FREE 12
#define RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_RCU_MAP 13
#define RUST_SOCKET_FILTER_TEST_TRACE_REFCNT_DEC 14
#define RUST_SOCKET_FILTER_TEST_TRACE_RCU_SUBMIT 15
#define RUST_SOCKET_FILTER_TEST_TRACE_FILTER_SIZE 16
#define RUST_SOCKET_FILTER_TEST_TRACE_OPTMEM_MAX 17
#define RUST_SOCKET_FILTER_TEST_TRACE_OMEM_READ 18
#define RUST_SOCKET_FILTER_TEST_TRACE_OMEM_ADD 19
#define RUST_SOCKET_FILTER_TEST_TRACE_OMEM_SUB 20
#define RUST_SOCKET_FILTER_TEST_TRACE_REFCNT_INC 21
#define RUST_SOCKET_FILTER_TEST_TRACE_CHARGE_CHECK 22
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC 23
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_PROG 24
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_CHARGE 25
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_REFSET 26
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_READ_OLD 27
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PUBLISH 28
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_UNCHARGE 29
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_FREE 30
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_VALIDATE 31
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_BYTE_SIZE 32
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC_PROG 33
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_COPY 34
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_LEN 35
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_STORE_ORIG 36
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PREPARE 37
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_RELEASE_PROG 38
#define RUST_SOCKET_FILTER_TEST_TRACE_DETACH_LOCKED 39
#define RUST_SOCKET_FILTER_TEST_TRACE_DETACH_READ 40
#define RUST_SOCKET_FILTER_TEST_TRACE_DETACH_CLEAR 41
#define RUST_SOCKET_FILTER_TEST_TRACE_DETACH_UNCHARGE 42
#define RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_DISCARD_PROG 43

void __sk_filter_release(struct sk_filter *fp);
void sk_filter_release_rcu(struct rcu_head *rcu);
void sk_filter_release(struct sk_filter *fp);
bool __sk_filter_charge(struct sock *sk, struct sk_filter *fp);
bool sk_filter_charge(struct sock *sk, struct sk_filter *fp);
void sk_filter_uncharge(struct sock *sk, struct sk_filter *fp);
int __sk_attach_prog(struct bpf_prog *prog, struct sock *sk);
enum skb_drop_reason sk_filter_trim_cap(struct sock *sk, struct sk_buff *skb,
					unsigned int cap);
int sk_attach_filter(struct sock_fprog *fprog, struct sock *sk);
int sk_detach_filter(struct sock *sk);

#ifdef CONFIG_RUST_SOCKET_FILTER_STATE

bool rust_helper_socket_filter_sock_memalloc(const struct sock *sk);
void rust_helper_socket_filter_pfmemalloc_stat(struct sock *sk);
int rust_helper_socket_filter_cgroup_ingress(struct sock *sk,
					     struct sk_buff *skb);
int rust_helper_socket_filter_security_rcv(struct sock *sk,
					   struct sk_buff *skb);
void rust_helper_socket_filter_rcu_read_lock(void);
void rust_helper_socket_filter_rcu_read_unlock(void);
struct sk_filter *rust_helper_socket_filter_read_rcu(const struct sock *sk);
u32 rust_helper_socket_filter_run(struct sk_filter *filter, struct sock *sk,
				  struct sk_buff *skb);
int rust_helper_socket_filter_trim(struct sk_buff *skb, unsigned int len);
u32 rust_helper_socket_filter_size(const struct sk_filter *filter);
int rust_helper_socket_filter_optmem_max(const struct sock *sk);
int rust_helper_socket_filter_omem_alloc(const struct sock *sk);
void rust_helper_socket_filter_omem_add(struct sock *sk, unsigned int amount);
void rust_helper_socket_filter_omem_sub(struct sock *sk, unsigned int amount);
bool rust_helper_socket_filter_refcount_inc(struct sk_filter *filter);
bool rust_helper_socket_filter_refcount_dec(struct sk_filter *filter);
void rust_helper_socket_filter_refcount_set(struct sk_filter *filter,
					    int value);
struct sk_filter *rust_helper_socket_filter_allocate(void);
void rust_helper_socket_filter_free(struct sk_filter *filter);
void rust_helper_socket_filter_release_prog(struct bpf_prog *prog);
void rust_helper_socket_filter_discard_prog(struct bpf_prog *prog);
struct sk_filter *rust_helper_socket_filter_from_rcu(struct rcu_head *rcu);
struct sk_filter *rust_helper_socket_filter_attach_read(const struct sock *sk);
void rust_helper_socket_filter_attach_publish(struct sock *sk,
					      struct sk_filter *filter);
void rust_helper_socket_filter_attach_unpublish(struct sock *sk);
void rust_helper_socket_filter_set_prog(struct sk_filter *filter,
					struct bpf_prog *prog);
bool rust_helper_socket_filter_is_locked(const struct sock *sk);
bool rust_helper_socket_filter_check_basics(const struct sock_filter *filter,
					    unsigned int len);
unsigned int
rust_helper_socket_filter_classic_proglen(struct sock_fprog *fprog);
struct bpf_prog *rust_helper_socket_filter_alloc_prog(unsigned int len);
bool rust_helper_socket_filter_copy_prog(struct bpf_prog *prog,
					 struct sock_fprog *fprog,
					 unsigned int size);
void rust_helper_socket_filter_set_prog_len(struct bpf_prog *prog,
					    unsigned int len);
int rust_helper_socket_filter_store_orig(struct bpf_prog *prog,
					 struct sock_fprog *fprog);
int rust_helper_socket_filter_prepare(struct bpf_prog **prog);

#ifdef CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST

void rust_socket_filter_test_reset(void);
void rust_socket_filter_test_scope(bool isolated);
void rust_socket_filter_test_capture(bool active);
void rust_socket_filter_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_filter_test_failure_count(void);
u32 rust_socket_filter_test_count(u32 entry, u32 stage);
u32 rust_socket_filter_test_trace_count(void);
u32 rust_socket_filter_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_FILTER_STATE */

#endif /* _LINUX_SOCKET_FILTER_STATE_RUST_H */
