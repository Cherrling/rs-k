.. SPDX-License-Identifier: GPL-2.0

Wave 6 userfaultfd state
========================

Scope
-----

This optional package moves userfaultfd context lifecycle, feature state,
release, poll, and ioctl admission to Rust.

Rust directly defines these production entries:

* ``new_userfaultfd()``.
* ``userfaultfd_ctx_get()``.
* ``userfaultfd_ctx_put()``.
* ``userfaultfd_features()``.
* ``userfaultfd_is_initialized()``.
* ``userfaultfd_wp_async_ctx()``.
* ``userfaultfd_rwp_async_ctx()``.
* ``userfaultfd_api()``.
* ``userfaultfd_release()``.
* ``userfaultfd_poll()``.
* ``userfaultfd_ioctl()``.

C callers enter the Rust bodies directly when
``CONFIG_RUST_USERFAULTFD_STATE`` is enabled. The complete C implementation
remains available when the option is disabled.

All eleven entries are unexported. Helpers, test controls, and the KUnit suite
also remain unexported.

Ownership
---------

Rust owns context construction. Construction validates the shared fd flags,
obtains the current address space, initializes the initial reference and
map-changing state, and publishes the file and descriptor in order.

Rust owns construction failure handling. Allocation failure, file creation
failure, descriptor allocation failure, and fd publication failure leave no
context reference or address-space reference behind.

Rust owns context reference acquisition and final release. The final reference
checks the retained waitqueue invariants, drops the address-space reference,
and frees the context.

Rust owns feature reads and API initialization. ``UFFDIO_API`` is the only
initializer of the context feature word. Rust validates the API version,
privileged fork events, asynchronous feature dependencies, and the available
architecture feature set before the one-time exchange.

Rust owns file release ordering. Release marks the context released, removes
VMA registration, wakes pending faults, events, and poll waiters, then drops
the initial context reference.

Rust owns poll readiness. Poll registers the fd waitqueue, checks API
initialization and nonblocking mode, executes the retained ordering barrier,
and reports pending faults or events.

Rust owns ioctl admission and dispatch. Every command except ``UFFDIO_API``
requires one successful API negotiation. A retained helper decodes the exact
ioctl number, direction, type, and size. Rust selects the operation body from
that decoded kind.

Rust retains 45 narrow C helpers. They perform one allocation, reference,
file-table, user-copy, feature conversion, poll, wake, or operation-body
adapter step. No helper selects construction order, reference ownership,
feature acceptance, release order, or ioctl operation.

C retains the following boundaries:

* The ``struct userfaultfd_ctx`` layout.
* Anonymous-inode, file, fd-table, and slab-cache primitives.
* Waitqueues, refcounts, rwsems, atomics, poll tables, and memory barriers.
* User copies and the ``uffdio_api`` ABI layout.
* VMA registration, unregistration, iteration, and invalidation.
* Page-table, reverse-map, folio, and fault-delivery operations.
* UFFDIO copy, zeropage, move, write-protect, continue, poison, and
  read-write-protect operation bodies.
* Runtime feature draining and toggling in the retained set-mode operation.
* Process-exit and mm teardown callbacks.
* The complete C fallback.

Concurrency and lifetime
------------------------

The file owns the initial context reference. Fault paths, fork events, remap
events, and unmap events acquire additional references before they leave their
protecting lock or RCU contract.

The final reference cannot race with waitqueue users. Rust checks the retained
waitqueue lock and active-state diagnostics before dropping the mm and freeing
the slab object.

The context feature word uses ``READ_ONCE`` for lockless readers. API
initialization uses the retained compare-exchange from zero so later API calls
cannot replace negotiated features.

Release removes every registration before it wakes faults. This prevents a new
fault from joining a queue that release is about to flush.

The Rust create, API, release, poll, and ioctl entries are not inlined. Their
symbols remain visible for source-ownership and disassembly checks.

Focused tests
-------------

``CONFIG_USERFAULTFD_STATE_KUNIT_TEST`` registers the ``userfaultfd-state``
suite.

The suite has six cases:

1. Null context behavior and invalid creation flags.
2. Context creation, nonblocking poll, release, and fd ownership.
3. One-time API negotiation and duplicate negotiation rejection.
4. A held context reference across fd release.
5. One-shot construction and API failure injection, stage bounds, and reset.
6. Four concurrent reference acquire and release workers.

SMP1 runs five cases and skips the concurrency case. SMP4 runs all six cases.

Validation
----------

The validation matrix uses eight ``LLVM=1 W=1`` configurations:

* Native.
* Fallback.
* C-only.
* KASAN fallback.
* KASAN native.
* KCSAN.
* PREEMPT_RT with lockdep.
* Production.

Native, KASAN native, KCSAN, and PREEMPT_RT run the focused suite at SMP1 and
SMP4. These eight boots pass 44 cases and skip four expected SMP1 concurrency
cases. KCSAN also runs two additional SMP1 and SMP4 stability rounds. These
four boots pass 22 cases and skip two expected SMP1 concurrency cases.

All seven test configurations run the ``anon_page_fault``,
``write_protect_fault``, and ``process_vm_access_state`` adjacent suites at
SMP1 and SMP4. These 14 boots pass 284 cases with no failures.

Native configurations define all eleven production entries in
``rust/kernel.o``. The native C object retains the helpers and no selected
production entry. Fallback and C-only configurations retain the complete C
implementation.

``Module.symvers`` contains no production, helper, test-control, or suite
symbol. A module ABI probe rejects imports of all eleven production entries.

Production runs with KUnit disabled. SMP1 and SMP4 reach the expected
missing-root-filesystem panic without a package diagnostic.

KCSAN runs with ``nohz=off``. Rustfmt, Native and Production Clippy, Rustdoc,
Sphinx, changed-line clang-format, strict checkpatch, and ``git diff --check``
pass.

Risks
-----

The construction risk is a descriptor that outlives an mm it did not retain or
a failed publication that leaks the initial context reference.

The reference risk is a final context free while a fault, event, or waitqueue
entry still uses it.

The negotiation risk is a partially written feature word or a later API call
that replaces the one-time feature set.

The release risk is a new registration after VMA cleanup or a wake that runs
after the context is freed.

The dispatch risk is acceptance of the wrong ioctl direction, type, or size,
or execution of an operation before API initialization.

The exit condition is one native definition for every selected entry, a
complete C fallback, balanced context ownership, and a clean focused, adjacent,
diagnostic, symbol, ABI, documentation, and production boot matrix.
