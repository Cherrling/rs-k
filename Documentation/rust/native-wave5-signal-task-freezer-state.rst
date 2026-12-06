.. SPDX-License-Identifier: GPL-2.0

Wave 5 signal task and freezer state
====================================

Scope
-----

This package moves notify-signal updates, task pending classification, fatal
classification, and wait-state signal decisions into native Rust. It is the
second production package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE``. It depends on the
completed Rust signal-set package and defaults to enabled.

Direct entries
--------------

The package moves ``clear_notify_signal()``, ``__set_notify_signal()``,
``set_notify_signal()``, ``task_sigpending()``, ``signal_pending()``,
``__fatal_signal_pending()``, ``fatal_signal_pending()``, and
``signal_pending_state()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns notification clearing order, the atomic-to-scheduler barrier
position, test-and-set notification state, interruptible wake decisions,
process-kick fallback, pending-flag filtering, ``PF_NO_NOTIFY_SIGNAL``
filtering, SIGKILL membership classification, and interruptible or wake-kill
wait decisions.

C retains task and thread layouts, thread-flag atomics, task flag reads,
scheduler wake and kick primitives, signal locks and storage, freezer entry,
and the complete module fallback.

Failure behavior
----------------

A task-scoped KUnit checkpoint can force ``signal_pending_state()`` to report
no wakeup after confirming that a signal is pending. The next normal call
uses the complete classification path.

Focused tests
-------------

The ``signal_task_freezer_state`` suite covers notify transition, duplicate
set, implicit and explicit kick decisions, pending-flag filtering, notify
suppression, fatal classification, interruptible and wake-kill states, forced
failure recovery, and four-worker current-task stress.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and
LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3.

The ten focused boots pass 51 cases with five expected SMP1 concurrency skips.
Five SMP4 adjacent boots pass 373 cases. Native, KASAN, and PREEMPT_RT define
all eight entries in ``rust/kernel.o``. Fallback and C-only retain the inline
definitions.

The complete eight-entry module object builds against every configuration and
imports none of the migrated entries. Its original inline notify-set path
retains the pre-existing dependency on unexported ``wake_up_state()`` and
GPL-only ``kick_process()``. A six-entry load-safe proprietary probe builds
against every configuration, imports no migrated entry, and returns status
zero on the production SMP4 image.

The production image contains no task-freezer test object or selector. No
migrated entry or helper is exported.
