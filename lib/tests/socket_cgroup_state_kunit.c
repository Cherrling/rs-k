// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/file.h>
#include <linux/file-lifecycle-rust.h>
#include <linux/fs.h>
#include <linux/gfp.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/net.h>
#include <linux/sched.h>
#include <linux/socket-cgroup-state-rust.h>
#include <linux/types.h>
#include <net/cls_cgroup.h>
#include <net/net_namespace.h>
#include <net/netprio_cgroup.h>
#include <net/sock.h>

#define SOCKET_CGROUP_TEST_WORKERS 4
#define SOCKET_CGROUP_TEST_ROUNDS 64
#define SOCKET_CGROUP_TEST_TIMEOUT (5 * HZ)

struct socket_cgroup_test_file {
	struct socket *sock;
	struct file *file;
};

struct socket_cgroup_test_worker {
	struct completion done;
	atomic_t failures;
};

static struct proto socket_cgroup_test_proto = {
	.obj_size = sizeof(struct sock),
};

static const struct file_operations socket_cgroup_test_fops;

static void socket_cgroup_test_fput(void *data)
{
	struct file *file = data;

	if (!IS_ERR_OR_NULL(file))
		fput_close_sync(file);
}

static int socket_cgroup_test_file_new(struct kunit *test,
				       struct socket_cgroup_test_file *fixture)
{
	int error;

	error = sock_create_kern(&init_net, AF_INET, SOCK_DGRAM, 0,
				 &fixture->sock);
	if (error)
		return error;

	fixture->file = sock_alloc_file(fixture->sock, O_NONBLOCK,
					"socket-cgroup-test");
	if (IS_ERR(fixture->file)) {
		error = PTR_ERR(fixture->file);
		fixture->file = NULL;
		return error;
	}

	return kunit_add_action_or_reset(test, socket_cgroup_test_fput,
					 fixture->file);
}

static noinline_for_stack void
socket_cgroup_test_set_poison(struct sock_cgroup_data *skcd, u16 netprio,
			      u32 classid)
{
	WRITE_ONCE(skcd->prioidx, netprio ^ 0xffff);
	WRITE_ONCE(skcd->classid, classid ^ 0xffffffffU);
}

static noinline_for_stack u16 socket_cgroup_test_expected_netprio(void)
{
	return (u16)task_netprioidx(current);
}

static noinline_for_stack u32 socket_cgroup_test_expected_classid(void)
{
	return task_cls_classid(current);
}

static noinline_for_stack void
socket_cgroup_test_alloc_clone_free(struct kunit *test)
{
	struct sock_cgroup_data skcd = {};
	struct sock_cgroup_data clone;
	struct cgroup *cgroup;

	cgroup_sk_alloc(&skcd);
	cgroup = sock_cgroup_ptr(&skcd);
	KUNIT_ASSERT_NOT_NULL(test, cgroup);

	clone = skcd;
	cgroup_sk_clone(&clone);
	KUNIT_EXPECT_PTR_EQ(test, cgroup, sock_cgroup_ptr(&clone));
	cgroup_sk_free(&clone);
	cgroup_sk_free(&skcd);
}

static noinline_for_stack void
socket_cgroup_test_receive_updates(struct kunit *test)
{
	struct socket_cgroup_test_file fixture = {};
	struct sock_cgroup_data *skcd;
	struct file *file;
	u16 netprio;
	u32 classid;
	int i;

	KUNIT_ASSERT_EQ(test, 0, socket_cgroup_test_file_new(test, &fixture));
	KUNIT_ASSERT_NOT_NULL(test, fixture.sock);
	KUNIT_ASSERT_NOT_NULL(test, fixture.sock->sk);
	skcd = &fixture.sock->sk->sk_cgrp_data;
	netprio = socket_cgroup_test_expected_netprio();
	classid = socket_cgroup_test_expected_classid();

	for (i = 0; i < SOCKET_CGROUP_TEST_ROUNDS; i++) {
		socket_cgroup_test_set_poison(skcd, netprio, classid);
		__receive_sock(fixture.file);
		KUNIT_EXPECT_EQ(test, netprio, sock_cgroup_prioidx(skcd));
		KUNIT_EXPECT_EQ(test, classid, sock_cgroup_classid(skcd));
	}

	file = anon_inode_getfile("[socket-cgroup-noop]",
				  &socket_cgroup_test_fops, NULL, O_RDONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	__receive_sock(file);
	fput_close_sync(file);
	KUNIT_EXPECT_EQ(test, netprio, sock_cgroup_prioidx(skcd));
	KUNIT_EXPECT_EQ(test, classid, sock_cgroup_classid(skcd));
}

static noinline_for_stack void
socket_cgroup_test_kernel_alloc_fields(struct kunit *test)
{
	struct sock *sk;
	struct sock_cgroup_data *skcd;

	sk = sk_alloc(&init_net, AF_INET, GFP_KERNEL, &socket_cgroup_test_proto,
		      1);
	KUNIT_ASSERT_NOT_NULL(test, sk);
	sock_init_data_uid(NULL, sk, KUIDT_INIT(0));
	skcd = &sk->sk_cgrp_data;

	KUNIT_EXPECT_NOT_NULL(test, sock_cgroup_ptr(skcd));
	KUNIT_EXPECT_EQ(test, socket_cgroup_test_expected_netprio(),
			sock_cgroup_prioidx(skcd));
	KUNIT_EXPECT_EQ(test, socket_cgroup_test_expected_classid(),
			sock_cgroup_classid(skcd));
	sock_put(sk);
}

static int socket_cgroup_test_worker(void *data)
{
	struct socket_cgroup_test_worker *worker = data;
	int i;

	for (i = 0; i < SOCKET_CGROUP_TEST_ROUNDS; i++) {
		struct sock_cgroup_data skcd = {};
		struct sock_cgroup_data clone;
		struct cgroup *cgroup;

		cgroup_sk_alloc(&skcd);
		cgroup = sock_cgroup_ptr(&skcd);
		if (!cgroup) {
			atomic_inc(&worker->failures);
			continue;
		}
		clone = skcd;
		cgroup_sk_clone(&clone);
		if (sock_cgroup_ptr(&clone) != cgroup)
			atomic_inc(&worker->failures);
		cgroup_sk_free(&clone);
		cgroup_sk_free(&skcd);
	}

	complete(&worker->done);
	return 0;
}

static noinline_for_stack void socket_cgroup_test_concurrent(struct kunit *test)
{
	struct socket_cgroup_test_worker *workers;
	struct task_struct **tasks;
	int i;

	workers = kunit_kzalloc(test,
				sizeof(*workers) * SOCKET_CGROUP_TEST_WORKERS,
				GFP_KERNEL);
	tasks = kunit_kzalloc(test, sizeof(*tasks) * SOCKET_CGROUP_TEST_WORKERS,
			      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	KUNIT_ASSERT_NOT_NULL(test, tasks);

	for (i = 0; i < SOCKET_CGROUP_TEST_WORKERS; i++) {
		init_completion(&workers[i].done);
		atomic_set(&workers[i].failures, 0);
		tasks[i] = kthread_run(socket_cgroup_test_worker, &workers[i],
				       "socket-cgroup-worker");
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[i]));
	}

	for (i = 0; i < SOCKET_CGROUP_TEST_WORKERS; i++) {
		KUNIT_EXPECT_NE(test, 0,
				wait_for_completion_timeout(
					&workers[i].done,
					SOCKET_CGROUP_TEST_TIMEOUT));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[i].failures));
	}
}

#if defined(CONFIG_RUST_SOCKET_CGROUP_STATE) && \
	defined(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)

static noinline_for_stack void
socket_cgroup_test_prepare_source(struct sock_cgroup_data *skcd)
{
	memset(skcd, 0, sizeof(*skcd));
	cgroup_sk_alloc(skcd);
}

static noinline_for_stack int
socket_cgroup_test_check_trace(struct kunit *test, const u32 *expected,
			       unsigned int count)
{
	unsigned int i;

	KUNIT_EXPECT_EQ(test, count, rust_socket_cgroup_test_trace_count());
	for (i = 0; i < count; i++)
		KUNIT_EXPECT_EQ(test, expected[i],
				rust_socket_cgroup_test_trace_at(i));
	return rust_socket_cgroup_test_trace_count() == count;
}

static noinline_for_stack void
socket_cgroup_test_native_entries(struct kunit *test)
{
	struct socket_cgroup_test_file fixture = {};
	struct sock_cgroup_data skcd = {};
	struct sock_cgroup_data clone;
	u32 entry;

	KUNIT_ASSERT_EQ(test, 0, socket_cgroup_test_file_new(test, &fixture));
	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);

	cgroup_sk_alloc(&skcd);
	clone = skcd;
	cgroup_sk_clone(&clone);
	cgroup_sk_free(&clone);
	__receive_sock(fixture.file);
	rust_socket_cgroup_test_capture(false);

	for (entry = 1; entry <= RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_EQ(test, 1,
				rust_socket_cgroup_test_count(
					entry,
					RUST_SOCKET_CGROUP_TEST_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(
			test, 1,
			rust_socket_cgroup_test_count(
				entry, RUST_SOCKET_CGROUP_TEST_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(
			test, 1,
			rust_socket_cgroup_test_count(
				entry, RUST_SOCKET_CGROUP_TEST_STAGE_COMPLETE));
	}
	cgroup_sk_free(&skcd);
}

static noinline_for_stack void socket_cgroup_test_native_fail_one(
	struct kunit *test, struct socket_cgroup_test_file *fixture,
	struct sock_cgroup_data *clone_source,
	struct sock_cgroup_data *free_source, u32 entry)
{
	struct sock_cgroup_data skcd = {};
	struct sock_cgroup_data clone;
	u16 netprio = socket_cgroup_test_expected_netprio();
	u32 classid = socket_cgroup_test_expected_classid();

	switch (entry) {
	case RUST_SOCKET_CGROUP_TEST_ENTRY_ALLOC:
		cgroup_sk_alloc(&skcd);
		KUNIT_EXPECT_NULL(test, sock_cgroup_ptr(&skcd));
		break;
	case RUST_SOCKET_CGROUP_TEST_ENTRY_CLONE:
		clone = *clone_source;
		cgroup_sk_clone(&clone);
		memset(&clone, 0, sizeof(clone));
		break;
	case RUST_SOCKET_CGROUP_TEST_ENTRY_FREE:
		cgroup_sk_free(free_source);
		break;
	case RUST_SOCKET_CGROUP_TEST_ENTRY_RECEIVE:
		socket_cgroup_test_set_poison(&fixture->sock->sk->sk_cgrp_data,
					      netprio, classid);
		__receive_sock(fixture->file);
		KUNIT_EXPECT_EQ(
			test, (u16)(netprio ^ 0xffff),
			sock_cgroup_prioidx(&fixture->sock->sk->sk_cgrp_data));
		KUNIT_EXPECT_EQ(
			test, classid ^ 0xffffffffU,
			sock_cgroup_classid(&fixture->sock->sk->sk_cgrp_data));
		break;
	}
}

static noinline_for_stack void
socket_cgroup_test_native_failures(struct kunit *test)
{
	struct socket_cgroup_test_file fixture = {};
	struct sock_cgroup_data clone_sources[2] = {};
	struct sock_cgroup_data free_sources[2] = {};
	u32 stages[] = {
		RUST_SOCKET_CGROUP_TEST_STAGE_ENTRY,
		RUST_SOCKET_CGROUP_TEST_STAGE_PROGRESS,
	};
	u32 stage, entry;
	int i;

	KUNIT_ASSERT_EQ(test, 0, socket_cgroup_test_file_new(test, &fixture));
	for (i = 0; i < ARRAY_SIZE(clone_sources); i++) {
		socket_cgroup_test_prepare_source(&clone_sources[i]);
		KUNIT_ASSERT_NOT_NULL(test, sock_cgroup_ptr(&clone_sources[i]));
	}
	for (i = 0; i < ARRAY_SIZE(free_sources); i++) {
		socket_cgroup_test_prepare_source(&free_sources[i]);
		KUNIT_ASSERT_NOT_NULL(test, sock_cgroup_ptr(&free_sources[i]));
	}

	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);
	for (stage = 0; stage < ARRAY_SIZE(stages); stage++) {
		for (entry = 1; entry <= RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT;
		     entry++) {
			rust_socket_cgroup_test_fail_next(entry, stages[stage]);
			socket_cgroup_test_native_fail_one(
				test, &fixture, &clone_sources[stage],
				&free_sources[stage], entry);
		}
	}
	rust_socket_cgroup_test_capture(false);

	KUNIT_EXPECT_EQ(
		test, RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT * ARRAY_SIZE(stages),
		rust_socket_cgroup_test_failure_count());
	for (entry = 1; entry <= RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_EQ(
			test, 0,
			rust_socket_cgroup_test_count(
				entry, RUST_SOCKET_CGROUP_TEST_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(
			test, 2,
			rust_socket_cgroup_test_count(
				entry, RUST_SOCKET_CGROUP_TEST_STAGE_ROLLBACK));
	}

	for (i = 0; i < ARRAY_SIZE(clone_sources); i++)
		cgroup_sk_free(&clone_sources[i]);
	for (i = 0; i < ARRAY_SIZE(free_sources); i++)
		cgroup_sk_free(&free_sources[i]);
}

static noinline_for_stack void
socket_cgroup_test_native_reference_trace(struct kunit *test)
{
	static const u32 alloc_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CURRENT_CGROUP,
		RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_TRYGET,
		RUST_SOCKET_CGROUP_TEST_TRACE_PUBLISH_CGROUP,
		RUST_SOCKET_CGROUP_TEST_TRACE_BPF_GET,
		RUST_SOCKET_CGROUP_TEST_TRACE_RCU_UNLOCK,
	};
	static const u32 clone_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PTR,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLONE_CGROUP_GET,
		RUST_SOCKET_CGROUP_TEST_TRACE_BPF_GET,
	};
	static const u32 free_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PTR,
		RUST_SOCKET_CGROUP_TEST_TRACE_BPF_PUT,
		RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PUT,
	};
	struct sock_cgroup_data skcd = {};
	struct sock_cgroup_data clone;

	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);
	cgroup_sk_alloc(&skcd);
	rust_socket_cgroup_test_capture(false);
	socket_cgroup_test_check_trace(test, alloc_trace,
				       ARRAY_SIZE(alloc_trace));

	clone = skcd;
	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);
	cgroup_sk_clone(&clone);
	rust_socket_cgroup_test_capture(false);
	socket_cgroup_test_check_trace(test, clone_trace,
				       ARRAY_SIZE(clone_trace));

	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);
	cgroup_sk_free(&clone);
	rust_socket_cgroup_test_capture(false);
	socket_cgroup_test_check_trace(test, free_trace,
				       ARRAY_SIZE(free_trace));
	cgroup_sk_free(&skcd);
}

static noinline_for_stack void
socket_cgroup_test_native_interrupt_and_receive(struct kunit *test)
{
	static const u32 interrupt_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_DEFAULT_ROOT,
		RUST_SOCKET_CGROUP_TEST_TRACE_GET_CGROUP,
		RUST_SOCKET_CGROUP_TEST_TRACE_PUBLISH_CGROUP,
		RUST_SOCKET_CGROUP_TEST_TRACE_BPF_GET,
		RUST_SOCKET_CGROUP_TEST_TRACE_RCU_UNLOCK,
	};
	static const u32 receive_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_FROM_FILE,
		RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_DATA,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_LOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_READ,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_UNLOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_WRITE,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_LOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_READ,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_UNLOCK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_WRITE,
	};
	static const u32 interrupt_receive_trace[] = {
		RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_FROM_FILE,
		RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_DATA,
		RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_INTERRUPT_CHECK,
		RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_WRITE,
	};
	struct socket_cgroup_test_file fixture = {};
	struct sock_cgroup_data *skcd;
	struct sock_cgroup_data skcd_interrupt = {};
	u16 netprio = socket_cgroup_test_expected_netprio();
	u32 classid = socket_cgroup_test_expected_classid();

	KUNIT_ASSERT_EQ(test, 0, socket_cgroup_test_file_new(test, &fixture));
	skcd = &fixture.sock->sk->sk_cgrp_data;
	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_in_interrupt(true);
	rust_socket_cgroup_test_capture(true);
	cgroup_sk_alloc(&skcd_interrupt);
	rust_socket_cgroup_test_capture(false);
	KUNIT_EXPECT_PTR_EQ(test, rust_helper_socket_cgroup_default_root(),
			    sock_cgroup_ptr(&skcd_interrupt));
	socket_cgroup_test_check_trace(test, interrupt_trace,
				       ARRAY_SIZE(interrupt_trace));
	rust_socket_cgroup_test_in_interrupt(false);
	cgroup_sk_free(&skcd_interrupt);

	socket_cgroup_test_set_poison(skcd, netprio, classid);
	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_capture(true);
	__receive_sock(fixture.file);
	rust_socket_cgroup_test_capture(false);
	KUNIT_EXPECT_EQ(test, netprio, sock_cgroup_prioidx(skcd));
	KUNIT_EXPECT_EQ(test, classid, sock_cgroup_classid(skcd));
	socket_cgroup_test_check_trace(test, receive_trace,
				       ARRAY_SIZE(receive_trace));

	socket_cgroup_test_set_poison(skcd, netprio, classid);
	rust_socket_cgroup_test_reset();
	rust_socket_cgroup_test_scope(true);
	rust_socket_cgroup_test_in_interrupt(true);
	rust_socket_cgroup_test_capture(true);
	__receive_sock(fixture.file);
	rust_socket_cgroup_test_capture(false);
	KUNIT_EXPECT_EQ(test, (u16)(netprio ^ 0xffff),
			sock_cgroup_prioidx(skcd));
	KUNIT_EXPECT_EQ(test, 0U, sock_cgroup_classid(skcd));
	socket_cgroup_test_check_trace(test, interrupt_receive_trace,
				       ARRAY_SIZE(interrupt_receive_trace));
	rust_socket_cgroup_test_in_interrupt(false);
}

#endif

static struct kunit_case socket_cgroup_test_cases[] = {
	KUNIT_CASE(socket_cgroup_test_alloc_clone_free),
	KUNIT_CASE(socket_cgroup_test_receive_updates),
	KUNIT_CASE(socket_cgroup_test_kernel_alloc_fields),
	KUNIT_CASE(socket_cgroup_test_concurrent),
#if defined(CONFIG_RUST_SOCKET_CGROUP_STATE) && \
	defined(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)
	KUNIT_CASE(socket_cgroup_test_native_entries),
	KUNIT_CASE(socket_cgroup_test_native_failures),
	KUNIT_CASE(socket_cgroup_test_native_reference_trace),
	KUNIT_CASE(socket_cgroup_test_native_interrupt_and_receive),
#endif
	{}
};

static struct kunit_suite socket_cgroup_test_suite = {
	.name = "socket_cgroup_state",
	.test_cases = socket_cgroup_test_cases,
};

kunit_test_suite(socket_cgroup_test_suite);
