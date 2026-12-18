.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage F gate
===================

Status
------

Stage F is pending.
Package F1, ``sched-pelt-state``, is recorded.
Packages F2 through F6 and the Stage F gate remain pending.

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
     - Pending
   * - F3
     - ``sched-dl-bandwidth-state``
     - Pending
   * - F4
     - ``sched-numa-balance-state``
     - Pending
   * - F5
     - ``sched-psi-state``
     - Pending
   * - F6
     - ``sched-stop-state``
     - Pending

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

Stage F cannot pass until packages F2 through F6 and the integrated gate
complete.
