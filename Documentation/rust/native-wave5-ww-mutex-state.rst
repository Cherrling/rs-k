.. SPDX-License-Identifier: GPL-2.0

Wave 5 wound/wait mutex state ownership
=======================================

Scope
-----

This package moves wound/wait mutex construction, debug destruction, and
status selection from header inline C to native Rust. It continues Stage B of
Wave 5 after the mutex owner-state package.

Direct entries
--------------

The package adds these production entries:

* ``ww_mutex_init()``
* ``ww_mutex_destroy()``
* ``ww_mutex_is_locked()``

C callers enter the Rust bodies directly. The C fallback and ``CONFIG_PREEMPT_RT``
inline definitions remain available when ``CONFIG_RUST_MUTEX`` is disabled.

Rust owns these wound/wait state decisions:

* Base mutex initialization with the class mutex name and key.
* Acquire-context reset after base initialization.
* Debug class association.
* Debug mutex destruction selection.
* Locked-state selection through the base mutex.

Retained boundary
-----------------

``rust/kernel/mutex_core.rs`` owns the three production entry bodies. The
entries call the native Rust mutex initialization, destruction, and status
entries introduced by the preceding mutex package.

C retains these shared-layout and protocol boundaries:

* ``struct ww_mutex``, ``struct ww_class``, and acquire-context layouts.
* Wound/wait ordering, waiter lists, lockdep maps, and scheduler behavior.
* The PREEMPT_RT rtmutex representation and its inline header entries.
* Caller-facing annotations and ordinary export metadata.

The retained C code does not choose the class association, context reset,
debug destruction, or status query used by the native entries.

Mode behavior
-------------

Native Rust builds use Rust definitions of ``ww_mutex_init()``,
``ww_mutex_destroy()``, and ``ww_mutex_is_locked()``. Fallback and C-only
builds compile the original header inline definitions. PREEMPT_RT keeps
``CONFIG_RUST_MUTEX`` disabled and retains the complete inline C behavior.

The three entries become ordinary exports because they replace caller-facing
inline functions. Internal base mutex helpers retain their existing export
classes.

State behavior
--------------

Initialization preserves the class mutex name and key, resets ``ww->ctx`` to
NULL, and stores ``ww_class`` only when wound/wait debug validation requires
it.

Destruction calls ``mutex_destroy()`` in debug-mutex builds and remains a
no-op otherwise, matching the original inline definition. The status query
reads the portable base mutex state.

The existing integration test exercises context acquisition, blocking and
non-blocking wait/wound operations, unlocked and locked queries, and final
destruction. A focused state case checks context reset, debug class and magic
state, unlocked status, and debug magic clear after destruction.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep builds.
* Native, fallback, C-only, and KASAN KUnit runs at SMP1 and SMP4.
* Mutex, lock, wait, and completion adjacent suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly checks for base initialization, context reset, debug class
  association, and destruction selection.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, clang-format, strict
  checkpatch, and ``git diff --check``.

Validation record
-----------------

The eight focused production boots passed 90 of 90 cases. Native, fallback,
and C-only passed eleven cases at SMP1 and SMP4. KASAN with
``CONFIG_DEBUG_MUTEXES`` and ``CONFIG_DEBUG_LOCK_ALLOC`` passed twelve cases
at SMP1 and SMP4.

``mutex_test_ww_state`` verified a null acquire-context pointer after
initialization, unlocked status, debug class and base magic state, and debug
magic clear after destruction. The existing wait/wound integration case
continued to pass at both CPU counts.

Native SMP4 adjacent suites passed 70 of 70 cases. KASAN SMP4 adjacent suites
passed 78 of 78 cases. PREEMPT_RT with lockdep SMP4 passed 64 of 64 adjacent
cases. No log contains a KASAN report, lockdep complaint, ``BUG``, warning,
Oops, RCU stall, or panic.

Native and KASAN ``rust/kernel.o`` objects define all three wound/wait state
entries. Their C mutex objects define none. Fallback and C-only builds compile
the original inline definitions. The three entries appear as
``EXPORT_SYMBOL`` in native and KASAN ``Module.symvers``.

A non-GPL external module imports all three entries from native and KASAN.
A GPL-licensed build compiles the inline fallback implementation against
fallback and C-only. Native disassembly shows base mutex initialization,
context reset, debug class association, debug destruction selection, and the
base owner query. The KASAN build emits one existing objtool noreturn warning
for ``rust_maple_tree_store_complex()``.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, strict checkpatch, focused Sphinx, and ``git diff --check``
pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The wound/wait mutex, class, or acquire-context layout changes.
* The class mutex name or key source changes.
* Debug class association or debug magic validation changes.
* Rust stops defining one of the three public entries.
* A fallback or C-only caller starts to use a native Rust wound/wait state
  symbol.
* The ordinary export class changes.
* Another architecture or debug configuration passes the complete validation
  gate.
