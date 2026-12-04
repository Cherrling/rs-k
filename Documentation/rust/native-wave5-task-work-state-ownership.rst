.. SPDX-License-Identifier: GPL-2.0

Wave 5 task work state ownership
================================

Scope
-----

This package moves the remaining inline task-work state entry points to native
Rust. It completes Rust ownership of every public task-work entry in the
native configuration.

The package contains three new direct production entries:

* ``init_task_work()``
* ``task_work_pending()``
* ``exit_task_work()``

Rust also retains the five previously migrated enqueue, cancellation, and
drain entries.

Entry ownership
---------------

Rust owns callback initialization, pending-state inspection, and exit-time
dispatch. C callers enter Rust directly. There is no C forwarding wrapper.

``init_task_work()`` writes the callback function into the shared callback
layout. ``task_work_pending()`` reads the task work-list head with the existing
one-copy atomic read helper. ``exit_task_work()`` preserves the original
interface behavior. It ignores its task argument and drains the current task.
It does not drain the task named by the argument.

The three entries use ordinary exports because they replace caller-facing
inline functions. The five existing queue entries remain unexported. All eight
native production entries are defined directly by Rust.

Retained boundary
-----------------

``rust/kernel/task_work.rs`` owns all eight production entry bodies and every
queue, cancellation, exit, and reentrant-drain decision.

``include/linux/task-work-rust.h`` and ``kernel/task_work.c`` retain only these
shared layout, locking, notification, scheduler, and diagnostic primitives:

* The task work-list head, callback links, callback function, and exit
  sentinel.

* Task field access, the task PI lock, and task exit state.

* One-copy atomic reads and compare-exchanges.

* Notification flags, IRQ work, invalid-mode and invalid-NMI diagnostics.

* KASAN auxiliary-stack recording and scheduler progress.

These helpers do not initialize a callback, classify pending state, or choose
the task work list to drain at exit.

Native builds exclude the three C inline bodies through
``CONFIG_RUST_TASK_WORK``. A Rust-enabled fallback build keeps
``CONFIG_RUST_TASK_WORK=n`` and uses the complete C implementation. C-only
builds retain the same implementation.

Failure behavior
----------------

``task_work_test_state_entrypoints`` initializes and invokes a callback,
checks empty and populated pending state, and verifies that
``exit_task_work(current)`` drains the current queue.

The existing focused cases retain LIFO ordering, exact-pointer, function, and
predicate cancellation, notification flags, reentrant addition, exit-sentinel
sealing, and four-worker enqueue and cancellation stress.

The exit sentinel remains the permanent rejection state after an exiting
task's final empty drain. Reentrant callbacks continue to run until the
currently published lists and all newly added lists are empty.

Validation gate
---------------

The package must pass these checks:

* Native debug, Rust fallback debug, C-only debug, KASAN debug, and
  PREEMPT_RT with lockdep.
* SMP1 and SMP4 boots for every configuration.
* Seven native focused cases and five fallback and C-only focused cases.
* Native SMP4 adjacent reference, callback, completion, RCU wait, and wait
  queue suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly review and C helper delta review.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The ten production boots passed 62 focused cases. Native, KASAN, and RT with
lockdep passed seven cases at SMP1 and SMP4. Fallback and C-only passed five
cases at SMP1 and SMP4. No log contains a KASAN report, lockdep complaint,
``BUG``, warning, Oops, RCU stall, or panic.

Native SMP4 adjacent suites passed 54 cases:

* ``kref`` 4 and ``lockref`` 6.
* ``closure`` 12.
* ``completion`` 6 and ``rcuwait`` 8.
* ``waitqueue`` 18.

Native, KASAN, and RT ``rust/kernel.o`` objects define all eight task-work
entries. Their ``kernel/task_work.o`` objects define none. Fallback and C-only
``kernel/task_work.o`` objects define the five out-of-line entries and compile
the three state entries inline.

``Module.symvers`` records ``init_task_work``, ``task_work_pending``, and
``exit_task_work`` as ``EXPORT_SYMBOL`` in native-like configurations. None of
the eight entries appears in a generated Rust GPL export header. A non-GPL
native module resolves all three new ordinary exports. Fallback and C-only
modules compile the inline initialization and pending operations.

Disassembly confirms a direct callback-function store in
``init_task_work()``, direct task-head observation in
``task_work_pending()``, and current-task selection before the Rust drain in
``exit_task_work()``. The C helper set is unchanged.

The KASAN build emits one existing objtool noreturn warning for
``rust_maple_tree_store_complex()``. It is outside the task-work delta.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* The task work-list, callback, notification-mode, or exit-sentinel layout
  changes.

* Task field access or the task PI lock requires a different synchronization
  contract.

* The ``exit_task_work()`` interface starts to use its task argument.

* Rust stops defining one of the eight task-work entries.

* A C helper starts to select a queue, cancellation match, exit order, or
  callback initialization.

* A fallback object starts to use a native Rust task-work symbol.

* The ordinary or unexported symbol classes change.

* Another architecture or debug configuration passes the complete validation
  gate.
