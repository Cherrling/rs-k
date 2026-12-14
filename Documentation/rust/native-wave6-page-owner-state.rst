.. SPDX-License-Identifier: GPL-2.0

Wave 6 page-owner state
=======================

Scope
-----

This optional package moves page-owner allocation, free, split, and migration
state to Rust.

Rust directly defines these production entries:

* ``__reset_page_owner()``.
* ``__set_page_owner()``.
* ``__folio_set_owner_migrate_reason()``.
* ``__split_page_owner()``.
* ``__folio_copy_owner()``.

C callers enter the Rust bodies directly when
``CONFIG_RUST_PAGE_OWNER_STATE`` is enabled. The complete C implementation
remains available when the option is disabled.

The five entries are unexported. Helpers, test controls, and the KUnit suite
also remain unexported.

Ownership
---------

Rust owns allocation-owner publication. The state includes the stack handle,
order, GFP mask, task IDs, command, timestamp, and initial migration reason.

Rust owns free-owner publication. The state includes the free stack handle,
free timestamp, free task, and the allocated ownership bit.

Rust owns stack capture recursion. A nested page-owner operation uses the
dummy handle. A failed stack-depot save uses the failure handle.

Rust owns stack-record page accounting. Allocation adds the base-page count
to the selected record. Free subtracts the count and emits the retained
imbalance warning at the zero transition.

Rust owns split-order propagation across every page extension in the old
allocation.

Rust owns migration reason submission on the folio head.

Rust owns migration owner transfer. The destination receives the source
metadata and free timestamp. The source receives the destination stack handle.
This exchange keeps later subtraction balanced when both folios are released.

C retains the following boundaries:

* The ``struct page_owner`` and ``struct page_ext`` layouts.
* Page-extension allocation, lookup, RCU lifetime, and iteration primitives.
* Stack trace capture and stack-depot handle creation and traversal.
* Stack-list storage, spinlock, reference count, and allocation.
* Page, folio, zone, and pageblock traversal primitives.
* The page-extension client lifecycle and early boot parameter.
* Debugfs iteration, formatting, stack printing, and user copy.
* The read-only ``pagetypeinfo_showmixedcount_print()`` path.
* The read-only ``__dump_page_owner()`` path.
* The complete C fallback.

The package uses 15 narrow C helpers. Each helper performs one retained
operation, such as current-task snapshot, stack capture, stack-record update,
page-extension iteration, or owner lookup. No helper selects allocation
admission, free order, split policy, migration reason, or handle transfer.

Stack behavior
--------------

The Rust ``save_stack`` function is not inlined. The
``__set_page_owner`` entry is also not inlined.

The trace helper skips the helper, Rust capture function, and selected
production entry. The first recorded frame is therefore the page-owner caller.

The free path keeps ``__GFP_NOWARN`` without ``__GFP_NOWAIT``. This prevents
spin locks in stack depot during free tracking.

The early-allocation handle does not change the stack reference count. Early
pages were recorded before stack accounting became active.

Focused tests
-------------

``CONFIG_PAGE_OWNER_STATE_KUNIT_TEST`` registers the ``page-owner-state``
suite. Tests boot with ``page_owner=on``.

The suite has ten cases:

1. Allocation and free state publication.
2. Split order across a high-order allocation.
3. Migration reason publication.
4. Migration owner and handle transfer.
5. One-shot failure injection for all five entries.
6. Stage coverage, bounds, failure consumption, and reset.
7. Stack-record page-count balance.
8. Recursion fallback to the dummy stack.
9. Four concurrent state transitions.
10. Four concurrent stage observers.

SMP1 runs eight cases and skips the two concurrency cases. SMP4 runs all ten
cases.

Validation
----------

The final matrix uses eight W=1 configurations:

* Native.
* Fallback.
* C-only.
* KASAN fallback.
* KASAN native.
* KCSAN.
* PREEMPT_RT with lockdep.
* Production.

Native, KASAN native, KCSAN, and PREEMPT_RT run the focused suite at SMP1 and
SMP4. These eight boots pass 72 focused cases and skip eight expected SMP1
concurrency cases. KCSAN runs two additional SMP1 and SMP4 rounds. Those
rounds pass 36 cases and skip four expected SMP1 concurrency cases.

All seven test configurations run the ``page_alloc_free``,
``pageblock_migratetype_state``, and ``folio_migration`` adjacent suites at
SMP1 and SMP4. The 42 configuration and CPU cells pass 335 adjacent cases with
seven expected SMP1 concurrency skips.

Native configurations define all five production entries in
``rust/kernel.o``. The native C object retains the 15 helpers and no selected
production entry. Fallback and C-only configurations retain the five entries
in the C object.

``Module.symvers`` contains no production, helper, test-control, or suite
symbol. Module ABI probes reject imports of all five production entries.

Production runs with KUnit disabled and ``page_owner=on``. SMP1 and SMP4 reach
the expected missing-root-filesystem panic without a package diagnostic.

KASAN fallback retains four known unrelated frame-size warnings. KASAN native,
KCSAN, and PREEMPT_RT with lockdep report no package diagnostic. KCSAN runs
with ``nohz=off``.

Rustfmt, Native and Production Clippy, Rustdoc, changed-line clang-format,
strict checkpatch, and ``git diff --check`` pass.

Risks
-----

The allocation risk is a missing owner bit or a stack handle that does not
own the full page range.

The free risk is an early allocated-bit clear, a stale free task, or a stack
record subtraction with the wrong page count.

The migration risk is an unbalanced handle exchange. The source and
destination can then subtract the wrong stack record after release.

The split risk is a stale order on a tail page extension. Mixed and dump paths
can then skip or group the allocation incorrectly.

The exit condition is one native definition for every selected entry, a
complete C fallback, balanced stack ownership, and a clean focused, adjacent,
diagnostic, symbol, ABI, documentation, and production boot matrix.
