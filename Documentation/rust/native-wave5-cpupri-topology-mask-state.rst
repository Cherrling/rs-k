.. SPDX-License-Identifier: GPL-2.0

Wave 5 CPU-priority topology and mask state ownership
=====================================================

Scope
-----

This package moves CPU-priority vector construction and teardown into the
native Rust scheduler state machine.

The package adds ``CONFIG_RUST_CPUPRI_TOPOLOGY_MASK_STATE`` as a Rust
suboption. The suboption depends on ``CONFIG_RUST`` and ``CONFIG_SMP``, and
defaults to enabled. The original C lifecycle definitions remain complete
when the suboption is disabled.

Direct entries
--------------

The package moves these production entries:

* ``cpupri_init()``.
* ``cpupri_cleanup()``.

C topology callers enter the Rust bodies directly when the suboption is
enabled. Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Construction order for all ``CPUPRI_NR_PRIORITIES`` vectors.
* Atomic count reset for each priority vector.
* Cpumask allocation admission for each priority vector.
* Possible-CPU map allocation and population.
* The negative CPU-to-priority sentinel for every possible CPU.
* Partial-allocation rollback after a mask or CPU-map failure.
* Release order for the CPU map and all priority-vector masks.
* Publication of a complete CPU map only after every vector is ready.

The CPU-to-priority map is a zeroed Rust ``KVec<c_int>``. Rust sets each
possible-CPU entry to ``CPUPRI_INVALID`` and transfers the vector storage to
the C-visible ``cpupri`` layout. Cleanup reconstructs the exact vector and
returns its allocation to the kernel allocator.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``struct cpupri`` and ``struct cpupri_vec`` layout.
* Dynamic cpumask allocation, release, and representation.
* Atomic count reset.
* Possible-CPU mask access.
* Scheduler topology and lock ownership.
* The complete C fallback.

The C helpers allocate or release one cpumask, or reset one vector count.
They do not run the construction loop, decide rollback order, initialize the
CPU map, or publish the completed state.

Failure behavior
----------------

``cpupri_init()`` returns ``-ENOMEM`` if a priority-vector mask allocation
or the CPU-to-priority map allocation fails. Rust releases every mask
allocated before the failure and does not publish a CPU map. A failed
initialization can be retried on the same storage.

``cpupri_cleanup()`` has no recoverable error return. It releases a non-null
CPU map first, then releases all priority-vector masks. This preserves the C
teardown order and leaves the CPU map pointer null.

Focused KUnit
-------------

The existing ``CPUPRI_KUNIT_TEST`` suite now includes native lifecycle cases
when the Rust topology option is enabled. The common cases continue to cover
priority conversion, vector search, affinity filtering, fitness fallback,
and concurrent transitions.

The native cases add:

* Possible-CPU sentinel and empty-mask checks after initialization.
* Exact stage counts for all ten lifecycle decisions.
* A failure before the first mask allocation.
* A CPU-map failure after all masks are allocated.
* Rollback of all allocated masks and successful reinitialization.

One-shot atomic failure injection is available only in KUnit builds. Test
controls remain unexported.

ABI behavior
------------

Native builds define ``cpupri_init()`` and ``cpupri_cleanup()`` in Rust and
emit one ordinary ``EXPORT_SYMBOL`` record for each entry. C emits the export
records. The automatic Rust GPL exporter skips both entries.

Fallback and C-only configurations define the lifecycle in C and add no new
export record. GPL and proprietary external modules resolve both entries from
Native, KASAN, and lockdep builds.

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
     - 5 pass, 3 skip
     - 8 pass
   * - Fallback
     - 3 pass, 3 skip
     - 6 pass
   * - C-only
     - 3 pass, 3 skip
     - 6 pass
   * - KASAN
     - 5 pass, 3 skip
     - 8 pass
   * - Lockdep
     - 5 pass, 3 skip
     - 8 pass

The ten boots complete 57 passing cases and 15 skips. Every executable
case passes. The SMP1 skips are tests that require two active CPUs. SMP4
runs every case. The KASAN logs contain no KASAN report. The lockdep logs
contain no lock dependency complaint. No boot contains a ``BUG``, Oops, RCU
stall, or unexpected panic.

The KASAN build may retain the existing
``rust_maple_tree_store_complex()`` objtool warning outside this package.

Targeted ``W=1`` builds pass in all five configurations. Modules, forced
Clippy, Rustdoc, rustfmt, changed-line clang-format, focused Sphinx, strict
checkpatch, and ``git diff --check`` pass. Focused Sphinx may retain existing
cross-document warnings outside this package.

Disassembly shows direct Rust bodies for both entries. The native scheduler
object contains undefined references to both entries and defines neither.
Native, KASAN, and lockdep emit two ordinary exports. Fallback and C-only add
no new export record. Test controls remain unexported. GPL and proprietary
external modules resolve both exported entries.
