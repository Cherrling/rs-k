.. SPDX-License-Identifier: GPL-2.0

Wave 6 driver probe state
=========================

Scope
-----

This package moves the matched device and driver probe state to Rust.
It directly defines ``really_probe()``.

Rust owns probe admission, forced and dependency deferral, resource
validation, driver assignment, pinctrl and DMA ordering, activation, driver
callback invocation, callback-error normalization, sysfs and group publication,
debug test-remove rebind, failure cleanup, final sync, and bind publication.

C retains device, driver, bus, power-domain, pinctrl, DMA, sysfs, notification,
lock, reference, and logging layouts and primitives.
It also retains the complete fallback and the public device attachment
functions that call this selected probe state.

Ownership
---------

The direct production entry is ``really_probe()``.
The native Rust object defines it. The native C device-core object does not.
Fallback and C-only configurations retain it as a local C function.

The package adds 26 narrow helpers.
Each helper performs one layout read, field write, callback, logging,
notification, runtime-PM, sysfs, pinctrl, DMA, cleanup, or publication
operation.
A helper does not select a cleanup path, normalize a callback error, repeat a
test-remove probe, or decide the final probe result.

The production entry, helpers, test controls, and KUnit suite remain
unexported through ``rust_unexported_symbols`` in ``rust/Makefile``.

Failure state
-------------

Rust keeps the probe failure state in one ordered transition:

1. Check forced deferral and supplier dependencies.
2. Reject pre-existing devres resources.
3. Bind pins and configure DMA.
4. Publish driver sysfs state and activate the power domain.
5. Invoke the bus or driver probe callback.
6. Normalize callback errors and unwind resources in reverse order.
7. Add device groups and the synchronized-state attribute.
8. Repeat the bind once when debug driver removal is enabled.
9. Publish the successful bind after final sync.

A callback error is returned as a positive inverted error.
An error observed with an ``-EAGAIN`` supplier result becomes
``-EPROBE_DEFER``.
An existing ``-EPROBE_DEFER`` remains unchanged.

Focused KUnit
-------------

``CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST`` registers the
``driver_probe_state`` suite.

Native configurations run eight cases.
Coverage includes successful and deferred normalization, ordinary callback
errors, cleanup masks for each rollback point, one-shot failure injection,
stage counters, counter reset, and four concurrent observers.
The one-shot failure control is consumed by the first matching stage.

Validation
----------

Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
production configurations passed ``LLVM=1 W=1`` builds.

The focused suite passed at SMP1 and SMP4 in Native, KASAN, KCSAN, and RT.
Each configuration passed eight cases per CPU.

The existing device-model adjacent suites ran in every test configuration:

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1
     - SMP4
   * - ``driver-lifecycle``
     - 5
     - 5
   * - ``device-lifecycle``
     - 7
     - 7
   * - ``bus-lifecycle``
     - 3
     - 3
   * - ``platform-device-match``
     - 1
     - 1
   * - Each CPU count
     - 16
     - 16

Native, fallback, C-only, KASAN, KCSAN, and RT each passed 32 adjacent
cases. The focused and adjacent matrices selected 256 cases and passed all 256.
No run reported a failure or a sanitizer, data-race, lock, RCU, atomic, or
interrupt-context diagnostic.

The production image keeps ``CONFIG_KUNIT=n``.
It started at SMP1 and SMP4 and reached the expected missing-root-filesystem
panic.

Symbol audit
------------

The native Rust object defines ``really_probe``.
The native C device-core object has no definition for it.
Fallback and C-only device-core objects define ``really_probe`` as a local
symbol.

The C object has relocations from ``__driver_probe_device()`` and
``really_probe_debug()`` to the Rust entry.
The production entry, 26 helpers, test controls, and KUnit suite remain absent
from ``vmlinux.symvers``.

Risks
-----

The admission risk is a device that probes before its registration or
dependency state is ready. The deferral risk is a lost ``-EPROBE_DEFER`` or a
best-effort dependency error that does not defer.

The rollback risk is a sysfs attribute, DMA mapping, power domain, or device
link that remains active after a later stage fails. The retry risk is a
test-remove path that publishes success before the second bind.

The callback risk is an inverted error with the wrong sign or a callback that
observes a different device and driver layout. The export risk is a helper or
test control that becomes visible to modules.

The exit condition is one direct production definition, a complete C fallback,
and a clean focused, adjacent, diagnostic, symbol, ABI, and production boot
matrix.
