.. SPDX-License-Identifier: GPL-2.0

Wave 5 timer wheel state and CPU hotplug ownership
==================================================

Scope
-----

This package closes the remaining timer state and initialization boundary
around the native Rust timer wheel. It adds pending observation, stack timer
debug lifetime ownership, and all six jiffy rounding entries.

The package also revalidates the existing Rust timer wheel state machine and
CPU-hotplug migration. It adds nine direct production entries and one focused
KUnit case.

Direct entries
--------------

The package adds these timer state entries:

* ``timer_pending()``.
* ``timer_init_key_on_stack()``.
* ``timer_destroy_on_stack()``.

The package adds these jiffy rounding entries:

* ``__round_jiffies_relative()``.
* ``round_jiffies()``.
* ``round_jiffies_relative()``.
* ``__round_jiffies_up_relative()``.
* ``round_jiffies_up()``.
* ``round_jiffies_up_relative()``.

C callers enter the Rust bodies directly in native builds. The original inline
pending query and rounding implementations remain when
``CONFIG_RUST_TIMER_WHEEL`` is disabled.

Rust ownership
--------------

Rust owns these pending and stack lifetime decisions:

* The pending predicate is true only when the intrusive entry has a non-null
  ``pprev`` link.
* The debug-object initialization occurs before the common timer fields are
  initialized for a timer stored on the stack.
* The debug-object destruction occurs only after the stack timer can no
  longer enter the wheel.
* The permanent stack destruction operation does not retain timer storage.

Rust owns these rounding decisions:

* The per-CPU three-jiffy skew is applied before rounding and removed after
  rounding.
* Absolute times round down only when they are less than one quarter second
  after a whole second and upward rounding is not requested.
* Absolute times round up in every other case.
* A rounded time that is not later than the supplied observation time is
  rejected and the original value is returned.
* Relative delays use one captured base jiffies value for conversion to and
  from absolute time.

The same Rust rounding core handles absolute and relative values. The same
core handles normal and upward-only rounding. C does not post-process a Rust
result for any of the six entries.

Retained C boundary
-------------------

``rust/kernel/timer_wheel.rs`` owns all nine production bodies.

C retains these shared-layout and primitive boundaries:

* ``struct timer_list`` storage and the intrusive ``entry`` field.
* A ``READ_ONCE()`` helper that reads ``entry.pprev`` for Rust.
* Debug-object registration and release.
* The common timer field initializer for the intrusive link, callback,
  callback flags, current CPU, and lockdep map.
* Jiffies access and preemption-safe current CPU identity.
* Timer bases, raw base and expiry locks, interrupt state, wheel buckets,
  bitmaps, callbacks, tracepoints, and CPU-hotplug callbacks.

The C helpers expose one layout read, debug-object operations, the common
initializer, and primitive state reads. They do not test pending state,
choose rounding direction, calculate a rounded jiffies value, or own the
stack timer lifetime sequence.

Pending and stack lifetime behavior
-----------------------------------

``timer_pending()`` reads the intrusive previous-link pointer with
``READ_ONCE()``. A non-null pointer means the timer is linked into a bucket.
A null pointer means the timer is inactive or was permanently removed.
Callers must keep the timer storage live and serialize this query with other
timer operations.

``timer_init_key_on_stack()`` first initializes the debug object in stack
mode. It then initializes the intrusive link, callback, flags, current CPU,
and lockdep map. This order lets debug-object checks identify an invalid
initialization without treating the timer as a regular object.

``timer_destroy_on_stack()`` releases the debug object after the caller has
completed cancellation and callback synchronization. The caller must not
use the timer after this call.

When debug objects are disabled, the Rust body still calls the helper
boundary. The helper performs no operation in that configuration.

Rounding behavior
-----------------

The rounding core adds ``3 * cpu`` jiffies to the input value. It rounds this
skewed value to a one-second boundary and then subtracts the skew. This
spreads timers from different CPUs while retaining one-second batching.

For normal rounding, a remainder below one quarter second rounds down. All
other remainders round up. Upward-only rounding always selects the next
boundary. The result is accepted only when it is later than the current
jiffies observation. Otherwise the original value is returned unchanged.

The relative entries add the captured current jiffies value before rounding.
They subtract the same captured value after rounding. The absolute entries
use the input value directly.

The configuration value ``CONFIG_HZ`` is used as the kernel ticks-per-second
value. The generic bindgen fallback value for ``HZ`` is not configuration
accurate and is not used.

Failure injection
-----------------

The nine entries allocate no memory and report no normal error result. Their
applicable failures are contract violations: an invalid timer pointer,
access without timer serialization, stack timer destruction before callback
completion, or use of a timer after permanent stack destruction.

The pending query is intentionally lockless. A caller that races another
timer operation can observe either valid state.

The KUnit case injects two deterministic rounding rejection paths. An
already expired value must remain unchanged. A value near the unsigned
maximum forces arithmetic wrap-around and must still match the C reference
policy exactly.

State defects found during validation
-------------------------------------

The first implementation interpreted a null ``pprev`` link as pending. The
state test exposed the inverted result, and a later detach attempt dereferenced
the null link. Rust now tests for a non-null link and the complete timer KUnit
suite passes.

The first rounding implementation used the generic ``HZ`` binding. That
binding reported 100 instead of the configured 1000 and failed the rounding
test. Rust now uses ``CONFIG_HZ``.

Focused KUnit
-------------

``CONFIG_TIMER_WHEEL_KUNIT_TEST`` now adds eight cases. The new
``timer_wheel_test_state_rounding`` case checks:

* A freshly initialized stack timer is not pending.
* The callback and selected CPU are published.
* The debug-object stack lifetime is accepted by the common timer API.
* Absolute rounding with and without the upward-only rule.
* Three CPU skew values.
* An already expired input that must remain unchanged.
* A near-maximum input that forces unsigned wrap-around.

The other seven cases continue to cover wheel index selection,
same-bucket updates, cancellation and shutdown, real expiry, repeated rearm,
remote insertion, four concurrent modifiers, and actual CPU-offline
migration.

Validation record
-----------------

All five production builds passed with ``LLVM=1``. The final focused SMP1 and
SMP4 counts are:

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust timer      8 of 8         6, 2 skipped
C fallback            Rust enabled, timer C       6, 2 skipped   4, 4 skipped
C-only                ``CONFIG_RUST=n``           6, 2 skipped   4, 4 skipped
Lockdep               PROVE_LOCKING               8 of 8         6, 2 skipped
KASAN                 Generic inline KASAN        8 of 8         6, 2 skipped
====================  ==========================  =============  =============

The ten primary runs completed 62 passing cases and 18 expected skips. The
expected skips cover SMP-only concurrency, remote placement, and CPU-hotplug
migration on one-vCPU boots. The fallback and C-only runs also skip checks
that call the Rust-only rounding helper.

Native SMP4 adjacent runs passed ``timer_wheel`` at 8 of 8, ``timerqueue``
at 4 of 4, ``itimer`` at 6 of 6, and ``hrtimer_core`` at 25 of 25. KASAN and
PREEMPT_RT with lockdep each passed ``timer_wheel`` at 8 of 8 and
``hrtimer_core`` at 25 of 25.

No final focused or adjacent log contains a KASAN report, lockdep complaint,
``BUG``, ``WARNING:``, Oops, RCU stall, or panic. KASAN SMP4 boots can log a
clocksource watchdog remote CPU read timeout during the instrumented hotplug
case. The same message appeared in earlier native runs. It does not affect
the 8 of 8 KUnit result.

ABI behavior
------------

``timer_pending()`` was formerly an inline C function with no exported
symbol. Native builds now emit one ordinary ``EXPORT_SYMBOL`` record for it.
The Rust ordinary-export allowlist includes this name.

The six former inline rounding entries and the two stack timer entries use
GPL exports. Native builds emit one generated GPL export record for each
entry.

Native, KASAN, and PREEMPT_RT with lockdep define all nine entries in
``rust/kernel.o``. ``kernel/time/timer.o`` has no production definition for
these entries and retains only the ordinary ``timer_pending`` export record.
Fallback ``kernel/time/timer.o`` keeps the six original rounding definitions.
The C-only Rust object is absent.

Five proprietary external modules built against the final images. Native,
KASAN, and PREEMPT_RT imported ``timer_pending()``. Fallback and C-only inlined
that query and imported ``timer_init_key()``. A separate GPL module imported
the six rounding entries and the two stack timer entries in all three native
build classes.

No generated Rust GPL export header contains ``timer_pending``. No native
image has an unresolved new timer state or rounding symbol.

Disassembly checks confirmed the ``pprev`` read from offset eight, the
``test`` and ``setne`` sequence in ``timer_pending()``, debug initialization
before common initialization, common initialization after the debug helper,
and rounding with the configured 1000 Hz value.

Diagnostics
-----------

Targeted ``W=1`` builds for all five configurations passed. The KASAN build
has one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``.

Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line clang-format, strict
checkpatch, and ``git diff --check`` pass. Sphinx reports only the existing
``kernel-docs`` cross-document warning.

Review conditions
-----------------

Reopen this package boundary if any of these conditions changes:

* The timer intrusive link or pending representation changes.
* Stack timer debug-object initialization or destruction ordering changes.
* The common timer initializer gains another field or debug operation.
* The ``CONFIG_HZ`` representation or jiffies comparison rules change.
* Rounding skew, downward threshold, upward-only behavior, or future-time
  rejection changes.
* A former inline entry changes export class or gains a C adapter.
* Timer base, wheel, callback, or CPU-hotplug ownership moves back into C.
