.. SPDX-License-Identifier: GPL-2.0

Wave 7 native signal control state
==================================

Scope
-----

This package closes signal action validation and replacement, blocked-mask
transitions, job-control pending state, group-stop accounting, pending-signal
flushing, ignored-handler state, ptrace option choices, and saved siginfo
replacement.
``CONFIG_RUST_SIGNAL_CONTROL_STATE`` depends on ``RUST``, the signal queue,
task-freezer, pending-recalculation, and retarget packages.
It selects direct Rust definitions for 18 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 18 production entries:

* ``task_set_jobctl_pending()``
* ``task_clear_jobctl_trapping()``
* ``task_clear_jobctl_pending()``
* ``task_participate_group_stop()``
* ``task_join_group_stop()``
* ``flush_signals()``
* ``ignore_signals()``
* ``flush_signal_handlers()``
* ``kernel_sigaction()``
* ``do_sigaction()``
* ``__set_task_blocked()``
* ``set_current_blocked()``
* ``__set_current_blocked()``
* ``sigprocmask()``
* ``check_ptrace_options()``
* ``ptrace_setoptions()``
* ``ptrace_getsiginfo()``
* ``ptrace_setsiginfo()``

``flush_signals()``, ``kernel_sigaction()``, and ``sigprocmask()`` keep
ordinary exports. The other 15 entries remain unexported.
The original C export directives remain unconditional. In Native and
Production builds they export the direct Rust definitions. In Fallback,
non-direct KASAN, and C-only builds they export the complete C fallback
definitions.
No helper or KUnit symbol receives a module export.

Rust ownership
--------------

Rust owns signal-action admission, immutable-action rejection, flag
sanitisation, action snapshot and publication order, ignored-handler pending
queue cleanup, handler-reset order, blocked-mask change selection, blocked-mask
publication and retarget order, job-control mask validation and state order,
group-stop count and completion decisions, task-handler lock ownership,
wakeup and memory-barrier ordering, pending-queue flush order, pending-state
recalculation, ptrace option validation and replacement, saved-siginfo
visibility, error returns, and completion order.
The production path records only entry, progress, rollback, and completion
stage markers.
The compiler removes the retained KUnit controls and observation branches
from Production builds.

C retains the randomized task, signal, signal-handler, signal-action,
signal-set, pending-queue, kernel-siginfo, and ptrace-state layouts.
C also retains signal-handler spin locks, signal-set construction and
membership, pending-queue flush primitives, signal classification, handler
comparison, thread-list traversal and membership, task-exit and fatal-signal
checks, signal-flag publication, architecture signal ABI, capability and
seccomp queries, siginfo copy, and complete fallback bodies.
No public C entry forwards one of the 18 selected entries to Rust.

Signal actions
--------------

``kernel_sigaction()`` acquires the current task's signal-handler lock.
Rust publishes the requested handler and, for the retained ignored-handler
value, removes matching shared and local pending entries.
Rust recalculates pending state before it releases the lock.

``do_sigaction()`` rejects an invalid signal number and rejects a requested
action for a kernel-only signal.
Rust then acquires the current task's signal-handler lock.
An immutable action returns ``-EINVAL`` before Rust changes the action.
Rust snapshots the old action when requested and keeps only user-visible flag
bits in the input and output actions.
The retained architecture callback adjusts compatibility actions before Rust
removes unmaskable signals from the input action mask.

Rust records whether the old handler was ignored, replaces the complete action
in one publication, and checks the resulting handler policy.
An ignored result removes that signal from the shared queue and from every
thread in the signal group.
A transition away from ignored state calls the retained POSIX timer
un-ignore operation.
Rust releases the lock after all cleanup and returns success.

``ignore_signals()`` publishes the retained ignored handler for every action
entry.
Rust then calls the direct ``flush_signals()`` entry.

``flush_signal_handlers()`` walks the action table in reverse.
It restores the default handler when forced or when the current handler is not
the retained ignored handler.
For every action, Rust clears flags, clears the optional architecture restorer,
and empties the action mask in the original order.

Blocked masks
-------------

``set_current_blocked()`` removes ``SIGKILL`` and ``SIGSTOP`` from the supplied
mask before calling ``__set_current_blocked()``.

``__set_current_blocked()`` returns immediately when the new mask equals the
current mask.
Otherwise Rust acquires the signal-handler lock, calls ``__set_task_blocked()``,
and releases the lock.
The comparison and publication never take the lock together, which preserves
the current-task-only lockless comparison contract.

``__set_task_blocked()`` reads pending state and thread-group membership under
the caller's signal-handler lock.
When the task has a pending signal in a non-empty thread group, Rust builds
the set of newly blocked signals from the new mask and the current blocked
mask.
Rust retargets shared pending signals before it publishes the replacement
mask.
It recalculates pending state after the publication.

``sigprocmask()`` copies the old mask locklessly when requested.
Rust constructs a block, unblock, or replace mask from the current mask and
the supplied set.
An invalid operation returns ``-EINVAL`` before Rust changes task state.
A valid operation enters ``__set_current_blocked()`` and returns success.

Job control and group stop
--------------------------

``task_set_jobctl_pending()`` checks the retained job-control allow-list and
trapping-bit invariant.
Rust returns ``false`` without changing job-control state when a fatal signal
is pending or the task is exiting.
Rust clears the stop-signal field when a new stop signal is supplied and
publishes all requested bits.

``task_clear_jobctl_trapping()`` clears a set trapping bit, emits the retained
memory barrier, and wakes its waiter.
The entry completes without a wakeup when the trapping bit is clear.

``task_clear_jobctl_pending()`` clears the requested mask under the
signal-handler lock.
Clearing ``JOBCTL_STOP_PENDING`` also clears the consume and dequeued stop bits.
When no pending or trapping state remains, Rust calls
``task_clear_jobctl_trapping()``.

``task_participate_group_stop()`` warns when a participant arrives without a
pending stop, clears that pending state, and returns when the participant did
not consume a stop reference.
For a consumer, Rust warns on a zero count, decrements a non-zero count, and
sets the stopped flag only when the count reaches zero and the stopped flag was
clear.
That transition returns ``true`` for parent notification.

``task_join_group_stop()`` inspects the forking task's stop signal and signal
state.
Rust increments an active group-stop count and adds the consume bit, or returns
when neither an active count nor a completed stop exists.
Otherwise it installs the pending stop state on the new task.

Pending signal flush
--------------------

``flush_signals()`` acquires the task's signal-handler lock.
Rust clears the task's pending-signal thread flag, flushes the local pending
queue, flushes the shared pending queue, and releases the lock in that order.

The local queue operation flushes and clears the queue under the same lock.
The shared queue operation preserves the signal-group lifecycle because the
task signal pointer remains live for the complete locked operation.

Ptrace request state
--------------------

``check_ptrace_options()`` rejects bits outside the retained ptrace option
mask.
For ``PTRACE_O_SUSPEND_SECCOMP``, Rust requires both checkpoint-restore and
seccomp support, current ``CAP_SYS_ADMIN`` capability, and a disabled seccomp
mode with no already-suspended ptrace state.
Invalid configuration returns ``-EINVAL``, rejected authority and state return
``-EPERM``, and a valid request returns zero.

``ptrace_setoptions()`` validates the complete request through
``check_ptrace_options()``.
After validation, Rust clears all retained ptrace option bits in one update,
inserts all requested bits, and publishes one complete field value.
An invalid request leaves the child blob unchanged.

``ptrace_getsiginfo()`` and ``ptrace_setsiginfo()`` acquire the child's
signal-handler lock through the retained race-safe lock operation.
An absent signal handler returns ``-ESRCH`` before Rust accesses the saved
pointer.
For a present handler, an absent saved pointer returns ``-EINVAL``.
Rust copies the saved information in the requested direction, releases the
lock, and returns zero.

Adjacent direct entries
-----------------------

The package removes these earlier C forwarding helpers:

* ``rust_helper_complete_signal_clear_jobctl()`` was removed from
  ``rust/helpers/complete_signal.c``.
* ``rust_helper_prepare_signal_clear_stop_pending()`` was removed from
  ``rust/helpers/prepare_signal.c``.
* ``rust_helper_ptrace_participate_group_stop()`` and
  ``rust_helper_ptrace_check_options()`` were removed from
  ``include/linux/ptrace-stop-continue-rust.h``.
* ``rust_helper_signal_exit_participate_group_stop()`` was removed from
  ``include/linux/signal-exit-rust.h``.

The previously migrated complete-signal, prepare-signal, signal-exit, and
ptrace-stop-continue modules now call the selected Rust entries directly.
The direct signal-queue, task-freezer, pending-recalculation, and retarget
entries are shared Rust dependencies of this package.
Those calls are direct Rust-to-Rust dependencies and do not add C entry
adapters.

Retained C helpers and fallback
-------------------------------

The package adds 31 narrow helpers under the
``rust_helper_signal_control_`` prefix.
Twenty-eight helpers live in ``rust/helpers/signal_control.c`` and the header
``include/linux/signal-control-state-rust.h`` declares the complete boundary.
The other three helpers live beside the retained C operations in
``kernel/signal.c``:

* ``rust_helper_signal_control_sig_handler_ignored()`` preserves ignored
  handler classification.
* ``rust_helper_signal_control_flush_sigqueue_mask()`` preserves locked queue
  removal.
* ``rust_helper_signal_control_posix_unignore()`` preserves conditional POSIX
  timer state.

The 28 shared helpers cover:

* Job-control allow-list checks, the memory barrier, trapping wakeup, and
  one-shot invariant diagnostics.
* Signal stop-flag publication.
* Current and target signal-handler locks, matching releases, and the
  race-safe child lock.
* Pending thread-flag clearing.
* Signal classification, handler comparison, ignored and default handlers,
  signal-set construction and operations, and architecture restorer clearing.
* Thread-list first and next traversal, thread-group emptiness, seccomp mode
  lookup, and siginfo copy.

No helper selects action admission, validation, snapshots, replacements,
blocked-mask selection and publication, retarget order, job-control transitions,
group-stop decisions, queue-flush order, ptrace validation, saved-pointer
policy, or completion order.
The 31 helpers are absent from Fallback, non-direct KASAN, and C-only builds.
All 31 production helpers, the package test controls, and the package KUnit
symbols remain unexported through the shared Rust unexported-symbol list.

Fallback and non-direct KASAN keep complete C implementations of all 18
entries.
C-only keeps the same complete implementations and builds no Rust object.
The fallback bodies live in ``kernel/signal.c`` and ``kernel/ptrace.c``.
The originally static ``task_participate_group_stop()`` and
``__set_task_blocked()`` fallback bodies retain explicit ``noinline``
attributes.
The originally static ptrace fallback bodies likewise retain explicit
``noinline`` attributes.
These attributes keep auditable direct C fallback symbols for ownership and
disassembly checks without changing fallback behavior.

The C scope guards select complete fallback bodies only when
``CONFIG_RUST_SIGNAL_CONTROL_STATE`` is disabled.
C retains the unconditional ordinary export directives beside those guards.

KUnit, failure, and isolation
-----------------------------

The package adds 10 KUnit cases in
``lib/tests/signal_control_state_kunit.c``.
Six common cases cover signal actions and masks, handlers and pending state,
job-control and group-stop state, ptrace options and saved siginfo, four
concurrent workers, and repeated transitions.
The four native-only cases cover direct entry completion, the complete
18-entry by two-stage failure matrix, representative rollback, and stage
ordering.

Rust adds nine focused KUnit controls with the prefix
``rust_signal_control_test_``.
These controls live outside the 31 production helpers and are absent from
Production, Fallback, and C-only builds.
The KUnit object is ``lib/tests/signal_control_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The failure matrix arms entry and progress failures for each of the 18
entries.
Each call must consume the failure, record rollback, record no completion, and
return before it dereferences an unusable argument or changes live signal
state.
Stage ordering observes entry, progress, and completion for all 18 entries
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

Temporary Fallback, C-only, and non-direct KASAN fallback configurations passed
the six common cases at SMP1 and SMP4.
The six starts selected 36 cases.
Every case passed without a failure, skip, or runtime diagnostic.
The final Fallback, C-only, and KASAN images restore KUnit to disabled.

An adjacent Native tree enables 39 related KUnit suites and disables unrelated
migration suites.
Seventeen targeted SMP4 starts and ten categorized SMP4 starts select all 39
unique suites and 183 unique cases.
The matrix covers signal control, queue, dequeue, send, delivery, task-freezer,
pending-recalculation, retarget, prepare, complete, exit, wake selection and
wake state, ptrace stop/continue, thread lifecycle, PID namespaces, and related
task, namespace, mount, and exit suites.
Every unique selected case passed without a failure, skip, or runtime
diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1`` and report no compiler warning or
error.
The final images are Native ``#13``, Fallback ``#10``, C-only ``#10``,
KASAN ``#11``, KASAN Native ``#12``, KCSAN ``#11``, PREEMPT_RT ``#9``, and
Production ``#9``.
Each image runs at SMP1 and SMP4 without KUnit auto-run.
Every one of the 16 starts reaches only the expected missing-root-filesystem
panic.
No command line contains ``kunit.autorun`` in those startup checks.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.
KCSAN startup uses ``nohz=off``.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 18 entries.
Their C objects define none of the entries and retain exactly 31 helpers.
Fallback, non-direct KASAN, and C-only Rust objects define none of the entries.
Their C objects retain all 18 complete implementations and define no package
helpers.
C-only has no Rust object and retains all 18 complete C implementations with
no package helpers.
The nine Rust KUnit controls and the KUnit object occur only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.

KASAN fallback rebuilds four package objects and KASAN Native rebuilds five,
including the KUnit object, under the normal 2048-byte frame limit.
Every object matches the final image link object byte for byte.
Full KASAN image links use the compatibility override only because unrelated
existing tree code has larger stack frames.

The eight final ``vmlinux.symvers`` files and eight ``Module.symvers`` files
contain exactly three ordinary exports:
``flush_signals``, ``kernel_sigaction``, and ``sigprocmask``.
They contain none of the other 15 entries, 31 helpers, or KUnit controls.
Six external-module probes run in each of Native, Fallback, and Production.
The GPL and proprietary ordinary-entry probes resolve all three public
entries.
Both licenses receive undefined-symbol errors for the 15 unexported entries
and for the representative helper probe.
Modpost reports 10 of the 15 unresolved entries and suppresses five because
the warning limit is reached.
The probe objects contain all 15 unresolved package symbols.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The instruction totals are:

* Native Rust: 1188 instructions.
* Fallback C: 757 instructions.
* C-only C: 881 instructions.
* KASAN C: 1761 instructions.
* KASAN Native Rust: 1733 instructions.
* KCSAN Rust: 1188 instructions.
* PREEMPT_RT Rust: 1188 instructions.
* Production Rust: 730 instructions.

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
They cover a wrong export class, a wrong helper prefix, helper count 30, a
missing Fallback C definition, a Fallback Rust definition, a missing Native
Rust definition, and malformed JSON.
The valid record passes configuration coverage, symbol ownership, helper
count, export class, KUnit isolation, all eight build directories, all eight
W=1 build logs, maintained paths, and the boundary inventory.
Before commit, the strict gate rejects only the unresolved package commit and
the intentionally open Stage G stage record.
After commit, the strict gate can reject only the pending Stage G gate.

Risk: An action defect can expose unsupported flags, accept an immutable
handler change, publish before the compatibility callback, remove a signal
from the wrong queue, skip a thread, or restore the old mask after publication.
A blocked-mask defect can omit a newly blocked signal retarget, use the wrong
previous mask, publish before retargeting, or publish an unmaskable signal.
A job-control defect can accept an invalid mask, change an exiting task,
retain a stale stop signal, lose consume state, emit an early completion
notification, clear trapping too early, or miss a wakeup.
A ptrace defect can accept an unknown option, skip a capability or seccomp
condition, combine old and new option bits, read after a failed child lock,
skip the lock on saved information, or return after changing the child state.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, or export class changes.
* A task, signal, signal-handler, signal-action, signal-set, pending-queue,
  kernel-siginfo, or ptrace-state layout changes.
* An old adapter, direct Rust dependency, or C fallback static-symbol audit
  changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object, static,
  or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, lock, queue,
signal-set, handler-classification, architecture ABI, capability, seccomp,
siginfo, or fallback primitive without an opaque projection or unguarded
shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 18 entries, preserve three ordinary exports
and 15 unexported entries, the 31 helpers and documented KUnit isolation form
the complete new C boundary, Fallback, non-direct KASAN, and C-only keep
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, startup, documentation, lint, and gate checks pass.
