.. SPDX-License-Identifier: GPL-2.0

Wave 7 native cgroup task migration state
=========================================

Scope
-----

This package closes destination admission, source and destination css_set
preparation, taskset construction and iteration, controller and notifier
ordering, atomic task migration, rollback and cleanup, top-level task
attachment, and proc-write lookup state.
``CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE`` depends on ``RUST`` and
``CGROUPS``.
It selects direct Rust definitions for 12 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 12 production entries:

* ``cgroup_migrate_add_task()``
* ``cgroup_taskset_first()``
* ``cgroup_taskset_next()``
* ``cgroup_migrate_execute()``
* ``cgroup_migrate_vet_dst()``
* ``cgroup_migrate_finish()``
* ``cgroup_migrate_add_src()``
* ``cgroup_migrate_prepare_dst()``
* ``cgroup_migrate()``
* ``cgroup_attach_task()``
* ``cgroup_procs_write_start()``
* ``cgroup_procs_write_finish()``

All 12 entries remain unexported.
The existing ``cgroup_attach_task_all()`` GPL export stays in C.
That function retains the cross-root composition loop and calls the direct
Rust ``cgroup_attach_task()`` entry.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

Rust owns destination admission, preloaded source selection, destination
css_set resolution, taskset construction, task and css_set iteration, controller
validation order, default-hierarchy notifier order, the atomic commit point,
task and css_set reference transfer, freezer updates, cancellation, rollback,
cleanup, trace emission, top-level attachment, PID parsing, RCU task lookup,
migration eligibility, attach-lock selection, leader retry, and completion
order.

C retains task, cgroup, css_set, migration-context, taskset, subsystem,
notifier, and cgroup-root layouts.
C also retains list mechanics, css_set lookup and references, cgroup and
css_set locks, controller callback storage, notifier callbacks, task
references, RCU, freezer operations, tracepoints, underlying kernel
primitives, and complete fallback bodies.
No public C entry forwards one of the 12 selected entries to Rust.

Destination and source state
----------------------------

``cgroup_migrate_vet_dst()`` treats a legacy hierarchy as unrestricted.
For the default hierarchy, Rust rejects an invalid domain with
``-EOPNOTSUPP``.
An existing or possible thread root and a threaded cgroup accept migration.
Otherwise Rust returns ``-EBUSY`` when the destination has enabled subtree
control and returns zero when it has none.

``cgroup_migrate_add_src()`` validates the held cgroup mutex and css_set
lock.
Rust ignores a dead source and a source that already has an active preload
node.
Otherwise Rust resolves the source cgroup in the destination hierarchy,
records the source and destination cgroups, takes one css_set reference, and
links the source into the preload list.
The entry emits the retained overlap warning before it publishes this state.

``cgroup_migrate_prepare_dst()`` walks each preloaded source in forward order.
Rust resolves and pins its destination css_set.
An allocation failure returns ``-ENOMEM`` before commit.
A source that already equals its destination is a no-op.
Rust drops the source preload link and both references for that no-op.
For a changed css_set pair, Rust publishes the destination link and keeps at
most one preload reference for each destination css_set.
Rust builds the subsystem callback mask from every changed css_set
association.

Taskset construction and iteration
----------------------------------

``cgroup_migrate_add_task()`` ignores a task with ``PF_EXITING``.
Rust preserves the one-shot linked-list diagnostic.
An existing migration source accepts a task that is not already prepared for
another source.
Rust increments the taskset count, skips active task iterators, moves the task
into the source css_set migration list, and adds each source and destination
css_set once to the appropriate taskset list.

``cgroup_taskset_first()`` selects the source list and clears the saved task
cursor before it calls ``cgroup_taskset_next()``.
``cgroup_taskset_next()`` walks tasks across all selected css_sets.
Rust returns the selected destination subsystem state when a destination
css_set exists.
It returns the source subsystem state for source-only iteration.
Rust completes only after the task and subsystem association are visible to
the caller.

Execution, commit, and rollback
-------------------------------

``cgroup_migrate_execute()`` validates selected controllers in ascending
subsystem identifier order before it publishes any task destination.
A nonzero ``can_attach()`` result cancels only earlier controllers and returns
the original error.
Rust then walks default-hierarchy moves in forward css_set and task order.
A nonzero ``notify_migrating()`` result cancels the current notifier, earlier
tasks in reverse order, earlier css_sets in reverse order, and every accepted
controller.
Both failure paths return the tasks to their source task lists and leave the
migration context reusable.

After every callback succeeds, Rust holds the css_set lock for the commit.
For each task, Rust pins the destination css_set, increments its task count,
moves the task to the destination, decrements the source count, updates the
freezer state, and releases the source association reference.
Rust publishes the destination taskset only after all task moves finish.
It then calls every selected ``attach()`` callback in ascending subsystem
order.
Rust publishes successful default-hierarchy moves to the migrated notifier in
forward destination css_set and task order.
The final release moves remaining task-list entries back, removes each source
migration node, clears the task count, and restores the source iteration list.

``cgroup_migrate()`` snapshots one task or every thread in the group under the
css_set lock before it calls ``cgroup_migrate_execute()``.
The snapshot critical section ends before controller callbacks run.
An execute failure returns the callback error without completion.

``cgroup_migrate_finish()`` consumes every remaining preloaded source and
destination css_set under the css_set lock.
Rust clears all migration selection fields, unlinks each preload node, and
releases each held reference in that order.

Top-level attachment and proc writes
------------------------------------

``cgroup_attach_task()`` preloads every source css_set for the selected task
or threadgroup, resolves all destinations, snapshots and executes the
migration, then consumes all remaining preloads.
Rust emits the retained attach tracepoint only after success.
Every intermediate failure still runs the complete finish path and returns
the original error.

``cgroup_procs_write_start()`` parses a nonnegative PID with the retained
string and integer helper.
Rust acquires RCU before task lookup, selects current state for PID zero, and
selects the group leader for a threadgroup request.
The entry rejects a task that forbids cgroup migration or carries
``PF_NO_SETAFFINITY``.
Rust pins the task reference before it releases RCU.
For a named PID or threadgroup, Rust selects the per-threadgroup attach lock
when the feature is enabled and the global attach lock otherwise.
Current single-thread migration needs no attach lock.
Rust acquires the selected lock and retries when an exec race removes
threadgroup leadership.
It returns the live task and selected lock mode only after validation.

``cgroup_procs_write_finish()`` releases the exact selected attach lock before
it drops the task reference from start.

Composition layers above direct entries
---------------------------------------

``cgroup_attach_task_all()`` iterates hierarchy roots and calls
``cgroup_attach_task()``.
``cgroup_transfer_tasks()`` enumerates a legacy source cgroup and drives
destination validation, source preload, destination preparation, task
preload, execution, cancellation, and finish through direct Rust entries.
``__cgroup_procs_write()`` keeps the kernfs cgroup lock, resolves the source,
checks delegation permissions, calls ``cgroup_attach_task()``, and releases
the proc-write task through the direct start and finish entries.

These functions retain their distinct high-level symbols and parent locks.
They are callers of the direct Rust state entries rather than replacement
adapters for them.
The cross-root loop, delegation checks, kernfs context, and permission policy
remain explicit C composition state.

Retained C helpers and fallback
-------------------------------

The package adds 50 narrow helpers under the
``rust_helper_cgroup_migration_`` prefix.
Thirty-nine helpers live in ``rust/helpers/cgroup_task_migration.c``.
The header ``include/linux/cgroup-task-migration-state-rust.h`` declares the
complete boundary.
The other 11 helpers live beside retained cgroup operations in
``kernel/cgroup/cgroup.c``:

* ``rust_helper_cgroup_migration_valid_domain()``,
  ``rust_helper_cgroup_migration_can_be_thread_root()``, and
  ``rust_helper_cgroup_migration_is_threaded()`` preserve destination policy
  predicates.
* ``rust_helper_cgroup_migration_find_css_set()`` and
  ``rust_helper_cgroup_migration_cset_cgroup_from_root()`` preserve css_set
  lookup.
* ``rust_helper_cgroup_migration_skip_task_iters()`` and
  ``rust_helper_cgroup_migration_move_task()`` preserve retained task-list and
  iterator mechanics.
* ``rust_helper_cgroup_migration_notify_migrating()``,
  ``rust_helper_cgroup_migration_notify_canceled()``, and
  ``rust_helper_cgroup_migration_notify_migrated()`` preserve notifier ABI.
* ``rust_helper_cgroup_migration_trace_attach()`` preserves tracepoint ABI.

The 39 shared helpers cover migration-context and list initialization, list
relations and splice operations, css_set and task iteration, lock assertions,
one-shot warnings, css_set and task references, subsystem lookup, task
association and thread traversal, freezer updates, default-hierarchy and
thread-root queries, PID parsing, RCU, task lookup, current-task lookup, attach
lock operations, and error-pointer construction.
No helper selects admission, reference ownership, callback order, cancellation
order, the atomic commit point, rollback, cleanup order, migration eligibility,
attach-lock choice, or completion order.

The 50 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.
All production helpers, the nine package test controls, and the package KUnit
symbols remain unexported through the shared Rust unexported-symbol list.

Fallback and non-direct KASAN keep complete C implementations of all 12
entries.
C-only keeps the same complete implementations and builds no Rust object.
The fallback bodies live in ``kernel/cgroup/cgroup.c``.
The originally static ``cgroup_migrate_add_task()`` and
``cgroup_migrate_execute()`` fallback bodies retain explicit ``noinline``
attributes.
These attributes keep auditable direct C fallback symbols for ownership and
disassembly checks without changing fallback behavior.

The C scope guards select complete fallback bodies only when
``CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE`` is disabled.
The existing unconditional GPL export directive for
``cgroup_attach_task_all()`` remains unchanged.

KUnit, failure, and isolation
-----------------------------

The package adds 10 KUnit cases in
``lib/tests/cgroup_task_migration_state_kunit.c``.
Six common cases cover destination validation, taskset iteration, source and
finish lifecycle, proc-write round trips, four concurrent workers, and
repeated no-op attachment.
The four native-only cases cover direct-entry completion, the complete
12-entry by two-stage failure matrix, representative rollback, and stage
ordering.

The live public paths call ``cgroup_attach_task(current, current)`` and verify
the complete no-op migration path.
They do not create a private non-root destination cgroup or claim a live
cross-target hierarchy migration test.
Synthetic taskset, task, and css_set fixtures cover
``cgroup_migrate_add_task()`` and iterator state without returning a fabricated
task to the general kernel.
Failure injection records rollback for every entry and stage without changing
live kernel state.

Rust adds nine focused KUnit controls with the prefix
``rust_cgroup_migration_test_``.
These controls live outside the 50 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/cgroup_task_migration_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The failure matrix arms entry and progress failures for each of the 12
entries.
Each selected call must consume the failure, record rollback, record no
completion, and return before it dereferences an unusable argument or changes
live migration state.
Stage ordering observes entry, progress, and completion for all 12 entries
without rollback.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 10-case
suite at SMP1 and SMP4.
The eight starts selected 80 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive final-source SMP4 stress starts with 60
selected cases.

Temporary Fallback and C-only configurations passed the six common cases at
SMP1 and SMP4.
Temporary non-direct KASAN fallback also passed the six common cases at SMP1
and SMP4.
The six starts selected 36 cases.
Every case passed without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

An adjacent Native tree enables G4 and the cgroup CSS and exit, signal,
PID, kthread, task, and kernel-clone suites.
Fourteen SMP4 starts selected 31 unique related suites and 139 unique cases.
The matrix covers cgroup task migration, cgroup CSS, cgroup exit, signal
control and delivery, signal preparation and completion, signal exit and
pending recalculation, PID namespaces and allocation, kthread lifecycle, task
exit, task fork, and kernel clone state.
Every unique selected case passed without a failure, skip, or runtime
diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1`` and report no compiler warning or
error.
The final images are Native ``#22``, Fallback ``#15``, C-only ``#14``,
KASAN ``#13``, KASAN Native ``#14``, KCSAN ``#16``, PREEMPT_RT ``#14``, and
Production ``#11``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun`` in those startup checks.
No start reports an unexpected ``BUG``, warning, KASAN report, KCSAN report,
RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 12 entries.
Their C objects define none of the entries and retain exactly 50 helpers.
Typical Native and Production builds place 39 helpers in
``rust/helpers/helpers.o`` and 11 in ``kernel/cgroup/cgroup.o``.
Fallback, non-direct KASAN, and C-only Rust objects define none of the entries.
Their C objects retain all 12 complete implementations and define no package
helpers.
C-only has no Rust object and retains all 12 complete implementations with no
package helpers.
The nine Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

KASAN fallback rebuilds its package C objects and KASAN Native rebuilds its
five package objects, including the KUnit object, under the normal 2048-byte
frame limit.
Every rebuilt object matches the final image link object byte for byte.
Full KASAN image links use the compatibility override only because unrelated
existing tree code has larger stack frames.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets contain none of
the 12 entries, 50 helpers, or nine KUnit controls.
They retain the existing GPL export for ``cgroup_attach_task_all()``.
Six external-module probes run in each of Native, Fallback, and Production.
The GPL public probe resolves ``cgroup_attach_task_all()``.
The proprietary public probe is rejected because that symbol is GPL-only.
Both licenses receive undefined-symbol errors for all 12 unexported entries
and for the representative helper probe.
Modpost reports 10 of the 12 unresolved entries and suppresses two because the
warning limit is reached.
The probe objects contain all 12 unresolved package symbols.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 1362 instructions.
* Fallback C: 1197 instructions.
* C-only C: 1224 instructions.
* KASAN C: 3761 instructions.
* KASAN Native Rust: 2524 instructions.
* KCSAN Rust: 1362 instructions.
* PREEMPT_RT Rust: 1362 instructions.
* Production Rust: 918 instructions.

Static validation evidence
--------------------------

The final-source ``LLVM=1 W=1`` builds compile all eight configuration
classes without a warning or error.
Complete Rustdoc passes without a warning or error.
Focused Sphinx reports only the existing unknown
``../process/kernel-docs`` document and undefined ``getting_llvm`` label.
Native focused Clippy for the stable Rust source and complete Production
Rust-tree Clippy pass without a warning.
Focused package Rustfmt passes after the final Rust edit.
Changed-hunk ``clang-format`` and direct checks on the new C header, helper,
and KUnit source pass.
The complete patch passes strict checkpatch with 0 errors, 0 warnings, and
0 checks after the documented ``FILE_PATH_CHANGES``, ``AVOID_BUG``,
``DEPRECATED_API``, and ``OPEN_ENDED_LINE`` migration exceptions are ignored.
``git diff --check`` passes on the complete patch.

Seven negative gate records are rejected with the intended failure.
They cover a wrong export class, a wrong helper prefix, helper count 49, a
missing Fallback C definition, a Fallback Rust definition, a missing Native
Rust definition, and malformed JSON.
The valid record passes configuration coverage, symbol ownership, helper
count, export class, KUnit isolation, all eight build directories, all eight
W=1 build logs, maintained paths, and the boundary inventory.
Before commit, the strict gate rejects only the unresolved package commit and
the intentionally open Stage G stage record.
After commit, the strict gate can reject only the pending Stage G gate.

Risk: A source defect can pin the wrong css_set, keep an extra reference, or
accept an overlapping migration. A destination defect can miss a changed
subsystem, leak a lookup reference, or publish a destination before its
preload is complete. A taskset defect can skip a task, expose a stale
destination, or return iteration state after list mutation. A callback defect
can commit before every ``can_attach()`` succeeds, call notifiers in the wrong
direction, omit cancellation, or leave a task on a migration list after an
error. A top-level defect can skip finish after failure, trace before commit,
or release the wrong task reference. A proc-write defect can read an
unreferenced task, miss a migration restriction, choose the wrong lock, fail
to retry after leadership changes, or drop the lock or task reference early.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, or export class changes.
* A task, cgroup, css_set, migration-context, taskset, subsystem, notifier, or
  cgroup-root layout changes.
* A direct composition caller, callback boundary, C fallback static-symbol
  audit, or helper count changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object, static,
  or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, list, lookup,
lock, callback ABI, RCU operation, task reference, freezer primitive,
tracepoint, or fallback body without an opaque projection or unguarded shared
access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 12 entries, preserve the existing GPL export of
``cgroup_attach_task_all`` and 12 unexported entries, the 50
helpers and documented KUnit isolation form the complete new C boundary,
Fallback, non-direct KASAN, and C-only keep complete implementations, and the
symbol, disassembly, ABI, focused, adjacent, diagnostic, startup,
documentation, lint, and gate checks pass.
