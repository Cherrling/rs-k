/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Helpers for native Rust socket send and receive message state.
 */

#ifndef _LINUX_SOCKET_SENDMSG_RECVMSG_RUST_H
#define _LINUX_SOCKET_SENDMSG_RECVMSG_RUST_H

#include <linux/compat.h>
#include <linux/file.h>
#include <linux/net.h>
#include <linux/socket.h>
#include <linux/time.h>
#include <linux/types.h>
#include <linux/uio.h>

#ifdef CONFIG_RUST_SOCKET_SENDMSG_RECVMSG

#define RUST_SOCKET_SENDTEST_SOCK_SEND_ENTRY 0
#define RUST_SOCKET_SENDTEST_SOCK_SEND_ADDRESS 1
#define RUST_SOCKET_SENDTEST_SOCK_SEND_DISPATCH 2
#define RUST_SOCKET_SENDTEST_KERNEL_SEND_INIT 3
#define RUST_SOCKET_SENDTEST_SOCK_RECV_ENTRY 4
#define RUST_SOCKET_SENDTEST_SOCK_RECV_DISPATCH 5
#define RUST_SOCKET_SENDTEST_KERNEL_RECV_INIT 6
#define RUST_SOCKET_SENDTEST_SENDTO_ENTRY 7
#define RUST_SOCKET_SENDTEST_SENDTO_IMPORT 8
#define RUST_SOCKET_SENDTEST_SENDTO_FD 9
#define RUST_SOCKET_SENDTEST_SENDTO_SOCK 10
#define RUST_SOCKET_SENDTEST_SENDTO_ADDRESS 11
#define RUST_SOCKET_SENDTEST_SENDTO_FLAGS 12
#define RUST_SOCKET_SENDTEST_SENDTO_DISPATCH 13
#define RUST_SOCKET_SENDTEST_RECVFROM_ENTRY 14
#define RUST_SOCKET_SENDTEST_RECVFROM_IMPORT 15
#define RUST_SOCKET_SENDTEST_RECVFROM_FD 16
#define RUST_SOCKET_SENDTEST_RECVFROM_SOCK 17
#define RUST_SOCKET_SENDTEST_RECVFROM_FLAGS 18
#define RUST_SOCKET_SENDTEST_RECVFROM_DISPATCH 19
#define RUST_SOCKET_SENDTEST_RECVFROM_ADDRESS 20
#define RUST_SOCKET_SENDTEST_SENDMSG_ENTRY 21
#define RUST_SOCKET_SENDTEST_SENDMSG_COMPAT 22
#define RUST_SOCKET_SENDTEST_SENDMSG_FD 23
#define RUST_SOCKET_SENDTEST_SENDMSG_SOCK 24
#define RUST_SOCKET_SENDTEST_SENDMSG_MSGHDR 25
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_ENTRY 26
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_LIMIT 27
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_MERGE 28
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_COMPAT 29
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_ALLOC 30
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_COPY 31
#define RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_PUBLISH 32
#define RUST_SOCKET_SENDTEST_SENDMSG_INTERNAL_FLAGS 33
#define RUST_SOCKET_SENDTEST_SENDMSG_NONBLOCK 34
#define RUST_SOCKET_SENDTEST_SENDMSG_DUPLICATE 35
#define RUST_SOCKET_SENDTEST_SENDMSG_NOSEC 36
#define RUST_SOCKET_SENDTEST_SENDMSG_SECURITY 37
#define RUST_SOCKET_SENDTEST_SENDMSG_RECORD_ADDRESS 38
#define RUST_SOCKET_SENDTEST_SENDMSG_CLEANUP 39
#define RUST_SOCKET_SENDTEST_SENDMSG_IOV_CLEANUP 40
#define RUST_SOCKET_SENDTEST_SENDMSG_SOCK_ENTRY 41
#define RUST_SOCKET_SENDTEST_SENDMMSG_ENTRY 42
#define RUST_SOCKET_SENDTEST_SENDMMSG_COMPAT 43
#define RUST_SOCKET_SENDTEST_SENDMMSG_CLAMP 44
#define RUST_SOCKET_SENDTEST_SENDMMSG_FD 45
#define RUST_SOCKET_SENDTEST_SENDMMSG_SOCK 46
#define RUST_SOCKET_SENDTEST_SENDMMSG_BATCH 47
#define RUST_SOCKET_SENDTEST_SENDMMSG_LAST 48
#define RUST_SOCKET_SENDTEST_SENDMMSG_DISPATCH 49
#define RUST_SOCKET_SENDTEST_SENDMMSG_LENGTH_STORE 50
#define RUST_SOCKET_SENDTEST_SENDMMSG_USED_STORE 51
#define RUST_SOCKET_SENDTEST_SENDMMSG_COND_RESCHED 52
#define RUST_SOCKET_SENDTEST_RECVMSG_ENTRY 53
#define RUST_SOCKET_SENDTEST_RECVMSG_COMPAT 54
#define RUST_SOCKET_SENDTEST_RECVMSG_FD 55
#define RUST_SOCKET_SENDTEST_RECVMSG_SOCK 56
#define RUST_SOCKET_SENDTEST_RECVMSG_MSGHDR 57
#define RUST_SOCKET_SENDTEST_RECVMSG_STATE 58
#define RUST_SOCKET_SENDTEST_RECVMSG_NONBLOCK 59
#define RUST_SOCKET_SENDTEST_RECVMSG_NOSEC 60
#define RUST_SOCKET_SENDTEST_RECVMSG_SECURITY 61
#define RUST_SOCKET_SENDTEST_RECVMSG_ADDRESS 62
#define RUST_SOCKET_SENDTEST_RECVMSG_FLAGS_STORE 63
#define RUST_SOCKET_SENDTEST_RECVMSG_CONTROL_STORE 64
#define RUST_SOCKET_SENDTEST_RECVMSG_SOCK_ENTRY 65
#define RUST_SOCKET_SENDTEST_RECVMMSG_ENTRY 66
#define RUST_SOCKET_SENDTEST_RECVMMSG_GET_TIMEOUT 67
#define RUST_SOCKET_SENDTEST_RECVMMSG_DISPATCH 68
#define RUST_SOCKET_SENDTEST_RECVMMSG_PUT_TIMEOUT 69
#define RUST_SOCKET_SENDTEST_RECVMMSG_FD 70
#define RUST_SOCKET_SENDTEST_RECVMMSG_SOCK 71
#define RUST_SOCKET_SENDTEST_RECVMMSG_INITIAL_ERROR 72
#define RUST_SOCKET_SENDTEST_RECVMMSG_RECV 73
#define RUST_SOCKET_SENDTEST_RECVMMSG_LENGTH_STORE 74
#define RUST_SOCKET_SENDTEST_RECVMMSG_WAITFORONE 75
#define RUST_SOCKET_SENDTEST_RECVMMSG_TIMEOUT 76
#define RUST_SOCKET_SENDTEST_RECVMMSG_OOB 77
#define RUST_SOCKET_SENDTEST_RECVMMSG_STORE_ERROR 78
#define RUST_SOCKET_SENDTEST_RECVMMSG_COND_RESCHED 79
#define RUST_SOCKET_SENDTEST_STAGE_COUNT 80

struct rust_socket_cmsg_buffer {
	unsigned char data[sizeof(struct cmsghdr) + 20];
} __aligned(__alignof__(__kernel_size_t));

int sock_sendmsg_nosec(struct socket *sock, struct msghdr *msg);
int __sock_sendmsg(struct socket *sock, struct msghdr *msg);
int sock_recvmsg_nosec(struct socket *sock, struct msghdr *msg, int flags);

/*
 * Descriptor, layout, and protocol callback primitives.
 */
struct file *rust_helper_socket_fdget(unsigned int fd, bool *needs_fput);
void rust_helper_socket_fdput(struct file *file, bool needs_fput);
struct socket *rust_helper_socket_from_file(struct file *file);
bool rust_helper_socket_file_nonblock(struct file *file);
void rust_helper_socket_copy_address(void *destination, const void *source,
				     unsigned int length);
size_t rust_helper_socket_msg_data_left(const struct msghdr *msg);
int rust_helper_socket_sendmsg_dispatch(struct socket *sock,
					struct msghdr *msg);
int rust_helper_socket_recvmsg_dispatch(struct socket *sock, struct msghdr *msg,
					int flags);

/*
 * User-copy and result-publication primitives.
 */
size_t rust_helper_socket_copy_from_user(void *destination, const void *source,
					 size_t length);
int rust_helper_socket_move_addr_to_user(
	struct __kernel_sockaddr_storage *address, int length,
	void *user_address, void *user_length);
int rust_helper_socket_recvmsg_move_addr_to_user(
	struct __kernel_sockaddr_storage *address, int length,
	void *user_address, struct user_msghdr *msg, bool compat);
int rust_helper_socket_sendmmsg_put_length(struct mmsghdr *entry, bool compat,
					   unsigned int length);
int rust_helper_socket_recvmsg_put_flags(struct user_msghdr *msg, bool compat,
					 unsigned int flags);
int rust_helper_socket_recvmsg_put_controllen(struct user_msghdr *msg,
					      bool compat,
					      __kernel_size_t length);

/*
 * Socket error, scheduling, and timeout primitives.
 */
int rust_helper_socket_error(struct sock *sk);
void rust_helper_socket_set_error(struct sock *sk, int error);
void rust_helper_socket_cond_resched(void);
void rust_helper_socket_timespec_sub(struct timespec64 *result,
				     const struct timespec64 *left,
				     const struct timespec64 *right);

#ifdef CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST
void rust_socket_sendmsg_recvmsg_test_reset(void);
void rust_socket_sendmsg_recvmsg_test_fail_next(unsigned int stage);
int rust_socket_sendmsg_recvmsg_test_count(unsigned int stage);
int rust_socket_sendmsg_recvmsg_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_SOCKET_SENDMSG_RECVMSG */

#endif /* _LINUX_SOCKET_SENDMSG_RECVMSG_RUST_H */
