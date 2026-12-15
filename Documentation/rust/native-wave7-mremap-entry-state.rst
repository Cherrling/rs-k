.. SPDX-License-Identifier: GPL-2.0

Wave 7 native mremap entries
============================

Scope
-----

This package closes the remaining C operation adapters in ``mm/mremap.c``.
``CONFIG_RUST_MREMAP_ENTRY_STATE`` selects the direct-entry configuration
after the eight lower-level mremap state-machine options and
``CONFIG_RUST_VMA_MODIFY_STATE`` are enabled.

Rust directly defines eight production symbols:

* ``copy_vma_and_data()``
* ``move_vma()``
* ``move_page_tables()``
* ``move_pgt_entry()``
* ``mremap_to()``
* ``mremap_at()``
* ``remap_move()``
* ``do_mremap()``

The package removes these eight component adapters from direct-entry builds:

* ``rust_mremap_copy()``
* ``rust_mremap_move()``
* ``rust_mremap_to()``
* ``rust_mremap_resize()``
* ``rust_mremap_entry()``
* ``rust_mremap_batch()``
* ``rust_move_pgt_entry()``
* ``rust_move_page_tables()``

The component options remain the lower-level fallback switches. Disabling
``CONFIG_RUST_MREMAP_ENTRY_STATE`` restores the C wrappers that call the
enabled component adapters. Disabling a component option restores its
complete C implementation. C-only builds disable every Rust option.

Rust ownership
--------------

``rust/kernel/mremap_entry_state.rs`` defines all eight direct entries. Each
entry constructs the retained state for one operation and dispatches to the
existing Rust state machine:

.. list-table::
   :header-rows: 1

   * - Production entry
     - Rust state machine
   * - ``copy_vma_and_data()``
     - ``mremap_copy``
   * - ``move_vma()``
     - ``mremap_move``
   * - ``move_page_tables()``
     - ``move_page_tables``
   * - ``move_pgt_entry()``
     - ``move_pgt_entry``
   * - ``mremap_to()``
     - ``mremap_to``
   * - ``mremap_at()``
     - ``mremap_resize``
   * - ``remap_move()``
     - ``mremap_batch``
   * - ``do_mremap()``
     - ``mremap_entry``

Rust owns entry dispatch and result propagation. The component modules keep
their validation order, state transitions, rollback, accounting, page-table
movement, and final result selection. The new entry layer does not duplicate
those state machines.

Two new C helpers initialize shared layouts:

* ``rust_helper_mremap_entry_state_copy()`` initializes the copy state,
  including its source VMA, address range, destination, and output pointer.
* ``rust_helper_mremap_entry_state_pt()`` initializes the page-table
  range-move state with its control object.

The other six entries construct their retained state directly in Rust. The
``remap_move()`` entry uses the existing
``rust_helper_mremap_batch_state_init()`` helper before it calls the batch
state machine.

Retained C boundary
-------------------

The two new helpers initialize layout only. They do not select an operation,
change a range, move a page-table entry, link a VMA, or choose a return value.

The existing component helper families remain in C. They expose one field
access, predicate, lock operation, architecture page-table operation, memory
accounting step, callback, or other retained primitive. These helpers depend
on MM, VMA, page-table, TLB, reverse-map, userfaultfd, and architecture state.
Rust retains ownership of the operation branches that call them.

The complete boundary table, ownership rules, tests, risks, and exit
conditions are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. ``copy_vma_and_data()`` initializes the retained copy and page-table state,
   then enters the copy state machine.
2. ``move_vma()`` creates the move state directly and enters move
   preparation, accounting, copy, source release, and return selection.
3. ``move_pgt_entry()`` creates the entry-move state directly and enters
   rmap locking and PMD or PUD dispatch.
4. ``move_page_tables()`` initializes the range state, then enters PUD, PMD,
   PMD-split, and PTE movement.
5. ``mremap_to()`` creates the destination state directly and enters fixed
   destination release, source reload, shrink, and final move ordering.
6. ``mremap_at()`` creates the resize state directly and enters no-resize,
   shrink, in-place expansion, and moving expansion ordering.
7. ``remap_move()`` initializes the iterator and range state, then enters
   multi-VMA preparation and fixed-target movement.
8. ``do_mremap()`` creates the syscall-entry state directly and enters
   validation, mmap locking, source preparation, operation dispatch, unlock,
   populated expansion, and userfaultfd notification.

The direct entry layer adds no preemption, locking, publication, or cleanup
step. The caller must meet the original mmap write-lock, VMA, iterator,
alignment, range, page-table, and architecture contracts.

The KUnit failure controls run before entry dispatch. Page-table and copy
rollback cases then use the existing state machines to restore the source
range and data.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
``rust/kernel.o`` objects define all eight direct entries. Their
``mm/mremap.o`` objects define none of the entries and exactly two new
helpers.

Fallback and non-direct KASAN ``mm/mremap.o`` objects define all eight C
entries and no direct Rust entry. Their Rust objects define all eight
component adapters. The two new helpers are absent.

C-only ``mm/mremap.o`` objects define all eight complete C entries. The new
helpers, direct Rust entries, and component adapters are absent.

All eight production entries keep their original unexported symbol class.
The automatic Rust GPL exporter is suppressed for the eight entries and four
KUnit controls. Native, KASAN Native, KCSAN, PREEMPT_RT, Production, and
C-only images contain no direct entry or old adapter in ``Module.symvers``.
Fallback and non-direct KASAN retain the eight adapter exports from their
component configurations.

Native and Production disassembly contains complete Rust bodies for all eight
entries and no call to an old adapter. Fallback disassembly contains the eight
C entries and one call from each wrapper to its matching adapter.

An external module that references all eight entries fails modpost in Native,
Fallback, and Production builds. The module ABI remains unchanged despite the
object ownership change.

Testing
-------

``CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST`` registers the
``mremap-entry-state`` suite. It contains six cases:

1. Rejection of misaligned addresses, invalid flags, zero length, and a fixed
   destination without ``MREMAP_MAYMOVE``.
2. Shrink, no-resize, and in-place expansion through the direct entry chain.
3. A PMD-aligned move that verifies data and VMA bounds, followed by injected
   ``move_pgt_entry()`` failure and successful retry.
4. Independent failure injection at the direct entry boundaries. Every failure
   returns the expected error and preserves the source mapping.
5. A failed page-table move, reverse rollback, restored data, and successful
   retry.
6. Four kernel threads that share one address space. Each worker moves a
   populated page 16 times while the test checks count, data, and map-count
   invariants.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed five cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all six cases. The eight focused starts
passed 44 cases with four expected concurrency skips.

All seven non-production configurations passed the complete userspace
``mremap_test`` suite. Each SMP4 run planned 26 cases and reported 23 passes,
three expected failures, and zero ordinary failures. The guest used 6 GiB of
memory so the source and destination 2 GiB mappings could exist together.

Native passed the focused suite and the adjacent KUnit suites ``vma_state``,
``exit_mmap``, ``mmap-entry-state``, ``brk-entry-state``,
``vma-region-state``, ``vma-modify-state``, ``vma_unmap``, and ``dup_mmap``.

Production SMP1 and SMP4 reached only the expected missing-root-filesystem
panic.

Validation gate
---------------

All eight package configurations passed ``LLVM=1 W=1`` without source
warnings or errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The focused, adjacent, userspace, and production logs reported no unexpected
BUG, warning, KASAN report, KCSAN report, lock diagnostic, kernel Oops, or
call trace. Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
clang-format, strict checkpatch, and ``git diff --check`` passed on the
package source.

Risks
-----

The ABI risk is a wrong symbol linkage, enum width, conditional declaration,
or return conversion. The layout risk is a mismatch between a Rust-created
state and a retained C helper. The ordering risk is an entry that changes a
range or publishes a page-table entry before the selected state machine
permits it.

The integration risk is a direct entry that bypasses its existing component
state machine or leaves an adapter in a direct-entry object. The concurrency
risk is a fixed-target move, rollback, accounting update, or source release
that loses data when four callers share one address space.

Review conditions
-----------------

Reopen this package if an entry signature, enum width, return type, or lock
contract changes.

Reopen this package if a direct entry starts selecting lower-level copy,
move, page-table, resize, batch, or syscall policy instead of delegating to
its component state machine.

Reopen this package if C starts selecting an operation branch, rollback
order, destination, or result.

Reopen this package if an old adapter remains in a direct-entry object or if
a direct entry becomes a module export.

Reopen this package if Fallback or C-only stops defining all eight entries.

The exit condition is eight direct Rust definitions, no direct-entry C entry
or old adapter, two documented new helpers, complete fallbacks, unchanged
unexported symbols and module ABI, and a clean focused, adjacent, diagnostic,
documentation, symbol, and production-boot matrix.
