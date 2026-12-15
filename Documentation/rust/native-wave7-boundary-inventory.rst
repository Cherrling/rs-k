.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 7 retained-boundary inventory
==============================================

Purpose
-------

This inventory records the C layouts, adapters, lock primitives, architecture
operations, callbacks, and publication boundaries retained by a Wave 7
package. A row records risk and an exit condition. It does not grant
permanent ownership of a shared layout.

Each section links its production package document. A package cannot pass its
gate with a missing owner, reason, test, risk, or exit condition.

Native user mapping entry
-------------------------

:doc:`native-wave7-mmap-entry-state` constructs one
``rust_mmap_entry_state`` at the public Rust entry and delegates only narrow
operations to C.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request state and current-mm projection
     - C ``mm/mmap.c`` with shared declaration in ``mmap-entry-rust.h``
     - The state contains kernel MM, file, list, user pointer, and VMA flag
       types. Rust must construct the same layout for direct C calls.
     - ``mmap-entry-state`` lifecycle and rollback cases plus Native and
       Fallback userspace mapping suites.
   * - VMA flag conversion and predicates
     - C ``mm/mmap.c`` using ``vma_flags_t``
     - VMA flags encode architecture-wide bits and are converted through
       shared inline operations. The helper boundary keeps the encoded value
       behind reviewed operations.
     - invalid-request, mapping-lifecycle, file-policy userspace, and platform
       sanitizer boots.
   * - File, personality, and system-policy facts
     - C ``mm/mmap.c``
     - File mode, mount noexec, inode flags, swapfile, append, huge-page,
       mmap-sync, current personality, and overcommit facts require kernel
       layouts and security predicates.
     - Native and Fallback userspace mapping suites plus KASAN Native, KCSAN,
       and PREEMPT_RT with lockdep focused boots.
   * - Address selection, memory limits, and seal operations
     - C ``mm/mmap.c``
     - Architecture address selection, VMA intersection, mlock admission,
       map-count limits, memfd seals, and memory accounting depend on
       retained MM locks and architecture primitives.
     - invalid-request, fixed-replacement, region-failure, four-worker, and
       ``vma_unmap`` adjacent cases.
   * - VMA region insertion
     - C ``mm/mmap.c``
     - The package closes the public ``do_mmap()`` state machine and keeps the
       existing region operation. The later ``vma-region-state`` package
       replaces this internal adapter.
     - injected-region failure with no VMA or population publication, retry,
       ``dup_mmap`` and ``exit_mmap`` adjacent cases, and disassembly of the
       direct Rust entry.

Risk: A layout mismatch can corrupt every subsequent decision. A change in a
VMA flag operation or helper policy can make Rust accept or reject the wrong
mapping. The highest-impact publication risk is a region installed before a
failed decision or a population output written without a mapping.

Exit condition: Remove a row when Rust can own its named layout and
operations without an opaque C projection or policy primitive. The package
itself exits only when Native and Production contain no C ``do_mmap()``, the
fallback remains complete, all 45 helpers are documented and tested, and the
symbol, ABI, focused, adjacent, diagnostic, and production-boot checks pass.
