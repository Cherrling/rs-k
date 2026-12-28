.. SPDX-License-Identifier: GPL-2.0

Wave 8 native regulator handle state
====================================

Scope
-----

This Stage A package moves regulator consumer-handle acquisition, exclusive
and bulk initialization, rollback, device-managed publication, and final
release from C into native Rust. Rust owns every transition that constructs
or destroys one ``struct regulator`` handle and the provider and device
references retained for its lifetime.

The fixed ``regulator-lifecycle-state`` candidate was rejected because it
combined provider registration, global and firmware lookup, consumer-handle
ownership, enable refcounting and hardware callbacks, voltage and current
control, mode and power-budget state, notifier dispatch, and asynchronous
bulk enable. Those states do not form one closed ownership domain: a
``struct regulator_dev`` outlives every consumer handle and remains shared by
provider registration, supply trees, coupling, constraints, and C hardware
operations. This package therefore closes only the consumer-handle domain.
The package name is ``regulator-handle-state``; its fixed branch remains
``rs-core/wave8-regulator-lifecycle-state`` to preserve the Stage A5 handoff
assignment.

``CONFIG_RUST_REGULATOR_HANDLE_STATE`` depends on ``RUST`` and
``REGULATOR`` and defaults to enabled. Disabling it restores the complete C
implementations of all 23 selected entries. A C-only configuration disables
Rust and retains the same complete C bodies with no Rust migration object.

Production entries
------------------

Rust directly defines these 23 production entries:

* ``regulator_get()``, ``regulator_get_exclusive()``, and
  ``regulator_get_optional()`` validate the request, obtain a referenced
  provider through retained lookup policy, resolve its supply, acquire one
  provider-module reference, construct the consumer handle, and publish its
  consumption state.
* ``regulator_put()`` takes the global regulator-list lock, retires one
  handle, removes its auxiliary state and consumer-list membership, and drops
  the provider-module and provider-device references exactly once. Null and
  error pointers are accepted without release.
* ``regulator_bulk_get()`` clears every output consumer, acquires members in
  forward order, applies each positive initial load, and releases the
  completed prefix in reverse order on any failure.
* ``regulator_bulk_free()`` releases members in forward order and clears
  every output pointer.
* ``devm_regulator_get()``, ``devm_regulator_get_exclusive()``, and
  ``devm_regulator_get_optional()`` acquire one handle and publish its
  retained device-resource record only after success.
* ``devm_regulator_put()`` locates and releases exactly the retained record
  for that handle and warns without masking a missing-record result.
* ``devm_regulator_bulk_get()`` and
  ``devm_regulator_bulk_get_exclusive()`` publish one retained bulk record
  only after every member is acquired.
* ``devm_regulator_bulk_get_const()`` copies the caller's static description
  array through retained devres allocation, publishes the copied pointer, and
  delegates acquisition to the direct managed bulk entry.
* ``devm_regulator_bulk_put()`` locates and releases exactly the retained
  bulk record and warns without masking a missing-record result.
* ``_regulator_get_common_check()`` enforces the get-type and identifier
  contract.
* ``_regulator_get()`` checks the request and transfers the lookup result to
  the common acquisition state.
* ``_regulator_get_common()`` owns lookup-error conversion, provider
  locking, conflict rechecking, exclusive and shared publication, supply
  propagation, rollback, and stateless device-link publication.
* ``create_regulator()`` allocates the consumer name and handle and publishes
  list membership under the provider lock.
* ``destroy_regulator()`` retires debugfs, sysfs, and device-link state,
  removes list membership, restores provider counts, and frees exactly the
  handle-local allocations.
* ``_regulator_put()`` checks the global-lock contract, warns on an unbalanced
  enable count, destroys the handle, and drops provider ownership.
* ``_regulator_bulk_get()`` owns the fixed bulk traversal and reverse prefix
  rollback.
* ``_devm_regulator_get()`` owns single-record allocation, failed acquisition
  cleanup, publication, and recovery from publication failure.
* ``_devm_regulator_bulk_get()`` owns bulk-record allocation, failed
  acquisition cleanup, publication, and recovery from publication failure.

The first 14 names retain their existing GPL-only exports. The final nine
names are unexported internal entries invoked directly by retained C policy.
The C definitions of all 23 entries are excluded under the native option.
The existing ``EXPORT_SYMBOL_GPL()`` metadata remains at its original C site.
No selected public entry has a C tail-call adapter and no second native C
definition exists.

In Fallback, non-direct KASAN, and C-only builds, the two translation-unit
managed helpers remain ``noinline`` so every one of the 23 complete C bodies
keeps an independent object symbol for fallback isolation and negative-gate
evidence.

Ownership and ordering
----------------------

A successful provider lookup transfers one ``struct regulator_dev`` device
reference to handle construction. A completed handle also owns one provider
module reference. Final release removes every handle-local resource before
dropping both provider references once.

The regulator-list mutex protects global lookup maps and the complete final
put. Provider locks serialize handle creation, destruction, consumer-list
membership, ``open_count``, ``exclusive``, ``use_count``, and handle
``enable_count`` publication. Rust rechecks exclusive and open-handle
conflicts under the provider lock immediately before construction, then
publishes the handle count and exclusive owner in that same critical section.
Therefore concurrent shared acquisitions cannot lose an ``open_count``
increment, and a shared acquisition cannot coexist with a new exclusive
owner. A late conflict drops the already acquired module and device
references without publishing a handle.

Creation allocates the consumer name and zeroed handle, links the handle into
the provider's consumer list, and publishes ``open_count`` before auxiliary
debugfs, sysfs, and stateless device-link state. Auxiliary publication is
best effort; failure does not invalidate a complete handle. Destruction
removes debugfs, optional stateless device-link state, and sysfs in the
original order, then removes list membership and restores the provider state
under its lock. The name and handle are freed only after removal, and provider
references drop only after every local resource has been retired.

An exclusive handle records the provider's initially enabled state while
holding the provider lock. When the provider was enabled, Rust initializes
``use_count`` and the handle's ``enable_count`` and then propagates enable to
the resolved supply. A supply-enable failure restores ``use_count`` under the
provider lock, destroys the complete handle, rolls back list membership and
auxiliary state, and drops both provider references. A subsequent
acquisition therefore observes a clean provider. When initially disabled,
Rust publishes zero counts without invoking hardware callbacks.

Bulk acquisition clears all output consumers before any operation. It
acquires members forward, invokes the retained initial-load operation only
for positive load values, and rolls back exactly the completed prefix,
including a member whose load operation failed, in reverse order. Failed
members remain null. Bulk release visits forward and clears each output
after releasing that member.

Managed single and bulk entries allocate their retained records before
acquisition. Failed acquisition frees an unpublished record without running
its release callback. A successful record contains exactly the owned handle
or complete bulk description and is published once. Explicit managed put
locates that exact record. Failed publication releases every acquired handle
before returning ``-ENOMEM``. Automatic device teardown uses the retained C
callback ABI, which reaches the direct Rust release entries.

Shared layouts
--------------

The exact private C layouts moved unchanged into
``include/linux/regulator-handle-state-rust.h`` and are generated into Rust
bindings:

* ``struct regulator`` contains the consumer device, provider-list node,
  always-on/bypass/device-link bits, load, enable and deferred counters,
  suspend-voltage state, retained supply name, device attribute, provider
  pointer, and debugfs node.
* ``struct regulator_bulk_devres`` contains the retained consumer array and
  member count used across device teardown.
* ``enum regulator_get_type`` preserves the normal, exclusive, optional, and
  invalid boundary values.
* ``struct regulator_dev`` is projected from its authoritative definition in
  ``include/linux/regulator/driver.h``; Rust accesses only the fields needed
  to validate and publish one consumer handle.

Public ``struct regulator_bulk_data``, regulator modes, error flags, provider
operation tables, configuration layouts, and declarations remain
authoritative in ``include/linux/regulator/consumer.h``,
``include/linux/regulator/driver.h``, and
``include/linux/regulator/machine.h``. Rust does not define parallel public
layouts or change the exported ABI.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Provider registration and unregistration remain complete C state machines.
  They own descriptor validation, provider devices, machine constraints,
  enable GPIO, supply resolution, coupling, global publication, sysfs, and
  provider teardown.
* Global consumer maps, supply aliases, firmware and platform lookup tables,
  dummy-provider policy, coupling progress, and provider-name lookup remain
  C. Rust accepts only a referenced provider or its encoded lookup result
  through named helpers.
* Enable, disable, deferred and forced disable, asynchronous bulk enable,
  voltage, current, mode, load, bypass, power-budget, suspend-voltage, error
  flags, provider-state user interfaces, and notifier dispatch remain C state
  machines. Rust invokes only narrow initial-enable, initial-load, status,
  and supply-enable operations required by handle acquisition.
* Provider ``struct regulator_ops`` callbacks and hardware state retain their
  exact callback ABI. Rust selects only the callback needed during handle
  initialization and owns every rollback decision around it.
* Mutexes, regulator lock helpers, list primitives, module and device
  references, error-pointer encoding, allocator and free primitives, and
  warning operations remain C helpers. Rust owns the critical-section order,
  reference timing, and every inverse operation.
* Sysfs links, debugfs creation and removal, stateless device-link creation
  and removal, and diagnostic formatting remain C helpers. Rust owns when
  non-fatal auxiliary publication and unconditional final retirement occur.
* Device-resource allocation, add, release, match, copy, free, and release
  callback functions retain their C ABI. The callbacks are retained shims
  into the direct Rust release entries; no migrated public entry traverses a
  C adapter.
* GPL-only export metadata and every inverse-configuration body remain C.
  Fallback and C-only implement all 23 selected entries directly, while
  retained policy calls the same-named Rust internal entries without a public
  adapter.

Retained helpers
----------------

The native implementation retains exactly 51 unexported C helpers with the
``rust_helper_regulator_handle_`` prefix. Declarations are in
``include/linux/regulator-handle-state-rust.h``; 43 definitions are in
``drivers/regulator/core.c`` and eight are in ``drivers/regulator/devres.c``.

* Eleven pointer, locking, assertion, and warning helpers retain
  ``ERR_PTR()``, ``IS_ERR()``, ``IS_ERR_OR_NULL()``, ``PTR_ERR()``,
  ``WARN_ON()``, regulator-list and provider locks, and held-lock assertions:
  ``rust_helper_regulator_handle_err_ptr()``,
  ``rust_helper_regulator_handle_ptr_is_err()``,
  ``rust_helper_regulator_handle_ptr_is_err_or_null()``,
  ``rust_helper_regulator_handle_ptr_err()``,
  ``rust_helper_regulator_handle_warn_on()``,
  ``rust_helper_regulator_handle_list_lock()``,
  ``rust_helper_regulator_handle_list_unlock()``,
  ``rust_helper_regulator_handle_rdev_lock()``,
  ``rust_helper_regulator_handle_rdev_unlock()``,
  ``rust_helper_regulator_handle_assert_list_locked()``, and
  ``rust_helper_regulator_handle_assert_rdev_locked()``.
* Eight lookup, status, supply, and operational helpers retain complete C
  policy or callbacks:
  ``rust_helper_regulator_handle_have_full_constraints()``,
  ``rust_helper_regulator_handle_dummy_rdev()``,
  ``rust_helper_regulator_handle_dev_lookup()``,
  ``rust_helper_regulator_handle_resolve_supply()``,
  ``rust_helper_regulator_handle_rdev_is_enabled()``,
  ``rust_helper_regulator_handle_ops_status_valid()``,
  ``rust_helper_regulator_handle_set_load()``, and
  ``rust_helper_regulator_handle_enable_supply()``.
* Five list and handle-state helpers retain exact shared-field publication:
  ``rust_helper_regulator_handle_list_add()``,
  ``rust_helper_regulator_handle_list_del()``,
  ``rust_helper_regulator_handle_mark_always_on()``,
  ``rust_helper_regulator_handle_device_link()``, and
  ``rust_helper_regulator_handle_set_device_link()``.
* Eight allocation and ownership helpers retain name and handle storage,
  final free, and provider module and device references:
  ``rust_helper_regulator_handle_alloc_name()``,
  ``rust_helper_regulator_handle_alloc()``,
  ``rust_helper_regulator_handle_free_name()``,
  ``rust_helper_regulator_handle_free()``,
  ``rust_helper_regulator_handle_module_get()``,
  ``rust_helper_regulator_handle_module_put()``,
  ``rust_helper_regulator_handle_device_get()``, and
  ``rust_helper_regulator_handle_device_put()``.
* Five auxiliary-publication and retirement helpers retain sysfs, debugfs,
  and stateless device-link primitives:
  ``rust_helper_regulator_handle_link_and_create_debugfs()``,
  ``rust_helper_regulator_handle_debugfs_remove()``,
  ``rust_helper_regulator_handle_device_link_add()``,
  ``rust_helper_regulator_handle_device_link_remove()``, and
  ``rust_helper_regulator_handle_sysfs_remove()``.
* Six diagnostic helpers retain the original messages and probe-error
  formatting while Rust selects when each runs:
  ``rust_helper_regulator_handle_log_invalid_type()``,
  ``rust_helper_regulator_handle_log_invalid_id()``,
  ``rust_helper_regulator_handle_log_incomplete_constraints()``,
  ``rust_helper_regulator_handle_log_dummy()``,
  ``rust_helper_regulator_handle_log_dummy_exclusive()``, and
  ``rust_helper_regulator_handle_dev_err_probe()``.
* Eight device-resource helpers retain allocation, add, free, exact release,
  bulk matching, and const-array copying:
  ``rust_helper_regulator_handle_devres_alloc_single()``,
  ``rust_helper_regulator_handle_devres_add_single()``,
  ``rust_helper_regulator_handle_devres_alloc_bulk()``,
  ``rust_helper_regulator_handle_devres_add_bulk()``,
  ``rust_helper_regulator_handle_devres_free()``,
  ``rust_helper_regulator_handle_devres_release_single()``,
  ``rust_helper_regulator_handle_devres_release_bulk()``, and
  ``rust_helper_regulator_handle_devres_copy_bulk()``.

Validation
----------

The focused suite is ``regulator-handle-state`` in
``drivers/regulator/regulator-handle-state-kunit.c``. The exact focused
selector is:

.. code-block:: text

   kunit.filter_glob=regulator-handle-state

The suite runs at SMP1 and SMP4. Native, KASAN Native, KCSAN, and
PREEMPT_RT-with-lockdep build ten cases: lifecycle publication, acquisition
variants and conflicts, exclusive supply propagation, bulk rollback and
forward release, managed single and bulk lifetime, four-worker concurrency,
direct-entry observation for every production entry, and eight one-shot
failure and recovery stages. Complete C fallback, C-only, and KASAN-test
retain the eight behavior and concurrency cases. The concurrency case uses
four non-deprecated per-CPU workers and skips only on SMP1.

The exact failure-only selector is:

.. code-block:: text

   kunit.filter_glob=regulator-handle-state.regulator_handle_test_case_failure_rollback

Adjacent suites keep the retained device-resource and software-node ABI under
test:

.. code-block:: text

   kunit.filter_glob=devres_resource_state
   kunit.filter_glob=software-node-links

Validation builds Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production with ``LLVM=1 W=1``. Auxiliary
Fallback-test, C-only-test, KASAN-test, and adjacent builds use distinct
output trees. The formal C-only tree enables ``CONFIG_BLOCK`` and
``CONFIG_MODULES`` while keeping Rust disabled so its root-device failure and
GPL-only export metadata remain independently observable. Every final image
receives SMP1 and SMP4 startup checks with KUnit disabled and must reach only
the expected missing-root panic. Strict frame checks use 2048 bytes for
ordinary trees and 4096 bytes for KASAN trees, then restore byte-identical
configuration files and package objects.

Object, symbol, helper, adapter, and disassembly audits prove that Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production define all 23 entries in Rust
with no selected C body; their C objects retain exactly 51 helpers. Fallback,
non-direct KASAN, and C-only define all 23 bodies in C and no package helper
or Rust entry. C-only has no Rust migration object. The 14 public symbols
retain their GPL-only exports and empty namespace; the nine internal entries,
helpers, and four test controls remain unexported.

Thirty external-module probes cover Native, Fallback, and Production under
GPL and Proprietary licenses for public entries, retained GPL exports,
internal entries, helpers, and controls. They also compile-check
``struct regulator_bulk_data`` offsets and size, regulator modes, and error
flag values. Seven negative package gates reject a wrong export class, helper
count, helper prefix, missing Fallback C definitions, missing Native Rust
direct definitions, package definitions injected into Fallback Rust, and a
malformed record.

The package also completes individual Rustfmt without formatting shared
``rust/kernel/lib.rs``, Native and Production Clippy with byte-identical
object restoration, Rustdoc, focused Sphinx, new-file and changed-hunk
clang-format, strict checkpatch, ``git diff --check``, and commit-email
checkpatch.

Risk and exit condition
-----------------------

A lock-order or publication defect can expose an incomplete handle, lose an
``open_count`` increment, clear an active exclusive owner, double-drop a
provider module or device reference, or release a handle while another
provider lock user observes it. A rollback defect can leave ``use_count``
enabled, release the wrong bulk prefix, attach an incomplete devres action,
or return a stale handle after a failed supply propagation. A boundary defect
can change the public bulk-data ABI, retain a C public adapter, lose a
GPL-only export, expose a helper or control, or make Native and complete C
fallback diverge.

Remove a retained boundary row only when Rust can own its named contract
without changing the public ABI, lock order, provider lifetime, error-pointer
encoding, or final-release timing. The package exits only after all 23 direct
entries, 51 justified helpers, C fallback and C-only bodies, build classes,
focused and failure matrices, adjacent regression, startup and frame checks,
object and disassembly ownership, external-module ABI, lint, documentation,
and package gates pass on one signed-off commit published to the package
branch, ``master``, and ``rs``.
