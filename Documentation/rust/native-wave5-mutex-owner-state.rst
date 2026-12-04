.. SPDX-License-Identifier: GPL-2.0

Wave 5 mutex owner state ownership
==================================

Scope
-----

This package moves mutex construction, debug destruction, and managed-device
destruction registration to native Rust. It starts Stage B of Wave 5.

Direct entries
--------------

The package adds these production entries:

* ``__mutex_init()``
* ``mutex_destroy()`` when ``CONFIG_DEBUG_MUTEXES=y``
* ``__devm_mutex_init()`` when ``CONFIG_DEBUG_MUTEXES=y``

Rust also owns the internal ``devm_mutex_release()`` callback. C callers enter
the public entries directly. No C initialization or destruction wrapper calls
a Rust adapter.

Rust owns these construction and destruction decisions:

* Owner, wait-lock, first-waiter, optimistic-spin, and debug initialization
  order.
* Optional lockdep map initialization.
* Managed-device callback selection and registration.
* Destruction rollback after managed-device registration failure.
* Locked-state warning dispatch and final debug-magic clear.

Retained boundary
-----------------

``rust/kernel/mutex_core.rs`` owns the production entry bodies and failure
recovery.

C retains these narrow shared-layout and platform primitives:

* Atomic owner storage initialization.
* Raw-spinlock and optimistic-spin initialization.
* Mutex debug initialization.
* Freed-lock validation and lockdep map initialization.
* Devres allocation, action registration, teardown, and device lifetime.
* Locked-state diagnostic delivery.
* Export metadata for the public entries.

The retained primitives do not select initialization order, choose the
managed-device callback, or decide rollback after a registration error.

Mode behavior
-------------

Native Rust builds use Rust definitions of ``__mutex_init()``,
``mutex_destroy()``, and ``__devm_mutex_init()``. The C objects retain only
helper primitives and export metadata.

Rust-enabled fallback builds keep ``CONFIG_RUST_MUTEX=n`` and use the complete
C implementation. C-only builds use the same implementation.

``__mutex_init()`` retains its ordinary export. ``mutex_destroy()`` and
``__devm_mutex_init()`` retain GPL exports. The internal
``devm_mutex_release()`` callback is not exported.

Failure behavior
----------------

Managed-device registration uses ``__devm_add_action()`` directly. Rust
registers ``devm_mutex_release()`` as the teardown callback.

If registration fails, Rust calls the same destroy callback before it returns
the error. This preserves the original ``devm_add_action_or_reset()`` contract
without delegating the rollback decision to a C wrapper.

The focused suite initializes, queries, and destroys a mutex. In debug-mutex
builds it also checks successful device teardown and injected registration
failure. The failure case requires an ``-ENOMEM`` result, an unlocked mutex,
and a cleared debug magic.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep.
* SMP1 and SMP4 boots for every focused configuration.
* Mutex, lock, wait, and device-resource adjacent suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly checks for direct initialization, rollback, and callback
  selection.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, clang-format, strict
  checkpatch, and ``git diff --check``.

Validation record
-----------------

The eight focused production boots passed 82 of 82 cases. Native, fallback,
and C-only passed ten cases at SMP1 and SMP4. KASAN with
``CONFIG_DEBUG_MUTEXES`` and ``CONFIG_DEBUG_LOCK_ALLOC`` passed eleven cases
at SMP1 and SMP4. The extra case injected an ``-ENOMEM`` managed-device
registration failure and verified rollback.

Native SMP4 adjacent suites passed 70 of 70 cases. KASAN SMP4 adjacent suites
passed 78 of 78 cases. PREEMPT_RT with lockdep SMP4 passed 64 of 64 adjacent
cases. The logs contain no KASAN report, lockdep complaint, ``BUG``, warning,
Oops, RCU stall, or panic.

Native ``rust/kernel.o`` defines ``__mutex_init()``.
``kernel/locking/mutex.o`` and ``kernel/locking/mutex-debug.o`` define no
migrated public body. Debug-enabled KASAN Rust also defines
``mutex_destroy()`` and ``__devm_mutex_init()``. The internal
``devm_mutex_release()`` callback is not exported. Fallback and C-only objects
retain the complete C entry implementations.

``Module.symvers`` records ``__mutex_init()`` as ``EXPORT_SYMBOL`` and records
``mutex_destroy()`` and ``__devm_mutex_init()`` as
``EXPORT_SYMBOL_GPL`` in debug-mutex configurations. External ordinary and
GPL module probes pass. The GPL probe imports all three migrated entries from
the KASAN image.

Disassembly confirms direct initialization helper calls, the first-waiter
store, debug destruction, direct ``__devm_add_action()`` registration with the
Rust callback, and the rollback debug-magic clear. The KASAN build emits one
existing objtool noreturn warning for ``rust_maple_tree_store_complex()``.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, strict checkpatch, focused Sphinx, and ``git diff --check``
pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The mutex owner, wait-list, spin-queue, or debug-magic layout changes.
* Lockdep initialization requires a different validation contract.
* Devres action registration changes its allocation or rollback behavior.
* Rust stops defining one of the three public entries.
* A C helper starts to choose initialization order, callback identity, or
  rollback.
* The ordinary or GPL export classes change.
* Fallback or C-only code starts to use a native Rust mutex-state symbol.
* Another architecture or debug configuration passes the complete validation
  gate.
