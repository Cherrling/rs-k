// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/errno.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/percpu.h>
#include <linux/skbuff.h>
#include <linux/socket-receive-queue-state-rust.h>
#include <linux/types.h>
#include <net/proto_memory.h>
#include <net/sock.h>

#define SOCKET_RECEIVE_QUEUE_TEST_WORKERS 4
#define SOCKET_RECEIVE_QUEUE_TEST_ROUNDS 64
#define SOCKET_RECEIVE_QUEUE_TEST_TIMEOUT (5 * HZ)

struct socket_receive_queue_test_fixture {
	struct proto proto;
	struct sock *sk;
	atomic_long_t allocated;
	int __percpu *per_cpu_fw_alloc;
	long sysctl_mem[3];
	atomic_t data_ready;
	atomic_t backlog_calls;
	int backlog_result;
};

static atomic_t socket_receive_queue_test_destructor_calls;

static void socket_receive_queue_test_skb_destructor(struct sk_buff *skb)
{
	(void)skb;
	atomic_inc(&socket_receive_queue_test_destructor_calls);
}

static void socket_receive_queue_test_data_ready(struct sock *sk)
{
	struct socket_receive_queue_test_fixture *fixture = sk->sk_user_data;

	atomic_inc(&fixture->data_ready);
}

static int socket_receive_queue_test_backlog_rcv(struct sock *sk,
						 struct sk_buff *skb)
{
	struct socket_receive_queue_test_fixture *fixture = sk->sk_user_data;

	atomic_inc(&fixture->backlog_calls);
	kfree_skb(skb);
	return fixture->backlog_result;
}

static void socket_receive_queue_test_fixture_destroy(void *data)
{
	struct socket_receive_queue_test_fixture *fixture = data;
	struct sk_buff *skb;
	struct sock *sk = fixture->sk;

	if (!sk) {
		free_percpu(fixture->per_cpu_fw_alloc);
		return;
	}

	while ((skb = skb_dequeue(&sk->sk_receive_queue)))
		kfree_skb_reason(skb, SKB_DROP_REASON_QUEUE_PURGE);

	while ((skb = READ_ONCE(sk->sk_backlog.head))) {
		WRITE_ONCE(sk->sk_backlog.head, skb->next);
		skb->next = NULL;
		kfree_skb(skb);
	}
	WRITE_ONCE(sk->sk_backlog.tail, NULL);
	WRITE_ONCE(sk->sk_backlog.len, 0);

	sock_put(sk);
	free_percpu(fixture->per_cpu_fw_alloc);
}

static noinline_for_stack struct socket_receive_queue_test_fixture *
socket_receive_queue_test_fixture_new(struct kunit *test, bool accounting)
{
	struct socket_receive_queue_test_fixture *fixture;
	unsigned int cpu;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	fixture->per_cpu_fw_alloc = alloc_percpu_gfp(int, GFP_KERNEL);
	if (!fixture->per_cpu_fw_alloc)
		return NULL;
	for_each_possible_cpu(cpu) {
		int *forward = per_cpu_ptr(fixture->per_cpu_fw_alloc, cpu);

		*forward = 0;
	}

	atomic_long_set(&fixture->allocated, 0);
	fixture->sysctl_mem[0] = 1024;
	fixture->sysctl_mem[1] = 2048;
	fixture->sysctl_mem[2] = 4096;
	fixture->proto.obj_size = sizeof(struct sock);
	fixture->proto.memory_allocated = accounting ? &fixture->allocated :
						       NULL;
	fixture->proto.per_cpu_fw_alloc = fixture->per_cpu_fw_alloc;
	fixture->proto.sysctl_mem = fixture->sysctl_mem;

	fixture->sk =
		sk_alloc(&init_net, AF_UNIX, GFP_KERNEL, &fixture->proto, 1);
	if (!fixture->sk) {
		free_percpu(fixture->per_cpu_fw_alloc);
		return NULL;
	}

	sock_init_data_uid(NULL, fixture->sk, KUIDT_INIT(0));
	fixture->sk->sk_type = SOCK_DGRAM;
	fixture->sk->sk_rcvbuf = 1 << 20;
	fixture->sk->sk_user_data = fixture;
	fixture->sk->sk_data_ready = socket_receive_queue_test_data_ready;
	fixture->sk->sk_backlog_rcv = socket_receive_queue_test_backlog_rcv;
	atomic_set(&fixture->data_ready, 0);
	atomic_set(&fixture->backlog_calls, 0);
	fixture->backlog_result = NET_RX_SUCCESS;

	ret = kunit_add_action_or_reset(
		test, socket_receive_queue_test_fixture_destroy, fixture);
	if (ret)
		return NULL;
	return fixture;
}

static noinline_for_stack struct sk_buff *
socket_receive_queue_test_skb(struct kunit *test, int length)
{
	struct sk_buff *skb = alloc_skb(length + 64, GFP_KERNEL);

	KUNIT_ASSERT_NOT_NULL(test, skb);
	memset(skb_put(skb, length), 0x5a, length);
	return skb;
}

static noinline_for_stack struct sk_buff *
socket_receive_queue_test_page_skb(struct kunit *test, int length,
				   unsigned char value)
{
	struct page *page = alloc_page(GFP_KERNEL);
	struct sk_buff *skb;

	KUNIT_ASSERT_NOT_NULL(test, page);
	skb = build_skb(page_address(page), PAGE_SIZE);
	if (!skb) {
		__free_page(page);
		return NULL;
	}
	KUNIT_ASSERT_NOT_NULL(test, skb);
	if (length)
		memset(skb_put(skb, length), value, length);
	return skb;
}

static noinline_for_stack void
socket_receive_queue_test_socket_insertion(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sock *sk;
	struct sk_buff *first, *second, *rejected;
	int stored_drops;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	first = socket_receive_queue_test_skb(test, 32);
	second = socket_receive_queue_test_skb(test, 48);

	KUNIT_EXPECT_EQ(test, 0, __sock_queue_rcv_skb(sk, first));
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_NULL(test, first->dev);
	KUNIT_EXPECT_PTR_EQ(test, sk, first->sk);
	KUNIT_EXPECT_EQ(test, atomic_read(&sk->sk_rmem_alloc),
			(int)first->truesize);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->data_ready));

	KUNIT_EXPECT_EQ(test, SKB_NOT_DROPPED_YET,
			sock_queue_rcv_skb_reason(sk, second));
	KUNIT_EXPECT_EQ(test, 2U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_PTR_EQ(test, first, skb_peek(&sk->sk_receive_queue));
	KUNIT_EXPECT_PTR_EQ(test, second, skb_peek_tail(&sk->sk_receive_queue));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->data_ready));

	stored_drops = atomic_read(&sk->sk_drops);
	WRITE_ONCE(sk->sk_rcvbuf, atomic_read(&sk->sk_rmem_alloc));
	rejected = socket_receive_queue_test_skb(test, 16);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_SOCKET_RCVBUFF,
			sock_queue_rcv_skb_reason(sk, rejected));
	kfree_skb(rejected);
	KUNIT_EXPECT_EQ(test, stored_drops + 1, atomic_read(&sk->sk_drops));
	KUNIT_EXPECT_EQ(test, 2U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->data_ready));
}

static noinline_for_stack void
socket_receive_queue_test_schedule_failure(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, true);
	struct sock *sk;
	struct sk_buff *first, *second;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	atomic_long_set(&fixture->allocated, 4);
	fixture->sysctl_mem[0] = 2;
	fixture->sysctl_mem[1] = 3;
	fixture->sysctl_mem[2] = 3;

	first = socket_receive_queue_test_skb(test, 64);
	KUNIT_EXPECT_EQ(test, -ENOBUFS, __sock_queue_rcv_skb(sk, first));
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(sk->sk_forward_alloc));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&sk->sk_drops));
	kfree_skb(first);

	second = socket_receive_queue_test_skb(test, 64);
	KUNIT_EXPECT_EQ(test, SKB_DROP_REASON_PROTO_MEM,
			sock_queue_rcv_skb_reason(sk, second));
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sk->sk_rmem_alloc));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&sk->sk_drops));
	kfree_skb(second);
}

static noinline_for_stack void
socket_receive_queue_test_receive_paths(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sock *sk;
	struct sk_buff *skb, *backlog_skb, *full_skb, *pfmem_skb;
	unsigned int backlog_size;
	int stored_drops;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;

	skb = socket_receive_queue_test_skb(test, 32);
	sock_hold(sk);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(sk, skb, 0, 1, true));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->backlog_calls));
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&sk->sk_receive_queue));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&sk->sk_refcnt));

	backlog_skb = socket_receive_queue_test_skb(test, 48);
	backlog_size = backlog_skb->truesize;
	lock_sock(sk);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(sk, backlog_skb, 1, 1, false));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fixture->backlog_calls));
	KUNIT_EXPECT_PTR_EQ(test, backlog_skb, READ_ONCE(sk->sk_backlog.head));
	KUNIT_EXPECT_PTR_EQ(test, backlog_skb, READ_ONCE(sk->sk_backlog.tail));
	KUNIT_EXPECT_EQ(test, (int)backlog_size, READ_ONCE(sk->sk_backlog.len));
	release_sock(sk);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->backlog_calls));
	KUNIT_EXPECT_NULL(test, READ_ONCE(sk->sk_backlog.head));
	KUNIT_EXPECT_NULL(test, READ_ONCE(sk->sk_backlog.tail));
	KUNIT_EXPECT_EQ(test, 0, READ_ONCE(sk->sk_backlog.len));

	stored_drops = atomic_read(&sk->sk_drops);
	WRITE_ONCE(sk->sk_rcvbuf, 0);
	atomic_set(&sk->sk_rmem_alloc, 1);
	full_skb = socket_receive_queue_test_skb(test, 16);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(sk, full_skb, 0, 1, false));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->backlog_calls));
	KUNIT_EXPECT_EQ(test, stored_drops + 1, atomic_read(&sk->sk_drops));
	atomic_set(&sk->sk_rmem_alloc, 0);

	WRITE_ONCE(sk->sk_rcvbuf, 1 << 20);
	stored_drops = atomic_read(&sk->sk_drops);
	pfmem_skb = socket_receive_queue_test_skb(test, 16);
	pfmem_skb->pfmemalloc = true;
	lock_sock(sk);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(sk, pfmem_skb, 0, 1, false));
	release_sock(sk);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fixture->backlog_calls));
	KUNIT_EXPECT_NULL(test, READ_ONCE(sk->sk_backlog.head));
	KUNIT_EXPECT_EQ(test, stored_drops, atomic_read(&sk->sk_drops));
}

static noinline_for_stack void
socket_receive_queue_test_queue_order(struct kunit *test)
{
	struct sk_buff_head queue;
	struct sk_buff *first, *second, *third, *skb;

	skb_queue_head_init(&queue);
	first = socket_receive_queue_test_skb(test, 16);
	second = socket_receive_queue_test_skb(test, 16);
	third = socket_receive_queue_test_skb(test, 16);

	skb_queue_tail(&queue, first);
	skb_queue_head(&queue, second);
	skb_queue_tail(&queue, third);
	KUNIT_EXPECT_EQ(test, 3U, skb_queue_len(&queue));
	KUNIT_EXPECT_PTR_EQ(test, second, skb_peek(&queue));
	KUNIT_EXPECT_PTR_EQ(test, third, skb_peek_tail(&queue));

	skb = skb_dequeue(&queue);
	KUNIT_EXPECT_PTR_EQ(test, second, skb);
	kfree_skb(skb);
	skb = skb_dequeue(&queue);
	KUNIT_EXPECT_PTR_EQ(test, first, skb);
	kfree_skb(skb);
	skb = skb_dequeue(&queue);
	KUNIT_EXPECT_PTR_EQ(test, third, skb);
	kfree_skb(skb);
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));
}

static noinline_for_stack void
socket_receive_queue_test_purge(struct kunit *test)
{
	struct sk_buff_head queue;
	struct sk_buff *skb;
	int index;

	skb_queue_head_init(&queue);
	atomic_set(&socket_receive_queue_test_destructor_calls, 0);
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));

	for (index = 0; index < 3; index++) {
		skb = socket_receive_queue_test_skb(test, 16 + index);
		skb->destructor = socket_receive_queue_test_skb_destructor;
		skb_queue_tail(&queue, skb);
	}
	KUNIT_EXPECT_EQ(test, 3U, skb_queue_len(&queue));
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
	KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));
	KUNIT_EXPECT_EQ(test, 0U, skb_queue_len(&queue));
	KUNIT_EXPECT_EQ(
		test, 3,
		atomic_read(&socket_receive_queue_test_destructor_calls));
}

static noinline_for_stack void
socket_receive_queue_test_coalesce_linear(struct kunit *test)
{
	struct sk_buff *to, *from;
	unsigned char copied[64];
	bool fragstolen = true;
	int delta = -1;
	unsigned int original_len = 0;
	unsigned int original_truesize;

	to = socket_receive_queue_test_page_skb(test, 32, 0xa5);
	from = socket_receive_queue_test_page_skb(test, 64, 0x5a);
	original_len = to->len;
	original_truesize = to->truesize;

	KUNIT_EXPECT_TRUE(test,
			  skb_try_coalesce(to, from, &fragstolen, &delta));
	KUNIT_EXPECT_FALSE(test, fragstolen);
	KUNIT_EXPECT_EQ(test, 0, delta);
	KUNIT_EXPECT_EQ(test, (int)(original_len + 64), (int)to->len);
	KUNIT_EXPECT_EQ(test, 0U, to->data_len);
	KUNIT_EXPECT_EQ(test, (int)original_truesize, (int)to->truesize);
	KUNIT_EXPECT_EQ(test, 0,
			skb_copy_bits(to, original_len, copied,
				      sizeof(copied)));
	for (delta = 0; delta < (int)sizeof(copied); delta++)
		KUNIT_EXPECT_EQ(test, 0x5a, copied[delta]);

	kfree_skb(from);
	kfree_skb(to);
}

static noinline_for_stack void
socket_receive_queue_test_coalesce_head(struct kunit *test)
{
	struct sk_buff *to, *from;
	struct skb_shared_info *shinfo;
	bool fragstolen = false;
	unsigned int original_len;
	int delta = -1;
	int tailroom;

	to = socket_receive_queue_test_page_skb(test, 0, 0xa5);
	tailroom = skb_tailroom(to);
	KUNIT_ASSERT_GT(test, tailroom, 0);
	memset(skb_put(to, tailroom), 0xa5, tailroom);
	from = socket_receive_queue_test_page_skb(test, 64, 0x5a);
	original_len = to->len;
	shinfo = skb_shinfo(to);

	KUNIT_EXPECT_TRUE(test,
			  skb_try_coalesce(to, from, &fragstolen, &delta));
	KUNIT_EXPECT_TRUE(test, fragstolen);
	KUNIT_EXPECT_GE(test, delta, 64);
	KUNIT_EXPECT_EQ(test, 1, (int)shinfo->nr_frags);
	KUNIT_EXPECT_EQ(test, 64U, to->data_len);
	KUNIT_EXPECT_EQ(test, (int)(original_len + 64), (int)to->len);
	kfree_skb_partial(from, fragstolen);
	kfree_skb(to);
}

static noinline_for_stack void
socket_receive_queue_test_coalesce_fragments(struct kunit *test)
{
	struct sk_buff *to, *from;
	struct page *page;
	struct skb_shared_info *to_shinfo;
	unsigned int original_truesize;
	bool fragstolen = false;
	int delta = -1;
	int tailroom;

	to = alloc_skb(64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, to);
	tailroom = skb_tailroom(to);
	memset(skb_put(to, tailroom), 0xa5, tailroom);
	to_shinfo = skb_shinfo(to);

	from = alloc_skb(0, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, from);
	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	skb_add_rx_frag(from, 0, page, 0, 128, PAGE_SIZE);
	original_truesize = to->truesize;

	KUNIT_EXPECT_TRUE(test,
			  skb_try_coalesce(to, from, &fragstolen, &delta));
	KUNIT_EXPECT_FALSE(test, fragstolen);
	KUNIT_EXPECT_EQ(test, 1, (int)to_shinfo->nr_frags);
	KUNIT_EXPECT_EQ(test, 0, (int)skb_shinfo(from)->nr_frags);
	KUNIT_EXPECT_EQ(test, 128U, to->data_len);
	KUNIT_EXPECT_EQ(test, 128U, from->len);
	KUNIT_EXPECT_EQ(test, (int)skb_shinfo(to)->frags[0].len, 128);
	KUNIT_EXPECT_GT(test, delta, 0);
	KUNIT_EXPECT_EQ(test, (int)(original_truesize + (unsigned int)delta),
			(int)to->truesize);
	kfree_skb(from);
	kfree_skb(to);
}

static noinline_for_stack void
socket_receive_queue_test_coalesce_rejections(struct kunit *test)
{
	struct sk_buff *to, *from, *clone;
	struct skb_shared_info *from_shinfo;
	bool fragstolen = true;
	int delta = -1;
	int tailroom;

	to = socket_receive_queue_test_page_skb(test, 32, 0xa5);
	from = socket_receive_queue_test_page_skb(test, 32, 0x5a);
	clone = skb_clone(to, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, clone);
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	KUNIT_EXPECT_FALSE(test, fragstolen);
	kfree_skb(clone);

	fragstolen = true;
	from->pp_recycle = true;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	from->pp_recycle = false;

	fragstolen = true;
	from->unreadable = true;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	from->unreadable = false;

	tailroom = skb_tailroom(to);
	KUNIT_ASSERT_GT(test, tailroom, 0);
	memset(skb_put(to, tailroom), 0xa5, tailroom);

	from_shinfo = skb_shinfo(from);
	from_shinfo->frag_list = to;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	from_shinfo->frag_list = NULL;

	from_shinfo->flags |= SKBFL_ZEROCOPY_ENABLE;
	from_shinfo->destructor_arg = from;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	from_shinfo->flags &= ~SKBFL_ZEROCOPY_ENABLE;
	from_shinfo->destructor_arg = NULL;
	kfree_skb(from);
	kfree_skb(to);

	to = socket_receive_queue_test_page_skb(test, 0, 0xa5);
	tailroom = skb_tailroom(to);
	memset(skb_put(to, tailroom), 0xa5, tailroom);
	from = alloc_skb(64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, from);
	memset(skb_put(from, 32), 0x5a, 32);
	fragstolen = true;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	kfree_skb(from);

	from = alloc_skb(64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, from);
	memset(skb_put(from, 32), 0x5a, 32);
	skb_shinfo(to)->nr_frags = MAX_SKB_FRAGS;
	fragstolen = true;
	KUNIT_EXPECT_FALSE(test,
			   skb_try_coalesce(to, from, &fragstolen, &delta));
	skb_shinfo(to)->nr_frags = 0;
	kfree_skb(from);
	kfree_skb(to);
}

struct socket_receive_queue_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int round;
	int stage;
	int result;
};

static noinline_for_stack int socket_receive_queue_test_worker_round(
	struct socket_receive_queue_test_worker *worker)
{
	struct sk_buff_head queue;
	struct sk_buff *first, *second;

	skb_queue_head_init(&queue);
	first = alloc_skb(64, GFP_KERNEL);
	second = alloc_skb(64, GFP_KERNEL);
	if (!first || !second) {
		kfree_skb(first);
		kfree_skb(second);
		worker->stage = 1;
		worker->result = -ENOMEM;
		return -ENOMEM;
	}
	skb_put(first, 16);
	skb_put(second, 16);

	skb_queue_head(&queue, first);
	skb_queue_tail(&queue, second);
	if (skb_queue_len(&queue) != 2) {
		worker->stage = 2;
		worker->result = (int)skb_queue_len(&queue);
		skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
		return -EIO;
	}
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
	if (!skb_queue_empty(&queue)) {
		worker->stage = 3;
		return -EIO;
	}
	return 0;
}

static int socket_receive_queue_test_worker(void *data)
{
	struct socket_receive_queue_test_worker *worker = data;
	unsigned int round;

	for (round = 0; round < SOCKET_RECEIVE_QUEUE_TEST_ROUNDS; round++) {
		if (socket_receive_queue_test_worker_round(worker)) {
			atomic_inc(&worker->errors);
			worker->round = round;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static noinline_for_stack void
socket_receive_queue_test_concurrent(struct kunit *test)
{
	struct socket_receive_queue_test_worker *workers;
	struct task_struct *tasks[SOCKET_RECEIVE_QUEUE_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	workers = kunit_kzalloc(
		test, sizeof(*workers) * SOCKET_RECEIVE_QUEUE_TEST_WORKERS,
		GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	for (index = 0; index < SOCKET_RECEIVE_QUEUE_TEST_WORKERS; index++) {
		struct socket_receive_queue_test_worker *worker =
			&workers[index];

		init_completion(&worker->done);
		atomic_set(&worker->errors, 0);
		tasks[index] = kthread_run(socket_receive_queue_test_worker,
					   worker, "socket-rxq-%u", index);
		if (IS_ERR_OR_NULL(tasks[index]))
			tasks[index] = NULL;
		else
			get_task_struct(tasks[index]);
	}

	for (index = 0; index < SOCKET_RECEIVE_QUEUE_TEST_WORKERS; index++) {
		if (!tasks[index]) {
			KUNIT_FAIL(test, "failed to launch worker %u", index);
			continue;
		}
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    SOCKET_RECEIVE_QUEUE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < SOCKET_RECEIVE_QUEUE_TEST_WORKERS; index++) {
		struct socket_receive_queue_test_worker *worker =
			&workers[index];

		if (tasks[index])
			KUNIT_EXPECT_EQ(test, 0,
					kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ_MSG(test, 0, atomic_read(&worker->errors),
				    "worker=%u round=%u stage=%d result=%d",
				    index, worker->round, worker->stage,
				    worker->result);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE

static noinline_for_stack void
socket_receive_queue_test_expect_stage(struct kunit *test, u32 entry,
				       u32 entry_count, u32 progress_count,
				       u32 rollback_count, u32 complete_count)
{
	KUNIT_EXPECT_EQ(test, entry_count,
			rust_socket_receive_queue_test_count(
				entry,
				RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, progress_count,
			rust_socket_receive_queue_test_count(
				entry,
				RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, rollback_count,
			rust_socket_receive_queue_test_count(
				entry,
				RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, complete_count,
			rust_socket_receive_queue_test_count(
				entry,
				RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_COMPLETE));
}

static noinline_for_stack void
socket_receive_queue_test_expect_trace(struct kunit *test, u32 start,
				       const u32 *codes, unsigned int count)
{
	unsigned int index;

	KUNIT_EXPECT_EQ(test, start + count,
			rust_socket_receive_queue_test_trace_count());
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_EQ(
			test, codes[index],
			rust_socket_receive_queue_test_trace_at(start + index));
}

static noinline_for_stack void
socket_receive_queue_test_native_entries(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff_head queue;
	struct sk_buff *first, *second, *head, *tail, *to, *from;
	struct sock *sk;
	bool fragstolen;
	int delta;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	sk = fixture->sk;
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);

	first = socket_receive_queue_test_skb(test, 32);
	KUNIT_EXPECT_EQ(test, 0, __sock_queue_rcv_skb(sk, first));
	second = socket_receive_queue_test_skb(test, 32);
	KUNIT_EXPECT_EQ(test, SKB_NOT_DROPPED_YET,
			sock_queue_rcv_skb_reason(sk, second));
	first = socket_receive_queue_test_skb(test, 32);
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(sk, first, 0, 1, false));

	skb_queue_head_init(&queue);
	head = socket_receive_queue_test_skb(test, 16);
	tail = socket_receive_queue_test_skb(test, 16);
	skb_queue_head(&queue, head);
	skb_queue_tail(&queue, tail);
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);

	to = socket_receive_queue_test_page_skb(test, 32, 0xa5);
	from = socket_receive_queue_test_page_skb(test, 32, 0x5a);
	fragstolen = false;
	delta = 0;
	KUNIT_EXPECT_TRUE(test,
			  skb_try_coalesce(to, from, &fragstolen, &delta));
	kfree_skb(from);
	kfree_skb(to);

	rust_socket_receive_queue_test_capture(false);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_SKB, 2, 2, 0, 2);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_REASON, 1, 1, 0,
		1);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RECEIVE_SKB, 1, 1, 0,
		1);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_PURGE, 1, 1, 0, 1);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_HEAD, 1, 1, 0, 1);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_TAIL, 1, 1, 0, 1);
	socket_receive_queue_test_expect_stage(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COALESCE, 1, 1, 0,
		1);
	KUNIT_EXPECT_EQ(test, 0U,
			rust_socket_receive_queue_test_failure_count());
}

static noinline_for_stack void
socket_receive_queue_test_fail_socket_entry(struct kunit *test, u32 entry)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff *skb;
	u32 stage;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	for (stage = RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS; stage++) {
		skb = socket_receive_queue_test_skb(test, 32);
		rust_socket_receive_queue_test_fail_next(entry, stage);
		KUNIT_EXPECT_EQ(test, -ENOMEM,
				__sock_queue_rcv_skb(fixture->sk, skb));
		KUNIT_EXPECT_EQ(test, 0U,
				skb_queue_len(&fixture->sk->sk_receive_queue));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->data_ready));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&fixture->sk->sk_rmem_alloc));
		kfree_skb(skb);
	}
}

static noinline_for_stack void
socket_receive_queue_test_fail_reason_entry(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff *skb;
	u32 stage;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	for (stage = RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS; stage++) {
		skb = socket_receive_queue_test_skb(test, 32);
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_REASON, stage);
		KUNIT_EXPECT_EQ(test, SKB_NOT_DROPPED_YET,
				sock_queue_rcv_skb_reason(fixture->sk, skb));
		KUNIT_EXPECT_EQ(test, 0U,
				skb_queue_len(&fixture->sk->sk_receive_queue));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->data_ready));
		kfree_skb(skb);
	}
}

static noinline_for_stack void
socket_receive_queue_test_fail_receive_entry(struct kunit *test)
{
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff *skb;
	u32 stage;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	for (stage = RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS; stage++) {
		skb = socket_receive_queue_test_skb(test, 32);
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RECEIVE_SKB,
			stage);
		KUNIT_EXPECT_EQ(test, -ENOMEM,
				__sk_receive_skb(fixture->sk, skb, 0, 1,
						 false));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture->backlog_calls));
		KUNIT_EXPECT_NULL(test,
				  READ_ONCE(fixture->sk->sk_backlog.head));
		kfree_skb(skb);
	}
}

static noinline_for_stack void
socket_receive_queue_test_fail_queue_entries(struct kunit *test)
{
	struct sk_buff_head queue;
	struct sk_buff *skb;
	u32 stage;

	for (stage = RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS; stage++) {
		skb_queue_head_init(&queue);
		skb = socket_receive_queue_test_skb(test, 16);
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_PURGE, stage);
		skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
		KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));
		kfree_skb(skb);

		skb = socket_receive_queue_test_skb(test, 16);
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_HEAD, stage);
		skb_queue_head(&queue, skb);
		KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));
		kfree_skb(skb);

		skb = socket_receive_queue_test_skb(test, 16);
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_TAIL, stage);
		skb_queue_tail(&queue, skb);
		KUNIT_EXPECT_TRUE(test, skb_queue_empty(&queue));
		kfree_skb(skb);
	}

	skb_queue_head_init(&queue);
	skb = socket_receive_queue_test_skb(test, 16);
	skb_queue_tail(&queue, skb);
	rust_socket_receive_queue_test_fail_next(
		RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_PURGE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY);
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
	KUNIT_EXPECT_EQ(test, 1U, skb_queue_len(&queue));
	skb = skb_dequeue(&queue);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_receive_queue_test_fail_coalesce_entry(struct kunit *test)
{
	struct sk_buff *to, *from;
	bool fragstolen;
	int delta;
	u32 stage;

	for (stage = RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
	     stage <= RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS; stage++) {
		to = socket_receive_queue_test_page_skb(test, 32, 0xa5);
		from = socket_receive_queue_test_page_skb(test, 32, 0x5a);
		fragstolen = true;
		delta = 99;
		rust_socket_receive_queue_test_fail_next(
			RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COALESCE, stage);
		KUNIT_EXPECT_FALSE(test, skb_try_coalesce(to, from, &fragstolen,
							  &delta));
		KUNIT_EXPECT_FALSE(test, fragstolen);
		KUNIT_EXPECT_EQ(test, 99, delta);
		KUNIT_EXPECT_EQ(test, 32U, to->len);
		KUNIT_EXPECT_EQ(test, 0U, to->data_len);
		kfree_skb(from);
		kfree_skb(to);
	}
}

static noinline_for_stack void
socket_receive_queue_test_native_failures(struct kunit *test)
{
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);

	socket_receive_queue_test_fail_socket_entry(
		test, RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_SKB);
	socket_receive_queue_test_fail_reason_entry(test);
	socket_receive_queue_test_fail_receive_entry(test);
	socket_receive_queue_test_fail_queue_entries(test);
	socket_receive_queue_test_fail_coalesce_entry(test);

	rust_socket_receive_queue_test_capture(false);
	KUNIT_EXPECT_EQ(test, 15U,
			rust_socket_receive_queue_test_failure_count());
	KUNIT_EXPECT_EQ(test, 2U,
			rust_socket_receive_queue_test_count(
				RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_SKB,
				RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ROLLBACK));
}

static noinline_for_stack void
socket_receive_queue_test_order_socket(struct kunit *test)
{
	static const u32 queue_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DEV_CLEAR,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNER_SET,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DST_FORCE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROPCOUNT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_INSERT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DATA_READY,
	};
	static const u32 receive_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER_TRIM,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DEV_CLEAR,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_FULL,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_LOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNED,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_CALL,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_REF_DROP,
	};
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff *skb;
	u32 start;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);

	skb = socket_receive_queue_test_skb(test, 32);
	start = rust_socket_receive_queue_test_trace_count();
	KUNIT_EXPECT_EQ(test, 0, __sock_queue_rcv_skb(fixture->sk, skb));
	socket_receive_queue_test_expect_trace(test, start, queue_trace,
					       ARRAY_SIZE(queue_trace));

	skb = socket_receive_queue_test_skb(test, 32);
	sock_hold(fixture->sk);
	start = rust_socket_receive_queue_test_trace_count();
	KUNIT_EXPECT_EQ(test, NET_RX_SUCCESS,
			__sk_receive_skb(fixture->sk, skb, 0, 1, true));
	socket_receive_queue_test_expect_trace(test, start, receive_trace,
					       ARRAY_SIZE(receive_trace));
}

static noinline_for_stack void
socket_receive_queue_test_order_reason(struct kunit *test)
{
	static const u32 reason_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DEV_CLEAR,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNER_SET,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DST_FORCE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROPCOUNT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_INSERT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DATA_READY,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RESULT,
	};
	struct socket_receive_queue_test_fixture *fixture =
		socket_receive_queue_test_fixture_new(test, false);
	struct sk_buff *skb;
	u32 start;

	KUNIT_ASSERT_NOT_NULL(test, fixture);
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);

	skb = socket_receive_queue_test_skb(test, 32);
	start = rust_socket_receive_queue_test_trace_count();
	KUNIT_EXPECT_EQ(test, SKB_NOT_DROPPED_YET,
			sock_queue_rcv_skb_reason(fixture->sk, skb));
	socket_receive_queue_test_expect_trace(test, start, reason_trace,
					       ARRAY_SIZE(reason_trace));
}

static noinline_for_stack void
socket_receive_queue_test_order_purge(struct kunit *test)
{
	static const u32 purge_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_EMPTY,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_INIT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_SPLICE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_DEQUEUE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_FREE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_DEQUEUE,
	};
	struct sk_buff_head queue;
	struct sk_buff *skb;
	u32 start;

	skb_queue_head_init(&queue);
	skb = socket_receive_queue_test_skb(test, 32);
	skb_queue_tail(&queue, skb);
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);
	start = rust_socket_receive_queue_test_trace_count();
	skb_queue_purge_reason(&queue, SKB_DROP_REASON_QUEUE_PURGE);
	socket_receive_queue_test_expect_trace(test, start, purge_trace,
					       ARRAY_SIZE(purge_trace));
	rust_socket_receive_queue_test_capture(false);
}

static noinline_for_stack void
socket_receive_queue_test_order_insert(struct kunit *test)
{
	static const u32 insert_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_INSERT,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK,
	};
	struct sk_buff_head queue;
	struct sk_buff *skb;
	u32 start;

	skb_queue_head_init(&queue);
	skb = socket_receive_queue_test_skb(test, 16);
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);
	start = rust_socket_receive_queue_test_trace_count();
	skb_queue_head(&queue, skb);
	socket_receive_queue_test_expect_trace(test, start, insert_trace,
					       ARRAY_SIZE(insert_trace));
	skb = skb_dequeue(&queue);
	start = rust_socket_receive_queue_test_trace_count();
	skb_queue_tail(&queue, skb);
	socket_receive_queue_test_expect_trace(test, start, insert_trace,
					       ARRAY_SIZE(insert_trace));
	rust_socket_receive_queue_test_capture(false);
	skb = skb_dequeue(&queue);
	kfree_skb(skb);
}

static noinline_for_stack void
socket_receive_queue_test_order_coalesce(struct kunit *test)
{
	static const u32 coalesce_trace[] = {
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_CLONE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_PP,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_READABLE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_READABLE,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_LINEAR,
		RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RESULT,
	};
	struct sk_buff *to, *from;
	bool fragstolen;
	int delta;
	u32 start;

	to = socket_receive_queue_test_page_skb(test, 32, 0xa5);
	from = socket_receive_queue_test_page_skb(test, 32, 0x5a);
	rust_socket_receive_queue_test_scope(true);
	rust_socket_receive_queue_test_reset();
	rust_socket_receive_queue_test_capture(true);
	start = rust_socket_receive_queue_test_trace_count();
	KUNIT_EXPECT_TRUE(test,
			  skb_try_coalesce(to, from, &fragstolen, &delta));
	socket_receive_queue_test_expect_trace(test, start, coalesce_trace,
					       ARRAY_SIZE(coalesce_trace));
	rust_socket_receive_queue_test_capture(false);
	kfree_skb(from);
	kfree_skb(to);
}

static noinline_for_stack void
socket_receive_queue_test_native_order(struct kunit *test)
{
	socket_receive_queue_test_order_socket(test);
	socket_receive_queue_test_order_reason(test);
	socket_receive_queue_test_order_purge(test);
	socket_receive_queue_test_order_insert(test);
	socket_receive_queue_test_order_coalesce(test);
	rust_socket_receive_queue_test_capture(false);
}

#endif /* CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE */

static struct kunit_case socket_receive_queue_test_cases[] = {
	KUNIT_CASE(socket_receive_queue_test_socket_insertion),
	KUNIT_CASE(socket_receive_queue_test_schedule_failure),
	KUNIT_CASE(socket_receive_queue_test_receive_paths),
	KUNIT_CASE(socket_receive_queue_test_queue_order),
	KUNIT_CASE(socket_receive_queue_test_purge),
	KUNIT_CASE(socket_receive_queue_test_coalesce_linear),
	KUNIT_CASE(socket_receive_queue_test_coalesce_head),
	KUNIT_CASE(socket_receive_queue_test_coalesce_fragments),
	KUNIT_CASE(socket_receive_queue_test_coalesce_rejections),
	KUNIT_CASE(socket_receive_queue_test_concurrent),
#ifdef CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE
	KUNIT_CASE(socket_receive_queue_test_native_entries),
	KUNIT_CASE(socket_receive_queue_test_native_failures),
	KUNIT_CASE(socket_receive_queue_test_native_order),
#endif
	{}
};

static struct kunit_suite socket_receive_queue_test_suite = {
	.name = "socket_receive_queue_state",
	.test_cases = socket_receive_queue_test_cases,
};

kunit_test_suite(socket_receive_queue_test_suite);
