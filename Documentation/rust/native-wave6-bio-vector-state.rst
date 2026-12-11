.. SPDX-License-Identifier: GPL-2.0

Native BIO vector state
=======================

Scope
-----

This package moves BIO page and folio publication, iterator-backed vector
construction, vector copying, page release, dirty checking, and advancement
into native Rust. It is the first production package in Stage L of Wave 6.

The package adds ``CONFIG_RUST_BIO_VECTOR_STATE`` as a Rust suboption. The
option depends on the native I/O iterator package. It defaults to enabled.
The complete C implementation remains available when the option is disabled
or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``__bio_add_page()``.
* ``bio_add_virt_nofail()``.
* ``bio_add_page()``.
* ``bio_add_folio_nofail()``.
* ``bio_add_folio()``.
* ``bio_add_vmalloc_chunk()``.
* ``bio_add_vmalloc()``.
* ``__bio_release_pages()``.
* ``bio_iov_iter_set()``.
* ``bio_iov_iter_get_pages()``.
* ``bio_copy_data()``.
* ``bio_free_pages()``.
* ``bio_set_pages_dirty()``.
* ``bio_check_pages_dirty()``.
* ``__bio_advance()``.

Rust owns page, folio, direct-mapping, and vmalloc vector admission, merge and
append selection, iterator-backed vector publication, page extraction and rollback,
alignment trimming, vector copying, pinned-folio release, dirty publication and
deferred check selection, allocated-page release, and BIO advancement.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The BIO, BIO vector, block-vector iterator, I/O iterator, page, and folio
  layouts.
* Vector flag, capacity, field, mapping, page-map, and merge operations.
* Direct-mapping and vmalloc address translation and flush operations.
* Iterator segment, count, advance, revert, extraction, and alignment operations.
* Page pin, unpin, allocation, release, dirty, and page-map operations.
* The dirty workqueue lock, list publication, work scheduling, and deferred
  task-context release.
* Integrity and crypto advancement operations.
* The complete C fallback.

The package uses 39 narrow C helpers. Each helper exposes one layout access,
field operation, page or folio primitive, iterator operation, workqueue
publication, or integrity operation. A helper must not select a production
state-machine transition.

Page and folio publication
--------------------------

``bio_add_page()`` rejects clones, zero-length ranges, ranges beyond
``BIO_MAX_SIZE``, incompatible devices, pages on different page maps, and
capacity exhaustion. Rust merges a compatible adjacent range before it appends
a vector. A direct append sets the no-merge request flag for peer-to-peer DMA
pages.

The no-failure entries retain the C warning and capacity contracts. They
publish one vector after the caller supplies a free slot. Folio publication
selects the page that contains the requested offset and converts the folio
offset to a page offset.

VMalloc publication splits a range at each page boundary. A write flushes each
published chunk through the retained vmalloc flush primitive. A partial append
stops the whole-vmalloc operation and returns failure.

Iterator extraction
-------------------

A block-vector iterator is forwarded into the BIO without copying its vectors.
Rust publishes the vector pointer, iterator index, offset, and count, and sets
the cloned flag. A misaligned vector returns ``-EINVAL``.

For user and kernel page extraction, Rust sets the pinned flag when extraction
will pin user pages. It enables peer-to-peer DMA when the queue permits that
mode. The extraction loop records vector count and byte-count progress until
the iterator ends, capacity ends, or extraction stops after partial progress.

A misaligned extraction releases every page from the current extraction and
clears the pinned flag. Alignment trimming reverts iterator progress, removes
excess vectors, unpins rejected pages, and returns ``-EFAULT`` if it removes
the first vector.

Release and dirty state
-----------------------

``__bio_release_pages()`` walks all published vectors, optionally marks each
folio dirty, and unpins the pages covered by each vector. It supports multi-page
folios.

``bio_set_pages_dirty()`` marks all published folios dirty with the retained
folio operation. ``bio_check_pages_dirty()`` checks each folio in completion
context. A clean folio defers release to the retained workqueue. If all folios
remain dirty, Rust releases the pages and drops the completion reference.

``bio_copy_data()`` copies the shorter of the two BIO lengths in vector-sized
steps. ``bio_free_pages()`` releases one allocated page for each published
vector. ``__bio_advance()`` preserves integrity, crypto, and iterator
advancement order.

Failure behavior
----------------

The native test controls observe 18 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it. The stage counter records each transition once.

Focused tests cover page and folio appends, direct and vmalloc publication,
block-vector iterator forwarding, copying, advancement, allocated-page release,
dirty publication, deferred checking, injected failures, stage observation, and
four concurrent workers.

Focused tests
-------------

``CONFIG_BIO_VECTOR_STATE_KUNIT_TEST`` adds the ``bio_vector_state`` suite.
The behavior cases run with the native Rust and C implementations.

The suite covers:

* Page and folio merge and append.
* Direct-mapping and page-bounded vmalloc publication.
* Block-vector iterator forwarding and advancement.
* Vector copying, advance, and allocated-page release.
* Dirty publication and deferred dirty checking.
* Four concurrent workers with 64 page publication and release cycles.
* Native failure injection and stage observation.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run eight
cases. Fallback and C-only configurations run six behavior cases.

The adjacent ``bio_block_lifecycle`` suite passes ten cases on SMP1 and SMP4.
The adjacent ``bio_request_state`` suite passes five cases on SMP4. SMP1 passes
four cases and skips its two-CPU concurrency case by design.

ABI behavior
------------

The 15 production entries keep their original export classes:

* Five entries remain ordinary exports.
* Six entries remain GPL-only exports.
* Four iterator and dirty-state entries remain unexported.

The 39 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust GPL exporter skips all 11 exported
production entries so the retained C export annotations define the exact
classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The BIO, BIO vector, block-vector iterator, I/O iterator, page, or folio
  layout changes.
* Vector capacity, merge, page-map, clone, pinned, or no-merge semantics change.
* Direct-mapping, vmalloc, allocation, release, dirty, or workqueue semantics
  change.
* Iterator extraction, alignment, revert, or partial-progress behavior changes.
* Integrity or crypto advancement order changes.
* A production entry changes export class or module restriction.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-12.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, adjacent,
  and Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT passed eight focused cases on SMP1 and
  SMP4. Fallback and C-only passed six behavior cases on SMP1 and SMP4.
* Native and diagnostic runs reported no KASAN, KCSAN, lockdep, RCU, or
  atomic-sleep diagnostics for the package.
* The adjacent BIO lifecycle and request suites passed the cases listed above.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all 15 production entries.
  ``block/bio.o`` defines the 39 helpers and has no package production body.
* Native and Production ``Module.symvers`` preserve the five ordinary, six GPL,
  and four unexported classifications.
* The production image contains no package test object or test control.
* Proprietary and GPL modules load all exported entries. Four negative modules
  select one unexported entry each and fail at modpost and runtime.
* Reverse disassembly shows that native entries call narrow helpers and do not
  forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
