/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native Rust BIO vector state.
 */

#ifndef _LINUX_BIO_VECTOR_STATE_RUST_H
#define _LINUX_BIO_VECTOR_STATE_RUST_H

#include <linux/bio.h>
#include <linux/blk_types.h>
#include <linux/types.h>
#include <linux/uio.h>

struct folio;

void __bio_add_page(struct bio *bio, struct page *page, unsigned int len,
		    unsigned int off);
void bio_add_virt_nofail(struct bio *bio, void *vaddr, unsigned int len);
int bio_add_page(struct bio *bio, struct page *page, unsigned int len,
		 unsigned int offset);
void bio_add_folio_nofail(struct bio *bio, struct folio *folio, size_t len,
			  size_t off);
bool bio_add_folio(struct bio *bio, struct folio *folio, size_t len,
		   size_t off);
unsigned int bio_add_vmalloc_chunk(struct bio *bio, void *vaddr,
				   unsigned int len);
bool bio_add_vmalloc(struct bio *bio, void *vaddr, unsigned int len);
void __bio_release_pages(struct bio *bio, bool mark_dirty);
bool bio_iov_iter_set(struct bio *bio, const struct iov_iter *iter);
int bio_iov_iter_get_pages(struct bio *bio, struct iov_iter *iter,
			   unsigned int mem_align_mask,
			   unsigned int len_align_mask);
void bio_copy_data(struct bio *dst, struct bio *src);
void bio_free_pages(struct bio *bio);
void bio_set_pages_dirty(struct bio *bio);
void bio_check_pages_dirty(struct bio *bio);
void __bio_advance(struct bio *bio, unsigned int bytes);

#ifdef CONFIG_RUST_BIO_VECTOR_STATE

#define RUST_BIO_VECTOR_MAX_SIZE BIO_MAX_SIZE

bool rust_helper_bio_vector_is_cloned(const struct bio *bio);
bool rust_helper_bio_vector_is_full(const struct bio *bio, unsigned int len);
void rust_helper_bio_vector_set_page(struct bio_vec *bv, struct page *page,
				     unsigned int len, unsigned int offset);
struct bio_vec *rust_helper_bio_vector_bvec(struct bio *bio,
					    unsigned int index);
bool rust_helper_bio_vector_pages_compatible(struct page *first,
					     struct page *second);
bool rust_helper_bio_vector_same_pgmap(struct page *first, struct page *second);
bool rust_helper_bio_vector_try_merge_page(struct bio_vec *bv,
					   struct page *page, unsigned int len,
					   unsigned int offset);
bool rust_helper_bio_vector_page_is_p2pdma(struct page *page);
void rust_helper_bio_vector_set_nomerge(struct bio *bio);
struct page *rust_helper_bio_vector_folio_page(struct folio *folio,
					       size_t offset);
struct page *rust_helper_bio_vector_virt_page(void *vaddr);
struct page *rust_helper_bio_vector_vmalloc_page(void *vaddr);
void rust_helper_bio_vector_flush_vmap(void *vaddr, unsigned int len);
bool rust_helper_bio_vector_op_is_write(struct bio *bio);
struct folio *rust_helper_bio_vector_bvec_folio(struct bio_vec *bv);
void rust_helper_bio_vector_folio_mark_dirty_lock(struct folio *folio);
bool rust_helper_bio_vector_folio_test_dirty(struct folio *folio);
void rust_helper_bio_vector_unpin_user_folio(struct folio *folio,
					     size_t nr_pages);
void rust_helper_bio_vector_free_page(struct page *page);
void rust_helper_bio_vector_defer_dirty(struct bio *bio);

bool rust_helper_bio_vector_iov_iter_is_bvec(const struct iov_iter *iter);
const struct bio_vec *
rust_helper_bio_vector_iov_iter_bvec(const struct iov_iter *iter);
size_t rust_helper_bio_vector_iov_iter_count(const struct iov_iter *iter);
void rust_helper_bio_vector_iov_iter_advance(struct iov_iter *iter,
					     size_t bytes);
void rust_helper_bio_vector_iov_iter_revert(struct iov_iter *iter,
					    size_t bytes);
bool rust_helper_bio_vector_iov_extract_will_pin(const struct iov_iter *iter);
bool rust_helper_bio_vector_queue_p2pdma(struct bio *bio);
iov_iter_extraction_t rust_helper_bio_vector_p2pdma_flag(void);
ssize_t rust_helper_bio_vector_extract(struct iov_iter *iter,
				       struct bio_vec *bvecs, size_t max_size,
				       unsigned short *nr_vecs,
				       unsigned short max_vecs,
				       unsigned int mem_align_mask,
				       iov_iter_extraction_t flags);
bool rust_helper_bio_vector_bvec_aligned(const struct bio *bio,
					 unsigned int mem_align_mask);
void rust_helper_bio_vector_release_pages(struct bio *bio, bool mark_dirty);
void rust_helper_bio_vector_clear_pinned(struct bio *bio);
void rust_helper_bio_vector_unpin_user_page(struct page *page);
bool rust_helper_bio_vector_first_bvec_is_p2pdma(struct bio *bio);

unsigned int rust_helper_bio_vector_copy_step(struct bio *dst, struct bio *src,
					      struct bvec_iter *dst_iter,
					      struct bvec_iter *src_iter);

bool rust_helper_bio_vector_has_integrity(struct bio *bio);
void rust_helper_bio_vector_advance_integrity(struct bio *bio,
					      unsigned int bytes);
void rust_helper_bio_vector_advance_crypt(struct bio *bio, unsigned int bytes);
void rust_helper_bio_vector_advance_iter(struct bio *bio, unsigned int bytes);

#ifdef CONFIG_BIO_VECTOR_STATE_KUNIT_TEST

void rust_bio_vector_test_reset(void);
u32 rust_bio_vector_test_count(u32 stage);
u32 rust_bio_vector_test_failure_count(void);
void rust_bio_vector_test_fail_next(u32 stage);
int rust_bio_vector_test_simulate_failure(u32 stage);

#define RUST_BIO_VECTOR_TEST_ADD_ENTRY 0
#define RUST_BIO_VECTOR_TEST_ADD_VALIDATE 1
#define RUST_BIO_VECTOR_TEST_ADD_MERGE 2
#define RUST_BIO_VECTOR_TEST_ADD_APPEND 3
#define RUST_BIO_VECTOR_TEST_VIRT 4
#define RUST_BIO_VECTOR_TEST_FOLIO 5
#define RUST_BIO_VECTOR_TEST_VMALLOC 6
#define RUST_BIO_VECTOR_TEST_RELEASE 7
#define RUST_BIO_VECTOR_TEST_IOV_SET 8
#define RUST_BIO_VECTOR_TEST_IOV_GET_ENTRY 9
#define RUST_BIO_VECTOR_TEST_IOV_BVEC 10
#define RUST_BIO_VECTOR_TEST_IOV_EXTRACT 11
#define RUST_BIO_VECTOR_TEST_IOV_ALIGN 12
#define RUST_BIO_VECTOR_TEST_COPY 13
#define RUST_BIO_VECTOR_TEST_FREE_PAGES 14
#define RUST_BIO_VECTOR_TEST_DIRTY 15
#define RUST_BIO_VECTOR_TEST_CHECK_DIRTY 16
#define RUST_BIO_VECTOR_TEST_ADVANCE 17
#define RUST_BIO_VECTOR_TEST_STAGE_COUNT 18

#endif /* CONFIG_BIO_VECTOR_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BIO_VECTOR_STATE */

#endif /* _LINUX_BIO_VECTOR_STATE_RUST_H */
