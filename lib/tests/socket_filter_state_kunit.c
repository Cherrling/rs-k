// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/bpf.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/filter.h>
#include <linux/gfp.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/rcupdate.h>
#include <linux/refcount.h>
#include <linux/skbuff.h>
#include <linux/slab.h>
#include <linux/socket-filter-state-rust.h>
#include <linux/types.h>
#include <linux/uaccess.h>
#include <net/sock.h>

#define SOCKET_FILTER_TEST_WORKERS 4
#define SOCKET_FILTER_TEST_ROUNDS 64
#define SOCKET_FILTER_TEST_TIMEOUT (5 * HZ)

struct socket_filter_test_fixture {
	struct proto proto;
	struct sock *sk;
};

struct socket_filter_test_worker {
	struct completion done;
	struct sock *sk;
	struct sk_filter *filter;
	atomic_t failures;
};

static noinline_for_stack void socket_filter_test_fixture_destroy(void *data)
{
	struct socket_filter_test_fixture *fixture = data;
	int ret;

	if (!fixture->sk)
		return;

	sock_reset_flag(fixture->sk, SOCK_FILTER_LOCKED);
	lock_sock(fixture->sk);
	ret = sk_detach_filter(fixture->sk);
	release_sock(fixture->sk);
	if (ret)
		WARN_ON_ONCE(ret != -ENOENT);
	rcu_barrier();
	sock_put(fixture->sk);
}

static noinline_for_stack struct socket_filter_test_fixture *
socket_filter_test_fixture_new(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	fixture->proto.obj_size = sizeof(struct sock);
	fixture->sk =
		sk_alloc(&init_net, AF_UNIX, GFP_KERNEL, &fixture->proto, 1);
	if (!fixture->sk)
		return NULL;

	sock_init_data_uid(NULL, fixture->sk, KUIDT_INIT(0));
	fixture->sk->sk_type = SOCK_DGRAM;
	fixture->sk->sk_rcvbuf = 1 << 20;

	ret = kunit_add_action_or_reset(
		test, socket_filter_test_fixture_destroy, fixture);
	if (ret)
		return NULL;
	return fixture;
}

static noinline_for_stack int socket_filter_test_program(struct bpf_prog **prog,
							 u32 verdict)
{
	struct sock_filter insn = BPF_STMT(BPF_RET | BPF_K, verdict);
	struct sock_fprog_kern fprog = {
		.len = 1,
		.filter = &insn,
	};

	*prog = NULL;
	return bpf_prog_create(prog, &fprog);
}

static noinline_for_stack struct sock_filter *
socket_filter_test_user_insn(struct kunit *test, struct sock_filter *insn)
{
	unsigned long address;

	address = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE,
				PROT_READ | PROT_WRITE,
				MAP_PRIVATE | MAP_ANONYMOUS, 0);
	if (!address)
		return NULL;
	if (copy_to_user((void __user *)address, insn, sizeof(*insn)))
		return NULL;
	return (struct sock_filter *)address;
}

static noinline_for_stack struct sk_filter *
socket_filter_test_filter(struct bpf_prog *prog)
{
	struct sk_filter *filter;

	filter = kzalloc_obj(*filter);
	if (!filter)
		return NULL;
	filter->prog = prog;
	refcount_set(&filter->refcnt, 1);
	return filter;
}

static noinline_for_stack int socket_filter_test_attach(struct sock *sk,
							struct bpf_prog *prog)
{
	int ret;

	lock_sock(sk);
	ret = __sk_attach_prog(prog, sk);
	release_sock(sk);
	return ret;
}

static noinline_for_stack struct sk_buff *
socket_filter_test_skb(struct kunit *test, unsigned int length)
{
	struct sk_buff *skb;

	skb = alloc_skb(length + 64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	if (length)
		memset(skb_put(skb, length), 0x5a, length);
	return skb;
}

static noinline_for_stack void
socket_filter_test_trim_accept(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	struct sk_buff *first, *second;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 64));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_attach(fixture->sk, prog));

	first = socket_filter_test_skb(test, 128);
	KUNIT_EXPECT_EQ(test, (int)SKB_NOT_DROPPED_YET,
			sk_filter_trim_cap(fixture->sk, first, 1));
	KUNIT_EXPECT_EQ(test, 64U, first->len);
	kfree_skb(first);

	second = socket_filter_test_skb(test, 128);
	KUNIT_EXPECT_EQ(test, (int)SKB_NOT_DROPPED_YET,
			sk_filter_trim_cap(fixture->sk, second, 96));
	KUNIT_EXPECT_EQ(test, 96U, second->len);
	kfree_skb(second);
}

static noinline_for_stack void
socket_filter_test_trim_drop_pfmemallocation(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	struct sk_buff *dropped, *pfmemalloc, *memalloc;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 0));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_attach(fixture->sk, prog));

	dropped = socket_filter_test_skb(test, 64);
	KUNIT_EXPECT_EQ(test, (int)SKB_DROP_REASON_SOCKET_FILTER,
			sk_filter_trim_cap(fixture->sk, dropped, 1));
	KUNIT_EXPECT_EQ(test, 64U, dropped->len);
	kfree_skb(dropped);

	pfmemalloc = socket_filter_test_skb(test, 64);
	pfmemalloc->pfmemalloc = 1;
	KUNIT_EXPECT_EQ(test, (int)SKB_DROP_REASON_PFMEMALLOC,
			sk_filter_trim_cap(fixture->sk, pfmemalloc, 1));
	kfree_skb(pfmemalloc);

	sock_set_flag(fixture->sk, SOCK_MEMALLOC);
	memalloc = socket_filter_test_skb(test, 64);
	memalloc->pfmemalloc = 1;
	KUNIT_EXPECT_EQ(test, (int)SKB_DROP_REASON_SOCKET_FILTER,
			sk_filter_trim_cap(fixture->sk, memalloc, 1));
	sock_reset_flag(fixture->sk, SOCK_MEMALLOC);
	kfree_skb(memalloc);
}

static noinline_for_stack void
socket_filter_test_charge_limits(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	struct sk_filter *filter;
	u32 size, maximum;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);

	atomic_set(&fixture->sk->sk_omem_alloc, 0);
	size = bpf_prog_size(prog->len);
	maximum = READ_ONCE(sock_net(fixture->sk)->core.sysctl_optmem_max);
	KUNIT_ASSERT_GT(test, maximum, 2 * size);

	KUNIT_EXPECT_TRUE(test, __sk_filter_charge(fixture->sk, filter));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&filter->refcnt));
	KUNIT_EXPECT_EQ(test, (int)size,
			atomic_read(&fixture->sk->sk_omem_alloc));

	KUNIT_EXPECT_TRUE(test, sk_filter_charge(fixture->sk, filter));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&filter->refcnt));
	KUNIT_EXPECT_EQ(test, (int)(2 * size),
			atomic_read(&fixture->sk->sk_omem_alloc));

	atomic_set(&fixture->sk->sk_omem_alloc, maximum);
	KUNIT_EXPECT_FALSE(test, sk_filter_charge(fixture->sk, filter));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&filter->refcnt));
	KUNIT_EXPECT_EQ(test, (int)maximum,
			atomic_read(&fixture->sk->sk_omem_alloc));

	atomic_set(&fixture->sk->sk_omem_alloc, 0);
	sk_filter_release(filter);
	sk_filter_release(filter);
}

static noinline_for_stack void
socket_filter_test_uncharge_release(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	struct sk_filter *filter;
	u32 size;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);

	size = bpf_prog_size(prog->len);
	refcount_set(&filter->refcnt, 2);
	atomic_set(&fixture->sk->sk_omem_alloc, size);

	sk_filter_uncharge(fixture->sk, filter);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->sk->sk_omem_alloc));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&filter->refcnt));

	sk_filter_release(filter);
}

static noinline_for_stack void
socket_filter_test_attach_detach(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *old_prog, *new_prog;
	struct sk_filter *old_filter;
	u32 new_size;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&old_prog, 1));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&new_prog, 2));
	KUNIT_ASSERT_EQ(test, 0,
			socket_filter_test_attach(fixture->sk, old_prog));

	old_filter = rcu_access_pointer(fixture->sk->sk_filter);
	KUNIT_ASSERT_NOT_NULL(test, old_filter);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&old_filter->refcnt));

	new_size = bpf_prog_size(new_prog->len);
	KUNIT_ASSERT_EQ(test, 0,
			socket_filter_test_attach(fixture->sk, new_prog));
	KUNIT_EXPECT_FALSE(
		test, old_filter == rcu_access_pointer(fixture->sk->sk_filter));
	KUNIT_EXPECT_EQ(test, (int)new_size,
			atomic_read(&fixture->sk->sk_omem_alloc));

	lock_sock(fixture->sk);
	KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
	KUNIT_EXPECT_NULL(test, rcu_access_pointer(fixture->sk->sk_filter));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->sk->sk_omem_alloc));
	KUNIT_EXPECT_EQ(test, -ENOENT, sk_detach_filter(fixture->sk));
	release_sock(fixture->sk);
}

static noinline_for_stack void
socket_filter_test_attach_failure(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	u32 maximum;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	maximum = READ_ONCE(sock_net(fixture->sk)->core.sysctl_optmem_max);
	atomic_set(&fixture->sk->sk_omem_alloc, maximum);

	KUNIT_EXPECT_EQ(test, -ENOMEM,
			socket_filter_test_attach(fixture->sk, prog));
	KUNIT_EXPECT_NULL(test, rcu_access_pointer(fixture->sk->sk_filter));
	KUNIT_EXPECT_EQ(test, (int)maximum,
			atomic_read(&fixture->sk->sk_omem_alloc));

	atomic_set(&fixture->sk->sk_omem_alloc, 0);
	bpf_prog_destroy(prog);
}

static noinline_for_stack void
socket_filter_test_public_errors(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct sock_filter insn = BPF_STMT(BPF_RET | BPF_K, 1);
	struct sock_fprog valid = {
		.len = 1,
		.filter = &insn,
	};
	struct sock_fprog invalid = {
		.len = 0,
		.filter = NULL,
	};
	struct sock_filter bad_syntax = BPF_STMT(BPF_LD | BPF_W | BPF_IMM, 0);
	struct sock_filter *valid_filter, *malformed_filter;
	struct sock_fprog malformed = {
		.len = 1,
		.filter = &bad_syntax,
	};
	struct sock_fprog fault = {
		.len = 1,
		.filter = (struct sock_filter *)1,
	};

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sock_set_flag(fixture->sk, SOCK_FILTER_LOCKED);
	KUNIT_EXPECT_EQ(test, -EPERM, sk_attach_filter(&valid, fixture->sk));
	KUNIT_EXPECT_EQ(test, -EPERM, sk_detach_filter(fixture->sk));
	sock_reset_flag(fixture->sk, SOCK_FILTER_LOCKED);

	KUNIT_EXPECT_EQ(test, -EINVAL, sk_attach_filter(&invalid, fixture->sk));
	KUNIT_EXPECT_EQ(test, -EFAULT, sk_attach_filter(&fault, fixture->sk));
	valid_filter = socket_filter_test_user_insn(test, &insn);
	malformed_filter = socket_filter_test_user_insn(test, &bad_syntax);
	KUNIT_ASSERT_NOT_NULL(test, valid_filter);
	KUNIT_ASSERT_NOT_NULL(test, malformed_filter);
	valid.filter = valid_filter;
	malformed.filter = malformed_filter;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			sk_attach_filter(&malformed, fixture->sk));
	KUNIT_EXPECT_EQ(test, -ENOENT, sk_detach_filter(fixture->sk));
	KUNIT_EXPECT_NULL(test, rcu_access_pointer(fixture->sk->sk_filter));

	lock_sock(fixture->sk);
	KUNIT_EXPECT_EQ(test, 0, sk_attach_filter(&valid, fixture->sk));
	KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
	release_sock(fixture->sk);
}

static noinline_for_stack void
socket_filter_test_direct_release(struct kunit *test)
{
	struct bpf_prog *first_prog, *second_prog;
	struct sk_filter *first, *second;

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&first_prog, 1));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&second_prog, 2));
	first = socket_filter_test_filter(first_prog);
	second = socket_filter_test_filter(second_prog);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	sk_filter_release_rcu(&first->rcu);
	__sk_filter_release(second);
	rcu_barrier();
}

static int socket_filter_test_worker(void *data)
{
	struct socket_filter_test_worker *worker = data;
	int i;

	for (i = 0; i < SOCKET_FILTER_TEST_ROUNDS; i++) {
		if (!sk_filter_charge(worker->sk, worker->filter)) {
			atomic_inc(&worker->failures);
			continue;
		}
		sk_filter_uncharge(worker->sk, worker->filter);
	}
	complete(&worker->done);
	return 0;
}

static noinline_for_stack void socket_filter_test_concurrent(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct socket_filter_test_worker
		workers[SOCKET_FILTER_TEST_WORKERS] = {};
	struct task_struct *tasks[SOCKET_FILTER_TEST_WORKERS] = {};
	struct bpf_prog *prog;
	struct sk_filter *filter;
	u32 maximum;
	int i, created = 0;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	atomic_set(&fixture->sk->sk_omem_alloc, 0);
	maximum = READ_ONCE(sock_net(fixture->sk)->core.sysctl_optmem_max);
	KUNIT_ASSERT_GT(test, maximum,
			(SOCKET_FILTER_TEST_WORKERS + 1) *
				bpf_prog_size(prog->len));

	for (i = 0; i < SOCKET_FILTER_TEST_WORKERS; i++) {
		init_completion(&workers[i].done);
		workers[i].sk = fixture->sk;
		workers[i].filter = filter;
		atomic_set(&workers[i].failures, 0);
		tasks[i] = kthread_run(socket_filter_test_worker, &workers[i],
				       "socket-filter-worker");
		if (IS_ERR(tasks[i]))
			break;
		created++;
	}
	KUNIT_ASSERT_EQ(test, SOCKET_FILTER_TEST_WORKERS, created);

	for (i = 0; i < SOCKET_FILTER_TEST_WORKERS; i++)
		KUNIT_EXPECT_NE(test, 0,
				wait_for_completion_timeout(
					&workers[i].done,
					SOCKET_FILTER_TEST_TIMEOUT));

	for (i = 0; i < SOCKET_FILTER_TEST_WORKERS; i++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[i].failures));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->sk->sk_omem_alloc));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&filter->refcnt));
	sk_filter_release(filter);
}

#if defined(CONFIG_RUST_SOCKET_FILTER_STATE) && \
	defined(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)

static noinline_for_stack void
socket_filter_test_native_entries(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct sock_fprog invalid = {
		.len = 0,
		.filter = NULL,
	};
	struct bpf_prog *prog;
	struct sk_filter *filter;
	struct sk_buff *skb;
	u32 entry;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	rust_socket_filter_test_reset();
	rust_socket_filter_test_scope(true);
	rust_socket_filter_test_capture(true);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	__sk_filter_release(filter);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	sk_filter_release_rcu(&filter->rcu);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	sk_filter_release(filter);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	KUNIT_EXPECT_TRUE(test, __sk_filter_charge(fixture->sk, filter));
	sk_filter_uncharge(fixture->sk, filter);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	KUNIT_EXPECT_TRUE(test, sk_filter_charge(fixture->sk, filter));
	sk_filter_uncharge(fixture->sk, filter);
	sk_filter_release(filter);

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 64));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_attach(fixture->sk, prog));
	skb = socket_filter_test_skb(test, 128);
	KUNIT_EXPECT_EQ(test, (int)SKB_NOT_DROPPED_YET,
			sk_filter_trim_cap(fixture->sk, skb, 1));
	kfree_skb(skb);
	lock_sock(fixture->sk);
	KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
	release_sock(fixture->sk);

	KUNIT_EXPECT_EQ(test, -EINVAL, sk_attach_filter(&invalid, fixture->sk));

	rust_socket_filter_test_capture(false);
	for (entry = 1; entry <= RUST_SOCKET_FILTER_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_GE(test,
				rust_socket_filter_test_count(
					entry,
					RUST_SOCKET_FILTER_TEST_STAGE_ENTRY),
				1U);
		KUNIT_EXPECT_GE(test,
				rust_socket_filter_test_count(
					entry,
					RUST_SOCKET_FILTER_TEST_STAGE_PROGRESS),
				1U);
		KUNIT_EXPECT_GE(test,
				rust_socket_filter_test_count(
					entry,
					RUST_SOCKET_FILTER_TEST_STAGE_COMPLETE),
				1U);
	}
}

static noinline_for_stack void socket_filter_test_native_release_failure(
	struct kunit *test, struct socket_filter_test_fixture *fixture,
	u32 entry)
{
	struct bpf_prog *prog;
	struct sk_filter *filter;

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	switch (entry) {
	case RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_BASE:
		__sk_filter_release(filter);
		__sk_filter_release(filter);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_RCU:
		sk_filter_release_rcu(&filter->rcu);
		sk_filter_release_rcu(&filter->rcu);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE:
		sk_filter_release(filter);
		sk_filter_release(filter);
		break;
	}
}

static noinline_for_stack void socket_filter_test_native_charge_failure(
	struct kunit *test, struct socket_filter_test_fixture *fixture,
	u32 entry)
{
	struct bpf_prog *prog;
	struct sk_filter *filter;

	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
	filter = socket_filter_test_filter(prog);
	KUNIT_ASSERT_NOT_NULL(test, filter);
	switch (entry) {
	case RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE_BASE:
		atomic_set(&fixture->sk->sk_omem_alloc, 0);
		KUNIT_EXPECT_FALSE(test,
				   __sk_filter_charge(fixture->sk, filter));
		KUNIT_EXPECT_TRUE(test,
				  __sk_filter_charge(fixture->sk, filter));
		sk_filter_uncharge(fixture->sk, filter);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE:
		atomic_set(&fixture->sk->sk_omem_alloc, 0);
		KUNIT_EXPECT_FALSE(test, sk_filter_charge(fixture->sk, filter));
		KUNIT_EXPECT_TRUE(test, sk_filter_charge(fixture->sk, filter));
		sk_filter_uncharge(fixture->sk, filter);
		sk_filter_release(filter);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_UNCHARGE:
		atomic_set(&fixture->sk->sk_omem_alloc,
			   bpf_prog_size(prog->len));
		sk_filter_uncharge(fixture->sk, filter);
		sk_filter_uncharge(fixture->sk, filter);
		break;
	}
}

static noinline_for_stack void socket_filter_test_native_attach_failure(
	struct kunit *test, struct socket_filter_test_fixture *fixture,
	struct sock_fprog *invalid, u32 entry)
{
	struct bpf_prog *prog;
	struct sk_buff *skb;

	switch (entry) {
	case RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_PROG:
		KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
		KUNIT_EXPECT_EQ(test, -ENOMEM,
				socket_filter_test_attach(fixture->sk, prog));
		KUNIT_EXPECT_EQ(test, 0,
				socket_filter_test_attach(fixture->sk, prog));
		lock_sock(fixture->sk);
		KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
		release_sock(fixture->sk);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_TRIM:
		KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 64));
		KUNIT_ASSERT_EQ(test, 0,
				socket_filter_test_attach(fixture->sk, prog));
		skb = socket_filter_test_skb(test, 128);
		KUNIT_EXPECT_EQ(test, 0,
				sk_filter_trim_cap(fixture->sk, skb, 1));
		sk_filter_trim_cap(fixture->sk, skb, 1);
		kfree_skb(skb);
		lock_sock(fixture->sk);
		KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
		release_sock(fixture->sk);
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_FILTER:
		KUNIT_EXPECT_EQ(test, -ENOMEM,
				sk_attach_filter(invalid, fixture->sk));
		KUNIT_EXPECT_EQ(test, -EINVAL,
				sk_attach_filter(invalid, fixture->sk));
		break;
	case RUST_SOCKET_FILTER_TEST_ENTRY_DETACH:
		KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 1));
		KUNIT_ASSERT_EQ(test, 0,
				socket_filter_test_attach(fixture->sk, prog));
		lock_sock(fixture->sk);
		KUNIT_EXPECT_EQ(test, -ENOENT, sk_detach_filter(fixture->sk));
		KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
		release_sock(fixture->sk);
		break;
	}
}

static noinline_for_stack void
socket_filter_test_native_failures(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct sock_fprog invalid = {
		.len = 0,
		.filter = NULL,
	};
	u32 entry, stage;
	u32 stages[] = {
		RUST_SOCKET_FILTER_TEST_STAGE_ENTRY,
		RUST_SOCKET_FILTER_TEST_STAGE_PROGRESS,
	};

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	rcu_barrier();
	rust_socket_filter_test_reset();
	rust_socket_filter_test_scope(true);
	rust_socket_filter_test_capture(true);
	atomic_set(&fixture->sk->sk_omem_alloc, 0);

	for (stage = 0; stage < ARRAY_SIZE(stages); stage++) {
		for (entry = 1; entry <= RUST_SOCKET_FILTER_TEST_ENTRY_COUNT;
		     entry++) {
			rust_socket_filter_test_fail_next(entry, stages[stage]);
			if (entry <= RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE)
				socket_filter_test_native_release_failure(
					test, fixture, entry);
			else if (entry <=
				 RUST_SOCKET_FILTER_TEST_ENTRY_UNCHARGE)
				socket_filter_test_native_charge_failure(
					test, fixture, entry);
			else
				socket_filter_test_native_attach_failure(
					test, fixture, &invalid, entry);
			rcu_barrier();
		}
	}

	KUNIT_EXPECT_EQ(
		test, RUST_SOCKET_FILTER_TEST_ENTRY_COUNT * ARRAY_SIZE(stages),
		rust_socket_filter_test_failure_count());
	rust_socket_filter_test_capture(false);
	rcu_barrier();
}

static noinline_for_stack void
socket_filter_test_native_order(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct bpf_prog *prog;
	struct sk_buff *skb;
	u32 expected[] = {
		RUST_SOCKET_FILTER_TEST_TRACE_PFMEMALLOC_CHECK,
		RUST_SOCKET_FILTER_TEST_TRACE_CGROUP_INGRESS,
		RUST_SOCKET_FILTER_TEST_TRACE_SECURITY_HOOK,
		RUST_SOCKET_FILTER_TEST_TRACE_RCU_LOCK,
		RUST_SOCKET_FILTER_TEST_TRACE_FILTER_READ,
		RUST_SOCKET_FILTER_TEST_TRACE_FILTER_RUN,
		RUST_SOCKET_FILTER_TEST_TRACE_TRIM,
		RUST_SOCKET_FILTER_TEST_TRACE_RCU_UNLOCK,
	};
	unsigned int i;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_program(&prog, 64));
	KUNIT_ASSERT_EQ(test, 0, socket_filter_test_attach(fixture->sk, prog));

	rust_socket_filter_test_reset();
	rust_socket_filter_test_scope(true);
	rust_socket_filter_test_capture(true);
	skb = socket_filter_test_skb(test, 128);
	KUNIT_EXPECT_EQ(test, (int)SKB_NOT_DROPPED_YET,
			sk_filter_trim_cap(fixture->sk, skb, 1));
	rust_socket_filter_test_capture(false);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_socket_filter_test_trace_count());
	for (i = 0; i < ARRAY_SIZE(expected); i++)
		KUNIT_EXPECT_EQ(test, expected[i],
				rust_socket_filter_test_trace_at(i));
	kfree_skb(skb);
}

static noinline_for_stack void
socket_filter_test_native_prepare_order(struct kunit *test)
{
	struct socket_filter_test_fixture *fixture =
		socket_filter_test_fixture_new(test);
	struct sock_filter insn = BPF_STMT(BPF_RET | BPF_K, 1);
	struct sock_filter *user_insn;
	struct sock_fprog valid = {
		.len = 1,
		.filter = NULL,
	};
	struct sock_fprog fault = {
		.len = 1,
		.filter = (struct sock_filter *)1,
	};
	u32 expected[] = {
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_VALIDATE,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_BYTE_SIZE,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC_PROG,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_COPY,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_LEN,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_STORE_ORIG,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PREPARE,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_PROG,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_CHARGE,
		RUST_SOCKET_FILTER_TEST_TRACE_FILTER_SIZE,
		RUST_SOCKET_FILTER_TEST_TRACE_OPTMEM_MAX,
		RUST_SOCKET_FILTER_TEST_TRACE_OMEM_READ,
		RUST_SOCKET_FILTER_TEST_TRACE_CHARGE_CHECK,
		RUST_SOCKET_FILTER_TEST_TRACE_OMEM_ADD,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_REFSET,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_READ_OLD,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PUBLISH,
	};
	u32 expected_fault[] = {
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_VALIDATE,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_BYTE_SIZE,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC_PROG,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_COPY,
		RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_DISCARD_PROG,
	};
	unsigned int i;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	user_insn = socket_filter_test_user_insn(test, &insn);
	KUNIT_ASSERT_NOT_NULL(test, user_insn);
	valid.filter = user_insn;
	rust_socket_filter_test_reset();
	rust_socket_filter_test_scope(true);
	rust_socket_filter_test_capture(true);
	lock_sock(fixture->sk);
	KUNIT_EXPECT_EQ(test, 0, sk_attach_filter(&valid, fixture->sk));
	rust_socket_filter_test_capture(false);
	KUNIT_EXPECT_EQ(test, 0, sk_detach_filter(fixture->sk));
	release_sock(fixture->sk);
	rcu_barrier();

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_socket_filter_test_trace_count());
	for (i = 0; i < ARRAY_SIZE(expected); i++)
		KUNIT_EXPECT_EQ(test, expected[i],
				rust_socket_filter_test_trace_at(i));

	rust_socket_filter_test_reset();
	rust_socket_filter_test_scope(true);
	rust_socket_filter_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EFAULT, sk_attach_filter(&fault, fixture->sk));
	rust_socket_filter_test_capture(false);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected_fault),
			rust_socket_filter_test_trace_count());
	for (i = 0; i < ARRAY_SIZE(expected_fault); i++)
		KUNIT_EXPECT_EQ(test, expected_fault[i],
				rust_socket_filter_test_trace_at(i));
}

#endif

static struct kunit_case socket_filter_test_cases[] = {
	KUNIT_CASE(socket_filter_test_trim_accept),
	KUNIT_CASE(socket_filter_test_trim_drop_pfmemallocation),
	KUNIT_CASE(socket_filter_test_charge_limits),
	KUNIT_CASE(socket_filter_test_uncharge_release),
	KUNIT_CASE(socket_filter_test_attach_detach),
	KUNIT_CASE(socket_filter_test_attach_failure),
	KUNIT_CASE(socket_filter_test_public_errors),
	KUNIT_CASE(socket_filter_test_direct_release),
	KUNIT_CASE(socket_filter_test_concurrent),
#if defined(CONFIG_RUST_SOCKET_FILTER_STATE) && \
	defined(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)
	KUNIT_CASE(socket_filter_test_native_entries),
	KUNIT_CASE(socket_filter_test_native_failures),
	KUNIT_CASE(socket_filter_test_native_order),
	KUNIT_CASE(socket_filter_test_native_prepare_order),
#endif
	{}
};

static struct kunit_suite socket_filter_test_suite = {
	.name = "socket_filter_state",
	.test_cases = socket_filter_test_cases,
};

kunit_test_suite(socket_filter_test_suite);
