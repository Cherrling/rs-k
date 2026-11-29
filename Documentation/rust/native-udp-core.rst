.. SPDX-License-Identifier: GPL-2.0-only

Native UDP socket and datagram flow control
===========================================

Introduction
------------

``CONFIG_RUST_UDP_CORE`` selects native Rust for IPv4 UDP port allocation,
socket lookup, receive-memory admission, producer publication, receive queue
draining, datagram receive, and incoming packet dispatch. The option builds on
the native Rust network receive, transmit, route, and neighbour boundaries.

Rust directly defines these production symbols:

* ``udp_lib_get_port()``
* ``udp4_hash4()``
* ``__udp4_lib_lookup()``
* ``udp4_lib_lookup_skb()``
* ``udp4_lib_lookup()``
* ``udp_sk_rx_dst_set()``
* ``__udp_enqueue_schedule_skb()``
* ``udp_skb_destructor()``
* ``udp_destruct_common()``
* ``__skb_recv_udp()``
* ``udp_rcv()``

``udp4_hash4()`` is omitted with ``CONFIG_BASE_SMALL``. ``udp4_lib_lookup()``
is present only when IPv4 TPROXY or socket netfilter support is enabled.

``__skb_recv_udp()`` retains its ordinary export. ``__udp4_lib_lookup()`` and
the conditional ``udp4_lib_lookup()`` retain GPL exports. The other entries
remain internal and have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Ephemeral port range traversal, randomized stride, bitmap checks, reserved
  port checks, and retry scheduling.
* Explicit port conflict checks through primary and secondary hash chains.
* Final socket publication and partial-publication recovery.
* Connected socket four-tuple hash admission.
* Four-tuple lookup, established-socket preference, reuseport BPF fallback,
  null-address fallback, and primary-hash fallback.
* Cached receive-destination replacement and old-reference release.
* Receive-buffer admission, empty-queue override, and immediate drop.
* Admission-triggered skb condensing.
* Per-producer receive-memory accounting and producer identity retention.
* Producer batch detachment, publication order, forwarding allocation,
  partial drops, wakeups, and accounting closure.
* Datagram receive-memory release and final socket queue purge.
* Nonblocking and blocking receive loops, queue splicing, busy polling, and
  timeout or signal exit.
* UDP header length validation, trimming, and checksum initialization.
* Socket stealing, cached destination update, and reference release.
* Multicast, unicast, no-socket, checksum-error, and final-drop policy.

C retains these primitives:

* Socket, UDP socket, UDP table, hash bucket, receive queue, producer queue,
  network namespace, skb, and route layouts.
* Hash functions, socket scoring, reuseport selection, BPF lookup, bind-device
  matching, and protocol tuple comparison.
* Port hash locks, receive queue locks, producer llist operations, RCU, and
  bottom-half context.
* Receive-memory scheduling, forwarding allocation, socket memory limits,
  per-node allocation, and memory barriers.
* skb queues, skb ownership, cache state, checksum helpers, XFRM, netfilter,
  ICMP, SNMP, and statistics.
* Socket destruction and protocol callbacks that consume UDP receive memory.
* The original ordinary and GPL export metadata.

The helper ABI is in ``include/linux/udp-core-rust.h``. Helpers translate
layouts, perform low-level lock, queue, RCU, checksum, and memory operations,
and preserve diagnostics. They do not define a production UDP entry.

Port allocation
---------------

``udp_lib_get_port()`` reads the live table, network namespace, table mask,
and table log once. An ephemeral bind selects a random starting port and an odd
table-sized stride. Rust scans a bitmap generated under the selected primary
hash lock, rejects reserved ports, reschedules between complete scans, and
returns address-in-use after the local range is exhausted.

An explicit bind locks its primary bucket. When secondary-hash binding is
enabled and the primary chain is crowded, Rust compares the primary and
secondary chain sizes. It scans the cheaper chain and checks both the
socket-address and null-address secondary slots. The primary scan remains the
fallback for sparse chains.

Rust calls the publication primitive only after selecting a port. The helper
updates port metadata, adds the socket to the reuseport group and primary
chain, and publishes the secondary node. It restores every modified field on
failure. Rust releases the primary lock on every result path.

``udp4_hash4()`` skips sockets that do not require a four-tuple hash and
publishes the computed hash for connected sockets.

Socket lookup
-------------

``__udp4_lib_lookup()`` first selects the secondary bucket for the destination
address and port. Rust checks the four-tuple chain, then the scored secondary
chain. An established result wins immediately.

Rust invokes reuseport BPF when the scored candidate is not established. A BPF
result wins. A scored non-error result returns next. Rust then retries with the
null destination address and finally scans the primary port chain for races
between address changes and rehashing.

The skb lookup entry preserves the existing GRO network-offset contract.
Ordinary packet receive uses the direct IP header tuple and passes the skb into
lookup so reuseport BPF retains its packet context.

``udp_sk_rx_dst_set()`` acquires a safe destination reference, swaps the
socket cache, releases the previous reference, and reports whether the cache
changed.

Receive memory transaction
--------------------------

``__udp_enqueue_schedule_skb()`` pins the current per-node producer queue
before it reads any accounting state. Pinning the queue keeps the transaction
on one producer even if the task migrates to another NUMA node.

Rust reads the socket charge and producer charge separately, adds them with
unsigned boundary semantics, and compares the packet size with the receive
limit. A full queue accepts one packet only when no prior charge exists and
the limit is not in the large-buffer range.

Under pressure, Rust condenses the skb and records its post-condense size before
storage. It writes the receive-size scratch only after admission. The initial
admission decision uses the skb's raw ``truesize``. Subsequent producer and
receive paths use the recorded scratch size.

The first producer adds the skb to the intrusive llist. A later producer that
does not acquire first ownership returns after charging its skb. The first
producer takes the receive queue lock, detaches and reverses the complete
llist, and walks the batch in FIFO order.

Each skb attempts receive-memory scheduling. A failed skb enters the local drop
chain. A successful skb charges forwarding allocation, enters the receive
queue tail, and increments the queued count. Rust publishes the aggregate
socket charge, releases the queue lock, wakes each exclusive reader, drops the
failed chain, and subtracts the complete producer charge.

Socket destruction
------------------

``udp_skb_destructor()`` records partial receive-memory release when a reader
consumes a datagram. ``udp_destruct_common()`` splices all producers into the
reader queue, drains every skb, accumulates its truesize, frees the packet,
releases the complete forwarding allocation, and frees the per-node producer
array.

Receive loop
------------

``__skb_recv_udp()`` checks the socket error before each outer iteration. Rust
takes the reader lock, attempts a peek or dequeue, and releases the datagram
memory unless the caller requested a peek.

If the reader queue is empty, Rust unlocks it and enters busy-poll selection.
If producer data exists, Rust holds both queue locks, splices producers into the
reader queue, retries the receive, releases both locks in order, and returns
the dequeued skb.

Rust uses nonblocking busy polling for ``MSG_DONTWAIT`` and blocking polling
otherwise. A zero timeout exits with the current error. A successful socket
wait continues the outer loop. Other waits return their error.

Packet validation and dispatch
------------------------------

``udp_rcv()`` pulls and validates the UDP header, reads the IPv4 tuple, and
trims an oversized skb to the UDP length. A malformed header, bad trim, or
checksum initialization failure records the matching error and consumes the
packet.

Rust then attempts socket stealing. A stolen socket receives the packet
through the retained encapsulation and queue callback. Rust updates the cached
route destination and releases the stolen socket reference after delivery.

A broadcast or multicast route selects multicast delivery. A unicast packet
uses the direct IP tuple plus interface and bridge-port indices for lookup.
A found socket enters the retained unicast delivery path.

If no socket matches, Rust applies XFRM input policy, resets conntrack state,
and completes any deferred checksum work. Rust reports an unreachable port
only after those checks pass, then updates the no-port counter and consumes the
packet.

Focused KUnit
-------------

``CONFIG_UDP_CORE_KUNIT_TEST`` enables ``lib/tests/udp_core_kunit.c``. Native
Rust runs eight cases. Fallback and C-only configurations run seven cases.
The cases cover:

* Ephemeral port allocation, explicit conflict, and rebind after unhash.
* IPv4 socket lookup and the conditional GPL lookup entry.
* Receive admission, producer accounting closure, dequeue, and memory release.
* Receive-buffer exhaustion and Native enqueue failure injection.
* Socket destruction with queued datagrams.
* A constructed IPv4/UDP packet that traverses IP protocol dispatch,
  ``udp_rcv()``, socket lookup, producer publication, and receive.
* Four concurrent lookup workers.

Native-only event counters distinguish receive entry, malformed headers,
checksum errors, multicast, lookup, no-socket, and publication paths.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with
eight of eight cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with seven of seven cases. Every boot powered down normally.

An additional PREEMPT_RT build with IPv4 TPROXY and socket netfilter passed all
eight cases and exercised the conditional ``udp4_lib_lookup()`` entry.

Native ``rust/kernel.o`` defines the ten unconditional entries. Native
``net/ipv4/udp.o`` defines none of them. Fallback and C-only objects retain the
entries and their local receive policy. Native ``vmlinux.symvers`` contains
``__skb_recv_udp`` as an ordinary export and ``__udp4_lib_lookup`` as a GPL
export. The netfilter build adds GPL-exported ``udp4_lib_lookup()``.

External modules link ``__skb_recv_udp`` from a proprietary module and the two
unconditional exports from a GPL module. The netfilter build also links
``udp4_lib_lookup()`` from a GPL module. A proprietary module is rejected for
both GPL-only lookup entries. GPL and proprietary modules are rejected for all
eight internal entries. Reverse disassembly shows port bitmap and secondary
hash selection, lookup fallback, admission, producer draining, destruction,
receive retry, timeout waiting, and UDP validation and dispatch.

Rustfmt, Rustfmt check, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass. The ``W=1`` build compiles the package Rust, KUnit,
and UDP objects, then stops on the unrelated existing proc-sysctl unused
variable.

Risk and reopening conditions
-----------------------------

A wrong port or lookup decision can bind or deliver to the wrong socket. A
wrong receive-memory transition can exceed the socket limit, leak forwarding
credit, or release memory twice. A wrong producer transaction can publish the
wrong skb order, drop a charged packet without closure, or retain one producer
queue after CPU migration.

A wrong receive loop can lose a datagram, sleep without a timeout, or release
a peeked packet. A wrong dispatch transition can free an skb twice, skip
encapsulation, bypass XFRM or checksum policy, or report the wrong statistics.

Reopen this boundary if socket, UDP table, producer queue, receive queue, skb,
route, or network namespace layouts change. Also reopen it for hash or scoring
semantics, reuseport BPF, lock or RCU rules, receive-memory scheduling,
condensing, checksum offload, GRO offsets, XFRM, netfilter, ICMP, or export
contracts.
