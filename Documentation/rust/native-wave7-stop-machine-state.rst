.. SPDX-License-Identifier: GPL-2.0

Wave 7 native stop-machine state
================================

Scope
-----

This package closes the stop-machine request, acknowledgment, callback,
interrupt-transition, inactive-CPU settlement, and completion boundary.
``CONFIG_RUST_STOP_MACHINE_STATE`` depends on ``RUST`` and ``SMP``.
It selects direct Rust definitions for the stop-machine entry set.
``SCHED_SMT`` adds the core-locked entry.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

All validation configurations enable ``SCHED_SMT``.
Rust directly defines these four production entries:

* ``stop_machine()``
* ``stop_machine_cpuslocked()``
* ``stop_core_cpuslocked()``
* ``stop_machine_from_inactive_cpu()``

Rust ownership
--------------

``rust/kernel/stop_machine_state.rs`` defines the production entries with
their original signatures.
Rust owns request setup, completion accounting, multi-CPU state transitions,
acknowledgment, IRQ disable and restore order, callback selection,
inactive-CPU busy-wait settlement, rollback, and final results.
Rust also implements the retained multi-CPU callback ABI
``rust_stop_machine_multi_cpu_stop``.

C retains per-CPU stoppers, stop work queues, raw locks, completions, CPU
masks, interrupt and RCU operations, callback ABI layouts, serialization
locks, and complete fallback implementations.

Retained C boundary
-------------------

The C boundary contains 40 helpers in
``include/linux/stop-machine-state-rust.h``.
The helper prefix is ``rust_helper_stop_machine_``.
Every helper is enabled only with ``CONFIG_RUST_STOP_MACHINE_STATE``.
Each helper provides one layout access, retained primitive, callback ABI
operation, lock transition, completion operation, or diagnostic operation.
The SMT mask helper remains conditional on ``CONFIG_SCHED_SMT``.

Five additional C controls start with ``rust_stop_machine_state_test_``.
They are enabled only with ``CONFIG_STOP_MACHINE_STATE_KUNIT_TEST``.
They remain outside the 40-helper production prefix.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Initialization, CPU counts, masks, and SMT topology
     - C ``stop_machine_initialized``, CPU counts, online and active masks,
       SMT sibling masks, and current-CPU identity
     - Retained CPU and topology state supplies the participant set. Rust
       selects the early-boot or initialized path, computes participant
       counts, and chooses the callback mask.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Request, completion, and acknowledgment layouts
     - C ``multi_stop_data``, ``cpu_stop_done``, state values, atomic count,
       result field, and completion storage
     - Retained request and completion layouts preserve the crate boundary.
       Rust initializes requests, publishes state, accounts participants,
       waits for completion, reads results, and rolls back failures.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, and disassembly.
   * - Stopper queues, serialization, locks, and completions
     - C per-CPU stoppers, stop work queues, stop-CPU mutex, completion
       initialization and wait, and CPU hotplug read locks
     - Retained queues and locks supply serialization and completion
       ownership. Rust owns lock order, queue decisions, completion order,
       inactive trylock settlement, and unlock paths.
     - all entries, early boot, inactive CPU, failure matrix, rollback, four
       workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Interrupt transitions, callback invocation, and diagnostics
     - C local IRQ save, disable, hard-disable, and restore; NMI watchdog and
       RCU diagnostics; callback invocation; lockdep and inactive assertions
     - Retained interrupt and callback primitives preserve architecture and
       diagnostic contracts. Rust owns when these operations run, callback
       selection, interrupt order, error propagation, and final restoration.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, PREEMPT_RT lockdep, and disassembly.
   * - Multi-stop protocol and entry state machines
     - Rust direct entry implementations over the retained request,
       stopper, completion, lock, mask, interrupt, and callback primitives
     - Rust owns request setup, entry checks, progress checks, PREPARE,
       DISABLE_IRQ, RUN, and EXIT transitions, acknowledgment, callback
       selection, inactive local execution, remote settlement, rollback, and
       final results.
     - policy, all entries, early boot, inactive CPU, failure matrix,
       rollback, four workers, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Direct symbols, configuration, helpers, callback, and KUnit controls
     - Rust entry module, C declarations, metadata, fallback bodies, retained
       callback ABI, five C test controls, and KUnit object
     - Rust directly defines all four entries. C retains complete fallback and
       C-only implementations, 40 helpers, and five KUnit-only controls. Two
       entries keep GPL exports and two entries remain unexported.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, and KUnit isolation.

Risk
----

A request-setup defect can use the wrong CPU mask, participant count, or
early-boot path.
It can omit the CPU hotplug lock or mix initialized and pre-initialization
state.

A completion defect can initialize the wrong count, observe a result before
publication, lose a callback result, or unlock before all stoppers finish.
An inactive-CPU defect can sleep in the busy-wait path, spin forever on an
empty active mask, or release serialization early.

A protocol defect can publish PREPARE, DISABLE_IRQ, RUN, or EXIT in the wrong
order, acknowledge a state twice, omit a participant, run the callback on the
wrong CPU, or restore interrupts early.
An interrupt-order defect can save state after disabling interrupts or use a
soft disable where a hard disable is required.

A callback-selection defect can invoke the callback on an excluded CPU or
lose one return value.
An inactive-settlement defect can combine the local and remote results in the
wrong order, spin without CPU relaxation, or leave the stop-CPU mutex held.

A test-control defect can let unrelated task callers change controlled state,
leave failure injection armed, or expose production test symbols.
A callback-export defect can make an internal callback visible to modules or
break the retained stopper callback ABI.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an opaque
projection or unguarded shared access.
This package exits only when Native and Production directly define all four
entries.
C must retain exactly 40 helpers and five KUnit controls as the complete new
boundary.
The two GPL exports and two internal entries must keep their original export
classes.
The callback ABI must remain internal.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Ordering and invariants
-----------------------

1. ``stop_machine()`` checks entry failure before it acquires a CPU hotplug
   lock.
2. It acquires one CPU hotplug read lock, checks progress failure, and rolls
   back the lock before returning an error.
3. It calls the CPUs-locked entry while it holds the hotplug lock, then
   releases that lock before reporting completion.
4. ``stop_machine_cpuslocked()`` validates entry failure before it reads CPU
   counts, initialization state, or topology.
5. On the early-boot path, it warns unless one participant is present, saves
   IRQ flags, disables interrupts, forces hard interrupts off, invokes the
   callback, and restores the saved state.
6. On the initialized path, it initializes one multi-stop request, asserts
   CPU hotplug ownership, resets the acknowledgment count, issues a write
   barrier, and publishes PREPARE.
7. The initialized path initializes one completion, acquires stop-CPU
   serialization, queues the online mask, waits for completion, reads the
   retained result, unlocks serialization, and reports completion.
8. A progress failure releases the serialization lock without queuing work.
   An empty queue releases the same lock and reports ``-ENOENT``.
9. ``stop_core_cpuslocked()`` selects the retained SMT mask, weights it,
   initializes one request for that mask, and runs the same state machine.
10. ``stop_machine_from_inactive_cpu()`` asserts the inactive-CPU contract,
    counts active CPUs, initializes one request, and adds the local
    participant.
11. The inactive path busy-waits for stop-CPU serialization with only
    retained CPU relaxation.
12. It checks progress after lock acquisition, initializes a remote
    completion for active CPUs, queues the active mask, and executes the
    multi-stop state machine locally.
13. It busy-waits for remote completion, reads the retained remote result,
    releases serialization, and returns the local error before the remote
    error.
14. Each participating stopper saves IRQ state, selects the active mask,
    and yields through the retained stop-machine yield operation.
15. A newly observed DISABLE_IRQ state disables interrupts and forces hard
    interrupts off before acknowledgment.
16. A newly observed RUN state invokes the callback only on a selected CPU
    and records that CPU's result before acknowledgment.
17. Every participant acknowledges each new state once.
    The last acknowledgment publishes the next state after resetting the
    count and issuing a write barrier.
18. After PREPARE, each stopped CPU touches the NMI watchdog and calls the
    retained RCU momentary quiescent operation.
19. An EXIT state restores the interrupt state saved by that participant
    before it returns its callback result.
20. Four workers can call the public entry concurrently.
    Retained serialization protects each request while per-worker state and
    callback counts remain independent.

Testing
-------

``CONFIG_STOP_MACHINE_STATE_KUNIT_TEST`` depends on ``KUNIT``, ``SMP``, and
``SCHED_SMT``.
It registers the ``stop-machine-state`` suite.
The Native configuration contains eight cases:

1. Single-CPU, full online-mask, return-propagation, empty-mask, and
   IRQ-disabled policy.
2. CPUs-locked policy, SMT core-locked policy, and error propagation.
3. Four worker threads with four iterations each and exact callback counts.
4. All four native entries with controlled entry observation.
5. Early-boot uninitialized execution through the CPUs-locked entry.
6. Inactive-CPU busy-wait contention, local callback execution, and remote
   completion settlement.
7. Entry failure for every production entry followed by a successful retry.
8. Progress failure, rollback, and a successful retry for every production
   entry.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 64 cases.
All 64 pass with no failure, skip, or diagnostic report.

A true two-core, two-thread SMT topology adds one Native SMP4 start and eight
more passing cases.

Temporary KUnit configurations for Fallback and C-only each run the three
applicable cases at SMP1 and SMP4.
All 12 cases pass.
The suite verifies the retained C entry set, policy, and four-worker
concurrency on both C paths.
The final Fallback and C-only images disable KUnit again.

The temporary adjacent Native configuration selects eleven built suites at
SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, worker-pool lifecycle, work-item lifecycle, RCU callback
lifecycle, D4 per-CPU rwsem state, and D3 Tasks RCU state.
The eleven starts select 84 cases.
All 84 pass with no failure, skip, or diagnostic report.
The adjacent configuration is restored to the final Native configuration
before the final image and focused rerun.

Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
starts at SMP1 and SMP4 reach only the expected missing-root-filesystem panic.
KUnit stays disabled in those final images.
The focused, adjacent, diagnostic, and startup logs contain no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, lock dependency complaint,
or call trace.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds.
The final build class images are Native ``#163``, Fallback ``#88``, C-only
``#82``, KASAN ``#74``, KASAN Native ``#81``, KCSAN ``#81``, PREEMPT_RT
``#80``, and Production ``#86``.

The object audit reports all four production entries and the retained
multi-CPU callback only in Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production Rust objects.
Their C objects retain 40 matching helpers and zero production-entry
definitions.
The C objects reference the Rust callback and do not define it.
Fallback and KASAN C objects retain all four C production definitions, zero
package helpers, and no Rust production entry.
C-only has no Rust object and retains all four C entries.

All eight images preserve the original export classes.
``stop_machine()`` and ``stop_core_cpuslocked()`` remain GPL exports.
``stop_machine_cpuslocked()`` and ``stop_machine_from_inactive_cpu()`` remain
internal symbols with no module export.
Rust generates no automatic export for an entry, helper, callback, or KUnit
control.

KUnit builds expose nine Rust test symbols under
``rust_stop_machine_state_test_`` plus five C test controls.
Production, Fallback, C-only, and KASAN expose none.
The KUnit object is present only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.

An external GPL module references both GPL production entries and builds
against Native, Fallback, and Production.
Modpost resolves both symbols through their GPL exports.
An external GPL module that references both unexported production entries
fails modpost on all three builds because neither symbol has a module export.
The temporary probe sources and modules are removed after the evidence logs
are written.

Disassembly is nonempty for every entry.
Native instruction counts for the four entries in entry-list order are
67, 100, 70, and 175.
Native counts include KUnit failure-injection hooks.
Production counts are 19, 70, 56, and 79.
Fallback counts are 19, 84, 68, and 82.

Scoped Rustfmt, Native and Production Clippy, explicit Rustdoc, focused
Sphinx, changed-hunk clang-format, strict checkpatch, and ``git diff --check``
pass.

Review conditions
-----------------

* Reopen when a direct caller needs a primitive outside the current 40-helper
  boundary.
  Update the record and rerun export, symbol, and ABI checks.
* Reopen when CPU masks, stop-CPU queues, completion accounting, state
  transitions, acknowledgment, interrupt order, callback ABI, inactive
  settlement, or serialization changes.
  Rerun all eight builds and the focused and adjacent matrices.
* Reopen when ``SCHED_SMT``, ``SMP``, or Kconfig dependencies change.
  Prove that fallback, C-only, callback ownership, and export classes remain
  unchanged.
