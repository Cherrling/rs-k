.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage L gate
===================

Scope
-----

Stage L closes the component framework, generic power domains, device
uevents, firmware loading, device attribute groups, and asynchronous probe
state.

The stage contains six mandatory production packages that directly define
their selected production entries in Rust.
Each package retains complete C fallback and C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - L1
     - ``component-framework-state``
     - ``3c2d1df1a143cfd3d0d07acfa6e30d5b793c6dde``
   * - L2
     - ``power-domain-state``
     - ``b370dfd5e602a1ba3f9fb251556cb8f32ec7bc70``
   * - L3
     - ``device-uevent-state``
     - ``ac73a079dea16e4342131aee2045da5c763efd88``
   * - L4
     - ``firmware-load-state``
     - ``418da0b5b410754b3caa82c308df4dfaec1e4983``
   * - L5
     - ``device-attribute-group-state``
     - ``4deb178535bf1be702cb966a2efc113a7b7e6ae1``
   * - L6
     - ``driver-async-probe-state``
     - ``8d40eb6bc199f759ad8deb7a4ce3f4d9327b30ab``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 93 production entries.
Their package C objects retain 359 named ``rust_helper_*`` helpers.

* L1 defines fourteen component-framework entries and adds 49
  ``rust_helper_component_framework_*`` helpers.
  It adds seven Rust KUnit controls.
* L2 defines fourteen power-domain entries and adds 55
  ``rust_helper_power_domain_*`` helpers.
  It adds seven Rust KUnit controls, seven unexported internal entry bridges,
  and one KUnit-only C bridge.
* L3 defines six device-uevent entries and adds 83
  ``rust_helper_device_uevent_*`` helpers.
  It adds nine Rust KUnit controls and two KUnit-only C bridges.
* L4 defines 30 firmware-loader entries and adds 79
  ``rust_helper_firmware_load_*`` helpers.
  It adds eight Rust KUnit controls and ten KUnit-only C bridges.
* L5 defines nineteen sysfs and device attribute-group entries and adds 51
  ``rust_helper_device_attr_group_*`` helpers.
  It adds eight Rust KUnit controls and one KUnit-only C bridge.
* L6 defines ten asynchronous-probe entries and adds 42
  ``rust_helper_driver_async_probe_*`` helpers.
  It adds eight Rust KUnit controls and one KUnit-only C bridge.

The 47 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 359-helper production boundary.
The package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
Production, Fallback, KASAN, and C-only expose no package KUnit controls.

Rust owns component matching and bind rollback; power-domain attachment,
counts, transitions, and release; uevent assembly, filtering, and delivery
selection; firmware lookup, waits, abort, fallback, and timeout restoration;
attribute visibility, ordering, rollback, and devres ownership; and
asynchronous-probe policy, slots, scheduling, retry, and reference release.

C retains device, driver, bus, component, PM-domain, kobject, firmware,
attribute, kernfs, devres, subsystem, module, and callback layouts.
C also retains locks, references, lists, completion, allocation, callbacks,
runtime PM, usermode-helper calls, asynchronous scheduling, filesystem and
sysfs operations, architecture and firmware-delivery primitives,
diagnostics, and complete fallback bodies.

The original export classes remain unchanged.
The 93 selected entries contain two ordinary exports, 41 GPL-only exports,
and 50 unexported entries.

* L1 keeps two ordinary exports and twelve GPL-only exports.
* L2 keeps fourteen GPL-only exports.
* L3 keeps two GPL-only exports and four unexported entries.
* L4 keeps all 30 entries unexported.
* L5 keeps eleven GPL-only exports and eight unexported entries.
* L6 keeps two GPL-only exports and eight unexported entries.

Every package retains complete C fallback and C-only bodies for its selected
entries.
All package helpers, internal bridges, the fixed component devres callback,
KUnit controls, and package KUnit object symbols remain unexported.

Integrated runtime gate
-----------------------

The final Stage L matrix used Native image ``#99``, KASAN Native image
``#25``, KCSAN image ``#26``, and PREEMPT_RT image ``#25``.
The four gate builds enabled all six Stage L package KUnit configurations and
disabled ``CONFIG_KUNIT_ALL_TESTS``.
Each exact KUnit selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``component_framework_state``
     - 9
     - 32 pass, 4 expected skip
     - 36 pass
   * - ``power_domain_state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``device_uevent_state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``firmware_load_state``
     - 11
     - 40 pass, 4 expected skip
     - 44 pass
   * - ``device-attribute-group-state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``driver-async-probe-state``
     - 11
     - 40 pass, 4 expected skip
     - 44 pass
   * - Total
     - 61
     - 220 pass, 24 expected skip
     - 244 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 55 pass, 6 expected skip
     - 61 pass
   * - KASAN Native
     - 55 pass, 6 expected skip
     - 61 pass
   * - KCSAN
     - 55 pass, 6 expected skip
     - 61 pass
   * - PREEMPT_RT with lockdep
     - 55 pass, 6 expected skip
     - 61 pass
   * - Total
     - 220 pass, 24 expected skip
     - 244 pass

The 48 focused starts selected 488 cases.
All 464 eligible cases passed.
The 24 SMP1 concurrency cases skipped as expected.
No case failed, and no start reported an unexpected runtime diagnostic.
KCSAN ran with ``nohz=off``.

Eight early attribute-group starts used an underscore selector that matched no
suite.
Those incorrect filter invocations are preserved under their numbered logs
and excluded from the final matrix.
The corrected hyphenated selector runs passed all eight cases in the table.

Adjacent and startup coverage
-----------------------------

The final package evidence contains expanding Native SMP4 adjacent runs:

.. list-table::
   :header-rows: 1

   * - Evidence
     - Adjacent suites
     - Suite count
     - Case instances
   * - L1
     - driver-probe, device-link, and deferred-probe state
     - 3
     - 33 pass
   * - L2
     - component, driver-probe, device-link, deferred-probe, sysfs-attribute,
       PM-runtime, devres-resource, and QoS state
     - 8
     - 70 pass
   * - L3
     - component, driver-probe, device-link, deferred-probe, sysfs-attribute,
       PM-runtime, devres-resource, and QoS state
     - 8
     - 70 pass
   * - L4
     - component, driver-probe, device-link, deferred-probe, sysfs-attribute,
       PM-runtime, devres-resource, QoS, and device-uevent state
     - 9
     - 80 pass
   * - L5
     - component, driver-probe, device-link, deferred-probe, sysfs-attribute,
       PM-runtime, devres-resource, QoS, and device-uevent state
     - 9
     - 80 pass
   * - L6
     - component, driver-probe, device-link, deferred-probe,
       attribute-group, driver-lifecycle, device-lifecycle, and bus-lifecycle
       state
     - 8
     - 67 pass

The package adjacent matrices overlap across the stage.
They contain 45 suite instances and pass 400 case instances without a skip
or runtime diagnostic.

Each package ran 16 final KUnit-disabled startup checks.
The six packages therefore ran 96 final startup checks.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line enables KUnit auto-run.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, or lock-dependency complaint.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and successful restoration:

* L1 injects eighteen component-state stages across match growth, aggregate
  publication, binding, duplicate admission, removal, and final release.
* L2 injects eighteen power-domain stages across device, subdomain, domain,
  wakeup, hardware mode, runtime state, and synchronous hierarchy state.
* L3 injects fifteen uevent-state stages across suppression, field assembly,
  callback order, sequence publication, argument parsing, and delivery.
* L4 injects 26 firmware-state stages across lookup, batching, reference,
  assignment, abort, pending work, fallback, sysfs, and timeout restoration.
* L5 injects nineteen sysfs and device-group stages across visibility,
  file admission, update, directory publication, merge, rollback, special
  files, and managed release.
* L6 injects ten asynchronous-probe stages across policy, device and driver
  scans, scheduling, completion, retry, stale admission, and reference
  ownership.

The six packages exercise 106 named gates in total.
All six packages run four-worker concurrency, failure injection, rollback,
operation-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN, KASAN Native, KCSAN, and
PREEMPT_RT evidence contains no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

The 48 final package class builds, eighteen auxiliary test builds, and four
final Stage L gate builds pass ``LLVM=1 W=1`` without compiler warnings or
errors.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
93 selected entries.
Their package C objects define none of the selected entries and retain the
recorded helper counts.
Fallback, non-direct KASAN, and C-only C objects own every complete C
implementation.
C-only builds no Rust migration object.

All package ``Module.symvers`` sets preserve two ordinary exports, 41 GPL-only
exports, and 50 unexported entries.
No selected entry, helper, internal bridge, callback, KUnit control, or
package KUnit object is exported.
External-module probes enforce the export classes and reject selected
unexported entries, production helper sets, bridges, callbacks, and native
test controls.

Disassembly contains one non-empty body for every selected entry in every
formal configuration class.
The combined package object audits cover 831 entry instances across eight
classes and report 52,826 instructions.
They also cover 1,795 helper instances with 18,572 instructions, 188 isolated
control instances with 2,602 instructions, and 66 KUnit-only C bridge
instances with 1,165 instructions.
Separate package audits cover the fixed component devres callback and seven
power-domain internal entry bridges.
No selected entry is missing or empty.
Strict 2048-byte object rebuilds and saved-object comparisons report no
mismatch.
Native and Production Clippy restore objects byte-identically.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
All 42 negative variants are rejected as intended.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, and ``git diff --check`` pass.
Focused Sphinx reports only existing unrelated documentation warnings.
Preserved failed or interrupted attempts remain in their numbered logs and
are excluded from final evidence.

Remaining integration risks
---------------------------

The six retained-boundary inventories record these risks:

* A component defect can retain an unreachable match, publish a partial
  aggregate, leak a devres group, bind before all matches resolve, or remove
  before rollback completes.
* A power-domain defect can publish counts early, retain CPU bits, leak link
  endpoints, release a busy domain, restore hardware state late, or violate
  parent-child lock order.
* A uevent defect can expose suppression, omit fields, reorder callbacks,
  publish sequence state early, accept malformed input, or leak temporary
  environment state.
* A firmware defect can batch a partial request, leak or double-release an
  object, re-abort terminal state, publish fallback state early, delete an
  unpublished device, or restore the wrong timeout.
* An attribute defect can expose or omit a file, re-add before removal, retain
  partial groups or merges, leak kernfs and devres references, publish device
  state in the wrong order, or remove an unpublished file.
* An asynchronous-probe defect can admit the wrong driver, skip a synchronous
  retry, overwrite a slot, schedule after rejected admission, retain the
  device lock, leak a reference, or probe a stale device.

A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, or move state-machine policy into C.
Object, failure, concurrency, diagnostics, adjacent, ABI, disassembly, and
startup evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage L evidence reports an unexplained defect.

Gate decision
-------------

Stage L passes.
All six packages are complete.
The 48 integrated focused starts passed 464 eligible cases, skipped 24
expected SMP1 concurrency cases, and failed no case.
The package adjacent evidence passed 400 of 400 case instances.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

Wave 7 now has all 72 mandatory packages and all twelve integrated stage
gates complete.
The mandatory native Rust migration objective is complete.
The optional package sequence may start with ``epoll-watch-state``.
