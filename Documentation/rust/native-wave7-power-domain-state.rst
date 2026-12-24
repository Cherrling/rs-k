.. SPDX-License-Identifier: GPL-2.0

Wave 7 native generic power-domain state
========================================

Scope
-----

This package moves generic power-domain device attachment, subdomain
linkage, domain release, hardware-mode control, wakeup state, and
synchronous suspend and resume ordering into native Rust.
``CONFIG_RUST_POWER_DOMAIN_STATE`` depends on ``RUST`` and ``PM_SLEEP`` and
selects ``PM_GENERIC_DOMAINS``. It is enabled by default when those
dependencies exist. Disabling the option restores complete C
implementations. C-only builds disable Rust migration.

Rust directly defines these fourteen production entries:

* ``pm_genpd_add_device()``
* ``pm_genpd_remove_device()``
* ``pm_genpd_add_subdomain()``
* ``pm_genpd_remove_subdomain()``
* ``pm_genpd_remove()``
* ``dev_pm_genpd_set_next_wakeup()``
* ``dev_pm_genpd_get_next_hrtimer()``
* ``dev_pm_genpd_synced_poweroff()``
* ``dev_pm_genpd_set_hwmode()``
* ``dev_pm_genpd_get_hwmode()``
* ``dev_pm_genpd_rpm_always_on()``
* ``dev_pm_genpd_is_on()``
* ``dev_pm_genpd_suspend()``
* ``dev_pm_genpd_resume()``

All fourteen entries retain their original GPL-only exports.

Seven fixed internal Rust entry bridges keep OF attachment, OF linkage,
domain removal, provider detach, and system-power call sites on the same
state machine without adding public kernel exports. A KUnit-only C bridge
passes an explicit CPU base device through the selected implementation so
CPU-mask propagation is exercised without changing a bound CPU device.

Rust owns admission and removal validation, device-data rollback, attach and
detach ordering, CPU-mask propagation, device-count and maximum-off-time
publication, subdomain duplicate rejection and rollback, link cleanup,
domain removal, wakeup and hardware-mode publication, runtime always-on
state, synchronous hierarchy transitions, and suspend and prepared counters.
C retains the shared layouts, mixed mutex, spinlock, and raw-spinlock
selection, list and atomic primitives, allocator and device-model calls, QoS
and OPP state, callback ABI, debugfs, workqueues, logging, and complete
fallback and C-only implementations.

Call composition
----------------

``pm_genpd_add_device()`` enters the global genpd-list mutex and delegates
to the same locked admission core used by OF attachment. Rust rejects an
invalid domain or device before allocating device data. It allocates and
publishes subsystem data, optionally allocates governor timing data, records
the CPU identity, reads initial hardware mode, and invokes the attach
callback. A failed allocation or attach releases only the newly allocated
device data.

Rust propagates the device CPU through the child-to-parent domain chain
while preserving nested lock depth and list order. It then increments the
device count, marks governor maximum-off-time data stale, links the device
record at the domain-list tail, unlocks the domain, and publishes the PM
domain. QoS notifier registration runs after publication. Its failure,
including an injected stop, clears the propagated CPU, decrements the
device count, unlinks the device, removes the PM domain, invokes detach, and
releases device data. A successful attach retains the QoS notifier.

``pm_genpd_remove_device()`` validates safe domain lookup and device data,
removes the QoS notifier first, and enters the domain lock. A nonzero
prepared count rejects removal with ``-EAGAIN`` and restores the QoS
notifier without changing attachment state. Rust clears the propagated CPU,
decrements the device count, marks governor data stale, unlinks the device
record, clears the PM domain, invokes detach, and releases device data.

``pm_genpd_add_subdomain()`` rejects error or null domains and self-links.
It enforces IRQ-safe compatibility, allocates one link, and locks the
subdomain before the parent with nested depth. Rust rejects an off parent
with an on subdomain and rejects duplicate links. It initializes both link
endpoints before publishing the parent-list and child-list nodes. A counter
stop or later failure removes both list endpoints before freeing the link.
Only an on subdomain increments the parent subdomain count.

``pm_genpd_remove_subdomain()`` takes the subdomain lock before the parent
lock. Rust refuses removal when the subdomain has its own child links or
attached devices, reports the retained diagnostic, and returns ``-EBUSY``.
It finds the exact parent-to-subdomain link, removes both endpoints, frees
the link, and decrements the parent subdomain count for an on subdomain.

``pm_genpd_remove()`` enters the global genpd-list mutex and uses the same
locked removal core as the OF bridge. Rust rejects providers, domains with
child-domain links, and domains with attached devices. It removes every
upward link from the child-link list, removes the global-list node, unlocks,
removes debugfs state, synchronizes and cancels power-off work, releases
counter, CPU-mask, power-state, governor, and device data, and records the
diagnostic.

``dev_pm_genpd_set_next_wakeup()`` validates the safe domain and device data,
then writes the optional timing-data timestamp. ``dev_pm_genpd_get_next_hrtimer()``
returns governor-data next hrtimer state or ``KTIME_MAX`` when unavailable.
``dev_pm_genpd_synced_poweroff()`` publishes the synchronous-power-off flag
under the selected domain lock.

``dev_pm_genpd_set_hwmode()`` validates domain lookup and callback support,
takes the domain lock, and rejects missing device data. It skips an unchanged
cached value. Otherwise it invokes the hardware callback, and only a
successful callback publishes the cache. If cache publication stops, Rust
restores the previous hardware value through the callback and keeps the
old cache. ``dev_pm_genpd_get_hwmode()`` reads only the retained cached
device value. ``dev_pm_genpd_rpm_always_on()`` protects the same device
field with the domain lock, and ``dev_pm_genpd_is_on()`` reads status under
that lock.

``dev_pm_genpd_suspend()`` and ``dev_pm_genpd_resume()`` conditionally take
the outer lock for IRQ-safe domains and enter the synchronous hierarchy
state machine. The system-power callbacks use the matching locked internal
bridge. Rust reconciles all suspended, attached-device, subdomain, and child
deepest-state conditions before power-off. It invokes the governor
system-power-down check, selects the deepest default state, retains rejected
and usage statistics, updates status, decrements parent subdomain counts,
and propagates in parent order with nested locks.

Yielded suspend and resume calls use the same hierarchy rules. Power-on
validates parent availability, increments parent subdomain counts, powers on
parents recursively before the child, and publishes the on state. A stopped
suspend restores its suspended count. A stopped resume leaves the suspended
count and off state intact so a later call can retry.

Retained helpers
----------------

The package adds 55 unexported helpers with the
``rust_helper_power_domain_`` prefix. All helpers are local to
``drivers/pmdomain/core.o``.

The helpers retain global, per-domain, and nested lock operations; pointer
validation and safe domain lookup; CPU identity, flag, and mask operations;
link allocation, release, list operations, and parent or child traversal;
atomic subdomain counters; device-data allocation and release; QoS, PM
domain, callback, power-callback, debugfs, workqueue, and domain-data
primitives; warning, busy, provider, removal, and attachment diagnostics.

The helpers do not choose device admission order, rollback order, CPU-mask
propagation order, link publication or rollback order, domain admission,
hierarchy cleanup order, hardware cache rollback order, or synchronous
hierarchy transition order. They remain behind the native C object.

Failure behavior
----------------

The native failure case injects one stop at each of eighteen production
stages:

* Device state: device-data allocation, attach, CPU-mask propagation, device
  publication, and QoS publication.
* Link state: link allocation, admission, list publication, and subdomain
  counter publication.
* Control state: QoS removal, domain cleanup, wakeup publication, hardware
  callback, hardware cache publication, and synchronous power gates.
* Suspend and resume state: power-off gate, power-off callback, parent
  power-on, and child power-on.

Each stop occurs before the selected stage changes its owned state. The test
verifies that stopped device admission leaves no count, link, PM-domain, or
data publication. Link stops leave both endpoints and counters unchanged.
Hardware cache publication restores the prior hardware callback value.
Synchronous stops restore a stopped suspend count and leave a stopped
resume ready for retry.

The controls report the consumed failure count, reset counters, enable trace
capture, select the next failure stage, and expose trace count and entry
accessors.

KUnit isolation
---------------

The ``power_domain_state`` suite has eight common cases in
``lib/tests/test_power_domain_state.c``:

* Device lifecycle covers admission, duplicate rejection, prepared removal
  rejection, QoS restoration, detach release, attach failure, and retry.
* Wakeup state covers timing-data publication, aggregated hrtimer reads, and
  invalid-device behavior.
* Hardware and runtime state covers initial mode, unchanged callbacks,
  callback rollback, unsupported domains, synchronous-off request,
  always-on state, and on-state reads.
* Subdomain lifecycle covers parent and child endpoints, duplicate
  rejection, child-link blockers, device blockers, counter updates, off
  parent admission, and rollback.
* Domain removal covers provider, device, and child-domain blockers plus
  upward-link cleanup and release.
* Synchronous suspend and resume covers a three-level hierarchy, parent and
  child callback order, subdomain counts, suspended counts, partial
  attachment, and repeated transitions.
* CPU-mask propagation covers a CPU base device, child-to-parent publication,
  removal clearing, and nested raw-lock ordering.
* Four coordinated workers cover independent device admission, removal, and
  domain release under SMP4.

Two native-only cases cover:

* Failure recovery covers all eighteen injectable stages, rollback, retry,
  hardware restoration, suspended-count restoration, and final cleanup.
* Lifecycle trace covers device, link, wakeup, hardware, suspend, resume,
  removal, and domain-cleanup stages in exact order.

The KUnit object is ``lib/tests/test_power_domain_state.o``.
The seven Rust controls use the ``rust_power_domain_state_test_`` prefix.
The controls exist only with native Rust and the focused KUnit option.
The KUnit-only C CPU-base bridge is unexported and exists only with the test
option.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all fourteen selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust
objects define no package production entry, helper, internal bridge, or
Rust test control.

Formal Fallback, non-direct KASAN, and C-only builds explicitly enable
``PM_GENERIC_DOMAINS`` while disabling the Rust package. Auxiliary
Fallback-test, C-only-test, and KASAN-test configurations enable the test
option, which selects ``PM_GENERIC_DOMAINS`` for the common behavior cases.

All 55 helpers, seven Rust internal entry bridges, seven Rust test controls,
and the KUnit-only C bridge remain unexported. All fourteen production
exports remain GPL-only. No helper, bridge, or control appears in a formal
``vmlinux.symvers``. Modpost rejects module probes for helpers, bridges, and
controls.

Risk
----

An admission defect can publish a device count or PM domain before attach,
QoS, or list state is complete. A CPU-mask defect can miss a parent domain
or retain a removed CPU bit. A subdomain defect can leak either list
endpoint, retain a count after failed publication, accept a duplicate, or
remove a busy subdomain.

A removal defect can free a domain while a provider, device, or child-domain
link still owns it. A hardware-mode defect can report the new cache after a
failed callback or fail to restore hardware state. A synchronous defect can
change status before all counts and parent states permit it, lock parents in
the wrong order, underflow suspended or subdomain counts, or expose a
partially powered hierarchy.

A boundary defect can change an export class, expose a helper, bridge, or
control, leave C-only implementations incomplete, or move lock, ordering,
rollback, or count policy into C.

Exit condition: Rust directly defines all fourteen production entries and
owns device, link, domain, hardware, wakeup, runtime, and synchronous
power-domain state, while C retains only the named layouts and primitives
with complete Fallback, non-direct KASAN, and C-only implementations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production must pass symbol,
focused, fallback, adjacent, strict-frame, startup, disassembly, lint,
documentation, external-module, and package gates.

Validation
----------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production pass final ``LLVM=1 W=1`` builds without compiler diagnostics.
Native, KASAN Native, KCSAN, and PREEMPT_RT pass ten cases at SMP4 and nine
cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
test trees pass eight cases at SMP4 and seven cases with one expected skip at
SMP1. The 14 focused runs select 128 cases, pass 121, and skip the seven
expected SMP1 concurrency cases.

All 16 formal startup checks reach only the expected missing-root panic.
Adjacent ``component_framework_state``, ``driver_probe_state``,
``device_link_state``, ``deferred-probe-state``, ``sysfs-attribute-state``,
``pm_runtime_test_cases``, ``devres_resource_state``, and
``qos-kunit-test`` pass 9, 8, 12, 13, 16, 6, 3, and 3 cases.

Strict 2048-byte stack-frame checks pass in formal KASAN, KASAN Native, and the
KASAN test tree. Restored 4096-byte objects match their baselines byte for
byte. The object audit confirms 112 production-entry instances with 7311
disassembled instructions, 275 helper instances with 4343 instructions, 28
isolated control instances with 505 instructions, 35 isolated bridge instances
with 409 instructions, and four isolated KUnit C bridge instances with 89
instructions. Every formal ``vmlinux.symvers`` preserves fourteen GPL-only
exports and no ordinary, helper, bridge, control, or KUnit bridge export.

Twenty-one external-module probes across Native, Fallback, and Production
confirm fourteen GPL-only exports, no ordinary exports, and rejected access
to all seven bridges, all 55 helpers, and all seven controls. GPL modules
resolve the fourteen exports, while proprietary modules reject them and
resolve no ordinary entries.

Clippy passes for Native and Production. Their standard Rust objects restore
byte-identically. Rustdoc and focused Sphinx builds pass. Changed-hunk
``clang-format``, strict checkpatch, and ``git diff --check`` pass. All seven
negative package gates report their expected failures.
