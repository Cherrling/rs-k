/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust block-mq tag state.
 */

#ifndef _LINUX_BLK_MQ_TAG_STATE_RUST_H
#define _LINUX_BLK_MQ_TAG_STATE_RUST_H

#include <linux/blk-mq.h>
#include <linux/sbitmap.h>
#include <linux/types.h>

struct blk_mq_alloc_data;

#ifdef CONFIG_RUST_BLOCK_MQ_TAG_STATE

#define RUST_BLK_MQ_NO_TAG (~0U)

bool rust_helper_blk_mq_tag_is_reserved(struct blk_mq_tags *tags,
					unsigned int tag);
struct blk_mq_tags *
rust_helper_blk_mq_tags_from_data(struct blk_mq_alloc_data *data);
bool rust_helper_blk_mq_tag_sched(struct blk_mq_alloc_data *data);
bool rust_helper_blk_mq_hctx_may_queue(struct blk_mq_hw_ctx *hctx,
				       struct sbitmap_queue *bt);
bool rust_helper_blk_mq_tag_mark_active(struct blk_mq_hw_ctx *hctx);
bool rust_helper_blk_mq_tag_clear_active(struct blk_mq_hw_ctx *hctx);
unsigned int rust_helper_blk_mq_tag_add_user(struct blk_mq_tags *tags);
unsigned int rust_helper_blk_mq_tag_del_user(struct blk_mq_tags *tags);
bool rust_helper_blk_mq_tag_inactive(struct blk_mq_hw_ctx *hctx);
int rust_helper_blk_mq_tag_try_get(struct sbitmap_queue *bt,
				   unsigned int shallow_depth);
unsigned long rust_helper_blk_mq_tag_try_get_batch(struct sbitmap_queue *bt,
						   int nr_tags,
						   unsigned int *offset);
void rust_helper_blk_mq_tag_sbq_wait_init(struct sbq_wait *wait);
struct sbq_wait_state *
rust_helper_blk_mq_tag_bt_wait_ptr(struct sbitmap_queue *bt,
				   struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_tag_prepare_wait(struct sbitmap_queue *bt,
					 struct sbq_wait_state *ws,
					 struct sbq_wait *wait);
void rust_helper_blk_mq_tag_run_hw_queue(struct blk_mq_hw_ctx *hctx);
struct blk_mq_ctx *rust_helper_blk_mq_tag_get_ctx(struct request_queue *q);
struct blk_mq_hw_ctx *rust_helper_blk_mq_tag_map_queue(unsigned int cmd_flags,
						       struct blk_mq_ctx *ctx);
void rust_helper_blk_mq_tag_inc_active_requests(struct blk_mq_hw_ctx *hctx);
void rust_helper_blk_mq_tag_trace_wait(struct request_queue *q,
				       struct blk_mq_hw_ctx *hctx,
				       bool sched_tags, unsigned int flags);
bool rust_helper_blk_mq_tag_invalid_tag(bool condition);
void rust_helper_blk_mq_tag_warn_once(void);

#ifdef CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST

#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_BUSY 0
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_IDLE 1
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_GET_BATCH 2
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_GET_TAG 3
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_PUT_TAG 4
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_PUT_TAGS 5
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_RESIZE 6
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_DRIVER_TAG 7
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_UNIQUE 8
#define RUST_BLK_MQ_TAG_STATE_TEST_FAIL_WAKE_UP 9

void rust_blk_mq_tag_state_test_reset(void);
unsigned int rust_blk_mq_tag_state_test_count(unsigned int stage);
unsigned int rust_blk_mq_tag_state_test_failure_count(void);
void rust_blk_mq_tag_state_test_fail_next(unsigned int stage);
void rust_blk_mq_tag_state_test_wait_mode(bool enable);
unsigned int rust_blk_mq_tag_state_test_wait_count(void);

#endif /* CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BLOCK_MQ_TAG_STATE */

#endif /* _LINUX_BLK_MQ_TAG_STATE_RUST_H */
