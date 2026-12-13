.. SPDX-License-Identifier: GPL-2.0

Native POSIX CPU timer state
============================

Scope
-----

This package moves the POSIX CPU timer state machine to native Rust. It is the
third package in Stage N of Wave 6.

``CONFIG_RUST_POSIX_CPU_TIMER_STATE`` directly defines the selected production
entries. The option also requires task-work expiry. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``posix_cputimers_group_init()``.
* ``update_rlimit_cpu()``.
* ``thread_group_sample_cputime()``.
* ``posix_cpu_clock_getres()``.
* ``posix_cpu_clock_set()``.
* ``posix_cpu_clock_get()``.
* ``posix_cpu_timer_create()``.
* ``posix_cpu_timer_set()``.
* ``posix_cpu_timer_get()``.
* ``posix_cpu_timer_del()``.
* ``posix_cpu_timer_rearm()``.
* ``posix_cpu_timers_exit()``.
* ``posix_cpu_timers_exit_group()``.
* ``clear_posix_cputimers_work()``.
* ``posix_cputimers_init_work()``.
* ``set_process_cpu_timer()``.

All sixteen entries remain internal to the kernel. Rust owns clock validation
flow, CPU clock resolution, process or thread sampling selection, timer
creation sequence, queue insertion and removal, timer replacement, expiry
conversion, periodic overrun accounting, remaining-time calculation,
cancellation retry, process timer cache updates, exit cleanup, and task-work
reset sequence.

Retained
--------

C retains the task, signal, POSIX timer, CPU timer, POSIX CPU timer, timer
queue, and task-work layouts. C also retains sighand and timer locking, RCU
sections, PID lookup, cputime architecture reads and atomic samples,
timerqueue primitives, signal queueing, task-work callbacks, nanosleep,
syscall adapters, and the complete fallback.

Twenty-seven narrow helpers expose one field operation, lock operation, RCU or
PID lookup, cputime sample, timerqueue operation, signal operation, task-work
initialization operation, or scalar conversion each. No helper exposes a
production entry. No helper selects timer arm, replacement, cancellation,
overrun, or queue-release policy.

Timer lifecycle
---------------

Creation obtains a target PID reference and initializes the timer clock,
queue node, expiry list, and lock class. Rust rejects a clock without a
permitted target before it initializes the timer.

Replacement obtains the target task and its sighand lock. Rust handles the
concurrent expiry-list case, disarms the old queue node, computes relative or
absolute expiry, records the old timer value, and either arms the new expiry or
fires it immediately.

Deletion removes the queue node only when the timer is not on the expiry list.
Rearming advances a periodic timer by all complete intervals and accounts for
the exact boundary and overrun.

Process and exit state
----------------------

The process timer update normalizes an existing interval value, converts a new
relative value to absolute time, and updates the earliest-expiry cache. Rust
selects thread or process cputime sampling for clock reads, replacements, and
periodic rearming.

Exit removes each task or thread-group timer from all three CPU clock queues.
Task-work reset installs the shared callback, initializes its mutex, and clears
the copied scheduled flag.

Focused
-------

``CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST`` registers the
``posix_cpu_timer_state`` suite.

Native configurations run ten cases:

* Process and thread clock resolution, reads, and invalid clocks.
* Timer creation, relative arming, remaining time, replacement, and deletion.
* No-signal timer lifecycle and expired no-signal reporting.
* Periodic rearming and overrun advancement.
* Four workers that repeatedly arm and delete timers on one process queue.
* Process timer initialization.
* Native overrun, failure injection, and stage coverage.

Fallback and C-only configurations run seven lifecycle, replacement,
no-signal, rearming, process initialization, and concurrent-worker cases.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Every configuration must boot to
KUnit shutdown. The ABI checks must show the sixteen production entries are
unexported and that no external module can import them.

Risks
-----

The creation risk is a missing PID reference or duplicate queue
initialization. The replacement risk is a timer freed while its expiry list is
active, a wrong relative time, or a stale earliest expiry.

The rearm risk is an undercount at an exact interval boundary. The process risk
is a thread sample used for a process timer or a stale RLIMIT_CPU expiry. The
exit risk is a timer left on a task queue after the queue owner is released.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
