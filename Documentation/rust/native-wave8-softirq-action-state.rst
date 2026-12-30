.. SPDX-License-Identifier: GPL-2.0

Wave 8 native softirq action state
==================================

Scope
-----

This package moves the non-RT generic softirq action-state transactions into
Rust. Rust directly defines registration, pending-bit raise, pending dispatch,
bounded restart and completion, the non-RT architecture entry decisions, and
the ksoftirqd and forced-thread ktimerd daemon state in
``rust/kernel/softirq_action_state.rs``. Rust owns publication order, callback
selection and invocation order, context and preemption-count restoration,
restart and wake policy, failure rollback, and final cleanup.

C retains the public and private layouts, per-CPU pending storage, action-table
projection, interrupt and softirq context primitives, callback ABI, accounting
and tracepoints, tasklet queue initialization, daemon-thread registration, the
complete non-RT fallback and C-only implementation, and the complete
PREEMPT_RT implementation. No public C entry tail-calls a private Rust body.

``CONFIG_RUST_SOFTIRQ_ACTION_STATE`` depends on ``RUST``, ``!PREEMPT_RT``, and
``IRQ_FORCED_THREADING`` and defaults to enabled. The
``CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST`` option depends on ``KUNIT``,
``IRQ_FORCED_THREADING``, and ``!PREEMPT_RT``. Native, KASAN Native, KCSAN,
and adjacent Rust roles compile the direct entries without production test
controls; the Native, KASAN Native, and KCSAN focused roles run the public
behavior case and additionally run failure injection, stage observation, and
isolated four-worker cases. Fallback, KASAN-test Fallback, and C-only roles
run the public behavior case against the complete C bodies.

Production entries
------------------

Rust directly defines these production entries:

* ``open_softirq()``
* ``__raise_softirq_irqoff()``
* ``raise_softirq_irqoff()``
* ``raise_softirq()``
* ``do_softirq()``
* ``__do_softirq()``
* ``handle_softirqs()``
* ``invoke_softirq()``
* ``softirq_init()``
* ``raise_ktimers_thread()``
* ``run_ksoftirqd()``
* ``ksoftirqd_should_run()``
* ``run_ktimerd()``
* ``ktimerd_should_run()``
* ``ktimerd_setup()``

All 15 entries are unexported. ``__do_softirq()`` retains the
``.softirqentry.text`` section contract used by architecture IRQ-stack
callers, and ``softirq_init()`` retains ``.init.text``. Each selected entry
has exactly one non-empty definition in every direct role.

State transitions
-----------------

``open_softirq()`` snapshots the old action slot, publishes the supplied
callback, and commits. The Native failure point after action publication
restores the old slot completely.

``__raise_softirq_irqoff()`` validates the retained irqoff precondition,
captures the current CPU pending bitmap, emits the raise trace, coalesces the
new vector bit, and commits. The Native failure point after pending
publication restores the exact previous bitmap. ``raise_softirq_irqoff()``
then wakes ksoftirqd when the caller is outside interrupt or softirq context.
``raise_softirq()`` owns the surrounding retained local-IRQ save and restore
around that irqoff transaction.

``handle_softirqs()`` owns the complete bounded dispatcher:

1. Capture the task flags, time bound, and initial pending snapshot.
2. Clear the borrowed ``PF_MEMALLOC`` bit.
3. Enter softirq context, lockdep softirq context, and softirq accounting.
4. Clear the published per-CPU pending bitmap while local IRQs are disabled.
5. Enable local IRQs and visit pending vectors in ascending trailing-bit
   order.
6. For each selected callback, record statistics and entry trace before the
   callback, invoke the frozen callback ABI, emit the exit trace, detect a
   preemption-count mismatch, report it, and restore the entry count.
7. On the ksoftirqd path, report a retained RCU softirq quiescent state.
8. Disable local IRQs, re-read pending work, and restart with the same
   context only while within the time bound, without a pending reschedule
   request, and within the restart limit.
9. Otherwise retain re-raised pending work and wake ksoftirqd.
10. Exit accounting, lockdep, and softirq context in reverse order and restore
    only the saved ``PF_MEMALLOC`` bit.

The Native failure point immediately after clearing pending restores the
initial snapshot, records the failure and rollback stages, and exits through
the same complete cleanup path. A later invocation dispatches the retained
work normally.

``do_softirq()`` rejects nested interrupt context, saves local IRQs, handles
pending work through the retained architecture own-stack boundary, and
restores the saved IRQ state. The own-stack boundary reaches the directly
defined Rust ``__do_softirq()`` symbol. ``invoke_softirq()`` selects direct
IRQ-stack dispatch, own-stack dispatch, or ksoftirqd wake from the retained
forced-thread and daemon-slot state.

``softirq_init()`` initializes the C-owned tasklet queue heads and publishes
the two frozen tasklet actions in boot order. ``run_ksoftirqd()`` owns the
daemon guard, pending decision, dispatcher, guard close, and conditional
reschedule point. ``run_ktimerd()`` captures the forced-thread timer bitmap,
clears and transfers it into generic pending state, invokes the direct Rust
``__do_softirq()`` stack entry, and closes the daemon guard. The setup and
should-run callbacks expose their decisions through the same state machine.

Ownership and concurrency
-------------------------

``struct softirq_action``, ``softirq_vec[]``, ``NR_SOFTIRQS``, the per-CPU
pending bitmap, and the per-CPU ``pending_timer_softirq`` bitmap remain C
storage. Narrow helpers project and atomically update those fields; Rust owns
when each observation, publication, clear, callback, and restoration occurs.
Action-table publication preserves the existing boot-time and caller
serialization contract and introduces no new global lock.

Per-CPU pending publication remains irqoff and current-CPU. Dispatch clears
the current CPU bitmap, permits callbacks to re-raise work into that bitmap,
then re-reads it after disabling local IRQs. The restart path preserves
one entered context across its bounded iterations. The overflow path keeps
the last pending bitmap published while waking ksoftirqd.

The focused four-worker case allocates task-owned fake action and pending
contexts, disables local IRQs and preemption, pins one worker to each online
CPU, and invokes the same Rust dispatcher over the fixture backend. It checks
per-worker callback ownership, order, CPU affinity, pending and preempt
counts, and final restoration without mutating the production action vector.
SMP1 skips only this four-worker case.

Retained C boundaries
---------------------

* The public ``struct softirq_action`` ABI, fixed vector table, per-CPU pending
  storage, and tasklet queue heads stay in C layouts and helpers.
* Local IRQ save/restore, IRQ enable/disable, irqoff assertion, interrupt
  context, preemption count, softirq context entry/exit, lockdep context,
  softirq accounting, and task flag access stay in C primitives. Rust owns
  every pairing, order, mismatch decision, and final restoration.
* Registered callback identity and signature stay in C. Rust selects and
  invokes each callback in ascending vector order but does not copy or replace
  any frozen tasklet, timer, RCU, network, scheduler, or block callback.
* Kernel-stat accounting, raise/entry/exit tracepoints, preemption diagnostics,
  scheduler predicates, RCU quiescent-state reporting, jiffies and time-bound
  wrapping arithmetic, and forced-thread static-key state stay in C.
* Architecture own-stack switching stays in C. The retained boundary calls the
  direct Rust ``__do_softirq()`` symbol and does not implement dispatch state.
* ``smp_hotplug_thread`` registration, CPU-hotplug tasklet takeover,
  ksoftirqd/ktimerd creation and teardown, daemon wake, and low-priority FIFO
  setup stay in C. Their callback tables point directly to the Rust
  definitions.
* The complete non-RT fallback and C-only bodies remain under the inverse
  configuration. Internal C dispatcher and daemon entries that optimization
  could otherwise remove are retained as named ``static noinline`` bodies for
  ownership parity.
* PREEMPT_RT retains its complete local-lock, preemptible-BH, softirq-flush,
  ksoftirqd, and ktimerd implementation in C. The selected package resolves
  off under PREEMPT_RT, so no selected Rust or helper appears in that role.

No retained helper chooses a vector, clears or publishes the selected pending
bitmap, selects or invokes the callback sequence, decides restart or wake
policy, repairs a preemption count, or performs rollback.

Retained helpers
----------------

Direct Rust roles reference exactly 47 helpers with the
``rust_helper_softirq_action_state_`` prefix. Their declarations are in
``include/linux/softirq-action-state-rust.h`` and their definitions are in
``kernel/softirq.c``. They divide into these retained boundaries:

* Three action-table projection, replacement, and callback-invocation helpers.
* Three current-CPU pending-bitmap read, replacement, and coalescing helpers.
* Seven local-IRQ, interrupt-context, irqoff-assertion, and own-stack helpers.
* Eleven softirq-context, lockdep, accounting, task-flag, and preemption-count
  helpers.
* Five statistics, tracepoint, and preemption-diagnostic helpers.
* Five time, scheduler, and RCU-observation helpers.
* Six forced-thread, ksoftirqd-slot, wake, run-guard, and reschedule helpers.
* Four forced-timer bitmap and FIFO-policy helpers.
* Three tasklet-queue initialization and frozen-action projection helpers.

Every helper is declared once, defined once, and referenced by Rust. None
chooses policy, publishes a complete state transition, or owns rollback.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, Production, and Native adjacent Rust objects
directly define all 15 entries and reference exactly 47 helpers. Their C
object defines the 47 helpers and no selected production body. Native and
Production C objects refer to directly defined Rust entries across retained
callback tables and context primitives.

Fallback and non-direct KASAN keep Rust enabled while disabling this package;
C-only disables Rust. All three compile the complete original non-RT C state
machine with no package helper, selected Rust definition, or Rust control.
Their C objects retain all 15 named C entry bodies. The temporary
Fallback-test, C-only-test, and KASAN-test roles execute the public behavior
case against those complete C bodies before each tree is restored to its
formal configuration.

PREEMPT_RT with lockdep resolves the non-RT package and focused test option
off and retains the complete real-time C implementation. It builds the KUnit
core and runs the six adjacent suites but contains no selected Rust body,
package helper, or Rust control.

Focused and adjacent tests
--------------------------

The focused suite is ``softirq_action_state`` in
``lib/tests/test_softirq_action_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=softirq_action_state
   kunit.filter_glob=softirq_action_state.softirq_state_test_registration_raise
   kunit.filter_glob=softirq_action_state.softirq_state_test_dispatch_restart
   kunit.filter_glob=softirq_action_state.softirq_state_test_bounded_policy
   kunit.filter_glob=softirq_action_state.softirq_state_test_preempt_repair
   kunit.filter_glob=softirq_action_state.softirq_state_test_failure_recovery
   kunit.filter_glob=softirq_action_state.softirq_state_test_daemon_handoff
   kunit.filter_glob=softirq_action_state.softirq_state_test_production_daemon_state
   kunit.filter_glob=softirq_action_state.softirq_state_test_public_raise
   kunit.filter_glob=softirq_action_state.softirq_state_test_do_and_invoke
   kunit.filter_glob=softirq_action_state.softirq_state_test_concurrent_four_workers

The ten Native cases cover registration publication and rollback, raise
coalescing and wake suppression, ascending dispatch and restart, callback
preemption repair, three failure-injection stages with clean retry, daemon
handoff, internal daemon decisions, public raise/empty-dispatch behavior,
architecture entry selection, and isolated four-worker state. SMP1 skips only
the four-worker case. Fallback, KASAN-test Fallback, and C-only execute
``softirq_state_test_public_raise`` through only the public
``__raise_softirq_irqoff()``, ``raise_softirq_irqoff()``, ``raise_softirq()``,
and ``do_softirq()`` entries while restoring every per-CPU bitmap before
returning.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=tasklet_lifecycle
   kunit.filter_glob=irq-thread-state
   kunit.filter_glob=irq_work
   kunit.filter_glob=hrtimer_core
   kunit.filter_glob=timerqueue
   kunit.filter_glob=rcu_callback_lifecycle

Native, Fallback-test, and real PREEMPT_RT roles run every selector at SMP1
and SMP4. The RT SMP4 ``hrtimer_core`` run reports one established frozen
warning from ``hrtimer_cancel`` during
``hrtimer_core_test_cancel_wait``. The B6 pre-change C control and Stage C2
evidence reproduce the same warning without this package, and the case still
passes. The matrix accepts only that exact call path and warning while
continuing to reject every other diagnostic.

External-module ABI
-------------------

All 15 selected entries, all 47 helpers, and all eight Native test controls
remain unexported. GPL and proprietary external-module probes cannot link
them in Native, Fallback, C-only, or Production builds. The public
``struct softirq_action`` layout and callback field, softirq numbering, and
hotplug-safe mask compile unchanged for both license classes. Existing
ordinary ``_local_interrupt_save_state()`` remains linkable by both classes,
while existing GPL-only ``irq_work_sync()`` remains linkable only by GPL
modules.

Validation
----------

Final matrices and evidence:

* All nine final ``LLVM=1 W=1`` roles pass with zero compiler diagnostics:
  Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real PREEMPT_RT with
  lockdep, Production, and Native adjacent.
* The focused matrix starts 12 kernels, selects 66 cases, passes 63, skips
  three expected SMP1 concurrency cases, and fails none. All 15 exact
  selectors pass. The temporary Fallback-test, C-only-test, and KASAN-test
  roles execute the public inverse case; their formal trees are restored and
  rebuilt byte-identically.
* The adjacent matrix starts 36 kernels, selects 356 cases, passes 346, skips
  ten expected SMP1 concurrency cases, and fails none. The real PREEMPT_RT
  SMP4 ``hrtimer_core`` run retains the one established frozen warning path
  reproduced by the B6 C control and Stage C2 evidence; every other
  diagnostic is rejected.
* All 16 startup-only SMP1/SMP4 boots pass with only the expected missing-root
  panic and no KUnit activity.
* Object, helper/adapter, export, and disassembly audits pass across the
  formal and adjacent roles. Native, KASAN Native, and KCSAN directly define
  all 15 entries and reference exactly 47 helpers; Production and Native
  adjacent do the same without test controls. Fallback, KASAN Fallback, and
  C-only retain all 15 original C definitions with no selected Rust body or
  package helper. PREEMPT_RT retains its independent C implementation with no
  selected Rust body or helper. The two required section placements and all
  direct stack-entry relocations are correct.
* Strict-frame checks pass all 32 objects across nine trees at 2048 or 4096
  bytes and restore every configuration and object byte-for-byte.
* All 48 external-module probes pass. Every selected entry, helper, and
  control fails to link for both license classes; the public ABI layout
  compiles for both; retained ordinary ``_local_interrupt_save_state()``
  links for both while retained GPL-only ``irq_work_sync()`` links only for
  GPL modules.
* All seven negative gates reject the changed export class, wrong 48-helper
  count, wrong prefix, missing Fallback C bodies, missing Native Rust direct
  definitions, Fallback Rust leakage, and malformed record.
* Rustfmt, both Clippy runs with byte-identical restored objects, both Rustdoc
  runs, changed-hunk clang-format, strict checkpatch, diff check, focused
  Sphinx, and commit-email checks pass on the final source.

Review conditions
-----------------

Reopen the direct-entry boundary if a selected body remains in C, a public C
entry tail-calls a private Rust body, a helper selects a vector, owns the
pending publication transaction, runs the dispatch loop, chooses restart or
daemon-wake policy, repairs preemption count, or performs rollback.

Keep every retained helper directly referenced by Rust. Preserve the exact
section, callback, interrupt-context, preemption, lockdep, accounting, and
export contracts. Any change to a frozen tasklet, hrtimer, timer, RCU, IRQ,
network, scheduler, or block callback must remain in its owning package.

Risk: A registration or raise defect can publish the wrong callback, drop or
duplicate a pending bit, wake the wrong daemon, or retain stale work after
rollback. A dispatch defect can visit vectors out of order, invoke a callback
under the wrong IRQ/BH/preempt state, repair an unrelated task context, skip
accounting or trace order, lose re-raised work, or mishandle the bounded
restart and wake decision. A configuration defect can leak helpers into
Fallback/C-only, mix non-RT Rust with the RT local-lock model, alter the
architecture stack entry, expose a selected symbol, or reintroduce a C
tail-call adapter.

Exit condition: Remove a retained row only when Rust can own its named layout,
field, callback ABI, architecture stack handoff, interrupt-context primitive,
accounting order, daemon registration, RT policy, or export metadata without
changing storage ownership, IRQ/preempt semantics, callback order and
lifetime, restart and wake behavior, rollback result, or export class. The
package exits only after all 15 entries are direct Rust definitions, C
retains exactly 47 narrow helpers and no selected body in direct roles,
complete Fallback, C-only, and RT implementations remain, and all build,
focused failure and concurrency, selector, adjacent, startup, strict-frame,
object, disassembly, external-module ABI, seven negative gates, lint,
documentation, and package checks pass.
