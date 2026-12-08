.. SPDX-License-Identifier: GPL-2.0

Native kernel clone state
=========================

Scope
-----

This package moves process-clone orchestration into native Rust. It is the
first production package in Stage I of Wave 6.

The package adds ``CONFIG_RUST_KERNEL_CLONE_STATE`` as a Rust suboption. The
option depends on the native task-fork control and publication packages. It
defaults to enabled. The complete C implementation remains available when the
option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``kernel_clone()``.
* ``clone3_args_valid()``.

The ``sys_clone3()`` caller enters the Rust validation body directly. All
legacy clone, clone3, kernel-thread, and user-mode-thread callers enter the
Rust task-creation body directly.

Rust ownership
--------------

Rust owns these production decisions:

* Empty mount-namespace promotion to ``CLONE_NEWNS``.
* Legacy pidfd and parent-TID conflict rejection.
* Exit-signal validation.
* Ptrace event selection.
* Extensible clone flag validation.
* Clone3 stack normalization.
* Task-construction admission and invocation order.
* Fork tracepoint order.
* PID reference acquisition and namespace PID selection.
* Parent-TID publication.
* Vfork completion setup and wait order.
* Optional MGLRU address-space registration.
* New-task scheduler publication order.
* Fork and vfork-done ptrace notification order.
* Final PID reference release.
* Failure injection and test observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected production entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The ``kernel_clone_args``, task, PID, and completion layouts.
* Task construction, resource copying, and error-pointer production.
* User copying for the clone3 argument structure.
* User address checks and parent-TID writes.
* Signal validation.
* Ptrace state and event checks.
* Fork tracepoints and ptrace PID notifications.
* PID namespace conversion and PID reference operations.
* Task references, completions, and vfork wait mechanics.
* Task locking and MGLRU address-space registration.
* Scheduler publication and architecture stack direction.
* The complete C fallback.

The package uses 14 narrow C helpers. Each helper maps one layout query, user
copy, callback, trace, locking, completion, task, PID, scheduler, or
architecture operation.

State behavior
--------------

Clone entry first promotes ``CLONE_EMPTY_MNTNS`` to ``CLONE_NEWNS``. Rust
then rejects the legacy clone conflict where ``CLONE_PIDFD`` and
``CLONE_PARENT_SETTID`` use the same address. It rejects an invalid exit
signal before task construction.

Rust selects the ptrace event from the vfork, exit-signal, and untraced state.
It calls the existing task constructor with the selected event. Rust adds
latent entropy after every construction attempt, including a failed attempt.

After successful construction, Rust emits the fork tracepoint before the new
task can become visible to user space. It acquires a PID reference and
computes the PID in the caller's namespace. A parent-TID write keeps the
original best-effort behavior.

For ``CLONE_VFORK``, Rust initializes completion state and takes a task
reference. For a non-vfork clone that does not share a VM, Rust performs the
optional MGLRU address-space registration under the existing task lock.
Rust then publishes the task with ``wake_up_new_task()``.

Ptrace fork notification follows scheduler publication. A vfork clone waits
for child completion and emits the vfork-done event unless the wait was
interrupted. Rust releases the PID reference last and returns the namespace
PID.

Clone3 validation
-----------------

Rust rejects unknown clone3 flags, detached and signal bits, the combined
sighand and clear-sighand request, and a thread or parent request with an exit
signal.

Stack validation keeps the original asymmetric behavior. A null stack accepts
only a zero size. A nonzero stack requires a nonzero size and an accessible
range. On downward-growing architectures, Rust advances the stack to the top
of the range before task construction. On upward-growing architectures, the
stack remains at the base.

The clone3 user-copy path remains in C. It validates the extensible argument
size, PID namespace depth, tid pointers, exit-signal width, and cgroup field
before Rust receives the kernel argument structure.

Failure behavior
----------------

Validation failures return ``-EINVAL``. Task-construction failures preserve
the constructor error. The test controls can inject validation, construction,
trace, PID, parent-TID, vfork setup, MGLRU registration, publication, vfork
wait, and completion failures.

Failure injection stops before the simulated stage changes external state.
Native tests verify the validation count, construction error, later-stage
error, and failure accounting. Four workers exercise concurrent task creation
and final completion accounting.

Focused tests
-------------

``CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST`` adds the ``kernel_clone_state``
suite. The behavior cases run with the native Rust and C implementations.

The suite covers:

* Clone3 flag and stack rejection boundaries.
* Downward and upward stack normalization configurations.
* Exit-signal and parent-TID conflict rejection.
* Empty mount-namespace promotion.
* Real kernel-thread creation.
* Native failure-state transitions.
* Four concurrent task-creation workers.

Fallback and C-only configurations run four behavior cases. Native
configurations add the failure-state case.

ABI behavior
------------

The two production entries remain unexported. The 14 helpers, test-only
wrappers, Rust test controls, and KUnit suite also remain unexported. The
complete C implementation is selected by
``CONFIG_RUST_KERNEL_CLONE_STATE=n``.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The clone argument, task, PID, or completion layout changes.
* Clone flag promotion, conflict validation, or signal validation changes.
* Ptrace event selection or callback order changes.
* Clone3 stack validation or normalization changes.
* Task construction, entropy, trace, or scheduler publication order changes.
* PID reference or namespace PID behavior changes.
* Vfork setup, wait, or ptrace completion behavior changes.
* MGLRU registration or task locking changes.
* A production or test symbol becomes exported.
* A helper starts selecting a production path or forwarding a production
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-08.

* Native, Fallback, C-only, KASAN, KCSAN, full MGLRU, PREEMPT_RT with
  lockdep, and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 66 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1 and
  five cases on SMP4.
* Fallback and C-only passed four behavior cases on SMP1 and four behavior
  cases on SMP4.
* Two Native boots ran a real user-mode vfork probe after the focused suite.
  The parent observed the child state update, and the wait completed with exit
  status zero on SMP1 and SMP4.
* KASAN and lockdep reported no diagnostics. Focused KCSAN runs used
  ``nohz=off`` and reported no package diagnostics.
* The adjacent task-fork control, task-fork publication, and
  duplicate-task-structure suites passed 12 cases on SMP4. SMP1 passed 11
  cases with one expected concurrency skip.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
  with KUnit disabled.
* Native configurations define both entries in ``rust/kernel.o``.
* Native configurations retain 14 helpers in ``kernel/fork.o``. Fallback and
  C-only retain the original C entries and use no clone helper.
* ``Module.symvers`` contains no package production, helper, test-control, or
  test-suite export. The Production image contains no package test control.
* Disassembly shows direct calls from the fork callers to the Rust entries.
  The Rust task-creation body calls the retained construction, wakeup, and
  vfork-wait boundaries directly.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and the Rust Sphinx target passed. The Rust Sphinx
  target reports one existing cross-document warning. Strict checkpatch
  reports zero errors and zero checks. It reports the generic new-file
  MAINTAINERS prompt, and the required MAINTAINERS entries are present. The
  repository-wide ``rustfmtcheck`` target reports existing formatting
  differences in unrelated files. The modified Rust files pass Rustfmt.

The Production build without KUnit exposed existing references to test-only
failure hooks in the page allocator, page fault, page cache, CPU priority, and
scheduler load packages. The package conditionally removes those hooks when
their tests are disabled. Production behavior in those packages is unchanged.
