.. SPDX-License-Identifier: GPL-2.0

Wave 7 native POSIX timer clock state
=====================================

Scope
-----

This package closes POSIX timer clock selection, shared timer creation,
relative realtime migration, cancellation, remaining-time and periodic-forward
calculations, expiry queue publication, signal queue transitions, delivery,
periodic rearming, rollback, and final state transitions.
``CONFIG_RUST_POSIX_TIMER_CLOCK_STATE`` depends on ``RUST`` and
``POSIX_TIMERS``.
It selects direct Rust definitions for seventeen production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these seventeen production entries:

* ``clockid_to_kclock()``
* ``common_timer_create()``
* ``posix_timer_fn()``
* ``posix_timer_queue_signal()``
* ``__posixtimer_deliver_signal()``
* ``posixtimer_deliver_signal()``
* ``common_hrtimer_rearm()``
* ``common_hrtimer_remaining()``
* ``common_hrtimer_forward()``
* ``common_timer_get()``
* ``common_hrtimer_arm()``
* ``common_hrtimer_try_to_cancel()``
* ``common_timer_wait_running()``
* ``timer_wait_running()``
* ``posix_timer_set_common()``
* ``common_timer_set()``
* ``common_timer_del()``

All seventeen entries remain unexported.
The package adds no module export.

Rust ownership
--------------

``rust/kernel/posix_timer_clock_state.rs`` holds the direct implementations
with their original signatures.
Rust owns clock-table selection, clock-ID bounds and encoding, shared hrtimer
initialization, expiry callback dispatch, relative realtime migration,
cancellation retry decisions, remaining-time adjustment, periodic forwarding,
overrun accounting, signal queue publication, delivery sequence checks,
periodic rearming, rollback, and timer state transitions.
No public C entry uses a tail call into Rust.

Clock selection distinguishes dynamic file-descriptor clocks, CPU clocks,
and immutable array clocks.
Positive clock IDs must remain inside the retained table size.
A negative encoded ``CLOCKFD`` ID selects the dynamic clock.
Other negative IDs select the CPU clock.
The returned clock pointers reference immutable retained state.

Timer creation initializes the embedded hrtimer in absolute mode with the
retained clock ID and the direct Rust expiry callback.
The expiry callback recovers its timer from the embedded hrtimer, serializes
the state with the retained timer spinlock, updates interval-dependent status,
and sends the queued signal through the retained signal boundary.

The delivery path checks signal and sigqueue sequence equality before it
mutates timer state.
An invalid timer or a non-requeueable periodic status returns without
publishing a new signal reference.
A valid periodic timer rearms through the selected clock callback.
If rearming does not queue the timer, the path queues the signal and records
the disarmed or requeue-pending transition.
The path publishes overrun, sequence, and siginfo state only after rearming
succeeds.
An injected progress failure restores the saved overrun, status, and signal
sequence fields before unlock.

The outer delivery path drops the current sighand lock before it enters the
timer serialized delivery path.
It releases the queued timer reference, restores the sighand lock, and
publishes completion.
The outer path owns lock ordering and leaves the final timer transition in
the inner path.

Arming selects absolute or relative hrtimer mode.
A relative timer on ``CLOCK_REALTIME`` migrates its selected clock callback
to the monotonic clock before it initializes and starts the hrtimer.
An absolute realtime timer retains the realtime callback.
Relative expiry adds the current hrtimer clock value with saturation.
``SIGEV_NONE`` arms the expiry without queueing the hrtimer.
All other notifications start the user-expiry hrtimer range and publish the
queued result.

Cancellation preserves the retained hrtimer result contract.
Zero reports an inactive timer, one reports removal of an active timer, and
negative one reports a running callback and requests a retry.
The set and delete paths return the retry code before they mutate the new
specification or final timer status.
The cancellation-wait path either dispatches to the selected clock callback
or applies the retained hrtimer wait primitive.

The get path copies the interval before it computes current monotonic or
realtime time.
A periodic timer advances its missed expiries when it uses ``SIGEV_NONE`` or
when it is not armed.
Expired non-``SIGEV_NONE`` timers report a one-nanosecond remaining value.
Other positive remaining values convert from kernel time to timespec state.

The set path captures the old timer state before it optionally reports the
old specification.
It cancels the old expiry, transitions to disarmed state, and installs the
new interval and overrun reset.
An injected progress failure restores every captured state field and returns
the retry code.
An empty new value completes the disarm transition.
An absolute value first applies the current time namespace.
The selected clock callback then arms the timer or queues its signal.
Deletion cancels the old expiry before it publishes disarmed state.

Retained C boundary
-------------------

The C boundary contains 34 helpers in
``include/linux/posix-timer-clock-state-rust.h``.
The helper prefix is ``rust_helper_posix_timer_``.
Every helper is enabled only with
``CONFIG_RUST_POSIX_TIMER_CLOCK_STATE``.
Each helper provides one reviewed clock-table view, timer layout access,
lock or reference operation, hrtimer or scalar conversion, signal callback,
or diagnostic.
Shared ``struct k_itimer``, ``struct k_clock``, ``struct hrtimer``, and
timespec layouts and configuration constants are not part of the helper
count.

Twelve global C controls initialize and inspect focused targets.
They use ``posix_timer_clock_state_test_`` names.
They remain outside the 34-helper production boundary.
Native and C KUnit configurations contain those controls only when
``CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST`` is enabled.
Rust also adds nine observers under
``rust_posix_timer_clock_state_test_`` in KUnit builds with the native
migration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clock table, dynamic clock, and CPU clock
     - C immutable clock table, clock-ID encoding, dynamic clock, CPU clock,
       and selected clock callbacks
     - Retained clock descriptors and callback ABIs preserve the immutable
       clock-table boundary. Rust owns encoding classification, bounds
       checks, callback dispatch, migration, cancellation retry, and
       publication.
     - selection, create, relative and absolute migration, remaining and
       forward, arm, cancellation, wait, ordering traces, and object audits.
   * - Timer, hrtimer, signal, and scalar layouts
     - C ``struct k_itimer`` access, embedded hrtimer and sigqueue
       conversion, timespec conversion, time-namespace conversion,
       hrtimer expiry and remaining adjustment
     - Retained layouts and scalar conversions preserve the generated binding
       and signal-object boundary. Rust owns state validation, field update
       order, overrun accounting, and all final transitions.
     - get and set round trips, seqcount and delivery sequence checks,
       failure rollback, KASAN Native, KCSAN, RT lockdep, and all-entry
       observation.
   * - Timer locks and delivery lock order
     - C timer lock assertion, IRQ-safe lock and unlock, sighand unlock and
       relock, hrtimer setup and start, try-cancel, wait-running, and timer
       reference release
     - Retained primitives preserve lock ownership, IRQ state, signal
       reference ownership, and hrtimer lifetime. Rust owns when each
       primitive runs and the order relative to state publication.
     - four-worker replacement, expiry and queue traces, delivery and
       rollback, PREEMPT_RT lockdep, and startup.
   * - Signal queue and diagnostic callbacks
     - C signal queue publication, invalid-timer and non-requeue warnings
     - Retained callbacks preserve signal allocation, task wakeup, and
       diagnostic formats. Rust owns validity checks, status selection,
       retry, no-send behavior, and completion order.
     - invalid queue, expiry, queue and delivery, all seventeen entry
       failures, progress rollback, and final startup.
   * - Diagnostics, failure injection, and KUnit observation
     - C warning callbacks, twelve global C controls, and nine Rust observers
     - Retained controls preserve focused target selection and direct-clock
       inspection. Rust owns instrumentation points, failure stages,
       rollback, counters, ordering traces, and all-entry observation.
     - focused isolation, commit rollback, four workers, trace ordering,
       all-entry observation, and negative gate records.
   * - Direct symbols, configuration, 34 helpers, and KUnit controls
     - Rust entry module, package header, complete fallback definitions,
       twelve C controls, nine Rust observers, and the KUnit object
     - Rust directly defines all seventeen entries and adds no module export.
       C retains complete fallback and C-only implementations, exactly 34
       helpers, and the documented controls.
     - eight builds, object and helper audits, export checks, external
       module probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk
----

A selection defect can confuse encoded dynamic clocks with CPU clocks,
accept an out-of-range table index, or return a mutable clock pointer.
A creation or cancellation defect can initialize a queued hrtimer, return
the wrong retry result, or keep a canceled timer armed.
A migration defect can keep a relative realtime timer on the realtime
callback or migrate an absolute timer.
A delivery defect can publish stale overruns, increment its signal sequence
before rearming succeeds, queue an invalid timer, or leave a periodic timer
unarmed.
A lock defect can leak the timer or sighand lock, call a signal path under
the wrong lock, or release a timer reference while it is still in use.
A get or set defect can copy a stale interval, return a zero remaining value
for an expired notification, skip time-namespace conversion, or lose the old
specification on retry.
A rollback defect can retain a new interval or overrun, leave the timer
disarmed, or omit the completion observation.
A test-control defect can observe unrelated callers, retain an injected
failure, miss a stage, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an
opaque projection or unsafe shared access.
This package exits only when Native and Production directly define all
seventeen entries.
C must retain exactly 34 helpers and the documented KUnit controls as the
complete new boundary.
All seventeen entries must remain unexported.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own clock descriptors, timer or hrtimer
  layouts, spinlocks, signal delivery, allocation, hrtimer primitives, or
  diagnostics without an opaque C projection.
* Reopen the boundary when the helper count, helper prefix, shared POSIX timer
  layouts, Kconfig gate, export metadata, or fallback ownership changes.

Ordering and invariants
-----------------------

1. ``clockid_to_kclock()`` classifies an encoded dynamic clock before it
   classifies a CPU clock.
2. A positive clock ID outside the retained table count returns ``NULL``
   without indexing the table.
3. A retained array index is computed before the immutable clock table is
   read.
4. ``common_timer_create()`` initializes the embedded hrtimer with absolute
   mode, the timer clock ID, and the direct expiry callback.
5. ``posix_timer_fn()`` recovers its timer before it acquires the timer lock.
6. The expiry callback checks timer validity before it changes status.
7. The expiry callback selects requeue-pending for a nonzero interval and
   disarmed for a zero interval.
8. The expiry callback sends the queued signal under the timer lock, releases
   the lock, and then completes.
9. ``posix_timer_queue_signal()`` asserts the timer lock before entry
   observation and state mutation.
10. Invalid timer state returns before the queue path changes status.
11. A periodic queue transition publishes requeue-pending before signal
    publication.
12. A one-shot queue transition publishes disarmed before signal publication.
13. Inner delivery compares signal and sigqueue sequences before it checks
    timer validity.
14. A sequence mismatch releases the timer lock without a signal result.
15. An invalid delivery timer emits the retained warning and releases the
    lock without a signal result.
16. A zero-interval delivery releases the lock and reports a consumed signal.
17. A periodic delivery emits the retained warning when status is not
    requeue-pending and releases the lock without a signal result.
18. Inner delivery saves overrun, status, and signal-sequence state before
    periodic rearming.
19. A failed rearm progress stage restores every saved field before unlock and
    reports rollback.
20. Successful periodic rearm publishes overrun-last, clears overrun, and
    increments the signal sequence.
21. The siginfo overrun is saturated before publication.
22. A queued rearm publishes armed status after publication.
23. A nonqueued rearm publishes status through the queue path and sends the
    signal under the timer lock.
24. Outer delivery drops the sighand lock before inner delivery starts.
25. Outer delivery releases the timer signal reference before it restores the
    sighand lock.
26. Outer delivery completes only after both locks and the reference scope
    are restored.
27. ``common_hrtimer_rearm()`` advances by the timer interval, accumulates
    overruns, and then starts the absolute user-expiry hrtimer.
28. ``common_hrtimer_remaining()`` subtracts the retained relative-time
    adjustment from the expiry delta.
29. ``common_hrtimer_forward()`` returns the original hrtimer forward result
    as a signed overrun count.
30. ``common_timer_get()`` copies a nonzero interval before it reads current
    clock time.
31. A disarmed one-shot timer returns without replacing the caller's value.
32. A periodic timer advances missed expiries when it uses ``SIGEV_NONE`` or
    when it is not armed.
33. An expired notification timer reports one nanosecond instead of a
    nonpositive remaining value.
34. ``common_hrtimer_arm()`` selects relative or absolute mode before it
    reconfigures relative realtime migration.
35. Relative ``CLOCK_REALTIME`` selects the monotonic callback and absolute
    ``CLOCK_REALTIME`` retains the realtime callback.
36. Relative arming advances the expiry with saturated addition after hrtimer
    initialization.
37. ``SIGEV_NONE`` publishes an armed expiry without queueing the hrtimer.
38. Other notifications start the hrtimer range and return its queued result.
39. ``common_hrtimer_try_to_cancel()`` preserves the inactive, removed, and
    running-callback return values.
40. ``common_timer_wait_running()`` applies the retained hrtimer wait only
    outside a focused KUnit target.
41. ``timer_wait_running()`` dispatches the cancellation wait through the
    selected clock callback.
42. ``posix_timer_set_common()`` resets overrun-last and overrun only after it
    selects the new interval.
43. ``common_timer_set()`` captures every old state field before optional old
    specification reporting.
44. ``common_timer_set()`` reports retry without changing the new
    specification when cancellation reports a running callback.
45. A progress failure after disarming restores old status, interval, overrun,
    and overrun-last before returning retry.
46. A zero new value completes the disarm transition without calling the
    clock arm callback.
47. An absolute new value applies the time namespace before the selected
    clock arm callback.
48. The selected clock arm result publishes armed state or queues the signal.
49. ``common_timer_del()`` returns retry without disarming when cancellation
    reports a running callback.
50. A successful deletion publishes disarmed state before completion.
51. Failure injection arms one entry and one stage, clears the armed target
    before return, and records rollback and completion separately.
52. Test observation applies only to the selected timer or global target.

Testing
-------

``CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``POSIX_TIMERS``.
It registers the ``posix-timer-clock-state`` suite.
Every configuration contains four common cases:

1. Clock selection for realtime, monotonic, dynamic, CPU, negative, and
   out-of-range clock IDs.
2. Common set, get, delete, disarm, and expired ``SIGEV_NONE`` behavior.
3. Invalid queue state preservation.
4. Four worker threads replacing one timer for 128 serialized rounds each.

Native builds with ``CONFIG_RUST_POSIX_TIMER_CLOCK_STATE=y`` add seven native
cases:

1. Shared timer creation, relative realtime migration, and absolute callback
   retention.
2. Remaining-time adjustment, periodic forwarding, rearming, and overrun
   accounting.
3. Expiry queue ordering, signal publication, and lock release.
4. Inner and outer delivery sequence checks, rearm publication, reference
   release, and sighand lock restoration.
5. Entry-stage failure injection and rollback for all seventeen entries.
6. Set progress rollback and state restoration.
7. Trace ordering across lock acquisition, queue publication, lock release,
   and completion.

The focused matrix ran the eleven-case suite on Native, KASAN Native, KCSAN,
and PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts selected 88 cases.
All 88 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Temporary Fallback and C-only configurations ran the four common cases at
SMP1 and SMP4 through complete C paths.
The four starts selected sixteen cases.
All sixteen passed without a failure or runtime diagnostic.
The final Fallback and C-only images disable KUnit again.

The adjacent Native matrix selects twenty-seven suites on the temporary
Native image ``#228`` at SMP4.
It combines the Stage D concurrency foundations, Stage E packages, timekeeping
read and write state, tick broadcast, timerfd, alarmtimer, POSIX CPU timers,
and hrtimer core.
The twenty-seven starts selected 240 cases.
All 240 passed with no failure, skip, or diagnostic report.
Native restores its final configuration and rebuilds the final accepted
image ``#232`` after the temporary run.

The final Native image also ran the six Stage E suites at SMP1 and SMP4.
Each CPU count selected 53 cases across the six suites.
Both starts passed 53 of 53 cases.

The final Fallback, C-only, KASAN, and Production images at SMP1 and SMP4
reach only the expected missing-root-filesystem panic.
KUnit stays disabled in all four configurations.
All eight starts pass with only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production package objects pass their final ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final image numbers are Native ``#232``, Fallback ``#120``, C-only
``#114``, KASAN ``#94``, KASAN Native ``#110``, KCSAN ``#112``,
PREEMPT_RT ``#113``, and Production ``#111``.

Package C, Rust, and KUnit objects pass the strict 2048-byte frame limit.
Full KASAN builds use ``-Wframe-larger-than=4096`` for two existing unrelated
frame-limit failures in ``fs/coredump.c`` and
``lib/tests/workqueue_rescuer_state_kunit.c``.
This package does not change either file.

The object audit reports all seventeen production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 34 helpers and zero production-entry
definitions.
Fallback, KASAN, and C-only C objects retain all seventeen complete C
production definitions and zero package helpers.
C-only has no Rust object.
Native, Fallback, and Production preserve all seventeen entries as internal
without module exports.
None of the selected entries, 34 helpers, twelve C controls, or nine Rust
observers appears in ``vmlinux.symvers``.

KUnit builds expose nine Rust test symbols under
``rust_posix_timer_clock_state_test_``, twelve global C controls under
``posix_timer_clock_state_test_``, and the static C KUnit cases.
Production, Fallback, C-only, and KASAN expose no KUnit controls.
The ``lib/tests/posix_timer_clock_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.
Temporary KUnit objects were moved out of the Fallback and C-only build
directories before the final object audit.

Independent GPL and proprietary external probes reference all seventeen
entries.
Modpost rejects all seventeen references as undefined on Native, Fallback,
and Production.
Each probe object contains all seventeen undefined references.
Modpost reports ten unresolved symbols directly and suppresses the remaining
seven warnings because of its warning limit.
No namespace violation or additional module ABI appears.

Disassembly finds all seventeen function bodies in every configuration
class:

* Native Rust: 1481 instructions.
* Production Rust: 445 instructions.
* KASAN Native Rust: 2451 instructions.
* KCSAN Rust: 1481 instructions.
* PREEMPT_RT Rust: 1481 instructions.
* Fallback C: 483 instructions.
* C-only C: 475 instructions.
* KASAN C: 1381 instructions.

Seven negative gate variants reject wrong export class, wrong helper count
33, wrong helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.

Package Rustfmt, Clippy, full Rustdoc, focused Sphinx, direct and
changed-hunk ``clang-format``, strict checkpatch, and ``git diff --check``
pass.
Focused Sphinx reports only the existing unresolved ``kernel-docs``
reference.
Strict checkpatch applies the existing permitted suppressions for
``OPEN_ENDED_LINE`` and related kernel macro patterns.
It also suppresses ``FILE_PATH_CHANGES`` because MAINTAINERS is updated, and
``USE_LOCKDEP`` for the test-only direct spinlock observation.
