.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage E gate
===================

Scope
-----

Stage E closes direct native Rust state in autogroup lifetime, task priority
and load changes, CPU-affinity publication, proxy execution, wait
statistics, and the RT and RR scheduler sysctl callbacks.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust, retains a complete C
fallback, and preserves an independently buildable C-only implementation.
No selected public C entry is a tail-call adapter to a private Rust body.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - E1
     - ``sched-autogroup-state``
     - ``7c72e39a9e69639bae13e8f88fe5c090d04d38c5``
   * - E2
     - ``sched-priority-change-state``
     - ``e3a238356bdff5bfbb4762d32e45cefe19efb413``
   * - E3
     - ``sched-affinity-change-state``
     - ``5c6a7a64af571240b85c03a46e1b2e7c45c0f93b``
   * - E4
     - ``sched-proxy-exec-state``
     - ``90943e312139a1b441b9a6725b41308da9e2606d``
   * - E5
     - ``sched-wait-statistics-state``
     - ``159a4ff6275e3139685c504f15e59e2199a7aee4``
   * - E6
     - ``sched-rt-sysctl-state``
     - ``712d20d5ae48d161a70163d790910119434384e2``

The roadmap retains the rejected fixed candidates ``sched-priority-state``,
``sched-affinity-state``, ``sched-migration-state``,
``sched-statistics-state``, and ``sched-sysctl-state``. E2, E3, E4, E5, and
E6 are the audited replacements that close those positions.

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, and Production Rust objects directly define all
27 selected production entries in ``rust/kernel.o``. PREEMPT_RT with lockdep
directly defines the 26 entries from E1, E2, E3, E5, and E6. E4 is disabled
there by the frozen ``SCHED_PROXY_EXEC`` dependency on ``!PREEMPT_RT`` and
retains its complete non-proxy scheduler path.

The six packages retain exactly 214 named C helpers and add 36 Native Rust
controls outside that helper boundary.

* E1 defines 13 autogroup initialization, free, selection, creation,
  attachment, detachment, movement, fork and exit reference transfer, boot
  policy, nice update, display, and path entries and retains 54 helpers with
  the prefix ``rust_helper_sched_autogroup_``. It owns reference selection
  and transfer, publication and rollback, signal and scheduler locking order,
  RCU destruction, and terminal release. C owns shared layouts, reference
  and rwsem primitives, signal and scheduler locks, frozen task-group
  operations, security and proc interfaces, formatting, export metadata, and
  both complete fallback implementations.
* E2 defines four temporary priority-change, static-priority, load-weight,
  and class-change begin/end entries and retains 39 helpers with the prefix
  ``rust_helper_sched_priority_``. It owns DL and RT priority preservation,
  idle and ordinary weight selection, matched class-change lifetime,
  preemption and reschedule order, rollback, and terminal publication. C
  owns scheduler and task layouts, runqueue locking, weight tables and
  scaling, scheduling-class callback ABI, frozen queue operations, export
  metadata, and both complete fallback implementations.
* E3 defines four affinity producer entries and retains 35 helpers
  with the prefix ``rust_helper_sched_affinity_``. It owns mask
  intersection, no-op and migrate-disable selection, pending installation,
  destination selection, stop reservation, completion, rollback, and final
  lock release. C owns task and scheduler layouts, mask primitives, lock
  transfer, frozen scheduler-class and migration consumers, stopper
  operations, diagnostics, export metadata, and complete fallback paths.
* E4 defines the sole production entry ``find_proxy_task()`` and retains 36
  helpers with the prefix ``rust_helper_sched_proxy_``. It owns admission,
  mutex blocked-on traversal, owner selection, idle publication, donor
  deactivation, migration order, recovery, and final scheduling result. C
  owns task, mutex, runqueue, private runqueue-flags, and scheduler-class
  layouts; locks; owner and donor primitives; diagnostics; export metadata;
  and complete fallback paths.
* E5 defines three wait-start, wait-end, and sleeper-enqueue update entries
  and retains 32 helpers with the prefix
  ``rust_helper_sched_wait_stats_``. It owns clock sampling, timestamp
  rebasing and clearing, unsigned and signed deltas, strict maximums, count
  and sum publication, task predicates, tracepoint and latency ordering,
  rollback, and final statistics state. C owns runqueue, task, and statistics
  layouts; the cached clock; migration and I/O observations; tracepoint
  callbacks; latency accounting; complete fallback paths; and export
  metadata.
* E6 defines ``sched_rt_handler()`` and ``sched_rr_handler()`` and retains 18
  helpers with the prefix ``rust_helper_sched_rt_sysctl_``. It owns callback
  admission, proc-result interpretation, RT and RR lock order, RT and
  deadline validation order, both-field rollback, deadline distribution, RR
  conversion and default reset, publication order, inverse unlock, and
  domain rebuild order. C owns the sysctl table and callback ABI, persisted
  fields and locks, proc conversion, RT constraints, frozen deadline
  consumers, domain rebuild, conversion primitives, complete fallback paths,
  and export metadata.

C retains every complete fallback body and an independently buildable C-only
path for all 27 selected entries. The unchanged callers and callback tables
resolve the Rust definitions directly in direct roles. Every helper remains
a narrow layout, lock, allocator, scheduler, callback, diagnosis, or
primitive boundary and transfers to no selected definition. The 36 Native
controls reset observations, arm or inspect failures, and read entry stages;
they and the package-specific C KUnit seams are absent from Production and
all retain the unexported class.

Export boundary
---------------

Three selected entries retain their ordinary export class:

* E1 ``sched_autogroup_create_attach()`` and ``sched_autogroup_detach()``; and
* E2 ``set_user_nice()``.

One selected entry retains its GPL-only class: E3
``set_cpus_allowed_ptr()``. The other 23 selected entries are unexported. All
214 helpers, 36 Rust controls, test-only C controls, and E6 table bridge
symbols remain unexported. C owns every retained export site so Rust
automatic export generation cannot change an ordinary or GPL-only class.

Integrated runtime gate
-----------------------

The final Stage E integration built Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at ``LLVM=1 W=1``. It enabled all applicable
production and focused KUnit configurations, kept
``CONFIG_KUNIT_ALL_TESTS`` disabled, and preserved scheduler, cgroup,
RT-group, autogroup, scheduler-statistics, sysctl, and scheduler-domain
prerequisites. Native, KASAN Native, and KCSAN enabled all six packages and
suites. PREEMPT_RT enabled E1, E2, E3, E5, and E6 while correctly recording:

.. code-block:: text

   CONFIG_SCHED_PROXY_EXEC=n
   CONFIG_RUST_SCHED_PROXY_EXEC_STATE=n
   CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST=n

Each configuration retained ``CONFIG_KCSAN=n`` except KCSAN and
``CONFIG_KASAN=n`` except KASAN Native. PREEMPT_RT recorded ``LOCKDEP=y``,
``PROVE_LOCKING=y``, and ``DEBUG_SPINLOCK=y``. KCSAN booted with ``nohz=off``.
The configurations also kept ``CONFIG_RT_GROUP_SCHED=y`` and
``CONFIG_SCHED_AUTOGROUP=y`` so the integrated scheduling hierarchy exercised
the callback validation combination that the independent packages did not.

Each compatible exact package suite ran at SMP1 and SMP4 in every
configuration class.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - Classes
     - Starts
     - Selected
     - Pass
     - Expected skip
   * - ``sched-autogroup-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - ``sched-priority-change-state``
     - 7
     - Four classes
     - 8
     - 56
     - 52
     - 4
   * - ``sched-affinity-change-state``
     - 6
     - Four classes
     - 8
     - 48
     - 40
     - 8
   * - ``sched-proxy-exec-state``
     - 6
     - Native, KASAN Native, KCSAN
     - 6
     - 36
     - 33
     - 3
   * - ``sched-wait-statistics-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - ``sched-rt-sysctl-state``
     - 6
     - Four classes
     - 8
     - 48
     - 44
     - 4
   * - Total
     - 37
     - Four classes
     - 46
     - 284
     - 257
     - 27

.. list-table::
   :header-rows: 1

   * - Configuration
     - Starts
     - Selected
     - Pass
     - Expected skip
   * - Native
     - 12
     - 74
     - 67
     - 7
   * - KASAN Native
     - 12
     - 74
     - 67
     - 7
   * - KCSAN
     - 12
     - 74
     - 67
     - 7
   * - PREEMPT_RT with lockdep
     - 10
     - 62
     - 56
     - 6
   * - Total
     - 46
     - 284
     - 257
     - 27

The 46 integrated starts selected 284 cases. All 257 eligible cases passed.
The 27 SMP1 concurrency or migration-dependent cases skipped as expected. No
case failed, no start was retried, and every accepted log is free of an
attributable warning, bug, oops, KASAN report, KCSAN report, lock dependency
complaint, RCU stall, or call trace.

RT-group fixture correction
---------------------------

The first integrated RT matrix accepted 44 of 46 starts. Native, KASAN Native,
KCSAN, and the RT-adjacent autogroup, priority, affinity, and wait-statistics
suites all passed. E6 failed exactly one public case at SMP1 and SMP4 because
the first fixture write of 500000 to ``sched_rt_runtime_us`` returned
``-EINVAL``.

That combined configuration had both ``CONFIG_RT_GROUP_SCHED=y`` and
``CONFIG_SCHED_AUTOGROUP=y``. The default root task-group RT budget represented
100% of its period, so the RT-group validator correctly rejected a global
limit of 50% before the rollback test could begin. A control with the complete
E6 C callback and a second control with the C autogroup implementation
reproduced the same result at both CPU counts. The independent E6 RT-adjacent
configuration used ``CONFIG_SCHED_AUTOGROUP=n`` and passed all direct starts.
The evidence therefore excludes both the E6 Rust callback and E1 Rust
autogroup state as regression sources.

The Stage E gate commit fixes only the focused E6 fixture. Snapshot and
restore now retain the root task-group enablement state and runtime. Only when
RT group scheduling is active, the validation-rollback case lowers the root
runtime to 500000 microseconds before the first global write. Cleanup first
restores the global fields and then restores the original root budget through
the frozen scheduler-group setter. This preserves the exact
period-below-runtime rejection, both-field rollback, and valid retry while
making their prerequisite valid with or without autogroup. No production
entry, helper, fallback body, export class, or external-module ABI changes.

The corrected four builds and all 46 starts then passed with the counts above.
The earlier failed matrix and its two logs remain preserved as causal
evidence.

Diagnostics and failure recovery
--------------------------------

Each package passed its focused suite in the applicable direct KUnit classes
at SMP1 and SMP4, plus the recorded inverse Fallback, C-only, KASAN, and
configuration-specific roles.

Every package exercised failure injection and verified a one-shot failure
followed by rollback and a clean retry:

* E1 injects allocation, group creation, attachment publication, thread
  movement, and nice/share publication. It restores references, signal and
  task pointers, shares, and nice state, avoids false destruction or movement,
  and completes on a later retry.
* E2 injects ordinary and static-priority publication, load-weight
  publication, and effective-priority publication for ordinary, FIFO, and
  DEADLINE temporary policies. It restores priority, weight, effective
  priority, and matched class-change state before a clean retry.
* E3 injects publication and pending-installation failures after a migrated
  or sleeping target has been admitted. It restores the affinity mask, mask
  pointer, allowed count, current CPU, and pending state and retains stop-task
  completion on retry.
* E4 injects admission, blocked-donor publication, and terminal-transition
  failures. It leaves visible state unchanged or restores the blocked edge and
  donor ownership exactly, consumes one failure, and completes a clean retry.
* E5 injects admission, branch selection, and commit before terminal mutation.
  It restores timestamps, maxima, counts, and sums, avoids premature trace or
  latency effects, and retries to publish exactly once.
* E6 injects admission, RT parse completion, RT and deadline validation
  completion, RR branch selection, and RR pre-commit conversion. It restores
  both RT fields under both locks or the user-facing RR field, releases locks
  in the original order, and retries normally. Failures remain scoped to the
  exact test-owned table entry.

Focused and adjacent coverage
-----------------------------

The normal package matrices contain 96 focused starts and 504 selected case
instances: 459 passes and 45 expected SMP1 skips, with no failure.

* E1 accepted 18 focused starts, 78 selected cases, 72 passes, and six expected
  skips; 13 exact-selector starts passed all 18 suite and case results; 60
  adjacent starts passed all 286 effective cases; and ten startup frames were
  accepted.
* E2 accepted 18 focused starts, 114 selected cases, 108 passes, and six
  expected skips; 26 exact-selector starts selected 44 results without
  failure; 60 adjacent starts passed all applicable roles; and ten startup
  frames were accepted.
* E3 accepted 18 focused starts, 96 selected cases, 84 passes, and 12 expected
  skips; 22 exact-selector starts selected 36 case instances; 60 adjacent
  starts passed; and ten startup frames were accepted.
* E4 accepted 14 focused starts, 72 selected cases, 65 passes, and seven
  expected skips; 43 exact-selector starts selected 72 cases; 48 adjacent
  starts passed; and ten startup frames were accepted. The RT configuration
  correctly disabled its production and test option.
* E5 accepted 14 focused starts, 72 selected cases, 65 passes, and seven
  expected skips; 43 exact-selector starts selected 72 cases; 50 adjacent
  starts passed; and ten startup frames were accepted.
* E6 accepted 14 focused starts, 72 selected cases, 65 passes, and seven
  expected skips; 43 exact-selector starts selected 72 cases; 34 adjacent
  starts passed; and ten startup frames were accepted. The combined RT-group
  and autogroup fixture correction is covered by all four final integration
  classes.

The adjacent selectors cover signal copy and exit, cgroups, task groups,
uClamp, CFS and RT bandwidth, scheduler wake and stop, scheduler extension,
poll/select, NUMA hotplug, proxy wake, mutex contention, RT placement,
deadline validation and admission, and scheduler statistics. All 60
startup-only frames reached only the expected missing-root-filesystem panic
with KUnit disabled.

Static and ABI gate
-------------------

Every package passed the required Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, Production, inverse-test, fallback
test, C-only test, adjacent, RT-adjacent, and configuration-isolated
``LLVM=1 W=1`` roles. The package-specific final logs contain zero compiler
diagnostics. The four fresh Stage E integration trees recorded 12 existing
kernel-documentation diagnostics per initial full build and no package-scoped
diagnostic. After the fixture correction, all four source trees rebuilt at
``LLVM=1 W=1`` and their final unchanged builds retained zero diagnostics and
valid images.

Strict-frame checks in every package restored the archived configuration and
Core, Rust, and focused-test objects byte-for-byte. Object ownership covered
all direct, inverse, sanitizer, RT, Production, adjacent, and disabled roles;
verified direct Rust global definitions; excluded selected C definitions and
tail-call adapters from direct roles; and retained complete C bodies in
inverse roles. Helper audits verified exact counts, prefixes, helper-only
ownership, no entry transfer, and unexported visibility. Linked disassembly
verified direct placement, helper reachability, stage and branch flow,
publication order, lock balance, rollback, retry, and final release.

The selected exports retain three ordinary, one GPL-only, and 23 unexported
classes across Native, Fallback, C-only, and Production. The six
external-module ABI matrices passed 312 probes in total: 48 for E1, E2, and
E3 and 56 for E4, E5, and E6. They covered GPL and proprietary resolution,
GPL-only rejection, every unexported entry, helper, and control, shared
layouts, frozen callback ABIs, inline configuration-specific paths, and
unchanged ordinary APIs.

Every package passed seven negative gates, for 42 in total: wrong export
class, wrong helper count, wrong helper prefix, missing complete C fallback,
missing Native Rust direct definition, Rust definition leakage into
Fallback, and malformed records. Native and Production Clippy with
byte-identical object restoration, Native and Production Rustdoc, scoped
Rustfmt, focused Sphinx with fatal warnings and recorded pre-existing
suppressions, changed-hunk clang-format, strict checkpatch, ``git diff
--check``, and commit-email verification passed.

Gate decision
-------------

Stage E passes. All six packages are complete and their commits are ancestors
of ``master`` and ``rs``. The corrected integration produced 46 accepted
starts and 284 selected case instances, with 257 passes, 27 expected SMP1
skips, no failure, and no retry. The three ordinary and one GPL-only exports,
23 unexported entries, 214 retained C helpers, 36 Native controls, complete
fallback and C-only paths, external-module ABI, failure recovery, concurrency,
adjacent, startup, static, fixture, and negative-gate requirements are
satisfied.

Wave 8 now has 30 completed mandatory packages and five completed stage gates.
Stage F is next and may begin with ``anon-vma-state`` only after its required
production direct-entry and retained-boundary audit.
