.. SPDX-License-Identifier: GPL-2.0-only

Native slab cache lifecycle
===========================

Introduction
------------

``CONFIG_RUST_SLAB_CACHE_LIFECYCLE`` selects native Rust for the SLUB cache
creation, merge, destruction, and shrink boundary. The option depends on Rust
and SLUB.

Rust directly defines three production symbols:

* ``__kmem_cache_create_args()``
* ``kmem_cache_destroy()``
* ``kmem_cache_shrink()``

All three symbols retain their ordinary ``EXPORT_SYMBOL()`` class.

Ownership boundary
------------------

Rust owns these decisions:

* Debug flag normalization or retention.
* Sheaf capacity admission and no-merge policy.
* Cache name, object size, duplicate name, and permitted flag validation.
* Memory-cgroup accounting eligibility.
* Invalid usercopy range fallback and diagnostic selection.
* Custom free-pointer bounds, placement, and alignment admission.
* Hardware cache-line alignment, architecture minimum alignment, and explicit
  alignment composition.
* Merge-compatible cache selection, alias publication, reference acquisition,
  and alias object geometry.
* Name duplication and every cache construction rollback.
* Fatal and warning policy for failed creation.
* Reference-based destruction and early return for shared caches.
* KASAN, RCU, deferred-work, CPU hotplug, and slab-lock ordering.
* Cache unlink, sysfs and debugfs teardown, backend shutdown, and final
  release.
* Shrink invocation and shrink failure propagation.

C retains these primitives:

* Slab page, freelist, per-CPU sheaf, cache, and node layouts.
* Slab metadata allocation and the SLUB backend creation, shutdown, and shrink
  algorithms.
* Cache list, slab mutex, CPU hotplug, RCU, deferred-work, KASAN, sysfs, and
  debugfs primitives.
* Debug option parsing, architecture alignment values, memory-cgroup state,
  and slab state.
* The original export metadata.

The helper ABI is in ``include/linux/slab-cache-lifecycle-rust.h``. Helpers
expose layout fields and perform narrow primitive operations. They do not
define a production slab cache entry.

Cache creation
--------------

``__kmem_cache_create_args()`` first removes or activates debug flags according
to the selected slab debug configuration. A non-zero sheaf capacity makes the
cache unmergeable.

Rust then acquires ``slab_mutex`` and validates the name, object size, and
permitted flags. It adds memory-cgroup accounting eligibility when needed.
Invalid usercopy regions warn once and reset both user-copy fields.

A custom free-pointer offset is accepted only when the offset is inside the
object, is aligned for the backend free-pointer type, and the cache is
RCU-safe or has a constructor.

Rust searches the cache list in reverse order for a merge target. The target
must have compatible merge-same flags, compatible alignment, enough geometry,
and no constructor, user-copy region, permanent no-merge flag, or bootstrap
reference.

An accepted target receives a sysfs alias, one reference, and the maximum
requested object size and aligned in-use size. The original cache pointer is
returned.

Without a merge target, Rust duplicates the name and computes the final
alignment. It allocates zeroed cache metadata, asks the SLUB backend to build
the cache, and publishes the cache with one reference and a list link.

Allocation of the duplicated name, metadata allocation, and backend
construction can fail by injection. A failed metadata allocation returns
``-ENOMEM``. A failed backend construction releases the metadata, frees the
duplicated name, and returns the backend error. No partially built cache
becomes visible.

Cache destruction
-----------------

``kmem_cache_destroy()`` accepts a null cache as a no-op. A live cache first
waits for cache-specific ``kvfree_rcu()`` work. An RCU-debugged type-safe cache
waits for an RCU grace period before continuing. Rust then waits for deferred
kmalloc and kfree work.

Rust takes CPU hotplug read protection and ``slab_mutex``. A non-final
reference is decremented and the cache remains live. The final reference enters
KASAN cache shutdown and SLUB backend shutdown while both global protections
remain held.

Rust reports a backend shutdown failure, unlinks the cache, samples sysfs
readiness under the lock, and releases both global protections before external
teardown. Sysfs unlink and debugfs release run outside the slab lock.

A backend shutdown failure leaves cache storage intact and returns after the
unlink and external teardown. A successful ordinary type-safe cache waits for
one RCU grace period before final cache and metadata release.

Cache shrinking
---------------

``kmem_cache_shrink()`` enters the retained KASAN shrink hook and SLUB empty
slab reclamation algorithm. Rust owns the public entry and returns the backend
result without changing its zero or non-zero contract.

Focused KUnit
-------------

``CONFIG_SLAB_CACHE_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/slab_cache_lifecycle_kunit.c``. Native Rust runs ten cases by
default. A DEBUG_VM build runs eleven cases. Fallback and C-only configurations
run seven cases.

The cases cover:

* Cache creation, object allocation, shrinking, and final destruction.
* Independent ``SLAB_NO_MERGE`` caches and constructor-related unmergeability.
* Hardware cache-line and explicit alignment.
* Invalid flags and custom free-pointer rejection.
* Null destruction.
* Compatible cache merging and alias reference retention.
* Name and backend construction failure injection.
* Destroy and shrink failure injection with recovery.
* DEBUG_VM null-name and object-size rejection.
* Four concurrent cache lifecycle workers.

Validation
----------

These configurations pass SMP1 and SMP4 KUnit boots:

=================================  ==========================  =============
Configuration                      Features                    Cases
=================================  ==========================  =============
Native                             lockdep                     10 of 10
Rust fallback                      lockdep                     7 of 7
C-only                             lockdep                     7 of 7
KASAN                              lockdep                     7 of 7
PREEMPT_RT                         lockdep                     10 of 10
DEBUG_VFS                          PREEMPT_RT                  10 of 10
DEBUG_VM                           Native Rust                 11 of 11
=================================  ==========================  =============

Every test run powers down normally.
A Native ``CONFIG_SLUB_DEBUG=n`` object build also passes.

Native ``rust/kernel.o`` defines all three entries. Native
``mm/slab_common.o`` defines none of them. Fallback and C-only objects retain
the complete C implementations.

Native and fallback ``Module.symvers`` preserve three ordinary exports.
External GPL and proprietary modules link all three entries.

Rustfmt, Rustfmt check, Clippy, Rustdoc, focused Sphinx, strict checkpatch,
the ``W=1`` build, and ``git diff --check`` pass. Reverse disassembly shows the
Rust creation, merge, rollback, destruction, and shrink policy.

Risk and reopening conditions
-----------------------------

A wrong admission or merge decision can publish an invalid cache, merge
incompatible object layouts, or leak a duplicated name or metadata object. A
wrong destruction order can unlink a live cache, release KASAN-quarantined
objects, miss deferred work, or free slab pages before an RCU grace period.

A wrong shrink decision can report empty storage that still has objects.
Concurrent creation and destruction require the list, reference, and
publication transitions to remain under the original protections.

Reopen this boundary if cache or slab metadata layouts, merge flag semantics,
alignment rules, sheaves, free-pointer placement, usercopy checks,
memory-cgroup accounting, KASAN, RCU, deferred work, sysfs, debugfs, export
metadata, or SLUB creation, shutdown, or shrink algorithms change.
