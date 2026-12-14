.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage P checkpoint
=========================

Scope
-----

Stage P moves shared driver-core, runtime-PM, sysfs, DMA mapping, and
deferred-probe state to native Rust.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust.
Each package retains a complete C fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - P1
     - ``driver-probe-state``
     - ``66e5b26bcdd7``
   * - P2
     - ``device-link-state``
     - ``a7f23d17f867``
   * - P3
     - ``pm-runtime-state``
     - ``9d5090ee98c2``
   * - P4
     - ``sysfs-attribute-state``
     - ``4ab622ffba31``
   * - P5
     - ``dma-mapping-sync-state``
     - ``30da4581716e``
   * - P6
     - ``deferred-probe-state``
     - ``913a078ec41f``

Rust ownership
--------------

Rust owns these production decision groups:

* Driver probe admission, forced and dependency deferral, resource checks,
  driver assignment, activation, callback dispatch, error normalization,
  rollback, test-remove rebinding, and bind publication.
* Device-link admission, deletion, promotion, initial state, reference
  acquisition, supplier checks, bind transitions, synchronized-state
  deferral, consumer unbinding, and purge order.
* Runtime-PM references, idle, suspend, resume, barriers, enable nesting,
  status, parent and supplier propagation, autosuspend, callback publication,
  and failure recovery.
* Sysfs regular and binary attribute creation, callback selection, mode
  changes, batch rollback, active protection, group lookup, and removal.
* DMA route selection, mapping ownership and count publication, error
  normalization, synchronization admission, skip-synchronization policy, and
  coherent mmap queries.
* Deferred-probe queue admission, duplicate suppression, pending-to-active
  promotion, trigger and racing retrigger decisions, retry progress, blocking,
  dependency results, timeout extension and expiry, reason publication, and
  late-initcall ordering.

C retains device, driver, bus, device-link, runtime-PM, sysfs, DMA, and
deferred-probe layouts.
C also retains locks, RCU and SRCU, krefs and refcounts, lists, workqueues,
timers, callbacks, PM movement, bus probing, firmware-device-link transitions,
architecture and IOMMU mapping primitives, cache synchronization,
diagnostics, debugfs output, command-line parsing, and every fallback body.

Each package uses narrow helpers for layout access, state reads and writes,
lock operations, callbacks, hardware boundaries, diagnostics, and publication
primitives.
A helper does not select production policy, transition order, rollback order,
or the final result.

Integrated runtime gate
-----------------------

The integrated Native image enabled only the six Stage P suites.
It used ``CONFIG_KUNIT=y`` and ``kunit.filter_glob=*``.
The built-in Rust framework suites also ran and passed.

.. list-table::
   :header-rows: 1

   * - Package
     - SMP1
     - SMP4
   * - ``driver-probe-state``
     - 8 pass
     - 8 pass
   * - ``device-link-state``
     - 12 pass
     - 12 pass
   * - ``pm-runtime-state``
     - 16 pass
     - 16 pass
   * - ``sysfs-attribute-state``
     - 16 pass
     - 16 pass
   * - ``dma-mapping-sync-state``
     - 14 pass
     - 14 pass
   * - ``deferred-probe-state``
     - 13 pass
     - 13 pass
   * - Total
     - 79 pass
     - 79 pass

The integrated image passed ``LLVM=1 W=1`` without a package warning or
section mismatch.
The two CPU cells selected 158 Stage P cases and passed all 158 with no skips.

Stage P also retained the package matrices recorded by each package document.
Those matrices cover Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT with
lockdep, and Production configurations.
They include focused failure recovery, four-worker concurrency, adjacent
device-model state, and production startup.

The integrated runs reported no failure, KASAN report, KCSAN report, lock
diagnostic, RCU stall, invalid-context report, Oops, or unexpected panic.

Production and ABI gate
-----------------------

The eight Stage P package configurations passed ``LLVM=1 W=1`` builds.
The integrated Native image also passed ``LLVM=1 W=1``.

Native Rust objects define every selected Stage P production entry.
The corresponding native C file objects do not define those entries.
Fallback and C-only objects retain the C implementations.

Each package retained its recorded export class.
The package ABI probes built a public module where an export exists.
Modpost rejected imports of every selected internal entry.
The deferred-probe dependency check retained its GPL-only export, and modpost
rejected a proprietary import of that entry.

The Production image keeps ``CONFIG_KUNIT=n``.
It contains no Stage P KUnit option, suite registration, or test selector.
Production started at SMP1 and SMP4 and reached the expected
missing-root-filesystem panic.

Disassembly shows C driver-attach paths calling the native Rust retrigger
entry.
The Rust retrigger entry reads the retained trigger counter and defer-all
policy, selects the retry result, and invokes the Rust trigger path.

Quality gate
------------

The changed Rust sources pass Rustfmt.
Native and Production pass Clippy.
The modified Rust documentation passes Rustdoc and the Rust Sphinx target with
unrelated cross-tree reference warnings suppressed.
The tree passes changed-line clang-format, strict checkpatch, and
``git diff --check``.

Gate decision
-------------

Stage P passes.
All six packages are complete.

Wave 6 now has 60 completed mandatory packages and 10 completed stage gates.
The mandatory native Rust migration objective is complete.
The optional package sequence may start with ``memblock-reservation-state``.
