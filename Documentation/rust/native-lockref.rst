.. SPDX-License-Identifier: GPL-2.0

Native Rust lockref operations
==============================

Status and scope
----------------

The ``CONFIG_RUST_LOCKREF`` option selects native Rust implementations of
lockref construction, state accessors, and reference transitions. The option
depends on x86_64,
``CONFIG_ARCH_USE_CMPXCHG_LOCKREF``, and SMP.

The original C algorithms remain available when the option is disabled or
when ``CONFIG_RUST`` is disabled.

Entry points and ownership
--------------------------

The public ``lockref_*()`` interfaces keep their existing signatures and
export classes. When the option is enabled, Rust directly defines all nine
public symbols.

Rust owns:

* Construction with an initial count of one.

* Dead and dead-or-zero state classification.

* The bounded compare-exchange retry loop.

* Reference increments for live, zero-checked, and dead-checked operations.

* Positive decrements and the returned count.

* The decision to enter the spinlock fallback.

* The decision to return with the spinlock held from
  ``lockref_put_or_lock()``.

* The dead count and the rejection rules for zero and negative counts.

Retained C boundaries
---------------------

The ``lockref`` layout remains in C. It embeds the architecture spinlock and
the signed reference count in one naturally aligned 64-bit word.

Small C helpers retain:

* ``spin_lock_init()`` for the embedded architecture spinlock.

* Access to the embedded count storage.

* ``READ_ONCE()`` access to the packed word.

* Extraction of the lock state and count from the packed word.

* The relaxed 64-bit compare-exchange.

* Spinlock acquisition and release.

* The locked count load and store.

* The lockdep assertion for dead-state transitions.

These helpers do not initialize the count value, classify state, or select a
reference transition. Rust supplies the initial and every later count value
and chooses whether an operation succeeds, returns early, or enters the
serialized fallback.

The native ``lib/lockref.o`` contains only the nine non-GPL ``EXPORT_SYMBOL()``
metadata entries. It defines no lockref function body. The complete C
implementation remains compiled in fallback configurations.

Important invariants
--------------------

The packed spinlock must be unlocked before a compare-exchange can update the
reference count. A compare-exchange covers both the lock and count, so it has
the same visibility as an operation performed under the embedded spinlock.

The lockless path makes 100 attempts, matching the C implementation. A failed
compare-exchange reloads the expected packed word. The operation enters the
spinlock fallback when the lock is held or the retry budget is exhausted.

``lockref_get_not_zero()`` succeeds only when the old count is positive.
``lockref_get_not_dead()`` succeeds for zero and positive counts, and fails
for negative counts.

``lockref_put_return()`` decrements only a positive count. It returns ``-1``
when the count is not positive or the lockless attempt cannot complete.
It never takes the embedded spinlock.

``lockref_put_or_lock()`` decrements counts above one without leaving the
spinlock held. At count one or below, it returns false while holding the
spinlock so the caller can perform the final release.

The dead value is ``-128``. ``lockref_mark_dead()`` requires the caller to
hold the embedded spinlock.

Validation gate
---------------

The unit must pass these checks before integration:

* Rust-enabled x86_64 LLVM builds with one and four virtual CPUs.

* The same tests with native Rust lockref operations disabled.

* The same tests with ``CONFIG_RUST`` disabled.

* Live, zero-checked, and dead-checked increments.

* Positive, zero, and dead decrement behavior.

* The conditional locking contract for counts above one and counts at one.

* Concurrent references and conditional releases on SMP.

* Rust-enabled KASAN and lockdep runs.

* Rust-enabled PREEMPT_RT run.

* Adjacent percpu-ref, refcount, kref, and kobject KUnit suites.

* Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
  ``git diff --check``.

* Symbol checks that Rust defines all nine public entry points, the C object
  contains only export metadata, and the non-GPL export class is unchanged.

Validation results
------------------

Validation on 2026-12-04 used parent commit ``e39885fb5c73``.

================  ============================================================
Build             Configuration
================  ============================================================
Native Rust       ``CONFIG_RUST=y``, ``CONFIG_RUST_LOCKREF=y``
Rust fallback     ``CONFIG_RUST=y``, ``CONFIG_RUST_LOCKREF=n``
Pure C            ``CONFIG_RUST=n``
Native KASAN      Native Rust configuration plus ``CONFIG_KASAN=y``
Native RT         Native Rust configuration plus ``CONFIG_PREEMPT_RT=y``
                  and ``CONFIG_PROVE_LOCKING=y``
================  ============================================================

Every configuration used x86_64, ``CONFIG_SMP=y``, ``CONFIG_NR_CPUS=4``,
``CONFIG_MODULES=y``, ``CONFIG_KUNIT=y``, and
``CONFIG_LOCKREF_KUNIT_TEST=y``.

All ten QEMU runs passed all six lockref KUnit cases and all four adjacent
kref cases, for 100 passing focused cases. Every configuration used one and
four virtual CPUs.

The concurrent case used four kthreads. Each worker performed 10000
iterations. Every iteration completed one unconditional reference cycle and
one zero-checked reference cycle, for 80000 guarded get and conditional
release cycles.

The native SMP4 adjacent and cross-layer regression passed 36 cases. This
included all eight percpu-ref cases, all nine refcount cases, all six
dec-and-lock cases, and all thirteen kobject cases.

The KASAN run initialized generic KASAN. The lockdep run initialized the lock
dependency validator. The RT kernel reported ``SMP PREEMPT_RT``. Full boot
logs contained no KASAN report, BUG, warning, Oops, lock inversion, recursive
locking report, kernel panic, or RCU stall.

The lockdep build expands ``spinlock_t`` to 64 bytes and disables the packed
lock and count word. C helpers then report that the lockless path is
unavailable. Rust still owns every count transition and runs the serialized
spinlock path.

In the native configuration, ``rust/kernel.o`` defined all nine public
``lockref_*`` symbols. The native ``lib/lockref.o`` defined no lockref
function and contained only undefined references plus export metadata.
``Module.symvers`` retained the nine symbols as ``EXPORT_SYMBOL`` and listed
the nine C helper symbols separately as ``EXPORT_SYMBOL_GPL``. The generated
Rust GPL export header contained none of the nine public lockref symbols.

The Rust-fallback and pure C ``lib/lockref.o`` objects defined the complete C
implementation. Their Rust kernel objects contained no lockref state-machine
symbol.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, and ``git diff --check`` passed. Strict checkpatch reported no
defects after excluding its export-placement warning for Rust-defined
functions. Focused Sphinx generation emitted one existing
``../process/kernel-docs`` cross-reference warning.

Review conditions
-----------------

Reopen a retained boundary decision if any of these conditions changes:

* The lockref, spinlock, or packed-word layout changes.

* Spinlock, compare-exchange, or memory-order semantics change.

* The bounded retry count or fallback conditions change.

* The zero, dead, or conditional-locking contract changes.

* Rust stops defining the public entry points, count transitions, or fallback
  selection.

* A fallback object starts to use a Rust lockref symbol.

* The non-GPL export class or C export metadata changes.

* Another architecture passes the complete validation gate.
