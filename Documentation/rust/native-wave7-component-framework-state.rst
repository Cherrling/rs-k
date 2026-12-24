.. SPDX-License-Identifier: GPL-2.0

Wave 7 native component framework state
=======================================

Scope
-----

This package moves component match allocation and growth, aggregate and
component registration, duplicate admission, devres group transactions,
forward binding, reverse unbinding, partial-bind rollback, forced removal, and
final release into native Rust. ``CONFIG_RUST_COMPONENT_FRAMEWORK_STATE``
depends on ``RUST`` and ``DRIVERS``. It is enabled by default when those
dependencies exist. Disabling the option restores complete C
implementations. C-only builds disable Rust migration.

Rust directly defines these fourteen production entries:

* ``component_compare_of()``
* ``component_release_of()``
* ``component_compare_dev()``
* ``component_compare_dev_name()``
* ``component_match_add_release()``
* ``component_match_add_typed()``
* ``component_master_add_with_match()``
* ``component_master_del()``
* ``component_master_is_bound()``
* ``component_unbind_all()``
* ``component_bind_all()``
* ``component_add_typed()``
* ``component_add()``
* ``component_del()``

``component_match_add_release()`` and ``component_match_add_typed()`` retain
their ordinary exports. The other twelve entries retain their GPL-only
exports.

Rust owns match allocation, growth, callback release, and array release. It
owns aggregate and component allocation, publication, lookup, duplicate
admission, and teardown. It owns devres group ordering, aggregate bring-up,
component binding, reverse unbinding, partial-bind rollback, forced aggregate
take-down, and final component release.

C retains aggregate, component, match, and match-array layouts. It retains the
entity lists and recursive mutex. It retains allocators, devres, device-model
calls, match callback ABI, debugfs, logging, and export metadata. C also
retains complete fallback and C-only implementations.

Call composition
----------------

``component_match_add_release()`` and ``component_match_add_typed()`` first
skip an already failed pointer slot. They allocate and publish one devres
match allocation when the slot is empty. Rust grows the comparison array by
sixteen entries when capacity is exhausted. It then initializes one compare,
typed-compare, release, data, component, and duplicate record before
publishing the new array count.

Rust owns the fixed unexported devres callback
``component_match_devres_release()``. The callback traverses every published
match record in ascending order, invokes each non-null release callback, and
releases the retained comparison array. C registers this Rust callback with
the match allocation.

``component_master_add_with_match()`` compacts the match array to its exact
count before aggregate allocation. Rust initializes the aggregate parent,
operations, and match fields. It publishes debugfs state under the framework
mutex and adds the aggregate to the registration list. Rust then searches all
component records in list order and attaches one usable component to each
empty match record. A duplicate match record retains the aggregate association
without taking ownership of the component.

Rust opens the aggregate parent devres group before invoking the master bind
callback. A callback failure releases the parent group without marking the
aggregate bound. A successful callback closes the group and publishes the
bound state. A failed registration rolls back the aggregate list entry,
debugfs state, component associations, and aggregate allocation.

``component_master_del()`` finds one aggregate by parent and operations under
the framework mutex. A bound aggregate calls the master unbind callback, then
releases the parent devres group and clears the bound state. Rust removes the
aggregate from the registration list, clears every matching component
association, removes debugfs state, and releases the aggregate allocation.

``component_bind_all()`` traverses non-duplicate match records in ascending
order. Each component opens an aggregate-parent group and a device-local
group before the component bind callback. A successful callback marks the
component bound, closes the device group, and removes the parent group. A
failed callback releases both groups and leaves the component unbound.

Rust rolls back a partial aggregate bind in reverse component order. Rollback
unbinds each earlier component, marks it unbound, and releases its device-local
devres group. ``component_unbind_all()`` traverses non-duplicate match records
in descending order and performs the same unbind and device-group release
sequence.

``component_add_typed()`` rejects a zero type identifier before component
allocation. ``component_add()`` submits type zero. Rust allocates and
initializes the component identity, publishes it at the component-list tail,
and attempts every unbound aggregate in registration order. A failed bring-up
removes the component from every incomplete or failed match and releases the
registration.

``component_del()`` finds a component by device and operations under the
framework mutex. Rust first takes down its associated aggregate. Only a
completed take-down admits component-list removal, match detachment, and final
component release. A missing component reports a diagnostic without releasing
the mutex early.

The four compare and release entries retain their original callback behavior.
They delegate only the firmware-node, exact-device, device-name, and
firmware-node-reference primitives that require C device and node layouts.

Retained helpers
----------------

The package adds 49 unexported helpers with the
``rust_helper_component_framework_`` prefix. All helpers are local to
``drivers/base/component.o``.

The helpers retain allocator and free operations, entity-list traversal,
recursive mutex operations, diagnostics, devres group operations, debugfs
registration, callback delivery, device matching, firmware-node reference
release, match comparison and callback release, and logging.

The helpers do not choose dependency order, publication order, duplicate
admission, rollback order, aggregate bring-up order, component bind order,
reverse unbind order, forced-removal admission, or final release order. They
remain behind the native C object.

Failure behavior
----------------

The native failure case injects one stop at each of eighteen production
stages:

* Match state: match allocation, match growth, and entry publication.
* Aggregate state: aggregate allocation, aggregate publication, aggregate
  search, parent devres-group open, and master bind.
* Component state: component allocation, component admission, aggregate
  traversal, parent group open, device group open, component bind, and
  component release.
* Teardown state: aggregate unbind, component unbind, match detachment, and
  final component release.

Each stop occurs before the selected stage changes its owned state. The test
verifies that the stop is consumed once, that failed work does not publish a
partial association, and that a later call can complete the operation. The
controls report the consumed failure count, reset counters, enable trace
capture, and select the next failure stage.

KUnit isolation
---------------

The ``component_framework_state`` suite has seven common cases in
``lib/tests/test_component_framework_state.c``:

* Match lifecycle covers allocation, growth from sixteen to thirty-two entries,
  callback retention, and final devres release.
* Master lifecycle covers component search, forward bind, bound publication,
  master deletion, reverse unbind, and final device release.
* Incomplete assembly covers an unreachable second match and later completion
  when that component is added.
* Bind rollback covers a failed second bind, release of the first binding, and
  transaction retry.
* Typed duplicates cover typed admission, duplicate skipping, distinct typed
  components, and ordered teardown.
* Forced removal covers component deletion that takes down the associated
  aggregate and later re-admission.
* Four coordinated workers cover independent registration, bind, removal, and
  release under SMP4.

Two native-only cases cover:

* Failure recovery covers all eighteen injectable stages, rollback, retry,
  failed deletion, failed unbind, match detachment, and final component
  release.
* Lifecycle trace covers the complete ordered match, aggregate, component,
  bind, unbind, removal, and release sequence.

The KUnit object is ``lib/tests/test_component_framework_state.o``.
The seven controls use the
``rust_component_framework_state_test_`` prefix.
The controls exist only with native Rust and the focused KUnit option.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary fallback-test, conly-test, and kasan-test
configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all fourteen selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust
objects define no package production entry, helper, or test control.

All 49 helpers, seven controls, and the fixed devres callback remain
unexported. The two ordinary and twelve GPL-only production exports retain
their original export classes. No helper, control, or callback appears in a
formal ``vmlinux.symvers``. Modpost rejects module probes for the callback,
helpers, and controls.

Risk
----

An allocation or publication defect can retain an unreachable component in a
match, expose an aggregate before its fields are complete, or leak a devres
group. A duplicate or lookup defect can attach one component to the wrong
aggregate or skip a required component.

A bind or rollback defect can leave the aggregate marked bound after a partial
failure, release a device group in the wrong order, or invoke an unbind
callback for an unbound component.

A removal or helper defect can remove a component while its aggregate remains
bound, free a component before every match association is cleared, change an
export class, expose the callback or helpers, or move ordering policy into C.

Exit condition: Rust directly defines all fourteen production entries and owns
match growth, callback release, aggregate lifecycle, duplicate admission,
devres transactions, bind and reverse-unbind order, rollback, forced removal,
and final release, while C retains only the named layouts and primitives with
complete Fallback, non-direct KASAN, and C-only implementations. Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production must pass the symbol, focused,
fallback, adjacent, strict-frame, startup, disassembly, lint, documentation,
external-module, and package gates.

Validation
----------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production pass final ``LLVM=1 W=1`` builds without compiler diagnostics.
Native, KASAN Native, KCSAN, and PREEMPT_RT pass nine cases at SMP4 and eight
cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
test trees pass seven cases at SMP4 and six cases with one expected skip at
SMP1. The 14 focused runs select 114 cases, pass 107, and skip the seven
expected SMP1 concurrency cases.

All 16 formal startup checks reach only the expected missing-root panic.
Adjacent ``driver_probe_state``, ``device_link_state``, and
``deferred_probe_state`` pass 8, 12, and 13 cases.

The object audit confirms 112 entry instances with 7161 disassembled
instructions, 245 helper instances with 2789 instructions, 28 isolated
control instances with 509 instructions, and five isolated callback instances
with 148 instructions. Helper, control, and callback definitions remain
isolated to their declared configuration classes.

Twenty-one external-module probes across Native, Fallback, and Production
preserve two ordinary and twelve GPL-only exports. Proprietary modules can use
both ordinary exports and reject all twelve GPL-only exports. Probes for the
unexported callback, all 49 helpers, and all seven controls are rejected.

Clippy passes for Native and Production. Their standard Rust objects restore
byte-identically. Focused Rustdoc and Sphinx builds pass. Changed-hunk
clang-format, strict checkpatch, and ``git diff --check`` pass. All seven
negative package gates report their expected failures.
