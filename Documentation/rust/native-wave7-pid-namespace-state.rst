.. SPDX-License-Identifier: GPL-2.0

Wave 7 native PID namespace lifecycle state
===========================================

Scope
-----

This package closes PID namespace creation, copying, reference release,
deferred destruction, process shutdown, namespace-local reboot, ancestry and
installation decisions, and the PID namespace proc callbacks.
``CONFIG_RUST_PID_NAMESPACE_STATE`` depends on ``RUST`` and ``PID_NS``.
It selects direct Rust definitions for 15 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 15 production entries:

* ``create_pid_namespace()``
* ``delayed_free_pidns()``
* ``destroy_pid_namespace()``
* ``destroy_pid_namespace_work()``
* ``copy_pid_ns()``
* ``put_pid_ns()``
* ``zap_pid_ns_processes()``
* ``reboot_pid_ns()``
* ``pidns_get()``
* ``pidns_for_children_get()``
* ``pidns_put()``
* ``pidns_is_ancestor()``
* ``pidns_install()``
* ``pidns_get_parent()``
* ``pidns_owner()``

Only ``put_pid_ns()`` keeps a GPL export.
The other 14 entries remain unexported.
The C source retains the unconditional ``EXPORT_SYMBOL_GPL(put_pid_ns)``
directive. In Native and Production builds that directive exports the direct
Rust definition. In Fallback, non-direct KASAN, and C-only builds it exports
the complete C fallback definition.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

Rust owns admission, argument validation, capability checks, ancestry
classification, creation order, rollback order, namespace-chain release,
process reaping order, final wakeup, local reboot selection, visibility,
installation replacement order, parent selection, and completion order.
The production path records only entry, progress, rollback, and completion
stage markers. The compiler removes the retained KUnit injection controls and
the branch that calls them from Production builds.

C retains the randomized ``struct pid_namespace`` layout and the shared
namespace, namespace-proxy, user-namespace, ucount, IDR, RCU, workqueue, task,
signal, and proc-namespace layouts.
C also retains allocation and caches, IDR and namespace-tree primitives,
sysctl registration and teardown, namespace references, user-namespace
references, ucount operations, RCU and work scheduling, atomic allocation
state, task and signal operations, locking, process reaping, task-state
changes, accounting, diagnostics, and complete fallback bodies.
No public C entry forwards one of the 15 selected entries to Rust.

Creation and rollback
---------------------

``create_pid_namespace()`` first performs entry admission and verifies both
input pointers. Rust then checks user-namespace ancestry and the maximum PID
namespace level.
Rust acquires one PID namespace ucount reference and a cache for the new level,
then allocates and initializes the IDR, common namespace header, default PID
limit, and sysctl registration.

Rust retains the parent PID namespace reference and the user namespace
reference before it publishes the level, parent, owner, ucounts, allocation
state, and deferred-work callback.
Rust then inherits the memfd scope and publishes the namespace to the namespace
tree.

A failed cache, common-header, or sysctl step returns through the reverse
initialization order.
Rust releases the common header only after successful initialization. Rust
destroys the IDR, returns the cache object, and releases the ucount reference
in reverse order.
A failed progress check after the ucount acquisition releases that reference
before it returns.

``copy_pid_ns()`` returns a referenced existing namespace when ``CLONE_NEWPID``
is clear.
For a new namespace, Rust requires the supplied namespace to equal the current
task's active PID namespace before it calls ``create_pid_namespace()``.

Reference release and deferred destruction
------------------------------------------

``put_pid_ns()`` consumes one ordinary reference and accepts a null pointer.
When the retained reference operation reports the final reference, Rust
schedules the embedded work item.
It records completion after the release decision.

``destroy_pid_namespace_work()`` recovers the namespace from its embedded work
item.
Rust saves the parent, calls ``destroy_pid_namespace()``, and continues along
the parent chain while the parent is not the initial PID namespace and the
current chain entry owns the final reference.

``destroy_pid_namespace()`` removes the namespace from the namespace tree,
unregisters its sysctls, releases the common namespace header, destroys the
IDR, and queues the embedded RCU callback.

``delayed_free_pidns()`` recovers the namespace from its embedded RCU header.
Rust releases the ucount reference and user namespace reference, returns the
namespace cache object, and records completion.
The retained RCU callback creates the required grace-period barrier before
these releases.

Process shutdown and local reboot
---------------------------------

``zap_pid_ns_processes()`` first disables new PID allocation.
Rust then makes the exiting reaper ignore ``SIGCHLD`` while it retains the
current signal-handler operation as a narrow C helper.
Rust takes RCU and tasklist read locks in the original order.
It walks the namespace IDR from PID 2, resolves each PID to its task, and sends
a private-group ``SIGKILL`` only when no fatal signal is already pending.

Rust releases the tasklist and RCU read locks in reverse order.
It saves the retained no-notify signal state, clears pending notification,
reaps all existing zombies, and restores the saved state.
The reaper then selects one initial PID or two initial PIDs for a thread-group
leader or non-leader.
Rust publishes the idle and freezer state before each wait and wakes through
the retained scheduler only when more namespace PIDs remain.

After the final wait, Rust restores running state.
A namespace-local reboot code is copied to the exiting task's group exit code.
Rust then accounts the namespace exit before it completes the entry.

Rust owns the exit-code ordering, signal-loop order, reaping loop, and final
wakeup.
The C helpers retain the signal delivery, wait, scheduler, lock, and accounting
primitives.

``reboot_pid_ns()`` is a no-op for the initial PID namespace.
Rust maps restart commands to ``SIGHUP`` and halt or power-off commands to
``SIGINT``.
Other commands return ``-EINVAL`` before Rust mutates namespace state.

For a valid local reboot, Rust publishes the namespace reboot code.
Rust then sends a private ``SIGKILL`` to the child reaper under the tasklist
read lock and exits the calling task through the direct Rust ``do_exit()``
entry.
Completion is recorded before the fatal exit handoff.

Visibility and installation
---------------------------

``pidns_get()`` reads the active PID namespace under an RCU read lock.
Rust acquires a namespace reference before it releases the read lock and
returns the embedded common header.

``pidns_for_children_get()`` takes the retained task lock.
Rust reads ``task->nsproxy->pid_ns_for_children`` only when the proxy exists,
acquires its reference, releases the task lock, and returns the embedded common
header.

``pidns_put()`` recovers the PID namespace from the embedded common header and
calls the direct ``put_pid_ns()`` entry.

``pidns_is_ancestor()`` rejects a child whose level is below the candidate
ancestor level.
Otherwise Rust walks parent pointers until the child level equals the candidate
level and compares the resulting pointer.

``pidns_install()`` validates the namespace set, proxy, credential owner, and
target namespace before dereferencing the target.
Rust requires ``CAP_SYS_ADMIN`` in both the target namespace's owner and the
namespace set's credential owner.
Rust then requires the target namespace to be the active namespace or a child
of it.

After validation, Rust releases the old proxy child-namespace reference and
publishes a new reference in the original order.

``pidns_get_parent()`` selects the direct parent only when that parent has a
current-namespace ancestor.
Rust walks retained parent pointers, rejects an absent visible ancestor with
``-EPERM``, acquires the direct parent reference, and returns its embedded
common header.

``pidns_owner()`` returns the owning user namespace of the PID namespace.

Old adapter closure
-------------------

The package closes these earlier C forwarding helpers:

* Namespace-proxy and unshare/setns paths call ``copy_pid_ns()`` directly.
* PID allocation and task-exit paths call the direct namespace entries.
* ``rust_helper_put_pid_ns()`` was removed from ``rust/helpers/pid_namespace.c``.
* The previous helper wrappers in the PID, PID-allocation, PID-namespace,
  task-exit-notify, and unshare/setns headers were removed.

The proc namespace descriptor tables in C publish pointers to the direct Rust
callbacks.
The descriptors are callback metadata and do not define or forward a selected
production entry.
The inline ``pidns_memfd_noexec_scope()`` accessor computes inherited memfd
scope from retained layout fields.
The inline ``disable_pid_allocation()`` operation updates a retained allocation
counter.
Neither inline boundary forwards one of the 15 selected entries.

Retained C helpers and fallback
-------------------------------

The package adds 49 narrow helpers under
``include/linux/pid-namespace-state-rust.h``.
All production helper names use the prefix ``rust_helper_pid_namespace_``.
The helpers cover:

* User-namespace ancestry, ucount references, cache allocation, IDR
  initialization, common-header initialization and release, sysctl
  registration and teardown, and namespace-tree operations.
* Namespace and user-namespace references, RCU callback registration and
  container lookup, work callback initialization and container lookup, and
  active-namespace lookup.
* Deferred-work scheduling, initial-namespace checks, capability checks,
  current task access, thread-group-leader checks, task locks, and signal
  handler setup.
* RCU and tasklist locks, IDR traversal, PID-to-task lookup, fatal-signal
  checks, private signal delivery, no-notify state save and restore, pending
  signal clearing, process reaping, task-state changes, namespace accounting,
  group exit-code publication, and scheduler wakeup.

No helper selects admission, rollback, creation order, namespace-chain release,
process reaping, final wakeup, visibility, installation replacement order, or
completion order.
The 49 helpers are absent from Fallback, non-direct KASAN, and C-only builds.

Fallback and non-direct KASAN keep complete C implementations of all 15
entries.
C-only keeps the same complete implementations and builds no Rust object.
The fallback bodies live in ``kernel/pid_namespace.c``.
The two fallback functions that originally had only internal callers,
``create_pid_namespace()`` and ``destroy_pid_namespace()``, retain explicit
``noinline`` attributes.
These attributes keep an auditable direct C fallback symbol for symbol ownership
and disassembly checks without changing the fallback state machine.
Every other build class keeps the original C fallback source unchanged in the
same configuration block.

KUnit, failure, and isolation
-----------------------------

The package adds 12 KUnit cases in
``lib/tests/pid_namespace_state_kunit.c``.
Four common cases cover a real lifecycle, four concurrent workers, repeated
lifecycles, and visibility plus ancestry behavior through either
implementation.
The eight native-only cases cover direct entry completion, copy planning,
installation and reboot planning, representative direct rollback, the complete
15-entry failure matrix, stage ordering, deferred destruction, and direct proc
callbacks.

Rust adds 13 focused KUnit controls with prefix
``rust_pid_namespace_test_``.
These controls live outside the 49 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/pid_namespace_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The failure matrix arms entry and progress failures for each of the 15 entries.
Each call must consume the failure and record rollback before it dereferences
an unusable argument or completes.
Stage ordering observes entry, progress, and completion for all 15 entries
without rollback.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed the 12-case
suite at SMP1 and SMP4.
The eight starts selected 96 cases.
Every selected case passed without a failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.
Native also passed six consecutive final SMP4 stress starts with 72 selected
cases.

Temporary Fallback, C-only, and non-direct KASAN fallback configurations passed
the four common cases at SMP1 and SMP4.
The six temporary starts selected 24 cases.
Every case passed without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

An adjacent Native tree enables 25 related KUnit suites and disables the other
migration suites.
The selected suite groups cover PID allocation and identity, user and mount
namespaces, nsproxy, unshare/setns, kernel-thread lifecycle, task creation and
exit, signal exit, cgroup exit, and mount lifecycle.
Ten final categorized SMP4 starts select 25 unique suites and 137 unique cases.
Every unique selected case passed without a failure, skip, or runtime
diagnostic.

A first all-suite wildcard start exposed an existing cross-suite isolation
issue in ``vfsmount_lifecycle``.
Delayed frees queued by earlier suites raised two counter values after the
vfsmount test reset its counters.
The vfsmount suite passed 11/11 when started alone, and the PID namespace suite
passed in every category run.
The failed combined log remains preserved, and the final categorized matrix
avoids the unrelated delayed-work interference while still covering the same
25 unique suites.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1`` and report no compiler warning or
error.
Each final build log contains only the existing ``.renames.txt`` git-ignore
diagnostic, which the build-log audit excludes.

The final images are Native ``#10``, Fallback ``#7``, C-only ``#7``,
KASAN ``#8``, KASAN Native ``#9``, KCSAN ``#8``, PREEMPT_RT ``#6``, and
Production ``#6``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 15 entries.
Their C objects define none of the entries and retain exactly 49 helpers.
Fallback and non-direct KASAN Rust objects define none of the entries.
Their C objects retain all 15 complete implementations and define no package
helpers.
C-only has no Rust object and retains all 15 complete C implementations with
no package helpers.
The 13 Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

KASAN and KASAN Native package objects rebuild under the normal 2048-byte frame
limit without ``KCFLAGS=-Wno-error=frame-larger-than``.
Seven KASAN fallback objects and eight KASAN Native objects, including the
Native KUnit object, match the final image link objects byte for byte.
Full KASAN image links use the compatibility override only because unrelated
existing tree code has larger stack frames.

The eight final ``vmlinux.symvers`` files and eight ``Module.symvers`` files
contain exactly one GPL export, ``put_pid_ns``.
They contain none of the other 14 entries, 49 helpers, or KUnit controls.
Six external-module probes run in each of Native, Fallback, and Production.
A GPL probe resolves ``put_pid_ns``.
Modpost rejects the proprietary GPL-only probe for ``put_pid_ns``.
Both licenses receive undefined-symbol errors for the 14 unexported entries
and for the representative helper probe.
Modpost reports 10 of the 14 unresolved entries and suppresses four because
the warning limit is reached.
The probe objects contain all 14 unresolved package symbols.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 1193 instructions.
* Fallback C: 600 instructions.
* C-only C: 644 instructions.
* KASAN C: 1442 instructions.
* KASAN Native Rust: 1605 instructions.
* KCSAN Rust: 1193 instructions.
* PREEMPT_RT Rust: 1193 instructions.
* Production Rust: 562 instructions.

Static validation evidence
--------------------------

The final-source ``LLVM=1 W=1`` builds compile the Rust tree without a warning
or error.
Complete Rustdoc passes without a warning or error.
Focused Sphinx reports only the existing unknown
``../process/kernel-docs`` document.
Native focused Clippy for the stable Rust source and complete Production
Rust-tree Clippy pass without a warning.
Focused package Rustfmt passes after the final Rust edit.
The final-source KUnit trees and adjacent tree rebuild after the fallback
``noinline`` change.
Changed-hunk ``clang-format`` and direct checks on the new C header and KUnit
source pass.
The complete patch passes strict checkpatch with 0 errors, 0 warnings, and
0 checks after the documented ``FILE_PATH_CHANGES``, ``DEPRECATED_API``, and
``OPEN_ENDED_LINE`` migration exceptions are ignored.
``git diff --check`` passes on the complete patch.

Seven negative gate records are rejected with the intended failure.
They cover a wrong export class, a wrong helper prefix, helper count 48, a
missing Fallback C definition, a Fallback Rust definition, a missing Native
Rust definition, and malformed JSON.
The valid record passes configuration coverage, symbol ownership, helper
count, export class, KUnit isolation, all eight build directories, all eight
W=1 build logs, maintained paths, and the boundary inventory.
Before commit, the strict gate rejects only the unresolved package commit and
the intentionally open Stage G stage record.
After commit, the strict gate can reject only the pending Stage G gate.

The focused, fallback, adjacent, startup, ABI, object, and strict-frame
evidence all use final build trees from the frozen source.
The preserved failure logs cover the earlier stale task-lifecycle defect, the
unrelated combined-adjacent vfsmount counter interference, initial probe
compile errors, and negative record variants rejected before symbol audit.
None of those failures remains in a selected package path.

Risk: A creation defect can publish a namespace before its cache, common
header, sysctls, references, or work callback are ready. It can skip the PID
limit, leak a ucount, parent reference, or user-namespace reference, or fail
to unwind in reverse order. A destruction defect can remove or release a
namespace too early, free it before one RCU grace period, or stop the parent
chain at the wrong reference count. A reaping defect can send a duplicate kill,
release a lock in the wrong order, miss a zombie, wake before the final PID
releases, or preserve the wrong exit code. A visibility or installation defect
can return an unreferenced namespace, select an invisible parent, skip one
capability check, permit escape from the active namespace, or replace the
proxy reference in the wrong order.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, or export class changes.
* A PID namespace, namespace-proxy, common namespace, IDR, RCU, work, task,
  signal, ucount, or user-namespace layout changes.
* Old adapter closure or a proc namespace descriptor changes.
* The fallback static-symbol audit attributes change.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object, static,
  or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, reference,
lock, cache, callback, or signal primitive without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all 15 entries, preserve the
single GPL export and 14 unexported entries, the 49 helpers and
documented KUnit isolation form the complete new C boundary, Fallback,
non-direct KASAN, and C-only keep complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, startup, documentation, lint,
and gate checks pass.
