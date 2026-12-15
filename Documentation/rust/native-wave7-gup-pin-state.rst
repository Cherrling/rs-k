.. SPDX-License-Identifier: GPL-2.0

Wave 7 native GUP pin state
===========================

Scope
-----

This package closes the public GUP acquisition and pin-release adapters.
``CONFIG_RUST_GUP_PIN_STATE`` selects direct Rust definitions after the
native address-space teardown, Maple Tree, XArray, page-table walk, and
page-table map state modules are enabled.

Rust directly defines fourteen production entries:

* ``unpin_user_page()``
* ``unpin_user_pages_dirty_lock()``
* ``unpin_user_page_range_dirty_lock()``
* ``unpin_user_pages()``
* ``unpin_user_folio()``
* ``get_user_pages_remote()``
* ``get_user_pages()``
* ``get_user_pages_unlocked()``
* ``get_user_pages_fast_only()``
* ``get_user_pages_fast()``
* ``pin_user_pages_fast()``
* ``pin_user_pages_remote()``
* ``pin_user_pages()``
* ``pin_user_pages_unlocked()``

The folio-array, memfd, and single-pin helper APIs remain outside this
boundary. They are not selected production entries.

Disabling ``CONFIG_RUST_GUP_PIN_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/gup_pin_state.rs`` defines all fourteen symbols with their
original signatures. Rust owns public argument and internal-flag validation;
VMA access decisions; mmap-lock state and fault retry; partial acquisition
and error accounting; multi-page folio reference order; long-term pin retry
admission; fast-path sequence and interrupt lifetime; fast-to-slow fallback;
rollback after a fast-path race; page and folio release grouping; dirty-page
ordering; and the final reference, pin-count, and cache-cleanup order.

The implementation decides when to acquire the mmap lock, release it, retry a
fault, request unsharing, retain or discard a partial result, set
``MMF_HAS_PINNED``, retry long-term migration, fall back from fast GUP, reject
a lockless race, dirty a clean folio, and release a page or folio reference.
C helpers expose retained address, layout, page-table, lock, page, folio,
cache, and migration operations without selecting those transitions.

All fourteen entries preserve their existing exports:

* ``get_user_pages_fast_only()``, ``get_user_pages_fast()``, and
  ``pin_user_pages_fast()`` remain GPL-only.
* The five release entries and six slow acquisition entries remain normal
  exports.

The Rust build suppresses automatic exports for the selected entries. The
fourteen existing ``EXPORT_SYMBOL*`` declarations remain in the common C
path.

Retained C boundary
-------------------

Fifty-two helpers in ``include/linux/gup-pin-state-rust.h`` form the complete
new C boundary. The helper prefix is ``rust_helper_gup_pin_``. Every helper
is enabled only with ``CONFIG_RUST_GUP_PIN_STATE`` and provides one address,
layout query, predicate, assertion, lock operation, page-table or page
primitive, cache operation, or migration primitive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Address tags, current task, signals, and rescheduling
     - C ``mm/gup.c`` and architecture/task interfaces
     - Address untagging, task signal state, current-mm access, and
       rescheduling use retained task and architecture state. Rust owns the
       ordering and retry decisions.
     - slow acquisition, signal-aware retry, fallback, KCSAN, and four-worker
       SMP4 acquisition.
   * - VMA lookup, layout, and access permissions
     - C ``mm/gup.c``, VMA interfaces, and architecture access hooks
     - VMA tree lookup, bounds, flags, anonymous, DAX, hugetlb, secretmem,
       dirty-tracking, COW, shadow-stack, architecture access checks, and gate
       mappings retain kernel layout and architecture ownership. Rust owns the
       full validation order and returned error class.
     - slow and locked entries, remote lookup, partial ranges, invalid
       addresses, COW and writable mappings, and external module ABI.
   * - mmap locking, task allocation scope, and address limits
     - C ``mm/gup.c``, MM locking, scheduler, and allocator interfaces
     - Killable read locking, lock assertions and release, pinned-mm marking,
       long-term allocation scope, lockdep dependency recording, and task
       address limits use retained lock and task state. Rust owns the lock
       state machine and unlock responsibility.
     - locked and unlocked entries, remote lock-state checks, long-term
       retries, injected failures, lockdep, and concurrent workers.
   * - Page-table follow and page-fault primitives
     - C ``mm/gup.c``, fault handling, and page-table interfaces
     - Page-table traversal, page extraction, gate-page extraction, fault
       dispatch, and fault-to-errno translation use retained page-table and
       fault ownership. Rust owns VMA selection, fault flags, retry, unshare,
       partial progress, and final errors.
     - normal faults, prefaulted pages, gate selection, partial ranges,
       slow-to-fast continuation, KASAN Native, and disassembly.
   * - Page and folio references, cache flushing, and assertions
     - C ``mm/gup.c``, page and folio interfaces, and architecture cache hooks
     - Page-to-folio conversion, reference and pin increments, pin release,
       zero-page treatment, anonymous and shared-page diagnostics, cache
       flushing, and multipage folio sizing use retained page ownership.
       Rust owns per-page ordering, partial rollback, and error reporting.
     - slow and fast acquisition, zero-page handling, partial rollback,
       release paths, injected failures, KASAN Native, and KCSAN.
   * - Long-term migration admission primitive
     - C ``mm/gup.c`` and retained migration subsystem
     - Device-movable folio selection, migration synchronization, and page
       migration use retained allocator and migration ownership. Rust owns
       the enclosing task-allocation scope, retry loop, and selection between
       the acquired count and the migration result.
     - pinned anonymous pages, long-term retry paths, KCSAN, lockdep, and
       external module ABI.
   * - Fast page-table walk, sequence checks, and interrupt guard
     - C ``mm/gup.c`` and architecture page-table/TLB interfaces
     - The lockless page-table walk, atomic page grabs, PTE revalidation,
       architecture access checks, and interrupt save/restore primitives use
       retained page-table and hardware state. Rust owns sequence lifetime,
       IRQ scope, policy admission, fast-only behavior, fallback, and bulk
       rollback after a race.
     - fast-only, fast, and pin-fast entries; partial and injected fast
       failures; four-worker SMP4; KCSAN; and disassembly.
   * - Folio dirtying, range grouping, and release diagnostics
     - C ``mm/gup.c``, folio locking, dirtying, and page-range interfaces
     - Folio dirty state, folio lock/mark/unlock order, physical-range
       contiguity, range-to-folio sizing, sanity diagnostics, null page
       detection, and held-reference release use retained page and folio
       ownership. Rust owns array and range grouping, dirty selection, and
       release order.
     - single-page, array, dirty-lock, contiguous-range, and folio release;
       injected entry failures; KASAN Native; and concurrent workers.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all fourteen selected entries. C retains
       complete fallback and C-only implementations and 52 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A lock or fault-state defect can retain an mmap lock, retry with the
wrong flags, or return an error while hiding acquired references. A VMA or
argument defect can accept an invalid mapping or reject a valid access. A
partial-result defect can leak references or drop pages already returned to
the caller.

A fast-path defect can walk an unsafe page table, ignore a fork-time
write-protection race, fall back when fast-only was requested, or retain a
pin after sequence failure. A release defect can account a pin twice, release
too many references, dirty the wrong folio, or return while retaining caller
state.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen entries, the 52
helpers are the complete new C boundary, original exports remain unchanged,
Fallback and C-only retain complete implementations, and all focused,
adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
Production-boot gates pass.

Ordering and invariants
-----------------------

The direct entries preserve the original contracts:

1. Public argument validation rejects caller-supplied internal flags, adds
   the required mode flags, validates a caller-visible lock state, rejects
   mixed ``FOLL_GET`` and ``FOLL_PIN``, and rejects long-term use without a
   pin.
2. Slow acquisition acquires a missing mmap read lock, marks the mm as
   pinned for pin mode, adds ``FOLL_GET`` for ordinary page-array requests,
   and retains responsibility for releasing a lock it acquired.
3. VMA validation runs before signals or page-table access. A fault can drop
   the mmap lock. Rust records that state, checks pending signals, reacquires
   the lock, retries one page with ``FOLL_TRIED``, and returns to bulk
   acquisition after success.
4. Slow acquisition returns every acquired page and the remaining partial
   count. A multi-page folio acquires its additional references before
   publishing page pointers. Archive-private flush ordering occurs for every
   published page.
5. A hard acquisition error returns the number of pages already acquired.
   Returning a negative error never discards pages already visible to the
   caller. Test-only forced failure rolls back every acquired slot before it
   returns.
6. Long-term pin calls retain their task allocation scope across acquisition
   and migration retry. Rust selects the migration primitive, retries only
   on ``-EAGAIN``, restores allocation state, and returns either an error or
   the acquired page count.
7. Fast pin acquisition brackets the lockless walk with the mm write-protect
   sequence and disabled interrupts. A changed sequence or test-injected
   failure releases every page reference acquired by that walk before the
   entry returns.
8. Fast GUP validates external flags, checks range arithmetic and the task
   address limit, acquires fast pages, and passes only the remaining range to
   the slow state. Partial fast success is returned even when the slow
   continuation reports an error.
9. Release walks pages in caller order and groups equal folios. Dirty-lock
   release checks dirty state before taking the folio lock, marking, and
   unlocking. Range release checks physical contiguity and releases exactly
   the page count represented by each folio.
10. A failed test injection at a release entry returns before changing a
    reference. The caller still owns the pin and can retry through the same
    entry without leaking or double-releasing it.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all fourteen symbols. Their ``mm/gup.o`` objects define none
of the entries and retain exactly 52 ``rust_helper_gup_pin_*`` helpers.

Fallback and non-direct KASAN ``mm/gup.o`` objects define all fourteen
complete C entries and zero package helpers. C-only ``mm/gup.o`` also
defines all fourteen complete C implementations and zero package helpers.
Their Rust objects, when present, define no selected entry.

Every configuration keeps all fourteen exported symbols: three GPL-only fast
entries and eleven normal exports. External-module probes that reference all
fourteen entries resolve every symbol in Native, Fallback, and Production
builds and report no package-related undefined symbols.

The helper audit reports 52 declarations in the header, 52 matching
definitions in Native C objects, 52 matching definitions in Production C
objects, and zero definitions in Fallback, KASAN, and C-only C objects.
Disassembly contains fourteen Native Rust bodies, fourteen Fallback C bodies,
and fourteen Production Rust bodies.

Testing
-------

``CONFIG_GUP_PIN_STATE_KUNIT_TEST`` registers the ``gup-pin-state`` suite.
It contains eight cases:

1. Flag and range validation, warning suppression, zero-length requests,
   overflow, missing mappings, and caller-visible completion counts.
2. Locked, unlocked, remote, partial, and pinned slow acquisition, including
   entry failure and retry through the same operation.
3. Fast-only, ordinary fast, and pin-fast acquisition, missing-page
   fast-only behavior, entry failure, and successful retry.
4. Partial slow acquisition that returns only valid pages and releases them
   without changing reference counts.
5. Single-page, array, dirty-lock, contiguous-range, and folio release,
   including physical and folio ordering and restored reference counts.
6. Entry failure for each of the fourteen direct entries. Acquisition entries
   publish no page. Every release entry leaves its pin in place so the caller
   can retry and complete the release.
7. Test-injected failure after the first slow page, bulk rollback after a
   fast walk, and an injected release failure followed by retry.
8. Four kernel worker threads performing 16 iterations of fast pin, unlocked
   pin, and fast-only get acquisition while checking completion counts and
   page references.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all eight cases
at SMP1 and SMP4. The eight focused starts report 64 passes, zero failures,
zero skips, and no BUG, WARNING, data-race, KASAN, KCSAN, or lockdep report.

Native SMP4 also passes the adjacent ``mm_lifetime`` (6 cases),
``exit_mmap`` (2), ``dup_mmap`` (2), ``mmap-entry-state`` (4),
``page-table-map-state`` (7), ``page-table-walk-state`` (9), and
``process_vm_access_state`` (6) suites. The seven runs report 36 passes.

Production SMP1 and SMP4, Fallback SMP4, and C-only SMP4 reach only the
expected missing-root-filesystem panic.

Validation gate
---------------

All eight final package configurations pass ``LLVM=1 W=1`` without Rust or
changed-package warnings:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production enable
``CONFIG_RUST_GUP_PIN_STATE``. Fallback and KASAN disable it. C-only disables
Rust. The KUnit option is enabled only in Native, KASAN Native, KCSAN,
PREEMPT_RT, and their focused runs. ``CONFIG_KUNIT_ALL_TESTS`` is disabled in
every relevant build.

The KASAN and KASAN Native builds use ``KCFLAGS=-Wframe-larger-than=4096``.
Native and Production Clippy pass. Scoped formatting, Rustfmt, Rustdoc,
focused Sphinx generation, strict checkpatch, ``git diff --check``, object
and helper audits, disassembly, export checks, and external-module probes
pass. Strict checkpatch ignores conditional export placement, preserved
``BUG_ON()``, and generated patch path-change warnings with recorded evidence.

Risks
-----

The behavior risk is a wrong VMA permission decision, short flag validation,
incorrect partial count, erroneous fault retry, or wrong long-term migration
selection.

The reference risk is a missing page reference, over-release, incorrect
``FOLL_PIN`` accounting, failure to roll back a partial result, or a released
pin when a test-injected release returns early.

The synchronization risk is an unmatched mmap-lock acquisition or release,
write-protect sequence mismatch, page-table walk outside the interrupt guard,
wrong folio dirty-lock order, or stale dirty or cache state. KASAN Native,
KCSAN, and PREEMPT_RT with lockdep cover the retained primitives.

The boundary risk is a helper that chooses public-entry policy, a missing
architecture primitive, a direct entry that depends on a C implementation,
or a Native and Production helper body that differs.

The ABI risk is a changed signature, an added or removed Rust export, changed
ordinary or GPL ownership, missing fallback C bodies, or a direct C body left
in Native or Production objects.

Review conditions
-----------------

Reopen this package if the signature, linkage, return contract, or export
class of any selected entry changes.

Reopen this package if Native or Production again defines a selected entry in
C, or if the Rust module stops defining one of the fourteen entries.

Reopen this package if Fallback or C-only stops defining all fourteen complete
C implementations, or if either configuration starts defining the 52
helpers.

Reopen this package if a helper starts choosing public validation, lock
state, fault retry, partial-result policy, fast fallback, sequence checking,
release grouping, dirtying, or rollback; if the helper count or prefix
changes; or if retained migration, page-table, lock, or page/folio
ownership changes.
