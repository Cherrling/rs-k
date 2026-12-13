// SPDX-License-Identifier: GPL-2.0

//! Native TCP send admission and queue state.
//!
//! Rust owns TCP Fast Open admission, socket send admission, zerocopy and
//! splice mode selection, send wait and retry, partial-result cleanup, queue
//! append publication, push decisions, and error recovery. C retains socket,
//! TCP, skb, page-fragment, memory, route, and transport primitives.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    ptr,
};
use macros::export;

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Binding = bindings::net_devmem_dmabuf_binding;
type Cookie = bindings::sockcm_cookie;
type Msg = bindings::msghdr;
type Sock = bindings::sock;
type Socket = bindings::socket;
type Uarg = bindings::ubuf_info;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINPROGRESS: c_int = -(bindings::EINPROGRESS as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
const EIO: c_int = -(bindings::EIO as c_int);
const ENOBUFS: c_int = -(bindings::ENOBUFS as c_int);
const EPIPE: c_int = -(bindings::EPIPE as c_int);

const MSG_DONTWAIT: c_int = bindings::MSG_DONTWAIT as c_int;
const MSG_EOR: c_int = bindings::MSG_EOR as c_int;
const MSG_FASTOPEN: c_int = bindings::MSG_FASTOPEN as c_int;
const MSG_MORE: c_int = bindings::MSG_MORE as c_int;
const MSG_SPLICE_PAGES: c_int = bindings::MSG_SPLICE_PAGES as c_int;
const MSG_ZEROCOPY: c_int = bindings::MSG_ZEROCOPY as c_int;

const TCPF_CLOSE_WAIT: c_int = bindings::TCPF_CLOSE_WAIT as c_int;
const TCPF_ESTABLISHED: c_int = bindings::TCPF_ESTABLISHED as c_int;
const TCP_NAGLE_PUSH: c_int = bindings::TCP_NAGLE_PUSH as c_int;
const TCP_NO_QUEUE: c_int = bindings::TCP_NO_QUEUE as c_int;
const TCP_RECV_QUEUE: c_int = bindings::TCP_RECV_QUEUE as c_int;

const DATA_WAIT: c_int = bindings::RUST_TCP_SEND_DATA_WAIT as c_int;
const DATA_NEW_SEGMENT: c_int = bindings::RUST_TCP_SEND_DATA_NEW_SEGMENT as c_int;
const DATA_PROGRESS: c_int = bindings::RUST_TCP_SEND_DATA_PROGRESS as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Lock,
    Locked,
    Unlock,
    SpliceEntry,
    SpliceTail,
    SpliceLock,
    SpliceMss,
    SplicePush,
    FastEntry,
    FastFeature,
    FastExisting,
    FastAlloc,
    FastInstall,
    FastConnect,
    FastStreamConnect,
    FastComplete,
    RateEntry,
    RateWindow,
    RateSet,
    LockedEntry,
    CookieInit,
    CookieParse,
    ZcopyMode,
    ZcopyRealloc,
    ZcopyBinding,
    ZcopyValidate,
    FastPath,
    SocketTimeout,
    RateCheck,
    WaitConnect,
    Repair,
    RepairReceive,
    RepairValidate,
    CookieError,
    ClearAsync,
    Restart,
    Mss,
    SocketError,
    DataLoop,
    QueueTail,
    Trace,
    NewSegment,
    MemoryFree,
    BacklogFlush,
    Allocate,
    Entail,
    DataLeft,
    CopyPath,
    CopyRefill,
    CopyFrag,
    CopyDowngrade,
    CopyWmem,
    CopyData,
    CopyComplete,
    ZcopyPath,
    ZcopyPure,
    ZcopyWmem,
    ZcopyData,
    ZcopyComplete,
    SplicePath,
    SpliceDowngrade,
    SpliceWmem,
    SpliceData,
    SpliceComplete,
    Commit,
    CommitEor,
    Continue,
    ForcePush,
    PushOne,
    WaitSpace,
    WaitNospace,
    WaitRemoveEmpty,
    WaitPush,
    WaitMemory,
    OutPush,
    Timestamp,
    UargPut,
    BindingPut,
    Done,
    ErrorRemove,
    ErrorRetry,
    ErrorAbort,
    ErrorReturn,
    ErrorWake,
    Partial,
}

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::Partial as usize + 1;

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
fn reach(stage: Stage) -> c_int {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        EIO
    } else {
        0
    }
}

#[cfg(not(CONFIG_TCP_SEND_STATE_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> c_int {
    0
}

/// Runs the locked TCP send transaction.
///
/// # Safety
///
/// `sk` must be live and locked. `msg` must describe a readable source
/// iterator for the complete call.
#[export]
unsafe extern "C" fn tcp_sendmsg_locked(sk: *mut Sock, msg: *mut Msg, size: usize) -> c_int {
    let error = reach(Stage::LockedEntry);
    if error != 0 {
        return error;
    }

    let mut binding = ptr::null_mut();
    let mut uarg = ptr::null_mut();
    let mut copied = 0;
    let mut copied_syn = 0;
    let mut mss_now = 0;
    let mut size_goal = 0;
    let mut sockc = core::mem::MaybeUninit::<Cookie>::uninit();
    let mut process_backlog = 0;
    let mut zc = 0;

    // SAFETY: The live socket supplies the zero-copy and priority defaults.
    unsafe { bindings::rust_helper_tcp_send_cookie_init(sk, sockc.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete cookie above.
    let mut sockc = unsafe { sockc.assume_init() };
    // SAFETY: The live message supplies its send flags.
    let flags = unsafe { (*msg).msg_flags as c_int };

    let mut sockc_err = 0;
    // SAFETY: The live message supplies any socket control extent.
    if unsafe { bindings::rust_helper_tcp_send_msg_controllen(msg) } != 0 {
        let error = reach(Stage::CookieInit);
        if error != 0 {
            // SAFETY: The live socket and message own the send transaction.
            return unsafe {
                finish_error(
                    sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn, mss_now,
                    size_goal,
                )
            };
        }
        // SAFETY: The live socket and message own ancillary parsing.
        sockc_err = unsafe { bindings::rust_helper_tcp_send_cookie_parse(sk, msg, &mut sockc) };
        let _ = reach(Stage::CookieParse);
    }

    if flags & MSG_ZEROCOPY != 0 && size != 0 {
        let _ = reach(Stage::ZcopyMode);
        // SAFETY: The live message exposes its optional user buffer.
        let msg_ubuf = unsafe { bindings::rust_helper_tcp_send_msg_ubuf(msg) }.cast_mut();
        if !msg_ubuf.is_null() {
            uarg = msg_ubuf;
            // SAFETY: The live socket supplies route capabilities.
            if unsafe { bindings::rust_helper_tcp_send_route_sg(sk) } {
                zc = MSG_ZEROCOPY;
            }
        // SAFETY: The live socket supplies its zerocopy socket option.
        } else if unsafe { bindings::rust_helper_tcp_send_sock_zerocopy(sk) } {
            // SAFETY: The live socket supplies its current write tail.
            let skb = unsafe { bindings::rust_helper_tcp_send_write_tail(sk) };
            let previous = if skb.is_null() {
                ptr::null_mut()
            } else {
                // SAFETY: The live tail supplies optional zerocopy state.
                unsafe { bindings::rust_helper_tcp_send_skb_zcopy(skb) }
            };
            // SAFETY: The live socket owns the zerocopy request allocation.
            uarg = unsafe {
                bindings::rust_helper_tcp_send_zcopy_realloc(
                    sk,
                    size,
                    previous,
                    sockc_err == 0 && sockc.dmabuf_id != 0,
                )
            };
            let error = reach(Stage::ZcopyRealloc);
            if error != 0 || uarg.is_null() {
                let error = if error != 0 { error } else { ENOBUFS };
                // SAFETY: The live send state remains owned for rollback.
                return unsafe {
                    finish_error(
                        sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn,
                        mss_now, size_goal,
                    )
                };
            }
            // SAFETY: The live socket supplies route capabilities.
            if unsafe { bindings::rust_helper_tcp_send_route_sg(sk) } {
                zc = MSG_ZEROCOPY;
            } else {
                // SAFETY: The request remains live and owned by this send.
                unsafe { bindings::rust_helper_tcp_send_zcopy_disable(uarg) };
            }

            if sockc_err == 0 && sockc.dmabuf_id != 0 {
                // SAFETY: The live socket resolves the requested devmem binding.
                binding =
                    unsafe { bindings::rust_helper_tcp_send_get_binding(sk, sockc.dmabuf_id) };
                // SAFETY: The binding result may hold an encoded error.
                let binding_err = unsafe { bindings::rust_helper_tcp_send_binding_error(binding) };
                let error = reach(Stage::ZcopyBinding);
                if error != 0 || binding_err != 0 {
                    let error = if error != 0 { error } else { binding_err };
                    binding = ptr::null_mut();
                    // SAFETY: The live send state remains owned for rollback.
                    return unsafe {
                        finish_error(
                            sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn,
                            mss_now, size_goal,
                        )
                    };
                }
            }
        }
    } else if flags & MSG_SPLICE_PAGES != 0 && size != 0 {
        let _ = reach(Stage::ZcopyMode);
        // SAFETY: The live socket supplies route capabilities.
        if unsafe { bindings::rust_helper_tcp_send_route_sg(sk) } {
            zc = MSG_SPLICE_PAGES;
        }
    }

    if sockc_err == 0 && sockc.dmabuf_id != 0 && (zc != MSG_ZEROCOPY || binding.is_null()) {
        let error = reach(Stage::ZcopyValidate);
        // SAFETY: The live send state remains owned for rollback.
        return unsafe {
            finish_error(
                sk,
                msg,
                flags,
                &mut sockc,
                if error != 0 { error } else { EINVAL },
                uarg,
                binding,
                copied,
                copied_syn,
                mss_now,
                size_goal,
            )
        };
    }

    // SAFETY: The live socket exposes deferred connection state.
    let defer = unsafe { bindings::rust_helper_tcp_send_defer_connect(sk) };
    // SAFETY: The live socket exposes repair state.
    let repair = unsafe { bindings::rust_helper_tcp_send_repair(sk) };
    if (flags & MSG_FASTOPEN != 0 || defer) && !repair {
        let _ = reach(Stage::FastPath);
        // SAFETY: The live socket and message own Fast Open admission.
        let error = unsafe { tcp_sendmsg_fastopen(sk, msg, &mut copied_syn, size, uarg) };
        if error == EINPROGRESS && copied_syn > 0 {
            // SAFETY: Fast Open completed with a positive copied result.
            return unsafe {
                finish_success(
                    sk, msg, copied, copied_syn, uarg, binding, &mut sockc, mss_now, size_goal,
                )
            };
        }
        if error != 0 {
            // SAFETY: The live send state remains owned for rollback.
            return unsafe {
                finish_error(
                    sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn, mss_now,
                    size_goal,
                )
            };
        }
    }

    let mut timeo = unsafe {
        // SAFETY: The live socket selects blocking and timeout policy.
        bindings::rust_helper_tcp_send_sndtimeo(sk, flags & MSG_DONTWAIT != 0)
    };
    let _ = reach(Stage::SocketTimeout);
    let _ = reach(Stage::RateCheck);
    // SAFETY: The live socket records application-limited send state.
    unsafe { bindings::rust_helper_tcp_send_mark_app_limited(sk) };

    // SAFETY: The live socket supplies its transport state.
    let state = unsafe { bindings::rust_helper_tcp_send_state(sk) };
    let _ = reach(Stage::WaitConnect);
    if ((1 << state) & !(TCPF_ESTABLISHED | TCPF_CLOSE_WAIT)) != 0
        // SAFETY: Passive Fast Open permits data before establishment.
        && !unsafe { bindings::rust_helper_tcp_send_passive_fastopen(sk) }
    {
        // SAFETY: The live socket owns the connection wait transition.
        let error = unsafe { bindings::rust_helper_tcp_send_wait_connect(sk, &mut timeo) };
        if error != 0 {
            // SAFETY: The live send state remains owned for rollback.
            return unsafe {
                finish_error(
                    sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn, mss_now,
                    size_goal,
                )
            };
        }
    }

    if repair {
        let _ = reach(Stage::Repair);
        // SAFETY: The live socket supplies its repair queue.
        let queue = unsafe { bindings::rust_helper_tcp_send_repair_queue(sk) };
        if queue == TCP_RECV_QUEUE {
            let _ = reach(Stage::RepairReceive);
            // SAFETY: Repair receive copies into the socket receive queue.
            copied = unsafe { bindings::rust_helper_tcp_send_repair_receive(sk, msg, size) };
            // SAFETY: Repair receive completed with the live send state.
            return unsafe {
                finish_success(sk, msg, copied, copied_syn, uarg, binding, &mut sockc, 0, 0)
            };
        }
        if queue == TCP_NO_QUEUE {
            let error = reach(Stage::RepairValidate);
            // SAFETY: The live send state remains owned for rollback.
            return unsafe {
                finish_error(
                    sk,
                    msg,
                    flags,
                    &mut sockc,
                    if error != 0 { error } else { EINVAL },
                    uarg,
                    binding,
                    copied,
                    copied_syn,
                    mss_now,
                    size_goal,
                )
            };
        }
    }

    if sockc_err != 0 {
        let error = reach(Stage::CookieError);
        // SAFETY: The live send state remains owned for rollback.
        return unsafe {
            finish_error(
                sk,
                msg,
                flags,
                &mut sockc,
                if error != 0 { error } else { sockc_err },
                uarg,
                binding,
                copied,
                copied_syn,
                mss_now,
                size_goal,
            )
        };
    }

    // SAFETY: The locked socket clears its stale poll state.
    unsafe { bindings::rust_helper_tcp_send_clear_async_nospace(sk) };
    let _ = reach(Stage::ClearAsync);
    copied = 0;

    'restart: loop {
        let error = reach(Stage::Restart);
        if error != 0 {
            // SAFETY: The live send state remains owned for rollback.
            return unsafe {
                finish_error(
                    sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn, mss_now,
                    size_goal,
                )
            };
        }
        // SAFETY: The locked socket selects its current MSS and size goal.
        mss_now = unsafe { bindings::tcp_send_mss(sk, &mut size_goal, flags) };
        let _ = reach(Stage::Mss);
        // SAFETY: The locked socket exposes error and shutdown state.
        if unsafe { bindings::rust_helper_tcp_send_socket_error(sk) }
            // SAFETY: The locked socket exposes send-shutdown state.
            || unsafe { bindings::rust_helper_tcp_send_shutdown(sk) }
        {
            let error = reach(Stage::SocketError);
            // SAFETY: The live send state remains owned for rollback.
            return unsafe {
                finish_error(
                    sk,
                    msg,
                    flags,
                    &mut sockc,
                    if error != 0 { error } else { EPIPE },
                    uarg,
                    binding,
                    copied,
                    copied_syn,
                    mss_now,
                    size_goal,
                )
            };
        }

        // SAFETY: The live message supplies its remaining payload length.
        while unsafe { bindings::rust_helper_tcp_send_data_left(msg) } != 0 {
            let _ = reach(Stage::DataLoop);
            // SAFETY: The locked socket supplies its write-queue tail.
            let mut skb = unsafe { bindings::rust_helper_tcp_send_write_tail(sk) };
            let mut copy = if skb.is_null() {
                0
            } else {
                // SAFETY: The live write tail supplies its queued length.
                size_goal - unsafe { bindings::rust_helper_tcp_send_skb_len(skb) } as c_int
            };
            let _ = reach(Stage::QueueTail);
            // SAFETY: The live message and tail supply send tracing.
            unsafe { bindings::rust_helper_tcp_send_trace(sk, msg, skb, size_goal) };
            let _ = reach(Stage::Trace);

            let mut need_new = copy <= 0
                || !skb.is_null()
                    // SAFETY: The live write tail supplies its collapse state.
                    && !unsafe { bindings::rust_helper_tcp_send_can_collapse(sk, skb) }
                || !skb.is_null()
                    // SAFETY: The live write tail supplies fragment compatibility.
                    && !unsafe {
                        bindings::rust_helper_tcp_send_frags_compatible(skb, !binding.is_null())
                    };

            let status = loop {
                if need_new {
                    let _ = reach(Stage::NewSegment);
                    // SAFETY: The locked socket exposes stream memory state.
                    if !unsafe { bindings::rust_helper_tcp_send_stream_memory_free(sk) } {
                        let _ = reach(Stage::MemoryFree);
                        break DATA_WAIT;
                    }
                    if process_backlog >= 16 {
                        process_backlog = 0;
                        let _ = reach(Stage::BacklogFlush);
                        // SAFETY: The locked socket owns backlog flush.
                        if unsafe { bindings::rust_helper_tcp_send_flush_backlog(sk) } {
                            continue 'restart;
                        }
                    }
                    // SAFETY: The locked socket reports empty retransmit and write queues.
                    let first = unsafe { bindings::rust_helper_tcp_send_queues_empty(sk) };
                    // SAFETY: The locked socket owns write skb allocation.
                    skb = unsafe { bindings::rust_helper_tcp_send_alloc_skb(sk, first) };
                    let error = reach(Stage::Allocate);
                    if error != 0 || skb.is_null() {
                        break if error != 0 { error } else { DATA_WAIT };
                    }
                    process_backlog += 1;
                    // SAFETY: The new skb accepts send flags.
                    unsafe { bindings::rust_helper_tcp_send_set_decrypted(skb, flags as c_uint) };
                    // SAFETY: The locked socket admits the new skb.
                    unsafe { bindings::rust_helper_tcp_send_entail(sk, skb) };
                    let _ = reach(Stage::Entail);
                    // SAFETY: The locked socket marks repair packets.
                    unsafe { bindings::rust_helper_tcp_send_mark_repaired(sk, skb) };
                    copy = size_goal;
                }

                // SAFETY: The live message reports remaining payload.
                let left = unsafe { bindings::rust_helper_tcp_send_data_left(msg) };
                let _ = reach(Stage::DataLeft);
                if copy > left as c_int {
                    copy = left as c_int;
                }
                if zc == 0 {
                    let _ = reach(Stage::CopyPath);
                    // SAFETY: The locked socket and skb own a page copy.
                    let status = unsafe {
                        bindings::rust_helper_tcp_send_copy_data(sk, msg, skb, size_goal, &mut copy)
                    };
                    let _ = reach(match status {
                        DATA_WAIT => Stage::CopyRefill,
                        DATA_NEW_SEGMENT => Stage::CopyFrag,
                        _ => Stage::CopyData,
                    });
                    if status == DATA_WAIT {
                        let _ = reach(Stage::CopyDowngrade);
                        let _ = reach(Stage::CopyWmem);
                    } else if status == DATA_PROGRESS {
                        let _ = reach(Stage::CopyComplete);
                    }
                    if status == DATA_NEW_SEGMENT {
                        need_new = true;
                        continue;
                    }
                    break status;
                } else if zc == MSG_ZEROCOPY {
                    let _ = reach(Stage::ZcopyPath);
                    // SAFETY: The live skb starts a pure zerocopy segment.
                    if unsafe { bindings::rust_helper_tcp_send_skb_len(skb) } == 0 {
                        let _ = reach(Stage::ZcopyPure);
                    }
                    // SAFETY: The locked socket and skb own zerocopy admission.
                    let status = unsafe {
                        bindings::rust_helper_tcp_send_zerocopy_data(
                            sk, msg, skb, size_goal, uarg, binding, &mut copy,
                        )
                    };
                    if status == DATA_WAIT {
                        let _ = reach(Stage::ZcopyWmem);
                    } else if status == DATA_NEW_SEGMENT {
                        let _ = reach(Stage::ZcopyData);
                        need_new = true;
                        continue;
                    } else if status == DATA_PROGRESS {
                        let _ = reach(Stage::ZcopyComplete);
                    }
                    break status;
                } else {
                    let _ = reach(Stage::SplicePath);
                    let _ = reach(Stage::SpliceDowngrade);
                    let _ = reach(Stage::SpliceWmem);
                    // SAFETY: The locked socket and skb own splice admission.
                    let status = unsafe {
                        bindings::rust_helper_tcp_send_splice_data(
                            sk,
                            msg,
                            skb,
                            size_goal,
                            flags as c_uint,
                            &mut copy,
                        )
                    };
                    if status == DATA_NEW_SEGMENT {
                        let _ = reach(Stage::SpliceData);
                        need_new = true;
                        continue;
                    }
                    if status == DATA_PROGRESS {
                        let _ = reach(Stage::SpliceComplete);
                    }
                    break status;
                }
            };

            if status == DATA_WAIT {
                let _ = reach(Stage::WaitSpace);
                // SAFETY: The locked socket records temporary no-space state.
                unsafe { bindings::rust_helper_tcp_send_set_nospace(sk) };
                let _ = reach(Stage::WaitNospace);
                // SAFETY: The locked socket removes an empty tail before waiting.
                unsafe { bindings::tcp_remove_empty_skb(sk) };
                let _ = reach(Stage::WaitRemoveEmpty);
                if copied != 0 {
                    // SAFETY: The locked socket pushes completed data before waiting.
                    unsafe {
                        bindings::tcp_push(
                            sk,
                            flags & !MSG_MORE,
                            mss_now,
                            TCP_NAGLE_PUSH,
                            size_goal,
                        );
                    }
                }
                let _ = reach(Stage::WaitPush);
                // SAFETY: The locked socket owns the memory wait.
                let error = unsafe { bindings::rust_helper_tcp_send_wait_memory(sk, &mut timeo) };
                if error != 0 {
                    // SAFETY: The live send state remains owned for rollback.
                    return unsafe {
                        finish_error(
                            sk, msg, flags, &mut sockc, error, uarg, binding, copied, copied_syn,
                            mss_now, size_goal,
                        )
                    };
                }
                let _ = reach(Stage::WaitMemory);
                continue 'restart;
            }
            if status < 0 {
                // SAFETY: The live send state remains owned for rollback.
                return unsafe {
                    finish_error(
                        sk, msg, flags, &mut sockc, status, uarg, binding, copied, copied_syn,
                        mss_now, size_goal,
                    )
                };
            }

            // SAFETY: The completed copy updates the owned write tail.
            unsafe { bindings::rust_helper_tcp_send_commit(sk, skb, copy, copied) };
            let _ = reach(Stage::Commit);
            copied += copy;
            // SAFETY: The live message reports the final payload transition.
            if unsafe { bindings::rust_helper_tcp_send_data_left(msg) } == 0 {
                if flags & MSG_EOR != 0 {
                    // SAFETY: The final owned tail records end-of-record.
                    unsafe { bindings::rust_helper_tcp_send_mark_eor(skb) };
                }
                let _ = reach(Stage::CommitEor);
                // SAFETY: The live send state remains owned for final success.
                return unsafe {
                    finish_success(
                        sk, msg, copied, copied_syn, uarg, binding, &mut sockc, mss_now, size_goal,
                    )
                };
            }
            // SAFETY: The locked socket decides further queue progress.
            if unsafe { bindings::rust_helper_tcp_send_can_continue(sk, skb, size_goal, flags) } {
                let _ = reach(Stage::Continue);
                continue;
            }
            // SAFETY: The locked socket supplies forced-push state.
            if unsafe { bindings::rust_helper_tcp_output_forced_push(sk) } {
                let _ = reach(Stage::ForcePush);
                // SAFETY: The owned tail receives a forced push mark.
                unsafe { bindings::rust_helper_tcp_output_mark_push(sk, skb) };
                // SAFETY: The locked socket dispatches all pending frames.
                unsafe {
                    bindings::__tcp_push_pending_frames(sk, mss_now as c_uint, TCP_NAGLE_PUSH)
                };
            // SAFETY: The locked socket supplies the current send head.
            } else if skb == unsafe { bindings::rust_helper_tcp_output_send_head(sk) } {
                let _ = reach(Stage::PushOne);
                // SAFETY: The locked socket dispatches its single send head.
                unsafe { bindings::tcp_push_one(sk, mss_now as c_uint) };
            }
        }
        break;
    }

    // SAFETY: The live send state remains owned for final success.
    unsafe {
        finish_success(
            sk, msg, copied, copied_syn, uarg, binding, &mut sockc, mss_now, size_goal,
        )
    }
}

/// Sends data through TCP Fast Open.
///
/// # Safety
///
/// `sk` must be live and locked. `msg` and `copied` must remain writable for
/// the complete connection transition.
#[export]
unsafe extern "C" fn tcp_sendmsg_fastopen(
    sk: *mut Sock,
    msg: *mut Msg,
    copied: *mut c_int,
    size: usize,
    uarg: *mut Uarg,
) -> c_int {
    let error = reach(Stage::FastEntry);
    if error != 0 {
        return error;
    }
    let error = reach(Stage::FastFeature);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket and message validate Fast Open admission.
    let error = unsafe { bindings::rust_helper_tcp_send_fastopen_check(sk, msg) };
    if error != 0 {
        return error;
    }
    let error = reach(Stage::FastExisting);
    if error != 0 {
        return error;
    }
    let error = reach(Stage::FastAlloc);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket owns the Fast Open request allocation.
    let error = unsafe { bindings::rust_helper_tcp_send_fastopen_alloc(sk, msg, size, uarg) };
    if error != 0 {
        return error;
    }
    let error = reach(Stage::FastInstall);
    if error != 0 {
        let mut ignored = 0;
        // SAFETY: The allocated request must be released on this rollback.
        unsafe { bindings::rust_helper_tcp_send_fastopen_complete(sk, &mut ignored) };
        return error;
    }
    let error = reach(Stage::FastConnect);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket owns deferred connection publication.
    let error = unsafe { bindings::rust_helper_tcp_send_fastopen_connect(sk) };
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket owns its stream connect transaction.
    let error = unsafe { bindings::rust_helper_tcp_send_fastopen_stream(sk, msg) };
    let _ = reach(Stage::FastStreamConnect);
    // SAFETY: A surviving request supplies copied bytes and cleanup.
    if unsafe { bindings::rust_helper_tcp_send_fastopen_complete(sk, copied) } {
        let _ = reach(Stage::FastComplete);
    }
    error
}

/// Marks a send gap as application-limited.
///
/// # Safety
///
/// `sk` must remain live for the complete accounting transition.
#[export]
unsafe extern "C" fn tcp_rate_check_app_limited(sk: *mut Sock) {
    let _ = reach(Stage::RateEntry);
    // SAFETY: The live socket supplies its send and congestion state.
    if unsafe { bindings::rust_helper_tcp_send_mark_app_limited(sk) } {
        let _ = reach(Stage::RateWindow);
        let _ = reach(Stage::RateSet);
    }
}

/// Runs a TCP send under the socket lock.
///
/// # Safety
///
/// `sk` and `msg` must remain live for the complete send transaction.
#[export]
unsafe extern "C" fn tcp_sendmsg(sk: *mut Sock, msg: *mut Msg, size: usize) -> c_int {
    let mut error = reach(Stage::Entry);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller transfers the socket lock transaction here.
    unsafe { bindings::rust_helper_tcp_send_lock(sk) };
    error = reach(Stage::Lock);
    if error == 0 {
        // SAFETY: The locked socket owns the complete send transaction.
        error = unsafe { tcp_sendmsg_locked(sk, msg, size) };
        let _ = reach(Stage::Locked);
    }
    // SAFETY: This balances the socket lock.
    unsafe { bindings::rust_helper_tcp_send_unlock(sk) };
    let _ = reach(Stage::Unlock);
    error
}

/// Pushes pending uncorked TCP data before splice completion.
///
/// # Safety
///
/// `socket` must remain live for the complete splice operation.
#[export]
unsafe extern "C" fn tcp_splice_eof(socket: *mut Socket) {
    let _ = reach(Stage::SpliceEntry);
    // SAFETY: The live socket owns a live TCP socket.
    let sk = unsafe { (*socket).sk };
    // SAFETY: The live socket supplies its current write tail.
    if !unsafe { bindings::rust_helper_tcp_send_splice_tail(sk) } {
        return;
    }
    let _ = reach(Stage::SpliceTail);
    // SAFETY: Splice completion serializes pending publication.
    unsafe { bindings::rust_helper_tcp_send_lock(sk) };
    let error = reach(Stage::SpliceLock);
    if error == 0 {
        let mut size_goal = 0;
        // SAFETY: The locked socket selects its current MSS.
        let mss_now = unsafe { bindings::tcp_send_mss(sk, &mut size_goal, 0) };
        let _ = reach(Stage::SpliceMss);
        // SAFETY: The locked socket supplies its Nagle policy.
        let nonagle = unsafe { bindings::rust_helper_tcp_send_nonagle(sk) };
        // SAFETY: The locked socket publishes pending uncorked data.
        unsafe { bindings::tcp_push(sk, 0, mss_now, nonagle, size_goal) };
        let _ = reach(Stage::SplicePush);
    }
    // SAFETY: This balances the socket lock.
    unsafe { bindings::rust_helper_tcp_send_unlock(sk) };
}

/// Completes a successful send and releases temporary allocations.
///
/// # Safety
///
/// All pointers must remain live until their matching helper returns.
#[allow(clippy::too_many_arguments)]
unsafe fn finish_success(
    sk: *mut Sock,
    msg: *mut Msg,
    copied: c_int,
    copied_syn: c_int,
    uarg: *mut Uarg,
    binding: *mut Binding,
    sockc: &mut Cookie,
    mss_now: c_int,
    size_goal: c_int,
) -> c_int {
    if copied != 0 {
        // SAFETY: The live socket records optional transmit timestamps.
        unsafe { bindings::rust_helper_tcp_send_timestamp(sk, sockc) };
        let _ = reach(Stage::Timestamp);
        // SAFETY: The live socket supplies its Nagle policy.
        let nonagle = unsafe { bindings::rust_helper_tcp_send_nonagle(sk) };
        // SAFETY: The locked socket publishes all completed payload.
        unsafe { bindings::tcp_push(sk, (*msg).msg_flags as c_int, mss_now, nonagle, size_goal) };
        let _ = reach(Stage::OutPush);
    }
    // SAFETY: This completes the release for the same live send transaction.
    unsafe { release_allocations(msg, uarg, binding) };
    let _ = reach(Stage::Done);
    copied + copied_syn
}

/// Completes a failed send without abandoning partial progress.
///
/// # Safety
///
/// All pointers must remain live until their matching helper returns.
#[allow(clippy::too_many_arguments)]
unsafe fn finish_error(
    sk: *mut Sock,
    msg: *mut Msg,
    flags: c_int,
    sockc: &mut Cookie,
    error: c_int,
    uarg: *mut Uarg,
    binding: *mut Binding,
    copied: c_int,
    copied_syn: c_int,
    mss_now: c_int,
    size_goal: c_int,
) -> c_int {
    // SAFETY: The locked socket removes an empty write tail.
    unsafe { bindings::tcp_remove_empty_skb(sk) };
    let _ = reach(Stage::ErrorRemove);
    if copied + copied_syn != 0 {
        let _ = reach(Stage::ErrorRetry);
        let _ = reach(Stage::Partial);
        // SAFETY: Partial progress reuses the live send state for success.
        return unsafe {
            finish_success(
                sk, msg, copied, copied_syn, uarg, binding, sockc, mss_now, size_goal,
            )
        };
    }

    if !uarg.is_null() {
        // SAFETY: The live request is owned only when it is not pinned by msg.
        if !unsafe { bindings::rust_helper_tcp_send_uarg_owned(msg, uarg) } {
            // SAFETY: The failed send aborts its private zerocopy request.
            unsafe { bindings::rust_helper_tcp_send_uarg_abort(uarg) };
        }
    }
    let _ = reach(Stage::ErrorAbort);
    // SAFETY: The locked socket converts the transport error.
    let error = unsafe { bindings::sk_stream_error(sk, flags, error) };
    if error == EAGAIN {
        // SAFETY: The locked socket wakes a possible edge-trigger waiter.
        unsafe { bindings::rust_helper_tcp_send_error_wake(sk) };
        let _ = reach(Stage::ErrorWake);
    }
    if !binding.is_null() {
        // SAFETY: This send owns the resolved devmem binding.
        unsafe { bindings::rust_helper_tcp_send_binding_put(binding) };
    }
    let _ = reach(Stage::ErrorReturn);
    error
}

/// Releases temporary send allocations in rollback order.
///
/// # Safety
///
/// `msg`, `uarg`, and `binding` must describe one live send transaction.
unsafe fn release_allocations(msg: *mut Msg, uarg: *mut Uarg, binding: *mut Binding) {
    // SAFETY: The live message and request expose their ownership relation.
    if !uarg.is_null() && !unsafe { bindings::rust_helper_tcp_send_uarg_owned(msg, uarg) } {
        // SAFETY: The private zerocopy request remains owned by this send.
        unsafe { bindings::rust_helper_tcp_send_uarg_put(uarg) };
        let _ = reach(Stage::UargPut);
    }
    if !binding.is_null() {
        // SAFETY: This send owns the resolved devmem binding.
        unsafe { bindings::rust_helper_tcp_send_binding_put(binding) };
        let _ = reach(Stage::BindingPut);
    }
}

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
/// Resets native send test counters.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_send_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
/// Arms the next native send failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native send stage.
#[export]
unsafe extern "C" fn rust_tcp_send_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
/// Returns one native send stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_send_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_SEND_STATE_KUNIT_TEST)]
/// Returns the native send injected-failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_send_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
