.. SPDX-License-Identifier: GPL-2.0

Native child wait and reap state
================================

Scope
-----

This package moves child-wait orchestration into native Rust. It is the third
production package in Stage I of Wave 6.

The package adds ``CONFIG_RUST_WAIT_CHILD_STATE`` as a Rust suboption. The
option depends on the native executable-loader package. It defaults to
enabled. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``kernel_waitid_prepare()``.
* ``kernel_waitid()``.
* ``kernel_wait4()``.
* ``kernel_wait()``.
* ``__do_wait()``.
* ``pid_child_should_wake()``.

The waitid and wait4 syscall paths enter the Rust request entries. Kernel
callers enter the Rust PID wait entry. The shared child-wake callback enters
the Rust predicate directly. Rust directly calls its search body.

Rust ownership
--------------

Rust owns these production decisions:

* Wait option validation.
* PID, process-group, and pidfd selector validation.
* PID reference acquisition and release.
* Child and ptracee eligibility.
* Clone and exit-signal admission.
* Known-PID and complete-list search selection.
* Thread-group and ``__WNOTHREAD`` traversal.
* Task-list lock acquisition and release order.
* Zombie, stopped, and continued transition selection.
* Waitqueue insertion and removal.
* Interruptible state and scheduling retry.
* Signal-pending interruption.
* Wait result publication and ``EAGAIN`` conversion.
* Final PID reference release.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The task, PID, signal, waitqueue, wait option, wait information, and
  resource-usage layouts.
* Task-list read locking.
* Child and ptracee list traversal through the existing list layout.
* Task exit state, ptrace relationship, parent, and thread-group queries.
* Zombie reaping.
* Stopped and continued notification transitions.
* Task state, parent notification, resource accounting, and task release.
* Waitqueue callback registration and removal.
* Scheduler state and scheduling primitives.
* PID lookup and reference operations.
* User status copying.
* Wait tracepoint emission.
* The complete C fallback.

The package uses 41 narrow C helpers. Each helper maps one layout query,
field update, list traversal, lock, waitqueue, scheduler, transition,
accounting, PID, user-copy, or trace operation.

State behavior
--------------

Waitid preparation first rejects unknown option bits and requests without an
exit, stop, or continue event. Rust validates the selector, acquires the
selected PID reference, and converts a nonblocking pidfd to ``WNOHANG``.

Wait4 rejects unknown option bits and the minimum PID value. Negative PIDs
select a process group. Zero selects the current process group. A positive
PID selects one task. Rust then performs the common wait search.

The common search starts with ``ECHILD`` as the initial no-match result. If a
requested PID has no task in the selected PID type, Rust reports the result
without taking the task-list lock. Otherwise, Rust takes the original
task-list read lock.

A known PID request checks the thread-group leader and then a traced leader.
A general request walks ordinary children and tracees for each thread-group
member. ``__WNOTHREAD`` limits the search to the caller. The clone,
``__WALL``, ptrace-parent, exit-signal, and PID-type rules select eligible
tasks.

Zombie reaping runs before stopped and continued observation. The selected
transition reports task-list unlock responsibility through its result. Rust
returns the task PID on a match and otherwise continues the search.

If no task matches and ``WNOHANG`` is clear, the search reports
``ERESTARTSYS`` to request a waitqueue sleep. Rust registers the original
child-wait callback, sets an interruptible and freezable state, and schedules
until a match, signal, or injected failure ends the loop. Every loop exit
restores the running state and removes the queue entry.

The child-wake callback first applies the PID selector. For
``__WNOTHREAD``, it also requires the waiting task to be the child's parent.
Rust answers the callback directly and does not select or reap a child from
that callback.

Waitid converts a successful zero result to ``EAGAIN`` when the final
request options contain ``WNOHANG``. Wait4 publishes the task status only
after reaping succeeds. A failed user write changes the result to ``EFAULT``.
The kernel PID wait preserves its existing behavior and writes status only
when the reaped status is nonzero. Every path releases the acquired PID
reference.

Failure behavior
----------------

The test controls can inject failures at nine stages: preparation, wait
entry, search, zombie reap, stopped observation, continued observation, queue
setup, scheduling, and completion.

Failure injection occurs before the selected stage changes external state.
The native suite checks both the returned error and the failure count.
Focused requests verify injection at wait entry and queue setup. Four
concurrent workers create and wait for real user-mode children.

Focused tests
-------------

``CONFIG_WAIT_CHILD_STATE_KUNIT_TEST`` adds the ``wait_child_state`` suite.
The behavior cases run with the native Rust and C implementations.

The suite covers:

* Waitid option and selector rejection boundaries.
* Nonblocking and blocking wait4 completion.
* PID-specific kernel wait completion.
* Waitid result fields.
* Native failure and stage-accounting controls.
* Four concurrent child creation and wait workers.

Native configurations run six cases. Fallback and C-only configurations run
four behavior cases.

ABI behavior
------------

The six production entries remain unexported. The 41 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_WAIT_CHILD_STATE=n``.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A task, PID, signal, waitqueue, wait option, wait information, or resource
  layout changes.
* Wait option, selector, clone, ptrace, or exit-signal validation changes.
* Child, tracee, or thread-group search order changes.
* Task-list lock, waitqueue, scheduling, or signal-pending order changes.
* Zombie, stopped, or continued transition selection changes.
* Result publication, PID release, or user status copy behavior changes.
* A production or test symbol becomes exported.
* A helper starts selecting a transition or forwarding a production entry to
  C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, full MGLRU, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 76 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1 and six
  cases on SMP4.
* Fallback and C-only passed four behavior cases on SMP1 and four behavior
  cases on SMP4.
* Focused KCSAN runs used ``nohz=off``. No focused run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, lock dependency diagnosis, Oops, or
  unexpected panic.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
  with KUnit disabled and no initramfs.
* Native images define all six entries in ``rust/kernel.o``. Native
  ``kernel/exit.o`` defines the 41 helpers and directly relocates to the Rust
  entries.
* ``kernel/umh.o`` directly relocates to the Rust PID wait entry.
  ``io_uring/waitid.o`` directly relocates to the Rust preparation and search
  entries.
* Fallback and C-only retain the original C wait path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``Module.symvers`` contains no package production, helper, test-control, or
  test-suite export. The Production image contains no package test control.
* Adjacent executable-transition, executable-loader, signal-delivery,
  ptrace, task-exit, signal-dequeue, and signal-retarget suites passed.
* A separate SMP1 and SMP4 io_uring probe completed ``IORING_OP_WAITID`` and
  reported ``IO_URING_WAITID_PASS``.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and the Rust Sphinx target passed. Strict checkpatch
  reports zero errors, warnings, or checks. The Rust Sphinx target reports
  existing cross-document warnings outside this package.
