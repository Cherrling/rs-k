.. SPDX-License-Identifier: GPL-2.0

Wave 7 native io_uring submission state
=======================================

Scope
-----

This optional package moves io_uring SQE submission admission, request
initialization, restriction policy, link assembly, inline and asynchronous
routing, rollback, and batch publication from C into native Rust. It owns the
submission state machine while C retains user memory, shared layouts, opcode
callback tables, allocators, locks, completion and poll lifecycles, io-wq,
task work, and the broader io_uring subsystem.

``CONFIG_RUST_IO_URING_SUBMISSION_STATE`` depends on ``RUST`` and
``IO_URING`` and is enabled by default. Disabling it restores complete C
implementations. C-only builds disable Rust and retain the same complete C
implementations.

Rust directly defines these thirteen production entries:

* ``io_submit_sqes()`` for bounded batch admission, partial progress, batch
  completion, and final SQ-head publication.
* ``io_get_sqe()`` for SQ-array indirection, bounds checks, dropped-SQE
  accounting, 128-byte indexing, and mapped-SQE selection.
* ``io_init_req()`` for request initialization, opcode and flag validation,
  mixed-SQE accounting, drain and plug admission, restriction checks, and
  credential acquisition.
* ``io_check_restriction()`` for restricted-opcode and required and allowed
  SQE-flag policy.
* ``io_submit_sqe()`` for initialization, BPF-filter invocation, trace order,
  link assembly and flushing, and inline dispatch.
* ``io_submit_fail_init()`` for failed-request marking, linked-chain failure
  propagation, link attachment, fallback routing, and return policy.
* ``io_req_sqe_copy()`` for one-shot SQE copy ownership, callback admission,
  inline-only enforcement, and error translation.
* ``io_queue_sqe()`` for inline issue-flag composition and dispatch to the
  asynchronous retry path.
* ``io_queue_async()`` for NOWAIT and EAGAIN admission, one-shot copy
  rollback, poll arming, task-work queueing, and io-wq queueing.
* ``io_queue_sqe_fallback()`` for failed-chain and forced-async rollback,
  hard-link normalization, drain routing, and io-wq fallback.
* ``io_submit_state_start()`` for batch plug eligibility and state start.
* ``io_submit_state_end()`` for unfinished-link rollback, completion flush,
  and block-plug finish order.
* ``io_commit_sqring()`` for SQ-rewind reset or released SQ-head publication.

The thirteen entries are internal kernel symbols and remain unexported. C
callers resolve the direct Rust definitions when the package is enabled. No C
public wrapper tail-calls Rust and no new export metadata is added.

Ownership
---------

Rust owns batch bounds, task-reference reservation, partial progress and
zero-progress error translation, batch start and end order, and cached and
user-visible SQ-head publication. It owns SQ-array selection, head advance,
drop accounting, bounds rejection, 128-byte and mixed-SQE consumption, and
mapped-SQE selection.

Rust owns request field initialization order, opcode sanitization, common and
valid flag admission, buffer-group validation, drain creation and restoration,
restriction checks, iopoll and ioprio admission, plug admission and rollback,
personality lookup, credential acquisition and release, and preparation
dispatch. It owns failed-chain propagation, hard-link normalization, one-shot
SQE-copy state, callback admission, inline-only enforcement, inline and
asynchronous routing, poll and worker transfer, completion fallback, and link
and completion ordering.

C retains the exact layouts of ``io_ring_ctx``, ``io_submit_state``,
``io_submit_link``, ``io_rings``, ``io_uring_sqe``, ``io_kiocb``,
``io_issue_def``, ``io_cold_def``, ``io_uring_task``, ``blk_plug``,
``io_bpf_filters``, ``io_restriction``, credentials, and linked-request
fields. C also retains the opcode callback tables, mapped SQ/CQ and SQE user
memory, request cache, task references, io-wq, task-work, poll and drain
infrastructure, completion root, block plugs, locks, and broader io_uring
lifecycles.

C owns these retained boundaries:

* Shared submission, request, ring, task, plug, credential, BPF-filter, and
  restriction layouts because these cross translation units, contain embedded
  unions, or project user-mapped regions. Rust chooses every transition while
  C exposes exact fields through narrow projections.
* User memory reads and publication primitives, including ``READ_ONCE()``,
  ``WRITE_ONCE()``, ``array_index_nospec()``, dropped-counter updates, and
  ``smp_store_release()``. Rust owns the admission and ordering around these
  architecture and user-visible memory operations.
* Request-cache refill, extraction, recycle, task-reference refill, and
  completion batching because they own slab allocation, KASAN poisoning,
  per-task references, completion roots, and broader request lifecycles.
* Opcode prepare, SQE-copy, issue, and completion callback tables, BPF-filter
  callbacks, tracepoints, credentials, and security hook invocation. These
  are callback ABIs or independent policy owners whose lifetimes outlive one
  submission state.
* Poll arming, task-work queueing, io-wq queueing, deferred failure, drain
  queueing, block-plug start and finish, and completion flush because they own
  locks, scheduler, workqueue, poll, and response lifecycles beyond the
  submission state machine.
* Ring setup, SQPOLL, completion, timeout, cancellation, registration, mmap,
  teardown, module ownership, existing exports, and complete C fallback and
  C-only bodies.

Each retained helper has an owner and reason in the boundary inventory. Its
test is the failing-path, rollback, concurrency, sanitizer, lockdep, or
disassembly evidence for the state it observes. Its risk is premature
publication, wrong lifetime, lost reference, wrong error, ordering drift, or
policy movement into C. A helper exits when Rust can own its projection,
primitive, or callback contract without changing ordering or ownership.

Call composition
----------------

``io_submit_sqes()`` bounds a batch by the available SQEs or ring entries,
reserves task references, starts batch state, allocates requests, selects
SQEs, dispatches requests, accounts partial work, rolls back on allocation or
selection failure, finishes the batch, and publishes the consumed SQ head.
``io_uring_enter()``, SQPOLL, and io_uring BPF operations call this Rust
entry when the package is enabled.

``io_get_sqe()`` advances the cached head, conditionally reads the SQ array,
rejects out-of-range entries while incrementing dropped accounting, masks the
selected index against speculation, applies 128-byte indexing, and writes the
mapped SQE pointer. It never publishes the user-visible head.

``io_init_req()`` writes the initial request identity, sanitizes and bounds
the opcode, reserves mixed-SQE progress, validates flags and capabilities,
adjusts drain and restriction state with rollback, starts a plug, resolves a
personality and credential, and invokes the opcode preparation callback. Every
early failure clears per-opcode command storage and returns the chosen error.

``io_submit_sqe()`` initializes the request, optionally invokes BPF filters,
traces acceptance, assembles or flushes links, and routes the request inline,
asynchronously, or through fallback. Initialization, filter, and link-stage
failures call ``io_submit_fail_init()`` or return the request to the cache;
an entry-level allocation failure recycles the request without publishing a
completion.

``io_queue_sqe()`` composes nonblocking and deferred-completion issue flags,
issues inline, and transfers nonzero retry results to ``io_queue_async()``.
That path defers terminal errors, enforces SQE-copy ownership, and matches
``IO_APOLL_OK``, ``IO_APOLL_READY``, and ``IO_APOLL_ABORTED`` to retained poll,
task-work, or io-wq ownership.

``io_queue_sqe_fallback()`` normalizes failed hard links, defers marked
failures, performs the required one-shot copy, and chooses drain or io-wq
ownership. ``io_submit_state_start()`` chooses plug eligibility and clears
batch-local fields. ``io_submit_state_end()`` flushes a remaining link before
completions and closes any active block plug in the required order.
``io_commit_sqring()`` resets cached state for SQ-rewind or publishes the SQ
head with release ordering.

Retained helpers
----------------

The package adds exactly 76 unexported helpers with the
``rust_helper_io_uring_submission_`` prefix in ``io_uring/io_uring.c``. Their
shared header is ``include/linux/io-uring-submission-state-rust.h``.

The helpers cover seven SQE field reads; thirteen request initialization and
field projections; thirteen ring, link, state, and SQ geometry projections;
fourteen batch, plug, completion, cache, and task-reference operations; six SQ
ring and publication primitives; eight restriction, opcode-table, preparation,
and SQE-copy callbacks; five credential and issue callbacks; five poll,
task-work, io-wq, deferred-failure, and drain callbacks; and five BPF and trace
callbacks.

All five direct build classes retain the 76 helpers in
``io_uring/io_uring.o``. Fallback, non-direct KASAN, and C-only retain none.
The helpers remain unexported. The exact declaration, definition, and use set
is checked by the package gate and helper and adapter audit.

Failure behavior
----------------

Rust exposes 25 failure gates across the submission state entries:

1. ``ReqCopyEntry``.
2. ``ReqCopyCallback``.
3. ``QueueAsyncEntry``.
4. ``QueueSqeEntry``.
5. ``QueueFallbackEntry``.
6. ``InitEntry``.
7. ``InitDrain``.
8. ``InitPlug``.
9. ``InitCreds``.
10. ``InitPrep``.
11. ``SubmitFailEntry``.
12. ``SubmitFailMarked``.
13. ``SubmitSqeEntry``.
14. ``SubmitSqeInitialized``.
15. ``SubmitSqeLinked``.
16. ``StateStartEntry``.
17. ``StateEndEntry``.
18. ``GetSqeEntry``.
19. ``GetSqeInvalid``.
20. ``RestrictionEntry``.
21. ``CommitEntry``.
22. ``SubmitBatchEntry``.
23. ``SubmitBatchStarted``.
24. ``SubmitBatchAllocated``.
25. ``SubmitBatchEnd``.

The Rust-only rollback case injects every gate and checks the returned error,
the reached stage, every published or retained field, completion ordering, and
surviving reference and request-cache state. Drain, plug, credential,
restriction, link, cache, task-reference, SQ-head, and batch failures restore
owned state or release the acquired resource before a successful retry.
Entry-level SQE submission failure returns the request to the cache without a
CQE; initialized, filter, and link failures complete through the retained
failed-chain or deferred-failure owner. The end-stage injection completes the
submission before overriding its return with ``-ENOMEM``. Every stage is
followed by a successful operation proving recovery.

KUnit isolation
---------------

``CONFIG_IO_URING_SUBMISSION_STATE_KUNIT_TEST`` registers the
``io_uring_submission_state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=io_uring_submission_state

The ten cases are:

1. One bounded NOP submission, SQ-head advance, completion publication, and
   batch end.
2. SQ-array bounds rejection, dropped accounting, and later valid selection.
3. Mixed 64-byte and 128-byte SQE consumption and ordered completions.
4. Invalid opcode handling, restricted flags, ``-EACCES`` completion, and
   restriction recovery.
5. Drain admission, disabled-drain rejection, force-async marking, and
   restoration.
6. Linked request assembly, chain flush, and failed initialization.
7. Zero, partial, and repeated direct-SQE batches without an SQ array.
8. Four workers simultaneously submitting isolated rings.
9. Direct-entry and KUnit stage-control observation.
10. All 25 injected failures and bounded rollback recovery.

The eight common behavior cases also run with the complete C implementation.
The direct-entry control and rollback cases exist only when the Rust package
is enabled. The focused object is
``lib/tests/test_io_uring_submission_state.o``.

The KUnit-only C harness creates isolated rings, allocates and recycles
requests, supplies SQE and request state, drives the direct entries, flushes
completions, and tears down ring and task state. The C harness uses the
``io_uring_submission_state_test_`` prefix. Five Rust controls use the
``rust_io_uring_submission_state_test_`` prefix. All bridge, fixture, and
control symbols are unexported and exist only in KUnit-enabled
configurations.

The four-worker case performs 16 isolated submission rounds per worker at
SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all
thirteen entries. Their C objects define no package helper, Rust control, or
KUnit bridge. C-only has no Rust migration object. Fallback and non-direct
KASAN Rust objects define no package entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
eight common behavior cases. They retain complete C bodies, keep the package
Rust definition absent, and use the same KUnit-only harness.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=io-uring-request-state
   kunit.filter_glob=task_work
   kunit.filter_glob=eventpoll_ready_list
   kunit.filter_glob=refcount

They cover neighboring request-reference state, task-work queue ordering,
eventpoll readiness, and atomic reference transitions used around the
submission boundary.

Export and external-module ABI
------------------------------

All thirteen selected entries are unexported. ``io_uring/io_uring.c`` has no
GPL-only, ordinary, or namespace export contract for these submission
entries, and this package introduces none. Existing exports in other
``io_uring`` translation units are outside this package and remain unchanged.

All 76 helpers, five Rust controls, 18 KUnit-only C bridges, and thirteen
direct entries are absent from every formal ``vmlinux.symvers``. External
module probes cover Native, Fallback, and Production and confirm that both GPL
and proprietary modules are rejected for every selected entry, helper, Rust
control, and KUnit bridge.

Risk
----

A batch or SQE-selection defect can admit too many SQEs, reserve or return the
wrong task references, consume an out-of-range index, misorder a 128-byte
entry, inflate dropped accounting, publish the SQ head too early, or return a
false zero-progress success.

A request-initialization or policy defect can accept an invalid opcode, flag,
ioprio, iopoll, or buffer selection, fail to restore drain state and linked
flags after rollback, start a plug without finishing it, leak or double-put a
credential, retain restriction state, or mark the wrong request and CQE for a
failed link.

A queueing defect can copy an SQE twice, copy outside inline submission,
mistranslate poll readiness, queue task work or io-wq for the wrong poll
result, transfer a request after failure, normalize hard links incorrectly,
skip completion ordering, or leak a linked chain. A boundary or isolation
defect can export a private symbol, retain a C tail-call adapter, move owned
policy into C, omit a fallback body, or leave direct Rust and C behavior
inconsistent.

Exit condition: Remove a retained boundary row only when Rust can own its
layout projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all thirteen entries; their C
objects retain exactly 76 helpers; Fallback, non-direct KASAN, and C-only
retain all thirteen complete implementations; and the build, focused,
fallback, adjacent, failure, startup, strict-frame, disassembly,
external-module, lint, documentation, and package gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
pass ten cases at SMP4 and nine cases plus one expected skip at SMP1.
Auxiliary Fallback-test, C-only-test, and KASAN-test pass eight cases at SMP4
and seven cases plus one expected skip at SMP1. The 14 focused runs select 128
cases, pass 121, and skip the seven expected SMP1 concurrency cases.

The four adjacent suites pass 27 cases on SMP4. All 16 formal startup checks
reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds for eight objects, and
every rebuilt object matches its default-frame object byte for byte.

The object audit confirms 104 production-entry instances with 10063
instructions, 380 helper instances with 4706 instructions, 20 isolated Rust
control instances with 298 instructions, 72 KUnit bridge instances with 2569
instructions, and four focused KUnit object instances with 31764
instructions. Every formal ``vmlinux.symvers`` contains no selected entry,
helper, Rust control, or KUnit bridge export.

Twenty-four external-module probes across Native, Fallback, and Production
reject both GPL and proprietary licenses for the thirteen entries, 76
helpers, five Rust controls, and 18 KUnit bridges.

The helper and adapter audit confirms 76 declarations, 76 C definitions, and
76 Rust uses with no outside prefix, no exported helper, thirteen direct Rust
entries, zero public C tail-call adapters, thirteen C fallback bodies, and the
expected ``+770/-21`` C change (749 net lines). Scoped Rustfmt, Native and
Production Clippy, full Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
negative package gates pass.
