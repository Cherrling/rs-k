.. SPDX-License-Identifier: GPL-2.0

Wave 7 native timekeeping write state
=====================================

Scope
-----

This package closes time validation, wall-clock assignment, offset injection,
RTC sleep injection, TAI updates, shadow progression and restoration, complete
timekeeper publication, failure rollback, and outer timer notification.
``CONFIG_RUST_TIMEKEEPING_WRITE_STATE`` depends on ``RUST``, ``PM_SLEEP``,
and ``RTC_HCTOSYS``.
It selects direct Rust definitions for the fourteen production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

The ``PM_SLEEP`` and ``RTC_HCTOSYS`` dependencies preserve the original
configuration gate.
Upstream defines ``timekeeping_inject_sleeptime64()`` only when
``CONFIG_PM_SLEEP`` and ``CONFIG_RTC_HCTOSYS_DEVICE`` are active.
``RTC_HCTOSYS`` guarantees that the device-string option exists.
The native migration therefore adds no symbol in a configuration where the C
wrapper did not exist.

Rust directly defines these fourteen production entries:

* ``do_settimeofday64()``
* ``__timekeeping_inject_offset()``
* ``timekeeping_inject_offset()``
* ``timekeeping_warp_clock()``
* ``__timekeeping_set_tai_offset()``
* ``tk_set_xtime()``
* ``tk_xtime_add()``
* ``tk_set_wall_to_mono()``
* ``tk_update_sleep_time()``
* ``timekeeping_forward_now()``
* ``timekeeping_restore_shadow()``
* ``timekeeping_update_from_shadow()``
* ``__timekeeping_inject_sleeptime()``
* ``timekeeping_inject_sleeptime64()``

Only ``do_settimeofday64()`` preserves an ordinary module export.
The other thirteen entries remain internal without module exports.

Rust ownership
--------------

``rust/kernel/timekeeping_write_state.rs`` holds the direct implementations
with their original signatures.
Rust owns timespec validation, raw-lock lifetime, shadow progression,
monotonic and realtime offset consistency, TAI and boot-offset updates,
seqcount publication order, visibility updates, failure rollback, sleep
accounting, and post-unlock timer notification order.
No public C entry uses a tail call into Rust.

The retained C helpers expose timekeeper and read-base layouts, raw locks,
seqcount operations, clocksource reads and conversion, normalized timespec
and scalar conversion, NTP transitions, VDSO, paravirtual, fast-counter, and
auxiliary-clock updates, timer and audit notifications, randomness, sleep
diagnostics, timezone state, and suspend flags.
The direct entry functions own every policy decision, state mutation, and
publication order.

The wall-clock assignment path validates the requested time before it takes
the raw write lock.
It rejects a request that would move monotonic time backward.
It restores the shadow timekeeper before any rejected request returns.
A successful assignment publishes the live timekeeper under a completed
write sequence and signals timers only after it releases the raw lock.

The offset path validates the normalized timespec before it advances the
shadow.
It rejects a core offset that produces an invalid wall time or regresses the
monotonic clock.
It rejects an auxiliary offset that produces a negative auxiliary time.
Every rejected offset restores the shadow from the live state and sends no
timer notification.

The publication path holds the raw lock and an open write sequence across NTP
clear, leap and base calculation, visibility and callback updates, sequence
increment, live ``xtime_sec`` publication, and the final full layout copy.
It closes the write sequence only after the copy completes.

The RTC sleep wrapper acquires the raw lock, clears the suspend flag, advances
the shadow, injects the interval, and publishes wall and boot updates inside
one serialized section.
It restores the prior shadow and suspend flag on failure.
It signals wall and boot timers only after it releases the lock.

Retained C boundary
-------------------

The C boundary contains 32 helpers in
``include/linux/timekeeping-write-state-rust.h``.
The helper prefix is ``rust_helper_timekeeping_write_``.
Every helper is enabled only with ``CONFIG_RUST_TIMEKEEPING_WRITE_STATE``.
Each helper provides one reviewed layout copy, lock or sequence operation,
clock or time conversion, notifier callback, diagnostic, or retained state
access.
The shared ``struct tk_data`` layout, configuration constants, and
``timekeeping_adv_mode`` enum are not part of the helper count.

Three global C controls initialize and inspect focused targets.
They use ``timekeeping_write_test_`` names.
They remain outside the 32-helper production boundary.
Native and C KUnit configurations contain those controls only when
``CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST`` is enabled.
Rust also adds sixteen observers under
``rust_timekeeping_write_test_`` in KUnit builds with the native migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Timekeeper, shadow, read-base, and auxiliary layouts
     - C embedded state, read bases, conversion fields, offset fields,
       sequence storage, and shared ``tk_data``
     - Retained layouts preserve the crate, generated-binding, and readout
       boundary. Rust reads reviewed state and owns every validation,
       transition, publication, and rollback decision.
     - assignment, offset, sleep, forward, shadow, publication, failure
       matrices, and object audits.
   * - Raw locks, seqcount, clocksource, and scalar conversion
     - C raw lock set, sequence operations, clocksource read and delta,
       elapsed-time conversion, and normalized timespec conversion
     - Retained primitives preserve lock and conversion contracts. Rust owns
       lock lifetime, progress bounds, sequence open-close order, and
       conversion results.
     - concurrency, KASAN Native, KCSAN, PREEMPT_RT lockdep, forward
       progression, ordering traces, and all-entry observation.
   * - NTP, visibility, fast, paravirtual, and auxiliary updates
     - C NTP transitions, VDSO, pvclock, fast monotonic and raw, and
       auxiliary-clock callbacks
     - Retained callbacks preserve their ABI and configuration guards. Rust
       owns callback selection, base calculation, order, and final
       publication.
     - state primitives, forward and update, auxiliary-clock case, diagnostic
       builds, and external-module ABI probes.
   * - Timer, audit, randomness, sleep, and timezone operations
     - C wall and boot timer notifications, audit and randomness callbacks,
       sleep accounting, warnings, timezone access, and suspend state
     - Retained callbacks preserve notification, logging, and configuration
       behavior. Rust owns when they run and their order relative to unlock.
     - assignment, offset, sleep, warp, ordering traces, rollback, all
       fourteen entry failures, and final startup.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning and logging callbacks, three global C controls, and sixteen
       Rust observers
     - Retained controls preserve test target scope and expected report
       formats. Rust owns instrumentation points, failure stages, rollback,
       counters, and traces.
     - focused isolation, commit rollback, four workers, all-entry
       observation, and negative gate records.
   * - Direct symbols, configuration, 32 helpers, and KUnit controls
     - Rust entry module, package headers, export metadata, complete fallback
       definitions, three C controls, sixteen Rust observers, and the KUnit
       object
     - Rust directly defines all fourteen entries. C retains complete fallback
       and C-only implementations, exactly 32 helpers, and the documented
       controls. One entry preserves its ordinary export and thirteen remain
       internal.
     - eight builds, object and helper audits, export checks, proprietary and
       internal module probes, disassembly, focused tests, adjacent tests, and
       KUnit isolation.

Risk
----

A validation defect can accept an overflowing timespec, move monotonic time
backward, or publish a negative auxiliary time.
A lock or sequence defect can mutate a live timekeeper before serialization,
close a sequence early, or expose a torn layout.
An offset defect can leave ``offs_tai`` inconsistent with ``offs_real`` or
leave a coarse counter stale.
A progression defect can exceed the clocksource maximum, wrap a shifted
nanosecond value, or fail to normalize monotonic and raw fields.
A publication defect can run visibility callbacks after live publication,
omit a base, publish outside the write sequence, or notify timers before
unlock.
A rollback defect can retain a rejected shadow change, leak the raw lock,
leave an odd sequence, or clear the suspend flag permanently.
A sleep defect can accept a non-strict interval, account boot time before
wall time, skip a warning, or omit a wall and boot notification.
A test-control defect can observe unrelated callers, retain an injected
failure, miss a stage, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an
opaque projection or unsafe shared access.
This package exits only when Native and Production directly define all
fourteen entries.
C must retain exactly 32 helpers and the documented KUnit controls as the
complete new boundary.
One entry must preserve its ordinary export and thirteen entries must remain
internal.
No public C tail-call adapter may remain for this boundary.
The package must keep the ``PM_SLEEP`` and ``RTC_HCTOSYS`` configuration
gate.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own timekeeper, read-base, auxiliary,
  raw-lock, seqcount, clocksource, conversion, notification, or diagnostic
  behavior without an opaque C projection.
* Reopen the boundary when the helper count, helper prefix, shared
  ``struct tk_data`` layout, configuration gate, export metadata, or fallback
  ownership changes.

Ordering and invariants
-----------------------

1. ``do_settimeofday64()`` rejects an invalid settime timespec before it
   acquires the raw timekeeper lock.
2. A settime assignment advances the shadow before it compares the requested
   delta with ``wall_to_monotonic``.
3. A settime assignment rejects a delta that would move the monotonic clock
   backward.
4. Every rejected settime assignment restores the shadow from the live
   timekeeper before unlock.
5. A successful settime assignment updates ``wall_to_monotonic`` before it
   replaces ``xtime_sec`` and shifted monotonic nanoseconds.
6. Publication increments ``clock_was_set_seq`` before it copies the live
   ``xtime_sec`` and the remaining timekeeper layout.
7. A settime assignment sends ``CLOCK_SET_WALL`` after unlock, then audits the
   delta, then adds device randomness.
8. ``__timekeeping_inject_offset()`` rejects an unnormalized nanosecond value
   before it advances the shadow.
9. A core offset advances the shadow before it validates the proposed wall
   time and the monotonic lower bound.
10. An auxiliary offset rejects a result with a negative absolute
    nanosecond value.
11. Every rejected offset restores the shadow from the live state and sends
    no timer notification.
12. A successful offset publishes wall and boot state with
    ``TK_UPDATE_ALL`` and signals ``CLOCK_SET_WALL`` after unlock.
13. ``timekeeping_warp_clock()`` sets the persistent-local flag before it
    applies a nonzero timezone offset.
14. ``__timekeeping_set_tai_offset()`` stores the TAI value before it
    publishes the combined real and TAI offset.
15. ``tk_set_xtime()`` stores realtime seconds and shifted monotonic
    nanoseconds before it refreshes coarse nanoseconds.
16. ``tk_xtime_add()`` adds to both reference clocks, normalizes monotonic
    and raw nanoseconds, and then refreshes coarse nanoseconds.
17. ``tk_set_wall_to_mono()`` checks the previous real offset before it
    stores the new wall-to-monotonic projection and derived TAI offset.
18. ``tk_update_sleep_time()`` publishes the accumulated boot offset before
    it stores its timespec projection.
19. ``timekeeping_forward_now()`` reads the clocksource once, clamps each
    progress increment to ``max_cycles``, and stores both cycle checkpoints.
20. ``timekeeping_restore_shadow()`` asserts the raw lock before it copies the
    live timekeeper into the shadow.
21. ``timekeeping_update_from_shadow()`` asserts the raw lock, opens one
    write sequence, and clears NTP state only when requested.
22. The publication path calculates leap, monotonic, raw, and realtime bases
    before it updates visibility and fast counters.
23. A core timekeeper updates nanoseconds-to-cycles and VDSO, pvclock, fast
    monotonic, and fast raw state in that order.
24. An auxiliary timekeeper updates only the matching auxiliary VDSO state.
25. The publication path closes the write sequence only after it publishes
    ``xtime_sec`` and copies the complete shadow layout.
26. ``__timekeeping_inject_sleeptime()`` warns and returns without mutation
    when the strict timespec is invalid.
27. A valid sleep interval adds wall time, moves wall-to-monotonic backward,
    adds boot offset, and accounts sleep time in that order.
28. ``timekeeping_inject_sleeptime64()`` clears the suspend flag and forwards
    the shadow under the raw lock before sleep injection.
29. The RTC sleep wrapper restores the shadow and prior suspend flag when
    publication fails.
30. Only a completed sleep publication signals wall and boot timers after
    unlock.
31. Failure injection arms one entry and one stage, clears the armed target
    before return, and records rollback and completion separately.
32. Test observation applies only to the timekeeper, core target, or trace
    selected by the KUnit configuration.

Testing
-------

``CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST`` depends on ``KUNIT``,
``PM_SLEEP``, and ``RTC_HCTOSYS``.
It registers the ``timekeeping-write-state`` suite.
Every configuration contains two common cases:

1. Time validation and monotonic preservation across rejected wall writes.
2. A successful wall-clock assignment round trip with monotonic preservation.

Native builds with ``CONFIG_POSIX_AUX_CLOCKS=y`` add nine native cases:

1. Settime failure rollback, full publication order, lock and sequence state,
   and live visibility.
2. ``xtime`` set and add, wall-to-monotonic derived offsets, TAI, boot sleep
   offset, and shadow restoration.
3. Forward progression, bounded deltas, normalization, NTP and leap bases,
   sequence increments, and publication order.
4. Offset validation, core and sleep injections, suspend flags, RTC sleep
   wrapper, and timezone warp.
5. Entry-stage failure injection and rollback for all fourteen entries.
6. Commit-stage failure injection, shadow restoration, lock and sequence
   release, no timer signal, and suspend-flag restoration for all fourteen
   entries.
7. Four worker threads performing 128 serialized offset injections each.
8. Successful completion observation for all fourteen entries.
9. Auxiliary-clock offset behavior, derived offset projection, and callback
   selection.

KASAN Native, KCSAN, and PREEMPT_RT with lockdep contain the common and native
cases without the auxiliary-clock case.
Their ten native cases run alongside Native's eleven.
The focused matrix selects 82 cases across SMP1 and SMP4.
All 82 pass with no failure, skip, or runtime diagnostic.

Temporary Fallback and C-only configurations run the two common cases at SMP1
and SMP4 through complete C paths.
The four starts select eight cases.
All eight pass without a failure or runtime diagnostic.
The final Fallback and C-only images disable KUnit again.

The adjacent Native matrix selects twenty-one built suites on the final Native
image ``#223``.
The ``tick_broadcast_state`` suite runs at SMP4 on a temporary adjacent image
``#224`` with only that additional KUnit suite enabled.
Native restores its final configuration after the temporary run.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, workqueue lifecycle, RCU lifecycle, D1 through D6
concurrency and state packages, E1 through E4, timekeeping read state, this
package, and the Wave 6 tick-broadcast state suite that crosses time updates.
The twenty-two starts select 168 cases.
All 168 pass with no failure, skip, or diagnostic report.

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
The final image numbers are Native ``#223``, Fallback ``#116``, C-only
``#110``, KASAN ``#91``, KASAN Native ``#107``, KCSAN ``#109``, PREEMPT_RT
``#109``, and Production ``#107``.

The KUnit fixture allocates its large ``tk_data`` state with
``kunit_kzalloc()`` and splits the offset, sleep, and warp case into
``noinline`` helpers.
Strict KASAN package-object builds therefore keep every helper below the
2048-byte stack-frame limit.

Full KASAN builds with the normal 2048-byte frame warning limit encounter two
existing unrelated failures.
``fs/coredump.c`` exceeds the limit for ``vfs_coredump`` in both KASAN
classes.
KASAN Native also exceeds the limit for the
``lib/tests/workqueue_rescuer_state_kunit.c`` failure matrix.
This package does not change either file.
Final full KASAN images use ``-Wframe-larger-than=4096``.
The package C, Rust, and KUnit objects pass separate strict ``W=1`` builds
with the normal 2048-byte limit.

The object audit reports all fourteen production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 32 helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all fourteen complete C
production definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all fourteen C entries.
Six static fallback entries retain ``noinline`` so Fallback, KASAN, and
C-only objects emit all fourteen independent C entry symbols.
The same C definitions are excluded from migration-enabled classes.

All builds preserve one ordinary export and thirteen unexported entries.
``do_settimeofday64()`` appears in ``vmlinux.symvers`` as ``EXPORT_SYMBOL``.
Rust generates no automatic module export for a selected entry, production
helper, or KUnit observer.

KUnit builds expose sixteen Rust test symbols under
``rust_timekeeping_write_test_``, three global C controls under
``timekeeping_write_test_``, and the static C KUnit cases.
Production, Fallback, C-only, and KASAN expose no KUnit controls.
The ``lib/tests/timekeeping_write_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.

A proprietary external probe references ``do_settimeofday64()`` and compiles
against Native, Fallback, and Production.
Modpost resolves that ordinary symbol on all three builds.
A second external probe references the thirteen internal entries.
Modpost rejects all thirteen references as undefined on Native, Fallback,
and Production.
Native and Production disassembly contains all fourteen Rust definitions.
Fallback disassembly contains all fourteen C definitions.
