.. SPDX-License-Identifier: GPL-2.0

Wave 7 native OOM killer state
==============================

Scope
-----

This package closes the native OOM victim selection, exclusion, killer
lifecycle, notification, page-fault cleanup, reaping, and process-mrelease
boundary.
``CONFIG_RUST_OOM_KILL_STATE`` selects direct Rust definitions after
``CONFIG_RUST_NUMA_MEMPOLICY_STATE`` and ``CONFIG_MMU`` are enabled.

Rust directly defines eleven production entries:

* ``find_lock_task_mm()``
* ``oom_badness()``
* ``exit_oom_victim()``
* ``oom_killer_enable()``
* ``oom_killer_disable()``
* ``register_oom_notifier()``
* ``unregister_oom_notifier()``
* ``out_of_memory()``
* ``pagefault_out_of_memory()``
* ``__x64_sys_process_mrelease()``
* ``__ia32_sys_process_mrelease()`` when ``CONFIG_IA32_EMULATION`` is
  enabled

All eight required build configurations enable IA32 emulation and therefore
define all eleven entries. Disabling ``CONFIG_RUST_OOM_KILL_STATE`` restores
the complete C implementations. C-only builds disable all Rust options.

Rust ownership
--------------

``rust/kernel/oom_kill_state.rs`` defines the production entries with their
original signatures. Rust owns the killer-disabled lifecycle, OOM notifier
call ownership, allocation-constraint classification, badness calculation,
candidate iteration and exclusion, selected-victim reference publication,
process-wide SIGKILL ordering, memory-reserve admission, memory-cgroup group
kill ordering, panic selection, the page-fault OOM path, the OOM reaper
worker and timer state, reaper retry and terminal failure classification,
and process-mrelease admission, error recovery, and release order.

C retains task, process, MM, VMA, OOM-control, timer, and notifier layout.
C also retains task, mmap, OOM, and reaper-list locks, task and MM
references, RCU traversal, process and thread iteration, process-memory
sharing queries, mm flags, page and swap accounting, Maple Tree VMA
iteration, page-table reaping, memory-cgroup scanning and callbacks, node
and cpuset queries, freezer and signal operations, timers, pidfd lookup,
diagnostics, notifier-chain calls, and syscall metadata.

``rust_oom_reaper()``, ``rust_oom_wake_reaper()``,
``rust_oom_evaluate_task()``, and ``rust_oom_kill_memcg_member()`` are
private Rust callbacks. The retained C ``oom_init()`` starts the Rust reaper
worker, the timer helper installs the Rust wake callback, and retained C
memory-cgroup and process iteration passes the other two callbacks. These
callbacks are not counted production entries and remain unexported.

``register_oom_notifier()`` and ``unregister_oom_notifier()`` retain their
``EXPORT_SYMBOL_GPL`` class. The other nine production entries preserve
their original unexported class. Rust suppresses automatic exports for all
entry and callback symbols and leaves the existing C GPL metadata in every
build class.

The native syscall boundary defines the architecture register-frame entries
directly. Retained C keeps the syscall trace metadata and error-injection
whitelists because those declarations use C section and annotation macros.
The native package depends on ``CONFIG_MMU``, so no non-MMU substitute entry
is retained.

Retained C boundary
-------------------

The C boundary contains 129 helpers in
``include/linux/oom-kill-state-rust.h``. The helper prefix is
``rust_helper_oom_``. Every helper is enabled only with
``CONFIG_RUST_OOM_KILL_STATE`` and provides one layout operation, query,
reference operation, lock operation, callback ABI, accounting operation,
diagnostic, or architecture primitive.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, process, MM, and VMA state
     - C task, signal, MM, VMA, and process-list layout and operations
     - Current task, process and thread lists, task locks, MM references and
       flags, page and swap counters, VMA flags and anonymity, mmap read
       locks, Maple Tree traversal, and page-table reaping use retained
       ownership. Rust owns candidate scoring, exclusion, termination order,
       and reaper policy.
     - badness, victim selection, reaping, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - OOM-control and allocation-domain state
     - C OOM-control layout, node and cpuset queries, and global page counts
     - Constraint selection reads retained control fields, total RAM, swap,
       memory-node masks, present-node pages, cpuset limits, GFP flags, zone
       indices, and memory-cgroup limits. Rust owns the classification,
       total-page selection, and publication order.
     - constraint policy, failure injection, KCSAN, and disassembly.
   * - Victim lifecycle and synchronization
     - C victim count, wait queue, OOM mutex, killer flag, sysctl state, and
       task flags
     - The global killer flag, serialization lock, victim count, wait queue,
       panic sysctls, TIF_MEMDIE, OOM signal binding, freezer state, and
       notifications use retained synchronization and global layout. Rust
       owns admission, ordering, rollback, and release.
     - lifecycle entries, rollback, SMP4 workers, PREEMPT_RT lockdep, and
       KCSAN.
   * - Memory-cgroup and notifier callbacks
     - C notifier chain, memory-cgroup scan, group selection, accounting,
       and callback ABI
     - Notifier-chain operations, memory-cgroup task scans, OOM-group
       lookup, events, limits, diagnostics, scans, and release use retained
       callback and reference ownership. Rust owns notifier forwarding,
       global and group kill order, and reference release.
     - notifier entries, memcg policy, KASAN Native, and external-module ABI.
   * - OOM reaper and timer state
     - C reaper wait queue, list lock, task list links, timer storage, and
       scheduling operations
     - Reaper-list publishing, timer setup and expiration, queue wakeups,
       idle retry scheduling, tracing, and diagnostic output use retained
       synchronization and task storage. Rust owns the worker loop, queue
       transition, retry count, terminal decision, skip publication, and
       release.
     - reaper policy, rollback, SMP1 and SMP4, KASAN Native, and
       disassembly.
   * - Syscall, pidfd, and diagnostic boundary
     - C syscall metadata, pidfd lookup, logging, ratelimit state, panic, and
       panic formatting
     - Syscall register frames, pidfd-to-task lookup, task and MM diagnostics,
       ratelimit state, fatal logs, and panic primitives use retained
       architecture and diagnostic ownership. Rust owns argument handling,
       task selection, error results, and release order.
     - syscall failure matrix, page-fault cleanup, Production disassembly,
       and missing-root startup.
   * - Direct symbols and configuration ownership
     - Rust entry module with C Kconfig, declarations, metadata, and
       fallback implementations
     - Rust directly defines all eleven entries. C retains complete fallback
       and C-only implementations and 129 helpers. Two GPL exports and nine
       unexported entries remain unchanged.
     - eight builds, object and helper audits, three disassemblies, export
       checks, and external-module probes.

Risk: A selection defect can kill an unkillable task, ignore a cpuset or
mempolicy restriction, score the wrong amount of memory, or release the
wrong candidate reference. A kill-order defect can grant reserves before
SIGKILL, skip a process sharing the victim MM, release the MM too early, or
leave a victim count unbalanced. A lifecycle defect can disable OOM too
early, fail to roll back a timeout, miss a notifier result, or panic for an
excluded sysrq case. A reaper defect can queue twice, leak a task reference,
sleep after the terminal retry, omit a failed-reap report, or mark an MM
before publishing the queue state. A syscall defect can return the wrong
error, acquire an MM without releasing it, or reap without the required
mmap-lock protection. An injected failure can reach a null fixture or retain
the OOM mutex.

Exit condition: Remove a row when Rust can own its layout or primitive
without an opaque projection or unguarded shared access. This package exits
only when Native and Production directly define all eleven entries, the 129
helpers are the complete new C boundary, the GPL and unexported classes
remain unchanged, Fallback and C-only retain complete implementations, and
all focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
documentation, and Production-boot gates pass.

Ordering and invariants
-----------------------

1. A disabled killer returns false from ``out_of_memory()`` before notifier
   or victim state is read.
2. Global OOM calls retained notifier callbacks only for a non-memory-cgroup
   request. A positive freed count returns true except for a sysrq order.
3. The current task is selected directly when it is already exiting and its
   address space is still reapable. Rust marks the victim and queues the
   reaper before returning true.
4. A non-memory-cgroup allocation without ``__GFP_FS`` returns true without
   selecting a victim because OOM cannot compensate for IO-less reclaim.
5. Constraint classification uses the memory-cgroup limit when present.
   Otherwise it starts with total RAM plus swap, then applies nodemask or
   cpuset limits only when the retained allocation domain is restricted.
6. Panic selection honors a disabled sysctl, the system-wide constraint
   rule, compulsory mode, and sysrq exclusion before dumping and panicking.
7. Allocating-task selection preserves the original short circuit across
   non-memory-cgroup status, sysctl, current MM, unkillable state, cpuset or
   mempolicy eligibility, and the minimum score adjustment.
8. Victim selection rejects unkillable tasks and tasks outside the cpuset
   domain. An existing non-skipped OOM victim aborts the scan with the
   sentinel pointer. An OOM-origin task receives maximum points.
9. Badness rejects unkillable or MM-less tasks, minimum-score, skipped, and
   vfork tasks, calculates page accounting under the task lock, releases
   the task lock, and then applies the normalized score adjustment.
10. A selected victim replaces the previous selected reference only after
    the new task reference is acquired. The scan keeps the highest score
    and releases an older reference before aborting.
11. Process termination locks the selected task and takes the existing-free
    path before diagnostics. The normal path records the kill, sends
    SIGKILL before granting reserves, marks the victim, records the killing
    diagnostic, and releases the task lock before scanning other processes.
12. Every user process sharing the victim MM receives SIGKILL. A global-init
    process disables reaping, sets ``MMF_OOM_SKIP``, and records the pin.
    A thread using the MM does not receive access to reserves.
13. Reaping queues only once through ``MMF_OOM_REAP_QUEUED``, takes a task
    reference before installing the timer, and leaves that reference until
    the wake callback consumes it or the reaper finishes.
14. Queue wakeup drops the reference for an MM already marked skipped.
    Otherwise it publishes the victim at the head of the reaper list under
    the retained interrupt-safe lock before waking the worker.
15. The reaper worker removes one queued victim under the retained lock,
    attempts to take the mmap read lock, skips a marked MM, and walks VMAs
    in reverse. Eligible anonymous or private VMAs are reaped; huge-page and
    PFN-mapped VMAs are excluded.
16. Ten failed attempts each retain the original idle delay. The terminal
    eleventh count does not attempt reaping or sleep again. Rust records a
    failed-reap diagnostic only when the terminal count is not hidden by
    ``MMF_OOM_SKIP``, then clears the list link, marks the MM skipped, and
    drops the queued task reference.
17. Killer disable acquires the retained killable OOM mutex, publishes the
    disabled state, releases the mutex, and waits for the victim count to
    reach zero. A zero or negative wait result restores the enabled state
    and emits the enable diagnostic before returning false.
18. Process mrelease rejects nonzero flags and pidfd lookup errors, locks and
    selects a thread with an MM, takes an MM reference, and accepts only a
    dying address space unless the MM is already skipped. A killable mmap
    lock error returns ``-EINTR``. A reap failure returns ``-EAGAIN``.
    Every acquired task and MM reference is released before return.
19. The page-fault OOM path first synchronizes memory-cgroup OOM handling,
    then returns for a pending fatal signal, and only then updates the
    rate-limited diagnostic.
20. Injected entry failures return before retained state is read or locked.
    Progress failures record rollback before the core transition. The
    killable OOM mutex and RCU read side are released on every injected
    failure if they were acquired.
21. Concurrent bypass applies only to the four named KUnit worker threads,
    so unrelated allocations cannot observe a synthetic null control or
    task fixture.

Testing
-------

``CONFIG_OOM_KILL_STATE_KUNIT_TEST`` registers the ``oom-kill-state`` suite.
It contains four cases:

1. Unkillable, score-discard, signal-free, sysrq, filesystem, panic,
   allocating-task, VMA-reap, retry-terminal, and constraint-classification
   policy, plus retained state checks.
2. An entry failure for each of the eleven production entries. Every call
   returns ``-EIO``, records exactly one failed entry, publishes no complete
   stage, and leaves no retained test state.
3. A progress failure for each entry followed by a retry through the same
   entry. Every failure records one rollback, and every retry completes
   without dereferencing the null fixture or retaining the OOM mutex.
4. Four concurrent workers, eight iterations per worker, and exact entry and
   completion counts. The bypass is restricted to threads named with the
   ``oom-kill-test-`` prefix.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4. The eight starts select 32 cases.
All 32 pass with no failure, skip, or diagnostic report.

The Native SMP4 adjacent matrix selects 23 built suites covering reclaim,
compaction, memory locking, NUMA memory policy, MM lifetime, teardown,
mapping, VMA, maple and xarray, page tables, GUP, process-VM access, and VMA
unmapping. The 23 starts select 116 cases. All 115 runnable cases pass, and
the configured huge-page walk case skips because this image does not
preallocate the required huge page. No final case fails.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
SMP4 starts reach only the expected missing-root-filesystem panic. KUnit
stays disabled in those images. The focused, adjacent, and diagnostic final
logs contain no unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, lock dependency complaint, or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds. KASAN and KASAN Native
build with ``KCFLAGS=-Wframe-larger-than=4096`` and add no package compiler
warning.

The object audit reports all eleven production entries only in Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects. Their C objects
retain 129 matching helpers and zero production-entry definitions. Fallback,
KASAN, and C-only objects retain all eleven C production definitions, zero
package helpers, and no Rust production entry.

All eight images preserve the original export classes. Only
``register_oom_notifier()`` and ``unregister_oom_notifier()`` remain
``EXPORT_SYMBOL_GPL``. ``find_lock_task_mm()``, ``oom_badness()``,
``exit_oom_victim()``, ``oom_killer_enable()``, ``oom_killer_disable()``,
``out_of_memory()``, ``pagefault_out_of_memory()``,
``__x64_sys_process_mrelease()``, and
``__ia32_sys_process_mrelease()`` remain unexported. Rust generates no
automatic export for an entry or private callback.

An external GPL module resolves only the two notifier exports in Native and
Production builds. A second external GPL module references the other nine
entries in both builds. Modpost reports exactly those nine symbols
undefined. The temporary probe directory is removed after the evidence logs
are written.

Disassembly is nonempty for every entry. The Native instruction counts for
the eleven entries in entry-list order are 107, 83, 82, 76, 108, 78, 78,
424, 81, 79, and 80. Native counts include KUnit failure-injection hooks.
Production counts are 36, 2, 17, 8, 32, 3, 3, 345, 16, 4, and 5. Fallback
counts are 40, 126, 18, 7, 105, 6, 6, 470, 21, 4, and 5.

Scoped Rustfmt, Native and Production Clippy, Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, and ``git diff --check`` pass.
