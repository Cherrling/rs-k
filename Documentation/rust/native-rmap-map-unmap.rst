.. SPDX-License-Identifier: GPL-2.0-only

Native reverse-map insertion and removal
========================================

Introduction
------------

``CONFIG_RUST_RMAP_MAP_UNMAP`` selects native Rust for reverse-map
insertion, removal, and anonymous mapping moves. The option builds on the
native Rust page allocation, page release, page-cache, and page-fault
boundaries.

Rust defines ten production entries:

* ``folio_move_anon_rmap()``
* ``folio_add_anon_rmap_ptes()``
* ``folio_add_anon_rmap_pmd()``
* ``folio_add_new_anon_rmap()``
* ``folio_add_file_rmap_ptes()``
* ``folio_add_file_rmap_pmd()``
* ``folio_add_file_rmap_pud()``
* ``folio_remove_rmap_ptes()``
* ``folio_remove_rmap_pmd()``
* ``folio_remove_rmap_pud()``

Ownership boundary
------------------

Rust owns these decisions:

* Small-folio and large-folio mapcount transitions.
* Per-page and entire-folio mapcount transitions.
* First-mapping and final-unmapping detection.
* Anonymous exclusive-page publication.
* Partial-map detection and deferred-split publication.
* Anonymous mapping move publication.
* Mapping-statistic update order.
* Mlock and munlock call order.
* PTE, PMD, and PUD entry dispatch.

C retains these primitives:

* Page, folio, VMA, anon_vma, and page-table layouts.
* Mapcount atomics and large-mapcount operations.
* Page and folio flags.
* Reference locks and mapping stores.
* Page-table locks and TLB maintenance.
* Anonymous index and root computation.
* Statistics, mlock, deferred-split, and memory-cgroup operations.
* Diagnostics and the complete fallback implementation.

The helper ABI is in ``include/linux/rmap-rust.h``. The helpers perform layout
access, atomic transitions, flag updates, diagnostics, and accounting. They do
not define the ten production entries.

Map and unmap transitions
-------------------------

A PTE addition updates the mapped-page count. It updates per-page mapcounts
when they are enabled. A large-folio addition also updates the large
mapcount. A PMD or PUD addition updates the entire-folio mapcount. Rust
derives the statistic delta from these transitions.

An anonymous addition validates the anonymous mapping, publishes exclusive
pages, checks the anon_vma root and index, and runs mlock after the complete
mapping state becomes visible. A file addition warns on an anonymous folio,
updates mapcount state, and then runs mlock.

A new anonymous folio publishes its anon_vma, index, swapbacked state, page
flags, mapcounts, statistics, and multi-size THP state. PTE, PMD, and PUD
removal paths perform inverse mapcount transitions. Partial anonymous large
folios enter the deferred-split path before statistics and munlock changes.

Focused KUnit
-------------

``CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST`` enables
``lib/tests/test_rmap_map_unmap.c``. The native configuration runs six cases.
The native configuration with transparent huge pages runs seven cases.
Fallback and C-only configurations run five cases.

The cases cover:

* Anonymous PTE addition and removal.
* File-backed PTE addition and removal.
* Anonymous mapping moves.
* New anonymous mapcount initialization.
* PMD-sized anonymous addition and removal.
* PMD-sized file-backed addition and removal.
* Partial large-folio removal and deferred-split publication.
* PTE, PMD, and PUD early-failure injection.
* Four concurrent workers mapping one shared page-cache folio.

The PUD entry is compiled and failure-tested on the transparent-hugepage
build. The test matrix does not allocate a PUD-sized folio.

Validation
----------

These configurations passed SMP1 and SMP4:

* Native Rust with six of six cases.
* Native Rust with transparent huge pages with seven of seven cases.
* Native Rust with transparent huge pages and no page mapcount with seven
  of seven cases.
* Rust fallback with five of five cases.
* C-only with five of five cases.
* KASAN with six of six cases.
* PREEMPT_RT with lockdep and six of six cases.

The focused matrix completed 14 boots and 84 cases. Native and fallback
production images first reached the expected missing-root-filesystem panic.
The production matrix passed with KUnit test options disabled and
``kunit.enable=0``. It completed two SMP1 and SMP4 boots.

Native ``rust/kernel.o`` defines each of the ten entries once. Native
``mm/rmap.o`` defines none of them. Fallback and C-only ``mm/rmap.o`` define
each entry once. The final native image contains one definition of each entry.
Native ``Module.symvers`` retains the existing GPL exports and contains no
focused-test symbol.

Rustfmt, Clippy, Rustdoc, targeted ``W=1`` compilation, strict checkpatch, and
``git diff --check`` complete the gate. Strict checkpatch reports the retained
VM validation primitives.

Risk and reopening conditions
-----------------------------

A wrong small-folio initialization can make a mapped PTE appear unmapped. A
wrong exclusive-page transition can expose private memory. A wrong
entire-folio transition can corrupt THP accounting. A wrong partial-map
decision can delay a folio split or queue the wrong folio. A wrong mlock or
statistic order can leave a folio unevictable or misaccounted.

Reopen this boundary if mapcount layouts, page flags, rmap levels, anon_vma
locks, mlock protocol, deferred-split protocol, THP accounting, statistics,
or the fallback implementation changes.
