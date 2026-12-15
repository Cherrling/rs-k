.. SPDX-License-Identifier: GPL-2.0

Wave 7 native address-space teardown
====================================

Scope
-----

This package closes the final public C entry around address-space teardown.
``CONFIG_RUST_MM_TEARDOWN_STATE`` selects the direct-entry configuration after
``CONFIG_RUST_MM_TEARDOWN`` is enabled.

Rust directly defines one production symbol:

* ``__mmput()``

The package removes the direct build's C ``__mmput()`` wrapper. That wrapper
previously called ``rust_mm_final()``. Disabling
``CONFIG_RUST_MM_TEARDOWN_STATE`` restores the C wrapper and its Rust adapter.
Disabling ``CONFIG_RUST_MM_TEARDOWN`` restores the complete C implementation.
C-only builds disable both Rust options.

Rust ownership
--------------

``rust/kernel/mm_teardown_entry_state.rs`` defines ``__mmput()`` with the
original argument and void-return ABI. Rust owns the final-reference
precondition, entry failure injection, teardown dispatch, teardown ordering,
conditional ``mmlist`` and binary-format cleanup decisions, and the final
``mmdrop()`` decision.

The direct entry delegates the ordered operations to the existing
``rust/kernel/mm_teardown.rs`` state machine. That module retains ownership
of the subsystem teardown order. It calls one helper for each retained
operation and chooses the conditional cleanup actions before those calls.

The existing ``rust_mm_final()`` adapter remains only when
``CONFIG_RUST_MM_TEARDOWN_STATE`` is disabled. The adapter calls the same Rust
teardown state machine. It does not duplicate the teardown sequence.

The package adds no C helper. The existing family of 15
``rust_helper_mm_final_*`` helpers remains unchanged.

Retained C boundary
-------------------

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Final-reference diagnostic and subsystem teardown entries
     - C ``kernel/fork.c`` helper family in ``include/linux/mm-rust.h``
     - The diagnostic and uprobe, asynchronous I/O, KSM, khugepaged, mapping,
       huge-zero, executable-file, LRU-generation, and futex teardown entries
       use retained MM layouts and subsystem ownership. They do not select
       order.
     - direct entry, failure retry, asynchronous callback, four-worker
       teardown, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and
       ``exit_mmap`` userspace coverage.
   * - Global ``mmlist`` emptiness and removal
     - C ``kernel/fork.c``
     - The helper pair reads the retained list and removes one entry under
       ``mmlist_lock``. Rust chooses whether the operation runs and orders it
       after the earlier teardown operations.
     - direct ``__mmput()`` with a non-empty list, list removal, the userspace
       ``exit_mmap`` suite, and seven runtime configurations.
   * - Binary-format reference decision and release
     - C ``kernel/fork.c``
     - The helper pair reads ``mm_struct.binfmt`` and releases its module
       reference. Rust selects the release only when the pointer is present.
     - four-worker teardown, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
       and the userspace ``exit_mmap`` suite.
   * - Final ``mm_count`` release and deferred work ABI
     - C ``kernel/fork.c`` and the existing workqueue callback
     - The final ``mmdrop()`` operation, work item layout, and callback entry
       use retained MM, workqueue, and memory-ordering contracts.
     - synchronous and asynchronous focused cases, 64 SMP4 worker
       finalizations, object ownership, disassembly, and the external-module
       ABI probe.
   * - Direct symbol and configuration boundary
     - Rust ``mm_teardown_entry_state.rs`` with C Kconfig and declarations
     - Rust defines the selected production symbol. C retains the declaration,
       the complete disabled implementation, and the direct-entry compile
       boundary.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
       Production, symbol-class, and disassembly checks.

Risk: A layout or helper change can alter a subsystem teardown operation. A
wrong final-reference precondition can start teardown while users still hold
references. A conditional-helper change can remove the wrong list entry,
release a missing module reference, or call ``mmdrop()`` early.

Exit condition: Remove a row when Rust can own the named layout or operation
without an opaque projection or policy primitive. This package exits only
when Native and Production define ``__mmput()`` directly in Rust, the old
adapter remains only in the lower-level configurations, all 15 existing
helpers are reviewed and tested, complete fallback and C-only implementations
remain, and the symbol, ABI, disassembly, focused, adjacent, userspace,
diagnostic, documentation, and Production-boot checks pass.

Ordering and invariants
-----------------------

The direct entry preserves the original contracts:

1. ``__mmput()`` validates the zero-user precondition before any teardown
   operation.
2. Uprobe and asynchronous I/O state leave before KSM and khugepaged.
3. Mappings leave before the huge-zero reference is released.
4. The executable file is cleared after mapping teardown.
5. Rust chooses ``mmlist`` removal and binary-format module release after the
   earlier operations complete.
6. LRU-generation and private futex state leave before the final
   ``mmdrop()``.
7. The final ``mmdrop()`` runs only after every teardown step completes.
8. The asynchronous work callback reaches the same direct entry and inherits
   the same ordering.

The caller must have released the last ``mm_users`` reference and must own the
final user reference. A synchronous call must occur in sleepable context.
The direct entry adds no lock, publication, reference, or cleanup operation.

The KUnit failure control runs before dispatch. An injected entry failure
leaves ``mm_count`` unchanged and permits a successful retry. It does not
model a recoverable production failure because the production entry has a
void return and must finish the teardown sequence.

Entry, export, and object ownership
-----------------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production ``rust/kernel.o``
objects define ``__mmput``. Their ``kernel/fork.o`` objects contain no
``__mmput`` definition and retain the 15 existing helpers where the
lower-level Rust option is enabled.

Fallback and non-direct KASAN ``kernel/fork.o`` objects define the C
``__mmput()`` wrapper and call ``rust_mm_final()``. Their
``rust/kernel.o`` objects define the Rust adapter and its teardown state
machine. The 15 existing helpers remain available in these configurations.

C-only ``kernel/fork.o`` objects define the complete C ``__mmput()`` body.
The Rust adapter, helper family, direct entry, and KUnit controls are absent.

``__mmput`` keeps its original unexported symbol class. The automatic Rust
exporter is suppressed for the direct entry and four KUnit controls. Native,
KASAN Native, KCSAN, PREEMPT_RT, C-only, and Production images do not export
``__mmput`` or a KUnit control. Fallback and non-direct KASAN retain the
existing ``rust_mm_final`` adapter export. KUnit-enabled direct images retain
only the existing ``rust_mm_final_plan_select`` KUnit export.

An external GPL module that references ``__mmput()`` fails modpost in Native,
Fallback, and Production builds. The direct ownership change therefore keeps
the external-module ABI unchanged.

Disassembly confirms that Native and Production ``rust/kernel.o`` objects
contain the Rust ``__mmput()`` body. Their C objects contain no matching
definition. Fallback disassembly contains the C wrapper and a relocation to
``rust_mm_final``.

Testing
-------

``CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST`` registers the
``mm-teardown-state`` suite. It contains four cases:

1. A direct ``__mmput()`` call that removes a populated ``mmlist`` entry and
   records both entry and completion.
2. Independent failure injection at entry with an unchanged ``mm_count``,
   followed by a successful retry through the same entry.
3. An asynchronous ``mmput_async()`` teardown that flushes the exact work
   item before the test releases its independent ``mm_count`` reference.
4. Four kernel threads that perform 16 synchronous or asynchronous
   address-space finalizations each. The case checks all 64 entries, all 64
   completions, every worker result, and the absence of injected failures.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass all four cases
at SMP1 and SMP4. The eight focused starts report 32 passes, no failures, and
no skips.

All seven non-production configurations pass the userspace ``exit_mmap``
suite at SMP4. The suite creates address spaces and exits workers at the
userspace boundary.

Native SMP4 passes the final-image adjacent KUnit suites. ``mm_lifetime``
passes six cases, ``exit_mmap`` passes two cases, and ``dup_mmap`` passes two
cases.

Production SMP1 and SMP4 reach only the expected missing-root-filesystem
panic.

Validation gate
---------------

All eight package configurations pass ``LLVM=1 W=1`` without source warnings
or errors:

* Native.
* Fallback.
* C-only.
* KASAN.
* KASAN Native.
* KCSAN.
* PREEMPT_RT with ``CONFIG_PROVE_LOCKING=y`` and ``CONFIG_LOCKDEP=y``.
* Production.

The final build logs contain only the ignored ``Documentation/.renames.txt``
notice. Native and Production Clippy pass. The Native build generates
Rustdoc.

KASAN Native focused and userspace runs pass with
``QEMU_CPU=Skylake-Client,pku=on`` where needed. The KASAN and KASAN Native
builds use ``KCFLAGS=-Wframe-larger-than=4096`` only to relax the existing
unrelated ``fs/coredump.c`` stack-frame diagnostic.

The focused, adjacent, userspace, and Production logs contain no unexpected
kernel BUG, warning, Oops, KASAN report, KCSAN report, lock dependency
complaint, or call trace. KCSAN reports its normal non-strict configuration.

Risks
-----

The ABI risk is a changed linkage, argument width, duplicate definition, or
missing C fallback. The lifecycle risk is a caller that enters teardown
without the final user reference or after another teardown path already
finished the address space.

The cleanup-order risk is early mapping release, incorrect ``mmlist``
locking, a stale binary-format reference, or a final ``mmdrop()`` that runs
before all retained operations. The asynchronous risk is a workqueue callback
or reference that releases the ``mm_struct`` storage early.

The boundary risk is a helper change that starts selecting policy. The
existing helper family must remain an operation boundary, while Rust owns the
decision and ordering.

Review conditions
-----------------

Reopen this package if the ``__mmput()`` signature, linkage, precondition, or
return contract changes.

Reopen this package if Native or Production again defines a C ``__mmput()``
entry or calls an adapter.

Reopen this package if Fallback or C-only stops defining ``__mmput()`` or if
the direct configuration loses the complete lower-level teardown path.

Reopen this package if C starts selecting the teardown order, conditional
cleanup, or final release decision.

Reopen this package if the asynchronous callback no longer reaches the same
entry or if a helper starts exposing the final release as policy.
