/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust BIO integrity state.
 */

#ifndef _LINUX_BIO_INTEGRITY_STATE_RUST_H
#define _LINUX_BIO_INTEGRITY_STATE_RUST_H

#include <linux/bio-integrity.h>
#include <linux/blk-integrity.h>
#include <linux/blkdev.h>
#include <linux/uio.h>

struct bio_vec;
struct work_struct;

void bio_integrity_generate(struct bio *bio);
blk_status_t bio_integrity_verify(struct bio *bio,
				  struct bvec_iter *saved_iter);
void bio_integrity_free(struct bio *bio);
bool __bio_integrity_endio(struct bio *bio);
void blk_flush_integrity(void);

#ifdef CONFIG_RUST_BIO_INTEGRITY_STATE

#define RUST_BIO_INTEGRITY_BIO_MAX_VECS BIO_MAX_VECS
#define RUST_BIO_INTEGRITY_MAX_SIZE BLK_INTEGRITY_MAX_SIZE

const struct blk_integrity *
rust_helper_bio_integrity_profile(const struct bio *bio);
bool rust_helper_bio_integrity_has_crypt(const struct bio *bio);
unsigned int rust_helper_bio_integrity_op(const struct bio *bio);
unsigned int rust_helper_bio_integrity_sectors(const struct bio *bio);
struct bio_integrity_payload *
rust_helper_bio_integrity_payload(const struct bio *bio);
unsigned int rust_helper_bio_integrity_intervals(const struct blk_integrity *bi,
						 unsigned int sectors);
unsigned int rust_helper_bio_integrity_bytes(const struct blk_integrity *bi,
					     unsigned int sectors);
unsigned int rust_helper_bio_integrity_max_hw_sectors(const struct bio *bio);
unsigned short rust_helper_bio_integrity_max_segments(const struct bio *bio);
gfp_t rust_helper_bio_integrity_gfp_noio(void);
gfp_t rust_helper_bio_integrity_gfp_nofs(void);

void *rust_helper_bio_integrity_buffer_alloc(unsigned int len, gfp_t gfp,
					     bool zero, struct page **page,
					     unsigned int *offset);
void rust_helper_bio_integrity_buffer_free(struct page *page, void *buf,
					   bool pooled);
struct bio_integrity_payload *
rust_helper_bio_integrity_payload_alloc(gfp_t gfp, unsigned int nr_vecs,
					struct bio_vec **bvecs);
void rust_helper_bio_integrity_payload_free(struct bio_integrity_payload *bip);

void rust_helper_bio_integrity_bvec_set_page(struct bio_vec *bv,
					     struct page *page,
					     unsigned int len,
					     unsigned int offset);
void *rust_helper_bio_integrity_bvec_virt(const struct bio_vec *bv);
bool rust_helper_bio_integrity_pages_compatible(struct page *first,
						struct page *second);
bool rust_helper_bio_integrity_same_pgmap(struct page *first,
					  struct page *second);
bool rust_helper_bio_integrity_merge_page(struct bio *bio, struct bio_vec *bv,
					  struct page *page, unsigned int len,
					  unsigned int offset);
bool rust_helper_bio_integrity_gap_to_prev(const struct bio *bio,
					   struct bio_vec *prev,
					   unsigned int offset);
void rust_helper_bio_integrity_bvec_advance(struct bio_integrity_payload *bip,
					    unsigned int bytes);
size_t rust_helper_bio_integrity_iov_count(const struct iov_iter *iter);
void rust_helper_bio_integrity_iov_set_count(struct iov_iter *iter,
					     size_t count);
void rust_helper_bio_integrity_meta_iter_copy(const struct uio_meta *meta,
					      struct iov_iter *iter);

int rust_helper_bio_integrity_extract_iov(struct bio *bio,
					  struct iov_iter *iter,
					  struct bio_vec **bvecs,
					  unsigned int *nr_bvecs, bool *copy,
					  bool *is_p2p);
void rust_helper_bio_integrity_unpin_bvec(struct bio_vec *bvecs,
					  unsigned int nr_vecs);
void *rust_helper_bio_integrity_kmalloc(unsigned int len);
void rust_helper_bio_integrity_kfree(void *ptr);
struct page *rust_helper_bio_integrity_virt_page(void *ptr);
bool rust_helper_bio_integrity_copy_from_iov(struct bio_vec *bvecs,
					     unsigned int nr_vecs,
					     unsigned int len, void *buf);
void rust_helper_bio_integrity_uncopy_user(struct bio_integrity_payload *bip);
void rust_helper_bio_integrity_set_nomerge(struct bio *bio);
void *rust_helper_bio_integrity_err_ptr(int error);
bool rust_helper_bio_integrity_is_error(const void *ptr);
int rust_helper_bio_integrity_ptr_err(const void *ptr);

void *rust_helper_bio_integrity_auto_alloc(struct bio_integrity_payload **bip,
					   struct bio_vec **bvecs);
void rust_helper_bio_integrity_auto_set_bio(void *state, struct bio *bio);
void rust_helper_bio_integrity_auto_save_iter(void *state,
					      const struct bvec_iter *iter);
void rust_helper_bio_integrity_auto_queue(struct bio_integrity_payload *bip);
void rust_helper_bio_integrity_auto_finish(struct bio_integrity_payload *bip);
void rust_helper_bio_integrity_flush(void);

void *rust_helper_fs_bio_integrity_alloc(struct bio_integrity_payload **bip,
					 struct bio_vec **bvecs);
void rust_helper_fs_bio_integrity_free(struct bio_integrity_payload *bip);

#ifdef CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST

void rust_bio_integrity_test_reset(void);
u32 rust_bio_integrity_test_count(u32 stage);
u32 rust_bio_integrity_test_failure_count(void);
void rust_bio_integrity_test_fail_next(u32 stage);
int rust_bio_integrity_test_simulate_failure(u32 stage);

#define RUST_BIO_INTEGRITY_TEST_ACTION 0
#define RUST_BIO_INTEGRITY_TEST_ALLOC 1
#define RUST_BIO_INTEGRITY_TEST_BUFFER 2
#define RUST_BIO_INTEGRITY_TEST_DEFAULT 3
#define RUST_BIO_INTEGRITY_TEST_FREE 4
#define RUST_BIO_INTEGRITY_TEST_INIT 5
#define RUST_BIO_INTEGRITY_TEST_ADD 6
#define RUST_BIO_INTEGRITY_TEST_MAP_USER 7
#define RUST_BIO_INTEGRITY_TEST_MAP_ITER 8
#define RUST_BIO_INTEGRITY_TEST_UNMAP 9
#define RUST_BIO_INTEGRITY_TEST_ADVANCE 10
#define RUST_BIO_INTEGRITY_TEST_TRIM 11
#define RUST_BIO_INTEGRITY_TEST_CLONE 12
#define RUST_BIO_INTEGRITY_TEST_AUTO 13
#define RUST_BIO_INTEGRITY_TEST_ENDIO 14
#define RUST_BIO_INTEGRITY_TEST_FLUSH 15
#define RUST_BIO_INTEGRITY_TEST_FS_ALLOC 16
#define RUST_BIO_INTEGRITY_TEST_FS_FREE 17
#define RUST_BIO_INTEGRITY_TEST_FS_GENERATE 18
#define RUST_BIO_INTEGRITY_TEST_FS_VERIFY 19
#define RUST_BIO_INTEGRITY_TEST_STAGE_COUNT 20

#endif /* CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BIO_INTEGRITY_STATE */

#endif /* _LINUX_BIO_INTEGRITY_STATE_RUST_H */
