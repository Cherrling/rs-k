.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage F gate
===================

Status
------

Stage F is pending integration.
Packages F1, ``sched-pelt-state``, F2, ``sched-idle-state``, F3,
``sched-dl-bandwidth-state``, F4, ``sched-numa-balance-state``, and F5,
``sched-psi-state``, and F6, ``sched-stop-state``, are recorded.
The Stage F gate remains pending.

Scope
-----

Stage F moves scheduler PELT accounting, idle entry and selection, deadline
bandwidth, NUMA balancing, pressure stall information, and scheduler stop
state.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust and
retains complete C fallback and C-only implementations.

Package status
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - F1
     - ``sched-pelt-state``
     - Recorded; pending stage integration
   * - F2
     - ``sched-idle-state``
     - Recorded; pending stage integration
   * - F3
     - ``sched-dl-bandwidth-state``
     - Recorded; pending stage integration
   * - F4
     - ``sched-numa-balance-state``
     - Recorded; pending stage integration
   * - F5
     - ``sched-psi-state``
     - Recorded; pending stage integration
   * - F6
     - ``sched-stop-state``
     - Recorded; pending stage integration

Gate conditions
---------------

The Stage F gate opens after all six packages commit on independent branches
and pass their package gates.
The gate must rerun all six focused KUnit suites in an integrated Native
image at SMP1 and SMP4, with ``CONFIG_KUNIT_ALL_TESTS`` disabled.

The gate must record all eight package build classes, focused and adjacent
tests, diagnostic configurations, direct symbol ownership, helper
boundaries, fallback ownership, export classes, external-module ABI,
disassembly, and Production SMP1 and SMP4 startup.

Current evidence
----------------

Package F1 is recorded in :doc:`native-wave7-sched-pelt-state`.
It directly defines nine unexported PELT entries in Rust, retains 32 active
helpers and one C KUnit control, keeps ten Rust observers outside the
production helper count, and keeps complete C fallback and C-only paths.
The conditional hardware-pressure implementation and helper remain separate
from the nine-entry gate record.

Package F2 is recorded in :doc:`native-wave7-sched-idle-state`.
It directly defines 22 idle-state entries in Rust, retains 68 active
helpers, preserves the GPL class of ``play_idle_precise()``, keeps eleven
Rust observers outside the production helper count, and keeps complete C
fallback and C-only paths.

Package F3 is recorded in
:doc:`native-wave7-sched-dl-bandwidth-state`.
It directly defines 29 unexported deadline-bandwidth and replenishment
entries in Rust, retains 95 active helpers, keeps 13 Rust observers outside
the production helper count, and keeps complete C fallback and C-only paths.

Package F4 is recorded in
:doc:`native-wave7-sched-numa-balance-state`.
It directly defines 13 unexported NUMA balancing entries and two unexported
adjacent load-balance policy entries in Rust.
It retains 155 active helpers when NUMA balancing is enabled and keeps 19 Rust
KUnit controls outside the production helper count.
PREEMPT_RT retains the same 13 entries as direct no-NUMA Rust fallbacks.
Complete C fallback and C-only paths remain available.

Package F5 is recorded in :doc:`native-wave7-sched-psi-state`.
It directly defines 15 PSI entries in Rust, preserves GPL exports for
``psi_memstall_enter()`` and ``psi_memstall_leave()``, leaves the other 13
entries unexported, retains 174 active helpers, and keeps 14 focused Rust
KUnit controls outside the production helper count.
Complete C fallback, non-direct KASAN, and C-only paths remain available.

Package F6 is recorded in :doc:`native-wave7-sched-stop-state`.
It directly defines 15 stop-task entries in Rust, leaves all 15 entries
unexported, retains 16 active helpers, and keeps 14 focused Rust KUnit
controls outside the production helper count.
Complete C fallback, non-direct KASAN, and C-only paths remain available.
Its C production evidence uses both ``kernel/sched/core.o`` and
``kernel/sched/build_utility.o``.

Stage F cannot pass until the integrated gate completes.
