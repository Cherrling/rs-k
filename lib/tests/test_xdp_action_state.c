// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/bpf.h>
#include <linux/completion.h>
#include <linux/filter.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/netdevice.h>
#include <linux/skbuff.h>
#include <linux/xdp-action-state-rust.h>
#include <net/net_namespace.h>

#define XDP_ACTION_TEST_WORKERS 4
#define XDP_ACTION_TEST_ITERATIONS 256
#define XDP_ACTION_TEST_WAIT (5 * HZ)
#define XDP_ACTION_TEST_INVALID 5
#define XDP_ACTION_TEST_OUT_OF_RANGE 1024

struct xdp_action_test_expectation {
	u32 act;
	int redirect_error;
	u32 final_action;
	u32 disposition;
	bool free_owned;
	bool warn;
	bool exception;
};

static struct bpf_prog xdp_action_test_prog;
static struct bpf_prog_aux xdp_action_test_aux;
static atomic_t workers_done;
static atomic_t workers_errors;
static struct completion workers_complete;

static void xdp_action_test_init_prog(void)
{
	memset(&xdp_action_test_prog, 0, sizeof(xdp_action_test_prog));
	memset(&xdp_action_test_aux, 0, sizeof(xdp_action_test_aux));
	xdp_action_test_prog.aux = &xdp_action_test_aux;
	xdp_action_test_aux.id = 1;
	strscpy(xdp_action_test_aux.name, "xdp-action-test",
		sizeof(xdp_action_test_aux.name));
}

static void xdp_action_test_plan(struct kunit *test)
{
	static const struct xdp_action_test_expectation expectations[] = {
		{
			.act = XDP_ABORTED,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_DROP,
			.free_owned = true,
			.exception = true,
		},
		{
			.act = XDP_DROP,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_DROP,
			.free_owned = true,
		},
		{
			.act = XDP_PASS,
			.final_action = XDP_PASS,
			.disposition = RUST_XDP_ACTION_TEST_PASS,
		},
		{
			.act = XDP_TX,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_TRANSMIT,
		},
		{
			.act = XDP_REDIRECT,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_REDIRECT,
		},
		{
			.act = XDP_REDIRECT,
			.redirect_error = -EIO,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_REDIRECT,
			.free_owned = true,
		},
		{
			.act = XDP_ACTION_TEST_INVALID,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_DROP,
			.free_owned = true,
			.warn = true,
			.exception = true,
		},
		{
			.act = XDP_ACTION_TEST_OUT_OF_RANGE,
			.final_action = XDP_DROP,
			.disposition = RUST_XDP_ACTION_TEST_DROP,
			.free_owned = true,
			.warn = true,
			.exception = true,
		},
	};
	int index;

	for (index = 0; index < ARRAY_SIZE(expectations); index++) {
		const struct xdp_action_test_expectation *expected =
			&expectations[index];
		struct rust_xdp_action_test_plan plan;
		u32 act = expected->act;
		int error = expected->redirect_error;
		bool planned;

		planned = rust_xdp_action_test_plan(act, error, &plan);
		KUNIT_ASSERT_TRUE(test, planned);
		KUNIT_EXPECT_EQ(test, expected->final_action,
				plan.final_action);
		KUNIT_EXPECT_EQ(test, expected->disposition, plan.disposition);
		KUNIT_EXPECT_EQ(test, expected->free_owned, plan.free_owned);
		KUNIT_EXPECT_EQ(test, expected->warn, plan.warn);
		KUNIT_EXPECT_EQ(test, expected->exception, plan.exception);
	}

	KUNIT_EXPECT_FALSE(test, rust_xdp_action_test_plan(XDP_PASS, 0, NULL));
}

static void xdp_action_test_public_entry(struct kunit *test)
{
	struct sk_buff *skb;
	struct sk_buff *original;

	skb = alloc_skb(64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	original = skb;

	KUNIT_EXPECT_EQ(test, XDP_PASS, do_xdp_generic(NULL, &skb));
	KUNIT_EXPECT_PTR_EQ(test, original, skb);
	KUNIT_EXPECT_PTR_EQ(test, NULL, current->bpf_net_context);
	kfree_skb(skb);
}

static int xdp_action_test_create_prog(struct bpf_prog **prog, u32 verdict)
{
	struct sock_filter instruction = BPF_STMT(BPF_RET | BPF_K, verdict);
	struct sock_fprog_kern fprog = {
		.len = 1,
		.filter = &instruction,
	};

	return bpf_prog_create(prog, &fprog);
}

static struct sk_buff *xdp_action_test_skb(struct net_device *dev)
{
	struct sk_buff *skb;
	struct ethhdr *eth;

	skb = alloc_skb(XDP_PACKET_HEADROOM + 256, GFP_KERNEL);
	if (!skb)
		return NULL;

	skb_reserve(skb, XDP_PACKET_HEADROOM);
	eth = skb_put(skb, ETH_HLEN + 64);
	ether_addr_copy(eth->h_dest, dev->dev_addr);
	eth->h_proto = htons(ETH_P_IP);
	skb->dev = dev;
	skb->protocol = eth->h_proto;
	skb_reset_mac_header(skb);
	return skb;
}

static void xdp_action_test_program_actions(struct kunit *test)
{
	static const struct {
		u32 verdict;
		int expected;
		bool keep;
	} cases[] = {
		{ XDP_PASS, XDP_PASS, true },
		{ XDP_DROP, XDP_DROP, false },
		{ XDP_ABORTED, XDP_DROP, false },
		{ XDP_REDIRECT, XDP_DROP, false },
		{ XDP_ACTION_TEST_INVALID, XDP_DROP, false },
	};
	struct net_device *dev;
	int index;

	dev = dev_get_by_name(&init_net, "lo");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	for (index = 0; index < ARRAY_SIZE(cases); index++) {
		struct bpf_prog *prog;
		struct sk_buff *skb;
		struct sk_buff *pointer;
		int error;

		error = xdp_action_test_create_prog(&prog,
						    cases[index].verdict);
		KUNIT_ASSERT_EQ(test, 0, error);
		skb = xdp_action_test_skb(dev);
		KUNIT_ASSERT_NOT_NULL(test, skb);
		skb_get(skb);
		pointer = skb;

		KUNIT_EXPECT_EQ(test, cases[index].expected,
				do_xdp_generic(prog, &pointer));
		if (cases[index].keep) {
			KUNIT_EXPECT_EQ(test, 2, refcount_read(&skb->users));
			KUNIT_EXPECT_PTR_EQ(test, skb, pointer);
			kfree_skb(skb);
		} else {
			KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
			KUNIT_EXPECT_PTR_EQ(test, NULL, pointer);
		}
		KUNIT_EXPECT_PTR_EQ(test, NULL, current->bpf_net_context);

		kfree_skb(skb);
		bpf_prog_destroy(prog);
	}

	dev_put(dev);
}

static void xdp_action_test_drop_ownership(struct kunit *test)
{
	static const u32 actions[] = {
		XDP_DROP,
		XDP_ABORTED,
		XDP_ACTION_TEST_INVALID,
		XDP_ACTION_TEST_OUT_OF_RANGE,
	};
	struct net_device *dev;
	int index;

	xdp_action_test_init_prog();
	dev = dev_get_by_name(&init_net, "lo");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	for (index = 0; index < ARRAY_SIZE(actions); index++) {
		struct sk_buff *skb;
		struct sk_buff *pointer;

		skb = alloc_skb(64, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, skb);
		skb->dev = dev;
		skb_get(skb);
		pointer = skb;

		rust_xdp_action_test_drop(&pointer, &xdp_action_test_prog,
					  actions[index]);
		KUNIT_EXPECT_PTR_EQ(test, NULL, pointer);
		KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
		kfree_skb(skb);
	}

	dev_put(dev);
}

static int xdp_action_test_worker(void *data)
{
	int iteration;

	for (iteration = 0; iteration < XDP_ACTION_TEST_ITERATIONS;
	     iteration++) {
		struct rust_xdp_action_test_plan plan;
		int redirect_error = iteration & 1 ? -EIO : 0;

		if (!rust_xdp_action_test_plan(XDP_REDIRECT, redirect_error,
					       &plan) ||
		    plan.final_action != XDP_DROP ||
		    plan.disposition != RUST_XDP_ACTION_TEST_REDIRECT ||
		    plan.free_owned != !!redirect_error) {
			atomic_inc(&workers_errors);
			break;
		}
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void xdp_action_test_stop_workers(struct task_struct **tasks)
{
	int index;

	for (index = 0; index < XDP_ACTION_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(tasks[index]))
			kthread_stop(tasks[index]);
	}
}

static void xdp_action_test_concurrent(struct kunit *test)
{
	struct task_struct *tasks[XDP_ACTION_TEST_WORKERS] = {};
	unsigned long ok;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	atomic_set(&workers_done, 0);
	atomic_set(&workers_errors, 0);
	init_completion(&workers_complete);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(xdp_action_test_worker, NULL,
					   "xdp-action-%d", index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			tasks[index] = NULL;
			goto out_stop;
		}
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		ok = wait_for_completion_timeout(&workers_complete,
						 XDP_ACTION_TEST_WAIT);
		if (!ok) {
			KUNIT_FAIL(test, "worker completion timed out");
			goto out_stop;
		}
	}

	KUNIT_EXPECT_EQ(test, XDP_ACTION_TEST_WORKERS,
			atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers_errors));

out_stop:
	xdp_action_test_stop_workers(tasks);
}

static struct kunit_case xdp_action_state_test_cases[] = {
	KUNIT_CASE(xdp_action_test_plan),
	KUNIT_CASE(xdp_action_test_public_entry),
	KUNIT_CASE(xdp_action_test_program_actions),
	KUNIT_CASE(xdp_action_test_drop_ownership),
	KUNIT_CASE(xdp_action_test_concurrent),
	{}
};

static struct kunit_suite xdp_action_state_test_suite = {
	.name = "xdp-action-state",
	.test_cases = xdp_action_state_test_cases,
};

kunit_test_suite(xdp_action_state_test_suite);
