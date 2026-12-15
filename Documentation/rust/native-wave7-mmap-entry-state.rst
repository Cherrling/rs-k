.. SPDX-License-Identifier: GPL-2.0

Wave 7 native user mapping entry state
======================================

Scope
-----

This package closes the public ABI adapter around the user memory mapping
entry. The previous C entry and opaque state wrapper are removed from Native
builds.

Rust directly defines the production entry ``do_mmap()``.

The removed adapter was named ``rust_mmap_entry()``.

The complete C implementation remains in ``mm/mmap.c`` when
``CONFIG_RUST_MMAP_ENTRY=n``. C-only builds therefore retain the original
entry and helpers.

Rust ownership
--------------

Rust directly defines the production entry ``do_mmap()`` and owns its complete
request state machine. The Rust entry validates the mmap write-lock contract,
clears the population output, selects read-implies-exec and fixed-address
handling, aligns lengths, rejects offset overflow and excessive map counts,
and selects the execute-only protection key.

Rust also owns VMA flag derivation, unmapped-area selection, lock and
reservation admission, file and anonymous mapping policy, seal handling,
region creation, and the final population decision.

The shared ``rust_mmap_entry_state`` layout is declared in
``include/linux/mmap-entry-rust.h``. Rust constructs the state directly from
the original ``do_mmap()`` arguments. C helpers receive that state only after
Rust has made the policy decision that needs the retained operation.

Retained C boundary
-------------------

Forty-five named C helpers expose one projection, predicate, fixed flag
operation, address operation, accounting primitive, or existing region
call. The helpers do not return final error choices, mapping type, file
policy, anonymous policy, reservation policy, or population policy.

C retains current-mm access, mmap write-lock assertion, request projections,
personality and file facts, execute-only pkey lookup, VMA flag derivation,
unmapped-area selection, intersection checks, mlock checks, file and seal
predicates, overcommit facts, and the existing ``mmap_region()`` call.

The full retained-boundary table, ownership, tests, risks, and exit conditions
are in :doc:`native-wave7-boundary-inventory`.

Ordering and invariants
-----------------------

Rust clears ``*populate`` and asserts the mmap write lock before it reads any
request field. A zero length returns ``-EINVAL``. An aligned zero length
returns ``-ENOMEM``. Page-offset overflow returns ``-EOVERFLOW`` and an
excessive VMA count returns ``-ENOMEM`` before region creation.

``MAP_FIXED_NOREPLACE`` gains ``MAP_FIXED`` before address selection and a
collision returns ``-EEXIST``. A non-fixed hint is rounded before length
alignment. ``MAP_LOCKED`` checks permission before the future-lock limit.

File mappings keep the original shared, validated-shared, and private policy
order. Anonymous mappings select private, shared, or droppable policy before
the reservation decision. The region primitive runs once. Only a successful
locked or populated mapping writes the aligned length to ``*populate``.

The returned value is the selected address or the negative errno value.
Helper calls cannot publish a mapping after Rust rejects a request. The
injected region failure returns before the region primitive, leaves
``*populate`` at zero, and leaves the VMA count unchanged.

Entry, export, and object ownership
-----------------------------------

Native and Production Rust objects define ``do_mmap``. Their ``mm/mmap.o``
objects do not define it and retain exactly 45 named helpers. Native
``mm/mmap.o`` calls ``do_mmap`` from ordinary in-kernel callers.
Native disassembly contains a complete Rust ``do_mmap`` body and does not
contain a C dispatch wrapper.

Fallback and C-only ``mm/mmap.o`` objects define the complete C
``do_mmap()`` and contain no Native helpers. Their Rust objects do not define
``do_mmap``. The ``rust_mmap_entry`` adapter symbol is absent in all
configurations.

``do_mmap()`` keeps its original non-exported symbol class. The automatic
Rust GPL export is suppressed in ``rust/Makefile`` for this entry and for the
four Rust KUnit controls. The old internal ``rust_mmap_entry`` adapter was
automatically exported as GPL only because of the generic Rust export rule.
This package removes that accidental internal export and restores the
pre-adapter external-module ABI. No documented production export is added,
removed, or reclassified.

An out-of-tree module that calls ``do_mmap()`` fails modpost in Native,
Fallback, and Production builds. Modpost reports the symbol as undefined,
which confirms that none of the three classes exposes it to loadable modules.

Testing
-------

``CONFIG_MMAP_ENTRY_STATE_KUNIT_TEST`` registers the
``mmap-entry-state`` suite. It contains four cases:

1. Invalid zero length, page-offset overflow, unchanged map count, and zero
   population output.
2. Anonymous mapping creation, fixed replacement, population and nonblocking
   population output, unmapping, and restored map count.
3. Injected region creation failure, no VMA publication, unchanged map count,
   and successful retry.
4. Four kernel threads sharing one address space and performing 64 mapping
   and unmap cycles each.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4.
SMP1 passed three cases and skipped the concurrency case because fewer than
four CPUs were online. SMP4 passed all four cases. The four SMP1 starts
passed 12 cases with four expected concurrency skips. The four SMP4 starts
passed 16 cases. The complete userspace ``mmap_entry`` suite passed on all
seven non-production configurations at SMP4.

Native SMP4 passed the adjacent ``dup_mmap`` suite with two cases, the
``exit_mmap`` suite with two cases, and ``vma_unmap`` with one case.
Production SMP1 and SMP4 reached only the expected missing-root-filesystem
panic.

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

The focused boot matrix used Native, KASAN Native, KCSAN, and PREEMPT_RT.
The test and production logs reported no unexpected BUG, warning, KASAN
report, KCSAN report, lock diagnostic, kernel Oops, or call trace. Clippy,
Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
checkpatch, and ``git diff --check`` passed on the package source.

Risks
-----

The state-layout risk is a Rust and C disagreement about a field used by a
helper. The ABI risk is an accidental export or a changed ``vma_flags_t``
passing convention. The ordering risk is a helper that publishes a VMA or
population result before a later decision fails.

The policy risk is a file or anonymous mapping that reaches the wrong lock,
flag, seal, reservation, or population decision. The concurrency risk is a
lost or duplicated VMA when four callers share one address space.

Review conditions
-----------------

Reopen this package if the request state layout or by-value VMA flag ABI
changes.

Reopen this package if a helper begins to select an error, mapping type,
policy branch, rollback result, or publication result.

Reopen this package if ``mmap_region()`` becomes a direct Rust entry and the
final boundary moves into ``vma-region-state``.

Reopen this package if callers stop holding the mmap write lock or if a
consumer starts relying on a module export.

The exit condition is one direct Rust definition for ``do_mmap()``, no C
definition in Native or Production, a complete fallback, exactly 45 retained
helpers, an unchanged non-exported ABI, and a clean focused, adjacent,
diagnostic, symbol, documentation, and production-boot matrix.
