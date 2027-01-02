.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler RT and RR sysctl state
==============================================

Scope
-----

This package owns the closed update protocol of the scheduler real-time
period/runtime and round-robin timeslice sysctl callbacks. Rust directly
defines ``sched_rt_handler()`` and ``sched_rr_handler()`` and owns admission,
proc conversion, validation order, rollback, publication, lock release, and
scheduler-domain rebuild order.

The rejected roadmap candidate ``sched-sysctl-state`` combined independently
owned sysctl tables, configuration surfaces, and completed scheduler state
machines across ``autogroup.c``, ``fair.c``, ``deadline.c``, ``rt.c``,
``topology.c``, and ``core.c``. Those tables have separate registration
lifetimes and cross autogroup, CFS bandwidth, NUMA balancing, energy-aware
scheduling, scheduler statistics, uclamp, and scheduler-class state. The
audited replacement leaves all of them C-owned and owns only the two callback
entries referenced by the existing ``sched_rt_sysctls[]`` table.

Configuration
-------------

``CONFIG_RUST_SCHED_RT_SYSCTL_STATE`` depends on ``RUST`` and ``SYSCTL`` and
defaults to enabled. Disabling it selects the complete original C callbacks
without changing any caller. Disabling ``CONFIG_SYSCTL`` removes the table,
both callbacks, all package helpers, and every package control.

``CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST`` depends on ``KUNIT=y`` and
``SYSCTL`` and defaults to ``KUNIT_ALL_TESTS``. Its public cases run against
the selected production implementation in both Rust and complete C builds.
Native-only stage-order and failure cases compile only when both the Rust
package and focused test option are enabled.

Production entries
------------------

Rust directly defines these two production entries:

* ``sched_rt_handler()`` -- parses the supplied RT period or runtime entry,
  snapshots both persisted values, validates RT constraints and deadline
  bandwidth in order, restores both values on rejection, distributes a
  successful deadline change, releases the two scheduler locks in reverse
  order, and rebuilds scheduler domains.
* ``sched_rr_handler()`` -- parses the user-facing RR millisecond value under
  the independent RR mutex, converts a positive value to jiffies, or resets
  an internal value to ``RR_TIMESLICE`` and normalizes the user-facing value
  to its millisecond default.

Both definitions are in ``rust/kernel/sched_rt_sysctl_state.rs``. The existing
C table assigns them directly to the three proc callback pointers. Native and
Production C objects contain the 18 retained narrow helpers and undefined
references to the two entries. No C production entry tail-calls Rust.

The callbacks were file-local static C functions before the package. Native
builds expose the direct Rust definitions as ordinary global text symbols
identified as unexported. Fallback and C-only builds retain the original
file-local C definitions. No caller or external-module interface changes.

State transitions
-----------------

The RT callback receives one existing ``sched_rt_period_us`` or
``sched_rt_runtime_us`` table entry and the generic proc callback arguments.
It acquires its local mutex, then ``sched_domains_mutex``, snapshots both RT
fields, and calls the retained integer/min/max conversion primitive.

A read, zero-length request, or conversion error performs no validation,
distribution, or rollback. Rust releases the domain lock and then the local
mutex in reverse acquisition order and unconditionally calls the retained
``rebuild_sched_domains()`` boundary, preserving the accepted callback.

A successful write validates RT constraints first. If that validator rejects
the parsed value, Rust restores both snapshotted fields while both locks are
still held and skips every later operation. If RT validation accepts, Rust
validates deadline bandwidth under the same locks. Its rejection restores
both values and skips distribution. Only after both validators succeed does
Rust call the frozen ``sched_dl_do_global()`` consumer. Rust then releases the
domain lock before the RT mutex and rebuilds scheduler domains after both
locks are gone.

The RR callback acquires its independent mutex, snapshots the user-facing
value, and parses the supplied entry. A read or conversion error publishes no
RR state and releases the mutex. For a successful write, Rust chooses the
original branch from the parsed value:

* a positive value is converted through ``msecs_to_jiffies()`` and published
  to ``sched_rr_timeslice``; the user-facing value remains as parsed; or
* zero or a negative value publishes ``RR_TIMESLICE`` to
  ``sched_rr_timeslice`` and then publishes
  ``jiffies_to_msecs(RR_TIMESLICE)`` back to the user-facing field.

The two fields are published in that exact order. RT and RR callbacks use
different mutexes and may run concurrently.

Seven Native failure points cover admission, RT parse completion, RT
validation completion, deadline-validation completion, RR branch selection,
and RR pre-commit conversion. Admission returns before acquiring a lock. Each
later RT failure restores both parsed fields while both locks remain held,
unlocks in the original order, and still enters domain rebuild. Each later
RR failure restores the user-facing value and unlocks without publishing the
internal jiffies field. Every armed failure is consumed once and an unarmed
retry completes normally. Production compiles out the counters, selectors,
and rollback-injection decisions.

Ownership and concurrency
-------------------------

C remains the owner of:

* ``struct ctl_table``, its randomized layout, the static registered table,
  and the generic ``proc_handler`` ABI;
* ``sysctl_sched_rt_period``, ``sysctl_sched_rt_runtime``,
  ``sysctl_sched_rr_timeslice``, and ``sched_rr_timeslice``;
* the RT and RR local static mutexes and ``sched_domains_mutex``;
* proc integer and min/max conversion, including user-copy and file-position
  semantics;
* ``sched_rt_global_validate()`` and the retained RT-group constraints
  transaction;
* the already migrated ``sched_dl_global_validate()`` and
  ``sched_dl_do_global()`` consumers;
* scheduler-domain rebuild, including its ``CONFIG_CPUSETS=n`` no-op;
* ``RR_TIMESLICE``, ``msecs_to_jiffies()``, ``jiffies_to_msecs()``, and
  ``HZ``; and
* the registered table's initialization and procfs lifetime.

The RT mutex serializes competing RT period/runtime callbacks. Taking
``sched_domains_mutex`` afterward serializes the persisted values with
scheduler topology and deadline-bandwidth validation and distribution. Rust
adds no alternative lock, atomic publication, or retained pointer. The RR
mutex serializes the user-facing field and the related internal timeslice
update without taking the scheduler-domain lock.

A persisted RT field changed by proc conversion becomes visible before its
validator runs. If validation rejects it, Rust restores it before releasing
either lock, so the old pair remains the visible committed state. Distribution
runs only after both validators accept the new pair. For RR, the internal
value becomes visible before the optional normalized user-facing default;
Rust preserves that publication order.

Native-only counters, failure state, and table matching use atomics only in
focused test configurations. Failure injection matches the exact
test-owned ``ctl_table *`` registered by reset. An unrelated concurrent
production sysctl entry, or a different package test entry, cannot consume
the one-shot failure or alter the observed stage counters. No test control
exists in Production, adjacent non-focused, or inverse roles.

Retained helpers
----------------

C retains exactly 18 helpers with the prefix
``rust_helper_sched_rt_sysctl_``. Their declarations are in
``include/linux/sched-rt-sysctl-state-rust.h`` and their definitions are in
``kernel/sched/rt.c``:

* two helpers acquire and release the RT mutex;
* four helpers project and commit the RT period and runtime fields;
* one helper forwards the exact proc integer/min/max conversion;
* one helper calls the retained RT constraint validator;
* one helper calls scheduler-domain rebuild while preserving the original
  configuration no-op;
* two helpers acquire and release the independent RR mutex;
* two helpers project and commit the RR user-facing field;
* one helper commits the internal RR timeslice field;
* one helper forwards the exact proc integer conversion;
* one helper performs the retained positive millisecond-to-jiffy
  conversion;
* one helper returns the ``RR_TIMESLICE`` default jiffies value; and
* one helper performs the retained default-to-millisecond conversion.

Rust directly enters the frozen ``sched_domains_mutex_lock()`` and
``sched_domains_mutex_unlock()`` interlock functions and the frozen
``sched_dl_global_validate()`` and ``sched_dl_do_global()`` consumers through
their C ABI. They are existing scheduler operations rather than package
helpers. Every helper is unexported, has one primitive responsibility, and
contains no selected callback definition or transfer to either callback.

Rust owns the callback admission and ordering, proc result interpretation,
validator sequencing, rollback decision, RT lock order, DL distribution
decision, RR branch, conversion call points, field publication order, final
unlock, and domain-rebuild call point.

Fallback and inverse behavior
-----------------------------

With ``CONFIG_RUST_SCHED_RT_SYSCTL_STATE`` disabled, the complete original
``sched_rt_handler()`` and ``sched_rr_handler()`` bodies compile under the
inverse guard in ``kernel/sched/rt.c``. The table continues to reference
those original static definitions directly. Fallback, C-only, KASAN
fallback, Fallback-test, C-only-test, and KASAN-test define no Rust callback,
helper, or Native control.

The original callback bodies remain unchanged apart from the inverse guard.
Fallback and C-only body comparison against the pre-change source and linked
machine code proves that every conversion, lock, validator, rollback,
distribution, conversion primitive, and unlock behavior survives
independently.

With ``CONFIG_SYSCTL`` disabled, the entire table and callback region is
absent. A ``no-sysctl`` build defines neither selected callback nor any
helper, Rust control, or C test bridge symbol. The acceptance role keeps
``CONFIG_RUST=y`` so that the E6 dependency remains exercised. It disables
the unrelated frozen ``RUST_USERMODE_HELPER_STATE`` and ``RUST_UDP_CORE``
packages because those packages have independent pre-existing ``SYSCTL=n``
``W=1`` failures. This isolates the E6 boundary without modifying the frozen
packages.

Focused KUnit
-------------

The C suite is registered as ``sched-rt-sysctl-state``. Its test bridge looks
up the actual static ``sched_rt_sysctls[]`` entry by callback role and invokes
its selected ``proc_handler`` directly. Snapshot and restore controls own the
three persisted fields and the internal RR timeslice across every case. When
RT group scheduling is active, the validation-rollback fixture also snapshots
the root task group's runtime, lowers it to 500000 microseconds before the
first global write, and restores the original budget after restoring the
global fields. This establishes a legal RT hierarchy for the same
period-below-runtime rollback test without disabling RT validation. The bridge
and fixture are compiled only for the focused test option and contain no
production wrapper or alternate implementation.

Exact focused selectors are:

```text
kunit.filter_glob=sched-rt-sysctl-state
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_read_write
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_validation_rollback
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_rr_conversion
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_four_workers
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_stage_order
kunit.filter_glob=sched-rt-sysctl-state.sched_rt_sysctl_test_failure_rollback
```

The four public cases cover:

1. RT read and write through both real entries, exact persisted values, and
   restored state;
2. min/max and malformed-input rejection, a period reduction below the
   persisted runtime proving both-field rollback, and a valid committed retry;
3. RR positive conversion, zero and negative default reset, malformed input,
   exact internal jiffies, normalized millisecond publication, and the read
   string; and
4. four real kthreads on SMP4 repeatedly entering both callback roles through
   the actual table under the real locks, retaining private completion state
   until explicit ``kthread_stop()``.

Two Native-only cases cover the ordered unlock/rebuild path, every stage
counter and final stage, and all seven injected failures with exact rollback,
one-shot consumption, lock release, and clean retry.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep run all six cases.
Fallback-test, C-only-test, and KASAN-test run the four public cases through
the selected C implementation. SMP1 skips only the four-worker case. Direct
and inverse roles record both SMP1 and SMP4 starts.

Stage E integration initially ran the suite with both
``CONFIG_RT_GROUP_SCHED=y`` and ``CONFIG_SCHED_AUTOGROUP=y``. The fixture's
first write of 500000 to ``sched_rt_runtime_us`` then failed with
``-EINVAL`` because the root task-group budget still represented 100% of the
period. The complete C callback and a control with the C autogroup
implementation reproduced that result, while the independent
``SCHED_AUTOGROUP=n`` RT-adjacent role passed. The failure was therefore a
fixture precondition in the combined configuration, not a Rust production
regression. The root-budget preparation above makes the same rollback and
retry assertions valid in both configurations; production callbacks and
helpers are unchanged.

Adjacent and startup verification
---------------------------------

The adjacent role runs the existing RT-group, RT class, deadline-bandwidth,
and deadline-admission suites:

```text
kunit.filter_glob=sched_rt_group
kunit.filter_glob=sched_rt_place_pick
kunit.filter_glob=sched_dl_bandwidth_state
kunit.filter_glob=sched_dl_admit_pick
```

These paths consume the retained RT validator, frozen deadline validation and
distribution entries, and scheduling-class timeslice state that the package
now reaches through direct Rust callbacks. SMP1 and SMP4 starts are accepted
for the applicable direct, inverse, and PREEMPT_RT roles.

Startup-only frames disable KUnit and boot the Fallback, C-only, KASAN,
Production, and PREEMPT_RT builds at SMP1 and SMP4. They reach the normal
root-filesystem missing panic expected by the test harness.

Exports and external-module ABI
-------------------------------

Both callbacks, all 18 helpers, and all Native controls remain unexported in
Native, Fallback, C-only, and Production. The package adds no ordinary, GPL,
namespace, or symbol-version export. The three existing
``/proc/sys/kernel/sched_*`` entries retain their names, modes, min/max
pointers, and callback ABI.

GPL and proprietary external modules probe stable ordinary and GPL-only
classes outside this package, reject both unexported callbacks, reject every
helper and Native control, and compile the public scheduler-facing constants
and fields that remain available without exposing ``struct ctl_table`` or the
local mutexes.

Required validation and exit condition
--------------------------------------

Every formal package build uses ``LLVM=1 W=1`` in Native, Fallback, C-only,
KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production, plus
Fallback-test, C-only-test, KASAN-test, adjacent, PREEMPT_RT adjacent, and
``SYSCTL=n`` roles. Native and Production Clippy and rustdoc, Rustfmt on the
new file only, focused Sphinx with fatal warnings, changed-hunk
clang-format, strict checkpatch, diff checks, and commit-email checks are
required.

Object ownership must prove direct Rust callback definitions in direct roles,
complete C callback definitions in inverse roles, exactly 18 helpers with the
declared prefix, no helper transfers, no package symbol in ``SYSCTL=n``, and
direct table references. Linked disassembly must preserve lock, parse,
validation, rollback, distribution, unlock, rebuild, RR branch, conversion,
and publication order. Strict-frame checks must restore all archived objects
byte-identically. External-module ABI, symbol classification, helper/adapter
audit, exact selectors, three negative category families, focused and
adjacent boot, SMP4 concurrency, and package gate evidence must all pass.

Risk: An ABI or conversion defect can reinterpret a sysctl table, accept a
value outside the original min/max range, truncate a jiffies conversion, or
change the RR zero/negative default publication. A validation or ordering
defect can distribute an invalid bandwidth, distribute before RT or deadline
validation, skip rollback, rebuild while locked, unlock in the wrong order, or
leave one of the two RT fields stale. A concurrency defect can violate RT/RR
serialization or eliminate their intended independence. A fallback or export
defect can omit a complete C callback, leak Rust into Fallback or
``SYSCTL=n``, expose a helper/control, or change an external-module class.

Exit condition: Remove a retained helper only when Rust can own its named
layout, field, proc user-copy/min/max contract, lock, validation, bandwidth
distribution, domain rebuild, conversion primitive, or configuration no-op
without changing the callback ABI, value range, arithmetic result, lock order,
rollback result, publication order, configuration isolation, or export class.
The package exits only when both callbacks are direct Rust definitions, C
retains exactly 18 narrow helpers, complete Fallback and C-only implementations
remain, and all build, focused, failure, concurrency, adjacent, startup,
strict-frame, ownership, disassembly, external-module ABI, negative-gate,
lint, documentation, and package checks pass.
