.. SPDX-License-Identifier: GPL-2.0

Wave 5 refcount fast-path state
===============================

Scope
-----

This package moves the remaining basic ``refcount_t`` state operations from
inline C to native Rust. It extends the existing Rust saturation state machine
with state stores, release publication, and atomic observation.

The package contains three direct production entries:

* ``refcount_set()``
* ``refcount_set_release()``
* ``refcount_read()``

Rust calls the shared architecture atomic helpers and owns the selection of
each operation and its memory ordering. In the native configuration,
``include/linux/refcount.h`` declares these entries as out-of-line functions.
Callers enter Rust directly. There is no C forwarding wrapper.

Entry ownership
---------------

``refcount_set()`` performs a relaxed atomic store. The caller must already
own a valid object and must not publish access through this operation when
release ordering is required.

``refcount_set_release()`` performs a release atomic store after object
initialization. An acquire operation on the published reference must observe
all initialization before the store. This path also supports memory reuse
under ``SLAB_TYPESAFE_BY_RCU``.

``refcount_read()`` performs an atomic observation. A count value does not
transfer ownership. The caller must hold a reference or use the read under
the object lifetime rules that protect the object.

The three entries use ordinary exports. The existing eleven increment,
decrement, saturation, and lock entries retain their ordinary exports.
Modules can call the formerly inline state API without new symbol resolution
failures or a GPL-only dependency.

Retained boundary
-----------------

``rust/kernel/refcount_core.rs`` owns the production function bodies. It also
owns the existing saturation state machine.

``lib/refcount.c`` retains these primitive helpers:

* Atomic read, relaxed write, and release write.
* Compare-exchange, fetch-add, and fetch-sub operations.
* Relaxed, acquire, and release ordering.
* The acquire barrier after a control dependency.
* Mutex, spinlock, and IRQ-save operations.
* Warning and saturation diagnostic sites.

The atomic helpers do not choose a count value, store ordering, saturation
result, or locking result. Rust makes those decisions.

Native builds exclude the three C inline definitions through
``CONFIG_RUST_REFCOUNT``. Fallback and C-only builds retain the complete inline
C implementation. The shared ``refcount_t`` layout, constants, and saturation
enumeration remain unchanged.

Failure behavior
----------------

The three selected entries contain no allocation, lock acquisition, or
recoverable error branch. They cannot roll back a successful state store.
Failure injection and rollback tests do not apply to these operations.

The release publication test covers the relevant interleaving risk. Four
workers wait for a new object to become visible, acquire a reference through
``refcount_inc_not_zero_acquire()``, and validate initialized payload data.

Validation gate
---------------

The package must pass these checks:

* Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep.
* SMP1 and SMP4 boots for every configuration.
* Focused KUnit and four-worker release publication.
* Native adjacent refcount, kref, lockref, dec-and-lock, and kobject suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly review of the selected entries.
* Rustfmt, Clippy, rustdoc, focused Sphinx, ``W=1``, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The ten production boots passed all nine cases, for 90 passing cases. No log
contains a KASAN report, lockdep complaint, ``BUG``, Oops, warning, or failed
test. The native SMP4 image also passed 40 adjacent cases.

Native ``rust/kernel.o`` defines all three new entries and all eleven existing
entries. Native ``lib/refcount.o`` does not define any of the fourteen entries.
Fallback and C-only objects contain no Rust refcount entry.

Native, fallback, and C-only module builds passed modpost. A non-GPL external
module linked all fourteen ordinary exports in native. A second module linked
all six original ordinary exports in fallback and C-only.

All five targeted ``W=1`` builds passed. Rustfmt, Clippy, Rustdoc, focused
Sphinx, clang-format, strict checkpatch, and ``git diff --check`` passed.
Sphinx reported only the existing cross-directory ``kernel-docs`` reference
warning.

Disassembly shows that ``refcount_set()``, ``refcount_set_release()``, and
``refcount_read()`` tail-call their retained atomic helpers. The compiler
folds ``refcount_read()`` and ``kref_read()`` to one address, and each alias
keeps its own symbol ownership.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* ``refcount_t`` layout or saturation encoding changes.
* A C store helper starts to select ordering or a count value.
* Rust gains reviewed abstractions for the same atomics and barriers.
* A supported architecture cannot provide the retained store helpers.
* A state entry changes its export class or module resolution rule.
* Memory reuse requires a different publication protocol.
