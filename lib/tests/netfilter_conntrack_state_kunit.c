// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/in.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/netfilter-conntrack-state-rust.h>
#include <linux/netfilter.h>
#include <linux/percpu.h>
#include <linux/rcupdate.h>
#include <linux/refcount.h>
#include <linux/skbuff.h>
#include <net/net_namespace.h>
#include <net/netfilter/nf_conntrack.h>
#include <net/netfilter/nf_conntrack_acct.h>
#include <net/netfilter/nf_conntrack_core.h>
#include <net/netfilter/nf_conntrack_zones.h>

#define CONNTRACK_TEST_WORKERS 4
#define CONNTRACK_TEST_ROUNDS 64
#define CONNTRACK_TEST_TIMEOUT_MS 30000
#define CONNTRACK_TEST_TIMEOUT (30U * HZ)

enum conntrack_test_stat {
	CONNTRACK_TEST_STAT_FOUND,
	CONNTRACK_TEST_STAT_INSERT,
	CONNTRACK_TEST_STAT_INSERT_FAILED,
	CONNTRACK_TEST_STAT_CLASH_RESOLVE,
	CONNTRACK_TEST_STAT_DROP,
	CONNTRACK_TEST_STAT_SEARCH_RESTART,
	CONNTRACK_TEST_STAT_CHAINTOOLONG,
};

static void conntrack_test_flow(unsigned int token, u8 protonum,
				struct nf_conntrack_tuple *orig,
				struct nf_conntrack_tuple *reply)
{
	u32 local = htonl(0x0a000000U | (token & 0x00ffffffU));
	u32 remote = htonl(0x14000000U | (token & 0x00ffffffU));
	u16 source = htons(1024U + token % 50000U);
	u16 destination = htons(20000U + token % 40000U);

	memset(orig, 0, sizeof(*orig));
	memset(reply, 0, sizeof(*reply));

	orig->src.u3.ip = local;
	orig->src.u.all = source;
	orig->src.l3num = AF_INET;
	orig->dst.u3.ip = remote;
	orig->dst.u.all = destination;
	orig->dst.protonum = protonum;
	orig->dst.dir = IP_CT_DIR_ORIGINAL;

	reply->src.u3.ip = remote;
	reply->src.u.all = destination;
	reply->src.l3num = AF_INET;
	reply->dst.u3.ip = local;
	reply->dst.u.all = source;
	reply->dst.protonum = protonum;
	reply->dst.dir = IP_CT_DIR_REPLY;
}

static struct nf_conn *
conntrack_test_alloc(struct kunit *test, const struct nf_conntrack_tuple *orig,
		     const struct nf_conntrack_tuple *reply, bool confirmed,
		     bool accounted)
{
	struct nf_conn *ct;
	int ret;

	ct = nf_conntrack_alloc(&init_net, &nf_ct_zone_dflt, orig, reply,
				GFP_KERNEL);
	if (IS_ERR_OR_NULL(ct)) {
		KUNIT_FAIL(test, "failed to allocate conntrack: %ld",
			   PTR_ERR(ct));
		return NULL;
	}

	refcount_set(&ct->ct_general.use, 1);
	if (confirmed)
		WRITE_ONCE(ct->timeout,
			   nfct_time_stamp + CONNTRACK_TEST_TIMEOUT);
	else
		WRITE_ONCE(ct->timeout, CONNTRACK_TEST_TIMEOUT);

	if (accounted) {
		bool old_acct = init_net.ct.sysctl_acct;
		struct nf_conn_acct *acct;

		nf_ct_set_acct(&init_net, true);
		acct = nf_ct_acct_ext_add(ct, GFP_KERNEL);
		nf_ct_set_acct(&init_net, old_acct);
		if (!acct) {
			nf_ct_put(ct);
			KUNIT_FAIL(test, "failed to add accounting extension");
			return NULL;
		}
	}

	if (confirmed) {
		__set_bit(IPS_CONFIRMED_BIT, &ct->status);
		ret = nf_conntrack_hash_check_insert(ct);
		if (ret) {
			nf_ct_put(ct);
			KUNIT_FAIL(test, "failed to insert conntrack: %d", ret);
			return NULL;
		}

		/* The hash table now owns the remaining reference. */
		nf_ct_put(ct);
	}

	return ct;
}

static struct sk_buff *conntrack_test_skb(struct kunit *test,
					  unsigned int length)
{
	struct sk_buff *skb;

	skb = alloc_skb(128, GFP_KERNEL);
	if (!skb) {
		KUNIT_FAIL(test, "failed to allocate packet");
		return NULL;
	}
	skb->len = length;
	return skb;
}

static struct nf_conntrack_tuple_hash *
conntrack_test_lookup(const struct nf_conntrack_tuple *tuple)
{
	return nf_conntrack_find_get(&init_net, &nf_ct_zone_dflt, tuple);
}

static unsigned int conntrack_test_stat(const struct net *net,
					enum conntrack_test_stat stat)
{
	const struct ip_conntrack_stat *percpu;
	unsigned int value = 0;
	int cpu;

	for_each_possible_cpu(cpu) {
		percpu = per_cpu_ptr(net->ct.stat, cpu);
		switch (stat) {
		case CONNTRACK_TEST_STAT_FOUND:
			value += READ_ONCE(percpu->found);
			break;
		case CONNTRACK_TEST_STAT_INSERT:
			value += READ_ONCE(percpu->insert);
			break;
		case CONNTRACK_TEST_STAT_INSERT_FAILED:
			value += READ_ONCE(percpu->insert_failed);
			break;
		case CONNTRACK_TEST_STAT_CLASH_RESOLVE:
			value += READ_ONCE(percpu->clash_resolve);
			break;
		case CONNTRACK_TEST_STAT_DROP:
			value += READ_ONCE(percpu->drop);
			break;
		case CONNTRACK_TEST_STAT_SEARCH_RESTART:
			value += READ_ONCE(percpu->search_restart);
			break;
		case CONNTRACK_TEST_STAT_CHAINTOOLONG:
			value += READ_ONCE(percpu->chaintoolong);
			break;
		}
	}

	return value;
}

struct conntrack_test_insertion_tuples {
	struct nf_conntrack_tuple orig, reply;
	struct nf_conntrack_tuple other_orig, other_reply;
	struct nf_conntrack_tuple reverse_orig, reverse_reply;
	struct nf_conntrack_tuple tcp_orig, tcp_reply;
	struct nf_conntrack_tuple hard_orig, hard_reply;
	struct nf_conntrack_tuple first_orig, first_reply;
	struct nf_conntrack_tuple second_orig, second_reply;
};

struct conntrack_test_confirm_tuples {
	struct nf_conntrack_tuple orig, reply;
	struct nf_conntrack_tuple dying_orig, dying_reply;
	struct nf_conntrack_tuple acct_orig, acct_reply;
	struct nf_conntrack_tuple repeat_orig, repeat_reply;
};

struct conntrack_test_scope_tuples {
	struct nf_conntrack_tuple orig, reply;
	struct nf_conntrack_tuple victim_orig, victim_reply;
};

static void conntrack_test_lookup_lifecycle(struct kunit *test)
{
	struct nf_conntrack_tuple orig, reply, other_orig, other_reply;
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *ct, *ignored, *same_original;
	unsigned int found_before;

	conntrack_test_flow(1000, IPPROTO_UDP, &orig, &reply);
	conntrack_test_flow(1001, IPPROTO_UDP, &other_orig, &other_reply);

	ct = conntrack_test_alloc(test, &orig, &reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, ct);
	ignored = conntrack_test_alloc(test, &other_orig, &other_reply, false,
				       false);
	KUNIT_ASSERT_NOT_NULL(test, ignored);

	hash = conntrack_test_lookup(&orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, hash, &ct->tuplehash[IP_CT_DIR_ORIGINAL]);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ct->ct_general.use));
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));

	hash = conntrack_test_lookup(&reply);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, hash, &ct->tuplehash[IP_CT_DIR_REPLY]);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ct->ct_general.use));
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));

	found_before =
		conntrack_test_stat(&init_net, CONNTRACK_TEST_STAT_FOUND);
	KUNIT_EXPECT_EQ(test, 1, nf_conntrack_tuple_taken(&orig, ignored));
	KUNIT_EXPECT_EQ(test, found_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_FOUND));
	KUNIT_EXPECT_EQ(test, 0, nf_conntrack_tuple_taken(&orig, ct));

	/*
	 * Equal original tuples are allowed to collide. Confirmation resolves
	 * them later instead of making NAT select another source port.
	 */
	same_original =
		conntrack_test_alloc(test, &orig, &other_reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, same_original);
	KUNIT_EXPECT_EQ(test, 0,
			nf_conntrack_tuple_taken(&orig, same_original));

	nf_ct_put(same_original);
	nf_ct_put(ignored);

	/* Expiry during lookup must unlink and release the entry. */
	WRITE_ONCE(ct->timeout, nfct_time_stamp - 1);
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&orig));
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&reply));
}

static noinline void
conntrack_test_insert_duplicates(struct kunit *test,
				 struct conntrack_test_insertion_tuples *tuples)
{
	struct nf_conn *winner, *dup, *reverse_dup;

	conntrack_test_flow(2100, IPPROTO_UDP, &tuples->orig, &tuples->reply);
	conntrack_test_flow(2101, IPPROTO_UDP, &tuples->other_orig,
			    &tuples->other_reply);
	winner = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, true,
				      false);
	KUNIT_ASSERT_NOT_NULL(test, winner);

	/* Both hash directions reject an exact duplicate. */
	dup = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, false,
				   false);
	KUNIT_ASSERT_NOT_NULL(test, dup);
	KUNIT_EXPECT_EQ(test, -EEXIST, nf_conntrack_hash_check_insert(dup));
	nf_ct_put(dup);

	tuples->reverse_orig = tuples->other_orig;
	tuples->reverse_reply = tuples->orig;
	reverse_dup = conntrack_test_alloc(test, &tuples->reverse_orig,
					   &tuples->reverse_reply, false,
					   false);
	KUNIT_ASSERT_NOT_NULL(test, reverse_dup);
	KUNIT_EXPECT_EQ(test, -EEXIST,
			nf_conntrack_hash_check_insert(reverse_dup));
	nf_ct_put(reverse_dup);
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner, 0, 0));
}

static noinline void
conntrack_insert_exact(struct kunit *test,
		       struct conntrack_test_insertion_tuples *tuples)
{
	struct sk_buff *skb;
	struct nf_conn *winner, *loser;
	enum ip_conntrack_info ctinfo;
	const struct nf_conn *on_skb;
	int result;
	bool loser_published;

	/* An exact collision transfers the packet to the committed entry. */
	conntrack_test_flow(2200, IPPROTO_UDP, &tuples->orig, &tuples->reply);
	winner = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, true,
				      false);
	KUNIT_ASSERT_NOT_NULL(test, winner);
	loser = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, false,
				     false);
	KUNIT_ASSERT_NOT_NULL(test, loser);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(loser);
	nf_ct_set(skb, loser, IP_CT_NEW);
	result = __nf_conntrack_confirm(skb);
	on_skb = nf_ct_get(skb, &ctinfo);
	loser_published = result == NF_ACCEPT && on_skb == loser;
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, result);
	KUNIT_EXPECT_PTR_EQ(test, winner, on_skb);
	KUNIT_EXPECT_EQ(test, IP_CT_NEW, ctinfo);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&winner->ct_general.use));
	consume_skb(skb);
	if (loser_published)
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(loser, 0, 0));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&winner->ct_general.use));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner, 0, 0));
}

static noinline void
conntrack_insert_swapped(struct kunit *test,
			 struct conntrack_test_insertion_tuples *tuples)
{
	struct sk_buff *skb;
	struct nf_conn *winner, *loser;
	enum ip_conntrack_info ctinfo;
	const struct nf_conn *on_skb;
	int result;
	bool loser_published;

	/* A flow with swapped original and reply tuples also merges. */
	conntrack_test_flow(2300, IPPROTO_UDP, &tuples->orig, &tuples->reply);
	winner = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, true,
				      false);
	KUNIT_ASSERT_NOT_NULL(test, winner);
	loser = conntrack_test_alloc(test, &tuples->reply, &tuples->orig, false,
				     false);
	KUNIT_ASSERT_NOT_NULL(test, loser);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(loser);
	nf_ct_set(skb, loser, IP_CT_NEW);
	result = __nf_conntrack_confirm(skb);
	on_skb = nf_ct_get(skb, &ctinfo);
	loser_published = result == NF_ACCEPT && on_skb == loser;
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, result);
	KUNIT_EXPECT_PTR_EQ(test, winner, on_skb);
	consume_skb(skb);
	if (loser_published)
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(loser, 0, 0));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner, 0, 0));
}

static noinline void
conntrack_test_insert_tcp_reject(struct kunit *test,
				 struct conntrack_test_insertion_tuples *tuples)
{
	struct sk_buff *skb;
	struct nf_conn *winner, *loser;
	enum ip_conntrack_info ctinfo;
	const struct nf_conn *on_skb;
	unsigned int drop_before, failed_before;
	int result;
	bool loser_published;

	/* TCP forbids clash resolution and accounts the rejected packet. */
	conntrack_test_flow(2400, IPPROTO_TCP, &tuples->tcp_orig,
			    &tuples->tcp_reply);
	winner = conntrack_test_alloc(test, &tuples->tcp_orig,
				      &tuples->tcp_reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, winner);
	loser = conntrack_test_alloc(test, &tuples->tcp_orig,
				     &tuples->tcp_reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, loser);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(loser);
	nf_ct_set(skb, loser, IP_CT_NEW);
	drop_before = conntrack_test_stat(&init_net, CONNTRACK_TEST_STAT_DROP);
	failed_before = conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED);
	result = __nf_conntrack_confirm(skb);
	on_skb = nf_ct_get(skb, &ctinfo);
	loser_published = result == NF_ACCEPT && on_skb == loser;
	KUNIT_EXPECT_EQ(test, NF_DROP, result);
	KUNIT_EXPECT_PTR_EQ(test, loser, on_skb);
	consume_skb(skb);
	if (loser_published)
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(loser, 0, 0));
	KUNIT_EXPECT_EQ(test, drop_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_DROP));
	KUNIT_EXPECT_EQ(test, failed_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner, 0, 0));
}

static noinline void
conntrack_insert_two_clashes(struct kunit *test,
			     struct conntrack_test_insertion_tuples *tuples)
{
	struct sk_buff *skb;
	struct nf_conn *winner1, *winner2, *loser;
	enum ip_conntrack_info ctinfo;
	const struct nf_conn *on_skb;
	unsigned int drop_before, failed_before;
	int result;
	bool loser_published;

	/*
	 * A reply-direction collision after an unmergeable original
	 * collision must take the same outer drop path.
	 */
	conntrack_test_flow(2500, IPPROTO_UDP, &tuples->hard_orig,
			    &tuples->hard_reply);
	conntrack_test_flow(2501, IPPROTO_UDP, &tuples->first_orig,
			    &tuples->first_reply);
	conntrack_test_flow(2502, IPPROTO_UDP, &tuples->second_orig,
			    &tuples->second_reply);
	winner1 = conntrack_test_alloc(test, &tuples->hard_orig,
				       &tuples->first_reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, winner1);
	winner2 = conntrack_test_alloc(test, &tuples->second_orig,
				       &tuples->hard_reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, winner2);
	loser = conntrack_test_alloc(test, &tuples->hard_orig,
				     &tuples->hard_reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, loser);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(loser);
	nf_ct_set(skb, loser, IP_CT_NEW);
	drop_before = conntrack_test_stat(&init_net, CONNTRACK_TEST_STAT_DROP);
	failed_before = conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED);
	result = __nf_conntrack_confirm(skb);
	on_skb = nf_ct_get(skb, &ctinfo);
	loser_published = result == NF_ACCEPT && on_skb == loser;
	KUNIT_EXPECT_EQ(test, NF_DROP, result);
	KUNIT_EXPECT_PTR_EQ(test, loser, on_skb);
	consume_skb(skb);
	if (loser_published)
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(loser, 0, 0));
	KUNIT_EXPECT_EQ(test, drop_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_DROP));
	KUNIT_EXPECT_EQ(test, failed_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner1, 0, 0));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(winner2, 0, 0));
}

static void conntrack_test_insertion_and_clash(struct kunit *test)
{
	struct conntrack_test_insertion_tuples *tuples;

	tuples = kunit_kzalloc(test, sizeof(*tuples), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tuples);

	conntrack_test_insert_duplicates(test, tuples);
	conntrack_insert_exact(test, tuples);
	conntrack_insert_swapped(test, tuples);
	conntrack_test_insert_tcp_reject(test, tuples);
	conntrack_insert_two_clashes(test, tuples);
}

static noinline void
conntrack_test_confirm_basic(struct kunit *test,
			     struct conntrack_test_confirm_tuples *tuples)
{
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *ct;
	struct sk_buff *skb;
	enum ip_conntrack_info ctinfo;

	conntrack_test_flow(3100, IPPROTO_UDP, &tuples->orig, &tuples->reply);
	ct = conntrack_test_alloc(test, &tuples->orig, &tuples->reply, false,
				  false);
	KUNIT_ASSERT_NOT_NULL(test, ct);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(ct);
	nf_ct_set(skb, ct, IP_CT_NEW);

	KUNIT_EXPECT_EQ(test, NF_ACCEPT, __nf_conntrack_confirm(skb));
	KUNIT_EXPECT_TRUE(test, nf_ct_is_confirmed(ct));
	KUNIT_EXPECT_PTR_EQ(test, ct, nf_ct_get(skb, &ctinfo));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ct->ct_general.use));
	consume_skb(skb);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&ct->ct_general.use));

	hash = conntrack_test_lookup(&tuples->orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, &ct->tuplehash[IP_CT_DIR_ORIGINAL], hash);
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));
	hash = conntrack_test_lookup(&tuples->reply);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, &ct->tuplehash[IP_CT_DIR_REPLY], hash);
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));

	/* Reply-direction confirmation is an immediate pass. */
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_get(&ct->ct_general);
	nf_ct_set(skb, ct, IP_CT_ESTABLISHED_REPLY);
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, __nf_conntrack_confirm(skb));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ct->ct_general.use));
	consume_skb(skb);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&ct->ct_general.use));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(ct, 0, 0));
}

static noinline void
conntrack_test_confirm_dying(struct kunit *test,
			     struct conntrack_test_confirm_tuples *tuples)
{
	struct nf_conn *dying;
	struct sk_buff *skb;
	unsigned int failed_before;

	/* Dying entries reject confirmation and account insert failure. */
	conntrack_test_flow(3150, IPPROTO_UDP, &tuples->dying_orig,
			    &tuples->dying_reply);
	dying = conntrack_test_alloc(test, &tuples->dying_orig,
				     &tuples->dying_reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, dying);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(dying);
	__set_bit(IPS_DYING_BIT, &dying->status);
	nf_ct_set(skb, dying, IP_CT_NEW);
	failed_before = conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED);
	KUNIT_EXPECT_EQ(test, NF_DROP, __nf_conntrack_confirm(skb));
	KUNIT_EXPECT_EQ(test, failed_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED));
	consume_skb(skb);
}

static noinline void
conntrack_test_confirm_kill_acct(struct kunit *test,
				 struct conntrack_test_confirm_tuples *tuples)
{
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *acct;
	struct nf_conn_acct *accounting;
	struct nf_conn_counter *counter;
	struct sk_buff *skb;
	s64 packets, bytes;

	/* Accounting-assisted kill updates bytes and packets before deletion. */
	conntrack_test_flow(3200, IPPROTO_UDP, &tuples->acct_orig,
			    &tuples->acct_reply);
	acct = conntrack_test_alloc(test, &tuples->acct_orig,
				    &tuples->acct_reply, true, true);
	KUNIT_ASSERT_NOT_NULL(test, acct);
	hash = conntrack_test_lookup(&tuples->acct_orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, acct, nf_ct_tuplehash_to_ctrack(hash));
	skb = conntrack_test_skb(test, 123);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	KUNIT_EXPECT_TRUE(test, nf_ct_kill_acct(acct, IP_CT_ESTABLISHED, skb));
	accounting = nf_conn_acct_find(acct);
	KUNIT_ASSERT_NOT_NULL(test, accounting);
	counter = accounting->counter;
	packets = atomic64_read(&counter[IP_CT_DIR_ORIGINAL].packets);
	bytes = atomic64_read(&counter[IP_CT_DIR_ORIGINAL].bytes);
	KUNIT_EXPECT_EQ(test, 1LL, packets);
	KUNIT_EXPECT_EQ(test, 123LL, bytes);
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&tuples->acct_orig));
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&tuples->acct_reply));
	consume_skb(skb);
	nf_ct_put(acct);
}

static noinline void
conntrack_confirm_repeated(struct kunit *test,
			   struct conntrack_test_confirm_tuples *tuples)
{
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *repeated;

	/* A repeated delete sees the dying bit and never transfers a ref. */
	conntrack_test_flow(3300, IPPROTO_UDP, &tuples->repeat_orig,
			    &tuples->repeat_reply);
	repeated = conntrack_test_alloc(test, &tuples->repeat_orig,
					&tuples->repeat_reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, repeated);
	hash = conntrack_test_lookup(&tuples->repeat_orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_TRUE(test, nf_ct_delete(repeated, 0, 0));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&repeated->ct_general.use));
	KUNIT_EXPECT_FALSE(test, nf_ct_delete(repeated, 0, 0));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&repeated->ct_general.use));
	nf_ct_put(repeated);
}

static void conntrack_test_confirm_and_delete(struct kunit *test)
{
	struct conntrack_test_confirm_tuples *tuples;

	tuples = kunit_kzalloc(test, sizeof(*tuples), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tuples);

	conntrack_test_confirm_basic(test, tuples);
	conntrack_test_confirm_dying(test, tuples);
	conntrack_test_confirm_kill_acct(test, tuples);
	conntrack_confirm_repeated(test, tuples);
}

struct conntrack_test_worker {
	unsigned int id;
	atomic_t errors;
	atomic_t iterations;
	struct completion done;
};

static int conntrack_test_worker(void *data)
{
	struct conntrack_test_worker *worker = data;
	unsigned int round;

	for (round = 0; round < CONNTRACK_TEST_ROUNDS; round++) {
		struct nf_conntrack_tuple orig, reply;
		struct nf_conntrack_tuple_hash *hash;
		struct nf_conn *ct, *lookup_ct;
		struct sk_buff *skb;
		unsigned int token;
		bool failed = false;
		int result;

		token = 4000 + worker->id * 256 + round;
		conntrack_test_flow(token, IPPROTO_UDP, &orig, &reply);

		ct = nf_conntrack_alloc(&init_net, &nf_ct_zone_dflt, &orig,
					&reply, GFP_KERNEL);
		if (IS_ERR_OR_NULL(ct)) {
			atomic_inc(&worker->errors);
			goto out;
		}

		refcount_set(&ct->ct_general.use, 1);
		WRITE_ONCE(ct->timeout, CONNTRACK_TEST_TIMEOUT);
		skb = alloc_skb(128, GFP_KERNEL);
		if (!skb) {
			nf_ct_put(ct);
			atomic_inc(&worker->errors);
			goto out;
		}
		skb->len = 64;
		nf_conntrack_state_test_prepare_confirm(ct);
		nf_ct_set(skb, ct, IP_CT_NEW);
		result = __nf_conntrack_confirm(skb);
		if (result != NF_ACCEPT) {
			consume_skb(skb);
			atomic_inc(&worker->errors);
			goto out;
		}
		consume_skb(skb);

		if (!nf_ct_is_confirmed(ct) ||
		    nf_conntrack_tuple_taken(&orig, ct))
			failed = true;

		hash = conntrack_test_lookup(&orig);
		if (!hash) {
			failed = true;
		} else {
			lookup_ct = nf_ct_tuplehash_to_ctrack(hash);
			if (lookup_ct != ct)
				failed = true;
			nf_ct_put(lookup_ct);
		}

		hash = conntrack_test_lookup(&reply);
		if (!hash) {
			failed = true;
		} else {
			lookup_ct = nf_ct_tuplehash_to_ctrack(hash);
			if (lookup_ct != ct)
				failed = true;
			nf_ct_put(lookup_ct);
		}

		if (!nf_ct_delete(ct, 0, 0)) {
			failed = true;
			nf_ct_put(ct);
		}
		hash = conntrack_test_lookup(&orig);
		if (hash) {
			failed = true;
			nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));
		}

		if (failed)
			atomic_inc(&worker->errors);
		atomic_inc(&worker->iterations);
	}

out:
	complete(&worker->done);
	return 0;
}

static void conntrack_test_concurrent(struct kunit *test)
{
	struct conntrack_test_worker workers[CONNTRACK_TEST_WORKERS] = {};
	struct task_struct *tasks[CONNTRACK_TEST_WORKERS] = {};
	unsigned long timeout = msecs_to_jiffies(CONNTRACK_TEST_TIMEOUT_MS);
	bool timed_out = false;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].id = index;
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].iterations, 0);
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(conntrack_test_worker,
					   &workers[index],
					   "nf-conntrack-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++)
		if (!wait_for_completion_timeout(&workers[index].done, timeout))
			timed_out = true;
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, CONNTRACK_TEST_ROUNDS,
				atomic_read(&workers[index].iterations));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_NETFILTER_CONNTRACK_STATE

#define CONNTRACK_TEST_ENTRY_FIND RUST_NETFILTER_CONNTRACK_TEST_ENTRY_FIND
#define CONNTRACK_TEST_ENTRY_TAKEN RUST_NETFILTER_CONNTRACK_TEST_ENTRY_TAKEN
#define CONNTRACK_TEST_ENTRY_INSERT RUST_NETFILTER_CONNTRACK_TEST_ENTRY_INSERT
#define CONNTRACK_TEST_ENTRY_CONFIRM RUST_NETFILTER_CONNTRACK_TEST_ENTRY_CONFIRM
#define CONNTRACK_TEST_STAGE_ENTRY RUST_NETFILTER_CONNTRACK_TEST_STAGE_ENTRY
#define CONNTRACK_TEST_STAGE_RETRY RUST_NETFILTER_CONNTRACK_TEST_STAGE_RETRY
#define CONNTRACK_TEST_STAGE_DISPATCH \
	RUST_NETFILTER_CONNTRACK_TEST_STAGE_DISPATCH
#define CONNTRACK_TEST_STAGE_TRANSITION \
	RUST_NETFILTER_CONNTRACK_TEST_STAGE_TRANSITION
#define CONNTRACK_TEST_STAGE_CLEANUP RUST_NETFILTER_CONNTRACK_TEST_STAGE_CLEANUP
#define CONNTRACK_TEST_STAGE_COMPLETE \
	RUST_NETFILTER_CONNTRACK_TEST_STAGE_COMPLETE
#define CONNTRACK_TEST_FORCE_NONE RUST_NETFILTER_CONNTRACK_TEST_FORCE_NONE

static void conntrack_test_capture_begin(void)
{
	rust_nf_ct_test_reset();
	rust_nf_ct_test_scope(true);
	rust_nf_ct_test_capture(true);
}

static void conntrack_test_force_limit(unsigned int limit)
{
	rust_nf_ct_test_force_chain_limit(limit);
}

static void conntrack_test_clear_limit(void)
{
	rust_nf_ct_test_force_chain_limit(CONNTRACK_TEST_FORCE_NONE);
}

static void conntrack_test_native_insert_limit(struct kunit *test)
{
	struct nf_conntrack_tuple orig, reply;
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *blocker, *victim;
	unsigned int before;
	int result;

	conntrack_test_flow(5100, IPPROTO_UDP, &orig, &reply);
	blocker = conntrack_test_alloc(test, &orig, &reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, blocker);
	victim = conntrack_test_alloc(test, &orig, &reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, victim);
	conntrack_test_capture_begin();

	before = conntrack_test_stat(&init_net,
				     CONNTRACK_TEST_STAT_CHAINTOOLONG);
	conntrack_test_force_limit(0);
	result = nf_conntrack_hash_check_insert(victim);
	KUNIT_EXPECT_EQ(test, -ENOSPC, result);
	KUNIT_EXPECT_EQ(test, before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_CHAINTOOLONG));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_FALSE(test, nf_ct_is_confirmed(victim));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&victim->ct_general.use));
	if (result != -ENOSPC) {
		conntrack_test_clear_limit();
		if (result == 0) {
			KUNIT_EXPECT_TRUE(test, nf_ct_delete(victim, 0, 0));
			nf_ct_put(victim);
		} else {
			nf_ct_put(victim);
		}
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(blocker, 0, 0));
		rust_nf_ct_test_capture(false);
		rust_nf_ct_test_reset();
		return;
	}

	conntrack_test_clear_limit();
	KUNIT_EXPECT_EQ(test, -EEXIST, nf_conntrack_hash_check_insert(victim));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(blocker, 0, 0));

	__set_bit(IPS_CONFIRMED_BIT, &victim->status);
	WRITE_ONCE(victim->timeout, nfct_time_stamp + CONNTRACK_TEST_TIMEOUT);
	KUNIT_EXPECT_EQ(test, 0, nf_conntrack_hash_check_insert(victim));
	nf_ct_put(victim);
	hash = conntrack_test_lookup(&orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	KUNIT_EXPECT_PTR_EQ(test, victim, nf_ct_tuplehash_to_ctrack(hash));
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(victim, 0, 0));

	rust_nf_ct_test_capture(false);
	rust_nf_ct_test_reset();
}

static void conntrack_test_native_confirm_limit(struct kunit *test)
{
	struct nf_conntrack_tuple orig, reply;
	struct nf_conn *blocker, *victim, *replacement;
	struct sk_buff *skb;
	enum ip_conntrack_info ctinfo;
	const struct nf_conn *on_skb;
	unsigned int failed_before, too_long_before, clash_before;
	bool loser_published;
	int result;

	conntrack_test_flow(6100, IPPROTO_UDP, &orig, &reply);
	blocker = conntrack_test_alloc(test, &orig, &reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, blocker);
	victim = conntrack_test_alloc(test, &orig, &reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, victim);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(victim);
	nf_ct_set(skb, victim, IP_CT_NEW);
	conntrack_test_capture_begin();

	failed_before = conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED);
	too_long_before = conntrack_test_stat(&init_net,
					      CONNTRACK_TEST_STAT_CHAINTOOLONG);
	conntrack_test_force_limit(0);
	result = __nf_conntrack_confirm(skb);
	on_skb = nf_ct_get(skb, &ctinfo);
	loser_published = result == NF_ACCEPT && on_skb == victim;
	KUNIT_EXPECT_EQ(test, NF_DROP, result);
	KUNIT_EXPECT_PTR_EQ(test, victim, on_skb);
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_EQ(test, failed_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_INSERT_FAILED));
	KUNIT_EXPECT_EQ(test, too_long_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_CHAINTOOLONG));
	consume_skb(skb);
	if (loser_published)
		KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(victim, 0, 0));

	conntrack_test_clear_limit();
	replacement = conntrack_test_alloc(test, &orig, &reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, replacement);
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_state_test_prepare_confirm(replacement);
	nf_ct_set(skb, replacement, IP_CT_NEW);
	clash_before = conntrack_test_stat(&init_net,
					   CONNTRACK_TEST_STAT_CLASH_RESOLVE);
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, __nf_conntrack_confirm(skb));
	KUNIT_EXPECT_PTR_EQ(test, blocker, nf_ct_get(skb, &ctinfo));
	KUNIT_EXPECT_EQ(test, clash_before + 1,
			conntrack_test_stat(&init_net,
					    CONNTRACK_TEST_STAT_CLASH_RESOLVE));
	consume_skb(skb);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&blocker->ct_general.use));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());

	/* Suppress the retained warning while checking spurious confirmation. */
	skb = conntrack_test_skb(test, 64);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	nf_conntrack_get(&blocker->ct_general);
	nf_ct_set(skb, blocker, IP_CT_NEW);
	rust_nf_ct_test_suppress_warn(true);
	KUNIT_EXPECT_EQ(test, NF_DROP, __nf_conntrack_confirm(skb));
	rust_nf_ct_test_suppress_warn(false);
	consume_skb(skb);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&blocker->ct_general.use));
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(blocker, 0, 0));

	rust_nf_ct_test_capture(false);
	rust_nf_ct_test_reset();
}

static void conntrack_test_native_delete_failure(struct kunit *test)
{
#ifdef CONFIG_NF_CONNTRACK_EVENTS
	kunit_skip(test, "event redelivery owns the final release");
	return;
#else
	struct nf_conntrack_tuple orig, reply, recovery_orig, recovery_reply;
	struct nf_conntrack_tuple gc_orig, gc_reply;
	struct nf_conn *failed, *recovery, *gc;
	int result;

	conntrack_test_flow(7100, IPPROTO_UDP, &orig, &reply);
	failed = conntrack_test_alloc(test, &orig, &reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, failed);
	conntrack_test_flow(7150, IPPROTO_UDP, &recovery_orig, &recovery_reply);
	recovery = conntrack_test_alloc(test, &recovery_orig, &recovery_reply,
					true, false);
	KUNIT_ASSERT_NOT_NULL(test, recovery);
	conntrack_test_capture_begin();

	rust_nf_ct_test_force_delete_failure(true);
	result = nf_ct_delete(failed, 0, 0);
	KUNIT_EXPECT_FALSE(test, result);
	if (result) {
		rust_nf_ct_test_force_delete_failure(false);
		KUNIT_EXPECT_TRUE(test, nf_ct_delete(recovery, 0, 0));
		rust_nf_ct_test_capture(false);
		rust_nf_ct_test_reset();
		return;
	}
	KUNIT_EXPECT_TRUE(test, nf_ct_is_dying(failed));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&failed->ct_general.use));
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&orig));
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&reply));

	result = nf_ct_delete(failed, 0, 0);
	KUNIT_EXPECT_FALSE(test, result);
	if (result) {
		rust_nf_ct_test_force_delete_failure(false);
		KUNIT_EXPECT_TRUE(test, nf_ct_delete(recovery, 0, 0));
		rust_nf_ct_test_capture(false);
		rust_nf_ct_test_reset();
		return;
	}
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&failed->ct_general.use));
	rust_nf_ct_test_force_delete_failure(false);

	/*
	 * Event redelivery is compiled out in this focused class. The failed
	 * path therefore leaves the test-owned reference for explicit release.
	 */
	nf_ct_put(failed);
	KUNIT_EXPECT_TRUE(test, nf_ct_delete(recovery, 0, 0));
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&recovery_orig));

	/* C-side GC callers enter the same native expired-entry path. */
	conntrack_test_flow(7200, IPPROTO_UDP, &gc_orig, &gc_reply);
	gc = conntrack_test_alloc(test, &gc_orig, &gc_reply, true, false);
	KUNIT_ASSERT_NOT_NULL(test, gc);
	WRITE_ONCE(gc->timeout, nfct_time_stamp - 1);
	rcu_read_lock();
	rust_nf_ct_state_gc_expired(gc);
	rcu_read_unlock();
	KUNIT_EXPECT_NULL(test, conntrack_test_lookup(&gc_orig));

	rust_nf_ct_test_capture(false);
	rust_nf_ct_test_reset();
#endif
}

static void conntrack_test_native_scope_and_trace(struct kunit *test)
{
	struct conntrack_test_scope_tuples *tuples;
	struct nf_conntrack_tuple_hash *hash;
	struct nf_conn *blocker, *victim;
	unsigned int trace_count;
	int result;

	tuples = kunit_kzalloc(test, sizeof(*tuples), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tuples);

	conntrack_test_flow(8100, IPPROTO_UDP, &tuples->orig, &tuples->reply);
	blocker = conntrack_test_alloc(test, &tuples->orig, &tuples->reply,
				       true, false);
	KUNIT_ASSERT_NOT_NULL(test, blocker);

	/* Global scope records even when this task was never captured. */
	rust_nf_ct_test_reset();
	rust_nf_ct_test_scope(false);
	rust_nf_ct_test_capture(false);
	KUNIT_EXPECT_EQ(test, 0,
			nf_conntrack_tuple_taken(&tuples->orig, blocker));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_TAKEN,
					      CONNTRACK_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_TAKEN,
					      CONNTRACK_TEST_STAGE_COMPLETE));
	trace_count = rust_nf_ct_test_trace_count();
	KUNIT_EXPECT_GE(test, trace_count, 2U);
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_ENTRY,
			rust_nf_ct_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_COMPLETE,
			rust_nf_ct_test_trace_at(trace_count - 1));

	/* Task scope with capture disabled records nothing. */
	rust_nf_ct_test_reset();
	rust_nf_ct_test_scope(true);
	rust_nf_ct_test_capture(false);
	hash = conntrack_test_lookup(&tuples->orig);
	KUNIT_ASSERT_NOT_NULL(test, hash);
	nf_ct_put(nf_ct_tuplehash_to_ctrack(hash));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_FIND,
					      CONNTRACK_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 0U, rust_nf_ct_test_trace_count());

	/* The forced first insertion rejection has one exact trace order. */
	conntrack_test_flow(8100, IPPROTO_UDP, &tuples->victim_orig,
			    &tuples->victim_reply);
	victim = conntrack_test_alloc(test, &tuples->victim_orig,
				      &tuples->victim_reply, false, false);
	KUNIT_ASSERT_NOT_NULL(test, victim);
	conntrack_test_capture_begin();
	conntrack_test_force_limit(0);
	result = nf_conntrack_hash_check_insert(victim);
	conntrack_test_clear_limit();
	KUNIT_EXPECT_EQ(test, -ENOSPC, result);
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_ct_test_failure_count());
	KUNIT_EXPECT_EQ(test, 4U, rust_nf_ct_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_ENTRY,
			rust_nf_ct_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_DISPATCH,
			rust_nf_ct_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_CLEANUP,
			rust_nf_ct_test_trace_at(2));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_CONNTRACK_TEST_TRACE_COMPLETE,
			rust_nf_ct_test_trace_at(3));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_DISPATCH));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_CLEANUP));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_RETRY));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_nf_ct_test_count(CONNTRACK_TEST_ENTRY_INSERT,
					      CONNTRACK_TEST_STAGE_TRANSITION));

	rust_nf_ct_test_capture(false);
	if (result == 0) {
		KUNIT_EXPECT_TRUE(test, nf_ct_delete(victim, 0, 0));
		nf_ct_put(victim);
	} else {
		nf_ct_put(victim);
	}
	KUNIT_EXPECT_EQ(test, NF_ACCEPT, nf_ct_delete(blocker, 0, 0));
	rust_nf_ct_test_reset();
}

#endif

static struct kunit_case netfilter_conntrack_state_test_cases[] = {
	KUNIT_CASE(conntrack_test_lookup_lifecycle),
	KUNIT_CASE(conntrack_test_insertion_and_clash),
	KUNIT_CASE(conntrack_test_confirm_and_delete),
	KUNIT_CASE(conntrack_test_concurrent),
#ifdef CONFIG_RUST_NETFILTER_CONNTRACK_STATE
	KUNIT_CASE(conntrack_test_native_insert_limit),
	KUNIT_CASE(conntrack_test_native_confirm_limit),
	KUNIT_CASE(conntrack_test_native_delete_failure),
	KUNIT_CASE(conntrack_test_native_scope_and_trace),
#endif
	{}
};

static struct kunit_suite netfilter_conntrack_state_test_suite = {
	.name = "netfilter_conntrack_state",
	.test_cases = netfilter_conntrack_state_test_cases,
};

kunit_test_suite(netfilter_conntrack_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for netfilter connection-tracking state");
MODULE_LICENSE("GPL");
