.. SPDX-License-Identifier: GPL-2.0-only

Native NAPI lifecycle
=====================

Introduction
------------

``CONFIG_RUST_NAPI_LIFECYCLE`` selects native Rust for NAPI registration,
scheduling, polling, completion, enable, disable, deletion, and teardown. The
option builds on the native Rust page, network-object, and network-device
lifecycle boundaries.

Rust defines these ten production symbols with ordinary exports:

* ``__napi_schedule()``
* ``napi_schedule_prep()``
* ``__napi_schedule_irqoff()``
* ``napi_complete_done()``
* ``netif_napi_add_weight_locked()``
* ``napi_disable_locked()``
* ``napi_disable()``
* ``napi_enable_locked()``
* ``napi_enable()``
* ``__netif_napi_del_locked()``

Rust also defines this internal entry:

* ``__napi_poll()``

The internal entry has no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* NAPI listing, duplicate registration, and initialization order.
* Scheduled, missed, disabled, and threaded state transitions.
* Per-CPU scheduling and PREEMPT_RT schedule selection.
* Deferred hard-interrupt and GRO timeout policy.
* Completion, poll-list removal, missed reschedule, and timer start.
* Enable and disable waits, deferred configuration save, and restore.
* Driver poll invocation, budget validation, and busy-poll selection.
* Repoll and reschedule selection after budget exhaustion.
* Device-list, hash, frag, GRO, notifier, and kthread teardown order.
* Kthread creation rollback when threaded mode cannot be established.

C retains these primitives:

* NAPI, network-device, softnet, GRO, timer, interrupt, and kthread layouts.
* Atomic bit and compare-exchange operations.
* Local interrupt state and per-CPU poll-list insertion.
* Net-device and control-path locks.
* NAPI ID hashes, hash lookup, and hash synchronization.
* Timers, GRO flush and cleanup, frag allocation, and skb release.
* Kthread creation and stopping, IRQ affinity, and netpoll.
* Driver poll callbacks and tracepoint delivery.
* The original ordinary export metadata.

The helper ABI is in ``include/linux/napi-lifecycle-rust.h``. The helpers
translate layouts, perform atomic and per-CPU primitives, manage locks,
hashes, timers, GRO state, IRQ affinity, and kthreads, and invoke driver
callbacks. They do not define a production NAPI lifecycle entry.

Registration
------------

``netif_napi_add_weight_locked()`` requires the network-device lock and checks
the listed state. A duplicate registration emits the original warning and
leaves the existing instance unchanged.

Rust initializes the poll list, hash node, high-resolution timer, GRO state,
driver callback, weight, owning device, and control-path owners. It warns for
a weight above the default, sets the scheduled and netpoll-service states,
sorts the NAPI into the device list, and applies device defaults for deferred
hard interrupts and GRO flush timeout.

Rust verifies that a fresh frag uses slab-backed skb data. It creates a kthread
when device or persistent configuration requests threaded mode. A kthread
failure clears the device threaded policy. Finally, Rust clears the initial
IRQ association.

The unlocked public registration helpers remain inline C wrappers that take
the device lock and call the Rust locked entry.

Scheduling
----------

``napi_schedule_prep()`` performs a compare-exchange state transition. It
rejects a pending disable, sets the scheduled bit, and sets the missed bit when
the instance is already scheduled. Only the caller that changes scheduled from
clear to set receives ``true``.

``__napi_schedule()`` masks local hard IRQs and inserts the NAPI on the
current CPU softnet list. ``__napi_schedule_irqoff()`` keeps the IRQ-disabled
contract on non-RT kernels. On PREEMPT_RT it uses the IRQ-masking entry because
the hard-IRQ-disabled assumption may not hold.

Completion
----------

``napi_complete_done()`` leaves netpoll-owned and busy-poll-owned instances
alone. On work completion it reads the GRO flush timeout and deferred
hard-interrupt count. A pending defer count extends the GRO timeout and can
request that the driver keep interrupts disabled.

Rust flushes GRO packets, removes any remaining poll-list entry under local IRQ
masking, and clears the list owner. It atomically clears scheduled, missed,
threaded-scheduled, and prefer-busy-poll state. A missed transition keeps the
scheduled state and reschedules the instance. Rust starts the pinned timer when
the final timeout is nonzero.

Enable and disable
------------------

``napi_disable_locked()`` marks the instance disabled and waits until scheduled
and netpoll-service processing ends. It then sets the disabled scheduling state,
cancels the timer, and either saves persistent configuration or removes the
NAPI ID from the hash. The disable marker is cleared before return.

``napi_disable()`` wraps the locked entry with the network-device lock.

``napi_enable_locked()`` restores persistent configuration or adds a generated
NAPI ID to the hash. Rust then requires the scheduled state and atomically
clears scheduled and netpoll-service state. Threaded state is restored only
when the device policy and kthread both exist. ``napi_enable()`` supplies the
device lock.

Deletion
--------

``__netif_napi_del_locked()`` accepts one listed, disabled NAPI and clears its
listed state. Rust checks the disabled schedule state, clears IRQ notification,
detaches persistent configuration, removes the device-list entry, frees frag
storage, cleans GRO state, and stops any kthread. The inline deletion helpers
retain the device lock and network grace periods.

Polling
-------

``__napi_poll()`` invokes the driver callback only while the scheduled state is
set. A result below the weight ends the poll round. A result above the weight
emits the original budget warning.

When the whole budget is consumed, Rust completes a pending disable. Busy-poll
preference invokes completion and reschedules when the completion returns
``true``. Otherwise Rust flushes old GRO state, detects an already rescheduled
instance, and requests a repoll through the internal state passed by the C list
walker.

Focused KUnit
-------------

``CONFIG_NAPI_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/napi_lifecycle_kunit.c``. Native Rust runs seven cases. Fallback
and C-only configurations run six cases. The cases cover:

* Registration, enable, disable, and deletion state transitions.
* Schedule, poll, and completion.
* A registered network device with cross-layer NAPI scheduling.
* Real threaded-NAPI polling through a kthread.
* Persistent NAPI configuration save and restore.
* Four concurrent scheduling workers.
* Injected kthread-creation rollback.

The test-only failure state belongs to the task that armed it. Background
polling cannot consume another test's injected failure.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with
seven of seven cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with six of six cases. Every boot powered down normally.

Native ``rust/kernel.o`` defines all ten exported entries and the internal
poll entry. Native ``net/core/dev.o`` defines none of them. Fallback and
C-only objects retain all ten exports and a local poll implementation. Native
``Module.symvers`` contains ten ordinary exports and no private exports.

External GPL and non-GPL modules linked all ten public entries. Both license
classes rejected ``__napi_poll()``. Reverse disassembly shows the Rust state,
completion, registration, teardown, and poll-policy paths. On PREEMPT_RT the
IRQ-off schedule entry intentionally aliases the IRQ-masking entry.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass.
Strict checkpatch reports only retained fatal checks, export metadata
placement, and its file-maintainer heuristic. It reports no errors or style
checks.

Risk and reopening conditions
-----------------------------

A wrong scheduled or missed transition can lose a receive interrupt or run two
pollers at once. A wrong completion transition can retain a dead poll-list
entry or rearm interrupts too early. A wrong disable transition can free a
NAPI instance while polling or a kthread still uses it.

Reopen this boundary if NAPI, softnet, GRO, timer, IRQ, kthread, or network
device layouts change. Also reopen it for atomic state semantics, PREEMPT_RT
IRQ context, NAPI ID assignment, threaded mode, persistent configuration,
device locks, GRO delivery, or driver poll contracts.
