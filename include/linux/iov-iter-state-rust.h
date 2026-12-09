/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IOV_ITER_STATE_RUST_H
#define _LINUX_IOV_ITER_STATE_RUST_H

#include <linux/types.h>
#include <linux/uio.h>

#ifdef CONFIG_RUST_IOV_ITER_STATE

void rust_helper_iov_iter_init(struct iov_iter *i, unsigned int direction,
			       const struct iovec *iov, unsigned long nr_segs,
			       size_t count);
void rust_helper_iov_iter_init_kvec(struct iov_iter *i, unsigned int direction,
				    const struct kvec *kvec,
				    unsigned long nr_segs, size_t count);
void rust_helper_iov_iter_init_bvec(struct iov_iter *i, unsigned int direction,
				    const struct bio_vec *bvec,
				    unsigned long nr_segs, size_t count);
void rust_helper_iov_iter_init_folioq(struct iov_iter *i,
				      unsigned int direction,
				      const struct folio_queue *folioq,
				      unsigned int first_slot,
				      unsigned int offset, size_t count);
void rust_helper_iov_iter_init_xarray(struct iov_iter *i,
				      unsigned int direction,
				      struct xarray *xarray, loff_t start,
				      size_t count);
void rust_helper_iov_iter_init_discard(struct iov_iter *i,
				       unsigned int direction, size_t count);
void rust_helper_iov_iter_init_ubuf(struct iov_iter *i, unsigned int direction,
				    void __user *buf, size_t count);

bool rust_helper_iov_iter_access_ok(const void __user *buf, size_t len);
size_t rust_helper_iov_iter_max_rw_count(void);

size_t rust_helper_iov_iter_vec_len(const struct iov_iter *i,
				    unsigned long index);
void rust_helper_iov_iter_vec_select(struct iov_iter *i, unsigned long index,
				     size_t offset);
size_t rust_helper_iov_iter_vec_prev_len(const struct iov_iter *i);
void rust_helper_iov_iter_vec_select_prev(struct iov_iter *i, size_t offset);

void rust_helper_iov_iter_folioq_advance_start(struct iov_iter *i);
size_t rust_helper_iov_iter_folioq_size(const struct iov_iter *i);
void rust_helper_iov_iter_folioq_advance_slot(struct iov_iter *i);
size_t rust_helper_iov_iter_folioq_revert_slot(struct iov_iter *i);

bool rust_helper_iov_iter_revert_limit_ok(size_t unroll);
void rust_helper_iov_iter_revert_bug(void);
bool rust_helper_iov_iter_restore_type_ok(const struct iov_iter *i);
void rust_helper_iov_iter_restore_apply(struct iov_iter *i,
					const struct iov_iter_state *state);

#endif /* CONFIG_RUST_IOV_ITER_STATE */

#ifdef CONFIG_IOV_ITER_STATE_KUNIT_TEST

void rust_iov_iter_state_test_reset(void);
u32 rust_iov_iter_state_test_count(u32 stage);
u32 rust_iov_iter_state_test_failure_count(void);
void rust_iov_iter_state_test_fail_next(u32 stage);
int rust_iov_iter_state_test_simulate_failure(u32 stage);

#define RUST_IOV_ITER_TEST_INIT_ENTRY 0
#define RUST_IOV_ITER_TEST_INIT_USER 1
#define RUST_IOV_ITER_TEST_INIT_KVEC 2
#define RUST_IOV_ITER_TEST_INIT_BVEC 3
#define RUST_IOV_ITER_TEST_INIT_FOLIOQ 4
#define RUST_IOV_ITER_TEST_INIT_XARRAY 5
#define RUST_IOV_ITER_TEST_INIT_DISCARD 6
#define RUST_IOV_ITER_TEST_INIT_UBUF 7
#define RUST_IOV_ITER_TEST_IMPORT_ENTRY 8
#define RUST_IOV_ITER_TEST_IMPORT_CLAMP 9
#define RUST_IOV_ITER_TEST_IMPORT_ACCESS 10
#define RUST_IOV_ITER_TEST_IMPORT_INIT 11
#define RUST_IOV_ITER_TEST_ADVANCE_ENTRY 12
#define RUST_IOV_ITER_TEST_ADVANCE_CLAMP 13
#define RUST_IOV_ITER_TEST_ADVANCE_UBUF 14
#define RUST_IOV_ITER_TEST_ADVANCE_XARRAY 15
#define RUST_IOV_ITER_TEST_ADVANCE_VEC 16
#define RUST_IOV_ITER_TEST_ADVANCE_BVEC 17
#define RUST_IOV_ITER_TEST_ADVANCE_FOLIOQ 18
#define RUST_IOV_ITER_TEST_ADVANCE_DISCARD 19
#define RUST_IOV_ITER_TEST_REVERT_ENTRY 20
#define RUST_IOV_ITER_TEST_REVERT_ZERO 21
#define RUST_IOV_ITER_TEST_REVERT_LIMIT 22
#define RUST_IOV_ITER_TEST_REVERT_COUNT 23
#define RUST_IOV_ITER_TEST_REVERT_DISCARD 24
#define RUST_IOV_ITER_TEST_REVERT_OFFSET 25
#define RUST_IOV_ITER_TEST_REVERT_RANGE 26
#define RUST_IOV_ITER_TEST_REVERT_VEC 27
#define RUST_IOV_ITER_TEST_REVERT_FOLIOQ 28
#define RUST_IOV_ITER_TEST_SINGLE_ENTRY 29
#define RUST_IOV_ITER_TEST_SINGLE_VEC 30
#define RUST_IOV_ITER_TEST_SINGLE_BVEC 31
#define RUST_IOV_ITER_TEST_SINGLE_FOLIOQ 32
#define RUST_IOV_ITER_TEST_RESTORE_ENTRY 33
#define RUST_IOV_ITER_TEST_RESTORE_TYPE 34
#define RUST_IOV_ITER_TEST_RESTORE_APPLY 35
#define RUST_IOV_ITER_TEST_STAGE_COUNT 36

#endif /* CONFIG_IOV_ITER_STATE_KUNIT_TEST */

#endif /* _LINUX_IOV_ITER_STATE_RUST_H */
