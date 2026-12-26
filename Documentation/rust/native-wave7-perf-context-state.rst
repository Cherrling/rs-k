.. SPDX-License-Identifier: GPL-2.0

Wave 7 native performance-event context state
=============================================

Scope
-----

This optional package moves performance-event context ownership, PMU-context
lifetime, task pinning, clone relations, task initialization, inheritance,
task exit, and fork rollback from C into native Rust. Rust owns the context
and task relationship state machine while C retains shared layouts, allocator
and RCU primitives, event inheritance and exit callbacks, event installation
and migration, and the broader perf subsystem.

``CONFIG_RUST_PERF_CONTEXT_STATE`` depends on ``RUST`` and ``PERF_EVENTS`` and
is enabled by default. Disabling it restores the complete C implementations.
C-only builds disable Rust and retain the same complete C implementations.

Direct definitions
------------------

Rust directly defines these 23 production entries:

* ``__perf_event_init_context()`` initializes one context's lock, mutex,
  PMU-context list, group trees, event list, and initial reference.
* ``alloc_perf_context()`` allocates and initializes a task context and keeps
  its task reference until final context release.
* ``get_ctx()`` and ``put_ctx()`` own reference acquisition and release,
  recursive parent release, task-reference release, tombstone wakeup, and
  final RCU scheduling.
* ``perf_event_ctx_lock_nested()``, ``perf_event_ctx_lock()``, and
  ``perf_event_ctx_unlock()`` own event-context acquisition, mutex nesting,
  event revalidation, mismatch rollback, and unlock-before-put order.
* ``unclone_ctx()`` detaches a parent clone under the context spinlock and
  advances the generation.
* ``perf_lock_task_context()``, ``perf_pin_task_context()``, and
  ``perf_unpin_context()`` own IRQ-disabled RCU lookup, raw-spinlock
  revalidation, reference acquisition, and pin-count protection.
* ``__perf_init_event_pmu_context()`` and ``find_get_pmu_context()`` own PMU
  context initialization, per-CPU fast-path selection, sorted lookup and
  insertion, duplicate reuse, allocation rollback, and list publication.
* ``get_pmu_ctx()`` and ``put_pmu_ctx()`` own PMU-context reference transitions,
  atomic zero-reference retirement, list removal, and RCU scheduling.
* ``find_get_context()`` owns CPU-context lookup or task-context reuse,
  allocation, task mutex serialization, exit/race rejection, RCU publication,
  and pin acquisition.
* ``inherit_task_group()`` and ``perf_event_init_context()`` own inheritance
  eligibility, child-context creation, pinned and flexible group traversal,
  rotation suppression and restoration, parent-clone publication, reference
  transfer, and rollback cleanup.
* ``perf_event_init_task()`` owns task-field initialization order and invokes
  fork rollback when context initialization fails.
* ``perf_event_exit_task_context()`` owns pin, mutex, conditional schedule-out,
  task detachment, context tombstoning, clone detachment, exit callbacks,
  rollback wait, and final release order.
* ``perf_event_exit_task()`` owns owner-event detachment, release publication,
  task-context teardown, CPU-context exit notification, and task PMU-data
  detachment.
* ``perf_event_free_task()`` tears down a never-published child context after
  fork failure.
* ``perf_event_delayed_put()`` validates that delayed task release no longer
  retains a task context.

Rust also defines three internal RCU final-release callbacks:
``rust_perf_context_free_ctx_rcu()``,
``rust_perf_context_free_epc_rcu()``, and
``rust_perf_context_free_cpc_rcu()``.

All 26 definitions are internal kernel symbols and remain unexported. C
callers resolve the direct Rust definitions when the package is enabled. No C
public wrapper tail-calls Rust and no new export metadata is added.

``perf_event_create_kernel_counter()``, ``perf_event_release_kernel()``, and
``perf_pmu_migrate_context()`` remain complete C operations. They own event
installation, PMU transactions, CPU hotplug, and multi-context migration
outside this context state machine and retain their GPL-only exports. Wave 6
``rust/kernel/perf_event_state.rs``, its six exported entries, and its 75
helpers remain unchanged.

Ownership
---------

Rust owns every context reference transition. A new context starts with one
reference, each successful acquisition adds one, clone publication adds one,
and mismatch or rollback drops the acquisition. The final reference releases
the parent context and task reference before scheduling RCU final free.
Contexts associated with a live or exiting task use the task tombstone before
the task reference is released; a tombstone owner never consumes a task
reference during final context release.

Rust owns the event-context lock protocol: acquire a non-zero reference under
RCU, release RCU, take the mutex with the requested nesting, revalidate the
event's context pointer, and either return the locked context or unlock and
put before retrying. Task context lookup instead disables interrupts across
the entire RCU critical section, takes the raw spinlock, revalidates the task
pointer, rejects a tombstone or zero reference, and returns with the spinlock
and reference held. Pin and unpin preserve this balance.

Rust owns PMU-context identity and retirement. The find path uses the embedded
per-CPU context when the event context has no task owner; otherwise it uses a
PMU-type-sorted list, reuses an existing same-PMU context, or publishes a new
context. The decrement-and-lock primitive makes the final reference release
atomic with respect to list removal and new acquisition. Embedded per-CPU
contexts free their enclosing allocation only after the final embedded
reference disappears.

Rust owns task-context inheritance. Pinned groups are inherited first under
the parent mutex. Flexible-group inheritance suppresses parent rotation and
always restores it on success or error. A child context becomes a parent clone
only when all inherit-eligible events succeeded. Parent-clone publication
acquires the parent reference after setting the pointer and generation, while
failure leaves child-context cleanup to ``perf_event_free_task()``.

Rust owns task teardown order. Exit removes owner-list links and publishes a
cleared owner before detaching the task context. Context teardown holds the
mutex, conditionally schedules the task context out, clears the task pointer,
drops the task relationship reference, tombstones the context, detaches any
parent clone, invokes task and event exit callbacks in retained order, and
releases the final acquisition. Failed-fork teardown waits for external event
references after exit callbacks before releasing its final context reference.

Shared layouts
--------------

Rust reads and writes through narrow projections of the shared C layouts:

* ``struct perf_event_context`` for lock, mutex, PMU-context list, pinned and
  flexible group trees, event list, task, parent clone, generation, pin count,
  reference count, RCU head, and rotation suppression.
* ``struct perf_event_pmu_context`` for PMU, context, list entry, active lists,
  embedded classification, reference count, and RCU head.
* ``struct perf_cpu_pmu_context`` and ``struct perf_cpu_context`` for embedded
  contexts and per-CPU lookup.
* ``struct perf_event`` for context pointer, group links, inheritance flags,
  owner link, owner pointer, and callback-observed state.
* ``struct task_struct`` for perf recursion, context pointer, perf mutex,
  owner list, task context data, exit state, and task usage reference.

The C structures keep their existing cross-translation-unit ABI. Rust owns
the decisions while C helpers project one field, execute one primitive, or
invoke one callback; no duplicate representation or layout translation is
introduced.

Call composition
----------------

``find_get_context()`` first archives the caller's CPU or task case. CPU
events check permission, acquire a per-CPU context reference, and pin it.
Task events attempt the IRQ-disabled RCU lookup, detach a clone and pin the
existing context, or allocate and publish a new context under
``task->perf_event_mutex``. An exiting task returns ``-ESRCH``; a concurrent
context insertion releases the new context and retries.

``inherit_task_group()`` rejects non-inheritable events, allocates one child
context on demand, publishes the child pointer, invokes the retained group
inheritance callback, and clears all-inherited eligibility on callback
failure. ``perf_event_init_context()`` walks pinned groups under the parent
mutex, temporarily disables flexible-group rotation, restores it on every
failure path, publishes a clone relation only after complete inheritance, and
releases every parent pin and reference before returning.

``perf_event_init_task()`` clears and initializes all task perf fields before
inheritance can publish a child context. Failure immediately enters fork
rollback. ``perf_event_exit_task()`` detaches owner events first, then tears
down the task context, emits CPU-context exit notification, and detaches task
PMU data. The common exit/free implementation uses the ``exit`` flag to select
task schedule-out, task notification, child exit callback owner, and rollback
waiting.

Retained helpers
----------------

The package adds 110 unexported helpers with the
``rust_helper_perf_context_`` prefix in ``kernel/events/core.c``. Their shared
header is ``include/linux/perf-context-state-rust.h``.

The helpers expose only one retained layout projection, allocator operation,
reference atomic, lock or RCU primitive, task reference or mutex operation,
per-CPU lookup, group/event traversal, inheritance callback, schedule/exit
callback, PMU-context projection, PMU-context reference/list operation, or
warning site. Rust chooses allocation, retry, lock scope, pin balance, clone
publication, inheritance rollback, tombstone order, retirement, and final
release.

All five direct build classes retain the 110 helpers in
``kernel/events/core.o``. Fallback, non-direct KASAN, and C-only retain none.
The helpers remain unexported. The package gate and helper/adapter audit check
the exact header declaration set, Native and Production definitions, prefix
scope, and absence of exports.

Failure behavior
----------------

Rust exposes 14 one-shot failure gates:

1. ``ContextAlloc``.
2. ``CpuPermission``.
3. ``TaskExiting``.
4. ``ExistingContextRetry``.
5. ``PmuAlloc``.
6. ``PmuInsert``.
7. ``ChildContextAlloc``.
8. ``InheritPinned``.
9. ``InheritFlexible``.
10. ``ClonePublish``.
11. ``ContextLockRefRetry``.
12. ``ContextLockValidateRetry``.
13. ``TaskLockValidateRetry``.
14. ``TaskLockRefRetry``.

Allocation and inheritance failures unwind references, child contexts,
rotation suppression, PMU allocations, or parent-clone publication before
returning. Lock and task-lookup validation failures drop the acquired lock or
reference and retry without leaving a pin. A zero-reference task-lock result
is returned as a failed lookup; the KUnit rollback case explicitly calls the
pin entry again and verifies successful recovery. Every injected failure is
observed in its Rust stage counter and carries no leaked context, task, PMU,
pin, lock, or RCU state.

The symmetric failure test exposed one existing C fallback defect: a flexible
group inheritance failure left ``parent_ctx->rotate_disable`` set after the
failed fork. The retained C fallback now restores ``rotate_disable`` before
leaving the error path, matching the Rust state machine and preserving normal
parent rotation after fork rollback. This is a minimal regression fix inside
the existing C body; no completed Wave 7 or Wave 6 package changes.

KUnit isolation
---------------

``CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST`` registers the ``perf-context-state``
suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=perf-context-state

The eight cases are:

1. Context initialization, reference acquisition and release, task-reference
   ownership, lock/list initialization, and RCU final release.
2. Nested event-context lock, unlock order, clone attachment, generation
   increment, parent detachment, and parent-reference release.
3. Task-context allocation, lookup, pin/unpin balance, task-context unlink,
   tombstone transition, task-reference release, and delayed free.
4. Task and embedded per-CPU PMU-context lookup, PMU-type ordering, reference
   transitions, list removal, embedded classification, and RCU release.
5. Task initialization without a parent context, inherited group publication,
   child free, task exit, owner-list release order, and idempotent delayed
   validation.
6. Four workers operating on one isolated pinned context at SMP4.
7. Direct-entry stage observation and RCU final release.
8. All 14 injected failures, rollback, cleanup, and recovery.

The first six behavior cases also run with the complete C implementation.
The direct-entry and failure cases exist only when the Rust package is
enabled. The focused object is
``lib/tests/test_perf_context_state.o``.

The KUnit-only C harness uses the ``perf_context_state_test_`` prefix. Four
Rust controls use the ``rust_perf_context_state_test_`` prefix. All bridge,
fixture, and control symbols are unexported and exist only in KUnit-enabled
configurations. The four-worker case performs 32 rounds per worker on one
isolated context and skips only when fewer than two CPUs are online.

The exact all-failure selector is:

.. code-block:: text

   kunit.filter_glob=perf-context-state.perf_context_test_failure_rollback

The exact adjacent frozen Wave 6 selector is:

.. code-block:: text

   kunit.filter_glob=perf-event-state

It exercises event enable/disable, grouping, refresh, pause/reset, child
aggregation, address filters, failure recovery, and concurrency on top of the
new context ownership without changing Wave 6.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all 23
production entries and the original C RCU release callbacks that implement the
same final-release behavior. The three named Rust callbacks exist only in
direct Rust build classes. Fallback C objects define no package helper, Rust
control, or KUnit bridge. C-only has no Rust migration object. Fallback and
non-direct KASAN Rust objects define no package entry, callback, helper, or
Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies and keep the package
Rust definition absent.

Export and external-module ABI
------------------------------

All 23 selected production entries are unexported in every build class. The
three Rust RCU callbacks are unexported in every direct Rust build class and
absent from Fallback, non-direct KASAN, and C-only. All 110 helpers, four Rust
controls, and 50 KUnit-only C bridges are also unexported. No formal
``vmlinux.symvers`` advertises any of these symbols.

The existing GPL-only exports ``perf_event_disable()``,
``perf_event_enable()``, ``perf_event_refresh()``, ``perf_event_pause()``,
``perf_event_read_value()``, ``perf_event_addr_filters_sync()``,
``perf_event_create_kernel_counter()``,
``perf_event_release_kernel()``, and ``perf_pmu_migrate_context()`` retain
their exact GPL classes, names, and signatures. External GPL probes link all
nine; proprietary probes are rejected for every one.

Risk
----

A reference or RCU defect can double-put a context, release a task too early,
retire a PMU context while an event still holds it, free an embedded per-CPU
context from the wrong allocation, or leave a tombstone wakeup without an RCU
release.

A lock or lookup defect can unlock in the wrong order, retain an IRQ or RCU
critical section, fail to revalidate an event or task, acquire a reference
after zero, or lose a pin balance. An inheritance defect can suppress rotation
after a failed fork, publish a clone before all groups succeed, leak a child
context, or keep or drop the parent reference incorrectly.

A task lifecycle defect can detach owner events too late, schedule events after
exit publication, release a task reference before tombstoning, skip rollback
waiting, or detach PMU data out of order. A boundary or isolation defect can
expose a private symbol, retain a C tail-call adapter, move context policy into
C, or leave Fallback incomplete.

Exit condition: Remove a retained boundary row only when Rust can own its
layout projection, primitive, or callback contract without changing ordering
or lifetime ownership. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all 23 production entries
and three callbacks; their C objects retain exactly 110 helpers; Fallback,
non-direct KASAN, and C-only retain all 23 complete implementations and the
complete C-native RCU release behavior; and the build, focused, failure,
fallback, adjacent, startup, strict-frame,
disassembly, external-module, lint, documentation, and package gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with
lockdep pass eight cases at SMP4 and seven cases plus one expected skip at
SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases at
SMP4 and five cases plus one expected skip at SMP1. The 14 focused runs select
100 cases, pass 93, and skip the seven expected SMP1 concurrency cases. The
exact failure selector passes one case at SMP1 and SMP4.

The adjacent frozen Wave 6 ``perf-event-state`` suite passes nine cases at
SMP4 and eight cases plus one expected skip at SMP1. All 16 formal startup
checks reach only the expected missing-root panic. The complete runtime
diagnostic scan covers 34 focused, failure, adjacent, and startup logs and
finds no ``WARNING``, ``BUG``, KASAN, KCSAN, Oops, UBSAN, refcount, or lockdep
diagnostic.

KASAN, KASAN Native, and KASAN-test pass strict 2048-byte stack-frame builds
for eight objects, and every rebuilt object matches its default-frame
counterpart byte for byte. The final object audit confirms 199 entry/callback
instances with 10702 instructions, 550 helper instances with 5718
instructions, 16 isolated Rust control instances with 193 instructions, 200
KUnit bridge instances with 1591 instructions, and four focused KUnit object
instances with 20383 instructions. Every formal ``vmlinux.symvers`` contains
no selected entry, callback, helper, Rust control, or KUnit bridge export.

Thirty external-module probes cover Native, Fallback, and Production. The 24
private-symbol probes reject both GPL and proprietary licenses for all 26
entries and callbacks, 110 helpers, four Rust controls, and 50 KUnit bridges.
The six remaining probes confirm that a GPL module links all nine preserved
GPL-only exports while a proprietary module is rejected for every one.

The helper and adapter audit confirms 110 declarations, 110 C definitions, and
110 Rust uses with no unreferenced helper, no outside prefix, no exported
helper, 23 direct Rust production entries and three direct callbacks, zero
public C tail-call adapters, and 23 complete C fallback and C-only bodies. The
expected ``+1025/-12`` C change includes the 1013-line net addition of helpers,
fallback preservation, and the KUnit harness.

Clippy for Native and Production, complete Rustdoc, scoped Rustfmt,
changed-hunk clang-format, ``git diff --check``, strict checkpatch,
commit-email checkpatch, focused Sphinx, and seven negative package gates
pass. The three negative helper mutations reject the helper count and prefix,
and the remaining mutations reject export class, Fallback Rust definition,
Fallback C absence, direct Rust definition absence, and malformed records.
