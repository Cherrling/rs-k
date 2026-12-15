.. SPDX-License-Identifier: GPL-2.0

Wave 7 native Maple Tree entry state
====================================

Scope
-----

This package closes the public advanced Maple Tree entry adapters.
``CONFIG_RUST_MAPLE_TREE_ENTRY_STATE`` selects direct Rust definitions after
the forward, reverse, find, preallocation, and write-dispatch state modules
are enabled.

Rust directly defines fourteen production entries:

* ``mas_next()``
* ``mas_next_range()``
* ``mas_prev()``
* ``mas_prev_range()``
* ``mas_find()``
* ``mas_find_range()``
* ``mas_find_rev()``
* ``mas_find_range_rev()``
* ``mas_preallocate()``
* ``mas_store()``
* ``mas_store_gfp()``
* ``mas_store_prealloc()``
* ``mas_erase()``
* ``mas_destroy()``

The previously direct Rust ``mas_walk()`` and ``mtree_load()`` entries do not
change.

The high-level ``mt_next()``, ``mt_prev()``, ``mt_find()``,
``mt_find_after()``, ``mtree_store*()``, ``mtree_insert*()``,
``mtree_alloc*()``, ``mtree_erase()``, and ``mtree_destroy()`` interfaces
remain C composition callers. They own the lock, RCU, allocation-retry, and
transaction policy around the selected state entry. They are not same-named
C-to-Rust tail adapters.

Disabling ``CONFIG_RUST_MAPLE_TREE_ENTRY_STATE`` restores the C wrappers and
their lower-level Rust adapters. Disabling the lower-level Rust state option
restores its complete C implementation. C-only builds disable all Rust
options.

Rust ownership
--------------

``rust/kernel/maple_tree_entry_state.rs`` defines all fourteen symbols with
the original signatures and exports. Rust owns entry detection, KUnit failure
injection, dispatch, result conversion, write validation, state normalization,
allocation retry, lock release and restoration, range rollback, and cleanup.

The direct entries call the existing Rust state implementations directly:

* Forward traversal uses the native Rust forward state machine.
* Reverse traversal and reverse find use the native Rust reverse state
  machine.
* Forward find uses the native Rust find state machine.
* Preallocation uses the native Rust write preparation and node-request state.
* Store execution uses the native Rust write dispatcher.

The direct entries do not call the exported ``rust_mas_*`` adapters. This
avoids an adapter round-trip and preserves the selected entry-count and
failure-injection boundary.

The preallocation cleanup path calls the narrow destroy helper directly when
the entry-state option is enabled. It does not call the Rust-defined
``mas_destroy()`` entry from inside another entry.

Retained C boundary
-------------------

Ten new helpers in ``include/linux/maple-tree-entry-state-rust.h`` preserve
the narrow primitive boundary:

* ``rust_helper_maple_tree_entry_state_external_lock``
* ``rust_helper_maple_tree_entry_state_lock``
* ``rust_helper_maple_tree_entry_state_unlock``
* ``rust_helper_maple_tree_entry_state_gfp_allow_blocking``
* ``rust_helper_maple_tree_entry_state_gfp_nofail``
* ``rust_helper_maple_tree_entry_state_might_alloc``
* ``rust_helper_maple_tree_entry_state_bad_store``
* ``rust_helper_maple_tree_entry_state_set_error``
* ``rust_helper_maple_tree_entry_state_descend``
* ``rust_helper_maple_tree_entry_state_destroy``

The helpers perform one primitive operation. They do not select traversal,
retry, rollback, or cleanup policy.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Traversal node layout, encoded parents, and protected slots
     - C ``lib/maple_tree.c`` and existing Maple Tree source helpers
     - Encoded parent metadata, pivot and slot arrays, RCU slot reads, lock
       checking, and dead-node barriers use retained node layout and memory
       ordering. Rust owns state normalization, node selection, slot choice,
       range metadata, pause, overflow, underflow, and restart policy.
     - focused forward and reverse traversal, injected failures at all eight
       traversal entries, 64-worker operations, existing traversal suites,
       KASAN Native, KCSAN, PREEMPT_RT with lockdep, and the runtime
       self-test.
   * - Write preparation and strategy execution
     - C ``lib/maple_tree.c`` plus the existing native Rust strategy modules
     - Locked write descent, node layout, protected slots, pivot ends, RCU
       publication, and trace delivery retain layout or hardware contracts.
       Rust owns range validation, write preparation, strategy choice, store
       dispatch, error conversion, and source-entry cleanup.
     - direct store, blocking store, preallocated store, erase, failure
       injection, all existing write-strategy suites, the complete runtime
       self-test, and three diagnostic configurations.
   * - Allocation retry, lock restoration, and rollback
     - C allocation, spin-lock, GFP, and scheduler helpers
     - Node allocation and lock ownership are retained primitives. Rust owns
       the retry loop, optional internal-lock release, blocking-mode decision,
       no-fail retry, original-range restoration, and final cleanup.
     - same-state preallocation, store and erase retry paths, injected failures,
       KASAN Native, KCSAN, PREEMPT_RT with lockdep, and concurrent writer and
       reader coverage.
   * - Node cleanup and preallocation flag
     - C node-pool cleanup and the new destroy helper
     - Staged sheaves and the single-node allocation require retained node
       pool ownership. Rust clears the preallocation flag, orders cleanup, and
       prevents a direct entry from recursively calling itself.
     - preallocated store, explicit destroy, injected destroy failure and
       retry, cleanup object checks, and four-worker cleanup.
   * - High-level lock, RCU, and transaction composition
     - C ``mt_*`` and ``mtree_*`` callers
     - These callers establish RCU or external write locking and perform the
       public transaction policy before and after a state entry. They do not
       duplicate the selected traversal, store, erase, or cleanup state
       machine.
     - runtime self-tests, seven non-production configurations, existing
       Maple Tree load and mutation suites, and Production startup.
   * - Direct symbol, export, and configuration ownership
     - Rust entry module with C Kconfig, declarations, and export metadata
     - Rust directly defines all fourteen selected symbols. C retains complete
       fallback and C-only implementations, the ten narrow helpers, and the
       original ``EXPORT_SYMBOL_GPL`` metadata.
     - eight builds, full symbol ownership audit, three disassemblies, export
       classes, and the external-module ABI probe.

Risk: A wrong stack-state layout, range restoration, lock transition, or
cleanup order can corrupt a tree, publish a partial write, deadlock under
PREEMPT_RT, or retain staged nodes. A traversal policy change can bypass pause,
overflow, underflow, or dead-node restart. A store-policy change can drop an
allocation failure, skip a rollback, or clean up before the write completes.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen entries, no
same-named C adapter remains there, the ten helpers are the complete new C
boundary, Fallback and non-direct KASAN retain C wrappers and Rust adapters,
C-only retains complete C implementations, and the symbol, ABI, disassembly,
focused, runtime, adjacent, diagnostic, documentation, and Production-boot
checks pass.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. ``mas_next*()``, ``mas_prev*()``, ``mas_find*()``, and their reverse forms
   delegate unchanged protected traversal state to the existing Rust state
   machines.
2. ``mas_preallocate()`` chooses and stages the write strategy, installs
   ``MA_STATE_PREALLOC`` on success, and releases partial nodes before reset
   on failure.
3. ``mas_store()`` emits the initial trace. With
   ``CONFIG_DEBUG_MAPLE_TREE=y``, it reports an inverted range and sets
   ``-EINVAL``. Without that option, it retains the original release contract
   and does not reject the range. A preallocated state skips cleanup. Other
   states perform nonblocking node allocation before dispatch and cleanup.
4. ``mas_store_gfp()`` retries ``-ENOMEM`` with the caller's GFP flags. It
   restores the original range after a retrying NULL store and performs cleanup
   on both error and success.
5. ``mas_store_prealloc()`` checks the lock, descends from the prepared state,
   records replaced content and the pivot end for non-spanning writes, emits
   the write trace, dispatches the store, and destroys the staged state.
6. ``mas_erase()`` walks the containing range, resets for a spanning write,
   retries required allocations with ``GFP_KERNEL | __GFP_NOFAIL``, stores
   NULL, and cleans up before returning the erased content.
7. ``mas_destroy()`` clears ``MA_STATE_PREALLOC`` before returning staged
   nodes and the single-node allocation.
8. A direct entry records completion only after its selected Rust state
   implementation returns. Injected failure returns before state mutation.

An internal tree lock may be released only during a blocking allocation
retry. An external lock is never released by these entries. The caller must
provide RCU protection or the required Maple Tree lock before every call.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all fourteen symbols. Their ``lib/maple_tree.o`` objects
define none of them and retain exactly ten
``rust_helper_maple_tree_entry_state_*`` helpers.

Fallback and non-direct KASAN ``lib/maple_tree.o`` objects define all
fourteen selected entries and retain the existing ``rust_mas_*`` adapters
needed by the lower-level Rust configurations. Their C objects define zero
entry-state helpers.

C-only ``lib/maple_tree.o`` defines all fourteen complete C implementations
and zero entry-state helpers. No selected direct Rust definition exists in
C-only builds.

All fourteen symbols keep their original ``EXPORT_SYMBOL_GPL`` metadata in the
C object in every configuration. The automatic Rust exporter is suppressed
for the fourteen direct entries and four KUnit controls. The lower-level
``rust_mas_*`` symbols remain separate retained strategy boundaries.

An external GPL module that references all fourteen symbols passes modpost in
Native, Fallback, and Production builds. The direct ownership change therefore
keeps the existing exported ABI.

Disassembly confirms that Native and Production ``rust/kernel.o`` objects
contain all fourteen Rust entry bodies. Fallback ``lib/maple_tree.o`` contains
the corresponding C wrappers and lower-level Rust relocations.

Testing
-------

``CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST`` registers the
``maple-tree-entry-state`` suite. It contains five cases, plus a
``CONFIG_DEBUG_MAPLE_TREE``-only case for the original inverted-range
contract:

1. Forward and reverse entry and range traversal, pause and overflow recovery,
   direct cleanup, and per-entry counts.
2. Nonblocking store, blocking store, preallocation, preallocated store,
   erase, explicit cleanup, and retained tree checks. When
   ``CONFIG_DEBUG_MAPLE_TREE=y``, an inverted store range returns ``NULL``,
   records ``-EINVAL`` in the state, and leaves the tree unchanged.
3. Injected failure before each of the fourteen entries with unchanged
   tree/state followed by a successful retry through the same state.
4. Direct failure handling for preallocation, nonblocking store, blocking
   store, preallocated store, erase, and destroy, including node and flag
   preservation across an injected destroy failure.
5. Four kernel threads that each perform 32 direct store, find, erase,
   preallocate, and destroy sequences. The case validates all 128 completions
   for each selected operation and worker result.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all five cases
at SMP1 and SMP4. The eight focused starts report 40 passes, no failures, and
no skips.

An additional Native configuration with ``CONFIG_DEBUG_MAPLE_TREE=y`` passes
all six cases at SMP1 and SMP4, including the inverted-range contract.

All seven non-production configurations pass the complete Maple Tree
runtime self-test at SMP4. Each run reports 3,809,321 of 3,809,321 tests
passed.

Native SMP4 also passes the eight existing Maple Tree KUnit suites:
``maple_tree_load`` passes 5 cases, ``maple_tree_walk`` passes 5,
``maple_tree_next`` passes 6, ``maple_tree_prev`` passes 6,
``maple_tree_find`` passes 6, ``maple_tree_prealloc`` passes 4,
``maple_tree_store`` passes 19, and ``maple_tree_leaf_gap`` passes 5.

Production SMP1 and SMP4 reach only the expected missing-root-filesystem
panic.

Validation gate
---------------

All eight final package configurations pass ``LLVM=1 W=1`` without source
warnings or errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The KASAN and KASAN Native builds use
``KCFLAGS=-Wframe-larger-than=4096``. KASAN Native and KASAN use
``QEMU_CPU=Skylake-Client,pku=on``.

Native and Production Clippy pass. Native generates Rustdoc. Scoped Rustfmt,
strict checkpatch, ``git diff --check``, focused Sphinx generation, object
audits, disassembly, and GPL external-module modpost checks pass.

Risks
-----

The ABI risk is changed argument width, duplicate definition, missing export
metadata, or loss of a fallback implementation.

The concurrency risk is a lock retry that unlocks an external lock, reacquires
out of order, corrupts lockdep state under PREEMPT_RT, or races on a partially
staged allocation. The transaction risk is lost range metadata, a skipped
NULL-store rollback, premature cleanup, or a stale preallocation flag.

The state risk is a traversal transition that ignores dead-node restart or
overflow/underflow recovery, a store dispatcher that bypasses a retained
strategy, or a result conversion that accepts an error as success.

The boundary risk is a new helper that starts selecting policy, a direct entry
that calls its exported adapter, or a high-level caller that starts duplicating
the state machine instead of composing the direct entry.

Review conditions
-----------------

Reopen this package if the signature, linkage, return contract, or export
class of any selected entry changes.

Reopen this package if Native or Production again defines a selected entry or
same-named adapter in C.

Reopen this package if Fallback or C-only stops defining all fourteen selected
entries or if the disabled path loses the complete lower-level implementation.

Reopen this package if a direct entry calls an exported ``rust_mas_*`` adapter
or if cleanup recursively calls the exported ``mas_destroy()`` entry.

Reopen this package if a retained helper starts choosing traversal, allocation
retry, rollback, or cleanup order.

Reopen this package if a high-level ``mt_*`` or ``mtree_*`` caller starts
duplicating selected state policy instead of composing the direct entry.
