.. SPDX-License-Identifier: GPL-2.0

Wave 7 native kernel-thread lifecycle state
===========================================

Scope
-----

This package closes kernel-thread creation requests, task initialization,
per-CPU state, parking, unparking, stopping, lifecycle predicates, freezer
handling, and exit cleanup.
``CONFIG_RUST_KTHREAD_LIFECYCLE_STATE`` depends on ``RUST``.
It selects direct Rust definitions for 18 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 18 production entries:

* ``__kthread_create_on_node()``
* ``create_kthread()``
* ``kthread()``
* ``set_kthread_struct()``
* ``free_kthread_struct()``
* ``kthread_create_on_cpu()``
* ``kthread_set_per_cpu()``
* ``kthread_is_per_cpu()``
* ``kthread_park()``
* ``kthread_unpark()``
* ``kthread_stop()``
* ``kthread_stop_put()``
* ``kthread_parkme()``
* ``kthread_should_stop()``
* ``kthread_should_park()``
* ``kthread_should_stop_or_park()``
* ``kthread_freezable_should_stop()``
* ``kthread_do_exit()``

Four entries keep ordinary exports: ``kthread_create_on_cpu()``,
``kthread_stop()``, ``kthread_stop_put()``, and
``kthread_should_stop()``.
Five entries keep GPL exports: ``kthread_park()``, ``kthread_unpark()``,
``kthread_parkme()``, ``kthread_should_park()``, and
``kthread_freezable_should_stop()``.
The other nine entries remain unexported.
No helper or KUnit symbol receives a module export.

The public variadic ``kthread_create_on_node()`` entry stays in C.
It formats the caller's name and transfers ownership of that buffer to
``__kthread_create_on_node()``.
The ``kthread_create()`` macro therefore keeps its variadic ABI.
This boundary does not own creation publication, worker startup, rollback,
or result publication.
The CPU entry uses the narrow
``rust_helper_kthread_format_cpu_name()`` helper for the single CPU format
argument and then enters the same prepared request protocol.

Rust ownership
--------------

``rust/kernel/kthread_lifecycle_state.rs`` holds all direct implementations
with their original signatures.
Rust owns request allocation, request publication, creator wakeup, interrupted
creation cleanup, completion selection, spawn failure cleanup, worker naming,
startup publication, schedule handoff, parking, unparking, stop signaling,
task-reference lifetime, freezer ordering, exit result publication, affinity
release, and final diagnostic order.
No public C entry uses a tail call into Rust.

C retains shared ``struct kthread_create_info``, ``struct kthread``, flag, task,
completion, affinity, CPU-mask, and group-layout access.
C also retains allocators, queue and affinity locks, atomic flag operations,
task and scheduler primitives, completion primitives, the freezer, task
references, diagnostics, tracepoints, the kthreadd loop, public variadic name
formatting, and complete fallback bodies.
These retained operations do not choose creation, parking, stopping, wakeup,
or completion order.

Lifecycle ordering
------------------

``__kthread_create_on_node()`` first records entry and progress admission.
A failed admission releases the transferred name buffer.
It then allocates one request, initializes the request fields, publishes the
request to the kthreadd queue, and wakes kthreadd.
The caller waits in killable state.
An interrupted caller selects one cleanup owner with an exchange on the
request completion pointer.
If the caller keeps completion ownership, it waits again for the queued
request owner.
On success, Rust reads the published task result and frees the request.

``create_kthread()`` runs in kthreadd context.
It plans the preferred NUMA node and calls the retained kernel-thread spawner.
A failed spawn selects the completion owner, releases the formatted name, and
either releases the request or publishes the negative spawn result.

``kthread()`` is the new task callback.
It first selects whether an interrupted creator transferred request cleanup to
the task.
On the cleanup path, Rust releases the name and request, records completion,
and enters the direct ``do_exit()`` entry.
On the live path, Rust transfers the name and callback data into the task's
kthread layout, restores the default scheduling policy, publishes the task
result, and disables preemption through creator completion and schedule
handoff.
Rust publishes ``started`` after the schedule handoff.
Rust then applies the retained default affinity path only when the task is
still affinity-free and has no preferred affinity.

After startup, a stop flag suppresses cgroup admission, parking, and callback
execution.
Otherwise Rust calls the retained cgroup-ready primitive, parks when
requested, runs the user callback, and records completion.
The callback result then enters the direct ``do_exit()`` entry.
The do-exit entry, either the native Rust implementation or its complete
fallback, calls ``kthread_do_exit()`` before task resources are released.

``set_kthread_struct()`` checks for an existing layout, allocates and
initializes both completions and the affinity node, installs ``vfork_done``,
stores the task and fork node, and publishes ``worker_private``.
``free_kthread_struct()`` warns about retained block-cgroup state, clears
``worker_private``, and releases the name and kthread layout.

Per-CPU, parking, and stopping
------------------------------

``kthread_create_on_cpu()`` formats the CPU name, resolves the CPU node, and
creates a task through ``__kthread_create_on_node()``.
On success, Rust binds the task to the CPU and publishes the stored CPU.

``kthread_set_per_cpu()`` preserves the non-kthread and bound-task
diagnostics.
A negative CPU clears the per-CPU membership bit.
A non-negative CPU stores the CPU before Rust publishes the membership bit.
``kthread_is_per_cpu()`` returns false for a non-kthread and reads only live
kthread storage for a kthread.

``kthread_park()`` rejects exiting and already parked tasks with the original
results.
Rust sets the park flag before a remote wakeup.
For a remote target, Rust waits for the park completion and verifies that the
task has scheduled out in park state.

``kthread_unpark()`` returns early when the park flag is clear.
For a parked per-CPU task, Rust restores the stored CPU binding before it
clears the park flag.
Rust publishes the park-state wakeup only after the clear.

``kthread_stop()`` records the original tracepoint, acquires a task reference,
sets the stop flag, unparks the target, sets notify-signal state, wakes the
target, and waits for exit publication.
Rust reads the exit result under that completion, releases the acquired task
reference, and records the result tracepoint.
``kthread_stop_put()`` calls the direct stop entry and then consumes the
caller's extra task reference.

Predicates, freezer, and exit
-----------------------------

``kthread_parkme()`` publishes special parked state on every loop iteration,
checks the park flag, completes the park handshake, schedules with preemption
disabled, and restores running state after the flag clears.

``kthread_should_stop()`` and ``kthread_should_park()`` read the current
kthread's atomic lifecycle flags.
``kthread_should_stop_or_park()`` rejects non-kthread tasks and tests both
flags.

``kthread_freezable_should_stop()`` retains the sleep capability check and
freezer query.
Rust invokes the retained refrigerator only when the current task is freezing,
publishes the optional frozen result, and then calls the direct stop
predicate.

``kthread_do_exit()`` publishes the result before affinity cleanup.
For a linked affinity node, Rust serializes unlink with the retained affinity
lock, removes the node, and releases the preferred mask when present.
The result publication precedes every cleanup step.

Old adapter closure
-------------------

The package closes earlier Rust helpers that forwarded to these direct
entries:

* Task-fork control calls ``set_kthread_struct()`` directly.
* Task-exit orchestration calls ``kthread_do_exit()`` directly.
* IRQ-thread state calls ``kthread_should_stop()`` directly.
* PSI state calls ``kthread_should_stop()`` and ``kthread_stop()`` directly.

Waitqueue and workqueue-rescuer paths already called the direct lifecycle
entries.
The kthread package calls the previously migrated ``do_exit()`` entry
directly and retains no ``rust_helper_kthread_exit()`` wrapper.

Three narrow inline boundaries remain:

* ``tsk_is_kthread()`` inspects retained ``PF_KTHREAD`` and
  ``worker_private`` state for task-exit dispatch.
* Scheduler fair-idle's separately named ``is_per_cpu_kthread()`` predicate
  checks its own scheduler fields and is not the package's
  ``kthread_is_per_cpu()`` entry.
* Public ``kthread_create()`` calls retain the variadic ABI shared with
  ``kthread_create_on_node()``.

These helpers do not forward a selected production entry.

Retained C helpers and fallback
-------------------------------

The package adds 55 narrow helpers under
``include/linux/kthread-lifecycle-state-rust.h``.
All helper names use the prefix ``rust_helper_kthread_``.
The helpers cover:

* Shared layout lookup, allocation, CPU-name formatting, and affinity-node
  initialization.
* Request queue publication, kthreadd wakeup, completion ownership exchange,
  preferred-node selection, and kernel-thread spawn.
* Task installation and release, completion storage, ``vfork_done`` and
  ``worker_private`` publication, stored CPU access, and preferred-affinity
  release.
* Atomic flag access, allocation and task diagnostics, and block-cgroup
  diagnostics.
* Default affinity machinery, scheduling and task-state operations,
  preemption and scheduling primitives, task wakeup and references,
  notification state, tracepoints, and task-creation exit boundary.
* Affinity lock and list operations, CPU binding, node mapping, stored-CPU
  updates, sleep capability checks, and freezer operations.

No helper forwards one of the 18 selected production entries to C or selects
creation, parking, stopping, wakeup, rollback, or completion order.
The 55 helpers are absent from Fallback, non-direct KASAN, and C-only builds.

Fallback and non-direct KASAN keep complete C implementations of all 18
entries.
C-only keeps the same complete implementations and builds no Rust object.
The fallback bodies live in ``kernel/kthread.c``.
The public variadic formatter remains in the same file in every build class.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/kthread_lifecycle_state_kunit.c``.
Four common cases cover a real lifecycle, four concurrent workers, repeated
lifecycles, and exit plus freezer behavior through either implementation.
The eight native-only cases cover direct entry completion, creation planning,
park, unpark, and stop planning, CPU planning, exit planning, representative
direct rollback, the complete 18-entry failure matrix, and stage ordering.

Rust adds 15 focused KUnit controls with prefix
``rust_kthread_test_``.
These controls live outside the 55 production helpers and are absent from
Production, Fallback, and C-only Rust objects.
The KUnit object is ``lib/tests/kthread_lifecycle_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The failure matrix arms both admission and progress failures for every one of
the 18 entries.
It calls each entry with null or otherwise unusable arguments.
The entry must consume the failure and record rollback before it dereferences
an argument or completes.
Stage order proves admission, progress, and completion for all 18 entries
without rollback.

Focused matrix evidence
-----------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 12-case
suite at SMP1 and SMP4.
The eight starts selected 96 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive SMP4 stress starts with 72 selected cases.

Temporary Fallback and C-only configurations passed the four common cases at
SMP1 and SMP4 through complete C paths.
A temporary KUnit configuration paired with non-direct KASAN fallback also
passed the four common cases at both CPU counts.
The six temporary starts selected 24 cases.
Every case passed without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

Adjacent matrix evidence
------------------------

The adjacent Native matrix uses a temporary Native image with
``CONFIG_CFS_BANDWIDTH``, ``CONFIG_RT_GROUP_SCHED``,
``CONFIG_UCLAMP_TASK``, and ``CONFIG_UCLAMP_TASK_GROUP`` enabled.
It disables ``CONFIG_KUNIT_ALL_TESTS`` and runs at SMP4.
The runs cover three workqueue suites with 22 cases, five RCU and SRCU
suites with 28 cases, three IRQ suites with 22 cases, four wait suites with
40 cases, and all 24 scheduler suites with 262 cases.
The 39 suites selected 374 cases.
Every case passed without a failure, skip, or runtime diagnostic.

The adjacent build reports only existing unrelated kernel-doc warnings and
is separate from the eight required zero-warning build classes.
An attempt with ``CONFIG_UCLAMP_TASK_GROUP`` disabled stops on an existing
``unused_mut`` diagnostic in ``sched_uclamp.rs``.
The final adjacent image enables that option.

Build and symbol evidence
-------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1`` and report no compile warning or
error.
Each build log contains only the existing ``.renames.txt`` Git-ignore
diagnostic, which the build-log audit excludes.
All eight final images also rebuild ``vmlinux.symvers`` without a warning or
error.

The final images are Native ``#6``, Fallback ``#5``, C-only ``#5``,
KASAN ``#5``, KASAN Native ``#4``, KCSAN ``#4``, PREEMPT_RT ``#2``, and
Production ``#4``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected
missing-root-filesystem panic.
No command line contains ``kunit.autorun``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 18 entries.
Their C objects define none of the entries and retain exactly 55 helpers.
Fallback and non-direct KASAN Rust objects define none of the entries.
Their C objects retain all 18 complete implementations and define no package
helpers.
C-only has no Rust object and retains all 18 complete C implementations with
no package helpers.
The 15 Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

The eight final ``vmlinux.symvers`` files and six module-enabled
``Module.symvers`` files contain exactly four ordinary and five GPL exports.
They contain none of the nine unexported entries, 55 helpers, or KUnit
controls.
Six GPL and proprietary module probes run in each of Native, Fallback, and
Production.
A GPL probe resolves all nine public entries.
A proprietary probe resolves the four ordinary entries.
Modpost rejects the proprietary GPL-only probe for all five GPL-only
entries.
Both licenses receive nine undefined-symbol errors for the internal probe.
The probe directories are cleaned between configuration classes so earlier
``Module.symvers`` files cannot satisfy a later run.

KASAN and KASAN Native package objects, including the Native KUnit object,
rebuild under the normal 2048-byte frame limit without
``KCFLAGS=-Wno-error=frame-larger-than``.
All five rebuilt objects match the objects used by the final image links byte
for byte, and the exact link objects are restored after comparison.
Full KASAN image links use the compatibility override only because unrelated
existing tree code has larger stack frames.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 1082 instructions.
* Fallback C: 627 instructions.
* C-only C: 651 instructions.
* KASAN C: 1766 instructions.
* KASAN Native Rust: 1356 instructions.
* KCSAN Rust: 1082 instructions.
* PREEMPT_RT Rust: 1082 instructions.
* Production Rust: 578 instructions.

Static validation evidence
--------------------------

Complete Rustdoc passes without a warning or error.
Focused Sphinx reports only the existing unknown ``../process/kernel-docs``
document and undefined ``getting_llvm`` label.
Focused Native Clippy for ``rust/kernel.o`` and complete Production Rust-tree
Clippy pass.
A complete Native Rust-tree Clippy attempt reaches only an existing
``needless_return`` diagnostic in
``rust/kernel/timekeeping_fast_read_state.rs``.
That unrelated file is preserved unchanged.

``rustfmt --check`` passes for the package Rust sources.
A whole-tree ``rustfmtcheck`` attempt stops on existing unrelated formatting
differences and is recorded separately.
Changed-hunk ``clang-format``, direct ``clang-format --dry-run --Werror`` on
the new C header and KUnit source, strict new-file checkpatch, and
``git diff --check`` pass.
Strict full-patch checkpatch reports 0 errors, 0 warnings, and 0 checks with
only the existing migration false-positive classes ignored.
The final commit-email check uses the same known migration exclusions.

Seven negative gate records are rejected with the intended failure.
They cover a wrong export class, a wrong helper prefix, helper count 54,
a missing Fallback C definition, a Fallback Rust definition, a missing
Native Rust definition, and malformed JSON.
The valid record passes configuration coverage, symbol ownership, helper
count, export class, KUnit isolation, all eight build directories, all eight
W=1 build logs, maintained paths, and boundary inventory.
Before commit, the strict gate rejects only the unresolved package commit and
the missing Stage G stage record.
After commit, the strict gate can reject only the pending Stage G gate.

The focused, fallback, startup, ABI, object, and strict-frame evidence all
use final build trees from the frozen source.
The preserved failure logs cover the unrelated Native Rust-tree Clippy and
whole-tree Rustfmt checks, the adjacent build with
``CONFIG_UCLAMP_TASK_GROUP`` disabled, and earlier source-freeze attempts.
None of those failures remains in a selected package path.

Risk
----

A creation defect can lose the formatted name, wake kthreadd before the
request is ready, wait on the wrong completion owner, publish a task result
before initialization, or leak a failed request.
A startup defect can restore scheduling state too early, publish ``started``
before the schedule handoff, run a callback after stop was requested, or apply
default affinity after an explicit binding.
A park or stop defect can wake a task before the lifecycle flag is published,
unpark a per-CPU task without rebinding it, lose the stop signal, release a
task reference too early, or read a result before exit completion.
An exit defect can publish the result after affinity iteration, unlink the
node without its lock, or leak the preferred affinity mask.
A helper defect can hide a state transition, widen the C boundary, or assign
the wrong export class.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, or export class changes.
* The public variadic creation or direct ``do_exit()`` boundary changes.
* A task, completion, affinity, scheduler, freezer, or flag layout changes.
* Old adapter closure or a retained inline predicate changes.
* Focused, adjacent, diagnostic, startup, ABI, object, or gate evidence
  changes.

Exit condition
--------------

This package exits when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 18 entries and match all nine export classes.
The package must also retain exactly 55 active helpers, preserve complete
Fallback, non-direct KASAN, and C-only implementations, isolate all 15 KUnit
controls, and pass the focused, concurrent, adjacent, diagnostic, strict-frame,
object-rebuild, ABI, disassembly, static, document, and negative-gate checks.
