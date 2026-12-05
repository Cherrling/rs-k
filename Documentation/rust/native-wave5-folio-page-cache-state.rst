.. SPDX-License-Identifier: GPL-2.0

Wave 5 folio page-cache classification state
============================================

Scope
-----

This package moves folio mapping and mapping-capability classification into
native Rust. It is the fourth production package in Stage E of Wave 5.

The package adds ``CONFIG_RUST_FOLIO_PAGE_CACHE_STATE`` as a Rust suboption.
The option depends on ``CONFIG_RUST`` and ``CONFIG_MMU``, and defaults to
enabled. The original C definitions remain complete when the option is
disabled or Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``folio_mapping()``.
* ``folio_flush_mapping()``.
* ``folio_inode()``.
* ``mapping_large_folio_support()``.
* ``mapping_pmd_folio_support()``.
* ``mapping_max_folio_size()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations keep the original out-of-line and inline C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Slab rejection before the folio mapping pointer is read.
* Swap-cache selection of the global swap address space.
* Anonymous and KSM tagged-mapping rejection.
* Swap-cache classification for cache-flush mapping lookup.
* Host inode selection from a page-cache mapping.
* Maximum folio order classification for large-folio support.
* Minimum and maximum order comparison for PMD-folio support.
* Page-size conversion from the maximum folio order.
* Anonymous-mapping diagnostic ordering for the two capability checks.

The six production entries are Rust functions. Every branch, order
comparison, and returned value is production code, not a test-only model.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The folio, page, address-space, inode, and swap layouts.
* Page flags, swap-cache flags, folio mapping storage, and folio order storage.
* Anonymous and KSM mapping tag values.
* Swap address-space selection.
* Architecture page geometry and the PMD order.
* Anonymous-mapping diagnostics.
* Ordinary export metadata and the complete fallback implementation.

The helpers read one layout field, classify one existing flag, invoke one
existing page-geometry value, or run one existing diagnostic. They do not
select a production entry, combine a classification result, or forward a
production call to a C implementation.

State behavior
--------------

``folio_mapping()`` returns null for a slab folio. A swap-cache folio returns
the swap address space. A tagged anonymous or KSM mapping returns null. Other
folios return their untagged mapping pointer, including an untagged null
pointer.

``folio_flush_mapping()`` returns null for a swap-cache folio. Other folios
use the complete ``folio_mapping()`` classification.

``folio_inode()`` reads the host inode from the page-cache mapping. The
original caller contract still requires a folio that belongs to the page
cache.

``mapping_large_folio_support()`` warns once if an anonymous mapping reaches
the page-cache capability check. It returns true only when the maximum folio
order is greater than zero.

``mapping_pmd_folio_support()`` returns false when transparent huge pages are
disabled. Otherwise it warns once for an anonymous mapping. It returns true
when the mapping minimum order is no greater than ``PMD_ORDER`` and the
maximum order is no less than ``PMD_ORDER``.

``mapping_max_folio_size()`` shifts the base page size by the mapping maximum
folio order. The unsigned value and shift contract match the C implementation.

Failure behavior
----------------

The six entries allocate no memory, take no locks, and report no error
result. They contain no rollback or retry path. Failure injection therefore
does not apply to these classification operations. Test-only stage counters
verify that every production entry runs its Rust body. Those counters do not
change a classification result.

Focused tests
-------------

``CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST`` adds the
``folio_page_cache_state`` suite. Common cases cover an untagged mapping, an
anonymous mapping, a null mapping, a swap-cache mapping, cache-flush mapping,
host inode selection, large-folio support, PMD-folio support, maximum folio
size, and four-worker concurrency.

Native cases also verify one call into each Rust stage and reject an invalid
stage index. SMP4 runs four workers for 128 classification rounds each. SMP1
configurations skip the concurrency case.

ABI behavior
------------

``folio_mapping()`` was already out of line and used an ordinary
``EXPORT_SYMBOL`` record. The other five entries were inline in C and acquire
ordinary ``EXPORT_SYMBOL`` records when the native option is enabled.

Native, KASAN, and PREEMPT_RT builds define all six entries in
``rust/kernel.o``. Fallback and C-only builds define ``folio_mapping()`` in
``mm/util.o`` and compile the other five entries inline. Native
``mm/util.o`` retains the ordinary export records without a second function
body. The Rust automatic GPL export generator excludes all six entries to
prevent duplicate export records.

Validation record
-----------------

The package was validated on 2026-12-05 against baseline
``da37dc518535144d3533231bd1beca8b874f7872``. Native, fallback, and C-only
builds use GCC 16.2.0. KASAN and PREEMPT_RT with lockdep use Clang and LLD
21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3 runs the focused boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 7 pass, 1 skip
     - 8 pass
   * - Fallback
     - 6 pass, 1 skip
     - 7 pass
   * - C-only
     - 6 pass, 1 skip
     - 7 pass
   * - KASAN
     - 7 pass, 1 skip
     - 8 pass
   * - PREEMPT_RT with lockdep
     - 7 pass, 1 skip
     - 8 pass

The ten focused boots pass 71 cases with three expected SMP1 concurrency
skips. No case fails. The KASAN logs contain no KASAN report. The PREEMPT_RT
lockdep logs contain no lock dependency complaint or suspicious RCU use. No
focused boot contains a BUG, Oops, RCU stall, or unexpected panic.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define all six
entries. Native ``mm/util.o`` contains the ordinary export records and an
undefined reference to ``folio_mapping()``. Fallback and C-only
``mm/util.o`` objects define ``folio_mapping()``. Each linked image has one
strong definition per out-of-line entry.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list all six entries as
ordinary ``EXPORT_SYMBOL`` records. A proprietary external module imports all
six entries. Fallback and C-only builds compile five entries inline and import
only the original ``folio_mapping()`` symbol. A production image without test
selectors loads the proprietary module, runs all six classifications, and
shuts down without a runtime failure.

Disassembly shows the complete classification bodies in ``rust/kernel.o``.
No production entry is a C forwarding wrapper.

Targeted ``W=1`` builds for the changed Rust, helper, and test objects pass
in all five configurations. The changed Rust file passes ``rustfmt --check``.
Clippy, Rustdoc, focused Sphinx, changed-line clang-format, the Kconfig symbol
scan, and ``git diff --check`` pass. Strict checkpatch reports no errors. It
reports four export-placement warnings required by the Rust export
aggregator, one generic new-file inventory warning, and four function-call
layout checks required by clang-format. Focused Sphinx reports only
pre-existing cross-reference warnings outside this package.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The folio, address-space, inode, or swap layout changes.
* Anonymous or KSM mapping tags change.
* Swap-cache storage or swap address-space selection changes.
* Folio minimum or maximum order storage changes.
* Architecture page size or PMD order selection changes.
* A diagnostic changes from warning once to a stronger policy.
* The ordinary export class changes.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the six production entries.
* A fallback or C-only caller starts to use a native state symbol.
