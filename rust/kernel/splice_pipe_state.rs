// SPDX-License-Identifier: GPL-2.0-only

//! Native splice, pipe-buffer, and direct-I/O transition state.
//!
//! Rust directly defines pipe-buffer publication, copied and direct splice
//! reads, actor progress, vectored pipe writes, VFS routing, and tee
//! duplication. C retains pipe and splice layouts, wait and lock primitives,
//! page allocation, file callbacks, signal delivery, fsnotify, and the
//! complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use crate::str::CStrExt;
use core::cmp::min;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type File = bindings::file;
type IovIter = bindings::iov_iter;
type Kiocb = bindings::kiocb;
type PipeBuffer = bindings::pipe_buffer;
type PipeInfo = bindings::pipe_inode_info;
type SpliceActor = bindings::splice_actor;
type SpliceDesc = bindings::splice_desc;
type SpliceDirectActor = bindings::splice_direct_actor;
type SplicePipeDesc = bindings::splice_pipe_desc;

const ITER_DEST: u32 = bindings::ITER_DEST;
const ITER_SOURCE: u32 = bindings::ITER_SOURCE;
const O_APPEND: u32 = bindings::O_APPEND;
const O_NONBLOCK: u32 = bindings::O_NONBLOCK;
const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const PAGE_SIZE: usize = bindings::PAGE_SIZE;
const PIPE_BUF_FLAG_CAN_MERGE: u32 = bindings::PIPE_BUF_FLAG_CAN_MERGE;
const PIPE_BUF_FLAG_GIFT: u32 = bindings::PIPE_BUF_FLAG_GIFT;
const SPLICE_F_MORE: u32 = bindings::SPLICE_F_MORE;
const SPLICE_F_NONBLOCK: u32 = bindings::SPLICE_F_NONBLOCK;

const READ: c_int = bindings::READ as c_int;
const WRITE: c_int = bindings::WRITE as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    CopyEntry = 0,
    CopyUsage = 1,
    CopyAlloc = 2,
    CopyPages = 3,
    CopyRead = 4,
    CopyRelease = 5,
    CopyPublish = 6,
    ToPipeEntry = 7,
    ToPipeReaders = 8,
    ToPipeInsert = 9,
    ToPipeRelease = 10,
    AddEntry = 11,
    AddReaders = 12,
    AddFull = 13,
    AddPublish = 14,
    NextEntry = 15,
    NextSignal = 16,
    NextEof = 17,
    NextNonblock = 18,
    NextWake = 19,
    FeedConfirm = 20,
    FeedActor = 21,
    FeedRelease = 22,
    FeedComplete = 23,
    FromEntry = 24,
    FromNext = 25,
    FromFeed = 26,
    FromEnd = 27,
    IterEntry = 28,
    IterAlloc = 29,
    IterNext = 30,
    IterRebuild = 31,
    IterWrite = 32,
    IterConsume = 33,
    IterEnd = 34,
    VfsEntry = 35,
    VfsVerify = 36,
    ReadEntry = 37,
    ReadCopy = 38,
    ReadDispatch = 39,
    DirectEntry = 40,
    DirectSeek = 41,
    DirectPipe = 42,
    DirectRead = 43,
    DirectActor = 44,
    DirectEof = 45,
    DirectRelease = 46,
    DirectDone = 47,
    WrapEntry = 48,
    WrapMode = 49,
    WrapAppend = 50,
    WrapUpdate = 51,
    RangeEntry = 52,
    RangeLock = 53,
    DoSpliceEntry = 54,
    DoSpliceMode = 55,
    DoSpliceDual = 56,
    DoSplicePipeOut = 57,
    DoSplicePipeIn = 58,
    DoSpliceNotify = 59,
    TeeEntry = 60,
    TeeMode = 61,
    TeePrep = 62,
    TeeLink = 63,
    TeeNotify = 64,
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 65] = [
    Stage::CopyEntry,
    Stage::CopyUsage,
    Stage::CopyAlloc,
    Stage::CopyPages,
    Stage::CopyRead,
    Stage::CopyRelease,
    Stage::CopyPublish,
    Stage::ToPipeEntry,
    Stage::ToPipeReaders,
    Stage::ToPipeInsert,
    Stage::ToPipeRelease,
    Stage::AddEntry,
    Stage::AddReaders,
    Stage::AddFull,
    Stage::AddPublish,
    Stage::NextEntry,
    Stage::NextSignal,
    Stage::NextEof,
    Stage::NextNonblock,
    Stage::NextWake,
    Stage::FeedConfirm,
    Stage::FeedActor,
    Stage::FeedRelease,
    Stage::FeedComplete,
    Stage::FromEntry,
    Stage::FromNext,
    Stage::FromFeed,
    Stage::FromEnd,
    Stage::IterEntry,
    Stage::IterAlloc,
    Stage::IterNext,
    Stage::IterRebuild,
    Stage::IterWrite,
    Stage::IterConsume,
    Stage::IterEnd,
    Stage::VfsEntry,
    Stage::VfsVerify,
    Stage::ReadEntry,
    Stage::ReadCopy,
    Stage::ReadDispatch,
    Stage::DirectEntry,
    Stage::DirectSeek,
    Stage::DirectPipe,
    Stage::DirectRead,
    Stage::DirectActor,
    Stage::DirectEof,
    Stage::DirectRelease,
    Stage::DirectDone,
    Stage::WrapEntry,
    Stage::WrapMode,
    Stage::WrapAppend,
    Stage::WrapUpdate,
    Stage::RangeEntry,
    Stage::RangeLock,
    Stage::DoSpliceEntry,
    Stage::DoSpliceMode,
    Stage::DoSpliceDual,
    Stage::DoSplicePipeOut,
    Stage::DoSplicePipeIn,
    Stage::DoSpliceNotify,
    Stage::TeeEntry,
    Stage::TeeMode,
    Stage::TeePrep,
    Stage::TeeLink,
    Stage::TeeNotify,
];

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 65;
#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
fn injected_error() -> c_int {
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
fn error(error: u32) -> c_int {
    -(error as c_int)
}

#[inline]
fn maybe_fail(_stage: Stage) -> Option<c_int> {
    #[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
    if fail_requested(_stage) {
        return Some(injected_error());
    }
    None
}

#[inline]
fn pipe_head(pipe: *mut PipeInfo) -> c_uint {
    // SAFETY: The caller guarantees a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_head(pipe) }
}

#[inline]
fn pipe_tail(pipe: *mut PipeInfo) -> c_uint {
    // SAFETY: The caller guarantees a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_tail(pipe) }
}

#[inline]
fn pipe_set_head(pipe: *mut PipeInfo, head: c_uint) {
    // SAFETY: The caller guarantees a live pipe and updates occupancy under
    // its normal serialization.
    unsafe { bindings::rust_helper_splice_pipe_set_head(pipe, head) };
}

#[inline]
fn pipe_set_tail(pipe: *mut PipeInfo, tail: c_uint) {
    // SAFETY: The caller guarantees a live pipe and updates occupancy under
    // its normal serialization.
    unsafe { bindings::rust_helper_splice_pipe_set_tail(pipe, tail) };
}

#[inline]
fn pipe_slot(pipe: *mut PipeInfo, slot: c_uint) -> *mut PipeBuffer {
    // SAFETY: The caller supplies a valid slot index for a live pipe.
    unsafe { bindings::rust_helper_splice_pipe_buffer(pipe, slot) }
}

#[inline]
fn pipe_empty(head: c_uint, tail: c_uint) -> bool {
    head.wrapping_sub(tail) == 0
}

#[inline]
fn pipe_usage(head: c_uint, tail: c_uint) -> c_uint {
    head.wrapping_sub(tail)
}

#[inline]
fn pipe_full(head: c_uint, tail: c_uint, limit: c_uint) -> bool {
    pipe_usage(head, tail) >= limit
}

#[inline]
fn neg(error: u32) -> c_int {
    -(error as c_int)
}

#[inline]
fn neg_isize(error: u32) -> isize {
    -(error as isize)
}

fn call_actor(
    actor: SpliceActor,
    pipe: *mut PipeInfo,
    buf: *mut PipeBuffer,
    sd: *mut SpliceDesc,
) -> c_int {
    // SAFETY: The caller supplies the actor and its documented context.
    unsafe { bindings::rust_helper_splice_call_actor(actor, pipe, buf, sd) }
}

fn call_direct_actor(actor: SpliceDirectActor, pipe: *mut PipeInfo, sd: *mut SpliceDesc) -> c_int {
    // SAFETY: The caller supplies the direct actor and its documented context.
    unsafe { bindings::rust_helper_splice_call_direct_actor(actor, pipe, sd) }
}

fn release_buffer(pipe: *mut PipeInfo, buf: *mut PipeBuffer) {
    // SAFETY: The caller transfers ownership of one live pipe buffer.
    unsafe { bindings::rust_helper_splice_pipe_buf_release(pipe, buf) };
}

/// Publishes a page description array into a pipe.
///
/// # Safety
///
/// `pipe` and `spd` must remain live for the call. Each page description and
/// release callback must follow the original `splice_to_pipe()` contract.
#[export]
unsafe extern "C" fn splice_to_pipe(pipe: *mut PipeInfo, spd: *mut SplicePipeDesc) -> isize {
    record(Stage::ToPipeEntry);
    // SAFETY: The caller supplies a live pipe descriptor.
    let spd_pages = unsafe { (*spd).nr_pages };
    let tail = pipe_tail(pipe);
    let mut head = pipe_head(pipe);
    let mut ret = 0isize;
    let mut page_nr = 0usize;

    if spd_pages == 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live pipe descriptor.
    if unsafe { (*pipe).readers } == 0 {
        record(Stage::ToPipeReaders);
        // SAFETY: This helper delivers SIGPIPE to the current task.
        unsafe { bindings::rust_helper_splice_send_sigpipe() };
        ret = neg_isize(bindings::EPIPE);
        record(Stage::ToPipeRelease);
        // SAFETY: The release callback owns every still-unpublished entry.
        unsafe {
            while page_nr < spd_pages as usize {
                bindings::rust_helper_splice_release_spd(spd, page_nr as c_uint);
                page_nr += 1;
            }
        }
        return ret;
    }

    // SAFETY: The caller supplies a live pipe descriptor.
    let max_usage = unsafe { (*pipe).max_usage };
    while !pipe_full(head, tail, max_usage) {
        record(Stage::ToPipeInsert);
        let buf = pipe_slot(pipe, head);
        // SAFETY: The published entry and the ring slot are valid.
        unsafe {
            (*buf).page = *(*spd).pages.add(page_nr);
            let partial = (*spd).partial.add(page_nr);
            (*buf).offset = (*partial).offset;
            (*buf).len = (*partial).len;
            (*buf).private = (*partial).private;
            (*buf).ops = (*spd).ops;
            (*buf).flags = 0;
            ret += (*buf).len as isize;
        }
        head = head.wrapping_add(1);
        pipe_set_head(pipe, head);
        page_nr += 1;
        // SAFETY: A positive page count guarantees one remaining entry.
        unsafe {
            (*spd).nr_pages -= 1;
            if (*spd).nr_pages == 0 {
                break;
            }
        }
    }

    if ret == 0 {
        ret = neg_isize(bindings::EAGAIN);
    }

    record(Stage::ToPipeRelease);
    // SAFETY: Every page not published remains owned by the descriptor.
    unsafe {
        while page_nr < spd_pages as usize {
            bindings::rust_helper_splice_release_spd(spd, page_nr as c_uint);
            page_nr += 1;
        }
    }
    ret
}

/// Adds one prepared pipe buffer to a pipe.
///
/// # Safety
///
/// `pipe` and `buf` must remain live for the call. Ownership of `buf` is
/// transferred to the pipe on success or released on failure.
#[export]
unsafe extern "C" fn add_to_pipe(pipe: *mut PipeInfo, buf: *mut PipeBuffer) -> isize {
    record(Stage::AddEntry);
    let head = pipe_head(pipe);
    let tail = pipe_tail(pipe);

    // SAFETY: The caller supplies live pipe storage.
    if unsafe { (*pipe).readers } == 0 {
        record(Stage::AddReaders);
        // SAFETY: This helper delivers SIGPIPE to the current task.
        unsafe { bindings::rust_helper_splice_send_sigpipe() };
        release_buffer(pipe, buf);
        return neg_isize(bindings::EPIPE);
    }

    // SAFETY: The caller supplies live pipe storage.
    let max_usage = unsafe { (*pipe).max_usage };
    if pipe_full(head, tail, max_usage) {
        record(Stage::AddFull);
        release_buffer(pipe, buf);
        return neg_isize(bindings::EAGAIN);
    }

    record(Stage::AddPublish);
    let slot = pipe_slot(pipe, head);
    // SAFETY: The destination slot is valid and the source owns one buffer.
    unsafe {
        *slot = *buf;
        pipe_set_head(pipe, head.wrapping_add(1));
        (*buf).len as isize
    }
}

/// Copies a file read into newly allocated pipe pages.
///
/// # Safety
///
/// All pointers must obey the original `copy_splice_read()` contract. The pipe
/// lock must serialize use of `pipe`.
#[export]
unsafe extern "C" fn copy_splice_read(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    pipe: *mut PipeInfo,
    len: usize,
    _flags: c_uint,
) -> isize {
    record(Stage::CopyEntry);
    record(Stage::CopyUsage);
    let used = pipe_usage(pipe_head(pipe), pipe_tail(pipe));
    // SAFETY: The caller supplies a live locked pipe.
    let capacity = unsafe { (*pipe).max_usage.saturating_sub(used) } as usize;
    let mut len = min(len, capacity.saturating_mul(PAGE_SIZE));
    if len == 0 {
        return 0;
    }
    let npages = len.div_ceil(PAGE_SIZE);

    record(Stage::CopyAlloc);
    if let Some(error) = maybe_fail(Stage::CopyAlloc) {
        return error as isize;
    }
    // SAFETY: The allocation helper returns a live array with `npages` entries.
    let bvec = unsafe { bindings::rust_helper_splice_alloc_bvec(npages as c_uint) };
    // SAFETY: The allocation helper returns a live array with `npages` entries.
    let pages = unsafe { bindings::rust_helper_splice_alloc_pages(npages as c_uint) };
    if bvec.is_null() || pages.is_null() {
        if !bvec.is_null() {
            // SAFETY: This allocation came from the matching helper.
            unsafe { bindings::rust_helper_splice_free(bvec.cast()) };
        }
        if !pages.is_null() {
            // SAFETY: This allocation came from the matching helper.
            unsafe { bindings::rust_helper_splice_free(pages.cast()) };
        }
        return neg_isize(bindings::ENOMEM);
    }

    record(Stage::CopyPages);
    // SAFETY: The helper fills at most `npages` entries in the live page array.
    let allocated =
        unsafe { bindings::rust_helper_splice_alloc_bulk_pages(pages, npages as c_uint) };
    if allocated == 0 {
        // SAFETY: Both arrays came from matching allocation helpers.
        unsafe {
            bindings::rust_helper_splice_free(pages.cast());
            bindings::rust_helper_splice_free(bvec.cast());
        }
        return neg_isize(bindings::ENOMEM);
    }

    let allocated = allocated as usize;
    len = min(len, allocated.saturating_mul(PAGE_SIZE));
    let mut remain = len;
    for index in 0..allocated {
        let chunk = min(PAGE_SIZE, remain);
        // SAFETY: The page and bio-vector arrays have `allocated` entries.
        unsafe {
            bindings::rust_helper_splice_bvec_set_page(
                bvec.add(index),
                *pages.add(index),
                chunk,
                0,
            );
        }
        remain -= chunk;
    }

    record(Stage::CopyRead);
    let mut iter = MaybeUninit::<IovIter>::uninit();
    // SAFETY: The vector and its pages remain live through the synchronous
    // read callback.
    unsafe {
        bindings::iov_iter_bvec(
            iter.as_mut_ptr(),
            ITER_DEST,
            bvec,
            allocated as c_ulong,
            len,
        )
    };
    let mut kiocb = MaybeUninit::<Kiocb>::uninit();
    // SAFETY: The helper initializes synchronous kiocb storage.
    unsafe {
        bindings::rust_helper_splice_init_sync_kiocb(kiocb.as_mut_ptr(), input);
        (*kiocb.as_mut_ptr()).ki_pos = *ppos;
    }
    // SAFETY: The caller supplies a file with a live `read_iter` callback.
    let mut ret = unsafe {
        bindings::rust_helper_splice_call_read_iter(input, kiocb.as_mut_ptr(), iter.as_mut_ptr())
    };

    let keep = if ret > 0 {
        let keep = (ret as usize).div_ceil(PAGE_SIZE);
        // SAFETY: A positive read advanced the synchronous position.
        unsafe { *ppos = (*kiocb.as_ptr()).ki_pos };
        keep
    } else {
        0
    };

    if ret == neg_isize(bindings::EFAULT) {
        ret = neg_isize(bindings::EAGAIN);
    }

    record(Stage::CopyRelease);
    if keep < allocated {
        // SAFETY: The unused tail belongs to the page array allocation.
        unsafe {
            bindings::rust_helper_splice_release_pages(
                pages.add(keep),
                (allocated - keep) as c_uint,
            )
        };
    }

    record(Stage::CopyPublish);
    let mut pipe_remain = if ret > 0 { ret as usize } else { 0 };
    for index in 0..keep {
        let chunk = min(PAGE_SIZE, pipe_remain);
        let head = pipe_head(pipe);
        let slot = pipe_slot(pipe, head);
        // SAFETY: The retained page ownership and ring slot are valid.
        unsafe {
            (*slot) = PipeBuffer {
                page: *pages.add(index),
                offset: 0,
                len: chunk as c_uint,
                ops: bindings::rust_helper_splice_default_pipe_ops(),
                flags: 0,
                private: 0,
            };
            pipe_set_head(pipe, head.wrapping_add(1));
        }
        pipe_remain -= chunk;
    }

    // SAFETY: Both pointer arrays came from matching allocation helpers. The
    // page references now belong to the pipe buffers.
    unsafe {
        bindings::rust_helper_splice_free(pages.cast());
        bindings::rust_helper_splice_free(bvec.cast());
    }
    ret
}

fn splice_from_pipe_next(pipe: *mut PipeInfo, sd: *mut SpliceDesc) -> c_int {
    record(Stage::NextEntry);
    // SAFETY: This helper checks the current task's pending signals.
    if unsafe { bindings::rust_helper_splice_signal_pending() } {
        record(Stage::NextSignal);
        return neg(bindings::ERESTARTSYS);
    }

    loop {
        while pipe_empty(pipe_head(pipe), pipe_tail(pipe)) {
            // SAFETY: The caller holds the pipe lock while waiting.
            if unsafe { (*pipe).writers } == 0 {
                record(Stage::NextEof);
                return 0;
            }
            // SAFETY: The caller supplies live splice state.
            if unsafe { (*sd).num_spliced != 0 } {
                record(Stage::NextEof);
                return 0;
            }
            // SAFETY: The caller supplies live splice state.
            if unsafe { (*sd).flags } & SPLICE_F_NONBLOCK != 0 {
                record(Stage::NextNonblock);
                return neg(bindings::EAGAIN);
            }
            // SAFETY: This helper checks the current task's pending signals.
            if unsafe { bindings::rust_helper_splice_signal_pending() } {
                record(Stage::NextSignal);
                return neg(bindings::ERESTARTSYS);
            }
            // SAFETY: The caller supplies live splice state.
            if unsafe { (*sd).need_wakeup } {
                record(Stage::NextWake);
                // SAFETY: The helper wakes the live pipe writers.
                unsafe {
                    bindings::rust_helper_splice_wakeup_writers(pipe);
                    (*sd).need_wakeup = false;
                }
            }
            // SAFETY: The helper releases and reacquires the live pipe lock.
            unsafe { bindings::pipe_wait_readable(pipe) };
        }

        let tail = pipe_tail(pipe);
        let buf = pipe_slot(pipe, tail);
        // SAFETY: A non-empty pipe guarantees a live tail slot.
        if unsafe { (*buf).len } != 0 {
            return 1;
        }
        release_buffer(pipe, buf);
        pipe_set_tail(pipe, tail.wrapping_add(1));
    }
}

fn splice_from_pipe_feed(pipe: *mut PipeInfo, sd: *mut SpliceDesc, actor: SpliceActor) -> c_int {
    let head = pipe_head(pipe);
    let mut tail = pipe_tail(pipe);

    while !pipe_empty(head, tail) {
        let buf = pipe_slot(pipe, tail);
        // SAFETY: The caller supplies live pipe and splice state.
        unsafe {
            (*sd).len = min((*buf).len, (*sd).total_len as c_uint);
        }
        record(Stage::FeedConfirm);
        // SAFETY: The helper validates the live pipe buffer.
        let mut ret = unsafe { bindings::rust_helper_splice_pipe_buf_confirm(pipe, buf) };
        if ret != 0 {
            if ret == neg(bindings::ENODATA) {
                ret = 0;
            }
            return ret;
        }

        record(Stage::FeedActor);
        ret = call_actor(actor, pipe, buf, sd);
        if ret <= 0 {
            return ret;
        }

        // SAFETY: The actor returned a prefix within the published length.
        unsafe {
            (*buf).offset = (*buf).offset.wrapping_add(ret as c_uint);
            (*buf).len -= ret as c_uint;
            (*sd).num_spliced += ret as usize;
            (*sd).len -= ret as c_uint;
            (*sd).pos += bindings::loff_t::from(ret);
            (*sd).total_len -= ret as usize;
        }

        // SAFETY: The actor consumed a prefix of the live published buffer.
        if unsafe { (*buf).len } == 0 {
            record(Stage::FeedRelease);
            release_buffer(pipe, buf);
            tail = tail.wrapping_add(1);
            pipe_set_tail(pipe, tail);
            // SAFETY: The caller supplies live pipe state under its lock.
            if unsafe { (*pipe).files } != 0 {
                // SAFETY: The caller supplies live splice state.
                unsafe { (*sd).need_wakeup = true };
            }
        }

        // SAFETY: The caller supplies live splice state.
        if unsafe { (*sd).total_len } == 0 {
            record(Stage::FeedComplete);
            return 0;
        }
    }
    1
}

/// Advances pipe buffers through a destination actor.
///
/// # Safety
///
/// The caller must hold the pipe lock and satisfy the original
/// `__splice_from_pipe()` actor contract.
#[export]
unsafe extern "C" fn __splice_from_pipe(
    pipe: *mut PipeInfo,
    sd: *mut SpliceDesc,
    actor: SpliceActor,
) -> isize {
    record(Stage::FromEntry);
    // SAFETY: The caller supplies live splice state.
    unsafe {
        (*sd).num_spliced = 0;
        (*sd).need_wakeup = false;
    }

    let mut ret;
    loop {
        // SAFETY: The helper preserves scheduler progress in the actor loop.
        unsafe { bindings::rust_helper_splice_cond_resched() };
        record(Stage::FromNext);
        ret = splice_from_pipe_next(pipe, sd);
        if ret > 0 {
            record(Stage::FromFeed);
            ret = splice_from_pipe_feed(pipe, sd, actor);
        }
        if ret <= 0 {
            break;
        }
    }

    record(Stage::FromEnd);
    // SAFETY: Wakeup is required after the caller observed a drained buffer.
    if unsafe { (*sd).need_wakeup } {
        // SAFETY: The helper wakes the live writer side.
        unsafe { bindings::rust_helper_splice_wakeup_writers(pipe) };
    }

    // SAFETY: The caller supplies live splice state.
    let spliced = unsafe { (*sd).num_spliced };
    if spliced != 0 {
        spliced as isize
    } else {
        ret as isize
    }
}

/// Writes pipe buffers to a file through its vectored write callback.
///
/// # Safety
///
/// The caller must satisfy the original `iter_file_splice_write()` locking
/// and file-callback contract.
#[export]
unsafe extern "C" fn iter_file_splice_write(
    pipe: *mut PipeInfo,
    output: *mut File,
    ppos: *mut bindings::loff_t,
    len: usize,
    flags: c_uint,
) -> isize {
    record(Stage::IterEntry);
    // SAFETY: The caller supplies a live output file.
    if !unsafe { bindings::rust_helper_splice_file_has_write_iter(output) } {
        return neg_isize(bindings::EINVAL);
    }

    let mut desc = SpliceDesc {
        total_len: len,
        flags,
        // SAFETY: The caller supplies a live input offset.
        pos: unsafe { *ppos },
        ..Default::default()
    };
    desc.u.file = output;

    // SAFETY: The caller supplies a live pipe.
    let mut nbufs = unsafe { (*pipe).max_usage };
    record(Stage::IterAlloc);
    if let Some(error) = maybe_fail(Stage::IterAlloc) {
        return error as isize;
    }
    // SAFETY: The allocation helper returns a live array with `nbufs` entries.
    let mut array = unsafe { bindings::rust_helper_splice_alloc_bvec(nbufs) };
    if array.is_null() {
        return neg_isize(bindings::ENOMEM);
    }

    // SAFETY: The caller serializes pipe ring access with this lock.
    unsafe { bindings::pipe_lock(pipe) };
    desc.num_spliced = 0;
    desc.need_wakeup = false;

    let mut ret = 0isize;
    while desc.total_len != 0 {
        record(Stage::IterNext);
        ret = splice_from_pipe_next(pipe, &mut desc) as isize;
        if ret <= 0 {
            break;
        }

        // SAFETY: The caller supplies a live pipe.
        let max_usage = unsafe { (*pipe).max_usage };
        if nbufs < max_usage {
            record(Stage::IterRebuild);
            // SAFETY: The old vector came from the matching helper.
            unsafe { bindings::rust_helper_splice_free(array.cast()) };
            nbufs = max_usage;
            // SAFETY: The allocation helper returns a live vector for `nbufs`.
            array = unsafe { bindings::rust_helper_splice_alloc_bvec(nbufs) };
            if array.is_null() {
                ret = neg_isize(bindings::ENOMEM);
                break;
            }
        }

        let head = pipe_head(pipe);
        let mut tail = pipe_tail(pipe);
        let mut left = desc.total_len;
        let mut count = 0usize;
        while !pipe_empty(head, tail) && left != 0 && count < nbufs as usize {
            let buf = pipe_slot(pipe, tail);
            // SAFETY: The ring walk stays within the published head.
            let mut this_len = unsafe { (*buf).len } as usize;
            if this_len == 0 {
                tail = tail.wrapping_add(1);
                continue;
            }
            this_len = min(this_len, left);

            // SAFETY: The helper validates this live buffer.
            ret = unsafe { bindings::rust_helper_splice_pipe_buf_confirm(pipe, buf) } as isize;
            if ret != 0 {
                if ret == neg_isize(bindings::ENODATA) {
                    ret = 0;
                }
                break;
            }
            // SAFETY: The bvec array and source page are live.
            unsafe {
                bindings::rust_helper_splice_bvec_set_page(
                    array.add(count),
                    (*buf).page,
                    this_len,
                    (*buf).offset as usize,
                );
            }
            left -= this_len;
            count += 1;
            tail = tail.wrapping_add(1);
        }
        if ret < 0 {
            break;
        }
        if count == 0 {
            break;
        }

        record(Stage::IterWrite);
        let mut iter = MaybeUninit::<IovIter>::uninit();
        // SAFETY: The vector describes live pipe pages for this synchronous
        // callback.
        unsafe {
            bindings::iov_iter_bvec(
                iter.as_mut_ptr(),
                ITER_SOURCE,
                array,
                count as c_ulong,
                desc.total_len - left,
            )
        };
        let mut kiocb = MaybeUninit::<Kiocb>::uninit();
        // SAFETY: The helper initializes synchronous kiocb storage.
        unsafe {
            bindings::rust_helper_splice_init_sync_kiocb(kiocb.as_mut_ptr(), output);
            (*kiocb.as_mut_ptr()).ki_pos = desc.pos;
        }
        // SAFETY: The output file retains a live write callback.
        ret = unsafe {
            bindings::rust_helper_splice_call_write_iter(
                output,
                kiocb.as_mut_ptr(),
                iter.as_mut_ptr(),
            )
        };
        // SAFETY: A synchronous callback updated the output position.
        unsafe { desc.pos = (*kiocb.as_ptr()).ki_pos };
        if ret <= 0 {
            break;
        }
        // SAFETY: The vector describes at most the remaining request.
        unsafe {
            bindings::rust_helper_splice_warn_exceeded(ret, desc.total_len, left);
            desc.num_spliced += ret as usize;
            desc.total_len -= ret as usize;
            *ppos = desc.pos;
        }

        record(Stage::IterConsume);
        tail = pipe_tail(pipe);
        let mut consumed = ret;
        while consumed > 0 {
            let buf = pipe_slot(pipe, tail);
            // SAFETY: Consumption stays within the published ring.
            let buf_len = unsafe { (*buf).len } as isize;
            if consumed >= buf_len {
                consumed -= buf_len;
                // SAFETY: The full buffer is consumed.
                unsafe { (*buf).len = 0 };
                release_buffer(pipe, buf);
                tail = tail.wrapping_add(1);
                pipe_set_tail(pipe, tail);
                // SAFETY: The caller supplies live pipe state.
                if unsafe { (*pipe).files } != 0 {
                    desc.need_wakeup = true;
                }
            } else {
                // SAFETY: The actor consumed a prefix of this buffer.
                unsafe {
                    (*buf).offset = (*buf).offset.wrapping_add(consumed as c_uint);
                    (*buf).len -= consumed as c_uint;
                }
                consumed = 0;
            }
        }
    }

    record(Stage::IterEnd);
    // SAFETY: The vector came from the matching allocation helper.
    unsafe { bindings::rust_helper_splice_free(array.cast()) };
    if desc.need_wakeup {
        // SAFETY: The helper wakes the live writer side.
        unsafe { bindings::rust_helper_splice_wakeup_writers(pipe) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::pipe_unlock(pipe) };

    if desc.num_spliced != 0 {
        desc.num_spliced as isize
    } else {
        ret
    }
}

fn do_splice_read(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    pipe: *mut PipeInfo,
    len: usize,
    flags: c_uint,
) -> isize {
    record(Stage::ReadEntry);
    // SAFETY: The caller supplies a live input file.
    if !unsafe { bindings::rust_helper_splice_file_readable(input) } {
        return neg_isize(bindings::EBADF);
    }
    if len == 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live pipe.
    let space = unsafe {
        (*pipe)
            .max_usage
            .saturating_sub(pipe_usage(pipe_head(pipe), pipe_tail(pipe)))
    } as usize;
    let mut len = min(len, space << PAGE_SHIFT);
    // SAFETY: The retained iterator package supplies the kernel I/O cap.
    let max_count = unsafe { bindings::rust_helper_iov_iter_max_rw_count() };
    len = min(len, max_count);

    // SAFETY: The caller supplies a live input file.
    if !unsafe { bindings::rust_helper_splice_file_has_splice_read(input) } {
        // SAFETY: The static operation name remains live.
        return unsafe {
            bindings::rust_helper_splice_warn_unsupported(input, c"read".as_char_ptr())
        } as isize;
    }

    // SAFETY: The helper uses the input mode and mapping flags.
    if unsafe { bindings::rust_helper_splice_file_requires_copy(input) } {
        record(Stage::ReadCopy);
        // SAFETY: The caller follows the copy-splice locking contract.
        return unsafe { copy_splice_read(input, ppos, pipe, len, flags) };
    }

    record(Stage::ReadDispatch);
    // SAFETY: The input file retains the splice-read callback.
    unsafe { bindings::rust_helper_splice_call_splice_read(input, ppos, pipe, len, flags) }
}

/// Validates and dispatches a file splice read into a locked pipe.
///
/// # Safety
///
/// The caller must hold the pipe lock and satisfy the original
/// `vfs_splice_read()` file and offset contract.
#[export]
unsafe extern "C" fn vfs_splice_read(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    pipe: *mut PipeInfo,
    len: usize,
    flags: c_uint,
) -> isize {
    record(Stage::VfsEntry);
    // SAFETY: The caller supplies live file and offset storage.
    let ret = unsafe { bindings::rw_verify_area(READ, input, ppos, len) };
    if ret < 0 {
        return ret as isize;
    }
    record(Stage::VfsVerify);
    do_splice_read(input, ppos, pipe, len, flags)
}

fn release_direct_pipe(pipe: *mut PipeInfo) {
    // SAFETY: The caller owns the process-private pipe ring.
    let ring_size = unsafe { (*pipe).ring_size };
    for index in 0..ring_size {
        let buf = pipe_slot(pipe, index);
        // SAFETY: The ring slot belongs to the private pipe.
        if unsafe { !(*buf).ops.is_null() } {
            release_buffer(pipe, buf);
        }
    }
}

/// Splices a seekable file through a process-private pipe to an actor.
///
/// # Safety
///
/// The caller must satisfy the original `splice_direct_to_actor()` contract.
#[export]
unsafe extern "C" fn splice_direct_to_actor(
    input: *mut File,
    sd: *mut SpliceDesc,
    actor: SpliceDirectActor,
) -> isize {
    record(Stage::DirectEntry);
    // SAFETY: The caller supplies a live input file.
    if !unsafe { bindings::rust_helper_splice_file_seekable(input) } {
        return neg_isize(bindings::EINVAL);
    }
    record(Stage::DirectSeek);

    // SAFETY: The helper observes the current task's private splice pipe.
    let mut pipe = unsafe { bindings::rust_helper_splice_current_pipe() };
    if pipe.is_null() {
        // SAFETY: The allocation helper returns a complete pipe or null.
        pipe = unsafe { bindings::alloc_pipe_info() };
        if pipe.is_null() {
            return neg_isize(bindings::ENOMEM);
        }
        // SAFETY: Rust now owns the freshly allocated private pipe.
        unsafe {
            (*pipe).readers = 1;
            bindings::rust_helper_splice_set_current_pipe(pipe);
        }
    }
    record(Stage::DirectPipe);

    let mut bytes = 0isize;
    // SAFETY: The caller supplies live splice state.
    let (mut remain, flags) = unsafe { ((*sd).total_len, (*sd).flags) };
    // SAFETY: The caller supplies live splice state.
    unsafe { (*sd).flags &= !SPLICE_F_NONBLOCK };
    // SAFETY: The caller supplied the initial MORE bit.
    let more = unsafe { (*sd).flags } & SPLICE_F_MORE != 0;
    // SAFETY: Output must drain the private pipe after every input read.
    unsafe { (*sd).flags |= SPLICE_F_MORE };

    let mut ret = 0isize;
    let mut read_failure = false;
    while remain != 0 {
        record(Stage::DirectRead);
        // SAFETY: The caller supplies live splice state.
        let prev_pos = unsafe { (*sd).pos };
        let mut pos = prev_pos;
        ret = do_splice_read(input, &mut pos, pipe, remain, flags);
        if ret <= 0 {
            read_failure = true;
            break;
        }
        let read_len = ret as usize;
        // SAFETY: The read completed for this iteration.
        unsafe { (*sd).total_len = read_len };

        if read_len >= remain && !more {
            // SAFETY: This is the final input read unless the caller asked
            // explicitly for the MORE marker.
            unsafe { (*sd).flags &= !SPLICE_F_MORE };
        }

        record(Stage::DirectActor);
        ret = call_direct_actor(actor, pipe, sd) as isize;
        if ret <= 0 {
            // SAFETY: Restore the caller-visible input position.
            unsafe { (*sd).pos = prev_pos };
            break;
        }

        bytes += ret;
        remain -= ret as usize;
        // SAFETY: The descriptor publishes successful input progress.
        unsafe { (*sd).pos = pos };

        if ret < read_len as isize {
            // SAFETY: A short actor truncates the input position.
            unsafe { (*sd).pos = prev_pos + ret as bindings::loff_t };
            break;
        }
    }

    if read_failure && ret == 0 && !more && remain > 0 && bytes > 0 {
        record(Stage::DirectEof);
        // SAFETY: The caller supplied an optional premature-EOF callback.
        unsafe { bindings::rust_helper_splice_call_eof(sd) };
    }

    if ret <= 0 || bytes == 0 {
        record(Stage::DirectRelease);
        release_direct_pipe(pipe);
    }

    record(Stage::DirectDone);
    // SAFETY: The private pipe is empty after successful or failed transfer.
    unsafe {
        pipe_set_tail(pipe, 0);
        pipe_set_head(pipe, 0);
        bindings::rust_helper_splice_file_accessed(input);
    }
    if bytes != 0 {
        bytes
    } else {
        ret
    }
}

fn do_splice_direct_actor(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    output: *mut File,
    opos: *mut bindings::loff_t,
    len: usize,
    flags: c_uint,
    actor: SpliceDirectActor,
) -> isize {
    record(Stage::WrapEntry);
    let mut sd = SpliceDesc {
        len: len as c_uint,
        total_len: len,
        flags,
        // SAFETY: The caller supplies a live input offset.
        pos: unsafe { *ppos },
        opos,
        ..Default::default()
    };
    // SAFETY: The union stores the output file for this actor path.
    unsafe {
        sd.u.file = output;
        bindings::rust_helper_splice_set_direct_eof(&mut sd);
    }

    // SAFETY: The caller supplies a live output file.
    if !unsafe { bindings::rust_helper_splice_file_writable(output) } {
        return neg_isize(bindings::EBADF);
    }
    record(Stage::WrapMode);
    // SAFETY: The caller supplies a live output file.
    if unsafe { (*output).f_flags } & O_APPEND != 0 {
        record(Stage::WrapAppend);
        return neg_isize(bindings::EINVAL);
    }

    // SAFETY: The caller supplies live splice state and input/output files.
    let ret = unsafe { splice_direct_to_actor(input, &mut sd, actor) };
    if ret > 0 {
        record(Stage::WrapUpdate);
        // SAFETY: The input position advanced by the completed transfer.
        unsafe { *ppos = sd.pos };
    }
    ret
}

/// Splices directly between two files through the task-private pipe.
///
/// # Safety
///
/// Range validation and the original file-position contract must be
/// satisfied by the caller.
#[export]
unsafe extern "C" fn do_splice_direct(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    output: *mut File,
    opos: *mut bindings::loff_t,
    len: usize,
    flags: c_uint,
) -> isize {
    // SAFETY: The helper returns the retained direct file actor.
    let actor = unsafe { bindings::rust_helper_splice_direct_file_actor() };
    do_splice_direct_actor(input, ppos, output, opos, len, flags, actor)
}

/// Splices a bounded range for a filesystem copy-file-range implementation.
///
/// # Safety
///
/// The caller must hold the output write-start state and satisfy the original
/// `splice_file_range()` contract.
#[export]
unsafe extern "C" fn splice_file_range(
    input: *mut File,
    ppos: *mut bindings::loff_t,
    output: *mut File,
    opos: *mut bindings::loff_t,
    len: usize,
) -> isize {
    record(Stage::RangeEntry);
    // SAFETY: The helper checks the retained write-start invariant.
    unsafe { bindings::rust_helper_splice_assert_file_write_started(output) };
    record(Stage::RangeLock);
    // SAFETY: The helper returns the retained range actor.
    let actor = unsafe { bindings::rust_helper_splice_file_range_actor() };
    // SAFETY: The iterator package supplies the retained maximum range.
    let max_count = unsafe { bindings::rust_helper_iov_iter_max_rw_count() };
    do_splice_direct_actor(input, ppos, output, opos, min(len, max_count), 0, actor)
}

fn wait_for_space(pipe: *mut PipeInfo, flags: c_uint) -> c_int {
    loop {
        // SAFETY: The caller supplies a live pipe.
        if unsafe { (*pipe).readers } == 0 {
            // SAFETY: This helper delivers SIGPIPE to the current task.
            unsafe { bindings::rust_helper_splice_send_sigpipe() };
            return neg(bindings::EPIPE);
        }
        let head = pipe_head(pipe);
        let tail = pipe_tail(pipe);
        // SAFETY: The caller supplies a live pipe.
        if !pipe_full(head, tail, unsafe { (*pipe).max_usage }) {
            return 0;
        }
        if flags & SPLICE_F_NONBLOCK != 0 {
            return neg(bindings::EAGAIN);
        }
        // SAFETY: This helper checks the current task's pending signals.
        if unsafe { bindings::rust_helper_splice_signal_pending() } {
            return neg(bindings::ERESTARTSYS);
        }
        // SAFETY: The helper releases and reacquires the pipe lock.
        unsafe { bindings::pipe_wait_writable(pipe) };
    }
}

/// Reads a file into a locked pipe after ensuring there is writable space.
///
/// # Safety
///
/// All pointers must follow the original `splice_file_to_pipe()` contract.
/// The caller must not hold the pipe lock.
#[export]
unsafe extern "C" fn splice_file_to_pipe(
    input: *mut File,
    pipe: *mut PipeInfo,
    offset: *mut bindings::loff_t,
    len: usize,
    flags: c_uint,
) -> isize {
    // SAFETY: The caller supplies a live output pipe.
    unsafe { bindings::pipe_lock(pipe) };
    let mut ret = wait_for_space(pipe, flags) as isize;
    if ret == 0 {
        ret = do_splice_read(input, offset, pipe, len, flags);
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::pipe_unlock(pipe) };
    if ret > 0 {
        // SAFETY: The helper wakes readers for the newly published data.
        unsafe { bindings::rust_helper_splice_wakeup_readers(pipe) };
    }
    ret
}

fn ipipe_prep(pipe: *mut PipeInfo, flags: c_uint) -> c_int {
    if !pipe_empty(pipe_head(pipe), pipe_tail(pipe)) {
        return 0;
    }

    // SAFETY: The caller supplies a live input pipe.
    unsafe { bindings::pipe_lock(pipe) };
    let mut ret = 0;
    while pipe_empty(pipe_head(pipe), pipe_tail(pipe)) {
        // SAFETY: This helper checks the current task's pending signals.
        if unsafe { bindings::rust_helper_splice_signal_pending() } {
            ret = neg(bindings::ERESTARTSYS);
            break;
        }
        // SAFETY: The caller supplies a live input pipe.
        if unsafe { (*pipe).writers } == 0 {
            break;
        }
        if flags & SPLICE_F_NONBLOCK != 0 {
            ret = neg(bindings::EAGAIN);
            break;
        }
        // SAFETY: The helper releases and reacquires the pipe lock.
        unsafe { bindings::pipe_wait_readable(pipe) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::pipe_unlock(pipe) };
    ret
}

fn opipe_prep(pipe: *mut PipeInfo, flags: c_uint) -> c_int {
    // SAFETY: The caller supplies a live output pipe.
    if !pipe_full(pipe_head(pipe), pipe_tail(pipe), unsafe {
        (*pipe).max_usage
    }) {
        return 0;
    }

    // SAFETY: The caller supplies a live output pipe.
    unsafe { bindings::pipe_lock(pipe) };
    let mut ret = 0;
    // SAFETY: The caller supplies a live output pipe.
    while pipe_full(pipe_head(pipe), pipe_tail(pipe), unsafe {
        (*pipe).max_usage
    }) {
        // SAFETY: The caller supplies a live output pipe.
        if unsafe { (*pipe).readers } == 0 {
            // SAFETY: This helper delivers SIGPIPE to the current task.
            unsafe { bindings::rust_helper_splice_send_sigpipe() };
            ret = neg(bindings::EPIPE);
            break;
        }
        if flags & SPLICE_F_NONBLOCK != 0 {
            ret = neg(bindings::EAGAIN);
            break;
        }
        // SAFETY: This helper checks the current task's pending signals.
        if unsafe { bindings::rust_helper_splice_signal_pending() } {
            ret = neg(bindings::ERESTARTSYS);
            break;
        }
        // SAFETY: The helper releases and reacquires the pipe lock.
        unsafe { bindings::pipe_wait_writable(pipe) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::pipe_unlock(pipe) };
    ret
}

fn splice_pipe_to_pipe(
    ipipe: *mut PipeInfo,
    opipe: *mut PipeInfo,
    len: usize,
    flags: c_uint,
) -> isize {
    let mut len = len;
    let mut input_wakeup = false;
    let mut ret;

    'retry: loop {
        ret = ipipe_prep(ipipe, flags) as isize;
        if ret != 0 {
            return ret;
        }
        ret = opipe_prep(opipe, flags) as isize;
        if ret != 0 {
            return ret;
        }

        // SAFETY: The helper orders the two live pipe locks by address.
        unsafe { bindings::pipe_double_lock(ipipe, opipe) };
        let mut input_tail = pipe_tail(ipipe);
        let mut output_head = pipe_head(opipe);

        loop {
            // SAFETY: The output pipe is live under the ordered locks.
            if unsafe { (*opipe).readers } == 0 {
                // SAFETY: This helper delivers SIGPIPE to the current task.
                unsafe { bindings::rust_helper_splice_send_sigpipe() };
                if ret == 0 {
                    ret = neg_isize(bindings::EPIPE);
                }
                break;
            }

            let input_head = pipe_head(ipipe);
            let output_tail = pipe_tail(opipe);
            // SAFETY: The input pipe is live under the ordered locks.
            if pipe_empty(input_head, input_tail) && unsafe { (*ipipe).writers } == 0 {
                break;
            }

            // SAFETY: The output pipe is live under the ordered locks.
            let output_max_usage = unsafe { (*opipe).max_usage };
            let output_full = pipe_full(output_head, output_tail, output_max_usage);
            if pipe_empty(input_head, input_tail) || output_full {
                if ret != 0 {
                    break;
                }
                if flags & SPLICE_F_NONBLOCK != 0 {
                    ret = neg_isize(bindings::EAGAIN);
                    break;
                }
                // SAFETY: Both locks were acquired in retained order.
                unsafe {
                    bindings::pipe_unlock(ipipe);
                    bindings::pipe_unlock(opipe);
                }
                continue 'retry;
            }

            let input_buf = pipe_slot(ipipe, input_tail);
            let output_buf = pipe_slot(opipe, output_head);
            // SAFETY: Published ring slots are live under both locks.
            let input_len = unsafe { (*input_buf).len } as usize;
            let copied;
            if len >= input_len {
                // SAFETY: Move the whole published buffer without another
                // reference.
                unsafe {
                    *output_buf = *input_buf;
                    (*input_buf).ops = ptr::null();
                }
                input_tail = input_tail.wrapping_add(1);
                pipe_set_tail(ipipe, input_tail);
                input_wakeup = true;
                // SAFETY: The copied buffer retains its published length.
                copied = unsafe { (*output_buf).len } as usize;
                output_head = output_head.wrapping_add(1);
                pipe_set_head(opipe, output_head);
            } else {
                // SAFETY: Acquire one reference before publishing a prefix.
                if !unsafe { bindings::rust_helper_splice_pipe_buf_get(ipipe, input_buf) } {
                    if ret == 0 {
                        ret = neg_isize(bindings::EFAULT);
                    }
                    break;
                }
                // SAFETY: This creates a second live owner of the source page.
                unsafe {
                    *output_buf = *input_buf;
                    (*output_buf).flags &= !PIPE_BUF_FLAG_GIFT;
                    (*output_buf).flags &= !PIPE_BUF_FLAG_CAN_MERGE;
                    (*output_buf).len = len as c_uint;
                    (*input_buf).offset = (*input_buf).offset.wrapping_add(len as c_uint);
                    (*input_buf).len -= len as c_uint;
                }
                copied = len;
                output_head = output_head.wrapping_add(1);
                pipe_set_head(opipe, output_head);
            }
            ret += copied as isize;
            len -= copied;
            if len == 0 {
                break;
            }
        }

        // SAFETY: Both locks are held in retained order here.
        unsafe {
            bindings::pipe_unlock(ipipe);
            bindings::pipe_unlock(opipe);
        }
        if ret > 0 {
            // SAFETY: The helper wakes readers for newly published data.
            unsafe { bindings::rust_helper_splice_wakeup_readers(opipe) };
        }
        if input_wakeup {
            // SAFETY: The helper wakes writers for newly drained space.
            unsafe { bindings::rust_helper_splice_wakeup_writers(ipipe) };
        }
        return ret;
    }
}

/// Routes a splice between pipes and files and publishes file events.
///
/// # Safety
///
/// All file, offset, and pipe pointers must follow the original `do_splice()`
/// contract.
#[export]
unsafe extern "C" fn do_splice(
    input: *mut File,
    off_in: *mut bindings::loff_t,
    output: *mut File,
    off_out: *mut bindings::loff_t,
    len: usize,
    flags: c_uint,
) -> isize {
    record(Stage::DoSpliceEntry);
    // SAFETY: The helpers inspect live file modes.
    let input_readable = unsafe { bindings::rust_helper_splice_file_readable(input) };
    // SAFETY: The helper inspects the live output file mode.
    let output_writable = unsafe { bindings::rust_helper_splice_file_writable(output) };
    if !input_readable || !output_writable {
        return neg_isize(bindings::EBADF);
    }
    record(Stage::DoSpliceMode);

    // SAFETY: The helper returns a held pipe identity only for live files.
    let ipipe = unsafe { bindings::get_pipe_info(input, true) };
    // SAFETY: The helper returns a held pipe identity only for live files.
    let opipe = unsafe { bindings::get_pipe_info(output, true) };
    let mut flags = flags;
    let mut offset;
    let ret;

    if !ipipe.is_null() && !opipe.is_null() {
        record(Stage::DoSpliceDual);
        if !off_in.is_null() || !off_out.is_null() {
            return neg_isize(bindings::ESPIPE);
        }
        if ipipe == opipe {
            return neg_isize(bindings::EINVAL);
        }
        // SAFETY: The caller supplies live file flag storage.
        if (unsafe { (*input).f_flags } | unsafe { (*output).f_flags }) & O_NONBLOCK != 0 {
            flags |= SPLICE_F_NONBLOCK;
        }
        ret = splice_pipe_to_pipe(ipipe, opipe, len, flags);
    } else if !ipipe.is_null() {
        record(Stage::DoSplicePipeOut);
        if !off_in.is_null() {
            return neg_isize(bindings::ESPIPE);
        }
        if !off_out.is_null() {
            // SAFETY: The helper inspects the live output mode.
            if !unsafe { bindings::rust_helper_splice_file_pwrite(output) } {
                return neg_isize(bindings::EINVAL);
            }
            // SAFETY: The caller supplies a live output offset.
            offset = unsafe { *off_out };
        } else {
            // SAFETY: The caller supplies a live output file.
            offset = unsafe { (*output).f_pos };
        }

        // SAFETY: The caller supplies a live output file.
        if unsafe { (*output).f_flags } & O_APPEND != 0 {
            return neg_isize(bindings::EINVAL);
        }
        // SAFETY: The range check uses the live output and local offset.
        let verify = unsafe { bindings::rw_verify_area(WRITE, output, &offset, len) };
        if verify < 0 {
            return verify as isize;
        }
        // SAFETY: The caller supplies a live input file.
        if unsafe { (*input).f_flags } & O_NONBLOCK != 0 {
            flags |= SPLICE_F_NONBLOCK;
        }

        // SAFETY: The helpers bracket the retained filesystem write context.
        unsafe { bindings::rust_helper_splice_file_start_write(output) };
        // SAFETY: The retained write context uses live pipe and file pointers.
        ret = unsafe {
            bindings::rust_helper_splice_write_from_pipe(ipipe, output, &mut offset, len, flags)
        };
        // SAFETY: This closes the matching write context.
        unsafe { bindings::rust_helper_splice_file_end_write(output) };

        if !off_out.is_null() {
            // SAFETY: The caller supplied a writable output offset.
            unsafe { *off_out = offset };
        } else if ret >= 0 {
            // SAFETY: Publish the updated implicit output position.
            unsafe { (*output).f_pos = offset };
        }
    } else if !opipe.is_null() {
        record(Stage::DoSplicePipeIn);
        if !off_out.is_null() {
            return neg_isize(bindings::ESPIPE);
        }
        if !off_in.is_null() {
            // SAFETY: The helper inspects the live input mode.
            if !unsafe { bindings::rust_helper_splice_file_pread(input) } {
                return neg_isize(bindings::EINVAL);
            }
            // SAFETY: The caller supplies a live input offset.
            offset = unsafe { *off_in };
        } else {
            // SAFETY: The caller supplies a live input file.
            offset = unsafe { (*input).f_pos };
        }
        // SAFETY: The range check uses the live input and local offset.
        let verify = unsafe { bindings::rw_verify_area(READ, input, &offset, len) };
        if verify < 0 {
            return verify as isize;
        }
        // SAFETY: The caller supplies a live output file.
        if unsafe { (*output).f_flags } & O_NONBLOCK != 0 {
            flags |= SPLICE_F_NONBLOCK;
        }

        // SAFETY: All file and pipe pointers follow the VFS contract.
        ret = unsafe { splice_file_to_pipe(input, opipe, &mut offset, len, flags) };
        if !off_in.is_null() {
            // SAFETY: The caller supplied a writable input offset.
            unsafe { *off_in = offset };
        } else if ret >= 0 {
            // SAFETY: Publish the updated implicit input position.
            unsafe { (*input).f_pos = offset };
        }
    } else {
        ret = neg_isize(bindings::EINVAL);
    }

    if ret > 0 {
        record(Stage::DoSpliceNotify);
        // SAFETY: The output file remains live after successful transfer.
        unsafe { bindings::rust_helper_splice_fsnotify_modify(output) };
        // SAFETY: The input file remains live after successful transfer.
        unsafe { bindings::rust_helper_splice_fsnotify_access(input) };
    }
    ret
}

fn link_pipe(ipipe: *mut PipeInfo, opipe: *mut PipeInfo, len: usize, _flags: c_uint) -> isize {
    // SAFETY: The helper orders the two live pipe locks by address.
    unsafe { bindings::pipe_double_lock(ipipe, opipe) };
    let mut input_tail = pipe_tail(ipipe);
    let mut output_head = pipe_head(opipe);
    let mut remain = len;
    let mut ret = 0isize;

    loop {
        // SAFETY: The output pipe is live under the ordered locks.
        if unsafe { (*opipe).readers } == 0 {
            // SAFETY: This helper delivers SIGPIPE to the current task.
            unsafe { bindings::rust_helper_splice_send_sigpipe() };
            if ret == 0 {
                ret = neg_isize(bindings::EPIPE);
            }
            break;
        }

        let input_head = pipe_head(ipipe);
        let output_tail = pipe_tail(opipe);
        // SAFETY: The output pipe is live under the ordered locks.
        let output_max_usage = unsafe { (*opipe).max_usage };
        if pipe_empty(input_head, input_tail)
            || pipe_full(output_head, output_tail, output_max_usage)
        {
            break;
        }

        let input_buf = pipe_slot(ipipe, input_tail);
        let output_buf = pipe_slot(opipe, output_head);
        // SAFETY: Acquire one reference before linking the page.
        if !unsafe { bindings::rust_helper_splice_pipe_buf_get(ipipe, input_buf) } {
            if ret == 0 {
                ret = neg_isize(bindings::EFAULT);
            }
            break;
        }
        // SAFETY: This creates a linked reference in the output pipe.
        unsafe {
            *output_buf = *input_buf;
            (*output_buf).flags &= !PIPE_BUF_FLAG_GIFT;
            (*output_buf).flags &= !PIPE_BUF_FLAG_CAN_MERGE;
            if (*output_buf).len as usize > remain {
                (*output_buf).len = remain as c_uint;
            }
            ret += (*output_buf).len as isize;
            remain -= (*output_buf).len as usize;
        }
        output_head = output_head.wrapping_add(1);
        pipe_set_head(opipe, output_head);
        input_tail = input_tail.wrapping_add(1);
        if remain == 0 {
            break;
        }
    }

    // SAFETY: Both locks are held in retained order here.
    unsafe {
        bindings::pipe_unlock(ipipe);
        bindings::pipe_unlock(opipe);
    }
    if ret > 0 {
        // SAFETY: The helper wakes readers for linked buffers.
        unsafe { bindings::rust_helper_splice_wakeup_readers(opipe) };
    }
    ret
}

/// Duplicates pipe buffers without copying their pages.
///
/// # Safety
///
/// All file and pipe pointers must follow the original `do_tee()` contract.
#[export]
unsafe extern "C" fn do_tee(
    input: *mut File,
    output: *mut File,
    len: usize,
    mut flags: c_uint,
) -> isize {
    record(Stage::TeeEntry);
    // SAFETY: The helpers return held pipe identities only for live pipes.
    let ipipe = unsafe { bindings::get_pipe_info(input, true) };
    // SAFETY: The helpers return held pipe identities only for live pipes.
    let opipe = unsafe { bindings::get_pipe_info(output, true) };
    let mut ret = neg_isize(bindings::EINVAL);

    // SAFETY: The helpers inspect live file modes.
    let input_readable = unsafe { bindings::rust_helper_splice_file_readable(input) };
    // SAFETY: The helper inspects the live output file mode.
    let output_writable = unsafe { bindings::rust_helper_splice_file_writable(output) };
    if !input_readable || !output_writable {
        return neg_isize(bindings::EBADF);
    }
    record(Stage::TeeMode);

    if !ipipe.is_null() && !opipe.is_null() && ipipe != opipe {
        // SAFETY: The caller supplies live file flag storage.
        if (unsafe { (*input).f_flags } | unsafe { (*output).f_flags }) & O_NONBLOCK != 0 {
            flags |= SPLICE_F_NONBLOCK;
        }

        record(Stage::TeePrep);
        ret = ipipe_prep(ipipe, flags) as isize;
        if ret == 0 {
            ret = opipe_prep(opipe, flags) as isize;
            if ret == 0 {
                record(Stage::TeeLink);
                ret = link_pipe(ipipe, opipe, len, flags);
            }
        }
    }

    if ret > 0 {
        record(Stage::TeeNotify);
        // SAFETY: The input file remains live after successful duplication.
        unsafe { bindings::rust_helper_splice_fsnotify_access(input) };
        // SAFETY: The output file remains live after successful duplication.
        unsafe { bindings::rust_helper_splice_fsnotify_modify(output) };
    }
    ret
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
/// Resets native stage and injected-failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_splice_pipe_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_splice_pipe_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_splice_pipe_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_splice_pipe_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_splice_pipe_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return error(bindings::EINVAL);
    };
    record(stage);
    if fail_requested(stage) {
        injected_error()
    } else {
        error(bindings::EINVAL)
    }
}
