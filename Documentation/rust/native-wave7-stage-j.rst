.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage J gate
===================

Scope
-----

Stage J closes IPv4 and IPv6 route lookup, GRO aggregation, GSO segmentation,
netfilter verdict evaluation, and connection-tracking state.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust and
retains complete C fallback and C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - J1
     - ``ipv4-route-lookup-state``
     - ``85801767ff7c8785a6507cf62a79117643748159``
   * - J2
     - ``ipv6-route-lookup-state``
     - ``891865d5685616d90b29729818206998019b331f``
   * - J3
     - ``gro-aggregate-state``
     - ``b330eb887dca7204bac6a6e2860a55eca5d3b5a1``
   * - J4
     - ``gso-segment-state``
     - ``c55d59635e9ad7ea9030b51d3d95fde1f3b2a2f0``
   * - J5
     - ``netfilter-verdict-state``
     - ``d367c664a6f79ab35ab5eef8d83059c8a5043292``
   * - J6
     - ``netfilter-conntrack-state``
     - ``6d0932350ba8a73e6bc57aa824d29eecb4edf97a``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 55 production entries.
Their package C objects retain 414 named ``rust_helper_*`` helpers.

* J1 defines eight IPv4 route entries and adds 55
  ``rust_helper_ipv4_route_*`` helpers.
  It adds eight Rust KUnit controls.
* J2 defines thirteen IPv6 route entries and adds 72
  ``rust_helper_ipv6_route_*`` helpers.
  It adds eight Rust KUnit controls.
* J3 defines nineteen GRO entries and adds 120
  ``rust_helper_gro_*`` helpers.
  It adds eight Rust KUnit controls.
* J4 defines seven GSO entries and adds 89
  ``rust_helper_gso_*`` helpers.
  It adds eight Rust KUnit controls.
* J5 defines two netfilter verdict entries and adds nine
  ``rust_helper_nf_verdict_*`` helpers.
  It adds nine Rust KUnit controls.
* J6 defines six connection-tracking entries and adds 69
  ``rust_helper_nf_ct_*`` helpers.
  It adds ten Rust KUnit controls.
  Rust also defines the unexported connection-tracking GC recovery entry.

The 51 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 414-helper production boundary.
The package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
Production, Fallback, KASAN fallback, and C-only expose no package KUnit
controls.

Rust owns route lookup and cache selection, route allocation and exception
handling, packet aggregation and completion, segmentation plans and rollback,
verdict traversal and packet-list ownership, connection lookup and retry,
hash insertion and confirmation order, deletion rollback, and reference
transfer.
C retains route, neighbour, packet, shared-info, offload, hook-entry, queue,
connection, tuple, zone, hash, accounting, extension, lock, RCU, allocator,
callback, and hardware layouts and primitives.

The original export classes remain unchanged.
The 55 selected entries contain 13 ordinary exports, 21 GPL-only exports, and
21 unexported entries.

* J1 keeps one ordinary export, four GPL-only exports, and three unexported
  entries.
* J2 keeps two ordinary exports, seven GPL-only exports, and four unexported
  entries.
* J3 keeps five ordinary exports and fourteen unexported entries.
* J4 keeps three ordinary exports and four GPL-only exports.
* J5 keeps both selected entries as ordinary exports.
* J6 keeps all six selected entries as GPL-only exports.
  Its internal GC recovery entry is unexported.

Every package retains complete C fallback and C-only bodies for its selected
entries.
All package helpers, private bridges, KUnit controls, internal recovery
entries, and package KUnit object symbols remain unexported.

Integrated runtime gate
-----------------------

The final Stage J matrix used Native image ``#22``, KASAN Native image
``#23``, KCSAN image ``#24``, and PREEMPT_RT image ``#23``.
The four gate builds enabled all six Stage J package KUnit configurations and
disabled ``CONFIG_KUNIT_ALL_TESTS``.
Each exact KUnit selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``ipv4_route_lookup_state``
     - 6
     - 20 pass, 4 expected skip
     - 24 pass
   * - ``ipv6_route_lookup_state``
     - 6
     - 20 pass, 4 expected skip
     - 24 pass
   * - ``gro_aggregate_state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``gso_segment_state``
     - 7
     - 24 pass, 4 expected skip
     - 28 pass
   * - ``netfilter_verdict_state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``netfilter_conntrack_state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - Total
     - 43
     - 148 pass, 24 expected skip
     - 172 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 37 pass, 6 expected skip
     - 43 pass
   * - KASAN Native
     - 37 pass, 6 expected skip
     - 43 pass
   * - KCSAN
     - 37 pass, 6 expected skip
     - 43 pass
   * - PREEMPT_RT with lockdep
     - 37 pass, 6 expected skip
     - 43 pass
   * - Total
     - 148 pass, 24 expected skip
     - 172 pass

The 48 focused starts selected 344 cases.
All 320 eligible cases passed.
The 24 SMP1 concurrency cases skipped as expected.
No case failed, and no start reported an unexpected runtime diagnostic.
KCSAN ran with ``nohz=off``.

Adjacent and startup coverage
-----------------------------

The final package evidence contains expanding Native SMP4 adjacent runs:

.. list-table::
   :header-rows: 1

   * - Evidence
     - Adjacent suites
     - Suite count
     - Case instances
   * - Stage J2
     - IPv4 route, IPv6 route, route-neighbour state, neighbour lifecycle,
       and IPv6 transport
     - 5
     - 30 pass
   * - Stage J3
     - GRO aggregate, NAPI lifecycle, network receive dispatch, and SKB
       lifecycle
     - 4
     - 42 pass
   * - Stage J4
     - ``net_core``
     - 1
     - 12 pass
   * - Stage J5
     - ``netfilter_hook_state``
     - 1
     - 7 pass
   * - Stage J6
     - ``netfilter_hook_state`` and ``netfilter_verdict_state``
     - 2
     - 15 pass

The J2 adjacent image includes the IPv4 route package together with the IPv6
route package.
The package adjacent matrices overlap across the stage.
They contain 13 suite instances and pass 106 case instances without a skip or
runtime diagnostic.

Each package ran 16 final KUnit-disabled startup checks.
The six packages therefore ran 96 final startup checks.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line enables KUnit auto-run.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, or lock-dependency complaint.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and successful restoration:

* J1 injects eight route entry and progress failures. It preserves route,
  destination, cache, reference, and packet state and recovers allocation,
  lookup, flow, PMTU, and redirect paths.
* J2 injects fourteen entry and stage failures across all thirteen entries. It
  preserves route, destination, cache, reference, packet, and exception state
  and recovers allocation, lookup, policy, input, output, PMTU, and redirect
  paths.
* J3 injects thirty-eight entry and progress failures across all nineteen
  entries. It preserves packet, list, bucket, bitmask, fragment, ownership, and
  accounting state and recovers merge, receive, flush, completion, offload,
  reuse, and fragment paths.
* J4 injects eight validation, dispatch, planning, segment creation, and
  fragment-list failures. It preserves packet, list, output segment, ownership,
  and accounting state and recovers dispatch, validation, planning, creation,
  and completion paths.
* J5 injects terminal queue failures and exercises later bypass recovery for
  single packets and packet lists. It preserves input-list ordering, packet
  ownership, and invalid-verdict completion.
* J6 injects insertion and confirmation chain limits and a destroy-event
  failure. It preserves hash links, confirmation state, references,
  bottom-half exclusion, and event state and recovers insertion, confirmation,
  deletion, repeated deletion, and GC expiry paths.

All six packages run four-worker concurrency, failure injection, rollback,
operation-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN Native, KCSAN, and
PREEMPT_RT evidence contains no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

The 48 final package class build logs and four final Stage J gate build logs
pass ``LLVM=1 W=1`` with no compiler warning or error.
The four gate logs contain only the existing ignored
``Documentation/.renames.txt`` notice.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
55 selected entries.
Their package C objects define none of the selected entries and retain the
recorded helper counts.
Fallback, KASAN, and C-only C objects own every complete C implementation.
C-only builds no Rust migration object.

All package ``Module.symvers`` sets preserve 13 ordinary exports, 21 GPL-only
exports, and 21 unexported entries.
No selected entry, helper, private bridge, KUnit control, internal recovery
entry, or package KUnit object is exported.
External-module probes enforce the export classes and reject selected
unexported entries, production helper sets, and native test controls.

Disassembly contains one non-empty body for every selected entry in every
formal configuration class.
The combined package object audits cover 440 entry instances across eight
classes and report 75073 instructions.
No entry is missing or empty.
Strict 2048-byte object rebuilds and saved-object comparisons report no
mismatch.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
All 42 negative variants are rejected as intended.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, commit-email checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only existing unrelated documentation warnings.
Preserved failed or interrupted attempts remain in their numbered logs and
are excluded from final evidence.

Open risks
----------

The six retained-boundary inventories record the remaining integration risks:

* An IPv4 route defect can select the wrong cache, reverse reference transfer,
  publish an invalid exception, or complete before XFRM handoff stabilizes.
* An IPv6 route defect can use stale policy order, omit a cache reference, enter
  RCU too late, publish a partial exception, or complete a redirect in the
  wrong order.
* A GRO defect can merge incompatible packets, corrupt bucket accounting, omit
  a completion callback, reverse flush order, or leave stale bitmask state.
* A GSO defect can admit an invalid plan, leak a partial segment, restore a
  failed list incorrectly, transfer ownership twice, or publish a segment
  before composition stabilizes.
* A verdict defect can skip a hook, map a drop error incorrectly, consume a
  queue failure twice, restore a consumed packet, or reverse accepted-list
  order.
* A conntrack defect can close RCU early, publish a partial entry, reverse
  confirmation links, merge unlike flows, leak a bucket lock, or transfer a
  destroyed reference twice.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, or move state-machine policy into C.
Object, failure, concurrency, diagnostic, adjacent, ABI, disassembly, and
startup evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage J evidence reports an unexplained defect.

Gate decision
-------------

Stage J passes.
All six packages are complete.
The 48 integrated focused starts passed 320 eligible cases, skipped 24 expected
SMP1 concurrency cases, and failed no case.
The package adjacent evidence passed 106 of 106 case instances.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

No Stage J package or gate dependency remains pending.
Wave 7 progress is now 60 completed mandatory packages and ten completed stage
gates.
Stage K may start with ``blk-mq-request-state``.
