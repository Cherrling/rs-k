/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust block-mq request state.
 */

#ifndef _LINUX_BLK_MQ_REQUEST_STATE_RUST_H
#define _LINUX_BLK_MQ_REQUEST_STATE_RUST_H

#include <linux/blk-mq.h>
#include <linux/types.h>

struct blk_mq_alloc_data;
struct blk_mq_ctx;
struct blk_plug;

#ifdef CONFIG_RUST_BLOCK_MQ_REQUEST_STATE

#define RUST_BLK_MQ_REQUEST_NO_TAG (~0U)

struct blk_plug *rust_helper_blk_mq_request_current_plug(void);
int rust_helper_blk_mq_request_rq_list_empty(const struct rq_list *list);
struct request *rust_helper_blk_mq_request_rq_list_peek(struct rq_list *list);
struct request *rust_helper_blk_mq_request_rq_list_pop(struct rq_list *list);
void rust_helper_blk_mq_request_rq_list_add_head(struct rq_list *list,
						 struct request *rq);
void rust_helper_blk_mq_request_list_init(struct request *rq);
struct blk_mq_ctx *rust_helper_blk_mq_request_get_ctx(struct request_queue *q);
struct blk_mq_ctx *
rust_helper_blk_mq_request_get_ctx_cpu(struct request_queue *q,
				       unsigned int cpu);
struct blk_mq_hw_ctx *
rust_helper_blk_mq_request_map_queue(blk_opf_t opf, struct blk_mq_ctx *ctx);
int rust_helper_blk_mq_request_first_online_cpu(struct blk_mq_hw_ctx *hctx);
bool rust_helper_blk_mq_request_queue_alloc_time(struct request_queue *q);
bool rust_helper_blk_mq_request_queue_flag(struct request_queue *q,
					   unsigned int flag);
void rust_helper_blk_mq_request_limit_depth(struct request_queue *q,
					    blk_opf_t opf,
					    struct blk_mq_alloc_data *data);
struct request *rust_helper_blk_mq_request_error_ptr(int error);
void rust_helper_blk_mq_request_rq_time_init(struct request *rq,
					     u64 alloc_time_ns);
void rust_helper_blk_mq_request_rq_hash_init(struct request *rq);
void rust_helper_blk_mq_request_prepare_scheduler(struct request *rq);
void rust_helper_blk_mq_request_crypto_defaults(struct request *rq);
void rust_helper_blk_mq_request_ref_set(struct request *rq, int value);
void rust_helper_blk_mq_request_inc_active(struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_request_dec_active(struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_request_add_active(struct blk_mq_hw_ctx *hctx, int nr);
void rust_helper_blk_mq_request_q_usage_get_many(struct request_queue *q,
						 unsigned int nr);
void rust_helper_blk_mq_request_msleep_short(void);
void rust_helper_blk_mq_request_prefetch(struct request *rq);
u64 rust_helper_blk_mq_request_time_ns(void);
void rust_helper_blk_mq_request_trace_issue(struct request *rq);
unsigned int rust_helper_blk_mq_request_rq_sectors(struct request *rq);
void rust_helper_blk_mq_request_qos_issue(struct request_queue *q,
					  struct request *rq);
void rust_helper_blk_mq_request_warn_once(bool condition);
void rust_helper_blk_mq_request_add_timer(struct request *rq);
bool rust_helper_blk_mq_request_has_integrity(struct request *rq);
void rust_helper_blk_mq_request_integrity_prepare(struct request *rq);
void rust_helper_blk_mq_request_set_poll_cookie(struct request *rq,
						unsigned int queue_num);
int rust_helper_blk_mq_request_raw_cpu(void);
bool rust_helper_blk_mq_request_force_irqthreads(void);
bool rust_helper_blk_mq_request_cpus_share_cache(int cpu1, int cpu2);
bool rust_helper_blk_mq_request_cpus_equal_capacity(int cpu1, int cpu2);
bool rust_helper_blk_mq_request_cpu_online(unsigned int cpu);
void rust_helper_blk_mq_request_complete_send_ipi(struct request *rq);
void rust_helper_blk_mq_request_complete_raise_softirq(struct request *rq);
void rust_helper_blk_mq_request_complete_direct(struct request *rq);
void rust_helper_blk_mq_request_zone_finish(struct request *rq);
void rust_helper_blk_mq_request_sched_finish(struct request *rq);
void rust_helper_blk_mq_request_qos_done(struct request_queue *q,
					 struct request *rq);
bool rust_helper_blk_mq_request_ref_put_and_test(struct request *rq);
void rust_helper_blk_mq_request_crypto_free(struct request *rq);
void rust_helper_blk_mq_request_pm_mark_last_busy(struct request *rq);
void rust_helper_blk_mq_request_sched_restart(struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_request_stat_add(struct request *rq, u64 now);
void rust_helper_blk_mq_request_sched_completed(struct request *rq, u64 now);
void rust_helper_blk_mq_request_account_io_done(struct request *rq, u64 now);
int rust_helper_blk_mq_request_end_io_call(struct request *rq,
					   blk_status_t error);
bool rust_helper_blk_mq_request_update(struct request *rq, blk_status_t error,
				       unsigned int bytes);
unsigned int rust_helper_blk_mq_request_rq_bytes(struct request *rq);
void rust_helper_blk_mq_request_warn_bug(bool condition);
void rust_helper_blk_mq_request_write_state(struct request *rq,
					    unsigned int state);
unsigned int rust_helper_blk_mq_request_read_state(struct request *rq);

struct request *rust_blk_mq_request_alloc(struct blk_mq_alloc_data *data);
bool rust_blk_mq_request_late_init(struct request *rq, u64 alloc_time_ns);
void rust_blk_mq_request_finish(struct request *rq);
void rust_blk_mq_request_free_final(struct request *rq);
void rust_blk_mq_request_end_acct(struct request *rq, u64 now);

#ifdef CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST

#define RUST_BLK_MQ_REQUEST_STATE_TEST_ALLOC 0
#define RUST_BLK_MQ_REQUEST_STATE_TEST_CACHE 1
#define RUST_BLK_MQ_REQUEST_STATE_TEST_QUEUE_ENTER 2
#define RUST_BLK_MQ_REQUEST_STATE_TEST_BATCH 3
#define RUST_BLK_MQ_REQUEST_STATE_TEST_TAG 4
#define RUST_BLK_MQ_REQUEST_STATE_TEST_LATE_INIT 5
#define RUST_BLK_MQ_REQUEST_STATE_TEST_START 6
#define RUST_BLK_MQ_REQUEST_STATE_TEST_REMOTE 7
#define RUST_BLK_MQ_REQUEST_STATE_TEST_END 8
#define RUST_BLK_MQ_REQUEST_STATE_TEST_FREE 9

void rust_blk_mq_request_state_test_reset(void);
void rust_blk_mq_request_state_test_capture(bool enable);
unsigned int rust_blk_mq_request_state_test_count(unsigned int stage);
unsigned int rust_blk_mq_request_state_test_failure_count(void);
void rust_blk_mq_request_state_test_fail_next(unsigned int stage);
unsigned int rust_blk_mq_request_state_test_trace_count(void);
unsigned int rust_blk_mq_request_state_test_trace_at(unsigned int index);

#endif /* CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BLOCK_MQ_REQUEST_STATE */

#endif /* _LINUX_BLK_MQ_REQUEST_STATE_RUST_H */
