.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage I checkpoint
=========================

Scope
-----

Stage I moves process construction, executable loading, child waiting, pidfd
operations, remote process-memory access, and restartable-sequence state into
native Rust.

The stage contains six mandatory production packages. Each package defines
its selected production entries directly in Rust and retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - I1
     - ``kernel-clone-state``
     - ``6ecde702e864``
   * - I2
     - ``execve-loader-state``
     - ``73f94ecaa72d``
   * - I3
     - ``wait-child-state``
     - ``c2ec06d7ff9f``
   * - I4
     - ``pidfd-operation-state``
     - ``b743fd7f7b99``
   * - I5
     - ``process-vm-access-state``
     - ``4bcd0788d9cb``
   * - I6
     - ``rseq-transition-state``
     - ``e541e6921f43``

Rust ownership
--------------

Rust owns these production decisions:

* Clone flag promotion, validation, ptrace selection, task publication, and
  vfork ordering.
* Executable argument admission, interpreter and credential transitions,
  commit order, and rollback.
* Child selector validation, eligibility, wait traversal, state transition,
  status publication, and reap order.
* Pidfd descriptor and PID lifetime, selector validation, signal scope, poll
  readiness, and exit notification.
* Remote iovec admission, task and mm lifetime, mmap-lock scope, pinning,
  copy direction, dirty publication, unpinning, and partial results.
* Rseq transition dispatch, registration validation, ABI feature selection,
  user initialization, task publication, reset order, and recovery.

C retains the task, PID, signal, iovec, mm, page, VMA, rseq, and event
layouts. C also retains user copy, task and mm reference primitives, waitqueue
and scheduler operations, signal delivery, mmap locking, page pinning,
execution-loader primitives, rseq reset and exit-update primitives, syscall
ABI shells, and every fallback body.

Integrated runtime gate
-----------------------

The integrated image used ``kunit.filter_glob=*_state``. The filter selected
the six Stage I suites and the adjacent ``cma_area_state`` suite.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 41 pass, 1 skip
     - 42 pass
   * - Fallback
     - 39 pass, 1 skip
     - 40 pass
   * - C-only
     - 31 pass, 1 skip
     - 32 pass
   * - KASAN
     - 41 pass, 1 skip
     - 42 pass
   * - KCSAN
     - 41 pass, 1 skip
     - 42 pass
   * - MGLRU
     - 41 pass, 1 skip
     - 42 pass
   * - PREEMPT_RT with lockdep
     - 41 pass, 1 skip
     - 42 pass

The matrix used 14 KUnit boots. It selected 564 cases, passed 557, and
skipped seven expected SMP1 concurrency cases. No case failed.

Fallback and C-only expose fewer native failure-control and state-observation
cases. KASAN, KCSAN, and PREEMPT_RT preserve the Native case set.

KASAN reported no diagnostic. KCSAN reported no diagnostic and used
``nohz=off``. PREEMPT_RT enabled RCU lockdep checking and the lock dependency
validator. It reported no lock, RCU, atomic-sleep, or interrupt-context
diagnostic.

Adjacent subsystem gate
-----------------------

The final Native image ran cross-subsystem suites at SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP4
     - Additional result
   * - ``signal_delivery``
     - 8 pass
     -
   * - ``ptrace_stop_continue``
     - 4 pass
     -
   * - ``execve_transition``
     - 8 pass
     -
   * - ``mm_lifetime``
     - 6 pass
     - SMP1 6 pass
   * - ``mm_lifetime_state``
     - 8 pass
     - SMP1 6 pass, 2 skip
   * - ``vma_state``
     - 9 pass
     -
   * - ``dup_mmap``
     - 2 pass
     -
   * - ``task_exit_orchestration``
     - 2 pass
     -
   * - ``task_exit_notify``
     - 4 pass
     -
   * - Total
     - 51 pass
     - 12 pass, 2 skip at SMP1

The two SMP1 skips require two online CPUs. The separate SMP1 and SMP4
``IORING_OP_WAITID`` probes both printed ``IO_URING_WAITID_PASS`` and returned
zero.

No adjacent run reported a failure, KASAN report, KCSAN report, lock
diagnostic, Oops, or unexpected panic.

Cross-package correction
------------------------

The expanded gate enabled ``MM_LIFETIME_STATE_KUNIT_TEST`` and exposed a test
lifecycle defect in commit ``5b2ce3748233``. The toggle and exchange workers
reported completion and exited before the test called ``kthread_stop()``.
That order violates the kthread contract and made the caller use a released
task pointer.

Commit ``2ccff08383fe`` makes each worker wait for ``kthread_should_stop()``
after publishing completion. Worker timeout paths also wait for stop before
they return ``-EINTR``.

The fixed Native image passed ``mm_lifetime_state`` 8 of 8 cases at SMP4. At
SMP1 it passed six cases and skipped the two multi-CPU cases. No refcount
warning, task teardown warning, invalid access, or panic remains.

Production and section placement
--------------------------------

Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
with no initramfs. The Production image has no Stage I suite registration,
test-control symbol, or Stage I KUnit option.

Production contains all 30 Stage I production entries. It contains no Stage
I test control or package export. The selected init, resident, and
architecture-boundary bodies retain their C section rules.

Static and ABI gate
-------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Production entries
     - Helpers
   * - ``kernel-clone-state``
     - 2
     - 14
   * - ``execve-loader-state``
     - 4
     - 53
   * - ``wait-child-state``
     - 6
     - 41
   * - ``pidfd-operation-state``
     - 9
     - 39
   * - ``process-vm-access-state``
     - 4
     - 5
   * - ``rseq-transition-state``
     - 5
     - 15
   * - Total
     - 30
     - 167

Native ``rust/kernel.o`` defines all 30 production entries. The native
vmlinux defines all 167 declared helper names. Each helper contains one
layout, user-copy, task, PID, reference, lock, waitqueue, scheduler, page,
signal, syscall, or hardware operation.

Fallback and C-only retain the original production control flow. They define
no Stage I helper. The package audits also verified the x86-64 and compat
syscall relocations, pidfs callback entry, io_uring waitid caller, and task
and mm reference paths.

No Stage I production, helper, test-control, or test-suite symbol is
exported. No selected production entry forwards to a same-named C body in a
Native configuration.

The six Rust files pass rustfmt. The six new C interfaces and Stage I tests
pass clang-format. Clippy, Rustdoc, and the Rust Sphinx subset pass. Strict
checkpatch reports zero errors, warnings, and checks for the package and gate
changes. ``git diff --check`` passes.

Gate decision
-------------

Stage I passes. All six packages are complete.

The integrated matrix passed 557 of 564 selected cases and skipped seven
expected SMP1 cases. The SMP4 adjacent matrix passed all 51 cases. The SMP1
address-space retest passed 12 cases and skipped two multi-CPU cases.

Wave 6 progress is now 18 completed mandatory packages and three completed
stage gates. Stage J may start with ``user-namespace-state``.
