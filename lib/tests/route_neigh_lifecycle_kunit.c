// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/kthread.h>
#include <linux/route-neigh-lifecycle-rust.h>
#include <linux/rtnetlink.h>
#include <net/arp.h>
#include <net/dst.h>
#include <net/neighbour.h>

#define ROUTE_NEIGH_TEST_WORKERS		4
#define ROUTE_NEIGH_TEST_ITERATIONS	64
#define ROUTE_NEIGH_TEST_TIMEOUT_MS	1000
#define ROUTE_NEIGH_TEST_PAYLOAD		64

struct route_neigh_dst_ctx {
	struct kmem_cache *cache;
	struct dst_ops ops;
	struct net_device *dev;
	struct dst_entry *dst;
	atomic_t allocated;
	atomic_t destroyed;
	atomic_t ifdown;
};

struct route_neigh_ctx {
	struct net_device *dev;
	struct neighbour *neigh;
	__be32 key;
	atomic_t transmitted;
	atomic_t constructed;
	atomic_t destroyed;
};

struct route_neigh_worker {
	struct completion done;
	struct net_device *dev;
	__be32 key;
	unsigned int errors;
};

static void route_neigh_dst_destroy(struct dst_entry *dst)
{
	struct route_neigh_dst_ctx *ctx;

	ctx = container_of(dst->ops, struct route_neigh_dst_ctx, ops);
	atomic_inc(&ctx->destroyed);
}

static void route_neigh_dst_ifdown(struct dst_entry *dst,
				   struct net_device *dev)
{
	struct route_neigh_dst_ctx *ctx;

	ctx = container_of(dst->ops, struct route_neigh_dst_ctx, ops);
	atomic_inc(&ctx->ifdown);
}

static struct route_neigh_ctx *route_neigh_priv(struct net_device *dev)
{
	return *(struct route_neigh_ctx **)netdev_priv(dev);
}

static netdev_tx_t route_neigh_test_xmit(struct sk_buff *skb,
					 struct net_device *dev)
{
	struct route_neigh_ctx *ctx = route_neigh_priv(dev);

	atomic_inc(&ctx->transmitted);
	kfree_skb(skb);
	return NETDEV_TX_OK;
}

static int route_neigh_test_open(struct net_device *dev)
{
	netif_carrier_on(dev);
	return 0;
}

static int route_neigh_test_stop(struct net_device *dev)
{
	netif_carrier_off(dev);
	return 0;
}

static int route_neigh_test_construct(struct net_device *dev,
				      struct neighbour *neigh)
{
	struct route_neigh_ctx *ctx = route_neigh_priv(dev);

	atomic_inc(&ctx->constructed);
	return 0;
}

static void route_neigh_test_destroy(struct net_device *dev,
				     struct neighbour *neigh)
{
	struct route_neigh_ctx *ctx = route_neigh_priv(dev);

	atomic_inc(&ctx->destroyed);
}

static const struct net_device_ops route_neigh_test_ops = {
	.ndo_open = route_neigh_test_open,
	.ndo_stop = route_neigh_test_stop,
	.ndo_start_xmit = route_neigh_test_xmit,
	.ndo_neigh_construct = route_neigh_test_construct,
	.ndo_neigh_destroy = route_neigh_test_destroy,
};

static void route_neigh_test_setup(struct net_device *dev)
{
	ether_setup(dev);
	dev->netdev_ops = &route_neigh_test_ops;
	dev->tx_queue_len = 0;
}

static void route_neigh_dst_cleanup(void *data)
{
	struct route_neigh_dst_ctx *ctx = data;

	if (ctx->dst)
		dst_release_immediate(ctx->dst);
	if (ctx->dev)
		free_netdev(ctx->dev);
	if (ctx->cache) {
		dst_entries_destroy(&ctx->ops);
		kmem_cache_destroy(ctx->cache);
	}
	rcu_barrier();
}

static struct route_neigh_dst_ctx *
route_neigh_dst_prepare(struct kunit *test, u16 flags)
{
	struct route_neigh_dst_ctx *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->cache = kmem_cache_create("route_neigh_dst", sizeof(struct dst_entry),
				       0, 0, NULL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->cache);
	ctx->ops.family = AF_UNSPEC;
	ctx->ops.destroy = route_neigh_dst_destroy;
	ctx->ops.ifdown = route_neigh_dst_ifdown;
	ctx->ops.kmem_cachep = ctx->cache;
	KUNIT_ASSERT_EQ(test, 0, dst_entries_init(&ctx->ops));
	KUNIT_ASSERT_EQ(test, 0, kunit_add_action(test, route_neigh_dst_cleanup,
						  ctx));

	ctx->dev = alloc_netdev(0, "rnd%d", NET_NAME_UNKNOWN, route_neigh_test_setup);
	KUNIT_ASSERT_NOT_NULL(test, ctx->dev);
	ctx->dst = dst_alloc(&ctx->ops, ctx->dev, DST_OBSOLETE_NONE, flags);
	KUNIT_ASSERT_NOT_NULL(test, ctx->dst);
	atomic_inc(&ctx->allocated);
	return ctx;
}

static void route_neigh_cleanup(void *data)
{
	struct route_neigh_ctx *ctx = data;

	if (ctx->neigh) {
		neigh_release(ctx->neigh);
		ctx->neigh = NULL;
	}
	if (ctx->dev) {
		unregister_netdev(ctx->dev);
		free_netdev(ctx->dev);
	}
	rcu_barrier();
}

static struct route_neigh_ctx *
route_neigh_prepare(struct kunit *test)
{
	struct route_neigh_ctx *ctx;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->dev = alloc_netdev(sizeof(struct route_neigh_ctx *), "rnn%d",
				NET_NAME_UNKNOWN,
				route_neigh_test_setup);
	KUNIT_ASSERT_NOT_NULL(test, ctx->dev);
	*((struct route_neigh_ctx **)netdev_priv(ctx->dev)) = ctx;
	ctx->dev->needed_headroom = 64;
	KUNIT_ASSERT_EQ(test, 0, register_netdev(ctx->dev));
	KUNIT_ASSERT_EQ(test, 0, kunit_add_action(test, route_neigh_cleanup, ctx));
	rtnl_lock();
	ret = dev_open(ctx->dev, NULL);
	rtnl_unlock();
	KUNIT_ASSERT_EQ(test, 0, ret);
	netif_carrier_on(ctx->dev);

	ctx->key = htonl(0x0a000001);
	rtnl_lock();
	ctx->neigh = __neigh_create(&arp_tbl, &ctx->key, ctx->dev, true);
	rtnl_unlock();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(ctx->neigh));
	return ctx;
}

static struct sk_buff *route_neigh_test_skb(struct net_device *dev)
{
	struct sk_buff *skb;

	skb = alloc_skb(ROUTE_NEIGH_TEST_PAYLOAD + 192, GFP_KERNEL);
	if (!skb)
		return NULL;
	skb_reserve(skb, 128);
	skb_put_zero(skb, ROUTE_NEIGH_TEST_PAYLOAD);
	skb->dev = dev;
	skb->protocol = htons(ETH_P_IP);
	skb->ip_summed = CHECKSUM_NONE;
	skb_reset_mac_header(skb);
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	return skb;
}

static void route_neigh_dst_alloc_release(struct kunit *test)
{
	struct route_neigh_dst_ctx *ctx;

	ctx = route_neigh_dst_prepare(test, 0);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_EXPECT_PTR_EQ(test, ctx->dev, dst_dev(ctx->dst));
	KUNIT_EXPECT_EQ(test, DST_OBSOLETE_NONE, ctx->dst->obsolete);
	KUNIT_EXPECT_NOT_NULL(test, ctx->dst->input);
	KUNIT_EXPECT_TRUE(test, ctx->dst->output == dst_discard_out);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->allocated));
	KUNIT_EXPECT_EQ(test, 1, dst_entries_get_slow(&ctx->ops));

	dst_release_immediate(ctx->dst);
	ctx->dst = NULL;
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->destroyed));
	KUNIT_EXPECT_EQ(test, 0, dst_entries_get_slow(&ctx->ops));
}

static void route_neigh_dst_dev_put(struct kunit *test)
{
	struct route_neigh_dst_ctx *ctx;
	struct net_device *old_dev;

	ctx = route_neigh_dst_prepare(test, 0);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	old_dev = ctx->dev;
	dst_dev_put(ctx->dst);
	KUNIT_EXPECT_EQ(test, DST_OBSOLETE_DEAD, ctx->dst->obsolete);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->ifdown));
	KUNIT_EXPECT_PTR_NE(test, old_dev, dst_dev(ctx->dst));
}

static void route_neigh_dst_rcu_release(struct kunit *test)
{
	struct route_neigh_dst_ctx *ctx;

	ctx = route_neigh_dst_prepare(test, 0);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	dst_release(ctx->dst);
	ctx->dst = NULL;
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->destroyed));
}

#ifdef CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE
static void route_neigh_dst_failure(struct kunit *test)
{
	struct route_neigh_dst_ctx *ctx;
	struct dst_entry *dst;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->cache = kmem_cache_create("route_neigh_fail", sizeof(struct dst_entry),
				       0, 0, NULL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->cache);
	ctx->ops.family = AF_UNSPEC;
	ctx->ops.kmem_cachep = ctx->cache;
	KUNIT_ASSERT_EQ(test, 0, dst_entries_init(&ctx->ops));
	KUNIT_ASSERT_EQ(test, 0, kunit_add_action(test, route_neigh_dst_cleanup,
						  ctx));

	rust_route_neigh_test_reset();
	rust_route_neigh_test_fail_next(RUST_ROUTE_NEIGH_TEST_FAIL_DST_ALLOC);
	dst = dst_alloc(&ctx->ops, NULL, DST_OBSOLETE_NONE, DST_NOCOUNT);
	KUNIT_EXPECT_NULL(test, dst);
	KUNIT_EXPECT_EQ(test, 1, rust_route_neigh_test_failure_count());
	rust_route_neigh_test_reset();
}
#endif

static void route_neigh_lookup_create(struct kunit *test)
{
	struct route_neigh_ctx *ctx;
	struct neighbour *lookup;

	ctx = route_neigh_prepare(test);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->neigh->dead);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->constructed));

	lookup = neigh_lookup(&arp_tbl, &ctx->key, ctx->dev);
	KUNIT_ASSERT_NOT_NULL(test, lookup);
	KUNIT_EXPECT_PTR_EQ(test, ctx->neigh, lookup);
	neigh_release(lookup);
}

static void route_neigh_event_send(struct kunit *test)
{
	struct route_neigh_ctx *ctx;
	int ret;

	ctx = route_neigh_prepare(test);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	write_lock_bh(&ctx->neigh->lock);
	ctx->neigh->nud_state = NUD_NONE;
	write_unlock_bh(&ctx->neigh->lock);

	ret = __neigh_event_send(ctx->neigh, NULL, false);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_NE(test, 0,
			ctx->neigh->nud_state & (NUD_INCOMPLETE | NUD_PROBE));
}

static void route_neigh_resolve_output(struct kunit *test)
{
	struct route_neigh_ctx *ctx;
	struct sk_buff *skb;
	int ret;

	ctx = route_neigh_prepare(test);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	write_lock_bh(&ctx->neigh->lock);
	ctx->neigh->nud_state = NUD_STALE;
	write_unlock_bh(&ctx->neigh->lock);

	skb = route_neigh_test_skb(ctx->dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	ret = neigh_resolve_output(ctx->neigh, skb);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->transmitted));
}

static int route_neigh_worker_thread(void *data)
{
	struct route_neigh_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < ROUTE_NEIGH_TEST_ITERATIONS; iteration++) {
		struct neighbour *neigh;

		neigh = neigh_lookup(&arp_tbl, &worker->key, worker->dev);
		if (!neigh)
			worker->errors++;
		else
			neigh_release(neigh);
	}

	complete(&worker->done);
	return 0;
}

static void route_neigh_concurrent_lookup(struct kunit *test)
{
	struct route_neigh_worker workers[ROUTE_NEIGH_TEST_WORKERS] = {};
	struct task_struct *tasks[ROUTE_NEIGH_TEST_WORKERS] = {};
	struct route_neigh_ctx *ctx;
	bool timed_out = false;
	unsigned int index;
	int ret;

	ctx = route_neigh_prepare(test);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].dev = ctx->dev;
		workers[index].key = ctx->key;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(route_neigh_worker_thread,
					   &workers[index], "route-neigh-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 ROUTE_NEIGH_TEST_TIMEOUT_MS *
						 HZ / 1000))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		ret = kthread_stop_put(tasks[index]);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case route_neigh_lifecycle_test_cases[] = {
	KUNIT_CASE(route_neigh_dst_alloc_release),
	KUNIT_CASE(route_neigh_dst_dev_put),
	KUNIT_CASE(route_neigh_dst_rcu_release),
#ifdef CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE
	KUNIT_CASE(route_neigh_dst_failure),
#endif
	KUNIT_CASE(route_neigh_lookup_create),
	KUNIT_CASE(route_neigh_event_send),
	KUNIT_CASE(route_neigh_resolve_output),
	KUNIT_CASE(route_neigh_concurrent_lookup),
	{}
};

static struct kunit_suite route_neigh_lifecycle_test_suite = {
	.name = "route_neigh_lifecycle",
	.test_cases = route_neigh_lifecycle_test_cases,
};

kunit_test_suite(route_neigh_lifecycle_test_suite);
