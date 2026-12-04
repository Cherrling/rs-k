.. SPDX-License-Identifier: GPL-2.0

Wave 5 IRQ work delivery state ownership
========================================

Scope
-----

This package moves the PENDING, BUSY, and HARD IRQ work queries from inline C
definitions into the native Rust IRQ work state module.

The package adds ``CONFIG_RUST_IRQ_WORK_DELIVERY_STATE`` as a suboption of
``CONFIG_RUST_IRQ_WORK``. The suboption defaults to enabled and preserves the
existing IRQ work state machine as its fallback.

Direct entries
--------------

The package adds these ordinary exported entries:

* ``irq_work_is_pending()``.
* ``irq_work_is_busy()``.
* ``irq_work_is_hard()``.

C callers enter the Rust bodies directly when the suboption is enabled. The
original inline definitions remain complete when it is disabled. C-only
configurations continue to use the original inline definitions.

Rust ownership
--------------

Rust owns the state decoding for each query:

* ``irq_work_is_pending()`` tests ``IRQ_WORK_PENDING``.
* ``irq_work_is_busy()`` tests ``IRQ_WORK_BUSY``.
* ``irq_work_is_hard()`` tests ``IRQ_WORK_HARD_IRQ``.

Each query performs one relaxed atomic flags load and returns an independent
boolean result. Unrelated state and call-single type bits do not affect the
answer. The three queries share one private bit-test helper.

The C helper boundary does not choose a state mask, interpret a work item,
or post-process a Rust result.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The IRQ work and call-single node layouts.
* The atomic flags field.
* Flag and call-single type definitions.
* The relaxed atomic load primitive.
* Per-CPU raised and lazy lists.
* Local and remote IPI delivery.
* IRQ entry, hotplug, and PREEMPT_RT worker plumbing.
* Callback ABI, KASAN, lockdep, barriers, RCU, and ``rcuwait``.
* The complete inline query fallback.

The two narrow helpers used by Rust return the flags address and perform the
relaxed atomic load. They do not retain another state machine.

State behavior
--------------

The flags are independent bit fields. Multiple state bits can be set during
a claim, callback, or reentrant enqueue. Each Rust entry tests only its own
bit, so combined flags return true for every set state.

The load is deliberately relaxed, matching the former inline
``atomic_read()`` operation. The queries do not acquire the item, order it
against publication, or replace the claim compare-exchange.

Focused KUnit
-------------

``CONFIG_IRQ_WORK_KUNIT_TEST`` adds ``irq_work_test_state_decode``. It checks
empty flags, each state bit alone, and all three state bits together.

The existing IRQ work suite continues to cover duplicate suppression,
PENDING and BUSY transitions, reentrant claims, LAZY execution, remote hard
delivery, PREEMPT_RT lazy delivery, contended synchronization, and four
concurrent producers.

The state queries allocate no memory and have no error return. Their
applicable failure is a wrong mask or a load with different ordering. The
test injects every mask combination.

ABI behavior
------------

The three entries were formerly inline functions with no out-of-line symbol.
Native builds now emit one ordinary export record for each entry. The
ordinary-export allowlist excludes them from automatic GPL metadata.

Native, KASAN, and PREEMPT_RT with lockdep define all three entries in
``rust/kernel.o``. Their ``kernel/irq_work.o`` objects define none. Fallback
and C-only configurations retain the original inline implementation and emit
no new symbols or exports.

A proprietary external module and a GPL external module imported all three
ordinary entries in Native, KASAN, and lockdep. Both modules built with
modpost. Fallback and C-only modules built with the inline definitions and
imported no state symbol.

Each Native, KASAN, and lockdep ``Module.symvers`` has exactly three
``EXPORT_SYMBOL`` records for these entries. The generated Rust GPL export
header excludes them because C emits the ordinary metadata.

Disassembly shows the Rust bodies load the shared atomic flags word and test
masks 1, 2, and 8. Native C callers in the Rust wait helper use a direct
relocation to ``irq_work_is_busy()``.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

* Native Rust state queries: 8 of 8 on SMP4 and 6 pass with two expected
  skips on SMP1.
* C fallback with state queries disabled: 8 of 8 on SMP4 and 6 pass with two
  expected skips on SMP1.
* C-only with ``CONFIG_RUST=n``: 8 of 8 on SMP4 and 6 pass with two expected
  skips on SMP1.
* Generic inline KASAN: 8 of 8 on SMP4 and 6 pass with two expected skips on
  SMP1.
* PREEMPT_RT with lockdep: 9 of 9 on SMP4 and 6 pass with three expected
  skips on SMP1.

The ten primary runs completed 30 passing cases and 11 expected SMP1 skips.
No case failed. The skips identify remote CPU or contended synchronization
tests that require more online CPUs.

Native SMP4 adjacent runs passed ``irq_test_cases`` at 27 of 27,
``task_work`` at 7 of 7, and ``llist`` at 4 of 4. The KASAN and lockdep logs
identify their instrumentation and contain no KASAN report, lockdep
complaint, ``BUG``, ``WARNING:``, Oops, RCU stall, or panic.

Validation defects found
------------------------

The first Rust implementation placed a bitwise operation after an ``unsafe``
block without a binding. Rust 2024 parsed the block as a unit statement. The
implementation now binds the flags value before the bit test.

The fallback build correctly rejected the bit-test helper as dead code when
the new option was disabled. The helper now has the same configuration gate
as its callers.

Diagnostics
-----------

Targeted ``W=1`` builds for all five configurations passed. Changed Rust code
passed Clippy, Rustdoc, and targeted rustfmt. Focused Rust Sphinx generation,
changed-line clang-format, strict checkpatch, and ``git diff --check`` pass.

Risk and reopening conditions
-----------------------------

A wrong mask can suppress a callback, report a callback as inactive, or
select PREEMPT_RT lazy delivery for hard work. A missing atomic load semantics
change can introduce a race. A wrong ordinary export class can break modules
that use the former inline queries.

Reopen this boundary if the IRQ work flag encoding, call-single bit layout,
atomic access primitive, callback state transitions, PREEMPT_RT delivery
policy, or module export classes change.
