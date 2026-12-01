.. SPDX-License-Identifier: GPL-2.0

Native Rust ptrace stop and continue state
==========================================

Status and scope
----------------

``CONFIG_RUST_PTRACE_STOP_CONTINUE`` selects native Rust for the production
ptrace attach, stop, continue, and detach state machines. The native build
excludes the C definitions for those entries. The complete C implementation
remains available when this option is disabled.

The boundary begins with a PTRACE_ATTACH, PTRACE_SEIZE, or PTRACE_TRACEME
request. It continues through tracee freeze and stop publication, a tracer
continue request, and explicit detach or final unlink.

Rust owns attach validation, tracee freezing, stop publication, group-stop
participation, resume mode selection, detach cleanup, and final wake
selection. C retains shared task and signal layouts, lock acquisition,
credential checks, signal predicates, parent notification, cgroup hooks,
scheduler primitives, and architecture stop and step hooks.

Native entry points
-------------------

Rust directly defines these production entries:

* ``ptrace_stop()``
* ``ptrace_notify()``
* ``ptrace_check_attach()``
* ``ptrace_freeze_traced()``
* ``ptrace_unfreeze_traced()``
* ``ptrace_attach()``
* ``ptrace_traceme()``
* ``ptrace_resume()``
* ``ptrace_detach()``
* ``__ptrace_detach()``
* ``__ptrace_unlink()``

Native ``rust/kernel.o`` contains these definitions. Native
``kernel/ptrace.o`` and ``kernel/signal.o`` contain only the applicable
undefined references.

The helper ABI is in ``include/linux/ptrace-stop-continue-rust.h``. Each
helper performs one primitive, predicate, lock operation, or existing
subsystem transition. No helper selects a Rust stage or changes state-machine
order.

Two task and stop-code invariants retain an explicit diagnostic. A failed
invariant emits one warning and Rust returns before it publishes ptrace or
stop state.

Attach and trace-me state
-------------------------

PTRACE_SEIZE validates the address and option mask before publication. Rust
then encodes the seized and attach flags into the task ptrace state. A plain
PTRACE_ATTACH uses the original non-seized state.

Rust rejects kernel threads and attempts to trace a task in the current signal
group. It acquires the signal credential guard, checks access under the task
lock, and publishes the ptrace relationship under the task-list write lock.

Rust rechecks exit and attachment state after access validation. It links the
tracer, updates stopped state, and waits for the tracee TRAPPING handshake
before it reports the attach connector event.

PTRACE_TRACEME checks the current task, calls the security hook, and verifies
that the real parent is not exiting. Rust publishes the traced relationship
under the same task-list write lock.

Freeze and operation readiness
------------------------------

``ptrace_check_attach()`` reads the tracer relationship under the task-list
read lock. A normal operation then freezes the tracee under its signal lock.
Rust rejects listening, untraced, spurious-PID, and fatal-signal states.

After the freeze, Rust calls ``wait_task_inactive()`` and checks that the
tracee reached ``__TASK_TRACED`` or ``TASK_FROZEN``. A failed check returns
``-ESRCH`` and the operation path unfreezes the tracee.

``ptrace_unfreeze_traced()`` clears the freeze under a held task signal
handler. If a fatal signal is pending, Rust also clears traced state and wakes
the task from ``__TASK_TRACED``.

Stop publication
----------------

Rust owns the stop sequence after the caller acquires
``current->sighand->siglock``. The architecture stop hook runs with the signal
lock released and the lock is reacquired before the stop state changes.

Rust rejects the stop when the task is no longer traced or a fatal signal is
pending. Otherwise it sets ``TASK_TRACED``, sets ``JOBCTL_TRACED``, publishes
the stop report, and clears TRAPPING only after the state store is visible.

For a group stop, Rust participates in group-stop accounting. It clears the
stop and notification trap bits, releases the signal lock, and notifies the
tracer under the task-list read lock. The real parent receives the group-stop
notification when the tracee was detached or reparented.

Rust then enters frozen accounting and calls the scheduler in
``TASK_TRACED``. The return path retires frozen accounting, clears listening
and freeze state, clears the stop report fields, and recalculates pending
signals.

Continue and detach
-------------------

PTRACE_CONT, PTRACE_SYSCALL, PTRACE_SINGLESTEP, PTRACE_SINGLEBLOCK, and the
available SYSEMU modes use one resume state machine. Rust validates the signal
and selects syscall tracing, syscall emulation, block step, or single step.

Rust updates the selected architecture mode before it clears traced state.
The signal lock protects exit-code publication and the wake of
``__TASK_TRACED``.

PTRACE_DETACH disables architecture tracing and validates the detach signal.
Rust publishes the detach exit code under the task-list write lock and then
uses the common unlink transition.

Unlink restores the real parent, removes the ptrace-list entry, and releases
the tracer credential. It clears ptrace and every pending trap under the
signal lock. A live task in a group stop gets a restored stop-pending state and
a traced wakeup.

The detach transition also handles a zombie group leader. Rust performs parent
notification or autoreap cleanup and selects ``EXIT_DEAD`` only when the
original detach conditions require final task release.

Focused KUnit
-------------

``CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST`` adds four cases:

* Reject invalid PTRACE_SEIZE data and a kernel-thread attachment.
* Attach a real task, reject invalid resume data, continue it, reject an
  invalid detach signal, and detach it.
* Run a real PTRACE_TRACEME parent-child flow and reject a second TRACEME.
* Attach, stop, continue, and detach four tracees concurrently.

The tests create real non-kthread tasks with ``kernel_clone()``. Each tracee
enters two real ptrace stops. A return completion separates the first and
second stop without a fabricated task state.

Native counters verify attach, trace-me, check-attach, freeze, unlink, stop,
group-stop, resume, and detach entries. Fallback and C-only configurations run
the same functional cases without Rust counters.

Validation record
-----------------

The focused matrix is complete:

===============  ==============================  =======  =======
Configuration    Features                        SMP4     SMP1
===============  ==============================  =======  =======
Native           PREEMPT_RT, Rust entry          4 of 4   4 of 4
C fallback       Rust enabled, C entry           4 of 4   4 of 4
C-only           ``CONFIG_RUST=n``               4 of 4   4 of 4
KASAN            Rust entry, generic KASAN       4 of 4   4 of 4
Lockdep          PREEMPT_RT, PROVE_LOCKING       4 of 4   4 of 4
===============  ==============================  =======  =======

The final native SMP4 all-suite run passed 249 cases with no failures and one
expected skip. The native SMP1 run passed 236 cases, skipped 12 non-SMP cases,
and had two existing TCP listener ordering failures. The isolated TCP suite
then passed all 8 cases at SMP1.

A production build with this package's KUnit option disabled passed Clippy,
Rustdoc, and ``W=1``. Its four-vCPU boot reached the expected missing root
filesystem panic and reported no other warning or diagnostic.

Symbol inspection shows one strong definition of each entry in native
``rust/kernel.o``. Native ``kernel/ptrace.o`` and ``kernel/signal.o`` contain
only the applicable undefined references. Every linked native image has one
definition per entry and no unresolved symbol. No public entry, helper, or
test counter has a ``Module.symvers`` entry.

Risk and reopening conditions
-----------------------------

A wrong attach publication can expose a partially linked tracer. A missed
freeze or readiness check can operate on a running tracee. Wrong stop
publication order can lose a tracer wakeup or leave TRAPPING set.

A wrong resume mode can execute an unexpected syscall or instruction step.
A wrong unlink order can expose stale credentials, lose a group-stop state, or
release a task while its ptrace relationship is visible.

Reopen this boundary if task-list or signal locking changes, ptrace state bits
change, group-stop accounting changes, parent notification changes, scheduler
state handling changes, or architecture stop and step hooks change.
