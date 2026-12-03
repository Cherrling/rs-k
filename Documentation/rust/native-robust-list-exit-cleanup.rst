.. SPDX-License-Identifier: GPL-2.0

Native robust-list exit cleanup
===============================

Scope
-----

``robust-list-exit-cleanup`` is the second optional Wave 4 follow-up
package. Rust directly defines the production ``exit_robust_list()`` and
``compat_exit_robust_list()`` entries.

Rust owns list-head acquisition, offset acquisition order, pending-entry
selection, entry traversal, duplicate suppression, circular-list limits,
rescheduling, futex-death calls, and early-return policy.

The complete C implementation remains under
``#ifndef CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT``. Disabling the option selects
the historical native and compat cleanup walkers.

Exit transition
---------------

The native walker reads the registered list head, list offset, and pending
entry in order. It returns without processing on any user-copy failure.

For each entry, Rust reads the next link before processing the current
futex. A pending entry already present in the list is skipped once. A
futex-death error stops cleanup immediately.

The walker advances the entry and modifier, applies the historical traversal
limit, and yields between entries. A pending entry outside the list is
processed only after the main walk finishes.

The compat walker has the same order. C converts 32-bit user pointers and
computes 32-bit futex addresses. Rust still controls the traversal state and
every return decision.

C retains user-copy primitives, pointer conversion, futex death processing,
task and futex layouts, rescheduling, and complete fallback definitions.

Failure injection
-----------------

``CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST`` enables 16 stage counters and
one one-shot checkpoint for each stage. Test controls also expose a pure
traversal plan for limit, pending, next-fetch failure, and death-failure
decisions.

The no-list native, compat, and concurrent task cases run with either the C
implementation or the native Rust implementation selected. Plan, counter,
transition, and failure cases run only with the native implementation.

Validation gate
---------------

The unit must pass:

* Native, KASAN, and PREEMPT_RT with lockdep KUnit runs with eight cases on
  SMP1 and SMP4.

* Fallback and C-only KUnit runs with three behavior cases on SMP1 and SMP4.

* Native and compat no-list cleanup, four concurrent cleanup workers,
  traversal limits, pending de-duplication, fetch and death failures, and
  all 16 checkpoints.

* Native, fallback, C-only, KASAN, and PREEMPT_RT production boots on SMP1
  and SMP4.

* Symbol placement, export class, module ABI, and disassembly.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Risk
----

A wrong pending comparison processes the same futex twice. A wrong next-link
read order can process a corrupted next entry before the current entry.

A missing limit keeps cleanup in a circular user list. A wrong death error
policy can continue cleanup after the first unrecoverable user-memory
failure. A wrong compat conversion targets the wrong user futex word.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* Robust-list layout, modifier bits, pending-entry rules, or traversal limit
  change.

* Native or compat user-pointer conversion, futex death, rescheduling, or
  error policy changes.

* Task exit order or futex cleanup lifetime changes.

* Kernel Rust gains safe direct interfaces for a retained user-copy or futex
  primitive.
