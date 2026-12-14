.. SPDX-License-Identifier: GPL-2.0

Wave 6 io_uring request state
=============================

Scope
-----

This optional package moves io_uring request reference acquisition and release
from inline C helpers to native Rust. It covers every counted request
transition used by inline submission, io-wq execution, linked requests, task
work, cancellation, and completion.

The package contains seven direct production entries:

* ``io_req_ref_inc_not_zero()``.
* ``io_req_ref_put_and_test_atomic()``.
* ``io_req_ref_put_and_test()``.
* ``io_req_ref_get()``.
* ``io_req_ref_put()``.
* ``__io_req_set_refcount()``.
* ``io_req_set_refcount()``.

Rust owns nonzero admission, optional reference release, intermediate and
final transition selection, overflow admission, warning ordering, and one-shot
optional refcount initialization.

C retains the ``io_kiocb`` and ``atomic_t`` layouts, the ``REQ_F_REFCOUNT``
flag, atomic and data-race primitives, warning sites, submission and io-wq
control flow, task-work policy, linked-request queues, completion handling,
and the complete fallback.

Entry ownership
---------------

``io_req_ref_inc_not_zero()`` preserves conditional acquisition from any
nonzero count. Rust rejects the missing optional-refcount state before it
delegates the atomic increment.

``io_req_ref_put_and_test_atomic()`` uses the retained data-race observation
of the flag because io-wq may release the request from another context. Rust
checks both the flag and the zero or overflow window before the atomic final
transition.

``io_req_ref_put_and_test()`` treats an unmarked request as an ordinary
completion with no counted reference. A marked request checks the same
overflow window before Rust tests the final transition.

``io_req_ref_get()`` and ``io_req_ref_put()`` own the incremental transition
and require the matching live reference contract.

``__io_req_set_refcount()`` initializes counting only when the request has not
already selected counted lifetime. A later call does not replace a live count.
``io_req_set_refcount()`` applies the same one-shot rule with a count of one.

Native builds declare the seven entries as out-of-line functions in
``io_uring/refs.h``. Callers enter Rust directly. Fallback and C-only builds
retain the complete inline C implementation.

The names use the io_uring namespace because the block request implementation
already owns a different family of ``req_ref_*`` helpers. This avoids a
translation-unit collision when generated Rust bindings include both
subsystems.

Retained boundary
-----------------

``rust/kernel/io_uring_request_state.rs`` defines the seven production
entries. The new public header gives native C callers and bindgen the shared
signatures.

``io_uring/request_state.c`` supplies narrow helpers for:

* Normal and data-race flag observation.
* The zero or overflow guard.
* Warning sites.
* Flag and count initialization.
* Atomic conditional increment, increment, decrement, and decrement-and-test.

The helpers do not choose counted lifetime, admission, warning order, or final
transition.

Failure behavior
----------------

The selected entries do not allocate, wait, or acquire a sleeping lock.
Failure injection and rollback do not apply. The tested risks are an
uninitialized count, a reset of a live count, release of an unmarked request,
conditional acquisition from zero, an intermediate release reported as final,
and concurrent increments and decrements.

Validation gate
---------------

The suite has six cases. SMP1 runs five and skips the four-worker concurrency
case. SMP4 runs all six.

The validation matrix uses eight ``LLVM=1 W=1`` configurations:

* Native.
* Fallback.
* C-only.
* KASAN fallback.
* KASAN native.
* KCSAN.
* PREEMPT_RT with lockdep.
* Production.

The eight-build ``W=1`` matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 44 focused cases with four expected SMP1 concurrency skips.
KCSAN also passed two additional stability rounds with 22 cases and two
expected SMP1 skips.

All seven test configurations passed the ``refcount``, ``task_work``, and
``eventpoll_ready_list`` adjacent suites at SMP1 and SMP4. The 42 boots passed
290 cases with no failure and no skip. C-only exposes five rather than seven
task-work cases.

Native configurations define all seven production entries in
``rust/kernel.o``. Native io_uring objects define the 11 retained primitive
helpers and no selected production entry. Fallback and C-only configurations
retain the inline C state.

``Module.symvers`` contains no production, helper, test-control, or suite
symbol. A module ABI probe rejects imports of all seven production entries.
Production SMP1 and SMP4 reached the expected missing-root-filesystem panic
without a package diagnostic.

The changed Rust file passes Rustfmt. Native and Production Clippy, Rustdoc,
non-strict Rust Sphinx, changed-hunk clang-format, and ``git diff --check``
passed. Strict checkpatch has no error or check. The full-tree Rustfmt gate
still reports formatting in files from earlier packages.

Risks
-----

The admission risk is an increment from zero or from an unmarked request.
The overflow risk is a missed zero or near-overflow observation.
The init risk is replacement of a live count or a missing counted-lifetime
flag.
The release risk is an intermediate reference reported as final.
The concurrency risk is lost finality under simultaneous io-wq and submitter
releases.

The exit condition is one native definition for every selected entry, a
complete inline C fallback, balanced request references, and a clean focused,
adjacent, diagnostic, symbol, ABI, documentation, and production boot matrix.
