.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage C gate
===================

Status
------

Stage C packages are complete. Packages C1, ``direct-reclaim-state``, C2,
``kswapd-state``, C3, ``compaction-state``, C4, ``mlock-state``, C5,
``numa-mempolicy-state``, and C6, ``oom-kill-state``, are recorded. The
integrated Stage C gate remains pending.

Scope
-----

Stage C closes direct reclaim, background reclaim, compaction, memory-locking,
NUMA memory-policy, and out-of-memory victim state.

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
     - ``mlock-state``
     - Pending stage integration
   * - C5
     - ``numa-mempolicy-state``
     - Pending stage integration
   * - C6
     - ``oom-kill-state``
     - Pending stage integration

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

Package C4 replaces the planned huge-page-split package because transparent
huge-page support depends on ``!PREEMPT_RT``, which removes
``mm/huge_memory.o`` from the required PREEMPT_RT build class. The replacement
is recorded in :doc:`native-wave7-mlock-state`. It directly defines nine
memory-locking entries in Rust, retains 51 narrow C helpers, and preserves one
ordinary and eight unexported entry classes.

Package C5 is recorded in :doc:`native-wave7-numa-mempolicy-state`. It
directly defines eight NUMA memory-policy lookup, rebind, zone, OOM-domain,
and nodemask entries in Rust, retains 37 narrow C helpers, and preserves one
module-restricted GPL export and seven unexported entry classes.

Package C6 is recorded in :doc:`native-wave7-oom-kill-state`. It directly
defines eleven OOM victim selection, exclusion, lifecycle, notification,
page-fault, reaping, and process-mrelease entries in Rust, retains 129 narrow
C helpers, and preserves two GPL exports and nine unexported entry classes.

Stage C cannot pass until the integrated gate completes.
