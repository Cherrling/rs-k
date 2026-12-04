.. SPDX-License-Identifier: GPL-2.0

Wave 5 cgroup CSS lifecycle ownership
=====================================

Scope
-----

This package moves all six public cgroup subsystem-state reference entries to
native Rust. It completes the final production package in Stage A of Wave 5.

Direct entries
--------------

The package contains:

* ``css_get()``

* ``css_get_many()``

* ``css_tryget()``

* ``css_tryget_online()``

* ``css_put()``

* ``css_put_many()``

Rust owns the ``CSS_NO_REF`` branch and every get, put, and tryget decision.
Each counted operation dispatches directly to the native Rust
``percpu_ref`` entry. C callers enter Rust directly.

Retained boundary
-----------------

``rust/kernel/cgroup_css.rs`` owns the six production entry bodies.

C retains:

* The ``cgroup_subsys_state`` and embedded ``percpu_ref`` layouts.

* The CSS flag definitions.

* Atomic, per-CPU, and RCU primitives used by ``percpu_ref``.

* The complete inline C implementation.

* The historical debug-mode noinline C implementation and GPL exports.

The retained C code does not choose a get, put, or tryget operation.

Mode behavior
-------------

Native Rust builds always use out-of-line GPL entries. The C definitions are
excluded with or without ``CONFIG_DEBUG_CGROUP_REF``.

Fallback builds use the original inline C entries when
``CONFIG_DEBUG_CGROUP_REF=n``. They use the original noinline C entries and
GPL exports when the debug option is enabled.

C-only builds follow the same debug-option behavior and do not enable Rust
code.

Failure behavior
----------------

``CSS_NO_REF`` bypasses get, put, and many-reference operations. Both tryget
operations report success in this state.

On a counted CSS, tryget fails after the reference reaches zero. Online
tryget also fails after the CSS is killed. The release callback runs exactly
once after the final reference reaches zero.

The focused suite uses a synthetic CSS and standalone atomic-mode
``percpu_ref``. It exercises normal dispatch, no-reference bypass, release,
post-zero tryget failure, and four-worker concurrency without depending on a
userspace cgroup mount.

Validation record
-----------------

Fourteen production boots passed 42 focused cases. These were:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep at SMP1 and
  SMP4.

* Native and fallback with ``CONFIG_DEBUG_CGROUP_REF=y`` at SMP1 and SMP4.

The concurrent case requires four workers to complete 1000 successful
reference cycles each. It checks exactly 4000 successes and zero errors.

Native, KASAN, and PREEMPT_RT SMP4 cgroup task-exit suites passed 9 of 9
adjacent cases. Native SMP4 ``kprobes_test`` passed 7 of 7 cases with the
debug CSS layout.

Native ``rust/kernel.o`` defines all six entries and native
``kernel/cgroup/cgroup.o`` defines none. Debug-enabled fallback defines all
six in the C cgroup object. Non-debug fallback and C-only builds compile the
entries inline.

Native and debug-enabled fallback ``Module.symvers`` files record all six as
``EXPORT_SYMBOL_GPL``. The native generated Rust export header contains all
six. External GPL modules import all six in both out-of-line configurations.

Five targeted ``W=1`` builds, Clippy, Rustdoc, strict checkpatch,
changed-line clang-format, Rustfmt, and ``git diff --check`` pass. Focused
Sphinx generation produces both new pages.

Review conditions
-----------------

Reopen the package boundary if:

* The CSS or ``percpu_ref`` layout changes.

* ``CSS_NO_REF`` semantics change.

* Online tryget stops following the live reference state.

* Rust stops defining one of the six entries.

* A C helper starts to select reference behavior.

* Fallback or C-only code starts to use a native Rust CSS symbol.

* The GPL export class changes.

* Another architecture or debug configuration passes the complete validation
  gate.
