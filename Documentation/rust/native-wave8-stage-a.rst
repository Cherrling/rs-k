.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage A gate
===================

Scope
-----

Stage A closes direct native Rust state in common driver resource
frameworks: DMA-buf buffer ownership, clock providers, reset controls, GPIO
descriptors, regulators, and generic PHY providers.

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
     - ``dmabuf-buffer-lifecycle-state``
     - Pending stage integration
   * - A2
     - ``clock-notifier-state``
     - Pending stage integration
   * - A3
     - ``reset-control-state``
     - Pending stage integration
   * - A4
     - ``gpio-descriptor-state``
     - Pending stage integration
   * - A5
     - ``regulator-handle-state``
     - Pending stage integration
   * - A6
     - ``phy-provider-registry-state``
     - Pending stage integration

Package integration
-------------------

``dmabuf-buffer-lifecycle-state`` has completed its direct-entry audit and
package implementation. Its final commit, integrated stage evidence, and
stage membership remain pending. The A2 audit rejected the composite
``clock-provider-state`` candidate and accepted
``clock-notifier-state`` as a closed notifier-lifecycle boundary.
``reset-control-state`` has completed its direct-entry audit and package
implementation; its final commit, integrated stage evidence, and stage
membership remain pending. ``gpio-descriptor-state`` has completed its
direct-entry audit and package implementation; its final commit, integrated
stage evidence, and stage membership remain pending. The A5 audit rejected
the composite ``regulator-lifecycle-state`` candidate and accepted
``regulator-handle-state`` as the closed consumer-handle ownership domain.
That package has completed its direct-entry audit and package implementation;
its integrated stage evidence and stage membership remain pending.
The A6 audit rejected the composite ``phy-provider-state`` candidate and
accepted ``phy-provider-registry-state`` as the closed provider object and
global-registry ownership domain. That package has completed its direct-entry
audit and package implementation; its integrated stage evidence and stage
membership remain pending.

Gate decision
-------------

Stage A is pending. No Stage A gate pass is recorded.
