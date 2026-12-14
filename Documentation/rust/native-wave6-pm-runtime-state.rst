.. SPDX-License-Identifier: GPL-2.0

Wave 6 runtime PM state
=======================

Scope
-----

This package moves runtime power-management reference and transition state to
Rust.

Rust directly defines these production entries:

* ``__pm_runtime_idle()``.
* ``__pm_runtime_suspend()``.
* ``__pm_runtime_resume()``.
* ``__pm_runtime_disable()``.
* ``__pm_runtime_set_status()``.
* ``__pm_runtime_use_autosuspend()``.
* ``pm_runtime_allow()``.
* ``pm_runtime_barrier()``.
* ``pm_runtime_block_if_disabled()``.
* ``pm_runtime_enable()``.
* ``pm_runtime_forbid()``.
* ``pm_runtime_get_if_active()``.
* ``pm_runtime_get_if_in_use()``.
* ``pm_runtime_irq_safe()``.
* ``pm_runtime_no_callbacks()``.
* ``pm_runtime_set_autosuspend_delay()``.
* ``pm_runtime_unblock()``.
* ``pm_schedule_suspend()``.

The native Rust object also defines the internal locked entries
``rust_pm_runtime_idle_locked()``, ``rust_pm_runtime_suspend_locked()``, and
``rust_pm_runtime_resume_locked()``.

The complete C implementation remains available when
``CONFIG_RUST_PM_RUNTIME_STATE`` is disabled.

Ownership
---------

Rust owns usage references, idle notification, suspend and resume ordering,
concurrent transition waiting, deferred resume, parent propagation, supplier
propagation, status setting, barriers, enable nesting, forbid and allow state,
irq-safe parent references, and autosuspend policy.

Rust also owns the callback success and failure publication order. A failed
suspend returns the device to active, publishes the runtime error, handles a
deferred resume, and reschedules autosuspend when a new expiration exists. A
failed resume returns the device to suspended and cancels pending work.

C retains the device-power layout, spinlocks, waitqueue, callbacks, workqueue,
hrtimer delivery, time accounting, tracing sinks, wake IRQ operations,
device-link traversal, firmware and sysfs operations, and the complete
fallback.

Reference path
--------------

An idle or suspend drop restores an underflowed usage count before returning
``-EINVAL``. A positive remaining count suppresses the transition and emits
the usage trace.

Resume with a usage reference increments before the runtime lock. A disabled
device can return an existing active result, return ``-EACCES``, or continue
transparently according to the supplied flag.

The conditional reference entries distinguish an active device from a device
that is also in use. They preserve the child-count exception and do not change
the usage count for a disabled or inactive device.

Transition path
---------------

Idle first checks admission and pending requests. A missing or disabled idle
callback moves directly to autosuspend. An asynchronous request queues work.
A synchronous request publishes the idle-notification flag while the callback
runs.

Suspend checks admission, autosuspend expiration, concurrent state, and the
no-callback flag. The successful path publishes suspended, updates the parent
child count, wakes waiters, handles deferred resume, requests parent idle, and
notifies suppliers.

Resume first handles runtime error and disabled state. It then cancels pending
requests, preserves a pending autosuspend timer, and resolves active,
resuming, or suspending state. A normal resume acquires a parent reference and
resumes the parent before the child. It resumes suppliers inside the callback
boundary. The successful path publishes active, records last busy, updates the
parent child count, wakes waiters, and queues idle notification.

A no-callback child can skip parent resume when the parent is disabled, ignores
children, or is active. This path still publishes active state and accounts
for the child.

Status and barriers
-------------------

Status setting holds a temporary disable depth across supplier and parent
transitions. A supplier failure changes the target to suspended. An active
child under an enabled, non-ignoring, inactive parent returns ``-EBUSY`` and
leaves the child status unchanged.

A status transition to suspended drops supplier references. A transition to
suspended also requests parent idle when the parent does not ignore children.
Every successful exit restores the temporary disable depth.

The barrier takes a temporary usage reference. It completes a pending resume,
cancels other pending work, stops the timer, and waits for callback or
notification completion. The reference is released after the runtime lock.

Enable and autosuspend
----------------------

Disable increments the nesting depth. At the outermost level, it preserves
time accounting, updates the barrier, and records the last runtime status.
Enable decrements the depth and rejects a blocked re-enable after system
resume.

Forbid holds one usage reference and wakes the device. Allow drops that
reference and requests idle when the usage count reaches zero. Negative
autosuspend delay and callback presence follow the existing policy.

Retained helpers
----------------

The package adds 91 narrow C helpers.

Each helper performs one layout access, lock operation, wait operation,
reference operation, callback invocation, timer or workqueue operation,
device-link traversal, parent operation, trace delivery, wake IRQ operation,
sysfs operation, or diagnostic operation.

A helper does not select an admission result, transition target, retry,
deferred resume, barrier result, enable result, or callback result.

The 16 existing production exports remain GPL-only.
``pm_runtime_block_if_disabled()`` and ``pm_runtime_unblock()`` remain
unexported. The internal locked entries, helpers, test controls, and KUnit
suite remain unexported through ``rust_unexported_symbols`` in
``rust/Makefile``.

Focused KUnit
-------------

``CONFIG_PM_RUNTIME_STATE_KUNIT_TEST`` registers the ``pm_runtime_state``
suite.

The suite has 16 cases:

1. Status rejection and nested enable state.
2. Active and suspended status transitions.
3. Conditional usage references.
4. Synchronous resume, idle, and suspend.
5. Suspend callback failure recovery.
6. Resume callback failure recovery.
7. Parent child-count and inactive-parent rejection.
8. Barrier cancellation and pending-state cleanup.
9. Immediate and delayed scheduled suspend.
10. Forbid and allow reference behavior.
11. Autosuspend delay and timer behavior.
12. Parent-managed no-callback behavior.
13. Irq-safe parent reference acquisition and release.
14. Resume of a child whose parent remains active.
15. Four workers with 64 resume-and-put cycles each.
16. Stage counter reset and bounds.

Validation
----------

The final matrix used eight W=1 configurations: Native, Fallback, C-only,
KASAN fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.

Native, KASAN native, KCSAN, and PREEMPT_RT ran all 16 focused cases on SMP1
and SMP4.
These eight runs passed 128 cases.

The package uses the existing adjacent suites:

* ``driver-lifecycle``.
* ``device-lifecycle``.
* ``bus-lifecycle``.
* ``platform-device-match``.

Every configuration ran these suites on SMP1 and SMP4.
The 14 configuration and CPU cells passed all 224 cases.
The focused and adjacent matrix selected 352 cases and passed all 352.

KCSAN also passed three consecutive SMP1 and SMP4 rounds on the final source.
No run reported a package-related failure, data race, lock-order problem, RCU
stall, invalid context, memory diagnostic, Oops, or unexpected panic.

The native Rust object defines all 18 production entries.
The native C runtime object defines none of them.
Fallback and C-only runtime objects retain all 18 C definitions.
Native, Production, and the diagnostic images contain one strong definition
of each selected entry.

``Module.symvers`` contains the 16 existing GPL exports.
The two unexported entries, the three internal locked entries, helpers, and
test controls are absent.

A public GPL module built against the native ABI.
Modpost rejected imports of ``pm_runtime_block_if_disabled()``,
``pm_runtime_unblock()``, and ``rust_pm_runtime_idle_locked()``.

The Production image started at SMP1 and SMP4 and reached the expected
missing-root-filesystem panic.

Clippy, Rustdoc, Rustfmt, changed-line clang-format, strict checkpatch, and
``git diff --check`` passed. Targeted Sphinx with ``-W`` passed after
suppressing the two pre-existing cross-directory reference warning classes
``ref.doc`` and ``ref.ref``. The checkpatch run ignored only the generic
added-file MAINTAINERS warning because the new document is already listed in
``MAINTAINERS``.

Risks
-----

The reference risk is a leaked usage or parent reference after a failed
transition.

The state risk is a callback that publishes the wrong runtime status or one
that resumes a device after a failed suspend without preserving deferred
resume state.

The parent risk is a lost error from an active parent with a runtime error, or
a missing child-count update. The barrier risk is an early exit that leaves
the temporary reference or pending work active.

The export risk is an automatic export of a helper or internal locked entry,
or a changed class for a public runtime PM API.

The exit condition is one native definition for every selected production
entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and production boot matrix.
