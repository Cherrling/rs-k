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

Native VMA modification entries
-------------------------------

:doc:`native-wave7-vma-modify-state` directly defines ``copy_vma()``,
``vma_expand()``, ``split_vma()``, ``__split_vma()``, ``vma_shrink()``,
``vma_modify()``, and ``commit_merge()``. Rust delegates each operation to
its existing component state machine.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Copy request and iterator layout
     - C ``mm/vma.c`` with the layout in ``vma-copy-rust.h``
     - The state contains retained VMA iterator and merge-layout objects. Rust
       directly calls one initializer, then owns the copy decision and result.
     - ``copy_vma`` entry and link failures, cleanup, successful retry,
       four-worker cases, and copied-VMA userspace suites.
   * - Direct entry and error projection
     - Rust ``vma_modify_state.rs``
     - Rust selects each direct symbol, preserves the original arguments, and
       converts a systematic split, shrink, expand, commit, or modification
       failure into the original return form.
     - every focused KUnit case, Native, KASAN Native, KCSAN, PREEMPT_RT with
       lockdep, and Production object ownership.
   * - Split and resize state machines
     - Existing Rust ``vma_split``, ``vma_shrink``, and ``vma_expand`` modules
     - The component modules already own validation, allocation and
       preparation order, rollback, range updates, iterator positioning, and
       structural completion. The new entry layer forwards to those states.
     - split and shrink failure retries, existing-range merge, new-range
       expansion, KASAN Native, KCSAN, PREEMPT_RT, and ``vma_merge``.
   * - Modify, copy, and merge state machines
     - Existing Rust ``vma_modify``, ``vma_copy``, and ``vma_merge_commit``
       modules
     - These modules own merge-versus-split selection, self-merge and copied
       range policy, reverse cleanup, preallocation, and structural commit.
       No C entry chooses those transitions in the direct configuration.
     - injected modify and copy failures, copied-VMA rollback, four-worker
       transitions, and userspace ``vma_merge`` and ``copy_vma`` suites.
   * - Lower VMA and tree primitives
     - C ``mm/vma.c`` helper families
     - Flags, policies, anonymous-VMA state, file references, callbacks,
       locking, maple-tree updates, reverse-map updates, huge pages, and debug
       validation depend on retained VMA, MM, file, and tree layouts.
     - all eight W=1 builds, focused SMP1 and SMP4, all eight object sets,
       disassembly, and the external-module ABI probe.

Risk: A changed internal linkage can break a same-object caller. A copy-layout
mismatch can point the iterator or merge state at the wrong address. A direct
entry can bypass its component state machine or leave a C adapter in a native
object. A cleanup-order change can leave a partial VMA after copy link failure.

Exit condition: This package exits only when Native and Production define all
seven entries directly in Rust, no C entry or old adapter remains there, the
single new state helper and existing component boundaries are reviewed and
tested, both component fallback and C-only implementations remain complete,
and the ABI, symbol, disassembly, focused, adjacent, diagnostic,
documentation, and production-boot checks pass.

Native mremap entries
---------------------

:doc:`native-wave7-mremap-entry-state` directly defines
``copy_vma_and_data()``, ``move_vma()``, ``move_page_tables()``,
``move_pgt_entry()``, ``mremap_to()``, ``mremap_at()``, ``remap_move()``,
and ``do_mremap()``. Rust delegates each operation to its existing component
state machine.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Copy and page-table range layouts
     - C ``mm/mremap.c`` with layouts in the component headers
     - The copy state contains retained VMA and page-table control objects. The
       range state contains MMU notifier and page-table pointers. C initializes
       these layouts through two helpers. Rust owns operation dispatch and
       result propagation.
     - independent entry failures, copy rollback, PMD move, page-table
       rollback, four-worker moves, and the complete userspace suite.
   * - Direct entry ABI and dispatch
     - Rust ``mremap_entry_state.rs``
     - Rust preserves all eight original symbols and argument forms, constructs
       the retained state, and calls the existing component state machine.
       Invalid test injection returns the original error form before dispatch.
     - all six focused cases, object ownership, three disassembly images, and
       the external-module ABI probe.
   * - Copy, move, destination, and resize states
     - Existing Rust ``mremap_copy``, ``mremap_move``, ``mremap_to``, and
       ``mremap_resize`` modules
     - These modules own copy rollback, accounting, source release, fixed
       destination handling, in-place expansion, and moving expansion order.
       The direct entry layer only constructs state and enters the selected
       machine.
     - PMD data preservation, failed move retry, destination failures,
       resize cases, KASAN Native, KCSAN, PREEMPT_RT, and userspace moves.
   * - Page-table move and entry states
     - Existing Rust ``move_page_tables`` and ``move_pgt_entry`` modules
     - These modules own rmap locking, PMD and PUD dispatch, range progression,
       huge-page handling, allocation failure, and reverse movement. C retains
       architecture page-table and TLB primitives.
     - aligned PMD movement, injected entry failure, partial move rollback,
       restored data, successful retry, and four-worker cases.
   * - Batch and syscall entry states
     - Existing Rust ``mremap_batch`` and ``mremap_entry`` modules
     - These modules own multi-VMA gaps and progression, parameter validation,
       mmap-lock ownership, source preparation, operation selection, unlock,
       populated expansion, and userfaultfd notification.
     - invalid requests, fixed-target moves, multi-VMA userspace cases,
       independent failure injection, SMP4 workers, and adjacent KUnit suites.
   * - Retained MM, page-table, and architecture primitives
     - C helper families in ``mm/mremap.c``
     - Page-table lookup and changes, TLB and cache operations, MMU notifier
       state, reverse-map locks, userfaultfd, callbacks, accounting, and
       architecture capability checks depend on retained layouts and hardware.
       Rust owns the branches and their order.
     - all eight W=1 builds, focused and adjacent suites, seven userspace
       configurations, KASAN Native, KCSAN, PREEMPT_RT with lockdep, symbols,
       disassembly, and the module ABI probe.

Risk: A changed internal linkage, enum width, or return type can break a C
caller. A layout mismatch can point a state machine at the wrong object. A
direct entry can bypass its component state machine or leave an adapter in a
direct configuration. A rollback-order defect can lose page data or leave a
destination mapping after failure.

Exit condition: This package exits only when Native and Production define all
eight entries directly in Rust, no C entry or old adapter remains there, both
new helpers and all component boundaries are reviewed and tested, Fallback
and C-only remain complete, and the ABI, symbol, disassembly, focused,
adjacent, userspace, diagnostic, documentation, and production-boot checks
pass.

Native mprotect entries
-----------------------

:doc:`native-wave7-mprotect-entry-state` directly defines
``mprotect_fixup()`` and ``do_mprotect_pkey()``. Rust constructs both entry
states and delegates to the existing protection-change state machine.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request and fixup layouts
     - C ``mm/mprotect.c`` with the shared layout in
       ``include/linux/mprotect-rust.h``
     - The fixup state contains pointers to an iterator, TLB gather, VMA, and
       previous-VMA output. The syscall state contains the current mm and
       request arguments. Two helpers initialize these layouts. Rust owns
       entry dispatch and result propagation.
     - direct fixup, independent entry failures, four-worker transitions,
       object ownership, and the userspace suite.
   * - Direct entry ABI and dispatch
     - Rust ``mprotect_entry_state.rs``
     - Rust preserves both original symbols and argument forms, initializes
       the retained layout, and enters the existing protection state machine.
       Test failure injection returns the original error form before dispatch.
     - all six focused cases, object ownership, three disassembly images,
       and the external-module ABI probe.
   * - Request validation and VMA loop
     - Existing Rust ``mprotect`` module
     - Rust owns argument validation, mmap locking, pkey checks, growth
       selection, contiguous-range validation, architecture checks, security
       callbacks, and loop completion. The direct entry layer does not
       duplicate those branches.
     - invalid requests, in-place and middle-range transitions, pkey and
       sealed-VMA coverage in the userspace suite, KASAN Native and KCSAN.
   * - Permission, accounting, and modification state
     - Existing Rust ``mprotect`` module plus direct Rust VMA modification
       entries
     - Rust owns the sealed-VMA shortcut, PFN and commit checks, permission
       conversion, VMA modification, accounting update, page-protection
       update, population decision, statistics, and perf ordering.
     - resident-data preservation, split and merge, failure rollback,
       PREEMPT_RT with lockdep, and the complete userspace suite.
   * - Output and concurrency invariants
     - Rust ``mprotect_entry_state.rs`` and ``mprotect.rs``
     - Rust publishes ``pprev`` only after a successful fixup, preserves the
       existing output on failure, and releases the mmap lock after every
       post-lock path. Four workers can split and restore independent pages
       in one mm.
     - direct ``pprev`` validation, injected failures, 64 SMP4 worker
       transitions, map-count checks, and diagnostic configurations.
   * - Retained MM, page-table, callback, and architecture primitives
     - C helper family in ``mm/mprotect.c``
     - Locking, field projections, flag conversion, page-table walks and
       changes, TLB operations, security and filesystem callbacks, accounting,
       population, perf, and architecture predicates depend on retained
       layouts and hardware. Rust owns the branches and their order.
     - all eight W=1 builds, seven userspace configurations, focused and
       adjacent suites, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
       symbols, disassembly, and the module ABI probe.

Risk: A changed internal linkage or argument width can break a syscall or
``setup_arg_pages()`` caller. An incomplete ``mmu_gather`` binding can give
Rust zero-sized TLB storage and corrupt adjacent entry state. A direct entry
can bypass the existing permission state machine or publish ``pprev`` after
failure. A cleanup-order defect can leave stale permissions, accounting, or
page-table state.

Exit condition: This package exits only when Native and Production define both
entries directly in Rust, no C entry or old adapter remains there, both new
helpers and the existing boundary are reviewed and tested, Fallback, KASAN,
and C-only retain complete wrappers or implementations, and the ABI, symbol,
disassembly, focused, adjacent, userspace, diagnostic, documentation, and
production-boot checks pass.

Native address-space teardown
-----------------------------

:doc:`native-wave7-mm-teardown-state` directly defines ``__mmput()`` and
delegates the ordered operations to the existing Rust teardown state machine.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Final-reference diagnostic and subsystem teardown
     - C ``kernel/fork.c`` with declarations in ``include/linux/mm-rust.h``
     - The subsystem operations require retained MM layouts and ownership.
       The 15 existing helpers perform one diagnostic, operation, projection,
       or final reference primitive. They do not choose order.
     - direct entry, failure retry, asynchronous callback, four-worker
       teardown, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and the
       userspace ``exit_mmap`` suite.
   * - Conditional ``mmlist`` cleanup
     - C ``kernel/fork.c``
     - Emptiness and removal use the retained list layout and
       ``mmlist_lock``. Rust selects whether removal runs and orders it after
       mapping and executable-file cleanup.
     - direct call with a non-empty list, list removal, four-worker
       finalization, and all seven userspace runs.
   * - Conditional binary-format release
     - C ``kernel/fork.c``
     - The operation reads the binary-format pointer and releases a module
       reference through retained module ownership. Rust selects the
       conditional action.
     - four-worker finalization, KASAN Native, KCSAN, PREEMPT_RT with
       lockdep, and the userspace ``exit_mmap`` suite.
   * - Final reference and asynchronous callback
     - C ``kernel/fork.c`` and the existing workqueue callback
     - ``mmdrop()`` and the callback use retained MM lifetime, workqueue, and
       memory-ordering contracts. Rust orders the final reference after all
       cleanup and keeps both release paths on one entry.
     - synchronous and asynchronous focused cases, 64 SMP4 worker
       finalizations, object ownership, disassembly, and the external-module
       ABI probe.
   * - Direct entry and configuration ownership
     - Rust ``mm_teardown_entry_state.rs`` with C Kconfig and declarations
     - Rust directly defines the selected symbol and owns dispatch, failure
       injection, and teardown ordering. C retains the lower-level adapter,
       wrapper, and complete C path behind their configuration boundaries.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
       Production, full symbol audit, and three disassembly configurations.

Risk: A helper or layout change can alter a teardown operation. A wrong
final-reference precondition can start cleanup while users still hold
references. A wrong conditional action can remove the wrong list entry,
release an absent module reference, or drop the final reference too early. A
workqueue callback defect can leave the callback and release paths at
different entries or lifetime states.

Exit condition: Remove a row when Rust can own the named layout or operation
without an opaque projection or policy primitive. This package exits only
when Native and Production directly define ``__mmput()``, Fallback and
non-direct KASAN retain the C wrapper and Rust adapter, C-only retains the
complete C body, all 15 existing helpers are reviewed, ``__mmput`` remains
unexported, and the focused, adjacent, userspace, diagnostic, documentation,
symbol, disassembly, module-ABI, and Production-boot gates pass.

Native Maple Tree entry state
-----------------------------

:doc:`native-wave7-maple-tree-entry-state` directly defines fourteen advanced
traversal, preallocation, store, erase, and cleanup entries and delegates
their state to the existing Rust Maple Tree modules.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Traversal node layout, encoded parents, and protected slots
     - C ``lib/maple_tree.c`` and existing Maple Tree source helpers
     - Parent encoding, pivot and slot layout, RCU slot reads, lock checking,
       and dead-node barriers use retained layouts and memory ordering. Rust
       owns state normalization, node and slot selection, range metadata, and
       restart policy.
     - focused traversal and failure injection, 64-worker operations, existing
       traversal suites, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and the
       runtime self-test.
   * - Write preparation and strategy execution
     - C ``lib/maple_tree.c`` and existing native Rust strategy modules
     - Locked write descent, node layout, protected slots, pivot ends, RCU
       publication, and trace delivery retain layout or architecture
       contracts. Rust owns validation, preparation, strategy choice, store
       dispatch, error conversion, and source-entry cleanup.
     - direct store, blocking store, preallocated store, erase, injected
       failure, all write-strategy suites, the runtime self-test, and three
       diagnostic configurations.
   * - Allocation retry, lock restoration, and rollback
     - C allocation, spin-lock, GFP, and scheduler helpers
     - Node allocation and lock ownership are retained primitives. Rust owns
       retry, internal-lock release, blocking-mode selection, no-fail retry,
       range restoration, and cleanup.
     - preallocation, store and erase retry, injected failure, KASAN Native,
       KCSAN, PREEMPT_RT with lockdep, and concurrent writer and reader
       coverage.
   * - Node cleanup and preallocation flag
     - C node-pool cleanup and the new destroy helper
     - Staged sheaves and the single-node allocation require retained pool
       ownership. Rust clears the preallocation flag, orders cleanup, and
       keeps direct entries from recursively calling ``mas_destroy()``.
     - preallocated store, explicit destroy, injected destroy failure and
       retry, node-presence checks, and four-worker cleanup.
   * - High-level lock, RCU, and transaction composition
     - C ``mt_*`` and ``mtree_*`` callers
     - These interfaces establish RCU or external write locking and own the
       public transaction policy. They compose the selected state entry and
       do not duplicate its traversal, store, erase, or cleanup policy.
     - runtime self-test, seven non-production configurations, existing load
       and mutation suites, and Production startup.
   * - Direct symbol, export, and configuration ownership
     - Rust entry module with C Kconfig, declarations, and export metadata
     - Rust directly defines all fourteen selected entries. C retains complete
       fallback and C-only implementations, ten narrow helpers, and the
       original GPL export metadata.
     - eight builds, full symbol audit, three disassemblies, export classes,
       and the external-module ABI probe.

Risk: A stack-state layout, range restoration, lock transition, or cleanup
order defect can corrupt a tree, publish a partial write, deadlock under
PREEMPT_RT, or retain staged nodes. A traversal defect can bypass pause,
overflow, underflow, or dead-node restart. A store defect can lose an
allocation failure or clean up before the write completes.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen selected entries,
the ten helpers are the complete new C boundary, Fallback and non-direct KASAN
retain C wrappers and Rust adapters, C-only retains complete C
implementations, and the symbol, disassembly, ABI, focused, runtime, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native XArray entry state
-------------------------

:doc:`native-wave7-xarray-entry-state` directly defines twenty-four public
load, allocation, creation, store, mark, split, iteration, search,
range-store, order, and teardown entries. It delegates state transitions to
the existing native Rust XArray modules.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Node, cursor, slot, sibling, and tagged-entry layouts
     - C ``lib/xarray.c`` and existing XArray source helpers
     - Node shifts, sibling masks, slot arrays, parent links, protected slot
       reads, and tagged entries use retained layout and memory ordering.
       Rust owns node and slot selection, cursor normalization, range
       progression, search results, and retry decisions.
     - focused load, store, range, split, order, adjacent, and search cases;
       injected failure at all twenty-four entries; four-worker SMP4 access;
       existing XArray suites; and runtime regression.
   * - Mark bitmaps, root flags, and free tracking
     - C ``lib/xarray.c`` and existing mark helpers
     - Mark bitmaps and root flags share the C node and array layouts. Rust
       owns slot lookup, ancestor propagation, stop conditions, clearing, and
       initialization, including split propagation.
     - direct mark entries, multi-index split marks, pause, KASAN Native,
       KCSAN, and PREEMPT_RT with lockdep.
   * - Node allocation, pending chains, publication, and reclamation
     - C ``lib/xarray.c`` allocator, RCU, and node-reclamation helpers
     - Slab allocation, pending parent chains, RCU publication, and subtree
       release use retained allocation and lifetime contracts. Rust owns
       allocation retry, split-node construction, publication order, and
       reclamation control.
     - preallocation, cleanup, split preparation and commit, failure injection,
       teardown and reuse, four workers, and the runtime self-test.
   * - XArray locking and interrupt restoration
     - C spin-lock helpers and two new entry-state helpers in
       ``include/linux/xarray-entry-state-rust.h``
     - Lock acquisition and interrupt restoration are retained primitives.
       Rust owns the range-store retry boundary and the complete protected
       teardown span.
     - direct range store, teardown failure and retry, lockdep, KCSAN,
       PREEMPT_RT, concurrent access, and disassembly.
   * - High-level lock, RCU, and transaction composition
     - C ``xa_store()``, ``xa_erase()``, iteration, search, compare-exchange,
       insert, and allocation callers
     - These interfaces establish protection and own the public transaction
       around a selected state entry. They compose the direct entry and do
       not duplicate its load, store, mark, split, search, retry, or teardown
       policy.
     - all existing XArray KUnit suites, runtime regression, diagnostic
       configurations, and Production startup.
   * - Direct symbol, export, and configuration ownership
     - Rust entry module with C Kconfig, declarations, and export metadata
     - Rust directly defines all twenty-four selected entries. C retains
       complete fallback and C-only implementations, two narrow helpers, and
       all original export metadata.
     - eight builds, full symbol audit, three disassemblies, export classes,
       and the external-module ABI probe.

Risk: A cursor, range, sibling, mark, or error-state defect can skip or
duplicate indices, lose a mark, or publish an inconsistent retry state. An
allocation or publication defect can expose a partial split, retain nodes, or
free a live subtree. A teardown defect can release the lock before interrupt
restoration or publish a partially destroyed root.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all twenty-four selected
entries, the two helpers are the complete new C boundary, Fallback and
non-direct KASAN retain C wrappers and lower-level Rust adapters, C-only
retains complete C implementations, and the symbol, disassembly, ABI, focused,
runtime, adjacent, diagnostic, documentation, and Production-boot gates pass.

Native page-table walk state
----------------------------

:doc:`native-wave7-page-table-walk-state` directly defines nine public
page-table range-walk entries. Rust owns range progression, hierarchy
selection, callback dispatch, actions, errors, and lock-state selection.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Page-table entry layout, hierarchy, ranges, and predicates
     - C ``mm/pagewalk.c`` and architecture page-table interfaces
     - Folded levels, address boundaries, index selection, entry predicates,
       and bad-entry clearing use retained architecture definitions. Rust owns
       level selection and range progression.
     - folded-depth holes, missing-table allocation, cross-level progression,
       PTE callbacks, KASAN Native, KCSAN, and disassembly.
   * - VMA, MM, mapping, and hugetlb geometry
     - C ``mm/pagewalk.c`` and retained MM structures
     - VMA bounds, MM identity, page offsets, kernel-address classification,
       mapping iteration, and hugetlb geometry use retained layouts. Rust
       owns gaps, clipping, stop conditions, and range selection.
     - MM, explicit-VMA, kernel, debug, mapping, and real hugetlb cases;
       failure injection; and four-worker SMP4 access.
   * - Page-table allocation and huge-page splitting
     - C ``mm/pagewalk.c`` and architecture allocation interfaces
     - Table allocation and huge-page splitting require retained page
       ownership, allocator state, VMA state, and architecture rules. Rust
       owns when those operations are required and how traversal recovers.
     - missing P4D/PUD/PMD/PTE tables, failed allocation retry, successful
       installation, splitting checks, KASAN Native, and PREEMPT_RT.
   * - PTE lookup, mapping, locking, installation, and cache update
     - C ``mm/pagewalk.c`` and architecture PTE interfaces
     - Protected lookup, map and lock spans, unmap and unlock, installation,
       diagnostics, and cache updates use retained primitives. Rust owns
       callback choice, iteration, lock selection, and error propagation.
     - empty and populated PTE ranges, replacement, post-callback behavior,
       invalid installation, lockdep, KCSAN, and concurrent readers.
   * - MM, VMA, and mapping lock assertions
     - C ``mm/pagewalk.c`` and kernel lock interfaces
     - Lock acquisition, assertions, and per-VMA locking remain synchronization
       boundaries. Rust selects the protocol from ``mm_walk_ops.walk_lock``
       and owns entry order.
     - read, write, debug, explicit-VMA, and mapping walks; invalid lock
       combinations; KCSAN; and PREEMPT_RT with lockdep.
   * - Hugetlb state and protected lookup
     - C ``mm/pagewalk.c`` and retained hugetlb interfaces
     - Hugetlb VMA locking, page geometry, state lookup, and entry lookup use
       retained ownership. Rust owns aligned ranges, callback selection, and
       unlock ordering.
     - preallocated 2 MiB hugetlb mappings, empty and populated slots, aligned
       ranges, install rejection, failure paths, and lockdep.
   * - Separate single-address folio lookup
     - C ``folio_walk_start()``
     - The operation owns a folio reference and a separate protected lookup
       lifetime. It does not share the nine range-walk state machines.
     - existing folio-walk tests and Production startup.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all nine selected entries. C retains complete
       fallback and C-only implementations and the 54 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A wrong depth, level, boundary, or action can skip or duplicate a
range, cross a VMA or mapping clip, or return with an unreleased PTE mapping or
lock. A failed installation can leave a value or cache state visible. A
hugetlb path can use an unaligned entry or release a lock it did not acquire.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all nine entries, the 54
helpers are the complete new C boundary, all nine entries remain unexported,
Fallback and C-only retain complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native page-table map state
----------------------------

:doc:`native-wave7-page-table-map-state` directly defines fourteen public
page-table mapping entries. Rust owns range and map transitions, page and
PFN insertion policy, batching, partial-failure accounting, remap preparation
and traversal, tracking lifetime, rollback, and cache/TLB/MMU update order.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - VMA, fault, descriptor, flag, offset, and range layout
     - C ``mm/memory.c`` and retained MM structures
     - VMA bounds, MM ownership, protection, flags, page offsets, fault
       context, and action-union extraction use retained layouts. Rust owns
       validation order and state transitions.
     - descriptor operations, page-array mappings, COW offsets, invalid ranges,
       and ABI probes.
   * - Page and folio validation, references, reverse maps, and counters
     - C ``mm/memory.c`` and retained page, folio, and MM interfaces
     - Page type, anonymous state, data-cache flush, references, reverse maps,
       and counters use retained ownership. Rust owns when each operation
       occurs and how it reports failure.
     - single, batched, writeback, and zero-page insertion; failure injection;
       KASAN Native; KCSAN; and concurrent workers.
   * - Page-table topology, allocation, PTE lookup, mapping, and locking
     - C ``mm/memory.c`` and architecture page-table interfaces
     - Table lookup and allocation, address boundaries, lock acquisition,
       map and unmap, and huge-PMD assertions use retained architecture rules.
       Rust owns hierarchy and retry progression.
     - missing-table allocation, range loops, existing and empty PTEs, failure
       paths, lockdep, KCSAN, and disassembly.
   * - PTE construction, access, write, and cache updates
     - C ``mm/memory.c`` and architecture PTE interfaces
     - Page and PFN entries, special, young, dirty, write, access updates,
       cache-mode bits, and MMU-cache operations use retained architecture
       rules. Rust owns the selected sequence and conditions.
     - page, PFN, mixed, mkwrite, and zero mappings; repeated insertion;
       concurrent workers; and disassembly.
   * - PFN validity, permissions, cache modes, and tracking
     - C ``mm/memory.c``, architecture cache interfaces, and PAT operations
     - PFN and zero identity, permission checks, cache-mode setup, tracking
       reservation and release, and context-reference release use retained
       hardware and allocator state. Rust owns policy order, context lifetime,
       and failure cleanup.
     - PFN and mixed insertion, full and partial remaps, tracking allocation,
       failed mapping and retry, and rollback release.
   * - Remap traversal, lazy MMU mode, range rollback, and cache/TLB primitives
     - C ``mm/memory.c``, architecture interfaces, and retained MM teardown
       code
     - Lazy-MMU mode, cache-range flush, range reclamation, and architecture
       update primitives use retained synchronization and TLB ownership. Rust
       owns traversal, failure detection, and rollback order.
     - multi-page and cross-table remaps, partial failure injection, partial
       VMA mapping, full-range rollback, lazy mode, and KASAN Native.
   * - Shared page-table lookup and tracking release
     - C ``get_locked_pte()`` and ``pfnmap_track_ctx_release()``
     - External MM and text-patching callers require the existing lookup
       symbol. VMA release code requires the tracking callback ABI. Neither
       operation belongs to the fourteen selected transitions.
     - Production and Fallback startup, object audits, and external-module ABI
       probes.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all fourteen selected entries. C retains complete
       fallback and C-only implementations and the 94 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A range, batch, page-table, PFN, tracking, or rollback defect can map
the wrong extent, lose a page or count, use an unprotected PTE, leak tracking
state, or leave stale entries after failure.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen entries, the 94
helpers are the complete new C boundary, the original export classes remain
unchanged, Fallback and C-only retain complete implementations, and the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native kswapd state
-------------------

:doc:`native-wave7-kswapd-state` directly defines ``wakeup_kswapd()``,
``kswapd_run()``, ``kswapd_stop()``, ``kswapd_clear_hopeless()``,
``kswapd_try_clear_hopeless()``, and ``kswapd_test_hopeless()``.

The module owns the private background worker and node balance
implementation. Rust owns allocation-order fallback, priority selection,
watermark boost lifetime, background aging and scan order, wait and sleep
sequencing, freezer and stop outcomes, hopeless recovery, and thread
publication and rollback.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Node state, locks, failures, and congestion
     - C node layout, atomic, flag, bit, and lifecycle-lock interfaces
     - Request fields, failure count, writeback throttle, active-zone and
       congestion bits, and node locks use retained state. Rust owns compare,
       saturation, clear, reset, publication, and rollback transitions.
     - wakeup, hopeless state, rollback, KCSAN, and workers.
   * - Zone traversal and watermarks
     - C zone, page-state, watermark, and boost interfaces
     - Managed-zone order, state and snapshots, drift, marks, strict watermark
       checks, and locked boost reduction use retained zone state. Rust owns
       mode and item selection, snapshot admission, and boost lifetime.
     - balance policy, wakeup, KASAN Native, KCSAN, and disassembly.
   * - Memcg and LRU aging
     - C memcg, LRU, generation, and active-list interfaces
     - Full iteration, LRU lookup, anonymous aging, inactive ratio, active
       movement, and generation aging use retained ownership. Rust owns
       do-while order, mode switching, early stop, and traversal.
     - balance policy, aging, KASAN Native, and PREEMPT_RT.
   * - Scan and reclaim boundary
     - Completed direct-reclaim helper boundary and Rust direct entries
     - Scan layout, reclaim flags, ordered zones, watermark and compaction
       queries, soft-limit scan, refault snapshots, direct admission, and
       node shrink use the retained Stage C1 boundary. Rust owns background
       limits, call order, updates, and results.
     - full balance, wakeup, KUnit, KCSAN, and workers.
   * - Wait queue, scheduler, and freezer
     - C wait, scheduler, timer, and freezer interfaces
     - Wait-entry lifetime, queue insertion and removal, scheduling, freezing,
       and freezable stop use retained scheduler ownership. Rust owns short
       and full sleep selection, premature-wakeup recovery, thresholds, and
       events.
     - sleep policy, rollback, KASAN Native, KCSAN, and lockdep.
   * - Task accounting and compaction handoff
     - C task, PSI, filesystem-reclaim, vmstat, trace, isolation, and
       kcompactd interfaces
     - Task flags, PSI and lock nesting, counts, trace points, isolation
       reset, and compaction wakeup use retained instrument and compaction
       state. Rust owns scope order, release, and handoff decisions.
     - all entries, rollback, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Thread callback and direct symbol ownership
     - C kthread, error, and boot interfaces with Rust entries and worker
     - Delayed creation with the Rust callback, start, stop, error handling,
       boot invariant, and callback ABI remain retained. Rust directly
       defines the six selected entries and owns their lifecycle. C retains
       complete fallback and C-only implementations and 79 helpers.
     - eight builds, object and helper audits, disassemblies, exports, and
       module probes.

Risk: A request or lock defect can lose a wakeup, publish a task without a
worker, keep a node lock after failure, or clear active state out of order. A
balance defect can keep an obsolete boost, change priority without progress,
write during boost-only reclaim, or stop before compaction can proceed. A
sleep defect can miss a premature wakeup, retain thresholds, sleep after a
stop request, or leave a wait entry queued.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all six production entries,
the 79 helpers are the complete new C boundary, the unexported ABI remains
unchanged, Fallback and C-only retain complete implementations, and the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native compaction state
-----------------------

:doc:`native-wave7-compaction-state` directly defines
``try_to_compact_pages()``, ``reset_isolation_suitable()``,
``compaction_suitable()``, ``compaction_defer_reset()``,
``compaction_zonelist_suitable()``, ``wakeup_kcompactd()``,
``kcompactd_run()``, and ``kcompactd_stop()``.

The module owns the private compact-control state machine, rescan and
migration ordering, node-wide compaction, and kcompactd worker. Rust owns
deferral lifetime, zone and zonelist suitability, scanner initialization and
meeting, rollback, proactive scoring, request merging, wait and sleep policy,
and thread publication and stop.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zone, deferral, and pageblock cache state
     - C zone layout, counters, flags, and scan cache interfaces
     - Populated checks, PFN bounds, watermark marks, page state, and compact
       counters and caches use retained zone state. Rust owns compare, update,
       saturation, reset, restart, cache initialization, and rollback.
     - deferral policy, suitability, scan setup, failure rollback, KASAN
       Native, and KCSAN.
   * - Watermarks, fragmentation, and allocator queries
     - C allocator, vmstat, free-area, and fragmentation interfaces
     - Watermark conversion and checks, free and reclaimable counts,
       fragmentation scores, thresholds, free-area suitability, and CMA
       fallback use retained allocator state. Rust owns guards, weighting,
       order loops, threshold comparisons, and result selection.
     - suitability, zonelist selection, proactive scoring, rollback, and
       disassembly.
   * - Zonelist, cpuset, signals, and capture
     - C allocation context, cpuset, task, signal, reschedule, and capture
       interfaces
     - Zonelist iteration, cpuset permission, rescheduling, fatal signals,
       and capture fields use retained allocator and task ownership. Rust
       owns traversal, early stop, capture publication and clearing, and
       failure ordering.
     - direct compaction, cpuset skip, signal stop, capture, KCSAN, and
       SMP4.
   * - Pageblock isolation and migration primitives
     - C ``mm/compaction.c`` page and block isolation and migration engine
     - Pageblock selection, LRU and buddy isolation, migration allocation and
       free callbacks, and migration batches use retained page, LRU, allocator,
       and lock ownership. Rust owns compact-control policy, rescan, migration
       calls, capture handling, and retry selection.
     - scan sequencing, migration failure, rescan, rollback, KASAN Native,
       KCSAN, and lockdep.
   * - Free-page rollback and accounting
     - C page release, vmstat, trace, and invariant interfaces
     - Releasing isolated free pages, event counts, traces, and invariant
       checks use retained allocator and instrumentation. Rust owns rollback
       trigger, cache alignment and monotonic update, final list checks, and
       result publication.
     - injected failure, rollback and retry, scan completion, KASAN Native,
       and disassembly.
   * - kcompactd scheduling, request, and lifecycle
     - C node, wait, scheduler, freezer, PSI, kthread, error, and diagnostic
       interfaces
     - Request fields, wait barriers, freezable timeout, stop checks, task
       flags, PSI, node lookup, task creation, error pointers, reporting,
       wakeup, and stop use retained scheduler state. Rust owns request
       merging and clearing, node suitability, sleep and proactive decisions,
       publication, rollback, and final stop.
     - wakeup, run, stop, failure matrix, rollback and retry, KCSAN,
       PREEMPT_RT lockdep, and workers.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all eight production entries. C retains complete
       fallback and C-only implementations and 139 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A deferral or suitability defect can discard a needed retry or start
compaction without enough free memory. A scan defect can skip or reverse
cached scanners, repeat a pageblock, miss capture success, or leave migration
and free-page lists behind. A rollback defect can leak isolated pages, clear
a newer cache, or report contention after failed migration. A daemon defect
can merge or clear a live request, sleep after stop, miss a wakeup, retain a
task flag, or publish an error pointer.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eight production entries,
the 139 helpers are the complete new C boundary, the original unexported ABI
remains unchanged, Fallback and C-only retain complete implementations, and
the symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation,
and Production-boot gates pass.

Native memory-locking state
---------------------------

:doc:`native-wave7-mlock-state` directly defines ``can_do_mlock()``,
``mlock_drain_local()``, ``mlock_drain_remote()``, ``need_mlock_drain()``,
``mlock_folio()``, ``mlock_new_folio()``, ``munlock_folio()``,
``user_shm_lock()``, and ``user_shm_unlock()``.

Rust owns permission policy, drain decisions, pointer tag encoding, LRU and
new and munlock batch ordering, folio classification and count maintenance,
active and unevictable transitions, LRU publication and rollback, accounting
order, and shared-memory quota admission and release.

Package C4 replaces the planned huge-page-split package because transparent
huge pages depend on ``!PREEMPT_RT`` and leave ``mm/huge_memory.o`` absent from
the required PREEMPT_RT build class.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task policy and page constants
     - C task, resource-limit, capability, and architecture interfaces
     - The memlock limit, capability check, sentinel, page size, and page
       shift use retained task and architecture state. Rust owns admission
       and page rounding.
     - policy, failure injection, KASAN Native, and Production.
   * - Per-CPU batch and local locking
     - C ``mm/mlock.c`` per-CPU storage and local-lock interfaces
     - Batch address and local-lock lifetime use retained storage. Rust owns
       when to lock, inspect, drain, and unlock.
     - local and remote drains, PREEMPT_RT lockdep, and workers.
   * - Folio layout, LRU membership, and references
     - C folio, page-flag, reference, and LRU interfaces
     - Folio flags, counts, references, active and LRU state, and mlock count
       use retained layout. Rust owns classification and transition order.
     - folio policy, rollback, KASAN Native, KCSAN, and disassembly.
   * - Batch slots, locks, and statistics
     - C folio batch, lruvec, list, vmstat, and event interfaces
     - Array slots, LRU relock and unlock, list movement, zone counters, and
       event counts use retained locks and accounting. Rust owns tag decoding,
       per-entry rewriting, loop order, publication, and event selection.
     - LRU and new policies, PREEMPT_RT lockdep, KASAN Native, and disassembly.
   * - Shared-memory quota lock and references
     - C spinlock and ucount interfaces
     - The quota spinlock, ucount updates, reference acquisition, and final
       release use retained synchronization and quota ownership. Rust owns
       rounding, admission, denial rollback, and release order.
     - quota policy, rollback, retry, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all nine entries. C retains complete fallback
       and C-only implementations and 51 helpers. One ordinary and eight
       unexported entry classes remain unchanged.
     - eight builds, object and helper audits, disassemblies, export checks,
       and module probes.

Risk: A policy defect can admit excess locked memory or skip a permitted
operation. A batch defect can misclassify a tagged folio, drain in the wrong
order, leak a reference, or unlock a stale lruvec. A transition defect can
lose the shared mlock count, publish the wrong LRU state, or count the wrong
event. A quota defect can leak an increment or reference. An injected failure
can retain a local or shared-memory lock.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all nine entries, the 51
helpers are the complete new C boundary, the original export classes remain
unchanged, Fallback and C-only retain complete implementations, and all
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native NUMA memory-policy state
-------------------------------

:doc:`native-wave7-numa-mempolicy-state` directly defines
``get_task_policy()``, ``__get_vma_policy()``, ``get_vma_policy()``,
``mpol_rebind_task()``, ``mpol_rebind_mm()``, ``apply_policy_zone()``,
``mempolicy_in_oom_domain()``, and ``init_nodemask_of_mempolicy()``.

Rust owns task and VMA policy lookup, preferred-node and default fallback,
callback selection, interleave-index adjustment, policy and nodemask
classification, task and address-space rebind order, zone eligibility,
OOM-domain intersection, and current-task nodemask recovery.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task and global policy selection
     - C task, node-map, preferred-node, and default-policy state
     - The task policy field, current task, CPU node mapping, preferred-node
       storage, and immutable default storage use retained task and node
       ownership. Rust owns the lookup and fallback order.
     - task policy, failure injection, KASAN Native, and Production.
   * - VMA policy and callback ABI
     - C VMA layout, backing-object callbacks, and page-offset queries
     - The VMA policy field, callback presence and invocation, start offset,
       and linear-page delta use retained VMA and mapping state. Rust owns
       callback selection, task fallback, and interleave-index adjustment.
     - VMA lookup, shared-policy, rollback, KCSAN, and disassembly.
   * - Policy and nodemask layout
     - C mempolicy and nodemask layout and operations
     - Mode, flags, policy nodes, user nodes, cpuset nodes, intersection,
       equality, copy, empty test, remapping, relative folding, and local-node
       initialization use retained layout and nodemasks. Rust owns mode and
       flag classification, transform selection, and empty-result fallback.
     - rebind policy, rollback, KASAN Native, KCSAN, and workers.
   * - Task and mmap locking and VMA iteration
     - C task, mmap, VMA write locks and maple-backed VMA iterator
     - Task policy protection, mmap write-lock lifetime, VMA stabilization,
       iterator initialization, and VMA-next traversal use retained locking
       and iterator state. Rust owns when to lock, iterate, stabilize, rebind,
       and unlock.
     - rebind entries, PREEMPT_RT lockdep, KCSAN, and rollback.
   * - Zone and OOM-domain state
     - C zone, high-memory node state, and invariant checks
     - The global policy zone, high-memory nodemask, movable-zone invariant,
       and invalid-mode bug check use retained global memory state. Rust
       owns dynamic-zone selection, eligibility, and OOM-domain intersection.
     - zone policy, OOM domain, KASAN Native, and PREEMPT_RT.
   * - Direct symbols and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all eight entries. C retains complete fallback
       and C-only implementations and 37 helpers. One module-restricted GPL
       export and seven unexported entries remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A lookup defect can return the wrong task or VMA policy, omit a shared
callback, or calculate the wrong interleave index. A rebind defect can apply
the wrong static, relative, or remap transform, publish stale cpuset state,
skip a VMA, or release a lock before the policy update completes. A zone or
OOM defect can disable an eligible allocation domain or ignore a bind
restriction.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eight entries, the 37
helpers are the complete new C boundary, the module-restricted and
unexported linkage remains unchanged, Fallback and C-only retain complete
implementations, and all symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native OOM killer state
-----------------------

:doc:`native-wave7-oom-kill-state` directly defines
``find_lock_task_mm()``, ``oom_badness()``, ``exit_oom_victim()``,
``oom_killer_enable()``, ``oom_killer_disable()``,
``register_oom_notifier()``, ``unregister_oom_notifier()``,
``out_of_memory()``, ``pagefault_out_of_memory()``,
``__x64_sys_process_mrelease()``, and
``__ia32_sys_process_mrelease()``.

Rust owns killer lifecycle, notifier ownership, allocation-constraint
classification, badness calculation, candidate iteration and exclusion,
victim references, process-wide kill and reserve ordering, memory-cgroup
group kills, panic selection, page-fault cleanup, the OOM reaper worker and
timer state, retry and terminal decisions, and process-mrelease admission,
errors, and release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, process, MM, and VMA state
     - C task, signal, MM, VMA, and process-list layout and operations
     - Current task, process and thread continuation, task locks, MM
       references and flags, RSS, swap, and page-table counters, VMA flags
       and anonymity, mmap read locking, Maple Tree traversal, and
       page-table reaping use retained ownership. Rust owns scoring,
       exclusion, kill order, and reaper policy.
     - badness, victim selection, reaping, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - OOM-control and allocation domain
     - C control layout, node and cpuset queries, and page counts
     - Constraint selection reads control fields, total RAM and swap,
       nodemask state, present pages, cpuset limits, GFP flags, zone
       indices, and memory-cgroup limits. Rust owns constraint
       classification and total-page publication.
     - constraint policy, rollback, KCSAN, and disassembly.
   * - Victim lifecycle and synchronization
     - C killer flag, OOM mutex, victim count, wait queue, task flags, and
       sysctls
     - The disabled flag, serialization lock, victim count and wait queue,
       TIF_MEMDIE, OOM signal binding, freezer state, and sysctl values use
       retained synchronization and global ownership. Rust owns lifecycle
       order, wait result handling, rollback, and release.
     - lifecycle entries, PREEMPT_RT lockdep, SMP4 workers, and KCSAN.
   * - Memory-cgroup and notifier callbacks
     - C notifier chain, memory-cgroup scans, group lookup, events, and
       callback ABI
     - Notifier-chain operations, task scans, OOM-group selection, limits,
       events, diagnostics, and release use retained callback and reference
       ownership. Rust owns notifier forwarding and global and group kill
       order.
     - notifier entries, memcg policy, KASAN Native, and external-module ABI.
   * - Reaper queue, timer, and scheduling state
     - C reaper wait queue, list lock, task links, timer storage, and
       scheduling operations
     - Queue lock lifetime, list publication, timer setup and expiration,
       wait wakeups, idle retry scheduling, and tracing use retained
       ownership. Rust owns worker-loop state, retry count, terminal
       failure, skip publication, and task release.
     - reaper policy, failure matrix, SMP1 and SMP4, KASAN Native, and
       disassembly.
   * - Syscall, pidfd, and diagnostic boundary
     - C syscall metadata, pidfd lookup, logs, ratelimit state, and panic
     - Register frames, pidfd-to-task lookup, diagnostics, ratelimit state,
       notifier calls, and fatal panic operations use retained architecture
       and diagnostic ownership. Rust owns arguments, task selection,
       error results, and release.
     - syscall failure matrix, page-fault cleanup, Production disassembly,
       and missing-root startup.
   * - Direct symbols and configuration ownership
     - Rust entry module with C Kconfig, declarations, metadata, and
       fallback implementations
     - Rust directly defines all eleven entries. C retains complete fallback
       and C-only implementations and 129 helpers. Two GPL exports and nine
       unexported entries remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A selection defect can choose an unkillable or ineligible task,
miscalculate badness, or release the wrong reference. A termination defect
can grant reserves before SIGKILL, skip a process sharing the victim MM, or
unbalance victim state. A lifecycle or reaper defect can fail to roll back
disable, queue twice, leak a task reference, sleep after the terminal retry,
omit a failed-reap report, or publish a wrong skip state. A syscall defect
can return a wrong error or release an MM incorrectly.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eleven entries, the 129
helpers are the complete new C boundary, the GPL and unexported linkage
remains unchanged, Fallback and C-only retain complete implementations, and
all symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation,
and Production-boot gates pass.

Native GUP pin state
--------------------

:doc:`native-wave7-gup-pin-state` directly defines fourteen public GUP
acquisition and pin-release entries. Rust owns argument validation, VMA
decisions, locking and fault retry, partial acquisition, long-term retry
admission, fast-path race detection and fallback, rollback, release grouping,
dirty ordering, and final reference accounting.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Address, current task, signals, and rescheduling
     - C ``mm/gup.c`` and retained task/architecture interfaces
     - Address tags, current-mm access, signal state, and rescheduling use
       retained task and architecture state. Rust owns the retry and ordering
       decisions.
     - slow acquisition, fallback, KCSAN, and concurrent workers.
   * - VMA lookup, layout, and permissions
     - C ``mm/gup.c``, VMA interfaces, and architecture hooks
     - Tree lookup, bounds, flags, anonymous, DAX, hugetlb, secretmem, dirty
       tracking, COW, shadow stack, architecture access, and gate mappings
       use retained layout. Rust owns validation order and error selection.
     - slow and locked entries, partial and invalid ranges, and ABI probes.
   * - mmap locks, task allocation scope, and address limits
     - C MM locking, scheduler, and allocator interfaces
     - Killable locks, assertions, release, pinned-mm marking, allocation
       scope, lockdep dependencies, and address limits use retained state.
       Rust owns the lock and retry state machines.
     - locked and unlocked entries, long-term retries, lockdep, and SMP4.
   * - Page-table follow and fault primitives
     - C ``mm/gup.c``, fault handling, and page tables
     - Page-table traversal, page extraction, fault dispatch, and errno
       translation use retained page-table and fault ownership. Rust owns VMA
       selection, fault flags, retry, unshare, and partial results.
     - normal faults, prefaulted mappings, partial ranges, KASAN Native, and
       disassembly.
   * - Page and folio references, cache flushing, and diagnostics
     - C page, folio, and architecture cache interfaces
     - Page-to-folio conversion, reference and pin increments, release,
       zero-page treatment, cache flushing, and multipage sizing use retained
       ownership. Rust owns order, partial rollback, and errors.
     - slow and fast acquisition, zero pages, rollback, release, KCSAN, and
       KASAN Native.
   * - Long-term migration primitive
     - C ``mm/gup.c`` and retained migration subsystem
     - Device-movable selection, synchronization, and page migration use
       retained allocator and migration ownership. Rust owns allocation-scope
       lifetime, the enclosing retry loop, and result selection.
     - long-term retries, lockdep, KCSAN, and external-module ABI.
   * - Lockless page-table walk and synchronization primitives
     - C ``mm/gup.c`` and architecture page-table/TLB interfaces
     - The lockless walk, atomic page grabs, revalidation, access checks,
       sequence checks, and IRQ save/restore use retained hardware state.
       Rust owns sequence and IRQ lifetime, policy admission, fallback, and
       bulk rollback.
     - fast entries, injected fast failures, concurrent workers, KCSAN, and
       disassembly.
   * - Dirtying, grouping, and release diagnostics
     - C folio locking, dirtying, range, and diagnostic interfaces
     - Dirty state, lock/mark/unlock, contiguity, range sizing, sanity checks,
       null handling, and held-reference release use retained ownership.
       Rust owns grouping, dirty selection, and release ordering.
     - all release entries, injected entry failures, KASAN Native, and SMP4.
   * - Direct symbol and configuration ownership
     - Rust entry module with C declarations and fallback implementations
     - Rust directly defines all fourteen entries. C retains complete fallback
       and C-only implementations and 52 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, exports,
       and external-module probes.

Risk: A lock, VMA, flag, fault, partial-count, or long-term retry defect can
retain a lock, accept an invalid mapping, lose or leak a page reference, or
discard pages already returned to the caller. A fast-path defect can walk
outside its guard, miss a race, or fall back when forbidden. A release defect
can over-release a pin, dirty the wrong folio, or return while retaining
caller state.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen entries, the 52
helpers are the complete new C boundary, original exports remain unchanged,
Fallback and C-only retain complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native direct reclaim state
---------------------------

:doc:`native-wave7-direct-reclaim-state` directly defines
``allow_direct_reclaim()``, ``throttle_direct_reclaim()``,
``shrink_node()``, ``shrink_zones()``, ``do_try_to_free_pages()``, and
``try_to_free_pages()``. It also directly defines the shared
``flush_reclaim_state()`` and ``snapshot_refaults()`` entries. Rust owns
scan-control policy, cost folding and decay, deactivation and cache trim
selection, traversal, call order, pressure and congestion updates, retry
transitions, throttling, and failure recovery.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scan layout, task, signals, and callbacks
     - C ``mm/vmscan.c``, task, signal, delay accounting, and trace
       interfaces
     - Stack allocation, field operations, current-task queries, reclaim
       state binding, accounting, and tracing use retained layout and task
       ownership. Rust owns every policy and lifetime transition.
     - all entries, scan cycle, rollback, KASAN Native, KCSAN, lockdep, and
       workers.
   * - Counters, traversal, and locks
     - C page-state, LRU, zone, zonelist, nodemask, cpuset, and lock
       interfaces
     - Counter snapshots, cost locks, identity, iterators, permission, and
       watermark queries use retained state. Rust owns cost folding,
       traversal order, deduplication, budget, restoration, and early stop.
     - scan cycles, skipped cgroup retry, congestion, KASAN Native, and SMP4.
   * - Allocator, compaction, swap, and demotion
     - C page allocator, compaction, swap, and migration interfaces
     - Watermark, compaction, compact gap, GFP compaction, swap, and
       demotion queries use retained allocator and migration state. Rust owns
       continuation, readiness, promotion, and anon-page decisions.
     - compaction policy, high-order continuation, failure, and disassembly.
   * - Memcg protection, waits, and congestion
     - C memcg, wait-queue, kswapd, congestion, and throttle interfaces
     - Memcg protection, low events, soft-limit iteration, wait and wake,
       kswapd state, flags, and throttle requests use retained ownership.
       Rust owns visit, skip, wait, wake, clear, mark, throttle, and wakeup
       decisions.
     - admission, throttle, low reclaim, congestion, rollback, KCSAN, and
       PREEMPT_RT.
   * - LRU and slab reclaim primitives
     - C ``shrink_lruvec()`` and ``shrink_slab()``
     - The primitives retain LRU scanning, slab callbacks, and allocator and
       page ownership. Rust owns memcg visit order, accounting, call order,
       pressure reporting, and stopping.
     - scan, traversal, failure recovery, KASAN Native, and four workers.
   * - Direct symbol and configuration ownership
     - Rust entry module with C declarations and fallback implementations
     - Rust directly defines all six production entries and both shared
       entries. C retains complete fallback and C-only implementations and
       105 helpers.
     - eight builds, object and helper audits, disassemblies, exports, and
       module probes.

Risk: A scan-control defect can lose a counter, retain an obsolete priority,
restore the wrong mask, or leave task reclaim state bound. A traversal or
policy defect can scan a protected cgroup, skip an eligible node, abandon a
retry, or stop before reclaim or compaction can proceed. A throttle defect
can scan the wrong eligible range, miss a wakeup, wait after a fatal signal,
or return the wrong signal outcome.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all six production entries,
the 105 helpers are the complete new C boundary, the unexported ABI remains
unchanged, Fallback and C-only retain complete implementations, and the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native Tree RCU grace-period state
----------------------------------

:doc:`native-wave7-rcu-gp-state` directly defines
``synchronize_rcu()``, ``get_completed_synchronize_rcu_full()``,
``get_state_synchronize_rcu()``, ``get_state_synchronize_rcu_full()``,
``start_poll_synchronize_rcu()``, ``start_poll_synchronize_rcu_full()``,
``poll_state_synchronize_rcu()``, ``poll_state_synchronize_rcu_full()``,
``cond_synchronize_rcu()``, ``cond_synchronize_rcu_full()``,
``synchronize_rcu_expedited()``,
``start_poll_synchronize_rcu_expedited()``,
``start_poll_synchronize_rcu_expedited_full()``,
``cond_synchronize_rcu_expedited()``, and
``cond_synchronize_rcu_expedited_full()``.

Rust owns ordinary and expedited policy selection, blocking-grace-period
classification, snapshot and request ordering, completion decisions,
conditional public-entry composition, expedited funnel and worker selection,
expedited polled request arming, rollback, and final result conversion.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Global policy, boot classification, and read-side checks
     - C ``rcu_gp_is_normal()``, ``rcu_gp_is_expedited()``,
       ``rcu_blocking_is_gp()``, and lockdep maps
     - Global normal and expedited policy, scheduler activation, early-boot
       classification, read-side lock maps, and diagnostics use retained
       state. Rust owns the branch order, normal-policy precedence, and
       vacuous versus real grace-period selection.
     - policy, failure matrix, rollback, and PREEMPT_RT lockdep.
   * - Ordinary synchronous chain and wait state
     - C RCU-head, completion, callback wait, trace, and sequence operations
     - Stack request layout, completion initialization and wait, direct
       callback wait, ordinary request publication, tracing, and sequence
       arithmetic use retained ownership. Rust owns the direct-versus-chain
       choice and calls the public Rust start entry.
     - ordinary entries, failure matrix, rollback, KCSAN, and disassembly.
   * - Polled snapshots and completion tests
     - C polled, ordinary, root, and expedited sequence state
     - The retained comparisons preserve sequence arithmetic and root-node
       completion semantics. Rust owns completed and not-tracked cookies,
       barrier placement, single and full completion policy, and final
       boolean results.
     - policy, all entries, KASAN Native, KCSAN, and rollback.
   * - Grace-period start request and locking state
     - C per-CPU data, RCU-node layout and lock, IRQ state, request start, and
       kthread wake
     - IRQ state, local RCU data, node locking, ``rcu_start_this_gp()``, and
       kthread wake use retained primitives. Rust owns request start and
       commit or abort ordering, wake selection, and rollback.
     - start entries, progress failures, SMP4 workers, and PREEMPT_RT
       lockdep.
   * - Expedited funnel, worker, and wait state
     - C expedited mutex, funnel lock, worker state, CPU selection, wait
       event, queue handoff, and mutex release
     - The expedited mutex, funnel outcome, scheduler and worker readiness,
       direct and queued processing, CPU selection, wakeup, and wait event
       use retained concurrency ownership. Rust owns normal fallback, funnel
       return, direct-versus-queued selection, and final unlock sequence.
     - expedited entries, four-worker concurrency, KCSAN, and PREEMPT_RT.
   * - Expedited polled context and workqueue state
     - C poll lock, request field, node work item, ``rcu_gp_wq``,
       initialization query, and unlock
     - The request lock, per-node request slot, work item, global workqueue,
       initialization check, and wake handoff use retained ownership. Rust
       owns completion precheck, arming or skip decisions, and lock
       rollback.
     - expedited start entries, rollback, SMP4 workers, KASAN Native, and
       workqueue flush.
   * - Direct symbols, configuration, and test controls
     - Rust entry module with C Kconfig, declarations, metadata, fallback
       bodies, and KUnit controls
     - Rust directly defines all fifteen entries. C retains complete fallback
       and C-only implementations, 37 helper functions, and two KUnit-only
       controls. All fifteen GPL exports remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit process isolation.

Risk: A policy defect can select an ordinary wait during an expedited window,
override normal-policy precedence, or miss early-boot vacuous semantics. An
ordering defect can omit a full barrier, request the wrong generation, return
a stale completion cookie, or release callers before required memory ordering.
A conditional defect can skip public-entry policy selection or normal
fallback. An expedited defect can return with the funnel mutex held, choose
the wrong worker path, or fail to wake the retained worker. A rollback defect
can restore wrong full-snapshot fields, retain IRQ state or a node lock, or
leave a published expedited poll request. A test-control defect can observe
unrelated RCU callers and corrupt failure injection.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fifteen entries, the 37
helpers and two KUnit controls are the complete new C boundary, all GPL
exports remain unchanged, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native Tree SRCU grace-period state
-----------------------------------

:doc:`native-wave7-srcu-gp-state` directly defines
``synchronize_srcu_expedited()``, ``synchronize_srcu()``,
``get_state_synchronize_srcu()``,
``start_poll_synchronize_srcu()``,
``poll_state_synchronize_srcu()``, ``srcu_expedite_current()``, and
``srcu_batches_completed()``.

Rust owns read-side and scheduler checks, ordinary and expedited policy
selection, scheduler-inactive completion, snapshot and completed-cookie
policy, callback lifecycle selection, barrier placement, requested-sequence
ordering and rollback, funnel handoff, expedited-current state transitions,
migration release order, and final results.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Policy, scheduler, initialization, and read-side checks
     - C normal and expedited policy, scheduler activation, SRCU
       initialization, and lockdep maps
     - Retained policy and lockdep state supply classification values. Rust
       owns policy precedence, scheduler-inactive completion, initialization
       order, and read-side diagnostics.
     - policy, all entries, failure matrix, and PREEMPT_RT lockdep.
   * - Sequence state, barriers, and batch reads
     - C SRCU sequence storage, sequence arithmetic, RCU barriers, and
       read-once access
     - Sequence arithmetic and underlying reads use retained ownership. Rust
       owns snapshot timing, completed-cookie handling, completion decisions,
       barrier placement, and result conversion.
     - poll entries, failure matrix, KASAN Native, KCSAN, and disassembly.
   * - Synchronous callback lifecycle and stack state
     - C completion and on-stack RCU-head layout, callback publication, wait,
       and teardown
     - Completion and callback stack state use retained ownership. Rust owns
       lifecycle order, failure cleanup before progress, callback policy,
       final barrier, and completion accounting.
     - synchronize entries, rollback, four workers, and PREEMPT_RT lockdep.
   * - Per-CPU request, locks, reader guard, and funnel
     - C per-CPU data, CPU readiness, boot-CPU selection, RCU-node lock, IRQ
       state, NMI-safe reader index, requested sequence, and funnel
     - Locking and funnel publication use retained concurrency ownership.
       Rust owns snapshot and compare order, request update, rollback,
       unlock order, and funnel selection.
     - start-poll, rollback, four workers, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - Expedited-current state and primitives
     - C per-CPU state, migration guard, RCU-node lock, IRQ state, callback
       publication, and unexpected-state diagnostic
     - Per-CPU state and callback ABI use retained ownership. Rust owns
       IDLE, PENDING, and REPOST transitions, callback selection, diagnostic
       path, rollback, unlock order, and migration release.
     - expedited-current, rollback, four workers, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - Direct symbols, configuration, and test controls
     - Rust entry module with C declarations, metadata, fallback bodies, and
       KUnit controls
     - Rust directly defines all seven entries. C retains complete fallback
       and C-only implementations, 32 helpers, and two KUnit-only controls.
       All seven GPL exports remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit isolation.

Risk: A policy defect can skip expedition or mishandle early scheduler state.
A sequence or callback defect can order state incorrectly, miss a barrier,
or leave stack state outstanding. A start defect can advance the wrong
request, omit funnel publication, or leak a lock or reader index. An
expedited-current defect can queue twice, restore wrong state, or leave
migration disabled. A test-control defect can let interrupt or softirq
callers change controlled state.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all seven entries, the 32
helpers and two KUnit controls are the complete new C boundary, all GPL
exports remain unchanged, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native classic Tasks RCU state
------------------------------

:doc:`native-wave7-rcu-tasks-state` directly defines
``call_rcu_tasks()``, ``synchronize_rcu_tasks()``, ``rcu_barrier_tasks()``,
``show_rcu_tasks_classic_gp_kthread()``,
``rcu_tasks_torture_stats_print()``, ``get_rcu_tasks_gp_kthread()``,
``rcu_tasks_get_gp_data()``, ``exit_tasks_rcu_start()``, and
``exit_tasks_rcu_finish()``.

Rust owns callback enqueue and wake policy, lazy timer scheduling, kthread
setup and sleep policy, grace-period scheduling, task and holdout scans,
callback fanout and invocation, barrier ordering, exit-list transitions,
rollback, and final results.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Classic instance, state, scheduler gate, clocks, and diagnostics
     - C ``rcu_tasks``, per-CPU layout, state values, scheduler state, clock
       constants, and diagnostic formatters
     - Retained state and clocks supply timing and status inputs. Rust owns
       state order, scheduler-inactive completion, retry intervals, and
       diagnostic selection.
     - policy, failure matrix, rollback, PREEMPT_RT lockdep, and
       disassembly.
   * - Callback enqueue, lazy timer, wakeup, and callback ABI
     - C per-CPU callback lists, queue lock, IRQ state, timers, IRQ work,
       callback fields, and callback identity
     - Retained callback and timer ABI preserve publication semantics. Rust
       owns queue selection, contention, wake thresholds, timer decisions,
       callback order, and guard release.
     - entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, and PREEMPT_RT lockdep.
   * - Task list, holdout list, and exit-list scanning primitives
     - C process and thread lists, holdout flags and nodes, exit iterator,
       exit lists, preemption guard, and task diagnostics
     - Retained list and task layouts supply the scan boundary. Rust owns
       holdout selection, scan order, removal, reporting, iterator pause, and
       list lifetime order.
     - tasks and holdouts case, failure matrix, rollback, four workers,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Grace-period scheduling, callback extraction and invocation, fanout,
       workqueue, and wait primitives
     - C grace-period mutex, sequences, callback segments, workqueue,
       rcuwait, and scheduling primitives
     - Retained locks, sequences, queues, and waits supply concurrency
       ownership. Rust owns serialization, callback-demand policy, limit
       collapse, extraction, fanout, invocation, and final release.
     - synchronize entry, failure matrix, four workers, KASAN Native, KCSAN,
       and PREEMPT_RT lockdep.
   * - Barrier state machine and process-exit list state
     - C barrier sequence, completion, count, per-CPU markers, barrier mutex,
       and process-exit list nodes
     - Retained barrier accounting and exit list nodes preserve callback ABI.
       Rust owns snapshot order, completed-cookie handling, marker placement,
       count release, wait, sequence end, and exit-list transitions.
     - barrier and exit entries, failure matrix, rollback, four workers,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, Kconfig, 147 helper declarations, and KUnit controls
     - Rust entry module, C declarations, fallback bodies, lifecycle hooks,
       and KUnit controls
     - Rust directly defines all nine entries. C retains complete fallback and
       C-only implementations, 147 helpers, and two KUnit-only controls. Seven
       GPL exports and two internal entries keep their original classes.
     - eight builds, object and helper audits, three disassemblies, export
       checks, external-module probes, and KUnit isolation.

Risk: An enqueue defect can select the wrong queue, release guards in the
wrong order, or miss a wake. A task scan defect can lose a holdout pin or
pause an exit iterator unsafely. A callback defect can queue excess work or
invoke with inconsistent accounting. A barrier defect can omit a CPU marker
or release the initial count twice. An exit-list defect can add or remove the
task in the wrong order. A test-control defect can observe unrelated task
callers.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all nine entries, the 147
helpers and two KUnit controls are the complete new C boundary, all export
classes remain unchanged, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native per-CPU reader-writer semaphore state
--------------------------------------------

:doc:`native-wave7-percpu-rwsem-state` directly defines
``__percpu_init_rwsem()``, ``percpu_free_rwsem()``,
``__percpu_down_read()``, ``percpu_is_read_locked()``,
``percpu_down_write()``, ``percpu_up_write()``, and
``__percpu_up_read()``.

Rust owns reader and writer admission, contention waits, waiter selection,
reader draining, release ordering, rollback, and final results.
The public inline fast paths remain retained in C.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Semaphore layout, per-CPU counters, atomics, and memory barriers
     - C ``percpu_rw_semaphore`` layout, per-CPU allocation, per-CPU
       increments and decrements, atomic block operations, and memory barriers
     - Retained state and atomic access preserve the public layout and memory
       ordering. Rust owns admission, count balancing, and ordering decisions.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - RCU synchronization, rcuwait, and initialization/free lifetime
     - C ``rcu_sync`` operations, retained writer wait owner, allocation and
       free, and initialization and teardown primitives
     - Retained RCU synchronization and wait-owner lifetime preserve
       integration. Rust owns initialization order, teardown decisions, writer
       waits, retry decisions, and rollback.
     - initialization, free, writer, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and external-module ABI.
   * - Waitqueue layouts, waiter insertion, callback ABI, and task wakeup
     - C waitqueue layouts, list insertion, task references, waitqueue locking,
       wake selection, and scheduler wakeup
     - Retained waitqueue and task operations preserve callback ABI and wake
       publication. Rust owns FIFO admission, waiter kind, callback result,
       removal order, and wait-loop termination.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, and PREEMPT_RT lockdep.
   * - Scheduler state, scheduling, preemption, lockdep, and tracing
     - C task state, scheduling, preemption assertions, lockdep maps and
       acquisition records, and contention tracepoints
     - Retained scheduler and lockdep primitives preserve ownership and trace
       ABI. Rust owns when these primitives run, their order, and rollback
       paths.
     - PREEMPT_RT lockdep, failure matrix, rollback, four workers, and
       disassembly.
   * - Writer admission, reader draining, release, and rollback transitions
     - Rust entry state machine over C ``rcu_sync``, atomic block, per-CPU
       counters, rcuwait, and waitqueue primitives
     - Rust owns writer serialization, reader draining, writer-writer
       contention, release order, rollback, and final results. Retained C
       primitives supply state changes and wake effects.
     - initialization, free, reader, writer, release, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, Kconfig, 48 helpers, wake callback, and KUnit controls
     - Rust entry module, C declarations, metadata, fallback bodies, one Rust
       callback entry, and two C KUnit-only controls
     - Rust directly defines all seven entries. C retains complete fallback and
       C-only implementations, 48 helpers, and two KUnit controls. All seven
       entries keep their GPL exports.
     - eight builds, object and helper audits, disassembly, export checks,
       external-module probes, and KUnit isolation.

Risk: An admission defect can unbalance a reader counter or grant the wrong
waiter kind. A wait defect can corrupt FIFO order, pair the waiter store and
load incorrectly, or sleep after admission. A writer defect can drain readers
before RCU synchronization or miss a wake. A release defect can publish block
release in the wrong order or release a reader on the wrong CPU. A rollback
defect can drop a reader twice or lose writer synchronization state. A
test-control defect can observe unrelated task callers.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all seven entries, the 48
helpers, callback entry, and two KUnit controls are the complete new C
boundary, all GPL exports remain unchanged, Fallback and C-only retain
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native stop-machine state
-------------------------

:doc:`native-wave7-stop-machine-state` directly defines
``stop_machine()``, ``stop_machine_cpuslocked()``,
``stop_core_cpuslocked()``, and
``stop_machine_from_inactive_cpu()``.

Rust owns request setup, completion accounting, multi-CPU state transitions,
acknowledgment, IRQ disable and restore order, callback selection,
inactive-CPU busy-wait settlement, rollback, and final results.
Rust also implements the retained multi-CPU callback ABI.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Initialization, CPU counts, masks, and SMT topology
     - C stop-machine initialization state, CPU counts, online and active
       masks, SMT sibling masks, and current-CPU identity
     - Retained CPU and topology state supplies the participant set. Rust
       selects early boot or initialized operation, computes counts, and
       chooses the callback mask.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Request, completion, and acknowledgment layouts
     - C multi-stop request, stop completion, state values, atomic count,
       result field, and completion storage
     - Retained layouts preserve the crate boundary. Rust initializes
       requests, publishes state, accounts participants, waits for
       completion, reads results, and rolls back failures.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, and disassembly.
   * - Stopper queues, serialization, locks, and completions
     - C per-CPU stoppers, stop work queues, stop-CPU mutex, completion
       operations, and CPU hotplug read locks
     - Retained queues, locks, and completion state supply serialization.
       Rust owns lock order, queue decisions, completion order, inactive
       trylock settlement, and unlock paths.
     - all entries, early boot, inactive CPU, failure matrix, rollback, four
       workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Interrupt transitions, callback invocation, and diagnostics
     - C interrupt save, disable, hard-disable, and restore; NMI watchdog and
       RCU diagnostics; callback invocation; lockdep and inactive assertions
     - Retained primitives preserve architecture and diagnostic contracts.
       Rust owns when these operations run, callback selection, interrupt
       order, error propagation, and final restoration.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, PREEMPT_RT lockdep, and disassembly.
   * - Multi-stop protocol and entry state machines
     - Rust direct entries over retained request, stopper, completion, lock,
       mask, interrupt, and callback primitives
     - Rust owns request setup, entry checks, progress checks, all state
       transitions, acknowledgment, callback selection, inactive local
       execution, remote settlement, rollback, and final results.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, configuration, 40 helpers, callback, and KUnit controls
     - Rust entry module, C declarations, metadata, fallback bodies, retained
       callback ABI, five C KUnit controls, and KUnit object
     - Rust directly defines all four entries. C retains complete fallback and
       C-only implementations, 40 helpers, and five KUnit controls. Two
       entries keep GPL exports and two entries remain internal. The callback
       ABI remains internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, and KUnit isolation.

Risk: A request defect can use the wrong mask, count, or early-boot path. A
completion defect can observe a result before publication or unlock before
stoppers finish. A protocol defect can publish a state in the wrong order,
omit a participant, run the callback on the wrong CPU, or restore interrupts
early. An inactive-CPU defect can sleep in the busy-wait path or release
serialization early. A test-control defect can observe unrelated task callers.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all four entries, the 40
helpers, five KUnit controls, and separate callback ABI are the complete new
C boundary, all export classes remain unchanged, Fallback and C-only retain
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native workqueue rescuer state
------------------------------

:doc:`native-wave7-workqueue-rescuer-state` directly defines
``init_rescuer()``, ``release_rescuer()``, ``rescuer_rebind()``,
``send_mayday()``, ``pool_mayday_timeout()``, ``assign_rescuer_work()``, and
``rescuer_thread()``.

Rust owns rescuer admission, rollback, publication, initial affinity, wakeup,
mayday deduplication, timer scanning, cursor traversal, batching, kthread
attach and execution, final stop and release, and rebind decisions.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Workqueue, worker, pool, and pool-workqueue layout state
     - C embedded worker and pool relations, mayday lists, cursors,
       work-list links, references, and statistics storage
     - Retained layouts preserve the crate boundary. Rust selects publication,
       cleanup, cursor, and statistics transitions over those fields.
     - lifecycle, mayday, timer, rebind and release, failure matrix, rollback,
       four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Rescuer allocation, kthread creation, affinity, and diagnostics
     - C worker allocation, task allocation, worker identity, task and
       workqueue links, CPU masks, affine binding, wakeup, and log primitives
     - Retained allocation, task, and topology primitives establish the task
       and mask. Rust owns admission, rollback, publication order, mask choice,
       bind order, and the first wakeup.
     - lifecycle, entry and progress failures, rollback, four workers, and
       disassembly.
   * - Mayday delivery, pool scanning, and work selection
     - C list, reference, work-list, and accounting operations; Rust entry
       state machines for mayday, timer, and assignment
     - Retained lists and references store queue membership. Rust owns dedup,
       wake, lock order, timer scanning, cursor selection, traversal bounds,
       work eligibility, batch policy, and requeue decisions.
     - mayday, timer, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, and PREEMPT_RT lockdep.
   * - Locks, timer, kthread state, attach, execution, and final release
     - C raw locks, timer operations, task state, worker flags, scheduler,
       attach and detach, scheduled-work execution, pool kicking, and
       reference release
     - Retained primitives preserve IRQ and scheduler contracts. Rust owns
       every lock order, wake and stop order, task state, worker flag, attach
       and detach order, execution loop, batch exit, and final reference
       release.
     - lifecycle, timer, rebind and release, failure matrix, rollback, four
       workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Rescuer entry and lifecycle state machines
     - Rust direct entry implementations over retained layouts, allocation,
       kthread, affinity, lock, list, reference, timer, and execution
       primitives
     - Rust owns all seven entry state machines, error paths, rollback paths,
       publication ordering, final clearing, and KUnit-visible observation.
     - all entries, failure matrix, rollback, four workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Direct symbols, configuration, 62 helpers, and KUnit controls
     - Rust entry module, C declarations, metadata, complete fallback bodies,
       eight C test controls, seven Rust observers, and KUnit object
     - Rust directly defines all seven entries. C retains complete fallback
       and C-only implementations, 62 helpers, and eight KUnit controls. All
       seven entries remain unexported.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, and KUnit isolation.

Risk: A creation defect can leak a worker or task or publish before affinity
and wake setup. A mayday defect can enqueue a duplicate reference or miss a
wake. A scan or selection defect can skip work, corrupt the cursor, or exceed
the batch policy. A kthread defect can mix attach and lock order, clear worker
identity early, park an unstoppable task, or release an attached pool. A
rebind defect can unbind an attached rescuer. A test-control defect can
observe unrelated task callers.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all seven entries, the 62
helpers and eight KUnit controls are the complete new C boundary, all seven
entries remain unexported, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native IRQ domain state
-----------------------

:doc:`native-wave7-irq-domain-state` directly defines
``irq_domain_instantiate()``, ``irq_domain_remove()``,
``irq_domain_update_bus_token()``, ``irq_domain_create_simple()``,
``irq_domain_create_legacy()``, ``irq_find_matching_fwspec()``,
``irq_set_default_domain()``, and ``irq_get_default_domain()``.

Rust owns validation, name selection, allocation and reference rollback,
root-lock setup, hierarchy linking, generic-chip setup, initializer cleanup,
publication, descriptor and terminal association policy, removal, bus-token
updates, lookup priority, default-domain policy, and final release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ-domain, firmware-node, ops, info, and fwspec layouts
     - C domain and firmware-node fields, callback tables, mapping storage,
       and input metadata
     - Retained layouts preserve the crate boundary. Rust owns validation,
       publication, hierarchy, removal, lookup, and default-domain
       transitions over the reviewed fields.
     - lifecycle, simple and legacy creation, lookup, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Allocation, name resolution, and reference ownership
     - C node-aware allocation, domain-name selection and formatting,
       firmware-node get and put, initialized marking, and raw release
     - Retained allocation and reference operations establish storage
       ownership. Rust owns selection order, failure cleanup, publication,
       and terminal release.
     - lifecycle failure and retry, creation, bus-token update, removal, four
       workers, and disassembly.
   * - Global mutex, list, radix-tree, debug output, and diagnostics
     - C mutex, list operations, radix-tree emptiness warning, debugfs
       operations, and diagnostic logging
     - Retained primitives preserve list and debugfs serialization. Rust owns
       every lock order, publish and removal order, diagnostic position, and
       default-domain clearing.
     - lifecycle, update, lookup and default selection, entry and progress
       failures, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Generic chips, initializers, descriptors, and association
     - C generic-chip allocation and removal, initializer and exit callbacks,
       descriptor allocation, hierarchy checking, and range association
     - Retained operations change retained chip and descriptor state. Rust
       owns operation timing, rollback, terminal association policy, callback
       selection, and result conversion.
     - initializer rollback, simple and legacy association, failure matrix,
       four workers, and diagnostic configurations.
   * - Lookup callbacks, fwnode comparison, and default-domain storage
     - C select and match dispatch, pointer comparison, domain fields, and
       default-domain storage
     - Retained callbacks and storage preserve the callback and pointer ABI.
       Rust owns callback priority, traversal, token policy, and default
       stores.
     - lookup and default selection, callback observation, failure matrix,
       rollback, four workers, and object audits.
   * - Direct symbols, configuration, 72 helpers, and KUnit controls
     - Rust entry module, C declarations, export metadata, fallback bodies,
       four C test controls, seven Rust observers, and KUnit object
     - Rust directly defines all eight entries. C retains complete fallback
       and C-only implementations, exactly 72 helpers, and four controls. All
       eight entries preserve their GPL exports.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk: A validation defect can accept incompatible mapping limits. A name or
reference defect can leak storage or free it too early. A publication defect
can expose a domain before initializer, parent, or generic-chip completion.
A rollback defect can leave a fwnode, name, chip, or domain allocated after
failure. A removal defect can free the domain before observation or clear
another default domain. A lookup defect can choose the wrong callback
priority or token.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eight entries, the 72
helpers and four KUnit controls are the complete new C boundary, all eight
entries preserve GPL exports, Fallback and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native IRQ affinity state
-------------------------

:doc:`native-wave7-irq-affinity-state` directly defines
``irq_can_set_affinity()``, ``irq_can_set_affinity_usr()``,
``irq_do_set_affinity()``, ``irq_affinity_schedule_notify_work()``,
``irq_set_affinity_locked()``, ``irq_update_affinity_desc()``,
``irq_set_affinity()``, ``irq_force_affinity()``,
``__irq_apply_affinity_hint()``, ``irq_set_affinity_notifier()``,
``irq_setup_affinity()``, and ``irq_set_vcpu_affinity()``.

Rust owns affinity admission, CPU filtering, irqchip selection and result
handling, pending migration, activation deferral, hint publication, notifier
creation and release, descriptor updates, automatic setup, and vCPU callback
selection.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ descriptor, data, chip, action, cpumask, workqueue, kref, and
       notifier layouts
     - C embedded state fields, chip callback pointers, pending mask and
       hint storage, actions, notifier work, and callback ABI
     - Retained layouts preserve the crate and callback boundary. Rust reads
       reviewed state and owns admission, programming, migration,
       publication, selection, and release decisions.
     - admission, chip responses, hints, vCPU selection, notifier lifecycle,
       setup, update rollback, four workers, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - IRQ lookup, state transitions, mask storage, and chip queries
     - C descriptor lookup, data and descriptor relations, state reads and
       writes, chip capability and flag queries, and mask copies
     - Retained accessors project reviewed fields. Rust owns every state
       decision, callback choice, copy condition, result conversion, and
       rollback path.
     - admission, chip response and pending matrix, update rollback, setup,
       four workers, and object audits.
   * - CPU masks, housekeeping, NUMA, and scratch-mask storage
     - C online, default, housekeeping, node, temporary, and setup masks plus
       mask intersection, copy, and emptiness operations
     - Retained mask storage preserves global and per-CPU state ownership.
       Rust owns filtering order, empty-mask policy, node narrowing, and
       setup serialization.
     - chip response matrix, setup, NUMA setup, entry and progress failures,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Raw descriptor locks, domain activation, and thread notification
     - C bus and descriptor locking, lock release, assertion, context
       validation, domain activation, domain deactivation, effective-mask
       warning, and thread notification
     - Retained primitives enforce the C lock and callback contracts. Rust
       owns every acquisition, release, nested-call, activation rollback,
       diagnostic, and wake decision.
     - public setters, locked update, update rollback, setup concurrency,
       hints, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Notifier initialization, publication, scheduling, and release
     - C notifier fields, kref initialization and release, work
       initialization and scheduling, cancellation, and descriptor storage
     - Retained operations preserve the notifier callback ABI and reference
       accounting primitives. Rust owns replacement order, reference
       acquisition, cancellation, cleanup, and final publication.
     - hint and notifier lifecycle, callback observation, entry and progress
       failures, four workers, and diagnostic configurations.
   * - Direct symbols, configuration, 57 helpers, and KUnit controls
     - Rust entry module, C declarations, export metadata, complete fallback
       bodies, three C test controls, seven Rust observers, and KUnit object
     - Rust directly defines all twelve entries. C retains complete fallback
       and C-only implementations, exactly 57 helpers, and three controls.
       Six entries preserve GPL exports and six remain internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk: An admission defect can reject a valid explicit per-CPU change or permit
a managed user-space change. A mask defect can program an offline CPU, ignore
housekeeping isolation, use the wrong forced mask, or narrow automatic
affinity outside the CPU node. An irqchip result defect can copy a rejected
mask, skip effective-affinity validation, or fail to notify an IRQ thread.
A pending defect can lose a migration request or overwrite a pending mask.
An activation defect can program an inactive IRQ or fail to restore its
activation state after a descriptor update. A notifier defect can publish
before initialization, leak a work reference, release a live notifier, or
miss synchronous cancellation. A lock-order defect can retain a descriptor
lock across a nested public call, the setup lock, or final notifier cleanup.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all twelve entries, the 57
helpers and three KUnit controls are the complete new C boundary, six entries
preserve GPL exports and six remain internal, Fallback and C-only retain
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native IRQ thread state
-----------------------

:doc:`native-wave7-irq-thread-state` directly defines
``irq_wake_thread()``, ``irq_thread()``, ``irq_wait_for_interrupt()``,
``irq_thread_check_affinity()``, ``irq_thread_fn()``,
``irq_forced_thread_fn()``, ``irq_finalize_oneshot()``,
``irq_wake_secondary()``, ``irq_thread_set_ready()``,
``wake_threads_waitq()``, ``wake_up_and_wait_for_irq_thread_ready()``,
``irq_setup_forced_threading()``, ``setup_irq_thread()``,
``irq_thread_dtor()``, and ``irq_stop_thread()``.

Rust owns action selection, dispatch, forced setup, secondary publication,
thread creation and binding, deferred affinity reconciliation, readiness,
wake and stop draining, forced context, oneshot completion, active-count
release, abnormal exit recovery, and final stop.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ descriptor, IRQ data, action, thread, waitqueue, thread-mask, and
       task-work layouts
     - C embedded state fields, list links, callback pointers, waitqueues,
       thread masks, task references, and embedded task-work storage
     - Retained layouts preserve the crate and callback boundary. Rust reads
       reviewed state and owns selection, publication, ordering, completion,
       recovery, and release decisions.
     - oneshot, forced, concurrency, all-entry observation, entry and progress
       failures, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Action flags, handlers, device identifiers, and descriptor state
     - C action flag tests and updates, callback presence and role queries,
       device identifiers, descriptor relation, state queries, and counter
       operations
     - Retained accessors project reviewed fields. Rust owns every transition
       condition, role decision, callback choice, result conversion, and
       rollback path.
     - oneshot, forced setup, public wake, secondary dispatch, all-entry
       observation, failure matrices, and object audits.
   * - Thread creation, references, binding, scheduling, and stop
     - C kthread creation, task-reference acquisition and release, CPU binding,
       FIFO policy selection, task wake, stop-and-put, and exit-work wait
     - Retained operations preserve the task lifetime and scheduler contract.
       Rust owns creation ordering, error propagation, reference publication,
       binding order, deferred retry, and final wait.
     - thread setup, readiness, stop, abnormal exit, concurrency, four workers,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Descriptor locks, chip bus locks, oneshot masks, and active counters
     - C raw descriptor lock variants, chip bus lock and synchronization,
       oneshot mask reads and writes, active and wake counters, progress,
       disabled and masked queries, wake, and unmask
     - Retained primitives enforce lock order and mask ownership. Rust owns
       retry, preservation, decrement-and-wake, final unmask, and completion
       order.
     - oneshot completion, abnormal exit, public wake, active release,
       progress failures, concurrency, four workers, and diagnostic configs.
   * - Callback invocation, task work, current context, and diagnostics
     - C thread callback invocation, bottom-half and local-IRQ control,
       kthread stop query, current-state transitions, scheduling, current task
       flags, task-work operations, affinity reconciliation, and report
       callbacks
     - Retained primitives preserve callback and task context contracts. Rust
       owns invocation order, context brackets, task-work lifetime, exit
       recovery, and diagnostic decisions.
     - forced execution, abnormal exit, task-work observation, public wake,
       entry and progress failures, four workers, and diagnostic configurations.
   * - Direct symbols, configuration, 77 helpers, and KUnit controls
     - Rust entry module, C declarations, export metadata, complete fallback
       bodies, four C test controls, seven Rust observers, and the KUnit object
     - Rust directly defines all fifteen entries. C retains complete fallback
       and C-only implementations, exactly 77 helpers, and four controls. One
       entry preserves GPL export and fourteen remain internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit isolation.

Risk: A wake defect can skip or select the wrong action, scan past the first
match, or wake an IRQ thread without a valid active count. A setup defect can
lose a task reference, bind in the wrong order, publish a secondary action
early, or clear a deferred affinity retry. A wait defect can lose a final
stop-time run or return in the wrong task state. A oneshot defect can clear
another action mask, retry while a hard handler runs, or unmask a live mask.
A forced-context defect can leak interrupts or bottom-half state. An
abnormal-exit defect can suppress cleanup, retain an active count, or clear
exit-work early. A lock-order defect can retain the descriptor lock across
scheduling, callback, or task-work work.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fifteen entries, the 77
helpers and four KUnit controls are the complete new C boundary, one entry
preserves a GPL export and fourteen remain internal, Fallback and C-only keep
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native clock-event state
------------------------

:doc:`native-wave7-clockevent-state` directly defines
``clockevent_delta2ns()``, ``clockevents_unbind_device()``,
``clockevents_register_device()``, ``clockevents_config_and_register()``,
``clockevents_switch_state()``, ``clockevents_shutdown()``,
``clockevents_tick_resume()``, ``clockevents_program_event()``,
``__clockevents_try_unbind()``, ``__clockevents_unbind()``,
``clockevents_unbind()``, ``__clockevents_update_freq()``,
``clockevents_update_freq()``, ``clockevents_handle_noop()``,
``__clockevents_exchange_device()``, ``clockevents_exchange_device()``,
``clockevents_suspend()``, ``clockevents_resume()``, and
``tick_offline_cpu()``.

Rust owns latch conversion, callback validation, state commit, scale repair,
shutdown and resume ordering, expiry validation, event programming, retry
limits, registration and replacement selection, unbind decisions, frequency
reconfiguration, device exchange, module-reference release, suspend and
resume traversal, and CPU offline removal.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clock-event device and unbind layouts
     - C embedded state, conversion fields, expiry fields, callback pointers,
       list links, CPU masks, and shared ``ce_unbind`` storage
     - Retained layouts preserve the crate and callback boundary. Rust reads
       reviewed state and owns every transition, selection, ordering,
       publication, rollback, and release decision.
     - delta, state, programming, registration, replacement, and unbind
       cases, failure matrices, four workers, diagnostic builds, and object
       audits.
   * - Scale, delta, state, expiry, and counter access
     - C field reads and writes, multiplier repair, minimum and maximum
       deltas, retry increment, and state queries
     - Retained accessors project reviewed fields. Rust owns conversion,
       clamping, state validity, retry limits, and final field update order.
     - delta conversion, state transitions, programming retries, frequency
       updates, all-entry observation, and shared policy cases.
   * - Clock-event lists, raw locks, and callback invocation
     - C active and released lists, raw lock variants, state and suspend
       callbacks, next-event callbacks, and time conversions
     - Retained primitives preserve lock and callback contracts. Rust owns
       list selection, traversal, callback choice, result conversion, and
       publication order.
     - registration, replacement, exchange, suspend, resume, concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - CPU masks, hotplug, module references, and unbind trampoline
     - C CPU and cpumask queries, per-CPU tick device lookup, module reference
       operations, local IRQ control, and the SMP unbind trampoline
     - Retained operations preserve CPU lifetime and the module reference
       contract. Rust owns mask policy, offline removal, reference
       publication, and unbind result handling.
     - registration policies, unbind cases, CPU offline cases, four workers,
       diagnostic configurations, and external-module ABI probes.
   * - Diagnostics and rollback observation
     - C warning and log callbacks, active-target controls, fallback policy
       callbacks, and seven Rust observers
     - Retained diagnostics preserve expected kernel report formats. Rust
       owns diagnostic conditions, test-target scope, failure injection,
       rollback state, and success counters.
     - policy actions, all nineteen entry failures, progress rollback,
       focused KUnit isolation, and negative gate records.
   * - Direct symbols, configuration, 78 helpers, and KUnit controls
     - Rust entry module, package header, export metadata, complete fallback
       definitions, six global C controls, three shared policy controls, seven
       Rust observers, and the KUnit object
     - Rust directly defines all nineteen entries. C retains complete
       fallback and C-only implementations, exactly 78 helpers, and the test
       controls. Four entries preserve GPL exports and fifteen remain
       internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk: A conversion defect can overflow the shift, repair the wrong scale, or
clamp an invalid delta. A state defect can accept an unsupported callback or
commit a rejected transition. A programming defect can corrupt an expiry, skip
an hrtimer or coupled callback, lose a forced retry, or return success before
the callback accepts the request. A registration or replacement defect can
publish with the wrong mask, leak or release the wrong module reference, invoke
tick core early, or remove the wrong device. An unbind or exchange defect can
drop the raw lock, replace an attached device, store a result after unlock, or
release an old reference early.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all nineteen entries, the 78
helpers and documented KUnit controls are the complete new C boundary, four
GPL exports and fifteen internal entries are preserved, Fallback and C-only
keep complete implementations, and the symbol, disassembly, ABI, focused,
adjacent, diagnostic, documentation, and Production-boot gates pass.

Native timekeeping write state
------------------------------

:doc:`native-wave7-timekeeping-write-state` directly defines
``do_settimeofday64()``, ``__timekeeping_inject_offset()``,
``timekeeping_inject_offset()``, ``timekeeping_warp_clock()``,
``__timekeeping_set_tai_offset()``, ``tk_set_xtime()``,
``tk_xtime_add()``, ``tk_set_wall_to_mono()``,
``tk_update_sleep_time()``, ``timekeeping_forward_now()``,
``timekeeping_restore_shadow()``,
``timekeeping_update_from_shadow()``,
``__timekeeping_inject_sleeptime()``, and
``timekeeping_inject_sleeptime64()``.

The package requires ``PM_SLEEP`` and ``RTC_HCTOSYS`` because the original
RTC sleep wrapper exists only when those configuration gates are active.
Rust owns validation, forward progression, shadow mutation and restoration,
complete publication, lock lifetime, sequence order, derived offset
consistency, sleep accounting, rollback, and post-unlock timer notification.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Timekeeper, shadow, read-base, and auxiliary layouts
     - C embedded state, conversion fields, offset fields, sequence storage,
       and shared ``tk_data``
     - Retained layouts preserve the crate, binding, and readout boundary.
       Rust reads reviewed state and owns every transition, publication, and
       rollback decision.
     - assignment, offset, sleep, forward, shadow, publication, failure
       matrices, and object audits.
   * - Raw locks, seqcount, clocksource, and scalar conversion
     - C raw lock set, sequence operations, clocksource reads and deltas, and
       normalized timespec and scalar conversions
     - Retained primitives preserve lock and conversion contracts. Rust owns
       lock lifetime, progress bounds, sequence open-close order, and
       publication.
     - concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, forward, ordering
       traces, and all-entry observation.
   * - NTP, visibility, fast, paravirtual, and auxiliary updates
     - C NTP transitions, VDSO, pvclock, fast monotonic and raw, and
       auxiliary-clock callbacks
     - Retained callbacks preserve their ABI and configuration guards. Rust
       owns callback selection, base calculation, and invocation order.
     - state primitives, forward and update, auxiliary-clock case, diagnostic
       builds, and external-module ABI probes.
   * - Timer, audit, randomness, sleep, and timezone operations
     - C wall and boot timer notifications, audit and randomness callbacks,
       sleep accounting, warnings, timezone access, and suspend state
     - Retained callbacks preserve notification and diagnostic behavior. Rust
       owns when they run and their order relative to unlock.
     - assignment, offset, sleep, warp, ordering traces, rollback, all
       fourteen entry failures, and final startup.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning and logging callbacks, three global C controls, and sixteen
       Rust observers
     - Retained controls preserve target scope and report formats. Rust owns
       instrumentation points, failure stages, rollback, counters, and
       traces.
     - focused isolation, commit rollback, four workers, all-entry
       observation, and negative gate records.
   * - Direct symbols, configuration, 32 helpers, and KUnit controls
     - Rust entry module, package headers, export metadata, complete fallback
       definitions, three C controls, sixteen Rust observers, and the KUnit
       object
     - Rust directly defines all fourteen entries. C retains complete
       fallback and C-only implementations, exactly 32 helpers, and the
       documented controls. One entry preserves its ordinary export and
       thirteen remain internal.
     - eight builds, object and helper audits, export checks, proprietary and
       internal module probes, disassembly, focused tests, adjacent tests, and
       KUnit isolation.

Risk: A validation defect can accept an overflowing timespec, regress
monotonic time, or accept a negative auxiliary time. A lock or sequence
defect can expose a torn layout or mutate live state before serialization. An
offset defect can desynchronize real, TAI, coarse, or boot projections. A
progression defect can exceed clocksource bounds or break normalization. A
publication or rollback defect can invoke callbacks in the wrong order, notify
timers before unlock, retain a rejected shadow change, or leave an odd
sequence. A sleep defect can accept a non-strict interval or omit a wall and
boot notification.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all fourteen entries, the 32
helpers and documented KUnit controls are the complete new C boundary, one
ordinary export and thirteen internal entries are preserved, the
``PM_SLEEP`` and ``RTC_HCTOSYS`` gate is intact, Fallback and C-only keep
complete implementations, and the symbol, disassembly, ABI, focused,
adjacent, diagnostic, documentation, and Production-boot gates pass.

Native POSIX timer clock state
------------------------------

:doc:`native-wave7-posix-timer-clock-state` directly defines
``clockid_to_kclock()``, ``common_timer_create()``,
``posix_timer_fn()``, ``posix_timer_queue_signal()``,
``__posixtimer_deliver_signal()``, ``posixtimer_deliver_signal()``,
``common_hrtimer_rearm()``, ``common_hrtimer_remaining()``,
``common_hrtimer_forward()``, ``common_timer_get()``,
``common_hrtimer_arm()``, ``common_hrtimer_try_to_cancel()``,
``common_timer_wait_running()``, ``timer_wait_running()``,
``posix_timer_set_common()``, ``common_timer_set()``, and
``common_timer_del()``.

Rust owns clock selection, clock-ID encoding and table bounds, shared timer
creation, expiry callback dispatch, relative realtime migration, cancellation
retry, remaining and periodic-forward calculation, overrun accounting,
signal queue publication, delivery sequence checks, periodic rearming,
rollback, and final timer state transitions.
All seventeen direct entries remain internal.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clock table, dynamic clock, and CPU clock
     - C immutable clock table, clock-ID encoding, dynamic clock, CPU clock,
       and selected clock callbacks
     - Retained clock descriptors and callback ABIs preserve the immutable
       table boundary. Rust owns classification, bounds checks, callback
       dispatch, migration, retry, and publication.
     - clock selection, create and migration, remaining and forward, arm,
       cancellation and wait, ordering traces, and object audits.
   * - Timer, hrtimer, signal, and scalar layouts
     - C ``struct k_itimer`` access, hrtimer and sigqueue conversion,
       timespec conversion, time-namespace conversion, and hrtimer expiry or
       remaining adjustment
     - Retained layouts and conversions preserve the generated binding and
       signal-object boundary. Rust owns validation, field update order,
       overrun accounting, and final state transitions.
     - get and set round trips, signal sequence checks, failure rollback,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and all-entry observation.
   * - Timer locks and delivery lock order
     - C timer lock assertion, IRQ-safe lock and unlock, sighand unlock and
       relock, hrtimer setup and start, try-cancel, wait-running, and timer
       reference release
     - Retained primitives preserve lock ownership, IRQ state, signal
       reference ownership, and hrtimer lifetime. Rust owns invocation order
       and publication boundaries.
     - four-worker replacement, expiry and queue traces, delivery and
       rollback, PREEMPT_RT lockdep, and startup.
   * - Signal queue and diagnostic callbacks
     - C signal queue publication, invalid-timer warning, and
       non-requeue warning
     - Retained callbacks preserve signal allocation, task wakeup, and
       diagnostic formats. Rust owns validity checks, status selection,
       retry, no-send behavior, and completion order.
     - invalid queue, expiry, queue and delivery, all seventeen entry
       failures, progress rollback, and final startup.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning callbacks, twelve global C controls, and nine Rust observers
     - Retained controls preserve focused target selection and direct-clock
       inspection. Rust owns instrumentation points, failure stages,
       rollback, counters, traces, and all-entry observation.
     - focused isolation, commit rollback, four workers, trace ordering,
       all-entry observation, and negative gate records.
   * - Direct symbols, configuration, 34 helpers, and KUnit controls
     - Rust entry module, package header, complete fallback definitions,
       twelve C controls, nine Rust observers, and the KUnit object
     - Rust directly defines all seventeen unexported entries. C retains
       complete fallback and C-only implementations, exactly 34 narrow
       helpers, and the documented controls.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk: A selection defect can confuse dynamic and CPU clocks or index outside
the retained table. A migration or cancellation defect can retain the wrong
clock callback or return the wrong retry result. A delivery defect can queue
an invalid timer, reuse a signal sequence, publish a stale overrun, or omit
periodic rearming. A lock defect can call a signal path under the wrong lock
or release a timer reference early. A get or set defect can lose the old
specification, skip time-namespace conversion, or leave a failed replacement
armed. A rollback defect can retain a new interval or overrun or report
completion after failure.

Exit condition: Remove a row when Rust can own the clock table, timer or
hrtimer layout, lock, signal callback, allocation, or primitive without an
opaque projection or unguarded shared access. This package exits only when
Native and Production directly define all seventeen entries, all seventeen
entries remain unexported, the 34 helpers and documented KUnit controls are
the complete new C boundary, Fallback and C-only keep complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native scheduler PELT state
---------------------------

:doc:`native-wave7-sched-pelt-state` directly defines
``__update_load_avg_blocked_se()``, ``__update_load_avg_se()``,
``__update_load_avg_cfs_rq()``, ``update_rt_rq_load_avg()``,
``update_dl_rq_load_avg()``, ``update_irq_load_avg()``,
``update_other_load_avgs()``, ``init_entity_runnable_average()``, and
``post_init_entity_util_avg()``.

Rust owns decay and coefficient application, timestamp handling, period
accumulation, load, runnable, and utilization sums and averages, RT and
deadline class updates, IRQ ordering, aggregate propagation, entity
initialization, utilization extrapolation, failure rollback, and completion
ordering.
All nine active entries remain internal.
The separate conditional ``update_hw_load_avg()`` implementation and helper
remain isolated under ``CONFIG_SCHED_HW_PRESSURE`` and outside the
nine-entry gate record.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scheduler layouts, weights, features, and capacity
     - C scheduler-entity, fair-runqueue, runqueue, and average layouts,
       weight and runnable-weight conversions, entity identity,
       scheduler-feature query, and architecture capacity and frequency
       scaling
     - Retained layouts and primitive conversions preserve the generated
       binding and architecture boundary. Rust owns decay, sums, period
       accumulation, average division, initialization, and propagation
       decisions.
     - decay, boundary and period updates, init and post-init, diagnostic
       builds, four workers, and object audits.
   * - Clocks, class relations, and IRQ scaling
     - C PELT, task, and runqueue clocks, fair and RT/deadline class
       relations, task entity and fair-runqueue projection, hardware
       pressure value, and IRQ frequency and capacity scaling
     - Retained clocks and queries preserve scheduler time, class selection,
       task lifetime, and architecture scaling. Rust owns timestamp
       adjustment, interval sequencing, class plans, and aggregate ordering.
     - boundary updates, IRQ sequencing, aggregate ordering, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and all-entry observation.
   * - Trace callbacks and runqueue-lock assertions
     - C entity, fair, RT, deadline, hardware-pressure, and IRQ trace
       callbacks and runqueue-lock assertion
     - Retained callbacks preserve tracepoint and lock-dependency ABIs. Rust
       owns callback selection, commit-before-trace order, nonzero-result
       gating, and aggregate assertion placement.
     - stage and period traces, aggregate rollback, PREEMPT_RT lockdep, and
       final startup.
   * - Conditional hardware-pressure layout and helper
     - Separate C hardware-pressure average projection guarded by
       ``CONFIG_SCHED_HW_PRESSURE``
     - Hardware-pressure configurations are architecture-dependent and
       absent from the validated x86 classes. The conditional helper remains
       isolated from the 32-helper main boundary.
     - conditional header audit, all-eight object audit, and zero hardware
       symbols in every validated class.
   * - Diagnostics, failure injection, and KUnit observation
     - C decay-coefficient control, static KUnit harness, and ten Rust
       observers
     - Retained controls preserve expected coefficient input and focused
       scheduling observation. Rust owns failure stages, rollback, counters,
       completion traces, and all-entry observation.
     - focused isolation, direct rollback, ten-entry failure matrix, stage
       order, four workers, and negative gate records.
   * - Direct symbols, configuration, 32 helpers, and KUnit controls
     - Rust entry module, main and conditional package headers, complete
       fallback definitions, one C KUnit control, ten Rust observers, and the
       KUnit object
     - Rust directly defines all nine active unexported entries. C retains
       complete fallback and C-only implementations, exactly 32 active narrow
       helpers, and the documented controls.
     - eight builds, strict frame-limit builds, object and helper audits,
       export checks, external-module probes, disassembly, focused tests,
       adjacent tests, and KUnit isolation.

Risk: A decay defect can use the wrong coefficient, skip a whole-period
shift, or return a nonzero result beyond the supported range. A period defect
can drop residual time, mix load and runnable weights, omit the utilization
shift, or advance a rejected timestamp. A class defect can read the wrong
identity, running relation, or clock. An aggregate defect can commit one
class before a later plan fails. An initialization defect can preserve old
group state or skip scaled task load. A post-initialization defect can exceed
capacity or publish only one of the paired averages.

Exit condition: Remove a row when Rust can own the named layout, clock,
architecture scaling, trace callback, or lock primitive without an opaque
projection or unguarded shared access. This package exits only when Native
and Production directly define all nine active entries, all nine remain
unexported, the 32 active helpers and documented KUnit controls are the
complete new C boundary, the conditional hardware-pressure path remains
isolated, Fallback and C-only keep complete implementations, and the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, and
Production-boot gates pass.

Native scheduler idle state
---------------------------

:doc:`native-wave7-sched-idle-state` directly defines
``sched_idle_set_state()``, ``cpu_idle_poll_ctrl()``,
``call_cpuidle_s2idle()``, ``call_cpuidle()``,
``idle_call_stop_or_retain_tick()``, ``cpuidle_idle_call()``, ``do_idle()``,
``cpu_in_idle()``, ``idle_inject_timer_fn()``, ``play_idle_precise()``,
``cpu_startup_entry()``, ``select_task_rq_idle()``, ``balance_idle()``,
``wakeup_preempt_idle()``, ``put_prev_task_idle()``,
``set_next_task_idle()``, ``pick_task_idle()``, ``dequeue_task_idle()``,
``task_tick_idle()``, ``switching_to_idle()``, ``prio_changed_idle()``, and
``update_curr_idle()``.

Rust owns idle selection, cpuidle decision order, polling control, tick
policy, entry and exit sequencing, CPU startup, idle-injection lifetime,
execution accounting, callback ordering, failure rollback, and completion
order.
The 21 internal entries remain unexported.
``play_idle_precise()`` preserves its original GPL module export through the
retained C export directive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Physical idle instructions and instrumentation
     - C ``cpu_idle_poll()``, ``default_idle_call()``, arch idle hooks, trace
       points, and instrumentation bounds
     - Retained ``__cpuidle`` functions preserve no-instrumentation physical
       entry, polling spin behavior, architecture idle instructions, and
       trace ABI. Rust owns selection and callback order.
     - polling control, cpuidle plans, direct entries, diagnostic builds,
       final startup, and disassembly.
   * - Cpuidle, tick, hotplug, RCU, and livepatch callbacks
     - C cpuidle and governor calls, tick and NOHZ transitions, hotplug
       online, dead, and idle state, RCU and deferred-wakeup hooks, SMP-call
       flush, livepatch, IRQ, and preemption primitives
     - Retained callbacks preserve framework ownership, interrupt and
       preemption state, hotplug protocol, and callback ABIs. Rust owns
       decision branches, tick policy, entry and exit order, and rollback.
     - cpuidle, tick, direct rollback, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, four workers, and final startup.
   * - Task, runqueue, timer, and scheduler primitives
     - C task, runqueue, entity, cpuidle, and timer layouts, task flags, CPU
       relation, clocks, timer setup, locks, scheduler statistics, SCX,
       deadline servers, reschedule, scheduler completion, and scheduler
       idle entry
     - Retained layouts and primitives preserve generated bindings, lock
       order, timer storage, and scheduler-class ABI. Rust owns idle state
       checks, injection lifetime, execution updates, callback order, and
       final transitions.
     - idle injection, bounded-idle validation, direct entries, callback
       order, four workers, KASAN Native, PREEMPT_RT lockdep, and object
       audits.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning, fatal invariant, bad-dequeue report and stack dump, static
       KUnit harness, and eleven Rust observers
     - Retained diagnostics preserve warning, fatal, printk, and stack ABIs.
       Rust owns failure stages, armed-target consumption, rollback, counters,
       completion order, and all-entry observation.
     - direct rollback, 22-entry failure matrix, stage order, four workers,
       and negative gate records.
   * - Direct symbols, configuration, 68 helpers, and KUnit isolation
     - Rust entry module, package header, complete fallback definitions,
       eleven Rust observers, one GPL export directive, and the KUnit object
     - Rust directly defines all 22 entries. C retains complete fallback and
       C-only implementations, exactly 68 narrow helpers, and the documented
       KUnit isolation.
     - eight builds, strict frame-limit builds, object and helper audits,
       export checks, external-module probes, disassembly, focused tests,
       adjacent tests, and KUnit isolation.

Risk: A cpuidle decision defect can read incomplete early-boot state, skip a
pending reschedule, invert tick policy, or misorder suspend-to-idle and
forced-latency fallbacks. An idle entry defect can leave polling or IRQs
inconsistent, omit an architecture or RCU callback, lose tick state, or skip
post-schedule livepatch work. A polling-control defect can use the wrong
increment or skip underflow detection. A stack-timer defect can publish
completion before rescheduling or omit a restart decision. A bounded-idle
defect can accept invalid caller state, clear unrelated flags, leave the
deepest-state override active, or reenable preemption before folding pending
work. A scheduler-class defect can duplicate SCX entry, invert SCX
notification, account a nonpositive interval, or skip deadline-server work.

Exit condition: Remove a row when Rust can own the named physical instruction,
layout, framework callback, lock, timer, scheduler primitive, or diagnostic
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all 22 entries, the 21
internal entries remain unexported, ``play_idle_precise()`` retains its GPL
class, the 68 active helpers and documented KUnit isolation are the complete
new C boundary, Fallback, non-direct KASAN, and C-only keep complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, and Production-boot gates pass.

Native scheduler deadline bandwidth state
-----------------------------------------

:doc:`native-wave7-sched-dl-bandwidth-state` directly defines
``dl_bw_visited()``, ``init_dl_bw()``,
``sched_dl_global_validate()``, ``init_dl_rq_bw_ratio()``,
``sched_dl_do_global()``, ``dl_cpuset_cpumask_can_shrink()``,
``dl_bw_manage()``, ``dl_bw_deactivate()``, ``dl_bw_alloc()``,
``dl_bw_free()``, ``replenish_dl_new_period()``,
``setup_new_dl_entity()``, ``dl_entity_overflow()``,
``replenish_dl_entity()``, ``update_dl_revised_wakeup()``,
``update_dl_entity()``, ``dl_next_period()``, ``start_dl_timer()``,
``dl_check_constrained_dl()``, ``dl_runtime_exceeded()``,
``task_contending()``, ``task_non_contending()``,
``enqueue_dl_entity()``, ``dequeue_dl_entity()``,
``enqueue_task_dl()``, ``dequeue_task_dl()``, ``task_tick_dl()``,
``update_curr_dl_se()``, and ``update_curr_dl()``.

Rust owns root-domain validation and publication, admission and deactivation,
cpuset shrink checks, CBS replenishment, revised wakeup, deferred-server state,
constrained throttling, contention transitions, deadline-tree ordering,
execution accounting, throttle recovery, failure rollback, and completion
order.
All 29 entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scheduler, task, entity, and runqueue layouts
     - C task, runqueue, root-domain, deadline-entity, deadline-runqueue, and
       bandwidth layouts plus generated bindings
     - Retained layouts preserve the shared scheduler ABI and generated Rust
       bindings. Rust owns state-machine decisions and publication order.
     - root bandwidth, cpuset, hotplug, replenishment, task transition,
       diagnostic, four-worker, and object audits.
   * - Locks, RCU, bandwidth arithmetic, and capacity scaling
     - C raw bandwidth locks, scheduler RCU, root reservation arithmetic,
       ratio operations, CPU capacity and scaling, root-domain lookup, and
       bandwidth request constants
     - Retained primitives preserve interrupt state, scheduler RCU, wrap-safe
       bandwidth arithmetic, architecture capacity, and root-domain
       accounting. Rust owns validation, overflow, allocation, deactivation,
       and cpuset decisions.
     - cpuset and hotplug plans, Scheduler RCU validation, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and final startup.
   * - Timers and task references
     - C hrtimer queries, cancellation, startup, wall-clock conversion, task
       references, and runqueue clocks
     - Retained primitives preserve ktime conversion, hard timer modes,
       callback reference balance, and locked runqueue time. Rust owns expiry
       checks, deferred activation, reference acquisition, and recovery.
     - replenishment plan, timer start, constrained throttle, direct rollback,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, four workers, and disassembly.
   * - Trees, statistics, tracepoints, and scheduler callbacks
     - C deadline and pushable trees, scheduler statistics, trace callbacks,
       reschedule request, RT accounting, and tree helpers
     - Retained operations preserve tree ABI, statistics side effects,
       tracepoint ABI, rescheduling, and shared RT bandwidth policy. Rust owns
       enqueue and dequeue ordering, throttle recovery, tree membership
       decisions, and trace placement.
     - enqueue and dequeue plans, real tasks, repeat and concurrent workers,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Diagnostics and task-state projections
     - C warning helpers, deferred printk callbacks, and task policy, priority,
       PID, state, CPU, affinity, current, blocked, migration, and entity
       projections
     - Retained diagnostics and queries preserve warning and printk ABI, task
       state access, and shared task layout. Rust owns invariant checks,
       boost and de-boost branches, contention decisions, and recovery paths.
     - direct rollback, 29-entry failure matrix, stage order, real deadline
       workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Complete fallback, helper boundary, and KUnit isolation
     - C complete fallback bodies, 95 narrow helpers, static KUnit harness,
       and 13 Rust KUnit observers
     - Rust directly defines all 29 entries with no module export. C retains
       complete fallback and C-only paths, exactly 95 helpers, and an isolated
       KUnit suite.
     - eight builds, strict frame-limit builds, object and helper audits,
       KUnit isolation, external-module probes, disassembly, focused tests,
       adjacent tests, and negative gate records.

Risk: A bandwidth defect can publish a limit before validation, skip a shared
root domain, use the wrong capacity or CPU count, or accept an overflow. A
replenishment defect can reset an armed reservation, advance a constrained
deadline incorrectly, zero runtime after a yield, or start a timer in the past.
A contention or enqueue defect can restore bandwidth twice, place a throttled
entity on the tree, start an inactive timer without a task reference, or retain
bandwidth after task exit. An accounting defect can scale a server, throttle a
special entity, omit overrun reporting, remove the wrong tree entry, or omit
rescheduling.

Exit condition: Remove a row when Rust can own the named layout, lock, RCU,
arithmetic, timer, tree, trace callback, task query, or diagnostic without an
opaque projection or unguarded shared access. This package exits only when
Native and Production directly define all 29 entries, all 29 remain unexported,
the 95 active helpers and documented KUnit isolation are the complete new C
boundary, Fallback, non-direct KASAN, and C-only keep complete implementations,
and the symbol, disassembly, ABI, focused, adjacent, diagnostic,
documentation, and startup gates pass.

Native scheduler NUMA balancing state
-------------------------------------

:doc:`native-wave7-sched-numa-balance-state` directly defines
``account_numa_enqueue()``, ``account_numa_dequeue()``,
``task_numa_group_id()``, ``should_numa_migrate_memory()``,
``task_numa_migrate()``, ``numa_migrate_preferred()``,
``task_numa_placement()``, ``task_numa_free()``, ``task_numa_fault()``,
``task_numa_work()``, ``init_numa_balancing()``, ``task_tick_numa()``, and
``update_scan_period()``.

Rust owns fault admission and accounting, NUMA-group lifetime, placement,
preferred-node migration, memory-promotion decisions, scan-period adaptation,
periodic VMA scanning, task lifecycle, failure rollback, and completion order.
Rust also directly defines the unexported adjacent policy entries
``rust_sched_numa_task_weight()`` and
``rust_sched_numa_group_weight()``.
All 13 production entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared scheduler, task, memory-map, VMA, and NUMA layouts
     - C task, address-space, VMA, runqueue, scheduler-domain, NUMA-group,
       statistics, environment, callback, and generated binding layouts
     - Retained layouts preserve the shared ABI and generated Rust bindings.
       Rust owns transitions, lifetime, publication order, and rollback.
     - fault, group, placement, migration, scan, four-worker, and object
       audits.
   * - Clock, topology, node, folio, and CPU-prefix state
     - C time conversion, node distance and online state, CPU masks, memory
       tiers, node zones, watermarks, folio access, and configured scheduler
       and NUMA bounds
     - Retained queries preserve rollover-safe time, topology, tiering, folio
       encoding, and allocator state. Rust owns windows, periods, promotion,
       scores, and migration choices.
     - scan-window, scan-period, promotion, placement, migration, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and startup.
   * - Locks, RCU, references, and allocation
     - C scheduler RCU, NUMA-group locks, references, group, fault, and
       VMA-state allocation, RCU release, and task references
     - Retained primitives preserve interrupt state, lock classes, RCU
       lifetime, zeroed storage, overflow, and reference balance. Rust owns
       acquisition, release, publication, and retry decisions.
     - group join and free, migration swap, direct rollback, failure matrix,
       four workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Scheduler statistics and CPU migration
     - C runqueue counters, scheduler statistics, capacity, idle and SMT
       state, migration reservations, scheduler domains, task migration, task
       swap, and current-task access
     - Retained operations preserve runqueue locking, topology, capacity,
       migration serialization, and scheduler-class state. Rust owns candidate
       scoring, stop rules, reservations, and result order.
     - accounting, classify and load, CPU choice, migration, concurrent
       workers, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Address-space scan, page table, VMA iterator, and callbacks
     - C scan fields, VMA links and NUMA state, iterators, page-table
       protection, scan-end calculation, task work, conditional rescheduling,
       and callback recovery
     - Retained MM primitives preserve address-space locks, iteration,
       page-table updates, callback ABI, and work lifetime. Rust owns budgets,
       skip order, retry, publication, and lifecycle state.
     - scan-window, scan-period, budget, real-worker, four-worker, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Diagnostics, traces, fallbacks, helpers, and KUnit isolation
     - C warnings, interrupt queries, trace callbacks, complete fallback
       bodies, 155 narrow helpers, the KUnit harness, and 19 Rust controls
     - Rust directly defines all 13 entries and both adjacent policies with
       no module export. C retains complete fallback and C-only paths, exactly
       155 helpers, and isolated KUnit controls.
     - eight builds, strict frame-limit builds, object and helper audits,
       KUnit isolation, external-module probes, disassembly, focused tests,
       adjacent tests, and negative gate records.

Risk: A fault defect can double-count a buffer, publish group state too early,
or use stale active-node state. A placement or migration defect can invert
group lock order, choose an unrunnable CPU, drop a task reference, or retain a
migration reservation. A promotion defect can admit a node without memory,
bypass a threshold, ignore tiering, or exchange the wrong CPU prefix. A scan
defect can lose forced retry, misorder publication, leak VMA state, or omit
runtime timestamp adjustment. A lifecycle defect can derive an incorrect
inherited period, queue duplicate work, leak fault storage, or leave a freed
task in a group.

Exit condition: Remove a row when Rust can own the named layout, clock,
topology query, memory state, lock, RCU section, reference, allocator,
scheduler statistic, migration primitive, MM primitive, callback, or
diagnostic without an opaque projection or unguarded shared access. This
package exits only when Native, KASAN Native, KCSAN, and Production directly
define all 13 entries, PREEMPT_RT directly defines all 13 no-NUMA fallbacks,
all 13 remain unexported, the 155 active helpers and documented KUnit
isolation form the complete new C boundary, Fallback, non-direct KASAN, and
C-only retain complete implementations, and the symbol, disassembly, ABI,
focused, adjacent, diagnostic, documentation, lint, and startup gates pass.

Native scheduler pressure stall information state
-------------------------------------------------

:doc:`native-wave7-sched-psi-state` directly defines ``psi_init()``,
``psi_task_change()``, ``psi_task_switch()``,
``psi_account_irqtime()``, ``psi_memstall_enter()``,
``psi_memstall_leave()``, ``psi_cgroup_alloc()``,
``psi_cgroup_free()``, ``cgroup_move_task()``,
``psi_cgroup_restart()``, ``psi_show()``,
``psi_trigger_create_rtpoll_worker()``, ``psi_trigger_create()``,
``psi_trigger_destroy()``, and ``psi_trigger_poll()``.

Rust owns PSI task classification, per-CPU sampling, weighted aggregation,
running averages, trigger windows, trigger admission and rate limiting,
trigger lifetime, RT polling, rollback, and completion order.
The two memory-stall entries preserve GPL exports.
The other 13 entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared PSI, scheduler, cgroup, task, work, timer, wait, trigger, and
       window layouts
     - C shared layouts, generated bindings, explicit numeric projections,
       and object sizes
     - Retained layouts preserve the PSI and scheduler ABI. Rust owns state
       classification, arithmetic, transition decisions, and publication
       order.
     - object audits, focused KUnit, four-worker runs, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and final startup.
   * - Seqcounts, PSI locks, and runqueue serialization
     - C per-CPU seqcounts, average and RT polling mutexes, runqueue locks,
       and interrupt flags
     - Retained primitives preserve interrupt state, lock classes, and
       serialized snapshots. Rust owns coherent read-retry, write ordering,
       group traversal, and mask publication.
     - switch and memstall tests, concurrent workers, KASAN Native, KCSAN,
       lockdep, and strict frame audits.
   * - Scheduler, clock, CPU, task, and cgroup queries
     - C clock conversion, CPU enumeration, static keys, task flags and
       groups, IRQ time, current CPU, and cgroup hierarchy queries
     - Retained queries preserve architecture time, static branches, and
       shared task and cgroup access. Rust owns periods, deltas, masks,
       parent walks, and admission.
     - classification, window, average, trigger, cgroup, memstall, and
       startup audits.
   * - Allocation, workqueues, timers, kthreads, waitqueues, and RCU
     - C group, per-CPU, and trigger allocation, delayed work, timers,
       kthread creation and stop, event waits, RCU publication, and callback
       recovery
     - Retained primitives preserve storage ownership, callback ABI, worker
       publication, timer cancellation, and deferred release. Rust owns
       allocation rollback, linking, counts, compensation, and final stop.
     - trigger lifecycle, destruction, concurrent workers, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Parsing, formatting, diagnostics, fallback, helpers, and KUnit
       isolation
     - C user parsing, seq output, warning helpers, 174 narrow helpers,
       complete fallback bodies, and the KUnit harness
     - Retained operations preserve user ABI, diagnostics, complete fallback
       and C-only paths, and test isolation. Rust owns trigger plans, event
       decisions, and final results.
     - eight builds, strict frames, object and export audits, six
       external-module probes, focused and adjacent tests, negative gate
       checks, disassembly, and startup audits.

Risk: A task-state defect can apply the wrong on-CPU mask, double count a
shared group, publish a switch half way, or omit a parent. A sampling defect
can read an incoherent CPU snapshot, choose the wrong non-idle weight, or
avoid rescheduling an active group. An average defect can lose missed decay
periods, clamp an integer at the wrong width, or publish the next update
early. A trigger defect can admit an invalid window, fire inside the rate
limit, lose an event wake, leak an RT worker, or free a trigger before RCU
readers finish. A cgroup defect can publish a group before initialization,
move a task without clearing old accounting, or free per-CPU storage while
teardown still uses it.

Exit condition: Remove a row when Rust can own the named layout, seqcount,
lock, query, allocation, workqueue, timer, kthread, waitqueue, RCU section,
callback, parsing step, or diagnostic without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all 15 entries, the two
memory-stall entries preserve GPL exports, the other 13 remain unexported,
the 174 active helpers and documented KUnit isolation form the complete new
C boundary, Fallback, non-direct KASAN, and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.

Native scheduler stop-task state
--------------------------------

:doc:`native-wave7-sched-stop-state` directly defines
``sched_set_stop_task()``, ``sched_stop_runnable()``,
``select_task_rq_stop()``, ``balance_stop()``,
``wakeup_preempt_stop()``, ``set_next_task_stop()``,
``put_prev_task_stop()``, ``pick_task_stop()``, ``enqueue_task_stop()``,
``dequeue_task_stop()``, ``task_tick_stop()``, ``switching_to_stop()``,
``prio_changed_stop()``, ``update_curr_stop()``, and
``yield_task_stop()``.

Rust owns installation and replacement order, runnable classification, task
selection, pickup, runqueue accounting direction, execution state, fatal
invariants, rollback, and completion order.
All 15 entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared scheduler, task, runqueue, and stop-class layouts
     - C shared layouts, generated bindings, runqueue stop pointer, task CPU,
       queued state, task priority, and execution-start fields
     - Retained layouts preserve the scheduler ABI and generated bindings.
       Rust owns planning, admission, ordering, and outcomes.
     - object audits, direct-entry tests, four-worker runs, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Scheduling policy, class table, and lockdep classification
     - C no-check FIFO admission, stop and real-time class assignment, the
       persistent ``pi_lock`` class, the stop class table, and common CPU
       affinity policy
     - Retained operations preserve policy admission, class-table ABI,
       lockdep lifetime, and common affinity behavior. Rust owns candidate
       setup order, publication order, and old-task retargeting.
     - installation-plan, replacement, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, focused tests, and final startup.
   * - Runqueue accounting, clock, and fatal diagnostics
     - C running-count updates, runqueue task clock, common runtime
       accounting, and architecture ``BUG()`` reporting
     - Retained primitives preserve runqueue serialization, accounting ABI,
       clock conversion, and fatal reporting. Rust owns accounting direction,
       runtime start, callback decisions, and invariant checks.
     - accounting-plan, callback-plan, direct rollback, failure matrix, stage
       order, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 16 narrow helpers, the shared
       KUnit harness, and 14 Rust controls
     - Rust directly defines all 15 entries with no module export. C retains
       complete fallback and C-only paths, exactly 16 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit
       isolation, external-module probes, disassembly, focused and adjacent
       tests, fallback and C-only tests, and seven negative gate checks.

Risk: An installation defect can read the old stop pointer after candidate
mutation, skip the dedicated lockdep class, publish the new task before its
class is ready, or retarget the old task before publication. A runnable or
pickup defect can report a missing task as runnable, skip the queued check,
or return a different stop pointer. An accounting defect can add the wrong
count, subtract during enqueue, return false after dequeue, or lose the
execution-start clock. A callback defect can dereference an intentionally
unused argument, suppress a fatal invariant, accept a changed priority, or
complete after an injected failure.

Exit condition: Remove a row when Rust can own the named layout, policy
admission, class assignment, lockdep classification, counter, clock,
accounting primitive, callback, or diagnostic without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all 15 entries, all 15
remain unexported, the 16 active helpers and documented KUnit isolation form
the complete new C boundary, Fallback, non-direct KASAN, and C-only keep
complete implementations, and the symbol, disassembly, ABI, focused,
adjacent, diagnostic, documentation, lint, and startup gates pass.

Native kernel-thread lifecycle state
------------------------------------

:doc:`native-wave7-kthread-lifecycle-state` directly defines
``__kthread_create_on_node()``, ``create_kthread()``, ``kthread()``,
``set_kthread_struct()``, ``free_kthread_struct()``,
``kthread_create_on_cpu()``, ``kthread_set_per_cpu()``,
``kthread_is_per_cpu()``, ``kthread_park()``, ``kthread_unpark()``,
``kthread_stop()``, ``kthread_stop_put()``, ``kthread_parkme()``,
``kthread_should_stop()``, ``kthread_should_park()``,
``kthread_should_stop_or_park()``, ``kthread_freezable_should_stop()``, and
``kthread_do_exit()``.

Rust owns creation request publication, interrupted cleanup, worker startup,
completion and schedule ordering, parking, stopping, task references,
predicates, freezer ordering, exit result publication, and affinity cleanup.
The package keeps four ordinary exports, five GPL exports, and nine
unexported entries.

The public variadic ``kthread_create_on_node()`` entry stays in C and
transfers the formatted name into ``__kthread_create_on_node()``.
The task-exit inline predicate and the scheduler's separately named per-CPU
predicate remain narrow C boundaries.
Neither forwards one of the 18 selected entries.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared lifecycle, task, completion, affinity, and flag layouts
     - C shared layouts, generated bindings, request queue, task fields,
       completion storage, affinity node, preferred mask, and atomic flags
     - Retained layouts preserve task and kthread ABI contracts. Rust owns
       request admission, publication, rollback, and outcome selection.
     - object audits, focused entries, failure matrix, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Allocators, locks, scheduler, freezer, affinity, and diagnostics
     - C allocation, request queue and affinity locks, completion primitives,
       task and scheduler operations, preemption primitives, affinity
       machinery, task references, freezer operations, tracepoints, and
       diagnostics
     - Retained operations preserve locking, task, scheduler, freezer, and
       diagnostic contracts. Rust owns lifecycle ordering, ownership
       selection, and completion decisions.
     - creation, park, unpark, stop, CPU, exit, and rollback tests;
       four-worker runs; KASAN Native; KCSAN; PREEMPT_RT lockdep; and final
       startup.
   * - Public variadic creation and retained inline predicates
     - C ``kthread_create_on_node()`` formatting, the task-exit
       ``tsk_is_kthread()`` accessor, and the scheduler per-CPU predicate
     - The variadic ABI cannot bind directly. The inline predicates inspect
       retained fields and do not forward a selected production entry.
     - object audits, caller compilation, focused lifecycle tests, fallback
       tests, and external-module ABI probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 55 narrow helpers, the shared
       KUnit harness, and 15 Rust controls
     - Rust directly defines all 18 entries. C retains complete fallback and
       C-only paths, exactly 55 helpers, and an isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit
       isolation, external-module probes, disassembly, focused and adjacent
       tests, fallback and C-only tests, and seven negative gate checks.

Risk: A creation defect can leak a formatted name, publish a request before
initialization, select the wrong completion owner, wake kthreadd at the wrong
time, or publish an invalid result. A startup defect can restore scheduling
state early, publish ``started`` before schedule handoff, ignore a stop
request, or apply default affinity after an explicit binding. A parking or
stop defect can wake before flag publication, lose per-CPU rebinding, release
a task reference early, or read the exit result before completion. An exit
defect can unlink affinity without its lock or leak the preferred mask.

Exit condition: Remove a row when Rust can own the named layout, allocator,
lock, scheduler, freezer, affinity, diagnostic, or inline predicate without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all 18
entries, preserve four ordinary and five GPL exports, keep the other nine
unexported, retain the public variadic boundary, and pass the helper, fallback,
KUnit, diagnostic, startup, ABI, object, documentation, lint, and gate checks.

Native PID namespace lifecycle state
------------------------------------

:doc:`native-wave7-pid-namespace-state` directly defines
``create_pid_namespace()``, ``delayed_free_pidns()``,
``destroy_pid_namespace()``, ``destroy_pid_namespace_work()``,
``copy_pid_ns()``, ``put_pid_ns()``, ``zap_pid_ns_processes()``,
``reboot_pid_ns()``, ``pidns_get()``, ``pidns_for_children_get()``,
``pidns_put()``, ``pidns_is_ancestor()``, ``pidns_install()``,
``pidns_get_parent()``, and ``pidns_owner()``.

Rust owns argument validation, capability and ancestry classification, creation
and rollback order, reference and parent-chain release, deferred destruction,
process reaping and final wakeup, local reboot selection, visibility,
installation replacement order, parent selection, and completion order.
``put_pid_ns()`` keeps its GPL export and the other 14 entries remain
unexported.

The public C proc namespace descriptors retain pointers to the direct Rust
callbacks.
They are callback metadata rather than C entry adapters.
The inline ``pidns_memfd_noexec_scope()`` accessor reads retained layout
fields, and ``disable_pid_allocation()`` updates a retained allocation
counter.
Neither inline boundary forwards one of the 15 selected entries.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared PID namespace, namespace-proxy, user-namespace, ucount, IDR,
       RCU, work, task, and signal layouts
     - C shared layouts, generated bindings, the randomized PID namespace
       object, embedded common header, IDR, RCU and work nodes, ucounts,
       namespace proxy, task fields, signal fields, and proc-namespace
       metadata
     - Retained layouts preserve namespace, task, signal, and callback ABI
       contracts. Rust owns validation, publication, selection, replacement,
       and completion outcomes.
     - object audits, direct-entry tests, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, and disassembly.
   * - Allocation, trees, references, locks, signals, reaping, and accounting
     - C cache allocation, IDR initialization and destruction, namespace-tree
       and sysctl operations, namespace and user references, ucount
       operations, RCU and work scheduling, task and RCU locks, task locks,
       signal-handler setup, private signal delivery, process reaping,
       scheduler wakeup, task-state changes, and namespace accounting
     - Retained operations preserve allocator, lock, callback, signal, wait,
       schedule, and accounting contracts. Rust owns admission, rollback,
       parent-chain release, reaping loop, final wakeup, and exit-code order.
     - creation, destruction, deferred-free, reaping, parent, install, and
       reboot cases; four-worker runs; KASAN Native; KCSAN; PREEMPT_RT
       lockdep; and final startup.
   * - Proc namespace descriptor tables and retained inline operations
     - C ``pidns_operations`` and ``pidns_for_children_operations``
       descriptors, the memfd-scope accessor, and allocation-counter update
     - The descriptors publish callbacks defined directly in Rust. The inline
       operations inspect retained fields or perform one atomic transition and
       do not forward a selected production entry.
     - object audits, proc callback lifecycle tests, focused tests, fallback
       tests, and external-module ABI probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 49 narrow helpers, the shared
       KUnit harness, and 13 Rust controls
     - Rust directly defines all 15 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 49 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and categorized adjacent
       tests, fallback and C-only tests, and negative record checks.

Risk: A creation defect can publish a namespace before its cache, common
header, sysctls, references, or work callback are ready. It can skip the PID
limit, leak a reference, or unwind in the wrong order. A destruction defect can
free a namespace before one RCU grace period or stop the parent chain at the
wrong reference count. A reaping defect can miss a zombie, wake before the
final PID releases, release a lock in the wrong order, or preserve the wrong
exit code. A visibility or installation defect can return an unreferenced
namespace, select an invisible parent, skip a capability check, permit escape
from the active namespace, or replace the proxy reference in the wrong order.

Exit condition: Remove a row when Rust can own the named layout, allocator,
reference, lock, callback, signal, wait, or accounting primitive without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all 15
entries, preserve the single GPL export and 14 unexported entries, the 49
helpers and documented KUnit isolation form the complete new C boundary,
Fallback, non-direct KASAN, and C-only retain complete implementations, and the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, lint,
and startup gates pass.

Native signal control state
---------------------------

:doc:`native-wave7-signal-control-state` directly defines
``task_set_jobctl_pending()``, ``task_clear_jobctl_trapping()``,
``task_clear_jobctl_pending()``, ``task_participate_group_stop()``,
``task_join_group_stop()``, ``flush_signals()``, ``ignore_signals()``,
``flush_signal_handlers()``, ``kernel_sigaction()``, ``do_sigaction()``,
``__set_task_blocked()``, ``set_current_blocked()``,
``__set_current_blocked()``, ``sigprocmask()``,
``check_ptrace_options()``, ``ptrace_setoptions()``,
``ptrace_getsiginfo()``, and ``ptrace_setsiginfo()``.

Rust owns signal-action admission and publication, blocked-mask selection and
retarget order, pending-signal flush and recalculation order, job-control and
group-stop transitions, handler cleanup, ptrace validation and replacement,
error returns, and completion order.
``flush_signals()``, ``kernel_sigaction()``, and ``sigprocmask()`` keep
ordinary exports.
The other 15 entries remain unexported.

Previously migrated complete-signal, prepare-signal, signal-exit, and
ptrace-stop-continue modules call the selected Rust entries directly.
Those Rust-to-Rust dependencies do not retain a C public entry adapter.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared task, signal, action, mask, pending, siginfo, and ptrace layouts
     - C shared layouts, generated bindings, signal actions, signal sets,
       pending queues, saved siginfo storage, task flags, job-control masks,
       blocked masks, and ptrace option state
     - Retained layouts preserve task, signal, architecture-action, siginfo,
       and ptrace ABI contracts. Rust owns validation, selection, publication,
       cleanup, and completion outcomes.
     - object audits, focused entries, failure matrix, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Locks, queue cleanup, signal-set operations, classification, and task
       queries
     - C signal-handler spin locks, race-safe task locks, pending-queue flush,
       signal-set construction and operations, signal classification, handler
       comparison, thread traversal, task-state and fatal-signal checks,
       architecture signal ABI, capability and seccomp queries, siginfo copy,
       and signal-flag publication
     - Retained operations preserve locking, queue, architecture ABI, task,
       security, and diagnostic contracts. Rust owns action, mask, job-control,
       group-stop, ptrace, and cleanup order.
     - action, mask, handler, job-control, group-stop, ptrace, concurrency, and
       repeat cases; four-worker runs; KASAN Native; KCSAN; PREEMPT_RT
       lockdep; and final startup.
   * - Adjacent direct Rust dependencies and old adapter closure
     - Direct Rust signal-queue, task-freezer, pending-recalculation, retarget,
       complete-signal, prepare-signal, signal-exit, and
       ptrace-stop-continue entries
     - These entries already own their public symbols. Updated callers use
       those direct entries instead of retaining package-specific C forwarding
       helpers.
     - source and helper audits, adjacent KUnit runs, fallback builds,
       disassembly, and external-module ABI probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 31 narrow helpers, the shared
       KUnit harness, and nine Rust controls
     - Rust directly defines all 18 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 31 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: An action defect can expose unsupported flags, accept an immutable
handler change, publish before the compatibility callback, remove a signal from
the wrong queue, skip a thread, or restore the old mask after publication. A
blocked-mask defect can omit a newly blocked signal retarget, use the wrong
previous mask, publish before retargeting, or publish an unmaskable signal. A
job-control defect can accept an invalid mask, change an exiting task, retain a
stale stop signal, lose consume state, emit an early completion notification,
clear trapping too early, or miss a wakeup. A ptrace defect can accept an
unknown option, skip a capability or seccomp condition, combine old and new
option bits, read after a failed child lock, or return after changing child
state.

Exit condition: Remove a row when Rust can own the named layout, lock, queue,
signal-set, handler-classification, architecture ABI, capability, seccomp,
siginfo, or fallback primitive without an opaque projection or unguarded shared
access. This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT,
and Production directly define all 18 entries, preserve three ordinary exports
and 15 unexported entries, the 31 helpers and documented KUnit isolation form
the complete new C boundary, Fallback, non-direct KASAN, and C-only retain
complete implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.

Native cgroup task migration state
----------------------------------

:doc:`native-wave7-cgroup-task-migration-state` directly defines
``cgroup_migrate_add_task()``, ``cgroup_taskset_first()``,
``cgroup_taskset_next()``, ``cgroup_migrate_execute()``,
``cgroup_migrate_vet_dst()``, ``cgroup_migrate_finish()``,
``cgroup_migrate_add_src()``, ``cgroup_migrate_prepare_dst()``,
``cgroup_migrate()``, ``cgroup_attach_task()``,
``cgroup_procs_write_start()``, and ``cgroup_procs_write_finish()``.

Rust owns destination admission, source selection, css_set resolution,
taskset iteration, controller and notifier ordering, atomic task move, task
and css_set reference transfer, cancellation, rollback, cleanup, top-level
attachment, PID lookup, migration eligibility, attach-lock selection, leader
retry, and completion order.
All 12 entries remain unexported.

``cgroup_attach_task_all()``, ``cgroup_transfer_tasks()``, and
``__cgroup_procs_write()`` retain distinct high-level symbols.
They own cross-root, cgroup-transfer, kernfs, delegation, and permission
composition and call the direct Rust entries.
They are callers rather than replacement adapters.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared task, cgroup, css_set, migration-context, taskset, subsystem,
       notifier, and root layouts
     - C shared layouts, generated bindings, task and cgroup state, css_set
       links, migration fields, taskset cursors, subsystem callbacks, notifier
       state, and hierarchy roots
     - Retained layouts preserve task, cgroup, css_set, callback, and notifier
       ABI contracts. Rust owns admission, selection, publication, transfer,
       rollback, and completion outcomes.
     - object audits, focused entries, failure matrix, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Lookups, references, locks, RCU, callbacks, list mechanics, and
       diagnostics
     - C css_set lookup and reference operations, cgroup and css_set locks,
       task and controller callback storage, notifier callbacks, RCU task
       lookup, task references, freezer updates, list mechanics, tracepoints,
       and warnings
     - Retained operations preserve locking, RCU, callback, reference,
       freezer, list, tracepoint, and diagnostic contracts. Rust owns
       migration order, ownership decisions, cancellation, and commit.
     - source lifecycle, proc-write, failure, rollback, concurrency, repeat,
       and stage-order cases; four-worker runs; KASAN Native; KCSAN;
       PREEMPT_RT lockdep; and final startup.
   * - High-level cgroup composition callers
     - C ``cgroup_attach_task_all()``, ``cgroup_transfer_tasks()``, and
       ``__cgroup_procs_write()`` root iteration, transfer scanning, kernfs
       context, delegation checks, and permission policy
     - These functions own distinct high-level state and call direct Rust
       entries. They do not duplicate or forward one of the 12 selected
       production symbols.
     - source and helper audits, caller compile coverage, focused tests,
       fallback tests, adjacent runs, disassembly, and external-module ABI
       probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 50 narrow helpers, the shared
       KUnit harness, and nine Rust controls
     - Rust directly defines all 12 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 50 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: A source or destination defect can pin the wrong css_set, leak a
reference, omit a changed subsystem, or accept an overlapping migration. A
taskset defect can skip a task, expose a stale destination, or return
iteration state after list mutation. A callback defect can commit before
every ``can_attach()`` succeeds, call notifiers in the wrong direction, omit
cancellation, or leave a task on a migration list after an error. A top-level
or proc-write defect can skip finish after failure, trace before commit, read
an unreferenced task, miss a restriction, choose the wrong lock, fail to retry
after leadership changes, or release a lock or reference early.

Exit condition: Remove a row when Rust can own the named layout, lookup,
reference, lock, RCU operation, callback storage, notifier, task reference,
freezer primitive, list mechanic, tracepoint, or fallback body without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all 12
entries, keep all 12 unexported and preserve the existing
``cgroup_attach_task_all()`` GPL export, the 50 helpers and documented KUnit
isolation form the complete new C boundary, Fallback, non-direct KASAN, and
C-only retain complete implementations, and the symbol, disassembly, ABI,
focused, adjacent, diagnostic, documentation, lint, and startup gates pass.

Native cgroup release state
---------------------------

:doc:`native-wave7-cgroup-release-state` directly defines
``cgroup_free_root()``, ``cgroup_destroy_root()``, ``offline_css()``,
``css_release()``, ``css_killed_ref_fn()``, ``css_killed_work_fn()``,
``kill_css_sync()``, ``kill_css_finish()``,
``kill_css_finish_work_fn()``, ``css_release_work_fn()``,
``css_free_rwork_fn()``, and ``cgroup_destroy_locked()``.

Rust owns rmdir admission, CSS offline and reference-kill transitions, dying
and released publication, offline callback order, ancestor accounting, work
callback selection, work publication order, rstat and IDR transition order,
subsystem-state and cgroup free order, hierarchy-root teardown, rollback
decisions, and completion order.
All 12 entries remain unexported.

``cgroup_rmdir()`` retains kernfs-level policy and calls the direct Rust
``cgroup_destroy_locked()`` entry.
``css_update_populated()`` retains populated-state traversal and schedules
the direct Rust ``kill_css_finish_work_fn()`` callback.
``cgroup_attach_task_all()`` retains its distinct cross-root loop and existing
GPL export.
These functions are callers rather than replacement adapters.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared cgroup, root, subsystem, CSS, css_set, per-CPU reference, work,
       RCU work, IDR, kernfs, BPF storage, and PSI layouts
     - C shared layouts, generated bindings, cgroup hierarchy storage, CSS
       state, css_set links, work and RCU work nodes, IDR storage, kernfs
       pointers, and subsystem callbacks
     - Retained layouts preserve cgroup, subsystem, callback, work, kernfs,
       and RCU ABI contracts. Rust owns admission, transition, publication,
       accounting, free, rollback, and completion decisions.
     - object audits, failure matrix, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Locks, cross-hierarchy drain, references, lists, RCU, callbacks, work
       publication, IDR, kernfs, and diagnostics
     - C cgroup and css_set locks, ``cgroup_lock_and_drain_offline()``,
       per-CPU reference and CSS reference operations, RCU list mechanics,
       callback storage, workqueue and IDR primitives, kernfs operations,
       lifetime notifier dispatch, tracepoints, BPF and PSI release, and
       allocator calls
     - Retained operations preserve locking, wait and restart, reference, RCU,
       callback, workqueue, IDR, kernfs, notifier, tracepoint, and allocator
       contracts. Rust owns the release state order and error decisions.
     - no-op release cases, four-worker concurrency, repeat, failure
       injection, rollback, stage order, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, and final startup.
   * - High-level cgroup composition callers
     - C ``cgroup_rmdir()``, ``css_update_populated()``, and
       ``cgroup_attach_task_all()`` kernfs locking, populated traversal, and
       cross-root composition
     - These functions own distinct high-level state and call direct Rust
       entries or callbacks. They do not forward one of the 12 selected
       production symbols.
     - source and helper audits, caller compile coverage, focused tests,
       fallback tests, adjacent runs, disassembly, and external-module ABI
       probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 60 shared helpers, 15 local
       helpers, the shared KUnit harness, and nine Rust controls
     - Rust directly defines all 12 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 75 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: A lock or accounting defect can publish ``CSS_DYING`` without ancestor
counts, remove a visible descendant twice, skip a parent CSS, or accept an
invalid rmdir. A reference or work defect can publish a work item with the
wrong callback, drop a pin early, queue offline work twice, or free a CSS
before reference confirmation. A subsystem release defect can miss rstat
flushing, clear the wrong IDR entry, omit the released callback, or free a
parent state and its child in the wrong order. A cgroup free defect can leak
the parent or kernfs reference, skip PSI or BPF storage, free legacy pidlists
on the wrong hierarchy, or start root teardown before the last child
reference. A root-destruction defect can call the notifier or rebind in the
wrong order, corrupt root and list accounting, release the cgroup mutex too
early, or free the hierarchy before kernfs destruction. An rmdir defect can
miss a task or online child, update ancestor counters before selecting every
CSS, skip an unpopulated finish, or return success before all transitions are
published.

Exit condition: Remove a row when Rust can own the named layout, lock,
reference, list, RCU, workqueue, IDR, kernfs, callback ABI, notifier,
allocator, tracepoint, or fallback body without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all 12 entries, keep all
12 unexported and preserve the existing ``cgroup_attach_task_all()`` GPL
export, the 75 helpers and documented KUnit isolation form the complete new C
boundary, Fallback, non-direct KASAN, and C-only retain complete
implementations, and the symbol, disassembly, ABI, focused, adjacent,
diagnostic, documentation, lint, and startup gates pass.

Native CPU hotplug state
------------------------

:doc:`native-wave7-cpu-hotplug-state` directly defines
``cpuhp_next_state()``, ``cpuhp_invoke_callback()``,
``cpuhp_invoke_ap_callback()``, ``cpuhp_kick_ap()``,
``cpuhp_kick_ap_work()``, ``cpuhp_thread_fun()``,
``cpuhp_up_callbacks()``, ``cpuhp_down_callbacks()``,
``cpuhp_issue_call()``, ``cpuhp_rollback_install()``, ``_cpu_up()``,
``_cpu_down()``, ``take_cpu_down()``, ``takedown_cpu()``,
``cpuhp_report_idle_dead()``, ``notify_cpu_starting()``,
``cpuhp_online_idle()``, and ``__cpuhp_invoke_callback_range()``.

Rust owns state increments and decrements, empty-step skipping, callback
selection, multi-instance cursor recovery and rollback, BP and AP handoff,
atomic callback interrupt handling, online and offline admission, stop-machine
teardown order, installation rollback, dead and starting publication, and
final online completion.
All 18 entries remain unexported.

``add_cpu()`` and ``remove_cpu()`` retain the device-hotplug admission path
and existing GPL exports.
``cpu_up()``, ``cpu_down()``, state registration, the retained smpboot thread
descriptor, and architecture bringup own distinct high-level composition
state and call direct Rust entries.
These functions are callers rather than replacement adapters.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Shared per-CPU state, callback-table, mask, completion, and trace layouts
     - C per-CPU state storage, callback-table storage and unions,
       ``cpuhp_cpu_state`` shared layout, CPU masks, AP completions, tracepoint
       ABIs, and diagnostic formats
     - Retained layouts preserve per-CPU state, callback ABI, completion,
       mask, tracepoint, and diagnostic contracts. Rust owns admission, state
       progress, callback selection, rollback, and publication decisions.
     - object audits, failure matrix, multi-instance rollback, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Locks, stop-machine, IRQ, architecture, scheduler, RCU, tick, task, and
       diagnostics
     - C hotplug lock and lockdep maps, CPU write lock, stop-machine
       operations, sparse IRQ lock, architecture CPU up, disable, idle, and
       die hooks, arch SMT update, RCU and tick hooks, lockdep cleanup, task
       wakeup, local interrupts, and retained state/diagnostic operations
     - Retained operations preserve lock, stop-machine, IRQ, architecture,
       scheduler, RCU, tick, interrupt, wakeup, and diagnostic contracts.
       Rust owns the state-machine order and error decisions.
     - safe paths, concurrency, repeat, failure injection, rollback, stage
       order, KASAN Native, KCSAN, PREEMPT_RT lockdep, adjacent stop-machine
       and scheduler runs, and final startup.
   * - High-level CPU-map and hotplug composition callers
     - C ``add_cpu()``, ``remove_cpu()``, ``cpu_up()``, ``cpu_down()``, state
       registration, the smpboot thread descriptor, architecture bringup,
       hibernation, and shutdown composition
     - These functions own distinct device, CPU-map, registration, and
       architecture composition state. They call direct Rust entries and
       retain both GPL exports instead of forwarding a selected production
       symbol.
     - source and helper audits, caller compile coverage, focused tests,
       fallback tests, adjacent runs, disassembly, and external-module ABI
       probes.
   * - Complete fallback, helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 36 shared helpers, 24 local
       helpers, the shared KUnit harness, and ten Rust controls
     - Rust directly defines all 18 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 60 helpers, and
       an isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: A progression defect can skip a non-empty state, invert increment and
decrement order, cross the target, or mutate state after an early failure. A
callback defect can choose the wrong single or multi-instance function, start
from a stale cursor, omit rollback, or publish the wrong tracepoint. An
AP-handoff defect can expose stale node, cursor, mode, or result state, stop
early, omit completion, or run an atomic callback with interrupts enabled. An
admission defect can lock the wrong range, accept a non-present CPU, skip idle
preparation, violate housekeeping state, or roll back in the wrong direction.
A teardown defect can disable or park too early, mishandle stop-machine
refusal, wait for the wrong completion, complete from an offline CPU, publish
starting state before RCU, or continue after a forbidden failure. A helper or
fallback defect can hide an entry body, duplicate ownership, leak an export,
or move a Rust-owned decision into C.

Exit condition: Remove a row when Rust can own the named per-CPU state,
callback, mask, completion, lock, stop-machine operation, IRQ primitive,
architecture hook, scheduler or RCU hook, tick hook, task wakeup, tracepoint,
diagnostic, or fallback body without an opaque projection or unguarded shared
access. This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT,
and Production directly define all 18 entries, keep all 18 unexported and
preserve the existing ``add_cpu()`` and ``remove_cpu()`` GPL exports, the 60
helpers and documented KUnit isolation form the complete new C boundary,
Fallback, non-direct KASAN, and C-only retain complete implementations, and
the symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation,
lint, and startup gates pass.

Native superblock synchronization state
---------------------------------------

:doc:`native-wave7-superblock-sync-state` directly defines
``sync_filesystem()``, ``iterate_supers()``, ``iterate_supers_type()``,
``ksys_sync()``, and ``emergency_sync()``.

Rust owns read-only admission, metadata and block-device phase order, callback
error propagation, global and per-type traversal, passive-reference lifetime,
shared-lock and callback order, emergency work lifecycle, rollback, and
completion.
``sync_filesystem()`` and ``iterate_supers_type()`` keep ordinary exports and
the other three entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Superblock, filesystem-type, list, lock, reference, and callback layouts
     - C ``fs/super.c``, ``fs/sync.c``, and shared kernel VFS layouts
     - These structures hold retained list links, passive references, shared
       locking state, filesystem callbacks, and operation tables. Rust needs
       exact C ABI layouts to construct direct entries and traverse live
       superblocks.
     - object audits, global and per-type traversal cases, four-worker
       concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Superblock-list locking, passive references, and callback dispatch order
     - C list and lock helpers in ``fs/super.c``
     - The retained helpers expose only first and next traversal, the global
       list lock, dying classification, passive acquisition, shared locking,
       and release. Rust owns when each operation runs and orders callback
       dispatch, reference transfer, and advancement.
     - injected failures, iteration cases, four-worker traversal, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, adjacent VFS suites, and final
       startup.
   * - Writeback, block-device, workqueue, allocation, and diagnostic operations
     - C helpers in ``fs/sync.c`` plus existing kernel writeback, block, and
       workqueue interfaces
     - These interfaces retain inode writeback, filesystem metadata callbacks,
       block-device flush and wait operations, flusher wakeup, work
       construction, scheduling, atomic allocation, and diagnostic output.
       Rust owns phase selection, errors, ownership, and completion.
     - read-only and writable cases, callback and block-device errors,
       normal and emergency work cases, repeat, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, adjacent writeback and VFS suites, and final startup.
   * - Complete fallback, 27 helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 27 package helpers, the shared
       KUnit harness, and six Rust controls
     - Rust directly defines all five entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 27 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: A phase-order defect can skip or repeat inode or metadata work, reverse
block-device wait behavior, downgrade a filesystem callback error, or return
success before the final wait. A traversal defect can hold the global list
lock while a callback runs, invoke a callback without the shared lock, retain
a dying superblock, release the previous passive reference early, or advance
from a freed node. An emergency defect can schedule an uninitialized work
item, leak or double-free an allocation, resume after an injected failure, or
publish completion before ownership transfer. A helper or fallback defect can
hide an entry body, duplicate ownership, leak an export, or move a Rust-owned
decision into C.

Exit condition: Remove a row when Rust can own the named layout, list, lock,
reference, callback, operation-table, writeback, block-device, workqueue,
allocation, diagnostic, or fallback body without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all five entries, preserve
the two ordinary exports, keep the 27 helpers and documented KUnit isolation
as the complete new C boundary, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, ABI, focused,
adjacent, diagnostic, documentation, lint, and startup gates.

Native inode cache shrink state
-------------------------------

:doc:`native-wave7-inode-shrink-state` directly defines
``super_cache_scan()``, ``super_cache_count()``, and ``evict_inodes()``.

Rust owns cache admission, scan ratios, dentry-inode-filesystem ordering,
shared-lock scope, lockless count barriers, inode-list traversal, filtering,
rescheduling handoff, rollback, and completion.
``super_cache_scan()`` and ``super_cache_count()`` remain unexported.
``evict_inodes()`` keeps its GPL-only export.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Superblock, inode, shrinker, LRU, list, cache-control, callback, and
       operation-table layouts
     - C ``fs/super.c``, ``fs/inode.c``, and shared kernel VFS layouts
     - These structures hold retained list links, LRU nodes, shrinker
       controls, cache counters, callback tables, and operation tables. Rust
       needs exact C ABI layouts to define direct entries and access live
       superblocks and inodes.
     - object audits, cache-count and scan cases, eviction cases,
       four-worker concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Shared locking, list traversal, LRU removal, disposal, and reschedule
       primitives
     - C helpers in ``fs/super.c`` and ``fs/inode.c`` plus the existing
       inode-lifecycle interface
     - The retained helpers expose only cache admission, count and scan
       primitives, shared superblock locking, inode-list first and next
       operations, scheduling observation, list initialization, LRU removal,
       disposal, and rescheduling. Rust owns their order, scope, filtering,
       cursor lifetime, and rollback.
     - injected failures, scan-order, eviction-filter, rescheduling, and
       concurrency cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, adjacent
       VFS suites, and final startup.
   * - Cache-count, prune, free, inode-state, and refcount operations
     - C helpers beside retained superblock and inode state
     - These interfaces retain filesystem, dentry, and inode counts,
       proportional arithmetic, dcache and icache pruning, filesystem-cache
       freeing, inode refcount and state access, and inode locking. Rust owns
       admission, ratios, phase selection, counts, filters, errors, and
       completion.
     - count, scan, filesystem-cache, eviction, and failure-matrix cases,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, adjacent dcache, inode,
       writeback, and VFS suites, and final startup.
   * - Complete fallback, 23 helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 23 package helpers, the shared
       KUnit harness, and six Rust controls
     - Rust directly defines all three entries. C retains complete fallback
       and C-only paths with explicit auditable bodies, exactly 23 helpers,
       and an isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: A count defect can dereference an unborn superblock, omit the retained
barrier, include the wrong caches, or skip pressure scaling. A scan defect can
ignore ``__GFP_FS``, scan without the shared lock, reverse cache order, omit
the plus-one minimum, release the lock early, or lose a phase result. An
eviction defect can remove a referenced or in-progress inode, traverse a
freed node, reschedule under the list lock, dispose the current cursor, skip
an eligible inode, or leave one on the LRU. A helper or fallback defect can
hide an entry body, duplicate ownership, leak an export, or move a Rust-owned
decision into C.

Exit condition: Remove a row when Rust can own the named layout, LRU, list,
lock, callback, operation-table, cache-pruning, disposal, or fallback body
without an opaque projection or unguarded shared access. This package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly
define all three entries, preserve the export classes, keep the 23 helpers
and documented KUnit isolation as the complete new C boundary, retain
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, lint,
and startup gates.

Native fsnotify group state
---------------------------

:doc:`native-wave7-fsnotify-group-state` directly defines
``fsnotify_alloc_group()``, ``fsnotify_group_stop_queueing()``,
``fsnotify_destroy_group()``, ``fsnotify_get_group()``,
``fsnotify_put_group()``, and ``fsnotify_fasync()``.

Rust owns allocation policy, initialization order, allocation rollback,
references, final-destroy selection, shutdown publication, mark and user-wait
order, notification flush, overflow dispatch, asynchronous result conversion,
and completion.
``fsnotify_alloc_group()`` and ``fsnotify_put_group()`` keep their existing
GPL-only exports through C metadata.
The other four entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Notification group, operation, event, file, lock, list, waitqueue,
       reference, memory-control, asynchronous, and callback layouts
     - C ``fs/notify/group.c``, ``fs/notify/notification.c``, and shared
       filesystem notification layouts
     - These structures hold list links, waitqueue heads, reference and
       user-wait counters, lock and mutex state, callback operations,
       memory-control ownership, overflow events, and asynchronous links.
       Rust needs exact C ABI layouts to define direct entries and access live
       groups and files.
     - object audits, allocation and initialization cases, reference and
       concurrency cases, destruction order and waits, asynchronous setup,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Allocation, reference, and wait primitives
     - C helpers in ``fs/notify/group.c``
     - The retained helpers expose zeroed allocation and free, reference
       increments and decrements, user-wait reset and wait, notification and
       mark storage initialization, field publication, and shutdown storage.
       Rust owns allocation policy, initialization order, reference decisions,
       shutdown placement, rollback, and completion.
     - allocation, reference, queue-shutdown, rollback, and four-worker
       concurrency cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, adjacent
       file and VFS suites, and final startup.
   * - Mark, overflow, callback, and release primitives
     - C helpers in ``fs/notify/group.c`` plus the retained event-state
       interface
     - These interfaces retain mark clearing, mark-worker completion,
       notification flushing, event callback release, overflow-field access,
       optional private-data release, memory-control release, mutex
       destruction, and asynchronous helper delivery. Rust owns wait order,
       flush admission, overflow selection, final release order, and error
       conversion.
     - destruction order and waits, overflow and asynchronous cases,
       failure-matrix cases, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       adjacent dentry, inode, mount, file, eventpoll, and VFS suites, and
       final startup.
   * - Complete fallback, 23 helpers, KUnit harness, and isolation
     - C complete fallback and C-only bodies, 23 package helpers, the shared
       KUnit harness, and ten Rust controls
     - Rust directly defines all six entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 23 helpers, and an
       isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       external-module probes, disassembly, focused and adjacent tests,
       fallback and C-only tests, and negative record checks.

Risk: An allocation defect can choose the wrong allocation policy, publish
partially initialized locks or lists, return an error after allocation, or
leak storage during rollback. A reference defect can lose a live reference,
free an active group, or run final release before the last owner leaves. A
shutdown defect can publish outside the lock or accept new queue work. A
destruction defect can flush before users or mark workers are gone, release
overflow through the wrong path, reverse callback and storage release, or drop
the lifecycle reference twice. An asynchronous defect can resolve the wrong
group, leak or duplicate its entry, or return a raw helper error. A helper or
fallback defect can hide an entry body, duplicate ownership, leak an export, or
move a Rust-owned decision into C.

Exit condition: Remove a row when Rust can own the named layout, list, lock,
waitqueue, reference, callback, memory-control, asynchronous, or fallback body
without an opaque projection or unguarded shared access. This package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly
define all six entries, preserve the export classes, keep the 23 helpers and
documented KUnit isolation as the complete new C boundary, retain complete
Fallback, non-direct KASAN, and C-only implementations, and pass the symbol,
disassembly, ABI, focused, adjacent, diagnostic, documentation, lint, and
startup gates.

Native pipe-buffer state
------------------------

:doc:`native-wave7-pipe-buffer-state` directly defines
``generic_pipe_buf_try_steal()``, ``generic_pipe_buf_get()``,
``generic_pipe_buf_release()``, ``anon_pipe_buf_try_steal()``,
``anon_pipe_buf_release()``, ``account_pipe_buffers()``,
``too_many_pipe_buffers_soft()``, ``too_many_pipe_buffers_hard()``,
``pipe_is_unprivileged_user()``, ``alloc_pipe_info()``,
``free_pipe_info()``, ``round_pipe_size()``, ``pipe_resize_ring()``,
``get_pipe_info()``, ``pipe_fcntl()``, ``anon_pipe_read()``,
``anon_pipe_write()``, ``fifo_pipe_read()``, and ``fifo_pipe_write()``.

Rust owns page references, steal and release, pool fill and trim, quota and
capability policy, allocation rollback, initialization order, wrapped ring
copy and publication, size control, lookup, anonymous and FIFO I/O, merge and
packet selection, wait and wake order, watchqueue handling, asynchronous
dispatch, and final release.
The three generic buffer entries keep their existing ordinary exports.
The other 16 entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Pipe, buffer, user, page, file, iterator, waitqueue, mutex,
       preallocation, and watchqueue layouts
     - C ``fs/pipe.c`` and shared page, iterator, file, user, and watchqueue
       layouts
     - These structures hold ring indices, buffer operation pointers, user
       accounting, page and memory-control ownership, waitqueue and mutex
       state, pool storage, file identity, iterator state, and watchqueue
       links. Rust needs exact ABI layouts to define direct entries and
       inspect live state.
     - object audits, allocation and resize cases, read and write cases,
       four-worker concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Pipe, ring, page, copy, memory-control, and capability primitives
     - 12 allocation and accounting helpers plus 11 page and copy helpers in
       ``fs/pipe.c``
     - The retained helpers expose zeroed object and ring allocation,
       current-user ownership, atomic accounting, synchronized limits,
       capability checks, page allocation and reference operations, page
       lock and memory-control transitions, and iterator copy. Rust owns
       selection, admission, rollback, loop, and completion.
     - allocation, accounting, generic-buffer, read, write, resize, failure
       matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep, and final startup.
   * - Initialization, ring publication, wait and wake, signal, fasync,
       watchqueue, FIFO, and callback primitives
     - 13 unconditional observation, callback, file, and write-context
       helpers, one conditional watchqueue helper in ``fs/pipe.c`` and
       ``include/linux/pipe-watch-queue-state-rust.h``, and retained earlier
       splice, waitqueue, asynchronous, filesystem, and watchqueue interfaces
     - The retained interfaces initialize storage, observe heads and
       counters, serialize ring publication, allocate or free rings, copy
       pages and buffers, retain operation and file identity, deliver signal
       and filesystem context, wake waiters, and dispatch asynchronous
       notification. Rust owns ordering, decisions, rollback, and errors.
     - allocation, resize, merge, packet, generic-buffer, FIFO, concurrency,
       failure matrix, trace-order, diagnostic watchqueue, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, adjacent VFS suites, and final startup.
   * - Complete fallback, 36 unconditional helpers, conditional helper, KUnit
       harness, and isolation
     - Complete C fallback and C-only bodies, 36 unconditional package
       helpers, one conditional helper, the shared KUnit harness, and eight
       Rust controls
     - Rust directly defines all 19 entries. C retains complete fallback and
       C-only paths with explicit auditable bodies, exactly 36 unconditional
       helpers, one helper enabled by watchqueue, and an isolated KUnit suite.
     - eight builds, strict frames, object and helper audits, KUnit isolation,
       five external-module probes, disassembly, focused, stress, adjacent,
       watchqueue, and fallback tests, and negative record checks.

Risk: A pipe-buffer defect can lose or duplicate a page reference, steal a
shared or charged page, lock the wrong page, return a page to the wrong pool,
or leak a retained page. An accounting defect can publish the wrong charge,
reject a privileged caller, accept an unprivileged caller above a limit, or
leave quota charged after failure. An allocation defect can expose a
half-initialized pipe or leak a ring, object, or user reference. A resize
defect can copy outside the occupied slots, reverse wrapped order, publish a
partial ring, or fail to roll back quota. A read or write defect can merge a
packet, reverse publication and release, lose a wake or signal, dispatch
asynchronous I/O in the wrong order, or expose a freed page. A lookup, FIFO,
or final-release defect can accept a non-pipe, splice a watchqueue pipe,
update file time without its write context, release an owner twice, or free
storage before its last owner leaves. A helper or fallback defect can hide an
entry body, duplicate ownership, leak an export, or move a Rust-owned decision
into C.

Exit condition: Remove a row when Rust can own the named layout, operation,
lock, waitqueue, page, memory-control, filesystem, watchqueue, callback, or
fallback body without an opaque projection or unguarded shared access. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 19 entries, preserve the export classes, keep
the 36 unconditional helpers and conditional watchqueue helper, retain
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, lint,
and startup gates.

Native filesystem-context state
-------------------------------

:doc:`native-wave7-fs-context-state` directly defines
``vfs_parse_fs_param_source()``, ``vfs_parse_fs_param()``,
``vfs_parse_fs_qstr()``, ``vfs_parse_monolithic_sep()``,
``generic_parse_monolithic()``, ``fs_context_for_mount()``,
``fs_context_for_reconfigure()``, ``fs_context_for_submount()``,
``fc_drop_locked()``, ``vfs_dup_fs_context()``, ``put_fs_context()``,
``parse_monolithic_mount_data()``, ``vfs_clean_context()``, and
``finish_clean_context()``.

Rust owns allocation admission and rollback, purpose selection, reference and
callback order, security sequencing, common flag and source decisions,
parameter dispatch, qstr conversion, monolithic separator use, duplication,
root handoff, cleanup, reinitialization, and final release.
Nine direct entries keep their existing ordinary exports.
The other five direct entries remain unexported.
The variadic ``logfc()`` entry remains an ordinary C export.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Filesystem-context, parameter, operation, log, namespace, credential,
       dentry, and superblock layouts
     - C ``fs/fs_context.c`` and shared kernel layouts
     - These structures hold purpose and phase fields, parameter ownership,
       operation callbacks, log storage, namespace and credential references,
       dentry and superblock activation, and retained private state. Rust needs
       exact ABI layouts to define direct entries and inspect live ownership.
     - object audits, construction and parsing cases, duplication, cleanup and
       release cases, four-worker concurrency, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Allocation, reference, mutex, constant-table, and qstr primitives
     - 20 helpers in ``fs/fs_context.c``
     - The retained helpers expose zeroed allocation and layout copy, storage
       release, mutex initialization, credential, network, user-namespace,
       dentry, superblock, and log reference transitions, common flag-table
       lookup, and qstr construction or copy. Rust owns admission, rollback,
       purpose, ordering, decisions, and completion.
     - allocation, reference, source, flag, qstr, duplication, cleanup,
       failure matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Callback, security, and variadic logging boundaries
     - Retained filesystem-context callback and security interfaces, two
       logging helper wrappers in ``fs/fs_context.c``, and the complete C
       ``logfc()`` entry
     - The retained interfaces initialize filesystems, parse parameters, copy
       state, free initialized state, consume monolithic and submount security
       options, and format variadic context diagnostics. Rust owns callback
       selection, call ordering, validation, error conversion, and message
       choice.
     - initializer, parser, monolithic, duplicate, security, and logging cases,
       failure matrix, trace order, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       adjacent VFS suites, and startup.
   * - Complete fallback, 22 helpers, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, 22 package helpers, the shared
       KUnit harness, and eight Rust controls
     - Rust directly defines all 14 direct entries. C retains complete
       fallback and C-only paths with explicit auditable bodies, exactly 22
       helpers, and an isolated KUnit suite. The retained variadic
       ``logfc()`` entry stays in C.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, five external-module probes, disassembly, focused, stress,
       adjacent, and fallback tests, and negative record checks.

Risk: A source or flag defect can transfer a string before validation, select
the wrong common flag, reverse security and filesystem parsing, accept a
malformed source, or log the wrong context. A monolithic or qstr defect can
skip an option, split the wrong key, leak or free a transferred string, or
stop at the wrong error. An allocation or duplication defect can expose a
partially initialized context, omit a reference, release shared storage during
rollback, or reverse callback and security order. A cleanup defect can clear a
live callback owner, retain stale state, or publish reconfiguration readiness
before initialization succeeds. A release defect can drop a root, callback,
security option, namespace, credential, log, filesystem, source, or storage
owner twice or out of order. A helper or fallback defect can hide an entry
body, duplicate ownership, leak an export, or move a Rust-owned decision into
C.

Exit condition: Remove a row when Rust can own the named layout, allocation,
reference, mutex, constant-table, qstr, callback, security, logging, or
fallback body without an opaque projection or unguarded shared access. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 14 entries, preserve the nine ordinary and five
unexported direct classes, retain ``logfc()`` and exactly 22 helpers in C,
retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the symbol, disassembly, ABI, focused, adjacent, documentation, lint, and
startup gates.

Native poll and select state
----------------------------

:doc:`native-wave7-poll-select-state` directly defines
``select_estimate_accuracy()``, ``poll_initwait()``,
``poll_freewait()``, ``poll_select_set_timeout()``, and
``core_sys_select()``.

Rust owns timer slack, timeout admission, wait-table state, select traversal,
readiness counting, busy-poll policy, sleep and restart decisions, chunk
order, output order, and native and compat policy.
``poll_initwait()`` and ``poll_freewait()`` keep their existing ordinary
exports.
The other three direct entries remain unexported.
All 11 private Rust bridges reached by C syscall wrappers remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Poll wait, bitmap, descriptor, file, waitqueue, task, signal, time,
       restart, and poll-list layouts
     - C ``fs/select.c`` and shared kernel layouts
     - These structures hold wait callbacks, inline and page entries, file
       references, descriptor masks, task and signal state, deadlines, restart
       arguments, and poll chunks. Rust needs exact layouts to define direct
       entries and preserve live ownership.
     - object audits, wait-table, timeout, select, poll, restart, compat, and
       concurrency cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Task, time, signal, schedule, waitqueue, file, page, descriptor, RCU,
       user-access, bitmap, signal-mask, poll-list, and restart primitives
     - 60 helpers in ``fs/select.c``
     - The retained helpers observe task, time, signal, and schedule state,
       allocate and free pages and bitmaps, retain file references, add and
       remove wait entries, look up descriptors, poll one descriptor, copy user
       state, convert masks and calendars, allocate poll chunks, and install
       restart callbacks. Rust owns admission, ordering, decisions, rollback,
       and completion.
     - allocation, wake, timeout, bitmap, readiness, failure matrix, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Syscall wrappers, compat argument packs, and private Rust bridges
     - C syscall macros and argument decoding in ``fs/select.c``, 11 Rust
       bridge entries, and the retained callback and uaccess interfaces
     - C preserves the syscall ABI, flushes the syscall macro, decodes compat
       pointer packs, and supplies user-access and poll operation callbacks.
       Rust owns timeout, signal-mask, readiness, busy-poll, restart, chunk,
       output, and native or compat policy.
     - syscall, compat, restart, uaccess failure, signal, busy-poll, and
       operation-order cases, failure matrix, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, adjacent suites, and startup.
   * - Complete fallback, 60 helpers, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, 60 package helpers, the shared
       KUnit harness, and eight Rust controls
     - Rust directly defines all five direct entries and all 11 bridges. C
       retains complete fallback and C-only paths with explicit auditable
       bodies, exactly 60 helpers, and an isolated KUnit suite.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, five external-module probes, disassembly, focused, stress,
       adjacent, and fallback tests, and negative record checks.

Risk: An accuracy or timeout defect can select the wrong slack, skip
validation, publish a relative time as an absolute time, or return an
incorrect remaining time. A wait-table defect can overwrite an inline entry,
lose a page-chain link, register after readiness, remove in the wrong order,
or leak a file or page reference. A select defect can accept a closed
descriptor, scan outside the active bound, clear the wrong input set, count
one bit twice, omit a result write, or free storage before output. A poll
defect can lose a linked chunk, stop after a partial copy, write output early,
count the wrong entry, or return before chunk release. A wake or restart
defect can lose a trigger barrier, wake on a key mismatch, store stale
arguments, omit deadline presence, or install the wrong restart result. A
helper or fallback defect can hide an entry body, duplicate ownership, leak an
export, expose a bridge, or move a Rust-owned decision into C.

Exit condition: Remove a row when Rust can own the named layout, allocation,
reference, waitqueue, descriptor, signal, time, restart, user access, output,
or fallback body without an opaque projection or unguarded shared access. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, preserve the two ordinary and
three unexported direct classes, keep all 11 bridges unexported, retain
exactly 60 helpers in C, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the symbol, disassembly, ABI, focused,
adjacent, documentation, lint, and startup gates.

Native socket memory state
--------------------------

:doc:`native-wave7-socket-memory-state` directly defines
``__sk_mem_raise_allocated()``, ``__sk_mem_schedule()``,
``__sk_mem_reduce_allocated()``, ``__sk_mem_reclaim()``, and
``__sk_charge()``.

Rust owns byte-to-page rounding, limit thresholds, minimum buffers,
global-pressure fairness, stream moderation, forced admission, memcg
admission and rollback, bypass accounting, forward-allocation rollback, and
reduction and reclaim order.
``__sk_mem_schedule()`` and ``__sk_mem_reclaim()`` keep their existing
ordinary exports.
The other three direct entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, protocol, atomic, per-CPU, accounting, memcg, slab, tracepoint,
       and shared limit layouts
     - C ``net/core/sock.c`` and shared kernel layouts
     - These structures hold socket identity, protocol callbacks and limits,
       atomic and per-CPU accounting totals, forward allocation, memcg
       ownership, slab charge state, pressure bits, buffer counters, and the
       tracepoint contract. Rust needs the live state to preserve accounting
       and pressure semantics.
     - object audits, accounting, limits, minimum-buffer, fairness, moderation,
       bypass, forced-charge, concurrency, and failure cases, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Accounting, pressure, memcg, slab, field-access, and diagnostic
       primitives
     - 27 helpers in ``net/core/sock.c``
     - The retained helpers observe socket and protocol state, perform per-CPU
       allocation and forward-allocation updates, invoke pressure callbacks,
       charge and uncharge memcg and slab storage, moderate buffers, and emit
       the limit trace. Rust owns admission, threshold selection, ordering,
       rollback, and completion.
     - accounting, limit, fairness, moderation, forced-charge, rollback,
       failure matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, two ordinary export declarations,
       the shared KUnit harness, and eight Rust controls
     - Rust directly defines all five production entries. C retains complete
       fallback and C-only paths with explicit auditable bodies and exactly 27
       helpers. The two ordinary exports remain in C metadata and the three
       other entries remain unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, five external-module probes, disassembly, focused, adjacent,
       fallback, and concurrency tests, and negative record checks.

Risk: A limit defect can select the wrong threshold, clear or publish
pressure in the wrong order, suppress a minimum-buffer allocation, accept an
allocation above the hard limit, or give the wrong socket the
global-pressure fair share. A rollback defect can leave per-CPU allocation
charged, fail to reverse memcg charging, remove the wrong forward-allocation
bytes, or report success after suppression. A moderation or charge defect can
evaluate the wrong socket type, skip forced charging, use the wrong rounding
or flags, or invoke slab post-charge before memcg charging. A decrease or
reclaim defect can uncharge a bypassed socket, remove an unrounded amount,
clear pressure too early, or skip the direct reduce entry. A helper or
fallback defect can hide an entry body, duplicate ownership, leak an export,
expose a helper or test control, or move a Rust-owned decision into C.

Exit condition: Remove a row when Rust can own the named layout, atomic
accounting, per-CPU total, memcg charge, slab charge, pressure callback,
field-access, trace, or fallback body without an opaque projection or
unguarded shared access. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all five entries, preserve
the two ordinary and three unexported direct classes, retain exactly 27
helpers in C, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the symbol, disassembly, ABI, focused, adjacent,
documentation, lint, startup, and package gates.

Native socket receive-queue state
---------------------------------

:doc:`native-wave7-socket-receive-queue-state` directly defines
``__sock_queue_rcv_skb()``, ``sock_queue_rcv_skb_reason()``,
``__sk_receive_skb()``, ``skb_queue_purge_reason()``, ``skb_queue_head()``,
``skb_queue_tail()``, and ``skb_try_coalesce()``.

Rust owns receive admission, filter translation, memory and pfmemalloc
admission, lock selection, backlog policy, rollback, socket reference
completion, queue insertion and purge order, and coalescing eligibility,
ownership, accounting, and publication.
All seven entries keep their existing ordinary exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, skb, queue, page, fragment, memory, filter, and shared drop
       layouts
     - C ``net/core/sock.c``, ``net/core/skbuff.c``, and shared kernel
       layouts
     - These structures hold live queue heads, receive and backlog memory,
       socket ownership and flags, skb fields, fragments, page references,
       socket locks, drop reasons, and callback contracts. Rust needs live
       shared state to preserve admission, ownership, accounting, and drop
       semantics.
     - object audits, receive admission, reason, backlog, queue, purge,
       insertion, coalescing, concurrency, and failure cases, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Receive, queue, page, fragment, accounting, lock, callback, and
       diagnostic primitives
     - 57 helpers, 28 in ``net/core/sock.c`` and 29 in
       ``net/core/skbuff.c``
     - The retained helpers observe socket, skb, queue, fragment, and
       allocation state. They perform memory accounting, filter, lock,
       backlog, drop, wake, reference, queue, page, fragment, copying, and
       diagnostic operations. Rust owns admission, selection, ordering,
       rollback, page transfer, truesize calculation, and completion.
     - receive, reason, memory failure, backlog, purge, insertion,
       coalescing, rejection, rollback, trace order, failure matrix,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, seven ordinary export
       declarations, the shared KUnit harness, and eight Rust controls
     - Rust directly defines all seven production entries. C retains
       complete fallback and C-only paths with explicit auditable bodies
       and exactly 57 helpers. The export declarations remain in C
       metadata. All helpers and test controls remain unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, four external-module probes, disassembly, focused,
       adjacent, fallback, concurrency, startup, and negative record
       checks.

Risk: An admission defect can accept a full receive queue, skip a drop,
misclassify protocol-memory or pfmemalloc rejection, or return a wrong drop
reason. A receive or backlog defect can invoke the filter twice, select the
wrong socket lock, publish backlog state before admission, leak a socket
reference, or leave the socket locked on rollback. A queue defect can free
under the original lock, lose an skb, insert at the wrong end, or publish
completion after rollback. A coalescing defect can accept incompatible
ownership, overrun fragment capacity, lose a page reference, compute the
wrong delta, or publish state before destination mutation. A helper or
fallback defect can hide an entry body, duplicate ownership, change an
export class, expose a helper or test control, or move a policy decision
into C.

Exit condition: Remove a row when Rust can own the named socket, skb, queue,
page, fragment, memory, lock, callback, drop, trace, or fallback primitive
without an opaque projection or unguarded shared access. This package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly
define all seven entries, preserve all seven ordinary export classes, retain
exactly 57 helpers in C, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the symbol, disassembly, ABI, focused,
adjacent, documentation, lint, startup, byte-comparison, and package gates.

Native socket error state
-------------------------

:doc:`native-wave7-socket-error-state` directly defines
``sock_error()``, ``sk_error_report()``, ``sock_queue_err_skb()``,
``sock_dequeue_err_skb()``, and ``sock_recv_errqueue()``.

Rust owns active-error collection and clear, report selection, queue capacity
admission, skb ownership and accounting, dequeue and adjacent-error
reconciliation, receive truncation, copy rollback, timestamp and extended
error publication, control-message and flag publication, and destruction.
The four exported entries keep their ordinary exports.
``sock_error()`` remains unexported and never changes ``sk_err_soft``.
The ``socket_option_state`` package keeps ownership of combined ``SO_ERROR``
behavior and calls the direct Rust active-error entry through its retained
value helper.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, skb, error queue, memory, callback, trace, destination, and
       extended-error layouts
     - C shared kernel layouts and retained field access
     - These structures hold active errors, soft errors, receive-memory
       accounting, queue and socket ownership, destructors, destinations,
       error metadata, message state, callbacks, and trace contracts. Rust
       needs these objects to preserve ownership, ordering, and rollback.
     - object audits, collection, report, queue, dequeue, receive, rollback,
       concurrency, and failure cases, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Atomic, callback, trace, queue, ownership, metadata, copy, timestamp,
       and destruction primitives
     - 26 helpers, ten in ``net/core/sock.c`` and 16 in
       ``net/core/skbuff.c``
     - The retained helpers observe active error and family state, perform
       atomic clear and accounting updates, dispatch callbacks and traces,
       lock and mutate the error queue, transfer skb ownership, install the
       destructor, force destinations, copy metadata and messages, publish
       timestamps, and destroy skbs. Rust owns every selection, admission,
       ordering, rollback, publication, and completion decision.
     - active clear, callback, capacity rejection, dequeue reconciliation,
       truncation, copy failure, trace order, failure matrix, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, four ordinary export
       declarations, one unexported direct entry, the shared KUnit harness,
       and eight Rust controls
     - Rust directly defines all five production entries. C retains complete
       fallback and C-only bodies with exactly 26 helpers. The export
       declarations remain in C metadata, and every helper and test control
       remains unexported. The combined ``SO_ERROR`` policy stays with
       ``socket_option_state``.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, four external-module probes, disassembly, focused,
       adjacent, fallback, concurrency, and negative record checks.

Risk: An active-error defect can skip the atomic exchange, clear zero, consume
a soft error, return the wrong sign, or clear another concurrent error. A
report or queue defect can publish in the wrong order, accept a full socket,
take ownership on rejection, omit accounting, or report a dead socket. A
dequeue or receive defect can inspect state outside the lock, select the
wrong adjacent error, corrupt control data, leak an skb, or publish completion
before destruction. A helper or fallback defect can hide an entry body,
duplicate ownership, leak an export, expose a helper or control, or move a
Rust policy into C.

Exit condition: Remove a row when Rust can own the named socket, skb, queue,
memory, error, callback, trace, destination, metadata, copy, timestamp, or
fallback primitive without an opaque projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, preserve the four ordinary
exports and the unexported ``sock_error()`` class, retain exactly 26 helpers
in C, retain complete Fallback, non-direct KASAN, and C-only implementations,
and pass the symbol, disassembly, ABI, focused, adjacent, documentation,
lint, startup, byte-comparison, negative-record, and package gates.

Native socket filter state
--------------------------

:doc:`native-wave7-socket-filter-state` directly defines
``__sk_filter_release()``, ``sk_filter_release_rcu()``,
``sk_filter_release()``, ``__sk_filter_charge()``,
``sk_filter_charge()``, ``sk_filter_uncharge()``,
``__sk_attach_prog()``, ``sk_filter_trim_cap()``,
``sk_attach_filter()``, and ``sk_detach_filter()``.

Rust owns filter memory admission and uncharge, reference transitions, RCU
publication and final release, attachment replacement and rollback, detach
completion, packet admission and hook selection, RCU-protected execution,
trim and drop selection, and user-program preparation order and cleanup.
``sk_filter_trim_cap()`` keeps its ordinary export. ``sk_attach_filter()``
and ``sk_detach_filter()`` keep their GPL-only exports. The other seven
entries remain unexported. The ``socket_receive_queue_state`` package keeps
ownership of socket receive admission and calls the direct Rust
``sk_filter_trim_cap()`` entry.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, filter, BPF program, skb, and RCU layouts
     - C shared kernel layouts and retained field access
     - These structures hold socket ownership, filter and program state,
       references, memory accounting, packet state, callbacks, and RCU
       publication. Rust needs these objects to preserve ownership, ordering,
       and rollback.
     - object audits, lifecycle, attachment, packet, rollback, concurrency,
       and failure cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup,
       and disassembly.
   * - Accounting, reference, BPF, hook, trace, lock, copy, allocation, and
       destruction primitives
     - 34 helpers in ``net/core/filter.c``
     - The retained helpers observe socket and filter state, perform memory
       and reference updates, enter RCU, select hooks, execute and trim BPF
       programs, validate and prepare user programs, and allocate or destroy
       objects. Rust owns every admission, selection, ordering, rollback,
       publication, and completion decision.
     - charge, release, attach, detach, packet, preparation failure, trace
       order, failure matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, one ordinary and two GPL-only
       export declarations, seven unexported direct entries, the shared KUnit
       harness, and eight Rust controls
     - Rust directly defines all ten production entries. C retains complete
       fallback and C-only bodies with exactly 34 helpers. The export
       declarations remain in C metadata. Every helper and test control
       remains unexported. Socket receive admission stays with
       ``socket_receive_queue_state``.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, four external-module probes, disassembly, focused,
       adjacent, fallback, concurrency, startup, and negative record checks.

Risk: A lifecycle defect can decrement too early, skip a final release,
release a program before its last reader, accept a full socket, wrap the
accounting comparison, or leave stale memory accounting after detach. An
attachment defect can replace before charging, uncharge before publication,
publish a locked socket, skip replacement rollback, or detach without
clearing the published state. A packet defect can admit pfmemalloc or hook
failure, run the program twice, omit the socket restore, select the wrong
trim or drop reason, or exit RCU too early. A preparation defect can copy the
wrong byte count, store the wrong length, leave an owned program after
failure, or select the wrong destructor. A helper or fallback defect can hide
an entry body, duplicate ownership, leak an export, expose a helper or
control, or move a Rust policy into C.

Exit condition: Remove a row when Rust can own the named socket, filter, BPF
program, skb, RCU, accounting, hook, callback, copy, allocator, destructor,
or fallback primitive without an opaque projection or unguarded shared
access. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all ten entries, preserve the
ordinary and two GPL-only export classes and seven unexported entries, retain
exactly 34 helpers in C, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the symbol, disassembly, ABI, focused,
adjacent, documentation, lint, startup, byte-comparison, negative-record, and
package gates.

Native socket wake state
------------------------

:doc:`native-wave7-socket-wake-state` directly defines
``sock_def_wakeup()``, ``sock_def_error_report()``,
``sock_def_readable()``, ``sock_def_write_space()``,
``sock_def_write_space_wfree()``, ``sk_send_sigurg()``, and
``sock_wake_async()``.

Rust owns RCU scope, socket-wait observation, sleeper and active-wait tests,
waitqueue selection, writeability admission, memory-barrier placement,
asynchronous flag transitions, SIGIO and SIGURG selection, signal dispatch,
and callback completion. The five default callbacks remain unexported.
``sk_send_sigurg()`` and ``sock_wake_async()`` keep their ordinary exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, socket-wait, waitqueue, file, fasync, and signal layouts
     - C shared kernel layouts and retained field access
     - These structures hold socket ownership, waitqueue heads and flags,
       asynchronous lists, file and signal targets, and RCU publication.
       Rust needs these live objects to preserve wake, signal, and completion
       semantics.
     - object audits, default callbacks, write-space paths, SIGURG, async
       flags, concurrency, and failure cases, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - RCU, waitqueue, writeability, barrier, flag, trace, and signal
       primitives
     - 19 helpers in ``net/core/sock.c``
     - The retained helpers enter and exit RCU, observe socket and waitqueue
       state, wake one of the retained waitqueue sets, test writeability and
       active waiters, perform the post-atomic barrier, clear a wait flag,
       emit the socket trace, and dispatch asynchronous signals. Rust owns
       every admission, mask, signal, barrier, ordering, and completion
       decision.
     - callback trace order, write and SIGURG trace order, async flag
       transitions, failure matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, two ordinary export
       declarations, five unexported direct entries, the shared KUnit harness,
       and eight Rust controls
     - Rust directly defines all seven production entries. C retains complete
       fallback and C-only bodies with exactly 19 helpers. The export
       declarations remain in C metadata. Every helper and test control
       remains unexported. No helper remains in ``net/socket.c``.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, four external-module probes, disassembly, focused,
       adjacent, fallback, concurrency, startup, and negative record checks.

Risk: A wakeup defect can enter RCU too late, wake without a sleeper, choose
the wrong waitqueue mask, omit a synchronous wake, or exit RCU before callback
completion. An asynchronous defect can dispatch without a list, use the wrong
signal or band, ignore a flag transition, or skip the no-space clear. A
writeability defect can admit a full socket, compare the wrong memory total,
place the barrier before publication, or observe the waitqueue outside the
required RCU contract. A SIGURG defect can use an absent file, continue after
dispatch failure, dispatch without the async flag, or read the wait object
outside RCU. A helper or fallback defect can hide an entry body, duplicate a
callback, leak an export, expose a helper or control, or move a wake or signal
decision into C.

Exit condition: Remove a row when Rust can own the named socket, waitqueue,
file, signal, RCU, barrier, trace, flag, signal-dispatch, or fallback primitive
without an opaque projection or unguarded shared access. This package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly
define all seven entries, preserve two ordinary exports and five unexported
entries, retain exactly 19 helpers in C, retain complete Fallback, non-direct
KASAN, and C-only implementations, and pass the symbol, disassembly, ABI,
focused, adjacent, documentation, lint, startup, byte-comparison,
negative-record, and package gates.

Native socket cgroup state
---------------------------

:doc:`native-wave7-socket-cgroup-state` directly defines
``cgroup_sk_alloc()``, ``cgroup_sk_clone()``, ``cgroup_sk_free()``, and
``__receive_sock()``.

Rust owns interrupt-context selection, current-task default-cgroup
acquisition, reference retry, publication order, clone and release reference
pairing, and receive-time network-priority and class update order. All four
entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Cgroup, task, css-set, socket, file, and socket-cgroup-data layouts
     - C shared kernel layouts and retained field access
     - These structures contain the published cgroup pointer, reference
       counts, BPF counter, task css set, socket link, and legacy priority and
       class fields. Rust needs the live objects to preserve reference and
       update semantics.
     - object audits, allocation, clone and release, receive updates,
       concurrency, failure cases, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Cgroup, BPF, RCU, context, lookup, and field primitives
     - 20 helpers in ``kernel/cgroup/cgroup.c`` and ``net/core/sock.c``
     - Thirteen cgroup helpers retain RCU, interrupt queries, root and task
       css-set lookup, cgroup and BPF reference operations, CPU relaxation, and
       cgroup field access. Seven socket helpers retain socket and receive
       field access, file-to-socket lookup, current priority and class
       lookup, and legacy field writes. Rust owns every selection, retry,
       reference pairing, update order, and completion decision.
     - allocation and interrupt trace, clone and release trace, receive trace,
       failure matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, lifecycle composition, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, four unexported direct entries,
       the shared KUnit harness, and nine Rust controls
     - Rust directly defines all four production entries. C retains complete
       fallback and C-only bodies with exactly 20 helpers. Native socket
       lifecycle composition calls the Rust entries directly and removes four
       old C adapters. Every helper and test control remains unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, four external-module probes, disassembly, focused,
       adjacent, fallback, concurrency, startup, and negative record checks.

Risk: An allocation defect can select an interrupted task's cgroup, spin
without relaxing, publish before acquiring a reference, or omit the BPF
pair. A clone or release defect can release BPF state late, drop the cgroup
first, or duplicate ownership. A receive defect can update class before
priority, write non-zero class identity in interrupt context, skip a
non-socket file, or retain a stale css. A helper or fallback defect can hide an entry body,
retain a C policy adapter, leak an export, expose a helper or control, or move
a Rust policy decision into C.

Exit condition: Remove a row when Rust can own the named cgroup, BPF, RCU,
context, css-set, file, priority, class, or fallback primitive without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
four entries, retain 20 helpers in C, replace four native socket-lifecycle
adapters, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the symbol, disassembly, ABI, focused, adjacent,
documentation, lint, startup, byte-comparison, negative-record, and package
gates.

Native IPv4 route lookup state
------------------------------

:doc:`native-wave7-ipv4-route-lookup-state` directly defines
``rt_dst_alloc()``, ``__mkroute_output()``,
``ip_route_output_key_hash_rcu()``, ``ip_route_output_key_hash()``,
``ip_route_output_flow()``, ``__ip_rt_update_pmtu()``,
``ipv4_update_pmtu()``, and ``ipv4_redirect()``.

Rust owns output flow validation, source and device selection, FIB result
interpretation, cache validity and reference acquisition, route construction
decisions, XFRM handoff, PMTU exception decisions, and redirect entry
handling. ``rt_dst_alloc()`` keeps its ordinary export. Four lookup, flow, and
exception entries keep GPL-only exports. Three internal entries remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Route, destination, flow, FIB, device, socket, and packet layouts
     - C shared kernel layouts and retained field operations
     - These structures contain route references, generation and cache state,
       PMTU and exception fields, FIB results, device policy, network-device
       and socket pointers, and packet headers. Rust needs these live objects
       to preserve reference, cache, exception, and callback semantics.
     - object audits, allocation, output lookup, flow and exception paths,
       concurrency, failure cases, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - RCU, reference, FIB, allocation, policy, PMTU, XFRM, and redirect
       primitives
     - 55 helpers in ``net/ipv4/route.c``
     - Ten helpers retain RCU, error-pointer, reference, clock, cache, and
       generation operations. Sixteen retain allocation, field setup, address
       and device policy, and device selection. Thirteen retain FIB
       resolution, result access, and exception access. Sixteen retain route
       construction, statistics, PMTU, packet parsing, XFRM, and redirect
       operations. Rust owns every admission, validation, cache, reference,
       rollback, and completion decision.
     - output and failure-lookup trace, exception and redirect paths, failure
       matrix, KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, five original export
       declarations, eight direct entries, the shared KUnit harness, and
       eight Rust controls
     - Rust directly defines all eight production entries. C retains complete
       fallback and C-only bodies with exactly 55 helpers. The export
       declarations remain in C metadata. Every helper and test control
       remains unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, focused, fallback, concurrency, startup, and disassembly.

Risk: An allocation or construction defect can publish the wrong generation,
flags, type, PMTU state, callback, cache, nexthop, or route reference. A
lookup or flow defect can skip policy validation, use the wrong FIB result,
enter RCU too late, transfer an incorrect output interface to XFRM, or release
a route while XFRM still owns the destination. A PMTU or redirect defect can
ignore a locked or smaller MTU, update outside RCU, skip a multipath nexthop,
change exception expiry, or release a route before completion. A helper or
fallback defect can hide an entry body, change an export class, expose a
helper or control, or move route policy into C.

Exit condition: Remove a row when Rust can own the named route, FIB, device,
reference, cache, PMTU, XFRM, redirect, or fallback primitive without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
eight entries, preserve five original exports and three unexported entries,
retain exactly 55 helpers in C, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, focused,
fallback, documentation, lint, startup, byte-comparison, and package gates.

Native IPv6 route lookup state
------------------------------

:doc:`native-wave7-ipv6-route-lookup-state` directly defines
``ip6_dst_alloc()``, ``rt6_lookup()``, ``ip6_route_lookup()``,
``ip6_pol_route()``, ``ip6_route_input_lookup()``, ``ip6_route_input()``,
``ip6_route_output_flags()``, ``ip6_update_pmtu()``, ``ip6_redirect()``,
``ip6_pol_route_lookup()``, ``ip6_pol_route_input()``,
``ip6_pol_route_output()``, and ``__ip6_rt_update_pmtu()``.

Rust owns route allocation, FIB callback dispatch, cached and per-CPU route
selection, reference acquisition, input next-header flow setup, output policy
selection, PMTU exception decisions, redirect handling, rollback, and
completion. ``ip6_dst_alloc()`` and ``rt6_lookup()`` keep ordinary exports.
Seven lookup, input, output, PMTU, and redirect entries keep GPL-only
exports. Four callback and internal PMTU entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Route, destination, flow, FIB, nexthop, device, socket, tunnel, packet,
       and IPv6-header layouts
     - C shared kernel layouts and retained field operations
     - These structures contain route references, FIB nodes and results,
       nexthop and device policy, PMTU and exception fields, socket addresses,
       tunnel metadata, packet headers, and callback state. Rust needs these
       live objects to preserve reference, cache, exception, and packet
       semantics.
     - object audits, allocation, route lookup, input and output selection,
       exception and redirect paths, concurrency, failure recovery, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - RCU, reference, FIB, allocation, input-output policy, PMTU, and
       redirect primitives
     - 72 helpers in ``net/ipv6/route.c``
     - Twenty helpers retain RCU, references, allocation, null-route access,
       and per-CPU synchronization. Twenty-four retain FIB traversal, rule
       dispatch, cache and per-CPU route operations, and field access.
       Nineteen retain address, socket, packet, tunnel, dissector, multipath,
       and destination-attachment operations. Nine retain PMTU exception and
       redirect operations. Rust owns every admission, validation, cache,
       reference, rollback, and completion decision.
     - route and allocation traces, input and output paths, exception and
       redirect paths, failure matrix, adjacent suites, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and startup.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, nine original export
       declarations, thirteen direct entries, the shared KUnit harness, and
       eight Rust controls
     - Rust directly defines all thirteen production entries. C retains
       complete fallback and C-only bodies with exactly 72 helpers. The export
       declarations remain in C metadata. Every helper and test control
       remains unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, focused, fallback, adjacent, concurrency, startup, and
       disassembly.

Risk: A callback or selection defect can use the wrong FIB leaf, skip a
backtrack, choose a stale cache, omit a reference, enter or exit RCU at the
wrong point, or publish an incorrect per-CPU result. An input or output defect
can use the wrong strict or no-reference flags, skip tunnel or multipath flow
state, or attach a packet destination incorrectly. A PMTU or redirect defect
can use the wrong address tuple or mark, ignore MTU bounds, match the wrong
multipath nexthop, change expiry, or release a route before completion. A
helper or fallback defect can hide an entry body, change an export class,
expose a control, or move route policy into C.

Exit condition: Remove a row when Rust can own the named route, FIB, device,
reference, cache, input-output, packet, PMTU, redirect, or fallback primitive
without an opaque projection or unguarded shared access. This package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly
define all thirteen entries, preserve nine original exports and four
unexported entries, retain exactly 72 helpers in C, retain complete
Fallback, non-direct KASAN, and C-only implementations, and pass the symbol,
disassembly, focused, fallback, adjacent, documentation, lint, startup,
byte-comparison, and package gates.

Native GRO aggregate state
--------------------------

:doc:`native-wave7-gro-aggregate-state` directly defines
``__gro_flush()``, ``gro_find_receive_by_type()``,
``gro_find_complete_by_type()``, ``gro_receive_skb()``,
``napi_gro_frags()``, ``gro_init()``, ``gro_cleanup()``,
``skb_gro_receive()``, ``skb_gro_receive_list()``, ``gro_complete()``,
``__gro_flush_chain()``, ``gro_list_prepare()``,
``gro_try_pull_from_frag0()``, ``gro_flush_oldest()``,
``dev_gro_receive()``, ``gro_skb_finish()``, ``napi_reuse_skb()``,
``napi_frags_finish()``, and ``napi_frags_skb()``.

Rust owns flow comparison, merge admission, packet accounting, bucket and
bitmask state, reverse completion order, normal receive batching, callback
selection, final release selection, NAPI reuse, and fragment receive.
``__gro_flush()``, ``gro_find_receive_by_type()``,
``gro_find_complete_by_type()``, ``gro_receive_skb()``, and
``napi_gro_frags()`` keep ordinary exports. Fourteen callback, merge,
completion, and internal entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Packet, shared-info, GRO bucket, NAPI, offload, and device layouts
     - C shared kernel layouts and retained field operations
     - These structures contain packet ownership, fragment storage, device
       metadata, checksum and GSO state, callback state, bucket links, and
       NAPI handoff. Rust needs these live objects to preserve comparison,
       merge, flush, reuse, and release semantics.
     - object audits, merge and receive paths, fragment and flush paths,
       concurrency, failure recovery, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - RCU, offload traversal, callback dispatch, list, bucket, and release
       primitives
     - 120 helpers in ``net/core/gro.c``
     - Helpers retain RCU locking, offload traversal, raw indirect calls,
       list publication, bucket bits, normal receive handoff, NAPI IDs,
       packet release, callback fields, tracepoints, and layout access.
       Rust owns every admission, ordering, merge, flush, rollback, and
       completion decision. Protocol callback wrappers retain the original
       recursion limit.
     - receive and merge traces, failure matrix, adjacent network suites,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and startup.
   * - Fragment merge, NAPI reuse, Ethernet extraction, and strict frame
       behavior
     - Retained merge, reuse, fragment, and layout helpers
     - Helpers retain fragment copying, stolen-head merge, linear pull,
       reserve restoration, VLAN and timestamp reset, Ethernet type
       translation, malformed-packet diagnostics, and final release
       primitives. Rust selects tail, stolen-head, fragment-list, normal,
       held, merged, consumed, or reusable paths and checks size and
       ownership limits.
     - merge, fragment, NAPI reuse, failure, concurrency, strict 2048-byte
       frames, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, five original export
       declarations, nineteen direct entries, the shared KUnit harness, and
       eight Rust controls
     - Rust directly defines all nineteen production entries. C retains
       complete fallback and C-only bodies with exactly 120 helpers. Six
       original static fallback entries retain local linkage and use
       ``noinline`` so every selected implementation remains audit-visible.
       The export declarations remain in C metadata. Every helper and test
       control remains unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, focused, fallback, adjacent, concurrency, startup, and
       disassembly.

Risk: A comparison defect can merge different devices, VLANs, MAC headers,
metadata, sockets, conntrack state, traffic-control extensions, or PSP state.
An admission defect can mix page-pool packets, accept zero-copy packets,
ignore flush state, exceed GRO size limits, or publish a packet into a full
bucket. An accounting defect can count segments twice, miss a tail update,
leave the wrong truesize, retain socket ownership, or release a packet that
is still in a fragment list. An offload or callback defect can enter RCU late,
select the wrong callback, mishandle callback progress, or run callback
recursion policy in Rust. A reuse or fragment defect can reuse a pfmemalloc
packet, misrestore headroom, omit a slow-GRO reset, pull a malformed Ethernet
header without rollback, lose protocol state, or free a merged packet before
its fragment owner finishes. A helper or fallback defect can hide an entry
body, change an export class, expose a control, or move GRO policy into C.

Exit condition: Remove a row when Rust can own the named packet, GRO, NAPI,
callback, fragment, release, or fallback primitive without an opaque
projection or unguarded shared access. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all nineteen
entries, preserve five ordinary exports and fourteen unexported entries,
retain exactly 120 helpers in C, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, focused,
fallback, adjacent, documentation, lint, startup, byte-comparison, and
package gates.

Native GSO segment state
------------------------

:doc:`native-wave7-gso-segment-state` directly defines
``skb_eth_gso_segment()``, ``skb_mac_gso_segment()``,
``__skb_gso_segment()``, ``skb_gso_validate_network_len()``,
``skb_gso_validate_mac_len()``, ``skb_segment_list()``, and
``skb_segment()``.

Rust owns protocol selection, length validation, feature admission,
fragment-list conversion, partial-segment planning, output composition,
fragment and data accounting, rollback, socket-ownership transfer, and
completion. Three dispatch entries keep ordinary exports. Both validation
entries and both composition entries keep GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Packet, shared-info, offload, device, and GSO callback layouts
     - C shared kernel layouts and retained field operations
     - These structures contain packet ownership, fragment storage, offload
       registration, checksum and GSO metadata, header offsets, and data
       length. Rust needs these live objects to preserve dispatch,
       validation, composition, accounting, and release semantics.
     - object audits, dispatch and validation cases, segment-list and partial
       composition cases, concurrency, failure recovery, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - RCU, offload, protocol, header, feature, and packet primitives
     - 33 ``rust_helper_gso_*`` helpers in ``net/core/gso.c``
     - Helpers retain RCU read sections, offload traversal and callback
       invocation, protocol and feature lookup, MAC-header removal and
       restoration, packet pull and push, callback fields, and error-pointer
       construction. Rust owns every protocol, admission, ordering, and
       rollback decision.
     - dispatch and validation cases, failure matrix, adjacent GSO cases,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Packet storage, copies, checksums, fragments, linearization, and release
     - 56 ``rust_helper_gso_*`` helpers in ``net/core/skbuff.c``
     - Helpers retain allocation, clone, copy, reference, and free
       primitives, checksum and data movement, fragment descriptors and
       references, linearization, header copying, length and truesize
       fields, socket ownership, and diagnostics. Rust selects normal,
       partial, fragment-list, copy, checksum, shared, or rollback paths.
     - segment-list and partial composition cases, concurrency, failure
       recovery, strict 2048-byte frames, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, seven original export
       declarations, seven direct entries, and eight Rust controls
     - Rust directly defines all seven production entries. C retains
       complete fallback and C-only bodies with exactly 89 helpers. The
       export declarations remain in C metadata. Every helper and test
       control remains unexported.
     - eight builds, strict package frames, object and helper audits, KUnit
       isolation, focused, fallback, adjacent, concurrency, startup, and
       disassembly.

Risk: A dispatch defect can choose the wrong offload callback, omit an RCU
scope, lose MAC-header restoration, or return the wrong error. A validation
defect can omit a transport or tunnel span or skip a fragment-list member. A
planning or composition defect can accept an incompatible partial plan, link a
failed allocation, alias shared fragments, misaccount data or truesize,
linearize after publication, or free an owned packet. A helper or fallback
defect can hide an entry body, change an export class, expose a control, or
move GSO planning into C.

Exit condition: Remove a row when Rust can own the named packet, offload,
header, fragment, composition, release, or fallback primitive without an
opaque projection or unguarded shared access. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
seven entries, preserve three ordinary exports and four GPL-only exports,
retain exactly 89 helpers in C, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, focused,
fallback, adjacent, documentation, lint, startup, byte-comparison, and
package gates.

Native netfilter verdict state
------------------------------

:doc:`native-wave7-netfilter-verdict-state` directly defines
``nf_hook_slow()`` and ``nf_hook_slow_list()``.

Rust owns hook traversal, verdict classification, drop-error mapping,
packet consumption, queue continuation, packet-list ownership movement,
failure cleanup, and completion order. Both entries keep ordinary exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Hook-entry, hook-state, packet, and list layouts
     - C shared kernel layouts and retained field operations
     - These structures contain flexible hook arrays, callback pointers and
       private data, packet references and list links, and per-packet hook
       state. Rust needs these live objects to preserve callback, ownership,
       and ordering semantics.
     - object audits, forward and start-index cases, list traversal,
       queue recovery, concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Callback, release, queue, list, and diagnostic primitives
     - Nine ``rust_helper_nf_verdict_*`` helpers in ``net/netfilter/core.c``
     - One helper reads the entry count, one invokes the callback, one
       invokes the queue path, one releases a dropped packet, one emits the
       invalid-verdict diagnostic, and four perform list initialization,
       removal, append, and restoration. Rust owns every verdict
       classification, error-mapping, continuation, failure-cleanup, and
       ordering decision.
     - direct and list verdict cases, injected queue recovery, invalid
       verdict, ordered traces, concurrency, adjacent hook tests, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, two original export
       declarations, two direct entries, and nine Rust controls
     - Rust directly defines both production entries. C retains complete
       fallback and C-only bodies with exactly nine helpers. The export
       declarations remain in C metadata. Every helper and test control
       remains unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A verdict defect can skip a retained hook, return a wrong drop error,
continue after a terminal queue result, or release a stolen packet. A
traversal defect can start at the wrong index or accept before all entries
finish. A list defect can restore a consumed packet, reverse accepted order,
or lose accepted packets after a failure. A helper or fallback defect can
hide an entry body, change an export class, expose a control, or move verdict
policy into C.

Exit condition: Remove a row when Rust can own the named verdict, traversal,
queue, packet, list, failure, or fallback primitive without an opaque
projection or unguarded shared access. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define both entries,
preserve two ordinary exports, retain exactly nine helpers in C, retain
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
symbol, disassembly, focused, fallback, adjacent, documentation, lint,
startup, byte-comparison, external-module, and package gates.

Native netfilter conntrack state
--------------------------------

:doc:`native-wave7-netfilter-conntrack-state` directly defines
``nf_conntrack_find_get()``, ``nf_conntrack_tuple_taken()``,
``nf_conntrack_hash_check_insert()``, ``__nf_conntrack_confirm()``,
``nf_ct_delete()``, and ``nf_ct_kill_acct()``.

Rust owns lookup and retry, expired-entry recovery, tuple collision, hash
chain limits, insertion publication, clash resolution, confirmation order,
deletion rollback, accounting-assisted kill, reference transfer, and
completion order. All six production entries keep GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Conntrack, tuple, zone, hash, extension, packet, and event layouts
     - C shared kernel layouts and retained field operations
     - These structures contain the conntrack lifecycle, directional tuple
       nodes, zone selection, reference count, status, timeout, extension
       storage, packet attachment, and event-cache state. Rust needs these
       live objects to preserve lookup, publication, rollback, and release.
     - object audits, lookup and lifecycle cases, collision and confirmation
       cases, deletion failure, concurrency, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Locking, hash-list, tuple, zone, reference, status, and time primitives
     - 49 ``rust_helper_nf_ct_*`` helpers in
       ``net/netfilter/nf_conntrack_core.c``
     - Helpers retain RCU, bottom-half, bucket-lock, generation, random,
       ordering, hash-list traversal, tuple and zone comparison, reference
       atomics, status transitions, and timestamp access. Rust selects every
       retry, limit, key comparison, expiry transition, and ordering point.
     - lookup, expiry, insertion, chain-limit, confirmation, clash, deletion,
       failure recovery, concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Packet, hash-maintenance, accounting, event, and C GC consumer bridges
     - 20 ``rust_helper_nf_ct_*`` helpers plus the unexported Rust recovery
       entry used by retained C GC callers
     - Helpers retain packet attachment, hash-node insertion and removal,
       expectation removal, accounting, statistics, helper destruction,
       event caching and delivery, dying-list insertion, and event work.
       Native C GC and early-drop callers enter the unexported Rust recovery
       entry. Rust owns every publication and rollback decision.
     - packet-reference transfer, accounting-assisted kill, delete failure,
       repeated deletion, GC recovery, event-disabled release, concurrency,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, six original GPL export
       declarations, six direct entries, and ten Rust controls
     - Rust directly defines all six production entries and the internal
       recovery entry. C retains complete fallback and C-only bodies with
       exactly 69 helpers. The original export declarations remain in C
       metadata. The internal recovery entry, every helper, and every test
       control remain unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A layout mismatch can corrupt tuple, zone, status, or reference state.
A lookup or collision defect can close RCU early, miss reply-zone fallback,
report an identical original flow as taken, or keep an expired entry. A chain
defect can apply the wrong limit, test the limit before a key, leak a bucket
lock, or publish an unconfirmed object. A clash or confirmation defect can
merge unlike flow state, publish before status, double-release a loser, or
omit drop accounting. A deletion defect can leave one hash direction linked,
skip failed-event rollback, or transfer a reference twice. A helper or
fallback defect can expose a boundary symbol or move conntrack policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
six production entries and the internal recovery entry, preserve six
GPL-only exports, retain exactly 69 helpers in C, retain complete Fallback,
non-direct KASAN, and C-only implementations, and pass the symbol,
disassembly, focused, fallback, adjacent, documentation, lint, startup,
byte-comparison, external-module, and package gates.

Native block-mq request state
-----------------------------

:doc:`native-wave7-blk-mq-request-state` directly defines
``blk_mq_alloc_request()``, ``blk_mq_alloc_request_hctx()``,
``blk_mq_start_request()``, ``blk_mq_complete_request_remote()``,
``blk_mq_complete_request()``, ``__blk_mq_end_request()``,
``blk_mq_end_request()``, and ``blk_mq_free_request()``.

Rust owns cache admission, queue entry, cached and batched allocation, tag
retry order, active-request accounting, start publication, local and remote
completion selection, request accounting, end-I/O dispatch, reference
release, and final tag return. Five entries keep ordinary exports. Three keep
GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request, queue, hardware-context, tag, plug, scheduler, timer, and
       completion layouts
     - C shared kernel layouts and retained field operations
     - These structures contain request ownership, queue and context maps,
       tag arrays, plug caches, timeouts, completion callbacks, and reference
       counts. Rust needs these live objects to preserve allocation,
       publication, completion, and release order.
     - object audits, allocation and cache cases, specified-hctx cases,
       lifecycle and end-I/O cases, concurrency, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - Plug, queue, tag, timer, integrity, and start primitives
     - 34 ``rust_helper_blk_mq_request_*`` helpers in
       ``block/blk-mq.c``
     - Helpers retain current-plug and request-list operations, queue and
       context selection, atomic queue-flag tests, request field
       initialization, active counts, tag selection integration, sleep and
       prefetch, timestamps, trace and QoS entry, timeout arming, integrity
       preparation, and poll-cookie writes. Rust owns cache acceptance, retry,
       rollback, and publication decisions.
     - allocation, cache, batch, hardware-context, start, failure recovery,
       concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Completion, packet advancement, accounting, callback, and release
       primitives
     - 24 ``rust_helper_blk_mq_request_*`` helpers plus five internal Rust
       bridges
     - Helpers retain CPU topology and IPI, softirq, and direct callback
       primitives plus zone and scheduler finish, QoS completion, reference
       drop, crypto and power-management release, scheduler restart,
       statistics, accounting, state access, diagnostics, and the narrow
       ``blk_update_request()`` packet/BIO boundary. Retained C caller paths
       enter five unexported Rust bridges. Rust owns completion locality,
       accounting order, end-I/O ownership, and final release.
     - completion and end-I/O cases, failure recovery, ordered trace,
       concurrency, adjacent tag and queue tests, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, five ordinary and three GPL-only
       export declarations, eight direct entries, and seven Rust controls
     - Rust directly defines all eight production entries. C retains
       complete fallback and C-only bodies with exactly 58 helpers. The
       original export declarations remain in C metadata. Every helper,
       internal bridge, and test control remains unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A layout mismatch can corrupt queue, tag, plug, timer, or reference
state. An allocation or cache defect can accept the wrong host type, wait in
a no-wait path, leak a queue reference, or retain a failed late-init tag. A
start or completion defect can publish state too early or select the wrong
IPI, softirq, or direct path. An end or release defect can lose an end-I/O
owner, duplicate accounting, or release a request twice. A helper or fallback
defect can expose a boundary symbol or move request policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
eight entries, preserve five ordinary exports and three GPL-only exports,
retain exactly 58 helpers in C, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, focused,
fallback, adjacent, documentation, lint, startup, byte-comparison,
external-module, and package gates.

Native block-mq scheduler state
-------------------------------

:doc:`native-wave7-blk-mq-scheduler-state` directly defines
``blk_mq_sched_mark_restart_hctx()``, ``__blk_mq_sched_restart()``,
``blk_mq_sched_dispatch_requests()``, ``blk_mq_sched_bio_merge()``,
``blk_mq_sched_try_insert_merge()``, ``blk_mq_sched_reg_debugfs()``,
``blk_mq_sched_unreg_debugfs()``, ``blk_mq_free_sched_tags()``,
``blk_mq_free_sched_res()``, ``blk_mq_free_sched_res_batch()``,
``blk_mq_free_sched_ctx_batch()``, ``blk_mq_alloc_sched_ctx_batch()``,
``blk_mq_alloc_sched_tags()``, ``blk_mq_alloc_sched_res()``,
``blk_mq_alloc_sched_res_batch()``, ``blk_mq_init_sched()``,
``blk_mq_sched_free_rqs()``, and ``blk_mq_exit_sched()``.

Rust owns restart publication, residual dispatch priority, scheduler and
software-queue selection, dispatch budgets, merge admission, request and tag
ordering, tag and resource allocation, batch rollback, debugfs ordering,
scheduler publication, callback order, and final release. Two entries keep
GPL-only exports. The other sixteen remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request, queue, context, hardware-context, elevator, tag, list, and
       XArray layouts
     - C shared kernel layouts and retained field operations
     - These structures contain scheduler callbacks, request-list ownership,
       dispatch and software-queue selection, tag maps, batch contexts, and
       scheduler resource records. Rust needs these live objects to preserve
       selection, publication, rollback, and teardown order.
     - object audits, restart and dispatch cases, merge cases, resource and
       initialization cases, concurrency, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Restart, list, context-lock, dispatch-budget, tag, stop, quiesce, and
       dispatch-selection primitives
     - 32 ``rust_helper_blk_mq_scheduler_*`` helpers in
       ``block/blk-mq-sched.c``
     - Helpers retain bit, barrier, time, and reschedule checks, list
       operations, context selection and locks, dispatch-selection access,
       budget acquisition and release, driver-tag lookup, stopped and
       quiesced checks, and shared-tag classification. Rust owns every
       priority, retry, limit, merge, budget, and selection decision.
     - restart, residual, multi-hctx, software-queue, merge, failure
       recovery, concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Resource allocation, rollback, XArray, debugfs, and diagnostic
       primitives
     - 17 ``rust_helper_blk_mq_scheduler_*`` helpers
     - Helpers retain default request depth, scheduler-tag and context
       allocation, XArray insertion and lookup, lock assertion, once warning,
       and debugfs locking and registration. Rust owns tag-map layout,
       scheduler-data allocation policy, batch rollback order, callback
       publication, debugfs order, and final release.
     - resource, resource-batch, initialization, exit, failure recovery,
       ordered trace, concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, two GPL-only export
       declarations, eighteen direct entries, and seven Rust controls
     - Rust directly defines all eighteen production entries. C retains
       complete fallback and C-only bodies with exactly 49 helpers. The
       original export declarations remain in C metadata. Every helper,
       control, and the sixteen other entries remain unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A layout mismatch can corrupt request lists, dispatch selection,
context mapping, tag maps, or scheduler resource ownership. A dispatch defect
can prioritize scheduler work over residual flushes, reuse a budget token, or
violate software-queue round-robin order. A resource or lifecycle defect can
leak partial tag maps, release scheduler data with the wrong type, mis-order
batch rollback, publish a partial scheduler, or clear a live callback mapping
too early. A helper or fallback defect can expose a boundary symbol or move
scheduler policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
eighteen entries, preserve two GPL-only exports, retain exactly 49 helpers in
C, retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the symbol, disassembly, focused, fallback, adjacent, documentation,
lint, startup, byte-comparison, external-module, and package gates.

Native elevator switch state
----------------------------

:doc:`native-wave7-elevator-switch-state` directly defines
``elv_register()``, ``elv_unregister()``, ``elevator_alloc()``,
``elv_update_nr_hw_queues()``, ``elevator_set_default()``,
``elevator_set_none()``, ``elv_iosched_store()``, and
``elv_iosched_show()``.

Rust owns registry lookup and duplicate admission, object initialization,
sysfs selection, module-reference handoff, the two-stage switch, scheduler
publication, old and new ownership, rollback, and final release. Rust also
defines three unexported callbacks used by retained kobject and sysfs
metadata. Two entries keep GPL-only exports. The other six remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request queue, tag set, gendisk, elevator, resource, ``io_cq``, list,
       kobject, type, attribute, sysfs-entry, mutex, and slab-cache layouts
     - C shared kernel layouts and retained field operations
     - These objects store scheduler names, callbacks, resource ownership,
       lock state, kobject and sysfs metadata, and queue flags. Rust needs
       them to preserve selection, publication, rollback, and release order.
     - object audits, allocation, registry, switch, rollback, queue-count,
       concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Registry, object-layout, allocation, embedding, and flag primitives
     - 19 ``rust_helper_elevator_switch_*`` helpers in ``block/elevator.c``
     - Helpers retain registry storage and list nodes, type references,
       elevator storage, kobject-type selection, sysfs-mutex and hash
       initialization, embedded object recovery, and flag storage. Rust owns
       duplicate, reference, allocation, embedding, and lifetime policy.
     - registry, allocation, switch, failure, rollback, update, concurrency,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Lock, queue-lifecycle, cache, registration, module, trace, output, and
       callback primitives
     - 25 ``rust_helper_elevator_switch_*`` helpers plus three internal Rust
       callbacks
     - Helpers retain lock assertions, I/O-context clearing, conditional
       warnings, queue freeze state and flags, shared cache size and
       alignment, cache and kobject registration ABI, attribute creation,
       module requests, name copy and strip, trace, warning, and sysfs output.
       The retained C kobject and sysfs metadata enters the three Rust
       callbacks. Rust owns validation, selection, publication, callback
       admission, and cleanup order.
     - registration cache, sysfs output, store errors, trace, callback,
       rollback, failure recovery, concurrency, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, two GPL-only export
       declarations, eight direct entries, three callbacks, 44 helpers, and
       13 Rust controls
     - Rust directly defines all eight production entries and owns the named
       state machines. C retains complete fallback and C-only bodies with
       exactly 44 helpers. The original export declarations remain in C
       metadata. Every callback, helper, control, and the six other entries
       remain unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A layout mismatch can corrupt queue flags, scheduler callback state,
kobject and sysfs storage, type references, or resource ownership. A
registration defect can admit a duplicate name, leak an ``io_cq`` cache, or
retire a cache too early. A switch defect can publish a partial scheduler,
free old and new resources under the wrong owner, or release a type reference
twice. A helper or fallback defect can expose a boundary symbol or move
elevator policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
eight entries and three internal callbacks, preserve two GPL-only exports,
retain exactly 44 helpers in C, retain complete Fallback, non-direct KASAN,
and C-only implementations, and pass the symbol, disassembly, focused,
fallback, adjacent, documentation, lint, startup, byte-comparison,
external-module, and package gates.

Native request timeout state
----------------------------

:doc:`native-wave7-request-timeout-state` directly defines
``__blk_mq_requeue_request()``, ``blk_mq_requeue_request()``,
``blk_mq_requeue_work()``, ``blk_mq_kick_requeue_list()``,
``blk_mq_delay_kick_requeue_list()``, ``blk_mq_rq_timed_out()``,
``blk_mq_req_expired()``, ``blk_mq_handle_expired()``,
``blk_mq_check_expired()``, ``blk_mq_timeout_work()``,
``blk_abort_request()``, ``blk_rq_timeout()``, and ``blk_add_timer()``.

Rust owns requeue reset and insertion order, requeue and flush list
selection, rolling timeout scan admission, callback results,
earliest-deadline tracking, timer replacement, queue cleanup, abort ordering,
and timeout clamping. Three entries keep ordinary exports and
``blk_abort_request()`` keeps its GPL-only export. The other nine remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request, queue, hardware-context, tag-set, tag-map, list, timer,
       workqueue, per-CPU reference, and completion layouts
     - C shared kernel layouts and retained field operations
     - These objects store request state, deadlines, list links, queue and
       hardware-context storage, tag iteration state, timers, work items, and
       queue references. Rust needs them to preserve requeue and timeout order.
     - object audits, requeue, timer, abort, timeout scan, concurrency,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Time, rounding, timer, callback, and workqueue primitives
     - 18 ``rust_helper_request_timeout_*`` helpers in
       ``block/blk-timeout.c``
     - Helpers retain request timeout and deadline fields, jiffies, wraparound
       comparison, rounding, maximum timeout, timer state and update, callback
       ABI, and work scheduling. Rust owns timeout selection, guard clearing,
       replacement policy, abort ordering, and scan decisions.
     - timer, callback, abort, failure recovery, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - Requeue, list, lock, insertion, and queue primitive operations
     - 34 ``rust_helper_request_timeout_*`` helpers in ``block/blk-mq.c``
     - Helpers retain tag release, tracing, QoS delivery, state access,
       scheduler notification, requeue locking and list mutation, work and
       queue recovery, insertion dispatch, queue running, tag iteration,
       quiesce waiting, reference publication, and hardware iteration. Rust
       owns destination, priority, publication, callback, and cleanup policy.
     - requeue work, timeout scan, callback, failure recovery, concurrency,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Complete fallback, export metadata, KUnit harness, and isolation
     - Complete C fallback and C-only bodies, three ordinary exports, one
       GPL-only export, 13 direct entries, 52 helpers, and seven Rust controls
     - C retains complete fallback and C-only bodies with exactly 52 helpers.
       The original export declarations remain in C metadata. Every helper,
       control, and the nine other entries remain unexported.
     - eight builds, strict package frames, object audits, KUnit isolation,
       focused, fallback, adjacent, concurrency, startup, and disassembly.

Risk: A layout mismatch can corrupt request state, list links, deadlines,
timer state, or queue references. A requeue defect can change recovery order
or insert a request into the wrong queue. A timeout defect can skip, duplicate,
or delay callback recovery. A helper or fallback defect can expose a boundary
symbol or move timeout policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
thirteen entries, preserve three ordinary exports and one GPL-only export,
retain
exactly 52 helpers in C, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the symbol, disassembly, focused, fallback,
adjacent, documentation, lint, startup, byte-comparison, external-module, and
package gates.

Native block throttle state
---------------------------

:doc:`native-wave7-block-throttle-state` directly defines
``throtl_pd_alloc()``, ``throtl_pd_init()``, ``throtl_pd_online()``,
``throtl_pd_offline()``, ``throtl_pd_free()``, ``tg_release()``,
``tg_update_carryover()``, ``tg_conf_updated()``, ``blk_throtl_init()``,
``throtl_pending_timer_fn()``, ``blk_throtl_dispatch_work_fn()``,
``blk_throtl_cancel_bios()``, ``__blk_throtl_bio()``, and
``blk_throtl_exit()``.

Rust owns throttle-group allocation, rollback, lifecycle, online and offline
state, carryover signs, configuration publication, queue activation and
teardown, hierarchical service-tree order, BPS and IOPS charging, slice
replenishment, dispatch timing, cancellation order, timer and work
publication, and final release. All fourteen entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Throttle group, policy, service-queue, qnode, bio-list, queue, timer,
       work, and reference layouts
     - C shared kernel layouts and retained field operations
     - These objects store policy data, rate limits, slices, nested service
       queues, qnodes, bio lists, pending-tree nodes, timers, work, and queue
       ownership. Rust needs them to preserve hierarchical throttle order.
     - object audits, admission, carryover, lifecycle, cancellation,
       concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Allocation, list, tree, queue-reference, and cancellation primitives
     - ``rust_helper_block_throttle_*`` helpers in
       ``block/blk-throttle.c``
     - Helpers retain allocation, statistics initialization and release,
       qnode and bio-list operations, red-black insertion and removal, queue
       references, queue-lock sections, descendant walks, and error
       completion. Rust owns queue choice, insertion order, charging, tree
       decisions, cancellation traversal, and rollback.
     - BPS, IOPS, FIFO, cancellation, carryover, failure recovery, SMP4
       workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Time, arithmetic, timer, workqueue, bio, plug, and diagnostic primitives
     - ``rust_helper_block_throttle_*`` helpers in
       ``block/blk-throttle.c``
     - Helpers retain jiffies, wraparound comparisons, rounding, multiply and
       divide behavior, timer state and update, work initialization and
       publication, queue freeze and quiesce, bio flags and submission, and
       trace diagnostics. Rust owns limits, slices, waits, dispatch policy,
       timer selection, and teardown order.
     - carryover, pending timer, work dispatch, failure recovery, trace
       capture, KASAN, KCSAN, and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, fourteen unexported entries,
       86 helpers, and seven Rust controls
     - C retains complete fallback and C-only bodies with exactly 86 helpers.
       Every production entry, helper, and control remains unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent block suites, startup, strict frames, object audits,
       and module rejection probes.

Risk: A lifecycle defect can retain a qnode reference, release a group before
its timer stops, reuse throttle data after activation failure, or move work
state under the wrong lock. A tree or queue defect can break round-robin
fairness, dispatch from the wrong direction, or corrupt the pending tree. A
rate defect can apply the wrong carryover sign, use mismatched overflow
semantics, overcharge a limit, or resume too early. A helper or fallback
defect can release a bio before removal, move policy into C, or expose an
unexported boundary symbol.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
fourteen entries, retain exactly 86 helpers in each direct C class, preserve
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
symbol, disassembly, focused, fallback, adjacent, documentation, lint,
startup, strict-frame, external-module, and package gates.

Native gendisk lifecycle state
------------------------------

:doc:`native-wave7-gendisk-lifecycle-state` directly defines
``__alloc_disk_node()``, ``__blk_alloc_disk()``, ``add_disk_final()``,
``__add_disk()``, ``add_disk_fwnode()``, ``device_add_disk()``,
``blk_report_disk_dead()``, ``__blk_mark_disk_dead()``,
``blk_mark_disk_dead()``, ``__del_gendisk()``, ``disable_elv_switch()``,
``del_gendisk()``, ``disk_release()``, and ``put_disk()``.

Rust owns disk allocation and rollback order, device-number publication,
registration rollback, hidden and visible publication, partition death
reporting, removal ordering, queue drain and freeze decisions, elevator
switch serialization, queue ownership cleanup, reference release, and final
release. Four entries keep ordinary exports, two keep GPL-only exports, and
eight remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Gendisk, block-device, request-queue, device, bdi, kobject, and xarray
       layouts
     - C shared kernel layouts and retained conversions
     - These objects store block-device identity, queue ownership, device
       presentation, backing-device state, xarray partitions, and callback
       metadata. Rust needs the layouts to preserve allocation and removal
       order.
     - allocation, registration, removal, death, trace, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - Allocation, initialization, xarray, reference, and device-model
       primitives
     - ``rust_helper_gendisk_lifecycle_*`` helpers in ``block/genhd.c``
     - Helpers retain allocator calls, bioset and bdi lifetime, bdev and inode
       references, xarray operations, mutex and lockdep initialization,
       device add and delete, kobject creation and release, sysfs links,
       extended-minor allocation, and backing-device registration. Rust owns
       ordering, rollback selection, publication timing, and failure recovery.
     - allocation, duplicate rollback, failure recovery, hidden lifecycle,
       SMP4 workers, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Queue, block, drain, integrity, throttle, and final-release primitives
     - ``rust_helper_gendisk_lifecycle_*`` helpers in ``block/genhd.c``
     - Helpers retain queue flags and references, registration and teardown,
       freeze and drain operations, throttling cancellation, integrity
       synchronization, rq-qos exit, trace removal, partition callbacks,
       statistics, and final block-device release. Rust owns every deadline,
       ordering, ownership, and rollback decision.
     - non-hidden removal, death transition, MQ lifecycle, trace, failure
       recovery, strict frames, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, fourteen entries, four ordinary
       exports, two GPL-only exports, 106 helpers, and seven Rust controls
     - C retains complete fallback and C-only bodies with exactly 106
       helpers. The original export declarations remain in C metadata. Eight
       unexported entries, every helper, and every control remain unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent block suites, startup, strict frames, object audits,
       and module rejection probes.

Risk: An allocation defect can leak a queue or bdi reference or free a
partially initialized xarray. A registration defect can reverse rollback
order, publish an extended minor too early, or leave a device registered.
A removal defect can report under the open mutex, start drain twice, skip
queue synchronization, or release a queue kobject early. A final-release
defect can invoke ``free_disk`` for an unregistered disk, free the disk
before its block device, double-drop a queue reference, or move policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
fourteen entries, retain exactly 106 helpers in each direct C class, preserve
four ordinary and two GPL-only exports, retain complete Fallback, non-direct
KASAN, and C-only implementations, and pass the symbol, disassembly, focused,
fallback, adjacent, documentation, lint, startup, strict-frame,
external-module, and package gates.

Native component framework state
--------------------------------

:doc:`native-wave7-component-framework-state` directly defines
``component_compare_of()``, ``component_release_of()``,
``component_compare_dev()``, ``component_compare_dev_name()``,
``component_match_add_release()``, ``component_match_add_typed()``,
``component_master_add_with_match()``, ``component_master_del()``,
``component_master_is_bound()``, ``component_unbind_all()``,
``component_bind_all()``, ``component_add_typed()``, ``component_add()``, and
``component_del()``.

Rust owns match allocation, growth, callback release, and array release,
aggregate and component publication, lookup, duplicate admission, devres
group ordering, aggregate bring-up, forward bind, reverse unbind,
partial-bind rollback, forced removal, and final release. Two entries keep
ordinary exports and twelve keep GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Aggregate, component, match, and match-array layouts
     - C shared kernel layouts and retained conversions
     - These objects store component identity, aggregate ownership, match
       callback metadata, duplicate state, and list linkage. Rust needs the
       layouts to preserve admission, ordering, and release policy.
     - match lifecycle, master lifecycle, typed duplicates, failure recovery,
       trace, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Entity lists, recursive mutex, allocation, and diagnostics
     - ``rust_helper_component_framework_*`` helpers in
       ``drivers/base/component.c``
     - Helpers retain list traversal and mutation, recursive mutex
       acquisition, allocator calls, warnings, and log delivery. Rust owns
       every traversal policy, publication decision, rollback selection, and
       failure recovery.
     - complete assembly, incomplete assembly, failure recovery, typed
       duplicates, SMP4 workers, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Devres, device-model, debugfs, and match callback ABI
     - ``rust_helper_component_framework_*`` helpers and the fixed unexported
       ``component_match_devres_release()`` callback
     - Helpers retain devres group transactions, device and firmware-node
       matching, debugfs registration, callback delivery, and callback release.
       Rust owns group order, callback invocation, publication, and teardown.
     - match lifecycle, bind rollback, forced removal, failure recovery,
       trace, strict frames, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, fourteen entries, two ordinary
       exports, twelve GPL-only exports, 49 helpers, one callback, and seven
       Rust controls
     - C retains complete fallback and C-only bodies with exactly 49 helpers.
       The original export declarations remain in C metadata. Every helper,
       callback, and control remains unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent driver suites, startup, strict frames, object audits,
       and module rejection probes.

Risk: An allocation or publication defect can retain an unreachable component
in a match, expose an incomplete aggregate, or leak a devres group. A lookup
or duplicate defect can attach one component to the wrong aggregate or skip a
required component. A bind or rollback defect can leave an aggregate bound
after partial failure or invoke an unbind callback for an unbound component.
A removal or helper defect can remove a component while its aggregate remains
bound, free a component before match detachment, expose the callback or
helpers, or move ordering policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation,
or policy without an opaque C projection. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all fourteen
entries, retain exactly 49 helpers in each direct C class, retain two ordinary
and twelve GPL-only exports, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the symbol, disassembly, focused, fallback,
adjacent, documentation, lint, startup, strict-frame, external-module, and
package gates.

Native generic power-domain state
---------------------------------

:doc:`native-wave7-power-domain-state` directly defines
``pm_genpd_add_device()``, ``pm_genpd_remove_device()``,
``pm_genpd_add_subdomain()``, ``pm_genpd_remove_subdomain()``,
``pm_genpd_remove()``, ``dev_pm_genpd_set_next_wakeup()``,
``dev_pm_genpd_get_next_hrtimer()``, ``dev_pm_genpd_synced_poweroff()``,
``dev_pm_genpd_set_hwmode()``, ``dev_pm_genpd_get_hwmode()``,
``dev_pm_genpd_rpm_always_on()``, ``dev_pm_genpd_is_on()``,
``dev_pm_genpd_suspend()``, and ``dev_pm_genpd_resume()``.

Rust owns device admission and removal validation, attach and detach ordering,
CPU-mask propagation, device and subdomain counters, link publication and
rollback, hierarchy cleanup, hardware-mode cache rollback, wakeup and runtime
always-on publication, and synchronous parent-before-child transitions. All
fourteen entries keep GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device, domain, link, timing, and governor layouts
     - C shared power-domain layouts and retained conversions
     - These objects store device identity, counters, CPU masks, power states,
       cached modes, link endpoints, governor timing, and list linkage. Rust
       needs stable layouts to preserve admission, ordering, and rollback.
     - device lifecycle, hardware state, subdomain lifecycle, domain removal,
       failure recovery, trace, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       startup, and disassembly.
   * - Global and domain locks, lists, atomics, allocation, and diagnostics
     - ``rust_helper_power_domain_*`` helpers in ``drivers/pmdomain/core.c``
     - Helpers retain mixed mutex and spinlock selection, nested locking,
       list and atomic mutation, allocation, warnings, and logging. Rust owns
       lock order, traversal policy, counter decisions, and rollback choice.
     - device lifecycle, subdomain lifecycle, domain removal, failure
       recovery, SMP4 workers, KASAN Native, KCSAN, and PREEMPT_RT.
   * - QoS, OPP, callbacks, debugfs, workqueues, and system-power policy
     - ``rust_helper_power_domain_*`` helpers and the unexported synchronous
       Rust bridges
     - Helpers retain QoS and OPP calls, hardware and lifecycle callbacks,
       debugfs, work cancellation, and system-power predicates. Rust owns
       callback admission, cache rollback, and parent or child transition
       order.
     - wakeup state, hardware state, synchronous suspend and resume, failure
       recovery, trace, strict frames, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, fourteen GPL-only entries, 55
       helpers, seven Rust bridges, seven Rust controls, and one KUnit C
       bridge
     - C retains complete fallback and C-only bodies with exactly 55 helpers.
       C metadata keeps all fourteen GPL-only export declarations. Every
       helper, bridge, control, and KUnit bridge remains unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent driver suites, startup, strict frames, object audits,
       and module rejection probes.

Risk: An admission or removal defect can publish device state before attach or
QoS completion, retain a CPU bit, free a domain with a provider, device, or
child link, remove a busy subdomain, or leak a link endpoint. A hardware or
synchronous defect can publish a new cache after failed callback work, lock
parent and child domains in the wrong order, change status before counts
permit it, or expose a partially powered hierarchy. A helper or boundary
defect can move rollback policy into C, change an export class, or expose a
helper, bridge, or control.

Exit condition: Remove a row when Rust can own its named layout, operation, or
policy without an opaque C projection. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all fourteen
entries, retain exactly 55 helpers in each direct C class, retain fourteen
GPL-only exports, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the symbol, disassembly, focused, fallback,
adjacent, documentation, lint, startup, strict-frame, external-module, and
package gates.

Native device attribute-group state
-----------------------------------

:doc:`native-wave7-device-attribute-group-state` directly defines 19 sysfs
and device attribute-group entries. Rust owns visibility and admission,
ordered file creation, update replacement, named directory publication,
merge and batch rollback, device group and special attribute order, managed
resource ownership, and final removal. Eleven public entries remain GPL-only.
Eight internal entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Attribute, attribute-group, binary-attribute, kobject, kernfs, device,
       devres, and callback layouts
     - Shared C layouts and retained field-access helpers
     - These objects hold visibility callback unions, attribute arrays,
       directory and file nodes, device class and type lists, special
       attribute descriptors, physical-location data, and devres callbacks.
       Rust needs stable projections for order and rollback.
     - creation, visibility, binary size, update, batch and merge rollback,
       device order, managed release, SMP4 workers, KASAN Native, KCSAN,
       PREEMPT_RT, and disassembly.
   * - Group callback dispatch, ownership, sysfs-file and kernfs primitives,
       and diagnostics
     - ``rust_helper_device_attr_group_*`` helpers in
       ``fs/sysfs/group.o``
     - Helpers retain callback ABI selection, ownership lookup, regular and
       binary creation, name removal, reference operations, duplicate notices,
       permission validation, and debug formatting. Rust owns visibility,
       admission, indexes, order, and rollback.
     - visibility, const and binary callbacks, update, duplicate rejection,
       all 19 failure gates, trace order, SMP4 workers, strict frames,
       KASAN Native, KCSAN, and PREEMPT_RT.
   * - Device predicates, special files, physical location, devres, and
       logging
     - ``rust_helper_device_attr_group_*`` helpers in
       ``drivers/base/core.o`` and one KUnit-only devres bridge
     - Helpers retain device group fields, online and removable predicates,
       firmware-link supplier condition, special file creation and removal,
       ACPI physical-location acquisition and free, devres allocation, pointer
       storage, registration, allocation release, and diagnostics. Rust owns
       order, partial rollback, resource ownership, and final release.
     - device lifecycle, removable rollback, failure recovery, trace order,
       adjacent driver-core suites, KASAN Native, KCSAN, PREEMPT_RT, and
       strict frames.
   * - Complete C fallback, C-only bodies, inline module wrappers, export
       metadata, KUnit harness, and isolation
     - Complete C bodies, 11 GPL-only entries, eight internal entries, 51
       helpers, eight Rust controls, and one KUnit C bridge
     - C retains complete implementations and the inline
       ``device_add_group()`` and ``device_remove_group()`` module ABI
       projections. All internal entries, helpers, controls, and the bridge
       remain unexported.
     - eight formal builds, three auxiliary tests, focused and fallback KUnit,
       adjacent suites, startup, strict frames, object audits, export checks,
       and module rejection probes.

Risk: A visibility or callback-index defect can expose or omit the wrong
attribute, create a hidden directory, or change permissions. An update or
rollback defect can re-add before removal, retain files from a failed group or
merge, remove preceding groups in source order, or leak directory references.
A device defect can publish groups or special files in the wrong order, skip
partial rollback, free physical-location data at the wrong point, publish a
devres before creation succeeds, or skip final removal. A boundary defect can
export an internal symbol, drop a GPL class, break the module inline wrapper,
or move policy into C.

Exit condition: Remove a row when Rust can own its layout projection operation
or policy without an opaque C helper. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all 19 entries,
retain exactly 51 helpers, preserve 11 GPL-only and eight internal entry
classes, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the focused, fallback, adjacent, diagnostic, startup,
strict-frame, external-module, lint, documentation, and package gates.

Native device uevent state
--------------------------

:doc:`native-wave7-device-uevent-state` directly defines
``kobject_uevent_env()``, ``kobject_uevent()``, ``kobject_synth_uevent()``,
``dev_uevent_filter()``, ``dev_uevent_name()``, and ``dev_uevent()``.

Rust owns kset lookup, suppression and filtering, subsystem selection,
environment assembly and caller insertion, add and remove flags, modalias
removal, sequence publication, network and usermode-helper selection,
synthetic parsing, device callback ordering, and failure cleanup. Both public
kobject entries keep GPL-only exports. The other four entries remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Kobject, kset, environment, namespace, and device layouts
     - C shared layouts and retained field access
     - These objects hold hierarchy links, callback tables, environment
       pointers, namespaces, device identity, bus and class relationships,
       driver pointers, device numbers, and list or lock state. Rust needs
       stable layouts to preserve lookup, publication, and callback order.
     - event assembly, suppression and filter, device callbacks, network
       selection, full device events, failure recovery, trace, KASAN Native,
       KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Allocation, variable formatting, atomics, locks, and raw state
     - ``rust_helper_device_uevent_*`` helpers in
       ``lib/kobject_uevent.c`` and ``drivers/base/core.c``
     - Helpers retain zeroed allocation, path allocation, variadic field
       formatting, sequence atomics, add and remove raw state, namespace
       lookup, subsystem references, driver-list locking, and diagnostics.
       Rust owns traversal, admission, field order, state publication, and
       rollback choice.
     - event assembly, modalias removal, failure recovery, SMP4 workers,
       KASAN Native, KCSAN, PREEMPT_RT, and disassembly.
   * - Netlink, usermode-helper, device-node, devres, and callback ABI
     - ``rust_helper_device_uevent_*`` helpers and two KUnit-only C bridges
     - Helpers retain netlink and helper delivery, device-node allocation,
       user-namespace identity conversion, OF and lifecycle callbacks, and
       logging. Rust owns delivery selection, ownership transfer, callback
       order, and error choice.
     - synthetic parsing, device callbacks, network selection, full device
       events, failure recovery, trace, strict frames, KASAN Native, KCSAN,
       and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, six entries, two GPL-only
       exports, four unexported entries, 83 helpers, nine Rust controls, and
       two KUnit C bridges
     - C retains complete fallback and C-only bodies with exactly 83 helpers.
       C metadata keeps both GPL-only export declarations. Every helper,
       unexported entry, control, and KUnit bridge remains unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent driver suites, startup, strict frames, object audits,
       and module rejection probes.

Risk: A lookup or admission defect can publish a suppressed event, drop a
valid event, omit a parent kset, or publish fields before eligibility. An
assembly or parsing defect can change field order, omit caller variables,
publish add or sequence state early, retain modalias data, accept malformed
synthetic input, or leak a temporary environment. A delivery defect can
select the wrong network target, enter the helper for a non-initial
namespace, or double-free transferred state. A device callback defect can
skip the retained driver lock, use the wrong subsystem, change callback
order, or omit identity and OF data. A boundary defect can change an export
class, expose private state, incomplete the fallback, or move policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation, or
policy without an opaque C projection. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all six
entries, retain exactly 83 helpers in each direct C class, preserve two
GPL-only and four unexported entry classes, retain complete Fallback,
non-direct KASAN, and C-only implementations, and pass the symbol,
disassembly, focused, fallback, adjacent, documentation, lint, startup,
strict-frame, external-module, and package gates.

Native firmware loader state
----------------------------

:doc:`native-wave7-firmware-load-state` directly defines 30 firmware-loader
state entries. Rust owns state and wait selection, lookup batching, reference
publication and final release order, assignment rollback, pending and batched
abort propagation, fallback admission, usermode-helper lock order, sysfs
publication and cleanup, and timeout restoration. All 30 entries remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Firmware request, state, cache, and sysfs layouts
     - C shared layouts and retained field access
     - These objects hold completion, reference, list, cache, payload, paged
       page, timeout, pending, device, parent, class, and owner fields. Rust
       needs stable layouts to preserve wait and release order.
     - state transitions, lookup batching, assignment, abort and pending,
       sysfs wait, full fallback, four-worker concurrency, failure recovery,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Allocation, references, lists, locks, cache entries, and payloads
     - ``rust_helper_firmware_load_*`` helpers in
       ``drivers/base/firmware_loader/main.o``
     - Helpers retain request allocation and release, kref operations, paged
       and raw payload release, cache and global locks, list operations,
       cache-entry publication, devres names, and page-data transfer. Rust
       owns admission, ordering, rollback, and final selection.
     - lookup batching, assignment, final release, failure recovery, SMP4
       workers, KASAN Native, KCSAN, PREEMPT_RT, and disassembly.
   * - Security, helper locks, sysfs devices, callbacks, and diagnostics
     - ``rust_helper_firmware_load_*`` helpers in
       ``drivers/base/firmware_loader/fallback.o`` and ten KUnit-only C
       bridges
     - Helpers retain pending lists, timeout configuration, security callback
       dispatch, usermode-helper locks, instance creation, device add, delete,
       put, suppression, uevent dispatch, and logging. Rust owns policy and
       cleanup order.
     - policy and timeouts, terminal sysfs checks, sysfs wait and cleanup,
       full fallback, failure recovery, trace, strict frames, KASAN Native,
       KCSAN, and PREEMPT_RT.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C fallback and C-only bodies, 30 unexported entries, 79
       helpers, eight Rust controls, and ten KUnit C bridges
     - C retains complete fallback and C-only bodies with exactly 79 helpers
       in each native direct C class. Every entry, helper, control, and bridge
       remains unexported.
     - eight formal builds, three auxiliary test builds, focused KUnit,
       fallback, adjacent firmware and driver suites, startup, strict frames,
       object audits, and module rejection probes.

Risk: A state or wait defect can publish status early, retain a pending link,
wake waiters in the wrong order, or select the wrong error. A lookup or
release defect can batch a partial request, expose a non-cacheable request,
leak a reference, remove a live object, unlock twice, or free payload and name
in the wrong order. An assignment or abort defect can publish firmware data
before ownership is stable, duplicate devres or cache state, re-abort a
terminal request, or abort the wrong pending group. A fallback defect can
bypass admission, retain the usermode-helper lock, delete an unpublished
device, publish uevent state while suppressed, select the wrong timeout, or
free a device before list detachment. A boundary defect can export private
state, omit a complete fallback body, or move policy into C.

Exit condition: Remove a row when Rust can own its named layout, operation, or
policy without an opaque C projection. This package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all 30
entries, retain exactly 79 helpers in each direct C class, preserve all 30
entries as unexported, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the symbol, disassembly, focused, fallback,
adjacent, documentation, lint, startup, strict-frame, external-module, and
package gates.

Native driver asynchronous-probe state
--------------------------------------

:doc:`native-wave7-driver-async-probe-state` directly defines ten
asynchronous-probe policy, attachment, scheduling, and completion entries.
Rust owns boot-option policy, preferred, forced, command-line, default, and
module admission, synchronous-first and asynchronous-second scans, async-slot
publication, occupied and stale-device rejection, scheduling-failure retry,
device, runtime-PM, scheduler, and subsystem reference ownership, completion
order, and device-lock release. The two public entries remain GPL-only. The
eight internal entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device, driver-private, device-private, subsystem, module, and callback
       layouts
     - C shared layouts and retained field access
     - These objects hold dead, driver, bound, async-driver, parent,
       probe-type, owner, subsystem, and runtime-PM state. Rust needs stable
       projections to preserve admission, stale checks, and release order.
     - policy selection, synchronous and asynchronous attachment, occupied
       and stale slots, failure retry, concurrency, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Device and parent locks, references, bus iteration, callbacks,
       deferred admission, runtime PM, and diagnostics
     - ``rust_helper_driver_async_probe_*`` helpers in
       ``drivers/base/dd.o``
     - Helpers retain lock selection, device references, bus scans, match
       and probe callback dispatch, deferred queue admission, runtime PM,
       and logging. Rust owns policy, scan phase, slot admission, retry, and
       ownership order.
     - synchronous and asynchronous passes, deferred and error paths,
       occupied-driver lock release, scheduling-failure retry, SMP4 workers,
       KASAN Native, KCSAN, PREEMPT_RT, and strict frames.
   * - Subsystem reference, asynchronous scheduling, and KUnit-only state
     - Three subsystem helpers, two scheduling helpers, and one KUnit-only C
       bridge
     - Helpers acquire and release the bus subsystem reference, read
       ``drivers_autoprobe``, and schedule the retained asynchronous
       callbacks. Rust holds the subsystem reference across both passes and
       schedules only after slot admission and unlock. The test bridge
       observes package state and forces scheduling failure.
     - initial probing, two-pass retry, scheduling failure, failure
       injection, trace order, strict frames, and cross-configuration KUnit.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C bodies, two GPL-only entries, eight internal entries, 42
       helpers, eight Rust controls, and one KUnit C bridge
     - C retains complete implementations and the original export
       declarations. Every internal entry, helper, control, and bridge
       remains unexported.
     - eight formal builds, three auxiliary tests, focused and fallback KUnit,
       adjacent suites, startup, strict frames, object audits, export checks,
       and external-module rejection probes.

Risk: A policy or scan defect can admit or probe the wrong driver, skip a
synchronous retry, or change deferred and error order. A slot defect can
overwrite an async slot, publish while a driver exists, schedule after
rejected admission, or retain the device lock. A reference defect can leak or
double-release a device, runtime-PM, scheduler, or subsystem reference. A
completion defect can probe a stale device, request runtime-PM idle early, or
record completion before release. A boundary defect can export a private
symbol, drop a GPL class, expose a helper or control, or move policy into C.

Exit condition: Remove a row when Rust can own its layout projection,
operation, or policy without an opaque C helper. This package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production directly define all
ten entries, retain exactly 42 helpers, preserve two GPL-only and eight
internal entry classes, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the focused, fallback, adjacent, diagnostic,
startup, strict-frame, external-module, lint, documentation, and package
gates.

Native epoll watch state
------------------------

:doc:`native-wave7-epoll-watch-state` directly defines ten eventpoll watch
transaction, insertion, modification, removal, close, and release entries.
Rust owns descriptor transaction order, duplicate and missing results,
ADD/DEL/MOD selection, exclusive validation, quota and attachment rollback,
poll-hook installation, readiness publication, watched-file cleanup, two-pass
eventpoll teardown, reference decisions, and final release order. All ten
entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Eventpoll, epitem, wait-entry, queue-anchor, control-context, and
       poll-queue layouts
     - Shared C layouts and retained field access
     - These objects hold RB-tree and ready-list links, file reverse links,
       event masks, waitqueue state, references, locks, topology scratch
       storage, and poll callback context. Rust needs stable projections to
       preserve publication and release order.
     - ADD/DEL/MOD, readiness, close cleanup, topology rejection, concurrency,
       KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Descriptor, file, poll, topology, tree, list, lock, RCU, allocator, and
       wakeup primitives
     - ``rust_helper_epoll_watch_*`` helpers in ``fs/eventpoll.c``
     - Helpers retain file pins and predicates, wakeup masks, nested topology
       locking and path checks, slab and quota accounting, reverse links,
       RB-tree and list operations, references, callbacks, waitqueue and
       wakeup-source operations, scheduling, and diagnostics. Rust owns every
       selection, rollback, publication, and lifetime decision.
     - add/modify/delete, duplicate and missing lookup, quota, attachment,
       reverse path, wakeup and poll failures, readiness, SMP4 workers, KASAN
       Native, KCSAN, and PREEMPT_RT.
   * - File-close, two-pass teardown, and final-release ordering
     - Six helpers, the retained C close and poll callbacks, and the unexported
       KUnit bridge
     - Helpers pin and detach a closing file, visit and remove tree items,
       resume NAPI, destroy locks, release accounting, unregister wakeup
       sources, and perform the final RCU free. Rust orders callback
       quiescence before tree removal and final release only after the last
       reference decision. The test bridge observes exact live state.
     - watched-file close, eventpoll close, failure rollback, failure
       injection, trace order, strict frames, and cross-configuration KUnit.
   * - Complete C fallback, C-only bodies, export metadata, KUnit harness, and
       isolation
     - Complete C bodies, ten unexported entries, 61 helpers, four Rust
       controls, and one KUnit C bridge
     - C retains complete implementations without export declarations. Every
       entry, helper, control, and bridge remains unexported, and Fallback,
       non-direct KASAN, and C-only keep complete behavior.
     - eight formal builds, three auxiliary tests, focused and fallback KUnit,
       adjacent suites, startup, strict frames, object audits, export checks,
       and external-module rejection probes.

Risk: A transaction or insertion defect can accept duplicate state, publish
before attachment, retain quota or a reverse link, invert wakeup-source and
poll registration, or leak a file or eventpoll reference. A removal or close
defect can free an item before callback quiescence, erase the wrong node,
invert the two drain passes, or free before RCU readers. A boundary defect
can export a private symbol, omit a helper, move policy into C, or leave
Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all ten entries, retain exactly 61 helpers,
preserve all entries as unexported, retain complete Fallback, non-direct
KASAN, and C-only implementations, and pass the focused, fallback, adjacent,
failure, startup, strict-frame, external-module, lint, documentation, and
package gates.

Native usermode-helper state
----------------------------

:doc:`native-wave7-usermode-helper-state` directly defines sixteen
usermode-helper setup, execution, dispatch, completion, disable-depth,
read-lock, and capability-policy entries. Rust owns setup field order, path
admission, running-helper accounting, disable publication and timeout
rollback, read-lock retry and timeout retention, wait-mode and completion
ownership, killable recovery, synchronous and asynchronous execution state,
signal and credential ordering, final cleanup, and monotonic capability
intersection. Three public entries remain ordinary exports, three public
read-lock entries remain GPL-only, and ten internal entries remain
unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request, credential, workqueue, completion, rwsem, waitqueue, and
       sysctl layouts
     - Shared C layouts and retained field access
     - These objects hold randomized-layout fields, completion ownership,
       callback pointers, wait entries, running and disable state, capability
       masks, worker links, and sysctl descriptions. Rust needs stable field
       projection to preserve publication and release order.
     - setup, execution wait modes, work completion, disable and read-lock,
       capability policy, concurrency, KASAN Native, KCSAN, PREEMPT_RT
       lockdep, startup, and disassembly.
   * - Allocation, workqueue, thread, wait, credential, signal, exec, exit,
       lock, completion, atomic, and wakeup primitives
     - ``rust_helper_umh_*`` helpers in ``kernel/umh.c``
     - Helpers retain allocation and deallocation, work initialization and
       queueing, task creation and waiting, signal actions, current-task
       updates, credential preparation, commit, abort, and intersection,
       initramfs and exec, job exit, rwsem, wait queues, scheduling, freezer,
       completion, atomic ordering, exchange, and wake operations. Rust owns
       every admission, retry, rollback, publication, and lifetime decision.
     - null and empty paths, setup and combined execution, all wait modes,
       init and exec failure, killable recovery, disable timeout, freezer
       wakeup, SMP4 workers, KASAN Native, KCSAN, and PREEMPT_RT.
   * - Static-path policy, sysctl parsing, early-init registration, and KUnit
       observation
     - Static-path and sysctl helpers, ``init_umh_sysctls()``, and the
       unexported KUnit bridge
     - Helpers retain compile-time static-path selection, generic ctl-table
       numeric parsing, and capability checks. Rust owns the capability
       policy and intersection. ``init_umh_sysctls()`` only occupies the
       early-initcall registration boundary, while the test bridge observes
       exact retained state and invokes isolated work and lifecycle actions.
     - empty-path recovery, sysctl read and monotonic write policy, failure
       injection, trace order, strict frames, and cross-configuration KUnit.
   * - Complete C fallback, C-only bodies, export metadata, helpers, controls,
       and isolation
     - Complete C bodies, three ordinary exports, three GPL-only exports, ten
       internal entries, 58 helpers, four Rust controls, and one KUnit C
       bridge
     - C retains complete implementations and original export declarations.
       Every internal entry, helper, Rust control, and bridge remains
       unexported. Fallback, non-direct KASAN, and C-only retain complete
       behavior with no native helper.
     - eight formal builds, three auxiliary tests, focused and fallback KUnit,
       adjacent suites, startup, strict frames, object audits, export checks,
       and external-module probes.

Risk: A disable or read-lock defect can publish without serialized ownership,
admit helpers after disable, lose timeout remainder, omit a freezer point, or
return with the wrong rwsem ownership. An execution defect can lose or
double-free a request, hang killable recovery, dispatch the wrong wait mode,
skip cleanup, invert SIGCHLD restoration, commit credentials after init
failure, record the wrong process result, or bypass capability checks and
monotonic intersection. A boundary defect can change an export class, leak a
helper or control, move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all sixteen entries, retain exactly 58 helpers,
preserve three ordinary and three GPL-only public classes, keep ten internal
entries unexported, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the focused, fallback, adjacent, failure, startup,
strict-frame, external-module, lint, documentation, and package gates.

Native key lifecycle state
--------------------------

:doc:`native-wave7-key-lifecycle-state` directly defines thirteen key
lifecycle entries. Rust owns quota reservation and rollback, serial lookup and
reference admission, preparse and type-callback order, construction
serialization, positive and negative state publication, keyring restriction
and edit commit order, notification, authorization invalidation, expiry and GC
scheduling, create/update selection, update publication, timeout, revocation,
invalidation, generic payload transfer, final reference accounting, and final
graveyard cleanup. Eleven entries remain ordinary exports, one entry remains
GPL-only, and one internal entry remains unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Randomized key, key-user, key-type, preparsed-payload, restriction,
       index-key, assoc-array-edit, RB-tree, list, and GC layouts
     - Shared C layouts and retained field access
     - These objects hold randomized-layout fields, per-user quota and RB-tree
       state, callback pointers, preparse ownership, keyring edits, serial and
       graveyard links, and GC work and timer state. Rust needs stable field
       projection to preserve state and release ordering.
     - quota and payload, lookup and release, construction, create/update,
       timeout/revoke/invalidate, final GC, concurrency, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, startup, and disassembly.
   * - Key allocation, key-type registry, keyring link edits, restrictions,
       permissions, LSM callbacks, notifications, and type callbacks
     - Retained C allocation and registry entries and
       ``rust_helper_key_lifecycle_*`` helpers in ``security/keys/key.c``
     - Helpers retain slab and description allocation, LSM allocation and
       post-create hooks, random serial insertion, key-user and domain-tag
       ownership, key-type registration, assoc-array link and restriction
       operations, permission and type callbacks, notifications, and
       diagnostics. Rust owns every lifecycle selection, rollback,
       publication, and release decision.
     - allocation and link failure, permissions, restrictions, positive and
       negative construction, updates, failure injection, SMP4 workers,
       KASAN Native, KCSAN, and PREEMPT_RT.
   * - Locks, references, state transitions, flags, time, GC scheduling,
       graveyard cleanup, and KUnit observation
     - Shared primitives, 94 helpers, and the focused KUnit-only C harness
     - Helpers retain serial, construction, user-quota, and nested key
       semaphore operations, reference and bit transitions, memory ordering,
       wakeup, time, timer/workqueue scheduling, watcher removal, security and
       description release, zeroing, and slab release. Rust orders construction
       and update rollback, first revocation and invalidation, final-reference
       accounting, and graveyard cleanup. The focused harness observes exact
       retained state.
     - timeout and invalidation, final GC, all 23 failure and rollback gates,
       trace order, strict frames, and cross-configuration KUnit.
   * - Complete C fallback, C-only bodies, export metadata, controls, and
       isolation
     - Complete C bodies, eleven ordinary lifecycle exports, one GPL-only
       export, one internal entry, 94 helpers, and five Rust controls
     - C retains complete implementations and original export declarations.
       The GC entry, every helper, and every control remain unexported.
       Fallback, non-direct KASAN, and C-only retain complete behavior with no
       native helper or control.
     - eight formal builds, three auxiliary tests, focused and fallback KUnit,
       adjacent suites, startup, strict frames, object audits, export checks,
       and external-module probes.

Risk: A quota or reference defect can publish a length before quota succeeds,
accept overflow, return quota twice, admit a dead reference, free a live key,
or schedule GC before final-user publication. A construction or update defect
can serialize after state publication, commit a restricted link, leak or
double-free preparse ownership, invert notification and expiry order, commit
a failed update, or leave an edit, lock, type reference, or count behind. A
revocation, invalidation, or GC defect can invoke a callback twice, move the
earliest revocation time, destroy a negative payload, release accounting
before the type callback, return a key user or tag too early, or free a
watcher-visible object. A boundary defect can change an export class, leak a
helper or control, move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all thirteen entries, retain exactly 94 helpers,
preserve eleven ordinary and one GPL-only public classes, keep the GC entry
unexported, retain complete Fallback, non-direct KASAN, and C-only
implementations, and pass the focused, fallback, adjacent, failure, startup,
strict-frame, external-module, lint, documentation, and package gates.

Native BPF program reference state
----------------------------------

:doc:`native-wave7-bpf-program-ref-state` directly defines nineteen BPF
program reference and release entries. Rust owns reference arithmetic,
zero-to-one acquisition, fd and type admission, stable ID lookup, final-put
deferral, RCU mode selection, unload ordering, exported free scheduling, final
auxiliary and JIT cleanup, and allocation release. Seven entries remain
GPL-only exports, twelve entries remain unexported, one retained entry remains
an ordinary export, and two retained entries remain GPL-only exports.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Program, auxiliary, file, work, RCU, and fd-wrapper layouts
     - Shared C layouts and ``rust_helper_bpf_prog_*`` field projections
     - These objects contain shared program and auxiliary allocations, file
       handles, embedded work and RCU heads, referenced map/BTF/module and JIT
       state, and callback ownership. Rust needs stable field projection and
       container conversion to order final release.
     - reference, fd, IDR, final-put, release, concurrency, failure and
       rollback cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Program allocation, IDR and fd publication, and file operations
     - C ``bpf_prog_alloc()``, ``bpf_prog_alloc_id()``,
       ``bpf_prog_free_id()``, ``bpf_prog_new_fd()``,
       ``bpf_prog_get_fd_by_id()``, ``bpf_prog_fops``, and
       ``bpf_prog_get_type_path()``
     - Allocation, serial allocation and retirement, fd creation, inode path
       lookup, and the vtable ABI are publication boundaries outside the
       selected reference state machines. Rust calls their narrow operations
       but owns reference acquisition, fd admission, lookup locking, iterator
       retry, and final unreference.
     - invalid fd, wrong program type, offload rejection, dead-ID retry,
       publication and removal, final release, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - Runtime selection, JIT, and external resource teardown
     - Retained C operations, 75 ``rust_helper_bpf_prog_*`` helpers, and
       ``bpf_prog_select_runtime()``
     - Helpers retain atomics, spinlocks, fd/file handles, IDR operations,
       workqueue, RCU and tasks-RCU scheduling, diagnostic observation, and
       destruction of kallsyms, line-info, kfunc, context, map, BTF, module,
       security, user, perf, cgroup, struct-ops, device, stream, callchain,
       trampoline, multi-function JIT, auxiliary, per-CPU, and allocation
       state. Rust owns the order, selection, and rollback decisions.
     - normal and IRQ-disabled final put, sleepable and trampoline RCU
       selection, child and free-only release, all 19 entry gates and four
       rollback gates, trace ordering, strict frames, and all eight build
       classes.
   * - Complete C fallback, C-only bodies, export metadata, controls, and
       isolation
     - Complete C bodies, seven GPL-only exports, two retained GPL-only
       exports, one retained ordinary export, twelve internal entries, 75
       helpers, five Rust controls, and one KUnit C bridge
     - C retains complete implementations and original export declarations.
       The internal entries, every helper, every Rust control, and the KUnit
       bridge remain unexported. Fallback, non-direct KASAN, and C-only retain
       complete behavior with no native helper or control.
     - eight formal builds, four auxiliary builds, focused and fallback KUnit,
       four adjacent suites, 16 startup checks, strict frames, object audits,
       export checks, and 36 external-module probes.

Risk: A reference or admission defect can race zero-to-one acquisition,
return a dead program, leak an fd handle, bypass type or offload admission, or
drop a live reference. A lookup defect can retain the IDR lock, stop on a dead
entry, or return without a reference. A final-put or free defect can lose
hardirq deferral, select the wrong grace-period mode, release protected
metadata before protected readers finish, invert unload observation and ID
retirement, release destination, token, map, BTF, trampoline, JIT, auxiliary,
or per-CPU state too early, or free a live program. A boundary defect can
change an export class, expose a private symbol, retain a C tail-call adapter,
move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all nineteen entries, retain exactly 75 helpers,
preserve the seven GPL-only lifecycle exports, one retained ordinary export,
and two retained GPL-only exports, keep twelve internal entries unexported,
retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the focused, fallback, adjacent, failure, startup, strict-frame,
external-module, lint, documentation, and package gates.

Native BPF map lifecycle state
------------------------------

:doc:`native-wave7-bpf-map-lifecycle-state` directly defines thirteen BPF map
reference and final-release entries. Rust owns reference arithmetic,
zero-to-one admission, fd validation, IDR iteration, user-reference release,
final-put deferral, grace-period selection, callback ordering, and final map
cleanup. Four entries remain GPL-only exports, ``bpf_map_get()`` remains an
ordinary export with its ``BPF_INTERNAL`` namespace restriction, and eight
entries remain unexported.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Map, operation, file, IDR, work, RCU, and fd-wrapper layouts
     - Shared C layouts and ``rust_helper_bpf_map_lifecycle_*`` field
       projections
     - These objects contain shared map, operation, file, user, and callback
       state, embedded work and RCU heads, retained resource pointers, and
       container ownership. Rust needs stable field projection and container
       conversion to preserve reference and final-release ordering.
     - reference, fd, IDR, final-put, release, concurrency, failure and
       rollback cases, KASAN Native, KCSAN, PREEMPT_RT lockdep, startup, and
       disassembly.
   * - Map allocation, IDR and fd publication, syscall validation, and file
       operations
     - C allocation and creation paths, ``bpf_map_alloc_id()``,
       ``bpf_map_free_id()``, ``bpf_map_new_fd()``,
       ``bpf_map_get_fd_by_id()``, capability and syscall validation, and
       ``bpf_map_fops``
     - Allocation, attribute validation, capability checks, serial ID
       publication, fd creation, and the file-operations vtable are retained
       publication boundaries. Rust owns fd admission, iterator locking and
       retry, ID retirement timing, reference acquisition, and final release.
     - invalid fd, non-map file rejection, dead-ID retry, publication and
       removal, final release, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Retained lifecycle primitives and map-specific teardown
     - Retained C operations and 44 ``rust_helper_bpf_map_lifecycle_*``
       helpers
     - Helpers retain atomics, spinlocks, fd/file handles, IDR operations,
       workqueue, RCU and tasks-trace-RCU scheduling, diagnostics,
       migration-disable, allocation release, security, memcg, owner,
       exclusion-hash, BTF-record, BTF, and map-specific callback invocation.
       Rust owns mode selection, callback order, failure recovery, and cleanup
       order.
     - normal, RCU and tasks-trace final put, file and user release order, all
       13 entry gates and four rollback gates, trace ordering, strict frames,
       and all eight build classes.
   * - Complete C fallback, C-only bodies, export metadata, controls, and
       isolation
     - Complete C bodies, four GPL-only exports, one namespace-restricted
       ordinary export, eight internal entries, 44 helpers, five Rust
       controls, and one KUnit C bridge
     - C retains complete implementations and original export metadata. The
       four GPL classes and ``BPF_INTERNAL`` namespace remain observable
       externally. Internal entries, helpers, Rust controls, and the KUnit
       bridge remain unexported. Fallback, non-direct KASAN, and C-only retain
       complete behavior with no native helper or Rust control.
     - eight formal builds, four auxiliary builds, focused and fallback KUnit,
       four adjacent suites, 16 startup checks, strict frames, object audits,
       export checks, and 36 external-module probes.

Risk: A reference or admission defect can race zero-to-one acquisition, return
a dead map, leak an fd handle, drop or add the wrong count, or release the
wrong user callback. An IDR defect can retain ``map_idr_lock``, stop on a dead
entry, return without a reference, or remove a live ID. A final-release defect
can select the wrong grace-period mode, invert file release and reference
consumption, queue or drain work incorrectly, or release security, memcg,
owner, exclusion-hash, map-specific, BTF-record, BTF, or allocation state too
early. A boundary defect can change an export class, omit the ``BPF_INTERNAL``
namespace restriction, expose a private symbol, retain a C tail-call adapter,
move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all thirteen entries, retain exactly 44 helpers,
preserve four GPL-only exports and one namespace-restricted ordinary export,
keep eight internal entries unexported, retain complete Fallback, non-direct
KASAN, and C-only implementations, and pass the focused, fallback, adjacent,
failure, startup, strict-frame, external-module, lint, documentation, and
package gates.

Native audit rule state
-----------------------

:doc:`native-wave7-audit-rule-state` directly defines five unexported audit
rule mutation, deletion, duplication, LSM-refresh, and deferred-release
entries. Rust owns validation, equality and lookup, list and priority
ordering, publication, removal, replacement or retirement, rollback, signal
accounting, and final release. All five entries are unexported before and
after migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Rule, field, entry, list, RCU, watch, tree, and executable layouts and
       publication roots
     - Shared C layouts, ``audit_filter_list``, ``audit_rules_list``,
       ``audit_inode_hash``, ``audit_filter_mutex``, ``classes``, and
       container and field helper projections
     - Shared structures contain embedded list and RCU membership, union
       fields, retained watch and tree pointers, opaque LSM storage, and
       callback headers. Rust needs exact field projection and container
       conversion while C owns allocation layout and global RCU-visible
       publication roots.
     - validation, add/delete, priority, watch/tree/executable ownership,
       duplication, LSM update, concurrency, rollback, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - Allocation, string, identity, synchronization, and list primitives
     - C allocation and storage release, ``audit_unpack_string()``, string
       duplication and comparison, UID and GID conversion, mutex acquisition,
       grace-period synchronization, RCU scheduling, and list-link operations
     - These are memory, identity, lock, RCU, and list primitives whose
       contracts precede or outlive audit rule ownership. Rust owns when each
       acquired resource is attached, replaced, retired, or released.
     - short and bad payloads, UID and GID rejection, add and delete ordering,
       deferred release, all 22 failure gates, rollback recovery, strict
       frames, and all eight build classes.
   * - LSM callbacks and watch, tree, and executable ownership
     - C ``security_audit_rule_*`` callbacks, opaque LSM storage, audit watch
       and tree operations, executable-mark allocation and removal, and
       filesystem notification callbacks
     - These subsystems own opaque policy state, inode and filesystem
       references, marks, and notification lifetime. Rust owns selection,
       attachment, replacement, removal order, and failure recovery while the
       retained subsystem owners release their references.
     - watch, tree, executable, and LSM rule construction, duplication,
       forced LSM errors, real removal ordering, rollback, and concurrency.
   * - Standalone rule listing, runtime filtering, and classification
     - ``audit_list_rules_send()``, ``audit_register_class()``,
       ``audit_match_class()``, ``audit_filter()``, rule serialization,
       netlink reply construction, and existing list sender
     - Listing is a query and user-space serialization boundary and does not
       mutate rule lifecycle state. Runtime filtering and class registration
       are independent query and classification owners. They remain complete C
       rather than tail-call adapters.
     - retained symbol checks in Native, Fallback, and C-only; audit syscall
       adjacent tests; focused startup; and external-module isolation.
   * - Complete C fallback, export metadata, controls, and isolation
     - Five complete C entry bodies and private C rules, no added exports, 63
       helpers, five Rust controls, and 17 KUnit C bridges
     - C retains complete fallback and C-only implementations. The five entries
       remain unexported. Helpers, controls, bridges, and retained query,
       classification, and filter entries also remain unexported. Fallback,
       non-direct KASAN, and C-only define no native helper or Rust control.
     - eight formal builds, four auxiliary builds, focused and fallback KUnit,
       four adjacent suites, 16 startup checks, strict frames, object audits,
       export checks, and 24 external-module probes.

Risk: A construction or validation defect can accept an invalid list, action,
field, operator, or value, duplicate a key, or leak a temporary string, LSM
rule, watch, tree, or executable mark. A lookup, publication, delete, update,
or release defect can select the wrong inode hash, list order, priority, or
rule identity, race an RCU reader, retain ``audit_filter_mutex``, move watch
or tree membership incorrectly, miscount legacy signal classes, or release
owned state too early. A boundary defect can expose a private symbol, retain
a C tail-call adapter, move owned policy into C, make direct Rust and C
validation disagree, or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, retain exactly 63 helpers, keep
all five entries unexported, retain complete Fallback, non-direct KASAN, and
C-only implementations, and pass the focused, fallback, adjacent, failure,
startup, strict-frame, disassembly, external-module, lint, documentation, and
package gates.

Native netlink port state
-------------------------

:doc:`native-wave7-netlink-port-state` directly defines five unexported netlink
port insertion, namespace lookup, destination acquisition, automatic
allocation, and retirement entries. Rust owns bound and duplicate admission,
publication order, socket-reference acquisition and rollback, RCU lookup
scope, connected-destination policy, negative rover selection and retry,
removal order, and listener and generic destructing accounting. All five
entries are unexported before and after migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Netlink socket, table, rhashtable, listener, bind-node, compare-key,
       and wait-queue layouts and roots
     - Shared C layouts, ``nl_table``, ``nl_table_lock``,
       ``nl_table_users``, ``nl_table_wait``, listener masks, multicast
       membership, protocol callbacks, generic destructing state, and module
       ownership
     - These objects contain embedded rhashtable and bind nodes, RCU-visible
       listener storage, wait queues, callback metadata, and global publication
       roots shared across netlink subsystems. Rust needs stable field
       projection while C retains layout, allocation, and root ownership.
     - insertion, lookup, connected destination, subscription removal, generic
       accounting, concurrency, failure and rollback, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
   * - rhashtable callbacks, hash-key identity, and table and socket locking
     - C ``netlink_hash()``, ``netlink_compare()``,
       ``netlink_rhashtable_params``, rhashtable lookup/insert/remove,
       ``netlink_table_grab()``, ``netlink_table_ungrab()``, table reader and
       writer waiters, and socket locks
     - Rhashtable invokes the retained callback ABI and owns node mutation and
       namespace-key comparison. Table and socket locking synchronize broader
       netlink readers, writers, callbacks, and user operations. Rust owns the
       admission, retry, publication, and unlock order around these primitives.
     - duplicate and backend error translation, namespace lookup, automatic
       collision retry, concurrent bind, insertion and removal ordering,
       strict frames, and all eight build classes.
   * - RCU, socket references, scheduler, randomness, barriers, and socket
       acquisition
     - C RCU read primitives, socket lock and reference operations,
       ``cond_resched()``, ``get_random_u32_below()``, ``smp_wmb()``,
       ``ERR_PTR()``, and socket-bind, lookup, and wait-queue primitives
     - RCU and socket references outlive individual port-table operations;
       scheduler, randomness, and barriers are architecture and low-level
       primitives. Rust acquires each reference before publication or after
       lookup and chooses the paired release, barrier, reschedule, and error
       order on every rollback path.
     - lookup hold and release, destination mismatch release, insertion
       failure rollback, negative rover selection, four-worker concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Broader netlink socket, multicast, generic, module, and export
       lifecycles
     - C socket creation, bind, connect, release, kernel socket registration,
       listener refresh, multicast membership, ``netlink_getsockbyfd()``,
       unicast, broadcast, dump, socket send and receive, and the existing
       GPL-only ``nl_table`` and ``nl_table_lock`` exports
     - These paths own user and kernel socket ABI, multicast groups, module
       lifetime, dump callbacks, message delivery, and externally visible
       publication roots beyond port membership. They remain complete C
       boundaries rather than adapters to Rust.
     - retained symbol checks in Native, Fallback, Production, and C-only;
       subscription and generic accounting; adjacent netlink message and socket
       receive suites; startup; and external-module GPL-class probes.
   * - Complete C fallback, export metadata, controls, and isolation
     - Five complete C entry bodies, no added exports, 29 helpers, five Rust
       controls, and 16 KUnit C bridges
     - C retains complete fallback and C-only implementations. The five entries
       remain unexported. Helpers, controls, bridges, and retained C ports also
       remain unexported, while existing GPL-only exports are preserved.
       Fallback, non-direct KASAN, and C-only define no native helper or Rust
       control.
     - eight formal builds, four auxiliary builds, focused and fallback KUnit,
       four adjacent suites, 16 startup checks, strict frames, object audits,
       export checks, 24 private-symbol probes, and six GPL-class probes.

Risk: An admission or insertion defect can publish an unbound or duplicate
port, leak or double-release a socket reference, expose a hash entry before
publication completion, retain socket locking, mistranslate a duplicate or
backend error, or race an RCU lookup reader. A lookup, destination,
automatic-binding, or removal defect can hold the wrong namespace or protocol,
return an unreferenced socket, accept a rejected connected destination, bias or
misorder the negative rover, loop after exhaustion, leak the hash reference,
update listeners incorrectly, or release the table writer lock early. A
boundary defect can expose a private symbol, change an existing GPL-only export
class, retain a C tail-call adapter, move owned policy into C, or leave
Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, retain exactly 29 helpers, keep
all five entries and every helper, control, and bridge unexported, preserve
the GPL-only class of ``nl_table`` and ``nl_table_lock``, retain complete
Fallback, non-direct KASAN, and C-only implementations, and pass the focused,
fallback, adjacent, failure, startup, strict-frame, disassembly,
external-module, lint, documentation, and package gates.

Native io_uring submission state
--------------------------------

:doc:`native-wave7-io-uring-submission-state` directly defines thirteen
unexported io_uring SQE submission, request initialization, restriction,
link, inline and asynchronous routing, batch, and SQ-head publication entries.
Rust owns the admission, failure propagation, rollback, concurrency order,
resource pairing, and final publication state machine. All thirteen entries
are unexported before and after migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Ring, submission, request, SQE, task, plug, BPF, restriction, and
       credential layouts
     - Shared C layouts in ``io_ring_ctx``, ``io_submit_state``,
       ``io_rings``, ``io_uring_sqe``, ``io_kiocb``, ``io_uring_task``,
       ``blk_plug``, ``io_bpf_filters``, and ``io_restriction``
     - These structures cross translation units, contain embedded unions and
       callback headers, and include user-mapped ring and SQE storage. Rust
       needs stable field and container projection while C retains layout and
       memory ownership.
     - SQE selection, mixed 128-byte entries, request initialization, drain,
       plug, link, failure recovery, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       and disassembly.
       Risk: a projection can hide policy in C or drift from the shared ABI.
       Exit when a Rust layout abstraction owns the same ABI and lifetime
       without changing projection order or user-memory representation.
   * - Mapped SQ/CQ and SQE memory, speculation masking, and publication
       barriers
     - C ``READ_ONCE()``, ``WRITE_ONCE()``, ``array_index_nospec()``, SQ-array
       static-key reads, dropped-counter updates, and ``smp_store_release()``
     - These are user/kernel publication boundaries and architecture memory
       ordering points. Rust chooses which entry to consume, whether to reject
       or drop it, and when to publish while C owns the load, mask, and store
       contracts.
     - SQ bounds and dropped accounting, release publication, SQ rewind,
       four-worker concurrency, KCSAN, and disassembly.
       Risk: a reordered store or wrong mask can expose stale or out-of-range
       user memory. Exit when a Rust memory abstraction preserves the exact
       user ABI and release and speculation semantics.
   * - Request allocation, cache recycling, task references, and completion
       roots
     - C ``io_alloc_req()``, request cache refill and recycle, task-reference
       refill and return, task context storage, and deferred completion roots
     - Slab allocation, KASAN poisoning, per-task references, and completion
       batching outlive one submission call. Rust reserves and returns every
       reference and chooses cache recycle or completion transfer on each
       rollback path.
     - Allocation and batch failures, task-reference recovery, request recycle,
       ordered completions, KASAN, KASAN Native, concurrency, and rollback.
       Risk: a failure can leak, double free, poison incorrectly, or lose a
       reference. Exit when Rust owns allocation and reference abstractions
       with the same sanitizer, task, and completion contracts.
   * - Opcode tables, SQE-copy, issue, BPF-filter, credential, security, and
       trace callbacks
     - C ``io_issue_defs[]``, ``io_cold_defs[]``, prepare, copy and issue
       callbacks, BPF filters, credential acquisition and release,
       ``security_uring_override_creds()``, and tracepoints
     - Callback tables select independent opcode implementations; BPF filter
       and security callbacks own RCU, program, and credential policy beyond
       submission admission. Rust owns validation, callback selection, error
       translation, and paired credential release.
     - Invalid opcode and flags, SQE-copy failure and retry, restriction policy,
       credential rollback, submission failure, and basis for later callbacks.
       Risk: a callback can retain policy, leak a credential, or change error
       semantics. Exit when each subsystem provides a Rust callback boundary
       with the same ABI, RCU, security, and lifetime contract.
   * - Locks, poll, task work, io-wq, drain, plug, completion, and scheduling
       lifecycles
     - C ``ctx->uring_lock``, ``io_arm_poll_handler()``,
       ``io_req_task_queue()``, ``io_queue_iowq()``, ``io_req_defer_failed()``,
       ``io_drain_req()``, ``blk_start_plug_nr_ios()``,
       ``blk_finish_plug()``, and ``io_submit_flush_completions()``
     - These paths own scheduler, workqueue, poll, drain, plug, completion, and
       context-lock contracts beyond the submission state machine. Rust holds
       the caller's ring lock, selects routing, and invokes finish, flush, and
       queue operations in the required order.
     - Inline and asynchronous routing, drain and plug rollback, link
       completion, batch end, four-worker isolated-ring concurrency, KCSAN,
       PREEMPT_RT lockdep, and startup.
       Risk: routing or finish order can retain a lock, lose a completion, or
       enqueue for the wrong owner. Exit when Rust owns the corresponding
       subsystem state and lifecycle without narrowing its concurrency
       contract.
   * - Broader io_uring ownership, exports, and complete C fallback
     - C ring setup, completion, timeout, cancellation, registration, SQPOLL,
       mmap, teardown, module ownership, existing exports, thirteen complete C
       bodies, 76 helpers, five Rust controls, and 18 KUnit C bridges
     - These are independent io_uring state machines, user ABI, module lifetime,
       and complete fallback and C-only implementations. The package entries
       and every helper, control, and bridge remain unexported and introduce no
       GPL-only, ordinary, or namespace contract.
     - eight formal and four auxiliary builds, focused and fallback KUnit, four
       adjacent suites, 16 startup checks, strict frames, object audits, export
       checks, and 24 external-module probes.
       Risk: private export, public tail-call adapter, policy movement into C,
       or missing fallback body. Exit when each independent io_uring scope has
       its own direct-entry proof, compatible complete fallback, and ordered
       external-module ABI contract.

Risk: A batch or SQE-selection defect can admit too many SQEs, reserve or
return the wrong task references, consume an out-of-range index, misorder a
128-byte entry, inflate dropped accounting, publish the SQ head too early, or
return a false zero-progress success. A request, policy, credential, link, or
copy defect can accept an invalid opcode or flag, fail to restore drain, plug,
restriction, or linked state, leak a credential or request, or publish the
wrong completion. An asynchronous or fallback defect can route poll, task
work, io-wq, drain, or failure to the wrong owner, skip or repeat SQE copy,
invert link or completion order, or retain a caller resource. A boundary or
isolation defect can expose a private symbol, retain a C tail-call adapter,
move owned policy into C, make direct Rust and C behavior inconsistent, or
leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or policy without changing ordering or lifetime ownership. This
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all thirteen entries, retain exactly 76 helpers,
keep every entry, helper, control, bridge, and retained boundary unexported,
retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the focused, fallback, adjacent, failure, startup, strict-frame,
disassembly, external-module, lint, documentation, and package gates.

Native performance-event context state
--------------------------------------

:doc:`native-wave7-perf-context-state` directly defines 23 unexported
performance-event context and task lifecycle entries plus three internal RCU
final-release callbacks. Rust owns context and PMU references, locking and
revalidation, task pinning, clone relations, inheritance rollback, relation
destruction, exit order, and final release. All 26 definitions remain
unexported before and after migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Event, context, PMU-context, per-CPU, group, and task layouts
     - Shared C layouts in ``perf_event``, ``perf_event_context``,
       ``perf_event_pmu_context``, ``perf_cpu_pmu_context``,
       ``perf_cpu_context``, and ``task_struct``
     - These structures cross translation units, contain embedded lock, list,
       tree, reference, mutex, and RCU objects, and are observed by retained
       event, scheduler, and PMU callbacks. Rust needs stable field and
       container projection while C retains the exact ABI.
     - Context initialization, reference ownership, clone generation, PMU
       ordering, task inheritance, exit/fork rollback, KASAN Native, KCSAN,
       PREEMPT_RT lockdep, and disassembly.
       Risk: a projection can hide policy in C or drift from a layout used by
       retained callbacks. Exit when a Rust layout abstraction owns the same
       ABI and lifetime without changing field, container, or lock semantics.
   * - Allocation, atomics, locks, RCU, IRQ save/restore, barriers, wait, and
       task references
     - C ``kzalloc_obj()``, ``kfree()``, ``call_rcu()``, ``rcu_barrier()``,
       reference atomics, raw spinlocks, mutexes, per-CPU lookup,
       ``local_irq_save()``, RCU read locks, ``smp_mb_after_atomic()``,
       wait-variable wakeup, and task get/put primitives
     - These are allocator, sanitizer, scheduler, interrupt, RCU, and
       architecture ordering boundaries. Rust chooses when a reference is
       acquired or retired, when a lookup retries, when a lock or IRQ scope
       ends, when a task tombstone is published, and when final RCU release is
       scheduled.
     - Allocation and lock failures, reference/acquisition retries, task and
       PMU retirement, RCU barriers, four-worker concurrency, KASAN, KCSAN,
       PREEMPT_RT lockdep, strict frames, and disassembly.
       Risk: a failure can leak, double-put, retire at zero too early, unlock
       under RCU, restore IRQs in the wrong order, or schedule final release
       before relation destruction. Exit when Rust owns allocation and
       reference abstractions with the same sanitizer, interrupt, scheduler,
       and RCU contracts.
   * - Event inheritance, task schedule/exit, CPU detach, and PMU callbacks
     - C ``inherit_event()``, ``inherit_group()``, ``task_ctx_sched_out()``,
       ``perf_event_task()``, ``perf_event_exit_event()``,
       ``detach_task_ctx_data()``, PMU-context allocation/free, and wakeup
       callbacks
     - These functions allocate complete events, attach PMU contexts, link
       groups, schedule events, report task events, walk event exit state, and
       detach task PMU data. Their ownership extends into event execution,
       sampling, cgroups, and PMU callback state retained by Wave 6 and other
       packages. Rust owns eligibility, traversal, and call order.
     - Pinned and flexible inheritance failures, clone publication failure,
       task exit/free, event owner release, adjacent ``perf-event-state``,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
       Risk: a callback can select the wrong event owner, retain policy in C,
       leak an event or PMU context, omit exit notification, or change exit
       ordering. Exit when each subsystem provides a Rust callback boundary
       with the same ABI, RCU, scheduler, and lifetime contract.
   * - Event installation, PMU migration, CPU hotplug, and exported clients
     - C ``perf_event_create_kernel_counter()``,
       ``perf_event_release_kernel()``, ``perf_pmu_migrate_context()``,
       installation and migration paths, and unchanged Wave 6 runtime state
     - These are separate event, PMU-transaction, CPU-hotplug, and
       multi-context lifecycle machines. Their complete operations extend
       beyond context state ownership. The three clients remain GPL-only
       exports with the same signatures, and Wave 6 retains its six GPL entries
       and 75 helpers.
     - Native, Fallback, and Production external-module probes; GPL and
       proprietary license classes; CPU and task context creation; adjacent
       ``perf-event-state``; and startup.
       Risk: an export class or signature change can break an external module,
       while moving migration or installation into this package can mix two
       lifecycle machines. Exit when each client has its own direct-entry
       boundary and compatible export ABI.
   * - Broader perf ownership and complete C fallback
     - C event allocation and execution, sampling, cgroups, address filters,
       PMU registration and callbacks, context/CPU lifecycle, 110 helpers,
       four Rust controls, 50 KUnit C bridges, 23 complete C production bodies,
       and complete C-native RCU release bodies
     - These are independent perf state machines, module ABI, and complete
       fallback and C-only implementations. The helper, control, bridge, and
       package entry boundaries remain unexported and introduce no new GPL,
       ordinary, or namespace contract.
     - Eight formal and four auxiliary builds, focused and fallback KUnit,
       failure recovery, adjacent ``perf-event-state``, 16 startup checks,
       strict frames, object audits, export checks, 30 external-module probes,
       and negative package gates.
       Risk: private export, public C tail-call adapter, policy movement into
       C, incomplete fallback, or asymmetric rotation restoration on a failed
       fork. Exit when each independent perf scope has its own direct-entry
       proof, compatible complete fallback, and ordered external-module ABI
       contract.

Risk: A reference defect can double-put a context, release a task too early,
retire a PMU context while it is live, or free an embedded per-CPU allocation
from its wrong owner. A lock or inheritance defect can unlock in the wrong
order, retain IRQ or RCU scope, suppress parent rotation after a failed fork,
publish a clone before complete inheritance, or misbalance a parent reference.
A task lifecycle defect can detach owner events too late, release a task
before tombstoning, skip rollback waiting, or order callbacks incorrectly. A
boundary or isolation defect can expose a private symbol, retain a C tail-call
adapter, move owned policy into C, make direct Rust and C behavior inconsistent,
or leave Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or callback contract without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all 23 production entries and three
callbacks, retain exactly 110 helpers, keep every entry, callback, helper,
control, bridge, and retained boundary unexported, retain complete Fallback,
non-direct KASAN, and C-only implementations plus C-native RCU release, and
pass the focused, failure,
fallback, adjacent, startup, strict-frame, disassembly, external-module, lint,
documentation, and package gates.

Native crypto transform state
-----------------------------

:doc:`native-wave7-crypto-transform-state` directly defines seven GPL-only
crypto transform entries. Rust owns transform allocation and sizing, embedded
frontend placement, callback initialization and exit ordering, lookup retry
and fatal-signal handling, spawn reference acquisition and flag validation,
dying-algorithm publication, reference transfer, and final sensitive release.
All seven definitions retain their original signatures and GPL-only classes.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Algorithm, frontend, transform, and spawn layouts
     - Shared C layouts in ``crypto/algapi.h``, ``include/linux/crypto.h``,
       and ``crypto/internal.h``
     - These structures cross translation units, contain embedded transform
       prefixes, flexible aligned context storage, callback-visible flags, and
       external-module ABI. Rust needs exact field and offset projection while
       C retains the layout.
     - Base and frontend lifecycle, direct entries, adjacent ``hash``, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, disassembly, and external-module
       probes. Risk: an offset, flag, callback, or alignment drift can corrupt
       a transform. Exit when a Rust layout abstraction owns the same ABI
       without changing placement or context sizing.
   * - Error-pointer, fatal-signal, allocator, and sensitive-release
       primitives
     - C ``ERR_PTR()``, ``IS_ERR()``, ``PTR_ERR()``,
       ``fatal_signal_pending()``, ``kzalloc()``, ``kzalloc_node()``,
       ``kfree()``, and ``kfree_sensitive()``
     - These are kernel encoding, signal, allocator, NUMA, sanitizer,
       clear-on-free, and final-release boundaries. Rust chooses every error,
       retry, node, and release decision.
     - Four injected allocation and initialization failures, error-pointer
       return checks, recovery, KASAN, PREEMPT_RT lockdep, strict frames, and
       disassembly. Risk: a wrong sign can create a positive pseudo-pointer,
       apply the wrong node, leak storage, or retain sensitive context. Exit
       when Rust exposes equivalent non-inline primitives and sanitizer
       contracts.
   * - Context sizing and frontend exit dispatch
     - C ``rust_helper_crypto_ctxsize()`` and
       ``rust_helper_crypto_exit_ops()`` in ``crypto/api.c``
     - These operations dispatch retained frontend callbacks and cipher
       context policy. They remain separate from Rust's allocation order,
       embedded placement, and callback selection.
     - Base and frontend lifecycle, exit-order recovery, ``-EAGAIN`` dying
       publication, KASAN Native, KCSAN, and disassembly. Risk: an undersized
       context or wrong exit owner can corrupt storage or double-release it.
       Exit when every frontend exposes a Rust callback boundary with the same
       sizing and exit contract.
   * - Read-locked spawn lookup and dying publication
     - C ``rust_helper_crypto_spawn_alg()`` in ``crypto/algapi.c``
     - The helper holds ``crypto_alg_sem``, acquires a module and algorithm
       reference, and shoots a moribund target outside the lock. Rust owns
       flags validation, creation, rollback, and ownership transfer.
     - Spawn lifecycle, dead-spawn rejection, failure rollback, SMP4 workers,
       KCSAN, PREEMPT_RT lockdep, disassembly, and external-module probes.
       Risk: wrong lock order, missed reference acquisition, or missed shoot.
       Exit when spawn lookup state has its own direct-entry proof.
   * - Algorithm registry, lookup, module loading, per-type frontends, and
       complete C fallback
     - C algorithm registration and destruction, ``crypto_alg_mod_lookup()``,
       ``crypto_find_alg()``, module-reference helpers, per-type allocation
       frontends, ten API helpers, one spawn helper, four Rust controls, and
       seven complete C production bodies
     - These are separate name-resolution, registry, frontend, module-ABI, and
       complete fallback and C-only implementations. The four Rust controls
       remain unexported. The seven production entries retain their GPL-only
       exports.
     - Native, Fallback, and Production external-module probes for GPL and
       proprietary modules; fallback isolation; adjacent ``hash``; 16 startup
       checks; strict frames; object audits; and negative package gates.
       Risk: private export, public C tail-call adapter, policy movement into
       C, helper-prefix drift, or incomplete fallback. Exit when each distinct
       algorithm, lookup, module, frontend, and spawn scope has its own
       direct-entry proof and compatible ABI contract.

Risk: A reference defect can leak or double-release an algorithm or module
reference, or publish an unsafe spawn. A callback-order defect can invoke the
wrong frontend or algorithm exit, skip failure rollback, mark a retryable
``-EAGAIN`` dying, or return a positive value instead of an encoded error
pointer. A layout or allocation defect can misplace or under-size the embedded
transform, allocate on the wrong node, retain sensitive storage, or make
direct Rust and C behavior inconsistent. A boundary or isolation defect can
expose a private symbol, retain a public C tail-call adapter, or leave
Fallback incomplete.

Exit condition: Remove a row when Rust can own its layout projection,
primitive, or callback contract without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all seven production entries,
retain exactly 11 helpers, keep all four Rust controls unexported, retain
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
focused, failure, fallback, adjacent, startup, strict-frame, disassembly,
external-module, lint, documentation, and package gates.
