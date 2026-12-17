.. SPDX-License-Identifier: GPL-2.0

Wave 7 native NUMA memory-policy state
======================================

Scope
-----

This package closes the native NUMA memory-policy lookup, fallback,
rebinding, zone eligibility, out-of-memory domain, and current-task
nodemask boundary.
``CONFIG_RUST_NUMA_MEMPOLICY_STATE`` selects direct Rust definitions after
the memory-locking package and ``CONFIG_NUMA`` are enabled.

Rust directly defines eight production entries:

* ``get_task_policy()``
* ``__get_vma_policy()``
* ``get_vma_policy()``
* ``mpol_rebind_task()``
* ``mpol_rebind_mm()``
* ``apply_policy_zone()``
* ``mempolicy_in_oom_domain()``
* ``init_nodemask_of_mempolicy()``

Disabling ``CONFIG_RUST_NUMA_MEMPOLICY_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/numa_mempolicy_state.rs`` defines the eight production entries
with their original signatures. Rust owns task-policy selection, preferred
node fallback, default fallback, VMA callback versus direct-policy
selection, task fallback, interleave-index adjustment, mode and flag
classification, static, relative, and remapped nodemask selection, VMA
rebind traversal and lock lifetime, zone eligibility, OOM-domain
intersection, and current-task nodemask recovery.

C retains task, VMA, mempolicy, nodemask, and iterator layout. C also retains
task, mmap, and policy locks, the VMA callback ABI, nodemask operations, node
map and global node and policy state, and invariant checks.

``get_task_policy()`` retains its module-restricted
``EXPORT_SYMBOL_FOR_MODULES(get_task_policy, "kvm")`` metadata. The other
seven production entries preserve their original unexported class. Rust
suppresses automatic exports for the seven unexported entries and skips the
module-restricted entry because C retains its metadata in every build class.

``rust_mempolicy_rebind_policy()`` is a private Rust shared implementation.
Native ``__mpol_dup()`` calls it when the current cpuset is being rebound.
It is not a counted production entry and remains unexported.

Retained C boundary
-------------------

The C boundary contains 37 helpers in
``include/linux/numa-mempolicy-state-rust.h``. The helper prefix is
``rust_helper_mempolicy_``. Every production helper is enabled only with
``CONFIG_RUST_NUMA_MEMPOLICY_STATE`` and provides one layout operation,
query, lock operation, nodemask operation, callback ABI, or invariant
check.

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
       and C-only implementations and 37 helpers. The module-restricted
       export and seven unexported entry classes remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A task or VMA lookup defect can return the wrong policy, lose the
preferred-node check, ignore a shared-policy callback, or omit the
interleave-index adjustment. A rebind defect can apply the wrong static,
relative, or remap transform, update cpuset state too early, skip a VMA, or
unlock a VMA or address space while its policy is incomplete. A zone or OOM
defect can disable an eligible allocation domain or ignore a bind
restriction. An injected failure can reach a null fixture or retain a lock.

Exit condition: Remove a row when Rust can own its layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eight entries, the 37
helpers are the complete new C boundary, the module-restricted and
unexported export classes remain unchanged, Fallback and C-only retain
complete implementations, and all focused, adjacent, diagnostic, object,
symbol, ABI, disassembly, documentation, and production-boot gates pass.

Ordering and invariants
-----------------------

1. Task-policy lookup returns the task policy first. It then checks the
   current CPU node and returns an initialized preferred-node policy. All
   other cases return the system default policy.
2. Raw VMA-policy lookup clears the interleave-index output before any
   callback or direct-policy return.
3. Effective VMA lookup uses a callback when present, otherwise the VMA
   policy. A null result falls back to the current task policy.
4. Interleave and weighted-interleave policies add the VMA start offset and
   linear-page delta, both shifted by the request order, to the index.
5. Rebind skips a null policy and local policies. A non-user nodemask policy
   with an unchanged cpuset nodemask also returns without mutation.
6. Static-node rebind intersects user nodes and the new set. Relative-node
   rebind folds the user mask onto the new set. Remap uses the old cpuset
   mask to translate policy nodes and then stores the new cpuset mask.
7. An empty static, relative, or remapped result falls back to the complete
   new nodemask before policy nodes are published.
8. Preferred and preferred-many rebind updates only the cpuset mask. Default,
   interleave, bind, and weighted-interleave classification follows the
   original mode and flag rules.
9. Task rebind reads the task policy and applies the shared policy rebind.
   Address-space rebind acquires the mmap write lock, walks every VMA,
   stabilizes each VMA, rebinds its policy, and releases the lock last.
10. Zone eligibility checks the retained zone-movable invariant before
    testing the policy against high-memory nodes. A policy without
    high-memory nodes becomes eligible only at the movable zone.
11. OOM-domain testing returns true for a null mask. Under the task lock, a
    null policy or any non-bind policy is unrestricted. A bind policy must
    intersect the supplied mask.
12. Current-task nodemask recovery returns false for a null destination or a
    null task policy. Under the task lock, nodemask modes copy policy nodes,
    local mode initializes the current node, and an invalid mode triggers
    the retained bug check.
13. Native duplicate-policy rebind enters through
    ``rust_mempolicy_rebind_policy()`` so the same policy state machine
    serves task, address-space, and duplicate paths.
14. Injected entry failures return before retained state is read or locked.
    Progress failures record rollback before reaching the core transition.
    Concurrent bypass applies only to the four named KUnit worker threads,
    so unrelated allocations cannot observe a synthetic null policy.

Testing
-------

``CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST`` registers the
``numa-mempolicy-state`` suite. It contains four cases:

1. Task, VMA, fail, rebind, zone, OOM, filter, and nodemask classification,
   plus retained global-state checks.
2. An entry failure for each of the eight production entries. Every call
   returns ``-EIO``, records exactly one failed entry, publishes no complete
   stage, and leaves no retained test state.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure records one rollback, and every retry completes
   without dereferencing the null fixture.
4. Four concurrent workers, eight iterations per worker, and exact
   completion and entry counts. The test bypass is restricted to the named
   worker threads.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 32 cases.
All 32 pass with no failure, skip, or diagnostic report.

The Native SMP4 adjacent matrix selects 22 built MM suites covering
reclaim, compaction, memory locking, MM lifetime, teardown, mapping, VMA,
maple and xarray, page tables, GUP, process-VM access, and VMA unmapping.
The 22 starts select 112 cases. All 111 runnable cases pass, and one
huge-page case skips because the configuration does not preallocate a 2 MiB
huge page. No final case fails. One initial ``maple-tree-entry-state`` run
observed an existing global-counter isolation race during boot, counting one
natural concurrent ``mas_destroy`` call in addition to the 128 test calls.
The preserved initial log records that failure, and an isolated rerun passed
5 of 5.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those images. The focused and adjacent final logs contain
no unexpected ``BUG``, warning, Oops, KASAN report, KCSAN report, lock
dependency complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports all eight production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 37 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all eight C production definitions, zero
package helpers, and no Rust production entry.

All eight vmlinux images define each production entry exactly once.
``get_task_policy()`` retains its ``EXPORT_SYMBOL_GPL`` class with the
``module:kvm`` namespace. ``__get_vma_policy()``, ``get_vma_policy()``,
``mpol_rebind_task()``, ``mpol_rebind_mm()``, ``apply_policy_zone()``,
``mempolicy_in_oom_domain()``, and ``init_nodemask_of_mempolicy()`` remain
unexported.

An external-module probe named ``kvm`` references all eight entries in
Native, Fallback, and Production builds. Modpost resolves
``get_task_policy()`` and reports each of the other seven entries undefined.
No namespace violation is reported for the module-restricted GPL import.

Disassembly is nonempty for every entry. The Native instruction counts for
the eight entries in entry-list order are 77, 75, 133, 65, 92, 79, 98, and
101. Production counts are 22, 22, 75, 8, 41, 26, 44, and 48. Fallback
counts are 18, 11, 63, 29, 121, 21, 33, and 43.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
