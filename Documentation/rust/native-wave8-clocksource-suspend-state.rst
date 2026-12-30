.. SPDX-License-Identifier: GPL-2.0

Wave 8 native clocksource suspend state
=======================================

Scope
-----

This package moves the clocksource suspend-selection and timing state in
``kernel/time/clocksource.c`` into Rust. Rust directly defines four production
entries and the three selection-state functions they use, and owns selection,
rating comparison, fallback search, timing snapshot publication, enable and
disable decisions, elapsed-cycle acceptance, callback order, and the watchdog
resume handoff.

C retains clocksource layouts and callbacks, global current and suspend
pointers, list entries and traversal primitives, cycle conversion, diagnostics,
the registration mutex, and complete C fallback and C-only implementations.
No C public entry is a tail-call adapter around a private Rust entry.

``CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE`` depends on ``RUST`` and defaults to
enabled. ``CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST`` depends on ``KUNIT``.
The test option exercises the same behavior paths with either implementation
selected. Failure injection and Rust stage controls exist only in Native
Rust.

Production entries
------------------

Rust directly defines these production entries in
``rust/kernel/clocksource_suspend_state.rs``:

* ``clocksource_start_suspend_timing()``
* ``clocksource_stop_suspend_timing()``
* ``clocksource_suspend()``
* ``clocksource_resume()``

The package also directly defines the three state decisions used by the
unchanged registration and unbinding transactions:

* ``clocksource_is_suspend()``
* ``__clocksource_suspend_select()``
* ``clocksource_suspend_select()``

All seven functions remain unexported. Their public names and prototypes in
``include/linux/clocksource.h`` are unchanged. Each configured selected entry
has exactly one non-empty definition.

State transitions
-----------------

``__clocksource_suspend_select()`` skips clocksources that stop during suspend,
emits the retained warning when a non-stop candidate advertises suspend or
resume callbacks, and replaces the selected source only when no source is
selected or the candidate has a strictly greater rating.

``clocksource_suspend_select()`` traverses the registered list in registration
order. A non-fallback request keeps the existing selection while considering
all candidates. A fallback request clears the prior selection, excludes that
old source, and searches the remaining registered sources. If no replacement
exists, the selected pointer remains NULL so ``clocksource_unbind()`` can
remove the old source. Only an injected test failure restores the prior
selection within that failing transaction.

``clocksource_start_suspend_timing()`` returns without work when no suspend
source is selected. If the supplied timekeeping source is the selected source,
it records the already accepted timekeeping cycle. Otherwise it invokes an
available enable callback; an enable failure emits the retained warning and
does not advance the snapshot. After successful enablement or when no enable
callback exists, it reads the selected source and publishes that cycle.
Injected failure rollback disables the selected source when available and
restores the previous snapshot.

``clocksource_stop_suspend_timing()`` returns zero when no source is selected.
It uses the supplied resume cycle when the timekeeping source is selected and
otherwise reads the selected source. Only a strictly greater ending cycle is
converted through the retained cycle-conversion boundary; equal or backward
cycles produce zero. A selected source distinct from the timekeeping source is
disabled after the decision. Injected failure still performs required pure
disable cleanup and returns zero.

``clocksource_suspend()`` invokes every registered suspend callback in reverse
registration order. ``clocksource_resume()`` invokes every registered resume
callback in registration order and then performs the retained watchdog resume
handoff. Callback absence is checked before each invocation, and all selected
callbacks remain live for the complete traversal.

Ownership and concurrency
-------------------------

Registration and unbinding own list mutation under ``clocksource_mutex``.
Rust selection runs inside that transaction and preserves pointer identity,
rating, fallback clearing, and failed-search NULL publication.

Timing start, timing stop, suspend, and resume run only at the established
late-suspend or early-resume points, when user processes and non-boot CPUs are
unavailable. Those paths intentionally do not acquire ``clocksource_mutex``.
Rust adds no lock, allocation, sleep, or fallible publication to the frozen
suspend snapshot and preserves all callback lifetimes.

The focused KUnit fixture is task-owned and visible only to a registered task
while local interrupts are disabled. Its four-worker case uses four distinct
online CPUs, registers each worker owner, disables interrupts in each worker,
and serializes access to the shared fixture with its raw spinlock. Cleanup
stops the workers, clears every owner, detaches the fixture, and restores
saved interrupts for both normal completion and assertion failure.

Retained C boundaries
---------------------

* ``struct clocksource``, link fields, callback fields, global current and
  suspend pointers, and the registered list stay owned by C. Rust projects and
  mutates only the documented fields through narrow helpers.
* Callback invocation, callback return values, callback ABI, and cycle
  conversion stay in C helpers. Rust owns which callback is required, when to
  invoke it, and how its result affects publication or rollback.
* ``clocksource_mutex`` and the timekeeping suspend/resume context stay C
  ownership rules. Rust follows the lock-held registration transaction and the
  lockless frozen suspend and resume paths.
* The watchdog resume callback, non-stop warning text, and enable-failure
  warning text remain retained C boundaries. Rust owns the warning decision
  and ordering.
* The complete original C selection and timing bodies remain under the inverse
  configuration. With the package disabled or ``RUST=n`` they build without
  Rust entries, package helpers, or Rust controls.
* KUnit fixture projection, owner lookup, attach/detach, count reset, and
  failure controls are test-only C boundaries. The four Rust atomic controls
  are compiled only with both the package and its KUnit option.

No retained helper chooses the selected source, fallback outcome, timing
snapshot, enable or disable decision, elapsed-cycle acceptance, callback
order, rollback branch, or diagnostic policy.

Retained helpers
----------------

Direct Rust roles reference exactly 23 helpers with the
``rust_helper_clocksource_suspend_state_`` prefix. Their declarations are in
``include/linux/clocksource-suspend-state-rust.h`` and their definitions are in
``kernel/time/clocksource.c``.

* Two read and replace the selected suspend pointer.
* Two read and publish the timing snapshot.
* Four return the first, next, last, or previous registered list entry.
* Six project non-stop flags, callback presence, and rating.
* Five invoke enable, suspend, resume, disable, and read callbacks.
* Four perform cycle conversion, watchdog handoff, and the two retained
  diagnostics.

Nine C package controls provide the task-owned KUnit fixture and selection
observation. Four Native-only Rust atomic controls reset stage observations,
arm one failure, report consumed failures, and read one entry-stage count.
These controls exist only with the KUnit option and are absent from Production,
Fallback without KUnit, C-only without KUnit, and other non-test roles. None is
exported.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all seven entries and reference exactly 23
helpers. Their C object defines the helpers and the unchanged export sites but
no selected entry body.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled and
disable this package. They compile the complete C state machine with no
package helper, direct Rust entry, or Rust control. C-only and C-only-test
disable Rust and compile that same implementation directly. Fallback and
C-only objects retain all seven named C entry definitions, including the three
internal selection-state functions.

The C-only role is the complete Rust-disabled configuration because the
package itself depends only on ``RUST``. No separate feature-disabled
configuration is needed.

Focused and adjacent tests
--------------------------

The focused suite is ``clocksource_suspend_state`` in
``lib/tests/test_clocksource_suspend_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=clocksource_suspend_state
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_selection
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_enable_rollout
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_timing
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_callbacks
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_failure_recovery
   kunit.filter_glob=clocksource_suspend_state.clocksource_suspend_state_test_concurrent_four_workers

The six cases cover rating and replacement selection, non-stop warnings,
failed enable rollout and recovery, timing start and stop across forward,
equal, backward, and boundary cycles, reverse suspend and forward resume
order, all six Native failure injections and rollback recovery, and four
workers on four online CPUs. SMP1 skips only the four-worker case. Fallback
and C-only focused roles execute the same behavioral suite against the
complete C bodies.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=clocksource_suspend_state
   kunit.filter_glob=clocksource_watchdog_state
   kunit.filter_glob=timekeeping-write-state
   kunit.filter_glob=clockevent-state
   kunit.filter_glob=tick_device_state
   kunit.filter_glob=ntp_frequency_state

Native and real PREEMPT_RT adjacent builds run each selector at SMP1 and SMP4.
The startup matrix independently boots every formal role at SMP1 and SMP4 with
KUnit disabled and requires only the expected missing-root panic.

External module ABI
-------------------

The four selected public entries and the three internal selection entries are
unexported for both GPL and proprietary modules. The 23 helpers and all test
controls are also inaccessible. The retained
``EXPORT_SYMBOL_GPL(clocks_calc_mult_shift)`` and ordinary
``EXPORT_SYMBOL(clocksource_unregister)`` keep their original license classes.
Native, Fallback, C-only, and Production expose the same selected symbol set,
and the public ``struct clocksource`` layout and callback signatures remain
unchanged.

Validation
----------

The final source-aligned matrices passed:

* All 13 final ``LLVM=1 W=1`` roles passed with zero compiler diagnostics:
  Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real PREEMPT_RT with
  lockdep, Production, Fallback-test, C-only-test, KASAN-test, Native
  adjacent, and RT adjacent.
* The focused matrix started 18 kernels, selected 108 cases, passed 99,
  skipped nine expected SMP1 concurrency cases, and failed none. All seven
  exact case selectors plus the suite selector passed.
* The adjacent matrix started 24 kernels, selected 192 cases, passed 186,
  skipped six expected SMP1 concurrency cases, and failed none. The final run
  used serial KVM acceleration for the frozen ``clockevent-state`` suite,
  whose checks arm a 100-microsecond expiry. Under TCG SMP4, that unchanged
  suite could observe the expiry after the read and return ``-ETIME`` before
  its shadow callback. No clock-event source or test changed.
* All 16 startup-only SMP1/SMP4 boots passed and produced only the expected
  missing-root panic.
* The object, symbol, export, helper, and disassembly audit compared the
  isolated Stage C4 parent objects with all 13 roles. All seven entries are
  direct Rust definitions in the direct roles; Fallback and C-only retain all
  seven named C bodies, including the three internal selection-state
  functions. Every selected entry, all 23 helpers, and every test control
  remain unexported.
* The helper/adapter audit passed all checks. Native removes every selected C
  body, adds the seven direct Rust definitions, and retains exactly 23
  helpers. Fallback and C-only objects contain no package helper or Rust
  definition.
* All 56 external-module probes passed. The seven entries, 23 helpers, and
  test controls are inaccessible to GPL and proprietary modules. The retained
  GPL-only and ordinary APIs, public layout, and callback ABI retain their
  original classes.
* Strict-frame checks passed all 43 objects across 13 trees at 2048 or 4096
  bytes and restored every configuration and object byte-for-byte.
* All seven negative gates rejected the wrong export class, helper count,
  helper prefix, missing Fallback C body, missing Native Rust definition,
  Fallback Rust leakage, and malformed record.
* Rustfmt, both Clippy runs with byte-identical restored objects, both Rustdoc
  runs, new-file and changed-hunk clang-format, strict checkpatch, Sphinx, and
  commit-email checks passed on the final source.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains a selected body, a public
  entry tail-calls a private Rust body, or a helper chooses selection,
  fallback, timing publication, enable or disable policy, cycle acceptance,
  callback order, rollback, or the watchdog handoff.
* Keep each retained helper directly referenced by Rust. An unused helper
  belongs in a C-internal projection and must not enlarge the Rust ABI.
* Do not reopen frozen clock-event, tick-device, timekeeping, NTP, namespace,
  or Wave 5--7 state to address the clock-event timing environment. Preserve
  the frozen suite and rerun its SMP4 case with serial KVM acceleration.

Risk: A selection defect can choose a stopping source, restore a removed
source after an ordinary fallback search, omit a non-stop warning, or leave
the wrong source current. A timing defect can publish a cycle before enable
succeeds, convert an equal or backward interval, skip required disable
cleanup, or return a value inconsistent with the retained callback. A callback
order defect can invoke suspend in registration order, omit watchdog resume,
call a callback after its source is released, or introduce a lock or sleep on
the lockless suspend path. An export defect can expose a selected entry or
helper, change a retained GPL or ordinary API class, or allow Fallback and Rust
behavior to diverge.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, list entry, lock, callback ABI, cycle conversion, diagnostic, watchdog
handoff, or export contract without changing the public layout, locking phase,
callback order, timing semantics, fallback behavior, or export class. The
package exits only after all seven selected entries are direct Rust
definitions, C retains exactly 23 narrow helpers and no selected body in
direct roles, complete Fallback and C-only implementations remain, and all
build, focused, failure, concurrency, adjacent, startup, strict-frame, object,
disassembly, external-module ABI, negative-gate, lint, documentation, and
package checks pass.
