.. SPDX-License-Identifier: GPL-2.0

Wave 5 VMA construction and flag state
======================================

Scope
-----

This package moves VMA construction and typed VMA flag transitions into native
Rust. It is the second production package in Stage E of Wave 5.

The package adds ``CONFIG_RUST_VMA_STATE`` as a Rust suboption. The option
depends on ``CONFIG_RUST`` and ``CONFIG_MMU``, and defaults to enabled. The
original C inline definitions remain complete when the option is disabled or
Rust is unavailable.

Direct entries
--------------

The package moves these production entries:

* ``vma_init()``.
* ``vm_flags_init()``.
* ``vm_flags_reset()``.
* ``vma_flags_reset_once()``.
* ``vm_flags_set()``.
* ``vm_flags_clear()``.
* ``__vm_flags_mod()``.
* ``vm_flags_mod()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations keep the original inline definitions.

Rust ownership
--------------

Rust owns these production decisions:

* Zeroing the complete VMA object.
* Assignment of the address space and dummy operations pointers.
* The order of anonymous-chain initialization and VMA lock initialization.
* The soft-dirty support diagnostic before initial or reset flag publication.
* The complete-word flag clear and first-word flag publication order.
* The one-shot first-word update and remainder copy in
  ``vma_flags_reset_once()``.
* VMA write-lock admission before set, clear, and locked modification.
* The write-lock assertion required by full flag reset.
* Set, clear, and modify arithmetic for the typed flag word.
* The detached, lock-free modification path.

The eight production entries are Rust functions. Their construction sequence
and flag decisions are not test-only models.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``struct vm_area_struct`` and the tagged ``struct vma_flags`` layout.
* The anonymous list and per-VMA lock primitives.
* The VMA write-lock admission and assertion primitives.
* The soft-dirty architecture predicate and diagnostic primitive.
* The mutable and immutable bitmap address helpers.
* The ``WRITE_ONCE`` first-word helper.
* The ``vma_dummy_vm_ops`` object.
* Ordinary export metadata and the complete inline fallback.

Nine narrow helpers initialize one object, call one lock or diagnostic
primitive, expose one bitmap address, or perform one fixed ``WRITE_ONCE``.
They do not initialize a VMA, select a flag transition, choose a lock path,
order a reset, or forward a production entry to C.

State behavior
--------------

``vma_init()`` clears every byte of the destination VMA, installs the address
space and dummy operations pointers, initializes the anonymous chain, and
initializes the per-VMA lock. This matches the original field and lock order.

``vm_flags_init()`` checks the soft-dirty contract, clears every complete flag
word, and publishes the supplied value in the first word.

``vm_flags_reset()`` checks the soft-dirty contract before it asserts the VMA
write lock. It then clears all flag words and publishes the new value.

``vma_flags_reset_once()`` reads the first source word, uses the retained
``WRITE_ONCE`` helper for the destination first word, and copies every
additional word normally. The write-lock contract remains the caller's
responsibility, as it was in C.

``vm_flags_set()``, ``vm_flags_clear()``, and ``vm_flags_mod()`` call the VMA
write-lock admission primitive before changing the first flag word.
``vm_flags_clear()`` preserves the soft-dirty diagnostic before lock
admission.

``__vm_flags_mod()`` applies the set and clear masks without lock admission.
The caller must provide a detached VMA or prove that no other user exists.

Focused tests
-------------

``CONFIG_VMA_STATE_KUNIT_TEST`` adds the ``vma_state`` suite. Common cases
cover construction fields, flag initialization, full reset, one-shot reset,
locked and unlocked modification, and a four-worker concurrency case.

Native cases add exact counters for all sixteen Rust stages and one-shot
failure injection. SMP4 exercises four workers that perform 1000 independent
VMA construction and flag-update cycles each. SMP1 configurations skip the
concurrency case.

ABI behavior
------------

Native builds define all eight entries in Rust. The entries were inline in C
before this package, so they now use ordinary ``EXPORT_SYMBOL`` records. C
emits the export records without defining the functions.

Proprietary modules resolve all eight entries in the Native, KASAN, and
PREEMPT_RT with lockdep build classes. Test controls and retained helpers are
not ordinary production exports.

Validation record
-----------------

The package was validated on 2026-12-05 against baseline
``da37dc518535144d3533231bd1beca8b874f7872``. Native, fallback, and C-only
builds used GCC 16.2.0. KASAN and PREEMPT_RT with lockdep used Clang and LLD
21.1.8. All builds used Rust 1.97.1 and QEMU 11.1.3.

The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 8 pass, 1 skip
     - 9 pass
   * - Fallback
     - 6 pass, 1 skip
     - 7 pass
   * - C-only
     - 6 pass, 1 skip
     - 7 pass
   * - KASAN
     - 8 pass, 1 skip
     - 9 pass
   * - PREEMPT_RT with lockdep
     - 8 pass, 1 skip
     - 9 pass

The ten focused boots pass 77 cases with five expected SMP1 concurrency skips.
No case fails. The KASAN logs contain no KASAN report. The PREEMPT_RT lockdep
logs contain no lock dependency complaint or suspicious RCU use. No focused
boot contains a ``BUG``, Oops, RCU stall, or unexpected panic.

The Native SMP4 image also passes these adjacent suites:

* ``copy_mm``, 5 of 5 cases.
* ``exit_mmap``, 2 of 2 cases.
* ``dup_mmap``, 2 of 2 cases.
* ``vma_unmap``, 1 of 1 case.
* ``write_protect_fault``, 9 of 9 cases.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define all eight
entries. Fallback and C-only configurations compile the original inline
bodies at call sites and emit no native export records for these entries.
Each Native linked image has one strong definition of each entry.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list all eight entries
as ordinary ``EXPORT_SYMBOL`` records. Proprietary external module probes
import all eight entries. A production Rust object built with the test option
disabled contains the eight production entries and no
``rust_vma_state_test_*`` selector.

Disassembly shows all eight entries in ``rust/kernel.o``. The VMA initializer
zeros the object, installs fields, initializes the list, and initializes the
lock in the expected order. The flag entries write the typed bitmap directly
without a C forwarding body.

Targeted ``W=1`` builds for the changed Rust, helper, and test objects pass in
all five configurations. Full builds also pass. The changed Rust file passes
``rustfmt --check``. Clippy, Rustdoc, changed-line clang-format, and
``git diff --check`` pass. Focused Sphinx completes with pre-existing
cross-reference warnings outside this package.

Strict checkpatch reports zero errors and nine reviewed warnings. Seven
warnings apply to the existing Rust export aggregation pattern. One warning
applies to the changed pre-existing VMA typedef. One warning is the generic
new-file inventory notice.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The VMA object layout, typed flag layout, or storage alignment changes.
* VMA construction adds a field or changes field, list, or lock order.
* The soft-dirty predicate or diagnostic ordering changes.
* The bitmap no longer consists of complete ``BITS_PER_LONG`` words.
* The first-word one-shot write contract changes.
* VMA write-lock or assertion semantics change.
* A helper starts forwarding a production entry to C.
* Rust stops defining one of the eight production entries.
* A fallback or C-only caller starts to use a native state symbol.
* The ordinary export class changes.
