// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/compat.h>
#include <linux/delay.h>
#include <linux/file.h>
#include <linux/fdtable.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mman.h>
#include <linux/net.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/skbuff.h>
#include <linux/socket.h>
#include <linux/socket-sendmsg-recvmsg-rust.h>
#include <linux/task_work.h>
#include <linux/un.h>
#ifdef CONFIG_X86_64
#include <asm/thread_info.h>
#endif
#include <net/net_namespace.h>
#include <net/sock.h>

#define SOCKET_MSG_TEST_TIMEOUT (20 * HZ)
#define SOCKET_MSG_TEST_WORKERS 4
#define SOCKET_MSG_TEST_CYCLES 20

struct socket_msg_test_worker {
	struct completion done;
	struct task_struct *task;
	struct sockaddr_un destination;
	struct socket *receiver;
	int receiver_fd;
	int sender_fd;
	atomic_t errors;
};

static atomic_t socket_msg_test_address_id = ATOMIC_INIT(0);

static void socket_msg_test_close_fd(void *data)
{
	close_fd((int)(uintptr_t)data);
	task_work_run();
	flush_delayed_fput();
}

static int socket_msg_test_socket(struct kunit *test)
{
	int fd;

	fd = __sys_socket(AF_UNIX, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC,
			  0);
	KUNIT_ASSERT_GE(test, fd, 0);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, socket_msg_test_close_fd,
					 (void *)(uintptr_t)fd));
	return fd;
}

static struct socket *socket_msg_test_lookup(int fd)
{
	struct file *file;
	struct socket *sock;

	file = fget(fd);
	if (!file)
		return NULL;
	sock = sock_from_file(file);
	fput(file);
	return sock;
}

static int socket_msg_test_bind(struct socket *sock,
				struct sockaddr_un *address)
{
	int id = atomic_inc_return(&socket_msg_test_address_id);
	int error;

	memset(address, 0, sizeof(*address));
	address->sun_family = AF_UNIX;
	scnprintf(address->sun_path + 1, sizeof(address->sun_path) - 1,
		  "socket-msg-%d", id);
	error = kernel_bind(sock, (struct sockaddr_unsized *)address,
			    offsetof(struct sockaddr_un, sun_path) + 1 +
				    strlen(address->sun_path + 1));
	if (error)
		return error;
	return kernel_getsockname(sock, (struct sockaddr *)address);
}

static int socket_msg_test_address_length(const struct sockaddr_un *address)
{
	return offsetof(struct sockaddr_un, sun_path) + 1 +
	       strlen(address->sun_path + 1);
}

static void socket_msg_test_pair(struct kunit *test, int *receiver_fd,
				 int *sender_fd, struct socket **receiver,
				 struct sockaddr_un *destination)
{
	int length;

	*receiver_fd = socket_msg_test_socket(test);
	*sender_fd = socket_msg_test_socket(test);
	*receiver = socket_msg_test_lookup(*receiver_fd);
	KUNIT_ASSERT_NOT_NULL(test, *receiver);
	length = socket_msg_test_bind(*receiver, destination);
	KUNIT_ASSERT_EQ(test, socket_msg_test_address_length(destination),
			length);
}

static int socket_msg_test_send_kernel(struct socket *sender,
				       const struct sockaddr_un *destination,
				       const void *data, size_t length)
{
	struct msghdr msg = {};
	struct kvec vec = {
		.iov_base = (void *)data,
		.iov_len = length,
	};

	msg.msg_name = (struct sockaddr *)destination;
	msg.msg_namelen = socket_msg_test_address_length(destination);
	return kernel_sendmsg(sender, &msg, &vec, 1, length);
}

static int socket_msg_test_recv_kernel(struct socket *receiver, void *data,
				       size_t length)
{
	struct msghdr msg = {};
	struct kvec vec = {
		.iov_base = data,
		.iov_len = length,
	};
	int error;
	int retry;

	for (retry = 0; retry < 200; retry++) {
		error = kernel_recvmsg(receiver, &msg, &vec, 1, length,
				       MSG_DONTWAIT);
		if (error != -EAGAIN)
			return error;
		usleep_range(1000, 3000);
	}
	return -EAGAIN;
}

static void __user *socket_msg_test_map(struct kunit *test, size_t length)
{
	unsigned long address;

	address = kunit_vm_mmap(test, NULL, 0, length, PROT_READ | PROT_WRITE,
				MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	KUNIT_ASSERT_LT(test, address, (unsigned long)TASK_SIZE);
	return (void __user *)address;
}

static void socket_msg_test_copy_to_user(struct kunit *test, void __user *to,
					 const void *from, size_t length)
{
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(to, from, length));
}

static void socket_msg_test_kernel_messages(struct kunit *test)
{
	static const char message[] = "rust-socket-message";
	char received[sizeof(message)] = {};
	struct sockaddr_un destination;
	struct socket *receiver;
	int receiver_fd;
	int sender_fd;
	int error;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	error = socket_msg_test_send_kernel(socket_msg_test_lookup(sender_fd),
					    &destination, message,
					    sizeof(message));
	KUNIT_ASSERT_EQ(test, sizeof(message), error);
	KUNIT_ASSERT_GT(test, skb_queue_len(&receiver->sk->sk_receive_queue),
			0);
	error = socket_msg_test_recv_kernel(receiver, received,
					    sizeof(received));
	KUNIT_EXPECT_EQ(test, sizeof(message), error);
	KUNIT_EXPECT_MEMEQ(test, message, received, sizeof(message));
}

static void socket_msg_test_user_sendto(struct kunit *test)
{
	static const char message[] = "sendto-recvfrom";
	struct sockaddr_un destination;
	struct sockaddr_un returned = {};
	struct socket *receiver;
	void __user *send_buffer;
	void __user *recv_buffer;
	void __user *user_address;
	void __user *user_returned;
	void __user *user_address_length;
	int address_length;
	int receiver_fd;
	int sender_fd;
	char copy[sizeof(message)] = {};
	int error;
	int retry;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	send_buffer = socket_msg_test_map(test, PAGE_SIZE);
	recv_buffer = socket_msg_test_map(test, PAGE_SIZE);
	user_address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	user_returned = socket_msg_test_map(test, sizeof(returned));
	user_address_length = socket_msg_test_map(test, sizeof(address_length));
	socket_msg_test_copy_to_user(test, send_buffer, message,
				     sizeof(message));
	socket_msg_test_copy_to_user(
		test, user_address, &destination,
		socket_msg_test_address_length(&destination));
	address_length = sizeof(returned);
	memset(&returned, 0, sizeof(returned));
	socket_msg_test_copy_to_user(test, user_returned, &returned,
				     sizeof(returned));
	socket_msg_test_copy_to_user(test, user_address_length, &address_length,
				     sizeof(address_length));

	error = __sys_sendto(sender_fd, send_buffer, sizeof(message), 0,
			     (struct sockaddr __user *)user_address,
			     socket_msg_test_address_length(&destination));
	KUNIT_ASSERT_EQ(test, sizeof(message), error);

	for (retry = 0; retry < 200; retry++) {
		error = __sys_recvfrom(receiver_fd, recv_buffer, PAGE_SIZE,
				       MSG_DONTWAIT,
				       (struct sockaddr __user *)user_returned,
				       (int __user *)user_address_length);
		if (error != -EAGAIN)
			break;
		usleep_range(1000, 3000);
	}
	KUNIT_ASSERT_EQ(test, sizeof(message), error);
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(copy, recv_buffer, sizeof(copy)));
	KUNIT_EXPECT_MEMEQ(test, message, copy, sizeof(message));
}

static void socket_msg_test_user_messages(struct kunit *test)
{
	static const char message[] = "sendmsg-control";
	struct sockaddr_un destination;
	struct socket *receiver;
	struct user_msghdr send_header = {};
	struct user_msghdr recv_header = {};
	struct iovec send_iov = {};
	struct iovec recv_iov = {};
	struct cmsghdr *cmsg;
	void __user *send_data;
	void __user *recv_data;
	void __user *send_address;
	void __user *send_control;
	void __user *send_header_user;
	void __user *send_iov_user;
	void __user *recv_header_user;
	void __user *recv_iov_user;
	int receiver_fd;
	int sender_fd;
	int first_ttl = 31;
	int second_ttl = 32;
	unsigned char control[CMSG_SPACE(sizeof(int)) * 2] __aligned(
		sizeof(__kernel_size_t)) = {};
	char copy[sizeof(message)] = {};
	int error;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	send_data = socket_msg_test_map(test, PAGE_SIZE);
	recv_data = socket_msg_test_map(test, PAGE_SIZE);
	send_address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	send_control = socket_msg_test_map(test, PAGE_SIZE);
	send_header_user = socket_msg_test_map(test, sizeof(send_header));
	send_iov_user = socket_msg_test_map(test, sizeof(send_iov));
	recv_header_user = socket_msg_test_map(test, sizeof(recv_header));
	recv_iov_user = socket_msg_test_map(test, sizeof(recv_iov));

	socket_msg_test_copy_to_user(test, send_data, message, sizeof(message));
	socket_msg_test_copy_to_user(
		test, send_address, &destination,
		socket_msg_test_address_length(&destination));
	cmsg = (struct cmsghdr *)control;
	cmsg->cmsg_len = CMSG_LEN(sizeof(int));
	cmsg->cmsg_level = IPPROTO_IP;
	cmsg->cmsg_type = IP_TTL;
	memcpy(CMSG_DATA(cmsg), &first_ttl, sizeof(first_ttl));
	cmsg = (struct cmsghdr *)(control + CMSG_SPACE(sizeof(int)));
	cmsg->cmsg_len = CMSG_LEN(sizeof(int));
	cmsg->cmsg_level = IPPROTO_IP;
	cmsg->cmsg_type = IP_TTL;
	memcpy(CMSG_DATA(cmsg), &second_ttl, sizeof(second_ttl));
	socket_msg_test_copy_to_user(test, send_control, control,
				     CMSG_SPACE(sizeof(int)) * 2);

	send_iov.iov_base = send_data;
	send_iov.iov_len = sizeof(message);
	send_header.msg_name = send_address;
	send_header.msg_namelen = socket_msg_test_address_length(&destination);
	send_header.msg_iov = send_iov_user;
	send_header.msg_iovlen = 1;
	send_header.msg_control = send_control;
	send_header.msg_controllen = CMSG_SPACE(sizeof(int)) * 2;
	socket_msg_test_copy_to_user(test, send_iov_user, &send_iov,
				     sizeof(send_iov));
	socket_msg_test_copy_to_user(test, send_header_user, &send_header,
				     sizeof(send_header));

	error = __sys_sendmsg(sender_fd, send_header_user, 0, true);
	KUNIT_ASSERT_EQ(test, sizeof(message), error);

	recv_iov.iov_base = recv_data;
	recv_iov.iov_len = PAGE_SIZE;
	recv_header.msg_iov = recv_iov_user;
	recv_header.msg_iovlen = 1;
	socket_msg_test_copy_to_user(test, recv_iov_user, &recv_iov,
				     sizeof(recv_iov));
	socket_msg_test_copy_to_user(test, recv_header_user, &recv_header,
				     sizeof(recv_header));
	error = __sys_recvmsg(receiver_fd, recv_header_user, MSG_DONTWAIT,
			      true);
	KUNIT_ASSERT_EQ(test, sizeof(message), error);
	KUNIT_EXPECT_EQ(test, 0, copy_from_user(copy, recv_data, sizeof(copy)));
	KUNIT_EXPECT_MEMEQ(test, message, copy, sizeof(message));
}

static void socket_msg_test_batch(struct kunit *test)
{
	struct mmsghdr send[2] = {};
	struct mmsghdr recv[3] = {};
	struct iovec send_iov[2] = {};
	struct iovec recv_iov[3] = {};
	struct sockaddr_un destination;
	struct socket *receiver;
	struct mmsghdr __user *send_user;
	struct mmsghdr __user *recv_user;
	void __user *send_address;
	void __user *send_iov_user;
	void __user *recv_iov_user;
	void __user *send_data[2];
	void __user *recv_data[3];
	int receiver_fd;
	int sender_fd;
	char copy[3][16] = {};
	int index;
	int error;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	send_user = socket_msg_test_map(test, sizeof(send));
	recv_user = socket_msg_test_map(test, sizeof(recv));
	send_address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	send_iov_user = socket_msg_test_map(test, sizeof(send_iov));
	recv_iov_user = socket_msg_test_map(test, sizeof(recv_iov));
	socket_msg_test_copy_to_user(
		test, send_address, &destination,
		socket_msg_test_address_length(&destination));

	for (index = 0; index < 2; index++) {
		char message[8];

		send_data[index] = socket_msg_test_map(test, PAGE_SIZE);
		scnprintf(message, sizeof(message), "send-%d", index);
		socket_msg_test_copy_to_user(test, send_data[index], message,
					     sizeof(message));
		send_iov[index].iov_base = send_data[index];
		send_iov[index].iov_len = sizeof(message);
		send[index].msg_hdr.msg_name = send_address;
		send[index].msg_hdr.msg_namelen =
			socket_msg_test_address_length(&destination);
		send[index].msg_hdr.msg_iov =
			(struct iovec __user *)send_iov_user + index;
		send[index].msg_hdr.msg_iovlen = 1;
	}
	socket_msg_test_copy_to_user(test, send_iov_user, send_iov,
				     sizeof(send_iov));
	socket_msg_test_copy_to_user(test, send_user, send, sizeof(send));
	error = __sys_sendmmsg(sender_fd, send_user, 2, 0, true);
	KUNIT_ASSERT_EQ_MSG(test, 2, error, "send error=%d", error);
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(send, send_user, sizeof(send)));
	KUNIT_EXPECT_EQ(test, 8, send[0].msg_len);
	KUNIT_EXPECT_EQ(test, 8, send[1].msg_len);

	for (index = 0; index < 3; index++) {
		recv_data[index] = socket_msg_test_map(test, PAGE_SIZE);
		recv_iov[index].iov_base = recv_data[index];
		recv_iov[index].iov_len = sizeof(copy[index]);
		recv[index].msg_hdr.msg_iov =
			(struct iovec __user *)recv_iov_user + index;
		recv[index].msg_hdr.msg_iovlen = 1;
	}
	socket_msg_test_copy_to_user(test, recv_iov_user, recv_iov,
				     sizeof(recv_iov));
	socket_msg_test_copy_to_user(test, recv_user, recv, sizeof(recv));
	error = __sys_recvmmsg(receiver_fd, recv_user, 3, MSG_WAITFORONE, NULL,
			       NULL);
	KUNIT_ASSERT_EQ(test, 2, error);
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(recv, recv_user, sizeof(recv)));
	for (index = 0; index < 2; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				copy_from_user(copy[index], recv_data[index],
					       sizeof(copy[index])));
		KUNIT_EXPECT_EQ(test, 8, recv[index].msg_len);
	}
}

static void socket_msg_test_timeout(struct kunit *test)
{
	struct mmsghdr recv = {};
	struct iovec recv_iov = {};
	struct sockaddr_un destination;
	struct socket *receiver;
	struct mmsghdr __user *recv_user;
	struct __kernel_timespec timeout = {
		.tv_sec = 1,
		.tv_nsec = 0,
	};
	struct __kernel_timespec __user *timeout_user;
	void __user *recv_data;
	void __user *recv_iov_user;
	int receiver_fd;
	int sender_fd;
	int error;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	KUNIT_ASSERT_EQ(
		test, 5,
		socket_msg_test_send_kernel(socket_msg_test_lookup(sender_fd),
					    &destination, "timer", 5));
	recv_user = socket_msg_test_map(test, sizeof(recv));
	recv_iov_user = socket_msg_test_map(test, sizeof(recv_iov));
	timeout_user = socket_msg_test_map(test, sizeof(timeout));
	recv_data = socket_msg_test_map(test, PAGE_SIZE);
	recv_iov.iov_base = recv_data;
	recv_iov.iov_len = PAGE_SIZE;
	recv.msg_hdr.msg_iov = recv_iov_user;
	recv.msg_hdr.msg_iovlen = 1;
	socket_msg_test_copy_to_user(test, recv_iov_user, &recv_iov,
				     sizeof(recv_iov));
	socket_msg_test_copy_to_user(test, recv_user, &recv, sizeof(recv));
	socket_msg_test_copy_to_user(test, timeout_user, &timeout,
				     sizeof(timeout));
	error = __sys_recvmmsg(receiver_fd, recv_user, 1, 0, timeout_user,
			       NULL);
	KUNIT_EXPECT_EQ(test, 1, error);
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&recv, recv_user, sizeof(recv)));
	KUNIT_EXPECT_EQ(test, 5, recv.msg_len);
}

#if defined(CONFIG_COMPAT) && defined(CONFIG_X86_64)
static void socket_msg_test_compat(struct kunit *test)
{
	static const char message[] = "compat-message";
	struct sockaddr_un destination;
	struct compat_msghdr send_header = {};
	struct compat_msghdr recv_header = {};
	struct compat_iovec send_iov = {};
	struct compat_iovec recv_iov = {};
	struct socket *receiver;
	unsigned long base;
	void __user *address;
	void __user *returned_address;
	void __user *send_data;
	void __user *recv_data;
	void __user *send_header_user;
	void __user *recv_header_user;
	void __user *send_iov_user;
	void __user *recv_iov_user;
	int receiver_fd;
	int sender_fd;
	unsigned int saved_status;
	char copy[sizeof(message)] = {};
	int recv_error;
	int send_error;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	base = kunit_vm_mmap(test, NULL, 0x10000000, PAGE_SIZE,
			     PROT_READ | PROT_WRITE,
			     MAP_ANONYMOUS | MAP_PRIVATE | MAP_FIXED_NOREPLACE,
			     0);
	KUNIT_ASSERT_EQ(test, 0x10000000, base);
	address = (void __user *)base;
	returned_address = (void __user *)(base + 0x100);
	send_data = (void __user *)(base + 0x200);
	recv_data = (void __user *)(base + 0x300);
	send_header_user = (void __user *)(base + 0x400);
	recv_header_user = (void __user *)(base + 0x500);
	send_iov_user = (void __user *)(base + 0x600);
	recv_iov_user = (void __user *)(base + 0x620);

	socket_msg_test_copy_to_user(
		test, address, &destination,
		socket_msg_test_address_length(&destination));
	socket_msg_test_copy_to_user(test, send_data, message, sizeof(message));
	send_iov.iov_base = (compat_uptr_t)(uintptr_t)send_data;
	send_iov.iov_len = sizeof(message);
	recv_iov.iov_base = (compat_uptr_t)(uintptr_t)recv_data;
	recv_iov.iov_len = PAGE_SIZE;
	send_header.msg_name = (compat_uptr_t)(uintptr_t)address;
	send_header.msg_namelen = socket_msg_test_address_length(&destination);
	send_header.msg_iov = (compat_uptr_t)(uintptr_t)send_iov_user;
	send_header.msg_iovlen = 1;
	recv_header.msg_name = (compat_uptr_t)(uintptr_t)returned_address;
	recv_header.msg_namelen = sizeof(struct sockaddr_un);
	recv_header.msg_iov = (compat_uptr_t)(uintptr_t)recv_iov_user;
	recv_header.msg_iovlen = 1;
	socket_msg_test_copy_to_user(test, send_iov_user, &send_iov,
				     sizeof(send_iov));
	socket_msg_test_copy_to_user(test, recv_iov_user, &recv_iov,
				     sizeof(recv_iov));
	socket_msg_test_copy_to_user(test, send_header_user, &send_header,
				     sizeof(send_header));
	socket_msg_test_copy_to_user(test, recv_header_user, &recv_header,
				     sizeof(recv_header));

	saved_status = current_thread_info()->status;
	current_thread_info()->status |= TS_COMPAT;
	send_error = __sys_sendmsg(
		sender_fd, (struct user_msghdr __user *)send_header_user,
		MSG_CMSG_COMPAT, false);
	recv_error = __sys_recvmsg(
		receiver_fd, (struct user_msghdr __user *)recv_header_user,
		MSG_CMSG_COMPAT | MSG_DONTWAIT, false);
	current_thread_info()->status = saved_status;
	KUNIT_ASSERT_EQ(test, sizeof(message), send_error);
	KUNIT_ASSERT_EQ(test, sizeof(message), recv_error);
	KUNIT_EXPECT_EQ(test, 0, copy_from_user(copy, recv_data, sizeof(copy)));
	KUNIT_EXPECT_MEMEQ(test, message, copy, sizeof(message));
}
#endif

static int socket_msg_test_worker(void *data)
{
	struct socket_msg_test_worker *worker = data;
	int index;

	for (index = 0; index < SOCKET_MSG_TEST_CYCLES; index++) {
		int error;

		error = socket_msg_test_send_kernel(
			socket_msg_test_lookup(worker->sender_fd),
			&worker->destination, "concurrent", 11);
		if (error != 11) {
			atomic_add(4 + (-error), &worker->errors);
			continue;
		}
		{
			char received[11];

			error = socket_msg_test_recv_kernel(
				worker->receiver, received, sizeof(received));
			if (error != 11 || memcmp(received, "concurrent", 11))
				atomic_add(64 + (error < 0 ? -error : 0),
					   &worker->errors);
		}
	}
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_interruptible(HZ / 10);
	return 0;
}

static void socket_msg_test_concurrent(struct kunit *test)
{
	struct socket_msg_test_worker workers[SOCKET_MSG_TEST_WORKERS] = {};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		socket_msg_test_pair(test, &workers[index].receiver_fd,
				     &workers[index].sender_fd,
				     &workers[index].receiver,
				     &workers[index].destination);
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].task = kthread_run(socket_msg_test_worker,
						  &workers[index],
						  "socket-msg-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers[index].task));
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done,
						SOCKET_MSG_TEST_TIMEOUT));
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!IS_ERR_OR_NULL(workers[index].task))
			kthread_stop(workers[index].task);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
}

#if defined(CONFIG_RUST_SOCKET_SENDMSG_RECVMSG) && \
	defined(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)
static int socket_msg_test_failure_kernel_send(struct kunit *test,
					       unsigned int stage)
{
	struct sockaddr_un destination;
	struct msghdr msg = {};
	struct kvec vec = {
		.iov_base = (void *)"failure",
		.iov_len = 7,
	};
	struct socket *receiver;
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	msg.msg_name = &destination;
	msg.msg_namelen = socket_msg_test_address_length(&destination);
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return kernel_sendmsg(socket_msg_test_lookup(sender_fd), &msg, &vec, 1,
			      7);
}

static int socket_msg_test_failure_kernel_recv(struct kunit *test,
					       unsigned int stage)
{
	struct sockaddr_un destination;
	struct msghdr msg = {};
	struct kvec vec = {
		.iov_base = (void *)"failure",
		.iov_len = 7,
	};
	struct socket *receiver;
	char received[8] = {};
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	KUNIT_ASSERT_EQ(
		test, 7,
		socket_msg_test_send_kernel(socket_msg_test_lookup(sender_fd),
					    &destination, "failure", 7));
	vec.iov_base = received;
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return kernel_recvmsg(receiver, &msg, &vec, 1, 8, MSG_DONTWAIT);
}

static int socket_msg_test_failure_sendto(struct kunit *test,
					  unsigned int stage)
{
	struct sockaddr_un destination;
	struct socket *receiver;
	void __user *buffer;
	void __user *user_address;
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	buffer = socket_msg_test_map(test, PAGE_SIZE);
	user_address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	socket_msg_test_copy_to_user(test, buffer, "failure", 8);
	socket_msg_test_copy_to_user(
		test, user_address, &destination,
		socket_msg_test_address_length(&destination));
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return __sys_sendto(sender_fd, buffer, 8, 0,
			    (struct sockaddr __user *)user_address,
			    socket_msg_test_address_length(&destination));
}

static int socket_msg_test_failure_recvfrom(struct kunit *test,
					    unsigned int stage)
{
	struct sockaddr_un destination;
	struct socket *receiver;
	void __user *buffer;
	void __user *user_address;
	void __user *user_length;
	int address_length = sizeof(struct sockaddr_un);
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	KUNIT_ASSERT_EQ(
		test, 8,
		socket_msg_test_send_kernel(socket_msg_test_lookup(sender_fd),
					    &destination, "failure", 8));
	buffer = socket_msg_test_map(test, PAGE_SIZE);
	user_address = socket_msg_test_map(test, sizeof(struct sockaddr_un));
	user_length = socket_msg_test_map(test, sizeof(address_length));
	socket_msg_test_copy_to_user(test, user_length, &address_length,
				     sizeof(address_length));
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return __sys_recvfrom(receiver_fd, buffer, PAGE_SIZE, MSG_DONTWAIT,
			      (struct sockaddr __user *)user_address,
			      (int __user *)user_length);
}

static int socket_msg_test_failure_sendmsg(struct kunit *test,
					   unsigned int stage)
{
	struct sockaddr_un destination;
	struct socket *receiver;
	struct user_msghdr header = {};
	struct iovec iov = {};
	void __user *address;
	void __user *data;
	void __user *header_user;
	void __user *iov_user;
	void __user *control_user = NULL;
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	data = socket_msg_test_map(test, PAGE_SIZE);
	header_user = socket_msg_test_map(test, sizeof(header));
	iov_user = socket_msg_test_map(test, sizeof(iov));
	socket_msg_test_copy_to_user(
		test, address, &destination,
		socket_msg_test_address_length(&destination));
	socket_msg_test_copy_to_user(test, data, "failure", 8);
	iov.iov_base = data;
	iov.iov_len = 8;
	header.msg_name = address;
	header.msg_namelen = socket_msg_test_address_length(&destination);
	header.msg_iov = iov_user;
	header.msg_iovlen = 1;
	if (stage >= RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_ENTRY &&
	    stage <= RUST_SOCKET_SENDTEST_SENDMSG_CONTROL_PUBLISH) {
		control_user = socket_msg_test_map(test, 64);
		socket_msg_test_copy_to_user(test, control_user,
					     (void *)"control", 8);
		header.msg_control = control_user;
		header.msg_controllen = 64;
	}
	socket_msg_test_copy_to_user(test, iov_user, &iov, sizeof(iov));
	socket_msg_test_copy_to_user(test, header_user, &header,
				     sizeof(header));
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	if (stage == RUST_SOCKET_SENDTEST_SENDMSG_SOCK_ENTRY) {
		struct msghdr msg = {};

		return __sys_sendmsg_sock(socket_msg_test_lookup(sender_fd),
					  &msg, 0);
	}
	return __sys_sendmsg(sender_fd, header_user, 0, true);
}

static int socket_msg_test_failure_sendmmsg(struct kunit *test,
					    unsigned int stage)
{
	struct mmsghdr messages[2] = {};
	struct iovec iovs[2] = {};
	struct sockaddr_un destination;
	struct socket *receiver;
	void __user *address;
	void __user *data;
	void __user *messages_user;
	void __user *iovs_user;
	int receiver_fd;
	int sender_fd;
	int index;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	address = socket_msg_test_map(
		test, socket_msg_test_address_length(&destination));
	data = socket_msg_test_map(test, PAGE_SIZE);
	messages_user = socket_msg_test_map(test, sizeof(messages));
	iovs_user = socket_msg_test_map(test, sizeof(iovs));
	socket_msg_test_copy_to_user(
		test, address, &destination,
		socket_msg_test_address_length(&destination));
	socket_msg_test_copy_to_user(test, data, "failure", 8);
	for (index = 0; index < 2; index++) {
		iovs[index].iov_base = data;
		iovs[index].iov_len = 8;
		messages[index].msg_hdr.msg_name = address;
		messages[index].msg_hdr.msg_namelen =
			socket_msg_test_address_length(&destination);
		messages[index].msg_hdr.msg_iov =
			(struct iovec __user *)iovs_user + index;
		messages[index].msg_hdr.msg_iovlen = 1;
	}
	socket_msg_test_copy_to_user(test, iovs_user, iovs, sizeof(iovs));
	socket_msg_test_copy_to_user(test, messages_user, messages,
				     sizeof(messages));
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return __sys_sendmmsg(sender_fd, messages_user, 2, 0, true);
}

static int socket_msg_test_failure_recvmsg(struct kunit *test,
					   unsigned int stage)
{
	struct sockaddr_un destination;
	struct socket *receiver;
	struct user_msghdr header = {};
	struct iovec iov = {};
	void __user *address;
	void __user *data;
	void __user *header_user;
	void __user *iov_user;
	int receiver_fd;
	int sender_fd;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	if (stage != RUST_SOCKET_SENDTEST_RECVMSG_SOCK_ENTRY) {
		KUNIT_ASSERT_EQ(test, 8,
				socket_msg_test_send_kernel(
					socket_msg_test_lookup(sender_fd),
					&destination, "failure", 8));
	}
	address = socket_msg_test_map(test, sizeof(struct sockaddr_un));
	data = socket_msg_test_map(test, PAGE_SIZE);
	header_user = socket_msg_test_map(test, sizeof(header));
	iov_user = socket_msg_test_map(test, sizeof(iov));
	iov.iov_base = data;
	iov.iov_len = PAGE_SIZE;
	header.msg_name = address;
	header.msg_namelen = sizeof(struct sockaddr_un);
	header.msg_iov = iov_user;
	header.msg_iovlen = 1;
	socket_msg_test_copy_to_user(test, iov_user, &iov, sizeof(iov));
	socket_msg_test_copy_to_user(test, header_user, &header,
				     sizeof(header));
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	if (stage == RUST_SOCKET_SENDTEST_RECVMSG_SOCK_ENTRY) {
		struct msghdr msg = {};

		return __sys_recvmsg_sock(receiver, &msg, header_user,
					  (struct sockaddr __user *)address,
					  MSG_DONTWAIT);
	}
	return __sys_recvmsg(receiver_fd, header_user, MSG_DONTWAIT, true);
}

static int socket_msg_test_failure_recvmmsg(struct kunit *test,
					    unsigned int stage)
{
	struct mmsghdr messages[2] = {};
	struct iovec iovs[2] = {};
	struct sockaddr_un destination;
	struct socket *receiver;
	struct __kernel_timespec timeout = {
		.tv_sec = 1,
	};
	struct __kernel_timespec __user *timeout_user = NULL;
	void __user *address[2];
	void __user *data;
	void __user *messages_user;
	void __user *iovs_user;
	int receiver_fd;
	int sender_fd;
	int vlen = 1;
	int index;

	socket_msg_test_pair(test, &receiver_fd, &sender_fd, &receiver,
			     &destination);
	if (stage == RUST_SOCKET_SENDTEST_RECVMSG_NOSEC) {
		vlen = 2;
		KUNIT_ASSERT_EQ(test, 8,
				socket_msg_test_send_kernel(
					socket_msg_test_lookup(sender_fd),
					&destination, "failure1", 8));
		KUNIT_ASSERT_EQ(test, 8,
				socket_msg_test_send_kernel(
					socket_msg_test_lookup(sender_fd),
					&destination, "failure2", 8));
	} else {
		KUNIT_ASSERT_EQ(test, 8,
				socket_msg_test_send_kernel(
					socket_msg_test_lookup(sender_fd),
					&destination, "failure", 8));
	}
	messages_user = socket_msg_test_map(test, sizeof(messages));
	iovs_user = socket_msg_test_map(test, sizeof(iovs));
	data = socket_msg_test_map(test, PAGE_SIZE);
	for (index = 0; index < 2; index++) {
		address[index] =
			socket_msg_test_map(test, sizeof(struct sockaddr_un));
		iovs[index].iov_base = data;
		iovs[index].iov_len = PAGE_SIZE;
		messages[index].msg_hdr.msg_name = address[index];
		messages[index].msg_hdr.msg_namelen =
			sizeof(struct sockaddr_un);
		messages[index].msg_hdr.msg_iov =
			(struct iovec __user *)iovs_user + index;
		messages[index].msg_hdr.msg_iovlen = 1;
	}
	if (stage == RUST_SOCKET_SENDTEST_RECVMMSG_STORE_ERROR) {
		/* The second entry fails after the first result is committed. */
		messages[1].msg_hdr.msg_iov = (void __user *)1;
		vlen = 2;
	}
	socket_msg_test_copy_to_user(test, iovs_user, iovs, sizeof(iovs));
	socket_msg_test_copy_to_user(test, messages_user, messages,
				     sizeof(messages));
	if (stage == RUST_SOCKET_SENDTEST_RECVMMSG_GET_TIMEOUT ||
	    stage == RUST_SOCKET_SENDTEST_RECVMMSG_PUT_TIMEOUT ||
	    stage == RUST_SOCKET_SENDTEST_RECVMMSG_TIMEOUT) {
		timeout_user = socket_msg_test_map(test, sizeof(timeout));
		socket_msg_test_copy_to_user(test, timeout_user, &timeout,
					     sizeof(timeout));
	}
	rust_socket_sendmsg_recvmsg_test_fail_next(stage);
	return __sys_recvmmsg(receiver_fd, messages_user, vlen, MSG_DONTWAIT,
			      timeout_user, NULL);
}

static void socket_msg_test_failure_injection(struct kunit *test)
{
	unsigned int stage;

	for (stage = 0; stage < RUST_SOCKET_SENDTEST_STAGE_COUNT; stage++) {
		rust_socket_sendmsg_recvmsg_test_reset();
		if (stage <= RUST_SOCKET_SENDTEST_KERNEL_SEND_INIT)
			socket_msg_test_failure_kernel_send(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_KERNEL_RECV_INIT)
			socket_msg_test_failure_kernel_recv(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_SENDTO_DISPATCH)
			socket_msg_test_failure_sendto(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_RECVFROM_ADDRESS)
			socket_msg_test_failure_recvfrom(test, stage);
		else if (stage == RUST_SOCKET_SENDTEST_SENDMSG_DUPLICATE ||
			 stage == RUST_SOCKET_SENDTEST_SENDMSG_NOSEC ||
			 stage == RUST_SOCKET_SENDTEST_SENDMSG_RECORD_ADDRESS)
			socket_msg_test_failure_sendmmsg(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_SENDMSG_IOV_CLEANUP ||
			 stage == RUST_SOCKET_SENDTEST_SENDMSG_SOCK_ENTRY)
			socket_msg_test_failure_sendmsg(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_SENDMMSG_COND_RESCHED)
			socket_msg_test_failure_sendmmsg(test, stage);
		else if (stage == RUST_SOCKET_SENDTEST_RECVMSG_NOSEC)
			socket_msg_test_failure_recvmmsg(test, stage);
		else if (stage <= RUST_SOCKET_SENDTEST_RECVMSG_SOCK_ENTRY)
			socket_msg_test_failure_recvmsg(test, stage);
		else
			socket_msg_test_failure_recvmmsg(test, stage);
		KUNIT_EXPECT_GT_MSG(
			test, rust_socket_sendmsg_recvmsg_test_count(stage), 0,
			"stage=%u was not reached", stage);
		KUNIT_EXPECT_EQ_MSG(
			test, 1,
			rust_socket_sendmsg_recvmsg_test_failure_count(),
			"stage=%u", stage);
		rust_socket_sendmsg_recvmsg_test_reset();
	}
}
#endif

static struct kunit_case socket_msg_test_cases[] = {
	KUNIT_CASE(socket_msg_test_kernel_messages),
	KUNIT_CASE(socket_msg_test_user_sendto),
	KUNIT_CASE(socket_msg_test_user_messages),
	KUNIT_CASE(socket_msg_test_batch),
	KUNIT_CASE(socket_msg_test_timeout),
#if defined(CONFIG_COMPAT) && defined(CONFIG_X86_64)
	KUNIT_CASE(socket_msg_test_compat),
#endif
	KUNIT_CASE(socket_msg_test_concurrent),
#if defined(CONFIG_RUST_SOCKET_SENDMSG_RECVMSG) && \
	defined(CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST)
	KUNIT_CASE(socket_msg_test_failure_injection),
#endif
	{}
};

static int socket_msg_test_suite_init(struct kunit *test)
{
	int error;

	rtnl_lock();
	error = dev_open(init_net.loopback_dev, NULL);
	rtnl_unlock();
	return error;
}

static struct kunit_suite socket_msg_test_suite = {
	.name = "socket_sendmsg_recvmsg",
	.init = socket_msg_test_suite_init,
	.test_cases = socket_msg_test_cases,
};

kunit_test_suite(socket_msg_test_suite);

MODULE_DESCRIPTION("KUnit tests for socket send and receive message state");
MODULE_LICENSE("GPL");
