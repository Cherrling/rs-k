.. SPDX-License-Identifier: GPL-2.0

Native Rust Program Break
=========================

Status and scope
----------------

The ``CONFIG_RUST_BRK`` option selects native Rust for the x86 production
``brk()`` syscall path. The original C implementation remains available as a
fallback and for other architectures.

Rust directly defines ``__x64_sys_brk()`` and, with IA32 emulation,
``__ia32_sys_brk()``. These are the syscall entries used by the x86 dispatch
codes. The Rust entries decode the register frame, construct one private
state, and run the complete break transition.

Rust owns these production decisions:

1. Native and IA32 register decoding.
2. The killable mmap write-lock failure result.
3. The minimum break when ``COMPAT_BRK`` policy applies.
4. Data-segment limit rejection.
5. Page-aligned transition selection.
6. Same-page, shrink, and expansion dispatch.
7. Stack-gap conflict rejection.
8. Success and failure restoration paths.
9. Lock release, userfaultfd completion, and locked mapping population.

Retained C boundary
-------------------

Twenty-two named helpers expose fixed projections, checks, locks, VMA
operations, and notifications. The retained operations are:

* Current-mm and userfaultfd-list initialization.
* Mmap write-lock acquisition and release.
* Break, starting address, data-limit, and ``COMPAT_BRK`` facts.
* Data-limit, unmapped-area, and locked-memory checks.
* VMA iterator initialization, lookup, start, previous VMA, and stack gap.
* Existing ``do_brk_flags()`` and aligned-unmap operations.
* Break writes, locked-default lookup, userfaultfd completion, and population.

C also keeps syscall trace metadata and error-injection descriptors in
``mm/mmap.c``. These descriptors reference the two Rust entries. They do not
define or call a C entry.

The helpers do not choose a transition, select an error, or order cleanup.
Rust performs those decisions and calls the required helpers in order. The
complete boundary and exit conditions are in
:doc:`native-wave7-brk-entry-state`.

Ordering and invariants
-----------------------

The entry decodes an unsigned request value before it touches address-space
state. The IA32 decoder keeps only the low 32 bits.

Rust constructs the state and takes the mmap write lock with a killable
acquisition. A lock failure returns ``-EINTR`` without touching the address
space.

Rust rejects a requested break below the selected minimum and a request that
exceeds the data limit. Both failures restore the exact original break and
release the lock.

Equal page-aligned values update the exact break without changing mappings. A
lower requested break selects shrink. A higher requested break selects
expansion.

The shrink path finds the VMA that overlaps the old aligned break. It restores
the original exact break if no suitable VMA exists. Otherwise it records the
requested break before the aligned unmap. A successful unmap releases the
write lock itself. Rust then completes userfaultfd work.

The expansion path checks the requested range before selecting a VMA. It
rejects a nearby next VMA according to the stack-gap rule. After expansion,
Rust records the exact requested break, releases the lock, completes
userfaultfd work, and populates the new range when locked mappings are the
default.

Testing
-------

The ``brk-entry-state`` KUnit suite covers controlled limit rejection, growth
and shrink, injected unmap and expansion rollback, the IA32 entry, and four
worker transitions. Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
passed SMP1 and SMP4. SMP1 passed four cases and skipped the concurrency case.
SMP4 passed all five cases.

The complete userspace ``brk`` suite covers:

* Exact updates within one page.
* Page-aligned growth and multi-page shrink.
* ``mincore()`` rejection for pages removed by a shrink.
* Requests below the minimum break.
* ``RLIMIT_DATA`` rejection with an unchanged break.
* Rejection of expansion into an adjacent mapping.
* Population caused by ``mlockall(MCL_FUTURE)``.
* Userfaultfd unmap notification after a shrink.

The userspace suite passed on all seven non-production configurations. Native
passed adjacent ``vma_merge`` and ``vma_unmap`` userspace suites and the
``vma_unmap`` KUnit case.

Symbols and validation
----------------------

Native and Production Rust objects define the two syscall entries. Their C
objects contain undefined metadata references and 22 helper definitions.
Fallback and C-only objects define the complete C entries and no Rust helpers.
The old ``rust_brk`` adapter is absent. Both entries stay unexported.

All eight ``LLVM=1 W=1`` configurations built without warnings or errors.
These are Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT
with lockdep, and Production. Native enabled syscall tracing and function
error injection. The trace events and both error-injection whitelist entries
resolve to the Rust entries.

Production SMP1 and SMP4 reached only the expected missing-root panic.
Clippy, Rustdoc, rustfmtcheck, focused Sphinx, strict checkpatch, and
changed-hunk clang-format validation passed.

Review conditions
-----------------

Reopen a retained boundary if any of these conditions changes:

* The syscall table symbol names or register mapping.
* The mmap write-lock acquisition or release contract.
* ``COMPAT_BRK`` minimum selection.
* Data-limit, unmapped-range, or locked-memory validation.
* The stack-gap or alignment rule.
* Aligned unmap, userfaultfd, or population ordering.
* A helper starts selecting a transition, error, or cleanup branch.
