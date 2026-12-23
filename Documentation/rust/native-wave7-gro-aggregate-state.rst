.. SPDX-License-Identifier: GPL-2.0

Wave 7 native GRO aggregate state
=================================

Scope
-----

This package moves GRO packet comparison, aggregation, completion, flush,
offload lookup, NAPI reuse, and fragment receive state into Rust.
``CONFIG_RUST_GRO_AGGREGATE_STATE`` depends on ``NET`` and ``RUST``.
It is enabled by default when those dependencies exist. Disabling the option
restores complete C implementations. C-only builds disable Rust migration.

Rust directly defines these nineteen production entries:

* ``__gro_flush()``
* ``gro_find_receive_by_type()``
* ``gro_find_complete_by_type()``
* ``gro_receive_skb()``
* ``napi_gro_frags()``
* ``gro_init()``
* ``gro_cleanup()``
* ``skb_gro_receive()``
* ``skb_gro_receive_list()``
* ``gro_complete()``
* ``__gro_flush_chain()``
* ``gro_list_prepare()``
* ``gro_try_pull_from_frag0()``
* ``gro_flush_oldest()``
* ``dev_gro_receive()``
* ``gro_skb_finish()``
* ``napi_reuse_skb()``
* ``napi_frags_finish()``
* ``napi_frags_skb()``

The flush, lookup, receive, and fragment receive entries keep their five
ordinary exports. The other fourteen entries remain unexported.

Rust owns packet comparison, merge admission, ownership transfer, packet
accounting, bucket and bitmask state, reverse completion order, normal receive
batching, callback selection, final release selection, and NAPI reuse.

Call composition
----------------

``napi_gro_receive()`` calls the direct Rust ``gro_receive_skb()`` entry.
That entry marks the NAPI ID, resets GRO layout, calls the direct Rust
``dev_gro_receive()`` entry, applies the direct Rust ``gro_skb_finish()``
entry, and records receive trace exit.

``dev_gro_receive()`` calls the direct Rust list comparison, oldest flush,
fragment pull, and completion entries. It enters RCU before offload lookup
and keeps that scope through the selected callback.
The callback uses the retained C call helper directly. The retained protocol
callback wrappers continue to own callback recursion state and limits.

``gro_complete()`` selects single-packet bypass or offload completion. Rust
owns callback selection, completion result, failure warning and free, and
normal receive queuing.
``__gro_flush()`` walks the bucket bitmask. It calls
``__gro_flush_chain()``, which removes and completes each packet in reverse
age order.

``napi_gro_frags()`` calls the direct Rust fragment extraction and finish
entries and the direct Rust receive-policy entry. Fragment extraction keeps
packet layout repair in the retained layout helper and restores the protocol
through the retained Ethernet primitive.

Fallback and non-direct KASAN paths call complete C implementations of all
nineteen entries. C-only has no Rust GRO object. Every C implementation keeps
the original policy, RCU, callback, accounting, flush, and release order.

Retained helpers
----------------

The package adds 120 unexported helpers under the
``rust_helper_gro_`` prefix in ``net/core/gro.c``.
Every helper has one layout access, primitive operation, callback invocation,
or retained boundary.

Synchronization, list, bucket, free, and trace helpers retain RCU locking,
list traversal and publication, bucket bits, normal receive list handoff,
NAPI IDs, packet release, and existing tracepoints.
Examples include ``rcu_read_lock()``, ``list_prev()``,
``skb_add_head()``, ``rx_add_tail()``, ``rx_deliver()``, ``test_bit()``,
``mark_napi_id()``, and ``trace_receive_entry()``.

Offload and callback helpers retain RCU offload traversal, callback presence,
raw indirect-call invocation, and completion warnings.
Rust selects the matching protocol and controls when each helper runs.

GRO callback helpers retain access to the private ``napi_gro_cb`` layout.
Rust reads and updates flush, count, free, same-flow, last, age, checksum,
and fragment-zero state.
The C reset helper also checks the original callback-size and alignment
invariants.

Packet-layout helpers retain ``sk_buff`` and ``skb_shared_info`` fields,
device metadata, checksum state, GSO state, fragment counts, owner release,
Ethernet-header access, pull and push primitives, and page-pool or zero-copy
classification.
They do not select an aggregation path.

Merge and accounting helpers retain fragment copying, stolen-head fragment
construction, head trimming, fragment-list linking, packet pull, shared-frag
flags, and truesize, length, and data-length accounting.
Rust checks admission limits, chooses tail, stolen-head, or fragment-list
merge, sets the release class, and controls accounting order.

Reuse and fragment helpers retain NAPI packet reset, VLAN and timestamp reset,
page mapping for ``frag0``, Ethernet type translation, impossible-packet
warnings, final free classes, and fragment-zero advancement.
Rust selects the pfmemalloc, slow-GRO, malformed-header, normal, held, merged,
or consumed path.

C retains packet, shared-info, GRO bucket, NAPI callback, offload, and device
layouts. C also retains page and fragment storage, RCU, offload registration,
packet copy and free primitives, callback ABI, hardware alignment rules, and
complete fallback implementations.

Rust ownership
--------------

Initialization and cleanup
--------------------------

``gro_init()`` clears all eight bucket heads and counts, the bucket bitmask,
the cached NAPI ID, the normal receive list, and its count.
``gro_cleanup()`` captures each next entry before freeing packets from every
hash bucket and the normal receive list. It resets all counts, the bitmask,
and the cached NAPI ID.

Flow comparison
---------------

``gro_list_prepare()`` hashes the incoming packet and compares each pending
packet. Rust clears same-flow for a hash mismatch. It compares device, VLAN,
metadata, and MAC state for equal hashes. For slow-GRO packets it also
compares socket, metadata destination, conntrack, traffic-control extension,
and PSP state.

Receive policy
--------------

``dev_gro_receive()`` computes the bucket, handles GRO elision, prepares the
bucket, and searches the RCU-protected offload list.
Rust resets the GRO callback body, initializes packet count and flush state,
applies GSO admission, initializes checksum state, and selects the matching
offload callback.

Rust interprets callback percentage and packet state. A returned packet is
removed, completed, and subtracted from the bucket. A consumed callback result
returns without publication. A same-flow result reports merged or merged-free.
A flush result or unavailable callback follows the normal path.
For a new held packet, Rust flushes the oldest packet when the bucket is full,
pulls the GRO offset, publishes age and last state, sets GSO size, adds the
packet at the bucket head, and updates the bitmask.

Merge ownership
---------------

``skb_gro_receive()`` rejects mixed page-pool or zero-copy packets.
It rejects packets over the device GRO maximum, over the legacy size limit
when the protocol or encapsulation cannot continue, and over the linear
segment limit.
Rust chooses tail-fragment merge, stolen-head merge, or fragment-list merge.
It sets the correct free class. Rust transfers packet ownership only on the
fragment-list path, releases header state, and updates both the aggregate and
its previous tail.

``skb_gro_receive_list()`` applies legacy-size and flush admission, attempts a
linear pull, and records pull failure as a flush. After success, Rust links
the packet, pulls its GRO offset, updates count, transfers ownership, updates
length and shared-fragment accounting, and marks same-flow.

Completion and flush
--------------------

``gro_complete()`` handles one-segment packets without a callback.
For aggregates, it clears encapsulation, enters RCU, searches completion
offload handlers, calls the selected handler, and exits RCU.
A missing or failed completion warns and frees the packet. A successful
completion queues the aggregate on the normal receive list.
Rust applies the normal receive batch threshold and hands off the list.

``__gro_flush_chain()`` walks newest to oldest through retained list
primitives. When old-only flush mode is set, a packet with the current age
stops that bucket. Each removed packet is completed and the bucket count
decreases. Rust clears the bitmask bit after the bucket becomes empty.
``__gro_flush()`` scans a snapshot of the bitmask and calls the direct
chain entry for occupied buckets in ascending order.

Oldest flush
------------

``gro_flush_oldest()`` removes the last packet from a full bucket and calls
the direct completion entry. It leaves the bucket count unchanged for the
caller that admits a new packet.

Final disposition
-----------------

``gro_skb_finish()`` queues normal packets. For merged-free packets Rust
selects stolen-head release, regular packet release, or NAPI consumed release
from the packet class. Held, merged, and consumed packets require no final
action from this entry.

``gro_receive_skb()`` owns NAPI ID marking, GRO offset reset, receive trace
ordering, direct policy dispatch, final disposition, and receive trace exit.

NAPI reuse and fragments
------------------------

``napi_reuse_skb()`` consumes pfmemalloc packets. For reusable packets Rust
restores linear state, reserve, VLAN tag, device, receive interface, packet
type, encapsulation, checksum state, GSO state, and timestamp state.
For slow-GRO packets Rust also orphans the socket, resets extensions, resets
conntrack, and clears slow state before assigning the packet back to NAPI.

``napi_frags_skb()`` removes the packet from NAPI, restores MAC and GRO layout,
and obtains its Ethernet header through the fast fragment-zero path or the
linear slow path. Rust owns malformed-header warning and reuse rollback.
Rust advances ``frag0`` and pulls the Ethernet header before publishing the
protocol.

``napi_frags_finish()`` restores the Ethernet header and resolves its type for
normal and held packets. It queues normal packets. For merged-free packets it
selects stolen-head release or NAPI reuse. Merged and consumed packets need no
action.

``napi_gro_frags()`` owns fragment extraction, receive tracing, direct policy
dispatch, fragmented finish, and return classification.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all nineteen selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN retain the
Rust object but define no package entry, helper, or test control in it.
All entries keep the original export class. Every helper and test control
remains unexported.

KUnit, failure, and isolation
-----------------------------

The package adds five common KUnit cases in
``lib/tests/gro_aggregate_state_kunit.c``. They run with the native Rust
implementation and every complete C implementation:

* Initialization and cleanup verify all bucket and normal-list state and
  release retained packets.
* Merge and list receive verify fragment-list aggregation, same-flow marking,
  length and count accounting, page-pool rejection, flush rejection, and pull
  rollback.
* Real offload receive verifies ordinary and aggregate receive, oldest flush,
  completion callbacks, bitmask updates, and normal-list delivery.
* Fragment receive verifies Ethernet extraction, protocol publication,
  Ethernet restoration, held state, and flush completion.
* Four coordinated workers perform 64 GRO receive and flush rounds on
  independent GRO nodes.

The three native-only cases cover:

* NAPI reuse verifies linear reset, device and checksum state, GSO reset,
  timestamp reset, packet ownership, and pfmemalloc consumption.
* Thirty-eight injected entry and progress failures across all nineteen
  entries verify exact consumed-failure counting and successful recovery.
* Rust stage counters and ordered trace records verify initialization,
  receive, comparison, finish, and cleanup sequencing.

Rust adds eight focused KUnit controls with the prefix
``rust_gro_aggregate_test_``:

* ``reset()``, ``scope()``, and ``capture()`` select isolated observation.
* ``fail_next()`` injects one entry and stage failure.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report failure, stage, and trace results.

These controls live outside the 120 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/gro_aggregate_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Test and build evidence
-----------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their build logs report no compiler warning or error.
The final formal images use image numbers 6, 2, 2, 2, 2, 3, 2, and 2 in that
order.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the eight-case
suite at SMP1 and SMP4. Fallback, C-only, and non-direct KASAN pass the five
common cases at SMP1 and SMP4. SMP1 skips the four-worker concurrency case.
SMP4 runs all cases, giving fourteen focused runs and 94 executed cases with
no failure or skip beyond the expected SMP1 concurrency skip.

An adjacent Native tree enables GRO aggregate state, NAPI lifecycle,
network receive dispatch, and SKB lifecycle tests. At SMP4, the four suites
pass 42 cases without a skip or diagnostic.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

KASAN and KASAN Native rebuild their package Rust, GRO, and present KUnit
objects with a 2048-byte warning threshold.
Both builds report no compiler diagnostic.
Every rebuilt object matches its final 4096-byte object byte for byte.
The restored objects match their saved final objects, and focused and
startup checks repeat successfully.

Object and export evidence
--------------------------

The final object audit covers eight classes and 152 entry instances with no
failure.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 2001, 1478, 1478, 6864, 2956, 2001, 2001, and 1344
instructions across their nineteen entry bodies.
The combined disassembled total is 20123 instructions.
Every entry body is non-empty.

The KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/gro_aggregate_state_kunit.o`` object only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final symbol table preserves the five ordinary exports.
The fourteen internal entries, all 120 helpers, and all eight controls receive
no export.

Four external-module probes ran against the final Production tree and its
formally generated ``Module.symvers``.
The GPL and proprietary probes both resolved the five ordinary exports and
failed for all fourteen unexported entries.
The helper probe failed for all 120 helpers: modpost emitted ten unresolved
symbol errors and suppressed 110 more warnings.
The control probe failed for all eight controls.

Static validation evidence
--------------------------

The package Rust source passes direct Rustfmt.
Direct clang-format passes the new C header and KUnit source.
Changed-hunk clang-format produces no changes for ``net/core/gro.c``.
Native and Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict patch and commit checkpatch report no errors or warnings.

Risk
----

A comparison defect can merge different devices, VLANs, MAC headers,
metadata, sockets, conntrack state, traffic-control extensions, or PSP state.
An admission defect can mix page-pool packets, accept zero-copy packets,
ignore flush state, exceed GRO size limits, or publish a packet into a full
bucket.

An accounting defect can count segments twice, miss a tail update, leave the
wrong truesize, retain socket ownership, or release a packet that is still in
a fragment list. A bucket defect can leave a stale bitmask entry, complete
packets in forward age order, reuse a stale next pointer, or skip the oldest
flush.

A completion defect can enter RCU late, leave RCU early, choose the wrong
offload handler, free a failed aggregate twice, or queue a packet before the
completion contract.

An NAPI defect can reuse a pfmemalloc packet, misrestore headroom, omit a
slow-GRO reset, pull a malformed Ethernet header without rollback, lose
protocol state, or free a merged packet before its fragment owner finishes.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, remove a complete fallback, or move GRO policy
into C.
