.. SPDX-License-Identifier: GPL-2.0

Wave 7 native kswapd state
==========================

Scope
-----

This package closes the native background-reclaim wakeup, balance, sleep,
hopeless-state, and thread-lifecycle boundaries.
``CONFIG_RUST_KSWAPD_STATE`` selects direct Rust definitions after the
direct-reclaim package is enabled.

Rust directly defines six production entries:

* ``wakeup_kswapd()``
* ``kswapd_run()``
* ``kswapd_stop()``
* ``kswapd_clear_hopeless()``
* ``kswapd_try_clear_hopeless()``
* ``kswapd_test_hopeless()``

The module also owns the shared background worker and node-balance functions.
These functions are private Rust implementation symbols and do not select
additional production entries.

Disabling ``CONFIG_RUST_KSWAPD_STATE`` restores the complete C
implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/kswapd_state.rs`` defines the six production entries with their
original signatures. Rust owns the background worker loop and task role,
allocation-order fallback, node balance and priority selection, watermark
boost accounting, direct aging and soft-limit order, LRU and node movement,
premature-wakeup recovery, wait and sleep state, freezer and stop checks,
hopeless-node decisions, and thread creation, publication, wakeup, stop, and
rollback.

C helpers expose retained state, locks, layout, scheduler operations, and
reclaim primitives. They do not select a watermark mode, zone order, reclaim
priority, boost lifetime, close condition, sleep outcome, reset reason, thread
lifecycle transition, or final balance result.

The package depends on ``CONFIG_RUST_DIRECT_RECLAIM_STATE``. Its Rust code
reuses the retained scan-control, managed-zone iterator, watermark,
compaction, soft-limit, and direct-reclaim entry boundary from that package.
This dependency does not add or remove any helper from the direct-reclaim
contract.

The six production entries preserve their original unexported ABI. Rust
suppresses automatic exports for them and the KUnit controls in the selected
configuration. No common ``EXPORT_SYMBOL*`` declaration applies to these
entries.

Retained C boundary
-------------------

Seventy-nine helpers in ``include/linux/kswapd-state-rust.h`` form the complete
new C boundary. The helper prefix is ``rust_helper_kswapd_``. Every helper is
enabled only with ``CONFIG_RUST_KSWAPD_STATE`` and provides one layout
operation, lock, query, accounting operation, wait-queue operation, scheduler
primitive, or callback ABI.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request fields, congestion flags, and failure state
     - C node layout, atomic, bit, and flag interfaces
     - Allocation order, highest zone, failure count, writeback counter,
       reclaim-active bits, and congestion bits use retained node ownership.
       Rust owns comparison, saturation, reset, clear, and transition policy.
     - wakeup, hopeless state, rollback, KCSAN, and four workers.
   * - Zone traversal, state, and watermarks
     - C zone, page-state, watermark, and boost interfaces
     - Managed-zone identity and order, state and snapshot reads,
       per-CPU drift, minimum, high and promotion marks, strict watermark
       checks, and locked boost reduction use retained zone state. Rust owns
       traversal direction, mode selection, item selection, snapshot
       admission, balance result, and saved boost lifetime.
     - balance policy, wakeup, KASAN Native, KCSAN, and disassembly.
   * - Memcg and LRU background aging
     - C memcg, LRU, generation, and active-list primitives
     - Full memcg iteration, root and memcg LRU lookup, anonymous aging
       admission, inactive-list ratio, active-list movement, and generation
       aging use retained memcg and LRU ownership. Rust owns the do-while age
       order, mode switch, early stop, and memcg traversal.
     - balance policy, direct aging, KASAN Native, and PREEMPT_RT.
   * - Scan control and reclaim call boundary
     - C direct-reclaim helpers and Rust direct-reclaim entries
     - Scan reset, scan fields, reclaim flags, managed-zone iteration,
       watermark and compaction queries, soft-limit scan, refault snapshots,
       direct admission, and node shrink use the retained Stage C1 boundary.
       Rust owns background initialization, limits, call order, updates, and
       results.
     - full balance, wakeup, KUnit, KCSAN, and four workers.
   * - Wait queue and scheduler sleep
     - C wait, scheduler, timer, and freezer interfaces
     - Wait-entry initialization, queue insertion, removal, timeout,
       no-timeout scheduling, freezing, kthread stop, and freezable stop use
       retained scheduler ownership. Rust owns queue state, short and full
       sleep selection, premature-wakeup recovery, thresholds, and events.
     - sleep policy, rollback, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Task role, locks, and accounting
     - C task flags, node lock, PSI, filesystem-reclaim, vmstat, and trace
       interfaces
     - Kswapd task flags, node lifecycle lock, PSI nesting, filesystem
       reclaim-lock lifetime, event counts, per-CPU thresholds, and trace
       points use retained task and instrument state. Rust owns scope order
       and release on every path.
     - all entries, rollback, KASAN Native, KCSAN, lockdep, and disassembly.
   * - Compaction handoff
     - C isolation and kcompactd interfaces
     - Isolation-cache reset, allocation-order compaction wakeup, and
       pageblock compaction wakeup use retained compaction state. Rust owns
       whether balance and sleep request compaction.
     - balance policy, sleep policy, wakeup, and injected failures.
   * - Thread lifecycle and callback ABI
     - C kthread, node lookup, error-pointer, reporting, and boot-state
       interfaces
     - Delayed kthread creation with the Rust callback, start, stop, error
       detection, reporting, stop-before-start behavior, and fatal boot
       validation use retained kthread and boot state. Rust owns the worker
       loop, publication order, rollback, and fatal decision.
     - run and stop entries, failure matrix, rollback and retry, KCSAN, and
       PREEMPT_RT.
   * - Direct symbol and configuration ownership
     - Rust entry module with C Kconfig, declarations, and fallback
       implementations
     - Rust directly defines all six production entries. Rust also owns the
       private worker and balance implementation. C retains complete fallback
       and C-only implementations and 79 narrow helpers.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A request-field defect can raise or clear the wrong order or zone,
clobber a concurrent wakeup, or publish a thread without a valid lifecycle
state. A balance defect can scan the wrong zones, keep an obsolete boost,
change priorities without progress, write back during boost-only reclaim, or
release a task reclaim state too early. A sleep defect can miss a premature
wakeup, retain stale thresholds, sleep after a stop request, or leave a wait
entry queued. A helper boundary defect can select a transition in C or leave a
selected C definition in Native or Production objects.

Exit condition: Remove a row when Rust can own the named layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all six production entries,
the 79 helpers are the complete new C boundary, the original unexported ABI
remains unchanged, Fallback and C-only retain complete implementations, and
all focused, adjacent, diagnostic, object, symbol, ABI, Production-boot, and
documentation gates pass.

Ordering and invariants
-----------------------

1. A fresh kswapd task stops without changing node state when a create and
   publication rollback stops it before its first wakeup. Otherwise, task
   flags and freezable state are installed before the first request reset.
2. The worker initializes request order to zero and highest zone to the
   invalid sentinel. It reads a valid previous highest zone when that sentinel
   is selected and resets both request fields after each sleep cycle.
3. Wakeup rejects unmanaged zones and cpuset-disallowed zones. It raises the
   request order and highest zone, restores both exact values on an injected
   progress failure, and returns before wakeup when no waiter is active.
4. A hopeless node, a balanced node without a watermark boost, and a request
   without direct reclaim stop normal kswapd wakeup. A request without direct
   reclaim wakes compaction for the requested order.
5. Balance snapshots boosts only from managed zones at or below the requested
   highest zone. It saves each boost and its zone, sums the active boost, and
   keeps the sum unchanged for final accounting.
6. Balance marks eligible zones active before its priority loop. Every pass
   resets the reclaim index, promotes it to the highest managed zone when
   buffer heads are over limit, and checks balance before boost or scan work.
7. A failed balance with a boost consumes the boost and restarts the priority
   loop with the original priority. A balanced pass without a boost exits.
8. Background aging runs before soft-limit reclaim and node shrink. Reclaim
   writes or swaps pages only after boost consumption is complete. Direct
   admission wakes PFMEMALLOC waiters after the node has made progress.
9. Each pass checks freezer and stop state with the filesystem-reclaim lock
   released and reacquires the lock before continuing. Progress subtracts
   from the remaining boost, stops on zero boost progress, and changes
   priority only for requested raising or no progress.
10. A zero-result priority loop retries once without cache trimming and then
    records a failure only when the original pass was not boosted.
11. Balance always clears active-zone bits. Boosted passes reduce each saved
    boost under the zone lock and wake pageblock compaction. Refault,
    filesystem-reclaim, PSI, task-state, and trace lifetimes close in the
    original order.
12. A short sleep restores request fields only after a premature wakeup and
    checks full-sleep eligibility only when the short sleep completed. A full
    sleep lowers and restores per-CPU thresholds around the scheduler sleep.
13. An allocation-order fallback rechecks sleep before another balance pass.
    Run and stop serialize task publication and removal under the node lock.
    A run failure leaves no task or lock held, and an injected rollback stops
    and unpublishes a new task.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define all six production entries. Their ``mm/vmscan.o`` objects
define none of those implementations and retain exactly 79
``rust_helper_kswapd_*`` helpers.

Fallback and non-direct KASAN ``mm/vmscan.o`` objects define all six complete
C production entries. They define zero package helpers. C-only
``mm/vmscan.o`` also defines the complete C implementations and zero package
helpers. Rust objects, when present in Fallback and non-direct KASAN builds,
define none of the six implementations.

The six production entries and all KUnit controls are unexported. No package
symbol enters ``Module.symvers``. External-module probes that reference all
six entries report each entry undefined in Native, Fallback, and Production
builds.

Testing
-------

``CONFIG_KSWAPD_STATE_KUNIT_TEST`` registers the ``kswapd-state`` suite. It
contains four cases:

1. Hopeless and clear-state outcomes, public policy selectors, and the absence
   of retained task reclaim state.
2. An entry failure for each of the six production entries. Every call returns
   ``-EIO``, records exactly one failed entry, publishes no complete stage,
   and leaves task reclaim state clear.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure records one rollback, preserves request fields,
   failure state, and task publication, and every retry completes.
4. Four concurrent workers, eight iterations per worker, and exact completion
   and entry counts without retained task state.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 32 cases.
All 32 pass with no failure or skip.

The Native SMP4 adjacent matrix selects ``direct-reclaim-state`` (5 cases),
``mm_lifetime`` (6), ``mm-teardown-state`` (4), ``dup_mmap`` (2),
``exit_mmap`` (2), ``mmap-entry-state`` (4), ``mprotect-entry-state`` (6),
``vma-region-state`` (4), ``vma-modify-state`` (4),
``page-table-map-state`` (7), ``gup-pin-state`` (8), and
``process_vm_access_state`` (6). The twelve starts select 58 cases. All 58
pass with no failure or skip.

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

The object audit reports the six production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 79 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all six C production definitions, zero
package helpers, and no Rust production entry.

All eight builds preserve the pre-package module ABI. The external-module
probe references the six entries and reports only those expected undefined
symbols. Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, and commit-message checks pass for
the package record and this document.
