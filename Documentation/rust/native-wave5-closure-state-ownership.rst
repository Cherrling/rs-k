.. SPDX-License-Identifier: GPL-2.0

Wave 5 closure state ownership
==============================

Scope
-----

This package moves the remaining inline closure state and construction entry
points to native Rust. It completes Rust ownership of every public closure
entry in the native configuration.

The package contains seven new direct production entries:

* ``closure_nr_remaining()``
* ``closure_set_stopped()``
* ``closure_get()``
* ``closure_get_not_zero()``
* ``closure_init()``
* ``closure_init_stack()``
* ``closure_init_stack_release()``

Rust also retains the nine previously migrated lifecycle, synchronization,
timeout, and debug entries.

Entry ownership
---------------

Rust owns closure construction with one running reference. It owns parent
acquisition, callback clearing, the ``closure_get_happened`` transition,
running-state removal, unconditional and conditional reference acquisition,
remaining-count projection, stack construction, and release-ordered stack
construction. C callers enter Rust directly. There is no C forwarding wrapper.

``closure_init()`` performs the original operation order. It clears the
callback, stores and acquires the parent, initializes the count and observation
flag, registers debug state, and records the caller instruction pointer.
``closure_init_stack()`` and ``closure_init_stack_release()`` clear the shared
layout, install the initializer, and set the stack magic value in debug builds.

The seven new entries use ordinary exports because they replace caller-facing
inline functions. All sixteen closure entries remain ordinary non-GPL exports.

Retained boundary
-----------------

``rust/kernel/closure.rs`` owns all sixteen production entry bodies and every
remaining-count decision.

``include/linux/closure-rust.h`` and ``lib/closure.c`` retain only these shared
layout, architecture, scheduler, and diagnostic primitives:

* Atomic reads, plain and release-ordered stores, additions, subtractions,
  increments, compare-exchanges, and acquire-ordered try-compare-exchanges.
* Whole-layout clearing for stack closures.
* The acquire barrier after a zero-count observation.
* Guard-bit and inconsistent-zero warnings.
* Lock-less list insertion, detached-chain deletion, and list operations.
* Workqueue initialization and submission.
* Task state, scheduling, timeout scheduling, RCU read locking, and wakeup.
* Debug-list registration, removal, storage, and debugfs inspection.
* The fatal diagnostic for an invalid debug-mode increment.

These helpers do not select a count transition, admit or reject a conditional
reference, acquire a parent, choose an initializer, or decide the time at
which a stack closure becomes active.

Native builds exclude the seven C inline bodies through
``CONFIG_RUST_CLOSURE``. A Rust-enabled fallback build keeps
``CONFIG_RUST_CLOSURE=n`` and uses the complete C implementation. C-only builds
retain the same implementation.

Failure behavior
----------------

``closure_test_state_entrypoints`` verifies parent acquisition, conditional
reference admission, running-state removal, final child retirement, and parent
release. ``closure_test_stack_state`` fills the closure with a nonzero pattern
before each stack initializer and verifies full clearing, the initializer,
parent clearing, and the debug stack magic.

The four-worker concurrent case performs 10000 unconditional reference cycles
and 10000 conditional reference cycles per worker. All 80000 guarded cycles
must preserve a live count.

The debug build preserves the original fatal ``BUG_ON()`` behavior for an
invalid increment. The KUnit suite exercises valid construction and reference
paths so a deliberate fatal condition cannot terminate the test kernel.

Validation gate
---------------

The package must pass these checks:

* Native debug, Rust fallback debug, C-only debug, KASAN debug, and
  PREEMPT_RT with lockdep and without the debug closure layout.
* SMP1 and SMP4 boots for every configuration.
* Twelve focused closure cases on every boot.
* Native SMP4 adjacent reference, lock, list, wait, completion, and workqueue
  suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly review and C helper delta review.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The ten production boots passed all twelve focused cases, for 120 passing
cases. Native, fallback, C-only, and KASAN used the debug closure layout.
PREEMPT_RT with lockdep used the non-debug layout. No log contains a KASAN
report, lockdep complaint, ``BUG``, warning, Oops, RCU stall, or panic.

Native SMP4 adjacent and cross-layer KUnit passed 126 cases:

* ``kref`` 4 and ``lockref`` 6.
* ``llist`` 4, ``list-kunit-test`` 39, ``hlist`` 18, and ``klist`` 11.
* ``swait`` 5, ``rcuwait`` 8, ``completion`` 6, ``waitqueue`` 18, and
  ``wait_bit`` 7.

Native ``rust/kernel.o`` defines all sixteen closure entries. Native
``lib/closure.o`` defines none of them. Fallback and C-only objects define the
nine out-of-line entries and compile the seven state entries inline.

``Module.symvers`` records all sixteen entries as ``EXPORT_SYMBOL``. None of
these entries appears in a generated Rust GPL export header. The native
non-GPL module resolves all sixteen entries. The fallback and C-only GPL
modules import the nine out-of-line entries and use inline state operations.

Disassembly confirms direct Rust count masking, running-state subtraction,
debug increment validation, and the acquire compare-exchange loop.
``closure_get_not_zero()`` uses wrapping addition to preserve the original C
unsigned arithmetic instead of introducing a Rust overflow trap.
``closure_init_stack()`` clears the complete shared layout, installs
``CLOSURE_REMAINING_INITIALIZER``, and writes the stack magic in debug builds.

The KASAN build emits one existing objtool noreturn warning for
``rust_maple_tree_store_complex()``. It is outside the closure helper delta.
Runtime KASAN boots contain no report.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, changed-line
clang-format, and ``git diff --check`` pass. Strict checkpatch found no
defects after excluding its export-placement warning for Rust-defined
functions and ``AVOID_BUG`` for the retained fatal reference diagnostic.
Focused Sphinx generation emits one existing ``../process/kernel-docs``
cross-reference warning.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* The closure layout, state encoding, debug magic, or guard-bit mask changes.
* Atomic ordering, compare-exchange, or fatal diagnostic semantics change.
* Parent acquisition or initialization order changes.
* Rust stops defining a closure public entry.
* A C helper starts to choose a count transition, admission, parent
  acquisition, or initializer.
* A fallback object starts to use a Rust closure symbol.
* The ordinary export class or C export metadata changes.
* Another architecture or debug-layout configuration passes the complete
  validation gate.
