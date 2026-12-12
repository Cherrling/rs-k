.. SPDX-License-Identifier: GPL-2.0

Native timerfd state
====================

Scope
-----

This package moves the timerfd file-descriptor state machine to native Rust. It
is the first package in Stage N of Wave 6.

``CONFIG_RUST_TIMERFD_STATE`` directly defines the selected production entries.
The complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``timerfd_triggered()``.
* ``timerfd_setup_cancel()``.
* ``timerfd_canceled()``.
* ``timerfd_get_remaining()``.
* ``timerfd_restart()``.
* ``timerfd_setup()``.
* ``timerfd_release()``.
* ``timerfd_poll()``.
* ``timerfd_read_iter()``.
* ``do_timerfd_settime()``.
* ``do_timerfd_gettime()``.
* ``rust_timerfd_create()``.
* ``rust_timerfd_settime()``.
* ``rust_timerfd_gettime()``.

The C ``SYSCALL_DEFINE*`` symbols remain architecture ABI wrappers. The 64-bit
settime and gettime wrappers dispatch to the Rust production entries. The
32-bit compatibility wrappers retain C format conversion and call the Rust state
machine with kernel structures.

Rust owns:

* Clock and create-flag validation, alarm capability policy, and descriptor
  creation selection.
* Clock-change cancellation registration and canceled-wait transitions.
* Expiration accounting, waitqueue publication, and remaining-time clamping.
* Periodic restart and immediate-expiration completion.
* Timer initialization, absolute or relative mode selection, time namespace
  conversion, reprogramming, and expired-start completion.
* Descriptor release ordering, poll readiness, and tick read transitions.
* Set-time input validation, timer cancellation, periodic catch-up, old-value
  reporting, cancellation-list update, and replacement.
* Get-time periodic refresh, remaining-time reporting, and interval reporting.

Retained boundary
-----------------

C retains the timerfd context, hrtimer, alarm, file, iterator, and itimerspec
layouts. C also retains the waitqueue and cancellation-list locks, RCU release,
hrtimer and alarm primitives, descriptor installation, user copies, timer
callbacks, file operations, fdinfo, ioctl, architecture syscall wrappers, and
the complete fallback.

Forty-four narrow helpers expose one field access, clock conversion, user copy,
descriptor operation, waitqueue operation, timer operation, callback handoff,
or release operation each. No helper selects create validity, cancellation
policy, restart policy, poll readiness, read accounting, timer replacement, or
release order. No helper forwards a production entry to C.

Create and cancellation
-----------------------

Rust accepts the monotonic, realtime, realtime-alarm, boottime, and
boottime-alarm clocks. It accepts only close-on-exec and nonblock create flags.
An alarm clock requires the alarm-wake capability.

Only an absolute realtime timer with cancel-on-set uses the clock-change
cancellation list. Every other set-time request removes an existing
registration. A clock change marks the timer canceled only while it remains
registered and carries the cancellation sentinel.

A relative realtime hrtimer uses the monotonic clock base. This preserves POSIX
relative-timer behavior across realtime clock changes. An absolute realtime
timer uses the realtime clock base and applies the time namespace conversion.

Timer transitions
-----------------

Expiration sets the expired bit, increments accumulated ticks, and wakes the
poll waitqueue while the timerfd lock remains held. The callback does not
restart a periodic timer.

A read or get-time operation refreshes an expired periodic timer. Rust advances
the timer by whole intervals, restarts it at the current expiry, and accounts
for the expiration that incremented the tick count before the restart.

Set-time cancellation retries after a callback finishes. An expired periodic
timer advances once before Rust reports the old remaining value and applies the
replacement. A newly started timer that is already expired completes its
expiration before set-time returns.

Read and poll
-------------

Poll reports readable only when accumulated ticks are nonzero. A read requires
an output buffer of at least eight bytes. A nonblocking read returns ``EAGAIN``
when no tick is ready.

A clock-change cancellation consumes the pending tick state and returns
``ECANCELED``. A successful read consumes the ticks and refreshes an expired
periodic timer. Rust releases the timerfd lock before it copies the tick count
to user memory.

Focused tests
-------------

``CONFIG_TIMERFD_STATE_KUNIT_TEST`` registers the ``timerfd_state`` suite.

Native configurations run thirteen cases:

* Invalid create flags and clock identifiers.
* Create, set-time, get-time, replacement, and release lifecycle.
* Invalid set-time input and invalid descriptors.
* 64-bit set-time and get-time user copies, including invalid pointers.
* Relative realtime clock-base selection and absolute clock-base selection.
* One-shot expiration, poll readiness, and read.
* Periodic restart, accumulated ticks, and remaining interval.
* Sixty-four relative and absolute timer replacements.
* Four workers with sixteen concurrent descriptor cycles each.
* Native create decisions and failure injection.
* Native cancellation registration and canceled-state transitions.
* Native read transition decisions.
* Native stage coverage.

Fallback and C-only configurations run nine cases. They execute the same
descriptor, user-copy, clock-base, expiration, periodic, replacement,
invalid-input, and four-worker tests through the C implementation.

Validation
----------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries, timerfd suite
     - 13 of 13
     - 13 of 13
   * - C fallback
     - Rust enabled, C entries
     - 9 of 9
     - 9 of 9
   * - C
     - ``CONFIG_RUST=n``
     - 9 of 9
     - 9 of 9
   * - KASAN
     - Rust entries, generic KASAN
     - 13 of 13
     - 13 of 13
   * - KCSAN
     - Rust entries, generic KCSAN
     - 13 of 13
     - 13 of 13
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 13 of 13
     - 13 of 13

Every focused run must complete the configured KUnit shutdown. KCSAN and
PREEMPT_RT with lockdep must report no diagnostic. KASAN must report no
diagnostic after timerfd startup.

The adjacent timer image enables the timerfd, hrtimer core, interval timer,
timerqueue, and timer wheel suites. SMP4 passes 59 of 59 cases. SMP1 passes
57 cases and skips the two timer-wheel tests that require multiple online CPUs.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all fourteen production entries. Native
``fs/built-in.a`` defines none of them and retains all forty-four helpers.
Fallback and C-only retain the complete C implementation and define no Rust
production entry.

The production entries, helpers, and test controls remain unexported. Automatic
Rust export metadata excludes every production and test entry. Production
contains no timerfd KUnit suite or test-control symbol. Modpost must reject an
external reference to a production entry.

Risks
-----

The create risk is accepting a flag or clock outside the timerfd contract,
missing alarm capability checks, or freeing a descriptor context twice. The
cancellation risk is a stale list registration, a missed clock-change
transition, or a canceled read that rearms the timer.

The restart risk is a double expiration, a lost periodic tick, the wrong start
mode, or a restart that wakes after the timerfd lock is released. The set-time
risk is a canceled callback race, stale old-value reporting, or a mode that
changes relative realtime semantics.

The read risk is consuming ticks before cancellation, copying while the
waitqueue lock is held, or returning ``EFAULT`` after a successful tick
consumption. The exit condition is one production definition for each entry in
every configuration class and a clean focused, adjacent, diagnostic, ABI, and
symbol matrix.
