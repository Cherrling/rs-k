.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage B gate
===================

Status
------

Stage B is pending. Packages B1, ``mm-teardown-state``, B2,
``maple-tree-entry-state``, B3, ``xarray-entry-state``, and B4,
``page-table-walk-state``, B5, ``page-table-map-state``, and B6,
``gup-pin-state``, are complete. The Stage B gate remains pending.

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
     - ``ede87c59a807e2ddb1ef284425b125295a85b0a9``
   * - B2
     - ``maple-tree-entry-state``
     - Pending stage integration
   * - B3
     - ``xarray-entry-state``
     - Pending
   * - B4
     - ``page-table-walk-state``
     - Pending stage integration
   * - B5
     - ``page-table-map-state``
     - Pending stage integration
   * - B6
     - ``gup-pin-state``
     - Pending stage integration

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

Package B2 is recorded in :doc:`native-wave7-maple-tree-entry-state`. It
directly defines fourteen advanced Maple Tree traversal, preallocation, store,
erase, and cleanup entries in Rust, keeps ten narrow C helpers, removes the
same-named direct adapters from Native and Production objects, and keeps
complete fallback and C-only paths.

Package B3 is recorded in :doc:`native-wave7-xarray-entry-state`. It directly
defines twenty-four XArray load, allocation, creation, store, mark, split,
iteration, search, range-store, order, and teardown entries in Rust. It keeps
two narrow C lock helpers, removes the same-named direct adapters from Native
and Production objects, and keeps complete fallback and C-only paths.

Package B4 is recorded in :doc:`native-wave7-page-table-walk-state`. It
directly defines nine page-table range-walk entries in Rust, keeps 54 narrow C
helpers, removes the same-named direct definitions from Native and Production
objects, keeps all nine entries unexported, and retains complete fallback and
C-only paths. Its commit remains pending stage integration.

Package B5 is recorded in :doc:`native-wave7-page-table-map-state`. It
directly defines fourteen page-table mapping entries in Rust, keeps 94 narrow
C helpers, preserves the original eleven exported and three unexported symbol
classes, removes the same-named direct definitions from Native and Production
objects, and retains complete fallback and C-only paths. Its commit remains
pending stage integration.

Package B6 is recorded in :doc:`native-wave7-gup-pin-state`. It directly
defines fourteen GUP acquisition and pin-release entries in Rust, keeps 52
narrow C helpers, preserves eleven normal and three GPL-only exports, removes
the same-named direct definitions from Native and Production objects, and
retains complete fallback and C-only paths. Its commit remains pending stage
integration.

Stage B cannot pass until the integrated gate runs.
