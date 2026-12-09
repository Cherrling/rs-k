.. SPDX-License-Identifier: GPL-2.0

Native seccomp filter state
===========================

Scope
-----

This package moves seccomp operation dispatch, filter installation, mode
transitions, and syscall-action selection into native Rust. It is the fifth
production package in Stage J of Wave 6.

The package adds ``CONFIG_RUST_SECCOMP_FILTER_STATE`` as a Rust suboption.
The option depends on seccomp filter support and the native keyring link
package. It defaults to enabled. The complete C implementation remains
available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__seccomp_permit_syscall()``.
* ``do_seccomp()``.
* ``prctl_get_seccomp()``.
* ``prctl_set_seccomp()``.

The seccomp syscall and prctl paths call these entries. Rust owns operation
and flag admission, strict and filter mode selection, filter input length and
privilege ordering, script path limits, thread-synchronization error
selection, filter publication order, mode assignment, action priority, errno
truncation, trace rechecking, and syscall skip decisions.

Rust ownership
--------------

Rust owns these production decisions:

* Operation selection and flags or user-argument admission.
* Legacy prctl mode conversion and strict-mode argument normalization.
* Strict-mode transition admission and architecture side-effect ordering.
* Filter flag combinations, listener requirements, and input copy order.
* Zero, oversized, unprivileged, and inaccessible filter results.
* The no-new-privileges or ``CAP_SYS_ADMIN`` admission result after length
  validation.
* Listener creation before thread synchronization and descriptor installation.
* Credential-guard and signal-handler lock acquisition order.
* Duplicate-listener, instruction-path, and thread-synchronization admission.
* Filter flag storage, chain attachment, publication, and mode assignment.
* Listener commit and failure cleanup.
* Suspended-seccomp, strict, filter, dead, and invalid mode decisions.
* Action classification, priority, errno cap, trap, trace, notification,
  log, allow, kill, and skip results.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Task, signal, credential, seccomp, filter, listener, and notification
  layouts.
* Signal-handler and credential-guard locks.
* Native and compat user copies for ``sock_fprog``.
* Current-task no-new-privileges and user-namespace capability queries.
* Filter allocation, reference initialization, classic BPF construction,
  action-cache preparation, and final release.
* BPF program execution and the syscall-entry read barrier.
* Syscall number, argument, instruction-pointer, architecture, and return
  register access.
* Strict-mode syscall tables and the ``disable_TSC()`` architecture side
  effect.
* Ptrace event delivery, signal delivery, core dump, audit, and process exit.
* Notification waits, descriptor operations, file release, and user copying.
* Thread-synchronization application after Rust admits it.
* Complete C fallback.

The package uses 42 narrow C helpers. Each helper exposes one layout access,
lock, user copy, capability query, allocation or release operation, BPF
operation, register access, callback, or architecture primitive.

Strict mode
-----------

Rust takes the current task's signal-handler lock and checks whether strict
mode may replace the current mode. On success, it calls a retained strict-mode
assignment helper. The helper applies ``disable_TSC()`` on architectures that
define ``TIF_NOTSC`` before it publishes ``SECCOMP_MODE_STRICT``.

The focused test checks the strict mode and the ``TIF_NOTSC`` thread flag. The
userspace action probe also verifies that strict mode rejects ``getpid()``
with ``SIGKILL``.

Filter preparation
------------------

Rust orders filter preparation before it takes the credential guard or signal
lock:

1. C copies a native or compat ``sock_fprog`` from userspace.
2. Rust rejects zero and oversized instruction counts with ``EINVAL``.
3. C queries no-new-privileges and user-namespace capability state.
4. Rust rejects denied admission with ``EACCES``.
5. C constructs the classic BPF program and initializes the filter object.

An inaccessible input fails at the copy step with ``EFAULT``. A valid length
with denied privilege fails with ``EACCES`` after the length check. The C
fallback applies the same order in its complete implementation.

Filter installation
-------------------

Rust rejects flags outside the supported mask and rejects the ambiguous
``TSYNC`` plus ``NEW_LISTENER`` combination unless ``TSYNC_ESRCH`` is set.
``WAIT_KILLABLE_RECV`` requires ``NEW_LISTENER``.

A new listener is prepared before the credential guard is acquired. Rust then
takes the credential guard for ``TSYNC`` and the signal-handler lock for the
chain transition. It checks mode admission, duplicate listeners, the complete
instruction path, and thread-synchronization eligibility.

Rust stores the log and killable-wait flags, attaches the prepared filter to
the current chain, publishes it, synchronizes peer threads, and assigns filter
mode. A transition failure releases the exact set of acquired locks and
references. A successful listener is installed only after the signal lock and
credential guard are released.

Action selection
----------------

Rust reads the current mode and selects strict, filter, dead, or invalid
handling. Filter actions are classified and applied in kernel priority order.

An errno action caps its data at ``MAX_ERRNO`` and skips the syscall. A trap
rolls back the syscall registers and forces ``SIGSYS``. A trace action delivers
``PTRACE_EVENT_SECCOMP`` and rechecks the complete syscall after a tracer can
change the syscall number. A user notification blocks for a validated response
through the retained notification path. Log, allow, and kill actions retain
their original return and signal behavior.

Native behavior is also checked by a statically linked userspace action probe.
The probe covers ``ERRNO``, ``TRACE`` without a tracer, ``TRAP``, ``LOG``,
``ALLOW``, ``USER_NOTIF``, ``KILL_THREAD``, and ``KILL_PROCESS``. It also
checks action priority and strict-mode ``SIGKILL``.

Failure behavior
----------------

The native test controls observe 50 operation, filter, listener, attachment,
action, and preparation stages. Each stage can simulate an ``ENOMEM`` failure
and record whether the production state machine reached it.

Real entry failures preserve the original error ordering. Tests cover invalid
operations and flags, empty filters, strict-mode transition, repeated filter
installation, listener conflict, four concurrent filter installers, action
classification, errno truncation, and listener descriptor cleanup.

Focused tests
-------------

``CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST`` adds the
``seccomp_filter_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Invalid operations, flags, user arguments, and empty filters.
* Strict mode, repeated strict transition, and ``TIF_NOTSC``.
* Filter installation with log, specification, and thread-synchronization
  flags.
* Listener creation, killable receive, descriptor return, and duplicate
  rejection.
* Four concurrent tasks performing independent filter installations.
* Action classification, errno truncation, and all 50 native stages.

Native configurations run five cases. Fallback and C-only configurations run
four behavior cases.

ABI behavior
------------

All four production entries remain unexported. The 42 helpers, Rust test
controls, and KUnit suite also remain unexported.

The seccomp operation and flag ABI, prctl mapping, strict mode, filter chain
order, listener descriptor behavior, syscall-visible errors and return values,
ptrace events, signals, audit records, and user notification ABI remain
unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A task, signal, credential, seccomp, filter, listener, or notification
  layout changes.
* Seccomp operation, flag, mode, action, or return ABI values change.
* User-copy, length, capability, listener, path-limit, or synchronization
  admission order changes.
* Credential-guard or signal-handler lock order changes.
* Filter attachment, publication, mode, listener, or cleanup order changes.
* Strict-mode architecture side effects change.
* Action priority, errno cap, trace recheck, notification, signal, or audit
  behavior changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting a production decision or forwarding an entry to
  C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-10.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 66 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1 and
  five cases on SMP4.
* Fallback and C-only passed four behavior cases on SMP1 and four behavior
  cases on SMP4.
* The userspace action probe passed every supported seccomp action.
* The SMP4 adjacent runs passed commoncap, credential lifecycle, capability
  transition, user namespace, unshare and setns, and keyring link state with
  42 cases.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all four production entries.
  ``kernel/seccomp.o`` defines the 42 helpers, and the four C production
  bodies are absent.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
  Production contains no package test control.
* No package production entry, helper, test control, or test suite enters an
  export table.
* A proprietary external module built against the Production headers with no
  package dependency.
* Reverse disassembly shows that the native entries call the narrow helpers
  and retained lower-level operations rather than a same-name C body.
* Strict checkpatch reports zero errors or warnings with the retained
  impossible-mode invariant, trace ``ENOSYS`` protocol, file-path notice, and
  clang-format open-ended KUnit call checks ignored.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces, and
  ``git diff --check`` pass. ``MAINTAINERS`` covers the new files. The Rust
  Sphinx target passes with existing warnings outside this package.
