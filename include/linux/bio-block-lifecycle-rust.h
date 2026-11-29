/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust BIO block lifecycle.
 */

#ifndef _LINUX_BIO_BLOCK_LIFECYCLE_RUST_H
#define _LINUX_BIO_BLOCK_LIFECYCLE_RUST_H

#include <linux/bio.h>
#include <linux/blk_types.h>
#include <linux/gfp_types.h>
#include <linux/types.h>

struct bio_alloc_cache;
struct bio_vec;
struct bio_set;
struct block_device;
struct completion;

#define RUST_BIO_INLINE_VECS			4
#define RUST_BIO_MAX_VECS			BIO_MAX_VECS
#define RUST_BIO_MAX_INLINE_VECS		BIO_MAX_INLINE_VECS
#define RUST_BIO_RESET_BYTES			BIO_RESET_BYTES

#define RUST_BIO_TEST_FAIL_SLAB		1
#define RUST_BIO_TEST_FAIL_BVECS	2
#define RUST_BIO_TEST_FAIL_MEMPOOL	3
#define RUST_BIO_TEST_FAIL_SUBMIT	4

#ifdef CONFIG_RUST_BIO_BLOCK_LIFECYCLE

void bio_free(struct bio *bio);
void bio_init(struct bio *bio, struct block_device *bdev,
	      struct bio_vec *table, unsigned short max_vecs, blk_opf_t opf);
void bio_uninit(struct bio *bio);
void bio_reset(struct bio *bio, struct block_device *bdev, blk_opf_t opf);
void bio_reuse(struct bio *bio, blk_opf_t opf);
void bio_chain(struct bio *bio, struct bio *parent);
struct bio *bio_chain_and_submit(struct bio *prev, struct bio *new);
struct bio *blk_next_bio(struct bio *bio, struct block_device *bdev,
			 unsigned int nr_pages, blk_opf_t opf, gfp_t gfp);
struct bio *bio_alloc_bioset(struct block_device *bdev,
			     unsigned short nr_vecs, blk_opf_t opf,
			     gfp_t gfp, struct bio_set *bs);
struct bio *bio_kmalloc(unsigned short nr_vecs, gfp_t gfp_mask);
void bio_put(struct bio *bio);
struct bio *bio_alloc_clone(struct block_device *bdev, struct bio *bio_src,
			    gfp_t gfp, struct bio_set *bs);
int bio_init_clone(struct block_device *bdev, struct bio *bio,
		   struct bio *bio_src, gfp_t gfp);
void bio_await(struct bio *bio, void *priv,
	       void (*submit)(struct bio *bio, void *priv));
int submit_bio_wait(struct bio *bio);
int bio_submit_or_kill(struct bio *bio, unsigned int flags);
void bio_endio(struct bio *bio);
struct bio *bio_split(struct bio *bio, int sectors, gfp_t gfp,
		      struct bio_set *bs);
void bio_trim(struct bio *bio, sector_t offset, sector_t size);
void submit_bio_noacct(struct bio *bio);
void submit_bio(struct bio *bio);
void bio_chain_endio(struct bio *bio);
void rust_bio_wait_endio(struct bio *bio);
void rust_bio_endio_cb(struct bio *bio, void *priv);

bool rust_helper_bio_bvec_pool_initialized(const struct bio_set *bs);
bool rust_helper_bio_cache_enabled(const struct bio_set *bs);
struct bio *rust_helper_bio_alloc_slab(struct bio_set *bs, gfp_t gfp);
void rust_helper_bio_free_slab_bio(struct bio_set *bs, struct bio *bio);
gfp_t rust_helper_bio_try_alloc_gfp(gfp_t gfp);
bool rust_helper_bio_has_direct_reclaim(gfp_t gfp);
unsigned short rust_helper_bio_bvec_nr(unsigned short nr_vecs);
void *rust_helper_bio_alloc_bvecs(unsigned short nr_vecs, gfp_t gfp);
void rust_helper_bio_free_bvecs_to_slab(unsigned short nr_vecs,
					void *bvecs);
void rust_helper_bio_free_bvecs_to_pool(struct bio_set *bs, void *bvecs);
void rust_helper_bio_free_to_pool(struct bio_set *bs, struct bio *bio);
void rust_helper_bio_punt_to_rescuer(struct bio_set *bs);
struct bio *rust_helper_bio_mempool_alloc(struct bio_set *bs, gfp_t gfp);
void *rust_helper_bio_mempool_alloc_bvecs(struct bio_set *bs, gfp_t gfp);
void *rust_helper_bio_kmalloc(unsigned short nr_vecs, gfp_t gfp);
struct bio_alloc_cache *
rust_helper_bio_alloc_cache_get(struct bio_set *bs, unsigned int *cpu);
void rust_helper_bio_alloc_cache_put(unsigned int cpu);
unsigned int rust_helper_bio_alloc_cache_nr(const struct bio_alloc_cache *cache);
unsigned int
rust_helper_bio_alloc_cache_nr_irq(const struct bio_alloc_cache *cache);
void rust_helper_bio_alloc_cache_splice_irq(struct bio_alloc_cache *cache);
struct bio *rust_helper_bio_alloc_cache_pop(struct bio_alloc_cache *cache);
bool rust_helper_bio_in_task(void);
bool rust_helper_bio_in_hardirq(void);
void rust_helper_bio_assert_irqs_disabled(void);
void rust_helper_bio_cache_push_task(struct bio_alloc_cache *cache,
				     struct bio *bio);
void rust_helper_bio_cache_push_irq(struct bio_alloc_cache *cache,
				    struct bio *bio);
void rust_helper_bio_kmemleak_alloc(struct bio *bio);
void rust_helper_bio_kmemleak_free(struct bio *bio);
struct bio_vec *rust_helper_bio_inline_vecs(struct bio *bio);
void rust_helper_bio_clear_reset(struct bio *bio);
void rust_helper_bio_clear_optional_fields(struct bio *bio);
void rust_helper_bio_bug(void);
struct bio *rust_helper_bio_err_ptr(int error);
unsigned int rust_helper_bio_op(const struct bio *bio);
unsigned int rust_helper_bio_sectors(const struct bio *bio);
unsigned int rust_helper_bio_size(const struct bio *bio);
void rust_helper_bio_set_size(struct bio *bio, unsigned int size);
unsigned int rust_helper_bio_bvec_len(const struct bio *bio,
				      unsigned short index);
void rust_helper_bio_set_bvec(struct bio *bio, struct bio_vec *table,
			      unsigned short vcnt);
struct bio_vec *rust_helper_bio_io_vec(const struct bio *bio);
bool rust_helper_bio_flag(const struct bio *bio, unsigned int flag);
void rust_helper_bio_set_flag(struct bio *bio, unsigned int flag);
void rust_helper_bio_clear_flag(struct bio *bio, unsigned int flag);

void rust_helper_bio_associate_blkg(struct bio *bio);
void rust_helper_bio_put_blkg(struct bio *bio);
bool rust_helper_bio_has_integrity(const struct bio *bio);
void rust_helper_bio_integrity_free(struct bio *bio);
void rust_helper_bio_crypt_free_ctx(struct bio *bio);
void rust_helper_bio_set_remaining(struct bio *bio, int value);
void rust_helper_bio_set_count(struct bio *bio, int value);
void rust_helper_bio_inc_remaining(struct bio *bio);
bool rust_helper_bio_remaining_dec_test(struct bio *bio);
int rust_helper_bio_remaining_read(const struct bio *bio);
bool rust_helper_bio_count_dec_test(struct bio *bio);
int rust_helper_bio_count_read(const struct bio *bio);

int rust_helper_bio_crypt_clone(struct bio *bio, struct bio *bio_src,
				gfp_t gfp);
int rust_helper_bio_integrity_clone(struct bio *bio, struct bio *bio_src,
				    gfp_t gfp);
void rust_helper_bio_clone_blkg_association(struct bio *bio,
					    struct bio *bio_src);

bool rust_helper_bio_integrity_endio(struct bio *bio);
void rust_helper_blk_zone_bio_endio(struct bio *bio);
void rust_helper_rq_qos_done_bio(struct bio *bio);
void rust_helper_bio_trace_complete(struct bio *bio);
bool rust_helper_bio_in_atomic(void);
void rust_helper_bio_defer_completion(struct bio *bio);

void rust_helper_bio_wait_io(struct completion *done);
void rust_helper_bio_completion_init(struct completion *done);
void rust_helper_bio_completion_complete(struct completion *done);
int rust_helper_bio_status_to_errno(blk_status_t status);
bool rust_helper_bio_fatal_signal_pending(void);

void rust_helper_bio_advance(struct bio *bio, unsigned int bytes);
void rust_helper_bio_integrity_trim(struct bio *bio);

void rust_helper_bio_might_sleep(void);
bool rust_helper_bio_bdev_nowait(const struct bio *bio);
bool rust_helper_bio_has_crypt_ctx(const struct bio *bio);
bool rust_helper_bio_crypto_supported(const struct bio *bio);
bool rust_helper_bio_should_fail(const struct bio *bio);
void rust_helper_bio_check_ro(struct bio *bio);
bool rust_helper_bio_check_eod(struct bio *bio);
bool rust_helper_bio_bdev_is_partition(const struct bio *bio);
int rust_helper_bio_partition_remap(struct bio *bio);
bool rust_helper_bio_op_is_flush(const struct bio *bio);
bool rust_helper_bio_bdev_write_cache(const struct bio *bio);
blk_status_t rust_helper_bio_validate_atomic_write(const struct bio *bio);
bool rust_helper_bio_bdev_has_discard(const struct bio *bio);
bool rust_helper_bio_bdev_has_secure_erase(const struct bio *bio);
blk_status_t rust_helper_bio_check_zone_append(const struct bio *bio);
bool rust_helper_bio_bdev_has_write_zeroes(const struct bio *bio);
bool rust_helper_bio_bdev_zone_is_seq(const struct bio *bio);
bool rust_helper_bio_bdev_is_zoned(const struct bio *bio);
bool rust_helper_bio_throttled(struct bio *bio);
void rust_helper_bio_submit_noacct_nocheck(struct bio *bio);
void rust_helper_bio_account_read(unsigned int bytes);
void rust_helper_bio_vm_count_read(unsigned int sectors);
void rust_helper_bio_vm_count_write(unsigned int sectors);
bool rust_helper_bio_ioprio_unset(const struct bio *bio);
unsigned short rust_helper_bio_current_ioprio(void);
void rust_helper_bio_set_ioprio(struct bio *bio, unsigned short ioprio);
void rust_helper_bio_blkcg_set_ioprio(struct bio *bio);

#ifdef CONFIG_BIO_BLOCK_LIFECYCLE_KUNIT_TEST

bool rust_helper_bio_test_failure(unsigned int stage);
void rust_bio_test_fail_next(unsigned int stage);
void rust_bio_test_reset(void);
unsigned int rust_bio_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_BIO_BLOCK_LIFECYCLE */

#endif /* _LINUX_BIO_BLOCK_LIFECYCLE_RUST_H */
