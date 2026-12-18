.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage E gate
===================

Status
------

Stage E is pending.
Packages E1 through E5 are recorded.
Package E6 and the Stage E gate remain pending.

Scope
-----

Stage E moves interrupt-domain lifecycle, IRQ affinity, threaded-interrupt
lifecycle, clock-event programming, time writes, and POSIX timer clock
selection.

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
   * - E1
     - ``irq-domain-state``
     - Recorded; pending stage integration
   * - E2
     - ``irq-affinity-state``
     - Recorded; pending stage integration
   * - E3
     - ``irq-thread-state``
     - Recorded; pending stage integration
   * - E4
     - ``clockevent-state``
     - Recorded; pending stage integration
   * - E5
     - ``timekeeping-write-state``
     - Recorded; pending stage integration
   * - E6
     - ``posix-timer-clock-state``
     - Pending

Gate conditions
---------------

The Stage E gate opens after all six packages commit on independent branches
and pass their package gates.
The gate must rerun all six focused KUnit suites in an integrated Native
image at SMP1 and SMP4, with ``CONFIG_KUNIT_ALL_TESTS`` disabled.

The gate must record all eight package build classes, focused and adjacent
tests, diagnostic configurations, direct symbol ownership, helper
boundaries, fallback ownership, export classes, external-module ABI,
disassembly, and Production SMP1 and SMP4 startup.

Current evidence
----------------

Package E1 is recorded in :doc:`native-wave7-irq-domain-state`.
It directly defines eight GPL IRQ-domain entries in Rust, retains 72 narrow
helpers and four KUnit controls, and keeps complete C fallback and C-only
paths.

Package E2 is recorded in :doc:`native-wave7-irq-affinity-state`.
It directly defines twelve IRQ-affinity entries in Rust, retains 57 narrow
helpers and three KUnit controls, preserves six GPL exports and six internal
entries, and keeps complete C fallback and C-only paths.

Package E3 is recorded in :doc:`native-wave7-irq-thread-state`.
It directly defines fifteen threaded-IRQ entries in Rust, retains 77 narrow
helpers and four KUnit controls, preserves one GPL export and fourteen internal
entries, and keeps complete C fallback and C-only paths.

Package E4 is recorded in :doc:`native-wave7-clockevent-state`.
It directly defines nineteen clock-event entries in Rust, retains 78 narrow
helpers and the documented KUnit controls, preserves four GPL exports and
fifteen internal entries, and keeps complete C fallback and C-only paths.

Package E5 is recorded in :doc:`native-wave7-timekeeping-write-state`.
It directly defines fourteen timekeeping write entries in Rust, retains 32
narrow helpers and the documented KUnit controls, preserves one ordinary
export and thirteen internal entries, requires ``PM_SLEEP`` and
``RTC_HCTOSYS``, and keeps complete C fallback and C-only paths.

Stage E cannot pass until package E6 and the integrated gate complete.
