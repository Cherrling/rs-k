.. SPDX-License-Identifier: GPL-2.0

Native Rust pending-signal delivery loop
========================================

Status and scope
----------------

``CONFIG_RUST_SIGNAL_DELIVERY`` selects native Rust for the production
``get_signal()`` entry. The native build excludes the C implementation. The
complete C implementation remains available when this option is disabled.

The boundary begins after the task returns from sleep or a syscall with a
pending-signal indication. It continues through terminal group exit, job
control, ptrace reporting, action selection, handler return, default action,
or fatal termination.

Rust owns the retry loop and all delivery decisions. C retains signal queues,
signal-set operations, locks, task-list traversal, scheduling, ptrace stop,
group-stop accounting, freezer handling, coredump, and architecture delivery.

Rust-owned loop
---------------

Rust checks the pending-signal notification, task work, thread signal state,
uprobe rejection, and freezer state before it acquires the signal lock.

After the lock, Rust processes completed stop or continue notifications. It
notifies the real parent and notifies a reparented group leader when required.

The delivery loop then selects one of these transitions:

1. Convert a terminal group-exit state into a fatal SIGKILL transition.
2. Participate in an existing group stop.
3. Run a ptrace job-control trap.
4. Run a freezer trap.
5. Leave non-fatal cgroup frozen accounting.
6. Dequeue a synchronous signal.
7. Dequeue the next local or shared pending signal.
8. Report a traced signal and use the tracer's replacement result.

Rust records the selected action, clears a one-shot handler, or continues for
an ignored signal. Default-ignore, unkillable, and group-stop policies use the
same state-machine loop.

Fatal signals set the signaled task state. Coredump signals run the connector
and coredump path. User-worker tasks return to their worker loop. Other fatal
signals exit the complete thread group.

For a handled signal, Rust publishes the selected action and signal number.
It hides tagged fault addresses unless the copied action requests tag bits.

Entry and retained boundary
---------------------------

Rust directly defines the production ``get_signal()`` entry. Native
``rust/kernel.o`` contains the definition. Native
``arch/x86/kernel/signal.o`` contains the applicable undefined reference.

The helper ABI is in ``include/linux/signal-delivery-rust.h``. C keeps these
boundaries:

* Signal-handler and task-list locks.
* Pending-signal and action-table layouts.
* Signal queue dequeue and pending-state recalculation.
* Signal classification and orphaned-process-group checks.
* Group-stop, ptrace trap, freezer, and cgroup freeze primitives.
* Parent notification and group-leader traversal.
* Fatal-signal printing, coredump, and thread-group exit.
* Architecture signal delivery after ``get_signal()`` returns.

Each helper performs one primitive, predicate, lock operation, or existing
subsystem transition. No helper selects a Rust loop stage.

Focused KUnit
-------------

``CONFIG_SIGNAL_DELIVERY_KUNIT_TEST`` adds eight cases:

* Return without a pending signal.
* Consume an explicitly ignored signal and a default-ignore SIGCHLD.
* Select a one-shot handler and verify handler reset.
* Preserve a blocked pending signal.
* Enter a real group stop and resume through SIGCONT.
* Stop for a traced SIGUSR1 and suppress it with PTRACE_DETACH.
* Inject a terminal group-exit state and execute the fatal SIGKILL path.
* Deliver handled signals from four concurrent processes.

Native counters verify entry, stop notification, terminal, stop, trap, freeze,
dequeue, ptrace, action, ignore, handler, default-ignore, group-stop, fatal,
empty, and completed-delivery stages. Fallback and C-only configurations run
the same real task transitions without Rust counters.

Validation record
-----------------

The focused matrix is complete:

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - PREEMPT_RT, Rust entry
     - 8 of 8
     - 8 of 8
   * - C fallback
     - Rust enabled, C entry
     - 8 of 8
     - 8 of 8
   * - C-only
     - ``CONFIG_RUST=n``
     - 8 of 8
     - 8 of 8
   * - KASAN
     - Rust entry, generic KASAN
     - 8 of 8
     - 8 of 8
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 8 of 8
     - 8 of 8

The native all-suite total increased from 250 to 258 cases. SMP4 passed 256
cases, skipped one expected case, and had one existing TCP listener ordering
failure. SMP1 passed 244 cases, skipped 12 non-SMP cases, and had two existing
TCP ordering failures. The isolated TCP suite passed all 8 cases at SMP4 and
SMP1.

Risk and reopening conditions
-----------------------------

A wrong loop result can lose a tracer report, consume a blocked signal, skip a
group stop, or return an uninitialized action. Wrong lock release order can
deadlock against task-list or ptrace operations.

A wrong fatal decision can return to user mode with SIGKILL pending or skip a
coredump. A wrong default policy can ignore a signal that belongs to global
init or deliver a group-stop signal in an orphaned process group.

Reopen this boundary if signal queues, task job control, ptrace stop, group
stop accounting, freezer state, cgroup freeze state, action flags, parent
notification, coredump, or architecture delivery changes.
