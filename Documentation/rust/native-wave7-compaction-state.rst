.. SPDX-License-Identifier: GPL-2.0

Wave 7 native compaction state
==============================

Scope
-----

This package closes the native compaction suitability, direct scan, isolation
reset, deferral, wakeup, and daemon-lifecycle boundaries.
``CONFIG_RUST_COMPACTION_STATE`` selects direct Rust definitions after the
kswapd package and the core compaction configuration are enabled.

Rust directly defines eight production entries:

* ``try_to_compact_pages()``
* ``reset_isolation_suitable()``
* ``compaction_suitable()``
* ``compaction_defer_reset()``
* ``compaction_zonelist_suitable()``
* ``wakeup_kcompactd()``
* ``kcompactd_run()``
* ``kcompactd_stop()``

The module also owns the private zone scan, node-wide compaction, deferred
restart, and kcompactd worker functions. These implementation symbols do not
select additional production entries.

Disabling ``CONFIG_RUST_COMPACTION_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/compaction_state.rs`` defines the eight production entries with
their original signatures. Rust owns allocation-order and zone suitability,
deferral counters and retry admission, direct zonelist traversal, priority and
mode selection, compact-control initialization, scanner initialization and
meeting, pageblock rescan policy, migration call order, capture success,
partial-contract recovery, free-page rollback and cache restoration,
proactive scoring, request coalescing, wait and sleep sequencing, and kcompactd
creation, wakeup, stop, and error rollback.

C helpers expose retained pageblock and allocator state, watermarks, zone and
node accounting, cpuset admission, signals and rescheduling, page isolation,
page migration, allocation callbacks, locks, wait queues, freezer and kthread
state, PSI, tracing, and vm events. They do not select a scan order, rescan,
deferral transition, migration outcome, rollback, proactive policy, wakeup,
or daemon lifecycle transition.

The package depends on ``CONFIG_RUST_KSWAPD_STATE`` and
``CONFIG_COMPACTION``. The C compact-control layout remains the shared
boundary. Three internal compaction fields no longer carry C ``const``
qualifiers so the Rust-owned constructor can initialize them once. This does
not change their size, alignment, offsets, or ABI.

The eight production entries preserve their original unexported ABI. Rust
suppresses automatic exports for them and the KUnit controls in the selected
configuration. No common ``EXPORT_SYMBOL*`` declaration applies to these
entries.

Retained C boundary
-------------------

The C boundary contains 139 helpers in
``include/linux/compaction-state-rust.h``. The helper prefix is
``rust_helper_compaction_``. Every helper is enabled only with
``CONFIG_RUST_COMPACTION_STATE`` and provides one layout operation, query,
lock or flag constant, accounting operation, callback ABI, or page-level
primitive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zone, deferral, and pageblock cache state
     - C zone layout, atomic counters, pageblock flags, and cache storage
     - Zone selection, populated checks, PFN bounds, watermark marks, page
       states, and compact deferral and scanner caches use retained zone
       ownership. Rust owns counter updates, saturation, reset, restart,
       cache initialization, and cache rollback.
     - deferral policy, suitability, scan setup, rollback, KASAN Native, and
       KCSAN.
   * - Watermarks, fragmentation, and allocator queries
     - C page allocator, vmstat, free-area, and fragmentation interfaces
     - Watermark conversion and checks, free and reclaimable counts,
       fragmentation scores and thresholds, free-area suitability, and CMA
       fallback use retained allocator and vmstat state. Rust owns guards,
       weighting, order loops, threshold comparisons, and result selection.
     - suitability, zonelist selection, proactive policy, rollback, and
       disassembly.
   * - Direct zonelist, cpuset, signals, and capture
     - C allocation context, cpuset, task, signal, scheduler, and capture
       interfaces
     - Zonelist iteration, cpuset permission, rescheduling, fatal-signal
       checks, and capture fields use retained task and allocator ownership.
       Rust owns traversal, early stop, capture publication and clearing, and
       failure ordering.
     - direct compaction, cpuset skip, signal stop, capture, KCSAN, and
       SMP4.
   * - Pageblock isolation and migration primitives
     - C ``mm/compaction.c`` pageblock and page isolation code and migration
       engine
     - Block selection inside the isolation primitive, LRU removal, buddy
       isolation, migration allocation and free callbacks, and migration
       batches use retained page, LRU, allocator, and lock ownership. Rust
       owns the enclosing compact-control state, rescan, migration calls,
       capture handling, and retry selection.
     - scan sequencing, migration failure, rescan, rollback, KASAN Native,
       KCSAN, and lockdep.
   * - Free-page rollback and accounting
     - C page-free release and vmstat interfaces
     - Releasing isolated free pages, count events, trace points, and
       invariant checks use retained allocator and instrumentation. Rust
       owns when rollback runs, cache alignment and monotonic update, final
       list emptiness, and result publication.
     - injected failure, rollback and retry, scan completion, KASAN Native,
       and disassembly.
   * - kcompactd scheduling, request state, and lifecycle
     - C node, wait queue, scheduler, freezer, PSI, kthread, error, and
       diagnostic interfaces
     - Request fields, wait-queue barriers, freezable timeout, stop checks,
       task flags, PSI nesting, node lookup, task creation, error pointers,
       reporting, wake, and stop use retained scheduler ownership. Rust owns
       request comparison and clearing, node suitability, sleep and proactive
       decisions, task publication, failure rollback, and final stop.
     - wakeup, run and stop, failure matrix, rollback and retry, KCSAN,
       PREEMPT_RT lockdep, and workers.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all eight production entries. C retains complete
       fallback and C-only implementations and the 139 helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A deferral or suitability defect can discard a retry that should run or
start compaction with insufficient free memory. A scan defect can reverse or
skip cached scanners, rescan a completed pageblock, miss capture success, or
leave migration and free-page lists behind. A rollback defect can leak
isolated pages, clear a newer cache position, or publish a contended result
after pagemigration failure. A daemon defect can merge or clear a live request,
sleep after stop, miss a wakeup, leave a task marker set, or publish a failed
thread pointer.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eight production entries,
the 139 helpers are the complete new C boundary, the original unexported ABI
remains unchanged, Fallback and C-only retain complete implementations, and
all focused, adjacent, diagnostic, object, symbol, ABI, Production-boot, and
documentation gates pass.

Ordering and invariants
-----------------------

1. Direct compaction rejects a disallowed GFP mask before reading the
   allocation context or publishing capture state.
2. Zonelist traversal increments a stable list position before any skip.
   Cpuset rejection and deferral preserve later eligible zones.
3. The capture zone is published before a zone scan and cleared afterward.
   Capture success overrides the scan result and resets deferral for the
   order.
4. A successful direct scan resets deferral and ends traversal. A complete or
   partial synchronous failure records deferral when the priority is not
   async.
5. Zone suitability adds the compact gap to the supplied watermark and adds
   the costly-order margin when required. A costly allocation below the
   fragmentation threshold is skipped.
6. Every zone scan resets its lists, counters, and allocation migratetype.
   Cached scanner positions are used only when they remain inside the zone.
7. A whole-zone request starts at the zone start and last pageblock in the
   zone. A cached migrate position at or below the retained initialization
   position promotes the scan to whole-zone mode.
8. Scanner completion resets both cached migration positions and the cached
   free position. A direct scan also marks pageblock skip state for reset.
9. Migration runs only after a successful isolation. A non-isolated step
   synchronizes the async and sync caches until a candidate is isolated.
10. A failed migration is rolled back before capture or drain checks. A
    partial block may rescan through pageblock completion unless skip hints
    are ignored.
11. Releasing isolated free pages clears the count first and restores the
    cached free position only when the aligned release position is newer.
12. The upstream scan finishes with empty migration lists, counted scan
    totals, and a traced result.
13. kcompactd requests use max-order and min-highest merging. A zero order
    does not mutate or wake the daemon.
14. A wakeup checks the retained wait-queue barrier before node suitability.
    An unsuitable node retains its merged request without waking.
15. The worker resets requests before waiting. Freezable timeout returns to
    work only for a non-proactive request, then clears the trigger after
    proactive handling.
16. A proactive scan uses the current fragmentation score before and after
    compaction. No score reduction extends the timeout by the retained defer
    shift.
17. Task flags and freezability are installed before the first request reset
    and cleared on every normal worker exit. A failed kthread creation clears
    the published pointer.

Testing
-------

``CONFIG_COMPACTION_STATE_KUNIT_TEST`` registers the ``compaction-state``
suite. It contains four cases:

1. Suitability policy and deferral reset transitions, including preservation
   of the counter and shift when allocation does not succeed.
2. An entry failure for each of the eight production entries. Every call
   returns ``-EIO``, records exactly one failed entry, publishes no complete
   stage, and leaves task state clear.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure records one rollback, preserves zone and request
   fields, publication state, and task state, and every retry completes.
4. Four concurrent workers, eight iterations per worker, and exact completion
   and entry counts without retained task state.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 32 cases.
All 32 pass with no failure, skip, or diagnostic report.

The Native SMP4 adjacent matrix selects ``direct-reclaim-state`` (5 cases),
``kswapd-state`` (4), ``mm_lifetime`` (6), ``mm-teardown-state`` (4),
``dup_mmap`` (2), ``exit_mmap`` (2), ``mmap-entry-state`` (4),
``mprotect-entry-state`` (6), ``vma-region-state`` (4),
``vma-modify-state`` (4), ``vma_state`` (9), ``brk-entry-state`` (5),
``mremap-entry-state`` (6), ``maple-tree-entry-state`` (5),
``xarray-entry-state`` (7), ``page-table-walk-state`` (8 pass and 1 skip),
``page-table-map-state`` (7), ``gup-pin-state`` (8), and
``process_vm_access_state`` (6). The 19 starts select 103 cases. All 102
runnable cases pass, and one huge-page case skips because the configuration
does not preallocate a 2 MiB huge page. No case fails, and no start reports a
diagnostic.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those images. The focused and adjacent logs contain no
unexpected ``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency
complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports all eight production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 139 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all eight C production definitions, zero
package helpers, and no Rust production entry.

All eight vmlinux images define each production entry exactly once and define
none of them as an exported symbol. External-module probes that reference all
eight entries report each entry undefined in Native, Fallback, and Production
builds.

Disassembly is nonempty for every entry. The Native instruction counts for the
eight entries in entry-list order are 218, 109, 63, 64, 128, 124, 69, and 47.
Production counts are 183, 79, 30, 31, 92, 96, 41, and 16. Fallback counts
are 268, 27, 77, 31, 127, 109, 32, and 15.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
Strict checkpatch ignores file path changes, avoid-bug reports, and
``OPEN_ENDED_LINE``. The last reports the clang-format layout of multiline FFI
signatures and KUnit macro calls.
