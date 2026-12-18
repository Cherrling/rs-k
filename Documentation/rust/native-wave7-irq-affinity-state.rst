.. SPDX-License-Identifier: GPL-2.0

Wave 7 native IRQ affinity state
================================

Scope
-----

This package closes IRQ affinity admission, explicit and forced selection,
irqchip programming, pending migration, activation-state deferral, affinity
hints, change notification, descriptor affinity updates, automatic affinity
setup, and vCPU affinity selection.
``CONFIG_RUST_IRQ_AFFINITY_STATE`` depends on ``RUST``, ``SMP``,
``IRQ_DOMAIN``, ``IRQ_DOMAIN_HIERARCHY``, and ``!AUTO_IRQ_AFFINITY``.
It selects direct Rust definitions for the twelve production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these twelve production entries:

* ``irq_can_set_affinity()``
* ``irq_can_set_affinity_usr()``
* ``irq_do_set_affinity()``
* ``irq_affinity_schedule_notify_work()``
* ``irq_set_affinity_locked()``
* ``irq_update_affinity_desc()``
* ``irq_set_affinity()``
* ``irq_force_affinity()``
* ``__irq_apply_affinity_hint()``
* ``irq_set_affinity_notifier()``
* ``irq_setup_affinity()``
* ``irq_set_vcpu_affinity()``

The entries ``irq_can_set_affinity()``, ``irq_set_affinity()``,
``irq_force_affinity()``, ``__irq_apply_affinity_hint()``,
``irq_set_affinity_notifier()``, and ``irq_set_vcpu_affinity()`` preserve
their GPL export class.
The other six entries remain internal without module exports.

Rust ownership
--------------

``rust/kernel/irq_affinity_state.rs`` holds the direct implementations with
their original signatures.
Rust owns affinity capability and admitted-user policy, housekeeping and
online-CPU filtering, irqchip callback selection, mask result handling,
effective-affinity diagnostics, thread wake decisions, pending migration
state, pending-mask updates, activation-state deferral, hint publication,
nested affinity application, notifier initialization, publication,
replacement, cancellation, reference release, descriptor affinity updates,
activation rollback, automatic affinity selection, NUMA narrowing, and vCPU
callback selection.
No C public entry uses a tail call into Rust.

The explicit affinity paths still allow changes to per-CPU interrupts.
``irq_can_set_affinity()`` only reports that balancing is unavailable.
``__irq_apply_affinity_hint()`` updates the hint, releases the descriptor
lock, ignores the nested affinity result, and then returns success.

C retains descriptor, IRQ data, chip, action, cpumask, workqueue, kref, and
notifier layouts.
C also retains raw locks, CPU masks, the online mask, NUMA-node masks,
housekeeping queries, temporary mask storage, irqchip callbacks, thread
notification logic, workqueue and kref operations, domain activation and
deactivation operations, diagnostics, and complete fallback bodies.

Retained C boundary
-------------------

The C boundary contains 57 helpers in
``include/linux/irq-affinity-state-rust.h``.
The helper prefix is ``rust_helper_irq_affinity_state_``.
Every helper is enabled only with ``CONFIG_RUST_IRQ_AFFINITY_STATE``.
Each helper provides one layout read or write, retained primitive, lock
transition, callback, mask operation, notifier operation, or diagnostic
operation.

Three additional C controls start with
``irq_affinity_state_test_active_``.
They are enabled only with ``CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST``.
They remain outside the 57-helper production prefix.
Rust adds seven test observation functions under
``rust_irq_affinity_state_test_``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ descriptor, IRQ data, chip, action, cpumask, workqueue, kref, and
       notifier layouts
     - C embedded state fields, chip callback pointers, pending mask and
       hint storage, actions, notifier work, and callback ABI
     - Retained layouts preserve the crate and callback boundary. Rust reads
       the reviewed state and owns admission, programming, migration,
       publication, selection, and release decisions.
     - admission, chip responses, hints, vCPU selection, notifier lifecycle,
       setup, update rollback, four workers, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - IRQ lookup, state transitions, mask storage, and chip queries
     - C descriptor lookup, data and descriptor relations, state reads and
       writes, chip capability and flag queries, and mask copies
     - Retained accessors project reviewed fields. Rust owns every state
       decision, callback choice, copy condition, result conversion, and
       rollback path.
     - admission, chip response and pending matrix, update rollback, setup,
       four workers, and object audits.
   * - CPU masks, housekeeping, NUMA, and scratch-mask storage
     - C online, default, housekeeping, node, temporary, and setup masks plus
       mask intersection, copy, and emptiness operations
     - Retained mask storage preserves global and per-CPU state ownership.
       Rust owns filtering order, empty-mask policy, node narrowing, and
       setup serialization.
     - chip response matrix, setup, NUMA setup, entry and progress failures,
       KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Raw descriptor locks, domain activation, and thread notification
     - C bus and descriptor locking, lock release, assertion, context
       validation, domain activation, domain deactivation, effective-mask
       warning, and thread notification
     - Retained primitives enforce the C lock and callback contracts. Rust
       owns every acquisition, release, nested-call, activation rollback,
       diagnostic, and wake decision.
     - public setters, locked update, update rollback, setup concurrency,
       hints, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Notifier initialization, publication, scheduling, and release
     - C notifier fields, kref initialization and release, work
       initialization and scheduling, cancellation, and descriptor storage
     - Retained operations preserve the notifier callback ABI and reference
       accounting primitives. Rust owns replacement order, reference
       acquisition, cancellation, cleanup, and final publication.
     - hint and notifier lifecycle, callback observation, entry and
       progress failures, four workers, and diagnostic configurations.
   * - Direct symbols, configuration, helpers, and KUnit controls
     - Rust entry module, C declarations, export metadata, complete fallback
       bodies, three C test controls, seven Rust observers, and the KUnit
       object
     - Rust directly defines all twelve entries. C retains complete fallback
       and C-only implementations, exactly 57 helpers, and three controls.
       Six entries preserve GPL exports and six entries remain internal.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk
----

An admission defect can reject a valid explicit per-CPU change or permit a
managed user-space change.
A mask defect can program an offline CPU, ignore housekeeping isolation, use
the wrong forced mask, or narrow automatic affinity outside the CPU node.
An irqchip result defect can copy a rejected mask, skip effective-affinity
validation, or fail to notify an IRQ thread after successful programming.
A pending defect can lose a migration request, overwrite a pending mask, or
fail to distinguish deferred chips and occupied mappings.
An activation defect can program an inactive IRQ or fail to restore its
activation state after a descriptor update.
A notifier defect can publish before initialization, leak a work reference,
release a live notifier, or miss synchronous cancellation.
A lock-order defect can retain a descriptor lock across a nested public call,
the setup lock, or final notifier cleanup.
A test-control defect can observe unrelated callers, retain an injected
failure, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an
opaque projection or unguarded shared access.
This package exits only when Native and Production directly define all twelve
entries.
C must retain exactly 57 helpers and three KUnit controls as the complete new
boundary.
Six entries must preserve their GPL export class and six entries must remain
internal.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own lock, mask, notifier, workqueue,
  kref, domain, or callback layout without a C projection or coupling.
* Reopen the boundary when the C helper count, helper prefix, callback scope,
  export metadata, or fallback ownership changes.

Ordering and invariants
-----------------------

1. A missing descriptor disables kernel and user-space affinity admission.
2. Per-CPU and no-balancing state disable reported affinity capability.
3. Managed affinity still permits the kernel admission query and denies the
   user-space admission query.
4. Direct affinity programming requires a live chip and its affinity
   callback.
5. A managed interrupt selects the housekeeping intersection only when that
   intersection contains an online CPU.
6. The selected mask intersects the online mask before it is tested for
   emptiness or passed to an irqchip callback.
7. A non-forced empty mask returns ``-EINVAL`` without an irqchip callback.
8. A forced call passes the original requested mask to the irqchip callback.
9. ``IRQ_SET_MASK_OK`` and ``IRQ_SET_MASK_OK_DONE`` copy the requested mask
   back to IRQ data.
10. ``IRQ_SET_MASK_OK``, ``IRQ_SET_MASK_OK_NOCOPY``, and
    ``IRQ_SET_MASK_OK_DONE`` all validate effective affinity and notify
    threads before they return success.
11. Any other irqchip result returns unchanged without copying or notifying.
12. A locked update for an inactive interrupt defers chip programming only
    when ``IRQD_AFFINITY_ON_ACTIVATE`` is set.
13. Deferred activation stores the requested affinity and effective affinity,
    sets ``IRQD_AFFINITY_SET``, and skips the irqchip callback.
14. Deferred-move chips and already pending interrupts store a pending mask
    without calling the irqchip callback.
15. A non-forced ``-EBUSY`` returns from generic-pending configurations are
    converted to a pending mask and success.
16. Notifier work acquires one work reference before scheduling and releases
    that reference on scheduling failure or for already queued work.
17. A locked affinity update marks ``IRQD_AFFINITY_SET`` after programming
    or pending publication.
18. Descriptor affinity updates return ``-EOPNOTSUPP`` in reservation mode.
19. Descriptor affinity updates hold the bus and descriptor locks over the
    started and managed checks, deactivation, metadata publication, mask
    publication, reactivation, and final unlock.
20. Descriptor affinity updates deactivate an active interrupt before state
    publication and reactivate it after mask publication.
21. Public set calls validate the IRQ, acquire the descriptor lock, run the
    locked update, and release the descriptor lock before they return.
22. Hint application holds the descriptor lock only over hint publication.
23. Hint application applies a non-NULL mask only after lock release and only
    when the caller requests affinity application.
24. Hint application ignores the nested affinity result and returns success.
25. Notifier publication requires process context and rejects a missing or NMI
    descriptor before it changes state.
26. A non-NULL notifier receives its IRQ, kref, and work initialization before
    it is published.
27. Notifier publication exchanges the descriptor pointer under the
    descriptor lock and releases that lock before old-notifier cleanup.
28. Old-notifier cleanup cancels work, drops any returned work reference, and
    then drops the base reference.
29. Automatic setup runs with the descriptor lock held by its production
    caller.
30. Automatic setup returns success without programming when affinity
    capability is absent.
31. Automatic setup holds the setup lock from default selection through the
    final irqchip call.
32. Automatic setup retains current affinity only for managed or explicitly
    set interrupts whose current mask intersects online CPUs.
33. Automatic setup falls back to online CPUs when the selected mask is empty
    after online filtering.
34. Automatic setup narrows the selected mask to the CPU node only when the
    node mask intersects the selected mask.
35. Automatic setup releases the setup lock after irqchip programming.
36. vCPU affinity holds the descriptor lock during hierarchy traversal and
    invokes only the first chip with a vCPU callback.
37. vCPU affinity releases the descriptor lock before it returns the callback
    result or ``-ENOSYS``.
38. Test observation applies only to descriptors, IRQ data, or IRQ numbers
    owned by the KUnit configuration.
39. Injected failures clear themselves before returning and never leave a
    pending failure armed.

Testing
-------

``CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``IRQ_AFFINITY_STATE_KUNIT_TEST``.
It registers the ``irq-affinity-state`` suite.
The failure-injection, hint, vCPU, and notifier checks use
``noinline_for_stack`` helpers so KASAN keeps each frame within the
2048-byte limit.
The setup tests hold the descriptor lock to preserve the production lock
order between IRQ descriptors and the automatic-setup mask lock.
The Native configuration contains nine cases:

1. Invalid IRQ admission, missing callbacks, capability state, IPI admission,
   empty masks, forced calls, and NMI rejection.
2. All irqchip result codes, mask copy and effective-affinity rules, pending
   migration, deferred-chip behavior, activation deferral, and rollback.
3. Hint publication and nested application, vCPU hierarchy selection, and
   notifier callback, cancellation, replacement, and final release.
4. Automatic setup with default, explicit, managed, empty, missing-callback,
   and NUMA selection.
5. Descriptor update admission, managed-state publication, started and
   managed rejection, activation rollback, and mask replacement.
6. Four worker threads with four iterations across admission, explicit and
   forced set, direct programming, hint application, setup, descriptor
   update, and vCPU selection.
7. Complete observation of all twelve native entries in one lifecycle.
8. Entry-stage injection and successful retry for all twelve native entries.
9. Progress-stage injection, rollback, restoration, and successful retry for
   all twelve native entries.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 72 cases.
All 72 pass with no failure, skip, or diagnostic report.

Temporary KUnit configurations for Fallback and C-only run the six common
cases at SMP1 and SMP4.
The four starts select 24 cases.
All 24 pass through the complete C paths.
The final Fallback and C-only images disable KUnit again.

The adjacent Native configuration selects seventeen built suites at SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, worker-pool lifecycle, work-item lifecycle, RCU callback
lifecycle, D1 RCU grace-period state, D2 SRCU grace-period state, D3 Tasks
RCU state, D4 per-CPU rwsem state, D5 stop-machine state, D6 rescuer state,
E1 IRQ domain state, and E2 IRQ affinity state.
The seventeen starts select 126 cases.
All 126 pass with no failure, skip, or diagnostic report.

Production, Fallback, C-only, and KASAN final startup checks at SMP1 and SMP4
reach only the expected missing-root-filesystem panic.
KUnit stays disabled in all final startup images.
Those eight starts contain only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KCSAN, PREEMPT_RT with lockdep, and Production pass
their final ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final build class images are Native ``#192``, Fallback ``#99``,
C-only ``#93``, KASAN ``#82``, KASAN Native ``#95``, KCSAN ``#94``,
PREEMPT_RT ``#94``, and Production ``#95``.

Full KASAN builds with the normal 2048-byte frame warning limit encounter
two existing unrelated failures.
``fs/coredump.c`` reports 2072 bytes for ``vfs_coredump`` in both KASAN
classes.
KASAN Native also reports 2200 bytes for
``wq_resc_test_failure_matrix()`` in
``lib/tests/workqueue_rescuer_state_kunit.c``.
This package does not change either file.
Final full KASAN images use ``-Wframe-larger-than=4096``.
The package C, Rust, and KUnit objects pass separate strict ``W=1`` builds
with the normal 2048-byte limit.

The object audit reports all twelve production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 57 helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all twelve C production
definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all twelve C entries.

All builds preserve six GPL exports and six unexported entries.
The six exported entries appear in ``vmlinux.symvers`` as
``EXPORT_SYMBOL_GPL``.
Rust generates no automatic module export for an entry, helper, or KUnit
observer.

KUnit builds expose seven Rust test symbols under
``rust_irq_affinity_state_test_`` plus three C test controls.
Production, Fallback, C-only, and KASAN expose none.
The ``lib/tests/irq_affinity_state_kunit.o`` object is present only in
Native, KASAN Native, KCSAN, and PREEMPT_RT.

An external GPL probe references all six exported entries and compiles
against Native, Fallback, and Production.
Modpost resolves all six GPL symbols on all three builds.
A second external probe references all six internal entries.
Modpost rejects every internal reference as undefined on Native, Fallback,
and Production.
