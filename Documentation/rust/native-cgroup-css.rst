.. SPDX-License-Identifier: GPL-2.0

Native Rust cgroup CSS references
=================================

Status and scope
----------------

The ``CONFIG_RUST_CGROUP_CSS`` option selects native Rust implementations of
all six public cgroup subsystem-state reference entries:

* ``css_get()``

* ``css_get_many()``

* ``css_tryget()``

* ``css_tryget_online()``

* ``css_put()``

* ``css_put_many()``

The option depends on ``RUST``, ``CGROUPS``, and
``RUST_PERCPU_REFCOUNT``. The complete C implementation remains available
when the option is disabled or ``CONFIG_RUST`` is disabled.

Entry ownership
---------------

Rust directly defines the six production entry bodies. It owns:

* The ``CSS_NO_REF`` test and bypass decision.

* Selection of the getter or putter operation.

* Online and offline tryget selection.

* Dispatch of live references to the native Rust ``percpu_ref`` entries.

* The no-reference results: getters and putters do nothing, while both
  tryget operations report success.

Rust reads the shared ``flags`` field and passes the address of the shared
``refcnt`` field to the selected reference operation. There is no C
forwarding wrapper and no helper that repeats the no-reference decision.

Retained C boundary
-------------------

``include/linux/cgroup-defs.h`` retains the CSS layout. Its embedded
``percpu_ref`` retains the reference layout. The atomic, per-CPU, RCU, and
reference lifecycle primitives remain in the native Rust ``percpu_ref``
implementation.

``include/linux/cgroup_refcnt.h`` retains the complete inline implementation
for fallback and C-only builds. It is selected only when neither native Rust
nor the historical debug out-of-line mode is active.

Export behavior
---------------

Native Rust builds use out-of-line entries and export all six as
``EXPORT_SYMBOL_GPL``. This is independent of ``CONFIG_DEBUG_CGROUP_REF``.
The native C cgroup object defines none of the entries.

When native Rust is disabled, ``CONFIG_DEBUG_CGROUP_REF=n`` keeps the
complete inline implementation and creates no public CSS symbols.
``CONFIG_DEBUG_CGROUP_REF=y`` restores the historical noinline C
implementations and their six GPL exports.

Important invariants
--------------------

The ``CSS_NO_REF`` flag makes the CSS a non-reference-counted object.
Callers may use the complete public reference API. The getters and setters
must not touch the embedded pointer.

For counted CSS objects, getters require an existing reference.
``css_tryget()`` succeeds unless the count has reached zero.
``css_tryget_online()`` additionally fails after the CSS is killed.

The putters release matched references. The final reference runs the
``percpu_ref`` release callback once.

Validation gate
---------------

The unit must pass these checks before integration:

* Native Rust builds and boots with one and four CPUs.

* Native Rust with ``CONFIG_DEBUG_CGROUP_REF=y``.

* Rust fallback with and without ``CONFIG_DEBUG_CGROUP_REF``.

* C-only builds with ``CONFIG_RUST=n``.

* Native Rust with KASAN.

* Native Rust with PREEMPT_RT and lockdep.

* Normal get, get-many, tryget, online tryget, put, and put-many results.

* ``CSS_NO_REF`` bypass for all six entries.

* Release callback and post-zero tryget failure.

* Four-worker concurrent reference operations.

* Cgroup task-exit adjacent suites.

* Symbol ownership, GPL export class, and external module ABI checks.

* Rustfmt, Clippy, Rustdoc, focused Sphinx generation, ``W=1``, strict
  checkpatch, changed-line clang-format, and ``git diff --check``.

Validation results
------------------

The standard and ``CONFIG_DEBUG_CGROUP_REF=y`` matrices passed 42 focused
cases in 14 boots. The standard matrix used Native, fallback, C-only, KASAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4. The debug matrix used Native and
fallback at SMP1 and SMP4.

Each boot passed these three cases:

* Normal reference dispatch and final release.

* Complete ``CSS_NO_REF`` bypass.

* Four workers, 1000 successful cycles per worker, exactly 4000 total
  successes, and zero errors.

Native, KASAN, and PREEMPT_RT ``cgroup_exit_sequence`` adjacent runs passed
three cases each at SMP4. Native SMP4 ``kprobes_test`` passed all seven cases
with ``CONFIG_DEBUG_CGROUP_REF=y``.

Native ``rust/kernel.o`` defines all six entries. Native
``kernel/cgroup/cgroup.o`` defines none. Fallback with the debug option
enabled defines all six in the C cgroup object. Fallback without the debug
option and C-only builds keep the entries inline and define no public CSS
symbol.

Native and debug-enabled fallback images record all six entries as
``EXPORT_SYMBOL_GPL``. An external GPL module imports all six in those
configurations. C-only and non-debug fallback builds compile the entries
inline.

Disassembly confirms direct ``CSS_NO_REF`` tests in Rust followed by direct
per-CPU reference operations. It shows no C dispatch wrapper.

The KASAN build emits one existing objtool noreturn warning for
``rust_maple_tree_store_complex()``. It is outside the cgroup CSS delta.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* The CSS flags or embedded reference layout changes.

* ``CSS_NO_REF`` gains a second state or a different tryget result.

* Online tryget changes from the live ``percpu_ref`` operation.

* Rust stops defining a public CSS reference entry.

* A C helper starts to select a get, put, or tryget operation.

* The GPL export class changes.

* Fallback or C-only builds start to use a native Rust CSS symbol.

* Another architecture or debug configuration passes the complete validation
  gate.
