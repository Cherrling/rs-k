.. SPDX-License-Identifier: GPL-2.0

Wave 8 native sparse-IRQ descriptor reference state
===================================================

Scope
-----

This package owns the closed reference-to-release chain for sparse IRQ
descriptors. Rust directly defines reference initialization, acquisition,
non-final and final release, RCU scheduling, the deferred kobject callback,
and terminal cleanup in ``rust/kernel/irq_descriptor_ref.rs``. Rust owns the
producer state machine, final-release decision, single RCU handoff, callback
order, injected-failure rollback, terminal cleanup order, and final
publication.

The fixed ``irq-descriptor-state`` candidate was rejected before code changes.
It crossed sparse and dense descriptor storage, allocation and range
management, maple-tree ownership, cpumasks, per-CPU statistics,
proc/sysfs/debugfs, kobjects, RCU, ``rcuref``, handler dispatch, locks, and
unrelated code in the same file. Those independent state machines do not form
one closed Rust ownership domain. Rust either would have owned allocator and
subsystem integration, or every C helper would have needed to execute a
partial lifecycle and its rollback, which is not a narrow retained boundary.
Sparse descriptors also use RCU and kobject release while dense descriptors
use a static array and unconditional inline reference operations. One public
name therefore has incompatible storage and lifetime contracts across the two
configurations.

The accepted replacement is ``irq-descriptor-ref-state``. It starts below an
unpublished sparse descriptor and closes when kobject release frees the
descriptor storage. Allocation, lookup, teardown triggering, statistics,
dispatch, procfs, sysfs, debugfs, cpumask allocation, per-CPU allocation,
locks, and the dense configuration remain outside this boundary.

``CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE`` depends on ``RUST`` and
``SPARSE_IRQ`` and defaults to enabled. The
``CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST`` option depends on ``KUNIT`` and
``SPARSE_IRQ``. The sparse public lifecycle case runs with either complete C
or native Rust selected. Fixture, fault-injection, and four-worker cases run
only when the native package and KUnit test option are enabled.

Production entries
------------------

Rust directly defines these sparse-descriptor production entries:

* ``irq_desc_ref_init()``
* ``irq_desc_get_ref()``
* ``irq_desc_put_ref()``
* ``irq_desc_free_rcu()``
* ``delayed_free_desc()``
* ``irq_kobj_release()``

All six entries are unexported and each has exactly one non-empty definition in
every direct role. ``irq_desc_ref_init()`` is the named form of the previous
``rcuref_init(&desc->refcnt, 1)`` statement in ``desc_set_defaults()``.
``irq_desc_get_ref()`` and ``irq_desc_put_ref()`` are the previous sparse
inline operations, promoted to out-of-line sparse entries. The other three
retain their original callback roles.

The dense ``!SPARSE_IRQ`` path keeps its static descriptor array and original
inline semantics. The sparse path does not replace or modify dense
initialization, reference, teardown, or callback contracts.

State transitions
-----------------

``irq_desc_ref_init()`` publishes exactly one initial reference for an
unpublished descriptor. The retained initialization helper reports the prior
value so the Native failure point after publication can restore it exactly.
A later retry publishes one reference and completes normally.

``irq_desc_get_ref()`` admits one acquisition only while the retained
``rcuref`` state is live. A dead reference returns failure without changing
the count. The Native failure point after a successful acquisition releases
that non-final acquisition and restores the prior reference count.

``irq_desc_put_ref()`` releases one caller-owned reference through the
retained ``rcuref`` primitive. A non-final release returns without scheduling
anything. A final release hands the descriptor to the RCU schedule state
exactly once. The Native failure point after a non-final release restores the
prior count with one acquisition, records rollback, and permits a clean retry.

The final-release handoff enters the Rust ``irq_desc_free_rcu()`` definition.
That state invokes the retained RCU primitive with the direct Rust
``delayed_free_desc()`` callback. Optimization inlines this small Rust handoff
into the put entry, while ``irq_desc_free_rcu()`` remains an independently
defined production entry. The callback receives the descriptor's embedded RCU
head, projects the owning descriptor through a narrow C helper, and drops one
kobject reference.

``irq_kobj_release()`` receives the embedded kobject, projects the owning
descriptor, and performs terminal cleanup in the retained original order:

1. Free descriptor-owned cpumask storage.
2. Free descriptor-owned per-CPU statistics storage.
3. Free descriptor storage.

The Native disassembly audit verifies that these three helper relocations
appear exactly once and in ascending address order.

Ownership and concurrency
-------------------------

``struct irq_desc`` and its embedded ``rcuref_t``, RCU head, kobject, cpumask
fields, per-CPU statistics pointer, and storage remain C layouts. The
``rcuref`` encoding, get/put saturation and dead states, ordering, and
preemption semantics remain in C. Rust decides when initialization, get,
non-final put, final put, RCU scheduling, callback handoff, and final cleanup
run.

Concurrent reference operations use the retained atomic primitives, so only
the single put that transitions the counter to dead schedules RCU. The RCU
callback runs after readers leave the old descriptor view. Retained kobject
references may defer ``irq_kobj_release()`` further, but cannot change the
IRQ reference decision or reorder terminal cleanup.

The focused four-worker case gives four workers one isolated reference state,
pins one worker to each online CPU, starts all of them behind one gate, and
performs 256 get/put pairs per worker. It verifies 1024 acquisitions, 1024
non-final releases, a retained final reference count of one, zero premature
RCU scheduling, and one final handoff after all workers finish. SMP1 skips
only this case.

The inverse public lifecycle case allocates a real sparse descriptor, obtains
an additional reference through ``irq_desc_get_ref()``, releases it through
``irq_desc_put_ref()``, tears down the allocation through the retained C
trigger, waits for RCU, and checks that lookup no longer returns the
descriptor.

Retained C boundaries
---------------------

* The complete sparse IRQ-descriptor layout, embedded RCU head and kobject,
  reference counter, statistics pointer, and allocation-owned cpumasks remain
  in C.
* ``container_of`` projections from the embedded RCU head and kobject to
  ``struct irq_desc`` remain in C so Rust never reconstructs the shared layout.
* ``rcuref_init``, ``rcuref_get``, and ``rcuref_put`` atomic semantics remain
  in C. Rust owns their invocation order and final-release decision.
* RCU scheduling and grace-period semantics remain in C. The retained
  scheduling helper passes the directly defined Rust delayed callback to
  ``call_rcu()``.
* Kobject reference counting, sysfs-visible lifetime, callback ABI, and
  deferred release remain in C. The retained helper projects the embedded
  kobject from the descriptor for the delayed callback.
* Descriptor-owned cpumask, per-CPU statistics, and descriptor-storage
  releases remain allocator primitives in C. Under
  ``!CONFIG_CPUMASK_OFFSTACK``, ``free_cpumask_var()`` is compile-time empty;
  the helper still retains the boundary for configurations that allocate mask
  storage.
* Sparse descriptor allocation, lookup, maple-tree publication, allocation
  rollback, proc/sysfs/debugfs integration, statistics, IRQ-domain and handler
  dispatch, and teardown triggering remain in their existing C owners.
* The complete sparse C fallback and C-only implementation remain under the
  inverse state. Dense descriptor storage and reference semantics remain
  independent.

No retained helper chooses whether get succeeds, whether a put is final,
whether RCU is scheduled, which callback follows a grace period, or the
terminal cleanup order. No public C entry tail-calls a private Rust body.

Retained helpers
----------------

Direct Rust roles reference exactly ten helpers with the
``rust_helper_irq_descriptor_ref_state_`` prefix. Their declarations are in
``include/linux/irq-descriptor-ref-rust.h`` and their definitions are in
``kernel/irq/irqdesc.c``:

* Two container projections: ``desc_from_kobj`` and ``desc_from_rcu``.
* Three reference primitives: ``ref_init``, ``ref_get``, and ``ref_put``.
* One RCU schedule primitive: ``schedule_free``, which passes the direct Rust
  delayed callback to ``call_rcu()``.
* One kobject primitive: ``kobject_put``, which projects the embedded kobject
  from its descriptor.
* Three allocation-release primitives: ``free_masks``, ``free_percpu``, and
  ``free_storage``.

Each helper is declared once, defined once, referenced once by Rust, nonempty
in disassembly, and unexported. Fixture counters, fault points, and stage
observations are Rust test controls inside the Rust object; they are not C
helpers and do not appear in inverse objects.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, and RT adjacent Rust objects directly define all six entries and
reference all ten helpers. Native, KASAN Native, KCSAN, Native adjacent, and
RT adjacent objects also contain the seven Native-only Rust test controls.
Production and the formal RT role contain no test controls.

Fallback, non-direct KASAN, and C-only C objects define all six original
sparse entries and contain no helper, direct Rust entry, or test control.
Fallback-test, C-only-test, and KASAN-test roles execute only the public
lifecycle case against those complete C definitions. With Rust disabled in
C-only, the test object and C entry still build independently.

When the package is disabled, sparse
``desc_set_defaults()`` and C teardown call the complete out-of-line C
entries. Dense descriptors always retain their original static-array path.

Focused and adjacent tests
--------------------------

The focused suite is ``irq_descriptor_ref_state`` in
``lib/tests/test_irq_descriptor_ref_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=irq_descriptor_ref_state
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_init_rollback
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_get_state
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_get_rollback
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_put_state
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_put_rollback
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_rcu_handoff
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_delayed_release
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_final_release
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_public_lifecycle
   kunit.filter_glob=irq_descriptor_ref_state.irq_descriptor_ref_test_concurrent_four_workers

The ten Native cases cover initialization publication and rollback,
successful and dead-reference get, failed get rollback, non-final/final put,
failed non-final put rollback, direct RCU scheduling, delayed kobject handoff,
ordered terminal release, the public sparse lifecycle, and four-worker SMP4
concurrency. Three armed failure points cover initialization, acquisition,
and non-final release; every failure records rollback and a later retry
completes. Fallback, KASAN-test Fallback, and C-only execute only
``irq_descriptor_ref_test_public_lifecycle``.

Adjacent selectors are:

.. code-block:: text

   kunit.filter_glob=irq_test_cases.irq_descriptor_action_state_test
   kunit.filter_glob=irq-domain-state
   kunit.filter_glob=irq-affinity-state
   kunit.filter_glob=irq-thread-state
   kunit.filter_glob=irq_work
   kunit.filter_glob=rcu_callback_lifecycle

Native, Fallback-test, and real PREEMPT_RT roles run every selector at SMP1
and SMP4. The first selector preserves the frozen Wave 5 descriptor
action-state query package. The other suites cover descriptor-domain
lifecycle, affinity admission, threaded IRQ state, IRQ-work delivery, and RCU
callback lifetime.

External-module ABI
-------------------

All six selected entries, all ten helpers, and all seven Native test controls
are unexported. GPL and proprietary modules cannot link them in Native,
Fallback, C-only, or Production builds, and none appears in
``Module.symvers``. External modules compile the unchanged sparse
``struct irq_desc`` offsets and embedded ``rcuref_t``, RCU-head, kobject,
cpumask, and per-CPU-statistics fields for both license classes.

The retained GPL-only ``call_rcu()`` primitive remains linkable only by GPL
modules. The retained ordinary ``kobject_put()`` primitive remains linkable
by both classes. The sparse ``irq_to_desc()`` and ``irq_free_descs()`` public
IRQ APIs retain their existing GPL-only classes.

Validation
----------

Final evidence:

* Thirteen ``LLVM=1 W=1`` roles pass: Native, Fallback, C-only, KASAN, KASAN
  Native, KCSAN, PREEMPT_RT with lockdep, Production, Native adjacent, RT
  adjacent, Fallback-test, C-only-test, and KASAN-test. Every changed file has
  zero compiler diagnostics and every final role log has zero diagnostics.
  Existing kernel-doc warnings in unrelated files from first-time
  defconfig-tree compilation remain separately recorded baseline evidence.
* The focused matrix starts 12 kernels, selects 36 cases, passes 33, skips
  three expected SMP1 four-worker cases, and fails none.
* Seventeen exact-selector starts select 26 cases and fail none. Eleven
  Native selectors cover the complete suite and every case, while each inverse
  role independently runs both its suite selector and public lifecycle case.
* The adjacent matrix starts 36 kernels, selects 218 cases, passes 211, skips
  seven expected SMP1 cases, and fails none.
* All 16 startup-only SMP1/SMP4 boots pass with only the expected missing-root
  panic, no KUnit activity, and no other fatal pattern.
* Symbol ownership passes across all 13 roles. Seven direct roles contain the
  six Rust definitions and ten helpers; six inverse roles contain the six C
  definitions with no helper or Rust state leakage. The helper/adapter audit
  proves exactly ten declared, defined, referenced, and nonempty helpers.
* Disassembly passes across Native, KASAN Native, KCSAN, RT, Production,
  adjacent, and RT-adjacent. Every selected entry is unique and nonempty in
  the Rust object and linked ``vmlinux``. Final put retains its decision
  branch, delayed callback reaches kobject drop, and terminal helper
  relocations occur exactly once in masks/percpu/storage order.
* Strict-frame checks pass ten trees and 36 objects at 2048 or 4096 bytes,
  restoring every configuration and object byte-for-byte.
* All 48 external-module ABI probes pass.
* Seven negative gates reject an incorrect export class, wrong helper count,
  wrong helper prefix, missing Fallback C bodies, missing Native Rust direct
  bodies, Fallback Rust leakage, and malformed record JSON.
* Rustfmt, Native and Production Clippy with byte-identical restored objects,
  both Rustdoc runs, changed-hunk and new-file clang-format, strict
  checkpatch, diff check, focused Sphinx, and commit-email checks pass on the
  final source.

Review conditions
-----------------

Reopen the direct-entry boundary if a selected body remains in C, a public C
entry tail-calls a private Rust body, a helper chooses a reference transition,
decides final release, schedules RCU on its own, reorders callbacks, or
performs terminal cleanup. Preserve the sparse-only boundary and the original
dense static-array path.

Risk: A reference defect can revive a dead descriptor, drop a live reference,
schedule RCU twice, or free while a reader remains. A callback or cleanup
defect can release the kobject before the grace period, free cpumasks before
kobject teardown, leak per-CPU statistics, reverse cleanup order, or run
terminal cleanup twice. A configuration or export defect can leak a helper or
control, create a C tail-call adapter, expose a selected callback, alter the
kobject/RCU ABI, or change dense descriptor semantics.

Exit condition: Remove a retained row only when Rust can own its named layout,
projection, atomic primitive, RCU grace period, kobject reference model,
allocator, or export contract without changing descriptor bytes, reference
ordering, callback ABI, rollback result, or cleanup order. The package exits
only after all six entries are direct Rust definitions, C retains exactly ten
narrow helpers and no selected body in direct roles, complete sparse Fallback
and C-only paths remain, dense semantics remain independent, and all build,
focused failure and concurrency, selector, adjacent, startup, strict-frame,
ownership, disassembly, external-module ABI, seven negative-gate, lint,
documentation, and package checks pass.
