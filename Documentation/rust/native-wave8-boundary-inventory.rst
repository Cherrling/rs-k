.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 8 retained-boundary inventory
==============================================

Purpose
-------

This inventory records the C layouts, adapters, lock primitives, allocator and
VFS operations, callbacks, and publication boundaries retained by each Wave 8
package. Every retained row has an owner, reason, and validation surface. A
row does not grant permanent ownership of a shared layout.

Each section links its package document, records the combined risk, and states
an exit condition. A package cannot pass its gate with an empty row or a
missing risk or exit condition.

Native DMA-buf buffer lifecycle state
-------------------------------------

:doc:`native-wave8-dmabuf-buffer-lifecycle-state` defines eleven DMA-buf
lifecycle production entries directly in Rust. Rust owns creation validation,
module-reference acquisition, allocation and initialization order, publication,
fd and file-reference transfer, live-object iteration, list removal, rollback,
and final exporter, reservation, module, name, and buffer release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - DMA-buf, export-info, operations, reservation, and file layouts
     - C ``include/linux/dma-buf.h``, ``drivers/dma-buf/dma-buf.c``, and
       ``include/linux/dmabuf-buffer-lifecycle-rust.h``
     - These structures cross exporters, importers, VFS callbacks, external
       modules, and the embedded reservation allocation. Rust projects their
       exact ABI and offsets while C retains the shared layout.
     - internal and external reservation lifecycle cases, direct-entry stage
       counts, disassembly, strict 2048-byte frames, and external-module ABI
       probes.
   * - Anonymous DMA-buf file, inode, dentry, and fd-table operations
     - C ``drivers/dma-buf/dma-buf.c`` and VFS helpers
     - Anonymous pseudo-filesystem creation, file initialization, dentry
       callbacks, ``fget()``, ``fput()``, fd reservation, and fd installation
       are retained VFS and file-table contracts. Rust selects and orders each
       operation and owns rollback.
     - export, fd, delayed fd-install, failed-fd, invalid-file, final-release,
       four-worker, KASAN, KCSAN, PREEMPT_RT lockdep, and startup cases.
   * - Module references, zeroed allocation, final free, and file rollback
     - C ``try_module_get()``, ``module_put()``, ``kzalloc()``, ``kfree()``,
       and ``fput()``
     - Exporter module, allocator, sanitizer, and final file-release contracts
       must retain their exact ordering. Rust owns which operation to invoke,
       every pre-publication unwind, and the single post-release module drop.
     - injected module, file, buffer, fd-reservation, and fd-acquisition
       failures, recovery, KASAN native, strict frames, and disassembly.
   * - Global list mutex, list operations, and live-file reference acquisition
     - C ``dmabuf_list_mutex``, list primitives, and ``file_ref_get()``
     - Membership and live-reference acquisition require the retained global
       mutex and file-ref atomic contract. Rust owns publication under the
       lock, traversal, removal, error results, and reference handoff.
     - concurrent create and removal, multi-object iteration, failed
       acquisition skipping, lockdep, KCSAN, and four-worker cases.
   * - Exporter release, reservation teardown, active-state diagnostics,
       tracepoints, and callback ABI
     - C ``dma_buf_ops.release`` callback ABI, ``dma_resv_init()`` and
       ``dma_resv_fini()``, ``WARN_ON()``, ``BUG_ON()``, and DMA-buf
       tracepoints
     - These are exporter, reservation, diagnostic, and tracing contracts.
       Rust owns callback selection, final teardown order, active-state and
       attachment checks, and every trace call site.
     - final exporter release, internal and external reservation cases,
       suppressed validation warnings, trace-stage counts, PREEMPT_RT
       lockdep, and object audits.
   * - Export metadata, complete fallback, C-only bodies, and unselected state
     - C ``EXPORT_SYMBOL_NS_GPL(..., "DMA_BUF")`` metadata and complete
       DMA-buf attachment, mapping, CPU-access, poll, mmap, vmap, sysfs,
       debugfs, and ioctl implementations
     - The five public symbols retain GPL-only and ``DMA_BUF`` namespace ABI.
       Unselected sub-systems remain independent C state machines, while the
       selected lifecycle bodies remain complete in Fallback and C-only
       builds.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; 33-helper ownership audits; focused fallback,
       C-only, and KASAN-test suites; external-module license and namespace
       probes; and seven negative gates.

Risk: A layout or embedded-reservation mismatch can corrupt DMA-buf state or
misidentify the owned reservation. A reference-order defect can double-release
an exporter module, leak a file or buffer allocation, remove a live list entry,
or free a buffer while another owner still uses it. A concurrency defect can
trace under the wrong name lock, acquire a dead iteration reference, or order
file removal after final release. An export-boundary defect can relax a
GPL-only namespace class, expose a helper or control, retain a C tail-call
adapter, or make direct Rust and complete C fallback behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
primitive, or callback contract without changing the C ABI, ordering, or
lifetime ownership. The package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production Rust objects directly define all eleven
entries; their C objects retain exactly 33 justified helpers; Fallback,
non-direct KASAN, and C-only retain all eleven complete C bodies; and the eight
formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, module-ABI, lint,
documentation, and negative gates pass.

Native common-clock notifier state
----------------------------------

:doc:`native-wave8-clock-notifier-state` defines four common-clock notifier
lifecycle entries directly in Rust. Rust owns notifier association reuse,
counter accounting, SRCU publication, rollback, unregistration and final
cleanup, device-managed publication, dispatch stop ordering, and every final
release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Private ``struct clk_core`` and ``notifier_count`` layout and accessors
     - C ``drivers/clk/clk.c`` and
       ``include/linux/clock-notifier-state-rust.h``
     - The common-clock core remains private to the clock framework and is
       shared by rate, parent, enable, PM, and tree state. Rust owns when the
       counter changes, while narrow helpers read core identity and update
       only the retained field.
     - register, duplicate, unregister, failure rollback, direct-entry counts,
       object isolation, disassembly, and strict frames.
   * - Reentrant common-clock prepare lock/unlock
     - C ``drivers/clk/clk.c``
     - Notifier registration, listener removal, dispatch, and clock operations
       share the existing reentrant prepare lock. A second Rust lock would
       change lock order and reentrancy behavior.
     - concurrent registration and rate changes, PREEMPT_RT lockdep, KCSAN,
       failure recovery, and four-worker SMP4 cases.
   * - Global ``clk_notifier_list`` head, traversal, link, and removal
     - C ``drivers/clk/clk.c`` and list primitives
     - The retained global association list is published under the prepare
       lock and observed by both C rate paths and Rust dispatch. Rust owns the
       one-association-per-clock policy, insertion ordering, and final removal.
     - lifecycle reuse, missing-object cases, final cleanup, direct-entry
       counts, KASAN Native, KCSAN, and four-worker concurrency.
   * - SRCU notifier-head initialization, chain operations, cleanup, and
       dispatch
     - C ``include/linux/notifier.h`` and ``kernel/notifier.c`` primitives
     - SRCU register, unregister, call, synchronization, and cleanup are
       retained notifier primitives shared with other kernel subsystems. Rust
       owns when to initialize, link, publish, call, remove, and destroy.
     - PRE/POST/ABORT dispatch, stop-mask tests, duplicate and missing blocks,
       injected chain failures, KCSAN, PREEMPT_RT, and SMP4 concurrency.
   * - Kernel allocation and free primitives
     - C ``drivers/clk/clk.c`` helpers over ``kzalloc()`` and ``kfree()``
     - Allocator semantics, sanitizer instrumentation, and zero initialization
       remain retained. Rust owns allocation timing, partial-object rollback,
       and the single final release.
     - injected register allocation failure, retry, final cleanup, KASAN,
       KCSAN, strict frames, and disassembly.
   * - Device-resource layout, release callback ABI, allocation, add, and free
     - C ``drivers/clk/clk.c`` and device-resource primitives
     - The private device-managed record and its release callback must preserve
       the device-resource ordering used by all clock drivers. Rust owns
       allocation, registration, publication, failed-publication rollback, and
       final device ownership.
     - normal and injected devres allocation, device unregister, stale
       unregister rejection, object audit, and external-module ABI probes.
   * - Notifier callback ABI and ``struct clk_notifier_data`` layout
     - C ``include/linux/notifier.h`` and ``include/linux/clk.h``
     - Handler prototypes and the stable payload layout cross external module
       and clock-driver ABIs. Rust constructs the payload, selects each call,
       and owns stop propagation.
     - lifecycle callbacks, rate-change payload assertions, stop/abort,
       concurrent workers, export metadata, and external-module probes.
   * - Existing GPL-only export metadata and complete fallback/C-only bodies
     - C ``EXPORT_SYMBOL_GPL()`` metadata and original notifier implementations
       in ``drivers/clk/clk.c``
     - The three public symbols retain their GPL-only ABI. Complete Fallback and
       C-only bodies remain available under the inverse configuration and use
       the same rollback correction as Rust.
     - eight formal and four auxiliary builds, helper/adapter audit, focused
       fallback/C-only/KASAN-test suites, module probes, and seven negative
       gates.
   * - Existing clock-core dispatch call sites and retained lock order
     - C ``__clk_recalc_rates()``, ``__clk_speculate_rates()``,
       ``clk_propagate_rate_change()``, and ``clk_change_rate()``
     - Rate calculation, subtree traversal, enable/prepare state, and PM
       remain separate C clock-core policy. Those callers retain the prepare
       lock and invoke the direct Rust ``__clk_notify()`` entry.
     - actual PRE/POST/ABORT rate changes, concurrent workers, KCSAN, RT
       lockdep, direct-entry stage counts, and object ownership audits.

Risk: A lock-order defect can deadlock or violate the common-clock prepare
lock's reentrant ownership. A publication defect can expose an association
before its SRCU head is initialized, leak an object after chain registration
fails, decrement accounting without unregistering a block, or free a notifier
association while another callback is active. A dispatch defect can pass a
stale payload, fail to stop on ``NOTIFY_STOP_MASK``, or invoke the wrong
clock's chain. A devres defect can publish an incomplete record or leave a
registered callback after device teardown. A boundary defect can change the
GPL-only ABI, export a private symbol, retain a C public tail-call adapter, or
let Fallback and Rust diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
primitive, callback, or lock contract without changing its C ABI, ordering, or
concurrency contract. This package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT with lockdep, and Production Rust objects directly define all
four entries; their C objects retain exactly 22 justified helpers; Fallback,
non-direct KASAN, and C-only retain all four complete C bodies; and the eight
formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, module-ABI, lint,
documentation, and negative gates pass.

Native reset-control state
--------------------------

:doc:`native-wave8-reset-control-state` defines 22 reset-control consumer
entries directly in Rust. Rust owns shared and exclusive reuse, reference and
action-counter accounting, acquisition, reset and assertion state transitions,
fixed bulk and array traversal, rollback, device-managed publication,
provider detachment, and final release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Reset-control, array, controller, bulk-data, and flag layouts
     - C ``include/linux/reset.h``, ``include/linux/reset-controller.h``,
       ``drivers/reset/core.c``, and
       ``include/linux/reset-control-state-rust.h``
     - The private handle layouts cross consumer, provider, device-resource,
       and public ABI code. Rust projects the unchanged layouts through the
       projection header while C remains their layout owner.
     - focused state and array cases, public-header prototype checks,
       external-module probes, strict frames, object audits, and disassembly.
   * - Provider registry, firmware lookup, and six retained provider entries
     - C ``drivers/reset/core.c``
     - Provider registration, fwnode and OF translation, ACPI selection,
       reset-GPIO discovery, firmware counting, device-managed provider
       registration, and unregistration own persistent provider policy. Rust
       accepts only the internal acquisition and detachment handoff.
     - lookup, count, device-reset, provider-unregister, provider-device
       unregister, adjacent software-node, failure, and ABI cases.
   * - Provider-list mutex, provider lock, and per-handle acquisition lock
     - C ``drivers/reset/core.c``
     - Lookup, compatibility checks, list removal, and provider unregistration
       share existing lock order and lifetime. Rust owns which handle and
       conflict state changes under those locks but does not replace them.
     - exclusive/shared conflicts, concurrent acquisition and removal,
       provider teardown, PREEMPT_RT lockdep, KCSAN, and four-worker SMP4.
   * - Embedded SRCU head, pointer publication, dereference, and synchronization
     - C ``include/linux/srcu.h`` and ``drivers/reset/core.c`` helper surface
     - Provider pointers and action callbacks are observed under SRCU.
       Rust owns when handles publish, withdraw, synchronize, pin the provider
       device, revalidate attachment under the provider lock, and clean the
       head without nesting controller locks within a read-side section.
     - injected initialization failure, provider detachment with live
       handles, failed shared actions, concurrent teardown, KASAN, and KCSAN.
   * - Provider and consumer list links, references, and atomic counters
     - C list, kref, refcount, mutex, and atomic helpers in
       ``drivers/reset/core.c``
     - Membership, object references, and shared triggered/deassert counts
       are shared retained primitives. Rust owns reuse thresholds, counter
       changes, failed-action corrections, list insertion order, and final
       removal.
     - reuse and reference conservation, shared counter failures, bulk and
       array rollback, missing-provider cases, final release, and SMP4.
   * - Zeroed allocation, flex-array allocation, element access, and final free
     - C allocator helpers in ``drivers/reset/core.c``
     - Allocation, sanitizer instrumentation, flex-array sizing, and final
       free remain retained. Rust owns allocation timing, element publication,
       partial-array rollback, and the one final release.
     - injected handle, devres, and array allocation failures, recovery,
       KASAN Native, strict frames, and object disassembly.
   * - Provider-module and provider-device references
     - C ``try_module_get()``, ``module_put()``, ``get_device()``, and
       ``put_device()`` helpers
     - Provider ownership must survive while reachable handles exist and be
       released in the retained order. Rust owns when either reference is
       acquired, published, withheld on reuse, and released on detachment or
       final cleanup.
     - injected module and device-reference failures, provider unregistration,
       stale-handle actions, final release, and external-module ABI probes.
   * - Device-resource records and release callback ABI
     - C private devres records and callbacks in ``drivers/reset/core.c``
     - Single, bulk, and array devres records cross device teardown callbacks.
       Rust owns early allocation, automatic-deassert cancellation, complete
       publication, and failed-publication recovery.
     - single, bulk, and array devres cases, automatic deassertion, teardown,
       injected failures, recovery, and object-audit isolation.
   * - Reset-GPIO auxiliary devices, software nodes, device links, and firmware
       references
     - C firmware, fwnode, software-node, auxiliary-device, device-link, and
       reset-GPIO helpers
     - These objects have independent registration, reference, and teardown
       owners. Rust accepts or rejects complete firmware specifications and
       never invents or retires those nodes; C retains discovery and link
       lifetime.
     - firmware and by-name lookup, software-node attachment and removal,
       adjacent ``software-node-links`` and ``devres_resource_state`` suites,
       and failure recovery.
   * - Provider action callbacks, ACPI reset, error pointers, warnings, and
       diagnostics
     - C reset callback table, ``acpi_reset()`` behavior, err-pointer helpers,
       and warning helpers in ``drivers/reset/core.c``
     - Hardware callbacks and diagnostic ABI are retained contracts. Rust
       selects the callback, owns every call ordering and error propagation,
       and preserves warning and absent-callback semantics.
     - reset/assert/deassert/status callback failures, ACPI behavior,
       null/error inputs, warning assertions, rearm underflow, KASAN, and RT.
   * - GPL-only exports, complete fallback, C-only bodies, and retained call
       graph
     - C export metadata and all 22 inverse-configuration bodies in
       ``drivers/reset/core.c``
     - The 20 public entries retain their GPL-only status and original
       prototypes. Fallback and C-only implement the same 22 state entries
       directly, and retained provider functions call the same-named internal
       acquisition and detachment entries without a public tail-call adapter.
     - eight formal and four auxiliary builds, 56-helper ownership audit,
       object and symbol checks, GPL/proprietary probes, C-only builds, and
       seven negative package gates.

Risk: A layout defect can corrupt the handle, flex-array count, or retained
bulk-data ABI. A lock-order or publication defect can disclose an incomplete
handle, deadlock provider registration and removal, fail to revalidate a
detached handle after leaving SRCU, or free state still reachable through a
provider reader.
A reference, counter, or callback defect can over-release provider ownership,
misclassify exclusive and shared state, fail to correct a shared reset, hide a
provider error, or invoke a callback in the wrong acquisition mode. A bulk,
array, or devres defect can reverse fixed traversal, roll back the wrong
prefix, resurrect failed automatic deassertion, omit a release callback, or
double-release a software-node fixture. A boundary defect can lose a GPL-only
export, expose a helper or control, retain a public C tail-call adapter, reuse
a freed firmware node, or let Native and complete C behavior diverge.

Exit condition: Remove a retained boundary row only when Rust can own its
named layout, primitive, callback, or policy without changing the C ABI, lock
order, SRCU guarantee, firmware-node lifetime, device ownership, or
final-release timing. The package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production Rust objects directly define all 22
entries; their C objects retain exactly 56 justified helpers; Fallback,
non-direct KASAN, and C-only retain all 22 complete C bodies; and the eight
formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, external-module, lint,
documentation, and negative gates pass.

Native RT-mutex PI-chain state
------------------------------

:doc:`native-wave8-rtmutex-pi-chain-state` defines the internal production
transition ``rt_mutex_adjust_prio_chain()`` directly in Rust. Rust owns chain
stability, reverse-order wait-lock acquisition and retry, requeue selection,
priority refresh, owner publication, deadlock detection, ownerless wake
delivery, task-reference transfer, and every terminal rollback.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - RT-mutex, waiter, waiter-node, and task layouts
     - C ``include/linux/rtmutex.h``, private
       ``kernel/locking/rtmutex_common.h``, and scheduler task headers
     - The layouts cross C fastpaths, futex waiter storage, debug and
       sanitizer builds, and external-module declarations. Rust projects only
       the retained C representation and never defines a parallel ABI.
     - field and accessor audits, KASAN Native, KCSAN, PREEMPT_RT lockdep,
       disassembly, strict frames, and public rtmutex module probes.
   * - Current-task identity and task-reference get/put primitives
     - C ``get_task_struct()`` and ``put_task_struct()`` in
       ``kernel/locking/rtmutex_api.c`` helpers
     - Chain steps transfer the current execution context from one blocked
       owner to the next while protected by the relevant wait lock. Rust owns
       every reference acquisition, transfer, and final drop.
     - terminal exit, multi-step priority chains, deadlock cleanup, repeated
       reuse, KASAN Native, KCSAN, RT lockdep, and object audits.
   * - Raw ``pi_lock`` and wait-lock locking, trylock, IRQ state, and relaxation
     - C raw-spinlock and ``cpu_relax()`` helpers in
       ``kernel/locking/rtmutex_api.c``
     - The chain deliberately reverses the ordinary wait-lock/``pi_lock``
       order. Nonblocking acquisition, exact unlock form, and relaxation are
       architecture and lockdep primitives; Rust owns retry and release order.
     - real two-lock chains, reverse-lock retries, failure recovery,
       four-worker concurrency, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Intrusive waiter-tree dequeue/enqueue, PI-node clone, and key refresh
     - C rbtree and waiter-key helpers in ``kernel/locking/rtmutex_api.c``
     - These indivisible operations mutate two separate scheduler-keyed trees
       under different retained locks. Rust chooses dequeue, refresh, sorted
       insertion, clone, publication, and deboost timing.
     - priority-chain requeue, deterministic chain exit, ownerless requeue,
       repeated reuse, fault recovery, strict frames, and object audits.
   * - Encoded-owner reads, top-waiter queries, scheduler priority, and wake
     - C helper operations over the shared owner cookie, waiter-top queries,
       ``rt_mutex_adjust_prio()``, and ``wake_up_state()``
     - Owner decoding and wake delivery retain scheduler and lock side-effect
       contracts. Rust selects the owner, previous and current top waiter,
       priority update, and waiter wake state.
     - two-lock PI propagation, ownerless termination, concurrent workers,
       PREEMPT_RT lockdep, KCSAN, and linked-layout audits.
   * - Maximum-depth value and one-shot diagnostic print
     - C ``max_lock_depth`` read and ``pr_warn()`` helper in
       ``kernel/locking/rtmutex_api.c``
     - The sysctl value and printk delivery retain existing kernel
       configuration and diagnostics. Rust owns depth accounting, reporting
       the captured top task, and the ``-EDEADLK`` decision.
     - full-chain deadlock fixture, stage-count assertions, strict prototypes,
       checkpatch, and production no-test-control builds.
   * - KUnit-only transition bridge, stage counters, and injected failure
     - C and Rust symbols guarded by
       ``CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST``
     - The bridge selects only the direct production transition for a
       deterministic fixture; stage counters and one-shot failure control
       observe or steer an existing safe early-exit path. None replaces a
       production entry or exists in Production or fallback formal builds.
     - failure recovery, chain exit, deadlock cleanup, control-symbol checks,
       production symbol-absence checks, ABI probes, and negative gates.
   * - Unexported visibility, complete fallback, C-only bodies, and call contexts
     - C inverse-configuration body in ``kernel/locking/rtmutex.c`` and
       ordinary internal linkage in both implementations
     - The transition remains internal and has no export metadata. Complete C
       fallback and independent C-only builds retain the exact baseline body.
       Native callers directly reach Rust from the API object and all three
       PREEMPT_RT compilation contexts.
     - eight formal and four auxiliary builds, object audit across both
       implementations, helper/adapter audit, linked disassembly, 48
       external-module probes, and seven negative package gates.

Risk: A layout or owner-decoding defect can redirect the chain to the wrong
lock or wake a stale waiter. A lock-order defect can sleep while holding
``pi_lock``, retain IRQ-disabled state, or deadlock against the ordinary
wait-lock/``pi_lock`` order. A requeue or publication defect can corrupt
either waiter tree, publish priority before the owner PI tree is stable, miss
a top-waiter change, or drop a task reference while another step still owns
it. A boundary defect can retain a C production tail-call adapter, let a
helper choose retry or requeue policy, expose the entry, helper, or controls,
drop the complete C fallback, or make Native and C-only behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
primitive, lock, tree operation, scheduler effect, or diagnostic without
changing its ABI, lock order, reference lifetime, or publication semantics.
The package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production Rust objects directly define the transition; Native
and Production C objects retain exactly 31 justified helpers; the three
PREEMPT_RT C contexts define no duplicate body; Fallback, non-direct KASAN,
and C-only retain the complete baseline C body; and the eight formal and four
auxiliary builds, focused and failure matrices, adjacent regression, startup,
object, disassembly, strict-frame, external-module, lint, documentation, and
seven negative gates pass.

Native qspinlock slow-path state
--------------------------------

:doc:`native-wave8-qspinlock-slowpath-state` directly defines the production
``queued_spin_lock_slowpath()`` entry. Rust owns pending ownership and
rollback, per-CPU nested-node selection, MCS initialization, queue-tail
publication, predecessor linking, local waiter observation, final acquisition,
successor handoff, node-exhaustion recovery, tracing order, and exact node-count
release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct qspinlock``, byte and 16-bit projections, tail bitfield, and
       ``raw_spinlock_t`` public wrapper
     - C architecture and generic qspinlock layout headers
     - The fast path, architecture atomics, modules, KASAN, KCSAN, and debug
       diagnostics share one exact 32-bit lock word and raw wrapper. Rust
       projects the layout without changing sizes, offsets, or calling
       convention.
     - compile-time layout probes; fast/trylock cases; strict frames; object
       audits; and disassembly.
   * - Lock-word reads, pending selection and rollback, owner waits, tail
       exchange, final compare-exchange, and locked-bit transition
     - C qspinlock helpers in ``kernel/locking/qspinlock.c``
     - Architecture mixed-width atomics and acquire, release, and relaxed
       ordering are primitive contracts. Rust owns the state transition chosen
       at each point; C retains the instruction and memory-order guarantee.
     - pending and queued handoff, four-worker SMP4, KCSAN, PREEMPT_RT lockdep,
       failure recovery, and disassembly.
   * - Per-CPU aligned ``qnodes[4]``, nested count, current CPU, node
       addressing, tail encoding and decoding, and ``virt_spin_lock()`` policy
     - C per-CPU storage and architecture policy in
       ``kernel/locking/qspinlock.c``
     - Node storage and CPU addressing cross nested interrupt contexts and
       architecture paravirtual policy. Rust owns depth selection, queue
       ordering, recovery, and exact release; C retains private storage and
       address projection.
     - SMP1/SMP4 focused boots, controlled hypervisor-feature clear, injected
       exhaustion, KCSAN, and PREEMPT_RT.
   * - ``struct qnode`` and ``struct mcs_spinlock`` layout, initialization,
       predecessor link, local and successor waits, handoff, and prefetch
     - C MCS helpers in ``kernel/locking/qspinlock.c``
     - Queue nodes cross CPUs with one successor pointer and local lock bit.
       Rust owns when each field is published or observed and when ownership is
       transferred; C retains the layout and ordered field primitive.
     - queue-chain cases, four-worker exclusion, KASAN Native, KCSAN, strict
       frames, and disassembly.
   * - Increment/init barrier, tail-publication barrier, relaxation, and
       combined prefetch
     - C architecture ordering helpers in ``kernel/locking/qspinlock.c``
     - A partial node, tail-before-initialization, or premature successor
       observation can deadlock or corrupt ownership. Rust owns their relative
       order; C retains each architecture primitive.
     - repeated handoff, node exhaustion, four workers, KCSAN, and
       disassembly.
   * - Contention begin/end tracing and pending, slow-path, no-node, and
       node-use event points
     - C tracepoint and lock-event helpers in
       ``kernel/locking/qspinlock.c``
     - Tracepoint and lock-stat delivery are shared observability ABI. Rust
       owns the exact event and begin/end positions without changing the trace
       callback path.
     - successful focused and failure runs, PREEMPT_RT lockdep, KCSAN, and
       object/disassembly inspection.
   * - Paravirtual qspinlocks, lock-event statistics, conditional
       ``queued_spin_release_traced()``, and all raw-spinlock context/debug
       implementations
     - C ``kernel/locking/qspinlock.c``, ``spinlock.c``,
       ``spinlock_debug.c``, and paravirtual headers
     - Paravirtual targets and callbacks form another static-call and
       hypervisor lifecycle; release tracing belongs to unlock; raw-spinlock
       wrappers span inline, debug, lockdep, IRQ, preemption, and BH context.
       Their independent state cannot be wrapped as part of this slow path.
     - paravirtual exclusion and fallback builds, hypervisor-skip behavior,
       raw-spinlock startup, adjacent rwlock/mutex/lockref suites, and C-only
       isolation.
   * - Ordinary export metadata, native entry section, complete fallback,
       C-only body, helpers, and test controls
     - C ``EXPORT_SYMBOL()`` metadata, inverse-configuration body, and
       ``.spinlock.text`` linker boundaries in ``kernel/locking/qspinlock.c``
     - The public entry has one ordinary empty-namespace export and an exact
       ``void (*)(struct qspinlock *, u32)`` prototype. Rust directly defines
       it in ``.spinlock.text``; C keeps metadata and the complete inverse body
       while helpers and controls remain unexported.
     - all eight formal and auxiliary builds, symbol/section/disassembly
       audits, module license probes, fallback Rust-injection gate, and seven
       negative package gates.

Risk: A pending-rollback defect can clear another waiter's ownership or leave
the queue path without PENDING. A queue-publication defect can expose an
uninitialized node or link it before its tail is visible. A local-wait or
handoff defect can lose a successor or admit two owners. A count defect can
reuse a live node or leave nested acquisition permanently exhausted. A
boundary defect can weaken ordering, ignore architecture virtual-spin policy,
move the direct function outside ``.spinlock.text``, retain a public C adapter,
change the export category, expose a helper, or make Native and complete C
fallback diverge.

Exit condition: Remove a retained row only when Rust can own its named
atomic, per-CPU, MCS, architecture, tracing, or paravirtual contract without
changing the public layout, ``.spinlock.text`` placement, external calling
convention, ordinary export metadata, or acquisition order. The package exits
only when Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production
Rust objects directly define the slow path; their C objects retain exactly 33
justified helpers; Fallback, non-direct KASAN, and C-only retain the complete
C body; and all formal and auxiliary build, focused, failure, adjacent,
startup, strict-frame, object, disassembly, external-module, negative-gate,
lint, documentation, and signed-commit checks pass.

Native optimistic-spin queue state
----------------------------------

:doc:`native-wave8-osq-wait-queue-state` directly defines the production
``osq_lock()`` and ``osq_unlock()`` entries. Rust owns per-CPU node
initialization, tail publication, predecessor linking, local waiter
observation, cancellation Steps A/B/C, successor stabilization, unlock
fast/second/final paths, exact ownership handoff, and final release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct optimistic_spin_queue``, private
       ``struct optimistic_spin_node``, and shared ``atomic_t`` tail
     - C ``include/linux/osq_lock.h``, ``kernel/locking/osq_lock.c``, and
       atomic layout headers
     - Inline callers, shared-aligned per-CPU storage, architecture atomics,
       KASAN, KCSAN, and debug builds share one tail and node layout. Rust
       projects the exact representation without defining a parallel queue or
       node contract.
     - compile-time public ABI probes; focused reuse and handoff; KASAN; KCSAN;
       strict frames; object audits; and disassembly.
   * - Shared-aligned per-CPU ``osq_node``, current-CPU access, CPU-number
       encoding, and CPU-to-node decoding
     - C per-CPU storage and address projection in
       ``kernel/locking/osq_lock.c``
     - One node per CPU is valid only while preemption is disabled. Node
       addresses and encoded CPU IDs remain architecture and per-CPU primitives;
       Rust owns initialization, linking, wait, recovery, and exact release.
     - SMP1/SMP4 focused boots; migration-disabled test ownership; C-only
       isolation; KASAN Native; KCSAN; and PREEMPT_RT.
   * - Tail read, exchange, acquire compare-exchange, release-clear
       compare-exchange, and local ``locked`` transitions
     - C atomic helpers in ``kernel/locking/osq_lock.c``
     - Tail publication needs exchange acquire/release semantics, cancellation
       tail recovery needs acquire compare-exchange, and handoff needs paired
       release and acquire operations. Rust chooses each transition while C
       retains the architecture ordering contract.
     - uncontended and repeated fast paths; queued handoff; real and injected
       cancellation; four-worker SMP4; KCSAN; and PREEMPT_RT lockdep.
   * - Predecessor publication, link observation, link removal, successor
       exchange, predecessor rewrite, and successor splice
     - C node-link and ordering helpers in ``kernel/locking/osq_lock.c``
     - Cancellation must stabilize the predecessor before Step B and the
       successor before Step C. Rust owns the ordering and recovery decisions;
       C retains one ordered load, store, compare-exchange, barrier, or
       relaxation primitive.
     - two-CPU handoff; cancellation tail-moved and successor-spliced paths;
       injected failure recovery; KCSAN; strict frames; and disassembly.
   * - ``need_resched()`` and ``vcpu_is_preempted()`` combined wait predicate
     - C scheduler and virtualization wait helper in
       ``kernel/locking/osq_lock.c``
     - Scheduler rescheduling and paravirtual CPU-preemption probing are
       independent policy contracts. The typed helper re-evaluates that policy
       and returns only the local ``locked`` result; it does not select or
       perform queue recovery.
     - real ``TASK_NEED_RESCHED`` cancellation; injected cancellation and
       retry rollback; PREEMPT_RT lockdep; and SMP4 concurrency.
   * - Inline ``osq_lock_init()`` and ``osq_is_locked()``, complete mutex and
       rwsem callers, and sleeping-lock owner policies
     - C ``include/linux/osq_lock.h``, ``kernel/locking/mutex.c``, and
       ``kernel/locking/rwsem.c``
     - Initializing or observing the tail does not own a complete queue
       lifetime. Mutex and rwsem decide when optimistic spinning is useful and
       own their sleeping-lock owner, wakeup, and unlock state. They consume
       the direct OSQ entries without becoming package entries.
     - adjacent mutex/rwsem suites at SMP1 and SMP4; public inline-API ABI
       probes; startup; and C-only builds.
   * - Ordinary global but unexported entries, inverse-configuration complete
       fallback, C-only bodies, 21 helpers, and four test controls
     - C ``kernel/locking/osq_lock.c`` and ``rust/Makefile`` unexported symbol
       lists
     - Both baseline entries have no ``EXPORT_SYMBOL`` metadata and external
       GPL or Proprietary modules cannot link them. Native defines no public C
       adapter; inverse configurations preserve both original bodies; helpers
       and controls stay unexported.
     - all formal and auxiliary builds; object, helper/adapter, link, and
       symbol audits; 24 module ABI probes; and seven negative package gates.

Risk: Publishing the tail before node initialization can expose a partially
initialized per-CPU node. Cancelling with an unstable predecessor, moving an
unstable successor, or splicing an unstable chain can strand a waiter or
corrupt a future link. Choosing the wrong unlock path can admit two owners or
leave a tail behind. A boundary defect can weaken atomic ordering, change a
shared layout, reuse an OSQ node concurrently, retain a public C tail-call
adapter, expose a helper or control, add export metadata, or make Native and
complete C fallback diverge.

Exit condition: Remove a retained row only when Rust can own its named
layout, per-CPU, atomic, link-ordering, scheduler, or virtualization contract
without changing the encoded-CPU tail sentinel, shared-aligned node storage,
preemption-disabled ownership interval, inline helper behavior, unexported
visibility, or acquisition and release order. The package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
objects directly define both entries; their C objects retain exactly 21
justified helpers; Fallback, non-direct KASAN, and C-only retain both complete
C bodies; and all formal and auxiliary builds, focused and failure matrices,
adjacent suites, startup, strict-frame, object, disassembly, external-module,
negative-gate, lint, documentation, and signed-commit checks pass.

Native GPIO descriptor state
----------------------------

:doc:`native-wave8-gpio-descriptor-state` defines 28 GPIO consumer-descriptor
state entries directly in Rust. Rust owns request and label publication,
module and device references, lookup-to-request rollback, configuration
ordering, fixed-array growth and rollback, provider-owned and hog acquisition,
device-managed publication, and final release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - GPIO device, descriptor, label, array, chip-guard, and flag layouts
     - C ``include/linux/gpio/consumer.h``, ``include/linux/gpio/driver.h``,
       ``include/linux/gpio/machine.h``, ``drivers/gpio/gpiolib.h``, and
       ``include/linux/gpio-descriptor-state-rust.h``
     - These layouts cross provider callbacks, public descriptors, devres,
       RCU, SRCU, and fast-path bitmap code. Rust projects the exact layouts
       and flag values through the header and generated bindings instead of
       defining a parallel representation.
     - focused lifecycle, array, label, and detach cases; compile-time ABI
       checks; strict frames; object audits; and disassembly.
   * - Provider registration, device allocation, and provider removal
     - C ``drivers/gpio/gpiolib.c`` registration and device lifetime entries
     - Provider devices, chip registration, character devices, notifications,
       and removal synchronize imported policy and persistent device state.
       Rust owns only consumer descriptor state over an already registered
       provider and does not reimplement provider lifetime.
     - adjacent lookup, probe-order, unbind-with-consumers, and hog suites;
       provider-detach focused case; startup; and external-module probes.
   * - Firmware, software-node, ACPI, platform, and shared-proxy lookup policy
     - C ``drivers/gpio/gpiolib.c``, ``gpiolib-of.c``,
       ``gpiolib-acpi-core.c``, ``gpiolib-swnode.c``, and
       ``gpiolib-shared.c``
     - Firmware reference iteration, provider selection, lookup-table mutex
       and cache state, shared-proxy registration, and platform policy have
       independent lifetime owners. Rust consumes completed lookup results and
       owns request, configuration, and rollback for the selected descriptor.
     - focused lookup and direct-entry cases, all four adjacent GPIO suites,
       pointer and error paths, KASAN, and KCSAN.
   * - Per-device SRCU, global device SRCU, descriptor-label RCU, and callbacks
     - C SRCU, RCU, and notifier primitives in ``drivers/gpio/gpiolib.c``
     - Provider callbacks require chip-pointer protection, global lookup
       requires device-list protection, and labels are retained until RCU
       readers finish. Rust owns the ordered critical sections, replacement,
       retirement selection, and final clearing.
     - injectable allocation failures, label replacement and final release,
       provider detach with live descriptors, KCSAN, PREEMPT_RT lockdep, and
       four-worker SMP4.
   * - Provider request/free/direction/configuration callbacks and raw
       notification
     - C ``struct gpio_chip`` operation ABI, line-state notification helpers,
       and provider callback wrappers
     - Driver-defined callbacks, hardware direction semantics, warnings, and
       raw-notifier locking belong to provider or user-interface contracts.
       Rust selects callbacks and owns every state transition and rollback
       around them while C retains callback selection helpers.
     - request/configuration free callback failures, direction observation,
       open-drain configuration, hog failure, diagnostics, and object
       isolation.
   * - Module references, GPIO-device references, flags, and atomic bitmap
       primitives
     - C ``try_module_get()``, ``module_put()``, GPIO-device reference, bit,
       bitmap, and atomic publication helpers
     - Referenced objects and signed/atomic bit operations must use existing
       kernel primitives. Rust owns request-bit publication, reference timing,
       mask membership, fast-path selection, and every inverse operation.
     - reference conservation, array masks, failed request rollback, provider
       detach, final release, concurrency, and external-module probes.
   * - Lookup, shared-proxy, lookup-count, and device-to-fwnode helpers
     - C retained lookup functions in ``drivers/gpio/gpiolib.c``
     - These are the policy handoff from firmware/platform selection into
       descriptor acquisition. Rust does not duplicate their provider caches,
       lookup locks, software-node translation, or shared registry.
     - firmware and platform lookup, shared conversion, optional-not-found
       behavior, setup rollback, adjacent swnode suites, and error paths.
   * - Zeroed allocation, fast-path reallocation, final free, and bitmap storage
     - C sanitizer-aware allocator and bitmap helpers in
       ``drivers/gpio/gpiolib.c``
     - Flex allocations cross devres, array masks, RCU, and public
       ``gpio_descs``
       ABI. Rust owns allocation geometry, growth timing, element publication,
       acquired-prefix rollback, and one final free; C retains allocator and
       bitmap primitives.
     - injected module/label/array/grow failures, current-member rollback,
       recovery, KASAN Native, strict frames, and disassembly.
   * - Devres action records, callbacks, lookup, add, remove, and release ABI
     - C ``drivers/gpio/gpiolib-devres.c`` callbacks and device-resource
       primitives
     - Single descriptors and arrays cross device teardown callbacks. Rust
       publishes an action only after acquisition succeeds, releases a failed
       publication, and selects unhinge behavior; C retains callback and
       resource-record ABI.
     - device-managed focused cases, explicit put and unhinge, injected add
       failure and recovery, provider detach, and object audits.
   * - Post-acquisition direction/value operations, IRQ, cdev, sysfs, and
       pinctrl policy
     - C public operations after descriptor acquisition
     - Value, direction, debounce, active-low, IRQ mapping, character-device,
       sysfs, and pinctrl paths observe an owned descriptor but maintain
       distinct hardware, event, user, and pin-controller state machines. Rust
       stops at acquisition and final release rather than copying their policy.
     - startup, adjacent consumer unbind, callbacks used during acquisition,
       focused value-free withdrawals, ABI probes, and object isolation.
   * - Diagnostics, error pointers, warnings, and warning-return primitives
     - C err-pointer, warning, logging helpers in ``drivers/gpio/gpiolib.c``
       and ``drivers/gpio/gpiolib-devres.c``
     - Pointer encoding, kernel warning semantics, and message formatting are
       ABI or observability primitives. Rust owns when each error, rollback,
       or warning is emitted and preserves the original error result.
     - injected failures, invalid inputs, explicit unhinge warning, focused
       diagnostics, KASAN, and KCSAN.
   * - GPL-only exports, complete fallback, C-only bodies, and retained call
       graph
     - C export metadata and all 28 inverse-configuration bodies in
       ``drivers/gpio/gpiolib.c`` and ``drivers/gpio/gpiolib-devres.c``
     - The 21 public entries retain their GPL-only class and exact
       prototypes. Fallback and C-only implement all 28 same-named state
       entries directly; retained code calls the seven internal entries
       without a public C tail-call adapter or duplicate definition.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; helper/adapter audits; object and symbol
       checks; license probes; and seven negative package gates.

Risk: A layout or flag defect can corrupt a descriptor, public array,
provider callback, or devres layout. A publication or reference defect can
expose requested state before provider ownership is ready, double-drop a
module or device reference, retire a live label, or clear state while a
concurrent provider operation observes it.

A configuration defect can publish partial pull, bias, drain, or direction
state, skip a rollback callback, or reverse setup ordering. An array defect can
leak the member whose fast-path growth failed, free a reallocated pointer
twice, retain wrong mask bits, or release members outside fixed order. A
managed or hog defect can publish an incomplete action, drop an owned
descriptor too early, resurrect a failed hog bit, or make Native and complete
C behavior diverge. A boundary defect can retain a public tail-call adapter,
duplicate a layout, lose a GPL-only export, expose a helper or control, or
reuse provider or software-node state with the wrong owner.

Exit condition: Remove a retained boundary row only when Rust can own its
named layout, primitive, callback, or policy without changing the C ABI,
SRCU and RCU guarantees, reference ownership, or final-release timing. The
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
and Production Rust objects directly define all 28 entries; their C objects
retain exactly 74 justified helpers; Fallback, non-direct KASAN, and C-only
retain all 28 complete C bodies; and the eight formal and four auxiliary
builds, focused and failure matrices, adjacent regression, startup, object,
disassembly, strict-frame, external-module, lint, documentation, and negative
gates pass.

Native regulator handle state
-----------------------------

:doc:`native-wave8-regulator-handle-state` defines 23 regulator
consumer-handle state entries directly in Rust. Rust owns lookup-result
transfer, provider references, locked conflict rechecking and publication,
list membership, ``open_count`` and exclusive ownership, initial status and
supply propagation, bulk rollback, device-managed publication, and final
release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Consumer handle, bulk devres, get type, provider, device, and public
       bulk-data layouts
     - C ``include/linux/regulator/consumer.h``,
       ``include/linux/regulator/driver.h``,
       ``include/linux/regulator/machine.h``, and
       ``include/linux/regulator-handle-state-rust.h``
     - Consumer handles cross provider lists, devres teardown, sysfs, debugfs,
       and public callers; provider records cross hardware callbacks,
       constraints, coupling, and notifiers. Rust projects the authoritative
       layouts instead of defining parallel representations.
     - focused lifecycle and managed cases; compile-time bulk-data,
       mode, and error-flag ABI checks; strict frames; object audits; and
       disassembly.
   * - Provider registration, unregistration, supply lookup, aliases, dummy
       policy, coupling, and supply resolution
     - C ``drivers/regulator/core.c``, ``drivers/regulator/of_regulator.c``,
       and provider drivers
     - These paths own persistent provider objects, global maps, lookup
       mutexes, firmware and platform policy, coupling, and provider teardown.
       Rust accepts only a referenced provider or encoded error from a named
       lookup helper and owns the subsequent consumer-handle transaction.
     - focused normal/optional/exclusive/dummy variants; provider teardown;
       adjacent ``software-node-links``; startup; and external-module probes.
   * - Provider operations, enable/disable state, voltage and current control,
       modes, power budgets, user interfaces, and notifier dispatch
     - C public regulator state machines, ``struct regulator_ops`` callbacks,
       and provider drivers
     - Operational calls mutate shared provider state and hardware policy that
       outlives one consumer handle. Rust selects only initial status,
       initial-load, and supply-enable helpers required by acquisition and
       owns every rollback decision around those calls.
     - exclusive supply chain, recursive enable failure, bulk initial-load
       failure, invalidation and recovery, PREEMPT_RT lockdep, KCSAN, and
       external-module probes.
   * - Regulator-list mutex, provider lock, list nodes, open and exclusive
       publication, module references, and device references
     - C lock, list, reference, and error primitives in
       ``drivers/regulator/core.c``
     - Concurrent acquisitions must serialize conflict rechecking and handle
       count publication with destruction, while global lookup and final put
       retain their existing lock order. Rust owns which state changes inside
       those locks and every reference timing; C retains the primitives.
     - four-worker SMP4, shared/exclusive conflict races, injected module and
       allocation failures, provider teardown, KCSAN, and final release.
   * - Consumer-name and handle allocation, zeroed storage, and final free
     - C allocator helpers in ``drivers/regulator/core.c``
     - Names and handles cross sysfs, debugfs, list membership, and callers.
       Allocation and sanitizer-aware free remain C; Rust owns allocation
       timing, initialization, complete publication, and one final free.
     - injected name and handle allocation failures, managed publication
       failure, KASAN Native, strict frames, and disassembly.
   * - Sysfs links, debugfs files, and stateless device links
     - C aux framework, device-link, sysfs, and debugfs helpers in
       ``drivers/regulator/core.c``
     - Auxiliary objects have independent lifetime and best-effort semantics.
       Rust owns publication timing and unconditional retirement before list
       removal and free; C retains the ABI and framework primitives.
     - lifecycle auxiliary observation, failed public restrictions, automatic
       teardown, provider removal, and adjacent ``devres_resource_state``.
   * - Device-resource allocation, add, match, release, copy, and callback ABI
     - C callbacks and devres primitives in ``drivers/regulator/devres.c``
     - Single, bulk, and const-copy records cross device teardown callbacks.
       Rust owns early allocation, complete publication, exact explicit put,
       and failed-publication recovery; C retains the record and callback ABI.
     - managed single and bulk cases, automatic teardown, injected publication
       and copy failures, recovery, and object isolation.
   * - Error pointers, locking assertions, warnings, and diagnostic formatting
     - C ``ERR_PTR()``, ``PTR_ERR()``, ``WARN_ON()``, lock assertions, and
       message helpers in ``drivers/regulator/core.c``
     - Pointer encoding, lock checking, warning semantics, and exact messages
       are retained observability and ABI primitives. Rust selects when each
       runs and preserves the original returned error.
     - invalid type and id, missing constraints, dummy and exclusive messages,
       probe-error returning, unbalanced enable warning, KASAN, and KCSAN.
   * - GPL-only exports, complete fallback, C-only bodies, and retained call
       graph
     - C export metadata and all 23 inverse-configuration bodies in
       ``drivers/regulator/core.c`` and ``drivers/regulator/devres.c``
     - The 14 public entries retain their GPL-only class and exact prototypes.
       Fallback and C-only define all 23 selected entries directly; retained
       lookup, provider, and enable policy reaches only internal Rust entries
       without a public tail-call adapter or duplicate definition.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; helper/adapter and object audits; export checks;
       license probes; and seven negative package gates.

Risk: A layout defect can corrupt the private consumer handle, bulk devres
record, or public bulk-data ABI. A lock-order or publication defect can
expose an incomplete handle, lose an ``open_count`` update, clear an active
exclusive owner, double-drop provider ownership, or free handle data while a
concurrent provider user observes it. An initialization or rollback defect
can leave a failed exclusive acquisition enabled, reverse bulk traversal,
omit a load or supply rollback, attach an incomplete managed record, or
return a stale handle. A boundary defect can retain a C public tail-call
adapter, lose GPL-only metadata, expose an internal entry or helper, or make
Native and complete C fallback diverge.

Exit condition: Remove a retained row only when Rust can own its named
layout, primitive, callback, or policy without changing the public ABI,
provider lock order, reference ownership, auxiliary retirement, or
final-release timing. The package exits only when Native, KASAN Native,
KCSAN, PREEMPT_RT with lockdep, and Production Rust objects directly define
all 23 entries; their C objects retain exactly 51 justified helpers;
Fallback, non-direct KASAN, and C-only retain all 23 complete C bodies; and
the eight formal and four auxiliary builds, focused and failure matrices,
adjacent regression, startup, object, disassembly, strict-frame,
external-module, lint, documentation, and negative gates pass.

Native PHY provider registry state
----------------------------------

:doc:`native-wave8-phy-provider-registry-state` defines five generic PHY
provider-registry state entries directly in Rust. Rust owns provider
allocation and field initialization, child-node ancestry validation,
global-list publication and lookup, device-managed record publication,
rollback, OF child references, and final provider release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct phy_provider``, ``struct phy``, device, OF-node, callback, and
       module layouts
     - C ``include/linux/phy/phy.h`` public ABI declarations and Linux
       device/OF headers
     - Provider objects cross global lookup, retained callback dispatch,
       driver teardown, and external module callers. Rust projects the
       authoritative layout without defining a parallel ABI or changing
       callback types.
     - focused field and lifecycle cases; compile-time provider and PHY
       offset/size checks; strict frames; object audits; and disassembly.
   * - Provider mutex, global list anchor, intrusive list nodes, and held-lock
       assertions
     - C storage and lock/list primitives in ``drivers/phy/phy-core.c``
     - Retained consumer lookup pins the provider module and invokes the
       translation callback while holding the same mutex. Rust owns list
       membership and lookup match decisions; C retains the synchronization
       primitive and lock order.
     - registration order, four-worker SMP4, KCSAN, lookup removal, final
       cleanup, PREEMPT_RT lockdep, and disassembly.
   * - OF node get, parent, child-next, and put primitives
     - C OF reference and traversal ABI used through
       ``drivers/phy/phy-core.c`` helpers
     - Ancestry and direct-child lookup cross refcounted firmware nodes.
       Rust owns validation traversal, early-return cleanup, matching, and
       final child-reference timing while C retains node lifetime primitives.
     - invalid ancestry, root, sibling, and direct-child lookup; managed
       teardown; KASAN Native; and external-module probes.
   * - Zeroed provider allocation and final memory free
     - C allocator helpers in ``drivers/phy/phy-core.c``
     - Provider storage crosses public callers and list observers. The exact
       zeroed allocation and sanitizer-aware free remain C; Rust owns request
       size, initialization, publication, and one final free.
     - injected registration allocation failure, failed managed publication,
       KASAN Native, strict frames, and disassembly.
   * - Device-resource allocation, payload assignment, add, exact release,
       free, match, and release callback
     - C devres primitives and retained callbacks in ``drivers/phy/phy-core.c``
     - Managed records outlive registration until explicit put or device
       teardown. Rust owns when a complete provider becomes managed, rollback,
       and exact-release selection; C retains record and callback ABI.
     - managed lifetime, automatic teardown, injected devres allocation and
       publication failures, missing-record warning, and adjacent
       ``devres_resource_state``.
   * - Error-pointer construction and recognition, missing-device and
       missing-record warnings
     - C ``ERR_PTR()``, ``IS_ERR()``, ``WARN_ON()``, and ``dev_WARN_ONCE()``
       helpers in ``drivers/phy/phy-core.c``
     - Error encodings and warning sites are external ABI and diagnostic
       contracts. Rust owns which validation or warning condition runs without
       masking the encoded error or warning result.
     - null-device warning, error-pointer unregister, missing managed record,
       failure recovery, KASAN, and KCSAN.
   * - Remaining 35 generic-PHY exports
     - C ``drivers/phy/phy-core.c`` provider translation, legacy software
       lookup, PHY device creation and class teardown, hardware callbacks,
       runtime PM, regulator ownership, consumer references, and device links
     - These operations own independent hardware, regulator, runtime-PM, class,
       and consumer-handle state with different lifetimes from one provider
       registry object. Moving wrappers alone would not move those state
       machines and would combine unrelated ownership domains.
     - adjacent ``phy-common-props``, retained PHY startup, external-module
       retained-export probes, and unchanged C-only behavior.
   * - GPL-only exports, complete fallback, C-only bodies, and retained call
       graph
     - C export metadata and all five inverse-configuration bodies in
       ``drivers/phy/phy-core.c``
     - Four public entries retain exact GPL-only metadata and empty
       namespaces. Fallback and C-only define all five bodies directly;
       retained lookup calls the internal Rust lookup entry without a public
       tail-call adapter or duplicate Native definition.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; helper/adapter and object audits; export checks;
       license probes; and seven negative package gates.

Risk: A layout or lookup defect can publish an incomplete provider, accept an
unrelated node, return an object after list removal, or corrupt the public
``struct phy_provider`` ABI. A lock or node-reference defect can free a
provider while retained lookup borrows it or leak a child-node reference. A
managed-lifetime defect can leave a listed provider after publication failure,
attach an incomplete devres record, warn without exact matching, or free
twice. A boundary defect can retain a C public tail-call adapter, lose
GPL-only metadata, expose an internal entry or helper, or make Native and
complete C fallback diverge.

Exit condition: Remove a retained row only when Rust can own its named
layout, primitive, callback, or policy without changing the public ABI,
provider mutex order, OF node reference lifetime, devres callback ABI, or
final-release timing. The package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production Rust objects directly define all five
entries; their C objects retain exactly 25 justified helpers; Fallback,
non-direct KASAN, and C-only retain all five complete C bodies; and the eight
formal and four auxiliary builds, focused and failure matrices, adjacent
regression, startup, object, disassembly, strict-frame, external-module, lint,
documentation, and negative gates pass.

Native mutex slow-path state
----------------------------

:doc:`native-wave8-mutex-slowpath-state` defines the two internal non-RT
mutex slow transitions ``rust_mutex_lock_slow()`` and
``rust_mutex_unlock_slow()`` directly in Rust. Rust owns optimistic owner
waiting, waiter publication and removal, blocked-on and task-state ordering,
signal and wound/wait cancellation, retry and schedule choices, proxy-donor
selection, direct handoff, wake publication, and final task-reference release.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Mutex, waiter, task, owner, wake-queue, and wound/wait transaction
       layouts
     - C ``include/linux/mutex.h``, ``include/linux/mutex-rust.h``,
       ``include/linux/ww_mutex.h``, scheduler headers, and
       ``include/linux/mutex-slowpath-rust.h``
     - These layouts cross ordinary mutexes, wound/wait transactions,
       scheduler blocked-on and proxy execution, wake queues, debug and
       sanitizer builds, and external-module declarations. Rust projects the
       retained C representation and preserves every offset, size, and
       callback contract.
     - focused list, task-state, donor, and handoff cases; compile-time layout
       probes; KASAN Native; KCSAN; strict frames; object audits; and
       disassembly.
   * - Raw wait and blocked locks, IRQ state, task-state stores and barriers,
       rescheduling, signal, owner-on-CPU, proxy, scheduling, and wake
       operations
     - C primitives in ``kernel/locking/mutex.c`` and retained scheduler
       headers
     - Raw-lock IRQ and lockdep discipline, task-state ordering, scheduler
       wake effects, and signal predicates are shared scheduler and
       architecture contracts. Rust owns which state is published and every
       retry, schedule, cancellation, and wake decision.
     - optimistic spin and retry; signal rollback; injected failure
       recovery; four-worker SMP4; KCSAN; PREEMPT_RT lockdep for adjacent
       lock consumers; strict frames; and disassembly.
   * - Blocked-on set/get/clear, donor observation, waiter-list intrusive
       operations, first-waiter reads, and owner bit updates
     - C helpers over ``task_struct::blocked_on``, ``mutex_waiter::list``,
       ``mutex_waiters``, and owner flags in ``kernel/locking/mutex.c``
     - Blocked-on and waiter membership cross scheduler selection, proxy
       execution, FIFO ordering, and the wait-lock/blocked-lock order. Rust
       selects publication, comparison, removal, clearing, rollback, and
       handoff timing; C retains each indivisible layout primitive.
     - FIFO publication; wound/wait ordering; cancellation and removal;
       proxy-donor cleanup; repeated reuse; four-worker concurrency; and
       object audits.
   * - Optimistic spin, OSQ, owner trylock, owner preparation, handoff, and
       owner observation
     - Frozen Wave 7 and Wave 8 direct entries and retained C protocol
       primitives
     - Those operations own independently migrated optimistic and owner state.
       This package consumes their result and decides when to enter, retry,
       stop, or hand off; duplicating them would reopen completed work.
     - optimistic acquisition and handoff; proxy-donor handoff; four-worker
       exclusion; adjacent mutex suite; helper/adapter audit; and symbol
       isolation.
   * - Wound/wait position search, wounding, kill and waiter checks, and
       acquired-transaction update
     - Retained C wound/wait policy helpers in ``kernel/locking/mutex.c`` and
       ``kernel/locking/ww_mutex.h``
     - Wound/wait stamp priority, owner wounding, transactional death, and
       wake ordering form a separate sleepable-lock protocol. Rust selects
       when ordinary mutex acquisition consults that policy and owns rollback
       after its result.
     - wound/wait kill rollback; FIFO and waiter publication; injected failure
       recovery; RT-mutex/mutex adjacent coverage; KCSAN; and strict frames.
   * - Task references, wake-queue initialization, wake-aware raw unlock, and
       final process-wake delivery
     - C ``get_task_struct()``, ``put_task_struct()``,
       ``wake_q_init()``, ``raw_spin_unlock_irqrestore_wake()``, and
       ``wake_up_process()`` helpers
     - Task-reference ownership and scheduler wake-queue delivery retain
       atomic, preemption, and scheduler contracts. Rust acquires exactly one
       reference for a selected handoff and releases it only after wake
       publication.
     - handoff; signal rollback; injected failure; proxy donor; repeated reuse;
       four-worker SMP4; KASAN Native; KCSAN; and external-module symbol
       absence.
   * - Lockdep, contention and contended-release tracing, debug mutex and
       waiter checks, hung-task blocker state, and diagnostics
     - C lockdep, tracepoint, mutex-debug, hung-task, and warning primitives
       in ``kernel/locking/mutex.c`` and retained headers
     - These calls are observability, validation, debug poison, and hung-task
       ABI contracts with configuration-dependent behavior. Rust owns every
       call position and rollback while preserving original annotation and
       trace order.
     - all focused and failure cases; lockdep and KASAN Native boots; debug
       builds; strict frames; disassembly; and production absence of test
       controls.
   * - KUnit-only stage counters, selected-mutex failure injection, Native
       direct visibility, complete fallback, and C-only bodies
     - C and Rust symbols guarded by
       ``MUTEX_SLOWPATH_STATE_KUNIT_TEST`` plus inverse-configuration bodies
       in ``kernel/locking/mutex.c``
     - Controls observe stages or inject one safe failure after publication.
       They never replace production transitions or exist in Production or
       formal inverse builds. Fallback and C-only retain complete original C
       public and slow state.
     - focused failure recovery and exact selectors; Native direct ownership;
       fallback and C-only symbol isolation; 48 module probes; and seven
       negative package gates.
   * - PREEMPT_RT-disabled package and KUnit configuration, unexported
       visibility, existing export categories, and reporter applicability
     - C Kconfig declarations, ``rust/Makefile`` unexported lists, existing
       mutex export metadata, and ``scripts/rust_migration_gate.py``
     - Both package options explicitly depend on ``!PREEMPT_RT``. The RT
       object therefore belongs to the established real-time mutex
       implementation and must be checked with feature and KUnit disabled.
       The reporter preserves required Rust class checks, honors accurate
       recorded feature/KUnit expectations, and follows recorded KUnit-object
       presence. The record marks the internal slow glue as not required in
       C-only, where original public C entries own the state; the gate still
       requires both complete C transitions in Fallback and checks that the
       internal glue does not leak into C-only.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; reporter regression tests; 48 external-module
       probes; and seven negative package gates.

Risk: A shared-layout or owner-decoding defect can corrupt a waiter,
first-waiter pointer, owner cookie, task blocked-on state, or public mutex.
A raw-lock or publication defect can sleep with a lock held, expose an
incomplete waiter or blocked-on relation, wound before visibility, miss a
wake, or deadlock against ordinary lock order. A cancellation or retry defect
can leave stale task state, remove the wrong waiter, or fail rollback after
injected publication. A handoff or reference defect can publish ownership
without a live task, wake without transfer, leak or double-release the
reference, or release before the target can run. A configuration or record
defect can misdescribe the non-RT-only Kconfig, expect a nonexistent RT KUnit
object, retain a public C adapter, let a helper choose policy, expose a helper
or control, change an export category, or omit a complete inverse body.

Exit condition: Remove a retained row only when Rust can own its named layout,
raw-lock, scheduler, list, reference, wake, trace, debug, diagnostic, or
wound/wait contract without changing the shared ABI, ordinary lock order,
publication order, task-reference lifetime, export class, or RT
representation. The package exits only when Native, KASAN Native, KCSAN, and
Production Rust objects directly define both slow transitions; their C
objects retain exactly 50 justified helpers; Fallback, non-direct KASAN, and
C-only retain both complete original C bodies; PREEMPT_RT accurately disables
the package and KUnit object; and all formal and auxiliary builds, focused and
failure matrices, adjacent and RT regression, startup, object, disassembly,
strict-frame, external-module, reporter-test, lint, documentation, and seven
negative package gates pass.

Native rwsem wake state
-----------------------

:doc:`native-wave8-rwsem-wake-state` directly defines the four internal
non-RT rwsem transitions ``rust_rwsem_down_read_slowpath()``,
``rust_rwsem_down_write_slowpath()``, ``rust_rwsem_wake()``, and
``rust_rwsem_downgrade_wake()`` in Rust. Rust owns reader stealing, waiter
publication and removal, optimistic writer spinning, reader batching, writer
handoff, timeout and RT policy, signal cancellation, task references, wake
ordering, rollback, and final state restoration.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Rwsem, waiter, task, owner, and wake-queue layouts
     - C ``include/linux/rwsem.h``, ``include/linux/rwsem-rust.h``,
       scheduler headers, and ``include/linux/rwsem-wake-rust.h``
     - These layouts cross public rwsem callers, fast and slow paths, OSQ,
       task references, wake queues, debug and sanitizer builds, and external
       modules. Rust projects the retained representation and preserves every
       offset, size, owner encoding, and callback contract.
     - focused reader, writer, rollback, reuse, and concurrency cases;
       compile-time layout probes; KASAN Native; KCSAN; strict frames; object
       audits; and linked disassembly.
   * - Raw wait locks, exact IRQ state, and held-lock assertions
     - C helpers over ``rw_semaphore::wait_lock`` in ``kernel/locking/rwsem.c``
     - Raw-spin IRQ discipline and lockdep assertions are architecture and lock
       inventory contracts. Rust owns every acquire, release, save, restore,
       and trace position.
     - queue, batch wake, timeout handoff, signal rollback, injected failure,
       four-worker SMP4, KCSAN, adjacent rwsem, and disassembly.
   * - Count atomics and owner publication
     - C helpers over ``rw_semaphore::count`` and ``owner`` plus frozen Wave
       7 owner and count transitions
     - Count phase bits, reader bias, owner flags, and writer owner values cross
       fast paths, spinners, and wake classifiers. Rust owns every delta,
       publication, rollback, and spin decision; C retains indivisible atomics
       and the frozen Wave 7 encodings.
     - reader batch, optimistic owner change, writer handoff, timeout, failure
       rollback, repeated reuse, four-worker exclusion, and object audits.
   * - Waiter fields, intrusive lists, temporary wake lists, and first-waiter
       publication
     - C helpers over ``rwsem_waiter`` and ``rw_semaphore::first_waiter``
     - List poison, link layout, insertion, movement, extraction, removal, and
       first-entry behavior cross debug and sanitizer builds. Rust owns which
       waiter is published, moved, removed, woken, or retained.
     - queue publication, reader batching, writer ownership, cancellation,
       injected failure, repeated reuse, and linked layout audits.
   * - Task-state, signal, scheduling, need-resched, RT/deadline, owner-on-CPU,
       barriers, and CPU relax
     - C retained scheduler and task-state headers and helpers
     - These operations change scheduler visibility, migration, signals, and
       preemption context. Rust owns state selection, optimistic stop,
       retry, handoff, schedule, cancellation, and final running-state order.
     - optimistic owner change, handoff timeout, signal rollback, failure
       recovery, SMP4 concurrency, KCSAN, strict frames, and disassembly.
   * - Task references, waiter-pointer release/acquire publication, and
       wake-queue operations
     - C ``get_task_struct()``, waiter pointer publication helpers,
       ``wake_q_*()``, and ``wake_up_q()`` in ``kernel/locking/rwsem.c``
     - Reader wake transfers owned references into the wake queue before
       clearing a live task pointer; writers remain on the list until their
       own acknowledgment. C retains reference and scheduler queue mechanics;
       Rust owns selection, transfer, and final delivery.
     - reader batch, writer handoff, cancellation, injected failure, repeated
       reuse, KASAN Native, KCSAN, and external-module symbol rejection.
   * - Timeout/jiffies, contention and lock-event tracing, hung-task blockers,
       reader diagnostics, and preemption assertions
     - C deadline, clock, trace, lock-event, hung-task, debug, and lockdep
       helpers in ``kernel/locking/rwsem.c`` and retained headers
     - These calls encode timeout wraparound, observability, blocker state,
       debug ownership, and contention ordering. Rust owns each call position,
       count, and rollback while preserving original trace and diagnostic
       order.
     - all focused and failure cases; adjacent rwsem; lockdep, KASAN Native,
       and KCSAN; strict frames; disassembly; and Production control absence.
   * - Complete C body, C-only public path, C adapter presence, and KUnit-only
       controls
     - C conditional state in ``kernel/locking/rwsem.c`` plus
       ``RWSEM_WAKE_STATE_KUNIT_TEST``-guarded controls
     - Disabling the package restores the original C body byte-for-byte;
       C-only executes the original public C entries directly. Controls
       observe stages or inject one safe failure after waiter publication and
       never define production policy or exist in Production/C-only. Fallback
       C still supplies all four internal adapters.
     - focused rollback and exact selectors; Fallback, C-only, and KASAN-test
       suites; baseline object comparison; 48 module probes; and seven
       negative package gates.
   * - Unexported visibility, ordinary rwsem export classes, PREEMPT_RT
       disablement, and record accuracy
     - C Kconfig declarations, ``rust/Makefile`` unexported list, original
       export metadata, and ``scripts/rust_migration_gate.py``
     - The selected entries, helpers, and controls are internal; public rwsem
       entries retain their frozen empty-namespace exports. Both B5 options
       disable under PREEMPT_RT. C-only does not require internal adapter
       definitions because its original public C path owns the state.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; linked symbol metadata; 48 GPL/Proprietary probes;
       and strict package/negative gates.

Risk: A shared-layout or owner defect can corrupt waiter links, first-waiter
state, count phase bits, reader ownership, or optimistic-spin observation. A
raw-lock or publication defect can expose an incomplete waiter, block a
waker while a handoff decision runs, sleep with the wait lock held, miss a
signal, or deadlock against wake-queue order. A reader-batch defect can move
or release a task pointer without a live reference, decrement a grant too
early, or leave a reader queued. A writer defect can lose first-waiter
ordering, remove the wrong waiter, acquire without owner publication, or fail
injected rollback. An inverse or configuration defect can retain a C adapter,
let a helper choose policy, expose an entry, helper, or control, change export
metadata, lose complete C behavior, or compile B5 symbols in RT.

Exit condition: Remove a retained row only when Rust can own its named layout,
atomic, raw-lock, scheduler, list, reference, wake, trace, debug, or diagnostic
contract without changing the public ABI, lock and publication order,
task-reference lifetime, export class, or RT representation. The package
exits only when Native, KASAN Native, KCSAN, and Production Rust objects
directly define all four entries; their C objects retain exactly 55 helpers
and neither state body; Fallback and non-direct KASAN retain all four
adapters and the complete original body; C-only retains the complete original
public API; PREEMPT_RT contains no B5 symbol; and all builds, focused and
failure matrices, adjacent and RT regression, startup, object, disassembly,
strict-frame, external-module, lint, documentation, and seven negative gates
pass.

Native scheduler NOHZ CPU wake state
------------------------------------

:doc:`native-wave8-wake-nohz-cpu-state` directly defines the production
``wake_up_nohz_cpu()`` entry in Rust. Rust owns offline suppression,
full-NOHZ local and remote selection, stopped-tick continuation, current-CPU
suppression, idle-task publication, the single atomic reschedule-and-polling
result, IPI versus trace selection, failure injection and retry, and terminal
ordering.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - CPU-online, full-NOHZ, current-CPU, and stopped-tick observation
     - C helpers over CPU masks, context-tracking/static-key, per-CPU identity,
       and ``tick_sched`` in ``kernel/sched/core.c``
     - These predicates cross CPU hotplug, NOHZ policy, architecture identity,
       and tick state. Rust owns their order and short-circuiting; C retains
       synchronized observation and the caller's offline race.
     - offline, full-local stopped/running, remote-full, current-CPU, KCSAN,
       RT lockdep, strict frames, and disassembly.
   * - Runqueue idle-task and thread-info layout plus atomic reschedule poll
     - C helpers over ``cpu_rq(cpu)->idle`` and
       ``set_nr_and_not_polling(task_thread_info(idle), TIF_NEED_RESCHED)``
     - Idle-task lifetime, thread flags, and the racing fetch-or result cross
       scheduler layouts, idle-loop polling, architecture wakeups, and
       sanitizers. Rust owns when the pointer is acquired and how the one
       result selects the action.
     - idle IPI/polling trace, current-CPU no-op, injected publish failure,
       four-worker SMP4, KASAN Native, and helper/object audits.
   * - Full-NOHZ asynchronous IRQ-work publication
     - C ``tick_nohz_full_kick_cpu()`` helper
     - A full-NOHZ kick requires the tick scheduler's own membership recheck,
       per-CPU IRQ-work state, and asynchronous hardware delivery. Rust owns
       only the remote/local-stopped selection and call position.
     - local stopped, local running, remote full, failure before kick,
       PREEMPT_RT, adjacent timer queues, and linked disassembly.
   * - Architecture reschedule IPI and no-IPI tracepoint
     - C ``smp_send_reschedule()`` and
       ``trace_sched_wake_idle_without_ipi()`` helpers
     - IPI delivery and both scheduler tracepoint formats are architecture
       and observability ABIs. Rust owns the mutually exclusive action
       selected from the retained atomic result and its terminal return.
     - IPI and polling cases, exact selectors, KCSAN, RT lockdep, external
       symbol rejection, and object ownership.
   * - Complete C inverse, C-only public entry, KUnit controls, and visibility
     - C conditional state in ``kernel/sched/core.c`` plus
       ``SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST``-guarded controls
     - Disabling the package restores the original 75-line C body
       byte-for-byte; C-only executes that public entry directly. Controls
       observe stages or inject a one-shot abort and never decide production
       policy. The selected entry, nine helpers, and five controls remain
       unexported.
     - Fallback, C-only, and KASAN-test suites; exact-config baseline
       comparison; 14 builds; 48 module probes; and seven negative gates.

Risk: A CPU, runqueue, task, or thread-info projection defect can query or
modify the wrong target or break the exact fetch-or/polling observation. A
branch-order defect can wake an offline CPU, consult local tick state for a
remote full-NOHZ CPU, miss a local stopped-tick kick, choose IPI and trace
from different observations, or return before full-NOHZ continuation. An
inverse or visibility defect can retain a C tail-call adapter, let a helper
decide policy, expose an entry, helper, or control, or lose the complete C
fallback or C-only reference implementation.

Exit condition: Remove a retained row only when Rust can own its named CPU,
layout, atomic, IRQ-work, IPI, or trace contract without changing the public
signature, racing fetch-or result, publication and return order, export
class, or PREEMPT_RT representation. The package exits only when Native,
KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly define
``wake_up_nohz_cpu()``; C retains exactly nine helpers and no tail-call
adapter; complete Fallback and C-only entries remain; and all builds, focused
and failure matrices, adjacent and RT regression, startup, object,
disassembly, strict-frame, external-module, lint, documentation, and seven
negative gates pass.

Native dynamic POSIX clock state
--------------------------------

:doc:`native-wave8-posix-clock-state` directly defines all eleven dynamic
POSIX clock lifecycle, file-operation, and file-backed ABI entries in Rust.
Rust owns the complete registration, zombie, context, device-reference,
descriptor-guard, callback-ordering, rollback, and final-release state
machine. C retains only layouts, indivisible locks and references,
allocation, device and file primitives, validation, callback ABI dispatch,
diagnostics, export metadata, and complete fallback and C-only bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - POSIX clock, context, operations, device, cdev, file, inode, timex,
       and timespec layouts
     - C public headers and compile-time layout contracts in
       ``include/linux/posix-clock.h``, ``include/linux/posix-timers.h``,
       and ``include/linux/posix-clock-state-rust.h``
     - These layouts cross public dynamic clock drivers, cdev and sysfs,
       VFS files, POSIX clockid handling, callback signatures, sanitizer and
       lockdep configurations, and external modules. Rust projects the
       retained representation without creating parallel layouts.
     - dynamic ABI, lifecycle, callback dispatch, KASAN Native, KCSAN, strict
       frames, ABI layout probes, and linked disassembly.
   * - Read-write-semaphore initialization and read/write guard operations
     - C helpers over ``posix_clock::rwsem`` in
       ``kernel/time/posix-clock.c``
     - Lock implementation, architecture behavior, and lockdep annotation
       remain C-owned. Rust owns which guard is acquired and released for
       registration, unregistration, every file operation, and every
       descriptor callback.
     - zombie rejection, open rollback, four-worker SMP4 unregistration,
       PREEMPT_RT with lockdep, KCSAN, and guard-stage audits.
   * - Character-device initialization, cdev/device add and delete, module
       owner publication, and registration diagnostic
     - C helpers over the embedded cdev and external device in
       ``kernel/time/posix-clock.c``
     - Device-model publication, dev_t mapping, sysfs lifetime, owner
       assignment, and printf formatting are C framework contracts. Rust owns
       initialization order, add failure propagation, success-field
       publication, unregister removal order, and the registration reference
       release.
     - registration success and natural add failure, injected add failure,
       lifecycle, object ownership, Fallback and C-only comparison, and
       export audit.
   * - Context allocation/free plus device and file reference get/put
     - C allocator and reference helpers in
       ``kernel/time/posix-clock.c``
     - Object allocation, device lifetime, and file lifetime primitives must
       preserve exact reference counts and sanitizer behavior. Rust owns
       which context or descriptor owns each reference, rollback after
       allocation or callback publication, and final release.
     - open allocation and post-open failures, descriptor lookup failure,
       lifecycle close, descriptor zombie, KASAN, KCSAN, four-worker race,
       and helper/adapter net-change audit.
   * - Inode-to-clock lookup, dynamic clockid-to-file lookup, exact file-open
       identity, and private-data observation
     - C layout projections in ``kernel/time/posix-clock.c``
     - ``container_of()``, ``fget()``, and the original ``f_op->open``
       identity predicate cross mutable shared layouts and the exact file ABI.
       Rust owns lookup order, identity rejection, zombie handling, and all
       reference cleanup.
     - non-clock descriptor rejection, invalid clockid, zombie descriptor,
       four dynamic ABI cases, SMP4 concurrency, disassembly, and external
       module callback rejection.
   * - Strict timespec validation and write-mode publication checks
     - C validation helper and frozen file-mode ABI bit
     - ``timespec64_valid_strict()`` and the file mode bit are retained public
       validation and layout contracts. Rust owns the relative order between
       validation, descriptor lookup, callback injection, permission checks,
       optional callback selection, and result propagation.
     - timespec boundary and write-permission precedence, read-only and
       writable descriptors, missing callbacks, rollback, and exact selector
       runs.
   * - Nine optional driver callback invocations and unchanged return
       conversion
     - C callback helpers with the original
       ``struct posix_clock_operations`` signatures
     - Function-pointer ABI, optional-callback presence, driver-private
       context, and original C return conversions are shared external
       contracts. Rust owns callback selection, guard lifetime, arguments,
       result conversion, and paired release on post-open rollback.
     - open, release, read, poll, ioctl, four dynamic ABI callbacks, missing
       callback paths, injected callback failure, four-worker dispatch, and
       KCSAN data-race checks.
   * - Callback tables, C-owned GPL metadata, KUnit table accessors, Native-only
       Rust controls, and complete original fallback/C-only implementations
     - C emission in ``kernel/time/posix-clock.c`` and
       ``rust/Makefile``; complete inverse bodies in the same C file
     - The file-operation and ``k_clock`` tables point directly at Rust
       functions. The two registration exports remain GPL-only in C metadata;
       internal entries, 27 helpers, five test-only table accessors, and four
       Rust controls stay unexported. The table accessors exist only with the
       KUnit option and do not define production entries. Disabling the
       package restores the exact original C closure, and C-only constructs
       the same closure with Rust disabled.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; object/link/disassembly audits; 48 external-module
       probes; strict frames; and seven negative gates.

Risk: A layout or reference defect can corrupt a dynamic clock, its cdev,
its registered device pointer, or a file context; can accept a non-clock
file; or can release a device or file reference too early or twice. A
semaphore or publication defect can expose a zombie clock as live, remove
the device before established readers finish, or publish a device without
its owner. An allocation or callback defect can leak a context, omit the
driver release paired with a succeeded open, release a guard before callback
completion, reverse strict timespec and permission precedence, or change
callback error results. An inverse or visibility defect can retain a public C
adapter, let a helper choose policy, lose complete fallback or C-only
behavior, expose an internal entry, helper, or control, or change the two
GPL-only registration export classes.

Exit condition: Remove a retained row only when Rust can own its named layout
exchange, semaphore, device-model, reference, allocation, validation,
callback, diagnostic, or export primitive without changing the public
structure ABI, lock and publication order, device and file lifetimes,
callback result contract, or export class. The package exits only when all
eleven entries are direct Rust definitions in the applicable roles; C retains
exactly 27 helpers, five test-only table accessors, and no selected entry
body; complete original Fallback and C-only implementations remain; and all
builds, focused and failure matrices,
adjacent and PREEMPT_RT regression, startup, object and disassembly ownership,
strict-frame, external-module ABI, seven negative gates, lint,
documentation, and package gates pass.

Native timer tick-device state
------------------------------

:doc:`native-wave8-tick-device-state` directly defines all 22 tick-device
selection, replacement, transition, programming, suspend, freeze, shutdown,
and CPU-hotplug entries in Rust. Rust owns the complete control-flow state,
rollback, publication order, retry loops, and final detachment. C retains
shared layouts, per-CPU state, CPU masks, raw synchronization, narrow field
projections, callback bridges, diagnostics, module references, export
metadata, and complete fallback and C-only bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Tick-device, clock-event-device, CPU-mask, and time layouts
     - C ``include/linux/tick.h``, ``include/linux/clockchips.h``,
       ``include/linux/tick-device-state-rust.h``,
       ``kernel/time/tick-common.c``, and ``kernel/time/tick-oneshot.c``
     - These structures carry per-CPU storage, public callback signatures,
       feature and state constants, IRQ and mask fields, and the module owner.
       They cross the tick scheduler, freeze paths, clock-event core, CPU
       hotplug, and external modules. Rust projects the same layouts without
       defining parallel public storage.
     - object layouts, disassembly, strict frames, external-module layout
       probes, KASAN Native, KCSAN, and PREEMPT_RT builds.
   * - Per-CPU tick-device lookup, CPU identity, masks, and IRQ affinity
     - C per-CPU, mask, and affinity helpers in
       ``kernel/time/tick-common.c``
     - Per-CPU addressing, topology validity, mask comparison, and IRQ routing
       belong to architecture and CPU-hotplug contracts. Rust owns which CPU,
       mask predicate, and affinity action selects or configures a device.
     - selection, replacement, SMP1/SMP4 concurrency, CPU-hotplug and startup
       cases, KCSAN, KASAN Native, and disassembly.
   * - Clock-event and tick-device field projections and narrow setters
     - C helpers in ``kernel/time/tick-common.c`` and the frozen
       clock-event-state helpers
     - Field offsets and setter bodies remain with the shared layouts. Rust
       owns the decision to change features, mode, handler, next event,
       forced bit, state, or the published event pointer, and owns every
       ordering edge among those changes.
     - periodic/one-shot setup, programming recovery, shutdown and transition
       selectors, helper/adapter isolation, linked disassembly, and external
       symbol rejection.
   * - Jiffies raw lock, seqcount, deadline access, and tick arithmetic
     - C ``jiffies_lock``, ``jiffies_seq``, ``READ_ONCE()``/``WRITE_ONCE()``,
       and ``ktime_add_ns(next, TICK_NSEC)`` helpers in
       ``kernel/time/tick-common.c``
     - The lock, sequence publication, and time arithmetic are retained
       synchronization and clock contracts shared with timekeeping. Rust owns
       lock and seqcount begin/end positions, snapshot retry, deadline
       advance, callback order, and programming retry.
     - periodic setup, special periodic handling, recovery, KCSAN, PREEMPT_RT
       with lockdep, strict frames, and helper-stage counts.
   * - Freeze raw lock, lockdep map, depth, and online-CPU decision input
     - C ``tick_freeze_lock``, ``tick_freeze_map``, ``tick_freeze_depth``,
       online-CPU count, system state, trace, and lockdep helpers in
       ``kernel/time/tick-common.c``
     - Freeze depth and online count are shared with suspend sequencing and
       lockdep observes the retained map. Rust owns increment/decrement order,
       last/first-CPU selection, the timekeeping and scheduler-clock sequence,
       and lock release on every path.
     - nested freeze/resume, system-state assertions, PREEMPT_RT lockdep,
       KCSAN, startup, disassembly, and helper isolation.
   * - Timekeeping, accounting, profile, hrtimer, scheduler, and module
       callback bridges
     - C helpers over ``do_timer()``, wall-time and process updates,
       profiling, local hrtimer resume, one-shot notification,
       ``tick_sched_timer_dying()``, timekeeping suspend/resume, scheduler
       clock suspend/resume, watchdog touch, and module references
     - These calls cross retained timekeeping, scheduler, hrtimer, PM, and
       module-lifetime ABIs. Rust owns when each callback runs, its arguments,
       failure return, and relative position inside module-reference or
       shutdown transactions.
     - accounting, programming retry, suspend/resume, freeze, CPU dying,
       module and exchange rollback, PREEMPT_RT, KCSAN, and external module
       probes.
   * - Four original diagnostics, GPL-only metadata, and complete C
       implementations
     - C messages and ``EXPORT_SYMBOL_GPL(tick_broadcast_oneshot_control)``
       in ``kernel/time/tick-common.c``; complete inverse bodies there and in
       ``kernel/time/tick-oneshot.c``
     - Diagnostics and public export metadata retain their exact printf and
       GPL-only contracts. Disabling the package restores every original C
       body; C-only constructs the same closure with Rust disabled. Rust owns
       validation order and every diagnostic selection.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
       Production builds; Fallback/C-only/KASAN-test suites; helper/adapter
       audit; strict frames; 48 module probes; and seven negative gates.
   * - KUnit-only fake identity, callback seams, and task-owned IRQ guard
     - C test controls and context boundary in
       ``kernel/time/tick-common.c``; four Rust atomic controls in
       ``rust/kernel/tick_device_state.rs``; fixture guard in
       ``lib/tests/test_tick_device_state.c``
     - Deterministic failure injection and observation must not leak into
       Production or C-only builds. The fake context is visible only to its
       KUnit task and only while local interrupts are disabled; it is cleared
       before IRQ restoration on completion or action cleanup.
     - nine exact selectors, five repeated isolated shutdown boots, SMP1/SMP4
       focused matrix, KASAN/KCSAN/RT focused roles, object absence in
       Production/Fallback/C-only, and unexported-symbol audits.
   * - Clock-event, broadcast, hrtimer, timer-wheel, and CPU-hotplug state
       outside this package
     - Frozen Wave 5--7 direct Rust implementations and existing C callback
       edges
     - The package calls these direct production entries and does not edit
       their layouts, policy, rollback, exports, or helper contracts.
       ``tick_init()`` remains boot glue and
       ``tick_assert_timekeeping_handover()`` remains the frozen CPU-hotplug
       warning bridge.
     - frozen-path change audit, helper/adapter diff, 24-start adjacent
       matrix, PREEMPT_RT lockdep, KCSAN, KASAN Native, and startup boots.

Risk: A layout, mask, or per-CPU lookup defect can select or configure the
wrong tick device. A replacement or module-reference defect can publish a
device before exchange, leak a reference, shut down a broadcast placeholder
out of order, or fail to preserve a live device on rollback. A periodic,
programming, or transition defect can lose the seqcount retry, publish the
wrong handler or mode, stop or reactivate a device at the wrong boundary, or
return before the underlying clock-event callback accepts the event. A
suspend, freeze, timekeeping-handoff, or shutdown defect can reverse
local/broadcast order, leak depth or ownership, call the timekeeping sequence
on the wrong CPU, or publish a NULL event pointer before exchange. A fixture
scope defect can let a real timer interrupt consume fake test state through a
deferred IRQ-exit path.

Exit condition: Remove a retained row only when Rust can own its named layout,
per-CPU lookup, raw lock, seqcount, mask, affinity, field exchange,
timekeeping, scheduler, hrtimer, diagnostic, or export contract without
changing the public ABI, lock and publication order, module-reference
lifetime, callback result, or GPL-only class. The package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all configured entries; their C objects retain
exactly 58 helpers and no selected body; complete original Fallback and
C-only implementations remain; and all builds, focused and failure matrices,
adjacent regression, startup, object and disassembly ownership, strict-frame,
external-module ABI, seven negative gates, lint, documentation, and package
gates pass.

Native NTP frequency and phase state
------------------------------------

:doc:`native-wave8-ntp-frequency-state` directly defines all 12 non-PPS NTP
core entries in Rust. Rust owns frequency and phase calculations, offset and
``adjtime()`` draining, leap and error state, timex application and response
publication, RTC synchronization callback ordering and retry, boot
initialization, and permanent tick-adjustment rollback. C retains shared
layouts and storage, clock reads, hrtimer and workqueue primitives, persistent
clock and RTC hardware boundaries, audit and parser helpers, diagnostics, the
reviewed unowned status observation, export metadata, and complete fallback,
C-only, and ``NTP_PPS`` bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - NTP, timex, audit, timekeeper, hrtimer, workqueue, RTC, and timezone
       layouts
     - C public headers, ``include/linux/ntp-frequency-state-rust.h``,
       ``kernel/time/ntp.c``, and ``kernel/time/timekeeper_internal.h``
     - The layouts carry per-timekeeper storage, callback signatures, field
       offsets, status and mode constants, work and timer objects, hardware
       arguments, and the public timekeeper ABI. Rust projects the layouts
       without defining parallel public storage.
     - object layouts, disassembly, strict frames, external-module layout
       probes, KASAN Native, KCSAN, and PREEMPT_RT builds.
   * - Per-timekeeper NTP array and static synchronization object storage
     - C ``tk_ntp_data``, ``ntp_frequency_state_sync``, and the two live-data
       projection helpers in ``kernel/time/ntp.c``
     - Array addressing, fixed initialization, and static callback-object
       lifetime remain with C storage. Rust owns every state-value
       transition, success and rollback publication, and the choice of live
       or task-owned fixture projection.
     - focused frequency, timex, parse-recovery, sync-recovery, and
       four-worker cases; object ownership; KASAN Native; KCSAN; and strict
       frames.
   * - Hrtimer and workqueue initialization, queued inspection, cancellation,
       start, and queuing primitives
     - C helpers over the static synchronization hrtimer and work item in
       ``kernel/time/ntp.c``
     - The timer and work objects cross frozen hrtimer and workqueue
       lifetimes. Rust owns timer/work ordering, cancelled-versus-queued
       decisions, the callback result, and whether to rearm or hand off.
     - sync policy, persistent/RTC failure recovery, SMP4 workers, KCSAN,
       PREEMPT_RT lockdep, linked disassembly, and helper-stage counts.
   * - NTP and real-time reads, tick length, local persistent policy,
       timezone, persistent update, and RTC-class open/time/close boundary
     - C timekeeper, tick, persistent-clock, timezone, and RTC-class helpers
       in ``kernel/time/ntp.c``
     - These operations cross retained timekeeping and hardware contracts.
       Rust owns window membership, local-time adjustment, persistent-clock
       first attempt, ``ENODEV`` handoff, RTC retry, and expiry selection.
     - timex, sync-policy, Native hardware-failure recovery, startup,
       external-module generic API probes, KCSAN, and PREEMPT_RT.
   * - Audit field setters, command-line signed-64-bit parser, reviewed
       unowned status observation, and original leap diagnostics
     - C audit, parser, status, and logging helpers in
       ``kernel/time/ntp.c``
     - Audit layout, parser ABI, the one existing lockless observation, and
       exact diagnostic output belong to their subsystem contracts. Rust owns
       audit old/new ordering, parse failure rollback, every status decision,
       and diagnostic selection and timing.
     - timex and leap, parse failure and recovery, sync policy, helper/adapter
       audit, SMP4 concurrency, KCSAN, and disassembly.
   * - Complete inverse C implementation, PPS state, and export metadata
     - Original guarded C bodies in ``kernel/time/ntp.c``,
       ``EXPORT_SYMBOL(hardpps)`` in ``kernel/time/timekeeping.c``, and the
       PPS fallback tree
     - Disabling the package restores every original C body, including the
       PPS extension. C-only and ``CONFIG_NTP_PPS`` select that same complete
       closure. The package adds no selected export and must preserve the
       ordinary PPS export and GPL-only caller contract.
     - Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
       Production, test, adjacent, and PPS-fallback builds; all 62 module
       probes; helper/adapter audit; and seven negative gates.
   * - KUnit-only fixture identity, callback seams, failure injection, and
       task-owned IRQ guard
     - C fixture and callback controls in ``kernel/time/ntp.c``; four Rust
       atomic controls in ``rust/kernel/ntp_frequency_state.rs``; owner and
       cleanup guard in ``lib/tests/test_ntp_frequency_state.c``
     - Deterministic failure and stage observation must not leak into
       Production, Fallback without tests, C-only, or PPS fallback. The fake
       context is visible only to registered KUnit tasks while local
       interrupts are disabled and is detach-restored on every completion,
       assertion failure, and action cleanup.
     - seven exact selectors, SMP1/SMP4 focused matrix, KASAN/KCSAN/RT focused
       roles, object absence outside test roles, and unexported-symbol audits.
   * - Frozen timekeeping, hrtimer, tick-device, time namespace, and PPS state
       outside this package
     - Existing Wave 8 and Wave 5--7 direct Rust implementations plus the
       retained PPS callback edge
     - The package calls frozen production entries and does not edit their
       layouts, policy, rollback, exports, or helper contracts. Time namespace
       remains the next independent Stage C candidate; PPS remains a complete
       C fallback boundary.
     - frozen-path change audit, 24-start adjacent matrix, PREEMPT_RT
       lockdep, KCSAN, KASAN Native, PPS-fallback ABI, and startup boots.

Risk: A frequency, offset, error, leap, or timex defect can publish the wrong
tick length or response, lose an independent adjustment, corrupt a pending
leap transition, or leave a partially applied request. A callback-order defect
can queue work while the timer remains outstanding, republish a timer before
the current attempt finishes, or lose a retry after persistent-clock or RTC
failure. A hardware-boundary defect can reverse fallback order, apply the
wrong local timezone offset, misuse the persistent/RTC result, or extend a
device-open lifetime. A fixture defect can let real callbacks observe fake
NTP state.

Exit condition: Remove a retained row only when Rust can own its named layout,
storage, clock read, hrtimer or workqueue primitive, persistent-clock or RTC
boundary, audit or parser ABI, reviewed observation, diagnostic, PPS policy,
or export contract without changing lock and publication order, callback
lifetime or result, hardware fallback semantics, or public export class. The
package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
Production, and adjacent Rust objects directly define all 12 entries; their C
objects retain exactly 21 helpers and no selected body; complete original
Fallback, C-only, and PPS implementations remain; and all builds, focused and
failure matrices, adjacent regression, startup, object and disassembly
ownership, strict-frame, external-module ABI, seven negative gates, lint,
documentation, and package gates pass.

Native time namespace state
---------------------------

:doc:`native-wave8-time-namespace-state` directly defines all 12 time
namespace entries in Rust. Rust owns bounded conversion, sharing and clone
publication, complete allocation rollback, final release, task-locked
reference transfer, fork and install transitions, proc display and offset
publication, freeze policy, and owner lookup. C retains randomized layouts,
allocation and namespace-tree primitives, task/nsproxy and offset locks,
reference and ucount accounting, VDSO handoff, clock and capability checks,
display and error-pointer ABI, export metadata, and complete fallback and
C-only bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Randomized time namespace, offset, common, and proc-offset layouts
     - C public headers, ``include/linux/time-namespace-state-rust.h``, and
       projection/write helpers in ``kernel/time/namespace.c``
     - The layouts carry randomized field offsets, namespace ownership
       metadata, embedded ``ns_common`` position, offset types, and syscall
       ABI. Rust projects each field without defining a parallel public
       structure.
     - object layout, strict frames, external-module layout probes, KASAN
       Native, KCSAN, PREEMPT_RT, and disassembly.
   * - Allocation, namespace tree, ucount and user references, VDSO/RCU, and
       common lifetime primitives
     - C helpers in ``kernel/time/namespace.c`` and frozen namespace/VDSO
       owners
     - These operations cross allocator, namespace-tree, ucount, user,
       VDSO, reference-count, and RCU contracts. Rust owns rollback branches,
       publication order, final-release selection, and success/failure
       decisions.
     - clone rollback, release order, injected allocation/VDSO/common
       failures, SMP4 workers, KASAN, and strict frames.
   * - Task lock, nsproxy current/child fields, namespace reference update,
       and common conversion
     - C task-lock, nsproxy, and reference helpers in
       ``kernel/time/namespace.c``
     - The task lock protects foreign task identity and nsproxy fields; the
       namespace-wide reference update determines final release. Rust adds
       each reference before unlock and owns fork/install replacement order.
     - task-context access, concurrent four workers, KCSAN, PREEMPT_RT,
       disassembly, and helper/adapter audit.
   * - Offset lock, immutable metadata, mutable offsets, and freeze flag
     - C mutex and split metadata/offsets/freeze helpers in
       ``kernel/time/namespace.c``
     - Metadata is immutable after publication; offsets and freezing share
       the retained offset lock. Rust reads only metadata before the lock,
       checks freezing after acquisition, and performs no error path after
       publication begins.
     - offset validation, freeze cases, four-worker SMP4 concurrency, KCSAN,
       RT lockdep, object/disassembly audit, and strict frames.
   * - Monotonic and boottime clocks, timespec conversion, admission,
       capability, and task commit
     - C clock, capability, single-threaded, and commit helpers in
       ``kernel/time/namespace.c``
     - These calls cross retained clock, scheduler, security, and task-state
       contracts. Rust owns validation bounds, authority order, admission
       result, fork commit timing, and install rollback policy.
     - conversion bounds, real install/proc cases, failure recovery,
       external-module capability boundary, KCSAN, and PREEMPT_RT.
   * - Seq-file display, error-pointer encoding, and GPL export metadata
     - C format/error helpers and the unchanged
       ``EXPORT_SYMBOL_GPL(do_timens_ktime_to_host)`` metadata in
       ``kernel/time/namespace.c``
     - Format strings, pointer encoding, and the sole GPL-only cross-module
       entry are retained ABI. Rust owns which values and errors are emitted
       and when selected work completes.
     - display cases, external-module GPL/ordinary/proprietary probes,
       symvers, linked disassembly, and negative export gate.
   * - Complete inverse C bodies, C-only behavior, and ``TIME_NS=n`` absence
     - Original guarded C region in ``kernel/time/namespace.c`` and the
       package/C-unit Kconfig dependencies
     - Disabling this package restores all 12 original bodies; C-only and
       fallback variants build that same closure. Disabling ``TIME_NS``
       resolves the package option to ``n`` and removes the object.
     - Fallback/C-only/test and disabled-role builds, equal fallback
       instruction counts, 60 ABI probes, helper/adapter audit, and seven
       negative gates.
   * - KUnit-only fake identity, lock and callback seams, failure injection,
       and task-owned IRQ guard
     - C fixture helpers in ``kernel/time/namespace.c``; four Rust atomic
       controls in ``rust/kernel/time_namespace_state.rs``; fixture cleanup
       in ``lib/tests/test_time_namespace_state.c``
     - Deterministic failure and stage observation must not leak into
       Production, Fallback without tests, C-only, or disabled builds. The
       fake context is visible only to registered KUnit tasks while local
       interrupts are disabled and is cleared on completion or action cleanup.
     - eight exact selectors, SMP1/SMP4 focused matrix, KASAN/KCSAN/RT roles,
       object absence outside test roles, and unexported-symbol audit.
   * - Frozen timekeeping, timer, scheduler, namespace, and Wave 7 state
     - Existing Wave 8 and Wave 5--7 direct Rust implementations
     - The package calls frozen production entries and does not edit their
       layouts, policy, rollback, exports, or helper contracts. The namespace
       proxy lifecycle and user-namespace state retain their independent
       frozen boundaries.
     - frozen-path change audit, 28-start adjacent matrix, PREEMPT_RT
       lockdep, KCSAN, KASAN Native, strict frames, and startup boots.

Risk: A reference, allocation, or rollback defect can leak or double-release a
namespace, ucount, user namespace, embedded common object, or VDSO page. A
task/nsproxy or offset-lock defect can replace a field before its successor
reference exists, expose an offset before validation finishes, or read a
frozen or mutable field outside the required lock. A clock, capability,
layout, or display defect can validate the wrong owner, use a randomized field
at the wrong offset, encode an error as success, or emit inconsistent offsets.

Exit condition: Remove a retained row only when Rust can own its named layout,
allocator or RCU operation, task or offset lock, reference count, nsproxy
primitive, VDSO handoff, clock, capability, display ABI, error encoding, or
export contract without changing the public layout, lock and publication
order, reference lifetime, rollback behavior, or export class. The package
exits only when Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
Production, and adjacent Rust objects directly define all 12 entries; their C
objects retain exactly 45 narrow helpers and no selected body; complete
original Fallback and C-only implementations remain; and all builds, focused,
failure, concurrency, adjacent, startup, strict-frame, object, disassembly,
external-module ABI, seven negative gates, lint, documentation, and package
gates pass.

Native clocksource suspend state
--------------------------------

:doc:`native-wave8-clocksource-suspend-state` directly defines seven
clocksource suspend entries in Rust. Rust owns source selection, rating and
fallback decisions, timing snapshot publication, enable and disable
decisions, cycle acceptance, callback ordering, rollback at injected failure
points, and the watchdog resume handoff. C retains clocksource layouts and
lists, selected-state pointers, locking-phase rules, callbacks, cycle
conversion, diagnostics, export metadata, and complete fallback and C-only
bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct clocksource``, callback fields, list links, and the selected
       and timing state
     - ``include/linux/clocksource.h``, ``kernel/time/clocksource.c``, and
       projection helpers in
       ``include/linux/clocksource-suspend-state-rust.h``
     - The structure crosses clocksource drivers, timekeeping, registration,
       watchdog, and external modules. Its pointer identity, list nodes, and
       callbacks must keep one C-owned layout. Rust owns every selection and
       publication decision over those fields.
     - object/layout and external-module ABI probes, strict frames,
       disassembly, selection and callback cases, and KASAN Native.
   * - ``clocksource_mutex`` and the lockless late-suspend/early-resume phase
     - C registration and unbinding transaction in
       ``kernel/time/clocksource.c`` plus the frozen timekeeping call sites
     - Registration mutates the live list under the existing mutex, while
       late suspend and early resume run with interrupts disabled, non-boot
       CPUs unavailable, and user processes frozen. Rust must not introduce a
       lock, sleep, allocation, or fallible publication into either phase.
     - injected ordering cases, four-worker SMP4 concurrency, KCSAN,
       PREEMPT_RT lockdep, strict frames, and startup boots.
   * - Registered-list traversal and callback invocation ABI
     - C list primitives and callback dispatch helpers in
       ``kernel/time/clocksource.c``
     - C owns list-node ownership and the ``struct clocksource`` function
       pointer ABI. Rust owns first/last selection, successor or predecessor
       capture, callback-presence checks, reverse suspend order, forward
       resume order, and callback return handling.
     - selection, callback, equal/backward-cycle, no-callback,
       failure-injection, disassembly, and external-module ABI checks.
   * - Read, enable, disable, cycle conversion, diagnostics, and watchdog
       handoff
     - C callback helpers, ``cycles_to_nsec_safe()``, warning helpers, and
       ``clocksource_resume_watchdog()`` in ``kernel/time/clocksource.c``
     - Driver reads and callbacks are hardware ABI; cycle conversion is the
       retained scaled-math and wrap boundary; warning text and the watchdog
       transition are user-visible or independently owned contracts. Rust owns
       when each operation runs, whether its result changes the transaction,
       and every unwind.
     - enable-failure rollout, boundary timing, warning counts, watchdog
       handoff, injected failures, KASAN, KCSAN, and object disassembly.
   * - Registration, unbinding, and timekeeping call relationships outside
       this package
     - Frozen ``clocksource_unbind()``, registration transactions, and
       ``timekeeping_suspend()``/``timekeeping_resume()`` callers
     - These callers own when the direct Rust selection, timing, suspend, and
       resume entries run and which source or cycle value they supply. The
       package does not edit those independent transactions.
     - registration-fallback and unbind invariant, timing start/stop,
       adjacent clock-event/tick/NTP/timekeeping suites, RT lockdep, and
       startup.
   * - Unexported selected ABI, retained generic exports, and complete C
       fallback/C-only bodies
     - ``rust/Makefile`` export metadata, existing
       ``EXPORT_SYMBOL_GPL(clocks_calc_mult_shift)`` and ordinary
       ``EXPORT_SYMBOL(clocksource_unregister)``, and the inverse C region
     - Every selected entry, all 23 helpers, and all test controls must stay
       inaccessible to external modules. Existing GPL-only and ordinary
       clocksource APIs retain their classes. Disabling the package or Rust
       must compile the complete original C state machine.
     - 13-role config/build matrix, direct-entry and export audits, 56
       external-module probes, equal baseline Fallback instruction counts,
       Fallback/C-only focused cases, and seven negative gates.
   * - KUnit-only fixture projection, failure injection, and task-owned IRQ
       guard
     - C fixture helpers in ``kernel/time/clocksource.c``, four Rust atomic
       controls, and cleanup in
       ``lib/tests/test_clocksource_suspend_state.c``
     - Deterministic failure and stage observation must not enter Production,
       Fallback without tests, C-only, or non-test roles. The fixture is
       visible only to registered tasks with local interrupts disabled and is
       cleared on completion or assertion cleanup.
     - seven exact selectors, SMP1/SMP4 focused roles, four-worker CPU
       affinity, KASAN/KCSAN/RT focused runs, test-object role checks, and
       unexported-symbol audits.

Risk: A layout or pointer mismatch can publish an incomplete or stale
clocksource and call a callback after its owner was released. A selection
defect can choose a source that stops during suspend, restore an excluded old
source after an ordinary fallback search, or use the wrong rating or fallback
result. A timing defect can publish before enable succeeds, accept an equal or
backward cycle, skip required disable cleanup, or return a value inconsistent
with the retained conversion callback. A locking or callback-order defect can
sleep during frozen suspend, invoke reverse-order callbacks forward, omit the
watchdog resume handoff, or call a callback after unlinking. An export defect
can expose a selected entry or helper, change a retained GPL-only or ordinary
API class, or let direct Rust and Fallback behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
pointer, lock phase, list primitive, callback ABI, cycle conversion,
diagnostic, watchdog handoff, or export contract without changing the public
layout, concurrency phase, callback order, timing semantics, fallback
behavior, rollback result, or export class. The package exits only when
Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all seven entries; their C objects retain exactly
23 narrow helpers and no selected body; complete original Fallback and C-only
implementations remain; and all build, focused, failure, concurrency,
adjacent, startup, strict-frame, object, disassembly, external-module ABI,
seven negative-gate, lint, documentation, and package gates pass.

Native scheduler autogroup state
--------------------------------

:doc:`native-wave8-sched-autogroup-state` directly defines thirteen scheduler
autogroup production entries in Rust. Rust owns creation, publication and
thread movement, selection, signal reference transfer, final destruction,
the boot switch, nice transaction and rollback, reference-pinned display and
path formatting. C retains the shared layouts, reference and rwsem
primitives, signal and scheduler locks, frozen task-group operations, policy,
security, proc, formatting, RCU free, export metadata, and complete Fallback
and C-only implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Autogroup, task-group, signal, task, ``kref``, and rwsem layouts
     - C ``struct autogroup`` plus scheduler, signal, and task layouts;
       field and link projection helpers in ``kernel/sched/autogroup.c``
     - These objects cross scheduler, fork, exit, proc, autogroup, and
       external-module users. Their pointer links and reference/lock fields
       are shared layout ABI. Rust owns transitions and projects fields only
       through narrow helpers.
     - task/signal layout ABI probes, ownership audit, disassembly, strict
       frames, KASAN/KCSAN/RT builds, and real lifecycle cases.
   * - Autogroup reference ownership and final-destroy decision
     - Retained ``kref`` get/decrement helpers; Rust acquire, transfer, and
       drop transaction; frozen scheduler RCU free callback
     - A signal owns one reference, construction and temporary reads own
       independent references, and the final decrement decides destruction.
       C executes the atomic operation and the frozen scheduler release/RCU
       path; Rust owns when each operation is permitted and ordered.
     - reference-state case, signal fork/exit transfer, delayed free case,
       failure rollback, SMP4 workers, disassembly, and ownership audit.
   * - Signal-handler locking and whole-thread-group publication
     - Retained ``lock_task_sighand()``, unlock, next-thread, signal-pointer,
       frozen ``sched_move_task()``, and warning helpers
     - The signal lock makes the signal pointer and locked thread list stable.
       The frozen scheduler owns task/runqueue locks and each movement. Rust
       owns acquisition scope, replacement-reference acquisition before
       publication, complete traversal, old-pointer restoration, reverse
       movement, and the unlock/drop order.
     - create/attach/detach/fork cases, injected publication and thread-move
       failures with retry, four-worker resolution, PREEMPT_RT lockdep, and
       linked disassembly order checks.
   * - Frozen scheduler task-group lifecycle and RT aliases
     - Retained create, online, RT attach/clear, release, destroy, move, and
       shares-update helpers in ``kernel/sched/autogroup.c``
     - Task-group allocation, hierarchy registration, runqueue state, RT
       resources, delayed RCU destroy, and shares transactions remain in C
       scheduler state machines. Rust owns call order, rollback, and which
       retained operation applies to each lifecycle edge.
     - allocation/group failures, nice shares rollback, destroy cases,
       RT-group and PREEMPT_RT builds, adjacent scheduler suites, ownership,
       and disassembly.
   * - Global policy, throttle timestamp, identity, and proc visibility
     - Retained READ_ONCE/WRITE_ONCE policy helpers, C throttle storage,
       Rust atomic id, security/capability/time helpers, and seq formatting
     - Policy and timestamp are shared mutable scheduler/proc state, while
       security and capability decisions retain established kernel ABIs.
       Rust owns id allocation, authorization flow, rate-limit decisions,
       timestamp publication, write/read lock scope, and displayed fields.
     - selection and boot-switch cases, nice rollback, authorization paths,
       display/path cases, external ABI, KCSAN, and error recovery.
   * - Complete inverse implementation, C-only path, disabled branch, and
       export metadata
     - Guarded C bodies in ``kernel/sched/autogroup.c`` and fallback
       selector in ``kernel/sched/autogroup.h``; C export records in
       ``kernel/sched/autogroup.c``
     - Disabling the Rust state retains the original C state machine; C-only
       also disables Rust. Disabling ``SCHED_AUTOGROUP`` retains the no-op
       inline path. Two entries remain ordinary exports while eleven entries,
       54 helpers, and five controls remain private.
     - Fallback/C-only/test builds, object and symbol ownership, symvers,
       wrong-export and helper negative gates, external-module probes, and
       deliberate no-autogroup build.
   * - Native KUnit fixtures, five fault points, observation controls, and
       four-worker concurrency
     - Task-owned C fixture and C seams in
       ``lib/tests/test_sched_autogroup_state.c``; five Native-only Rust
       controls and private counters
     - Failure injection spans allocation, group creation, pre-publication
       attach, published thread movement, and nice shares. It must not enter
       Production, formal RT, inverse non-test builds, or C-only. Four
       isolated kernel threads perform eight real cycles each at SMP4.
     - public lifecycle, reference, selection, nice, failure rollback and
       retry, SMP1/SMP4, exact selectors, controls, KCSAN/KASAN, and object
       presence audit.
   * - Adjacent scheduler and exit behavior
     - Frozen production suites for signal copy, task exit, cgroup exit,
       task-group exit sync, utilization clamp, and CFS bandwidth
     - This package changes signal ownership and scheduler movement used by
       fork, exit, group-sync, and fair-task paths. The adjacent matrix keeps
       the established suites and their dependencies active in Native,
       Fallback, C-only, KASAN, and real PREEMPT_RT builds.
     - 60 accepted SMP1/SMP4 starts over five roles and six suites, including
       ordinary and RT lockdep runs. A task-exit observation race found at
       SMP1 was corrected only in its KUnit test by separate support commits.

Risk: A reference or publication defect can expose or destroy an autogroup at
the wrong time, leave a rolled-back thread in the new group, move threads in
the wrong order, release the old reference before publication is stable, lose
RT aliases, or free before the frozen scheduler RCU callback. A nice/display
defect can omit the autogroup lock scope, bypass throttling, publish shares
without nice state, leak a reference, or return a partial path. A
configuration or metadata defect can retain a C tail-call adapter, omit a
direct entry, leak a helper or control, lose Fallback or C-only support, or
change an ordinary export category.

Exit condition: Remove a retained row only when Rust can own its named layout,
signal or scheduler lock, reference primitive, thread traversal, frozen
task-group operation, policy/security/proc boundary, formatting, RCU free
execution, or export metadata without changing lifetime, lock scope,
publication order, movement, rollback, concurrency, or external-module ABI.
The package exits only when all thirteen entries are direct Rust definitions,
C retains exactly 54 narrow helpers, complete Fallback and C-only paths remain,
all direct and inverse roles pass their focused and adjacent checks, and every
build, ABI, object, disassembly, strict-frame, negative-gate, lint,
documentation, and package gate passes.

Native scheduler priority-change state
---------------------------------------

:doc:`native-wave8-sched-priority-change-state` directly defines four
scheduler priority-change production entries in Rust: ``set_user_nice()``,
``set_load_weight()``, ``sched_change_begin()``, and ``sched_change_end()``.
Rust owns nice admission, lock scope, DL/RT static updates, idle and ordinary
weight selection, direct or callback load publication, effective priority,
temporary dequeue and re-enqueue order, class-transition callbacks,
preemption and rescheduling, rollback, and lock release. C retains the
scheduler layouts, task-runqueue lock and clock state, weight tables and
scaling, scheduling-class callback ABI, frozen queue operations, per-CPU
temporary storage, export metadata, and complete Fallback and C-only
implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, scheduling-class, runqueue, load-weight,
       ``sched_change_ctx``, and private ``rq_flags`` layouts
     - C scheduler layouts and field helpers in ``kernel/sched/core.c``;
       the C-defined ``rust_sched_priority_rq_flags`` bridge in the package
       header
     - These layouts cross scheduler, task, syscall, PI, class, and external
       users. Private ``rq_flags`` contains interrupt, lockdep, and clock
       state and must not be exposed as an incomplete Rust binding. Rust
       owns decisions through field helpers and uses the complete bridge only
       as opaque lock storage.
     - shared-layout ABI probe, compile-time size and offset assertions,
       ownership audit, strict frames, KASAN/KCSAN/RT builds, and runqueue
       state restoration in focused cases.
   * - Task-runqueue lock, unlock, pin cookie, and interrupt-state restoration
     - Retained ``task_rq_lock()`` and ``task_rq_unlock()`` helpers with
       explicit private-layout copies
     - The scheduler lock protocol, lockdep pin and clock state, and saved
       interrupt flags are concurrency and architecture boundaries. Rust owns
       when the lock is acquired and released and every decision made under
       it; C performs the lock and restores the caller's exact state.
     - lifecycle, class-transition, rollback, four-worker SMP4, KASAN,
       KCSAN, PREEMPT_RT lockdep, startup, and disassembly.
   * - Runqueue clock update and class-ordering assertions
     - Retained ``update_rq_clock()``, ``lockdep_assert_rq_held()``, and
       callback precedence helpers
     - The clock update, lockdep assertion, and class ordering are scheduler
       core contracts. Rust owns whether the clock is skipped from matched
       flags and whether a degradation requests rescheduling; it may not
       weaken the retained assertion.
     - clockless and clocked begin/end cases, class transition, adjacent
       scheduler suites, RT lockdep, negative path restorations, and linked
       disassembly.
   * - Weight tables and fixed-point scaling
     - Retained ordinary/inverse tables and original ``scale_load()``
       operations in ``kernel/sched/core.c``
     - The tables and per-configuration scaling are established arithmetic
       state shared with all scheduler users. Rust owns idle versus ordinary
       selection, the validated static-priority index, and the single scale
       decision.
     - extreme and neutral weights, idle weight, ABI layout, KASAN/KCSAN,
       platform build configurations, and helper/adapter audit.
   * - Scheduling-class callback ABI and frozen queue operations
     - Retained optional switching hooks, ``get_prio()``, required callback
       selection, ``reweight_task()``, ``prio_changed()``, dequeue, enqueue,
       put-prev, set-next, wakeup-preempt, and reschedule entries
     - These callbacks and queue operations are the frozen scheduler state
       machine. Rust owns hook order, callback-versus-direct load publication,
       optional-hook selection, saved queued/running state, preemption versus
       rescheduling, and the exact point at which each retained operation
       runs.
     - public lifecycle, weight callback, matched save, real FIFO/normal
       transition, failure rollback, four workers, scheduler adjacent
       suites, linked disassembly, and PREEMPT_RT lockdep.
   * - Per-CPU temporary context and warning boundaries
     - C per-CPU ``sched_change_ctx`` and the two original one-shot warning
       helpers; Rust writes fields and owns matched-begin/end lifetime
     - The task runqueue lock makes one context exclusive until its matching
       end. The original invalid-flags and missing-class-flag warnings are
       user-visible diagnostics. Rust owns initializer order, saved state,
       and rollback; C owns storage and emits the unchanged warning.
     - context-order disassembly, class cases, KCSAN, RT lockdep, native and
       inverse ownership, and deliberate invalid-path static checks.
   * - Complete Fallback, C-only, disabled-package path, and export metadata
     - Guarded C bodies in ``kernel/sched/core.c`` and
       ``kernel/sched/syscalls.c``, the external C ``EXPORT_SYMBOL`` record,
       and Rust export suppression
     - Disabling the package retains the original C state; C-only also
       disables Rust. ``set_user_nice`` is ordinary and the other three
       entries, 39 helpers, and five controls are private. No C public entry
       tail-calls Rust.
     - Fallback, C-only, KASAN, no-priority-change, focused inverse cases,
       object/symbol ownership, symvers, GPL and ordinary external-module
       probes, negative export/helper tests, and source-body equality.
   * - Native KUnit fixtures, three ordinary failure points, RT failure
       paths, observation controls, and four-worker concurrency
     - KUnit-only seams in ``kernel/sched/core.c`` and
       ``lib/tests/test_sched_priority_change.c``; five private Rust controls
     - Failure injection spans pre-static-publication, post-weight
       publication, post-effective-priority publication, and the separate
       FIFO/DEADLINE rollback branches. It must not enter Production, formal
       RT, inverse non-test builds, or C-only. Four isolated kernel threads
       perform eight real nice updates each at SMP4.
     - seven direct focused cases, five inverse cases, exact selectors,
       SMP1/SMP4, class transition, failure retry, controls, KASAN/KCSAN, and
       object-presence audit.
   * - Adjacent scheduler and poll behavior
     - Frozen production suites for scheduler wake, utilization clamp, CFS
       bandwidth, task exit orchestration, task-group exit synchronization,
       and poll/select state
     - Priority and class changes are consumed by enqueue, wake, utilization,
       bandwidth, exit, and timeout-accuracy paths. The adjacent matrix
       keeps the existing suites active in Native, Fallback, C-only, KASAN,
       and real PREEMPT_RT builds.
     - 60 accepted SMP1/SMP4 starts over five roles and six suites,
       including the real ``set_user_nice()`` calls in poll/select and the
       RT lockdep configuration.

Risk: Treating private ``rq_flags`` as an opaque Rust value can overwrite
stack state and return with interrupts disabled; releasing the wrong lock or
updating a clockless scope can corrupt runqueue and class state. A weight
error can call ``reweight_task`` outside dequeue scope or publish the wrong
scaled value. A priority error can overwrite RT inheritance or skip the
required ``prio_changed`` callback. A class-change error can run callbacks in
the wrong order, omit put-prev or set-next, enqueue with an invalid clock, or
choose the wrong preemption action. A rollback error can leave a partial
static priority, weight, normal priority, or class state visible.

Exit condition: Remove a retained row only when Rust can own its named
scheduler layout, lock or clock state, weight arithmetic, callback ABI,
frozen queue operation, diagnostic, or export metadata without changing
interrupt and lockdep restoration, lock scope, callback order, queue state,
priority arithmetic, rollback, concurrency, or external-module ABI. The
package exits only after all four entries are direct Rust definitions, C
retains exactly 39 helpers, complete Fallback and C-only paths remain, all
direct and inverse roles pass focused and adjacent checks, and every build,
ABI, object, disassembly, strict-frame, negative-gate, lint, documentation,
and package gate passes.

Native scheduler affinity-change state
--------------------------------------

:doc:`native-wave8-sched-affinity-change-state` directly defines four
CPU-affinity producer entries in Rust:
``__set_cpus_allowed_ptr()``, ``__set_cpus_allowed_ptr_locked()``,
``set_cpus_allowed_ptr()``, and ``set_cpus_allowed_common()``. Rust owns
user-mask intersection, validation, no-op and busy decisions, destination
choice, snapshot, mask publication, pending installation and reuse, stop
reservation, direct queued move, completion, reference lifetime, rollback,
and final lock release. The accepted Wave 7 task migration entries remain
frozen consumers of the installed pending request.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, runqueue, private runqueue-flags, affinity-context, pending,
       completion, refcount, CPU-stopper, migration-argument, and cpumask
       layouts
     - C scheduler layouts plus complete package bridge layouts and static
       size and offset assertions in ``kernel/sched/core.c``
     - These layouts cross scheduler, task, syscall, PI, stop-machine,
       completion, and external users. Private runqueue flags contain saved
       interrupt, lockdep, and clock state. Pending contains a concurrent
       completion and CPU-stopper work item. Rust must not bind either as an
       incomplete type or inspect an unverified field offset.
     - shared-layout ABI probes, compile-time assertions, source and object
       ownership audits, strict frames, KASAN or KCSAN, and focused rollback
       and concurrent cases.
   * - Task pi lock, matching runqueue lock, lock transfer, unlock order, and
       interrupt or lockdep restoration
     - Retained ``task_rq_lock()``, ``task_rq_unlock()``, and
       ``move_queued_task()`` helpers with explicit complete lock storage
     - The pi lock serializes per-task pending state. The runqueue lock
       stabilizes task type, CPU location, waking, queued, donor, push, and
       migration state. A queued move releases the old runqueue and acquires
       the destination while transferring the same saved state. Rust owns
       every decision and exact release point; C owns the lock and
       restoration primitives.
     - public lifecycle, sleeping target, rollback, four-worker SMP4, KASAN,
       KCSAN, PREEMPT_RT with lockdep, startup, strict frames, and linked
       disassembly.
   * - Possible, active, online, possible-CPU, user-mask, scratch-mask, and
       requested-mask predicates and operations
     - Retained mask-source projection; subset, equality, membership,
       intersection, distributed destination, copy, weight, pointer exchange,
       and memory-manager affinity helpers
     - These masks are shared scheduler and cpuset policy state. Rust owns
       which restriction applies to a kernel thread or migration-disabled
       task, request validation, user-mask intersection depth, no-op and busy
       decisions, and the destination decision; C owns the mask primitives
       and any retained pointer publication.
     - public lifecycle, validation, migrate-disabled pointer restoration,
       sleeping-target move, NUMA hotplug queries, wake and RT placement
       adjacent suites, KASAN or KCSAN, and helper/adapter audit.
   * - Scheduling-class callback and frozen priority-change adapter
     - Retained ``do_set_cpus_allowed()`` class dispatch and frozen Stage E2
       ``sched_change_begin()`` or ``sched_change_end()`` consumer path
     - The class callback is a shared scheduler ABI that can point to the
       direct Rust ``set_cpus_allowed_common()`` entry or to another
       scheduling implementation. The frozen Stage E2 transaction supplies
       the established dequeue/enqueue scope. Rust owns mask publication
       order and rollback through this adapter; C retains dispatch and class
       lifetime.
     - direct callback definition, public and migrate-disable publication,
       injected publish failure, real scheduler adjacent suites, object
       ownership, linked disassembly, and PREEMPT_RT lockdep.
   * - Pending lifetime, stop reservation, reference count, completion, and
       owner-stack wait
     - Pending, refcount, and completion helpers in ``kernel/sched/core.c``;
       Rust owns the first pending object's stack scope and reference
       protocol
     - A first caller's pending lives in the Rust transaction stack and can
       remain visible to later callers and a queued CPU stopper. The task pi
       lock serializes pointer publication, destination update, removal, and
       completion. The creator must wait until later callers release their
       references before the stack storage ends. C owns refcount and
       completion primitives; Rust owns when each operation is legal.
     - sleeping-target completion, publication and pending failure rollback,
       four-worker SMP4, KASAN or KCSAN, strict frame checks, source lifetime
       audit, and linked disassembly.
   * - Frozen Wave 7 migration consumer and shared pending/migration argument
     - Unchanged Rust ``migration_cpu_stop()`` and ``select_fallback_rq()``
       in ``rust/kernel/sched_task_migration.rs``
     - The frozen consumer selects and executes queued move, waking,
       migration-disabled retry, completion, or fallback actions. It already
       interprets the pending and migration argument and was accepted by
       Wave 7. Reopening it would rewrite a frozen result. This package owns
       only producer installation, updates, reservation, removal, and
       completion timing through the same established ABI.
     - sleeping-target real stop or move, migration-disable path, startup,
       scheduler stop and wake adjacent suites, symbol ownership, disassembly
       boundaries, and unchanged frozen-source audit.
   * - CPU-stopper, push, direct move, push-marker, and stop-work delivery
     - Retained ``stop_one_cpu_nowait()``, ``push_cpu_stop()``,
       ``move_queued_task()``, ``rq->push_busy``, and migration-marker helpers
     - Stop-work reservation, high-priority stopper delivery, destination
       wake selection, and runqueue transfer are generic scheduler or
       architecture boundaries. Rust owns which path is selected, whether a
       stop is queued at most once, when the push marker is cleared, and the
       preemption-disabled unlock and delivery order; C executes the retained
       primitive.
     - public immediate path, sleeping direct move, resident-task stop path,
       rollback, four workers, KASAN or KCSAN, PREEMPT_RT lockdep, startup,
       and disassembly of delivery order.
   * - Complete Fallback, C-only, no-affinity-change path, diagnostics, and
       export metadata
     - Guarded original C bodies and ``EXPORT_SYMBOL_GPL`` site in
       ``kernel/sched/core.c``; original warning helpers; Rust export
       suppression and unexported-symbol lists
     - Disabling this package must run the complete original producer while
       preserving the frozen consumer. C-only also disables Rust. The public
       entry is GPL-only; three entries, 35 helpers, and five controls are
       private. No original C entry may tail-call Rust.
     - Fallback, C-only, KASAN fallback, no-affinity-change, focused inverse
       cases, object and symbol ownership, symvers, both-license external
       probes, source-body equality, wrong-export, missing fallback,
       fallback-leak, and direct-definition negative gates.
   * - Native failure injection, stage observation, focused fixtures, and
       four-worker concurrency
     - KUnit-only Rust controls and C fixtures in
       ``lib/tests/test_sched_affinity_change.c``; five unexported Rust
       controls
     - Admission, publication, and pending-creation failures must enter only
       the focused Native test build. Rollback must prove that no partial
       mask, pointer, count, current CPU, or pending survives and that a clean
       retry succeeds. Four isolated workers share one sleeping target and
       must report no negative production return.
     - six direct focused cases, four inverse cases, exact selectors,
       SMP1 and SMP4, failure retry, KASAN Native, KCSAN, object presence,
       and control leakage gates.
   * - Adjacent scheduler hotplug, wake, stop, RT placement, utilization, and
       bandwidth behavior
     - Frozen production suites selected by
       ``SCHED_WAKE_KUNIT_TEST``, ``SCHED_UCLAMP_KUNIT_TEST``,
       ``SCHED_CFS_BANDWIDTH_KUNIT_TEST``,
       ``SCHED_RT_PLACE_PICK_KUNIT_TEST``,
       ``SCHED_NUMA_HOTPLUG_KUNIT_TEST``, and
       ``SCHED_STOP_STATE_KUNIT_TEST``
     - CPU hotplug, wake placement, stop-task execution, real-time pickup,
       utilization clamping, and CFS bandwidth consume affinity publication
       and migration state. The adjacent matrix keeps these suites active
       while the package and its inverse roles change producer ownership.
     - sixty SMP1 and SMP4 starts across Native, Fallback, C-only, KASAN,
       and real PREEMPT_RT roles, including lockdep, real task and hotplug
       workers, and unchanged frozen adjacent behavior.

Risk: An incomplete lock or pending bridge can overwrite stack storage,
corrupt saved interrupt or lockdep state, queue a dangling completion, or
block a waiter indefinitely. A lock, mask, or publish-order error can change
affinity without both scheduler locks, intersect or validate the wrong
source, choose an inactive CPU, publish a partial mask, or release the wrong
runqueue after a move. A pending error can duplicate installation, lose a
later destination, complete before reserved stop work, or let the creator's
stack frame return while another caller or stopper still references it. A
configuration or metadata error can expose an internal entry, helper, or
control, change the GPL-only class, omit a C body, or reintroduce a C
tail-call adapter. A rollback error can leave a partial mask, pointer,
allowed-CPU count, memory affinity, or pending state visible.

Exit condition: Remove a retained row only when Rust can own its named
scheduler layout, pi or runqueue lock state, mask predicate or source,
pending or completion lifetime, CPU-stopper contract, frozen consumer ABI,
diagnostic, or export metadata without changing lock order, interrupt and
lockdep restoration, publication order, stop reservation, completion,
rollback, concurrency, or external-module ABI. The package exits only when
all four entries are direct Rust definitions, C retains exactly 35 narrow
helpers, complete Fallback and C-only paths remain, all direct and inverse
roles pass focused and adjacent checks, and every build, ABI, object,
disassembly, strict-frame, negative-gate, lint, documentation, and package
gate passes.

Native scheduler proxy-execution state
--------------------------------------

:doc:`native-wave8-sched-proxy-exec-state` directly defines the single
internal scheduler production entry ``find_proxy_task()`` in Rust. Rust owns
admission, mutex blocked-on chain traversal, edge stability, current-chain
classification, owner selection, ownerless return, idle publication, donor
deactivation, cross-runqueue migration, blocked-donor publication,
injected-failure recovery, and the final scheduling result. The entry remains
unexported, and the complete original C implementation remains available as
Fallback and C-only code.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, mutex, runqueue, private runqueue-flags, scheduler-entity, and
       scheduler-class layouts
     - C scheduler and locking layouts; only the forward declarations exposed
       to bindgen are used, and every accessed field crosses a narrow helper
     - The blocked-on walk crosses task, mutex, runqueue, scheduler-class,
       lockdep, interrupt, and queue state. ``rq`` and ``rq_flags`` are private
       scheduler layouts, and task or mutex contents can change while their
       locks are held. Rust cannot bind those objects as incomplete opaque
       types or rely on layout equality across configurations.
     - task and mutex offset layout probes, source and object ownership,
       strict-frame restoration, KASAN Native, KCSAN, and focused owner and
       concurrency cases.
   * - Mutex wait lock, task blocked lock, blocked-on pointer, mutex owner, and
       exact edge recheck
     - Named get, lock, unlock, recheck, owner, clear, blocked classification,
       and blocked-donor helpers in ``kernel/sched/core.c``
     - The established order is runqueue lock, mutex wait lock, then task
       blocked lock. The wait lock keeps the observed owner alive; the task
       blocked lock stabilizes blocked-on and blocked-donor fields. Rust owns
       every acquisition, reverse release, recheck decision, owner decision,
       field publication, and restore point, while C performs the raw
       primitives.
     - missing-mutex and missing-owner cases, owner chain, publish and
       transition rollback, four-worker SMP4, KASAN or KCSAN, PREEMPT_RT
       unsupported-feature isolation, and linked disassembly.
   * - Task current, runqueue membership, delayed dequeue, task CPU, migrating
       and queued membership, task state, and owner race observations
     - Retained task, runqueue, state, and queue predicate helpers
     - These fields are produced by scheduler, migration, wake, stop, and
       scheduling-class state machines. Rust owns which predicates admit,
       idle, deactivate, migrate, retry, or publish; C owns their stable C
       implementations and the source runqueue lock scope.
     - owner-chain and action-plan cases, failure retries, four-worker SMP4,
       ``sched_wake``, ``sched_stop_state``, and accepted affinity adjacent
       suites, KASAN or KCSAN, and strict frames.
   * - Scheduling-class donor transition, idle next class, idle donor
       publication, idle reschedule mark, donor block, and donor deactivation
     - Retained ``put_prev_set_next``, idle transition, reschedule, block, and
       deactivate helpers
     - These are shared scheduler-class and runqueue callbacks whose selected
       class can change between builds. Rust owns when the donor is retired,
       when idle becomes next and donor, when the diagnostic observes state,
       and when blocking or deactivation runs; C executes the callbacks and
       queue operations in the original order.
     - missing-mutex and missing-owner deactivation paths, owner-chain return,
       ``sched_wake``, ``sched_stop_state``, PREEMPT_RT isolation, startup,
       strict frames, and disassembly of ordered helper calls.
   * - Cross-runqueue migration, target runqueue, wake-CPU preservation,
       balance-callback removal, source lock release and reacquire, clock
       update, and attach
     - Retained migration assertion, deactivate, CPU lookup and publication,
       wake-CPU, release, attach, and reacquire helpers
     - A blocked donor's scheduling context can move toward an execution
       owner on another CPU. The source runqueue lock must remain pinned until
       idle is published and the donor is dequeued; balance callbacks and the
       saved wake CPU must survive the lock transfer. Rust owns the complete
       migration order and calls each C primitive once at the established
       point.
     - owner-action migration classification, publish and transition rollback,
       four-worker SMP4, scheduler wake/proxy/stop adjacent suites, KASAN or
       KCSAN, strict frames, helper/adapter audit, and migration-order
       disassembly.
   * - Running, blocked-edge, and missing-owner diagnostics
     - Three retained one-shot warning helpers in ``kernel/sched/core.c``
     - The original state machine emits warnings for a running donor, a
       still-blocked donor during deactivation, and a final owner that left
       its runqueue. Rust owns the exact predicates and call sites so the
       warnings retain their one-shot semantics without moving diagnostic
       policy into helpers.
     - missing-owner path, deactivation branches, source diagnostics,
       KASAN/KCSAN clean logs, and disassembly of conditional helper calls.
   * - Complete C fallback, C-only implementation, unsupported no-proxy path,
       and export metadata
     - Guarded original ``proxy_*`` helpers and complete ``find_proxy_task()``
       body in ``kernel/sched/core.c``; Rust export suppression and
       unexported-symbol metadata
     - Disabling the Rust package must execute the complete accepted C state
       machine. C-only also disables Rust. The fallback body is byte-identical
       to the E3 baseline apart from the planned non-static linkage. The
       selected entry, 36 helpers, and seven controls remain unexported, while
       the ordinary ``sched_proxy_exec`` export stays unchanged in Native,
       Fallback, and Production; C-only keeps the frozen inline static-key
       path and exposes no such export.
     - Fallback, C-only, KASAN fallback, focused inverse cases, source-body
       equality, object and symbol ownership, symvers, stable ordinary,
       configuration-specific proxy, GPL, and proprietary module probes,
       missing-fallback, fallback-leak, wrong-export, and direct-definition
       negative gates.
   * - Native failure injection, stage observation, focused fixtures, C test
       wrapper, and four-worker concurrency
     - Seven unexported Rust controls and KUnit-only test seams in
       ``kernel/sched/core.c`` and ``lib/tests/test_sched_proxy_exec_state.c``
     - Admission, publication, and transition failures exist only in the
       focused Native roles. Publication rollback restores the exact previous
       blocked donor; transition failures run before a terminal mutation or
       scheduler action and leave held locks released. Production, adjacent
       non-focused runs, formal unsupported roles, and inverse builds contain
       neither failure injection nor Native controls.
     - six direct focused cases, four inverse cases, exact selectors, SMP1 and
       SMP4, three failure points with clean retry, KASAN Native, KCSAN,
       object-presence checks, and control leakage gates.
   * - Adjacent wake, mutex, stop, and affinity behavior
     - Frozen production suites selected by
       ``SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST``,
       ``MUTEX_SLOWPATH_STATE_KUNIT_TEST``, ``SCHED_WAKE_KUNIT_TEST``,
       ``SCHED_STOP_STATE_KUNIT_TEST``, and
       ``SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST``
     - Proxy execution is consumed by scheduler wake, mutex contention, stop
       work, and affinity publication. These suites exercise the shared task,
       runqueue, mutex, blocked-on, and scheduling-class contracts while the
       package and complete fallback alternatives change owner. The existing
       mutex suite remains disabled under PREEMPT_RT.
     - forty-eight accepted SMP1/SMP4 starts across Native, Fallback, C-only,
       KASAN, and real PREEMPT_RT adjacent roles, with clean lockdep and
       diagnostics output.

Risk: Treating a private task, mutex, runqueue, or scheduler-class layout as
an opaque Rust type can corrupt live scheduler data or break lockdep and
interrupt discipline. A wrong wait-lock/blocked-lock order, pre-release, or
owner observation outside lock lifetime can deadlock, use a vanished task, or
observe a torn blocked edge. A wrong idle-order path can leave next-class or
donor state referring to a task that is about to be dequeued. A deactivation
or migration defect can drop balance callbacks too late, move the donor to
the wrong CPU, lose wake-CPU preservation, fail to restore the source
runqueue lock and clock, or attach before source state is safe.

An export or fallback defect can expose the production entry, a helper, or a
control, change ordinary or GPL-only ABI, omit part of the complete C state
machine, or reintroduce a C tail-call adapter. A publication defect can leave
the owner pointing at the wrong blocked donor. A failure defect can consume
an injection without restoring visible state, double-unlock an edge, or
return an unavailable owner. A concurrency defect can race owner placement,
blocked classification, mutex ownership, or the current task within the
four-worker scheduler path.

Exit condition: Remove a retained row only when Rust can own its named task,
mutex, runqueue, lock, scheduler-class, queue, CPU-placement, diagnostic, or
export state without changing shared layout, lock order, interrupt and
lockdep restoration, owner lifetime, publication order, idle or donor
transition, deactivation, migration, rollback, concurrency, or
external-module ABI. The package exits only after ``find_proxy_task()`` is a
direct Rust definition, C retains exactly 36 narrow helpers, the complete
Fallback and C-only implementations remain, all direct and inverse roles pass
focused and adjacent checks, and every build, ABI, object, disassembly,
strict-frame, negative-gate, lint, documentation, and package gate passes.

Native scheduler wait-statistics state
--------------------------------------

:doc:`native-wave8-sched-wait-statistics-state` directly defines the three
scheduler wait, wait-end, and sleeper statistics production entries in Rust.
Rust owns clock sampling, wait-stamp rebasing, unsigned deltas,
signed-negative clamping, strict maxima, count and sum updates, timestamp
clears, migrating-task short circuit, task predicate branches, tracepoint
decisions, latencytop decisions, failure rollback, and final statistics
state. The entries remain unexported, and the complete original C bodies
remain available for Fallback and C-only builds.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Runqueue, task, and ``sched_statistics`` layouts with statistics field
       projections and commits
     - C owns ``struct rq``, ``struct task_struct``, and
       ``struct sched_statistics``; 24 named get and set helpers in
       ``kernel/sched/stats.c`` perform only one field access each
     - The statistics layout varies across scheduler configurations and is
       shared by task and CFS-group entities. The signedness and width of wait,
       sleep, block, and I/O-wait fields are part of that C layout. Rust owns
       every subtraction, clamp, comparison, increment, addition, and clear,
       and treats the layout only as an opaque caller-owned pointer.
     - public layout module probes, source and object ownership, strict-frame
       restoration, KASAN Native, KCSAN, focused state cases, and disassembly.
   * - Cached runqueue clock
     - One named runqueue-clock helper in ``kernel/sched/stats.c``
     - The cached clock belongs to the private runqueue and is valid under the
       caller's scheduler context. Rust owns which branch samples it, whether
       an interval samples a second time, and how each unsigned delta is
       formed; C retains the clock representation and read primitive.
     - exact-delta focused cases, signed-negative clamp, four-worker SMP4,
       PREEMPT_RT with lockdep, KASAN or KCSAN, strict frames, and linked
       disassembly of sample placement.
   * - Task migration and I/O-wait observations
     - Two named task predicate helpers with the original ``on_rq`` and
       ``in_iowait`` read semantics
     - These task fields are produced by frozen migration, wake, proxy, and
       timeout state machines. Rust selects the migrating short circuit and
       I/O-wait accumulation, while C preserves the encoded field access and
       its original read ordering under the caller's task lifetime.
     - migrating wait-end and I/O-wait focused cases, SMP4 concurrency,
       ``sched_fair_enqueue``, ``sched_fair_dequeue``, and ``sched_rt_place_pick``
       adjacent runs, with clean lockdep and sanitizer output.
   * - Generated scheduler-statistics tracepoint ABI
     - Four named wait, sleep, I/O-wait, and blocked tracepoint publication
       helpers in ``kernel/sched/stats.c``
     - Static-call cells, probe ABI, payload construction, and tracepoint
       ownership belong to the tracing subsystem. Rust owns whether an event
       is emitted, which task and delta it receives, and the fixed publication
       point relative to runtime and maximum updates.
     - null and present task paths, stage-order counters, migration short
       circuit, I/O-wait path, helper-call disassembly, and focused logs with
       no tracepoint or sanitizer failure.
   * - Latencytop enablement and scheduler-latency accounting
     - One named latency helper that preserves the existing configuration and
       runtime enablement gate
     - Latencytop availability, stack accounting, locking, and sleep or block
       classification support belong to that subsystem. Rust owns the call
       point, the original right-shift conversion, and the sleep versus block
       classification; C retains the gate and accounting implementation.
     - Native focused roles with ``LATENCYTOP`` enabled, both task branches,
       sleep and block ordering, instrumented object relocations, KASAN or
       KCSAN, and strict-frame builds.
   * - Complete C fallback, C-only implementation, disabled-schedstats path,
       and export metadata
     - Inverse guard around all three complete bodies in
       ``kernel/sched/stats.c``, no-op caller branches in
       ``kernel/sched/stats.h``, C-only Kconfig, and Rust unexported-symbol
       metadata
     - Disabling the Rust package must execute the accepted C bodies, and
       C-only must build them without Rust while ``SCHEDSTATS`` is enabled.
       With ``SCHEDSTATS=n`` the three symbols and all package helpers and
       controls must be absent. The three entries remain unexported and the
       package adds no external-module ABI.
     - Fallback, C-only, KASAN fallback, focused inverse cases, baseline
       source and machine-code equality, ``no-schedstats`` objects, symvers,
       GPL and proprietary module probes, and wrong-export, fallback,
       direct-definition, and malformed-record negative gates.
   * - Native failure injection, stage observation, KUnit caller wrapper, and
       four-worker concurrency
     - Seven unexported Rust controls, focused configuration-only branches,
       and the KUnit-only runqueue-lock caller in ``kernel/sched/stats.c``
     - Admission, branch, and commit failure injection and stage counters
       exist only in focused direct roles and match the exact test-owned
       statistics pointer registered by reset. Production, adjacent
       non-focused roles, and every inverse configuration contain no failure
       selector or Native control. The C wrapper is a test caller only; it
       acquires the real runqueue lock and invokes the selected production
       owner without replacing it.
     - wait-start admission, all-entry branch and commit failures, rolling
       snapshot and clean retry, stage ordering, six direct and four inverse
       focused cases, exact selectors, SMP1 and SMP4, four real workers,
       twelve repeated RT full-suite runs, and object-presence and leakage
       gates.

Risk: Treating a runqueue, task, or scheduler-statistics layout as an
independently owned Rust object can overwrite configuration-selected storage,
misread signed runtime accumulators, or use a pointer after the caller's
scheduling context ends. Sampling the wrong cached clock, changing unsigned
wrap behavior, or comparing maximums loosely can publish a wrong delta, lose
a strict maximum, mis-account runtime, or break migrating wait rebasing.

A branch or arithmetic defect can suppress a required tracepoint, trace a
null task, credit block time to sleep only, double-account latency, bypass
latencytop enablement, leave a timestamp nonzero, or lose an I/O-wait event.
A failure-hook defect can consume an injection and still mutate a field, leave
a timestamp or aggregate visible on rollback, change a retry result, or leak
production failure state. A metadata or inverse-configuration defect can
expose one of the three entries or a helper or control, omit a complete C
body, leak Rust into ``no-schedstats``, or change external-module access.

A concurrency defect can race a migrating-task predicate or I/O-wait
classification against wake, timeout, proxy, or migration state, or publish
fields under a different clock and lock context. An adjacent defect can change
CFS or RT placement and tick accounting that consume these entries, including
their behavior under real PREEMPT_RT and lockdep.

Exit condition: Remove a retained row only when Rust can own its named
statistics field layout, cached runqueue clock, read-only task encoding,
generated tracepoint call ABI, latencytop gate and accounting,
configuration-specific fallback, or deterministic observation seam without
changing arithmetic bits, observation points, publication order, caller lock
and lifetime contract, rollback, concurrency, configuration isolation, or
external-module ABI. The package exits only when the three entries are direct
Rust definitions, C retains exactly 32 helpers, the complete Fallback and
C-only paths remain, all direct and inverse roles pass focused and adjacent
checks, and every build, ABI, object, disassembly, strict-frame,
negative-gate, lint, documentation, and package gate passes.

Native scheduler RT and RR sysctl state
---------------------------------------

:doc:`native-wave8-sched-rt-sysctl-state` directly defines
``sched_rt_handler()`` and ``sched_rr_handler()`` in Rust. Rust owns their
admission, proc-result interpretation, lock acquisition and release, RT and
deadline validation order, both-field rollback, frozen deadline distribution
call point, RR conversion and default-reset branch, publication order, and
scheduler-domain rebuild ordering. The callbacks remain unexported. The
complete original C bodies remain available in Fallback and C-only builds,
and every other scheduler sysctl table remains C-owned.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Static ``sched_rt_sysctls[]`` table, ``struct ctl_table``,
       ``register_sysctl_init()`` lifetime, and proc callback ABI
     - C owns the table in ``kernel/sched/rt.c``, generic layout and callback
       type in ``include/linux/sysctl.h``, and the late initcall registration
     - The randomized table layout, callback signature, user buffer and file
       position arguments, metadata, and procfs lifetime cross the generic
       sysctl subsystem. Rust owns callback behavior but treats the table and
       arguments as opaque ABI inputs.
     - direct table-pointer and callback probes, startup registration,
       read/write focused cases, strict-frame object comparison, KASAN/KCSAN,
       and external-module layout rejection.
   * - Persisted scheduler fields and proc integer/min/max conversion
     - C owns ``sysctl_sched_rt_period``, ``sysctl_sched_rt_runtime``,
       ``sysctl_sched_rr_timeslice``, ``sched_rr_timeslice``, the two proc
       conversion helpers, and the four RT field get/set helpers
     - The fields cross scheduler policy, proc output, and diagnostics; their
       user-copy, min/max, partial error, and file-position behavior belongs
       to the proc implementation. Rust owns result interpretation, branch,
       conversion call points, and publication order.
     - RT read/write and rollback cases, malformed and min/max rejection, RR
       positive/zero/negative cases, four-worker SMP4, sanitizer roles,
       linkage, and disassembly.
   * - RT callback mutex, RR callback mutex, and ``sched_domains_mutex``
     - Local static mutexes and three narrow lock helpers; the existing
       ``sched_domains_mutex_lock()`` and unlock ABI
     - Mutex storage, implementation, lockdep integration, and domain
       synchronization belong to scheduler locking. Rust owns the exact RT
       acquisition order, independent RR acquisition, reverse release, and
       unlock-before-rebuild point.
     - lock-order stage cases, every injected RT and RR failure, SMP4
       concurrency, PREEMPT_RT with lockdep, strict frames, and disassembly of
       balanced calls.
   * - RT constraints validation
     - Existing ``sched_rt_global_validate()`` behind one narrow helper
     - Period/runtime limits and RT-group schedulability depend on
       configuration, ``rt_group_sched_enabled()``, and the retained
       ``rt_constraints_mutex`` and frozen ``__rt_schedulable()`` consumer.
       Rust owns when validation runs and how rejection triggers both-field
       restoration.
     - period below runtime, valid retry, RT-group on/off builds, adjacent
       ``sched_rt_group`` at SMP1/SMP4, KASAN/KCSAN, and PREEMPT_RT.
   * - Deadline bandwidth validation and distribution
     - Frozen ``sched_dl_global_validate()`` and ``sched_dl_do_global()``
       direct ABI consumers
     - These are already migrated closed state machines with scheduler, RCU,
       raw-lock, bandwidth, and cookie ownership. Rust owns their fixed
       succession after RT validation and the decision to distribute only a
       fully accepted pair.
     - valid distribution, injected post-validation rollback, adjacent
       ``sched_dl_bandwidth_state`` and ``sched_dl_admit_pick``, disassembly
       of calls, and full Native/fallback ABI checks.
   * - Scheduler-domain rebuild and configuration no-op
     - Existing ``rebuild_sched_domains()`` behind one narrow helper
     - CPU-hotplug and cpuset mutex ownership, partition rebuilding, and the
       ``CONFIG_CPUSETS=n`` inline no-op belong to topology and cpusets. Rust
       owns the unconditional call after both RT callback locks are released
       and preserves the call on read and conversion-error paths.
     - read, write, parse-error, validation-rollback, and injected-failure
       stage counts; RT-group adjacent cases; CPUSETS configurations;
       PREEMPT_RT; strict frames; and helper call relocation.
   * - RR time conversion and default constants
     - Three narrow helpers covering ``msecs_to_jiffies()``,
       ``RR_TIMESLICE`` as jiffies, and ``jiffies_to_msecs(RR_TIMESLICE)``
     - ``HZ``, rounding, unsigned-return conversion, and the scheduler's
       default timeslice are C build constants. Rust owns which branch
       selects a conversion or default and the exact two-field order.
     - positive, zero, negative, boundary, malformed, and failure-retry cases;
       KASAN/KCSAN; RT lockdep; linked disassembly; and pure-C fallback body
       equality.
   * - Complete C fallback, C-only implementation, ``SYSCTL=n``, export
       metadata, and focused fault/observation seam
     - Guarded original callback bodies in ``kernel/sched/rt.c``; 18 helpers
       and seven Rust controls; four KUnit-only direct-table bridge controls;
       test-only global and RT-group snapshot/restore fixtures; existing
       unexported symbol metadata
     - Disabling Rust must execute the complete accepted C callbacks, and
       C-only must build them without Rust. With ``SYSCTL=n`` the table,
       callbacks, helpers, and controls must all be absent. Fault selection is
       scoped to the exact test-owned ``ctl_table *``; the bridge resolves
       callbacks through the real table and does not replace either entry.
       The RT-group fixture prepares a legal root budget only when RT group
       scheduling is active and restores it after restoring the global
       fields.
     - Fallback/C-only/KASAN focused runs and body equality, ``no-sysctl``
       symbols, four-worker and seven-failure cases, RT-group and
       autogroup combined fixtures, control leakage, symvers,
       GPL/proprietary probes, and export/helper/direct/fallback/
       malformed-record negative gates.

Risk: An incorrect proc ABI or min/max forwarding decision can admit an
out-of-range RT value, alter the original partial-error state, truncate an RR
jiffies conversion, or publish a wrong normalized default. A validation or
publication defect can distribute deadline bandwidth before RT validation
accepts, distribute after deadline rejection, restore one RT field without
the other, rebuild domains while a callback lock remains held, or unlock in
the wrong order.

An RR branch or ordering defect can publish internal jiffies from a positive
value that was not converted, skip the normalized user-facing default, or
restore only the external field after an injected failure. A lock defect can
violate RT mutex to domain-mutex order or eliminate the independence of the
RR callback. A concurrency defect can race a callback against topology,
cpuset, RT-group, deadline, or proc operations.

A fallback, configuration, or metadata defect can omit the complete C
callback, select a production wrapper rather than the selected owner, leak
Rust symbols into Fallback or ``SYSCTL=n``, expose a helper or control, change
any external-module class, or let an unrelated proc conversion consume a
focused injection. An adjacent defect can break RT-group constraints, RT
timeslice dispatch, deadline validation or distribution, or deadline
admission.

Exit condition: Remove a retained row only when Rust can own its named table
layout, persisted field, proc user-copy/min/max contract, mutex or domain
lock, RT validation, frozen deadline operation, domain rebuild, conversion
constant or primitive, configuration no-op, or deterministic test seam without
changing callback ABI, value range, arithmetic, lock order, rollback,
publication order, configuration isolation, or external-module ABI. The
package exits only when both callbacks are direct Rust definitions, C retains
exactly 18 narrow helpers, complete Fallback and C-only callbacks remain, and
all build, focused, failure, concurrency, adjacent, startup, strict-frame,
object, disassembly, external-module ABI, negative-gate, lint, documentation,
and package gates pass.

Native sparse IRQ descriptor reference state
--------------------------------------------

:doc:`native-wave8-irq-descriptor-ref-state` directly defines the six
sparse-descriptor reference-to-release entries in Rust. Rust owns initial
reference publication, live reference acquisition, non-final and final
release, the single RCU handoff, delayed kobject transfer, fault rollback,
and terminal cleanup order. C retains the sparse descriptor and embedded
reference, RCU, kobject, cpumask, and statistics storage; atomic and
allocator primitives; grace-period and kobject models; the complete sparse
Fallback and C-only paths; and the independent dense descriptor path.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Sparse descriptor and embedded ``rcuref``, RCU-head, kobject, cpumask,
       and per-CPU-statistics layouts
     - C ``struct irq_desc`` in ``include/linux/irqdesc.h`` and projections in
       ``kernel/irq/irqdesc.c``
     - The descriptor crosses IRQ allocation, maple-tree publication,
       dispatch, statistics, proc/sysfs/debugfs, and external-module ABI.
       Rust owns the reference and callback decisions but projects and
       updates embedded objects only through narrow C helpers.
     - layout probes, object ownership, strict frames, KASAN/KCSAN, RT,
       startup, and disassembly.
   * - ``rcuref`` initialization, get, and put encoding and memory ordering
     - C ``include/linux/rcuref.h`` and the three ``ref_*`` helpers in
       ``kernel/irq/irqdesc.c``
     - Atomic encoding, saturation and dead states, ordering, preemption, and
       slow paths are architecture and concurrency primitives. Rust owns when
       initialization, acquisition, and release run and whether release is
       final.
     - initialization/get/final-put state, rollback recovery, four-worker
       SMP4, KCSAN, disassembly, and helper/adapter audit.
   * - RCU grace period and deferred callback ABI
     - C ``call_rcu()`` through the ``schedule_free`` helper; Rust
       ``delayed_free_desc()`` callback
     - Grace-period publication and callback ABI remain RCU core contracts.
       Rust owns the single final put to schedule handoff and the callback's
       transfer into kobject release. The C helper passes the direct Rust
       callback to ``call_rcu()``.
     - final put and RCU handoff, delayed-release order, KCSAN, RT lockdep,
       startup, disassembly, and named-export ABI probes.
   * - Kobject reference model and deferred release callbacks
     - C ``kobject_put()``, ``irq_kobject_type``, and the embedded-object
       projection helper; Rust ``irq_kobj_release()`` callback
     - Kobject count, sysfs-visible lifetime, `.release` ABI, and deferred
       release remain C/kobject-core state. Rust owns the delayed callback's
       single kobject drop and the final callback's cleanup order.
     - delayed and final release, public sparse lifecycle, SMP1/SMP4,
       startup, object ownership, disassembly, and external-module ABI.
   * - Cpumask, per-CPU statistics, and descriptor-storage release
     - C ``free_cpumask_var()``, ``free_percpu()``, and ``kfree()`` through
       three allocator helpers
     - These are allocator boundaries whose lifetime is established by the
       descriptor allocation. Rust owns the final masks/percpu/storage order
       and invokes each helper once. Under ``!CPUMASK_OFFSTACK`` the mask free
       compiles empty but the boundary remains valid for allocating configs.
     - ordered final-release case, KASAN Native, KCSAN, RT, public lifecycle,
       strict frames, and relocation-order disassembly.
   * - Allocation, lookup, maple-tree publication, teardown triggering,
       statistics, proc/sysfs/debugfs, and IRQ dispatch
     - Existing C owners in ``kernel/irq/irqdesc.c``, IRQ core, filesystems,
       and architecture code
     - These independent state machines allocate, publish, expose, dispatch,
       and trigger teardown; they do not choose a reference transition. Only
       initialization and teardown call the direct Rust reference entries at
       their retained interaction points.
     - public sparse lifecycle, adjacent domain/affinity/thread/IRQ-work/RCU
       suites, 13-role ownership, startup, and retained helper audits.
   * - Complete sparse C fallback, C-only implementation, and dense path
     - Guarded original sparse bodies in ``kernel/irq/irqdesc.c`` and
       ``kernel/irq/internals.h``; unchanged static-array dense code
     - Disabling the package or Rust must retain the complete original sparse
       initialization, atomic get/put, RCU callback, and kobject release. The
       dense configuration always retains its original array and inline
       semantics because it has no RCU/kobject release chain.
     - Fallback, C-only, and KASAN builds; inverse public lifecycle in
       Fallback-test, C-only-test, and KASAN-test; zero helper/Rust leakage;
       dense configuration review; and negative gates.
   * - Native KUnit fixture, fault points, stages, and controls
     - Task-owned context in ``lib/tests/test_irq_descriptor_ref_state.c`` and
       seven Native-only Rust controls
     - Fault points and stage counts must not enter Production, formal RT,
       inverse builds, or non-test Rust objects. Fixture state is Rust-owned
       for the direct backend and is not a C helper. Four-worker isolation uses
       a task-owned state and one final handoff.
     - ten Native cases, three failure points with retry, eleven exact
       selectors, SMP1/SMP4, inverse public lifecycle, object control audit,
       and ABI leakage probes.
   * - Export metadata and external-module ABI
     - Unexported selected/helper/control symbols and unchanged C export and
       layout metadata
     - All six entries, ten helpers, and seven controls are unexported.
       Retained GPL-only ``call_rcu()`` and ordinary ``kobject_put()`` keep
       their existing classes, as do public sparse descriptor APIs.
     - 48 GPL/proprietary probes, ``Module.symvers`` inspection, wrong-export
       negative gate, ownership audit, and unchanged sparse layout compilation.

Risk: A layout or atomic defect can corrupt an embedded object, revive a dead
descriptor, drop a live reference, or schedule RCU twice. A callback or
allocator-order defect can release the kobject before the grace period, clean
up a descriptor twice, free masks/percpu/storage in the wrong order, or leak
statistics. A configuration or export defect can leak a helper or control,
create a C tail-call adapter, expose a selected callback, alter external-module
ABI, or change dense descriptor behavior.

Exit condition: Remove a retained row only when Rust can own its named layout,
projection, atomic primitive, RCU grace period, kobject reference model,
allocator, or export contract without changing descriptor bytes, reference
ordering, callback ABI, rollback result, or cleanup order. The package exits
only when all six direct definitions and exactly ten referenced helpers pass
in direct roles; complete sparse Fallback and C-only paths retain no selected
Rust state; dense semantics remain independent; and all build, focused
failure/concurrency, selector, adjacent, startup, strict-frame, ownership,
disassembly, external-module ABI, seven negative-gate, lint, documentation,
and package gates pass.

Native IRQ chip transition state
--------------------------------

:doc:`native-wave8-irq-chip-transition-state` directly defines thirteen
IRQ activation, startup, mask, acknowledgment, unmask, disable, shutdown,
deactivation, and per-CPU transition entries in Rust. Rust owns the state
word publication, callback selection and invocation order, disable depth,
managed activation and abort decisions, resend ordering, warning decisions,
failure rollback, and final transition publication. C retains the descriptor,
IRQ-data, chip, cpumask, and lock layouts; callback and state projections;
frozen IRQ entries; and complete Fallback and C-only implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Descriptor, IRQ-data, chip, cpumask, and lock layouts plus state,
       depth, and chip-flag projections
     - C ``struct irq_desc``, ``struct irq_data``, and ``struct irq_chip``;
       six ``state``/``depth``/``chip_flags`` helpers
     - These broad layouts cross descriptor allocation, dispatch, procfs,
       external-module ABI, locking, and chip-driver code. Rust owns the
       transition and publication order but reads and writes fixed fields
       through narrow helpers.
     - layout probes, ownership audit, disassembly, strict frames,
       KASAN/KCSAN, RT, startup, and focused state cases.
   * - Installed chip callback table, presence decisions, and callback
       invocation ABI
     - C callback pointers and ``callback_present``/``call_callback`` helpers;
       Rust selects every callback and its order
     - The callbacks retain driver ABI, return types, callback context, and
       masking/ack/eoi semantics. Rust owns which callback runs, when it runs,
       and how its result orders publication or fallback.
     - callback identity and order, mask-ack fallback, threaded EOI,
       per-CPU callback choice, disassembly order, KCSAN, and ABI probes.
   * - Managed affinity and online masks, lazy-disable setting, and retained
       warnings
     - C affinity-mask projection, online intersection, lazy-setting, and
       warning helpers
     - Online state, frozen affinity masks, lock context, and warning formats
       remain CPU topology and IRQ-core contracts. Rust owns normal, managed,
       abort, forced-warning, failed-activation, and unactivated decisions.
     - managed activation/abort, forced warning, disable lazy/unlazy,
       disassembly, RT lockdep, and failure cases.
   * - Frozen domain activation/deactivation, automatic and managed affinity
       programming, and resend check/clear
     - Existing C IRQ-domain, IRQ-affinity, and IRQ-resend entries through six
       named helpers
     - These entries retain their own locks, callback models, hierarchical
       policy, and CPU lifecycle. Rust owns the transition's exact call point
       while the frozen entries retain their complete state machines.
     - activation/startup ordering, shutdown/deactivate, resend state,
       adjacent domain/affinity suites, ownership, and disassembly.
   * - Per-CPU enabled masks and the source of the threaded-EOI flag
     - C cpumask operations and chip-flag projection through named helpers;
       Rust owns bit publication and threaded callback order
     - Per-CPU masks may be separately allocated and remain part of descriptor
       storage. Chip flags retain driver ABI. Rust owns matching CPU checks,
       callback preference, bit publication, and rollback.
     - per-CPU failure points, SMP4 lifecycle, threaded-unmask order,
       KASAN/KCSAN, disassembly, and startup.
   * - Complete Fallback, C-only, and no-KUnit Production/RT implementations
     - Guarded C bodies in ``kernel/irq/chip.c`` plus the new public
       ``mask_ack_irq()`` prototype in the package header
     - Disabling the package or Rust must retain the complete original bodies.
       Production and the formal RT build retain C helpers but compile out
       the one test-only ``percpu_test`` reference, while the C helper remains
       available for the complete boundary inventory.
     - Fallback, C-only, Production, RT lockdep, inverse public lifecycle,
       helper/adapter audit, object ownership, and negative gates.
   * - Native KUnit fixtures, seven fault points, stage observation, and
       fourteen controls
     - Task-owned C context in
       ``lib/tests/test_irq_chip_transition_state.c`` and Native-only Rust
       controls
     - Injected failures must not enter Production, formal RT, inverse builds,
       or non-test Rust objects. The direct backend owns fixture transitions;
       four workers use isolated contexts and serialize each fixture.
     - public lifecycle, startup/managed/mask paths, seven rollback/retry
       points, SMP1/SMP4, exact selectors, object controls, and ABI probes.
   * - Export metadata and external-module ABI
     - Unexported thirteen entries, 21 helpers, and fourteen controls;
       unchanged C export and layout metadata
     - The selected boundary must not be linkable from GPL or proprietary
       modules. GPL-only affinity and ordinary chip assignment keep their
       original license categories as independent ABI probes.
     - 48 GPL/proprietary probes, ``Module.symvers`` inspection, wrong-export
       negative gate, ownership audit, and layout compilation.

Risk: A layout or projection defect can corrupt the descriptor state word,
disable depth, chip flags, callback table, or per-CPU mask. A transition
defect can publish before or after the wrong callback, lose managed-shutdown
state, invoke EOI or acknowledgment out of order, omit resend or domain work,
or retain partial state after rollback. A configuration or ownership defect
can leak a helper or control, retain a C adapter, lose a complete fallback, or
expose an unexported boundary.

Exit condition: Remove a retained row only when Rust can own its named layout,
state word, mask, lock contract, callback ABI, frozen domain or resend entry,
diagnostic, allocator, or export metadata without changing descriptor bytes,
transition order, callback lifetime and context, rollback result, or
external-module ABI. The package exits only after all thirteen direct
definitions, the complete 21-helper C boundary, full Fallback and C-only
implementations, and every required build, focused, failure, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.

Native IRQ enable and disable state
-----------------------------------

:doc:`native-wave8-irq-enable-disable-state` directly defines eight nested
disable, balanced enable, synchronization-path, locked internal, and NMI alias
production entries in Rust. Rust owns disable-depth publication, the
zero-to-one chip-disable decision, suspended and unbalanced enable warnings,
``IRQ_NOPROBE`` publication, the frozen startup handoff, the non-final depth
decrement, descriptor release before synchronization, failure rollback, NMI
alias selection, and final publication. C retains descriptor and state
layouts, lifetimes, locks, state projections, frozen chip transitions,
synchronization primitives, diagnostics, export metadata, and complete
Fallback and C-only implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Descriptor, IRQ-data, and chip layouts plus depth, suspended,
       noprobe, and chip-presence projections
     - C ``struct irq_desc``, ``struct irq_data``, and ``struct irq_chip``;
       projection helpers in ``kernel/irq/manage.c``
     - These layouts cross allocation, RCU lifetime, handler dispatch, PM,
       external-module ABI, locking, and driver callbacks. Rust owns publication
       and transition decisions but reads and writes the fixed fields through
       narrow helpers.
     - layout probes, ownership audit, disassembly, strict frames, KASAN,
       KCSAN, RT, startup, and focused state cases.
   * - Descriptor reference, descriptor lock, slow-bus lock, and
       caller-owned lock contracts
     - C acquisition and release helpers; existing callers retain their lock
       ownership
     - Public entries serialize against dispatch and driver callbacks, while
       PM and request setup deliberately call internal entries with an already
       held lock. Rust preserves both contracts without adding a lock.
     - no-sync/full/hard-IRQ/NMI order, nested and suspended depth, SMP4
       workers, KCSAN, RT lockdep, disassembly, and ABI probes.
   * - Retained synchronization, handler-wait, pending-chip, redirect-work,
       and threaded-waiter observation
     - C ``synchronize_irq()`` and ``synchronize_hardirq()`` plus their two
       named helpers
     - These observation primitives own cross-architecture handler and chip
       waiting protocols reached after descriptor release. Rust owns the
       exact call point and return propagation.
     - synchronization order, absent-descriptor behavior, hard-IRQ return,
       release-before-sync disassembly, startup, KCSAN, and external-module
       ABI.
   * - Frozen D3 chip disable, forced startup, resend, and chip-transition
       internals
     - Existing direct Rust or complete C D3 entries through two named helpers
     - The D3 transition owns chip callbacks, state bits, managed startup,
       resend checks, and callback order. Rust D4 owns only the depth decision
       and exact frozen call point.
     - depth-transition behavior, adjacent chip-transition suite, ownership,
       disassembly, fallback dependency, and KASAN/KCSAN.
   * - Complete inverse implementation, C-only path, no-KUnit direct paths,
       and export metadata
     - Guarded original C bodies and shared export records in
       ``kernel/irq/manage.c``
     - Disabling the package or Rust must retain the complete original entries.
       Production and formal RT compile out test controls while retaining C
       helpers. The four public export records stay outside the branch so
       every implementation has identical metadata.
     - Fallback, C-only, Production, KASAN, RT, inverse public lifecycle,
       helper/adapter audit, object ownership, ``vmlinux.symvers`` checks, and
       negative gates.
   * - Native KUnit fixtures, three fault points, four-worker concurrency, and
       nine controls
     - Task-owned C context in
       ``lib/tests/test_irq_enable_disable_state.c`` and Native-only Rust
       controls
     - Injected failures must not enter Production, formal RT, inverse builds,
       or non-test Rust objects. Four workers use isolated descriptors pinned
       to distinct online CPUs and perform 64 nested disable/enable cycles.
     - public/depth/sync/NMI/failure cases, exact rollback and retry, SMP1/SMP4,
       exact selectors, object controls, and ABI probes.
   * - Public and internal export categories
     - Ordinary ``disable_irq_nosync()``, ``disable_irq()``, and
       ``enable_irq()``; GPL-only ``disable_hardirq()``; unexported NMI and
       internal entries, 15 helpers, and nine controls
     - Public driver modules retain three ordinary and one GPL-only link
       contracts. NMI and internal entries have no module ABI. Every retained
       helper and control must remain private.
     - 48 GPL/proprietary probes, ``Module.symvers`` inspection, wrong-export
       and helper negative gates, ownership audit, and layout compilation.

Risk: A projection or lifetime defect can corrupt disable depth, suspended
or noprobe bits, chip presence, lock ownership, or descriptor release. A
transition defect can warn at the wrong depth, omit or repeat a zero-to-one
chip-disable request, call startup with suspended state, decrement the final
depth twice, synchronize before releasing the lock, or leave partial state
after rollback. A configuration or metadata defect can retain a C tail-call
adapter, leak a helper or control, lose C-only support, or change an export
category.

Exit condition: Remove a retained row only when Rust can own its named layout,
lock contract, descriptor lifetime, state projection, synchronization
primitive, frozen transition, diagnostic, allocator, or export metadata
without changing nested depth, callback context, release order, rollback
result, or external-module ABI. The package exits only after all eight direct
definitions, the complete 15-helper boundary, full Fallback and C-only
implementations, and every required build, focused, failure, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.

Native IRQ move completion state
--------------------------------

:doc:`native-wave8-irq-move-completion-state` directly defines five unexported
generic IRQ move-completion production entries in Rust. Rust owns pending
comparison, online-target selection, pending-bit and target-mask publication,
chip mask and unmask ordering, hierarchy callback selection, ``-EBUSY``
retry, failure rollback, and final completion state. C retains the fixed
descriptor, pending-mask, hierarchy, lock, cpumask, callback, and diagnostic
boundaries, frozen affinity programming, export metadata, and complete
Fallback and C-only implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Descriptor, IRQ-data, chip, pending-affinity bit, and pending target-mask
       storage plus state projections
     - C ``struct irq_desc``, ``struct irq_data``, ``struct irq_chip``, and the
       existing pending fields; projection helpers in
       ``kernel/irq/migration.c``
     - These layouts cross descriptor allocation and RCU lifetime, dispatch,
       external-module ABI, frozen affinity publication, and driver callbacks.
       Rust owns completion decisions but reads and writes fixed fields through
       narrow helpers.
     - layout probes, ownership audit, disassembly, strict frames, KASAN,
       KCSAN, RT, startup, and focused pending-state cases.
   * - Descriptor lock, hierarchy-parent links, and caller-owned serialization
     - C descriptor acquisition and the existing raw descriptor lock; parent
       projections and lock assertion in ``kernel/irq/migration.c``
     - Generic callers keep the established descriptor lock and hierarchy
       ownership, while active architecture completion keeps its original
       callback serialization and mask assumptions. Rust adds no lock or
       parent edge.
     - masked transition, active and already-masked cases, hierarchy
       selection, SMP4 workers, KCSAN, RT lockdep, disassembly, and ABI probes.
   * - Frozen Wave 7 affinity programming and installed mask, unmask, and
       force-completion callback tables
     - Existing direct Rust or complete C affinity entries and named callback
       observation helpers
     - The frozen affinity package owns target validation and programming;
       the chip transition and driver ABIs own mask and unmask callbacks.
       Rust owns only when the frozen call and installed callbacks run, plus
       the exact mask-move-unmask order and rollback.
     - ``-EBUSY`` retry, successful mask consumption, active-mask ordering,
       first hierarchy callback selection, adjacent affinity and chip suites,
       ownership, and disassembly.
   * - Pending-mask intersection and clear, cpumask, CPU-online, chip flag, and
       per-CPU diagnostic primitives
     - C cpumask and CPU-hotplug helpers, chip projections, and retained
       warning in ``kernel/irq/migration.c``
     - Mask feasibility, online-target selection, CPU placement, and the
       warning context retain architecture, scheduler, and printk boundaries.
       Rust owns the call order, branch selection, result, and rollback.
     - absent and online targets, forced cleanup, per-CPU rejection, empty
       masks, absent callbacks, CPU-hotplug adjacent tests, startup, KASAN, and
       KCSAN.
   * - Complete inverse implementation, C-only path, no-KUnit direct paths, and
       export metadata
     - Guarded original C bodies in ``kernel/irq/migration.c``
     - Disabling the package or Rust retains the complete original cleanup,
       hierarchy, masked, active, and capability state machines. Production and
       formal RT keep the public export records outside the selected branches.
       No selected entry is exported.
     - Fallback, C-only, Production, KASAN, RT, inverse public lifecycle,
       helper and adapter audits, object ownership, symvers checks, and
       negative gates.
   * - Native KUnit fixtures, three fault points, four-worker concurrency, and
       seven controls
     - Task-owned C context in
       ``lib/tests/test_irq_move_completion_state.c`` and Native-only Rust
       controls
     - Injected failures cover cleanup after pending clear, masked completion
       after pending clear, and active completion after chip mask. They must
       not enter Production, Fallback without tests, C-only, RT, or non-test
       objects. Four workers use isolated real descriptors and 64 cycles each.
     - public lifecycle, pending fixup, masked and active transitions,
       hierarchy, rollback and retry, SMP1/SMP4, exact selectors, controls, and
       ABI probes.
   * - External-module layouts and export categories
     - Unchanged descriptor, IRQ-data, and irqchip layouts; ordinary
       ``irq_set_chip()`` and GPL-only ``irq_set_affinity()``; unexported five
       entries, 21 helpers, and seven controls
     - Driver modules retain the established ordinary and GPL-only link
       contracts. Generic move completion remains kernel-internal. Every
       helper and Native control must remain private.
     - 48 GPL and proprietary probes, ``Module.symvers`` inspection,
       wrong-export and helper negative gates, ownership audit, and layout
       compilation.

Risk: A projection or ordering defect can lose, preserve, or consume the wrong
pending target, skip an affinity or chip callback, invoke the wrong hierarchy
callback, or leave the pending bit changed after rollback. A configuration or
metadata defect can retain a C tail-call adapter, leak a helper or control,
omit a direct role, lose C-only support, or change an export category.

Exit condition: Remove a retained row only when Rust can own its named
descriptor or IRQ-data layout, pending-mask storage, lock contract, hierarchy
lifetime, frozen affinity entry, chip callback, diagnostic, cpumask
primitive, or export metadata without changing callback order, retry result,
rollback, or external-module ABI. The package exits only after all five direct
definitions, the complete 21-helper boundary, full Fallback and C-only
implementations, and every required build, focused, failure, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.

Native RCU work state
---------------------

:doc:`native-wave8-rcu-work-state` directly defines the unexported RCU transfer
callback and the ordinary exported queue and flush production entries in Rust.
Rust owns PENDING admission, duplicate and disabled-inner-work rejection,
target and callback publication order, post-grace workqueue ordering, pending
and idle flush selection, failure rollback, and final publication. C retains
the fixed work, RCU, workqueue, atomic, IRQ, callback, barrier, lifetime, and
diagnostic boundaries, export metadata, and complete Fallback and C-only
implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Work, RCU, and workqueue layouts plus atomic state and field projections
     - C ``struct work_struct``, ``struct rcu_work``, ``struct rcu_head``, and
       opaque ``struct workqueue_struct`` layouts; atomic, container, and field
       helpers in ``kernel/workqueue.c``
     - These layouts cross workqueue execution, RCU callback ownership,
       allocation and outer-object lifetime, drivers, and external-module ABI.
       Rust owns admission and flush decisions but uses fixed fields through
       narrow helpers.
     - ABI layout probes, ownership audit, disassembly, strict frames, KASAN,
       KCSAN, RT, and focused real-``rcu_work`` lifecycle cases.
   * - PENDING state, frozen workqueue queue/flush, RCU callback publication,
       and grace-period barrier
     - Retained atomic PENDING and disabled checks; frozen ``__queue_work()``
       and ``flush_work()``; ``call_rcu_hurry()`` and ``rcu_barrier()`` helpers
     - The frozen workqueue and RCU callback layers own execution, callback
       visibility, grace-period synchronization, worker scheduling, and
       queue lifetime. Rust owns when each named operation runs and how state
       is published, selected, rolled back, or returned.
     - Duplicate admission, pending blocking flush, idle flush, publication
       ordering, three failure points, reuse, adjacent callbacks and
       workqueues, SMP4, ownership, and disassembly.
   * - Local interrupt state and RCU callback context
     - C ``local_irq_disable()`` and ``local_irq_enable()`` helpers
     - The original callback enters the frozen workqueue queueing operation
       with local interrupts disabled and restores them afterward. Rust owns
       the exact callback order but does not replace architecture IRQ-state
       primitives.
     - RCU callback lifecycle, focused queue publication, callback ordering,
       KASAN, KCSAN, RT lockdep, and disassembly.
   * - Workqueue and outer-object lifetime plus disabled-inner-work warning
     - Existing workqueue ownership and caller lifetime contract; retained
       ``clear_pending_if_disabled()`` warning and PENDING release
     - The target workqueue must remain live whenever a queue or callback is
       pending, and the outer ``rcu_work`` must remain stable through callback
       and flush. General disable and cancellation stay in the frozen
       workqueue layer; this package preserves the one warning and rejection
       applied after its unique PENDING claim.
     - duplicate/disabled admission, failure rollback, reuse, pending flush,
       adjacent work lifecycle and pool suites, ABI, and negative gates.
   * - Complete inverse implementation, C-only path, no-KUnit direct paths,
       and export metadata
     - Guarded original callback, queue, and flush bodies in
       ``kernel/workqueue.c``
     - Disabling the package or Rust retains the complete original grace-period
       and workqueue handoff. Production and formal RT keep the ordinary export
       records outside the selected branches. C-only disables Rust and builds
       the same implementation independently.
     - Fallback, C-only, Production, KASAN, RT, inverse public lifecycle,
       helper and adapter audits, object ownership, symvers checks, and
       negative gates.
   * - Native KUnit fixtures, three fault points, four-worker concurrency, and
       four controls
     - Task-owned C contexts in ``lib/tests/test_rcu_work_state.c`` and
       Native-only Rust controls
     - Injected failures cover queue admission, the uniquely claimed PENDING
       window before publication, and pending or idle flush before waiting or
       flushing. They must not enter Production, formal RT, inverse non-test
       roles, C-only, or non-KUnit objects. Four workers use isolated real
       ``rcu_work`` objects and eight cycles each.
     - public lifecycle, duplicate admission, pending and idle flush, failure
       rollback and retry, reuse, SMP1/SMP4, exact selectors, controls, and ABI
       probes.
   * - External-module layouts and export categories
     - Unchanged work, RCU, and delayed-work layouts; ordinary
       ``queue_rcu_work()``, ``flush_rcu_work()``, and ``queue_work_on()``;
       GPL-only ``flush_work()``; unexported callback, 15 helpers, and four
       controls
     - Driver modules retain the established ordinary and GPL-only link
       contracts. The callback and helper boundaries remain kernel-internal.
       Every helper and Native control must remain private.
     - 48 GPL and proprietary probes, ``Module.symvers`` inspection,
       wrong-export and helper negative gates, ownership audit, and layout
       compilation.

Risk: A PENDING, publication, ordering, flush, or rollback defect can admit one
work item twice, publish a callback before its target, execute work before the
grace period, lose PENDING after an injected failure, wait for the wrong half,
or report an idle or pending result inconsistent with the real queue state. A
configuration or metadata defect can retain a C tail-call adapter, leak a
helper or control, compile artificial failures into Production, omit a direct
role, lose C-only support, or change an ordinary export category.

Exit condition: Remove a retained row only when Rust can own its named work or
RCU layout, atomic PENDING storage, IRQ-state rule, RCU callback ABI,
grace-period barrier, frozen workqueue entry, disabled-work warning, lifetime
contract, or export metadata without changing callback order, publication,
flush result, rollback, concurrency, or external-module ABI. The package exits
only after all three direct definitions, the complete 15-helper boundary, full
Fallback and C-only implementations, and every required build, focused,
failure, concurrency, adjacent, startup, frame, ownership, disassembly, ABI,
negative-gate, lint, documentation, and package check pass.

Native softirq action state
---------------------------

:doc:`native-wave8-softirq-action-state` directly defines 15 non-RT generic
softirq production entries in Rust. Rust owns action publication, pending-bit
raise and coalescing, bounded ascending dispatch, callback invocation order,
preemption-count repair, context and flag restoration, restart and wake
policy, daemon handoff, and injected-failure rollback. C retains the fixed
action and pending storage, architecture and context primitives, callback
ABI, accounting and trace events, hotplug registration, complete fallback,
C-only, and PREEMPT_RT implementations.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Action table, per-CPU pending bitmap, timer bitmap, and public
       ``struct softirq_action`` layout
     - C ``kernel/softirq.c``, architecture per-CPU storage, and projections in
       ``include/linux/softirq-action-state-rust.h``
     - The fixed vector table and per-CPU bitmaps cross architecture IRQ
       entry, hardirq, softirq, daemon threads, and external callback ABIs.
       Rust owns every selected state transition but projects and updates
       those retained fields through narrow helpers.
     - registration, raise coalescing, ascending dispatch, restart, SMP4
       isolated workers, layout probes, object audits, and strict frames.
   * - Local IRQ, interrupt context, own-stack, softirq context, lockdep,
       accounting, task flags, and preemption-count primitives
     - C interrupt, context, lockdep, accounting, and architecture helpers in
       ``kernel/softirq.c`` and architecture headers
     - These primitives encode architecture stack switching, IRQ and BH
       state, lockdep transitions, and borrowed task context. Rust owns their
       pairing, ordering, mismatch detection, restoration, and final cleanup.
     - do/invoke, PF_MEMALLOC, context and lockdep restoration, preempt repair,
       direct dispatch, startup, KASAN Native, KCSAN, RT lockdep, and
       disassembly.
   * - Frozen callback ABI, statistics, tracepoints, diagnostics, scheduler,
       time-bound, and RCU primitives
     - C callback tables and retained kstat, trace, diagnostic, jiffies,
       time-before, need-resched, and RCU helpers
     - Timer, RCU, network, block, scheduler, hrtimer, and tasklet callbacks
       retain their existing signature and lifetime. Accounting, tracing,
       diagnostics, scheduler observation, wrapping time comparison, and RCU
       reporting remain named cross-subsystem APIs; Rust owns when they run.
     - callback identity and order, re-raised bits, bounded restart,
       time/need-resched exits, trace and preempt stages, adjacent suites,
       KCSAN, and direct-entry disassembly.
   * - smpboot and CPU-hotplug registration, tasklet initialization, forced
       timer handoff, daemon slots, wake, and FIFO policy
     - C ``softirq_vec``, tasklet queue initialization, smp-hotplug tables,
       ksoftirqd and ktimerd slots, wake, wake-up, FIFO setup, and hotplug
       takeover code
     - Thread creation, teardown, CPU hotplug, frozen tasklet action
       selection, wake-up of live tasks, and scheduling policy are retained
       lifecycle boundaries. Their callback tables point directly to Rust
       decision, run, setup, and initialization entries.
     - daemon state, production daemon observation, timer transfer,
       forced-thread selector behavior, tasklet lifecycle, IRQ-work, startup
       SMP1/SMP4, and object/relocation audits.
   * - Architecture ``__do_softirq()`` stack entry and section contract
     - C architecture own-stack switch and callers; Rust direct stack-entry
       body in ``.softirqentry.text``
     - The architecture helper owns the physical stack switch and calling
       ABI, while Rust owns the complete callback transaction. The helper
       calls the published direct Rust symbol and contains no dispatch
       duplicate.
     - direct do/invoke cases, x86 disassembly relocation to
       ``__do_softirq``, section audit, KASAN Native, KCSAN, startup, and
       external-module ABI.
   * - Complete inverse non-RT implementation and C-only path
     - Guarded original C bodies in ``kernel/softirq.c``
     - Disabling the package or Rust must retain the complete original
       registration, raise, bounded dispatch, architecture entry, and daemon
       behavior. Named ``static noinline`` bodies prevent optimization from
       hiding retained ownership.
     - Fallback, KASAN Fallback, C-only, Fallback-test, KASAN-test, and
       C-only-test builds and behavior cases, object ownership, 47-helper
       absence, disassembly, and negative gates.
   * - PREEMPT_RT local-lock, preemptible-BH, softirq-flush, and daemon
       implementation
     - Original RT branches in ``kernel/softirq.c``
     - PREEMPT_RT changes IRQ, BH, locking, flush, and thread semantics and is
       a complete configuration boundary rather than a fallback adapter.
       The non-RT package and focused test option resolve off, so C retains
       the complete real-time path with no selected Rust definition.
     - RT build with lockdep, RT six-suite adjacent matrix at SMP1/SMP4,
       startup, object/helper absence, no RT C tail-call, and independent
       RT warnings evidence.
   * - KUnit fixtures, failure injection, stage observation, and controls
     - Task-owned C fixture in ``lib/tests/test_softirq_action_state.c`` and
       eight Native-only Rust controls
     - Fault points, fake action/pending state, stage counts, and four-worker
       isolation must not enter Production, Fallback without tests, C-only,
       RT, or non-test objects. Shared inverse behavior uses only public
       non-RT entries and restores all per-CPU state.
     - ten Native cases, exact selectors, three failure points, rollback
       retry, SMP1/SMP4, Fallback/C-only/KASAN inverse cases, control
       presence, and export leakage gates.
   * - Export metadata and external-module ABI
     - Existing retained IRQ-core ordinary/GPL exports and unexported
       selected entries in Rust/C object metadata
     - All 15 selected entries, 47 helpers, and eight controls are unexported.
       The retained ordinary ``_local_interrupt_save_state()`` and GPL-only
       ``irq_work_sync()`` APIs stay linkable under their established classes
       independently of the direct Rust state.
     - GPL and proprietary external-module probes across Native, Fallback,
       C-only, and Production; public layout compilation; symvers, runtime
       metadata, wrong-export gate, and link failure evidence.

Risk: A layout or projection mismatch can corrupt a per-CPU pending bitmap,
select the wrong callback, or break architecture stack entry. A transition
defect can drop or duplicate publish work, invoke callbacks in the wrong
order or context, lose PF_MEMALLOC, skip accounting or lockdep transitions,
repair an unrelated preemption count, mishandle bounded restarts, wake the
wrong daemon, or retain partial state after rollback. A configuration or
ownership defect can choose C over direct Rust through an adapter, expose a
helper or control, mix RT state into non-RT Rust, lose a complete fallback
body, or make Native and inverse behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
field, callback ABI, stack-switch contract, context primitive, accounting
transition, registration policy, RT rule, or export metadata without changing
storage ownership, IRQ/preempt semantics, callback lifetime and order, restart
and wake behavior, rollback result, or export class. The package exits only
when direct roles contain all 15 Rust bodies and exactly 47 justified helpers,
inverse roles retain the complete C implementation with no helper or Rust
definition leakage, RT retains its independent C path, and all eight formal
builds, focused and inverse matrices, exact selectors, adjacent suites,
startup, strict frames, ownership, disassembly, external-module ABI, seven
negative gates, lint, documentation, and package checks pass.

Native timecounter state
------------------------

:doc:`native-wave8-timecounter-state` directly defines
``timecounter_init()``, ``timecounter_read()``, and
``timecounter_read_delta()`` in Rust. Rust owns callback order, wrapped
cycle-delta calculation, mask selection, fractional carry, state publication,
nanosecond accumulation, and rollback at injected failure points. C retains
public layouts, the callback ABI, field projections, inline observation and
adjustment APIs, export metadata, and complete Fallback and C-only bodies.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct cyclecounter`` and ``struct timecounter`` layouts and fields
     - ``include/linux/timecounter.h`` and projection helpers in
       ``kernel/time/timecounter.c``
     - Both structures cross drivers, timekeeping users, and external modules.
       Their field offsets, callback pointer, and wrapping widths are public
       C ABI. Rust owns every state decision over those fields and projects
       them only through narrow helpers.
     - layout and generic-API ABI probes, object audit, strict frames,
       disassembly, and direct/fallback parity cases.
   * - Hardware cycle-counter read callback and callback ABI
     - ``struct cyclecounter::read`` invoked through a retained C helper
     - The callback reaches clocksource, PTP, CAN, and companion drivers. The
       callback pointer and its result belong to the driver; Rust owns when
       the callback runs during initialization and each read transaction and
       how that result advances or rolls back timecounter state.
     - callback counts, monotonic reads, failure recovery, SMP4 worker
       sequences, KASAN, KCSAN, PREEMPT_RT lockdep, and disassembly.
   * - Cycle mask, multiplier, shift, and wrapping arithmetic contract
     - C field projections plus Rust fixed-width arithmetic
     - The numeric fields are public user-supplied layout data. Rust owns
       unsigned wrapped subtraction, scaled addition, shift, fractional mask,
       publication, and result ordering.
     - forward wrap, full-width mask, high shift, carry-boundary,
       C/Rust inline-parity, KASAN Native, KCSAN, and RT cases.
   * - Public inline conversion and adjustment APIs
     - ``cyclecounter_cyc2ns()``, ``cc_cyc2ns_backwards()``,
       ``timecounter_cyc2time()``, and ``timecounter_adjtime()`` in
       ``include/linux/timecounter.h``
     - External modules compile these header-only functions directly. Moving
       them would change the public ABI. Rust state must stay observation- and
       publication-compatible with their defined contracts, while callers
       retain ownership of adjustment.
     - both-license layout/inline compilation, C/Rust parity cases,
       no-hidden-lock SMP4 run, and external-module ABI probes.
   * - GPL-only export metadata
     - Existing ``EXPORT_SYMBOL_GPL(timecounter_init)`` and
       ``EXPORT_SYMBOL_GPL(timecounter_read)`` sites in
       ``kernel/time/timecounter.c``
     - Export class is external-module ABI and must remain GPL-only even when
       Rust directly defines the bodies. Export metadata stays in C so it is
       independent of automatic Rust export generation.
     - GPL/proprietary probes, symvers and metadata inspection, object
       disassembly, and wrong-export negative gate.
   * - Complete inverse C implementation, C-only build, and internal entry
     - Guarded original bodies in ``kernel/time/timecounter.c``
     - Disabling the package or Rust must build and run the complete original
       state machine independently. The internal C read transaction remains a
       distinct noinline body so all named entries survive optimization.
     - Fallback/C-only/test builds, equal entry ownership and nonempty
       disassembly, focused cases, helper/adapter audit, and internal-entry
       negative gates.
   * - KUnit fixture, three failure injections, and observation seams
     - C fixture and callback wrappers in
       ``kernel/time/timecounter.c``; Native-only Rust atomics and snapshots
       in ``rust/kernel/timecounter_state.rs``
     - Fault ordering, complete snapshot recovery, and stage counts must not
       enter Production, Fallback without tests, C-only without tests, or
       non-test roles. The four-worker case uses only a task-owned fixture and
       the caller-owned raw spinlock.
     - six focused cases, seven exact selectors, SMP1/SMP4 roles, test-object
       presence audit, symbol leakage checks, and KASAN/KCSAN/RT runs.

Risk: A field, callback, or publication defect can observe an uninitialized
cycle, publish a partial fraction before its anchor, lose a carry across
reads, apply the wrong mask or shift, or let concurrent callers overwrite
another caller's state. A rollback defect can leave a failed initialization or
read partly visible. An ABI or export defect can change the public inline
observation contract, expose the internal entry or helper, change either
GPL-only class, or let direct Rust and Fallback behavior diverge.

Exit condition: Remove a retained row only when Rust can own its named layout,
field, callback ABI, cycle math, inline observation contract, lock rule, or
export metadata without changing public layout, callback and pointer
lifetime, serialization ownership, arithmetic result, publication order,
rollback result, or export class. The package exits only when Native, KASAN
Native, KCSAN, PREEMPT_RT with RT lockdep, Production, and adjacent Rust
objects directly define all three entries; their C objects retain exactly 14
narrow helpers and no selected body; complete original Fallback and C-only
implementations remain; and all build, focused, failure, concurrency,
adjacent, startup, strict-frame, object, disassembly, external-module ABI,
seven negative-gate, lint, documentation, and package gates pass.

Native anonymous-VMA lifecycle state
------------------------------------

:doc:`native-wave8-anon-vma-state` directly defines
``find_mergeable_anon_vma()``, ``__anon_vma_prepare()``, ``anon_vma_clone()``,
``anon_vma_fork()``, and ``unlink_anon_vmas()`` in Rust. Rust owns neighbour
preference and reuse, construction and publication, reverse tree insertion,
fork root pin and counts, partial-clone cleanup, and the two-phase unlink and
release order. C retains the shared layout, storage, slab/RCU, lock, map,
predicate, tree, reader, diagnostic, inverse, and export boundaries.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``anon_vma``, ``anon_vma_chain``, VMA active pointer and chain list,
       mm map state, rwsem, and page-table lock layouts
     - C ``include/linux/rmap.h``, ``include/linux/mm_types.h``, VMA state in
       ``mm/rmap.c``/``mm/vma.c``, and narrow projections in
       ``include/linux/anon-vma-state-rust.h``
     - These layouts cross anonymous fault, rmap walkers, migration, exit,
       external VMA users, optional debug fields, and architecture page-table
       locking. Rust owns state values and update ordering but never copies or
       replaces their storage.
     - object audits, shared-layout ABI compilation, strict frames, KASAN
       Native, KCSAN, PREEMPT_RT lockdep, and linked disassembly.
   * - Permanent anon_vma and chain slab caches, constructor, type-safe RCU
       free primitive, atomic reference observation, and the shared
       ``__put_anon_vma()`` path for unrelated callers
     - C ``anon_vma_init()``, ``anon_vma_ctor()``, raw helpers in
       ``mm/rmap.c``, ``put_anon_vma()``/``__put_anon_vma()``, and
       ``folio_lock_anon_vma_read()``
     - Slab allocation flags, RCU reuse, root rwsem synchronization, and
       unrelated callers' nested root release are shared with rmap readers
       outside this package. Rust chooses allocation, initialization, partial
       release, the exact zero transition, and the selected final object-then
       root release order. C retains only the RCU-safe free primitive.
     - prepare/fork/link failure recovery, final root-reference restoration,
       RCU reader adjacent runs, KASAN Native, object relocation, and
       disassembly.
   * - mmap lock, selected root rwsem, page-table spinlock, and system-wide
       ``mm_take_all_locks()`` protection of the cached rb-root low bit
     - C lock inline operations and helpers in ``mm/rmap.c``, callers in
       ``mm/vma.c``/``mm/memory.c``, and the existing system-wide all-locks
       mechanism
     - These locks carry established nesting, lockdep, IRQ, and reverse-map
       walker guarantees. Rust owns only the exact acquire, publication,
       inverse release, and clear-before-unlock points.
     - stage order, four-worker SMP4, failure rollback, PREEMPT_RT with
       lockdep, KCSAN, linked call graph, and strict frames.
   * - VMA maple-tree neighbour query and no-side-effect flag, memory-policy,
       file, adjacency, and page-offset predicates
     - Existing maple iterator and VMA fields accessed through seven narrow
       helpers in ``mm/vma.c`` and the two map-neighbour helpers
     - The map layout, VMA policy and flag representation, huge-page offset
       encoding, and file identity belong to the generic VMA subsystem. Rust
       owns next-before-previous selection, predicate short-circuit, and
       singular-chain reuse acceptance.
     - reuse, incompatible-offset, adjacency order, VMA modify/duplicate
       adjacent suites, PREEMPT_RT, object ownership, and disassembly.
   * - Existing anonymous interval-tree insert/remove implementation and
       shared folio/rmap readers
     - C ``mm/interval_tree.c`` primitives called directly from Rust,
       ``anon_rmap_tree_*`` declarations in ``include/linux/mm.h``, and the
       retained rmap reader paths
     - The interval bounds use VMA anonymous page offsets and interact with
       rmap walkers under the root read lock. Rust owns the reverse insertion
       and removal points, empty-tree observation, and retained-chain cleanup
       order; the tree algorithm and readers remain C state machines.
     - clone/fork tree visibility, multi-chain unlink, rmap and anonymous
       fault adjacent suites, KASAN/KCSAN/RT, and linked disassembly.
   * - Complete original C fallback, independent C-only build, and ``MMU=n``
       absence path
     - Guarded original bodies and private helpers in ``mm/rmap.c`` and
       ``mm/vma.c``; original inline ``anon_vma_prepare()`` and no-MMU
       compatibility definitions
     - Disabling the package must execute the unchanged five entries and
       private construction/reuse/rollback helpers. C-only must compile
       without Rust. With ``MMU=n`` no package entry, helper, or control may
       survive. The inline fast path continues to select the slow owner
       directly and is not a tail-call adapter.
     - Fallback, C-only, KASAN fallback, Fallback-test, C-only-test,
       KASAN-test, direct Rust definition absence, Fallback Rust leakage,
       complete C body, helper prefix/count, and malformed-record gates.
   * - Focused KUnit setup, exact VMA-scoped failure injection, ordered stage
       observation, and Native-only controls
     - KUnit-only bridge and snapshots in ``mm/rmap.c`` and
       ``lib/tests/test_anon_vma_state.c``; six Native controls and atomics in
       ``rust/kernel/anon_vma_state.rs``
     - The bridge creates and observes real mm/VMA objects and calls the
       selected entries directly; it never replaces an entry. One-shot
       failures match the exact registered VMA pointer and cover prepare chain
       and object, clone first/second chain, and fork object and chain
       allocation. Counters and controls exist only in Native focused builds.
     - four public and two Native cases, six failures with clean retry,
       stage order, SMP1/SMP4, four workers, inverse public cases, control
       presence/leakage, and negative gates.
   * - Unchanged unexported package symbols and shared external-module ABI
     - Existing unexported declarations in ``mm/internal.h``/``mm/vma.h``;
       unexported metadata for five Rust entries, 46 helpers, six Native
       controls, and nine KUnit-only controls; existing C mm export metadata
       unchanged
     - None of the selected entries or package seams previously formed an
       external-module export. Their visibility and every shared
       ``anon_vma``/VMA/``mm_struct`` ABI must stay unchanged while Rust
       replaces only the internal bodies.
     - Native, Fallback, C-only, and Production symbol classification;
       GPL/proprietary external-module probes; shared layout compilation;
       symvers/runtime metadata; strict package record; and wrong-export gate.

Validation accepts all 13 zero-diagnostic roles and 109 archived role artifacts.
The focused suite records 14 starts, 72 selected cases, 65 effective passes,
seven expected SMP1 skips, and no failures; exact selectors accept 43 starts
covering all 72 selected instances; adjacent roles accept 62 starts; and all
eight formal roles accept SMP1/SMP4 startup-only frames with only the expected
missing-root panic. Ownership and disassembly cover 13 roles with no errors;
the helper/adapter audit finds 46 retained helpers, a net increase of 46, and
no Production adapter; strict frames restore 44 objects byte-identically; all
64 GPL/proprietary module probes pass; the complete original C bodies remain
byte-identical to the accepted baseline; and seven negative gates reject
wrong export, helper count and prefix, missing Fallback C, missing direct
definition, Fallback Rust leakage, and malformed record.

Risk: A layout or projection defect can corrupt a root rwsem, reference count,
child count, active count, chain link, interval-tree node, or VMA pointer. A
misordered release/acquire pair, wrong-root lock, or pre-initialization
publication can expose an incomplete or freed object to an rmap reader.
Reverse clone insertion, root pinning, clear-before-unlock, and outside-lock
release protect descendant readers and the root-rwsem lifetime; changing any
one can deadlock, prematurely free, or hide a live tree node.

A wrong map query, compatibility predicate, or singular-chain check can attach
an incompatible hierarchy or reuse an object with active descendants. A
prepare, clone, or fork rollback defect can leave a partial VMA chain, leak or
double-release an object, increment a parent count without a visible node, or
publish the VMA before its root reference is pinned. An unscoped failure seam
can be consumed by unrelated traffic, while a Fallback or metadata defect can
omit complete C bodies, leak Rust into C-only, expose a helper or focused
control, change the inline fast-path contract, or alter external-module ABI.

Exit condition: Remove a retained row only when Rust can own its named layout,
slab/RCU operation, atomic reference or count, root/page-table lock, list or
tree primitive, maple neighbor query, VMA compatibility predicate, diagnostic,
reader contract, configuration path, focused seam, or export metadata without
changing VMA lifetime, root pinning, release pairing, lock order, rollback,
tree visibility, rmap reader behavior, configuration isolation, or
external-module ABI. The package exits only when all five production entries
are direct Rust definitions, C retains exactly 46 justified helpers with the
declared prefix, complete Fallback/C-only and no-MMU paths remain, and every
required build, focused, failure, concurrency, adjacent, startup,
strict-frame, ownership, disassembly, external-module ABI, negative-gate,
lint, documentation, and package check passes.
