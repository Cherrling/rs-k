/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_MEMORY_STATE_RUST_H
#define _LINUX_SOCKET_MEMORY_STATE_RUST_H

#include <linux/gfp.h>
#include <linux/types.h>
#include <net/sock.h>

#define RUST_SOCKET_MEMORY_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_MEMORY_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_MEMORY_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_MEMORY_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_MEMORY_TEST_STAGE_COUNT 4

#define RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE 1
#define RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE 2
#define RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE 3
#define RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM 4
#define RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE 5
#define RUST_SOCKET_MEMORY_TEST_ENTRY_COUNT 5

#define RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS 1
#define RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_ADD 2
#define RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED 3
#define RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED 4
#define RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_CHARGE 5
#define RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_REJECT 6
#define RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT 7
#define RUST_SOCKET_MEMORY_TEST_TRACE_LEAVE_PRESSURE 8
#define RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_PRESSURE 9
#define RUST_SOCKET_MEMORY_TEST_TRACE_ENTER_PRESSURE 10
#define RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_HARD 11
#define RUST_SOCKET_MEMORY_TEST_TRACE_RMEM 12
#define RUST_SOCKET_MEMORY_TEST_TRACE_RMEM0 13
#define RUST_SOCKET_MEMORY_TEST_TRACE_WMEM0 14
#define RUST_SOCKET_MEMORY_TEST_TRACE_SOCKET_TYPE 15
#define RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_QUEUED 16
#define RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_ALLOC 17
#define RUST_SOCKET_MEMORY_TEST_TRACE_HAS_PRESSURE 18
#define RUST_SOCKET_MEMORY_TEST_TRACE_GLOBAL_PRESSURE 19
#define RUST_SOCKET_MEMORY_TEST_TRACE_SOCKETS_ALLOCATED 20
#define RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_LIMIT 21
#define RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_STATE 22
#define RUST_SOCKET_MEMORY_TEST_TRACE_MODERATE 23
#define RUST_SOCKET_MEMORY_TEST_TRACE_SNDBUF 24
#define RUST_SOCKET_MEMORY_TEST_TRACE_FORCE_CHARGE 25
#define RUST_SOCKET_MEMORY_TEST_TRACE_EXCEED_TRACE 26
#define RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_SUB 27
#define RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_UNCHARGE 28
#define RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ADD 29
#define RUST_SOCKET_MEMORY_TEST_TRACE_RECLAIM_ROUND 30
#define RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_NOFAIL 31
#define RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_PRESENT 32
#define RUST_SOCKET_MEMORY_TEST_TRACE_KMEM_CHARGE 33
#define RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_POSITIVE 34
#define RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_SUPPRESS 35
#define RUST_SOCKET_MEMORY_TEST_TRACE_REDUCE_BYPASS 36
#define RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_GFP 37
#define RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ALLOC 38

int __sk_mem_raise_allocated(struct sock *sk, int size, int amt, int kind);
int __sk_mem_schedule(struct sock *sk, int size, int kind);
void __sk_mem_reduce_allocated(struct sock *sk, int amount);
void __sk_mem_reclaim(struct sock *sk, int amount);
void __sk_charge(struct sock *sk, gfp_t gfp);

#ifdef CONFIG_RUST_SOCKET_MEMORY_STATE

#define RUST_SOCKET_MEMORY_SK_MEM_SEND 0
#define RUST_SOCKET_MEMORY_SK_MEM_RECV 1

bool rust_helper_socket_memory_bypass(const struct sock *sk);
bool rust_helper_socket_memory_memcg_enabled(const struct sock *sk);
bool rust_helper_socket_memory_memcg_present(const struct sock *sk);
bool rust_helper_socket_memory_memcg_charge(const struct sock *sk,
					    unsigned int amount, gfp_t gfp);
void rust_helper_socket_memory_memcg_uncharge(const struct sock *sk,
					      unsigned int amount);
gfp_t rust_helper_socket_memory_charge_gfp(void);
void rust_helper_socket_memory_kmem_cache_charge(struct sock *sk, gfp_t gfp);
void rust_helper_socket_memory_allocated_add(const struct sock *sk, int amount);
void rust_helper_socket_memory_allocated_sub(const struct sock *sk, int amount);
long rust_helper_socket_memory_allocated(const struct sock *sk);
long rust_helper_socket_memory_limit(const struct sock *sk, int index);
u64 rust_helper_socket_memory_sockets_allocated(const struct sock *sk);
void rust_helper_socket_memory_enter_pressure(struct sock *sk);
void rust_helper_socket_memory_leave_pressure(struct sock *sk);
bool rust_helper_socket_memory_has_pressure(const struct sock *sk);
bool rust_helper_socket_memory_under_global_pressure(const struct sock *sk);
int rust_helper_socket_memory_rmem_alloc(const struct sock *sk);
int rust_helper_socket_memory_wmem_queued(const struct sock *sk);
int rust_helper_socket_memory_wmem_alloc(const struct sock *sk);
int rust_helper_socket_memory_sndbuf(const struct sock *sk);
int rust_helper_socket_memory_forward_alloc(const struct sock *sk);
int rust_helper_socket_memory_wmem0(const struct sock *sk);
int rust_helper_socket_memory_rmem0(const struct sock *sk);
int rust_helper_socket_memory_type(const struct sock *sk);
void rust_helper_socket_memory_forward_alloc_add(struct sock *sk, int amount);
void rust_helper_socket_memory_moderate_sndbuf(struct sock *sk);
void rust_helper_socket_memory_trace_limit(const struct sock *sk,
					   long allocated, int kind);

#ifdef CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST

void socket_memory_state_test_reset_memcg(void);
void socket_memory_state_test_set_memcg(bool present, bool enabled,
					bool charge_result);
unsigned int socket_memory_state_test_force_charge_count(void);

void rust_socket_memory_test_reset(void);
void rust_socket_memory_test_scope(bool isolated);
void rust_socket_memory_test_capture(bool active);
void rust_socket_memory_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_memory_test_failure_count(void);
u32 rust_socket_memory_test_count(u32 entry, u32 stage);
u32 rust_socket_memory_test_trace_count(void);
u32 rust_socket_memory_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_MEMORY_STATE */

#endif /* _LINUX_SOCKET_MEMORY_STATE_RUST_H */
