// SPDX-License-Identifier: GPL-2.0-only

//! Native netlink message construction, acknowledgment, receive, and notify
//! state.
//!
//! Rust owns message admission, ACK construction and rollback, request-stream
//! validation, ACK dispatch, and notification fan-out selection. C retains
//! socket-buffer storage, transport delivery, extended-ACK encoding, and
//! callback and user ABI boundaries.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::mem::size_of;
use core::ptr;
use macros::export;

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type ExtAck = bindings::netlink_ext_ack;
type NlmsgErr = bindings::nlmsgerr;
type NlmsgHdr = bindings::nlmsghdr;
type SkBuff = bindings::sk_buff;
type Sock = bindings::sock;

type ReceiveCallback =
    Option<unsafe extern "C" fn(*mut SkBuff, *mut NlmsgHdr, *mut ExtAck) -> c_int>;

const HEADER_LEN: usize = (size_of::<NlmsgHdr>() + 3) & !3;
const ALIGNMENT: usize = 4;

#[repr(u32)]
enum Stage {
    Put,
    Ack,
    Receive,
    Notify,
}

#[repr(u32)]
#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
enum FailureStage {
    AckEntry = bindings::RUST_NETLINK_MESSAGE_TEST_ACK,
    AckRollback = bindings::RUST_NETLINK_MESSAGE_TEST_FAIL_ACK_ROLLBACK,
}

#[cfg(not(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST))]
enum FailureStage {
    AckEntry,
    AckRollback,
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_NETLINK_MESSAGE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn injected_failure(stage: FailureStage) -> bool {
    #[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
    if FAIL_STAGE
        .compare_exchange(stage as u32, u32::MAX, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    let _ = stage;
    false
}

fn aligned_len(len: usize) -> Option<usize> {
    len.checked_add(ALIGNMENT - 1)
        .map(|len| len & !(ALIGNMENT - 1))
}

fn total_size(payload: usize) -> Option<usize> {
    aligned_len(HEADER_LEN.checked_add(payload)?)
}

fn skb_len(skb: *const SkBuff) -> u32 {
    // SAFETY: The caller passes the live socket buffer being inspected.
    unsafe { bindings::rust_helper_netlink_message_skb_len(skb) }
}

fn skb_tailroom(skb: *const SkBuff) -> u32 {
    // SAFETY: The caller passes the live socket buffer being inspected.
    unsafe { bindings::rust_helper_netlink_message_skb_tailroom(skb) }
}

fn cb_sk(skb: *const SkBuff) -> *mut Sock {
    // SAFETY: The caller supplies an input skb with retained netlink context.
    unsafe { bindings::rust_helper_netlink_message_cb_sk(skb) }
}

fn input_sk(skb: *const SkBuff) -> *mut Sock {
    // SAFETY: The caller supplies an input skb with retained socket ownership.
    unsafe { bindings::rust_helper_netlink_message_skb_sock(skb) }
}

fn cb_portid(skb: *const SkBuff) -> u32 {
    // SAFETY: The caller supplies an input skb with retained netlink context.
    unsafe { bindings::rust_helper_netlink_message_cb_portid(skb) }
}

fn cap_ack(sk: *mut Sock) -> bool {
    // SAFETY: The caller passes the retained netlink socket for the request.
    unsafe { bindings::rust_helper_netlink_message_cap_ack(sk) }
}

fn ack_tlv_len(in_skb: *const SkBuff, err: c_int, extack: *const ExtAck) -> usize {
    // SAFETY: The input skb, error, and optional extack describe one ACK.
    unsafe { bindings::rust_helper_netlink_message_ack_tlv_len(in_skb, err, extack) }
}

fn ack_tlv_fill(skb: *mut SkBuff, nlh: *const NlmsgHdr, err: c_int, extack: *const ExtAck) {
    // SAFETY: The skb has the space reported by ack_tlv_len(), and the message
    // and extack outlive the retained encoding operation.
    unsafe { bindings::rust_helper_netlink_message_ack_fill(skb, nlh, err, extack) };
}

fn set_ack_error(sk: *mut Sock) {
    // SAFETY: The caller supplies the retained netlink socket for this ACK.
    unsafe {
        bindings::rust_helper_netlink_message_set_error(sk, bindings::ENOBUFS as c_int);
    }
}

/// Writes one aligned netlink message header and its reserved payload.
///
/// # Safety
///
/// `skb` must be live and retain enough tailroom for the aligned message.
unsafe fn put_message(
    skb: *mut SkBuff,
    portid: u32,
    seq: u32,
    message_type: c_int,
    payload: c_int,
    flags: c_int,
) -> *mut NlmsgHdr {
    let payload = payload as usize;
    let Some(message_len) = HEADER_LEN.checked_add(payload) else {
        return ptr::null_mut();
    };
    let Some(aligned) = aligned_len(message_len) else {
        return ptr::null_mut();
    };
    let Ok(aligned_u32) = c_uint::try_from(aligned) else {
        return ptr::null_mut();
    };

    // SAFETY: The caller guarantees enough tailroom for the aligned message.
    let nlh = unsafe {
        bindings::rust_helper_netlink_message_skb_put(skb, aligned_u32).cast::<NlmsgHdr>()
    };
    if nlh.is_null() {
        return nlh;
    }

    // SAFETY: skb_put() returned a writable header and payload region.
    unsafe {
        (*nlh).nlmsg_type = message_type as u16;
        (*nlh).nlmsg_len = message_len as u32;
        (*nlh).nlmsg_flags = flags as u16;
        (*nlh).nlmsg_pid = portid;
        (*nlh).nlmsg_seq = seq;
        if aligned != message_len {
            ptr::write_bytes(nlh.cast::<u8>().add(message_len), 0, aligned - message_len);
        }
    }
    nlh
}

/// Frees one unpublished acknowledgment socket buffer.
///
/// # Safety
///
/// `skb` must be null or own one unpublished socket-buffer allocation.
unsafe fn free_ack(skb: *mut SkBuff) {
    if !skb.is_null() {
        // SAFETY: The ACK path owns this unpublished skb.
        unsafe { bindings::rust_helper_netlink_message_skb_free(skb) };
    }
}

/// Adds a netlink message header and reserved payload to an skb.
///
/// # Safety
///
/// `skb` must be live and have enough tailroom for the aligned message.
#[export]
unsafe extern "C" fn __nlmsg_put(
    skb: *mut SkBuff,
    portid: u32,
    seq: u32,
    message_type: c_int,
    len: c_int,
    flags: c_int,
) -> *mut NlmsgHdr {
    record(Stage::Put);
    // SAFETY: The production caller owns the tailroom contract.
    unsafe { put_message(skb, portid, seq, message_type, len, flags) }
}

/// Builds and unicasts one netlink acknowledgment.
///
/// # Safety
///
/// `in_skb` and `nlh` must describe one live request. `in_skb` must retain a
/// live netlink socket and port ID. `extack` must be null or valid for the
/// duration of this call.
#[export]
unsafe extern "C" fn netlink_ack(
    in_skb: *mut SkBuff,
    nlh: *mut NlmsgHdr,
    err: c_int,
    extack: *const ExtAck,
) {
    record(Stage::Ack);

    let ack_error_sk = cb_sk(in_skb);
    if injected_failure(FailureStage::AckEntry) {
        set_ack_error(ack_error_sk);
        return;
    }

    let mut payload = size_of::<NlmsgErr>();
    let mut flags = 0u32;
    // SAFETY: The caller supplies a live request header.
    let original_len = unsafe { (*nlh).nlmsg_len }.saturating_sub(HEADER_LEN as u32) as usize;

    if err != 0 && !cap_ack(ack_error_sk) {
        let Some(next_payload) = payload.checked_add(original_len) else {
            set_ack_error(ack_error_sk);
            return;
        };
        payload = next_payload;
    } else {
        flags |= bindings::NLM_F_CAPPED;
    }

    let tlv_len = ack_tlv_len(in_skb, err, extack);
    let Some(total_payload) = payload.checked_add(tlv_len) else {
        set_ack_error(ack_error_sk);
        return;
    };
    let Some(allocation) = total_size(total_payload).and_then(|size| c_uint::try_from(size).ok())
    else {
        set_ack_error(ack_error_sk);
        return;
    };
    if tlv_len != 0 {
        flags |= bindings::NLM_F_ACK_TLVS;
    }

    // SAFETY: The allocation primitive returns an unpublished socket buffer.
    let skb = unsafe {
        bindings::rust_helper_netlink_message_alloc_skb(allocation as usize, bindings::GFP_KERNEL)
    };
    if skb.is_null() || skb_tailroom(skb) < allocation {
        // SAFETY: The allocation primitive owns a null or unpublished skb.
        unsafe { free_ack(skb) };
        set_ack_error(ack_error_sk);
        return;
    }

    // SAFETY: The unpublished skb has tailroom for this header and payload.
    let rep = unsafe {
        put_message(
            skb,
            cb_portid(in_skb),
            (*nlh).nlmsg_seq,
            bindings::NLMSG_ERROR as c_int,
            size_of::<NlmsgErr>() as c_int,
            flags as c_int,
        )
    };
    if rep.is_null() {
        // SAFETY: The failed put leaves the unpublished skb owned here.
        unsafe { free_ack(skb) };
        set_ack_error(ack_error_sk);
        return;
    }

    // SAFETY: `rep` has space for one nlmsgerr payload.
    let errmsg = unsafe { rep.add(1).cast::<NlmsgErr>() };
    // SAFETY: The ACK owns a writable header and error payload.
    unsafe {
        (*errmsg).error = err;
        (*errmsg).msg = *nlh;
    }
    if injected_failure(FailureStage::AckRollback) {
        // SAFETY: The failure occurs before the partial ACK is published.
        unsafe { free_ack(skb) };
        set_ack_error(ack_error_sk);
        return;
    }

    if flags & bindings::NLM_F_CAPPED == 0 {
        let Some(appended) = aligned_len(original_len) else {
            // SAFETY: The failed append leaves the unpublished skb owned here.
            unsafe { free_ack(skb) };
            set_ack_error(ack_error_sk);
            return;
        };
        if skb_tailroom(skb) < appended as u32 {
            // SAFETY: The failed append leaves the unpublished skb owned here.
            unsafe { free_ack(skb) };
            set_ack_error(ack_error_sk);
            return;
        }

        // SAFETY: The allocated skb retains space for the aligned request
        // payload, which is copied before it is published to the tail.
        unsafe {
            let tail = bindings::rust_helper_netlink_message_skb_tail(skb).cast::<u8>();
            ptr::copy_nonoverlapping(nlh.cast::<u8>().add(HEADER_LEN), tail, original_len);
            ptr::write_bytes(tail.add(original_len), 0, appended - original_len);
            bindings::rust_helper_netlink_message_skb_put(skb, appended as c_uint);
        }
    }

    if tlv_len != 0 {
        ack_tlv_fill(skb, nlh, err, extack);
    }

    // SAFETY: The tail pointer marks the end of the completed ACK.
    unsafe {
        let tail = bindings::rust_helper_netlink_message_skb_tail(skb).cast::<u8>();
        (*rep).nlmsg_len = tail.offset_from(rep.cast::<u8>()) as u32;
        bindings::rust_helper_netlink_message_unicast(input_sk(in_skb), skb, cb_portid(in_skb));
    }
}

/// Validates and dispatches one stream of netlink requests.
///
/// # Safety
///
/// `skb` must be a live input socket buffer with retained netlink context.
/// `cb` must remain callable for the duration of the message stream.
#[export]
unsafe extern "C" fn netlink_rcv_skb(skb: *mut SkBuff, cb: ReceiveCallback) -> c_int {
    record(Stage::Receive);
    let Some(cb) = cb else {
        return -(bindings::EINVAL as c_int);
    };

    while skb_len(skb) >= HEADER_LEN as u32 {
        // SAFETY: The socket buffer contains a complete header at this point.
        let nlh = unsafe { bindings::rust_helper_netlink_message_hdr(skb).cast::<NlmsgHdr>() };
        if nlh.is_null() {
            return 0;
        }

        // SAFETY: The current header is readable until the next skb_pull().
        let (message_len, message_flags, message_type) = unsafe {
            (
                (*nlh).nlmsg_len as usize,
                u32::from((*nlh).nlmsg_flags),
                u32::from((*nlh).nlmsg_type),
            )
        };
        if message_len < HEADER_LEN || skb_len(skb) < message_len as u32 {
            return 0;
        }

        // SAFETY: The callback receives the retained input and can observe
        // only this live message.
        let mut extack: ExtAck = unsafe { core::mem::zeroed() };
        let mut err = 0;
        if message_flags & bindings::NLM_F_REQUEST != 0 && message_type >= bindings::NLMSG_MIN_TYPE
        {
            // SAFETY: The caller supplies a valid receive callback.
            err = unsafe { cb(skb, nlh, &mut extack) };
            if err == -(bindings::EINTR as c_int) {
                let msglen = aligned_len(message_len)
                    .unwrap_or(message_len)
                    .min(skb_len(skb) as usize);
                // SAFETY: The pull length is bounded by the current skb length.
                unsafe { bindings::rust_helper_netlink_message_skb_pull(skb, msglen as c_uint) };
                continue;
            }
        }

        if message_flags & bindings::NLM_F_ACK != 0 || err != 0 {
            // SAFETY: The input and header remain live for ACK construction.
            unsafe { netlink_ack(skb, nlh, err, &extack) };
        }

        let msglen = aligned_len(message_len)
            .unwrap_or(message_len)
            .min(skb_len(skb) as usize);
        // SAFETY: The pull length is bounded by the current skb length.
        unsafe { bindings::rust_helper_netlink_message_skb_pull(skb, msglen as c_uint) };
    }

    0
}

/// Delivers one notification to a multicast group, a report port, or both.
///
/// # Safety
///
/// `sk` must be live. `skb` must retain a complete notification message and
/// follow the ownership contract of the selected unicast or multicast path.
#[export]
unsafe extern "C" fn nlmsg_notify(
    sk: *mut Sock,
    skb: *mut SkBuff,
    portid: u32,
    group: c_uint,
    report: c_int,
    flags: bindings::gfp_t,
) -> c_int {
    record(Stage::Notify);
    let mut err = 0;

    if group != 0 {
        let mut exclude_portid = 0;
        if report != 0 {
            // SAFETY: The caller transfers one extra skb reference to report.
            unsafe { bindings::rust_helper_netlink_message_skb_users_inc(skb) };
            exclude_portid = portid;
        }

        // SAFETY: The delivery primitive consumes one skb reference.
        err = unsafe {
            bindings::rust_helper_netlink_message_multicast(sk, skb, exclude_portid, group, flags)
        };
        if err == -(bindings::ESRCH as c_int) {
            err = 0;
        }
    }

    if report != 0 {
        // SAFETY: The reporting path consumes the remaining skb reference.
        let report_err = unsafe { bindings::rust_helper_netlink_message_unicast(sk, skb, portid) };
        if err == 0 {
            err = report_err;
        }
    }

    err
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_netlink_message_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_netlink_message_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_netlink_message_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_netlink_message_test_fail_next(stage: u32) {
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_netlink_message_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    record(match stage {
        bindings::RUST_NETLINK_MESSAGE_TEST_PUT => Stage::Put,
        bindings::RUST_NETLINK_MESSAGE_TEST_ACK => Stage::Ack,
        bindings::RUST_NETLINK_MESSAGE_TEST_RECEIVE => Stage::Receive,
        _ => Stage::Notify,
    });
    true
}
