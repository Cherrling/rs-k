.. SPDX-License-Identifier: GPL-2.0

Wave 7 native request timeout state
===================================

Scope
-----

This package moves block request requeue dispatch, rolling timeout scans,
timeout callback reset, timer replacement, request abort, and timeout
normalization into native Rust.
``CONFIG_RUST_REQUEST_TIMEOUT_STATE`` depends on ``RUST``, ``BLOCK``, and
``RUST_ELEVATOR_SWITCH_STATE``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these thirteen production entries:

* ``__blk_mq_requeue_request()``
* ``blk_mq_requeue_request()``
* ``blk_mq_requeue_work()``
* ``blk_mq_kick_requeue_list()``
* ``blk_mq_delay_kick_requeue_list()``
* ``blk_mq_rq_timed_out()``
* ``blk_mq_req_expired()``
* ``blk_mq_check_expired()``
* ``blk_mq_handle_expired()``
* ``blk_mq_timeout_work()``
* ``blk_abort_request()``
* ``blk_rq_timeout()``
* ``blk_add_timer()``

The requeue, immediate-kick, and delayed-kick entries keep ordinary exports.
``blk_abort_request()`` keeps its GPL-only export.
The other nine entries remain unexported.

Rust owns request-reset order, scheduler requeue notification, requeue-list
lock order, delayed-work publication, requeue-list selection, insertion
destination, rolling timeout scan admission, earliest-deadline tracking,
timeout callback interpretation, timer replacement policy, queue-reference
cleanup, abort ordering, and timeout clamping.
C retains request, queue, hardware-context, tag-set, tag-map, list, timer,
workqueue, percpu-reference, and completion layouts.
C also retains list, spinlock, queue, tag iterator, workqueue, timer, RCU,
percpu-reference, tracing, diagnostic, original export metadata, and complete
fallback and C-only implementations.

Call composition
----------------

``__blk_mq_requeue_request()`` releases a driver tag, emits requeue tracing,
runs queue-QoS requeue accounting, and then, only for a started request,
stores ``MQ_RQ_IDLE`` and clears ``RQF_TIMED_OUT``.
The state reset follows the tag and accounting operations in the retained
order.

``blk_mq_requeue_request()`` first performs that reset.
It then notifies the installed scheduler, stores the request at the tail of
the queue requeue list under the retained requeue lock, and optionally
schedules immediate requeue work.
The scheduler runs before lock acquisition, and work publication follows
lock release.

``blk_mq_kick_requeue_list()`` publishes immediate requeue work on the
retained block workqueue.
``blk_mq_delay_kick_requeue_list()`` converts the requested millisecond delay
through the retained time unit and publishes delayed requeue work.

``blk_mq_requeue_work()`` finds the request queue from the embedded delayed
work, creates two local list heads, and splices both the requeue and flush
lists under the retained lock.
It removes requeue entries in list order.
Requests with ``RQF_DONTPREP`` bypass the scheduler and enter the hardware
dispatch list.
Other requeue entries enter the scheduler or software queue at the head.
Flush entries enter at the tail.
Rust runs all hardware queues after both lists are empty.

``blk_mq_rq_timed_out()`` sets ``RQF_TIMED_OUT`` before it calls the retained
driver timeout callback.
An absent callback resets the timer.
``BLK_EH_DONE`` consumes the timeout without a reset.
``BLK_EH_RESET_TIMER`` resets the timer.
Any other value uses the retained once-warning and then follows the reset
path.

``blk_mq_req_expired()`` accepts only an in-flight request without
``RQF_TIMED_OUT``.
It marks a request expired when the scan start time is after or equal to the
request deadline.
For a future deadline, it records the earliest deadline in the scan data.

``blk_mq_check_expired()`` is the first rolling scan callback.
It reports the first expired request, marks that the scan found timeout work,
and stops tag iteration.
``blk_mq_handle_expired()`` is the second scan callback.
It rechecks each request and invokes the timeout handler.

``blk_mq_timeout_work()`` uses a direct percpu queue-reference acquisition so
it can progress while a queue is freezing.
After the first rolling scan finds an expired request, Rust waits for
submitted dispatch state to quiesce, clears the recorded next deadline, and
runs the second scan.
When a future deadline remains, Rust replaces the retained queue timer with
that deadline.
When no deadline remains, Rust marks each mapped hardware context idle.
The queue reference is released on every acquired exit path.

``blk_abort_request()`` stores the current jiffies value in the request
deadline and then schedules immediate timeout work.
The deadline update precedes work publication so the scan observes the
request as expired.

``blk_rq_timeout()`` rounds the retained maximum timeout and clamps a later
request timeout to that value.
``blk_add_timer()`` applies the queue default when a request has no local
timeout, clears ``RQF_TIMED_OUT``, stores the request deadline, rounds and
clamps the queue timer deadline, and modifies the timer only when it is
inactive, earlier, or beyond the retained half-second tolerance.

Retained helpers
----------------

The package adds 52 unexported helpers with the
``rust_helper_request_timeout_`` prefix.
Eighteen helpers in ``block/blk-timeout.c`` retain request fields, jiffies,
wraparound comparisons, timeout rounding, timer state, timer updates, and
workqueue publication.
Thirty-four helpers in ``block/blk-mq.c`` retain driver-tag release, tracing,
QoS delivery, request state, scheduler notification, requeue locking and
list operations, work and list recovery, insertion dispatch, queue-running,
timeout callback ABI, tag iteration, quiesce waiting, queue-reference
operations, and hardware-context iteration.

The helpers do not select requeue order, choose a request destination,
interpret timeout callback results, select the earliest deadline, choose
timer replacement, own rollback, or decide queue cleanup order.
They remain local to the native C objects.

Failure behavior
----------------

The native failure case injects one failure at each of ten request-timeout
stages:
requeue reset, requeue admission, requeue kick, requeue work, timeout
callback, timer reset, abort, expiry check, timeout scan, and timeout
reschedule.

A reset failure stops requeue admission before request state or list links
change.
An admission failure leaves the reset request available for a later enqueue.
A kick failure retains the queued request so a later kick can publish it.
A requeue-work failure leaves both queue lists intact.
A callback failure remains isolated behind ``RQF_TIMED_OUT``.
A timer-reset failure leaves the request timeout and timer unchanged.
An abort failure leaves the prior deadline and work publication unchanged.
An expiry-check failure neither reports an expiration nor changes the next
deadline.
A scan failure leaves the queue reference and recorded deadline unchanged.
A reschedule failure releases the acquired queue reference without replacing
the timer or marking hardware contexts idle.

The same cases then execute valid recovery paths.
The controls report ten consumed failures and can reset all counters and
trace state.

KUnit isolation
---------------

The ``blk_mq_request_timeout_state`` suite has five common cases in
``lib/tests/test_request_timeout_state.c``:

* Requeue reset covers started and completed requests, state reset, flag
  clearing, scheduler notification, and requeue-list order.
* Immediate and delayed kick cover retained block-workqueue publication,
  pending state, and cancellation.
* Timer reset covers queue-default timeout, flag clearing, deadline storage,
  rounding, clamp bounds, and pending-timer state.
* Abort covers deadline publication before timeout-work scheduling.
* Four coordinated workers perform 64 rounds of requeue and removal under
  the retained queue lock.

Five native-only cases cover:

* Requeue work covers requeue and flush list splice order, boundary insertion
  priority, protected hardware dispatch, list removal, and queue cleanup.
* Timeout callbacks cover done, reset, absent, future-deadline, and
  already-timed-out behavior.
* Direct expiry covers idle, timed-out, future, earlier-deadline, expired,
  first-scan, and second-scan behavior.
* Failure recovery covers all ten injected stages and valid recovery.
* Trace capture covers all ten ordered stage observations.

The KUnit object is ``lib/tests/test_request_timeout_state.o``.
The seven controls use the ``rust_request_timeout_state_test_`` prefix.
The controls exist only with the native Rust implementation and focused KUnit
option.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all thirteen selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package production entry,
helper, or test control.

Four production entries preserve their original export classes.
The other nine entries, all 52 helpers, and seven controls remain unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT
with lockdep, and Production builds use ``LLVM=1 W=1``. Their final logs
report no compiler warning or error.
Final formal images are Native ``#47``, Fallback ``#9``, C-only ``#9``,
KASAN ``#8``, KASAN Native ``#14``, KCSAN ``#13``, PREEMPT_RT ``#13``,
and Production ``#10``.
Auxiliary Fallback, C-only, and KASAN test images are ``#10``, ``#10``, and
``#10``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all ten cases at SMP1 and
SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass all five
common cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
KCSAN uses ``nohz=off``.
The 14 focused runs cover 110 selected cases.
They pass 103 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 image ``#7`` executes the existing
``blk_mq_scheduler_state``, ``blk_mq_request_state``, and
``block_request_queue_state`` suites.
They pass 12 of 12, 8 of 8, and 4 of 4 cases.
KASAN, KASAN Native, and the KASAN test configuration pass strict 2048-byte
frame checks with byte-identical restored objects.

Object and ABI evidence
-----------------------

The object audit covers 104 non-empty production-entry definitions across
the eight formal classes with 4238 combined disassembled instructions.
It also covers 260 helper definitions with 2905 instructions and 28 isolated
control definitions with 473 instructions.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all thirteen production entries.
Their C objects define none of the entries and retain exactly 52 helpers in
each direct C class.
Native, KASAN Native, KCSAN, and PREEMPT_RT Rust objects also define the
seven isolated controls.
The Production Rust object defines no control.
Fallback, non-direct KASAN, and C-only C objects retain all thirteen complete
entry bodies and no package helper or control.
Their Rust objects define no package production entry, helper, or control.
C-only has no Rust migration object.

Three ordinary exports and the GPL-only ``blk_abort_request`` export appear
in every ``vmlinux.symvers``.
No selected helper, control, or other entry is exported.

A GPL external module resolves ``blk_abort_request``.
A proprietary external module resolves all three ordinary exports.
The Production SMP4 image loads both modules with status zero and powers off
cleanly.
A proprietary module is rejected by modpost for the GPL-only export.
An unexported probe is rejected for all nine unexported production entries
and seven controls.
A helper probe is rejected for all 52 helpers.
Clippy passes Native and Production.
After restoring standard compilation, every Rust object matches its standard
baseline byte for byte.
Rustdoc, focused Sphinx, strict checkpatch, email-format checkpatch,
``git diff --check``, and seven negative package gates pass.

Risk
----

A requeue defect can change request recovery state before tag and QoS
accounting, enqueue under the wrong lock order, or insert into the wrong
queue.
A scan defect can skip an expired request, lose the earliest deadline, call
the timeout callback twice, or hold a queue reference after failure.
A timer defect can clear the timed-out guard too early, store an unusable
deadline, or replace a later rolling timer with a later deadline.
An abort or helper defect can reverse visibility order, expose a boundary
symbol, or move timeout policy into C.

Exit condition: Rust directly defines all thirteen production entries and
owns requeue, scan, timeout callback, timer reset, abort, and cleanup policy,
while C retains only the named layouts and primitives with complete Fallback,
non-direct KASAN, and C-only implementations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production must pass the symbol,
focused, fallback, adjacent, strict-frame, startup, disassembly, lint,
documentation, external-module, and package gates.
