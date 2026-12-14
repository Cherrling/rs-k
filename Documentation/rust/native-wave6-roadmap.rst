.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 6 core expansion
=================================

Scope
-----

Wave 6 expands the native Rust migration from core primitives into the
central memory-management, process, filesystem, block, scheduler, timer,
networking, and driver-core state machines.

The program contains 60 mandatory packages and ten stage gates. The program
also contains ten optional packages. The optional packages start only after
the mandatory work or when progress is ahead of the checkpoint schedule.

Each package must move a closed production boundary. Rust must define every
selected production entry directly. C must retain only a named layout,
architecture primitive, lock or RCU primitive, allocator or page-table
primitive, user-copy operation, callback ABI, hardware boundary, or complete
fallback.

Execution contract
------------------

Each package follows this order:

1. Audit the production entries, C callers, shared layouts, locks, callbacks,
   error paths, fallback switch, and test selectors.
2. Record the retained C boundary with an owner, reason, test, risk, and exit
   condition.
3. Add the native Rust state machine and direct production definitions.
4. Keep the complete C implementation for the disabled configuration.
5. Add focused behavior, failure, rollback, and four-worker concurrency tests.
6. Build Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
   Production configurations with ``LLVM=1 W=1``.
7. Boot the test configurations at SMP1 and SMP4.
8. Inspect symbol ownership, export classes, module ABI, disassembly, and
   helper or adapter changes.
9. Update the roadmap, coverage ledger, package document, and MAINTAINERS.
10. Run formatting, Clippy, Rustdoc, Sphinx, checkpatch, and
    ``git diff --check``.
11. Commit the package on an independent branch.
12. Fast-forward ``master`` and ``rs`` and push the package, ``master``, and
    ``rs`` atomically. Force pushes are prohibited.

Stage G: memory admission and allocator state
---------------------------------------------

Stage G moves the admission and selection state around the page allocator.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``zone-watermark-state``
     - Watermark admission, reserves, suitable orders, and fast path
     - Complete
   * - ``buddy-block-selection-state``
     - Buddy order search, migratetype selection, and fallback lists
     - Complete
   * - ``pageblock-migratetype-state``
     - Pageblock migratetype and fallback-type transitions
     - Complete
   * - ``percpu-allocator-state``
     - Per-CPU page-list refill, drain, and batch selection
     - Complete
   * - ``vmalloc-space-state``
     - Virtual allocation search, alignment, and free-space state
     - Complete
   * - ``memory-hotplug-section-state``
     - Section online, offline, and isolation transitions
     - Complete

The integrated Stage G gate is recorded in :doc:`native-wave6-stage-g`.

Stage H: slab, memory cgroup, swap, and CMA state
-------------------------------------------------

Stage H moves allocation and accounting state above the buddy allocator.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``slab-sheaf-state``
     - Slab sheaf exchange, detach, and refill decisions
     - Complete
   * - ``slab-cache-shrink-state``
     - Cache shrink scanning, reclaim, and destruction order
     - Complete
   * - ``memcg-obj-charge-state``
     - Object charge, uncharge, stock, and drain transitions
     - Complete
   * - ``memcg-lru-state``
     - LRU accounting, reparent, and release transitions
     - Complete
   * - ``swap-slot-state``
     - Swap slot allocation, reuse, and release state
     - Complete
   * - ``cma-area-state``
     - CMA reservation, activation, and release state
     - Complete

The integrated Stage H gate is recorded in :doc:`native-wave6-stage-h`.

Stage I: process construction and execution
--------------------------------------------

Stage I moves process creation, execution transition, child waiting, pidfd,
process-memory access, and restartable-sequence state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``kernel-clone-state``
     - Clone flag validation and task construction selection
     - Complete
   * - ``execve-loader-state``
     - Executable selection, argument publication, and commit
     - Complete
   * - ``wait-child-state``
     - Child selection, wait queue, stop, and reap transitions
     - Complete
   * - ``pidfd-operation-state``
     - Pidfd lookup, signal, and poll operation state
     - Complete
   * - ``process-vm-access-state``
     - Remote process-memory access and partial-copy state
     - Complete
   * - ``rseq-transition-state``
     - Restartable-sequence registration and execution transitions
     - Complete

Eighteen of the 60 mandatory packages are complete. Stage I has completed
all six of its packages.

The integrated Stage I gate is recorded in :doc:`native-wave6-stage-i`.

Stage J: namespaces, capabilities, keys, security, and audit
------------------------------------------------------------

Stage J moves process-security state and its failure rollback.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``user-namespace-state``
     - User namespace ownership and reference transitions
     - Complete
   * - ``unshare-setns-state``
     - Namespace unshare and set-namespace commit order
     - Complete
   * - ``capability-transition-state``
     - Effective, permitted, inheritable, and ambient transitions
     - Complete
   * - ``keyring-link-state``
     - Keyring link, unlink, and permission transitions
     - Complete
   * - ``seccomp-filter-state``
     - Filter installation, mode transition, and action selection
     - Complete
   * - ``audit-syscall-state``
     - Syscall audit admission and record state
     - Complete

Twenty-four of the 60 mandatory packages are complete. Stage J has completed
all six of its packages.

The integrated Stage J gate is recorded in :doc:`native-wave6-stage-j`.

Stage K: address spaces, VFS objects, and file locks
----------------------------------------------------

Stage K moves central filesystem state and object-lifetime decisions.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``iov-iter-state``
     - I/O-vector import, advance, revert, and completion state
     - Complete
   * - ``address-space-state``
     - Address-space invalidation and range publication state
     - Complete
   * - ``splice-pipe-state``
     - Pipe buffer movement and splice completion state
     - Complete
   * - ``fsnotify-event-state``
     - Event allocation, merge, queue, and delivery state
     - Complete
   * - ``dcache-shrink-state``
     - Dentry shrink, isolate, and release state
     - Complete
   * - ``file-lock-state``
     - File-lock lookup, conflict, insert, and removal state
     - Complete

Forty-two of the 60 mandatory packages are complete. Stages K, L, and M have
completed all six packages in each stage.

The integrated Stage K gate is recorded in :doc:`native-wave6-stage-k`.
The integrated Stage L gate is recorded in :doc:`native-wave6-stage-l`.
The integrated Stage M gate is recorded in :doc:`native-wave6-stage-m`.
The six Stage L packages are recorded in
:doc:`native-wave6-bio-vector-state`, :doc:`native-wave6-bio-split-state`,
:doc:`native-wave6-bio-integrity-state`,
:doc:`native-wave6-request-merge-state`,
:doc:`native-wave6-blk-mq-tag-state`, and
:doc:`native-wave6-writeback-io-state`.
The first Stage M package is recorded in
:doc:`native-wave6-futex-wait-wake-state`.
The second Stage M package is recorded in
:doc:`native-wave6-futex-requeue-state`.
The third Stage M package is recorded in
:doc:`native-wave6-futex-pi-state`.
The fourth Stage M package is recorded in
:doc:`native-wave6-sched-cfs-bandwidth-state`.
The fifth Stage M package is recorded in
:doc:`native-wave6-sched-rt-group-state`.
The sixth Stage M package is recorded in
:doc:`native-wave6-sched-uclamp-state`.

Stage L: block I/O state
------------------------

Stage L moves bio and request state below the filesystem layer.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``bio-vector-state``
     - Bio vector append, extraction, and cleanup state
     - Complete
   * - ``bio-split-state``
     - Split-boundary calculation and completion state
     - Complete
   * - ``bio-integrity-state``
     - Integrity payload generation and verification state
     - Complete
   * - ``request-merge-state``
     - Request merge eligibility and list transition state
     - Complete
   * - ``blk-mq-tag-state``
     - Tag allocation, reservation, and timeout state
     - Complete
   * - ``writeback-io-state``
     - Writeback work selection, completion, and error state
     - Complete

Stage M: scheduler and futex state
----------------------------------

Stage M moves central scheduler policy state and futex arbitration.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``futex-wait-wake-state``
     - Futex wait, wake, queue, and return-transition state
     - Complete
   * - ``futex-requeue-state``
     - Requeue range selection and move rollback state
     - Complete
   * - ``futex-pi-state``
     - Priority-inheritance owner and waiter transition state
     - Complete
   * - ``sched-cfs-bandwidth-state``
     - CFS quota, period, throttle, and unthrottle state
     - Complete
   * - ``sched-rt-group-state``
     - RT group runtime, replenishment, and admission state
     - Complete
   * - ``sched-uclamp-state``
     - Utilization-clamp request and effective-value state
     - Complete

Stage N: timer and time state
-----------------------------

Stage N moves timer delivery and timekeeping read paths.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``timerfd-state``
     - Timerfd expiration, read, and reprogram state
     - Complete
   * - ``alarmtimer-state``
     - Alarm timer selection, delivery, and cancellation state
     - Complete
   * - ``posix-cpu-timer-state``
     - CPU timer accounting, expiry, and signal state
     - Complete
   * - ``clocksource-watchdog-state``
     - Watchdog selection, validation, and reset state
     - Complete
   * - ``tick-broadcast-state``
     - Broadcast entry, exit, and CPU handoff state
     - Complete
   * - ``timekeeping-read-state``
     - Time snapshot, sequence, and fallback read state
     - Complete

Forty-eight of the 60 mandatory packages are complete. All six Stage N
packages are recorded in :doc:`native-wave6-timerfd-state`,
:doc:`native-wave6-alarmtimer-state`,
:doc:`native-wave6-posix-cpu-timer-state`,
:doc:`native-wave6-clocksource-watchdog-state`,
:doc:`native-wave6-tick-broadcast-state`, and
:doc:`native-wave6-timekeeping-read-state`.

The integrated Stage N gate is recorded in :doc:`native-wave6-stage-n`.

Stage O: socket and transport state
-----------------------------------

Stage O moves the central UDP and TCP production state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``udp-send-state``
     - UDP payload send, route, checksum, and error state
     - Complete
   * - ``udp-receive-state``
     - UDP queue, checksum, and receive delivery state
     - Complete
   * - ``tcp-send-state``
     - TCP send admission, queue, and transmit state
     - Complete
   * - ``tcp-write-queue-state``
     - TCP write-queue collision and memory state
     - Complete
   * - ``tcp-loss-recovery-state``
     - TCP loss detection and recovery transition state
     - Complete
   * - ``socket-option-state``
     - Socket option validation, lookup, and publication state
     - Complete

Fifty-four of the 60 mandatory packages are complete. The six Stage O packages
are recorded in :doc:`native-wave6-udp-send-state`,
:doc:`native-wave6-udp-receive-state`, :doc:`native-wave6-tcp-send-state`,
:doc:`native-wave6-tcp-write-queue-state`,
:doc:`native-wave6-tcp-loss-recovery-state`, and
:doc:`native-wave6-socket-option-state`.

The integrated Stage O gate is recorded in :doc:`native-wave6-stage-o`.

Stage P: driver and power core state
------------------------------------

Stage P moves the shared driver-core and power-management state.
``driver-probe-state`` is complete and recorded in
:doc:`native-wave6-driver-probe-state`.
``device-link-state`` is complete and recorded in
:doc:`native-wave6-device-link-state`.
``pm-runtime-state`` is complete and recorded in
:doc:`native-wave6-pm-runtime-state`.
``sysfs-attribute-state`` is complete and recorded in
:doc:`native-wave6-sysfs-attribute-state`.
``dma-mapping-sync-state`` is complete and recorded in
:doc:`native-wave6-dma-mapping-sync-state`.
``deferred-probe-state`` is complete and recorded in
:doc:`native-wave6-deferred-probe-state`.

All 60 mandatory packages are complete.
The integrated Stage P gate passed and is recorded in
:doc:`native-wave6-stage-p`.
All ten stage gates are complete.
The mandatory objective is complete.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``driver-probe-state``
     - Driver match, probe, defer, and rollback state
     - Complete
   * - ``device-link-state``
     - Device-link dependency and state transition
     - Complete
   * - ``pm-runtime-state``
     - Runtime-PM reference, idle, suspend, and resume state
     - Complete
   * - ``sysfs-attribute-state``
     - Attribute lookup, show, store, and removal state
     - Complete
   * - ``dma-mapping-sync-state``
     - DMA mapping synchronization and direction state
     - Complete
   * - ``deferred-probe-state``
     - Deferred-probe queue and retry state
     - Complete

Optional packages
-----------------

The optional packages run in this order after the completed mandatory work:

1. ``memblock-reservation-state``.
2. ``page-owner-state``.
3. ``zswap-pool-state``.
4. ``userfaultfd-state``.
5. ``io-uring-request-state``.
6. ``netlink-message-state``.
7. ``xdp-action-state``.
8. ``tracepoint-state``.
9. ``perf-event-state``.
10. ``rust-migration-gate-tool``.

``memblock-reservation-state`` is complete and recorded in
:doc:`native-wave6-memblock-reservation-state`.
``page-owner-state`` is complete and recorded in
:doc:`native-wave6-page-owner-state`.
``zswap-pool-state`` is complete and recorded in
:doc:`native-wave6-zswap-pool-state`.
``userfaultfd-state`` is complete and recorded in
:doc:`native-wave6-userfaultfd-state`.
``io-uring-request-state`` is complete and recorded in
:doc:`native-wave6-io-uring-request-state`.
``netlink-message-state`` is complete and recorded in
:doc:`native-wave6-netlink-message-state`.
``xdp-action-state`` is complete and recorded in
:doc:`native-wave6-xdp-action-state`.
``tracepoint-state`` is complete and recorded in
:doc:`native-wave6-tracepoint-state`.
``perf-event-state`` is complete and recorded in
:doc:`native-wave6-perf-event-state`.
``rust-migration-gate-tool`` is complete and recorded in
:doc:`native-wave6-rust-migration-gate-tool`.
All ten optional packages are complete.

The migration-gate tool records source ownership, boundary inventory,
configuration coverage, symbol class, and stage status. The other optional
packages follow the same direct-entry and validation rules as a mandatory
package.

Checkpoint and gate rules
-------------------------

A checkpoint is written every six hours. It records completed packages,
current configuration, build and boot evidence, failed checks, remaining
risk, and the next action.

A stage gate runs after all packages in the stage. The gate integrates the
stage in one test image and repeats the focused suites, adjacent suites,
symbol audit, module ABI audit, and diagnostic configurations.

A failed gate blocks the next stage. A package can use an equivalent package
from the same stage when the original package cannot meet the direct-entry
rules. The package count and gate conditions cannot be reduced.

After 216 hours, new optional work stops while the mandatory stages remain
incomplete. All effort then goes to the mandatory stages.

Completion condition
--------------------

Wave 6 is complete only when all 60 mandatory packages and all ten stage
gates have passed and the commits are present on ``master`` and ``rs``.
Optional packages do not block the mandatory completion condition.
