.. SPDX-License-Identifier: GPL-2.0

Wave 5 signal queue state
=========================

Scope
-----

This package moves signal-set membership, signal-set construction,
pending-signal initialization, and signal-number validation into native Rust.
It is the first production package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_SIGNAL_QUEUE_STATE`` as a Rust suboption. The
option depends on ``CONFIG_RUST`` and defaults to enabled. The original C
inline definitions remain complete when the option is disabled or Rust is
unavailable.

Direct entries
--------------

The package moves these production entries:

* ``sigaddset()``.
* ``sigdelset()``.
* ``sigismember()``.
* ``sigisemptyset()``.
* ``sigemptyset()``.
* ``sigfillset()``.
* ``init_sigpending()``.
* ``valid_signal()``.

Built-in callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C inline definitions.

Module ABI
----------

These entries were static inline functions and had no symbol ABI. Built-in
callers select external Rust definitions when the option is enabled.

Loadable modules select the original inline C definitions. This keeps existing
and newly built modules free of new symbol imports. A proprietary module that
calls all eight entries builds against native, fallback, C-only, KASAN,
PREEMPT_RT, and production configurations. It imports none of the eight entry
symbols.

Rust ownership
--------------

Rust owns these production decisions:

* Signal-bit selection and membership tests.
* Set and clear decisions.
* Empty-set and full-set word construction.
* Empty-set classification.
* Pending-signal initialization order.
* The valid signal-number boundary.
* Test-only pending-initialization failure injection.

C retains these shared layouts and primitives:

* Signal-set and pending-signal layouts.
* The architecture signal-number constants.
* Architecture signal-set override macros.
* The intrusive list-head initialization primitive.
* Signal locks, queue storage, delivery, and wakeup.
* Export metadata and the complete inline fallback.

The helper initializes one intrusive list head. It does not choose a public
entry result or forward an entry to an obsolete C body.

Signal sets
-----------

``sigaddset()`` and ``sigdelset()`` select one word and bit from the signal
number. They set or clear that bit without atomic operations, which preserves
the original signal-set contract.

``sigismember()`` tests the selected bit. ``sigisemptyset()`` ORs all backing
words through an all-zero classification. ``sigemptyset()`` and
``sigfillset()`` write every backing word.

The implementation uses the bindgen-visible ``_NSIG`` constant and the
architecture-provided ``sigset_t`` layout. It does not duplicate either value
in Rust.

Pending initialization
----------------------

``init_sigpending()`` clears the pending signal set and initializes the
intrusive list head in the original order. The list-head write remains a C
primitive because the layout and list contract belong to ``linux/list.h``.

``valid_signal()`` accepts zero and every encoded signal through ``_NSIG``.
Values above that boundary are invalid. Zero remains valid because existing
callers use it to represent no signal.

Failure behavior
----------------

A focused test checkpoint can stop ``init_sigpending()`` after the signal set
is cleared and before the list head is initialized. The stale list state
remains observable. A later normal initialization clears the set and installs
an empty list head.

The injection is task-scoped and compiled only for the KUnit configuration.
Production objects contain no selector and no failure branch.

Focused tests
-------------

``CONFIG_SIGNAL_QUEUE_STATE_KUNIT_TEST`` adds the ``signal_queue_state``
suite. Common cases cover empty and full sets, every valid signal, set and
clear operations, pending initialization, the complete validation boundary,
and four-worker bit operations.

Native cases also verify forced initialization failure and recovery. SMP1 runs
skip only the concurrency case.

Adjacent tests
--------------

The adjacent SMP4 matrix runs the signal structure, retarget, exit, wake,
completion, send, prepare, dequeue, pending recalculation, queue state, and
delivery suites. It covers the signal state machines that consume and update
the migrated sets.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and
LLD 21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3 runs the focused,
adjacent, and production boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 5 pass, 1 skip
     - 6 pass
   * - Fallback
     - 4 pass, 1 skip
     - 5 pass
   * - C-only
     - 4 pass, 1 skip
     - 5 pass
   * - KASAN
     - 5 pass, 1 skip
     - 6 pass
   * - PREEMPT_RT with lockdep
     - 5 pass, 1 skip
     - 6 pass

The ten focused boots pass 51 cases with five expected SMP1 concurrency
skips. No focused case fails. KASAN logs contain no sanitizer report. The
PREEMPT_RT lockdep logs contain no lock dependency complaint. No focused log
contains a BUG, Oops, RCU stall, panic, or unexpected lock warning.

The five adjacent SMP4 boots pass 132 cases with no skips. Every selected
signal suite passes in every configuration.

The production image disables ``CONFIG_SIGNAL_QUEUE_STATE_KUNIT_TEST``. It
contains no queue-state test object, suite, or selector. ``rust/kernel.o``
defines all eight production entries. The proprietary header ABI module
imports none of them, loads successfully, and returns status zero.

No new production entry or helper is exported. Fallback and C-only retain the
inline definitions. The module ABI retains the original inline behavior.

Reverse disassembly shows direct bit selection and membership, full-word set
construction, empty classification, pending-set clearing with the retained
list-head primitive, and the ``_NSIG`` validation boundary without a test
selector.

The production helper delta is one C list-head primitive. The adapter count is
zero.

Targeted ``W=1`` builds for the changed signal, test, and Rust objects pass in
all five configurations. The changed Rust file passes rustfmt, Clippy, and
Rustdoc. Focused Sphinx reports only the existing ``kernel-docs`` document and
``getting_llvm`` label warnings. Changed-line clang-format, the Kconfig symbol
scan, and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The signal-set or pending-signal layout changes.
* The encoded signal count or word size changes.
* Empty or full set semantics change.
* Pending initialization order changes.
* The valid signal-number boundary changes.
* Loadable modules stop using the inline fallback.
* A production entry becomes exported.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the built-in entries.
* A fallback or C-only built-in caller starts to use a native helper.
