.. SPDX-License-Identifier: GPL-2.0

Wave 8 native IRQ chip transition state
=======================================

Scope
-----

This package owns the closed descriptor transition from activation through
startup, masking, acknowledgment, unmasking, disabling, shutdown, and final
domain deactivation. Rust directly defines thirteen production entries in
``rust/kernel/irq_chip_transition.rs`` and owns callback selection, state-bit
publication, disable-depth changes, managed activation decisions, resend order,
per-CPU mask publication, threaded EOI order, warning decisions, and injected
failure rollback.

The fixed ``irq-chip-driver-state`` candidate was rejected before code changes.
``kernel/irq/chip.c`` mixes descriptor field setters, handler installation,
activation and enable/disable, flow-handler dispatch, hierarchical parent
delegation, PM references, and deprecated CPU on/offline sweeps. These groups
have different callers, locks, lifetimes, and final-release models. Moving
them together would either absorb flow dispatch and parent ABIs into Rust or
leave C helpers that choose and execute partial lifecycle transitions.

The accepted replacement is ``irq-chip-transition-state``. It starts with a
live descriptor that already owns an installed chip and ends after the
corresponding chip callback, state publication, disable depth, resend
integration, domain activation, or per-CPU mask transition. It does not
install or replace chips or handlers and does not own flow dispatch, hierarchy
policy, affinity policy, PM references, or driver storage release.

``CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE`` depends on ``RUST`` and defaults to
enabled. ``CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST`` depends on ``KUNIT``
and registers fixtures only when the native package is also enabled. The public
lifecycle case runs with either complete C or native Rust selected.

Production entries
------------------

Rust directly defines these thirteen production entries:

* ``irq_activate()``
* ``irq_activate_and_startup()``
* ``irq_startup()``
* ``irq_startup_managed()``
* ``irq_disable()``
* ``irq_shutdown()``
* ``irq_shutdown_and_deactivate()``
* ``irq_percpu_enable()``
* ``irq_percpu_disable()``
* ``mask_irq()``
* ``mask_ack_irq()``
* ``unmask_irq()``
* ``unmask_threaded_irq()``

All thirteen are C-internal entries and are unexported. The former private
``__irq_startup_managed()``, ``irq_enable()``, ``__irq_startup()``, and
``__irq_disable()`` decisions are Rust-private functions, not additional
production entries or C adapters. ``mask_ack_irq()`` is promoted from the
former file-private inline helper because flow handlers call it directly and
it owns combined mask-and-ack state publication.

No public C entry tail-calls a private Rust body. Disabling the migration
option restores every complete original C body. C-only compiles the same
inverse implementation independently.

State transitions
-----------------

``irq_activate()`` calls the frozen domain activation entry only for an
unmanaged interrupt and returns its result. A managed interrupt defers domain
activation to managed startup and returns success without changing state.

``irq_startup()`` resets disable depth to zero. An already started descriptor
only re-enables. Otherwise Rust selects normal, managed, or abort startup:

1. Normal startup runs automatic affinity setup before or after the chip
   callback according to the chip's pre-startup flag.
2. Managed startup clears managed shutdown, checks the online CPU intersection,
   activates the domain once, programs the selected affinity, and starts.
3. Abort sets depth one and managed shutdown. A forced attempt or failed
   managed activation records the retained warning.

The chip startup callback has priority. After it returns, Rust clears disabled,
clears masked, and publishes started state. Without a startup callback, Rust
uses enable and unmask fallback. A requested resend check runs last.

``irq_startup_managed()`` clears managed shutdown, decrements depth exactly
once, and restarts only when the resulting depth is zero.

``mask_irq()`` publishes masked only when an installed mask callback completes.
``unmask_irq()`` clears masked only when an installed unmask callback completes.
``mask_ack_irq()`` prefers a combined mask-ack callback. Its fallback masks the
descriptor, then invokes acknowledge only when installed.

``irq_disable()`` decides lazy versus unlazy disable from the retained
descriptor setting. An installed disable callback publishes disabled followed
by masked. Without that callback, unlazy disable falls back to masking; lazy
disable publishes only disabled. Repeated disable applies the recursive mask
rule only when requested.

``irq_shutdown()`` clears resend state, increments depth, and, for a started
descriptor, selects the shutdown callback or recursive disable fallback before
clearing started. ``irq_shutdown_and_deactivate()`` then always invokes the
unchanged frozen domain deactivation entry.

Per-CPU enable prefers enable over unmask and publishes the per-CPU bit after
the callback. Per-CPU disable prefers disable over mask and clears the bit
after the callback. ``unmask_threaded_irq()`` invokes EOI first when the chip
requests threaded EOI, then applies normal unmask.

Injected test failures occur after mask, mask-ack, unmask, startup, disable, or
per-CPU publication. Rust restores the exact prior descriptor state, disable
depth where owned, and per-CPU bit, records rollback, and permits a clean retry.
Hardware callbacks are idempotent test doubles; production paths contain no
artificial failure injection.

Ownership and concurrency
-------------------------

Rust owns every decision and release of transient transition state. The
original production callers retain the descriptor, bus, IRQ, and context lock
contracts; these entries do not acquire new locks and do not change callback
context. Concurrent transitions on different descriptors can proceed
independently.

``struct irq_desc``, ``struct irq_data``, ``struct irq_chip``, cpumasks, raw
locks, and state-bit encoding remain C layouts. C retains the embedded chip
callback ABI, descriptor state-word reads and writes, depth storage, chip flag
projection, callback-presence and invocation adapters, mask primitives, the
online mask, lazy-disable setting, warning formatting, and calls into the
frozen IRQ-domain, IRQ-affinity, and IRQ-resend entries.

The focused four-worker case allocates four isolated contexts, gives each
worker its own context and completion pair, pins workers to different online
CPUs, releases one gate, and performs 64 complete startup-to-deactivation
cycles per worker. It checks every selected callback count, final disabled and
masked state, depth one, empty per-CPU mask, and domain activation/deactivation
counts. SMP1 skips only this case.

Retained helpers
----------------

C retains exactly 21 helpers with the prefix ``rust_helper_irq_chip_tr_``.
Declarations are in
``include/linux/irq-chip-transition-rust.h`` and definitions are in
``kernel/irq/chip.c``:

* Six state and depth operations: read, set, clear, depth read, depth set, and
  chip-flag read.
* Two callback-ABI operations: callback-presence test and invocation of the
  callback selected by Rust.
* Six mask operations: affinity-mask projection, online intersection, per-CPU
  set, clear, test, and lazy-disable test.
* Six frozen-entry operations: domain activate/deactivate, automatic and
  managed affinity setup/programming, and resend check/clear.
* One warning primitive selected by Rust.

The exact helper list is generated and checked by the ownership audit. Each
helper is declared once, defined once, nonempty in disassembly, unexported,
and contains no selected-entry tail call. Native, KASAN Native, KCSAN, Native
adjacent, and RT adjacent Rust objects reference all 21 helpers. Production
and the formal RT role remove the test-only ``percpu_test`` reference when
KUnit is compiled out and reference the remaining 20 helpers; C still retains
the complete public helper inventory.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, and RT adjacent Rust objects directly define all thirteen entries.
The KUnit direct roles reference all 21 helpers. Production and the formal RT
role contain no controls and reference the remaining 20 helpers. Native, KASAN
Native, KCSAN, Native adjacent, and RT adjacent contain all fourteen test
controls.

Fallback, non-direct KASAN, and C-only objects define all thirteen original C
bodies and contain no helper, direct Rust entry, or test control.
Fallback-test, C-only-test, and KASAN-test execute only the public lifecycle
case through the complete C implementation. Their adjacent suites are enabled
independently. C-only-test disables Rust.

Focused and adjacent tests
--------------------------

The focused suite is ``irq-chip-transition-state`` in
``lib/tests/test_irq_chip_transition_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=irq-chip-transition-state
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_public_lifecycle
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_startup_state
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_managed_activation_state
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_mask_disable_shutdown_state
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_failure_rollback
   kunit.filter_glob=irq-chip-transition-state.irq_chip_trans_test_concurrent_four_workers

Native runs six cases; inverse roles run only the public lifecycle case.
Seven failure points cover mask, mask-ack, unmask, startup, disable, per-CPU
enable, and per-CPU disable rollback. The managed case checks normal, online
CPU absence, forced warning, failed activation, and combined
activation/startup ordering.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=irq_descriptor_ref_state
   kunit.filter_glob=irq_test_cases.irq_descriptor_action_state_test
   kunit.filter_glob=irq-domain-state
   kunit.filter_glob=irq-affinity-state
   kunit.filter_glob=irq-thread-state
   kunit.filter_glob=irq_work
   kunit.filter_glob=rcu_callback_lifecycle

Native, Fallback-test, and real PREEMPT_RT roles run every selector at SMP1 and
SMP4. They verify the frozen descriptor-reference, descriptor-query, domain,
affinity, threaded-IRQ, IRQ-work, and RCU callback state boundaries.

Verification evidence
---------------------

The final build matrix passes 13 ``LLVM=1 W=1`` roles with zero package
diagnostics and an identical final rebuild. The focused KUnit matrix starts 14
kernels, selects 54 cases, passes 50, skips four expected SMP1 concurrency
cases, and fails none. Thirteen exact-selector starts pass all 18 selected
cases. The adjacent matrix starts 42 kernels, selects 278 cases, passes 268,
skips ten expected SMP1 concurrency cases, and fails none. All 16 startup-only
SMP1/SMP4 boots produce only the expected missing-root panic.

Ownership audit covers all 13 roles, disassembly covers the seven direct
roles, and strict-frame restoration passes ten trees and 38 objects with
configuration and object bytes restored unchanged. All 48 external-module
probes, all seven negative gates, Native and Production Clippy, Native and
Production rustdoc, focused Sphinx, clang-format, strict checkpatch, and
commit-email checks pass.

External-module ABI
-------------------

All thirteen selected entries, all 21 helpers, and all fourteen Native test
controls are unexported. GPL and proprietary external modules cannot link them
in Native, Fallback, C-only, or Production builds, and none appears in
``Module.symvers``. External modules compile unchanged descriptor, IRQ-data,
and irqchip layouts for both licenses.

Retained GPL-only ``irq_set_affinity()`` stays GPL-only while ordinary
``irq_set_chip()`` remains linkable by both license classes. This keeps the
export-category probe independent of the unexported package symbols.

Risk: A layout or projection defect can corrupt the descriptor state word,
disable depth, chip flags, callback table, or per-CPU mask. A transition
defect can publish state before or after the wrong callback, lose the
managed-shutdown decision, invoke EOI or acknowledgment in the wrong order,
skip resend handling, omit domain activation or deactivation, or leave partial
state after rollback. A configuration or ownership defect can leak a helper or
test control, retain a C adapter in a direct role, lose a complete C fallback,
or expose an unexported selected boundary.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, state word, mask, lock contract, callback ABI, frozen domain or resend
entry, diagnostic, allocator, or export metadata without changing descriptor
bytes, transition order, callback lifetime and context, rollback result, or
external-module ABI. The package exits only after all 13 direct definitions,
the complete 21-helper boundary, full Fallback and C-only implementations,
and every required build, KUnit, failure, concurrency, adjacent, startup,
frame, ownership, disassembly, ABI, negative-gate, lint, documentation, and
package check pass.
