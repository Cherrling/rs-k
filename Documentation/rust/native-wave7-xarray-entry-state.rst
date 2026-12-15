.. SPDX-License-Identifier: GPL-2.0

Wave 7 native XArray entry state
================================

Scope
-----

This package closes the public XArray state-entry adapters.
``CONFIG_RUST_XARRAY_ENTRY_STATE`` selects direct Rust definitions after the
native load, preallocation, creation, store, mark, split, iteration, search,
range-store, and teardown state modules are enabled.

Rust directly defines twenty-four production entries:

* ``xa_load()``
* ``xas_load()``
* ``xas_destroy()``
* ``xas_nomem()``
* ``xas_create_range()``
* ``xas_store()``
* ``xas_get_mark()``
* ``xas_set_mark()``
* ``xas_clear_mark()``
* ``xas_init_marks()``
* ``xas_split_alloc()``
* ``xas_split()``
* ``xas_try_split_min_order()``
* ``xas_try_split()``
* ``xas_pause()``
* ``__xas_prev()``
* ``__xas_next()``
* ``xas_find()``
* ``xas_find_marked()``
* ``xas_find_conflict()``
* ``xa_store_range()``
* ``xas_get_order()``
* ``xa_get_order()``
* ``xa_destroy()``

The high-level ``xa_store()``, ``xa_erase()``, ``xa_find()``,
``xa_find_after()``, compare-and-exchange, insert, and allocation interfaces
remain C composition callers. They own lock acquisition, RCU protection,
operation retry, and the public transaction around a selected state entry.
They are not same-named C-to-Rust tail adapters.

Disabling ``CONFIG_RUST_XARRAY_ENTRY_STATE`` restores the retained C wrappers
and lower-level Rust ABI adapters. Disabling a lower-level Rust state option
restores its complete C implementation. C-only builds disable all Rust
options.

Rust ownership
--------------

``rust/kernel/xarray_entry_state.rs`` defines all twenty-four symbols with
their original signatures. Rust owns entry detection, KUnit failure
injection, direct dispatch, result selection, cleanup, and the complete
lock-protected ``xa_destroy()`` call span.

The direct entries call the existing native XArray state modules rather than
their exported ``rust_xarray_*`` ABI adapters:

* Load and advanced load use ``xarray_load``.
* Preallocation cleanup and retry use ``xarray_nomem``.
* Range creation uses ``xarray_create_range``.
* Store mutation uses ``xarray_store``.
* Mark lookup, propagation, clearing, and initialization use
  ``xarray_marks``.
* Two-phase and one-shot splits use ``xarray_split``.
* Pause and adjacent movement use ``xarray_pause`` and ``xarray_next_prev``.
* Forward, marked, and conflict searches use their native search modules.
* Range store and order queries use ``xarray_range_store``.
* Tree teardown uses ``xarray_destroy``.

This dispatch removes the public adapter round trip and preserves a single
entry-count and failure-injection boundary. The lower-level exported adapters
remain available only when the direct-entry option is disabled.

Retained C boundary
-------------------

Two new helpers in ``include/linux/xarray-entry-state-rust.h`` preserve the
interrupt-safe lock span needed by the direct ``xa_destroy()`` entry:

* ``rust_helper_xarray_entry_state_lock``
* ``rust_helper_xarray_entry_state_unlock``

The helpers perform one lock or unlock operation and do not choose teardown
policy.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Node, cursor, slot, sibling, and tagged-entry layouts
     - C ``lib/xarray.c`` and existing XArray source helpers
     - Shift, sibling masks, slot arrays, node parents, tagged entries, and
       protected accesses use retained layout and memory ordering. Rust owns
       cursor normalization, slot and parent selection, range progression,
       search results, and retry decisions.
     - focused load, store, create-range, split, mark, order, adjacent,
       search, and conflict cases; injected failure at every entry; SMP4 four
       worker access; existing XArray suites; and runtime regression.
   * - Mark bitmaps, root flags, and free-tracking state
     - C ``lib/xarray.c`` and existing mark helpers
     - Mark bitmaps and root flag storage share the C node layout. Rust owns
       which slot and ancestor marks are read, propagated, cleared, or
       initialized, including multi-index split propagation.
     - direct mark get, set, clear, and initialization; split propagation;
       multi-index pause; KASAN Native, KCSAN, and PREEMPT_RT with lockdep.
   * - Node allocation, pending chains, publication, and RCU reclamation
     - C ``lib/xarray.c`` allocator, RCU, and node-reclamation helpers
     - The slab cache, detached parent chain, retry publication, and RCU free
       use retained allocation and lifetime contracts. Rust owns allocation
       retry, split-ready node construction, publication order, and reclamation
       control.
     - preallocation, cleanup, split preparation and commit, injected failure
       and retry, teardown and reuse, four-worker concurrency, and the complete
       runtime self-test.
   * - XArray locking and interrupt restoration
     - C spin-lock and XArray helpers, including the two new entry-state
       helpers
     - Lock acquisition and interrupt restoration are retained primitives.
       Rust owns the range-store retry boundary and the complete lock span and
       teardown ordering in ``xa_destroy()``.
     - direct range store, teardown failure and retry, lockdep, KCSAN,
       PREEMPT_RT, concurrent access, and disassembly.
   * - High-level lock, RCU, and transaction composition
     - C ``xa_store()``, ``xa_erase()``, iteration, search, compare-exchange,
       insert, and allocation callers
     - These interfaces establish RCU or lock protection and own the public
       transaction around a state entry. They compose a direct Rust entry and
       do not duplicate its state machine.
     - all existing XArray KUnit suites, runtime regression, diagnostic
       configurations, and Production startup.
   * - Direct symbol, export, and configuration ownership
     - Rust entry module with C Kconfig, declarations, and export metadata
     - Rust directly defines all twenty-four entries. C retains complete
       fallback and C-only implementations, the two narrow helpers, and the
       original export metadata.
     - eight builds, full symbol ownership audit, three disassemblies, export
       classes, and the external-module ABI probe.

Risk: A layout or cursor defect can select the wrong slot, skip a sibling
range, lose a mark, or leave an operation in the wrong error state. A
publication or allocation defect can expose a partial split, retain nodes,
free a live subtree, or fail an allocation retry. An entry that calls an
exported lower-level adapter can hide policy behind a C boundary or recurse
through its public entry. A teardown defect can unlock too early, restore the
wrong interrupt state, or publish a partially destroyed root.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all twenty-four entries, the
two helpers are the complete new C boundary, Fallback and non-direct KASAN
retain C wrappers and lower-level Rust adapters, C-only retains complete C
implementations, and the symbol, ABI, disassembly, focused, runtime, adjacent,
diagnostic, documentation, and Production-boot checks pass.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. ``xa_load()`` and ``xas_load()`` retain the RCU retry, root selection,
   node descent, and sibling expansion boundaries.
2. ``xas_nomem()`` and ``xas_destroy()`` retain ENOMEM detection, pending-chain
   release, allocation retention, and cursor restart.
3. ``xas_create_range()`` prepares every slot in the requested multi-index
   range and restores the original range cursor after allocation failure.
4. ``xas_store()`` retains slot replacement, sibling expansion, mark
   initialization, node-release control, and count and value accounting.
5. Mark entries retain root or node lookup, ancestor propagation, stop
   conditions, and initialization of every mark.
6. ``xas_split_alloc()`` prepares detached nodes without publishing them.
   ``xas_split()`` publishes the prepared nodes only while the caller holds
   the XArray lock.
7. One-shot split retains minimum-order selection, opportunistic ``GFP_NOWAIT``
   allocation, prepared-node consumption, and rejection of unsupported
   cascade shapes.
8. ``xas_pause()``, ``__xas_prev()``, ``__xas_next()``, ``xas_find()``,
   ``xas_find_marked()``, and ``xas_find_conflict()`` retain their original
   cursor-state transitions and bounds encodings.
9. ``xa_store_range()`` retains validation, natural range selection, retry,
   locking, and final error conversion. Both order queries retain the
   resolved-first-slot invariant and RCU or lock protection.
10. ``xa_destroy()`` acquires the XArray lock with interrupts disabled, detaches
    the root, reinitializes root marks, applies zero-busy cleanup, reclaims a
    detached node subtree, and restores interrupts on one lock span.
11. A direct entry records completion only after its selected state
    implementation returns. Injected failure returns before state mutation.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all twenty-four symbols. Their ``lib/xarray.o`` objects define
none of the entries and retain exactly two
``rust_helper_xarray_entry_state_*`` helpers.

Fallback and non-direct KASAN ``lib/xarray.o`` objects define all twenty-four
selected entries and retain the existing lower-level ``rust_xarray_*``
adapters needed by their Rust configurations. Their C objects define zero
entry-state helpers.

C-only ``lib/xarray.o`` defines all twenty-four complete C implementations and
zero entry-state helpers. No selected direct Rust definition exists in C-only
builds.

All twenty-four symbols keep their original export metadata in the C object in
every configuration. ``xa_load()``, ``xa_store_range()``, ``xa_get_order()``,
and ``xa_destroy()`` retain ordinary exports. The other twenty symbols retain
GPL exports. Automatic Rust exports are suppressed for all twenty-four direct
entries and four KUnit controls.

An external GPL module that references all twenty-four symbols passes modpost
in Native, Fallback, and Production builds. The direct ownership change
therefore keeps the existing exported ABI.

Disassembly confirms that Native and Production ``rust/kernel.o`` objects
contain all twenty-four Rust entry bodies. Fallback ``lib/xarray.o`` contains
the corresponding C wrappers and lower-level Rust relocations.

Testing
-------

``CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST`` registers the
``xarray-entry-state`` suite. It contains seven cases:

1. Basic and advanced load, direct store, range store, order queries,
   unchanged cursor state, and injected failure and retry.
2. Allocation retry, pending cleanup, range creation, and per-slot store.
3. Two-phase split preparation and commit, minimum-order selection, one-shot
   split, and rollback-free failure injection.
4. Mark set, lookup, clear, and initialization with unchanged cursor state.
5. Pause, previous and next movement, forward search, marked search, and
   conflict search with unchanged failure state.
6. Node-backed teardown, injected teardown failure, retry, RCU reclamation,
   empty state, and reuse.
7. Four kernel threads performing 64 shared-array load, range-store, search,
   and erase sequences. It checks per-entry entry and completion counts.

The suite injects failure at all twenty-four entries and checks that the
failed call leaves the relevant cursor or array unchanged. The following call
retries through the same state. Each target records two entries, one
completion, and one injected failure.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all seven cases
at SMP1 and SMP4. The eight focused starts report 56 passes, no failures, and
no skips.

Native SMP4 passes all twenty existing XArray KUnit suites, totaling 120
cases, in addition to the seven focused cases. Native, Fallback, and C-only
SMP4 each pass ``158825682 of 158825682`` XArray runtime checks.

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
``KCFLAGS=-Wframe-larger-than=4096``. KASAN Native uses
``QEMU_CPU=Skylake-Client,pku=on``.

Native and Production Clippy pass. Native generates Rustdoc. Scoped Rustfmt,
strict checkpatch, ``git diff --check``, focused Sphinx generation, object
audits, disassembly, and GPL external-module modpost checks pass.

Risks
-----

The ABI risk is changed argument width, duplicate definition, missing export
metadata, or loss of a fallback implementation.

The concurrency risk is an unlock before retry, interrupt-state loss, a live
node freed during RCU publication, or an unsynchronized root update. The
transaction risk is partial range publication, stale pending nodes, skipped
mark initialization, or a split that consumes a prepared chain without
committing it.

The state risk is an incorrect root, bounds, error, sibling, or frozen cursor
classification. A range progression or order-scan defect can skip or duplicate
indices. A teardown defect can clear a root before readers can observe a retry
state or restore interrupts after the lock is already released.

The boundary risk is a new helper that starts selecting policy, a direct entry
that calls its exported lower-level adapter, or a high-level caller that
duplicates selected state policy instead of composing the direct entry.

Review conditions
-----------------

Reopen this package if the signature, linkage, return contract, or export
class of any selected entry changes.

Reopen this package if Native or Production again defines a selected entry or
same-named adapter in C.

Reopen this package if Fallback or C-only stops defining all twenty-four
selected entries or if a disabled path loses the complete lower-level
implementation.

Reopen this package if a direct entry calls an exported ``rust_xarray_*``
adapter instead of the selected native state module.

Reopen this package if a retained helper starts choosing load, store, mark,
split, search, retry, publication, or teardown policy.

Reopen this package if a high-level ``xa_*`` caller starts duplicating selected
state policy instead of composing the direct entry.
