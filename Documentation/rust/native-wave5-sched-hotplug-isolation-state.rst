.. SPDX-License-Identifier: GPL-2.0

Wave 5 scheduler NUMA hotplug and isolation state ownership
===========================================================

Scope
-----

This package moves scheduler NUMA hotplug visibility, closest-CPU search,
nth-CPU ordering, and LLC identifier release into native Rust. It completes
the final production package in Stage D of Wave 5.

The package adds ``CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST`` and ``CONFIG_NUMA``, and
defaults to enabled. The original C definitions remain complete when the
option is disabled.

Direct entries
--------------

The package moves these production entries:

* ``sched_update_numa()``.
* ``sched_domains_numa_masks_set()``.
* ``sched_domains_numa_masks_clear()``.
* ``sched_numa_find_closest()``.
* ``sched_numa_find_nth_cpu()``.
* ``sched_domains_free_llc_id()``.

C scheduler callers enter the Rust bodies directly when the option is
enabled. Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* First- and last-CPU admission for a node topology refresh.
* Online and offline offline-node selection around topology rebuild.
* NUMA hop-mask visibility for every level and CPU node.
* Closest-hop search order and the final distributed CPU selection.
* Nth-CPU binary-search ordering, previous-hop subtraction, and selection.
* The online-CPU path for an unspecified NUMA node.
* LLC identifier validity, sibling ownership, release admission, and the
  allocation high-water update.

The six entries use the same Rust plan helpers for production and focused
KUnit decisions. Tests therefore exercise ownership code rather than a
separate model.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* NUMA topology construction and reset.
* NUMA levels, distance arrays, and hop-mask arrays.
* Cpumask storage, intersection, nth-bit search, iteration, and writes.
* Scheduler-domain mutex and RCU protection.
* CPU and node identifiers, node CPU state, and architecture distance.
* Per-CPU LLC identifiers, LLC masks, and the LLC allocation bitmap.
* The complete C fallback.

The 25 collected C helpers expose one topology rebuild, one stored field,
or one cpumask or architecture primitive. They do not select a hotplug
transition, iterate a NUMA search, order hops, decide LLC ownership, or
choose the released CPU.

State transitions
-----------------

``sched_update_numa()`` reads the CPU node and CPU-node weight. A weight
other than one leaves topology unchanged. A first or last CPU enters the
reset primitive and Rust selects ``NUMA_NO_NODE`` for online or the changed
node for offline.

``sched_domains_numa_masks_set()`` visits each published topology level and
each CPU node. Rust publishes the CPU only when the architecture scheduler
distance fits the level limit. ``sched_domains_numa_masks_clear()`` removes
the CPU from every initialized hop mask.

``sched_numa_find_closest()`` holds an RCU read-side section, visits masks
from the local hop outward, and returns the first distributed intersection.
``sched_numa_find_nth_cpu()`` preserves the original binary-search direction,
records the previous mask weight, and subtracts that weight from the local
hop position.

``sched_domains_free_llc_id()`` takes the scheduler-domain mutex, scans
LLC siblings, clears the current CPU identifier, and decides whether to keep
or release the LLC slot. Rust updates the allocation high-water value only
after a successful release.

Failure behavior
----------------

The hotplug, mask, search, and release entries allocate no memory and have
no recoverable error return. A rejected topology weight leaves state
unchanged. A missing RCU mask or failed hop search leaves the CPU search
unchanged. An invalid LLC identifier leaves the identifier and allocation
bitmap unchanged.

Focused tests use one-shot stage failure injection only when
``CONFIG_SCHED_NUMA_HOTPLUG_KUNIT_TEST`` is enabled. Test controls are not
exported.

Focused KUnit
-------------

``CONFIG_SCHED_NUMA_HOTPLUG_KUNIT_TEST`` adds the
``sched_numa_hotplug`` suite. Common cases cover topology queries, direct
mask removal and restoration, shared LLC release, four concurrent
hotplug-like workers with other workers querying the topology, and repeated
worker lifecycles. Native cases add first-and-last decisions, multi-hop
search plans, LLC decisions, exact counters for all 42 Rust stages, and
one-shot failure injection.

ABI behavior
------------

Native builds define all six entries in Rust. ``sched_numa_find_nth_cpu()``
retains its historical GPL export. C emits that export record in all
configurations. The other five entries remain unexported.

GPL modules resolve ``sched_numa_find_nth_cpu()``. Proprietary modules are
rejected because it is GPL-only. Both license classes are rejected for the
five unexported entries. Test controls and retained helpers are unexported.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 GCC and ``LLVM=1``
builds, Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused
results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 6 pass, 3 skip
     - 9 pass
   * - Fallback
     - 3 pass, 3 skip
     - 6 pass
   * - C-only
     - 3 pass, 3 skip
     - 6 pass
   * - KASAN
     - 6 pass, 3 skip
     - 9 pass
   * - Lockdep
     - 6 pass, 3 skip
     - 9 pass

The ten focused boots complete 63 passing cases and 15 expected SMP1
skips. No case fails. The KASAN logs contain no KASAN report. The
PREEMPT_RT lockdep logs contain no lock dependency complaint or suspicious
RCU use. No boot contains a ``BUG``, Oops, RCU stall, or unexpected panic.

The KASAN build may retain the existing
``rust_maple_tree_store_complex()`` objtool warning outside this package.
