// SPDX-License-Identifier: GPL-2.0-only

//! Native pipe-buffer and anonymous-pipe state.
//!
//! Rust directly defines pipe-buffer reference, steal, and release operations,
//! anonymous and FIFO read/write paths, pipe accounting, allocation, teardown,
//! ring resizing, size rounding, lookup, and `fcntl`. C retains the shared
//! pipe, page, iterator, lock, waitqueue, callback, watchqueue, and user
//! layouts together with their primitive operations and complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong, c_void};
use core::cmp::min;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_WATCH_QUEUE)]
use core::mem::size_of;

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type File = bindings::file;
type Gfp = bindings::gfp_t;
type IovIter = bindings::iov_iter;
type Kiocb = bindings::kiocb;
type Page = bindings::page;
type PipeBuffer = bindings::pipe_buffer;
type PipeInfo = bindings::pipe_inode_info;
type User = bindings::user_struct;

const GFP_KERNEL_ACCOUNT: Gfp = bindings::GFP_KERNEL_ACCOUNT;
const PAGE_GFP: Gfp = bindings::RUST_PIPE_GFP_PAGE;
const RING_GFP: Gfp = bindings::RUST_PIPE_GFP_RING;
const PAGE_SIZE: usize = bindings::PAGE_SIZE;
const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const PIPE_BUF_FLAG_CAN_MERGE: c_uint = bindings::PIPE_BUF_FLAG_CAN_MERGE;
const PIPE_BUF_FLAG_PACKET: c_uint = bindings::PIPE_BUF_FLAG_PACKET;
const PIPE_BUF_FLAG_WHOLE: c_uint = bindings::PIPE_BUF_FLAG_WHOLE;
const PIPE_DEF_BUFFERS: c_uint = bindings::PIPE_DEF_BUFFERS;
const PIPE_MIN_DEF_BUFFERS: c_uint = 2;
const PIPE_PREALLOC_KEEP: c_uint = bindings::PIPE_PREALLOC_KEEP;
const PIPE_PREALLOC_MAX: c_uint = bindings::PIPE_PREALLOC_MAX;

const IOCB_NOSIGNAL: c_int = 0x100;
const IOCB_NOWAIT: c_int = 0x8;
const O_NONBLOCK: u32 = bindings::O_NONBLOCK;
const O_DIRECT: u32 = bindings::O_DIRECT;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EBADF: c_int = -(bindings::EBADF as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOBUFS: c_int = -(bindings::ENOBUFS as c_int);
const EPIPE: c_int = -(bindings::EPIPE as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);
const ERESTARTSYS: c_int = -(bindings::ERESTARTSYS as c_int);
const EXDEV: c_int = -(bindings::EXDEV as c_int);

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
const ENTRY_OFFSET: c_uint = 1;
const STAGE_ENTRY: c_uint = bindings::RUST_PIPE_BUFFER_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: c_uint = bindings::RUST_PIPE_BUFFER_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: c_uint = bindings::RUST_PIPE_BUFFER_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: c_uint = bindings::RUST_PIPE_BUFFER_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    GenericTrySteal = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_TRY_STEAL,
    GenericGet = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_GET,
    GenericRelease = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_RELEASE,
    AnonTrySteal = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL,
    AnonRelease = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE,
    Account = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ACCOUNT,
    SoftLimit = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_SOFT_LIMIT,
    HardLimit = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_HARD_LIMIT,
    Unprivileged = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_UNPRIVILEGED,
    Alloc = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC,
    Free = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_FREE,
    Round = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ROUND,
    Resize = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_RESIZE,
    GetInfo = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_GET_INFO,
    Fcntl = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_FCNTL,
    AnonRead = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ANON_READ,
    AnonWrite = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_ANON_WRITE,
    FifoRead = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_READ,
    FifoWrite = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_WRITE,
}

const TRACE_ALLOC_OBJECT: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_OBJECT;
const TRACE_INIT_RD_WAIT: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_INIT_RD_WAIT;
const TRACE_INIT_WR_WAIT: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_INIT_WR_WAIT;
const TRACE_INIT_MUTEX: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_INIT_MUTEX;
const TRACE_ALLOC_BUFS: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_BUFS;
const TRACE_LOCK: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_LOCK;
const TRACE_MERGE: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_MERGE;
const TRACE_ALLOC_PAGE: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_PAGE;
const TRACE_COPY: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_COPY;
const TRACE_PUBLISH: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_PUBLISH;
const TRACE_UNLOCK: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_UNLOCK;
const TRACE_TRIM: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_TRIM;
const TRACE_WAKE_READER: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_WAKE_READER;
const TRACE_RING_ALLOC: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_ALLOC;
const TRACE_RING_LOCK: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_LOCK;
const TRACE_RING_COPY: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_COPY;
const TRACE_RING_PUBLISH: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_PUBLISH;
const TRACE_RING_UNLOCK: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_UNLOCK;
const TRACE_RING_WAKE: c_uint = bindings::RUST_PIPE_BUFFER_TEST_TRACE_RING_WAKE;

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_PIPE_BUFFER_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_PIPE_BUFFER_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 256;
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: Reading the current task address is valid in task context.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: c_uint) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - ENTRY_OFFSET as usize) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: c_uint) {}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
fn trace(code: c_uint) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST))]
fn trace(_code: c_uint) {}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: c_uint) -> bool {
    if !capture_matches() || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32 {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: c_uint) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

fn pipe_head(pipe: *mut PipeInfo) -> c_uint {
    // SAFETY: The caller guarantees a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_head(pipe) }
}

fn pipe_tail(pipe: *mut PipeInfo) -> c_uint {
    // SAFETY: The caller guarantees a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_tail(pipe) }
}

fn pipe_set_head(pipe: *mut PipeInfo, head: c_uint) {
    // SAFETY: The caller holds the pipe's normal serialization boundary.
    unsafe { bindings::rust_helper_splice_pipe_set_head(pipe, head) };
}

fn pipe_set_tail(pipe: *mut PipeInfo, tail: c_uint) {
    // SAFETY: The caller holds the pipe's normal serialization boundary.
    unsafe { bindings::rust_helper_splice_pipe_set_tail(pipe, tail) };
}

fn pipe_slot(pipe: *mut PipeInfo, slot: c_uint) -> *mut PipeBuffer {
    // SAFETY: The caller supplies a valid slot index for a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_buffer(pipe, slot) }
}

fn pipe_usage(head: c_uint, tail: c_uint) -> c_uint {
    head.wrapping_sub(tail)
}

fn pipe_empty(head: c_uint, tail: c_uint) -> bool {
    pipe_usage(head, tail) == 0
}

fn pipe_full(head: c_uint, tail: c_uint, limit: c_uint) -> bool {
    pipe_usage(head, tail) >= limit
}

fn pipe_is_empty(pipe: *mut PipeInfo) -> bool {
    let tail = pipe_tail(pipe);
    pipe_empty(pipe_head(pipe), tail)
}

fn pipe_is_full(pipe: *mut PipeInfo) -> bool {
    // SAFETY: The caller guarantees a live pipe.
    unsafe { pipe_full(pipe_head(pipe), pipe_tail(pipe), (*pipe).max_usage) }
}

fn read_head_tail(pipe: *mut PipeInfo) -> (c_uint, c_uint) {
    let mut head = 0;
    let mut tail = 0;
    // SAFETY: The caller guarantees a live pipe and writable output storage.
    unsafe { bindings::rust_helper_pipe_read_head_tail_once(pipe, &mut head, &mut tail) };
    (head, tail)
}

fn pipe_readable(pipe: *mut PipeInfo) -> bool {
    let (head, tail) = read_head_tail(pipe);
    // SAFETY: The caller guarantees a live pipe.
    !pipe_empty(head, tail) || unsafe { bindings::rust_helper_pipe_read_writers_once(pipe) } == 0
}

fn pipe_writable(pipe: *mut PipeInfo) -> bool {
    let (head, tail) = read_head_tail(pipe);
    // SAFETY: The caller guarantees a live pipe.
    let max_usage = unsafe { bindings::rust_helper_pipe_read_max_usage_once(pipe) };
    // SAFETY: The caller guarantees a live pipe.
    !pipe_full(head, tail, max_usage)
        || unsafe { bindings::rust_helper_pipe_read_readers_once(pipe) } == 0
}

fn wait_readable(pipe: *mut PipeInfo) -> c_int {
    if pipe_readable(pipe) {
        return 0;
    }

    let mut wait = MaybeUninit::<bindings::wait_queue_entry>::uninit();
    let wait_ptr = wait.as_mut_ptr();
    // SAFETY: The wait entry is writable and lives through finish_wait().
    unsafe {
        bindings::init_waitqueue_entry(wait_ptr, bindings::get_current());
    }

    let mut interrupted = false;
    loop {
        // SAFETY: The pipe waitqueue and wait entry are live.
        unsafe {
            bindings::prepare_to_wait_exclusive(
                ptr::addr_of_mut!((*pipe).rd_wait),
                wait_ptr,
                bindings::TASK_INTERRUPTIBLE as c_int,
            );
        }
        if pipe_readable(pipe) {
            break;
        }
        // SAFETY: The helper checks the current task's pending signals.
        if unsafe { bindings::rust_helper_splice_signal_pending() } {
            interrupted = true;
            break;
        }
        // SAFETY: The current task is prepared for a sleep.
        unsafe { bindings::schedule() };
    }

    // SAFETY: The wait entry was initialized and the wait queue is live.
    unsafe {
        bindings::finish_wait(ptr::addr_of_mut!((*pipe).rd_wait), wait_ptr);
    }
    if interrupted {
        ERESTARTSYS
    } else {
        0
    }
}

fn wait_writable(pipe: *mut PipeInfo) -> c_int {
    if pipe_writable(pipe) {
        return 0;
    }

    let mut wait = MaybeUninit::<bindings::wait_queue_entry>::uninit();
    let wait_ptr = wait.as_mut_ptr();
    // SAFETY: The wait entry is writable and lives through finish_wait().
    unsafe {
        bindings::init_waitqueue_entry(wait_ptr, bindings::get_current());
    }

    let mut interrupted = false;
    loop {
        // SAFETY: The pipe waitqueue and wait entry are live.
        unsafe {
            bindings::prepare_to_wait_exclusive(
                ptr::addr_of_mut!((*pipe).wr_wait),
                wait_ptr,
                bindings::TASK_INTERRUPTIBLE as c_int,
            );
        }
        if pipe_writable(pipe) {
            break;
        }
        // SAFETY: The helper checks the current task's pending signals.
        if unsafe { bindings::rust_helper_splice_signal_pending() } {
            interrupted = true;
            break;
        }
        // SAFETY: The current task is prepared for a sleep.
        unsafe { bindings::schedule() };
    }

    // SAFETY: The wait entry was initialized and the wait queue is live.
    unsafe {
        bindings::finish_wait(ptr::addr_of_mut!((*pipe).wr_wait), wait_ptr);
    }
    if interrupted {
        ERESTARTSYS
    } else {
        0
    }
}

fn poll_key(mask: c_uint) -> *mut c_void {
    mask as usize as *mut c_void
}

fn wake_readers(pipe: *mut PipeInfo, mask: c_uint) {
    // SAFETY: The caller keeps the pipe and its waitqueue alive.
    unsafe {
        bindings::__wake_up_sync_key(
            ptr::addr_of_mut!((*pipe).rd_wait),
            bindings::TASK_INTERRUPTIBLE,
            poll_key(mask),
        );
    }
}

fn wake_writers(pipe: *mut PipeInfo, mask: c_uint) {
    // SAFETY: The caller keeps the pipe and its waitqueue alive.
    unsafe {
        bindings::__wake_up_sync_key(
            ptr::addr_of_mut!((*pipe).wr_wait),
            bindings::TASK_INTERRUPTIBLE,
            poll_key(mask),
        );
    }
}

fn has_watch_queue(pipe: *mut PipeInfo) -> bool {
    #[cfg(CONFIG_WATCH_QUEUE)]
    {
        // SAFETY: The caller guarantees a live pipe.
        return unsafe { !(*pipe).watch_queue.is_null() };
    }
    #[cfg(not(CONFIG_WATCH_QUEUE))]
    {
        let _ = pipe;
        false
    }
}

fn raw_account(user: *mut User, old: c_ulong, new: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies a live user and the expected accounting
    // transition.
    unsafe { bindings::rust_helper_pipe_account_user(user, old, new) }
}

fn too_many_soft(user_bufs: c_ulong) -> bool {
    // SAFETY: The helper performs a synchronized read of the retained limit.
    let limit = unsafe { bindings::rust_helper_pipe_soft_limit() };
    limit != 0 && user_bufs > limit
}

fn too_many_hard(user_bufs: c_ulong) -> bool {
    // SAFETY: The helper performs a synchronized read of the retained limit.
    let limit = unsafe { bindings::rust_helper_pipe_hard_limit() };
    limit != 0 && user_bufs > limit
}

fn is_unprivileged() -> bool {
    // SAFETY: Capability checks are valid in task context.
    !unsafe { bindings::rust_helper_pipe_can_overcommit() }
        && !unsafe { bindings::rust_helper_pipe_can_admin() }
}

fn round_size(size: c_uint) -> c_uint {
    if size > (1u32 << 31) {
        return 0;
    }
    if size < PAGE_SIZE as c_uint {
        return PAGE_SIZE as c_uint;
    }

    let mut rounded = 1;
    while rounded < size {
        rounded <<= 1;
    }
    rounded
}

fn prealloc_pop(pipe: *mut PipeInfo) -> Option<*mut Page> {
    // SAFETY: The caller serializes the preallocation pool.
    let count = unsafe { (*pipe).prealloc.count };
    if count == 0 {
        return None;
    }
    let index = count - 1;
    // SAFETY: `index` is below the fixed array bound.
    let page = unsafe { (*pipe).prealloc.pages[index as usize] };
    // SAFETY: The caller owns the pool transition.
    unsafe { (*pipe).prealloc.count = index };
    Some(page)
}

fn prealloc_push(pipe: *mut PipeInfo, page: *mut Page) -> bool {
    // SAFETY: The caller serializes the preallocation pool.
    let count = unsafe { (*pipe).prealloc.count };
    if count >= PIPE_PREALLOC_MAX {
        return false;
    }
    // SAFETY: `count` is below the fixed array bound.
    unsafe {
        (*pipe).prealloc.pages[count as usize] = page;
        (*pipe).prealloc.count = count + 1;
    }
    true
}

fn raw_alloc_page() -> *mut Page {
    // SAFETY: The caller runs in process context and requests an accounted
    // high-user page.
    unsafe { bindings::rust_helper_pipe_alloc_page(PAGE_GFP) }
}

fn raw_put_page(page: *mut Page) {
    // SAFETY: The caller transfers one owned page reference.
    unsafe { bindings::rust_helper_pipe_put_page(page) };
}

fn pipe_get_page(pipe: *mut PipeInfo) -> *mut Page {
    if let Some(page) = prealloc_pop(pipe) {
        return page;
    }
    raw_alloc_page()
}

fn pipe_put_page(pipe: *mut PipeInfo, page: *mut Page) {
    // SAFETY: The caller owns one live page reference.
    if unsafe { bindings::rust_helper_pipe_page_count(page) } == 1 && prealloc_push(pipe, page) {
        return;
    }
    raw_put_page(page);
}

fn prefill_and_lock(pipe: *mut PipeInfo, total_len: usize) {
    let want = min(total_len.div_ceil(PAGE_SIZE), PIPE_PREALLOC_MAX as usize) as c_uint;
    // SAFETY: This is the original deliberately racy unlocked observation.
    let have = min(unsafe { (*pipe).prealloc.count }, want);
    let need = want - have;
    let mut pages = [ptr::null_mut::<Page>(); 8];
    let mut count = 0usize;

    while count < need as usize {
        let page = raw_alloc_page();
        if page.is_null() {
            break;
        }
        pages[count] = page;
        count += 1;
    }

    // SAFETY: The caller owns the pipe's mutex during all pool updates.
    unsafe { bindings::mutex_lock(ptr::addr_of_mut!((*pipe).mutex)) };
    trace(TRACE_LOCK);
    while count != 0 && prealloc_push(pipe, pages[count - 1]) {
        count -= 1;
    }
    while count != 0 {
        count -= 1;
        raw_put_page(pages[count]);
    }
}

fn trim_and_unlock(pipe: *mut PipeInfo) {
    let mut excess = [ptr::null_mut::<Page>(); 8];
    let mut count = 0usize;

    trace(TRACE_TRIM);
    let mut remaining = unsafe {
        // SAFETY: The caller holds the pipe mutex during the trim.
        (*pipe).prealloc.count
    };
    while remaining > PIPE_PREALLOC_KEEP {
        let Some(page) = prealloc_pop(pipe) else {
            break;
        };
        excess[count] = page;
        count += 1;
        remaining -= 1;
    }

    // SAFETY: The caller holds the pipe mutex and owns the excess pages.
    unsafe { bindings::mutex_unlock(ptr::addr_of_mut!((*pipe).mutex)) };
    trace(TRACE_UNLOCK);
    while count != 0 {
        count -= 1;
        raw_put_page(excess[count]);
    }
}

fn release_buffer(pipe: *mut PipeInfo, buf: *mut PipeBuffer) {
    // SAFETY: The caller transfers ownership of one live pipe buffer.
    unsafe { bindings::rust_helper_splice_pipe_buf_release(pipe, buf) };
}

fn update_tail(pipe: *mut PipeInfo, buf: *mut PipeBuffer, tail: c_uint) -> c_uint {
    release_buffer(pipe, buf);
    let next = tail.wrapping_add(1);

    if has_watch_queue(pipe) {
        // SAFETY: The waitqueue spinlock is the original watchqueue tail
        // publication lock.
        unsafe {
            bindings::rust_helper_pipe_lock_rd_wait(pipe);
        }
        #[cfg(CONFIG_WATCH_QUEUE)]
        {
            // SAFETY: The caller owns the live buffer and the pipe lock
            // semantics permit this post-release flag observation.
            if unsafe { (*buf).flags } & bindings::PIPE_BUF_FLAG_LOSS != 0 {
                // SAFETY: The caller holds the watchqueue tail lock.
                unsafe { (*pipe).note_loss = true };
            }
        }
        pipe_set_tail(pipe, next);
        // SAFETY: This path acquired the waitqueue spinlock above.
        unsafe { bindings::rust_helper_pipe_unlock_rd_wait(pipe) };
        return next;
    }

    pipe_set_tail(pipe, next);
    next
}

fn send_sigpipe() {
    // SAFETY: The helper delivers SIGPIPE to the current task.
    unsafe { bindings::rust_helper_splice_send_sigpipe() };
}

fn anon_pipe_read_inner(iocb: *mut Kiocb, to: *mut IovIter) -> isize {
    // SAFETY: The caller passes the original live iterator context.
    let mut total_len = unsafe { bindings::rust_helper_pipe_iov_count(to) };
    if total_len == 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live kiocb and pipe.
    let file = unsafe { (*iocb).ki_filp };
    // SAFETY: The caller supplies a live file and pipe private pointer.
    let pipe = unsafe { (*file).private_data.cast::<PipeInfo>() };
    let mut wake_writer = false;
    let mut wake_next_reader = false;
    let mut ret = 0isize;

    // SAFETY: This is the normal pipe serialization lock.
    unsafe { bindings::mutex_lock(ptr::addr_of_mut!((*pipe).mutex)) };
    trace(TRACE_LOCK);

    loop {
        // SAFETY: The pipe is locked and live.
        let head = unsafe { bindings::rust_helper_pipe_read_head_acquire(pipe) };
        let tail = pipe_tail(pipe);

        #[cfg(CONFIG_WATCH_QUEUE)]
        {
            // SAFETY: The caller holds the pipe mutex while observing and
            // clearing the watchqueue loss flag.
            if unsafe { (*pipe).note_loss } {
                if total_len < 8 {
                    if ret == 0 {
                        ret = ENOBUFS as isize;
                    }
                    break;
                }

                let mut notice = MaybeUninit::<bindings::watch_notification>::uninit();
                // SAFETY: The retained helper initializes the complete notice
                // encoding in writable storage.
                unsafe {
                    bindings::rust_helper_pipe_make_loss_notice(notice.as_mut_ptr());
                }
                // SAFETY: The initialized notice and live iterator are valid.
                let written = unsafe {
                    bindings::rust_helper_pipe_copy_to_iter(
                        notice.as_ptr().cast(),
                        size_of::<bindings::watch_notification>(),
                        to,
                    )
                };
                if written != size_of::<bindings::watch_notification>() {
                    if ret == 0 {
                        ret = EFAULT as isize;
                    }
                    break;
                }
                ret += written as isize;
                total_len -= written;
                // SAFETY: The caller holds the pipe mutex.
                unsafe { (*pipe).note_loss = false };
            }
        }

        if !pipe_empty(head, tail) {
            let buf = pipe_slot(pipe, tail);
            // SAFETY: A non-empty pipe guarantees a live tail buffer.
            let mut chars = unsafe { (*buf).len } as usize;

            if chars > total_len {
                // SAFETY: The caller holds the pipe and a populated buffer.
                if unsafe { (*buf).flags } & PIPE_BUF_FLAG_WHOLE != 0 {
                    if ret == 0 {
                        ret = ENOBUFS as isize;
                    }
                    break;
                }
                chars = total_len;
            }

            // SAFETY: The retained helper confirms the live buffer.
            let error = unsafe { bindings::rust_helper_splice_pipe_buf_confirm(pipe, buf) };
            if error != 0 {
                if ret == 0 {
                    ret = error as isize;
                }
                break;
            }

            // SAFETY: The buffer page and live iterator are valid.
            let written = unsafe {
                bindings::rust_helper_pipe_copy_page_to_iter(
                    (*buf).page,
                    (*buf).offset as usize,
                    chars,
                    to,
                )
            };
            if written < chars {
                if ret == 0 {
                    ret = EFAULT as isize;
                }
                break;
            }
            ret += chars as isize;
            // SAFETY: The caller holds the pipe and the buffer's published
            // prefix.
            unsafe {
                (*buf).offset += chars as c_uint;
                (*buf).len -= chars as c_uint;
                if (*buf).flags & PIPE_BUF_FLAG_PACKET != 0 {
                    total_len = chars;
                    (*buf).len = 0;
                }
            }

            let mut new_tail = tail;
            // SAFETY: The caller holds the pipe and a live buffer.
            if unsafe { (*buf).len } == 0 {
                wake_writer |= unsafe { pipe_full(head, tail, (*pipe).max_usage) };
                new_tail = update_tail(pipe, buf, tail);
            }
            total_len -= chars;
            if total_len == 0 {
                break;
            }
            if !pipe_empty(head, new_tail) {
                continue;
            }
        }

        // SAFETY: The caller holds the live pipe.
        if unsafe { (*pipe).writers } == 0 || ret != 0 {
            break;
        }
        // SAFETY: The caller holds live file and kiocb state.
        if unsafe { ((*file).f_flags & O_NONBLOCK != 0) || ((*iocb).ki_flags & IOCB_NOWAIT != 0) } {
            ret = EAGAIN as isize;
            break;
        }

        // SAFETY: This path releases the pipe lock before sleeping.
        unsafe { bindings::mutex_unlock(ptr::addr_of_mut!((*pipe).mutex)) };
        if wait_readable(pipe) < 0 {
            return ERESTARTSYS as isize;
        }
        wake_next_reader = true;
        // SAFETY: The wait returned with the pipe still live.
        unsafe { bindings::mutex_lock(ptr::addr_of_mut!((*pipe).mutex)) };
    }

    if pipe_is_empty(pipe) {
        wake_next_reader = false;
    }
    trim_and_unlock(pipe);

    if wake_writer {
        wake_writers(pipe, bindings::POLLOUT | bindings::POLLWRNORM);
    }
    if wake_next_reader {
        wake_readers(pipe, bindings::POLLIN | bindings::POLLRDNORM);
    }
    // SAFETY: The pipe remains live while the outer owner holds it.
    unsafe {
        bindings::kill_fasync(
            ptr::addr_of_mut!((*pipe).fasync_writers),
            bindings::SIGIO as c_int,
            bindings::POLLOUT as c_int,
        );
    }
    ret
}

/// Reads data and watchqueue loss notifications from an anonymous pipe.
///
/// # Safety
///
/// `iocb` and the iterator must obey the original `anon_pipe_read()` contract.
#[export]
unsafe extern "C" fn anon_pipe_read(iocb: *mut Kiocb, to: *mut IovIter) -> isize {
    if !admit(Entry::AnonRead) || !progress(Entry::AnonRead) {
        return ENOMEM as isize;
    }
    let ret = anon_pipe_read_inner(iocb, to);
    complete(Entry::AnonRead);
    ret
}

fn anon_pipe_write_inner(iocb: *mut Kiocb, from: *mut IovIter) -> isize {
    // SAFETY: The caller supplies a live kiocb and file.
    let file = unsafe { (*iocb).ki_filp };
    // SAFETY: The caller supplies a live file and pipe private pointer.
    let pipe = unsafe { (*file).private_data.cast::<PipeInfo>() };
    if has_watch_queue(pipe) {
        return EXDEV as isize;
    }

    // SAFETY: The caller supplies a live iterator.
    let total_len = unsafe { bindings::rust_helper_pipe_iov_count(from) };
    if total_len == 0 {
        return 0;
    }

    let mut ret = 0isize;
    let mut was_empty = false;
    let mut wake_next_writer = false;
    prefill_and_lock(pipe, total_len);

    // SAFETY: The caller holds the pipe mutex.
    if unsafe { (*pipe).readers } == 0 {
        // SAFETY: The caller holds live kiocb state.
        if unsafe { (*iocb).ki_flags } & IOCB_NOSIGNAL == 0 {
            send_sigpipe();
        }
        ret = EPIPE as isize;
    } else {
        let head = pipe_head(pipe);
        let tail = pipe_tail(pipe);
        was_empty = pipe_empty(head, tail);
        let chars = total_len & (PAGE_SIZE - 1);

        if chars != 0 && !was_empty {
            let buf = pipe_slot(pipe, head.wrapping_sub(1));
            // SAFETY: A non-empty pipe guarantees the previous live slot.
            let offset = unsafe { (*buf).offset + (*buf).len } as usize;
            if unsafe { (*buf).flags } & PIPE_BUF_FLAG_CAN_MERGE != 0 && offset + chars <= PAGE_SIZE
            {
                trace(TRACE_MERGE);
                // SAFETY: The retained helper confirms the live buffer.
                let error = unsafe { bindings::rust_helper_splice_pipe_buf_confirm(pipe, buf) };
                if error != 0 {
                    ret = error as isize;
                } else {
                    // SAFETY: The buffer page and live iterator are valid.
                    let copied = unsafe {
                        bindings::rust_helper_pipe_copy_page_from_iter(
                            (*buf).page,
                            offset,
                            chars,
                            from,
                        )
                    };
                    if copied < chars {
                        ret = EFAULT as isize;
                    } else {
                        trace(TRACE_COPY);
                        // SAFETY: The caller holds the live buffer and copied
                        // prefix.
                        unsafe { (*buf).len += copied as c_uint };
                        ret += copied as isize;
                    }
                }
            }
        }

        if ret == 0 || (ret > 0 && unsafe { bindings::rust_helper_pipe_iov_count(from) } != 0) {
            loop {
                // SAFETY: The caller holds the live pipe mutex.
                if unsafe { (*pipe).readers } == 0 {
                    // SAFETY: The caller holds live kiocb state.
                    if unsafe { (*iocb).ki_flags } & IOCB_NOSIGNAL == 0 {
                        send_sigpipe();
                    }
                    if ret == 0 {
                        ret = EPIPE as isize;
                    }
                    break;
                }

                let head = pipe_head(pipe);
                // SAFETY: The caller holds the live pipe and tail.
                if !pipe_full(head, pipe_tail(pipe), unsafe { (*pipe).max_usage }) {
                    let page = pipe_get_page(pipe);
                    if page.is_null() {
                        trace(TRACE_ALLOC_PAGE);
                        if ret == 0 {
                            ret = ENOMEM as isize;
                        }
                        break;
                    }
                    trace(TRACE_ALLOC_PAGE);

                    // SAFETY: The pipe page was allocated above; the iterator
                    // is live.
                    let copied = unsafe {
                        bindings::rust_helper_pipe_copy_page_from_iter(page, 0, PAGE_SIZE, from)
                    };
                    if copied < PAGE_SIZE
                        && unsafe { bindings::rust_helper_pipe_iov_count(from) } != 0
                    {
                        pipe_put_page(pipe, page);
                        if ret == 0 {
                            ret = EFAULT as isize;
                        }
                        break;
                    }
                    trace(TRACE_COPY);

                    let next_head = head.wrapping_add(1);
                    pipe_set_head(pipe, next_head);
                    let buf = pipe_slot(pipe, head);
                    // SAFETY: The ring slot and page are live and owned by
                    // this publication.
                    unsafe {
                        (*buf).page = page;
                        (*buf).ops = bindings::rust_helper_pipe_anon_buf_ops();
                        (*buf).offset = 0;
                        (*buf).flags = if (*file).f_flags & O_DIRECT != 0 {
                            PIPE_BUF_FLAG_PACKET
                        } else {
                            PIPE_BUF_FLAG_CAN_MERGE
                        };
                        (*buf).len = copied as c_uint;
                    }
                    trace(TRACE_PUBLISH);
                    ret += copied as isize;
                    if unsafe { bindings::rust_helper_pipe_iov_count(from) } == 0 {
                        break;
                    }
                    continue;
                }

                // SAFETY: The caller holds live file and kiocb state.
                if unsafe {
                    ((*file).f_flags & O_NONBLOCK != 0) || ((*iocb).ki_flags & IOCB_NOWAIT != 0)
                } {
                    if ret == 0 {
                        ret = EAGAIN as isize;
                    }
                    break;
                }
                // SAFETY: The helper checks the current task's signals.
                if unsafe { bindings::rust_helper_splice_signal_pending() } {
                    if ret == 0 {
                        ret = ERESTARTSYS as isize;
                    }
                    break;
                }

                // SAFETY: The pipe may be unlocked before a blocking wait.
                unsafe { bindings::mutex_unlock(ptr::addr_of_mut!((*pipe).mutex)) };
                if was_empty {
                    wake_readers(pipe, bindings::POLLIN | bindings::POLLRDNORM);
                }
                // SAFETY: The outer pipe owner keeps this pointer live.
                unsafe {
                    bindings::kill_fasync(
                        ptr::addr_of_mut!((*pipe).fasync_readers),
                        bindings::SIGIO as c_int,
                        bindings::POLLIN as c_int,
                    );
                }
                wait_writable(pipe);
                // SAFETY: The wait returned with the pipe still live.
                unsafe { bindings::mutex_lock(ptr::addr_of_mut!((*pipe).mutex)) };
                was_empty = pipe_is_empty(pipe);
                wake_next_writer = true;
            }
        }
    }

    if pipe_is_full(pipe) {
        wake_next_writer = false;
    }
    trim_and_unlock(pipe);

    // SAFETY: The caller owns live pipe and file observations.
    if was_empty || unsafe { (*pipe).pseudo_edgetrigger } {
        wake_readers(pipe, bindings::POLLIN | bindings::POLLRDNORM);
        trace(TRACE_WAKE_READER);
    }
    // SAFETY: The pipe remains live while the outer owner holds it.
    unsafe {
        bindings::kill_fasync(
            ptr::addr_of_mut!((*pipe).fasync_readers),
            bindings::SIGIO as c_int,
            bindings::POLLIN as c_int,
        );
    }
    if wake_next_writer {
        wake_writers(pipe, bindings::POLLOUT | bindings::POLLWRNORM);
    }
    ret
}

/// Writes and merges data in an anonymous pipe.
///
/// # Safety
///
/// `iocb` and the iterator must obey the original `anon_pipe_write()` contract.
#[export]
unsafe extern "C" fn anon_pipe_write(iocb: *mut Kiocb, from: *mut IovIter) -> isize {
    if !admit(Entry::AnonWrite) || !progress(Entry::AnonWrite) {
        return ENOMEM as isize;
    }
    let ret = anon_pipe_write_inner(iocb, from);
    complete(Entry::AnonWrite);
    ret
}

/// Reads FIFO data and records file access after a successful read.
///
/// # Safety
///
/// `iocb` and `to` must obey the original `fifo_pipe_read()` contract.
#[export]
unsafe extern "C" fn fifo_pipe_read(iocb: *mut Kiocb, to: *mut IovIter) -> isize {
    if !admit(Entry::FifoRead) || !progress(Entry::FifoRead) {
        return ENOMEM as isize;
    }
    let ret = anon_pipe_read_inner(iocb, to);
    if ret > 0 {
        // SAFETY: The caller supplies a live kiocb file.
        unsafe { bindings::rust_helper_splice_file_accessed((*iocb).ki_filp) };
    }
    complete(Entry::FifoRead);
    ret
}

/// Writes FIFO data and updates filesystem metadata under a write context.
///
/// # Safety
///
/// `iocb` and `from` must obey the original `fifo_pipe_write()` contract.
#[export]
unsafe extern "C" fn fifo_pipe_write(iocb: *mut Kiocb, from: *mut IovIter) -> isize {
    if !admit(Entry::FifoWrite) || !progress(Entry::FifoWrite) {
        return ENOMEM as isize;
    }
    let mut ret = anon_pipe_write_inner(iocb, from);
    if ret > 0 {
        // SAFETY: The caller supplies a live kiocb file.
        let file = unsafe { (*iocb).ki_filp };
        // SAFETY: The helper preserves the try-lock filesystem write context.
        if unsafe { bindings::rust_helper_pipe_file_start_write_trylock(file) } {
            // SAFETY: The filesystem write context is held above.
            let error = unsafe { bindings::file_update_time(file) };
            if error != 0 {
                ret = error as isize;
            }
            // SAFETY: The matching write context remains held.
            unsafe { bindings::rust_helper_splice_file_end_write(file) };
        }
    }
    complete(Entry::FifoWrite);
    ret
}

fn generic_try_steal_inner(buf: *mut PipeBuffer) -> bool {
    // SAFETY: The caller supplies a live buffer and page.
    let page = unsafe { (*buf).page };
    // SAFETY: The page reference is live.
    if unsafe { bindings::rust_helper_pipe_page_count(page) } == 1 {
        // SAFETY: The sole owned page reference is now locked.
        unsafe { bindings::rust_helper_pipe_lock_page(page) };
        return true;
    }
    false
}

/// Locks and transfers a uniquely owned generic pipe page.
///
/// # Safety
///
/// `pipe` and `buf` must obey the original generic pipe-buffer contract.
#[export]
unsafe extern "C" fn generic_pipe_buf_try_steal(
    _pipe: *mut PipeInfo,
    buf: *mut PipeBuffer,
) -> bool {
    if !admit(Entry::GenericTrySteal) || !progress(Entry::GenericTrySteal) {
        return false;
    }
    let ret = generic_try_steal_inner(buf);
    complete(Entry::GenericTrySteal);
    ret
}

fn generic_get_inner(buf: *mut PipeBuffer) -> bool {
    // SAFETY: The caller supplies a live buffer and page.
    unsafe { bindings::rust_helper_pipe_try_get_page((*buf).page) }
}

/// Acquires one reference to a generic pipe page.
///
/// # Safety
///
/// `pipe` and `buf` must obey the original generic pipe-buffer contract.
#[export]
unsafe extern "C" fn generic_pipe_buf_get(_pipe: *mut PipeInfo, buf: *mut PipeBuffer) -> bool {
    if !admit(Entry::GenericGet) || !progress(Entry::GenericGet) {
        return false;
    }
    let ret = generic_get_inner(buf);
    complete(Entry::GenericGet);
    ret
}

fn generic_release_inner(buf: *mut PipeBuffer) {
    // SAFETY: The caller transfers one owned page reference.
    unsafe { bindings::rust_helper_pipe_put_page((*buf).page) };
}

/// Releases one reference to a generic pipe page.
///
/// # Safety
///
/// `pipe` and `buf` must obey the original generic pipe-buffer contract.
#[export]
unsafe extern "C" fn generic_pipe_buf_release(_pipe: *mut PipeInfo, buf: *mut PipeBuffer) {
    if !admit(Entry::GenericRelease) || !progress(Entry::GenericRelease) {
        return;
    }
    generic_release_inner(buf);
    complete(Entry::GenericRelease);
}

fn anon_release_inner(pipe: *mut PipeInfo, buf: *mut PipeBuffer) {
    // SAFETY: The caller transfers the live anonymous buffer page.
    let page = unsafe { (*buf).page };
    pipe_put_page(pipe, page);
}

/// Returns an anonymous pipe page to its pool or releases it.
///
/// # Safety
///
/// `pipe` and `buf` must obey the anonymous pipe-buffer callback contract.
#[export]
unsafe extern "C" fn anon_pipe_buf_release(pipe: *mut PipeInfo, buf: *mut PipeBuffer) {
    if !admit(Entry::AnonRelease) || !progress(Entry::AnonRelease) {
        return;
    }
    anon_release_inner(pipe, buf);
    complete(Entry::AnonRelease);
}

fn anon_try_steal_inner(pipe: *mut PipeInfo, buf: *mut PipeBuffer) -> bool {
    // SAFETY: The caller supplies a live anonymous buffer.
    let page = unsafe { (*buf).page };
    // SAFETY: The page reference is live.
    if unsafe { bindings::rust_helper_pipe_page_count(page) } != 1 {
        return false;
    }
    // SAFETY: A sole-owned page can be uncharged and locked for transfer.
    unsafe {
        bindings::rust_helper_pipe_memcg_uncharge_page(page);
        bindings::rust_helper_pipe_set_page_locked(page);
    }
    let _ = pipe;
    true
}

/// Transfers ownership of a uniquely owned anonymous pipe page.
///
/// # Safety
///
/// `pipe` and `buf` must obey the anonymous pipe-buffer callback contract.
#[export]
unsafe extern "C" fn anon_pipe_buf_try_steal(pipe: *mut PipeInfo, buf: *mut PipeBuffer) -> bool {
    if !admit(Entry::AnonTrySteal) || !progress(Entry::AnonTrySteal) {
        return false;
    }
    let ret = anon_try_steal_inner(pipe, buf);
    complete(Entry::AnonTrySteal);
    ret
}

/// Applies one accounting transition to a user's pipe-buffer count.
///
/// # Safety
///
/// `user` and both counts must satisfy the original accounting contract.
#[export]
unsafe extern "C" fn account_pipe_buffers(user: *mut User, old: c_ulong, new: c_ulong) -> c_ulong {
    if !admit(Entry::Account) || !progress(Entry::Account) {
        return 0;
    }
    let ret = raw_account(user, old, new);
    complete(Entry::Account);
    ret
}

/// Reports whether a user count exceeds the configured soft pipe limit.
///
/// # Safety
///
/// The caller supplies the current user count.
#[export]
unsafe extern "C" fn too_many_pipe_buffers_soft(user_bufs: c_ulong) -> bool {
    if !admit(Entry::SoftLimit) || !progress(Entry::SoftLimit) {
        return false;
    }
    let ret = too_many_soft(user_bufs);
    complete(Entry::SoftLimit);
    ret
}

/// Reports whether a user count exceeds the configured hard pipe limit.
///
/// # Safety
///
/// The caller supplies the current user count.
#[export]
unsafe extern "C" fn too_many_pipe_buffers_hard(user_bufs: c_ulong) -> bool {
    if !admit(Entry::HardLimit) || !progress(Entry::HardLimit) {
        return false;
    }
    let ret = too_many_hard(user_bufs);
    complete(Entry::HardLimit);
    ret
}

/// Reports whether the current task lacks both relevant capabilities.
///
/// # Safety
///
/// This function is called in task context.
#[export]
unsafe extern "C" fn pipe_is_unprivileged_user() -> bool {
    if !admit(Entry::Unprivileged) || !progress(Entry::Unprivileged) {
        return false;
    }
    let ret = is_unprivileged();
    complete(Entry::Unprivileged);
    ret
}

fn alloc_pipe_inner() -> *mut PipeInfo {
    // SAFETY: Acquisition of the current user reference is valid in task
    // context.
    let user = unsafe { bindings::rust_helper_pipe_current_user() };
    let mut pipe_bufs = PIPE_DEF_BUFFERS as c_ulong;
    // SAFETY: The retained limit is published with READ_ONCE.
    let max_size = unsafe { bindings::rust_helper_pipe_max_size() };

    let pipe = unsafe { bindings::rust_helper_pipe_alloc_info(GFP_KERNEL_ACCOUNT) };
    if pipe.is_null() {
        // SAFETY: This path owns the user reference acquired above.
        unsafe { bindings::rust_helper_pipe_put_user(user) };
        return pipe;
    }
    trace(TRACE_ALLOC_OBJECT);

    if pipe_bufs as usize * PAGE_SIZE > max_size as usize
        && !unsafe { bindings::rust_helper_pipe_can_overcommit() }
    {
        pipe_bufs = (max_size >> PAGE_SHIFT) as c_ulong;
    }

    let mut user_bufs = raw_account(user, 0, pipe_bufs);
    if too_many_soft(user_bufs) && is_unprivileged() {
        user_bufs = raw_account(user, pipe_bufs, PIPE_MIN_DEF_BUFFERS as c_ulong);
        pipe_bufs = PIPE_MIN_DEF_BUFFERS as c_ulong;
    }

    if too_many_hard(user_bufs) && is_unprivileged() {
        let _ = raw_account(user, pipe_bufs, 0);
        // SAFETY: The object was zeroed and not published; this path owns it.
        unsafe { bindings::rust_helper_pipe_free_info(pipe) };
        // SAFETY: This path owns the user reference acquired above.
        unsafe { bindings::rust_helper_pipe_put_user(user) };
        return ptr::null_mut();
    }

    let bufs =
        unsafe { bindings::rust_helper_pipe_alloc_bufs(pipe_bufs as c_uint, GFP_KERNEL_ACCOUNT) };
    if bufs.is_null() {
        let _ = raw_account(user, pipe_bufs, 0);
        // SAFETY: The unreferenced object owns only its allocation.
        unsafe { bindings::rust_helper_pipe_free_info(pipe) };
        // SAFETY: This path owns the user reference acquired above.
        unsafe { bindings::rust_helper_pipe_put_user(user) };
        return ptr::null_mut();
    }
    trace(TRACE_ALLOC_BUFS);

    // SAFETY: A zero-initialized, unpublished pipe is writable here.
    unsafe {
        bindings::rust_helper_pipe_init_rd_wait(pipe);
    }
    trace(TRACE_INIT_RD_WAIT);
    // SAFETY: A zero-initialized, unpublished pipe is writable here.
    unsafe {
        bindings::rust_helper_pipe_init_wr_wait(pipe);
    }
    trace(TRACE_INIT_WR_WAIT);
    // SAFETY: The pipe remains unpublished throughout initialization.
    unsafe {
        (*pipe).r_counter = 1;
        (*pipe).w_counter = 1;
        (*pipe).max_usage = pipe_bufs as c_uint;
        (*pipe).ring_size = pipe_bufs as c_uint;
        (*pipe).nr_accounted = pipe_bufs as c_uint;
        (*pipe).user = user;
        (*pipe).bufs = bufs;
        bindings::rust_helper_pipe_init_mutex(pipe);
    }
    trace(TRACE_INIT_MUTEX);
    pipe
}

/// Allocates and initializes a pipe under the retained quota policy.
///
/// # Safety
///
/// The caller must run in task context.
#[export]
unsafe extern "C" fn alloc_pipe_info() -> *mut PipeInfo {
    if !admit(Entry::Alloc) || !progress(Entry::Alloc) {
        return ptr::null_mut();
    }
    let pipe = alloc_pipe_inner();
    if !pipe.is_null() {
        complete(Entry::Alloc);
    } else {
        rollback(Entry::Alloc);
    }
    pipe
}

fn free_pipe_inner(pipe: *mut PipeInfo) {
    #[cfg(CONFIG_WATCH_QUEUE)]
    {
        // SAFETY: A live watchqueue pointer belongs to this pipe.
        let watch = unsafe { (*pipe).watch_queue };
        if !watch.is_null() {
            // SAFETY: The watchqueue is live until its dropped reference below.
            unsafe { bindings::watch_queue_clear(watch) };
        }
    }

    // SAFETY: The caller owns the pipe's final accounting record.
    let _ = raw_account(
        unsafe { (*pipe).user },
        unsafe { (*pipe).nr_accounted as c_ulong },
        0,
    );
    // SAFETY: This final path owns the pipe's user reference.
    unsafe { bindings::rust_helper_pipe_put_user((*pipe).user) };

    // SAFETY: The caller owns the final pipe ring.
    let ring_size = unsafe { (*pipe).ring_size };
    let mut index = 0;
    while index < ring_size {
        // SAFETY: `index` is within the retained ring allocation.
        let buf = unsafe { (*pipe).bufs.add(index as usize) };
        // SAFETY: The caller owns every still-published ring buffer.
        if unsafe { !(*buf).ops.is_null() } {
            release_buffer(pipe, buf);
        }
        index += 1;
    }

    #[cfg(CONFIG_WATCH_QUEUE)]
    {
        // SAFETY: The pipe owns the remaining watchqueue reference.
        let watch = unsafe { (*pipe).watch_queue };
        if !watch.is_null() {
            // SAFETY: This path transfers the final pipe-owned reference.
            unsafe { bindings::put_watch_queue(watch) };
        }
    }

    // SAFETY: The caller owns all retained pages in the fixed pool.
    let count = unsafe { (*pipe).prealloc.count };
    let mut index = 0;
    while index < count {
        // SAFETY: `index` is within the retained pool bound.
        let page = unsafe { (*pipe).prealloc.pages[index as usize] };
        raw_put_page(page);
        index += 1;
    }

    // SAFETY: The caller owns the final ring and pipe allocations.
    unsafe {
        bindings::rust_helper_pipe_free_bufs((*pipe).bufs);
        bindings::rust_helper_pipe_free_info(pipe);
    }
}

/// Releases every buffer, page, watchqueue, account, and owner reference.
///
/// # Safety
///
/// `pipe` must be the final live owner satisfying `free_pipe_info()`.
#[export]
unsafe extern "C" fn free_pipe_info(pipe: *mut PipeInfo) {
    if !admit(Entry::Free) || !progress(Entry::Free) {
        return;
    }
    free_pipe_inner(pipe);
    complete(Entry::Free);
}

/// Rounds a requested pipe size to the retained minimum and power of two.
#[export]
extern "C" fn round_pipe_size(size: c_uint) -> c_uint {
    if !admit(Entry::Round) || !progress(Entry::Round) {
        return 0;
    }
    let ret = round_size(size);
    complete(Entry::Round);
    ret
}

fn resize_ring_inner(pipe: *mut PipeInfo, nr_slots: c_uint) -> c_int {
    #[cfg(not(CONFIG_64BIT))]
    if nr_slots > bindings::pipe_index_t::MAX {
        return EINVAL;
    }

    let bufs = unsafe { bindings::rust_helper_pipe_alloc_bufs(nr_slots, RING_GFP) };
    trace(TRACE_RING_ALLOC);
    if bufs.is_null() {
        return ENOMEM;
    }

    // SAFETY: The rd_wait spinlock is the original ring publication lock.
    unsafe { bindings::rust_helper_pipe_lock_rd_wait(pipe) };
    trace(TRACE_RING_LOCK);
    // SAFETY: The caller holds the ring lock.
    let mask = unsafe { (*pipe).ring_size - 1 };
    let head = pipe_head(pipe);
    let tail = pipe_tail(pipe);
    let usage = pipe_usage(head, tail);
    if nr_slots < usage {
        // SAFETY: This path holds the ring lock and a temporary allocation.
        unsafe { bindings::rust_helper_pipe_unlock_rd_wait(pipe) };
        // SAFETY: The temporary ring was not published.
        unsafe { bindings::rust_helper_pipe_free_bufs(bufs) };
        return EBUSY;
    }

    if usage != 0 {
        // SAFETY: The retained ring and the temporary ring are live arrays.
        unsafe {
            let old = (*pipe).bufs;
            let h = head & mask;
            let t = tail & mask;
            if h > t {
                ptr::copy_nonoverlapping(old.add(t as usize), bufs, usage as usize);
            } else {
                let tail_size = (*pipe).ring_size - t;
                if h != 0 {
                    ptr::copy_nonoverlapping(old, bufs.add(tail_size as usize), h as usize);
                }
                ptr::copy_nonoverlapping(old.add(t as usize), bufs, tail_size as usize);
            }
        }
    }
    trace(TRACE_RING_COPY);

    // SAFETY: The caller holds the ring lock, copied every occupied slot, and
    // owns the old ring allocation.
    unsafe {
        let old = (*pipe).bufs;
        bindings::rust_helper_pipe_free_bufs(old);
        (*pipe).bufs = bufs;
        (*pipe).ring_size = nr_slots;
        if (*pipe).max_usage > nr_slots {
            (*pipe).max_usage = nr_slots;
        }
        pipe_set_tail(pipe, 0);
        pipe_set_head(pipe, usage);
        if !has_watch_queue(pipe) {
            (*pipe).max_usage = nr_slots;
            (*pipe).nr_accounted = nr_slots;
        }
    }
    trace(TRACE_RING_PUBLISH);

    // SAFETY: This path owns the ring lock acquired above.
    unsafe { bindings::rust_helper_pipe_unlock_rd_wait(pipe) };
    trace(TRACE_RING_UNLOCK);

    // SAFETY: The pipe remains live while its owner holds it.
    unsafe {
        bindings::__wake_up(
            ptr::addr_of_mut!((*pipe).wr_wait),
            bindings::TASK_INTERRUPTIBLE,
            1,
            ptr::null_mut(),
        );
    }
    trace(TRACE_RING_WAKE);
    0
}

/// Resizes the pipe ring while preserving the occupied wrapped buffers.
///
/// # Safety
///
/// `pipe` must be a live, mutex-serialized pipe satisfying the original
/// `pipe_resize_ring()` contract.
#[export]
unsafe extern "C" fn pipe_resize_ring(pipe: *mut PipeInfo, nr_slots: c_uint) -> c_int {
    if !admit(Entry::Resize) || !progress(Entry::Resize) {
        return ENOMEM;
    }
    let ret = resize_ring_inner(pipe, nr_slots);
    if ret == 0 {
        complete(Entry::Resize);
    } else {
        rollback(Entry::Resize);
    }
    ret
}

fn get_pipe_info_inner(file: *mut File, for_splice: bool) -> *mut PipeInfo {
    // SAFETY: The caller supplies a live file.
    let pipe = unsafe { (*file).private_data.cast::<PipeInfo>() };
    if pipe.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies a live file.
    if !unsafe { bindings::rust_helper_pipe_file_is_pipe(file) } {
        return ptr::null_mut();
    }
    if for_splice && has_watch_queue(pipe) {
        return ptr::null_mut();
    }
    pipe
}

/// Retrieves a pipe from a live pipe file according to retained file identity.
///
/// # Safety
///
/// `file` must satisfy the original `get_pipe_info()` contract.
#[export]
unsafe extern "C" fn get_pipe_info(file: *mut File, for_splice: bool) -> *mut PipeInfo {
    if !admit(Entry::GetInfo) || !progress(Entry::GetInfo) {
        return ptr::null_mut();
    }
    let ret = get_pipe_info_inner(file, for_splice);
    complete(Entry::GetInfo);
    ret
}

fn pipe_set_size_inner(pipe: *mut PipeInfo, arg: c_uint) -> c_long {
    if has_watch_queue(pipe) {
        return EBUSY as c_long;
    }

    let size = round_size(arg);
    let nr_slots = size >> PAGE_SHIFT;
    if nr_slots == 0 {
        return EINVAL as c_long;
    }

    // SAFETY: The caller holds the pipe mutex and a live pipe/user.
    let old_max = unsafe { (*pipe).max_usage };
    // SAFETY: The retained maximum size is READ_ONCE.
    let max_size = unsafe { bindings::rust_helper_pipe_max_size() };
    if nr_slots > old_max
        && size > max_size
        && !unsafe { bindings::rust_helper_pipe_can_overcommit() }
    {
        return EPERM as c_long;
    }

    // SAFETY: The caller holds a live pipe and its user reference.
    let user = unsafe { (*pipe).user };
    // SAFETY: The caller holds the pipe mutex and original accounting state.
    let old_accounted = unsafe { (*pipe).nr_accounted };
    let user_bufs = raw_account(user, old_accounted as c_ulong, nr_slots as c_ulong);

    if nr_slots > old_max
        && (too_many_hard(user_bufs) || too_many_soft(user_bufs))
        && is_unprivileged()
    {
        let _ = raw_account(user, nr_slots as c_ulong, old_accounted as c_ulong);
        return EPERM as c_long;
    }

    let ret = resize_ring_inner(pipe, nr_slots);
    if ret < 0 {
        let _ = raw_account(user, nr_slots as c_ulong, old_accounted as c_ulong);
        return ret as c_long;
    }

    // SAFETY: The caller holds the pipe mutex after successful publication.
    unsafe { (*pipe).max_usage as c_long * PAGE_SIZE as c_long }
}

/// Applies `F_SETPIPE_SZ` and `F_GETPIPE_SZ` to a live pipe file.
///
/// # Safety
///
/// `file` must lawful for the original `pipe_fcntl()` contract.
#[export]
unsafe extern "C" fn pipe_fcntl(file: *mut File, cmd: c_uint, arg: c_uint) -> c_long {
    if !admit(Entry::Fcntl) || !progress(Entry::Fcntl) {
        return ENOMEM as c_long;
    }
    let pipe = get_pipe_info_inner(file, false);
    if pipe.is_null() {
        rollback(Entry::Fcntl);
        return EBADF as c_long;
    }

    // SAFETY: The pipe is live and protected by its normal mutex.
    unsafe { bindings::mutex_lock(ptr::addr_of_mut!((*pipe).mutex)) };
    let ret = match cmd {
        bindings::F_SETPIPE_SZ => pipe_set_size_inner(pipe, arg),
        bindings::F_GETPIPE_SZ => {
            // SAFETY: The caller holds the pipe mutex.
            unsafe { (*pipe).max_usage as c_long * PAGE_SIZE as c_long }
        }
        _ => EINVAL as c_long,
    };
    // SAFETY: This path acquired the pipe mutex above.
    unsafe { bindings::mutex_unlock(ptr::addr_of_mut!((*pipe).mutex)) };
    complete(Entry::Fcntl);
    ret
}

/// Resets all KUnit controls and observations.
#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    for trace_entry in &TRACE_LOG {
        trace_entry.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_count(entry: u32, stage: u32) -> u32 {
    if entry < ENTRY_OFFSET || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - ENTRY_OFFSET as usize) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

#[cfg(CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pipe_buffer_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
