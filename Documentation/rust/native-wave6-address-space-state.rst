.. SPDX-License-Identifier: GPL-2.0

Native address-space state
==========================

Scope
-----

This package moves address-space initialization, mapped-range publication,
page-cache truncation, final truncation, range invalidation, inode-size
transition, and hole-punch state into native Rust. It is the second production
package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_ADDRESS_SPACE_STATE`` as a Rust suboption. The
option depends on the native I/O iterator package. It also requires an MMU and
defaults to enabled. The complete C implementation remains available when the
option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``address_space_init_once()``.
* ``unmap_mapping_pages()``.
* ``unmap_mapping_range()``.
* ``truncate_inode_pages()``.
* ``truncate_inode_pages_final()``.
* ``invalidate_inode_pages2()``.
* ``truncate_pagecache()``.
* ``truncate_setsize()``.
* ``truncate_pagecache_range()``.

Rust owns address-space field initialization order, page-index range
normalization, overflow clamping, mapped-range publication, final-exit
publication, xarray lock cycling, inode-size reads and writes, extension
handling, unmap and truncate order, hole-punch contraction, and failure
recovery.

The inode initializer now calls ``address_space_init_once()`` for embedded
inode address spaces. Therefore the native Rust initializer also replaces the
private C initializer on the inode construction path.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Address-space, inode, xarray, maple-tree, and folio layouts.
* Xarray, read-write semaphore, spinlock, and reverse-map tree initialization.
* Address-space exiting and empty-state access.
* The mapped-range tree lock and traversal.
* The range truncation and range invalidation engines.
* Page-cache lookup, removal, folio split, and folio invalidate operations.
* Filesystem, writeback, DAX, and shared-memory callbacks.
* The complete C fallback.

The package uses 13 narrow C helpers. Each helper exposes one layout clear,
initializer, field read or write, state query, lock cycle, or tree traversal.
A helper must not select the next address-space state-machine step or forward
a production entry to C.

Initialization
--------------

``address_space_init_once()`` clears the mapping and then initializes the
page xarray, reverse-map read-write semaphore, private spinlock, and
reverse-map tree. C helpers perform each layout-sensitive operation.

The initialization order matches the original C path. The inode allocator and
the focused suite use the same entry.

Mapped-range publication
------------------------

``unmap_mapping_pages()`` converts a starting page index and page count into
an inclusive last index. A zero count or wraparound publishes the maximum page
index. C acquires the reverse-map lock and traverses the tree only when pages
are mapped.

``unmap_mapping_range()`` rounds the range outwards in bytes. Rust computes
the inclusive end in a wider signed integer so an overflow cannot wrap the
range. An end outside the page-index domain saturates the count to the end of
the address space.

Truncation
----------

``truncate_inode_pages()`` removes cache entries from a starting byte offset
to the end of the mapping. ``truncate_inode_pages_final()`` publishes the
exiting flag, cycles the page xarray lock when entries remain, and then
truncates the mapping from offset zero.

The lock cycle orders final teardown after any lockless tree update that did
not observe the exiting flag. Rust performs no allocation between these
steps.

``truncate_pagecache()`` preserves the required three-step order:

1. Unmap the range for efficiency.
2. Truncate page-cache entries.
3. Unmap the range again for correctness.

The second unmap removes private pages that can become copy-on-write pages
after the first unmap.

``truncate_setsize()`` reads the old inode size, publishes the new size, calls
the page-cache extension handler after an extension, and then truncates the
page cache. ``truncate_pagecache_range()`` contracts a hole inward, unmaps only
a non-empty interior range, and then removes the page-cache range.

Rust reads ``i_size`` through a narrow helper. This preserves the original
direct read for synthetic inodes whose sequence counter is not initialized.

Failure behavior
----------------

The native test controls observe 35 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it.

Focused tests cover initialization, page-cache truncation, final teardown,
full invalidation, page-cache size changes, range holes, mapped page-table
entries, four concurrent independent mappings, and all failure controls.

Focused tests
-------------

``CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST`` adds the ``address_space_state``
suite. The behavior cases run with the native Rust and C implementations.

The suite covers:

* Empty and unmapped address-space initialization.
* Page-cache truncation from an offset and from zero.
* Exiting-flag publication and final truncation.
* Full page-cache invalidation.
* Size reduction, size extension, and direct page-cache truncation.
* Hole-punch page-cache and mapped-page behavior.
* Actual shared-memory mapping and page-table removal.
* Four concurrent independent mappings.
* All 35 native stages and injected failures.

Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep configurations run
seven cases. Fallback and C-only configurations run six behavior cases.

ABI behavior
------------

The nine production entries keep their original export classes:

* Seven entries remain ordinary exports.
* ``unmap_mapping_pages()`` remains GPL-only.
* ``invalidate_inode_pages2()`` remains GPL-only.

The 13 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust GPL exporter skips all nine production
entries so the retained C export annotations define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The address-space, inode, xarray, reverse-map tree, or folio layout changes.
* Address-space initialization order or lock construction changes.
* Mapped-range locking, traversal, or page-index saturation changes.
* Exiting-state publication, xarray lock cycling, or final truncation order
  changes.
* Page-cache truncation, invalidation, folio removal, or filesystem callback
  behavior changes.
* Inode-size publication or page-cache extension ordering changes.
* Hole-punch rounding or private copy-on-write policy changes.
* A production entry changes export class.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-10.

* Native, Fallback, and C-only passed ``LLVM=1 W=1`` builds.
* KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep passed focused boots.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT pass seven cases on SMP1 and
  seven cases on SMP4.
* Fallback and C-only pass six behavior cases on SMP1 and six behavior cases
  on SMP4.
* The final Fallback build defines all nine production entries in C objects
  and contains no Rust helper or Rust test symbols.
* The adjacent ``filemap_page_cache`` suite passes 14 cases on SMP1 and 14
  cases on SMP4.
* The concurrent cases use four workers and independent mappings.
* Production passes the vfork probe on SMP1 and SMP4.
* A proprietary external module imports all seven ordinary entries. A GPL
  external module imports both GPL-only entries.
* Symbol, disassembly, helper, export, and external-module checks pass.
* Rustfmt, Clippy, Rustdoc, Sphinx, clang-format, strict checkpatch, and
  ``git diff --check`` pass.
