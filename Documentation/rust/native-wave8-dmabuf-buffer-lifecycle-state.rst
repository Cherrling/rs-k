.. SPDX-License-Identifier: GPL-2.0

Wave 8 native DMA-buf buffer lifecycle state
============================================

Scope
-----

This Stage A package moves DMA-buf shared-buffer creation, global-list
publication, file-descriptor and file-reference transfer, live-object
iteration, list removal, failure rollback, and final release from C into
native Rust. Rust owns the lifecycle state machine while C retains shared
layouts, anonymous-file and VFS operations, fd-table operations, module
references, the global list mutex, allocator and reservation primitives,
exporter callbacks, tracepoints, export metadata, and the complete fallback.

``CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE`` depends on ``RUST`` and selects
the otherwise hidden ``DMA_SHARED_BUFFER`` option. It defaults to enabled.
Disabling it restores the complete C implementations. C-only builds disable
Rust and retain the same complete C implementations.

Direct definitions
------------------

Rust directly defines these eleven production entries:

* ``dma_buf_export()`` owns export validation, exporter-module acquisition,
  anonymous-file creation, internal or external reservation selection,
  allocation and initialization order, file linkage, global publication,
  trace publication, and every pre-publication unwind.
* ``dma_buf_fd()`` owns null and file validation, fd reservation, trace
  publication, and fd installation after reservation succeeds.
* ``dma_buf_fd_install()`` owns a pre-reserved fd's final trace and
  installation publication after all fallible preparation succeeded.
* ``dma_buf_get()`` owns fd acquisition, DMA-buf file validation, invalid-file
  cleanup, private-buffer validation, trace publication, and owned reference
  transfer.
* ``dma_buf_put()`` owns null and file validation, trace publication, and
  consumption of one caller-owned file reference before deferred final
  release.
* ``dma_buf_iter_begin()`` owns mutex acquisition, first-live-buffer search,
  file-ref acquisition, and locked reference publication.
* ``dma_buf_iter_next()`` owns mutex acquisition, release of the current
  traversal reference, next-live-buffer search, and locked reference handoff.
* ``__dma_buf_list_add()`` owns locked publication of a fully initialized
  buffer into the global list.
* ``__dma_buf_list_del()`` owns null handling and locked removal of a live
  buffer from the global list.
* ``dma_buf_file_release()`` owns VFS file-type validation and the buffer's
  live-list removal result.
* ``dma_buf_release()`` owns final active-state checks, exporter release,
  internal-reservation finalization selection, attachment-empty validation,
  exporter-module release, name release, and buffer release.

All eleven definitions preserve their original function prototypes. The five
public symbols retain their GPL-only ``DMA_BUF`` namespace export metadata.
The other six symbols are unexported. Rust defines every symbol directly when
the package is enabled. C contains no public wrapper that tail-calls Rust. The
original C production bodies are excluded by the same configuration switch,
while the retained C export metadata remains outside that switch.

The attachment, DMA-mapping, CPU-access, poll, mmap, vmap, ioctl, sysfs, and
debugfs state remain complete C operations in separate production boundaries.

Ownership and ordering
----------------------

A successful export returns exactly one live buffer allocation backed by one
live anonymous file. The exporter module reference is acquired before any
allocation or publication and is released exactly once on either a
pre-publication failure or final release.

Rust selects a combined allocation containing one ``struct dma_buf`` and one
embedded ``struct dma_resv`` when the exporter supplies no reservation. When
the exporter supplies a reservation, Rust still reserves one trailing byte so
that the embedded-reservation address comparison remains unambiguous. Rust
initializes and finalizes only its internal reservation and never finalizes a
caller-owned reservation.

Rust writes every buffer field before linking the file, initializes the name
lock, waitqueue, callback state, and attachment list before file publication,
and links both the file's private data and dentry filesystem data before list
publication. The buffer enters the global list only after all fallible setup
and linkage have succeeded.

The successful export reference is transferred to an fd by
``dma_buf_fd_install()`` or installed directly by ``dma_buf_fd()``.
``dma_buf_get()`` acquires a new file reference and rejects a non-DMA-buf file
after releasing that acquisition. ``dma_buf_put()`` consumes one owned file
reference through deferred ``fput()``. VFS calls the Rust-defined file-release
callback, then final dentry release after the last reference disappears.

Global iteration holds the retained list mutex while testing each file-ref
atomic. A live traversal reference is returned only after acquisition and the
mutex is released. Continuing iteration reacquires the mutex before consuming
the previous traversal reference and acquiring the next live reference. The
final release removes list membership before calling the exporter release
callback, finalizing an internal reservation, checking attachment state,
dropping the exporter module, releasing the name, and releasing the buffer.

Shared layouts
--------------

Rust reads and writes through the generated bindings and the narrow projection
header ``include/linux/dmabuf-buffer-lifecycle-rust.h``:

* ``struct dma_buf`` for private data, operations, size, exporter name,
  exporter module, embedded or external reservation pointer, backing file,
  global-list node, attachment list, name lock, waitqueue, callback state, and
  final-release diagnostics.
* ``struct dma_buf_export_info`` for private data, operations, size, name,
  module owner, supplied reservation, and fd flags.
* ``struct dma_buf_ops`` for required map, unmap, and release callbacks,
  optional paired pin and unpin callbacks, and the exporter release ABI.
* ``struct file``, ``struct inode``, ``struct dentry``, and
  ``struct dma_resv`` for VFS linkage, file callbacks, reservation placement,
  and final cleanup.
* ``struct list_head`` for buffer membership and the attachment-empty check.

These structures cross DMA-buf core code, exporters, importers, VFS, external
modules, and the embedded reservation allocation. Rust preserves their exact C
ABI and does not introduce a duplicate representation.

Call composition
----------------

``dma_buf_export()`` first rejects missing private data, operations, or
required callbacks and rejects unpaired pin and unpin callbacks. It then
acquires the exporter module, creates the anonymous backing file, allocates the
selected combined size through a zeroing allocator, projects all retained
fields, initializes state and reservation, links the file and dentry, publishes
the buffer through ``__dma_buf_list_add()``, and emits the export trace.
Injected file, allocation, and fd-reservation failures unwind in reverse
acquisition order and permit an immediate successful retry.

The three fd paths retain one ownership invariant. ``dma_buf_fd()`` reserves
the fd before tracing or installation and returns a reservation error without
changing the buffer. Pre-reservation callers use
``dma_buf_fd_install()`` only after copy-to-user and other fallible work pass.
``dma_buf_get()`` accepts only a live DMA-buf file, releases every rejected
file reference, and returns the same buffer pointer with one additionally
owned reference.

``dma_buf_iter_begin()`` and ``dma_buf_iter_next()`` traverse only buffers
whose file-ref atomic can be acquired under the global mutex. A zero-refcount
buffer is skipped without dereferencing its reservation or exporter state.
Continuing iteration consumes the previous traversal reference and publishes a
next live reference before releasing the mutex. BPF's buffer iterator remains an
unmodified C direct caller of these same symbols.

Retained helpers
----------------

The package adds 33 unexported helpers with the
``rust_helper_dmabuf_buffer_`` prefix in
``drivers/dma-buf/dma-buf.c``. Their shared declarations are in
``include/linux/dmabuf-buffer-lifecycle-rust.h``:

* ``rust_helper_dmabuf_buffer_error_ptr()``,
  ``rust_helper_dmabuf_buffer_is_error()``, and
  ``rust_helper_dmabuf_buffer_error_value()`` project kernel error-pointer
  encoding.
* ``rust_helper_dmabuf_buffer_warn()`` and
  ``rust_helper_dmabuf_buffer_bug()`` retain original warning and invariant
  failure diagnostics.
* ``rust_helper_dmabuf_buffer_try_module_get()`` and
  ``rust_helper_dmabuf_buffer_module_put()`` retain module-reference
  acquisition and release.
* ``rust_helper_dmabuf_buffer_create_file()``,
  ``rust_helper_dmabuf_buffer_fget()``, ``rust_helper_dmabuf_buffer_fput()``,
  ``rust_helper_dmabuf_buffer_fd_reserve()``,
  ``rust_helper_dmabuf_buffer_fd_install()``, and
  ``rust_helper_dmabuf_buffer_is_file()`` retain anonymous-file, fd-table, and
  file-type primitives.
* ``rust_helper_dmabuf_buffer_alloc()``,
  ``rust_helper_dmabuf_buffer_free()``, and
  ``rust_helper_dmabuf_buffer_free_file()`` retain zeroed allocation, final
  buffer release, and failed-file release contracts.
* ``rust_helper_dmabuf_buffer_init_state()``,
  ``rust_helper_dmabuf_buffer_bind_file()``,
  ``rust_helper_dmabuf_buffer_resv_init()``, and
  ``rust_helper_dmabuf_buffer_resv_fini()`` retain lock, waitqueue, list,
  file-linkage, and reservation initialization and teardown primitives.
* ``rust_helper_dmabuf_buffer_list_lock()``,
  ``rust_helper_dmabuf_buffer_list_unlock()``,
  ``rust_helper_dmabuf_buffer_list_add()``,
  ``rust_helper_dmabuf_buffer_list_del()``,
  ``rust_helper_dmabuf_buffer_list_empty()``,
  ``rust_helper_dmabuf_buffer_list_first()``,
  ``rust_helper_dmabuf_buffer_list_next()``, and
  ``rust_helper_dmabuf_buffer_file_ref_get()`` retain the global list mutex,
  list operations, and live-reference atomic.
* ``rust_helper_dmabuf_buffer_ops_release()`` retains the exporter callback ABI.
* ``rust_helper_dmabuf_buffer_trace_export()``,
  ``rust_helper_dmabuf_buffer_trace_fd()``,
  ``rust_helper_dmabuf_buffer_trace_get()``, and
  ``rust_helper_dmabuf_buffer_trace_put()`` retain the four DMA-buf trace
  events and their name-lock policy.

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production C objects
retain all 33 helpers. Fallback, non-direct KASAN, and C-only C objects contain
none of them. Every helper is internal, referenced by the direct Rust module,
and absent from every formal ``vmlinux.symvers`` file.

Failure behavior
----------------

Rust exposes five one-shot KUnit failure gates:

1. ``ExportModule`` rejects exporter-module acquisition before file creation.
2. ``ExportFile`` rejects anonymous-file creation after module acquisition.
3. ``ExportBuffer`` rejects buffer allocation after file creation.
4. ``FdReserve`` rejects fd reservation before trace and installation.
5. ``GetFile`` rejects fd file acquisition before ``fget()``.

Each injected path returns its expected negative value, consumes the supplied
failure token, releases every resource acquired in the current call, does not
publish a partial buffer, and leaves the final-release count unchanged until an
owned buffer reference is actually dropped. Every failure case immediately
performs a successful export, fd acquisition, close, and final put to prove
recovery without a residual token.

The validation case also rejects missing private data, missing operations,
missing map, unmap, or release callbacks, and unpaired pin and unpin callbacks
while suppressing and counting the original warnings. Direct Rust additionally
rejects a null export-information pointer. Null buffer put is warning-suppressed
and counted. Repeated fd acquisitions prove that closing the fd drops one
reference while two separately owned buffer references remain alive until each
is released.

KUnit isolation
---------------

``CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST`` registers the
``dmabuf-buffer-lifecycle-state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=dmabuf-buffer-lifecycle-state

The eight cases are:

1. Internal and external reservation lifecycle, field and file-linkage
   projection, iteration, and final release.
2. Fd installation, repeated fd acquisition, reference conservation, close,
   pre-reserved installation, and final release.
3. Invalid private data, operations, callbacks, callback pairing, null export
   information, and null put validation.
4. Invalid fd and non-DMA-buf fd error paths.
5. Multiple-buffer iteration, reference handoff, list removal, and release.
6. Four-worker concurrent export, fd, acquisition, close, list iteration, and
   final release.
7. Direct-entry stage and trace counts across all eleven production entries.
8. All five injected failures, rollback cleanup, and recovered lifecycle.

The first six behavior cases also run with the complete C implementation. The
direct-entry and failure cases exist only when the Rust package is enabled. The
focused object is ``lib/tests/test_dmabuf_buffer_lifecycle_state.o``.

Four Rust controls use the
``rust_dmabuf_buffer_lifecycle_test_`` prefix. All controls are unexported and
exist only in KUnit-enabled configurations. The four-worker case performs 64
rounds per worker, mixes publication, fd acquisition, close, global iteration,
and release, and skips only when fewer than four CPUs are online.

The exact all-failure selector is:

.. code-block:: text

   kunit.filter_glob=dmabuf-buffer-lifecycle-state.dmabuf_lifecycle_test_case_failure_rollback

The exact adjacent selector is:

.. code-block:: text

   kunit.filter_glob=dma-buf-*

It runs the existing ``dma-buf-fence``, ``dma-buf-fence-chain``,
``dma-buf-fence-unwrap``, and ``dma-buf-resv`` suites enabled by the frozen
``CONFIG_DMABUF_KUNIT_TEST`` option without enabling this package.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all eleven
production entries. Fallback C objects define no package helper, Rust control,
or Rust test bridge. C-only has no package Rust migration object. Fallback,
non-direct KASAN, and C-only Rust objects define no package production entry,
helper projection, or test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases while keeping the Rust production definition absent.
Their focused objects and test controls provide independent C-path validation.

Export and external-module ABI
------------------------------

The five public production entries retain their exact GPL-only and ``DMA_BUF``
namespace export classes and prototypes:

* ``dma_buf_export()``.
* ``dma_buf_fd()``.
* ``dma_buf_fd_install()``.
* ``dma_buf_get()``.
* ``dma_buf_put()``.

The other six production entries, all 33 helpers, and four Rust controls remain
unexported in every build class. No formal ``vmlinux.symvers`` advertises any
private symbol. Existing DMA-buf attachment, mapping, sync-file, import/export,
and ioctl exports retain their existing GPL-only or ordinary classes and exact
signatures.

External GPL modules that import ``DMA_BUF`` link all five public entries and
representative retained GPL-only exports. Namespace-missing modules are
rejected, and proprietary modules cannot relax the original GPL-only or
namespace restrictions. Private-symbol probes reject both GPL and proprietary
licenses for every helper, control, and unexported production symbol.

Risk
----

A reference defect can leak or double-release an exporter module, file, or
buffer allocation. An ordering defect can publish a buffer before its fields,
reservation, or file linkage are complete, consume an iteration reference under
the wrong lock order, remove list membership after final release, or finalize a
caller-owned reservation.

A layout or allocation defect can misplace the embedded reservation, confuse
internal and external reservation storage, under-size either representation,
or corrupt a buffer that crosses VFS and exporter ABIs. A validation or
rollback defect can return a positive pseudo-error, leave a file or module
reference behind, accept unpaired callbacks, or make direct Rust and C fallback
behavior diverge. A boundary defect can expose a private symbol, relax a
GPL-only namespace class, retain a public C tail-call adapter, or move lifecycle
policy into C.

Review conditions
-----------------

* Reopen this boundary only if a retained DMA-buf, VFS, fd-table, reservation,
  list, module, callback, or trace contract changes in a way that invalidates
  the Rust ordering proof.
* Reopen a retained row only when Rust can own its named layout, primitive, or
  callback contract without changing the C ABI, concurrency, or final-release
  semantics.

Exit condition: Remove a retained boundary row only when Rust can own its
named layout, primitive, or callback contract without changing its ordering or
lifetime ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production directly define all eleven production
entries; their C objects retain exactly 33 helpers; Fallback, non-direct KASAN,
and C-only retain all eleven complete implementations; and the eight formal and
four auxiliary builds, focused and failure matrices, adjacent regression,
startup, object, disassembly, strict-frame, external-module, lint,
documentation, and package gates pass.

Validation
----------

Eight formal ``LLVM=1 W=1`` builds (Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production) and four auxiliary
test builds pass without compiler diagnostics.

The 14 focused runs select 100 cases, pass 93, and skip seven expected SMP1
concurrency cases. Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases
at SMP4 and seven with one expected skip at SMP1. Auxiliary Fallback, C-only,
and KASAN-test configurations pass six cases at SMP4 and five with one
expected skip at SMP1. Eight failure-only runs across the four direct KUnit
classes at SMP1 and SMP4 each pass the complete five-injection rollback case.
The adjacent ``dma-buf-*`` runs select 76 cases, pass 75, and skip one expected
SMP1 concurrency case.

All 16 formal startup checks reach only the expected missing-root panic and
produce no KUnit trace or unexpected diagnostic.

Strict 2048-byte frame checks and byte-identical restoration pass in KASAN,
KASAN Native, and KASAN-test, covering eight restored objects.

The object audit confirms 88 production-entry instances with 4513
instructions, 165 helper instances with 2274 instructions, 16 isolated control
instances with 201 instructions, and four KUnit test object instances totaling
15996 instructions. Native, KASAN Native, KCSAN, and PREEMPT_RT define no
selected C entries and 33 C helpers; Fallback, C-only, and KASAN define all 11
entries in C and no package helpers.

The helper and adapter audit confirms 33 declared, defined, and referenced
helpers, no unreferenced or out-of-prefix helper, no public C tail-call
adapter, no helper in Fallback or C-only objects, and complete 11-entry
definitions in both disabled C configurations. The C change adds 954 lines
and replaces two lines for the fallback noinline boundary, for a net increase
of 952 lines.

Every formal ``vmlinux.symvers`` preserves the five GPL-only ``DMA_BUF``
exports and contains none of the six internal entries, 33 helpers, or four
controls. Thirty-six external-module probes across Native, Fallback, and
Production allow GPL modules that import ``DMA_BUF`` to resolve the five
public entries and representative retained exports, reject missing-namespace
and proprietary use, and reject both GPL and proprietary modules for every
private entry, helper, and control.

Clippy in Native and Production passes with byte-identical object restoration.
Scoped Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format,
``git diff --check``, and seven negative package gates pass. Strict checkpatch
with ``AVOID_BUG`` and ``FILE_PATH_CHANGES`` ignored reports no errors or
warnings and retains ten informational ``OPEN_ENDED_LINE`` checks. Without
those two documented exceptions it reports only the preserved C ``BUG_ON``
invariant and the expected new-file warning; the added files are covered by
MAINTAINERS.
