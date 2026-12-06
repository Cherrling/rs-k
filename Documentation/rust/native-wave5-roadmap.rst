.. SPDX-License-Identifier: GPL-2.0

Wave 5 native Rust migration roadmap
====================================

Purpose
-------

Wave 5 closes shared-state and second-layer entry boundaries left by the first
four migration waves. It does not repeat production entries already defined
directly in Rust.

The baseline is commit ``da37dc518535144d3533231bd1beca8b874f7872``. Each
package adds an inline entry, state accessor, callback boundary, or remaining
out-of-line decision to an existing native Rust ownership area.

The wave contains 42 production packages in six stages. Every package must
show a real ownership increase. A package that only adds a wrapper, trait,
rename, or documentation does not pass.

Stage A: reference-bearing objects
----------------------------------

The first stage starts with counters and references because locks, work
queues, object pools, and cgroups consume their lifetime rules.

``refcount-fastpath-state``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-refcount-fastpath-state`.

  Direct entries: ``refcount_set()``, ``refcount_set_release()``, and
  ``refcount_read()``.

  Rust owns the basic state store, publication store, and observation path.
  C retains atomic primitives and the inline fallback.

``percpu-ref-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-percpu-ref-state-ownership`.

  Direct entries: ``percpu_ref_get_many()``, ``percpu_ref_get()``,
  ``percpu_ref_tryget_many()``, ``percpu_ref_tryget()``,
  ``percpu_ref_tryget_live_rcu()``, ``percpu_ref_tryget_live()``,
  ``percpu_ref_put_many()``, and ``percpu_ref_put()``.

  Rust owns per-CPU mode selection, live admission, zero-testing, and release
  callback selection. C retains RCU, per-CPU arithmetic, atomic, and
  preemption boundaries.

``lockref-kref-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-lockref-kref-state-ownership`.

  Direct entries: ``lockref_init()``, ``lockref_is_dead()``, and
  ``lockref_is_dead_or_zero()``.

  Rust owns packed-lockref construction, dead and zero classification,
  count transitions, live admission, and fallback selection. C retains
  architecture packed-word operations and lockdep initialization. The
  package also audits that every kref public entry remains Rust-defined.

``closure-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-closure-state-ownership`.

  Direct entries: ``closure_nr_remaining()``, ``closure_set_stopped()``,
  ``closure_get()``, ``closure_get_not_zero()``, ``closure_init()``,
  ``closure_init_stack()``, and ``closure_init_stack_release()``.

  Rust owns construction, initial count and release publication, parent
  acquisition, guard counting, stopped-state removal, conditional reference
  acquisition, and stack debug state. C retains atomics, layout clearing,
  debug registration, and diagnostics.

``task-work-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-task-work-state-ownership`.

  Direct entries: ``init_task_work()``, ``task_work_pending()``, and
  ``exit_task_work()``.

  Rust owns callback initialization, pending-state inspection, and exit-time
  dispatch. C retains task layout, PI locking, and notification primitives.

``object-pool-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-object-pool-state-ownership`.

  Direct entries: ``objpool_pop()`` and ``objpool_push()``. These entries
  complete Rust ownership of all six public native object-pool entries.

  Rust owns ring head and tail movement, sequence checks, reserved-slot
  publication, and queue traversal. C retains IRQ state, per-CPU identity,
  atomics, possible-CPU queries, diagnostics, and allocation.

``cgroup-css-lifecycle``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-cgroup-css-lifecycle`.

  Direct entries: ``css_get()``, ``css_get_many()``, ``css_tryget()``,
  ``css_tryget_online()``, ``css_put()``, and ``css_put_many()``.

  Rust owns ``CSS_NO_REF`` handling and reference dispatch. C retains CSS and
  per-CPU reference layouts, the reference primitives, and the complete
  inline fallback.

Stage A gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-04. Evidence:
:doc:`native-wave5-stage-a`.

All seven packages are complete. The final Native image passed all 57 Stage A
cases at SMP1 and SMP4, and the final five-configuration diagnostic matrix
passed 30 of 30 cases.

Stage B: locks, waits, and wakeup state
---------------------------------------

Stage B follows Stage A because all blocking primitives consume reference,
task-state, and wakeup ownership.

``mutex-owner-state``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-mutex-owner-state`.

  Direct entries: ``__mutex_init()``, ``mutex_destroy()``, and the mutex
  device-managed initialization decision.

  Rust owns construction order, lockdep selection, debug destruction,
  managed-device callback selection, and registration rollback. C retains
  layout primitives, lockdep map initialization, optimistic spinning, waiter
  lists, scheduler proxy execution, and RT representation.

``ww-mutex-state``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-ww-mutex-state`.

  Direct entries: ``ww_mutex_init()``, ``ww_mutex_destroy()``, and
  ``ww_mutex_is_locked()``.

  Rust owns base mutex initialization, class association, context reset,
  debug destruction, and status selection. C retains shared layouts,
  wound/wait ordering, waiter lists, lockdep, and scheduler primitives.

``rwsem-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-rwsem-state-ownership`.

  Direct entries: ``rwsem_is_locked()``, ``rwsem_assert_held_nolockdep()``,
  ``rwsem_assert_held_write_nolockdep()``, ``rwsem_assert_held()``,
  ``rwsem_assert_held_write()``, and ``rwsem_is_contended()``.

  Rust owns owner and count classification. C retains atomics, lockdep
  delivery, waiters, spinning, and scheduling.

``qrwlock-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-qrwlock-state-ownership`.

  Direct entries: ``queued_read_trylock()``, ``queued_write_trylock()``,
  ``queued_read_unlock()``, and ``queued_write_unlock()``.

  Rust owns count transitions and slow-path selection. C retains architecture
  atomics, interrupt detection, tracing, and preemption wrappers.

``semaphore-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-semaphore-state-ownership`.

  Direct entries: ``sema_init()`` and ``sem_last_holder()``.

  Rust owns count and holder construction. C retains raw locks, waiter
  storage, hung-task accounting, scheduling, and wake queues.

``completion-state-ownership``
  Status: ``complete`` on 2026-12-04. Evidence:
  :doc:`native-wave5-completion-state-ownership`.

  Direct entries: ``init_completion()``, ``reinit_completion()``,
  ``complete_acquire()``, and ``complete_release()``.

  Rust owns done-counter initialization, reuse, and completion ordering hook
  selection. C retains simple wait queues, locks, task state, scheduler
  timeouts, and the generic ordering primitives.

``waitqueue-swait-rcuwait-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-waitqueue-swait-rcuwait-state`.

  Direct entries: ``waitqueue_active()``, ``wq_has_single_sleeper()``,
  ``wq_has_sleeper()``, ``init_waitqueue_entry()``,
  ``__add_wait_queue()``, ``__add_wait_queue_entry_tail()``,
  ``swait_active()``, and ``swq_has_sleeper()``.

  Rust owns queue activity, single-entry classification,
  barrier-synchronized observation, default wait entry construction, and
  insertion selection. The package also audits that all five production
  ``rcuwait`` entries remain directly defined in Rust. C retains locks,
  lists, task references, callbacks, scheduler wakeups, and the original
  inline fallback.

Stage B gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-05. Evidence:
:doc:`native-wave5-stage-b`.

All seven packages are complete. The final ten-boot diagnostic matrix passed
750 Stage B cases with eight expected SMP1 qrwlock skips. Native SMP4 and the
final ``[mrscw]*`` integration run passed every selected suite.

Stage C: time, IRQ, and asynchronous delivery
---------------------------------------------

``timer-wheel-state-hotplug``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-timer-wheel-state-hotplug`.

  Direct entries: ``timer_pending()``, ``timer_init_key_on_stack()``,
  ``timer_destroy_on_stack()``, ``__round_jiffies_relative()``,
  ``round_jiffies()``, ``round_jiffies_relative()``,
  ``__round_jiffies_up_relative()``, ``round_jiffies_up()``, and
  ``round_jiffies_up_relative()``.

  Rust owns pending-state reads, stack timer debug lifetime order, and jiffy
  rounding policy. C retains timer bases, layout reads and initialization
  primitives, locks, debug objects, callbacks, CPU hotplug, and interrupts.

``hrtimer-clockevent-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-hrtimer-clockevent-state`.

  Direct entries: ``hrtimer_set_expires()``, ``hrtimer_set_expires_range()``,
  ``hrtimer_set_expires_range_ns()``, ``hrtimer_add_expires()``,
  ``hrtimer_add_expires_ns()``, ``hrtimer_get_expires()``,
  ``hrtimer_get_softexpires()``, ``hrtimer_expires_remaining()``, and
  ``hrtimer_is_queued()``.

  Rust owns expiry-field transitions and queries. C retains clock bases,
  raw locks, callback invocation, clock events, timekeeping, and hotplug.

``posix-itimer-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-posix-itimer-state`.

  Direct entries: ``clear_itimer()`` and ``it_real_fn()``.

  Rust owns POSIX and real interval timer teardown, callback container
  lookup, PID selection, expiry dispatch ordering, and the no-restart result.
  C retains task and signal layouts, locks, user copies, hrtimer operations,
  tracepoint machinery, and signal delivery.

``irq-work-delivery-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-irq-work-delivery-state`.

  Direct entries: ``irq_work_is_pending()``, ``irq_work_is_busy()``, and
  ``irq_work_is_hard()``.

  Rust owns independent PENDING, BUSY, and HARD state decoding and the
  ordinary-export compatibility class. C retains flags and layouts, atomic
  loads, per-CPU lists, IPI, IRQ entry, hotplug, callbacks, and RT worker
  plumbing.

``irq-descriptor-action-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-irq-descriptor-action-state`.

  Direct entries: ``irqd_is_enabled_on_suspend()``,
  ``irqd_is_wakeup_set()``, ``irqd_irq_disabled()``,
  ``irqd_irq_masked()``, ``irqd_irq_inprogress()``,
  ``irqd_is_wakeup_armed()``, ``irqd_is_forwarded_to_vcpu()``, and
  ``irqd_can_reserve()``.

  Rust owns descriptor state classification and the ordinary-export
  compatibility class. C retains descriptor and action layouts, state-word
  access, locks, callbacks, tracing, chip operations, and inline fallback.

``irq-resend-spurious-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-irq-resend-spurious-state`.

  Direct entries: ``irq_inject_interrupt()`` and ``noirqdebug_setup()``.

  Rust owns hardware-first injection ordering, NMI and activation admission,
  descriptor-lock release, resend invocation, and diagnostics configuration.
  C retains descriptor lookup, descriptor and bus locks, irqchip retrigger,
  tasklets, timers, parameter storage, and reporting.

``tasklet-softirq-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-tasklet-softirq-state`.

  Direct entries: ``tasklet_trylock()``, ``tasklet_schedule()``,
  ``tasklet_hi_schedule()``, ``tasklet_disable_nosync()``,
  ``tasklet_disable_in_atomic()``, ``tasklet_disable()``, and
  ``tasklet_enable()``.

  Rust owns SCHED and RUN admission, enable and disable transitions, count
  ordering, barrier selection, and wait selection. C retains the tasklet
  layout, atomic and bit primitives, wait operations, intrusive tasklet
  queues, softirq vectors, and interrupt boundaries.

Stage C gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-05. Evidence:
:doc:`native-wave5-stage-c`.

All seven packages are complete. The final ten-boot matrix executed 950
selected cases, passed 912, and skipped 38 expected topology or context
cases. The suite matrix covers timer wheel, timer queue, hrtimer, POSIX
itimer, IRQ work, IRQ descriptor and resend state, tasklet state, and signal
delivery.

Stage D: scheduler internals
----------------------------

``sched-rq-lock-preemption-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-sched-rq-lock-preemption-state`.

  Direct entries: ``task_cpu()``, ``set_task_cpu()``, ``task_is_runnable()``,
  ``task_curr()``, ``sched_task_on_rq()``, and ``idle_cpu()``.

  Rust owns task CPU and runnable-state classification, migration warning and
  callback order, migration accounting, current-task visibility, and the
  final idle decision. C retains task and runqueue layouts, raw locks,
  lockdep checks, RCU, CPU maps, scheduler classes, tracepoints, migration
  counters, task CPU storage, and the complete fallback.

``sched-wake-proxy-queue-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-sched-wake-proxy-queue-state`.

  Direct entries: ``set_tsk_need_resched()``, ``clear_tsk_need_resched()``,
  ``test_tsk_need_resched()``, ``set_need_resched_current()``,
  ``owner_on_cpu()``, and ``sched_proxy_exec()``.

  Rust owns trace selection and order, reschedule-flag transitions,
  current-task ordering, owner-on-CPU classification, and proxy visibility.
  C retains thread flags, tracepoints, atomics, interrupt and lockdep checks,
  task and CPU storage, vCPU queries, preemption control, proxy static keys,
  and the complete fallback.

``fair-entity-hierarchy-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-fair-entity-hierarchy-state`.

  Direct entries: ``avg_vruntime()``, ``update_zero_vruntime()``,
  ``entity_eligible()``, and ``update_entity_lag()``.

  Rust owns weighted-average admission, signed rounding, zero-point
  rollover, eligibility comparison, delayed lag preservation, lag clamping,
  and entity-vlag update decisions. C retains fair runqueue and entity
  storage, current-entity storage, EEVDF weight scaling, maximum-slice
  conversion, scheduler features, runqueue locks, and the complete
  fallback.

``rt-dl-runtime-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-rt-dl-runtime-state`.

  Direct entries: ``rt_prio()``, ``rt_or_dl_prio()``, ``rt_task()``,
  ``rt_or_dl_task()``, ``rt_or_dl_task_policy()``, ``dl_prio()``,
  ``dl_task()``, and ``dl_time_before()``.

  Rust owns priority-range membership, RT, RT-or-DL, and DL task
  classification, policy classification, and wrapping deadline order. C
  retains scheduler constants, task priority and policy storage, class
  tables, runqueues, timers, bandwidth state, RT-mutex state, and the
  complete fallback.

``cpupri-topology-mask-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-cpupri-topology-mask-state`.

  Direct entries: ``cpupri_init()`` and ``cpupri_cleanup()``.

  Rust owns priority-vector construction, possible-CPU map initialization,
  partial-allocation rollback, and teardown order. C retains cpumask
  allocation and primitives, atomic count resets, possible-CPU topology,
  scheduler locks, and the complete fallback.

``load-idle-balance-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-load-idle-balance-state`.

  Direct entries: ``get_avenrun()``, ``calc_load_fold_active()``,
  ``calc_global_load()``, and ``calc_global_load_tick()``.

  Rust owns load folding, sample-window decisions, global load transitions,
  NO_HZ catch-up arithmetic, and tick updates. C retains runqueue counters,
  global and NO_HZ storage, time reads, atomics, CPU topology, and the
  complete fallback.

``sched-hotplug-isolation-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-sched-hotplug-isolation-state`.

  Direct entries: ``sched_update_numa()``, ``sched_domains_numa_masks_set()``,
  ``sched_domains_numa_masks_clear()``, ``sched_numa_find_closest()``,
  ``sched_numa_find_nth_cpu()``, and ``sched_domains_free_llc_id()``.

  Rust owns first- and last-CPU refresh admission, NUMA mask visibility,
  closest-hop search, nth-CPU ordering, and LLC identifier release. C
  retains scheduler domains, cpumasks, locks, RCU, topology arrays,
  per-CPU LLC state, and topology rebuild.

Stage D gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-05. Evidence:
:doc:`native-wave5-stage-d`.

All seven packages are complete. The final sixteen-boot matrix executed
1,440 selected cases, passed 1,389, and skipped 51 expected topology,
multi-CPU, or context cases. The suite matrix covers scheduler runqueue and
wake state, fair, real-time, and deadline state, CPU-priority topology,
global load accounting, and NUMA hotplug isolation.

Stage E: memory management and VFS object state
-----------------------------------------------

``mm-lifetime-state-ownership``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-mm-lifetime-state-ownership`.

  Direct entries: ``mm_flags_test()``, ``mm_flags_test_and_set()``,
  ``mm_flags_test_and_clear()``, ``mm_flags_set()``, ``mm_flags_clear()``,
  and ``mm_flags_clear_all()``.

  Rust owns flag observation, atomic exchange, set and clear publication,
  complete bitmap clearing, and the complete-word size check. C retains the
  mm layout, private bitmap address, architecture bit operations, ordinary
  export metadata, and the complete inline fallback.

``vma-maple-tree-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-vma-maple-tree-state`.

  Direct entries: ``vma_init()``, ``vm_flags_init()``, ``vm_flags_reset()``,
  ``vma_flags_reset_once()``, ``vm_flags_set()``, ``vm_flags_clear()``,
  ``__vm_flags_mod()``, and ``vm_flags_mod()``.

  Rust owns VMA construction order, typed flag transitions, VMA write-lock
  admission, one-shot first-word publication, soft-dirty diagnostic order, and
  complete-word clearing. C retains VMA layout, maple-tree storage, list and
  lock primitives, page tables, callbacks, ordinary export metadata, and the
  complete inline fallback.

``buddy-zone-allocator-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-buddy-zone-allocator-state`.

  Direct entries: ``get_free_pages_noprof()``, ``get_zeroed_page_noprof()``,
  and ``free_pages_exact()``.

  Rust owns high-memory request filtering, zeroed-page policy,
  allocation-result conversion, page-size rounding, exact-release iteration
  order, and allocation rollback. C retains buddy, per-CPU lists, watermarks,
  reclaim, page layouts, address translation, export metadata, and the
  complete C fallback.

``folio-page-cache-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-folio-page-cache-state`.

  Direct entries: ``folio_mapping()``, ``folio_flush_mapping()``,
  ``folio_inode()``, ``mapping_large_folio_support()``,
  ``mapping_pmd_folio_support()``, and ``mapping_max_folio_size()``.

  Rust owns slab, swap-cache, tagged-mapping, host-inode, large-folio, and
  PMD-order classification. C retains folio, address-space, and swap layouts,
  page flags, order storage, diagnostics, architecture page geometry,
  ordinary export metadata, and the complete C fallback.

``reclaim-migration-writeback-state``
  Status: ``complete`` on 2026-12-05. Evidence:
  :doc:`native-wave5-reclaim-migration-writeback-state`.

  Direct entries: ``remove_mapping()``, ``check_move_unevictable_folios()``,
  ``folio_free_swap()``, and the internal
  ``rust_reclaim_migration_writeback_remove_mapping()`` shrinker entry.

  Rust owns mapping-lock selection, refcount freeze and rollback, dirty
  rollback, shadow creation, deletion and unlock order, callback dispatch,
  unevictable LRU rescue, swap-cache writeback and suspended-storage
  rejection, remaining-swap rejection, swap-cache deletion, and dirty
  publication. C retains folio, mapping, swap, LRU, refcount, xarray, and
  callback layouts, narrow lock and field helpers, accounting, GPL export
  metadata, and the complete C fallback.

``slab-object-layout-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-slab-object-layout-state`.

  Direct entries: ``slab_is_available()``, ``kmem_cache_free_bulk()``,
  ``kfree_nolock()``, and ``kfree_sensitive()``.

  Rust owns availability, sensitive clear and release, no-lock hook order and
  deferred release, sheaf and detached-freelist selection, remote and local
  bulk partition, batch slowpath fallback, and caller propagation. C retains
  layouts, page classification, sanitizers, memory cgroups, sheaves,
  detached-freelist construction, statistics, backend release primitives, and
  the complete C fallback.

``dentry-inode-lock-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-dentry-inode-lock-state`.

  Direct entries: ``d_inode()``, ``d_inode_rcu()``, ``d_is_negative()``,
  ``d_is_positive()``, ``inode_lock()``, ``inode_unlock()``,
  ``inode_trylock()``, and ``inode_is_locked()``.

  Rust owns dentry inode pointer selection, read-once RCU access, miss and
  positive classification, exclusive lock acquisition and release, trylock
  result propagation, and lock-held inspection. C retains dentry and inode
  layouts, read-once and RCU primitives, the inode `i_rwsem` implementation,
  the complete inline module fallback, and filesystem callbacks.

Stage E gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-06. Evidence:
:doc:`native-wave5-stage-e`.

All seven packages are complete. The final ten-boot matrix executed 526
selected cases, passed 486, and skipped 40 expected SMP1 concurrency cases.
The integrated boot covers address-space and VMA flags, buddy allocation,
folio page-cache classification, real reclaim swap release, slab object
release, and built-in dentry and inode-lock state.

Stage F: signals, block I/O, and networking
-------------------------------------------

``signal-queue-state-ownership``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-signal-queue-state-ownership`.

  Direct entries: ``sigaddset()``, ``sigdelset()``, ``sigismember()``,
  ``sigisemptyset()``, ``sigemptyset()``, ``sigfillset()``,
  ``init_sigpending()``, and ``valid_signal()``.

  Rust owns signal-bit selection, set and clear decisions, set construction,
  empty classification, pending initialization order, the valid signal-range
  boundary, and test-only failure recovery. C retains signal-set and pending
  layouts, architecture overrides, the intrusive list primitive, signal
  locks, queue storage, delivery, and the complete inline module fallback.

``signal-task-freezer-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-signal-task-freezer-state`.

  Direct entries: ``clear_notify_signal()``, ``__set_notify_signal()``,
  ``set_notify_signal()``, ``task_sigpending()``, ``signal_pending()``,
  ``__fatal_signal_pending()``, ``fatal_signal_pending()``, and
  ``signal_pending_state()``.

  Rust owns notify transitions, wake and kick decisions, pending filtering,
  SIGKILL classification, and wait-state decisions. C retains thread flags,
  task layout, locks, scheduler primitives, freezer entry, and the complete
  inline module fallback.

``fd-file-rcu-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-fd-file-rcu-state`.

  Direct entries: ``files_lookup_fd_raw()``, ``files_lookup_fd_locked()``,
  ``close_on_exec()``, ``fd_empty()``, ``BORROWED_FD()``, ``CLONED_FD()``,
  ``fdput()``, and ``fdput_pos()``.

  Rust owns descriptor lookup, nospec masking, release decisions, and
  position-unlock ordering. C retains fdtable, file layout, RCU, locks, file
  references, and the complete inline module fallback.

``bio-request-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-bio-request-state`.

  Direct entries: ``bio_flagged()``, ``bio_set_flag()``,
  ``bio_clear_flag()``, ``bio_has_data()``, ``bio_get()``,
  ``bio_list_add()``, ``bio_list_add_head()``, and ``bio_list_pop()``.

  Rust owns BIO flags, data classification, ordered reference acquisition,
  and list transitions. C retains BIO and request layouts, atomics, memory
  barriers, allocation, block queues, and driver callbacks.

``socket-transport-owner-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-socket-transport-owner-state`.

  Direct entries: ``sk_peek_offset()``, ``sk_peek_offset_bwd()``,
  ``sk_peek_offset_fwd()``, ``sock_owned_by_me()``,
  ``sock_not_owned_by_me()``, ``sock_owned_by_user()``,
  ``sock_owned_by_user_nocheck()``, and ``sock_release_ownership()``.

  Rust owns message-peek classification, offset transitions, socket
  ownership decisions, and release ordering. C retains sock and socket-lock
  layouts, field access, lockdep checks, diagnostics, locks, and the complete
  inline module fallback.

``tcp-option-congestion-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-tcp-option-congestion-state`.

  Direct entries: ``tcp_ecn_mode_any()``, ``tcp_ecn_mode_rfc3168()``,
  ``tcp_ecn_mode_accecn()``, ``tcp_ecn_disabled()``,
  ``tcp_ecn_mode_pending()``, ``tcp_bound_to_half_wnd()``,
  ``tcp_rto_max()``, and ``tcp_rto_min()``.

  Rust owns TCP option-mode, half-window, and timeout classification. C
  retains TCP socket layout, field and destination-metric access, timers,
  options, congestion callbacks, packet paths, and the complete inline module
  fallback.

``route-neighbour-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-route-neighbour-state`.

  Direct entries: ``rt_is_input_route()``, ``rt_is_output_route()``,
  ``neigh_key_eq32()``, ``neigh_key_eq128()``, ``neigh_confirm()``,
  ``neigh_release()``, ``neigh_clone()``, and ``neigh_event_send()``.

  Rust owns route-direction classification, neighbour key equality,
  confirmation publication, reference transitions, final-destruction
  selection, use updates, and event admission. C retains route and neighbour
  layouts, field access, refcounts and jiffies, event resolution and
  destruction, hash tables, locks, RCU, timers, output paths, and the complete
  inline module fallback.

Stage F gate
~~~~~~~~~~~~

Status: ``passed`` on 2026-12-06. Evidence:
:doc:`native-wave5-stage-f`.

All seven packages are complete. The final ten-boot matrix executed 342
selected cases, passed 307, and skipped 35 expected SMP1 concurrency cases.
The matrix covers signal and freezer state, file lookup, BIO requests, socket
ownership, TCP options and RTO, and route and neighbour state.

The final matrix runs without compiler warnings, KASAN reports, lockdep
complaints, RCU warnings, or unexpected panics. All 56 direct Rust entries are
unexported and absent from the fallback and C-only Rust objects.

The mandatory Wave 5 program now has 42 completed packages and six passing
stage gates. Optional expansion packages require the same package and gate
evidence.

Optional expansion
~~~~~~~~~~~~~~~~~~

``list-lru-memcg-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-list-lru-memcg-state`.

  Direct entries: ``list_lru_lock()``, ``list_lru_unlock()``,
  ``list_lru_lock_irq()``, ``list_lru_unlock_irq()``,
  ``list_lru_lock_irqsave()``, and ``list_lru_unlock_irqrestore()``.

  Rust owns memcg-index lookup, RCU lifetime, stale-slice rollback,
  skip-empty results, dying-memcg parent fallback, and lock-mode dispatch.
  C retains list_lru and memcg layouts, xarray and index access, RCU,
  spinlocks, parent lookup, diagnostics, and the complete fallback.

``vmalloc-area-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-vmalloc-area-state`.

  Direct entries: ``vm_area_map_pages()`` and ``vm_area_unmap_pages()``.

  Rust owns sparse-area flag rejection, state validation, total-page and
  range admission, error order, mapping failure recovery, and map or unmap
  dispatch. C retains layouts, page tables, protection, cache flushing, TLB
  maintenance, diagnostics, and the complete fallback.

``devres-resource-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-devres-resource-state`.

  Direct entries: ``devres_node_add()`` and ``devres_node_remove()``.

  Rust owns IRQ-save lock scope, empty-state admission, tail insertion,
  reverse identity lookup, exact unlinking, logging order, and the removal
  result. C retains device and node layouts, lock and list primitives,
  logging sinks, allocation, callbacks, groups, teardown, and the complete
  fallback.

``block-request-queue-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-block-request-queue-state`.

  Direct entries: ``blk_queue_start_drain()``, ``blk_queue_enter()``, and
  ``blk_queue_exit()``.

  Rust owns drain propagation, wake selection, wait-loop and error ordering,
  usage-reference rollback, lockdep publication, and reference release. C
  retains queue and per-CPU reference layouts, wait and freeze primitives, PM
  and lockdep state, BIO fallback, and dispatch.

``ipv6-transport-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-ipv6-transport-state`.

  Direct entries: ``inet6_add_protocol()``, ``inet6_del_protocol()``,
  ``inet6_add_offload()``, and ``inet6_del_offload()``.

  Rust owns duplicate detection, owner-checked removal, failure rollback, and
  read-copy-update quiescence ordering. C retains dispatcher arrays, protocol
  and offload layouts, compare-exchange, network quiescence, and dispatch.

``netfilter-hook-state``
  Status: ``complete`` on 2026-12-06. Evidence:
  :doc:`native-wave5-netfilter-hook-state`.

  Direct entries: ``nf_register_net_hook()``,
  ``nf_unregister_net_hook()``, ``nf_register_net_hooks()``, and
  ``nf_unregister_net_hooks()``.

  Rust owns per-protocol dispatch, INET dual-family registration and rollback,
  batch ordering, partial-batch rollback, and removal order. C retains hook
  arrays, storage, sorting, mutex protection, RCU publication and reclaim,
  accounting, queue-drop notification, and per-protocol registration
  primitives.

Completion gate
---------------

Each package must:

* Record the exact entry set, C fallback, Rust module, and retained boundary
  before production code changes.
* Define the selected entries directly in Rust.
* Remove the native C definition while preserving the complete C fallback.
* Cover normal, failure, rollback, and SMP4 concurrent behavior.
* Run Native, Fallback, C-only, KASAN, and PREEMPT_RT with lockdep on SMP1 and
  SMP4.
* Check symbols, export classes, external module ABI, disassembly, and helper
  or adapter deltas.
* Update the roadmap, coverage ledger, package document, and MAINTAINERS.
* Pass rustfmt, Clippy, Rustdoc, focused Sphinx, W=1, strict checkpatch, and
  ``git diff --check``.
* Merge by fast-forward to ``master`` and ``rs`` and push all three refs
  atomically.

A stage gate remains closed until all seven packages pass. A failed gate
blocks the next stage.
