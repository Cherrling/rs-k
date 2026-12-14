.. SPDX-License-Identifier: GPL-2.0

Wave 6 DMA mapping and synchronization state
============================================

Scope
-----

This package moves DMA mapping route selection, mapping ownership, error
normalization, synchronization admission, and synchronization-policy
publication to Rust.

Rust directly defines these mapping entries:

* ``dma_map_phys()``.
* ``dma_map_page_attrs()``.
* ``dma_unmap_phys()``.
* ``dma_unmap_page_attrs()``.
* ``__dma_map_sg_attrs()``.
* ``dma_map_sg_attrs()``.
* ``dma_map_sgtable()``.
* ``dma_unmap_sg_attrs()``.
* ``dma_map_resource()``.
* ``dma_unmap_resource()``.

Rust directly defines these synchronization entries:

* ``__dma_sync_single_for_cpu()``.
* ``__dma_sync_single_for_device()``.
* ``__dma_sync_sg_for_cpu()``.
* ``__dma_sync_sg_for_device()``.
* ``__dma_need_sync()``.
* ``dma_need_unmap()``.
* ``dma_setup_need_sync()``.

Rust directly defines these coherent-allocation query entries:

* ``dma_get_sgtable_attrs()``.
* ``dma_can_mmap()``.
* ``dma_mmap_attrs()``.

``__dma_map_sg_attrs()`` and ``dma_setup_need_sync()`` are internal. The other
18 entries retain their existing exports. Six of those entries are GPL-only.
The other 12 use the existing ordinary export class.

The complete C implementation remains available when
``CONFIG_RUST_DMA_MAPPING_SYNC_STATE`` is disabled. The option also requires
``CONFIG_HAS_DMA`` and ``CONFIG_DMA_NEED_SYNC``.

Ownership
---------

Rust owns DMA direction admission, streaming-mask admission, coherent-page
admission, MMIO attribute admission, and confidential-computing shared
attribute admission.

Rust owns direct, architecture-direct, IOMMU, and operations-table route
selection. A direct route has first priority. A shared confidential-computing
mapping rejects a non-direct route. The IOMMU route precedes the operations
table.

Rust owns physical, page-based, resource, and scatter-gather mapping entry
state. It also owns scatter-gather count normalization and publication of the
mapped count in ``sg_table.nents``.

Rust owns synchronization admission for single and scatter-gather mappings.
It selects the direct, IOMMU, or operations-table synchronization callback.
It also owns the initial and updated device skip-synchronization policy.

Rust owns the coherent-allocation queries for scatter-gather export, userspace
mmap support, and userspace mmap dispatch.

C retains the DMA, device, `dma_map_ops`, scatter-gather, page, and VMA
layouts. C also retains the architecture mapping and cache primitives, IOMMU
mapping primitives, callback ABI, KMSAN publication, tracepoints, diagnostics,
and the complete fallback.

Mapping route
-------------

A mapping starts with direction validation. A missing streaming mask returns
``DMA_MAPPING_ERROR``. A mapping that requires coherence rejects a
non-coherent device.

The direct route requires no active IOMMU and either no operations table or a
valid operations-table bypass. Architecture-direct mappings are accepted
unless the request uses MMIO or confidential-computing shared memory.

A non-direct confidential-computing mapping is rejected. A non-direct IOMMU
mapping uses the IOMMU implementation. A non-direct operations-table mapping
uses ``map_phys()`` when that callback exists.

KMSAN handles every mapped physical or scatter-gather range except an MMIO
physical range. Trace and DMA API debugging run after the mapping result and
entry count are final.

The unmap path uses the same route order. A confidential-computing shared
mapping returns before trace and debug publication. Trace and debug receive
the original unmap range after other unmap routes finish.

Scatter-gather ownership
------------------------

``__dma_map_sg_attrs()`` validates direction and coherence requirements. A
missing mask returns zero. The direct route precedes the IOMMU route, which
precedes a valid operations-table callback.

A positive entry count publishes KMSAN, trace, and debug state. A known
negative error remains unchanged. An unknown negative result reports the
existing diagnostic, emits the error trace, and becomes ``-EIO``.

``dma_map_sg_attrs()`` converts a negative result to zero. ``dma_map_sgtable()``
preserves the negative result and publishes ``nents`` only after success.

Synchronization policy
----------------------

The direct route owns address-level synchronization decisions through the
direct DMA implementation. An IOMMU or operations-table route needs explicit
synchronization unless its selected callback is absent.

A direct or IOMMU device starts with skip-synchronization equal to its DMA
coherence state. An operations-table device skips synchronization only when
none of the four synchronization callbacks exists. Otherwise Rust clears the
skip state.

``dma_need_unmap()`` keeps unmap operations for every non-direct route. A
direct route can skip unmap only when skip-synchronization is set and DMA API
debugging is disabled.

Retained helpers
----------------

The package adds 82 narrow C helpers.

Each helper performs one layout access, route primitive, mapping callback,
synchronization callback, query callback, warning, KMSAN operation, trace
operation, or debug operation.

A helper does not select direct, IOMMU, or operations-table priority. A helper
does not normalize a mapping result, publish a scatter-gather count, admit a
synchronization request, or publish skip-synchronization policy.

The 18 public entries retain their existing export classes. The internal
scatter-gather entry, synchronization-policy entry, helpers, test controls,
and KUnit suite remain unexported through ``rust_unexported_symbols`` in
``rust/Makefile``.

Focused KUnit
-------------

``CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST`` registers the
``dma-mapping-sync-state`` suite.

The suite has 14 cases:

1. Coherent admission with the require-coherent attribute.
2. Scatter-gather error normalization and count publication.
3. Coherent-allocation scatter-gather, mmap, and missing-callback queries.
4. Direct, architecture-direct, IOMMU, operations, and unsupported route order.
5. Mapping failure recovery.
6. Page MMIO and confidential-computing shared attribute admission.
7. Physical, page, resource, scatter-gather, and synchronization dispatch.
8. Skip-synchronization policy for direct, empty operations, and operations
   with synchronization callbacks.
9. Missing operations-table callbacks.
10. Real direct physical, page, resource, scatter-gather, coherent allocation,
    and scatter-gather export paths.
11. Failure injection at all 19 externally reached mapping stages.
12. Stage coverage for all 20 production entries.
13. Four workers with 64 mapping and synchronization cycles each.
14. Stage reset and bounds checks.

The test configuration can select a deterministic test operations table. This
table performs no hardware operation. It lets the suite verify route order,
callback invocation, result propagation, and concurrent entry state.

Validation
----------

The final matrix uses eight W=1 configurations: Native, Fallback, C-only,
KASAN fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.

Native, KASAN native, KCSAN, and PREEMPT_RT ran all 14 focused cases on SMP1
and SMP4.
These eight runs passed 112 cases.

KCSAN also passed two additional SMP1 and SMP4 rounds.
These rounds passed another 56 focused cases with no data-race, lock-order, or
invalid-context report.

The package uses these adjacent suites:

* ``dmapool``.
* ``device-lifecycle``.
* ``devres_resource_state``.

The seven test configurations ran the adjacent suites on SMP1 and SMP4.
The 42 selected cells passed 220 cases.
The focused and adjacent matrix selected 388 cases and passed all 388.

No run reported a package-related failure, data race, lock-order problem, RCU
stall, invalid context, memory diagnostic, Oops, or unexpected panic.

The native Rust object defines all 20 production entries.
The native C file object defines none of them.
Fallback and C-only file objects retain all 18 external C definitions and the
source definitions for both internal entries. The static C
``dma_setup_need_sync()`` can be inlined into device setup, so it does not
always have a separate object symbol.

Each native, fallback, C-only, and diagnostic image contains one strong
definition of every selected entry.
The 18 public entries have one unchanged export record.
The two internal entries have no export record.

All eight W=1 builds passed without a package warning or section mismatch.

Production started at SMP1 and SMP4 and reached the expected missing-root
panic.

The public GPL module builds against all 18 public exports.
Modpost rejects imports of ``__dma_map_sg_attrs()`` and
``dma_setup_need_sync()``.

Risks
-----

The route risk is an incorrect direct, IOMMU, or operations-table selection.
The admission risk is a missing streaming mask, invalid direction, unsupported
MMIO combination, or false coherence guarantee.

The ownership risk is a failed scatter-gather map that publishes a wrong count.
The callback-risk is a missing operations-table function or a callback result
that is not normalized with the original error class.

The synchronization risk is a skipped callback on an IOMMU or operations-table
device or an incorrect skip-synchronization state after mask configuration.

The exit condition is one native definition for every selected production
entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and production boot matrix.
