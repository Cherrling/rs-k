.. SPDX-License-Identifier: GPL-2.0

Native remote process-memory access state
=========================================

Scope
-----

This package moves remote process-memory access policy into native Rust. It
is the fifth production package in Stage I of Wave 6.

The package adds ``CONFIG_RUST_PROCESS_VM_ACCESS_STATE`` as a Rust suboption.
The option depends on the native pidfd package. It defaults to enabled. The
complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``process_vm_rw_pages()``.
* ``process_vm_rw_single_vec()``.
* ``process_vm_rw_core()``.
* ``process_vm_rw()``.

The x86-64 and compat ``process_vm_readv()`` and ``process_vm_writev()``
syscall wrappers remain C ABI shells. Both wrappers enter the Rust
``process_vm_rw()`` entry with the read or write direction selected by Rust.

Rust ownership
--------------

Rust owns these production decisions:

* Request flag validation.
* Local and remote iovec import order.
* Local iterator direction and byte count.
* Remote iovec length classification.
* Maximum remote page-count selection.
* Stack and temporary page-array selection.
* Temporary page-array initialization and release.
* Task reference acquisition and release.
* Address-space access and mm reference release.
* Remote-vector traversal and termination.
* Mmap read-lock scope around remote pinning.
* Remote page-pin batch size.
* Page copy direction, length, and offset progression.
* Dirty publication and unpin order.
* Partial-copy result selection.
* Read, write, compatibility, and failure-result conversion.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The iovec, iterator, task, mm, page, and virtual-memory-area layouts.
* User iovec copying and compatibility-iov conversion.
* Local iovec import and iterator construction.
* Task lookup and mm access primitives.
* Task and mm reference counts.
* Mmap read locking and unlocking.
* Remote page pinning and page-array storage.
* Page-to-iterator and iterator-to-page copying.
* Dirty publication and remote page unpinning.
* Syscall ABI wrappers.
* The complete C fallback.

The package uses five narrow C helpers. The helpers expose the iterator
count, mmap read lock, mmap read unlock, compatibility query, and task
reference release. Rust calls the remaining lower primitives through the
generated kernel bindings.

State behavior
--------------

The top-level entry rejects nonzero flags with ``EINVAL``. It imports the
local vectors in destination order for a read and source order for a write.
An empty local iterator returns zero without importing remote vectors.

Rust imports the remote vectors after the local iterator succeeds. The
compatibility query selects the original native or compat vector layout.
Import and allocation failures release every object imported before the
failure.

For each remote vector, Rust computes the maximum page span. It uses the
fixed stack array when the span is at most 16 pages. Larger spans use a
temporary Rust page array capped at the original maximum user-page count.
Zero remote spans return zero.

Rust acquires a task reference before address-space access. The access error
mapping preserves the original conversion from ``EACCES`` to ``EPERM``.
Remote vectors run in input order while local bytes remain and no earlier
vector failed.

Each remote range pins at most the original maximum user-page count. Rust
holds the mmap read lock only around the pin operation. It uses the returned
lock state to decide whether the unlock is required. The pin result is
limited by the remaining range before copying.

Rust processes every pinned page in order. Read requests copy from the remote
page into the local iterator. Write requests copy from the local iterator
into the remote page. A short page copy with local bytes remaining returns
``EFAULT``.

Rust releases pinned pages after each remote batch. Writes request dirty
publication before the unpin. If any bytes were copied, the partial byte
count replaces a later vector or cleanup result. This preserves the original
short-copy behavior.

The mm and task references are released after vector traversal. Temporary
remote and local arrays are released after the core returns. A failure cannot
retain a task, mm, page array, or page pin.

Failure behavior
----------------

The test controls can inject failures at 13 stages: request validation, local
import, remote import, page count, allocation, task lookup, mm access, vector
traversal, pin, page copy, unpin, partial conversion, and cleanup.

The native suite checks every simulated return and the failure count. It also
drives the large temporary-array path and verifies successful access after
failure controls are cleared.

An unpin failure occurs after the page copy and after the real unpin. The
partial-copy rule therefore returns the 64 copied bytes instead of
``ENOMEM``. The native test asserts this ordering directly.

Focused tests
-------------

``CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST`` adds the
``process_vm_access_state`` suite. The behavior cases run with the native
Rust and C implementations.

The suite covers:

* Remote reads and writes across page boundaries.
* Misaligned remote offsets and consecutive vectors.
* Partial copies after an invalid later remote vector.
* Zero lengths, unknown flags, invalid PIDs, and missing remote vectors.
* The original handling of iovec lengths above ``SSIZE_MAX``.
* A 1025-page request that crosses the temporary-array boundary.
* Native failure controls at all 13 stages.
* Four concurrent workers that read separate remote pages.

Native configurations run six cases. Fallback and C-only configurations run
five behavior cases.

ABI behavior
------------

The four production entries remain unexported. The five helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_PROCESS_VM_ACCESS_STATE=n``.

The public syscall numbers, argument order, return type, read direction,
write direction, compatibility layout, and partial-result ABI remain
unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* An iovec, iterator, task, mm, page, or VMA layout changes.
* User iovec import, compat conversion, or direction selection changes.
* Remote page-count classification or temporary-array limits change.
* Task lookup, mm access, or reference lifetime rules change.
* Mmap lock scope, pin batch size, or pin error handling changes.
* Page copy, dirty publication, or unpin order changes.
* Partial-copy or read and write result conversion changes.
* A production or test symbol becomes exported.
* A helper starts importing a vector, owning a reference, copying a page, or
  forwarding a production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 80 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1 and
  six cases on SMP4.
* Fallback and C-only passed five behavior cases on SMP1 and five behavior
  cases on SMP4.
* Focused KCSAN runs used ``nohz=off``. No focused run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, lock dependency diagnosis, Oops, or
  unexpected panic.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled and no initramfs.
* Adjacent Native SMP4 runs passed ``mm_lifetime`` 6 of 6,
  ``dup_mmap`` 2 of 2, and ``vma_state`` 9 of 9 cases.
* Native ``rust/kernel.o`` defines all four production entries.
  ``mm/process_vm_access.o`` defines the five helpers and the syscall
  wrappers. The x86-64 and compat wrappers directly relocate to the Rust
  entry.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``Module.symvers`` contains no package production, helper, test-control, or
  test-suite export. The Production image contains no package test control.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and strict checkpatch passed. The Rust Sphinx target
  passed with existing warnings outside this package.
