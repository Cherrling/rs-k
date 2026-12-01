.. SPDX-License-Identifier: GPL-2.0

Native Tree RCU callback lifecycle
==================================

Status and scope
----------------

``CONFIG_RUST_RCU_CALLBACK_LIFECYCLE`` selects native Rust for ``call_rcu()``
and ``rcu_do_batch()``. It also selects native Rust for ``call_rcu_hurry()``
when ``CONFIG_RCU_LAZY`` is enabled. The native build excludes the
corresponding C definitions. The complete C implementations remain available
when this option is disabled.

Rust owns these production decisions:

* Callback-head alignment and callback-function validation.
* Debug-head queue validation and double-queue handling.
* Callback publication and allocation-stack capture order.
* Default, lazy, and hurry policy.
* Per-CPU callback-list preparation and overload checks.
* NOCB or core callback handoff selection.
* Batch readiness, extraction, iteration, invocation, and throttling.
* Remaining-callback requeue and callback-count release accounting.
* Test-only stage failure selection and recovery.

C retains ``rcu_head``, ``rcu_data``, callback-list, and callback-list
segment layouts. C also retains raw locks, IRQ primitives, KASAN annotation,
debugobjects, NOCB internals, tracepoints, grace-period state, tick
dependencies, callback ABI, and the complete fallback implementation.

Queue state machine
-------------------

Rust reports a misaligned callback head with the established warning. It
rejects a null callback. Debugobjects checks whether the head is already
queued. A duplicate callback receives the established leak callback and
diagnostic report.

For an accepted callback, C helpers publish the callback function, clear the
next pointer, and capture the auxiliary allocation stack. Rust saves local IRQ
state, obtains the current CPU's RCU data, and checks that the CPU is online.

Rust derives the lazy policy while interrupts remain disabled. It initializes
an inactive callback list during early boot, checks callback overload, and
selects the offloaded or core path. The NOCB path receives the lazy decision
and saved IRQ flags. The core path receives the same saved IRQ flags. Rust
restores IRQ state after the handoff.

Test-only failures at queue entry leave the callback head unchanged. The
focused suite retries the same callback and verifies its eventual invocation.

Batch state machine
-------------------

``rcu_do_batch()`` starts by checking whether ready callbacks exist. An empty
batch records the established start and end traces and returns.

Rust stores the batch context in a fixed stack value. C initializes the local
callback list, callback limit, time limit, saved IRQ flags, and jiffies limit.
The helper atomically extracts ready callbacks, records segment traces, and
sets the task's RCU tick dependency.

Rust dequeues each callback and increments a ``c_long`` invocation count. C
helpers unqueue the debug head, acquire the callback lockdep map, trace the
invocation, copy the callback ABI, and clear the published callback pointer.
Rust invokes the copied callback and releases the lockdep map.

After each callback, C helpers apply the softirq or kthread rescheduling and
time-limit policy. Rust breaks the batch when the helper requests it. The final
helper requeues remaining callbacks, releases the extracted count, restores
the callback limit, updates forced-grace-period snapshots, checks callback-list
invariants, drops the NOCB lock, and clears the tick dependency.

Focused KUnit
-------------

``CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST`` registers these cases:

* Queue and invoke one ordinary callback.
* Queue and invoke one hurry callback.
* Queue and invoke 64 callbacks in a batch.
* Queue an RCU work item, complete its delayed work handoff, and verify a
  repeated flush observes an idle item.
* Inject a queue-entry failure and successfully retry the same callback.

The fallback and C-only builds run the four real callback cases. A separate
``CONFIG_RCU_LAZY=y`` build runs all five cases with lazy callbacks and NOCB
handoff enabled.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust queue and batch
     - 5 of 5
     - 5 of 5
   * - C fallback
     - Rust enabled, C lifecycle
     - 4 of 4
     - 4 of 4
   * - C-only
     - ``CONFIG_RUST=n``
     - 4 of 4
     - 4 of 4
   * - KASAN
     - Rust queue and batch
     - 5 of 5
     - 5 of 5
   * - Lockdep
     - ``CONFIG_PROVE_LOCKING=y``
     - 5 of 5
     - 5 of 5
   * - PREEMPT_RT
     - Rust lifecycle and lockdep
     - 5 of 5
     - 5 of 5

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The lockdep and PREEMPT_RT runs produced
no lock dependency warning.

The separate lazy diagnostic enabled ``CONFIG_RCU_LAZY`` and
``CONFIG_RCU_NOCB_CPU``. It booted with ``rcu_nocbs`` covering every CPU and
reported that callback processing was offloaded. Native passed five of five
cases and C fallback passed four of four cases at SMP4 and SMP1. Symbol
inspection confirmed that this build defines native Rust ``call_rcu_hurry()``
and the C fallback defines its C counterpart.

Production non-RT SMP4 and SMP1 startup reached the expected
missing-root-filesystem panic with the focused test disabled and KUnit
disabled at boot. Production PREEMPT_RT SMP4 and SMP1 startup reached the same
expected panic. Production non-RT and PREEMPT_RT Rust and RCU targets build
with ``W=1`` and no warning.

Symbol inspection shows that native ``rust/kernel.o`` defines the production
entries. Native ``kernel/rcu/tree.o`` has undefined production references and
helper definitions. Fallback and C-only builds retain their C implementations.
The linked production image contains one production definition of each entry
and no callback-lifecycle test symbol. Automatic Rust export metadata excludes
the production and test entries. ``Module.symvers`` retains the original GPL
export of ``call_rcu()`` and does not export lifecycle helpers or test entries.
Disassembly shows direct call relocations to the Rust entries. No C wrapper or
tail-call adapter is present.

Risk and reopening conditions
-----------------------------

A duplicate queue can corrupt the callback list. Incorrect IRQ or NOCB state
can lose a callback wakeup. A wrong lazy decision can delay a latency-sensitive
callback. A batch extraction or requeue error can lose callbacks or retain
stale counts. A callback-order error can expose freed memory.

Reopen this boundary if callback-head layout, debugobjects state, callback ABI,
lazy policy, NOCB handoff, callback-list segments, batch time limits, tick
dependencies, tracepoint order, or grace-period ordering changes.
