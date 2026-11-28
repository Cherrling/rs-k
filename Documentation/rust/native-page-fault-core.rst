.. SPDX-License-Identifier: GPL-2.0-only

Native page-fault validation, dispatch, and completion
======================================================

Introduction
------------

``CONFIG_RUST_PAGE_FAULT_CORE`` selects native Rust for the
``handle_mm_fault()`` policy. The option builds on the native Rust page
allocation, page release, and page-cache boundaries.

Rust defines one production symbol:

* ``handle_mm_fault()``

The symbol remains GPL-only.

Ownership boundary
------------------

Rust owns these decisions:

* Current-task state normalization at fault entry.
* ``FAULT_FLAG_UNSHARE`` and write-fault validation.
* Copy-on-write, VMA write, and VMA-lock retry-nowait checks.
* Architecture access rejection.
* User memory-cgroup fault entry and exit order.
* Hugetlb versus ordinary fault dispatch.
* Droppable VMA OOM suppression.
* Peaceful memory-cgroup OOM synchronization.
* Fault accounting order and completion return.

C retains these primitives:

* VMA, fault, page-table, and architecture fault layouts.
* VMA and mmap locks, task state, signals, and memory-cgroup synchronization.
* PTE, PMD, and PUD traversal.
* Architecture page-table operations and TLB maintenance.
* Copy-on-write, swap, file, THP, NUMA, and userfaultfd faults.
* Hugetlb page-table handling.
* Fault counters and accounting helpers.

The helper ABI is in ``include/linux/page-fault-core-rust.h``. The helpers
perform layout access, locking primitives, architecture checks, memory-cgroup
operations, task-state changes, page-table traversal, and accounting. They do
not define ``handle_mm_fault()``.

Validation and dispatch
-----------------------

``handle_mm_fault()`` normalizes the current task before it examines the VMA.
An invalid unshare request returns ``VM_FAULT_SIGSEGV``. A VMA-lock request
that also disables retry returns ``VM_FAULT_SIGSEGV``. In all failure paths,
Rust performs fault accounting before it returns.

After validation, Rust performs the architecture access check, enters the
user memory-cgroup fault state, enters the LRU-generation fault state, and
selects the hugetlb or ordinary backend. The backend can release the VMA lock.
Rust therefore does not access the VMA after dispatch.

Rust exits LRU state after the backend returns. It removes ``VM_FAULT_OOM``
from a droppable VMA result. For user faults, it exits memory-cgroup state and
synchronizes a peaceful OOM condition when the fault did not return OOM.
Accounting is the final policy step.

Focused KUnit
-------------

``CONFIG_PAGE_FAULT_CORE_KUNIT_TEST`` enables
``lib/tests/page_fault_core_kunit.c``. Native Rust runs four cases. Fallback
and C-only configurations run three cases. They cover:

* Injected architecture access failure returning ``VM_FAULT_SIGSEGV``.
* Injected backend failure returning ``VM_FAULT_SIGBUS`` and
  ``VM_FAULT_OOM``.
* Anonymous write and read faults.
* Repeated faults on an already populated PTE.
* Fault-accounting increase.
* User-copy fault entry.
* Droppable VMA OOM suppression.
* Shared shmem write and unshare faults across the page cache.
* Four concurrent workers performing write faults.

The shared page-cache test honors ``VM_FAULT_COMPLETED`` and
``VM_FAULT_RETRY`` lock ownership. It does not unlock the mmap lock after a
backend has released it.

Validation
----------

These configurations passed SMP1 and SMP4:

* Native Rust with four of four cases.
* Rust fallback with three of three cases.
* C-only with three of three cases.
* KASAN with lockdep and three of three cases.
* PREEMPT_RT with lockdep and ``PROVE_LOCKING`` with four of four cases.
* DEBUG_VFS with PREEMPT_RT and four of four cases.

Native ``rust/kernel.o`` defines ``handle_mm_fault()``, while native
``mm/memory.o`` leaves it undefined. Fallback and C-only ``mm/memory.o``
define it. Native ``Module.symvers`` contains one GPL-only export for the
symbol.

External GPL and non-GPL module probes distinguish the matching export from
the non-exported internal ``__handle_mm_fault()`` entry. Reverse disassembly
shows the Rust validation, access, memory-cgroup, dispatch, OOM, and accounting
sequence.

Risk and reopening conditions
-----------------------------

A wrong lock-ownership interpretation can corrupt mmap locking. A wrong
fault-flag transition can expose private memory through a shared mapping. A
wrong user memory-cgroup state transition can leave OOM state unbalanced. A
wrong hugetlb dispatch can use an incompatible fault backend.

Reopen this boundary if the fault flags, VMA lock protocol, memory-cgroup fault
state, OOM synchronization, hugetlb dispatch, architecture access check, or
fault-accounting contract changes.
