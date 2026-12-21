.. SPDX-License-Identifier: GPL-2.0

Wave 7 native cgroup release state
==================================

Scope
-----

This package closes cgroup rmdir admission, subsystem-state offline and
reference-kill transitions, dying and released public state, ancestor
accounting, deferred work publication, subsystem-state and cgroup final free,
and hierarchy-root destruction.
``CONFIG_RUST_CGROUP_RELEASE_STATE`` depends on ``RUST`` and ``CGROUPS``.
It selects direct Rust definitions for 12 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 12 production entries:

* ``cgroup_free_root()``
* ``cgroup_destroy_root()``
* ``offline_css()``
* ``css_release()``
* ``css_killed_ref_fn()``
* ``css_killed_work_fn()``
* ``kill_css_sync()``
* ``kill_css_finish()``
* ``kill_css_finish_work_fn()``
* ``css_release_work_fn()``
* ``css_free_rwork_fn()``
* ``cgroup_destroy_locked()``

All 12 entries remain unexported.
The existing ``cgroup_attach_task_all()`` GPL export stays in C.
That function remains a distinct cross-root task-attachment composition
caller.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

Rust owns rmdir admission, the ``CSS_ONLINE``, ``CSS_DYING``, and
``CSS_RELEASED`` transitions, offline callback order, per-CPU reference kill
confirmation, dying-subsystem accounting, descendant and frozen accounting,
work callback selection, work publication order, rstat and IDR transition
order, finalized cgroup and subsystem-state free order, hierarchy-root
teardown, rollback decisions, and completion order.

C retains cgroup, cgroup-root, subsystem, subsystem-state, css_set, per-CPU
reference, work, RCU work, IDR, kernfs, BPF storage, and PSI layouts.
C also retains cgroup and css_set locks, the cross-hierarchy
``cgroup_lock_and_drain_offline()`` wait loop, reference counts, list and RCU
mechanics, workqueue publication primitives, IDR operations, kernfs
operations, callback ABI, lifetime notifier dispatch, tracepoints, allocator
operations, and complete fallback bodies.
No public C entry forwards one of the 12 selected entries to Rust.

Subsystem-state release state
-----------------------------

``offline_css()`` validates the held cgroup mutex.
It treats a CSS without ``CSS_ONLINE`` as an idempotent no-op.
Otherwise Rust invokes the retained ``css_offline()`` callback before it
clears ``CSS_ONLINE``.
Rust then clears the cgroup subsystem pointer and wakes the cgroup offline
wait queue.

``kill_css_sync()`` validates the held cgroup mutex.
It treats a CSS with ``CSS_DYING`` as an idempotent no-op.
Otherwise Rust invokes the retained ``css_killed()`` callback before it
publishes ``CSS_DYING``.
Rust issues the paired memory barrier, clears the subsystem directory, and
increments the dying-subsystem count for the cgroup and every ancestor.
It also removes one visible descendant from each parent CSS.

``kill_css_finish()`` validates the held cgroup mutex.
It treats a dead per-CPU reference as an idempotent no-op.
Otherwise Rust takes one pinning CSS reference and kills the reference with
``css_killed_ref_fn()`` as its direct Rust confirmation callback.

``kill_css_finish_work_fn()`` recovers the CSS from the deferred finish work,
acquires the cgroup mutex, calls the direct Rust ``kill_css_finish()`` entry,
releases the mutex, and drops the pin taken by ``css_update_populated()``.

``css_release()`` recovers the CSS from its embedded per-CPU reference.
Rust initializes the retained destroy work with the direct Rust
``css_release_work_fn()`` callback and publishes it to the retained release
workqueue.

``css_killed_ref_fn()`` recovers the CSS from the confirmed dead reference.
Rust decrements the online-child count under the retained synchronization.
When the count reaches zero, Rust initializes the RCU destroy work with the
direct Rust ``css_killed_work_fn()`` callback and publishes it through the
retained offline workqueue.

``css_killed_work_fn()`` recovers the dying CSS from its RCU work.
Under the cgroup mutex, Rust walks the CSS and its parent chain.
Rust offlines each online CSS through the direct ``offline_css()`` entry,
drops each consumed base reference, decrements each parent's online-child
count, and stops at the first parent whose count remains nonzero.

Release publication and free
----------------------------

``css_release_work_fn()`` recovers the dying CSS from its destroy work.
Under the cgroup mutex, Rust publishes ``CSS_RELEASED`` and removes the CSS
from the sibling list with RCU preservation.

For a subsystem CSS, Rust flushes retained rstat state, clears the subsystem
IDR entry, and invokes the retained ``css_released()`` callback.
Rust then removes the dying-subsystem count from the cgroup and every
ancestor.
It checks that this CSS has no visible descendants before it releases the
mutex and publishes the RCU free work with the direct Rust
``css_free_rwork_fn()`` callback.

For a cgroup self CSS, Rust traces release, flushes its retained rstat state,
and removes dying-descendant accounting from every ancestor under the
retained css_set lock.
Rust clears an existing kernfs private pointer before it releases the cgroup
mutex and publishes the direct Rust free callback.

``css_free_rwork_fn()`` recovers the dead CSS from its RCU work.
Rust exits the per-CPU reference and retained rstat state.

For a subsystem CSS, Rust saves the parent and ID, invokes the retained
``css_free()`` callback, removes the IDR entry, drops the cgroup reference,
and drops the parent CSS reference when one exists.

For a cgroup self CSS, Rust decrements the root cgroup count, destroys
legacy pidlists, cancels release-agent work, and releases retained BPF
storage.
For a non-root cgroup, Rust drops the parent cgroup reference, puts the
working kernfs reference, releases PSI state, and frees the cgroup.
For a root cgroup, Rust calls the direct ``cgroup_destroy_root()`` entry.

Rmdir admission and hierarchy-root teardown
-------------------------------------------

``cgroup_destroy_locked()`` validates the held cgroup mutex.
Rust returns ``-EBUSY`` before changing state when a visible task or an
online child remains.
Otherwise Rust clears ``CSS_ONLINE`` on the cgroup self CSS and marks every
linked css_set dead.

Rust visits each enabled subsystem CSS and calls the direct
``kill_css_sync()`` entry.
It clears the cgroup self directory and removes the cgroup kernfs node.
For a threaded cgroup, Rust decrements the retained parent threaded-child
count.
Under the css_set lock, Rust updates descendant, dying-descendant, and frozen
accounting on every ancestor.
Rust then checks the parent release condition, invokes the lifetime notifier,
kills the cgroup self reference, and starts ``kill_css_finish()`` for every
unpopulated subsystem CSS.
Successful teardown returns zero.

``cgroup_destroy_root()`` emits the retained root destruction tracepoint and
calls the retained cross-hierarchy lock and offline-drain primitive.
Rust then validates the fatal root-count and child-CSS invariants, invokes
the lifetime notifier and subsystem-rebind primitive, releases root cset
links, removes the root from the RCU root list, decrements the active root
count, restores the dynamic-module preference when required, and removes the
hierarchy ID.
After releasing the cgroup mutex, Rust destroys the kernfs root and calls the
direct ``cgroup_free_root()`` entry.

``cgroup_free_root()`` publishes the detached root to the retained RCU free
primitive.

Composition layers above direct entries
---------------------------------------

``cgroup_rmdir()`` retains the kernfs cgroup lock and rmdir policy.
It calls the direct Rust ``cgroup_destroy_locked()`` entry under that lock.
``css_update_populated()`` retains the populated-state walk and chooses when
to schedule the direct Rust ``kill_css_finish_work_fn()`` callback.
``cgroup_attach_task_all()`` retains its distinct cross-root loop and GPL
export.

These functions own distinct high-level symbols and parent locks.
They are callers of direct Rust entries rather than replacement adapters for
the selected entries.

Retained C helpers and fallback
-------------------------------

The package adds 75 narrow helpers under the
``rust_helper_cgroup_release_state_`` prefix.
The header ``include/linux/cgroup-release-state-rust.h`` declares the
complete boundary.
This distinct prefix keeps the new helpers separate from the earlier
``rust_helper_cgroup_release_mask`` helper.

Sixty shared helpers live in ``rust/helpers/cgroup_release.c``.
They cover lock assertions, cgroup and css_set lock operations, memory
ordering, one-shot diagnostics, CSS state queries and references, cgroup and
CSS container lookup, task iteration, css_set death marking, subsystem
pointer updates, dying and descendant counters, RCU list updates, root and
IDR accounting, tracepoints, lifetime notification, subsystem rebinding,
per-CPU reference operations, work publication, allocator calls, kernfs
operations, BPF storage, PSI release, and lifetime checks.
No shared helper selects rmdir admission, callback order, work-callback
identity, state-publication order, final free order, or root teardown order.

Fifteen helpers live beside retained cgroup operations in
``kernel/cgroup/cgroup.c``:

* ``rust_helper_cgroup_release_state_css_clear_dir()`` and
  ``rust_helper_cgroup_release_state_is_threaded()`` preserve retained
  directory and threaded-state predicates.
* ``rust_helper_cgroup_release_state_queue_release_work()``,
  ``rust_helper_cgroup_release_state_queue_killed_work()``, and
  ``rust_helper_cgroup_release_state_queue_free_work()`` preserve work
  initialization and queue publication.
* ``rust_helper_cgroup_release_state_have_favordynmods()`` preserves the
  global dynamic-module preference.
* ``rust_helper_cgroup_release_state_trace_destroy_root()`` and
  ``rust_helper_cgroup_release_state_trace_release()`` preserve tracepoint
  ABI.
* ``rust_helper_cgroup_release_state_lifetime_notifier()`` and
  ``rust_helper_cgroup_release_state_rebind_root_subsystems()`` preserve
  notifier and controller-binding ABI.
* ``rust_helper_cgroup_release_state_favor_dynmods()`` preserves the retained
  hierarchy preference operation.
* ``rust_helper_cgroup_release_state_root_count_dec()`` and
  ``rust_helper_cgroup_release_state_exit_root_id()`` preserve root
  accounting.
* ``rust_helper_cgroup_release_state_css_idr_remove()`` and
  ``rust_helper_cgroup_release_state_css_idr_replace()`` preserve subsystem
  IDR operations.

The 75 production helpers are absent from Fallback, non-direct KASAN, and
C-only builds.
All production helpers, the nine package test controls, and the package
KUnit symbols remain unexported through the shared Rust unexported-symbol
list.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all 12 entries.
C-only builds no Rust migration object.
The 11 originally static C entry bodies retain explicit ``noinline``
attributes when Rust is disabled, so fallback ownership remains auditable.
``cgroup_free_root()`` keeps its original external linkage.
Under a temporary C-only or Fallback KUnit configuration, the shared KUnit
harness removes only the ``static`` qualifier from four callable entry bodies.
The final disabled-KUnit configuration restores those qualifiers.
The existing unconditional GPL export directive for
``cgroup_attach_task_all()`` remains unchanged.

KUnit, failure, and isolation
-----------------------------

The package adds 10 KUnit cases in
``lib/tests/cgroup_release_state_kunit.c``.
Six common cases exercise only safe no-op release paths:

* ``cgroup_destroy_locked(&cgrp_dfl_root.cgrp)`` returns ``-EBUSY``.
* ``offline_css()`` leaves a non-online CSS unchanged.
* ``kill_css_sync()`` leaves an already dying CSS unchanged.
* ``kill_css_finish()`` leaves an already dead per-CPU reference unchanged.
* Four workers concurrently repeat those checks with coordinated starts.
* One worker repeats those checks in a deterministic loop.

These common cases verify the no-op boundary, lock discipline, failure return,
four-worker concurrency, and repeated state observation.
They do not create a private live hierarchy or drive a real asynchronous CSS
release and free chain.

Four native-only cases cover direct-entry observation, the complete
12-entry by two-stage failure matrix, representative rollback, and stage
ordering.
The failure matrix arms entry and progress failures for each of the 12
entries.
Each selected call must consume the failure, record rollback, record no
completion, and return before it dereferences an unused argument or changes
live state.
The live direct-entry case observes completed calls for
``offline_css()``, ``kill_css_sync()``, ``kill_css_finish()``, and
``cgroup_destroy_locked()`` only.

Rust adds nine focused KUnit controls with the prefix
``rust_cgroup_release_test_``.
These controls live outside the 75 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/cgroup_release_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The package does not claim a live cross-hierarchy root-destruction test.
It also does not claim that KUnit executes the real asynchronous
``css_release()``, ``css_release_work_fn()``, or
``css_free_rwork_fn()`` chain.
The 12 by two failure matrix proves that every entry and progress gate
returns before invalid-argument dereference when failure injection fires.
The remaining success bodies are covered by object ownership, disassembly,
ABI isolation, adjacent lifetime tests, diagnostic builds, and final startup.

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
The final Fallback, C-only, and non-direct KASAN images restore KUnit to
disabled.

An adjacent Native tree enables G5 and the cgroup CSS and exit, signal,
PID, kthread, task, and kernel-clone suites.
Fourteen SMP4 starts selected 33 unique related suites and 150 unique cases.
The 14 starts selected 155 case instances.
The matrix covers cgroup release and task migration, cgroup CSS, cgroup exit,
signal control and delivery, signal preparation and completion, signal exit
and pending recalculation, PID namespaces and allocation, kthread lifecycle,
task exit, task fork, and kernel clone state.
Every selected case passed without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final images are Native ``#27``, Fallback ``#22``, C-only ``#21``,
KASAN ``#17``, KASAN Native ``#18``, KCSAN ``#20``, PREEMPT_RT ``#18``, and
Production ``#15``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun`` in those startup checks.
No start reports an unexpected ``BUG``, warning, KASAN report, KCSAN report,
RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 12 entries.
Their C objects define none of the entries and retain exactly 75 helpers.
Typical Native and Production builds place 60 helpers in
``rust/helpers/helpers.o`` and 15 in ``kernel/cgroup/cgroup.o``.
Fallback, non-direct KASAN, and C-only C objects retain all 12 complete
implementations and define no package helpers.
C-only has no Rust migration object and retains all 12 complete
implementations with no package helpers.
The nine Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

KASAN fallback rebuilds its two package objects and KASAN Native rebuilds its
four package objects, including the KUnit object, under the normal
2048-byte frame limit.
Every rebuilt object matches the final image link object byte for byte.
Full KASAN image links use the compatibility override only because unrelated
existing tree code has larger stack frames.

The eight final ``vmlinux.symvers`` and ``Module.symvers`` sets contain none
of the 12 entries, 75 helpers, or nine KUnit controls.
They retain the existing GPL export for ``cgroup_attach_task_all()``.
Six external-module probes run in each of Native, Fallback, and Production.
The GPL public probe resolves ``cgroup_attach_task_all()``.
The proprietary public probe is rejected because that symbol is GPL-only.
Both licenses receive undefined-symbol errors for all 12 unexported entries
and for the representative state helper probe.
Modpost reports 10 of the 12 unresolved entries and suppresses two because
the warning limit is reached.
The probe objects contain all 12 unresolved package symbols.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 875 instructions.
* Fallback C: 712 instructions.
* C-only C: 806 instructions.
* KASAN C: 2079 instructions.
* KASAN Native Rust: 1229 instructions.
* KCSAN Rust: 875 instructions.
* PREEMPT_RT Rust: 875 instructions.
* Production Rust: 608 instructions.

Static validation evidence
--------------------------

The final-source ``LLVM=1 W=1`` builds compile all eight configuration
classes without a warning or error.
Temporary KUnit configuration transitions preserve unrelated existing
kernel-doc warnings in their complete logs.
Those recovery logs stay separate from the selected final build logs.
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
``OPEN_ENDED_LINE``, and ``DEPRECATED_API`` migration exceptions are
ignored.
``git diff --check`` passes on the complete patch.

Seven negative gate records are rejected with the intended failure.
They cover a wrong export class, a wrong helper prefix, helper count 74, a
missing Fallback C definition, a Fallback Rust definition, a missing Native
Rust definition, and malformed JSON.
The valid record passes configuration coverage, symbol ownership, helper
count, export class, KUnit isolation, all eight build directories, all eight
selected W=1 build logs, maintained paths, and the boundary inventory.
Before commit, the strict gate rejects only the unresolved package commit and
the intentionally open Stage G stage record.
After commit, the strict gate can reject only the pending Stage G gate.

Risk: A lock or accounting defect can publish ``CSS_DYING`` without ancestor
counts, remove a visible descendant twice, skip a parent CSS, or accept an
invalid rmdir. A reference or work-publication defect can publish a work item
with the wrong callback, drop a pin early, queue offline work twice, or free a
CSS before reference confirmation. A subsystem release defect can miss rstat
flushing, clear the wrong IDR entry, omit the released callback, or free a
parent state and its child in the wrong order. A cgroup free defect can leak
the parent or kernfs reference, skip PSI or BPF storage, free legacy pidlists
on the wrong hierarchy, or start root teardown before the last child
reference. A root-destruction defect can call the notifier or rebind in the
wrong order, corrupt root and list accounting, release the cgroup mutex too
early, or free the hierarchy before kernfs destruction. An rmdir defect can
miss a task or online child, update ancestor counters before selecting every
CSS, skip an unpopulated finish, or return success before all transitions are
published.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, or export class
  changes.
* A cgroup, cgroup-root, subsystem, CSS, css_set, per-CPU reference, work,
  RCU work, IDR, kernfs, BPF storage, or PSI layout changes.
* A callback order, work publication, lock ownership, cross-hierarchy drain,
  high-level composition caller, or C fallback body changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, lock,
reference, list, RCU, workqueue, IDR, kernfs, callback ABI, notifier,
allocator, tracepoint, or fallback body without an opaque projection or
unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 12 entries, preserve the existing GPL export
of ``cgroup_attach_task_all``, keep the 12 entries unexported, the 75
helpers and documented KUnit isolation form the complete new C boundary,
Fallback, non-direct KASAN, and C-only retain complete implementations, and
the symbol, disassembly, ABI, focused, adjacent, diagnostic, startup,
documentation, lint, and gate checks pass.
