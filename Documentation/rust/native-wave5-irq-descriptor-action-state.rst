.. SPDX-License-Identifier: GPL-2.0

Wave 5 IRQ descriptor action state ownership
=============================================

Scope
-----

This package moves eight IRQ descriptor state queries from inline C
definitions into the native Rust IRQ descriptor state module.

The package adds ``CONFIG_RUST_IRQ_DESCRIPTOR_ACTION_STATE`` as a Rust
suboption. The suboption defaults to enabled and preserves the original inline
queries as its fallback.

Direct entries
--------------

The package adds these ordinary exported entries:

* ``irqd_is_enabled_on_suspend()``.
* ``irqd_is_wakeup_set()``.
* ``irqd_irq_disabled()``.
* ``irqd_irq_masked()``.
* ``irqd_irq_inprogress()``.
* ``irqd_is_wakeup_armed()``.
* ``irqd_is_forwarded_to_vcpu()``.
* ``irqd_can_reserve()``.

C callers enter the Rust bodies directly when the suboption is enabled. The
original inline definitions remain complete when it is disabled. C-only
configurations continue to use the original inline definitions.

Rust ownership
--------------

Rust owns descriptor state classification for each entry:

* ``irqd_is_enabled_on_suspend()`` tests ``IRQD_IRQ_ENABLED_ON_SUSPEND``.
* ``irqd_is_wakeup_set()`` tests ``IRQD_WAKEUP_STATE``.
* ``irqd_irq_disabled()`` tests ``IRQD_IRQ_DISABLED``.
* ``irqd_irq_masked()`` tests ``IRQD_IRQ_MASKED``.
* ``irqd_irq_inprogress()`` tests ``IRQD_IRQ_INPROGRESS``.
* ``irqd_is_wakeup_armed()`` tests ``IRQD_WAKEUP_ARMED``.
* ``irqd_is_forwarded_to_vcpu()`` tests ``IRQD_FORWARDED_TO_VCPU``.
* ``irqd_can_reserve()`` tests ``IRQD_CAN_RESERVE``.

Each entry performs one state-word read and tests one state bit. The entries
share one private bit-test helper. Unrelated state bits and trigger-type bits
do not affect the answer.

The C helper boundary returns the shared state word. It does not select a
state mask, classify the interrupt, or post-process a Rust result.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The IRQ descriptor, common descriptor data, and action layouts.
* The private state-word storage.
* State-bit encoding and trigger-type encoding.
* The ordinary state-word access used by the narrow helper.
* Descriptor and irqchip locks.
* Handler and irqchip callbacks.
* Tracing, diagnostics, suspend, migration, virtualization, and reservation
  machinery.
* The complete inline query fallback.

State behavior
--------------

Descriptor state is a set of independent bits. The entries preserve boolean
classification for each named bit. A combined state returns true for every
set query bit. A state word with unrelated bits set returns false for every
query whose own bit is clear.

The state-word read keeps the ordering of the former inline expression. The
queries do not acquire a descriptor lock, publish state, or replace the state
transitions performed under the descriptor lock.

Focused KUnit
-------------

``CONFIG_IRQ_KUNIT_TEST`` adds ``irq_descriptor_action_state_test``. The test
constructs a standalone ``irq_data`` backed by ``irq_common_data`` storage.
It sets each of the 32 state bits alone and checks every query.

The test also checks all eight selected bits together with unrelated
trigger-type and level bits. A final case sets unrelated affinity, activation,
managed-affinity, and started bits and checks that every selected query
returns false.

The queries allocate no memory and have no error return. Their applicable
failure is a wrong state mask or a missing state-word read. The test injects
every one-bit state and mixed-state combinations.

ABI behavior
------------

The eight entries were formerly inline functions with no out-of-line symbol.
Native builds now emit one ordinary export record for each entry. The
ordinary-export allowlist excludes them from automatic GPL metadata.

Native, KASAN, and PREEMPT_RT with lockdep define all eight entries in
``rust/kernel.o``. Their IRQ core objects define none. Fallback and C-only
configurations retain the original inline implementation and emit no new
symbols or exports.

A proprietary external module and a GPL external module import all eight
ordinary entries in Native, KASAN, and lockdep. Both modules build with
modpost. Fallback and C-only modules use the inline definitions and import no
state symbol.

Each Native, KASAN, and lockdep ``Module.symvers`` has exactly eight
``EXPORT_SYMBOL`` records for these entries. The generated Rust GPL export
header excludes them because C emits the ordinary metadata.

Disassembly shows the Rust bodies call the shared state-word helper and test
masks for bits 14, 16, 17, 18, 19, 20, 26, and 29.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

* Native Rust state queries: 28 of 28 on SMP4 and 27 pass with one expected
  skip on SMP1.
* C fallback with state queries disabled: 28 of 28 on SMP4 and 27 pass with
  one expected skip on SMP1.
* C-only with ``CONFIG_RUST=n``: 28 of 28 on SMP4 and 27 pass with one
  expected skip on SMP1.
* Generic inline KASAN: 28 of 28 on SMP4 and 27 pass with one expected skip
  on SMP1.
* PREEMPT_RT with lockdep: 28 of 28 on SMP4 and 27 pass with one expected
  skip on SMP1.

The ten primary runs completed 275 passing cases and five expected SMP1
skips. No case failed. Every skip is ``irq_cpuhotplug_test``, which requires
more than one online CPU.

The first final Clippy run rejected eight redundant ``u32`` casts. The final
source uses the binding constants directly. All five images were rebuilt and
the ten focused runs were repeated against the final source.

The KASAN and lockdep logs identify their instrumentation and contain no KASAN
report, lockdep complaint, ``BUG``, ``WARNING:``, Oops, RCU stall, or panic.

Diagnostics
-----------

Targeted ``W=1`` builds for all five configurations passed. Changed Rust code
passed Clippy, Rustdoc, and targeted rustfmt. Focused Rust Sphinx generation,
changed-line clang-format, strict checkpatch, and ``git diff --check`` pass.

Strict checkpatch identifies the export records as following declarations
rather than definitions. The definitions use the Rust export attribute, so C
carries only the ordinary export metadata. The expected warnings do not
indicate a malformed declaration or a duplicate export.

Risk and reopening conditions
-----------------------------

A wrong mask can misclassify a disabled, masked, active, wakeup, forwarded,
or reservable interrupt. A changed state-word read can alter synchronization
with descriptor state transitions. A wrong ordinary export class can break
modules that use the former inline queries.

Reopen this boundary if descriptor state encoding, common-data layout,
state-word locking, suspend semantics, wakeup state, VCPU forwarding,
reservation state, or module export classes change.
