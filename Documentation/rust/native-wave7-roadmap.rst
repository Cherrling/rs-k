.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 7 core closure
===============================

Scope
-----

Wave 7 closes the remaining public and internal C ABI adapters around the core
memory-management, concurrency, scheduler, process, filesystem, networking,
block, and driver-core state machines.

The program contains 12 stages, 72 mandatory packages, 12 stage gates, and ten
optional packages. Each stage has six mandatory packages and a planned budget
of about 20 hours. The full program has an estimated budget of about 240 hours.

Execution contract
------------------

Each package must close one production boundary.
Rust must directly define every selected production entry.
C must retain only a named layout, architecture primitive, lock or RCU
primitive, allocator or page-table primitive, user-copy operation, callback
ABI, hardware boundary, or complete fallback.

Each package keeps a complete C fallback and a C-only implementation.
Each package adds focused behavior, failure, rollback, and four-worker
concurrency tests.
Each package passes eight ``LLVM=1 W=1`` configurations, focused SMP1 and SMP4
boots, adjacent tests, symbol ownership, export class, external-module ABI,
disassembly, documentation, Rustfmt, Clippy, Rustdoc, Sphinx, clang-format,
checkpatch, and diff checks.

Packages use independent branches named ``rs-core/wave7-PACKAGE``.
Each package has one commit.
An atomic push publishes the package branch, ``master``, and ``rs``.
Force pushes are prohibited.

A stage gate runs after all six packages in that stage complete.
The next stage cannot start until the current stage gate passes.
The roadmap, coverage ledger, package document, boundary inventory, index,
MAINTAINERS, and stage gate record are updated with each closed boundary.

Stage A: memory-map entry closure
---------------------------------

Stage A replaces the remaining C public and internal adapters around mapping
creation, VMA modification, remapping, and protection changes.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``mmap-entry-state``
     - Direct ``do_mmap()`` entry, output ABI, and mapping policy
     - Complete
   * - ``brk-entry-state``
     - Direct ``brk`` entry and heap-growth state
     - Complete
   * - ``vma-region-state``
     - Direct VMA region creation and installation boundary
     - Complete
   * - ``vma-modify-state``
     - Direct copy, expand, split, shrink, modify, and merge state
     - Complete
   * - ``mremap-entry-state``
     - Direct remap entry, movement, resize, and rollback state
     - Complete
   * - ``mprotect-entry-state``
     - Direct protection entry, fixup, and page-protection transition state
     - Complete

The integrated Stage A gate is recorded in :doc:`native-wave7-stage-a`.

Stage B: address-space teardown and page tables
-----------------------------------------------

Stage B closes address-space destruction, Maple Tree and XArray entry
boundaries, page-table walks and maps, and GUP pin ownership.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``mm-teardown-state``
     - Address-space teardown ordering and release state
     - Complete
   * - ``maple-tree-entry-state``
     - Public Maple Tree traversal and store entries
     - Complete
   * - ``xarray-entry-state``
     - Public XArray load, find, store, and destruction entries
     - Complete
   * - ``page-table-walk-state``
     - Page-table traversal, bounds, and lock state
     - Complete
   * - ``page-table-map-state``
     - Page-table installation, update, and TLB ordering state
     - Complete
   * - ``gup-pin-state``
     - GUP pin acquisition, failure recovery, and release state
     - Complete

The integrated Stage B gate is recorded in :doc:`native-wave7-stage-b`.

Stage C: reclaim and memory policy
----------------------------------

Stage C moves direct reclaim, background reclaim, compaction, memory locking,
NUMA policy, and OOM selection state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``direct-reclaim-state``
     - Direct reclaim admission, scan, and retry state
     - Complete
   * - ``kswapd-state``
     - Background reclaim wakeup, balance, and sleep state
     - Complete
   * - ``compaction-state``
     - Compaction scan, migration, and rollback state
     - Complete
   * - ``mlock-state``
     - Memory-locking admission, folio transition, and quota state
     - Complete
   * - ``numa-mempolicy-state``
     - NUMA policy lookup, fallback, and rebinding state
     - Complete
   * - ``oom-kill-state``
     - OOM victim selection, exclusion, and reaping state
     - Complete

Package C4 replaces the planned ``hugepage-split-state`` package. Transparent
huge-page support depends on ``!PREEMPT_RT`` in ``mm/Kconfig``, so
``mm/huge_memory.o`` is absent from the required PREEMPT_RT build class. That
configuration cannot enable the package or verify direct Rust entries in all
eight build classes. ``mlock-state`` closes a separate Stage C reclaim and
memory-policy boundary and preserves the required package count.

The integrated Stage C gate is recorded in :doc:`native-wave7-stage-c`.

Stage D: RCU and concurrency core
---------------------------------

Stage D moves grace periods, task-RCU progression, per-CPU reader-writer
semaphores, CPU stop sequencing, and rescuer lifecycle decisions.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``rcu-gp-state``
     - RCU grace-period start, progression, and completion state
     - Complete
   * - ``srcu-gp-state``
     - SRCU grace-period and reader-index state
     - Complete
   * - ``rcu-tasks-state``
     - RCU tasks grace-period progression and callback state
     - Complete
   * - ``percpu-rwsem-state``
     - Per-CPU reader-writer semaphore admission and wakeup state
     - Complete
   * - ``stop-machine-state``
     - Stop-CPU request, acknowledgment, and release state
     - Complete
   * - ``workqueue-rescuer-state``
     - Worker-pool rescuer creation, wakeup, and release state
     - Complete

The integrated Stage D gate is recorded in :doc:`native-wave7-stage-d`.

Stage E: interrupt and time writes
----------------------------------

Stage E moves interrupt-domain allocation and release, affinity, threaded
interrupt lifecycle, clock-event programming, time writes, and POSIX timer
clock selection.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``irq-domain-state``
     - IRQ-domain allocation, hierarchy, and release state
     - Complete
   * - ``irq-affinity-state``
     - IRQ affinity selection, migration, and update state
     - Complete
   * - ``irq-thread-state``
     - Threaded-interrupt wakeup, completion, and teardown state
     - Complete
   * - ``clockevent-state``
     - Clock-event programming, broadcast, and replacement state
     - Complete
   * - ``timekeeping-write-state``
     - Time write validation, sequencing, and publication state
     - Complete
   * - ``posix-timer-clock-state``
     - POSIX timer clock selection, migration, and expiry state
     - Complete

The integrated Stage E gate is recorded in :doc:`native-wave7-stage-e`.

Stage F: scheduler core
-----------------------

Stage F moves PELT accounting, idle entry and selection, deadline bandwidth,
NUMA balancing, pressure stall information, and scheduler stop state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``sched-pelt-state``
     - PELT decay, update, and propagation state
     - Complete
   * - ``sched-idle-state``
     - Idle selection, entry, and exit state
     - Complete
   * - ``sched-dl-bandwidth-state``
     - Deadline admission, replenishment, and throttling state
     - Complete
   * - ``sched-numa-balance-state``
     - NUMA fault, migration, and periodic balance state
     - Complete
   * - ``sched-psi-state``
     - PSI time, trigger, and window state
     - Complete
   * - ``sched-stop-state``
     - Scheduler stop task creation, wakeup, and completion state
     - Complete

The integrated Stage F gate is recorded in :doc:`native-wave7-stage-f`.

Stage G: task, control group, and hotplug
-----------------------------------------

Stage G moves thread lifecycle, PID namespaces, signal control, control-group
task migration and release, and CPU hotplug state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``kthread-lifecycle-state``
     - Kernel-thread creation, parking, wakeup, and exit state
     - Complete
   * - ``pid-namespace-state``
     - PID allocation, visibility, and namespace teardown state
     - Complete
   * - ``signal-control-state``
     - Signal action, state, and ptrace-control transitions
     - Complete
   * - ``cgroup-task-migration-state``
     - Control-group task migration and failure recovery state
     - Complete
   * - ``cgroup-release-state``
     - Control-group release and hierarchy teardown state
     - Complete
   * - ``cpu-hotplug-state``
     - CPU online, offline, teardown, and rollback state
     - Complete

The integrated Stage G gate is recorded in :doc:`native-wave7-stage-g`.

Stage H: VFS and filesystem core
--------------------------------

Stage H moves superblock synchronization, inode shrink, filesystem
notification groups, pipe buffers, filesystem context, and poll/select state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``superblock-sync-state``
     - Superblock writeback and synchronization state
     - Complete
   * - ``inode-shrink-state``
     - Inode cache shrink, reclaim, and disposal state
     - Complete
   * - ``fsnotify-group-state``
     - Notification-group allocation, marks, and release state
     - Complete
   * - ``pipe-buffer-state``
     - Pipe buffer reservation, fill, merge, and release state
     - Complete
   * - ``fs-context-state``
     - Filesystem-context creation, parsing, and release state
     - Complete
   * - ``poll-select-state``
     - Poll and select wait registration, readiness, and timeout state
     - Complete

The integrated Stage H gate is recorded in :doc:`native-wave7-stage-h`.

Stage I: socket core
--------------------

Stage I moves socket memory accounting, receive queues, error handling,
filters, wakeups, and control-group ownership state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``socket-memory-state``
     - Socket memory accounting and pressure admission state
     - Complete
   * - ``socket-receive-queue-state``
     - Receive-queue insertion, coalescing, and purge state
     - Complete
   * - ``socket-error-state``
     - Socket error publication, collection, and clear state
     - Complete
   * - ``socket-filter-state``
     - Attached filter lifecycle and execution-result state
     - Complete
   * - ``socket-wake-state``
     - Socket wakeup selection, callback, and deferral state
     - Complete
   * - ``socket-cgroup-state``
     - Socket control-group ownership and transfer state
     - Complete

The integrated Stage I gate is recorded in :doc:`native-wave7-stage-i`.

Stage J: routing and packet pipeline
------------------------------------

Stage J moves IPv4 and IPv6 route lookup, GRO aggregation, GSO segmentation,
netfilter verdict handling, and connection tracking.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``ipv4-route-lookup-state``
     - IPv4 route lookup, cache, and exception state
     - Complete
   * - ``ipv6-route-lookup-state``
     - IPv6 route lookup, exception, and next-header state
     - Complete
   * - ``gro-aggregate-state``
     - GRO packet comparison, aggregation, and completion state
     - Complete
   * - ``gso-segment-state``
     - GSO validation, segment planning, and completion state
     - Complete
   * - ``netfilter-verdict-state``
     - Netfilter verdict evaluation and rule traversal state
     - Complete
   * - ``netfilter-conntrack-state``
     - Connection-tracking lookup, confirmation, and expiry state
     - Complete

The integrated Stage J gate is recorded in :doc:`native-wave7-stage-j`.

Stage K: block layer core
-------------------------

Stage K moves blk-mq request allocation, scheduler and elevator switches,
timeouts, throttling, and gendisk lifecycle state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``blk-mq-request-state``
     - Request allocation, dispatch, completion, and release state
     - Complete
   * - ``blk-mq-scheduler-state``
     - Scheduler insertion, issue, completion, and teardown state
     - Complete
   * - ``elevator-switch-state``
     - Elevator registration, selection, and switch rollback state
     - Complete
   * - ``request-timeout-state``
     - Request timeout dispatch, reset, and abort state
     - Complete
   * - ``block-throttle-state``
     - Block throttle admission, charge, and replenishment state
     - Complete
   * - ``gendisk-lifecycle-state``
     - Disk allocation, registration, deletion, and release state
     - Complete

The integrated Stage K gate is recorded in :doc:`native-wave7-stage-k`.

Stage L: driver core and asynchronous interfaces
------------------------------------------------

Stage L moves the component framework, power domains, device uevents,
firmware loading, device attribute groups, and asynchronous probe state.

.. list-table::
   :header-rows: 1

   * - Package
     - Primary production state
     - Status
   * - ``component-framework-state``
     - Component matching, binding, unbinding, and rollback state
     - Complete
   * - ``power-domain-state``
     - Power-domain attachment, enabling, disabling, and release state
     - Complete
   * - ``device-uevent-state``
     - Device uevent assembly, filtering, and publication state
     - Complete
   * - ``firmware-load-state``
     - Firmware lookup, fallback, loading, and timeout state
     - Complete
   * - ``device-attribute-group-state``
     - Device attribute-group creation, visibility, and removal state
     - Complete
   * - ``driver-async-probe-state``
     - Asynchronous probe ownership, dependency, and completion state
     - Complete

The integrated Stage L gate is recorded in :doc:`native-wave7-stage-l`.

Optional packages
-----------------

Optional packages start after the mandatory objective completes or when
progress is ahead of the checkpoint schedule. They use the same direct-entry
and validation rules. Each completed optional package is recorded in the
coverage ledger before it enters the wave report.

``epoll-watch-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-epoll-watch-state`.

``usermode-helper-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-usermode-helper-state`.

``key-lifecycle-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-key-lifecycle-state`.

``bpf-program-ref-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-bpf-program-ref-state`.

``bpf-map-lifecycle-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-bpf-map-lifecycle-state`.

``audit-rule-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-audit-rule-state`.

``netlink-port-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-netlink-port-state`.

``io-uring-submission-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-io-uring-submission-state`.

``perf-context-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-perf-context-state`.

``crypto-transform-state`` is complete.
Its evidence is recorded in :doc:`native-wave7-crypto-transform-state`.

All ten optional packages are complete.

1. ``epoll-watch-state``.
2. ``usermode-helper-state``.
3. ``key-lifecycle-state``.
4. ``bpf-program-ref-state``.
5. ``bpf-map-lifecycle-state``.
6. ``audit-rule-state``.
7. ``netlink-port-state``.
8. ``io-uring-submission-state``.
9. ``perf-context-state``.
10. ``crypto-transform-state``.

Checkpoint and gate rules
-------------------------

A checkpoint is written every six hours. It records completed packages,
current build and boot evidence, failed checks, remaining risks, and the next
action.

At 216 elapsed hours, no new optional package starts until all mandatory
packages and stage gates complete.

Only the 72 mandatory packages and 12 stage gates can complete the mandatory
objective. Completion requires a Wave 7 report with zero failures and commits
present on both ``master`` and ``rs``.

The Wave 7 mandatory objective is complete.
The final report is recorded in :doc:`native-wave7-final-report`.
The optional package sequence completed all ten packages ending with
``crypto-transform-state``.
