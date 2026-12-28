.. SPDX-License-Identifier: GPL-2.0

Wave 8 native PHY provider registry state
=========================================

Scope
-----

This Stage A package moves generic PHY provider registration objects, global
provider-list publication, OF-node lookup, device-managed lifetime, rollback,
and final provider release from C into native Rust. Rust owns the complete
``struct phy_provider`` registry state machine.

The fixed ``phy-provider-state`` candidate combined provider registration,
provider lookup policy, PHY device allocation and class teardown, regulator
and runtime-PM ownership, hardware operation callbacks, consumer module and
device references, legacy software lookup associations, and OF helper-callback
dispatch. Those states have different object lifetimes and final-release paths
and do not form one closed ownership domain. The package therefore accepts
only the provider-registry domain. Its name is
``phy-provider-registry-state``; the fixed branch remains
``rs-core/wave8-phy-provider-state`` to preserve the Stage A6 assignment.

``CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE`` depends on ``RUST`` and
``GENERIC_PHY`` and defaults to enabled. Disabling it restores the complete C
implementations of all five selected entries. A C-only build disables Rust and
retains the same complete C bodies with no Rust migration object.

Production entries
------------------

Rust directly defines these five production entries:

* ``__of_phy_provider_register()`` validates optional child-node ancestry,
  rejects a missing provider device, allocates one provider object, initializes
  its device, child-node, owner, and translation-callback fields, and publishes
  it on the global provider list under the retained mutex.
* ``__devm_of_phy_provider_register()`` allocates one retained device-resource
  record, registers and publishes a complete provider, publishes the record
  only after success, and rolls back both registrations on allocation or
  publication failure.
* ``of_phy_provider_unregister()`` accepts error pointers without action,
  removes one live provider from the global list under the retained mutex,
  drops its OF child-node reference, and frees the object exactly once.
* ``devm_of_phy_provider_unregister()`` locates and releases exactly the
  retained provider record, preserves the missing-record warning, and reaches
  the direct unregistration entry through the retained device-resource
  callback.
* ``of_phy_provider_lookup()`` traverses the published list under the retained
  mutex, matches either the provider's OF node or one direct child, returns the
  borrowed provider without transferring ownership, and returns
  ``ERR_PTR(-EPROBE_DEFER)`` when no provider owns the requested node.

The first four entries retain their existing GPL-only exports and empty symbol
namespaces. The final entry is unexported and called directly by retained C
lookup policy. C contains no public tail-call adapter and no second Native
definition for any selected entry.

In Fallback, non-direct KASAN, and C-only builds, the internal lookup function
remains ``noinline`` so all five complete C bodies keep independent object
symbols for isolation and negative-gate evidence.

Ownership and ordering
----------------------

The provider mutex serializes list traversal, publication, removal, and final
free. A retained lookup caller holds that mutex before borrowing the provider,
pinning its module owner, and invoking its translation callback. A provider
therefore cannot disappear while retained policy uses it. Rust owns the
lookup traversal and child-node match decision but returns only a borrowed
pointer under that same lock.

Registration validates a non-NULL ``children`` node by walking its parent
chain to the provider device's authoritative OF node. Rust acquires and
releases every temporary node reference on each failed step. If ``children``
is NULL, Rust selects the provider's OF node. After validation, Rust allocates
one zeroed provider, fills every public field before publication, takes a node
reference for the selected children node, and commits the complete object to
the list while holding the mutex. No observer can see a partially initialized
provider.

Managed registration allocates its record before provider registration. A
failed provider registration frees an unpublished record without running its
release callback. A successful provider registration is visible only after its
complete initialization. A failed retained-publication step removes and frees
the just-published provider, frees the unpublished device-resource record, and
returns ``-ENOMEM``. Recovery leaves zero providers from the failed operation.

Final unregistration removes the list entry first, drops the retained child
node reference, frees the provider, and releases the mutex. Automatic device
teardown invokes the retained C release callback, which calls the direct Rust
unregistration entry. The retained devres match function selects only the
record whose stored provider pointer is exactly the requested pointer.

Shared layouts
--------------

``struct phy_provider`` remains authoritative in
``include/linux/phy/phy.h`` and is generated unchanged into Rust bindings:

* ``dev`` is the provider-owned provider device pointer borrowed for the
  registration lifetime.
* ``children`` is the OF child container retained by one node reference.
* ``owner`` is the translation callback's module pointer.
* ``list`` is the intrusive global-list link owned exclusively by Rust while
  registered.
* ``of_xlate`` is the exact provider translation callback ABI.

Public ``struct phy``, ``struct device``, ``struct device_node``,
``struct of_phandle_args``, ``struct module``, ``struct phy_ops``, and provider
class/callback declarations remain authoritative in their existing headers.
Rust defines no parallel public layout and changes no field offset, alignment,
size, error-pointer encoding, or callback prototype.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* ``phy_provider_mutex`` and the global ``phy_provider_list`` remain C storage
  and synchronization primitives. Rust owns the critical-section order,
  membership state, lookup traversal, and every inverse operation through
  narrow helper calls.
* OF node acquisition, parent lookup, direct-child iteration, and node release
  remain C reference-counted firmware primitives. Rust owns ancestry
  validation, early-return cleanup, child matching, and final child-reference
  timing without changing node lifetime.
* ``kzalloc`` and ``kfree`` remain C allocation primitives. Rust owns the
  requested object size, zero-initialization contract, failure path, and final
  free.
* Device-resource allocation, payload publication, list add, exact-match
  release, free, and the two callback functions retain their C ABI. Rust owns
  managed-record publication, failed-publication rollback, explicit release,
  and diagnostic selection.
* Error-pointer construction and recognition, missing-device and
  missing-record diagnostics retain their C semantics. Rust owns when each
  validation or warning condition is selected and never masks the original
  error pointer or warning result.
* GPL-only export metadata and inverse-configuration bodies remain at their
  original C sites. The retained provider release callback reaches the direct
  Rust unregistration entry.
* The remaining 35 generic-PHY exports retain their independent C state for
  provider translation, legacy and software lookup, PHY device creation,
  hardware callbacks, runtime PM, regulator ownership, consumer references,
  device links, and operational counters. Moving only wrappers would not move
  those state machines.

Retained helpers
-----------------

The native implementation retains exactly 25 unexported C helpers with the
``rust_helper_phy_provider_registry_`` prefix, all declared in
``include/linux/phy-provider-registry-state-rust.h`` and defined in
``drivers/phy/phy-core.c``.

* Three lock helpers retain mutex acquisition, release, and held-lock
  assertion: ``rust_helper_phy_provider_registry_lock()``,
  ``rust_helper_phy_provider_registry_unlock()``, and
  ``rust_helper_phy_provider_registry_assert_lock_held()``.
* Four list helpers retain the global list anchor and intrusive list
  operations: ``rust_helper_phy_provider_registry_list_first()``,
  ``rust_helper_phy_provider_registry_list_next()``,
  ``rust_helper_phy_provider_registry_list_add_tail()``, and
  ``rust_helper_phy_provider_registry_list_del()``.
* Two allocation helpers retain zeroed provider allocation and final memory
  free: ``rust_helper_phy_provider_registry_alloc()`` and
  ``rust_helper_phy_provider_registry_free()``.
* Seven layout and OF helpers retain node references, parent and child
  traversal, the device OF-node projection, provider children projection, and
  device-node equality:
  ``rust_helper_phy_provider_registry_node_get()``,
  ``rust_helper_phy_provider_registry_node_parent()``,
  ``rust_helper_phy_provider_registry_node_put()``,
  ``rust_helper_phy_provider_registry_node_child_next()``,
  ``rust_helper_phy_provider_registry_device_node()``,
  ``rust_helper_phy_provider_registry_provider_children()``, and
  ``rust_helper_phy_provider_registry_device_matches()``.
* Four error and diagnostic helpers retain error-pointer creation and
  recognition and both exact warning sites:
  ``rust_helper_phy_provider_registry_ptr_is_err()``,
  ``rust_helper_phy_provider_registry_err_ptr()``,
  ``rust_helper_phy_provider_registry_warn_missing_device()``, and
  ``rust_helper_phy_provider_registry_warn_missing_devres()``.
* Five device-resource helpers retain record allocation, payload assignment,
  publication, free, and exact-match release:
  ``rust_helper_phy_provider_registry_devres_alloc()``,
  ``rust_helper_phy_provider_registry_devres_set()``,
  ``rust_helper_phy_provider_registry_devres_add()``,
  ``rust_helper_phy_provider_registry_devres_free()``, and
  ``rust_helper_phy_provider_registry_devres_release()``.

No helper chooses ancestry validity, list membership, lookup match order,
managed-record rollback, or final provider release. Every helper is
unexported and referenced by the native Rust module. Fallback, non-direct
KASAN, and C-only objects define no helper.

Validation
----------

The focused suite is ``phy-provider-registry-state`` in
``drivers/phy/test_phy_provider_registry_state.c``. The exact focused selector
is:

.. code-block:: text

   kunit.filter_glob=phy-provider-registry-state

The suite runs at SMP1 and SMP4. Native, KASAN Native, KCSAN, and
PREEMPT_RT-with-lockdep build eight cases: provider registration and lookup
ordering, ancestry and direct-child matching, managed lifetime, error paths,
final cleanup, four-worker concurrency, direct-entry observation for all five
entries, and one-shot failure rollback. Complete C Fallback, C-only, and
KASAN-test retain the six behavior and concurrency cases. The concurrency case
uses four workers and skips only on SMP1.

The exact failure-only selector is:

.. code-block:: text

   kunit.filter_glob=phy-provider-registry-state.phy_provider_test_case_failure_rollback

Adjacent suites keep the retained PHY-property, device-resource, and
software-node contracts under test:

.. code-block:: text

   kunit.filter_glob=phy-common-props
   kunit.filter_glob=devres_resource_state
   kunit.filter_glob=software-node-links

Validation builds Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production with ``LLVM=1 W=1``. Auxiliary
Fallback-test, C-only-test, KASAN-test, focused, failure, and adjacent builds
use distinct output trees. Every final image receives SMP1 and SMP4 startup
checks with KUnit disabled and must reach only the expected missing-root
panic. Strict frame checks use 2048 bytes for ordinary trees and 4096 bytes
for KASAN trees, then restore byte-identical configuration files and package
objects.

Object, symbol, helper, adapter, and disassembly audits prove that Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production define all five entries in
Rust with no selected C body; their C objects retain exactly 25 helpers.
Fallback, non-direct KASAN, and C-only define all five bodies in C and no
package helper or Rust entry. C-only has no Rust migration object. The four
public symbols retain their GPL-only exports and empty namespaces; the internal
entry, helpers, and four test controls remain unexported.

External-module probes cover Native, Fallback, and Production under GPL and
Proprietary licenses for public entries, retained PHY exports, internal
entries, helpers, and controls. They also compile-check
``struct phy_provider`` and ``struct phy`` offsets and sizes, the provider
callback ABI, and error-pointer assumptions. Seven negative package gates
reject a wrong export class, helper count, helper prefix, missing Fallback C
definitions, missing Native Rust direct definitions, package definitions
injected into Fallback Rust, and a malformed record.

The package also completes individual Rustfmt without formatting shared
``rust/kernel/lib.rs``, Native and Production Clippy with byte-identical
object restoration, Rustdoc, focused Sphinx, new-file and changed-hunk
clang-format, strict checkpatch, ``git diff --check``, and commit-email
checkpatch.

Review conditions
-----------------

* Reopen the direct-entry boundary if provider objects gain registry mutation
  outside the Rust module or if retained C policy begins publishing, removing,
  or selecting a provider without the direct lookup entry.
* Reopen the retained mutex boundary if lookup lifetime, provider owner pinning,
  translation callback dispatch, or final free can occur without the same
  global critical section.
* Reopen the OF node helper boundary if ancestor validation, child matching,
  early-return cleanup, or final child release can leak or mismatch a node
  reference.
* Reopen the devres boundary if managed registration can publish before a
  complete provider, leave a listed provider after failed publication, or
  release by identity less specific than the exact stored provider pointer.
* Reopen any remaining PHY row only when its hardware, regulator, runtime-PM,
  consumer-reference, or legacy-lookup state has a separately proven closed
  ownership domain and complete fallback implementation.

Risk and exit condition
-----------------------

A publication defect can expose an incomplete provider, lose list membership,
or free an object while retained lookup policy still holds its borrowed
pointer. An ancestry defect can accept an unrelated node, accept a provider
without a device, or leak an OF reference on an early error. A managed-lifetime
defect can leave a provider visible after failed publication, attach an
incomplete device resource, or warn without locating the exact record. A
boundary defect can change ``struct phy_provider`` ABI, retain a public C
adapter, lose a GPL-only export, expose an internal entry or helper, or make
Native and complete C fallback diverge.

The package exits only after all five direct entries, 25 justified helpers,
complete C fallback and C-only bodies, eight build classes, focused and failure
matrices, adjacent tests, startup and strict-frame checks, object and
disassembly ownership, external-module ABI, negative gates, lint,
documentation, and package gates pass on one signed-off commit published
atomically to the package branch, ``master``, and ``rs``.
