.. SPDX-License-Identifier: GPL-2.0

Wave 8 native queued spinlock slow-path state
=============================================

Scope
-----

This Stage B1 package moves the native queued spinlock slow-path state machine
from C into Rust. Rust owns pending ownership, per-CPU MCS node selection and
initialization, queue-tail publication, predecessor linking, local waiter
observation, final acquisition, successor handoff, node-exhaustion recovery,
and cleanup.

The fixed ``raw-spinlock-entry-state`` candidate did not form one closed
ownership domain. The ``_raw_spin_*`` entry set is either an external wrapper,
a header macro, or an always-inline function depending on the inline Kconfig
options. Its context wrappers also span interrupt, preemption, bottom-half,
lockdep, debug-spinlock, lock-stat, tracing, architecture, and paravirtual
implementations. Delegating the authoritative lock transitions to
``do_raw_spin_*()`` would leave those transitions in C, while reimplementing
every architecture lock word and debug/paravirtual variant would duplicate
architecture code. The audit therefore accepts only the closed native
qspinlock slow-path domain. Its package name is
``qspinlock-slowpath-state``; the fixed branch remains
``rs-core/wave8-raw-spinlock-entry-state`` to preserve the Stage B1 assignment.

``CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE`` depends on ``RUST``, ``SMP``,
``QUEUED_SPINLOCKS``, and ``!PARAVIRT_SPINLOCKS`` and defaults to enabled.
Disabling it restores the complete native C implementation. A C-only build
disables Rust and retains the same complete C body with no Rust migration
object. Paravirtual spinlocks retain their separate static-call, queue, halt,
wakeup, and kick implementation in C and are excluded from this migration.

Production entry
----------------

Rust directly defines the production ``queued_spin_lock_slowpath()`` entry:

* It observes the bounded pending hand-over state and decides whether the fast
  path observation requires queueing.
* It attempts pending ownership, clears the pending bit when a concurrent
  locker makes that rollback necessary, and otherwise waits with acquire
  semantics for the current owner before taking ownership.
* It increments the current CPU's nested-node count, chooses one of the four
  per-CPU MCS nodes, and immediately takes the documented direct-spin recovery
  path when no nested node is available.
* It initializes the selected node before publishing the new queue tail, links
  the node behind its decoded predecessor, waits on its local ``locked`` field,
  and prefetches a successor when that successor is already visible.
* It waits for the locked and pending bits to clear, clears the remaining tail
  through a compare-exchange only when it is the sole queue head, or sets the
  locked bit and waits for a successor. It transfers ownership with release
  semantics, ends tracing, and releases the nested-node count exactly once.

The entry remains a single strong ordinary export with an empty symbol
namespace. C keeps its ``EXPORT_SYMBOL()`` metadata in the native build and
removes the selected C body. There is no public-name C tail-call adapter and no
second Native definition. The independent conditional
``queued_spin_release_traced()`` export remains in C because it belongs to the
unlock-tracing contract rather than slow-path acquisition.

The Rust function carries the ``.spinlock.text`` section attribute required by
``__lockfunc``. Object, linked-image, and disassembly checks verify that the
entry lies between ``__lock_text_start`` and ``__lock_text_end``, preserving
``in_lock_functions()`` and architecture profiling contact.

Ownership and ordering
----------------------

The fast path owns uncontended lock acquisition. Rust owns every state
transition after that path observes contention, except the architecture
virtual-spin override described below. It reads or updates the shared lock word
only through narrow C atomic and ordering helpers, so Rust selects the
transition while C retains the architecture instruction and memory-order
contract.

Node initialization precedes tail publication. Tail publication precedes
predecessor linking, and predecessor linking precedes the wait on the local
node's ``locked`` word. The final owner either removes a sole queue tail with a
compare-exchange or sets the locked bit. If a successor is already visible it
receives ownership directly; otherwise the owner waits for successor
publication and then performs the release handoff. Tracing ends and the
per-CPU nested-node count is decremented on every return.

The recoverable failure is exhaustion of all four nested per-CPU queue nodes.
The same path is selected when a concurrent pending owner forces rollback.
After incrementing the node count, Rust must not touch a fifth node, must
acquire by directly spinning against the lock word, must end tracing, and must
decrement that count exactly once. The focused failure case injects this
condition without altering the live lock word and proves that the waiter still
acquires and that no pending, tail, trace, or node-count state remains.

Shared layouts
--------------

The authoritative public and private layouts remain unchanged:

* ``struct qspinlock`` is the 32-bit atomic lock word with the architecture's
  byte and 16-bit projections and the ``CONFIG_NR_CPUS`` dependent tail
  bitfield.
* ``raw_spinlock_t`` remains the lockdep, debug, and architecture lock wrapper
  used by raw-spinlock callers.
* ``struct qnode`` contains the MCS node and, under paravirtual
  configuration, its reserved paravirtual storage.
* ``struct mcs_spinlock`` contains the successor pointer, local ``locked``
  field, and per-CPU nesting count.
* The per-CPU aligned ``qnodes[4]`` array, current CPU, tail encoding, and
  predecessor decoding retain their original addresses and encoding.

Rust projects these layouts without defining a parallel lock word, changing a
field offset or size, weakening an atomic contract, or changing the
``void (*)(struct qspinlock *, u32)`` external calling convention.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* The atomic lock word, architecture atomics, mixed-width operations, and
  acquire, release, and relaxed ordering remain C helpers. Rust owns which
  observation, hand-over, compare-exchange, pending claim, rollback, sole-tail
  removal, and final locked-bit transition is chosen.
* Per-CPU aligned node storage, current-CPU access, nested count,
  node addressing, tail encoding, and predecessor decoding remain C
  primitives. Rust owns node availability, initialization, publication, wait,
  handoff, recovery, and exact count release.
* MCS layout access, successor linking and reading, local acquire wait,
  successor observation, release handoff, barriers, prefetching, and
  relaxation remain narrow C helpers. Rust owns their ordering and use.
* The architecture ``virt_spin_lock()`` override remains a retained policy.
  Rust calls it before pending or queue state selection and returns when the
  architecture has already acquired the lock. Target native test boots use
  ``clearcpuid=159`` to clear the hypervisor feature bit so the queued state
  machine runs; ordinary hypervisor boots report the affected cases as
  expected skips rather than hanging.
* Contention tracing and lock-event counters remain C calls. Rust owns the
  event and begin/end positions.
* Paravirtual qspinlocks remain entirely in C. Their static-call targets,
  paravirtual queue, halt/wakeup callbacks, and kick ABI are not represented by
  the native slow-path entry.
* The raw-spinlock context wrappers, debug owner and magic state, lockdep
  maps, ``__raw_spin_lock_init()``, ``in_lock_functions()``, rwlock paths, and
  ``queued_spin_release_traced()`` retain their existing C implementations.

Retained helpers
----------------

The native implementation retains exactly 33 unexported C helpers with the
``rust_helper_qspinlock_`` prefix, all declared in
``include/linux/qspinlock-rust.h`` and defined in
``kernel/locking/qspinlock.c``.

* Eleven lock-word helpers retain bounded pending reads, lock reads,
  pending-selection atomics, pending rollback, owner waits, final locked-bit
  waits, relaxed and acquire compare-exchanges, tail exchange, and final tail
  claim.
* Six per-CPU and architecture helpers retain nested node begin/end, node
  selection, tail encoding and decoding, and the virtual-spin override.
* Nine MCS and ordering helpers retain the increment/initialization barrier,
  publication barrier, node initialization, predecessor link, successor read,
  local acquire wait, relaxed successor wait, release handoff, and prefetch.
* One helper retains architecture relaxation.
* Six observability helpers retain pending, slow-path, no-node, and node-use
  events plus contention begin and end tracing.

No helper chooses the pending rollback condition, queue path, node-exhaustion
recovery, successor handoff decision, or final release order. Every helper is
unexported and referenced by the native Rust module. Fallback, non-direct KASAN,
and C-only C objects define no helper; their complete selected C body is
present.

Validation
----------

The focused suite is ``qspinlock`` in
``lib/tests/test_qspinlock_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=qspinlock
   kunit.filter_glob=qspinlock.qspinlock_test_failure_node_exhaustion
   kunit.filter_glob=qspinlock.qspinlock_test_concurrent_four_workers

Native, KASAN Native, KCSAN, and PREEMPT_RT-with-lockdep run all six cases.
The cases cover uncontended fast and trylock paths, pending acquisition and
handoff, queued successor handoff, one-shot nested-node exhaustion and direct
spin recovery, repeated cleanup, and four-worker concurrent exclusion. SMP4
must pass all six cases. SMP1 passes the two uncontended cases and skips the
four multi-CPU cases. Native-only stage counters and the injected failure
control are unexported and absent from Production.

Fallback-test, C-only-test, and KASAN-test run the same shared cases against
the complete C implementation. At SMP4 they pass five cases and skip the
Native-only injection case; at SMP1 they pass two and skip four. The focused
Native-style boots pass ``clearcpuid=159`` so the target qspinlock state
machine executes. Without that controlled feature clear, a hypervisor's
``virt_spin_lock()`` bypass is retained and the multi-CPU cases skip.

Adjacent suites keep the retained queued read-write lock and locking consumers
under test:

.. code-block:: text

   kunit.filter_glob=rwlock
   kunit.filter_glob=mutex
   kunit.filter_glob=lockref

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
and Production pass ``LLVM=1 W=1`` builds. Auxiliary Fallback-test, C-only-test,
KASAN-test, focused, failure, and adjacent builds use distinct output trees.
Every final image receives SMP1 and SMP4 startup checks with KUnit disabled and
must reach only the expected missing-root panic. Strict frame checks use 2048
bytes for ordinary trees and 4096 bytes for KASAN trees, then restore
byte-identical configuration files and package objects.

The initial full allmod-shaped compilation completed every image but also
reported existing unrelated kernel-doc warnings in files such as
``drivers/gpu/buddy.c``, ``drivers/gpu/drm/ttm/ttm_bo.c``, and
``lib/rhashtable.c``. Re-running the unchanged final source with
``LLVM=1 W=1 bzImage`` produced eight formal and four auxiliary final logs with
zero diagnostics. Clippy found two redundant ``u32`` casts and four missing
``# Safety`` sections on the KUnit control functions; those were corrected, and
Native and Production Clippy then passed with byte-identical ordinary object
restoration.

The completed focused matrix recorded 14 boots and 84 selected cases: 53
eligible cases passed, 31 expected CPU-count or implementation-mode cases
skipped, and none failed. The one-shot node-exhaustion injection passed at SMP4
on all four Native test classes. The adjacent matrix passed six boots covering
46 cases: 44 cases passed, two SMP1 rwlock concurrency cases skipped, and
none failed. All 16 formal startup boots reached only the expected missing-root
panic.

The 12-tree strict-frame run covered 30 target objects, restored every
configuration file and object byte-for-byte, and produced no diagnostics. The
24 external-module probes passed their expected link or rejection result, and
all seven negative package gates rejected the targeted mutation. Linked-image
checks found exactly one definition in each of the five direct configurations,
inside ``__lock_text_start`` and ``__lock_text_end``; disassembly recorded 159
instructions in the four Native test-class entries and 137 in Production.

Object, symbol, helper, adapter, and disassembly audits prove that Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production define the selected slow path
in Rust with no selected C body. Their C objects retain exactly 33 helpers.
Fallback, non-direct KASAN, and C-only define the complete C body and no helper.
C-only has no Rust migration object. The production entry retains its ordinary
export class with no namespace; helpers and four test controls remain
unexported. The Native linked definition remains inside ``.spinlock.text``.

External-module probes cover Native, Fallback, and Production under GPL and
Proprietary licenses for the ordinary slow-path export, retained symbol
visibility, helper and control non-visibility, and compile-time lock and MCS
layout compatibility. Seven negative package gates reject a wrong export
class, helper-count or prefix drift, missing Fallback C definitions, missing
Native Rust definitions, package definitions injected into Fallback Rust, and
a malformed record.

The package also completes individual Rustfmt without formatting shared
``rust/kernel/lib.rs``, Native and Production Clippy with byte-identical object
restoration, Rustdoc, focused Sphinx, new-file and changed-hunk clang-format,
strict checkpatch, ``git diff --check``, and commit-email checkpatch.

Review conditions
-----------------

* Reopen the direct-entry boundary if a C body, public adapter, or static call
  begins performing native non-paravirtual slow-path state changes instead of
  calling the direct Rust entry.
* Reopen the atomic boundary if Rust can select a transition that the retained
  atomic helpers cannot perform with the required mixed-width and ordered
  semantics.
* Reopen the per-CPU boundary if more than four nested-to-node mappings,
  cross-CPU node addressing, or a nesting-count path can bypass a retained
  helper.
* Reopen the MCS boundary if node initialization, tail publication, predecessor
  linking, successor observation, or handoff can occur without the retained
  ordering primitive that names it.
* Reopen the paravirtual exclusion only after a separately audited package owns
  the static-call targets, paravirtual queue, halt/wakeup callbacks, and kick
  ABI with complete fallback and C-only behavior.

Risk and exit condition
-----------------------

A pending-rollback defect can leave a pending bit owned by a waiter that is
queueing. A node-publication defect can expose an uninitialized MCS node or
link a predecessor before the new tail is visible. A successor or handoff
defect can strand a waiter or expose two owners. A nesting-count defect can
reuse a live node or permanently exhaust nested acquisition. A boundary defect
can weaken acquisition ordering, bypass the architecture virtual-spin contract,
place the direct entry outside ``.spinlock.text``, retain a public adapter,
change an export class, expose a helper, or make Native and complete C fallback
diverge.

The package exits only after the direct entry, 33 justified helpers, complete C
fallback and C-only bodies, eight formal and four auxiliary builds, focused,
failure, adjacent, startup, and strict-frame checks, object and disassembly
ownership, external-module ABI, negative gates, lint, documentation, and one
signed-off commit published atomically to the package branch, ``master``, and
``rs`` all pass. No Wave 8 stage gate is created until all six Stage B packages
and their integrated evidence are complete.
