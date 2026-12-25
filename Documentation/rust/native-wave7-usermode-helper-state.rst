.. SPDX-License-Identifier: GPL-2.0

Wave 7 native usermode-helper state
===================================

Scope
-----

This optional package moves usermode-helper request setup, execution, thread
and work dispatch, completion ownership, running-helper accounting,
disable-depth publication and rollback, read-lock waiting, and capability
policy into native Rust.

``CONFIG_RUST_USERMODE_HELPER_STATE`` depends on ``RUST`` and is enabled by
default. Disabling it restores complete C implementations. C-only builds
disable Rust and retain those implementations.

Rust directly defines these sixteen production entries:

* The GPL-exported read-lock entries
  ``usermodehelper_read_trylock()``,
  ``usermodehelper_read_lock_wait()``, and
  ``usermodehelper_read_unlock()``.
* The ordinary-exported request entries
  ``call_usermodehelper_setup()``, ``call_usermodehelper_exec()``, and
  ``call_usermodehelper()``.
* The unexported state entries
  ``__usermodehelper_set_disable_depth()``,
  ``__usermodehelper_disable()``, ``helper_lock()``, ``helper_unlock()``,
  ``call_usermodehelper_freeinfo()``, ``umh_complete()``,
  ``call_usermodehelper_exec_async()``,
  ``call_usermodehelper_exec_sync()``, and
  ``call_usermodehelper_exec_work()``.
* The unexported ``proc_cap_handler()`` sysctl callback when ``SYSCTL`` is
  enabled.

The three ordinary exports and three GPL-only exports keep their exact class.
All ten internal entries remain unexported.

``init_umh_sysctls()`` remains a retained early-initcall registration
adapter. It only registers the table whose capability handler is defined
directly by Rust. The compiler cannot emit the ``__initcall`` linker section
from a direct Rust function.

Ownership
---------

Rust owns setup field order and static-path selection, path validation, empty
path admission, running-helper admission and final release, disable-depth
publication, timeout rollback, read-lock retry and timeout retention,
wait-mode selection, completion-pointer ownership, killable-wait recovery,
work dispatch, synchronous process waiting, asynchronous credential, signal,
init-callback, initramfs, and exec order, job exit and final request cleanup,
and monotonic capability-mask intersection.

C retains shared request, credential, workqueue, completion, rwsem,
waitqueue, and sysctl layouts. C also retains allocation and cleanup callback
ABI, workqueue queueing and container projection, user-mode-thread and
kernel-wait primitives, signal-action and current-task operations, credential
preparation, commit, abort, and capability intersection, initramfs wait,
``kernel_execve()``, job exit, rwsem, waitqueue, scheduler, freezer, timeout,
atomic, completion, memory-barrier, and exchange primitives, sysctl numeric
parsing and capability checks, static-helper configuration, diagnostics, and
complete fallback bodies.

Call composition
----------------

``usermodehelper_read_trylock()`` acquires the read lock, prepares an
interruptible wait entry, and keeps the lock only when helpers are enabled.
Permanent ``UMH_DISABLED`` releases the lock and returns ``-EAGAIN``.
``UMH_FREEZING`` releases the lock before scheduling, tries to freeze after a
wakeup, and reacquires it before rechecking the depth.

``usermodehelper_read_lock_wait()`` rejects a negative timeout, retains the
remaining timeout across uninterruptible wait cycles, and returns while
holding the read lock only when enabled. A zero timeout returns without
holding that lock. ``usermodehelper_read_unlock()`` releases exactly that
reader ownership.

``__usermodehelper_set_disable_depth()`` publishes and wakes under the write
side of the retained rwsem. ``__usermodehelper_disable()`` rejects zero,
publishes a non-enabled depth, waits for the running-helper count to reach
zero, and restores ``UMH_ENABLED`` with ``-EAGAIN`` when the wait times out.

``helper_lock()`` increments the running count and orders the increment before
admission. ``helper_unlock()`` decrements once and wakes the disable waiter
only when that release reaches zero.

``call_usermodehelper_setup()`` allocates one request, installs the retained
work callback, selects the configured static helper path when present, and
records argv, envp, cleanup, init, and data before returning it.

``call_usermodehelper_exec()`` rejects and frees a null path, acquires one
running-helper slot, rejects disabled helpers with ``-EBUSY``, and treats an
empty non-null static path as a freed successful no-op. For a queued request,
it installs either the stack completion or NULL, records the wait mode, and
queues the retained work item. ``UMH_NO_WAIT`` transfers final request
ownership to the completing worker or thread. Other modes wait for the
completion and consume the request only on the ownership path that observes
the final completion pointer. A killable wait that races with completion
uses the retained exchange to decide whether it returns the interrupted
result or falls through to an uninterruptible wait.

``call_usermodehelper_exec_work()`` projects the work pointer to its request.
``UMH_WAIT_PROC`` enters the synchronous waiter; other modes create a
``CLONE_PARENT | SIGCHLD`` user-mode thread and complete the request when
thread creation fails.

``call_usermodehelper_exec_sync()`` installs the default SIGCHLD action,
creates one user-mode thread, records either its failure or the waited exit
value, restores the ignored kernel action, and completes the request.

``call_usermodehelper_exec_async()`` flushes signal handlers, restores the
default umask and nice value, prepares kernel credentials, applies the
serialized capability masks, invokes the optional init callback, aborts the
new credentials on that callback's failure, commits credentials on success,
waits for initramfs, executes the request, records its result, and either
completes ``UMH_NO_WAIT`` and other non-process waits or exits a failed job.
Synchronous process waits complete only after ``kernel_wait()`` records the
result.

``call_usermodehelper_freeinfo()`` invokes the retained cleanup callback and
frees the request. ``umh_complete()`` exchanges the completion pointer; a
non-null pointer receives completion while NULL transfers final cleanup to
that caller.

``call_usermodehelper()`` selects ``GFP_ATOMIC`` for no-wait requests and
``GFP_KERNEL`` otherwise, maps setup failure to ``-ENOMEM``, and executes the
allocated request.

``proc_cap_handler()`` requires both capability checks for writes, converts
the global mask to the legacy two-word representation under the retained
lock, parses the requested read or write through the retained sysctl helper,
and intersects only new bits into the stored mask. It cannot add capability
bits.

Retained helpers
----------------

The package adds exactly 58 unexported helpers with the
``rust_helper_umh_`` prefix in ``kernel/umh.c``. The shared header is
``include/linux/usermode-helper-state-rust.h``.

The helpers expose request field access, request allocation and release,
work initialization, queueing, and container projection, task creation and
wait, signal setup, current-task and credential operations, init and cleanup
callbacks, initramfs and exec operations, rwsem, waitqueue, scheduler,
freezer, timeout, completion, atomic, memory-barrier, exchange, and wakeup
primitives, static-path selection, path-state classification, capability
storage and intersection, sysctl data projection and parsing, and the
capability check.

No helper chooses request setup order, path admission, wait mode, completion
ownership, killable recovery, disable rollback, read-lock retry, helper-count
release, credential and exec order, or capability-intersection policy. The
C ``init_umh_sysctls()`` registration adapter and the KUnit-only C bridge
retain their early-initcall and observation boundaries.

All five Rust direct classes retain the 58 helpers in their C objects.
Fallback, non-direct KASAN, and C-only retain none. The helpers remain
unexported.

Failure behavior
----------------

Rust exposes sixteen production-entry failure gates. Each gate stops the
entry before its owned action. Thus a failed read unlock leaves the acquired
reader recoverable, a failed disable publication leaves the old depth
unchanged, a failed helper increment leaves the running count unchanged, a
failed completion leaves the pointer and completion live, and failed setup,
execution, or thread entries return before consuming their request.

Two additional rollback gates cover request allocation and workqueue
admission. The request-allocation failure returns ``-ENOMEM`` without a live
request. Workqueue-admission failure clears the installed completion pointer,
invokes final cleanup once, and releases the acquired helper slot.

The focused failure-entry case invokes all sixteen entry gates and verifies
their controlled recovery. The rollback case forces both additional gates
and verifies exact cleanup, running-count balance, path errors, disable
rejection, init failure, and empty-path recovery.

KUnit isolation
---------------

``CONFIG_USERMODE_HELPER_STATE_KUNIT_TEST`` registers the
``usermode-helper-state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=usermode-helper-state

The eight original cases run with Rust:

1. Setup field ownership and combined public execution.
2. Null, empty, disabled, and wait-mode validation.
3. Work dispatch, asynchronous completion, process wait, and final cleanup.
4. Disable publication, running-helper timeout rollback, read-lock retry, and
   freezer wakeup.
5. Init-callback failure, exec failure, sysctl capability policy, and
   monotonic intersection.
6. Four workers executing 64 coordinated request cycles each.
7. All sixteen production-entry failure gates.
8. Request-allocation and workqueue-admission rollback gates.

The six behavior cases above also run with the complete C implementation.
The focused object is ``lib/tests/usermode_helper_state_kunit.o``. Four Rust
controls use the ``rust_usermode_helper_state_test_`` prefix. They exist only
in Rust direct builds with the focused test option.

One unexported KUnit-only C bridge,
``usermode_helper_state_test_bridge()``, observes and resets retained state,
invokes isolated work and lifecycle actions, and calls the capability
handler. It exists only with the focused test option.

The slow concurrency case runs at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all
sixteen entries. Their C objects define no package helper. C-only has no Rust
migration object. Fallback and non-direct KASAN Rust objects define no package
entry, helper, Rust test control, or KUnit bridge.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies, disable the package
Rust definition, and use the same KUnit-only bridge.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=firmware_load_state
   kunit.filter_glob=device_uevent_state
   kunit.filter_glob=kthread_lifecycle_state
   kunit.filter_glob=signal_control_state

Export and external-module ABI
------------------------------

``usermodehelper_read_trylock()``,
``usermodehelper_read_lock_wait()``, and
``usermodehelper_read_unlock()`` remain GPL-only.
``call_usermodehelper_setup()``, ``call_usermodehelper_exec()``, and
``call_usermodehelper()`` remain ordinary exports.

The ten internal entries, all 58 helpers, four Rust controls, and the
KUnit-only bridge remain unexported and do not appear in a formal
``vmlinux.symvers``.

External-module probes cover Native, Fallback, and Production. GPL and
proprietary modules resolve the three ordinary entries. GPL modules resolve
the three GPL-only entries; proprietary modules fail that resolution. Both
license classes fail for every internal entry, helper, control, and bridge.

Risk
----

A disable-depth defect can publish without the write lock, admit helpers
after disable, skip the write-side wakeup, or fail to restore enabled state
after timeout. A read-lock defect can retain the wrong reader count, spin on
permanent disable, lose the remaining timeout, skip the freezer point, or
return while holding the wrong rwsem side.

A completion or wait defect can free a live request twice, leave it
unreleased, consume a completion after an interrupt, hang killable recovery,
wake a waiter without carrying the final result, or release helper
accounting before the queue handoff.

A setup or dispatch defect can publish fields in the wrong order, mis-handle
the static helper path, lose a cleanup callback, dispatch on the wrong wait
mode, reparent a child incorrectly, or invert the SIGCHLD restore.

A credential or exec defect can change capabilities before lock ordering,
commit after init failure, omit abort, miss initramfs ordering, skip signal or
umask reset, or record a failed exit as a successful process wait.

A sysctl defect can bypass either capability check, add capability bits,
mix the two legacy words, drop serialization, or return success before
parsing fails.

An isolation or boundary defect can change an export class, expose a helper
or control, leave a Rust definition enabled during Fallback, omit a complete
C body, add an undeclared helper prefix, or move owned policy into C.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all sixteen entries, their C
objects retain exactly 58 helpers, the six public export classes remain
unchanged, Fallback and C-only retain all sixteen complete C bodies, every
internal symbol remains unexported, and the build, focused, fallback,
adjacent, failure, startup, frame, disassembly, external-module, lint,
documentation, and package gates pass.

Validation
----------

Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics. The
four Rust KUnit classes pass eight cases at SMP4 and seven cases plus one
expected skip at SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test
pass six cases at SMP4 and five cases plus one expected skip at SMP1. The
14 focused runs select 100 cases, pass 93, and skip the seven expected SMP1
concurrency cases.

Four adjacent suites pass 43 cases on Native SMP4. All 16 formal startup
checks reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds, and every rebuilt object
matches its default-frame object byte for byte.

The formal object audit confirms 128 production-entry instances with 6286
instructions, 290 helper instances with 2804 instructions, 16 isolated Rust
control instances with 181 instructions, and four KUnit-only C bridge
instances with 795 instructions. Every formal ``vmlinux.symvers`` contains
exactly three ordinary and three GPL-only package entries and no internal
entry, helper, control, or bridge.

Thirty-six external-module probes across Native, Fallback, and Production
confirm that GPL and proprietary ordinary-entry modules link, GPL-only
entries link only for GPL modules, and both license classes are rejected for
all ten internal entries, 58 helpers, four controls, and the bridge.

Scoped Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, ``git diff --check``,
commit-email checkpatch, and seven negative package gates pass.
