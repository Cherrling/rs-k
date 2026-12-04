.. SPDX-License-Identifier: GPL-2.0

Wave 5 POSIX interval timer state ownership
===========================================

Scope
-----

This package moves the remaining real interval timer expiry callback and
SELinux interval timer teardown entry into the native Rust interval timer
state machine.

The package adds ``CONFIG_RUST_POSIX_ITIMER_STATE`` as a suboption of
``CONFIG_RUST_ITIMER``. The new option controls both direct entries and
defaults to enabled.

Direct entries
--------------

The package adds these unexported production entries:

* ``it_real_fn()``.
* ``clear_itimer()``.

``it_real_fn()`` is present for every native configuration. Native builds
define ``clear_itimer()`` when SELinux is enabled.

C callers enter the Rust bodies directly when
``CONFIG_RUST_POSIX_ITIMER_STATE`` is enabled. The complete C definitions
remain when the option is disabled. A C-only build uses the complete C path.

Rust ownership
--------------

Rust owns these production decisions:

* The container lookup from ``signal_struct.real_timer``.
* Selection of the thread-group PID.
* Expiry tracepoint ordering before signal delivery.
* SIGALRM delivery ordering after the expiry tracepoint.
* The ``HRTIMER_NORESTART`` callback result.
* The ordered clear operation for the real, virtual, and profiling timers.

The clear entry reuses the native Rust ``itimer_set()`` state machine. Each
of the three clear operations uses the existing signal lock, hrtimer
replacement, cancellation retry, and state transition paths.

No Rust adapter forwards either entry back to a C state machine. The two
production symbols are directly defined in ``rust/kernel.o``.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The task and signal layouts.
* The signal lock.
* Hrtimer queue, callback, cancellation, and restart operations.
* Thread-group PID and signal delivery machinery.
* Tracepoint machinery.
* SELinux exec transition ordering.
* User copies and legacy interval timer system call interfaces.

The package adds two narrow C helpers:

* ``rust_helper_itimer_expire_trace()`` emits the real timer expiry trace.
* ``rust_helper_itimer_send_sigalrm()`` sends SIGALRM to a process PID.

The helpers do not select a timer state, lock the signal structure, inspect
the timer container, or post-process a Rust result.

Expiry behavior
---------------

``it_real_fn()`` obtains the ``signal_struct`` from its embedded
``real_timer``. It reads the thread-group PID, emits the expiry trace, sends
SIGALRM, and returns ``HRTIMER_NORESTART``. The real timer is restarted only
later in the signal delivery path by ``posixtimer_rearm_itimer()``.

Signal delivery may fail when the PID has no attached task. The helper
preserves the existing C behavior by ignoring that delivery result. The
focused test exercises this error path with an allocated but unattached PID.

Clearing all timers
-------------------

``clear_itimer()`` constructs a zero interval timer specification. It gets
the current task and applies the specification to ``ITIMER_REAL``,
``ITIMER_VIRTUAL``, and ``ITIMER_PROF`` in order.

The calls use the direct native Rust ``itimer_set()`` entry. That entry keeps
the existing behavior for a zero real timer: cancel or disarm the real
hrtimer, clear its period, and clear each CPU timer.

Focused KUnit
-------------

``CONFIG_ITIMER_KUNIT_TEST`` now adds two cases:

* ``itimer_test_clear_all`` activates all three process timers, invokes
  ``clear_itimer()``, and verifies that every resulting value is zero.
* ``itimer_test_real_callback`` embeds the hrtimer in a synthetic signal
  structure, allocates a process PID, invokes ``it_real_fn()``, and verifies
  ``HRTIMER_NORESTART``.

The callback test exercises the SIGALRM delivery failure path because the
allocated PID has no attached task. The test frees the PID and waits for an
RCU grace period before release.

The existing six cases continue to cover invalid clock identifiers, real and
CPU timer lifecycles, repeated replacement, periodic rearm, and alarm
rounding.

ABI behavior
------------

``it_real_fn()`` and ``clear_itimer()`` remain internal kernel symbols. The
Rust unexported-symbol list now contains both names. Native, KASAN, and
lockdep exports contain neither name. Fallback and C-only exports also
contain neither name.

An external GPL module imported the two new Rust helpers in Native, KASAN,
and lockdep builds. Fallback and C-only modpost runs rejected the helpers as
undefined because those configurations do not build the new Rust state path.

A proprietary external module could not use the two helpers in Native,
KASAN, or lockdep because the helpers are GPL-only. Modpost rejected an
external attempt to use ``it_real_fn()`` and ``clear_itimer()`` in all five
configurations because the entries are unexported.

Each Native, KASAN, and lockdep ``Module.symvers`` has exactly two matching
records, both ``EXPORT_SYMBOL_GPL`` for the Rust helpers. Fallback and C-only
have no matching helper records.

Disassembly shows direct relocations from ``kernel/fork.o`` to
``it_real_fn()`` and from the SELinux hook object to ``clear_itimer()``.
Native Rust definitions contain the real timer container lookup, ordered
trace and signal calls, the no-restart result, and the three direct
``itimer_set()`` calls.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The final focused counts
are:

* Native Rust itimer state: 8 of 8 on SMP1 and SMP4.
* C fallback with the state option disabled: 8 of 8 on SMP1 and SMP4.
* C-only with ``CONFIG_RUST=n``: 8 of 8 on SMP1 and SMP4.
* PREEMPT_RT with lockdep: 8 of 8 on SMP1 and SMP4.
* Generic inline KASAN: 8 of 8 on SMP1 and SMP4.

The ten primary runs completed 80 passing cases with no failures or skips.
Native SMP4 adjacent runs passed ``hrtimer_core`` at 26 of 26,
``timer_wheel`` at 8 of 8, ``signal_delivery`` at 8 of 8,
``timerqueue`` at 4 of 4, and ``signal_dequeue`` at 1 of 1. The KASAN and
lockdep logs identify their instrumentation and contain no KASAN report,
lockdep complaint, ``BUG``, ``WARNING:``, Oops, RCU stall, or panic.

Object checks found two direct definitions in Native, KASAN, and lockdep
``rust/kernel.o`` files and none in the matching C timer objects. Fallback
and C-only C timer objects retain both definitions. The Rust fallback object
defines neither entry.

Validation defects found
------------------------

The first version let Rust emit ordinary exports for both internal entries.
The unexported-symbol list now suppresses that metadata. Rebuilt images show
no direct export records.

Targeted ``W=1`` compilation found an unused local in the new clear test.
The test now calls the preparation function for its side effect without
storing the pointer.

Diagnostics
-----------

Targeted ``W=1`` builds for all five configurations passed. Changed Rust code
passed Clippy, Rustdoc, and targeted rustfmt. Changed-line clang-format,
strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong container lookup can corrupt memory or send SIGALRM to an unrelated
process. A wrong trace and delivery order changes expiry observability. A
wrong callback result can duplicate periodic delivery or stop the timer
state. A wrong clear order can leave a CPU timer active across an SELinux
exec transition.

Reopen this boundary if the signal layout, real timer embedding, thread-group
PID representation, hrtimer callback ABI, tracepoint signature, signal
delivery primitive, or SELinux timer teardown sequence changes.
