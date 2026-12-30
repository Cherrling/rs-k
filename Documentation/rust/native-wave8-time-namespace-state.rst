.. SPDX-License-Identifier: GPL-2.0

Wave 8 native time namespace state
==================================

Scope
-----

This package moves the time-namespace state machine in
``kernel/time/namespace.c`` into Rust. Rust directly defines all 12 production
entries and owns namespace conversion, sharing and clone publication, complete
allocation rollback, final reference release, fork and installation
transitions, proc-namespace callbacks, offset validation and publication,
freeze policy, and owner lookup.

C retains the randomized shared layouts, allocation and namespace-tree
primitives, reference and ucount accounting, task and nsproxy locking,
offset-lock and VDSO handoffs, clock reads, capability predicates, seq-file
display ABI, diagnostic and error-pointer construction, export metadata, and
the complete C fallback. No C public entry is a tail-call adapter around a
private Rust entry.

``CONFIG_RUST_TIME_NAMESPACE_STATE`` depends on ``RUST`` and ``TIME_NS`` and
defaults to enabled. ``CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST`` depends on
``KUNIT=y`` and ``TIME_NS``. Disabling either the package or ``TIME_NS`` keeps
the original C implementation available; a C-only configuration builds that
implementation with Rust disabled.

Production entries
------------------

Rust directly defines the following production entries in
``rust/kernel/time_namespace_state.rs``:

* ``do_timens_ktime_to_host()``
* ``copy_time_ns()``
* ``free_time_ns()``
* ``timens_on_fork()``
* ``proc_timens_show_offsets()``
* ``proc_timens_set_offset()``
* ``time_ns_init()``
* ``timens_get()``
* ``timens_for_children_get()``
* ``timens_put()``
* ``timens_install()``
* ``timens_owner()``

``time_ns_init()`` retains its original ``.init.text`` placement. The other
eleven entries use normal text. Every configured selected entry has exactly
one non-empty definition. ``do_timens_ktime_to_host()`` retains its GPL-only
external ABI through the unchanged C export site; the other eleven entries
are unexported. ``init_time_ns`` remains an independent GPL-only C data
export outside this package.

State transitions
-----------------

``do_timens_ktime_to_host()`` selects the monotonic or boottime offset for the
three supported clocks, converts that offset to absolute ktime, returns an
unknown clock value unchanged, clamps an already expired deadline to zero,
and saturates a negative subtraction to ``KTIME_MAX``.

``copy_time_ns()`` shares an existing namespace by incrementing one reference
when ``CLONE_NEWTIME`` is absent. With the flag present it acquires one time
namespace ucount, allocates an unpublished object, allocates the VDSO state,
initializes ``ns_common``, takes the owner user-namespace reference, copies
both offsets, clears the new namespace's freeze flag, and publishes the tree
entry only after every earlier stage succeeds. Failure of any stage unwinds
exactly what was published up to that point, including VDSO state, common
initialization, allocation, and ucount accounting.

``free_time_ns()`` performs the final release in the original order: remove
the namespace-tree entry, drop the ucount and owner user-namespace references,
free the common allocation, free VDSO state, and finally schedule RCU
reclamation. The reference decrement is a retained lockless primitive; Rust
decides whether the decrement was final and selects this exact release chain.

``timens_get()`` and ``timens_for_children_get()`` acquire the task lock,
observe the live nsproxy, add one namespace reference while the selected field
is still protected, unlock the task, and transfer the embedded ``ns_common``
header. ``timens_put()`` converts that header back to the namespace and
performs the same ordinary release decision. ``timens_owner()`` reads only the
immutable owner projection.

``timens_on_fork()`` compares current and pending-child namespace identity.
When they differ it increments the child reference, releases the displaced
current reference, publishes the child into the current field, and performs
the original task commit. The pending-child reference supplied by namespace
creation is retained, so no namespace is released before its successor is
referenced.

``timens_install()`` first checks single-threaded admission, then both the
new namespace owner's and credential owner's ``CAP_SYS_ADMIN`` authority. It
acquires and installs a reference for each proxy field before releasing the
corresponding old reference, preserving both live namespaces throughout the
replacement.

``proc_timens_show_offsets()`` follows the proc callback lifetime: lock the
task, reference the pending-child namespace, unlock, emit the monotonic and
boottime lines through the retained exact format helper, and release the
callback reference.

``proc_timens_set_offset()`` locks the task to acquire one pending-child
namespace reference, verifies ``CAP_SYS_TIME`` through the opened proc file,
and validates every requested clock, second range, nanosecond range, and
different-clock addition bound before publication. After validation it takes
the retained offset lock, rejects a frozen namespace, writes all validated
monotonic or boottime offsets with no error path after publication starts,
then unlocks and releases its callback reference. Invalid clocks, ranges, or
partially valid arrays publish nothing.

``time_ns_init()`` inserts the static initial namespace into the namespace
tree during single-threaded boot. It does not create a second initial
namespace object or change the C-owned initializer.

Ownership and concurrency
-------------------------

The task lock owns the nsproxy read and the selection of current versus
pending-child namespace. Rust adds the namespace reference before releasing
the task lock, retains the callback reference through task or proc use, and
releases it only after the corresponding publication or display operation.
The fork and installation transitions therefore preserve both old and new
namespace lifetimes during replacement.

The offset lock serializes offset publication with VDSO freeze publication.
Rust validates clock snapshots before taking the lock and reads only immutable
metadata outside it. After acquisition it reads the freeze flag, publishes
the copied offsets, and releases the lock before dropping the namespace
reference. The KCSAN SMP4 run exposed an initial implementation that copied
the mutable offsets while merely reading immutable owner metadata. The final
boundary splits that projection into metadata, offsets, and freeze accessors,
matching the original lock-free metadata read and locked/pub owner order.
No offset write or freeze read occurs outside the retained lock on the update
path.

The reference-update helper is retained because it is the namespace-wide
atomic owner. Rust selects success, displaced-reference release, final
release, rollback, and publication order; the helper never chooses a
transition or free policy. Namespace-tree publication occurs only after the
allocation and VDSO common state are complete, and rollback calls VDSO/core
freeing before RCU reclamation.

The KUnit fixture is task-owned and protected by local interrupts being
disabled. Mock projection and lock helpers consult only a registered owner;
all paths detach the fixture and restore saved interrupts through explicit
finish and KUnit cleanup actions. Failure controls reset serialized atomic
counts and arm one stage failure without leaking into Production, Fallback,
C-only, or the disabled role.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* The randomized ``time_namespace``, ``timens_offsets``,
  ``proc_timens_offset``, and embedded ``ns_common`` layouts. C owns field
  offsets, size and ABI visibility; Rust owns every selected transition.
* Namespace allocation, common initialization/free, namespace-tree
  insertion/removal, user and ucount references, VDSO allocation/free, and
  RCU reclamation. These cross allocator, reference-count, tree, and RCU
  lifetime contracts.
* Task-lock and task-nsproxy observation, nsproxy current/child field
  projection and publication, namespace reference update, and final
  container conversion. Rust owns lock-entry boundaries and transfer order;
  C retains the lock and object primitives.
* Monotonic and boottime clock reads, timespec-to-ktime conversion,
  single-threaded and namespace/file capability predicates, and task commit.
  These are retained scheduler, clock, and security boundaries.
* Offset mutex locking, seq-file display formatting, and kernel error-pointer
  construction. C owns the synchronization, display, and pointer ABI; Rust
  owns validation, ordering, and policy.
* The protected VDSO freeze write and the unchanged GPL-only export metadata.
  Rust invokes allocation/free and owns when the remaining lifecycle completes;
  the VDSO owner retains offset-freeze publication under the shared lock.
* The complete original C bodies, ``TIME_NS=n`` inverse, KUnit fixture state,
  and C-only implementation. No retained C entry delegates to Rust.

A retained helper never chooses a clock, validates an offset, selects a
namespace reference transition, orders fork or install publication, chooses
final release, or decides a rollback path.

Retained helpers
----------------

Direct Rust roles reference exactly 45 helpers with the
``rust_helper_time_namespace_state_`` prefix. Their declarations are in
``include/linux/time-namespace-state-rust.h`` and their definitions are in
``kernel/time/namespace.c``.

* Three project immutable metadata, offsets, and the freeze flag.
* Five preserve owner, ucount, monotonic, boottime, and freeze writes.
* Thirteen preserve allocation, common, namespace-tree, ucount, user,
  VDSO, and RCU lifecycle operations.
* Four preserve reference update, common conversion, and common projection.
* Seven preserve task locking, task nsproxy observation, nsproxy fields, and
  nsproxy publication.
* Seven preserve admission, capability, commit, and error-pointer operations.
* Six preserve clock reads, timespec conversion, offset locking, and display.

Four Native-only Rust atomic controls reset observations, arm one failure,
read the consumed-failure count, and read one entry-stage count. Eleven C
package controls provide task-owned fixture identity and callback projections
for KUnit. These test controls exist only with the KUnit option and are absent
from Production, Fallback without KUnit, C-only, and the disabled role. None
is exported.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all configured entries and reference exactly 45
helpers. Their C object defines the helpers and the unchanged export site but
no selected entry body.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled
and disable this package. They compile the complete original C implementation
with no package helper, direct Rust entry, or Rust control. C-only and
C-only-test disable Rust and compile the same original C implementation
directly. The package-enabled C additions are insertion-only around the
original guarded C region; the fallback bodies retain equal instruction counts
to their focused variants.

The ``TIME_NS=n`` role disables the time namespace configuration itself.
``CONFIG_RUST_TIME_NAMESPACE_STATE`` therefore resolves to ``n``, neither
namespace object is built, and every selected symbol is absent from the final
export table.

Focused and adjacent tests
--------------------------

The focused suite is ``time_namespace_state`` in
``lib/tests/test_time_namespace_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=time_namespace_state
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_translation_bounds
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_clone_rollback
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_release_order
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_install_and_proc_access
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_offset_validation
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_fork_commit_recovery
   kunit.filter_glob=time_namespace_state.time_namespace_state_test_concurrent_four_workers

The seven cases cover bounded ktime translation, clone sharing, rollback and
Ucount closure, final release order, real install and proc access, offset
validation and freeze behavior, failure injection and fork commit recovery,
and four workers on SMP4. SMP1 skips only the four-worker case. Fallback and
C-only focused roles execute the same suite against the original C bodies.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=time_namespace_state
   kunit.filter_glob=pid_namespace_state
   kunit.filter_glob=user_namespace_state
   kunit.filter_glob=nsproxy_lifecycle
   kunit.filter_glob=unshare_setns_state
   kunit.filter_glob=timerfd_state
   kunit.filter_glob=posix-timer-clock-state

Native and real PREEMPT_RT adjacent builds run all seven at SMP1 and SMP4.
Every focused case enters a selected production definition directly.

Validation
----------

The final source-aligned matrices passed:

* All 14 final ``LLVM=1 W=1`` build roles passed with zero compiler
  diagnostics: Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, real
  PREEMPT_RT with lockdep, Production, Fallback-test, C-only-test, KASAN-test,
  Native adjacent, RT adjacent, and the ``TIME_NS=n`` role.
* The final focused matrix started 18 kernels, selected 126 cases, passed
  117, skipped nine expected SMP1 concurrency cases, and failed none. All
  seven exact case selectors plus the suite selector passed serially.
* The final adjacent matrix started 28 kernels, selected 248 cases, passed
  246, skipped two expected SMP1 concurrency cases, and failed none.
* All 16 final startup-only SMP1/SMP4 boots passed and produced only the
  expected missing-root panic.
* The object, symbol, export, helper, and disassembly audit compared the
  isolated Stage C3 parent objects with all 14 roles. All 12 entries are
  direct Rust definitions in the seven direct roles; Fallback and C-only
  retain all 12 original C bodies; ``TIME_NS=n`` contains neither object.
  ``do_timens_ktime_to_host()`` is GPL-only, the other eleven entries are
  unexported, and no helper or test control is exported.
* The helper/adapter audit passed all 27 checks. Native removes all 12 C entry
  bodies and adds the direct Rust definitions plus exactly 45 helpers;
  Fallback and C-only retain equal entry instruction counts to their focused
  variants and no migration helper.
* All 60 external-module probes passed. The GPL-only public entry links only
  for GPL modules, the eleven internal entries and 45 helpers are inaccessible,
  test controls never export, and layout plus ordinary-API probes work for
  both license classes. The disabled role exposes none of the selected ABI.
* Strict-frame checks passed all 46 objects across all 14 trees at 2048 or
  4096 bytes and restored every configuration and object byte-for-byte.
* All seven negative gates rejected the wrong export class, helper count,
  helper prefix, missing Fallback C body, missing Native Rust definition,
  Fallback Rust leakage, and malformed record.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains a selected body or a
  tail-call adapter, if a helper chooses conversion, validation, reference
  transfer, publication order, rollback, or final release, or if C and Rust
  simultaneously own the same randomized namespace layout.
* Reopen the layout, allocation, namespace-tree, task/nsproxy, offset-lock,
  VDSO, clock, capability, display, error-pointer, or export rows if a valid
  caller requires a different layout, lock order, reference lifetime,
  publication rule, display ABI, or export class. Do not reopen frozen
  timekeeping, timer, scheduler, namespace, or Wave 7 state while addressing
  this package.
* Keep the KUnit fixture task-owned and IRQ-guarded. A wider fixture can let a
  real namespace callback or offset update consume fake test state while the
  live objects remain published.

Risk: A reference or rollback defect can leak or double-release a namespace,
ucount, user namespace, embedded common object, or VDSO page. A lock-order or
publication defect can install a namespace before both replacement references
exist, expose offsets before validation completes, freeze offsets while
updating them, or retain a stale pending-child reference. A layout or capability
defect can check authority against the wrong owner, access a randomized field
at the wrong offset, or turn an error pointer into success. A display or clock
defect can publish incorrect offsets or lose the bounded ktime conversion.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, allocation or RCU operation, lock, reference count, nsproxy or task
primitive, VDSO or offset freeze handoff, clock read, capability check,
display ABI, error encoding, or export contract without changing the public
ABI, lock and publication order, lifetime rules, rollback behavior, or export
class. The package exits only after all selected entries are direct Rust
definitions, C retains exactly 45 narrow helpers and no selected body,
complete Fallback and C-only implementations remain, and all build, focused,
failure, concurrency, adjacent, startup, strict-frame, object, disassembly,
external-module ABI, negative-gate, lint, documentation, and package checks
pass.
