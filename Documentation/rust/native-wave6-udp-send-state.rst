.. SPDX-License-Identifier: GPL-2.0

Native UDP send and checksum state
==================================

Scope
-----

This package moves IPv4 UDP datagram construction, checksum selection, corked
pending completion, and send error conversion to Rust. It is the first package
in Stage O of Wave 6.

``CONFIG_RUST_UDP_SEND_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or Rust
is unavailable.

Prerequisite
------------

The native neighbour state now matches the kernel definition of
``NUD_CONNECTED``. The connected set contains ``NUD_PERMANENT``, ``NUD_NOARP``,
and ``NUD_REACHABLE``. Loopback neighbours use ``NUD_NOARP``. A missing
``NUD_NOARP`` queued loopback packets for resolution and made the UDP send path
return ``-ENOBUFS``.

Direct entries
--------------

Rust defines these production entries:

* ``udp_send_skb()``.
* ``udp_push_pending_frames()``.
* ``udp_flush_pending_frames()``.
* ``udp_splice_eof()``.
* ``udp4_hwcsum()``.
* ``udp_set_csum()``.

Rust owns UDP header construction, GSO size and segment validation, checksum
selection, send-buffer error conversion, corked pending publication, push and
flush ordering, splice completion, and fragment-list checksum collection.

Four entries remain unexported. ``udp4_hwcsum()`` retains its GPL-only export.
``udp_set_csum()`` retains its ordinary export. Native export metadata stays in
``rust/exports.c``. The complete C fallback retains the original export
metadata next to each definition.

Send ordering
-------------

The send path first publishes the source port, destination port, datagram length,
and a zero provisional checksum. For a GSO request, Rust validates fragment
size, the maximum segment count, checksum policy, and transform policy. A
request that spans multiple segments publishes the UDP-L4 GSO size, type, and
segment count.

No-check UDP selects ``CHECKSUM_NONE``. A partial checksum or a multi-segment
GSO request uses the hardware checksum path. Other datagrams use the software
checksum path and preserve the mangled-zero rule.

An IP output ``-ENOBUFS`` result becomes a send-buffer error only when the
socket does not request ``RECVERR``. A successful IP output publishes the
outgoing datagram statistic. A validation failure consumes the owned skb before
it returns the protocol error.

Corked push resets the pending publication after IP finishes the skb and after
UDP sends it. Flush resets pending state before it discards the IP write queue.
Splice checks pending and cork state without the socket lock, then repeats both
checks under the lock before it pushes.

Retained
--------

C retains socket, UDP, skb, flow, cork, and checksum layouts. C also retains
socket locks, user copy, route lookup, IP output, checksum primitives,
statistics, diagnostics, and the complete fallback.

Forty-three narrow helpers expose one field, pointer, layout, socket-lock,
checksum, statistics, skb-drop, or IP-output operation. A helper does not select
a checksum policy, validate a GSO transaction, choose an error transition, or
own push, flush, or splice ordering.

Focused
-------

``CONFIG_UDP_SEND_STATE_KUNIT_TEST`` registers the ``udp_send_state`` suite.

Native configurations run eight cases. Fallback and C-only configurations run
seven cases. Coverage includes loopback send, corked send, pending flush, splice
completion, linear hardware checksums, checksum policy, four concurrent
workers, failure injection, and event counters.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds.

The Native adjacent matrix passes ``udp_core`` (eight cases),
``route_neigh_lifecycle`` (eight cases), and ``network_tx_qdisc`` (ten cases)
at SMP1 and SMP4.

Symbol inspection must show one production definition for each entry. Helpers,
test controls, and KUnit entries must remain unexported. External module probes
must retain the GPL-only and ordinary export classes.

Risks
-----

The GSO risk is an accepted segment size or count that the UDP-L4 output path
cannot carry. The checksum risk is a policy mismatch between no-check, partial,
hardware, software, and transformed traffic.

The ownership risk is a validation failure that returns without consuming the
skb. The pending risk is a push or flush that resets state before the previous
operation completes.

The concurrency risk is an event counter, helper, or test control that becomes
a shared-memory race. The export risk is a helper or test symbol that becomes
visible to modules.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, diagnostic, ABI, and symbol matrix.
