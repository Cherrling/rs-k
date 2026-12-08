.. SPDX-License-Identifier: GPL-2.0

Native pidfd operation state
============================

Scope
-----

This package moves pidfd operation policy into native Rust. It is the fourth
production package in Stage I of Wave 6.

The package adds ``CONFIG_RUST_PIDFD_OPERATION_STATE`` as a Rust suboption.
The option depends on the native child-wait package. It defaults to enabled.
The complete C implementation remains available when the option is disabled
or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``pidfd_pid()``.
* ``pidfd_prepare()``.
* ``pidfd_get_pid()``.
* ``pidfd_get_task()``.
* ``pidfd_create()``.
* ``pidfd_open()``.
* ``pidfd_poll()``.
* ``pidfd_send_signal()``.
* ``do_notify_pidfd()``.

The pidfs file operations enter the Rust poll entry. The pidfd open and signal
syscalls enter the Rust open and signal entries. Kernel callers enter the
Rust identification, preparation, lookup, and notification entries.

Rust ownership
--------------

Rust owns these production decisions:

* Pidfd file identification and error conversion.
* PID reference acquisition and release.
* Task reference acquisition and release.
* Descriptor reservation, file publication, installation, and rollback.
* Stale pidfd admission used by clone and descriptor-passing callers.
* Thread and process selector validation.
* Pidfd-open flag and PID validation.
* Thread-group leader and individual-thread selection.
* Pidfd signal scope validation.
* Pidfd namespace ancestry admission.
* User signal-information validation and reserved-code rejection.
* Signal dispatch order and result conversion.
* Poll readiness from task exit state and delayed leader state.
* Exit notification admission and wake selection.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The file, fd, pid, task, signal-information, namespace, and pidfs layouts.
* Descriptor lookup, reservation, installation, and release.
* Pidfs file allocation and file-operation tables.
* PID and task reference operations.
* Pidfs waitqueue locking.
* RCU read sections, poll-wait registration, and wake operations.
* Task exit-state and delayed-group-leader queries.
* PID namespace ancestor access.
* User and compat signal-information copying.
* Signal permission checks and signal delivery.
* The complete C fallback.

The package uses 39 narrow C helpers. Each helper maps one layout query,
reference operation, descriptor operation, lock, RCU section, waitqueue
operation, user-copy operation, namespace query, or signal operation.

State behavior
--------------

Pidfd identification accepts only the pidfs file-operation table. Other files
return ``EBADF``. A valid file returns the PID stored in the pidfs inode.

Preparation first rejects a reaped task with ``ESRCH``. If the caller did not
pass ``PIDFD_STALE``, Rust takes the pidfs waitqueue lock and checks both the
individual PID linkage and the thread-group linkage. A non-leader PID without
``PIDFD_THREAD`` returns ``ENOENT``. Rust releases the lock before descriptor
reservation.

Descriptor creation reserves a close-on-exec descriptor before file
allocation. Rust publishes the result file only after allocation succeeds. A
file-allocation failure releases the descriptor. An installation failure
releases both the file and descriptor. The output file pointer remains
unchanged on failure.

Pidfd open accepts only ``PIDFD_NONBLOCK`` and ``PIDFD_THREAD``. It rejects
non-positive PIDs and unknown flags. Rust acquires a PID reference, creates
the pidfd, and releases the lookup reference on every result path.

Pidfd lookup takes a descriptor reference, identifies the pidfs file, acquires
a PID reference, and publishes the file flags. Invalid descriptors return
``EBADF``. Pidfd task lookup uses the special self-thread and self-thread-group
selectors before descriptor lookup. An ordinary pidfd selects the
thread-group leader, and a reached task publishes the file flags.

Pidfd signal dispatch accepts no more than one thread, thread-group, or
process-group scope flag. Rust selects the scope requested by the caller. It
also permits the special self descriptors. An ordinary pidfd selects the
task ID for a thread pidfd and the thread-group ID for a process pidfd.

An ordinary pidfd must belong to the active PID namespace or one of its
descendants. User signal information must name the requested signal.
Non-self callers cannot use a reserved kernel signal code. Signal delivery
runs through the original process-group or PID-type primitive. Every failure
releases the held file or PID reference.

Poll registers the pidfs waitqueue before inspection. Under RCU, a missing
task reports input readiness and ``EPOLLHUP``. An exited task reports input
readiness unless it is a delayed thread-group leader. Other states report no
readiness.

Exit notification warns if the task has not entered the exit state. It then
wakes the process waitqueue with the input key.

Failure behavior
----------------

The test controls can inject failures at fourteen stages: validation, lookup,
preparation locking, descriptor reservation, file allocation, installation,
PID lookup, task lookup, signal lookup, signal information, signal dispatch,
poll, notification, and completion.

Failure injection occurs before the selected stage changes external state.
The native suite checks every simulated return and the failure count. It also
drives real rollback paths for PID and task lookup, preparation locking,
descriptor reservation, file allocation, descriptor installation, pidfd
signal lookup, signal information, signal dispatch, and poll. Successful
pidfd creation after allocation and installation failures verifies that no
descriptor or file remains reserved.

Focused tests
-------------

``CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST`` adds the
``pidfd_operation_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Pidfd creation, identification, PID lookup, and task lookup.
* Self-thread and self-thread-group task selectors.
* Nonblocking and individual-thread pidfd flags.
* Invalid PID and flag rejection.
* Null-signal dispatch and invalid signal or scope rejection.
* Poll-before-exit, exit notification, poll-after-exit, and hangup state.
* Native failure controls and real resource rollback.
* Four concurrent workers that complete 128 open, lookup, poll, and close
  cycles.

Native configurations run seven cases. Fallback and C-only configurations
run six behavior cases.

ABI behavior
------------

The nine production entries remain unexported. The 39 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_PIDFD_OPERATION_STATE=n``.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A file, fd, pid, task, signal-information, namespace, or pidfs layout
  changes.
* Descriptor reservation, installation, or rollback changes.
* PIDFD open or signal scope rules change.
* PID namespace ancestry or signal permission rules change.
* User and compat signal-information copying changes.
* Waitqueue, RCU, poll, or exit notification order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a scope, validating a request, or forwarding a
  production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 94 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed seven cases on SMP1 and
  seven cases on SMP4.
* Fallback and C-only passed six behavior cases on SMP1 and six behavior
  cases on SMP4.
* Focused KCSAN runs used ``nohz=off``. No focused run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, lock dependency diagnosis, Oops, or
  unexpected panic.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled and no initramfs.
* Native ``rust/kernel.o`` defines all nine production entries. Native C
  objects define the 39 helpers and directly relocate to the Rust entries.
* Native pidfs file operations directly reference the Rust poll entry.
  Pidfd open, signal, identification, notification, and lookup callers
  directly reference the Rust entries.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``Module.symvers`` contains no package production, helper, test-control, or
  test-suite export. The Production image contains no package test control.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and strict checkpatch passed. The Rust Sphinx target
  passed with two existing warnings outside this package.
