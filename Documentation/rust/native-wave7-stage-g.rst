.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage G gate
===================

Scope
-----

Stage G closes kernel-thread lifecycle, PID namespaces, signal control,
control-group task migration and release, and CPU hotplug state.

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
   * - G1
     - ``kthread-lifecycle-state``
     - ``2ccc9ffc85b7``
   * - G2
     - ``pid-namespace-state``
     - ``c9c89e6c9ab9``
   * - G3
     - ``signal-control-state``
     - ``97d6e41d7ca0``
   * - G4
     - ``cgroup-task-migration-state``
     - ``e776574031fb``
   * - G5
     - ``cgroup-release-state``
     - ``6957a35fb68e``
   * - G6
     - ``cpu-hotplug-state``
     - ``ef2fe8f4af4c``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 93 production entries.
Their C objects retain 320 named ``rust_helper_*`` helpers.

* G1 defines 18 kernel-thread entries and adds 55
  ``rust_helper_kthread_*`` helpers.
  It adds 15 Rust KUnit controls.
* G2 defines 15 PID-namespace entries and adds 49
  ``rust_helper_pid_namespace_*`` helpers.
  It adds 13 Rust KUnit controls.
* G3 defines 18 signal-control entries and adds 31
  ``rust_helper_signal_control_*`` helpers.
  It adds nine Rust KUnit controls.
* G4 defines 12 control-group migration entries and adds 50
  ``rust_helper_cgroup_migration_*`` helpers.
  It adds nine Rust KUnit controls.
* G5 defines 12 control-group release entries and adds 75
  ``rust_helper_cgroup_release_state_*`` helpers.
  It adds nine Rust KUnit controls.
* G6 defines 18 CPU hotplug entries and adds 60
  ``rust_helper_cpu_hotplug_state_*`` helpers.
  It adds ten Rust KUnit controls.

The 65 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 320-helper production boundary.
The KUnit objects occur only in Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, KASAN fallback, and C-only expose no package KUnit
controls.

Rust owns admission, progression, ordering, rollback, publication, wakeup,
reference transfer, and completion.
C retains task, namespace, signal, control-group, CPU-map, callback, work,
RCU, lock, IRQ, architecture, stop-machine, diagnostics, and complete
fallback bodies.

The original export classes remain unchanged.
The 93 selected entries contain seven ordinary exports, six GPL-only exports,
and 80 unexported entries.
No selected entry has a module namespace.

* G1 keeps four ordinary exports
  (``kthread_create_on_cpu()``, ``kthread_stop()``,
  ``kthread_stop_put()``, and ``kthread_should_stop()``),
  five GPL-only exports (``kthread_park()``, ``kthread_unpark()``,
  ``kthread_parkme()``, ``kthread_should_park()``, and
  ``kthread_freezable_should_stop()``), and nine unexported entries.
* G2 keeps ``put_pid_ns()`` GPL-only and 14 entries unexported.
* G3 keeps three ordinary exports (``flush_signals()``,
  ``kernel_sigaction()``, and ``sigprocmask()``) and 15 entries unexported.
* G4 keeps all 12 entries unexported.
* G5 keeps all 12 entries unexported.
* G6 keeps all 18 entries unexported.

Three existing GPL composition exports remain in C.
G4 and G5 retain ``cgroup_attach_task_all()``.
G6 retains ``add_cpu()`` and ``remove_cpu()``.
These functions own distinct composition state and call direct Rust entries.

Integrated runtime gate
-----------------------

The final Stage G matrix used Native image ``#31``, KASAN Native image ``#21``,
KCSAN image ``#22``, and PREEMPT_RT image ``#20``.
Each exact KUnit selector ran at SMP1 and SMP4 with
``CONFIG_KUNIT_ALL_TESTS`` disabled.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1 native classes
     - SMP4 native classes
     - SMP1 PREEMPT_RT
     - SMP4 PREEMPT_RT
   * - ``kthread_lifecycle_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - ``pid_namespace_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - ``signal_control_state``
     - 10 pass
     - 10 pass
     - 10 pass
     - 10 pass
   * - ``cgroup_task_migration_state``
     - 10 pass
     - 10 pass
     - 10 pass
     - 10 pass
   * - ``cgroup_release_state``
     - 10 pass
     - 10 pass
     - 10 pass
     - 10 pass
   * - ``cpu_hotplug_state``
     - 14 pass
     - 14 pass
     - 14 pass
     - 14 pass
   * - Total
     - 68 pass
     - 68 pass
     - 68 pass
     - 68 pass

The native-class columns cover Native, KASAN Native, and KCSAN.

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
     - 68 pass
     - 68 pass
   * - Total
     - 272 pass
     - 272 pass

The 48 focused starts selected 544 cases.
All 544 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Adjacent and startup coverage
-----------------------------

Each package ran an expanding Native SMP4 adjacent matrix:

.. list-table::
   :header-rows: 1

   * - Package
     - Suites
     - Cases
   * - G1
     - 39
     - 374 pass
   * - G2
     - 25
     - 137 pass
   * - G3
     - 39
     - 183 pass
   * - G4
     - 31
     - 139 pass
   * - G5
     - 33
     - 150 pass
   * - G6
     - 73
     - 497 pass
   * - Cumulative
     - 240
     - 1480 pass

All selected matrices passed without failure, skip, or runtime diagnostic.
G5 covers 155 case instances across its 150 unique cases.
G6 covers 497 case instances across its 497 unique cases.
The matrices contain overlapping suites, so the cumulative totals do not
count unique cases across Stage G.

All 48 final Stage G package build classes passed ``LLVM=1 W=1``.
The fixed 2048-byte KASAN and KASAN Native package-object rebuilds match the
objects used by the final image links byte for byte.
Full KASAN image links use documented frame-limit compatibility overrides
only for unrelated existing tree code.

Final KUnit-disabled startup coverage contains 96 starts.
Each package runs at SMP1 and SMP4 across all eight configuration classes.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line uses ``kunit.autorun``.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and restored paths:

* G1 injects admission and progress failures through all 18 entries.
  It preserves thread state and recovers rollback, park, wakeup, stop, and
  completion paths.
* G2 injects entry and progress failures through all 15 entries.
  It preserves namespace, IDR, cache, and reference state and recovers
  creation, deferred destruction, installation, and release paths.
* G3 injects entry and progress failures through all 18 entries.
  It preserves signal action, mask, pending, and task state and recovers
  action installation, blocking, ptrace control, and completion paths.
* G4 injects entry and progress failures through all 12 entries.
  It preserves taskset, source, destination, css_set, and cgroup state and
  recovers migration commit, cancellation, and finish paths.
* G5 injects entry and progress failures through all 12 entries.
  It preserves CSS, cgroup, reference, work, and RCU state and recovers
  death, release, destroy, and free paths.
* G6 injects entry and progress failures through all 18 entries.
  It preserves CPU-map, callback, completion, lock, and AP state and recovers
  target selection, callback rollback, cursor recovery, and installation
  rollback.

All six packages run four-worker concurrency, deterministic repeat, failure
injection, rollback, stage-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN Native, KCSAN, and
PREEMPT_RT logs contain no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

All 48 package class build logs pass ``LLVM=1 W=1`` with no source warning or
error.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
93 selected entries.
Their C objects define none of the selected entries and retain the recorded
helper counts.
Fallback, KASAN, and C-only C objects own every complete C implementation.
C-only builds no Rust migration object.

All eight final ``vmlinux.symvers`` sets preserve seven ordinary exports,
six GPL-only exports, and 80 unexported selected entries.
No selected entry, helper, KUnit control, or Rust observer appears as a module
export.
External GPL and proprietary module probes enforce the same classes in
Native, Fallback, and Production for every package.
Each package runs 18 probes, for 108 total.
GPL probes resolve the GPL-only entries, and proprietary probes reject them.
Both licenses cannot resolve the internal entries or production helpers.
G4 through G6 retain the three composition exports with their original GPL
class.

Disassembly contains one non-empty body for every selected entry in every
configuration class.
The native, fallback, C-only, diagnostic, and production audits report no
missing or empty entry.
The strict object audits cover the recorded package C, Rust, helper, and
KUnit objects and report no mismatch.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
All 42 negative variants are rejected as intended.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, commit-email checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only the existing unresolved ``kernel-docs`` and
``getting_llvm`` references.
Preserved package failures remain in their numbered logs and are excluded
from final evidence.

Open risks
----------

The six retained-boundary inventories record the remaining integration risks:

* A kernel-thread ordering defect can publish creation state before cleanup.
  The C scheduler, cgroup, wait, and callback boundaries must preserve the
  ordering and rollback contract.
* A PID-namespace defect can release cache or reference state too early.
  The C IDR, workqueue, RCU, ucount, and process-exit boundaries must preserve
  deferred destruction and reference ownership.
* A signal-control defect can expose action or mask state out of order.
  The C task, signal, ptrace, scheduler, and wait boundaries must preserve
  task and group-stop serialization.
* A task migration defect can keep an extra css_set reference or trace before
  commit. The C cgroup, task, freezer, reference, and callback boundaries
  must preserve atomic commit and complete finish.
* A cgroup release defect can publish dying or dead state before reference
  and RCU publication. The C cgroup, workqueue, RCU, and per-CPU reference
  boundaries must preserve teardown order.
* A CPU hotplug defect can select the wrong callback or continue after
  failure. The C stop-machine, IRQ, architecture, scheduler, RCU, and
  completion boundaries must preserve callback, cursor, and rollback state.

Object, failure, concurrency, diagnostic, adjacent, ABI, and disassembly
evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage G evidence reports an unexplained defect.

Gate decision
-------------

Stage G passes.
All six packages are complete.
The 48 integrated focused starts passed 544 of 544 cases.
The cumulative adjacent evidence passed 1480 of 1480 selected cases.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

No Stage G package or gate dependency remains pending.
Wave 7 progress is now 41 completed mandatory packages and seven completed
stage gates.
Stage H may start with ``superblock-sync-state``.
