/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust block-mq scheduler state.
 */

#ifndef _LINUX_BLK_MQ_SCHEDULER_STATE_RUST_H
#define _LINUX_BLK_MQ_SCHEDULER_STATE_RUST_H

#include <linux/blk-mq.h>
#include <linux/list.h>
#include <linux/types.h>

struct blk_mq_tag_set;
struct elevator_queue;
struct elevator_tags;
struct elv_change_ctx;
struct xarray;

#ifdef CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE

bool rust_helper_blk_mq_scheduler_test_hctx_state(struct blk_mq_hw_ctx *hctx,
						  unsigned int state);
void rust_helper_blk_mq_scheduler_set_hctx_state(struct blk_mq_hw_ctx *hctx,
						 unsigned int state);
void rust_helper_blk_mq_scheduler_clear_hctx_state(struct blk_mq_hw_ctx *hctx,
						   unsigned int state);
void rust_helper_blk_mq_scheduler_set_elevator_flag(struct elevator_queue *eq,
						    unsigned int flag);
void rust_helper_blk_mq_scheduler_memory_barrier(void);
unsigned long rust_helper_blk_mq_scheduler_jiffies_now(void);
bool rust_helper_blk_mq_scheduler_time_is_before_jiffies(unsigned long when);
bool rust_helper_blk_mq_scheduler_need_resched(void);

void rust_helper_blk_mq_scheduler_list_init(struct list_head *list);
bool rust_helper_blk_mq_scheduler_list_empty(const struct list_head *list);
bool rust_helper_blk_mq_scheduler_list_empty_careful(
	const struct list_head *list);
struct request *
rust_helper_blk_mq_scheduler_list_first_request(const struct list_head *list);
struct request *rust_helper_blk_mq_scheduler_request_from_queuelist(
	const struct list_head *node);
struct request_queue *
rust_helper_blk_mq_scheduler_queue_from_tag_list(const struct list_head *node);
void rust_helper_blk_mq_scheduler_list_add_tail_request(struct list_head *list,
							struct request *rq);
void rust_helper_blk_mq_scheduler_list_add_head_request(struct list_head *list,
							struct request *rq);
void rust_helper_blk_mq_scheduler_list_cut_before(struct list_head *list,
						  struct list_head *head,
						  struct list_head *cut);
void rust_helper_blk_mq_scheduler_list_splice_tail_init(struct list_head *list,
							struct list_head *head);
void rust_helper_blk_mq_scheduler_list_splice_init(struct list_head *list,
						   struct list_head *head);

struct blk_mq_ctx *
rust_helper_blk_mq_scheduler_get_ctx(struct request_queue *q);
struct blk_mq_hw_ctx *
rust_helper_blk_mq_scheduler_map_queue(blk_opf_t opf, struct blk_mq_ctx *ctx);
void rust_helper_blk_mq_scheduler_lock_ctx(struct blk_mq_ctx *ctx);
void rust_helper_blk_mq_scheduler_unlock_ctx(struct blk_mq_ctx *ctx);
void rust_helper_blk_mq_scheduler_lock_hctx(struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_scheduler_unlock_hctx(struct blk_mq_hw_ctx *hctx);
struct blk_mq_ctx *rust_helper_blk_mq_scheduler_read_dispatch_from(
	const struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_scheduler_write_dispatch_from(
	struct blk_mq_hw_ctx *hctx, struct blk_mq_ctx *ctx);

int rust_helper_blk_mq_scheduler_get_dispatch_budget(struct request_queue *q);
void rust_helper_blk_mq_scheduler_put_dispatch_budget(struct request_queue *q,
						      int token);
void rust_helper_blk_mq_scheduler_set_rq_budget_token(struct request *rq,
						      int token);
bool rust_helper_blk_mq_scheduler_get_driver_tag(struct request *rq);
bool rust_helper_blk_mq_scheduler_hctx_stopped(struct blk_mq_hw_ctx *hctx);
bool rust_helper_blk_mq_scheduler_queue_quiesced(struct request_queue *q);

bool rust_helper_blk_mq_scheduler_shared_tags(unsigned int flags);
unsigned int
rust_helper_blk_mq_scheduler_default_nr_requests(struct blk_mq_tag_set *set);
struct elevator_tags *
rust_helper_blk_mq_scheduler_alloc_elevator_tags(unsigned int nr_tags);
struct elv_change_ctx *rust_helper_blk_mq_scheduler_alloc_elv_change_ctx(void);
int rust_helper_blk_mq_scheduler_xa_insert(struct xarray *xa,
					   unsigned long index, void *entry);
void *rust_helper_blk_mq_scheduler_xa_find_present(struct xarray *xa,
						   unsigned long *index);
void rust_helper_blk_mq_scheduler_assert_update_nr_hwq_lock(
	struct blk_mq_tag_set *set);
void rust_helper_blk_mq_scheduler_warn_once(bool condition);

unsigned int rust_helper_blk_mq_scheduler_debugfs_lock(struct request_queue *q);
void rust_helper_blk_mq_scheduler_debugfs_unlock(struct request_queue *q,
						 unsigned int memflags);
void rust_helper_blk_mq_scheduler_debugfs_lock_nomemsave(
	struct request_queue *q);
void rust_helper_blk_mq_scheduler_debugfs_unlock_nomemrestore(
	struct request_queue *q);
void rust_helper_blk_mq_scheduler_debugfs_register_sched(
	struct request_queue *q);
void rust_helper_blk_mq_scheduler_debugfs_register_sched_hctx(
	struct request_queue *q, struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_scheduler_debugfs_unregister_sched(
	struct request_queue *q);
void rust_helper_blk_mq_scheduler_debugfs_unregister_sched_hctx(
	struct blk_mq_hw_ctx *hctx);

#ifdef CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST

#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_CTX 0
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_INSERT_CTX 1
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_ALLOC_TAGS 2
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_DATA 3
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_RES_BATCH 4
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_SCHED 5
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_INIT_HCTX 6
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_BUDGET 7
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_DISPATCH 8
#define RUST_BLK_MQ_SCHEDULER_STATE_TEST_MERGE 9

void rust_blk_mq_scheduler_state_test_reset(void);
void rust_blk_mq_scheduler_state_test_capture(bool enable);
unsigned int rust_blk_mq_scheduler_state_test_count(unsigned int stage);
unsigned int rust_blk_mq_scheduler_state_test_failure_count(void);
void rust_blk_mq_scheduler_state_test_fail_next(unsigned int stage);
unsigned int rust_blk_mq_scheduler_state_test_trace_count(void);
unsigned int rust_blk_mq_scheduler_state_test_trace_at(unsigned int index);

#endif /* CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE */

#endif /* _LINUX_BLK_MQ_SCHEDULER_STATE_RUST_H */
