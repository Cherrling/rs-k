.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 8 retained-boundary inventory
==============================================

Purpose
-------

This inventory records the C layouts, adapters, lock primitives, allocator and
VFS operations, callbacks, and publication boundaries retained by each Wave 8
package. Every retained row has an owner, reason, and validation surface. A
row does not grant permanent ownership of a shared layout.

Each section links its package document, records the combined risk, and states
an exit condition. A package cannot pass its gate with an empty row or a
missing risk or exit condition.

Native DMA-buf buffer lifecycle state
-------------------------------------

:doc:`native-wave8-dmabuf-buffer-lifecycle-state` defines eleven DMA-buf
lifecycle production entries directly in Rust. Rust owns creation validation,
module-reference acquisition, allocation and initialization order, publication,
fd and file-reference transfer, live-object iteration, list removal, rollback,
and final exporter, reservation, module, name, and buffer release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - DMA-buf, export-info, operations, reservation, and file layouts
     - C ``include/linux/dma-buf.h``, ``drivers/dma-buf/dma-buf.c``, and
       ``include/linux/dmabuf-buffer-lifecycle-rust.h``
     - These structures cross exporters, importers, VFS callbacks, external
       modules, and the embedded reservation allocation. Rust projects their
       exact ABI and offsets while C retains the shared layout.
     - internal and external reservation lifecycle cases, direct-entry stage
       counts, disassembly, strict 2048-byte frames, and external-module ABI
       probes.
   * - Anonymous DMA-buf file, inode, dentry, and fd-table operations
     - C ``drivers/dma-buf/dma-buf.c`` and VFS helpers
     - Anonymous pseudo-filesystem creation, file initialization, dentry
       callbacks, ``fget()``, ``fput()``, fd reservation, and fd installation
       are retained VFS and file-table contracts. Rust selects and orders each
       operation and owns rollback.
     - export, fd, delayed fd-install, failed-fd, invalid-file, final-release,
       four-worker, KASAN, KCSAN, PREEMPT_RT lockdep, and startup cases.
   * - Module references, zeroed allocation, final free, and file rollback
     - C ``try_module_get()``, ``module_put()``, ``kzalloc()``, ``kfree()``,
       and ``fput()``
     - Exporter module, allocator, sanitizer, and final file-release contracts
       must retain their exact ordering. Rust owns which operation to invoke,
       every pre-publication unwind, and the single post-release module drop.
     - injected module, file, buffer, fd-reservation, and fd-acquisition
       failures, recovery, KASAN native, strict frames, and disassembly.
   * - Global list mutex, list operations, and live-file reference acquisition
     - C ``dmabuf_list_mutex``, list primitives, and ``file_ref_get()``
     - Membership and live-reference acquisition require the retained global
       mutex and file-ref atomic contract. Rust owns publication under the
       lock, traversal, removal, error results, and reference handoff.
     - concurrent create and removal, multi-object iteration, failed
       acquisition skipping, lockdep, KCSAN, and four-worker cases.
   * - Exporter release, reservation teardown, active-state diagnostics,
       tracepoints, and callback ABI
     - C ``dma_buf_ops.release`` callback ABI, ``dma_resv_init()`` and
       ``dma_resv_fini()``, ``WARN_ON()``, ``BUG_ON()``, and DMA-buf
       tracepoints
     - These are exporter, reservation, diagnostic, and tracing contracts.
       Rust owns callback selection, final teardown order, active-state and
       attachment checks, and every trace call site.
     - final exporter release, internal and external reservation cases,
       suppressed validation warnings, trace-stage counts, PREEMPT_RT
       lockdep, and object audits.
   * - Export metadata, complete fallback, C-only bodies, and unselected state
     - C ``EXPORT_SYMBOL_NS_GPL(..., "DMA_BUF")`` metadata and complete
       DMA-buf attachment, mapping, CPU-access, poll, mmap, vmap, sysfs,
       debugfs, and ioctl implementations
     - The five public symbols retain GPL-only and ``DMA_BUF`` namespace ABI.
       Unselected sub-systems remain independent C state machines, while the
       selected lifecycle bodies remain complete in Fallback and C-only
       builds.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; 33-helper ownership audits; focused fallback,
       C-only, and KASAN-test suites; external-module license and namespace
       probes; and seven negative gates.

Risk: A layout or embedded-reservation mismatch can corrupt DMA-buf state or
misidentify the owned reservation. A reference-order defect can double-release
an exporter module, leak a file or buffer allocation, remove a live list entry,
or free a buffer while another owner still uses it. A concurrency defect can
trace under the wrong name lock, acquire a dead iteration reference, or order
file removal after final release. An export-boundary defect can relax a
GPL-only namespace class, expose a helper or control, retain a C tail-call
adapter, or make direct Rust and complete C fallback behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
primitive, or callback contract without changing the C ABI, ordering, or
lifetime ownership. The package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production Rust objects directly define all eleven
entries; their C objects retain exactly 33 justified helpers; Fallback,
non-direct KASAN, and C-only retain all eleven complete C bodies; and the eight
formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, module-ABI, lint,
documentation, and negative gates pass.
