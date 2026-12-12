.. SPDX-License-Identifier: GPL-2.0

Native futex wait and wake
==========================

Status and scope
----------------

``CONFIG_RUST_FUTEX_WAIT_WAKE`` selects native Rust for the production
``futex_wake()``, ``futex_wake_op()``, ``__futex_wait()``, and
``futex_wait()`` entries. The native build excludes the C definitions of all
four state machines. The complete C implementations remain available when
this option is disabled.

Wake starts after a caller supplies a futex address, options, and a wake
limit. It ends with an incompatible bitset rejection, a priority-inheritance
rejection, a completed wake count, or the bucket-pending early exit.

Wait starts after a caller supplies a futex address, an expected value, and an
optional absolute timeout. It ends with a wake, timeout, signal, setup error,
or no-wake setup result.

Rust owns these production decisions:

* Zero-bitset rejection.
* Futex key success and robust-unlock failure order.
* Strict-flag zero-wake early exit.
* Hash-bucket pending short circuit.
* Address, priority-inheritance, and bitset matching.
* Wake count limit and rejection precedence.
* Queue-entry retry loop and setup error return.
* Wake, timeout, signal, and spurious-wakeup terminal selection.
* Timer setup, destruction, and restart packet selection.
* Paired-address key lookup, two-bucket locking, atomic comparison, fault
  retry, and first and second wake traversal.

C retains futex key lookup, private-hash references, hash-bucket layout,
queue layout, bucket locks, plist traversal, wake callbacks, wake queue
submission, timer operations, user access, and task state.

Wake sequence
-------------

Rust rejects a zero bitset before it reads the futex address. It then resolves
the futex key and applies the robust-unlock option. A failed key lookup or
failed robust unlock returns the compatible error before bucket lookup.

A strict wake request with a zero limit returns zero after key resolution. A
normal request resolves the hash bucket and returns zero when no waiters are
pending. Rust takes the bucket lock only after pending waiters are visible.

Rust records the next queue entry before it evaluates the current entry. This
keeps the iteration valid when a wake removes the current entry. Rust skips a
different address. It rejects a matching priority-inheritance waiter with
``-EINVAL``. It skips a matching waiter when the bitsets do not overlap.

A valid waiter is placed on the wake queue. Rust stops after the wake count
reaches the requested limit. Rust releases the bucket lock and flushes the
wake queue in that order. A priority-inheritance rejection returns ``-EINVAL``
after the flush.

Wait sequence
-------------

Rust initializes one queue entry and reuses it across setup retries. Each
attempt calls C setup. Setup resolves the key, locks the bucket, reads the
futex word, and queues the task. Rust returns a setup error without sleeping.

After queuing, Rust calls the C sleep operation and then unqueues the entry.
An entry already removed by a waker is a successful wake. Otherwise, an
expired timer reports timeout before a pending signal reports interruption.
A pending signal without timeout expiry returns ``-ERESTARTSYS``.

A spurious wakeup returns to setup. Rust does not return a terminal result
until wake, timeout, signal, or setup error is known.

The outer wait entry prepares a timer from the absolute timeout. It destroys
the timer after the inner wait ends. A timeout signal selects the C restart
packet helper. The helper installs the futex restart data and returns
``-ERESTART_RESTARTBLOCK``. A wait without timeout returns
``-ERESTARTSYS`` directly.

Wake queue stability
--------------------

The wait and wake test exposed two cross-layer wake queue defects.

First, Rust code addressed ``task->wake_q`` with a bindgen offset. The C
compiler randomizes ``task_struct``, so this offset was not stable. C now
returns the embedded wake queue node with a helper. Rust still owns the claim,
append, drain, and task reference decisions.

Second, a Rust wake queue moved after C initialized its self-referential tail
pointer. The queue now uses pinned storage. Rust initializes the final
location and flushes that location before the storage becomes reusable.

Failure and early-exit rules
----------------------------

A zero bitset rejects both wait and wake. A key failure or robust-unlock
failure returns the C error. A strict zero wake returns zero. A bucket with no
pending waiter returns zero before locking.

A different address and a non-overlapping bitset skip the waiter. A matching
priority-inheritance waiter rejects the operation. A reached wake limit stops
iteration without over-waking.

An unequal futex value, a key mismatch, or user access failure ends setup
without a sleep. A woke waiter returns zero. A timeout returns
``-ETIMEDOUT``. A signal returns ``-ERESTARTSYS`` or installs a restart packet.

KUnit builds provide stage counters and failure injection for both production
state machines. The production object contains no counters or injection
state.

Focused KUnit
-------------

``CONFIG_FUTEX_WAIT_WAKE_KUNIT_TEST`` registers these cases:

* Wake one real waiter through a user mapping.
* Wake four concurrent waiters with a per-call limit of two.
* Verify a real timeout.
* Verify signal interruption without timeout and with restart selection.
* Repeat eight wait and wake cycles.
* Verify skip, priority-inheritance, bitset, task, and limit decisions.
* Verify wake, timeout, signal, and retry wait decisions.
* Verify one real waiter on each address of an atomic wake operation.
* Verify failure injection in wake, atomic-wake, and timeout stages.

Native builds run all ten cases. Fallback and C-only builds run the six
real wait and wake cases.

Validation record
-----------------

.. list-table::
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries
     - 10 of 10
     - 10 of 10
   * - C fallback
     - Rust enabled, C entries
     - 6 of 6
     - 6 of 6
   * - C-only
     - ``CONFIG_RUST=n``
     - 6 of 6
     - 6 of 6
   * - KASAN
     - Rust entries, generic KASAN
     - 10 of 10
     - 10 of 10
   * - KCSAN
     - Rust entries, generic KCSAN
     - 10 of 10
     - 10 of 10
   * - Lockdep
     - PREEMPT_RT, PROVE_LOCKING
     - 10 of 10
     - 10 of 10

Every focused run reached the expected missing-root-filesystem panic. The
KASAN runs produced no KASAN report. The Lockdep runs produced no lock
dependency warning.

The production image disables ``FUTEX_WAIT_WAKE_KUNIT_TEST``. Its Native
PREEMPT_RT W=1 target build completed without a warning. SMP4 and SMP1
startup both reached the expected missing-root-filesystem panic.

Symbol inspection shows all four production entries in native
``rust/kernel.o``. Native ``kernel/futex/built-in.a`` contains undefined
references to all four entries. Fallback and C-only builds contain their C
definitions. The production image contains no test symbol. The automatic Rust
export list excludes the production entries and test helpers. C helper
symbols remain global but have no export entry.

Disassembly shows the wake-key and robust-unlock gates before bucket lookup.
It shows bucket-pending exit, locked iteration, match and bitset decisions,
unlock, and wake queue flush. It also shows the repeated wait setup loop,
terminal result selection, timer destruction, and restart packet installation.

Targeted Rustfmt, Clippy in production and KUnit configurations, rustdoc,
focused Sphinx, strict checkpatch, changed-hunk clang-format, and
``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong key or bitset match can wake an unrelated task. A missed pending check
can corrupt the queue snapshot. A wrong wake limit can wake too many tasks.
Wrong bucket unlock and flush order can deadlock or lose a wake.

A wrong wait terminal choice can report success before a wake. A wrong timer
or restart transition can lose an absolute timeout or resume with stale
arguments. A wrong queue lifetime can leave a task linked after its stack
entry is gone.

Reopen this boundary if futex key layout, private-hash references,
``futex_q`` layout, plist iteration, bucket locking, wake callbacks, wake
queue layout, task layout, timer setup, restart block layout, or the futex
return-value contract changes.
