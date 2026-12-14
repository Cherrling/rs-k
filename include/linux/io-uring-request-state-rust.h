/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IO_URING_REQUEST_STATE_RUST_H
#define _LINUX_IO_URING_REQUEST_STATE_RUST_H

#include <linux/types.h>

struct io_kiocb;

#ifdef CONFIG_RUST_IO_URING_REQUEST_STATE

bool io_req_ref_inc_not_zero(struct io_kiocb *req);
bool io_req_ref_put_and_test_atomic(struct io_kiocb *req);
bool io_req_ref_put_and_test(struct io_kiocb *req);
void io_req_ref_get(struct io_kiocb *req);
void io_req_ref_put(struct io_kiocb *req);
void __io_req_set_refcount(struct io_kiocb *req, int nr);
void io_req_set_refcount(struct io_kiocb *req);

bool rust_helper_io_req_ref_has_refcount(const struct io_kiocb *req);
bool rust_helper_io_req_ref_has_refcount_atomic(const struct io_kiocb *req);
bool rust_helper_io_req_ref_is_overflow(const struct io_kiocb *req);
void rust_helper_io_req_ref_warn_missing(void);
void rust_helper_io_req_ref_warn_overflow(void);
void rust_helper_io_req_ref_set_flag(struct io_kiocb *req);
void rust_helper_io_req_ref_set_count(struct io_kiocb *req, int count);
bool rust_helper_io_req_ref_inc_not_zero(struct io_kiocb *req);
void rust_helper_io_req_ref_inc(struct io_kiocb *req);
void rust_helper_io_req_ref_dec(struct io_kiocb *req);
bool rust_helper_io_req_ref_dec_and_test(struct io_kiocb *req);

#endif /* CONFIG_RUST_IO_URING_REQUEST_STATE */

#ifdef CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST

#define RUST_IO_URING_REQUEST_TEST_INC_NOT_ZERO 0
#define RUST_IO_URING_REQUEST_TEST_PUT_ATOMIC 1
#define RUST_IO_URING_REQUEST_TEST_PUT 2
#define RUST_IO_URING_REQUEST_TEST_GET 3
#define RUST_IO_URING_REQUEST_TEST_RAW_PUT 4
#define RUST_IO_URING_REQUEST_TEST_SET 5
#define RUST_IO_URING_REQUEST_TEST_SET_ONE 6
#define RUST_IO_URING_REQUEST_TEST_STAGE_COUNT 7

u32 rust_io_uring_request_test_count(u32 stage);
void rust_io_uring_request_test_reset(void);
bool rust_io_uring_request_test_stage(u32 stage);

#endif /* CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST */

#endif /* _LINUX_IO_URING_REQUEST_STATE_RUST_H */
