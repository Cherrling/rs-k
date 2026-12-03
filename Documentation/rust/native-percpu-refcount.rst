.. SPDX-License-Identifier: GPL-2.0

Native Rust percpu_ref() Migration
==================================

Status and scope
----------------

The ``CONFIG_RUST_PERCPU_REFCOUNT`` option selects an experimental native
Rust implementation of the ``percpu_ref()`` state machine and fast paths.
The migration excludes device drivers and does not change any caller-facing
API.

Rust directly defines all seventeen production entry points. The complete C
implementation remains available when the option is disabled.

Rust owns these state transitions:

* Get, tryget, live-tryget, put, mode selection, and final release.
* Initialization, including the initial reference and flags.
* Switching between per-CPU and atomic counting.
* RCU-assisted kill confirmation.
* Exit and backing allocation release.
* Reinitialization and resurrection.

Entry points and state ownership
--------------------------------

The production entry points are:

* ``percpu_ref_get_many()``
* ``percpu_ref_get()``
* ``percpu_ref_tryget_many()``
* ``percpu_ref_tryget()``
* ``percpu_ref_tryget_live_rcu()``
* ``percpu_ref_tryget_live()``
* ``percpu_ref_put_many()``
* ``percpu_ref_put()``
* ``percpu_ref_init()``
* ``percpu_ref_exit()``
* ``percpu_ref_switch_to_atomic()``
* ``percpu_ref_switch_to_atomic_sync()``
* ``percpu_ref_switch_to_percpu()``
* ``percpu_ref_kill_and_confirm()``
* ``percpu_ref_is_zero()``
* ``percpu_ref_reinit()``
* ``percpu_ref_resurrect()``

These functions retain their names and signatures. The nine lifecycle entries
retain their GPL export class. The eight state entries use ordinary exports
because they replace caller-facing inline functions. Rust directly defines
each function. In the native configuration, the original C state machine and
public wrappers are absent from the build.

The Rust state machine uses the existing ``struct percpu_ref`` and
``struct percpu_ref_data`` layouts.  It keeps the existing global switch lock,
RCU callback mechanism, count bias, and confirmation protocol.  It does not
call the original C functions.

Retained C boundary
-------------------

The native ``lib/percpu-refcount.o`` object contains only primitive helpers.
It defines none of the seventeen production functions. The following
operations stay in C because they directly use architecture or kernel
primitives:

* Thin helpers allocate and free per-CPU storage and ``percpu_ref_data``.
* Thin helpers acquire the switch lock and use its wait queue.
* Thin helpers acquire and release RCU read-side critical sections.
* Thin helpers perform per-CPU arithmetic and ``READ_ONCE()``, ``WRITE_ONCE()``,
  release-store, and atomic-long operations.
* Thin helpers sum and clear per-CPU counters.
* Thin helpers register RCU callbacks and recover the enclosing data object.
* Thin helpers report existing warning and underflow diagnostics.

These helpers do not select a mode, decide live admission, test zero, choose a
release callback, or decide a lifecycle transition. Rust implements those
decisions, including asynchronous RCU confirmation and final-release ordering.

Important invariants
--------------------

The global switch lock serializes lifecycle changes except for documented
lockless fast paths.  A non-NULL confirmation callback marks an atomic switch
in progress.  The count bias prevents the atomic counter from reaching zero
before all per-CPU counters are collected.  The release store that restores
per-CPU mode pairs with the ``READ_ONCE()`` in ``__ref_is_percpu()``.

Every get, tryget, and put holds RCU while Rust reads the encoded mode and
uses the corresponding per-CPU or atomic counter. ``percpu_ref_tryget_live()``
rejects a reference after the dead flag becomes visible. A successful
atomic-long decrement to zero selects the callback stored in
``percpu_ref_data``.

The temporary reference acquired during an atomic switch is dropped only after
confirmation.  After the confirmation callback runs, new
``percpu_ref_tryget_live()`` calls must fail.

Validation gate
---------------

The migration unit must pass these checks before integration:

* Native Rust, Rust fallback, and C-only x86_64 builds.
* One-vCPU and four-vCPU runs for every build configuration.
* Generic inline KASAN, lockdep, and PREEMPT_RT builds and boots.
* Every get, tryget, put, and zero-test entry.
* Initialization in per-CPU, atomic, and dead modes.
* Both mode-switch directions and synchronous confirmation.
* Kill confirmation, final release, reinitialization, and resurrection.
* Dead-state rejection and post-confirmation rejection by live tryget.
* Concurrent mode switching with four workers.
* Symbol ownership checks for all seventeen production entry points.
* External module tests for GPL lifecycle and ordinary state exports.
* Rustfmt, Clippy, Rustdoc, focused Sphinx generation, strict checkpatch, and
  ``git diff --check``.

Validation results
------------------

Validation on 2026-12-04 used base commit ``52ebfc512b47``. Five x86_64
configurations were built: native Rust, per-CPU fallback, C-only, generic
inline KASAN, and PREEMPT_RT with lockdep. All configurations used Clang
21.1.8 and LLD 21.1.8. Each configuration passed one SMP1 boot and one SMP4
boot with 8 of 8 cases. The 10 boots executed 80 cases without a failure.

KASAN initialized generic KernelAddressSanitizer. The lockdep image enabled
``PROVE_LOCKING``, ``DEBUG_LOCK_ALLOC``, ``LOCKDEP``, ``DEBUG_SPINLOCK``, and
``DEBUG_LIST``. The PREEMPT_RT image reported ``PREEMPT_RT`` in its kernel
banner. The logs contain no ``WARNING``, ``BUG``, Oops, failed test, kernel
panic, KASAN report, lockdep complaint, or RCU stall.

The eight cases cover basic references, every state entry, dead-state
rejection, single-release dispatch, both mode-switch directions, initial
atomic state, synchronous confirmation, reinitialization, resurrection,
post-confirmation live rejection, and four-worker concurrent switching.

The native SMP4 image also passed adjacent suites: ``percpu_ref`` with eight
cases, ``refcount`` with nine, ``dec_and_lock`` with six, ``kref`` with four,
``kobject`` with 13, and ``lockref`` with four. All 44 cases passed.

In native, ``rust/kernel.o`` defines all seventeen production entry points.
The native ``lib/percpu-refcount.o`` contains only the retained primitive
helpers, export metadata, and none of the seventeen function bodies. The
generated Rust export header records nine ``EXPORT_SYMBOL_GPL`` entries.
``vmlinux.symvers`` also records eight ordinary state exports.

The fallback and C-only images define the complete C implementation in
``lib/percpu-refcount.o``. Their Rust kernel objects contain no public
``percpu_ref_*`` definition.

Native, fallback, and C-only module builds passed modpost. A GPL external
module referenced all nine lifecycle exports. A non-GPL external module
referenced the eight ordinary state exports against native. The fallback
and C-only configurations compiled the same state API inline in a
GPL-compatible module, because their inline RCU paths use GPL-only symbols.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, and
``git diff --check`` passed. Sphinx emitted only the existing
``kernel-docs`` and ``getting_llvm`` cross-directory warnings. Strict
checkpatch reported no errors, warnings, or checks after targeted ignores
for ``EXPORT_SYMBOL`` and function-argument placement.

Review conditions
-----------------

Reopen the C boundary decision if any of these conditions changes:

* Kernel Rust gains safe abstractions for the same per-CPU, RCU, locking, or
  atomic primitives.
* A supported architecture cannot use the retained primitives.
* A helper starts to contain lifecycle policy instead of primitive operations.
* The refcount protocol gains a new state, callback rule, or memory-ordering
  requirement.
* A state entry changes its export class or module resolution rule.
