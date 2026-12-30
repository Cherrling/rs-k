.. SPDX-License-Identifier: GPL-2.0

Wave 8 native timecounter state
===============================

Scope
-----

This package moves timecounter initialization, wrapped cycle reads, fractional
nanosecond conversion, state publication, and their state transaction into
Rust. Rust directly defines all three production entries in
``rust/kernel/timecounter_state.rs`` and owns callback call order, cycle-delta
calculation, mask selection, carry calculation, publication order, and
test-only failure rollback.

The public cycle-counter and timecounter layouts remain C/header ABI. C also
retains the hardware read callback, field projection helpers, public inline
conversion and adjustment APIs, GPL-only export metadata, diagnostics, and the
complete inverse C implementation. No public C entry tail-calls a private Rust
entry.

``CONFIG_RUST_TIMECOUNTER_STATE`` depends on ``RUST`` and defaults to enabled.
``CONFIG_TIMECOUNTER_STATE_KUNIT_TEST`` depends on ``KUNIT``. Both Native Rust
and the complete C implementation execute the behavioral tests. Failure
injection and stage observation compile only into models that select Native
Rust and the KUnit option.

Production entries
------------------

Rust directly defines these production entries:

* ``timecounter_init()``
* ``timecounter_read()``
* ``timecounter_read_delta()``

``timecounter_init()`` and ``timecounter_read()`` retain their GPL-only export
class. ``timecounter_read_delta()`` is an unexported state transaction used by
the direct Rust public reader and by the C KUnit boundary. Their public names
and prototypes in ``include/linux/timecounter.h`` are unchanged. Each
configured selected entry has exactly one non-empty definition.

State transitions
-----------------

``timecounter_init()`` first publishes the selected cycle counter, invokes its
read callback once, records the returned cycle as ``cycle_last``, publishes
the starting nanosecond value, derives the fractional mask from the cycle
counter shift, and clears ``frac``. The selected cycle counter becomes visible
before the callback, matching the original callback and publication order.
Injected failure after the callback restores the complete previous
timecounter state.

``timecounter_read_delta()`` captures the live cycle counter and one current
hardware cycle, reads the previous anchor and masks, forms an unsigned wrapped
delta, scales it by the retained multiplier and shift, adds the retained
fractional nanoseconds, masks the new fractional remainder, publishes that
remainder, and then publishes the new cycle anchor. It returns the resulting
nanosecond delta without changing the accumulated nanosecond base. An
injected failure before publication returns zero with the previous state
intact.

``timecounter_read()`` invokes the direct state transaction, reads the existing
nanosecond base, adds the delta with original unsigned wrap semantics, and
publishes the new base. An injected failure after the nested transaction but
before public base publication restores the complete state captured at entry
and returns the restored base. The public and state transactions remain
infallible outside the KUnit controls.

Ownership and concurrency
-------------------------

``struct cyclecounter`` and ``struct timecounter`` remain public C layouts.
Rust projects and updates only their documented fields through narrow helpers.
The API owns no lock, allocation, sleep, retry, exception path, or hidden
global state. Each live timecounter has one serialized owner or an external
lock supplied by its caller when reads and public inline observation can
overlap.

The focused KUnit concurrency case starts four workers on four online CPUs.
Each worker disables local interrupts, takes the fixture's one caller-owned
raw spinlock, increments the shared cycle value, invokes the direct Rust
``timecounter_read()``, and releases the spinlock. The test checks worker CPU
affinity, monotonic returned values, loop counts, callback counts, the final
nanosecond base, the final cycle anchor, and zero final fractional state.
SMP1 skips only that four-worker case.

Retained C boundaries
---------------------

* ``struct cyclecounter``, ``struct timecounter``, field offsets, callback
  signature, and public inline ``cyclecounter_cyc2ns()``,
  ``cc_cyc2ns_backwards()``, ``timecounter_cyc2time()``, and
  ``timecounter_adjtime()`` stay in the public C/header ABI.
* The hardware cycle-counter read callback and cycle mask, multiplier, and
  shift field projections stay in C helpers. Rust owns when the callback runs,
  how the wrapped delta is formed, and how its values and result are published
  or rolled back.
* ``timecounter_init`` and ``timecounter_read`` export metadata stays at the
  existing C ``EXPORT_SYMBOL_GPL`` sites. Rust definitions remain skipped by
  automatic non-GPL export generation and retain the exact GPL-only class.
* The complete original C bodies remain under the inverse configuration. They
  build independently with Rust enabled but this package disabled and with
  ``RUST=n``. The internal C read transaction is ``static noinline`` so the
  complete named entry set remains visible in Fallback and C-only objects.
* KUnit fixture setup, callback counters, the C wrapper for the internal state
  entry, snapshots, and task cleanup stay test-only. The Native Rust control
  functions reset and arm injections, count consumed failures, and observe
  entry-stage progress.

No retained helper chooses a state transaction, invokes a policy callback,
calculates a cycle delta, accumulates nanoseconds, performs fractional carry,
publishes an anchor, or implements rollback.

Retained helpers
----------------

Direct Rust roles reference exactly 14 helpers with the
``rust_helper_timecounter_state_`` prefix. Their declarations are in
``include/linux/timecounter-state-rust.h`` and their definitions are in
``kernel/time/timecounter.c``.

* Four project the cycle-counter mask, multiplier, shift, and retained hardware
  read callback.
* Five read the cycle-counter pointer, cycle anchor, nanosecond base, fractional
  mask, and fractional nanoseconds from a live timecounter.
* Five replace those same timecounter fields under the Rust-owned state
  transaction.

The C KUnit wrapper for ``timecounter_read_delta()`` and four Native-only Rust
atomic controls are test seams. They exist only when their corresponding
options are enabled and are absent from Production and non-test roles. None is
exported.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all three entries and reference exactly 14
helpers. Their C object defines the helpers and unchanged export metadata but
no selected production entry body.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled and
disable this package. They compile the complete C state machine with no
package helper, direct Rust entry, or Rust control. C-only and C-only-test
disable Rust and compile that same implementation directly. Fallback and
C-only objects retain all three named C entry definitions, including the
internal ``timecounter_read_delta()`` body.

The C-only role is the complete Rust-disabled configuration because the
package resolves only from ``RUST``. No separate feature-disabled
configuration is needed.

Focused and adjacent tests
--------------------------

The focused suite is ``timecounter_state`` in
``lib/tests/test_timecounter_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=timecounter_state
   kunit.filter_glob=timecounter_state.timecounter_state_test_init_read
   kunit.filter_glob=timecounter_state.timecounter_state_test_wrap_and_scale
   kunit.filter_glob=timecounter_state.timecounter_state_test_inline_parity
   kunit.filter_glob=timecounter_state.timecounter_state_test_read_delta_entry
   kunit.filter_glob=timecounter_state.timecounter_state_test_failure_recovery
   kunit.filter_glob=timecounter_state.timecounter_state_test_concurrent_four_workers

The six cases cover initialization and monotonic reads, forward wrap,
full-width masks, high shifts, fractional carry, parity with all public inline
conversion and adjustment helpers, direct observation of the internal state
entry, three Native failure injections with complete rollback recovery, and
four-worker SMP4 serialization through the caller-owned lock. SMP1 skips only
the four-worker case. Fallback and C-only focused roles execute the same
behavioral and recovery suite against complete C bodies.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=clocksource_suspend_state
   kunit.filter_glob=clocksource_watchdog_state
   kunit.filter_glob=timekeeping-write-state
   kunit.filter_glob=clockevent-state
   kunit.filter_glob=tick_device_state
   kunit.filter_glob=ntp_frequency_state

Native and real PREEMPT_RT adjacent builds run every selector at SMP1 and SMP4.
The startup matrix independently boots every formal role at SMP1 and SMP4 with
KUnit disabled and admits only the expected missing-root panic.

External module ABI
-------------------

GPL external modules link both ``timecounter_init()`` and
``timecounter_read()`` in Native, Fallback, C-only, and Production roles.
Proprietary modules cannot link either symbol because both retain their
GPL-only export class. ``timecounter_read_delta()``, all 14 helpers, and every
test control cannot be linked by either module class.

The public ``struct cyclecounter`` and ``struct timecounter`` layouts, callback
signature, inline conversion functions, and adjustment function compile for
both license classes. Native, Fallback, C-only, and Production expose the same
selected callable symbol set. Retained GPL-only and ordinary reference APIs
keep their established classes.

Validation
----------

Final matrices and evidence:

* All 13 final ``LLVM=1 W=1`` roles pass with zero compiler diagnostics:
  Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real PREEMPT_RT with
  lockdep, Production, Fallback-test, C-only-test, KASAN-test, Native
  adjacent, and RT adjacent.
* The focused matrix starts 18 kernels, selects 108 cases, passes 99, skips
  nine expected SMP1 concurrency cases, and fails none. All seven exact
  selectors pass.
* The adjacent matrix starts 24 kernels, selects 192 cases, passes 186, skips
  six expected SMP1 concurrency cases, and fails none. The final run uses
  serial KVM acceleration so the frozen ``clockevent-state`` 100-microsecond
  expiry check keeps its accepted environment. No frozen clock-event source
  or test changes.
* All 16 startup-only SMP1/SMP4 boots pass and produce only the expected
  missing-root panic.
* The object, symbol, export, helper, and disassembly audit compares the
  Stage C4 parent objects with all 13 roles. All three entries are direct Rust
  definitions in direct roles; Fallback and C-only retain all three named C
  bodies. Both GPL-only public entries, the internal state entry, all 14
  helpers, and every test control retain their exact export boundary.
* The helper/adapter audit passes every check. Native removes all selected C
  bodies, adds all three direct Rust definitions, and retains exactly 14
  helpers. Fallback and C-only contain no package helper or Rust definition.
* All 56 external-module probes pass. Both public entries link only for GPL
  modules; the internal entry, helpers, and controls link for neither class;
  layouts and inline helpers compile for both; retained GPL-only and ordinary
  APIs keep their classes.
* Strict-frame checks pass all 45 objects across 13 trees at 2048 or 4096
  bytes and restore every configuration and object byte-for-byte.
* All seven negative gates reject the changed GPL export class, wrong helper
  count, wrong helper prefix, missing Fallback C body, missing Native Rust
  definition, Fallback Rust leakage, and malformed record.
* Rustfmt, both Clippy runs with byte-identical restored objects, both Rustdoc
  runs, new-file and changed-hunk clang-format, strict checkpatch, diff check,
  focused Sphinx, and commit-email checks pass on the final source.

Review conditions
-----------------

Reopen the direct-entry boundary if C retains a selected body, a public entry
tail-calls a private Rust body, or a helper chooses the cycle source, computes
the wrapped delta or fractional carry, publishes state, accumulates
nanoseconds, or performs rollback.

Keep every retained helper directly referenced by Rust. An unused helper must
not enlarge the Rust ABI. Preserve the public inline conversion and
adjustment contracts; a state-publication change must remain compatible with
those header-only observers.

Risk: A callback, ownership, or publication defect can read the wrong hardware
cycle, let concurrent callers overwrite another caller's anchor, publish a
partial fraction or anchor, wrap a full-width counter incorrectly, or return a
value inconsistent with the public inline conversion and adjustment APIs. A
rollback defect can leave a failed initialization or read partly published.
An export defect can expose the internal entry, a helper, or a test control,
change either public GPL-only class, or let Native and Fallback behavior
diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
field, callback ABI, cycle math, inline observation contract, lock rule, or
export metadata without changing public layout, pointer and callback lifetime,
serialization ownership, callback order, arithmetic result, publication order,
rollback result, or export class. The package exits only after all three
entries are direct Rust definitions, C retains exactly 14 narrow helpers and
no selected body in direct roles, complete Fallback and C-only implementations
remain, and all build, focused failure and concurrency, adjacent, startup,
strict-frame, object, disassembly, external-module ABI, seven negative gates,
lint, documentation, and package checks pass.
