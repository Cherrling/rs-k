.. SPDX-License-Identifier: GPL-2.0

Wave 8 native scheduler proxy-execution state
=============================================

Scope
-----

This package owns the closed scheduler proxy-execution chain walk that turns
a blocked donor into a runnable mutex owner, the idle scheduling context, the
donor itself, or a migrated donor. Rust directly defines the sole internal
production entry ``find_proxy_task()``. The entry resolves mutex blocked-on
edges, mutex owners, owner runqueue state, cross-CPU placement, self-owner
races, blocked-donor publication, idle publication, donor deactivation, and
cross-runqueue migration. It also owns the complete failure-recovery and lock
release order inside that walk.

The rejected roadmap candidate ``sched-migration-state`` is not implemented
by this package. That candidate crosses the frozen Wave 7
``migration_cpu_stop()`` and ``select_fallback_rq()`` entries, the completed
Wave 8 scheduler affinity producer, inline migration-disable state, and the
Wave 7 scheduler NUMA boundary. Reopening those accepted state machines would
redefine completed work. The audited replacement is
``sched-proxy-exec-state``: it has one qualified direct production entry,
leaves every frozen migration entry unchanged, and owns only the live
blocked-on chain decision used by the scheduler.

``find_proxy_task()`` remains unexported. The pre-existing
``sched_proxy_exec()`` ABI is unchanged: Native, Fallback, and Production
retain its ordinary export, while C-only retains the established inline
static-key implementation used when Rust is disabled. The complete original C
implementation remains behind
``CONFIG_RUST_SCHED_PROXY_EXEC_STATE=n``. C-only disables Rust and builds that
same implementation independently.

Configuration
-------------

``CONFIG_RUST_SCHED_PROXY_EXEC_STATE`` depends on ``RUST``,
``SCHED_PROXY_EXEC``, and the completed scheduler
``RUST_SCHED_AFFINITY_CHANGE_STATE`` implementation, and defaults to enabled.
The dependency keeps the direct proxy-execution state on the accepted
affinity boundary rather than reintroducing a competing C producer.

``CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST`` depends on ``KUNIT=y`` and
``SCHED_PROXY_EXEC``, and defaults to ``KUNIT_ALL_TESTS``. Unlike the Rust
production option, the test option remains available to the complete C
fallback and C-only builds so the same public fixtures can compare both
owners.

The underlying ``SCHED_PROXY_EXEC`` feature already depends on
``!PREEMPT_RT``. The formal PREEMPT_RT, PREEMPT_RT adjacent, and
``no-proxy-exec`` roles therefore disable the feature, package, helpers, and
controls together. They verify that the package does not leak into an
unsupported RT configuration.

Production entry
----------------

Rust directly defines the one production entry:

* ``find_proxy_task()`` -- resolves the blocked-on chain, performs idle
  publication, donor deactivation, and cross-runqueue migration, and owns
  admission and terminal rollback. It is unexported.

``find_proxy_task()`` is defined directly by
``rust/kernel/sched_proxy_exec_state.rs`` and is unexported. The scheduler
caller invokes the same symbol in Native and Fallback modes. In Native and
Production builds, the C object contains only retained narrow helpers and an
undefined reference to the Rust entry. In Fallback builds, the C object
defines the complete original entry.

The fallback function changes only its linkage: the accepted original body
was ``static`` and becomes an observable non-static symbol outside the
package guard. Its helper bodies, argument contract, state transitions,
warnings, deactivation, migration sequence, and final return are byte-equal
to the E3 baseline. No selected C entry tail-calls Rust. The KUnit-only C
wrapper ``sched_proxy_exec_state_test_call()`` acquires the current runqueue
lock and invokes the selected production implementation; it is compiled only
for focused tests and owns no production state.

State transitions
-----------------

Rust starts with a blocked donor and follows the mutex blocked-on chain.
After admission, the entry samples the source CPU and examines each task that
is marked blocked.

If the task has no blocked-on mutex, Rust clears the task edge and tests
whether the task is current. The current task clears its blocked
classification and becomes the returned execution context. A non-current
task reaches donor deactivation without an owner. The current-check order and
the blocked-on clear both occur while the source runqueue lock remains held.

For a non-null mutex, Rust acquires the mutex wait lock and then the task
blocked lock, in that order. It rechecks the exact blocked-on pointer while
both edge locks are held. A changed pointer releases both locks and returns a
retry result, allowing the scheduler to pick again. A stable edge records
whether the chain contains the current task before reading the mutex owner.

If the owner is absent, the task's blocked-on pointer is cleared while both
locks protect the edge. The current task then clears its blocked
classification, releases the locks in reverse order, and returns itself. A
non-current task releases both locks before ownerless donor deactivation.

If the owner exists, Rust reads the owner's runqueue membership and delayed
dequeue state while the mutex wait lock keeps the owner live. An owner that is
not on a runqueue or is delayed selects idle publication when the current task
is already in the chain. Otherwise Rust clears the blocked-on edge, releases
the edge locks, and deactivates the donor.

For an on-runqueue, non-delayed owner on another CPU, Rust again selects idle
publication if the current task is already in the chain. Otherwise it
releases the edge locks and migrates the donor to the owner's CPU. An owner
that is migrating back to this CPU selects idle publication.

For an owner on this CPU, Rust verifies that it is queued and re-reads its CPU
to close the migration race. An unqueued owner, a changed CPU, or the retry
classification releases the edge locks and returns no execution context. An
owner that is the same task as the blocked donor selects idle publication.

On the publish path, Rust saves the owner's previous blocked-donor pointer,
replaces it with the current blocked donor, releases both edge locks, and
continues the walk at the owner. If the chain ends in an unblocked task, Rust
checks that the final owner still has runqueue membership, emits the original
one-shot diagnostic when it does not, and returns the final owner.

Idle publication has fixed order: retire the previous donor and publish idle
as the next scheduling context, publish idle as the runqueue donor, mark the
idle task as needing reschedule, release the edge locks when they are held,
and return the idle task. Donor deactivation has fixed order: sample state,
emit the existing running-donor and blocked-edge warnings when applicable,
publish idle, remove the donor with the retained blocking primitive, and
return no execution context.

Cross-runqueue migration has fixed order: resolve the target runqueue, assert
the migration lock contract and donor invariant, publish idle on the source
runqueue, deactivate the donor without dropping the clock scope, save the
donor's wake CPU, publish the target task CPU, restore the wake CPU, remove
balance callbacks, unpin and release the source runqueue lock, attach the
donor to the target runqueue, reacquire and repin the source lock, update its
clock, and return no execution context.

The Native-only failure paths cover three independent transitions:

1. admission, before inspecting the donor;
2. publication, after writing the owner's blocked donor but before a walk can
   observe it;
3. any terminal state transition, before the corresponding field mutation or
   scheduler action.

Admission failure leaves every visible field unchanged. Publication failure
restores the saved blocked-donor value while both edge locks remain held and
then releases those locks. A transition failure leaves the blocked-on,
blocked-donor, runqueue, and task-state results at their pre-transition
values and releases any held edge locks. Each failed transaction can be
retried cleanly. Production compiles out the counters, selectors, and
rollback branches.

Ownership and concurrency
-------------------------

C retains the ``task_struct``, ``mutex``, ``rq``, private ``rq_flags``,
scheduler-entity, runqueue, and lock layouts. Rust accesses task blocked-on,
blocked-donor, blocked classification, runqueue state, CPU state, wake CPU,
task state, and scheduler-class fields only through narrow projection and
operation helpers. It never binds a private scheduler layout as an incomplete
opaque Rust value.

The documented scheduler lock order is task pi lock, runqueue lock, mutex
wait lock, and task blocked lock. This package already enters with the task
pi and source runqueue locks held by its scheduler caller. Rust owns every
edge-lock acquisition and reverse release, while C executes the raw-spinlock
primitive. The blocked-on recheck, owner sample, current-chain check, and
edge clearing occur only under the retained order. C contains no hidden
blocked-on lock acquisition around a Rust decision.

Mutex wait lock lifetime keeps the observed owner alive while Rust samples
its runqueue, delay, migration, queue, and CPU fields. The source runqueue lock
stabilizes the donor and same-CPU owner placement. Other-CPU owners are
handled by donor migration because the donor's scheduling context can move
toward the execution context. Once the donor is published as idle and
deactivated, Rust uses no stale runqueue reference. The retained lock-release
and reacquire helpers transfer the source lock, balance callbacks, lockdep
pin, and clock update without hiding a Rust scheduling decision.

Distinct runqueues and mutex edges can execute independently. The shared
task, mutex, runqueue, and scheduler-class objects are protected by the same
existing runqueue and edge locks as the C implementation. Rust introduces no
additional production lock, RCU publication, atomic counter, delayed work, or
extended critical section. Atomic observation exists only in focused Native
KUnit controls.

The accepted Wave 7 ``migration_cpu_stop()`` and ``select_fallback_rq()``
entries, the Wave 7 scheduler NUMA helpers, and the E3 affinity producer remain
unchanged. This package observes and updates scheduler state through their
retained C primitives and does not redefine, wrap, or tail-call those frozen
Rust entries.

Retained helpers
----------------

C retains exactly 36 helpers with the prefix
``rust_helper_sched_proxy_``. The declarations are in
``include/linux/sched-proxy-exec-state-rust.h`` and the definitions are in
``kernel/sched/core.c``:

* blocked-on, edge-lock, edge-recheck, mutex-owner, blocked-clear,
  blocked-donor, blocked classification, owner-state, task-CPU, migration, and
  queue projections or mutations (16 helpers);
* current-task, CPU, scheduler-class transition, idle publication, idle
  reschedule, idle-task, and task-state operations (7 helpers);
* running-donor, blocked-edge, and missing-owner diagnostics (3 helpers);
* donor blocking, migration assertion, donor deactivation, runqueue lookup,
  wake-CPU preservation, task-CPU publication, runqueue lock release, donor
  attach, and runqueue reacquire operations (10 helpers).

Each helper owns one narrow layout, lock, scheduler-class, queue, migration,
or diagnostic primitive. All 36 remain unexported, contain no selected
entry definition, and do not transfer to ``find_proxy_task()``. The seven
Native controls use the distinct prefix ``rust_sched_proxy_test_`` and are
not helpers. No production helper exists solely as an adapter to a selected
C entry.

Fallback and inverse behavior
-----------------------------

With ``CONFIG_RUST_SCHED_PROXY_EXEC_STATE`` disabled, the complete original
``proxy_*`` operations and ``find_proxy_task()`` body execute in C. The
Fallback, C-only, KASAN fallback, Fallback-test, C-only-test, and KASAN-test
roles define no Rust entry, helper, or test control. The C object contains the
complete baseline body and no helper prefix. C-only independently disables
Rust.

The formal PREEMPT_RT, PREEMPT_RT adjacent, and ``no-proxy-exec`` roles
disable the underlying feature. They define neither the selected entry nor a
helper or control in either C or Rust objects and keep the accepted
non-proxy scheduler path.

Direct roles are Native, KASAN Native, KCSAN, Production, Native adjacent,
and RT-group scheduling. Native, KASAN Native, KCSAN, and RT-group focused
roles compile the seven Rust controls. Production and Native adjacent compile
no control or failure selector. Every direct Rust object references all 36
helpers; the failure paths do not remove a helper from the production
disassembly graph. Every direct C object defines all 36 helpers and no
selected entry.

Focused and adjacent tests
--------------------------

The focused suite is ``sched-proxy-exec-state`` in
``lib/tests/test_sched_proxy_exec_state.c``. Its six exact case selectors are:

.. code-block:: text

   kunit.filter_glob=sched-proxy-exec-state
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_missing_mutex
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_missing_owner
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_owner_chain
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_four_workers
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_action_plan
   kunit.filter_glob=sched-proxy-exec-state.sched_proxy_test_failure_rollback

``missing_mutex`` marks the current task blocked without a blocked-on object
and proves the current ownerless return. ``missing_owner`` supplies a real
mutex with no owner and proves the locked clear-and-return sequence.
``owner_chain`` creates a sleeping donor blocked on a real mutex owned by the
test task, then proves donor publication, owner return, and preservation of
the donor's blocked edge. ``four_workers`` starts four real kernel threads
that contend on one mutex for 128 iterations each; it proves scheduler-driven
proxy-execution traffic and skips only at SMP1. After the measured work, the
workers and sleeping fixtures remain alive until their test calls
``kthread_stop()``, keeping each created task pointer valid through explicit
stop. This lifetime rule applies only to the test fixtures.

``action_plan`` checks both ownerless plans and all owner-edge classifications:
publish, retry, migration, idle, self-owner, delayed, missing queue, and
current-chain idle. ``failure_rollback`` injects admission, blocked-donor
publication, and terminal-transition failures, verifies unchanged state or
exact restoration, consumes exactly one failure, observes rollback state, and
requires a clean retry.

Direct roles run all six cases in Native, KASAN Native, KCSAN, and RT-group
SMP1/SMP4 starts. Fallback-test, C-only-test, and KASAN-test run the four
public cases through the complete C implementation. SMP1 therefore executes
five direct cases or three inverse cases and skips only the four-worker case.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=sched_wake_proxy_queue
   kunit.filter_glob=mutex_slowpath_state
   kunit.filter_glob=sched_wake
   kunit.filter_glob=sched_stop_state
   kunit.filter_glob=sched-affinity-change-state

They cover proxy wake queueing, mutex contention and blocked-on publication,
ordinary scheduler wake, stop-task execution, and the accepted affinity
producer that shares scheduler task and runqueue state. Native, Fallback,
C-only, and KASAN-test roles run all five suites at SMP1 and SMP4. The formal
PREEMPT_RT adjacent role runs the four suites available under
``!PREEMPT_RT``; the mutex-slowpath suite is correctly disabled there.

Exports and external-module ABI
-------------------------------

``find_proxy_task``, all 36 helpers, and all seven Native controls remain
unexported. No selected public entry gains an export record. The existing
ordinary ``sched_proxy_exec`` export remains usable by both GPL and
proprietary modules in Native, Fallback, and Production. C-only keeps the
frozen inline static-key path: an external module has no
``sched_proxy_exec`` symbol reference and is rejected on the unexported
``__sched_proxy_exec`` backing key. The stable ordinary ``set_user_nice``
probe succeeds for both licenses in all four builds. The independent
pre-existing GPL-only ``set_cpus_allowed_ptr`` symbol remains usable only by
GPL modules.

External-module probes cover stable ordinary access, the configuration-specific
``sched_proxy_exec`` ABI, GPL-only rejection, rejection of the unexported
production entry, rejection of every retained helper, rejection of every
Native control, and compilation of the shared task and mutex layout fields
used by the helpers. The layout probe covers task state, blocked
classification, blocked-on, blocked lock, blocked donor, runqueue membership,
wake CPU, delayed scheduler state, and mutex owner and wait-lock offsets.

Validation
----------

Validation requires all fifteen ``LLVM=1 W=1`` roles to pass with zero
compiler diagnostics, the focused matrix to accept all fourteen SMP1/SMP4
starts, and the complete C fallback body to remain identical to the accepted
E3 baseline apart from the intended non-static fallback linkage.

The focused matrix selects 72 case instances, records 65 effective passes and
seven expected SMP1 four-worker skips, and permits no failed case, warning,
lockdep report, KASAN report, or KCSAN report. The precise selector matrix
separately runs the full suite and every applicable case for the four direct
and three inverse focused roles. On its first pass, 42 of 43 starts were
accepted; the RT-group ``missing_owner`` singleton exited QEMU with status 0
before emitting KTAP. A low-concurrency retry of all seven RT-group starts
accepted 7/7, and the combined matrix accepts 43 starts and 72 selected case
instances with the rejected attempt preserved in its source report. The
adjacent matrix accepts all 48 SMP1/SMP4 starts across the active direct and
inverse roles. Ten startup-only frames reach only the expected missing-root
panic while KUnit remains disabled.

Strict frame restoration compiles each role at the KASAN or ordinary strict
frame limit, restores the archived configuration, and requires both the
configuration and every archived core, Rust, and focused-test object to be
byte-identical. Object ownership covers all fifteen roles and exact 36
helpers. Linked disassembly covers the six direct roles, requires every
helper to remain a C-owned non-transferring primitive, and requires the direct
entry graph to retain its branch flow and all 36 helper calls. Fifty-six
external-module probes and all seven negative package gates cover export
class, helper count and prefix, Fallback ownership, missing direct definition,
and malformed records.

Native and Production Clippy and rustdoc must be clean, with restored Rust
objects byte-identical. Rustfmt, changed-hunk clang-format, strict checkpatch,
``git diff --check``, and commit-email checks must pass. Focused Sphinx uses
``SPHINXDIRS=rust`` with warnings fatal and suppresses only the two
pre-existing cross-subproject ``ref.doc`` and ``ref.ref`` warnings for
``../process/kernel-docs`` and ``getting_llvm``. Final counts and exact
evidence are recorded in the package record and checkpoint.

Risk: Treating a task, mutex, runqueue, lock, or scheduler-class field as an
opaque incomplete Rust type can overwrite live scheduler state or violate
lockdep and interrupt discipline. Acquiring the mutex wait lock and task
blocked lock in the wrong order, releasing one early, or using an owner after
its lock lifetime ends can deadlock, use a freed task, or observe a torn
blocked edge. An incorrect idle publication can leave runqueue and
scheduler-class references to a donor that is about to disappear. A
deactivation or migration defect can remove the donor before publishing idle,
drop balance callbacks too late, restore the wrong wake CPU, attach the donor
to the wrong runqueue, or fail to reacquire the source lock and clock.

An export, fallback, or metadata defect can expose the entry, a helper, or a
control, change the ordinary or GPL-only ABI, omit a complete fallback body,
leave a C tail-call adapter, or make Native and Fallback disagree. A failure
or concurrency defect can publish a blocked donor before rollback, clear the
wrong edge, return an unavailable owner, lose a retry, or let four workers
observe inconsistent runqueue state.

Exit condition: Remove a retained boundary only when Rust can own its named
task, mutex, runqueue, lock, scheduler-class, queue, CPU-placement, diagnostic,
or export state without changing shared layout, lock order, interrupt and
lockdep restoration, owner lifetime, publication order, deactivation,
migration, rollback, concurrency, or external-module ABI. The package exits
only after ``find_proxy_task()`` is a direct Rust definition, C retains
exactly 36 narrow helpers, complete Fallback and C-only implementations
remain, and every build, focused, failure, concurrency, adjacent, startup,
strict-frame, ownership, disassembly, external-module ABI, negative-gate,
lint, documentation, and package check passes.
