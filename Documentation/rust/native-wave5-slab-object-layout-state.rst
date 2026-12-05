.. SPDX-License-Identifier: GPL-2.0

Wave 5 slab object layout state
===============================

Scope
-----

This package moves slab availability, sensitive free, no-lock free, and bulk
object free into native Rust. It is the sixth production package in Stage E of
Wave 5.

The package adds ``CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE`` as a Rust
suboption. The option depends on ``CONFIG_RUST``, ``CONFIG_SLUB``, and
``CONFIG_RUST_SLAB_OBJECT_FREE``, and defaults to enabled. The original C
definitions remain complete when the option is disabled or Rust is
unavailable.

Direct entries
--------------

The package moves these production entries:

* ``slab_is_available()``.
* ``kfree_sensitive()``.
* ``kfree_nolock()``.
* ``kmem_cache_free_bulk()``.

C callers enter the Rust bodies directly when the option is enabled.
Fallback and C-only configurations retain the original C bodies.

Rust ownership
--------------

Rust owns these production decisions:

* Slab availability comparison result.
* Null and zero-size sensitive-free handling.
* Complete ``ksize()`` range clearing for a sensitive object.
* KASAN unpoison before sensitive clearing.
* Deferred sensitive release after failure injection.
* Null and zero-size no-lock free handling.
* Large-allocation rejection on the no-lock path.
* Memory-cgroup, allocation-tag, KMSAN, and KASAN hook order.
* KASAN pre-free rejection without quarantine.
* Per-CPU sheaf admission versus deferred no-lock release.
* Explicit-cache sheaf versus detached-freelist bulk selection.
* In-place remote and local bulk partition.
* Sheaf batch loops and backend slowpath fallback.
* Remote-object release ordering and slowpath accounting.
* Detached-freelist loop termination.
* Original caller propagation into bulk slab free.

Every selected production entry has a Rust function body. The helpers do not
contain a fallback decision, a forwarding call, or a tail call to the old C
entry.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Slab, cache, page, and detached-freelist layouts.
* Slab state and cache geometry access.
* ``ksize()`` and ``memzero_explicit()``.
* Page-to-slab lookup and page classification.
* Memory-cgroup and allocation-tagging hooks.
* KMSAN and KASAN hook implementations.
* KFENCE, debug, and delayed-reuse processing inside the slab free hook.
* Per-CPU sheaves, barn construction, and sheaf batch transfer.
* Detached-freelist construction.
* Large kmalloc release.
* Deferred per-CPU release primitives.
* SLUB statistics and final slab release primitives.
* Export metadata and the complete C fallback.

The helpers validate one contract, read one field, test one state, invoke one
existing hook, or perform one retained allocator operation. They do not choose
a production result or forward an entry to C.

Sensitive free
--------------

``kfree_sensitive()`` records the external caller before any clearing
operation. The retained ``ksize()`` helper preserves the original sentinel
semantics. A non-zero size causes KASAN to unpoison the complete allocated
range before ``memzero_explicit()`` clears that range.

After clearing, Rust enters the native general free path with the preserved
caller. The object follows the same slab or large-allocation decision as
``kfree()``.

A focused failure checkpoint can stop the release after sensitive clearing.
The object remains owned by the caller for the recovery call.

No-lock free
------------

``kfree_nolock()`` rejects ``NULL`` and ``ZERO_SIZE_PTR``. It classifies the
remaining address through the retained slab lookup.

A non-slab address emits the original large-allocation warning and remains
owned by the caller. A slab object runs the memory-cgroup and allocation-tag
hooks first. KMSAN runs next. Rust then enters KASAN pre-free validation.

A rejected object returns after KASAN pre-free validation. An accepted object
runs KASAN free without quarantine. Rust then selects the per-CPU sheaf fast
path when the slab permits it. A declined fast path enters deferred per-CPU
release.

The no-lock path never uses the debug, KFENCE, or quarantined release hooks
that can require locks. The ordering preserves the original restricted-context
contract.

Sheaf bulk free
---------------

An explicit cache with sheaves uses the sheaf bulk path. Rust samples the
initialization-on-free policy once for the complete batch.

Each object runs the memory-cgroup hook, the allocation-tagging hook, and the
retained slab free hook. An object rejected by the free hook moves to the
unprocessed part of the caller array.

Rust partitions accepted objects in place. Objects that cannot enter a per-CPU
sheaf form a remote prefix. Local objects form a contiguous suffix.

Rust repeatedly transfers local prefixes to sheaves. A full sheaf is replaced
through the retained barn primitive. A declined transfer sends the complete
remaining local range to the backend bulk release and accounts one slowpath
operation per object.

Rust releases the remote prefix last to reduce CPU migration during local sheaf
transfers. It accounts the remote backend release through the same slowpath
statistic.

Detached bulk free
------------------

A general bulk free, or an explicit cache without sheaves, uses detached
freelists. Rust records the external caller once for the complete entry.

The retained builder progressively consumes the object array and returns one
detached freelist. A null slab represents a large allocation already released
by the builder.

A non-null freelist enters the retained SLUB bulk release primitive with the
original cache, slab, freelist, tail, object pointer, count, and caller.
Rust repeats this process until the builder reports an empty array.

Failure behavior
----------------

An injected sensitive-release failure occurs after clearing and before
release. An injected no-lock start failure occurs before any state change. An
injected bulk start failure occurs before hook processing or array
modification.

Each rejected object remains owned by its caller. A later normal call can
complete the release. Test ownership is task-scoped, so unrelated tasks cannot
consume an injected failure.

Focused tests
-------------

``CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST`` adds the
``slab_object_layout_state`` suite. Common cases cover slab availability,
sensitive-free sentinels and clearing, no-lock sentinels and round trip,
large-allocation rejection, empty bulk free, mixed general bulk free, explicit
cache bulk free, and four-worker concurrency.

Native cases also verify sensitive and bulk release failure recovery and the
no-lock start failure. SMP1 runs skip only the concurrency case.

The concurrent case uses four workers. Each worker completes 64 rounds of
general bulk free, no-lock free, sensitive free, and explicit-cache bulk free.

Adjacent tests
--------------

The adjacent matrix runs the slab object allocation, slab object free, slab
cache lifecycle, and layout-state suites through the ``slab_*`` filter. It
runs the SLUB suite separately.

KASAN adds ``SLAB_NO_MERGE`` to every cache with per-object metadata. The
cache lifecycle test now skips its merge case in KASAN configurations because
that policy makes an alias impossible. Native, fallback, C-only, and
PREEMPT_RT configurations still run the merge case.

ABI behavior
------------

``kfree_sensitive()`` and ``kmem_cache_free_bulk()`` remain ordinary exports.
``kfree_nolock()`` remains a GPL-only export. ``slab_is_available()`` remains
unexported. Every helper and test selector remains unexported.

External ordinary and GPL modules probe the production entries. The
production image can run the GPL-only no-lock probe while test selectors are
disabled.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and
LLD 21.1.8. All Rust builds use Rust 1.97.1. QEMU 11.1.3 runs the focused,
adjacent, and production boots.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 9 pass, 1 skip
     - 10 pass
   * - Fallback
     - 8 pass, 1 skip
     - 9 pass
   * - C-only
     - 8 pass, 1 skip
     - 9 pass
   * - KASAN
     - 9 pass, 1 skip
     - 10 pass
   * - PREEMPT_RT with lockdep
     - 9 pass, 1 skip
     - 10 pass

The ten focused boots pass 91 cases with five expected SMP1 concurrency
skips. No focused case fails. KASAN logs contain no sanitizer report. The
PREEMPT_RT lockdep logs contain no lock dependency complaint or suspicious
RCU use. No focused log contains a BUG, Oops, RCU stall, or unexpected panic.

The ten adjacent SMP4 boots pass 208 cases with 15 expected environment
skips. All four slab suites and the SLUB suite pass in every configuration.

The production image disables
``CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST``. It contains no layout-state
test object or selector. ``rust/kernel.o`` defines all four production
entries. A proprietary module imports ``kfree_sensitive()`` and
``kmem_cache_free_bulk()``. A GPL module also imports ``kfree_nolock()``.
Both modules build against Native, fallback, C-only, KASAN, and PREEMPT_RT
with lockdep. Both load and run their production probes in the production
SMP4 image with test selectors disabled.

The three existing exports retain ``EXPORT_SYMBOL()``,
``EXPORT_SYMBOL_GPL()``, and ``EXPORT_SYMBOL()`` classes.
``slab_is_available()``, every helper, and every test selector remain
unexported.

Targeted ``W=1`` builds for the changed helper, SLUB, test, and Rust objects
pass in all five configurations. The C-only build omits the Rust object
target because ``CONFIG_RUST`` is disabled. The changed Rust file passes
rustfmt, Clippy, and Rustdoc. Focused Sphinx, changed-line clang-format, the
Kconfig symbol scan, and ``git diff --check`` pass.

Strict checkpatch reports no errors. It reports the expected path-change
warning because the patch adds files and lists them in ``MAINTAINERS``. It
also reports expected function-call layout checks selected by clang-format.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The slab, cache, page, or detached-freelist layout changes.
* Slab state comparison or cache availability semantics change.
* ``ksize()`` or sensitive clearing semantics change.
* Memory-cgroup, allocation-tagging, KMSAN, KASAN, or KFENCE hook order
  changes.
* Sensitive clear or KASAN unpoison ordering changes.
* No-lock deferred-release policy changes.
* Per-CPU sheaf construction, barn replacement, or batch accounting changes.
* Detached-freelist construction or SLUB bulk release changes.
* The GPL-only export class of ``kfree_nolock()`` changes.
* An unexported production entry or helper becomes exported.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the production entries.
* A fallback or C-only caller starts to use a native helper.
