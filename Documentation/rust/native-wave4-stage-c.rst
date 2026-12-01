.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage C checkpoint
=========================

Scope
-----

Stage C moves asynchronous concurrency state transitions into Rust. It covers
futex wait, wake, and requeue, futex PI ownership, RT-mutex PI handoff,
unbound worker-pool and work-item lifecycles, and Tree RCU callback
processing.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
defines its production entries in Rust. Each package keeps complete C
fallback and C-only implementations.

The roadmap has 42 mandatory packages, with seven packages in each stage. The
Stage C package list is complete.

Package record
--------------

================  ==============================  ==========================================
Order             Package                         Commit
================  ==============================  ==========================================
C15               ``futex-wait-wake``             ``99d00957f552``
C16               ``futex-requeue``               ``e6d53a5ab31b``
C17               ``futex-pi-owner``              ``b5ce8b3f8b3e``
C18               ``rtmutex-pi-transition``       ``69c7344c25a2``
C19               ``workqueue-pool-lifecycle``    ``c99dfa227836``
C20               ``workqueue-work-lifecycle``    ``12dd15d5ec76``
C21               ``rcu-callback-lifecycle``      ``84a1523ae611``
================  ==============================  ==========================================

Rust now owns these production decisions:

* Futex key validation, waiter matching, wake limits, wait setup retries,
  timer and signal termination, and wake queue publication.
* Futex requeue validation, compare retry, plain and PI proxy transitions,
  move and wake limits, rollback, and wake queue flush order.
* Futex PI owner lookup, lifecycle state, existing-state takeover, user value
  update, PI-state publication, and owner wake selection.
* RT-mutex waiter ordering, lateral steal policy, task blocked-state cleanup,
  PI waiter propagation, and owner publication.
* Unbound worker-pool lookup, creation, publication, rollback, reference
  release, worker drain, RCU release, and timer synchronization order.
* Work-item admission, target selection, duplicate rejection, PENDING and
  active accounting, pool kick, wake publication, execution, and completion.
* RCU callback validation, lazy selection, NOCB/core handoff, batch extraction,
  callback invocation, throttle decisions, requeue, and release accounting.

C retains the shared futex, task, rtmutex, workqueue, and RCU layouts, native
locks and RCU primitives, wake callbacks, user access, PI-state allocation,
worker internals, callback ABI, tracepoints, scheduler and IRQ helpers, and
complete fallback definitions.

Integrated runtime gate
-----------------------

The six final configurations ran every Stage C suite group at SMP1 and SMP4.
The Native, KASAN, lockdep, and PREEMPT_RT configurations ran the full
failure-injection cases. The complete C fallback and C-only configurations
ran the cases available when the Rust decision helpers compile out.

==============================  ========  ========  ========
Suite                           Native    Fallback  C-only
==============================  ========  ========  ========
``futex_wait_wake``             8         5         5
``futex_requeue``               13        11        11
``futex_pi_owner``              10        8         8
``rtmutex_pi_transition``       8         5         5
``workqueue_pool_lifecycle``    8         5         5
``workqueue_work_lifecycle``    6         4         4
``rcu_callback_lifecycle``      5         4         4
==============================  ========  ========  ========

The Native, KASAN, lockdep, and PREEMPT_RT configurations passed 58 cases per
boot. The C fallback and C-only configurations passed 42 cases per boot. All
48 boots passed 632 cases with no failures or skips.

.. list-table:: Stage C final matrix
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries, PREEMPT_DYNAMIC
     - 58 of 58
     - 58 of 58
   * - C fallback
     - ``CONFIG_RUST=y``, all entries in C
     - 42 of 42
     - 42 of 42
   * - C-only
     - ``CONFIG_RUST=n``
     - 42 of 42
     - 42 of 42
   * - KASAN
     - Rust entries, generic KASAN
     - 58 of 58
     - 58 of 58
   * - Lockdep
     - Rust entries, ``PROVE_LOCKING``
     - 58 of 58
     - 58 of 58
   * - PREEMPT_RT
     - Rust entries, RT, ``PROVE_LOCKING``
     - 58 of 58
     - 58 of 58

Every boot used ``7.3.4-00331-g84a1523ae611`` and reached the expected
missing-root-filesystem panic. The KASAN runs produced no KASAN report. The
lockdep and PREEMPT_RT runs produced no lock dependency warning or unexpected
diagnostic.

One PREEMPT_RT SMP1 workqueue first attempt stopped during serial output after
all 14 cases passed. An isolated rerun of the same image and commit completed
the log and reached the expected panic. The rerun is the accepted gate
artifact.

Production gate
---------------

The production non-RT and PREEMPT_RT images disabled all seven focused KUnit
tests while retaining ``CONFIG_KUNIT=y``. SMP4 and SMP1 startup used
``kunit.enable=0`` and reached the expected missing-root-filesystem panic.

The Stage C Rust, futex, locking, workqueue, RCU, and scheduler targets built
with ``W=1`` in both production configurations and produced no warning. Full
image ``W=1`` validation is not used because unrelated, pre-existing KUnit
sources fail that mode. The complete production images built without those
unrelated diagnostics.

Symbol and ABI audit
--------------------

The native ``rust/kernel.o`` and linked image each contain one definition of
these production entries:

* ``call_rcu()``, ``call_rcu_hurry()``, and ``rcu_do_batch()``
* ``futex_wake()``, ``__futex_wait()``, ``futex_wait()``,
  ``futex_requeue()``, and ``futex_lock_pi_atomic()``
* ``rust_rtmutex_try_to_take_transition()``
* ``rust_workqueue_get_unbound_pool()`` and
  ``rust_workqueue_put_unbound_pool()``
* ``__queue_work()`` and ``process_one_work()``

Native C objects contain undefined references and helper definitions but no
duplicate production definitions. The complete C fallback and C-only objects
retain the C implementations. No ``rust/kernel.o`` production definition is
present when the seven Rust entry switches are off.

The automatic Rust export metadata contains no Stage C production, helper, or
test entry. ``Module.symvers`` retains the original GPL export of
``call_rcu()`` and ``call_rcu_hurry()``. The other production entries and all
Stage C helpers remain unexported. The production image contains no Stage C
test symbol.

Disassembly shows direct call relocations from C callers to the Rust
definitions. The workqueue calls cover queueing, RCU-work, BH-worker, and
regular-worker paths. The RCU calls cover callback submission and batch
processing. No C wrapper or C tail-call adapter is present.

Cross-package invariants
------------------------

The integrated matrix checks these Stage C contracts:

* Futex wait, requeue, and PI ownership preserve task state through wake,
  timeout, signal, rollback, and requeue retries.
* RT-mutex priority propagation reaches every task in a blocked chain before
  owner handoff completes.
* A work item remains owned by one pool-workqueue while active. Rust releases
  the pool lock before waking a selected worker and keeps the RCU section
  valid through publication.
* An unbound pool becomes visible only after initialization and worker
  creation. Last-reference release removes visibility before manager
  acquisition, worker drain, timer synchronization, and RCU release.
* RCU callback handoff to ``queue_rcu_work()`` completes before the work item
  runs. Repeated flush returns false after completion.
* Callback batch completion preserves callback order, requeues throttled
  callbacks, and releases the extracted count after grace-period completion.
* Complete C fallback and C-only builds retain the historical behavior.

Fixes found before the gate
---------------------------

The package tests corrected the embedded task wake queue address and kept a
self-referential wake queue pinned after C initialization. The unbound pool
release path now keeps the cull list pinned through worker reaping. RCU batch
count accounting uses ``c_long``. The RT workqueue test now flushes completed
RCU work before asserting that a repeated flush returns false.

The final integration follow-up ``1829e89fbe8c`` applies clang-format to the
changed C declarations and tests. This is a formatting-only change; the
targeted production and KUnit ``W=1`` builds pass again after it.

Static gate
-----------

Targeted Rustfmt, changed-hunk clang-format, strict checkpatch for the code
changes, production and KUnit Clippy, Rustdoc, and ``git diff --check`` pass.
The only accepted checkpatch suppression class for this gate is
``OPEN_ENDED_LINE`` for kernel call macros that intentionally continue after
an open parenthesis. Focused Sphinx validation reports no new Stage C error.

Gate decision
-------------

Stage C passes. All seven packages are complete and no Stage C package remains
pending. Rust directly defines the production asynchronous concurrency
entries, while complete C fallback and C-only implementations remain
available.

Stage D may start with ``rmap-map-unmap``. Stage D must preserve the task
state, priority propagation, work ownership, wake ordering, callback ABI, and
grace-period contracts recorded here.
