.. SPDX-License-Identifier: GPL-2.0

Wave 8 native anonymous-VMA lifecycle state
===========================================

Scope
-----

This package owns the construction, neighbour reuse, chain linking, cloning,
fork attachment, partial-clone rollback, and two-phase destruction state for
anonymous reverse mappings. Rust directly defines the five selected
production entries and owns every allocation, reuse, publication, count,
rollback, lock-release, final-reference-drop, and final-root-release decision
over the retained C primitives.

The audit accepted the closed state after permanent anonymous-VMA slab-cache
initialization and before the existing shared readers. The selected entries
own the final-root release decision; the shared release path remains for
unrelated C callers. C keeps ``anon_vma_init()``, the shared object layouts,
slab and type-safe RCU lifetime, mmap and anonymous-VMA locks, the maple-tree
neighbour query, compatibility predicates, anonymous interval tree, retained
RCU-safe free primitive, diagnostics, and complete inverse implementations.

Configuration
-------------

``CONFIG_RUST_ANON_VMA_STATE`` depends on ``RUST`` and ``MMU`` and defaults to
enabled. Disabling it selects every complete original C body without changing
any caller. With ``CONFIG_MMU=n``, the established ``anon_vma_init()`` and
``anon_vma_prepare()`` compatibility definitions remain and no package entry,
helper, or control exists.

``CONFIG_ANON_VMA_STATE_KUNIT_TEST`` depends on ``KUNIT=y`` and ``MMU`` and
defaults to ``KUNIT_ALL_TESTS``. Its four public cases run against the selected
production implementation in both Native and complete C builds. The ordered
stage and one-shot failure cases compile only when both the Rust package and
the focused test option are enabled.

Production entries
------------------

Rust directly defines these five production entries in
``rust/kernel/anon_vma_state.rs``:

* ``find_mergeable_anon_vma()`` selects the closed neighbour-reuse candidate.
  It queries the next VMA first and the previous VMA second, evaluates the
  original flag, adjacency, memory-policy, file, and page-offset predicates,
  uses the retained ``READ_ONCE(old->anon_vma)`` pairing, and accepts only a
  candidate with a singular chain.
* ``__anon_vma_prepare()`` allocates a chain and, when needed, a new root;
  initializes the new object; selects a compatible neighbour or allocates new
  state; acquires the selected root write lock and page-table lock in order;
  checks the VMA again; publishes the pointer with release semantics, assigns
  and inserts the chain, and increments the active count.  It releases both
  locks in reverse order, drops a losing allocation, frees an unused chain, and
  returns ``-ENOMEM`` on either allocation failure.
* ``anon_vma_clone()`` validates the original input contract, returns
  immediately for an unfaulted source, allocates all destination chains before
  publishing any interval-tree node, then takes the source active object's
  root write lock and inserts the chains from newest to oldest. Fork operations
  apply the original inactive/single-child reuse rule; non-fork operations
  increment the destination active count. Any chain-allocation failure removes
  and frees every partial destination chain and clears destination
  ``anon_vma``.
* ``anon_vma_fork()`` clears the inherited active pointer, allocates and
  initializes the new active object and its chain, and calls the accepted clone
  protocol. It either reuses a selected object and releases the unused
  allocation, or establishes the parent's root and parent pointer, pins the
  root before VMA publication, assigns the new chain, takes the root write
  lock, inserts the chain, increments the parent child count, and unlocks.
* ``unlink_anon_vmas()`` removes every chain from its interval tree under the
  active root's write lock. It decrements the parent child count for each newly
  emptied anon_vma while retaining that chain for deferred destruction, frees
  non-empty chains immediately, decrements the active count, clears the VMA
  pointer, and unlocks. It then visits the retained chains from newest to
  oldest, checks the diagnostic counts, drops each object reference, calls the
  retained RCU-safe free primitive only when Rust observes the zero transition,
  derives the root release from the original order, drops the root reference,
  frees the root only if that reference also reaches zero, and frees the
  retained chain.

The existing C ``anon_vma_prepare()`` inline remains the pointer fast path. It
returns immediately when an active pointer is present and calls the direct
Rust ``__anon_vma_prepare()`` for the slow path. It is not an out-of-line C
adapter that transfers an already-entered slow path to Rust. C callers continue
to use the original declarations and resolve directly to the selected Rust
definitions in Native and Production.

State transitions
-----------------

The prepare path preserves the original order:

1. assert the mmap-lock contract and the sleeping context;
2. allocate a chain;
3. run the next-before-previous neighbour selector;
4. allocate and initialize a self-parent root only when no candidate is
   reusable;
5. acquire the selected root's write lock and then ``page_table_lock``;
6. check the VMA again, store ``vma->anon_vma`` with release semantics, assign
   and insert the chain, and increment the active count;
7. release ``page_table_lock`` and the root lock; and
8. release only an allocation that lost the second VMA check and free only a
   chain that was not published.

The release store is paired with the retained ``READ_ONCE()`` in the reuse
selector and with the type-safe-RCU readers. A new root begins with one own
reference, zero active VMAs, zero active child links, and a self-parent link;
prepare then records the self-parent child before publication. A fork-created
object begins with the same private initialization, is reparented and rooted
only while private, pins its root, and becomes visible to interval-tree readers
under that root's write lock.

Clone's reverse iteration matters because destination chains are inserted at
the list head. The newest chain is published first and the oldest root chain
last, matching the unlink order. An allocation failure occurs before any tree
publication, so rollback needs no lock and cannot expose a partial tree.

Fork first clones the parent hierarchy into the new VMA. If that clone reuses
an inactive object with at most one child, Rust releases the preallocated new
object and its unused chain after clearing the inherited pointer. Otherwise the
new active object owns one VMA, pins the shared root, links to its parent, and
increments the parent's child count before the root lock is released.

Unlink deliberately splits destruction into two passes. The first pass removes
visible tree links and updates counts while the root write lock is held. Newly
empty objects remain on the VMA's private list because their final free can
need to write-acquire that same root lock to synchronise with
``folio_lock_anon_vma_read()``. Rust clears and unlocks the active state before
the second pass drops object references, decides whether the pinned root also
has its final reference, calls the retained RCU-safe free primitive in the
original object-then-root order, deletes the list links, and frees the chain.

Ownership and concurrency
-------------------------

C remains the owner of:

* ``struct anon_vma``, ``struct anon_vma_chain``, their slab caches, the slab
  constructor, and ``SLAB_TYPESAFE_BY_RCU`` lifetime;
* the VMA active pointer and chain list, ``struct rw_semaphore``,
  ``mm_struct::page_table_lock``, mmap-lock state, and lockdep integration;
* slab allocation/free, atomic reference and count operations, list links, and
  the cached interval-tree root;
* the maple-tree iterator, VMA flags, memory policy, file, and page-offset
  predicates used by the neighbour selector;
* the interval-tree insert/remove implementations and system-wide
  ``mm_take_all_locks()`` treatment of the root low bit;
* ``folio_get_anon_vma()``, ``folio_lock_anon_vma_read()``, the shared
  ``__put_anon_vma()`` path for unrelated rmap callers, and other rmap
  consumers;
* diagnostics for an unfaulted VMA with a non-empty chain and for unreleased
  counts on an emptied chain; and
* the complete Fallback and C-only implementations.

The established lock order is mmap lock, selected root's
``anon_vma->root->rwsem`` write lock, then ``mm->page_table_lock``. Clone and
fork use the source mmap lock; fork's destination is private until its state is
published. Unlink accepts the existing mmap read-or-write lock, removes trees
and counts under the root write lock, and performs no potentially sleeping
free while that lock remains held.

Rust never copies a shared layout or introduces an alternative lock, atomic,
list, map, tree, RCU protocol, or reference count. Its sole raw-pointer
lifetime is the existing caller, VMA, mmap-lock, root-lock, and private-object
contract.

Retained helpers
----------------

C retains exactly 46 narrow helpers with the prefix
``rust_helper_anon_vma_state_``. Their declarations are in
``include/linux/anon-vma-state-rust.h``. They comprise:

* 18 allocation, reference, root/parent/count, root-lock, and tree-empty
  primitives for ``struct anon_vma``;
* 16 VMA-pointer, chain allocation/list/publication, chain traversal, and
  page-table-lock primitives;
* four lock-context, sleep, and inconsistent-state diagnostic primitives;
* one clone-input validator; and
* seven map-neighbour and no-side-effect compatibility predicates.

The interval-tree insert and remove functions, the shared ``__put_anon_vma()``
path for unrelated callers, and the rmap read/write lock inline operations are
existing C consumers rather than package-prefixed helpers. Rust directly calls
the retained interval-tree ABI at the accepted point. For the selected entries,
Rust reads the root, calls the RCU-safe free helper, decides whether root also
has its final reference, and calls the same free helper for root in the
original object-then-root order. Every package helper has one owner, one
primitive responsibility, a focused or adjacent test, its rollback or lifetime
risk, and an exit condition. No helper selects a neighbour, accepts reuse,
initializes a new state machine, chooses publication, rollback, or final-root
release order, decides an atomic reference transition, or stands in as a
public C entry.

Fallback and inverse behavior
-----------------------------

With ``CONFIG_RUST_ANON_VMA_STATE`` disabled, the complete original
``find_mergeable_anon_vma()``, ``__anon_vma_prepare()``,
``anon_vma_clone()``, ``anon_vma_fork()``, and ``unlink_anon_vmas()`` bodies
compile under their inverse guards. The original private allocation,
initialization, chain assignment/free, reuse, validation, reverse publication,
and partial cleanup helpers also remain unchanged. Fallback, C-only, KASAN
fallback, Fallback-test, C-only-test, and KASAN-test define no Rust package
entry, helper, or Native control.

Native and Production replace only the selected bodies with Rust definitions.
``anon_vma_init()``, ``anon_vma_ctor()``, the C caches, ``put_anon_vma()``,
the shared ``__put_anon_vma()`` path for unselected callers, the rmap readers,
and every unselected caller remain available in both directions. The old
shared ``anon_vma_free()`` primitive is retained as the package's final
RCU-safe free helper in Native and remains the original private helper in
every inverse build.

Focused KUnit
-------------

The C suite is registered as ``anon-vma-state``. Its KUnit-only bridge creates
real ``mm_struct`` and VMA objects, calls each selected production entry
directly, and returns detached test-owned VMAs for fork/clone observation. It
does not replace a production entry or provide an alternate state machine. The
bridge and snapshots exist only in the focused test configuration.

Exact focused selectors are:

```text
kunit.filter_glob=anon-vma-state
kunit.filter_glob=anon-vma-state.anon_vma_state_test_public_lifecycle
kunit.filter_glob=anon-vma-state.anon_vma_state_test_find_and_reuse
kunit.filter_glob=anon-vma-state.anon_vma_state_test_clone_and_fork
kunit.filter_glob=anon-vma-state.anon_vma_state_test_four_workers
kunit.filter_glob=anon-vma-state.anon_vma_state_test_stage_order
kunit.filter_glob=anon-vma-state.anon_vma_state_test_failure_rollback
```

The four public cases cover:

1. fresh root initialization, prepare publication, active-count changes,
   singular shared use, clear-before-unlock, final chain removal, and clean
   ``mmput()`` teardown;
2. next-before-previous selection, singular-chain reuse, and rejection of an
   adjacent candidate with a discontinuous anonymous page offset;
3. clone active-count publication, fork's new active object, parent and root
   links, root pin, two-chain hierarchy, multi-chain clone/unlink, and root
   reference restoration; and
4. four real kthreads, each owning a forked VMA and distinct mmap lock while
   sharing the root write lock for 32 repeated clone/unlink pairs.

Two Native-only cases cover all ordered stages and six injected failures:
prepare chain allocation, prepare new-object allocation, clone first-chain
allocation, clone second-chain allocation after one private chain was already
built, fork object allocation, and fork chain allocation after object
initialization. Each injection matches the exact registered source or target
VMA pointer, is consumed once, leaves the recorded state unchanged, releases a
losing allocation or partial chain, and permits a clean unarmed retry.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep run all six cases.
Fallback-test, C-only-test, and KASAN-test run the four public cases through
the selected C implementation. SMP1 skips only the four-worker case. Every
focused role records both SMP1 and SMP4 starts.

Adjacent and startup verification
---------------------------------

The adjacent primary role enables and runs the existing suites:

```text
kunit.filter_glob=dup_mmap
kunit.filter_glob=exit_mmap
kunit.filter_glob=anon_page_fault
kunit.filter_glob=rmap_map_unmap
kunit.filter_glob=vma-modify-state
kunit.filter_glob=vma_state
kunit.filter_glob=vma_unmap
```

These suites cover VMA-tree duplication and exit cleanup, anonymous page-fault
preparation, reverse-map mapping/unmapping, VMA modification, VMA flag/state
construction, and range unmapping. Each adjacent selector runs at SMP1 and
SMP4. The existing VMA merge-compatibility implementation has a userspace
harness rather than a registered KUnit suite; linked object and disassembly
checks cover its callers without inventing a selector.

Startup-only frames disable KUnit and boot Native, Fallback, C-only, KASAN,
KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production configurations at
SMP1 and SMP4. They must reach only the established missing-root-filesystem
panic.

Exports and external-module ABI
-------------------------------

All five selected entries, all 46 helpers, all six Native controls, and all
nine KUnit-only bridge controls remain unexported. The package adds no
ordinary, GPL-only, namespace, or symbol-version export. The existing shared
``anon_vma``, ``anon_vma_chain``, ``vm_area_struct``, and ``mm_struct`` layouts
and public mm APIs keep their existing classes and signatures.

GPL and proprietary external modules probe stable ordinary and GPL-only mm
classes outside this package, reject all five production entries, every
helper, and every focused control, and compile the unchanged shared layout and
caller declarations. Native, Production, Fallback, and C-only object and
linked-symbol comparisons agree on all five internal entries and export
classes.

Required validation and exit condition
--------------------------------------

Every formal package build uses ``LLVM=1 W=1`` in Native, Fallback, C-only,
KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production. The five
auxiliary roles Fallback-test, C-only-test, KASAN-test, adjacent, and
PREEMPT_RT adjacent use the same build flags. Native and Production Clippy and
rustdoc, Rustfmt on the new file only, focused Sphinx with fatal warnings,
changed-hunk clang-format, strict checkpatch, diff checks, and commit-email
checks are required.

The final validation matrix builds all 13 roles with zero compiler
diagnostics and archives 109 role artifacts. Fourteen focused starts select 72
cases, accept 65 effective passes and seven expected SMP1 four-worker skips,
and have no failures. Forty-three exact-selector starts select all 72 expected
case instances without truncation, and the five adjacent role matrices accept
62 SMP1/SMP4 starts. All eight startup roles pass SMP1 and SMP4, for 16 of 16
expected missing-root panic frames. Ownership and linked disassembly each
cover all 13 roles with no errors. The helper/adapter audit finds exactly 46
helpers, a net C-helper increase of 46, and no Production adapter. Strict
frame checks restore all 44 objects across 13 roles byte-identically, and all
64 GPL/proprietary external-module probes pass. The complete C functions
remain byte-identical to the accepted baseline. All seven negative gates
reject their intended mutations, and Native and Production Clippy and rustdoc
report no diagnostics.

Object ownership must prove direct Rust definitions of all five entries in
direct roles, complete C definitions in inverse roles, exactly 46 helpers with
the declared prefix, no helper transfer, no Rust package definition or helper
in Fallback/C-only, and no Native control outside the focused direct
configuration. Linked disassembly must preserve next-before-previous reuse,
lock ordering, release publication, reverse tree insertion, root pin and count
order, partial-clone cleanup, two-phase unlink, and final-release placement.
Strict-frame checks, external-module ABI, symbol classification,
helper/adapter delta, exact selectors, focused and adjacent boots, SMP4
concurrency, startup frames, seven negative gates, and the strict package
record must all pass.

Risk: Misreading or copying a shared layout can corrupt a root rwsem,
reference count, child or active count, chain-list link, interval-tree node,
or VMA pointer. Changing the release/acquire pairing, locking the wrong root,
or publishing before initialization can let a reader observe an incomplete or
freed object. Reversing clone insertion or unlink destruction can remove a
root while a descendant still relies on its rwsem. Clearing a VMA pointer
while a reader can still hold the root lock, or dropping the last reference
before unlock, can deadlock or free a visible object.

A wrong neighbour predicate or chain-singularity check can attach a new VMA to
an incompatible hierarchy without enabling the intended later merge. A wrong
reuse decision can leak or prematurely release an inactive child. A rollback
defect can leave a partial chain in the VMA list, a newly allocated reference
unreleased, or a VMA active pointer pointing at an object that was never
published.

An inverse, export, or observation defect can omit a complete C body, expose a
helper or focused control, let Rust leak into Fallback or C-only, change an
external-module class, or allow an unrelated operation to consume a focused
injection. A concurrency defect can publish or remove chains without the
shared-root serialization expected by rmap readers.

Exit condition: Remove a retained helper only when Rust can own its named
layout, slab allocation/free, atomic or count operation, root or page-table
lock, list/tree primitive, maple-tree neighbour query, VMA compatibility
predicate, diagnostic, or retained RCU-safe free primitive without changing the
VMA lifetime, root pinning, lock order, release pairing, rollback, tree
visibility, configuration isolation, or external-module ABI. The package exits
only when all five entries are direct Rust definitions, C retains exactly 46
narrow helpers, complete Fallback and C-only implementations remain, and every
build, focused, failure, concurrency, adjacent, startup, strict-frame,
ownership, disassembly, external-module ABI, negative-gate, lint,
documentation, and package check passes.
