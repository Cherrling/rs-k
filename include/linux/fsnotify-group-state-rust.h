/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FSNOTIFY_GROUP_STATE_RUST_H
#define _LINUX_FSNOTIFY_GROUP_STATE_RUST_H

#include <linux/fsnotify_backend.h>
#include <linux/fsnotify-event-state-rust.h>

#define RUST_FSNOTIFY_GROUP_TEST_STAGE_ENTRY 0
#define RUST_FSNOTIFY_GROUP_TEST_STAGE_PROGRESS 1
#define RUST_FSNOTIFY_GROUP_TEST_STAGE_ROLLBACK 2
#define RUST_FSNOTIFY_GROUP_TEST_STAGE_COMPLETE 3
#define RUST_FSNOTIFY_GROUP_TEST_STAGE_COUNT 4

#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC 1
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_STOP_QUEUEING 2
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_DESTROY 3
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_GET 4
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_PUT 5
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_FASYNC 6
#define RUST_FSNOTIFY_GROUP_TEST_ENTRY_COUNT 6

#define RUST_FSNOTIFY_GROUP_TEST_TRACE_GFP_SELECTED 1
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_ALLOC 2
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_REFCOUNT_SET 3
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_USER_WAITS_RESET 4
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LOCK_INIT 5
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LIST_INIT 6
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_WAITQ_INIT 7
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_MAX_EVENTS_SET 8
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_MARK_MUTEX_INIT 9
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_MARKS_LIST_INIT 10
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_OPS_SET 11
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_FLAGS_SET 12
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_LOCK 13
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_SHUTDOWN 14
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_UNLOCK 15
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_GET_INCREMENT 16
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_DECREMENT 17
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_FINAL 18
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_FREE_GROUP_PRIV 19
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_MEMCG_PUT 20
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_MUTEX_DESTROY 21
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_GROUP_FREE 22
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_STOP 23
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_CLEAR_MARKS 24
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_USER_WAITS 25
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_MARKS 26
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_FLUSH 27
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_OVERFLOW_CHECK 28
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_FREE_OVERFLOW 29
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_PUT 30
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_GROUP 31
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_HELPER 32
#define RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_RESULT 33

#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE

struct fsnotify_group *rust_helper_fsnotify_group_alloc(gfp_t gfp);
void rust_helper_fsnotify_group_free(struct fsnotify_group *group);
void rust_helper_fsnotify_group_refcount_set(struct fsnotify_group *group,
					     int value);
void rust_helper_fsnotify_group_refcount_inc(struct fsnotify_group *group);
bool rust_helper_fsnotify_group_refcount_dec_and_test(
	struct fsnotify_group *group);
void rust_helper_fsnotify_group_user_waits_reset(struct fsnotify_group *group);
void rust_helper_fsnotify_group_wait_user_waits(struct fsnotify_group *group);
void rust_helper_fsnotify_group_notification_lock_init(
	struct fsnotify_group *group);
void rust_helper_fsnotify_group_notification_list_init(
	struct fsnotify_group *group);
void rust_helper_fsnotify_group_notification_waitq_init(
	struct fsnotify_group *group);
void rust_helper_fsnotify_group_mark_mutex_init(struct fsnotify_group *group);
void rust_helper_fsnotify_group_marks_list_init(struct fsnotify_group *group);
void rust_helper_fsnotify_group_set_max_events(struct fsnotify_group *group,
					       unsigned int max_events);
void rust_helper_fsnotify_group_set_ops(struct fsnotify_group *group,
					const struct fsnotify_ops *ops);
void rust_helper_fsnotify_group_set_flags(struct fsnotify_group *group,
					  int flags);
void rust_helper_fsnotify_group_set_shutdown(struct fsnotify_group *group,
					     bool shutdown);
void rust_helper_fsnotify_group_clear_marks(struct fsnotify_group *group);
void rust_helper_fsnotify_wait_marks_destroyed(void);
struct fsnotify_event *
rust_helper_fsnotify_group_overflow_event(struct fsnotify_group *group);
void rust_helper_fsnotify_group_free_priv(struct fsnotify_group *group);
void rust_helper_fsnotify_group_memcg_put(struct fsnotify_group *group);
void rust_helper_fsnotify_group_mutex_destroy(struct fsnotify_group *group);
int rust_helper_fsnotify_fasync(int fd, struct file *file, int on);

#endif /* CONFIG_RUST_FSNOTIFY_GROUP_STATE */

#ifdef CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST

#ifdef CONFIG_RUST_FSNOTIFY_GROUP_STATE

void rust_fsnotify_group_test_reset(void);
void rust_fsnotify_group_test_scope(bool isolated);
void rust_fsnotify_group_test_capture(bool active);
void rust_fsnotify_group_test_fail_next(u32 entry, u32 stage);
u32 rust_fsnotify_group_test_failure_count(void);
u32 rust_fsnotify_group_test_count(u32 entry, u32 stage);
u32 rust_fsnotify_group_test_trace_count(void);
u32 rust_fsnotify_group_test_trace_at(u32 index);
u32 rust_fsnotify_group_test_last_gfp(void);
int rust_fsnotify_group_test_fasync_result(int result);

#endif /* CONFIG_RUST_FSNOTIFY_GROUP_STATE */

#endif /* CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST */

#endif /* _LINUX_FSNOTIFY_GROUP_STATE_RUST_H */
