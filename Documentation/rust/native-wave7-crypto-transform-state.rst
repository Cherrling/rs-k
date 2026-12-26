.. SPDX-License-Identifier: GPL-2.0

Wave 7 native crypto transform state
====================================

Scope
-----

This optional package moves crypto transform allocation, initialization,
rollback, spawn ownership, and final release from C into native Rust. Rust
owns the transform lifecycle state machine while C retains shared crypto
layouts, algorithm registration and lookup, module references and locking,
frontend callbacks, allocator primitives, and the complete fallback.

``CONFIG_RUST_CRYPTO_TRANSFORM_STATE`` depends on ``RUST``, ``CRYPTO=y``, and
``CRYPTO_ALGAPI=y`` and is enabled by default. Disabling it restores the
complete C implementations. C-only builds disable Rust and retain the same
complete C implementations.

Direct definitions
------------------

Rust directly defines these seven production entries:

* ``__crypto_alloc_tfm()`` owns base-transform sizing, allocation, zeroed
  publication, deprecated algorithm initialization selection, frontend exit
  on failure, dying-algorithm publication for ``-EAGAIN``, and ordinary
  allocation release.
* ``crypto_alloc_base()`` owns named algorithm lookup, algorithm-reference
  transfer, creation retry on ``-EAGAIN``, fatal-signal conversion to
  ``-EINTR``, reference release after failed creation, and error propagation.
* ``crypto_create_tfm_node()`` owns frontend-extension sizing, NUMA allocation,
  embedded transform placement and publication, frontend initialization,
  optional deprecated algorithm initialization, frontend exit rollback,
  dying-algorithm publication for ``-EAGAIN``, and allocation release.
* ``crypto_alloc_tfm_node()`` owns frontend-aware lookup, creation retry on
  ``-EAGAIN``, fatal-signal conversion to ``-EINTR``, algorithm-reference
  release after failed creation, and error propagation.
* ``crypto_destroy_tfm()`` owns null and error-pointer rejection, deprecated
  algorithm exit selection, frontend exit dispatch, algorithm and module
  reference release, and final sensitive allocation release.
* ``crypto_spawn_tfm()`` owns spawn algorithm-reference acquisition,
  flag-mask validation, base-transform creation, rollback reference release,
  and ownership transfer on success.
* ``crypto_spawn_tfm2()`` owns spawn algorithm-reference acquisition,
  frontend-transform creation, rollback reference release, and ownership
  transfer on success.

All seven definitions preserve their original function prototypes and GPL-only
export class. Rust defines the public symbols directly when the package is
enabled. C uses no public wrapper to tail-call Rust. The original C public
bodies are excluded by the same configuration switch, and the retained C
export metadata stays outside that switch so the GPL-only classes remain
unchanged.

The generic algorithm lookups ``crypto_alg_mod_lookup()``,
``crypto_find_alg()``, and ``crypto_has_alg()``, per-type allocation frontends,
algorithm registration and destruction, and completion state remain complete
C operations. They belong to separate lookup, registry, frontend, and
completion state machines.

Ownership
---------

Rust owns every transform reference transfer. A successful lookup or spawn
acquisition supplies one live algorithm and module reference. That reference
transfers to the successfully created transform. Rust releases it when
allocation or initialization fails; it does not create a second algorithm
reference.

Base transforms are zeroed allocations containing one ``struct crypto_tfm``
and the algorithm context area computed from alignment, type, and frontend
callback state. Rust selects the allocation size, base address, NUMA node for
frontend transforms, embedded transform offset, algorithm pointer, frontend
pointer, node, and callback-visible fields.

Frontend transforms reserve ``frontend->tfmsize`` bytes before the embedded
transform and call the frontend's exact ``extsize()`` and ``init_tfm()``
callbacks. Rust owns the byte offset into the combined allocation. A frontend
exit callback installed by frontend initialization suppresses the deprecated
algorithm callback. When no frontend exit exists, Rust invokes the algorithm's
callback only when the algorithm provides it.

Failure rollback follows the original callback order. Frontend
initialization failure releases the original transform allocation without
dispatching a frontend exit. Algorithm initialization failure invokes the
single configured exit callback, marks the algorithm dying only for
``-EAGAIN``, and releases the original allocation. Creation callers then drop
the still-owned algorithm and module reference. Named lookup treats
``-EAGAIN`` from either lookup or creation as a retryable state and converts a
retry interrupted by a fatal signal into ``-EINTR``.

Destruction first treats null or error-pointer allocation bases as no-ops.
Otherwise Rust selects the deprecated algorithm exit only when no frontend
exit is installed, invokes the frontend exit helper in the retained order,
drops the algorithm and module reference, and performs the final
``kfree_sensitive()`` release. The caller exclusively owns each live
transform, so transform-local concurrency requires no additional reference
count.

Shared layouts
--------------

Rust reads and writes through narrow projections of the retained C layouts:

* ``struct crypto_alg`` for flags, reference owner, algorithm type, extension
  callback, initialization and exit callbacks, name, alignment, and context
  size.
* ``struct crypto_type`` for frontend type masks, transform size, extension
  callback, initialization callback, and frontend context sizing.
* ``struct crypto_tfm`` for algorithm pointer, NUMA node, frontend pointer,
  flags, and selected exit callback.
* ``struct crypto_spawn`` for algorithm, frontend, and dead publication.

These structures cross ``crypto/api.c``, ``crypto/algapi.c``, per-type crypto
frontends, and external modules. Rust retains their exact C ABI and does not
introduce a duplicate transform representation. The helpers project one field,
invoke one existing callback, or execute one retained primitive.

Call composition
----------------

``crypto_alloc_base()`` repeatedly uses the retained algorithm registry and
module-loading lookup. A successful lookup transfers an owned algorithm
reference into ``__crypto_alloc_tfm()``. Creation computes the context size,
allocates and zeroes the transform, records the algorithm pointer, and runs
the selected initialization callback. Failure releases the allocation after
the required exit, and the lookup loop releases the algorithm reference before
retrying or returning an error.

``crypto_alloc_tfm_node()`` applies frontend type and mask normalization in
retained ``crypto_find_alg()`` before entering the same retry and fatal-signal
protocol. Creation places the transform after the frontend-private prefix, so
``frontend->fb`` and the caller both retain the exact embedded transform
address.

``crypto_spawn_tfm()`` and ``crypto_spawn_tfm2()`` first invoke the retained
spawn lookup helper. It takes ``crypto_alg_sem`` for read, validates a live
spawn, acquires an algorithm and module reference, and publishes a moribund
target for shooting outside the lock. The base form validates algorithm flags
against the requested mask before creation; the frontend form passes the
spawn's frontend into transform creation. A failed creation releases the
newly acquired reference without releasing the spawn itself.

Retained helpers
----------------

The package adds 11 unexported helpers with the ``rust_helper_crypto_`` prefix.
Ten live in ``crypto/api.c`` and one lives in ``crypto/algapi.c``. Their shared
header is ``include/linux/crypto-transform-state-rust.h``:

* ``rust_helper_crypto_error_ptr()``,
  ``rust_helper_crypto_is_error()``, and
  ``rust_helper_crypto_error_value()`` project kernel error-pointer encoding.
* ``rust_helper_crypto_fatal_signal_pending()`` reads the current task's fatal
  signal state.
* ``rust_helper_crypto_alloc()``,
  ``rust_helper_crypto_alloc_node()``, ``rust_helper_crypto_free()``, and
  ``rust_helper_crypto_free_sensitive()`` retain zeroed allocation, NUMA,
  sanitizer, clear-on-free, and final-release contracts.
* ``rust_helper_crypto_ctxsize()`` dispatches exact alignment and frontend
  context sizing.
* ``rust_helper_crypto_exit_ops()`` preserves the condition under which the
  deprecated frontend exit callback is invoked.
* ``rust_helper_crypto_spawn_alg()`` retains the read-locked spawn lookup,
  module-reference acquisition, and shooting order for a moribund target.

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production C objects
retain all 11 helpers. Fallback, non-direct KASAN, and C-only C objects contain
none of them. All helpers remain internal kernel symbols.

Failure behavior
----------------

Rust exposes four one-shot KUnit failure gates:

1. ``AllocBase`` rejects base-transform creation before allocation.
2. ``FrontendAlloc`` rejects frontend transform creation before NUMA
   allocation.
3. ``FrontendInit`` rejects frontend initialization after allocation.
4. ``AlgorithmInit`` rejects deprecated algorithm initialization after a
   successful frontend phase.

Each injected path records its stage, returns the expected negative error
pointer, consumes the supplied algorithm reference through the owning spawn
caller, releases every allocated transform, and leaves the registered test
algorithm at its original reference count. Every failure case immediately
performs a successful spawn creation and destruction to prove recovery without
a residual failure token.

KUnit isolation
---------------

``CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST`` registers the
``crypto-transform-state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=crypto-transform-state

The seven cases are:

1. Base allocation, algorithm initialization and exit order, reference
   conservation, and destruction.
2. Direct frontend creation, named frontend allocation, frontend-prefix
   placement, frontend initialization, and frontend exit ownership.
3. Spawn base and frontend creation, flag-mask rejection, dead-spawn rejection,
   reference conservation, and destruction.
4. Failed algorithm and frontend initialization, exit callback ordering,
   ``-EAGAIN`` dying publication, error-pointer tests, and clean repeated
   recovery.
5. Four workers concurrently allocating and destroying base and frontend
   transforms at SMP4.
6. Direct-entry stage observation across all seven production definitions.
7. All four injected failures, rollback cleanup, and recovered creation.

The first five behavior cases also run with the complete C implementation.
The direct-entry and failure cases exist only when the Rust package is
enabled. The focused object is
``lib/tests/test_crypto_transform_state.o``.

Four Rust controls use the ``rust_crypto_transform_state_test_`` prefix. All
control symbols are unexported and exist only in KUnit-enabled configurations.
The four-worker case performs 64 rounds per worker, mixing base and frontend
allocation and destruction, and skips only when fewer than four CPUs are
online.

The exact all-failure selector is:

.. code-block:: text

   kunit.filter_glob=crypto-transform-state.crypto_transform_test_case_failure_rollback

The exact adjacent selector is:

.. code-block:: text

   kunit.filter_glob=hash

It runs the existing ``CONFIG_HASH_KUNIT_TEST`` suite without enabling this
package.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all seven
production entries. Fallback C objects define no package helper, Rust control,
or Rust test bridge. C-only has no Rust migration object. Fallback and
non-direct KASAN Rust objects define no package entry, helper, error pointer,
fatal-signal projection, or test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
five common behavior cases while keeping the package Rust definition absent.

Export and external-module ABI
------------------------------

The seven selected production entries retain their exact GPL-only export
classes and prototypes:

* ``__crypto_alloc_tfm()``.
* ``crypto_alloc_base()``.
* ``crypto_create_tfm_node()``.
* ``crypto_alloc_tfm_node()``.
* ``crypto_destroy_tfm()``.
* ``crypto_spawn_tfm()``.
* ``crypto_spawn_tfm2()``.

All 11 helpers and four Rust controls remain unexported in every build class.
No formal ``vmlinux.symvers`` advertises any helper or control. Existing
algorithm registry, lookup, module-reference, spawn, algorithm-destruction,
and frontend exports retain their existing GPL-only classes and signatures.
External GPL probes link representative exports, while proprietary probes are
rejected for each production entry, helper, control, and GPL-only client.

Risk
----

A reference defect can leak an algorithm or module reference, double-release
it, or publish a dead spawn reference. A failure-order defect can invoke the
wrong frontend or algorithm exit, omit a rollback, mark a recoverable
``-EAGAIN`` result dying, or report a positive value instead of an encoded
error pointer.

A layout or allocation defect can misplace the embedded transform, under- or
over-size the frontend prefix or context, allocate on the wrong NUMA node,
leave sensitive transform contents unreleased, or make direct Rust and C
fallback behavior inconsistent. A boundary defect can expose a private
symbol, retain a public C tail-call adapter, or move lifecycle policy into C.

Exit condition: Remove a retained boundary row only when Rust can own its
layout projection, primitive, or callback contract without changing ordering
or lifetime ownership. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT, and Production directly define all seven production
entries; their C objects retain exactly 11 helpers; Fallback, non-direct KASAN,
and C-only retain all seven complete implementations; and the build, focused,
failure, fallback, adjacent, startup, strict-frame, disassembly,
external-module, lint, documentation, and package gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with
lockdep pass seven cases at SMP4 and six cases plus one expected skip at SMP1.
Auxiliary Fallback-test, C-only-test, and KASAN-test pass five cases at SMP4
and four cases plus one expected skip at SMP1. The 14 focused runs select 86
cases, pass 79, and skip the seven expected SMP1 concurrency cases. The exact
failure selector passes one case at SMP1 and SMP4.

The adjacent frozen ``hash`` suite passes two cases at both CPU counts. All 16
formal startup checks reach only the expected missing-root panic. The runtime
diagnostic audit covers 34 focused, failure, adjacent, and startup logs and
finds no ``WARNING``, ``BUG``, KASAN, KCSAN, Oops, UBSAN, refcount, or lockdep
diagnostic.

KASAN, KASAN Native, and KASAN-test pass strict 2048-byte stack-frame builds
for 11 object instances, and every rebuilt object matches its default-frame
counterpart byte for byte. The final object audit confirms 56 entry instances
with 4115 instructions, 55 helper instances with 719 instructions, 16 isolated
Rust control instances with 181 instructions, and four focused KUnit objects
with 17990 instructions. Every formal ``vmlinux.symvers`` records all seven
production entries as ``EXPORT_SYMBOL_GPL`` and advertises no helper or Rust
control export.

Twenty-four external-module probes cover Native, Fallback, and Production.
Twelve private-symbol probes reject both GPL and proprietary licenses for all
11 helpers and four Rust controls. The other twelve probes confirm that a GPL
module links all seven production entries and ten representative GPL-only
retained exports, while a proprietary module is rejected for each symbol.

The helper and adapter audit confirms 11 declarations, 11 Native and
Production C definitions, and 11 Rust uses with no unreferenced helper, no
outside prefix, no exported helper, seven direct Rust production entries, zero
public C tail-call adapters, and seven complete C fallback and C-only bodies.
The expected ``+980/-0`` C-side change contains the helper additions, fallback
preservation, and KUnit harness with no deletion from the retained C bodies.

Clippy for Native and Production, complete Rustdoc, scoped Rustfmt,
changed-hunk clang-format, ``git diff --check``, strict checkpatch,
commit-email checkpatch, focused Sphinx, and seven negative package gates pass.
Strict checkpatch reports zero errors and warnings after documenting the two
script notifications: ``FILE_PATH_CHANGES`` because MAINTAINERS receives both
new paths, and ``AVOID_BUG`` because the context-sizing helper retains the
original C ``BUG()`` behavior verbatim.
