// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/netfilter-verdict-state-rust.h>
#include <linux/netfilter.h>
#include <linux/skbuff.h>

#define VERDICT_TEST_WORKERS 4
#define VERDICT_TEST_ROUNDS 64
#define VERDICT_TEST_TIMEOUT_MS 30000
#define VERDICT_TEST_MAX_RECORDS 8

struct verdict_test_record {
	atomic_t calls;
	unsigned int tags[VERDICT_TEST_MAX_RECORDS];
	unsigned int marks[VERDICT_TEST_MAX_RECORDS];
};

struct verdict_test_rule {
	struct verdict_test_record *record;
	unsigned int tag;
	bool by_mark;
	unsigned int verdict;
	unsigned int mark_verdicts[VERDICT_TEST_MAX_RECORDS];
};

static void verdict_test_init_rule(struct verdict_test_rule *rule,
				   struct verdict_test_record *record,
				   unsigned int tag, unsigned int verdict)
{
	memset(rule, 0, sizeof(*rule));
	rule->record = record;
	rule->tag = tag;
	rule->verdict = verdict;
}

static unsigned int verdict_test_hook(void *priv, struct sk_buff *skb,
				      const struct nf_hook_state *state)
{
	struct verdict_test_rule *rule = priv;
	unsigned int index;

	index = atomic_inc_return(&rule->record->calls) - 1;
	if (index < VERDICT_TEST_MAX_RECORDS) {
		rule->record->tags[index] = rule->tag;
		rule->record->marks[index] = skb->mark;
	}

	if (rule->by_mark && skb->mark < VERDICT_TEST_MAX_RECORDS)
		return rule->mark_verdicts[skb->mark];

	return rule->verdict;
}

static unsigned int verdict_test_accept_hook(void *priv, struct sk_buff *skb,
					     const struct nf_hook_state *state)
{
	return NF_ACCEPT;
}

static struct nf_hook_entries *
verdict_test_alloc_entries(struct kunit *test,
			   const struct verdict_test_rule *rules,
			   unsigned int count)
{
	struct nf_hook_entries *entries;
	size_t size;
	unsigned int index;

	size = sizeof(*entries) + sizeof(entries->hooks[0]) * count;
	entries = kunit_kzalloc(test, size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, entries);
	entries->num_hook_entries = count;

	for (index = 0; index < count; index++) {
		entries->hooks[index].hook = verdict_test_hook;
		entries->hooks[index].priv = (void *)&rules[index];
	}

	return entries;
}

static struct sk_buff *verdict_test_alloc_skb(struct kunit *test,
					      unsigned int mark)
{
	struct sk_buff *skb;

	skb = alloc_skb(64, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, skb);
	skb->mark = mark;
	return skb;
}

static void verdict_test_release_refs(struct kunit *test, struct sk_buff *skb)
{
	unsigned int refs = refcount_read(&skb->users);

	KUNIT_ASSERT_GT(test, refs, 0U);
	while (refs--)
		consume_skb(skb);
}

static void verdict_test_forward_and_start(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rules[2];
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *skb;
	int result;

	verdict_test_init_rule(&rules[0], &record, 10, NF_ACCEPT);
	verdict_test_init_rule(&rules[1], &record, 11, NF_ACCEPT);
	entries = verdict_test_alloc_entries(test, rules, ARRAY_SIZE(rules));

	skb = verdict_test_alloc_skb(test, 0);
	result = nf_hook_slow(skb, &state, entries, 1);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 11U, record.tags[0]);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	skb = verdict_test_alloc_skb(test, 0);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 10U, record.tags[0]);
	KUNIT_EXPECT_EQ(test, 11U, record.tags[1]);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	entries->num_hook_entries = 0;
	skb = verdict_test_alloc_skb(test, 0);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);
}

static void verdict_test_drop_and_stolen(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rule = {};
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *skb;
	int result;

	entries = verdict_test_alloc_entries(test, &rule, 1);

	verdict_test_init_rule(&rule, &record, 20, NF_DROP);
	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, -EPERM, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	verdict_test_init_rule(&rule, &record, 21, NF_DROP_ERR(-EACCES));
	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, -EACCES, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	verdict_test_init_rule(&rule, &record, 22, NF_STOLEN);
	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	verdict_test_init_rule(&rule, &record, 23,
			       NF_STOLEN | (EIO << NF_VERDICT_QBITS));
	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, -EIO, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&skb->users));
	verdict_test_release_refs(test, skb);
}

static void verdict_test_list_pass(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rule = {};
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *input[4];
	struct sk_buff *skb, *next;
	unsigned int output[4];
	unsigned int count = 0;
	unsigned int index;
	bool retained[4] = {};

	verdict_test_init_rule(&rule, &record, 30, NF_ACCEPT);
	rule.by_mark = true;
	rule.mark_verdicts[0] = NF_ACCEPT;
	rule.mark_verdicts[1] = NF_DROP;
	rule.mark_verdicts[2] = NF_ACCEPT;
	rule.mark_verdicts[3] = NF_STOLEN | (EIO << NF_VERDICT_QBITS);
	entries = verdict_test_alloc_entries(test, &rule, 1);

	LIST_HEAD(head);

	for (index = 0; index < ARRAY_SIZE(input); index++) {
		input[index] = verdict_test_alloc_skb(test, index);
		skb_get(input[index]);
		list_add_tail(&input[index]->list, &head);
	}

	nf_hook_slow_list(&head, &state, entries);
	KUNIT_EXPECT_EQ(test, 4, atomic_read(&record.calls));
	for (index = 0; index < ARRAY_SIZE(input); index++)
		KUNIT_EXPECT_EQ(test, index, record.marks[index]);

	list_for_each_entry_safe(skb, next, &head, list) {
		if (count < ARRAY_SIZE(output))
			output[count] = skb->mark;
		if (skb->mark < ARRAY_SIZE(retained))
			retained[skb->mark] = true;
		count++;
		skb_list_del_init(skb);
		KUNIT_EXPECT_EQ(test, 2, refcount_read(&skb->users));
		verdict_test_release_refs(test, skb);
	}

	KUNIT_EXPECT_EQ(test, 2U, count);
	KUNIT_EXPECT_EQ(test, 0U, output[0]);
	KUNIT_EXPECT_EQ(test, 2U, output[1]);

	for (index = 0; index < ARRAY_SIZE(input); index++)
		if (!retained[index])
			verdict_test_release_refs(test, input[index]);
}

struct verdict_test_worker {
	atomic_t errors;
	atomic_t iterations;
	struct completion done;
};

static struct nf_hook_entries *verdict_test_worker_entries(void)
{
	struct nf_hook_entries *entries;
	unsigned int index;

	entries = kmalloc(sizeof(*entries) + sizeof(entries->hooks[0]) * 2,
			  GFP_KERNEL);
	if (!entries)
		return NULL;

	entries->num_hook_entries = 2;
	for (index = 0; index < entries->num_hook_entries; index++) {
		entries->hooks[index].hook = verdict_test_accept_hook;
		entries->hooks[index].priv = NULL;
	}

	return entries;
}

static int verdict_test_worker(void *data)
{
	struct verdict_test_worker *worker = data;
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	unsigned int round;

	entries = verdict_test_worker_entries();
	if (!entries) {
		atomic_inc(&worker->errors);
		goto out;
	}

	for (round = 0; round < VERDICT_TEST_ROUNDS; round++) {
		struct sk_buff *input[2] = {};
		struct sk_buff *skb, *next;
		unsigned int count = 0;
		unsigned int index;
		int result;

		skb = alloc_skb(64, GFP_KERNEL);
		if (!skb) {
			atomic_inc(&worker->errors);
			goto out;
		}

		rcu_read_lock();
		result = nf_hook_slow(skb, &state, entries, 0);
		rcu_read_unlock();
		if (result != 1)
			atomic_inc(&worker->errors);
		consume_skb(skb);

		LIST_HEAD(head);

		for (index = 0; index < ARRAY_SIZE(input); index++) {
			input[index] = alloc_skb(64, GFP_KERNEL);
			if (!input[index]) {
				atomic_inc(&worker->errors);
				while (index--)
					consume_skb(input[index]);
				goto out;
			}
			input[index]->mark = index;
			list_add_tail(&input[index]->list, &head);
		}

		rcu_read_lock();
		nf_hook_slow_list(&head, &state, entries);
		rcu_read_unlock();
		list_for_each_entry_safe(skb, next, &head, list) {
			count++;
			skb_list_del_init(skb);
			consume_skb(skb);
		}
		if (count != ARRAY_SIZE(input))
			atomic_inc(&worker->errors);
		atomic_inc(&worker->iterations);
	}

out:
	kfree(entries);
	complete(&worker->done);
	return 0;
}

static void verdict_test_concurrent(struct kunit *test)
{
	struct verdict_test_worker workers[VERDICT_TEST_WORKERS] = {};
	struct task_struct *tasks[VERDICT_TEST_WORKERS] = {};
	unsigned long timeout = msecs_to_jiffies(VERDICT_TEST_TIMEOUT_MS);
	bool timed_out = false;
	unsigned int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].iterations, 0);
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(verdict_test_worker, &workers[index],
					   "nf-verdict-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++)
		if (!wait_for_completion_timeout(&workers[index].done, timeout))
			timed_out = true;
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, VERDICT_TEST_ROUNDS,
				atomic_read(&workers[index].iterations));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_NETFILTER_VERDICT_STATE

#define VERDICT_TEST_ENTRY_SLOW RUST_NETFILTER_VERDICT_TEST_ENTRY_SLOW
#define VERDICT_TEST_ENTRY_LIST RUST_NETFILTER_VERDICT_TEST_ENTRY_LIST
#define VERDICT_TEST_STAGE_ENTRY RUST_NETFILTER_VERDICT_TEST_STAGE_ENTRY
#define VERDICT_TEST_STAGE_DISPATCH RUST_NETFILTER_VERDICT_TEST_STAGE_DISPATCH
#define VERDICT_TEST_STAGE_COMPLETE RUST_NETFILTER_VERDICT_TEST_STAGE_COMPLETE
#define VERDICT_TEST_STAGE_TAKE RUST_NETFILTER_VERDICT_TEST_STAGE_TAKE
#define VERDICT_TEST_STAGE_RETURN RUST_NETFILTER_VERDICT_TEST_STAGE_RETURN
#define VERDICT_TEST_STAGE_RETAIN RUST_NETFILTER_VERDICT_TEST_STAGE_RETAIN
#define VERDICT_TEST_STAGE_SPLICE RUST_NETFILTER_VERDICT_TEST_STAGE_SPLICE

static void verdict_test_capture_begin(void)
{
	rust_nf_verdict_test_reset();
	rust_nf_verdict_test_scope(true);
	rust_nf_verdict_test_capture(true);
}

static void verdict_test_queue(unsigned int action)
{
	rust_nf_verdict_test_queue_next(action);
}

static unsigned int verdict_test_count_slow(unsigned int stage)
{
	return rust_nf_verdict_test_count(VERDICT_TEST_ENTRY_SLOW, stage);
}

static unsigned int verdict_test_count_list(unsigned int stage)
{
	return rust_nf_verdict_test_count(VERDICT_TEST_ENTRY_LIST, stage);
}

static void verdict_test_native_queue_recovery(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rules[2];
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *skb;
	int result;

	verdict_test_capture_begin();
	verdict_test_init_rule(&rules[0], &record, 40,
			       NF_QUEUE | NF_VERDICT_FLAG_QUEUE_BYPASS);
	verdict_test_init_rule(&rules[1], &record, 41, NF_ACCEPT);
	entries = verdict_test_alloc_entries(test, rules, ARRAY_SIZE(rules));

	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	verdict_test_queue(RUST_NETFILTER_VERDICT_TEST_QUEUE_TERMINAL);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, -EIO, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_verdict_test_failure_count());
	verdict_test_release_refs(test, skb);

	atomic_set(&record.calls, 0);
	skb = verdict_test_alloc_skb(test, 0);
	skb_get(skb);
	verdict_test_queue(RUST_NETFILTER_VERDICT_TEST_QUEUE_BYPASS);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&skb->users));
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_verdict_test_failure_count());
	verdict_test_release_refs(test, skb);

	rust_nf_verdict_test_reset();
}

static void verdict_test_native_list_recovery(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rule = {};
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *input[3];
	struct sk_buff *skb, *next;
	unsigned int output[3];
	unsigned int count;
	unsigned int index;
	bool retained[3];

	verdict_test_capture_begin();
	verdict_test_init_rule(&rule, &record, 50, NF_ACCEPT);
	rule.by_mark = true;
	rule.mark_verdicts[0] = NF_ACCEPT;
	rule.mark_verdicts[1] = NF_QUEUE | NF_VERDICT_FLAG_QUEUE_BYPASS;
	rule.mark_verdicts[2] = NF_ACCEPT;
	entries = verdict_test_alloc_entries(test, &rule, 1);

	LIST_HEAD(head);

	for (index = 0; index < ARRAY_SIZE(input); index++) {
		input[index] = verdict_test_alloc_skb(test, index);
		skb_get(input[index]);
		list_add_tail(&input[index]->list, &head);
	}
	verdict_test_queue(RUST_NETFILTER_VERDICT_TEST_QUEUE_TERMINAL);
	nf_hook_slow_list(&head, &state, entries);

	memset(retained, 0, sizeof(retained));
	count = 0;
	list_for_each_entry_safe(skb, next, &head, list) {
		retained[skb->mark] = true;
		output[count++] = skb->mark;
		skb_list_del_init(skb);
		verdict_test_release_refs(test, skb);
	}
	KUNIT_EXPECT_EQ(test, 2U, count);
	KUNIT_EXPECT_EQ(test, 0U, output[0]);
	KUNIT_EXPECT_EQ(test, 2U, output[1]);
	for (index = 0; index < ARRAY_SIZE(input); index++)
		if (!retained[index])
			verdict_test_release_refs(test, input[index]);
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_verdict_test_failure_count());

	atomic_set(&record.calls, 0);
	memset(input, 0, sizeof(input));
	memset(output, 0, sizeof(output));
	memset(retained, 0, sizeof(retained));
	INIT_LIST_HEAD(&head);
	for (index = 0; index < ARRAY_SIZE(input); index++) {
		input[index] = verdict_test_alloc_skb(test, index);
		skb_get(input[index]);
		list_add_tail(&input[index]->list, &head);
	}
	verdict_test_queue(RUST_NETFILTER_VERDICT_TEST_QUEUE_BYPASS);
	nf_hook_slow_list(&head, &state, entries);

	count = 0;
	list_for_each_entry_safe(skb, next, &head, list) {
		retained[skb->mark] = true;
		output[count++] = skb->mark;
		skb_list_del_init(skb);
		verdict_test_release_refs(test, skb);
	}
	KUNIT_EXPECT_EQ(test, 3U, count);
	for (index = 0; index < ARRAY_SIZE(output); index++)
		KUNIT_EXPECT_EQ(test, index, output[index]);
	for (index = 0; index < ARRAY_SIZE(input); index++)
		if (!retained[index])
			verdict_test_release_refs(test, input[index]);
	KUNIT_EXPECT_EQ(test, 1U, rust_nf_verdict_test_failure_count());

	rust_nf_verdict_test_reset();
}

static void verdict_test_native_invalid(struct kunit *test)
{
	struct verdict_test_record record = {};
	struct verdict_test_rule rule = {};
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *skb;
	int result;

	verdict_test_capture_begin();
	verdict_test_init_rule(&rule, &record, 60, NF_REPEAT);
	entries = verdict_test_alloc_entries(test, &rule, 1);
	rust_nf_verdict_test_suppress_warn(true);

	skb = verdict_test_alloc_skb(test, 0);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 0, result);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&record.calls));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&skb->users));
	KUNIT_EXPECT_EQ(test, 4U, rust_nf_verdict_test_trace_count());
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_ENTRY,
			rust_nf_verdict_test_trace_at(0));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH,
			rust_nf_verdict_test_trace_at(1));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_VERDICT_TEST_TRACE_INVALID,
			rust_nf_verdict_test_trace_at(2));
	KUNIT_EXPECT_EQ(test, RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_COMPLETE,
			rust_nf_verdict_test_trace_at(3));
	KUNIT_EXPECT_EQ(test, 0U, rust_nf_verdict_test_failure_count());
	verdict_test_release_refs(test, skb);
	rust_nf_verdict_test_reset();
}

static void verdict_test_native_trace(struct kunit *test)
{
	static const unsigned int slow_trace[] = {
		RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_ENTRY,
		RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH,
		RUST_NETFILTER_VERDICT_TEST_TRACE_ACCEPT,
		RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH,
		RUST_NETFILTER_VERDICT_TEST_TRACE_ACCEPT,
		RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_COMPLETE,
	};
	static const unsigned int list_trace[] = {
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_ENTRY,
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_TAKE,
		RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_ENTRY,
		RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH,
		RUST_NETFILTER_VERDICT_TEST_TRACE_ACCEPT,
		RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_COMPLETE,
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETURN,
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETAIN,
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_SPLICE,
		RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_COMPLETE,
	};
	struct verdict_test_record record = {};
	struct verdict_test_rule rules[2];
	struct nf_hook_entries *entries;
	struct nf_hook_state state = {};
	struct sk_buff *skb;
	unsigned int index;
	int result;

	verdict_test_capture_begin();
	verdict_test_init_rule(&rules[0], &record, 70, NF_ACCEPT);
	verdict_test_init_rule(&rules[1], &record, 71, NF_ACCEPT);
	entries = verdict_test_alloc_entries(test, rules, ARRAY_SIZE(rules));

	skb = verdict_test_alloc_skb(test, 0);
	result = nf_hook_slow(skb, &state, entries, 0);
	KUNIT_EXPECT_EQ(test, 1, result);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(slow_trace),
			rust_nf_verdict_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(slow_trace); index++)
		KUNIT_EXPECT_EQ(test, slow_trace[index],
				rust_nf_verdict_test_trace_at(index));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_slow(VERDICT_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 2U,
			verdict_test_count_slow(VERDICT_TEST_STAGE_DISPATCH));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_slow(VERDICT_TEST_STAGE_COMPLETE));
	verdict_test_release_refs(test, skb);

	verdict_test_capture_begin();
	entries = verdict_test_alloc_entries(test, rules, 1);
	LIST_HEAD(head);

	skb = verdict_test_alloc_skb(test, 0);
	list_add_tail(&skb->list, &head);
	nf_hook_slow_list(&head, &state, entries);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(list_trace),
			rust_nf_verdict_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(list_trace); index++)
		KUNIT_EXPECT_EQ(test, list_trace[index],
				rust_nf_verdict_test_trace_at(index));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_TAKE));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_RETURN));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_RETAIN));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_SPLICE));
	KUNIT_EXPECT_EQ(test, 1U,
			verdict_test_count_list(VERDICT_TEST_STAGE_COMPLETE));

	skb_list_del_init(skb);
	verdict_test_release_refs(test, skb);
	rust_nf_verdict_test_reset();
}

#endif

static struct kunit_case netfilter_verdict_state_test_cases[] = {
	KUNIT_CASE(verdict_test_forward_and_start),
	KUNIT_CASE(verdict_test_drop_and_stolen),
	KUNIT_CASE(verdict_test_list_pass),
	KUNIT_CASE(verdict_test_concurrent),
#ifdef CONFIG_RUST_NETFILTER_VERDICT_STATE
	KUNIT_CASE(verdict_test_native_queue_recovery),
	KUNIT_CASE(verdict_test_native_list_recovery),
	KUNIT_CASE(verdict_test_native_invalid),
	KUNIT_CASE(verdict_test_native_trace),
#endif
	{}
};

static struct kunit_suite netfilter_verdict_state_test_suite = {
	.name = "netfilter_verdict_state",
	.test_cases = netfilter_verdict_state_test_cases,
};

kunit_test_suite(netfilter_verdict_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for netfilter verdict state");
MODULE_LICENSE("GPL");
