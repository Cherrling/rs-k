.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage F gate
===================

Scope
-----

Stage F closes scheduler PELT accounting, idle entry and selection, deadline
bandwidth, NUMA balancing, pressure stall information, and scheduler stop
state.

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
   * - F1
     - ``sched-pelt-state``
     - ``e3352509ceb2``
   * - F2
     - ``sched-idle-state``
     - ``f67ac71466d4``
   * - F3
     - ``sched-dl-bandwidth-state``
     - ``b62beb611e65``
   * - F4
     - ``sched-numa-balance-state``
     - ``6d37f2fca22b``
   * - F5
     - ``sched-psi-state``
     - ``e66fbf1497b0``
   * - F6
     - ``sched-stop-state``
     - ``30e8f509f8aa``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``:

* F1 defines nine PELT entries and adds 32
  ``rust_helper_sched_pelt_*`` helpers. Ten Rust observers and one C KUnit
  control remain outside the helper count. The hardware-pressure entry and
  helper stay conditional and outside the nine-entry record.
* F2 defines 22 idle-state entries and adds 68
  ``rust_helper_sched_idle_*`` helpers. It preserves the GPL class of
  ``play_idle_precise()`` and adds eleven Rust observers.
* F3 defines 29 deadline-bandwidth entries and adds 95
  ``rust_helper_sched_dl_bw_*`` helpers. It adds 13 Rust observers.
* F4 defines 13 NUMA-balancing entries in every native class. It also defines
  two adjacent load-balance policy entries where NUMA balancing exists. It
  adds 155 ``rust_helper_sched_numa_*`` helpers in the full classes and 19
  Rust observers. PREEMPT_RT retains the 13 direct no-NUMA definitions with
  zero package helpers and nine NUMA-independent observers.
* F5 defines 15 PSI entries and adds 174
  ``rust_helper_sched_psi_*`` helpers. It preserves GPL exports for
  ``psi_memstall_enter()`` and ``psi_memstall_leave()`` and adds 14 Rust
  observers.
* F6 defines 15 stop-state entries and adds 16
  ``rust_helper_sched_stop_*`` helpers. It adds 14 Rust observers. Its C
  object evidence covers ``kernel/sched/core.o`` and
  ``kernel/sched/build_utility.o``.

The six packages directly define 103 selected entries.
They add 540 named helpers when NUMA balancing is enabled.
PREEMPT_RT omits the 155 F4 helpers and retains 385.
Rust owns admission, progression, arithmetic, ordering, rollback,
publication, wakeup, pickup, release, retry, recovery, and completion.
C retains shared scheduler, task, runqueue, address-space, NUMA-group, PSI,
work, timer, wait, and class layouts, locks, clocks, allocation, timers,
workqueues, migration, tree operations, diagnostics, and complete fallback
bodies.

The original export classes remain unchanged. The 103 entries contain three
GPL-only exports and 100 internal symbols. The two adjacent F4 policy entries
are also internal. No selected entry has a module namespace.

* F1 keeps all nine entries internal.
* F2 keeps ``play_idle_precise()`` GPL-only and 21 entries internal.
* F3 keeps all 29 entries internal.
* F4 keeps all 13 entries and both adjacent policies internal.
* F5 keeps ``psi_memstall_enter()`` and ``psi_memstall_leave()`` GPL-only and
  13 entries internal.
* F6 keeps all 15 entries internal.

Integrated runtime gate
-----------------------

The final Stage F matrix used Native image ``#4``, KASAN Native image ``#7``,
KCSAN image ``#8``, and PREEMPT_RT image ``#7``.
Each exact KUnit selector ran at SMP1 and SMP4 with
``CONFIG_KUNIT_ALL_TESTS`` disabled.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1 native classes
     - SMP4 native classes
     - SMP1 PREEMPT_RT
     - SMP4 PREEMPT_RT
   * - ``sched_pelt_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - ``sched_idle_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - ``sched_dl_bandwidth_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - ``sched_numa_balance_state``
     - 11 pass
     - 11 pass
     - 3 pass
     - 3 pass
   * - ``sched_psi_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - ``sched_stop_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - Total
     - 68 pass
     - 68 pass
     - 60 pass
     - 60 pass

The native-class columns cover Native, KASAN Native, and KCSAN.
PREEMPT_RT runs the three common NUMA cases because it disables NUMA
balancing.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 68 pass
     - 68 pass
   * - KASAN Native
     - 68 pass
     - 68 pass
   * - KCSAN
     - 68 pass
     - 68 pass
   * - PREEMPT_RT with lockdep
     - 60 pass
     - 60 pass
   * - Total
     - 264 pass
     - 264 pass

The 48 focused starts selected 528 cases.
All 528 passed with no failure, skip, or diagnostic report.
KCSAN ran with ``nohz=off``.
The NUMA suite used ``numa_balancing=enable`` in its applicable classes.

Stage F integration exposed an existing lockless read in ``to_kthread()``.
KCSAN reported the immutable ``PF_KTHREAD`` check while task exit changed
other bits in the same flags word.
The upstream ``READ_ONCE(k->flags)`` annotation was applied as commit
``fb6420bbe3a3`` on independent branch
``rs-core/wave7-stage-f-kcsan-fix``.
The KCSAN image was rebuilt as image ``#8`` with ``LLVM=1 W=1``.
All six suites then passed at SMP1 and SMP4 with no KCSAN report.

A separate serial8250 console and probe report occurred once before KUnit
started in one stop-state SMP4 run.
The failed log is preserved.
The rerun passed all 12 cases with no diagnostic.
No final integrated log contains an unexpected ``BUG``, warning, Oops,
KASAN report, KCSAN report, RCU stall, or lock dependency complaint.

Adjacent and startup coverage
-----------------------------

Each package ran an expanding Native SMP4 adjacent matrix:

.. list-table::
   :header-rows: 1

   * - Package
     - Suites
     - Cases
   * - F1
     - 19
     - 205 pass
   * - F2
     - 20
     - 216 pass
   * - F3
     - 20
     - 216 pass
   * - F4
     - 22
     - 238 pass
   * - F5
     - 23
     - 250 pass
   * - F6
     - 24
     - 262 pass
   * - Cumulative
     - 128
     - 1387 pass

All 128 starts passed without failure, skip, or diagnostic report.
The matrices contain overlapping scheduler suites, so the cumulative totals
do not count unique cases.
The final gate reran the F6 matrix on temporary Native image ``#3``.
The same 24 suites and 262 cases passed without a diagnostic.

All 48 final Stage F package build classes passed ``LLVM=1 W=1``.
The final object evidence uses the package C objects recorded by each package.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 103 selected entries.
Their C objects define none of the entries and retain the recorded package
helpers.
Fallback, non-direct KASAN, and C-only retain all 103 complete C
implementations and zero package helpers.
C-only has no Rust object.

The six KUnit objects are present only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
The six package Rust observer prefixes contain 81 focused controls and remain
outside the 540-helper production boundary.
Production, Fallback, non-direct KASAN, and C-only expose no package KUnit
controls.

Final KUnit-disabled startup coverage contains 88 starts.
F1 contributes eight starts from Fallback, C-only, KASAN, and Production.
F2 through F6 contribute 16 each across all eight classes.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line uses ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected diagnostic.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and restored paths:

* F1 injects entry and progress failures through its selected paths,
  preserves class propagation and entity state, and recovers blocked-entity
  accounting.
* F2 injects failures through all 22 entries, preserves idle and timer state,
  and recovers direct polling and injection callbacks.
* F3 injects failures through all 29 entries, preserves reservation, period,
  timer, task, and deadline-tree state, and recovers throttling and
  replenishment paths.
* F4 injects failures through all 13 entries, preserves placement, migration,
  promotion, scan, task, and virtual-area state, and recovers scan adaptation
  and task release.
* F5 injects admission and progress failures through all 15 entries,
  preserves task accounting, cgroup, view, and trigger state, and recovers
  trigger lifetime and average work.
* F6 injects admission and progress failures through all 15 entries,
  preserves stop installation, runqueue accounting, execution start, and
  callback decisions, and rejects illegal fatal paths before dereference.

All six packages run four-worker concurrency cases.
The final focused, adjacent, fallback, C-only, KASAN Native, KCSAN, and
PREEMPT_RT logs contain no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

All 48 package class build logs pass ``LLVM=1 W=1`` with no source warning or
error.
The rebuilt KCSAN integration image also passes ``LLVM=1 W=1`` with no
warning or error.
All six packages pass strict 2048-byte package object builds for KASAN and
KASAN Native.
Full KASAN and KASAN Native image links use documented frame-limit
compatibility overrides only for existing unrelated tree code.

The object audit covers 103 selected entries, two adjacent F4 policies, and
the recorded helpers across all eight classes.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
selected entries.
Their C objects retain no selected-entry definition.
Fallback, KASAN, and C-only C objects own all complete fallback bodies.
The F6 rebuild compares 27 C, Rust, and KUnit objects against the final image
links byte for byte.

All eight final ``vmlinux.symvers`` sets preserve three GPL-only exports, 100
internal selected entries, and two internal adjacent policies.
No ordinary selected export or module namespace appears.
No selected entry, helper, KUnit control, or Rust observer appears as a
module export.
External GPL and proprietary module probes enforce the same classes in
Native, Fallback, and Production for every package.
GPL probes resolve ``play_idle_precise()`` and both PSI memory-stall
entries.
Proprietary probes reject those exports.
All 100 internal entries and both adjacent policies remain unavailable to
modules.

Disassembly contains one non-empty body for every selected entry in every
configuration class:

* Native Rust: 7404 instructions.
* Production Rust: 5228 instructions.
* KASAN Native Rust: 11992 instructions.
* KCSAN Rust: 7404 instructions.
* PREEMPT_RT Rust: 6294 instructions.
* Fallback C: 7931 instructions.
* C-only C: 7861 instructions.
* KASAN C: 23173 instructions.

Seven negative gate variants reject every package's wrong export class,
wrong helper count, wrong helper prefix, a Fallback Rust definition, a
missing Fallback C object, a missing Native Rust object, and malformed JSON.
The valid package records pass their strict gates after the Stage F gate is
recorded.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, commit-email checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only the existing unresolved ``kernel-docs`` and
``getting_llvm`` references.
The KCSAN prerequisite fix has a separate 0-error, 0-warning strict
checkpatch result.

Gate decision
-------------

Stage F passes.
All six packages are complete.
The 48 integrated focused starts passed 528 of 528 cases.
The final adjacent matrix passed 262 of 262 cases across 24 starts.
All final object, helper, export, external-module, disassembly, and startup
audits report no mismatch.

No Stage F package or gate dependency remains pending.
Wave 7 progress is now 36 completed mandatory packages and six completed stage
gates.
Stage G may start with ``kthread-lifecycle-state``.
