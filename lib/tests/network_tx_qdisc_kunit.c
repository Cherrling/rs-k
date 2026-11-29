// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/kthread.h>
#include <linux/network-tx-qdisc-rust.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/sched.h>
#include <linux/skbuff.h>
#include <net/hotdata.h>
#include <net/pkt_sched.h>
#include <net/sch_generic.h>

#define TX_TEST_WORKERS		4
#define TX_TEST_ITERATIONS	32
#define TX_TEST_TIMEOUT_MS	1000
#define TX_TEST_PAYLOAD		64

struct tx_test_priv {
	atomic_t transmitted;
	atomic_t busy_once;
	atomic_t select_count;
	int last_queue;
};

struct tx_test_worker {
	struct completion done;
	struct net_device *dev;
	unsigned int errors;
};

static netdev_tx_t tx_test_start_xmit(struct sk_buff *skb,
				      struct net_device *dev)
{
	struct tx_test_priv *priv = netdev_priv(dev);

	if (atomic_cmpxchg(&priv->busy_once, 1, 0) == 1)
		return NETDEV_TX_BUSY;

	priv->last_queue = skb_get_queue_mapping(skb);
	atomic_inc(&priv->transmitted);
	kfree_skb(skb);
	return NETDEV_TX_OK;
}

static u16 tx_test_select_queue(struct net_device *dev, struct sk_buff *skb,
				struct net_device *sb_dev)
{
	struct tx_test_priv *priv = netdev_priv(dev);
	unsigned int ticket = atomic_inc_return(&priv->select_count);

	return (ticket - 1) % dev->real_num_tx_queues;
}

static int tx_test_open(struct net_device *dev)
{
	netif_carrier_on(dev);
	return 0;
}

static int tx_test_stop(struct net_device *dev)
{
	netif_carrier_off(dev);
	return 0;
}

static const struct net_device_ops tx_test_ops = {
	.ndo_open = tx_test_open,
	.ndo_stop = tx_test_stop,
	.ndo_start_xmit = tx_test_start_xmit,
	.ndo_select_queue = tx_test_select_queue,
};

static void tx_test_setup(struct net_device *dev)
{
	ether_setup(dev);
	dev->netdev_ops = &tx_test_ops;
	dev->needed_headroom = 32;
}

static struct net_device *tx_test_alloc(const char *name, unsigned int txqs,
					bool noqueue)
{
	struct tx_test_priv *priv;
	struct net_device *dev;

	dev = alloc_netdev_mqs(sizeof(*priv), name, NET_NAME_UNKNOWN,
			       tx_test_setup, txqs, 1);
	if (!dev)
		return NULL;

	priv = netdev_priv(dev);
	atomic_set(&priv->transmitted, 0);
	atomic_set(&priv->busy_once, 0);
	atomic_set(&priv->select_count, 0);
	priv->last_queue = -1;
	dev->tx_queue_len = noqueue ? 0 : 1000;
	return dev;
}

static struct net_device *tx_test_open_device(const char *name,
					      unsigned int txqs,
					      bool noqueue)
{
	struct net_device *dev = tx_test_alloc(name, txqs, noqueue);
	int ret;

	if (!dev)
		return NULL;
	ret = register_netdev(dev);
	if (ret) {
		free_netdev(dev);
		return NULL;
	}
	rtnl_lock();
	ret = dev_open(dev, NULL);
	rtnl_unlock();
	if (ret) {
		unregister_netdev(dev);
		free_netdev(dev);
		return NULL;
	}
	netif_carrier_on(dev);
	return dev;
}

static void tx_test_close_device(struct net_device *dev)
{
	rtnl_lock();
	dev_close(dev);
	rtnl_unlock();
	unregister_netdev(dev);
	free_netdev(dev);
}

static struct sk_buff *tx_test_skb(struct net_device *dev)
{
	struct sk_buff *skb;

	skb = alloc_skb(TX_TEST_PAYLOAD + 128, GFP_KERNEL);
	if (!skb)
		return NULL;
	skb_reserve(skb, 96);
	skb_put_zero(skb, TX_TEST_PAYLOAD);
	skb->dev = dev;
	skb->protocol = htons(ETH_P_IP);
	skb->ip_summed = CHECKSUM_NONE;
	skb_reset_mac_header(skb);
	skb_reset_network_header(skb);
	skb_reset_transport_header(skb);
	return skb;
}

static bool tx_test_wait_transmitted(struct net_device *dev,
				     unsigned int expected)
{
	struct tx_test_priv *priv = netdev_priv(dev);
	unsigned int iteration;

	for (iteration = 0; iteration < TX_TEST_TIMEOUT_MS; iteration++) {
		if (atomic_read(&priv->transmitted) >= expected)
			return true;
		msleep(1);
	}
	return false;
}

static void tx_test_qdisc_reset(struct Qdisc *q)
{
	bool nolock = q->flags & TCQ_F_NOLOCK;

	if (nolock)
		spin_lock_bh(&q->seqlock);
	spin_lock_bh(qdisc_lock(q));
	qdisc_reset(q);
	spin_unlock_bh(qdisc_lock(q));
	if (nolock) {
		clear_bit(__QDISC_STATE_MISSED, &q->state);
		clear_bit(__QDISC_STATE_DRAINING, &q->state);
		spin_unlock_bh(&q->seqlock);
	}
}

static void tx_test_qdisc_put(struct Qdisc *q)
{
	rtnl_lock();
	qdisc_put(q);
	rtnl_unlock();
}

static void tx_test_queue_selection(struct kunit *test)
{
	struct net_device *dev = tx_test_alloc("rtq%d", 4, false);
	struct tx_test_priv *priv;
	struct netdev_queue *txq;
	struct sk_buff *skb;
	u16 queue;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	queue = dev_pick_tx_zero(dev, skb, NULL);
	KUNIT_EXPECT_EQ(test, 0, queue);
	txq = netdev_core_pick_tx(dev, skb, NULL);
	KUNIT_ASSERT_NOT_NULL(test, txq);
	KUNIT_EXPECT_PTR_EQ(test, netdev_get_tx_queue(dev, 0), txq);
	KUNIT_EXPECT_EQ(test, 0, skb_get_queue_mapping(skb));

	txq = netdev_core_pick_tx(dev, skb, NULL);
	KUNIT_EXPECT_PTR_EQ(test, netdev_get_tx_queue(dev, 1), txq);
	KUNIT_EXPECT_EQ(test, 1, skb_get_queue_mapping(skb));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&priv->select_count));

	kfree_skb(skb);
	free_netdev(dev);
}

static void tx_test_qdisc_create_reset(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtc%d", 1, false);
	struct netdev_queue *txq;
	struct sk_buff *skbs[3];
	struct Qdisc *q;
	struct sk_buff *to_free = NULL;
	unsigned int index;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	txq = netdev_get_tx_queue(dev, 0);
	rtnl_lock();
	q = qdisc_create_dflt(txq, &pfifo_fast_ops, TC_H_ROOT, NULL);
	rtnl_unlock();
	KUNIT_ASSERT_NOT_NULL(test, q);

	for (index = 0; index < ARRAY_SIZE(skbs); index++) {
		skbs[index] = tx_test_skb(dev);
		KUNIT_ASSERT_NOT_NULL(test, skbs[index]);
		ret = q->enqueue(skbs[index], q, &to_free);
		KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	}
	KUNIT_EXPECT_EQ(test, 3, qdisc_qlen_sum(q));

	tx_test_qdisc_reset(q);
	KUNIT_EXPECT_EQ(test, 0, qdisc_qlen_sum(q));
	KUNIT_EXPECT_EQ(test, 0U, q->qstats.backlog);
	tx_test_qdisc_put(q);
	tx_test_close_device(dev);
}

static void tx_test_noqueue_transmit(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtn%d", 1, true);
	struct tx_test_priv *priv;
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	ret = dev_queue_xmit(skb);
	KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&priv->transmitted));
	KUNIT_EXPECT_EQ(test, 0, priv->last_queue);
	tx_test_close_device(dev);
}

static void tx_test_qdisc_transmit(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtx%d", 2, false);
	struct tx_test_priv *priv;
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	ret = dev_queue_xmit(skb);
	KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&priv->transmitted));
	KUNIT_EXPECT_GE(test, priv->last_queue, 0);
	KUNIT_EXPECT_LT(test, priv->last_queue,
			(int)dev->real_num_tx_queues);
	tx_test_close_device(dev);
}

static void tx_test_stopped_queue(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rts%d", 1, false);
	struct tx_test_priv *priv;
	struct netdev_queue *txq;
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	txq = netdev_get_tx_queue(dev, 0);
	local_bh_disable();
	netif_tx_stop_queue(txq);
	local_bh_enable();

	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	ret = dev_queue_xmit(skb);
	KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&priv->transmitted));

	local_bh_disable();
	netif_tx_wake_queue(txq);
	local_bh_enable();
	KUNIT_EXPECT_TRUE(test, tx_test_wait_transmitted(dev, 1));
	tx_test_close_device(dev);
}

static void tx_test_busy_requeue(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtb%d", 1, false);
	struct tx_test_priv *priv;
	struct sk_buff *skb;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	atomic_set(&priv->busy_once, 1);
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);

	ret = dev_queue_xmit(skb);
	KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	KUNIT_EXPECT_TRUE(test, tx_test_wait_transmitted(dev, 1));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&priv->transmitted));
	tx_test_close_device(dev);
}

static void tx_test_direct_transmit(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtd%d", 2, true);
	struct tx_test_priv *priv = netdev_priv(dev);
	struct sk_buff *skb;
	int ret;

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&priv->transmitted));
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	ret = __dev_direct_xmit(skb, 1);
	KUNIT_EXPECT_EQ(test, NETDEV_TX_OK, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&priv->transmitted));
	KUNIT_EXPECT_EQ(test, 1, priv->last_queue);

	rtnl_lock();
	dev_close(dev);
	rtnl_unlock();
	skb = tx_test_skb(dev);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	ret = __dev_direct_xmit(skb, 0);
	KUNIT_EXPECT_EQ(test, NET_XMIT_DROP, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&priv->transmitted));
	unregister_netdev(dev);
	free_netdev(dev);
}

#ifdef CONFIG_RUST_NETWORK_TX_QDISC
static void tx_test_budget_batch(struct kunit *test)
{
	struct net_device *dev = tx_test_open_device("rtp%d", 1, false);
	struct netdev_queue *txq = netdev_get_tx_queue(dev, 0);
	struct sk_buff *to_free = NULL;
	struct sk_buff *batch;
	struct sk_buff *skb;
	struct Qdisc *q;
	bool validate;
	int packets;
	int ret;
	int count = 0;
	int index;

	rtnl_lock();
	q = qdisc_create_dflt(txq, &pfifo_fast_ops, TC_H_ROOT, NULL);
	rtnl_unlock();
	KUNIT_ASSERT_NOT_NULL(test, q);
	q->flags |= TCQ_F_ONETXQUEUE;
#ifdef CONFIG_BQL
	txq->dql.limit = DQL_MAX_LIMIT;
	txq->dql.adj_limit = DQL_MAX_LIMIT;
	txq->dql.num_queued = 0;
#endif
	for (index = 0; index < 4; index++) {
		skb = tx_test_skb(dev);
		KUNIT_ASSERT_NOT_NULL(test, skb);
		ret = q->enqueue(skb, q, &to_free);
		KUNIT_EXPECT_EQ(test, NET_XMIT_SUCCESS, ret);
	}

	batch = dequeue_skb(q, &validate, &packets, 2);
	KUNIT_ASSERT_NOT_NULL(test, batch);
	KUNIT_EXPECT_EQ(test, 3, packets);
	for (skb = batch; skb; skb = skb->next)
		count++;
	KUNIT_EXPECT_EQ(test, 3, count);
	kfree_skb_list(batch);

	tx_test_qdisc_reset(q);
	tx_test_qdisc_put(q);
	tx_test_close_device(dev);
}

static void tx_test_failure_injection(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_TX_QDISC_TEST_FAIL_ALLOC,
		RUST_TX_QDISC_TEST_FAIL_CPU_BSTATS,
		RUST_TX_QDISC_TEST_FAIL_CPU_QSTATS,
		RUST_TX_QDISC_TEST_FAIL_INIT,
	};
	struct net_device *dev = tx_test_open_device("rtf%d", 1, false);
	struct netdev_queue *txq;
	struct Qdisc *q;
	unsigned int index;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	txq = netdev_get_tx_queue(dev, 0);
	rust_network_tx_qdisc_test_reset();
	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		rust_network_tx_qdisc_test_fail_next(stages[index]);
		rtnl_lock();
		q = qdisc_create_dflt(txq, &pfifo_fast_ops, TC_H_ROOT, NULL);
		rtnl_unlock();
		KUNIT_EXPECT_NULL(test, q);
	}
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(stages),
			rust_network_tx_qdisc_test_failure_count());
	rust_network_tx_qdisc_test_reset();
	tx_test_close_device(dev);
}
#endif

static int tx_test_worker(void *data)
{
	struct tx_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < TX_TEST_ITERATIONS; iteration++) {
		struct sk_buff *skb = tx_test_skb(worker->dev);
		int ret;

		if (!skb) {
			worker->errors++;
			break;
		}
		ret = dev_queue_xmit(skb);
		if (ret != NET_XMIT_SUCCESS)
			worker->errors++;
	}

	complete(&worker->done);
	return 0;
}

static void tx_test_concurrent_transmit(struct kunit *test)
{
	struct tx_test_worker workers[TX_TEST_WORKERS] = {};
	struct task_struct *tasks[TX_TEST_WORKERS] = {};
	struct net_device *dev = tx_test_open_device("rtw%d", 4, false);
	struct tx_test_priv *priv;
	bool timed_out = false;
	unsigned int baseline;
	unsigned int index;
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	priv = netdev_priv(dev);
	baseline = atomic_read(&priv->transmitted);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].dev = dev;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(tx_test_worker, &workers[index],
					   "tx-qdisc-kunit-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 TX_TEST_TIMEOUT_MS * HZ / 1000))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		ret = kthread_stop_put(tasks[index]);
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_TRUE(test, tx_test_wait_transmitted(
		dev, baseline + TX_TEST_WORKERS * TX_TEST_ITERATIONS));
	KUNIT_EXPECT_GE(test, atomic_read(&priv->transmitted),
			baseline + TX_TEST_WORKERS * TX_TEST_ITERATIONS);
	tx_test_close_device(dev);
}

static struct kunit_case network_tx_qdisc_test_cases[] = {
	KUNIT_CASE(tx_test_queue_selection),
	KUNIT_CASE(tx_test_qdisc_create_reset),
	KUNIT_CASE(tx_test_noqueue_transmit),
	KUNIT_CASE(tx_test_qdisc_transmit),
	KUNIT_CASE(tx_test_stopped_queue),
	KUNIT_CASE(tx_test_busy_requeue),
	KUNIT_CASE(tx_test_direct_transmit),
#ifdef CONFIG_RUST_NETWORK_TX_QDISC
	KUNIT_CASE(tx_test_budget_batch),
	KUNIT_CASE(tx_test_failure_injection),
#endif
	KUNIT_CASE(tx_test_concurrent_transmit),
	{}
};

static struct kunit_suite network_tx_qdisc_test_suite = {
	.name = "network_tx_qdisc",
	.test_cases = network_tx_qdisc_test_cases,
};

kunit_test_suite(network_tx_qdisc_test_suite);
