.. SPDX-License-Identifier: GPL-2.0-only

Native timer wheel core
=======================

Introduction
------------

``CONFIG_RUST_TIMER_WHEEL`` selects native Rust for the timer wheel core.
Rust directly defines these production entries:

* ``__mod_timer()``
* ``add_timer_on()``
* ``__timer_delete()``
* ``timer_shutdown()``
* ``__try_to_del_timer_sync()``
* ``__timer_delete_sync()``
* ``timer_shutdown_sync()``
* ``__run_timer_base()``
* ``timers_prepare_cpu()``
* ``timers_dead_cpu()``

Rust owns wheel level and bucket selection, update shortcuts, timer-base
migration, pending removal, synchronous cancellation retry, next-expiry
recalculation, expired-bucket collection, callback ordering, CPU reset, and
CPU-offline timer migration.

The public timer API remains C. The regular-export wrappers ``mod_timer()``,
``mod_timer_pending()``, ``timer_reduce()``, ``add_timer()``,
``add_timer_local()``, ``add_timer_global()``, ``timer_delete()``,
``timer_delete_sync_try()``, and ``timer_delete_sync()`` call the Rust core
entries. The GPL entries ``add_timer_on()``, ``timer_shutdown()``, and
``timer_shutdown_sync()`` are defined directly in Rust with generated GPL
export metadata.

Insertion and update
--------------------

Rust calculates the wheel level from the signed jiffies delta. It rounds each
expiry up to the selected level granularity and prevents early expiry. The
final wheel level clamps excessive timeouts to the maximum wheel range.

Rust first applies the same-timeout and reduce-only shortcuts. It then locks
the current timer base, checks shutdown state, forwards the base clock,
recalculates the destination bucket, and preserves the current intrusive node
when the bucket does not change.

For a real requeue, Rust removes the timer from its old bucket. It selects the
current CPU base from the timer flags. A timer that is not running can change
bases with the migrating flag and lock transfer. Rust publishes the
destination CPU, activates the debug object, and inserts the timer into the
selected bucket.

Rust publishes the first pending expiry only when the new bucket expires
before the cached next expiry. C performs the intrusive hlist insertion,
bitmap update, tracepoint, dynamic-tick wakeup, and callback invocation.

Expiry
------

``__run_timer_base()`` performs the unlocked next-expiry admission check,
acquires the PREEMPT_RT expiry lock and timer base lock, and enters the Rust
expiry state machine.

Rust repeats expiry batches while jiffies has reached both the base clock and
the cached next expiry. For each batch, Rust:

1. Sets the base clock to the cached next expiry.
2. Collects one expired bucket from each applicable wheel level.
3. Clears each selected pending bit and moves the bucket to a private head.
4. Advances the base clock and recalculates the next expiry.
5. Expires levels in high-to-low collection order.

C expires one timer at a time from the private bucket head. It publishes the
running timer, detaches the entry, drops and reacquires the base lock around
the callback, applies the IRQ-safety rule, and performs PREEMPT_RT wait
handling. Rust owns the surrounding batch, level, warning, clock advance, and
next-expiry decisions.

Cancellation
------------

``__timer_delete()`` handles a pending removal and permanent shutdown. Rust
holds the timer base lock while it removes the entry and clears the callback
for shutdown. Later start attempts return without enqueueing a shutdown
timer.

``__try_to_del_timer_sync()`` returns failure while the callback on the
selected base is the target timer. Otherwise Rust removes the pending entry
and applies the optional shutdown state.

``__timer_delete_sync()`` performs the lockdep and context precheck, retries
the synchronous removal, requests the PREEMPT_RT wait primitive after a
running callback, and terminates only after the callback is no longer
running. The public wrappers retain the existing return values and export
classes.

CPU hotplug
-----------

``timers_prepare_cpu()`` resets each destination timer base clock, next
expiry, recalculation state, pending state, and idle state.

``timers_dead_cpu()`` locks the destination and dead bases in the existing
order, forwards the destination clock, clears the dead running-timer pointer,
and scans every wheel bucket. C moves each intrusive timer to the destination
base while Rust owns the base loop, lock-lifetime sequence, bucket scan,
warning, and migration order.

Retained C boundary
-------------------

C retains these primitives and layouts:

* ``struct timer_list`` and the private ``struct timer_base``.
* Per-CPU base arrays, raw base locks, expiry locks, interrupt state, and lock
  transfer during base migration.
* Hlist insertion, removal, bucket movement, bitmap operations, and
  ``find_next_bit()``.
* Debug-object tracking, tracepoints, jiffies access, dynamic-tick wakeup,
  callback invocation, and callback preemption accounting.
* Timer migration hierarchy integration, next-timer-interrupt calculation,
  softirq selection, and CPU-hotplug callbacks outside the wheel core.
* Public regular-export wrappers and the complete C timer wheel fallback.

Focused KUnit
-------------

``CONFIG_TIMER_WHEEL_KUNIT_TEST`` adds seven cases:

* Wheel index selection, level bounds, early-expiry prevention, same-bucket
  selection, and next-expiry stop selection.
* Inactive, pending, shutdown, delete, and synchronous delete state.
* Real pinned expiry and callback CPU placement.
* Three repeated callback rearms.
* Remote-CPU insertion through ``add_timer_on()``.
* Four concurrent threads that repeatedly modify one timer before final
  synchronous removal.
* A pinned future timer on an offline CPU. The case offlines the CPU, checks
  that the timer remains pending and changes CPU ownership, waits for expiry
  on another CPU, and restores the CPU.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust timer      7 of 7         5, 2 skipped
C fallback            Rust enabled, timer C       6, 1 skipped   4, 3 skipped
C-only                ``CONFIG_RUST=n``           6, 1 skipped   4, 3 skipped
Lockdep               PROVE_LOCKING               7 of 7         5, 2 skipped
KASAN                 Generic inline KASAN        7 of 7         5, 2 skipped
====================  ==========================  =============  =============

The test matrix covers timer insertion, update shortcuts, cancellation,
callback expiry, repeated rearm, concurrent modification, remote insertion,
and actual CPU-offline migration. The fallback and C-only runs exercise the
original C wheel implementation.

Adjacent regressions pass the native ``timerqueue`` suite at 4 of 4 cases and
the native ``hrtimer_core`` suite at 25 of 25 cases. These suites exercise the
timer queue tree, hrtimer insertion and cancellation, and the timer APIs that
share the wheel.

Native ``rust/kernel.o`` defines all ten production entries. Native
``kernel/time/timer.o`` has only undefined references to the five internal
core entries and no definitions for the five direct production entries.
``add_timer_on``, ``timer_shutdown``, and ``timer_shutdown_sync`` retain one
GPL export each. The seven internal entries have no module export.

The C fallback object defines the original wheel implementation and none of
the Rust plan helpers. The C-only Rust object is absent. No final image has a
duplicate production definition.

Rustfmt, production Clippy, Rustdoc, focused Sphinx generation, a focused
``W=1`` build, clang-format, strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong wheel level can expire a timer early. A missed pending-bit update can
lose a bucket. A wrong base clock or next-expiry update can delay all timers
on a CPU. A wrong lock transfer can corrupt base ownership. A wrong pending
removal can strand a synchronous caller. A wrong CPU-offline scan can lose a
future timer.

Reopen this boundary if wheel geometry, bucket calculation, timer flags,
pending-map ownership, base clock or next-expiry updates, callback lock
handling, cancellation semantics, timer migration, or CPU-hotplug ordering
changes.
