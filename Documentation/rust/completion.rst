.. SPDX-License-Identifier: GPL-2.0

Native Rust Completion Migration
================================

Status and scope
----------------

The ``CONFIG_RUST_COMPLETION`` option selects an experimental native Rust
implementation of completions.  The migration keeps the existing
``struct completion`` layout and caller-facing API.

The Rust code owns these production decisions:

* The initial completion count and wait queue construction order.
* The count reset used when a completion is reused.
* The acquire and release ordering hook selected by the wait protocol.
* Completion count increments and decrements.
* Saturation at ``UINT_MAX`` after broadcast completion.
* Waiter queue loops for finite and infinite waits.
* Timeout and pending-signal results.
* Single completion, current-CPU completion, and broadcast completion.
* Non-blocking count consumption and completion queries.

The original C state machine remains the fallback when the option is disabled.

Entry points and ownership
--------------------------

Rust directly defines the eighteen public entry points and retains their names
and signatures. Seventeen entry points use the ordinary ``EXPORT_SYMBOL``
class, and ``complete_on_current_cpu()`` remains unexported.
``init_completion()``, ``reinit_completion()``, ``complete_acquire()``, and
``complete_release()`` are no longer inline functions in the native build.
The static initializer remains an inline C construction boundary.

The production state machine is in ``rust/kernel/completion_core.rs``.
The native ``kernel/sched/build_utility.o`` provides the narrow primitive
boundary and the ordinary export records. It defines no public completion
entry body. Rust owns initial done-counter construction, reuse, and ordering
hook selection. The complete inline construction and C implementations remain
available when the option is disabled.

Retained C boundary
-------------------

The following operations stay in C because they use scheduler, task,
architecture, or locking internals:

* Raw spinlock acquisitions and interrupt state restoration.
* Current task state stores and pending-signal queries.
* Sleepability checks and completion memory-ordering hooks.
* Normal and I/O scheduler timeout calls.
* Simple wait queue preparation, finish, single wake, and broadcast wake.
* Simple wait queue, raw spinlock, and lockdep construction.
* The scheduler flag for current-CPU wakeup preference.
* The realtime threaded-context lock assertion.

These helpers do not modify completion counts or decide when a wait succeeds,
times out, or accepts a signal.

Important invariants
--------------------

The embedded swait lock protects completion counts and waiter membership.
The wait loop drops that lock only while the current task sleeps.  It restores
the task state and removes the stack wait entry before returning.

``init_completion()`` stores zero and then constructs the embedded wait queue.
``reinit_completion()`` stores zero without reconstructing the wait queue.
The caller must finish all previous waiters before reuse. The wait loop calls
the Rust ordering entries around its locked count consumption.

``complete()`` increments a nonzero-bounded count and wakes one FIFO waiter.
``complete_all()`` stores ``UINT_MAX`` and wakes every queued waiter.
``try_wait_for_completion()`` never consumes a broadcast completion.

``completion_done()`` acquires and releases the wait lock after a nonzero
count observation.  This synchronizes with ``complete()`` before a caller can
free the completion.

Validation gate
---------------

The migration unit must pass these checks before integration:

* Rust-enabled and C fallback x86_64 builds.
* Native Rust, Rust fallback, and C-only builds and boots with one and four
  virtual CPUs.
* Rust-enabled KASAN, lockdep, prove-locking, debug spinlocks, and
  PREEMPT_RT builds.
* Count consumption, finite timeout, and all public wait variants.
* State construction, ordering entry dispatch, single completion, and reset.
* FIFO single completion with queued kernel threads.
* Broadcast completion, saturation, reset, and future-waiter behavior.
* Interruptible signal rejection.
* Concurrent completion producers.
* Symbol checks showing Rust defines all eighteen public entry points and the
  native C object defines no public completion body.
* Export checks showing seventeen ordinary exports remain and
  ``complete_on_current_cpu`` remains unexported.
* The nine sleeping wait entry points remain in ``.sched.text``.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The final tree passed these x86_64 checks with ``LLVM=1``:

* Native Rust, fallback, C-only, KASAN, and PREEMPT_RT with lockdep each
  passed seven tests at SMP1 and SMP4.
* Native SMP4 passed two additional runs, for three consecutive runs.
* The twelve focused runs passed 84 of 84 cases.
* Native SMP4 adjacent suites passed 51 selected cases.
* KASAN and PREEMPT_RT with lockdep SMP4 adjacent suites each passed 59
  selected cases.

The seven cases cover state construction, count consumption and timeout,
public wait variants, signal interruption, FIFO single completion, broadcast
completion, and concurrent producers. The logs contain no unexpected
``WARNING``, ``BUG``, ``Oops``, KASAN report, failed test, lock dependency
diagnosis, or kernel panic.

The object-level ABI checks covered five configurations. Native, KASAN, and
PREEMPT_RT define all four state entries in ``rust/kernel.o``. Their
``kernel/sched/build_utility.o`` objects reference those entries and define
none. The Rust fallback and C-only configurations retain the inline state
entries and have no native state reference.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files contain the seventeen
ordinary ``EXPORT_SYMBOL`` entries. They contain no GPL export or duplicate for
these names and no export for ``complete_on_current_cpu``. The generated Rust
GPL export headers exclude all eighteen names. Five proprietary modules built,
and the three native build classes imported all four state entries.

Rustfmt, Clippy, Rustdoc, five targeted ``W=1`` builds, focused Sphinx,
changed-line clang-format, checkpatch with strict mode, and
``git diff --check`` passed.

Review conditions
-----------------

Reopen the C boundary decision if any of these conditions changes:

* Kernel Rust gains safe abstractions for task state, scheduling, signals, raw
  locks, or swait membership.
* Compile-time completion initialization starts to depend on Rust state.
* The completion count type or saturation value changes.
* A generic or architecture-specific completion ordering hook becomes
  non-empty.
* A scheduler action other than normal or I/O timeout is introduced.
* Completion wakeup ordering or signal behavior changes.
* Benchmarks show that the out-of-line ABI and helper transitions are too
  costly for scheduler-core users.
