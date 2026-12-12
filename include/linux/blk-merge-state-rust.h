/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust request merge state.
 */

#ifndef _LINUX_BLK_MERGE_STATE_RUST_H
#define _LINUX_BLK_MERGE_STATE_RUST_H

#include <linux/bio.h>
#include <linux/blk-mq.h>
#include <linux/blk_types.h>
#include <linux/blkdev.h>
#include <linux/types.h>

struct blk_plug;
struct list_head;

#ifdef CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE

#define RUST_BIO_MERGE_OK 0
#define RUST_BIO_MERGE_NONE 1
#define RUST_BIO_MERGE_FAILED 2
#define RUST_ELEVATOR_NO_MERGE 0
#define RUST_ELEVATOR_FRONT_MERGE 1
#define RUST_ELEVATOR_BACK_MERGE 2
#define RUST_ELEVATOR_DISCARD_MERGE 3

bool rust_helper_blk_rq_mergeable(const struct request *rq);
bool rust_helper_blk_bio_mergeable(const struct bio *bio);
unsigned int rust_helper_blk_bio_op(const struct bio *bio);
unsigned int rust_helper_blk_request_op(const struct request *rq);
sector_t rust_helper_blk_request_pos(const struct request *rq);
unsigned int rust_helper_blk_request_sectors(const struct request *rq);
unsigned int rust_helper_blk_bio_sectors(const struct bio *bio);
bool rust_helper_blk_cgroup_mergeable(struct request *rq, struct bio *bio);
bool rust_helper_blk_integrity_merge_bio(struct request_queue *q,
					 struct request *rq, struct bio *bio);
bool rust_helper_bio_crypt_rq_ctx_compatible(struct request *rq,
					     struct bio *bio);
bool rust_helper_blk_atomic_write_mergeable_rq_bio(struct request *rq,
						   struct bio *bio);
bool rust_helper_blk_discard_mergable(struct request *rq);
bool rust_helper_blk_queue_nomerges(const struct request_queue *q);
bool rust_helper_blk_queue_noxmerges(const struct request_queue *q);
struct blk_plug *rust_helper_blk_current_plug(void);

unsigned int rust_helper_blk_attempt_bio_merge(struct request_queue *q,
					       struct request *rq,
					       struct bio *bio,
					       unsigned int nr_segs,
					       bool sched_allow_merge);
struct request *rust_helper_blk_queuelist_entry(struct list_head *node);

bool rust_helper_elv_iosched_allow_bio_merge(struct request *rq,
					     struct bio *bio);
struct request *rust_helper_elv_rqhash_find(struct request_queue *q,
					    sector_t sector);
unsigned int rust_helper_elv_request_merge(struct request_queue *q,
					   struct request **rq,
					   struct bio *bio);
bool rust_helper_blk_mq_sched_allow_merge(struct request_queue *q,
					  struct request *rq, struct bio *bio);
unsigned int rust_helper_bio_attempt_back_merge(struct request *rq,
						struct bio *bio,
						unsigned int nr_segs);
unsigned int rust_helper_bio_attempt_front_merge(struct request *rq,
						 struct bio *bio,
						 unsigned int nr_segs);
unsigned int rust_helper_bio_attempt_discard_merge(struct request_queue *q,
						   struct request *rq,
						   struct bio *bio);
struct request *rust_helper_attempt_back_merge(struct request_queue *q,
					       struct request *rq);
struct request *rust_helper_attempt_front_merge(struct request_queue *q,
						struct request *rq);
void rust_helper_elv_merged_request(struct request_queue *q, struct request *rq,
				    unsigned int type);

#ifdef CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST

void rust_request_merge_test_reset(void);
u32 rust_request_merge_test_count(u32 stage);
u32 rust_request_merge_test_failure_count(void);
void rust_request_merge_test_fail_next(u32 stage);
int rust_request_merge_test_simulate_failure(u32 stage);

#define RUST_REQUEST_MERGE_TEST_ELIGIBILITY 0
#define RUST_REQUEST_MERGE_TEST_TYPE 1
#define RUST_REQUEST_MERGE_TEST_ELEVATOR_ELIGIBILITY 2
#define RUST_REQUEST_MERGE_TEST_ELEVATOR_SELECT 3
#define RUST_REQUEST_MERGE_TEST_PLUG 4
#define RUST_REQUEST_MERGE_TEST_LIST 5
#define RUST_REQUEST_MERGE_TEST_SCHED 6
#define RUST_REQUEST_MERGE_TEST_STAGE_COUNT 7

#endif /* CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE */

#endif /* _LINUX_BLK_MERGE_STATE_RUST_H */
