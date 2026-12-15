.. SPDX-License-Identifier: GPL-2.0

Wave 7 native VMA modification entries
======================================

Scope
-----

This package closes the remaining C operation adapters around VMA copying,
expansion, splitting, shrinking, modification, and structural merge
commitment. ``CONFIG_RUST_VMA_MODIFY_STATE`` selects the direct-entry
configuration after the six underlying VMA state-machine options are enabled.

Rust directly defines seven production symbols:

* ``copy_vma()``
* ``vma_expand()``
* ``split_vma()``
* ``__split_vma()``
* ``vma_shrink()``
* ``vma_modify()``
* ``commit_merge()``

The six removed component adapters are ``rust_vma_copy()``,
``rust_vma_expand()``, ``rust_vma_split()``, ``rust_vma_shrink()``,
``rust_vma_modify()``, and ``rust_vma_merge_commit()``. The two split entries
share one adapter because they differ only in the maximum-map-count check.

The existing component options remain the lower-level fallback switches.
Disabling ``CONFIG_RUST_VMA_MODIFY_STATE`` restores the C wrappers that call
the enabled component adapters. Disabling the component options restores the
complete C implementations. C-only builds disable every Rust option.

Rust ownership
--------------

``rust/kernel/vma_modify_state.rs`` defines the seven direct entries. Each
entry selects the retained operation and error result, then dispatches to the
existing Rust state machine for copying, expansion, splitting, shrinking,
modification, or structural commit.

Rust owns the final entry ABI, the operation selection, the split map-count
policy, and the error conversion. ``split_vma()`` enables the map-count check.
``__split_vma()`` disables it. ``vma_modify()`` returns an error pointer when
the modification cannot prepare the range. The integer entries return zero or
the original negative error value. ``copy_vma()`` returns the merged or newly
inserted VMA, or a null pointer after failure cleanup.

The six component modules keep ownership of their existing lower-level state
machines. The direct-entry module does not duplicate their merge, split,
shrink, copy, or commit policy.

One shared layout remains in ``include/linux/vma-copy-rust.h``. The direct
``copy_vma()`` entry calls one C helper,
``rust_helper_vma_modify_state_init()``, to populate the retained
iterator and merge layout from the original arguments. C does not choose the
copy, merge, or cleanup path.

Retained C boundary
-------------------

The package adds one named helper,
``rust_helper_vma_modify_state_init()``. It initializes one copy request
state and sets the merge state's iterator pointer. It does not inspect source
policy, select a destination, merge, duplicate, link, or clean up a VMA.

The existing component helper families remain in C. They expose VMA and merge
field access, VMA flag operations, write-lock primitives, iterator operations,
maple-tree preallocation, VMA allocation, policy and anonymous-VMA callbacks,
file operations, reverse-map updates, huge-page adjustment, merge completion,
and debug validation.

The C ``vma_modify_flags()``, ``vma_modify_name()``, ``vma_modify_policy()``,
and ``vma_modify_flags_uffd()`` constructors remain API callers. They initialize
different request fields and apply post-merge flag propagation before or after
the direct ``vma_modify()`` entry. They do not dispatch through an old
operation adapter.

The full retained-boundary table, ownership, tests, risks, and exit conditions
are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

The direct entries preserve the existing operation contracts:

1. ``copy_vma()`` records the entry, initializes one request state, and enters
   the Rust copy state machine.
2. ``vma_expand()`` records the entry and enters Rust expansion with the live
   target and next-VMA relationship.
3. ``split_vma()`` enables the map-count check before the shared split state
   machine. ``__split_vma()`` skips only that check.
4. ``vma_shrink()`` records the entry and enters the existing shrink order.
5. ``vma_modify()`` attempts an existing merge, propagates a backup OOM error,
   splits the leading range, splits the trailing range, and selects the result.
6. ``commit_merge()`` enters the existing structural commit, including
   preallocation before any VMA mutation.

The entry layer adds no preemption, locking, or publication step. The caller
must satisfy the same mmap write-lock, live-object, alignment, range, and
iterator contracts as the original C entries.

Failure injection occurs before delegation for every direct entry. A separate
copy-link injection occurs after duplication, policy setup, anonymous-state
cloning, file acquisition, and callback setup, immediately before VMA linking.
The copy failure path therefore exercises the existing reverse-order cleanup.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all seven direct entries. Their ``mm/vma.o`` objects contain no
C definition of those entries and no ``rust_vma_*`` component adapter.

The two objects contain one named
``rust_helper_vma_modify_state_init()`` helper in Native and Production.

Fallback and non-direct KASAN ``mm/vma.o`` objects define all seven C entries
and no direct Rust entry. Their Rust objects define the six existing component
adapters. The new state-initialization helper is absent.

C-only ``mm/vma.o`` objects define all seven complete C entries. No direct Rust
entry, component adapter, or new helper exists.

All seven production entries keep their original non-exported symbol class.
The automatic Rust GPL exporter is suppressed for the seven entries and four
KUnit controls. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
``vmlinux.symvers`` files contain no direct entry or removed adapter as a
module export. Fallback and non-direct KASAN retain the six component adapter
exports from their existing component configuration.

Native disassembly contains complete Rust bodies for all seven entries and no
C wrapper body. Fallback disassembly contains the C entries and their calls
into the six adapters. Production matches Native.

An out-of-tree module that references any of the seven entries fails modpost
in Native, Fallback, and Production builds. The module ABI therefore remains
unchanged despite the native object ownership change.

Testing
-------

``CONFIG_VMA_MODIFY_STATE_KUNIT_TEST`` registers the ``vma-modify-state``
suite. It contains four cases:

1. Direct split and shrink lifecycles, injected split and shrink failure with
   unchanged state, successful retry, both split entries, and range removal.
2. Injected ``vma_modify()`` failure, successful middle-page split, restoration
   by an existing-range merge, and adjacent new-range expansion with direct
   ``vma_expand()`` and ``commit_merge()`` dispatch.
3. Injected ``copy_vma()`` entry and link failures, reverse-order cleanup,
   unchanged map count, preserved source, and successful destination
   publication.
4. Four kernel threads sharing one address space while each splits and merges
   a three-page mapping 32 times through ``vma_modify()``.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed three cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all four cases. The eight focused starts
passed 28 cases with four expected concurrency skips.

All seven non-production configurations passed the complete userspace
``vma_merge``, ``copy_vma``, ``mmap_entry``, ``mprotect``, and ``brk`` suites.
Native passed the adjacent KUnit suites ``vma_state``, ``exit_mmap``,
``mmap-entry-state``, ``brk-entry-state``, ``vma-region-state``,
``vma-modify-state``, ``vma_unmap``, and ``dup_mmap`` with no failure. The
standalone VMA userspace unit test passed 26 of 26 cases.

Production SMP1 and SMP4 reached only the expected missing-root-filesystem
panic.

Validation gate
---------------

All eight package configurations passed ``LLVM=1 W=1`` without warnings or
errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The focused, adjacent, userspace, and production logs reported no unexpected
BUG, warning, KASAN report, KCSAN report, lock diagnostic, kernel Oops, or call
trace. Clippy, Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, and ``git diff --check`` passed on the package source.

Risks
-----

The ABI risk is a wrong internal symbol linkage, return conversion, or
conditionally missing fallback definition. The layout risk is a disagreement
between the retained copy state and the Rust entry initializer. The ordering
risk is a direct entry that publishes a VMA, range, or tree entry before an
operation succeeds.

The integration risk is a direct entry that bypasses the existing lower-level
Rust state machine or silently keeps one of the six adapters in Native.
The concurrency risk is a split, merge, copy, or shrink transition that loses
or duplicates a VMA when four callers share one address space.

Review conditions
-----------------

Reopen this package if the seven entry signatures or lock contracts change.

Reopen this package if a direct entry starts selecting lower-level merge,
split, shrink, copy, or commit policy instead of delegating to its component
state machine.

Reopen this package if C starts choosing cleanup order, map-count policy, or
the operation result.

Reopen this package if a component adapter remains in a direct-entry object or
if a direct entry becomes a module export.

Reopen this package if the fallback or C-only implementation stops defining
all seven entries.

The exit condition is seven direct Rust definitions, no Native or Production
C entry, six removed adapters, one documented new helper, complete component
fallbacks and C-only implementations, an unchanged non-exported ABI, and a
clean focused, adjacent, diagnostic, document, symbol, and production-boot
matrix.
