.. SPDX-License-Identifier: GPL-2.0

Wave 8 native IRQ enable and disable state
==========================================

Scope
-----

This package owns the closed nested disable and enable-depth protocol for a
live IRQ descriptor. It starts with an IRQ number whose descriptor and slow
bus locks follow the established caller contract, or with a descriptor whose
caller already holds the established lock. It ends after the depth change is
published, after the frozen chip transition is requested, after the retained
synchronization primitive completes, or after a warning is issued.

Rust directly defines eight production entries in
``rust/kernel/irq_enable_disable.rs`` and owns disable-depth publication,
zero-to-one disable decisions, balanced-enable selection, suspended and
unbalanced-enable warning decisions, ``IRQ_NOPROBE`` publication, NMI alias
selection, synchronization order, failure rollback, and final publication.

The fixed ``irq-manage-state`` candidate was rejected before code changes.
``kernel/irq/manage.c`` contains several independent lifecycles. Synchronize
entries observe hard-IRQ activity, chip state, redirect work, and thread
waiters. Affinity and threaded-action state are already directly owned by
frozen Wave 7 Rust packages. Request, shared-action, trigger, wake, resource,
PM, and setup/release paths own actions, callbacks, references, and teardown.
Combining those families would reopen frozen work or leave partial C adapters
for unrelated state machines.

The accepted replacement is ``irq-enable-disable-state``. It owns only the
isolated reference-depth protocol. It does not own descriptor lookup lifetime,
chip callbacks, IRQ activation or startup internals, suspend policy, affinity,
threaded actions, request and free sequencing, trigger configuration, wake
configuration, or action storage.

``CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE`` depends on ``RUST`` and defaults to
enabled. ``CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST`` depends on ``KUNIT``
and ``IRQ_DOMAIN`` and defaults to ``KUNIT_ALL_TESTS``.

Production entries
------------------

Rust directly defines these eight production entries:

* ``disable_irq_nosync()`` -- ordinary export
* ``disable_irq()`` -- ordinary export
* ``disable_hardirq()`` -- GPL-only export
* ``disable_nmi_nosync()`` -- unexported
* ``__disable_irq()`` -- unexported
* ``__enable_irq()`` -- unexported
* ``enable_irq()`` -- ordinary export
* ``enable_nmi()`` -- unexported

The four public entry definitions are no longer C tail-call shells. The
former static no-sync helper and the locked enable body are Rust-private
functions, not additional production entries. ``disable_nmi_nosync()`` and
``enable_nmi()`` directly define their NMI names and select the same shared
transitions as the matching ordinary entries.

Export metadata remains in ``kernel/irq/manage.c`` after the migration
branch, so every direct, Fallback, C-only, and Production implementation
publishes the same four symbols with the same three ordinary and one GPL-only
category. The four internal entries and the NMI names remain unexported.

The retained ``synchronize_irq()`` and ``synchronize_hardirq()`` APIs remain
ordinary ``EXPORT_SYMBOL`` entries in C. Their handler-wait, pending-chip,
redirect-work, and threaded-waiter protocols are observation primitives used
by Rust after the descriptor lock is released.

State transitions
-----------------

``disable_irq_nosync()`` acquires the original global descriptor reference,
descriptor lock, and slow-bus lock, reads and increments depth, and requests
the frozen ``irq_disable()`` transition only on the zero-to-one edge. Repeated
disable changes only depth. Missing or rejected descriptors make no state
change.

``disable_irq()`` first applies the original sleeping-context annotation. It
then performs the locked depth transition, releases the descriptor and slow
bus locks, and calls retained ``synchronize_irq()`` only after release.
``disable_hardirq()`` uses the same locked transition and returns the result of
retained ``synchronize_hardirq()``. An absent descriptor returns false.

``__disable_irq()`` assumes that its caller already holds the established
descriptor lock contract. It owns the depth increment and zero-to-one handoff
without reacquiring any lock. PM and request setup retain their existing
caller-owned locks.

``__enable_irq()`` also inherits the caller's lock. Depth zero emits the
retained unbalanced-enable warning. Depth one rejects a suspended descriptor,
sets ``IRQ_NOPROBE``, and calls frozen ``irq_startup(desc, IRQ_RESEND,
IRQ_START_FORCE)``. Depth greater than one decrements depth and performs no
chip transition. Public ``enable_irq()`` acquires the original descriptor and
slow-bus locks first, rejects a missing chip with the retained warning, and
returns without state change for an absent descriptor.

``enable_nmi()`` directly performs the public locked enable selection.
``disable_nmi_nosync()`` directly performs the matching no-sync transition.
Neither NMI entry is retained as a C wrapper.

The three Native failure points occur after the disable-depth write, after the
depth-one enable ``IRQ_NOPROBE`` write, and after a depth-greater-than-one
enable decrement. Rust restores the exact old depth or noprobe bit, records
the rollback, and permits a clean retry. A failure occurs before any
irreversible frozen chip transition. Production paths contain no artificial
failure injection.

Ownership and concurrency
-------------------------

Public entries serialize through the original descriptor and slow-bus lock.
Internal entries inherit the established caller lock. Rust adds no lock and
no descriptor state field. Different descriptors can progress concurrently,
and each call keeps the original callback context and the release-before-sync
ordering.

C retains the ``struct irq_desc``, ``struct irq_data``, and
``struct irq_chip`` layouts; descriptor depth, interrupt state, settings bits,
lock, chip pointer, and lifetime; descriptor-reference lookup and RCU
handling; suspended-state, noprobe, depth, and chip-presence projections;
frozen chip-transition handoff; synchronization primitives; warning formats;
and the complete original C bodies.

The focused four-worker case allocates four isolated descriptor fixtures,
pins one worker to each online CPU, releases a common gate, and executes 64
cycles per worker. Each cycle performs two nested disables and two enables and
checks depth, state publication, chip-transition counts, completion, and
cleanup. SMP1 skips only this case.

Retained helpers
----------------

C retains exactly 15 helpers with the prefix ``rust_helper_irq_ed_``.
Declarations are in ``include/linux/irq-enable-disable-rust.h`` and
definitions are in ``kernel/irq/manage.c``:

* Descriptor acquisition and release: global-reference plus
  descriptor/slow-bus lock, and the matching unlock and slow-bus release.
* State projection and publication: depth read/write, suspended-state read,
  noprobe read/write, and chip-presence read.
* Preconditions and frozen transitions: sleeping-context annotation, frozen
  chip disable, and frozen forced startup with resend.
* Retained observation primitives: ``synchronize_irq()`` and
  ``synchronize_hardirq()``.
* Retained diagnostics: unbalanced-enable and missing-chip-enable warnings.

Each helper has one owner boundary, is unexported, is nonempty in
disassembly, and has no selected-entry tail call. Native, KASAN Native, KCSAN,
Native adjacent, and RT adjacent KUnit Rust objects reference all 15 helpers.
Production and the formal RT role compile out the test-only noprobe read and
reference the other 14 helpers. C retains the complete 15-helper inventory.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, and RT adjacent Rust objects directly define all eight entries.
Native, KASAN Native, KCSAN, Native adjacent, and RT adjacent register the
focused KUnit fixture and contain all nine test controls.

Fallback, non-direct KASAN, and C-only compile all eight original C bodies
with no package direct definition, helper, or test-control leakage.
Fallback-test, C-only-test, and KASAN-test execute the public lifecycle case
through the complete C implementation. C-only and C-only-test disable
``CONFIG_RUST`` and build independently.

Focused and adjacent tests
--------------------------

The focused suite is ``irq-enable-disable-state`` in
``lib/tests/test_irq_enable_disable_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=irq-enable-disable-state
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_public_lifecycle
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_depth_transition_state
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_synchronization_state
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_nmi_alias_state
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_failure_rollback
   kunit.filter_glob=irq-enable-disable-state.irq_enable_test_concurrent_four_workers

Direct roles run all six cases. Inverse roles run only the public lifecycle
case. The depth case covers zero, nested, suspended, and non-final depth
transitions. The synchronization case checks no-sync, full, hard-IRQ, and NMI
ordering. The NMI case checks both direct entry names. The rollback case
injects the three failures listed above.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=irq-chip-transition-state
   kunit.filter_glob=irq_descriptor_ref_state
   kunit.filter_glob=irq_test_cases.irq_descriptor_action_state_test
   kunit.filter_glob=irq-domain-state
   kunit.filter_glob=irq-affinity-state
   kunit.filter_glob=irq-thread-state
   kunit.filter_glob=irq_work
   kunit.filter_glob=rcu_callback_lifecycle

Native adjacent, Fallback-test, and RT adjacent roles enable all eight
selectors and run each at SMP1 and SMP4. KASAN-test enables only the
chip-transition and descriptor-reference C fallback public cases; the other
six selectors are compiled out by configuration.

Verification evidence
---------------------

The final build matrix passes 13 ``LLVM=1 W=1`` roles with zero package
diagnostics and an identical final rebuild. The focused KUnit matrix starts
14 kernels, selects 54 cases, passes 50, skips four expected SMP1
concurrency cases, and fails none. Thirteen exact-selector starts pass all 18
selected cases.

The adjacent matrix starts 52 kernels. Full adjacent roles select 308 cases
with 295 passes, 13 expected SMP1 skips, and no failures; KASAN-test passes
four configured C fallback public cases, for 312 selected cases and 299
passes overall. All ten formal SMP1/SMP4 startup-only boots produce only the
expected missing-root panic.

Ownership covers 13 roles, helper/adapter checks pass, disassembly covers the
seven direct Rust roles, and strict-frame restoration passes ten roles and 24
objects with exact configuration and object restoration. All 48
external-module probes and all seven negative gates pass. Native and
Production Clippy and rustdoc are clean, with restored ordinary and Clippy
Rust objects byte-identical to their formatted final builds.

External-module ABI
-------------------

GPL and proprietary modules link ordinary ``disable_irq_nosync()``,
``disable_irq()``, and ``enable_irq()``. Only GPL modules link
``disable_hardirq()``. Both license classes reject
``disable_nmi_nosync()``, ``__disable_irq()``, ``__enable_irq()``,
``enable_nmi()``, every helper, and every Native test control. Native,
Fallback, C-only, and Production builds publish the identical four-symbol
export table. External modules compile the unchanged descriptor, IRQ-data,
and irqchip layouts for both licenses. Retained
``synchronize_irq()`` and ``synchronize_hardirq()`` remain ordinary exports.

Risk: A projection or ordering defect can corrupt disable depth, suspended
or noprobe state, chip presence, descriptor lifetime, or synchronization
order. An unbalanced enable can issue the wrong warning or skip depth
decrement. A rollback defect can leave depth or noprobe changed before a
retry. A configuration defect can lose one direct definition, retain a C
adapter, leak a helper or control, omit C-only support, or change the export
category.

Exit condition: Remove a retained boundary only when Rust can own its named
descriptor layout, lock contract, lifetime, state projection, frozen
transition, synchronization primitive, diagnostic, allocator, or export
metadata without changing lock order, nested depth, callback lifetime,
rollback result, or external-module ABI. The package exits only after all
eight direct definitions, the complete 15-helper boundary, full Fallback and
C-only implementations, and every required build, focused, failure,
concurrency, adjacent, startup, frame, ownership, disassembly, ABI,
negative-gate, lint, documentation, and package check pass.
