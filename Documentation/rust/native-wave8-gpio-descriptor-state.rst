.. SPDX-License-Identifier: GPL-2.0

Wave 8 native GPIO descriptor state
===================================

Scope
-----

This Stage A package moves the GPIO consumer-descriptor acquisition,
initialization, and release state machine from C into native Rust. Rust owns
request publication, reference conservation, label publication and retirement,
lookup-to-request rollback, configuration ordering, fixed-array construction
and rollback, provider-owned and hog acquisition, device-managed publication,
and final release.

GPIO provider registration, firmware and platform lookup policy,
post-acquisition direction and value operations, IRQ, character-device, sysfs,
pinctrl, and shared-proxy policy remain C state machines. The accepted direct
boundary closes over the 28 entries that create, configure, observe, or
destroy consumer-descriptor ownership. Moving a retained provider or user
interface by changing only its public wrapper would leave an unrelated policy
and persistent state in C.

``CONFIG_RUST_GPIO_DESCRIPTOR_STATE`` depends on ``RUST`` and ``GPIOLIB`` and
defaults to enabled. Disabling it restores complete C implementations for all
28 state entries. C-only builds disable Rust and retain the same complete C
implementations.

Direct definitions
------------------

Rust directly defines these 21 existing public entries, preserving their
GPL-only exports:

* ``fwnode_gpiod_get_index()`` obtains a descriptor from a firmware node,
  requests it, applies lookup and direction flags, publishes the request
  notification, and returns either the acquired descriptor or the original
  error.
* ``gpiod_get()`` and ``gpiod_get_optional()`` select index zero for a
  device and preserve the optional conversion of only ``-ENOENT`` to null.
* ``gpiod_get_index()`` and ``gpiod_get_index_optional()`` select the device
  fwnode and label, run firmware lookup, shared-proxy fallback, platform
  lookup, request, configuration, and rollback, and preserve optional lookup.
* ``gpiod_get_array()`` and ``gpiod_get_array_optional()`` allocate fixed
  forward order storage, acquire each member, grow and publish optional
  fast-path bitmap metadata, roll back the complete acquired prefix on any
  injected or provider failure, and free the allocation on failure.
* ``gpiod_put()`` releases one descriptor through the direct internal free
  entry.
* ``gpiod_put_array()`` releases every published member in forward order and
  performs the one final allocation free.
* ``gpiochip_request_own_desc()`` obtains a provider-owned descriptor,
  requests and configures it without consumer module or device references,
  rolls configuration failure back through provider-visible ownership, and
  publishes the request notification only after success.
* ``gpiochip_free_own_desc()`` releases a non-null provider-owned descriptor
  through the direct free-commit entry without consumer references.
* ``devm_gpiod_get()``, ``devm_gpiod_get_optional()``,
  ``devm_gpiod_get_index()``, and ``devm_gpiod_get_index_optional()`` acquire
  the descriptor and publish a retained single-descriptor release action only
  after acquisition succeeds.
* ``devm_fwnode_gpiod_get_index()`` obtains a descriptor from the supplied
  fwnode, publishes the retained action, and releases the acquisition if
  publication fails.
* ``devm_gpiod_get_array()`` and ``devm_gpiod_get_array_optional()`` acquire
  a complete fixed array and publish its retained release action only after
  every member and allocation are complete.
* ``devm_gpiod_put()`` removes one registered managed action and releases its
  acquisition.
* ``devm_gpiod_unhinge()`` removes resource management from an acquired
  descriptor while preserving the descriptor and treating an already absent
  action as the documented ``-ENOENT`` case.
* ``devm_gpiod_put_array()`` removes the managed array action and releases
  every acquired member and the allocation.

Direct production entries also include these seven names:

* ``gpiod_find_and_request()`` holds the global GPIO-device SRCU while
  firmware lookup, shared-proxy conversion, platform fallback, request,
  configuration, and rollback run in the original order.
* ``gpiod_request_commit()`` holds the per-device SRCU across provider
  presence, requested-bit publication, line validation, provider request,
  direction observation, label publication, and failure cleanup.
* ``gpiod_request()`` validates the descriptor, acquires the provider module
  reference, publishes requested state, rolls the module reference back on
  failure, and acquires the GPIO-device reference only after success.
* ``gpiod_free_commit()`` holds the per-device SRCU, invokes the provider free
  callback before clearing request and configuration state, clears hog and
  debounce state, retires the label, and publishes the release notification.
* ``gpiod_free()`` validates and releases ownership, then drops the retained
  provider module and GPIO-device references exactly once.
* ``gpiod_configure_flags()`` publishes lookup active-low, open-drain,
  open-source, pull, bias, and transitory state, rejects conflicting pull
  combinations before provider configuration, and selects the retained
  non-notifying direction callback.
* ``gpiod_hog()`` owns the hogged bit, provider-owned request and configuration
  rollback, diagnostic reporting, and the final success publication.

The C definitions of all 28 functions are absent under the native option.
The existing ``EXPORT_SYMBOL_GPL()`` metadata remains at its original C site.
There is no public C tail-call adapter and no second native C implementation.

Ownership and ordering
----------------------

Each GPIO descriptor is one slot in ``gpio_device::descs``. A normal request
takes one provider-module reference and one GPIO-device reference only after
requested state has been published successfully. Release commits provider
state and clears descriptor configuration before dropping each retained
reference once. A provider-owned descriptor takes neither consumer reference.

The requested bit is the exclusive ownership publication. It is tested and
set while the per-device SRCU read-side section protects the current chip
pointer. Line validity and provider request happen before label publication.
Every failure removes only completed state: a provider request is followed by
its provider free callback, the requested bit is cleared, the module reference
is dropped when the commit failed, and the original error is propagated.

Provider callbacks and chip metadata are observed through the per-device SRCU.
Global GPIO-device traversal during firmware, shared-proxy, and platform lookup
uses the global device SRCU. Provider removal withdraws the chip pointer and
synchronizes the matching SRCU before provider memory disappears. Rust owns
which operations hold either SRCU but does not replace their primitives.

Labels use the existing descriptor-label SRCU. A replacement publishes the new
label before retiring the previous one through ``call_srcu()``. Final release
publishes null and retires the last non-null label. Rust owns allocation,
replacement, retirement, and final-release selection; the RCU callback ABI is
retained.

Configuration state is published in the original order: lookup active-low,
open-drain and enforced open-drain warning, open-source, pull/bias selection,
transitory state, then retained direction input or output without notification.
Conflicting pull flags fail before configuration callbacks. Request and
configuration notifications occur only after the complete transition succeeds.

Fixed arrays create one zeroed allocation for the public descriptor slots.
Acquisition and release move forward. The first member can add retained
fast-path metadata for bitmaps and a single chip; membership, hardware order,
active-low, and open-drain/open-source conditions can remove mask bits or
disable the fast path without changing the public array. The current member is
counted before a growth failure, so rollback releases the full acquired
prefix, including the member whose request just succeeded. Overflow, fast-path
allocation, realloc, acquisition, and publication failures free exactly what
was retained.

Managed entries allocate no new public layout. A single descriptor or array
publishes its existing devres action only after acquisition succeeds. A failed
action add releases the complete acquisition, while device teardown invokes
the retained callback into the direct Rust put entry. ``devm_gpiod_unhinge()``
removes only the action and preserves the descriptor for its new owner.

Hog state is serialized through the hogged and requested bits under the
per-device SRCU. Rust owns ordering between hog publication, provider-owned
request, configuration failure rollback, and final clearing during release.
Firmware hog parsing and provider-removal iteration retain their C policy.

Shared layouts
--------------

The exact private C layouts moved unchanged into
``include/linux/gpio-descriptor-state-rust.h`` and are generated into Rust
bindings:

* ``struct gpio_device`` contains the device, char device, provider chip
  pointer, descriptor array, valid mask, descriptor-label SRCU, notification
  state, per-device SRCU, and optional pin-range link.
* ``struct gpio_desc`` contains the provider pointer, flag word, RCU label
  pointer, optional dynamic-fwnode hog pointer, and optional debounce period.
* ``struct gpio_desc_label`` contains the RCU head and flexible label string.
* ``struct gpio_array`` retains the descriptor pointer, size, selected device,
  get mask, set mask, and flexible invert mask.
* ``struct gpio_chip_guard`` projects the provider pointer, locked chip
  pointer, and SRCU index used by the original state machine.

Public ``struct gpio_descs``, ``struct gpio_chip``, provider operation tables,
lookup and direction flag values, and prototypes remain authoritative in
``include/linux/gpio/consumer.h``, ``include/linux/gpio/driver.h``, and
``include/linux/gpio/machine.h``. Rust does not define parallel layouts.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Provider registration and device allocation remain complete C entries.
  They own provider lifetime, chip registration, device teardown, character
  device setup, and provider-removal ordering.
* Firmware, software-node, ACPI, platform lookup, shared-proxy registration,
  and lookup-table mutex policy remain C. Rust calls only the completed lookup
  primitives and owns when lookup results are requested, configured, or
  rolled back.
* Provider request, free, direction, and configuration callback ABI remains
  in ``struct gpio_chip``. Rust owns callback selection and every state
  transition around those callbacks.
* Post-acquisition direction and value get/set, debounce and configuration
  accessors, consumer-name and active-low accessors, IRQ mapping, character
  device, sysfs, and pinctrl remain complete C public state machines. They
  operate on an already acquired descriptor and do not create or destroy its
  ownership.
* SRCU, RCU, module-reference, device-reference, flag, bitmap, raw notifier,
  error-pointer, allocation, reallocation, and final-free primitives remain C
  helpers. Rust owns sequencing and rollback around them.
* Descriptor-label RCU callback, devres release callbacks, and devres
  lookup/add/remove primitives remain C ABI shims into direct Rust entries.
* Diagnostics keep their exact message sites and format helpers while Rust
  owns when each success, failure, rollback, or warning is emitted.
* GPL-only export metadata and the complete inverse-configuration C fallback
  remain C. C-only constructs the same independent implementation with no
  Rust migration object.

Retained helpers
----------------

The native implementation retains exactly 74 unexported C helpers with the
``rust_helper_gpio_descriptor_`` prefix. Declarations are in
``include/linux/gpio-descriptor-state-rust.h``; definitions are in
``drivers/gpio/gpiolib.c`` and ``drivers/gpio/gpiolib-devres.c``.

* Six pointer, descriptor-validation, and context helpers retain
  ``IS_ERR()``, ``IS_ERR_OR_NULL()``, ``PTR_ERR()``, ``ERR_PTR()``,
  ``validate_desc()``, and ``might_sleep()``:
  ``rust_helper_gpio_descriptor_ptr_is_err()``,
  ``rust_helper_gpio_descriptor_ptr_is_err_or_null()``,
  ``rust_helper_gpio_descriptor_ptr_err()``,
  ``rust_helper_gpio_descriptor_err_ptr()``,
  ``rust_helper_gpio_descriptor_validate_desc()``, and
  ``rust_helper_gpio_descriptor_might_sleep()``.
* Nine SRCU, module-reference, and GPIO-device-reference helpers retain source
  lock and unlock, chip dereference, and both consumer reference primitives:
  ``rust_helper_gpio_descriptor_devices_srcu_lock()``,
  ``rust_helper_gpio_descriptor_devices_srcu_unlock()``,
  ``rust_helper_gpio_descriptor_device_srcu_lock()``,
  ``rust_helper_gpio_descriptor_device_srcu_unlock()``,
  ``rust_helper_gpio_descriptor_device_chip()``,
  ``rust_helper_gpio_descriptor_try_module_get()``,
  ``rust_helper_gpio_descriptor_module_put()``,
  ``rust_helper_gpio_descriptor_gpio_device_get()``, and
  ``rust_helper_gpio_descriptor_gpio_device_put()``.
* Five flag helpers retain single-word read, write, set, clear, and atomic
  test-and-set:
  ``rust_helper_gpio_descriptor_flags_read()``,
  ``rust_helper_gpio_descriptor_flags_write()``,
  ``rust_helper_gpio_descriptor_flags_set()``,
  ``rust_helper_gpio_descriptor_flags_clear()``, and
  ``rust_helper_gpio_descriptor_flags_test_and_set()``.
* Five label, debounce, and hog publication helpers retain allocation, RCU
  replacement and retirement, debounce clearing, and dynamic hog clearing:
  ``rust_helper_gpio_descriptor_label_alloc()``,
  ``rust_helper_gpio_descriptor_label_publish()``,
  ``rust_helper_gpio_descriptor_label_retire()``,
  ``rust_helper_gpio_descriptor_debounce_clear()``, and
  ``rust_helper_gpio_descriptor_hog_clear()``.
* Fifteen provider-operation helpers retain presence checks and exact callback
  or descriptor-operation ABI:
  ``rust_helper_gpio_descriptor_chip_has_request()``,
  ``rust_helper_gpio_descriptor_chip_request()``,
  ``rust_helper_gpio_descriptor_chip_has_free()``,
  ``rust_helper_gpio_descriptor_chip_free()``,
  ``rust_helper_gpio_descriptor_chip_has_get_direction()``,
  ``rust_helper_gpio_descriptor_desc_get_direction()``,
  ``rust_helper_gpio_descriptor_chip_line_is_valid()``,
  ``rust_helper_gpio_descriptor_desc_hwgpio()``,
  ``rust_helper_gpio_descriptor_chip_get_desc()``,
  ``rust_helper_gpio_descriptor_desc_gpio_device()``,
  ``rust_helper_gpio_descriptor_desc_is_active_low()``,
  ``rust_helper_gpio_descriptor_desc_set_transitory()``,
  ``rust_helper_gpio_descriptor_desc_direction_input_nonotify()``,
  ``rust_helper_gpio_descriptor_desc_direction_output_nonotify()``, and
  ``rust_helper_gpio_descriptor_line_notify()``.
* Thirteen diagnostic helpers retain the original messages and warning
  formatting while Rust selects when they run:
  ``rust_helper_gpio_descriptor_debug_request_status()``,
  ``rust_helper_gpio_descriptor_warn_enforced_open_drain()``,
  ``rust_helper_gpio_descriptor_error_multiple_pull()``,
  ``rust_helper_gpio_descriptor_debug_no_flags()``,
  ``rust_helper_gpio_descriptor_debug_hogged()``,
  ``rust_helper_gpio_descriptor_debug_lookup_platform()``,
  ``rust_helper_gpio_descriptor_debug_no_consumer()``,
  ``rust_helper_gpio_descriptor_error_setup()``,
  ``rust_helper_gpio_descriptor_debug_non_exclusive()``,
  ``rust_helper_gpio_descriptor_error_own_desc_get()``,
  ``rust_helper_gpio_descriptor_error_own_desc_setup()``,
  ``rust_helper_gpio_descriptor_error_hog()``, and
  ``rust_helper_gpio_descriptor_debug_array()``.
* Six lookup helpers retain firmware/platform lookup, descriptor counting,
  shared-proxy registration, and device-to-fwnode/name access:
  ``rust_helper_gpio_descriptor_count()``,
  ``rust_helper_gpio_descriptor_dev_fwnode()``,
  ``rust_helper_gpio_descriptor_dev_name()``,
  ``rust_helper_gpio_descriptor_lookup_fwnode()``,
  ``rust_helper_gpio_descriptor_lookup_platform()``, and
  ``rust_helper_gpio_descriptor_shared_add_proxy_lookup()``.
* Eight allocation and bitmap helpers retain zeroed allocation, reallocation
  and final free, word-count conversion, mask operations, and mask fullness:
  ``rust_helper_gpio_descriptor_alloc()``,
  ``rust_helper_gpio_descriptor_realloc_zero()``,
  ``rust_helper_gpio_descriptor_free()``,
  ``rust_helper_gpio_descriptor_bits_to_longs()``,
  ``rust_helper_gpio_descriptor_bitmap_set()``,
  ``rust_helper_gpio_descriptor_bit_set()``,
  ``rust_helper_gpio_descriptor_bit_clear()``, and
  ``rust_helper_gpio_descriptor_bitmap_full()``.
* Seven device-resource and warning helpers retain single/array action
  publication, presence, release, removal, and warning return semantics:
  ``rust_helper_gpio_descriptor_devm_add_single()``,
  ``rust_helper_gpio_descriptor_devm_add_array()``,
  ``rust_helper_gpio_descriptor_devm_is_single_added()``,
  ``rust_helper_gpio_descriptor_devm_release_single()``,
  ``rust_helper_gpio_descriptor_devm_release_array()``,
  ``rust_helper_gpio_descriptor_devm_remove_single()``, and
  ``rust_helper_gpio_descriptor_warn_on()``.

No helper chooses acquisition order, ownership, configuration order, array
geometry, rollback direction, publication, or final release. Native and
Production C objects define exactly these 74 helpers, and Rust uses every
declaration. Fallback, non-direct KASAN, and C-only objects define none.

Failure injection
-----------------

Four native KUnit control entries are unexported:

* ``rust_gpio_descriptor_test_reset()`` resets every stage count, consumed
  failure count, and armed injection.
* ``rust_gpio_descriptor_test_count()`` reads a bounds-checked stage count.
* ``rust_gpio_descriptor_test_failure_count()`` reads the consumed-injection
  count.
* ``rust_gpio_descriptor_test_fail_next()`` arms one native failure stage.

The five native one-shot failures are provider-module acquisition, descriptor
label allocation, fixed-array allocation, fast-path array growth, and devres
action publication. Each returns the matching error, rolls back completed
state, and permits successful recovery. The fast-path growth case specifically
proves that the member whose request succeeded is included in the released
prefix.

KUnit isolation
---------------

The focused suite is ``gpio-descriptor-state``. Its nine native cases are:

1. Normal lookup, request, configuration, label publication and replacement,
   provider callback ordering, notification, and release.
2. Configuration failure rollback, provider free, request clearing, and
   immediate reacquisition.
3. Fixed-array order, fast-path masks and metadata, growth rollback, optional
   acquisition, and final release.
4. Provider-owned acquisition, hog publication, conflict behavior, failure
   rollback, and final own-descriptor release.
5. Device-managed single and array publication, explicit release, unhinge,
   failed action publication, and complete acquisition release.
6. Provider detach with a live consumer descriptor, stale ownership behavior,
   and final release without inventing a provider callback.
7. Four-worker SMP4 request and release contention over shared descriptor
   slots, with request/free callback conservation.
8. Direct-entry observation across all 28 production entries and allocation,
   provider, label, growth, rollback, devres, and release stages.
9. All five injected failures, completed-prefix rollback, immediate recovery,
   and final resource conservation.

The first seven cases run with the complete C Fallback. The direct-entry and
failure cases exist only when Rust is selected. Software-node fixtures attach
provider and consumer nodes through the complete device-node lifecycle API, so
fixture registration, provider removal, and KUnit actions each balance their
own lifetime. The four-worker case performs 64 request/release rounds per
worker and skips only when fewer than four CPUs are online.

The exact focused selector is:

.. code-block:: text

   kunit.filter_glob=gpio-descriptor-state

The exact failure-only selector is:

.. code-block:: text

   kunit.filter_glob=gpio-descriptor-state.gpio_descriptor_test_case_failure_rollback

The four exact adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=gpio-swnode-lookup
   kunit.filter_glob=gpio-swnode-probe-order
   kunit.filter_glob=gpio-unbind-with-consumers
   kunit.filter_glob=gpio-swnode-hog

The adjacent configuration enables the existing ``CONFIG_GPIO_KUNIT`` suites
and disables this package's focused KUnit option.

Fallback and C-only isolation
-----------------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all 28
state entries: 21 GPL-only public entries and seven unexported internal
entries. Retained lookup, hog, unregistration, and consume paths call those
same-named C internal entries. Fallback and non-direct KASAN Rust objects
define no package entry, helper, or test control. C-only has no Rust kernel
migration object. Fallback and C-only C objects define no package helper.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable all
seven common behavior cases while keeping the native definition absent. The
C-only test build has no Rust object. The focused KUnit source is a retained C
test ABI that observes public behavior and, only with a native Rust build,
checks stage counts and consumes injected controls.

Export and external-module ABI
------------------------------

The 21 migrated public entries retain their original ``EXPORT_SYMBOL_GPL``
class, prototype, and empty namespace. Export metadata remains outside the
implementation switch, so Native and complete C Fallback use the same symbol.
The seven internal entries, 74 helpers, and four test controls are unexported
in every build class.

External GPL modules resolve all 21 migrated public entries, retain the public
``struct gpio_descs`` and GPIO descriptor/flag layouts, and compile against
the unchanged public prototypes. Proprietary modules reject all 21 entries.
Both license classes reject the seven internal entries, every helper, and
every control because none appears in ``vmlinux.symvers``. No export class is
widened, relaxed, or duplicated.

Validation
----------

Validation requires eight formal ``LLVM=1 W=1`` builds: Native, Fallback,
C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with ``PROVE_LOCKING`` and
``LOCKDEP``, and Production. Auxiliary Fallback-test, C-only-test,
KASAN-test, and adjacent trees use distinct output directories.

Native, KASAN Native, KCSAN, and PREEMPT_RT focused suites run at SMP4 and
SMP1. Fallback-test, C-only-test, and KASAN-test run the seven complete C
behavior cases at SMP4 and SMP1. The failure-only matrix selects exactly
``gpio_descriptor_test_case_failure_rollback`` in all four native build
classes at both CPU counts. The four adjacent suites run at SMP4 and SMP1.
All eight formal builds attempt startup with KUnit disabled or absent, and
only the established missing-root panic may terminate startup.

The package also requires strict 2048-byte KASAN frame and 4096-byte
restoration checks, object-role and helper counts, direct-definition and
disassembly ownership, retained adapter isolation, external-module ABI
probes, Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
checkpatch, ``git diff --check``, commit-email format checks, and seven
negative gates for wrong export class, wrong helper count, wrong helper
prefix, Rust definition in Fallback, missing C fallback body, missing Native
direct definition, and malformed record.

The final validation pass used the source suffix ``final-3``. All eight formal
package-object gate builds passed ``LLVM=1 W=1`` with zero warning or error
diagnostics and produced ``bzImage``: Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production. The four auxiliary
Fallback-test, C-only-test, KASAN-test, and adjacent trees were also rebuilt
from the final source. Unrelated cold-tree diagnostics are outside package
evidence; the accepted build proof is the forced rebuild of every A4 object in
the eight formal logs.

Strict 2048-byte frame builds passed for KASAN, KASAN Native, and KASAN-test.
Restoring ``FRAME_WARN=4096`` produced objects byte-identical to the final
baseline. Focused Native, KASAN Native, KCSAN, and PREEMPT_RT suites passed
9/9 at SMP4 and 8 tests plus the expected one concurrency skip at SMP1.
Fallback-test, C-only-test, and KASAN-test passed 7/7 at SMP4 and 6 tests plus
one expected skip at SMP1. All eight failure-only boots selected exactly
``gpio_descriptor_test_case_failure_rollback`` and returned to the passing
state. The adjacent lookup and probe-order suites passed 2/2, the single-case
unbind suite passed 1/1, and the hog suite passed 3/3 at both SMP4 and SMP1.
All 16 startup boots reached only the expected missing-root panic.

Object, disassembly, and export audits passed with 224 entry instances, 370
helper instances, 16 control instances, and four KUnit objects across the
eight formal builds. Native and Production each define 28 direct Rust entries,
the C objects retain all 67 GPIO-library and seven device-resource helpers,
and Fallback, non-direct KASAN, and C-only each retain 28 complete direct C
bodies. All 74 helpers are declared, defined, and used; helpers outside the
recorded prefix, unreferenced helpers, and public C tail-call adapters are
zero. External-module ABI probes passed 30/30 for Native, Fallback, and
Production, including GPL success, proprietary rejection, private-symbol
rejection, and public layout and prototype compatibility.

Native and Production Clippy passed after correcting the final C-string
handling and leaving one width-sensitive checked conversion explicitly
annotated. Their restored normal Rust objects are byte-identical to the
baselines. Production Rustdoc exited successfully without diagnostics.
Focused ``SPHINXDIRS=rust htmldocs`` exited successfully; its only warning was
the repository baseline ``../process/kernel-docs`` reference. Rustfmt, new-file
clang-format, changed-hunk clang-format, and ``git diff --check`` reported no
differences. Strict checkpatch reported 0 errors, 0 warnings, and 23 retained
checks for multiline expressions whose opening parenthesis is required by the
repository clang-format style. Seven negative gates rejected every malformed
record, helper-count, helper-prefix, export-class, missing-body, and
Fallback-definition mutation as expected.

Validation also corrected a real array rollback leak in the complete C
fallback: when fast-path ``krealloc()`` failed after the current member had
been acquired and stored, the old body freed the allocation without counting
that member in ``ndescs``. Native Rust and the C fallback now both count the
member before final rollback. The SMP4 test worker uses the system per-CPU
workqueue, so focused logs retain no deprecated-workqueue warning.

The strict package record is ``w8-gpio-descriptor-state-record.json`` from
``rust-migration-gate-record/v1``. Post-commit package validation retains only
the expected Stage A gate-commit failure: Stage A is created after A1 through
A6 complete.

Risk
----

A layout or flag-value defect can corrupt descriptor ownership, array
metadata, provider ABI, or the public descriptor array. A publication or
reference defect can expose requested state before provider ownership is ready,
double-drop a module or device reference, retire a live label, or clear state
after a concurrent provider withdrawal.

A configuration defect can publish partial pull, bias, drain, or direction
state, omit a rollback callback, or reverse required setup ordering. An array
defect can omit the current acquired member from rollback, free a reallocated
pointer twice, retain wrong fast-path masks, or release members outside fixed
order. A managed or hog defect can attach an incomplete devres record, drop an
owned descriptor too early, resurrect a failed hog bit, or make Native and
complete C behavior diverge.

Review conditions
-----------------

* Reopen this boundary only if descriptor, provider, array, label, or
  notification layouts change; provider SRCU or descriptor-label RCU rules
  change; module/device reference ownership changes; the provider callback or
  devres ABI changes; or lookup and notification ownership moves out of the
  accepted boundary.
* Reopen a retained helper row only when Rust can own its named primitive,
  layout access, lock, allocator, callback, or ABI operation without changing
  C ownership, concurrency, or final-release semantics.
* Reopen exclusion of provider registration, firmware/platform lookup,
  post-acquisition operations, and user interfaces only when their persistent
  state can form a closed ownership domain independent of the retained
  descriptor policy.

Exit condition: Remove a retained boundary row only when Rust can own its
named contract without changing the C ABI, SRCU and RCU guarantees, reference
ownership, or final-release timing. This package exits only when Native, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust objects directly
define all 28 entries; their C objects retain exactly 74 justified helpers;
Fallback, non-direct KASAN, and C-only retain all 28 complete C bodies; and
the eight formal and four auxiliary builds, focused and failure matrices,
adjacent regression, startup, object, disassembly, strict-frame,
external-module, lint, documentation, and negative gates pass.
