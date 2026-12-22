/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SOCKET_WAKE_STATE_RUST_H
#define _LINUX_SOCKET_WAKE_STATE_RUST_H

#include <linux/types.h>
#include <net/sock.h>

#define RUST_SOCKET_WAKE_TEST_STAGE_ENTRY 0
#define RUST_SOCKET_WAKE_TEST_STAGE_PROGRESS 1
#define RUST_SOCKET_WAKE_TEST_STAGE_ROLLBACK 2
#define RUST_SOCKET_WAKE_TEST_STAGE_COMPLETE 3
#define RUST_SOCKET_WAKE_TEST_STAGE_COUNT 4

#define RUST_SOCKET_WAKE_TEST_ENTRY_WAKEUP 1
#define RUST_SOCKET_WAKE_TEST_ENTRY_ERROR_REPORT 2
#define RUST_SOCKET_WAKE_TEST_ENTRY_READABLE 3
#define RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE 4
#define RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE_WFREE 5
#define RUST_SOCKET_WAKE_TEST_ENTRY_SEND_SIGURG 6
#define RUST_SOCKET_WAKE_TEST_ENTRY_WAKE_ASYNC 7
#define RUST_SOCKET_WAKE_TEST_ENTRY_COUNT 7

#define RUST_SOCKET_WAKE_TEST_TRACE_RCU_LOCK 1
#define RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ 2
#define RUST_SOCKET_WAKE_TEST_TRACE_SLEEPER_CHECK 3
#define RUST_SOCKET_WAKE_TEST_TRACE_WAKE_ALL 4
#define RUST_SOCKET_WAKE_TEST_TRACE_WAKE_POLL_ERROR 5
#define RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_READ 6
#define RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_WRITE 7
#define RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_CHECK 8
#define RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_WMEM_CHECK 9
#define RUST_SOCKET_WAKE_TEST_TRACE_AFTER_ATOMIC 10
#define RUST_SOCKET_WAKE_TEST_TRACE_WQ_ACTIVE_CHECK 11
#define RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK 12
#define RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ 13
#define RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL 14
#define RUST_SOCKET_WAKE_TEST_TRACE_DATA_READY 15
#define RUST_SOCKET_WAKE_TEST_TRACE_RCU_UNLOCK 16
#define RUST_SOCKET_WAKE_TEST_TRACE_SOCKET_FILE_CHECK 17
#define RUST_SOCKET_WAKE_TEST_TRACE_SEND_SIGURG 18
#define RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK 19
#define RUST_SOCKET_WAKE_TEST_TRACE_WAITDATA_CHECK 20
#define RUST_SOCKET_WAKE_TEST_TRACE_NOSPACE_CHECK 21
#define RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO 22
#define RUST_SOCKET_WAKE_TEST_TRACE_KILL_URG 23

void sock_def_wakeup(struct sock *sk);
void sock_def_error_report(struct sock *sk);
void sock_def_readable(struct sock *sk);
void sock_def_write_space(struct sock *sk);
void sock_def_write_space_wfree(struct sock *sk, int wmem_alloc);
void sk_send_sigurg(struct sock *sk);
int sock_wake_async(struct socket_wq *wq, int how, int band);

#ifdef CONFIG_RUST_SOCKET_WAKE_STATE

void rust_helper_socket_wake_rcu_read_lock(void);
void rust_helper_socket_wake_rcu_read_unlock(void);
struct socket_wq *rust_helper_socket_wake_read_wq(const struct sock *sk);
bool rust_helper_socket_wake_has_sleeper(struct socket_wq *wq);
bool rust_helper_socket_wake_wq_active(struct socket_wq *wq);
void rust_helper_socket_wake_all(struct socket_wq *wq);
void rust_helper_socket_wake_poll(struct socket_wq *wq, u32 mask);
void rust_helper_socket_wake_sync_poll(struct socket_wq *wq, u32 mask);
bool rust_helper_socket_wake_writeable(const struct sock *sk);
bool rust_helper_socket_wake_writeable_wmem(const struct sock *sk,
					    int wmem_alloc);
void rust_helper_socket_wake_after_atomic(void);
void rust_helper_socket_wake_trace_data_ready(struct sock *sk);
bool rust_helper_socket_wake_async_enabled(const struct sock *sk);
bool rust_helper_socket_wake_has_fasync(const struct socket_wq *wq);
bool rust_helper_socket_wake_waitdata_bit(const struct socket_wq *wq);
bool rust_helper_socket_wake_test_clear_nospace(struct socket_wq *wq);
void rust_helper_socket_wake_kill_fasync(struct socket_wq *wq, int signal,
					 int band);
struct file *rust_helper_socket_wake_socket_file(const struct sock *sk);
bool rust_helper_socket_wake_send_sigurg(struct file *file);

#ifdef CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST

void rust_socket_wake_test_reset(void);
void rust_socket_wake_test_scope(bool isolated);
void rust_socket_wake_test_capture(bool active);
void rust_socket_wake_test_fail_next(u32 entry, u32 stage);
u32 rust_socket_wake_test_failure_count(void);
u32 rust_socket_wake_test_count(u32 entry, u32 stage);
u32 rust_socket_wake_test_trace_count(void);
u32 rust_socket_wake_test_trace_at(u32 index);

#endif /* CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SOCKET_WAKE_STATE */

#endif /* _LINUX_SOCKET_WAKE_STATE_RUST_H */
