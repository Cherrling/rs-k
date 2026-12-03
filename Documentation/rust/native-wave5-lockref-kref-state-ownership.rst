.. SPDX-License-Identifier: GPL-2.0

Wave 5 lockref and kref state ownership
=======================================

Scope
-----

This package moves the three remaining inline ``lockref`` state entries to
native Rust. It also audits every public ``kref`` entry to ensure that the
reference and release state machine remains native Rust.

The package contains nine direct production entries:

* ``lockref_init()``
* ``lockref_is_dead()``
* ``lockref_is_dead_or_zero()``
* ``lockref_get()``
* ``lockref_get_not_zero()``
* ``lockref_put_return()``
* ``lockref_put_or_lock()``
* ``lockref_mark_dead()``
* ``lockref_get_not_dead()``

The audit confirms that Rust also directly defines these seven kref entries:

* ``kref_init()``
* ``kref_read()``
* ``kref_get()``
* ``kref_put()``
* ``kref_put_mutex()``
* ``kref_put_lock()``
* ``kref_get_unless_zero()``

Entry ownership
---------------

Rust owns lockref construction with an initial count of one. It owns the
dead and zero classifications, packed compare-exchange decisions, count
transitions, live admission, and fallback selection. C callers enter Rust
directly. There is no C forwarding wrapper.

Rust owns every kref lifecycle transition and final release decision. The
audit repeats the existing kref symbol and fallback checks so this package
cannot accidentally reduce kref ownership.

The three newly out-of-line lockref entries use ordinary exports because
they replace caller-facing inline functions. The other six lockref entries
and all seven kref entries retain ordinary exports.

Retained boundary
-----------------

``rust/kernel/lockref.rs`` owns the nine production entry bodies and every
lockref state decision. ``rust/kernel/kref.rs`` retains the seven audited
kref entry bodies.

``rust/helpers/lockref.c`` retains only these architecture and lock
primitives:

* ``spin_lock_init()`` for the embedded architecture spinlock.
* Access to the embedded signed count storage.
* ``READ_ONCE()`` observation of that count.
* Packed-word decoding and relaxed compare-exchange.
* Spinlock acquisition, release, and locked count access.
* The lockdep assertion used by dead-state transitions.

These helpers do not initialize the count value, classify state, select a
transition, or choose the serialized fallback. Rust performs each decision.

Native builds exclude the three C inline bodies through
``CONFIG_RUST_LOCKREF``. A Rust-enabled fallback build keeps
``CONFIG_RUST_LOCKREF=n`` and uses the complete C lockref implementation.
C-only builds also retain that implementation.

Failure behavior
----------------

``lockref_test_init_and_state`` verifies the initial count, live state, zero
classification, and dead classification. ``lockref_test_failure_paths``
exercises a held-lock decrement, zero refusal, dead admission refusal, and
the configuration-specific ``lockref_put_return()`` result.

The four-worker concurrent case performs 10000 unconditional reference
cycles and 10000 zero-checked cycles per worker. All 80000 guarded cycles
must preserve a live count and leave the embedded spinlock unlocked.

Validation gate
---------------

The package must pass these checks:

* Native, Rust fallback, C-only, KASAN, and PREEMPT_RT with lockdep.
* SMP1 and SMP4 boots for every configuration.
* Six focused lockref cases and four audited kref cases on every boot.
* Native SMP4 adjacent and cross-layer KUnit.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly review and C helper delta review.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The ten production boots passed six lockref cases and four kref cases for
100 passing focused cases. No log contains a KASAN report, lockdep
complaint, ``BUG``, warning, Oops, RCU stall, or panic.

Native SMP4 adjacent and cross-layer KUnit passed 36 cases. The
``percpu_ref``, ``refcount``, ``dec_and_lock``, and ``kobject`` suites passed
8, 9, 6, and 13 cases. The ``kobject`` suite contained its intended duplicate
name and invalid initialization diagnostics.

Native ``rust/kernel.o`` defines all nine lockref entries and all seven kref
entries. Native ``lib/lockref.o`` and ``lib/kref.o`` define none of the
sixteen public bodies. Fallback and C-only objects retain the complete
implementations.

``Module.symvers`` records all sixteen entries as ``EXPORT_SYMBOL``. None of
these entries appears in a generated Rust GPL export header. Native,
fallback, and C-only external module builds pass.

The native non-GPL module resolves all sixteen entries. The fallback GPL
module resolves the seven kref entries and six out-of-line lockref entries,
then uses the three inline lockref entries. The C-only GPL module uses all
nine C lockref entries.

Disassembly shows that ``lockref_init()`` calls only the lock initialization
and count-address helpers before Rust stores the initial value of one.
``lockref_is_dead()`` and ``lockref_is_dead_or_zero()`` call only the
``READ_ONCE()`` count helper, then compare against -128 and zero.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, and ``git diff --check`` pass. Strict checkpatch reports no
defects after excluding its export-placement warning for functions that
Rust defines. Focused Sphinx generation emits one existing
``../process/kernel-docs`` cross-reference warning.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* The lockref, spinlock, or packed-word layout changes.
* Lock initialization, compare-exchange, or memory-order semantics change.
* The bounded retry count, zero contract, dead contract, or fallback
  conditions change.
* Rust stops defining a lockref or kref public entry.
* A C helper starts to initialize the count, classify state, or select a
  transition.
* A fallback object starts to use a Rust lockref symbol.
* The ordinary export class or C export metadata changes.
* Another architecture passes the complete validation gate.
