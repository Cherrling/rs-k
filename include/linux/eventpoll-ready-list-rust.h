/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_EVENTPOLL_READY_LIST_RUST_H
#define _LINUX_EVENTPOLL_READY_LIST_RUST_H

#include <linux/eventpoll.h>
#include <linux/list.h>
#include <linux/mutex.h>
#include <linux/poll.h>
#include <linux/rbtree.h>
#include <linux/refcount.h>
#include <linux/seqlock.h>
#include <linux/spinlock.h>
#include <linux/types.h>
#include <linux/wait.h>

struct file;
struct user_struct;
struct wakeup_source;

#define EP_UNACTIVE_PTR ((void *)-1L)

/* Wait structure used by the poll hooks. */
struct eppoll_entry {
	struct eppoll_entry *next;
	struct epitem *base;
	wait_queue_entry_t wait;
	wait_queue_head_t *whead;
};

/*
 * One watched file descriptor. The union saves one pointer per item while
 * the item is linked in the RB tree.
 */
struct epitem {
	union {
		struct rb_node rbn;
		struct rcu_head rcu;
	};

	struct list_head rdllink;
	struct epitem *ovflist_next;
	struct epoll_key ffd;
	struct eppoll_entry *pwqlist;
	struct eventpoll *ep;
	struct hlist_node fllink;
	struct wakeup_source __rcu *ws;
	struct epoll_event event;
};

/* One eventpoll file descriptor. */
struct eventpoll {
	/* Serializes control operations and the event delivery scan. */
	struct mutex mtx;
	wait_queue_head_t wq;
	wait_queue_head_t poll_wait;
	struct list_head rdllist;
	/* Protects rdllist and ovflist. */
	spinlock_t lock;
	seqcount_spinlock_t seq;
	struct rb_root_cached rbr;
	struct epitem *ovflist;
	struct wakeup_source *ws;
	struct user_struct *user;
	struct file *file;
	u64 gen;
	struct hlist_head refs;
	u8 loop_check_depth;
	refcount_t refcount;
	struct rcu_head rcu;

#ifdef CONFIG_NET_RX_BUSY_POLL
	unsigned int napi_id;
	u32 busy_poll_usecs;
	u16 busy_poll_budget;
	bool prefer_busy_poll;
#endif

#ifdef CONFIG_DEBUG_LOCK_ALLOC
	u8 nests;
#endif
};

enum {
	RUST_EVENTPOLL_STAGE_EVENTS_AVAILABLE = 0,
	RUST_EVENTPOLL_STAGE_SCAN_ENTRY = 1,
	RUST_EVENTPOLL_STAGE_SCAN_SEQ = 2,
	RUST_EVENTPOLL_STAGE_SCAN_SPLICE = 3,
	RUST_EVENTPOLL_STAGE_SCAN_ENTER = 4,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_ENTRY = 5,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_OVERFLOW = 6,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_CLEAR = 7,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_REQUEUE = 8,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_EXIT = 9,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_MERGE = 10,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_WAKE = 11,
	RUST_EVENTPOLL_STAGE_SCAN_DONE_EXIT_ENTRY = 12,
	RUST_EVENTPOLL_STAGE_CALLBACK_ENTRY = 13,
	RUST_EVENTPOLL_STAGE_CALLBACK_DISABLED = 14,
	RUST_EVENTPOLL_STAGE_CALLBACK_FILTER = 15,
	RUST_EVENTPOLL_STAGE_CALLBACK_OVERFLOW = 16,
	RUST_EVENTPOLL_STAGE_CALLBACK_READY = 17,
	RUST_EVENTPOLL_STAGE_CALLBACK_WAKE = 18,
	RUST_EVENTPOLL_STAGE_CALLBACK_FINALLY = 19,
	RUST_EVENTPOLL_STAGE_DELIVER_ENTRY = 20,
	RUST_EVENTPOLL_STAGE_DELIVER_PM = 21,
	RUST_EVENTPOLL_STAGE_DELIVER_REMOVE = 22,
	RUST_EVENTPOLL_STAGE_DELIVER_REPOLL = 23,
	RUST_EVENTPOLL_STAGE_DELIVER_EMPTY = 24,
	RUST_EVENTPOLL_STAGE_DELIVER_COPY = 25,
	RUST_EVENTPOLL_STAGE_DELIVER_FAULT = 26,
	RUST_EVENTPOLL_STAGE_DELIVER_ONESHOT = 27,
	RUST_EVENTPOLL_STAGE_DELIVER_LEVEL = 28,
	RUST_EVENTPOLL_STAGE_DELIVER_DONE = 29,
	RUST_EVENTPOLL_STAGE_SEND_ENTRY = 30,
	RUST_EVENTPOLL_STAGE_SEND_SIGNAL = 31,
	RUST_EVENTPOLL_STAGE_SEND_LOCK = 32,
	RUST_EVENTPOLL_STAGE_SEND_START = 33,
	RUST_EVENTPOLL_STAGE_SEND_LOOP = 34,
	RUST_EVENTPOLL_STAGE_SEND_MAX = 35,
	RUST_EVENTPOLL_STAGE_SEND_DELIVER = 36,
	RUST_EVENTPOLL_STAGE_SEND_DONE = 37,
	RUST_EVENTPOLL_STAGE_SEND_UNLOCK = 38,
	RUST_EVENTPOLL_STAGE_COUNT = 39,
};

#ifdef CONFIG_RUST_EVENTPOLL_READY_LIST
bool ep_events_available(struct eventpoll *ep);
#endif

#if defined(CONFIG_RUST_EVENTPOLL_READY_LIST) || \
	defined(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)
void ep_start_scan(struct eventpoll *ep, struct list_head *scan_batch);
void ep_done_scan(struct eventpoll *ep, struct list_head *scan_batch);
int ep_poll_callback(wait_queue_entry_t *wait, unsigned int mode, int sync,
		     void *key);
int ep_deliver_event(struct eventpoll *ep, struct epitem *epi, poll_table *pt,
		     struct epoll_event __user **uevents,
		     struct list_head *scan_batch);
int ep_send_events(struct eventpoll *ep, struct epoll_event __user *events,
		   int maxevents);
#endif

#ifdef CONFIG_RUST_EVENTPOLL_READY_LIST
unsigned long rust_helper_eventpoll_lock_irqsave(struct eventpoll *ep);
void rust_helper_eventpoll_unlock_irqrestore(struct eventpoll *ep,
					     unsigned long flags);
void rust_helper_eventpoll_lock_irq(struct eventpoll *ep);
void rust_helper_eventpoll_unlock_irq(struct eventpoll *ep);
void rust_helper_eventpoll_write_seqcount_begin(struct eventpoll *ep);
void rust_helper_eventpoll_write_seqcount_end(struct eventpoll *ep);
unsigned int rust_helper_eventpoll_read_seqcount_begin(struct eventpoll *ep);
bool rust_helper_eventpoll_read_seqcount_retry(struct eventpoll *ep,
					       unsigned int seq);
bool rust_helper_eventpoll_list_empty(const struct list_head *head);
bool rust_helper_eventpoll_list_empty_careful(const struct list_head *head);
void rust_helper_eventpoll_list_head_init(struct list_head *head);
void rust_helper_eventpoll_list_splice_init(struct list_head *list,
					    struct list_head *head);
void rust_helper_eventpoll_list_splice(struct list_head *list,
				       struct list_head *head);
void rust_helper_eventpoll_list_add(struct list_head *entry,
				    struct list_head *head);
void rust_helper_eventpoll_list_add_tail(struct list_head *entry,
					 struct list_head *head);
void rust_helper_eventpoll_list_del_init(struct list_head *entry);
struct epitem *rust_helper_eventpoll_epi_from_wait(wait_queue_entry_t *wait);
struct epitem *rust_helper_eventpoll_epi_from_rdllink(struct list_head *link);
struct eppoll_entry *
rust_helper_eventpoll_pwq_from_wait(wait_queue_entry_t *wait);
void rust_helper_eventpoll_set_busy_poll_napi_id(struct epitem *epi);
struct wakeup_source *
rust_helper_eventpoll_wakeup_source(const struct epitem *epi);
bool rust_helper_eventpoll_wakeup_source_active(const struct wakeup_source *ws);
void rust_helper_eventpoll_pm_stay_awake(struct wakeup_source *ws);
void rust_helper_eventpoll_pm_relax(struct wakeup_source *ws);
void rust_helper_eventpoll_pm_stay_awake_epi(struct epitem *epi);
void rust_helper_eventpoll_pm_stay_awake_rcu(struct epitem *epi);
void rust_helper_eventpoll_pollfree_clear(struct eppoll_entry *pwq);
bool rust_helper_eventpoll_waitqueue_active(wait_queue_head_t *wq);
void rust_helper_eventpoll_wake_up(wait_queue_head_t *wq);
void rust_helper_eventpoll_wake_up_sync(wait_queue_head_t *wq);
void rust_helper_eventpoll_safewake(struct eventpoll *ep, struct epitem *epi,
				    __poll_t pollflags);
__poll_t rust_helper_eventpoll_key_to_poll(void *key);
void rust_helper_eventpoll_init_poll_table(poll_table *pt);
__poll_t rust_helper_eventpoll_item_poll(const struct epitem *epi,
					 poll_table *pt, int depth);
struct epoll_event __user *
rust_helper_eventpoll_put_uevent(__poll_t revents, __u64 data,
				 struct epoll_event __user *uevent);
bool rust_helper_eventpoll_fatal_signal_pending(void);
void rust_helper_eventpoll_assert_irqs_enabled(void);
void rust_helper_eventpoll_mutex_lock(struct eventpoll *ep);
void rust_helper_eventpoll_mutex_unlock(struct eventpoll *ep);

#ifdef CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST
void rust_eventpoll_ready_list_test_reset(void);
unsigned int rust_eventpoll_ready_list_test_count(unsigned int stage);
#endif
#endif /* CONFIG_RUST_EVENTPOLL_READY_LIST */

#endif /* _LINUX_EVENTPOLL_READY_LIST_RUST_H */
