.. SPDX-License-Identifier: GPL-2.0

Wave 5 read-write semaphore state ownership
===========================================

Scope
-----

This package moves read-write semaphore status queries and assertions from
inline C to native Rust. It continues Stage B of Wave 5 after the wound/wait
mutex state package.

Direct entries
--------------

The package adds these production entries:

* ``rwsem_is_locked()``.
* ``rwsem_assert_held_nolockdep()``.
* ``rwsem_assert_held_write_nolockdep()``.
* ``rwsem_assert_held()``.
* ``rwsem_assert_held_write()``.
* ``rwsem_is_contended()``.

C callers enter the Rust bodies directly. The C fallback and
``CONFIG_PREEMPT_RT`` inline definitions remain available when
``CONFIG_RUST_RWSEM`` is disabled.

Rust owns these read-write semaphore state decisions:

* Whether the count reports any reader or writer ownership.
* Whether the count reports a writer.
* Whether an assertion selects lockdep or count-based validation.
* Whether the waiter list reports contention.
* The final decision to deliver a held-state warning.

Retained boundary
-----------------

``rust/kernel/rwsem_core.rs`` owns the six production entry bodies. The
entries use narrow C helpers for atomic count reads, ``data_race()`` access
to ``first_waiter``, warning delivery, and lockdep assertions.

C retains these shared-layout and protocol boundaries:

* ``struct rw_semaphore`` and waiter layouts.
* Atomic count reads and memory-ordering primitives.
* Lockdep and diagnostic warning delivery.
* Intrusive waiter lists, optimistic spinning, scheduling, and wake queues.
* The PREEMPT_RT ``rwbase`` representation and its inline status entries.
* Caller-facing annotations and ordinary export metadata.

The retained C code does not choose the held state, writer state, contention
state, assertion mode, or warning condition used by the native entries.

Mode behavior
-------------

Native Rust builds use Rust definitions of all six entries. Fallback and
C-only builds compile the original inline definitions. PREEMPT_RT keeps
``CONFIG_RUST_RWSEM`` disabled and retains the complete inline C behavior.

The six entries become ordinary exports because they replace caller-facing
inline functions. The public declarations retain ``__assumes_ctx_lock`` on
the four assertion entries.

State behavior
--------------

The count-based held query compares the atomic count with zero. The writer
query tests ``RWSEM_WRITER_LOCKED``. The contention query compares the
``data_race()`` first waiter pointer with NULL.

Without lockdep, the held assertions warn only after Rust finds an unlocked
or non-writer count. With lockdep, Rust selects the lockdep assertion helpers
instead of the count warning path.

The focused KUnit case checks unlocked state, read-held assertions, the writer
lock bit, write-held assertions, an uncontended semaphore, a queued reader,
and the uncontended state after that reader completes.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* Native, fallback, C-only, and KASAN KUnit runs at SMP1 and SMP4.
* Read-write lock, completion, semaphore, lockref, and wait adjacent suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly checks for count, writer-bit, waiter, warning, and lockdep
  selection.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, clang-format, strict
  checkpatch, and ``git diff --check``.

Validation record
-----------------

The five production builds passed. The eight focused production boots passed
80 of 80 cases. Native, fallback, and C-only passed ten cases at SMP1 and
SMP4. KASAN with ``CONFIG_LOCKDEP`` passed ten cases at both CPU counts.

``rwsem_test_state_assertions()`` verified unlocked state, a read owner, the
count and lockdep held assertions, the writer bit, the write assertions, an
uncontended semaphore, a queued reader, and the uncontended state after that
reader completed.

Native SMP4 adjacent runs passed 71 of 71 selected cases. KASAN SMP4 adjacent
runs passed 79 of 79 cases. The KASAN rwsem suite has one additional
lockdep-focused case. PREEMPT_RT with lockdep SMP4 passed 64 of 64 adjacent
cases. No log contains a KASAN report, lockdep complaint, ``BUG``, warning,
Oops, RCU stall, or panic.

Native and KASAN ``rust/kernel.o`` objects define all six state entries. Their
C rwsem objects define none. Fallback, C-only, and PREEMPT_RT retain the
inline definitions and do not export the six entries. Native and KASAN
``Module.symvers`` list all six as ``EXPORT_SYMBOL``.

A non-GPL external module imports all six entries from native and KASAN.
Fallback and C-only compile the inline implementations. The fallback lockdep
build selects its GPL-only lockdep helpers as before. No kernel image has an
unresolved reference to the six entries, and no Rust GPL export header
contains one.

Native disassembly checks the zero-count held test, the
``RWSEM_WRITER_LOCKED`` test, the first-waiter NULL test, and both count-based
warning paths. KASAN disassembly selects the held and write lockdep helpers.
The native and KASAN C helpers only read the atomic count or ``data_race()``
first waiter, deliver a warning, or call the matching lockdep assertion.

The KASAN build emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``. Rustfmt, Clippy, Rustdoc, five targeted
``W=1`` builds, changed-line clang-format, strict checkpatch, focused Sphinx,
and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The count, owner, or waiter layout changes.
* The writer lock bit or contention signal changes.
* Lockdep or warning delivery moves to a different boundary.
* Rust stops defining one of the six public entries.
* A fallback or C-only caller starts to use a native Rust read-write
  semaphore state symbol.
* The ordinary export class changes.
* Another architecture or debug configuration passes the complete validation
  gate.
