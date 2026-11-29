.. SPDX-License-Identifier: GPL-2.0-only

Native network receive dispatch
===============================

Introduction
------------

``CONFIG_RUST_NETWORK_RX_DISPATCH`` selects native Rust for receive backlog
queueing, receive-handler lifetime, packet validation, ingress retry, and
protocol delivery. The option builds on the native Rust page, network-object,
network-device, and NAPI lifecycle boundaries.

Rust defines these five production symbols with ordinary exports:

* ``__netif_rx()``
* ``netif_rx()``
* ``netif_receive_skb_core()``
* ``netif_receive_skb()``
* ``netif_receive_skb_list()``

Rust defines these three production symbols with GPL exports:

* ``netdev_is_rx_handler_busy()``
* ``netdev_rx_handler_register()``
* ``netdev_rx_handler_unregister()``

Rust also defines these internal entries:

* ``netif_rx_internal()``
* ``__netif_receive_skb_core()``
* ``__netif_receive_skb()``
* ``netif_receive_skb_list_internal()``

The internal entries have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* RPS lookup and CPU fallback for the receive backlog.
* Backlog enqueue, congestion result, timestamp, and trace sequencing.
* PFMEMALLOC isolation, no-reclaim scope, and protocol admission.
* Generic XDP pass, drop, redirect, and retry routing.
* Packet-type tap traversal and pending protocol delivery.
* Traffic-control and netfilter ingress sequencing.
* VLAN untagging, priority-tag handling, and receive retry.
* Receive-handler busy, register, unregister, and grace-period order.
* ``CONSUMED``, ``ANOTHER``, ``EXACT``, and ``PASS`` handler results.
* Packet-type hash and device-specific list matching.
* Exact and wildcard protocol selection.
* Single-packet and batched protocol delivery.
* Drop reason selection and per-device receive counters.
* Final skb ownership on delivery, drop, and consumption.

C retains these primitives:

* skb, packet-type, network-device, softnet, RPS, GRO, VLAN, netfilter,
  traffic-control, and protocol callback layouts.
* RCU, per-CPU queues, queues, bottom-half context, and migration control.
* skb allocation, references, orphan handling, list operations, and free.
* Timestamps, tracing, static keys, and receive statistics.
* Generic XDP execution, VLAN helpers, traffic control, netfilter, and
  protocol callbacks.
* RTNL, network locks, and network grace periods.
* The original ordinary and GPL export metadata.

The helper ABI is in ``include/linux/network-rx-dispatch-rust.h``. Helpers
translate layouts, perform low-level queue and list operations, hold RCU and
context scopes, invoke external callbacks, and preserve diagnostics. They do
not define a production receive-dispatch entry.

Backlog
-------

``netif_rx_internal()`` applies prequeue timestamping and tracing. When RPS is
active, Rust obtains the target CPU from the RPS map and holds RCU across the
per-CPU backlog enqueue. When RPS does not select a remote CPU, Rust uses the
current CPU.

``__netif_rx()`` retains the hard-or-soft-interrupt assertion. ``netif_rx()``
adds local bottom-half protection only when the caller is not already in an
interrupt context. Both entries trace the input and enqueue result.

The enqueue helper retains queue locking, flow limiting, backlog scheduling,
and congestion accounting. Rust owns the selected CPU, RPS flow pointer,
fallback result, and whether the owned skb returns success or drop.

Receive handlers
----------------

Handler registration requires RTNL. Rust rejects a second registration with
``-EBUSY`` and rejects devices that prohibit receive handlers with ``-EINVAL``.
It publishes handler data before the callback pointer.

Unregistration clears the callback pointer, waits for one network grace
period, and only then clears the data pointer. A reader that observes the
callback under RCU therefore also observes its data.

The core receive path loads a handler once and invokes it under the same RCU
read-side scope. ``RX_HANDLER_CONSUMED`` returns success without further
delivery. ``RX_HANDLER_ANOTHER`` starts a new validation round.
``RX_HANDLER_EXACT`` restricts delivery to device-specific handlers.
``RX_HANDLER_PASS`` continues normal delivery.

Packet validation
-----------------

``__netif_receive_skb_core()`` resets receive headers, records the ingress
interface index, and increments the processed counter. Rust then applies
generic XDP when its static key is active.

Generic XDP pass continues validation. Drop returns a receive drop. Redirect
and transmit actions consume ownership through the existing XDP path. Rust
owns the action routing around those C execution primitives.

An initial VLAN EtherType invokes ``skb_vlan_untag()``. A traffic-control skips
classify request bypasses taps and ingress hooks only. PFMEMALLOC isolation,
VLAN tag handling, receive handlers, and protocol matching still run.

PFMEMALLOC packets enter a no-reclaim scope. Taps are skipped, and only ARP,
IPv4, IPv6, and the supported VLAN protocols proceed. Other protocols are
dropped with ``SKB_DROP_REASON_PFMEMALLOC``.

Hardware VLAN tags first receive a lookup through ``vlan_do_receive()``.
Priority-tag handling detects nested VLAN headers, enforces
``VLAN_MAX_DEPTH``, assigns ``PACKET_OTHERHOST`` for unknown non-zero VLAN IDs,
and clears accepted tags.

Traffic-control ingress and netfilter ingress run in the original order.
Pending taps are delivered before each subsystem can consume the packet.
Rust routes redirect retry, consumed, drop, and pass results.

Protocol delivery
-----------------

Normal delivery traverses the protocol hash, namespace-specific handlers,
the original device's exact handlers, and the current device's exact handlers.
An exact handler result skips the first two wildcard-visible lists.

Rust compares each packet-type entry with the packet protocol and retains the
last match. Earlier matches receive a reference through the existing
``deliver_skb()`` helper. The final match receives the base reference through
the optimized protocol callback.

When no handler matches, Rust increments ``rx_dropped`` and frees the skb with
the selected reason. An exact-only miss increments ``rx_nohandler`` instead.

Packet lists
------------

List processing removes deferred-timestamp packets, applies RPS to remote
packets, and leaves local packets for in-line dispatch. PFMEMALLOC and normal
packets are split into isolated sublists.

``__netif_receive_skb_core()`` processes each packet before Rust regroups
packets by final packet-type owner and original device. A matching
``list_func`` receives the whole sublist. Otherwise Rust removes each skb and
calls the single-packet protocol callback.

Focused KUnit
-------------

``CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST`` enables
``lib/tests/network_rx_dispatch_kunit.c``. Native Rust runs fourteen cases.
Fallback and C-only configurations run twelve cases. The cases cover:

* RX-handler registration, duplicate rejection, and unregistration.
* Single wildcard and device-specific protocol delivery.
* Exact, consumed, pass, and another-round handler results.
* Protocol-list delivery.
* Hardware VLAN tags and in-payload 802.1Q untagging.
* Traffic-control classify bypass followed by normal protocol delivery.
* PFMEMALLOC exclusion and drop accounting.
* Missing-protocol drop accounting.
* Four concurrent receive workers.
* A real receive backlog with an opened network device.
* Injected backlog and generic-XDP failure paths.

The test-only failure state belongs to the task that armed it. Background
receive processing cannot consume another test's injected failure.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with
fourteen of fourteen cases. Fallback, C-only, and KASAN with lockdep passed
SMP1 and SMP4 with twelve of twelve cases. Every boot powered down normally.

Native ``rust/kernel.o`` defines all twelve entries. Native
``net/core/dev.o`` defines none of them. Fallback and C-only objects retain
the nine externally visible production entries and their local helpers.
Native ``Module.symvers`` contains five ordinary exports, three GPL exports,
and no private exports.

An external GPL module linked all eight public entries. An external
proprietary module linked the five ordinary entries. Both license classes
rejected each of the four internal entries.

Reverse disassembly shows Rust backlog selection, generic XDP routing,
ingress retry, VLAN handling, RX-handler dispatch, protocol-list matching,
drop accounting, and list policy. Strict compilation with warnings enabled,
Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass.
Strict checkpatch reports only the retained fatal handler-result check. It
reports no introduced errors or style defects.

Risk and reopening conditions
-----------------------------

A wrong backlog CPU or ownership decision can lose a packet, preserve
out-of-order flow delivery, or free an skb twice. A wrong RX-handler lifetime
can free handler data while an RCU reader still invokes the callback. A wrong
VLAN or ingress retry can recurse without bound or bypass isolation.

A wrong packet-type traversal can duplicate a final reference, underflow an
skb reference, or deliver to the wrong network namespace. A wrong PFMEMALLOC
scope can enter reclaim from a memory-reserve receive path.

Reopen this boundary if skb, packet-type, network-device, softnet, RPS, GRO,
traffic-control, netfilter, VLAN, or protocol callback layouts change. Also
reopen it for generic XDP actions, timestamp and trace ordering, backlog
congestion, PFMEMALLOC policy, handler result semantics, exact versus wildcard
delivery, list ownership, or drop-reason contracts.
