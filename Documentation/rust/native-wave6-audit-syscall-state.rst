.. SPDX-License-Identifier: GPL-2.0

Native syscall audit state
==========================

Scope
-----

This package moves syscall audit entry admission and syscall-exit record
selection into native Rust. It is the sixth production package in Stage J of
Wave 6.

The package adds ``CONFIG_RUST_AUDIT_SYSCALL_STATE`` as a Rust suboption. The
option depends on syscall auditing and the native seccomp filter package. It
defaults to enabled. The complete C implementation remains available when
the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__audit_syscall_entry()``.
* ``__audit_syscall_exit()``.

The syscall entry and exit paths call these entries. Rust owns task-context
admission, unused-context validation, audit state selection, dummy and rule
count decisions, audit daemon admission, syscall field preparation, killed
tree handling, return fixup, filter ordering, record selection, and final
context reset.

Rust ownership
--------------

Rust owns these production decisions:

* Current task context lookup result and null-context handling.
* Global audit enablement and disabled-state handling.
* Unused-context and empty-name invariant selection.
* ``AUDIT_STATE_DISABLED``, ``AUDIT_STATE_BUILD``, and
  ``AUDIT_STATE_RECORD`` dispatch.
* Dummy-state selection from the global audit rule count.
* Audit daemon rejection for a non-dummy build context.
* The order from admission through architecture, arguments, kind, state, and
  timestamp publication.
* Non-syscall and dummy-context exit skipping.
* Killed-tree, return fixup, syscall filter, inode filter, and record order.
* Final context reset on every exit path.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The audit context, names, auxiliary data, tree references, timestamps, and
  reusable state layouts.
* The current task audit context pointer and global audit enable and rule
  counts.
* Context allocation, final release, reusable-state publication, and tree
  reference cleanup.
* Syscall architecture lookup and the coarse realtime timestamp source.
* Audit daemon task classification and the retained invariant panic.
* Rule and permission classification, inode and file filters, and audit
  return-code normalization.
* Audit record generation, buffering, netlink delivery, and diagnostics.
* Complete C fallback.

The package uses 20 narrow C helpers. Each helper exposes one layout access,
global state query, timestamp operation, invariant diagnostic, field
publication operation, filter callback, record operation, or cleanup
operation.

Entry state machine
-------------------

Rust first obtains the current task audit context. A null context returns
without publishing state. A disabled global audit state also returns before
the per-context state is examined.

Rust validates that the context kind is unused and its name count is zero.
An invalid populated context uses the retained C diagnostics and panic path.
A disabled per-context state returns without changing the context.

For an enabled context, Rust sets the dummy flag from the global audit rule
count. A non-dummy build context clears priority and returns for the audit
daemon. Other admitted contexts publish the architecture, syscall number,
four arguments, context kind, current audit state, and timestamp in the
same order as the C implementation.

Exit state machine
------------------

Rust skips record work for a null context, a dummy context, or a context that
is not a syscall context. Every path then calls the retained context reset.

For an admitted syscall context, Rust processes the state in this order:

1. Release and report killed trees.
2. Normalize and publish the syscall return code.
3. Run the syscall rule and permission filter.
4. Run the inode and file filter.
5. Select record output from the resulting current state.
6. Reset the context for reuse.

The C helpers retain the lower-level tree, filter, record, netlink, and
cleanup operations. A helper must not choose the next state-machine step.

Failure behavior
----------------

The native test controls observe 21 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it.

Tests cover null and disabled contexts, build entry publication, return
fixup, disabled and dummy skipping, record exit, reset, and four concurrent
tasks. The concurrent task fixture keeps each worker alive until
``kthread_stop()`` so task references remain valid under PREEMPT_RT.

Focused tests
-------------

``CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST`` adds the
``audit_syscall_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Null, disabled-global, and disabled-context entry.
* Build-context architecture, argument, state, and timestamp publication.
* Restart-code return fixup.
* Dummy build and dummy record exit.
* Record exit and context reset.
* Four concurrent independent task contexts.
* All 21 native stages and injected failures.

Native configurations run six cases. Fallback and C-only configurations run
five behavior cases.

ABI behavior
------------

Both production entries remain unexported. The 20 helpers, five Rust test
controls, C test controls, and KUnit suite also remain unexported.

The task audit context layout, audit state and context values, syscall
arguments, return normalization, rule and filter order, record visibility,
netlink delivery, and context reuse behavior remain unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The audit context, name, auxiliary data, tree reference, timestamp, or
  reusable state layout changes.
* Audit state, context kind, syscall argument, or return-code ABI values
  change.
* Global audit enablement, rule count, task context, or audit daemon
  classification changes.
* Entry admission, publication, or dummy selection order changes.
* Killed-tree, return fixup, filter, record, or reset order changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting a production decision or forwarding an entry to
  C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-10.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 80 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1 and
  six cases on SMP4.
* Fallback and C-only passed five behavior cases on SMP1 and five behavior
  cases on SMP4.
* The SMP4 adjacent runs passed ``commoncap`` 7 cases,
  ``cred_lifecycle`` 16 cases, and ``seccomp_filter_state`` 5 cases.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines both production entries.
  ``kernel/auditsc.o`` defines the 20 helpers, and the two C production
  bodies are absent.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
  Production contains no package test control.
* No package production entry, helper, test control, or test suite enters an
  export table.
* A proprietary external module builds against the Production headers with
  no package dependency.
* Reverse disassembly shows that the native entries call the narrow helpers
  and retained lower-level operations rather than a same-name C body.
* Strict checkpatch reports zero errors or warnings with the existing
  audit-panic invariant and file-path notices ignored.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces, and
  ``git diff --check`` pass. ``MAINTAINERS`` covers the new files. The Rust
  Sphinx target passes with existing warnings outside this package.
