.. SPDX-License-Identifier: GPL-2.0

Wave 5 semaphore state ownership
================================

Scope
-----

This package moves counting semaphore construction and last-holder access
selection from C to native Rust. It continues Stage B of Wave 5 after the
queued read-write lock state package.

Direct entries
--------------

The package adds these production entries:

* ``sema_init()``.
* ``sem_last_holder()``.

C callers enter the Rust bodies directly. The C fallback, C-only, and
``CONFIG_RUST_SEMAPHORE=n`` header definitions remain available.

Rust owns these semaphore state decisions:

* The initial count value.
* The initial empty first-waiter state.
* The optional initial zero last-holder state.
* Whether a holder query reads the optional field or returns zero.
* The final call that constructs the raw spinlock and lockdep map.

Retained boundary
-----------------

``rust/kernel/semaphore_core.rs`` owns the two production entry bodies. The
initializer uses a narrow C helper for raw-spinlock construction and lockdep
map delivery. The holder query uses a narrow C ``READ_ONCE()`` helper when
hung-task blocker accounting is enabled.

C retains these shared-layout and protocol boundaries:

* ``struct semaphore``, its field layout, and compile-time initializers.
* Raw-spinlock construction and lockdep map delivery.
* Atomic last-holder reads.
* Task state, signal queries, scheduling, waiter lists, wake queues, and
  tracepoint delivery.
* Hung-task accounting helpers and ordinary export metadata.

The retained C code does not select the initial count, first waiter, holder
value, or holder-query result.

Mode behavior
-------------

Native Rust builds define both entries. ``sema_init()`` replaces a
caller-facing inline function and becomes an ordinary export.
``sem_last_holder()`` remains an internal, unexported function.

Rust fallback builds keep ``CONFIG_RUST_SEMAPHORE=n`` and compile the original
inline initializer and C holder query. C-only builds use the same C paths.
PREEMPT_RT keeps the Rust semaphore implementation enabled because counting
semaphores remain available on real-time kernels.

State behavior
--------------

Rust stores the requested count, clears the first-waiter pointer, and clears
the optional last holder. It then calls the C helper that constructs the raw
spinlock and initializes its lockdep map.

When ``CONFIG_DETECT_HUNG_TASK_BLOCKER`` is enabled, the holder query calls
the C atomic read helper. Otherwise Rust returns zero without touching the
absent field.

The focused KUnit case checks an initialized count of three, an empty waiter
list, a zero holder, a successful non-blocking acquisition, the decremented
count, and the restored count and holder state after release.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* Native, fallback, C-only, KASAN, and PREEMPT_RT KUnit runs at SMP1 and
  SMP4.
* Three consecutive Native SMP4 semaphore runs.
* Native, KASAN, and PREEMPT_RT adjacent lock and wait suites.
* Symbol ownership, export class, unresolved-symbol, and external module ABI
  checks.
* Disassembly checks for count construction, waiter and holder clearing, the
  raw-lock helper call, and both holder-query paths.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, five targeted ``W=1`` builds,
  changed-line clang-format, strict checkpatch, and ``git diff --check``.

Validation record
-----------------

The five production builds passed. The ten focused production boots passed
70 of 70 cases. Native, fallback, C-only, KASAN, and PREEMPT_RT each passed
seven cases at SMP1 and SMP4. Native SMP4 also passed two additional runs,
for three consecutive runs and 21 of 21 cases.

``semaphore_test_state_construction()`` checked the initial count, empty
waiter list, zero holder, non-blocking acquisition, count decrement, and
count and holder restoration after release.

Native SMP4 adjacent runs passed 73 of 73 selected cases. KASAN SMP4 adjacent
runs passed 81 of 81 cases. The KASAN configuration enabled
``CONFIG_DETECT_HUNG_TASK`` and ``CONFIG_DETECT_HUNG_TASK_BLOCKER``, so the
atomic holder-read helper ran in production and focused tests. PREEMPT_RT
with lockdep SMP4 passed 65 of 65 applicable adjacent cases. Its ``rw*``
filter produced an empty KTAP set because queued-lock KUnit depends on non-RT
locking.

No focused or adjacent KUnit log contains a KASAN report, lockdep complaint,
``BUG``, warning, Oops, RCU stall, or panic.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define both state
entries. Their C semaphore objects define neither. Fallback and C-only C
semaphore objects define ``sem_last_holder()`` and retain the inline
initializer.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list ``sema_init()`` as
an ordinary ``EXPORT_SYMBOL`` entry. They contain no ``sem_last_holder()``
record. Fallback and C-only files contain no Rust state export. No kernel
image has an unresolved semaphore entry, and no Rust GPL export header
contains either state name.

Five proprietary external modules built. Native, KASAN, and PREEMPT_RT
imported ``sema_init()`` from the kernel. Fallback and C-only compiled
without a native state entry and exercised their inline implementations in
the focused KUnit boots.

Native disassembly checks the count store, the first-waiter NULL store, and
the direct raw-spinlock and lockdep helper call. KASAN disassembly checks the
conditional holder clear and the call to the atomic holder-read helper.

The KASAN build emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``. Rustfmt, Clippy, Rustdoc, five targeted
``W=1`` builds, changed-line clang-format, strict checkpatch, focused Sphinx,
and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The semaphore count, waiter, or holder layout changes.
* Raw-spinlock or lockdep initialization moves to a different helper.
* Hung-task blocker accounting changes the holder-read contract.
* Rust stops defining either state entry.
* A fallback or C-only caller starts to use a native Rust semaphore state
  symbol.
* The ordinary export class or unexported holder access changes.
* Another architecture or debug configuration passes the complete validation
  gate.
