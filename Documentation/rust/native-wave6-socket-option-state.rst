.. SPDX-License-Identifier: GPL-2.0

Native generic socket option state
===================================

Scope
-----

This package moves generic ``SOL_SOCKET`` option dispatch, validation,
ordering, state transitions, and result publication to Rust. It is the sixth
package in Stage O of Wave 6.

``CONFIG_RUST_SOCKET_OPTION_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``sk_setsockopt()``.
* ``sk_getsockopt()``.

Unlocked options
----------------

Rust handles bind-device selection before the common integer argument read.
For the remaining options, Rust validates the common integer length and copy
before it selects an unlocked or locked path.

The unlocked path owns priority admission, pacing-rate selection, TCP
rehash mode, peek-offset dispatch, page-pool advice, busy-poll admission, and
send and receive timeout conversion. It preserves the C order between the
argument copy, capability checks, protocol checks, field publication, and error
return.

Locked options
--------------

Rust acquires the socket lock once for options that change shared socket
state. It owns buffer lock and size transitions, keepalive and linger state,
timestamp flags, ancillary receive flags, BPF attach and detach dispatch,
interface binding, socket buffer locks, reserved memory transitions, and the
final unlock.

The Rust path validates each option before changing its selected state.
Buffer changes preserve the user-lock bit, doubled storage size, minimum
size, protocol receive-buffer callback, and write-space notification order.
Linger changes preserve the saturating timeout conversion.

An injected failure after socket acquisition still releases the socket lock.
Rust performs the common release after both normal and error returns.

Timestamp and transport state
-----------------------------

Rust owns old and new receive timestamp selection, timestamping validation,
timestamp-key initialization, PHC binding, timestamp enable and disable calls,
and transmit-time clock and flag publication.

The Rust path preserves the capability order for non-monotonic transmit-time
clocks. It validates the timestamping ID and statistics combinations before
it publishes flags or changes hardware timestamp state.

Result publication
------------------

Rust owns option lookup, result length selection, output zeroing, the
``SO_ERROR`` clear, pacing-rate width selection, and final option and length
publication.

Rust clamps peer credentials to the fixed credential size. It returns the
serialized filter length and preserves the exact length requirement for
socket and namespace cookies.

Retained
--------

C retains socket, protocol, timestamping, filter, credential, device, and
namespace layouts. C also retains sockptr copies, protocol callbacks, BPF
operations, device lookup, security operations, peer-credential lookup,
memory accounting, and the complete fallback.

Rust treats the socket as an opaque object. C owns every layout-sensitive field
read and write so lockdep and PREEMPT_RT layout variants use the same
definition as their C callers.

Fifty-four narrow helpers expose one field access, scalar limit, copy,
protocol callback, device operation, security operation, BPF operation,
credential operation, or accounting primitive. A helper does not select an
option policy, choose an error, own a lock sequence, or publish a result.

The two production entries, helpers, Rust test controls, and KUnit suite
remain unexported through ``rust_unexported_symbols`` in ``rust/Makefile``.

Focused
-------

``CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST`` registers the
``socket_option_state`` suite.

Native configurations run 17 cases. Fallback and C-only configurations run
16 cases. Coverage includes unlocked flags, buffers, identity, timeout
conversion and errors, option lengths, interface binding, ancillary Unix
state, timestamping, rejected options, metadata and error clearing, linger
limits, pacing compatibility, transport state, four concurrent workers, and
nine one-shot failure stages.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds. The production configuration must boot at SMP1 and SMP4.

Symbol inspection must show ``sk_setsockopt()`` and ``sk_getsockopt()`` in the
native Rust object and in the C socket object for fallback and C-only builds.
The package must add no module export.

Risks
-----

The ordering risk is an unlocked option entering the locked path, a missing
release after an error, or a state change before validation finishes.

The compatibility risk is a different integer width, signed conversion,
timeout saturating bound, result length, or capability order from the C
implementation.

The lifetime risk is a helper retaining a callback without the socket lock or
reading a layout through a definition that differs from its C owner.

The fallback risk is a C path accidentally removed by the Rust condition. The
export risk is a helper or test control visible to modules.

The exit condition is one direct production definition for each entry, a
complete C fallback, a clean focused and diagnostic matrix, and a clean symbol
and ABI review.
