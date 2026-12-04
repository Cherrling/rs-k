.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage B checkpoint
=========================

Scope
-----

Stage B establishes native Rust ownership for lock owner state, read and
write counts, completion state, and all wait and wake state above the
scheduler and architecture primitives.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. Stage B starts after the Stage A
checkpoint and contains seven production packages.

Each package defines its selected production entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

================  ==================================  ======================
Order             Package                             Commit
================  ==================================  ======================
B1                ``mutex-owner-state``               ``fe578682994b``
B2                ``ww-mutex-state``                  ``3f7be2aea754``
B3                ``rwsem-state-ownership``           ``e75ad121837a``
B4                ``qrwlock-state-ownership``         ``bbe6289148a2``
B5                ``semaphore-state-ownership``       ``a64863a47232``
B6                ``completion-state-ownership``      ``331e5e592084``
B7                ``waitqueue-swait-rcuwait-state``   ``28ad973bfdfa``
================  ==================================  ======================

The stage adds 30 direct production entries. It also audits the five existing
production ``rcuwait`` entries and confirms that Rust defines every body
directly.

Rust now owns these production decisions:

* Mutex construction, destruction, lockdep selection, and managed-device
  callback selection.
* Wait/wound mutex base construction, context reset, and locked-status
  selection.
* Read/write semaphore owner and count classification.
* Queued read/write lock count transitions and slow-path selection.
* Semaphore count and last-holder construction.
* Completion count initialization, reuse, and ordering-hook selection.
* Wait entry construction, activity and sleeper queries, priority insertion,
  and tail insertion.
* Simple wait activity and barrier-synchronized sleeper queries.

C retains lock and list layouts, architecture atomics and barriers,
intrusive waiters, scheduler state and wakeup, lockdep delivery, tracing,
timeouts, signals, debug validation, and complete fallback definitions.

Integrated runtime gate
-----------------------

The final Native image ran the Stage B suites in one boot at SMP1 and another
boot at SMP4:

====================  =============  =============
Suite                 SMP1 result    SMP4 result
====================  =============  =============
completion            7 of 7         7 of 7
mutex                 11 of 11       11 of 11
rwsem                 10 of 10       10 of 10
rwlock                4 of 6         6 of 6
semaphore             7 of 7         7 of 7
waitqueue             19 of 19       19 of 19
wait_bit              7 of 7         7 of 7
swait                 6 of 6         6 of 6
rcuwait               8 of 8         8 of 8
====================  =============  =============

The SMP1 run completed 79 cases and skipped the two contended queued-lock
cases. Those cases require multiple CPUs. The SMP4 run passed all 81 cases.

The ``[mrscw]*`` suite glob also ran adjacent suites that share the lock,
scheduler, and wait paths. Native SMP1 completed every selected suite. An
initial Native SMP4 run had one unrelated ``superblock_lifecycle`` rollback
failure. The focused rerun passed 7 of 7, and a second full SMP4 run passed
every selected suite.

Diagnostic matrix
-----------------

All five final configurations used ``LLVM=1`` and ran the same suite glob at
SMP1 and SMP4:

================  ==============================  ===========  ===========
Configuration     Features                        SMP1 result  SMP4 result
================  ==============================  ===========  ===========
Native            Native Rust                     79, 2 skip   81 of 81
Fallback          Matching Rust options off       79, 2 skip   81 of 81
C-only            ``CONFIG_RUST=n``               79, 2 skip   81 of 81
KASAN             Generic KASAN, debug mutex      80, 2 skip   82 of 82
Lockdep           PREEMPT_RT, lockdep             54 of 54     54 of 54
================  ==============================  ===========  ===========

KASAN passes one additional debug-mutex case. The queued-lock and read/write
lock KUnit suites do not exist under this PREEMPT_RT configuration, so the
lockdep row covers the six applicable suites.

The ten-boot matrix executed 750 cases successfully. It contains eight
expected SMP1 queued-lock skips in Native, fallback, C-only, and KASAN.
Lockstep package variants passed the same Stage B cases before the integrated
matrix.

No Stage B suite reported a failure, KASAN report, or lockdep complaint. The
broader prefix filter also selected unrelated suites. Its lockdep log contains
an existing warning in ``rust_spinlock_irq_condvar``. Its KASAN log contains a
pre-existing non-static lock key report in ``rtmutex_pi_transition``. Neither
suite uses a Stage B entry or blocks this gate.

Cross-package invariants
------------------------

The integrated matrix checks these Stage B contracts:

* Mutex and wait/wound construction preserve owner, class, and waiter state.
* Read/write semaphore and queued-lock count transitions preserve handoff.
* Semaphore waiters keep FIFO order and direct ownership transfer.
* Completion count changes occur after the selected ordering hook.
* Wait insertion occurs before a task can miss the corresponding wakeup.
* Exclusive and priority wait flags preserve traversal and wake budgets.
* Simple wait and wait queue barrier queries observe insertion in order.
* RCU wait publication, condition, signal, timeout, and wake ordering remain
  unchanged.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Every Stage B package passed targeted ``W=1`` builds for Native, fallback,
C-only, KASAN, and PREEMPT_RT with lockdep. Every package also passed
Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line clang-format, strict
checkpatch, and ``git diff --check``.

All packages checked symbol ownership, export class, duplicate exports, and
unresolved symbols. Native, fallback, C-only, KASAN, and PREEMPT_RT external
module probes resolved the applicable entries with their original ordinary
or GPL visibility.

Disassembly checks confirmed direct Rust bodies for each migrated entry.
Retained C helpers expose only list predicates, locks, barriers, task,
signal, scheduler, and architecture operations. No Stage B production entry
uses a C adapter or forwarding wrapper.

Gate decision
-------------

Stage B passes. All seven packages are complete. The integrated Native run
passes all 81 SMP4 cases, the ten-boot matrix passes 750 cases with only the
eight documented SMP1 skips, and no Stage B package remains pending in the
roadmap.

Stage C may start with ``timer-wheel-state-hotplug``. Stage C must preserve
the lock ownership, waiter ordering, and wake publication contracts recorded
here.
