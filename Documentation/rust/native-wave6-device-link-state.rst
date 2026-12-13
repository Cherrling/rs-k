.. SPDX-License-Identifier: GPL-2.0

Wave 6 device-link state
========================

Scope
-----

This package moves device-link admission, deletion, and driver-presence
transitions to Rust.

Rust directly defines these production entries:

* ``device_link_add()``.
* ``device_link_del()``.
* ``device_link_remove()``.
* ``device_link_flag_is_sync_state_only()``.
* ``device_links_check_suppliers()``.
* ``device_links_supplier_sync_state_pause()``.
* ``device_links_supplier_sync_state_resume()``.
* ``device_links_force_bind()``.
* ``device_links_driver_bound()``.
* ``device_links_no_driver()``.
* ``device_links_driver_cleanup()``.
* ``device_links_busy()``.
* ``device_links_unbind_consumers()``.
* ``device_links_purge()``.

The native Rust object also defines the internal
``rust_device_link_sync_state_deferred()`` accessor.
The complete C implementation remains available when
``CONFIG_RUST_DEVICE_LINK_STATE`` is disabled.

Ownership
---------

Rust owns flag validation, link creation, duplicate-link promotion, reference
acquisition, initial-state selection, supplier admission, probe and bind
transitions, synchronized-state deferral, consumer unbind ordering, and final
purge ordering.

Rust also owns runtime-PM reference rollback for an admitted link. A failed
runtime-PM acquisition releases the no-idle reference. A rejected link
releases an active runtime-PM reference taken by that call.
The rejected-link rollback runs after both the device-link and PM locks are
released, matching the C lock order.

C retains device, link, class, list, and synchronized-state layouts.
It also retains mutex, SRCU, kref, refcount, runtime-PM, device registration,
firmware-link traversal, sysfs, logging, and callback primitives.

State path
----------

A new managed link selects one initial state from the consumer and supplier
presence states:

1. Supplier probing and consumer probing selects consumer-probe.
2. Supplier probing and a different consumer state selects dormant.
3. Bound supplier with a probing consumer selects consumer-probe.
4. Bound supplier and bound consumer selects active.
5. Bound supplier and another consumer state selects available.
6. Unbinding supplier selects supplier-unbind.
7. Another supplier state selects dormant.

A stateless link starts with no state.
A duplicate stateless request acquires another kref.
A duplicate managed request promotes an existing unmanaged link and selects
the initial state.
An existing synchronized-state-only link is promoted and reordered when a
normal managed link is requested.

The successful bind path moves available supplier links to active.
The failed-probe path moves active and probing links to dormant.
The driver-cleanup path moves supplier-unbind links to dormant and drops links
with supplier automatic removal.
The removal path marks consumers busy, releases active consumers in order, and
purging removes both link directions in reverse list order.

Synchronized state
------------------

Rust keeps the synchronized-state pause count in an atomic counter.
The device-link write lock protects every transition of the count and the
deferred queue.

The final resume drains the deferred list under the write lock.
Rust queues eligible devices for callback after it releases the lock.
A device receives a callback only after every managed consumer link is active.
An already synchronized device or a device without a callback is ignored.

Retained helpers
----------------

The package adds 61 C helpers.
Each helper performs one layout access, list or kref operation, lock operation,
runtime-PM call, device registration operation, firmware check, callback,
logging operation, or publication operation.

A helper does not choose an admission result, initial state, promotion,
unbind order, purge order, or synchronized-state decision.
``device_link_add()``, ``device_link_del()``, and ``device_link_remove()``
retain their existing ``EXPORT_SYMBOL_GPL`` declarations. The other 11
production entries, internal accessor, helpers, test controls, and KUnit suite
remain unexported through ``rust_unexported_symbols`` in ``rust/Makefile``.

Focused KUnit
-------------

``CONFIG_DEVICE_LINK_STATE_KUNIT_TEST`` registers the
``device_link_state`` suite.

The suite has 12 cases:

1. Flag validation and synchronized-state classification.
2. Every initial-state pair.
3. Null, self, invalid-flag, and unregistered-supplier admission.
4. Stateless lifetime and duplicate krefs.
5. Managed supplier deferral.
6. Stateless-to-managed duplicate promotion.
7. Reverse dependency rejection.
8. Runtime-PM rollback after a rejected reverse link.
9. Force-bind, bind, busy, unbind, and cleanup transitions.
10. Nested synchronized-state pause and resume.
11. Stage counter reset and bounds.
12. Four workers that create, observe, and delete real links.

Each worker completes 64 create-and-delete cycles.
The case checks the add count, concurrent observation count, worker count, and
failure count.

Validation
----------

The final matrix used eight W=1 configurations: Native, Fallback, C-only,
KASAN fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.
The KASAN fallback used ``CONFIG_RUST=n``.
The KASAN native configuration enabled ``CONFIG_RUST_DEVICE_LINK_STATE`` and
the focused suite.

Native, KASAN native, KCSAN, and PREEMPT_RT ran all 12 focused cases on SMP1
and SMP4.
These eight runs passed 96 cases.

The package uses the existing adjacent suites:

* ``driver-lifecycle``.
* ``device-lifecycle``.
* ``bus-lifecycle``.
* ``platform-device-match``.

Every configuration ran these suites on SMP1 and SMP4.
The 14 configuration and CPU cells passed all 224 cases.
The focused and adjacent matrix selected 320 cases and passed all 320.

The KASAN builds used generic, inline, and stack instrumentation with ``W=1``.
``CONFIG_WERROR`` was disabled because the baseline emits unrelated frame-size
warnings in existing files.
No package-related warning appeared.
The KASAN, KCSAN, and PREEMPT_RT boots reported no package-related memory,
data-race, lock-order, RCU, or scheduling diagnostic.
KCSAN reported only its non-strict-mode notice.
PREEMPT_RT reported only its RCU lockdep notice.

Native ``rust/kernel.o`` defines all 14 production entries and the internal
accessor. Native ``drivers/base/core.o`` defines none of them.
Fallback and C-only retain the local C definitions.
Native, KASAN, KCSAN, PREEMPT_RT, and Production contain one strong definition
of each selected entry.
``Module.symvers`` contains only the three existing GPL exports.

A public GPL module built against the native ABI.
Modpost rejected external imports of ``rust_device_link_test_reset()`` and
``device_links_purge()``.
The Production image started at SMP1 and SMP4 and reached the expected missing
root-filesystem panic.

Clippy, Rustdoc, targeted Sphinx, Rustfmt, clang-format, strict checkpatch, and
``git diff --check`` passed.

Risks
-----

The admission risk is a link that enters before the supplier is initialized or
a reverse dependency that is not rejected.
The reference risk is an extra runtime-PM or kref reference after a failed
creation.

The transition risk is a supplier that unbinds while a consumer is probing or
active.
The publication risk is a synchronized-state callback that runs before its
last consumer link becomes active.

The fallback risk is a C implementation excluded from the wrong configuration.
The export risk is an automatic export of a helper, test control, or internal
entry, or a lost GPL export for a public link API.

The exit condition is one native definition for every selected production
entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and production boot matrix.
