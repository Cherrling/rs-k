.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage C gate
===================

Status
------

Stage C is pending. Packages C1, ``direct-reclaim-state``, C2,
``kswapd-state``, and C3, ``compaction-state``, are complete. Packages C4
through C6 and the Stage C gate remain pending.

Scope
-----

Stage C closes direct reclaim, background reclaim, compaction, huge-page
split, NUMA memory-policy, and out-of-memory victim state.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains a complete C
fallback and C-only implementation.

Package status
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - C1
     - ``direct-reclaim-state``
     - ``efcd1af3c35b``
   * - C2
     - ``kswapd-state``
     - ``b7c62525cfa0``
   * - C3
     - ``compaction-state``
     - Pending stage integration
   * - C4
     - ``hugepage-split-state``
     - Pending
   * - C5
     - ``numa-mempolicy-state``
     - Pending
   * - C6
     - ``oom-kill-state``
     - Pending

Gate conditions
---------------

The Stage C gate opens after all six packages commit on independent branches
and pass their package gates. The gate must rerun all six focused KUnit
suites in an integrated Native image at SMP1 and SMP4, with
``CONFIG_KUNIT_ALL_TESTS`` disabled.

The gate must record the eight package build classes, integrated diagnostics,
adjacent tests, direct symbol ownership, helper boundaries, fallback
ownership, export classes, external-module ABI, disassembly, and Production
SMP1 and SMP4 startup.

Current evidence
----------------

Package C1 is recorded in :doc:`native-wave7-direct-reclaim-state`. It
directly defines the six production direct-reclaim entries and both shared
internal entries in Rust. It retains 105 narrow C helpers and complete C
fallback and C-only implementations.

Package C2 is recorded in :doc:`native-wave7-kswapd-state`. It directly
defines the six production background-reclaim entries in Rust and owns the
background worker and balance implementation. It retains 79 narrow C helpers
and complete C fallback and C-only implementations.

Package C3 is recorded in :doc:`native-wave7-compaction-state`. It directly
defines the eight production compaction entries in Rust and owns suitability,
scan and rollback, deferral, proactive policy, and kcompactd state. It retains
139 narrow C helpers and complete C fallback and C-only implementations.

Stage C cannot pass until C4 through C6 complete and the integrated gate runs.
