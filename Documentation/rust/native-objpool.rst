.. SPDX-License-Identifier: GPL-2.0

Native Rust object pools
========================

Status and scope
----------------

The ``CONFIG_RUST_OBJPOOL`` option selects native Rust implementations of
all object-pool public entry points. They cover pop, push, initialization,
forced release, outstanding-object drop, and normal finalization.

The option depends on ``CONFIG_RUST``. The complete C implementation remains
available when the Rust option is disabled or ``CONFIG_RUST`` is disabled.

Rust owns the lock-free pop and push paths and the lifecycle operations around
them.

Entry points and ownership
--------------------------

Rust directly defines these public GPL interfaces:

* ``objpool_pop()``

* ``objpool_push()``

* ``objpool_init()``

* ``objpool_free()``

* ``objpool_drop()``

* ``objpool_fini()``

Rust owns:

* Input limits and alignment.

* Ring capacity calculation.

* CPU topology traversal and object distribution.

* Slot allocation sizing and zeroing.

* Object initialization callback dispatch.

* Partial-initialization cleanup.

* Initial reference-count conversion.

* Outstanding-object reference drops.

* Drain and forced-release selection.

* Final cleanup callback selection.

* Ring head and tail movement.

* Short-sequence checks and retries.

* Reserved-entry publication and queue traversal.

The native C object retains no definition of these six entry points. The
four lifecycle entries retain their historical ``EXPORT_SYMBOL_GPL`` class.
The two former inline entries become ``EXPORT_SYMBOL_GPL`` exports in native
builds.

Retained C boundaries
---------------------

The packed ``objpool_slot`` and ``objpool_head`` layouts remain in C in
``include/linux/objpool.h``. C and Rust access the same per-CPU pointer array,
ring sequence fields, reference count, callbacks, and allocation flags.

C helpers in ``lib/objpool.c`` retain:

* CPU count and possible-CPU queries.

* Current raw CPU identity.

* IRQ-state save and restore.

* CPU-local slot allocation and release.

* ``vmalloc`` and ``kmalloc`` selection.

* ``kvfree`` release.

* ``refcount_t`` transitions.

* The one-time overrun warning site.

Their declarations are in ``include/linux/objpool-rust.h``. These helpers do
not select lifecycle policy, object distribution, callback order, ring
position, entry publication, or the release decision.

Important invariants
--------------------

A request must contain one or more objects and must not exceed
``OBJPOOL_NR_OBJECT_MAX``. The object size must be positive and must not
exceed ``OBJPOOL_OBJECT_SIZE_MAX``. A rejected request leaves the pool
metadata unchanged.

The object size is aligned to the size of an unsigned long. The ring capacity
is the next power of two. The capacity and all allocation-size arithmetic
must fit the destination types.

Objects are assigned to possible CPUs in CPU-ID order. Each slot contains the
packed header, a pointer array with one entry for each capacity unit, and the
object storage for that CPU. The complete allocation is zeroed before
publication.

The optional object initialization callback runs once for each object before
the object becomes visible. A callback failure stops initialization. Rust
then frees the current slot and all earlier slots. The cleanup callback does
not run for a partially initialized pool.

The initial reference count is the number of allocated objects plus one
reference for the pool itself. Each ``objpool_drop()`` consumes one
outstanding-object reference. The final drop releases the pool.

Pop visits possible CPUs in wrap order from the current raw CPU. A slot head
load uses acquire ordering. The original empty check and gap check observe
``last`` separately. Rust preserves both observations.

The selected entry is loaded before a release compare-exchange advances the
head. Push reserves the tail with an acquire compare-exchange, stores the
reserved entry, and publishes ``last`` with release ordering. Sequence
arithmetic is unsigned and can wrap.

``objpool_fini()`` counts the pool reference, pops every free object, and
subtracts the complete count. The pool is released only when no outstanding
objects remain. ``objpool_free()`` releases the slots directly and then runs
the cleanup callback.

The pool clears ``__GFP_ZERO`` before allocation because slot zeroing is part
of the lifecycle contract. ``GFP_ATOMIC`` allocation uses the slot allocator
without a direct ``vmalloc`` attempt.

Validation gate
---------------

The unit must pass these checks before integration:

* Native Rust builds and boots with one and four CPUs.

* Rust fallback builds with ``CONFIG_RUST_OBJPOOL=n``.

* C-only builds with ``CONFIG_RUST=n``.

* Native Rust builds with KASAN and PREEMPT_RT with lockdep.

* Parameter, layout, callback, drain, drop, forced-release, partial-failure,
  atomic-allocation, and four-worker concurrent tests.

* Pop and push integration through a real objpool consumer.

* Native, fallback, and C-only object-pool stress modules.

* Symbol placement and GPL export checks in every build class.

* External module linkage for all six public entries.

* Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
  ``git diff --check``.

Validation results
------------------

Validation on 2026-12-04 used base commit
``de6fdacfb58d``. All runs used x86_64 QEMU,
``CONFIG_SMP=y``, ``CONFIG_KUNIT=y``, and
``CONFIG_OBJPOOL_KUNIT_TEST=y``.

================  ============================================================
Build             Result
================  ============================================================
Native SMP1       KUnit 8 of 8
Native SMP4       KUnit 8 of 8 and stress module passed 10 cases
Fallback SMP1     KUnit 8 of 8
Fallback SMP4     KUnit 8 of 8 and stress module passed 10 cases
C-only SMP1       KUnit 8 of 8
C-only SMP4       KUnit 8 of 8 and stress module passed 10 cases
KASAN SMP1        KUnit 8 of 8
KASAN SMP4        KUnit 8 of 8
PREEMPT_RT SMP1   KUnit 8 of 8
PREEMPT_RT SMP4   KUnit 8 of 8
================  ============================================================

The KUnit suite covered invalid parameters, aligned object size, capacity and
reference count, initialization callbacks, pop and push, synchronous drain,
outstanding-object drop, forced release, partial-initialization failure,
atomic allocation, and four-worker concurrent pop and push.

The existing ``test_objpool.ko`` stress module covered ten synchronous,
interrupt, asynchronous, overrun, slab, and ``vmalloc`` cases. The overrun
cases intentionally recorded expected misses. Every case reported a zero
kmalloc difference and a zero vmalloc difference. The stress ranges contained
no BUG, warning, Oops, KASAN report, kernel panic, or RCU stall.

The stress module returns ``-EAGAIN`` after it completes. Initramfs
``insmod`` therefore reports status 11 by design.

The native SMP4 run with ``CONFIG_KRETPROBE_ON_RETHOOK=y`` passed the
adjacent ``kprobes_test`` suite with 7 of 7 cases. This exercised the rethook
objpool consumer.

The native ``rust/kernel.o`` defined all six public entry points. The native
``lib/objpool.o`` defined only the retained helpers. The fallback and C-only
``lib/objpool.o`` objects defined the four out-of-line public entry points and
compiled pop and push inline.

Native ``Module.symvers`` recorded all six symbols with
``EXPORT_SYMBOL_GPL``. Fallback and C-only files recorded the four
out-of-line symbols because pop and push compiled inline. An external GPL
module built against each configuration and referenced all six symbols. It
imported all six in native and the four out-of-line symbols in fallback and
C-only. Module post-processing reported no warning.

The KASAN run used LLVM. Its build reported an existing Maple Tree objtool
``NORETURN`` warning that does not reference objpool. No objpool report
appeared in the boot log.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
``git diff --check`` passed.

Review conditions
-----------------

Reopen the retained C boundary decision if any of these conditions changes:

* The ``objpool_head`` or ``objpool_slot`` layout changes.

* The packed ring encoding, sequence arithmetic, or publication order
  changes.

* The allocation fallback, CPU topology, or callback ABI changes.

* ``refcount_t`` changes its lifecycle or memory-ordering contract.

* Kernel Rust gains safe direct interfaces for the retained primitives.

* Measurements show that the helper calls cause an unacceptable pop or push
  regression.
