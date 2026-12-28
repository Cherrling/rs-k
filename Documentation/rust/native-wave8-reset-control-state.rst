.. SPDX-License-Identifier: GPL-2.0

Wave 8 native reset-control state
=================================

Scope
-----

This Stage A package moves the consumer reset-control handle state machine
from C into native Rust. Rust owns shared and exclusive handle reuse,
reference accounting, acquisition, reset, assert, deassert and rearm actions,
bulk and array traversal, failure rollback, device-managed publication,
provider detachment, and final release.

Reset-controller registration and the provider registry remain C policy. The
existing firmware lookup, OF/fwnode translation, ACPI ``_RST`` handling,
reset-GPIO auxiliary-device creation, software-node and device-link lifetime,
and hardware callback selection remain separate retained boundaries. Moving
only their public wrappers would leave provider and discovery policy in C;
moving that policy as well would combine unrelated persistent device and IDA
state with consumer-handle ownership. The accepted boundary therefore stops at
the internal acquisition and detachment entries used by the retained provider
code.

``CONFIG_RUST_RESET_CONTROL_STATE`` depends on ``RUST`` and
``RESET_CONTROLLER`` and defaults to enabled. Disabling it restores complete C
implementations for all 22 state entries. C-only builds disable Rust and retain
the same complete C implementations.

Direct definitions
------------------

Rust directly defines these 22 production entries:

* ``reset_control_reset()`` selects a single handle or array, acquires SRCU
  protection, validates shared or acquired state, orders the triggered-count
  transition around the provider callback, and corrects failed shared resets.
* ``reset_control_bulk_reset()`` preserves forward traversal and stops at the
  first error without inventing rollback behavior absent from the API.
* ``reset_control_rearm()`` validates shared state, decrements the triggered
  count once, warns on underflow, and preserves exclusive-mode acquisition
  checks.
* ``reset_control_assert()`` owns add-masking, shared deassert-count
  transitions, exclusive acquisition and callback selection, warning order,
  and provider errors.
* ``reset_control_bulk_assert()`` traverses forward, rolls previously asserted
  entries back in reverse order, and propagates the first failure.
* ``reset_control_deassert()`` owns shared triggered-count and deassert-count
  publication, exclusive acquisition checks, optional callback handling, and
  provider errors.
* ``reset_control_bulk_deassert()`` traverses in reverse order and rolls the
  failed and already processed entries back in forward order.
* ``reset_control_status()`` rejects error and array handles, protects provider
  dereference with SRCU, and propagates provider status or its absence.
* ``reset_control_acquire()`` serializes per-handle acquisition, pins the
  provider device under SRCU before leaving its read-side critical section,
  revalidates attachment under the provider lock, checks every competing
  handle for the same provider and ID, and publishes ``acquired`` before
  releasing that lock and the temporary device pin.
* ``reset_control_bulk_acquire()`` traverses forward and releases the already
  acquired prefix in reverse order on an injected or provider failure.
* ``reset_control_release()`` clears single or recursively array ownership in
  the original API order while rejecting null and error pointers.
* ``reset_control_bulk_release()`` releases entries in forward order and
  delegates each transition to the direct single-handle entry.
* ``reset_control_put()`` pins the provider device under SRCU, revalidates
  attachment under the provider lock, drops the caller reference, removes the
  final handle from the provider list, and owns SRCU cleanup and free.
* ``reset_control_bulk_put()`` drops single-handle references in reverse
  order, preserving the original bulk release order.
* ``__reset_control_bulk_get()`` stores each direct lookup result, stops on the
  first error, and drops only the successful prefix in reverse order.
* ``__devm_reset_control_get()`` allocates the retained devres record before
  lookup, rolls back failed lookup or automatic deassertion, publishes a
  complete record, and returns the acquired handle.
* ``__devm_reset_control_bulk_get()`` owns bulk record selection, allocation,
  partial lookup cleanup, failure rollback from automatic bulk deassertion,
  and complete device-resource publication.
* ``__device_reset()`` propagates retained ACPI behavior, selects optional and
  exclusive flags, looks up one handle, performs the direct reset action, and
  drops the lookup reference exactly once.
* ``fwnode_reset_control_array_get()`` owns firmware-count handling, flex-array
  allocation, element acquisition, partial-array rollback, ownership marking,
  and the final array pointer.
* ``devm_reset_control_array_get()`` allocates the retained release record,
  creates the direct fwnode array, frees the record on null or error, and
  publishes it only after complete acquisition.
* ``reset_control_state_get_internal()`` runs under the retained provider lock
  and owns shared/exclusive reuse, reference acquisition, object construction,
  SRCU/module/device-reference publication, and every construction rollback.
* ``reset_control_state_detach_controller()`` runs under the retained provider
  and reset-list locks and owns provider-pointer withdrawal, SRCU
  synchronization, list removal, and module/device-reference release for every
  remaining handle.

The first 20 entries retain their existing GPL-only exports. The final two
names are unexported internal state entries invoked directly by retained C
provider lookup and unregistration code. C contains no public tail-call
adapter to Rust under the native configuration.

Ownership and ordering
----------------------

All consumers of one provider share the existing ``rcdev->lock`` for handle
lookup and final removal. Every handle embeds its existing SRCU structure.
``rstc->lock`` serializes exclusive acquisition. The retained reset-list mutex
continues to protect provider registration and lookup.

A new handle is zeroed, its SRCU head is initialized, a provider-module
reference is acquired, the provider pointer and list link are published, the
reference, mutex, acquisition mode, sharing mode, and flags are initialized,
and a provider-device reference is then acquired. Every injected or real
failure before publication frees exactly the resources acquired at that point.
Reuse of a compatible handle increments its reference only after the
shared/exclusive compatibility check succeeds.

Provider actions hold SRCU protection across pointer dereference and the chosen
hardware callback. Shared reset accounting increments before the callback and
undoes that increment if the callback fails. Shared assert decrements the
deassert count before a possible assert callback and returns without a callback
while other users remain deasserted. Shared deassert increments before calling
the optional callback. Exclusive actions require published acquisition state
and preserve the original missing-callback error classes.

Exclusive acquisition pins the provider device while SRCU protection is held,
then leaves the SRCU read-side critical section before taking the provider
lock. The temporary device pin keeps the provider object live while a
concurrent unregister withdraws the handle pointer under that same lock and
synchronizes SRCU. Once acquisition owns the provider lock, it revalidates
``rstc->rcdev`` before checking handles or publishing ``acquired``. A withdrawn
handle therefore returns ``-ENODEV`` instead of acquiring a detached provider,
and synchronizing SRCU never nests beneath the provider lock for a reader that
is waiting for that lock.

Provider detachment withdraws each RCU pointer while holding the provider
lock, synchronizes the handle's SRCU head, removes list membership, and drops
the provider-module and provider-device references. A remaining consumer
handle returns ``-ENODEV`` from actions, and final consumer release preserves
the original detached-handle behavior rather than freeing state still reachable
through that handle.

Final reference release uses the same revalidation rule. Rust pins the
provider device under SRCU, leaves the read-side critical section, takes the
provider lock, and revalidates that the handle still points to the same
provider. If attached, dropping the final reference clears the provider
pointer, removes list membership, drops the stored provider references, and
destroys the handle mutex. After unlocking the provider and dropping the
temporary device pin, Rust synchronizes and cleans the SRCU head before freeing
the allocation. This preserves concurrent provider teardown while keeping
controller locks outside SRCU read-side protection.

Bulk operations preserve the API's fixed direction: reset, assert, acquire,
release, and lookup move forward; deassert and put move in reverse. Rollback
mirrors the API contract: asserted or acquired prefixes are rolled back in
reverse, while failed reverse-deassert traversal restores the failed and
remaining entries forward. Array actions recurse through the same direct Rust
entries, including array-rearm's two-pass validation and decrement ordering.

Device-managed single, bulk, and array entries retain the exact C devres record
layouts and release callbacks. Rust acquires the record before lookup, cancels
automatic deassertion before publication, frees an unpublished record on every
failure, and adds a populated record only after action and lookup success.
Device teardown reaches the direct Rust release entries through the retained
callbacks.

Retained provider entries
-------------------------

These six existing exported C entries remain complete production
implementations:

* ``reset_controller_register()`` owns provider validation, fwnode translation
  defaults, lock/list initialization, and global provider publication.
* ``reset_controller_unregister()`` owns provider-list removal and provider
  mutex destruction, and calls the direct state-detachment entry while the
  retained locks are held.
* ``devm_reset_controller_register()`` owns the provider-registration devres
  record and callback ABI.
* ``__fwnode_reset_control_get()`` owns firmware properties, reset-GPIO
  fallback discovery, provider selection, OF/fwnode translation, and calls the
  direct state-acquisition entry under the provider lock.
* ``__reset_control_get()`` owns the device-to-fwnode transition and shared
  plus acquired flag rejection.
* ``reset_control_get_count()`` owns firmware reference iteration and returns
  the count consumed by the direct array entry.

These functions do not tail-call a migrated public entry under Native.
Provider discovery calls the direct unexported acquisition boundary only after
it has selected and translated the firmware specification under existing
locks.

Shared layouts
--------------

Rust uses generated bindings and the projection header
``include/linux/reset-control-state-rust.h``:

* ``struct reset_control`` for the provider pointer, embedded SRCU, list node,
  ID, reference, acquisition/sharing/array flags, action counters, and mutex.
* ``struct reset_control_array`` for the embedded base handle, counted length,
  and flexible pointer array.
* ``struct reset_controller_dev``, ``struct reset_control_bulk_data``,
  ``enum reset_control_flags``, and provider operation tables as retained
  consumers or ABI layouts. Rust does not define duplicate representations.
* Opaque ``struct device`` and ``struct fwnode_handle`` pointers, plus retained
  software nodes and firmware reference arrays, remain owned by their C
  producers until the state boundary accepts or rejects them.

The two private reset-control layouts moved unchanged from ``core.c`` into the
projection header. Public layouts and prototypes in ``include/linux/reset.h``
and ``include/linux/reset-controller.h`` remain authoritative.

Retained helpers
----------------

The package retains 56 unexported C helpers with the
``rust_helper_reset_control_`` prefix in ``drivers/reset/core.c``. Their
declarations are in ``include/linux/reset-control-state-rust.h``.

* Four mutex helpers retain controller and handle lock/unlock primitives:
  ``rust_helper_reset_control_controller_lock()``,
  ``rust_helper_reset_control_controller_unlock()``,
  ``rust_helper_reset_control_handle_lock()``, and
  ``rust_helper_reset_control_handle_unlock()``.
* Nine SRCU helpers retain initialization, read locking, pointer publication,
  dereference, replacement, synchronization, and cleanup:
  ``rust_helper_reset_control_srcu_init()``,
  ``rust_helper_reset_control_srcu_cleanup()``,
  ``rust_helper_reset_control_srcu_lock()``,
  ``rust_helper_reset_control_srcu_unlock()``,
  ``rust_helper_reset_control_srcu_synchronize()``,
  ``rust_helper_reset_control_srcu_dereference()``,
  ``rust_helper_reset_control_srcu_assign()``,
  ``rust_helper_reset_control_srcu_assign_null()``, and
  ``rust_helper_reset_control_srcu_replace_null()``.
* Four list helpers retain traversal, insertion, and removal:
  ``rust_helper_reset_control_list_first()``,
  ``rust_helper_reset_control_list_next()``,
  ``rust_helper_reset_control_list_add()``, and
  ``rust_helper_reset_control_list_del()``.
* Eight allocation and flex-array helpers retain zeroed allocation, final free,
  counted length, and element access:
  ``rust_helper_reset_control_alloc()``,
  ``rust_helper_reset_control_array_alloc()``,
  ``rust_helper_reset_control_free()``,
  ``rust_helper_reset_control_array_set_count()``,
  ``rust_helper_reset_control_array_count()``,
  ``rust_helper_reset_control_array_get()``,
  ``rust_helper_reset_control_array_set()``, and
  ``rust_helper_reset_control_array_mark()``.
* Ten reference and owner-lifetime helpers retain kref, mutex, module, and
  device-reference primitives:
  ``rust_helper_reset_control_kref_init()``,
  ``rust_helper_reset_control_kref_get()``,
  ``rust_helper_reset_control_kref_dec_and_test()``,
  ``rust_helper_reset_control_kref_read()``,
  ``rust_helper_reset_control_mutex_init()``,
  ``rust_helper_reset_control_mutex_destroy()``,
  ``rust_helper_reset_control_try_module_get()``,
  ``rust_helper_reset_control_module_put()``,
  ``rust_helper_reset_control_get_device()``, and
  ``rust_helper_reset_control_put_device()``.
* Six counter helpers retain the existing atomic layouts and exact operations:
  ``rust_helper_reset_control_deassert_read()``,
  ``rust_helper_reset_control_deassert_inc_return()``,
  ``rust_helper_reset_control_deassert_dec_return()``,
  ``rust_helper_reset_control_triggered_read()``,
  ``rust_helper_reset_control_triggered_inc_return()``, and
  ``rust_helper_reset_control_triggered_dec_return()``.
* Six device-resource helpers retain record sizes, release callbacks,
  allocation, field publication, add, and free:
  ``rust_helper_reset_control_devres_single_alloc()``,
  ``rust_helper_reset_control_devres_single_set()``,
  ``rust_helper_reset_control_devres_bulk_alloc()``,
  ``rust_helper_reset_control_devres_bulk_set()``,
  ``rust_helper_reset_control_devres_add()``, and
  ``rust_helper_reset_control_devres_free()``.
* Six error and warning helpers retain kernel error-pointer operations,
  warning return semantics, and diagnostic formatting:
  ``rust_helper_reset_control_ptr_is_err_or_null()``,
  ``rust_helper_reset_control_ptr_is_err()``,
  ``rust_helper_reset_control_err_ptr()``,
  ``rust_helper_reset_control_ptr_err()``,
  ``rust_helper_reset_control_warn_on()``, and
  ``rust_helper_reset_control_warn_unacquired()``.
* Three firmware and device helpers retain ACPI ``_RST`` behavior, fwnode
  reference counting, and device-fwnode access:
  ``rust_helper_reset_control_acpi_try()``,
  ``rust_helper_reset_control_fwnode_count()``, and
  ``rust_helper_reset_control_dev_fwnode()``.

Every helper exposes only a retained primitive, layout access, or ABI callback.
No helper chooses reuse, conflicts, action callbacks, traversal direction,
rollback order, publication, or final-release timing. Native and Production C
objects define exactly these 56 helpers; Fallback, non-direct KASAN, and C-only
objects define none. Rust uses every declaration.

Failure injection
-----------------

Rust exposes five one-shot KUnit control symbols:

* ``rust_reset_control_test_reset()`` resets stage counts, consumed-failure
  count, and armed failure state.
* ``rust_reset_control_test_count()`` reads a bounds-checked stage count.
* ``rust_reset_control_test_failure_count()`` reads the number of consumed
  injections.
* ``rust_reset_control_test_fail_next()`` arms one failure stage.
* ``rust_reset_control_test_refcount()`` reads a live handle reference for
  lifetime assertions.

The six native failure stages are handle allocation, SRCU initialization,
provider-module reference acquisition, devres-record allocation, flex-array
allocation, and bulk-action injection. Each injection is consumed once, returns
the documented error, rolls back only completed state, and permits an immediate
successful recovery. The SRCU and module failures separately verify object and
reference cleanup. The workqueue test uses a 30-second completion timeout for
every worker.

KUnit isolation
---------------

The focused suite is ``reset-control-state``. Its nine native cases are:

1. Exclusive and shared handle reuse, conflicting modes, initial unacquired
   exclusives, reference conservation, list cleanup, and final release.
2. Reset, rearm, assert, deassert, status, null/error behavior, shared counter
   conservation, callback errors, and retained warning diagnostics.
3. Bulk forward and reverse ordering, injected and callback rollback, array
   recursion, and final handle counts.
4. Firmware lookup, count, by-name lookup, optional lookup, and direct device
   reset.
5. Device-managed single, bulk, and array publication, automatic deassertion,
   release through retained callbacks, and failed-publication recovery.
6. Provider unregistration with live and array handles, SRCU detachment,
   deferred ``-ENODEV`` results, and fresh-provider recovery.
7. Four-worker SMP4 concurrent reset, assert, deassert, acquire, release,
   bulk operations, and final reference/list conservation.
8. Direct-entry observation across all 20 exported entries and both internal
   state entries.
9. All six injected failures, completed-prefix rollback, object/reference
   conservation, and immediate recovery.

The first seven cases also run with the complete C Fallback. The direct-entry
and failure cases exist only when Rust is selected. The software-node fixtures
attach provider and consumer nodes through the complete device-node lifecycle
API, so device removal, KUnit actions, and node registration each balance their
own references. The four-worker case performs 64 rounds per worker and skips
only when fewer than four CPUs are online.

The exact focused selector is:

.. code-block:: text

   kunit.filter_glob=reset-control-state

The exact failure-only selector is:

.. code-block:: text

   kunit.filter_glob=reset-control-state.reset_control_test_case_failure_rollback

The exact adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=devres_resource_state
   kunit.filter_glob=software-node-links

The adjacent configuration disables this package's state and KUnit options and
runs the existing device-resource and software-node suites.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all 22
state entries: 20 exported entries plus both internal state entries. The
retained provider lookup and unregistration call those same-named C internal
entries. Fallback and non-direct KASAN Rust objects define no package entry,
helper, or test control. C-only has no package Rust object. Fallback and C-only
C objects define no package helper.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable all
seven common behavior cases while keeping the Native definition absent. The
C-only test build has no Rust object. The test-only C bridge
``reset_control_test_get_handle()`` calls the selected direct internal state
entry and exists only with ``CONFIG_RESET_CONTROL_STATE_KUNIT_TEST``.

Export and external-module ABI
------------------------------

The 20 migrated public entries and six retained provider entries retain their
original ``EXPORT_SYMBOL_GPL`` class, prototype, and empty namespace. Their
export metadata stays outside the implementation switch, so Native Rust and C
Fallback use the same existing symbols. The two internal state entries, 56
helpers, and five test controls are unexported in every build class.

External GPL modules resolve all 20 migrated entries, all six retained entries,
and retain the public ``struct reset_control_bulk_data`` layout,
``enum reset_control_flags`` bit values, and public prototype ABI while
compiling against the public headers. Proprietary modules reject all 26
GPL-only symbols. Both GPL and proprietary standalone probes reject the two
internal entries, every helper, and every control because none appears in
``vmlinux.symvers``.

Risk
----

A lock-order defect can deadlock provider acquisition, final removal, or
provider unregistration. A publication defect can expose a handle before its
SRCU head, reference, mutex, and owner references are complete; fail to
revalidate a pinned provider after leaving SRCU; remove a handle from the wrong
list; or free state that a concurrent provider reader still observes.

An action-state defect can corrupt shared triggered/deassert counters, invoke
a hardware callback with the wrong acquisition mode, fail to undo a failed
shared reset, or turn an optional action into a provider error. A bulk or array
defect can reverse the API's fixed traversal, roll back the wrong prefix, leak
a partial array, or free an element that failed lookup.

A device-resource defect can attach an incomplete record, resurrect a failed
automatic-deassert acquisition, omit a callback release, or double-release a
software-node fixture. A boundary defect can let a C public entry tail-call
Rust, retain Rust state in Fallback, lose a GPL-only export, expose a helper or
control, introduce a second layout, or make Native and complete C behavior
diverge.

Review conditions
-----------------

* Reopen this boundary only if the reset-control private layouts, public
  prototypes or flag values, provider lock order, SRCU lifetime rules, device
  and module reference ownership, devres callback ABI, or provider lookup
  handoff changes.
* Reopen a retained helper row only when Rust can own its named primitive,
  layout access, lock, allocator, callback, or ABI operation without changing
  C ownership, concurrency, or final-release semantics.
* Reopen the exclusion of provider registration and firmware discovery only
  when its persistent device, software-node, IDA, list, and lookup state can
  form a closed ownership domain independent of the retained provider policy.

Exit condition: Remove a retained boundary row only when Rust can own its
named contract without changing the C ABI, lock order, SRCU guarantees, device
ownership, or final-release timing. This package exits only when Native, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust objects directly
define all 22 entries; their C objects retain exactly 56 justified helpers;
Fallback, non-direct KASAN, and C-only retain all 22 complete C bodies; and the
eight formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, external-module, lint,
documentation, and negative gates pass.
