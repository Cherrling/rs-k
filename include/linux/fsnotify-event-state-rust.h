/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FSNOTIFY_EVENT_STATE_RUST_H
#define _LINUX_FSNOTIFY_EVENT_STATE_RUST_H

#include <linux/fsnotify_backend.h>

void fsnotify_flush_notify(struct fsnotify_group *group);

#ifdef CONFIG_RUST_FSNOTIFY_EVENT_STATE

void rust_helper_fsnotify_group_lock(struct fsnotify_group *group);
void rust_helper_fsnotify_group_unlock(struct fsnotify_group *group);
void rust_helper_fsnotify_assert_group_locked(struct fsnotify_group *group);
bool rust_helper_fsnotify_group_shutdown(struct fsnotify_group *group);
unsigned int rust_helper_fsnotify_q_len(struct fsnotify_group *group);
unsigned int rust_helper_fsnotify_max_events(struct fsnotify_group *group);
void rust_helper_fsnotify_q_len_inc(struct fsnotify_group *group);
void rust_helper_fsnotify_q_len_dec(struct fsnotify_group *group);
bool rust_helper_fsnotify_is_overflow_event(struct fsnotify_group *group,
					    struct fsnotify_event *event);
bool rust_helper_fsnotify_event_is_queued(struct fsnotify_event *event);
bool rust_helper_fsnotify_queue_is_empty(struct fsnotify_group *group);
struct fsnotify_event *
rust_helper_fsnotify_peek_first_event(struct fsnotify_group *group);
void rust_helper_fsnotify_queue_tail(struct fsnotify_group *group,
				     struct fsnotify_event *event);
void rust_helper_fsnotify_remove_queued_event(struct fsnotify_event *event);
void rust_helper_fsnotify_warn_if_queued(struct fsnotify_group *group,
					 struct fsnotify_event *event);
int rust_helper_fsnotify_call_merge(struct fsnotify_group *group,
				    struct fsnotify_event *event,
				    int (*merge)(struct fsnotify_group *,
						 struct fsnotify_event *));
void rust_helper_fsnotify_call_insert(struct fsnotify_group *group,
				      struct fsnotify_event *event,
				      void (*insert)(struct fsnotify_group *,
						     struct fsnotify_event *));
void rust_helper_fsnotify_call_free_event(struct fsnotify_group *group,
					  struct fsnotify_event *event);
void rust_helper_fsnotify_wake(struct fsnotify_group *group);
void rust_helper_fsnotify_kill_fasync(struct fsnotify_group *group);

#endif /* CONFIG_RUST_FSNOTIFY_EVENT_STATE */

#ifdef CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST

void rust_fsnotify_event_test_reset(void);
u32 rust_fsnotify_event_test_count(u32 stage);
u32 rust_fsnotify_event_test_failure_count(void);
void rust_fsnotify_event_test_fail_next(u32 stage);
int rust_fsnotify_event_test_simulate_failure(u32 stage);

#define RUST_FSNOTIFY_TEST_ENTRY 0
#define RUST_FSNOTIFY_TEST_SHUTDOWN 1
#define RUST_FSNOTIFY_TEST_OVERFLOW_CHECK 2
#define RUST_FSNOTIFY_TEST_OVERFLOW_QUEUED 3
#define RUST_FSNOTIFY_TEST_MERGE 4
#define RUST_FSNOTIFY_TEST_QUEUE 5
#define RUST_FSNOTIFY_TEST_INSERT_CALLBACK 6
#define RUST_FSNOTIFY_TEST_WAKE 7
#define RUST_FSNOTIFY_TEST_FASYNC 8
#define RUST_FSNOTIFY_TEST_DESTROY_ENTRY 9
#define RUST_FSNOTIFY_TEST_DESTROY_OVERFLOW 10
#define RUST_FSNOTIFY_TEST_DESTROY_QUEUED_CHECK 11
#define RUST_FSNOTIFY_TEST_DESTROY_LOCKED_CHECK 12
#define RUST_FSNOTIFY_TEST_DESTROY_FREE 13
#define RUST_FSNOTIFY_TEST_REMOVE_ENTRY 14
#define RUST_FSNOTIFY_TEST_REMOVE_QUEUED 15
#define RUST_FSNOTIFY_TEST_PEEK_ENTRY 16
#define RUST_FSNOTIFY_TEST_PEEK_EMPTY 17
#define RUST_FSNOTIFY_TEST_FIRST_ENTRY 18
#define RUST_FSNOTIFY_TEST_FIRST_EMPTY 19
#define RUST_FSNOTIFY_TEST_FLUSH_ENTRY 20
#define RUST_FSNOTIFY_TEST_FLUSH_EMPTY 21
#define RUST_FSNOTIFY_TEST_FLUSH_REMOVE 22
#define RUST_FSNOTIFY_TEST_FLUSH_DESTROY 23
#define RUST_FSNOTIFY_TEST_COOKIE_ENTRY 24
#define RUST_FSNOTIFY_TEST_STAGE_COUNT 25

#endif /* CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST */

#endif /* _LINUX_FSNOTIFY_EVENT_STATE_RUST_H */
