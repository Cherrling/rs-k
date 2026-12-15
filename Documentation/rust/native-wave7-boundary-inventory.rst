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

Native program break entry
--------------------------

:doc:`native-wave7-brk-entry-state` defines the x86 syscall entries in Rust
and constructs one ``rust_brk_state`` at each entry. Rust delegates only fixed
address-space operations to C.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Syscall trace metadata and error-injection descriptors
     - C ``mm/mmap.c`` with direct references to Rust entries
     - Trace events and the error-injection whitelist use C section macros
       and kernel event layouts. The descriptors do not define an entry or
       select break policy.
     - Native build with ``FTRACE_SYSCALLS`` and
       ``FUNCTION_ERROR_INJECTION``, linked symbol and relocation audit,
       focused boots, and the direct-entry disassembly.
   * - Current-mm, state-list, and break projections
     - C ``mm/mmap.c`` with the layout in ``brk-rust.h``
     - The state contains current task, MM, iterator, and list types. C
       initializes and projects those retained types. Rust still writes the
       requested value and owns every policy branch.
     - invalid-request, growth, shrink, rollback, IA32-entry, and four-worker
       cases plus Native, Fallback, and C-only userspace suites.
   * - Mmap locking and address-space policy checks
     - C ``mm/mmap.c``
     - A killable mmap write lock and the data-limit, unmapped-range, and
       locked-memory predicates depend on retained MM locks and task limits.
       Rust chooses when each operation is required and owns both outcomes.
     - data-limit rejection, rollback after injected failures, KASAN Native,
       KCSAN, PREEMPT_RT with lockdep, and the userspace stack-gap and locked
       expansion cases.
   * - VMA lookup and fixed expansion and unmap operations
     - C ``mm/mmap.c`` and existing VMA operations in ``mm/vma.c``
     - Iterator construction, VMA lookup, gap projection,
       ``do_brk_flags()``, and aligned unmap depend on retained VMA and
       maple-tree representations. Rust selects the transition and orders
       failure restoration, lock release, and completion.
     - growth, shrink, injected unmap and expansion rollback, four-worker
       transitions, and adjacent ``vma_merge`` and ``vma_unmap`` suites.
   * - Break publication, userfaultfd completion, and population
     - C ``mm/mmap.c``
     - Exact break writes, list completion, and population use retained MM,
       userfaultfd, and page-table operations. Rust chooses the value, orders
       publication after success, and selects population from the retained
       default policy.
     - mapping publication and removal, injected rollback, userspace
       userfaultfd shrink, locked expansion, KASAN Native, KCSAN, and the four
       worker cases.

Risk: A register-decoding mistake can change the requested break or its
width. A metadata descriptor can lose tracing or error-injection behavior. A
policy helper can select the wrong transition or prevent rollback. A
publication-order mistake can expose a requested break after a failed mapping
operation.

Exit condition: Remove a row when Rust can own its named operation without
an opaque C projection or policy primitive. This package exits only when
Native and Production define both syscall entries in Rust, no C entry remains,
all 22 helpers and both metadata boundaries are reviewed and tested, the
fallback remains complete, and the symbol, ABI, focused, adjacent,
diagnostic, and production-boot checks pass.

Native VMA region creation
--------------------------

:doc:`native-wave7-vma-region-state` directly defines ``mmap_region()`` and
constructs one ``rust_mmap_region_state`` at the entry. Rust delegates only
fixed predicates, accounting, and existing operations to C.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Current-mm and request state
     - C ``mm/vma.c`` with the layout in ``mmap-region-rust.h``
     - The state contains retained MM, file, list, offset, and VMA flag types.
       Rust constructs the state directly from the original ABI.
     - MDWE rejection, direct anonymous creation, shared writable rollback,
       four-worker cases, and Native and Fallback userspace suites.
   * - Mmap lock and VMA flag validation
     - C ``mm/vma.c``
     - The write-lock assertion, MDWE predicate, and architecture VMA flag
       validator depend on retained MM state and architecture flag policy.
       Rust chooses the validation order and both error exits.
     - MDWE rejection, direct lifecycle, KASAN Native, KCSAN, and
       PREEMPT_RT with lockdep.
   * - Shared writable file accounting
     - C ``mm/vma.c`` and retained address-space atomics
     - Shared may-write classification and writable registration use retained
       file and mapping layouts. Rust decides when registration is required
       and orders release after every create result.
     - injected create failure after registration, restored writable count,
       successful retry, and userspace shared writable file mapping.
   * - Existing region creation operation
     - C ``mm/vma.c`` with nested Rust modules
     - The nested path contains retained VMA, maple-tree, file, iterator, and
       accounting layouts. Rust owns the high-level dispatch and the existing
       nested region state after the validated operation returns.
     - injected failure, direct creation and removal, four-worker cases,
       ``dup_mmap``, ``exit_mmap``, ``vma_unmap``, and ``vma_merge``.
   * - Final address-space validation
     - C ``mm/vma.c``
     - Address-space validation uses retained MM and VMA diagnostics. Rust
       orders it after writable cleanup on both success and failure.
     - rollback and retry cases plus KASAN Native, KCSAN, and PREEMPT_RT with
       lockdep.

Risk: A layout mismatch can corrupt every region input. A predicate helper can
change MDWE, architecture validation, or writable classification. A cleanup
order defect can leave address-space writable accounting elevated after a
failed region operation. A nested creation-helper change can move policy out
of Rust or publish a partial VMA.

Exit condition: Remove a row when Rust can own its named layout or operation
without an opaque projection. This package exits only when Native and
Production define ``mmap_region()`` directly in Rust, no C entry remains, all
ten helpers and nested creation operations are reviewed and tested, the
fallback remains complete, and the symbol, ABI, focused, adjacent,
diagnostic, documentation, and production-boot checks pass.
