/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust BIO split state.
 */

#ifndef _LINUX_BIO_SPLIT_STATE_RUST_H
#define _LINUX_BIO_SPLIT_STATE_RUST_H

#include <linux/bio.h>
#include <linux/blk_types.h>
#include <linux/blkdev.h>

struct bio_crypt_ctx;
struct bio_set;
struct queue_limits;

struct rust_bio_split_cursor {
	struct bvec_iter iter;
	struct bio_vec bv;
};

#ifdef CONFIG_RUST_BIO_SPLIT_STATE

struct bio *bio_submit_split_bioset(struct bio *bio, unsigned int split_sectors,
				    struct bio_set *bs);
int bio_split_io_at(struct bio *bio, const struct queue_limits *lim,
		    unsigned int *segs, unsigned int max_bytes,
		    unsigned int len_align_mask);
struct bio *bio_split_discard(struct bio *bio, const struct queue_limits *lim,
			      unsigned int *nsegs);
struct bio *bio_split_rw(struct bio *bio, const struct queue_limits *lim,
			 unsigned int *nr_segs);
struct bio *bio_split_zone_append(struct bio *bio,
				  const struct queue_limits *lim,
				  unsigned int *nr_segs);
struct bio *bio_split_write_zeroes(struct bio *bio,
				   const struct queue_limits *lim,
				   unsigned int *nsegs);
struct bio *__bio_split_to_limits(struct bio *bio,
				  const struct queue_limits *lim,
				  unsigned int *nr_segs);
struct bio *bio_split_to_limits(struct bio *bio);

void rust_helper_bio_split_cursor_init(const struct bio *bio,
				       struct rust_bio_split_cursor *cursor);
bool rust_helper_bio_split_cursor_next(const struct bio *bio,
				       struct rust_bio_split_cursor *cursor);
unsigned int rust_helper_bio_split_crypto_mask(struct bio *bio);
bool rust_helper_bio_split_gap_to_prev(const struct queue_limits *lim,
				       struct bio_vec *prev,
				       unsigned int next_offset);
phys_addr_t rust_helper_bio_split_bvec_phys(const struct bio_vec *bv);
unsigned int
rust_helper_bio_split_max_segment_size(const struct queue_limits *lim,
				       phys_addr_t paddr, unsigned int len);
bool rust_helper_bio_split_op_is_write(const struct bio *bio);
void rust_helper_bio_split_trace(struct bio *split, struct bio *bio);
bool rust_helper_bio_split_zone_plugging(struct bio *bio);
bool rust_helper_bio_split_should_fail(struct bio *bio);
bool rust_helper_bio_split_throttle(struct bio *bio);
void rust_helper_bio_split_submit_noacct(struct bio *bio);
const struct queue_limits *
rust_helper_bio_split_bdev_limits(const struct bio *bio);
struct bio_set *rust_helper_bio_split_standard_bioset(struct bio *bio);
bool rust_helper_bio_split_may_need(const struct bio *bio,
				    const struct queue_limits *lim);
bool rust_helper_bio_split_is_error(const struct bio *split);
blk_status_t rust_helper_bio_split_error_status(const struct bio *split);
blk_status_t rust_helper_bio_split_errno_status(int error);
gfp_t rust_helper_bio_split_gfp_noio(void);
void rust_helper_bio_split_set_nomerge(struct bio *bio);
void rust_helper_bio_split_clear_polled(struct bio *bio);

#ifdef CONFIG_BIO_SPLIT_STATE_KUNIT_TEST

void rust_bio_split_test_reset(void);
u32 rust_bio_split_test_count(u32 stage);
u32 rust_bio_split_test_failure_count(void);
void rust_bio_split_test_fail_next(u32 stage);
int rust_bio_split_test_simulate_failure(u32 stage);

#define RUST_BIO_SPLIT_TEST_IO_ENTRY 0
#define RUST_BIO_SPLIT_TEST_CRYPTO_MASK 1
#define RUST_BIO_SPLIT_TEST_IO_ITER 2
#define RUST_BIO_SPLIT_TEST_IO_ALIGN 3
#define RUST_BIO_SPLIT_TEST_IO_GAP 4
#define RUST_BIO_SPLIT_TEST_IO_FIT 5
#define RUST_BIO_SPLIT_TEST_IO_SEGMENTS 6
#define RUST_BIO_SPLIT_TEST_IO_ATOMIC 7
#define RUST_BIO_SPLIT_TEST_IO_NOWAIT 8
#define RUST_BIO_SPLIT_TEST_IO_ALIGN_DOWN 9
#define RUST_BIO_SPLIT_TEST_IO_PUBLISH 10
#define RUST_BIO_SPLIT_TEST_SUBMIT_ENTRY 11
#define RUST_BIO_SPLIT_TEST_SUBMIT_ERROR 12
#define RUST_BIO_SPLIT_TEST_SUBMIT_CHAIN 13
#define RUST_BIO_SPLIT_TEST_SUBMIT_TRACE 14
#define RUST_BIO_SPLIT_TEST_SUBMIT_FAIL 15
#define RUST_BIO_SPLIT_TEST_SUBMIT_THROTTLE 16
#define RUST_BIO_SPLIT_TEST_SUBMIT_DISPATCH 17
#define RUST_BIO_SPLIT_TEST_DISPATCH_IO 18
#define RUST_BIO_SPLIT_TEST_DISPATCH_ZONE 19
#define RUST_BIO_SPLIT_TEST_DISPATCH_DISCARD 20
#define RUST_BIO_SPLIT_TEST_DISPATCH_ZEROES 21
#define RUST_BIO_SPLIT_TEST_DISPATCH_OTHER 22
#define RUST_BIO_SPLIT_TEST_STAGE_COUNT 23

#endif /* CONFIG_BIO_SPLIT_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BIO_SPLIT_STATE */

#endif /* _LINUX_BIO_SPLIT_STATE_RUST_H */
