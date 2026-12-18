.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage D gate
===================

Status
------

Stage D is pending. Packages D1, ``rcu-gp-state``, D2,
``srcu-gp-state``, D3, ``rcu-tasks-state``, D4,
``percpu-rwsem-state``, D5, ``stop-machine-state``, and D6,
``workqueue-rescuer-state``, are recorded. The Stage D gate remains pending.

Scope
-----

Stage D moves Tree RCU and SRCU grace-period state, RCU tasks progression,
per-CPU reader-writer semaphore admission, CPU stop sequencing, and rescuer
lifecycle decisions.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains complete C
fallback and C-only implementations.

Package status
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - D1
     - ``rcu-gp-state``
     - Recorded; pending stage integration
   * - D2
     - ``srcu-gp-state``
     - Recorded; pending stage integration
   * - D3
     - ``rcu-tasks-state``
     - Recorded; pending stage integration
   * - D4
     - ``percpu-rwsem-state``
     - Recorded; pending stage integration
   * - D5
     - ``stop-machine-state``
     - Recorded; pending stage integration
   * - D6
     - ``workqueue-rescuer-state``
     - Recorded; pending stage integration

Gate conditions
---------------

The Stage D gate opens after all six packages commit on independent branches
and pass their package gates. The gate must rerun all six focused KUnit
suites in an integrated Native image at SMP1 and SMP4, with
``CONFIG_KUNIT_ALL_TESTS`` disabled.

The gate must record all eight package build classes, focused and adjacent
tests, diagnostic configurations, direct symbol ownership, helper
boundaries, fallback ownership, export classes, external-module ABI,
disassembly, and Production SMP1 and SMP4 startup.

Current evidence
----------------

Package D1 is recorded in :doc:`native-wave7-rcu-gp-state`. It directly
defines the fifteen ordinary and expedited Tree RCU grace-period entries in
Rust, retains 37 narrow helpers and two KUnit controls, and preserves all
fifteen GPL entry exports.

Package D2 is recorded in :doc:`native-wave7-srcu-gp-state`. It directly
defines seven Tree SRCU grace-period entries in Rust, retains 32 narrow
helpers and two KUnit controls, and preserves all seven GPL entry exports.

Package D3 is recorded in :doc:`native-wave7-rcu-tasks-state`. It directly
defines nine classic Tasks RCU entries in Rust, retains 147 narrow helpers and
two KUnit controls, preserves seven GPL exports and two internal entries, and
keeps Trace Tasks RCU and Rude Tasks RCU on their existing C paths.

Package D4 is recorded in :doc:`native-wave7-percpu-rwsem-state`. It directly
defines seven per-CPU reader-writer semaphore entries in Rust, retains 48
narrow helpers, one waitqueue callback entry, and two KUnit controls, and
preserves all seven GPL exports.

Package D5 is recorded in :doc:`native-wave7-stop-machine-state`. It directly
defines four stop-machine entries in Rust, retains 40 narrow helpers, five
KUnit controls, and a separate callback ABI, preserves two GPL exports and
two internal entries, and keeps complete C fallback and C-only paths.

Package D6 is recorded in :doc:`native-wave7-workqueue-rescuer-state`. It
directly defines seven internal production entries in Rust, retains 62 narrow
helpers and eight C KUnit controls, preserves all seven unexported entry
classes, and keeps complete C fallback and C-only paths.

Stage D cannot pass until the integrated gate completes.
