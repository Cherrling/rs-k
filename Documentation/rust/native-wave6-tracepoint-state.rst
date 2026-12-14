.. SPDX-License-Identifier: GPL-2.0

Wave 6 tracepoint probe state
=============================

Scope
-----

This optional package moves tracepoint probe registration, unregistration,
priority ordering, and built-in tracepoint iteration to native Rust.

Rust directly defines five production entries:

* ``tracepoint_probe_register_prio_may_exist()``.
* ``tracepoint_probe_register_prio()``.
* ``tracepoint_probe_register()``.
* ``tracepoint_probe_unregister()``.
* ``for_each_kernel_tracepoint()``.

Rust owns duplicate detection, prioritized insertion, probe-array replacement,
allocation rollback, permanent stub degradation, static-key and static-call
publication order, RCU and SRCU transition snapshots, and built-in tracepoint
section traversal.

C retains tracepoint and probe layouts, the global mutex, allocation and RCU
release primitives, static-key and static-call operations, extension
callbacks, linker-section access, and the complete fallback.

Entry audit
-----------

The four registration entries are real out-of-line production interfaces.
Trace events, BPF links, fprobe users, and kernel modules call them. All four
remain GPL exports.

``tracepoint_probe_register_prio_may_exist()`` accepts a possible duplicate
without issuing the duplicate warning. ``tracepoint_probe_register_prio()``
warns for non-allocation registration failures. The non-priority entry selects
``TRACEPOINT_DEFAULT_PRIO``.

``tracepoint_probe_unregister()`` removes one matching callback. It also
supports a NULL callback request that clears the complete probe array, which
is used by tracing teardown paths.

``for_each_kernel_tracepoint()`` is a real GPL-exported iterator. Rust walks
the built-in tracepoint pointer section and invokes the supplied callback for
each entry.

Module tracepoint traversal and the module notifier remain in C. They use a
different module-list lock and callback ABI. The existing iteration primitive
that those paths share remains available in C.

Transition ownership
--------------------

Every registration and removal runs while C holds ``tracepoints_mutex``.
Rust builds a complete replacement array before publication.

.. list-table::
   :widths: 18 25 57
   :header-rows: 1

   * - Callback count
     - Publication order
     - Synchronization decision
   * - Zero to one
     - Static call, RCU pointer, static key
     - Synchronize the previous one-zero-one transition first.
   * - One to two
     - Static call, RCU pointer
     - Record an N-to-two-to-one transition when the first data changes.
   * - Two or more
     - RCU pointer
     - Record an N-to-two-to-one transition when the first data changes.
   * - Many to one
     - RCU pointer, N-to-two-to-one sync, static call
     - Publish before the callback target changes.
   * - One to zero
     - Extension unregister, static key, static call, NULL pointer
     - Start a one-zero-one transition snapshot.

The N-to-two-to-one snapshot prevents a static call from combining a new
callback with stale first-probe data. The one-zero-one snapshot prevents a
new static callback from observing old data after a full disable and enable.

A registration extension callback runs before allocation. A registration
failure calls its unregister callback when the extension did not become
enabled.

Removal normally allocates a smaller callback array. If that allocation fails,
Rust replaces the selected callback with the permanent no-op stub. The
unregister operation succeeds and the published array remains valid.

Ordering and duplicate rules
----------------------------

Higher numeric priorities run first. A new callback with the same priority is
inserted after existing callbacks with that priority. Stub entries are ignored
during insertion and removed during later array compaction.

Duplicate detection uses both the callback address and data pointer. Stub
entries do not count as live duplicates. A removed callback can be registered
again even when its old slot is still a permanent stub.

Null tracepoint pointers and null callback registration return ``-EINVAL``.
Removal from an empty tracepoint returns ``-ENOENT``.

Retained boundary
-----------------

``rust/kernel/tracepoint_state.rs`` defines the production state machine.
``include/linux/tracepoint-state-rust.h`` publishes its helper and test ABI.

Twenty-two helpers expose:

* One global mutex acquire and one release.
* Extension admission, registration, unregister, and rollback.
* Protected probe-pointer read and release publication.
* Probe-array allocation and deferred release.
* Permanent stub access and atomic stub replacement.
* Static-call target update and static-key enable or disable.
* RCU and SRCU transition snapshot start and synchronization.
* One invariant warning site.
* Built-in section begin, end, and pointer dereference.

The helpers do not select a priority position, detect a duplicate, choose a
replacement layout, decide rollback, choose a static-call callback count, or
forward a selected production entry to C.

Failure behavior
----------------

A registration allocation failure returns ``-ENOMEM`` and leaves the previous
callback array and static key unchanged. It also rolls back an extension
registration performed for that attempt.

A removal allocation failure returns success after permanent stub substitution.
No stale callback remains reachable. A later registration can replace the stub
with a fresh callback array.

Validation gate
---------------

``CONFIG_TRACEPOINT_STATE_KUNIT_TEST`` registers the ``tracepoint-state``
suite.

The suite has nine cases:

1. Default-priority registration, duplicate rejection, and last-probe disable.
2. Stable ordering across four priorities and equal-priority insertion.
3. Real static-call execution through a test tracepoint.
4. Extension registration and last-probe unregistration.
5. Extension rollback after registration allocation failure.
6. Registration and removal allocation failure injection.
7. Null and unmatched error paths.
8. Built-in tracepoint iteration.
9. Four independent concurrent registration workers.

SMP1 runs eight cases and skips the four-worker case. SMP4 runs all nine.

Native, KASAN Native, KCSAN, and PREEMPT_RT passed the focused suite at SMP1
and SMP4. Two additional KCSAN rounds passed both CPU counts. The 12 final
boots passed 102 cases with six expected SMP1 concurrency skips.

All seven test configurations passed the ``kprobes_test`` adjacent suite at
SMP1 and SMP4. The 14 boots passed 98 cases with no failures or skips.

The package matrix uses Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production configurations with ``LLVM=1 W=1``.
All eight builds passed.

Native Rust defines all five selected entries in ``rust/kernel.o``. Native
``kernel/tracepoint.o`` defines none of them and retains exactly 22 named
helpers. Fallback and C-only retain all five C definitions.

All five entries remain ``EXPORT_SYMBOL_GPL``. A GPL external-module probe
linked against all five exports in Native and Fallback configurations.
Production SMP1 and SMP4 reached only the expected missing-root panic.

Risks
-----

The ordering risk is a callback at the wrong priority. The duplicate risk is a
callback and data pair registered twice. The publication risk is a static call
or RCU pointer that exposes an incomplete array. The transition risk is stale
data after a many-to-one or one-zero-one sequence.

The cleanup risk is an unbalanced extension callback, an unregistered callback
left reachable after allocation failure, or an array released before its RCU
or SRCU grace period. The iterator risk is a missed or duplicated built-in
tracepoint.

The exit condition is one Native definition for every selected entry, a
complete C fallback, exact ordering and transition behavior, balanced
extension and callback lifetime, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and Production boot matrix.
