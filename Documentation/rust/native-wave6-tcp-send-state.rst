.. SPDX-License-Identifier: GPL-2.0

Native TCP send admission and queue state
=========================================

Scope
-----

This package moves TCP send admission, Fast Open, payload queueing, memory
waiting, and send completion state to Rust. It is the third package in Stage O
of Wave 6.

``CONFIG_RUST_TCP_SEND_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or Rust
is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``tcp_sendmsg()``.
* ``tcp_sendmsg_locked()``.
* ``tcp_sendmsg_fastopen()``.
* ``tcp_rate_check_app_limited()``.
* ``tcp_splice_eof()``.

``tcp_sendmsg()`` owns the socket lock transaction. The locked entry owns
Fast Open admission, ancillary-data error deferral, zerocopy and splice mode
selection, connection and memory waits, payload append, write-sequence
publication, partial results, and final cleanup.

The internal Fast Open entry owns request allocation and release, deferred
connect publication, stream connect, copied-byte publication, and rollback.
The splice entry owns the final uncorked push.

Send ordering
-------------

The send entry first parses socket control metadata. It defers a control error
until after Fast Open admission because Fast Open can succeed even when the
control data is invalid.

For zerocopy, Rust selects a caller-pinned request or allocates a private
request. It resolves an optional devmem binding only after request allocation
succeeds. A failed binding or unsupported route consumes or releases the
private request before return.

Fast Open validates the feature and existing request state, allocates one
request, publishes the message, size, and optional user buffer, performs any
deferred connect, enters the stream connect path, and releases the request
after copying its queued-byte result.

Rust marks a send gap application-limited only when less than one MSS is
pending, no packet remains in host or device transmit queues, congestion
window is available, and all lost packets have been retransmitted.

Queue append
------------

The payload loop selects the current MSS and size goal, chooses a writable tail
or allocates one new skb, and traces the send transition. A new skb is
admitted under the socket lock, receives send flags and repair state, and then
accepts copied, zerocopy, or spliced payload.

Rust commits a completed append by clearing the first-packet push flag when
needed, publishing the write sequence, extending the skb end sequence, and
resetting the packet count. A final append publishes ``MSG_EOR``.

A full skb enters forced pending-frame dispatch or single-head dispatch. A
memory or page-fragment failure removes an empty tail, publishes previous
progress, waits for stream memory, recomputes the MSS and size goal, and
restarts the payload loop.

A partial success returns its copied-byte result after timestamp and push
completion. A terminal error wakes an edge-triggered write waiter when the
write and retransmit queues are empty. Private zerocopy requests and devmem
bindings are always released.

Retained
--------

C retains socket, TCP, skb, message, iterator, page-fragment, route, memory,
callback, and transport layouts. C also retains socket locks, skb allocation,
page allocation, payload copies, zerocopy completion, Fast Open connect,
memory waits, timestamps, dispatch, and the complete fallback.

Sixty narrow helpers expose one field operation, allocation operation, copy
operation, queue operation, wait operation, callback operation, or transport
operation. A helper does not own send-mode selection, retry ordering, partial
result conversion, Fast Open ordering, or final allocation cleanup.

``tcp_sendmsg()`` retains its ordinary export. ``tcp_sendmsg_locked()`` and
``tcp_rate_check_app_limited()`` retain their GPL-only exports. The Fast Open
and splice entries and all helpers remain unexported through
``rust_unexported_symbols`` in ``rust/Makefile``.

Focused
-------

``CONFIG_TCP_SEND_STATE_KUNIT_TEST`` registers the ``tcp_send_state`` suite.

Native configurations run ten cases. Fallback and C-only configurations run
nine cases. Coverage includes ordinary locked send, ``MSG_MORE`` and
``MSG_EOR``, splice EOF, zerocopy rejection, splice pages,
application-limited accounting, Fast Open rejection, send-shutdown errors,
four concurrent workers, and representative one-shot failure injection.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds. The production configuration must boot at SMP1 and SMP4.

Symbol inspection must show one production definition for each direct entry.
Native Rust objects define the entries, while native C objects and fallback and
C-only configurations define none of the Rust production entries.

Risks
-----

The Fast Open risk is a private request that remains allocated after a failed
connect or stream transition. The zerocopy risk is an unreleased user buffer
or devmem binding.

The queue risk is a write-sequence publication before payload ownership and
memory accounting complete. The partial-send risk is a lost result or an
incorrect wakeup after a memory wait.

The configuration risk is a helper that changes Fast Open or splice behavior
when the Rust option is disabled. The export risk is a helper or private entry
that becomes visible to modules.

The exit condition is one direct production definition for each selected entry,
a complete C fallback, a clean focused and diagnostic matrix, and a clean
symbol and ABI review.
