/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_EVENTPOLL_WATCH_RUST_H
#define _LINUX_EVENTPOLL_WATCH_RUST_H

#include <linux/eventpoll-ready-list-rust.h>
#include <linux/file.h>
#include <linux/list.h>
#include <linux/mutex.h>
#include <linux/poll.h>
#include <linux/rbtree.h>
#include <linux/spinlock.h>
#include <linux/types.h>
#include <linux/wait.h>

struct file;
struct eventpoll;
struct epitem;

#define EPOLL_WATCH_PATH_ARR_SIZE 5

/*
 * Wrapper anchor for file->f_ep when the watched file is not itself an
 * eventpoll; for the epoll-watches-epoll case, file->f_ep points at
 * &watched_ep->refs directly. The ->next field threads
 * ctx->tfile_check_list during one EPOLL_CTL_ADD path check. The ->file
 * field holds a reference to the associated file while the head is on
 * the list.
 */
struct epitems_head {
	struct hlist_head epitems;
	struct epitems_head *next;
	struct file *file;
};

/*
 * Per-do_epoll_ctl() scratch for the loop and path checks. It is
 * allocated on the caller's stack and is valid while epnested_mutex is
 * held.
 */
struct ep_ctl_ctx {
	struct eventpoll *inserting_into;
	struct epitems_head *tfile_check_list;
	int path_count[EPOLL_WATCH_PATH_ARR_SIZE];
};

/* Wrapper struct used while installing poll wait entries. */
struct ep_pqueue {
	poll_table pt;
	struct epitem *epi;
};

#ifdef CONFIG_RUST_EPOLL_WATCH_STATE
int ep_insert(struct ep_ctl_ctx *ctx, struct eventpoll *ep,
	      const struct epoll_event *event, struct epoll_key *tf,
	      int full_check);
int ep_modify(struct eventpoll *ep, struct epitem *epi,
	      const struct epoll_event *event);
void ep_remove(struct eventpoll *ep, struct epitem *epi);
void ep_drain_pollwaits(struct eventpoll *ep);
void ep_drain_tree(struct eventpoll *ep);
void ep_clear_and_put(struct eventpoll *ep);
void ep_free(struct eventpoll *ep);

struct file *rust_helper_epoll_watch_file_get(int fd);
void rust_helper_epoll_watch_file_put(struct file *file);
bool rust_helper_epoll_watch_file_can_poll(struct file *file);
bool rust_helper_epoll_watch_is_file_epoll(struct file *file);
void rust_helper_epoll_watch_take_care_of_wakeup(struct epoll_event *event,
						 bool has_event);
u32 rust_helper_epoll_watch_exclusive_ok_bits(void);
u32 rust_helper_epoll_watch_error_hup_bits(void);

int rust_helper_epoll_watch_ep_ctl_lock(struct ep_ctl_ctx *ctx,
					struct eventpoll *ep, int op,
					struct file *epfile, struct file *tfile,
					bool nonblock);
void rust_helper_epoll_watch_ep_ctl_unlock(struct ep_ctl_ctx *ctx,
					   struct eventpoll *ep,
					   int full_check);
struct epitem *rust_helper_epoll_watch_ep_find(struct eventpoll *ep,
					       struct epoll_key *tf);

void rust_helper_epoll_watch_mutex_lock(struct eventpoll *ep);
void rust_helper_epoll_watch_mutex_unlock(struct eventpoll *ep);
void rust_helper_epoll_watch_target_mutex_lock(struct eventpoll *ep);
void rust_helper_epoll_watch_target_mutex_unlock(struct eventpoll *ep);

struct epitem *
rust_helper_epoll_watch_alloc_epitem(struct eventpoll *ep,
				     const struct epoll_event *event,
				     struct epoll_key *tf);
bool rust_helper_epoll_watch_epitem_is_error(const struct epitem *epi);
int rust_helper_epoll_watch_epitem_error(const struct epitem *epi);
void rust_helper_epoll_watch_free_unregistered_epitem(struct eventpoll *ep,
						      struct epitem *epi);
int rust_helper_epoll_watch_attach_file(struct file *file, struct epitem *epi);
void rust_helper_epoll_watch_list_file(struct file *file,
				       struct ep_ctl_ctx *ctx);
void rust_helper_epoll_watch_rbtree_insert(struct eventpoll *ep,
					   struct epitem *epi);
void rust_helper_epoll_watch_get(struct eventpoll *ep);
bool rust_helper_epoll_watch_put(struct eventpoll *ep);
int rust_helper_epoll_watch_reverse_path_check(struct ep_ctl_ctx *ctx);

bool rust_helper_epoll_watch_has_wakeup_source(const struct epitem *epi);
int rust_helper_epoll_watch_create_wakeup_source(struct epitem *epi);
void rust_helper_epoll_watch_destroy_wakeup_source(struct epitem *epi);
void rust_helper_epoll_watch_set_interest(struct epitem *epi,
					  const struct epoll_event *event);
void rust_helper_epoll_watch_memory_barrier(void);
void rust_helper_epoll_watch_init_plain_poll_table(poll_table *pt);
void rust_helper_epoll_watch_init_insert_poll_table(struct ep_pqueue *epq,
						    struct epitem *epi);
bool rust_helper_epoll_watch_poll_queue_ok(const struct ep_pqueue *epq);
u32 rust_helper_epoll_watch_item_poll(const struct epitem *epi, poll_table *pt,
				      int depth);
void rust_helper_epoll_watch_set_busy_poll_napi_id(struct epitem *epi);
bool rust_helper_epoll_watch_item_linked(const struct epitem *epi);
void rust_helper_epoll_watch_lock_ready(struct eventpoll *ep);
void rust_helper_epoll_watch_unlock_ready(struct eventpoll *ep);
void rust_helper_epoll_watch_add_ready_tail(struct epitem *epi);
void rust_helper_epoll_watch_pm_stay_awake_epi(struct epitem *epi);
bool rust_helper_epoll_watch_waitqueue_active(wait_queue_head_t *wq);
void rust_helper_epoll_watch_wake_up(wait_queue_head_t *wq);
void rust_helper_epoll_watch_safewake(struct eventpoll *ep, struct epitem *epi,
				      u32 pollflags);

void rust_helper_epoll_watch_assert_holds(struct eventpoll *ep);
void rust_helper_epoll_watch_unregister_pollwait(struct eventpoll *ep,
						 struct epitem *epi);
struct file *rust_helper_epoll_watch_pin_file(const struct epitem *epi);
void rust_helper_epoll_watch_remove_file(struct eventpoll *ep,
					 struct epitem *epi, struct file *file);
void rust_helper_epoll_watch_remove_epi(struct eventpoll *ep,
					struct epitem *epi);
void rust_helper_epoll_watch_warn_last_put(void);

void rust_helper_epoll_watch_lock_file(struct file *file);
void rust_helper_epoll_watch_unlock_file(struct file *file);
bool rust_helper_epoll_watch_file_has_epitems(struct file *file);
struct epitem *rust_helper_epoll_watch_first_file_epi(struct file *file);

struct rb_node *rust_helper_epoll_watch_rb_first(struct eventpoll *ep);
struct rb_node *rust_helper_epoll_watch_rb_next(struct rb_node *node);
struct epitem *rust_helper_epoll_watch_rb_epi(struct rb_node *node);
void rust_helper_epoll_watch_cond_resched(void);

void rust_helper_epoll_watch_resume_napi_irqs(struct eventpoll *ep);
void rust_helper_epoll_watch_mutex_destroy(struct eventpoll *ep);
void rust_helper_epoll_watch_put_user_watches(struct eventpoll *ep);
void rust_helper_epoll_watch_wakeup_source_unregister(struct wakeup_source *ws);
void rust_helper_epoll_watch_free_eventpoll_rcu(struct eventpoll *ep);
#endif /* CONFIG_RUST_EPOLL_WATCH_STATE */

#ifdef CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST
enum {
	EPOLL_WATCH_BRIDGE_CREATE = 0,
	EPOLL_WATCH_BRIDGE_COUNT = 1,
	EPOLL_WATCH_BRIDGE_EVENT = 2,
	EPOLL_WATCH_BRIDGE_USER_WATCHES = 3,
	EPOLL_WATCH_BRIDGE_FILE_HAS_EP = 4,
	EPOLL_WATCH_BRIDGE_READY_COUNT = 5,
	EPOLL_WATCH_BRIDGE_POLLWAIT = 6,
};

long epoll_watch_state_test_bridge(unsigned int operation, int fd, int target,
				   long value);

#ifdef CONFIG_RUST_EPOLL_WATCH_STATE
enum {
	EPOLL_WATCH_TEST_STAGE_CTL = 0,
	EPOLL_WATCH_TEST_STAGE_CTL_FILE = 1,
	EPOLL_WATCH_TEST_STAGE_RELEASE_FILE = 2,
	EPOLL_WATCH_TEST_STAGE_INSERT = 3,
	EPOLL_WATCH_TEST_STAGE_MODIFY = 4,
	EPOLL_WATCH_TEST_STAGE_REMOVE = 5,
	EPOLL_WATCH_TEST_STAGE_DRAIN_POLLWAITS = 6,
	EPOLL_WATCH_TEST_STAGE_DRAIN_TREE = 7,
	EPOLL_WATCH_TEST_STAGE_CLEAR_AND_PUT = 8,
	EPOLL_WATCH_TEST_STAGE_FREE = 9,
	EPOLL_WATCH_TEST_STAGE_ALLOC = 10,
	EPOLL_WATCH_TEST_STAGE_ATTACH = 11,
	EPOLL_WATCH_TEST_STAGE_REVERSE_PATH = 12,
	EPOLL_WATCH_TEST_STAGE_WAKEUP = 13,
	EPOLL_WATCH_TEST_STAGE_POLL_QUEUE = 14,
	EPOLL_WATCH_TEST_STAGE_READY_PUBLISH = 15,
	EPOLL_WATCH_TEST_STAGE_COUNT = 16,
};

void rust_epoll_watch_state_test_reset(void);
unsigned int rust_epoll_watch_state_test_count(unsigned int stage);
unsigned int rust_epoll_watch_state_test_failure_count(void);
void rust_epoll_watch_state_test_fail_next(unsigned int stage);
#endif /* CONFIG_RUST_EPOLL_WATCH_STATE */
#endif /* CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST */

#endif /* _LINUX_EVENTPOLL_WATCH_RUST_H */
