.. SPDX-License-Identifier: GPL-2.0

Wave 5 hrtimer expiry state ownership
=====================================

Scope
-----

This package closes the inline expiry-state boundary around the native Rust
hrtimer state machine. It adds all nine direct expiry setters, additive
updates, getters, remaining-time calculation, and lockless queued-state query.

The package revalidates the existing Rust startup, queue, cancellation,
interrupt, clock event, and CPU-hotplug behavior with the new state entries.

Direct entries
--------------

The package adds these ordinary exported entries:

* ``hrtimer_set_expires()``.
* ``hrtimer_set_expires_range()``.
* ``hrtimer_set_expires_range_ns()``.
* ``hrtimer_add_expires()``.
* ``hrtimer_add_expires_ns()``.
* ``hrtimer_get_expires()``.
* ``hrtimer_get_softexpires()``.
* ``hrtimer_expires_remaining()``.
* ``hrtimer_is_queued()``.

C callers enter the Rust bodies directly when
``CONFIG_RUST_HRTIMER_STATE`` is enabled. The original inline definitions
remain complete when the option is disabled.

Rust ownership
--------------

Rust owns these state decisions:

* A plain expiry update stores one value in both the hard and soft fields.
* A range update stores the supplied soft expiry and a saturated hard expiry.
* A nanosecond range converts the delta to a ktime before saturated addition.
* A ktime addition uses saturation independently on both expiry fields.
* A nanosecond addition uses wrapping modular arithmetic independently on
  both expiry fields.
* Hard and soft getters return the stored fields without normalization.
* Remaining time samples the timer clock and subtracts it from the hard
  expiry.
* A queued query returns the lockless state snapshot.

Rust also uses the same private expiry state functions inside
``rust_hrtimer_requeue_same_base()`` and ``rust_hrtimer_forward()``. Those
production state machines do not call a C setter or a C add wrapper.

Retained C boundary
-------------------

C retains these shared primitives and layouts:

* ``struct hrtimer`` and its queue-linked expiry node.
* The shared ``ktime_add_safe()`` saturation primitive.
* ``hrtimer_cb_get_time()`` clock selection and time sampling.
* The ``READ_ONCE()`` helper for ``timer->is_queued``.
* Timer queues, clock bases, raw locks, callback invocation, clock events,
  timekeeping, debug objects, tracepoints, and CPU hotplug.
* The complete original inline implementation.

The C helper boundary does not select an expiry policy, update an expiry
field, add a delta, or post-process a Rust result.

Expiry behavior
---------------

``hrtimer_set_expires()`` makes the soft and hard expiries equal.
``hrtimer_set_expires_range()`` leaves the soft expiry at the supplied time
and applies ``ktime_add_safe()`` for the hard expiry.
``hrtimer_set_expires_range_ns()`` performs the same transition after
converting an unsigned nanosecond delta to the signed ktime representation.

``hrtimer_add_expires()`` applies saturated addition to both fields.
``hrtimer_add_expires_ns()`` applies the existing unsigned modular addition
to both fields. The two operations intentionally have different overflow
behavior.

``hrtimer_expires_remaining()`` does not lock the timer base. It samples the
clock selected by the timer's current base and subtracts that sample from the
hard expiry. Concurrent queue changes can therefore change the observed
clock selection, as in the original inline operation.

``hrtimer_is_queued()`` returns one lockless snapshot. The paired write in
the Rust queue state machine remains ``WRITE_ONCE()``.

Failure injection
-----------------

The entries allocate no memory and return no error status. Their applicable
failures are contract violations or arithmetic boundaries. The focused KUnit
case injects:

* A hard-expiry overflow that must saturate.
* A nanosecond delta larger than ``S64_MAX`` that must use the existing ktime
  conversion.
* A wrapping nanosecond update across ``KTIME_MAX``.
* An inactive and active lockless queued snapshot.
* A future hard expiry whose remaining time must use the timer's clock base.

Focused KUnit
-------------

``CONFIG_HRTIMER_KUNIT_TEST`` adds the
``hrtimer_core_test_expiry_state`` case. It checks all nine entries, both
saturation paths, the wrapping path, paired soft and hard updates, queued
snapshot transitions, and remaining-time calculation.

The existing hrtimer cases continue to cover timer setup, startup, queue
insertion and removal, cancellation, expiry callbacks, interrupt handling,
deferred and immediate rearm, base migration, user expiry, and forwarding.

ABI behavior
------------

All nine entries were formerly inline functions with no out-of-line symbol.
Native builds now emit one ordinary export record for each entry. The Rust
ordinary-export allowlist includes all nine names.

Native, KASAN, and PREEMPT_RT with lockdep define the entries in
``rust/kernel.o``. The native ``kernel/time/hrtimer.o`` object has no
production definition for them. Fallback and C-only builds retain the
original inline implementation.

A proprietary external module imported the five ordinary entries it
referenced in Native, KASAN, and lockdep builds. A separate GPL external
module imported all nine entries in those builds. Both modules built with
modpost. Fallback and C-only builds inlined every reference and imported no
new hrtimer state symbol.

Each Native, KASAN, and lockdep ``Module.symvers`` has exactly nine
``EXPORT_SYMBOL`` records for these entries. The generated Rust export header
has no GPL record for them because C emits the ordinary metadata. Fallback
and C-only images have no new export record.

Disassembly shows native C callers using direct relocations to the Rust
definitions. The Rust bodies update the hard and soft fields at their shared
layout offsets, use the existing ``ktime_add_safe()`` primitive, and use the
narrow ``READ_ONCE()`` helper.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The final focused SMP1
and SMP4 counts are:

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                Rust hrtimer state          26 of 26       26 of 26
C fallback            state option disabled       26 of 26       26 of 26
C-only                ``CONFIG_RUST=n``           6 of 6         6 of 6
Lockdep               PROVE_LOCKING, PREEMPT_RT   26 of 26       26 of 26
KASAN                 Generic inline KASAN        26 of 26       26 of 26
====================  ==========================  =============  =============

The ten primary runs completed 220 passing cases with no failures or skips.
The C-only configuration registered the six non-Rust hrtimer cases; it still
exercised the complete inline expiry case.

Native SMP4 adjacent runs passed ``timer_wheel`` at 8 of 8,
``timerqueue`` at 4 of 4, ``itimer`` at 6 of 6, and ``hrtimer_core`` at
26 of 26. The KASAN and lockdep logs identify their instrumentation and
contain no KASAN report, lockdep complaint, ``BUG``, ``WARNING:``, Oops, RCU
stall, or panic.

Validation defects found
------------------------

The first focused test used a general less-than assertion for the saturated
hard-expiry boundary. The expected value is exactly ``KTIME_MAX``, so the
assertion failed before it checked the implementation. The test now uses an
exact equality assertion.

The first ABI build exposed that the Rust ordinary-export allowlist prevented
automatic GPL metadata, but C did not yet emit ordinary metadata. Native,
KASAN, and lockdep modpost runs rejected the external modules. C now emits
nine ``EXPORT_SYMBOL`` records when ``CONFIG_RUST_HRTIMER_STATE`` is enabled.
The rebuilt images pass the ABI checks.

Diagnostics
-----------

Targeted ``W=1`` builds for all five configurations passed. Changed Rust code
passed Clippy, Rustdoc, and targeted rustfmt. Focused Rust Sphinx generation
passed with two existing cross-reference warnings. Changed-line
clang-format, strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong paired update can make slack and expiry disagree. A wrong saturated
range can expire early or fail to retain the maximum delay. A wrong wrapping
nanosecond update changes existing arithmetic semantics. A missing
``READ_ONCE()`` can introduce a data race. A wrong clock sample can return an
incorrect remaining time.

Reopen this boundary if the timer layout, expiry representation, safe
addition primitive, nanosecond arithmetic, clock sampling, queued-state
publication, or lockless read protocol changes.
