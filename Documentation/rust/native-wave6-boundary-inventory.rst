.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 6 retained-boundary inventory
==============================================

Purpose
-------

This page records every C or assembly boundary retained by a Wave 6 native
Rust package. Each boundary has an owner, a reason, a test, a risk, and an
exit condition.

A boundary is valid only when it is a layout, ABI contract, architecture
primitive, lock or RCU primitive, allocator or page-table primitive,
user-copy operation, callback ABI, hardware operation, or complete fallback.
A helper that selects production policy or forwards a production entry to C
is not a valid boundary.

Zone watermark state
--------------------

The package document is :doc:`native-wave6-zone-watermark-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zone and free-area layouts
     - MM
     - Shared allocator data
     - Focused suite and adjacent allocator suites
   * - Zone statistics and high-atomic counter
     - MM
     - Existing accounting primitives
     - Reservoir and fast-path cases
   * - Free-list membership and query
     - MM
     - Buddy allocator storage
     - Suitable-order and reservoir cases
   * - ``ALLOC_*`` ABI values
     - MM
     - C caller encoding
     - File-scope ``static_assert()`` checks
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only fast-path wrapper
     - MM
     - Reach the static fallback in C-only builds
     - KUnit matrix

The zone-layout risk is an offset or field change that makes Rust read the
wrong state. The statistic risk is a stat index or atomic-width mismatch. The
free-list risk is a membership or migration-type mismatch. The ABI risk is a
value drift between Rust and the C caller. The fallback risk is a missing or
partial C implementation.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. A new helper must replace
the boundary only when it moves the complete primitive, not an admission
decision.

The production entries and helpers remain unexported. The complete C fallback
is selected by ``CONFIG_RUST_ZONE_WATERMARK_STATE=n``.

Pending boundaries
------------------

The remaining Stage G and later packages add their retained boundaries as
each package passes its audit and focused matrix:

* ``buddy-block-selection-state``.
* ``pageblock-migratetype-state``.
* ``percpu-allocator-state``.
* ``vmalloc-space-state``.
* ``memory-hotplug-section-state``.

Stages H through P follow the package order in
:doc:`native-wave6-roadmap`. A pending package has no ownership claim in this
inventory.

Review rules
------------

Review the inventory before a package changes a shared layout, lock order,
callback ABI, statistic index, or export class. Review it again at each stage
gate.

An inventory row must not be deleted to make a package pass. Replace the
boundary with a complete native primitive or record why the boundary remains.
