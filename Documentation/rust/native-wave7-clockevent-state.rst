.. SPDX-License-Identifier: GPL-2.0

Wave 7 native clock-event state
===============================

Scope
-----

This package closes clock-event conversion, state transitions, shutdown,
resume, event programming, minimum-delta retry, registration, replacement,
unbinding, frequency updates, exchange, suspend and resume, and CPU offline
cleanup.
``CONFIG_RUST_CLOCKEVENT_STATE`` depends on ``RUST`` and
``GENERIC_CLOCKEVENTS``.
It selects direct Rust definitions for the nineteen production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these nineteen production entries:

* ``clockevent_delta2ns()``
* ``clockevents_unbind_device()``
* ``clockevents_register_device()``
* ``clockevents_config_and_register()``
* ``clockevents_switch_state()``
* ``clockevents_shutdown()``
* ``clockevents_tick_resume()``
* ``clockevents_program_event()``
* ``__clockevents_try_unbind()``
* ``__clockevents_unbind()``
* ``clockevents_unbind()``
* ``__clockevents_update_freq()``
* ``clockevents_update_freq()``
* ``clockevents_handle_noop()``
* ``__clockevents_exchange_device()``
* ``clockevents_exchange_device()``
* ``clockevents_suspend()``
* ``clockevents_resume()``
* ``tick_offline_cpu()``

Only ``clockevent_delta2ns()``, ``clockevents_unbind_device()``,
``clockevents_register_device()``, and
``clockevents_config_and_register()`` preserve their GPL export class.
The other fifteen entries remain internal without module exports.

Rust ownership
--------------

``rust/kernel/clockevent_state.rs`` holds the direct implementations with
their original signatures.
Rust owns latch conversion, callback validation, state commit, scale repair,
shutdown and resume ordering, expiry validation, event programming, retry
limits, registration and replacement selection, unbind decisions, frequency
reconfiguration, device exchange, module-reference release, suspend and
resume traversal, CPU offline removal, and rollback on injected failures.
No C public entry uses a tail call into Rust.

The retained C helpers expose device and unbind layouts, raw list locks,
list traversal, field accessors, state callbacks, CPU and cpumask operations,
module references, time conversions, diagnostics, and the retained SMP
unbind trampoline.
The direct entry functions own every policy decision and publication order.

The state callback sequence has no public entry recursion.
It clears the forced-event bit before it invokes a state callback.
It returns without a state commit when the callback rejects the transition.
It repairs a zero conversion multiplier when a device enters oneshot state.

The programming path validates a negative expiry before it mutates the
programmed expiry.
It accepts a shutdown device without calling a next-event callback.
It dispatches hrtimer and coupled-clock paths before it converts an absolute
expiry to a bounded delta.
It sets the forced-event bit only after one programming attempt succeeds.

Registration selects the CPU-mask policy before it publishes the device.
It holds the raw clockevent lock across active-list publication, tick-core
notification, and released-list draining.
Replacement holds a module reference on the selected detached device and
installs it before it removes the replaced device.

Unbind evaluates the detached, current-device, and busy cases before it
selects removal or replacement.
The per-CPU callback holds the raw list lock across that decision and stores
its result before it releases the lock.

Exchange moves an old device to the released list, shuts down a new device,
and releases the old module reference after both state transitions.
Suspend visits attached devices in reverse list order.
Resume visits attached devices in forward list order.
CPU offline stops broadcast state before tick state under the raw list lock,
then removes released and dead CPU-owned devices.

Retained C boundary
-------------------

The C boundary contains 78 helpers in
``include/linux/clockevent-state-rust.h``.
The helper prefix is ``rust_helper_clockevent_state_``.
Every helper is enabled only with ``CONFIG_RUST_CLOCKEVENT_STATE``.
Each helper provides one layout access, retained primitive, lock transition,
callback operation, diagnostic, or time operation.
The shared ``struct ce_unbind`` layout and the three unbind declarations are
not part of the helper count.

Six global C controls observe active test targets.
Three shared policy controls use ``clockevent_state_test_`` names.
Native KUnit builds define those policy controls in Rust.
Fallback and C-only KUnit builds define them in C.
They remain outside the 78-helper production prefix.
Rust also adds seven test observation functions under
``rust_clockevent_state_test_``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clock-event device and unbind layouts
     - C embedded state, conversion fields, expiry fields, callback pointers,
       list links, CPU masks, and shared ``ce_unbind`` storage
     - Retained layouts preserve the crate and callback boundary. Rust reads
       reviewed state and owns every transition, selection, ordering,
       publication, rollback, and release decision.
     - delta, state, programming, registration, replacement, and unbind
       cases, failure matrices, four workers, diagnostic builds, and object
       audits.
   * - Scale, delta, state, expiry, and counter access
     - C field reads and writes, multiplier repair, minimum and maximum
       deltas, retry increment, and state queries
     - Retained accessors project reviewed fields. Rust owns conversion,
       clamping, state validity, retry limits, and final field update order.
     - delta conversion, state transitions, programming retries, frequency
       updates, all-entry observation, and shared policy cases.
   * - Clock-event lists, raw locks, and callback invocation
     - C active and released lists, raw lock variants, state and suspend
       callbacks, next-event callbacks, and time conversions
     - Retained primitives preserve lock and callback contracts. Rust owns
       list selection, traversal, callback choice, result conversion, and
       publication order.
     - registration, replacement, exchange, suspend, resume, concurrency,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - CPU masks, hotplug, module references, and unbind trampoline
     - C CPU and cpumask queries, per-CPU tick device lookup, module reference
       operations, local IRQ control, and the SMP unbind trampoline
     - Retained operations preserve CPU lifetime and the module reference
       contract. Rust owns mask policy, offline removal, reference
       publication, and unbind result handling.
     - registration policies, unbind cases, CPU offline cases, four workers,
       diagnostic configurations, and external-module ABI probes.
   * - Diagnostics and rollback observation
     - C warning and log callbacks, active-target controls, fallback policy
       callbacks, and seven Rust observers
     - Retained diagnostics preserve expected kernel report formats. Rust
       owns diagnostic conditions, test-target scope, failure injection,
       rollback state, and success counters.
     - policy actions, all nineteen entry failures, progress rollback,
       focused KUnit isolation, and negative gate records.
   * - Direct symbols, configuration, 78 helpers, and KUnit controls
     - Rust entry module, package header, export metadata, complete fallback
       definitions, six global C controls, three C fallback controls, seven
       Rust observers, and the KUnit object
     - Rust directly defines all nineteen entries. C retains complete
       fallback and C-only implementations, exactly 78 helpers, and the test
       controls. Four entries preserve GPL exports and fifteen remain
       internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk
----

A conversion defect can repair the wrong scale, overflow the shift, clamp an
invalid delta, or return an inconsistent maximum delta.
A state defect can accept an unsupported callback, commit a rejected state,
clear another forced flag, or recurse through a public entry.
A programming defect can corrupt a negative expiry, skip an hrtimer or
coupled callback, clamp the wrong interval, lose a forced retry, or return
success before the callback accepts the programming request.
A registration defect can publish with the wrong CPU mask, miss a retained
warning, call tick core before list publication, or leave a released device
unvisited.
A replacement defect can install an attached device, retain more than one
module reference, release the selected reference, or remove the wrong
device.
An unbind defect can replace a detached device, drop the list lock before
the decision, store a result after unlock, or read an uninitialized result.
An exchange defect can move an old device before detachment, shut down a new
device twice, release the old reference early, or omit a retained warning.
A suspend, resume, or offline defect can visit detached devices, reverse the
wrong traversal, remove a broadcast device, or release a non-detached device
without the retained warning.
A test-control defect can observe unrelated callers, retain an injected
failure, miss an injected stage, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an
opaque projection or unsafe shared access.
This package exits only when Native and Production directly define all
nineteen entries.
C must retain exactly 78 helpers and the documented test controls as the
complete new boundary.
Four entries must preserve their GPL export classes and fifteen entries must
remain internal.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own clock-event list, lock, cpumask,
  callback, module-reference, or unbind-trampoline behavior without an
  opaque C projection.
* Reopen the boundary when the helper count, helper prefix, shared
  ``struct ce_unbind`` layout, export metadata, or fallback ownership
  changes.

Ordering and invariants
-----------------------

1. ``clockevent_delta2ns()`` applies the device shift before it applies the
   multiplier.
2. A zero conversion multiplier emits the retained warning and is repaired
   to one before conversion continues.
3. Conversion clamps the resulting delta to at least 1000 nanoseconds.
4. ``clockevents_switch_state()`` returns without callback work when the
   device already has the requested state.
5. A dummy clock-event device accepts state changes without a callback.
6. The state callback path clears the forced-event bit before it invokes the
   callback.
7. Periodic and oneshot state changes require their corresponding feature
   bits.
8. A stop command for oneshot state requires the device to be in oneshot
   state.
9. Missing shutdown, periodic, or oneshot callbacks complete the transition
   without callback work. An unsupported target or missing oneshot-stopped
   callback returns ``-ENOSYS``.
10. A rejected state callback leaves the recorded state unchanged.
11. A successful transition to oneshot repairs a zero multiplier.
12. ``clockevents_shutdown()`` applies shutdown state and then records
    ``KTIME_MAX`` and clears the forced-event bit.
13. ``clockevents_program_event()`` rejects a negative expiry before it
    records a new expiry.
14. A shutdown device accepts event programming without a next-event
    callback.
15. An hrtimer device dispatches its absolute-expiry callback before delta
    conversion.
16. A coupled device attempts its retained coupled programming callback
    before generic delta conversion.
17. A non-forced expired event returns ``-ETIME``.
18. A generic event delta is clamped to the device maximum when it exceeds
    the minimum.
19. A failed generic callback preserves the programmed expiry and enters the
    forced retry policy.
20. The forced-event bit is set only after the programming path succeeds.
21. Minimum-delta adjustment respects the configured retry limit and
    returns ``-ETIME`` at exhaustion.
22. Frequency configuration changes conversion fields before it derives the
    bounded minimum and maximum deltas.
23. A frequency update re-programs a oneshot device or invokes its periodic
    state callback.
24. The broadcast frequency bridge runs before direct frequency
    configuration with local IRQ state saved and restored.
25. Registration selects one CPU, all possible CPUs, or a caller-provided
    mask before it changes device masks.
26. Device publication, tick-core notification, and released-list draining
    occur under one raw clockevent lock critical section.
27. Configuration and registration order tick bounds, conversion fields, and
    both deltas before publication.
28. Replacement scans detached devices, checks replacement policy, and
    acquires a module reference before installation.
29. Replacement releases a previously selected module reference before it
    replaces that selection.
30. A successful replacement installs the selected device before it removes
    the old device from the active list.
31. A detached device is removed and returns success on unbind.
32. An attached current device returns ``-EAGAIN`` so the per-CPU callback
    attempts replacement.
33. An attached non-current device returns ``-EBUSY`` without replacement.
34. The per-CPU unbind callback holds the raw list lock across the decision
    and replacement attempt, stores the result, and then unlocks.
35. Public unbind initializes the shared unbind layout, runs the retained SMP
    trampoline, and returns its stored result.
36. Exchange moves a detached old device to the released list before it
    releases the old module reference.
37. Exchange shuts down a new device and emits the retained warning when it
    was not detached.
38. Suspend visits attached devices in reverse registration order.
39. Resume visits attached devices in registration order.
40. CPU offline holds the raw list lock across broadcast stop, tick shutdown,
    released-list cleanup, and registered-list removal.
41. CPU offline removes a non-broadcast, single-CPU device that owns the dying
    CPU and emits the retained warning when that device is not detached.
42. Failure injection arms one entry and one stage, clears the armed target
    before return, and records rollback and completion separately.
43. Test observation applies only to the device, unbind object, or global
    target registered by the KUnit configuration.

Testing
-------

``CONFIG_CLOCKEVENT_STATE_KUNIT_TEST`` depends on ``KUNIT``,
``GENERIC_CLOCKEVENTS``, and ``HOTPLUG_CPU``.
It registers the ``clockevent-state`` suite.
The Native configuration contains nine cases:

1. Latch conversion, scaling, rounding, the delta floor, and overflow.
2. Idempotent shutdown, periodic, oneshot, stopped, and unsupported state
   transitions, callback failure, missing callback, and dummy acceptance.
3. Shutdown expiration reset, tick resume callback propagation, missing
   resume callback, and the no-op handler.
4. Expiry validation, hrtimer and generic programming, expired-event
   rejection, and forced retry.
5. Frequency configuration, broadcast-first update, and old and new device
   exchange.
6. Registration mask, unbind, and CPU-offline removal policy decisions.
7. Four worker threads across registration, replacement, programming,
   frequency updates, exchange, and cleanup.
8. Entry-stage injection, rollback, retry, and success observation for all
   nineteen native entries.
9. Programming progress-stage injection, expiry restoration, rollback, and
   failure accounting.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 72 cases.
All 72 pass with no failure, skip, or runtime diagnostic.

Temporary Fallback and C-only configurations run the seven common cases at
SMP1 and SMP4.
The four starts select 28 cases through the complete C paths.
All 28 pass.
The final Fallback and C-only images disable KUnit again.

The adjacent Native configuration selects twenty built suites at SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, workqueue lifecycle, RCU lifecycle, D1 through D6
concurrency and state packages, E1 through E4, and the Wave 6 tick-broadcast
state suite that calls this package through retained helpers.
The twenty starts select 150 cases.
All 150 pass with no failure, skip, or diagnostic report.

Production, Fallback, C-only, and KASAN final startup checks at SMP1 and SMP4
reach only the expected missing-root-filesystem panic.
KUnit stays disabled in all final startup images.
All eight starts pass with only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final image numbers are Native ``#211``, Fallback ``#109``, C-only
``#103``, KASAN ``#87``, KASAN Native ``#102``, KCSAN ``#104``,
PREEMPT_RT ``#104``, and Production ``#103``.

Full KASAN builds with the normal 2048-byte frame warning limit encounter
two existing unrelated failures.
``fs/coredump.c`` reports 2072 bytes for ``vfs_coredump`` in both KASAN
classes.
KASAN Native also reports 2200 bytes for
``wq_resc_test_failure_matrix()`` in
``lib/tests/workqueue_rescuer_state_kunit.c``.
This package does not change either file.
Final full KASAN images use ``-Wframe-larger-than=4096``.
The package C, Rust, and KUnit objects pass separate strict ``W=1`` builds
with the normal 2048-byte limit.

The object audit reports all nineteen production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 78 helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all nineteen C production
definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all nineteen C entries.

All builds preserve four GPL exports and fifteen unexported entries.
The exported entries appear in ``vmlinux.symvers`` as
``EXPORT_SYMBOL_GPL``.
Rust generates no automatic module export for an entry, helper, or KUnit
observer.

KUnit builds expose seven Rust test symbols under
``rust_clockevent_state_test_``, three shared policy controls, and six global
C controls.
Native defines the shared policy controls in Rust.
Fallback and C-only KUnit configurations define them in C.
Production, Fallback, C-only, and KASAN expose no KUnit controls.
The ``lib/tests/clockevent_state_kunit.o`` object is present only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.

External GPL probes reference all four exported entries and compile against
Native, Fallback, and Production.
Modpost resolves all four GPL symbols on all three builds.
A second external probe references all fifteen internal entries.
Modpost rejects all fifteen references as undefined on Native, Fallback, and
Production.
Native and Production disassembly contains all nineteen Rust definitions.
Fallback disassembly contains all nineteen C definitions.
