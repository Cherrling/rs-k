// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/eventpoll-ready-list-rust.h>
#include <linux/file-lifecycle-rust.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/poll.h>
#include <linux/sched.h>
#include <linux/uaccess.h>

#define EVENTPOLL_TEST_ITEMS 4
#define EVENTPOLL_TEST_CONCURRENT_ITEMS 256
#define EVENTPOLL_TEST_WORKERS 4
#define EVENTPOLL_TEST_TIMEOUT (5 * HZ)

struct eventpoll_test {
	struct eventpoll ep;
	struct epitem epi[EVENTPOLL_TEST_CONCURRENT_ITEMS];
	struct eppoll_entry pwq[EVENTPOLL_TEST_CONCURRENT_ITEMS];
	atomic_t poll_mask;
	struct file *file;
};

struct eventpoll_test_worker {
	struct eventpoll_test *fixture;
	struct completion done;
	unsigned int first;
	unsigned int last;
	atomic_t errors;
};

static __poll_t eventpoll_test_poll(struct file *file, poll_table *wait)
{
	return atomic_read(file->private_data);
}

static int eventpoll_test_wake(wait_queue_entry_t *wait, unsigned int mode,
			       int sync, void *key)
{
	return 0;
}

static const struct file_operations eventpoll_test_fops = {
	.poll = eventpoll_test_poll,
};

static struct eventpoll_test *eventpoll_test_alloc(struct kunit *test)
{
	struct eventpoll_test *fixture;
	unsigned int index;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	mutex_init(&fixture->ep.mtx);
	spin_lock_init(&fixture->ep.lock);
	seqcount_spinlock_init(&fixture->ep.seq, &fixture->ep.lock);
	init_waitqueue_head(&fixture->ep.wq);
	init_waitqueue_head(&fixture->ep.poll_wait);
	INIT_LIST_HEAD(&fixture->ep.rdllist);
	fixture->ep.ovflist = EP_UNACTIVE_PTR;

	fixture->file = anon_inode_getfile("[eventpoll-ready-list]",
					   &eventpoll_test_fops,
					   &fixture->poll_mask, O_RDWR);
	if (IS_ERR(fixture->file)) {
		fixture->file = NULL;
		return NULL;
	}

	for (index = 0; index < EVENTPOLL_TEST_CONCURRENT_ITEMS; index++) {
		struct epitem *epi = &fixture->epi[index];
		struct eppoll_entry *pwq = &fixture->pwq[index];

		INIT_LIST_HEAD(&epi->rdllink);
		epi->ovflist_next = EP_UNACTIVE_PTR;
		epi->ep = &fixture->ep;
		epi->ffd.file = fixture->file;
		epi->event.events = EPOLLIN;
		epi->event.data = index;
		pwq->base = epi;
		INIT_LIST_HEAD(&pwq->wait.entry);
	}

	return fixture;
}

static void eventpoll_test_free(struct eventpoll_test *fixture)
{
	unsigned int index;

	if (!fixture)
		return;

	for (index = 0; index < EVENTPOLL_TEST_CONCURRENT_ITEMS; index++) {
		struct epitem *epi = &fixture->epi[index];

		if (!list_empty(&epi->rdllink))
			list_del_init(&epi->rdllink);
		epi->ovflist_next = EP_UNACTIVE_PTR;
	}

	if (fixture->file)
		fput_close_sync(fixture->file);
	mutex_destroy(&fixture->ep.mtx);
}

static void eventpoll_test_add_ready(struct eventpoll_test *fixture,
				     unsigned int first, unsigned int last)
{
	unsigned int index;

	for (index = first; index <= last; index++)
		list_add_tail(&fixture->epi[index].rdllink,
			      &fixture->ep.rdllist);
}

static bool eventpoll_test_ready_order(struct eventpoll_test *fixture,
				       const unsigned int *order,
				       unsigned int count)
{
	struct epitem *epi;
	unsigned int index = 0;

	list_for_each_entry(epi, &fixture->ep.rdllist, rdllink) {
		if (index >= count || epi != &fixture->epi[order[index]])
			return false;
		index++;
	}

	return index == count;
}

static unsigned int eventpoll_test_ready_count(struct eventpoll_test *fixture)
{
	struct epitem *epi;
	unsigned int count = 0;

	list_for_each_entry(epi, &fixture->ep.rdllist, rdllink)
		count++;
	return count;
}

static unsigned int eventpoll_test_batch_count(struct list_head *batch)
{
	struct epitem *epi;
	unsigned int count = 0;

	list_for_each_entry(epi, batch, rdllink)
		count++;
	return count;
}

static bool eventpoll_test_copy_event(struct epoll_event *event,
				      struct epoll_event __user *user)
{
	return copy_from_user(event, user, sizeof(*event)) == 0;
}

static void eventpoll_test_reset_counters(void)
{
#ifdef CONFIG_RUST_EVENTPOLL_READY_LIST
	rust_eventpoll_ready_list_test_reset();
#endif
}

static void eventpoll_test_expect_count(struct kunit *test, unsigned int stage,
					unsigned int minimum)
{
#ifdef CONFIG_RUST_EVENTPOLL_READY_LIST
	KUNIT_EXPECT_GE(test, rust_eventpoll_ready_list_test_count(stage),
			minimum);
#endif
}

static int eventpoll_test_callback(struct eventpoll_test *fixture,
				   unsigned int index, void *key)
{
	return ep_poll_callback(&fixture->pwq[index].wait, 0, 0, key);
}

static bool eventpoll_test_events_available(struct eventpoll *ep)
{
#ifdef CONFIG_RUST_EVENTPOLL_READY_LIST
	return ep_events_available(ep);
#else
	unsigned int seq = read_seqcount_begin(&ep->seq);

	return !list_empty_careful(&ep->rdllist) ||
	       READ_ONCE(ep->ovflist) != EP_UNACTIVE_PTR ||
	       read_seqcount_retry(&ep->seq, seq);
#endif
}

static void eventpoll_test_scan_transition(struct kunit *test)
{
	struct eventpoll_test *fixture;
	struct list_head batch;
	const unsigned int order[] = { 0, 1, 2 };

	fixture = eventpoll_test_alloc(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	INIT_LIST_HEAD(&batch);
	eventpoll_test_add_ready(fixture, 0, 2);

	KUNIT_EXPECT_TRUE(test, eventpoll_test_events_available(&fixture->ep));
	ep_start_scan(&fixture->ep, &batch);
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->ep.rdllist));
	KUNIT_EXPECT_PTR_EQ(test, (void *)NULL,
			    (void *)READ_ONCE(fixture->ep.ovflist));
	KUNIT_EXPECT_TRUE(test, eventpoll_test_events_available(&fixture->ep));
	KUNIT_EXPECT_EQ(test, 3, eventpoll_test_batch_count(&batch));

	ep_done_scan(&fixture->ep, &batch);
	KUNIT_EXPECT_TRUE(test, eventpoll_test_events_available(&fixture->ep));
	KUNIT_EXPECT_PTR_EQ(test, EP_UNACTIVE_PTR,
			    READ_ONCE(fixture->ep.ovflist));
	KUNIT_EXPECT_TRUE(test, eventpoll_test_ready_order(fixture, order,
							   ARRAY_SIZE(order)));
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_SCAN_ENTRY, 1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_SCAN_SPLICE, 1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_SCAN_DONE_MERGE,
				    1);
	eventpoll_test_free(fixture);
}

static void eventpoll_test_callback_state(struct kunit *test)
{
	struct eventpoll_test *fixture;
	const unsigned int order[] = { 0, 1 };
	struct list_head batch;
	wait_queue_entry_t waiter;

	fixture = eventpoll_test_alloc(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	INIT_LIST_HEAD(&batch);
	eventpoll_test_reset_counters();
	init_waitqueue_func_entry(&waiter, eventpoll_test_wake);
	add_wait_queue(&fixture->ep.wq, &waiter);

	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 0, (void *)EPOLLIN));
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 0, (void *)EPOLLIN));
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 1, (void *)EPOLLIN));
	fixture->epi[1].event.events = EPOLLONESHOT;
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 1, (void *)EPOLLIN));
	fixture->epi[2].event.events = EPOLLOUT;
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 2, (void *)EPOLLIN));

	ep_start_scan(&fixture->ep, &batch);
	fixture->epi[1].event.events = EPOLLIN;
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 0, (void *)EPOLLIN));
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 1, (void *)EPOLLIN));
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 0, (void *)EPOLLIN));
	KUNIT_EXPECT_PTR_EQ(test, &fixture->epi[1],
			    READ_ONCE(fixture->ep.ovflist));
	KUNIT_EXPECT_PTR_EQ(test, &fixture->epi[0],
			    fixture->epi[1].ovflist_next);
	KUNIT_EXPECT_PTR_EQ(test, (void *)NULL,
			    (void *)fixture->epi[0].ovflist_next);
	ep_done_scan(&fixture->ep, &batch);
	KUNIT_EXPECT_TRUE(test, eventpoll_test_ready_order(fixture, order,
							   ARRAY_SIZE(order)));

	fixture->pwq[3].whead = &fixture->ep.poll_wait;
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 3,
						(void *)(EPOLLIN | POLLFREE)));
	KUNIT_EXPECT_PTR_EQ(test, (void *)NULL,
			    (void *)READ_ONCE(fixture->pwq[3].whead));
	fixture->epi[4].event.events = EPOLLONESHOT;
	fixture->pwq[4].whead = &fixture->ep.poll_wait;
	KUNIT_EXPECT_EQ(test, 1,
			eventpoll_test_callback(fixture, 4, (void *)POLLFREE));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->pwq[4].wait.entry));
	KUNIT_EXPECT_PTR_EQ(test, (void *)NULL,
			    (void *)READ_ONCE(fixture->pwq[4].whead));
	remove_wait_queue(&fixture->ep.wq, &waiter);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_CALLBACK_READY,
				    1);
	eventpoll_test_expect_count(test,
				    RUST_EVENTPOLL_STAGE_CALLBACK_OVERFLOW, 2);
	eventpoll_test_expect_count(test,
				    RUST_EVENTPOLL_STAGE_CALLBACK_DISABLED, 2);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_CALLBACK_FILTER,
				    1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_CALLBACK_WAKE,
				    1);
	eventpoll_test_free(fixture);
}

static void eventpoll_test_delivery_policy(struct kunit *test)
{
	struct eventpoll_test *fixture;
	struct epoll_event __user *events;
	struct epoll_event event;
	unsigned long address;

	fixture = eventpoll_test_alloc(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	address = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE,
				PROT_READ | PROT_WRITE,
				MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	events = (struct epoll_event *)address;
	atomic_set(&fixture->poll_mask, EPOLLIN);
	eventpoll_test_reset_counters();

	list_add_tail(&fixture->epi[0].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, 1, ep_send_events(&fixture->ep, events, 2));
	KUNIT_ASSERT_TRUE(test, eventpoll_test_copy_event(&event, events));
	KUNIT_EXPECT_EQ(test, EPOLLIN, event.events);
	KUNIT_EXPECT_EQ(test, 0, event.data);
	KUNIT_EXPECT_FALSE(test, list_empty(&fixture->epi[0].rdllink));

	list_del_init(&fixture->epi[0].rdllink);
	fixture->epi[1].event.events = EPOLLIN | EPOLLONESHOT;
	list_add_tail(&fixture->epi[1].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, 1, ep_send_events(&fixture->ep, events, 2));
	KUNIT_EXPECT_EQ(test, EPOLLONESHOT,
			READ_ONCE(fixture->epi[1].event.events));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->epi[1].rdllink));

	fixture->epi[2].event.events = EPOLLIN | EPOLLET;
	list_add_tail(&fixture->epi[2].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, 1, ep_send_events(&fixture->ep, events, 2));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->epi[2].rdllink));

	atomic_set(&fixture->poll_mask, 0);
	fixture->epi[3].event.events = EPOLLIN;
	list_add_tail(&fixture->epi[3].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, 0, ep_send_events(&fixture->ep, events, 2));
	KUNIT_EXPECT_TRUE(test, list_empty(&fixture->epi[3].rdllink));
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_DELIVER_LEVEL,
				    1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_DELIVER_ONESHOT,
				    1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_DELIVER_EMPTY,
				    1);
	eventpoll_test_free(fixture);
}

static void eventpoll_test_delivery_failure(struct kunit *test)
{
	struct eventpoll_test *fixture;
	struct epoll_event __user *events;
	struct epoll_event event;
	struct epoll_event __user *bad = (struct epoll_event __user *)1;
	unsigned long address;

	fixture = eventpoll_test_alloc(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	address = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE,
				PROT_READ | PROT_WRITE,
				MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	events = (struct epoll_event *)address;
	atomic_set(&fixture->poll_mask, EPOLLIN);
	eventpoll_test_reset_counters();

	list_add_tail(&fixture->epi[0].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, -EFAULT, ep_send_events(&fixture->ep, bad, 1));
	KUNIT_EXPECT_FALSE(test, list_empty(&fixture->epi[0].rdllink));
	KUNIT_EXPECT_EQ(test, 1, ep_send_events(&fixture->ep, events, 1));
	KUNIT_ASSERT_TRUE(test, eventpoll_test_copy_event(&event, events));
	KUNIT_EXPECT_EQ(test, EPOLLIN, event.events);

	list_del_init(&fixture->epi[0].rdllink);
	list_add_tail(&fixture->epi[0].rdllink, &fixture->ep.rdllist);
	KUNIT_EXPECT_EQ(test, 0, ep_send_events(&fixture->ep, events, 0));
	KUNIT_EXPECT_FALSE(test, list_empty(&fixture->epi[0].rdllink));
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_DELIVER_FAULT,
				    1);
	eventpoll_test_expect_count(test, RUST_EVENTPOLL_STAGE_SEND_MAX, 1);
	eventpoll_test_free(fixture);
}

static int eventpoll_test_worker(void *data)
{
	struct eventpoll_test_worker *worker = data;
	unsigned int index;

	for (index = worker->first; index <= worker->last; index++) {
		if (eventpoll_test_callback(worker->fixture, index,
					    (void *)EPOLLIN) != 1)
			atomic_inc(&worker->errors);
	}
	complete(&worker->done);
	return 0;
}

static void eventpoll_test_concurrent_callbacks(struct kunit *test)
{
	struct eventpoll_test *fixture;
	struct eventpoll_test_worker workers[EVENTPOLL_TEST_WORKERS] = {};
	struct task_struct *tasks[EVENTPOLL_TEST_WORKERS] = {};
	unsigned int per_worker =
		EVENTPOLL_TEST_CONCURRENT_ITEMS / EVENTPOLL_TEST_WORKERS;
	unsigned int index;
	bool timed_out = false;

	fixture = eventpoll_test_alloc(test);
	KUNIT_ASSERT_NOT_NULL(test, fixture);

	for (index = 0; index < EVENTPOLL_TEST_WORKERS; index++) {
		workers[index].fixture = fixture;
		workers[index].first = index * per_worker;
		workers[index].last = workers[index].first + per_worker - 1;
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(eventpoll_test_worker,
					   &workers[index],
					   "eventpoll-ready-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < EVENTPOLL_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 EVENTPOLL_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < EVENTPOLL_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	for (index = 0; index < EVENTPOLL_TEST_CONCURRENT_ITEMS; index++)
		KUNIT_EXPECT_FALSE(test,
				   list_empty(&fixture->epi[index].rdllink));
	KUNIT_EXPECT_EQ(test, EVENTPOLL_TEST_CONCURRENT_ITEMS,
			eventpoll_test_ready_count(fixture));
	eventpoll_test_free(fixture);
}

static struct kunit_case eventpoll_ready_list_test_cases[] = {
	KUNIT_CASE(eventpoll_test_scan_transition),
	KUNIT_CASE(eventpoll_test_callback_state),
	KUNIT_CASE(eventpoll_test_delivery_policy),
	KUNIT_CASE(eventpoll_test_delivery_failure),
	KUNIT_CASE_SLOW(eventpoll_test_concurrent_callbacks),
	{}
};

static struct kunit_suite eventpoll_ready_list_test_suite = {
	.name = "eventpoll_ready_list",
	.test_cases = eventpoll_ready_list_test_cases,
};

kunit_test_suite(eventpoll_ready_list_test_suite);

MODULE_DESCRIPTION("KUnit tests for eventpoll ready-list state");
MODULE_LICENSE("GPL");
