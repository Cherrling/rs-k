.. SPDX-License-Identifier: GPL-2.0

Wave 7 native direct reclaim state
==================================

Scope
-----

This package closes the native direct-reclaim admission, throttle, scan, and
retry boundaries. ``CONFIG_RUST_DIRECT_RECLAIM_STATE`` selects direct Rust
definitions after the Stage B address-space and memory-ownership packages are
enabled.

Rust directly defines six production entries:

* ``allow_direct_reclaim()``
* ``throttle_direct_reclaim()``
* ``shrink_node()``
* ``shrink_zones()``
* ``do_try_to_free_pages()``
* ``try_to_free_pages()``

Rust also directly defines the shared ``flush_reclaim_state()`` and
``snapshot_refaults()`` entries. They do not select reclaim policy. The
selected production entries own that policy and call the shared entries only
at their original points in the scan lifecycle.

Disabling ``CONFIG_RUST_DIRECT_RECLAIM_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/direct_reclaim_state.rs`` defines the six production entries
with their original signatures. Rust owns scan-control initialization and
policy; scan-cost accumulation, folding, and decay; deactivation and
cache-trim selection; node and memcg traversal; LRU and slab call order;
counter snapshots; reclaim-progress and hopeless-state decisions; pressure
reporting and congestion updates; failed-scan recovery; priority and retry
transitions; direct-throttle admission; wait outcomes; and final result
selection.

C helpers expose retained state without selecting a transition. They do not
choose a priority, retry mode, skipped cgroup, throttled node, compaction
result, death signal outcome, reclaim budget outcome, congestion decision, or
scan status.

The six production entries preserve their original unexported ABI. Rust
suppresses automatic exports for them, the two shared entries, and the KUnit
controls in the selected configuration. No common ``EXPORT_SYMBOL*``
declaration applies to these eight implementation entries.

Retained C boundary
-------------------

One hundred five helpers in ``include/linux/direct-reclaim-state-rust.h`` form
the complete new C boundary. The helper prefix is
``rust_helper_direct_reclaim_``. Every helper is enabled only with
``CONFIG_RUST_DIRECT_RECLAIM_STATE`` and provides one layout operation,
nested primitive, query, accounting operation, wait-queue operation, or
callback ABI.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Scan-control layout, flags, statistics, and callback lifetime
     - C ``mm/vmscan.c`` and the shared ``scan_control`` layout
     - Stack allocation, initialization, encoded flag read and write,
       counters, priority, reclaim index, GFP mask, may-deactivate flags, and
       cost fields require the retained object layout. Rust owns every
       decision that changes these fields.
     - scan cycle, all-entry failure matrix, rollback and retry, KASAN
       Native, KCSAN, and concurrent workers.
   * - Task state, signals, current context, and reclaim accounting
     - C task, signal, delay accounting, memory pressure, and trace
       interfaces
     - Current-task and kswapd detection, fatal-signal and throttle
       admission, GFP context, task reclaim-state binding and harvest, delay
       accounting, stall accounting, pressure reporting, and trace points use
       retained task and instrument state. Rust owns ordering and outcome
       selection.
     - direct throttle, traversal, wait wakeup, successful scan, injected
       failure, rollback, KCSAN, and PREEMPT_RT with lockdep.
   * - Page-state counters, LRU cost, and cost locking
     - C page-state, LRU-vector, and lock interfaces
     - LRU, node, and managed-zone counters, monotonic and snapshot reads,
       integer square root, cost locking, refault slots, and scan-cost
       projection use retained counter and lock ownership. Rust owns cost
       folding and decay.
     - scan control, deactivation policy, progress decisions, KASAN Native,
       KCSAN, and disassembly.
   * - Zones, zonelists, nodes, cgroups, and watermark queries
     - C zone, zonelist, nodemask, cpuset, memcg, and topology interfaces
     - Managed-zone, zonelist, and one-step memcg iterators return retained
       objects. Zone and node identity, cpuset permission, watermarks,
       reclaimable-page snapshots, node statistics, and free-page snapshots
       remain layout queries. Rust owns traversal order, node deduplication,
       mask promotion and restoration, budget checks, and early stop.
     - admission, zone scan, node scan, retry after skip, KCSAN, and four
       workers.
   * - Memcg protection, low events, and soft-limit traversal
     - C memcg ownership, reclaim protection, event, and soft-limit
       interfaces
     - Protection calculation, minimum and low protection tests, low-memory
       events, and the legacy soft-limit reclaim primitive use retained
       memcg ownership. Rust owns safe/partial iteration, visit and skip
       decisions, low-reclaim retry, and progress accounting.
     - memcg traversal, low-reclaim retry, cgroup congestion, KASAN Native,
       KCSAN, and PREEMPT_RT with lockdep.
   * - Watermark, compaction, swap, and demotion checks
     - C page allocator, compaction, swap, and demotion interfaces
     - Watermark checks, compaction suitability, compact gap, GFP compaction
       admission, swap inventory, and demotion admission use retained
       allocator and migration state. Rust owns whether to continue scanning,
       mark compaction ready, promote a zone, or keep reclaiming for anon
       pages.
     - compaction policy, zone scan, node scan, high-order continuation,
       injected failures, and disassembly.
   * - Throttle events, congestion state, and wait queues
     - C wait-queue, kswapd, congestion-flag, and throttle interfaces
     - Wait-queue activity and wake operations, PFMEMALLOC wait with an allow
       callback, kswapd hopeless-state access and retry clear, node writeback
       and congestion flags, event counts, and throttle requests use retained
       synchronization and node state. Rust owns whether and why to wait,
       wake, clear, mark, or throttle.
     - admission, throttle, wait return, cgroup and node congestion,
       rollback, KCSAN, and PREEMPT_RT with lockdep.
   * - LRU and slab reclaim primitives
     - C reclaim engine entries in ``mm/vmscan.c`` and ``mm/slab_common.c``
     - The existing ``shrink_lruvec()`` and ``shrink_slab()`` primitives
       retain LRU scanning, slab callback, allocator, and page ownership. Rust
       owns memcg visit order, snapshot accounting, LRU-before-slab call
       order, pressure reporting, and stopping.
     - node scan, cgroup traversal, progress reporting, injected failures,
       KASAN Native, and concurrent workers.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all six production entries and both shared
       internal entries. C retains complete fallback and C-only
       implementations and 105 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A scan-control defect can lose a counter, restore the wrong mask, keep
an obsolete priority, or leave task reclaim state bound after an error. A
traversal defect can visit a protected cgroup, scan the same node twice, skip
all eligible nodes, or stop before the requested reclaim budget. A throttle
defect can wait for a fatal-signal task, miss a wakeup, throttle a kthread, or
return a success result after a signal. A retry defect can loop without
changing policy, skip deactivation or low-protection reclaim, or retain a
stale congestion state.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all six production entries,
the 105 helpers are the complete new C boundary, the original unexported ABI
remains unchanged, Fallback and C-only retain complete implementations, and
all focused, adjacent, diagnostic, object, symbol, ABI, Production-boot, and
documentation gates pass.

Ordering and invariants
-----------------------

1. A direct scan enters with zeroed scan-control storage. Rust initializes
   the original priority, reclaim index, GFP mask, counters, and policy
   flags before the first node or zone scan. Every successful and failed
   path returns task reclaim state to its previous unbound state.
2. Scan-cost collection holds the LRU cost lock. Rust folds monotonic page
   rotation, working-set restore, and writeback movement into both cost
   classes, decays both classes while their sum exceeds one quarter of the
   LRU size, copies the result into the scan, and unlocks every path.
3. A node scan selects deactivation separately for anon and file lists.
   Forced deactivation sets both bits. Other scans set each bit only for a
   changed refault count or a low inactive list. Cache-trim selection consumes
   the final file deactivation bit and uses the current scan priority.
4. The node loop starts from zero scan statistics. It snapshots and restores
   the scan at a failure point, visits every allowed memcg or the root path,
   preserves memcg low/min policy, scanning the LRU before slab, and reports
   pressure from per-visit and whole-node deltas.
5. A partial memcg walk stops after the requested reclaim budget. A full walk
   finishes all entries. A retry first raises the walk to full, then forces
   deactivation, then admits low-protection reclaim, and finally stops.
   Each retry restores the initial priority.
6. Compaction-ready and should-continue decisions run in the original order.
   Allocation success stops first. Compaction suitability stops second.
   Managed zones, minimum and high watermarks, compaction gap, and eligible
   anon pages determine the remaining result.
7. A zone scan can promote its GFP mask and reclaim index for buffer-head
   pressure. It visits the zonelist in order, skips cpuset-disallowed and
   already-scanned nodes, applies soft-limit reclaim before a node scan, and
   restores both original fields on success and failure.
8. Direct reclaim records delay accounting and allocation stalls around the
   priority loop, resets per-pass scans, stops on budget or compaction
   readiness, and selects exactly one next retry policy. It snapshots
   refaults and clears cgroup congestion after the priority loop.
9. PFMEMALLOC throttling rejects kthreads and fatal-signal tasks. Rust checks
   eligible nodes in zonelist order, counts a throttle event, waits with the
   allow callback and a timeout selected by ``__GFP_FS``, and reports a fatal
   signal as the allocator's no-OOM result.
10. Direct admission wakes an active kswapd wait when a lower zone is below
    half its minimum reserve. The decision uses only managed zones below
    ``ZONE_NORMAL`` and preserves the normal-zone ceiling.
11. Test-only entry or progress failures record a rollback, restore changed
    scan and task state, and return before publication. A retry through the
    same entry completes normally. A failure never changes the reference
    counts, node flags, congestion flags, or wait queues used by the public
    contract.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all six production entries and both shared internal entries.
Their ``mm/vmscan.o`` objects define none of those implementations and retain
exactly 105 ``rust_helper_direct_reclaim_*`` helpers.

Fallback and non-direct KASAN ``mm/vmscan.o`` objects define all six complete
C production entries and the shared internal entries. They define zero
package helpers. C-only ``mm/vmscan.o`` also defines the complete C
implementations and zero package helpers. Rust objects, when present in
Fallback and non-direct KASAN builds, define none of the eight
implementations.

The six production entries, both shared entries, and all KUnit controls are
unexported. No package symbol enters ``Module.symvers``. External-module
probes that reference all six production entries report each entry undefined
in Native, Fallback, and Production builds.

Disassembly contains six non-empty Native Rust bodies, six Fallback C bodies,
and six Production Rust bodies. Native and Production Rust objects do not
call a same-named C implementation. ``snapshot_refaults()`` exists only in
Rust objects for Native and Production and only in C objects for Fallback and
C-only.

Testing
-------

``CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST`` registers the
``direct-reclaim-state`` suite. It contains five cases:

1. Admission and throttle outcomes, complete-stage accounting, the scan
   policy set, and restored task reclaim state.
2. An entry failure for each of the six production entries. Every failure
   returns ``-EIO``, records exactly one failed entry, publishes no complete
   stage, and leaves task reclaim state clear.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure rolls back without completion and every retry
   completes.
4. Node, zone, direct-loop, and full direct-entry scan cycles, including GFP
   mask restoration and per-entry completion counts.
5. Four concurrent workers, eight iterations per worker, and exact completion
   and entry counts without retained task state.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 40 cases.
All 40 pass with no failure or skip.

The Native SMP4 adjacent matrix selects
``mm_lifetime`` (6 cases), ``mm-teardown-state`` (4), ``dup_mmap`` (2),
``exit_mmap`` (2), ``mmap-entry-state`` (4), ``mprotect-entry-state`` (6),
``vma-region-state`` (4), ``vma-modify-state`` (4),
``page-table-map-state`` (7), ``page-table-walk-state`` (9),
``gup-pin-state`` (8), and ``process_vm_access_state`` (6). The twelve starts
select 62 cases. Sixty-one pass, one page-table-walk case has an expected
configuration skip, and none fail.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those images. The focused logs contain no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency
complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports the six production entries and two shared entries
only in Native and Production Rust objects. The Native and Production C
objects retain 105 matching helpers and zero production-entry definitions.
Fallback and C-only objects retain all six production definitions, both
shared definitions, zero package helpers, and no Rust production entry.

All eight builds preserve the pre-package module ABI. The external-module
probe references the six entries and reports only those expected undefined
symbols. Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
clang-format, strict checkpatch, ``git diff --check``, and commit-message
checks pass for the package record and this document.
