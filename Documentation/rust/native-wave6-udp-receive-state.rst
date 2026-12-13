.. SPDX-License-Identifier: GPL-2.0

Native UDP datagram receive state
=================================

Scope
-----

This package moves the shared UDP datagram receive state and the IPv4 receive
pipeline to Rust. It is the second package in Stage O of Wave 6.

``CONFIG_RUST_UDP_RECEIVE_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or Rust
is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``udp_recvmsg()``.
* ``udp_read_skb()``.
* ``skb_consume_udp()``.
* ``udp_ioctl()``.

Rust also owns the internal receive queue query, checksum initialization,
unicast delivery, multicast delivery, GSO retry, and queue admission state.
These internal entries replace the corresponding static C state when the option
is enabled.

The option is independent of ``CONFIG_RUST_UDP_CORE`` and
``CONFIG_RUST_UDP_SEND_STATE``. All four combinations of the UDP core and
receive options must build. The IPv4 and IPv6 protocol operations call the same
packet-consumption and ioctl entries. IPv6 message receive remains in C and
publishes successful packets through the Rust consumption entry.

Receive ordering
----------------

The message receive loop first reads the peek offset and dequeues from the UDP
reader queue. A short non-peek copy sets ``MSG_TRUNC``. A short peek copy
preserves the packet and advances the peek offset during packet consumption.

Rust completes a deferred checksum before a truncated or peek copy. A bad
checksum removes the datagram, updates checksum and input-error statistics,
releases receive memory, yields, and retries. A failed copy consumes the
datagram and returns its copy error.

A successful non-peek receive publishes the incoming-datagram statistic. Rust
then publishes socket control messages, the IPv4 source address, optional UDP
GRO metadata, and IPv4 control metadata. Packet consumption releases the peek
offset, clears retained head state, and frees the final skb reference.

Queue delivery
--------------

The input-queue ioctl walks the reader queue and drops bad checksum packets
until it finds a valid datagram or reaches the end. It then releases the
aggregate receive-memory charge. The output-queue ioctl reads the socket write
accounting without a queue transition.

Packet queue admission first applies XFRM input policy. It resets conntrack
state, validates encapsulation checksum and callback policy, applies socket
filter policy, pulls the UDP header, and prepares packet information.

Unicast delivery performs optional checksum conversion before queue admission.
Multicast delivery uses one RCU hash walk, queues the original packet to the
first matching socket, and queues clones to later matching sockets. A missing
multicast socket consumes the packet and updates the ignored-multicast
statistic.

An unexpected GSO packet follows the original segmentation order. Rust restores
the network header, segments the packet, pulls each transport header, repairs
the segment checksum, and queues each segment. A segment that requests protocol
resubmission returns to IP input.

Retained
--------

C retains socket, UDP, skb, queue, filter, checksum, message, flow, and address
layouts. C also retains locks, RCU, hash chain traversal, packet copy,
encapsulation callbacks, socket filters, XFRM, netfilter, statistics,
diagnostics, and the complete fallback.

Seventy-five narrow helpers expose one field operation, queue operation,
checksum operation, packet-copy operation, callback operation, statistics
operation, skb transition, or platform ioctl operation. A helper does not own
peek or truncation policy, retry ordering, delivery selection, error
conversion, or final packet ownership.

The four production entries and four internal production entries remain
unexported through ``rust_unexported_symbols`` in ``rust/Makefile``. Helpers,
Rust test controls, and the KUnit suite remain unexported. The complete C
fallback retains the original definitions and local scope.

Focused
-------

``CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST`` registers the
``udp_receive_state`` suite.

Native configurations run nine cases. Fallback and C-only configurations run
seven cases. Coverage includes IPv4 and IPv6 loopback receive, peek and
truncate behavior, the ``MSG_TRUNC`` return length, queue ioctls, read-actor
delivery, copy and enqueue failure statistics, packet consumption, and four
concurrent socket workers.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds. The production configuration must boot at SMP1 and SMP4.

The Native adjacent matrix runs ``udp_core``, ``udp_send_state``,
``route_neigh_lifecycle``, ``network_rx_dispatch``, and
``network_tx_qdisc``. Symbol inspection must show one production definition
for each direct entry in every configuration class. External module probes must
continue to reject all four unexported entries.

Risks
-----

The truncation risk is a copy that sets the wrong message length or loses the
peek offset. The checksum risk is a bad packet that remains queued or charges
receive memory twice.

The ownership risk is a copy, filter, encapsulation, or queue error that
returns without consuming the skb. The multicast risk is a clone that remains
unowned after a resubmission result.

The configuration risk is a helper that depends on the UDP core option. The
export risk is a helper, test control, or production entry that becomes
visible to modules.

The exit condition is one direct production definition for each selected entry,
a complete C fallback, four independent configuration combinations, and a
clean focused, adjacent, diagnostic, symbol, and ABI matrix.
