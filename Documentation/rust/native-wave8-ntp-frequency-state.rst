.. SPDX-License-Identifier: GPL-2.0

Wave 8 native NTP frequency and phase state
============================================

Scope
-----

This Stage C3 package moves the non-PPS NTP frequency, phase, offset, error,
leap-second, RTC synchronization, boot initialization, and permanent tick
adjustment state machine from C into Rust. Rust directly defines all 12
production entries. Rust owns state clearing and reset publication, frequency
recalculation, PLL and FLL offset selection, linear and exponential skew
draining, opposing-offset settlement, leap transition and error growth,
timex mode application and response formatting, RTC-window selection, retry
and periodic expiry calculation, timer and work callback ordering, boot
initialization, and boot-parameter scaling and rollback.

The selected entries are the native NTP core that remains in
``kernel/time/ntp.c``. Frozen timekeeping read, write, accumulation, VDSO,
notifier, and transition-hook state remains outside this package. The
package calls those direct Rust entries and retained timekeeper boundaries
without changing their implementations.

In-kernel PPS processing is an explicit configuration boundary.
``CONFIG_RUST_NTP_FREQUENCY_STATE`` depends on ``!NTP_PPS`` so a configuration
that selects the C ``__hardpps()`` state machine keeps the complete original C
implementation and its ordinary ``hardpps()`` wrapper and export. This
prevents mixed Rust and C ownership of ``struct ntp_data``.

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust roles link the selected definitions to Rust bodies. No C public entry or
tail-call adapter supplies the selected state.

``CONFIG_RUST_NTP_FREQUENCY_STATE`` depends on ``RUST``,
``RUST_HRTIMER_ENTRY``, ``!NTP_PPS``, and
``GENERIC_CMOS_UPDATE || RTC_SYSTOHC``. It defaults to enabled.
``CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST`` depends on ``KUNIT=y``,
``!NTP_PPS``, and the same CMOS/RTC integration prerequisite.

Production entries
------------------

Rust directly defines the following entries in
``rust/kernel/ntp_frequency_state.rs``:

* ``ntp_clear()``
* ``ntp_tick_length()``
* ``ntp_get_skew_delta()``
* ``ntp_drain_skew()``
* ``ntp_get_next_leap()``
* ``second_overflow()``
* ``ntp_notify_cmos_timer()``
* ``ntp_adjtimex()``
* ``ntp_init()``
* ``ntp_tick_adj_setup()``
* ``sync_hw_clock()``
* ``sync_timer_callback()``

``ntp_init()`` and ``ntp_tick_adj_setup()`` retain their original
``.init.text`` placement. The other ten entries use normal text. Every
configured selected entry has exactly one non-empty definition. All 12 are
unexported. The separate ``CONFIG_NTP_PPS`` fallback retains its ordinary
``hardpps()`` export and unexported ``__hardpps()`` implementation.

State transitions
-----------------

``ntp_clear()`` installs the clocksource quantization adjustment supplied by
the frozen timekeeping owner, marks the selected timekeeper unsynchronized,
sets both error estimates to the phase limit, recalculates its tick length,
and clears the offset, skew, and pending-leap publication before returning.
``ntp_tick_length()``, ``ntp_get_skew_delta()``, and
``ntp_get_next_leap()`` expose the live state without transferring ownership.

``ntp_drain_skew()`` first serves an independent ``adjtime()`` correction,
converting integer and fractional permanent adjustment into a bounded amount
that matches the requested accumulation shift. It then serves an
exponential phase offset in the same direction. The entry returns the
unclaimed amount; opposing signs, zero amounts, and amounts larger than the
stored state settle without losing either correction.

``second_overflow()`` advances a pending leap request from ``TIME_OK`` to
``TIME_INS`` or ``TIME_DEL``, computes its next boundary, emits the retained
insert or delete diagnostic at the boundary, advances through ``TIME_OOP``
or ``TIME_WAIT``, and cancels a withdrawn request. It grows and clamps the
maximum error, marks the state unsynchronized at the limit, resolves opposing
phase and permanent-adjustment chunks without losing either correction, and
publishes the resulting per-tick skew rate. The returned integer is the leap
step consumed by the frozen timekeeping accumulator.

``ntp_notify_cmos_timer()`` cancels an outstanding synchronization timer when
the caller reports an offset update. It queues the serialized synchronization
work only when the core state is synchronized and the timer is not queued.
The work and timer therefore remain mutually ordered and the callback does
not republish the timer early.

``ntp_adjtimex()`` validates and applies only the selected modes. It preserves
the independent ``adjtime()`` correction, applies status, micro/nano mode,
frequency, maximum and estimated error, time constant, TAI, offset, tick, and
frequency-recalculation updates, and uses the original audit ordering. It
publishes the complete kernel timex view, including explicit zeros for the
non-PPS PPS response fields, and applies the leap-response transformation to
TAI and the displayed timestamp. Invalid values do not publish a partial
frequency or offset transition.

``ntp_tick_adj_setup()`` parses one BOM-prefixed signed 64-bit boot value. A
parse failure returns the parser error without changing the prior adjustment;
a later call can recover. A successful parse scales and installs the
permanent tick adjustment on the core timekeeper.

``sync_hw_clock()`` returns if the core state is unsynchronized or the timer
is queued. Otherwise it snapshots the retained offset, reads real time,
calculates the RTC write window, and schedules the next retry or periodic
expiry when the current second is outside that window. Inside the window it
applies the persistent-clock local-time adjustment, tries the retained
persistent-clock boundary, and, only after the boundary returns ``ENODEV``,
tries the retained RTC-class boundary. A missing device is a completed
boundary handoff; other failures rearm a short retry. ``sync_timer_callback()``
queues the work and returns ``HRTIMER_NORESTART``.

``ntp_init()`` initializes every bounded timekeeper's NTP data through the same
clear transition and then initializes the retained synchronization timer and
work layouts. It runs during boot before the callback tables become
externally publishable.

Ownership and concurrency
-------------------------

The timekeeper raw lock serializes every core NTP transition and preserves
the caller's write-seqcount relationship. Rust acquires no nested snapshot
lock while entering a selected core entry. A caller may supply a non-core
timekeeper identifier only to the entries that originally accepted one;
``ntp_get_next_leap()`` returns the maximum deadline for non-core identifiers
without reading their state.

The synchronization timer and work item are one static retained callback
pair. Hrtimer cancellation, queued inspection, expiry, and start retain their
frozen hrtimer ordering. Workqueue initialization and queuing retain the
retained workqueue ABI; a queued timer callback does not start another timer,
and the work callback serializes each persistence and RTC attempt. Publication
of the next expiry occurs after an attempt result is known, including
boundary handoff and retry.

The one assertion of synchronized core status from the unowned work callback
is a reviewed C ``READ_ONCE()`` view. Other synchronization-state changes
remain under the caller-held timekeeper lock. The package adds no global lock
and does not widen the existing timer callback or workqueue lifetime rules.

The KUnit fake NTP and synchronization state is visible only to the owning
KUnit task and only while local interrupts are disabled. All fixture users
register an owner, publish the context under an acquisition and release
sequence, and detach and restore the saved real timekeeper state before
returning from every success, assertion failure, and KUnit cleanup action.
Other CPUs and interrupt contexts cannot observe the fake state.

Shared layouts
--------------

C remains authoritative for:

* per-timekeeper ``struct ntp_data tk_ntp_data[TIMEKEEPERS_MAX]``, the active
  non-PPS field layout, and the fixed initializer;
* the static synchronization ``struct hrtimer``, ``struct work_struct``, and
  persistent RTC write offset;
* ``struct timespec64``, ``struct __kernel_timex``, ``struct audit_ntp_data``,
  timekeeper identifiers, time constants, status and mode bits, and the
  timekeeper clock query;
* the NTP, timex, audit, hrtimer, workqueue, RTC, timezone, timekeeper, and
  public tick headers;
* the boot-parameter table, work and hrtimer callback pointers, and export
  metadata; and
* the private PPS extension in the complete C fallback when ``NTP_PPS`` is
  enabled.

Rust projects these layouts through generated bindings and does not create a
parallel public structure or duplicate exported data.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* The live per-timekeeper and static synchronization storage projections. C
  owns the address of the arrays and callback objects; Rust owns every value
  transition and the selection of the live or task-owned fixture state.
* Hrtimer and workqueue initialization, queued inspection, cancellation,
  start, and work publication. C owns the frozen primitive and object
  lifetime ABI; Rust owns timer/work ordering, retry, and the callback result.
* NTP-time and real-time reads, timestamp projection, tick-length
  observation, local persistent-clock policy, timezone, persistent-clock
  update, and RTC-class open/property/time/close operations. C owns these
  clock and hardware contracts; Rust owns the update-window decision,
  fallback order, and every retry or handoff decision.
* Audit-field setters, the signed-64-bit command-line parser, and the
  reviewed unowned status observation. C owns the field, parser, and race-safe
  observation ABI; Rust owns audit ordering, validation, transactions, and
  policy.
* Three original leap and deferred/not-at-all diagnostic bodies. Rust owns
  which diagnostic runs and when it runs.
* The inverse C implementation, GPL/ordinary export metadata, and the C-only
  and PPS fallbacks. No retained C entry tail-calls a private Rust entry.

A retained helper never chooses a frequency, offset, phase drain, timex mode,
leap transition, RTC window, retry interval, work or timer ordering, or
transaction rollback.

Retained helpers
----------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects reference exactly 21 helpers with the
``rust_helper_ntp_frequency_state_`` prefix. Their declarations are in
``include/linux/ntp-frequency-state-rust.h`` and their definitions are in
``kernel/time/ntp.c``.

* Two project live NTP and synchronization storage.
* Five preserve hrtimer and workqueue initialization, queued inspection,
  cancellation, start, and queuing primitives.
* Three preserve NTP and real-time clock reads.
* Five preserve the persistent-clock, RTC-class, timezone, local-policy, and
  tick-length boundaries.
* Two preserve audit-field setters.
* One preserves the command-line signed-64-bit parser.
* One preserves the reviewed unowned status observation.
* Two preserve the original leap diagnostics.

Four Native-only Rust atomic controls reset observations, arm one failure,
read the consumed-failure count, and read one entry-stage count. Nine C
package controls provide task-owned fixture, callback, and lock seams; three
shared C controls save, restore, and project the real core state. These test
controls exist only with the KUnit option and are absent from Production,
Fallback without KUnit, and applicable C-only builds. None is exported.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all configured entries and reference exactly the
21 helpers. Their C object defines the helpers and no selected entry body.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled
and disable this package. They compile the complete original C implementation
with no package helper, direct Rust entry, or Rust control. C-only and
C-only-test disable Rust and compile the same original C implementation
directly. The package-enabled C additions are insertion-only around the
original fallback lines; the complete fallback bodies remain byte-structural
and instruction-count equivalent to the Stage C2 baseline.

The PPS fallback keeps ``CONFIG_NTP_PPS=y`` and the package and KUnit switches
disabled. Its C object retains all 12 original entries, PPS processing,
the ordinary ``hardpps()`` export contract, and no migration helper.

Focused and adjacent tests
--------------------------

The focused suite is ``ntp_frequency_state`` in
``lib/tests/test_ntp_frequency_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=ntp_frequency_state
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_frequency_and_drain
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_adjtimex_and_leap
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_sync_policy
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_tick_adjust_recovery
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_sync_failure_recovery
   kunit.filter_glob=ntp_frequency_state.ntp_frequency_state_test_concurrent_four_workers

The five shared cases cover frequency recalculation and both skew drains,
timex application and leap transitions, RTC window and retry policy, failed
boot-parameter parsing and recovery, and four workers on SMP4. The Native Rust
case adds persistent-clock and RTC failure injection with rollback and retry
recovery. Fallback, C-only, and KASAN-test run the five shared cases; the
Native-only hardware-failure case is absent. SMP1 skips only the four-worker
case with the framework's required skip accounting.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=timekeeping_read_state
   kunit.filter_glob=posix-timer-clock-state
   kunit.filter_glob=posix_cpu_timer_state
   kunit.filter_glob=tick_device_state
   kunit.filter_glob=timerfd_state
   kunit.filter_glob=clockevent-state

Native and real PREEMPT_RT adjacent builds run those suites at SMP1 and SMP4.
Every focused case enters the selected production definitions directly.

Validation
----------

The final source-aligned matrices passed:

* All 14 final ``LLVM=1 W=1`` build roles passed with zero diagnostics:
  Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real PREEMPT_RT with
  lockdep, Production, Fallback-test, C-only-test, KASAN-test, Native adjacent,
  RT adjacent, and the PPS fallback role.
* The final focused matrix started 14 kernels, selected 78 cases, passed 71,
  skipped seven expected SMP1 concurrency cases, and failed none. All six
  exact Native case selectors and the suite selector then passed serially.
* The final adjacent matrix started 24 kernels, selected 236 cases, passed
  234, skipped two expected SMP1 concurrency cases, and failed none.
* All 16 final startup-only SMP1/SMP4 boots passed and produced only the
  expected missing-root panic.
* Object, symbol, export, and disassembly ownership passed in all 14 roles:
  all 12 selected entries are unexported and directly defined by Rust in the
  Native family; Fallback and C-only retain all 12 original C bodies; PPS
  fallback retains ordinary ``hardpps()`` and unexported ``__hardpps()``; no
  helper or test control is exported.
* Helper/adapter audit passed all 26 checks. Native removes all 12 C entry
  bodies and adds the direct Rust definitions plus exactly 21 helpers;
  Fallback, C-only, and their focused variants retain equal fallback entry
  instruction counts and no migration helper.
* All 62 external-module probes passed their unexported-entry, helper,
  test-control, shared-layout, ordinary-API, GPL-only, and proprietary
  license classes.
* Strict-frame checks passed all 46 objects across all 14 trees at 2048 or
  4096 bytes and restored every configuration and object byte-for-byte.
  After the final C publication-comment and equivalent-boolean return
  correction, the 14 package C objects passed the same strict-frame and
  byte-identical restore check again; the unchanged Rust and header sources
  retain the full 46-object evidence.
* All seven negative gates rejected the intended wrong export class, helper
  count, helper prefix, missing Fallback C body, missing Native Rust
  definition, Fallback Rust leakage, and malformed record.
* Package Rustfmt passed without formatting shared ``rust/kernel/lib.rs``.
  Native and Production Clippy passed with restored objects byte-identical to
  their pre-Clippy images. Native and Production Rustdoc passed without
  diagnostics.
* New C file formatting and changed-hunk clang-format passed, as did
  ``git diff --check``. Raw strict checkpatch reported zero errors, one
  ``FILE_PATH_CHANGES`` advisory for new files, 20 ``OPEN_ENDED_LINE`` checks
  from clang-format's long FFI and KUnit signatures, and one
  ``UNDOCUMENTED_SETUP`` check for the pre-existing ``ntp_tick_adj=`` boot
  parameter relocated unchanged behind its configuration guard. With the
  documented ``FILE_PATH_CHANGES``, ``OPEN_ENDED_LINE``, and
  ``UNDOCUMENTED_SETUP`` suppressions, strict checkpatch reported zero errors,
  zero warnings, and zero checks.
* A clean focused Rust Sphinx build returned success with exactly the two
  repository baseline warnings for ``../process/kernel-docs`` and
  ``getting_llvm``; neither warning names this package or its updated
  ledgers.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains a selected body or a
  tail-call adapter, if a helper chooses frequency, phase, mode, leap, retry,
  timer or work ordering, rollback, or release policy, or if the PPS guard can
  select mixed C and Rust ownership.
* Reopen the retained timekeeper, clock, hrtimer, workqueue, RTC, and callback
  rows if a valid caller requires a new lock order, unowned status rule,
  callback lifetime, hardware fallback order, or hardware return contract.
  Do not convert frozen timekeeping, hrtimer, tick-device, or PPS state into a
  second implementation while addressing this package.
* Keep the KUnit fixture task-owned and IRQ-guarded. A wider fixture can let a
  real time callback consume fake NTP state while the live callback pair
  remains published.
