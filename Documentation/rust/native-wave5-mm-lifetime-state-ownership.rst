.. SPDX-License-Identifier: GPL-2.0

Wave 5 address-space flag state ownership
=========================================

Scope
-----

This package moves address-space flag observation, atomic exchange,
publication, and complete clearing into native Rust. It is the first
production package in Stage E of Wave 5.

The package adds ``CONFIG_RUST_MM_LIFETIME_STATE`` as a Rust suboption. The
option depends on ``CONFIG_RUST`` and ``CONFIG_MMU``, and defaults to enabled.
The original C inline definitions remain complete when the option is disabled.

Direct entries
--------------

The package moves these production entries:

* ``mm_flags_test()``.
* ``mm_flags_test_and_set()``.
* ``mm_flags_test_and_clear()``.
* ``mm_flags_set()``.
* ``mm_flags_clear()``.
* ``mm_flags_clear_all()``.

C callers enter the Rust bodies directly when the option is enabled. Fallback
and C-only configurations keep the original inline definitions.

Rust ownership
--------------

Rust owns these production decisions:

* Flag observation through the architecture bit-test primitive.
* Atomic test-and-set and test-and-clear exchange selection and results.
* Non-returning set and clear publication.
* Complete iteration over every bitmap word during initial clearing.
* The compile-time bitmap size check and complete-word iteration bound.

The six production entries are Rust functions. The bitmap loop and every
operation selection are production code, not test-only models.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* ``struct mm_struct``, its flag bitmap layout, and private storage name.
* The narrow mutable and immutable bitmap address helpers.
* Architecture bit-test, test-and-set, test-and-clear, set, and clear
  primitives.
* Atomic ordering, instrumentation, and architecture memory barriers.
* Ordinary export metadata and the complete inline fallback.

The two address helpers expose a live bitmap pointer. The five single-bit
helpers expose one architecture primitive. They do not select a flag
transition, perform a test-and-exchange result decision, control the complete
clear loop, or publish a fallback entry.

State behavior
--------------

``mm_flags_test()`` reads the selected bit without changing the bitmap.

``mm_flags_test_and_set()`` and ``mm_flags_test_and_clear()`` return the
previous state from the architecture atomic exchange. Concurrent callers on
one flag therefore observe one successful empty-to-set transition and one
successful set-to-empty transition for each synchronized round.

``mm_flags_set()`` and ``mm_flags_clear()`` publish one selected state and do
not return the previous value.

``mm_flags_clear_all()`` obtains the private bitmap address once and writes
zero to every complete machine word. The Rust compile-time assertion rejects
``NUM_MM_FLAG_BITS`` values that do not contain complete ``BITS_PER_LONG``
words.

Failure behavior
----------------

The six entries allocate no memory, take no locks, and report no error
result. An invalid flag index remains a caller contract violation in the same
way as the C implementation.

Focused tests use one-shot stage failure injection only when
``CONFIG_MM_LIFETIME_STATE_KUNIT_TEST`` is enabled. Test controls are not
exported. Failure injection verifies entry and return accounting around the
atomic operations and does not change their production result.

Focused KUnit
-------------

``CONFIG_MM_LIFETIME_STATE_KUNIT_TEST`` adds the ``mm_lifetime_state`` suite.
Common cases cover direct flag reads, atomic exchange, every bitmap bit,
complete clearing, and a real ``mm_struct`` lifetime.

Native cases add exact counters for all twelve Rust stages and one-shot
failure injection. SMP4 cases add four concurrent workers that exercise
independent set, test, and clear transitions. A second four-worker case
synchronizes repeated test-and-set and test-and-clear rounds on one flag.
SMP1 configurations skip the two concurrency cases.

ABI behavior
------------

Native builds define all six entries in Rust. The six entries were inline in C
before this package, so they now use ordinary ``EXPORT_SYMBOL`` records. C
emits the export records without defining the functions.

Proprietary modules resolve all six entries in the Native, KASAN, and
PREEMPT_RT with lockdep build classes. Test controls and retained helpers are
unexported.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds, Clang
and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 6 pass, 2 skip
     - 8 pass
   * - Fallback
     - 4 pass, 2 skip
     - 6 pass
   * - C-only
     - 4 pass, 2 skip
     - 6 pass
   * - KASAN
     - 6 pass, 2 skip
     - 8 pass
   * - Lockdep
     - 6 pass, 2 skip
     - 8 pass

The ten focused boots complete 62 passing cases and 10 expected SMP1 skips.
No case fails. The KASAN logs contain no KASAN report. The PREEMPT_RT lockdep
logs contain no lock dependency complaint or suspicious RCU use. No boot
contains a ``BUG``, Oops, RCU stall, or unexpected panic.

The Native SMP4 map-lifecycle runs pass ``exit_mmap`` 2 of 2 cases,
``dup_mmap`` 2 of 2 cases, and ``copy_mm`` 5 of 5 cases.

Native, KASAN, and PREEMPT_RT ``rust/kernel.o`` objects define all six
entries. Their C objects define none. Fallback and C-only objects retain the
inline definitions. Each linked image has one strong definition of each
entry.

Native, KASAN, and PREEMPT_RT ``Module.symvers`` files list all six entries as
ordinary ``EXPORT_SYMBOL`` records. Native, KASAN, and PREEMPT_RT proprietary
module builds import all six entries. The production Native image does not
contain a Rust test selector symbol. Disassembly shows all six entries in
``rust/kernel.o``.

Targeted ``W=1`` builds for the changed Rust, helper, and test objects pass
in all five configurations. Full builds also pass. Whole-tree ``W=1`` builds
on Native, fallback, and lockdep stop only on existing unrelated warnings in
``stackinit_kunit.c`` and ``test_tcp_retransmit_path.c``. The KASAN build
emits one existing unrelated objtool warning for
``rust_maple_tree_store_complex()``. The changed Rust file passes
``rustfmt --check``. Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, strict checkpatch, and ``git diff --check`` pass.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The ``struct mm_struct`` flag bitmap layout or private storage name changes.
* The bitmap no longer contains complete ``BITS_PER_LONG`` words.
* An architecture bit primitive gains an ordering, locking, or failure
  contract not represented by the narrow helper.
* Complete clearing starts to permit concurrent bitmap users.
* Rust stops defining one of the six production entries.
* A fallback or C-only caller starts to use a native state symbol.
* The ordinary export class changes.
