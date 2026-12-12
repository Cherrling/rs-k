.. SPDX-License-Identifier: GPL-2.0

Native alarm timer state
========================

Scope
-----

This package moves the alarm timer state machine to native Rust. It is the
second package in Stage N of Wave 6.

``CONFIG_RUST_ALARMTIMER_STATE`` directly defines the selected production
entries. The complete C implementation remains available when the option is
disabled or Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``alarm_init()``.
* ``alarmtimer_fired()``.
* ``alarm_start_timer()``.
* ``alarm_try_to_cancel()``.
* ``alarm_cancel()``.
* ``alarm_forward()``.
* ``alarm_forward_now()``.
* ``alarm_expires_remaining()``.
* ``alarm_clock_getres()``.
* ``alarm_clock_get_ktime()``.
* ``alarm_clock_timespec()``.
* ``alarm_timer_create()``.
* ``alarm_timer_arm()``.

The seven public alarm API definitions remain ``EXPORT_SYMBOL_GPL``. The clock
and POSIX timer entries remain internal to the kernel. C retains the private
POSIX callbacks that call the public Rust alarm API.

Rust owns:

* Alarm type validation, timer initialization, callback installation, and queue
  node initialization.
* Ordered timerqueue insertion and removal decisions.
* Relative expiry conversion, start ordering, expired-start removal, and active
  timer replacement.
* Cancellation retry and callback-running synchronization.
* Overrun accounting, interval forwarding, and remaining-time calculation.
* Expiration dequeue, callback delivery, and trace ordering.
* Alarm clock resolution, root time, and namespace time.
* POSIX alarm timer creation, alarm capability policy, relative or absolute
  arming, and no-signal arming.

Retained boundary
-----------------

C retains the alarm, base, hrtimer, timerqueue, task, and POSIX timer layouts.
C also retains the base spinlock, hrtimer and timerqueue primitives, tracepoint
helpers, RTC selection and suspend handling, POSIX signal locking and delivery,
task sleep scheduling, stack hrtimer setup, public API exports, and the complete
fallback.

Thirty-two narrow helpers expose one field access, lock operation, timerqueue
operation, hrtimer operation, time read, callback handoff, RTC check, or POSIX
timer operation each. No helper selects start validity, cancellation policy,
overrun accounting, clock mapping, timer creation policy, or arming policy. No
helper forwards a production entry to C.

Alarm lifecycle
---------------

Initialization validates the alarm type, programs the hrtimer callback and clock
identifier, initializes the queue node, and records the callback and inactive
state. The base lock protects every queue node transition and the matching
hrtimer state transition.

A relative start adds the base time with saturation. An absolute start uses the
caller value. Rust inserts the alarm in expiry order before it starts the
hrtimer. An expired start removes the queue node before it returns.

Cancellation removes the queue node only after the hrtimer reports that it is no
longer running. The blocking cancel retries and waits for a running callback to
finish.

Expiration and forwarding
-------------------------

The expiration callback removes the alarm under the base lock, invokes the alarm
function, records the delivery tracepoint, and requests no hrtimer restart.

Forwarding returns zero while the alarm remains in the future. When the expiry
has passed, Rust advances by all complete intervals, accounts for the exact
boundary, and returns the overrun count. Remaining time is the signed expiry
minus the current base time.

Clock and POSIX entries
-----------------------

The realtime-alarm clock maps to the realtime base. The boottime-alarm clock
maps to the boottime base. The clock entries require an available RTC alarm
device. Resolution comes from the high-resolution timer resolution, root time
comes from the selected base, and namespace time uses the selected base time
conversion.

POSIX creation rejects an unavailable alarm clock and a caller without
``CAP_WAKE_ALARM``. It initializes the embedded alarm with the POSIX signal
callback. Arming converts relative expiry to absolute time, records a no-signal
expiry without starting the hrtimer, and otherwise starts the embedded alarm.

Focused tests
-------------

``CONFIG_ALARMTIMER_STATE_KUNIT_TEST`` registers the ``alarmtimer_state``
suite.

Native configurations run twelve cases:

* Start and repeated cancellation of a future realtime alarm.
* Sixty-four absolute replacements and cancellations.
* One-shot expiry through the callback path.
* Remaining-time reporting and interval forwarding.
* Current-time forwarding and overrun accounting.
* Four workers with sixteen concurrent start and cancel cycles each.
* Native clock mapping, type validation, saturation, and relative or no-signal
  arming.
* Native start, create, and arm failure injection.
* Native RTC-backed clock reads and POSIX timer creation.
* Native POSIX alarm arming and cancellation.
* Native stage coverage.

Fallback and C-only configurations run seven cases. They execute the same
lifecycle, repeated replacement, expiry, remaining-time, forwarding,
current-time forwarding, and four-worker tests through the C implementation.

Validation
----------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries, alarm timer suite
     - 12 of 12
     - 12 of 12
   * - C fallback
     - Rust enabled, C entries
     - 7 of 7
     - 7 of 7
   * - C
     - ``CONFIG_RUST=n``
     - 7 of 7
     - 7 of 7
   * - KASAN
     - Rust entries, generic KASAN
     - 12 of 12
     - 12 of 12
   * - KCSAN
     - Rust entries, generic KCSAN
     - 12 of 12
     - 12 of 12
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 12 of 12
     - 12 of 12

Every focused run must complete the configured KUnit shutdown. KCSAN and
PREEMPT_RT with lockdep must report no diagnostic. KASAN must report no new
diagnostic outside the known pre-scheduler x86 interrupt-controller report.

The timer image enables the alarm timer, timerfd, hrtimer core, interval timer,
timerqueue, and timer wheel suites. The adjacent timer filter must pass at SMP4
and at SMP1 after the timer-wheel tests that require multiple CPUs skip.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all thirteen production entries. Native
``kernel/time/built-in.a`` defines none of them and retains all thirty-two
helpers. Fallback and C-only retain the complete C implementation and define no
Rust production entry.

The seven public API entries remain GPL-exported. The six clock, POSIX timer,
and delivery entries remain unexported. The helpers and test controls remain
unexported. Production contains no alarm timer KUnit suite or test-control
symbol. Modpost must reject a GPL-incompatible module that uses a public entry.
It must also reject any external reference to an unexported entry.

Risks
-----

The start risk is a queue entry without a matching hrtimer, a lost hrtimer with
a stale queue entry, or the wrong relative time. The cancellation risk is a
queue removal while the callback still runs or a callback after successful
cancel.

The forwarding risk is an undercount at an exact interval boundary, an overflow
in a long overrun, or a remaining-time sign error. The clock risk is the wrong
base, a missing RTC check, or a lost namespace conversion. The POSIX risk is a
timer created without alarm capability, a relative expiry treated as absolute,
or a no-signal timer placed on the hrtimer queue.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
