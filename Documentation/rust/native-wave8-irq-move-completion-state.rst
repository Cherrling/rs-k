.. SPDX-License-Identifier: GPL-2.0

Wave 8 native IRQ move completion state
=======================================

Scope
-----

This package owns the closed completion protocol for an IRQ affinity move
whose pending state was already published by frozen Wave 7 affinity code, or
for an architecture caller that has entered generic move completion. It ends
after an absent pending state makes no change, a pending bit is cleared or
reattempted, the pending target mask is consumed, a chip is masked around
generic affinity programming and restored, the first hierarchy chip callback
force-completes the move, or the top-level deferred-move policy is reported.

Rust directly defines five production entries in
``rust/kernel/irq_move_completion_state.rs`` and owns every pending-state
comparison, target-mask decision, callback selection, mask/move/unmask order,
``-EBUSY`` retry, hierarchy traversal, failure rollback, and final
publication.

The fixed ``irq-pending-state`` candidate was rejected before code changes.
It crossed three independent owners: frozen Wave 7 ``irq-resend`` owns
software-resend pending and replay state; frozen Wave 7 ``irq-affinity-state``
owns creation of the pending-move bit and target mask; and the x86 APIC vector
implementation owns ``move_in_progress``, target CPU/vector pairs, timers,
remote-IRR acknowledgment, cleanup, and architecture callbacks. Reopening
those state machines or absorbing x86 vector storage would violate their
accepted boundaries.

The replacement is ``irq-move-completion-state``. It does not own pending-move
creation, resend pending/replay state, x86 ``irq_complete_move()``, vector
allocation, timers, or descriptor and chip layouts.

``CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE`` depends on ``RUST``, ``SMP``, and
``GENERIC_PENDING_IRQ`` and defaults to enabled.
``CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``GENERIC_PENDING_IRQ`` and defaults to ``KUNIT_ALL_TESTS``.

Production entries
------------------

Rust directly defines these five production entries:

* ``irq_fixup_move_pending()`` -- CPU-hotplug cleanup of a pending move from a
  dying CPU; unexported.
* ``irq_force_complete_move()`` -- hierarchy traversal to the first installed
  force-completion callback; unexported.
* ``irq_move_masked_irq()`` -- completion of a masked pending move;
  unexported.
* ``__irq_move_irq()`` -- active mask, move, and unmask transaction;
  unexported.
* ``irq_can_move_in_process_context()`` -- top-level deferred-move capability.
  unexported.

No selected C entry remains as a tail-call shell. The inline ``irq_move_irq()``
header wrapper still tests the pending bit and calls the direct Rust
``__irq_move_irq()`` entry.

All five names remain unexported in Native, Fallback, C-only, and Production.
This package adds no public symbol or export category. Existing ordinary
``irq_set_chip()`` and GPL-only ``irq_set_affinity()`` remain independent
export-category probes.

State transitions
-----------------

``irq_fixup_move_pending()`` reads the top-level pending bit. An absent bit
returns false without changing state. If no online CPU remains in the pending
target mask, Rust clears the bit and returns false. If an online target
remains, the entry returns true and clears the bit only when ``force_clear``
is set.

``irq_force_complete_move()`` starts at the descriptor's top-level IRQ data
and walks the retained hierarchy parent links. It invokes the first chip with
an installed force-completion callback and stops. Traversal ends without a
callback when no installed level provides one.

``irq_move_masked_irq()`` returns without a change when the pending bit is
absent. Otherwise it clears the bit, rejects a per-CPU target with the
retained warning, exits for an empty target mask or absent affinity callback,
asserts the original descriptor lock, and calls the frozen
``irq_do_set_affinity()`` policy for an online intersection. ``-EBUSY``
restores the pending bit and preserves the target mask for retry; every other
completed path clears the target mask.

``__irq_move_irq()`` normalizes architecture IRQ data to the descriptor's
top-level data. A disabled descriptor returns before chip callbacks. An
unmasked chip is masked before masked completion and unmasked after it;
an already-masked chip keeps both callbacks skipped.

``irq_can_move_in_process_context()`` normalizes to top-level data and reports
whether the retained chip flags forbid deferred moves.

Three Native failure points occur after:

1. ``irq_fixup_move_pending()`` clears a pending bit, before it publishes the
   result;
2. ``irq_move_masked_irq()`` clears a pending bit, before branch selection or
   affinity programming;
3. ``__irq_move_irq()`` masks the test chip, before masked completion starts.

Rust restores the prior pending bit and, at point 3, unmasks the idempotent
test chip before a clean retry. No injected failure occurs after affinity
hardware programming. Production paths contain no artificial failures.

Ownership and concurrency
-------------------------

C retains ``struct irq_desc``, ``struct irq_data``, and ``struct irq_chip``
layouts; pending-bit and target-mask storage; descriptor and hierarchy
lifetime; the raw descriptor lock; chip and parent links; chip flags and
callback tables; cpumask operations and ``cpu_online_mask``; the retained raw
lock assertion and per-CPU warning; frozen affinity programming; and the
complete original C bodies.

Rust adds no field or lock. Generic CPU-hotplug callers keep ``desc->lock``;
the masked entry asserts that established lock, and the active architecture
path keeps its original callback serialization and mask assumptions. Each
descriptor remains independent, so four isolated test contexts can progress
concurrently.

Retained helpers
----------------

C retains exactly 21 helpers with the prefix ``rust_helper_irq_mc_``.
Declarations are in ``include/linux/irq-move-completion-rust.h`` and
definitions are in ``kernel/irq/migration.c``:

* descriptor/IRQ-data projections and hierarchy-parent projection;
* pending-affinity-bit read, set, and clear;
* disabled, masked, per-CPU, and process-context-capability projections;
* installed affinity and force-completion callback observations;
* pending-mask empty, online-intersection, and clear operations;
* frozen ``irq_do_set_affinity()`` programming;
* installed chip mask, unmask, and force-completion callbacks;
* raw descriptor-lock assertion and the retained per-CPU warning.

Each helper has one owner boundary, is unexported, is nonempty where it
performs executable work, and has no tail call to a selected entry. The seven
Native test controls use the distinct prefix ``rust_irq_move_test_`` and are
not helpers.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, and RT adjacent Rust objects directly define all five entries.
Native, KASAN Native, KCSAN, Native adjacent, and RT adjacent KUnit roles
register the focused fixture and contain all seven test controls.

With the package disabled or the direct Rust config disabled, all five
original C bodies remain complete in ``kernel/irq/migration.c``. C-only
disables ``CONFIG_RUST`` and builds those bodies independently. Fallback and
C-only objects contain no direct Rust definition, helper, or control leakage.
Fallback-test, C-only-test, and KASAN-test execute the public real-descriptor
case through the complete C implementation.

Focused and adjacent tests
--------------------------

The focused suite is ``irq-move-completion-state`` in
``lib/tests/test_irq_move_completion_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=irq-move-completion-state
   kunit.filter_glob=irq-move-completion-state.irq_move_test_public_lifecycle
   kunit.filter_glob=irq-move-completion-state.irq_move_test_pending_fixup_state
   kunit.filter_glob=irq-move-completion-state.irq_move_test_masked_transition_state
   kunit.filter_glob=irq-move-completion-state.irq_move_test_active_hierarchy_state
   kunit.filter_glob=irq-move-completion-state.irq_move_test_failure_rollback
   kunit.filter_glob=irq-move-completion-state.irq_move_test_concurrent_four_workers

Direct roles run all six cases. Inverse roles run only the public lifecycle
case. The public case uses a real allocated sparse descriptor, installed chip
callbacks, the real pending target mask, and the existing descriptor lock.
The focused cases cover pending absence, online-target intersection, forced
cleanup, per-CPU rejection, empty masks, absent affinity callbacks,
``-EBUSY`` retry and mask preservation, successful mask consumption,
disabled and already-masked active moves, mask/move/unmask order, hierarchy
callback selection, deferred-move capability, the three rollback points, and
four isolated workers performing 64 cycles each at SMP4. SMP1 skips only the
four-worker case.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=irq-affinity-state
   kunit.filter_glob=irq-enable-disable-state
   kunit.filter_glob=irq-chip-transition-state
   kunit.filter_glob=irq_descriptor_ref_state
   kunit.filter_glob=irq-domain-state
   kunit.filter_glob=irq-thread-state
   kunit.filter_glob=irq_test_cases.irq_cpuhotplug_test
   kunit.filter_glob=irq_test_cases.irq_resend_hw_retrigger_test

They verify the frozen pending-move producer, D4 state and locking, D3
callback transitions, D2 descriptor lifetime, domain and threaded ownership,
real CPU-hotplug migration, and frozen Wave 7 resend separation.

Verification evidence
---------------------

The final build matrix passes 13 ``LLVM=1 W=1`` roles with zero package
diagnostics. Native was rebuilt after the Clippy safety-comment correction;
the other 12 formal roles were rebuilt after formatting and the KUnit
semantic fixes. The focused KUnit matrix starts 14 kernels, selects 54
cases, passes 50, skips the four expected SMP1 concurrency cases, and fails
none. Thirteen exact-selector starts pass all 18 selected suite/case results.

The adjacent matrix starts 80 kernels over five roles. It selects 378 cases,
passes 366, skips 12 expected SMP1 concurrency cases, and fails none.
Ownership and helper/adapter checks cover 13 roles, exactly five direct
entries, 21 helpers, and seven controls. Disassembly covers the seven direct
Rust roles, including helper reachability, state branches, hierarchy
selection, and mask/move/unmask order.

Strict-frame restoration passes ten roles and 24 objects with identical
configuration bytes, strict ``FRAME_WARN`` builds, and restored object
hashes. All 48 external-module probes pass, and all seven negative gates
reject their intended mutations. Native and Production Clippy and rustdoc are
clean; restoring the ordinary Rust objects after Clippy produces bytes
identical to the formatted builds.

The final sequential startup matrix accepts all ten SMP1/SMP4 frames; every
accepted frame contains only the expected missing-root panic. Two earlier RT
SMP1 pre-panic QEMU exits and one of five identical diagnostic samples were
retained as infrastructure evidence: each had exit status zero, no fatal
pattern, and truncated console output. A same-image retry and the final
sequential matrix reached the exact kernel panic, while all kernel fatal
checks continued to reject any warning, BUG, Oops, detector report, or
non-root panic.

External-module ABI
-------------------

GPL and proprietary modules compile the unchanged descriptor, IRQ-data, and
irqchip layouts. Both license classes link ordinary ``irq_set_chip()`` and
reject GPL-only ``irq_set_affinity()`` without the GPL license. Both classes
reject all five selected entries, all 21 helpers, and all seven Native test
controls. Native, Fallback, C-only, and Production publish the identical
export table.

Risk: A projection or ordering defect can lose a pending target, retry or
consume the wrong bit, call affinity while the chip is masked incorrectly,
invoke the wrong hierarchy callback, or leave pending state changed after a
rollback. A configuration defect can retain a C adapter, leak a helper or
control, omit a direct role, lose C-only or Fallback support, or change an
export category.

Exit condition: Remove a retained boundary only when Rust can own its named
descriptor or IRQ-data layout, pending-mask storage, lock contract, hierarchy
lifetime, frozen affinity entry, chip callback, diagnostic, cpumask
primitive, or export metadata without changing callback order, retry result,
rollback, or external-module ABI. The package exits only after all five direct
definitions, the complete 21-helper boundary, full Fallback and C-only
implementations, and every required build, focused, failure, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.
