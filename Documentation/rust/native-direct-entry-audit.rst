.. SPDX-License-Identifier: GPL-2.0

Native Rust direct-entry audit
==============================

Purpose
-------

This page records the helper and public ABI boundary used by the VFS-centered
native Rust migration wave described in :doc:`native-port-roadmap`.

The audit has two goals. First, keep C primitives that are necessary to
express safe Rust operations. Second, identify temporary C ABI adapters that
must not be counted as production Rust ownership.

Baseline
--------

The initial audit used commit
``5d5c5c4fa34ed9be5e6e6ba6ef2595084da6d96a``.

At that commit:

* ``rust/helpers`` contained 88 C files.
* 84 helper files contained ``rust_helper_*`` symbols.
* 729 unique literal ``rust_helper_*`` spellings were present.
* The helper files contained 740 ``__rust_helper`` marker occurrences.
* ``include/linux`` contained 93 ``*-rust*.h`` boundary headers.

The literal helper count includes macro-generated fragments. It is an
inventory baseline, not a count of linked function symbols.

The four helper source files without a ``rust_helper_*`` name are
``build_assert.c``, ``helpers.c``, ``list_lru.c``, and ``lockref.c``. They
provide assertions, shared helpers, or macro-backed operations.

Audit method
------------

The helper inventory counts C sources below ``rust/helpers`` recursively.
This includes ``rust/helpers/net/genetlink.c``.

The public adapter scan excludes tests and tools. It searches production C and
header files for calls to ``rust_*`` while excluding ``rust_helper_*``:

.. code-block:: console

   rg --pcre2 \
     '(?<![A-Za-z0-9_])rust_(?!helper_)[A-Za-z0-9_]+\s*\(' \
     --glob '*.[ch]' --glob '!rust/**' \
     --glob '!**/tests/**' --glob '!tools/**'

The search produces adapter candidates. A candidate is a public ABI adapter
only after source review confirms these conditions:

* The caller defines or preserves a public production entry.
* The caller forwards the entry or its state-transition policy to Rust.
* The caller does not own the final lifecycle or error decision.

The review also checks for the inverse case. A Rust-defined public entry can
call a C helper that later calls another Rust decision helper. That C
round-trip does not make the public entry a C adapter when Rust still defines
the public symbol.

Helper inventory by ownership area
----------------------------------

All 88 helper sources are covered by the following ownership areas. The
classification is a baseline for the next package. Each package must review
every helper that it newly uses and record any per-function exception.

.. list-table::
   :widths: 24 61 15
   :header-rows: 1

   * - Area
     - Files
     - Default class
   * - CPU and ABI primitives
     - ``atomic.c``, ``atomic_ext.c``, ``barrier.c``, ``bitops.c``,
       ``bitmap.c``, ``build_assert.c``, ``build_bug.c``, ``bug.c``,
       ``err.c``, ``interrupt.c``, ``io.c``, ``jump_label.c``,
       ``processor.c``, ``string.c``, ``sync.c``, and ``uaccess.c``.
     - ``primitive``
   * - Locking and scheduling primitives
     - ``completion.c``, ``cpu.c``, ``cpumask.c``, ``list.c``,
       ``lockref.c``, ``mutex.c``, ``poll.c``, ``rbtree.c``, ``rcu.c``,
       ``rcuwait.c``, ``refcount.c``, ``spinlock.c``, ``srcu.c``,
       ``time.c``, ``wait.c``, and ``workqueue.c``.
     - Mixed ``primitive`` and ``layout-access``
   * - Task, PID, security, and signal
     - ``complete_signal.c``, ``cred.c``, ``itimer.c``, ``pid.c``,
       ``pid_allocation.c``, ``pid_association.c``,
       ``pid_namespace.c``, ``pid_number.c``, ``prepare_signal.c``,
       ``security.c``, ``send_signal.c``, ``signal.c``,
       ``signal_dequeue.c``, ``signal_exit.c``,
       ``signal_pending_recalc.c``, ``signal_retarget.c``,
       ``signal_wake_state.c``, ``task.c``, ``task_exit_notify.c``,
       ``task_group_exit_sync.c``, and ``task_release.c``.
     - Mixed ``primitive`` and ``layout-access``
   * - Memory and I/O primitives
     - ``list_lru.c``, ``mm.c``, ``page.c``, ``scatterlist.c``,
       ``slab.c``, and ``vmalloc.c``.
     - Mixed ``primitive`` and ``layout-access``
   * - Shared data structures
     - ``genradix.c``, ``klist.c``, ``maple_tree.c``, and
       ``xarray.c``.
     - ``layout-access``
   * - VFS and networking
     - ``fs.c`` and ``net/genetlink.c``.
     - ``primitive``
   * - Device and driver ABI
     - ``auxiliary.c``, ``blk.c``, ``clk.c``, ``cpufreq.c``,
       ``device.c``, ``dma-resv.c``, ``dma.c``, ``drm.c``,
       ``drm_gpuvm.c``, ``fwctl.c``, ``gpu.c``, ``irq.c``, ``of.c``,
       ``pci.c``, ``platform.c``, ``property.c``, ``pwm.c``,
       ``regulator.c``, ``serdev.c``, and ``usb.c``.
     - ``primitive``
   * - Consumer-specific bridges
     - ``binder.c``.
     - ``primitive``
   * - KUnit support
     - ``kunit.c``.
     - ``test-only``
   * - Shared macro definitions
     - ``helpers.c``.
     - ``primitive``

``primitive`` means the helper implements a compiler, architecture, locking,
allocation, callback, or ABI contract. ``layout-access`` means the helper
exposes a shared data-structure representation. ``test-only`` means the
helper is not part of a production state machine.

The baseline classification does not grant permanent retention. A helper that
reads or writes a shared object only because Rust lacks a safe representation
is ``temporary-access``. It becomes eligible for removal when the owning Rust
type provides the same layout and access checks.

Candidate call-site audit
-------------------------

The production scan found 144 ``rust_*`` call sites in 16 C files after
excluding helpers, tests, tools, and unrelated identifier substrings. Source
review gives these dispositions:

.. list-table::
   :widths: 40 8 52
   :header-rows: 1

   * - C file
     - Sites
     - Disposition
   * - ``lib/xarray.c``
     - 28
     - Wave 7 closes 24 selected public ABI adapters with direct Rust entries.
       Retained primitives and disabled fallback adapters remain under their
       configuration boundaries.
   * - ``mm/vma.c``
     - 26
     - Mixed VMA public and internal ABI adapters.
   * - ``kernel/time/hrtimer.c``
     - 26
     - Mixed native decision helpers, tracepoint adapters, and fallback
       branches. The selected public entries are Rust-defined.
   * - ``lib/maple_tree.c``
     - 19
     - Wave 7 removed 14 public traversal, preallocation, store, erase, and
       cleanup adapters. Retained call sites cover lower-level strategy
       helpers and disabled fallback branches.
   * - ``mm/mremap.c``
     - 8
     - mremap entry and operation adapters.
   * - ``drivers/android/binder/rust_binderfs.c``
     - 11
     - Binder filesystem and device glue around the Rust Binder
       implementation. This is not an adapter for the VFS migration spine.
   * - ``kernel/locking/rwsem.c``
     - 11
     - Rust-owned public rwsem entries use C internal decision bridges.
       These are not public ABI adapters.
   * - ``kernel/locking/mutex.c``
     - 5
     - Rust-owned public mutex entries use C internal decision bridges.
       These are not public ABI adapters.
   * - ``mm/mprotect.c``
     - 2
     - Historical ``mprotect`` entry and fixup adapters. Wave 7 removed both.
       Rust now defines ``do_mprotect_pkey()`` and ``mprotect_fixup()``.
   * - ``mm/mmap.c``
     - 2
     - Historical ``brk`` and ``do_mmap()`` adapters. Wave 7 removed both.
       Rust now defines ``do_mmap()`` and the x86 ``brk`` syscall entries.
   * - ``lib/vsprintf.c``
     - 1
     - C caller uses a Rust formatting service.
   * - ``lib/kobject.c``
     - 1
     - C internal initialization step uses a Rust native policy helper.
   * - ``kernel/signal.c``
     - 1
     - C exit path uses the native retarget state machine.
   * - ``kernel/irq_work.c``
     - 1
     - C lazy execution path uses the native IRQ-work state machine.
   * - ``kernel/fork.c``
     - 1
     - Historical C finalization adapter used the native mm final state
       machine. Wave 7 now directly defines ``__mmput()`` in Rust.
   * - ``kernel/exit.c``
     - 1
     - ``do_exit()`` uses the native group-exit synchronization state
       machine.

The 16 files and 144 sites account for every production candidate returned by
the scan. A call site is not a promotion claim. It records whether the C side
defines a public adapter, performs a primitive call into Rust policy, or acts
as an intentional consumer bridge.

Public ABI adapter status
-------------------------

The following groups record remaining C public or internal ABI adapters and
completed closures. An open adapter is not counted as a direct native entry.

.. list-table::
   :widths: 19 46 35
   :header-rows: 1

   * - Area
     - Adapter boundary
     - Clear condition
   * - User mapping (closed)
     - Wave 7 closed ``brk`` and ``do_mmap()``. It removed the opaque
       ``rust_brk`` and ``rust_mmap_entry`` wrappers.
     - Rust defines ``do_mmap()``, ``__x64_sys_brk()``, and the optional IA32
       entry. C has no definition of these production entries. C keeps only
       helpers and syscall metadata descriptors.
   * - VMA region creation (closed)
     - Wave 7 removed the C ``mmap_region()`` wrapper and
       ``rust_mmap_region`` adapter. The nested operations remain in
       :doc:`mmap-region-create`, :doc:`mmap-region-setup`,
       :doc:`mmap-region-prepare`, :doc:`mmap-region-new-vma`,
       :doc:`mmap-region-file`, and :doc:`mmap-region-complete`.
     - Rust directly defines ``mmap_region()`` with the original ABI. C
       retains ten typed helpers and no public entry. The full C fallback
       remains under ``CONFIG_RUST_MMAP_REGION=n``.
   * - VMA modification (closed)
     - The operation adapters in :doc:`vma-copy`, :doc:`vma-expand`,
       :doc:`vma-split`, :doc:`vma-shrink`, :doc:`vma-modify`, and
       :doc:`vma-merge-commit`.
     - Wave 7 directly defines ``copy_vma()``, ``vma_expand()``,
       ``split_vma()``, ``__split_vma()``, ``vma_shrink()``, ``vma_modify()``,
       and ``commit_merge()`` in Rust. C has no selected entry or component
       adapter in Native builds and retains only narrow primitives. The
       component fallback wrappers and complete C implementations remain.
   * - mremap (closed)
     - The operation adapters in :doc:`move-page-tables`,
       :doc:`move-pgt-entry`, :doc:`mremap-batch`, :doc:`mremap-copy`,
       :doc:`mremap-entry`, :doc:`mremap-move`, :doc:`mremap-resize`, and
       :doc:`mremap-to`.
     - Wave 7 directly defines ``copy_vma_and_data()``, ``move_vma()``,
       ``move_page_tables()``, ``move_pgt_entry()``, ``mremap_to()``,
       ``mremap_at()``, ``remap_move()``, and ``do_mremap()`` in Rust. C has
       no selected entry or component adapter in Native builds and keeps two
       layout initializers plus narrow primitives. Component fallback
       wrappers and complete C implementations remain.
   * - mprotect (closed)
     - ``do_mprotect_pkey()`` and ``mprotect_fixup()``.
     - Wave 7 directly defines both entries in Rust. C has no selected entry
       in Native builds and retains two layout helpers plus narrow
       primitives. The original C wrappers and complete C implementations
       remain under ``CONFIG_RUST_MPROTECT_ENTRY_STATE=n`` and for C-only
       builds.
   * - mm finalization (closed)
     - ``__mmput()`` forwards to ``rust_mm_final()``.
     - Wave 7 directly defines ``__mmput()`` in Rust. Native and Production C
       objects have no selected entry and retain only narrow teardown helpers
       and the workqueue callback ABI. The C wrapper and ``rust_mm_final()``
       adapter remain under ``CONFIG_RUST_MM_TEARDOWN_STATE=n``. C-only builds
       retain the complete C implementation.
   * - Maple Tree traversal (closed)
     - ``mas_next*()``, ``mas_find*()``, ``mas_prev*()``,
       ``mas_preallocate()``, and store helpers.
     - Wave 7 directly defines fourteen selected entries in Rust. Native and
       Production C objects have no selected entry or same-named adapter and
       retain ten narrow helpers. Fallback and non-direct KASAN retain the C
       wrappers and Rust adapters. C-only retains complete implementations.
       The ``mt_*`` and ``mtree_*`` interfaces remain C composition callers
       for RCU, locking, allocation retry, and transaction policy.
   * - XArray (closed)
     - Load, store, mark, destroy, and free-node adapters documented in the
       native XArray pages.
     - Wave 7 directly defines ``xa_load()``, ``xas_load()``,
       ``xas_destroy()``, ``xas_nomem()``, ``xas_create_range()``,
       ``xas_store()``, the four mark entries, the four split entries,
       ``xas_pause()``, ``__xas_prev()``, ``__xas_next()``, the three search
       entries, ``xa_store_range()``, both order queries, and ``xa_destroy()``
       in Rust. Native and Production C objects have no selected entry and
       retain two narrow lock helpers. Fallback and non-direct KASAN retain
       C wrappers and lower-level Rust adapters. C-only retains complete
       implementations.
   * - Page-table range walks (closed)
     - ``walk_page_range*()``, ``walk_kernel_page_table_range*()``,
       ``walk_page_vma()``, and ``walk_page_mapping()``.
     - Wave 7 directly defines the nine selected entries in Rust. Native and
       Production C objects have no selected entry and retain 54 narrow
       layout, predicate, allocation, mapping, locking, and hugetlb helpers.
       Fallback and non-direct KASAN retain complete C implementations. C-only
       retains all nine complete implementations. The separate
       ``folio_walk_start()`` lifetime boundary remains in C.
   * - Page-table mappings (closed)
     - ``map_kernel_pages*()``, ``vm_insert_page*()``, ``vm_map_pages*()``,
       ``vmf_insert_pfn*()``, ``vmf_insert_page_mkwrite()``,
       ``vmf_insert_mixed*()``, and ``remap_pfn_range*()``.
     - Wave 7 directly defines the fourteen selected entries in Rust. Native
       and Production C objects have no selected entry and retain 94 narrow
       VMA, page, page-table, PTE, PFN, tracking, cache, and rollback helpers.
       Fallback and non-direct KASAN retain complete C implementations. C-only
       retains all fourteen complete implementations. The existing eleven
       exports and three unexported classes remain unchanged. Shared
       ``get_locked_pte()`` and ``pfnmap_track_ctx_release()`` primitives
       remain in C.
   * - GUP pin ownership (closed)
     - ``get_user_pages*()``, ``pin_user_pages*()``, and the selected
       ``unpin_user*()`` page and folio entries.
     - Wave 7 directly defines fourteen selected entries in Rust. Native and
       Production C objects have no selected entry and retain 52 narrow
       address, VMA, lock, page-table, fault, migration, fast-walk, page,
       folio, dirtying, and diagnostic helpers. Fallback and non-direct KASAN
       retain complete C implementations. C-only retains all fourteen
       complete implementations. Eleven normal exports and three GPL-only
       exports remain unchanged. The folio-array and memfd pin APIs remain
       outside this package boundary.
   * - Direct reclaim admission and scan (closed)
     - ``allow_direct_reclaim()``, ``throttle_direct_reclaim()``,
       ``shrink_node()``, ``shrink_zones()``, ``do_try_to_free_pages()``,
       ``flush_reclaim_state()``, ``snapshot_refaults()``, and
       ``try_to_free_pages()``.
     - Wave 7 directly defines the six selected production entries and both
       shared reclaim-state entries. Rust owns scan-control policy, cost
       folding and decay, traversal, retry, throttling, pressure, congestion,
       progress recovery, and result selection. Native and Production C
       objects have no selected entry and retain 105 narrow layout, counter,
       query, wait, callback, LRU, and reclaim primitives. Fallback and
       non-direct KASAN retain complete C implementations. C-only retains all
       six complete implementations. The six production entries and both
       shared entries remain unexported.
   * - Background reclaim state (closed)
     - ``wakeup_kswapd()``, ``kswapd_run()``, ``kswapd_stop()``,
       ``kswapd_clear_hopeless()``, ``kswapd_try_clear_hopeless()``, and
       ``kswapd_test_hopeless()``.
     - Wave 7 directly defines all six production entries. Rust owns the
       background worker, balance, priority, boost, aging, sleep, hopeless,
       and thread-lifecycle state. Native and Production C objects have no
       selected entry and retain 79 new narrow helpers plus the completed
       direct-reclaim boundary. Fallback, non-direct KASAN, and C-only retain
       complete C implementations. All six entries remain unexported.
   * - Compaction suitability and background scan (closed)
     - ``try_to_compact_pages()``, ``reset_isolation_suitable()``,
       ``compaction_suitable()``, ``compaction_defer_reset()``,
       ``compaction_zonelist_suitable()``, ``wakeup_kcompactd()``,
       ``kcompactd_run()``, and ``kcompactd_stop()``.
     - Wave 7 directly defines all eight production entries. Rust owns
       deferral, zone suitability, direct and background scan coordination,
       migration call order, rollback, proactive scoring, wakeup, and daemon
       lifecycle. Native and Production C objects have no selected entry and
       retain 139 narrow layout, query, watermark, cpuset, signal, migration,
       scheduler, wait, freezer, kthread, PSI, accounting, and tracing
       helpers. Fallback, non-direct KASAN, and C-only retain complete C
       implementations. All eight entries remain unexported.
   * - Memory-locking admission, drain, transition, and quota (closed)
     - ``can_do_mlock()``, ``mlock_drain_local()``,
       ``mlock_drain_remote()``, ``need_mlock_drain()``, ``mlock_folio()``,
       ``mlock_new_folio()``, ``munlock_folio()``, ``user_shm_lock()``, and
       ``user_shm_unlock()``.
     - Wave 7 directly defines all nine production entries. Rust owns limit and
       capability admission, drain decisions, pointer tags, batch order, folio
       classification and transitions, LRU and accounting publication, quota
       admission, rollback, and release. Native and Production C objects have
       no selected entry and retain 51 narrow layout, query, lock, batch, LRU,
       statistics, shared-memory, and ucount helpers. Fallback, non-direct
       KASAN, and C-only retain complete C implementations. ``can_do_mlock()``
       retains its ordinary export class and the other eight entries remain
       unexported. This package replaces the huge-page-split candidate because
       transparent huge pages depend on ``!PREEMPT_RT``.
   * - NUMA memory-policy lookup and rebind (closed)
     - ``get_task_policy()``, ``__get_vma_policy()``, ``get_vma_policy()``,
       ``mpol_rebind_task()``, ``mpol_rebind_mm()``,
       ``apply_policy_zone()``, ``mempolicy_in_oom_domain()``, and
       ``init_nodemask_of_mempolicy()``.
     - Wave 7 directly defines all eight production entries. Rust owns task
       and VMA policy lookup, fallback, interleave-index adjustment, policy
       and nodemask classification, rebind order, zone eligibility,
       OOM-domain intersection, and current-task nodemask recovery. Native
       and Production C objects have no selected entry and retain 37 narrow
       layout, query, lock, nodemask, callback, and invariant helpers.
       Fallback, non-direct KASAN, and C-only retain complete C
       implementations. ``get_task_policy()`` retains its module-restricted
       GPL export for ``kvm``; the other seven entries remain unexported.
   * - OOM victim selection, exclusion, lifecycle, and reaping (closed)
     - ``find_lock_task_mm()``, ``oom_badness()``, ``exit_oom_victim()``,
       ``oom_killer_enable()``, ``oom_killer_disable()``,
       ``register_oom_notifier()``, ``unregister_oom_notifier()``,
       ``out_of_memory()``, ``pagefault_out_of_memory()``,
       ``__x64_sys_process_mrelease()``, and ``__ia32_sys_process_mrelease()``.
     - Wave 7 directly defines all eleven production entries. Rust owns
       killer lifecycle, notifier ownership, constraint classification,
       badness, victim selection and exclusion, process termination order,
       reserve admission, group kills, page-fault cleanup, reaping, and
       process-mrelease recovery. Native and Production C objects have no
       selected entry and retain 129 narrow task, process, MM, VMA, lock,
       callback, query, timer, pidfd, and diagnostic helpers. Fallback,
       non-direct KASAN, and C-only retain complete C implementations.
       ``register_oom_notifier()`` and ``unregister_oom_notifier()`` retain
       their GPL exports; the other nine entries remain unexported.
   * - Tree RCU grace-period entry state (closed)
     - ``synchronize_rcu()``, ``get_completed_synchronize_rcu_full()``,
       ``get_state_synchronize_rcu()``,
       ``get_state_synchronize_rcu_full()``,
       ``start_poll_synchronize_rcu()``,
       ``start_poll_synchronize_rcu_full()``,
       ``poll_state_synchronize_rcu()``,
       ``poll_state_synchronize_rcu_full()``,
       ``cond_synchronize_rcu()``, ``cond_synchronize_rcu_full()``,
       ``synchronize_rcu_expedited()``,
       ``start_poll_synchronize_rcu_expedited()``,
       ``start_poll_synchronize_rcu_expedited_full()``,
       ``cond_synchronize_rcu_expedited()``, and
       ``cond_synchronize_rcu_expedited_full()``.
     - Wave 7 directly defines all fifteen production entries. Rust owns
       blocking and policy classification, snapshot order, request order,
       completion decisions, conditional public-entry composition, expedited
       funnel and worker selection, polled request arming, rollback, and final
       results. Native and Production C objects have no selected entry and
       retain 37 narrow helper functions plus two KUnit controls. Fallback,
       non-direct KASAN, and C-only retain complete C implementations. All
       fifteen entries remain GPL exports.
   * - Tree SRCU grace-period entry state (closed)
     - ``synchronize_srcu_expedited()``, ``synchronize_srcu()``,
       ``get_state_synchronize_srcu()``,
       ``start_poll_synchronize_srcu()``,
       ``poll_state_synchronize_srcu()``, ``srcu_expedite_current()``, and
       ``srcu_batches_completed()``.
     - Wave 7 directly defines all seven production entries. Rust owns
       policy and scheduler checks, snapshot and completion decisions,
       synchronous callback lifecycle selection, request update and rollback,
       funnel handoff, expedited-current transitions, and final results.
       Native and Production C objects have no selected entry and retain 32
       narrow helpers plus two KUnit controls. Fallback, non-direct KASAN,
       and C-only retain complete C implementations. All seven entries remain
       GPL exports.
   * - Classic Tasks RCU state (closed)
     - ``call_rcu_tasks()``, ``synchronize_rcu_tasks()``,
       ``rcu_barrier_tasks()``, ``show_rcu_tasks_classic_gp_kthread()``,
       ``rcu_tasks_torture_stats_print()``, ``get_rcu_tasks_gp_kthread()``,
       ``rcu_tasks_get_gp_data()``, ``exit_tasks_rcu_start()``, and
       ``exit_tasks_rcu_finish()``.
     - Wave 7 directly defines all nine production entries. Rust owns callback
       queue and wake policy, lazy timers, kthread setup, grace-period
       scheduling, task and holdout scans, callback fanout and invocation,
       barrier state, exit-list transitions, rollback, and final results.
       Native and Production C objects have no selected entry and retain 147
       narrow helpers plus two KUnit controls. Fallback, non-direct KASAN, and
       C-only retain complete C implementations. Seven entries retain their
       GPL exports and two exit entries remain internal without module
       exports.
   * - Per-CPU reader-writer semaphore state (closed)
     - ``__percpu_init_rwsem()``, ``percpu_free_rwsem()``,
       ``__percpu_down_read()``, ``percpu_is_read_locked()``,
       ``percpu_down_write()``, ``percpu_up_write()``, and
       ``__percpu_up_read()``.
     - Wave 7 directly defines all seven production entries. Rust owns reader
       and writer admission, contention waits, waiter selection, reader
       draining, release ordering, rollback, and final results. Native and
       Production C objects have no selected entry and retain 48 narrow
       helpers, one waitqueue callback entry, and two KUnit controls. Fallback,
       non-direct KASAN, and C-only retain complete C implementations. All
       seven entries retain their GPL exports.
   * - Stop-machine state (closed)
     - ``stop_machine()``, ``stop_machine_cpuslocked()``,
       ``stop_core_cpuslocked()``, and
       ``stop_machine_from_inactive_cpu()``.
     - Wave 7 directly defines all four production entries. Rust owns request
       setup, completion accounting, multi-CPU state transitions,
       acknowledgment, IRQ disable and restore order, callback selection,
       inactive-CPU busy-wait settlement, rollback, and final results. Rust
       also implements the retained multi-CPU callback ABI. Native and
       Production C objects have no selected entry and retain 40 narrow
       helpers plus five KUnit controls. Fallback, non-direct KASAN, and
       C-only retain complete C implementations. Two entries retain GPL
       exports and two entries remain internal without module exports.
   * - Workqueue rescuer state (closed)
     - ``init_rescuer()``, ``release_rescuer()``, ``rescuer_rebind()``,
       ``send_mayday()``, ``pool_mayday_timeout()``,
       ``assign_rescuer_work()``, and ``rescuer_thread()``.
     - Wave 7 directly defines all seven production entries. Rust owns
       creation, rollback, publication, affinity, wakeup, mayday dedup,
       timer scanning, cursor traversal, batching, kthread attach and
       execution, stop and release, and rebind decisions. Native and
       Production C objects have no selected entry and retain 62 narrow
       helpers plus eight KUnit controls. Fallback, non-direct KASAN, and
       C-only retain complete C implementations. All seven entries remain
       internal without module exports.
   * - IRQ domain state (closed)
     - ``irq_domain_instantiate()``, ``irq_domain_remove()``,
       ``irq_domain_update_bus_token()``, ``irq_domain_create_simple()``,
       ``irq_domain_create_legacy()``, ``irq_find_matching_fwspec()``,
       ``irq_set_default_domain()``, and ``irq_get_default_domain()``.
     - Wave 7 directly defines all eight production entries. Rust owns
       validation, name resolution, allocation rollback, hierarchy linking,
       generic-chip setup, initializer cleanup, publication, association,
       removal, bus-token update, lookup priority, default policy, and final
       release. Native and Production C objects have no selected entry and
       retain 72 narrow helpers plus four KUnit controls. Fallback, non-direct
       KASAN, and C-only retain complete C implementations. All eight entries
       preserve their GPL exports.
   * - IRQ affinity state (closed)
     - ``irq_can_set_affinity()``, ``irq_can_set_affinity_usr()``,
       ``irq_do_set_affinity()``, ``irq_affinity_schedule_notify_work()``,
       ``irq_set_affinity_locked()``, ``irq_update_affinity_desc()``,
       ``irq_set_affinity()``, ``irq_force_affinity()``,
       ``__irq_apply_affinity_hint()``, ``irq_set_affinity_notifier()``,
       ``irq_setup_affinity()``, and ``irq_set_vcpu_affinity()``.
     - Wave 7 directly defines all twelve production entries. Rust owns
       admission, CPU-mask selection, irqchip programming, pending migration,
       activation deferral, hint publication, notifier lifecycle, descriptor
       updates, automatic setup, and vCPU callback selection. Native and
       Production C objects have no selected entry and retain 57 narrow
       helpers plus three KUnit controls. Fallback, non-direct KASAN, and
       C-only retain complete C implementations. Six entries preserve their
       GPL exports and six entries remain internal without module exports.
   * - Threaded IRQ state (closed)
     - ``irq_wake_thread()``, ``irq_thread()``,
       ``irq_wait_for_interrupt()``, ``irq_thread_check_affinity()``,
       ``irq_thread_fn()``, ``irq_forced_thread_fn()``,
       ``irq_finalize_oneshot()``, ``irq_wake_secondary()``,
       ``irq_thread_set_ready()``, ``wake_threads_waitq()``,
       ``wake_up_and_wait_for_irq_thread_ready()``,
       ``irq_setup_forced_threading()``, ``setup_irq_thread()``,
       ``irq_thread_dtor()``, and ``irq_stop_thread()``.
     - Wave 7 directly defines all fifteen production entries. Rust owns
       action selection, dispatch, forced setup, secondary publication,
       thread creation and binding, deferred affinity reconciliation, wait and
       stop draining, forced context, oneshot completion, active-count
       release, abnormal exit recovery, and final stop. Native and Production
       C objects have no selected entry and retain 77 narrow helpers plus four
       KUnit controls. Fallback, non-direct KASAN, and C-only retain complete
       C implementations. One entry preserves a GPL export and fourteen
       entries remain internal without module exports.
   * - Clock-event state (closed)
     - ``clockevent_delta2ns()``, ``clockevents_unbind_device()``,
       ``clockevents_register_device()``,
       ``clockevents_config_and_register()``,
       ``clockevents_switch_state()``, ``clockevents_shutdown()``,
       ``clockevents_tick_resume()``, ``clockevents_program_event()``,
       ``__clockevents_try_unbind()``, ``__clockevents_unbind()``,
       ``clockevents_unbind()``, ``__clockevents_update_freq()``,
       ``clockevents_update_freq()``, ``clockevents_handle_noop()``,
       ``__clockevents_exchange_device()``,
       ``clockevents_exchange_device()``, ``clockevents_suspend()``,
       ``clockevents_resume()``, and ``tick_offline_cpu()``.
     - Wave 7 directly defines all nineteen production entries. Rust owns
       conversion, callback validation, state commit, shutdown and resume,
       expiry programming, retry limits, registration, replacement, unbind,
       frequency update, exchange, suspend and resume, and CPU offline
       cleanup. Native and Production C objects have no selected entry and
       retain 78 narrow helpers plus the documented KUnit controls. Fallback,
       non-direct KASAN, and C-only retain complete C implementations. Four
       entries preserve their GPL exports and fifteen entries remain
       internal without module exports.
   * - Timekeeping write state (closed)
     - ``do_settimeofday64()``, ``__timekeeping_inject_offset()``,
       ``timekeeping_inject_offset()``, ``timekeeping_warp_clock()``,
       ``__timekeeping_set_tai_offset()``, ``tk_set_xtime()``,
       ``tk_xtime_add()``, ``tk_set_wall_to_mono()``,
       ``tk_update_sleep_time()``, ``timekeeping_forward_now()``,
       ``timekeeping_restore_shadow()``,
       ``timekeeping_update_from_shadow()``,
       ``__timekeeping_inject_sleeptime()``, and
       ``timekeeping_inject_sleeptime64()``.
     - Wave 7 directly defines all fourteen production entries. Rust owns
       validation, forward progression, shadow mutation and restoration,
       publication, rollback, lock lifetime, seqcount ordering, offset
       consistency, sleep accounting, and outer notification ordering.
       Native and Production C objects have no selected entry and retain 32
       narrow helpers plus the documented KUnit controls. Fallback,
       non-direct KASAN, and C-only retain complete C implementations. One
       entry preserves its ordinary export and thirteen entries remain
       internal without module exports. The package requires ``PM_SLEEP``
       and ``RTC_HCTOSYS`` because it includes the conditional RTC sleep
       wrapper.
   * - POSIX timer clock state (closed)
     - ``clockid_to_kclock()``, ``common_timer_create()``,
       ``posix_timer_fn()``, ``posix_timer_queue_signal()``,
       ``__posixtimer_deliver_signal()``,
       ``posixtimer_deliver_signal()``, ``common_hrtimer_rearm()``,
       ``common_hrtimer_remaining()``, ``common_hrtimer_forward()``,
       ``common_timer_get()``, ``common_hrtimer_arm()``,
       ``common_hrtimer_try_to_cancel()``,
       ``common_timer_wait_running()``, ``timer_wait_running()``,
       ``posix_timer_set_common()``, ``common_timer_set()``, and
       ``common_timer_del()``.
     - Wave 7 directly defines all seventeen production entries. Rust owns
       clock selection, shared timer creation, expiry dispatch, relative
       realtime migration, cancellation, remaining and forward calculation,
       expiry queue publication, delivery, rearming, rollback, and final
       state transitions. Native and Production C objects have no selected
       entry and retain 34 narrow helpers plus the documented KUnit
       controls. Fallback, non-direct KASAN, and C-only retain complete C
       implementations. All seventeen entries remain internal without module
       exports.
   * - Scheduler PELT state (closed)
     - ``__update_load_avg_blocked_se()``, ``__update_load_avg_se()``,
       ``__update_load_avg_cfs_rq()``, ``update_rt_rq_load_avg()``,
       ``update_dl_rq_load_avg()``, ``update_irq_load_avg()``,
       ``update_other_load_avgs()``, ``init_entity_runnable_average()``, and
       ``post_init_entity_util_avg()``.
     - Wave 7 directly defines all nine active production entries. Rust owns
       decay, coefficient application, timestamp handling, period
       accumulation, load, runnable, and utilization sums and averages, RT
       and deadline class updates, IRQ ordering, aggregate propagation,
       entity initialization, utilization extrapolation, failure rollback,
       and completion ordering. Native and Production C objects have no
       selected entry and retain 32 narrow helpers plus the documented KUnit
       controls. Fallback, non-direct KASAN, and C-only retain complete C
       implementations. All nine entries remain internal without module
       exports. The conditional hardware-pressure implementation and helper
       remain isolated under ``CONFIG_SCHED_HW_PRESSURE``.
   * - Scheduler idle state (closed)
     - ``sched_idle_set_state()``, ``cpu_idle_poll_ctrl()``,
       ``call_cpuidle_s2idle()``, ``call_cpuidle()``,
       ``idle_call_stop_or_retain_tick()``, ``cpuidle_idle_call()``,
       ``do_idle()``, ``cpu_in_idle()``, ``idle_inject_timer_fn()``,
       ``play_idle_precise()``, ``cpu_startup_entry()``,
       ``select_task_rq_idle()``, ``balance_idle()``,
       ``wakeup_preempt_idle()``, ``put_prev_task_idle()``,
       ``set_next_task_idle()``, ``pick_task_idle()``,
       ``dequeue_task_idle()``, ``task_tick_idle()``,
       ``switching_to_idle()``, ``prio_changed_idle()``, and
       ``update_curr_idle()``.
     - Wave 7 directly defines all 22 production entries. Rust owns idle
       selection, cpuidle decision order, polling control, tick policy, entry
       and exit sequencing, CPU startup, idle-injection lifetime, execution
       accounting, callback ordering, failure rollback, and completion order.
       Native and Production C objects define none of the entries and retain
       68 narrow helpers. Fallback, non-direct KASAN, and C-only retain all 22
       complete C implementations. The 21 internal entries remain unexported,
       and ``play_idle_precise()`` preserves its GPL export through the
       retained C export directive.
   * - Scheduler deadline bandwidth state (closed)
     - ``dl_bw_visited()``, ``init_dl_bw()``,
       ``sched_dl_global_validate()``, ``init_dl_rq_bw_ratio()``,
       ``sched_dl_do_global()``, ``dl_cpuset_cpumask_can_shrink()``,
       ``dl_bw_manage()``, ``dl_bw_deactivate()``, ``dl_bw_alloc()``,
       ``dl_bw_free()``, ``replenish_dl_new_period()``,
       ``setup_new_dl_entity()``, ``dl_entity_overflow()``,
       ``replenish_dl_entity()``, ``update_dl_revised_wakeup()``,
       ``update_dl_entity()``, ``dl_next_period()``, ``start_dl_timer()``,
       ``dl_check_constrained_dl()``, ``dl_runtime_exceeded()``,
       ``task_contending()``, ``task_non_contending()``,
       ``enqueue_dl_entity()``, ``dequeue_dl_entity()``,
       ``enqueue_task_dl()``, ``dequeue_task_dl()``, ``task_tick_dl()``,
       ``update_curr_dl_se()``, and ``update_curr_dl()``.
     - Wave 7 directly defines all 29 production entries. Rust owns
       bandwidth validation and admission, cpuset and CPU-hotplug decisions,
       CBS replenishment, deferred-server state, constrained throttling,
       contention transitions, tree publication decisions, execution
       accounting, throttle recovery, failure rollback, and completion order.
       Native and Production C objects define none of the entries and retain
       95 narrow helpers. Fallback, non-direct KASAN, and C-only retain all 29
       complete C implementations. All 29 entries remain unexported.
   * - Scheduler NUMA balancing state (closed)
     - ``account_numa_enqueue()``, ``account_numa_dequeue()``,
       ``task_numa_group_id()``, ``should_numa_migrate_memory()``,
       ``task_numa_migrate()``, ``numa_migrate_preferred()``,
       ``task_numa_placement()``, ``task_numa_free()``,
       ``task_numa_fault()``, ``task_numa_work()``,
       ``init_numa_balancing()``, ``task_tick_numa()``, and
       ``update_scan_period()``.
     - Wave 7 directly defines all 13 production entries plus the two
       adjacent policy entries ``rust_sched_numa_task_weight()`` and
       ``rust_sched_numa_group_weight()``. Rust owns fault admission and
       accounting, group lifetime, placement, preferred-node migration,
       memory-promotion decisions, scan-period adaptation, periodic VMA
       scanning, task lifecycle, failure rollback, and completion order.
       Native, KASAN Native, KCSAN, and Production C objects define none of
       the 13 entries and retain 155 narrow helpers. PREEMPT_RT disables NUMA
       balancing and Rust directly defines all 13 no-NUMA fallbacks without
       package helpers. Fallback, non-direct KASAN, and C-only retain all 13
       complete C implementations. All 13 entries and both adjacent entries
       remain unexported.
   * - Scheduler pressure stall information state (closed)
     - ``psi_init()``, ``psi_task_change()``, ``psi_task_switch()``,
       ``psi_account_irqtime()``, ``psi_memstall_enter()``,
       ``psi_memstall_leave()``, ``psi_cgroup_alloc()``,
       ``psi_cgroup_free()``, ``cgroup_move_task()``,
       ``psi_cgroup_restart()``, ``psi_show()``,
       ``psi_trigger_create_rtpoll_worker()``, ``psi_trigger_create()``,
       ``psi_trigger_destroy()``, and ``psi_trigger_poll()``.
     - Wave 7 directly defines all 15 production entries. Rust owns task
       classification, per-CPU sampling, weighted aggregation, running
       averages, trigger admission and windows, RT polling, lifetime,
       rollback, and completion order. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 174 narrow helpers. Fallback, non-direct KASAN, and C-only
       retain all 15 complete C implementations. The two memory-stall entries
       preserve GPL exports through retained C export directives. The other
       13 entries remain unexported.
   * - Scheduler stop-task state (closed)
     - ``sched_set_stop_task()``, ``sched_stop_runnable()``,
       ``select_task_rq_stop()``, ``balance_stop()``,
       ``wakeup_preempt_stop()``, ``set_next_task_stop()``,
       ``put_prev_task_stop()``, ``pick_task_stop()``,
       ``enqueue_task_stop()``, ``dequeue_task_stop()``,
       ``task_tick_stop()``, ``switching_to_stop()``,
       ``prio_changed_stop()``, ``update_curr_stop()``, and
       ``yield_task_stop()``.
     - Wave 7 directly defines all 15 production entries. Rust owns
       installation and replacement order, runnable classification,
       selection, pickup, accounting direction, execution state, fatal
       invariant checks, rollback, and completion order. Native, KASAN
       Native, KCSAN, PREEMPT_RT, and Production C objects define none of the
       entries and retain 16 narrow helpers. Fallback, non-direct KASAN, and
       C-only retain all 15 complete C implementations. All 15 entries remain
       unexported.
   * - Kernel-thread lifecycle state (closed)
     - ``__kthread_create_on_node()``, ``create_kthread()``, ``kthread()``,
       ``set_kthread_struct()``, ``free_kthread_struct()``,
       ``kthread_create_on_cpu()``, ``kthread_set_per_cpu()``,
       ``kthread_is_per_cpu()``, ``kthread_park()``, ``kthread_unpark()``,
       ``kthread_stop()``, ``kthread_stop_put()``, ``kthread_parkme()``,
       ``kthread_should_stop()``, ``kthread_should_park()``,
       ``kthread_should_stop_or_park()``,
       ``kthread_freezable_should_stop()``, and ``kthread_do_exit()``.
     - Wave 7 directly defines all 18 production entries. Rust owns creation
       requests, interrupted cleanup, worker startup, schedule handoff,
       parking, stopping, task references, predicates, freezer ordering, exit
       result publication, and affinity release. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 55 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all 18 complete C implementations. Four entries keep ordinary exports,
       five keep GPL exports, and nine remain unexported. The public variadic
       ``kthread_create_on_node()`` formatting and three narrow inline
       predicates remain documented boundaries.
   * - PID namespace lifecycle state (closed)
     - ``create_pid_namespace()``, ``delayed_free_pidns()``,
       ``destroy_pid_namespace()``, ``destroy_pid_namespace_work()``,
       ``copy_pid_ns()``, ``put_pid_ns()``, ``zap_pid_ns_processes()``,
       ``reboot_pid_ns()``, ``pidns_get()``, ``pidns_for_children_get()``,
       ``pidns_put()``, ``pidns_is_ancestor()``, ``pidns_install()``,
       ``pidns_get_parent()``, and ``pidns_owner()``.
     - Wave 7 directly defines all 15 production entries. Rust owns argument
       validation, creation and rollback order, reference and parent-chain
       release, deferred destruction, process reaping and wakeup, local reboot
       selection, visibility, installation replacement order, parent
       selection, and completion order. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 49 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all 15 complete C implementations. ``put_pid_ns()`` keeps its GPL
       export and the other 14 entries remain unexported. The public C proc
       namespace descriptors retain pointers to direct Rust callbacks without
       forwarding a selected entry.
   * - Signal control state (closed)
     - ``task_set_jobctl_pending()``, ``task_clear_jobctl_trapping()``,
       ``task_clear_jobctl_pending()``, ``task_participate_group_stop()``,
       ``task_join_group_stop()``, ``flush_signals()``, ``ignore_signals()``,
       ``flush_signal_handlers()``, ``kernel_sigaction()``,
       ``do_sigaction()``, ``__set_task_blocked()``,
       ``set_current_blocked()``, ``__set_current_blocked()``,
       ``sigprocmask()``, ``check_ptrace_options()``,
       ``ptrace_setoptions()``, ``ptrace_getsiginfo()``, and
       ``ptrace_setsiginfo()``.
     - Wave 7 directly defines all 18 production entries. Rust owns action
       validation and publication, masked-state changes, pending retarget and
       recalculation order, job-control state, group-stop accounting, queue
       cleanup, handler and ptrace replacement, error selection, and
       completion order. Native, KASAN Native, KCSAN, PREEMPT_RT, and
       Production C objects define none of the entries and retain 31 narrow
       helpers. Fallback, non-direct KASAN, and C-only retain all 18 complete
       C implementations. Three entries keep ordinary exports and the other
       15 remain unexported. Previously migrated signal and ptrace modules
       call selected entries directly.
   * - Cgroup task migration state (closed)
     - ``cgroup_migrate_add_task()``, ``cgroup_taskset_first()``,
       ``cgroup_taskset_next()``, ``cgroup_migrate_execute()``,
       ``cgroup_migrate_vet_dst()``, ``cgroup_migrate_finish()``,
       ``cgroup_migrate_add_src()``, ``cgroup_migrate_prepare_dst()``,
       ``cgroup_migrate()``, ``cgroup_attach_task()``,
       ``cgroup_procs_write_start()``, and ``cgroup_procs_write_finish()``.
     - Wave 7 directly defines all 12 production entries. Rust owns
       destination admission, source and destination css_set preparation,
       taskset iteration, controller and notifier order, atomic commit,
       cancellation, rollback, cleanup, top-level attachment, task lookup,
       lock selection, and completion order. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 50 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all 12 complete C implementations. All 12 remain unexported. The
       existing ``cgroup_attach_task_all()`` GPL export stays in C as a
       distinct cross-root composition caller. ``cgroup_transfer_tasks()``
       and ``__cgroup_procs_write()`` likewise retain high-level composition
       state and call direct Rust entries rather than acting as replacement
       adapters.
   * - Cgroup release state (closed)
     - ``cgroup_free_root()``, ``cgroup_destroy_root()``, ``offline_css()``,
       ``css_release()``, ``css_killed_ref_fn()``, ``css_killed_work_fn()``,
       ``kill_css_sync()``, ``kill_css_finish()``,
       ``kill_css_finish_work_fn()``, ``css_release_work_fn()``,
       ``css_free_rwork_fn()``, and ``cgroup_destroy_locked()``.
     - Wave 7 directly defines all 12 production entries. Rust owns rmdir
       admission, offline and reference-kill transitions, dying and released
       publication, callback order, work publication, descendant and
       subsystem accounting, final free order, hierarchy-root teardown,
       rollback, and completion order. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 75 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all 12 complete C implementations. All 12 remain unexported. The
       existing ``cgroup_attach_task_all()`` GPL export stays in C.
       ``cgroup_rmdir()``, ``css_update_populated()``, and
       ``cgroup_attach_task_all()`` retain distinct high-level composition
       state and call direct Rust entries or callbacks rather than replacing
       a selected production symbol.
   * - CPU hotplug state (closed)
     - ``cpuhp_next_state()``, ``cpuhp_invoke_callback()``,
       ``cpuhp_invoke_ap_callback()``, ``cpuhp_kick_ap()``,
       ``cpuhp_kick_ap_work()``, ``cpuhp_thread_fun()``,
       ``cpuhp_up_callbacks()``, ``cpuhp_down_callbacks()``,
       ``cpuhp_issue_call()``, ``cpuhp_rollback_install()``, ``_cpu_up()``,
       ``_cpu_down()``, ``take_cpu_down()``, ``takedown_cpu()``,
       ``cpuhp_report_idle_dead()``, ``notify_cpu_starting()``,
       ``cpuhp_online_idle()``, and
       ``__cpuhp_invoke_callback_range()``.
     - Wave 7 directly defines all 18 production entries. Rust owns state
       progression, callback selection, multi-instance rollback, BP and AP
       handoff, online and offline admission, teardown order, installation
       rollback, dead and starting publication, and completion order. Native,
       KASAN Native, KCSAN, PREEMPT_RT, and Production C objects define none
       of the entries and retain 60 narrow helpers. Fallback, non-direct
       KASAN, and C-only retain all 18 complete C implementations. All 18
       remain unexported. The existing ``add_cpu()`` and ``remove_cpu()`` GPL
       exports stay in C. ``cpu_up()``, ``cpu_down()``, state registration,
       the smpboot thread descriptor, and architecture bringup retain
       distinct composition state and call direct Rust entries rather than
       replacing a selected production symbol.
   * - Superblock synchronization state (closed)
     - ``sync_filesystem()``, ``iterate_supers()``,
       ``iterate_supers_type()``, ``ksys_sync()``, and
       ``emergency_sync()``.
     - Wave 7 directly defines all five production entries. Rust owns
       read-only admission, inode and metadata phase selection, filesystem
       callback errors, block-device wait order, global and per-type
       traversal, passive references, shared locks, callback dispatch,
       emergency work ownership, rollback, and completion. Native, KASAN
       Native, KCSAN, PREEMPT_RT, and Production C objects define none of the
       entries and retain 27 narrow helpers. Fallback, non-direct KASAN, and
       C-only retain all five complete C implementations.
       ``sync_filesystem()`` and ``iterate_supers_type()`` keep ordinary
       exports. The other three entries remain unexported.
   * - Inode cache shrink state (closed)
     - ``super_cache_scan()``, ``super_cache_count()``, and
       ``evict_inodes()``.
     - Wave 7 directly defines all three production entries. Rust owns
       cache admission, scan ratios, dentry-inode-filesystem ordering,
       shared superblock locking, lockless count barriers, inode-list
       traversal, filtering, rescheduling handoff, and completion. Native,
       KASAN Native, KCSAN, PREEMPT_RT, and Production C objects define none
       of the entries and retain 23 narrow helpers. Fallback, non-direct
       KASAN, and C-only retain all three complete C implementations.
       ``super_cache_scan()`` and ``super_cache_count()`` remain unexported.
       ``evict_inodes()`` keeps its GPL-only export through C metadata.
   * - Fsnotify group state (closed)
     - ``fsnotify_alloc_group()``, ``fsnotify_group_stop_queueing()``,
       ``fsnotify_destroy_group()``, ``fsnotify_get_group()``,
       ``fsnotify_put_group()``, and ``fsnotify_fasync()``.
     - Wave 7 directly defines all six production entries. Rust owns
       allocation policy, allocation rollback, initialization order,
       references, final-destroy selection, shutdown publication, mark and
       user-wait order, notification flush, overflow dispatch, asynchronous
       result conversion, and completion. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 23 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all six complete C implementations. ``fsnotify_alloc_group()`` and
       ``fsnotify_put_group()`` keep their existing GPL-only exports through
       C metadata. The other four entries remain unexported.
   * - Pipe-buffer state (closed)
     - ``generic_pipe_buf_try_steal()``, ``generic_pipe_buf_get()``,
       ``generic_pipe_buf_release()``, ``anon_pipe_buf_try_steal()``,
       ``anon_pipe_buf_release()``, ``account_pipe_buffers()``,
       ``too_many_pipe_buffers_soft()``, ``too_many_pipe_buffers_hard()``,
       ``pipe_is_unprivileged_user()``, ``alloc_pipe_info()``,
       ``free_pipe_info()``, ``round_pipe_size()``, ``pipe_resize_ring()``,
       ``get_pipe_info()``, ``pipe_fcntl()``, ``anon_pipe_read()``,
       ``anon_pipe_write()``, ``fifo_pipe_read()``, and
       ``fifo_pipe_write()``.
     - Wave 7 directly defines all 19 production entries. Rust owns page
       references, steal and release decisions, pool fill and trim, quota and
       capability policy, allocation rollback, initialization order, wrapped
       ring copy and publication, ``fcntl`` control, pipe lookup, anonymous
       and FIFO I/O, merge and packet selection, wait and wake order,
       watchqueue handling, asynchronous dispatch, and final release. Native,
       KASAN Native, KCSAN, PREEMPT_RT, and Production C objects define none
       of the entries and retain 36 unconditional helpers. Fallback,
       non-direct KASAN, and C-only retain all 19 complete C implementations.
       The three generic buffer entries keep their ordinary exports through
       C metadata. The other 16 entries remain unexported.
   * - Filesystem-context state (closed)
     - ``vfs_parse_fs_param_source()``, ``vfs_parse_fs_param()``,
       ``vfs_parse_fs_qstr()``, ``vfs_parse_monolithic_sep()``,
       ``generic_parse_monolithic()``, ``fs_context_for_mount()``,
       ``fs_context_for_reconfigure()``, ``fs_context_for_submount()``,
       ``fc_drop_locked()``, ``vfs_dup_fs_context()``, ``put_fs_context()``,
       ``parse_monolithic_mount_data()``, ``vfs_clean_context()``, and
       ``finish_clean_context()``.
     - Wave 7 directly defines all 14 production entries. Rust owns allocation
       admission and rollback, purpose selection, reference ownership,
       callback and security ordering, common flag and source decisions,
       parameter dispatch, qstr conversion, monolithic parsing, duplication,
       root handoff, cleanup, reinitialization, and final release. Native,
       KASAN Native, KCSAN, PREEMPT_RT, and Production C objects define none
       of the entries and retain 22 narrow helpers. Fallback, non-direct
       KASAN, and C-only retain all 14 complete C implementations. Nine direct
       entries keep their ordinary exports through C metadata. The other five
       remain unexported. The complete variadic ``logfc()`` entry remains an
       ordinary C export.
   * - Poll and select state (closed)
     - ``select_estimate_accuracy()``, ``poll_initwait()``,
       ``poll_freewait()``, ``poll_select_set_timeout()``, and
       ``core_sys_select()``.
     - Wave 7 directly defines all five production entries. Rust owns timer
       slack, timeout admission, wait-table state, select traversal, readiness
       counting, busy-poll policy, sleep and restart decisions, chunk order,
       output order, and native and compat policy. Native, KASAN Native,
       KCSAN, PREEMPT_RT, and Production C objects define none of the entries
       and retain 60 narrow helpers and 11 unexported Rust bridges. Fallback,
       non-direct KASAN, and C-only retain all five complete C implementations
       and every C syscall path. ``poll_initwait()`` and ``poll_freewait()``
       keep their ordinary exports through C metadata. The other three remain
       unexported.
   * - Socket memory state (closed)
     - ``__sk_mem_raise_allocated()``, ``__sk_mem_schedule()``,
       ``__sk_mem_reduce_allocated()``, ``__sk_mem_reclaim()``, and
       ``__sk_charge()``.
     - Wave 7 directly defines all five production entries. Rust owns
       byte-to-page rounding, limit thresholds, minimum buffers,
       global-pressure fairness, stream moderation, forced admission, memcg
       admission and rollback, bypass accounting, forward-allocation rollback,
       and reduction and reclaim order. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 27 narrow helpers. Fallback, non-direct KASAN, and C-only retain
       all five complete C implementations. ``__sk_mem_schedule()`` and
       ``__sk_mem_reclaim()`` keep their ordinary exports through C metadata.
       The other three remain unexported.
   * - Socket receive-queue state (closed)
     - ``__sock_queue_rcv_skb()``, ``sock_queue_rcv_skb_reason()``,
       ``__sk_receive_skb()``, ``skb_queue_purge_reason()``,
       ``skb_queue_head()``, ``skb_queue_tail()``, and
       ``skb_try_coalesce()``.
     - Wave 7 directly defines all seven production entries. Rust owns
       receive-buffer and memory admission, filter and drop-reason
       translation, pfmemalloc admission, lock selection, backlog admission
       and rollback, socket reference completion, queue insertion and purge
       order, and coalescing eligibility, ownership, accounting, and
       publication. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production C
       objects define none of the entries and retain 57 narrow helpers.
       Fallback, non-direct KASAN, and C-only retain all seven complete C
       implementations. All seven keep their ordinary exports through C
       metadata.
   * - Socket error state (closed)
     - ``sock_error()``, ``sk_error_report()``, ``sock_queue_err_skb()``,
       ``sock_dequeue_err_skb()``, and ``sock_recv_errqueue()``.
     - Wave 7 directly defines all five production entries. Rust owns
       active-error collection and clear, report selection, error-queue
       admission and accounting, ownership transfer, dequeue and adjacent
       error reconciliation, receive truncation, rollback, timestamp and
       extended-error publication, and destruction completion. Native,
       KASAN Native, KCSAN, PREEMPT_RT, and Production C objects define none
       of the entries and retain 26 narrow helpers. Fallback, non-direct
       KASAN, and C-only retain all five complete C implementations.
       ``sk_error_report()``, ``sock_queue_err_skb()``,
       ``sock_dequeue_err_skb()``, and ``sock_recv_errqueue()`` keep their
       ordinary exports through C metadata. ``sock_error()`` remains
       unexported. ``socket_option_state`` keeps ownership of the combined
       ``SO_ERROR`` result and calls the direct Rust active-error entry.
   * - Socket filter state (closed)
     - ``__sk_filter_release()``, ``sk_filter_release_rcu()``,
       ``sk_filter_release()``, ``__sk_filter_charge()``,
       ``sk_filter_charge()``, ``sk_filter_uncharge()``,
       ``__sk_attach_prog()``, ``sk_filter_trim_cap()``,
       ``sk_attach_filter()``, and ``sk_detach_filter()``.
     - Wave 7 directly defines all ten production entries. Rust owns filter
       memory admission and uncharge, reference transitions, RCU publication
       and final release, attachment replacement and rollback, detach
       completion, packet admission and hook selection, trim and drop
       selection, RCU-protected execution, and user-program preparation
       order and cleanup. Native, KASAN Native, KCSAN, PREEMPT_RT, and
       Production C objects define none of the entries and retain 34 narrow
       helpers. Fallback, non-direct KASAN, and C-only retain all ten complete
       C implementations. ``sk_filter_trim_cap()`` keeps its ordinary export,
       ``sk_attach_filter()`` and ``sk_detach_filter()`` keep their GPL-only
       exports, and the other seven entries remain unexported.
   * - Socket wake state (closed)
     - ``sock_def_wakeup()``, ``sock_def_error_report()``,
       ``sock_def_readable()``, ``sock_def_write_space()``,
       ``sock_def_write_space_wfree()``, ``sk_send_sigurg()``, and
       ``sock_wake_async()``.
     - Wave 7 directly defines all seven production entries. Rust owns RCU
       scope, socket-wait observation, sleeper and active-wait tests,
       waitqueue selection, writeability admission, memory-barrier placement,
       asynchronous flag transitions, SIGIO and SIGURG selection, signal
       dispatch, and callback completion. Native, KASAN Native, KCSAN,
       PREEMPT_RT, and Production C objects define none of the entries and
       retain 19 narrow helpers in ``net/core/sock.c``. Fallback, non-direct
       KASAN, and C-only retain all seven complete C implementations.
       ``sk_send_sigurg()`` and ``sock_wake_async()`` keep their ordinary
       exports while the five callback entries remain unexported.
   * - Socket control-group state (closed)
     - ``cgroup_sk_alloc()``, ``cgroup_sk_clone()``,
       ``cgroup_sk_free()``, and ``__receive_sock()``.
     - Wave 7 directly defines all four production entries. Rust owns
       interrupt-context selection, current-task default-cgroup acquisition,
       reference retry, publication order, clone and release reference
       pairing, and receive-time network priority and class update order.
       Native, KASAN Native, KCSAN, PREEMPT_RT, and Production C objects
       define none of the entries and retain 20 narrow helpers across
       ``kernel/cgroup/cgroup.c`` and ``net/core/sock.c``. Fallback,
       non-direct KASAN, and C-only retain all four complete C
       implementations. All four entries remain unexported. The native
       socket-lifecycle path replaces four old C adapter helpers with the
       Rust entries and retains one socket-layout pointer helper.
   * - Inline signal-wakeup boundaries
     - Inline ``signal_wake_up()``, ``ptrace_signal_wake_up()``, and
       ``synchronize_group_exit()``.
     - These compatibility boundaries select calling-task or lock-context
       behavior and do not forward one of the 18 signal-control entries.

Every row clears only after the native object, fallback object, final image,
export class, external module ABI, and disassembly checks agree. An adapter
that disappears from the native image but remains in fallback is expected. An
adapter that disappears from both configurations is a fallback regression.

The following are not public ABI adapter debt:

* C callback thunks that recover an object from an embedded callback node and
  call a Rust-defined public entry.
* C inline fast paths that call Rust policy while Rust owns the public symbol.
* Rust helper calls into C for layout access, locks, RCU, allocation, user
  copies, callbacks, or architecture operations.
* Binder filesystem glue that consumes the independent Rust Binder object.
* Test-only helpers and KUnit observers.

Boundary classes
----------------

``primitive``
  A C operation that implements an architecture or compiler contract. Common
  examples are atomics, barriers, spinlocks, interrupt state, RCU entry and
  exit, user copies, MMIO, allocation, page mapping, and callback ABI.

``layout-access``
  A narrow C accessor for a shared object layout that Rust cannot yet model
  safely. The helper does not select the migrated state transition.

``temporary-access``
  A C helper that reads or updates internal state for an earlier Rust state
  machine. It can be removed after Rust gains a safe representation or a
  narrower typed accessor.

``public-abi-adapter``
  A C public function that forwards to Rust. It preserves the C entry symbol
  but does not provide native Rust ownership of the public entry. This class
  is not migrated.

Current helper boundary
-----------------------

The first Rust APIs used by the VFS spine depend on these C helper families:

====================  ======  ================================================
Helper file           Count   Role
====================  ======  ================================================
``cred.c``            2       Credential reference and release wrappers.
``security.c``        7       LSM and Binder credential checks.
``task.c``            10      Current task, task reference, UID, and user NS.
``rcu.c``             2       RCU read-side entry and exit.
``workqueue.c``       1       Lockdep-aware work initialization.
``fs.c``              1       File reference increment.
``pid_namespace.c``   3       PID namespace reference and task lookup.
``mm.c``              9       Address-space reference and mmap lock primitives.
``page.c``            4       Page allocation and local mapping.
``slab.c``            2       Aligned slab reallocation.
``vmalloc.c``         2       Virtual allocation checks and reallocation.
====================  ======  ================================================

These helpers are primitive or layout-access boundaries during Wave 1. They
remain in C even when Rust owns the calling lifecycle.

Target adapter audit
--------------------

The primary C files for the 14 units do not currently contain a native
``rust_<unit>_*`` public lifecycle adapter. They still contain the complete C
implementations. A package therefore starts from a clean direct-entry state.

The target source and export inventory is:

.. list-table::
   :widths: 22 23 10 10 10 25
   :header-rows: 1

   * - Unit
     - C source
     - Total
     - Ordinary
     - GPL
     - Adapter state
   * - Credential
     - ``kernel/cred.c``
     - 9
     - 9
     - 0
     - None
   * - Namespace
     - ``kernel/nsproxy.c``
     - 0
     - 0
     - 0
     - None
   * - File table
     - ``fs/file_table.c``
     - 9
     - 3
     - 6
     - None
   * - File descriptors
     - ``fs/file.c``
     - 13
     - 9
     - 4
     - None
   * - Dentries
     - ``fs/dcache.c``
     - 48
     - 46
     - 2
     - None
   * - Inodes
     - ``fs/inode.c``
     - 67
     - 63
     - 4
     - None
   * - Superblocks
     - ``fs/super.c``
     - 30
     - 23
     - 7
     - None
   * - Mount namespace
     - ``fs/namespace.c``
     - 26
     - 14
     - 12
     - None
   * - Path lookup
     - ``fs/namei.c``
     - 64
     - 62
     - 1
     - None. One entry uses
       ``EXPORT_SYMBOL_FOR_MODULES``.
   * - Open
     - ``fs/open.c``
     - 13
     - 10
     - 3
     - None
   * - VFS I/O
     - ``fs/read_write.c``
     - 24
     - 21
     - 2
     - None. One entry uses
       ``EXPORT_SYMBOL_FOR_MODULES``.
   * - Socket
     - ``net/socket.c``
     - 34
     - 31
     - 3
     - None
   * - Sock
     - ``net/core/sock.c``
     - 95
     - 84
     - 11
     - None
   * - SKB
     - ``net/core/skbuff.c``
     - 125
     - 88
     - 36
     - None. One entry uses
       ``EXPORT_SYMBOL_NS_GPL``.

The 15 target files contain 557 export directives. They comprise 463 ordinary
exports, 91 GPL exports, and three special export classes. The special classes
must be preserved during migration rather than folded into the generated Rust
GPL class.

The audit also searched every target source for the substring ``rust_``.
There were no matches. The same sources contain no target-specific
``CONFIG_RUST_*`` selection. Their current C implementations therefore have no
hidden native Rust entry and no C-to-Rust public adapter.

.. list-table::
   :widths: 20 45 35
   :header-rows: 1

   * - Unit
     - Existing helper dependency
     - Current adapter state
   * - Credential
     - ``cred``, ``security``, ``task``, and ``rcu``.
     - None. C owns the lifecycle.
   * - Namespace
     - ``task``, ``pid_namespace``, and ``cred``.
     - None. C owns the lifecycle.
   * - File and fdtable
     - ``fs``, ``task``, ``security``, ``rcu``, and ``workqueue``.
     - None. Rust wrappers use C reference primitives.
   * - Dentry and inode
     - Lockref, refcount, list LRU, RCU, and VFS callbacks.
     - None. C owns the lifecycle.
   * - Superblock and mount
     - ``fs``, ``rcu``, ``workqueue``, security, mount, and path
       primitives.
     - None. C owns the lifecycle.
   * - Path, open, and VFS I/O
     - Security, user-copy, iterator, file-operation, and page-cache
       primitives.
     - None. C owns the lifecycle.
   * - Socket, sock, and SKB
     - ``task``, ``security``, ``rcu``, ``workqueue``, ``page``,
       ``slab``, and network callbacks.
     - None. C owns the lifecycle.

The audit searched calls to ``rust_*`` outside ``rust/helpers``. Wave 7
replaced the remaining C mremap adapters with direct Rust entries. Component
adapter debt remains in earlier MM and VMA orchestration paths recorded by the
coverage ledger.

Direct-entry rules
------------------

A package must reject any implementation that adds a public C function with
the following shape:

.. code-block:: c

   int exported_entry(args)
   {
       return rust_exported_entry(args);
   }

The package may keep a C callback, layout accessor, lock helper, or callback
registration function. The C object must not own the exported lifecycle
entry or make the final state transition.

Each package must inspect the following evidence before promotion:

* The Native C object defines none of the migrated public entry points.
* The Rust object defines every migrated public entry point.
* The final ``vmlinux`` contains one production definition of each entry.
* The C fallback and C-only objects retain the original implementation.
* The export class matches the original symbol policy.
* The disassembly contains no hidden public C tail-call adapter.

Temporary helper rule
---------------------

A new temporary helper must satisfy all of these conditions:

* It performs one layout access, primitive operation, or callback registration.
* It contains no lifecycle policy.
* Its Rust caller documents the complete operation that uses it.
* Its header name identifies the migrated component.
* Its removal is recorded with an observable condition.

A helper that selects a retry, release path, reference transition, ownership
transfer, callback order, or rollback decision is production policy and must
remain in Rust.

Validation record
-----------------

The final audit revision passed:

* ``make SPHINXDIRS=rust htmldocs``.
* ``make LLVM=1 rustfmtcheck``.
* ``make LLVM=1 CLIPPY=1 rust/kernel.o``.
* ``make LLVM=1 rustdoc``.
* ``scripts/checkpatch.pl --strict``.
* ``git diff --check``.

Focused Sphinx reported only the existing cross-reference warnings in
``Documentation/rust/index.rst`` and ``Documentation/rust/quick-start.rst``.
Strict checkpatch reported only the permitted ``FILE_PATH_CHANGES`` warning
for the two new documents.

This package changes documentation only. Native, fallback, C-only, QEMU,
KASAN, lockdep, PREEMPT_RT, runtime integration, and external module ABI
matrices do not execute any changed artifact. The first production package
must run those matrices.

Native IPv4 route lookup state
------------------------------

:doc:`native-wave7-ipv4-route-lookup-state` directly defines
``rt_dst_alloc()``, ``__mkroute_output()``,
``ip_route_output_key_hash_rcu()``, ``ip_route_output_key_hash()``,
``ip_route_output_flow()``, ``__ip_rt_update_pmtu()``,
``ipv4_update_pmtu()``, and ``ipv4_redirect()``.

Rust owns route allocation decisions, route field and callback publication,
output policy validation, source and device selection, FIB result
interpretation, cache selection and references, route construction, XFRM
handoff, PMTU exception decisions, and redirect handling. C retains layouts,
55 narrow helpers, original export metadata, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all eight entries. Their C objects define none of the entries.
Fallback, non-direct KASAN, and C-only C objects retain all eight complete
implementations. C-only has no Rust migration object. The object audit
confirms 64 non-empty entry disassemblies and eight Rust KUnit controls
isolated to the four final KUnit builds.

Native IPv6 route lookup state
------------------------------

:doc:`native-wave7-ipv6-route-lookup-state` directly defines
``ip6_dst_alloc()``, ``rt6_lookup()``, ``ip6_route_lookup()``,
``ip6_pol_route()``, ``ip6_route_input_lookup()``, ``ip6_route_input()``,
``ip6_route_output_flags()``, ``ip6_update_pmtu()``, ``ip6_redirect()``,
``ip6_pol_route_lookup()``, ``ip6_pol_route_input()``,
``ip6_pol_route_output()``, and ``__ip6_rt_update_pmtu()``.

Rust owns route allocation, FIB callback dispatch, cached and per-CPU route
selection, reference acquisition, input next-header flow setup, output policy
selection, PMTU exception decisions, redirect handling, rollback, and
completion. C retains layouts, 72 narrow helpers, original export metadata,
and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all thirteen entries. Their C objects define none of the entries.
Fallback, non-direct KASAN, and C-only C objects retain all thirteen complete
implementations. C-only has no Rust migration object. The object audit
confirms 104 non-empty entry disassemblies and eight Rust KUnit controls
isolated to the four final KUnit builds.

Native GRO aggregate state
--------------------------

:doc:`native-wave7-gro-aggregate-state` directly defines ``__gro_flush()``,
``gro_find_receive_by_type()``, ``gro_find_complete_by_type()``,
``gro_receive_skb()``, ``napi_gro_frags()``, ``gro_init()``,
``gro_cleanup()``, ``skb_gro_receive()``, ``skb_gro_receive_list()``,
``gro_complete()``, ``__gro_flush_chain()``, ``gro_list_prepare()``,
``gro_try_pull_from_frag0()``, ``gro_flush_oldest()``,
``dev_gro_receive()``, ``gro_skb_finish()``, ``napi_reuse_skb()``,
``napi_frags_finish()``, and ``napi_frags_skb()``.

Rust owns flow comparison, merge admission, packet accounting, bucket and
bitmask state, reverse completion order, normal receive batching, callback
selection, final release selection, NAPI reuse, and fragment receive. C
retains layouts, 120 narrow helpers, original export metadata, protocol
callback recursion limits, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all nineteen entries. Their C objects define none of the entries.
Fallback, non-direct KASAN, and C-only C objects retain all nineteen complete
implementations. C-only has no Rust migration object. The object audit
confirms 152 non-empty entry disassemblies and eight Rust KUnit controls
isolated to the four final KUnit builds.

Native GSO segment state
------------------------

:doc:`native-wave7-gso-segment-state` directly defines
``skb_eth_gso_segment()``, ``skb_mac_gso_segment()``,
``__skb_gso_segment()``, ``skb_gso_validate_network_len()``,
``skb_gso_validate_mac_len()``, ``skb_segment_list()``, and
``skb_segment()``.

Rust owns protocol and offload selection, length validation, feature
admission, fragment-list conversion, partial-segment planning, segment
allocation and composition, fragment and payload accounting, rollback,
socket-ownership transfer, and completion. C retains layouts, 89 narrow
helpers, original export metadata, offload callbacks, hardware boundaries,
and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all seven entries. Their C objects define none of the entries.
Fallback, non-direct KASAN, and C-only C objects retain all seven complete
implementations. C-only has no Rust migration object. The object audit
confirms 56 non-empty entry disassemblies with 12957 combined instructions and
eight Rust KUnit controls isolated to the four final KUnit builds.

Native netfilter verdict state
------------------------------

:doc:`native-wave7-netfilter-verdict-state` directly defines
``nf_hook_slow()`` and ``nf_hook_slow_list()``.

Rust owns hook-entry traversal, verdict classification, drop-error mapping,
packet consumption, queue continuation, list ownership movement, failure
cleanup, and completion order. C retains layouts, nine narrow helpers,
callback and primitive ABI, invalid-verdict diagnostics, original export
metadata, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define both entries. Their C objects define neither entry. Fallback,
non-direct KASAN, and C-only C objects retain both complete implementations.
C-only has no Rust migration object. The object audit confirms 16 non-empty
entry disassemblies with 1693 combined instructions and nine Rust KUnit
controls isolated to the four final KUnit builds.

Native netfilter conntrack state
--------------------------------

:doc:`native-wave7-netfilter-conntrack-state` directly defines
``nf_conntrack_find_get()``, ``nf_conntrack_tuple_taken()``,
``nf_conntrack_hash_check_insert()``, ``__nf_conntrack_confirm()``,
``nf_ct_delete()``, and ``nf_ct_kill_acct()``.

Rust owns lookup and retry, expired-entry recovery, tuple collision, hash
chain limits, insertion publication, clash resolution, confirmation order,
deletion rollback, accounting-assisted kill, reference transfer, and
completion order. It also defines the unexported recovery entry used by
retained C GC callers. C retains layouts, 69 narrow helpers, lock, RCU,
reference, packet, accounting, and event primitives, original GPL-only export
metadata, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all six production entries and the internal recovery entry. Their C
objects define none of those entries. Fallback, non-direct KASAN, and C-only
retain all six complete source implementations and the complete C GC caller.
C-only has no Rust migration object. The object audit confirms 48 non-empty
entry disassemblies with 11835 combined instructions and ten Rust KUnit
controls isolated to the four final KUnit builds.

Native block-mq request state
-----------------------------

:doc:`native-wave7-blk-mq-request-state` directly defines
``blk_mq_alloc_request()``, ``blk_mq_alloc_request_hctx()``,
``blk_mq_start_request()``, ``blk_mq_complete_request_remote()``,
``blk_mq_complete_request()``, ``__blk_mq_end_request()``,
``blk_mq_end_request()``, and ``blk_mq_free_request()``.

Rust owns cache admission, queue entry, cached and batched allocation, tag
retry order, scheduler admission, late initialization, active-request
accounting, start publication, local and remote completion selection,
request accounting, end-I/O dispatch, release, and final tag return. C
retains layouts, 58 narrow helpers, packet/BIO advancement, callback and
primitive ABI, original export metadata, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all eight production entries. Their C objects define none of the
entries. Fallback, non-direct KASAN, and C-only retain all eight complete
implementations. C-only has no Rust migration object. The object audit
confirms 64 non-empty entry disassemblies with 8054 combined instructions,
five unexported internal bridges, and seven Rust KUnit controls isolated to
the four final KUnit builds.

Native block-mq scheduler state
-------------------------------

:doc:`native-wave7-blk-mq-scheduler-state` directly defines
``blk_mq_sched_mark_restart_hctx()``, ``__blk_mq_sched_restart()``,
``blk_mq_sched_dispatch_requests()``, ``blk_mq_sched_bio_merge()``,
``blk_mq_sched_try_insert_merge()``, ``blk_mq_sched_reg_debugfs()``,
``blk_mq_sched_unreg_debugfs()``, ``blk_mq_free_sched_tags()``,
``blk_mq_free_sched_res()``, ``blk_mq_free_sched_res_batch()``,
``blk_mq_free_sched_ctx_batch()``, ``blk_mq_alloc_sched_ctx_batch()``,
``blk_mq_alloc_sched_tags()``, ``blk_mq_alloc_sched_res()``,
``blk_mq_alloc_sched_res_batch()``, ``blk_mq_init_sched()``,
``blk_mq_sched_free_rqs()``, and ``blk_mq_exit_sched()``.

Rust owns restart publication, residual dispatch priority, scheduler and
software-queue selection, dispatch budgets, merge admission, request and tag
ordering, tag and resource allocation, batch rollback, debugfs ordering,
initialization, teardown, and final release. C retains layouts, 49 narrow
helpers, list, lock, bit, barrier, time, tag-map, budget, callback, allocator,
debugfs, and invariant primitives, original export metadata, and complete
fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all eighteen production entries. Their C objects define none of the
entries. Fallback, non-direct KASAN, and C-only retain all eighteen complete
implementations. C-only has no Rust migration object. The object audit
confirms 144 non-empty entry disassemblies with 11071 combined instructions
and seven Rust KUnit controls isolated to the four final KUnit builds.

Native elevator switch state
----------------------------

:doc:`native-wave7-elevator-switch-state` directly defines
``elv_register()``, ``elv_unregister()``, ``elevator_alloc()``,
``elv_update_nr_hw_queues()``, ``elevator_set_default()``,
``elevator_set_none()``, ``elv_iosched_store()``, and
``elv_iosched_show()``.

Rust owns registry lookup and duplicate admission, object initialization,
sysfs selection, module-reference handoff, the two-stage switch, scheduler
publication, old and new ownership, rollback, and final release. It also
defines three unexported callbacks used by retained kobject and sysfs
metadata. C retains layouts, 44 narrow helpers, registry and queue storage,
lock, bit, module, kobject, sysfs, allocator, cache, RCU, output, and
diagnostic primitives, original export metadata, and complete fallback
bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all eight production entries and the three internal callbacks. Their C
objects define none of the production entries, callbacks, or helpers.
Fallback, non-direct KASAN, and C-only retain all eight complete
implementations. C-only has no Rust migration object. The object audit
confirms 64 non-empty entry disassemblies with 7011 combined instructions,
15 internal callback definitions, 44 helpers in each of the five direct C
classes, and 13 Rust KUnit controls isolated to the four final KUnit builds.

Native request timeout state
----------------------------

:doc:`native-wave7-request-timeout-state` directly defines
``__blk_mq_requeue_request()``, ``blk_mq_requeue_request()``,
``blk_mq_requeue_work()``, ``blk_mq_kick_requeue_list()``,
``blk_mq_delay_kick_requeue_list()``, ``blk_mq_rq_timed_out()``,
``blk_mq_req_expired()``, ``blk_mq_check_expired()``,
``blk_mq_handle_expired()``, ``blk_mq_timeout_work()``,
``blk_abort_request()``, ``blk_rq_timeout()``, and ``blk_add_timer()``.

Rust owns requeue reset and insertion order, work-list selection, rolling
timeout scan admission, callback results, earliest-deadline tracking, timer
replacement, queue cleanup, abort ordering, and timeout clamping. C retains
layouts, 52 narrow helpers, list, lock, queue, tag iterator, workqueue, timer,
RCU, reference, and diagnostic primitives, original export metadata, and
complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all thirteen production entries. Their C objects define none of the
entries. Fallback, non-direct KASAN, and C-only retain all thirteen complete
implementations. C-only has no Rust migration object. The object audit
confirms 104 non-empty production-entry disassemblies with 4238 combined
instructions, 260 helper definitions with 2905 combined instructions, and
28 Rust KUnit control definitions with 473 combined instructions.
Helper and control definitions remain isolated to the declared native
classes, and every formal export class is preserved.

Native block throttle state
---------------------------

:doc:`native-wave7-block-throttle-state` directly defines
``throtl_pd_alloc()``, ``throtl_pd_init()``, ``throtl_pd_online()``,
``throtl_pd_offline()``, ``throtl_pd_free()``, ``tg_release()``,
``tg_update_carryover()``, ``tg_conf_updated()``, ``blk_throtl_init()``,
``throtl_pending_timer_fn()``, ``blk_throtl_dispatch_work_fn()``,
``blk_throtl_cancel_bios()``, ``__blk_throtl_bio()``, and
``blk_throtl_exit()``.

Rust owns throttle-group lifecycle, allocation rollback, inherited-rule
publication, carryover, configuration updates, queue activation and teardown,
service-tree order, BPS and IOPS charging, slice replenishment, dispatch
timing, timer and work progression, cancellation order, and final release.
C retains layouts, 86 narrow helpers, list, tree, lock, reference, timer,
workqueue, allocator, bio, time, arithmetic, and diagnostic primitives,
original export metadata, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all fourteen production entries. Their C objects define none of the
entries. Fallback, non-direct KASAN, and C-only retain all fourteen complete
implementations. C-only has no Rust migration object. The object audit
confirms 112 non-empty production-entry disassemblies with 14564 combined
instructions, 430 helper definitions with 10760 combined instructions, and
28 Rust KUnit control definitions with 485 combined instructions.
Helper and control definitions remain isolated to the declared native
classes, and every formal export class is preserved.

Native gendisk lifecycle state
------------------------------

:doc:`native-wave7-gendisk-lifecycle-state` directly defines
``__alloc_disk_node()``, ``__blk_alloc_disk()``, ``add_disk_final()``,
``__add_disk()``, ``add_disk_fwnode()``, ``device_add_disk()``,
``blk_report_disk_dead()``, ``__blk_mark_disk_dead()``,
``blk_mark_disk_dead()``, ``__del_gendisk()``, ``disable_elv_switch()``,
``del_gendisk()``, ``disk_release()``, and ``put_disk()``.

Rust owns allocation and rollback order, extended-minor publication,
registration rollback, hidden and visible publication, partition death
reporting, removal ordering, queue drain and freeze decisions, elevator
switch serialization, queue ownership cleanup, reference release, and final
cleanup. C retains layouts, 106 narrow helpers, allocation, reference,
xarray, lock, device-model, sysfs, backing-device, block, callback, and
diagnostic primitives, original export metadata, and complete fallback
bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all fourteen production entries. Their C objects define none of the
entries and retain exactly 106 helpers. Fallback, non-direct KASAN, and
C-only retain all fourteen complete source implementations and no helper or
control. C-only has no Rust migration object. Four entries keep ordinary
exports and two entries keep GPL-only exports. The other eight entries, all
106 helpers, and seven Rust KUnit controls remain unexported.

The object audit confirms 112 non-empty production-entry disassemblies with
6256 combined instructions, 530 helper definitions with 5129 combined
instructions, and 28 Rust KUnit control definitions with 605 combined
instructions. Export-class probes across Native, Fallback, and Production
resolve four ordinary and two GPL-only exports, reject GPL-only symbols in
proprietary modules, and reject every unexported entry, helper, and control.

Native component framework state
--------------------------------

:doc:`native-wave7-component-framework-state` directly defines
``component_compare_of()``, ``component_release_of()``,
``component_compare_dev()``, ``component_compare_dev_name()``,
``component_match_add_release()``, ``component_match_add_typed()``,
``component_master_add_with_match()``, ``component_master_del()``,
``component_master_is_bound()``, ``component_unbind_all()``,
``component_bind_all()``, ``component_add_typed()``, ``component_add()``,
and ``component_del()``.

Rust owns match allocation, growth, callback release, and array release,
aggregate and component publication, lookup, duplicate admission, devres group
ordering, forward bind, reverse unbind, partial-bind rollback, forced removal,
and final cleanup. C retains layouts, 49 narrow helpers, entity lists, the
recursive mutex, allocator, devres, device-model, callback, debugfs, logging,
and export primitives, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all fourteen production entries. Their C objects define none of the
entries and retain exactly 49 helpers. Fallback, non-direct KASAN, and C-only
retain all fourteen complete source implementations and no helper or control.
C-only has no Rust migration object. Two entries keep ordinary exports and
twelve keep GPL-only exports. All 49 helpers, seven Rust KUnit controls, and
the unexported ``component_match_devres_release()`` callback remain local.

The object audit confirms 112 non-empty production-entry disassemblies with
7161 combined instructions, 245 helper definitions with 2789 combined
instructions, 28 Rust KUnit control definitions with 509 combined
instructions, and five callback definitions with 148 combined instructions.
Export-class probes across Native, Fallback, and Production resolve two
ordinary and twelve GPL-only exports, allow a proprietary module to use both
ordinary exports, and reject the callback, every helper, and every control.

Native generic power-domain state
---------------------------------

:doc:`native-wave7-power-domain-state` directly defines
``pm_genpd_add_device()``, ``pm_genpd_remove_device()``,
``pm_genpd_add_subdomain()``, ``pm_genpd_remove_subdomain()``,
``pm_genpd_remove()``, ``dev_pm_genpd_set_next_wakeup()``,
``dev_pm_genpd_get_next_hrtimer()``, ``dev_pm_genpd_synced_poweroff()``,
``dev_pm_genpd_set_hwmode()``, ``dev_pm_genpd_get_hwmode()``,
``dev_pm_genpd_rpm_always_on()``, ``dev_pm_genpd_is_on()``,
``dev_pm_genpd_suspend()``, and ``dev_pm_genpd_resume()``.

Rust owns device admission and rollback, attach and detach ordering, CPU-mask
propagation, device and subdomain counters, link publication, hierarchy
removal, hardware-mode cache rollback, wakeup and runtime always-on
publication, and synchronous parent-before-child transitions. C retains
shared layouts, lock selection, list and atomic primitives, allocation,
device-model and OPP integration, callback dispatch, debugfs, workqueues,
logging, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all fourteen production entries. Their C objects define none of the
entries and retain exactly 55 helpers. Fallback, non-direct KASAN, and C-only
retain all fourteen complete source implementations and no helper, bridge, or
control. C-only has no Rust migration object. All fourteen entries keep
GPL-only exports. All 55 helpers, seven Rust internal bridges, seven Rust
KUnit controls, and the KUnit-only C bridge remain local.

The object audit confirms 112 non-empty production-entry disassemblies with
7311 combined instructions, 275 helper definitions with 4343 combined
instructions, 28 Rust KUnit control definitions with 505 combined
instructions, 35 Rust bridge definitions with 409 combined instructions, and
four KUnit C bridge definitions with 89 combined instructions.

Export-class probes across Native, Fallback, and Production resolve fourteen
GPL-only exports and no ordinary exports. GPL modules resolve and use all
fourteen entries. Proprietary modules reject every GPL-only entry and resolve
no ordinary entry. Probes for all seven bridges, all 55 helpers, and all seven
controls are rejected. Every formal ``vmlinux.symvers`` preserves the fourteen
GPL-only exports and contains no helper, bridge, control, or KUnit bridge.

Native device uevent state
--------------------------

:doc:`native-wave7-device-uevent-state` directly defines
``kobject_uevent_env()``, ``kobject_uevent()``, ``kobject_synth_uevent()``,
``dev_uevent_filter()``, ``dev_uevent_name()``, and ``dev_uevent()``.

Rust owns kset lookup, suppression and filtering, subsystem selection,
environment assembly and caller insertion, add and remove flags, modalias
removal, sequence publication, network and usermode-helper selection,
synthetic action and argument parsing, device callback ordering, and cleanup.
C retains shared layouts and field access, allocation, variadic formatting,
raw state and atomics, namespace access, netlink and helper delivery,
device-model and callback ABI, OF dispatch, logging, and complete fallback
bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all six production entries. Their C objects define none of the entries
and retain exactly 83 helpers. Fallback, non-direct KASAN, and C-only retain
all six complete source implementations and no helper, control, or KUnit
bridge. C-only has no Rust migration object. Both public kobject entries keep
GPL-only exports. The synthetic entry, all three device callback entries, all
83 helpers, all nine Rust KUnit controls, and both KUnit-only C bridges remain
local.

The object audit confirms 48 non-empty production-entry disassemblies with
5839 combined instructions, 415 helper definitions with 3990 instructions,
36 Rust KUnit control definitions with 513 instructions, and eight KUnit-only
C bridge definitions with 29 instructions. Helper, control, and bridge
definitions remain isolated to the declared native and KUnit classes, and
every formal export class is preserved.

Twenty-one external-module probes across Native, Fallback, and Production
allow GPL modules to resolve both GPL-only exports and reject proprietary use.
They also reject the four unexported entries, all 83 helpers, and all nine
controls. Every formal ``vmlinux.symvers`` contains only the two GPL-only
package exports.

Native firmware loader state
----------------------------

:doc:`native-wave7-firmware-load-state` directly defines 30 firmware-loader
state entries. Rust owns state initialization, reads, writes, completion, and
wait-result selection; lookup admission and duplicate references; cache-list
publication and final release order; assignment rollback; batched and pending
abort propagation; fallback admission; usermode-helper lock ordering; sysfs
publication and cleanup; and timeout restoration.

C retains the shared private layouts, cache and global locks, completion waits,
lists, references, allocation and deallocation, paged buffers, filesystem and
device-model operations, usermode-helper calls, security callbacks, logging,
diagnostics, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all 30 entries. Their C objects define none of the entries and retain
exactly 79 helpers. Fallback, non-direct KASAN, and C-only retain all 30
complete source implementations and no helper, control, or KUnit bridge.
C-only has no Rust migration object. All 30 entries, 79 helpers, eight Rust
KUnit controls, and ten KUnit-only C bridges remain local.

The object audit confirms 240 non-empty production-entry disassemblies with
7911 instructions, 395 helper definitions with 3612 instructions, 32 Rust
control definitions with 540 instructions, and 40 KUnit-only C bridge
definitions with 352 instructions. Helper, control, and bridge definitions
remain isolated to the declared native and KUnit classes.

Twenty-four external-module probes across Native, Fallback, and Production
reject both proprietary and GPL modules for every package entry, helper,
control, and bridge. Every formal ``vmlinux.symvers`` contains no package
export.

Native device attribute-group state
-----------------------------------

:doc:`native-wave7-device-attribute-group-state` directly defines 19 sysfs
and device attribute-group state entries. Rust owns visibility callback
selection, attribute and binary admission, permission masking, ordered file
creation, update replacement, named directory publication and removal, batch
rollback, merge rollback, device group order, special attribute order,
managed-resource ownership, and final release.

C retains shared group, attribute, binary-attribute, kobject, kernfs, device,
devres, and callback layouts. C also retains ownership lookup, kernfs and
sysfs file primitives, allocation and reference operations, ACPI
physical-location acquisition, diagnostics, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all 19 entries. Their C objects define none of the entries and retain
51 helpers: 29 in ``fs/sysfs/group.o`` and 22 in ``drivers/base/core.o``.
Fallback, non-direct KASAN, and C-only retain all 19 complete implementations.
C-only has no Rust migration object. All 11 public exports remain GPL-only.
All eight internal entries, 51 helpers, eight Rust KUnit controls, and one
KUnit-only C bridge remain unexported.

The package preserves the header inline bodies of ``device_add_group()`` and
``device_remove_group()`` as module ABI projections. They call the native
group-list entries and do not own state.

The object audit confirms 209 non-empty production-entry disassemblies with
17085 instructions, 255 helper definitions with 2019 instructions, 32 Rust
control definitions with 286 instructions, and seven KUnit-only C bridge
definitions with 22 instructions. Helper, control, and bridge definitions
remain isolated to the declared native, fallback-test, C-only-test, and
KASAN-test classes.

Thirty external-module probes across Native, Fallback, and Production allow
GPL modules to resolve the 11 public entries, reject proprietary use, and
reject both GPL and proprietary modules for the eight internal entries, 51
helpers, eight controls, and one bridge.

Native driver asynchronous-probe state
--------------------------------------

:doc:`native-wave7-driver-async-probe-state` directly defines ten
asynchronous-probe state entries. Rust owns boot-option policy, driver
admission, synchronous and asynchronous scans, async-slot publication,
occupied and stale-device rejection, scheduling-failure retry, device,
runtime-PM, scheduler, and subsystem reference ownership, completion order,
and device-lock release.

C retains shared device, driver-private, device-private, subsystem, module,
and callback layouts. C also retains locks, references, bus iteration, match
and probe callbacks, deferred admission, runtime PM, asynchronous scheduling,
diagnostics, and complete fallback bodies.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all ten entries. Their C objects define none of the entries and retain
exactly 42 helpers. Fallback, non-direct KASAN, and C-only retain all ten
complete source implementations and no helper, control, or KUnit bridge.
C-only has no Rust migration object. Both public entries remain GPL-only.
All eight internal entries, 42 helpers, eight Rust controls, and one KUnit
bridge remain local.

The object audit confirms 110 non-empty production-entry disassemblies with
7519 instructions, 210 helper definitions with 1819 instructions, 32 Rust
control definitions with 249 instructions, and seven KUnit-only C bridge
definitions with 673 instructions. Helper, control, and bridge definitions
remain isolated to the declared native, fallback-test, C-only-test, and
KASAN-test classes.

Thirty external-module probes across Native, Fallback, and Production allow
GPL modules to resolve the two public entries, reject proprietary use, and
reject both GPL and proprietary modules for the eight internal entries, 42
helpers, eight controls, and one bridge. Every formal ``vmlinux.symvers``
contains only the two GPL-only package exports.

Native epoll watch state
------------------------

:doc:`native-wave7-epoll-watch-state` directly defines ten eventpoll watch
state entries. Rust owns descriptor acquisition, duplicate and missing lookup,
ADD/DEL/MOD selection, exclusive validation, quota and attachment rollback,
poll-hook installation, initial and modified readiness publication,
wakeup-source lifetime, watched-file cleanup loops, two-pass eventpoll
teardown, final-reference decisions, and final release order.

C retains shared eventpoll, epitem, wait-entry, queue-anchor, control-context,
and poll-queue layouts. C also retains descriptor, file, poll, nested
topology, RB-tree, list, lock, sequence, reference, RCU, allocator,
waitqueue, wakeup-source, PM, diagnostic, and complete fallback boundaries.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all ten entries. Their C objects define none of the entries and retain
exactly 61 helpers. Fallback, non-direct KASAN, and C-only retain all ten
complete implementations and no helper, control, or KUnit bridge. C-only has
no Rust migration object. All ten entries remain unexported.

The object audit confirms 80 non-empty production-entry disassemblies with
9736 instructions, 305 helper definitions with 6695 instructions, 16 Rust
control definitions with 173 instructions, and four KUnit-only C bridge
definitions with 752 instructions. Helper, control, and bridge definitions
remain isolated to the declared direct and auxiliary test classes.

Twenty-four external-module probes across Native, Fallback, and Production
reject both GPL and proprietary modules for the ten unexported entries, 61
helpers, four controls, and one bridge. Every formal ``vmlinux.symvers``
contains no package export.

Native usermode-helper state
----------------------------

:doc:`native-wave7-usermode-helper-state` directly defines sixteen
usermode-helper state entries. Rust owns request setup and static-path
selection, null and empty path admission, running-helper admission and final
release, disable-depth publication and timeout rollback, read-lock retry and
timeout retention, wait-mode selection, completion ownership, killable
recovery, work dispatch, synchronous process waiting, asynchronous signal,
umask, nice, credential, init-callback, initramfs, exec, result, and exit
order, final cleanup, and monotonic capability-mask intersection.

C retains shared request, credential, workqueue, completion, rwsem,
waitqueue, and sysctl layouts. C also retains allocation, callback ABI,
workqueue, user-mode-thread, kernel-wait, signal-action, current-task,
credential, initramfs, exec, exit, lock, waitqueue, scheduler, freezer,
timeout, atomic, completion, memory-barrier, exchange, wakeup, sysctl
parsing, capability-check, static-path, diagnostic, export, early-init
registration, and complete fallback boundaries.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all sixteen entries. Their C objects define none of the entries and
retain exactly 58 helpers. Fallback, non-direct KASAN, and C-only retain all
sixteen complete implementations and no helper, control, or KUnit bridge.
C-only has no Rust migration object. Three public request entries are
ordinary exports, three public read-lock entries are GPL-only, and ten
internal entries remain unexported. ``init_umh_sysctls()`` remains an
early-initcall registration adapter whose table handler is a direct Rust
entry.

The final object and external-module audits verify every direct definition,
isolated helper, control, and bridge instance, the exact three ordinary and
three GPL-only classes, and rejection of both module licenses for all ten
internal entries, 58 helpers, four controls, and one bridge.

Native key lifecycle state
--------------------------

:doc:`native-wave7-key-lifecycle-state` directly defines thirteen key
lifecycle entries. Rust owns quota reservation and rollback, serial lookup and
reference admission, preparse and type-callback order, construction
serialization, positive and negative state publication, keyring restriction
and edit commit order, notification, authorization invalidation, expiry and GC
scheduling, create/update selection, update publication, timeout, revocation,
invalidation, generic payload transfer, final reference accounting, and final
graveyard cleanup.

C retains randomized and shared key, key-user, key-type, preparse,
restriction, index-key, assoc-array-edit, RB-tree, list, and GC layouts. C
also retains allocation, type registry, keyring edits, permissions, LSM and
type callbacks, diagnostics, export metadata, locks, references, trees,
timers, workqueues, GC scanning and reaping, and complete fallback boundaries.

The Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all thirteen entries. Their C objects define none of the entries and
retain exactly 94 helpers. Fallback, non-direct KASAN, and C-only retain all
thirteen complete implementations and no helper or control. C-only has no
Rust migration object. Eleven lifecycle entries remain ordinary exports,
``key_set_timeout()`` remains GPL-only, and ``key_gc_unused_keys()`` remains
unexported.

The object audit confirms 104 production-entry instances with 6739
instructions, 470 helper instances with 4753 instructions, 20 isolated Rust
control instances with 290 instructions, and four focused KUnit object
instances with 29032 instructions. Thirty-six external-module probes across
Native, Fallback, and Production resolve the eleven ordinary and one GPL-only
lifecycle entries under the existing export classes and reject both license
classes for ``key_gc_unused_keys()``, all 94 helpers, and five controls.
Every formal ``vmlinux.symvers`` contains exactly eleven ordinary and one
GPL-only package exports and no internal entry, helper, or control.
