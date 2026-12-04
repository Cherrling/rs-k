.. SPDX-License-Identifier: GPL-2.0

Wave 5 queued read-write lock state ownership
=============================================

Scope
-----

This package moves queued read-write lock non-blocking acquisition and unlock
selection from header inline C to native Rust. It continues Stage B of Wave 5
after the read-write semaphore state package.

Direct entries
--------------

The package adds these production entries:

* ``queued_read_trylock()``.
* ``queued_write_trylock()``.
* ``queued_read_unlock()``.
* ``queued_write_unlock()``.

C callers enter the Rust bodies directly. The C fallback and C-only inline
definitions remain available when ``CONFIG_RUST_RWLOCK`` is disabled.

Rust owns these queued-lock state decisions:

* Whether a reader can enter or must remain outside the reader count.
* Whether to keep or roll back a provisional reader acquisition.
* Whether a writer can replace an unlocked count with writer ownership.
* The final reader count release transition.
* The final writer release publication.

The existing Rust fast-path entries for the blocking queued-lock API remain
internal to the inline lock protocol. The public slow paths remain Rust
entries in ``.spinlock.text``.

Retained boundary
-----------------

``rust/kernel/rwlock_core.rs`` owns the four production entry bodies. The
entries use narrow C helpers for atomic count operations, compare-exchange,
release stores, and memory ordering.

C retains these shared-layout and protocol boundaries:

* ``struct qrwlock``, the count encoding, and the architecture spinlock.
* Atomic operations and acquire or release ordering.
* Preemption, interrupt, lockdep, and debug wrappers around the inline API.
* Contention tracepoints and slow-path wait-queue primitives.
* Caller-facing declarations and ordinary export metadata.

The retained C code does not choose the trylock state transition, provisional
reader rollback, writer compare-exchange, or unlock store.

Mode behavior
-------------

Native Rust builds define the four public entries in Rust. The inline blocking
lock functions continue to call Rust fast-path entries and Rust slow paths.
Fallback and C-only builds compile the original inline definitions. PREEMPT_RT
keeps ``CONFIG_RUST_RWLOCK`` disabled and retains its non-queued lock
representation.

The four entries become ordinary exports because they replace caller-facing
inline functions. The previous internal ``rust_qrwlock_*`` trylock and unlock
symbols are removed.

State behavior
--------------

A reader trylock rejects writer ownership and a pending writer before it
changes the count. If a concurrent writer claims the count after the reader
addition, Rust subtracts the provisional reader bias and returns failure.

A writer trylock performs an atomic compare-exchange from zero to
``QRW_LOCKED``. A reader unlock subtracts one reader bias with release
ordering. A writer unlock stores zero to the writer-visible byte with release
ordering.

The focused KUnit case checks the waiting state, reader acquisition and
release, writer exclusion, writer acquisition and release, the reader bias,
and the writer-visible lock byte.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* Native, fallback, C-only, and KASAN KUnit runs at SMP1 and SMP4.
* Native, KASAN, and PREEMPT_RT adjacent lock and wait suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly checks for count admission, provisional rollback, writer
  compare-exchange, and both unlock transitions.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, clang-format, strict
  checkpatch, and ``git diff --check``.

Validation record
-----------------

The five production builds passed. Built-in KUnit was enabled for the
fallback and C-only configurations even though both select the C inline
entry points.

The eight focused production boots passed 40 cases and skipped 8 cases. Each
SMP1 boot passed four cases and skipped the two contended tests as expected.
Each SMP4 boot passed all six cases. Native SMP4 also passed two additional
runs, for three consecutive runs and 18 of 18 cases.

``rwlock_test_state_ownership()`` checked the waiting state, reader
acquisition and release, writer exclusion, writer acquisition and release,
the reader bias, and the writer-visible lock byte.

Native SMP4 adjacent runs passed 72 of 72 selected cases. KASAN SMP4 adjacent
runs passed 80 of 80 cases. PREEMPT_RT with lockdep SMP4 passed 64 of 64
adjacent cases. The RT ``rw*`` filter produced an empty KTAP set because the
queued-lock KUnit suite depends on non-RT locking. No KUnit log contains a
KASAN report, lockdep complaint, ``BUG``, warning, Oops, RCU stall, or panic.

Native and KASAN ``rust/kernel.o`` objects define the four public state
entries. Their C qrwlock objects define none. Fallback and C-only C qrwlock
objects define the two slow paths and retain the inline state entries. RT
contains no queued-lock entry.

Native and KASAN ``Module.symvers`` list the four public state entries as
ordinary ``EXPORT_SYMBOL`` entries. The removed ``rust_qrwlock_*`` trylock
and unlock names are absent. Fallback and C-only retain only the two
slow-path exports. No kernel image has an unresolved queued-lock symbol, and
no Rust GPL export header contains a state entry.

Native disassembly checks the waiting mask, zero reader admission, provisional
reader rollback, writer compare-exchange from zero, reader release bias, and
writer release store. KASAN preserves the same control flow through the
instrumented helpers.

Five proprietary external modules built. Native and KASAN imported all four
state entries. Fallback and C-only compiled their inline definitions. RT
compiled a neutral module with no queued-lock reference.

The KASAN build emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``. Rustfmt, Clippy, Rustdoc, five targeted
``W=1`` builds, changed-line clang-format, strict checkpatch, focused Sphinx,
and ``git diff --check`` pass. Focused Sphinx emits only known unrelated
cross-document warnings.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The queued-lock count encoding or writer-visible layout changes.
* The reader bias, writer lock value, or waiting mask changes.
* Atomic ordering or the architecture wait-queue spinlock changes.
* Rust stops defining one of the four public entries.
* A fallback or C-only caller starts to use a native Rust queued-lock state
  symbol.
* The ordinary export class changes.
* Another architecture or debug configuration passes the complete validation
  gate.
