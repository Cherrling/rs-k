.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage I gate
===================

Scope
-----

Stage I closes socket memory accounting, receive queues, error publication,
attached filters, wakeups, and control-group ownership state.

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
   * - I1
     - ``socket-memory-state``
     - ``644f7948d794``
   * - I2
     - ``socket-receive-queue-state``
     - ``cf80d3bcf58b``
   * - I3
     - ``socket-error-state``
     - ``48355cc0a46e``
   * - I4
     - ``socket-filter-state``
     - ``b395f93019a0``
   * - I5
     - ``socket-wake-state``
     - ``a94ec5763363``
   * - I6
     - ``socket-cgroup-state``
     - ``1e8eb97b99b6``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 38 production entries.
Their package C objects retain 183 named ``rust_helper_*`` helpers.

* I1 defines five socket-memory entries and adds 27
  ``rust_helper_socket_memory_*`` helpers.
  It adds eight Rust KUnit controls.
* I2 defines seven receive-queue entries and adds 57
  ``rust_helper_socket_receive_queue_*`` helpers.
  It adds eight Rust KUnit controls.
* I3 defines five socket-error entries and adds 26
  ``rust_helper_socket_error_*`` helpers.
  It adds eight Rust KUnit controls.
* I4 defines ten attached-filter entries and adds 34
  ``rust_helper_socket_filter_*`` helpers.
  It adds eight Rust KUnit controls.
* I5 defines seven wake entries and adds 19
  ``rust_helper_socket_wake_*`` helpers.
  It adds eight Rust KUnit controls.
* I6 defines four cgroup-state entries and adds 20
  ``rust_helper_socket_cgroup_*`` helpers.
  It adds nine Rust KUnit controls.

The 49 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 183-helper production boundary.
The package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
Production, Fallback, KASAN fallback, and C-only expose no package KUnit
controls.

Rust owns socket-memory admission and pressure decisions, receive-queue
insertion and disposal, error publication and collection, filter lifecycle and
execution results, wake selection and signal dispatch, cgroup reference
selection and policy transfer, ordering, rollback, and completion.
C retains socket, SKB, queue, waitqueue, filter, BPF, file, signal, task,
css-set, cgroup, socket-cgroup-data, lock, RCU, and callback layouts and
primitives.

The original export classes remain unchanged.
The 38 selected entries contain 16 ordinary exports, two GPL-only exports, and
20 unexported entries.

* I1 keeps two ordinary exports and three unexported entries.
* I2 keeps seven ordinary exports.
* I3 keeps four ordinary exports and one unexported entry.
* I4 keeps one ordinary export, two GPL-only exports, and seven unexported
  entries.
* I5 keeps two ordinary exports and five unexported entries.
* I6 keeps all four selected entries unexported.

I5 retains complete C fallback and C-only bodies for its seven entries.
I6 replaces the four old socket-lifecycle C adapters with direct Rust entries
and retains one socket-layout pointer helper.
All package helpers, private bridges, KUnit controls, and package KUnit object
symbols remain unexported.

Integrated runtime gate
-----------------------

The final Stage I matrix used Native image ``#41``, KASAN Native image
``#41``, KCSAN image ``#41``, and PREEMPT_RT image ``#41``.
The four gate builds enabled all six Stage I package KUnit configurations and
disabled ``CONFIG_KUNIT_ALL_TESTS``.
Each exact KUnit selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``socket_memory_state``
     - 11
     - 44 pass
     - 44 pass
   * - ``socket_receive_queue_state``
     - 13
     - 52 pass
     - 52 pass
   * - ``socket_error_state``
     - 12
     - 48 pass
     - 48 pass
   * - ``socket_filter_state``
     - 13
     - 52 pass
     - 52 pass
   * - ``socket_wake_state``
     - 10
     - 40 pass
     - 40 pass
   * - ``socket_cgroup_state``
     - 8
     - 32 pass
     - 32 pass
   * - Total
     - 67
     - 268 pass
     - 268 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 67 pass
     - 67 pass
   * - KASAN Native
     - 67 pass
     - 67 pass
   * - KCSAN
     - 67 pass
     - 67 pass
   * - PREEMPT_RT with lockdep
     - 67 pass
     - 67 pass
   * - Total
     - 268 pass
     - 268 pass

The 48 focused starts selected 536 cases.
All 536 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Adjacent and startup coverage
-----------------------------

Each package ran an expanding Native SMP4 adjacent matrix that enabled the
prior Stage I suites:

.. list-table::
   :header-rows: 1

   * - Package
     - Final image
     - Visible suites
     - Pass totals
     - Case instances
   * - I1
     - 25
     - 34
     - 23
     - 581
   * - I2
     - 28
     - 34
     - 23
     - 583
   * - I3
     - 30
     - 35
     - 24
     - 595
   * - I4
     - 33
     - 36
     - 25
     - 608
   * - I5
     - 39
     - 37
     - 26
     - 618
   * - I6
     - 40
     - 39
     - 28
     - 637
   * - Total
     -
     - 215
     - 149
     - 3622

All selected matrices passed without failure, skip, or runtime diagnostic.
The I6 matrix passed three consecutive SMP4 starts on image 40.
The matrices contain overlapping suites, so the cumulative suite count does
not represent unique suites across Stage I.

All 48 final Stage I package build classes passed ``LLVM=1 W=1``.
The four final gate builds also passed ``LLVM=1 W=1``.
The KASAN Native gate build uses the documented 4096-byte compatibility
threshold only for unrelated existing frames.
The fixed 2048-byte KASAN and KASAN Native package-object rebuilds match the
objects used by the final package images byte for byte.

Final KUnit-disabled startup coverage contains 96 starts.
Each package runs at SMP1 and SMP4 across all eight configuration classes.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line enables KUnit auto-run.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and restored paths:

* I1 injects failure through socket-memory admission and pressure entries.
  It preserves socket, SKB, memory, page, and limit state and recovers memory
  accounting, admission, forward-allocation, and completion paths.
* I2 injects failure through receive-queue insertion, coalescing, and purge
  entries. It preserves socket, SKB, queue, ownership, and accounting state
  and recovers normal, drop, reason, purge, and completion paths.
* I3 injects failure through error publication, queueing, collection, and
  clear entries. It preserves socket, SKB, error-queue, and completion state
  and recovers error, queue, dequeue, recv-error, and clear paths.
* I4 injects failure through filter attachment, lifecycle, and execution
  result entries. It preserves socket, filter, BPF, reference, and callback
  state and recovers attachment, replacement, release, dispatch, and teardown
  paths.
* I5 injects failure through wakeup, asynchronous notification, writeability,
  SIGURG, and callback entries. It preserves waitqueue, file, asynchronous,
  flag, signal, and read/write-memory state and recovers wake, notification,
  dispatch, and completion paths.
* I6 injects failure through allocation, cloning, release, and receive-policy
  entries. It preserves task, context, css-set, cgroup, BPF, priority, and
  class state and recovers allocation, interrupt selection, receive, clone,
  release, and completion paths.

All six packages run four-worker concurrency, deterministic repeats where
defined, failure injection, rollback, operation-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN Native, KCSAN, and
PREEMPT_RT logs contain no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

All 48 package class build logs and the four gate build logs pass
``LLVM=1 W=1`` with no compiler warning or error.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
38 selected entries.
Their package C objects define none of the selected entries and retain the
recorded helper counts.
Fallback, KASAN, and C-only C objects own every complete C implementation.
C-only builds no Rust migration object.

All eight final ``vmlinux.symvers`` sets preserve 16 ordinary exports, two
GPL-only exports, and 20 unexported selected entries.
No selected entry, helper, private bridge, KUnit control, or package KUnit
object symbol appears as a module export.
External-module probes enforce the export classes, reject selected unexported
entries, production helper sets, and native test controls.

Disassembly contains one non-empty body for every selected entry in every
configuration class.
The package object audits cover 304 entry instances in eight classes and
report no missing or empty entry.
The combined disassembled total is 42279 instructions.
The strict 2048-byte object rebuilds and saved-object comparisons report no
mismatch.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a Fallback Rust definition, a missing Fallback C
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

* A socket-memory defect can admit an invalid socket, ignore a pressure limit,
  charge the wrong owner, reverse reclaim order, or complete before accounting
  ownership stabilizes.
* A receive-queue defect can expose a partial SKB, coalesce incompatible
  fragments, lose a packet reason, release an SKB early, or purge outside its
  required socket contract.
* A socket-error defect can publish an incomplete error, duplicate an SKB
  reference, reverse queue and clear order, skip a reason, or complete with
  stale error state.
* A filter defect can attach a partial program, lose or duplicate a reference,
  execute with stale result state, publish a replacement early, or release BPF
  storage before its final user leaves.
* A wake or asynchronous defect can enter RCU too late, wake without a
  sleeper, dispatch the wrong signal, ignore flag transitions, or read a wait
  object outside its required RCU contract.
* A cgroup defect can choose the interrupted task's cgroup, publish before
  acquiring references, reverse BPF and cgroup release, write non-zero class
  identity in interrupt context, or update priority and class in the wrong
  order.

Object, failure, concurrency, diagnostic, adjacent, ABI, disassembly, and
startup evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage I evidence reports an unexplained defect.

Gate decision
-------------

Stage I passes.
All six packages are complete.
The 48 integrated focused starts passed 536 of 536 cases.
The cumulative adjacent evidence passed 3622 of 3622 case instances.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

No Stage I package or gate dependency remains pending.
Wave 7 progress is now 53 completed mandatory packages and nine completed
stage gates.
Stage J may start with ``ipv4-route-lookup-state``.
