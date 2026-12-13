.. SPDX-License-Identifier: GPL-2.0

Native timer tick broadcast state
=================================

Scope
-----

This package moves the timer tick broadcast state machine to Rust. It is the
fifth package in Stage N of Wave 6.

``CONFIG_RUST_TICK_BROADCAST_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or Rust
is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``tick_install_broadcast_device()``.
* ``tick_is_broadcast_device()``.
* ``tick_broadcast_update_freq()``.
* ``tick_device_uses_broadcast()``.
* ``tick_receive_broadcast()``.
* ``tick_broadcast_control()``.
* ``tick_set_periodic_handler()``.
* ``tick_broadcast_offline()``.
* ``tick_suspend_broadcast()``.
* ``tick_resume_check_broadcast()``.
* ``tick_resume_broadcast()``.
* ``tick_check_oneshot_broadcast_this_cpu()``.
* ``__tick_broadcast_oneshot_control()``.
* ``tick_broadcast_switch_to_oneshot()``.
* ``hotplug_cpu__broadcast_tick_pull()``.
* ``tick_broadcast_oneshot_active()``.
* ``tick_broadcast_oneshot_available()``.

Sixteen entries remain internal to the kernel. ``tick_broadcast_control()``
retains its existing GPL-only export.

Rust owns broadcast device installation and replacement, periodic and oneshot
mode changes, per-CPU enter and exit decisions, local device shutdown,
reprogramming order, suspend and resume sequencing, offline mask cleanup, and
hotplug tick handoff.

Retained
--------

C retains the broadcast device, static broadcast masks, per-CPU device
topology, and raw spinlock. C also retains clockevent state transitions,
programming and exchange operations, module-reference operations, callback
implementations, hrtimer broadcast mechanics, diagnostic output, and the
complete fallback.

Sixty-five narrow helpers expose one field operation, lock operation, mask
operation, clockevent operation, callback dispatch, topology lookup, or logging
operation each. No helper owns multi-step enter, exit, install, suspend,
resume, offline, or hotplug ordering.

Broadcast lifecycle
-------------------

Device installation rejects dummy, per-CPU, C3STOP, and oneshot-incompatible
broadcast candidates. A higher-rated live candidate replaces the current
broadcast device under the broadcast lock. Module references and exchange
order stay balanced across replacement.

Periodic control updates the broadcast-on and broadcast masks before stopping
or starting the broadcast device. Oneshot enter records a CPU in the oneshot
mask, shuts down a covered local device, and programs the earliest required
broadcast event. Oneshot exit detects pending delivery, expired events, and
local reprogramming.

Suspend shuts down the selected device. Resume restores the device first and
then restarts the active periodic or oneshot mode. Offline removes a CPU from
all masks. Hotplug pull moves an hrtimer broadcast assignment away from a dying
CPU and resolves a force-mask starvation window.

Focused
-------

``CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST`` registers the
``tick_broadcast_state`` suite.

Native configurations run nine cases. Fallback and C-only configurations run
seven cases. Coverage includes candidate selection, control decisions, oneshot
enter and exit actions, periodic exit decisions, hotplug pull decisions, four
concurrent workers, install, control, oneshot, and hotplug failure injection,
and stage counters.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Adjacent timer, timerfd, alarm
timer, POSIX CPU timer, clocksource watchdog, and hrtimer suites must pass in
the same window.

Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and production
configurations must pass W=1 builds. Symbol inspection must show one production
definition for each entry. Sixteen entries must remain unexported, while
``tick_broadcast_control()`` remains GPL-only.

Risks
-----

The lock risk is a callback or clockevent operation that takes the broadcast
lock recursively. The install risk is an unbalanced module reference or a
replacement callback that survives after exchange.

The oneshot risk is a missing pending, force, or oneshot mask update. The exit
risk is reprogramming an already expired event into the future. The hotplug risk
is an hrtimer broadcast assignment left bound to a dying CPU.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
