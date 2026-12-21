// SPDX-License-Identifier: GPL-2.0

//! Native signal queue and signal-set state.
//!
//! Rust directly defines signal-set membership, construction, pending-state
//! initialization, and signal-number validation. C retains the signal-set and
//! pending layouts, the intrusive list primitive, and architecture overrides.

use crate::bindings;
use crate::ffi::{c_int, c_uint};

type Pending = bindings::sigpending;
type SignalSet = bindings::sigset_t;

const NSIG: usize = bindings::_NSIG as usize;

#[cfg(CONFIG_SIGNAL_QUEUE_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_signal_queue_state_test_failure(stage) }
}

#[cfg(not(CONFIG_SIGNAL_QUEUE_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn signal_location(sig: c_int) -> (usize, usize) {
    let bit = sig as usize - 1;
    (bit / usize::BITS as usize, bit % usize::BITS as usize)
}

/// Tests one signal-set member.
///
/// # Safety
///
/// `set` must be live and `sig` must identify a signal in the backing set.
pub(crate) unsafe fn contains_signal(set: *mut SignalSet, sig: c_int) -> bool {
    let (word, bit) = signal_location(sig);
    // SAFETY: The caller guarantees a live set and a valid signal index.
    unsafe { ((*set).sig[word] >> bit) & 1 != 0 }
}

/// Adds a signal to a signal set.
///
/// # Safety
///
/// `set` must be live and `sig` must identify a signal in the backing set.
#[no_mangle]
unsafe extern "C" fn sigaddset(set: *mut SignalSet, sig: c_int) {
    let (word, bit) = signal_location(sig);
    // SAFETY: The caller guarantees a live set and a valid signal index.
    unsafe { (*set).sig[word] |= 1usize << bit };
}

/// Removes a signal from a signal set.
///
/// # Safety
///
/// `set` must be live and `sig` must identify a signal in the backing set.
#[no_mangle]
unsafe extern "C" fn sigdelset(set: *mut SignalSet, sig: c_int) {
    let (word, bit) = signal_location(sig);
    // SAFETY: The caller guarantees a live set and a valid signal index.
    unsafe { (*set).sig[word] &= !(1usize << bit) };
}

/// Tests signal-set membership.
///
/// # Safety
///
/// `set` must be live and `sig` must identify a signal in the backing set.
#[no_mangle]
unsafe extern "C" fn sigismember(set: *mut SignalSet, sig: c_int) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    let member = unsafe { contains_signal(set, sig) };
    c_int::from(member)
}

/// Tests whether a signal set contains no signals.
///
/// # Safety
///
/// `set` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn sigisemptyset(set: *mut SignalSet) -> c_int {
    // SAFETY: The caller guarantees a live signal set.
    unsafe { c_int::from((*set).sig.iter().all(|word| *word == 0)) }
}

/// Clears every word in a signal set.
///
/// # Safety
///
/// `set` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn sigemptyset(set: *mut SignalSet) {
    // SAFETY: The caller guarantees a live signal set.
    unsafe { (*set).sig.fill(0) };
}

/// Sets every word in a signal set.
///
/// # Safety
///
/// `set` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn sigfillset(set: *mut SignalSet) {
    // SAFETY: The caller guarantees a live signal set.
    unsafe { (*set).sig.fill(usize::MAX) };
}

/// Initializes a pending-signal queue.
///
/// # Safety
///
/// `pending` must be live and writable for the duration of the call.
#[no_mangle]
unsafe extern "C" fn init_sigpending(pending: *mut Pending) {
    // SAFETY: The caller guarantees live pending-signal storage.
    unsafe { (*pending).signal.sig.fill(0) };
    if injected_failure(bindings::RUST_SIGNAL_QUEUE_TEST_FAIL_INIT_PENDING) {
        return;
    }

    // SAFETY: The caller guarantees live pending-signal storage.
    unsafe { bindings::rust_helper_signal_queue_state_init_list(pending) };
}

/// Tests whether a signal number is within the encoded signal range.
#[no_mangle]
pub(crate) extern "C" fn valid_signal(sig: usize) -> c_int {
    c_int::from(sig <= NSIG)
}
