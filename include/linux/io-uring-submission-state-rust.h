/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_IO_URING_SUBMISSION_STATE_RUST_H
#define _LINUX_IO_URING_SUBMISSION_STATE_RUST_H

#include <linux/types.h>

struct cred;
struct io_bpf_filters;
struct io_kiocb;
struct io_ring_ctx;
struct io_submit_state;
struct io_uring_sqe;
struct io_uring_task;

#ifdef CONFIG_RUST_IO_URING_SUBMISSION_STATE

int io_submit_sqes(struct io_ring_ctx *ctx, unsigned int nr);
bool io_get_sqe(struct io_ring_ctx *ctx, const struct io_uring_sqe **sqe);
int io_init_req(struct io_ring_ctx *ctx, struct io_kiocb *req,
		const struct io_uring_sqe *sqe, unsigned int *left);
bool io_check_restriction(struct io_ring_ctx *ctx, struct io_kiocb *req,
			  unsigned int sqe_flags);
int io_submit_sqe(struct io_ring_ctx *ctx, struct io_kiocb *req,
		  const struct io_uring_sqe *sqe, unsigned int *left);
int io_submit_fail_init(const struct io_uring_sqe *sqe, struct io_kiocb *req,
			int ret);
int io_req_sqe_copy(struct io_kiocb *req, unsigned int issue_flags);
void io_queue_sqe(struct io_kiocb *req, unsigned int extra_flags);
void io_queue_async(struct io_kiocb *req, unsigned int issue_flags, int ret);
void io_queue_sqe_fallback(struct io_kiocb *req);
void io_submit_state_start(struct io_submit_state *state, unsigned int max_ios);
void io_submit_state_end(struct io_ring_ctx *ctx);
void io_commit_sqring(struct io_ring_ctx *ctx);

u8 rust_helper_io_uring_submission_sqe_opcode(const struct io_uring_sqe *sqe);
u8 rust_helper_io_uring_submission_sqe_flags(const struct io_uring_sqe *sqe);
u64 rust_helper_io_uring_submission_sqe_user_data(
	const struct io_uring_sqe *sqe);
u16 rust_helper_io_uring_submission_sqe_buf_group(
	const struct io_uring_sqe *sqe);
u16 rust_helper_io_uring_submission_sqe_ioprio(const struct io_uring_sqe *sqe);
s32 rust_helper_io_uring_submission_sqe_fd(const struct io_uring_sqe *sqe);
u16 rust_helper_io_uring_submission_sqe_personality(
	const struct io_uring_sqe *sqe);
void rust_helper_io_uring_submission_req_init(struct io_kiocb *req,
					      struct io_ring_ctx *ctx,
					      u8 opcode, u64 flags,
					      u64 user_data,
					      struct io_uring_task *tctx);
void rust_helper_io_uring_submission_req_set_opcode(struct io_kiocb *req,
						    u8 opcode);
u8 rust_helper_io_uring_submission_req_opcode(const struct io_kiocb *req);
u64 rust_helper_io_uring_submission_req_flags(const struct io_kiocb *req);
void rust_helper_io_uring_submission_req_set_flags(struct io_kiocb *req,
						   u64 flags);
void rust_helper_io_uring_submission_req_set_buf_index(struct io_kiocb *req,
						       u16 index);
void rust_helper_io_uring_submission_req_set_cqe_fd(struct io_kiocb *req,
						    s32 fd);
void rust_helper_io_uring_submission_req_set_result(struct io_kiocb *req,
						    s32 result);
s32 rust_helper_io_uring_submission_req_result(const struct io_kiocb *req);
void rust_helper_io_uring_submission_req_set_creds(struct io_kiocb *req,
						   const struct cred *creds);
void rust_helper_io_uring_submission_req_clear_cmd(struct io_kiocb *req);
void rust_helper_io_uring_submission_req_set_link(struct io_kiocb *req,
						  struct io_kiocb *link);
struct io_ring_ctx *
rust_helper_io_uring_submission_req_ctx(const struct io_kiocb *req);
unsigned int
rust_helper_io_uring_submission_ctx_flags(const struct io_ring_ctx *ctx);
unsigned int
rust_helper_io_uring_submission_ctx_int_flags(const struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_ctx_or_int_flags(struct io_ring_ctx *ctx,
						      unsigned int flags);
void rust_helper_io_uring_submission_ctx_and_int_flags(struct io_ring_ctx *ctx,
						       unsigned int flags);
unsigned int
rust_helper_io_uring_submission_ctx_sq_entries(const struct io_ring_ctx *ctx);
unsigned int rust_helper_io_uring_submission_ctx_cached_sq_head(
	const struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_ctx_set_cached_sq_head(
	struct io_ring_ctx *ctx, unsigned int head);
unsigned int rust_helper_io_uring_submission_ctx_sqe_relative(
	const struct io_ring_ctx *ctx, const struct io_uring_sqe *sqe);
const struct io_uring_sqe *
rust_helper_io_uring_submission_ctx_sqe_at(const struct io_ring_ctx *ctx,
					   unsigned int index);
struct io_kiocb *
rust_helper_io_uring_submission_ctx_link_head(const struct io_ring_ctx *ctx);
struct io_kiocb *
rust_helper_io_uring_submission_ctx_link_last(const struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_ctx_set_link(struct io_ring_ctx *ctx,
						  struct io_kiocb *head,
						  struct io_kiocb *last);
struct io_submit_state *
rust_helper_io_uring_submission_ctx_state_mut(struct io_ring_ctx *ctx);
bool rust_helper_io_uring_submission_state_plug_started(
	const struct io_ring_ctx *ctx);
bool rust_helper_io_uring_submission_state_need_plug(
	const struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_state_set_plug_started(
	struct io_ring_ctx *ctx, bool started);
void rust_helper_io_uring_submission_state_set_need_plug(
	struct io_ring_ctx *ctx, bool need);
void rust_helper_io_uring_submission_state_start(struct io_submit_state *state,
						 bool need_plug,
						 unsigned int nr);
void rust_helper_io_uring_submission_start_plug(struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_finish_plug(struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_flush_completions(struct io_ring_ctx *ctx);
bool rust_helper_io_uring_submission_alloc_req(struct io_ring_ctx *ctx,
					       struct io_kiocb **req);
bool rust_helper_io_uring_submission_req_cache_empty(
	const struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_add_req_to_cache(struct io_ring_ctx *ctx,
						      struct io_kiocb *req);
void rust_helper_io_uring_submission_get_task_refs(struct io_uring_task *tctx,
						   int nr);
void rust_helper_io_uring_submission_task_cached_refs_add(
	struct io_uring_task *tctx, int nr);
struct io_uring_task *rust_helper_io_uring_submission_current_tctx(void);
unsigned int
rust_helper_io_uring_submission_sqring_entries(struct io_ring_ctx *ctx);
bool rust_helper_io_uring_submission_sqarray_active(
	const struct io_ring_ctx *ctx);
u32 rust_helper_io_uring_submission_sqarray_read(const struct io_ring_ctx *ctx,
						 unsigned int index);
void rust_helper_io_uring_submission_increment_sq_dropped(
	struct io_ring_ctx *ctx);
void rust_helper_io_uring_submission_store_sq_head_release(
	struct io_ring_ctx *ctx, unsigned int head);
unsigned int rust_helper_io_uring_submission_nospec_opcode(unsigned int opcode);
bool rust_helper_io_uring_submission_restriction_op_allowed(
	const struct io_ring_ctx *ctx, unsigned int opcode);
u8 rust_helper_io_uring_submission_restriction_required_flags(
	const struct io_ring_ctx *ctx);
u8 rust_helper_io_uring_submission_restriction_allowed_flags(
	const struct io_ring_ctx *ctx);
u32 rust_helper_io_uring_submission_issue_info(unsigned int opcode);
int rust_helper_io_uring_submission_issue_prep(struct io_kiocb *req,
					       const struct io_uring_sqe *sqe);
bool rust_helper_io_uring_submission_has_sqe_copy(const struct io_kiocb *req);
void rust_helper_io_uring_submission_sqe_copy(struct io_kiocb *req);
void rust_helper_io_uring_submission_warn_sqe_copy(void);
const struct cred *
rust_helper_io_uring_submission_personality_cred(const struct io_ring_ctx *ctx,
						 unsigned int index);
void rust_helper_io_uring_submission_cred_get(const struct cred *cred);
void rust_helper_io_uring_submission_cred_put(const struct cred *cred);
int rust_helper_io_uring_submission_security_override_creds(
	const struct cred *cred);
int rust_helper_io_uring_submission_issue_sqe(struct io_kiocb *req,
					      unsigned int issue_flags);
int rust_helper_io_uring_submission_arm_poll(struct io_kiocb *req,
					     unsigned int issue_flags);
void rust_helper_io_uring_submission_queue_task(struct io_kiocb *req);
void rust_helper_io_uring_submission_queue_iowq(struct io_kiocb *req);
void rust_helper_io_uring_submission_defer_failed(struct io_kiocb *req,
						  int result);
void rust_helper_io_uring_submission_drain_req(struct io_kiocb *req);
bool rust_helper_io_uring_submission_has_bpf_filters(
	const struct io_ring_ctx *ctx);
int rust_helper_io_uring_submission_run_bpf_filters(struct io_ring_ctx *ctx,
						    struct io_kiocb *req);
void rust_helper_io_uring_submission_trace_req_failed(
	const struct io_uring_sqe *sqe, struct io_kiocb *req, int result);
void rust_helper_io_uring_submission_trace_submit_req(struct io_kiocb *req);
void rust_helper_io_uring_submission_trace_link(struct io_kiocb *req,
						struct io_kiocb *last);

#endif /* CONFIG_RUST_IO_URING_SUBMISSION_STATE */

#ifdef CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST

#define IO_URING_SUBMISSION_STATE_TEST_REQ_COPY_ENTRY 0
#define IO_URING_SUBMISSION_STATE_TEST_REQ_COPY_CALLBACK 1
#define IO_URING_SUBMISSION_STATE_TEST_QUEUE_ASYNC_ENTRY 2
#define IO_URING_SUBMISSION_STATE_TEST_QUEUE_SQE_ENTRY 3
#define IO_URING_SUBMISSION_STATE_TEST_QUEUE_FALLBACK_ENTRY 4
#define IO_URING_SUBMISSION_STATE_TEST_INIT_ENTRY 5
#define IO_URING_SUBMISSION_STATE_TEST_INIT_DRAIN 6
#define IO_URING_SUBMISSION_STATE_TEST_INIT_PLUG 7
#define IO_URING_SUBMISSION_STATE_TEST_INIT_CREDS 8
#define IO_URING_SUBMISSION_STATE_TEST_INIT_PREP 9
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_FAIL_ENTRY 10
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_FAIL_MARKED 11
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_ENTRY 12
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_INITIALIZED 13
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_SQE_LINKED 14
#define IO_URING_SUBMISSION_STATE_TEST_STATE_START_ENTRY 15
#define IO_URING_SUBMISSION_STATE_TEST_STATE_END_ENTRY 16
#define IO_URING_SUBMISSION_STATE_TEST_GET_SQE_ENTRY 17
#define IO_URING_SUBMISSION_STATE_TEST_GET_SQE_INVALID 18
#define IO_URING_SUBMISSION_STATE_TEST_RESTRICTION_ENTRY 19
#define IO_URING_SUBMISSION_STATE_TEST_COMMIT_ENTRY 20
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_ENTRY 21
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_STARTED 22
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_ALLOCATED 23
#define IO_URING_SUBMISSION_STATE_TEST_SUBMIT_BATCH_END 24
#define IO_URING_SUBMISSION_STATE_TEST_STAGE_COUNT 25

struct io_uring_submission_state_test_object {
	struct io_ring_ctx *ctx;
	struct io_uring_task *tctx;
};

void rust_io_uring_submission_state_test_reset(void);
u32 rust_io_uring_submission_state_test_count(u32 stage);
u32 rust_io_uring_submission_state_test_failure_count(void);
void rust_io_uring_submission_state_test_fail_next(u32 stage);
int rust_io_uring_submission_state_test_simulate_failure(u32 stage);

int io_uring_submission_state_test_create(
	struct io_uring_submission_state_test_object *object,
	unsigned int entries, unsigned int flags);
void io_uring_submission_state_test_destroy(
	struct io_uring_submission_state_test_object *object);
int io_uring_submission_state_test_submit(
	struct io_uring_submission_state_test_object *object, unsigned int nr);
struct io_kiocb *io_uring_submission_state_test_alloc_req(
	struct io_uring_submission_state_test_object *object);
void io_uring_submission_state_test_recycle_req(
	struct io_uring_submission_state_test_object *object,
	struct io_kiocb *req);
void io_uring_submission_state_test_flush(
	struct io_uring_submission_state_test_object *object);
int io_uring_submission_state_test_init_req(
	struct io_uring_submission_state_test_object *object,
	struct io_kiocb *req, const struct io_uring_sqe *sqe,
	unsigned int *left);
int io_uring_submission_state_test_fail_init(struct io_kiocb *req,
					     const struct io_uring_sqe *sqe,
					     int result);
int io_uring_submission_state_test_copy_sqe(struct io_kiocb *req,
					    unsigned int issue_flags);
void io_uring_submission_state_test_queue_sqe(struct io_kiocb *req,
					      unsigned int extra_flags);
void io_uring_submission_state_test_queue_async(struct io_kiocb *req,
						unsigned int issue_flags,
						int result);
void io_uring_submission_state_test_queue_fallback(struct io_kiocb *req);
bool io_uring_submission_state_test_restriction(struct io_ring_ctx *ctx,
						struct io_kiocb *req,
						unsigned int sqe_flags);
void io_uring_submission_state_test_state_start(struct io_ring_ctx *ctx,
						unsigned int max_ios);
void io_uring_submission_state_test_state_end(struct io_ring_ctx *ctx);
bool io_uring_submission_state_test_get_sqe(struct io_ring_ctx *ctx,
					    const struct io_uring_sqe **sqe);
void io_uring_submission_state_test_commit(struct io_ring_ctx *ctx);
int io_uring_submission_state_test_submit_sqe(
	struct io_uring_submission_state_test_object *object,
	struct io_kiocb *req, const struct io_uring_sqe *sqe,
	unsigned int *left);

#endif /* CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST */

#endif /* _LINUX_IO_URING_SUBMISSION_STATE_RUST_H */
