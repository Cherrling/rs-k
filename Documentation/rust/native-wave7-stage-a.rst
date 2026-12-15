.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage A gate
===================

Scope
-----

Stage A closes the remaining public and internal C adapters around user memory
mapping, heap growth, VMA region creation, VMA modification, remapping, and
protection changes.

The stage contains six mandatory production packages. Each package must
directly define its selected production entries in Rust and retain a complete
C fallback and C-only implementation.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - A1
     - ``mmap-entry-state``
     - Pending stage integration
   * - A2
     - ``brk-entry-state``
     - Pending stage integration
   * - A3
     - ``vma-region-state``
     - Pending stage integration
   * - A4
     - ``vma-modify-state``
     - Pending stage integration
   * - A5
     - ``mremap-entry-state``
     - Pending stage integration
   * - A6
     - ``mprotect-entry-state``
     - Pending

Package integration
-------------------

``mmap-entry-state``, ``brk-entry-state``, ``vma-region-state``,
``vma-modify-state``, and ``mremap-entry-state`` are complete as independent
packages. ``mprotect-entry-state`` is pending. The stage gate remains pending
until all six packages have commits, focused suites, symbol evidence, and
integrated identity.

Gate decision
-------------

Stage A is pending. No Stage A gate pass is recorded.
