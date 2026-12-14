// SPDX-License-Identifier: GPL-2.0-only

//! Native generic XDP action selection and transmit ownership.
//!
//! Rust owns the action table, invalid and abort diagnostics, network context
//! lifetime, redirect failure handling, and the final socket-buffer decision.
//! C retains skb preparation, BPF execution, redirect queues, transmit locks,
//! driver callbacks, tracepoints, statistics, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

type BpfNetContext = bindings::bpf_net_context;
type BpfProg = bindings::bpf_prog;
type NetDevice = bindings::net_device;
type NetdevQueue = bindings::netdev_queue;
type Skb = bindings::sk_buff;
type XdpBuff = bindings::xdp_buff;

const XDP_ABORTED: u32 = bindings::xdp_action_XDP_ABORTED;
const XDP_DROP: u32 = bindings::xdp_action_XDP_DROP;
const XDP_PASS: u32 = bindings::xdp_action_XDP_PASS;
const XDP_TX: u32 = bindings::xdp_action_XDP_TX;
const XDP_REDIRECT: u32 = bindings::xdp_action_XDP_REDIRECT;

const DROP_NOT_SPECIFIED: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as c_uint;
const DROP_XDP: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_XDP as c_uint;

#[repr(u32)]
#[derive(Clone, Copy, Eq, PartialEq)]
enum Disposition {
    Pass = 0,
    Drop = 1,
    Redirect = 2,
    Transmit = 3,
}

#[derive(Clone, Copy)]
struct Decision {
    final_action: u32,
    disposition: Disposition,
    free_owned: bool,
    warn: bool,
    exception: bool,
}

impl Decision {
    fn classify(act: u32, redirect_error: c_int) -> Self {
        match act {
            XDP_PASS => Self {
                final_action: XDP_PASS,
                disposition: Disposition::Pass,
                free_owned: false,
                warn: false,
                exception: false,
            },
            XDP_TX => Self {
                final_action: XDP_DROP,
                disposition: Disposition::Transmit,
                free_owned: false,
                warn: false,
                exception: false,
            },
            XDP_REDIRECT => Self {
                final_action: XDP_DROP,
                disposition: Disposition::Redirect,
                free_owned: redirect_error != 0,
                warn: false,
                exception: false,
            },
            XDP_DROP => Self {
                final_action: XDP_DROP,
                disposition: Disposition::Drop,
                free_owned: true,
                warn: false,
                exception: false,
            },
            XDP_ABORTED => Self {
                final_action: XDP_DROP,
                disposition: Disposition::Drop,
                free_owned: true,
                warn: false,
                exception: true,
            },
            _ => Self {
                final_action: XDP_DROP,
                disposition: Disposition::Drop,
                free_owned: true,
                warn: true,
                exception: true,
            },
        }
    }
}

fn net_ctx_set(context: *mut BpfNetContext) -> *mut BpfNetContext {
    // SAFETY: The caller supplies writable stack storage for one context.
    unsafe { bindings::rust_helper_xdp_action_net_ctx_set(context) }
}

fn net_ctx_clear(context: *mut BpfNetContext) {
    // SAFETY: `context` is the result of the matching set operation.
    unsafe { bindings::rust_helper_xdp_action_net_ctx_clear(context) };
}

fn run_receive(pskb: *mut *mut Skb, xdp: *mut XdpBuff, prog: *const BpfProg) -> u32 {
    // SAFETY: The production caller supplies a writable skb pointer, XDP stack
    // storage, and a live program protected by the receive path.
    unsafe { bindings::rust_helper_xdp_action_receive(pskb, xdp, prog) }
}

fn generic_redirect(
    dev: *mut NetDevice,
    skb: *mut Skb,
    xdp: *mut XdpBuff,
    prog: *const BpfProg,
) -> c_int {
    // SAFETY: The caller transfers the live skb to the selected redirect path.
    unsafe { bindings::rust_helper_xdp_action_generic_redirect(dev, skb, xdp, prog) }
}

fn skb_dev(skb: *const Skb) -> *mut NetDevice {
    // SAFETY: The caller supplies a live skb with an attached device.
    unsafe { bindings::rust_helper_xdp_action_skb_dev(skb) }
}

fn warn(dev: *const NetDevice, prog: *const BpfProg, act: u32) {
    // SAFETY: The action dispatcher supplies the live device and program.
    unsafe { bindings::rust_helper_xdp_action_warn(dev, prog, act) };
}

fn trace_exception(dev: *const NetDevice, prog: *const BpfProg, act: u32) {
    // SAFETY: The action dispatcher supplies the live device and program.
    unsafe { bindings::rust_helper_xdp_action_trace_exception(dev, prog, act) };
}

/// Drops one owned socket buffer and clears the caller's pointer.
///
/// # Safety
///
/// `pskb` must permit a write, and `*pskb` must be null or one owned socket
/// buffer. `prog` must be live when a diagnostic can be emitted.
unsafe fn finish_drop(pskb: *mut *mut Skb, prog: *const BpfProg, act: u32, decision: Decision) {
    // SAFETY: The caller supplies a writable pointer to the owned buffer.
    let skb = unsafe { *pskb };
    if skb.is_null() {
        return;
    }
    let dev = skb_dev(skb);
    if decision.warn {
        warn(dev, prog, act);
    }
    if decision.exception {
        trace_exception(dev, prog, act);
    }
    // SAFETY: This path owns the final reference to the socket buffer.
    unsafe {
        bindings::rust_helper_xdp_action_drop(skb, DROP_NOT_SPECIFIED);
        *pskb = ptr::null_mut();
    }
}

fn tx_pick(dev: *mut NetDevice, skb: *mut Skb) -> *mut NetdevQueue {
    // SAFETY: The caller supplies a live device and owned transmit buffer.
    unsafe { bindings::rust_helper_xdp_action_tx_pick(dev, skb) }
}

fn tx_cpu() -> c_int {
    // SAFETY: Device transmission requires a stable current CPU.
    unsafe { bindings::rust_helper_xdp_action_tx_cpu() }
}

fn tx_lock(dev: *mut NetDevice, txq: *mut NetdevQueue, cpu: c_int) {
    // SAFETY: The caller supplies the selected device queue and current CPU.
    unsafe { bindings::rust_helper_xdp_action_tx_lock(dev, txq, cpu) };
}

fn tx_unlock(dev: *mut NetDevice, txq: *mut NetdevQueue) {
    // SAFETY: This pairs with the immediately preceding hard transmit lock.
    unsafe { bindings::rust_helper_xdp_action_tx_unlock(dev, txq) };
}

fn tx_ready(txq: *const NetdevQueue) -> bool {
    // SAFETY: The queue remains locked and live for this query.
    unsafe { bindings::rust_helper_xdp_action_tx_ready(txq) }
}

fn tx_start(skb: *mut Skb, dev: *mut NetDevice, txq: *mut NetdevQueue) -> c_int {
    // SAFETY: The queue is locked and the driver consumes or retains the skb
    // according to the transmit return contract.
    unsafe { bindings::rust_helper_xdp_action_tx_start(skb, dev, txq) }
}

fn tx_complete(rc: c_int) -> bool {
    // SAFETY: The value is the return from the paired transmit operation.
    unsafe { bindings::rust_helper_xdp_action_tx_complete(rc) }
}

fn tx_drop(dev: *mut NetDevice, skb: *mut Skb, prog: *const BpfProg) {
    // SAFETY: This path owns the final reference after an unsent transmit.
    unsafe { bindings::rust_helper_xdp_action_tx_drop(dev, skb, prog) };
}

/// Transmits one generic-XDP frame after bypassing the qdisc.
///
/// # Safety
///
/// `skb` must be a live owned buffer. `xdp_prog` must remain live for the call.
#[export]
unsafe extern "C" fn generic_xdp_tx(skb: *mut Skb, xdp_prog: *const BpfProg) {
    let dev = skb_dev(skb);
    let txq = tx_pick(dev, skb);
    let cpu = tx_cpu();
    let mut free_skb = true;

    tx_lock(dev, txq, cpu);
    if tx_ready(txq) {
        let rc = tx_start(skb, dev, txq);
        if tx_complete(rc) {
            free_skb = false;
        }
    }
    tx_unlock(dev, txq);

    if free_skb {
        tx_drop(dev, skb, xdp_prog);
    }
}

/// Runs generic XDP and owns the action, context, and socket-buffer result.
///
/// # Safety
///
/// `xdp_prog` must be null or remain live for the call. `pskb` must permit a
/// write and must contain one owned skb when `xdp_prog` is non-null.
#[export]
unsafe extern "C" fn do_xdp_generic(xdp_prog: *const BpfProg, pskb: *mut *mut Skb) -> c_int {
    if xdp_prog.is_null() {
        return XDP_PASS as c_int;
    }

    let mut context = MaybeUninit::<BpfNetContext>::uninit();
    let mut xdp = MaybeUninit::<XdpBuff>::uninit();
    let bpf_net_ctx = net_ctx_set(context.as_mut_ptr());
    let act = run_receive(pskb, xdp.as_mut_ptr(), xdp_prog);
    let mut decision = Decision::classify(act, 0);

    match decision.disposition {
        Disposition::Pass => {
            net_ctx_clear(bpf_net_ctx);
            decision.final_action as c_int
        }
        Disposition::Drop => {
            // The original receive helper releases action drops while its BPF
            // network context is still active.
            // SAFETY: This path owns the action-dropped socket buffer.
            unsafe { finish_drop(pskb, xdp_prog, act, decision) };
            net_ctx_clear(bpf_net_ctx);
            decision.final_action as c_int
        }
        Disposition::Redirect => {
            // SAFETY: `pskb` contains the live frame selected for redirect.
            let skb = unsafe { *pskb };
            let err = generic_redirect(skb_dev(skb), skb, xdp.as_mut_ptr(), xdp_prog);
            decision = Decision::classify(act, err);
            net_ctx_clear(bpf_net_ctx);
            if decision.free_owned && !skb.is_null() {
                // SAFETY: A failed redirect leaves the skb owned by this path.
                unsafe {
                    bindings::rust_helper_xdp_action_drop(skb, DROP_XDP);
                    *pskb = ptr::null_mut();
                }
            } else {
                // SAFETY: A successful redirect transferred skb ownership.
                unsafe { *pskb = ptr::null_mut() };
            }
            decision.final_action as c_int
        }
        Disposition::Transmit => {
            // SAFETY: `pskb` contains the live frame selected for direct TX.
            let skb = unsafe { *pskb };
            // SAFETY: The direct TX path consumes or transmits the buffer.
            unsafe { generic_xdp_tx(skb, xdp_prog) };
            net_ctx_clear(bpf_net_ctx);
            // SAFETY: The TX path transferred skb ownership.
            unsafe { *pskb = ptr::null_mut() };
            decision.final_action as c_int
        }
    }
}

#[cfg(CONFIG_XDP_ACTION_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_xdp_action_test_plan(
    act: u32,
    redirect_error: c_int,
    plan: *mut bindings::rust_xdp_action_test_plan,
) -> bool {
    if plan.is_null() {
        return false;
    }
    let decision = Decision::classify(act, redirect_error);
    // SAFETY: The test supplies writable output storage.
    unsafe {
        (*plan).final_action = decision.final_action;
        (*plan).disposition = decision.disposition as u32;
        (*plan).free_owned = decision.free_owned;
        (*plan).warn = decision.warn;
        (*plan).exception = decision.exception;
    }
    true
}

#[cfg(CONFIG_XDP_ACTION_STATE_KUNIT_TEST)]
#[no_mangle]
/// Releases one owned skb reference through the focused drop path.
///
/// # Safety
///
/// `pskb` must permit a write, and `*pskb` must be null or one owned socket
/// buffer. `xdp_prog` must be live when a diagnostic can be emitted.
unsafe extern "C" fn rust_xdp_action_test_drop(
    pskb: *mut *mut Skb,
    xdp_prog: *const BpfProg,
    act: u32,
) {
    let decision = Decision::classify(act, 0);
    if decision.disposition != Disposition::Drop {
        return;
    }
    // SAFETY: The focused test transfers one owned skb reference.
    unsafe { finish_drop(pskb, xdp_prog, act, decision) };
}
