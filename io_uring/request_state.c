// SPDX-License-Identifier: GPL-2.0

#include "io_uring.h"
#include "refs.h"

#ifdef CONFIG_RUST_IO_URING_REQUEST_STATE

bool rust_helper_io_req_ref_has_refcount(const struct io_kiocb *req)
{
	return req->flags & REQ_F_REFCOUNT;
}

bool rust_helper_io_req_ref_has_refcount_atomic(const struct io_kiocb *req)
{
	/* io-wq may clear the flag while another context observes it. */
	return data_race(req->flags) & REQ_F_REFCOUNT;
}

bool rust_helper_io_req_ref_is_overflow(const struct io_kiocb *req)
{
	return io_req_ref_zero_or_close_to_overflow(req);
}

void rust_helper_io_req_ref_warn_missing(void)
{
	WARN_ON_ONCE(1);
}

void rust_helper_io_req_ref_warn_overflow(void)
{
	WARN_ON_ONCE(1);
}

void rust_helper_io_req_ref_set_flag(struct io_kiocb *req)
{
	req->flags |= REQ_F_REFCOUNT;
}

void rust_helper_io_req_ref_set_count(struct io_kiocb *req, int count)
{
	atomic_set(&req->refs, count);
}

bool rust_helper_io_req_ref_inc_not_zero(struct io_kiocb *req)
{
	return atomic_inc_not_zero(&req->refs);
}

void rust_helper_io_req_ref_inc(struct io_kiocb *req)
{
	atomic_inc(&req->refs);
}

void rust_helper_io_req_ref_dec(struct io_kiocb *req)
{
	atomic_dec(&req->refs);
}

bool rust_helper_io_req_ref_dec_and_test(struct io_kiocb *req)
{
	return atomic_dec_and_test(&req->refs);
}

#endif /* CONFIG_RUST_IO_URING_REQUEST_STATE */
