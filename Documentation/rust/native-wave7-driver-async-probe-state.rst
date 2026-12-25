.. SPDX-License-Identifier: GPL-2.0

Wave 7 native driver asynchronous-probe state
=============================================

Scope
-----

This package moves asynchronous-probe policy selection, matching scans,
scheduling admission, completion, reference ownership, and retry state into
native Rust.

``CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE`` depends on ``RUST`` and is enabled by
default. Disabling this option restores complete C implementations. C-only
builds disable the Rust migration.

Rust directly defines these ten production entries:

* ``save_async_options()``
* ``driver_allows_async_probing()``
* ``__device_attach_driver()``
* ``__device_attach_async_helper()``
* ``__device_attach()``
* ``device_attach()``
* ``device_initial_probe()``
* ``__driver_attach_async_helper()``
* ``__driver_attach()``
* ``driver_attach()``

The public ``device_attach()`` and ``driver_attach()`` entries retain their
GPL-only exports. The eight internal entries remain unexported.

This package integrates with the native synchronous probe and deferred-probe
state from Wave 6. It preserves the direct ``really_probe()`` calls, deferred
queue admission, device and parent locking, and callback ABI.

Ownership
---------

Rust owns boot-option storage policy, preferred, forced, command-line,
default, and module asynchronous-probe admission, synchronous-first and
asynchronous-second scans, driver-side asynchronous-slot admission,
occupied-slot rejection, stale-device rejection, scheduling-failure retry,
extra device-reference ownership, completion order, and final reference
release.

Rust also owns the ``subsys_private`` reference lifetime during initial probe.
It holds the acquired bus-subsystem reference across both attachment passes
and releases it on every return path.

C retains the shared device, driver-private, device-private, subsystem,
module, and callback layouts. C also retains device and parent locks,
reference operations, bus iteration, match callbacks, probe callbacks,
deferred-probe admission, runtime-PM operations, asynchronous scheduling,
diagnostics, and complete fallback bodies.

Call composition
----------------

``save_async_options()`` measures the boot-option value, reports an overlong
list, stores the names, parses the wildcard policy, publishes the option
default, and returns one.

``driver_allows_async_probing()`` reads the driver probe type. A preferred
asynchronous type admits asynchronous probing. A forced synchronous type
rejects it. The default and remaining types compare the command-line driver
and wildcard policy first, then use the module request policy.

``__device_attach_driver()`` calls the retained driver-match callback. A
deferred match records the device, enables a later match, adds the device to
the deferred queue, and returns the deferred error. A negative match records
the diagnostic and returns the error. A positive match records whether an
asynchronous driver exists and uses the requested scan mode before it calls
the retained probe callback.

``__device_attach()`` locks the device and checks its dead and driver state.
A dead device stops without a probe. A bound device returns one. A driver
without a completed binding retries physical binding and clears a failed
publisher. An unbound device holds the parent runtime-PM reference and scans
drivers with the synchronous preference. If that scan finds no synchronous
match and asynchronous probing is allowed, Rust logs the choice, acquires an
extra device reference, and unlocks the device before scheduling.

If asynchronous scheduling fails, Rust releases the extra reference and
returns two to request one synchronous retry. A successful schedule transfers
the extra reference to the asynchronous callback.

``device_attach()`` calls ``__device_attach()`` without asynchronous
scheduling.

``device_initial_probe()`` acquires the bus ``subsys_private`` reference and
checks ``drivers_autoprobe``. An enabled bus runs the synchronous-capable
attachment pass and then a synchronous retry when the first pass returns two.
Rust releases the subsystem reference after both passes. A missing subsystem
returns without a reference.

``__device_attach_async_helper()`` consumes the scheduler reference. Under
the driver-pair lock, Rust rejects a dead device or a device that gained a
driver during the delay and releases its reference. A live device holds the
parent runtime-PM reference, scans asynchronous-capable drivers, records
completion, requests device runtime-PM idle, releases the parent reference,
unlocks, and releases the scheduler reference.

``__driver_attach_async_helper()`` consumes an admitted async-driver slot.
Rust obtains the driver-pair lock, reads and clears the slot, probes the pair,
unlocks, records completion, and releases the scheduler reference.

``__driver_attach()`` calls the retained driver-match callback and preserves
deferral and error ordering. A matching asynchronous driver obtains the
device lock, publishes the async-driver slot and extra device reference only
when both the driver and async slots are empty, releases the device lock on
every slot state, and schedules only after admission succeeds. A matching
synchronous driver obtains the device-pair lock, probes, unlocks, and returns.

``driver_attach()`` visits the bus devices with the retained callback adapter
and the live driver.

Retained helpers
----------------

The package adds 42 unexported helpers with the
``rust_helper_driver_async_probe_`` prefix. The package header declares all
42 helpers.

Six helpers expose boot-option length, warning, storage, parsing, default
read, and default publication. Seven expose driver probe type, name, module
policy, match, can-match state, and match diagnostics. Seven expose driver
and device iteration, probe, schedule, completion, and asynchronous
diagnostics.

Three helpers retain bus-subsystem lookup, the ``drivers_autoprobe`` field,
and subsystem reference release. They let Rust hold the acquired reference
across a transaction without reading or changing the private layout.

Ten helpers expose device parent, dead, driver, bound, binding, reference,
and async-slot state. Four expose device and device-pair locks. Three expose
runtime-PM operations. Two expose asynchronous scheduling.

The helpers do not select policy, scan order, slot admission, retry state,
reference ownership, completion order, or fallback choice.

All eight formal build classes compile the selected boundary. The five Rust
direct classes retain all 42 helpers in their C objects. Fallback,
non-direct KASAN, and C-only retain no package helper.

Failure behavior
----------------

Native Rust exposes ten failure gates, one for each production entry. Each
gate stops before the owned action:

* Boot-option storage and policy selection return a zero or false result.
* Device and driver scan callbacks return zero before matching or probing.
* Public and internal attachment entries return zero before attachment.
* Asynchronous callbacks stop before consuming or releasing scheduler state.
* Initial probing stops before acquiring the subsystem reference.

The focused failure case invokes all ten gates and verifies the exact failure
count. The occupied-driver case registers a second asynchronous driver after
a synchronous driver has bound the device. It verifies that the original
driver remains published, no second probe starts, the async slot stays empty,
and the device lock is not held after the scan returns.

The synchronous scheduling-failure case forces ``async_schedule_dev_nocall()``
to fail. It verifies one extra-reference release, one synchronous retry, and
one successful binding.

KUnit isolation
---------------

``CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST`` registers the
``driver-async-probe-state`` suite.

The nine common cases run with Rust or C:

1. Preferred, forced, command-line, wildcard, and module policy.
2. Synchronous attachment, binding, and no-match behavior.
3. Device-side asynchronous two-pass completion.
4. Driver-side async-slot publication and completion.
5. Occupied-driver rejection and device-lock release.
6. Scheduling-failure synchronous retry.
7. Deferred-match queue admission.
8. Dead-device rejection.
9. Four workers with 64 attachment iterations each.

Two native-only cases cover all ten failure gates and the exact entry order
for device attachment, initial probing, and driver attachment.

The KUnit object is
``lib/tests/test_driver_async_probe_state.o``. The eight Rust controls use
the ``rust_driver_async_probe_state_test_`` prefix. They exist only in native
builds with the focused test option.

One unexported KUnit-only C bridge queries policy, slot, and deferred state,
sets dead state, and forces scheduling failure. It exists only with the
focused test option.

The tests use a registered test bus, real devices, drivers, locks, deferred
state, runtime-PM state, and asynchronous callbacks. The SMP4 case starts four
coordinated workers. The SMP1 case skips that concurrency case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all ten
entries. Their C objects contain no package helper. C-only has no Rust
migration object. Fallback and non-direct KASAN Rust objects define no package
production entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable
the nine common behavior cases. They retain complete C bodies, enable no
package Rust definition, and use the same KUnit-only bridge.

Both public entries remain GPL-only. All eight internal entries, 42 helpers,
eight controls, and one KUnit bridge remain unexported. No helper, control,
or bridge enters a formal ``vmlinux.symvers``.

Risk
----

A policy defect can admit a forced-synchronous driver, reject a preferred
driver, misread a wildcard, or ignore a module request. A scan defect can
probe an asynchronous driver during the synchronous pass, skip a
synchronous retry, or change deferred and error order.

A slot defect can publish an async driver while a bound driver exists,
overwrite an admitted slot, schedule after rejected admission, or retain the
device lock. A reference defect can leak or double-release a device,
parent runtime-PM reference, scheduler reference, or subsystem reference.

A completion defect can probe a dead or newly bound stale device, request
runtime-PM idle at the wrong point, record completion before release, or
schedule after the device unlock.

A boundary defect can export an internal entry, drop a GPL class, expose a
helper or control, disable asynchronous scheduling, or leave C fallback
incomplete.

Exit condition: Rust directly defines all ten production entries and owns
policy, matching order, asynchronous admission, scheduling, retry, reference
ownership, completion, and lock release. C retains only the named layouts and
primitives, with complete Fallback, non-direct KASAN, and C-only
implementations. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production must
pass symbol, focused, fallback, adjacent, strict-frame, startup, disassembly,
lint, documentation, external-module, and package gates.

Validation
----------

Eight final ``LLVM=1 W=1`` builds and three auxiliary test builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT pass 11
cases at SMP4 and ten cases with one expected skip at SMP1. Auxiliary
Fallback, C-only, and KASAN test trees pass nine cases at SMP4 and eight
cases with one expected skip at SMP1. The 14 focused runs select 142 cases,
pass 135, and skip the seven expected SMP1 concurrency cases. Two additional
KCSAN rounds and one RT repeat pass 33 cases.

All 16 startup checks reach only the expected missing-root panic. Adjacent
driver-core, component, probe, device-link, deferred-probe, attribute-group,
and lifecycle suites pass 67 cases.

Strict 2048-byte stack-frame checks pass in KASAN, KASAN Native, and
KASAN-test. Restored 4096-byte objects match their baselines byte for byte.

The object audit confirms 110 production-entry instances with 7519
instructions, 210 helper instances with 1819 instructions, 32 isolated
control instances with 249 instructions, and seven KUnit-only C bridge
instances with 673 instructions.

Every formal ``vmlinux.symvers`` preserves the two GPL-only exports and
contains none of the eight internal entries, 42 helpers, eight controls, or
one bridge. Thirty external-module probes across Native, Fallback, and
Production allow GPL modules to resolve ``device_attach()`` and
``driver_attach()``, reject proprietary use, and reject both GPL and
proprietary modules for every internal entry, helper, control, and bridge.
Clippy, Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``,
commit-email checkpatch, and seven negative package gates pass.
