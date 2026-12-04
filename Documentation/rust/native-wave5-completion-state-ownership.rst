.. SPDX-License-Identifier: GPL-2.0

Wave 5 completion state ownership
=================================

Scope
-----

This package moves completion count construction, reset, and memory-ordering
hook selection from C to native Rust. It continues Stage B of Wave 5 after the
semaphore state package.

Direct entries
--------------

The package adds these production entries:

* ``init_completion()``.
* ``reinit_completion()``.
* ``complete_acquire()``.
* ``complete_release()``.

C callers enter the Rust bodies directly. The C fallback, C-only, and
``CONFIG_RUST_COMPLETION=n`` header definitions remain available.

Rust owns these completion state decisions:

* The initial done counter value.
* The reset value that makes a completion reusable.
* The construction order for the count and embedded simple wait queue.
* The acquire-ordering hook selected before consuming a completion.
* The release-ordering hook selected after consuming a completion.
* The direct calls used by the Rust wait path for both ordering hooks.

Retained boundary
-----------------

``rust/kernel/completion_core.rs`` owns the four production entry bodies.
Initialization uses a narrow C helper for simple wait queue, raw spinlock, and
lockdep construction. The wait path calls the two Rust ordering entries
directly.

C retains these shared-layout and protocol boundaries:

* ``struct completion``, its field layout, and compile-time initializers.
* Simple wait queue construction and lockdep map delivery.
* Raw spinlock operations and interrupt state restoration.
* Task state, signal queries, scheduling, and timeout calls.
* Simple wait queue membership and wake delivery.
* Generic completion ordering primitives and ordinary export metadata.

The retained C code does not choose initial completion counts, reset the
completion count, or select a task-facing ordering entry.

Mode behavior
-------------

Native Rust builds define all four entries. The four former inline functions
become ordinary exports. The static ``COMPLETION_INITIALIZER()`` construction
path remains a C compile-time layout contract.

Rust fallback builds keep ``CONFIG_RUST_COMPLETION=n`` and compile the original
inline initializer, reset, and empty ordering functions. C-only builds use the
same C paths. PREEMPT_RT keeps the Rust completion implementation enabled.

State behavior
--------------

``init_completion()`` stores zero in the done counter. It then calls the C
helper that constructs the simple wait queue head, raw spinlock, waiter list,
and optional lockdep map.

``reinit_completion()`` stores zero and preserves the existing wait queue
storage. Its caller must first ensure that all previous waiters have finished.

``complete_acquire()`` and ``complete_release()`` dispatch to the generic
completion acquire and release ordering primitives. Those primitives are empty
on the current generic implementation, but remain a stable architecture hook.

The completion wait loop calls the Rust ordering entries around its locked
counter consumption. It does not call the former C wrapper names.

Failure behavior
----------------

The four production entries cannot fail. They allocate no memory and report no
error result. The applicable failure scenarios are wait timeout and interrupt
delivery while a task waits.

``completion_test_count_and_timeout()`` injects a zero timeout and checks the
returned result, count, and emptied wait queue.
``completion_test_interruptible_signal()`` injects a pending signal and checks
the restart result and preserved completion count.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* Native, fallback, C-only, KASAN, and PREEMPT_RT KUnit runs at SMP1 and
  SMP4.
* Three consecutive Native SMP4 completion runs.
* Native, KASAN, and PREEMPT_RT adjacent wait, semaphore, and
  decrement-and-lock suites.
* Symbol ownership, export class, unresolved-symbol, and external module ABI
  checks.
* Disassembly checks for count stores, wait queue construction, the absent
  reset helper, and both ordering primitive calls.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, five targeted ``W=1``
  builds, changed-line clang-format, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The five production builds passed with ``LLVM=1``. The ten focused production
boots passed 70 of 70 cases. Native, fallback, C-only, KASAN, and PREEMPT_RT
each passed seven cases at SMP1 and SMP4. Native SMP4 also passed two
additional runs, for three consecutive runs and 21 of 21 cases. The twelve
focused runs passed 84 of 84 cases.

``completion_test_state_construction()`` checked an initial zero count, an
unlocked wait queue, an empty waiter list, both ordering entries, one
completion, and the count reset.

Native SMP4 adjacent runs passed 51 of 51 selected cases. KASAN and
PREEMPT_RT with lockdep SMP4 runs each passed 59 of 59 selected cases. The
selected sets covered ``waitqueue``, ``wait_bit``, ``swait``, ``rcuwait``,
``semaphore``, and ``dec_and_lock``. KASAN and PREEMPT_RT also enabled the
``futex_wait_wake`` suite.

No focused or adjacent KUnit log contains a KASAN report, lockdep complaint,
``BUG``, warning, Oops, RCU stall, or panic.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define all four state
entries. Their C scheduler utility objects reference all four and define none.
Fallback and C-only builds retain the inline definitions and have no native
completion state reference.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list all four entries as
ordinary ``EXPORT_SYMBOL`` records. Fallback and C-only files contain no Rust
state export. No generated Rust GPL export header contains one of the four
names.

Five proprietary external modules built. Native, KASAN, and PREEMPT_RT
imported all four entries from the kernel. Fallback and C-only compiled the
same source without native completion state imports.

Native and KASAN disassembly checks the done counter store, the direct
wait-queue construction helper call, the reset path without that helper, and
the direct acquire and release ordering calls.

Targeted ``W=1`` builds for all five configurations passed. The KASAN build
emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``. Rustfmt, Clippy, Rustdoc, focused Sphinx,
changed-line clang-format, strict checkpatch, and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The completion count or embedded wait queue layout changes.
* Compile-time completion initialization starts to depend on Rust state.
* Simple wait queue or lockdep construction moves to a different helper.
* A generic or architecture-specific completion ordering hook becomes
  non-empty.
* Rust stops defining one of the four state entries.
* A fallback or C-only caller starts to use a native completion state symbol.
* The ordinary export class or unexported completion entries change.
* Another architecture or debug configuration passes the complete validation
  gate.
