.. SPDX-License-Identifier: GPL-2.0

Wave 8 native timer tick-device state
=====================================

Scope
-----

This Stage C2 package moves the complete timer tick-device selection,
replacement, periodic and one-shot transition, programming, suspend, resume,
freeze, shutdown, and CPU-hotplug state machine from C into Rust. Rust directly
defines all 22 production entries. Rust owns device selection and module
reference rollback, periodic and one-shot mode decisions, handler and deadline
preservation, programming retry loops, callback failure recovery, suspend and
resume ordering, last/first-CPU freeze decisions, timekeeping-owner handoff,
shutdown publication, and final device detachment.

The fixed ``hrtimer-schedule-state`` candidate was rejected before code
changes. Frozen Wave 5 and Wave 7 ``rust/kernel/hrtimer_core.rs`` already
directly defines the hrtimer set/expiry/range/forward, start, cancel, callback,
interrupt, queue, next-event, rearm, migration, and sleeper entries under
``CONFIG_RUST_HRTIMER_ENTRY``. A new package would duplicate or reopen that
accepted boundary. The pre-change audit accepted ``tick-device-state``, the
remaining C tick-device state in ``kernel/time/tick-common.c`` and
``kernel/time/tick-oneshot.c``, as the Stage C2 replacement. It overlaps
neither frozen Wave 6 tick-broadcast state nor frozen Wave 7 clock-event and
CPU-hotplug state.

Clock-event registration and replacement, tick-scheduler mode selection,
broadcast setup, timekeeping suspend and resume, hrtimer high-resolution
initialization, CPU-hotplug teardown, and freeze paths call these production
entries directly. In Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
Production, and adjacent Rust roles, the linked definitions are Rust bodies;
no C public entry or tail-call adapter supplies the selected state.

``CONFIG_RUST_TICK_DEVICE_STATE`` depends on ``RUST``,
``GENERIC_CLOCKEVENTS``, ``TICK_ONESHOT``, and
``RUST_CLOCKEVENT_STATE``. With broadcast enabled it also depends on
``RUST_TICK_BROADCAST_STATE``. The option defaults to enabled.
``CONFIG_TICK_DEVICE_STATE_KUNIT_TEST`` depends on ``KUNIT=y``,
``GENERIC_CLOCKEVENTS``, ``TICK_ONESHOT``, and ``HOTPLUG_CPU``.

Production entries
------------------

Rust directly defines the following entries in
``rust/kernel/tick_device_state.rs``:

* ``tick_get_device()``
* ``tick_is_oneshot_available()``
* ``tick_handle_periodic()``
* ``tick_setup_periodic()``
* ``tick_install_replacement()``
* ``tick_check_replacement()``
* ``tick_check_new_device()``
* ``tick_broadcast_oneshot_control()``
* ``tick_cpu_dying()``
* ``tick_shutdown()``
* ``tick_suspend_local()``
* ``tick_resume_local()``
* ``tick_suspend()``
* ``tick_resume()``
* ``tick_freeze()``
* ``tick_unfreeze()``
* ``tick_program_event()``
* ``tick_resume_oneshot()``
* ``tick_setup_oneshot()``
* ``tick_switch_to_oneshot()``
* ``tick_oneshot_mode_active()``
* ``tick_init_highres()``

``tick_cpu_dying()`` and ``tick_shutdown()`` are selected under
``CONFIG_HOTPLUG_CPU``. ``tick_freeze()`` and ``tick_unfreeze()`` are selected
under ``CONFIG_SUSPEND``. ``tick_init_highres()`` is selected under
``CONFIG_HIGH_RES_TIMERS``. ``tick_broadcast_oneshot_control()`` retains its
original GPL-only export class through C-owned export metadata. The other 21
entries are unexported. Every configured selected entry has exactly one
non-empty ``.text`` definition.

``tick_init()`` remains C boot glue for the already-owned
``tick_broadcast_init()`` and ``tick_nohz_init()`` entries.
``tick_assert_timekeeping_handover()`` remains the warning bridge of the frozen
Wave 7 CPU-hotplug package. Neither function belongs to this state machine.

State transitions
-----------------

``tick_get_device()`` returns the live per-CPU tick-device allocation.
``tick_is_oneshot_available()`` rejects an absent or non-one-shot device,
accepts a device without the C3-stop feature, and otherwise queries the frozen
broadcast one-shot capability.

Replacement selection first checks whether the candidate mask contains the
current CPU, whether it already names that single CPU, whether a nonsingle
candidate has a fixed IRQ affinity, and whether the current device is already
single-CPU. Preference then rejects a non-one-shot candidate while the current
device supports one-shot or the system is already in one-shot mode. Otherwise
it accepts a missing current device, a higher rating, or a changed CPU mask.

``tick_check_new_device()`` acquires a module reference only after selection
succeeds. A failed acquisition leaves the current device unchanged. Injected
exchange failure releases only the module reference acquired by that path.
Successful replacement exchanges the old broadcast placeholder when required,
exchanges the device, configures it, preserves its handler and next event when
needed, and invokes the one-shot notification callback. A nonselected device
is offered to the frozen broadcast installer without changing the local tick
device.

``tick_install_replacement()`` owns the explicit exchange-and-reconfigure
transaction. Its injected exchange failure occurs before old-device
detachment and returns without exchanging any device.

Device setup saves an existing handler and next expiry before installing a
noop handler. For an initially empty device it assigns the boot timekeeping
owner, publishes the initial deadline, handles the full-NOHZ boot-CPU field,
and selects periodic mode. It publishes the new event-device pointer only
after old-callback detachment, adjusts IRQ affinity when the masks differ,
consults broadcast state, and then selects periodic or one-shot setup. The
later setup preserves the saved handler and expiry.

``tick_setup_periodic()`` selects the direct Rust periodic handler in a
no-broadcast build and delegates handler selection to the frozen broadcast
entry otherwise. Dummy devices stop after handler publication. A periodic
feature with inactive broadcast one-shot mode switches directly to periodic
state. Otherwise it reads ``tick_next_period`` through the jiffies seqcount
retry loop, switches to one-shot state, and programs the deadline. Each
programming failure advances the deadline by the retained tick period and
retries until the clock-event callback accepts it.

``tick_handle_periodic()`` clears the forced bit before accounting. Only the
timekeeping-owner CPU advances the serialized tick deadline under the jiffies
raw lock and seqcount, calls ``do_timer()``, updates wall time, and accounts
process and profile state. It re-reads the handler and state because those
callbacks can switch the device to one-shot mode. While the handler remains
periodic and the state is one-shot, failed programming advances the deadline
and retries; a retry first runs accounting again when timekeeping is valid
for high-resolution events.

``tick_program_event()`` handles the stop, reactivate, and program cases.
``KTIME_MAX`` switches to the stopped one-shot state and publishes the same
maximum expiry. An already stopped device switches back to one-shot before a
new deadline is programmed. Injected programming failure returns ``-EIO``
without invoking the underlying clock-event programming callback; a later call
can retry successfully.

``tick_setup_oneshot()`` publishes the supplied handler, validates the
one-shot state transition, and programs the initial event. ``tick_switch_to_oneshot()``
validates device presence, one-shot support, and functionality, publishes
one-shot mode and the handler, switches device state, and then calls the
frozen broadcast one-shot transition. ``tick_resume_oneshot()`` validates
one-shot state and forces programming from the current time.
``tick_oneshot_mode_active()`` saves and restores the caller's interrupt state
around the mode read. ``tick_init_highres()`` routes the frozen hrtimer
interrupt callback through the one-shot transition.

Suspend and resume preserve local and broadcast order.
``tick_suspend_local()`` shuts down the local clock-event device.
``tick_resume_local()`` observes the frozen broadcast resume decision, resumes
the local event device, and reprograms periodic or one-shot state only when
broadcast does not own that decision before waking local hrtimers.
``tick_suspend()`` and ``tick_resume()`` place local and broadcast operations
in their original order.

``tick_freeze()`` acquires the retained freeze raw lock, increments depth, and
uses timekeeping, scheduler-clock, lockdep, trace, and suspend bridges only at
the last online CPU. Other CPUs suspend only the local tick device.
``tick_unfreeze()`` performs the inverse sequence at the first online CPU,
otherwise touches the soft-lockup watchdog and resumes the local device, then
decrements depth under the same lock.

``tick_cpu_dying()`` transfers timekeeping ownership to the first online CPU,
stops the dying CPU's scheduler timer, and invokes the frozen tick-offline
boundary. ``tick_shutdown()`` resets mode to periodic, exchanges the local
device for NULL, installs the noop handler, and clears the per-CPU event
pointer only after exchange completes.

``tick_broadcast_oneshot_control()`` returns success without broadcast action
for a device that does not support C3 stop. Otherwise it calls the frozen
broadcast control; a no-broadcast build returns ``-EBUSY``.

Ownership and concurrency
-------------------------

``clockevents_lock`` serializes device registration, replacement, exchange,
and shutdown. The current per-CPU tick device and its event pointer belong to
that sequence and to the CPU-hotplug stop machine. Rust performs no
per-device locking and selects only the current-CPU or bounded-CPU per-CPU
state.

The periodic path uses ``jiffies_lock`` and ``jiffies_seq``. Rust owns the
ordering among lock acquisition, seqcount write/read begin, deadline
publication, accounting callbacks, sequence end, and lock release. Failed
programming advances from the preceding snapshot and retries without
republishing a partially accepted event.

The freeze path uses ``tick_freeze_lock`` and its retained lockdep map. Rust
owns the depth transition and the decision based on the online-CPU count. Each
timekeeping, scheduler-clock, trace, system-state, and lockdep callback occurs
inside the original locked sequence. A failure path leaves depth and the raw
lock balanced in every configured build.

Replacement module references remain with the selected clock-event device
until the frozen exchange operation transfers or releases device ownership.
The failure-injection rollback releases only the reference acquired by the
same transaction. Broadcast state keeps its frozen lock and ownership rules;
Rust calls its direct production entries without widening that lock order.

The KUnit fake tick context is visible only to the KUnit task that installed
it and only while that task is in a normal execution context. Every fake
context fixture also disables local interrupts before publication. Completion,
failure cleanup, and KUnit action cleanup clear the context before restoring
the saved IRQ state. Other CPUs fail the task owner check, and no real timer
interrupt can enter the fake state on the owning CPU. This prevents deferred
hrtimer rearm at IRQ exit from reading the fixture after a test has published
a NULL fake event device.

Shared layouts
--------------

C remains authoritative for:

* per-CPU ``struct tick_device tick_cpu_device``, including ``evtdev`` and
  ``mode``;
* ``tick_next_period``, ``tick_do_timer_cpu``, and the full-NOHZ boot-CPU
  owner;
* ``struct clock_event_device``, its feature and state bits, IRQ, CPU mask,
  rating, module owner, handler, next event, forced bit, and callbacks;
* the jiffies raw lock and seqcount;
* the freeze raw lock, lockdep map, and depth;
* the clock-event, broadcast, clock-event list, CPU, and IRQ-affinity layouts
  owned by the frozen packages; and
* the public tick, clock-event, timekeeping, hrtimer, and CPU-hotplug headers
  and their external-module ABI.

Rust projects these layouts through generated bindings. It does not create
parallel public structures or duplicate exported data.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Per-CPU address calculation, current-CPU identity, bounded CPU lookup, CPU
  masks, mask equality, and mask membership. C owns the topology layout and
  architecture form; Rust owns which CPU and mask predicate decides a
  replacement or lifecycle transition.
* IRQ-affinity queries and the affinity-setting primitive. C owns architecture
  interrupt routing; Rust owns when affinity is checked or changed relative
  to device publication.
* Clock-event field projections and narrow setter bodies for the handler,
  next event, forced bit, state, features, rating, IRQ, mode, and event
  pointer. C owns field offsets and storage; Rust owns callback selection,
  mode selection, publication order, and every state transition.
* Raw periodic and freeze locks, seqcount operations, and reviewed
  ``READ_ONCE()``/``WRITE_ONCE()`` accesses. C owns the synchronization
  primitives; Rust owns acquisition and release order and retry decisions.
* Current time, jiffy arithmetic, online-CPU counts, full-NOHZ predicates,
  timekeeping validity, and current-IRQ user-mode projection. C owns those
  clocks and topology contracts; Rust owns the control-flow liveness and
  retry decisions that consume them.
* ``do_timer()``, wall-time update, process-tick update, profiling, local
  hrtimer resume, scheduler-timer teardown, one-shot notification,
  timekeeping suspend/resume, scheduler-clock suspend/resume, watchdog touch,
  and lockdep/trace annotations. These are explicit cross-subsystem callback
  ABIs. Rust owns when each runs, its arguments, and its relative order.
* Module-reference acquisition and release, diagnostics, and printf formatting.
  Rust owns which replacement acquires or drops a reference and every
  failure-return decision.
* C-owned GPL metadata, callback call sites, the complete original C bodies,
  and the C-only build. No retained C entry tail-calls an implementation-only
  Rust function.

A retained helper never chooses a replacement device, decides periodic versus
one-shot mode, decides whether to exchange or shut down a device, selects a
handler or state transition, chooses freeze direction or depth, computes a
one-shot capability, performs a transaction unwind, or releases a context or
reference according to policy.

Retained helpers
----------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects reference exactly 58 helpers with the
``rust_helper_tick_device_state_`` prefix. Their declarations are in
``include/linux/tick-device-state-rust.h`` and their definitions are in
``kernel/time/tick-common.c``.

* Two perform current-CPU and bounded-CPU tick-device lookup.
* Seven preserve CPU-mask comparison, IRQ affinity, full-NOHZ, and online-CPU
  observations.
* Nine preserve narrow clock-event and tick-device field projections and
  setters.
* Ten preserve timekeeping-owner, next-period, current-time,
  high-resolution-validity, user-mode, and jiffy-advance primitives.
* Six preserve the periodic and freeze raw locks and jiffies seqcount
  operations.
* Eight preserve timekeeping accounting, profiling, hrtimer/scheduler timer
  bridges, one-shot notification, and replacement module-reference access.
* Twelve preserve suspend/resume, freeze-depth, trace, lockdep, watchdog, and
  system-state boundaries.
* Four preserve the original clock-event diagnostic messages.

The four ``rust_tick_device_state_test_`` controls reset observations, arm one
failure point, read the consumed-failure count, and read one entry-stage
count. Ten C package controls provide the fake exchange, broadcast, offline,
module-release, and context-active seams. Two C fixture controls attach and
detach the bounded fake tick context. These tests exist only with the KUnit
option and are absent from Production, Fallback without KUnit, and C-only
builds where not selected. They are unexported.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all configured entries and reference exactly the
58 helpers. Their C objects define the 58 helpers, no selected entry body, and
the relocated GPL export metadata.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled and
disable this package. They compile the complete original C implementation with
no package helper, direct Rust entry, or Rust control. C-only and C-only-test
disable Rust and compile the same complete original C implementation directly.
The C source delta is insertion-only relative to Stage C1, so the original
fallback lines remain byte-exact.

The GPL-only broadcast control remains in C export metadata so its category
does not vary by configuration. The other 21 entries, all helpers, and all
test controls are explicitly unexported. The C fallback retains every selected
entry, and C-only retains the same complete closure.

Focused and adjacent tests
--------------------------

The focused suite is ``tick_device_state`` in
``lib/tests/test_tick_device_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=tick_device_state
   kunit.filter_glob=tick_device_state.tick_device_state_test_selection
   kunit.filter_glob=tick_device_state.tick_device_state_test_setup_oneshot
   kunit.filter_glob=tick_device_state.tick_device_state_test_setup_periodic
   kunit.filter_glob=tick_device_state.tick_device_state_test_concurrent_four_workers
   kunit.filter_glob=tick_device_state.tick_device_state_test_failure_recovery
   kunit.filter_glob=tick_device_state.tick_device_state_test_program_recovery
   kunit.filter_glob=tick_device_state.tick_device_state_test_freeze_resume
   kunit.filter_glob=tick_device_state.tick_device_state_test_suspend_shutdown
   kunit.filter_glob=tick_device_state.tick_device_state_test_oneshot_transition

The four shared cases cover replacement selection, initial one-shot setup,
periodic setup, and four workers on SMP4. The five Native Rust cases cover
module-reference and exchange rollback, programming failure and retry, nested
freeze/resume ordering, suspend/resume/shutdown publication, and one-shot
transition plus high-resolution initialization. Fallback, C-only, and
KASAN-test run the four shared cases; the Native-only injected cases are
absent. SMP1 skips only the four-worker case with the framework's required
skip accounting.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=clockevent-state
   kunit.filter_glob=tick_broadcast_state
   kunit.filter_glob=hrtimer_core
   kunit.filter_glob=timerfd_state
   kunit.filter_glob=timerqueue
   kunit.filter_glob=alarmtimer_state

Native and real PREEMPT_RT adjacent builds run those suites at SMP1 and SMP4.
Every focused case enters the selected production definitions directly.

Validation
----------

The final source-aligned matrices passed:

* All 13 final ``LLVM=1 W=1`` build roles passed with zero diagnostics:
  Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real PREEMPT_RT with
  lockdep, Production, Fallback-test, C-only-test, KASAN-test, Native adjacent,
  and RT adjacent.
* The final focused matrix started 14 kernels, selected 96 cases, passed 89,
  skipped seven expected SMP1 concurrency cases, and failed none. All nine
  exact single-case selectors then passed serially. One earlier parallel KVM
  launch exited before KUnit printed a summary; the serial run and five
  additional independent SMP4 runs of
  ``tick_device_state_test_suspend_shutdown`` completed without a guest fault
  or fatal diagnostic.
* The final adjacent matrix started 24 kernels, selected 292 cases, passed 290,
  skipped two expected SMP1 concurrency cases, and failed none.
* All 16 final startup-only SMP1/SMP4 boots passed and produced only the
  expected missing-root panic.
* Object, symbol, export, and disassembly ownership passed in all 13 roles:
  one entry remains GPL-only, 21 remain unexported, every Native-family Rust
  object defines all configured entries, every Fallback/C-only C object
  retains all configured bodies, and no helper or control is exported.
* Helper/adapter net changes passed all 24 checks. Native removes all 22 C
  entry bodies and adds the direct Rust definitions plus exactly 58 helpers;
  the ``tick-common.c`` delta is insertion-only with 657 insertions and zero
  deletions, and ``tick-oneshot.c`` has two insertions and zero deletions.
  Fallback, C-only, and their KUnit variants retain equal entry instruction
  counts and no migration helper.
* All 48 external-module probes passed their GPL-only, proprietary, unexported,
  helper, test-control, layout, and ordinary-API link classes.
* All seven negative gates rejected the intended wrong export class, helper
  count, helper prefix, missing Fallback C body, missing Native Rust
  definition, Fallback Rust leakage, and malformed record.
* Strict-frame checks passed 58 objects across all 13 trees at 2048 or 4096
  bytes and restored each configuration and object byte-for-byte.
* Package Rustfmt passed. Native and Production Clippy passed with restored
  objects byte-identical to their pre-Clippy images. Native and Production
  Rustdoc passed without diagnostics. A clean focused Rust Sphinx build
  returned success with exactly the two repository baseline warnings for
  ``../process/kernel-docs`` and ``getting_llvm``; neither warning names this
  package or its updated ledgers.
* New-file and changed-hunk clang-format passed, as did
  ``git diff --check``. Raw strict checkpatch reported zero errors, four
  warnings, and 22 ``OPEN_ENDED_LINE`` checks. The warnings are the generic
  ``FILE_PATH_CHANGES`` advisory for new files, despite this package updating
  ``MAINTAINERS``, and three retained ``pr_cont`` calls that preserve the
  original clock-event diagnostic ABI. The checks are the 80-column
  clang-format breaks in long FFI helper and KUnit-control signatures. With
  the documented ``FILE_PATH_CHANGES``, ``LOGGING_CONTINUATION``, and
  ``OPEN_ENDED_LINE`` suppressions, strict checkpatch reported zero errors,
  zero warnings, and zero checks.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains any selected body or a
  tail-call adapter, if a helper chooses replacement, mode, programming,
  freeze, shutdown, rollback, or release policy, or if the GPL-only broadcast
  category changes.
* Reopen the retained lock and publication rows if a valid caller requires a
  new lock order, module-reference lifetime, per-CPU lookup rule, or callback
  ordering. Do not convert a frozen clock-event, tick-broadcast, hrtimer, or
  CPU-hotplug boundary into a second implementation while addressing this
  package.
* Keep the KUnit fake-context scope task-bound and IRQ-guarded. A wider fixture
  can make a real timer interrupt consume fake tick state even when a test
  has not entered a selected production entry.
