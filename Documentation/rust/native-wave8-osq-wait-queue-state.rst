.. SPDX-License-Identifier: GPL-2.0

Wave 8 native optimistic-spin queue state
==========================================

Scope
-----

This Stage B2 package moves the native optimistic-spin queue state machine
from C into Rust. Rust owns per-CPU node initialization, tail publication,
predecessor linking, local wait outcomes, cancellation and rollback,
successor stabilization, unlock selection, final handoff, and release.

The accepted boundary is the closed pair of production entries
``osq_lock()`` and ``osq_unlock()``. Header inline ``osq_lock_init()`` and
``osq_is_locked()`` only initialize or observe the shared tail. The mutex and
rwsem callers own their sleeping-lock owner-state policies and call OSQ only
while preemption is disabled. Neither the inline helpers nor a caller can
represent the complete one-spinner queue lifecycle, so they remain C
contracts rather than separate package entries.

``CONFIG_RUST_OSQ_WAIT_QUEUE_STATE`` depends on ``RUST``, ``SMP``, and
``LOCK_SPIN_ON_OWNER`` and defaults to enabled. Disabling it restores the
complete original C implementation. A C-only build disables Rust and retains
the same complete C bodies without a Rust migration object.

Production entries
------------------

Rust directly defines the production ``osq_lock()`` and ``osq_unlock()``
entries in ``rust/kernel/osq_lock_state.rs``:

* The acquisition entry initializes the current CPU's private node, exchanges
  the encoded CPU into the shared tail, and immediately takes the
  uncontended ownership path when the old tail is zero.
* For a contended queue, it decodes and publishes the predecessor, orders the
  initialized node and predecessor write before linking the successor, and
  waits for a direct handoff or a cancellation condition.
* Cancellation stabilizes and removes the predecessor link in Step A, waits
  for a stable successor or moves the tail back to the predecessor in Step B,
  and splices predecessor to successor in Step C. A racing handoff returns
  acquisition instead of cancellation.
* The release entry first removes a sole queue tail through a release
  compare-exchange. It then transfers ownership to an observed successor or
  waits for a stable successor, moves the tail back to zero when it is the
  final queue member, and performs exactly one final handoff or cleanup.

The entries retain their ordinary global C linkage but have no export
metadata. They are not linkable from external modules under either license
category. C keeps complete fallback bodies under the inverse configuration
and defines no public-name tail-call wrapper.

Ownership and ordering
----------------------

Rust owns every queue transition in the two entries. C helpers perform one
layout read or write, atomic exchange or compare-exchange, ordering operation,
per-CPU address projection, or scheduler/virtual-CPU predicate evaluation;
none selects a queue transition.

A CPU must initialize its node before publishing the encoded CPU as the tail.
The non-zero predecessor must then publish ``node->prev`` and complete the
write-memory barrier before ``prev->next`` may link the node. A waiter may
return with ownership only after observing its ``locked`` handoff. A
cancellation must remove the predecessor link before stabilizing the
successor or tail and must splice only pointers whose predecessor and
successor roles have been stabilized. An uncontended or final unlock returns
the queue to zero; all other release paths transfer ownership once.

Acquisition through release is one preemption-disabled ownership interval.
One successful ``osq_lock()`` return transfers one OSQ ownership token and
requires one matching ``osq_unlock()`` on the same CPU. Cancellation returns
no token and leaves the predecessor as the live tail or splices it to the
stable successor.

Shared layouts
--------------

The authoritative layouts remain in C:

* ``struct optimistic_spin_queue`` contains the 32-bit atomic tail. Zero is
  the empty sentinel; any non-zero value encodes a CPU number plus one.
* The private ``struct optimistic_spin_node`` contains predecessor,
  successor, local ``locked``, and encoded-CPU fields with the original size,
  offsets, and pointer alignment.
* The shared-aligned per-CPU ``osq_node`` storage, current-CPU access,
  encoding, and CPU-to-node decoding retain their exact addresses and
  preemption/migration rules.

Rust projects both shared representations through generated bindings without
defining a parallel queue or node layout. The private node is not a public
header or external module ABI. Compile-time probes cover the public queue size
and tail offset, plus inline initialization and ``osq_is_locked()`` behavior.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Queue, node, and atomic layouts, per-CPU aligned storage, CPU encoding, and
  CPU-to-node decoding remain C. Rust owns initialization, publication,
  linking, wait outcomes, recovery, and release order.
* Tail read, exchange, release compare-exchange, and acquire
  compare-and-exchange remain architecture atomic primitives. Rust selects
  each transition and its position in the state machine.
* Node field stores and loads, predecessor-link removal, successor exchange,
  local acquire loads and release stores, barrier, relaxation, and monitor
  wait remain narrow C helpers. Rust owns when each operation occurs.
* ``need_resched()`` and ``vcpu_is_preempted()`` remain scheduler and
  virtualization policy. The typed wait helper re-evaluates the exact combined
  predicate while returning only the local ``locked`` result.
* ``osq_lock_init()`` and ``osq_is_locked()`` remain header inline fast-path
  operations. Mutex and rwsem contention, owner encoding, optimistic-spin
  decisions, wakeup, and sleeping-lock release remain their C state machines.
* Unexported ordinary global visibility, inverse-configuration fallback, and
  C-only bodies remain in C. Rust direct definitions are placed in
  ``rust_unexported_symbols`` so automatic Rust export generation cannot
  expose them.

Retained helpers
----------------

The native implementation retains exactly 21 unexported C helpers with the
``rust_helper_osq_`` prefix, all declared in
``include/linux/osq-lock-rust.h`` and defined in ``kernel/locking/osq_lock.c``.

* Five per-CPU and node-addressing helpers retain current encoded CPU,
  current node, CPU decoding, node initialization, and predecessor storage.
* Seven queue-operation helpers retain tail exchange, tail read, tail claim,
  successor take/exchange, release-clear compare-exchange, and successor
  handoff.
* Five link-stability helpers retain the predecessor-link test, link removal,
  acquire observation of ``locked``, predecessor read, and successor
  predecessor update.
* Four helpers retain the write/publication barrier, local wait predicate,
  architecture relaxation, and final successor link publication.

No helper chooses insertion, cancellation Steps A/B/C, tail recovery, unlock
fast/next/wait selection, or final handoff. All helpers are unexported and
referenced by the native Rust module. Native, KASAN Native, KCSAN, Runtime
test, and Production C objects define the exact 21-helper set. Fallback,
non-direct KASAN, and C-only C objects define no helper and retain both
complete C entries. Test controls are unexported and absent from Production.

Build compatibility
-------------------

Current Clang 21 bindgen parsing reports the object-like ``current`` macro as
a missing-prototype declaration. The race is a bindgen-only false positive:
C compilation must keep enforcing strict prototypes. The bindgen command now
removes only the ``-Werror=strict-prototypes`` option and suppresses that one
diagnostic for libclang, while all normal C compiler flags remain unchanged.
The affected helper parameters were also named ``encoded_cpu`` instead of
``current`` so generated Rust types retain the actual ``c_int`` ABI rather
than an expanded macro type.

Validation
----------

The focused suite is ``osq`` in
``lib/tests/test_osq_wait_queue_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=osq
   kunit.filter_glob=osq.osq_test_failure_cancel_recovery
   kunit.filter_glob=osq.osq_test_concurrent_four_workers

The six cases cover uncontended acquisition and release, repeated node reuse,
two-CPU queued handoff, real ``TASK_NEED_RESCHED`` cancellation with tail
rollback and retry, Native-only injected cancellation failure with automatic
Step A/B/C recovery and retry, and four bound workers performing concurrent
exclusion. Native, KASAN Native, KCSAN, and the Runtime test configuration
must pass all six at SMP4 and pass two while skipping four at SMP1.
Fallback-test, C-only-test, and KASAN-test run five shared cases at SMP4,
skip the unavailable Native-only injection case, and pass two while skipping
four at SMP1.

The original focused matrix exposed a test synchronization defect rather than
a production regression: the KUnit thread could migrate onto the CPU to which
the waiter was bound while waiting for readiness, causing both to reuse that
CPU's single OSQ node. The test now keeps the KUnit thread migration-disabled
from readiness through main-token release and binds the waiter to a different
online CPU. After that correction, the final matrix records 14 boots and 84
selected cases: 53 cases passed, 31 cases skipped as expected, and none failed.

The adjacent matrix keeps the direct OSQ consumers under test:

.. code-block:: text

   kunit.filter_glob=mutex
   kunit.filter_glob=rwsem

It records four boots with 42 cases: 11 mutex cases at both CPU counts and 10
rwsem cases at both CPU counts, all 42 passed with no failure or skip.

Eight formal and four auxiliary ``LLVM=1 W=1 bzImage`` images complete with
zero diagnostics on unchanged final source. The 16 formal startup boots at
SMP1 and SMP4 disable KUnit and reach only the expected missing-root panic.
Strict-frame checks cover 12 trees and 31 target objects, using 4096 bytes for
KASAN trees and 2048 bytes otherwise, then restore every configuration file
and object byte-for-byte.

Object and disassembly audits prove that Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production Rust objects globally define both entries, while
their C objects define none of them and retain all 21 helpers. Fallback,
non-direct KASAN, and C-only C objects define both complete bodies, no helper,
and no Rust entry; C-only has no Rust migration object. The linked images
contain exactly one definition and non-empty disassembly for each entry.

The 24 external-module ABI probes cover Native, Fallback, and Production under
GPL and Proprietary licenses. Direct references to both entries, all 21
helpers, and all four controls are rejected by modpost in every build and
license class. Public-layout and inline-API probes succeed under both license
classes. Seven negative package gates reject a changed export class, helper
count drift, helper-prefix drift, missing Fallback C definitions, missing
Native Rust definitions, injected Fallback Rust definitions, and a malformed
record.

The package passes individual Rustfmt on the new Rust module without
formatting shared ``rust/kernel/lib.rs``, Native and Production Clippy with
byte-identical ordinary-object restoration, Rustdoc, focused Sphinx,
whole-new-file and changed-hunk formatting, strict checkpatch,
``git diff --check``, and commit-email checkpatch.

Review conditions
-----------------

* Reopen the direct-entry boundary if a public C wrapper performs native OSQ
  state changes instead of calling the direct Rust entries, or if either
  inline fast-path operation begins owning queue transitions.
* Reopen the ordering boundary if a helper chooses cancellation, tail
  recovery, successor stabilization, handoff, or final release rather than
  exposing one named layout, atomic, barrier, wait, or architecture primitive.
* Reopen the shared-layout boundary if Rust defines a parallel queue or node
  representation, changes the encoded CPU/tail sentinel contract, or permits
  reuse of a per-CPU node while preemption remains enabled.
* Reopen the unexported boundary if either entry gains export metadata, a
  helper or test control becomes externally linkable, or Rust automatic export
  generation exposes an OSQ symbol.
* Reopen the build-compatibility change only when supported libclang no longer
  diagnoses the ``current`` macro false positive; C compilation must continue
  enforcing strict prototypes throughout.

Risk and exit condition
-----------------------

A publication-order defect can expose an uninitialized per-CPU node or link
it before the new tail is visible. A cancellation defect can remove a link
with an unstable predecessor, leave the successor with a stale predecessor,
or lose the tail. An unlock or handoff defect can strand a successor or admit
two owners. A boundary defect can weaken atomic ordering, change a queue or
node layout, retain a public C adapter, expose a helper or control, add export
metadata, reuse a node concurrently, or make Native and complete C fallback
diverge.

The package exits only after both direct entries, 21 justified helpers,
complete C fallback and C-only bodies, eight formal and four auxiliary builds,
focused and failure-recovery matrices, adjacent consumers, startup checks,
strict-frame restoration, object and disassembly ownership, external-module
ABI, seven negative gates, lint, documentation, and one signed-off commit
published atomically to the package branch, ``master``, and ``rs`` all pass.
No Wave 8 stage gate is created until all six Stage B packages pass.
