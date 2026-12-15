.. SPDX-License-Identifier: GPL-2.0

Wave 7 native program break entry state
=======================================

Scope
-----

This package closes the public syscall adapter around the program break. The
previous C syscall body and ``rust_brk()`` adapter are removed from Native
builds.

Rust directly defines the production entries ``__x64_sys_brk()`` and, when
``CONFIG_IA32_EMULATION`` is enabled, ``__ia32_sys_brk()``. These are the
symbols installed in the x86 syscall dispatch paths.

``CONFIG_RUST_BRK`` now depends on ``X86_64``. Other architectures and every
configuration with ``CONFIG_RUST_BRK=n`` retain the complete C implementation
in ``mm/mmap.c``. C-only builds therefore keep the original entries.

Rust ownership
--------------

Rust decodes the syscall argument from ``struct pt_regs``. The native entry
uses the full 64-bit first argument. The IA32 entry truncates the first
argument to 32 bits and zero-extends it, matching the original ABI.

Rust constructs the private state at the entry. It initializes the current
address-space reference, the requested break, and the empty userfaultfd list.
Rust then owns the killable mmap write-lock acquisition and the complete
transition state machine.

Rust owns minimum break selection, data-limit validation, page-aligned
transition selection, same-page publication, shrink and expansion dispatch,
stack-gap rejection, failure restoration, lock release, userfaultfd
completion, and locked-range population.

The shared ``rust_brk_state`` layout is declared in
``include/linux/brk-rust.h``. C helpers receive that state only after Rust has
selected the required operation.

Retained C boundary
-------------------

Twenty-two named C helpers expose one projection, check, lock operation,
iterator operation, fixed address-space operation, or notification. The
helpers do not choose the transition, return a final error policy, or order
rollback.

The helper groups are:

* Current-mm acquisition and userfaultfd-list initialization.
* Mmap write-lock acquisition and release.
* Current, starting, data-limit, and requested-break projections.
* ``COMPAT_BRK`` randomization policy and data-limit validation.
* VMA iterator initialization and lookup.
* VMA start, previous-VMA, and stack-guard-gap projections.
* Unmapped-range and future-lock checks.
* Existing ``do_brk_flags()`` expansion and aligned-munmap operations.
* Exact break updates, default locked-policy lookup, userfaultfd completion,
  and ``mm_populate()``.

C also owns the syscall trace metadata and error-injection descriptors in
``mm/mmap.c``. These C macros describe the two Rust entries and install
metadata or whitelist addresses. They do not define the entries or run the
state machine.

The full retained-boundary table, ownership, tests, risks, and exit
conditions are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

Rust reads the register frame before it touches address-space state. The
native and IA32 decoders produce an unsigned request value. C helpers cannot
change which transition Rust selects.

Rust acquires the mmap write lock before it reads the current break. A lock
failure returns ``-EINTR`` without changing the address space.

Rust rejects a request below the selected minimum and a request outside the
data limit. Both rejections restore the exact original break and release the
lock.

Equal page-aligned values update only the exact break. A lower request selects
the shrink path. A higher request selects the expansion path.

The shrink path finds the VMA that overlaps the old aligned break. Rust
records the requested exact break before it calls aligned unmap. A failed
lookup, injected failure, or failed unmap restores the original value. A
successful unmap has already released the lock. Rust then completes
userfaultfd work.

The expansion path checks the range and the next VMA before it calls the
expansion operation. Rust publishes the exact break only after expansion
succeeds. Rust releases the lock, completes userfaultfd work, and then
populates the new range when locked mappings are the default.

Entry, export, and object ownership
-----------------------------------

Native and Production ``rust/kernel.o`` objects define both direct syscall
entries. Their ``mm/mmap.o`` objects contain undefined entry references from
trace metadata and error-injection descriptors. They retain exactly 22 named
``rust_helper_brk_*`` helper definitions and no entry definition.

Native disassembly of ``__x64_sys_brk`` reads ``regs->di`` and enters the Rust
state machine. Disassembly of ``__ia32_sys_brk`` truncates ``regs->bx`` to 32
bits before the same state machine. No C dispatch wrapper remains.

Fallback and C-only ``mm/mmap.o`` objects define the complete C syscall
entries and contain no Native helpers. Their Rust objects do not define the
entries. The temporary ``rust_brk`` adapter symbol is absent in every
configuration.

Both syscall entries keep their original non-exported symbol class. The
automatic Rust GPL exporter is suppressed in ``rust/Makefile`` for both
entries and the four KUnit controls. No documented production export is
added, removed, or reclassified.

An out-of-tree module that references either syscall entry fails modpost in
Native, Fallback, and Production builds. Modpost reports both symbols as
undefined for every probe.

Testing
-------

``CONFIG_BRK_ENTRY_STATE_KUNIT_TEST`` registers the ``brk-entry-state`` suite.
It contains five cases:

1. A controlled ``RLIMIT_DATA`` rejection with an unchanged exact break.
2. Growth and shrink with mapping publication and removal.
3. Injected unmap and expansion failures with exact-break rollback.
4. The IA32 direct entry with high register bits ignored.
5. Four kernel threads sharing one address space while alternating growth and
   shrink for 32 iterations each.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed four cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all five cases. The eight focused starts
passed 36 cases with four expected concurrency skips.

The complete userspace ``brk`` suite passed on all seven non-production
configurations. It covers exact updates, growth, shrink, the minimum break,
data limits, stack-gap rejection, populated expansion, and userfaultfd unmap
completion.

Native passed the adjacent ``vma_merge`` and ``vma_unmap`` userspace suites.
Native SMP4 passed the ``vma_unmap`` KUnit case. Production SMP1 and SMP4
reached only the expected missing-root-filesystem panic.

Validation gate
---------------

All eight package configurations passed ``LLVM=1 W=1`` without warnings or
errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The Native build enabled ``CONFIG_FTRACE_SYSCALLS`` and
``CONFIG_FUNCTION_ERROR_INJECTION``. It produced the syscall metadata,
enter/exit trace events, and both error-injection whitelist entries. The
whitelist relocations resolve to the Rust entries.

The focused and production logs reported no unexpected BUG, warning, KASAN
report, KCSAN report, lock diagnostic, kernel Oops, or call trace. Clippy,
Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
checkpatch, and ``git diff --check`` passed on the package source.

Risks
-----

The ABI risk is a wrong register width, sign extension, return conversion, or
missing compatibility entry. The metadata risk is a trace event or error
injection descriptor that no longer resolves to the direct entry.

The state risk is a C helper that chooses policy or orders rollback. The
publication risk is a requested break written before a later unmap or
expansion failure. The concurrency risk is a lost or duplicated transition
when four callers share one address space.

Review conditions
-----------------

Reopen this package if the syscall table symbol names or register mappings
change.

Reopen this package if ``RUST_BRK`` gains direct entries for another
architecture without an audited syscall table boundary.

Reopen this package if a helper begins to select a transition, final error,
rollback result, or publication result.

Reopen this package if trace metadata or error injection can no longer
resolve both direct entries in the linked image.

Reopen this package if callers start relying on a module export.

The exit condition is one direct Rust definition for each selected syscall
entry, no C definition in Native or Production, a complete fallback, exactly
22 retained helpers, an unchanged non-exported ABI, and a clean focused,
adjacent, diagnostic, symbol, documentation, and production-boot matrix.
