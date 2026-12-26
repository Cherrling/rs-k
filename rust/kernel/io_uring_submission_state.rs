// SPDX-License-Identifier: GPL-2.0-only

//! Native io_uring SQE submission state.
//!
//! Rust owns SQE admission, request initialization, restriction and drain
//! decisions, plug and credential ordering, BPF callback rollback, link
//! assembly, inline and asynchronous routing, batch cleanup, and SQ-head
//! publication. C retains shared layouts, user-memory access, opcode
//! callbacks, allocators, locks, completion batching, task work, polling,
//! io-wq, and the complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cred = bindings::cred;
type Ctx = bindings::io_ring_ctx;
type Request = bindings::io_kiocb;
type Sqe = bindings::io_uring_sqe;
type State = bindings::io_submit_state;
type TaskContext = bindings::io_uring_task;

const OP_LAST: u32 = 65;

const SQE_FIXED_FILE: u32 = 1 << 0;
const SQE_IO_DRAIN: u32 = 1 << 1;
const SQE_IO_LINK: u32 = 1 << 2;
const SQE_IO_HARDLINK: u32 = 1 << 3;
const SQE_ASYNC: u32 = 1 << 4;
const SQE_BUFFER_SELECT: u32 = 1 << 5;
const SQE_CQE_SKIP_SUCCESS: u32 = 1 << 6;
const SQE_COMMON_FLAGS: u32 = SQE_FIXED_FILE | SQE_IO_LINK | SQE_IO_HARDLINK | SQE_ASYNC;
const SQE_VALID_FLAGS: u32 =
    SQE_COMMON_FLAGS | SQE_IO_DRAIN | SQE_BUFFER_SELECT | SQE_CQE_SKIP_SUCCESS;

const REQ_F_LINK: u64 = (1 << 2) as u64;
const REQ_F_HARDLINK: u64 = (1 << 3) as u64;
const REQ_F_FORCE_ASYNC: u64 = (1 << 4) as u64;
const REQ_F_CQE_SKIP: u64 = (1 << 6) as u64;
const REQ_F_FAIL: u64 = (1 << 8) as u64;
const REQ_F_IO_DRAIN: u64 = (1 << 1) as u64;
const REQ_F_NOWAIT: u64 = (1 << 11) as u64;
const REQ_F_CREDS: u64 = (1 << 19) as u64;
const REQ_F_SKIP_LINK_CQES: u64 = (1 << 23) as u64;
const REQ_F_SQE_COPIED: u64 = 1u64 << 40;
const REQ_LINK_FLAGS: u64 = REQ_F_LINK | REQ_F_HARDLINK;

const SETUP_IOPOLL: u32 = 1 << 0;
const SETUP_SQPOLL: u32 = 1 << 1;
const SETUP_SUBMIT_ALL: u32 = 1 << 7;
const SETUP_SQE128: u32 = 1 << 10;
const SETUP_NO_SQARRAY: u32 = 1 << 16;
const SETUP_SQE_MIXED: u32 = 1 << 19;
const SETUP_SQ_REWIND: u32 = 1 << 20;

const RING_F_DRAIN_NEXT: u32 = 1 << 0;
const RING_F_OP_RESTRICTED: u32 = 1 << 1;
const RING_F_DRAIN_ACTIVE: u32 = 1 << 4;
const RING_F_DRAIN_DISABLED: u32 = 1 << 10;

const ISSUE_F_NONBLOCK: u32 = 1 << 31;
const ISSUE_F_COMPLETE_DEFER: u32 = 1;
const ISSUE_F_INLINE: u32 = 16;

const ISSUE_IS_128: u32 = 1 << 0;
const ISSUE_BUFFER_SELECT: u32 = 1 << 1;
const ISSUE_IOPRIO: u32 = 1 << 2;
const ISSUE_IOPOLL: u32 = 1 << 3;
const ISSUE_NEEDS_FILE: u32 = 1 << 4;
const ISSUE_PLUG: u32 = 1 << 5;

const APOLL_OK: c_int = 0;
const APOLL_ABORTED: c_int = 1;
const APOLL_READY: c_int = 2;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    ReqCopyEntry = 0,
    ReqCopyCallback = 1,
    QueueAsyncEntry = 2,
    QueueSqeEntry = 3,
    QueueFallbackEntry = 4,
    InitEntry = 5,
    InitDrain = 6,
    InitPlug = 7,
    InitCreds = 8,
    InitPrep = 9,
    SubmitFailEntry = 10,
    SubmitFailMarked = 11,
    SubmitSqeEntry = 12,
    SubmitSqeInitialized = 13,
    SubmitSqeLinked = 14,
    StateStartEntry = 15,
    StateEndEntry = 16,
    GetSqeEntry = 17,
    GetSqeInvalid = 18,
    RestrictionEntry = 19,
    CommitEntry = 20,
    SubmitBatchEntry = 21,
    SubmitBatchStarted = 22,
    SubmitBatchAllocated = 23,
    SubmitBatchEnd = 24,
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 25] = [
    Stage::ReqCopyEntry,
    Stage::ReqCopyCallback,
    Stage::QueueAsyncEntry,
    Stage::QueueSqeEntry,
    Stage::QueueFallbackEntry,
    Stage::InitEntry,
    Stage::InitDrain,
    Stage::InitPlug,
    Stage::InitCreds,
    Stage::InitPrep,
    Stage::SubmitFailEntry,
    Stage::SubmitFailMarked,
    Stage::SubmitSqeEntry,
    Stage::SubmitSqeInitialized,
    Stage::SubmitSqeLinked,
    Stage::StateStartEntry,
    Stage::StateEndEntry,
    Stage::GetSqeEntry,
    Stage::GetSqeInvalid,
    Stage::RestrictionEntry,
    Stage::CommitEntry,
    Stage::SubmitBatchEntry,
    Stage::SubmitBatchStarted,
    Stage::SubmitBatchAllocated,
    Stage::SubmitBatchEnd,
];

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::IO_URING_SUBMISSION_STATE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

unsafe fn sqe_opcode(sqe: *const Sqe) -> u8 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_opcode(sqe) }
}

unsafe fn sqe_flags(sqe: *const Sqe) -> u8 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_flags(sqe) }
}

unsafe fn sqe_user_data(sqe: *const Sqe) -> u64 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_user_data(sqe) }
}

unsafe fn sqe_buf_group(sqe: *const Sqe) -> u16 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_buf_group(sqe) }
}

unsafe fn sqe_ioprio(sqe: *const Sqe) -> u16 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_ioprio(sqe) }
}

unsafe fn sqe_fd(sqe: *const Sqe) -> i32 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_fd(sqe) }
}

unsafe fn sqe_personality(sqe: *const Sqe) -> u16 {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_personality(sqe) }
}

unsafe fn req_init(
    req: *mut Request,
    ctx: *mut Ctx,
    opcode: u8,
    flags: u64,
    user_data: u64,
    tctx: *mut TaskContext,
) {
    unsafe {
        bindings::rust_helper_io_uring_submission_req_init(req, ctx, opcode, flags, user_data, tctx)
    }
}

unsafe fn req_set_opcode(req: *mut Request, opcode: u8) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_opcode(req, opcode) }
}

unsafe fn req_opcode(req: *const Request) -> u8 {
    unsafe { bindings::rust_helper_io_uring_submission_req_opcode(req) }
}

unsafe fn req_flags(req: *const Request) -> u64 {
    unsafe { bindings::rust_helper_io_uring_submission_req_flags(req) }
}

unsafe fn req_set_flags(req: *mut Request, flags: u64) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_flags(req, flags) }
}

unsafe fn req_set_buf_index(req: *mut Request, index: u16) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_buf_index(req, index) }
}

unsafe fn req_set_cqe_fd(req: *mut Request, fd: i32) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_cqe_fd(req, fd) }
}

unsafe fn req_set_result(req: *mut Request, result: i32) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_result(req, result) }
}

unsafe fn req_result(req: *const Request) -> i32 {
    unsafe { bindings::rust_helper_io_uring_submission_req_result(req) }
}

unsafe fn req_set_creds(req: *mut Request, creds: *const Cred) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_creds(req, creds) }
}

unsafe fn req_clear_cmd(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_req_clear_cmd(req) }
}

unsafe fn req_set_link(req: *mut Request, link: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_req_set_link(req, link) }
}

unsafe fn req_ctx(req: *const Request) -> *mut Ctx {
    unsafe { bindings::rust_helper_io_uring_submission_req_ctx(req) }
}

unsafe fn ctx_flags(ctx: *const Ctx) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_flags(ctx) }
}

unsafe fn ctx_int_flags(ctx: *const Ctx) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_int_flags(ctx) }
}

unsafe fn ctx_or_int_flags(ctx: *mut Ctx, flags: c_uint) {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_or_int_flags(ctx, flags) }
}

unsafe fn ctx_and_int_flags(ctx: *mut Ctx, flags: c_uint) {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_and_int_flags(ctx, flags) }
}

unsafe fn ctx_sq_entries(ctx: *const Ctx) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_sq_entries(ctx) }
}

unsafe fn ctx_cached_sq_head(ctx: *const Ctx) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_cached_sq_head(ctx) }
}

unsafe fn ctx_set_cached_sq_head(ctx: *mut Ctx, head: c_uint) {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_set_cached_sq_head(ctx, head) }
}

unsafe fn ctx_sqe_relative(ctx: *const Ctx, sqe: *const Sqe) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_sqe_relative(ctx, sqe) }
}

unsafe fn ctx_sqe_at(ctx: *const Ctx, index: c_uint) -> *const Sqe {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_sqe_at(ctx, index) }
}

unsafe fn ctx_link_head(ctx: *const Ctx) -> *mut Request {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_link_head(ctx) }
}

unsafe fn ctx_link_last(ctx: *const Ctx) -> *mut Request {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_link_last(ctx) }
}

unsafe fn ctx_set_link(ctx: *mut Ctx, head: *mut Request, last: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_set_link(ctx, head, last) }
}

unsafe fn ctx_state_mut(ctx: *mut Ctx) -> *mut State {
    unsafe { bindings::rust_helper_io_uring_submission_ctx_state_mut(ctx) }
}

unsafe fn state_plug_started(ctx: *const Ctx) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_state_plug_started(ctx) }
}

unsafe fn state_need_plug(ctx: *const Ctx) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_state_need_plug(ctx) }
}

unsafe fn state_set_plug_started(ctx: *mut Ctx, started: bool) {
    unsafe { bindings::rust_helper_io_uring_submission_state_set_plug_started(ctx, started) }
}

unsafe fn state_set_need_plug(ctx: *mut Ctx, need: bool) {
    unsafe { bindings::rust_helper_io_uring_submission_state_set_need_plug(ctx, need) }
}

unsafe fn state_start(state: *mut State, need_plug: bool, nr: c_uint) {
    unsafe { bindings::rust_helper_io_uring_submission_state_start(state, need_plug, nr) }
}

unsafe fn start_plug(ctx: *mut Ctx) {
    unsafe { bindings::rust_helper_io_uring_submission_start_plug(ctx) }
}

unsafe fn finish_plug(ctx: *mut Ctx) {
    unsafe { bindings::rust_helper_io_uring_submission_finish_plug(ctx) }
}

unsafe fn flush_completions(ctx: *mut Ctx) {
    unsafe { bindings::rust_helper_io_uring_submission_flush_completions(ctx) }
}

unsafe fn alloc_req(ctx: *mut Ctx, req: *mut *mut Request) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_alloc_req(ctx, req) }
}

unsafe fn req_cache_empty(ctx: *const Ctx) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_req_cache_empty(ctx) }
}

unsafe fn add_req_to_cache(ctx: *mut Ctx, req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_add_req_to_cache(ctx, req) }
}

unsafe fn get_task_refs(tctx: *mut TaskContext, nr: c_int) {
    unsafe { bindings::rust_helper_io_uring_submission_get_task_refs(tctx, nr) }
}

unsafe fn task_cached_refs_add(tctx: *mut TaskContext, nr: c_int) {
    unsafe { bindings::rust_helper_io_uring_submission_task_cached_refs_add(tctx, nr) }
}

unsafe fn current_tctx() -> *mut TaskContext {
    unsafe { bindings::rust_helper_io_uring_submission_current_tctx() }
}

unsafe fn sqring_entries(ctx: *mut Ctx) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_sqring_entries(ctx) }
}

unsafe fn sqarray_active(ctx: *const Ctx) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_sqarray_active(ctx) }
}

unsafe fn sqarray_read(ctx: *const Ctx, index: c_uint) -> u32 {
    unsafe { bindings::rust_helper_io_uring_submission_sqarray_read(ctx, index) }
}

unsafe fn increment_sq_dropped(ctx: *mut Ctx) {
    unsafe { bindings::rust_helper_io_uring_submission_increment_sq_dropped(ctx) }
}

unsafe fn store_sq_head_release(ctx: *mut Ctx, head: c_uint) {
    unsafe { bindings::rust_helper_io_uring_submission_store_sq_head_release(ctx, head) }
}

unsafe fn nospec_opcode(opcode: c_uint) -> c_uint {
    unsafe { bindings::rust_helper_io_uring_submission_nospec_opcode(opcode) }
}

unsafe fn restriction_op_allowed(ctx: *const Ctx, opcode: c_uint) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_restriction_op_allowed(ctx, opcode) }
}

unsafe fn restriction_required_flags(ctx: *const Ctx) -> u8 {
    unsafe { bindings::rust_helper_io_uring_submission_restriction_required_flags(ctx) }
}

unsafe fn restriction_allowed_flags(ctx: *const Ctx) -> u8 {
    unsafe { bindings::rust_helper_io_uring_submission_restriction_allowed_flags(ctx) }
}

unsafe fn issue_info(opcode: c_uint) -> u32 {
    unsafe { bindings::rust_helper_io_uring_submission_issue_info(opcode) }
}

unsafe fn issue_prep(req: *mut Request, sqe: *const Sqe) -> c_int {
    unsafe { bindings::rust_helper_io_uring_submission_issue_prep(req, sqe) }
}

unsafe fn has_sqe_copy(req: *const Request) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_has_sqe_copy(req) }
}

unsafe fn sqe_copy(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_sqe_copy(req) }
}

unsafe fn warn_sqe_copy() {
    unsafe { bindings::rust_helper_io_uring_submission_warn_sqe_copy() }
}

unsafe fn personality_cred(ctx: *const Ctx, index: c_uint) -> *const Cred {
    unsafe { bindings::rust_helper_io_uring_submission_personality_cred(ctx, index) }
}

unsafe fn cred_get(cred: *const Cred) {
    unsafe { bindings::rust_helper_io_uring_submission_cred_get(cred) }
}

unsafe fn cred_put(cred: *const Cred) {
    unsafe { bindings::rust_helper_io_uring_submission_cred_put(cred) }
}

unsafe fn security_override_creds(cred: *const Cred) -> c_int {
    unsafe { bindings::rust_helper_io_uring_submission_security_override_creds(cred) }
}

unsafe fn issue_sqe(req: *mut Request, issue_flags: c_uint) -> c_int {
    unsafe { bindings::rust_helper_io_uring_submission_issue_sqe(req, issue_flags) }
}

unsafe fn arm_poll(req: *mut Request, issue_flags: c_uint) -> c_int {
    unsafe { bindings::rust_helper_io_uring_submission_arm_poll(req, issue_flags) }
}

unsafe fn queue_task(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_queue_task(req) }
}

unsafe fn queue_iowq(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_queue_iowq(req) }
}

unsafe fn defer_failed(req: *mut Request, result: c_int) {
    unsafe { bindings::rust_helper_io_uring_submission_defer_failed(req, result) }
}

unsafe fn drain_req(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_drain_req(req) }
}

unsafe fn has_bpf_filters(ctx: *const Ctx) -> bool {
    unsafe { bindings::rust_helper_io_uring_submission_has_bpf_filters(ctx) }
}

unsafe fn run_bpf_filters(ctx: *mut Ctx, req: *mut Request) -> c_int {
    unsafe { bindings::rust_helper_io_uring_submission_run_bpf_filters(ctx, req) }
}

unsafe fn trace_req_failed(sqe: *const Sqe, req: *mut Request, result: c_int) {
    unsafe { bindings::rust_helper_io_uring_submission_trace_req_failed(sqe, req, result) }
}

unsafe fn trace_submit_req(req: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_trace_submit_req(req) }
}

unsafe fn trace_link(req: *mut Request, last: *mut Request) {
    unsafe { bindings::rust_helper_io_uring_submission_trace_link(req, last) }
}

unsafe fn fail_request(req: *mut Request, result: c_int) -> c_int {
    unsafe { req_clear_cmd(req) };
    result
}

unsafe fn mark_link_failure(req: *mut Request, result: c_int) {
    let mut flags = unsafe { req_flags(req) } | REQ_F_FAIL;
    if flags & REQ_F_CQE_SKIP != 0 {
        flags &= !REQ_F_CQE_SKIP;
        flags |= REQ_F_SKIP_LINK_CQES;
    }
    unsafe {
        req_set_flags(req, flags);
        req_set_result(req, result);
    }
}

/// Copies one SQE into request-owned storage exactly once.
///
/// # Safety
///
/// `req` must be a live io_uring request under the ring submission lock.
#[export]
unsafe extern "C" fn io_req_sqe_copy(req: *mut Request, issue_flags: c_uint) -> c_int {
    if gate(Stage::ReqCopyEntry) {
        return -(bindings::ENOMEM as c_int);
    }

    let flags = unsafe { req_flags(req) };
    if flags & REQ_F_SQE_COPIED != 0 {
        return 0;
    }

    let needs_copy = unsafe { has_sqe_copy(req) };
    if needs_copy && gate(Stage::ReqCopyCallback) {
        return -(bindings::ENOMEM as c_int);
    }

    unsafe { req_set_flags(req, flags | REQ_F_SQE_COPIED) };
    if !needs_copy {
        return 0;
    }
    if issue_flags & ISSUE_F_INLINE == 0 {
        unsafe { warn_sqe_copy() };
        return -(bindings::EFAULT as c_int);
    }

    unsafe { sqe_copy(req) };
    0
}

/// Routes an issued request to retry, polling, task work, io-wq, or failure.
///
/// # Safety
///
/// `req` must remain live under its ring submission lock. A successful poll
/// arm may transfer ownership to the retained poll and worker callbacks.
#[export]
unsafe extern "C" fn io_queue_async(req: *mut Request, issue_flags: c_uint, ret: c_int) {
    if gate(Stage::QueueAsyncEntry) {
        unsafe { defer_failed(req, -(bindings::ENOMEM as c_int)) };
        return;
    }

    let flags = unsafe { req_flags(req) };
    if ret != -(bindings::EAGAIN as c_int) || flags & REQ_F_NOWAIT != 0 {
        unsafe { defer_failed(req, ret) };
        return;
    }

    let copy_ret = unsafe { io_req_sqe_copy(req, issue_flags) };
    if copy_ret != 0 {
        unsafe { defer_failed(req, copy_ret) };
        return;
    }

    match unsafe { arm_poll(req, 0) } {
        APOLL_READY => unsafe { queue_task(req) },
        APOLL_ABORTED => unsafe { queue_iowq(req) },
        APOLL_OK => {}
        _ => {}
    }
}

/// Issues one request inline and transfers any retry result to async routing.
///
/// # Safety
///
/// `req` must remain live under its ring submission lock.
#[export]
unsafe extern "C" fn io_queue_sqe(req: *mut Request, extra_flags: c_uint) {
    if gate(Stage::QueueSqeEntry) {
        unsafe { defer_failed(req, -(bindings::ENOMEM as c_int)) };
        return;
    }

    let issue_flags = ISSUE_F_NONBLOCK | ISSUE_F_COMPLETE_DEFER | extra_flags;
    let ret = unsafe { issue_sqe(req, issue_flags) };
    if ret != 0 {
        unsafe { io_queue_async(req, issue_flags, ret) };
    }
}

/// Completes or queues a request that cannot take the inline submission path.
///
/// # Safety
///
/// `req` must remain live under its ring submission lock and own any attached
/// link chain.
#[export]
unsafe extern "C" fn io_queue_sqe_fallback(req: *mut Request) {
    if gate(Stage::QueueFallbackEntry) {
        unsafe { defer_failed(req, -(bindings::ENOMEM as c_int)) };
        return;
    }

    let mut flags = unsafe { req_flags(req) };
    if flags & REQ_F_FAIL != 0 {
        flags &= !REQ_F_HARDLINK;
        flags |= REQ_F_LINK;
        unsafe {
            req_set_flags(req, flags);
            defer_failed(req, req_result(req));
        }
        return;
    }

    let _ = unsafe { io_req_sqe_copy(req, ISSUE_F_INLINE) };
    if unsafe { ctx_int_flags(req_ctx(req).cast_const()) } & RING_F_DRAIN_ACTIVE != 0 {
        unsafe { drain_req(req) };
    } else {
        unsafe { queue_iowq(req) };
    }
}

/// Applies an opcode and SQE-flag restriction policy to one request.
///
/// # Safety
///
/// `ctx` and `req` must remain live under the ring submission lock.
#[export]
unsafe extern "C" fn io_check_restriction(
    ctx: *mut Ctx,
    req: *mut Request,
    sqe_flags: c_uint,
) -> bool {
    if gate(Stage::RestrictionEntry) {
        return false;
    }

    if unsafe { ctx_int_flags(ctx) } & RING_F_OP_RESTRICTED == 0 {
        return true;
    }
    let opcode = c_uint::from(unsafe { req_opcode(req) });
    if !unsafe { restriction_op_allowed(ctx, opcode) } {
        return false;
    }

    let required = c_uint::from(unsafe { restriction_required_flags(ctx) });
    if sqe_flags & required != required {
        return false;
    }
    let allowed = c_uint::from(unsafe { restriction_allowed_flags(ctx) });
    sqe_flags & !(allowed | required) == 0
}

/// Initializes and prepares one request from its submitted SQE.
///
/// # Safety
///
/// `ctx`, `req`, `sqe`, and `left` must be live under the ring submission lock.
/// `left` must describe remaining SQEs in the current batch.
#[export]
unsafe extern "C" fn io_init_req(
    ctx: *mut Ctx,
    req: *mut Request,
    sqe: *const Sqe,
    left: *mut c_uint,
) -> c_int {
    if gate(Stage::InitEntry) {
        return -(bindings::ENOMEM as c_int);
    }

    let opcode = unsafe { sqe_opcode(sqe) };
    let sqe_flags = c_uint::from(unsafe { sqe_flags(sqe) });
    let user_data = unsafe { sqe_user_data(sqe) };
    let tctx = unsafe { current_tctx() };
    unsafe { req_init(req, ctx, opcode, u64::from(sqe_flags), user_data, tctx) };

    if u32::from(opcode) >= OP_LAST {
        unsafe { req_set_opcode(req, 0) };
        return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
    }

    let opcode = unsafe { nospec_opcode(c_uint::from(opcode)) };
    unsafe { req_set_opcode(req, opcode as u8) };
    let info = unsafe { issue_info(opcode) };
    let setup_flags = unsafe { ctx_flags(ctx) };

    if info & ISSUE_IS_128 != 0 && setup_flags & SETUP_SQE128 == 0 {
        let relative = unsafe { ctx_sqe_relative(ctx, sqe) };
        if setup_flags & SETUP_SQE_MIXED == 0 || relative >= unsafe { ctx_sq_entries(ctx) } - 1 {
            return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
        }

        if unsafe { *left } >= 2 {
            unsafe {
                task_cached_refs_add(tctx, 1);
                *left -= 1;
            }
        } else if setup_flags & SETUP_SQPOLL == 0 || unsafe { sqring_entries(ctx) } == 0 {
            return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
        }
        let head = unsafe { ctx_cached_sq_head(ctx) };
        unsafe { ctx_set_cached_sq_head(ctx, head + 1) };
    }

    if sqe_flags & !SQE_COMMON_FLAGS != 0 {
        if sqe_flags & !SQE_VALID_FLAGS != 0 {
            return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
        }
        if sqe_flags & SQE_BUFFER_SELECT != 0 {
            if info & ISSUE_BUFFER_SELECT == 0 {
                return unsafe { fail_request(req, -(bindings::EOPNOTSUPP as c_int)) };
            }
            unsafe { req_set_buf_index(req, sqe_buf_group(sqe)) };
        }
        if sqe_flags & SQE_CQE_SKIP_SUCCESS != 0 {
            unsafe { ctx_or_int_flags(ctx, RING_F_DRAIN_DISABLED) };
        }
        if sqe_flags & SQE_IO_DRAIN != 0 {
            let int_flags = unsafe { ctx_int_flags(ctx) };
            if int_flags & RING_F_DRAIN_DISABLED != 0 {
                return unsafe { fail_request(req, -(bindings::EOPNOTSUPP as c_int)) };
            }

            let head = unsafe { ctx_link_head(ctx) };
            let mut added = RING_F_DRAIN_ACTIVE;
            let head_flags = if head.is_null() {
                0
            } else {
                unsafe { req_flags(head) }
            };

            unsafe { ctx_or_int_flags(ctx, RING_F_DRAIN_ACTIVE) };
            if !head.is_null() {
                added |= RING_F_DRAIN_NEXT;
                unsafe {
                    ctx_or_int_flags(ctx, RING_F_DRAIN_NEXT);
                    req_set_flags(head, head_flags | REQ_F_IO_DRAIN | REQ_F_FORCE_ASYNC);
                }
            }

            if gate(Stage::InitDrain) {
                unsafe { ctx_and_int_flags(ctx, !added) };
                if !head.is_null() {
                    unsafe { req_set_flags(head, head_flags) };
                }
                return unsafe { fail_request(req, -(bindings::ENOMEM as c_int)) };
            }
        }
    }

    let int_flags = unsafe { ctx_int_flags(ctx) };
    if int_flags & (RING_F_OP_RESTRICTED | RING_F_DRAIN_ACTIVE | RING_F_DRAIN_NEXT) != 0 {
        if !unsafe { io_check_restriction(ctx, req, sqe_flags) } {
            return unsafe { fail_request(req, -(bindings::EACCES as c_int)) };
        }

        let mut flags = unsafe { req_flags(req) };
        if int_flags & RING_F_DRAIN_ACTIVE != 0 {
            flags |= REQ_F_FORCE_ASYNC;
            unsafe { req_set_flags(req, flags) };
        }
        if int_flags & RING_F_DRAIN_NEXT != 0 && unsafe { ctx_link_head(ctx) }.is_null() {
            unsafe {
                ctx_and_int_flags(ctx, !RING_F_DRAIN_NEXT);
                ctx_or_int_flags(ctx, RING_F_DRAIN_ACTIVE);
            }
            flags = unsafe { req_flags(req) };
            flags |= REQ_F_IO_DRAIN | REQ_F_FORCE_ASYNC;
            unsafe { req_set_flags(req, flags) };
        }
    }

    if info & ISSUE_IOPRIO == 0 && unsafe { sqe_ioprio(sqe) } != 0 {
        return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
    }
    if info & ISSUE_IOPOLL == 0 && setup_flags & SETUP_IOPOLL != 0 {
        return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
    }

    if info & ISSUE_NEEDS_FILE != 0 {
        unsafe { req_set_cqe_fd(req, sqe_fd(sqe)) };
        if info & ISSUE_PLUG != 0 && unsafe { state_need_plug(ctx) } {
            unsafe {
                state_set_plug_started(ctx, true);
                state_set_need_plug(ctx, false);
                start_plug(ctx);
            }
            if gate(Stage::InitPlug) {
                unsafe {
                    finish_plug(ctx);
                    state_set_plug_started(ctx, false);
                    state_set_need_plug(ctx, true);
                }
                return unsafe { fail_request(req, -(bindings::ENOMEM as c_int)) };
            }
        }
    }

    let personality = c_uint::from(unsafe { sqe_personality(sqe) });
    if personality != 0 {
        let creds = unsafe { personality_cred(ctx, personality) };
        if creds.is_null() {
            return unsafe { fail_request(req, -(bindings::EINVAL as c_int)) };
        }
        unsafe { cred_get(creds) };
        if gate(Stage::InitCreds) {
            unsafe { cred_put(creds) };
            return unsafe { fail_request(req, -(bindings::ENOMEM as c_int)) };
        }

        let ret = unsafe { security_override_creds(creds) };
        if ret != 0 {
            unsafe { cred_put(creds) };
            return unsafe { fail_request(req, ret) };
        }

        let flags = unsafe { req_flags(req) } | REQ_F_CREDS;
        unsafe {
            req_set_flags(req, flags);
            req_set_creds(req, creds);
        }
    }

    if gate(Stage::InitPrep) {
        return unsafe { fail_request(req, -(bindings::ENOMEM as c_int)) };
    }
    unsafe { issue_prep(req, sqe) }
}

/// Marks and drains a request whose initialization or filtering failed.
///
/// # Safety
///
/// `sqe`, `req`, and its context must remain live under the ring submission
/// lock. The function preserves any existing link head and consumes `req` into
/// that chain or the deferred-completion path.
#[export]
unsafe extern "C" fn io_submit_fail_init(
    sqe: *const Sqe,
    mut req: *mut Request,
    mut ret: c_int,
) -> c_int {
    if gate(Stage::SubmitFailEntry) {
        ret = -(bindings::ENOMEM as c_int);
    }

    unsafe { trace_req_failed(sqe, req, ret) };
    unsafe { mark_link_failure(req, ret) };
    if gate(Stage::SubmitFailMarked) {
        ret = -(bindings::ENOMEM as c_int);
    }

    let ctx = unsafe { req_ctx(req) };
    let head = unsafe { ctx_link_head(ctx.cast_const()) };
    if !head.is_null() && unsafe { req_flags(head) } & REQ_F_FAIL == 0 {
        unsafe { mark_link_failure(head, -(bindings::ECANCELED as c_int)) };
    }

    if unsafe { req_flags(req) } & REQ_LINK_FLAGS == 0 {
        if !head.is_null() {
            let last = unsafe { ctx_link_last(ctx.cast_const()) };
            unsafe {
                req_set_link(last, req);
                ctx_set_link(ctx, null_mut(), last);
            }
            req = head;
        }
        unsafe { io_queue_sqe_fallback(req) };
        return ret;
    }

    let mut new_head = head;
    if !head.is_null() {
        let last = unsafe { ctx_link_last(ctx.cast_const()) };
        unsafe { req_set_link(last, req) };
    } else {
        new_head = req;
    }
    unsafe { ctx_set_link(ctx, new_head, req) };
    0
}

/// Initializes, filters, links, and dispatches one submitted request.
///
/// # Safety
///
/// `ctx`, `req`, `sqe`, and `left` must be live under the ring submission lock.
#[export]
unsafe extern "C" fn io_submit_sqe(
    ctx: *mut Ctx,
    req: *mut Request,
    sqe: *const Sqe,
    left: *mut c_uint,
) -> c_int {
    if gate(Stage::SubmitSqeEntry) {
        unsafe { add_req_to_cache(ctx, req) };
        return -(bindings::ENOMEM as c_int);
    }

    let ret = unsafe { io_init_req(ctx, req, sqe, left) };
    if ret != 0 {
        return unsafe { io_submit_fail_init(sqe, req, ret) };
    }
    if gate(Stage::SubmitSqeInitialized) {
        return unsafe { io_submit_fail_init(sqe, req, -(bindings::ENOMEM as c_int)) };
    }

    if unsafe { has_bpf_filters(ctx) } {
        let ret = unsafe { run_bpf_filters(ctx, req) };
        if ret != 0 {
            return unsafe { io_submit_fail_init(sqe, req, ret) };
        }
    }

    unsafe { trace_submit_req(req) };
    if gate(Stage::SubmitSqeLinked) {
        return unsafe { io_submit_fail_init(sqe, req, -(bindings::ENOMEM as c_int)) };
    }

    let head = unsafe { ctx_link_head(ctx.cast_const()) };
    let flags = unsafe { req_flags(req) };
    if !head.is_null() {
        let last = unsafe { ctx_link_last(ctx.cast_const()) };
        unsafe {
            trace_link(req, last);
            let _ = io_req_sqe_copy(req, ISSUE_F_INLINE);
            req_set_link(last, req);
            ctx_set_link(ctx, head, req);
        }

        if unsafe { req_flags(req) } & REQ_LINK_FLAGS != 0 {
            return 0;
        }

        unsafe { ctx_set_link(ctx, null_mut(), req) };
        if unsafe { req_flags(head) } & (REQ_F_FORCE_ASYNC | REQ_F_FAIL) != 0 {
            unsafe { io_queue_sqe_fallback(head) };
            return 0;
        }
        unsafe { io_queue_sqe(head, ISSUE_F_INLINE) };
        return 0;
    }

    if flags & (REQ_LINK_FLAGS | REQ_F_FORCE_ASYNC | REQ_F_FAIL) != 0 {
        if flags & REQ_LINK_FLAGS != 0 {
            unsafe { ctx_set_link(ctx, req, req) };
        } else {
            unsafe { io_queue_sqe_fallback(req) };
        }
        return 0;
    }

    unsafe { io_queue_sqe(req, ISSUE_F_INLINE) };
    0
}

/// Initializes one batched submission state.
///
/// # Safety
///
/// `state` must be the live nested submission state of a locked io_uring
/// context.
#[export]
unsafe extern "C" fn io_submit_state_start(state: *mut State, max_ios: c_uint) {
    if gate(Stage::StateStartEntry) {
        return;
    }
    unsafe { state_start(state, max_ios > 2, max_ios) };
}

/// Finishes a batched submission by draining links, completions, and the plug.
///
/// # Safety
///
/// `ctx` must be live under its ring submission lock.
#[export]
unsafe extern "C" fn io_submit_state_end(ctx: *mut Ctx) {
    if gate(Stage::StateEndEntry) {
        return;
    }

    let head = unsafe { ctx_link_head(ctx.cast_const()) };
    if !head.is_null() {
        unsafe { io_queue_sqe_fallback(head) };
    }
    unsafe { flush_completions(ctx) };
    if unsafe { state_plug_started(ctx) } {
        unsafe { finish_plug(ctx) };
    }
}

/// Publishes the consumed SQ head with release ordering unless rewinding.
///
/// # Safety
///
/// `ctx` must be live under its ring submission lock.
#[export]
unsafe extern "C" fn io_commit_sqring(ctx: *mut Ctx) {
    if gate(Stage::CommitEntry) {
        return;
    }

    if unsafe { ctx_flags(ctx) } & SETUP_SQ_REWIND != 0 {
        unsafe { ctx_set_cached_sq_head(ctx, 0) };
    } else {
        unsafe { store_sq_head_release(ctx, ctx_cached_sq_head(ctx.cast_const())) };
    }
}

/// Resolves the next SQ array index to its mapped SQE.
///
/// # Safety
///
/// `ctx` and `sqe` must be live under the ring submission lock.
#[export]
unsafe extern "C" fn io_get_sqe(ctx: *mut Ctx, sqe: *mut *const Sqe) -> bool {
    if gate(Stage::GetSqeEntry) {
        return false;
    }

    let entries = unsafe { ctx_sq_entries(ctx.cast_const()) };
    let mask = entries - 1;
    let old_head = unsafe { ctx_cached_sq_head(ctx.cast_const()) };
    let mut head = old_head & mask;
    unsafe { ctx_set_cached_sq_head(ctx, old_head + 1) };

    if unsafe { sqarray_active(ctx.cast_const()) }
        && unsafe { ctx_flags(ctx.cast_const()) } & SETUP_NO_SQARRAY == 0
    {
        head = unsafe { sqarray_read(ctx.cast_const(), head) };
        if head >= entries {
            unsafe { increment_sq_dropped(ctx) };
            let _ = gate(Stage::GetSqeInvalid);
            return false;
        }
        head = unsafe { nospec_opcode(head) };
    }

    if unsafe { ctx_flags(ctx.cast_const()) } & SETUP_SQE128 != 0 {
        head <<= 1;
    }
    unsafe {
        sqe.write(ctx_sqe_at(ctx.cast_const(), head));
    }
    true
}

/// Consumes one bounded batch of SQEs and publishes the completed state.
///
/// # Safety
///
/// `ctx` must be live and `ctx->uring_lock` must be held by the caller.
#[export]
unsafe extern "C" fn io_submit_sqes(ctx: *mut Ctx, nr: c_uint) -> c_int {
    if gate(Stage::SubmitBatchEntry) {
        return -(bindings::ENOMEM as c_int);
    }

    let mut entries = if unsafe { ctx_flags(ctx.cast_const()) } & SETUP_SQ_REWIND != 0 {
        unsafe { ctx_sq_entries(ctx.cast_const()) }
    } else {
        unsafe { sqring_entries(ctx) }
    };
    entries = entries.min(nr);
    if entries == 0 {
        return 0;
    }

    let mut ret = entries as c_int;
    let mut left = entries;
    let tctx = unsafe { current_tctx() };
    unsafe { get_task_refs(tctx, left as c_int) };
    unsafe { io_submit_state_start(ctx_state_mut(ctx), left) };
    if gate(Stage::SubmitBatchStarted) {
        unsafe { task_cached_refs_add(tctx, left as c_int) };
        return -(bindings::ENOMEM as c_int);
    }

    loop {
        let mut req = null_mut();
        if !unsafe { alloc_req(ctx, &mut req) } {
            break;
        }
        if gate(Stage::SubmitBatchAllocated) {
            unsafe { add_req_to_cache(ctx, req) };
            break;
        }

        let mut sqe = core::ptr::null();
        if !unsafe { io_get_sqe(ctx, &mut sqe) } {
            unsafe { add_req_to_cache(ctx, req) };
            break;
        }

        let submit_ret = unsafe { io_submit_sqe(ctx, req, sqe, &mut left) };
        if submit_ret != 0 && unsafe { ctx_flags(ctx.cast_const()) } & SETUP_SUBMIT_ALL == 0 {
            left -= 1;
            break;
        }
        left -= 1;
        if left == 0 {
            break;
        }
    }

    if left != 0 {
        ret -= left as c_int;
        if ret == 0 && unsafe { req_cache_empty(ctx.cast_const()) } {
            ret = -(bindings::EAGAIN as c_int);
        }
        unsafe { task_cached_refs_add(tctx, left as c_int) };
    }

    let injected_end = gate(Stage::SubmitBatchEnd);
    unsafe { io_submit_state_end(ctx) };
    if injected_end {
        ret = -(bindings::ENOMEM as c_int);
    }
    unsafe { io_commit_sqring(ctx) };
    ret
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
/// Resets native io_uring submission stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_io_uring_submission_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
/// Returns the observation count for one submission stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_io_uring_submission_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_io_uring_submission_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
/// Requests one failure at a submission stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_io_uring_submission_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST)]
/// Observes or injects one declared submission stage without running an entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_io_uring_submission_state_test_simulate_failure(stage: u32) -> c_int {
    if stage >= STAGE_COUNT as u32 {
        return -(bindings::EINVAL as c_int);
    }
    let selected = STAGE_VALUES[stage as usize];
    if gate(selected) {
        -(bindings::ENOMEM as c_int)
    } else {
        -(bindings::EINVAL as c_int)
    }
}
