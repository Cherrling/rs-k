.. SPDX-License-Identifier: GPL-2.0

Native TCP loss detection and recovery state
=============================================

Scope
-----

This package moves TCP loss bits, RACK loss detection, NewReno head
selection, retransmission accounting, and recovery entry to Rust. It is the
fifth package in Stage O of Wave 6.

``CONFIG_RUST_TCP_LOSS_RECOVERY_STATE`` selects the Rust production entries.
The complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``tcp_clear_retrans()``.
* ``tcp_mark_skb_lost()``.
* ``tcp_rack_skb_timeout()``.
* ``tcp_rack_mark_lost()``.
* ``tcp_rack_reo_timeout()``.
* ``tcp_newreno_mark_lost()``.
* ``tcp_enter_recovery()``.

Loss accounting
---------------

Rust ignores a SACKed skb and refuses to mark it lost. For every other skb,
Rust updates the retransmit hint before any loss counter changes.

Rust marks a new loss by adding its packet count to both the packet loss
counter and the lifetime loss counter. It also sets ``TCPCB_LOST``. When a
retransmitted skb is lost again, Rust clears ``TCPCB_SACKED_RETRANS``,
subtracts its packet count from ``retrans_out``, increments the lost
retransmit statistic, and increments the lifetime loss counter.

The clear entry resets retransmit, loss, undo, SACK, RTO, and recovery
counters.

RACK detection
--------------

Rust computes the RACK reordering window from the minimum RTT, the current
reordering-window steps, and the smoothed RTT bound. If no reordering has been
observed, recovery state or enabled duplicate-ACK threshold detection can
select a zero window.

The RACK scan walks the timestamp-sorted send queue. It skips a skb already
marked lost but not retransmitted. It stops at the first skb that is not sent
after the most recently delivered packet because the queue is time ordered.

An expired skb is marked lost and removed from the timestamp-sorted queue. For
a recent skb, Rust records the maximum remaining wait. The RACK entry resets
the advanced flag, scans the queue, and arms the reordering timer when a wait
remains.

Rust copies the send timestamp and computes the remaining time with the
saturating time delta used by the C implementation. The returned signed value
uses the same wrapping conversion as the C entry.

RACK and NewReno recovery
-------------------------

When the RACK reordering timer expires, Rust scans the queue again. A change
in packets in flight enters recovery when the socket is not already in that
state. Rust then applies congestion-window reduction unless the congestion
control algorithm owns that control. It retransmits the queue and rearms the
RTO only when the pending timer is not already the retransmit timer.

NewReno marks the retransmit head after duplicate ACKs reach the reordering
threshold, or after the unacknowledged sequence advances during recovery.
Rust optionally fragments a multi-packet head to one MSS before marking it
lost.

Recovery entry first clears a stale retransmit stamp when no retransmission is
active. Rust accounts the NewReno or SACK recovery statistic, initializes undo
state, records the previous congestion window, resets PRR state, applies the
current slow-start threshold callback, queues CWR, and publishes
``TCP_CA_Recovery``.

Retained
--------

C retains socket, TCP, skb, congestion-control, timer, and statistics
layouts. C also retains queue and rbtree primitives, skb field access,
fragmentation, retransmit dispatch, congestion-control callbacks, timer
operations, and the complete fallback.

Rust treats the TCP socket as an opaque object. C owns every layout-sensitive
field read and write so lockdep and PREEMPT_RT layout variants use the same
compiled definition as their C callers.

Seventy-six narrow helpers expose one field access, queue operation,
statistics operation, timer operation, callback, or transport operation.
A helper does not own loss-bit transitions, a RACK window decision, a queue
scan, NewReno selection, undo initialization, or recovery publication.

The seven production entries, helpers, Rust test controls, and KUnit suite
remain unexported through ``rust_unexported_symbols`` in ``rust/Makefile``.

Focused
-------

``CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST`` registers the
``tcp_loss_recovery_state`` suite.

Native configurations run ten cases. Fallback and C-only configurations run
nine cases. Coverage includes retransmit clearing, skb loss accounting, RACK
timeout calculation, RACK queue scanning and boundary handling, RACK
reordering timeout, NewReno head selection, recovery entry, four concurrent
workers, and nine one-shot failure stages.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds. The production configuration must boot at SMP1 and SMP4.

Symbol inspection must show all seven entries in the native Rust object and
none in the native TCP C objects. Fallback and C-only builds must show the
seven entries in their TCP C objects. The package must add no module export.

Risks
-----

The accounting risk is a counter change before the retransmit hint, a
double-counted retransmission, or a lost bit published after the skb leaves
the queue.

The RACK risk is a reversed time comparison, failure to stop at the sorted
boundary, or removal from the timestamp queue before loss accounting finishes.
The recovery risk is a lost prior congestion state, a skipped undo update, or
recovery publication after a partial congestion update.

The fallback risk is a C path accidentally removed by the Rust condition. The
export risk is a helper or test control visible to modules.

The exit condition is one direct production definition for each entry, a
complete C fallback, a clean focused and diagnostic matrix, and a clean symbol
and ABI review.
