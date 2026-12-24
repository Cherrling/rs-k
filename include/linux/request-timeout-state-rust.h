/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust request timeout and requeue state.
 */

#ifndef _LINUX_REQUEST_TIMEOUT_STATE_RUST_H
#define _LINUX_REQUEST_TIMEOUT_STATE_RUST_H

#include <linux/blk-mq.h>
#include <linux/list.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_REQUEST_TIMEOUT_STATE

struct blk_expired_data {
	bool has_timedout_rq;
	unsigned long next;
	unsigned long timeout_start;
};

void __blk_mq_requeue_request(struct request *rq);
void blk_mq_requeue_work(struct work_struct *work);
void blk_mq_rq_timed_out(struct request *req);
bool blk_mq_req_expired(struct request *rq, struct blk_expired_data *expired);
bool blk_mq_check_expired(struct request *rq, void *priv);
bool blk_mq_handle_expired(struct request *rq, void *priv);
void blk_mq_timeout_work(struct work_struct *work);
unsigned long blk_rq_timeout(unsigned long timeout);
void blk_add_timer(struct request *req);

bool rust_helper_request_timeout_test_rq_timed_out(const struct request *rq);
void rust_helper_request_timeout_set_rq_timed_out(struct request *rq);
void rust_helper_request_timeout_clear_rq_timed_out(struct request *rq);
unsigned int
rust_helper_request_timeout_read_rq_timeout(const struct request *rq);
void rust_helper_request_timeout_set_rq_timeout_default(struct request *rq);
void rust_helper_request_timeout_write_deadline(struct request *rq,
						unsigned long deadline);
unsigned long
rust_helper_request_timeout_read_deadline(const struct request *rq);
unsigned long rust_helper_request_timeout_jiffies_now(void);
bool rust_helper_request_timeout_time_after_eq(unsigned long left,
					       unsigned long right);
bool rust_helper_request_timeout_time_after(unsigned long left,
					    unsigned long right);
bool rust_helper_request_timeout_time_before(unsigned long left,
					     unsigned long right);
unsigned long rust_helper_request_timeout_round_jiffies(unsigned long j);
unsigned long rust_helper_request_timeout_max_timeout(void);
bool rust_helper_request_timeout_timer_pending(const struct request_queue *q);
unsigned long
rust_helper_request_timeout_timer_expires(const struct request_queue *q);
unsigned long rust_helper_request_timeout_timer_tolerance(void);
void rust_helper_request_timeout_mod_timer(struct request_queue *q,
					   unsigned long expiry);
void rust_helper_request_timeout_schedule_timeout_work(struct request_queue *q);

void rust_helper_request_timeout_put_driver_tag(struct request *rq);
void rust_helper_request_timeout_trace_requeue(struct request *rq);
void rust_helper_request_timeout_rq_qos_requeue(struct request_queue *q,
						struct request *rq);
bool rust_helper_request_timeout_rq_started(const struct request *rq);
void rust_helper_request_timeout_write_rq_idle(struct request *rq);
void rust_helper_request_timeout_sched_requeue_request(struct request *rq);
void rust_helper_request_timeout_lock_requeue(struct request_queue *q);
void rust_helper_request_timeout_unlock_requeue(struct request_queue *q);
void rust_helper_request_timeout_list_add_tail_request(struct list_head *list,
						       struct request *rq);
void rust_helper_request_timeout_list_splice_init(struct list_head *list,
						  struct list_head *head);
bool rust_helper_request_timeout_list_empty(const struct list_head *list);
struct request *
rust_helper_request_timeout_first_request(const struct list_head *list);
void rust_helper_request_timeout_del_init_request(struct request *rq);
bool rust_helper_request_timeout_rq_dontprep(const struct request *rq);
void rust_helper_request_timeout_bypass_insert(struct request *rq);
void rust_helper_request_timeout_insert_head(struct request *rq);
void rust_helper_request_timeout_insert_tail(struct request *rq);
void rust_helper_request_timeout_run_hw_queues(struct request_queue *q);
struct request_queue *rust_helper_request_timeout_queue_from_requeue_work(
	const struct work_struct *work);
void rust_helper_request_timeout_kick_requeue_work(struct request_queue *q);
void rust_helper_request_timeout_delay_kick_requeue_work(
	struct request_queue *q, unsigned long msecs);
void rust_helper_request_timeout_list_init(struct list_head *list);
int rust_helper_request_timeout_call_callback(struct request *rq);
bool rust_helper_request_timeout_warn_once(bool condition);
unsigned int
rust_helper_request_timeout_read_rq_state(const struct request *rq);
struct request_queue *rust_helper_request_timeout_queue_from_timeout_work(
	const struct work_struct *work);
bool rust_helper_request_timeout_queue_usage_tryget(struct request_queue *q);
void rust_helper_request_timeout_queue_exit(struct request_queue *q);
void rust_helper_request_timeout_busy_iter(struct request_queue *q,
					   busy_tag_iter_fn *fn, void *priv);
void rust_helper_request_timeout_wait_quiesce(struct blk_mq_tag_set *set);
unsigned int
rust_helper_request_timeout_hw_queue_count(const struct request_queue *q);
struct blk_mq_hw_ctx *
rust_helper_request_timeout_hw_queue_at(const struct request_queue *q,
					unsigned int index);
bool rust_helper_request_timeout_hw_queue_mapped(
	const struct blk_mq_hw_ctx *hctx);
void rust_helper_request_timeout_tag_idle(struct blk_mq_hw_ctx *hctx);

#ifdef CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST

#define RUST_REQUEST_TIMEOUT_TEST_REQUEUE_RESET 0
#define RUST_REQUEST_TIMEOUT_TEST_REQUEUE_ENQUEUE 1
#define RUST_REQUEST_TIMEOUT_TEST_REQUEUE_KICK 2
#define RUST_REQUEST_TIMEOUT_TEST_REQUEUE_WORK 3
#define RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_CALLBACK 4
#define RUST_REQUEST_TIMEOUT_TEST_TIMER_RESET 5
#define RUST_REQUEST_TIMEOUT_TEST_ABORT 6
#define RUST_REQUEST_TIMEOUT_TEST_EXPIRY_CHECK 7
#define RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_SCAN 8
#define RUST_REQUEST_TIMEOUT_TEST_TIMEOUT_RESCHEDULE 9

void rust_request_timeout_state_test_reset(void);
void rust_request_timeout_state_test_capture(bool enable);
unsigned int rust_request_timeout_state_test_count(unsigned int stage);
unsigned int rust_request_timeout_state_test_failure_count(void);
void rust_request_timeout_state_test_fail_next(unsigned int stage);
unsigned int rust_request_timeout_state_test_trace_count(void);
unsigned int rust_request_timeout_state_test_trace_at(unsigned int index);

#endif /* CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_REQUEST_TIMEOUT_STATE */

#endif /* _LINUX_REQUEST_TIMEOUT_STATE_RUST_H */
