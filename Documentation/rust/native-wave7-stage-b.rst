.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage B gate
===================

Status
------

Stage B is pending. Package B1, ``mm-teardown-state``, is complete. Packages
B2 through B6 and the Stage B gate remain pending.

Scope
-----

Stage B closes address-space destruction, Maple Tree and XArray entry
boundaries, page-table walks and maps, and GUP pin ownership.

The stage contains six mandatory production packages. Each package must
directly define its selected production entries in Rust and retain a complete
C fallback and C-only implementation.

Package status
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - B1
     - ``mm-teardown-state``
     - Pending stage integration
   * - B2
     - ``maple-tree-entry-state``
     - Pending
   * - B3
     - ``xarray-entry-state``
     - Pending
   * - B4
     - ``page-table-walk-state``
     - Pending
   * - B5
     - ``page-table-map-state``
     - Pending
   * - B6
     - ``gup-pin-state``
     - Pending

Gate conditions
---------------

The Stage B gate opens after all six packages commit on their independent
branches and pass their own validation gates. The gate must rerun all six
focused KUnit suites in an integrated Native image at SMP1 and SMP4, with
``CONFIG_KUNIT_ALL_TESTS`` disabled.

The gate must also record the Native, Fallback, C-only, KASAN, KASAN Native,
KCSAN, PREEMPT_RT with lockdep, and Production builds. It must audit direct
symbol ownership, retained helpers, adapter removal, export classes,
external-module ABI, disassembly, adjacent tests, userspace coverage, and
Production SMP1 and SMP4 startup.

The final Stage B record lists all six package commits, closes every package
dependent, and records the integrated results. A separate
``docs: record native Wave 7 stage B gate`` commit records the gate.

Current evidence
----------------

Package B1 is recorded in :doc:`native-wave7-mm-teardown-state`. It directly
defines ``__mmput()`` in Rust, keeps the 15 existing teardown helpers, retains
the lower-level adapter only when direct entry is disabled, and keeps the
complete C and C-only paths.

Stage B cannot pass until B2 through B6 complete and the integrated gate runs.
