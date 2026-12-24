.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage K gate
===================

Scope
-----

Stage K closes block-mq request allocation, scheduler state, elevator
selection and switching, request timeout state, block throttling, and gendisk
lifecycle state.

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
   * - K1
     - ``blk-mq-request-state``
     - ``4f4dc5fdac6ef86fbf2c72b6199e52dbb83ebb4cd``
   * - K2
     - ``blk-mq-scheduler-state``
     - ``8387ca116ef581fc761bdef10898e79621acad80``
   * - K3
     - ``elevator-switch-state``
     - ``af652998a667f5d5676b02b08d68d3da417fe346``
   * - K4
     - ``request-timeout-state``
     - ``d9aac5ae6cb04d28bd4633e03dc95b59d5c51b12``
   * - K5
     - ``block-throttle-state``
     - ``f000cee0db0691af7eb34374c1e95052bde40bbd``
   * - K6
     - ``gendisk-lifecycle-state``
     - ``457fb87ba79632a6b98385e2cdee5457fe13897e``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 75 production entries.
Their package C objects retain 395 named ``rust_helper_*`` helpers.

* K1 defines eight blk-mq request entries and adds 58
  ``rust_helper_blk_mq_request_*`` helpers.
  It adds seven Rust KUnit controls.
* K2 defines eighteen blk-mq scheduler entries and adds 49
  ``rust_helper_blk_mq_scheduler_*`` helpers.
  It adds seven Rust KUnit controls.
* K3 defines eight elevator switch entries and adds 44
  ``rust_helper_elevator_switch_*`` helpers.
  It adds thirteen Rust KUnit controls.
  Rust also defines three unexported C ABI callbacks for retained kobject and
  sysfs metadata.
* K4 defines thirteen request timeout entries and adds 52
  ``rust_helper_request_timeout_*`` helpers.
  It adds seven Rust KUnit controls.
* K5 defines fourteen block throttle entries and adds 86
  ``rust_helper_block_throttle_*`` helpers.
  It adds seven Rust KUnit controls.
* K6 defines fourteen gendisk lifecycle entries and adds 106
  ``rust_helper_gendisk_lifecycle_*`` helpers.
  It adds seven Rust KUnit controls.

The 48 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 395-helper production boundary.
The package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
Production, Fallback, KASAN, and C-only expose no package KUnit controls.

Rust owns request cache admission and allocation retry, scheduler dispatch and
resource rollback, elevator selection and switch ownership, timeout scan and
abort ordering, throttle service-tree and slice policy, and gendisk
allocation, registration, death, removal, and final release.
C retains request, queue, context, hardware-context, elevator, resource, timer,
workqueue, throttle, gendisk, block-device, device, backing-device, kobject,
xarray, lock, RCU, allocator, callback, and diagnostic layouts and primitives.

The original export classes remain unchanged.
The 75 selected entries contain 12 ordinary exports, 10 GPL-only exports, and
53 unexported entries.

* K1 keeps five ordinary exports and three GPL-only exports.
* K2 keeps two GPL-only exports and sixteen unexported entries.
* K3 keeps two GPL-only exports and six unexported entries.
* K4 keeps three ordinary exports, one GPL-only export, and nine unexported
  entries.
* K5 keeps all fourteen entries unexported.
* K6 keeps four ordinary exports, two GPL-only exports, and eight unexported
  entries.

Every package retains complete C fallback and C-only bodies for its selected
entries.
All package helpers, the three elevator callbacks, KUnit controls, and package
KUnit object symbols remain unexported.

Integrated runtime gate
-----------------------

The final Stage K matrix used Native image ``#60``, KASAN Native image
``#24``, KCSAN image ``#25``, and PREEMPT_RT image ``#24``.
The four gate builds enabled all six Stage K package KUnit configurations and
disabled ``CONFIG_KUNIT_ALL_TESTS``.
Each exact KUnit selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``blk_mq_request_state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``blk_mq_scheduler_state``
     - 12
     - 44 pass, 4 expected skip
     - 48 pass
   * - ``elevator_switch_state``
     - 16
     - 60 pass, 4 expected skip
     - 64 pass
   * - ``blk_mq_request_timeout_state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``block_throttle_state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``gendisk_lifecycle_state``
     - 9
     - 32 pass, 4 expected skip
     - 36 pass
   * - Total
     - 65
     - 236 pass, 24 expected skip
     - 260 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 59 pass, 6 expected skip
     - 65 pass
   * - KASAN Native
     - 59 pass, 6 expected skip
     - 65 pass
   * - KCSAN
     - 59 pass, 6 expected skip
     - 65 pass
   * - PREEMPT_RT with lockdep
     - 59 pass, 6 expected skip
     - 65 pass
   * - Total
     - 236 pass, 24 expected skip
     - 260 pass

The 48 focused starts selected 520 cases.
All 496 eligible cases passed.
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
   * - K1
     - ``blk_mq_tag_state`` and ``block_request_queue_state``
     - 2
     - 13 pass
   * - K2
     - ``blk_mq_tag_state``, ``blk_mq_request_state``, and
       ``block_request_queue_state``
     - 3
     - 21 pass
   * - K3
     - ``blk_mq_scheduler_state``, ``blk_mq_request_state``, and
       ``block_request_queue_state``
     - 3
     - 24 pass
   * - K4
     - ``blk_mq_scheduler_state``, ``blk_mq_request_state``, and
       ``block_request_queue_state``
     - 3
     - 24 pass
   * - K5
     - ``elevator_switch_state``, ``blk_mq_scheduler_state``,
       ``blk_mq_request_timeout_state``, ``blk_mq_request_state``, and
       ``block_request_queue_state``
     - 5
     - 50 pass
   * - K6
     - ``elevator_switch_state``, ``blk_mq_scheduler_state``,
       ``blk_mq_request_timeout_state``, ``blk_mq_request_state``, and
       ``block_request_queue_state``
     - 5
     - 50 pass

The package adjacent matrices overlap across the stage.
They contain 21 suite instances and pass 182 case instances without a skip or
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

* K1 injects ten request-state stages: allocation, cache, queue entry,
  batch, tag, late initialization, start, remote completion, end, and free.
  It preserves queue, tag, request, accounting, and callback state and recovers
  every failed path.
* K2 injects ten scheduler-state stages: batch-context allocation and
  insertion, scheduler tags, scheduler data, resources, scheduler
  initialization, hardware-context initialization, dispatch-budget
  acquisition, request dispatch, and merge admission. It preserves tag maps,
  contexts, resources, and scheduler callbacks and recovers every rollback
  path.
* K3 exercises mandatory callback, ``io_cq``, cache, kobject, switch
  publication, resource, initialization, and queue-count reattachment
  failures. It preserves registry, queue-scheduler, resource, kobject, and
  module-reference state and recovers each failed transaction.
* K4 injects ten request-timeout stages: requeue reset, admission, kick,
  work, timeout callback, timer reset, abort, expiry check, timeout scan, and
  timeout work. It preserves requeue lists, deadlines, timers, callbacks, and
  request state and recovers every failed path.
* K5 injects thirteen observed production stages across policy lifecycle,
  queue activation and teardown, carryover, configuration, service-tree,
  charging, dispatch, cancellation, and final release. It preserves policy,
  queue, tree, timer, and work state and recovers each failed operation.
* K6 injects twenty production stages across disk allocation, registration,
  removal, queue serialization, and release. It preserves queue ownership,
  bdi, block devices, partitions, xarray state, and callbacks and recovers
  every failed stage.

All six packages run four-worker concurrency, failure injection, rollback,
operation-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN, KASAN Native, KCSAN, and
PREEMPT_RT evidence contains no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

The 48 final package class build logs and four final Stage K gate build logs
pass ``LLVM=1 W=1`` with no compiler warning or error.
The four gate logs contain only the existing ignored
``Documentation/.renames.txt`` notice.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
75 selected entries.
Their package C objects define none of the selected entries and retain the
recorded helper counts.
Fallback, non-direct KASAN, and C-only C objects own every complete C
implementation.
C-only builds no Rust migration object.

All package ``Module.symvers`` sets preserve 12 ordinary exports, 10 GPL-only
exports, and 53 unexported entries.
No selected entry, helper, elevator callback, KUnit control, or package KUnit
object is exported.
External-module probes enforce the export classes and reject selected
unexported entries, production helper sets, callbacks, and native test
controls.

Disassembly contains one non-empty body for every selected entry in every
formal configuration class.
The combined package object audits cover 600 entry instances across eight
classes and report 51194 instructions.
They also cover 1975 helper instances, 192 isolated control instances, and 15
elevator callback instances.
No selected entry is missing or empty.
Strict 2048-byte object rebuilds and saved-object comparisons report no
mismatch.
Native and Production Clippy restore objects byte-identically.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
All 42 negative variants are rejected as intended.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, and ``git diff --check`` pass.
Focused Sphinx reports only existing unrelated documentation warnings.
Preserved failed or interrupted attempts remain in their numbered logs and
are excluded from final evidence.

Remaining integration risks
---------------------------

The six retained-boundary inventories record these risks:

* A request defect can admit the wrong cache entry, return a tag after a late
  initialization failure, or dispatch completion to the wrong CPU.
* A scheduler defect can publish a partial tag map or scheduler context, omit
  batch rollback, or release scheduler resources in the wrong order.
* An elevator defect can publish a partial switch, retire the wrong old or new
  owner, leak module references, or violate kobject and sysfs lock order.
* A timeout defect can lose the earliest deadline, call a timeout handler
  twice, replace the timer too late, or abort after tag release begins.
* A throttle defect can corrupt service-tree order, apply the wrong carryover
  sign, overcharge a limit, or cancel a bio too early.
* A gendisk defect can publish an extended minor before rollback, leak a
  queue or bdi reference, report under the open mutex, start drain twice, or
  release a queue kobject early.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, or move state-machine policy into C.
Object, failure, concurrency, diagnostics, adjacent, ABI, disassembly, and
startup evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage K evidence reports an unexplained defect.

Gate decision
-------------

Stage K passes.
All six packages are complete.
The 48 integrated focused starts passed 496 eligible cases, skipped 24 expected
SMP1 concurrency cases, and failed no case.
The package adjacent evidence passed 182 of 182 case instances.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

No Stage K package or gate dependency remains pending.
Wave 7 progress is now 66 completed mandatory packages and eleven completed
stage gates.
Stage L may start with ``component-framework-state``.
