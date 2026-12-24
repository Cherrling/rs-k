.. SPDX-License-Identifier: GPL-2.0

Wave 7 native device uevent state
=================================

Scope
-----

This package moves kobject uevent publication, synthetic uevent parsing,
and device uevent callback ordering into native Rust.
``CONFIG_RUST_DEVICE_UEVENT_STATE`` depends on ``RUST`` and is enabled by
default. Disabling the option restores complete C implementations. C-only
builds disable Rust migration.

Rust directly defines these six production entries:

* ``kobject_uevent_env()``
* ``kobject_uevent()``
* ``kobject_synth_uevent()``
* ``dev_uevent_filter()``
* ``dev_uevent_name()``
* ``dev_uevent()``

The two public kobject entries retain their GPL-only exports. The synthetic
entry and the three device callback entries remain unexported.

Rust owns kset lookup, suppression and filtering, subsystem selection,
environment assembly order, caller variables, add and remove flags, modalias
removal, sequence publication, network broadcast selection, usermode-helper
selection, synthetic argument parsing, device callback order, and cleanup
after failure.

C retains shared layouts and field access, allocation and path allocation,
variadic environment formatting, raw state and pointer access, sequence
atomics, namespace lookup, netlink delivery, usermode-helper delivery,
callback ABI, device-node lookup and UID/GID conversion, bus driver locking,
OF dispatch, logging, and complete fallback and C-only implementations.

Call composition
----------------

``kobject_uevent_env()`` first marks a remove event as sent. This publication
does not depend on later kset lookup, filtering, allocation, callback, or
delivery success. Rust then walks parent kobjects until it finds a kset. A
missing kset returns ``-EINVAL``. A suppressed object, a rejected filter, or
an absent subsystem drops the event and returns zero.

Rust allocates the environment, allocates the object path, and adds
``ACTION``, ``DEVPATH``, and ``SUBSYSTEM`` in the original order. It appends
every caller variable, then invokes the kset-specific callback. An ``add``
event publishes the add flag. An ``unbind`` event removes modalias fields
before sequence publication. A stopped stage returns ``-EIO`` before the
owned change. The sequence atomic advances immediately before Rust formats
its value into the environment.

After sequence publication, Rust selects network delivery. A network
namespace operation table can come from the object or a parent of its kset.
Tagged delivery requires a net namespace type and a namespace socket.
Otherwise Rust uses the retained untagged broadcast primitive.

When ``CONFIG_UEVENT_HELPER`` is enabled, Rust checks the helper path and
namespace filter after network delivery. A non-initial namespace skips the
helper. Otherwise Rust adds ``HOME`` and ``PATH``, constructs the helper
argv, and transfers environment ownership to the retained usermode-helper
primitive only when process setup succeeds. The helper result becomes the
entry result. Rust frees the environment and path when ownership was not
transferred.

``kobject_uevent()`` enters the same publication state with no caller
variables. ``kobject_synth_uevent()`` trims one trailing newline or NUL,
parses one of the eight kobject actions, and parses an optional UUID and
alphanumeric ``KEY=VALUE`` pairs. An event without arguments supplies
``SYNTH_UUID=0``. Invalid action text, invalid arguments, allocation failure,
and publication failure use the retained synthesized-event diagnostic. A
successful parsed environment is freed after publication.

``dev_uevent_filter()`` rejects objects whose retained kobject type is not
the device type. A device with a bus or class passes the filter.
``dev_uevent_name()`` selects the bus name first and the class name second.
An object without either callback receives no subsystem name.

``dev_uevent()`` adds ``MAJOR`` and ``MINOR`` when a device number exists.
It queries the retained device-node callback and adds ``DEVNAME``.
It adds ``DEVMODE`` for a nonzero masked mode and adds ``DEVUID`` or
``DEVGID`` when the value is not the initial root identity. It then adds
``DEVTYPE``, reads a bound driver under the retained bus driver-list lock,
invokes the retained OF callback, and calls bus, class, and type uevent
callbacks in that order. A nonzero callback result uses the retained debug
primitives. The final callback result is the entry result.

Retained helpers
----------------

The package adds 83 unexported helpers with the
``rust_helper_device_uevent_`` prefix. The header declares every helper.
Fifty helpers are local to ``lib/kobject_uevent.o``. Thirty-three helpers are
local to ``drivers/base/core.o``.

The kobject helpers retain allocation and release, path lookup, fixed
environment formatting, caller insertion, modalias removal, sequence
atomics, kset and parent access, callback dispatch, namespace access, raw
add and remove state, logging, netlink broadcast, helper argv setup, helper
execution, and helper ownership transfer. The device helpers retain object
conversion, device field access, device-number extraction, device-node
lookup, user-namespace identity conversion, subsystem references, driver
list locking, callback lookup and dispatch, OF dispatch, and diagnostics.

The helpers do not select a kset, choose suppression, filtering, or
subsystem policy, order environment fields, choose callback order, parse
synthetic arguments, select a network target, decide helper eligibility,
or choose rollback and cleanup order. They remain behind the native C
objects.

All eight formal build classes and all three auxiliary KUnit test trees
enable ``CONFIG_UEVENT_HELPER=y`` and ``CONFIG_NET=y``. This compiles all 83
helpers and exercises the Rust usermode-helper selection branch.

Failure behavior
----------------

The native failure case injects one stop at each of fifteen production
gates:

* Environment assembly: environment allocation, path allocation, action
  field, device-path field, subsystem field, caller field, kset callback,
  add flag, sequence publication, and network broadcast.
* Modalias control: unbind modalias removal.
* Synthetic parsing: synthetic environment allocation, UUID field, argument
  field, and dispatch.

Each stop occurs before the selected state change. The test checks that a
kset callback is not repeated before its stage, the add flag is not
published before its gate, sequence is not consumed before its gate, and
network delivery is not entered before its gate. Synthetic stops release
their temporary environment and perform no callback or sequence
publication. Every stopped operation retries successfully after failure
state resets.

The Rust observability controls also record tagged and untagged network
selection, yielding seventeen stage counters. The network case confirms
that namespace absence and namespace-socket absence select untagged delivery
and a namespace socket selects tagged delivery.

KUnit isolation
---------------

The ``device_uevent_state`` suite has eight common cases in
``lib/tests/test_device_uevent_state.c``:

* Event assembly covers kset lookup through parents, suppressed events,
  filters, absent subsystem names, environment field order, caller
  variables, kset callback failure, and add and remove flags.
* Suppression and filter covers ktype, bus, and class admission plus event
  drops with unchanged sequence and callback state.
* Synthetic parsing covers every kobject action, trailing newline and NUL
  handling, UUID validation, space-delimited ``KEY=VALUE`` pairs, invalid
  syntax, and assignments without arguments.
* Modalias removal covers removable and retained fields, field movement,
  pointer repair, and repeated removals.
* Device callbacks cover bus and class selection, device numbers, devnode
  mode and identity, device type, bound driver, OF data, and bus, class,
  and type callback order.
* Full device events combine device callback fields with common kobject
  event assembly.
* Network selection covers initial and non-initial namespace behavior,
  missing namespace sockets, tagged delivery, and untagged delivery.
* Four coordinated workers publish events while checking callback counts
  and sequence progress under SMP4.

Two native-only cases cover:

* Failure recovery covers all fifteen injectable production gates,
  cleanup, retry, add-flag retention, and modalias removal.
* Lifecycle trace covers normal, synthetic, and network delivery stages in
  exact order.

The KUnit object is ``lib/tests/test_device_uevent_state.o``.
The nine Rust controls use the ``rust_device_uevent_state_test_`` prefix.
They exist only with native Rust and the focused KUnit option.

Two unexported KUnit-only C bridges expose callback selection and modalias
cleanup through ``drivers/base/core.o`` and ``lib/kobject_uevent.o``. The
cleanup bridge enters the native Rust control in direct builds or the
complete C helper in fallback builds.

The tests publish through non-bound test kobjects with address-scoped trace
capture. This prevents boot and unrelated worker events from changing
focused callback, sequence, or trace observations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all six selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust
objects define no package production entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable
the test option for the eight common behavior cases. They retain complete C
implementations and enable no package Rust definitions.

All 83 helpers, both KUnit-only C bridges, and all nine Rust controls remain
unexported. Both production exports remain GPL-only. No helper, control, or
KUnit bridge enters a formal ``vmlinux.symvers``. Modpost rejects module
probes for the four unexported production entries, every helper, and every
control.

Risk
----

A kset or filter defect can publish an event that should be suppressed,
drop a valid event, or allocate state before eligibility is complete. An
assembly defect can change field order, omit caller data, publish the add
flag early, retain modalias data after unbind, or consume a sequence before
its stopped gate. A synthetic parser defect can accept malformed UUIDs or
arguments, change action recognition, or retain a temporary environment
after dispatch failure.

A delivery defect can send a non-initial namespace event to the wrong
network target, enter the usermode helper for the wrong namespace, double
free a transferred environment, or return the wrong delivery result. A
device callback defect can select a class before a bus, query a driver
without its retained lock, change callback order, publish a wrong device
identity, or skip retained OF data.

A boundary defect can change an export class, expose a helper, control, or
KUnit bridge, leave C fallback incomplete, or move ordering, parsing, and
rollback policy into C.

Exit condition: Rust directly defines all six production entries and owns
kobject publication, synthetic parsing, delivery selection, and device
callback state, while C retains only the named layouts and primitives with
complete Fallback, non-direct KASAN, and C-only implementations. Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production must pass symbol, focused,
fallback, adjacent, strict-frame, startup, disassembly, lint,
documentation, external-module, and package gates.

Validation
----------

Eight formal final ``LLVM=1 W=1`` builds and three auxiliary test builds pass
without compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT pass
ten cases at SMP4 and nine cases with one expected skip at SMP1. Auxiliary
Fallback, C-only, and KASAN test trees pass eight cases at SMP4 and seven
cases with one expected skip at SMP1. The 14 focused runs select 128 cases,
pass 121, and skip the seven expected SMP1 concurrency cases.

All 16 startup checks reach only the expected missing-root panic. Adjacent
driver-core suites pass 70 cases. Strict 2048-byte stack-frame checks pass and
restored objects match their baselines byte for byte. The object audit
confirms 48 entry instances with 5839 disassembled instructions, 415 helper
instances with 3990 instructions, 36 control instances with 513 instructions,
and eight KUnit-only C bridge instances with 29 instructions.

Every formal ``vmlinux.symvers`` preserves two GPL-only exports and no
ordinary, helper, control, or KUnit bridge export. Twenty-one
external-module probes preserve those classes, allow GPL modules to resolve
both GPL-only entries, reject proprietary use, and reject the four unexported
entries, all 83 helpers, and all nine controls. Clippy, Rustdoc, focused
Sphinx, strict checkpatch, ``git diff --check``, and seven negative package
gates pass.
