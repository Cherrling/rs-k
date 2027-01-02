.. SPDX-License-Identifier: GPL-2.0

Native Rust port coverage ledger
================================

Purpose
-------

This page records the authoritative production ownership of the native Rust
port. It distinguishes complete native components from earlier migrations
that still use a C entry-point adapter. It also records justified C and
assembly boundaries and the work that remains.

Status definitions
------------------

``migrated``
  Rust owns the complete production component or closed subsystem boundary.
  Rust defines the public production entry points. The native build excludes
  the corresponding C implementation.

``boundary-retained``
  C or assembly owns a named type layout, ABI contract, architecture
  primitive, boot entry, or other shared boundary. The entry includes the
  reason and review condition.

``pending``
  The scope is not yet native Rust, or an earlier Rust algorithm still uses a
  C ABI adapter. A pending item does not count as complete.

``complete``
  A non-production prerequisite has met all of its artifacts and checks. This
  status makes no production ownership claim.

Migrated components
-------------------

Lock-less lists
  Status: ``migrated``.

  Evidence: :doc:`native-llist`.

  Rust defines ``llist_del_first()``, ``llist_del_first_this()``, and
  ``llist_reverse_order()``. The native build contains no C implementation or
  C ABI adapter for those operations.

Klist entry operations
  Status: ``migrated``.

  Evidence: :doc:`native-klist`.

  Rust defines the eleven public GPL symbols for insertion, deletion,
  attachment state, and iteration. The native C file retains list
  initialization, blocking removal, and the shared wakeup callback.

Object pool ring and lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-objpool`,
  :doc:`native-wave5-object-pool-state-ownership`.

  Rust directly defines all six public GPL entries. They are
  ``objpool_pop()``, ``objpool_push()``, ``objpool_init()``,
  ``objpool_free()``, ``objpool_drop()``, and ``objpool_fini()``. Rust owns
  validation, alignment, capacity, CPU object distribution, slot
  initialization callbacks, partial-failure cleanup, reference-count
  conversion, forced release, ring traversal, sequence transitions,
  reserved-entry publication, drain-and-release selection, and final cleanup
  callback selection. C retains the packed layouts, IRQ state, current CPU
  identity, CPU topology and allocation primitives, diagnostics, and
  refcount atomics. The native C object retains only the helper boundary. C
  fallback and C-only configurations retain the complete implementation.

  Test: Ten Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep
  KUnit boots passed 8 of 8 cases at SMP1 and SMP4. Native, fallback, and
  C-only SMP4 stress runs completed ten cases with zero allocation
  differences. The adjacent rethook and kprobes suite passed 7 of 7 cases.
  External modules referenced all six entries in the three build classes.
  Native imported all six GPL symbols. Fallback and C-only imported the four
  out-of-line symbols and compiled pop and push inline.

DMA coherent pool state machine
  Status: ``migrated``.

  Evidence: :doc:`native-dmapool`.

  Rust directly defines ``dma_pool_create_node()``, ``dma_pool_destroy()``,
  ``dma_pool_alloc()``, ``dma_pool_free()``, ``dmam_pool_create()``, and
  ``dmam_pool_destroy()``. Rust owns validation, alignment and boundary
  arithmetic, page and block state, free-list ordering, busy handling, and
  managed-device release policy. The native C object retains only the shared
  layout access, coherent DMA allocation, mutex and spinlock primitives,
  sysfs and diagnostics, device-resource primitives, and ordinary export
  metadata. C fallback and C-only configurations retain the complete
  implementation.

  Test: All nine native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  boot runs passed 6 of 6 cases. Native, fallback, and C-only each ran at one
  and four virtual CPUs. The four-worker concurrent case completed 4000
  allocation and release cycles. Adjacent root and platform device-resource
  suites passed 10 of 10 cases, and the existing timing module completed
  module post-processing.

Reference counting
  Status: ``migrated``.

  Evidence: :doc:`refcount`,
  :doc:`native-wave5-refcount-fastpath-state`.

  Rust directly defines fourteen production entries. They cover basic state
  stores, release publication, atomic observation, increment, decrement,
  saturation, limited acquire, and conditional locking. Rust owns every state
  store and transition, publication and observation ordering, saturation,
  use-after-free, overflow, limit, and held-lock decision. C retains the
  shared layout and saturation encoding, architecture atomics and barriers,
  mutex and spinlock primitives, warning sites, and the original ordinary
  export classes. C fallback configurations retain the complete
  implementation.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  SMP1 and SMP4 with 9 of 9 cases. The native SMP4 image also passed 40
  adjacent cases. All fourteen entries use ordinary exports.

Per-CPU reference lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-percpu-refcount`,
  :doc:`native-wave5-percpu-ref-state-ownership`.

  Rust directly defines seventeen production entries. They cover get, tryget,
  put, initialization, mode switching, kill, exit, zero testing,
  reinitialization, and resurrection. Rust owns mode selection, live
  admission, final-release callback selection, every lifecycle transition,
  initial count, RCU confirmation, and resurrection. C retains the shared
  layout and flags, allocation, locking, RCU read sections, per-CPU
  arithmetic, atomic-long operations, and diagnostic helpers. C fallback
  configurations retain the complete implementation.

  Test: Native, per-CPU fallback, C-only, KASAN, and PREEMPT_RT with lockdep
  passed SMP1 and SMP4 with 8 of 8 cases. The native SMP4 image also passed 44
  adjacent cases. Nine lifecycle entries retain GPL exports, and eight
  formerly inline state entries use ordinary exports.

Lockref operations
  Status: ``migrated``.

  Evidence: :doc:`native-lockref`,
  :doc:`native-wave5-lockref-kref-state-ownership`.

  Rust directly defines nine production entries. They cover initialization,
  dead and zero classification, increment, decrement, dead transition, and
  conditional locking. Rust owns the initial count, every state transition,
  live admission, and fallback selection. C retains the packed layout,
  architecture compare-exchange, spinlock initialization and operations,
  diagnostics, and ordinary export metadata. C fallback and C-only
  configurations retain the complete implementation.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  SMP1 and SMP4 with 6 of 6 lockref cases. The same ten boots also passed all
  four audited kref cases. All nine lockref and seven kref entries use
  ordinary exports.

Kref lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-kref`.

  Rust defines the seven public ``kref_*`` functions. Rust owns
  initialization, reference reads and increments, conditional increments,
  final-reference detection, and release callback dispatch. The native C
  object retains only their ordinary export metadata. C also retains the
  embedded refcount layout, compile-time initializer, mutex and spinlock
  operations, and callback ABI. C fallback configurations retain the complete
  inline implementation. All 14 kref KUnit boots passed 4 of 4 cases, the
  native SMP4 adjacent suites passed 22 of 22 cases, and native, fallback,
  and C-only module builds passed modpost.

Decrement-and-lock protocols
  Status: ``migrated``.

  Evidence: :doc:`native-dec-and-lock`.

  Rust directly defines the five public spinlock, IRQ-save, raw-lock, and
  mutex variants. Rust owns the fast decrement, lock-backed slow path, second
  decrement, and held-lock result. C retains architecture atomics, lock and
  IRQ primitives, and ordinary export metadata. C fallback configurations
  retain the complete implementations. All 16 direct-entry KUnit runs and the
  adjacent mutex, rwlock, and lockref regressions passed.

Completion state machine
  Status: ``migrated``.

  Evidence: :doc:`completion`,
  :doc:`native-wave5-completion-state-ownership`.

  Rust directly defines the eighteen public completion construction, reset,
  ordering, wait, timeout, signal-aware, and non-blocking entry points. Rust
  owns initial and reset count stores, construction order, ordering hook
  selection, count transitions, waiter loops, timeout and signal results,
  broadcast saturation, and non-blocking consumption. C retains task,
  scheduler, signal, raw-lock, simple-wait, ordering primitive, and ordinary
  export boundaries. C fallback and C-only configurations retain the complete
  implementations.

  Test: Twelve focused boots passed 7 of 7 cases. Native SMP4 passed three
  consecutive runs. Native adjacent suites passed 51 cases. KASAN and
  PREEMPT_RT with lockdep each passed 59 adjacent cases. A proprietary module
  imported all four newly out-of-line state entries in the three native build
  classes.

Counting semaphore state machine
  Status: ``migrated``.

  Evidence: :doc:`semaphore`.

  Rust directly defines the six public semaphore acquisition, trylock,
  timeout, and release entry points. It also defines ``sema_init()`` and the
  internal ``sem_last_holder()`` accessor. Rust owns count and holder
  construction, contract selection for the holder read, every count
  transition, positive-count fast path, FIFO waiter insertion and removal,
  signal and timeout result, direct handoff, and wake selection decision. C
  retains the shared layout, raw-spinlock and lockdep construction, atomic
  holder reads, task state, signal predicates, scheduling, intrusive list and
  wake queue primitives, hung-task and trace accounting, sleep-context
  assertion, and export metadata. C fallback and C-only configurations retain
  the complete implementations. Ten KUnit boots passed 7 of 7 cases, the
  native and KASAN adjacent lock and wait suites passed 73 and 81 cases, and
  the non-GPL module ABI test imported the Rust initializer.

Mutex protocol and public entries
  Status: ``migrated``.

  Evidence: :doc:`mutex`,
  :doc:`native-wave5-mutex-owner-state`,
  :doc:`native-wave5-ww-mutex-state`.

  Rust directly defines seventeen non-debug initialization, query, lock,
  trylock, I/O wait, unlock, and wait/wound entry points. With
  ``CONFIG_DEBUG_LOCK_ALLOC`` it defines eighteen nested and nest-lock
  entries. With ``CONFIG_DEBUG_MUTEXES`` it also defines
  ``mutex_destroy()`` and ``__devm_mutex_init()``. Rust owns owner encoding,
  wound/wait base and context construction, initial state order, lockdep
  selection, debug destruction, managed-device callback selection,
  registration rollback, fast acquisition and release, contention trylock,
  wait/wound context checks, handoff requests, direct pickup, slow-path
  selection, and slow-unlock state preparation. C retains the shared layouts,
  atomics and memory ordering, lockdep and lock-stat delivery, tracing, debug
  validation, optimistic spinning, intrusive waiters, task state, scheduling,
  wakeups, scheduler proxy policy, wait/wound ordering, and ordinary export
  metadata. C fallback configurations retain the complete entry
  implementations. The final eight focused boots passed 90 of 90 cases.

Read-write semaphore state machine and public entries
  Status: ``migrated``.

  Evidence: :doc:`rwsem`.

  Rust directly defines the seventeen ordinary initialization, state query,
  assertion, lock, trylock, unlock, and downgrade entry points. With
  ``CONFIG_DEBUG_LOCK_ALLOC`` it also defines the seven nested and
  anonymous-owner entries. Rust owns fast and slow path selection, reader and
  writer count transitions, reader stealing, writer handoff requests, owner
  encoding, held and writer state selection, assertion mode selection,
  contention selection, error results, and release wake decisions. C retains
  the shared layout, atomics and memory ordering, preemption control,
  intrusive waiters, optimistic spinning, scheduling, wake queues, lockdep
  and lock-stat delivery, diagnostics, and ordinary export metadata. C
  fallback configurations retain the complete entry implementations.

Queued read-write spinlock state machine and public entries
  Status: ``migrated``.

  Evidence: :doc:`rwlock`.

  Rust directly defines the four public trylock and unlock entries, the two
  internal fast-path entries used by the inline lock API, and the two public
  slow-path entries. Rust owns reader and writer fast acquisition,
  non-blocking acquisition, provisional count handling, writer waiting and
  handoff, slow-path count transitions, and unlock transitions. C retains the
  shared layout, atomics and memory ordering, architecture wait queue lock,
  interrupt-context detection, tracing, preemption and lockdep wrappers, and
  ordinary non-GPL export metadata. The Rust slow paths remain in
  ``.spinlock.text``. C fallback and C-only configurations retain the
  complete implementations.

Simple wait queue state machine
  Status: ``migrated``.

  Evidence: :doc:`swait`,
  :doc:`native-wave5-waitqueue-swait-rcuwait-state`.

  Rust directly defines twelve production initialization, wake, preparation,
  active-query, signal, and completion entry points. Rust owns queue
  membership, lockless activity, barrier-synchronized sleeper observation,
  FIFO wake selection, bounded wake-all traversal, task-state ordering,
  signal rejection, cleanup, and internal locked wake-all decisions. C
  retains the shared layouts and construction macros, raw lock and list
  helpers, task, signal, and scheduler primitives, and the original export
  classes. C fallback configurations retain the complete implementations.
  Five configurations passed SMP1 and SMP4 with 6 of 6 cases. The module ABI
  test imported all nine ordinary exports.

Wait queue state machine
  Status: ``migrated``.

  Evidence: :doc:`waitqueue`,
  :doc:`native-wave5-waitqueue-swait-rcuwait-state`.

  Rust directly defines all 30 public and internal wake, state-query,
  entry-construction, insertion, preparation, signal, completion, woken, and
  locked-wait entry points. Rust owns entry ordering, single-entry
  classification, barrier-synchronized observation, callback selection,
  autoremove and woken transitions, signal rejection, task-state ordering,
  finish cleanup, callback traversal, exclusive accounting, wake variants,
  and POLLFREE traversal. C retains the shared layouts, locking, intrusive
  list, scheduler, signal, barrier, poll, task, and timeout primitives, plus
  ordinary export metadata. C fallback configurations retain the complete
  implementation. Five configurations passed SMP1 and SMP4 with 19 of 19
  cases. The module ABI test imported all 21 ordinary exports.

Bit and variable wait state machine
  Status: ``migrated``.

  Evidence: :doc:`wait-bit`.

  Rust directly defines all 15 exported bit, variable, queue-selection,
  callback, and scheduler wait entries. Rust owns queue selection, key
  matching, wait construction, normal and locked wait loops, action results,
  deadlines, variable initialization, wake submission, and scheduler action
  decisions. C retains the shared layouts and table, hashing, atomic bit
  operations, task and jiffies reads, scheduler and signal primitives, and
  ordinary export metadata. C fallback configurations retain the complete
  implementation.

RCU wait lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-rcuwait`.

  Rust directly defines the five public initialization, activity,
  publication, completion, and wake entry points. Rust also owns the
  condition, signal, timeout, scheduling, and cleanup decisions behind the
  three internal wait helpers. C retains the shared layout, caller condition
  expansion, low-level RCU, task-state, signal, scheduler, and wake helpers,
  and the original export classes. C fallback configurations retain the
  complete inline and out-of-line implementations. All 20 final KUnit boots
  passed 8 of 8 cases, the adjacent SMP4 suites passed 23 of 23 cases, and
  the module ABI test linked all eight symbols. The Wave 5 state package
  audited all five production entries and confirmed that Rust defines each
  body directly. Native builds contain no C forwarding wrapper.

Closure reference and wait lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-closure`,
  :doc:`native-wave5-closure-state-ownership`.

  Rust directly defines sixteen production entries. They cover state
  observation, stopped-state removal, unconditional and conditional
  acquisition, normal and stack construction, reference release and wait,
  wake, synchronous retirement, timeout, and debug registration. Rust owns
  initial and release-ordered stack counts, parent acquisition, running-state
  removal, guard validation, wait-list ordering, callback rescheduling,
  destructor and parent release, synchronous handoff, and timeout rollback.
  C retains the shared layout, atomic and barrier primitives, whole-layout
  clearing, lock-less lists, workqueue queuing, task-state and scheduler
  operations, debug storage, diagnostics, and ordinary export metadata. C
  fallback and C-only configurations retain the complete implementation.

  Test: Native debug, fallback debug, C-only debug, KASAN debug, and
  PREEMPT_RT with lockdep passed SMP1 and SMP4 with 12 of 12 cases. The ten
  boots passed 120 focused cases. Native SMP4 adjacent suites passed 126
  cases. All sixteen entries use ordinary exports.

Task work queues
  Status: ``migrated``.

  Evidence: :doc:`native-task-work`,
  :doc:`native-wave5-task-work-state-ownership`.

  Rust directly defines all eight public callback initialization, pending,
  enqueue, cancellation, exit dispatch, and drain entries. Rust owns LIFO
  publication, cancellation matching, exit-sentinel sealing, queue
  detachment, callback dispatch, and reentrant draining. C retains task
  fields, the task PI lock, compare-exchange primitives, notification flags,
  diagnostics, IRQ work, and scheduler progress. The five queue entries remain
  unexported and the three inline replacements use ordinary exports. C
  fallback and C-only configurations retain the complete implementations.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  SMP1 and SMP4 with 62 focused cases. Native SMP4 adjacent suites passed 54
  cases.

Native PID allocation
  Status: ``migrated``.

  Evidence: :doc:`pid-allocation`.

  Rust directly defines the production ``alloc_pid()`` entry. Rust owns
  set_tid validation, namespace traversal, IDR allocation, retry selection,
  error mapping, partial-failure rollback, publication, and pidfs failure
  handling. C retains the shared PID and namespace layouts, cache allocation,
  IDR primitives, locks, capability checks, namespace references, and pidfs
  insertion. The entry remains unexported. C fallback and C-only
  configurations retain the complete implementation.

  Test: Native completed three SMP4 and one SMP1 boot with all eight focused
  cases passing. Fallback and C-only each passed six cases at SMP4 and SMP1.
  KASAN, lockdep, and PREEMPT_RT each passed all eight cases at SMP4 and SMP1.
  All focused logs are free of failures and diagnostics. The native SMP4
  adjacent PID lifecycle, association, number, task release, signal exit, and
  task exit notification suites passed 22 of 22 cases.

  Symbol inspection shows that native ``rust/kernel.o`` defines ``alloc_pid``
  and native ``kernel/pid.o`` defines no implementation. The linked image has
  one ``alloc_pid`` definition, no ``rust_pid_alloc`` wrapper, no export
  entry, and no unresolved symbol.

  The production Clippy build produced ``bzImage`` and modules. Its four-vCPU
  KVM boot reached the expected missing-root-filesystem panic without an
  unexpected diagnostic. A second production build disabled
  ``CONFIG_PID_NS``, retained the Rust definition, and reached the same
  expected panic.

  Risk: A wrong validation, retry, rollback, publication, or namespace count
  transition can leak an ID, expose a partial PID, or return the wrong error.
  The exit condition is one production definition in every configuration
  class, preserved error-pointer semantics, and a clean focused and adjacent
  matrix.

Native PID task association
  Status: ``migrated``.

  Evidence: :doc:`pid-association`.

  Rust directly defines the production ``attach_pid()``, ``detach_pid()``,
  ``change_pid()``, ``exchange_tids()``, and ``transfer_pid()`` entries.
  Rust owns attachment ordering, detachment and replacement transitions,
  orphan scanning and stash decisions, TID exchange updates, and transfer
  warnings. C retains the shared task and PID layouts, task-list locking,
  lockdep assertions, RCU list operations, task PID slot access, PID number
  reads, and diagnostics. All five entries remain unexported. C fallback and
  C-only configurations retain the complete implementation.

  Test: Native completed three SMP4 and one SMP1 boot with all five focused
  cases passing. Fallback and C-only each passed five cases at SMP4 and SMP1.
  KASAN, lockdep, and PREEMPT_RT each passed all five cases at SMP4 and SMP1.
  All focused logs are free of failures and diagnostics. The native SMP4
  adjacent PID lifecycle, allocation, number, task release, signal exit, and
  task exit notification suites passed 25 of 25 cases.

  Symbol inspection shows that native ``rust/kernel.o`` defines all five
  entries and native ``kernel/pid.o`` defines none. The linked image contains
  one definition of each entry, no ``rust_pid_*`` wrapper, no export entry,
  and no unresolved symbol.

  The production Clippy build produced ``bzImage`` and modules. Its four-vCPU
  KVM boot reached the expected missing-root-filesystem panic without an
  unexpected diagnostic. A second production build disabled
  ``CONFIG_PID_NS``, retained the same Rust entries, and reached the same
  expected panic.

  Risk: A wrong list operation, orphan decision, pointer update, or transfer
  order can expose a stale association, free a live PID, or lose a retained
  PID. The exit condition is one production definition in every
  configuration class, preserved unexported symbols, and a clean focused and
  adjacent matrix.

Native PID number resolution
  Status: ``migrated``.

  Evidence: :doc:`pid-number`.

  Rust directly defines the production ``pid_nr_ns()``, ``pid_vnr()``, and
  ``__task_pid_nr_ns()`` entries. Rust owns namespace-depth rejection,
  same-level namespace ownership, PID number selection, null handling, task
  PID type dispatch, and the current namespace fallback. C retains the shared
  PID and namespace layouts, task PID slot dereference, RCU read locking,
  current task retrieval, active namespace lookup, the non-GPL export
  metadata for ``__task_pid_nr_ns()``, and the fallback implementations.
  ``pid_nr_ns()`` and ``pid_vnr()`` remain GPL-only exports, while
  ``__task_pid_nr_ns()`` remains an ordinary export. C fallback and C-only
  configurations retain the complete implementation.

  Test: Native completed three SMP4 and one SMP1 boot with all four focused
  cases passing. Fallback and C-only each passed four cases at SMP4 and SMP1.
  KASAN, lockdep, and PREEMPT_RT each passed all four cases at SMP4 and SMP1.
  All focused logs are free of failures and relevant diagnostics. The native
  SMP4 adjacent PID lifecycle, allocation, association, number, task release,
  signal exit, and task exit notification suites passed 30 of 30 cases.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/pid.o`` defines none. The linked image contains
  one definition of each entry and no ``rust_pid_*`` wrapper or unresolved
  symbol. ``pid_nr_ns()`` and ``pid_vnr()`` remain GPL-only in
  ``Module.symvers``, while ``__task_pid_nr_ns()`` remains an ordinary export.

  The production Clippy build produced ``bzImage`` and modules. Its four-vCPU
  KVM boot reached the expected missing-root-filesystem panic without an
  unexpected diagnostic. A second production build disabled
  ``CONFIG_PID_NS``, retained the same Rust entries, and reached the same
  expected panic.

  Risk: A wrong namespace depth or ownership check can expose a PID number
  from another namespace. A missing RCU or lifetime guard can return a stale
  number. The exit condition is one production definition in every
  configuration class, preserved export metadata, and a clean focused and
  adjacent matrix.

Native PID lifecycle release
  Status: ``migrated``.

  Evidence: :doc:`pid-lifecycle`.

  Rust directly defines ``put_pid()``, ``free_pid()``, and ``free_pids()``.
  Rust owns the final-reference decision, pidfs and cache release order,
  namespace count transitions, child-reaper wake decisions, PID array
  traversal, and the deferred RCU release callback. C retains atomic
  reference operations, lock assertions, IDR and pidfs primitives, cache and
  namespace release helpers, and RCU queueing. ``put_pid()`` remains a
  GPL-only export, while ``free_pid()`` and ``free_pids()`` remain
  unexported. C fallback and C-only configurations retain the complete
  implementations.

  Test: Native completed three SMP4 and one SMP1 boot with all six focused
  cases passing. Fallback and C-only each passed four cases at SMP4 and SMP1.
  KASAN, lockdep, and PREEMPT_RT each passed all six cases at SMP4 and SMP1.
  All focused logs are free of failures and diagnostics. The native SMP4
  adjacent PID allocation, association, number, task release, signal exit,
  and task exit notification suites passed 24 of 24 cases.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/pid.o`` defines none. The linked image contains
  one definition of each entry, no ``rust_pid_*`` wrapper, and no unresolved
  symbol. ``put_pid()`` remains GPL-only in ``vmlinux.symvers``, while
  ``free_pid()`` and ``free_pids()`` have no export entry.

  The production Clippy build produced ``bzImage`` and modules. Its four-vCPU
  KVM boot reached the expected missing-root-filesystem panic without an
  unexpected diagnostic. A second production build disabled
  ``CONFIG_PID_NS``, retained the same Rust entries, and reached the same
  expected panic.

  Risk: A wrong reference decision, lock, namespace count, traversal, or
  release order can cause a use-after-free, leak a PID, or wake a stale child
  reaper. The exit condition is one production definition in every
  configuration class, preserved export metadata, and a clean pass of the
  focused and adjacent PID lifecycle matrices.

Zombie task release
  Status: ``migrated``.

  Evidence: :doc:`task-release`.

  Rust directly defines ``release_task()``. Rust owns release preparation,
  signal-structure statistics updates, PID and thread-list removal,
  sighand publication, group-leader notification, exit-code selection,
  zap-leader repetition, and final resource release ordering. C retains
  tasklist and signal locks, RCU and list operations, accounting reads, PID
  operations, subsystem cleanup, parent notification, architecture release
  hooks, and final task-reference release.

  Test: Native completed three SMP4 and one SMP1 boot with both focused
  cases passing. Fallback and C-only each passed SMP4 and SMP1. KASAN,
  lockdep, and PREEMPT_RT each passed SMP4 and SMP1. Every focused boot
  reported no failed case, BUG, warning, KASAN report, lockdep complaint,
  Oops, refcount report, or panic. Native adjacent signal-aware exit,
  task thread-group exit synchronization, and task exit notification suites
  also passed.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``release_task()`` and native ``kernel/exit.o`` contains only undefined
  references. The production image contains no ``rust_task_release`` wrapper.
  The entry has no export table entry, which preserves its original
  unexported class. The production image has no unresolved symbol.

  Risk: A wrong lock, accounting, PID removal, notification, or repetition
  decision can leak a task, free a PID association early, or release a zombie
  twice. The exit condition is one production definition in every
  configuration class, preserved export metadata, and a clean pass of the
  focused, diagnostic, PREEMPT_RT, and adjacent lifecycle matrices.

Task exit parent notification
  Status: ``migrated``.

  Evidence: :doc:`task-exit-notify`.

  Rust directly defines ``exit_notify()``. Rust owns child-reaper selection,
  child reparenting, parent-death signal decisions, zombie notification,
  autoreap selection, and dead-task release ordering. C retains tasklist
  locking, intrusive lists, ptrace transfer, parent consistency checks,
  signal delivery, PID namespace teardown, process-group cleanup, and the
  fallback implementation. The dead-task list enters the native Rust task
  release state machine directly.

  Test: Native completed three SMP4 and one SMP1 boot with all four focused
  cases passing. Fallback and C-only each passed two cases at SMP4 and SMP1.
  KASAN, lockdep, and PREEMPT_RT each passed all four cases at SMP4 and SMP1.
  Every focused boot reported no failed case, BUG, warning, KASAN report,
  lockdep complaint, Oops, refcount report, or panic. Native adjacent
  signal-aware exit, task thread-group exit synchronization, and zombie task
  release suites also passed.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``exit_notify()`` and native ``kernel/exit.o`` contains only an undefined
  reference. The production image contains no ``rust_task_exit_notify``
  wrapper. The entry has no export table entry, which preserves its original
  unexported class. The production image has no unresolved symbol.

  Risk: A wrong reaper, parent, ptrace, signal, autoreap, or release-order
  decision can leak a zombie, notify the wrong parent, or release a task
  twice. The exit condition is one production definition in every
  configuration class, preserved export metadata, and a clean pass of the
  focused, diagnostic, PREEMPT_RT, and adjacent lifecycle matrices.

Task lifecycle entry points
  Status: ``migrated``.

  Evidence: :doc:`dup-task-struct`, :doc:`signal-struct-copy`, and
  :doc:`task-teardown`.

  Rust directly defines the production ``dup_task_struct()``,
  ``copy_signal()``, and ``__put_task_struct()`` entries. Rust owns task and
  stack allocation sequencing, cleanup depth, inherited task initialization,
  the ``CLONE_THREAD`` signal-copy decision and initialization order, and the
  final task teardown order. C retains allocator and architecture primitives,
  task and stack accounting, configuration-dependent initialization,
  signal-structure constructors and inheritance reads, subsystem cleanup
  functions, the RCU callback, and final task memory release.

  ``dup_task_struct()`` and ``copy_signal()`` remain unexported.
  ``__put_task_struct()`` remains a GPL-only export.
  ``__put_task_struct_rcu_cb()`` remains a GPL-only C adapter. C fallback and
  C-only configurations retain the complete implementations.

  Test: Native completed three SMP4 and one SMP1 boot with all six focused
  lifecycle cases passing. Fallback and C-only each passed four focused cases
  at SMP4 and SMP1. KASAN, lockdep, and PREEMPT_RT each passed all six focused
  cases at both CPU counts. No focused boot reported a failed case, BUG,
  KASAN report, lockdep complaint, Oops, refcount report, or unexpected
  panic. Native adjacent task release, signal exit, task exit notification,
  and PID lifecycle suites passed 33 of 33 cases at SMP4 and SMP1.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/fork.o`` contains only undefined references
  plus the C RCU callback. The linked image contains one strong definition of
  each entry. ``dup_task_struct()`` and ``copy_signal()`` have no export
  entry. ``__put_task_struct()`` and ``__put_task_struct_rcu_cb()`` remain
  GPL-only in ``Module.symvers``. No old Rust wrapper remains, and the image
  has no unresolved symbol.

  The production Clippy build produced ``bzImage`` and modules with LLVM.
  Its four-vCPU KVM boot reached the expected missing-root-filesystem panic,
  was not tainted, and reported no WARN, BUG, KASAN report, lockdep complaint,
  Oops, RCU stall, or unexpected panic.

  Risk: A wrong allocation stage, signal-group decision, initialization
  order, or teardown order can leak a task or signal structure, expose
  partially initialized state, or release resources twice. The exit condition
  is one production definition per entry in every configuration class,
  preserved export metadata, and a clean pass of the focused, diagnostic,
  PREEMPT_RT, and adjacent lifecycle matrices.

Task fork control
  Status: ``migrated``.

  Evidence: :doc:`native-task-fork-control`.

  Rust directly defines the production ``copy_process()`` entry. Rust owns
  clone-flag validation, delayed-signal handling, task construction order,
  failure depth, reverse-order rollback selection, publication ordering, and
  the final non-fallible callback sequence. C retains task duplication,
  shared layouts, locks, allocators, architecture setup, subsystem
  constructors, PID and pidfd operations, cgroups, tracing, and callbacks.
  Native ``kernel/fork.o`` contains direct calls to the Rust definition. C
  fallback and C-only configurations retain the complete C entry.

  Test: Native PREEMPT_RT passed six focused cases at SMP4 and SMP1. Fallback
  and C-only pass five cases because the Rust failure-injection case is
  excluded. KASAN and lockdep pass all six cases at both CPU counts. The cases
  cover eleven invalid flag combinations, a kernel thread, a real
  ``CLONE_THREAD`` child, pidfd user-copy rollback, seven construction-stage
  failures, and four concurrent forks. Failure counters verify the
  semaphore-undo cleanup depth. A final native SMP4 all-suite run passed 229
  cases with one skip and no failures after a focused retry of the existing
  TCP listener queue case.

  Symbol inspection shows one strong ``copy_process()`` definition in native
  ``rust/kernel.o`` and only undefined references in native
  ``kernel/fork.o``. Fallback and C-only objects define the C entry. The
  linked image has one strong definition, no rejected export entry, and no
  unresolved symbol.

  Risk: A wrong validation, construction, rollback, or publication decision
  can leak a resource, release shared state twice, or expose an incompletely
  initialized task. A wrong parent or subreaper decision can misroute child
  exit state under ``CLONE_PARENT``. The exit condition is one production
  definition in every configuration class, a clean focused and adjacent
  lifecycle matrix, and matching parent, PID, signal, cgroup, and scheduler
  publication order.

Task fork publication
  Status: ``migrated``.

  Evidence: :doc:`native-task-fork-publication`.

  Rust directly defines the production ``wake_up_new_task()`` entry. Rust owns
  running-state and recent-CPU publication, fork CPU selection, CPU placement,
  runqueue locking, clock and utilization initialization order, initial
  activation, trace and preemption order, the optional scheduling-class
  ``task_woken`` callback, runqueue lock unpin and repin, and final lock
  release. C retains scheduler layouts, raw locks, CPU placement primitives,
  utilization accounting, tracepoints, scheduling-class callbacks, and the
  complete fallback entry.

  Test: Native passed four focused cases at SMP4 and three with one expected
  affinity skip at SMP1. The cases cover a real kernel thread, four concurrent
  publications, an affinity change before publication, and a FIFO task that
  invokes the real ``task_woken`` callback. Fallback, C-only, KASAN, and
  lockdep passed the same functional matrix. Native KUnit counters verify
  every mandatory entry, state, CPU, runqueue, clock, activation, trace,
  preemption, and completion stage.

  Symbol inspection shows one strong ``wake_up_new_task()`` definition in
  native ``rust/kernel.o``. Native ``kernel/fork.o``, ``io_uring/io-wq.o``, and
  ``io_uring/sqpoll.o`` contain only undefined references. Fallback and
  C-only ``kernel/sched/core.o`` objects define the C entry. The linked image
  has one strong definition, no export entry, and no unresolved symbol.

  Risk: A wrong state transition, CPU selection, lock nesting, callback
  condition, or unlock order can expose an incompletely published task,
  place it on a forbidden CPU, deadlock against migration, or skip required
  scheduling-class placement work. The exit condition is one production
  definition in every configuration class, a clean focused and adjacent
  scheduler matrix, and matching state, CPU, activation, preemption,
  callback, and lock-release order.

Task exit orchestration
  Status: ``migrated``.

  Evidence: :doc:`native-task-exit-orchestration`.

  Rust directly defines the production ``do_exit()`` entry. Rust owns the
  irreversible order for kthread state, KCOV, KMSAN, group synchronization,
  signals, accounting, process exit, address-space teardown, files, namespaces,
  task work, parent notification, optional resources, RCU, and final scheduler
  handoff. C retains one primitive or subsystem callback per helper, the
  complete fallback entry, and the global-init panic boundary.

  Test: Native, fallback, C-only, KASAN, and lockdep passed the two focused
  cases at SMP4 and SMP1. The cases cover real kernel-thread exits and four
  concurrent exits. Native SMP4 passed the complete all-suite run with 242
  passes, one expected skip, and no failures. The 10-case native ``*exit*``
  adjacent filter passed at SMP4 and SMP1.

  Symbol inspection shows one strong ``do_exit()`` definition in native
  ``rust/kernel.o`` and only an undefined reference in native
  ``kernel/exit.o``. Fallback and C-only objects define the C entry. The
  linked image has no unresolved symbol. The native ``Module.symvers`` entry
  preserves ``EXPORT_SYMBOL(do_exit)``. No helper or test counter is exported.

  Risk: A wrong order can expose a parent to an unreleaseable task, destroy an
  address space before tracing or unwind teardown, leak an optional resource,
  or free RCU-protected state too early. The exit condition is one production
  definition in every configuration class, matching group and notification
  behavior, a clean focused and adjacent matrix, and one safe terminal
  handoff.

Cgroup exit sequence
  Status: ``migrated``.

  Evidence: :doc:`native-cgroup-exit-sequence`.

  Rust directly defines the production ``cgroup_task_exit()``,
  ``cgroup_task_dead()``, ``cgroup_task_release()``, and
  ``cgroup_task_free()`` entries. Rust owns callback order, css-set
  detachment, css-set task accounting, dying-leader publication, deadline and
  freeze transitions, the PREEMPT_RT deferred decision, release callback
  dispatch, final list removal, and css-set release. C retains controller
  tables, masks, locks, list primitives, scheduler predicates, lazy IRQ-work
  delivery, and the complete fallback.

  Test: Native, fallback, C-only, KASAN, and lockdep passed three focused
  cases at SMP4 and SMP1. The cases cover one exiting task, four concurrent
  exits, and a thread group where the leader is published on ``dying_tasks``
  before the final free removes its linked cgroup list node. Native counters
  verify every mandatory entry, callback class, deferred or synchronous dead
  path, publication, release, free, and list-removal transition. Native SMP4
  passed the complete all-suite run with 245 passes, one expected skip, and no
  failures. The native SMP1 all-suite run had two existing TCP listener
  ordering failures. The isolated TCP suite passed all 8 cases.

  Symbol inspection shows one strong definition of each production entry in
  native ``rust/kernel.o`` and none in native
  ``kernel/cgroup/cgroup.o``. Fallback and C-only objects define all four C
  entries and no Rust entry. Each linked image has one strong definition per
  entry and no unresolved symbol. No public, deferred, helper, or test symbol
  is exported. The production Rust object contains no test counter.

  Risk: A wrong callback order, css-set count, dying-list decision, deferred
  context, task reference, iterator skip, list removal, or css-set release can
  break subsystem teardown, expose stale membership, delay a dead task, or
  free a referenced task. The exit condition is one production definition in
  every configuration class, a clean focused and diagnostic matrix, and
  matching callback, list, signal-group, scheduler, and reference order.

Cgroup CSS references
  Status: ``migrated``.

  Evidence: :doc:`native-cgroup-css`.

  Rust directly defines ``css_get()``, ``css_get_many()``, ``css_tryget()``,
  ``css_tryget_online()``, ``css_put()``, and ``css_put_many()``. Rust owns
  the ``CSS_NO_REF`` decision and dispatch to the native Rust ``percpu_ref``
  operations. C retains the CSS and reference layouts, atomic, per-CPU, and
  RCU primitives, and the complete inline and debug-mode implementations.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  three focused cases at SMP1 and SMP4. Native and fallback also passed the
  same cases with ``CONFIG_DEBUG_CGROUP_REF=y``. The concurrent case requires
  exactly 4000 successful operations from four workers. Native, KASAN, and
  PREEMPT_RT passed the cgroup task-exit adjacent suites. Native passed the
  seven-case kprobes suite with debug CSS functions enabled.

  Native ``rust/kernel.o`` defines all six entries and native
  ``kernel/cgroup/cgroup.o`` defines none. Debug-enabled fallback defines all
  six in C. Non-debug fallback and C-only keep the entries inline. Native and
  debug-enabled fallback export all six as ``EXPORT_SYMBOL_GPL``. External
  modules resolve all six in those configurations.

  Risk: A wrong no-reference decision can touch an invalid reference count,
  and a wrong online decision can return a dying CSS. The exit condition is
  one production definition per mode, exact no-reference behavior, matched
  reference accounting, correct release callbacks, clean concurrency, and
  matching debug and fallback behavior.

Ptrace stop and continue state
  Status: ``migrated``.

  Evidence: :doc:`native-ptrace-stop-continue`.

  Rust directly defines the production ``ptrace_stop()``,
  ``ptrace_notify()``, ``ptrace_check_attach()``, ``ptrace_freeze_traced()``,
  ``ptrace_unfreeze_traced()``, ``ptrace_attach()``, ``ptrace_traceme()``,
  ``ptrace_resume()``, ``ptrace_detach()``, ``__ptrace_detach()``, and
  ``__ptrace_unlink()`` entries. Rust owns attach validation, task
  publication, tracee freeze, stop publication, group-stop participation,
  resume mode selection, detach cleanup, and final wake decisions. C retains
  task and signal layouts, locks, credential checks, signal predicates,
  parent notification, cgroup hooks, scheduler primitives, and architecture
  stop and step hooks.

  Test: Native, fallback, C-only, KASAN, and lockdep passed four focused
  cases at SMP4 and SMP1. The cases cover invalid attach and kernel-thread
  rejection, a real attach/continue/detach flow, a real TRACEME flow, and four
  concurrent tracees. Native counters verify every mandatory attach, freeze,
  check, unlink, stop, group-stop, resume, detach, and TRACEME entry.

  The final native SMP4 all-suite run passed 249 cases, skipped one expected
  case, and had no failures. The native SMP1 run had two existing TCP listener
  ordering failures, and the isolated TCP suite passed all 8 cases. The signal
  adjacent suite passed at both CPU counts. The task adjacent suite passed 19
  of 19 cases at SMP4 and 18 cases with one expected skip at SMP1.

  Symbol inspection shows one strong definition of each native entry in
  ``rust/kernel.o``. Native ``kernel/ptrace.o`` and ``kernel/signal.o``
  contain only undefined references to the applicable entries. The fallback
  and C-only objects contain the original C implementations. Every linked
  native image has one definition for each emitted entry and no unresolved
  symbol. No public entry, helper, or test counter is exported. The production
  Rust object contains no test counter.

  A production build with the focused KUnit option disabled passed Clippy,
  Rustdoc, and ``W=1``. Its four-vCPU boot reached only the expected missing
  root filesystem panic.

  Risk: A wrong attach publication can expose a partially linked tracer. A
  missed freeze can operate on a running tracee. Wrong stop order can lose a
  tracer wakeup or leave TRAPPING set. Wrong resume mode can execute an
  unexpected syscall or instruction step. Wrong unlink order can expose stale
  credentials or release a task with visible ptrace state. The exit condition
  is one production definition in every configuration class, a clean focused
  and adjacent matrix, and matching attach, freeze, stop, resume, detach, and
  wake order.

Pending-signal delivery loop
  Status: ``migrated``.

  Evidence: :doc:`native-signal-delivery-loop`.

  Rust directly defines the production ``get_signal()`` entry. Rust owns
  notification retries, task-work execution, the pending-signal gate, uprobe
  rejection, freeze entry, stop and continue notification, terminal group-exit
  detection, existing-group-stop participation, ptrace and freezer traps,
  frozen-accounting exit, synchronous and asynchronous dequeue selection,
  traced-signal dispatch, action selection, one-shot reset, default-ignore
  policy, unkillable filtering, group-stop entry, fatal handling, coredump
  dispatch, user-worker return, group exit, and tagged-address masking. C
  retains signal queues, action-table layout, locks, task-list traversal,
  signal classification, ptrace stop, group-stop accounting, freezer and
  cgroup primitives, parent notification, coredump, and architecture
  delivery.

  Test: Native, fallback, C-only, KASAN, and lockdep passed all eight focused
  cases at SMP4 and SMP1. The cases cover an empty queue, explicit and default
  ignore, a one-shot handler, a blocked signal, a real group stop, a real
  traced signal, terminal group exit, and four concurrent deliveries. Native
  counters verify every mandatory gate, notification, trap, dequeue, ptrace,
  action, ignore, handler, group-stop, fatal, empty, and completed-delivery
  stage.

  Native SMP4 passed 256 cases, skipped one expected case, and had one normal
  all-suite TCP ordering failure. Native SMP1 passed 244 cases, skipped 12
  non-SMP cases, and had two normal all-suite TCP ordering failures. The
  isolated TCP suite passed all eight cases at both CPU counts. A rebuilt
  native PREEMPT_RT image passed the focused suite at both CPU counts.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``get_signal()`` and native ``arch/x86/kernel/signal.o`` contains only an
  undefined reference. Fallback and C-only ``kernel/signal.o`` objects define
  the C entry. Each linked image has one strong definition and no unresolved
  symbol. The entry and all test counters have no ``Module.symvers`` export.
  The production Rust object contains no test counter.

  Risk: A wrong loop result can lose a tracer report, consume a blocked
  signal, skip a group stop, or return an uninitialized action. Wrong lock
  release order can deadlock against task-list or ptrace operations. A wrong
  fatal decision can return to user mode with SIGKILL pending or skip a
  coredump. The exit condition is one production definition in every
  configuration class, a clean focused and diagnostic matrix, and matching
  dequeue, action, stop, trap, fatal, and lock-release order.

Exec transition
  Status: ``migrated``.

  Evidence: :doc:`native-execve-transition`.

  Rust directly defines the production ``begin_new_exec()`` entry. Rust owns
  the point of no return, credential decision handoff, io_uring cancellation,
  thread-group reduction, timer and file-table order, close-on-exec,
  address-space publication, namespace and signal-handler unsharing,
  architecture reset, secure-exec policy, dumpability, command name,
  credential commit, monitoring changes, interpreter-fd installation, and
  failure lock-release selection. C retains shared layouts, credential,
  namespace, address-space, signal, file-table, security, tracing,
  scheduling, architecture, and file-release primitives.

  Test: Native and KASAN passed eight focused cases at SMP4 and SMP1. The
  cases cover a pending loader, a real minimal-ELF exec, failure after
  credentials, files, exe-file assignment, mmap, and completion, plus four
  concurrent transitions. Fallback and C-only passed the pending-loader,
  successful-exec, and concurrent cases at both CPU counts. Lockdep passed all
  eight native cases at both CPU counts.

  Native SMP4 and SMP1 executed all 31 top-level suites. The
  ``execve_transition`` suite passed 8 of 8 at both counts. SMP4 passed all 31
  top-level suites. SMP1 had only the existing TCP receive-entry listener and
  request-retransmit ordering failures. An isolated TCP run passed 8 of 8. The
  preceding process, signal, and ptrace suites passed.

  Symbol inspection shows one production definition in native
  ``rust/kernel.o``. Native ``fs/exec.o`` contains the helpers and no duplicate
  public entry. Fallback and C-only ``fs/exec.o`` objects define the C entry.
  ``begin_new_exec`` retains its existing export class. No helper or test
  symbol is exported. The production Rust object contains no test counter or
  injection state.

  Risk: A wrong point-of-no-return decision can expose a partially changed
  task. Wrong file or CLOEXEC order can expose a descriptor that must close.
  Wrong mm publication can release the old address space too early. Wrong
  credential, security, or lock-release order can deadlock exec against ptrace
  or expose uncommitted credentials. Wrong interpreter-fd ownership can leak,
  double-release, or misidentify the executable. The exit condition is one
  production definition in every configuration class, a clean focused and
  diagnostic matrix, and matching point, publication, credential, security,
  execfd, and lock-release order.

Fair enqueue state
  Status: ``migrated``.

  Evidence: :doc:`native-fair-enqueue-state`.

  Rust directly defines the production ``enqueue_task_fair()`` entry. Rust
  owns throttled admission, estimated-utilization eligibility, delayed
  requeue, current-entity placement, hierarchy traversal, entity action
  selection, counter and idle propagation, propagated weight, root insertion,
  deferred-server activation, overutilization admission, and final tick
  update order. C retains task and runqueue layouts, EEVDF primitives,
  utilization and load accounting, rbtree insertion, cpufreq updates, and
  runqueue locks.

  Test: Native and KASAN passed eight focused cases at SMP4 and SMP1. The
  cases cover real enqueue, four concurrent tasks, repeated task cycles,
  throttled and delayed plans, entity plans, post-hierarchy plans, and
  test-only stage failure injection. Fallback and C-only passed the three
  real task cases at both CPU counts. Lockdep passed all eight native cases at
  both CPU counts.

  Native SMP4 and SMP1 executed the integrated all-suite image. The new
  ``sched_fair_enqueue`` suite passed 8 of 8 at both counts. The known TCP
  receive-entry ordering tests remained the only unrelated failures and pass
  when isolated.

  Symbol inspection shows one production definition in native
  ``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
  helpers and no duplicate public entry. Fallback and C-only
  ``kernel/sched/fair.o`` objects define the C entry. No production helper or
  test symbol is exported. The production Rust object contains no counters or
  injection state. A production ``W=1`` build passed, and startup reached the
  expected missing-root-filesystem panic.

  Risk: A wrong throttle or delayed decision can enqueue an ineligible task or
  leave stale delayed state. Wrong counters can corrupt load balancing. Wrong
  hierarchy order can omit ancestors. Wrong root insertion can duplicate or
  omit an rbtree entity. The exit condition is one production definition in
  every configuration class, a clean focused and diagnostic matrix, and
  matching throttle, delayed, hierarchy, insertion, and accounting order.

Fair dequeue state
  Status: ``migrated``.

  Evidence: :doc:`native-fair-dequeue-state`.

  Rust directly defines the production ``dequeue_task_fair()`` entry and the
  internal ``__dequeue_task()`` reconciliation entry. Rust owns throttled
  removal, estimated-utilization eligibility, delayed-dequeue policy, entity
  eligibility, hierarchy continuation, counter rollback, relative deadlines,
  root removal, idle-balance admission, and delayed-task block handoff. C
  retains task and runqueue layouts, EEVDF dequeue and load primitives,
  rbtree removal, throttle clocks, runqueue counters, task blocking, and
  runqueue locks.

  Test: Native and KASAN passed eight focused cases at SMP4 and SMP1. The
  cases cover real dequeue, four concurrent tasks, repeated task cycles,
  delayed candidates, delayed policy, hierarchy continuation, post-dequeue
  plans, and test-only production-path failure injection. Fallback and C-only
  passed the three real task cases at both CPU counts. Lockdep passed all
  eight native cases at both CPU counts.

  Native SMP4 and SMP1 executed the integrated all-suite image. The new
  ``sched_fair_dequeue`` suite passed 8 of 8 at both counts. The known TCP
  receive-entry ordering tests remained the only unrelated failures and pass
  when isolated.

  Symbol inspection shows the two production definitions in native
  ``rust/kernel.o``. Native ``kernel/sched/fair.o`` references both entries
  and contains no duplicate definition. Fallback and C-only
  ``kernel/sched/fair.o`` objects define both entries. No production helper or
  test symbol is exported. The production Rust object contains no counters or
  injection state. A production ``W=1`` build passed, and startup reached the
  expected missing-root-filesystem panic.

  Risk: A wrong delayed decision can retain an ineligible task. A wrong
  hierarchy decision can remove a shared parent. Wrong counter rollback can
  corrupt load balancing. A wrong block order can reference a released task.
  The exit condition is one production definition in every configuration
  class, a clean focused and diagnostic matrix, and matching delayed,
  hierarchy, rollback, balance, and block order.

Fair runtime accounting
  Status: ``migrated``.

  Evidence: :doc:`native-fair-runtime-accounting`.

  Rust directly defines the production ``update_curr()`` and
  ``update_curr_fair()`` entries. Rust owns runtime-delta admission,
  current-entity update order, root runqueue transition, EEVDF virtual-runtime
  and deadline advancement, fair-server runtime propagation, single-queued
  early return, deferred-reschedule admission, buddy cleanup, and donor
  hierarchy traversal. C retains task runtime, tracepoint, group, mm and
  cgroup accounting, bandwidth accounting, EEVDF primitives, runqueue
  notification, buddy cleanup, layout access, and runqueue locks.

  Test: Native and KASAN passed six focused cases at SMP4 and SMP1. Fallback
  and C-only passed the three real task cases at both CPU counts. Lockdep
  passed all six native cases at both CPU counts.

  Native SMP4 and SMP1 executed the integrated all-suite image. SMP4 passed
  all 34 top-level suites. SMP1 had only the existing TCP receive-entry
  listener and request-retransmit ordering failures. The isolated TCP suite
  passed 8 of 8. The new ``sched_fair_runtime`` suite passed 6 of 6 at both
  counts.

  Symbol inspection shows the two production definitions in native
  ``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
  helpers and undefined references to both entries. Fallback and C-only
  ``kernel/sched/fair.o`` objects define the C entries. No production helper
  or test symbol is exported. The production Rust object contains no counters
  or injection state. A production ``W=1`` build completed with only existing
  diagnostics outside this package, and startup reached the expected
  missing-root-filesystem panic.

  Risk: A wrong delta decision can account stale time. A wrong root selection
  can update another runqueue. Wrong EEVDF, fair-server, or buddy order can
  publish inconsistent deadline and pick state. A wrong hierarchy walk can
  skip an ancestor. The exit condition is one production definition in every
  configuration class, a clean focused and diagnostic matrix, and matching
  runtime, EEVDF, reschedule, and hierarchy order.

Fair wake affinity
  Status: ``migrated``.

  Evidence: :doc:`native-fair-wake-affine`.

  Rust directly defines the production ``wake_wide()`` and ``wake_affine()``
  entries. Rust owns M:N wake-relationship detection, idle and synchronous
  placement, cache-sharing admission, wake-affine feature precedence,
  capacity-biased load comparison, synchronous load adjustment, affinity
  target fallback, and statistics selection. C retains scheduler-domain
  layout, scheduling features, load and capacity reads, idle and cache
  predicates, runqueue counts, statistics updates, CPU identifiers, and
  runqueue and task locks.

  Test: Native, KASAN, and lockdep passed eight focused cases at SMP4 and
  SMP1. The cases cover real task wakeup, four concurrent tasks, repeated task
  cycles, M:N frequency detection, idle and synchronous placement, weighted
  load comparison, target publication, and failure injection. Fallback and
  C-only passed the three real task cases at both CPU counts.

  Symbol inspection shows the two production definitions in native
  ``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
  helpers and undefined references to both entries. Fallback and C-only
  focused tests exercise the C implementation, whose static entries the
  compiler inlines into the caller. No production helper or test symbol is
  exported. The production Rust object contains no counters or injection
  state. A production ``W=1`` build completed, and startup reached the
  expected missing-root-filesystem panic.

  Risk: A wrong wide decision can disable or enable affine placement for an
  M:N wake relationship. A wrong idle decision can migrate to a CPU without
  shared cache or miss the synchronous waker CPU. Wrong capacity or bias
  arithmetic can move a task to the more loaded CPU. Wrong target fallback
  can publish an ineligible CPU. The exit condition is one production
  definition in every configuration class, a clean focused and diagnostic
  matrix, and matching wide, idle, weighted, and affinity-return order.

Fair idle-sibling selection
  Status: ``migrated``.

  Evidence: :doc:`native-fair-idle-sibling`.

  Rust directly defines the production ``select_idle_sibling()`` entry. Rust
  owns target, previous-CPU, stacked-kthread, recent-CPU, asymmetric-capacity,
  LLC, cluster-group, idle-core, SMT-sibling, idle-CPU, scan-budget, and
  fallback candidate selection. C retains scheduler-domain and scheduler-group
  layout, SMT and cache topology, cpumask primitives, idle and cookie
  predicates, capacity and utilization fits, runqueue reads, idle-core shared
  state, per-CPU scan-mask storage, RCU protection, and CPU identifiers.

  Test: Native, KASAN, and lockdep passed nine focused cases at SMP4 and SMP1.
  The cases cover real task wakeup, four concurrent tasks, repeated task
  cycles, candidate precedence, capacity ranking, scan-budget wrapping,
  ascending and one-wrap mask iteration, fallback CPU bounds, and failure
  injection. Fallback and C-only passed the three real task cases at both CPU
  counts. All runs reached the expected missing-root-filesystem panic, and the
  KASAN logs contain no report.

  Symbol inspection shows the production definition in native
  ``rust/kernel.o``. Native ``kernel/sched/fair.o`` contains the primitive
  helpers and an undefined reference to the entry. Fallback and C-only inline
  their static C entry and expose no external symbol. No production helper,
  entry, or test symbol is exported. The production Rust object contains no
  counters or injection state. Production SMP4 and SMP1 startup reached the
  expected missing-root-filesystem panic.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass. The repository-wide Rustfmt
  check retains formatting failures in Rust modules outside this package.

  Risk: A wrong target or previous-CPU decision can lose cache affinity. A
  wrong capacity rank can select a slower CPU. A wrong cluster scan can reset
  a shared idle candidate or exceed the scan budget. A wrong final bound can
  publish a CPU outside the live mask. The exit condition is one production
  definition in every configuration class, a clean focused and diagnostic
  matrix, and matching target, previous, stack, recent, capacity, cluster,
  SMT, scan, and fallback order.

Real-time placement and pickup
  Status: ``migrated``.

  Evidence: :doc:`native-rt-place-pick`.

  Rust directly defines the production ``select_task_rq_rt()`` and
  ``pick_task_rt()`` entries. Rust owns wake flags, current and donor
  admission, capacity-motivated migration, destination capacity and priority
  admission, the RT runnable gate, hierarchical entity-group traversal, and
  terminal task selection. C retains task affinity, RT capacity fitting,
  cpupri, lowest-priority CPU search, runqueue locks, RCU, priority bitmaps,
  RT queues, entity lists, group topology, task conversion, accounting, push
  and pull balancing, and scheduling-class registration.

  Test: Native, KASAN, and lockdep passed seven focused cases at SMP4 and SMP1.
  The cases cover real and concurrent SCHED_FIFO wakeups, repeated policy and
  wake cycles, wake and destination plans, hierarchical pickup, and failure
  injection. Fallback and C-only passed the three real RT task cases at both
  CPU counts. All runs reached the expected missing-root-filesystem panic, and
  the KASAN logs contain no report.

  Symbol inspection shows both production entries in native
  ``rust/kernel.o``. Native ``kernel/sched/build_policy.o`` contains the helper
  boundary and undefined references to both entries. Fallback and C-only keep
  their static C entries and expose no external symbol. No production entry,
  helper, or test symbol is exported. The production Rust object contains no
  counters or injection state. Production SMP4 and SMP1 startup reached the
  expected missing-root-filesystem panic.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass. The repository-wide Rustfmt
  check retains formatting failures in Rust modules outside this package.

  Risk: A wrong wake or destination decision can overload an RT runqueue or
  place a task behind equal or higher RT work. A wrong runnable or group
  decision can return the wrong entity. The exit condition is one production
  definition for each entry in every configuration class, a clean focused and
  diagnostic matrix, and matching wake, capacity, priority, group, pickup, and
  fallback order.

Deadline admission and pickup
  Status: ``migrated``.

  Evidence: :doc:`native-dl-admit-pick`.

  Rust directly defines the production ``sched_dl_overflow()``,
  ``select_task_rq_dl()``, and ``pick_task_dl()`` entries. Rust owns
  special-server and unchanged-bandwidth admission, enter/change/leave/reject
  classification, root-domain overflow rejection, bandwidth commit and
  utilization order, wake donor and capacity decisions, earliest-deadline
  destination admission, the runnable gate, deadline-server retry policy, and
  terminal task selection. C retains task, runqueue, root-domain, bandwidth,
  and deadline-tree layout, capacity and policy predicates, bandwidth
  counters, CPUDL and later-runqueue search, root-entity lookup, RCU, locks,
  server callbacks, task conversion, accounting primitives, balancing, and
  scheduling-class registration.

  Test: Native, KASAN, and lockdep passed eight focused cases at SMP4 and SMP1.
  The cases cover real and concurrent SCHED_DEADLINE tasks, repeated task
  cycles, admission transitions, overflow boundaries, wake placement,
  earliest-deadline and server pickup, and failure injection. Fallback and
  C-only passed the three real deadline task cases at both CPU counts. All
  runs reached the expected missing-root-filesystem panic, and the KASAN logs
  contain no report.

  Symbol inspection shows all three production entries in native
  ``rust/kernel.o``. Native ``kernel/sched/build_policy.o`` contains the helper
  boundary and undefined references to all three entries. Fallback and C-only
  keep their C entries and expose no Rust production symbol. No production
  entry, helper, or test symbol is exported. The production Rust object
  contains no counters or injection state. Production SMP4 and SMP1 startup
  reached the expected missing-root-filesystem panic.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass. The repository-wide Rustfmt
  check retains formatting failures in Rust modules outside this package.

  Risk: A wrong admission class can admit an overloaded root domain or corrupt
  a concurrent parameter change. A wrong wake decision can move a task behind
  an earlier deadline. A wrong pickup decision can omit a deadline server or
  return a non-runnable task. The exit condition is one production definition
  for each entry in every configuration class, a clean focused and diagnostic
  matrix, and matching admission, accounting, wake, capacity, CPUDL, server,
  and pickup order.

Futex wait and wake
  Status: ``migrated``.

  Evidence: :doc:`native-futex-wait-wake`.

  Rust directly defines the production ``futex_wake()``, ``futex_wake_op()``,
  ``__futex_wait()``, and ``futex_wait()`` entries. Rust owns bitset
  validation, robust-unlock failure order, strict zero-wake exit,
  bucket-pending short circuit, address and priority-inheritance matching,
  wake limits, paired atomic wake selection, private and shared fault retries,
  wait setup retries, terminal wait selection, timer lifecycle, and restart
  packet selection. C retains futex keys, private-hash references, hash and
  queue layout, bucket locks, plist traversal, atomic user access, fault
  repair, wake callbacks, wake queues, timers, user access, task state, and
  the complete fallback implementations. Thirty-two narrow helpers expose one
  key, lock, list, state, user-access, wake, timer, or error operation each.

  Test: Native, KASAN, KCSAN, and lockdep pass ten focused cases at SMP4 and
  SMP1. The cases cover a real paired atomic wake, atomic update and
  comparison, one wake limit per address, four concurrent waiters, timeout,
  signal interruption, restart selection, eight repeat cycles, decision
  tables, and failure injection. Fallback and C-only pass the six real wait
  and wake cases at both CPU counts. The adjacent native requeue, PI-owner,
  and robust-list suites pass 41 cases at both CPU counts.

  Symbol inspection shows all four production entries in native
  ``rust/kernel.o``. Native ``kernel/futex/built-in.a`` defines none of them.
  Fallback and C-only keep their C definitions. The production image contains
  no test symbol. Automatic Rust export metadata excludes production and test
  symbols, and C helpers have no export entry. Production modpost rejects an
  external reference to the unexported atomic wake entry.

  The test found and corrected two wake queue defects. Rust now obtains the
  randomized task wake-queue node through C. The futex wake queue now uses
  pinned storage for its self-referential tail pointer.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass.

  Risk: A wrong match can wake an unrelated task. A wrong wake limit can
  over-wake or omit a waiter. A wrong paired-bucket decision can publish the
  user atomic result before both queues are stable. A wrong timer or restart
  decision can lose an absolute timeout. The exit condition is one production
  definition for each entry in every configuration class, a clean focused and
  diagnostic matrix, and matching key, bucket, lock, wake, timeout, signal,
  and restart order.

Futex requeue
  Status: ``migrated``.

  Evidence: :doc:`native-futex-requeue`.

  Rust directly defines the production ``futex_requeue()`` and
  ``futex_wait_requeue_pi()`` entries. Rust owns argument validation, PI
  capability checks, distinct-address rejection, the PI wake limit, PI-state
  cache preparation, source and target key matching, compare-value checks,
  private and shared retries, wake and move budgets, waiter traversal, PI
  top-waiter checks, target-key checks, atomic PI proxy locking, proxy-lock
  completion and rollback, waiter movement, task-count selection, and
  terminal wake queue flush. It also owns fixed-wait timer setup, target-key
  attachment, wait setup and sleep, requeue synchronization, early-wake
  recovery, atomic owner repair, rtmutex proxy wait and cleanup, PI unqueue,
  private-hash release, and timer destruction. C retains futex keys and
  private-hash references, hash buckets and plist layout, bucket and rtmutex
  locks, iterator access, user access, PI-state allocation and references,
  rtmutex proxy operations, fixed-wait storage, timers, wake callbacks, wake
  queues, and the complete fallback implementations. Sixty-three narrow
  helpers expose one key, bucket, queue, lock, timer, rtmutex, user-access,
  callback, or error operation each.

  Test: Native, KASAN, KCSAN, and lockdep pass fourteen focused cases at SMP4
  and SMP1. The cases cover validation, compare-value rejection, four
  concurrent plain waiters, wake and move limits, zero budget, eight repeat
  cycles, an uncontended PI atomic acquisition, a contended PI proxy move, PI
  target-key rejection, plain and PI operation mismatch, eight PI repeat
  cycles, decision tables, direct wait validation, and failure injection.
  Fallback and C-only pass the eleven real plain and PI cases at both CPU
  counts. All runs complete the configured KUnit shutdown.

  Symbol inspection shows both production entries in native ``rust/kernel.o``.
  Native ``kernel/futex/built-in.a`` defines neither entry and contains the
  helper boundary. Fallback and C-only contain their C definitions and no Rust
  production definitions. The production linked image contains no requeue test
  symbol. Automatic Rust export metadata excludes both production entries and
  test helpers. Modpost rejects an external reference to either entry.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass.

  Risk: A wrong key or target check can move a waiter to an unrelated queue.
  A wrong PI proxy result can lose an owner reference, corrupt waiter state, or
  deadlock a PI futex. A wrong fixed-wait timer or requeue-state read can
  corrupt the stack, lose a timeout, or return before requeue ownership is
  stable. The exit condition is one production definition for each entry in
  every configuration class, a clean focused and diagnostic matrix, and
  matching key, compare, bucket, PI proxy, rollback, traversal, wait-state,
  owner-repair, and wake order.

Futex PI owner
  Status: ``migrated``.

  Evidence: :doc:`native-futex-pi-owner`.

  Rust directly defines the production ``futex_lock_pi_atomic()`` entry.
  Rust owns target-value validation, deadlock and configured-failure checks,
  existing top-waiter and PI-state reuse, owner-died and owner-TID decisions,
  task lookup, kernel-thread rejection, live, exiting, and dead owner
  handling, exit-race recovery, private-futex address-space checks,
  PI-state proxy initialization and publication, uncontended takeover,
  known-owner and first-waiter attachment, and terminal result selection.
  C retains task, futex, and PI-state layout, task references, priority and
  rtmutex locks, user access, PI-state allocation and references, rtmutex
  initialization, futex lifecycle storage, hash buckets, and the complete
  fallback implementation.

  Test: Native, KASAN, and lockdep passed ten focused cases at SMP4 and SMP1.
  The cases cover uncontended lock and unlock, self-owner deadlock rejection,
  missing-owner exit handling, kernel-thread rejection, contended trylock,
  first-waiter attachment and wake, existing PI-state attachment with two
  waiters, eight repeat cycles, decision tables, and failure injection.
  Fallback and C-only passed the eight real locking cases at both CPU counts.
  All runs reached the expected missing-root-filesystem panic. The KASAN logs
  contain no report, and the PREEMPT_RT lockdep logs contain no dependency
  warning.

  Symbol inspection shows ``futex_lock_pi_atomic`` in native
  ``rust/kernel.o``. Native ``kernel/futex/built-in.a`` contains an undefined
  reference and the helper boundary. Fallback and C-only contain their C
  definitions and no Rust production definition. The production linked image
  contains one definition and no PI-owner test symbol. Automatic Rust export
  metadata excludes the production entry and test helpers. C helpers have no
  export entry. Production PREEMPT_RT ``W=1`` futex and Rust targets build
  without a warning. Production SMP4 and SMP1 startup reached the expected
  missing-root-filesystem panic.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass.

  Risk: A wrong owner lookup can attach PI-state to the wrong task. A missed
  lifecycle check can race task exit or exec. A wrong private-key check can
  retain a reference to a freed address space. A wrong atomic update can
  bypass PI unlock. The exit condition is one production definition in every
  configuration class, a clean focused and diagnostic matrix, and matching
  owner, lifecycle, exit-race, PI-state publication, and return order.

Futex PI lock and unlock
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-futex-pi-state`.

  Rust directly defines the production ``futex_lock_pi()`` and
  ``futex_unlock_pi()`` entries. Rust owns PI-state cache preparation, fixed
  waiter and timer setup, atomic owner acquisition, blocking and trylock
  selection, proxy startup and wait cleanup, PI owner repair, stale-waiter
  removal, unlock handoff, direct TID-to-zero release, user-fault and contention
  retry, and robust-unlock completion. C retains futex keys and matching, hash
  buckets, queue and plist layout, PI-state and task layout, bucket and rtmutex
  locks, user access, task and PI-state references, rtmutex proxy operations,
  timers, wake callbacks, private-hash references, and the complete fallback.
  Forty-three narrow helpers expose one key, bucket, queue, lock, timer, rtmutex,
  user-access, reference, callback, or error operation each.

  Test: Native, KASAN, KCSAN, and lockdep pass twelve focused cases at SMP4
  and SMP1. Fallback passes ten cases. C-only passes the eight real locking
  cases. The cases cover uncontended PI lock and unlock, deadlock,
  missing-owner and kernel-thread rejection, contended trylock, first-waiter and
  existing-PI-state handoff, eight repeated cycles, owner decisions, and native
  failure and handoff checks. Every run completes the configured KUnit
  shutdown. KASAN and KCSAN produce no report, and PREEMPT_RT lockdep produces
  no dependency warning.

  Symbol inspection shows both entries in native ``rust/kernel.o``. Native
  ``kernel/futex/built-in.a`` defines neither entry and retains the helper
  boundary. Fallback and C-only retain their C definitions and no Rust
  production definitions. Automatic Rust export metadata excludes both entries
  and test helpers. Modpost rejects an external reference to either entry.

  Risk: A wrong proxy order can deadlock PREEMPT_RT or leave a stale queue
  entry. A wrong owner repair can corrupt the PI-state owner or user TID. A
  wrong unlock handoff can lose the next owner or double-release a PI-state
  reference. A wrong direct unlock retry can turn terminal user contention into
  an endless loop. The exit condition is one production definition for each
  entry in every configuration class, a clean diagnostic matrix, and matching
  bucket, PI wait-lock, rtmutex, owner, queue, and wake order.

Native CFS bandwidth state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-sched-cfs-bandwidth-state`.

  Rust directly defines ``__refill_cfs_bandwidth_runtime()``,
  ``start_cfs_bandwidth()``, ``account_cfs_rq_runtime()``,
  ``throttle_cfs_rq()``, ``unthrottle_cfs_rq()``,
  ``do_sched_cfs_period_timer()``, ``do_sched_cfs_slack_timer()``, and
  ``return_cfs_rq_runtime()``. Rust owns quota refill, burst adjustment,
  runtime assignment and accounting, throttle admission, hierarchy freeze,
  unthrottle recovery, period replenishment, lock-releasing distribution
  decisions, slack refresh, minimum runtime reservation, and runtime return.
  C retains the shared layouts, static key and slice reads, raw locks, RCU
  throttle list, hierarchy and donor task-work callbacks, runtime distribution
  and IPI mechanics, hrtimer operations, rescheduling, and the complete
  fallback. Fifty-six narrow helpers expose one storage, lock, list, callback,
  timer, distribution, or reschedule operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass twelve focused
  cases at SMP4 and SMP1. Fallback and C-only pass three real scheduling cases
  at both CPU counts. The cases cover refill and burst clamping, assignment,
  accounting, period and slack transitions, runtime return, timer startup,
  stage coverage, failure injection, one real task, four concurrent tasks, and
  four repeated task cycles. KASAN and KCSAN produce no report, and PREEMPT_RT
  lockdep produces no dependency warning.

  The adjacent fair-runtime, fair-enqueue, fair-dequeue, fair-wake, and RT/DL
  runtime suites pass 38 cases at SMP4 and 38 cases at SMP1.

  Symbol inspection shows all eight entries in native ``rust/kernel.o``.
  Native ``kernel/sched/built-in.a`` defines none of them and retains the
  helper boundary. Fallback and C-only retain their C definitions and no Rust
  production definitions. Automatic Rust export metadata excludes the
  production entries and test helpers. Modpost rejects an external reference
  to any production or test entry.

  Risk: An inverted empty-load check can skip leaf repair or return too early.
  A stale distribution result can repeat after the throttle list becomes
  empty. A missing catch-up can unthrottle with no runtime. A missing refresh
  or started check can advance a deferred slack timer. A wrong local queue
  count can return runtime while local entities remain queued. The exit
  condition is one production definition for each entry in every
  configuration class, a clean diagnostic matrix, and matching refill,
  throttle, unthrottle, period, slack, and return order.

Native real-time group bandwidth state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-sched-rt-group-state`.

  Rust directly defines ``do_start_rt_bandwidth()``,
  ``start_rt_bandwidth()``, ``sched_rt_bandwidth_account()``,
  ``balance_runtime()``, ``do_sched_rt_period_timer()``,
  ``sched_rt_runtime_exceeded()``, ``tg_rt_schedulable()``,
  ``__rt_schedulable()``, ``tg_set_rt_bandwidth()``,
  ``sched_group_set_rt_runtime()``, ``sched_group_rt_runtime()``,
  ``sched_group_set_rt_period()``, ``sched_group_rt_period()``, and
  ``sched_rt_can_attach()``. Rust owns timer startup, runtime accounting,
  borrowing selection, period traversal, runtime replenishment, unthrottle,
  excess handling, hierarchy admission, configuration conversion, and attach
  policy. C retains the shared layouts, raw locks, hierarchy walks, borrowing
  distribution, timer mechanics, runqueue operations, and the complete
  fallback. Forty-eight narrow helpers expose one low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass nine focused
  cases at SMP4 and SMP1. Fallback and C-only pass three real RT scheduling
  cases at both CPU counts. The cases cover runtime conversion, tuple
  admission, excess policy, borrowing, attach admission, stage coverage,
  failure injection, one real task, four concurrent tasks, and four repeated
  task cycles. The Clang KASAN image reports one pre-existing early x86
  interrupt-controller wild-memory access before scheduler initialization. An
  untouched image built before this package reproduces the same report. No
  KASAN report follows scheduler startup or occurs in the RT group path.
  KCSAN produces no race report. PREEMPT_RT lockdep produces no dependency
  warning.

  The adjacent scheduler matrix passes 59 cases at SMP4 and 59 cases at SMP1.
  It covers RT/DL runtime, fair enqueue, fair dequeue, fair runtime, CFS
  bandwidth, RT group, and fair wake.

  Symbol inspection shows all fourteen entries in native ``rust/kernel.o``.
  Native ``kernel/sched/built-in.a`` defines none of them and retains the
  helper boundary. Fallback and C-only retain their C definitions and no Rust
  production definitions. Automatic Rust export metadata excludes the
  production entries and test helpers.

  Risk: A runtime-excess error can throttle a zero-runtime group, ignore a
  boosted task, or dequeue without a published throttle. A period error can
  read past the runqueue array, skip overrun accounting, or return the wrong
  idle result. An admission error can reject the root tuple, overflow a
  microsecond conversion, or exceed a parent ratio. The exit condition is one
  production definition for each entry in every configuration class and a
  clean focused, adjacent, diagnostic, ABI, and symbol matrix.

Native scheduler utilization clamp state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-sched-uclamp-state`.

  Rust directly defines ``uclamp_validate()``, ``uclamp_reset()``,
  ``__setscheduler_uclamp()``, ``uclamp_idle_value()``,
  ``uclamp_rq_max_value()``, ``__uclamp_update_util_min_rt_default()``,
  ``uclamp_update_util_min_rt_default()``, ``uclamp_eff_value()``,
  ``uclamp_rq_inc_id()``, ``uclamp_rq_dec_id()``, ``uclamp_rq_inc()``,
  ``uclamp_rq_dec()``, ``uclamp_rq_reinc_id()``,
  ``uclamp_update_active()``, ``uclamp_update_active_tasks()``,
  ``uclamp_fork()``, ``uclamp_post_fork()``, ``init_uclamp_rq()``,
  ``init_uclamp()``, ``cpu_util_update_eff()``, and
  ``alloc_uclamp_sched_group()``. Rust owns request validation, reset policy,
  explicit replacement, RT default synchronization, effective value
  aggregation, bucket accounting, active reaccounting, initialization, and
  group propagation. C retains the shared layouts, static branch, locks, RCU
  and CSS traversal, hierarchy, field access, warnings, sysctl storage, cgroup
  request parsing, and the complete fallback. Fifty-two narrow helpers expose
  one low-level operation each.

  Test: Native configurations pass nine focused cases at SMP4 and SMP1.
  Coverage includes fair and RT task lifecycle, four concurrent tasks, four
  repeated cycles, request validation, effective values, bucket aggregation,
  stage coverage, and failure injection. The remaining validation matrix is
  recorded in the package document.

  Symbol inspection shows all twenty-one entries in native
  ``rust/kernel.o``. Native ``kernel/sched/built-in.a`` defines none of them
  and retains the helper boundary. Fallback and C-only retain the C
  definitions and no Rust production definitions. Automatic Rust export
  metadata excludes the production entries and test helpers.

  Risk: A request error can accept a reversed range or enable the static
  branch too early. An effective error can apply the task group cap after the
  system default or retain a stale user-defined flag. An accounting error can
  double-decrement a bucket, retain a stale aggregate maximum, or replace the
  idle maximum. A group error can apply the wrong parent cap or leave active
  tasks in an old bucket. The exit condition is one production definition for
  each entry in every configuration class and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Native timerfd state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-timerfd-state`.

  Rust directly defines ``timerfd_triggered()``, ``timerfd_setup_cancel()``,
  ``timerfd_canceled()``, ``timerfd_get_remaining()``,
  ``timerfd_restart()``, ``timerfd_setup()``, ``timerfd_release()``,
  ``timerfd_poll()``, ``timerfd_read_iter()``, ``do_timerfd_settime()``,
  ``do_timerfd_gettime()``, ``rust_timerfd_create()``,
  ``rust_timerfd_settime()``, and ``rust_timerfd_gettime()``. Rust owns
  create validation, cancellation registration, expiration accounting,
  restart selection, timer setup, poll, read, release, settime, and gettime
  transitions. C retains the shared layouts, waitqueue and cancellation-list
  locks, hrtimer and alarm primitives, descriptor installation, user copies,
  callbacks, architecture syscall wrappers, and the complete fallback.
  Forty-four narrow helpers expose one low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass thirteen
  focused cases at SMP4 and SMP1. Fallback and C-only configurations pass
  nine descriptor and concurrency cases. Coverage includes relative realtime
  clock-base selection, direct user copies, one-shot and periodic expiration,
  read and poll, replacement, cancellation, failure injection, stage counters,
  and four concurrent workers.

  Symbol inspection shows all fourteen production entries in native
  ``rust/kernel.o``. Native ``fs/built-in.a`` defines none of them and
  retains the helper boundary. Fallback and C-only retain the C definitions
  and no Rust production definitions. Automatic Rust export metadata excludes
  the production entries and test helpers.

  Risk: A create error can accept an invalid clock or miss an alarm
  capability check. A restart error can lose a periodic tick or use the wrong
  timer mode. A read error can copy under the timerfd lock or rearm a canceled
  wait. The exit condition is one production definition for each entry in
  every configuration class and a clean focused, adjacent, diagnostic, ABI,
  and symbol matrix.

Native alarm timer state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-alarmtimer-state`.

  Rust directly defines ``alarm_init()``, ``alarmtimer_fired()``,
  ``alarm_start_timer()``, ``alarm_try_to_cancel()``, ``alarm_cancel()``,
  ``alarm_forward()``, ``alarm_forward_now()``,
  ``alarm_expires_remaining()``, ``alarm_clock_getres()``,
  ``alarm_clock_get_ktime()``, ``alarm_clock_timespec()``,
  ``alarm_timer_create()``, and ``alarm_timer_arm()``. Rust owns ordered
  queue transitions, cancellation retry, overrun accounting, delivery,
  relative expiry conversion, clock mapping, POSIX timer creation, and arming.
  C retains the shared layouts, base spinlock, hrtimer and timerqueue
  primitives, RTC and suspend handling, tracepoints, POSIX signal delivery,
  task sleep scheduling, and the complete fallback. Thirty-two narrow helpers
  expose one low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass twelve
  focused cases at SMP4 and SMP1. Fallback and C-only configurations pass
  seven lifecycle and concurrency cases. Coverage includes real RTC clock and
  POSIX timer creation, start and cancel, expiry, remaining time, 64 repeated
  replacements, four concurrent workers, overflow saturation, failure
  injection, and stage counters.

  Symbol inspection shows all thirteen production entries in native
  ``rust/kernel.o``. Native ``kernel/time/built-in.a`` defines none of them
  and retains the helper boundary. Fallback and C-only retain the C
  definitions and no Rust production definitions. The seven public API entries
  remain GPL-exported. Automatic Rust export metadata excludes the clock,
  POSIX timer, delivery, helper, and test entries.

  Risk: A start error can separate the queue and hrtimer states or use the
  wrong relative time. A cancellation error can remove a running queue node or
  leave a callback after cancel. A forwarding error can undercount an exact
  boundary. A POSIX error can miss capability or RTC checks or treat a relative
  expiry as absolute. The exit condition is one production definition for
  each entry in every configuration class and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Native POSIX CPU timer state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-posix-cpu-timer-state`.

  Rust directly defines ``posix_cputimers_group_init()``,
  ``update_rlimit_cpu()``, ``thread_group_sample_cputime()``,
  ``posix_cpu_clock_getres()``, ``posix_cpu_clock_set()``,
  ``posix_cpu_clock_get()``, ``posix_cpu_timer_create()``,
  ``posix_cpu_timer_set()``, ``posix_cpu_timer_get()``,
  ``posix_cpu_timer_del()``, ``posix_cpu_timer_rearm()``,
  ``posix_cpu_timers_exit()``, ``posix_cpu_timers_exit_group()``,
  ``clear_posix_cputimers_work()``, ``posix_cputimers_init_work()``, and
  ``set_process_cpu_timer()``. Rust owns sample selection, timer creation
  order, queue transitions, replacement, overrun accounting, remaining time,
  cancellation retry, process timer updates, exit cleanup, and task-work reset
  order. C retains the shared layouts, locking, RCU and PID lookup, cputime
  sampling, timerqueue primitives, signal and task-work operations, syscall
  adapters, and the complete fallback. Twenty-seven narrow helpers expose one
  low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass ten focused
  cases at SMP4 and SMP1. Fallback and C-only configurations pass seven
  lifecycle and concurrency cases. Coverage includes process and thread clock
  reads, timer creation and deletion, relative and no-signal timers, periodic
  rearming, process initialization, four concurrent queue workers, failure
  injection, and stage counters.

  Symbol inspection shows all sixteen production entries in native
  ``rust/kernel.o``. Native ``kernel/time/built-in.a`` defines none of them
  and retains the helper boundary. Fallback and C-only retain the C
  definitions and no Rust production definitions. Automatic Rust export
  metadata excludes the production entries and test helpers.

  Risk: A creation error can miss a PID reference. A replacement error can
  remove a firing timer or use a stale relative expiry. A rearm error can
  undercount an exact boundary. A process error can use a thread sample for a
  process timer. The exit condition is one production definition for each
  entry in every configuration class and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Native clocksource watchdog state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-clocksource-watchdog-state`.

  Rust directly defines ``watchdog_check_skew_remote()``,
  ``watchdog_check_skew()``, ``clocksource_watchdog()``,
  ``clocksource_watchdog_work()``, ``clocksource_reset_watchdog()``,
  ``clocksource_resume_watchdog()``, ``clocksource_enqueue_watchdog()``,
  ``clocksource_select_watchdog()``, ``clocksource_dequeue_watchdog()``,
  ``__clocksource_watchdog_kthread()``, ``clocksource_watchdog_kthread()``,
  ``clocksource_is_watchdog()``, ``clocksource_mark_unstable()``, and
  ``clocksource_touch_watchdog()``. Rust owns selection, frequency and remote
  CPU validation, result handling, demotion, reset sequencing, and timer and
  work lifecycle. C retains the shared layouts, IRQ-safe locks, timer and
  workqueue primitives, CPU and NUMA topology, clocksource reads and
  conversion, logging, and the complete fallback. Sixty-three narrow helpers
  expose one low-level operation each.

  Test: Native, KCSAN, and PREEMPT_RT with lockdep pass eight focused cases at
  SMP4 and SMP1. Clang KASAN passes the same native matrix. Fallback and
  C-only configurations pass six cases. Coverage includes signed frequency
  deltas, stale-result replacement, source-node ownership, idempotent demotion,
  four concurrent policy workers, failure injection, and stage counters.

  Symbol inspection shows all fourteen production entries in native
  ``rust/kernel.o``. Native ``kernel/time/built-in.o`` defines none of them
  and retains the helper boundary. Fallback and C-only retain the C
  definitions and no Rust production definitions. Automatic Rust export
  metadata excludes the production entries and test helpers.

  Risk: A lock error can take a timer interrupt while a process holds the
  watchdog lock. A result error can retain stale state for the next source. A
  frequency error can treat the delta as unsigned. A list error can miss a
  source or add an already linked node. The exit condition is one production
  definition for each entry in every configuration class and a clean focused,
  adjacent, diagnostic, ABI, and symbol matrix.

Native timer tick broadcast state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-tick-broadcast-state`.

  Rust directly defines ``tick_install_broadcast_device()``,
  ``tick_is_broadcast_device()``, ``tick_broadcast_update_freq()``,
  ``tick_device_uses_broadcast()``, ``tick_receive_broadcast()``,
  ``tick_broadcast_control()``, ``tick_set_periodic_handler()``,
  ``tick_broadcast_offline()``, ``tick_suspend_broadcast()``,
  ``tick_resume_check_broadcast()``, ``tick_resume_broadcast()``,
  ``tick_check_oneshot_broadcast_this_cpu()``,
  ``__tick_broadcast_oneshot_control()``,
  ``tick_broadcast_switch_to_oneshot()``,
  ``hotplug_cpu__broadcast_tick_pull()``,
  ``tick_broadcast_oneshot_active()``, and
  ``tick_broadcast_oneshot_available()``. Rust owns broadcast installation,
  periodic and oneshot transitions, per-CPU entry and exit decisions, suspend
  and resume ordering, offline cleanup, and hotplug handoff. C retains the
  shared device and mask layouts, raw locks, clockevent operations, callbacks,
  hrtimer mechanics, and the complete fallback. Sixty-five narrow helpers
  expose one low-level operation each.

  Test: Native, KCSAN, and PREEMPT_RT with lockdep pass nine focused cases at
  SMP4 and SMP1. Clang KASAN passes the same native matrix. Fallback and
  C-only configurations pass seven cases. Coverage includes candidate
  selection, periodic and oneshot decisions, local shutdown, hotplug pull,
  four concurrent workers, install, control, oneshot, and hotplug failure
  injection, and stage counters.

  Symbol inspection shows all seventeen production entries in native
  ``rust/kernel.o``. Native ``kernel/time/built-in.o`` defines none of them
  and retains the helper boundary. Fallback and C-only retain the C
  definitions and no Rust production definitions. Sixteen entries remain
  unexported, while ``tick_broadcast_control()`` retains its GPL-only export.

  Risk: A lock error can recurse through a callback or clockevent operation.
  An install error can unbalance module references. A oneshot error can miss a
  pending, force, or active mask update. A hotplug error can leave a timer
  bound to a dying CPU. The exit condition is one production definition for
  each entry in every configuration class and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Native timekeeping read state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-timekeeping-read-state`.

  Rust directly defines ``ktime_get_mono_fast_ns()``,
  ``ktime_get_raw_fast_ns()``, ``ktime_get_boot_fast_ns()``,
  ``ktime_get_tai_fast_ns()``, ``ktime_get_real_fast_ns()``,
  ``ktime_get_real_ts64()``, ``ktime_get()``,
  ``ktime_get_resolution_ns()``, ``ktime_get_with_offset()``,
  ``ktime_get_coarse_with_offset()``, ``ktime_mono_to_any()``,
  ``ktime_get_raw()``, ``ktime_get_ts64()``, ``ktime_get_seconds()``,
  ``ktime_get_real_seconds()``, ``__ktime_get_real_seconds()``,
  ``ktime_get_raw_ts64()``, ``getboottime64()``,
  ``ktime_get_coarse_real_ts64()``,
  ``ktime_get_coarse_real_ts64_mg()``,
  ``ktime_get_real_ts64_mg()``, ``ktime_get_coarse_ts64()``, and
  ``ktime_get_update_offsets_now()``. Rust owns fast latch retry, protected
  snapshots, clock-domain selection, coarse and multigrain ordering, seconds
  access, and hrtimer offset refresh. C retains the shared layouts, clocksource
  conversion, seqcount and latch primitives, raw atomic access, warning
  emission, scalar conversion, and the complete fallback. Nineteen narrow
  helpers expose one low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass seven focused
  cases at SMP4 and SMP1. Fallback and C-only configurations pass five cases.
  Coverage includes NMI-safe fast paths, timespec representations, wall offsets,
  multigrain ordering, four concurrent workers, failure injection, and stage
  counters.

  Symbol inspection shows all twenty-three production entries in native Rust
  objects. The five fast readers use a separate Rust object without patchable
  function entries. Fallback and C-only retain the C definitions and no Rust
  production definitions. Four entries remain unexported, four retain ordinary
  exports, and fifteen retain GPL-only exports. Native export metadata stays in
  ``rust/exports.c``.

  Risk: An instrumented fast reader can break NMI use. A sequence error can
  publish an invalid snapshot. A multigrain error can move time backward. A
  no-instrument error can recurse through diagnostics. The exit condition is one
  production definition for each entry in every configuration class and a clean
  focused, adjacent, diagnostic, ABI, and symbol matrix.

Native UDP send and checksum state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-udp-send-state`.

  Rust directly defines ``udp_send_skb()``, ``udp_push_pending_frames()``,
  ``udp_flush_pending_frames()``, ``udp_splice_eof()``, ``udp4_hwcsum()``, and
  ``udp_set_csum()``. Rust owns UDP header construction, GSO size and segment
  validation, checksum selection, send-buffer error conversion, corked pending
  publication, push and flush ordering, splice completion, and fragment-list
  checksum collection. C retains the socket, UDP, skb, flow, cork, and checksum
  layouts, socket locks, user copy, route lookup, IP output, checksum
  primitives, statistics, diagnostics, and the complete fallback. Forty-three
  narrow helpers expose one low-level operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass eight focused
  cases at SMP4 and SMP1. Fallback and C-only configurations pass seven cases.
  Coverage includes loopback send, corked send, pending flush, splice
  completion, linear hardware checksums, checksum policy, four concurrent
  workers, failure injection, and event counters. The Native adjacent matrix
  passes ``udp_core`` (eight cases), ``route_neigh_lifecycle`` (eight cases),
  and ``network_tx_qdisc`` (ten cases) at both CPU counts.

  Symbol inspection shows all six production entries in native
  ``rust/kernel.o``. Native ``net/ipv4/udp.o`` defines none of them and retains
  the helper boundary. Fallback and C-only retain the C definitions and no Rust
  production definitions. Four entries remain unexported,
  ``udp4_hwcsum()`` retains its GPL-only export, and ``udp_set_csum()`` retains
  its ordinary export.

  Risk: A GSO error can publish an unsupported segment size or count. A
  checksum error can select the wrong policy. An ownership error can leak an
  skb on validation failure. The exit condition is one production definition
  for each entry in every configuration class and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Native UDP datagram receive state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-udp-receive-state`.

  Rust directly defines ``udp_recvmsg()``, ``udp_read_skb()``,
  ``skb_consume_udp()``, and ``udp_ioctl()``. Rust also owns receive queue
  checksum retry, peek and truncation decisions, receive memory release,
  encapsulation fallback, unicast and multicast delivery, GSO retry, enqueue
  admission, and receive error conversion. C retains the socket, UDP, skb,
  queue, flow, message, and address layouts, locks, RCU hash traversal, packet
  copy, filters, XFRM, netfilter, checksum primitives, statistics, diagnostics,
  and the complete fallback. Seventy-five narrow helpers expose one low-level
  operation each.

  Test: Native configurations pass nine focused cases at SMP4 and SMP1.
  Fallback and C-only configurations pass seven cases. Coverage includes IPv4
  and IPv6 loopback receive, peek, truncation and ``MSG_TRUNC`` length, queue
  ioctls, read-actor delivery, copy and enqueue failure injection with
  statistics, four concurrent workers, and stage counters. The Native adjacent
  matrix passes ``udp_core`` (eight cases), ``udp_send_state`` (eight cases),
  ``route_neigh_lifecycle`` (eight cases), ``network_rx_dispatch`` (fourteen
  cases), and ``network_tx_qdisc`` (ten cases) at both CPU counts. Native,
  fallback, and C-only symbol inspection show one definition for each direct
  entry. Native Rust objects define the production entries, while native C
  objects and fallback and C-only configurations define none of the Rust
  production entries. All four direct and four internal production entries
  remain unexported.

  Risk: A truncation error can publish the wrong return length or lose the peek
  offset. A checksum error can leave a bad packet queued or charge receive
  memory twice. An ownership error can leak an skb after a copy, filter,
  encapsulation, or queue failure. A multicast error can leave a clone
  unowned. The exit condition is one production definition for each entry in
  every configuration class and a clean focused, adjacent, diagnostic, symbol,
  and ABI matrix.

Native TCP send admission and queue state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-tcp-send-state`.

  Rust directly defines ``tcp_sendmsg()``, ``tcp_sendmsg_locked()``,
  ``tcp_sendmsg_fastopen()``, ``tcp_rate_check_app_limited()``, and
  ``tcp_splice_eof()``. Rust owns Fast Open admission and connection
  publication, ancillary error deferral, zerocopy and splice mode selection,
  zerocopy request and devmem binding lifetime, stream and memory waits,
  payload append, write-sequence publication, application-limited accounting,
  push dispatch, partial-result cleanup, and terminal error recovery. C retains
  socket, TCP, skb, page-fragment, memory, route, iovec, callback, and
  transport layouts and primitives. Sixty narrow helpers expose one field,
  allocation, copy, queue, wakeup, or transport operation each.

  Test: Native configurations pass ten focused cases at SMP1 and SMP4.
  Fallback and C-only configurations pass nine cases. Coverage includes
  ordinary send, ``MSG_MORE`` and ``MSG_EOR``, splice EOF, zerocopy rejection,
  splice pages, application-limited accounting, Fast Open rejection,
  send-shutdown errors, four concurrent workers, and representative
  one-shot failure injection.

  Risk: A Fast Open error can leak its request or publish a failed connect. A
  zerocopy error can leak a request or devmem binding. A wait or partial-send
  error can lose completed bytes, wake the wrong waiter, or retain an empty
  write tail. The exit condition is one production definition for each entry
  in every configuration class and a clean focused, adjacent, diagnostic,
  symbol, and ABI matrix.

Native TCP write-queue and memory state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-tcp-write-queue-state`.

  Rust directly defines ``tcp_enter_memory_pressure()``,
  ``tcp_leave_memory_pressure()``, ``tcp_stream_memory_free()``,
  ``tcp_wmem_schedule()``, ``tcp_mark_push()``, ``tcp_skb_entail()``, and
  ``tcp_write_queue_purge()``. Rust owns pressure collision and duration
  accounting, notsent low-water admission, forced write-memory fallback, skb
  sequence and flag initialization, queue publication and charging order,
  Nagle state clearing, idle-start checks, push marking, and queue teardown.
  C retains socket, TCP, skb, page-fragment, accounting, statistics,
  allocation, and transport layouts and primitives.

  Test: Native configurations pass eight focused cases at SMP1 and SMP4.
  Fallback and C-only configurations pass seven cases. Coverage includes
  pressure publication, stream-memory thresholds, write-budget scheduling,
  skb entail and metadata, push marking, queue purge, four concurrent workers,
  and representative one-shot failure injection.

  Risk: A pressure collision can lose duration accounting. A write-budget
  error can over-admit or strand forward allocation. A queue error can publish
  metadata before ownership or free an skb out of order. The exit condition is
  one production definition for each entry in every configuration class and a
  clean focused, adjacent, diagnostic, symbol, and ABI matrix.

Native TCP loss detection and recovery state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-tcp-loss-recovery-state`.

  Rust directly defines ``tcp_clear_retrans()``, ``tcp_mark_skb_lost()``,
  ``tcp_rack_skb_timeout()``, ``tcp_rack_mark_lost()``,
  ``tcp_rack_reo_timeout()``, ``tcp_newreno_mark_lost()``, and
  ``tcp_enter_recovery()``. Rust owns loss-bit transitions, retransmit-hint
  order, RACK window selection, timestamp-sorted scans, reordering timers,
  NewReno head selection, undo initialization, retransmit accounting,
  congestion-window reduction initialization, and recovery publication. C
  retains socket, TCP, skb, congestion-control, timer, and statistics layouts
  and primitives.

  Test: Native configurations pass ten focused cases at SMP1 and SMP4.
  Fallback and C-only configurations pass nine cases. Coverage includes
  retransmit clearing, loss accounting, RACK timeout calculation, RACK queue
  scans and boundary handling, reordering timeout, NewReno selection,
  recovery entry, four concurrent workers, and nine one-shot failure stages.

  Risk: A counter update can precede the retransmit hint. A RACK scan can
  cross its sorted boundary or remove the wrong skb. Recovery entry can skip
  undo or congestion state. The exit condition is one production definition
  for each entry in every configuration class and a clean focused, adjacent,
  diagnostic, symbol, and ABI matrix.

Native generic socket option state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-socket-option-state`.

  Rust directly defines ``sk_setsockopt()`` and ``sk_getsockopt()``. Rust owns
  generic option dispatch, argument and permission ordering, unlocked and
  locked selection, buffer and timeout transitions, timestamp and ancillary
  flags, interface binding, result lengths, error publication, and socket lock
  release. C retains socket, protocol, device, BPF, security, and credential
  layouts and primitives.

  Test: Native configurations pass 17 focused cases at SMP1 and SMP4.
  Fallback and C-only configurations pass 16 cases. Coverage includes
  unlocked state, buffers, timeouts, binding, Unix ancillary state,
  timestamping, metadata, linger limits, pacing compatibility, concurrency,
  adjacent socket state, and nine failure stages.

  Risk: An option can enter the wrong locking path, omit a release, change a
  signed or width-sensitive conversion, or publish state before validation.
  The exit condition is one production definition for each entry in every
  configuration class and a clean focused, adjacent, diagnostic, symbol, and
  ABI matrix.

Native driver probe state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-driver-probe-state`.

  Rust directly defines ``really_probe()``. Rust owns probe admission, forced
  and dependency deferral, resource validation, driver assignment, pinctrl and
  DMA ordering, power-domain activation, driver callback dispatch,
  callback-error normalization, sysfs and group publication, debug test-remove
  rebind, reverse cleanup, final sync, and bind publication. C retains device,
  driver, bus, power-domain, pinctrl, DMA, sysfs, notification, lock,
  reference, and logging boundaries. Twenty-six narrow helpers expose one
  layout, callback, cleanup, runtime-PM, sysfs, pinctrl, DMA, notification, or
  logging operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT pass eight focused cases at
  SMP1 and SMP4. Native, fallback, C-only, KASAN, KCSAN, and RT pass 16
  device-model adjacent cases per CPU. The combined matrix passed 256 cases.
  Coverage includes successful normalization, deferred and ordinary callback
  errors, every cleanup mask, one-shot failure injection, stage counters,
  four concurrent observers, real driver and device lifecycles, bus rollback,
  and platform matching.

  Risk: A probe can start before readiness or lose a defer result. A cleanup
  error can leave sysfs, DMA, power-domain, or device-link state active. A
  test-remove or callback error can publish success early or use the wrong
  sign. The exit condition is one direct production definition with complete
  fallback and clean focused, adjacent, diagnostic, symbol, ABI, and
  production boot evidence.

Native device-link state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-device-link-state`.

  Rust directly defines device-link admission, deletion, supplier checks,
  synchronized-state pause and resume, driver-presence transitions, consumer
  unbind, and purge. Rust owns duplicate-link promotion, runtime-PM rollback,
  initial-state selection, reverse dependency rejection, synchronized-state
  deferral, and reverse deletion order. C retains device and link layouts,
  list, kref, runtime-PM, driver-core lock, firmware traversal, device
  registration, sysfs, logging, and complete fallback boundaries. Sixty-one
  narrow helpers expose one retained operation each. The three public link
  APIs retain their existing GPL-only exports. No helper or test control is
  exported.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT pass all 12 cases on SMP1 and
  SMP4. The cases cover every initial-state pair, invalid and unregistered
  admission, stateless duplicate references, managed deferral,
  stateless-to-managed promotion, reverse dependency rejection and runtime-PM
  rollback, force-bind through cleanup, nested synchronized-state pause, stage
  reset and bounds, and four workers with real concurrent link creation and
  deletion. All seven configurations pass 16 adjacent cases on both CPU counts.
  The package matrix passes 320 of 320 selected cases. KASAN, KCSAN, and
  PREEMPT_RT report no package-related diagnostic. Production SMP1 and SMP4
  start, the public GPL ABI module builds, and modpost rejects unexported test
  and internal imports.

  Risk: A rejected link can leak a runtime-PM or kref reference. A supplier
  can unbind while a consumer is probing or active. A synchronized-state
  callback can run before its last consumer link becomes active. The exit
  condition is native definition of all 14 production entries, a complete C
  fallback, and a clean focused, adjacent, diagnostic, symbol, ABI, and boot
  matrix.

Native runtime PM state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-pm-runtime-state`.

  Rust directly defines 18 production entries for reference, idle, suspend,
  resume, disable, status, autosuspend, allow, barrier, block, enable, forbid,
  conditional reference, irq-safe, no-callback, unblock, and scheduled suspend
  state. Rust owns concurrent transition ordering, parent and supplier
  propagation, deferred resume, callback failure recovery, enable nesting,
  barriers, and autosuspend policy. C retains device-power layouts,
  spinlocks, waitqueues, callbacks, workqueue and hrtimer delivery, accounting,
  tracing, wake IRQs, device-link traversal, sysfs, and the complete fallback.
  Ninety-one narrow helpers expose one retained operation each. The 16
  existing public exports remain GPL-only. The block and unblock entries,
  internal locked entries, helpers, and test controls remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass all 16 cases on SMP1
  and SMP4. KCSAN passes three consecutive rounds on the final source. All
  seven configurations pass 16 adjacent device-model cases on both CPU counts.
  The selected matrix passes 352 of 352 cases. Production SMP1 and SMP4 start,
  the public GPL module builds, and modpost rejects all three audited internal
  imports.

  Risk: A transition can leak a usage or parent reference, publish the wrong
  status, lose a parent error, or damage deferred resume state. The exit
  condition is one native definition for every selected entry, a complete C
  fallback, and a clean focused, adjacent, diagnostic, symbol, ABI, and
  production boot matrix.

Native sysfs attribute state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-sysfs-attribute-state`.

  Rust directly defines 14 regular and binary attribute production entries,
  plus five regular and binary callback entries. Rust owns admission,
  operation-table and callback selection, batch rollback, group lookup, mode
  changes, active protection, self removal, read and write bounds, reference
  release, and failure recovery. C retains kobject, kernfs, attribute,
  operation-table, sequence-file, and callback layouts. C also retains lock
  and RCU assertions, kernfs and kobject primitives, namespace lookup, inode
  size access, diagnostics, and the complete fallback. Thirty-nine narrow
  helpers expose one retained operation each. The 12 existing public entries
  remain GPL-only. The two internal add entries, five callbacks, helpers, and
  test controls remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass all 16 cases on SMP1
  and SMP4. KCSAN passes two additional stability rounds on the final source.
  All seven test configurations pass 29 adjacent kobject, lifecycle, and
  platform cases on both CPU counts. The selected matrix passes 534 of 534
  cases. Production starts at SMP1 and SMP4, the public GPL module builds, and
  modpost rejects imports of the two internal entries and five callbacks.

  Risk: An admission error can reach kernfs with invalid state. A callback can
  use an unbounded count or return the wrong buffer length. A batch can leave
  a partial result. Group or active-protection paths can leak a node or object
  reference. The exit condition is one native definition for every selected
  entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
  symbol, ABI, documentation, and production boot matrix.

Native DMA mapping and synchronization state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-dma-mapping-sync-state`.

  Rust directly defines 18 public mapping, synchronization, and mmap query
  entries, plus two internal scatter-gather and synchronization-policy
  entries. Rust owns direction and mask admission, coherent and MMIO
  admission, direct, architecture-direct, IOMMU, and operations-table route
  order, mapping error normalization, scatter-gather count publication,
  synchronization admission, skip-synchronization policy, and failure
  recovery. C retains the DMA, device, operations-table, scatter-gather, page,
  and VMA layouts. C also retains architecture and IOMMU primitives, callback
  ABI, KMSAN, tracepoints, diagnostics, and the complete fallback. Eighty-two
  narrow helpers expose one retained operation each. Six public entries remain
  GPL-only and 12 remain ordinary exports. The two internal entries, helpers,
  test controls, and KUnit suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass all 14 cases on SMP1
  and SMP4. KCSAN passes two additional stability rounds on the final source.
  All seven test configurations pass 16 adjacent dmapool, device lifecycle, or
  devres cases on both CPU counts. The selected matrix passes 388 of 388
  cases. Production starts at SMP1 and SMP4, the public GPL module builds, and
  modpost rejects both internal imports.

  Risk: A route can call the wrong mapping backend. A scatter-gather failure
  can publish a wrong count. A missing callback can become a null call. An
  IOMMU or operations-table synchronization can be skipped. The exit condition
  is one native definition for every selected entry, a complete C fallback,
  and a clean focused, adjacent, diagnostic, symbol, ABI, documentation, and
  production boot matrix.

Native deferred-probe state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-deferred-probe-state`.

  Rust directly defines 12 deferred-probe queue, retry, blocking, timeout,
  reason, dependency, and late-init entries. Rust owns queue admission,
  duplicate suppression, pending-to-active promotion, trigger ordering and
  retrigger decisions, active-list retry progress, probe blocking, dependency
  results, timeout extension and expiry, pending diagnostics, and late-initcall
  ordering. C retains the device-private and list layouts, mutex, pending and
  active storage, state flags, work and delayed-work objects, device
  references, PM movement, bus probing, firmware-device-link transitions,
  diagnostics, debugfs output, boot-parameter parsing, and the complete
  fallback. Forty-three narrow helpers expose one retained operation each.
  The dependency-check entry retains its GPL-only export. The other eleven
  entries, helpers, test controls, and KUnit suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass all 13 cases on SMP1
  and SMP4. KCSAN passes two additional stability rounds on the final source.
  All seven test configurations pass the adjacent dmapool, device lifecycle,
  and devres suites on both CPU counts. The 14 cells pass 220 adjacent cases.
  The selected matrix passes 376 of 376 cases. Production starts at SMP1 and
  SMP4. The public GPL module builds, a proprietary import of the GPL-only
  entry is rejected, and modpost rejects all eleven internal imports.

  Risk: A duplicate node or stale reason can corrupt queue membership. A
  pending device can remain stranded after a trigger. A retry can lose a
  device reference or hold the queue mutex across bus probing. A timeout or
  initcall transition can run in the wrong order. The exit condition is one
  native definition for every selected entry, a complete C fallback, and a
  clean focused, adjacent, diagnostic, symbol, ABI, documentation, and
  production boot matrix.

Wave 6 Stage P gate
  Status: ``passed``.

  Evidence: :doc:`native-wave6-stage-p`.

  The six Stage P packages cover driver probe, device links, runtime PM,
  sysfs attributes, DMA mapping and synchronization, and deferred probing.
  The integrated Native image enabled only these six suites.

  Test: The image passed 79 cases at SMP1 and 79 at SMP4, for 158 of 158
  selected integrated cases. The package matrices retain fallback, C-only,
  KASAN, KCSAN, PREEMPT_RT, symbol, ABI, adjacent, and Production evidence.
  Production started at both CPU counts and reached the expected
  missing-root-filesystem panic.

  Risk: A phase-order defect can strand a device, corrupt a link or queue, lose
  a PM or DMA reference, publish a sysfs callback result early, or select the
  wrong mapping or retry route. The exit condition is one owned native entry
  for every selected production path and a clean integrated, fallback,
  diagnostic, ABI, documentation, and production matrix.

Native memblock reservation state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-memblock-reservation-state`.

  Rust directly defines ``__memblock_reserve()``, ``memblock_free()``,
  ``memblock_phys_free()``, ``memblock_reserved_mark_noinit()``, and
  ``memblock_reserved_mark_kern()``. Rust owns reservation admission, range-add
  error propagation, virtual-to-physical free dispatch, post-boot reserved
  removal and buddy-release policy, and reserved flag selection. C retains
  the memblock type and region layouts, region arrays, splitting and merging,
  array growth, physical memory discovery, page conversion, buddy release,
  kmemleak integration, diagnostics, init-section variants, and the complete
  fallback. Eleven narrow helpers expose one retained range, policy, logging,
  conversion, allocation, or diagnostic operation each. All five production
  entries, helpers, test controls, and the KUnit suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass 84 focused cases on
  SMP1 and SMP4, with one expected SMP1 concurrency skip per configuration.
  KCSAN passes two additional stability rounds with 42 more cases and two
  expected skips. The focused cases cover nonempty and zero-size reservations,
  interior removal and splitting, both reserved flags, public post-boot policy
  matrices, error propagation, one-shot failure injection, bounds and reset
  behavior, and four concurrent observers. All seven test configurations
  pass 424 adjacent page-allocation, page-fragment, and vmalloc cases. The
  selected matrix passes 550 cases. Fallback and C-only retain the complete C
  implementation. Production SMP1 and SMP4 reach the expected
  missing-root-filesystem panic.

  Risk: A lost range-add error can publish a partial reservation. A wrong
  post-boot decision can remove or release memory too early. A missing
  ``__init_memblock`` equivalent can leave early-only code reachable after
  init memory is released. The exit condition is one native definition for
  every selected entry, a complete C fallback, matching section ownership,
  and a clean focused, adjacent, diagnostic, symbol, documentation, and
  production boot matrix.

Native page-owner state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-page-owner-state`.

  Rust directly defines ``__reset_page_owner()``, ``__set_page_owner()``,
  ``__folio_set_owner_migrate_reason()``, ``__split_page_owner()``, and
  ``__folio_copy_owner()``. Rust owns allocation and free publication, owner
  bit transitions, stack recursion fallback, stack-record page accounting,
  split-order propagation, migration reasons, and migration-handle balancing.
  C retains page-extension storage and iteration, stack capture, stack-depot
  and stack-list storage, page and folio layouts, reference counts, early
  lifecycle, debug output, read-only page-owner inspection, and the complete
  fallback. Fifteen narrow helpers expose retained operations. The five
  entries, helpers, test controls, and KUnit suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass 72 focused cases on
  SMP1 and SMP4, with eight expected SMP1 concurrency skips. KCSAN passes two
  additional stability rounds with 36 more cases and four expected skips. The
  focused cases cover allocation and free publication, split order, migration
  reason, owner and handle transfer, failure injection, bounds and reset,
  stack-record balance, recursion fallback, concurrent state transitions, and
  concurrent observers. All seven test configurations pass 335 adjacent
  page-allocation, pageblock, and folio-migration cases with seven expected
  SMP1 concurrency skips. Fallback and C-only retain the complete C
  implementation. Production SMP1 and SMP4 reach the expected
  missing-root-filesystem panic.

  Risk: A missing owner bit or wrong page count can corrupt stack accounting.
  An unbalanced migration exchange can subtract the wrong record when either
  folio is released. A stale split order can misgroup mixed and dump output.
  The exit condition is one native definition for every selected entry, a
  complete C fallback, balanced stack ownership, and a clean focused,
  adjacent, diagnostic, symbol, ABI, documentation, and production matrix.

Wave 6 opt-in page-owner state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-page-owner-state`.

  The package keeps ``PAGE_OWNER`` as the feature switch and adds
  ``RUST_PAGE_OWNER_STATE`` as the native implementation switch. Focused tests
  depend on the native switch. Every focused image initializes the page
  extension client with ``page_owner=on``.

  Test: The eight-build W=1 matrix covers native, fallback, C-only, KASAN
  fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.
  Fallback and C-only exclude the Rust production entries. Production
  excludes the KUnit suite. All five selected entries remain ordinary
  unexported kernel functions.

  Risk: Test allocation can obscure stack-count balance when unrelated page
  events run in the test task. The focused counters therefore filter on the
  current test task and stop before final count assertions.

Native zswap pool state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-zswap-pool-state`.

  Rust directly defines ``zswap_pool_create()``, ``zswap_pool_destroy()``,
  ``__zswap_pool_empty()``, ``__zswap_pool_release()``, ``zswap_pool_tryget()``,
  ``zswap_pool_get()``, ``zswap_pool_put()``, ``zswap_pool_current()``,
  ``zswap_pool_current_get()``, and ``zswap_pool_find_get()``. Rust owns pool
  construction and rollback, initial reference ownership, current and
  compressor lookup, failed tryget handling, empty transitions, RCU release
  ordering, delayed-work publication, final reference exit, and destruction
  ordering. C retains the pool and crypto-context layouts, crypto compressor
  and zsmalloc allocation, per-CPU context allocation, CPU-hotplug instance
  registration, per-CPU references, RCU and list primitives, lock assertion,
  workqueue storage, global tunables, diagnostics, and the complete fallback.
  Thirty narrow helpers expose one retained operation each. All ten production
  entries, helpers, test controls, and the KUnit suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass 52 focused cases on
  SMP1 and SMP4, with four expected SMP1 concurrency skips. KCSAN passes two
  additional stability rounds with 26 more cases and two expected skips. The
  focused cases cover null inputs, creation and delayed release, held
  references, one-shot failure injection at all three construction stages,
  current and compressor lookup, stage bounds and reset, and four concurrent
  acquisitions. All seven test configurations pass 335 adjacent
  page-allocation, pageblock, and folio-migration cases with seven expected
  SMP1 concurrency skips. Fallback and C-only retain the complete C
  implementation. Production SMP1 and SMP4 report the lzo pool and reach the
  expected missing-root-filesystem panic.

  Risk: An incomplete rollback can leave CPU-hotplug, per-CPU, zsmalloc, or
  reference state active. A lookup can acquire a dead reference or dereference
  a null current pool. The empty transition can remove a pool without the lock
  or schedule release before work initialization. Release can destroy before
  RCU readers leave or skip cleanup after the nonzero-reference warning. The
  exit condition is one native definition for every selected entry, a complete
  C fallback, balanced reference ownership, and a clean focused, adjacent,
  diagnostic, symbol, ABI, documentation, and production boot matrix.

Native userfaultfd context state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-userfaultfd-state`.

  Rust directly defines ``new_userfaultfd()``, ``userfaultfd_ctx_get()``,
  ``userfaultfd_ctx_put()``, ``userfaultfd_features()``,
  ``userfaultfd_is_initialized()``, ``userfaultfd_wp_async_ctx()``,
  ``userfaultfd_rwp_async_ctx()``, ``userfaultfd_api()``,
  ``userfaultfd_release()``, ``userfaultfd_poll()``, and
  ``userfaultfd_ioctl()``. Rust owns context construction, initial fd
  publication, construction rollback, reference acquisition and final release,
  one-time API feature negotiation, release ordering, poll readiness, ioctl
  admission, and operation dispatch. C retains the context layout, anonymous
  inode and fd tables, slab cache, waitqueues, user copies, VMA and page-table
  operations, fault delivery, runtime feature draining, and the complete
  fallback. Forty-five narrow helpers expose retained primitives or operation
  bodies. All eleven production entries, helpers, test controls, and the KUnit
  suite remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT pass 44 focused cases on
  SMP1 and SMP4, with four expected SMP1 concurrency skips. KCSAN passes two
  additional stability rounds with 22 more cases and two expected skips. The
  focused cases cover null contexts and invalid flags, fd creation and
  nonblocking poll, one-time API negotiation, duplicate negotiation rejection,
  a held reference across fd release, one-shot creation and API failures, stage
  bounds and reset, and four concurrent reference workers. All seven test
  configurations pass 284 adjacent anonymous-page-fault, write-protect-fault,
  and process-VM-access cases at SMP1 and SMP4. Fallback and C-only retain the
  complete C implementation.

  Risk: A failed publication can leak the initial context or mm reference. A
  final free can race with a fault, event, poll waiter, VMA teardown, or file
  release. A partial API exchange can expose an unusable feature set, and a
  wrong ioctl decode can execute an operation with the wrong direction or size.
  The exit condition is one native definition for every selected entry, a
  complete C fallback, balanced context and mm ownership, and a clean focused,
  adjacent, diagnostic, symbol, ABI, documentation, and production boot
  matrix.

Native io_uring request state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-io-uring-request-state`.

  Rust directly defines ``io_req_ref_inc_not_zero()``,
  ``io_req_ref_put_and_test_atomic()``, ``io_req_ref_put_and_test()``,
  ``io_req_ref_get()``, ``io_req_ref_put()``, ``__io_req_set_refcount()``, and
  ``io_req_set_refcount()``. Rust owns conditional reference acquisition,
  intermediate and final release selection, overflow admission, warning
  ordering, and one-shot optional refcount initialization. C retains the
  ``io_kiocb`` and atomic layouts, the refcount flag, data-race and atomic
  primitives, warning sites, io-wq, task-work, linked requests, completion
  policy, and the complete inline fallback. Eleven narrow helpers expose only
  those retained primitives. All seven production entries and test controls
  remain unexported.

  Test: Native, KASAN native, KCSAN, and PREEMPT_RT passed 44 focused cases
  with four expected SMP1 concurrency skips. Two additional KCSAN stability
  rounds passed 22 cases with two expected skips. All seven test
  configurations passed 290 adjacent refcount, task-work, and eventpoll cases.
  Fallback and C-only retain the complete inline C implementation.

  Risk: An increment from zero or an unmarked request breaks the lifetime
  contract. A missed overflow observation can wrap a count. A repeated init
  can replace a live count, and a wrong final transition can free a request
  with users. The exit condition is one native definition for every selected
  entry, a complete fallback, balanced references, and a clean focused,
  adjacent, diagnostic, symbol, ABI, documentation, and production boot
  matrix.

Native netlink message state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-netlink-message-state`.

  Rust directly defines ``__nlmsg_put()``, ``netlink_ack()``,
  ``netlink_rcv_skb()``, and ``nlmsg_notify()``. Rust owns header construction,
  ACK payload and rollback selection, extended-ACK admission, request-stream
  validation, callback handling, request removal, notification reference
  ordering, and delivery error normalization. C retains socket-buffer,
  message, extended-ACK, and socket layouts, allocation and tailroom
  primitives, transport delivery, attribute encoding, warning sites, and the
  complete fallback. Eighteen narrow helpers expose only those retained
  operations. All four production entries retain ordinary exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT run the focused suite at
  SMP1 and SMP4. Two further KCSAN rounds pass both CPU counts. All seven test
  configurations pass 412 SMP1 and SMP4 executions across 206 distinct SKB
  lifecycle, SKB fragment lifecycle, and socket send/receive cases. A GPL
  external-module probe links with all four ordinary exports. Fallback and
  C-only retain the complete C implementation.

  Risk: A wrong aligned length can expose partial messages. An incomplete ACK
  rollback can retain an unpublished skb or lose the original request.
  Incorrect receive removal can skip or replay a message. Notification
  reference imbalance can free or leak an skb. The exit condition is one
  native definition for every selected entry, a complete fallback, balanced
  ownership, and a clean focused, adjacent, diagnostic, symbol, ABI,
  documentation, and production boot matrix.

Native generic XDP action state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-xdp-action-state`.

  Rust directly defines ``do_xdp_generic()`` and ``generic_xdp_tx()``.
  Rust owns PASS, DROP, TX, REDIRECT, ABORTED, and invalid verdict selection,
  warning and exception order, BPF network context lifetime, redirect failure
  handling, transmit queue decisions, and final skb release. C retains skb
  preparation, BPF execution, redirect queues, transmit locks, driver
  callbacks, tracing, statistics, and the complete fallback. Sixteen narrow
  helpers expose only those retained operations.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT passed 54 focused cases
  with six expected SMP1 concurrency skips. Two KCSAN stability rounds are
  included. All seven test configurations passed 630 adjacent network RX,
  network TX, skb fragment, and skb lifecycle cases with no skips. Fallback
  and C-only retain both C implementations. ``do_xdp_generic()`` retains its
  GPL export and ``generic_xdp_tx()`` remains unexported. A GPL external
  module linked against the retained export.

  Risk: A wrong verdict can release a passed frame or retain a dropped frame.
  A context return path can leave BPF state set. A TX decision can release a
  driver-owned frame or retain an unconsumed frame. The exit condition is one
  native definition for both entries, balanced ownership, and a clean focused,
  adjacent, diagnostic, symbol, ABI, documentation, and production boot
  matrix.

Native tracepoint probe state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-tracepoint-state`.

  Rust directly defines ``tracepoint_probe_register_prio_may_exist()``,
  ``tracepoint_probe_register_prio()``, ``tracepoint_probe_register()``,
  ``tracepoint_probe_unregister()``, and ``for_each_kernel_tracepoint()``.
  Rust owns priority insertion, duplicate detection, probe-array replacement,
  allocation rollback, permanent stub degradation, static-key and static-call
  publication order, RCU and SRCU transition state, extension rollback, and
  built-in tracepoint iteration. C retains tracepoint and probe layouts, the
  global mutex, allocation and deferred-release primitives, static-key and
  static-call operations, extension callback ABI, linker-section access, and
  the complete fallback. Twenty-two narrow helpers expose only those retained
  operations.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT passed 102 focused cases
  with six expected SMP1 concurrency skips. Two further KCSAN rounds are
  included. All seven test configurations passed 98 adjacent kprobes cases at
  SMP1 and SMP4. Fallback and C-only retain all five C implementations. All
  five entries retain GPL exports. A GPL external module linked against all
  five exports in Native and Fallback builds.

  Risk: A wrong priority or duplicate decision changes callback order. An
  incomplete replacement or transition can expose stale callbacks or data.
  Failed extension rollback and premature probe release can leave callbacks
  registered or freed. The exit condition is one native definition for every
  selected entry, a complete fallback, exact publication order, balanced
  callback lifetime, and a clean focused, adjacent, diagnostic, symbol, ABI,
  documentation, and production boot matrix.

Native performance-event execution state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-perf-event-state`.

  Rust directly defines ``perf_event_disable()``, ``perf_event_enable()``,
  ``perf_event_refresh()``, ``perf_event_pause()``,
  ``perf_event_read_value()``, and ``perf_event_addr_filters_sync()``. Rust
  also defines twelve shared internal state entries for event and group
  scheduling, local and cross-CPU transition selection, refresh, and locked
  value aggregation. Rust owns state publication, active CPU ordering, PMU add
  and transaction rollback, pending disable handling, ERROR recovery,
  refresh admission, pause and reset, child value aggregation, and filter
  generation publication. C retains event, context, and PMU layouts, context
  and child locks, cross-CPU calls, timekeeping, cgroup hooks, list traversal,
  PMU callbacks, and the complete fallback. Seventy-five narrow helpers
  expose only those retained operations.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT passed 102 focused cases
  with six expected SMP1 concurrency skips. Three KCSAN rounds are included.
  All seven test configurations ran the adjacent ``hw_breakpoint`` suite at
  SMP1 and SMP4. The 14 boots passed 63 cases and recorded 63 expected SMP1
  constraint skips. Fallback and C-only retain all six C implementations.
  Native ``kernel/events/core.o`` retains exactly 75 helpers and does not
  define a selected entry. All six entries retain GPL exports. A GPL external
  module linked against all six exports in Native and Fallback builds.
  Production SMP1 and SMP4 reached only the expected missing-root panic.

  Risk: Wrong eligibility can omit a reschedule or add an inactive event to a
  PMU. A publication order error can expose ACTIVE with a stale ``oncpu``. A
  missed group rollback can unbalance PMU adds and deletes. Incorrect refresh,
  pause, aggregation, or filter generation handling changes visible counts,
  limits, or hardware filters. The exit condition is one native definition for
  every selected entry, a complete fallback, exact state and rollback order,
  balanced publication, and a clean validation matrix.

RT-mutex PI transition
  Status: ``migrated``.

  Evidence: :doc:`native-rtmutex-pi-transition`.

  Rust directly defines the shared production ``try_to_take_rt_mutex()``
  acquisition and owner transition for regular RT mutexes, RT rwlocks, RT
  spinlocks, and wound-wait mutexes. Rust owns waiter-bit marking, owner
  rejection, queued waiter selection, priority and deadline comparison,
  lateral-steal policy, waiter removal, blocked-task cleanup, top-waiter PI
  publication, owner installation, and terminal result selection. C retains
  RT-mutex and waiter layout, raw priority locks, rbtree operations, task and
  deadline field access, owner-bit atomic exchange, waiter-bit atomic marking,
  scheduler priority adjustment, lockdep assertions, and the complete
  fallback implementation.

  Test: Native, KASAN, and lockdep passed eight focused cases at SMP4 and
  SMP1. The cases cover uncontended lock and unlock, contended trylock,
  blocked-waiter handoff, two-lock PI boost propagation, repeated contention,
  direct production transition, steal decisions, and failure injection.
  Fallback and C-only passed the five real locking cases at both CPU counts.
  All runs reached the expected missing-root-filesystem panic. The KASAN logs
  contain no report, and the PREEMPT_RT lockdep logs contain no dependency
  warning.

  Symbol inspection shows the Rust transition in native ``rust/kernel.o``.
  Native locking objects contain no C transition definition. Fallback and
  C-only contain their C transition and no Rust production definition. The
  production linked image contains one Rust transition and no RT-mutex test
  symbol. Automatic Rust export metadata excludes the production entry and
  test helpers. Production PREEMPT_RT locking and Rust targets build with
  ``W=1`` without a warning. Production non-RT SMP4 and SMP1 startup reached
  the expected missing-root-filesystem panic with no warning.

  Targeted Rustfmt, Clippy, rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass.

  Risk: A wrong steal comparison can admit a lower-priority task before a
  waiter. Wrong lateral-steal selection can regress RT spinlock latency. A
  missed waiter dequeue can corrupt the lock and task rbtrees. A missed top
  waiter publication can leave the new owner unboosted. The exit condition is
  one production definition in every configuration class, a clean focused and
  diagnostic matrix, and matching waiter, priority, PI publication, owner,
  and return order.

Unbound worker-pool lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-workqueue-pool-lifecycle`.

  Rust directly defines ``get_unbound_pool()`` and ``put_unbound_pool()``.
  Rust owns attribute matching and reuse, NUMA selection, pool allocation and
  initialization, ID assignment, initial-worker creation, partial-create
  rollback, hash publication, reference transition, manager acquisition,
  worker draining, detachment, reaping, timer synchronization, and RCU
  handoff. C retains pool and worker layout, hash traversal, allocators, raw
  locks, mutexes, timers, RCU, worker creation and attachment, and the
  complete fallback implementation.

  Test: Native, KASAN, lockdep, and PREEMPT_RT passed eight focused cases at
  SMP4 and SMP1. The cases cover work execution, pool reuse, four concurrent
  workqueue users, repeated workqueue creation, a forced new-pool lifecycle,
  and nine lookup and create failure points. Fallback and C-only passed five
  real lifecycle cases at both CPU counts. The fallback and C-only direct
  case also forced a new pool and final release. All runs reached the expected
  missing-root-filesystem panic. The KASAN logs contain no report, and the
  lockdep and PREEMPT_RT logs contain no dependency warning.

  The direct lifecycle test found a moved self-referential cull list. Rust
  now keeps the list pinned through worker detachment and reaping.

  Symbol inspection shows both production entries in native
  ``rust/kernel.o``. Native ``kernel/workqueue.o`` has lifecycle references
  and helper definitions but no duplicate C lifecycle definition. Fallback
  and C-only retain their C definitions. The production linked image contains
  no worker-pool test symbol. Automatic Rust export metadata excludes
  production and test entries. Production PREEMPT_RT workqueue and Rust
  targets build with ``W=1`` without a warning. Production non-RT SMP4 and
  SMP1 startup reached the expected missing-root-filesystem panic.

  Targeted Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch,
  changed-hunk clang-format, and diff checks pass.

  Risk: A wrong attribute match can alias unrelated pools. A wrong NUMA
  decision can place workers on the wrong node. Incomplete rollback can leak
  an ID, worker, timer, or allocation. A missed manager handshake can deadlock
  detachment. A wrong RCU handoff can expose a freed pool. The exit condition
  is one production definition in every configuration class, a clean focused
  and diagnostic matrix, and matching hash, NUMA, worker, manager, timer, and
  RCU order.

Work-item queue and execution lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-workqueue-work-lifecycle`.

  Rust directly defines ``__queue_work()`` and ``process_one_work()``. Rust
  owns pending-state selection, affected-CPU and pwq selection, previous-pool
  protection, active and inactive insertion, pool kick publication, execution
  claims, callback publication, completion ordering, and test-only failure
  rollback. C retains work, pool, pwq, and worker layouts, raw locks, RCU,
  lists, hash tables, tracepoints, lockdep, scheduler interaction, callback
  ABI, and the complete fallback implementation.

  Test: Native, KASAN, lockdep, and PREEMPT_RT passed six focused cases at
  SMP4 and SMP1. The cases cover execution, max-active blocking, 32
  concurrent work items, duplicate and sequential requeue, four queueing
  failure points, and safe process-entry retry. Fallback and C-only passed
  four real workqueue cases at both CPU counts. All runs reached the expected
  missing-root-filesystem panic. The KASAN logs contain no report, and the
  lockdep and PREEMPT_RT logs contain no dependency warning.

  Symbol inspection shows both production entries in native
  ``rust/kernel.o``. Native ``kernel/workqueue.o`` has undefined references
  and helper definitions. The production linked image contains one definition
  of each entry and no lifecycle test symbol. Automatic Rust export metadata
  excludes production and test entries. Disassembly shows direct calls from
  queueing, timer, RCU-work, BH-worker, and regular-worker call sites.
  Production non-RT SMP4 and SMP1 startup reached the expected
  missing-root-filesystem panic with KUnit disabled. Production non-RT and
  PREEMPT_RT targets build with ``W=1`` without a warning.

  Risk: A stale pwq can enqueue work on a dead pool. A wrong previous-pool
  decision can allow concurrent execution of one work item. Lost active or
  in-flight accounting can stall flushing. An incorrect PENDING transition
  can lose or duplicate a work item. A callback publication gap can expose
  incomplete worker state. The exit condition is one production definition in
  every configuration class, a clean focused and diagnostic matrix, and
  matching pending, pwq, active, execution, completion, and wake order.

Tree RCU callback lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-rcu-callback-lifecycle`.

  Rust directly defines ``call_rcu()`` and ``rcu_do_batch()``. Rust also
  defines ``call_rcu_hurry()`` when ``CONFIG_RCU_LAZY`` is enabled. Rust owns
  callback validation, head preparation, lazy and hurry policy, per-CPU
  handoff selection, batch extraction, callback invocation, time limits,
  requeue decisions, and release accounting. C retains callback, RCU-data, and
  callback-list layouts, locks, IRQ primitives, debugobjects, KASAN
  annotation, NOCB internals, tracepoints, grace-period state, callback ABI,
  and the complete fallback implementation.

  Test: Native, KASAN, lockdep, and PREEMPT_RT passed five focused cases at
  SMP4 and SMP1. The cases cover ordinary callback execution, hurry callback
  execution, a 64-callback batch, RCU-work handoff with repeated flush, and
  queue-entry failure recovery. Fallback and C-only passed four real callback
  cases at both CPU counts. All runs reached the expected
  missing-root-filesystem panic. The KASAN logs contain no report, and the
  lockdep and PREEMPT_RT logs contain no dependency warning.

  A separate lazy/NOCB diagnostic enabled ``CONFIG_RCU_LAZY`` and offloaded
  every CPU. Native passed five cases and fallback passed four cases at both
  CPU counts. It confirmed the independent Rust and C ``call_rcu_hurry()``
  definitions. Production non-RT and PREEMPT_RT SMP4 and SMP1 startup reached
  the expected missing-root-filesystem panic. Production targets passed
  ``W=1``.

  Symbol inspection shows the native Rust definitions and no duplicate native
  C definitions. Fallback and C-only retain their C implementations. The
  linked production image has no callback-lifecycle test symbol. Automatic
  Rust export metadata excludes production and test symbols. Disassembly
  shows direct calls to the Rust entries without a wrapper or tail-call
  adapter.

  Risk: A duplicate queue can corrupt the callback list. Incorrect IRQ or
  NOCB state can lose a wakeup. A wrong lazy decision can delay a
  latency-sensitive callback. A batch extraction or requeue error can lose
  callbacks or retain stale counts. The exit condition is one production
  definition in every configuration class, a clean focused and diagnostic
  matrix, and matching validation, handoff, invocation, throttle, requeue, and
  release order.

Address-space user lifetime
  Status: ``migrated``.

  Evidence: :doc:`mm-lifetime`.

  Rust directly defines ``get_task_mm()``, ``mmput()``, and
  ``mmput_async()``. Rust owns kernel-thread rejection, the task-mm
  acquisition decision, the lock-held user-count increment, both user-count
  decrements, sleep-context diagnostic ordering, synchronous finalization
  selection, asynchronous work scheduling selection, and the original GPL
  export class. C retains task flags and locking, task-mm field access, the
  shared atomic-field address and layout checks, the sleep-context diagnostic,
  final teardown dispatch, work initialization, work queueing, and callback
  execution. C fallback and C-only configurations retain the complete
  implementations.

  Test: Native, C-lifetime/Rust-teardown, C-only, KASAN, lockdep, and
  PREEMPT_RT configurations passed the focused suite at one and four virtual
  CPUs. Native SMP4 passed 6 of 6 cases in three consecutive runs. Native,
  KASAN, lockdep, and PREEMPT_RT SMP1 runs passed 6 of 6 cases. The fallback
  passed 4 of 4 cases and C-only passed 3 of 3 cases at both CPU counts. An
  adjacent native SMP4 boot passed ``copy_mm``, ``exit_mmap``, ``dup_mmap``,
  ``vma_unmap``, ``dup_task_struct``, ``task_teardown``, and ``task_release``.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/fork.o`` contains only the applicable undefined
  references. Fallback and C-only objects define all three entries in
  ``kernel/fork.o`` and none in Rust. Every configuration preserves
  ``EXPORT_SYMBOL_GPL``. Each linked image has one strong definition per
  entry, and the production image has no unresolved symbol.

  Risk: A wrong atomic ordering or count transition can release an address
  space too early or leak it forever. A task-lock or task-mm mistake can
  acquire the wrong address space. Moving the sleep diagnostic can lose a
  valid atomic-context report. The exit condition is one production definition
  per entry in every configuration class, unchanged GPL export classes, and a
  clean pass of the complete lifetime, KASAN, lockdep, PREEMPT_RT, and adjacent
  lifecycle matrices.

Address-space flag state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-mm-lifetime-state-ownership`.

  Rust directly defines ``mm_flags_test()``, ``mm_flags_test_and_set()``,
  ``mm_flags_test_and_clear()``, ``mm_flags_set()``, ``mm_flags_clear()``,
  and ``mm_flags_clear_all()``. Rust owns flag observation, every selected
  state transition, atomic exchange results, complete bitmap clearing, and
  the complete-word iteration check. C retains the ``mm_struct`` layout,
  private bitmap address, architecture bit operations, atomic ordering,
  instrumentation, ordinary export metadata, and the complete inline
  fallback. C fallback and C-only configurations retain the complete
  implementations.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  the focused suite at SMP1 and SMP4. The ten boots passed 62 cases with 10
  expected SMP1 concurrency skips. Native SMP4 also passed the ``copy_mm``,
  ``exit_mmap``, and ``dup_mmap`` map-lifecycle suites.

  Symbol inspection shows that native ``rust/kernel.o`` defines all six
  entries and that fallback and C-only retain the original inline
  definitions. Native, KASAN, and PREEMPT_RT list all six symbols as ordinary
  exports. Proprietary modules import all six entries. Each linked image has
  one strong definition per entry, and test selectors are absent from
  production images.

  Risk: A wrong bit operation can corrupt an unrelated address-space state
  bit. A complete-clear loop with an incorrect bound can leave stale flags
  or overwrite adjacent storage. An export-class change can break modules.
  The exit condition is one production definition per entry in every
  configuration class, unchanged bitmap bounds, clean concurrent exchange
  tests, and a clean five-configuration matrix.

VMA construction and flag state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-vma-maple-tree-state`.

  Rust directly defines ``vma_init()``, ``vm_flags_init()``,
  ``vm_flags_reset()``, ``vma_flags_reset_once()``, ``vm_flags_set()``,
  ``vm_flags_clear()``, ``__vm_flags_mod()``, and ``vm_flags_mod()``. Rust
  owns complete VMA zeroing, field and lock construction order, soft-dirty
  diagnostic order, complete-word clearing, one-shot first-word publication,
  VMA write-lock admission, reset assertion, and typed flag transitions. C
  retains the VMA and flag layouts, list and lock primitives, architecture
  predicate, bitmap addresses, ``WRITE_ONCE`` helper, dummy operations, and
  the complete inline fallback. C fallback and C-only configurations retain
  the original inline bodies.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  the focused suite at SMP1 and SMP4. The ten boots passed 77 cases with five
  expected SMP1 concurrency skips. Native SMP4 also passed ``copy_mm``,
  ``exit_mmap``, ``dup_mmap``, ``vma_unmap``, and ``write_protect_fault``.

  Symbol inspection shows that Native, KASAN, and PREEMPT_RT define all eight
  entries in ``rust/kernel.o``. Fallback and C-only retain the original inline
  bodies. Native, KASAN, and PREEMPT_RT list all eight symbols as ordinary
  exports. Proprietary modules import all eight entries. Each linked image has
  one strong definition per entry, and production test selectors are absent.

  Risk: A wrong construction order can leave a VMA lock or list unusable. A
  missing write-lock admission can race a per-VMA reader. A wrong complete or
  one-shot flag update can retain stale bits or lose a concurrent
  publication. An export-class change can break modules. The exit condition is
  one production definition per entry in every configuration class, unchanged
  layout and lock contracts, and a clean focused, concurrent, KASAN, and
  lockdep matrix.

Buddy and zone allocator state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-buddy-zone-allocator-state`.

  Rust directly defines ``get_free_pages_noprof()``,
  ``get_zeroed_page_noprof()``, and ``free_pages_exact()``. Rust owns
  high-memory request filtering, zeroed-page policy, NUMA and non-NUMA
  allocation selection, allocation-result conversion, allocation rollback,
  page-size rounding, and exact-release iteration order. C retains buddy and
  per-CPU allocator state, watermarks, reclaim, page layouts, address
  translation, ordinary export metadata, and the complete C fallback. C
  fallback and C-only configurations retain the original function bodies.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  the focused suite at SMP1 and SMP4. The ten boots passed 73 cases with five
  expected SMP1 concurrency skips.

  Symbol inspection shows that Native, KASAN, and PREEMPT_RT define all three
  entries in ``rust/kernel.o``. Fallback and C-only retain the original
  definitions in ``mm/page_alloc.o``. Native, KASAN, and PREEMPT_RT list all
  three symbols as ordinary exports. A proprietary module imports all three
  entries. A production image without test selectors loads that module and
  completes allocation and release. The production Rust object also compiles
  with NUMA disabled.

  Risk: A wrong request bit can select an unreachable page. A wrong allocation
  primitive can ignore the original NUMA contract. A release-order or
  rounding error can release the wrong page set. An export-class change can
  break modules. The exit condition is one production definition per entry
  in every configuration class, unchanged ordinary exports, a clean focused
  and diagnostic matrix, and a successful production ABI probe.

Zone watermark admission state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-zone-watermark-state`.

  Rust directly defines ``__zone_watermark_ok()``,
  ``zone_watermark_ok()``, and ``zone_watermark_fast()``. Rust owns
  unusable-page accounting, minimum, reserve, non-blocking, and OOM order,
  low-memory protection, suitable-order selection, normal, CMA, and
  high-atomic reservoir visibility, the order-zero fast-path clamp, and
  watermark-boost exceptions. C retains zone and free-area layouts, zone
  statistics, the high-atomic counter, free-list queries, ABI constants, and
  the complete fallback. Four narrow C helpers read statistics and test one
  free-list query.

  Test: Native, Native with CMA, fallback, C-only, KASAN, KCSAN, and
  PREEMPT_RT with lockdep passed the focused suite at SMP1 and SMP4. The 14
  focused boots passed 115 cases with seven expected SMP1 concurrency skips.
  The suite covers admission boundaries, reserve order, suitable orders,
  CMA and high-atomic reservoirs, fast-path clamping, watermark boost,
  invalid requests, failure recovery, and four concurrent workers. A
  production image without test selectors built with ``W=1`` and reached the
  expected missing-root-filesystem panic.

  Symbol inspection shows that the Native, CMA, KASAN, KCSAN, PREEMPT_RT,
  and production images define all three production entries in
  ``rust/kernel.o``. Fallback and C-only retain the original C definitions.
  The three production entries and four helpers remain unexported.

  Risk: A wrong reserve order can admit an allocation below the selected
  watermark. A missing reservoir exclusion can consume protected pages. A
  wrong suitable-order or fast-path decision can hide a valid block or
  approve an unusable block. The exit condition is one production definition
  per entry in every configuration class, unchanged watermark and
  free-list contracts, and a clean focused and diagnostic matrix.

Buddy block selection state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-buddy-block-selection-state`.

  Rust directly defines ``__rmqueue_smallest()`` and
  ``find_suitable_fallback()``. Rust owns ascending order search, smallest
  block selection, page detach and expansion initiation, the page allocation
  trace decision, free-area admission, pageblock claim eligibility, fallback
  migration-type order, the returned migration type, and invalid request
  rejection. C retains the zone and free-area layouts, free-list operations,
  page expansion, trace event, pageblock policy reads, migration-type and
  page-order values, and the complete fallback. Six narrow helpers expose one
  query, mutation, trace event, or policy read each.

  Test: Native, Native with CMA, fallback, C-only, KASAN, KCSAN, and
  PREEMPT_RT with lockdep passed the focused suite at SMP1 and SMP4. The 14
  focused boots passed 103 cases with seven expected SMP1 concurrency skips.
  The suite covers order scanning, smallest-block selection, high-atomic and
  CMA lists, fallback order, claim policy, empty areas, invalid requests,
  failure recovery, and four concurrent workers. The adjacent SMP4 suites
  passed 32 cases across buddy zone allocation, zone watermark, and page
  allocation and release. A production image without test selectors built
  with ``W=1`` and reached the expected missing-root-filesystem panic.

  Symbol inspection shows that the Native, CMA, KASAN, KCSAN, PREEMPT_RT,
  and production images define both production entries in
  ``rust/kernel.o``. Fallback and C-only compile ``__rmqueue_smallest()``
  inline and define ``find_suitable_fallback()`` in ``mm/page_alloc.o``. The
  two production entries, six helpers, and test controls remain unexported.

  Risk: A wrong order scan can select a larger block or hide a valid block. A
  wrong migration limit can reject CMA or high-atomic allocations. A wrong
  expansion call can corrupt the buddy remainder. A wrong claim or fallback
  decision can increase fragmentation or select the wrong list. The exit
  condition is one production definition per entry in every configuration
  class, unchanged order and free-list contracts, and a clean focused,
  adjacent, diagnostic, and symbol matrix.

Pageblock migratetype state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-pageblock-migratetype-state`.

  Rust directly defines ``get_pfnblock_migratetype()``,
  ``get_pfnblock_bit()``, ``set_pfnblock_bit()``,
  ``clear_pfnblock_bit()``, ``set_pageblock_migratetype()``, and
  ``init_pageblock_migratetype()``. Rust owns standalone-bit validation,
  migration-type and isolation decoding, mobility normalization, explicit
  isolation rejection, warning-and-continue behavior for an active isolation
  bit, masked flag replacement, isolation clearing, optional isolation
  initialization, standalone bit changes, invalid-page rejection, and
  failure recovery. C retains sparse-section and zone bitmap geometry,
  consistent reads, compare-exchange or bit operations, pageblock and
  isolation warnings, mobility policy reads, page conversion, shared
  constants, and the complete fallback. Nine unconditional helpers and two
  memory-isolation helpers expose one primitive or diagnostic each.

  Risk: A wrong in-word bit index can change an adjacent pageblock. An
  isolation guard that returns can prevent the original masked update from
  clearing an active isolation bit. A missing mask can preserve stale
  isolation state. The exit condition is one production definition per entry
  in every configuration class, unchanged bitmap and isolation contracts, and
  a clean focused, adjacent, diagnostic, and symbol matrix.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT with lockdep pass
  five behavior cases and skip the SMP1 concurrency case. The same classes
  pass all six cases on SMP4. Fallback and C-only pass one behavior case and
  skip SMP1 concurrency, then pass both cases on SMP4. The 14 focused boots
  total 61 passes, five expected skips, and zero failures. Native SMP4 also
  passes 32 adjacent page allocator cases. Production SMP4 reaches the
  expected missing-root-filesystem panic.

Per-CPU allocator state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-percpu-allocator-state`.

  Rust directly defines ``rmqueue_bulk()``, ``rmqueue_pcplist()``,
  ``decay_pcp_high()``, ``drain_pages_zone()``, and, with NUMA,
  ``drain_zone_pages()``. Rust owns zone-lock acquisition and trylock
  selection, bulk buddy removal and list insertion order, per-CPU page-list
  locking and selection, free-count decay, page-list refill and accounting
  order, high-watermark decay, bounded zone and CPU drain batches, and failure
  recovery. C retains page, zone, free-area, and PCP layouts, lock and
  CPU-pinning primitives, buddy removal, the Wave 5 page-list and bulk-release
  bodies, VM events, zone statistics, NUMA layout access, shared ABI values,
  and the complete fallback. Fifteen narrow helpers expose one lock,
  primitive, layout operation, accounting operation, or read each.

  Test: Native, Native with CMA, fallback, C-only, KASAN, KCSAN, and
  PREEMPT_RT with lockdep passed the focused suite at SMP1 and SMP4. The 14
  boots passed 59 cases with seven expected SMP1 concurrency skips and no
  failures. Native classes cover high-watermark policy, zone-lock trylock
  failure, successful bulk refill, page-list refill, real NUMA zone drain,
  repeated CPU drain, failure recovery, and four-worker concurrency. KASAN,
  KCSAN, and lockdep reported no diagnostics. Native SMP4 passed 25 adjacent
  PCP, pageblock, and page allocation cases. Production SMP4 reached the
  expected missing-root-filesystem panic with KUnit disabled.

  Risk: A missing CPU pin or wrong PCP lock order can race a concurrent drain
  and corrupt a page list. A wrong list index or insertion order can change
  physical-page ordering. A wrong high-watermark floor can retain excess
  pages or drain below the configured minimum. A changed Wave 5 page-list or
  bulk-release contract can compose two individually correct native states
  incorrectly. The exit condition is one production definition per entry in
  every configuration class, unchanged layout and lock contracts, and a clean
  focused, adjacent, diagnostic, and symbol matrix.

Vmalloc address-space state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-vmalloc-space-state`.

  Rust directly defines ``is_within_this_va()``,
  ``find_vmap_lowest_match()``, ``classify_va_fit_type()``,
  ``__alloc_vmap_area()``, ``find_vmap_area()``,
  ``find_unlink_vmap_area()``, ``free_vmap_area()``, and
  ``free_vmap_area_noflush()``. Rust owns alignment admission, arithmetic
  overflow rejection, lowest-address free-area search, augmented-tree
  rollback, full and edge fit classification, allocation error preservation,
  node-spanning busy lookup, busy removal, immediate free publication, lazy
  attached-list rejection, node selection, accounting, tracing, and drain
  scheduling. C retains vmap-area, node, rb-tree, and list layouts,
  augmentation and list primitives, locks, allocator caches, the lower split
  and merge operations, lazy workqueue and drain state, topology, tracing,
  KASAN and notifier integration, and the complete fallback. Twenty-one
  narrow helpers expose one storage or lower operation each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed eight cases
  on SMP4 and seven cases with the expected concurrency skip on SMP1.
  Fallback and C-only passed two behavior cases on SMP4 and one case with the
  concurrency skip on SMP1. The 14 boots passed 81 cases with seven expected
  skips and no failures. The suite covers real allocation, lookup and
  release, alignment boundaries, overflow rejection, full and edge fit
  classification, lookup and unlink misses, adjacent free coalescing, lazy
  drain scheduling, failure recovery, and four concurrent workers.
  KASAN, KCSAN, and lockdep reported no diagnostics. Native SMP4 passed 12
  vmalloc area-lifecycle, 17 ``iov_iter``, and 40 runnable string cases.
  Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic.

  Symbol inspection shows that the Native, CMA, KASAN, KCSAN, PREEMPT_RT, and
  production images define all eight entries in ``rust/kernel.o``. Fallback
  and C-only retain five inline and three out-of-line C entries. The eight
  production entries, twenty-one helpers, two C test wrappers, and Rust
  test controls remain unexported. The production image contains no test
  control.

  Risk: A wrong augmented-tree comparison or subtree rollback can hide a
  valid free area or select a higher address. A wrong fit classification can
  damage an adjacent interval. A wrong node scan can miss an area that spans
  vmap zones. A wrong busy-to-free order can lose an area or publish it while
  locked. A wrong lazy node or threshold decision can release an area through
  the wrong worker. The exit condition is one production definition per entry
  in every configuration class, unchanged layout and lower-primitive
  contracts, and a clean focused, adjacent, diagnostic, and symbol matrix.

Memory-hotplug section state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-memory-hotplug-section-state`.

  Rust directly defines ``online_mem_sections()``,
  ``offline_mem_sections()``, ``adjust_present_page_count()``,
  ``section_taint_zone_device()``, ``start_isolate_page_range()``,
  ``undo_isolate_page_range()``, and ``test_pages_isolated()``. Rust owns
  section-map publication, present-page accounting selection, ZONE_DEVICE
  taint, pageblock alignment, first and last boundary isolation, middle-range
  orchestration, rollback, pageblock release, page scanning, trace timing, and
  error preservation. C retains sparse-section, page, zone, memory-group, and
  pageblock layouts, section and page flags, zone locks, pageblock-local
  isolation, hugetlb waiting, tracing, architecture memory ranges, and the
  complete fallback. Thirty-one narrow helpers expose one layout read,
  geometry operation, lower primitive, lock operation, accounting update,
  trace, or predicate each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed eight cases on
  SMP4 and seven cases with the expected concurrency skip on SMP1. Fallback
  and C-only passed five behavior cases on SMP4 and four cases with the
  concurrency skip on SMP1. The 14 boots passed 93 cases with seven expected
  skips and no failures. The suite covers section flags, present-page
  accounting, ZONE_DEVICE taint, negative isolation, real isolation and undo,
  PCP drain, middle-pageblock failure rollback, and four concurrent workers.
  KASAN, KCSAN, and lockdep reported no diagnostics. Native SMP4 passed the
  six Stage G suites with 45 cases and five adjacent allocator suites with 47
  cases. Production SMP1 and SMP4 reached the expected
  missing-root-filesystem panic.

  Symbol inspection shows that the Native, CMA, KASAN, KCSAN, PREEMPT_RT, and
  production images define all seven entries in ``rust/kernel.o``. Fallback
  and C-only retain six out-of-line C entries and inline the disabled
  ZONE_DEVICE test path. The seven production entries, thirty-one helpers,
  seven test controls, and KUnit suite remain unexported. The production
  image contains no test control.

  Risk: A wrong section-map update can corrupt sparse-section state. A wrong
  present-page selection can break zone, node, or memory-group accounting. A
  wrong range rollback can leave isolated pageblocks behind. A wrong scan can
  accept referenced pages or reject valid offline pages. A changed lock,
  hugetlb wait, or trace order can make isolation verification race a release
  path. The exit condition is one production definition per entry in every
  configuration class, unchanged layout and lock contracts, and a clean
  focused, adjacent, diagnostic, and symbol matrix.

Slab sheaf state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-slab-sheaf-state`.

  Rust directly defines ``kmem_cache_prefill_sheaf()``,
  ``kmem_cache_return_sheaf()``, ``kmem_cache_refill_sheaf()``,
  ``kmem_cache_alloc_from_sheaf_noprof()``, ``kmem_cache_sheaf_size()``,
  ``refill_sheaf()``, ``__prefill_sheaf_pfmemalloc()``,
  ``barn_get_empty_sheaf()``, ``barn_get_full_or_empty_sheaf()``,
  ``barn_replace_empty_sheaf()``, and ``barn_replace_full_sheaf()``. Rust
  owns standard and oversize prefill, full-before-empty barn selection,
  barn exchange errors, spare ownership transfer, refill recovery,
  pfmemalloc retry, return-path selection, allocation pop, and failure
  rollback. C retains the sheaf, per-CPU, barn, and cache layouts, object
  arrays, local and barn locks, intrusive lists, empty-sheaf allocation,
  bulk slab fill, KFENCE, post-allocation hooks, tracing, statistics,
  ``__kfree_rcu_sheaf()`` and its RCU/RT/lockdep state, and the complete
  fallback. Forty narrow helpers expose one storage or lower operation each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed seven cases on
  SMP4 and six cases with the expected concurrency skip on SMP1. Fallback
  and C-only passed four behavior cases on SMP4 and three cases with the
  concurrency skip on SMP1. The 14 boots passed 72 cases with seven expected
  skips and no failures. The suite covers standard and true oversize
  prefill, in-place and replacement refill, partial oversize refill with
  object-entry preservation, return fast and slow paths, barn replacement
  and error paths, full-before-empty precedence, failure recovery, and four
  concurrent workers. KASAN, KCSAN, and lockdep reported no diagnostics.
  Native SMP4 passed 43 adjacent slab allocation, free, layout, SLUB, and
  cache-lifecycle cases with four existing SLUB skips. Production SMP1 and
  SMP4 reached the expected missing-root-filesystem panic.

  Symbol inspection shows that the Native, CMA, KASAN, KCSAN, PREEMPT_RT, and
  production images define all eleven entries in ``rust/kernel.o``. Fallback
  and C-only retain the complete C implementation, with nine out-of-line
  entry symbols and two inline entries.
  The eleven production entries, forty helpers, two test-only C wrappers, Rust
  test controls, and KUnit suite remain unexported. The production image
  contains no test control. Disassembly shows direct calls from SLUB
  allocation, free, prefill, return, and refill paths to the Rust entries.

  Risk: A wrong barn count or exchange order can duplicate or lose a sheaf.
  A wrong refill decision can publish a partially filled sheaf or leak bulk
  objects. A wrong return classification can overwrite a spare or exceed a
  barn limit. A wrong allocation pop can expose the same object twice. A
  changed hook, trace, statistic, KFENCE, or RCU composition can make a
  correct state transition violate an adjacent allocator contract. The exit
  condition is one production definition per entry in every configuration
  class, unchanged layout and lock contracts, and a clean focused, adjacent,
  diagnostic, and symbol matrix.

Slab cache shrink state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-slab-cache-shrink-state`.

  Rust directly defines ``__kmem_cache_do_shrink()``,
  ``__kmem_cache_shrink()``, ``__kmem_cache_shutdown()``,
  ``__kmem_cache_release()``, and ``__kmem_cache_empty()``. Rust owns
  per-CPU flush ordering, barn shrink, node scan order, partial-slab
  promotion, empty-slab discard, node accounting decisions, shutdown busy
  detection, final metadata release order, empty-cache queries, failure
  recovery, and test observation. C retains the SLUB layouts, intrusive
  lists, node lock, per-CPU flush primitives, barn release, empty-slab
  diagnostics, slab release, RCU barrier, statistics, and complete fallback.
  Thirty-five narrow helpers expose one storage or lower operation each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed seven cases on
  SMP4 and six cases with the expected concurrency skip on SMP1. Fallback
  and C-only passed six behavior cases on SMP4 and five cases with the
  concurrency skip on SMP1. The 14 boots passed 87 cases with seven expected
  skips and no failures. The suite covers discard, empty-cache queries,
  promotion, barn cleanup, final release, failure recovery, shutdown busy
  detection, and four concurrent workers. KASAN, KCSAN, and lockdep reported
  no diagnostics. Native SMP4 passed 49 ``slab_*`` cases, including the seven
  focused cases, and eight ``slub_test`` cases with four existing SLUB
  skips. Production SMP1 and SMP4 reached the expected
  missing-root-filesystem panic.

  Symbol inspection shows that the Native, Native CMA, KASAN, KCSAN,
  PREEMPT_RT, and Production images define all five entries in
  ``rust/kernel.o``. Fallback and C-only retain the complete C
  implementation in ``mm/slub.o``. The five production entries, thirty-five
  helpers, test-only locked shutdown wrapper, Rust test controls, and KUnit
  suite remain unexported. The Production image contains no package test
  control. Disassembly shows direct cache creation and destruction, shrink,
  backend shutdown, and KASAN empty-query calls to the Rust entries.

  Risk: A lock released before promotion can race with allocation and corrupt
  the partial list. A second free-count read can move a slab to the wrong
  promotion list. A wrong discard count can corrupt node slab accounting. A
  wrong shutdown order can release metadata while a slab or barn remains. A
  changed helper boundary can hide cache policy in C. The exit condition is
  one production definition per entry in every configuration class,
  unchanged layout and lock contracts, and a clean focused, adjacent,
  diagnostic, and symbol matrix.

Memory-cgroup object charge state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-memcg-obj-charge-state`.

  Rust directly defines ``obj_cgroup_charge()`` and
  ``obj_cgroup_uncharge()``. Rust also directly defines stock consumption,
  refill, cached slab-statistic accounting, slot and full-stock drain, subtree
  flush selection, and page-rounded charge state. Rust owns slot selection,
  page and remainder splitting, flush thresholds, statistic ownership
  changes, drain order, object-cgroup release, and RCU subtree checks. C
  retains the object-cgroup and stock layouts, local locks, per-CPU storage,
  page charge and uncharge primitives, statistics, references, RCU, CPU
  hotplug, workqueue scheduling, and complete fallback. Thirty narrow helpers
  expose one storage or lower operation each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed six cases on
  SMP4 and five cases with the expected concurrency skip on SMP1. Fallback
  and C-only passed four behavior cases on SMP4 and three cases with the
  concurrency skip on SMP1. The 14 boots passed 69 cases with seven expected
  skips and no failures. The suite covers page rounding, matching stock,
  drain selection, cached-statistic folding and owner changes, failure
  recovery, and four concurrent workers. KASAN, KCSAN, and lockdep reported
  no diagnostics. Native SMP4 passed 49 adjacent ``slab_*`` cases.
  Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic.

  Symbol inspection shows that the Native, Native CMA, KASAN, KCSAN,
  PREEMPT_RT, and Production images define both public entries and six
  internal state entries in ``rust/kernel.o``. Native configurations retain
  thirty helpers in ``mm/memcontrol.o``. Fallback and C-only retain both
  public entries in ``mm/memcontrol.o``. No package symbol entered an export
  table. The Production image contains no package test control. Disassembly
  shows direct Rust calls from the public entries and slab hooks.

  Risk: A stale stock owner can charge the wrong object cgroup. A wrong victim
  selection can lose cached bytes or release the wrong reference. A message
  order bug can publish a slot before its reference or centralized bytes. A
  statistic owner change can file slab accounting under the wrong node. A
  missing RCU check can miss a subtree drain. A changed local-lock contract
  can race with interrupts or CPU hotplug. The exit condition is one
  production definition per entry in every configuration class, unchanged
  layout and lock contracts, and a clean focused, adjacent, diagnostic,
  ABI, and symbol matrix.

Memory-cgroup LRU state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-memcg-lru-state`.

  Rust directly defines ``lruvec_page_state()``,
  ``lruvec_page_state_monotonic()``, ``lruvec_page_state_local()``,
  ``mod_memcg_lruvec_state()``,
  ``reparent_memcg_lruvec_state_local()``, and
  ``mem_cgroup_update_lru_size()``. The native configuration also directly
  defines the v2 statistic-list entry, the v1 LRU-list entry,
  ``lru_gen_reparent_memcg()``, and ``lru_gen_release_memcg()``. Rust owns
  statistic lookup and clamping, CPU-pinned update order, rstat page-unit
  normalization, dying-memcg redirection, v1 and v2 reparent order, zone-size
  underflow checks, MGLRU generation selection, list splicing, page transfer,
  active/inactive size correction, release order, and sequence advancement.
  C retains the memcg, lruvec, per-CPU-stat, node, and MGLRU layouts, per-CPU
  operations, locks, node and zone iteration, RCU, rstat propagation, page
  statistics, traces, intrusive lists, diagnostics, and complete fallback.
  Thirty-two core helpers and eighteen optional MGLRU helpers expose one
  storage or lower operation each.

  Test: Native, Native CMA, KASAN, KCSAN, and PREEMPT_RT passed six cases on
  SMP4 and five cases with the expected concurrency skip on SMP1. Fallback
  and C-only passed four behavior cases on SMP4 and three cases with the
  concurrency skip on SMP1. An additional Native configuration with
  ``MEMCG_V1`` and ``LRU_GEN`` passed all eight cases on SMP4 and seven cases
  with the concurrency skip on SMP1. The 16 focused boots passed 84 cases,
  skipped eight expected SMP1 concurrency cases, and reported no failures.
  The suite covers statistic reads and clamping, zone-size transitions,
  native reparenting, MGLRU generation transfer, list movement,
  active-size correction, release sequencing, failure recovery, and four
  concurrent workers. KASAN, KCSAN, and lockdep reported no diagnostics.
  Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic.

  Symbol inspection shows that the Native, Native CMA, KASAN, KCSAN,
  PREEMPT_RT, and Production images define the seven core entries in
  ``rust/kernel.o``. The V1 and MGLRU configuration defines all ten
  conditional and core entries there. Fallback and C-only retain the original
  C entries in ``mm/memcontrol.o``, ``mm/memcontrol-v1.o``, and
  ``mm/vmscan.o``. Native core configurations retain 32 helpers. Native
  ``MEMCG_V1`` and ``LRU_GEN`` retain all 50 helpers. No package symbol
  entered an export table. The Production image contains no package test
  control. Disassembly shows direct Rust calls from LRU readers and writers,
  v1 and v2 reparent paths, zone-size updates, and MGLRU reparent and release
  paths.

  Risk: A wrong statistic index or unit can corrupt rstat propagation. An
  unlocked zone-size update can corrupt per-zone LRU accounting. A reparent
  sign, traversal, or lock-order error can strand accounting in a dying
  memcg. An MGLRU generation, active-state, list, or page-count error can
  duplicate folios or split list ownership from size accounting. A release
  order error can leave a dead memcg hashed or advance the sequence too
  early. The exit condition is one production definition per entry in every
  configuration class, unchanged layout and lock contracts, and a clean
  focused, adjacent, diagnostic, ABI, and symbol matrix.

Swap slot state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-swap-slot-state`.

  Rust directly defines ``swap_usage_add()``, ``swap_usage_sub()``,
  ``swap_range_alloc()``, ``swap_range_free()``, ``relocate_cluster()``,
  ``__swap_cluster_alloc_entries()``, ``alloc_swap_scan_cluster()``,
  ``__swap_cluster_put_entry()``, ``__swap_cluster_free_entries()``, and
  ``swap_put_entries_cluster()``. Rust owns candidate order, allocation
  eligibility, reclaim selection, cluster count and flag transitions,
  availability-list decisions, count decrement, batch release, memory-cgroup
  uncharge grouping, range cleanup order, global page accounting, final
  cluster disposition, and failure recovery. C retains the swap device,
  cluster, table, memcg-table, and folio layouts, locks, per-CPU and
  sequential cluster storage, table encoding, swap-cache operations, reclaim
  callbacks, hardware invalidation, diagnostics, and complete fallback.
  Fifty-seven narrow helpers expose one storage or lower operation each.

  Test: Native, Native CMA, Native without memory cgroups, KASAN, KCSAN, and
  PREEMPT_RT passed five cases on SMP4 and four cases with the expected
  concurrency skip on SMP1. Fallback and C-only passed four behavior cases on
  SMP4 and three cases with the concurrency skip on SMP1. The 16 boots passed
  68 cases with eight expected skips and no failures. The suite covers slot
  scan and allocation, repeated partial release, range accounting,
  high-level batch release, failure recovery, and four concurrent workers.
  KASAN, KCSAN, and lockdep reported no diagnostics. Production SMP1 and SMP4
  reached the expected missing-root-filesystem panic.

  Symbol inspection shows that the native images define all ten entries in
  ``rust/kernel.o``. Native configurations retain 57 helpers in
  ``mm/swapfile.o``. Fallback and C-only retain the original C entries there.
  All nine ``Module.symvers`` files contain zero package production, helper,
  test-control, or test-suite exports. The Production image contains no
  package test control. Adjacent swap-page-fault, memcg, slab, and SLUB
  suites passed 81 cases with five existing skips. Disassembly shows direct
  Rust calls for slot allocation and release, cluster relocation, and range
  accounting.

  Risk: A wrong candidate or reclaim decision can select an occupied range.
  A missing cluster lock can race an order or count transition. A wrong
  extended count can underflow a slot. A repeated list move from a nonfull
  cluster can corrupt its links. A wrong release order can expose a page
  before cache and memory-cgroup cleanup finishes. A wrong empty, discard, or
  nonfull transition can detach a live cluster. The exit condition is one
  production definition per entry in every configuration class, unchanged
  layout and lock contracts, and a clean focused, diagnostic, ABI, and symbol
  matrix.

CMA area state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-cma-area-state`.

  Rust directly defines ``cma_get_base()``, ``cma_get_size()``,
  ``cma_new_area()``, ``cma_drop_area()``, ``cma_init_reserved_mem()``,
  ``cma_validate_zones()``, ``cma_activate_area()``,
  ``cma_reserve_pages_on_error()``, ``cma_reserve_early()``,
  ``cma_intersects()``, ``cma_alloc_frozen()``,
  ``cma_alloc_frozen_compound()``, ``cma_alloc()``,
  ``cma_release_frozen()``, and ``cma_release()``. Rust owns area slot and
  total accounting, reservation validation, zone-result caching, bitmap and
  pageblock activation order, activation rollback, early reservation,
  intersection results, bitmap candidate selection, physical allocation
  retry, page tags, refcounts, range lookup, release order, and available-page
  restoration. C retains the CMA and page layouts, memblock discovery,
  allocator isolation, bitmap and lock primitives, page conversion, hardware
  boundaries, diagnostics, tracing, sysfs accounting, and complete fallback.
  Sixty-eight narrow helpers expose one storage or lower operation each.

  Test: Native, KASAN, KCSAN, and PREEMPT_RT passed nine cases on SMP4 and
  eight cases with the expected concurrency skip on SMP1. Fallback and C-only
  passed six behavior cases on SMP4 and five cases with the concurrency skip
  on SMP1. The 12 focused boots passed 90 cases with six expected skips and
  no failures. The suite covers range boundaries, early reservation, zone
  caching, area failure, activation rollback, physical allocation rollback,
  release state, slot accounting, and four concurrent workers. KASAN and
  lockdep reported no diagnostics. Focused KCSAN runs with ``nohz=off``
  reported no package diagnostics. Production SMP1 and SMP4 reached the
  expected missing-root-filesystem panic.

  Symbol inspection shows that the native images define all 15 entries in
  ``rust/kernel.o``. Native configurations retain 68 helpers in ``mm/cma.o``.
  Fallback and C-only retain the original entries there. The existing GPL
  exports for ``cma_alloc()`` and ``cma_release()`` are unchanged. No package
  helper, test-control, or test-suite symbol entered an export table. The
  Production image contains no package test control. Disassembly shows direct
  Rust calls for area activation and creation, early reservation, allocation,
  and release.

  Risk: A wrong slot or range update can publish an unusable area. A missed
  alignment or memblock check can reserve the wrong memory. An activation
  rollback error can lose pages or corrupt the global CMA total. A bitmap
  offset or candidate error can allocate the wrong physical range. A release
  order error can expose pages before the bitmap and accounting are restored.
  The exit condition is one production definition per entry in every
  configuration class, unchanged layout and lock contracts, and a clean
  focused, diagnostic, ABI, and symbol matrix.

Kernel clone state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-kernel-clone-state`.

  Rust directly defines ``kernel_clone()`` and ``clone3_args_valid()``. Rust
  owns empty mount-namespace promotion, pidfd and parent-TID conflict
  rejection, exit-signal validation, ptrace event selection, clone3 flag and
  stack validation, task-construction admission, fork tracepoint order, PID
  and parent-TID publication, vfork setup and wait order, optional MGLRU
  registration, scheduler publication order, ptrace completion order, and
  final PID release. C retains the clone argument, task, PID, and completion
  layouts, clone3 user copying, signal and address checks, task construction,
  ptrace and tracepoint callbacks, PID operations, task references,
  completion mechanics, task locking, scheduler publication, architecture
  stack direction, and complete fallback. Fourteen narrow helpers expose one
  operation each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on
  SMP1 and five cases on SMP4. Fallback and C-only passed four behavior cases
  at each CPU count. The 14 focused boots passed 66 cases with no failures or
  skips. Two Native boots also ran a real user-mode vfork probe, and the wait
  completed with exit status zero. Adjacent task-fork control, task-fork
  publication, and duplicate-task-structure suites passed 12 cases on SMP4.
  SMP1 passed 11 cases with one expected concurrency skip. KASAN, lockdep,
  and focused KCSAN runs reported no package diagnostics. Production SMP1 and
  SMP4 reached the expected missing-root-filesystem panic with KUnit disabled.

  Symbol inspection shows that the native images define both entries in
  ``rust/kernel.o``. Native configurations retain 14 helpers in
  ``kernel/fork.o``. Fallback and C-only retain the original entries there.
  No package helper, test-control, or test-suite symbol enters an export
  table. The Production image contains no package test control.

  Risk: A wrong flag promotion or conflict check can admit an invalid clone
  request. A missed stack normalization can construct a task with the wrong
  user stack. A wrong trace or ptrace decision can notify the wrong tracer.
  A publication or vfork ordering error can expose a task before its PID
  state is ready or wake a vfork parent too early. A missed PID or task
  reference release can leak a process object. The exit condition is one
  production definition per entry in every configuration class, unchanged
  layout and lock contracts, and a clean focused, diagnostic, ABI, and symbol
  matrix.

Executable loader state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-execve-loader-state`.

  Rust directly defines ``do_execveat_common()``, ``kernel_execve()``,
  ``bprm_execve()``, and ``exec_binprm()``. Rust owns NPROC admission,
  argument and environment publication, missing-argv normalization,
  credential and unsafe-exec admission, security commit order, check-only
  handling, post-commit success and failure sequencing, interpreter depth and
  rotation, execfd handover, fatal-signal selection, old PID capture, and
  audit, trace, ptrace, and connector notification order. C retains binary
  program allocation and release, string copying, stack calculation,
  credentials, security and LSM callbacks, address-space replacement,
  binary-format callbacks, scheduler and MM CID operations, file references,
  observability, architecture behavior, and complete fallback. Fifty-three
  narrow helpers expose one lower operation each.

  Test: Native runs five cases and Fallback and C-only run four cases at
  SMP1 and SMP4. The suite executes a minimal ELF, rejects a user argument
  fault, checks kernel-entry failure, exercises native failure controls, and
  runs four concurrent executions. KASAN, KCSAN, MGLRU, PREEMPT_RT, and
  Production complete the configuration matrix.

  Symbol inspection shows that native images define all four entries in
  ``rust/kernel.o``. Native configurations retain the 53 helpers in
  ``fs/exec.o``. Fallback and C-only retain the original C entries there. No
  package helper, test-control, or test-suite symbol enters an export table.
  The Production image contains no package test control.

  Risk: A wrong argument count or stack limit can publish malformed exec
  strings. A missed credential or security step can commit the wrong
  privilege state. A wrong interpreter depth, file rotation, or execfd rule
  can load the wrong image or leak an open-exec reference. A post-commit
  failure that returns to user mode can execute with a partially replaced
  address space. The exit condition is one production definition per entry in
  every configuration class, unchanged layout and callback contracts, and a
  clean focused, diagnostic, ABI, and symbol matrix.

Child wait and reap state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-wait-child-state`.

  Rust directly defines ``kernel_waitid_prepare()``, ``kernel_waitid()``,
  ``kernel_wait4()``, ``kernel_wait()``, ``__do_wait()``, and
  ``pid_child_should_wake()``. Rust owns wait-option and selector validation,
  PID reference acquisition and release, child and ptracee eligibility,
  known-PID and complete-list search selection, thread-group and
  ``__WNOTHREAD`` traversal, task-list and waitqueue order, zombie, stopped,
  and continued transition selection, scheduling retry, signal interruption,
  result publication, and final PID release. C retains the task, PID, signal,
  waitqueue, wait option, wait information, and resource layouts, list
  traversal storage, task-list locking, state transitions, accounting, task
  release, scheduler and waitqueue primitives, PID operations, user copying,
  trace, and complete fallback. Forty-one narrow helpers expose one lower
  operation each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1
  and six cases on SMP4. Fallback and C-only passed four behavior cases at
  each CPU count. The 14 focused boots passed 76 cases with no failures or
  skips. Adjacent executable, signal, ptrace, task-exit, signal-dequeue, and
  signal-retarget suites passed. SMP1 and SMP4 io_uring probes completed
  ``IORING_OP_WAITID``. KASAN, lockdep, and focused KCSAN runs reported no
  package diagnostics. Production SMP1 and SMP4 reached the expected
  missing-root-filesystem panic with KUnit disabled.

  Symbol inspection shows that native images define all six entries in
  ``rust/kernel.o``. Native configurations retain the 41 helpers in
  ``kernel/exit.o``. ``kernel/umh.o`` and ``io_uring/waitid.o`` directly
  relocate to the native entries. Fallback and C-only retain the original C
  path and define no package helper. No package production, helper,
  test-control, or test-suite symbol enters an export table. The Production
  image contains no package test control.

  Risk: A wrong PID selector can wait on an unrelated task. A missed clone,
  ptrace, or thread-group rule can select an ineligible child. A waitqueue or
  task-list order error can lose a wakeup or deadlock. A wrong zombie, stop,
  or continue transition can publish an invalid status or leave task state
  locked. A missed PID release can leak a process object. A wrong status copy
  or ``EAGAIN`` conversion can return a false result to user space. The exit
  condition is one production definition per entry in every configuration
  class, unchanged layout and lock contracts, and a clean focused,
  diagnostic, ABI, and symbol matrix.

Pidfd operation state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-pidfd-operation-state`.

  Rust directly defines ``pidfd_pid()``, ``pidfd_prepare()``,
  ``pidfd_get_pid()``, ``pidfd_get_task()``, ``pidfd_create()``,
  ``pidfd_open()``, ``pidfd_poll()``, ``pidfd_send_signal()``, and
  ``do_notify_pidfd()``. Rust owns pidfd identification, stale and live
  admission, descriptor and file rollback, PID and task reference lifetime,
  thread and process selector validation, namespace admission, signal
  information validation, signal scope selection, poll readiness, exit
  notification, and failure observation. C retains the shared layouts,
  descriptor and pidfs file operations, PID and task reference primitives,
  waitqueue and RCU operations, namespace queries, user copying, signal
  delivery, and complete fallback. Thirty-nine narrow helpers expose one
  lower operation each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed seven cases on
  SMP1 and seven cases on SMP4. Fallback and C-only passed six behavior
  cases at each CPU count. The 14 focused boots passed 94 cases with no
  failures or skips. Native failure controls exercise all 14 stages. Real
  production paths verify rollback after descriptor, file, installation,
  lookup, signal, and poll errors. Four workers complete 128 concurrent
  pidfd cycles. KASAN, lockdep, and focused KCSAN runs reported no package
  diagnostics. Production SMP1 and SMP4 reached the expected
  missing-root-filesystem panic with KUnit disabled.

  Symbol inspection shows that native images define all nine entries in
  ``rust/kernel.o``. Native C objects define the 39 helpers and directly
  relocate to the Rust entries. The pidfs file-operation table directly
  references the Rust poll entry. Fallback and C-only retain the original C
  path and define no package helper. No package production, helper,
  test-control, or test-suite symbol enters an export table. The Production
  image contains no package test control.

  Risk: A wrong file identification can select a non-pidfd object. A missing
  descriptor or file rollback can leak a resource. A wrong PID or thread
  selector can signal an unrelated task. A missed namespace check can cross
  a PID namespace boundary. A wrong signal scope can target a thread group
  instead of one thread or a process group. A poll ordering error can lose
  an exit wakeup. A missed PID or task release can retain a process object.
  The exit condition is one production definition per entry in every
  configuration class, unchanged layout and callback contracts, and a clean
  focused, diagnostic, ABI, and symbol matrix.

Remote process-memory access state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-process-vm-access-state`.

  Rust directly defines ``process_vm_rw_pages()``,
  ``process_vm_rw_single_vec()``, ``process_vm_rw_core()``, and
  ``process_vm_rw()``. Rust owns request validation, local and remote iovec
  import order, page-count selection, stack and temporary page-array
  lifetime, task and mm reference ownership, remote-vector traversal,
  mmap-lock scope, page-pinning batches, copy direction, dirty publication,
  unpinning, partial-result conversion, failure observation, and cleanup
  order. C retains the iovec, iterator, task, mm, page, and VMA layouts,
  user and compat iovec copying, local iterator construction, task and mm
  lookup primitives, mmap locking, remote pinning, page copying, dirty
  unpinning, the syscall wrappers, and the complete fallback. Five narrow
  helpers expose the iterator count, mmap read lock, mmap read unlock,
  compatibility query, and task release.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1
  and six cases on SMP4. Fallback and C-only passed five behavior cases at
  each CPU count. The 14 focused boots passed 80 cases with no failures or
  skips. Tests cover reads, writes, partial copies, invalid requests, legacy
  oversized iovec handling, a 1025-page temporary-array boundary, failure
  injection at all 13 native stages, and four concurrent workers. KASAN,
  lockdep, and focused KCSAN runs reported no package diagnostics.
  Adjacent Native SMP4 runs passed ``mm_lifetime`` 6 of 6, ``dup_mmap``
  2 of 2, and ``vma_state`` 9 of 9 cases.
  Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled.

  Symbol inspection shows that native images define all four entries in
  ``rust/kernel.o``. Native configurations retain the five helpers in
  ``mm/process_vm_access.o``. The x86-64 and compat syscall wrappers directly
  relocate to the native entry. Fallback and C-only retain the original C
  path and define no package helper. No package production, helper,
  test-control, or test-suite symbol enters an export table. The Production
  image contains no package test control.

  Risk: A wrong iovec order can copy in the wrong direction. A wrong page
  count or temporary-array size can overrun storage. A missing task or mm
  reference can access a freed address space. A wrong mmap-lock scope or pin
  batch can race address-space changes. A missed dirty publication can lose
  remote writes. A missed unpin can retain pages. A wrong partial-result rule
  can hide copied bytes or report uncopied bytes. The exit condition is one
  production definition per entry in every configuration class, unchanged
  layout and callback contracts, and a clean focused, diagnostic, ABI, and
  symbol matrix.

Restartable-sequence transition state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-rseq-transition-state`.

  Rust directly defines ``rseq_transition_operation()``,
  ``rseq_register()``, ``rseq_unregister()``, ``rseq_reregister()``, and
  ``rseq_length_valid()``. Rust owns register, unregister, and re-registration
  dispatch order, flag validation, user-area admission, original and extended
  ABI length and alignment checks, ABI version selection, time-slice feature
  selection, user-area initialization order, registration and version
  publication, exit-update activation, registration lookup, error selection,
  user ID reset order, task reset order, and failure recovery. C retains the
  rseq, event, ID, and task layouts, user copying and fault regions, signal
  delivery, generic IRQ and time-slice compile-time selection, the runtime
  time-slice key, IRQ-protected task reset, exit-to-user event raising, the
  syscall wrappers, and the complete fallback. Fifteen narrow helpers expose
  one current-task query, user-access operation, field snapshot or
  publication, signal operation, layout value, compile-time selection, or
  runtime feature query each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed four cases on SMP1
  and four cases on SMP4. Fallback and C-only passed three behavior cases at
  each CPU count. The 14 focused boots passed 52 cases with no failures or
  skips. Tests cover registration, re-registration, unregistration, original
  and extended areas, validation precedence, ABI version and time-slice
  advertisement, failure controls at all nine native stages, recovery, and
  four concurrent registrations. Native, KASAN, and PREEMPT_RT exercised the
  time-slice extension. KCSAN and MGLRU exercised extended registration with
  the feature disabled. Focused KCSAN runs used ``nohz=off``. KASAN, KCSAN,
  and lockdep runs reported no package diagnostics. Production SMP1 and SMP4
  reached the expected missing-root-filesystem panic with KUnit disabled.

  Symbol inspection shows that native images define all five entries in
  ``rust/kernel.o``. Native configurations retain the 15 helpers in
  ``kernel/rseq.o``. The x86-64 and compat rseq syscall wrappers directly
  relocate to the native transition entry. Fallback and C-only retain the
  original C path and define no package helper. No package production,
  helper, test-control, or test-suite symbol enters an export table. The
  Production image contains no package test control.

  Risk: A wrong flag precedence can make an unregister request take the
  ordinary registration path. A wrong length or alignment rule can admit an
  invalid user area. A wrong user initialization order can expose stale
  fields. A publication before pointer, length, signature, slice, or version
  can make a partial registration visible. A missed exit update can leave
  user IDs stale. A wrong reset order can write through an invalid pointer or
  retain task state after a clean user reset. The exit condition is one
  production definition per entry in every configuration class, unchanged
  layout and syscall contracts, and a clean focused, diagnostic, ABI, and
  symbol matrix.

  The integrated Stage I gate reran all six Stage I suites in Native,
  Fallback, C-only, KASAN, KCSAN, MGLRU, and PREEMPT_RT configurations.
  Each configuration ran at SMP1 and SMP4. The 14 boots selected 564 cases,
  passed 557, skipped seven expected SMP1 concurrency cases, and reported no
  failure. Stage I is recorded in :doc:`native-wave6-stage-i`.

User namespace lifecycle and ownership state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-user-namespace-state`.

  Rust directly defines ``create_user_ns()``, ``unshare_userns()``,
  ``__put_user_ns()``, ``user_namespace_release()``, ``userns_get()``,
  ``userns_put()``, ``userns_install()``, ``userns_owner()``, and
  ``ns_get_owner()``. Rust owns creation depth, quota, chroot, mapping, and
  security admission order, common initialization, identity and limit
  publication, flag and keyring setup, sysctl and credential commit,
  namespace-tree publication, failure unwind, unshare credential
  preparation, delayed recursive release, installation validation, and
  owner ancestry selection. C retains the randomized shared layouts, ucount
  accounting, mutex and RCU primitives, allocation, id-map release,
  namespace-tree operations, security and capability callbacks, key and
  sysctl primitives, workqueue operations, and the complete fallback. The 57
  narrow helpers expose one layout snapshot or publication, quota operation,
  policy query, allocation or free, credential field operation,
  namespace-tree operation, workqueue operation, or subsystem callback each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed four cases on SMP1
  and four cases on SMP4. Fallback and C-only passed three behavior cases at
  each CPU count. The 14 focused boots passed 52 cases with no failures or
  skips. Tests cover creation admission, identity, limits, flags, sysctls,
  credentials, child ucount ownership, delayed recursive release, unshare,
  proc-namespace callbacks, failure injection and recovery, and four
  concurrent creators. The SMP4 adjacent boot passed the credential
  lifecycle, namespace proxy lifecycle, common capability, and mount
  namespace suites with 40 cases and no failures. No focused or adjacent run
  reported a ``BUG``, ``WARNING:``, KASAN or KCSAN report, lock dependency
  diagnosis, Oops, or unexpected panic. Production SMP1 and SMP4 completed
  the vfork probe with ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that native images define all nine entries in
  ``rust/kernel.o``. Native configurations retain the 57 helpers in
  ``kernel/user_namespace.o``. The C table ``userns_operations`` directly
  references the Rust callbacks. Fallback and C-only retain the original C
  path and define no package helper. The Fallback Rust image defines no
  package production entry. ``vmlinux.symvers`` contains only
  ``__put_user_ns`` as a normal ``EXPORT_SYMBOL``. The other production
  entries, all helpers, and all test controls remain unexported.

  Risk: A wrong admission order can reserve quota before a depth rejection
  or expose a namespace after a failed initialization. A wrong credential
  publication order can leave a namespace without a valid reference or
  inherited creator observation. A missed release step can retain id maps,
  sysctls, keys, common state, an RCU view, quota, or a parent namespace. A
  wrong install order can replace the credential namespace before privilege
  validation. A wrong owner walk can escape the current hierarchy or return
  an unreferenced owner. The exit condition is one production definition per
  entry in every configuration class, unchanged layout and callback
  contracts, the original export class, and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Namespace unshare and setns state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-unshare-setns-state`.

  Rust directly defines ``ksys_unshare()``, ``check_setns_flags()``,
  ``prepare_nsset()``, ``validate_nsset()``, ``commit_nsset()``,
  ``put_nsset()``, and ``ksys_setns()``. Rust owns unshare flag implications,
  filesystem and file-table preparation, user namespace and namespace proxy
  preparation, ucount conversion, the complete commit and unwind sequence,
  setns target selection and snapshot, namespace installation and reference
  lifetime, the point of no return, and cleanup. C retains the process,
  credential, filesystem, file-table, namespace proxy, and namespace
  layouts, syscall and fd shells, locking, namespace copy and install
  callbacks, capability and ptrace checks, reference operations, subsystem
  callbacks, and the complete fallback. The 60 narrow helpers expose one
  compile-time flag query, layout snapshot or publication, reference
  operation, allocation or free, lock or callback wrapper, or namespace
  conversion each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on
  SMP1 and five cases on SMP4. Fallback and C-only passed four behavior
  cases at each CPU count. The 14 focused boots passed 66 cases with no
  failures or skips. Tests cover flag admission, unshare no-op and mount
  namespace replacement, real UTS namespace file entry, four concurrent
  setns workers, failure injection, and all 29 native setns and unshare
  stages. The SMP4 adjacent runs passed the unshare and setns, user
  namespace, namespace proxy lifecycle, mount namespace, and credential
  lifecycle suites. No focused or adjacent run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, lock dependency diagnosis, Oops, or
  unexpected panic. Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that native images define all seven entries in
  ``rust/kernel.o``. Native configurations retain the 60 helpers in
  ``kernel/fork.o`` and ``kernel/nsproxy.o``. The setns syscall shell
  directly relocates to the native entry. Fallback and C-only retain the
  original C path and define no package helper. The Fallback Rust image
  defines no package production entry. No package production entry, helper,
  test control, or test suite enters an export table.

  Risk: A wrong unshare implication can admit an invalid clone combination.
  A wrong preparation or unwind order can leak a filesystem copy, file
  table, credential, ucount conversion, or namespace proxy. A wrong commit
  order can publish a file table, namespace proxy, or credential before its
  prerequisite state. A wrong setns snapshot can use an unreferenced target
  namespace or release a reference before installation. A wrong install or
  commit order can publish part of the target namespace set before a later
  validation failure. The exit condition is one production definition per
  entry in every configuration class, unchanged layouts and syscall
  contracts, unchanged error precedence, and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Capability transition state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-capability-transition-state`.

  Rust directly defines ``cap_capset()``,
  ``cap_bprm_creds_from_file()``, ``cap_task_fix_setuid()``, and
  ``cap_task_prctl()``. Rust owns capset subset admission, ambient masking,
  file and root capability combination, exec identity and ptrace downgrade,
  ambient cancellation, permitted and effective publication, secure-exec
  selection, set-user-ID and filesystem-user-ID fixup, bounding-set and
  securebits changes, keep-caps, ambient prctl transitions, and credential
  prepare and commit selection. C retains credential, task, executable,
  capability, identity, securebits, and prctl layouts, credential allocation
  and commit, file capability decoding, id mapping, namespace and ptrace
  checks, audit and diagnostic callbacks, LSM registration, and the complete
  fallback. The 24 narrow helpers expose one layout snapshot or publication,
  identity or capability conversion, permission query, credential
  allocation or commit, file-capability input, or diagnostic callback each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on
  SMP1 and five cases on SMP4. Fallback and C-only passed four behavior
  cases at each CPU count. The 14 focused boots passed 66 cases with no
  failures or skips. Tests cover capset admission and ambient masking,
  set-user-ID and filesystem-user-ID fixup, bounding-set, securebits,
  keep-caps, and ambient prctl reads and rejection, four concurrent
  credential transitions, failure injection, and all 31 native stages. The
  SMP4 adjacent runs passed the common capability, credential lifecycle,
  exec loader, kernel clone, restartable-sequence, user namespace, and
  unshare and setns suites. No focused or adjacent run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, lock dependency diagnosis, Oops, or
  unexpected panic. Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that native images define all four entries in
  ``rust/kernel.o`` and all 24 helpers in ``security/commoncap.o``.
  Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry. No
  package production entry, helper, test control, or test suite enters an
  export table.

  Risk: A wrong subset check can preserve or grant a capability outside the
  current credential or bounding set. A wrong exec ordering can publish an
  identity before its ptrace downgrade, preserve ambient capabilities across
  a file-capability or identity transition, or apply securebits before the
  audit decision. A wrong set-user-ID fixup can leak effective filesystem
  privilege across a uid transition. A wrong prctl admission can bypass a
  locked securebit or raise an ambient capability without its required
  permitted and inheritable bits. The exit condition is one production
  definition per entry in every configuration class, unchanged layouts and
  LSM hook contracts, unchanged error precedence, and a clean focused,
  adjacent, diagnostic, ABI, and symbol matrix.

Keyring link state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-keyring-link-state`.

  Rust directly defines ``keyctl_keyring_clear()``,
  ``keyctl_keyring_link()``, ``keyctl_keyring_move()``, and
  ``keyctl_keyring_unlink()``. Rust owns lookup and error precedence,
  administrative clear fallback, KEEP admission, move flag validation,
  exclusive conflict selection, reference unwind, and syscall return
  selection. C retains key and keyring layouts, user lookup, permission and
  LSM checks, reference operations, keyring locks, associative-array edits,
  cycle detection, quota accounting, notifications, and the complete
  fallback. Six narrow helpers expose one lookup, reference release, retained
  flag query, or administrative capability query each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1
  and five cases on SMP4. Fallback and C-only passed four behavior cases at
  each CPU count. Tests cover link replacement, unlink, clear, cross-ring and
  same-ring move, exclusive conflict, invalid flags, KEEP rejection, four
  concurrent workers, failure injection, and all 24 native stages. No focused
  or adjacent run reported a kernel diagnostic. The SMP4 adjacent runs passed
  the common capability, credential lifecycle, capability transition, user
  namespace, and unshare and setns suites with 37 cases. Production SMP1 and
  SMP4 completed the vfork probe with ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that native images define all four entries in
  ``rust/kernel.o`` and all six helpers in ``security/keys/keyctl.o``.
  Fallback and C-only retain the original C path and define no package helper.
  The existing ordinary exports for the lower-level link, unlink, move, and
  clear primitives retain their class. No package production entry, helper,
  test control, or test suite enters an export table.

  Risk: A wrong lookup order changes error precedence and may acquire a
  reference with the wrong permission. A lost reference leaks a key. A doubled
  release can free an object still in use. A wrong KEEP rule can remove a
  protected key or ring. A wrong move flag or lock order can displace an
  exclusive destination or deadlock two nested keyrings. A publication before
  restriction and cycle checks can install an invalid link. The exit
  condition is one production definition per entry in every configuration
  class, unchanged keyctl and export contracts, unchanged error precedence,
  and a clean focused, adjacent, diagnostic, ABI, and symbol matrix.

Seccomp filter state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-seccomp-filter-state`.

  Rust directly defines ``__seccomp_permit_syscall()``, ``do_seccomp()``,
  ``prctl_get_seccomp()``, and ``prctl_set_seccomp()``. Rust owns operation
  and flag admission, native and compat filter-copy length and privilege
  ordering, strict and filter mode selection, listener and thread
  synchronization admission, filter path limits, publication and mode order,
  action priority, errno truncation, trace rechecking, and skip selection. C
  retains task, signal, seccomp, filter, listener, and BPF layouts, user
  copying, capability queries, BPF construction and execution, locks,
  registers, ptrace and signal delivery, audit, notifications, descriptor
  operations, architecture side effects, and the complete fallback. Forty-two
  narrow helpers expose one retained operation each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1
  and five cases on SMP4. Fallback and C-only passed four behavior cases at
  each CPU count. Tests cover operation admission, strict mode and
  ``TIF_NOTSC``, repeated filter and listener installation, duplicate
  listeners, four concurrent installers, action classification, errno
  truncation, failure injection, and all 50 native stages. The userspace
  action probe passed errno, trace, trap, log, allow, user notification, both
  kill actions, priority, and strict-mode ``SIGKILL``. No focused or adjacent
  run reported a kernel diagnostic. The SMP4 adjacent runs passed commoncap,
  credential lifecycle, capability transition, user namespace, unshare and
  setns, and keyring link state with 42 cases. Production SMP1 and SMP4
  completed the vfork probe with ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that native images define all four entries in
  ``rust/kernel.o`` and all 42 helpers in ``kernel/seccomp.o``. Fallback and
  C-only retain the original C path and define no package helper. The
  Fallback Rust image defines no package production entry. No package
  production entry, helper, test control, or test suite enters an export
  table.

  Risk: A wrong copy, length, or privilege order changes ``EFAULT``,
  ``EINVAL``, and ``EACCES`` precedence. A missing strict-mode side effect
  leaves user TSC access enabled. A wrong listener, synchronization, or
  publication order can leak a descriptor or expose an invalid filter chain.
  A wrong action priority or errno cap changes syscall results, and a wrong
  trace recheck can evaluate stale syscall data. The exit condition is one
  production definition per entry in every configuration class, unchanged
  seccomp ABI and error precedence, and a clean focused, adjacent,
  diagnostic, ABI, and symbol matrix.

Syscall audit state
  Status: ``migrated``.

  Evidence: :doc:`native-wave6-audit-syscall-state`.

  Rust directly defines ``__audit_syscall_entry()`` and
  ``__audit_syscall_exit()``. Rust owns context admission, unused-context
  validation, state selection, dummy and rule-count decisions, audit daemon
  admission, entry-field publication, killed-tree handling, return fixup,
  filter order, record selection, and context reset. C retains the audit
  context, name, auxiliary data, tree, timestamp, and reusable-state layouts,
  context allocation and release, architecture and realtime primitives,
  audit daemon classification, rule and permission filters, inode and file
  filters, return normalization, record generation, netlink delivery,
  diagnostics, and the complete fallback. Twenty narrow helpers expose one
  layout access, global query, timestamp operation, field publication,
  filter, record, diagnostic, or cleanup operation each.

  Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed six cases on SMP1
  and six cases on SMP4. Fallback and C-only passed five behavior cases at
  each CPU count. Tests cover null and disabled contexts, build-context
  publication, restart-code return fixup, dummy entry and exit, record exit,
  context reset, four concurrent workers, and all 21 native failure stages.
  No focused or adjacent run reported a kernel diagnostic. The SMP4 adjacent
  runs passed commoncap, credential lifecycle, and seccomp filter state with
  28 cases. Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.

  Symbol inspection shows that Native ``rust/kernel.o`` defines both entries
  and ``kernel/auditsc.o`` defines all 20 helpers. Fallback and C-only retain
  the original C path and define no package helper. The Fallback Rust image
  defines no package production entry. No package production entry, helper,
  test control, or test suite enters an export table.

  Risk: A wrong admission or state order can audit the wrong syscall, return
  before reset, or leave a reusable context populated. A dummy or audit
  daemon decision error can emit a record with the wrong fields or suppress
  a required record. A wrong killed-tree, return, filter, or record order can
  change record visibility or expose stale data. The exit condition is one
  production definition per entry in every configuration class, unchanged
  audit state and context ABI, unchanged filter and record order, and a clean
  focused, adjacent, diagnostic, ABI, and symbol matrix.

  The integrated Stage J gate reran all six Stage J suites in Native,
  Fallback, C-only, KASAN, KCSAN, MGLRU, and PREEMPT_RT configurations.
  Each configuration ran at SMP1 and SMP4. The 14 boots selected 400 Stage J
  cases, passed all 400, and skipped none. The adjacent security matrix passed
  28 cases. Stage J is recorded in :doc:`native-wave6-stage-j`.

Folio page-cache classification
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-folio-page-cache-state`.

  Rust directly defines ``folio_mapping()``, ``folio_flush_mapping()``,
  ``folio_inode()``, ``mapping_large_folio_support()``,
  ``mapping_pmd_folio_support()``, and ``mapping_max_folio_size()``. Rust
  owns slab rejection, swap-cache address-space selection, tagged-mapping
  rejection, cache-flush classification, host-inode selection, large-folio
  order checks, PMD-order checks, byte-size conversion, and diagnostic order.
  C retains the folio, address-space, inode, and swap layouts, page and
  swap-cache flags, order storage, anonymous and KSM tags, architecture page
  geometry, diagnostics, ordinary export metadata, and the complete
  fallback. Fallback and C-only configurations retain the original
  out-of-line and inline implementations.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  the focused suite at SMP1 and SMP4. The ten boots passed 71 cases with three
  expected SMP1 concurrency skips.

  Symbol inspection shows that Native, KASAN, and PREEMPT_RT define all six
  entries in ``rust/kernel.o``. Fallback and C-only define
  ``folio_mapping()`` in ``mm/util.o`` and compile the other five entries
  inline. Native, KASAN, and PREEMPT_RT list all six symbols as ordinary
  exports. A proprietary module imports all six entries. A production image
  without test selectors loads that module and completes all six
  classifications.

  Risk: A wrong mapping tag can expose an anonymous or KSM pointer as an
  address space. A wrong swap-cache decision can select the wrong mapping.
  An order or page-size error can misclassify folio support. An export-class
  change can break modules. The exit condition is one production definition
  per out-of-line entry in every configuration class, unchanged inline
  fallback behavior, a clean focused and diagnostic matrix, and a successful
  production ABI probe.

Reclaim and swap-release state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-reclaim-migration-writeback-state`.

  Rust directly defines ``remove_mapping()``,
  ``check_move_unevictable_folios()``, ``folio_free_swap()``, and the internal
  ``rust_reclaim_migration_writeback_remove_mapping()`` shrinker entry. Rust
  owns swap-cache versus page-cache lock selection, refcount freeze and dirty
  rollback, workingset shadow creation, page-cache and swap-cache deletion
  order, xarray and inode unlock order, ``free_folio`` dispatch, unevictable
  LRU isolation and rescue, swap writeback and suspended-storage rejection,
  remaining-swap rejection, swap-cache deletion, and dirty publication. C
  retains folio, mapping, swap, LRU, refcount, xarray, and callback layouts,
  narrow lock, field, swap, LRU, accounting, and callback helpers, the
  ``folio_swapcache_freeable()`` helper used by another swap path, export
  metadata, and the complete C fallback. Fallback and C-only configurations
  retain the original production functions.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed
  the focused suite at SMP1 and SMP4. The ten boots passed 81 cases with five
  expected SMP1 concurrency skips. The success case used a real 64 MiB swap
  area and verified final swap-cache deletion and dirty publication.

  Symbol inspection shows that Native, KASAN, and PREEMPT_RT define all
  production and internal entries in ``rust/kernel.o``. Fallback and C-only
  retain the original C definitions. ``check_move_unevictable_folios()``
  remains a GPL-only export. ``remove_mapping()``, ``folio_free_swap()``, the
  internal shrinker entry, helpers, and test selectors remain unexported. A
  GPL module calls the empty-batch production entry on a test-disabled SMP4
  image.

  Risk: A lock-order or refcount mistake can race a mapping change or release
  a live folio. A dirty or shadow rollback mistake can lose file data or
  refault history. An LRU rescue mistake can corrupt unevictable accounting.
  A swap release error can free storage that still has a mapping or reuse
  storage while writeback is active. The exit condition is one production
  definition per entry in every configuration class, unchanged lock and
  refcount contracts, a real successful swap-release fixture, unchanged
  export classes, and a clean focused and diagnostic matrix.

Address-space mapping teardown
  Status: ``migrated``.

  Evidence: :doc:`exit-mmap`.

  Rust directly defines ``exit_mmap()``. Rust owns mmu-notifier release order,
  the mmap read and write lock sequence, architecture exit placement, VMA
  iteration, page-table teardown, OOM state publication, reverse-map removal,
  accounting accumulation, and final accounting release. C retains mmu
  notifier, map-tree, VMA, TLB, page-table, architecture, trace, and accounting
  primitives. C also retains opaque stack storage for the private VMA iterator,
  unmap descriptor, and TLB gather state. C fallback and C-only configurations
  retain the complete implementation.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations exercise empty-tree exit, populated VMA teardown, accounting,
  and the userspace fork-and-exit path.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``exit_mmap()`` and ``kernel/fork.o`` contains only an undefined reference.
  Fallback and C-only objects define the entry in ``mm/mmap.o`` and none in
  Rust. The entry remains unexported, each linked image has one definition, no
  old ``rust_exit_mmap`` symbol remains, and the production image has no
  unresolved symbol.

  Risk: A wrong lock transition, OOM ordering, VMA iteration, or accounting
  decision can expose freed mappings, corrupt the maple tree, or release the
  wrong accounting total. The exit condition is one production definition in
  every configuration class and a clean pass of the focused KUnit, userspace,
  KASAN, lockdep, PREEMPT_RT, and adjacent lifecycle matrices.

Address-space VMA-tree duplication
  Status: ``migrated``.

  Evidence: :doc:`dup-mmap`.

  Rust directly defines ``dup_mmap()``. Rust owns the source and destination
  mmap lock order, VMA iteration, ``MADV_DONTFORK`` and ``MADV_WIPEONFORK``
  decisions, accounting, VMA clone and policy sequence, reverse-map insertion,
  page-range copying, architecture completion, failure depth, partial rollback,
  unlock order, and userfaultfd completion. C retains maple-tree, VMA, policy,
  reverse-map, page-table, architecture, and userfaultfd primitives. C also
  retains the private VMA iterator, userfaultfd list, and charge layout. C
  fallback and C-only configurations retain the complete implementation.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations exercise successful duplication, every injected failure
  stage, rollback, and the userspace fork path.

  Symbol inspection shows that native ``rust/kernel.o`` defines ``dup_mmap()``
  and C caller objects contain only undefined references. Fallback and C-only
  objects define the entry in ``mm/mmap.o`` and none in Rust. The entry remains
  unexported, each linked image has one definition, no old ``rust_dup_mmap``
  symbol remains, and the production image has no unresolved symbol.

  Risk: A lock-order, rollback-depth, accounting, or VMA insertion mistake can
  expose a partial address space, corrupt the maple tree, leak a file or
  policy reference, or leave page tables for an unpublished mm. The exit
  condition is one production definition in every configuration class and a
  clean pass of the focused KUnit, userspace, KASAN, lockdep, PREEMPT_RT, and
  adjacent fork matrices.

Address-space range unmapping
  Status: ``migrated``.

  Evidence: :doc:`vma-unmap`.

  Rust directly defines ``__vm_munmap()``, ``do_vmi_munmap()``,
  ``do_munmap()``, and ``vm_munmap()``. Rust owns page alignment, address-space
  limit validation, length rounding and overflow, first-overlap lookup,
  empty-range lock handling, killable write locking, conditional unlock,
  wrapper dispatch and lock contracts, aligned unmap dispatch, and userfaultfd
  completion order. C retains current-mm field access, mmap locking,
  ``TASK_SIZE``, maple-tree lookup, iterator initialization, aligned unmap,
  and userfaultfd completion. C also retains the private VMA iterator and
  userfaultfd list layout. C fallback and C-only configurations retain the
  complete implementations.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations exercise invalid boundaries, alignment, empty ranges,
  partial and multi-VMA unmapping, shared mappings, and concurrent map/unmap
  workloads. The userspace workload also covers ``MREMAP_FIXED`` replacement
  and AIO context teardown.

  Symbol inspection shows that native ``rust/kernel.o`` defines all four
  entries. Native ``mm/mmap.o`` has no definition of ``do_munmap()`` or
  ``vm_munmap()``, and native ``mm/vma.o`` has no definition of
  ``__vm_munmap()`` or ``do_vmi_munmap()``. Fallback and C-only objects define
  the wrappers in ``mm/mmap.o`` and the two range entries in ``mm/vma.o``.
  ``vm_munmap()`` remains an ordinary export, and the other three entries
  remain unexported. Each linked image has one definition, and the production
  image has no unresolved symbol.

  Risk: A validation, lock, lookup, or completion mistake can unmap the wrong
  range, leave a write lock held, report userfaultfd events out of order, or
  expose partially removed mappings. The exit condition is one production
  definition per entry in every configuration class and a clean pass of the
  focused, concurrency, KASAN, lockdep, PREEMPT_RT, and adjacent munmap
  matrices.

Aligned address-space range unmapping
  Status: ``migrated``.

  Evidence: :doc:`vma-munmap-complete` and :doc:`vma-munmap-gather`.

  Rust directly defines ``do_vmi_align_munmap()``. Rust owns detached-tree
  gather sequencing, completion snapshots, main-tree clearing, rollback,
  lock downgrade, address-space accounting, VMA removal, validation, final
  unlock, and detached-tree destruction. C retains opaque stack storage,
  private maple-tree and VMA-operation layouts, and the named primitive
  helpers. C fallback and C-only configurations retain the complete
  implementation.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations exercise successful alignment, gather, clear, completion,
  rollback, concurrent unmapping, ``MAP_FIXED`` replacement, ``brk`` shrink,
  and SysV shared-memory detach.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``do_vmi_align_munmap()`` and C caller objects contain only undefined
  references. Fallback and C-only objects define the entry in ``mm/vma.o`` and
  none in Rust. The entry remains unexported, each linked image has one
  definition, no old ``rust_do_vmi_align_munmap`` symbol remains, and the
  production image has no unresolved symbol.

  Risk: A gather, snapshot, clear, rollback, accounting, or callback-lifetime
  mistake can lose a VMA, release the mmap lock in the wrong state, or expose
  a partially changed address space. The exit condition is one production
  definition in every configuration class and a clean pass of the focused,
  concurrency, diagnostic, and adjacent lifecycle matrices.

Address-space construction and copy
  Status: ``migrated``.

  Evidence: :doc:`copy-mm`.

  Rust directly defines ``mm_init()`` and ``copy_mm()``. Rust owns the complete
  non-fallible construction order, inherited flag and default-VMA selection,
  fallible resource acquisition and reverse cleanup, private address-space
  duplication, binary-format reference handling, ``CLONE_VM`` sharing,
  kernel-thread attachment, and task address-space publication. C retains
  address-space slab allocation, field constructors, architecture hooks,
  scheduler and RSS construction, VMA-tree duplication primitives,
  binary-format helpers, and scheduler-cache setup. C fallback and C-only
  configurations retain the complete implementations.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations exercise construction, constructor failure injection, private
  duplication, VMA failure cleanup, and kernel-thread attachment. The
  userspace fork and thread selftest covers the production private and
  ``CLONE_VM`` decisions.

  Symbol inspection shows that native ``rust/kernel.o`` defines both entries
  and native ``kernel/fork.o`` contains only undefined references. Fallback
  and C-only objects define both entries in C and none in Rust. The entries
  remain unexported, each linked image has one definition, and the
  production image has no unresolved symbol.

  Risk: An ordering or cleanup mistake can leak architecture, scheduler, RSS,
  VMA, or module resources. Publishing an address space before duplication
  completes can expose partially initialized state. The exit condition is one
  production definition per entry in every configuration class and a clean
  pass of the KUnit, userspace, KASAN, lockdep, and PREEMPT_RT matrices.

IRQ work execution
  Status: ``migrated``.

  Evidence: :doc:`native-irq-work`.

  Rust directly defines the seven public queue, tick, single-item, drain,
  needs-CPU, and synchronization entries. Rust owns claim and duplicate
  suppression, local and remote queue policy, PENDING and BUSY transitions,
  lockless-list draining, reentrant callbacks, timer-tick processing, and fast
  and slow synchronization decisions. C retains per-CPU storage, delivery and
  worker plumbing, context diagnostics, low-level primitives, and export
  metadata. The three historical GPL exports remain unchanged. The other four
  public entries and the PREEMPT_RT lazy-worker bridge remain unexported. C
  fallback configurations retain the complete implementations.

IRQ descriptor action state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-irq-descriptor-action-state`.

  Rust directly defines the eight production suspend, wakeup, disabled,
  masked, in-progress, wakeup-armed, VCPU-forwarding, and reservation queries
  when ``CONFIG_RUST_IRQ_DESCRIPTOR_ACTION_STATE`` is enabled. Rust owns
  independent state-bit classification through one shared state-word helper.
  C retains descriptor and action layouts, state-word access, locks,
  callbacks, tracing, irqchip operations, and the complete inline fallback.
  Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed SMP1 and
  SMP4 focused runs. The eight queries retain their former inline users
  through ordinary module exports.

IRQ resend and spurious debug state
  Status: ``migrated``.

  Evidence: :doc:`native-wave5-irq-resend-spurious-state`.

  Rust directly defines ``irq_inject_interrupt()`` and
  ``noirqdebug_setup()`` when
  ``CONFIG_RUST_IRQ_RESEND_SPURIOUS_STATE`` is enabled. Rust owns
  hardware-first injection ordering, descriptor and bus lock release, NMI and
  activation admission, resend invocation, noirqdebug state updates, and the
  boot-option diagnostic order. C retains descriptor lookup, shared locks,
  irqchip calls, resend and tasklet primitives, parameter storage,
  diagnostics, and the complete fallbacks. The injection entry retains its
  GPL-only export. The noirqdebug entry remains unexported.

IRQ event dispatch
  Status: ``migrated``.

  Evidence: :doc:`native-irq-event`.

  Rust directly defines the four internal per-CPU dispatch, descriptor
  lifecycle, and threaded-wake entry points. Rust owns action traversal,
  handler result aggregation, exact wake-result matching, duplicate wake
  suppression, oneshot and active-count updates, and pending/in-progress
  transitions. C retains descriptor and action layouts, handler invocation
  with tracing and duration diagnostics, lock and interrupt transitions,
  thread flags, scheduler wakeup, and randomness. All four entries remain
  unexported. C fallback configurations retain the complete implementations.

IRQ resend state machine
  Status: ``migrated``.

  Evidence: :doc:`native-irq-resend`.

  Rust directly defines the four internal check, clear, initialization, and
  tasklet-drain entry points. Rust owns level, replay, and pending decisions,
  hardware retrigger fallback, nested parent selection, software queue
  insertion, duplicate suppression, tasklet drain order, and replay-state
  transitions. C retains descriptor fields, the raw resend lock, hlist
  operations, tasklet storage and scheduling, irqchip callbacks, IRQ-number
  lookup, and flow-handler invocation. All four entries remain unexported. C
  fallback configurations retain the complete implementations.

IRQ spurious detection
  Status: ``migrated``.

  Evidence: :doc:`native-irq-spurious`.

  Rust directly defines the internal ``note_interrupt()`` entry. Rust owns
  polling exclusions, bad-result classification, deferred threaded
  accounting, unhandled windows, misroute policy, stuck-IRQ thresholds, and
  final state transitions. C retains descriptor fields, jiffies arithmetic,
  diagnostics, full descriptor scans, IRQ disabling, and timer rearming. The
  entry remains unexported. C fallback configurations retain the complete
  implementation.

Kobject lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-kobject`.

  Rust defines seven public ``kobject_*`` symbols for typed initialization,
  reference acquisition, conditional acquisition, removal, rename, move, and
  final-reference dispatch. Rust owns hierarchy transactions, parent and kset
  reference accounting, move-event construction, automatic cleanup, ktype
  release dispatch, name release, and debug delayed release. C retains the
  shared layout, bitfield accessors, diagnostics, sysfs and kset primitive
  operations, allocation and uevent helpers, ordinary export metadata, and
  debug delayed-work setup. The variadic add, init-and-add, and set-name
  interfaces remain C ABI boundaries.

  Test: Nine normal QEMU configurations plus the native debug delayed-release
  configuration passed 13 of 13 focused cases. Native, fallback, and C-only
  each ran at one and four virtual CPUs. The adjacent object and list suites
  passed 96 cases. Native, fallback, and C-only module builds and export
  checks passed.

Kset lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-kset`.

  Rust defines the five public initialization, registration, unregistration,
  lookup, and dynamic creation entry points. Rust owns validation,
  initialization and registration order, rollback, dynamic creation, locked
  lookup, name comparison, reference acquisition, and unregistration order.
  C retains the shared layout, embedded kobject hierarchy, list and spinlock
  initialization, internal kobject registration, sysfs and uevent delivery,
  name and allocation helpers, the static kset type, release callback, and
  original export metadata. C fallback and C-only configurations retain the
  complete implementation.

  Test: All nine QEMU runs passed 9 of 9 focused cases. Native, fallback, and
  C-only each ran at one and four virtual CPUs. Four workers completed 8000
  concurrent lookup and reference cycles. The adjacent object and list suites
  passed 92 cases.

Class lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-class`.

  Rust defines the four public ``class_register()``, ``class_unregister()``,
  ``class_create()``, and ``class_destroy()`` GPL symbols. Rust owns namespace
  validation, private-object allocation and initialization order,
  registration rollback, embedded class and glue kset initialization, dynamic
  creation, null and error-pointer handling, and unregistration order. C
  retains the shared class and subsystem layouts, class lookup and reference
  accounting, sysfs, klist and lock primitives, static class kset and kobject
  types, diagnostics, final release callback, and original export metadata.
  C fallback and C-only configurations retain the complete implementation.

  Test: Nine QEMU configurations passed 4 of 4 focused cases. Native,
  fallback, and C-only each ran at one and four virtual CPUs. KASAN fallback,
  native lockdep, and native PREEMPT_RT runs used four virtual CPUs.
  Device-model smoke tests passed 51 cases. The adjacent object and list
  suites passed 96 cases.

Bus lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-bus`.

  Rust defines the two public ``bus_register()`` and ``bus_unregister()``
  GPL symbols. Rust owns zeroed private-object allocation, notifier, lock,
  mutex, and klist initialization order, main and child kset registration,
  uevent and probe attributes, bus group creation, reverse-order rollback,
  and unregistration order. C retains the shared bus and subsystem layouts,
  bus lookup and reference accounting, static bus kset and kobject types,
  sysfs attribute mappings, device reference callbacks, diagnostics, and the
  final release callback. C fallback and C-only configurations retain the
  complete implementation.

  Test: Nine QEMU configurations passed 3 of 3 focused cases. Native,
  fallback, and C-only each ran at one and four virtual CPUs. KASAN fallback,
  native lockdep, and native PREEMPT_RT runs used four virtual CPUs.
  Device-model smoke tests passed 17 cases in each of the native, fallback,
  and C-only runs. The adjacent object and list suites passed 96 cases.

Driver lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-driver`.

  Rust defines the two public ``driver_register()`` and
  ``driver_unregister()`` GPL symbols and owns the internal bus add and
  remove state machines. Rust owns validation, duplicate-name rejection,
  private-object allocation, driver klist and kobject initialization, bus
  list insertion, automatic attachment, module links, driver and bus sysfs
  groups, uevent and bind attributes, failure rollback, reference
  accounting, and unregistration order. C retains the shared driver, bus,
  and private layouts, static driver kobject type and sysfs operations,
  lookup and reference helpers, attach and detach primitives, module-link
  implementation, diagnostics, final release callback, and original export
  metadata. C fallback and C-only configurations retain the complete
  implementation.

  Test: Nine QEMU configurations passed 5 of 5 focused cases. Native,
  fallback, and C-only each ran at one and four virtual CPUs. KASAN fallback,
  native lockdep, and native PREEMPT_RT runs used four virtual CPUs. The
  native device-model regression passed 17 cases. The adjacent object and
  list suites passed 96 cases.

Device lifecycle
  Status: ``migrated``.

  Evidence: :doc:`native-device`.

  Rust defines the five public ``device_initialize()``, ``device_add()``,
  ``device_register()``, ``device_del()``, and ``device_unregister()`` GPL
  symbols. Rust owns private-object allocation, naming, parent-reference
  acquisition, kobject registration, class and bus attachment, PM entry,
  probe activation, reverse rollback, and removal ordering. C retains the
  shared device and private layouts, parent and sysfs helpers, class and bus
  primitives, PM and devtmpfs operations, device links, diagnostics, release
  callback, and original export metadata. C fallback and C-only
  configurations retain the complete implementation.

  Test: Nine QEMU configurations passed 7 of 7 focused cases. Native,
  fallback, and C-only each ran at one and four virtual CPUs. KASAN fallback,
  native lockdep, and native PREEMPT_RT runs used four virtual CPUs. The
  adjacent device-model, class, bus, driver, object, and list suites passed
  118 cases.

Interval tree operations
  Status: ``migrated``.

  Evidence: :doc:`native-interval-tree`.

  Rust defines the eight public GPL symbols for insertion, removal, subtree
  search, overlap iteration, and span iteration. The native C object retains
  only the intrusive link and cached augmented erase helpers. C fallback
  configurations retain the complete interval tree algorithms.

Red-black tree operations
  Status: ``migrated``.

  Evidence: :doc:`native-rbtree`.

  Rust defines the eleven public GPL and non-GPL symbols for insertion,
  removal, augmented callbacks, traversal, replacement, and linked-tree
  maintenance. The native C object retains only non-GPL export metadata and
  uses one internal Rust augmented erase bridge. C fallback configurations
  retain the complete algorithms.

Priority lists
  Status: ``migrated``.

  Evidence: :doc:`native-plist`.

  Rust directly defines ``plist_add()``, ``plist_del()``, and
  ``plist_requeue()``. It owns priority placement, equal-priority FIFO
  ordering, bucket promotion, requeue decisions, and the validation sequence.
  C retains intrusive layouts, raw list primitives, and diagnostic helpers.
  The functions remain unexported.

List sort
  Status: ``migrated``.

  Evidence: :doc:`native-list-sort`.

  Rust directly defines ``list_sort()``. It owns stable bottom-up merging,
  pending-list state, comparator invocation, and restoration of the circular
  doubly-linked list. The native C object retains only the non-GPL export
  metadata. C fallback configurations retain the complete algorithm.

List LRU
  Status: ``migrated``.

  Evidence: :doc:`native-list-lru`.

  Rust directly defines the fourteen node-local add, delete, isolate, count,
  and walk entry points. Nine functions retain GPL exports, three public
  helpers remain unexported, and two caller-locked helpers are internal. Rust
  owns item presence, list placement, slice and node count transitions,
  shrinker notification, scan budgets, retry and stop handling, and isolate
  accounting. The native C object retains lock accessors, initialization,
  destruction, memory-cgroup slice allocation, and reparenting. C fallback
  configurations retain the complete algorithms.

Generic bit searches
  Status: ``migrated``.

  Evidence: :doc:`native-find-bit`.

  Rust directly defines the sixteen public out-of-line searches and owns word
  traversal, range masks, partial-word filtering, population counts, nth-bit
  selection, clump extraction, and random-bit resolution. The native C object
  retains ordinary non-GPL export metadata. C also retains the shared bitmap
  storage layout and the random-number primitive. C fallback configurations
  retain the complete algorithms.

Generic bitmap operations
  Status: ``migrated``.

  Evidence: :doc:`native-bitmap-ops`.

  Rust directly defines the 31 public out-of-line bitmap operations and owns
  logical operations, shifts, population counts, range updates, mapping,
  scatter and gather selection, and array-layout conversion. Twenty-nine
  functions retain ordinary non-GPL exports, and ``bitmap_onto()`` and
  ``bitmap_fold()`` remain unexported. The native C object retains only export
  metadata. C also retains allocation, parsing, formatting, user-copy paths,
  storage operations, and constant-foldable inline accessors. C fallback
  configurations retain the complete algorithms. All nine bitmap KUnit runs
  passed, and native symbol inspection showed all 31 Rust-defined entries.

Maple Tree loads
  Status: ``migrated``.

  Evidence: :doc:`native-maple-tree-load`.

  Rust directly defines ``mtree_load()`` and owns root selection, pivot
  descent, dead-node restart, and the RCU lookup lifetime. C retains node
  encoding and layout, protected slot access, lockdep diagnostics, tracepoint
  emission, and ordinary export metadata. C fallback configurations retain
  the complete load traversal. All 16 load KUnit runs and complete Maple Tree
  self-tests passed.

Maple Tree stateful walks
  Status: ``migrated``.

  Evidence: :doc:`native-maple-tree-walk`.

  Rust directly defines ``mas_walk()`` and owns state normalization, pivot
  descent, range metadata transitions, dead-node restart, and single-entry
  results. C retains node encoding and layout, protected slot access,
  traversal metadata, and lockdep helpers. C fallback configurations retain
  the complete stateful walk. All 16 walk KUnit runs and complete Maple Tree
  self-tests passed.

Generic radix trees
  Status: ``migrated``.

  Evidence: :doc:`native-genradix`.

  Rust directly defines the six public non-GPL entry points for sparse
  lookup, allocation, forward and reverse iteration, preallocation, and
  release. It owns root growth, tagged-root publication retries, traversal,
  iterator advancement, and recursive release. The native C object retains
  only export metadata. C also retains node allocation, tagged-root and node
  layouts, atomic root and child publication, root exchange, and the inline
  type-aware API. C fallback configurations retain the complete algorithms.

B+Tree operations
  Status: ``migrated``.

  Evidence: :doc:`native-btree-entry`.

  Rust directly defines the nine public GPL entry points for lookup, update,
  last-entry selection, predecessor traversal, insertion, removal, merge,
  and visitor traversal. Rust owns every traversal, update, structural,
  merge, callback, and reclamation decision. The native C object retains node
  and geometry layouts, typed visitor callback adapters, mempool allocation
  and release, lifecycle initialization, and geometry objects. C fallback
  configurations retain the complete algorithms.

Kernel FIFO operations
  Status: ``migrated``.

  Evidence: :doc:`native-kfifo`.

  Rust directly defines the twenty public out-of-line FIFO entry points and
  owns ring copying, wrap-around, record framing, user-copy accounting, DMA
  segment preparation, and index commitment. The native C object retains
  allocation, initialization, user-access and barrier helpers, scatterlist
  mutation, and ordinary non-GPL export metadata. C fallback configurations
  retain the complete algorithms.

Timer queue operations
  Status: ``migrated``.

  Evidence: :doc:`timerqueue`.

  Rust directly defines the four public GPL insertion, deletion, successor,
  and linked-tree insertion entry points. Rust owns ordered search, intrusive
  node linking, cached-leftmost maintenance, deletion, successor lookup, and
  linked-chain insertion. C retains the intrusive timer queue layout, inline
  accessors, red-black tree primitives, and the complete fallback.

Timer wheel core, state, and CPU migration
  Status: ``migrated``.

  Evidence: :doc:`native-timer-wheel`,
  :doc:`native-wave5-timer-wheel-state-hotplug`.

  Rust directly defines nineteen production entries. They cover wheel
  insertion, update, cancellation, expiry, CPU migration, pending state,
  stack timer debug lifetime, and jiffy rounding. The ten core entries are
  ``__mod_timer()``, ``add_timer_on()``, ``__timer_delete()``,
  ``timer_shutdown()``,
  ``__try_to_del_timer_sync()``, ``__timer_delete_sync()``,
  ``timer_shutdown_sync()``, ``__run_timer_base()``,
  ``timers_prepare_cpu()``, and ``timers_dead_cpu()``. Rust owns wheel level
  and bucket selection, update shortcuts, timer-base migration, pending
  removal, synchronous cancellation retry, next-expiry recalculation,
  expired-bucket collection, timer callback ordering, CPU reset, CPU-offline
  migration, pending observation, stack timer debug lifetime order, and
  jiffy rounding policy.

  C retains timer and private base layouts, raw base and expiry locks,
  interrupt state, the pending-link read, common stack timer initialization,
  hlist and bitmap operations, debug objects, tracepoints, jiffies and CPU
  primitives, dynamic-tick wakeup, callback invocation, timer migration
  hierarchy, next-interrupt integration, public regular-export wrappers, and
  the complete C fallback.

  Test: Native PREEMPT_RT, lockdep, and KASAN runs passed 8 of 8 four-vCPU
  cases and 6 one-vCPU cases with 2 topology skips. The C fallback and C-only
  runs passed 6 four-vCPU cases with 2 plan-helper skips and 4 one-vCPU cases
  with 4 skips. The eight focused cases cover wheel index selection,
  same-bucket updates, cancellation and shutdown, real expiry, repeated
  rearm, remote insertion, four concurrent modifiers, stack timer state,
  rounding, and an actual CPU offline/online migration. Native adjacent
  ``timerqueue`` passed 4 of 4 cases, ``itimer`` passed 6 of 6 cases, and
  ``hrtimer_core`` passed 25 of 25 cases.

  Native ``rust/kernel.o`` defines all nineteen production entries. Native
  ``kernel/time/timer.o`` defines none of those entries and keeps only the
  original wrappers and export records. The final image has one definition
  of each. ``timer_pending`` uses an ordinary export. The six rounding
  entries, both stack timer entries, ``add_timer_on``, ``timer_shutdown``,
  and ``timer_shutdown_sync`` use GPL exports. The five internal entries have
  no module export. The C fallback and C-only objects retain the original
  definitions and none of the Rust plan helpers.

  Risk: A wrong wheel level can expire a timer early. A missed pending bit
  can lose a bucket. A wrong base clock can delay all timers on a CPU. A
  wrong lock transfer can corrupt base ownership. A wrong CPU-offline scan
  can lose a future timer. A wrong rounding result can expire a timer early
  or suppress a valid timeout. A wrong stack debug order can leave stale
  debug-object state.

Folio dirty and writeback state
  Status: ``migrated``.

  Evidence: :doc:`native-folio-writeback`.

  Rust directly defines dirty core entries, the internal tagged dirty
  publication entry, dirty cancellation and clear-for-I/O cores, writeback
  start and internal completion entries, and the GPL
  ``folio_end_writeback_no_dropbehind()`` entry. Rust owns mapping and
  no-mapping dirty branches, reclaim clearing, dirty tag publication,
  cancellation accounting branches, clear-for-I/O sequencing, redirty
  handling, writeback tag transitions, waiters detection, reclaim completion
  ordering, and waiter wakeup decisions.

  C retains folio, address-space, inode, and writeback-control layouts,
  folio flags, xarray locks and tags, filesystem dirty callbacks, inode and
  BDI accounting, memory-cgroup tracking, tracepoints, architecture
  accessibility, reclaim rotation, wakeup primitives, dropbehind cleanup,
  public regular-export wrappers, and the complete C fallback.

  Test: Native PREEMPT_RT, lockdep, KASAN, C fallback, and C-only runs each
  passed 9 of 9 cases on SMP4 and SMP1. The cases cover dirty and cancellation
  state, truncation-race failure injection, tagged page-cache mapping paths,
  the unmapped dirty fallback, redirty accounting, 64 start-completion
  cycles, public completion, a real writeback waiter, and four concurrent
  dirty writers. Adjacent
  ``filemap_page_cache`` and ``page_folio_release`` each passed 14 of 14 cases
  on both CPU counts.

  Risk: A missed dirty tag can hide modified data. Wrong cancellation
  accounting can corrupt dirty-page accounting. A wrong writeback tag
  transition can strand synchronization. A missed waiter wakeup can hang a
  completion caller.

Filemap readahead policy
  Status: ``migrated``.

  Evidence: :doc:`native-filemap-readahead`.

  Rust directly defines the forced-read, synchronous, and asynchronous
  readahead cores. Rust owns initial and growing window sizing,
  sequential-access detection, contiguous-history recovery, randomly forced
  reads, congestion handling, asynchronous window advancement, stale-state
  recovery, folio-order alignment, end-of-file behavior, and retry selection.

  C retains readahead-control, file-ra-state, address-space, file, folio, and
  inode layouts, page-cache allocation and insertion, folio order selection,
  filesystem callbacks, invalidate locks, memory-allocation scopes,
  tracepoints, page reads, BDI I/O sizing, block-cgroup congestion, folio
  flags, and the three public wrappers. The two GPL readahead exports and the
  internal forced-read entry remain in C. C fallback and C-only
  configurations retain the complete policy.

  Test: Native PREEMPT_RT, lockdep, KASAN, C fallback, and C-only runs each
  passed 8 of 8 cases on SMP4 and SMP1. The cases cover initial sizing,
  asynchronous advancement, read failure and retry, end of file, writeback
  suppression, interleaved reads, forced random mode, and four concurrent
  workers. The full native KUnit run passed 155 cases with one skip. Adjacent
  ``filemap_page_cache`` passed 14 of 14 cases and ``folio_writeback`` passed
  9 of 9 cases on both CPU counts.

  Risk: A wrong initial window can amplify random reads. A wrong sequential
  history or asynchronous alignment can skip or duplicate a window. A missed
  writeback check can reuse the shared readahead and reclaim folio bit.

Writeback dirty-inode selection
  Status: ``migrated``.

  Evidence: :doc:`native-writeback-flusher`.

  Rust directly defines ``rust_wb_queue_io_core()``. Rust owns parked-I/O
  queue promotion, expired dirty-inode selection, oldest-first traversal,
  dirty-time expiration choices, synchronization queue marking, superblock
  grouping, dirty-I/O population updates, and queue tracing.

  C retains writeback and inode layouts, intrusive lists, writeback and inode
  locks, timestamp comparison, inode state bits, superblock classification,
  dirty-I/O accounting, work construction and execution, page and inode
  writeback, plugging, scheduling, tracepoints, and the static ``queue_io()``
  wrapper. C fallback and C-only configurations retain the complete selector.

  Test: Native PREEMPT_RT, lockdep, KASAN, C fallback, and C-only runs each
  pass 7 of 7 cases on SMP4 and SMP1. The cases cover expiration boundaries,
  queue order, parked I/O, multi-superblock grouping, periodic and explicit
  dirty-time cutoffs, future-timestamp failure, state accounting, and four
  concurrent writeback objects.

  Risk: A wrong boundary can starve old data or write new data early. A wrong
  list direction can invert ordering. A missed queue state can race redirty
  paths or hide pending I/O.

High-resolution timer state machine and public entries
  Status: ``migrated``.

  Evidence: :doc:`hrtimer`,
  :doc:`native-wave5-hrtimer-clockevent-state`.

  Rust directly defines thirteen GPL entry points for setup, callback update,
  active and remaining queries, clock sampling, startup, sleeper lifecycle,
  cancellation, and forwarding. It also directly defines nine ordinary
  exports for setting, adding, and reading timer expiries, calculating
  remaining time, and querying the lockless queued state. Rust defines the
  unexported next-event, interrupt, queue-run, and deferred-rearm entries.
  With debug objects Rust defines ``destroy_hrtimer_on_stack()``, and on
  PREEMPT_RT it defines ``hrtimer_cancel_wait_running()``. Rust owns every
  expiry-field transition, startup, enqueue, expiry, interrupt, rearm,
  migration, cancellation, forwarding, and sleeper decision. The native C
  object does not define these entry points. C retains the shared timer
  layouts, safe ktime addition, raw locks, debug objects, tracepoints, time
  sampling, opaque clock event fields, task state, callback invocation,
  ``READ_ONCE()`` access, and timekeeping bridges. C fallback configurations
  retain the complete implementation.

  Test: Native, C fallback, KASAN, and lockdep runs each pass 26 of 26 cases
  on SMP4 and SMP1. C-only passes 6 of 6 configured cases. Native SMP4
  adjacent suites pass ``timer_wheel`` at 8 of 8, ``timerqueue`` at 4 of 4,
  and ``itimer`` at 6 of 6. Native, KASAN, and lockdep emit nine ordinary
  export records consumed by proprietary and GPL external modules.

Interval timer state machine and entry points
  Status: ``migrated``.

  Evidence: :doc:`itimer`,
  :doc:`native-wave5-posix-itimer-state`.

  Rust directly defines ``itimer_get()``, ``itimer_set()``,
  ``posixtimer_rearm_itimer()``, ``alarm_setitimer()``, ``it_real_fn()``, and
  ``clear_itimer()``. Rust owns interval validation, real and CPU timer
  replacement, cancellation retry, remaining-time normalization, period
  updates, periodic rearm selection, alarm rounding, callback container
  lookup, thread-group PID selection, expiry dispatch ordering, and all-timer
  teardown. The native C object compiles out its complete implementations.
  C retains user copies, the signal lock, hrtimer operations, CPU-time
  sampling, tracepoint machinery, and signal delivery. C fallback and C-only
  configurations retain the complete C state machine. Native, fallback,
  C-only, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 at 8 of 8
  cases.

CPU-priority scheduler state machine and entry points
  Status: ``migrated``.

  Evidence: :doc:`cpupri`.

  Rust directly defines ``cpupri_find()``, ``cpupri_find_fitness()``, and
  ``cpupri_set()``. Rust owns scheduler priority conversion, vector search,
  affinity and active-CPU filtering, capacity fitness selection,
  priority-first fallback, and ordered transitions between vectors. C retains
  the shared layout, cpumask storage and primitives, atomics and barriers,
  run-queue locking, initialization, cleanup, and invalid-priority
  diagnostics. C fallback and C-only configurations retain the complete C
  state machine. Twelve native, fallback, C-only, KASAN, lockdep, PREEMPT_RT,
  and off-stack cpumask boots passed all applicable cases, including three
  consecutive native four-vCPU runs.

Scheduler wake and blocking entry points
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``task_state_match()``, ``ttwu_state_match()``,
  ``ttwu_runnable()``, ``ttwu_do_activate()``, ``block_task()``, and
  ``wakeup_preempt()``. Rust owns state matching, saved-state publication, the
  queued-wake state machine, the wake activation state machine, blocking
  dequeue policy, and wakeup-preemption ordering. Each C fallback is compiled
  only when the corresponding Rust option is disabled.

  Lock ownership is part of the migrated contract. Rust acquires and releases
  ``p->pi_lock`` in ``task_state_match()``. The caller holds that lock across
  ``ttwu_state_match()``. Rust acquires and releases the task runqueue lock in
  ``ttwu_runnable()``. The caller holds the runqueue lock across
  ``ttwu_do_activate()``, ``block_task()``, and ``wakeup_preempt()``.

  C retains the task and runqueue layouts, raw pi-lock and task-runqueue lock
  primitives, scheduling-class callback implementations, queue and proxy
  operations, reschedule delivery, wakeup tracing, delay accounting, and lock
  pin and repin helpers. C also owns ``RQ_FLAGS_SIZE`` because bindgen exposes
  ``struct rq_flags`` as an opaque zero-length type. Rust allocates
  ``usize``-aligned storage rounded up from the C size before the lock helpers
  write that structure.

  Test: Native four-vCPU runs passed all 37 scheduler cases. Native one-vCPU
  runs passed 35 cases and skipped 2 cases that require multiple CPUs. The
  all-options-disabled fallback passed 21 of 21 four-vCPU cases, 19 of 21
  one-vCPU cases with 2 skips, and 25 of 25 hrtimer cases. C-only passed 3 of
  3 four-vCPU cases, 2 of 3 one-vCPU cases with 1 skip, and 5 of 5 applicable
  hrtimer cases. KASAN, lockdep, and PREEMPT_RT each passed 37 of 37
  four-vCPU cases, 35 of 37 one-vCPU cases with 2 skips, and 25 of 25 hrtimer
  cases. No run reported a ``BUG``, warning, KASAN report, lock dependency
  diagnosis, Oops, panic, or atomic-scheduling violation.

  Native ``rust/kernel.o`` defines all six entries covered by that unit, and
  native ``kernel/sched/core.o`` has only undefined references to them. The
  KASAN, lockdep, and PREEMPT_RT objects have the same ownership. Each entry
  has one strong definition in the linked native image and no
  ``Module.symvers`` entry. Fallback and C-only Rust objects define none of
  the six entries, and their C fallback bodies are selected at compile time.

  Risk: A wrong lock owner, a mismatched unpin and repin context, or an
  undersized ``struct rq_flags`` object can corrupt scheduler state. Such a
  defect can also trigger a KASAN report, lockdep cycle, or PREEMPT_RT
  sleep-in-atomic failure. The current exit condition is one production
  definition per entry in every configuration class and a clean pass of the
  native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT matrices.

Scheduler task wakeup entry
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``try_to_wake_up()``. Rust owns the preemption-disabled
  lifetime, current-task fast path, task pi-lock path, state-match retry
  decision, runnable-wake short circuit, waking-state publication, on-CPU
  wait and wake-list decision, task CPU selection, migration and I/O wait
  policy, wake-CPU repair, final queue decision, success accounting, and lock
  release order. C retains the task and runqueue layouts, raw pi-lock and
  preemption primitives, memory barriers and conditional load, wake-list and
  runqueue queue mechanics, scheduling-class selection implementations, task
  CPU migration primitive, I/O and PSI accounting primitives, tracepoints,
  scheduler statistics, and the fallback definition.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT
  configurations passed the complete SMP1, SMP4, and hrtimer matrix. Native
  SMP4 passed 37 of 37 cases in three consecutive runs. Native SMP1 passed 35
  cases and skipped 2 cases that require multiple CPUs. Native hrtimer passed
  25 of 25 cases. The fallback configuration disabled only the new entry and
  passed the same cases with the other Rust scheduler paths enabled. C-only
  passed 3 cases at SMP4, 2 cases with 1 skip at SMP1, and 25 hrtimer cases.
  KASAN, lockdep, and PREEMPT_RT each passed 37 cases at SMP4, 35 cases with 2
  skips at SMP1, and 25 hrtimer cases. No run reported a ``BUG``, warning,
  KASAN report, lock dependency diagnosis, Oops, unexpected panic, or
  atomic-scheduling violation. The only panic was the expected
  missing-root-filesystem panic.

  Native ``rust/kernel.o`` defines ``try_to_wake_up()`` while native
  ``kernel/sched/core.o`` has only an undefined reference. The fallback
  ``kernel/sched/core.o`` defines the entry and the Rust object does not. The
  C-only objects contain no Rust scheduler entry definitions. Each linked
  image has one strong definition, and the entry has no export metadata. The
  no-KUnit production configuration built with Clippy and booted to the
  expected missing-root-filesystem panic without another diagnostic.

Scheduler reschedule request entries
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``resched_curr()``, ``resched_curr_lazy()``, and
  ``resched_cpu()``. Rust owns idle-task lazy-request promotion, duplicate
  request suppression, local or remote delivery ordering, per-CPU
  online-or-current eligibility, runqueue lock and interrupt-state ordering,
  and conditional current-task rescheduling. C retains CPU-to-runqueue
  mapping, raw runqueue lock primitives, CPU state queries, the
  lazy-preemption mode query, tracepoints, thread flags, preemption count,
  IPI delivery, and idle wake tracing.

  Test: Fourteen native, current-task-only, per-CPU-only, fallback, C-only,
  KASAN, lockdep, and PREEMPT_RT scheduler boots passed all applicable cases.
  Three consecutive native four-vCPU runs passed all 37 cases. Native and
  fallback hrtimer regressions passed all 25 cases.

Scheduler task CPU selection entry
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``select_task_rq()``. Rust owns the affinity-count and
  migration-state routing decision, scheduling-class callback dispatch,
  selected-CPU wake-flag publication, CPU eligibility check, fallback
  decision, and returned CPU. C retains the task and CPU locking contract,
  cpumask selection, CPU eligibility and current-CPU queries, fallback
  placement, scheduling-class callback implementations, and the lockdep
  assertion helper.

  Test: Twelve native, task-selection-only, fallback, C-only, KASAN, lockdep,
  and PREEMPT_RT scheduler boots passed all applicable cases. Three
  consecutive native four-vCPU runs passed all 37 cases. Native and fallback
  hrtimer regressions passed all 25 cases.

Scheduler idle CPU wakeup entry
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``wake_up_if_idle()``. Rust owns CPU-to-runqueue
  lookup, the RCU read-lock lifetime, first idle check, conditional runqueue
  lock, locked recheck, conditional rescheduling, and lock release order. C
  retains the RCU read primitive, RCU current-task dereference, runqueue lock
  pin and unpin, interrupt-state save and restore, lockdep assertion, and
  reschedule delivery.

  Test: Twelve native, idle-wakeup-only, fallback, C-only, lockdep, and
  PREEMPT_RT scheduler boots passed all applicable cases. Two KASAN boots
  passed all 37 cases. Three consecutive native four-vCPU runs passed all 37
  cases. Native and fallback hrtimer regressions passed all 25 cases.

Scheduler runqueue operation entries
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``enqueue_task()`` and ``dequeue_task()``. Rust owns
  the runqueue clock-update condition, utilization-clamp order,
  scheduling-class callback dispatch, pressure and scheduler-statistics
  conditions, core-scheduling order, and dequeue result. C retains the
  runqueue lock, the runqueue-held lockdep assertion, scheduling-class queue
  implementations, accounting and core-scheduling primitives, and the
  fallback definitions used when the Rust option is disabled.

  Test: Native, runqueue-operations-only, C fallback, C-only, KASAN, lockdep,
  and PREEMPT_RT scheduler boots passed all applicable cases. Three
  consecutive native four-vCPU runs passed all 37 cases. The
  runqueue-operations-only, C fallback, and C-only configurations passed 5,
  35, and 3 applicable cases. KASAN, lockdep, and PREEMPT_RT each passed all
  37 cases. Native and fallback hrtimer regressions passed all 25 cases.

Scheduler class transition entries
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``put_prev_task()``, ``set_next_task()``, and
  ``put_prev_set_next_task()``. Rust owns the donor check, deferred
  scheduling-server transfer, same-task short circuit, callback lookup, and
  callback order. C retains the runqueue lock, the runqueue donor mismatch
  warning, scheduling-class callback implementations, and the fallback
  definitions used when the Rust option is disabled.

  Test: Native, class-transition-only, fallback, C-only, KASAN, lockdep, and
  PREEMPT_RT four-vCPU scheduler boots passed all applicable cases. Three
  consecutive native runs passed all 37 cases. The class-transition-only,
  fallback, C-only, and class-transition-only lockdep configurations passed 4,
  36, 3, and 4 cases. KASAN, lockdep, and PREEMPT_RT each passed all 37 cases.
  Real scheduler traffic entered all three direct entries. Native and fallback
  hrtimer regressions passed all 25 cases.

Scheduler previous-task balance entry
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``prev_balance()``. Rust owns the active
  scheduling-class traversal, balance callback lookup and ordering, sched_ext
  skip decision, callback invocation, and stop decision. The Rust next-task
  path calls the same balance state machine directly. C retains the runqueue
  lock, scheduling-class balance callback implementations, class anchors,
  class size, sched_ext static-key query, and the fallback definition.

  Test: The native four-vCPU scheduler suite passed 37 cases in three
  consecutive runs. The C balance fallback, previous-balance-only, and C-only
  configurations passed 36, 5, and 3 applicable cases. KASAN, lockdep, and
  PREEMPT_RT passed all 37 cases, and a previous-balance-only lockdep run
  passed all 5 cases. Native and fallback hrtimer regressions passed all 25
  cases. The production symbol table defines ``prev_balance`` in Rust, omits
  the old adapter and its exports, and has no unresolved reference.

Scheduler fair task pick entry
  Status: ``migrated``.

  Evidence: :doc:`native-sched-fair-pick`.

  Rust directly defines ``pick_task_fair()``. The native C object compiles out
  the original implementation. Rust owns the empty fair-runqueue decision,
  current-entity update condition, entity-pick retry, core-scheduling short
  circuit, new-idle result interpretation, retry-sentinel propagation, and
  selected-task return. C retains fair-runqueue field access, EEVDF entity
  selection, current-clock updates, new-idle balancing, task conversion, the
  retry sentinel, runqueue locking, and the fallback definition.

  Test: The full Native scheduler configuration passed 44 four-vCPU cases and
  42 one-vCPU cases with 2 skips. The fair-pick C fallback passed 42 and 40
  cases with 2 one-vCPU skips. C-only passed 5 and 4 cases with 1 one-vCPU
  skip. PREEMPT_RT, DEBUG_VFS with PREEMPT_RT, and DEBUG_VM with PREEMPT_RT
  each passed 7 four-vCPU cases and 6 one-vCPU cases with 1 skip. The focused
  cases cover every empty-queue result, entity retry, and four runnable
  threads bound to one CPU. ``hrtimer_core`` passed all 25 cases at SMP1 and
  SMP4. CPU priority passed all 6 SMP4 cases and 3 SMP1 cases with 3
  topology skips.

  Native ``rust/kernel.o`` defines ``pick_task_fair``. Native
  ``kernel/sched/fair.o`` has only the narrow helper definitions and an
  undefined reference to the Rust entry. The final ``vmlinux`` has one
  definition, and ``pick_task_fair`` has no ``Module.symvers`` or automatic
  export entry. The C fallback object defines the entry while the Rust object
  does not. C-only retains the C definition.

  Risk: A wrong queue, entity, or balancing result can return no runnable task,
  select the wrong task, or corrupt EEVDF accounting. The current exit
  condition is one correct production entry, complete state-machine and
  concurrent coverage, and clean symbol ownership in every configuration.

Scheduler load-balance control
  Status: ``migrated``.

  Evidence: :doc:`native-sched-load-balance`.

  Rust directly defines ``sched_balance_domains()`` and
  ``sched_balance_newidle()``. Rust owns periodic scheduling-domain traversal,
  balance deadlines, new-idle cost decay, root-domain and average-idle
  admission, randomized domain admission, runqueue lock unpin and repin
  ordering, per-domain timing, final pull interpretation, next-deadline
  advance, idle-stamp completion, and NOHZ selection. C retains scheduling
  domain and runqueue layout, task search and migration, topology iteration,
  runqueue locks, RCU and time primitives, clocks, statistics, randomness,
  blocked-average updates, and the complete fallback definitions.

  Test: Native lockdep and KASAN runs passed 47 of 48 four-vCPU cases with one
  topology skip. Each run passed 44 one-vCPU cases with four topology skips.
  PREEMPT_RT repeated those results. The C fallback passed 45 and 43 applicable
  cases, and C-only passed 43 and 41 applicable cases. DEBUG_VM and DEBUG_VFS
  PREEMPT_RT builds passed all 9 applicable four-vCPU cases and 7 applicable
  one-vCPU cases. The new plan case covers periodic stop, decay, advance, run,
  new-idle entry, throttle, pull-result, and randomized-admission precedence.
  The concurrent case starts two cpu-bound workers on one CPU, widens both
  affinities to an online CPU pair, and requires observed load movement under
  SMP4.

  Native ``rust/kernel.o`` defines both production entries. Native
  ``kernel/sched/fair.o`` defines only the narrow helper ABI and has undefined
  references to both entries. The final kernel has one definition of each.
  Neither entry has module export or automatic Rust export metadata. The C
  fallback object defines the original entries, and the C-only object retains
  both fallbacks.

  Risk: A wrong decay or deadline update delays balancing. A wrong lock
  sequence corrupts runqueue ownership. A wrong new-idle result can strand an
  empty CPU or restart selection without runnable fair work. The current exit
  condition is one definition per entry, complete fallback behavior, focused
  state-machine coverage, real SMP load movement, and clean symbol ownership.

Scheduler task migration and affinity fallback
  Status: ``migrated``.

  Evidence: :doc:`native-sched-task-migration`.

  Rust directly defines ``select_fallback_rq()`` and
  ``migration_cpu_stop()``. Rust owns same-node affinity search, the ordered
  cpuset, possible-CPU, and architecture fallback progression, fallback
  reporting admission, migration request interpretation, migrate-disabled
  handling, pending completion, retry rearm, queue movement versus wake-CPU
  assignment, and completion ordering. C retains task, runqueue, and pending
  request layouts, affinity masks, pi and runqueue locks, IRQ state,
  stop-machine delivery, task movement, CPU topology, scheduling-class
  affinity callbacks, diagnostics, and complete fallback definitions.

  Test: Native lockdep, PREEMPT_RT, and KASAN runs passed 50 of 51 four-vCPU
  cases with one topology skip. Each run passed 45 one-vCPU cases with six
  topology skips. The C fallback passed 28 four-vCPU cases and 26 one-vCPU
  cases with two skips. C-only passed 5 four-vCPU cases and 4 one-vCPU cases
  with one skip. DEBUG_VM and DEBUG_VFS builds with PREEMPT_RT passed 12 of 12
  four-vCPU cases and 8 one-vCPU cases with four topology skips. The focused
  cases cover every fallback stage, migration pending completion,
  migrate-disabled completion, retry rearm, queued and blocked destinations,
  and four simultaneous affinity migrations. The Native hrtimer suite passed
  25 of 25 cases at SMP1 and SMP4. CPU priority passed 6 SMP4 cases and 3 SMP1
  cases with three topology skips.

  Native ``rust/kernel.o`` defines both production entries. Native
  ``kernel/sched/core.o`` has undefined references to both entries. The final
  kernel has one definition of each. Neither entry has module export or
  automatic Rust export metadata. The C fallback and C-only objects retain the
  original definitions.

  Risk: A wrong affinity stage can select a CPU that cannot run the task. A
  wrong pending decision can release an affinity waiter before movement
  completes. A wrong retry can lose the task after it changes runqueues. A
  wrong lock transfer or completion order can corrupt runqueue ownership or
  expose a stack-allocated pending request.

Scheduler core task pick entry
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``pick_task()``. The native C object compiles out the
  original static implementation. Rust owns the deferred-server clear,
  highest-to-lowest active-class traversal, scheduling-class callback lookup
  and invocation, retry-sentinel propagation, selected-task return, and the
  fatal idle-class invariant decision. C retains the scheduling-class callback
  implementations, class anchors and order, generated runqueue field offsets,
  retry sentinel, and the narrow fatal ``BUG()`` helper. C fallback and C-only
  configurations retain the complete C implementation.

  Test: Native, KASAN, lockdep, and PREEMPT_RT four-vCPU SMT runs each passed
  all 39 scheduler cases. Their one-vCPU runs passed 36 cases and skipped 3
  cases that require multiple CPUs or SMT. The C core-pick fallback passed 38
  four-vCPU cases and 35 one-vCPU cases with 3 skips. The C-only configuration
  passed 4 four-vCPU cases and 2 one-vCPU cases with 2 skips. All six
  configurations passed all 25 hrtimer cases. Native, C fallback, and C-only
  also passed all 6 CPU-priority cases. No run reported an unexpected
  scheduler ``BUG``, warning, KASAN report, lock dependency diagnosis, Oops,
  or panic.

  Native ``rust/kernel.o`` defines ``pick_task``. Native
  ``kernel/sched/core.o`` has only an undefined reference to it. Every native
  debug configuration links one strong definition, omits the old adapter
  name, and has no ``Module.symvers`` entry or unresolved scheduler symbol.
  The production build enabled all eighteen scheduler Rust options and passed
  Clippy, Rustdoc, rustfmt, strict checkpatch, and an SMT boot to the expected
  missing-root-filesystem panic.

  Risk: A changed class order, callback ABI, retry sentinel, or exhaustion
  decision can select the wrong task or return an invalid task through the
  scheduler. The current exit condition is one correct production entry,
  complete focused and adjacent test coverage, and clean symbol ownership in
  every configuration class.

Scheduler direct wake entries
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``wake_up_process()``, ``wake_up_state()``, and
  ``default_wake_function()``. Rust owns the normal task-state mask, caller
  state-mask forwarding, default wait-queue callback validation, invalid-flag
  warning selection, private-task extraction, wake invocation, and result
  propagation. C retains the mask and flag values, compile-time checks,
  warning formatting, wait-queue layout, ordinary export metadata, and the
  ``try_to_wake_up()`` implementation or fallback. C fallback configurations
  retain the complete direct wake entries.

  Test: Full Rust, direct-wake fallback, C-only, KASAN, lockdep, and
  PREEMPT_RT configurations passed the focused suite at one and four virtual
  CPUs. Full Rust, KASAN, lockdep, and PREEMPT_RT passed 44 four-vCPU cases
  and 41 one-vCPU cases with 3 skips. Direct-wake fallback passed 43 and 40
  cases with 3 one-vCPU skips. C-only passed 6 and 4 cases with 2 one-vCPU
  skips. The direct cases cover a mismatched caller mask, a matching caller
  mask, the default wait-queue callback, and every accepted and rejected flag
  combination. All six configurations passed all 25 hrtimer cases.
  Full Rust, fallback, C-only, and lockdep passed all 6 CPU-priority cases.
  A separate lockdep configuration combined the Rust direct wake entries with
  the C ``try_to_wake_up()`` fallback and passed all 44 four-vCPU scheduler
  cases, all 25 hrtimer cases, and all 6 CPU-priority cases.
  No run reported an unexpected scheduler ``BUG``, warning, KASAN report,
  lock dependency diagnosis, Oops, or panic.

  Native ``rust/kernel.o`` defines all three entries. Native
  ``kernel/sched/core.o`` has no production definition for them and retains
  undefined references from its export metadata to ``wake_up_process()`` and
  ``default_wake_function()``. ``wake_up_process()`` and
  ``default_wake_function()`` preserve their ordinary exports.
  ``wake_up_state()`` remains unexported. The linked image has one strong
  definition of each entry, no Rust adapter name, and no unresolved symbol.
  ``wake_up_q()`` calls the Rust ``wake_up_process()`` directly in the native
  image and uses the C fallback when the direct wake option is disabled.

  Risk: A wrong normal-state mask, caller-mask forward, callback flag test, or
  warning decision can omit a wake or report an invalid callback. The exit
  condition is one production definition per entry in every configuration
  class, preserved exports, and a clean focused, diagnostic, PREEMPT_RT, and
  adjacent regression matrix.

Scheduler deferred wake queues
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``wake_q_add()``, ``wake_q_add_safe()``, and
  ``wake_up_q()``. Rust owns task-node claiming and deduplication, the
  context-local tail append, task-reference acquisition and transfer, failed
  safe-insertion release, insertion-order traversal, node clearing, wake
  ordering, and final reference release. C retains the wake-head and
  wake-node layouts, tail sentinel, pre-atomic barrier and compare-exchange,
  node-to-task conversion, task reference primitives, and the complete
  fallback implementation. ``wake_up_q()`` calls Rust ``wake_up_process()``
  directly when the direct wake option is enabled.

  Test: Full Rust, direct-wake fallback, C-only, KASAN, lockdep, and
  PREEMPT_RT configurations passed the focused suite at one and four virtual
  CPUs. Full Rust, KASAN, lockdep, and PREEMPT_RT passed 44 four-vCPU cases
  and 41 one-vCPU cases with 3 skips. Direct-wake fallback passed 43 and 40
  cases with 3 one-vCPU skips. C-only passed 6 and 4 cases with 2 one-vCPU
  skips. The lifecycle cases passed queue membership, duplicate insertion,
  reference counts, safe-reference transfer, failed safe insertion, node
  clearing, and wake delivery. All six configurations passed all 25 hrtimer
  cases, and native, fallback, and C-only passed all 6 CPU-priority cases.
  No run reported an unexpected scheduler ``BUG``, warning, KASAN report,
  lock dependency diagnosis, Oops, or panic.

  Native ``rust/kernel.o`` defines all three entries. Native
  ``kernel/sched/core.o`` has no production definition for them. The linked
  image has one strong definition of each entry, no Rust adapter name, no
  export entry, and no unresolved symbol. The production build enabled all
  eighteen scheduler Rust options and passed Clippy, Rustdoc, rustfmt,
  strict checkpatch, focused Sphinx, and an SMT boot to the expected
  missing-root-filesystem panic.

  Risk: A changed claim ordering, duplicate decision, tail append, reference
  transfer, node clear, or wake order can lose a wakeup, leak a task, or wake
  after releasing the task. The exit condition is one production definition
  per entry in every configuration class, preserved reference ownership, and
  a clean focused, diagnostic, PREEMPT_RT, and adjacent regression matrix.

Scheduler task runqueue transition entries
  Status: ``migrated``.

  Evidence: :doc:`sched`.

  Rust directly defines ``activate_task()`` and ``deactivate_task()``. Rust
  owns migrating-state detection, the migrated enqueue flag, queued and
  migrating membership publication, the invalid sleeping-dequeue warning
  decision, and dequeue ordering. C retains the runqueue lock, runqueue-held
  lockdep assertion, KCSAN writer assertion, scheduler queue operations,
  warning delivery, and fallback definitions.

  Test: Native, runqueue-transition-only, C fallback, C-only, KASAN, lockdep,
  and PREEMPT_RT scheduler boots passed all applicable cases. The transition
  table covers migrated enqueue, invalid sleeping dequeue, and the unchanged
  transition. Three native four-vCPU runs passed all 37 cases. The
  transition-only, C fallback, and C-only runs passed 4, 36, and 3 cases. The
  debug and RT runs passed all 37 cases, and a transition-only lockdep run
  passed all 4 cases. Real activation and deactivation traffic exercises both
  direct entries. Native and fallback hrtimer regressions passed all 25 cases.

IDR allocation and iteration entry points
  Status: ``migrated``.

  Evidence: :doc:`native-idr-alloc` and :doc:`native-idr-next`.

  Rust directly defines ``idr_alloc_u32()``, ``idr_alloc()``,
  ``idr_alloc_cyclic()``, ``idr_get_next_ul()``, and ``idr_get_next()``. Rust
  owns range normalization, first-fit and cyclic allocation policy, hole
  reuse, allocation retry and publication ordering, sparse iteration, retry
  recovery, cursor updates, and signed-ID overflow decisions. C retains the
  IDR and XArray layouts, RCU slot access, node allocation and publication,
  free-mark storage, tagged-entry encoding, diagnostics, and original export
  classes. C fallback and C-only configurations retain the complete
  implementations.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs passed
  all seven allocation and six iteration cases at one and four virtual CPUs.
  A lockdep adjacent Maple Tree run passed 56 of 56 cases. The native
  ``rust/kernel.o`` defines all five public symbols and the native
  ``lib/idr.o`` defines none. Every configuration preserves the original GPL
  and non-GPL export classes and has no unresolved IDR symbol.

XArray allocation entry points
  Status: ``migrated``.

  Evidence: :doc:`native-xarray-alloc`.

  Rust directly defines ``__xa_alloc()`` and ``__xa_alloc_cyclic()``. Rust
  owns free-mark search, first-fit and cyclic selection, allocation retries,
  range exhaustion, next-ID advancement, and wrap notification. C retains
  XArray locking and operation preallocation, node and tagged-entry layouts,
  free-mark storage, diagnostics, and the original non-GPL export class. C
  fallback and C-only configurations retain the complete implementations.
  Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT builds at SMP1 and
  SMP4 passed the focused suite and the 158825682-check XArray regression.

Pending signal dequeue
  Status: ``migrated``.

  Evidence: :doc:`signal-dequeue`.

  Rust directly defines ``next_signal()``, ``dequeue_signal()``, and
  ``dequeue_synchronous_signal()``. Rust owns synchronous signal priority,
  local and shared queue selection, signal-number selection,
  stop-dequeued tracking, POSIX timer retry, synchronous queue selection,
  duplicate retention, and pending-bit clearing. C retains the intrusive
  ``sigqueue`` layouts and traversal, ``collect_signal()`` queue collection,
  synchronous queue removal, pending recalculation, POSIX timer operations,
  signal classification, and the signal-handler lock assertion. C fallback
  and C-only configurations retain the complete implementations.

  Test: Native completed three SMP4 and one SMP1 boot with all five signal
  groups passing. Fallback and C-only each passed SMP4 and SMP1. KASAN,
  lockdep, and PREEMPT_RT each passed SMP4 and SMP1. Every boot ran
  ``complete_signal``, ``send_signal``, ``prepare_signal``,
  ``signal_dequeue``, and ``signal_pending_recalc`` without a BUG, warning,
  KASAN report, lockdep complaint, oops, or panic.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/signal.o`` defines none. Fallback and C-only
  ``kernel/signal.o`` files define all three entries. ``dequeue_signal()``
  retains its GPL export, and the other two entries remain unexported. The old
  ``rust_signal_*`` wrapper names are absent, each native symbol has its
  definition in Rust, and the production image has no unresolved symbol.

  Risk: A wrong queue precedence, synchronous priority, timer retry, or
  pending-bit decision can hide, duplicate, or misroute a signal. A missing
  signal lock can corrupt queue and job-control state. The exit condition is
  one production definition per entry in every configuration class and a
  clean pass of the focused, concurrency, KASAN, lockdep, PREEMPT_RT, and
  adjacent signal matrices.

Pending signal recalculation
  Status: ``migrated``.

  Evidence: :doc:`signal-pending-recalc`.

  Rust directly defines ``recalc_sigpending_tsk()``, ``recalc_sigpending()``,
  and ``calculate_sigpending()``. Rust owns job-control pending and freeze
  reasons, local and shared pending-set checks, blocked-set exclusion,
  cgroup-freezer checks, ``TIF_SIGPENDING`` updates, stale-flag clearing,
  current-task restrictions, and the fork lock sequence. C retains the shared
  signal and task layouts, thread-flag primitives, cgroup and freezer
  queries, signal-handler locking, and ordinary export metadata. C fallback
  and C-only configurations retain the complete implementations.

  Test: Native completed three SMP4 and one SMP1 boot with all five signal
  groups passing. Fallback and C-only each passed SMP4 and SMP1. KASAN,
  lockdep, and PREEMPT_RT each passed SMP4 and SMP1. Every boot ran
  ``complete_signal``, ``send_signal``, ``prepare_signal``,
  ``signal_dequeue``, and ``signal_pending_recalc`` without a BUG, warning,
  KASAN report, lockdep complaint, oops, or panic. The recalculation suite
  also executes the production fork lock wrapper.

  Symbol inspection shows that native ``rust/kernel.o`` defines all three
  entries and native ``kernel/signal.o`` defines none. Fallback and C-only
  ``kernel/signal.o`` files define all three entries. ``recalc_sigpending()``
  retains its ordinary export, and the other two entries remain unexported.
  The old wrapper names are absent, and the production image has no
  unresolved symbol.

  Risk: A wrong pending-set comparison, freezer order, lock sequence, or
  current-task rule can lose a wakeup, clear a required flag, or corrupt
  signal state. The exit condition is one production definition per entry in
  every configuration class and a clean pass of the focused, concurrency,
  KASAN, lockdep, PREEMPT_RT, and adjacent signal matrices.

Signal wakeup state
  Status: ``migrated``.

  Evidence: :doc:`signal-wake-state`.

  Rust directly defines ``signal_wake_up_state()``. Rust owns the
  signal-handler lock assertion, pending-flag publication,
  ``TASK_INTERRUPTIBLE`` mask construction, scheduler wakeup attempt, and
  process-kick selection. C retains the shared task and signal-handler
  layouts, thread-flag storage, scheduler wakeup, process kick, lock
  assertion helper, and the fallback implementation.

  Test: Native completed three SMP4 and one SMP1 boot. A mixed configuration
  with C queue insertion and Rust preparation passed SMP4 and SMP1. Fallback
  and C-only each passed SMP4 and SMP1. KASAN, lockdep, and PREEMPT_RT each
  passed SMP4 and SMP1. All seven configurations passed nine signal groups
  and twelve signal cases without a BUG, warning, KASAN report, lockdep
  complaint, oops, or panic.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``signal_wake_up_state()`` and native ``kernel/signal.o`` defines no
  implementation. ``kernel/ptrace.o`` has an undefined reference to the Rust
  entry. The production image contains no ``rust_signal_wake_up_state``
  wrapper. The entry has no export table entry, which preserves its original
  unexported class. The production image has no unresolved symbol.

  Risk: A wrong lock assertion, pending-flag order, wake mask, or kick
  decision can leave a task asleep with a deliverable signal or wake an
  ineligible task. The exit condition is one production definition in every
  configuration class, preserved export metadata, and a clean pass of the
  focused, concurrency, KASAN, lockdep, PREEMPT_RT, and adjacent signal
  matrices.

Signal preparation
  Status: ``migrated``.

  Evidence: :doc:`prepare-signal`.

  Rust directly defines ``prepare_signal()``. Rust owns process-exit
  rejection, kernel-stop and continue transitions, thread-group queue
  cleanup, job-control state updates, ptrace or wake selection, parent
  notification selection, and the final delivery decision. C retains the
  signal-set masks, intrusive queue cleanup, thread traversal, ptrace trap,
  scheduler wakeup, stop flags, ignored-signal policy, and the fallback
  implementation.

  Test: Native completed three SMP4 and one SMP1 boot. A mixed configuration
  with C queue insertion and Rust completion passed SMP4 and SMP1. Fallback
  and C-only each passed SMP4 and SMP1. KASAN, lockdep, and PREEMPT_RT each
  passed SMP4 and SMP1. All seven configurations passed nine signal groups
  and twelve signal cases without a BUG, warning, KASAN report, lockdep
  complaint, oops, or panic.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``prepare_signal()`` and native ``kernel/signal.o`` contains only an
  undefined reference. The production image contains no
  ``rust_prepare_signal`` wrapper and no export table entry. The production
  image has no unresolved symbol.

  Risk: A wrong stop, continue, ptrace, notification, or ignored-signal
  decision can leak queued signals or suppress a required delivery. The exit
  condition is one production definition in every configuration class and a
  clean pass of the focused, KASAN, lockdep, PREEMPT_RT, and adjacent signal
  matrices.

Signal completion
  Status: ``migrated``.

  Evidence: :doc:`complete-signal`.

  Rust directly defines ``complete_signal()``. Rust owns suggested-target
  testing, thread-group target balancing, no-candidate returns, fatal
  group-exit preparation, coredump deferral, and the final wake choice. C
  retains signal-set operations, fatal and coredump classification, task
  state inspection, thread traversal, job-control cleanup, and the fallback
  implementation.

  Test: Native completed three SMP4 and one SMP1 boot. A mixed configuration
  with C queue insertion and Rust preparation and completion passed SMP4 and
  SMP1. Fallback and C-only each passed SMP4 and SMP1. KASAN, lockdep, and
  PREEMPT_RT each passed SMP4 and SMP1. All seven configurations passed nine
  signal groups and twelve signal cases without a BUG, warning, KASAN report,
  lockdep complaint, oops, or panic.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``complete_signal()`` and native ``kernel/signal.o`` contains only an
  undefined reference. Rust queue insertion calls the Rust completion state
  machine directly. The production image contains no
  ``rust_complete_signal`` wrapper and no export table entry. The production
  image has no unresolved symbol.

  Risk: A wrong target, fatal-state, group-exit, or coredump decision can
  wake the wrong thread or leave a fatal process alive. The exit condition is
  one production definition in every configuration class and a clean pass of
  the focused, KASAN, lockdep, PREEMPT_RT, and adjacent signal matrices.

Locked signal queue insertion
  Status: ``migrated``.

  Evidence: :doc:`send-signal`.

  Rust directly defines ``__send_signal_locked()``. Rust owns task admission,
  legacy de-duplication, allocation policy, ``siginfo`` selection, pending
  publication, delayed multiprocess updates, completion, and trace-result
  selection. Rust calls the preparation and completion state machines
  directly. C retains queue allocation, intrusive lists, signal-set
  operations, credential formatting, and the generation tracepoint.

  Test: Native completed three SMP4 and one SMP1 boot. Fallback and C-only
  each passed SMP4 and SMP1. KASAN, lockdep, and PREEMPT_RT each passed SMP4
  and SMP1. All seven configurations passed nine signal groups and twelve
  signal cases without a BUG, warning, KASAN report, lockdep complaint, oops,
  or panic.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``__send_signal_locked()`` and native ``kernel/signal.o`` contains only an
  undefined reference. The old wrapper, preparation bridge, and completion
  bridge are absent. The entry has no export table entry. The production
  image has no unresolved symbol.

  Risk: A wrong admission, allocation, pending, or trace decision can lose a
  signal, leak queued state, or report the wrong generation result. The exit
  condition is one production definition in every configuration class and a
  clean pass of the focused, KASAN, lockdep, PREEMPT_RT, and adjacent signal
  matrices.

Signal-aware task exit
  Status: ``migrated``.

  Evidence: :doc:`signal-exit`.

  Rust directly defines ``exit_signals()``. Rust owns the cgroup thread-group
  guard lifetime, ``PF_EXITING`` publication, task-local queue retirement,
  shared pending retarget selection, group-stop participation, queue
  destruction order, and parent notification selection. Rust calls the
  internal Rust retarget state machine directly. C retains the signal-handler
  lock, static queue operations, pending and thread-group queries, unblocked
  mask construction, group-stop accounting, and parent notification
  primitives.

  Test: Native completed three SMP4 and one SMP1 boot with all ten signal
  groups passing. Fallback and C-only each passed SMP4 and SMP1. KASAN,
  lockdep, and PREEMPT_RT each passed SMP4 and SMP1. All ten groups and
  thirteen cases passed without a BUG, warning, KASAN report, lockdep
  complaint, oops, or panic. Native adjacent task thread-group exit
  synchronization passed 3 of 3 cases and task exit notification passed 4 of
  4 cases.

  Symbol inspection shows that native ``rust/kernel.o`` defines
  ``exit_signals()`` and native ``kernel/signal.o`` contains neither an
  implementation nor a reference. Native ``kernel/exit.o`` has a direct
  reference from ``do_exit()`` to the Rust entry. The production image
  contains no ``rust_exit_signals`` wrapper. The entry has no export table
  entry, which preserves its original unexported class. The production image
  has no unresolved symbol.

  Risk: A wrong exit-state, retarget, group-stop, lock, or notification
  decision can strand a shared signal, leak a queued signal, or notify the
  wrong parent. The exit condition is one production definition in every
  configuration class, a lock-free queue destruction order, preserved export
  metadata, and a clean pass of the focused and adjacent exit matrices.

Credential lifecycle
--------------------

Status: ``migrated``.

Evidence: :doc:`native-cred-lifecycle`.

Rust directly defines ``__put_cred()``, ``exit_creds()``,
``get_task_cred()``, ``cred_alloc_blank()``, ``prepare_creds()``,
``prepare_exec_creds()``, ``copy_creds()``, ``commit_creds()``,
``abort_creds()``, ``cred_fscmp()``, ``set_cred_ucounts()``,
``prepare_kernel_cred()``, ``set_security_override()``, and
``set_create_files_as()``. Rust owns dependency acquisition and rollback,
fork and exec keyring policy, task publication, dumpability and namespace
transitions, proc connector selection, RCU release, and final release order.

C retains the shared credential layouts, slab cache, atomics and RCU
primitives, task pointer access, LSM and key callbacks, user namespace and
ucount operations, and architecture barriers. Native ``kernel/cred.o``
retains 46 helpers and the nine ordinary export metadata entries. The five
historically unexported entries retain that class.

Test: Native lockdep, KASAN, and PREEMPT_RT each passed SMP1 and SMP4 with
16 of 16 cases. Fallback and C-only each passed SMP1 and SMP4 with 14 of 14
cases. Coverage includes every injected allocation and callback failure,
ucounts replacement, supplementary groups, cross-namespace capability
policy, RCU and direct release, concurrent prepare and commit, real kthread
fork and exit, and ``CLONE_THREAD`` credential sharing. Native
``rust/kernel.o`` defines all 14 entries and native ``kernel/cred.o`` defines
none. External GPL and non-GPL modules linked all nine ordinary exports.

Risk: A wrong dependency transition can leak a key, group, user namespace,
or ucounts reference. A wrong publication or release order can expose stale
credentials or free them before an RCU reader completes.

Namespace proxy lifecycle
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-nsproxy-lifecycle`.

Rust directly defines ``create_new_namespaces()``, ``nsproxy_free()``,
``deactivate_nsproxy()``, ``copy_namespaces()``,
``unshare_nsproxy_namespaces()``, ``switch_task_namespaces()``,
``exit_nsproxy_namespaces()``, ``switch_cred_namespaces()``,
``get_cred_namespaces()``, ``exit_cred_namespaces()``, and
``exec_task_namespaces()``. Rust owns namespace copy ordering,
partial-failure rollback, task publication, unshare and exec transitions,
credential namespace accounting, and final release order.

C retains the shared namespace layouts, proxy slab allocation, namespace copy
and put primitives, task locks, capability checks, time namespace transitions,
user namespace active references, and error pointer primitives.

Test: Native lockdep, KASAN, and PREEMPT_RT each passed SMP1 and SMP4 with
10 of 10 cases. Fallback and C-only each passed SMP1 and SMP4 with 9 of 9
cases. Coverage includes every injected allocation and namespace copy
failure, task switch and final release, concurrent creation, real kthread
fork and exit, unshare, credential namespace accounting, exec no-op, and a
pending time namespace transition during exec.

Native ``rust/kernel.o`` defined all 11 entries and native ``kernel/nsproxy.o``
defined none. There are 58 Native helpers. The fallback and C-only objects
retained the complete implementation. None of the 11 entries appears in
``Module.symvers``. External GPL and non-GPL modules failed modpost with all
11 symbols unresolved. Disassembly showed complete Rust
``create_new_namespaces()`` and ``exec_task_namespaces()`` implementations.

Risk: A wrong rollback or release order can leak a namespace reference. A
wrong publication or exec transition can expose stale namespace state.

File lifecycle
--------------

Status: ``migrated``.

Evidence: :doc:`native-file-lifecycle`.

Rust directly defines ``alloc_empty_file()``, ``alloc_file_pseudo()``,
``alloc_file_clone()``, ``__fput()``, ``fput()``, ``__fput_sync()``,
``fput_close_sync()``, and ``fput_close()``. Rust owns file-limit policy,
allocation initialization and rollback, pseudo path composition, clone path
and mapping inheritance, final callback order, mount dissolution selection,
final dependency release, and the synchronous, task-work, and delayed-work
drop decisions.

C retains the shared file and file-operations layouts, slab allocation, field
initialization, per-CPU accounting, security, fsnotify, eventpoll, lock,
fasync, cdev, owner, and access callbacks, path and mount primitives, and
task-work and delayed-work queue operations.

Test: Native lockdep, KASAN, and PREEMPT_RT each passed SMP1 and SMP4 with
8 of 8 cases. Fallback and C-only each passed SMP1 and SMP4 with 6 of 6
cases. Coverage includes every injected limit, allocation, initialization,
and pseudo path failure, task-work final release, empty-file allocation,
pseudo-file fasync release, clone inheritance, multiple references, real
kernel-thread delayed release through ``fput_close()``, and four concurrent
reference drops.

Native ``rust/kernel.o`` defined all eight entries and native
``fs/file_table.o`` defined none. The object retained 53 helpers, and all 53
have Rust references. The fallback and C-only objects retained the complete
implementation. Native ``Module.symvers`` preserved ordinary exports for
``alloc_file_pseudo()``, ``fput()``, and ``__fput_sync()``. The other five
entries remained absent. External GPL and non-GPL modules linked all three
exports. Both license classes failed modpost with the five unexported
entries. Disassembly showed complete Rust implementations of
``alloc_file_pseudo()``, ``__fput()``, and ``fput()`` without a C tail-call
adapter.

Risk: A wrong allocation rollback can leak a path, credential, mount, or
accounted file object. A wrong final callback or reference order can release
a file operation, dentry, or mount while another consumer still uses it.

File descriptor table lifecycle
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-fdtable-lifecycle`.

Rust directly defines ``dup_fd()``, ``put_files_struct()``, ``exit_files()``,
``__get_unused_fd_flags()``, ``get_unused_fd_flags()``, ``put_unused_fd()``,
``fd_install()``, ``file_close_fd_locked()``, ``close_fd()``,
``file_close_fd()``, ``get_file_rcu()``, ``get_file_active()``, ``fget()``,
``fget_raw()``, ``fget_task()``, ``fget_task_next()``, ``fdget()``, and
``fdget_raw()``. Rust owns fdtable capacity policy, expansion retry,
descriptor bitmap selection, installation, close and teardown ordering,
files-structure cloning, and RCU lookup retry.

C retains the shared fdtable and files-structure layouts, slab and dynamic
allocation, bitmap primitives, locks, task access, RCU publication, file
references, and close callbacks.

Test: Native, lockdep, KASAN, and PREEMPT_RT each passed SMP1 and SMP4 with
6 of 6 cases. Fallback and C-only each passed SMP1 and SMP4 with 3 of 3
cases. Coverage includes descriptor allocation, installation, borrowed and
cloned lookup, close, table expansion, files-structure cloning, final
release, allocation-failure rollback, concurrent RCU lookup, and reference
transfer. A separate ``CONFIG_DEBUG_VFS=y`` build passed SMP1 and SMP4 with
6 of 6 cases.

Native ``rust/kernel.o`` defined all 18 entries and native ``fs/file.o``
defined none. The C object retained 57 helpers, and Rust references all 57.
Native ``Module.symvers`` preserved ordinary exports for
``get_unused_fd_flags()``, ``put_unused_fd()``, ``fd_install()``,
``close_fd()``, ``fget()``, ``fget_raw()``, ``fget_task_next()``, and
``fdget()``. It preserved GPL exports for ``get_file_rcu()`` and
``get_file_active()``. The other eight entries remained absent. External
GPL and non-GPL modules linked all eight ordinary exports. A GPL module
linked both GPL exports. Proprietary GPL-only and both unexported probes
failed modpost as required. Disassembly showed complete Rust
implementations of ``dup_fd()``, ``fd_install()``, and ``fget()`` without a
C tail-call adapter.

Fallback and C-only ``fs/file.o`` each define all 18 entries. The Rust
fallback object defines none.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` passed.

Risk: A wrong capacity or rollback decision can leak a dynamic fdtable or file
reference. A wrong RCU validation can return a reused file object after a
concurrent close or table replacement.

Dentry lifecycle
----------------

Status: ``migrated``.

Evidence: :doc:`native-dentry-lifecycle`.

Rust directly defines ``dput()``, ``d_make_discardable()``,
``__move_to_shrink_list()``, ``shrink_dentry_list()``, and the unexported
``dput_to_list()``. Rust owns reference-drop selection, lockless retention,
filesystem delete decisions, LRU and shrink-list transitions, eviction,
parent-chain release, persistent-reference transfer, external-name release
selection, and RCU versus immediate final-free selection.

C retains the shared dentry, inode, list, and external-name layouts, lockref
and flag primitives, RCU, hash and tree unlinking, the nested lock protocol,
inode alias removal, accounting, and dentry operation callbacks.

Test: Native, fallback, C-only, Native KASAN Rust, lockdep, PREEMPT_RT, and
DEBUG_VFS each passed SMP1 and SMP4 with 9 of 9 cases. Coverage includes null,
final, shared, external-name, shrink-list, LRU shrink and retention,
discardable, and concurrent lookup and drop paths. Each case uses a real
rootfs path and ``path_put()``.

Native ``rust/kernel.o`` defined all five entries and the three private
callbacks. Native ``fs/dcache.o`` defined none of the five entries. The
object retained 38 helpers, and all 38 have Rust references. Fallback and
C-only ``fs/dcache.o`` retained the complete implementation. Native
``Module.symvers`` preserved ordinary exports for ``dput()``,
``d_make_discardable()``, ``__move_to_shrink_list()``, and
``shrink_dentry_list()``. ``dput_to_list()`` remained unexported. External
GPL and non-GPL modules linked all four ordinary exports, and both license
classes failed modpost with the unexported entry. Disassembly showed complete
Rust implementations without a C tail-call adapter.

``dget()`` remains a header inline because it is a hot wrapper around
``lockref_get()``. ``d_mark_dontcache()`` remains in C because it traverses
inode aliases and changes inode state under ``i_lock``.

Risk: A wrong retention or lock acquisition decision can free a dentry while
an RCU lookup or inode alias user still observes it. A wrong parent-chain
release can leak a parent or use it after final release.

Inode lifecycle
---------------

Status: ``migrated``.

Evidence: :doc:`native-inode-lifecycle`.

Rust directly defines ``alloc_inode()``, ``new_inode()``, ``ihold()``,
``iput()``, ``iput_not_last()``, ``inode_lru_list_add()``, and
``prune_icache_sb()``. Rust owns allocation rollback, reference transitions,
the final drop decision, LRU insertion and isolation, writeback triggering,
eviction, and final destruction.

C retains the shared inode, superblock, address-space, list, and callback
layouts, slab and page-cache primitives, inode state and reference-count
operations, locks, RCU, hash operations, security and fsnotify callbacks,
writeback primitives, and filesystem callbacks. The ``evict_inodes()``
superblock-list traversal and scheduling handoff remain in C.

Test: Native, fallback, C-only, Native KASAN Rust, lockdep, PREEMPT_RT, and
DEBUG_VFS each passed SMP1 and SMP4. Native and the advanced configurations
passed 9 of 9 cases. Fallback and C-only passed 7 of 7 cases. Coverage includes
null and final drops, shared references, ``iput_not_last()``, LRU insertion
and pruning, concurrent reference work, allocation failure, and initialization
rollback. Each lifecycle case uses a real rootfs path and ``path_put()``.

Native ``rust/kernel.o`` defined all seven entries and the four private
callbacks. Native ``fs/inode.o`` defined none of the seven entries. The object
retained 62 helpers, and Rust references all 62. Fallback and C-only
``fs/inode.o`` each retained complete definitions for all seven entries.
Native ``Module.symvers`` preserved ordinary exports for ``new_inode()``,
``ihold()``, ``iput()``, and ``iput_not_last()``. ``alloc_inode()``,
``inode_lru_list_add()``, and ``prune_icache_sb()`` remained unexported.
External GPL and non-GPL modules linked all four ordinary exports. Both
license classes failed modpost with any of the unexported entries.

Disassembly showed complete Rust implementations of ``iput()``,
``new_inode()``, and ``prune_icache_sb()`` without a C tail-call adapter. The
KASAN Rust object contained ``__asan_*`` references.

Risk: A wrong final-reference or LRU decision can evict an inode still used by
writeback, page-cache reclaim, or filesystem callbacks. A wrong allocation
rollback can leak partially initialized inode state.

Superblock lifecycle
--------------------

Status: ``migrated``.

Evidence: :doc:`native-superblock-lifecycle`.

Rust directly defines ``deactivate_locked_super()``, ``deactivate_super()``,
and ``sget_fc()``. Rust also defines the unexported ``put_super()`` and
``rust_kill_super_notify()`` entries, and the private ``alloc_super()``,
``grab_super()``, RCU callback, and workqueue destruction path.

C retains the shared superblock, filesystem-type, superblock-device, writer,
and callback layouts, slab, locks, security and fsnotify cleanup, shrinker and
LRU primitives, device table, workqueue, and filesystem callbacks.
``generic_shutdown_super()`` remains in C because it owns the dcache, VFS sync,
inode eviction, workqueue, and filesystem callback sequence.

Test: Native, fallback, C-only, Native KASAN Rust, lockdep, PREEMPT_RT, and
DEBUG_VFS each passed SMP1 and SMP4. Native and the advanced configurations
passed 7 of 7 cases. Fallback and C-only passed 5 of 5 cases. Coverage includes
creation and final destruction, shared references, setup failure, exclusive
reuse, four-thread concurrent reuse, allocation failure, and nine intermediate
initialization rollback stages.

Native ``rust/kernel.o`` defined all five production entries and the private
allocation and destruction helpers. Native ``fs/super.o`` defined none of the
five entries. The object retained 82 helpers, and Rust references all 82.
Fallback and C-only ``fs/super.o`` each retained complete definitions.
Native ``Module.symvers`` preserved ordinary exports for
``deactivate_locked_super()``, ``deactivate_super()``, and ``sget_fc()``.
``put_super()`` and ``rust_kill_super_notify()`` remained unexported.
External GPL and non-GPL modules linked all three ordinary exports. Both
license classes failed modpost with either unexported entry.

Disassembly showed complete Rust implementations of ``sget_fc()``,
``deactivate_super()``, and the final destruction path without a C tail-call
adapter. The KASAN Rust object contained 17 ``__asan_*`` references.

Risk: A wrong active or passive reference decision can free a superblock while
lookup, device-table, or final filesystem shutdown still uses it. A wrong
rollback can leak a partially initialized shrinker, LRU, writer semaphore, or
device claim.

Vfsmount lifecycle
------------------

Status: ``migrated``.

Evidence: :doc:`native-vfsmount-lifecycle`.

Rust directly defines ``vfs_create_mount()``, ``mntget()``, and
``mntput()``. Rust also defines the unexported ``clone_mnt()``,
``mnt_clone_internal()``, ``mntput_no_expire()``, and
``mnt_make_shortterm()`` entries, plus the private cleanup callback.

Rust owns allocation order and rollback, mount setup, clone flags and
propagation links, reference transitions, final-reference detection,
detached cleanup, task-work and delayed-work selection, and final RCU
destruction.

C retains the shared mount and vfsmount layouts, per-CPU reference and writer
counters, slab and per-CPU allocation, mount identifiers, mount hash and
namespace locks, dentry and superblock primitives, fsnotify, pins, covers,
task work, delayed work, and propagation primitives. ``umount_tree()`` and
namespace tree ownership remain in C and transfer only final detached mount
references to Rust.

Test: Native, fallback, C-only, Native KASAN Rust, lockdep, PREEMPT_RT, and
DEBUG_VFS each passed SMP1 and SMP4. Native and the advanced configurations
passed 11 of 11 cases. Fallback and C-only passed 8 of 8 cases. Coverage
includes null operations, final task-work cleanup, shared references,
internal and shared clones, shortterm transition, delayed cleanup from a
kernel thread, four-thread final release, VFS path integration, allocation
rollback after five stages, and clone peer-group rollback.

Native ``rust/kernel.o`` defined all seven entries and the private cleanup
callback. Native ``fs/namespace.o`` defined none of the seven entries. The
object retained 84 helpers, and Rust references all 84. Fallback and C-only
``fs/namespace.o`` each retained complete definitions. Native
``Module.symvers`` preserved ordinary exports for ``vfs_create_mount()``,
``mntget()``, and ``mntput()``. The other four entries remained unexported.
External GPL and non-GPL modules linked all three ordinary exports. Both
license classes failed modpost with the unexported entries.

Disassembly showed complete Rust implementations of ``vfs_create_mount()``,
``clone_mnt()``, ``mntget()``, ``mntput()``, and the final-reference path
without a C tail-call adapter.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` passed.

Risk: A wrong final-reference or clone decision can free a mount still used
by namespace traversal, propagation, a cover, or an RCU path. A wrong
rollback can leak a mount identifier, peer group, idmap, dentry, or
superblock reference.

Path lookup orchestration
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-path-lookup`.

Rust directly defines ``path_lookupat()``, ``filename_lookup()``,
``filename_parentat()``, ``kern_path()``, ``vfs_path_lookup()``, and
``vfs_path_parent_lookup()``.

Rust owns the filename and parent lookup entry loops, RCU ref-walk retry,
revalidation retry, mountpoint and starting-point traversal order, scoped
completion, directory checks, audit selection, path transfer and termination
order, and kernel filename release in the exported wrappers.

C retains the ``nameidata`` layout, name hashing, component lookup, RCU and
ref-walk steps, mount crossing, symlink resolution, filesystem dentry
callbacks, permission callbacks, and filename allocation.

Test: Native, fallback, C-only, Native KASAN Rust, lockdep, PREEMPT_RT, and
DEBUG_VFS each passed SMP1 and SMP4. Native and the advanced configurations
passed 7 of 7 cases. Fallback and C-only passed 5 of 5 cases. Coverage
includes relative lookup, missing components, directory checks,
``LOOKUP_IN_ROOT`` clamping, ``LOOKUP_BENEATH`` rejection, starting-point and
final mount traversal, parent lookup, invalid parent components, and injected
``-ECHILD`` and ``-ESTALE`` retries.

Native ``rust/kernel.o`` defined all six entries. Native ``fs/namei.o``
defined none. The object retained 23 helpers, and Rust references all 23.
Fallback and C-only ``fs/namei.o`` retained the complete C implementation.
Native ``Module.symvers`` preserved ordinary exports for ``kern_path()``,
``vfs_path_lookup()``, and ``vfs_path_parent_lookup()``. The three internal
entries remained unexported.

External GPL and non-GPL modules linked all three ordinary exports. Both
license classes failed modpost with the unexported entries. Disassembly
showed the Rust retry and parent orchestration without a C public tail-call
adapter.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` passed.

Risk: A wrong retry or success decision can reuse terminated state, return an
unreferenced path, leak a referenced path, invoke audit on a partial lookup,
or bypass scoped escape checks.

Open entry orchestration
------------------------

Status: ``migrated``.

Evidence: :doc:`native-open-entry`.

Rust directly defines ``finish_open()``, ``finish_no_open()``,
``vfs_open()``, ``vfs_lookup_open()``, ``dentry_create()``,
``do_file_open()``, and ``do_file_open_root()``.

Rust owns ordinary, O_PATH, and O_TMPFILE dispatch. Rust also owns
final-component lookup and creation, atomic-open coordination, parent
locking and mount writes, RCU and revalidation retries,
``-EOPENSTALE`` conversion, delegation retry, permission and truncation
ordering, notification selection, and ``do_dentry_open()`` rollback.
The Rust path also converts the inherited duplicate-open ``BUG_ON()``
invariant into a warning followed by ``-EBUSY``.

C retains file, dentry, inode, path, and ``nameidata`` layouts. C also
retains 76 open helpers, filesystem callbacks, locks, RCU primitives,
permission and LSM hooks, fsnotify, audit, leases, delegation, and file
allocation. ``vfs_tmpfile()`` and ``vfs_create()`` remain C creation
boundaries.

Test: Native, KASAN, lockdep, PREEMPT_RT, and DEBUG_VFS each passed SMP1
and SMP4 with 10 of 10 cases. Fallback and C-only passed SMP1 and SMP4 with
9 of 9 cases. Coverage includes ordinary open, O_PATH, O_TMPFILE, create,
exclusive create, direct ``vfs_open()``, O_DIRECT rejection, both finish
entries, atomic open and Atomic ``dentry_create()``, direct
``vfs_lookup_open()``, and injected ``-ECHILD`` and ``-EOPENSTALE``
retries.

Native ``rust/kernel.o`` defines all seven entries. Native ``fs/open.o``
and ``fs/namei.o`` define none. Fallback and C-only C objects retain the
complete implementation. Native ``Module.symvers`` contains ordinary
exports for ``finish_open()``, ``finish_no_open()``, and
``dentry_create()``. It contains GPL-only ``module:nfsd`` metadata for
``vfs_lookup_open()``. The other three entries remain unexported.

Disassembly shows complete Rust implementations without a public C
tail-call adapter. Rustfmt, Clippy, Rustdoc, focused Sphinx, strict
checkpatch, and ``git diff --check`` pass.

Risk: A wrong ownership transfer can leak or double-release a dentry,
path, inode, file operation table, or mount write reference. A wrong retry
or completion order can bypass permission and revalidation semantics.

VFS I/O orchestration
---------------------

Status: ``migrated``.

Evidence: :doc:`native-vfs-io`.

Rust directly defines ``vfs_llseek()``, ``rw_verify_area()``, ``vfs_read()``,
and ``vfs_write()``.

Rust owns file access and callback capability checks, seek dispatch, count
overflow and offset checks, user-range and range-verification ordering,
``MAX_RW_COUNT`` clamping, legacy and iterator callback selection,
successful notification and accounting order, and write-freeze bracketing.

C retains file, inode, superblock, ``file_operations``, iovec, and kiocb
layouts. C also retains 12 helpers for user-address checks, unsigned-offset
testing, LSM and fsnotify hooks, write-freeze primitives, synchronous iovec
and kiocb construction, and current-task I/O accounting. Rust references all
12 helpers.

Test: Native, KASAN, lockdep, PREEMPT_RT, and DEBUG_VFS each passed SMP1 and
SMP4 with 20 of 20 cases. Fallback and C-only also passed SMP1 and SMP4 with
20 of 20 cases. Coverage includes legacy and iterator read and write,
missing modes and capabilities, missing callbacks, bad user ranges,
``MAX_RW_COUNT`` clamps, count overflow, negative and unsigned offsets,
signed limits, valid ranges, seek dispatch, and write-freeze observation.

Native ``rust/kernel.o`` defines all four entries. Native
``fs/read_write.o`` defines none. Fallback and C-only ``fs/read_write.o``
retain the complete implementations. Native ``Module.symvers`` contains
ordinary exports for ``vfs_llseek()`` and ``rw_verify_area()``. The read and
write entries remain unexported.

External GPL and non-GPL modules linked both ordinary exports. Modpost
rejected both license classes with the unexported entries. Disassembly shows
complete Rust implementations without a public C tail-call adapter.
Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass. Focused Sphinx reports only the existing
``kernel-docs`` document warning. Strict checkpatch reports only the generic
new-file MAINTAINERS prompt.

Risk: A wrong range check can pass an overflowing range to a filesystem. A
wrong callback selection or notification order can violate filesystem,
fsnotify, security, and accounting contracts. An unbalanced write-freeze
section can block filesystem freeze progress.

Socket and sock lifecycle
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-socket-lifecycle`.

Rust directly defines ``sock_alloc()``, ``sock_alloc_file()``,
``sock_release()``, ``sock_create_lite()``, ``__sock_create()``,
``sock_create()``, ``sock_create_kern()``, ``__sys_socket_file()``,
``__sys_socket()``, ``sk_alloc()``, ``sk_destruct()``, ``sk_free()``, and
the out-of-line built-in ``sock_put()``.

Rust owns family and type validation, compatibility conversion,
protocol-family module lookup, module references, file and descriptor
binding, LSM ordering, create and close rollback, sock allocation and
accounting order, write-memory delay, reuseport detachment, RCU scheduling,
diagnostic publication, and final destruction.

C retains the socket, sock, protocol, inode, file, namespace, and module
layouts. C also retains socketfs allocation, protocol-family registration,
LSM, network namespace and socket inuse accounting, memcg and cgroup
accounting, locks, RCU, protocol callbacks, diagnostics, and namespace
tracker primitives. The narrow helper ABI is in
``include/linux/socket-lifecycle-rust.h``.

Test: Native, KASAN, lockdep, PREEMPT_RT, and DEBUG_VFS each passed SMP1 and
SMP4 with 13 of 13 cases. Fallback and C-only passed SMP1 and SMP4 with 10 of
10 cases. Coverage includes allocation and close, kernel and lite creation,
file and descriptor binding, invalid families and types, all injected
creation failures, delayed write-memory release, RCU destruction, and
concurrent create and close.

Native ``rust/kernel.o`` defines all selected entries. Native
``net/socket.o`` and ``net/core/sock.o`` define none. Native
``Module.symvers`` contains ordinary exports for nine entries. External GPL
and non-GPL modules linked those exports. Modpost rejected both license
classes for the four unexported entries. Disassembly shows complete Rust
implementations without a C public tail-call adapter.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass.

Risk: A wrong module, namespace, file, inode, security, or accounting
reference can leak or release a resource too early. A wrong write-memory or
RCU decision can free a sock during lookup or transmit completion.

Generic skb lifecycle
---------------------

Status: ``migrated``.

Evidence: :doc:`native-skb-lifecycle`.

Rust directly defines ``__alloc_skb()``, ``__consume_stateless_skb()``,
``__kfree_skb()``, ``sk_skb_reason_drop()``, ``kfree_skb_list_reason()``,
``consume_skb()``, ``napi_consume_skb()``, ``skb_clone()``,
``alloc_skb_for_msg()``, and ``skb_morph()``.

Rust owns allocation cache and NUMA fallback selection, NAPI cache entry,
memalloc-socket handling, shell and head failure cleanup, fclone setup,
reference transitions, consume and drop tracing, bulk list release, NAPI
deferred-free selection, clone setup, message-wrapper setup, and final shell
sequencing.

C retains the skb, shared-info, fclone, socket, NAPI-cache, page-fragment,
DMA, and page-pool layouts. C also retains slab and page-fragment allocation,
NAPI cache reclaim, DMA and page-pool recycling, tracepoints, destructor
callbacks, protocol-header primitives, KASAN cache operations, and driver
interfaces. The narrow helper ABI is in
``include/linux/skb-lifecycle-rust.h``.

Test: Native, KASAN with lockdep, PREEMPT_RT, and DEBUG_VFS each passed SMP1
and SMP4 with 13 of 13 cases. Fallback and C-only passed SMP1 and SMP4 with
12 of 12 cases. Coverage includes normal and injected allocation failures,
shared and fclone clones, reference drop, stateless consume, linked-list bulk
release, NAPI budgets, message wrapping, morph, socket-owned skb release,
cross-layer credential, file, socket, and skb release, and concurrent
allocation and release.

Native ``rust/kernel.o`` defines all ten entries. Native
``net/core/skbuff.o`` defines none. Fallback and C-only
``net/core/skbuff.o`` retain all ten definitions. Native
``Module.symvers`` contains seven ordinary exports and two GPL-only exports.
``__consume_stateless_skb()`` remains unexported.

External GPL modules linked all nine exports. External non-GPL modules linked
the seven ordinary exports. Modpost rejected a non-GPL module that used the
GPL-only exports and rejected both license classes for the unexported entry.
Disassembly shows complete Rust implementations without a public C tail-call
adapter.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass.

Risk: A wrong cache, NUMA, fclone, reference, NAPI, trace, destructor, or
shared-data decision can corrupt a per-CPU cache, leak a resource, free an skb
too early, or report an incorrect release reason.

Native skb clone and fragment state
-----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-skb-clone-fragment`.

Rust directly defines ``__pskb_copy_fclone()``, ``pskb_expand_head()``,
``__skb_unclone_keeptruesize()``, ``skb_copy_expand()``, ``skb_split()``, and
``skb_shift()``. Rust owns allocation-size decisions, linear copy order, paged
fragment and frag-list references, zero-copy sharing, failure unwind, head
publication, true-size adjustment, split boundaries, fragment transfer,
coalescing, compaction, and rollback.

C retains the skb and shared-info layouts. C also retains allocation, page and
netmem references, fragment orphan callbacks, zero-copy conversion, checksum
state, page-pool recycling, DMA, and hardware boundaries. The narrow helper
ABI is in ``include/linux/skb-clone-fragment-rust.h``.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with 11
of 11 cases. Fallback and C-only passed SMP1 and SMP4 with 10 of 10 behavior
cases. Coverage includes private-head copies with fragments and frag lists,
cloned head expansion, true-size-preserving uncloning, full-copy expansion,
inside-header and inside-fragment splits, full, partial, and coalesced
fragment shifts, all 80 stage counters, 80 injected failures, and four
concurrent work items. Native, fallback, and C-only production boots reached
the expected missing-root-filesystem panic on SMP1 and SMP4.

Native ``rust/kernel.o`` defines all six entries. Native
``net/core/skbuff.o`` defines none. Fallback and C-only
``net/core/skbuff.o`` retain all six definitions. Native
``Module.symvers`` contains the four ordinary exports.
``__skb_unclone_keeptruesize()`` and ``skb_shift()`` remain unexported.
Disassembly shows complete Rust implementations without a public C tail-call
adapter.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass.

Risk: A wrong fragment or frag-list reference can free memory during use. A
wrong head publication order can calculate shared-info from a transient
offset. A wrong split or shift boundary can duplicate an extent or publish a
length that disagrees with paged data.

Page and folio release
----------------------

Status: ``migrated``.

Evidence: :doc:`native-page-folio-release`.

Rust directly defines ``__folio_put()``, ``folios_put_refs()``,
``release_pages()``, and ``__folio_batch_release()``.

Rust owns final-reference selection, zone-device, hugetlb, huge-zero, and
ordinary-folio branch order, batch filtering and compaction, multi-reference
subtraction, encoded-page parsing, 31-entry batch refill, LRU-cache drain
selection, and release ordering.

C retains the page and folio layouts, reference and map counts, LRU locks and
vectors, memory cgroup accounting, hugetlb and zone-device release, deferred
split queues, encoded-page layout, page allocator, and diagnostics. The narrow
helper ABI is in ``include/linux/page-folio-release-rust.h``.

Test: Native, KASAN with lockdep, PREEMPT_RT with lockdep, and DEBUG_VFS each
passed SMP1 and SMP4 with 14 of 14 cases. Fallback and C-only passed SMP1 and
SMP4 with 13 of 13 cases. Coverage includes injected pre-transfer failure,
order-0 and order-1 release, non-final references, null entries, huge-zero
skipping, page, folio, and encoded arrays, encoded reference counts, the
31-entry boundary, retained batch drain state, page-cache removal, and
concurrent release.

Native ``rust/kernel.o`` defines all four entries. Native ``mm/folio.o``
defines none. Fallback and C-only ``mm/folio.o`` retain all four definitions.
Native ``Module.symvers`` contains four ordinary exports.

External GPL and non-GPL modules linked all four exports. Disassembly shows
Rust implementations for all production entries, with calls only to the
documented primitive helpers. Rustfmt, Clippy, Rustdoc, focused Sphinx, strict
checkpatch, and ``git diff --check`` pass. Focused Sphinx reports only the
existing ``kernel-docs`` reference warning.

Risk: A wrong final-reference decision can free a live page. A wrong batch
compaction or encoded reference count can corrupt unrelated memory. A wrong
hugetlb, zone-device, LRU, memory-cgroup, or drain order can violate a
subsystem-owned reference or lock contract.

Page allocation and free policy
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-page-alloc-free`.

Rust directly defines ``__alloc_pages_noprof()``,
``alloc_pages_node_noprof()``, ``__folio_alloc_noprof()``,
``__free_pages()``, ``free_pages_nolock()``, ``free_pages()``, and
``alloc_pages_nolock_noprof()``.

Rust owns NUMA fallback, offline-node warning placement, first-reference
attachment, post-allocation rollback, compound-folio conversion,
final-reference selection, compound and non-compound free policy,
allocation-tag adjustment, descending tail release, no-lock policy, and
virtual-address validation order.

C retains the buddy allocator, per-CPU lists, watermarks, reclaim, page and
allocation-context layouts, reference and allocation-tag primitives, NUMA
topology, and architecture address conversion. The narrow helper ABI is in
``include/linux/page-alloc-free-rust.h``.

Test: Focused KUnit covers injected pre-allocation rejection, injected
post-allocation attachment failure and rollback, order 0, non-compound order
1, compound folio order 1, NUMA fallback, explicit node selection, no-lock
allocation and free, non-final references, tail release, address free, zero
address, page-cache integration, and four concurrent workers.

Native, KASAN with lockdep, PREEMPT_RT with lockdep, and DEBUG_VFS passed
SMP1 and SMP4 with 14 of 14 cases. Fallback and C-only passed SMP1 and SMP4
with 12 of 12 cases.

Native ``rust/kernel.o`` defines all seven entries, while native
``mm/page_alloc.o`` defines none. Fallback and C-only ``mm/page_alloc.o``
retain all seven definitions. Native ``Module.symvers`` contains four
ordinary exports and one GPL export. The two unexported names are absent.

External GPL and non-GPL modules linked the matching exports. Modpost
rejected a non-GPL use of the GPL-only symbol and both license classes
rejected the two unexported names. Disassembly shows native Rust
implementations for all seven entries.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` complete the gate. Strict checkpatch reports the
new-file path warning and the retained ``VM_BUG_ON()`` warning.

Risk: A wrong final-free decision can free a live page. A wrong non-compound
tail release can leak or double-free memory. A wrong NUMA fallback can select
an unexpected node. A wrong reference-attachment rollback can leak a frozen
allocation.

Page-cache insertion, lookup, and removal
-----------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-filemap-page-cache`.

Rust directly defines ``__filemap_add_folio()``, ``filemap_add_folio()``,
``__filemap_remove_folio()``, ``filemap_remove_folio()``, and
``__filemap_get_folio_mpol()``.

Rust owns insertion validation, reference attachment and rollback,
memory-cgroup charging rollback, duplicate and shadow handling, refault and
LRU placement, lookup retry and creation policy, locking decisions, removal
lock order, inode LRU insertion, free-callback sequencing, and page-cache
reference release.

C retains address-space, folio, xarray, LRU, and writeback layouts. C also
retains xarray split and store operations, locks, memory-cgroup charging,
NUMA allocation, filesystem callbacks, statistics, and tracepoints. The
helper ABI is in ``include/linux/filemap-page-cache-rust.h``.

Test: Native, KASAN with lockdep, PREEMPT_RT with lockdep, and DEBUG_VFS
passed SMP1 and SMP4 with 14 of 14 cases. Fallback and C-only passed SMP1 and
SMP4 with 12 of 12 cases. Coverage includes injected insertion and charge
rollback, direct and high-level insertion, duplicate rejection, missing and
created lookup, nonblocking lock conflict, mmap unlock policy, order fallback,
large folios, dropbehind clearing, removal, and concurrent workers.

Native ``rust/kernel.o`` defines all five entries, while native
``mm/filemap.o`` defines none. Fallback and C-only ``mm/filemap.o`` retain
all five definitions. Native ``Module.symvers`` contains one ordinary export
and one GPL export. The three unexported names are absent.

External GPL and non-GPL modules linked the matching exports. Modpost
rejected a non-GPL use of the GPL-only symbol and both license classes
rejected the three unexported names. Disassembly shows native Rust
implementations for all five entries.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` complete the gate. Strict checkpatch reports the
new-file path warning and retained validation primitives.

Risk: A wrong reference or charge rollback can leak memory or free a cached
folio. A wrong xarray retry or removal order can deadlock, hide a duplicate
entry, or corrupt page-cache accounting.

Page-fault validation, dispatch, and completion
-----------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-page-fault-core`.

Rust directly defines ``handle_mm_fault()``.

Rust owns fault-flag validation, unshare and write checks, architecture access
rejection, VMA-lock retry-nowait rejection, user memory-cgroup entry and exit,
hugetlb and ordinary dispatch, droppable VMA OOM suppression, peaceful OOM
synchronization, lifecycle order, and completion accounting.

C retains VMA, fault, page-table, and architecture layouts. C also retains
VMA and mmap locks, task state, signals, memory-cgroup synchronization,
page-table traversal, architecture fault handlers, hugetlb handling, and
accounting primitives. The helper ABI is in
``include/linux/page-fault-core-rust.h``.

Test: Native, PREEMPT_RT with lockdep, and DEBUG_VFS passed SMP1 and SMP4 with
four of four cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with three of three cases. Coverage includes injected access and backend
failures, anonymous reads and writes, repeated faults, accounting, user-copy
integration, droppable OOM suppression, shared page-cache faults, lock
ownership, and concurrent users.

Native ``rust/kernel.o`` defines ``handle_mm_fault()``, while native
``mm/memory.o`` leaves it undefined. Fallback and C-only ``mm/memory.o``
define it. Native ``Module.symvers`` contains one GPL export.

External GPL and non-GPL modules distinguish the exported entry from the
non-exported internal ``__handle_mm_fault()`` implementation. Reverse
disassembly shows the Rust production entry and helper calls.

Risk: A wrong fault-flag or lock-ownership decision can expose private memory,
corrupt mmap locking, or leave memory-cgroup OOM state unbalanced.

Reverse-map insertion and removal
---------------------------------

Status: ``migrated``.

Evidence: :doc:`native-rmap-map-unmap`.

Rust directly defines ten entries. These are ``folio_move_anon_rmap()``,
``folio_add_anon_rmap_ptes()``, ``folio_add_anon_rmap_pmd()``,
``folio_add_new_anon_rmap()``, ``folio_add_file_rmap_ptes()``,
``folio_add_file_rmap_pmd()``, ``folio_add_file_rmap_pud()``,
``folio_remove_rmap_ptes()``, ``folio_remove_rmap_pmd()``, and
``folio_remove_rmap_pud()``.

Rust owns small and large folio mapcount transitions, entire-folio mapcounts,
first-mapping detection, exclusive-page publication, partial-map detection,
deferred-split publication, anonymous mapping moves, statistics order, mlock
order, and PTE, PMD, and PUD entry dispatch.

C retains page, folio, VMA, anon_vma, and page-table layouts. C also retains
mapcount atomics, flags, reference locks, page-table locks and TLB maintenance,
anonymous index and root operations, statistics, mlock, deferred split,
diagnostics, and the complete fallback. The helper ABI is in
``include/linux/rmap-rust.h``.

Test: Native passed SMP1 and SMP4 with six of six cases. Native with
transparent huge pages passed with seven of seven cases. Fallback and C-only
passed with five of five cases. Native with no page mapcount passed with seven
of seven cases. KASAN and PREEMPT_RT with lockdep passed with six of six cases.
Coverage includes anonymous and file mappings, PMD transitions, partial large
folios, deferred split, PTE through PUD failure injection, and concurrent
shared-page mapping.

Native ``rust/kernel.o`` defines all ten entries, while native ``mm/rmap.o``
defines none. Fallback and C-only ``mm/rmap.o`` define each entry. Native
``Module.symvers`` keeps the existing GPL exports and leaks no test symbol.

Risk: A wrong mapcount or exclusive-page transition can hide a live mapping,
expose private memory, misaccount THP state, or queue the wrong split work.

Anonymous page-fault preparation and publication
------------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-anon-page-fault`.

Rust directly defines ``__vmf_anon_prepare()`` and
``do_anonymous_page()``.

Rust owns VMA-lock preparation, anonymous VMA preparation, shared-mapping
rejection, page-table allocation order, zero-page selection, anonymous folio
allocation recovery, address alignment, PTE and range revalidation,
stable-address rejection, userfaultfd delivery selection, folio reference and
reverse-map order, LRU insertion, PTE publication, accounting, and failure
cleanup.

C retains fault, VMA, anon_vma, folio, page, and page-table layouts. C also
retains locks, folio allocation and charging, THP order selection, zero-page
and PTE construction, reverse mapping, LRU operations, TLB maintenance, MM
counters, statistics, userfaultfd callbacks, and the complete fallback. The
helper ABI is in ``include/linux/anon-page-fault-rust.h``.

Test: Native runs six cases. Fallback and C-only run four cases. Coverage
includes zero-page reads, private writes, repeated faults, shared SIGBUS,
stable-address SIGBUS, page-table and all production-stage failure injection,
userfaultfd missing-fault delivery, cross-layer PTE, mapcount, LRU, and MM
accounting, and four concurrent workers.

Native ``rust/kernel.o`` defines both entries, while native ``mm/memory.o``
defines neither. Fallback and C-only ``mm/memory.o`` define both. Native
``Module.symvers`` leaks no focused-test symbol.

Risk: A wrong lock, revalidation, or publication decision can expose private
memory, overwrite a concurrent mapping, deadlock on a PTE, or leak anonymous
memory.

File-backed page-fault dispatch and completion
----------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-file-page-fault`.

Rust directly defines ``finish_fault()`` and ``do_fault()``.

Rust owns read fault-around fallback, private COW preparation and rollback,
shared-write page-mkwrite dispatch, dirty-page publication, stable-address
checks, file-size and PMD fallback, PTE alignment, range revalidation,
folio-reference and MM-counter order, source and COW folio release, and
preallocated page-table cleanup.

C retains fault, VMA, file, mapping, page, folio, and page-table layouts. C
also retains locks, file callbacks, page-cache and copy operations, page-table
installation, reverse mapping, accounting, dirty-page throttling, TLB
maintenance, and the complete fallback. The helper ABI is in
``include/linux/file-page-fault-rust.h``.

Test: Native runs seven cases with shmem PMD mappings enabled. Fallback and
C-only run six behavior cases. Coverage includes read faults, private COW,
shared writes and file-data visibility, fault-around, PMD completion, PTE and
folio state, stable-address recovery, all 17 stage failures, and four
concurrent workers.

Native ``rust/kernel.o`` defines both entries, while native ``mm/memory.o``
defines neither. Fallback and C-only ``mm/memory.o`` define both. Native
``Module.symvers`` leaks no focused-test symbol.

Risk: A wrong mm lifetime, stable-address, PTE, reference, or counter decision
can expose private memory, overwrite a concurrent mapping, leak a folio, or
leave an invalid page-table lock.

Swap and migration page-fault state
-----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-swap-page-fault`.

Rust directly defines ``do_swap_page()``.

Rust owns swap-entry classification, migration and device handling,
swap-device and swap-cache acquisition, synchronous or readahead swapin
selection, folio locking, PTE revalidation, entry matching, hardware-poison
and KSM transitions, throttling, large-folio layout validation, exclusive and
userfaultfd policy, reverse-map and counter order, PTE publication,
swapcache release, COW fallback, and every rollback path.

C retains fault, VMA, swap-entry, swap-device, folio, page, and page-table
layouts. C also retains locks, swap I/O, page-table construction, reverse
mapping, architecture hooks, statistics, TLB maintenance, and the complete
fallback. The helper ABI is in ``include/linux/swap-page-fault-rust.h``.

Test: Native runs 13 cases. Fallback and C-only run two behavior cases and
skip the synthetic swapin cases. Coverage includes swap-cache hits and misses,
read write-back, non-exclusive COW, exclusive writes, order-1 large-folio
publication, large-layout fallback, user-visible data, PTE and folio state,
MM counters, deep failure injection, and four concurrent workers. KASAN and
PREEMPT_RT lockdep each pass 12 cases with one expected hardware-poison skip.

Native ``rust/kernel.o`` defines ``do_swap_page()`` and native ``mm/memory.o``
defines no copy. Fallback and C-only ``mm/memory.o`` define it. Native
``Module.symvers`` leaks no focused-test symbol.

Risk: A wrong entry, exclusivity, revalidation, or reference decision can
expose private memory, map a stale swap entry, leak a folio, or retain a
page-table lock.

Write-protect and copy-on-write page-fault state
------------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-write-protect-fault`.

Rust directly defines ``do_wp_page()``.

Rust owns userfaultfd write-protect delivery and clearing, deferred TLB flush
selection, shared and private dispatch, PFN and page callbacks, anonymous
folio reuse, unshare handling, COW preparation, allocation, copy, notifier
ordering, PTE revalidation, MM-counter rollback, reverse-map and PTE
publication, and every release path.

C retains fault, VMA, page, folio, page-table, and mmu-notifier layouts. C
also retains locks, allocation and copy operations, callback bodies, reverse
mapping, LRU insertion, accounting, PTE construction, TLB maintenance,
architecture hooks, and the complete fallback. The helper ABI is in
``include/linux/write-protect-fault-rust.h``.

Test: Native runs nine cases. Fallback and C-only run seven behavior cases.
Coverage includes private reuse, reuse-check COW, unshare, real fork COW and
data isolation, file COW, shared page and PFN callbacks, synchronous and
asynchronous userfaultfd, deferred TLB failure, reversible COW failures, MM
counter rollback, user-visible data, and four concurrent writers. KASAN and
PREEMPT_RT lockdep each pass all nine cases.

Native ``rust/kernel.o`` defines ``do_wp_page()`` and native ``mm/memory.o``
defines no copy. Fallback and C-only ``mm/memory.o`` define it. Native
``Module.symvers`` leaks no focused-test symbol.

Risk: A wrong exclusivity, unshare, userfaultfd, PTE, reverse-map, or
counter-rollback decision can expose private memory, bypass notification,
publish a stale mapping, reuse an old page early, or corrupt mm RSS state.

Reclaim LRU folio isolation
---------------------------

Status: ``migrated``.

Evidence: :doc:`native-reclaim-folio-scan`.

Rust directly defines ``isolate_lru_folios()``.

Rust owns the scan budget, zone filtering, bounded skip list, skip-list
reinsertion, trace and vmstat values, LRU and mapping checks, temporary folio
reference acquisition, LRU removal, reference rollback, per-zone taken
counts, scanned-page result, and final LRU-size update.

C retains LRU, folio, zone, scan-control, and list layouts. C also retains the
LRU lock, folio flags and references, list operations, vmstat events, trace
points, LRU accounting, and the complete fallback. The helper ABI is in
``include/linux/reclaim-folio-scan-rust.h``.

Test: Native runs six cases. Fallback and C-only run five behavior cases.
Coverage includes order-zero isolation, complete order-one scan accounting,
zone skip and reinsertion, mapped-folio policy, five failure points, and four
concurrent isolators. KASAN and PREEMPT_RT lockdep pass all applicable cases.

Native ``rust/kernel.o`` defines ``isolate_lru_folios()`` and native
``mm/vmscan.o`` leaves it undefined. Fallback and C-only ``mm/vmscan.o``
define it. Native ``Module.symvers`` contains no reclaim-scan helper symbol.
The two focused-test counters are GPL-only and test-gated.

Risk: A wrong taken-page, scan, LRU flag, or reference decision can stall
reclaim, skip a folio twice, leak isolation state, or corrupt an LRU list.

Folio migration
---------------

Status: ``migrated``.

Evidence: :doc:`native-folio-migration`.

Rust directly defines ``migrate_pages()``.

Rust owns huge and ordinary folio retry passes, batch limits and list
partitioning, synchronous retries, source and destination lock policy,
writeback and ``PF_MEMALLOC`` rejection, reverse-map unmap selection,
``anon_vma`` lifetime, destination migration-info encoding, deferred-split
restoration, LRU and PTE publication order, failure rollback, source cleanup,
all migration counters, trace arguments, and final list repair.

C retains page, folio, list, ``anon_vma``, address-space, page-table, and
callback layouts. C also retains locks, flags, references, reverse-map and
migration-PTE transactions, allocation and filesystem move callbacks,
writeback waits, hugetlb mapping serialization, vmstat and trace-point
delivery, diagnostics, and the complete fallback. The helper ABI is in
``include/linux/folio-migration-rust.h``.

Test: Native runs seven cases. Fallback and C-only run four behavior cases.
Coverage includes empty lists, real anonymous mappings, synchronous and
asynchronous migration, source-lock retry, destination-allocation rollback,
move and PTE rollback, data preservation, and four concurrent migrations.
Native KASAN and PREEMPT_RT lockdep runs passed all seven cases at SMP1 and
SMP4. Every focused boot reported no failed case, BUG, warning, KASAN
report, lockdep complaint, or Oops. Native, fallback, and C-only production
boots reached the expected missing-root-filesystem panic.

Native ``rust/kernel.o`` defines ``migrate_pages()`` and native
``mm/migrate.o`` leaves it undefined. Fallback and C-only ``mm/migrate.o``
define it. Native ``vmlinux.symvers`` contains no
``rust_helper_folio_mig_*`` symbol. The three focused-test entry points are
GPL-only and test-gated.

Risk: A wrong move or rollback decision can free a mapped folio, restore a
migration entry to the wrong destination, lose deferred-split state, leak
references, corrupt a failure list, or publish incorrect migration
statistics.

Page-fragment allocation and recycling
--------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-page-frag-lifecycle`.

Rust directly defines ``page_frag_cache_drain()``,
``__page_frag_cache_drain()``, ``__page_frag_alloc_align()``, and
``page_frag_free()``.

Rust owns refill state, pressure-safe high-order allocation, order-zero
fallback, encoded page state, reference-bias transitions, alignment, capacity
checks, drain, fragment release, and final frozen-page release.

C retains page, task, cache, and direct-map layouts. C also retains address
translation, page references, allocation, frozen-page release, NUMA selection,
and ordinary export metadata. The helper ABI is in
``include/linux/page-frag-lifecycle-rust.h``.

Test: Native, PREEMPT_RT with lockdep, and DEBUG_VFS passed SMP1 and SMP4 with
six of six cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and SMP4
with five of five cases. Coverage includes aligned reuse, reference decrement,
refill, drain, oversized rejection, complete allocation failure, high-order
fallback, task-scoped failure injection, and concurrent independent caches.

Native ``rust/kernel.o`` defines all four entries, while native
``mm/page_frag_cache.o`` defines none. Fallback and C-only
``mm/page_frag_cache.o`` retain all four definitions. Native
``Module.symvers`` contains four ordinary exports.

External GPL and non-GPL modules linked all four ordinary exports. Both
license classes rejected an unexported allocation helper. Reverse disassembly
shows the Rust production paths.

Risk: A wrong reference bias can free a live fragment or leak a page. A wrong
offset or fallback decision can overlap allocations or hide allocator failure.

Page-pool creation, allocation, and destruction
-----------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-page-pool-lifecycle`.

Rust directly defines ``page_pool_create_percpu()``, ``page_pool_create()``,
``page_pool_alloc_netmems()``, ``page_pool_alloc_pages()``,
``page_pool_put_unrefed_netmem()``, ``page_pool_put_unrefed_page()``,
``page_pool_put_netmem_bulk()``, ``page_pool_alloc_frag_netmem()``,
``page_pool_alloc_frag()``, ``page_pool_enable_direct_recycling()``,
``page_pool_disable_direct_recycling()``, ``page_pool_destroy()``, and
``page_pool_update_nid()``.

Rust owns parameter validation, initialization rollback, ring-size policy,
allocation-cache refill, NUMA waivers, bulk and high-order allocation, DMA
failure handling, object association, recycle selection, fragments,
direct-recycling control, user-count transitions, delayed destruction, and
NUMA cache flushing.

C retains page-pool, page, NAPI, work, and XDP memory layouts. C also retains
page allocation and references, DMA operations, memory-provider callbacks,
locks, reference counters, ptr_ring and XArray storage, delayed work,
statistics, traces, netlink, and ordinary export metadata. The helper ABI is in
``include/linux/page-pool-lifecycle-rust.h``.

Test: Native, PREEMPT_RT with lockdep and ``PROVE_LOCKING``, and DEBUG_VFS with
PREEMPT_RT passed SMP1 and SMP4 with eleven of eleven cases. Fallback, C-only,
and KASAN with lockdep passed SMP1 and SMP4 with ten of ten cases. Coverage
includes create and rollback, invalid parameters, high-order and bulk
allocation, ring and direct recycling, fragments, NUMA cache flushing,
injected failures, concurrent pools, and delayed destruction.

Native ``rust/kernel.o`` defines all thirteen entries, while native
``net/core/page_pool.o`` defines none. Fallback and C-only
``net/core/page_pool.o`` retain all thirteen definitions. Native
``Module.symvers`` contains thirteen ordinary exports and no private exports.

External GPL and non-GPL modules linked all thirteen ordinary exports. Both
license classes rejected the five internal entries. Reverse disassembly shows
the Rust allocation, recycle, destroy, and NUMA-update paths.

Risk: A wrong hold and release transition can free a live pool or leak its
resources. A wrong reference, provider, cache, ring, or DMA decision can
double-free an allocation or unmap a page during device access.

BIO allocation, chaining, submission, and completion
----------------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-bio-block-lifecycle`.

Rust directly defines ``bio_uninit()``, ``bio_init()``, ``bio_reset()``,
``bio_chain()``, ``bio_alloc_bioset()``, ``bio_kmalloc()``, ``bio_put()``,
``bio_alloc_clone()``, ``bio_init_clone()``, ``submit_bio_wait()``,
``bio_endio()``, ``bio_split()``, ``submit_bio_noacct()``, ``submit_bio()``,
``bio_reuse()``, ``blk_next_bio()``, ``bio_await()``, and ``bio_trim()``.

Rust owns allocation-cache admission and fallback, allocation rollback, BIO
initialization and protocol cleanup, reference transitions, clone and chain
state, synchronous completions, validation and dispatch decisions, split and
trim arithmetic, and final release selection.

C retains BIO, bvec, BIO-set, request, and completion layouts. C also retains
slab and mempool operations, per-CPU cache storage, atomics and context state,
device and queue predicates, cgroup and protocol operations, tracing,
accounting, throttling, recursive collection, and driver dispatch. The helper
ABI is in ``include/linux/bio-block-lifecycle-rust.h``.

Test: Native, PREEMPT_RT with lockdep, and DEBUG_VFS with PREEMPT_RT passed
SMP1 and SMP4 with ten of ten cases. Fallback, C-only, and KASAN with lockdep
passed SMP1 and SMP4 with eight of eight cases. Coverage includes allocation
sizes and rollback, initialization, reuse, cloning, chain completion, stack
await, split and trim, loop-driver submission, injected failures, and four
concurrent cache workers.

Native ``rust/kernel.o`` defines all eighteen exported entries and the three
internal entries. Native ``block/bio.o`` and ``block/blk-core.o`` define none.
Fallback and C-only objects retain all eighteen production entries. Native
``Module.symvers`` contains fourteen ordinary exports, four GPL exports, and
no private exports.

External GPL and non-GPL modules linked the expected public entries. Both
license classes rejected ``bio_free()``, ``bio_chain_and_submit()``, and
``bio_submit_or_kill()``. Reverse disassembly shows the Rust allocation,
completion, validation, and dispatch paths.

Risk: A wrong allocation or reference transition can leak or double-free a
BIO. A wrong chain or callback decision can complete a parent early or after
its storage is gone. A wrong validation or dispatch predicate can submit an
invalid operation or reject a supported one.

Network-device allocation, registration, and teardown
-----------------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-netdev-lifecycle`.

Rust directly defines ``alloc_netdev_mqs()``, ``free_netdev()``,
``register_netdevice()``, ``register_netdev()``,
``unregister_netdevice_queue()``, ``unregister_netdevice_many()``,
``unregister_netdev()``, and ``alloc_netdev_dummy()``. Rust also defines the
unexported ``unregister_netdevice_many_notify()`` entry.

Rust owns allocation and setup rollback, queue validation, registration
validation and retry order, name and interface-index reservation, default
feature preparation, notifier phases, state transitions, close and teardown
ordering, multi-device unregister phases, registered-reference handoff, and
final release selection.

C retains network-device, queue, namespace, kobject, notifier, and callback
layouts. C also retains RTNL and device locks, queue and per-CPU storage,
driver and notifier callbacks, sysfs and netlink operations, address and RSS
state, BPF and XDP operations, scheduler state, and ordinary primitives. The
helper ABI is in ``include/linux/netdev-lifecycle-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with ten of ten cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with seven of seven cases. Coverage includes allocation and release,
queue rejection, dummy devices, duplicate names, registration rollback,
batch unregister, injected failures, and four concurrent workers.

Native ``rust/kernel.o`` defines all eight exported entries and the internal
notify entry. Native ``net/core/dev.o`` defines none. Fallback and C-only
objects retain all eight production entries. Native ``Module.symvers``
contains seven ordinary exports, one GPL export, and no private exports.

External GPL and non-GPL modules linked the expected public entries. Both
license classes rejected ``unregister_netdevice_many_notify()``. Reverse
disassembly shows the Rust allocation, registration, unregistration, and
release paths. Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff
--check`` pass. Strict checkpatch reports only retained fatal checks, export
metadata placement, and its file-maintainer heuristic. It reports no errors or
style checks.

Risk: A wrong allocation or registration rollback can publish a partially
initialized device or leak embedded state. A wrong unregister or final-release
phase can free a device while a driver, notifier, XDP path, or receive queue
still uses it.

NAPI registration, scheduling, and completion
---------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-napi-lifecycle`.

Rust directly defines ``__napi_schedule()``, ``napi_schedule_prep()``,
``__napi_schedule_irqoff()``, ``napi_complete_done()``,
``netif_napi_add_weight_locked()``, ``napi_disable_locked()``,
``napi_disable()``, ``napi_enable_locked()``, ``napi_enable()``, and
``__netif_napi_del_locked()``. Rust also defines the unexported
``__napi_poll()`` entry.

Rust owns registered, scheduled, missed, disabled, and threaded state
transitions. It also owns deferred-interrupt and GRO timeout policy,
completion, reschedule, enable and disable waits, budget checks, busy-poll
selection, repoll, configuration save and restore, kthread rollback, and
teardown order.

C retains NAPI, softnet, GRO, timer, interrupt, kthread, and network-device
layouts. C also retains atomics, local IRQ state, per-CPU poll lists, locks,
NAPI ID hashes, timers, GRO and frag primitives, IRQ affinity, kthread
creation, driver callbacks, and ordinary export metadata. The helper ABI is in
``include/linux/napi-lifecycle-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with seven of seven cases. Fallback, C-only, and KASAN with lockdep passed SMP1
and SMP4 with six of six cases. Coverage includes state transitions,
schedule and completion, registered-device integration, threaded polling,
persistent configuration, four concurrent schedulers, and injected kthread
rollback.

Native ``rust/kernel.o`` defines all ten exports and the internal poll entry.
Native ``net/core/dev.o`` defines none. Fallback and C-only objects retain all
ten exports and a local poll implementation. Native ``Module.symvers``
contains ten ordinary exports and no private exports.

External GPL and non-GPL modules linked all ten public entries. Both license
classes rejected ``__napi_poll()``. Reverse disassembly shows the Rust state,
completion, registration, teardown, and poll-policy paths. Rustfmt, Clippy,
Rustdoc, focused Sphinx, and ``git diff --check`` pass. Strict checkpatch
reports only retained fatal checks, export metadata placement, and its
file-maintainer heuristic. It reports no errors or style checks.

Risk: A wrong scheduled or missed transition can lose receive work or run two
pollers on one NAPI. A wrong completion or disable transition can free a NAPI
instance while the softirq path or kthread still uses it.

Network receive backlog and protocol dispatch
---------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-network-rx-dispatch`.

Rust directly defines ``__netif_rx()``, ``netif_rx()``,
``netif_receive_skb_core()``, ``netif_receive_skb()``, and
``netif_receive_skb_list()`` with ordinary exports. It defines
``netdev_is_rx_handler_busy()``, ``netdev_rx_handler_register()``, and
``netdev_rx_handler_unregister()`` with GPL exports. Rust also defines the
unexported ``netif_rx_internal()``, ``__netif_receive_skb_core()``,
``__netif_receive_skb()``, and ``netif_receive_skb_list_internal()`` entries.

Rust owns RPS and backlog selection, PFMEMALLOC isolation, generic XDP
routing, ingress retry, VLAN handling, RX-handler lifetime and results,
packet-type and protocol matching, single and list delivery, drop reasons,
receive counters, and final skb ownership.

C retains skb, packet-type, network-device, softnet, RPS, GRO, VLAN,
netfilter, traffic-control, and protocol callback layouts. C also retains RCU,
per-CPU queues, locks, skb and list primitives, callbacks, timestamps,
tracing, statistics, firewalls, traffic control, XDP execution, network grace
periods, and export metadata. The helper ABI is in
``include/linux/network-rx-dispatch-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with fourteen of fourteen cases. Fallback, C-only, and KASAN with lockdep
passed SMP1 and SMP4 with twelve of twelve cases. Coverage includes
registration, exact, consumed, another-round and normal handler results,
wildcard and device-specific delivery, list delivery, hardware and payload
VLAN tags, classify bypass, PFMEMALLOC isolation, missing protocol drops,
four concurrent workers, a real backlog path, and injected failures.

Native ``rust/kernel.o`` defines all twelve entries. Native
``net/core/dev.o`` defines none. Fallback and C-only objects retain the nine
externally visible production entries. Native ``Module.symvers`` contains
five ordinary exports, three GPL exports, and no private exports.

An external GPL module linked all eight public entries. An external
proprietary module linked the five ordinary entries. Both license classes
rejected each of the four internal entries. Reverse disassembly shows the Rust
backlog, XDP, ingress, VLAN, handler, protocol, and list policy paths.
Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass.
Strict checkpatch reports only the retained fatal handler-result check. It
reports no introduced errors or style defects.

Risk: A wrong backlog or handler transition can lose or duplicate receive
ownership. A wrong VLAN, ingress, PFMEMALLOC, or protocol decision can recurse,
escape isolation, deliver to the wrong device, or free an skb twice.

Network transmit queues and qdisc policy
----------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-network-tx-qdisc`.

Rust directly defines ``dev_pick_tx_zero()``, ``sk_tx_queue_get()``,
``netdev_pick_tx()``, ``__dev_queue_xmit()``, ``__dev_direct_xmit()``,
``qdisc_create_dflt()``, and ``qdisc_reset()`` with ordinary exports. It
defines ``validate_xmit_skb_list()`` with a GPL export. Rust also defines the
unexported ``netdev_core_pick_tx()``, ``__dev_xmit_skb()``,
``sch_direct_xmit()``, ``dequeue_skb()``, ``qdisc_restart()``,
``__qdisc_run()``, and ``qdisc_alloc()`` entries.

Rust owns packet priority and drop-reason preparation, egress sequencing, XPS
and socket transmit selection, queue clamping, noqueue recursion and stop
handling, lockless and locked qdisc bypass, deferred-list draining, child
qdisc batching, driver busy requeue, transmit budgets, qdisc allocation
rollback, default creation, reset ordering, and final drop ownership.

C retains skb, Qdisc, transmit-queue, XPS, socket, child-qdisc, and statistics
layouts. C also retains RTNL, RCU, bottom-half context, spinlocks, skb and
llist primitives, allocation, callbacks, tracing, traffic control, netfilter,
XDP, XFRM, checksum, GSO, VLAN, driver transmit, and export metadata. The
helper ABI is in ``include/linux/network-tx-qdisc-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with ten of ten cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with eight of eight cases. Coverage includes multi-queue selection,
qdisc creation and reset, noqueue and qdisc transmission, stopped queues,
driver busy retry, direct transmit, byte and packet budget batching, injected
allocation failures, and four concurrent workers.

Native ``rust/kernel.o`` defines all fifteen entries. Native
``net/core/dev.o`` and ``net/sched/sch_generic.o`` define none. Fallback and
C-only objects retain the eight externally visible production entries and
their local transmit policy. Native ``Module.symvers`` contains seven ordinary
exports, one GPL export, and no private exports.

An external GPL module links all eight public entries. An external proprietary
module links the seven ordinary entries. Both license classes reject each of
the seven internal entries. Reverse disassembly shows the Rust priority,
selection, egress, bypass, deferred-drain, batch, retry, budget, allocation,
and reset paths.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass. The
``W=1`` build compiled the package files and stopped on an unrelated existing
proc-sysctl warning. Strict checkpatch reports no errors or checks and only two
reviewed warnings for conditional C export metadata and the encoded
``sender_cpu`` sentinel.

Risk: A wrong queue or bypass decision can reorder or stall transmission. A
wrong deferred, stopped, busy, or budget transition can lose an skb, run a
qdisc concurrently, starve a queue, or free an skb while the driver owns it.

Route-destination and neighbour lifecycle
-----------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-route-neigh-lifecycle`.

Rust directly defines ``dst_init()``, ``dst_alloc()``, ``dst_dev_put()``,
``dst_release()``, ``dst_release_immediate()``, ``neigh_lookup()``,
``neigh_destroy()``, ``__neigh_event_send()``, and
``neigh_resolve_output()`` with ordinary exports.

Rust owns destination initialization and GC admission, counting, final
reference ordering, recursive destruction, route blackhole transition,
neighbour hash lookup and reference acquisition, dead-entry destruction,
unresolved event transitions, queue limits, immediate probes, recent-use
updates, header failure, and output retry.

C retains destination and neighbour layouts, protocol hash and key callbacks,
locks, RCU, timers, memory barriers, slab allocation, per-CPU statistics, skb
queues, device callbacks, hardware headers, and export metadata. The helper ABI
is in ``include/linux/route-neigh-lifecycle-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with eight of eight cases. Fallback, C-only, and KASAN with lockdep passed SMP1
and SMP4 with seven of seven cases. Coverage includes destination counts and
release, device detachment, RCU destruction, failure injection, ARP lookup,
unresolved transition, output transmit, and four concurrent lookup workers.

Native ``rust/kernel.o`` defines all nine entries. Native ``net/core/dst.o``
and ``net/core/neighbour.o`` define none. Native ``Module.symvers`` contains
nine ordinary exports and no private exports. GPL and proprietary external
modules link all nine public entries. Both classes reject the internal destroy
symbols. Reverse disassembly shows the allocation, release, lookup, event,
queue, and output paths.

The ``W=1`` build compiled the package files and stopped on the unrelated
existing proc-sysctl unused-variable error. Rustfmt, Clippy, Rustdoc, focused
Sphinx, strict checkpatch, and ``git diff --check`` complete the static gate.
Strict checkpatch reports only the reviewed new-file warning after the
MAINTAINERS update.

Risk: A wrong destination reference transition can free live route state or
leak a device, metadata, or XFRM child. A wrong neighbour lookup or event
transition can return an unreferenced entry, lose an unresolved skb, exceed a
queue limit, or free state still owned by a timer or device callback.

UDP socket and datagram flow
----------------------------

Status: ``migrated``.

Evidence: :doc:`native-udp-core`.

Rust directly defines ``udp_lib_get_port()``, ``udp4_hash4()``,
``__udp4_lib_lookup()``, ``udp4_lib_lookup_skb()``,
``udp_sk_rx_dst_set()``, ``__udp_enqueue_schedule_skb()``,
``udp_skb_destructor()``, ``udp_destruct_common()``,
``__skb_recv_udp()``, and ``udp_rcv()``. It also defines
``udp4_lib_lookup()`` when IPv4 TPROXY or socket netfilter support is enabled.
``__skb_recv_udp()`` and ``__udp4_lib_lookup()`` retain ordinary and GPL
exports. The conditional lookup retains its GPL export. The other entries
remain internal.

Rust owns randomized and explicit port allocation, primary and secondary
conflict checks, publication rollback, connected-socket hashing, four-tuple and
reuseport lookup fallback, receive-buffer admission, admission-triggered
condensing, producer identity and batch publication, forwarding allocation,
drop batching, wakeups, socket queue purge, receive-memory release,
nonblocking and blocking receive retries, timeout handling, packet validation,
socket stealing, checksum recovery, and unicast, multicast, and no-socket
dispatch.

C retains socket, UDP table, producer queue, receive queue, skb, route, and
network namespace layouts. C also retains hash and scoring functions, locks,
RCU, llist operations, memory scheduling, reuseport BPF, checksum, XFRM,
netfilter, ICMP, SNMP, destroy callbacks, and export metadata. The helper ABI
is in ``include/linux/udp-core-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with eight of eight cases. Fallback, C-only, and KASAN with lockdep passed SMP1
and SMP4 with seven of seven cases. A PREEMPT_RT build with IPv4 TPROXY and
socket netfilter also passed eight of eight and exercised the conditional GPL
lookup entry. Coverage includes port admission, lookup, producer accounting,
receive limits, failure injection, destruction, constructed IPv4/UDP protocol
dispatch, and four concurrent lookup workers.

Native ``rust/kernel.o`` defines every unconditional entry. Native
``net/ipv4/udp.o`` defines none. Fallback and C-only objects retain the C
implementation. Native exports contain one ordinary and one GPL lookup entry.
The netfilter build adds the conditional GPL lookup. External GPL and
proprietary probes confirm export classes and reject every internal entry.
Reverse disassembly shows all policy branches described above.

Rustfmt, Rustfmt check, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass. The ``W=1`` build compiles the package objects and
stops on the unrelated existing proc-sysctl unused variable.

Risk: A wrong port or tuple decision can deliver to the wrong socket. A wrong
receive charge can exceed a memory limit or leak forwarding credit. A wrong
producer or receive transition can reorder, lose, double-free, or block a
datagram. A wrong dispatch transition can bypass security or checksum policy.

TCP connection and request state
--------------------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-connection-core`.

Rust directly defines ``tcp_v4_connect()``, ``tcp_v4_conn_request()``,
``tcp_openreq_init_rwin()``, ``tcp_v4_do_rcv()``, ``tcp_v4_init_sock()``, and
``tcp_v4_destroy_sock()``. All six entries remain internal.

Rust owns outbound address and route validation, source and destination
publication, connect hashing and selected-port route replacement, sequence and
identifier initialization, deferred Fast Open return, and every connection
rollback transition. Rust also owns SYN request route admission, request
receive-window negotiation, established and listener receive dispatch,
checksum and reset recovery, and final socket cleanup order.

C retains socket, TCP, request, route, timer, and skb layouts. C also retains
route, hash, port, Fast Open, congestion-control, upper-layer protocol,
receive-state, reset, cookie, packet transmission, tracing, statistics, and
export metadata. The helper ABI is in
``include/linux/tcp-connection-rust.h``.

Test: Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4
with fourteen of fourteen cases. Fallback, C-only, and KASAN with lockdep passed
SMP1 and SMP4 with eight of eight cases. Coverage includes socket lifecycle,
connect validation and rollback, request admission, request window selection,
listener receive dispatch, IPv4 protocol delivery, checksum recovery, failure
injection, and four concurrent workers.

Native ``rust/kernel.o`` defines all six entries. Native
``net/ipv4/tcp_ipv4.o`` and ``net/ipv4/tcp_minisocks.o`` define none. Fallback
and C-only objects retain the original implementations. Native
``Module.symvers`` contains no export for a migrated entry. GPL and
proprietary modules reject all six internal symbols. Reverse disassembly shows
the connection, request-window, receive-dispatch, and teardown policy paths.

Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass. Strict checkpatch reports only the retained Fast
Open invariant. The ``W=1`` build compiles the package objects.

Risk: A wrong connect transition can leak a route or publish invalid socket
state. A wrong request-window transition can advertise an invalid window. A
wrong receive transition can bypass checksum or reset policy. A wrong destroy
order can retain timers, queues, protocol state, or bind references.

IPv4 TCP receive entry
----------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-v4-receive`.

Rust directly defines the internal ``tcp_v4_rcv()`` entry. Rust owns packet
admission, header validation, lookup dispatch, request-socket migration and
restart, time-wait SYN recall, receive policy order, netfilter and filter
recovery, listener and established dispatch, backlog selection, and every
socket and skb reference release path.

C retains packet, socket, request, time-wait, route, and timer layouts. C also
retains lookup, request, child-process, time-wait, cookie, checksum, XFRM,
authentication, filter, lock, RCU, reset, statistics, tracing, and packet
transmission primitives. The helper ABI is in
``include/linux/tcp-v4-receive-rust.h``.

Owner: ``include/linux/tcp-v4-receive-rust.h``,
``net/ipv4/tcp_ipv4.c``, ``net/ipv4/af_inet.c``,
``rust/kernel/tcp_v4_receive.rs``, and ``rust/Makefile``.

Test: Native PREEMPT_RT, KASAN, and lockdep passed SMP1 and SMP4 with eight of
eight cases. Fallback and C-only passed seven of seven cases. Coverage
includes host rejection, malformed headers, checksum failure, no-socket
reset, real listener dispatch, request retransmission, process failure
injection, and four concurrent receives. The full native KUnit run passed 206
cases with one skip and no failures.

Native ``rust/kernel.o`` defines ``tcp_v4_rcv()``.
``net/ipv4/af_inet.o`` contains an absolute relocation to the Rust definition
for its protocol handler table. Fallback and C-only
``net/ipv4/tcp_ipv4.o`` objects retain the complete C entry.
``Module.symvers`` contains no export for the internal migrated symbol. GPL
and proprietary modules reject the entry.

Risk: A wrong reference transition can retain a listener or free a request
socket early. A wrong request restart can discard a child handshake. A wrong
time-wait transition can kill or leak a connection. A wrong backlog
transition can double-free or reorder a segment.

Exit condition: Rust owns compatible skb, socket, request, and time-wait
state plus lookup, policy, backlog, callback, statistics, trace, and public
handler metadata without shared C receive-entry policy.

TCP established receive input
-----------------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-established-input`.

Rust directly defines the internal ``tcp_rcv_established()`` entry. Rust owns
header prediction, pure-ACK and data fast paths, slow-path admission,
timestamp recovery, checksum recovery, PAWS and sequence validation dispatch,
ACK and urgent-data ordering, receive-queue admission, skb coalescing release,
and every final drop transition.

C retains socket, skb, TCP option, and control-block layouts. C also retains
ACK processing, data queue algorithms, PAWS and sequence validation, RTT,
ECN, checksum, timestamp, queue, lock, timer, trace, statistics, and packet
transmission primitives. The helper ABI is in
``include/linux/tcp-established-input-rust.h``.

Owner: ``include/linux/tcp-established-input-rust.h``,
``net/ipv4/tcp_input.c``, ``rust/kernel/tcp_established_input.rs``, and
``rust/Makefile``.

Test: Native PREEMPT_RT, KASAN, and lockdep passed SMP1 and SMP4 with eight of
eight cases. Fallback and C-only passed seven of seven cases. Coverage
includes predicted pure-ACK and data paths, real checksum failure, invalid
flags, shortened headers, slow-path ACK processing, fast-path failure
injection, and four concurrent receives.

Native ``rust/kernel.o`` defines ``tcp_rcv_established()``. Native
``net/ipv4/tcp_input.o`` does not define the entry. Fallback and C-only
``net/ipv4/tcp_input.o`` objects retain the complete C entry.
``Module.symvers`` contains no export for the internal migrated symbol. GPL
and proprietary modules reject the entry.

Risk: A wrong prediction can bypass state validation. A wrong timestamp or
checksum decision can process corrupt state. A wrong queue transition can
double-free a coalesced skb or lose payload.

Exit condition: Rust owns compatible TCP receive options, sequence, window,
socket-memory, skb, and queue state plus ACK, validation, checksum, timestamp,
RTT, trace, and statistics primitives without shared C established-entry
policy.

TCP state receive input
-----------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-state-input`.

Rust directly defines the internal ``tcp_rcv_state_process()`` entry. Rust owns
state dispatch, listener and SYN-SENT admission, Fast Open rejection,
slow-path validation order, ACK error classification, SYN-RECEIVED
establishment, FIN-WAIT transitions, CLOSING and LAST-ACK completion,
urgent-data ordering, receive-queue admission, final send checks, and every
consume, drop, or return transition.

C retains socket, skb, TCP option, request, child, and timer layouts. C also
retains listener request, SYN-SENT, Fast Open, ACK, PAWS, authentication,
timers, time-wait, metrics, congestion control, MPTCP, urgent-data,
receive-queue, lock, trace, statistics, callback, and packet transmission
algorithms. The helper ABI is in
``include/linux/tcp-state-input-rust.h``.

Owner: ``include/linux/tcp-state-input-rust.h``,
``net/ipv4/tcp_input.c``, ``rust/kernel/tcp_state_input.rs``, and
``rust/Makefile``.

Test: Native PREEMPT_RT, KASAN, and lockdep passed SMP1 and SMP4 with nine of
nine cases. Fallback and C-only passed eight of eight cases. Coverage includes
CLOSE drop, listener ACK and RST rejection, real listener SYN request, invalid
SYN-SENT ACK, FIN-WAIT-1 data, ESTABLISHED data, failure injection, and four
concurrent receives. The full native KUnit run passed 223 cases with one skip
and no failures.

Native ``rust/kernel.o`` defines ``tcp_rcv_state_process()``. Native
``net/ipv4/tcp_input.o`` does not define the entry. Fallback and C-only
``net/ipv4/tcp_input.o`` objects retain the complete C entry.
``Module.symvers`` contains no export for the internal migrated symbol. GPL
and proprietary modules reject the entry.

Risk: A wrong ACK or state decision can reset a valid socket or publish an
incomplete handshake. A wrong FIN transition can leak a timer or destroy a
live socket. A wrong queue transition can double-free an skb or lose payload.

Exit condition: Rust owns compatible TCP socket, request, timer, sequence,
window, option, skb, and queue state plus ACK, PAWS, authentication,
time-wait, metrics, MPTCP, trace, and statistics integration without shared C
state-input policy.

Slab cache lifecycle
--------------------

Status: ``migrated``.

Evidence: :doc:`native-slab-cache-lifecycle`.

Rust directly defines ``__kmem_cache_create_args()``, ``kmem_cache_destroy()``,
and ``kmem_cache_shrink()`` with their original ordinary exports.

Rust owns debug-flag admission, sheaf no-merge selection, duplicate and size
validation, permitted flags, memory-cgroup accounting eligibility, usercopy
fallback, custom free-pointer checks, hardware and explicit alignment,
merge-compatible cache selection, alias geometry, name allocation rollback,
cache construction rollback, fatal and warning policy, reference destruction,
KASAN and RCU barrier ordering, cache publication, unlink policy, and shrink
entry selection.

C retains slab page, freelist, per-CPU sheaf, cache metadata, sysfs, KASAN, RCU,
locking, debugging, and backend allocation layouts and primitives. The helper
ABI is in ``include/linux/slab-cache-lifecycle-rust.h``.

Test: Native with lockdep, PREEMPT_RT with lockdep, and DEBUG_VFS with
PREEMPT_RT passed SMP1 and SMP4 with ten of ten cases. Fallback, C-only, and
KASAN with lockdep passed SMP1 and SMP4 with seven of seven cases. A Native
DEBUG_VM build passed SMP1 and SMP4 with eleven of eleven cases. Coverage
includes normal creation, independent and constructor cache selection, cache
merging, alias reference retention, hardware and explicit alignment, invalid
flags and free-pointer rejection, failure injection, shrink recovery, and four
concurrent workers.

Native ``rust/kernel.o`` defines all three entries. Native
``mm/slab_common.o`` defines none. Fallback and C-only objects retain all three
implementations. Native and fallback ``Module.symvers`` files preserve three
ordinary exports. External GPL and proprietary modules link all three entries.
Reverse disassembly shows the admission, merge, alias, rollback, destruction,
barrier, and shrink helper calls in the Rust object.

Risk: A wrong admission, merge, or rollback decision can publish an invalid
cache, alias incompatible caches, or leak a name or metadata object. A wrong
reference transition can free a live cache, retain an unreachable cache, or
release slab pages too early. A wrong shrink or barrier order can reclaim a
page still owned by KASAN, RCU, deferred work, or a caller.

Slab object allocation
----------------------

Status: ``migrated``.

Evidence: :doc:`native-slab-object-alloc`.

Rust directly defines ``kmem_cache_alloc_noprof()``,
``kmem_cache_alloc_lru_noprof()``, ``kmem_cache_alloc_node_noprof()``,
``__kmalloc_noprof()``, ``__kmalloc_node_noprof()``,
``__kmalloc_cache_noprof()``, and ``__kmalloc_cache_node_noprof()`` with their
original ordinary exports.

Rust owns zero-size and large-allocation selection, default allocation policy,
general cache selection, per-cache and explicit-cache dispatch, caller
propagation, trace and KASAN ordering, partitioned-cache token propagation,
kmalloc bucket propagation, and task-scoped failure injection.

C retains SLUB freelists, slabs, per-CPU caches, sheaves, cache and bucket
tables, KFENCE, pre- and post-allocation hooks, memory-cgroup accounting, large
page allocation, KASAN, tracing, architecture allocation primitives, and
export metadata. The helper ABI is in
``include/linux/slab-object-alloc-rust.h``.

Test: Native, PREEMPT_RT, DEBUG_VFS with PREEMPT_RT, and DEBUG_VM with Native
Rust passed SMP1 and SMP4 with eight of eight cases. Fallback, C-only, and KASAN
with lockdep passed SMP1 and SMP4 with six of six cases. A Native build with
partitioned caches and slab buckets passed SMP1 and SMP4 with nine of nine
allocation cases and thirteen of thirteen kobject cases. Coverage includes
per-cache, LRU, node, dynamic kmalloc, large, zero-size, explicit-cache,
bucket-backed, caller propagation, failure injection, shrink and destruction,
and four concurrent workers.

Native ``rust/kernel.o`` defines all seven entries. Native ``mm/slub.o``
defines none. Fallback and C-only objects retain all seven implementations.
Native and fallback ``Module.symvers`` files preserve seven ordinary exports.
External GPL and proprietary modules link all seven entries. Object builds pass
all four combinations of partitioned caches and slab buckets. Reverse
disassembly shows the admission, caller, selection, tracing, KASAN, and backend
helper calls in the Rust object.

Risk: A wrong threshold can select the page allocator for a cache-sized object
or a slab cache for a large object. A wrong token or bucket can select an
incompatible cache. A wrong caller value corrupts leak tracking and trace
attribution. A wrong trace, KASAN, memory-cgroup, or hook order can expose
invalid allocation metadata.

Slab object free
----------------

Status: ``migrated``.

Evidence: :doc:`native-slab-object-free`.

Rust directly defines ``kmem_cache_free()`` and ``kfree()`` with their original
ordinary exports.

Rust owns null and zero-size sentinel handling, cache ownership validation,
invalid-object diagnostics, slab and large-allocation classification, caller
propagation, free tracing, release-path selection, and task-scoped failure
injection.

C retains SLUB freelists, slabs, per-CPU caches, sheaves, page-to-slab lookup,
KFENCE, memory-cgroup accounting, KASAN, free hooks, large kmalloc page
release, tracing, and export metadata. The helper ABI is in
``include/linux/slab-object-free-rust.h``.

Test: Native, PREEMPT_RT, DEBUG_VFS with PREEMPT_RT, and DEBUG_VM with Native
Rust passed SMP1 and SMP4 with eight of eight cases. Fallback, C-only, and KASAN
with lockdep passed SMP1 and SMP4 with six of six cases. All fourteen focused
boots powered down normally. The same configurations passed the cache
lifecycle and object allocation regression suites at SMP1 and SMP4. Coverage
includes per-cache, general, large, null, and zero-size release, invalid-cache
rejection and recovery, caller propagation, slab and large failure injection,
cache shrink and destruction, and four concurrent workers.

Native ``rust/kernel.o`` defines both entries. Native ``mm/slub.o`` defines
neither. Fallback and C-only objects retain both implementations. Native and
fallback ``Module.symvers`` files preserve two ordinary exports. External GPL
and proprietary modules link both entries. Reverse disassembly shows the
validation, trace, sentinel, classification, and release dispatch paths.
Rustfmt, Clippy, Rustdoc, focused Sphinx, the ``W=1`` build, strict checkpatch,
clang-format, and ``git diff --check`` pass.

Risk: A wrong cache comparison can free an object through an incompatible
cache. A wrong sentinel or page classification can pass an invalid address to
the slab or page release path. A wrong trace, KASAN, memory-cgroup, KFENCE, or
free-hook order can attach diagnostics to released memory or bypass required
accounting.

Slab object layout state
------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-slab-object-layout-state`.

Rust directly defines ``slab_is_available()``, ``kfree_sensitive()``,
``kfree_nolock()``, and ``kmem_cache_free_bulk()``.

Rust owns slab availability, sensitive range clearing and release, no-lock
sentinel and large-allocation rejection, memory-cgroup and allocation-tag
hook order, KMSAN and KASAN ordering, deferred no-lock release, sheaf and
detached-freelist selection, in-place bulk partitioning, sheaf batch loops,
backend slowpath fallback, remote release order, and caller propagation.

C retains slab, cache, page, and detached-freelist layouts, page-to-slab
lookup, ``ksize()``, KASAN and KMSAN hooks, memory-cgroup and allocation-tag
hooks, sheaves, statistics, deferred release, backend bulk free, export
metadata, and the complete C fallback. The helper ABI is in
``include/linux/slab-object-layout-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 91 cases with five
expected SMP1 concurrency skips. Ten adjacent SMP4 boots passed 208 cases with
15 expected environment skips across the slab cache, object allocation,
object free, layout-state, and SLUB suites.

Native, KASAN, and PREEMPT_RT define all four entries in ``rust/kernel.o``.
Fallback and C-only retain the original definitions. ``kfree_sensitive()``
and ``kmem_cache_free_bulk()`` remain ordinary exports.
``kfree_nolock()`` remains GPL-only. ``slab_is_available()`` remains
unexported. External proprietary and GPL modules build against every
configuration. A production image with test selectors disabled loads both
modules and runs all three exported probes.

Risk: A wrong sensitive range can leave secret data in padding. A wrong
no-lock decision can take a forbidden lock or release an unsupported large
allocation. A wrong slab partition can lose, duplicate, or release an object
through the wrong path. A wrong sheaf or detached-freelist boundary can
corrupt a freelist. The exit condition is one production definition per entry,
unchanged hook order and export classes, a clean focused and adjacent matrix,
and a successful production ABI probe.

Dentry and inode-lock state
---------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-dentry-inode-lock-state`.

Rust directly defines ``d_inode()``, ``d_inode_rcu()``, ``d_is_negative()``,
``d_is_positive()``, ``inode_lock()``, ``inode_unlock()``,
``inode_trylock()``, and ``inode_is_locked()`` for built-in callers.

Rust owns normal inode pointer selection, read-once RCU selection, dentry miss
and positive classification, exclusive lock acquisition and release, trylock
result propagation, lock-held inspection, and test-only trylock failure
injection.

C retains dentry and inode layouts, read-once and RCU field access, the inode
``i_rwsem`` implementation, filesystem callbacks, and the complete static
inline implementation selected for loadable modules. The helper ABI is in
``include/linux/dentry-inode-lock-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 31 cases with five
expected SMP1 concurrency skips. Twenty adjacent SMP4 boots passed 132 cases
across dentry, inode, namei, and vfsmount suites.

Native, KASAN, and PREEMPT_RT define all eight entries in ``rust/kernel.o``.
Fallback and C-only retain the inline definitions. No entry or helper is
exported. A proprietary module that calls all eight entries builds against
every configuration and imports none of the new symbols. The production SMP4
image loads and runs that module with test selectors disabled.

Risk: A wrong dentry type mask can invert negative or positive
classification. A missing read-once access can expose a torn RCU pointer. A
wrong lock primitive can violate rwsem ownership, invert trylock results, or
report a held lock as free.

Wave 5 Stage E gate
-------------------

Status: ``passed``.

Evidence: :doc:`native-wave5-stage-e`.

The integrated matrix ran all seven Stage E suites in one boot for each
diagnostic configuration at SMP1 and SMP4. The ten boots passed 486 of 526
selected cases and skipped 40 expected SMP1 concurrency cases. The matrix
included a real 64 MiB swap device for reclaim and swap-cache release.

Native, KASAN, PREEMPT_RT with lockdep, and production define all 39 Stage E
entries in Rust. Fallback and C-only Rust objects define none. The production
image preserves 25 ordinary exports and two GPL-only exports. Eight external
modules cover every exported class and all return status zero. The production
image contains no Stage E test object, suite, or selector.

Signal queue state
------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-signal-queue-state-ownership`.

Rust directly defines ``sigaddset()``, ``sigdelset()``, ``sigismember()``,
``sigisemptyset()``, ``sigemptyset()``, ``sigfillset()``,
``init_sigpending()``, and ``valid_signal()`` for built-in callers.

Rust owns signal-bit selection, membership tests, set and clear decisions,
empty and full set construction, pending initialization order, the valid
signal-range boundary, and test-only pending-initialization failure injection.

C retains signal-set and pending-signal layouts, architecture signal-number
constants and override macros, the intrusive list primitive, signal locks,
queue storage, delivery, and the complete static inline implementation
selected for loadable modules. The helper ABI is in
``include/linux/signal-queue-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 51 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots passed 132 cases
across signal structure, retarget, exit, wake, completion, send, prepare,
dequeue, pending recalculation, queue state, and delivery suites.

Native, KASAN, and PREEMPT_RT define all eight entries in ``rust/kernel.o``.
Fallback and C-only retain the inline definitions. No entry or helper is
exported. A proprietary module that calls all eight entries builds against
every configuration and imports none of the new symbols. The production SMP4
image loads and runs that module with test selectors disabled.

Risk: A wrong signal bit can set, clear, or test the wrong pending signal. A
wrong word traversal can miss non-empty signal state. Wrong pending
initialization order can expose a stale queue list. An off-by-one validation
boundary can accept an unencodable signal number.

Signal task and freezer state
-----------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-signal-task-freezer-state`.

Rust directly defines the notify-signal, task-pending, fatal-pending, and
wait-state classification entries for built-in callers. C retains task state,
atomic flags, scheduler wake and kick primitives, locks, and module fallback.

Test: Ten focused boots passed 51 cases with five expected SMP1 skips. Five
SMP4 adjacent boots passed 373 cases across task work, waitqueue, swait,
rcuwait, completion, semaphore, signal pending, queue state, freezer state,
wake state, and task-fork control.

Native, KASAN, and PREEMPT_RT define all eight entries. No entry or helper is
exported. Complete module objects and a load-safe production probe compile
without importing the migrated Rust entries. The production probe returns
status zero.

File descriptor and lightweight file state
------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-fd-file-rcu-state`.

Rust directly defines ``files_lookup_fd_raw()``,
``files_lookup_fd_locked()``, ``close_on_exec()``, ``fd_empty()``,
``BORROWED_FD()``, ``CLONED_FD()``, ``fdput()``, and ``fdput_pos()``.

Rust owns nospec index selection, returned-pointer masking, locked lookup
ordering, close-on-exec classification, lightweight file state, reference
release decisions, and position-unlock ordering. C retains the fdtable and
file layouts, RCU and nospec primitives, bitmap operations, lock checks, file
references, position unlocking, and the complete inline module fallback. The
helper ABI is in ``include/linux/fd-file-rcu-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 51 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots passed 137 cases.
Coverage includes positive and masked out-of-bounds lookup, close-on-exec
transitions, borrowed and cloned state, actual file release, position-unlock
ordering, forced lookup failure recovery, and four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define all eight entries in
``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported. Rust direct entries replace the C bodies without adapters. Reverse
disassembly confirms the masked lookup, state flag, and release ordering
decisions.

The complete eight-entry GPL module object builds against every configuration
and imports no migrated entry. A load-safe proprietary light-state probe
imports no migrated or GPL-only entry. The production SMP4 image loads both
modules and both initialization paths return zero. The production image has
no fd-file test object, suite, or selector.

Risk: A wrong nospec or pointer mask can produce the wrong descriptor entry.
A wrong reference flag can leak or prematurely release a file. A wrong
position-unlock order can deadlock or race with release. A layout or flag
change can break loadable-module ABI.

BIO request state
-----------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-bio-request-state`.

Rust directly defines ``bio_flagged()``, ``bio_set_flag()``,
``bio_clear_flag()``, ``bio_has_data()``, ``bio_get()``,
``bio_list_add()``, ``bio_list_add_head()``, and ``bio_list_pop()``.

Rust owns flag selection, data-bearing operation and size classification,
reference acquisition ordering, list head and tail changes, and detached-link
cleanup. C retains BIO and BIO-list layouts, atomics, memory barriers,
operation encoding, block queues, allocation, and driver callbacks. The helper
ABI is in ``include/linux/bio-request-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 41 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots passed 71 cases.
Coverage includes repeated flag transitions, all data-less operations, null
classification, reference ordering, FIFO and LIFO list transitions, eight
forced failure recoveries, and four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define all eight entries in
``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported. Rust direct entries replace the C bodies without adapters. Reverse
disassembly confirms the flag, operation, ordered reference, append, and pop
decisions.

The complete eight-entry GPL module object builds against every configuration
and imports no migrated entry. A load-safe proprietary probe also imports no
migrated or GPL-only entry. The production SMP4 image loads both modules and
both initialization paths return zero. The production image has no BIO
request-state test object, suite, or selector.

Risk: A wrong flag mask can corrupt unrelated BIO state. A wrong operation
predicate can hide or fabricate payload data. A wrong reference order can
publish an unstable count. A wrong list transition can lose a BIO or retain a
stale link.

Request-queue entry state
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-block-request-queue-state`.

Rust directly defines ``blk_queue_start_drain()``, ``blk_queue_enter()``, and
``blk_queue_exit()``.

Rust owns drain propagation, hardware-queue wake selection, wait-loop state,
NOWAIT and dying error order, usage-reference rollback, lockdep publication,
and reference release. C retains request-queue and per-CPU reference layouts,
freeze mutex and waitqueue primitives, PM and lockdep state, hardware-queue
wakeups, BIO fallback, dispatch, and the complete fallback. The helper ABI is
in ``include/linux/block-request-queue-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 36 cases with no skips.
A Native SMP4 adjacent boot passed four queue cases and ten BIO block
lifecycle cases.

Native, KASAN, PREEMPT_RT, and production define all three entries in
``rust/kernel.o``. Fallback and C-only define all three entries in
``block/blk-core.o`` and none in the Rust object. All three entries remain
unexported and absent from ``Module.symvers``.

The Production SMP4 image loads a proprietary module that imports the
existing ordinary ``blk_put_queue()`` entry. The migrated internal entries
remain unavailable to external modules.

Risk: A wrong wake decision can deadlock a frozen queue. Wrong error order can
turn a dying queue into a retry loop. Missing rollback leaks a usage
reference and prevents freeze completion. A wrong exit path can release a
queue while I/O is active.

IPv6 transport dispatcher state
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-ipv6-transport-state`.

Rust directly defines ``inet6_add_protocol()``, ``inet6_del_protocol()``,
``inet6_add_offload()``, and ``inet6_del_offload()``.

Rust owns duplicate detection, owner validation, admission, failure rollback,
removal result, and read-copy-update quiescence ordering. C retains dispatcher
arrays, protocol and offload layouts, atomic compare-exchange,
``synchronize_net()``, packet dispatch policy, and the complete fallback. The
helper ABI is in ``include/linux/ipv6-transport-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 46 cases with no skips.

Native, KASAN, PREEMPT_RT, and production define all four entries in
``rust/kernel.o``. Fallback and C-only define all four entries in
``net/ipv6/protocol.o``. All four entries retain the ordinary export class and
appear as ``EXPORT_SYMBOL`` in ``Module.symvers``.

The Production SMP4 image loads a proprietary module that imports all four
entries. Final disassembly shows compare-exchange, duplicate and owner-checked
returns, failed-registration rollback, and network quiescence on removal.

Risk: A duplicate admission can replace another protocol owner. A wrong
removal can unpublish an active handler. Missing quiescence can let a module
leave while packet readers still use its callbacks. A changed export class can
break existing external users.

Netfilter hook registration state
---------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-netfilter-hook-state`.

Rust directly defines ``nf_register_net_hook()``,
``nf_unregister_net_hook()``, ``nf_register_net_hooks()``, and
``nf_unregister_net_hooks()``.

Rust owns per-protocol dispatch, INET IPv4 and IPv6 fanout, second-family
failure rollback, batch ordering, partial-batch rollback, and removal order.
C retains hook-array storage, priority insertion, mutex protection, RCU
publication and reclaim, ingress and egress accounting, jump-label state,
queue-drop notification, per-protocol registration primitives, and the
complete fallback. The helper ABI is in
``include/linux/netfilter-hook-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 66 cases with no failures
and no skips. A Native SMP4 adjacent boot passed seven hook cases and fourteen
network receive dispatch cases.

Native, KASAN, PREEMPT_RT, and Production define all four entries in
``rust/kernel.o``. Fallback and C-only define all four entries in
``net/netfilter/core.o``. All four entries retain the ordinary export class
and appear as ``EXPORT_SYMBOL`` in ``Module.symvers``.

The Production SMP4 image loads a proprietary module that imports all four
entries. Final disassembly shows INET family dispatch, failed-family rollback,
batch rollback, and forward-order removal.

Risk: A lost fanout rollback leaks a registered hook. A batch rollback error
leaves a partially registered array. Wrong removal order can expose stale
callbacks. A changed export class can break existing external users.

Socket transport and ownership state
------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-socket-transport-owner-state`.

Rust directly defines ``sk_peek_offset()``, ``sk_peek_offset_bwd()``,
``sk_peek_offset_fwd()``, ``sock_owned_by_me()``,
``sock_not_owned_by_me()``, ``sock_owned_by_user()``,
``sock_owned_by_user_nocheck()``, and ``sock_release_ownership()``.

Rust owns message-peek classification, forward and backward offset
adjustment, zero clamping, socket ownership decisions, lockdep-check
ordering, and ownership release ordering. C retains sock and socket-lock
layouts, field access, lockdep checks, diagnostics, locks, the lockdep
release primitive, and the complete inline module fallback. The helper ABI is
in ``include/linux/socket-transport-owner-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 31 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots passed 80 cases.
Coverage includes peek classification, inactive offsets, offset clamping,
ownership checks, eight forced failure recoveries, release ordering, and
four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define all eight entries in
``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported. Rust direct entries replace the C bodies without adapters. Reverse
disassembly confirms the peek predicate, offset adjustment, ownership read,
and release ordering.

The complete eight-entry GPL module object builds against every configuration
and imports no migrated entry. A load-safe proprietary light-state probe
imports no migrated or GPL-only entry. The production SMP4 image loads both
modules and both initialization paths return zero. The production image has
no socket transport test object, suite, or selector.

Risk: A wrong peek classification can return an inactive offset. A wrong
offset adjustment can move the next read in the wrong direction. A wrong
ownership read can misclassify user ownership. A wrong release order can
break lockdep state or release ownership too early.

TCP option and congestion state
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-tcp-option-congestion-state`.

Rust directly defines ``tcp_ecn_mode_any()``, ``tcp_ecn_mode_rfc3168()``,
``tcp_ecn_mode_accecn()``, ``tcp_ecn_disabled()``,
``tcp_ecn_mode_pending()``, ``tcp_bound_to_half_wnd()``,
``tcp_rto_max()``, and ``tcp_rto_min()``.

Rust owns ECN mode classification, half-window cutoff selection, packet-size
clamping, stored timeout reads, destination timeout precedence, and final RTO
selection. C retains TCP and inet connection socket layouts, read-once field
access, destination cache and metrics, timers, options, congestion callbacks,
packet paths, and the complete inline module fallback. The helper ABI is in
``include/linux/tcp-option-congestion-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 41 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots completed with no
failures. Coverage includes every ECN mode, unrelated ECN flags, narrow and
wide peer windows, absent and locked destination metrics, eight forced failure
recoveries, and four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define all eight entries in
``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported. Reverse disassembly confirms mode masks, window arithmetic,
header-size clamping, stored RTO access, and destination precedence. The
complete eight-entry GPL module builds against every configuration and imports
no migrated entry. A load-safe proprietary probe imports no migrated or
GPL-only entry. The production SMP4 image loads both modules and both
initialization paths return zero.

Risk: A wrong ECN mask can select an incompatible negotiation mode. A wrong
window cutoff can over-segment a transport. A wrong RTO precedence can use an
unlocked destination metric or violate the configured minimum.

Route and neighbour state
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-route-neighbour-state`.

Rust directly defines ``rt_is_input_route()``, ``rt_is_output_route()``,
``neigh_key_eq32()``, ``neigh_key_eq128()``, ``neigh_confirm()``,
``neigh_release()``, ``neigh_clone()``, and ``neigh_event_send()``.

Rust owns route-direction decisions, 32-bit and 128-bit key equality,
confirmation timestamp publication, reference acquisition and release,
final-destruction selection, neighbour use updates, and event admission. C
retains route and neighbour layouts, key storage, refcounts, read-once access,
jiffies, event resolution, destruction, hash tables, locks, RCU, timers,
output paths, and the complete inline module fallback. The helper ABI is in
``include/linux/route-neighbour-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 41 cases with five
expected SMP1 concurrency skips. Five adjacent SMP4 boots passed 62 cases.
Coverage includes both route directions, 32-bit and 128-bit key matches,
confirmation, reference transitions, event-ready and event-needing states,
eight forced failure recoveries, and four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define all eight entries in
``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported. Reverse disassembly confirms route direction, key comparison,
confirmation ordering, reference transitions, use updates, and event
admission. The complete eight-entry GPL module builds against every
configuration and imports no migrated entry. A load-safe proprietary probe
imports no migrated or GPL-only entry. The production SMP4 image loads both
modules and both initialization paths return zero.

Risk: A wrong direction can misclassify ingress and egress. A wrong key
comparison can select a neighbour for another address. A wrong reference
transition can destroy a live neighbour or leak it. A wrong event predicate
can bypass resolution or start it for a usable entry.

Wave 5 Stage F gate
-------------------

Status: ``passed``.

Evidence: :doc:`native-wave5-stage-f`.

The integrated matrix ran all seven Stage F suites in one boot for each
diagnostic configuration at SMP1 and SMP4. The ten boots passed 307 of 342
selected cases and skipped 35 expected SMP1 concurrency cases.

Native, KASAN, PREEMPT_RT with lockdep, and production define all 56 Stage F
entries in Rust. Fallback and C-only Rust objects define none. No Stage F
production entry or helper is exported. Complete GPL modules and load-safe
proprietary probes import no migrated entry. The production image contains no
Stage F test object, suite, or selector.

This completes all 42 mandatory Wave 5 production packages and all six
mandatory stage gates.

List_lru memcg state
--------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-list-lru-memcg-state`.

Rust directly defines ``list_lru_lock()``, ``list_lru_unlock()``,
``list_lru_lock_irq()``, ``list_lru_unlock_irq()``,
``list_lru_lock_irqsave()``, and ``list_lru_unlock_irqrestore()``.

Rust owns memcg-index lookup order, RCU lifetime, stale-slice rollback,
skip-empty results, dying-memcg parent fallback, and lock-mode dispatch.
Existing Rust add, delete, and walk paths use the same state machine. C
retains list_lru and memcg layouts, xarray and index access, RCU, spinlocks,
parent lookup, diagnostics, and the complete fallback. The helper ABI is in
``include/linux/list-lru-memcg-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 134 cases with no skips.
A separate KASAN build enables ``CONFIG_MEMCG`` and validates the memcg-aware
compile path.

Native, KASAN, PREEMPT_RT, and production define all six entries in
``rust/kernel.o``. Fallback and C-only define none. The entries retain their
original unexported symbol class.

Risk: A wrong RCU order can expose a freed memcg slice. A missed stale-slice
check can modify a slice during reparenting. A wrong parent transition can
lock the child while its items move to the parent. A wrong IRQ mode can
restore interrupts early.

Vmalloc sparse-area state
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-vmalloc-area-state`.

Rust directly defines ``vm_area_map_pages()`` and
``vm_area_unmap_pages()``.

Rust owns sleep-state admission, reset-perm, no-guard, and sparse identity
checks, total-page and range admission, error order, mapping failure
recovery, and map or unmap dispatch. C retains area and page layouts,
page-table traversal, protection, range invalidation, cache flushing, TLB
maintenance, diagnostics, and the complete fallback.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 108 cases with no skips.
The cases cover sparse mapping and data access, all validation rejection
paths, failure retry, and four concurrent workers.

Native, KASAN, PREEMPT_RT, and production define both entries in
``rust/kernel.o``. Fallback and C-only define both entries in
``mm/vmalloc.o`` and neither entry in the Rust object. Both entries remain
unexported and absent from ``Module.symvers``.

Risk: A wrong flag or range decision can change another virtual area. Wrong
page admission can permit an unbounded mapping. Wrong failure recovery can
publish a partial mapping. Wrong map or unmap order can retain stale
translations or release a live page.

Devres resource-list state
--------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-devres-resource-state`.

Rust directly defines ``devres_node_add()`` and ``devres_node_remove()``.

Rust owns the IRQ-save lock scope, empty-state admission, tail insertion,
reverse exact-identity search, unlinking, removal logging order, and the
boolean removal result. C retains device and node layouts, spinlock and
intrusive-list primitives, trace and debug sinks, allocation, callback
release, group semantics, final teardown, diagnostics, and the complete
fallback. The helper ABI is in
``include/linux/devres-resource-state-rust.h``.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. The ten boots passed 26 cases with no skips.
A Native SMP4 cross-layer boot passed the three devres cases and 13 device
lifecycle, platform devm, and root devm cases.

Native, KASAN, PREEMPT_RT, and production define both entries in
``rust/kernel.o``. Fallback and C-only define both entries in
``drivers/base/devres.o`` and neither entry in the Rust object. Both entries
remain unexported and absent from ``Module.symvers``.

The Production SMP4 image loads a GPL module that imports the existing
GPL-only ``devres_free()`` entry. Modpost rejects the matching proprietary
module with the expected GPL-only symbol error.

Risk: A wrong lock scope can race release. Wrong insertion reverses resource
unwinding. A wrong identity check can remove another resource. A missed
unlink retains released storage. A wrong removal result can make a Rust owner
drop storage while the device still references it.

Vmalloc area lifecycle
----------------------

Status: ``migrated``.

Evidence: :doc:`native-vmalloc-area-lifecycle`.

Rust directly defines ``get_vm_area()``, ``get_vm_area_caller()``,
``__get_vm_area_caller()``, ``find_vm_area()``, ``remove_vm_area()``,
``vmap()``, ``vfree_atomic()``, ``vfree()``, ``vunmap()``, and
``free_vm_area()``. Three entries retain ordinary exports and one retains a GPL
export.

Rust owns range selection, caller propagation, area identity, flag and count
validation, guard normalization, mapping rollback, page-array ownership
transfer, null and interrupt dispatch, NMI and alignment invariants, deferred
release, and page, array, metadata, and direct-map release order.

C retains the virtual-address allocator and trees, page tables, KASAN, KMSAN,
debug checks, kmemleak, page accounting, direct-map protection, cache flushing,
deferred work, context tests, layouts, and architecture primitives. The helper
ABI is in ``include/linux/vmalloc-area-lifecycle-rust.h``.

Test: Native, PREEMPT_RT, DEBUG_VFS with PREEMPT_RT, and DEBUG_VM with Native
Rust passed SMP1 and SMP4 with eight of eight cases. Fallback, C-only, and KASAN
with lockdep passed SMP1 and SMP4 with six of six cases. Coverage includes
mapping, freeing, reserved-area release, null and zero handling, invalid flags,
guard normalization, caller propagation, area and map failure recovery, and
four concurrent workers.

The Native image passes ``iov_iter`` at SMP1 and SMP4 with 17 of 17 cases,
including page-array transfer through ``vmap(VM_MAP_PUT_PAGES)`` and release
through ``vfree()``. The Native ``string`` suite passes 24 of 24 runnable
cases at SMP1 and SMP4 with four disabled benchmarks skipped.

Native ``rust/kernel.o`` defines all ten entries. Native ``mm/vmalloc.o``
defines none. Fallback and C-only objects retain all ten implementations.
Native and fallback preserve the three ordinary exports and one GPL export.
Reverse disassembly shows the validation, rollback, ownership-transfer, and
release decisions.

Risk: A wrong range, guard, or rollback decision can overlap or leak virtual
address space. A wrong ownership transfer can free a caller array or leak page
references. A wrong context, KASAN, cache-flush, direct-map, or page-release
order can sleep in atomic context, retain stale translations, or release live
pages.

Direct-entry audit
------------------

Status: ``complete``.

Evidence: :doc:`native-direct-entry-audit`.

The audit records the helper boundary, the public ABI baseline, and every
production C-to-Rust call-site candidate at baseline
``5d5c5c4fa34ed9be5e6e6ba6ef2595084da6d96a``. It classifies 88 helper sources
and 144 call sites in 16 C files. It also records the 557 export directives in
the 15 target VFS, socket, sock, and SKB source files.

None of the target source files contains a ``rust_`` reference or a
target-specific ``CONFIG_RUST_*`` branch. The VFS migration wave therefore
starts without a C public ABI adapter.

The audit identifies legacy public adapter debt in the MM, VMA, Maple Tree,
XArray, and signal-control families. Each family has a named clear condition.
These items remain pending production work even though the audit itself is
complete.

Focused Sphinx, Rustfmt, Clippy, Rustdoc, and ``git diff --check`` passed.
Strict checkpatch reported only the permitted new-file ``FILE_PATH_CHANGES``
warning. This package changes documentation only, so Native, fallback,
C-only, QEMU, KASAN, lockdep, PREEMPT_RT, and ABI runtime matrices do not test
the changed artifacts. The first production migration repeats the full matrix.

Risk: The inventory can become stale when a target source, helper, export, or
adapter changes.

Reopen this audit before starting a package when the baseline moves, a target
source gains a Rust entry, or a new C-to-Rust call site appears.

Boundary-retained inventory
---------------------------

Shared type layouts
  Status: ``boundary-retained``.

  Owner: ``include/linux/llist.h``.

  Reason: Both languages access the same intrusive structures.

  Test: Native, fallback, and C-only KUnit runs exercise the same layouts.

  Risk: A layout change can invalidate one language's field access.

  Exit condition: All consumers use a Rust-owned type and the C layout is no
  longer part of the shared interface.

IDR and XArray state
  Status: ``boundary-retained``.

  Owner: ``include/linux/idr.h``, ``include/linux/xarray.h``,
  ``lib/idr.c``, and ``lib/xarray.c``.

  Reason: Rust and C access the same IDR and XArray root, node, cursor, mark,
  and tagged-entry state. The public IDR contract also permits caller-owned
  writer locking instead of the XArray-internal lock.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  allocation, sparse iteration, RCU slot access, retry handling, and adjacent
  Maple Tree operations.

  Risk: A layout, encoding, mark, locking, or cursor-contract change can
  invalidate Rust field access or external-writer assumptions.

  Exit condition: XArray and IDR storage, cursor state, tagged-entry
  encoding, and synchronization policy have Rust-owned representations and C
  consumers no longer access them directly.

Public ABI
  Status: ``boundary-retained``.

  Owner: The public symbols defined in ``include/linux/llist.h``,
  ``include/linux/klist.h``, ``include/linux/kref.h``,
  ``include/linux/lockref.h``,
  ``include/linux/kobject.h``, ``include/linux/device/driver.h``,
  ``include/linux/driver-rust.h``, ``include/linux/device.h``,
  ``include/linux/device-rust.h``, ``include/linux/rcuwait.h``,
  ``include/linux/interval_tree.h``,
  ``include/linux/rbtree.h``, ``include/linux/rbtree_augmented.h``,
  ``include/linux/plist.h``, ``include/linux/list_sort.h``,
  ``include/linux/list_lru.h``, ``include/linux/generic-radix-tree.h``,
  ``include/linux/btree.h``, ``include/linux/find.h``,
  ``include/linux/bitmap.h``, ``include/linux/maple_tree.h``,
  ``include/linux/kfifo.h``, ``include/linux/completion.h``,
  ``include/linux/task_work.h``, ``include/linux/irq_work.h``,
  ``include/linux/timerqueue.h``, ``include/linux/timer.h``,
  ``include/linux/timer-wheel-rust.h``,
  ``include/linux/folio-writeback-rust.h``,
  ``include/linux/filemap-readahead-rust.h``,
  ``include/linux/writeback-flusher-rust.h``, ``include/linux/hrtimer.h``,
  ``include/linux/tcp-v4-receive-rust.h``,
  ``include/linux/itimer-rust.h``, ``include/linux/cpupri.h``,
  ``include/linux/dmapool.h``, ``include/linux/dmapool-rust.h``,
  ``include/linux/objpool.h``, ``include/linux/objpool-rust.h``,
  ``include/linux/idr.h``, ``include/linux/idr-rust.h``,
  ``include/linux/xarray.h``, ``include/linux/xarray-rust.h``,
  ``include/linux/mutex.h``, ``include/linux/sched/signal.h``,
  ``include/linux/prepare-signal-rust.h``,
  ``include/linux/complete-signal-rust.h``,
  ``include/linux/send-signal-rust.h``,
  ``include/linux/ww_mutex.h``, and ``include/linux/rwsem.h``.

  Reason: Existing callers and loadable modules use the stable C ABI.

  Test: KUnit calls the public symbols and module post-processing validates
  their exports.

  Risk: A signature or export-class change can break binary compatibility.

  Exit condition: A coordinated kernel-wide API change removes or replaces
  the public interface.

Architecture atomics
  Status: ``boundary-retained``.

  Owner: ``rust/kernel/sync/atomic`` and the architecture atomic layer.

  Reason: LKMM operations depend on architecture primitives.

  Test: SMP1 and SMP4 runs include native, KASAN, lockdep, and PREEMPT_RT.

  Risk: Incorrect ordering can cause lost nodes or stale successor reads.

  Exit condition: A replacement atomic API preserves the complete LKMM
  contract and all architecture implementations.

Timer queue layout and inline operations
  Status: ``boundary-retained``.

  Owner: ``include/linux/timerqueue.h`` and
  ``include/linux/timerqueue_types.h``.

  Reason: C and Rust access the same intrusive red-black node, cached root,
  linked-node chain, expiration field, and inline access operations.

  Test: Native, fallback, and C-only KUnit runs exercise signed ordering,
  duplicate expirations, cached-leftmost maintenance, successor traversal,
  and linked-chain insertion and removal.

  Risk: A layout or inline-contract change can make Rust update the wrong
  cached root or expose a node outside the timer queue ordering rules.

  Exit condition: Rust-owned timer queue types and inline interfaces replace
  the shared C representation.

Timer queue tree primitives
  Status: ``boundary-retained``.

  Owner: ``include/linux/rbtree.h``, ``lib/rbtree.c``, and the Rust bindings.

  Reason: Intrusive linking, rotations, color repair, erasure, and successor
  lookup retain the shared red-black tree layout and inlining contracts.

  Test: Native and fallback runs execute timer queues with both the Rust and C
  red-black tree implementations.

  Risk: A primitive contract change can corrupt ordering or detach a timer
  from the cached leftmost path.

  Exit condition: Rust owns compatible timer queue tree primitives without a
  shared C call boundary.

Timer wheel shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/timer.h``, ``include/linux/timer_types.h``,
  ``include/linux/timer-wheel-rust.h``, ``kernel/time/timer.c``, and
  ``rust/kernel/timer_wheel.rs``.

  Reason: C and Rust share the timer and private per-CPU base layouts, the
  intrusive pending-link read, stack timer common initialization, raw base
  and expiry locks, interrupt state, hlist and bitmap operations, debug
  objects, tracepoints, jiffies and CPU primitives, callback invocation,
  timer migration hierarchy, next-interrupt integration, and public
  regular-export wrappers.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs cover
  insertion, expiry, cancellation, rearm, remote placement, stack timer
  lifetime, rounding, and actual CPU offline migration.

  Risk: A layout, initializer, pending-link, rounding, lock, bucket,
  tracepoint, or hotplug ordering mismatch can lose timers, expire them
  early, or deadlock a timer or softirq path.

  Exit condition: Rust owns compatible timer types, per-CPU bases, locks,
  diagnostics, callback delivery, and hotplug integration without shared C
  core entries.

Folio writeback shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/pagemap.h``, ``include/linux/writeback.h``,
  ``include/linux/folio-writeback-rust.h``, ``mm/page-writeback.c``,
  ``mm/filemap.c``, and ``rust/kernel/folio_writeback.rs``.

  Reason: C and Rust share folio and address-space layouts, folio flags,
  xarray locks and tags, filesystem dirty callbacks, inode and BDI
  accounting, tracepoints, architecture accessibility, reclaim, wakeups,
  and public regular-export wrappers.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, KUnit,
  filemap-page-cache, and page-folio-release paths cover dirtying,
  cancellation, clear-for-I/O, redirty, repeated start and completion,
  waiters, and concurrent dirty writers.

  Risk: A dirty or writeback tag mismatch can lose data visibility or strand
  completion. A missed wakeup can hang waiters.

  Exit condition: Rust owns compatible folio flags, page-cache tags, xarray
  integration, writeback accounting, waitqueues, reclaim state, and public
  export metadata without shared C state-machine entries.

Filemap readahead shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/pagemap.h``, ``include/linux/filemap-readahead-rust.h``,
  ``mm/readahead.c``, and ``rust/kernel/filemap_readahead.rs``.

  Reason: C and Rust share readahead-control, file-ra-state, address-space,
  file, folio, and inode layouts. C also owns page-cache insertion, folio
  order selection, invalidate locks, filesystem callbacks, traces, page
  reads, BDI sizing, congestion state, and the exported entry wrappers.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, focused KUnit,
  full KUnit, filemap-page-cache, and folio-writeback paths cover policy
  selection, progression, failure, concurrency, and adjacent page-cache
  transitions.

  Risk: A layout, state-width, ordering, callback, or lock mismatch can
  corrupt the readahead window, skip data, or submit excess I/O.

  Exit condition: Rust owns compatible request and state types, page-cache
  allocation and lookup, folio order selection, callbacks, traces, locking,
  and public export metadata without shared C policy entries.

Writeback flusher shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/backing-dev-defs.h``, ``include/linux/fs.h``,
  ``include/linux/writeback-flusher-rust.h``, ``fs/fs-writeback.c``, and
  ``rust/kernel/writeback_flusher.rs``.

  Reason: C and Rust share writeback and inode layouts, intrusive list state,
  writeback and inode locks, inode state bits, dirty timestamps, superblock
  classification, dirty-I/O accounting, traces, and the writeback execution
  engine.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, focused KUnit,
  full KUnit, filemap-page-cache, folio-writeback, and filemap-readahead paths
  cover selection, ordering, failure, concurrency, and adjacent dirty-state
  transitions.

  Risk: A list, timestamp, lock, or state mismatch can lose dirty inodes,
  invert queue order, block the flusher, or race redirty operations.

  Exit condition: Rust owns compatible writeback and inode queue state,
  timestamp and state transitions, superblock grouping, accounting, traces,
  and public scheduling entries without shared C selection code.

TCP established receive shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/net/tcp.h``, ``include/linux/tcp-established-input-rust.h``,
  ``net/ipv4/tcp_input.c``, and ``rust/kernel/tcp_established_input.rs``.

  Reason: C and Rust share TCP socket, option, sequence, window, socket
  memory, skb, and protocol control-block state. C also owns header parsing,
  checksum, timestamp, ECN, RTT, ACK, PAWS, urgent-data, queue, lock, timer,
  trace, statistics, and packet transmission algorithms.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, focused KUnit,
  full KUnit, IPv4 receive-entry, connection-core, and UDP paths cover
  prediction, fast data, checksum, validation, queueing, failure, and
  concurrency.

  Risk: A packet, option, sequence, memory, or queue mismatch can bypass
  validation, corrupt receive state, or free or retain an skb twice.

  Exit condition: Rust owns compatible TCP socket, option, window, skb, and
  queue state plus validation, ACK, timestamp, checksum, RTT, trace, and
  statistics integration without shared C established-entry policy.

TCP state input shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/net/tcp.h``, ``include/linux/tcp-state-input-rust.h``,
  ``net/ipv4/tcp_input.c``, and ``rust/kernel/tcp_state_input.rs``.

  Reason: C and Rust share socket, TCP option, request, child, timer,
  sequence, window, skb, and queue state. C also owns listener request,
  SYN-SENT, Fast Open, ACK, PAWS, authentication, timer, time-wait, metrics,
  congestion-control, MPTCP, urgent-data, receive-queue, trace, statistics,
  and packet transmission algorithms.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, focused KUnit,
  full KUnit, established-input, IPv4 receive-entry, connection-core, and UDP
  paths cover state dispatch, listener request, SYN-SENT rejection, ACK error,
  FIN-WAIT data, queueing, failure, and concurrency.

  Risk: A state, request, timer, option, sequence, window, or queue mismatch
  can reset a valid socket, publish an incomplete handshake, leak a timer, or
  free or retain an skb twice.

  Exit condition: Rust owns compatible socket, request, child, timer, option,
  sequence, window, skb, and queue state plus ACK, PAWS, authentication,
  time-wait, metrics, MPTCP, trace, and statistics integration without shared
  C state-input policy.

High-resolution timer shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/hrtimer.h``, ``include/linux/hrtimer_types.h``,
  ``include/linux/hrtimer_bases.h``, ``include/linux/hrtimer-rust.h``,
  ``kernel/time/hrtimer.c``, and ``rust/helpers``.

  Reason: C and Rust share timer layouts, raw CPU and timer base locks,
  debug-object state, tracepoints, time sampling, task state, callback
  invocation, opaque clock event device fields, and timekeeping, sleep,
  resume, and CPU hotplug bridges. The ``hrtimer_resolution`` data export also
  remains in C.

  Test: Native, fallback, C-only, KASAN, lockdep, debug-object, and
  PREEMPT_RT builds cover all entry-point configurations. SMP1 and SMP4 KUnit
  runs exercise setup, startup, expiration, interrupt, rearm, migration,
  cancellation, forwarding, and sleeper state. Native, fallback, and C-only
  external GPL modules link all ordinary exports.

  Risk: A layout, lock, tracepoint, clock sample, task-state, or opaque device
  mismatch can corrupt queue state or deadlock a timer interrupt.

  Exit condition: Rust owns compatible timer types, locks, diagnostics, clock
  event access, task integration, and timekeeping bridges without shared C
  entry trampolines.

Interval timer shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/itimer-rust.h``, ``kernel/time/itimer.c``,
  ``rust/kernel/itimer_core.rs``, and ``rust/helpers``.

  Reason: C and Rust share task and signal layouts, the signal lock and
  interrupt-state transition, hrtimer timers, CPU-time sampling, tracepoint
  delivery, user copies, and SIGALRM delivery. The system call adapters and
  ``it_real_fn()`` remain in C.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, and debug-object
  configurations passed ten boot runs at 6 of 6 cases. The runs cover invalid
  clocks, real and CPU timer lifecycles, repeated replacement, periodic
  rearm, and alarm rounding.

  Risk: A task, signal, lock, hrtimer, CPU-time, or tracepoint mismatch can
  corrupt timer state, report the wrong remaining time, or deadlock against
  signal delivery.

  Exit condition: Rust owns compatible signal locking, task and signal
  storage, hrtimer operations, CPU-time sampling, tracepoints, user copies,
  and signal delivery without shared C entry helpers.

CPU-priority scheduler shared entry boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/cpupri.h``, ``include/linux/cpupri-rust.h``,
  ``kernel/sched/cpupri.c``, ``rust/kernel/cpupri_core.rs``,
  ``rust/kernel/cpupri_topology.rs``, and ``rust/helpers``.

  Reason: C and Rust share the CPU-priority vector layout, task affinity and
  active-CPU masks, atomic counts, memory barriers, run-queue locking,
  initialization and cleanup, and invalid-priority diagnostics.

  Test: The native, fallback, and C-only configurations exercise the full
  priority search matrix, affinity and active-CPU filtering, fitness fallback,
  and concurrent vector transitions. Native KASAN, lockdep, PREEMPT_RT, and
  off-stack cpumask configurations cover the retained primitives.

  Risk: A layout, mask, count, barrier, or lock mismatch can miss a runnable
  CPU during migration or publish a vector that the scheduler cannot trust.

  Exit condition: Rust owns compatible cpumasks, atomic and barrier
  primitives, scheduler locking, initialization, diagnostics, and lifecycle
  operations without shared C helper entries.

CPU-priority topology mask state boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/cpupri.h``, ``include/linux/cpupri-rust.h``,
  ``kernel/sched/cpupri.c``, ``lib/tests/test_cpupri.c``, and
  ``rust/kernel/cpupri_topology.rs``.

  Reason: Rust owns priority-vector construction, possible-CPU map
  population, partial-allocation rollback, and teardown order. Cpumask
  storage allocation, cpumask primitives, atomic count reset, possible-CPU
  topology, scheduler locks, and complete C fallback storage remain shared.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots cover
  initialized vectors, possible-CPU entries, stage counters, mask-allocation
  failure, CPU-array failure, rollback, reinitialization, cleanup, and
  concurrent CPU-priority transitions.

  Risk: Wrong allocation order can leak cpumasks. Wrong rollback can free an
  unallocated mask or retain a stale vector. Wrong CPU-map initialization can
  route work to an impossible CPU.

  Exit condition: Rust owns compatible cpumask storage, atomic vectors,
  possible-CPU topology, scheduler locking, and allocator primitives without
  a C lifecycle body.

Global scheduler load state boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched/loadavg.h``,
  ``include/linux/sched/loadavg-rust.h``, ``kernel/sched/loadavg.c``,
  ``lib/tests/test_sched_loadavg.c``, and ``rust/kernel/sched_load.rs``.

  Reason: Rust owns load folding, sample-window selection, exponential
  transitions, NO_HZ catch-up, and tick updates. Runqueue and global
  storage, NO_HZ storage, time reads, atomics, barriers, CPU topology, and
  complete C fallback storage remain shared.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots cover
  direct folding, active-count migration, decay arithmetic, global sample
  transitions, multi-period catch-up, tick updates, failure injection, and
  concurrent workers.

  Risk: A changed fold or sample order can lose runnable load. A wrong decay
  or NO_HZ weight can report an incorrect system load. A missing barrier can
  mix NO_HZ samples across update windows.

  Exit condition: Rust owns compatible runqueue storage, global storage,
  NO_HZ state, time reads, atomic operations, barriers, CPU topology, and
  sample scheduling without shared C helper entries.

Scheduler deferred wake queue primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``include/linux/sched/wake_q.h``,
  ``kernel/sched/core.c``, and ``rust/kernel/sched_core.rs``.

  Reason: Rust owns all three production entries, but the wake-head and
  wake-node layouts, tail sentinel, pre-atomic barrier and compare-exchange,
  node-to-task conversion, task references, and runqueue wake entry are
  shared scheduler and architecture primitives.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, SMP1, and SMP4
  boots exercise queue ownership, duplicate insertion, both reference modes,
  traversal, node clearing, and wake delivery.

  Risk: A layout, claim, barrier, reference, or wake-order mismatch can lose
  a wakeup, leak a task reference, or access a task after release.

  Exit condition: Rust owns compatible wake-head and wake-node layouts,
  atomic claiming, task references, and runqueue wake delivery without shared
  C helper entries.

Scheduler wake and blocking primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``kernel/sched/rq-offsets.c``, ``rust/kernel/sched_core.rs``, and the
  scheduler wake helpers.

  Reason: Rust owns all seven production entries, including
  ``try_to_wake_up()``, but task and runqueue layouts, raw ``pi_lock`` and
  task-runqueue lock operations, preemption control, memory barriers and
  conditional loads, runqueue lock pin and repin, scheduling-class callbacks,
  queue and proxy operations, tracing, delay accounting, and the C size of
  ``struct rq_flags`` depend on scheduler internals. Bindgen exposes
  ``struct rq_flags`` as a zero-length opaque type, so C must export
  ``sizeof(struct rq_flags)`` to Rust.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, SMP1, and SMP4
  builds exercise each lock owner, all seven direct entries, both fallback
  paths, and the oversized opaque-structure storage used by
  ``ttwu_runnable()`` and ``wake_up_if_idle()``. The fallback run disables
  only ``try_to_wake_up()`` while retaining the other Rust wake paths.

  Risk: A lock-owner, preemption-lifetime, barrier, retry, or queue-order
  error can race task state or runqueue state. An undersized or misaligned
  ``struct rq_flags`` object can corrupt adjacent stack data and fault when a
  C lock helper writes the structure.

  Exit condition: Rust owns compatible task and runqueue locking,
  preemption and barrier operations, scheduling-class callback invocation,
  queue and proxy operations, tracing, delay accounting, and lock context
  storage without shared C helper entries.

Scheduler reschedule primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``rust/kernel/sched_core.rs``, and the scheduler primitive helpers.

  Reason: Rust owns the reschedule request entries, but CPU-to-runqueue
  mapping, raw runqueue locking, interrupt-state restoration,
  lazy-preemption mode selection, thread-flag updates, tracepoints,
  preemption count, and IPI delivery depend on scheduler, architecture, and
  tracing internals.

  Test: Native, current-task-only, per-CPU-only, fallback, C-only, KASAN,
  lockdep, and PREEMPT_RT boots exercise each cross-option link and retained
  primitive.

  Risk: Incorrect lock, interrupt-state, current-CPU, or thread-flag ordering
  can lose a reschedule request or send it to the wrong execution context.

  Exit condition: Rust owns compatible runqueue locking, CPU state queries,
  lazy-preemption mode selection, thread flags, tracing, preemption count,
  and IPI delivery without shared C helper entries.

Scheduler runqueue and CPU state primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``kernel/sched/syscalls.c``, and ``rust/kernel/sched_rq_lock.rs``.

  Reason: Rust owns all six production entries, but task and runqueue
  layouts, task-thread CPU storage, raw locks, lockdep checks, RCU, CPU
  maps, scheduler-class callbacks, tracepoints, migration counters, and
  final task CPU storage depend on scheduler and architecture internals.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots
  exercise every warning, the proxy exception, same-CPU and different-CPU
  migration, all stage counters, failure injection, and concurrent workers.

  Risk: A task-state decode, lock, warning, callback, accounting, or commit
  order error can migrate a blocked task, skip a class update, or publish a
  task CPU before its migration state is valid. An idle decision error can
  strand work or select a busy CPU.

  Exit condition: Rust owns compatible task and runqueue layouts, raw
  locking, RCU, CPU maps, scheduler callbacks, tracing, accounting, and task
  CPU storage without shared C helper entries.

Scheduler wake, owner, and proxy state primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``kernel/locking/mutex.c``, ``kernel/locking/rwsem.c``, and
  ``rust/kernel/sched_wake_proxy.rs``.

  Reason: Rust owns all six production entries, but thread flags,
  tracepoints, atomics, interrupt and lockdep assertions, current-task
  access, task and CPU storage, vCPU preemption queries, and proxy static
  keys depend on scheduler, architecture, and locking internals.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots cover
  trace plans, current flags, current-task ordering, sleeping owners, proxy
  visibility, stage counters, failure injection, and concurrent workers.

  Risk: Incorrect trace or flag order can lose a reschedule request.
  Incorrect owner classification can extend a spin loop on a stalled owner.
  Incorrect proxy visibility can change locking handoff behavior.

  Exit condition: Rust owns compatible thread flags, tracepoints, atomic
  operations, interrupt and lockdep context, task and CPU storage, vCPU
  queries, and proxy configuration without shared C helper entries.

Scheduler fair-entity hierarchy primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/fair.c``,
  ``kernel/sched/sched.h``, and ``rust/kernel/sched_fair_entity.rs``.

  Reason: Rust owns all four production entries, but fair runqueue storage,
  current-entity storage, weighted sums, EEVDF weight scaling, slice
  conversion, scheduler features, task lifetime, and runqueue locks depend
  on scheduler internals.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots cover
  weighted averages, zero-point rollover, eligibility, lag clamps, delayed
  policy, stage counters, failure injection, real tasks, repeats, and four
  concurrent workers.

  Risk: Incorrect rounding can move the average across an eligibility
  boundary. Incorrect zero-point accounting can corrupt all queued entity
  keys. Incorrect delayed-lag policy can give a sleeping task unfair service.

  Exit condition: Rust owns compatible fair runqueue and current-entity
  storage, EEVDF weight and slice conversion, scheduler features, atomic
  state, and runqueue locking without shared C helper entries.

Scheduler real-time and deadline runtime state boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched/rt.h``, ``include/linux/sched/deadline.h``,
  ``kernel/sched/rt.c``, ``kernel/sched/deadline.c``, and
  ``rust/kernel/sched_rt_dl.rs``.

  Reason: Rust owns all eight production entries, but scheduler priority and
  policy constants, task priority and policy storage, RT and DL runqueues,
  deadline trees, timers, bandwidth state, and RT-mutex state depend on
  scheduler internals.

  Test: Native, fallback, C-only, KASAN, lockdep, SMP1, and SMP4 boots cover
  priority boundaries, normal and boosted task state, policy identity,
  wrapping deadline order, stage counters, failure injection, mixed RT and
  DL workers, repeats, and four-worker concurrency.

  Risk: Incorrect priority ranges can classify normal tasks as RT or DL.
  Incorrect policy identity can include PI-boosted tasks in policy queries.
  Incorrect deadline subtraction can reverse timeout and queue order.

  Exit condition: Rust owns compatible priority and policy constants, task
  storage, scheduler classes, deadline state, timers, bandwidth accounting,
  and locking without retaining a C classification body.

Scheduler task CPU selection primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``rust/kernel/sched_core.rs``, and the scheduler placement primitives.

  Reason: Rust owns the placement entry, but the task pi-lock assertion,
  affinity-mask selection, CPU-hotplug and task-type eligibility,
  current-CPU query, fallback placement, and scheduling-class implementations
  depend on scheduler and CPU-hotplug internals.

  Test: Native, task-selection-only, fallback, C-only, KASAN, lockdep, and
  PREEMPT_RT boots exercise the direct entry and retained primitives.

  Risk: Incorrect affinity, eligibility, fallback, lock, or wake-flag
  ordering can place a task on a forbidden CPU or lose the selected-runqueue
  state.

  Exit condition: Rust owns compatible affinity-mask, CPU-state, fallback,
  scheduling-class, and lockdep contracts without shared C helper entries.

Scheduler idle CPU wakeup primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/sched-rust.h``, ``kernel/sched/core.c``,
  ``rust/kernel/sched_core.rs``, and the scheduler CPU and locking primitives.

  Reason: Rust owns the wakeup entry, but CPU-to-runqueue mapping, RCU read
  protection and dereference, runqueue lock pinning, interrupt-state restore,
  lockdep validation, and reschedule delivery depend on scheduler, RCU, and
  architecture internals.

  Test: Native, idle-wakeup-only, fallback, C-only, KASAN, lockdep, and
  PREEMPT_RT boots exercise the direct entry and every retained primitive.

  Risk: Incorrect RCU or runqueue lock ordering can inspect a stale current
  task, lose the reschedule request, or restore the wrong interrupt state.

  Exit condition: Rust owns compatible RCU, CPU mapping, runqueue pinning,
  interrupt-state, lockdep, and reschedule contracts without shared C helper
  entries.

Mutex scheduler, tracing, and locking-debug boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/mutex.h``, ``include/linux/mutex-rust.h``,
  ``include/linux/mutex_types.h``, ``include/linux/ww_mutex.h``,
  ``kernel/locking/mutex.c``, ``kernel/locking/ww_mutex.h``, and
  ``rust/kernel/mutex_core.rs``.

  Reason: Native Rust entries select lock state, but intrusive waiters,
  optimistic spinning, scheduler proxy execution, task state, scheduling,
  wake queues, lockdep and lock-stat delivery, tracing, debug validation,
  wait/wound ordering, and PREEMPT_RT use locking and scheduler internals
  that remain in C.

  Test: Native, fallback, and C-only KUnit runs exercise fast paths, signal
  cancellation, handoff, FIFO ownership, wait/wound blocking and trylock,
  nested classes, nest locks, I/O waits, and concurrent exclusion.

  Risk: An owner transition or debug-delivery mismatch can lose a waiter,
  violate wait/wound ordering, or make lockdep and lock-stat report a
  different acquisition or release site.

  Exit condition: Rust owns equivalent atomics, preemption, wake queue,
  scheduler proxy, lockdep, lock-stat, tracing, wait/wound, and
  context-analysis interfaces.

Read-write semaphore scheduler and locking-debug boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/rwsem.h``, ``include/linux/rwsem-rust.h``,
  ``kernel/locking/rwsem.c``, and ``rust/kernel/rwsem_core.rs``.

  Reason: Native Rust entries select lock state, but intrusive waiters,
  optimistic spinning, scheduling, wake queues, task state, hung-task
  accounting, lockdep and lock-stat delivery, and ``DEBUG_RWSEMS`` validation
  use locking and scheduler internals that remain in C.

  Test: Native, fallback, and C-only KUnit runs exercise reader and writer
  acquisition, stealing, handoff, signal cancellation, downgrade, nested
  classes, anonymous ownership, and concurrent exclusion.

  Risk: An ordering or debug-delivery mismatch can lose a waiter, break
  ownership tracking, or make lockdep and lock-stat report a different
  acquisition site.

  Exit condition: Rust owns equivalent preemption, wake queue, scheduler,
  lockdep, lock-stat, and context-analysis interfaces.

Queued read-write spinlock architecture and tracing boundary
  Status: ``boundary-retained``.

  Owner: ``include/asm-generic/qrwlock.h``, ``include/linux/rwlock-rust.h``,
  ``kernel/locking/qrwlock.c``, and ``rust/kernel/rwlock_core.rs``.

  Reason: Native Rust entries select and update lock state, but architecture
  atomics and memory ordering, the architecture wait queue lock,
  interrupt-context detection, contention tracepoints, preemption and lockdep
  wrappers, and ordinary exports use inline locking, tracing, and
  architecture interfaces that remain in C.

  Test: Native, fallback, and C-only KUnit runs exercise fast paths, trylock,
  reader and writer slow paths, writer preference, handoff, and concurrent
  reader/writer exclusion. Native KASAN, lockdep, and adjacent lock and wait
  suites pass.

  Risk: A count transition or memory-ordering mismatch can lose a waiting
  writer, admit a reader behind a waiting writer, or expose critical-section
  accesses before the corresponding acquire ordering.

  Exit condition: Rust owns equivalent architecture atomics, wait queue
  operations, interrupt-context checks, tracing, preemption, lockdep, and
  context-analysis interfaces.

Generic bitmap storage and inline interface
  Status: ``boundary-retained``.

  Owner: ``include/linux/bitmap.h`` and ``include/linux/find.h``.

  Reason: C callers and Rust share the ``unsigned long`` word layout, inline
  public names, constant-foldable accessors, and range contracts.

  Test: Native, fallback, and C-only runs exercise out-of-line bitmap
  operations and inline search accessors on partial and multiword bitmaps.

  Risk: A storage or range-contract change can make Rust read the wrong word
  or expose tail bits outside the logical size.

  Exit condition: Rust-owned bitmap accessors and inline interfaces replace
  the shared C representation.

Bitmap allocation and device-managed storage
  Status: ``boundary-retained``.

  Owner: ``lib/bitmap.c``.

  Reason: Bitmap allocation, NUMA placement, release, and device-managed
  storage depend on allocator and devres contracts.

  Test: Native, fallback, and C-only bitmap tests exercise allocated,
  zero-initialized, node-selected, and device-managed lifecycles.

  Risk: A lifetime or node-selection mismatch can leak storage or return
  memory for the wrong NUMA node.

  Exit condition: Rust owns bitmap allocation and device-managed storage with
  equivalent allocator and devres lifetime rules.

Bitmap parsing and formatting
  Status: ``boundary-retained``.

  Owner: ``lib/bitmap.c``.

  Reason: String parsing, list parsing, sequence-file formatting, and
  user-copy parsing depend on parser, printk, seq_file, and user-access
  interfaces.

  Test: Native, fallback, and C-only tests cover valid and invalid input,
  formatting, list parsing, and user-copy paths.

  Risk: An ownership or interface mismatch can accept malformed input, report
  the wrong range, or cross the user-kernel boundary incorrectly.

  Exit condition: Rust owns complete parsers and formatters with equivalent
  kernel interfaces and error contracts.

Generic bit-search export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/find_bit.c`` and ``rust/Makefile``.

  Reason: The sixteen Rust-defined searches retain ordinary non-GPL exports
  while generated Rust exports use the GPL class.

  Test: ``vmlinux.symvers`` records sixteen ``EXPORT_SYMBOL`` entries, and the
  generated Rust GPL export header excludes all sixteen names.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Generic bitmap export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/bitmap.c`` and ``rust/Makefile``.

  Reason: Twenty-nine Rust-defined operations retain ordinary non-GPL
  exports, while ``bitmap_onto()`` and ``bitmap_fold()`` remain unexported.

  Test: ``vmlinux.symvers`` records twenty-nine ``EXPORT_SYMBOL`` entries, no
  entry for either unexported function, and the generated Rust GPL export
  header excludes the twenty-nine exported names.

  Risk: Duplicate exports or a class change can break module loading and
  binary compatibility.

  Exit condition: Rust export metadata supports the original non-GPL and
  unexported classes without C export entries.

Maple Tree node layout and protected access
  Status: ``boundary-retained``.

  Owner: ``include/linux/maple_tree.h``, ``lib/maple_tree.c``, and
  ``rust/kernel/maple_tree_core.rs``.

  Reason: Rust reads encoded roots, node types, pivots, and protected slots
  through C helpers that preserve Maple node layout and RCU access rules.

  Test: Native and fallback Maple Tree load KUnit runs exercise empty,
  direct-root, deep-node, zero-entry, maximum-index, and concurrent RCU
  lookup paths.

  Risk: A layout or protection change can make Rust select the wrong pivot,
  read an unstable slot, or miss a dead node.

  Exit condition: Rust owns the Maple node representation and equivalent
  protected-access contract.

Maple Tree traversal metadata and lockdep
  Status: ``boundary-retained``.

  Owner: ``lib/maple_tree.c``, ``include/linux/maple_tree_rust.h``, and
  ``rust/kernel/maple_tree_core.rs``.

  Reason: The node data end, protected slot access, lockdep initialization,
  and RCU bookkeeping depend on the shared Maple metadata layout.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  empty, direct-root, range metadata, zero-entry, maximum-index, and concurrent
  RCU paths.

  Risk: A metadata or initialization mismatch can report the wrong range or
  hide an invalid lock or RCU access.

  Exit condition: Rust owns equivalent Maple metadata decoding and lockdep
  initialization.

Maple Tree load diagnostics and metadata
  Status: ``boundary-retained``.

  Owner: ``lib/maple_tree.c`` and ``rust/Makefile``.

  Reason: Lockdep checks, ``ma_read`` tracing, and the ordinary
  ``EXPORT_SYMBOL`` class remain C boundaries.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs execute
  the load suite. ``Module.symvers`` records one ordinary export, and the
  generated Rust GPL export header excludes ``mtree_load``.

  Risk: A diagnostic or export-class mismatch can hide an RCU violation or
  break module compatibility.

  Exit condition: Rust diagnostics and export generation preserve the
  existing trace, lockdep, and non-GPL contracts.

Random set-bit primitive
  Status: ``boundary-retained``.

  Owner: ``include/linux/random.h`` and the Rust bindings.

  Reason: Rust resolves the selected set-bit ordinal, while
  ``__get_random_u32_below()`` remains the kernel random-number primitive.

  Test: Empty, singleton, random-membership, concurrent, KASAN, lockdep, and
  PREEMPT_RT runs exercise the random path.

  Risk: A primitive range or return-contract change can select an out-of-range
  ordinal.

  Exit condition: A Rust random abstraction preserves the primitive range
  contract and kernel entropy policy.

Lock-less list inline paths
  Status: ``boundary-retained``.

  Owner: ``include/linux/llist.h``.

  Reason: Header-only producer operations are part of the C container
  interface.

  Test: The concurrent producer and consumer KUnit case exercises these
  paths.

  Risk: Mixed atomic and non-atomic field access can introduce data races.

  Exit condition: All producers use a Rust-owned intrusive container API and
  the inline C interface is removed.

Klist initialization
  Status: ``boundary-retained``.

  Owner: ``lib/klist.c``.

  Reason: Spinlock initialization depends on architecture and lock debugging
  support.

  Test: Every klist KUnit case uses a C-initialized list, and lockdep runs the
  suite with expanded lock metadata.

  Risk: Incorrect initialization can leave lockdep state or architecture lock
  state invalid.

  Exit condition: A Rust abstraction provides equivalent lock initialization
  and debug behavior.

Blocking klist removal
  Status: ``boundary-retained``.

  Owner: ``lib/klist.c``.

  Reason: The operation registers a waiter and uses task state, scheduling,
  and wakeup primitives.

  Test: The blocking ``klist_remove()`` KUnit case runs in native, fallback,
  and C-only configurations.

  Risk: Incorrect publication or wake ordering can lose a wakeup or return
  before final release.

  Exit condition: Rust owns the complete waiter and task-wakeup lifecycle.

Klist primitive helpers
  Status: ``boundary-retained``.

  Owner: ``rust/helpers/klist.c``.

  Reason: The helpers preserve list debugging, refcount, spinlock, and
  interrupt-state semantics shared with C.

  Test: Native KUnit, KASAN, lockdep, and PREEMPT_RT runs exercise the helpers.

  Risk: A mismatched lock or reference primitive can break list lifetime or
  interrupt-state restoration.

  Exit condition: Approved Rust list, lock, and refcount abstractions cover the
  complete helper contract.

Object pool shared boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/objpool.h``, ``include/linux/objpool-rust.h``,
  ``lib/objpool.c``, and ``rust/kernel/objpool.rs``.

  Reason: C and Rust access the same packed slot and pool layouts, pointer
  array, ring sequence fields, callbacks, allocation flags, and reference
  count. The inline pop and push paths rely on the retained ring encoding and
  memory ordering. CPU topology, allocation fallback, ``kvfree``, and
  refcount transitions remain C primitives.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  the shared layout and lifecycle. Six stress runs exercise slab and
  ``vmalloc`` storage with synchronous, interrupt, asynchronous, and overrun
  consumers at one and four CPUs.

  Risk: A layout, ring encoding, allocation, CPU topology, callback, or
  refcount change can make Rust free invalid storage or select the wrong
  reference transition.

  Exit condition: Rust owns the pool and ring layouts, inline pop and push,
  CPU topology, allocation primitives, refcount transitions, and public GPL
  export class.

DMA pool shared layout
  Status: ``boundary-retained``.

  Owner: ``include/linux/dmapool-rust.h``.

  Reason: C and Rust share the pool, page, and block layouts, intrusive list
  links, spinlock, counters, and embedded name.

  Test: Native, fallback, C-only, KASAN, lockdep, and RT runs exercise the same
  field access.

  Risk: A layout change can invalidate a Rust field offset or counter type.

  Exit condition: All consumers use a Rust-owned pool layout and the shared C
  structure is no longer part of the interface.

DMA pool allocation and lock helpers
  Status: ``boundary-retained``.

  Owner: ``mm/dmapool.c``.

  Reason: Coherent DMA allocation, mutex and spinlock operations, sysfs
  attributes, and diagnostic formatting remain C kernel primitives.

  Test: Native KUnit, KASAN, lockdep, and RT runs exercise page allocation,
  lock ordering, sysfs creation and removal, and normal diagnostics.

  Risk: A lock or DMA primitive contract change can misorder publication or
  change interrupt-state restoration.

  Exit condition: Approved Rust DMA, locking, sysfs, and diagnostic
  abstractions preserve the complete helper contract.

DMA pool device-resource lifecycle
  Status: ``boundary-retained``.

  Owner: ``mm/dmapool.c``.

  Reason: Managed pool release uses the existing device-resource allocation,
  match, release, and warning path.

  Test: The managed pool KUnit case and adjacent root and platform
  device-resource suites run in native, fallback, and C-only configurations.

  Risk: A device-resource lifecycle change can release a pool twice or leave
  one registered after device teardown.

  Exit condition: Rust owns the complete device-resource slot and release
  lifecycle.

Refcount layout and saturation encoding
  Status: ``boundary-retained``.

  Owner: ``include/linux/refcount_types.h`` and
  ``include/linux/refcount.h``.

  Reason: C and Rust share the embedded atomic word, signed count domain,
  saturation constants, and saturation-event enumeration.

  Test: Five configurations passed SMP1 and SMP4 with 9 of 9 cases. The cases
  exercise ordinary state stores, release publication, observation, ordinary
  transitions, limits, exact-zero changes, special decrements, and every
  saturation event.

  Risk: A layout or constant mismatch can corrupt the counter or misclassify
  a use-after-free, overflow, underflow, or leak.

  Exit condition: Rust owns an equivalent reference-count type and saturation
  encoding.

Refcount atomic, barrier, lock, and warning helpers
  Status: ``boundary-retained``.

  Owner: ``lib/refcount.c`` and the Rust bindings.

  Reason: Atomic reads and updates, acquire and release ordering, the
  control-dependency acquire barrier, mutex and spinlock operations, IRQ
  restoration, and warning sites retain architecture and scheduler contracts.

  Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
  9 of 9 cases. The native SMP4 image also passed 40 adjacent cases.

  Risk: Incorrect ordering or primitive selection can lose a final reference,
  expose release-before-acquire, or return with the wrong lock state.

  Exit condition: Approved Rust atomics, barriers, locks, and diagnostics
  preserve the complete helper contracts.

Refcount export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/refcount.c`` and ``rust/Makefile``.

  Reason: The fourteen native Rust state, increment, decrement, saturation,
  and lock entry points use ordinary non-GPL exports. Generated Rust exports
  use the GPL class.

  Test: Native exports fourteen ``EXPORT_SYMBOL`` entries. Fallback and
  C-only retain six exports. Generated Rust export headers exclude all
  fourteen names. External modules linked against every exported entry.

  Risk: A duplicate export or class change can break non-GPL module
  compatibility.

  Exit condition: Rust export metadata supports the ordinary class without C
  export records.

Per-CPU reference layout and flags
  Status: ``boundary-retained``.

  Owner: ``include/linux/percpu-refcount.h``.

  Reason: C and Rust share the encoded per-CPU pointer, mode and dead flags,
  backing data object, count bias, callback ABI, and embedded RCU head.

  Test: Five configurations pass the eight-case state suite on SMP1 and SMP4,
  including concurrent mode switching and fast-path ownership.

  Risk: A flag, bias, layout, or callback mismatch can leak references, free
  live storage, or expose a partially switched counter.

  Exit condition: Rust owns an equivalent reference type, flag encoding, and
  callback layout.

Per-CPU reference primitives and lifecycle helpers
  Status: ``boundary-retained``.

  Owner: ``include/linux/percpu-refcount.h`` and ``lib/percpu-refcount.c``.

  Reason: C retains per-CPU and backing allocation, switch locking and
  waiting, RCU read sections and queueing, per-CPU arithmetic, atomic-long
  operations, release-store publication, counter collection, and
  diagnostics.

  Test: Native, per-CPU fallback, C-only, KASAN, and PREEMPT_RT with lockdep
  exercise both mode-switch directions, every get and put form, live
  admission, RCU confirmation, reinitialization, resurrection, and concurrent
  switching.

  Risk: A missing barrier, lock, or reference can lose the final release or
  retain a stale per-CPU mode.

  Exit condition: Approved Rust abstractions cover the complete per-CPU,
  atomic, RCU, locking, and diagnostic contract.

Lockref layout and lock initialization
  Status: ``boundary-retained``.

  Owner: ``include/linux/lockref.h`` and ``rust/helpers/lockref.c``.

  Reason: The packed spinlock and signed count share an architecture-specific
  word. A C helper initializes architecture lock debugging state. Rust owns
  the initial count and every later state decision.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  the layout and initialization.

  Risk: A layout or initialization mismatch can make a packed update race with
  the embedded lock.

  Exit condition: A Rust abstraction owns the packed layout and equivalent
  lock-debugging initialization.

Lockref architecture helpers
  Status: ``boundary-retained``.

  Owner: ``rust/helpers/lockref.c``.

  Reason: ``READ_ONCE()``, count-storage access, relaxed compare-exchange,
  packed-word decoding, and spinlock operations depend on architecture and
  lock implementation details.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs execute the
  fast and serialized paths.

  Risk: Incorrect ordering or packed-word handling can lose a reference or
  corrupt the embedded lock state.

  Exit condition: Approved Rust atomics and spinlock abstractions preserve the
  complete packed operation contract.

Lockref export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/lockref.c``.

  Reason: The existing public API is exported as non-GPL ABI, while Rust GPL
  exports are generated automatically.

  Test: ``Module.symvers`` records all nine public symbols as
  ``EXPORT_SYMBOL`` and the native object defines no lockref function body.

  Risk: Duplicate exports or a class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Kref layout and initializer
  Status: ``boundary-retained``.

  Owner: ``include/linux/kref.h``.

  Reason: The public API wraps an embedded ``refcount_t``, and
  ``KREF_INIT()`` is a compile-time initializer used by shared C objects.

  Test: Native, fallback, and C-only KUnit runs use the same object layout and
  initializer.

  Risk: A layout or initializer mismatch can expose an invalid initial count
  or invalidate the embedded refcount.

  Exit condition: Rust owns the shared object layout and equivalent static
  initialization.

Kref lock and callback helpers
  Status: ``boundary-retained``.

  Owner: The lock, refcount, and release callback interfaces.

  Reason: Mutex and spinlock acquisition, architecture atomics, and subsystem
  release callbacks retain their existing kernel contracts.

  Test: Native KUnit exercises plain, mutex, and spinlock final-reference
  release, plus concurrent reference traffic.

  Risk: A lock or callback mismatch can release with the wrong lock state or
  invoke a release function more than once.

  Exit condition: Approved Rust lock, atomic, and callback abstractions
  preserve the complete contracts.

Kref export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/kref.c``.

  Reason: The public lifecycle functions need ordinary non-GPL module
  visibility, while Rust entry points do not generate ordinary exports.

  Test: ``Module.symvers`` records all seven public symbols as
  ``EXPORT_SYMBOL`` and the native object defines no kref function body.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the ordinary class without C
  export entries.

Simple wait queue layout and wait macros
  Status: ``boundary-retained``.

  Owner: ``include/linux/swait.h``.

  Reason: C and Rust share the raw lock, queue, wait, task pointer, and
  intrusive list layouts. The public macros also expand the caller-provided C
  condition and scheduling command after Rust prepares the wait.

  Test: Native, fallback, and C-only KUnit boots exercise queue
  initialization, stack wait entries, signal rejection, and FIFO wakeup.

  Risk: A layout or macro expansion mismatch can miss a wakeup, corrupt queue
  membership, or evaluate the condition with the wrong task state.

  Exit condition: Rust owns an equivalent queue and wait layout and a
  condition-callback interface.

Simple wait raw lock, task, and list helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/swait.c`` and the Rust bindings.

  Reason: Raw lock acquisition, lock dependency classes, interrupt state
  restoration, current task access, task-state stores, signal queries, task
  wakeup, and intrusive list mutation retain scheduler, lock, and
  architecture contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT boots exercise queue
  lifecycle, bounded wake-all, FIFO wake, signal, and locked wake-all paths.

  Risk: Incorrect lock, barrier, task-state, or list ordering can lose a
  wakeup, leave a stale waiter, or restore the wrong interrupt state.

  Exit condition: Approved Rust lock, task, signal, scheduler, and list
  abstractions preserve the complete helper contracts.

Simple wait export metadata
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/swait.c`` and ``rust/Makefile``.

  Reason: Nine public symbols retain ordinary non-GPL exports, while
  ``swake_up_all_locked()``, ``__prepare_to_swait()``, and ``__finish_swait()``
  remain unexported and generated Rust exports use the GPL class.

  Test: ``vmlinux.symvers`` records nine ``EXPORT_SYMBOL`` entries, no entry
  for the three internal names, and the generated Rust export lists exclude
  all twelve names.

  Risk: A duplicate export or class change can expose an internal interface
  or break module compatibility.

  Exit condition: Rust export metadata supports the ordinary and unexported
  classes without C export records.

Wait queue layout and construction macros
  Status: ``boundary-retained``.

  Owner: ``include/linux/wait.h``.

  Reason: C and Rust share the wait queue head lock and list, wait entry,
  task pointer, callback, and flag layouts. C construction and initialization
  macros embed those layouts and lock classes in callers.

  Test: Six configurations exercise entry insertion, priority ordering,
  stack wait entries, task wakeup, timeout, signal, and finish paths.

  Risk: A layout or initializer mismatch can corrupt queue membership, select
  the wrong callback, or miss a wakeup.

  Exit condition: Rust owns equivalent queue and entry layouts and construction
  interfaces.

Wait queue locking, scheduler, and signal helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/wait.c``, ``include/linux/wait-rust.h``, and
  ``include/linux/sched.h``.

  Reason: Raw lock and interrupt restoration, lockdep assertions, intrusive
  list mutation, task-state stores, SMP barriers, signal predicates,
  scheduling with a released queue lock, task wakeup, scheduler wake flags,
  poll key construction, and timeout operations retain scheduler, signal,
  poll, architecture, and lock contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT boots exercise normal,
  exclusive, priority, keyed, synchronized, current-CPU, locked, signal,
  timeout, autoremove, woken, and POLLFREE paths.

  Risk: An incorrect lock, barrier, signal, task-state, or list operation can
  lose a wakeup, wake an ineligible task, or corrupt a wait entry.

  Exit condition: Approved Rust lock, scheduler, signal, poll, and intrusive
  list abstractions preserve the complete helper contracts.

Wait queue export metadata
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/wait.c`` and ``rust/Makefile``.

  Reason: Twenty-one production symbols retain ordinary non-GPL exports,
  seven retain GPL exports, and two remain unexported. C emits the ordinary
  records while Rust automatic generation emits only the GPL class.

  Test: ``vmlinux.symvers`` records exactly 21 ordinary entries, seven GPL
  entries, and no entry for the two internal names. Generated Rust export
  lists omit every ordinary and unexported name.

  Risk: A duplicate export or class change can expose an internal interface
  or break module compatibility.

  Exit condition: Rust export metadata supports the ordinary and unexported
  classes without C export records.

Bit wait layout and shared table
  Status: ``boundary-retained``.

  Owner: ``include/linux/wait_bit.h`` and ``kernel/sched/wait_bit.c``.

  Reason: C and Rust share the key, queue entry, wait entry, hashed table, and
  initialization layout. Callers also construct stack entries with C macros.

  Test: Six configurations exercise bit queue selection, variable queue
  selection, stack entries, timeouts, signals, and scheduler-backed wakeups.

  Risk: A layout, hash, or initialization mismatch can select the wrong queue,
  miss a waiter, or corrupt stack queue links.

  Exit condition: Rust owns an equivalent key, entry, table, and construction
  interface.

Bit wait architecture and scheduler helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/wait_bit.c``, ``include/linux/wait-bit-rust.h``, and
  scheduler, signal, and time interfaces.

  Reason: Shared table storage, architecture-sized hashing, ordered and
  unordered bit tests, test-and-set, current-task and jiffies reads, schedule,
  I/O schedule, timeout schedule, signal state, and wrapping time comparison
  retain architecture and scheduler contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT boots exercise normal,
  locked, timed, signal, bit callback, variable callback, and scheduler paths.

  Risk: Incorrect bit ordering, time comparison, signal handling, or scheduler
  selection can lose a wakeup, return a wrong action result, or violate bit
  lock ownership.

  Exit condition: Approved Rust architecture, scheduler, signal, and time
  abstractions preserve the complete helper contracts.

Bit wait export metadata
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/wait_bit.c`` and ``rust/Makefile``.

  Reason: Thirteen production symbols retain ordinary non-GPL exports, two
  retain GPL exports, and two internal names remain unexported. C emits the
  ordinary records while Rust automatic generation emits only the GPL class.

  Test: ``Module.symvers`` records exactly 13 ordinary entries, two GPL
  entries, and no entry for either internal name. Generated Rust export lists
  omit every ordinary and unexported name.

  Risk: A duplicate export or class change can expose an internal callback or
  break module compatibility.

  Exit condition: Rust export metadata supports the ordinary and unexported
  classes without C export records.

RCU wait layout and wait macros
  Status: ``boundary-retained``.

  Owner: ``include/linux/types.h`` and ``include/linux/rcuwait.h``.

  Reason: The shared object contains an RCU-protected task pointer, and the
  public macros must expand the caller-provided C condition after Rust sets
  the task state.

  Test: Native, fallback, and C-only KUnit boots exercise initialization,
  short waits, finite timeouts, signal interruption, and repeated handoffs.

  Risk: A layout or macro expansion mismatch can miss a wakeup, evaluate the
  condition in the wrong task state, or leave a waiter published.

  Exit condition: Rust owns an equivalent condition-callback interface and
  the shared object layout.

RCU wait scheduler and RCU helpers
  Status: ``boundary-retained``.

  Owner: ``rust/helpers/rcuwait.c`` and the RCU, task, scheduler, and signal
  interfaces.

  Reason: Pointer publication, RCU read locking, task-state stores, signal
  queries, scheduling, timeout scheduling, and task wakeup retain their
  kernel and architecture contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT boots exercise wake,
  timeout, signal, and handoff paths.

  Risk: Incorrect ordering can expose a stale waiter or lose a wakeup.

  Exit condition: Approved Rust abstractions preserve the complete RCU,
  scheduler, signal, and wakeup contracts.

RCU wait export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/rcuwait.c``, ``kernel/exit.c``,
  ``kernel/rcu/update.c``, and ``rust/Makefile``.

  Reason: Initialization, activity, and publication retain ordinary exports,
  while completion, wake, and macro helpers retain GPL exports.

  Test: ``Module.symvers`` records the three ordinary and five GPL entries,
  and a temporary external module resolves all eight symbols.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports both original classes without
  C export entries.

Decrement-and-lock primitive helpers
  Status: ``boundary-retained``.

  Owner: ``lib/dec_and_lock.c`` and ``rust/helpers`` bindings.

  Reason: Architecture atomics, spinlocks, raw spinlocks, mutexes, and IRQ
  state operations retain their existing architecture and lock-debug
  contracts.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  every protocol variant and concurrent final-transition selection.

  Risk: A primitive mismatch can lose the unique zero transition, leave a
  lock held, or restore the wrong interrupt state.

  Exit condition: Rust-owned atomic, lock, mutex, and interrupt abstractions
  preserve the complete primitive contracts.

Decrement-and-lock export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/dec_and_lock.c``, ``kernel/locking/mutex.c``, and
  ``rust/Makefile``.

  Reason: All five public symbols retain ordinary non-GPL exports while
  generated Rust exports use the GPL class.

  Test: ``Module.symvers`` records five ``EXPORT_SYMBOL`` entries, and the
  generated Rust GPL export header excludes all five names.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Completion layout and initialization
  Status: ``boundary-retained``.

  Owner: ``include/linux/completion.h``, ``include/linux/swait.h``, and
  ``rust/kernel/completion_core.rs``.

  Reason: C and Rust access the same completion count, embedded simple wait
  queue, wait entry, compile-time initializer, and static construction path.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT KUnit runs exercise
  direct initialization, reset, stack wait entries, and queued waiter
  membership.

  Risk: A layout or initialization mismatch can corrupt the count, wait list,
  or lock state shared by both languages.

  Exit condition: Rust-owned completion and simple wait types replace the
  shared C layouts and compile-time construction interface.

Completion primitive helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/completion.c`` and the Rust bindings.

  Reason: Raw spinlock operations, task state, signal queries, scheduler
  timeout calls, generic completion ordering primitives, simple-wait queue
  operations, and the PREEMPT_RT lock assertion retain scheduler and
  architecture contracts.

  Test: Twelve focused boots exercise construction and reset. Native, KASAN,
  and PREEMPT_RT adjacent runs exercise wait, semaphore, and
  decrement-and-lock behavior. The focused cases cover every wait result,
  FIFO wake, broadcast wake, and concurrent producer path.

  Risk: A primitive mismatch can lose a wakeup, select the wrong timeout or
  signal result, or leave task state or locks inconsistent.

  Exit condition: Approved Rust task, signal, scheduler, lock, and simple-wait
  abstractions preserve the complete helper contracts.

Completion export metadata
  Status: ``boundary-retained``.

  Owner: ``kernel/sched/completion.c`` and ``rust/Makefile``.

  Reason: Seventeen public symbols retain ordinary non-GPL exports, while
  ``complete_on_current_cpu()`` remains unexported and generated Rust exports
  use the GPL class.

  Test: ``Module.symvers`` records seventeen ``EXPORT_SYMBOL`` entries, no
  entry for ``complete_on_current_cpu``, and the generated Rust GPL export
  header excludes all eighteen names.

  Risk: A duplicate export or class change can expose an internal interface
  or break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL and
  unexported classes without C export records.

Semaphore layout and initialization
  Status: ``boundary-retained``.

  Owner: ``include/linux/semaphore.h``, ``include/linux/semaphore-rust.h``,
  ``kernel/locking/semaphore.c``, and ``rust/kernel/semaphore_core.rs``.

  Reason: C callers and Rust share the raw lock, count, first-waiter pointer,
  and optional last-holder field. Rust owns count, first-waiter, and holder
  construction. C retains raw-spinlock initialization, lockdep map delivery,
  and atomic holder reads.

  Test: Ten Native, fallback, C-only, KASAN, and PREEMPT_RT KUnit boots
  initialize semaphores on the stack and exercise count, waiter, and holder
  fields directly.

  Risk: A layout or initialization mismatch can corrupt the waiter list or
  leave the raw lock without its lockdep state.

  Exit condition: Rust-owned semaphore and waiter representations replace the
  shared C layout and initialization interface.

Semaphore locking, scheduling, and diagnostics
  Status: ``boundary-retained``.

  Owner: ``kernel/locking/semaphore.c``, the Rust bindings, and the scheduler
  and tracing interfaces.

  Reason: Raw spinlocks, interrupt restoration, task state, signal queries,
  scheduling, intrusive list operations, wake queues, hung-task accounting,
  tracepoints, and the sleep-context assertion retain scheduler,
  architecture, and tracing contracts.

  Test: Native, KASAN, lockdep, and PREEMPT_RT runs cover fast acquisition,
  blocked waits, signals, timeouts, FIFO handoff, and concurrent exclusion.

  Risk: A primitive or ordering mismatch can lose a wakeup, select the wrong
  result, leave a waiter queued, or restore the wrong interrupt state.

  Exit condition: Approved Rust lock, task, signal, scheduler, tracing, and
  wake-queue abstractions preserve the complete helper contracts.

Semaphore export metadata
  Status: ``boundary-retained``.

  Owner: ``kernel/locking/semaphore.c`` and ``rust/Makefile``.

  Reason: Seven public symbols retain ordinary non-GPL exports.
  ``sem_last_holder()`` remains unexported. Generated Rust exports use the
  GPL class.

  Test: ``Module.symvers`` records seven ``EXPORT_SYMBOL`` entries, no
  ``sem_last_holder()`` entry, and the generated Rust GPL export header
  excludes all eight names.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Task work layout and callback ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/task_work.h``, ``include/linux/sched.h``, and
  ``rust/kernel/task_work.rs``.

  Reason: C and Rust share the task work-list head, callback links and
  function, notification modes, exit sentinel, and callback calling
  convention.

  Test: Native, fallback, and C-only KUnit runs exercise enqueue,
  cancellation, exit sealing, reentrant draining, and callback invocation.

  Risk: A layout or callback mismatch can corrupt the task work list, invoke
  a callback with the wrong ABI, or publish the exit sentinel incorrectly.

  Exit condition: Rust-owned task and callback types replace the shared
  task-work representation and callback interface.

Task work primitive helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/task_work.c`` and the Rust bindings.

  Reason: Task field access, the task PI lock, one-copy atomic reads,
  compare-exchange, notification flags, diagnostics, IRQ work, and scheduler
  progress retain task and architecture contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs exercise
  concurrent enqueue and cancellation, all notification modes, and
  reentrant callback draining.

  Risk: A primitive mismatch can lose a callback, expose it before
  notification, or race cancellation with detachment.

  Exit condition: Approved Rust task, lock, atomic, notification, and
  scheduler abstractions preserve the complete helper contracts.

Address-space lifetime layout and primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/mm-rust.h``, ``include/linux/mm_types.h``,
  ``include/linux/sched.h``, ``kernel/fork.c``, and
  ``rust/kernel/mm_core.rs``.

  Reason: C and Rust share the ``mm_users`` field and atomic representation,
  task flags, task lock, task-mm pointer, sleep-context assertion, final
  ``__mmput()`` destination, and asynchronous work storage and callback.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  synthetic task-mm acquisition, synchronous release, asynchronous release,
  field layout checks, and real finalization.

  Risk: A layout, lock, ordering, or callback mismatch can corrupt the user
  count, acquire a replaced address space, or finalize it in the wrong
  context.

  Exit condition: Approved Rust task, lock, atomic-field, finalization, and
  workqueue abstractions preserve the complete helper contracts.

Address-space flag bitmap boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/mm.h``, ``include/linux/mm_types.h``,
  ``include/linux/mm-rust.h``, ``rust/helpers/mm.c``,
  ``rust/helpers/bitops.c``, and ``rust/kernel/mm_lifetime_state.rs``.

  Reason: C and Rust share the private flag bitmap, complete-word storage
  bound, narrow address helpers, architecture bit operations, atomic
  ordering, instrumentation, and ordinary export metadata.

  Test: Native, fallback, C-only, KASAN, and PREEMPT_RT runs exercise every
  bitmap bit, complete clearing, atomic exchanges, real ``mm_struct``
  lifetime, and four-worker concurrent updates. The SMP4 map-lifecycle suites
  exercise construction, duplication, and teardown callers.

  Risk: A layout, flag-index, word-bound, atomic, or ordering mismatch can
  corrupt state, lose a publication, or clear adjacent storage.

  Exit condition: Approved Rust bitmap storage, architecture bit-operation,
  and export abstractions preserve the complete helper contracts.

Address-space construction and copy primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/copy-mm-rust.h``, ``kernel/fork.c``, and
  ``rust/kernel/copy_mm.rs``.

  Reason: C and Rust share address-space slab allocation, field construction,
  architecture context and ID hooks, CPU-ID and scheduler accounting, RSS
  counters, VMA duplication, binary-format module references, and scheduler
  cache setup.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  every fallible construction stage, private duplication, failure cleanup, and
  kernel-thread attachment. The userspace selftest exercises production
  ``fork()`` and ``pthread_create()`` paths.

  Risk: A constructor or cleanup mismatch can leak resources, release an
  unfinished address space, or publish a task with invalid memory-management
  state.

  Exit condition: Approved Rust abstractions cover the slab, architecture,
  scheduler, RSS, VMA, module-reference, and scheduler-cache primitives
  without changing failure or ordering contracts.

Address-space mapping teardown primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/exit-mmap-rust.h``, ``mm/mmap.c``, and
  ``rust/kernel/exit_mmap.rs``.

  Reason: C and Rust share mmu notifier, mmap lock, maple-tree, VMA, TLB,
  page-table, architecture, trace, and accounting primitives. The private VMA
  iterator, unmap descriptor, and TLB gather state also require C stack-storage
  layout.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  the empty-tree path, populated VMA removal, accounted pages, and production
  process exit. Symbol inspection checks direct ownership and the absence of
  the old adapter.

  Risk: A lock or layout mismatch can tear down live mappings, free page
  tables in the wrong order, expose an incomplete address space to the OOM
  reaper, or lose accounting.

  Exit condition: Rust owns equivalent map-tree, VMA, TLB, page-table,
  architecture, trace, accounting, and private state layouts without changing
  lock or ordering contracts.

Address-space VMA-tree duplication primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/dup-mmap-rust.h``, ``mm/mmap.c``, and
  ``rust/kernel/dup_mmap.rs``.

  Reason: C and Rust share mmap locking, maple-tree, VMA allocation and clone,
  memory policy, reverse-map, page-range, architecture, userfaultfd, and partial
  teardown primitives. The state object also contains an mm-private VMA
  iterator, userfaultfd list, and accounting charge.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  success, failure injection at every production stage, rollback, and
  production fork. Symbol inspection checks direct ownership and removal of
  the old adapter.

  Risk: A layout or helper mismatch can leak references, leave partial VMAs in
  the destination, copy the wrong page ranges, or unlock an address space out
  of order.

  Exit condition: Rust owns equivalent mmap, maple-tree, VMA, policy,
  reverse-map, page-range, architecture, userfaultfd, and state layouts without
  changing lock, failure, or rollback contracts.

Address-space range-unmapping primitive boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/vma-unmap-rust.h``, ``mm/vma.c``, and
  ``rust/kernel/vma_unmap.rs``.

  Reason: C and Rust share current-mm field access, mmap locking,
  ``TASK_SIZE``, maple-tree lookup, iterator initialization, aligned
  unmapping, and userfaultfd completion contracts. The state object also
  contains an mm-private VMA iterator and userfaultfd list.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  range validation, empty and populated unmaps, wrapper lock contracts,
  ``MREMAP_FIXED`` replacement, AIO teardown, userfaultfd completion, and
  concurrent map/unmap workload. Symbol inspection checks direct ownership of
  all four entries.

  Risk: A helper or layout mismatch can unmap the wrong pages, release the mmap
  lock in the wrong branch, or expose userfaultfd state to the next caller.

  Exit condition: Rust owns equivalent current-mm, mmap-lock, range-lookup,
  aligned-unmap, userfaultfd, iterator, and list layouts without changing the
  lock or completion contracts.

Aligned range-unmapping state and callback boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/vma-munmap-complete-rust.h``, ``mm/vma.c``, and
  ``rust/kernel/vma_munmap_complete.rs``.

  Reason: C owns the stack storage, initialization, and private layout of the
  aligned-unmap state. The state contains a detached maple tree, a maple-tree
  cursor, a VMA-unmap state, and userfaultfd state. C invokes one Rust callback
  synchronously while that storage remains live.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  gather, main-tree clear, rollback, completion, lock release, and concurrent
  unmapping. Symbol inspection checks the direct entry and removal of the old
  state-pointer adapter.

  Risk: A layout, callback, or lifetime mismatch can corrupt the detached tree,
  use state after the helper stack frame exits, or skip rollback.

  Exit condition: Rust can allocate and own the aligned-unmap state and every
  contained private layout without changing gather, rollback, lock, or
  completion contracts.

IRQ work state queries
  Status: ``migrated``.

  Evidence: :doc:`native-irq-work`,
  :doc:`native-wave5-irq-work-delivery-state`.

  Rust directly defines ``irq_work_is_pending()``,
  ``irq_work_is_busy()``, and ``irq_work_is_hard()`` when
  ``CONFIG_RUST_IRQ_WORK_DELIVERY_STATE`` is enabled. Rust owns independent
  PENDING, BUSY, and HARD decoding through one relaxed flags load. C retains
  the work layout, flag encoding, atomic load, per-CPU queues, IPI delivery,
  callback execution, hotplug, PREEMPT_RT worker, and the complete inline
  fallback. Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep
  passed SMP1 and SMP4 focused runs. The three queries retain their former
  inline users through ordinary module exports.

IRQ work layout and callback ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq_work.h``,
  ``include/linux/irq_work_types.h``, and ``rust/kernel/irq_work.rs``.

  Reason: C and Rust share the IRQ work flags, intrusive lockless-list node,
  callback pointer, wait object, initialization helpers, and callback calling
  convention.

  Test: Native, fallback, and C-only KUnit runs exercise claim, duplicate
  suppression, reentrant callbacks, state queries, and state transitions on
  the shared layout.

  Risk: A layout or callback mismatch can corrupt queue links, lose a
  callback, or clear the wrong state bit.

  Exit condition: Rust-owned IRQ work and callback types replace the shared
  representation and callback interface.

IRQ work delivery and worker boundaries
  Status: ``boundary-retained``.

  Owner: ``kernel/irq_work.c``, architecture IRQ entry code, and the Rust
  bindings.

  Reason: Per-CPU raised and lazy lists, preemption and current-CPU access,
  IPI and call-single delivery, hotplug, the PREEMPT_RT worker lifecycle,
  KASAN, lockdep, synchronization context checks, barriers, RCU, ``rcuwait``,
  and CPU relax operations retain architecture and scheduler contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs exercise local,
  remote, lazy, reentrant, contended-sync, and concurrent-producer paths.

  Risk: A delivery or lifetime mismatch can execute work on the wrong CPU,
  miss a wakeup, or access an item after release.

  Exit condition: Approved Rust per-CPU, interrupt-delivery, worker, atomic,
  diagnostic, and wait abstractions preserve the complete contracts.

IRQ work export policy
  Status: ``boundary-retained``.

  Owner: ``rust/Makefile`` and ``kernel/irq_work.c``.

  Reason: ``irq_work_queue()``, ``irq_work_run()``, and ``irq_work_sync()``
  retain their historical GPL exports. The other four public entries and the
  internal ``rust_irq_work_run_lazy()`` bridge have no module export.

  Test: ``Module.symvers`` records only the three GPL entries in native
  builds, and the generated Rust GPL export header excludes the five
  unexported names.

  Risk: An automatic export can expand the module ABI or expose an internal
  PREEMPT_RT bridge.

  Exit condition: Rust export generation supports the original GPL and
  unexported classes without C export records or the skip list.

IRQ descriptor, action, and handler ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq.h``, ``include/linux/irqdesc.h``,
  ``kernel/irq/internals.h``, and ``rust/kernel/irq_event.rs``.

  Reason: C and Rust share descriptor state, intrusive action lists, action
  flags, handler and thread callbacks, return values, and thread-state fields.

  Test: Native, fallback, and C-only IRQ KUnit runs exercise action traversal,
  result aggregation, threaded wakeup, duplicate suppression, and descriptor
  lifecycle transitions on the shared layouts.

  Risk: A layout, callback, or return-value mismatch can dispatch the wrong
  action, corrupt descriptor state, or lose a threaded wakeup.

  Exit condition: Rust-owned descriptor and action types replace the shared
  IRQ subsystem representation and callback interface.

IRQ descriptor state helper and export policy
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq.h``, ``kernel/irq/chip.c``,
  ``rust/kernel/irq_descriptor.rs``, and ``rust/Makefile``.

  Reason: C owns the private state-word layout and its ordinary read. Native
  builds replace eight former inline symbols with ordinary module exports. The
  Rust export allowlist prevents duplicate automatic GPL metadata. Fallback
  and C-only builds retain inline access and emit no state symbols.

  Test: Five SMP1 and five SMP4 KUnit runs enumerate every state bit on Native,
  fallback, C-only, KASAN, and PREEMPT_RT with lockdep. Proprietary and GPL
  external modules in Native, KASAN, and lockdep import all eight ordinary
  symbols. Fallback and C-only modules import none.

  Risk: A helper layout change can read the wrong state, and an export-class
  change can load a proprietary module against GPL metadata.

  Exit condition: Rust can own the private layout access and preserve the
  ordinary module ABI without C export metadata.

IRQ event primitive helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/irq/handle.c``, tracing and diagnostics infrastructure, and
  the Rust bindings.

  Reason: Handler tracing, duration diagnostics, descriptor locking,
  interrupt-state changes, thread flags, scheduler wakeup, randomness, and
  descriptor state access retain scheduler, tracing, and architecture
  contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs exercise
  hardware callbacks, threaded wakeup, oneshot accounting, unknown results,
  and spurious-interrupt paths.

  Risk: A helper mismatch can invoke a handler in the wrong context, miss a
  trace or diagnostic, or leave descriptor and thread state inconsistent.

  Exit condition: Approved Rust tracing, locking, interrupt, thread, wake,
  randomness, and descriptor state abstractions preserve the helper contracts.

IRQ event unexported entry policy
  Status: ``boundary-retained``.

  Owner: ``rust/Makefile`` and ``kernel/irq/internals.h``.

  Reason: The four production entries are internal kernel interfaces with no
  module export. Automatic Rust exports are GPL by default.

  Test: All six ``Module.symvers`` files omit the four names, and the generated
  Rust export header excludes them.

  Risk: An automatic export can unintentionally expose internal IRQ dispatch
  entries to modules.

  Exit condition: Rust export generation supports internal unexported entry
  points without the skip list.

IRQ resend descriptor and queue ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq.h``, ``kernel/irq/internals.h``, and
  ``rust/kernel/irq_resend.rs``.

  Reason: C and Rust share descriptor state, the embedded resend hlist node,
  the global resend queue, the raw queue lock, tasklet storage, and flow
  handler callback ABI.

  Test: Native, fallback, and C-only IRQ KUnit runs cover level retirement,
  replay exclusion, hardware and hierarchy retrigger, nested-parent
  deduplication, software drain order, injection, and rejected resend paths.

  Risk: A layout, lock, queue, or callback mismatch can lose a resend, enqueue
  one descriptor twice, or dispatch the wrong flow handler.

  Exit condition: Rust-owned descriptor, queue, tasklet, and callback
  representations replace the shared IRQ subsystem interfaces.

IRQ resend primitive helpers
  Status: ``boundary-retained``.

  Owner: ``kernel/irq/resend.c``, irqchip callbacks, and the Rust bindings.

  Reason: Descriptor field access, raw lock transitions, hlist operations,
  tasklet scheduling, irqchip retrigger callbacks, IRQ-number lookup, and
  flow-handler invocation retain architecture, interrupt, and scheduler
  contracts.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs exercise
  interrupt-disabled drain, hardware retrigger, software fallback, and
  nested-parent paths.

  Risk: A helper mismatch can call a flow handler in the wrong context, break
  queue serialization, or misreport hardware retrigger success.

  Exit condition: Approved Rust interrupt, lock, hlist, tasklet, irqchip, and
  callback abstractions preserve the helper contracts.

IRQ resend unexported entry policy
  Status: ``boundary-retained``.

  Owner: ``rust/Makefile`` and ``kernel/irq/internals.h``.

  Reason: The four production entries are internal kernel interfaces with no
  module export. Automatic Rust exports are GPL by default.

  Test: All six ``Module.symvers`` files omit the four names, and the generated
  Rust export headers exclude them.

  Risk: An automatic export can unintentionally expose internal resend
  entries to modules.

  Exit condition: Rust export generation supports internal unexported entry
  points without the skip list.

IRQ injection hardware and descriptor-lock boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq-resend-rust.h``, ``kernel/irq/resend.c``, and
  ``rust/kernel/irq_resend.rs``.

  Reason: IRQ-number lookup, descriptor and irqchip bus locks, irqchip
  pending-state calls, NMI classification, and activated-state access retain
  architecture and interrupt contracts. Rust owns the ordering and admission
  decisions around these primitives.

  Test: Native, fallback, C-only, KASAN, and lockdep passed SMP1 and SMP4
  injection admission, failure, software resend, and handler-context tests.

  Risk: A lock-order or unlock mismatch can leave descriptor state locked or
  duplicate an injected interrupt.

  Exit condition: Rust can own IRQ descriptor locking, irqchip state calls,
  and interrupt context without C helper sequencing.

Tasklet SCHED, RUN, and count boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/interrupt.h``, ``include/linux/tasklet-rust.h``,
  ``kernel/softirq.c``, and ``rust/kernel/tasklet_lifecycle.rs``.

  Reason: C owns the shared tasklet layout, SCHED and RUN bits, atomics,
  barriers, wait primitives, per-CPU queues, and softirq vectors. Rust owns
  queue admission, count ordering, barrier order, and wait selection.

  Test: Native, fallback, C-only, KASAN, and lockdep passed SMP1 and SMP4
  schedule admission, occupied RUN, all disable paths, and enable tests.

  Risk: A claim, count, barrier, or wait mismatch can duplicate queue work,
  run one callback concurrently, delay an enabled tasklet, or deadlock.

  Exit condition: Rust can own the tasklet layout, queue storage, bit and
  atomic operations, wait delivery, and interrupt boundary.

noirqdebug storage and diagnostic boundary
  Status: ``boundary-retained``.

  Owner: ``include/linux/irq-spurious-rust.h``,
  ``kernel/irq/spurious.c``, and ``rust/kernel/irq_spurious.rs``.

  Reason: The module parameter storage and printk diagnostic are shared C
  interfaces. Rust owns the state update and diagnostic order.

  Test: Five SMP1 and five SMP4 runs save, clear, set, check, and restore the
  parameter through the production setup entry.

  Risk: A storage or diagnostic mismatch can report a state different from
  the runtime module parameter.

  Exit condition: Rust can own the module parameter storage and retained
  diagnostic without ABI changes.

Kobject layout and state
  Status: ``boundary-retained``.

  Owner: ``include/linux/kobject.h``.

  Reason: C callers and retained sysfs and kset paths share the intrusive
  layout, registration bitfields, delayed-work member, and type pointer.

  Test: Native, fallback, C-only, KASAN, lockdep, PREEMPT_RT, and debug
  delayed-release runs exercise initialization, reinitialization, hierarchy
  removal, and final cleanup.

  Risk: A layout or state mismatch can corrupt registration state or release
  a live object.

  Exit condition: A Rust-owned kobject type and safe state interface replace
  direct C field access.

Kobject diagnostics
  Status: ``boundary-retained``.

  Owner: ``lib/kobject.c``.

  Reason: Invalid-pointer, missing-type, reinitialization, and uninitialized
  reference diagnostics use kernel log and stack tracing facilities shared
  with C callers.

  Test: The invalid-initialization KUnit case runs in native, fallback, and
  C-only configurations.

  Risk: A diagnostic mismatch can hide a recoverable initialization error or
  change historical behavior.

  Exit condition: Rust diagnostics preserve the formatting, stack trace, and
  recoverability contracts.

Kobject hierarchy helpers
  Status: ``boundary-retained``.

  Owner: ``lib/kobject.c`` and ``include/linux/kobject-rust.h``.

  Reason: Rust hierarchy and cleanup policy needs narrow access to sysfs group
  and directory removal, kset list removal, uevent delivery, string and
  memory allocation, and debug delayed-work setup.

  Test: Explicit removal, rename, move, automatic cleanup, and debug delayed
  release cases pass under native SMP1/SMP4, fallback, C-only, KASAN,
  lockdep, and PREEMPT_RT.

  Risk: A helper can change lock scope, ownership, event order, or allocation
  lifetime and corrupt the hierarchy or leak a reference.

  Exit condition: Safe reusable Rust abstractions replace these helpers
  without adding a generic C lifecycle adapter.

Kobject export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/kobject.c`` and ``rust/Makefile``.

  Reason: Five ordinary entries retain a non-GPL export class while generated
  Rust exports use the GPL class. The GPL rename and move entries use native
  Rust export generation.

  Test: ``Module.symvers`` records the original five ordinary and two GPL
  classes. The generated Rust GPL export header excludes the ordinary names.
  Native, fallback, and C-only module builds pass.

  Risk: Duplicate exports or a class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Kobject variadic add and naming ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/kobject.h`` and ``lib/kobject.c``.

  Reason: ``kobject_add()``, ``kobject_init_and_add()``, and
  ``kobject_set_name()`` accept C variadic arguments and format strings. Their
  existing callers cross the module ABI, and the registration path is still
  shared with C hierarchy code.

  Test: Add, initialization-and-add, rename, and hierarchy tests exercise the
  boundary in native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs.

  Risk: A replacement can change format handling, allocation ownership, or
  ABI behavior for existing C callers.

  Exit condition: Rust supports the established variadic ABI without an
  opaque generic wrapper, or every in-tree caller moves to a safe typed
  interface.

Kset layout and embedded state
  Status: ``boundary-retained``.

  Owner: ``include/linux/kobject.h`` and ``lib/kobject.c``.

  Reason: C callers share the kset layout, embedded kobject, intrusive list,
  spinlock, uevent operations, parent hierarchy, and static kobject type.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  initialization, registration, lookup, unregistration, and concurrent
  lookup.

  Risk: A layout or ordering mismatch can corrupt the kobject hierarchy,
  release a live object, or leak a failed registration.

  Exit condition: A Rust-owned kset type and safe embedded-object interface
  replace direct C field access.

Kset C primitive helpers
  Status: ``boundary-retained``.

  Owner: ``lib/kobject.c`` and ``include/linux/kobject-rust.h``.

  Reason: Kset lifecycle policy needs narrow access to list and spinlock
  initialization, internal kobject registration, sysfs and uevent delivery,
  naming and allocation, and the static kset type.

  Test: Duplicate-name creation verifies failed sysfs registration and
  rollback. Concurrent lookup verifies locked traversal and conditional
  reference acquisition.

  Risk: A helper can change lock scope, initialization order, ownership, or
  sysfs behavior and invalidate the Rust lifecycle.

  Exit condition: Safe reusable Rust abstractions replace these helpers
  without adding a C lifecycle adapter.

Kset export metadata and unexported init
  Status: ``boundary-retained``.

  Owner: ``lib/kobject.c`` and ``rust/Makefile``.

  Reason: ``kset_register()`` and ``kset_unregister()`` retain non-GPL
  exports, Rust generates GPL exports for lookup and dynamic creation, and
  ``kset_init()`` remains internal.

  Test: Native, fallback, and C-only ``Module.symvers`` files preserve the
  four public export classes and omit ``kset_init()``.

  Risk: A duplicate export or class change can break module compatibility or
  expose an internal entry.

  Exit condition: Rust export metadata supports ordinary, GPL, and internal
  entries without C export entries or skip lists.

Interval tree layout and iterator state
  Status: ``boundary-retained``.

  Owner: ``include/linux/interval_tree.h``.

  Reason: C callers share the intrusive interval node, cached red-black root,
  augmented subtree endpoint, and used or hole span iterator layout.

  Test: Native, fallback, and C-only KUnit runs exercise ordering, subtree
  maxima, overlap traversal, and the complete span state machine.

  Risk: A layout or endpoint-type change can invalidate direct Rust access or
  alter inclusive range behavior.

  Exit condition: A Rust-owned interval tree type and iterator API replace the
  shared C layouts.

Augmented red-black tree helpers
  Status: ``boundary-retained``.

  Owner: ``lib/interval_tree.c`` and ``include/linux/interval-tree-rust.h``.

  Reason: Intrusive node linking, cached-leftmost insertion, and cached
  augmented erase depend on shared red-black tree layouts and callbacks.

  Test: Interval tree KUnit runs cover every public entry, and the adjacent
  Rust red-black tree suite passes four of four cases.

  Risk: A callback or rotation mismatch can corrupt subtree maxima or cached
  tree state during insertion or removal.

  Exit condition: Rust owns complete intrusive interval tree integration
  without C link or erase callbacks.

Red-black tree layout and color encoding
  Status: ``boundary-retained``.

  Owner: ``include/linux/rbtree_types.h`` and ``include/linux/rbtree.h``.

  Reason: C and Rust access the same intrusive node, cached root, linked-node,
  parent pointer, and color fields.

  Test: Native, fallback, and C-only KUnit runs check color invariants,
  black-height, traversal order, linked order, augmentation, and replacement.

  Risk: A layout or parent-color encoding change can corrupt both the tree and
  lockless lookup assumptions.

  Exit condition: A Rust-owned tree and node representation replaces the
  shared C layouts.

Red-black tree export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/rbtree.c`` and ``rust/Makefile``.

  Reason: Ten historical symbols use non-GPL exports while
  ``rb_erase_linked()`` and the internal augmented erase bridge use GPL
  exports.

  Test: ``vmlinux.symvers`` records the ten non-GPL exports and two GPL
  exports, and the generated Rust GPL header excludes the ten historical
  non-GPL names.

  Risk: A duplicate export or class change can break module loading and binary
  compatibility.

  Exit condition: Rust export metadata supports all original export classes
  without C metadata.

Augmented red-black erase dispatch
  Status: ``boundary-retained``.

  Owner: ``include/linux/rbtree_augmented.h`` and
  ``rust/kernel/rbtree/native.rs``.

  Reason: The inline augmented erase interface coordinates callback
  propagation, node replacement, and rebalancing as one operation.

  Test: Native, fallback, and C-only KUnit runs exercise augmented insertion,
  removal, and rotations.

  Risk: A callback or rebalance mismatch can corrupt subtree aggregates or
  detach the wrong child.

  Exit condition: Rust owns the complete augmented erase interface and no
  internal C-to-Rust bridge remains.

Priority-list layout and list primitives
  Status: ``boundary-retained``.

  Owner: ``include/linux/plist.h``, ``include/linux/plist_types.h``, and
  ``lib/plist.c``.

  Reason: C callers share the intrusive head, node, priority bucket, and
  common ``list_head`` representation.

  Test: Native, fallback, and C-only KUnit runs check priority order, FIFO
  order, bucket promotion, requeue, and debug validation.

  Risk: A layout or list primitive change can corrupt bucket links or break
  list hardening and barriers.

  Exit condition: Rust owns the complete intrusive representation and list
  primitive contract.

Priority-list diagnostics
  Status: ``boundary-retained``.

  Owner: ``lib/plist.c`` and ``include/linux/plist-rust.h``.

  Reason: ``WARN_ON()``, ``BUG_ON()``, and the optional full-list validation
  require kernel diagnostic infrastructure.

  Test: Every native and fallback run enables ``CONFIG_DEBUG_PLIST`` and runs
  its boot self-test together with the KUnit suite.

  Risk: A changed diagnostic can mask a corrupt bucket or alter the fatal
  requeue contract.

  Exit condition: Rust diagnostics preserve the warning, fatal, and optional
  validation behavior with no C diagnostic bridge.

Unexported Rust public symbols
  Status: ``boundary-retained``.

  Owner: ``rust/Makefile``.

  Reason: Automatic Rust exports are GPL, while the selected symbols
  intentionally have no module export.

  Test: ``vmlinux.symvers`` contains none of the names in the
  unexported-symbol list, and the generated Rust export header excludes every
  listed name.

  Risk: An automatic export can unintentionally expand the module ABI.

  Exit condition: Rust export generation supports per-symbol unexported
  status without the skip list.

List sort layout and comparator ABI
  Status: ``boundary-retained``.

  Owner: ``include/linux/list.h`` and ``include/linux/list_sort.h``.

  Reason: C callers share the intrusive ``list_head`` layout and comparator
  callback ABI with Rust.

  Test: Native, fallback, and C-only KUnit runs check ordering, stability,
  edge cases, poisoning, and restored list links.

  Risk: A layout or callback change can corrupt list links or invoke the
  comparator with an invalid calling convention.

  Exit condition: Rust owns the complete intrusive list representation and
  comparator interface.

List sort export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/list_sort.c`` and ``rust/Makefile``.

  Reason: ``list_sort()`` retains its historical non-GPL export class while
  generated Rust exports use the GPL class.

  Test: ``vmlinux.symvers`` records ``EXPORT_SYMBOL(list_sort)`` and the
  generated Rust GPL export header excludes the symbol.

  Risk: A duplicate export or class change can break module loading and
  binary compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

List LRU layout
  Status: ``boundary-retained``.

  Owner: ``include/linux/list_lru.h``.

  Reason: C and Rust access the same intrusive ``list_head``, node, slice,
  memory-cgroup slice, and memory-cgroup-aware xarray layouts.

  Test: Native, fallback, and C-only KUnit runs exercise add, delete,
  isolate, count, object-backed operations, every walk status, and concurrent
  workers on the same shared layouts.

  Risk: A layout change can invalidate direct Rust field access or make a C
  helper operate on the wrong slice or counter.

  Exit condition: Rust-owned types and accessors replace the shared C layouts.

List LRU locking and memory-cgroup resolution
  Status: ``boundary-retained``.

  Owner: ``mm/list_lru.c`` and ``include/linux/list_lru-rust.h``.

  Reason: Spinlock and interrupt modes, RCU protection, object page-to-memcg
  lookup, dying-memcg traversal, and xarray slice iteration depend on MM and
  locking internals shared with C.

  Test: Native SMP1/SMP4, KASAN, lockdep, and PREEMPT_RT runs execute locked,
  interrupt, RCU, retry, stop, and concurrent paths.

  Risk: A lock-mode or lifetime mismatch can leave a slice locked, use a dead
  memcg, or expose a reparented slice.

  Exit condition: Rust owns the complete lock, RCU, memcg, and xarray lifetime
  contract.

List LRU lifecycle and memory-cgroup slices
  Status: ``boundary-retained``.

  Owner: ``mm/list_lru.c``.

  Reason: Initialization, destruction, dynamic per-memcg slice allocation,
  and reparenting retain their existing C lifecycle and allocation rules.

  Test: Every configuration uses C-initialized list LRUs and runs the full
  suite in native, fallback, pure C, KASAN, lockdep, and PREEMPT_RT builds.

  Risk: Incorrect allocation or reparent ordering can corrupt slice counts or
  detach live objects from the selected memcg.

  Exit condition: Rust owns list LRU allocation, destruction, and memcg
  reparenting with equivalent lifetime rules.

List LRU export metadata
  Status: ``boundary-retained``.

  Owner: ``mm/list_lru.c`` and ``rust/Makefile``.

  Reason: Nine node-local functions retain GPL exports, while three public
  helpers and two caller-locked helpers have no module export.

  Test: ``vmlinux.symvers`` records the nine GPL exports, and the generated
  Rust GPL export header excludes all five unexported helpers.

  Risk: A duplicate export or class change can break module compatibility or
  expose an internal caller-locked interface.

  Exit condition: Rust export metadata supports per-symbol export and
  unexported status without the skip list.

Generic radix tree layouts and inline API
  Status: ``boundary-retained``.

  Owner: ``include/linux/generic-radix-tree.h``.

  Reason: C and Rust access the tagged root, interior child array, leaf data
  union, iterator, and type-aware container macros through one shared ABI.

  Test: Native, fallback, and C-only KUnit runs exercise shallow and deep
  trees, sparse entries, non-power-of-two objects, and repeated concurrent
  allocation.

  Risk: A layout, depth encoding, or offset-conversion change can make Rust
  traverse the wrong node or return a misaligned leaf entry.

  Exit condition: Rust-owned tree, node, iterator, and container interfaces
  replace the generic radix tree macros and layouts.

Generic radix tree atomic helpers
  Status: ``boundary-retained``.

  Owner: ``rust/helpers/genradix.c``.

  Reason: Root and child publication require kernel release compare-exchange,
  read-once child loads, and null exchange semantics.

  Test: Native SMP4, KASAN, lockdep, and PREEMPT_RT runs execute concurrent
  root and child allocation paths.

  Risk: A weaker or mismatched atomic primitive can publish an uninitialized
  child, lose an allocated node, or expose an incomplete tree.

  Exit condition: Rust owns equivalent layout-aware atomic publication and
  release primitives.

Generic radix tree allocation and release primitives
  Status: ``boundary-retained``.

  Owner: ``include/linux/generic-radix-tree.h`` and
  ``rust/helpers/genradix.c``.

  Reason: Zeroed page allocation, page release, and leaf data access retain
  the kernel allocator, memory-tagging, and layout contracts.

  Test: Every configuration checks zeroed pages, preallocated-node reuse,
  recursive release, and tree reset.

  Risk: An allocation or release mismatch can leak nodes, return nonzero
  entries, or free a published subtree.

  Exit condition: Rust owns allocation and release with equivalent zeroing,
  reuse, and lifetime behavior.

Generic radix tree export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/generic-radix-tree.c`` and ``rust/Makefile``.

  Reason: All six public symbols retain ordinary non-GPL exports while
  generated Rust exports use the GPL class.

  Test: ``vmlinux.symvers`` records six ``EXPORT_SYMBOL`` entries, and the
  generated Rust GPL export header excludes all six names.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

B+Tree layouts and geometry
  Status: ``boundary-retained``.

  Owner: ``include/linux/btree.h``.

  Reason: C and Rust access the same tree head, geometry, node arrays, key
  slots, and value slots through one shared layout.

  Test: Native, fallback, and C-only traversal, structural, and visitor
  suites exercise 32-bit, 64-bit, and 128-bit keys in multi-level trees.

  Risk: A layout or geometry change can make Rust read or write the wrong key
  or value slot.

  Exit condition: Rust-owned tree, geometry, node, and key representations
  replace the shared C layout.

B+Tree allocation and lifecycle
  Status: ``boundary-retained``.

  Owner: ``include/linux/btree-rust.h`` and ``lib/btree.c``.

  Reason: Zeroed mempool allocation, node release, geometry objects,
  initialization, destruction, allocator callbacks, and module setup retain
  kernel allocator and lifecycle contracts.

  Test: Native, fallback, and C-only suites check root growth, split rollback,
  failed allocations, merge ownership, node release, and tree reuse.

  Risk: An allocation or release mismatch can leak nodes, use a freed node,
  or attach a node from the wrong mempool.

  Exit condition: Rust owns node allocation, release, geometry setup, and tree
  lifecycle with equivalent zeroing and ownership behavior.

B+Tree typed visitor callbacks
  Status: ``boundary-retained``.

  Owner: ``include/linux/btree.h`` and ``lib/btree.c``.

  Reason: The four public typed visitor adapters retain the existing 32-bit,
  64-bit, and 128-bit callback signatures while Rust uses the shared machine
  word key representation.

  Test: Native, fallback, and C-only visitor suites check callback keys,
  descending order, stable indices, counts, grim release, and tree reuse.

  Risk: A callback-ABI change can corrupt typed keys or break visitor
  compatibility.

  Exit condition: Rust directly supplies compatible typed visitor interfaces
  for every public key width.

Kernel FIFO layout and inline API
  Status: ``boundary-retained``.

  Owner: ``include/linux/kfifo.h``.

  Reason: C and Rust access the same index, mask, element-size, storage
  pointer, scatterlist, and record-prefix layout through the inline API.

  Test: Native, fallback, and C-only KUnit runs exercise in-place and pointer
  FIFOs, wrap-around, element scaling, records, user copies, and DMA ranges.

  Risk: A layout or inline-contract change can make Rust use the wrong range
  or publish an index before the corresponding data is visible.

  Exit condition: Rust-owned FIFO and inline container interfaces replace the
  shared C representation.

Kernel FIFO allocation and initialization
  Status: ``boundary-retained``.

  Owner: ``lib/kfifo.c``.

  Reason: Buffer allocation, NUMA-node placement, devres release, and
  caller-provided storage lifetime retain kernel allocator contracts.

  Test: Every configuration checks allocated and caller-provided FIFO setup,
  invalid sizes, element sizes, release, and reuse.

  Risk: An allocation or reset mismatch can leak storage or leave stale
  indices visible to Rust.

  Exit condition: Rust owns FIFO allocation and initialization with
  equivalent device-managed storage and lifetime behavior.

Kernel FIFO copy and scatterlist helpers
  Status: ``boundary-retained``.

  Owner: The architecture user-access layer, ``smp_wmb()``, and
  ``rust/helpers/scatterlist.c``.

  Reason: User copies, publication barriers, and scatterlist mutation remain
  architecture and kernel-helper boundaries.

  Test: Native, fallback, and C-only KUnit runs cover partial user copies,
  wrap splitting, DMA segment creation, and mapped-address preservation.

  Risk: A missing barrier or helper mismatch can expose partial records or
  corrupt DMA metadata.

  Exit condition: Rust-owned equivalents preserve the architecture ordering,
  user-access, and scatterlist contracts.

Kernel FIFO export metadata
  Status: ``boundary-retained``.

  Owner: ``lib/kfifo.c`` and ``rust/Makefile``.

  Reason: All twenty out-of-line symbols retain ordinary non-GPL exports while
  generated Rust exports use the GPL class.

  Test: ``vmlinux.symvers`` records twenty ``EXPORT_SYMBOL`` entries, and the
  generated Rust GPL export header excludes all twenty names.

  Risk: A duplicate export or class change can break module compatibility.

  Exit condition: Rust export metadata supports the original non-GPL class
  without C export entries.

Pending signal dequeue shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/signal_dequeue.c``,
  ``include/linux/sched/signal.h``, and
  ``include/linux/signal-dequeue-rust.h``.

  Reason: C and Rust access the same intrusive ``sigpending`` and ``sigqueue``
  layouts. Static signal queue collection, synchronous removal, pending
  recalculation, POSIX timer operations, signal classification, and the
  signal-handler lock assertion remain C internals.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  local and shared queues, synchronous signals, duplicate retention, blocking,
  the stop marker, and adjacent signal state machines at SMP1 and SMP4.

  Risk: A queue-layout, callback, timer, or lock-contract change can make Rust
  remove the wrong entry or recalculate pending state out of order.

  Exit condition: Rust owns the signal queue representation and all queue
  mutation, timer, classification, and lock contracts used by dequeue.

Pending signal recalculation shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/signal_pending_recalc.c``,
  ``include/linux/sched/signal.h``, and
  ``include/linux/signal-pending-recalc-rust.h``.

  Reason: C and Rust access the same task, signal-set, job-control, and
  cgroup-freezer state. Thread flags, freezer queries, signal-handler locking,
  and ordinary export metadata remain C interfaces.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  local and shared pending sets, blocked signals, job-control reasons, cgroup
  freezing, stale-flag clearing, and the fork lock wrapper at SMP1 and SMP4.

  Risk: A thread-flag, freezer, or lock-contract change can make Rust publish
  the wrong pending state or clear a flag outside the valid current-task
  context.

  Exit condition: Rust owns the referenced task and signal state, thread-flag
  operations, freezer queries, signal-handler locking, and export metadata.

Signal wakeup state shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/signal_wake_state.c``,
  ``include/linux/sched/signal.h``,
  ``include/linux/signal-wake-state-rust.h``, and ``rust/Makefile``.

  Reason: C and Rust access the same task and signal-handler state. Task
  thread flags, the scheduler wakeup, the cross-CPU process kick, the
  lockdep assertion, and export metadata remain C boundaries.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  sleeping and running targets, successful scheduler wakeup, the kick
  fallback, and adjacent signal state machines at SMP1 and SMP4.

  Risk: A thread-flag, scheduler, kick, or lock-contract change can make Rust
  publish pending state without waking the target or wake the wrong state.

  Exit condition: Rust owns the referenced task state, thread flags,
  scheduler wakeup, process kick, lock assertion, and export metadata.

Signal preparation shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/prepare_signal.c``,
  ``include/linux/prepare-signal-rust.h``, and ``rust/Makefile``.

  Reason: C and Rust access the same signal sets, intrusive queues, thread
  group, job-control state, ptrace state, scheduler state, and ignored-signal
  policy. Mask construction, queue cleanup, traversal, trap scheduling,
  wakeup, and stop flags remain C interfaces.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  group exit, stop and continue cleanup, seized and non-seized threads,
  notification selection, ignored signals, and adjacent signal state
  machines at SMP1 and SMP4.

  Risk: A queue, traversal, ptrace, wake, or ignored-policy change can make
  Rust preserve the wrong pending state or suppress delivery.

  Exit condition: Rust owns the signal-set, queue, thread, ptrace, wake,
  stop-flag, and ignored-policy representations used by preparation.

Signal completion shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/complete_signal.c``,
  ``include/linux/complete-signal-rust.h``, and ``rust/Makefile``.

  Reason: C and Rust access the same signal sets, task flags, thread group,
  fatal-signal policy, job-control bits, and scheduler state. Signal-bit
  operations, classification, traversal, task inspection, job-control
  cleanup, and wakeup remain C interfaces.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  suggested targets, blocked PID signals, target scans, no-candidate returns,
  fatal group exit, coredump deferral, and finite wakeups at SMP1 and SMP4.

  Risk: A target, fatal, group-exit, task-state, or wake change can wake the
  wrong thread or expose an incomplete group-exit state.

  Exit condition: Rust owns the signal sets, task and thread selection state,
  fatal policy, job-control cleanup, and wake contracts used by completion.

Locked signal insertion shared boundary
  Status: ``boundary-retained``.

  Owner: ``kernel/signal.c``, ``rust/helpers/send_signal.c``,
  ``include/linux/send-signal-rust.h``, and ``rust/Makefile``.

  Reason: C and Rust access the same queues, intrusive lists, signal sets,
  credentials, delayed multiprocess list, and generation tracepoint. Queue
  allocation, list insertion, bit operations, credential formatting, and
  tracing remain C interfaces.

  Test: Native, fallback, C-only, KASAN, lockdep, and PREEMPT_RT runs exercise
  exit rejection, preparation rejection, legacy de-duplication, allocation
  skipping, real-time queues, pending publication, multiprocess updates, and
  trace results at SMP1 and SMP4.

  Risk: A queue, list, signal-set, credential, or trace change can lose a
  signal, corrupt pending state, or report a false generation result.

  Exit condition: Rust owns the queue representation, allocation policy,
  credential and payload representation, pending state, delayed list, and
  generation trace contract.

The lock-less list boundary is valid only while the inline producer paths,
intrusive layouts, and atomic semantics remain shared ABI. A boundary entry
does not transfer policy, retry decisions, state transitions, or exported
production entry points back to C.

The klist boundary is valid only while initialization, blocking removal,
task wakeup, and shared primitive behavior remain outside the migrated entry
scope. The retained C functions do not select insertion, reference, deletion,
attachment, or traversal policy.

The object-pool boundary is valid only while the packed pool and slot layouts,
inline pop and push paths, CPU topology, allocation fallback, and refcount
atomics remain named C boundaries. Rust defines all four lifecycle entries
and owns every validation, distribution, callback, cleanup, reference, drain,
and release decision.

The reference-counting boundary is valid only while the shared counter layout,
saturation encoding, architecture atomics and barriers, lock primitives,
warning sites, and ordinary export metadata remain named C boundaries. Rust
defines every public entry and owns every transition, limit, saturation,
conditional-lock, and held-lock decision.

The per-CPU reference boundary is valid only while the shared layout and
flags, inline get/put paths, allocation, switch locking, RCU queueing,
per-CPU collection, atomic operations, diagnostics, and callback ABI remain
named C boundaries. Rust defines every public lifecycle entry and owns every
initialization, switch, confirmation, release, reinitialization, and
resurrection decision.

The lockref boundary is valid only while the packed layout, architecture
operations, lock debugging initialization, and non-GPL export metadata remain
named C boundaries. Rust owns initialization of the count, every reference
transition, state classification, and fallback decision.

The kref boundary is valid only while the shared layout, compile-time
initializer, refcount and lock primitives, release callback ABI, and ordinary
export metadata remain named C boundaries. Rust defines every public lifecycle
entry and owns every reference and release decision.

The decrement-and-lock boundary is valid only while architecture atomics,
lock and IRQ primitives, and ordinary export metadata remain named C
boundaries. Rust defines every public protocol entry and owns every decrement,
slow-path, and held-lock decision.

The completion boundary is valid only while the shared completion layout,
inline initialization, task and signal primitives, scheduler timeout calls,
simple-wait operations, PREEMPT_RT assertion, and export metadata remain named
C boundaries. Rust defines every public entry and owns every count, wait,
timeout, signal, wake, and consumption decision.

The semaphore boundary is valid only while the shared layout and
initialization, raw lock and interrupt transitions, task-state and signal
queries, scheduling, intrusive list and wake queue primitives, hung-task and
trace accounting, sleep assertion, and ordinary export metadata remain named
C boundaries. Rust defines every public entry and owns every count, fast path,
waiter, signal, timeout, handoff, wake-selection, and concurrent exclusion
decision.

The simple wait queue boundary is valid only while the shared queue and wait
layouts, construction macros, raw lock and list helpers, task-state and signal
queries, scheduler wakeup, and export metadata remain named C boundaries.
Rust defines every public entry and owns every initialization, membership,
wake-selection, wake-all, signal, cleanup, and state-order decision.

The wait queue boundary is valid only while the shared queue and entry
layouts, construction macros, raw lock and list helpers, task-state and signal
queries, scheduler actions, barrier and poll primitives, and mixed export
metadata remain named C boundaries. Rust defines every public and internal
entry and owns every insertion, callback, autoremove, woken, signal, finish,
exclusive-budget, wake-variant, and POLLFREE decision.

The bit and variable wait boundary is valid only while the shared key and
entry layouts, hashed table, callers' construction macros, atomic bit
primitives, task and jiffies reads, scheduler actions, signal queries, timeout
comparison, and mixed export metadata remain named C boundaries. Rust defines
every exported entry and the variable-key helper and owns every queue
selection, key match, wait loop, action result, deadline, and wake decision.

The RCU wait boundary is valid only while the shared wait layout, caller
condition expansion, RCU and task-state primitives, signal queries, scheduler
selection, wakeup, and ordinary and GPL export metadata remain named C
boundaries. Rust defines every public entry and owns every publication,
condition, timeout, signal, scheduling, cleanup, and wake-order decision.

The closure boundary is valid only while the shared closure and wait-list
layouts, atomic and barrier primitives, whole-layout clearing, lock-less list
operations, workqueue and scheduler primitives, debug storage, diagnostics,
and ordinary export metadata remain named C boundaries. Rust defines every
public entry and owns every initial count, parent acquisition, running-state,
reference admission, wait, callback, release, timeout, and debug-state
decision.

The scheduler wake boundary is valid only while the wake-queue head, node, and
task layouts, normal-state and wake-flag constants, wait-queue layout, warning
formatting, ordinary export metadata, and task wakeup fallback remain named C
boundaries. Rust defines all direct wake and deferred queue entries and owns
every mask, validation, queue, reference, and wake-order decision.

The task work boundary is valid only while the shared task work-list and
callback layout, task PI lock, atomic primitives, notification flags,
diagnostics, IRQ work, scheduler progress, and export-class policy remain
named C boundaries. Rust defines every public entry and owns every callback
initialization, pending observation, enqueue, cancellation, detachment,
dispatch, exit, and reentrant-drain decision.

The pending signal dequeue boundary is valid only while the intrusive signal
queue layouts, static queue collection and removal, pending recalculation,
POSIX timer operations, signal classification, and signal-handler lock
assertion remain named C boundaries. Rust defines every production dequeue
entry and owns every queue-class, signal-number, synchronous-priority,
timer-retry, stop-marker, and pending-bit decision.

The pending signal recalculation boundary is valid only while the shared task
and signal layouts, job-control state, thread-flag operations, cgroup and
freezer queries, signal-handler locking, and ordinary export metadata remain
named C boundaries. Rust defines all three production entries and owns every
pending-set, freezer, stale-flag, current-task, and fork lock decision.

The signal wakeup state boundary is valid only while the shared task and
signal-handler state, lock assertion, thread-flag operation, scheduler
wakeup, process kick, and unexported symbol policy remain named C boundaries.
Rust defines the production entry and owns every pending-state publication,
wake-mask, wake-attempt, and kick decision.

The signal preparation boundary is valid only while the signal-set masks,
queue cleanup, thread traversal, ptrace trap, wakeup, stop flags,
ignored-signal policy, and unexported symbol policy remain named C
boundaries. Rust defines the production entry and owns every exit, stop,
continue, notification, and delivery decision.

The signal completion boundary is valid only while the signal-bit operations,
fatal classification, thread traversal, task inspection, job-control cleanup,
wakeup, and unexported symbol policy remain named C boundaries. Rust defines
the production entry and owns every target, group-exit, coredump, and final
wake decision.

The locked signal insertion boundary is valid only while queue allocation,
intrusive-list insertion, signal-set operations, credential formatting,
tracing, and unexported symbol policy remain named C boundaries. Rust defines
the production entry and owns every admission, de-duplication, allocation,
payload, pending, multiprocess, completion, and trace-result decision.

The address-space lifetime boundary is valid only while the shared
``mm_users`` layout, task flags, task lock, task-mm access, sleep diagnostic,
finalization destination, asynchronous work storage, and callback remain named
C boundaries. Rust defines every public entry and owns every acquisition,
count, release, and queue decision.

The address-space construction and copy boundary is valid only while the slab
allocator, field constructors, architecture and scheduler hooks, RSS counters,
VMA duplication, binary-format references, and scheduler-cache setup remain
named C boundaries. Rust defines both production entries and owns every
construction, failure, duplication, and publication decision.

The address-space mapping teardown boundary is valid only while notifier
release, mmap locking, maple-tree operations, VMA removal, TLB gathering,
page-table removal, architecture hooks, tracing, accounting, and private state
layout remain named C boundaries. Rust defines the production entry and owns
every lock transition, iteration, teardown, OOM publication, and accounting
decision.

The address-space VMA-tree duplication boundary is valid only while mmap
locking, maple-tree operations, VMA allocation and clone, memory policy,
reverse-map insertion, page-range copying, architecture duplication,
userfaultfd records, partial teardown, and private state layout remain named C
boundaries. Rust defines the production entry and owns every lock-order,
iteration, duplication, failure, rollback, accounting, and completion decision.

The address-space range-unmapping boundary is valid only while current-mm field
access, mmap locking, ``TASK_SIZE``, maple-tree lookup, aligned unmapping,
userfaultfd completion, and the iterator and list layouts remain named C
boundaries. Rust defines both production entries and owns every validation,
alignment, lookup, unlock, dispatch, and completion-order decision.

The aligned range-unmapping boundary is valid only while C stack storage,
initialization, the private detached-tree and VMA-unmap layouts, the
synchronous callback contract, and the named primitive helpers remain
boundaries. Rust defines the production entry and owns every gather, clear,
rollback, accounting, cleanup, validation, and release decision.

The IRQ work boundary is valid only while the shared work and callback layout,
per-CPU lists, interrupt delivery, hotplug and PREEMPT_RT worker lifecycle,
diagnostics, low-level synchronization primitives, and export policy remain
named C boundaries. Rust defines every public entry and owns every claim,
queue, state, drain, dispatch, tick, and synchronization decision.

The IRQ event boundary is valid only while the shared descriptor and action
layouts, handler callback ABI, tracing and duration helpers, interrupt and
descriptor locking, thread flags, scheduler wakeup, randomness, and unexported
entry policy remain named C boundaries. Rust defines every production entry
and owns every traversal, result, wake, oneshot, active-count, and lifecycle
decision.

The IRQ resend boundary is valid only while the shared descriptor and resend
queue layouts, raw lock, hlist operations, tasklet storage and scheduling,
irqchip callbacks, flow-handler invocation, and unexported entry policy remain
named C boundaries. Rust defines every production entry and owns every level,
replay, pending, retrigger, nesting, deduplication, and drain-order decision.

The IRQ spurious boundary is valid only while shared descriptor fields,
jiffies arithmetic, diagnostics, full descriptor scans, IRQ disabling, timer
rearming, and unexported entry policy remain named C boundaries. Rust defines
the production entry and owns every polling, result, threaded-accounting,
window, misroute, threshold, and terminal-state decision.

The tasklet softirq state boundary is valid only while the shared tasklet
layout, SCHED and RUN bits, atomic count, memory barriers, wait primitives,
per-CPU queues, softirq vectors, and interrupt boundary remain named C
boundaries. Rust defines all seven production entries and owns every
admission, claim, count, barrier, wait, and ordering decision.

The timer queue boundary is valid only while intrusive timer queue layouts,
inline accessors, red-black tree primitives, and caller serialization remain
named C boundaries. Rust defines every out-of-line public entry and owns every
ordered search, link, cached-root, deletion, successor, and linked-chain
decision.

The high-resolution timer boundary is valid only while the shared timer
layouts, raw locks, debug objects, tracepoints, time sampling, opaque clock
event fields, task state, callback invocation, and timekeeping bridges remain
named C boundaries. Rust defines every ordinary public entry and the internal
interrupt, queue, next-event, and deferred-rearm entries. Rust owns every
startup, queue, expiry, interrupt, rearm, migration, cancellation, forwarding,
and sleeper decision.

The kobject boundary is valid only while the shared layout, bitfields,
diagnostics, hierarchy and cleanup helpers, variadic entry points, and export
metadata remain named C boundaries. Rust defines every migrated public entry
and owns every initialization, reference, removal, rename, move, cleanup, and
release decision.

The interval tree boundary is valid only while the intrusive node, cached
red-black tree layout, augmented callback interface, and two narrow C helpers
remain shared infrastructure. Rust defines every public entry and owns start
ordering, overlap policy, subtree maximum updates, and span transitions.

The red-black tree boundary is valid only while the shared node encoding,
intrusive layouts, augmented callback interface, internal erase bridge, and
historical export metadata remain named boundaries. Rust defines every public
entry and owns every tree mutation and traversal decision.

The priority-list boundary is valid only while the intrusive representation,
raw list primitives, diagnostics, and unexported ABI policy remain named C
boundaries. Rust defines every public entry and owns every placement, bucket,
and requeue decision.

The list sort boundary is valid only while the shared list layout, comparator
ABI, and historical export metadata remain named boundaries. Rust defines the
public entry and owns every merge, pending-list, stability, and final-link
decision.

The list LRU boundary is valid only while the shared layouts, lock and
interrupt modes, RCU and memory-cgroup resolution, initialization and
destruction, and dynamic slice allocation and reparenting remain named C
boundaries. Rust defines every node-local public entry and owns every item,
count, scan, and walk transition.

The generic bit-search boundary is valid only while the shared
``unsigned long`` bitmap layout, inline public interface, random-number
primitive, and ordinary export metadata remain named boundaries. Rust defines
every public out-of-line search and owns every mask, traversal, count, and
selection decision.

The generic bitmap boundary is valid only while allocation, parsing,
formatting, storage operations, constant-foldable inline accessors, and
ordinary export metadata remain named boundaries. Rust defines every public
out-of-line bitmap operation and owns every mask, traversal, count, mapping,
selection, and conversion decision.

The Maple Tree load boundary is valid only while encoded roots, node layouts,
protected slot access, lockdep diagnostics, tracing, and ordinary export
metadata remain named C boundaries. Rust defines the public load entry and
owns every root, pivot, restart, and RCU lifetime decision.

The Maple Tree walk boundary is valid only while encoded nodes, traversal
metadata, protected access, and lockdep helpers remain named C boundaries.
Rust defines the public walk entry and owns every state normalization, range,
restart, and result transition.

The generic radix tree boundary is valid only while the tagged layouts,
inline container API, atomic publication helpers, allocation primitives, and
non-GPL export metadata remain named C boundaries. Rust defines every public
out-of-line entry and owns every growth, traversal, iteration, allocation
policy, and release transition.

The B+Tree boundary is valid only while the shared tree and node layouts,
mempool allocation primitives, typed visitor callbacks, geometry objects, and
lifecycle functions remain named C boundaries. Rust defines every public
algorithm entry and owns every traversal, update, structural, merge, visitor,
and reclamation decision.

The kernel FIFO boundary is valid only while the FIFO layout, allocation and
initialization, user-access and barrier helpers, scatterlist mutation, and
ordinary export metadata remain named C boundaries. Rust defines every public
out-of-line entry and owns every copy, framing, segment, and index decision.

Named-object creation
---------------------

Status: ``migrated``.

Evidence: :doc:`native-namei-create`.

Rust directly defines ``start_creating()``, ``start_creating_killable()``,
``start_creating_noperm()``, ``start_creating_dentry()``, and
``vfs_create()``. Rust owns permission prevalidation, parent lock acquisition,
creation lookup, dentry validation, mode preparation, security and delegation
ordering, filesystem callback dispatch, success-only notification, and every
unlock and error path.

C retains dentry, inode, qstr, idmap, and delegated-inode layouts. C also
retains inode locking, lookup and dentry primitives, LSM and lease operations,
filesystem callbacks, fsnotify delivery, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with six
of six cases. Fallback and C-only passed SMP1 and SMP4 with four of four
behavior cases. Coverage includes all creation entries, direct positive,
negative, unhashed, wrong-parent, and dead-directory validation, missing
create callbacks, all ten failure-injection stages, success-only notification,
and four concurrent creators.

Named-object removal
--------------------

Status: ``migrated``.

Evidence: :doc:`native-namei-remove`.

Rust directly defines ``start_removing()``, ``start_removing_killable()``,
``start_removing_noperm()``, ``start_removing_dentry()``, and
``vfs_unlink()``. Rust owns permission prevalidation, parent and target lock
timing, removal lookup, dentry validation, deletion checks, swapfile and
mountpoint rejection, security and delegation ordering, filesystem callback
dispatch, mount detachment, notification selection, and every unlock and
error path.

C retains dentry, inode, qstr, idmap, and delegated-inode layouts. C also
retains inode locking, lookup and dentry primitives, LSM and lease operations,
filesystem callbacks, mount detachment, fsnotify delivery, and the complete
fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with five
of five cases. Fallback and C-only passed SMP1 and SMP4 with four of four
behavior cases. Coverage includes all removal entries, direct positive,
negative, unhashed, wrong-parent, and dead-directory validation, missing
unlink callbacks, all fifteen failure-injection stages, mount-detachment and
notification suppression, and four concurrent removers.

Native name rename
------------------

Status: ``migrated``.

Evidence: :doc:`native-namei-rename`.

Rust directly defines ``start_renaming()``, ``start_renaming_dentry()``,
``start_renaming_two_dentries()``, ``end_renaming()``, and ``vfs_rename()``.
Rust owns rename lookup, rename-domain and parent locking, ancestor trap
detection, replacement and exchange validation, deletion and creation checks,
cross-directory permissions, child lock ordering, delegation ordering,
filesystem callback dispatch, dentry movement, target retirement, mount
detachment, notifications, and every rollback and unlock path.

C retains dentry, inode, qstr, idmap, delegated-inode, snapshot, and rename-data
layouts. C also retains lookup, inode and rename-domain locking, permission and
LSM hooks, lease operations, filesystem callbacks, dentry relocation, mount
detachment, fsnotify delivery, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with four
of four cases. Fallback and C-only passed SMP1 and SMP4 with three of three
behavior cases. Coverage includes all rename preparation entries, ordinary
rename, replacement, exchange, same-inode fast return, ``RENAME_NOREPLACE``,
missing callbacks, all twenty-six stage counters, twenty-three injected
failures, and three success-only suppression injections for detach, dentry
movement, and notification. Four concurrent renamers also exercised the state
machine. Native and fallback builds retain five ordinary exports. An external
Proprietary module linked all five symbols against both trees. Native SMP1 and
fallback SMP1 KUnit smoke runs passed 4/4 and 3/3 cases.

Native hard links and symbolic links
------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-namei-link-symlink`.

Rust directly defines ``vfs_link()`` and ``vfs_symlink()``. Rust owns
destination creation validation, hard-link eligibility, source inode locking,
unlinked-file and temporary-file state transitions, hard-link limits,
delegation ordering, filesystem callback dispatch, notification ordering, and
every unlock and rollback path.

C retains dentry, inode, idmap, and delegated-inode layouts. C also retains
permission, inode state, inode locking, LSM and lease operations, filesystem
callbacks, fsnotify delivery, filename lookup and retry loops, and the complete
fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with eight
of eight cases. Fallback and C-only passed SMP1 and SMP4 with six of six
behavior cases. Coverage includes hard-link and symbolic-link success,
existing-target, append-only, immutable, unlinked, link-limit,
absent-callback, directory, cross-superblock, and callback failures,
temporary-file ``I_LINKABLE`` transition, all twenty-two stage counters,
nineteen injected failures, two success-only notification suppressions, and
four concurrent workers. Native and fallback builds retain two ordinary
exports. A Proprietary external module linked both symbols against either
tree.

Native mount namespaces
-----------------------

Status: ``migrated``.

Evidence: :doc:`native-mount-namespace`.

Rust directly defines ``copy_mnt_ns()`` and ``mntns_install()``. Rust owns
clone flag decoding, the reference-only fast path, copy policy, mount tree
traversal, namespace and mount lock order, root and working-directory
remapping, namespace publication, setns validation, namespace proxy
replacement, reference order, and every rollback path.

C retains mount namespace, mount, filesystem state, namespace proxy, and path
layouts. C also retains allocation, mount tree copy and traversal, locks,
capability checks, path lookup, filesystem path updates, namespace insertion,
reference primitives, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with seven
of seven cases. Fallback and C-only passed SMP1 and SMP4 with five of five
behavior cases. Coverage includes empty and complete copies, full tree
traversal, remapping, successful setns, all eighteen stage counters, eleven
injected failures, and four concurrent copy workers. Native, fallback, and
C-only production SMP1 and SMP4 boots reached the expected
missing-root-filesystem panic. Native and fallback symbol ownership checks
passed, and no production or helper symbol is exported.

Native unmount and propagation
------------------------------

Status: ``migrated``.

Evidence: :doc:`native-unmount-propagation`.

Rust directly defines ``path_umount()`` and ``umount_tree()``. Rust owns
path validation, expiry, forced-unmount notification, root remount selection,
namespace and mount lock order, busy checks, tree collection, propagation
expansion, cover selection, namespace accounting, detached queueing, and
notification order.

C retains mount, path, namespace, propagation, and list layouts. C also
retains security, capability, superblock, mountpoint, propagation,
notification, reference, and locking primitives plus the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
eight of eight cases. Fallback passed SMP1 and SMP4 with six of six behavior
cases. Coverage includes ordinary, busy, expiry, propagated, rejected, and
forced unmounts, direct tree teardown, all 41 stage counters, 26 injected
failures, cover selection, synchronous-flag suppression, and four concurrent
workers. Native, fallback, and C-only production boots reached the expected
missing-root-filesystem panic. Native, fallback, and C-only symbol ownership
checks passed.

Native truncate and metadata commit
-----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-truncate-metadata`.

Rust directly defines ``do_truncate()`` and ``notify_change()``. Rust owns
truncate attribute construction, privilege removal, inode lock order,
permission checks, timestamp normalization, set-id cleanup, mapping
validation, security and delegation order, filesystem dispatch, and
notification order.

C retains inode, dentry, idmap, attribute, file, and delegated-inode layouts.
C also retains locking, security, idmapping, delegation, filesystem callback,
notification, and simple-filesystem primitives plus the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
seven of seven cases. Fallback and C-only passed SMP1 and SMP4 with six of six
behavior cases. Coverage includes growth, shrink, mode changes, suid and sgid
cleanup, supplied timestamps, all 30 stage counters, 28 injected failures, and
four concurrent workers. Native, fallback, and C-only production boots reached
the expected missing-root-filesystem panic. Symbol ownership checks passed.

Native socket bind and connect
------------------------------

Status: ``migrated``.

Evidence: :doc:`native-socket-bind-connect`.

Rust directly defines ``__sys_bind_socket()``, ``connect_socket()``,
``kernel_bind()``, ``kernel_connect()``, ``inet_bind_sk()``, ``inet_bind()``,
``__inet_bind()``, ``inet_dgram_connect()``, ``__inet_stream_connect()``, and
``inet_stream_connect()``. Rust owns generic dispatch, IPv4 local-identity
validation, privileged-port checks, port reservation and rollback, UDP
auto-binding and peer selection, TCP wait and signal state, and close-state
recovery.

C retains socket, sock, protocol, address, and waitqueue layouts. C also
retains LSM and BPF hooks, address and route helpers, capability checks,
locks, wait primitives, protocol callbacks, diagnostics, and the complete
fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
seven of seven cases. Fallback and C-only passed SMP1 and SMP4 with six of six
behavior cases. Coverage includes generic dispatch, IPv4 validation, UDP
disconnect and connect, TCP connect and wait, close recovery, all 39 stage
counters, 39 injected failures, and four concurrent work items. Native,
fallback, and C-only production boots reached the expected
missing-root-filesystem panic. Native, fallback, and C-only symbol ownership
checks passed.

Native socket listen and accept
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-socket-listen-accept`.

Rust directly defines ``__sys_listen_socket()``, ``kernel_listen()``,
``kernel_accept()``, ``__inet_listen_sk()``, ``inet_listen()``,
``inet_csk_listen_start()``, ``inet_csk_accept()``, ``__inet_accept()``,
``inet_accept()``, ``inet_csk_reqsk_queue_add()``,
``inet_csk_listen_stop()``, ``tcp_conn_request_admission()``, and
``tcp_get_syncookie_mss()``. Rust owns generic dispatch, listener backlog and
TFO setup, listener publication and rollback, accept wait and dequeue, TFO
ownership transfer, child publication, request insertion, close cleanup, and
SYN admission.

C retains socket, sock, request, and queue layouts. C also retains allocation,
request references, locks, wait primitives, LSM and BPF hooks, protocol
callbacks, reuseport, RCU, graft, accounting, hash and routing helpers,
diagnostics, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
eight of eight cases. Fallback and C-only passed SMP1 and SMP4 with six of six
behavior cases. Coverage includes generic and IPv4 listen publication,
nonblocking accept, TCP request establishment, TFO setup, listener close,
queue-full admission, all 44 stage counters, 44 injected failures, and four
concurrent work items. Native, fallback, and C-only production boots reached
the expected missing-root-filesystem panic. PREEMPT_RT with lockdep production
boots passed the same SMP1 and SMP4 startup gate. Native, fallback, and C-only
symbol ownership checks passed.

Native socket send and receive messages
---------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-socket-sendmsg-recvmsg`.

Rust directly defines ``sock_sendmsg_nosec()``, ``__sock_sendmsg()``,
``sock_sendmsg()``, ``kernel_sendmsg()``, ``sock_recvmsg_nosec()``,
``sock_recvmsg()``, ``kernel_recvmsg()``, ``__sys_sendto()``,
``__sys_recvfrom()``, ``__sys_sendmsg_sock()``, ``__sys_sendmsg()``,
``__sys_sendmmsg()``, ``__sys_recvmsg_sock()``, ``__sys_recvmsg()``, and
``__sys_recvmmsg()``. Rust owns callback order, descriptor and socket
validation, message import and cleanup, ancillary-data ownership, destination
reuse, batch result order, compat routing, timeouts, deferred errors, and all
rollback paths.

C retains message, iterator, address, and file layouts. C also retains
descriptor lookup, user copies, protocol callbacks, LSM hooks, socket memory
accounting, tracing, scheduling and time primitives, compat conversion, and
the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with
eight of eight cases. Fallback and C-only passed SMP1 and SMP4 with seven of
seven behavior cases. Coverage includes kernel helpers, user send and receive,
large ancillary data, compat headers, batches, timeouts, out-of-band stopping,
four concurrent work items, all 80 stage counters, and 80 injected failures.
Native, fallback, and C-only production boots reached the expected
missing-root-filesystem panic. PREEMPT_RT with lockdep production boots passed
the same SMP1 and SMP4 startup gate. Native, fallback, and C-only symbol
ownership checks passed.

Native TCP output transitions
-----------------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-output-transition`.

Rust directly defines ``tcp_send_mss()``, ``tcp_queue_skb()``,
``tcp_remove_empty_skb()``, ``tcp_push()``, ``__tcp_push_pending_frames()``,
``tcp_push_one()``, and ``tcp_write_xmit()``. Rust owns MSS and size-goal
selection, write-sequence publication, queue insertion, write-memory
accounting order, empty-tail removal, forced and urgent push decisions,
autocork barriers, pending and single-head dispatch, congestion admission,
TSO and Nagle decisions, fragmentation, pacing stops, send accounting,
congestion validation, loss-probe scheduling, and stalled results.

C retains TCP, socket, skb, congestion-control, pacing, route, transport, and
network-device layouts. C also retains queue list primitives, allocation,
memory accounting, timers, statistics, transmit dispatch, and hardware
boundaries. The helper ABI is in
``include/linux/tcp-output-transition-rust.h``.

Test: Native, KASAN, and PREEMPT_RT with lockdep passed SMP1 and SMP4 with six
of six cases. Fallback and C-only passed SMP1 and SMP4 with four of four
behavior cases. Coverage includes MSS and urgent size goals, empty-tail
removal, corked pushes, pending frames, single-head dispatch, stalled output,
four concurrent workers, all 64 stage counters, and 64 injected failures.
Native, fallback, C-only, KASAN, and PREEMPT_RT production boots reached the
expected missing-root-filesystem panic on SMP1 and SMP4. Native
``rust/kernel.o`` defines all seven entries, while native TCP C objects define
none. Fallback and C-only C objects retain the production implementations.
The entries and test controls are absent from ``Module.symvers``. Focused
rustfmt, Clippy, Rustdoc, and Rust Sphinx checks passed.

Native TCP retransmission transitions
-------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-retransmit-path`.

Rust directly defines ``__tcp_retransmit_skb()``, ``tcp_retransmit_skb()``,
and ``tcp_xmit_retransmit_queue()``. Rust owns MTU probe clearing, host-queue
rejection, partial-ACK trimming and SYN rollback, route rebuild results,
receive-window admission, MSS and segment sizing, zero-window probes,
fragmentation and unclone decisions, TSO resegmentation, collapse, ECN
fallback, retransmit statistics, private-head copy selection, transmit order,
BPF callback selection, retransmit stamps, undo accounting, queue traversal,
loss and SACK filters, recovery statistics, PRR accounting, and timer rearm.

C retains TCP, socket, skb, route, and congestion-control layouts. C also
retains retransmit-tree primitives, fragmentation mechanics, private-head
copy allocation, route rebuild, packet transmission, statistics, BPF ABI,
timers, and hardware boundaries. The helper ABI is in
``include/linux/tcp-retransmit-path-rust.h``.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs passed all six
cases on SMP1 and SMP4. Fallback and C-only runs passed all four behavior
cases on SMP1 and SMP4. Coverage includes single-skb retransmission,
zero-window probes, receive-window limits, fragmentation selection, multi-skb
queue traversal, recovery accounting, four concurrent workers, all 71 stage
counters, and 71 injected checkpoints. All five build variants passed the
SMP1 and SMP4 production boot gate. Native, fallback, and C-only symbol
ownership checks passed.

Native TCP close and timer policy
---------------------------------

Status: ``migrated``.

Evidence: :doc:`native-tcp-close-timers`.

Rust directly defines ``tcp_close_state()``, ``tcp_send_fin()``,
``__tcp_close()``, ``tcp_orphan_retries()``, ``tcp_write_timeout()``,
``tcp_probe_timer()``, and ``tcp_keepalive_state()``. Rust owns close-state
selection, FIN placement and ordering, receive-drain and reset branches,
lingering and orphan finalization, close destruction selection, orphan retry
limits, write-timeout policy, zero-window probe policy, and keepalive state
selection.

C retains socket and timer layouts, BH and socket locking, waitqueues, socket
memory accounting, reset and FIN allocation, timer queues and callbacks,
packet transmission, statistics, and BPF callbacks. The helper ABI is in
``include/linux/tcp-close-timers-rust.h``.

The seven entries retain their historical unexported class. A production
symbol audit finds no test control, ``Module.symvers`` entry, or ``ksymtab``
entry for this package.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass four behavior cases on SMP1
and SMP4. Coverage includes FIN append, normal and zero-linger close, timer
policy, four concurrent close workers, all 97 stage counters, and 97 failure
checkpoints. All five build variants pass the SMP1 and SMP4 production boot
gate.

Native scheduler runqueue and CPU state
---------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-sched-rq-lock-preemption-state`.

Rust directly defines ``task_cpu()``, ``set_task_cpu()``,
``task_is_runnable()``, ``task_curr()``, ``sched_task_on_rq()``, and
``idle_cpu()``. Rust owns task CPU and runnable classification, every
migration warning and its order, the proxy exception, trace and class
callback order, migration accounting, same-CPU and different-CPU branches,
current-task visibility, and the final idle decision.

C retains task and runqueue layouts, raw locks, lockdep checks, RCU, CPU
maps, scheduler-class callbacks, tracepoints, migration counters, task CPU
storage, architecture state, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass three behavior cases on SMP1
and SMP4. Coverage includes real task state, every warning, proxy migration,
both migration branches, all ten stage counters, failure injection, four
concurrent workers, and repeated worker lifecycles.

Native, KASAN, and lockdep define six production entries in
``rust/kernel.o``. ``task_cpu()`` and ``task_is_runnable()`` retain ordinary
exports. The other four entries remain unexported. Fallback and C-only add
no new export record. GPL and proprietary external modules resolve both
ordinary entries.

Native scheduler wake, owner, and proxy state
---------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-sched-wake-proxy-queue-state`.

Rust directly defines ``set_tsk_need_resched()``,
``clear_tsk_need_resched()``, ``test_tsk_need_resched()``,
``set_need_resched_current()``, ``owner_on_cpu()``, and
``sched_proxy_exec()``. Rust owns trace selection and order, need-reschedule
flag transitions, current-task ordering, owner short-circuit and vCPU
classification, and proxy visibility.

C retains thread flags, tracepoints, atomics, interrupt and lockdep checks,
current-task access, task CPU and on-CPU storage, vCPU queries,
proxy-execution static keys, architecture state, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass ten cases on
SMP1 and SMP4. Fallback and C-only runs pass five behavior cases on SMP1 and
SMP4. Coverage includes current flag transitions, current-task reschedule
ordering, sleeping owners, proxy visibility, every decision plan, all eight
stage counters, failure injection, and four concurrent workers.

Native, KASAN, and lockdep define six Rust entries and six ordinary exports.
Fallback and C-only add no new export record. GPL and proprietary external
modules resolve all six ordinary entries.

Native fair-entity hierarchy state
----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-fair-entity-hierarchy-state`.

Rust directly defines ``avg_vruntime()``, ``update_zero_vruntime()``,
``entity_eligible()``, and ``update_entity_lag()``. Rust owns weighted
average admission, signed rounding, zero-vruntime rollover, eligibility
comparison, delayed lag preservation, lag clamping, and the entity-vlag
update decision. Rust also defines the unexported subtree-eligibility body
called by the C entity-tree search.

C retains fair runqueue and entity storage, current-entity storage, EEVDF
weight scaling, maximum-slice conversion, scheduler features, runqueue
locks, and the complete fallback.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass nine cases
on SMP1 and SMP4. Fallback and C-only runs pass three behavior cases on SMP1
and SMP4. Coverage includes weighted and unweighted averages, current-only
and negative-floor paths, zero-point accounting, eligibility overflow,
lag clamps, delayed policy, twenty stage counters, failure injection, real
fair tasks, repeats, and four concurrent workers.

Native, KASAN, and lockdep define four Rust entries and four ordinary
exports. The internal subtree-eligibility body and test controls remain
unexported. Fallback and C-only add no new export record. GPL and proprietary
external modules resolve all four ordinary entries.

Native real-time and deadline runtime state
-------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-rt-dl-runtime-state`.

Rust directly defines ``rt_prio()``, ``rt_or_dl_prio()``, ``rt_task()``,
``rt_or_dl_task()``, ``rt_or_dl_task_policy()``, ``dl_prio()``, ``dl_task()``,
and ``dl_time_before()``. Rust owns priority-range membership, task and
policy classification, the priority-boost distinction, and wrapping
deadline order.

C retains priority and policy constants, task priority and policy storage,
scheduler class tables, RT and DL runqueues, deadline trees, timers,
bandwidth state, RT-mutex state, and the complete fallback. This package adds
zero C helper functions.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass five behavior cases on SMP1
and SMP4. Coverage includes every priority boundary, current, FIFO, and DL
classification, wrapping deadline order, eight stage counters, failure
injection, repeated mixed-policy cycles, and four concurrent mixed workers.

Native, KASAN, and lockdep define eight Rust entries and eight ordinary
exports. Test controls remain unexported. Fallback and C-only retain inline
definitions and add no new export record. GPL and proprietary external
modules resolve all eight ordinary entries.

Native CPU-priority topology and mask state
-------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-cpupri-topology-mask-state`.

Rust directly defines ``cpupri_init()`` and ``cpupri_cleanup()``. Rust owns
priority-vector construction, possible-CPU map population, partial-allocation
rollback, and teardown order.

C retains cpumask allocation and primitives, atomic count resets,
possible-CPU topology, scheduler locks, and the complete fallback. The C
helpers expose individual primitives and do not run lifecycle loops.

Test: Native, KASAN, and lockdep configurations pass eight cases on SMP4.
Fallback and C-only configurations pass six cases on SMP4. SMP1 runs pass
every executable case and skip three tests that require two active CPUs.
Coverage includes possible-CPU sentinels, empty masks, exact stage counts,
mask-allocation failure, CPU-map failure, rollback, reinitialization,
cleanup, and concurrent CPU-priority transitions.

Native, KASAN, and lockdep define both Rust entries and two ordinary exports.
Test controls remain unexported. Fallback and C-only add no new export record.

Native global scheduler load state
----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-load-idle-balance-state`.

Rust directly defines ``get_avenrun()``, ``calc_load_fold_active()``,
``calc_global_load()``, and ``calc_global_load_tick()``. Rust owns runqueue
load folding, active-count migration, fixed-point decay, sample-window
checks, global load publication, NO_HZ catch-up, and tick updates.

C retains runqueue and global storage, NO_HZ storage, jiffy reads, atomic
operations, memory barriers, CPU topology, and the complete fallback.
Collected C helpers expose individual fields and primitives.

Test: Native, KASAN, and lockdep configurations pass nine cases on SMP1 and
SMP4. Fallback and C-only configurations pass four cases on SMP1 and SMP4.
The ten boots pass 70 cases with no skips. Coverage includes direct folding,
positive and negative migration deltas, decay arithmetic, wrapping threshold
checks, global sample transitions, multi-period catch-up, tick updates, 32
stage counters, failure injection, and four concurrent workers.

Native, KASAN, and lockdep define four Rust entries. The entries remain
unexported, so these configurations add no export record. Fallback and
C-only define the original C entries and also add no export record. GPL and
proprietary module probes are rejected by modpost because the entries are
unexported.

Native scheduler NUMA hotplug and isolation state
-------------------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-sched-hotplug-isolation-state`.

Rust directly defines ``sched_update_numa()``,
``sched_domains_numa_masks_set()``, ``sched_domains_numa_masks_clear()``,
``sched_numa_find_closest()``, ``sched_numa_find_nth_cpu()``, and
``sched_domains_free_llc_id()``. Rust owns first- and last-CPU refresh
admission, online and offline topology selection, hop-mask visibility,
closest and nth-CPU search order, and LLC identifier release and high-water
decisions.

C retains NUMA topology construction, distance and mask arrays, cpumask
primitives, RCU, the scheduler-domain mutex, per-CPU LLC storage, the LLC
allocation bitmap, and the complete fallback. This package adds 25 narrow
C helper primitives.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep
configurations pass all focused cases on SMP1 and SMP4. The ten boots pass
63 cases and skip 15 expected SMP1 topology cases. Coverage includes direct
topology queries, mask clear and restore, shared LLC release, four
concurrent hotplug-like mask workers with topology queries, repeated worker
lifecycles, multi-hop search plans, 42 stage counters, and failure
injection.

Native, KASAN, and lockdep define six Rust entries. C emits the historical
GPL export for ``sched_numa_find_nth_cpu()``. The other five entries remain
unexported. GPL modules resolve the GPL-only search entry. Proprietary
modules are rejected for that entry. Both license classes are rejected for
the five unexported entries.

Native fair-class task tick
---------------------------

Status: ``migrated``.

Evidence: :doc:`native-fair-task-tick`.

Rust directly defines ``task_tick_fair()``. Rust owns fair-entity hierarchy
traversal, per-level tick and weight propagation, root reweighting, queued
return, and NUMA, cache, misfit, overutilization, and core tick order.

C retains scheduler and runqueue layouts, EEVDF operations, hierarchical
weight calculation, scheduler callbacks, locking, capacity policy, and the
complete fallback implementation.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass three behavior cases on SMP1
and SMP4. Coverage includes real ticks, four concurrent workers, repeated
worker lifecycles, tick-plan decisions, all 13 stage counters, and 13 failure
checkpoints.

Native robust-list exit cleanup
-------------------------------

Status: ``migrated``.

Evidence: :doc:`native-robust-list-exit-cleanup`.

Rust directly defines ``exit_robust_list()`` and
``compat_exit_robust_list()``. Rust owns head and offset acquisition order,
pending-entry selection, native and compat traversal, duplicate suppression,
circular-list limits, rescheduling, futex-death calls, and return policy.

C retains user-copy primitives, compat pointer conversion, futex death
processing, task and futex layouts, rescheduling, and complete fallback
implementations.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass three behavior cases on SMP1
and SMP4. Coverage includes native and compat no-list entries, four
concurrent workers, traversal limits, pending de-duplication, all 16 stage
counters, and 16 failure checkpoints.

Native tasklet lifecycle
------------------------

Status: ``migrated``.

Evidence: :doc:`native-tasklet-lifecycle`.

Rust directly defines callback and legacy tasklet initialization, normal and
high-priority queueing, both softirq action entries, kill, and RUN-state
release and waiting. Rust owns state reset, per-CPU queue insertion and
detachment, execution serialization, disabled-item requeueing, callback
dispatch ordering, and teardown synchronization.

C retains the tasklet layout, per-CPU queue storage, IRQ masking, bit and
atomic primitives, callback ABI, tracepoints, wait-bit primitives,
PREEMPT_RT callback synchronization, and complete fallback implementations.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass seven cases
on SMP1 and SMP4. Fallback and C-only runs pass the same seven behavior cases
on SMP1 and SMP4. Coverage includes callback and legacy modes, duplicate
schedule suppression, callback self-requeueing, concurrent scheduling from
all online CPUs, high-priority execution, and kill and restart. Native runs
also verify all 32 stage counters used by the production state machine. All
ten production boots reached the expected missing-root-filesystem panic.
Native ``rust/kernel.o`` defines all ten production entries. The seven
historical exports retain their ordinary or GPL class.

Tasklet softirq state
---------------------

Status: ``migrated``.

Evidence: :doc:`native-wave5-tasklet-softirq-state`.

Rust directly defines ``tasklet_trylock()``, ``tasklet_schedule()``,
``tasklet_hi_schedule()``, ``tasklet_disable_nosync()``,
``tasklet_disable_in_atomic()``, ``tasklet_disable()``, and
``tasklet_enable()``. Rust owns SCHED and RUN admission, disable-count
ordering, memory-barrier order, and process or atomic wait selection.

C retains the tasklet layout, SCHED and RUN bits, atomic and bit primitives,
memory barriers, wait operations, per-CPU queues, softirq vectors, interrupt
boundaries, and the complete inline fallback.

Test: Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep KUnit runs
pass ten cases on SMP1 and SMP4. Coverage includes duplicate SCHED admission,
occupied RUN, normal and high-priority scheduling, all three disable paths,
enable transitions, callback execution, concurrency, and kill and restart.

Native, KASAN, and lockdep define seven ordinary exports. Fallback and C-only
emit no new symbol. GPL and proprietary external modules resolve all seven
entries against the Native, KASAN, and lockdep builds.

Native per-CPU page lifecycle
-----------------------------

Status: ``migrated``.

Evidence: :doc:`native-pcp-page-lifecycle`.

Rust directly defines ``free_frozen_page_commit()``,
``free_pcppages_bulk()``, and ``__rmqueue_pcplist()``. Rust owns high,
reclaim, consecutive-free, batch, round-robin drain, refill, validation, and
retry decisions.

C retains page, zone, and per-CPU page layouts, page-list locks and CPU
pinning, list primitives, buddy allocation, page preparation and checking, VM
events, tracepoints, watermarks, kswapd recovery, and complete fallback
implementations.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass five cases on
SMP1 and SMP4. Fallback and C-only runs pass four behavior cases on SMP1 and
SMP4. Coverage includes order-zero roundtrip, empty-list refill, high-order
free policy, batch drain, reclaim-limited allocation, below-high recovery,
bad-page retry, four concurrent workers, and all 22 stage counters. All ten
production boots reach the expected missing-root-filesystem panic.

Native eventpoll ready-list state
---------------------------------

Status: ``migrated``.

Evidence: :doc:`native-eventpoll-ready-list`.

Rust directly defines ``ep_events_available()``, ``ep_start_scan()``,
``ep_done_scan()``, ``ep_poll_callback()``, ``ep_deliver_event()``, and
``ep_send_events()``. Rust owns scan and overflow transitions, duplicate
suppression, callback filtering and results, wake selection, user-copy failure
recovery, oneshot masking, and level-triggered requeue.

C retains eventpoll and epitem layouts, lock and sequence primitives, list and
waitqueue operations, RCU and wakeup-source primitives, poll callback
registration, file pinning, user-copy helpers, and complete fallback
implementations. All six production entries remain unexported.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass five cases on
SMP1 and SMP4. Fallback and C-only runs pass the same five behavior cases on
SMP1 and SMP4. Coverage includes scan completion, callback filtering,
``POLLFREE`` on the common exit path, overflow ordering, oneshot, level and
edge delivery, user-copy failure recovery, and four concurrent callback
workers. All ten production boots reach the expected missing-root-filesystem
panic.

Native skb fragment lifecycle
-----------------------------

Status: ``migrated``.

Evidence: :doc:`native-skb-fragment-lifecycle`.

Rust directly defines ``skb_coalesce_rx_frag()``,
``skb_page_frag_refill()``, ``skb_append_pagefrags()``,
``alloc_skb_with_frags()``, ``skb_pp_cow_data()``, and
``skb_cow_data_for_xdp()``. Rust owns fragment accounting, page reuse,
high-order fallback, append coalescing, page-order reduction, allocation
unwind, page-pool copy ordering, failure rollback, and XDP admission.

C retains skb, shared-info, page-fragment, page-pool, and BPF layouts. C also
retains allocation, page references, zero-copy conversion, page-pool
recycling, copies, DMA, hardware boundaries, and complete fallback
implementations. Five entries retain their ordinary export class and
``skb_append_pagefrags()`` remains GPL-only.

Test: Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass nine cases on
SMP1 and SMP4. Fallback and C-only runs pass seven behavior cases on SMP1 and
SMP4. Coverage includes coalescing, page refill and replacement, append
capacity, paged allocation, high-order fallback, page-pool copy-on-write, XDP
admission, four concurrent workers, all 45 stage counters, and 45 failure
checkpoints. All ten production boots reach the expected
missing-root-filesystem panic.

Native I/O iterator state
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-iov-iter-state`.

Rust directly defines ``iov_iter_init()``, ``iov_iter_kvec()``,
``iov_iter_bvec()``, ``iov_iter_folio_queue()``, ``iov_iter_xarray()``,
``iov_iter_discard()``, ``import_ubuf()``, ``iov_iter_advance()``,
``iov_iter_revert()``, ``iov_iter_single_seg_count()``, and
``iov_iter_restore()``. Rust owns admission, exact-end traversal, segment and
slot transitions, completion selection, restore ordering, and failure
recovery.

C retains iterator and vector layouts, user-address checks, segment and
folio-queue primitives, direction and range invariants, and complete
fallbacks. Nine entries retain ordinary exports, ``import_ubuf()`` remains
GPL-only, and ``iov_iter_restore()`` remains restricted to
``vmw_vsock_virtio_transport_common``.

Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep runs pass
seven cases on SMP1 and SMP4. Fallback and C-only runs pass six behavior
cases on SMP1 and SMP4. The adjacent upstream suite passes 17 cases on SMP1
and SMP4. Coverage includes exact-end completion, cross-segment transitions,
folio-queue and xarray movement, UBUF clamp and ``EFAULT``, restore, 36
failure stages, and four concurrent workers. Production passes the SMP1 and
SMP4 vfork probes. Ordinary, GPL, and for-modules external modules load and
run their ABI probes.

Native address-space state
--------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-address-space-state`.

Rust directly defines ``address_space_init_once()``,
``unmap_mapping_pages()``, ``unmap_mapping_range()``,
``truncate_inode_pages()``, ``truncate_inode_pages_final()``,
``invalidate_inode_pages2()``, ``truncate_pagecache()``,
``truncate_setsize()``, and ``truncate_pagecache_range()``. Rust owns
initialization order, page-index normalization and saturation, mapped-range
publication, final-exit ordering, page-cache truncation order, inode-size
transition, hole-punch contraction, and failure recovery.

C retains address-space, inode, xarray, maple-tree, and folio layouts. C also
retains lock construction, reverse-map traversal, page-cache removal and
invalidation, filesystem callbacks, writeback, DAX, shared-memory handling,
and complete fallbacks. Seven entries retain ordinary exports and
``unmap_mapping_pages()`` and ``invalidate_inode_pages2()`` remain GPL-only.

Test: Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep runs pass
seven cases on SMP1 and SMP4. Fallback and C-only runs pass six behavior
cases on SMP1 and SMP4. The adjacent ``filemap_page_cache`` suite passes 14
cases on SMP1 and SMP4. A proprietary module imports all seven ordinary
entries and a GPL module imports both GPL-only entries. Coverage includes
page-cache and final truncation, invalidation, inode-size changes, hole
punching, actual page-table unmaps, four concurrent mappings, and 35 failure
stages.

Native splice and pipe-buffer state
-----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-splice-pipe-state`.

Rust directly defines ``splice_to_pipe()``, ``add_to_pipe()``,
``copy_splice_read()``, ``__splice_from_pipe()``,
``iter_file_splice_write()``, ``vfs_splice_read()``,
``splice_direct_to_actor()``, ``do_splice_direct()``,
``splice_file_range()``, ``splice_file_to_pipe()``, ``do_splice()``, and
``do_tee()``. Rust owns pipe occupancy transitions, buffer publication and
release, copied-page ownership, actor progress, vectored writes, direct-pipe
reuse, offset publication, nonblocking admission, pipe linking, event
notification, and failure recovery.

C retains pipe, buffer, splice, file, iterator, vector, and page layouts. C also
retains ring access, locks, waits, wakeups, page and vector allocation, file
callbacks, write contexts, fsnotify, signal delivery, scheduling progress, and
complete fallbacks. Seven entries retain ordinary exports,
``splice_to_pipe()`` and ``vfs_splice_read()`` remain GPL-only, and
``splice_file_to_pipe()``, ``do_splice()``, and ``do_tee()`` remain
unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep runs pass ten cases
on SMP1 and SMP4. Fallback and C-only runs pass nine behavior cases on SMP1
and SMP4. The adjacent ``iov_iter`` suite passes 17 cases on SMP1 and SMP4.
Production SMP1 and SMP4 load the ordinary and GPL ABI modules and complete
the vfork probe. Coverage includes descriptor publication, copied reads,
actor progress, vectored writes, direct and file-range splice, routing, tee,
a real allocation failure and retry, four concurrent workers, and 65 failure
stages.

Native fsnotify notification-queue state
----------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-fsnotify-event-state`.

Rust directly defines ``fsnotify_get_cookie()``, ``fsnotify_destroy_event()``,
``fsnotify_insert_event()``, ``fsnotify_remove_queued_event()``,
``fsnotify_peek_first_event()``, ``fsnotify_remove_first_event()``, and
``fsnotify_flush_notify()``. Rust owns cookie allocation, shutdown admission,
overflow replacement and deduplication, merge selection, queue length
transitions, tail publication, insert callback order, waitqueue wake order,
SIGIO order, removal diagnostics, event destruction, and flush ownership
transfer.

C retains fsnotify group, event, callback, waitqueue, and fasync layouts. C
also retains the notification lock, list access, queue fields, overflow
identity and queued-event tests, callback invocation, wait and signal
primitives, and complete fallbacks. ``fsnotify_get_cookie()`` remains GPL-only
and the other six production entries remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep runs pass ten cases on
SMP1 and SMP4. Fallback and C-only runs pass nine behavior cases on SMP1 and
SMP4. A real inotify and fanotify syscall probe passes on SMP1 and SMP4.
Production loads the GPL ABI module and completes the vfork probe. Coverage
includes cookie ordering, merge, overflow, shutdown, a real wake, flush, four
concurrent workers, and 25 failure stages.

Native dcache shrink state
--------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-dcache-shrink-state`.

Rust directly defines ``shrink_dcache_sb()``, ``shrink_dcache_parent()``,
``shrink_dcache_for_umount()``, and ``d_invalidate()``. Rust owns
unused-dentry selection, persistent-reference removal, shrink-list creation,
lockref-dead victim waiting, primary and secondary unmount-root teardown,
submount discovery, mount detachment, and invalidation ordering.

C retains dentry, superblock, completion, shrink-list, LRU, mount, and inode
layouts. C also retains dentry and superblock locks, secondary-root locking,
RCU sections, LRU and list primitives, the dentry kill primitive, reference
release, mount detachment, diagnostics, and complete fallbacks. The three
ordinary entries remain exported and ``shrink_dcache_for_umount()`` remains
unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep runs pass nine cases
on SMP1 and SMP4. Fallback and C-only runs pass eight behavior cases on SMP1
and SMP4. Coverage includes parent collection, a busy child, persistent
references, superblock LRU shrinking, positive and negative invalidation,
real unmount teardown, four concurrent lookup and shrink workers, and failure
recovery.

Native file-lock state
----------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-file-lock-state`.

Rust directly defines ``posix_test_lock()``, ``posix_lock_file()``,
``locks_delete_block()``, ``vfs_test_lock()``, ``vfs_lock_file()``,
``vfs_cancel_lock()``, and ``vfs_inode_has_locks()``. Rust owns POSIX
conflict handling, expirable-lock retry, blocked admission, deadlock
rejection, same-owner merge, replacement, split, deferred removal ordering,
VFS callback dispatch, and final cleanup.

C retains file-lock, context, inode, and file layouts. C also retains context
and global locks, global lock lists, owner and conflict primitives, deadlock
detection, allocation, list operations, wait and wake primitives, callbacks,
diagnostics, tracing, and complete fallbacks. The three ordinary entries
remain exported and the four VFS entries remain GPL-only.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep runs pass seven cases
on SMP1 and SMP4. Fallback and C-only runs pass six behavior cases on SMP1
and SMP4. Coverage includes read and write conflicts, merge, split,
blocked-request removal, deadlock admission, VFS callback dispatch, inode lock
presence, entry failure recovery, and four concurrent workers. Adjacent
dentry and inode-lock state passes four cases and adjacent VFS I/O passes 20
cases. Production SMP1 and SMP4 load the ordinary and GPL ABI modules and
reject the unexported bridge at modpost and runtime.

The integrated Stage K gate reran all six Stage K suites in Native, Fallback,
C-only, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep. Each configuration
ran at SMP1 and SMP4. The 14 boots selected 676 Stage K cases and passed all
676. Adjacent iterator, page-cache, dentry, mount, path, and VFS I/O suites
passed 73 SMP4 cases. Production loaded 12 positive ABI modules and rejected
six negative modules at modpost and runtime. Stage K is recorded in
:doc:`native-wave6-stage-k`.

Native BIO vector state
-----------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-bio-vector-state`.

Rust directly defines ``__bio_add_page()``, ``bio_add_virt_nofail()``,
``bio_add_page()``, ``bio_add_folio_nofail()``, ``bio_add_folio()``,
``bio_add_vmalloc_chunk()``, ``bio_add_vmalloc()``, ``__bio_release_pages()``,
``bio_iov_iter_set()``, ``bio_iov_iter_get_pages()``, ``bio_copy_data()``,
``bio_free_pages()``, ``bio_set_pages_dirty()``,
``bio_check_pages_dirty()``, and ``__bio_advance()``. Rust owns page, folio,
direct-mapping, and vmalloc publication, merge and append selection,
iterator-backed vector construction, page extraction and alignment rollback,
copy, release, dirty checking, and advancement.

C retains BIO, vector, iterator, page, and folio layouts. C also retains vector
field and merge primitives, mapping and allocation operations, iterator
operations, page and folio operations, dirty workqueue publication, integrity
and crypto advancement, and complete fallbacks. Five entries remain ordinary
exports, six remain GPL-only, and four remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep runs pass eight cases
on SMP1 and SMP4. Fallback and C-only runs pass six behavior cases on SMP1 and
SMP4. The adjacent ``bio_block_lifecycle`` suite passes ten cases and
``bio_request_state`` passes five cases on SMP4. Production SMP1 and SMP4 load
the ordinary and GPL ABI modules and reject four unexported entries at modpost
and runtime.

Native BIO split state
----------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-bio-split-state`.

Rust directly defines ``bio_submit_split_bioset()``, ``bio_split_io_at()``,
``bio_split_to_limits()``, ``__bio_split_to_limits()``, ``bio_split_discard()``,
``bio_split_rw()``, ``bio_split_zone_append()``, and
``bio_split_write_zeroes()``. Rust owns queue chunk and atomic boundaries,
vector alignment and scatter-gather gaps, segment and byte limits, discard and
write-zeroes limits, zone-append validation, split allocation, chaining,
tracing, throttling, dispatch, and completion handoff.

The existing native BIO lifecycle package retains ownership of ``bio_split()``.
Five crate-internal bridges connect the split state to lifecycle allocation,
chaining, completion, operation lookup, and sector-count lookup. C retains the
shared layouts, vector cursor and physical-address operations, allocation,
completion, trace, throttle, and submission primitives, and the complete C
fallback. One entry remains an ordinary export, two remain GPL-only, and five
remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass 11 cases on SMP1
and SMP4. Fallback and C-only pass nine behavior cases. The SMP4 adjacent BIO
lifecycle, request-state, vector, and split suites pass 10, 5, 8, and 11 cases.
Production SMP1 and SMP4 load the ordinary and GPL ABI modules and reject all
five unexported entries at modpost.

Native BIO integrity state
--------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-bio-integrity-state`.

Rust directly defines ``__bio_integrity_action()``,
``bio_integrity_alloc_buf()``, ``bio_integrity_free_buf()``,
``bio_integrity_setup_default()``, ``bio_integrity_free()``,
``bio_integrity_init()``, ``bio_integrity_alloc()``,
``bio_integrity_add_page()``, ``bio_integrity_map_user()``,
``bio_integrity_map_iter()``, ``bio_integrity_unmap_user()``,
``bio_integrity_advance()``, ``bio_integrity_trim()``,
``bio_integrity_clone()``, ``bio_integrity_prep()``,
``__bio_integrity_endio()``, ``blk_flush_integrity()``,
``fs_bio_integrity_alloc()``, ``fs_bio_integrity_free()``,
``fs_bio_integrity_generate()``, and ``fs_bio_integrity_verify()``.
Rust owns action selection, payload allocation and attachment, metadata page
admission, user mapping ownership, bounce-buffer selection, seed and check
flags, advancement, trimming, cloning, deferred completion, metadata
generation selection, verification scheduling, and filesystem payloads.

C retains the shared layouts, T10 checksum algorithms, user extraction and
copy operations, physical-page coalescing, memory pools, workqueue delivery,
and the complete C fallback. Four entries remain ordinary exports, two remain
GPL-only, and 15 remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass 10 cases on SMP1
and SMP4. Fallback and C-only pass eight behavior cases. The SMP4 adjacent BIO
lifecycle, request-state, vector, split, and integrity suites pass 10, 5, 8,
11, and 10 cases. Production SMP1 and SMP4 load the ordinary and GPL ABI
modules and reject all 15 unexported entries at modpost.

Native request merge state
--------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-request-merge-state`.

Rust directly defines ``blk_rq_merge_ok()``, ``blk_try_merge()``,
``elv_bio_merge_ok()``, ``elv_merge()``, ``blk_attempt_plug_merge()``,
``blk_bio_list_merge()``, and ``blk_mq_sched_try_merge()``. Rust owns request
and BIO eligibility, merge type selection, elevator one-hit and hash order,
plug and software-queue scans, scheduler merge dispatch, and merge transition
selection.

C retains the shared layouts, cgroup, integrity, crypto, and atomic-write
checks, physical BIO merge operations, request-list storage, elevator callbacks
and hash lookup, tracing, statistics, and the complete C fallback. One entry
remains an ordinary export, two remain GPL-only, and four remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass 10 cases on SMP1
and SMP4. Fallback and C-only pass eight behavior cases. The adjacent BIO
lifecycle, request-state, vector, split, integrity, and request-merge suites
pass 10, 5, 8, 11, 10, and 10 cases on SMP4. SMP1 has one design skip in the
request-state suite. Production SMP1 and SMP4 load the ordinary and GPL ABI
modules and reject all four unexported entries at modpost.

Native block-mq tag state
-------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-blk-mq-tag-state`.

Rust directly defines ``__blk_mq_tag_busy()``, ``blk_mq_tag_wakeup_all()``,
``__blk_mq_tag_idle()``, ``blk_mq_get_tags()``, ``blk_mq_get_tag()``,
``blk_mq_put_tag()``, ``blk_mq_put_tags()``,
``blk_mq_tag_resize_shared_tags()``,
``blk_mq_tag_update_sched_shared_tags()``, ``blk_mq_unique_tag()``, and
``__blk_mq_alloc_driver_tag()``. Rust owns active-user transitions,
wake-batch selection, ordinary and reserved tag selection, batch allocation,
tag release, wait-loop ordering, queue remapping, inactive rollback, shared
resize, unique-tag encoding, and driver-tag admission.

C retains the tag-map and sbitmap storage, allocation and clear operations,
locks, waitqueue primitives, queue dispatch, scheduler mapping, active-request
counts, tracing, tag-map initialization and iteration, and the complete C
fallback. One entry remains an ordinary export and ten remain unexported.

Test: Native configurations pass nine cases on SMP1 and SMP4. Fallback and
C-only configurations pass seven behavior cases on SMP1 and SMP4. Coverage
includes ordinary, reserved, exhausted, no-wait, batch, shared active and idle,
shared resize, driver tag, unique tag, failure recovery, deterministic wait
wakeup, and four shared hardware queues. Production SMP1 and SMP4 load the
ordinary ABI module and reject the unexported entries at modpost.

Native writeback work state
---------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-writeback-io-state`.

Rust directly defines ``finish_writeback_work()``, ``get_next_work_item()``,
``wb_do_writeback()``, ``wb_workfn()``, ``wb_start_writeback()``,
``wb_start_background_writeback()``, ``wb_wait_for_completion()``,
``wakeup_flusher_threads_bdi()``, ``wakeup_flusher_threads()``,
``write_inode_now()``, and ``sync_inode_metadata()``. Rust owns FIFO work
selection, completion publication, auto-free ordering, execution order,
running state, start-all admission, background starts, flusher traversal,
rescue selection, delayed wakeups, and inode error propagation.

C retains writeback, inode, work, completion, and BDI layouts. C also retains
intrusive lists, locks, workqueues, RCU, page and inode execution, filesystem
callbacks, dirty thresholds, accounting, tracing, and the complete C fallback.
Two entries remain ordinary exports and nine remain unexported.

Test: Native, KASAN, KCSAN, and PREEMPT_RT with lockdep pass ten cases on SMP1
and SMP4. Fallback and C-only pass six behavior cases. Coverage includes
completion waits, FIFO draining, running-bit cleanup, start-all admission,
background and flusher starts, clean inode writes, metadata sync errors, empty
BDI traversal, and four concurrent workers. Adjacent dirty-inode selection,
folio writeback, page-cache, readahead, and writeback-work suites pass seven,
nine, fourteen, eight, and ten cases on both CPU counts. Production SMP1 and
SMP4 load the ordinary ABI module and reject all nine unexported entries at
modpost.

The integrated Stage L gate reran all six Stage L suites in Native, Fallback,
C-only, KASAN, KCSAN, MGLRU, and PREEMPT_RT with lockdep. Each configuration
ran at SMP1 and SMP4. The 14 boots selected 756 Stage L cases and passed all
756. Adjacent BIO, request, tag, and writeback suites passed 72 SMP1 cases
with one design skip and 73 SMP4 cases. Production loaded 10 positive ABI
modules and rejected nine negative modules at modpost and runtime. Stage L is
recorded in :doc:`native-wave6-stage-l`.

The integrated Stage M gate reran all six Stage M suites in Native, Fallback,
C-only, KASAN, KCSAN, and PREEMPT_RT with lockdep. Each configuration ran at
SMP1 and SMP4. The 12 configuration and CPU cells selected 668 Stage M cases
and passed all 668. The RT gate exposed and fixed a test-only PI requeue waiter
lifetime defect. The corrected suite passed three consecutive SMP1 runs and
the SMP4 run. KASAN retained only the known pre-scheduler x86
interrupt-controller boot report. KCSAN and lockdep reported no diagnostic.
Stage M is recorded in :doc:`native-wave6-stage-m`.

The integrated Stage N gate reran all six Stage N suites in Native, Fallback,
C-only, KASAN, KCSAN, and PREEMPT_RT with lockdep. Each configuration ran at
SMP1 and SMP4. The 12 configuration and CPU cells selected 668 Stage N cases
and passed all 668. KASAN, KCSAN, and lockdep reported no runtime diagnostic in
the Stage N suites. The production image passed SMP1 and SMP4 startup and the
fast-reader symbol checks. Stage N is recorded in
:doc:`native-wave6-stage-n`.

The integrated Stage O gate reran all six Stage O suites in Native, Fallback,
C-only, KASAN, KCSAN, and PREEMPT_RT with lockdep. Each configuration ran at
SMP1 and SMP4. The 12 configuration and CPU cells selected 728 Stage O cases
and passed all 728. The adjacent socket lifecycle, ownership, and TCP
congestion suites passed 242 cases. KASAN, KCSAN, and lockdep reported no
diagnostic in the Stage O or adjacent suites. The production image passed SMP1
and SMP4 startup. The Rust and C object audit, unexported module probe, and
disassembly checks passed. Stage O is recorded in
:doc:`native-wave6-stage-o`.

Native Rust migration gate tool
  Status: ``complete``.

  Evidence: :doc:`native-wave6-rust-migration-gate-tool`.

  The host-side tool reports source ownership, retained boundaries,
  configuration coverage, symbol classes, and stage status for a package or a
  complete wave. It cross-checks package documents, coverage entries, stage
  gates, MAINTAINERS, Git history, Kconfig declarations, ELF objects,
  disassembly, symbol versions, and W=1 logs. Package records declare expected
  evidence but cannot replace those checks.

  Test: The unit-test suite passes roadmap, table, coverage, configuration,
  symbol, fallback, export, helper, disassembly, and exit-status cases. The
  whole-wave report passes all 70 Wave 6 packages. A strict record for
  ``perf-event-state`` verifies all six entries, 75 helpers, two test symbols,
  six GPL exports, and the eight build and log classes.

  Risk: A parser can accept incomplete historical evidence. A record can
  narrow a symbol, helper, or test claim. A build directory can receive the
  wrong configuration-class label.

  The exit condition is a clean unit-test suite, a passing whole-wave report,
  positive strict evidence for ``perf-event-state``, negative mutations for
  every ownership bypass, and a clean documentation, checkpatch, and diff
  matrix.

Wave 7 native migrations
------------------------

Native user mapping entry
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-mmap-entry-state`.

  Rust directly defines ``do_mmap()`` and constructs the complete request
  state at the public entry. Rust owns validation, address selection, file
  and anonymous policy, VMA flag policy, seal and reservation handling,
  region dispatch, and population publication. C retains the shared request
  layout, field and fact projections, encoded VMA flag operations, MM locks
  and accounting, architecture address selection, file and seal predicates,
  and the existing region primitive. Native and Production C objects do not
  define ``do_mmap``. Fallback and C-only objects retain the complete C
  implementation. ``do_mmap`` remains unexported. The old internal
  ``rust_mmap_entry`` adapter and its accidental automatic GPL export are
  removed, restoring the pre-adapter external-module ABI. An out-of-tree
  module probe confirms that modpost rejects imports of ``do_mmap`` in
  Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 28
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the complete userspace
  ``mmap_entry`` suite at SMP4. Native passed adjacent ``dup_mmap``,
  ``exit_mmap``, and ``vma_unmap`` cases. All eight ``LLVM=1 W=1``
  configurations passed. Production SMP1 and SMP4 reached only the expected
  missing-root panic.

  Risk: A layout mismatch can corrupt request state. A stale VMA flag,
  file-fact, lock, or seal operation can select the wrong mapping policy. A
  publication-order defect can install a VMA or write a population result
  after a failed decision. The exit condition is one direct Rust definition,
  no Native C entry, 45 documented helpers, an unchanged non-exported ABI,
  and a clean focused, adjacent, diagnostic, documentation, and production
  boot matrix.

Native program break entry
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-brk-entry-state`.

  Rust directly defines the production entries ``__x64_sys_brk()`` and
  ``__ia32_sys_brk()`` for the x86 syscall dispatch paths. Rust decodes each
  register frame and constructs the private state at the entry. Rust owns
  minimum break selection, data-limit validation, alignment, the same-page,
  shrink, and expansion decisions, stack-gap rejection, failure restoration,
  unlock order, userfaultfd completion, and population selection. C retains
  the shared state layout, current-mm and VMA projections, mmap locking,
  range checks, existing VMA expansion and unmap operations, break and
  population writes, and userfaultfd completion. C also retains trace metadata
  and error-injection descriptors that reference the Rust entries without
  defining them. Native and Production Rust objects define both entries.
  Their C objects contain only undefined metadata references and 22 named
  helpers. Fallback and C-only objects retain the complete C implementation.
  ``CONFIG_RUST_BRK`` is limited to x86_64, so other architectures retain the
  C path.

  Both syscall entries remain unexported. The old internal ``rust_brk``
  adapter is removed. Automatic Rust GPL exports are suppressed for both
  entries and the four KUnit controls. An out-of-tree module probe confirms
  that modpost rejects imports of both entries in Native, Fallback, and
  Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 36
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the complete userspace
  ``brk`` suite. Native passed the adjacent ``vma_merge`` and ``vma_unmap``
  userspace suites and the ``vma_unmap`` KUnit case. All eight ``LLVM=1 W=1``
  configurations passed. Production SMP1 and SMP4 reached only the expected
  missing-root panic.

  Risk: A register-width or compatibility-decoding defect can change the
  requested break. A missing metadata relocation can lose syscall tracing or
  error injection. A helper that chooses policy or order can prevent rollback
  or publish a break after a failed mapping operation. The exit condition is
  one direct Rust definition for each selected entry, no Native or Production
  C entry, 22 documented helpers, an unchanged non-exported ABI, and a clean
  focused, adjacent, diagnostic, documentation, and production-boot matrix.

Native VMA region entry
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-vma-region-state`.

  Rust directly defines the production entry ``mmap_region()`` with the
  original arguments and return ABI. Rust constructs the shared region state
  at the entry and owns lock assertion ordering, MDWE and architecture
  validation, shared writable file selection, address-space writable
  registration, region dispatch, cleanup, final validation, and result
  selection. C retains the state layout, current-mm projection, mmap lock
  assertion, flag predicates, writable accounting operations, the existing
  region operation, result projection, and address-space validation. Native
  and Production Rust objects define ``mmap_region``. Their C objects define
  no ``mmap_region`` entry and contain ten named helpers. Fallback and
  C-only objects retain the complete C implementation. The old internal
  ``rust_mmap_region`` adapter is absent. ``mmap_region`` remains unexported,
  with automatic Rust GPL export suppressed. An out-of-tree module probe
  confirms that modpost rejects imports in Native, Fallback, and Production
  builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 28
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the complete userspace
  ``mmap_entry`` suite. Native passed the adjacent ``dup_mmap``,
  ``exit_mmap``, ``vma_unmap``, and ``vma_merge`` userspace suites. The
  standalone VMA userspace unit test passed 26 of 26 cases. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 reached only
  the expected missing-root panic.

  Risk: A state-layout or VMA flag ABI mismatch can corrupt entry inputs. A
  policy helper can select the wrong validation or writable class. A
  cleanup defect can leave writable address-space accounting elevated after
  region failure. A nested creation-helper change can move policy out of Rust
  or publish a partial VMA. The exit condition is one direct Rust definition,
  no Native or Production C entry, ten documented helpers, an unchanged
  non-exported ABI, and a clean focused, adjacent, diagnostic, documentation,
  and production-boot matrix.

Native VMA modification entries
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-vma-modify-state`.

  Rust directly defines ``copy_vma()``, ``vma_expand()``, ``split_vma()``,
  ``__split_vma()``, ``vma_shrink()``, ``vma_modify()``, and
  ``commit_merge()``. The entry module owns symbol ABI, direct dispatch,
  split map-count policy, and result conversion. It delegates to the existing
  Rust component state machines for copy, expand, split, shrink, modify, and
  structural commit. One new C helper initializes the retained copy request.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all seven entries. Their C objects define none of the entries and none of
  the six removed adapters. Fallback and non-direct KASAN retain the C
  wrappers and six component adapters. C-only retains all seven complete C
  implementations. The direct entries remain unexported, with automatic Rust
  GPL exports suppressed. An external-module probe rejects imports in Native,
  Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 28
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the userspace
  ``vma_merge``, ``copy_vma``, ``mmap_entry``, ``mprotect``, and ``brk``
  suites. Native passed all eight relevant KUnit suites, and the standalone
  VMA userspace unit test passed 26 of 26 cases. All eight ``LLVM=1 W=1``
  configurations passed. Production SMP1 and SMP4 reached only the expected
  missing-root panic.

  Risk: A wrong internal linkage or copy-state layout can corrupt an entry.
  A direct entry can bypass its component state machine or leave an adapter
  in a Native object. A copy cleanup defect can leave partial VMA state. The
  exit condition is seven direct Rust definitions, no Native or Production C
  entry or old adapter, one documented new helper, complete fallbacks, an
  unchanged non-exported ABI, and a clean focused, adjacent, diagnostic,
  documentation, and production-boot matrix.

Native mremap entries
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-mremap-entry-state`.

  Rust directly defines ``copy_vma_and_data()``, ``move_vma()``,
  ``move_page_tables()``, ``move_pgt_entry()``, ``mremap_to()``,
  ``mremap_at()``, ``remap_move()``, and ``do_mremap()``. The entry module
  owns the original ABI, state construction, direct dispatch, and result
  propagation. It delegates to the eight existing Rust component state
  machines. Two new C helpers initialize the retained copy and page-table
  range layouts. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
  objects define all eight entries. Their C objects define none of the entries
  and exactly two helpers. Fallback and non-direct KASAN retain eight C
  wrappers and eight component adapters. C-only retains all eight complete C
  implementations. The direct entries remain unexported, with automatic Rust
  GPL exports suppressed. An external-module probe rejects imports in Native,
  Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 44
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the complete 26-case
  userspace ``mremap_test`` suite. Native passed the focused and eight
  adjacent KUnit suites. All eight ``LLVM=1 W=1`` configurations passed.
  Production SMP1 and SMP4 reached only the expected missing-root panic.

  Risk: A wrong linkage, enum width, layout, or return conversion can corrupt
  an entry. A direct entry can bypass its component state machine or leave an
  adapter in a Native object. A rollback defect can lose data or leave a
  destination mapped after failure. The exit condition is eight direct Rust
  definitions, no Native or Production C entry or old adapter, two documented
  helpers, complete fallbacks, unchanged unexported symbols and module ABI,
  and a clean focused, adjacent, diagnostic, documentation, and
  production-boot matrix.

Native mprotect entries
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-mprotect-entry-state`.

  Rust directly defines ``mprotect_fixup()`` and ``do_mprotect_pkey()``. The
  entry module owns the original ABI, retained state construction, direct
  dispatch, result propagation, and success-only publication of ``pprev``.
  It delegates to the existing validation, lock, growth, VMA-loop, permission,
  accounting, modification, protection, and population state machine. Two new
  C helpers initialize the request and fixup layouts. Native, KASAN Native,
  KCSAN, PREEMPT_RT, and Production Rust objects define both entries. Their C
  objects define neither entry and exactly two helpers. Fallback and
  non-direct KASAN retain both C wrappers and both Rust adapters. C-only
  retains both complete C implementations. The direct entries remain
  unexported, with automatic Rust GPL exports suppressed. An external-module
  probe rejects imports in Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 44
  focused cases with four expected SMP1 concurrency skips across SMP1 and
  SMP4. All seven non-production configurations passed the complete userspace
  ``mprotect`` suite. Native passed the focused and nine adjacent KUnit
  suites. All eight ``LLVM=1 W=1`` configurations passed. Production SMP1 and
  SMP4 reached only the expected missing-root panic.

  Risk: A wrong linkage, argument width, layout, or return conversion can
  corrupt an entry. An incomplete ``mmu_gather`` binding can allocate
  zero-sized TLB storage. A direct entry can bypass the existing protection
  state machine or publish ``pprev`` after failure. The exit condition is two
  direct Rust definitions, no Native or Production C entry or old adapter,
  two documented helpers, complete fallbacks, unchanged unexported symbols
  and module ABI, and a clean focused, adjacent, diagnostic, documentation,
  and production-boot matrix.

Native address-space teardown
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-mm-teardown-state`.

  Rust directly defines ``__mmput()`` with the original ABI. Rust owns the
  final-reference precondition, teardown dispatch and order, conditional
  ``mmlist`` and binary-format cleanup, and final ``mmdrop()`` decision. The
  existing Rust teardown state machine retains the ordered operation
  sequence. C retains the final-reference diagnostic, subsystem entry points,
  list locking, module reference release, final reference primitive, and
  workqueue callback ABI. The package keeps all 15 existing
  ``rust_helper_mm_final_*`` helpers and adds none. Native, KASAN Native,
  KCSAN, PREEMPT_RT, and Production Rust objects define ``__mmput``. Fallback
  and non-direct KASAN retain the C wrapper and Rust adapter. C-only retains
  the complete C implementation. ``__mmput`` remains unexported. An external
  module probe rejects imports in Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4. All seven non-production configurations
  passed the userspace ``exit_mmap`` suite at SMP4. Native SMP4 passed the
  adjacent ``mm_lifetime``, ``exit_mmap``, and ``dup_mmap`` KUnit suites. All
  eight ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4
  reached only the expected missing-root panic.

  Risk: A changed helper or layout can alter a subsystem teardown operation.
  An incorrect final-reference precondition can start teardown too early. A
  wrong conditional cleanup can remove the wrong list entry, release a
  missing module reference, or drop the final reference early. The exit
  condition is one direct Rust definition, no Native or Production C entry,
  15 unchanged documented helpers, complete fallbacks, an unchanged
  unexported ABI, and clean focused, adjacent, userspace, diagnostic,
  documentation, and production-boot evidence.

Native Maple Tree entry state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-maple-tree-entry-state`.

  Rust directly defines ``mas_next()``, ``mas_next_range()``, ``mas_prev()``,
  ``mas_prev_range()``, ``mas_find()``, ``mas_find_range()``,
  ``mas_find_rev()``, ``mas_find_range_rev()``, ``mas_preallocate()``,
  ``mas_store()``, ``mas_store_gfp()``, ``mas_store_prealloc()``,
  ``mas_erase()``, and ``mas_destroy()``. The direct module owns entry
  detection, injected failure, dispatch, write validation, allocation retry,
  lock restoration, range rollback, cleanup, and result conversion. It calls
  the existing Rust traversal, find, preallocation, and store state modules
  directly and does not round-trip through ``rust_mas_*`` adapters.

  C retains node layout, encoded-parent metadata, protected slot access,
  write descent, node allocation, spin locks, RCU publication, trace delivery,
  diagnostics, and node-pool cleanup through ten narrow helpers. The
  high-level ``mt_*`` and ``mtree_*`` interfaces remain C composition callers
  for RCU, locking, allocation retry, and transaction policy. Native, KASAN
  Native, KCSAN, PREEMPT_RT, and Production Rust objects define all fourteen
  entries. Their C objects define none of the entries and exactly ten helpers.
  Fallback and non-direct KASAN retain fourteen C wrappers and lower-level Rust
  adapters. C-only retains all fourteen complete C implementations. All
  fourteen symbols retain the original GPL export metadata, with automatic
  Rust export suppressed. A GPL external-module probe resolves all fourteen
  symbols in Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4. All seven non-production configurations
  passed 3,809,321 of 3,809,321 Maple Tree runtime self-tests at SMP4. Native
  SMP4 also passed the eight existing Maple Tree KUnit suites, totaling 56
  cases. All eight ``LLVM=1 W=1`` configurations passed. Production SMP1 and
  SMP4 reached only the expected missing-root panic.

  Risk: A lock retry can unlock an external lock, reacquire in the wrong order,
  or corrupt lockdep state under PREEMPT_RT. A range, allocation, rollback, or
  cleanup defect can lose metadata, publish a partial write, retain nodes, or
  deadlock. A traversal defect can bypass pause, overflow, underflow, or
  dead-node restart. A direct entry can accidentally call an exported adapter
  or recursively call the public destroy entry. The exit condition is fourteen
  direct Rust definitions, no Native or Production C entry or same-named
  adapter, ten documented helpers, complete fallbacks, unchanged exported
  symbols and module ABI, and clean focused, runtime, adjacent, diagnostic,
  documentation, disassembly, and production-boot evidence.

Native XArray entry state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-xarray-entry-state`.

  Rust directly defines ``xa_load()``, ``xas_load()``, ``xas_destroy()``,
  ``xas_nomem()``, ``xas_create_range()``, ``xas_store()``,
  ``xas_get_mark()``, ``xas_set_mark()``, ``xas_clear_mark()``,
  ``xas_init_marks()``, ``xas_split_alloc()``, ``xas_split()``,
  ``xas_try_split_min_order()``, ``xas_try_split()``, ``xas_pause()``,
  ``__xas_prev()``, ``__xas_next()``, ``xas_find()``,
  ``xas_find_marked()``, ``xas_find_conflict()``, ``xa_store_range()``,
  ``xas_get_order()``, ``xa_get_order()``, and ``xa_destroy()``. The direct
  module owns entry detection, failure injection, dispatch, result selection,
  cleanup, and the complete interrupt-safe teardown span. It calls the native
  Rust state modules directly and does not round-trip through exported
  ``rust_xarray_*`` adapters.

  C retains node, cursor, slot, sibling, tagged-entry, and mark layouts;
  protected slot and parent access; RCU publication and reclamation;
  allocation; node accounting; and export metadata. Two narrow lock helpers
  serve the direct teardown entry. Native, KASAN Native, KCSAN, PREEMPT_RT,
  and Production Rust objects define all twenty-four entries. Their C objects
  define none of the entries and exactly two helpers. Fallback and non-direct
  KASAN retain twenty-four C wrappers and lower-level Rust adapters. C-only
  retains all twenty-four complete C implementations. Four entries retain
  ordinary exports and twenty retain GPL exports, with automatic Rust exports
  suppressed. A GPL external-module probe resolves all twenty-four symbols in
  Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 56
  focused cases across SMP1 and SMP4. Native SMP4 passed the twenty existing
  XArray KUnit suites, totaling 120 cases. Native, Fallback, and C-only SMP4
  each passed 158825682 of 158825682 XArray runtime checks. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 reached only
  the expected missing-root panic.

  Risk: A cursor, range, sibling, mark, or error-state defect can skip or
  duplicate indices, lose a mark, or leave a retry state inconsistent. A
  publication, allocation, or teardown defect can expose a partial split,
  retain or free live nodes, or restore interrupts after releasing the lock.
  A direct entry can accidentally call a retained exported adapter or recurse
  through its public entry. The exit condition is twenty-four direct Rust
  definitions, no Native or Production C entry or same-named adapter, two
  documented helpers, complete fallbacks, unchanged export classes and module
  ABI, and clean focused, runtime, adjacent, diagnostic, documentation,
  disassembly, and production-boot evidence.

Native page-table walk state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-page-table-walk-state`.

  Rust directly defines ``walk_page_range_mm_unsafe()``,
  ``walk_page_range()``, ``walk_kernel_page_table_range()``,
  ``walk_kernel_page_table_range_lockless()``,
  ``walk_page_range_debug()``, ``walk_page_range_vma_unsafe()``,
  ``walk_page_range_vma()``, ``walk_page_vma()``, and
  ``walk_page_mapping()``. The direct module owns range validation, VMA and
  mapping progression, hierarchy selection, folded depths, hole dispatch,
  callback and install handling, action transitions, error propagation, and
  lock-state selection.

  C retains page-table layout, topology lookup, predicates, allocation,
  huge-page splitting, PTE mapping and locking, MM and VMA lock assertions,
  hugetlb primitives, and the separate ``folio_walk_start()`` lifetime
  boundary. Fifty-four narrow helpers form the complete new C boundary.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all nine entries. Their C objects define none of the entries and exactly 54
  helpers. Fallback and non-direct KASAN retain complete C implementations.
  C-only retains all nine complete C implementations. All nine symbols remain
  unexported with automatic Rust exports suppressed, and external-module
  probes report all nine symbols undefined in Native, Fallback, and Production
  builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 72
  focused cases across SMP1 and SMP4. Native SMP4 passed 25 adjacent cases
  covering MM lifetime, exit and duplicate mapping, mmap, mprotect, VMA region,
  and VMA unmap behavior. All eight ``LLVM=1 W=1`` configurations passed.
  Production SMP1 and SMP4, Fallback SMP4, and C-only SMP4 reached only the
  expected missing-root panic.

  Risk: A hierarchy or range defect can skip or repeat entries, report a wrong
  folded depth, or cross a VMA or mapping boundary. A locking, mapping, or
  hugetlb defect can use unprotected entries, leave a mapping or lock
  unreleased, or modify a PTE after a failed installation. A boundary defect
  can move traversal policy into a C helper or leave a selected C definition
  in Native or Production objects. The exit condition is nine direct Rust
  definitions, no Native or Production C definitions, 54 documented helpers,
  unchanged unexported linkage, complete fallbacks, and clean focused,
  adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native page-table map state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-page-table-map-state`.

  Rust directly defines ``map_kernel_pages_prepare()``,
  ``map_kernel_pages_complete()``, ``vm_insert_page()``,
  ``vm_insert_pages()``, ``vm_map_pages()``, ``vm_map_pages_zero()``,
  ``vmf_insert_pfn_prot()``, ``vmf_insert_pfn()``,
  ``vmf_insert_page_mkwrite()``, ``vmf_insert_mixed()``,
  ``vmf_insert_mixed_mkwrite()``, ``remap_pfn_range_prepare()``,
  ``remap_pfn_range_complete()``, and ``remap_pfn_range()``. The direct
  module owns VMA, descriptor, and range validation; mapping transitions;
  page validation and insertion; batches and partial counts; PFN, mixed, and
  zero-page policy; remap preparation, traversal, tracking, failure rollback,
  and release; and cache, TLB, and MMU update order.

  C retains VMA and MM layout, page and folio ownership, reverse maps and
  counters, page-table topology and allocation, PTE lookup, locking,
  construction, and updates, architecture PFN and cache primitives, tracking
  allocation and release, lazy-MMU mode, range reclamation, and the shared
  ``get_locked_pte()`` and ``pfnmap_track_ctx_release()`` primitives.
  Ninety-four narrow helpers form the complete new C boundary. Native, KASAN
  Native, KCSAN, PREEMPT_RT, and Production Rust objects define all fourteen
  entries. Their C objects define none of the entries and exactly 94 helpers.
  Fallback and non-direct KASAN retain complete C implementations. C-only
  retains all fourteen complete C implementations. Eleven symbols preserve
  the original ten normal and one GPL-only exports. The other three remain
  unexported, and external-module probes report only those three symbols
  undefined in Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 56
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 25 adjacent cases covering MM lifetime, exit and duplicate mapping,
  mmap, mprotect, VMA region, and VMA unmap behavior. All eight ``LLVM=1 W=1``
  configurations passed. Production SMP1 and SMP4, Fallback SMP4, and C-only
  SMP4 reached only the expected missing-root panic.

  Risk: A range, batch, page-table, PFN, or remap defect can map the wrong
  extent, lose a page or partial count, touch an unprotected PTE, stop on
  retry, leak a tracking context, or leave a stale mapping. A boundary defect
  can move insertion, cache-mode, tracking, or rollback policy into a C
  helper or leave a selected C definition in Native or Production objects.
  The exit condition is fourteen direct Rust definitions, no Native or
  Production C definitions, 94 documented helpers, unchanged export classes
  and module ABI, complete fallbacks, and clean focused, adjacent, diagnostic,
  object, symbol, disassembly, documentation, and production-boot evidence.

Native GUP pin state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-gup-pin-state`.

  Rust directly defines ``unpin_user_page()``,
  ``unpin_user_pages_dirty_lock()``,
  ``unpin_user_page_range_dirty_lock()``, ``unpin_user_pages()``,
  ``unpin_user_folio()``, ``get_user_pages_remote()``,
  ``get_user_pages()``, ``get_user_pages_unlocked()``,
  ``get_user_pages_fast_only()``, ``get_user_pages_fast()``,
  ``pin_user_pages_fast()``, ``pin_user_pages_remote()``,
  ``pin_user_pages()``, and ``pin_user_pages_unlocked()``. The direct module
  owns argument validation, VMA decisions, mmap-lock state, fault retry and
  partial counts, long-term retry admission, fast sequence and interrupt
  scope, fast fallback and rollback, release grouping, dirty ordering, and
  final reference accounting.

  C retains address tags, current task and signal state, VMA lookup and
  predicates, locking and lockdep primitives, page-table follow and fault
  dispatch, page and folio references, cache flushing, long-term migration
  selection, the lockless page-table walk, sequence and IRQ primitives, folio
  dirtying, range grouping, and diagnostics. Fifty-two narrow helpers form
  the complete new C boundary. Native, KASAN Native, KCSAN, PREEMPT_RT, and
  Production Rust objects define all fourteen entries. Their C objects define
  none of the entries and exactly 52 helpers. Fallback and non-direct KASAN
  retain complete C implementations. C-only retains all fourteen complete C
  implementations. Eleven symbols keep their normal exports and three fast
  entries keep their GPL-only exports. External-module probes resolve all
  fourteen symbols in Native, Fallback, and Production builds.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 64
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 34 adjacent cases covering MM lifetime, exit and duplicate mapping,
  mmap, page-table map and walk, and process-VM access behavior. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4, Fallback
  SMP4, and C-only SMP4 reached only the expected missing-root panic.

  Risk: A lock, VMA, flag, fault, partial-count, or long-term retry defect can
  retain a lock, misclassify an address, lose or leak page references, or
  discard pages already returned to a caller. A fast-path defect can walk
  without the required guard, ignore a fork-time race, or fall back when
  fast-only was requested. A release defect can over-release a pin, dirty
  the wrong folio, or return early while losing caller state. The exit
  condition is fourteen direct Rust definitions, no Native or Production C
  definitions, 52 documented helpers, unchanged ordinary and GPL exports,
  complete fallbacks, and clean focused, adjacent, diagnostic, object,
  symbol, disassembly, documentation, and production-boot evidence.

Native direct reclaim state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-direct-reclaim-state`.

  Rust directly defines ``allow_direct_reclaim()``,
  ``throttle_direct_reclaim()``, ``shrink_node()``, ``shrink_zones()``,
  ``do_try_to_free_pages()``, and ``try_to_free_pages()``. It also directly
  defines the shared ``flush_reclaim_state()`` and ``snapshot_refaults()``
  entries. The direct module owns scan-control policy, scan-cost folding and
  decay, deactivation and cache trimming, memcg and node traversal, LRU and
  reclaim call order, counter snapshots, pressure and congestion updates,
  progress recovery, priority and retry transitions, throttle admission and
  wait outcomes, and result selection.

  C retains scan-control layout, task and signal state, counter and lock
  operations, zone and nodemask traversal, zone and watermark queries, memcg
  protection and iteration, wait queues, congestion flags, reclaim engine
  primitives, and accounting and trace ABI. One hundred five narrow helpers
  form the complete new C boundary. Native, KASAN Native, KCSAN, PREEMPT_RT,
  and Production Rust objects define all six production entries and both
  shared entries. Their C objects define none of those entries and exactly
  105 helpers. Fallback and non-direct KASAN retain complete C
  implementations. C-only retains all six complete production entries. All
  eight implementation entries remain unexported, with automatic Rust
  exports suppressed.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 61 adjacent cases with one expected configuration skip across twelve
  suites covering MM lifetime, teardown, mapping, VMA, page-table, GUP, and
  process-VM access behavior. All eight ``LLVM=1 W=1`` configurations passed.
  Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
  SMP4 starts reached only the expected missing-root panic.

  Risk: A scan-control or cost defect can lose a counter, retain an obsolete
  priority, restore the wrong GFP mask, or leave task reclaim state bound. A
  traversal or policy defect can scan a protected cgroup, skip an eligible
  node, abandon a required retry, or stop before reclaim or compaction can
  proceed. A throttle defect can miss a wakeup, wait after a fatal signal, or
  turn an allocation failure into the wrong signal outcome. The exit
  condition is six direct production Rust definitions, two direct shared
  entries, no Native or Production C definitions, 105 documented helpers,
  unchanged unexported linkage, complete fallbacks, and clean focused,
  adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native kswapd state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-kswapd-state`.

  Rust directly defines ``wakeup_kswapd()``, ``kswapd_run()``,
  ``kswapd_stop()``, ``kswapd_clear_hopeless()``,
  ``kswapd_try_clear_hopeless()``, and ``kswapd_test_hopeless()``. The module
  owns the private background worker and node balance implementation:
  allocation-order fallback, priority selection, watermark boost lifetime,
  background aging and scan order, wait and sleep sequencing, freezer and
  stop outcomes, hopeless recovery, and thread publication and rollback.

  C retains task flags and role, node locks and fields, wait and scheduler
  primitives, freezer and kthread callbacks, zone and watermark queries,
  watermark-boost locking, memcg and LRU aging primitives, compaction
  handoff, PSI and filesystem-reclaim scopes, vmstat and trace points, and
  error and boot reporting. The module reuses the retained scan-control,
  managed-zone, and direct-reclaim helper boundary from the completed
  direct-reclaim package. Seventy-nine narrow helpers in the kswapd package
  form its new C boundary. Native, KASAN Native, KCSAN, PREEMPT_RT, and
  Production Rust objects define all six entries. Their C objects define none
  of the entries and exactly 79 helpers. Fallback, non-direct KASAN, and
  C-only retain all six complete C implementations and zero package helpers.
  All six entries remain unexported, with automatic Rust exports suppressed.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 58 adjacent cases across twelve suites covering direct reclaim, MM
  lifetime, teardown, mapping, VMA, page-table, GUP, and process-VM access
  behavior. All eight ``LLVM=1 W=1`` configurations passed. Production SMP1
  and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN SMP4 starts
  reached only the expected missing-root panic.

  Risk: A wakeup defect can raise the wrong request, clobber a concurrent
  writer, wake an inactive queue, or skip needed compaction. A balance defect
  can retain a boost, choose the wrong reclaim priority, write during
  boost-only reclaim, or clear active and congestion state out of order. A
  sleep defect can miss a premature wakeup, retain stale thresholds, sleep
  after stop, or leave a wait entry queued. A lifecycle defect can publish a
  task without a valid worker, hold the node lock after failure, or leave a
  stopped task attached to a node. The exit condition is six direct
  production Rust definitions, no Native or Production C definitions, 79
  documented helpers, unchanged unexported linkage, complete fallbacks, and
  clean focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
  documentation, and production-boot evidence.

Native compaction state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-compaction-state`.

  Rust directly defines ``try_to_compact_pages()``,
  ``reset_isolation_suitable()``, ``compaction_suitable()``,
  ``compaction_defer_reset()``, ``compaction_zonelist_suitable()``,
  ``wakeup_kcompactd()``, ``kcompactd_run()``, and ``kcompactd_stop()``. The
  module owns allocation-order and zone suitability, deferral transitions,
  direct zonelist traversal, compact-control initialization, scan and rescan
  ordering, migration call order, capture success, free-page rollback,
  proactive scoring, request coalescing, and kcompactd lifecycle and error
  recovery.

  C retains pageblock and allocator state, watermarks, zone and node
  accounting, cpuset admission, task and signal gates, page isolation and
  migration primitives, allocation and locking callbacks, waitqueues,
  freezable kthread state, PSI, tracing, and vm events. The direct-entry,
  scan-control, and reclaim packages supply their retained boundaries. This
  package adds 139 narrow helpers under
  ``include/linux/compaction-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all eight entries. Their C
  objects define none of the entries and exactly 139 helpers. Fallback,
  non-direct KASAN, and C-only retain all eight complete C implementations and
  zero package helpers. All eight entries remain unexported, with automatic
  Rust exports suppressed.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 102 adjacent cases and skipped one huge-page case across 19 suites
  covering direct and background reclaim, MM lifetime, teardown, mapping,
  VMA, page-table, GUP, and process-VM access behavior. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 and the
  KUnit-disabled Fallback, C-only, and KASAN SMP4 starts reached only the
  expected missing-root panic.

  Risk: A suitability or deferral defect can start compaction with insufficient
  free memory, emit the wrong trace order, discard a retry, or reset failure
  state too early. A scan defect can reverse or skip cached scanners, rescan a
  completed pageblock, miss capture success, or leave migration and free-page
  lists behind. A rollback defect can leak isolated pages, clear a newer cache
  position, or publish a contended result after migration failure. A daemon
  defect can merge or clear a live request, sleep after stop, miss a wakeup,
  leave a task marker set, or publish a failed thread pointer. The exit
  condition is eight direct production Rust definitions, no Native or
  Production C definitions, 139 documented helpers, unchanged unexported
  linkage, complete fallbacks, and clean focused, adjacent, diagnostic, object,
  symbol, ABI, disassembly, documentation, and production-boot evidence.

Native memory-locking state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-mlock-state`.

  Rust directly defines ``can_do_mlock()``, ``mlock_drain_local()``,
  ``mlock_drain_remote()``, ``need_mlock_drain()``, ``mlock_folio()``,
  ``mlock_new_folio()``, ``munlock_folio()``, ``user_shm_lock()``, and
  ``user_shm_unlock()``. The module owns current-limit and capability
  admission, local and remote drain decisions, pointer tag decoding, LRU, new,
  and munlock batch order, folio classification and count maintenance, active
  and unevictable transitions, LRU publication and rollback, accounting order,
  and shared-memory quota admission and release.

  C retains task and capability queries, per-CPU batch and local-lock storage,
  batch insertion and drain primitives, folio and LRU layout and flags, LRU
  locks and list operations, statistics, VM events, shared-memory locking,
  and ucount operations. This package adds 51 narrow helpers under
  ``include/linux/mlock-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all nine entries. Their C
  objects define none of the entries and exactly 51 helpers. Fallback,
  non-direct KASAN, and C-only retain all nine complete C implementations and
  zero package helpers. ``can_do_mlock()`` retains its ordinary export class;
  the other eight entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 106 adjacent cases and skipped one huge-page case across 20 suites
  covering reclaim, compaction, MM lifetime, teardown, mapping, VMA,
  page-table, GUP, and process-VM access behavior. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 and the
  KUnit-disabled Fallback, C-only, and KASAN SMP4 starts reached only the
  expected missing-root panic.

  Risk: A policy defect can admit excess locked memory or ignore an allowed
  operation. A batch defect can misclassify a tagged folio, drain in the wrong
  order, leak a reference, or unlock a stale lruvec. A transition defect can
  lose the shared mlock count, publish the wrong LRU state, or report the
  wrong event. A quota defect can leak an increment or reference. An injected
  failure can retain a local or shared-memory lock. The exit condition is nine
  direct production Rust definitions, no Native or Production C definitions,
  51 documented helpers, unchanged ordinary and unexported linkage, complete
  fallbacks, and clean focused, adjacent, diagnostic, object, symbol, ABI,
  disassembly, documentation, and production-boot evidence.

Native NUMA memory-policy state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-numa-mempolicy-state`.

  Rust directly defines ``get_task_policy()``, ``__get_vma_policy()``,
  ``get_vma_policy()``, ``mpol_rebind_task()``, ``mpol_rebind_mm()``,
  ``apply_policy_zone()``, ``mempolicy_in_oom_domain()``, and
  ``init_nodemask_of_mempolicy()``. The module owns task and VMA fallback,
  interleave-index adjustment, policy mode and flag classification, static,
  relative, and remapped nodemask selection, task and address-space rebind
  sequencing, zone eligibility, OOM-domain intersection, and current-task
  nodemask recovery.

  C retains task, VMA, mempolicy, nodemask, and iterator layout, task and
  mmap locks, VMA callback ABI, nodemask operations, node mapping, global
  policy state, and invariant checks. This package adds 37 narrow helpers
  under ``include/linux/numa-mempolicy-state-rust.h``. Native, KASAN Native,
  KCSAN, PREEMPT_RT, and Production Rust objects define all eight entries.
  Their C objects define none of the entries and exactly 37 helpers.
  Fallback, non-direct KASAN, and C-only retain all eight complete C
  implementations and zero package helpers. ``get_task_policy()`` retains
  its module-restricted GPL export for ``kvm``; the other seven entries
  remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 111 adjacent cases and skipped one huge-page case across 22 built
  MM suites covering reclaim, compaction, memory locking, MM lifetime,
  teardown, mapping, VMA, maple and xarray, page tables, GUP, process-VM
  access, and VMA unmapping. One initial maple concurrent run exposed an
  existing global-counter isolation race; the preserved log records the
  extra natural call, and the isolated rerun passed 5 of 5. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 and the
  KUnit-disabled Fallback, C-only, and KASAN SMP4 starts reached only the
  expected missing-root panic.

  Risk: A lookup defect can return the wrong task or VMA policy, omit a
  callback, or calculate the wrong interleave index. A rebind defect can
  apply the wrong static, relative, or remap transform, publish cpuset state
  too early, skip a VMA, or release a lock before policy update completes. A
  zone or OOM defect can broaden an allocation domain or ignore a bind
  restriction. The exit condition is eight direct production Rust
  definitions, no Native or Production C definitions, 37 documented
  helpers, unchanged module-restricted and unexported linkage, complete
  fallbacks, and clean focused, adjacent, diagnostic, object, symbol, ABI,
  disassembly, documentation, and production-boot evidence.

Native OOM killer state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-oom-kill-state`.

  Rust directly defines ``find_lock_task_mm()``, ``oom_badness()``,
  ``exit_oom_victim()``, ``oom_killer_enable()``,
  ``oom_killer_disable()``, ``register_oom_notifier()``,
  ``unregister_oom_notifier()``, ``out_of_memory()``,
  ``pagefault_out_of_memory()``, ``__x64_sys_process_mrelease()``, and
  ``__ia32_sys_process_mrelease()``. The module owns killer lifecycle,
  notifier call ownership, allocation constraint classification, candidate
  scoring and selection, victim exclusion, process termination and reserve
  ordering, memory-cgroup group kills, page-fault cleanup, the reaper worker
  and timer state, retry and terminal failure decisions, and
  process-mrelease admission and release.

  C retains task, process, MM, VMA, control, timer, and notifier layout,
  synchronization and references, RCU and process traversal, MM flags and
  accounting, Maple Tree VMA walking, page-table reaping, memory-cgroup and
  callback operations, node and cpuset queries, pidfd lookup, diagnostics,
  sysctl and notifier metadata, and syscall trace metadata. This package
  adds 129 narrow helpers under ``include/linux/oom-kill-state-rust.h``.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
  define all eleven entries. Their C objects define none of the entries and
  exactly 129 helpers. Fallback, non-direct KASAN, and C-only retain all
  eleven complete C implementations and zero package helpers.
  ``register_oom_notifier()`` and ``unregister_oom_notifier()`` retain their
  GPL exports; the other nine entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 32
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 115 adjacent cases and skipped one configured huge-page case across
  23 suites covering reclaim, compaction, memory locking, NUMA policy, MM
  lifetime, teardown, mapping, VMA, maple and xarray, page tables, GUP,
  process-VM access, and VMA unmapping. All eight ``LLVM=1 W=1``
  configurations passed. Production SMP1 and SMP4 and the KUnit-disabled
  Fallback, C-only, and KASAN SMP4 starts reached only the expected
  missing-root panic.

  Risk: A selection defect can choose an unkillable or ineligible task,
  miscalculate badness, or release the wrong reference. A termination defect
  can grant reserves before SIGKILL, skip a process sharing the victim MM,
  or unbalance victim state. A lifecycle or reaper defect can fail to roll
  back disable, queue twice, leak a task reference, sleep after the terminal
  retry, omit a failed-reap diagnostic, or publish the wrong skip state. A
  syscall defect can return the wrong error or release an MM incorrectly.
  The exit condition is eleven direct production Rust definitions, no
  Native or Production C definitions, 129 documented helpers, unchanged
  GPL and unexported linkage, complete fallbacks, and clean focused,
  adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native Tree RCU grace-period state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-rcu-gp-state`.

  Rust directly defines ``synchronize_rcu()``,
  ``get_completed_synchronize_rcu_full()``,
  ``get_state_synchronize_rcu()``, ``get_state_synchronize_rcu_full()``,
  ``start_poll_synchronize_rcu()``,
  ``start_poll_synchronize_rcu_full()``,
  ``poll_state_synchronize_rcu()``,
  ``poll_state_synchronize_rcu_full()``, ``cond_synchronize_rcu()``,
  ``cond_synchronize_rcu_full()``, ``synchronize_rcu_expedited()``,
  ``start_poll_synchronize_rcu_expedited()``,
  ``start_poll_synchronize_rcu_expedited_full()``,
  ``cond_synchronize_rcu_expedited()``, and
  ``cond_synchronize_rcu_expedited_full()``. The module owns blocking and
  early-boot classification, ordinary and expedited policy selection,
  snapshot and completion policy, barrier placement, request start and
  rollback order, ordinary direct-wait selection, conditional public-entry
  composition, expedited funnel and worker selection, expedited polled
  request arming, final unlock order, and results.

  C retains RCU node, per-CPU, sequence, completion, stack-head, wait, and
  RCU-head layouts, sequence arithmetic, root and expedited completion
  comparisons, the grace-period node lock and IRQ state, callback waiting,
  ordinary request publication, expedited funnel and mutex ownership, worker
  readiness, CPU selection, workqueue handoff, poll-lock state, wakeups,
  tracepoints, read-side maps, lockdep diagnostics, memory barriers, and
  complete fallback bodies. This package adds 37 narrow helpers under
  ``include/linux/rcu-gp-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all fifteen entries. Their C
  objects define none of the entries and exactly 37 helpers. Fallback,
  non-direct KASAN, and C-only retain all fifteen complete C implementations
  and zero package helpers. All fifteen entries retain their original GPL
  exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4 with no diagnostic report. Native SMP4
  passed 60 adjacent cases across eight RCU callback, RCU wait, file RCU,
  per-CPU reference, closure, workqueue, and completion suites. All eight
  ``LLVM=1 W=1`` configurations passed. Production SMP1 and SMP4 and the
  KUnit-disabled Fallback, C-only, and KASAN SMP4 starts reached only the
  expected missing-root panic.

  Risk: A policy defect can miss expedited precedence, normal fallback, or
  early-boot vacuous handling. A sequence defect can omit a barrier, choose
  the wrong request generation, misclassify a not-tracked component, or
  return a stale cookie. A concurrency defect can retain the funnel mutex,
  choose the wrong worker path, fail to wake a worker, or publish an
  expedited poll request after rollback. A test-control defect can let
  unrelated interrupt or softirq RCU calls consume an injected failure. The
  exit condition is fifteen direct production Rust definitions, no Native or
  Production C definitions, 37 documented helpers, unchanged GPL linkage,
  complete fallbacks, and clean focused, adjacent, diagnostic, object,
  symbol, ABI, disassembly, documentation, and production-boot evidence.

Native Tree SRCU grace-period state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-srcu-gp-state`.

  Rust directly defines ``synchronize_srcu_expedited()``,
  ``synchronize_srcu()``, ``get_state_synchronize_srcu()``,
  ``start_poll_synchronize_srcu()``,
  ``poll_state_synchronize_srcu()``, ``srcu_expedite_current()``, and
  ``srcu_batches_completed()``. The module owns read-side and scheduler
  checks, ordinary and expedited policy selection, scheduler-inactive
  completion, snapshot and completed-cookie policy, callback lifecycle
  selection, barrier placement, per-CPU request update and rollback, funnel
  handoff, expedited-current transitions, migration release order, and final
  results.

  C retains SRCU reader-index counters and scans, sequence arithmetic,
  per-CPU and node layouts, NMI-safe reader guards, per-CPU locks and IRQ
  state, callback lists, completion and RCU-head layouts, funnel
  publication, workqueues, timers, read-side lock maps, lockdep diagnostics,
  memory barriers, kernel diagnostics, and complete fallback bodies. This
  package adds 32 narrow helpers under
  ``include/linux/srcu-gp-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all seven entries. Their C
  objects define none of the entries and exactly 32 helpers. Fallback,
  non-direct KASAN, and C-only retain all seven complete C implementations
  and zero package helpers. All seven entries retain their original GPL
  exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 12 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 60 adjacent cases across eight RCU
  callback, RCU wait, file RCU, per-CPU reference, closure, workqueue, and
  completion suites. All eight ``LLVM=1 W=1`` configurations passed.
  Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
  SMP4 starts reached only the expected missing-root panic.

  Risk: A policy defect can skip expedited selection or mishandle a
  scheduler-inactive caller. A sequence defect can take a snapshot after a
  request update, return a stale cookie, or omit a barrier. A callback
  defect can publish unpublished stack state or skip teardown. A start
  defect can select the wrong per-CPU data, omit funnel publication, or leak
  a lock or reader index on rollback. An expedited-current defect can choose
  the wrong transition, queue twice, or leave migration disabled. A
  test-control defect can let unrelated interrupt or softirq callers change
  controlled state. The exit condition is seven direct production Rust
  definitions, no Native or Production C definitions, 32 documented helpers,
  unchanged GPL linkage, complete fallbacks, and clean focused, adjacent,
  diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native classic Tasks RCU state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-rcu-tasks-state`.

  Rust directly defines ``call_rcu_tasks()``, ``synchronize_rcu_tasks()``,
  ``rcu_barrier_tasks()``, ``show_rcu_tasks_classic_gp_kthread()``,
  ``rcu_tasks_torture_stats_print()``, ``get_rcu_tasks_gp_kthread()``,
  ``rcu_tasks_get_gp_data()``, ``exit_tasks_rcu_start()``, and
  ``exit_tasks_rcu_finish()``. The module owns callback enqueue and wake
  policy, lazy timer scheduling, kthread setup and sleep policy, grace-period
  scheduling and retry order, task and holdout scans, callback fanout and
  invocation, barrier state, process-exit list transitions, rollback, and
  final results.

  C retains the classic Tasks RCU instance, per-CPU layout, locks and IRQ
  state, RCU read-side guards, callback and timer ABI, workqueue, rcuwait,
  task lists, holdout and exit lists, sequence arithmetic, diagnostics, and
  complete fallback bodies. This package adds 147 narrow helpers under
  ``include/linux/rcu-tasks-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all nine entries. Their C
  objects define none of the entries and exactly 147 helpers. Fallback,
  non-direct KASAN, and C-only retain all nine complete C implementations and
  zero package helpers. Seven entries retain their GPL exports and two exit
  entries remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 12 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 60 adjacent cases across eight RCU
  callback, RCU wait, file RCU, per-CPU reference, closure, workqueue, and
  completion suites. All eight ``LLVM=1 W=1`` configurations passed.
  Production SMP1 and SMP4 and the KUnit-disabled Fallback, C-only, and KASAN
  SMP4 starts reached only the expected missing-root panic.

  Risk: An enqueue defect can select the wrong queue, release guards out of
  order, or miss a wake. A grace-period defect can scan the wrong task lists,
  lose a holdout pin, or release serialization with state outstanding. A
  callback or barrier defect can queue excess work, omit a CPU marker, or
  return before callbacks run. An exit-list defect can add or remove the task
  in the wrong order. A test-control defect can let unrelated task callers
  change controlled state. The exit condition is nine direct production Rust
  definitions, no Native or Production C definitions, 147 documented helpers,
  unchanged export classes, complete fallbacks, and clean focused, adjacent,
  diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native per-CPU reader-writer semaphore state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-percpu-rwsem-state`.

  Rust directly defines ``__percpu_init_rwsem()``,
  ``percpu_free_rwsem()``, ``__percpu_down_read()``,
  ``percpu_is_read_locked()``, ``percpu_down_write()``,
  ``percpu_up_write()``, and ``__percpu_up_read()``. The module owns reader
  and writer admission, contention waits, waiter selection, reader draining,
  release ordering, rollback, and final results.

  C retains the semaphore layout, per-CPU counters, atomics, memory barriers,
  ``rcu_sync``, ``rcuwait``, waitqueues, scheduling, preemption, lockdep,
  tracing, inline fast paths, and complete fallback bodies. This package adds
  48 narrow helpers under ``include/linux/percpu-rwsem-state-rust.h`` plus one
  Rust waitqueue callback entry. Native, KASAN Native, KCSAN, PREEMPT_RT, and
  Production Rust objects define all seven entries. Their C objects define
  none of the entries and exactly 48 helpers. Fallback, non-direct KASAN, and
  C-only retain all seven complete C implementations and zero package
  helpers. All seven entries retain their GPL exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 40
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 12 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 60 adjacent cases across eight
  related suites. All eight ``LLVM=1 W=1`` configurations passed. Production
  and final startup checks reached only the expected missing-root panic.

  Risk: An admission defect can unbalance a reader counter or grant the wrong
  waiter kind. A wait defect can corrupt FIFO order, pair the waiter store and
  load incorrectly, or sleep after admission. A writer defect can drain
  readers before RCU synchronization or miss a wake. A release defect can
  publish block release in the wrong order or release a reader on the wrong
  CPU. A rollback defect can drop a reader twice or lose writer synchronization
  state. A test-control defect can let unrelated task callers change
  controlled state. The exit condition is seven direct production Rust
  definitions, no Native or Production C definitions, 48 documented helpers,
  unchanged GPL linkage, complete fallbacks, and clean focused, adjacent,
  diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native stop-machine state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-stop-machine-state`.

  Rust directly defines ``stop_machine()``, ``stop_machine_cpuslocked()``,
  ``stop_core_cpuslocked()``, and ``stop_machine_from_inactive_cpu()``. The
  module owns request setup, completion accounting, multi-CPU state
  transitions, acknowledgment, IRQ disable and restore order, callback
  selection, inactive-CPU busy-wait settlement, rollback, and final results.
  It also implements the retained multi-CPU callback ABI.

  C retains per-CPU stoppers, work queues, raw locks, completions, CPU masks,
  interrupt and RCU operations, callback ABI layouts, serialization locks,
  and complete fallback bodies. This package adds 40 narrow helpers under
  ``include/linux/stop-machine-state-rust.h`` and five C KUnit controls.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all four entries and the retained callback. Their C objects define none of
  the entries and exactly 40 helpers. Fallback, non-direct KASAN, and C-only
  retain all four complete C implementations and zero package helpers. Two
  entries retain their GPL exports and two entries remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 64
  focused cases across SMP1 and SMP4 with no diagnostic report. The true SMT
  topology added eight passing cases. Temporary KUnit configurations for
  Fallback and C-only passed 12 applicable cases across SMP1 and SMP4. Native
  SMP4 passed 84 adjacent cases across eleven concurrency, workqueue, RCU,
  wait, and sibling state suites. All eight ``LLVM=1 W=1`` configurations
  passed. Production and final startup checks reached only the expected
  missing-root panic.

  Risk: A request defect can use the wrong mask, participant count, or
  early-boot path. A completion defect can observe a result before
  publication or unlock before stoppers finish. A protocol defect can publish
  a state in the wrong order, omit an acknowledgment, run the callback on the
  wrong CPU, or restore interrupts early. An inactive-CPU defect can sleep in
  the busy-wait path or release serialization early. A test-control defect
  can let unrelated task callers change controlled state. The exit condition
  is four direct production Rust definitions, no Native or Production C
  definitions, 40 documented helpers, unchanged export classes, an internal
  callback ABI, complete fallbacks, and clean focused, adjacent, diagnostic,
  object, symbol, ABI, disassembly, documentation, and production-boot
  evidence.

Native workqueue rescuer state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-workqueue-rescuer-state`.

  Rust directly defines ``init_rescuer()``, ``release_rescuer()``,
  ``rescuer_rebind()``, ``send_mayday()``, ``pool_mayday_timeout()``,
  ``assign_rescuer_work()``, and ``rescuer_thread()``. The module owns
  creation admission, rollback, publication, initial affinity, wakeup, mayday
  deduplication, timer scanning, cursor traversal, batching, kthread attach
  and execution, final stop and release, and rebind decisions.

  C retains workqueue, worker, pool, and pool-workqueue layouts, list and hash
  traversal, allocation, locks, timers, kthread and CPU mask primitives,
  worker attachment, work execution, diagnostics, and complete fallback
  bodies. This package adds 62 narrow helpers under
  ``include/linux/workqueue-rescuer-state-rust.h``. It also adds eight C
  KUnit controls and seven Rust KUnit observers outside the production helper
  count. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
  define all seven entries. Their C objects define none of the entries and
  exactly 62 helpers. Fallback, non-direct KASAN, and C-only retain all seven
  complete C implementations and zero package helpers. All seven entries
  remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 64
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 20 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 110 adjacent cases across fifteen
  completion, wait, workqueue, RCU, stop-machine, and per-CPU rwsem suites.
  All eight ``LLVM=1 W=1`` configurations passed. Production and final
  startup checks reached only the expected missing-root panic.

  Risk: A creation defect can mix rollback ownership or publish before affinity
  and task setup complete. A mayday defect can enqueue a duplicate reference,
  omit a wakeup, or release the wrong pool reference. A scanning or selection
  defect can skip work, corrupt the cursor, or exceed the batch policy. A
  kthread defect can mix attach and lock order, clear worker identity early,
  park an unstoppable task, or release an attached pool. A rebind defect can
  unbind an attached rescuer. A test-control defect can observe unrelated
  callers. The exit condition is seven direct internal Rust definitions, no
  Native or Production C definitions, 62 documented helpers, eight KUnit
  controls, unchanged unexported linkage, complete fallbacks, and clean
  focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
  documentation, and production-boot evidence.

Native IRQ domain state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-irq-domain-state`.

  Rust directly defines ``irq_domain_instantiate()``,
  ``irq_domain_remove()``, ``irq_domain_update_bus_token()``,
  ``irq_domain_create_simple()``, ``irq_domain_create_legacy()``,
  ``irq_find_matching_fwspec()``, ``irq_set_default_domain()``, and
  ``irq_get_default_domain()``. The module owns input validation, name
  selection, reference and allocation rollback, root locking setup,
  hierarchy linking, generic-chip setup, initializer cleanup, publication,
  descriptor and terminal association policy, removal, bus-token updates,
  lookup priority, default-domain storage policy, and final release.

  C retains IRQ-domain, firmware-node, ops, info, fwspec, generic-chip, and
  callback layouts, allocation and reference primitives, the global mutex,
  list and radix-tree storage, descriptor allocation, association, hierarchy
  checks, diagnostic output, and complete fallback bodies. This package adds
  72 narrow helpers under ``include/linux/irq-domain-state-rust.h``. It also
  adds four C KUnit controls and seven Rust KUnit observers outside the
  production helper count. Native, KASAN Native, KCSAN, PREEMPT_RT, and
  Production Rust objects define all eight entries. Their C objects define
  none of the entries and exactly 72 helpers. Fallback, non-direct KASAN, and
  C-only retain all eight complete C implementations and zero package
  helpers. All eight entries preserve their GPL export class.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 56
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 16 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 117 adjacent cases across sixteen
  completion, wait, workqueue, RCU, stop-machine, per-CPU rwsem, and IRQ
  domain suites. All eight ``LLVM=1 W=1`` configurations passed. Production,
  Fallback, C-only, and KASAN final startup checks reached only the expected
  missing-root panic. External modules resolved all eight GPL symbols on
  Native, Fallback, and Production.

  Risk: A validation defect can accept incompatible mapping limits. A name
  or reference defect can leak or free owned storage too early. A publication
  defect can expose a domain before initializer, parent, or generic-chip
  completion. A rollback defect can leave a fwnode, name, chip, or domain
  allocated after failure. A removal defect can free the domain before
  observation or clear another default domain. A lookup defect can choose
  the wrong callback priority or token. A test-control defect can observe
  unrelated callers. The exit condition is eight direct GPL Rust definitions,
  no Native or Production C definitions, 72 documented helpers, four KUnit
  controls, complete fallbacks, and clean focused, adjacent, diagnostic,
  object, symbol, ABI, disassembly, documentation, and production-boot
  evidence.

Native IRQ affinity state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-irq-affinity-state`.

  Rust directly defines ``irq_can_set_affinity()``,
  ``irq_can_set_affinity_usr()``, ``irq_do_set_affinity()``,
  ``irq_affinity_schedule_notify_work()``, ``irq_set_affinity_locked()``,
  ``irq_update_affinity_desc()``, ``irq_set_affinity()``,
  ``irq_force_affinity()``, ``__irq_apply_affinity_hint()``,
  ``irq_set_affinity_notifier()``, ``irq_setup_affinity()``, and
  ``irq_set_vcpu_affinity()``. The module owns admission, target filtering
  and selection, irqchip programming, pending migration, activation
  deferral, hint publication, notifier lifecycle, descriptor updates,
  automatic setup, and vCPU callback selection.

  C retains IRQ descriptor, data, chip, action, cpumask, workqueue, kref,
  and notifier layouts, raw locking and activation primitives, mask
  operations, callbacks, scheduling, diagnostics, and complete fallback
  bodies. This package adds 57 narrow helpers under
  ``include/linux/irq-affinity-state-rust.h``. It also adds three C KUnit
  controls and seven Rust KUnit observers outside the production helper
  count. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
  objects define all twelve entries. Their C objects define none of the
  entries and retain exactly 57 helpers. Fallback, non-direct KASAN, and
  C-only retain all twelve complete C implementations and zero package
  helpers. Six entries preserve their GPL export class and six entries
  remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 72
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 24 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 126 adjacent cases across
  seventeen completion, wait, workqueue, RCU, stop-machine, per-CPU rwsem,
  and IRQ suites. Six external probes resolved all GPL entries on Native,
  Fallback, and Production and rejected all internal entries in modpost.
  Production, Fallback, C-only, and KASAN final startup checks reached only
  the expected missing-root panic. Native, Fallback, C-only, KCSAN,
  PREEMPT_RT, and Production passed final ``W=1`` builds. Package objects
  passed strict 2048-byte KASAN builds; final KASAN images used a 4096-byte
  threshold for two existing unrelated stack-frame limits.

  Risk: An admission defect can reject a valid explicit per-CPU change or
  permit a managed user-space change. A mask defect can program an offline
  CPU, ignore housekeeping isolation, use the wrong forced mask, or narrow
  automatic affinity outside the CPU node. A result defect can copy a
  rejected mask, skip effective-affinity validation, or fail to notify an
  IRQ thread. A pending or activation defect can lose a migration request,
  overwrite a pending mask, or program an inactive IRQ. A notifier defect
  can publish before initialization, leak a work reference, release a live
  notifier, or miss cancellation. The exit condition is twelve direct Rust
  definitions, no Native or Production C definitions, 57 documented
  helpers, three KUnit controls, six preserved GPL exports, six internal
  entries, complete fallbacks, and clean focused, adjacent, diagnostic,
  object, symbol, ABI, disassembly, documentation, and production-boot
  evidence.

Native IRQ thread state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-irq-thread-state`.

  Rust directly defines ``irq_wake_thread()``, ``irq_thread()``,
  ``irq_wait_for_interrupt()``, ``irq_thread_check_affinity()``,
  ``irq_thread_fn()``, ``irq_forced_thread_fn()``,
  ``irq_finalize_oneshot()``, ``irq_wake_secondary()``,
  ``irq_thread_set_ready()``, ``wake_threads_waitq()``,
  ``wake_up_and_wait_for_irq_thread_ready()``,
  ``irq_setup_forced_threading()``, ``setup_irq_thread()``,
  ``irq_thread_dtor()``, and ``irq_stop_thread()``. The module owns action
  selection, dispatch, forced setup, secondary publication, thread creation
  and binding, deferred affinity, readiness, wake and stop draining, forced
  context, oneshot completion, active-count release, abnormal exit cleanup,
  and final stop.

  C retains IRQ descriptor, data, action, thread, waitqueue, thread-mask,
  task-work, and callback layouts, descriptor lookup, locks, counters,
  kthread and task-reference operations, binding, scheduler operations, task
  work, context control, diagnostics, and complete fallback bodies. This
  package adds 77 narrow helpers under
  ``include/linux/irq-thread-state-rust.h``. It also adds four C KUnit
  controls and seven Rust KUnit observers outside the production helper
  count. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
  objects define all fifteen entries. Their C objects define none of the
  entries and retain exactly 77 helpers. Fallback, non-direct KASAN, and
  C-only retain all fifteen complete C implementations and zero package
  helpers. One entry preserves its GPL export class and fourteen entries
  remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 48
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 12 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 132 adjacent cases across eighteen
  completion, wait, workqueue, RCU, stop-machine, per-CPU rwsem, and IRQ
  suites. Six external probe builds resolved the one GPL entry on Native,
  Fallback, and Production and rejected all fourteen internal entries in
  modpost. Production, Fallback, C-only, and KASAN final startup checks
  passed eight starts at SMP1 and SMP4 with only the expected missing-root
  panic. Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
  and Production passed final ``W=1`` package-object builds. Package objects
  passed strict 2048-byte KASAN builds. Final KASAN images used a 4096-byte
  threshold for two existing unrelated stack-frame limits.

  Risk: A wake defect can skip or select the wrong action, scan past the first
  match, or wake an IRQ thread without a valid active count. A setup defect
  can lose a task reference, bind in the wrong order, publish a secondary
  action early, or clear a deferred affinity retry. A wait defect can lose a
  final stop-time run or return in the wrong task state. A oneshot defect can
  clear another action mask, retry during a hard handler, or unmask a live
  mask. A forced-context defect can leak interrupts or bottom-half state. An
  abnormal-exit defect can suppress cleanup, retain an active count, or clear
  exit-work early. A lock defect can hold the descriptor lock across
  scheduling, callback, or task-work work. The exit condition is fifteen
  direct Rust definitions, no Native or Production C definitions, 77
  documented helpers, four KUnit controls, one preserved GPL export, fourteen
  internal entries, complete fallbacks, and clean focused, adjacent,
  diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native clock-event state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-clockevent-state`.

  Rust directly defines ``clockevent_delta2ns()``,
  ``clockevents_unbind_device()``, ``clockevents_register_device()``,
  ``clockevents_config_and_register()``, ``clockevents_switch_state()``,
  ``clockevents_shutdown()``, ``clockevents_tick_resume()``,
  ``clockevents_program_event()``, ``__clockevents_try_unbind()``,
  ``__clockevents_unbind()``, ``clockevents_unbind()``,
  ``__clockevents_update_freq()``, ``clockevents_update_freq()``,
  ``clockevents_handle_noop()``, ``__clockevents_exchange_device()``,
  ``clockevents_exchange_device()``, ``clockevents_suspend()``,
  ``clockevents_resume()``, and ``tick_offline_cpu()``. The module owns
  latch conversion, callback validation, state commit, scale repair,
  shutdown and resume ordering, expiry programming, retry bounds,
  registration and replacement, unbind decisions, frequency update,
  exchange, suspend and resume traversal, and CPU offline cleanup.

  C retains clock-event device, conversion field, expiry field, callback,
  list, cpumask, and unbind layouts, raw locks, list and field access,
  callbacks, CPU and cpumask operations, module references, time
  conversions, diagnostics, and complete fallback bodies. This package adds
  78 narrow helpers under ``include/linux/clockevent-state-rust.h``. It also
  adds six global C KUnit controls, three shared policy controls, and seven
  Rust KUnit observers outside the production helper count. Native, KASAN
  Native, KCSAN, and PREEMPT_RT define the shared policy controls in Rust;
  Fallback and C-only KUnit configurations define them in C. Native,
  KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define all
  nineteen entries. Their C objects define none of the entries and exactly
  78 helpers. Fallback, non-direct KASAN, and C-only retain all nineteen
  complete C implementations and zero package helpers. Four entries preserve
  their GPL export class and fifteen entries remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 72
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 28 applicable cases
  across SMP1 and SMP4. Native SMP4 passed 150 adjacent cases across twenty
  completion, wait, workqueue, RCU, stop-machine, per-CPU rwsem, IRQ,
  clock-event, and tick-broadcast suites. Six external probe builds resolved
  all four GPL entries on Native, Fallback, and Production and rejected all
  fifteen internal entries in modpost. Production, Fallback, C-only, and
  KASAN final startup checks passed eight starts at SMP1 and SMP4 with only
  the expected missing-root panic. Native, Fallback, C-only, KASAN, KASAN
  Native, KCSAN, PREEMPT_RT, and Production passed final ``W=1``
  package-object builds. Package objects passed strict
  2048-byte KASAN builds. Final KASAN images used a 4096-byte threshold for
  two existing unrelated stack-frame limits.

  Risk: A conversion defect can overflow the shift, repair the wrong scale,
  or clamp an invalid delta. A state defect can accept an unsupported
  callback or commit a rejected transition. A programming defect can corrupt
  an expiry, skip an hrtimer or coupled callback, lose a forced retry, or
  return success before the callback accepts the request. A registration or
  replacement defect can publish with the wrong mask, leak or release the
  wrong module reference, invoke tick core early, or remove the wrong device.
  An unbind or exchange defect can drop the raw lock, replace an attached
  device, store a result after unlock, or release an old reference early. A
  suspend, resume, or offline defect can visit detached devices, reverse a
  traversal, remove a broadcast device, or skip the retained warning. The
  exit condition is nineteen direct Rust definitions, no Native or
  Production C definitions, 78 documented helpers, four GPL exports,
  fifteen internal entries, complete fallbacks, and clean focused,
  adjacent, diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native timekeeping write state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-timekeeping-write-state`.

  Rust directly defines ``do_settimeofday64()``,
  ``__timekeeping_inject_offset()``, ``timekeeping_inject_offset()``,
  ``timekeeping_warp_clock()``, ``__timekeeping_set_tai_offset()``,
  ``tk_set_xtime()``, ``tk_xtime_add()``, ``tk_set_wall_to_mono()``,
  ``tk_update_sleep_time()``, ``timekeeping_forward_now()``,
  ``timekeeping_restore_shadow()``,
  ``timekeeping_update_from_shadow()``,
  ``__timekeeping_inject_sleeptime()``, and
  ``timekeeping_inject_sleeptime64()``. The module owns validation, time
  progress, shadow mutation and restoration, derived offset consistency,
  seqcount publication order, failure rollback, sleep accounting, and outer
  timer notification order.

  C retains timekeeper, shadow, read-base, auxiliary, and shared ``tk_data``
  layouts, raw locks, sequence operations, clocksource and scalar
  conversions, NTP, VDSO, pvclock, fast-counter and auxiliary callbacks,
  timer and audit notifications, randomness, diagnostics, timezone state,
  suspend state, and complete fallback bodies. This package adds 32 narrow
  helpers under ``include/linux/timekeeping-write-state-rust.h``. It also
  adds three global C KUnit controls and sixteen Rust KUnit observers outside
  the production helper count. The package requires ``PM_SLEEP`` and
  ``RTC_HCTOSYS`` to preserve the original conditional RTC sleep wrapper.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all fourteen entries. Their C objects define none of the entries and
  exactly 32 helpers. Fallback, non-direct KASAN, and C-only retain all
  fourteen complete C implementations and zero package helpers. One entry
  preserves its ordinary export class and thirteen entries remain internal.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 82
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed eight applicable cases
  across SMP1 and SMP4. Native SMP4 passed 168 adjacent cases across
  twenty-two completion, wait, workqueue, RCU, stop-machine, per-CPU rwsem,
  IRQ, clock-event, timekeeping-read, timekeeping-write, and tick-broadcast
  suites. External proprietary probes resolved the ordinary entry on Native,
  Fallback, and Production and rejected all thirteen internal entries in
  modpost. Production, Fallback, C-only, and KASAN final startup checks
  passed eight starts at SMP1 and SMP4 with only the expected missing-root
  panic. Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
  and Production passed final ``W=1`` package-object builds. Package objects
  passed strict 2048-byte KASAN builds. Final KASAN images used a 4096-byte
  threshold for two existing unrelated stack-frame limits.

  Risk: A validation defect can accept an invalid wall time, regress
  monotonic time, or accept a negative auxiliary time. A lock or sequence
  defect can expose a torn live layout. An offset defect can desynchronize
  real, TAI, coarse, or boot projections. A progression defect can exceed
  clocksource bounds or break normalization. A publication or rollback defect
  can invoke callbacks in the wrong order, notify timers before unlock,
  retain a rejected shadow change, or leave an odd sequence. A sleep defect
  can accept a non-strict interval or omit a wall and boot notification. The
  exit condition is fourteen direct Rust definitions, no Native or Production
  C definitions, 32 documented helpers, one ordinary export, thirteen
  internal entries, the preserved sleep and RTC configuration gate, complete
  fallbacks, and clean focused, adjacent, diagnostic, object, symbol, ABI,
  disassembly, documentation, and production-boot evidence.

Native POSIX timer clock state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-posix-timer-clock-state`.

  Rust directly defines ``clockid_to_kclock()``,
  ``common_timer_create()``, ``posix_timer_fn()``,
  ``posix_timer_queue_signal()``, ``__posixtimer_deliver_signal()``,
  ``posixtimer_deliver_signal()``, ``common_hrtimer_rearm()``,
  ``common_hrtimer_remaining()``, ``common_hrtimer_forward()``,
  ``common_timer_get()``, ``common_hrtimer_arm()``,
  ``common_hrtimer_try_to_cancel()``,
  ``common_timer_wait_running()``, ``timer_wait_running()``,
  ``posix_timer_set_common()``, ``common_timer_set()``, and
  ``common_timer_del()``. The module owns clock selection, shared timer
  creation, expiry dispatch, relative realtime migration, cancellation retry,
  remaining and periodic-forward calculation, overrun accounting, signal
  queue publication, delivery sequence checks, periodic rearming, rollback,
  and final timer transitions.

  C retains immutable clock tables, timer, hrtimer, signal, and scalar
  layouts, timer and sighand locks, hrtimer setup and cancellation, signal
  queue and diagnostic callbacks, and complete fallback bodies. This package
  adds 34 narrow helpers under
  ``include/linux/posix-timer-clock-state-rust.h``. It also adds twelve global
  C KUnit controls and nine Rust KUnit observers outside the production
  helper count. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
  objects
  define all seventeen entries. Their C objects define none of the entries
  and exactly 34 helpers. Fallback, non-direct KASAN, and C-only retain all
  seventeen complete C implementations and zero package helpers. All
  seventeen entries remain internal without module exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 88
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed sixteen applicable
  cases across SMP1 and SMP4. Final adjacent, startup, object, external-module
  ABI, and disassembly evidence is recorded in the package document.

  Risk: A clock-selection defect can confuse dynamic and CPU clocks or accept
  an out-of-range table index. A migration or cancellation defect can keep
  the wrong callback or retry result. A delivery defect can send an invalid
  timer, reuse a signal sequence, publish stale overruns, or skip periodic
  rearming. A lock defect can violate timer and sighand lock order or release
  a timer reference early. A set defect can lose the old specification, skip
  time-namespace conversion, or retain a failed replacement. The exit
  condition is seventeen direct unexported Rust definitions, no Native or
  Production C definitions, 34 documented helpers, complete fallbacks, and
  clean focused, adjacent, diagnostic, object, symbol, ABI, disassembly,
  documentation, and production-boot evidence.

Native scheduler PELT state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-pelt-state`.

  Rust directly defines ``__update_load_avg_blocked_se()``,
  ``__update_load_avg_se()``, ``__update_load_avg_cfs_rq()``,
  ``update_rt_rq_load_avg()``, ``update_dl_rq_load_avg()``,
  ``update_irq_load_avg()``, ``update_other_load_avgs()``,
  ``init_entity_runnable_average()``, and
  ``post_init_entity_util_avg()``. The module owns PELT decay, coefficient
  application, timestamp handling, period accumulation, load, runnable, and
  utilization sums and averages, RT and deadline class updates, IRQ update
  sequencing, aggregate propagation order, entity initialization,
  utilization extrapolation, failure rollback, and completion ordering.

  C retains scheduler layouts, weight and runtime conversions, scheduler
  feature queries, runqueue clocks, architecture frequency and capacity
  scaling, trace callbacks, runqueue-lock assertions, diagnostics, and
  complete fallback bodies. This package adds 32 narrow helpers under
  ``include/linux/sched-pelt-state-rust.h``. A separate conditional helper in
  ``include/linux/sched-pelt-hw-rust.h`` supports
  ``update_hw_load_avg()`` only with ``CONFIG_SCHED_HW_PRESSURE`` and stays
  outside the validated nine-entry gate record. The package also adds one
  global C KUnit control and ten Rust KUnit observers outside the production
  helper count. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust
  objects define all nine active entries. Their C objects define none of the
  entries and exactly 32 helpers. Fallback, non-direct KASAN, and C-only
  retain all nine complete C implementations and zero package helpers. All
  nine entries remain internal without module exports.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 88
  focused cases across SMP1 and SMP4 with no diagnostic report. Temporary
  KUnit configurations for Fallback and C-only passed 12 applicable cases
  across SMP1 and SMP4. Final adjacent, startup, strict frame-limit, object,
  external-module ABI, and disassembly evidence is recorded in the package
  document.

  Risk: A decay or period defect can apply the wrong coefficient, drop
  residual time, mix load and runnable weights, or advance a rejected
  timestamp. A division defect can select the wrong divider or weight
  runnable and utilization sums. A class defect can read the wrong identity,
  current relation, or clock. An aggregate defect can commit a class before
  a later plan fails. An initialization defect can preserve old group state
  or skip scaled task load. A post-initialization defect can exceed capacity
  or publish only one paired average. The exit condition is nine direct
  unexported Rust definitions, no Native or Production C definitions, 32
  documented active helpers, an isolated conditional hardware-pressure path,
  complete fallbacks, and clean focused, adjacent, diagnostic, object,
  symbol, ABI, disassembly, documentation, and production-boot evidence.

Native scheduler idle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-idle-state`.

  Rust directly defines ``sched_idle_set_state()``,
  ``cpu_idle_poll_ctrl()``, ``call_cpuidle_s2idle()``,
  ``call_cpuidle()``, ``idle_call_stop_or_retain_tick()``,
  ``cpuidle_idle_call()``, ``do_idle()``, ``cpu_in_idle()``,
  ``idle_inject_timer_fn()``, ``play_idle_precise()``,
  ``cpu_startup_entry()``, ``select_task_rq_idle()``, ``balance_idle()``,
  ``wakeup_preempt_idle()``, ``put_prev_task_idle()``,
  ``set_next_task_idle()``, ``pick_task_idle()``,
  ``dequeue_task_idle()``, ``task_tick_idle()``,
  ``switching_to_idle()``, ``prio_changed_idle()``, and
  ``update_curr_idle()``. The module owns cpuidle decision order, polling
  control, tick and entry sequencing, CPU startup, idle-injection lifetime,
  idle execution accounting, scheduler-class callback order, failure
  rollback, and completion order.

  C retains physical ``__cpuidle`` polling and default entry, the scheduler
  class table, cpuidle and governor operations, tick and NOHZ transitions,
  task, runqueue, entity, cpuidle, and timer layouts, locks, scheduler
  statistics, SCX, deadline servers, reschedule, scheduler completion,
  CPU-hotplug, RCU, SMP, ordering, architecture, livepatch, and diagnostic
  callbacks, and complete fallback bodies. This package adds 68 narrow
  helpers under ``include/linux/sched-idle-state-rust.h``. It adds eleven
  Rust KUnit observers outside the production helper count and preserves the
  existing GPL export directive for ``play_idle_precise()``. Native,
  KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define all 22
  entries. Their C objects define none of the entries and exactly 68
  helpers. Fallback, non-direct KASAN, and C-only retain all 22 complete C
  implementations and zero package helpers. The 21 internal entries remain
  unexported, and ``play_idle_precise()`` retains its GPL class.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 88
  focused cases across SMP1 and SMP4 without a diagnostic report. Temporary
  Fallback and C-only configurations passed 12 applicable cases, and a
  KASAN non-direct fallback configuration passed six additional cases.
  The final adjacent scheduler matrix passed 216 cases across 20 suites.
  All eight final configuration classes passed SMP1 and SMP4 startup checks
  without KUnit auto-run. KASAN and KASAN Native passed strict 2048-byte
  package frame limits, eight final builds passed with zero warnings, and the
  object, export, KUnit isolation, external-module ABI, disassembly, and
  seven negative gate records are recorded in the package document.

  Risk: A cpuidle defect can read incomplete early-boot state, skip a pending
  reschedule, invert tick policy, or misorder suspend-to-idle and
  forced-latency fallbacks. An idle-entry defect can leave polling or IRQs
  inconsistent, omit an architecture or RCU callback, lose tick state, or
  skip post-schedule livepatch work. A timer or bounded-idle defect can
  publish completion before rescheduling, accept invalid caller state, clear
  unrelated flags, or reenable preemption before folding pending work. A
  scheduler-class defect can duplicate SCX entry, account a nonpositive
  interval, or skip deadline-server work. The exit condition is 22 direct
  Rust definitions, 21 unexported entries, one preserved GPL entry, no
  Native or Production C definitions, 68 documented helpers, complete
  fallbacks, and clean focused, adjacent, diagnostic, object, symbol, ABI,
  disassembly, documentation, and production-boot evidence.

Native scheduler deadline bandwidth state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-dl-bandwidth-state`.

  Rust directly defines ``dl_bw_visited()``, ``init_dl_bw()``,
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
  ``update_curr_dl_se()``, and ``update_curr_dl()``. The module owns
  root-domain validation and publication, admission and deactivation,
  cpuset shrink checks, CBS replenishment, revised wakeup, deferred-server
  state, constrained throttling, contention transitions, deadline-tree
  ordering, execution accounting, throttle recovery, failure rollback, and
  completion order.

  C retains shared scheduler, task, runqueue, root-domain, deadline-entity,
  and deadline-runqueue layouts, raw locks and scheduler RCU, bandwidth
  arithmetic, deadline and pushable trees, hrtimers and task references,
  runqueue clocks, statistics, tracepoints, CPU capacity and scaling, task
  queries, architecture hooks, RT accounting, diagnostics, and complete
  fallback bodies. This package adds 95 narrow helpers under
  ``include/linux/sched-dl-bandwidth-state-rust.h``. It adds 13 Rust KUnit
  observers outside the production helper count. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all 29 entries. Their C
  objects define none of the entries and exactly 95 helpers. Fallback,
  non-direct KASAN, and C-only retain all 29 complete C implementations and
  zero package helpers. All 29 entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 88
  focused cases across SMP1 and SMP4 without a diagnostic report. Temporary
  Fallback and C-only configurations passed 12 applicable cases, and a
  KASAN non-direct fallback configuration passed six additional cases.
  The final adjacent scheduler matrix passed 216 cases across 20 suites.
  All eight final configuration classes passed SMP1 and SMP4 startup checks
  without KUnit auto-run. KASAN and KASAN Native passed strict 2048-byte
  package frame limits, eight final builds passed with zero warnings, and the
  object, export, KUnit isolation, external-module ABI, disassembly, and
  seven negative gate checks passed.

  Risk: A bandwidth defect can publish a limit before validation, skip a root
  domain sharing a cookie, use the wrong capacity or CPU count, or return
  success after an overflow. An admission defect can allocate before rollback,
  fail to free on deactivation, or accept a last-CPU deactivation. A
  replenishment defect can reset an armed reservation, advance a constrained
  deadline incorrectly, zero runtime after a yield, or start a timer in the
  past. An enqueue or contention defect can place a throttled entity on the
  tree, restore bandwidth twice, start the inactive timer without a task
  reference, or retain bandwidth after task exit. An accounting defect can
  scale a server, throttle a special entity, skip overrun reporting, remove
  the wrong tree entry, or omit rescheduling. The exit condition is 29 direct
  unexported Rust definitions, no Native or Production C definitions, 95
  documented active helpers, complete fallbacks, and clean focused, adjacent,
  diagnostic, object, symbol, ABI, disassembly, documentation, and
  production-boot evidence.

Native scheduler NUMA balancing state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-numa-balance-state`.

  Rust directly defines ``account_numa_enqueue()``,
  ``account_numa_dequeue()``, ``task_numa_group_id()``,
  ``should_numa_migrate_memory()``, ``task_numa_migrate()``,
  ``numa_migrate_preferred()``, ``task_numa_placement()``,
  ``task_numa_free()``, ``task_numa_fault()``, ``task_numa_work()``,
  ``init_numa_balancing()``, ``task_tick_numa()``, and
  ``update_scan_period()``. It also directly defines the adjacent unexported
  policy entries ``rust_sched_numa_task_weight()`` and
  ``rust_sched_numa_group_weight()``. The module owns fault admission and
  accounting, NUMA-group lifetime, placement, preferred-node migration,
  memory-promotion decisions, scan-period adaptation, periodic VMA scanning,
  task lifecycle, failure rollback, and completion order.

  C retains shared task, address-space, VMA, runqueue, scheduler-domain,
  NUMA-group, statistics, environment, and callback layouts. C also retains
  clocks, topology, node, folio, CPU-prefix, and memory-tier queries, raw
  locks and scheduler RCU, references, allocation, task references, scheduler
  statistics, CPU migration, page-table protection, VMA iteration,
  diagnostics, tracepoints, and complete fallback bodies. This package adds
  155 narrow helpers under
  ``include/linux/sched-numa-balance-state-rust.h``. Native, KASAN Native,
  KCSAN, and Production Rust objects define all 13 NUMA entries. Their C
  objects define none of the entries and exactly 155 helpers. PREEMPT_RT
  disables NUMA balancing, so Rust directly defines all 13 no-NUMA
  implementations while C defines no package helpers. Fallback, non-direct
  KASAN, and C-only retain all 13 complete C implementations and zero
  package helpers. All 13 entries and both adjacent policy entries remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 72
  focused cases across SMP1 and SMP4 without a diagnostic report. Temporary
  Fallback and C-only configurations passed 12 applicable cases, and a
  KASAN non-direct fallback configuration passed six additional cases.
  Native also passed six consecutive SMP4 repair starts with 66 cases.
  The final adjacent matrix covered all 22 scheduler suites and passed 238
  cases. All eight final configuration classes passed SMP1 and SMP4 startup
  checks without KUnit auto-run. KASAN and KASAN Native passed strict
  2048-byte package frame limits. Eight final builds, Native and Production
  Clippy, complete Rustdoc, object and export audits, KUnit isolation,
  external-module ABI, disassembly, and seven negative gate checks passed.

  Risk: A fault defect can double-count a buffer, publish group state too
  early, or use stale active-node state. A placement or migration defect can
  invert group lock order, choose an unrunnable CPU, drop a task reference, or
  retain a migration reservation. A promotion defect can admit a node without
  memory, bypass a threshold, ignore tiering, or exchange the wrong CPU
  prefix. A scan defect can lose forced retry, misorder sequence publication,
  leak VMA state, or omit runtime timestamp adjustment. A lifecycle defect can
  derive an incorrect inherited period, queue duplicate work, leak fault
  storage, or leave a freed task in a group.

Native scheduler pressure stall information state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-psi-state`.

  Rust directly defines ``psi_init()``, ``psi_task_change()``,
  ``psi_task_switch()``, ``psi_account_irqtime()``,
  ``psi_memstall_enter()``, ``psi_memstall_leave()``,
  ``psi_cgroup_alloc()``, ``psi_cgroup_free()``, ``cgroup_move_task()``,
  ``psi_cgroup_restart()``, ``psi_show()``,
  ``psi_trigger_create_rtpoll_worker()``, ``psi_trigger_create()``,
  ``psi_trigger_destroy()``, and ``psi_trigger_poll()``. The module owns PSI
  task classification, per-CPU sampling, weighted aggregation,
  running-average arithmetic, trigger admission, windows, rate limiting,
  trigger and RT worker lifetime, failure rollback, and completion order.

  C retains shared PSI, scheduler, cgroup, task, work, timer, wait, trigger,
  and window layouts plus explicit numeric projections. C also retains
  per-CPU seqcounts, PSI and runqueue locks, clock and CPU queries, task and
  cgroup queries, allocation, delayed work, timers, kthreads, waitqueues,
  RCU, user parsing, formatting, diagnostics, and complete fallback bodies.
  This package adds 174 narrow helpers under
  ``include/linux/sched-psi-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all 15 PSI entries. Their C
  objects define none of the entries and exactly 174 helpers. Fallback,
  non-direct KASAN, and C-only retain all 15 complete C implementations and
  zero package helpers. C-only has no Rust object. ``psi_memstall_enter()``
  and ``psi_memstall_leave()`` preserve GPL module exports through retained
  C export directives. The other 13 entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 96
  focused cases across eight SMP1 and SMP4 starts without a diagnostic
  report. Temporary Fallback and C-only configurations passed 16 applicable
  cases across four starts, and non-direct KASAN fallback passed eight
  additional cases across two starts. Native also passed six consecutive
  SMP4 stress starts with 72 cases. The temporary adjacent Native matrix
  covered all 23 scheduler suites and passed 250 cases with PSI enabled. All
  eight final configuration classes passed SMP1 and SMP4 startup checks
  without KUnit auto-run. KASAN and KASAN Native passed strict 2048-byte
  package frame limits. Eight final builds, object and export audits, KUnit
  isolation, six external-module probes, disassembly, and seven negative
  gate checks passed.

  Risk: A task-state defect can use the wrong on-CPU mask, double count a
  shared group, publish a switch half way, or omit a parent. A sampling
  defect can read an incoherent CPU snapshot, choose the wrong aggregation
  weight, or avoid rescheduling an active group. An average defect can lose
  missed decays, clamp the wrong integer width, or publish the next update
  early. A trigger defect can admit an invalid window, fire inside the rate
  limit, forget an event wait, leak a worker, or free a trigger before RCU
  readers finish. A cgroup defect can publish a group before initialization,
  move a task without removing its old accounting, or free per-CPU storage
  while teardown still uses it.

Native scheduler stop-task state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-sched-stop-state`.

  Rust directly defines ``sched_set_stop_task()``, ``sched_stop_runnable()``,
  ``select_task_rq_stop()``, ``balance_stop()``,
  ``wakeup_preempt_stop()``, ``set_next_task_stop()``,
  ``put_prev_task_stop()``, ``pick_task_stop()``, ``enqueue_task_stop()``,
  ``dequeue_task_stop()``, ``task_tick_stop()``, ``switching_to_stop()``,
  ``prio_changed_stop()``, ``update_curr_stop()``, and
  ``yield_task_stop()``. The module owns installation and replacement order,
  runnable classification, task selection, pickup, runqueue accounting,
  execution state, fatal invariants, failure rollback, and completion order.

  C retains shared scheduler, task, runqueue, and class layouts, policy
  admission, persistent lockdep classification, the stop class table, common
  affinity policy, clocks, accounting primitives, fatal diagnostics, and
  complete fallback bodies. This package adds 16 narrow helpers under
  ``include/linux/sched-stop-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all 15 entries. Their C
  objects define none of the entries and exactly 16 helpers. Fallback,
  non-direct KASAN, and C-only retain all 15 complete C implementations and
  zero package helpers. C-only has no Rust object. All 15 entries remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 96
  focused cases across eight SMP1 and SMP4 starts without a diagnostic
  report. Temporary Fallback and C-only configurations passed 16 applicable
  cases across four starts, and non-direct KASAN fallback passed eight
  additional cases across two starts. Native also passed six consecutive
  SMP4 stress starts with 72 cases. The temporary adjacent Native matrix
  covered all 24 scheduler suites. All eight final configuration classes
  passed SMP1 and SMP4 startup checks without KUnit auto-run. KASAN and
  KASAN Native passed strict 2048-byte package frame limits. Eight final
  builds, Native and Production Clippy, complete Rustdoc, object and export
  audits, KUnit isolation, external-module probes, disassembly, and seven
  negative gate checks passed.

  Risk: An installation defect can use the old pointer too late, skip the
  persistent lockdep class, publish before the candidate class is ready, or
  retarget the old task too early. A runnable or pickup defect can report a
  missing task as runnable, skip the queued check, or return a different stop
  pointer. An accounting defect can use the wrong count or direction, lose
  execution-start time, or complete after a rollback. A callback defect can
  dereference an unused argument, suppress a fatal invariant, accept a
  changed priority, or complete after an injected failure.

Native kernel-thread lifecycle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-kthread-lifecycle-state`.

  Rust directly defines ``__kthread_create_on_node()``,
  ``create_kthread()``, ``kthread()``, ``set_kthread_struct()``,
  ``free_kthread_struct()``, ``kthread_create_on_cpu()``,
  ``kthread_set_per_cpu()``, ``kthread_is_per_cpu()``, ``kthread_park()``,
  ``kthread_unpark()``, ``kthread_stop()``, ``kthread_stop_put()``,
  ``kthread_parkme()``, ``kthread_should_stop()``, ``kthread_should_park()``,
  ``kthread_should_stop_or_park()``, ``kthread_freezable_should_stop()``,
  and ``kthread_do_exit()``. The module owns creation publication, interrupted
  cleanup, worker startup, schedule handoff, parking, stopping, task-reference
  lifetime, predicates, freezer ordering, exit result publication, and
  affinity release.

  C retains shared request, kthread, task, completion, affinity, and flag
  layouts. C also retains allocation, request and affinity locks, atomic flag
  operations, scheduler and task primitives, completion primitives, task
  references, the freezer, tracepoints, diagnostics, the kthreadd loop,
  public variadic formatting, and complete fallback bodies. This package adds
  55 narrow helpers under ``include/linux/kthread-lifecycle-state-rust.h``.
  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 18 entries. Their C objects define none of the entries and exactly 55
  helpers. Fallback, non-direct KASAN, and C-only retain all 18 complete C
  implementations and zero package helpers. C-only has no Rust object. Four
  entries keep ordinary exports, five keep GPL exports, and nine remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT passed 96 focused cases
  across eight SMP1 and SMP4 starts without a diagnostic report. Six
  consecutive Native SMP4 stress starts passed 72 cases. Temporary Fallback,
  C-only, and non-direct KASAN configurations passed 24 applicable cases
  across six starts. The adjacent Native matrix passed all 39 selected
  suites and 374 cases. All 16 final startup checks reached only the expected
  missing-root panic. KASAN and KASAN Native passed strict package frame
  checks, and all five rebuilt objects matched the final image objects.
  Eight final builds, Native focused and complete Production Clippy, full
  Rustdoc, object and export audits, KUnit isolation, external-module probes,
  disassembly, and seven negative gate checks passed. Evidence is recorded in
  :doc:`native-wave7-kthread-lifecycle-state`.

  Risk: A creation defect can leak a formatted name, publish a request early,
  select the wrong completion owner, or publish an invalid result. A startup
  defect can restore scheduling state early, publish ``started`` before
  schedule handoff, ignore stop, or apply default affinity after an explicit
  binding. A parking or stop defect can wake before flag publication, lose
  per-CPU rebinding, release a task reference early, or read a result before
  completion. An exit defect can unlink affinity without its lock or leak the
  preferred mask.

Native PID namespace lifecycle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-pid-namespace-state`.

  Rust directly defines ``create_pid_namespace()``,
  ``delayed_free_pidns()``, ``destroy_pid_namespace()``,
  ``destroy_pid_namespace_work()``, ``copy_pid_ns()``, ``put_pid_ns()``,
  ``zap_pid_ns_processes()``, ``reboot_pid_ns()``, ``pidns_get()``,
  ``pidns_for_children_get()``, ``pidns_put()``, ``pidns_is_ancestor()``,
  ``pidns_install()``, ``pidns_get_parent()``, and ``pidns_owner()``.
  The module owns argument validation, creation and rollback order,
  namespace-reference and parent-chain release, deferred destruction, process
  reaping and wakeup, local reboot selection, visibility, installation
  replacement order, parent selection, and completion order.

  C retains shared namespace, namespace-proxy, user-namespace, ucount, IDR,
  RCU, workqueue, task, signal, and proc-namespace layouts. C also retains
  allocation and caches, IDR and namespace-tree primitives, sysctl
  registration and teardown, references, ucount operations, RCU and work
  scheduling, locks, task and signal operations, process reaping, accounting,
  diagnostics, and complete fallback bodies. This package adds 49 narrow
  helpers under ``include/linux/pid-namespace-state-rust.h``. Native, KASAN
  Native, KCSAN, PREEMPT_RT, and Production Rust objects define all 15 entries.
  Their C objects define none of the entries and exactly 49 helpers.
  Fallback, non-direct KASAN, and C-only retain all 15 complete C
  implementations and zero package helpers. C-only has no Rust object.
  ``put_pid_ns`` keeps its GPL export and the other 14 entries remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 96
  focused cases across eight SMP1 and SMP4 starts without a diagnostic report.
  Six consecutive Native SMP4 stress starts passed 72 cases. Temporary
  Fallback, C-only, and non-direct KASAN configurations passed 24 applicable
  cases across six starts. Ten adjacent Native category starts selected 25
  unique related suites and 137 unique cases; all passed. All 16 final startup
  checks reached only the expected missing-root panic. KASAN fallback and
  KASAN Native passed strict package frame checks, and all seven fallback
  objects plus all eight Native objects matched the final image objects byte
  for byte. Eight final builds, object and export audits, KUnit isolation,
  external-module probes in three classes, disassembly, full static checks,
  and seven negative gate checks passed. Evidence is recorded in
  :doc:`native-wave7-pid-namespace-state`.

  Risk: A creation defect can publish a namespace before its cache, common
  header, sysctls, references, or deferred work are ready, skip the PID limit,
  leak a ucount, parent reference, or user-namespace reference, or roll back
  in the wrong order. A destruction defect can free a namespace before one
  RCU grace period or stop the parent chain at the wrong reference count. A
  reaping defect can miss a zombie, wake before the final PID releases, or
  preserve the wrong exit code. A visibility or installation defect can
  return an unreferenced namespace, select an invisible parent, skip a
  capability check, permit escape from the active namespace, or replace the
  proxy reference in the wrong order.

Native signal control state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-signal-control-state`.

  Rust directly defines ``task_set_jobctl_pending()``,
  ``task_clear_jobctl_trapping()``, ``task_clear_jobctl_pending()``,
  ``task_participate_group_stop()``, ``task_join_group_stop()``,
  ``flush_signals()``, ``ignore_signals()``,
  ``flush_signal_handlers()``, ``kernel_sigaction()``,
  ``do_sigaction()``, ``__set_task_blocked()``,
  ``set_current_blocked()``, ``__set_current_blocked()``,
  ``sigprocmask()``, ``check_ptrace_options()``,
  ``ptrace_setoptions()``, ``ptrace_getsiginfo()``, and
  ``ptrace_setsiginfo()``. The module owns action validation and publication,
  blocked-mask selection, retarget and recalculation order, pending-signal
  cleanup, job-control transitions, group-stop accounting, handler reset, and
  ptrace option and saved-siginfo state.

  C retains shared task, signal, action, mask, pending, siginfo, and ptrace
  layouts. C also retains signal-handler locks, queue cleanup, signal-set and
  handler operations, signal classification, thread traversal, task and fatal
  signal checks, architecture signal ABI, capability and seccomp queries,
  siginfo copy, and complete fallback bodies. This package adds 31 narrow
  helpers under ``include/linux/signal-control-state-rust.h``. Native, KASAN
  Native, KCSAN, PREEMPT_RT, and Production Rust objects define all 18
  entries. Their C objects define none of the entries and exactly 31 helpers.
  Fallback, non-direct KASAN, and C-only retain all 18 complete C
  implementations and zero package helpers. C-only has no Rust object.
  ``flush_signals``, ``kernel_sigaction``, and ``sigprocmask`` keep ordinary
  exports and the other 15 entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 80
  focused cases across eight SMP1 and SMP4 starts without a diagnostic report.
  Six consecutive Native SMP4 stress starts passed 60 cases. Temporary
  Fallback, C-only, and non-direct KASAN configurations passed 36 applicable
  cases across six starts. Twenty-seven adjacent Native starts covered all 39
  enabled suites and 183 unique cases; all passed. All 16 final startup checks
  reached only the expected missing-root panic. KASAN fallback and KASAN Native
  passed strict package frame checks, and all four fallback objects plus all
  five Native objects matched the final image objects byte for byte. Eight final
  builds, object and export audits, KUnit isolation, external-module probes in
  three classes, disassembly, full static checks, and seven negative gate checks
  passed. Evidence is recorded in
  :doc:`native-wave7-signal-control-state`.

  Risk: An action defect can expose unsupported flags, accept an immutable
  handler change, publish before the compatibility callback, remove a signal
  from the wrong queue, skip a thread, or restore the old mask after
  publication. A blocked-mask defect can omit a newly blocked signal retarget,
  use the wrong previous mask, publish before retargeting, or publish an
  unmaskable signal. A job-control defect can accept an invalid mask, change an
  exiting task, retain a stale stop signal, lose consume state, emit an early
  completion notification, clear trapping too early, or miss a wakeup. A
  ptrace defect can accept an unknown option, skip a capability or seccomp
  condition, combine old and new option bits, read after a failed child lock,
  or return after changing child state.

Native cgroup task migration state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-cgroup-task-migration-state`.

  Rust directly defines ``cgroup_migrate_add_task()``,
  ``cgroup_taskset_first()``, ``cgroup_taskset_next()``,
  ``cgroup_migrate_execute()``, ``cgroup_migrate_vet_dst()``,
  ``cgroup_migrate_finish()``, ``cgroup_migrate_add_src()``,
  ``cgroup_migrate_prepare_dst()``, ``cgroup_migrate()``,
  ``cgroup_attach_task()``, ``cgroup_procs_write_start()``, and
  ``cgroup_procs_write_finish()``. The module owns destination admission,
  source and destination css_set preparation, taskset iteration, controller
  and notifier ordering, atomic commit, cancellation, rollback, cleanup,
  top-level attachment, RCU task lookup, migration eligibility, attach-lock
  selection, and completion order.

  C retains cgroup, task, css_set, migration-context, taskset, subsystem,
  notifier, and cgroup-root layouts. C also retains list mechanics, css_set
  lookup and references, locks, callback storage, task references, RCU,
  freezer operations, tracepoints, low-level primitives, and complete fallback
  bodies. This package adds 50 narrow helpers under
  ``include/linux/cgroup-task-migration-state-rust.h``. Native, KASAN Native,
  KCSAN, PREEMPT_RT, and Production Rust objects define all 12 entries. Their
  C objects define none of the entries and retain exactly 50 helpers.
  Fallback, non-direct KASAN, and C-only retain all 12 complete C
  implementations and zero package helpers. C-only has no Rust object. All 12
  entries remain unexported. The existing ``cgroup_attach_task_all()`` GPL
  export stays in C as a distinct cross-root composition caller.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 80
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 60
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 36 applicable cases across six starts. Fourteen
  adjacent Native SMP4 starts covered 31 unique suites and 139 unique cases.
  The live public cgroup paths test a no-op
  ``cgroup_attach_task(current, current)`` migration. Synthetic taskset, task,
  and css_set fixtures cover the selected state machine. The test suite does
  not claim a live cross-target cgroup migration. All 16 final startup checks
  reached only the expected missing-root panic. KASAN and KASAN Native passed
  strict 2048-byte package frame checks, and all six rebuilt objects matched
  their final image objects byte for byte. Eight final builds, Native focused
  and complete Production Clippy, full Rustdoc, object and export audits, KUnit
  isolation, external-module probes, disassembly, full static checks, and
  seven negative gate checks passed. Evidence is recorded in
  :doc:`native-wave7-cgroup-task-migration-state`.

  Risk: A source or destination defect can pin the wrong css_set, leak a
  reference, omit a changed subsystem, or accept an overlapping migration. A
  taskset defect can skip a task, expose a stale destination, or return
  iteration state after list mutation. A callback defect can commit before
  every controller accepts, call notifiers in the wrong order, omit
  cancellation, or retain a task on a migration list after failure. A
  top-level or proc-write defect can skip cleanup, trace before commit, read an
  unreferenced task, miss a migration restriction, choose the wrong lock, or
  release the lock or task reference early.

Native cgroup release state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-cgroup-release-state`.

  Rust directly defines ``cgroup_free_root()``, ``cgroup_destroy_root()``,
  ``offline_css()``, ``css_release()``, ``css_killed_ref_fn()``,
  ``css_killed_work_fn()``, ``kill_css_sync()``, ``kill_css_finish()``,
  ``kill_css_finish_work_fn()``, ``css_release_work_fn()``,
  ``css_free_rwork_fn()``, and ``cgroup_destroy_locked()``. The module owns
  rmdir admission, CSS offline and reference-kill state, dying and released
  publication, ancestor accounting, callback order, work publication,
  subsystem-state and cgroup free order, hierarchy-root destruction, rollback
  decisions, and completion order.

  C retains cgroup, root, subsystem, CSS, css_set, per-CPU reference, work,
  RCU work, IDR, kernfs, BPF storage, and PSI layouts. C also retains locks,
  the cross-hierarchy offline-drain loop, list and RCU mechanics, workqueue
  and IDR publication, kernfs operations, callback ABI, notifier dispatch,
  tracepoints, allocator operations, low-level primitives, and complete
  fallback bodies. This package adds 75 narrow helpers under
  ``include/linux/cgroup-release-state-rust.h``. Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production Rust objects define all 12 entries. Their C
  objects define none of the entries and retain exactly 75 helpers.
  Fallback, non-direct KASAN, and C-only retain all 12 complete C
  implementations and zero package helpers. C-only has no Rust migration
  object. All 12 entries remain unexported. The existing
  ``cgroup_attach_task_all()`` GPL export stays in C as a distinct cross-root
  composition caller. ``cgroup_rmdir()`` remains the kernfs-level caller, and
  ``css_update_populated()`` remains the scheduling caller for deferred
  finish work.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 80
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 60
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 36 applicable cases across six starts. Fourteen adjacent Native SMP4
  starts covered 33 unique suites and 150 unique cases across 155 case
  instances. The shared six-case suite exercises only safe no-op paths: root
  rmdir returns ``-EBUSY``, non-online CSS offline is idempotent, dying CSS
  kill-sync is idempotent, and dead per-CPU-reference kill-finish is
  idempotent. Four-worker concurrency and repeated execution use those same
  safe paths. The native 12-entry by two-stage failure matrix proves that
  every entry or progress failure returns before invalid-argument
  dereference. The suite does not claim a live cross-hierarchy root
  destruction test or a real asynchronous CSS release and free chain. All 16
  final startup checks reached only the expected missing-root panic. KASAN
  and KASAN Native passed strict 2048-byte package frame checks, and all six
  rebuilt objects matched their final image objects byte for byte. Eight
  final builds, Native focused and complete Production Clippy, full Rustdoc,
  object and export audits, KUnit isolation, 18 external-module probes,
  disassembly, full static checks, and seven negative gate checks passed.
  Evidence is recorded in :doc:`native-wave7-cgroup-release-state`.

  Risk: A lock or accounting defect can publish ``CSS_DYING`` without
  ancestor counts, remove a descendant twice, skip a parent CSS, or accept an
  invalid rmdir. A reference or work defect can publish the wrong callback,
  drop a pin early, queue offline work twice, or free a CSS before reference
  confirmation. A release or free defect can miss rstat flushing, clear the
  wrong IDR entry, omit the released callback, leak a parent or kernfs
  reference, or free a state before its child references. A root defect can
  call notifier and rebind in the wrong order, corrupt list or count
  accounting, release the mutex early, or free the hierarchy before kernfs
  destruction.

Native CPU hotplug state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-cpu-hotplug-state`.

  Rust directly defines ``cpuhp_next_state()``,
  ``cpuhp_invoke_callback()``, ``cpuhp_invoke_ap_callback()``,
  ``cpuhp_kick_ap()``, ``cpuhp_kick_ap_work()``, ``cpuhp_thread_fun()``,
  ``cpuhp_up_callbacks()``, ``cpuhp_down_callbacks()``,
  ``cpuhp_issue_call()``, ``cpuhp_rollback_install()``, ``_cpu_up()``,
  ``_cpu_down()``, ``take_cpu_down()``, ``takedown_cpu()``,
  ``cpuhp_report_idle_dead()``, ``notify_cpu_starting()``,
  ``cpuhp_online_idle()``, and ``__cpuhp_invoke_callback_range()``. The
  module owns state increments and decrements, empty-step skipping, callback
  selection, multi-instance cursor recovery and rollback, BP and AP handoff,
  atomic interrupt handling, online and offline admission, stop-machine
  teardown order, installation rollback, dead and starting publication, and
  completion order.

  C retains per-CPU state and callback-table layouts, CPU masks, hotplug locks
  and lockdep maps, AP completions, stop-machine and sparse IRQ operations,
  architecture CPU-up, CPU-disable, idle, and die interfaces, scheduler and
  arch SMT updates, RCU, tick, and lockdep reporting, task wakeup, tracepoints,
  diagnostics, and complete fallback bodies. This package adds 60 narrow
  helpers under ``include/linux/cpu-hotplug-state-rust.h``. Native, KASAN
  Native, KCSAN, PREEMPT_RT, and Production Rust objects define all 18
  entries. Their C objects define none of the entries and retain exactly 60
  helpers. Native places 24 helpers in ``kernel/cpu.o`` and 36 in
  ``rust/helpers/helpers.o``. Fallback, non-direct KASAN, and C-only retain
  all 18 complete C implementations and zero package helpers. C-only has no
  Rust migration object. All 18 entries remain unexported. The existing
  ``add_cpu()`` and ``remove_cpu()`` GPL exports stay in C as distinct
  high-level composition callers. State registration, the smpboot thread
  descriptor, and architecture bringup retain separate composition state.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 112
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 84
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 60 applicable cases across six starts. Fourteen adjacent Native SMP4
  starts covered 73 unique suites and 497 unique cases across 497 case
  instances. The shared cases exercise fake-state progression, no-op BP
  ranges, empty issue, zero-CPU rollback, ignored online-idle state,
  non-present rejection, already-online no-op, safe down admission, four
  workers, and repetition. The native 18-entry by two-stage failure matrix
  proves that every entry or progress failure returns before invalid-argument
  dereference. The native multi-instance fixture proves one teardown rollback
  and cursor recovery. The suite does not claim to offline a QEMU CPU or
  drive live hardware teardown. All 16 final startup checks reached only the
  expected missing-root panic. KASAN and KASAN Native passed strict
  2048-byte package frame checks, and all six rebuilt objects matched their
  final image objects byte for byte. Eight final builds, Native focused and
  complete Production Clippy, full Rustdoc, object and export audits, KUnit
  isolation, 18 external-module probes, disassembly, full static checks, and
  seven negative gate checks passed. Evidence is recorded in
  :doc:`native-wave7-cpu-hotplug-state`.

  Risk: A progression defect can skip a non-empty state, invert increment and
  decrement order, cross the target, or mutate state after an early failure.
  A callback defect can choose the wrong single or multi-instance callback,
  start from a stale cursor, omit rollback, or publish the wrong tracepoint.
  An AP-handoff defect can expose stale node, cursor, mode, or result state,
  stop early, omit completion, or run an atomic callback with interrupts
  enabled. An admission defect can lock the wrong range, accept a non-present
  CPU, skip idle preparation, violate housekeeping state, or roll back in the
  wrong direction. A teardown defect can disable or park too early, mishandle
  stop-machine refusal, wait for the wrong completion, complete from an
  offline CPU, publish starting state before RCU, or continue after a
  forbidden failure.

Native superblock synchronization state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-superblock-sync-state`.

  Rust directly defines ``sync_filesystem()``, ``iterate_supers()``,
  ``iterate_supers_type()``, ``ksys_sync()``, and ``emergency_sync()``. Rust
  owns read-only admission, two-phase metadata synchronization, block-device
  ordering, callback error propagation, global and per-type traversal,
  passive-reference acquisition, shared-lock and release order, callback
  dispatch, normal global synchronization, emergency work lifecycle, rollback,
  and completion. C retains superblock, filesystem-type, list, lock,
  reference, callback, operation-table, writeback, block-device, workqueue,
  allocation, and diagnostic boundaries. This package adds 27 narrow helpers
  in the two C objects and retains complete fallback implementations.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all five entries. Their C objects define none of the entries and retain
  exactly 27 helpers. Fallback, non-direct KASAN, and C-only C objects retain
  all five complete implementations and no package helpers. C-only has no
  Rust migration object. ``sync_filesystem()`` and
  ``iterate_supers_type()`` keep ordinary exports. ``iterate_supers()``,
  ``ksys_sync()``, and ``emergency_sync()`` remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 96
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 72
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 54 common cases across six starts. Seventeen adjacent Native SMP4
  starts covered 24 unique suites and 206 case instances. The shared cases
  cover read-only and writable synchronization, callback errors, global and
  per-type traversal, normal and emergency synchronization, repetition, and
  four-worker concurrency. The native five-entry by two-stage failure matrix
  proves rollback before unsafe argument use or live side effects. All 16
  final startup checks reached only the expected missing-root panic. KASAN and
  KASAN Native passed strict 2048-byte package frame checks, and all six
  rebuilt objects matched their final image objects byte for byte. Eight final
  builds, Native focused and complete Production Clippy, full Rustdoc, object
  and export audits, KUnit isolation, 18 external-module probes, disassembly,
  full static checks, and seven negative gate checks passed. Evidence is
  recorded in :doc:`native-wave7-superblock-sync-state`.

  Risk: A single-superblock defect can reverse metadata or block-device phases,
  downgrade a callback error, or return success before the wait phase. A
  traversal defect can hold the global list lock during a callback, invoke a
  callback without the shared lock, release a passive reference early, or
  advance from a freed node. A work defect can leak or prematurely free an
  emergency work item or publish completion before ownership transfer.

Native inode cache shrink state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-inode-shrink-state`.

  Rust directly defines ``super_cache_scan()``, ``super_cache_count()``, and
  ``evict_inodes()``. Rust owns cache admission, ratios, dentry-inode-filesystem
  phase order, shared-lock scope, lockless count barriers, inode-list
  traversal, eviction filtering, rescheduling handoff, rollback, and
  completion. C retains superblock, inode, LRU, list, lock, callback,
  operation-table, cache-pruning, disposal, and fallback boundaries.
  This package adds 23 narrow helpers in the two C objects and retains
  complete fallback implementations.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all three entries. Their C objects define none of the entries and retain
  exactly 23 helpers. Fallback, non-direct KASAN, and C-only C objects retain
  all three complete implementations and no package helpers. C-only has no
  Rust migration object. ``super_cache_scan()`` and ``super_cache_count()``
  remain unexported. ``evict_inodes()`` keeps its GPL-only export.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 96
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 72
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 54 common cases across six starts. Seventeen adjacent Native SMP4
  starts covered 24 unique suites and 206 case instances. The shared cases
  cover cache counts, pressure ratios, admission, shared-lock rejection,
  phase order, filesystem-cache sharing, inode filtering, rescheduling, and
  four-worker concurrency. The native three-entry by two-stage failure matrix
  proves rollback before unsafe argument use or live side effects. KASAN and
  KASAN Native passed strict 2048-byte package frame checks, and the rebuilt
  objects matched their final-image objects byte for byte. Object, helper,
  export, KUnit-isolation, 18 external-module probes, disassembly, static
  checks, seven negative gate checks, and the 16 startup checks complete the
  verification set. Evidence is recorded in
  :doc:`native-wave7-inode-shrink-state`.

  Risk: A count defect can dereference an unborn superblock, omit the count
  barrier, include the wrong caches, or skip pressure scaling. A scan defect
  can ignore ``__GFP_FS``, scan without the shared lock, reverse cache order,
  omit the plus-one minimum, or release the lock early. An eviction defect
  can remove a referenced or in-progress inode, traverse a freed node,
  reschedule under the list lock, lose the current cursor, or leave an inode
  on the LRU.

Native fsnotify group state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-fsnotify-group-state`.

  Rust directly defines ``fsnotify_alloc_group()``,
  ``fsnotify_group_stop_queueing()``, ``fsnotify_destroy_group()``,
  ``fsnotify_get_group()``, ``fsnotify_put_group()``, and
  ``fsnotify_fasync()``. Rust owns allocation policy, initialization order,
  allocation rollback, references, final-destroy selection, shutdown
  publication, mark and user-wait ordering, notification flush, overflow
  dispatch, asynchronous result conversion, rollback, and completion.
  C retains group, operation, event, file, lock, list, waitqueue, reference,
  memory-control, asynchronous, and fallback boundaries. This package adds
  23 narrow helpers in ``fs/notify/group.o`` and retains complete fallback
  implementations.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all six entries. Their C objects define none of the entries and retain
  exactly 23 helpers. Fallback, non-direct KASAN, and C-only C objects retain
  all six complete implementations and no package helpers. C-only has no
  Rust migration object. ``fsnotify_alloc_group()`` and
  ``fsnotify_put_group()`` keep their existing GPL-only exports through C
  metadata. The other four entries remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep passed 80
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts passed 60
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations
  passed 42 common cases across six starts. Nineteen adjacent Native SMP4
  starts covered 19 unique suites and 171 case instances. The shared cases
  cover allocation and initialization, references, queue shutdown, destruction
  order and waits, overflow release, asynchronous setup, and four-worker
  concurrency. The native six-entry by two-stage failure matrix proves
  rollback before unsafe argument use or live side effects. KASAN and KASAN
  Native passed strict 2048-byte package frame checks, and the rebuilt objects
  matched their final-image objects byte for byte. All 16 final startup checks
  reached only the expected missing-root panic. Eight final builds, Native
  focused and complete Production Clippy, full Rustdoc, object, helper, export,
  KUnit-isolation, four external-module ABI probes, disassembly, full static
  checks, and seven negative gate checks passed. Evidence is recorded in
  :doc:`native-wave7-fsnotify-group-state`.

  Risk: An allocation defect can choose the wrong allocation policy, expose
  partially initialized locks or lists, return an error after allocation, or
  leak storage during rollback. A reference defect can lose a live reference,
  free an active group, or run final release before the last owner leaves. A
  shutdown defect can publish outside the notification lock or accept new
  queue work. A destruction defect can flush before users or mark workers are
  gone, release overflow through the wrong path, reverse callback and storage
  release, or drop the lifecycle reference twice. An asynchronous defect can
  resolve the wrong group, leak or duplicate its entry, or return a raw helper
  error.

Native pipe-buffer state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-pipe-buffer-state`.

  Rust directly defines ``generic_pipe_buf_try_steal()``,
  ``generic_pipe_buf_get()``, ``generic_pipe_buf_release()``,
  ``anon_pipe_buf_try_steal()``, ``anon_pipe_buf_release()``,
  ``account_pipe_buffers()``, ``too_many_pipe_buffers_soft()``,
  ``too_many_pipe_buffers_hard()``, ``pipe_is_unprivileged_user()``,
  ``alloc_pipe_info()``, ``free_pipe_info()``, ``round_pipe_size()``,
  ``pipe_resize_ring()``, ``get_pipe_info()``, ``pipe_fcntl()``,
  ``anon_pipe_read()``, ``anon_pipe_write()``, ``fifo_pipe_read()``, and
  ``fifo_pipe_write()``. Rust owns page references, steal and release,
  page-pool fill and trim, quota and capability policy, allocation rollback,
  initialization order, wrapped ring copy and publication, size control, pipe
  lookup, anonymous and FIFO I/O, merge and packet selection, wait and wake
  order, watchqueue handling, asynchronous dispatch, and final release.
  C retains pipe, buffer, user, page, file, iterator, waitqueue, mutex,
  preallocation, callback, filesystem, and watchqueue boundaries. This package
  adds 36 unconditional helpers in ``fs/pipe.c`` and one conditional helper
  with ``CONFIG_WATCH_QUEUE`` and retains complete fallback implementations.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 19 entries. Their C objects define none of the entries and retain
  exactly 36 unconditional helpers. Fallback, non-direct KASAN, and C-only C
  objects retain all 19 complete implementations and no package helpers.
  C-only has no Rust migration object. The three generic buffer entries keep
  their ordinary exports through C metadata. The other 16 entries remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 88
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts pass 66
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations pass
  48 common cases across six starts. A watchqueue diagnostic passes 11 focused
  cases and retains 37 helpers. Twenty-one adjacent Native SMP4 starts cover
  21 suites and 182 case instances. The common cases cover allocation,
  accounting, lookup, size control, resize, buffer ownership, merge, packet
  separation, FIFO wrappers, and four-worker concurrency. The native
  19-entry by two-stage failure matrix proves rollback before unsafe argument
  use or live side effects. KASAN and KASAN Native pass strict 2048-byte
  package frame checks, and rebuilt objects match final-image objects byte for
  byte. All 16 final startup checks reach only the expected missing-root
  panic. Eight final builds, Native focused and complete Production Clippy,
  full Rustdoc, object, helper, ordinary-export, KUnit-isolation, five
  external-module ABI probes, disassembly, full static checks, and seven
  negative gate checks pass. Evidence is recorded in
  :doc:`native-wave7-pipe-buffer-state`.

  Risk: A pipe-buffer defect can lose a page reference, steal a shared or
  charged page, lock the wrong page, return a page to the wrong pool, or leak
  a retained page. An accounting defect can publish the wrong charge, reject
  a privileged caller, accept an unprivileged caller above a limit, or leave
  quota charged after failure. An allocation defect can expose a
  half-initialized pipe or leak a ring, object, or user reference. A resize
  defect can copy outside the occupied slots, reverse wrapped order, publish
  a partial ring, or fail to roll back quota. A read or write defect can merge
  a packet, reverse publication and release, lose a wake or signal, dispatch
  asynchronous I/O in the wrong order, or expose a freed page. A lookup or
  FIFO defect can accept a non-pipe, splice a watchqueue pipe, or update file
  time without the write context. A final-release defect can release an owner
  twice or free storage before its last user, callback, or watchqueue owner
  leaves.

Native filesystem-context state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-fs-context-state`.

  Rust directly defines ``vfs_parse_fs_param_source()``,
  ``vfs_parse_fs_param()``, ``vfs_parse_fs_qstr()``,
  ``vfs_parse_monolithic_sep()``, ``generic_parse_monolithic()``,
  ``fs_context_for_mount()``, ``fs_context_for_reconfigure()``,
  ``fs_context_for_submount()``, ``fc_drop_locked()``,
  ``vfs_dup_fs_context()``, ``put_fs_context()``,
  ``parse_monolithic_mount_data()``, ``vfs_clean_context()``, and
  ``finish_clean_context()``. Rust owns allocation admission and rollback,
  purpose selection, reference and callback order, security sequencing,
  common flag and source decisions, parameter dispatch, qstr conversion,
  monolithic separator use, duplication, root handoff, cleanup,
  reinitialization, and final release. C retains context, parameter,
  operation, log, namespace, credential, dentry, and superblock layouts,
  allocation, reference, mutex, constant-table, qstr, logging, callback,
  security, and fallback boundaries. This package adds 22 narrow helpers in
  ``fs/fs_context.c`` and retains the complete variadic ``logfc()`` entry.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 14 entries. Their C objects define none of the entries and retain exactly
  22 package helpers. Fallback, non-direct KASAN, and C-only C objects retain
  all 14 complete implementations and no package helpers. C-only has no Rust
  migration object. Nine direct entries keep their ordinary exports through C
  metadata. The other five entries remain unexported. ``logfc()`` keeps its
  ordinary export and complete C definition in every class.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 88
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts pass 66
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations pass
  48 common cases across six starts. Twenty-one adjacent Native SMP4 starts
  cover 21 suites and 182 case instances. The common cases cover source
  ownership, flags, parameter and qstr parsing, monolithic separators,
  context construction, duplication, cleanup, reinitialization, teardown,
  failure recovery, and four-worker concurrency. The native 14-entry by
  two-stage failure matrix proves rollback before unsafe argument use or live
  side effects. KASAN and KASAN Native pass strict 2048-byte package frame
  checks, and rebuilt objects match final-image objects byte for byte. The
  final object audit covers eight classes and 112 entry instances. All 16
  final startup checks reach only the expected missing-root panic. Eight final
  builds, Native focused and complete Production Clippy, full Rustdoc, object,
  helper, ordinary-export, KUnit-isolation, five external-module ABI probes,
  disassembly, full static checks, and seven negative gate checks pass.
  Evidence is recorded in :doc:`native-wave7-fs-context-state`.

  Risk: A source or flag defect can transfer a string before validation,
  select the wrong common flag, reverse security and filesystem parsing,
  accept a malformed source, or log the wrong context. A parsing defect can
  skip an option, split the wrong key, leak or free a transferred string, or
  stop at the wrong error. An allocation or duplication defect can expose a
  partially initialized context, omit a reference, release shared storage
  during rollback, or reverse callback and security order. A cleanup defect
  can clear a live callback owner, retain stale state, or publish readiness
  before reinitialization succeeds. A release defect can release a root,
  callback, security option, namespace, credential, log, filesystem, source,
  or storage owner twice or out of order.

Native poll and select state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-poll-select-state`.

  Rust directly defines ``select_estimate_accuracy()``, ``poll_initwait()``,
  ``poll_freewait()``, ``poll_select_set_timeout()``, and
  ``core_sys_select()``. Rust owns timer slack, timeout admission, wait-table
  state, select traversal, readiness counting, busy-poll policy, sleep and
  restart decisions, chunk order, output order, and native and compat policy.
  C retains poll, bitmap, descriptor, file, waitqueue, task, signal, time,
  restart, and poll-list layouts, syscall macros and argument decoding,
  descriptor lookup, waitqueue and file references, allocation, user access,
  time and signal primitives, callback ABI, and complete fallback code. This
  package adds 60 narrow helpers in ``fs/select.c`` and 11 unexported Rust
  bridges reached by retained C syscall wrappers.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all five entries and all 11 bridges. Their C objects define none of the
  entries and retain exactly 60 package helpers. Fallback, non-direct KASAN,
  and C-only C objects retain all five complete implementations and every C
  syscall path with no package helpers or Rust bridges. C-only has no Rust
  migration object. ``poll_initwait()`` and ``poll_freewait()`` keep their
  ordinary exports through C metadata. The other three entries remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 88
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Six consecutive Native SMP4 stress starts pass 66
  cases. Temporary Fallback, C-only, and non-direct KASAN configurations pass
  48 common cases across six starts. Twenty-four adjacent Native SMP4 starts
  cover 24 suites and 202 case instances. The common cases cover wait-table
  allocation, timeout accuracy, select bitmaps, poll readiness, asynchronous
  wake, chunk failure recovery, restart state, compat policy, and four-worker
  concurrency. The native five-entry by two-stage failure matrix proves
  rollback before unsafe argument use or live side effects. KASAN and KASAN
  Native pass strict 2048-byte package frame checks, and rebuilt objects match
  final-image objects byte for byte. The final object audit covers eight
  classes and 40 entry instances. All 16 final startup checks reach only the
  expected missing-root panic. Eight final builds, Native focused and
  complete Production Clippy, full Rustdoc, object, helper, ordinary-export,
  KUnit-isolation, five external-module ABI probes, disassembly, full static
  checks, and seven negative gate checks pass. Evidence is recorded in
  :doc:`native-wave7-poll-select-state`.

  Risk: An accuracy or timeout defect can select the wrong slack, skip
  validation, publish a relative time as an absolute time, or return an
  incorrect remaining time. A wait-table defect can overwrite an inline entry,
  lose a page-chain link, register after readiness, remove in the wrong order,
  or leak a file or page reference. A select defect can accept a closed
  descriptor, scan outside the active bound, clear the wrong input set, count
  one bit twice, omit a result write, or free storage before output. A poll
  defect can lose a linked chunk, stop after a partial copy, write output
  early, count the wrong entry, or return before chunk release. A wake or
  restart defect can lose a trigger barrier, wake on a key mismatch, store
  stale arguments, omit deadline presence, or install the wrong restart
  result.

Native socket memory state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-memory-state`.

  Rust directly defines ``__sk_mem_raise_allocated()``,
  ``__sk_mem_schedule()``, ``__sk_mem_reduce_allocated()``,
  ``__sk_mem_reclaim()``, and ``__sk_charge()``. Rust owns byte-to-page
  rounding, limit thresholds, minimum buffers, global-pressure fairness,
  stream moderation, forced admission, memcg admission and rollback, bypass
  accounting, forward-allocation rollback, and reduction and reclaim order.
  C retains socket and protocol layouts, atomic and per-CPU accounting, memcg
  and slab charging, pressure callbacks, field access, tracing, export
  metadata, and complete fallback bodies. This package adds 27 narrow helpers
  in ``net/core/sock.c`` and eight Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all five entries. Their C objects define none of the entries and retain
  exactly 27 helpers. Fallback, non-direct KASAN, and C-only retain all five
  complete implementations and no package helpers. C-only has no Rust
  migration object. ``__sk_mem_schedule()`` and ``__sk_mem_reclaim()`` keep
  their ordinary exports through C metadata. ``__sk_mem_raise_allocated()``,
  ``__sk_mem_reduce_allocated()``, and ``__sk_charge()`` remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 88
  focused cases across eight SMP1 and SMP4 starts without a failure, skip, or
  runtime diagnostic. Temporary fallback, C-only, and non-direct KASAN
  configurations pass 48 common cases across six starts. The final adjacent
  SMP4 start displays 34 visible suites and contains 581 passing case
  instances, with no failure, skip, or runtime diagnostic. The common cases
  cover schedule and reclaim rounding, limit transitions, minimum buffers,
  global fairness, stream moderation, bypass accounting, forced charging,
  accounting transitions, rollback, and four-worker concurrency. The native
  five-entry by two-stage failure matrix proves rollback before unsafe state
  changes. KASAN and KASAN Native pass strict 2048-byte package frame checks,
  and rebuilt objects match their final-image objects byte for byte. All 16
  final startup checks reach only the expected missing-root panic. Eight final
  builds, Native focused and complete Production Clippy, full Rustdoc, object,
  helper, ordinary-export, KUnit-isolation, five external-module ABI probes,
  disassembly, full static checks, and seven negative gate checks pass.
  Evidence is recorded in :doc:`native-wave7-socket-memory-state`.

  Risk: A limit defect can choose the wrong threshold, publish pressure out of
  order, suppress a minimum-buffer allocation, accept an allocation over the
  hard limit, or calculate the wrong fair share. A rollback defect can leave
  per-CPU allocation charged, reverse memcg charging incorrectly, remove the
  wrong forward bytes, or return success after suppression. A moderation or
  charge defect can use the wrong socket type, rounding, or flags, skip forced
  charging, or run slab post-charge before memcg charging. A decrease, reclaim,
  helper, or fallback defect can change bypassed accounting, round in the
  wrong direction, skip pressure recovery, duplicate ownership, leak an
  export, expose a helper or test control, or hide an entry body.

Native socket receive-queue state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-receive-queue-state`.

  Rust directly defines ``__sock_queue_rcv_skb()``,
  ``sock_queue_rcv_skb_reason()``, ``__sk_receive_skb()``,
  ``skb_queue_purge_reason()``, ``skb_queue_head()``,
  ``skb_queue_tail()``, and ``skb_try_coalesce()``. Rust owns receive
  admission, drop-reason translation, memory and pfmemalloc admission,
  socket-lock selection, backlog admission and rollback, socket
  reference completion, queue insertion and purge order, and coalescing
  eligibility, ownership, accounting, and completion. C retains socket,
  skb, queue, page, fragment, and memory layouts, plus queue, page,
  fragment, memory, lock, filter, callback, drop, and trace primitives.
  This package adds 57 narrow helpers and eight Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
  define all seven entries. Their C objects define none of the entries
  and retain exactly 57 helpers, 28 in ``net/core/sock.c`` and 29 in
  ``net/core/skbuff.c``. Fallback, non-direct KASAN, and C-only retain all
  seven complete implementations and no package helpers. C-only has no
  Rust migration object. All seven entries keep their ordinary exports
  through C metadata. All 57 helpers and eight controls remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 104
  focused cases across eight SMP1 and SMP4 starts without a failure,
  skip, or runtime diagnostic. Temporary fallback, C-only, and
  non-direct KASAN configurations pass 60 common cases across six starts.
  The final adjacent SMP4 start displays 34 visible suites, contains 583
  passing case instances, and has no failure, skip, or runtime
  diagnostic. Common cases cover receive admission and reason
  translation, backlog and rollback, purge and insertion, linear, head,
  fragment, and rejected coalescing, and four-worker concurrency. Native
  cases cover direct entry observation, the seven-entry by two-stage
  failure matrix, and retained operation order. KASAN and KASAN Native
  pass strict 2048-byte package frame checks, and rebuilt objects match
  saved final image objects byte for byte. All 16 final startup checks
  reach only the expected missing-root panic. Eight final builds, four
  external-module ABI probes, and the object, helper, export, KUnit
  isolation, and disassembly audits pass.

  Risk: An admission defect can accept a full receive queue, skip drop
  accounting, or return a wrong reason. A receive or backlog defect can
  run the filter twice, choose the wrong lock, publish a backlog entry
  before admission, leak a reference, or leave the socket locked on
  rollback. A coalescing defect can accept a clone or incompatible
  page-pool state, overrun fragment capacity, lose a page reference,
  compute a wrong truesize delta, or publish success before destination
  mutation. A helper or fallback defect can hide an entry body, duplicate
  ownership, change an export class, expose a control, or move a policy
  decision into C.

Native socket error state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-error-state`.

  Rust directly defines ``sock_error()``, ``sk_error_report()``,
  ``sock_queue_err_skb()``, ``sock_dequeue_err_skb()``, and
  ``sock_recv_errqueue()``. Rust owns active-error collection and atomic
  clear, report selection, queue capacity admission, skb ownership and
  accounting, dequeue reconciliation, receive truncation, copy rollback,
  timestamp and extended-error publication, and destruction completion.
  C retains socket, skb, error-queue, memory, callback, trace, destination,
  and extended-error layouts, plus atomic, callback, trace, queue,
  ownership, copy, timestamp, and destruction primitives. This package adds
  26 narrow helpers and eight Rust KUnit controls.

  The ``socket_option_state`` package keeps ownership of combined
  ``SO_ERROR`` behavior, including the ``sk_err_soft`` fallback. Its active
  value helper calls the direct Rust ``sock_error()`` entry. This package
  owns only that direct active-error transition and never changes
  ``sk_err_soft``.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
  define all five entries. Their C objects define none of the entries and
  retain exactly 26 helpers, ten in ``net/core/sock.c`` and 16 in
  ``net/core/skbuff.c``. Fallback, non-direct KASAN, and C-only retain all
  five complete implementations and no package helpers. C-only has no Rust
  migration object. ``sk_error_report()``, ``sock_queue_err_skb()``,
  ``sock_dequeue_err_skb()``, and ``sock_recv_errqueue()`` keep their
  ordinary exports through C metadata. ``sock_error()``, all 26 helpers, and
  eight controls remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 96
  focused cases across eight SMP1 and SMP4 starts without a failure, skip,
  or runtime diagnostic. Temporary fallback, C-only, and non-direct KASAN
  configurations pass 54 common cases across six starts. The final adjacent
  SMP4 start displays 35 visible suites, reports pass totals for 24 suites,
  contains 595 passing case instances, and has no failure or skip. Common
  cases cover active collection and clear, report callbacks, queue
  admission and rejection, dequeue reconciliation, receive success,
  truncation, copy rollback, and four-worker concurrency. Native cases cover
  direct entry observation, the five-entry by two-stage failure matrix, and
  retained operation order. KASAN and KASAN Native pass strict 2048-byte
  package frame checks, and rebuilt objects match saved final-image objects
  byte for byte. All 16 final startup checks reach only the expected
  missing-root panic. Eight final builds, four external-module ABI probes,
  and the object, helper, export, KUnit-isolation, and disassembly audits
  pass.

  Risk: An active-error defect can skip the atomic exchange, clear zero,
  consume a soft error, return the wrong sign, or clear another concurrent
  error. A report or queue defect can call a callback twice, select the
  wrong trace, accept a full socket, take ownership on rejection, omit
  accounting, force the destination too late, or report a dead socket. A
  dequeue or receive defect can inspect an adjacent entry outside the lock,
  clear an adjacent ICMP error, corrupt control data, leak an skb, or publish
  completion before destruction. A helper or fallback defect can hide an
  entry body, duplicate ownership, change an export class, expose a control,
  or move a policy decision into C.

Native socket filter state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-filter-state`.

  Rust directly defines ``__sk_filter_release()``,
  ``sk_filter_release_rcu()``, ``sk_filter_release()``,
  ``__sk_filter_charge()``, ``sk_filter_charge()``,
  ``sk_filter_uncharge()``, ``__sk_attach_prog()``,
  ``sk_filter_trim_cap()``, ``sk_attach_filter()``, and
  ``sk_detach_filter()``. Rust owns filter memory admission and uncharge,
  reference transitions, RCU publication and release, attachment replacement
  and rollback, detach completion, packet admission and hook selection, RCU
  execution, trim and drop selection, and user-program preparation order and
  cleanup. C retains socket, filter, BPF program, skb, and RCU layouts, plus
  accounting, reference, BPF, hook, trace, lock, copy, allocation, and
  destruction primitives. This package adds 34 narrow helpers and eight Rust
  KUnit controls.

  The ``socket_receive_queue_state`` package keeps ownership of socket
  receive admission and calls the direct Rust ``sk_filter_trim_cap()`` entry
  through its retained receive primitive. This package owns the selected trim
  result, packet length comparison, optional trimming, and drop reason.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all ten entries. Their C objects define none of the entries and retain
  exactly 34 helpers in ``net/core/filter.c``. Fallback, non-direct KASAN,
  and C-only retain all ten complete implementations and no package helpers.
  C-only has no Rust migration object. ``sk_filter_trim_cap()`` keeps its
  ordinary export. ``sk_attach_filter()`` and ``sk_detach_filter()`` keep
  their GPL-only exports. The other seven entries, all 34 helpers, and eight
  controls remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 104
  focused cases across eight SMP1 and SMP4 starts without a failure, skip,
  or runtime diagnostic. KCSAN runs with ``nohz=off``. Temporary fallback,
  C-only, and non-direct KASAN configurations pass 54 common cases across six
  starts. The final adjacent SMP4 start displays 36 visible suites, reports
  pass totals for 25 suites, contains 608 passing case instances, and passes
  the socket-filter suite 13/13 without a failure or skip. Common cases cover
  packet admission, trimming, drop selection, charge and reference
  accounting, replacement and rollback, detach, public attach and detach,
  direct release, and four-worker concurrency. Native cases cover direct
  observation of all ten entries, a ten-entry by two-stage failure matrix,
  retained packet execution order, and attach preparation and publication
  order. KASAN and KASAN Native pass strict 2048-byte package frame checks,
  and rebuilt objects match final-image objects byte for byte. All 16 final
  startup checks reach only the expected missing-root panic. Eight final
  builds, four external-module ABI probes, and the object, helper, export,
  KUnit-isolation, and disassembly audits pass.

  Risk: A lifecycle defect can decrement too early, skip a final release,
  release a program before its last reader, accept a full socket, wrap the
  accounting comparison, or leave stale memory accounting after detach. An
  attachment defect can replace before charging, uncharge before publication,
  publish a locked socket, skip replacement rollback, or detach without
  clearing the published state. A packet defect can admit pfmemalloc or hook
  failure, run the program twice, omit the socket restore, select the wrong
  trim or drop reason, or exit RCU too early. A preparation defect can copy
  the wrong byte count, store the wrong length, leave an owned program after
  failure, or select the wrong destructor. A helper or fallback defect can
  hide an entry body, duplicate ownership, change an export class, expose a
  control, or move a policy decision into C.

Native socket wake state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-wake-state`.

  Rust directly defines ``sock_def_wakeup()``,
  ``sock_def_error_report()``, ``sock_def_readable()``,
  ``sock_def_write_space()``, ``sock_def_write_space_wfree()``,
  ``sk_send_sigurg()``, and ``sock_wake_async()``. Rust owns RCU scope,
  socket-wait observation, sleeper and active-wait tests, waitqueue selection,
  writeability admission, memory-barrier placement, asynchronous flag
  transitions, SIGIO and SIGURG selection, signal dispatch, and callback
  completion. C retains socket, socket-wait, waitqueue, file, signal, and
  asynchronous-notification layouts, plus RCU, waitqueue, barrier,
  writeability, trace, socket flag, signal, and asynchronous-dispatch
  primitives. This package adds 19 narrow helpers and eight Rust KUnit
  controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all seven entries. Their C objects define none of the entries and retain
  exactly 19 helpers in ``net/core/sock.c`` and none in ``net/socket.c``.
  Fallback, non-direct KASAN, and C-only retain all seven complete
  implementations and no package helpers. C-only has no Rust migration
  object. ``sk_send_sigurg()`` and ``sock_wake_async()`` keep their ordinary
  exports. The other five entries, all 19 helpers, and eight controls remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass 80
  focused cases across eight SMP1 and SMP4 starts without a failure, skip,
  or runtime diagnostic. KCSAN runs with ``nohz=off``. Temporary fallback,
  C-only, and non-direct KASAN configurations pass 36 common cases across six
  starts. The final adjacent SMP4 image 39 displays 37 visible suites, reports
  pass totals for 26 suites, contains 618 passing case instances, and passes
  the socket-filter suite 13/13 and socket-wake suite 10/10 without a failure
  or skip. Common cases cover callback assignment, asynchronous flags,
  default wakeups, write-space and write-memory paths, SIGURG, and four-worker
  concurrency. Native cases cover direct entry observation, a seven-entry by
  two-stage failure matrix, callback trace order, and write and SIGURG trace
  order. KASAN and KASAN Native pass strict 2048-byte package frame checks,
  and rebuilt objects match final-image objects byte for byte. All 16 final
  startup checks reach only the expected missing-root panic. Eight final
  builds, four external-module ABI probes, and the object, helper, export,
  KUnit-isolation, and disassembly audits pass.

  Risk: A wakeup defect can enter RCU too late, wake without a sleeper, choose
  the wrong waitqueue mask, omit a synchronous wake, or exit RCU too early. An
  asynchronous defect can dispatch without an asynchronous list, use the wrong
  signal or band, ignore a set or clear flag, or skip the no-space transition.
  A writeability defect can admit a full socket, compare the wrong memory
  total, place the barrier before publication, or observe the waitqueue
  outside the required RCU contract. A SIGURG defect can use an absent file,
  continue after dispatch failure, dispatch without the async flag, or read
  the wait object outside RCU. A helper or fallback defect can hide an entry
  body, duplicate a callback, change an export class, expose a control, or
  move a wake or signal decision into C.

Native socket cgroup state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-socket-cgroup-state`.

  Rust directly defines ``cgroup_sk_alloc()``, ``cgroup_sk_clone()``,
  ``cgroup_sk_free()``, and ``__receive_sock()``. Rust owns
  interrupt-context selection, current-task default-cgroup acquisition,
  reference retry, publication order, clone and release reference pairing,
  and receive-time network priority and class update order. C retains cgroup,
  task, css-set, socket, file, and socket-cgroup-data layouts, plus cgroup,
  BPF, RCU, context, file-to-socket, task-css, and field primitives. This
  package adds 20 narrow helpers and nine Rust KUnit controls.

  The native ``socket_lifecycle`` path calls the direct Rust entries and
  owns the inline network-priority and class update sequence. Four old C
  socket-lifecycle adapters disappear from Native, KASAN Native, KCSAN,
  PREEMPT_RT, and Production. Fallback configurations that enable only the
  older lifecycle package retain their complete C policy path.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all four entries. Their C objects define none of the entries and retain
  exactly 20 helpers, 13 in ``kernel/cgroup/cgroup.c`` and seven in
  ``net/core/sock.c``. Fallback, non-direct KASAN, and C-only retain all four
  complete implementations and no package helpers. C-only has no Rust
  migration object. All four entries, all 20 helpers, and nine controls remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the
  eight-case suite at SMP1 and SMP4. Fallback, C-only, and non-direct KASAN
  pass the four common cases at SMP1 and SMP4. The final Native adjacent
  image passes three consecutive SMP4 starts with 39 visible suites, 28 pass
  totals, and 637 passing case instances. The socket-memory, receive-queue,
  error, filter, wake, and cgroup suites each complete without failure or
  skip.

  Risk: An allocation defect can select the interrupted task's cgroup, retry
  without waiting, publish before acquiring a reference, omit the BPF
  reference, or leave RCU before publication completes. A clone or release
  defect can pair references in the wrong order, release BPF state too late,
  or release the cgroup before its last socket user. A receive defect can
  update the wrong field first, write non-zero class identity in interrupt
  context, use a stale task lookup, or apply updates to a non-socket file. A
  helper or fallback defect can hide an entry body, retain a C policy adapter,
  change an export class, expose a control, or remove a complete fallback.

Native IPv4 route lookup state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-ipv4-route-lookup-state`.

  Rust directly defines ``rt_dst_alloc()``, ``__mkroute_output()``,
  ``ip_route_output_key_hash_rcu()``, ``ip_route_output_key_hash()``,
  ``ip_route_output_flow()``, ``__ip_rt_update_pmtu()``,
  ``ipv4_update_pmtu()``, and ``ipv4_redirect()``. Rust owns output flow
  validation, source and device selection, FIB result interpretation, cache
  validity and reference acquisition, route construction decisions, XFRM
  handoff, PMTU exception decisions, and redirect entry handling. C retains
  route, destination, flow, FIB, device, socket, and packet layouts, plus
  RCU, references, allocation, field publication, FIB programming, clocks,
  route statistics, PMTU, XFRM, packet parsing, and redirect primitives. This
  package adds 55 narrow helpers and eight Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all eight entries. Their C objects define none of the entries and retain
  exactly 55 helpers in ``net/ipv4/route.c``. Fallback, non-direct KASAN, and
  C-only retain all eight complete implementations and no package helpers.
  C-only has no Rust migration object. ``rt_dst_alloc()`` keeps its ordinary
  export. ``ip_route_output_key_hash()``, ``ip_route_output_flow()``,
  ``ipv4_update_pmtu()``, and ``ipv4_redirect()`` keep GPL-only exports. The
  three internal entries, all 55 helpers, and eight controls remain
  unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the
  six-case suite at SMP1 and SMP4. Fallback, C-only, and non-direct KASAN
  pass the four common cases at SMP1 and SMP4. Common cases cover route
  allocation, zero-address local output lookup, invalid multicast source,
  unknown output interface, flow output-interface publication, PMTU update,
  redirect, and four-worker concurrency. Native cases cover eight injected
  failures, successful recovery, stage counters, RCU lookup, route
  construction, flow publication, and XFRM trace order. KASAN and KASAN
  Native pass strict 2048-byte package frame checks, and rebuilt objects
  match final objects byte for byte. All 16 final startup checks reach only
  the expected missing-root panic. Eight final builds, the object, helper,
  export, KUnit-isolation, and disassembly audits, and all 64 entry
  disassemblies pass.

  Risk: An allocation or construction defect can publish the wrong
  generation, flags, type, PMTU state, callback, cache, nexthop, or reference.
  A lookup or flow defect can skip validation, use the wrong FIB result,
  enter RCU too late, publish the wrong XFRM output interface, or release a
  route too early. A PMTU or redirect defect can ignore a locked or smaller
  MTU, update outside RCU, skip a multipath nexthop, or change exception
  expiry. A helper or fallback defect can hide an entry body, change an
  export class, expose a control, or move route policy into C.

Native IPv6 route lookup state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-ipv6-route-lookup-state`.

  Rust directly defines ``ip6_dst_alloc()``, ``rt6_lookup()``,
  ``ip6_route_lookup()``, ``ip6_pol_route()``,
  ``ip6_route_input_lookup()``, ``ip6_route_input()``,
  ``ip6_route_output_flags()``, ``ip6_update_pmtu()``, ``ip6_redirect()``,
  ``ip6_pol_route_lookup()``, ``ip6_pol_route_input()``,
  ``ip6_pol_route_output()``, and ``__ip6_rt_update_pmtu()``. Rust owns route
  allocation, FIB callback dispatch, cached and per-CPU route selection,
  reference acquisition, input next-header flow setup, output policy
  selection, PMTU exception decisions, redirect handling, rollback, and
  completion. C retains route, destination, flow, FIB, nexthop, device,
  socket, tunnel, packet, and IPv6-header layouts, plus RCU, references,
  allocation, FIB programming, packet parsing, neighbour operations, and
  complete fallback implementations. This package adds 72 narrow helpers
  and eight Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all thirteen entries. Their C objects define none of the entries and retain
  exactly 72 helpers in ``net/ipv6/route.c``. Fallback, non-direct KASAN, and
  C-only retain all thirteen complete implementations and no package helpers.
  C-only has no Rust migration object. ``ip6_dst_alloc()`` and
  ``rt6_lookup()`` keep ordinary exports. Seven lookup, input, output, PMTU,
  and redirect entries keep GPL-only exports. The four internal entries, all
  72 helpers, and eight controls remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the
  six-case suite at SMP1 and SMP4. Fallback, C-only, and non-direct KASAN
  pass the four common cases at SMP1 and SMP4. Common cases cover route
  allocation, a temporary ``/128`` route lookup, input and exception paths,
  and four-worker concurrency. Native cases cover fourteen injected
  entry/stage failures, successful recovery, stage counters, and ordered
  allocation and output traces. An adjacent Native tree passes 30 cases
  across IPv4 route lookup, IPv6 route lookup, route/neighbour state,
  route-neighbour lifecycle, and IPv6 transport. KASAN and KASAN Native pass
  strict 2048-byte package frame checks, and rebuilt objects match final
  objects byte for byte. All 16 final startup checks reach only the expected
  missing-root panic. Eight final builds, the object, helper, export,
  KUnit-isolation, and disassembly audits, and all 104 entry disassemblies
  pass.

  Risk: A callback or selection defect can use the wrong FIB leaf, skip a
  backtrack, choose a stale cache, omit a reference, enter or exit RCU at the
  wrong point, or publish an incorrect per-CPU result. An input or output
  defect can use the wrong strict or no-reference flags, skip tunnel or
  multipath flow state, or attach a packet destination incorrectly. A PMTU
  or redirect defect can use the wrong address tuple or mark, ignore MTU
  bounds, match the wrong multipath nexthop, change expiry, or release a
  route before completion. A helper or fallback defect can hide an entry
  body, change an export class, expose a control, or move route policy into
  C.

Native GRO aggregate state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-gro-aggregate-state`.

  Rust directly defines ``__gro_flush()``,
  ``gro_find_receive_by_type()``, ``gro_find_complete_by_type()``,
  ``gro_receive_skb()``, ``napi_gro_frags()``, ``gro_init()``,
  ``gro_cleanup()``, ``skb_gro_receive()``, ``skb_gro_receive_list()``,
  ``gro_complete()``, ``__gro_flush_chain()``, ``gro_list_prepare()``,
  ``gro_try_pull_from_frag0()``, ``gro_flush_oldest()``,
  ``dev_gro_receive()``, ``gro_skb_finish()``, ``napi_reuse_skb()``,
  ``napi_frags_finish()``, and ``napi_frags_skb()``. Rust owns flow
  comparison, merge admission, packet accounting, bucket and bitmask state,
  reverse completion order, normal receive batching, callback selection,
  final release selection, NAPI reuse, and fragment receive. C retains
  packet and shared-info layouts, page and fragment storage, RCU, list and
  release primitives, offload registration, callback ABI, protocol callback
  recursion limits, hardware boundaries, and complete fallback
  implementations. This package adds 120 narrow helpers and eight Rust
  KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all nineteen entries. Their C objects define none of the entries and
  retain exactly 120 helpers in ``net/core/gro.c``. Fallback, non-direct
  KASAN, and C-only retain all nineteen complete implementations and no
  package helpers. C-only has no Rust migration object. Five receive,
  lookup, and flush entries keep ordinary exports. All fourteen internal
  entries, all 120 helpers, and eight controls remain unexported.

  Test: Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the
  eight-case suite at SMP1 and SMP4. Fallback, C-only, and non-direct KASAN
  pass the five common cases at SMP1 and SMP4. Common cases cover
  initialization and cleanup, merge and list receive, real offload receive
  and flush, fragment receive, and four-worker concurrency. Native cases
  cover NAPI reuse, 38 injected entry and stage failures with successful
  recovery, stage counters, and ordered receive traces. An adjacent Native
  tree passes 42 cases across GRO aggregate state, NAPI lifecycle, network
  receive dispatch, and SKB lifecycle. KASAN and KASAN Native pass strict
  2048-byte package frame checks, and rebuilt objects match final objects
  byte for byte. All 16 final startup checks reach only the expected
  missing-root panic. Eight final builds, the object, helper, export,
  KUnit-isolation, and disassembly audits, and all 152 entry disassemblies
  pass.

  Risk: A comparison defect can merge different devices, VLANs, MAC
  headers, metadata, sockets, conntrack state, traffic-control extensions,
  or PSP state. An admission defect can mix page-pool packets, accept
  zero-copy packets, ignore flush state, exceed GRO size limits, or publish
  a packet into a full bucket. An accounting defect can count segments
  twice, miss a tail update, leave the wrong truesize, retain socket
  ownership, or release a packet that is still in a fragment list. A helper
  or fallback defect can hide an entry body, change an export class, expose
  a control, or move GRO policy into C.

Native GSO segment state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-gso-segment-state`.

  Rust directly defines ``skb_eth_gso_segment()``,
  ``skb_mac_gso_segment()``, ``__skb_gso_segment()``,
  ``skb_gso_validate_network_len()``,
  ``skb_gso_validate_mac_len()``, ``skb_segment_list()``, and
  ``skb_segment()``. Rust owns protocol and offload selection, network and
  MAC length validation, feature admission, fragment-list conversion,
  partial-segment planning, segment allocation and composition, fragment
  and payload accounting, rollback, socket-ownership transfer, and
  completion. C retains packet and shared-info layouts, fragment storage,
  allocation and release, packet copies, checksum and linearization
  primitives, offload callback ABI, hardware boundaries, and complete
  fallback implementations. This package adds 89 narrow helpers and eight
  Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all seven entries. Their C objects define none of the entries and retain
  exactly 89 helpers across ``net/core/gso.c`` and ``net/core/skbuff.c``.
  Fallback, non-direct KASAN, and C-only retain all seven complete
  implementations and no package helpers. C-only has no Rust migration
  object. Three dispatch entries keep ordinary exports. Both validation
  entries and both composition entries keep GPL-only exports. All 89 helpers
  and eight controls remain unexported.

  Test: Eight ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass seven cases at SMP1 and
  SMP4. Auxiliary fallback, C-only, and KASAN test trees pass five common
  cases at SMP1 and SMP4. The 14 focused runs pass 79 cases with seven
  expected SMP1 concurrency skips and no failure. All 16 startup checks reach
  only the expected missing-root panic, and 12 adjacent ``net_core`` cases
  pass. KASAN, KASAN Native, and KASAN fallback pass strict 2048-byte frame
  checks with byte-identical objects. The object audit confirms 56 entry
  instances, 12957 disassembled instructions, exact export classes, and
  helper and control isolation. Five external-module probes and seven
  negative package gates pass.

  Risk: A dispatch defect can select the wrong protocol callback, omit an RCU
  scope, dispatch with altered MAC headers, or return the wrong error class.
  A length defect can use the wrong header span or skip fragment-list members.
  A planning defect can accept an incompatible partial plan, reuse
  scatter-gather incorrectly, link a failed allocation, misaccount shared
  fragments, or transfer socket ownership to the wrong segment.

Native netfilter verdict state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-netfilter-verdict-state`.

  Rust directly defines ``nf_hook_slow()`` and ``nf_hook_slow_list()``.
  Rust owns hook-entry traversal, verdict classification, drop-error
  mapping, queue continuation, packet consumption, list ownership movement,
  failure cleanup, and completion order. C retains hook-entry, hook-state,
  packet, and list layouts, callback ABI, packet release, queue integration,
  list primitives, invalid-verdict diagnostics, and complete fallback
  implementations. This package adds nine narrow helpers and nine Rust
  KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  both ordinary entries. Their C objects define neither entry and retain
  exactly nine helpers. Fallback, non-direct KASAN, and C-only retain both
  complete implementations and no package helper or control. C-only has no
  Rust migration object. Both entries keep ordinary exports. All nine
  helpers and nine controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler
  diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases
  at SMP1 and SMP4. Auxiliary Fallback, C-only, and KASAN test trees pass
  four common cases at SMP1 and SMP4. The 14 focused runs select 88 cases,
  pass 81 cases, and skip seven expected SMP1 concurrency cases. All 16
  startup checks reach
  only the expected missing-root panic. The adjacent ``netfilter_hook_state``
  SMP4 run passes 7 of 7 cases. KASAN, KASAN Native, and the KASAN test tree
  pass strict 2048-byte frame checks with byte-identical objects. Native and
  Production Clippy pass with byte-identical restored Rust objects. GPL and
  proprietary modules resolve both entries and load with status zero in
  Production SMP4. Helper and control probes are rejected. The object audit
  confirms 16 entry instances and 1693 combined disassembled instructions.
  Seven negative package gates, targeted Rustfmt, clang-format, strict
  checkpatch, focused Sphinx, and ``git diff --check`` pass.

  Risk: A verdict defect can skip a hook, map a drop to the wrong error,
  continue after a terminal queue result, or consume a stolen packet. A list
  defect can restore a consumed packet, reverse accepted order, or omit an
  accepted packet after a failure. A helper or fallback defect can change
  ownership, expose a boundary symbol, or move verdict policy into C.

Native netfilter conntrack state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-netfilter-conntrack-state`.

  Rust directly defines ``nf_conntrack_find_get()``,
  ``nf_conntrack_tuple_taken()``, ``nf_conntrack_hash_check_insert()``,
  ``__nf_conntrack_confirm()``, ``nf_ct_delete()``, and
  ``nf_ct_kill_acct()``. Rust also defines the unexported recovery entry used
  by retained C GC callers. Rust owns lookup and retry, expired-entry
  recovery, tuple collision, hash-chain traversal and limits, insertion
  publication, clash resolution, confirmation order, deletion rollback,
  accounting-assisted kill, reference transfer, and completion order. C
  retains conntrack, tuple, zone, hash, extension, packet, and event-cache
  layouts and lock, RCU, reference, list, hash, accounting, event, and
  diagnostic primitives plus complete fallback implementations. This package
  adds 69 narrow helpers and ten Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all six production entries and the internal recovery entry. Their C objects
  define none of those entries and retain exactly 69 helpers. Fallback,
  non-direct KASAN, and C-only retain all six complete implementations and no
  package helper or control. C-only has no Rust migration object. All six
  production entries keep GPL-only exports. All 69 helpers, the internal
  recovery entry, and ten controls remain unexported.

  Test: Final package evidence is recorded in the package document. The
  suite has eight KUnit cases: four common behavior cases and four native-only
  failure, recovery, ordering, and observation cases. The package retains
  complete fallback and C-only behavior and isolates all test controls from
  production and fallback classes.

  Risk: A lookup or collision defect can close RCU early, miss the reply-zone
  fallback, misuse an ignored entry, or keep an expired conntrack. A chain or
  clash defect can apply the wrong limit, publish before status, double
  release a loser, or omit drop accounting. A deletion defect can leave one
  hash direction linked, transfer a reference twice, or skip rollback. A
  helper or fallback defect can expose a boundary symbol or move policy into
  C.

Native block-mq request state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-blk-mq-request-state`.

  Rust directly defines ``blk_mq_alloc_request()``,
  ``blk_mq_alloc_request_hctx()``, ``blk_mq_start_request()``,
  ``blk_mq_complete_request_remote()``, ``blk_mq_complete_request()``,
  ``__blk_mq_end_request()``, ``blk_mq_end_request()``, and
  ``blk_mq_free_request()``. Rust owns cache admission, queue entry, cached
  and batched allocation, tag retry order, scheduler admission, late
  initialization, active-request accounting, start publication, local and
  remote completion selection, request accounting, end-I/O dispatch,
  reference release, and final tag return. C retains request, queue, tag,
  plug, packet, and scheduler layouts and queue, tag, reference, timer, IPI,
  softirq, accounting, crypto, integrity, packet, and callback primitives plus
  complete fallback implementations. This package adds 58 narrow helpers,
  five internal Rust bridges, and seven Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all eight production entries. Their C objects define none of those entries
  and retain exactly 58 helpers. Fallback, non-direct KASAN, and C-only retain
  all eight complete implementations and no package helper or control.
  C-only has no Rust migration object. Five entries keep ordinary exports and
  three keep GPL-only exports. All 58 helpers, five internal bridges, and
  seven controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases at SMP1 and
  SMP4. Auxiliary Fallback, C-only, and KASAN test trees pass six common cases
  at SMP1 and SMP4. The 14 focused runs select 100 cases, pass 93 cases, and
  skip seven expected SMP1 concurrency cases. All 16 startup checks reach
  only the expected missing-root panic. The adjacent ``blk_mq_tag_state`` and
  ``block_request_queue_state`` suites pass 9 of 9 and 4 of 4 cases at SMP4.
  KASAN, KASAN Native, and the KASAN test tree pass strict 2048-byte frame
  checks with byte-identical objects. The object audit confirms 64 entry
  instances and 8054 combined disassembled instructions. Every formal
  ``vmlinux.symvers`` retains five ordinary exports and three GPL-only
  exports. The GPL external module resolves all eight entries and loads with
  status zero in Production SMP4. Proprietary, helper, bridge, and control
  probes are rejected. Strict checkpatch, focused Sphinx, ``git diff --check``,
  and seven negative package gates pass.

  Risk: An allocation defect can accept a cached request from another queue
  or host type, leak a queue reference, wait in a no-wait path, or retain a
  tag after failed late initialization. A start or completion defect can
  arm a timer before publication, choose the wrong completion path, or
  publish an invalid state. An end or release defect can duplicate request
  accounting, lose an end-I/O owner, or release a request twice. A helper or
  fallback defect can expose a boundary symbol or move request policy into C.

Native block-mq scheduler state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-blk-mq-scheduler-state`.

  Rust directly defines ``blk_mq_sched_mark_restart_hctx()``,
  ``__blk_mq_sched_restart()``, ``blk_mq_sched_dispatch_requests()``,
  ``blk_mq_sched_bio_merge()``, ``blk_mq_sched_try_insert_merge()``,
  ``blk_mq_sched_reg_debugfs()``, ``blk_mq_sched_unreg_debugfs()``,
  ``blk_mq_free_sched_tags()``, ``blk_mq_free_sched_res()``,
  ``blk_mq_free_sched_res_batch()``, ``blk_mq_free_sched_ctx_batch()``,
  ``blk_mq_alloc_sched_ctx_batch()``, ``blk_mq_alloc_sched_tags()``,
  ``blk_mq_alloc_sched_res()``, ``blk_mq_alloc_sched_res_batch()``,
  ``blk_mq_init_sched()``, ``blk_mq_sched_free_rqs()``, and
  ``blk_mq_exit_sched()``. Rust owns restart publication, residual dispatch
  priority, scheduler and software-queue selection, budgets, request and tag
  ordering, merge admission, tag and resource allocation, batch rollback,
  debugfs ordering, initialization, teardown, and final release. C retains
  request, queue, context, hardware-context, elevator, tag, list, and XArray
  layouts and list, lock, bit, barrier, time, tag-map, budget, callback,
  allocator, debugfs, and invariant primitives plus complete fallback
  implementations. This package adds 49 narrow helpers and seven Rust KUnit
  controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all eighteen production entries. Their C objects define none of those
  entries and retain exactly 49 helpers. Fallback, non-direct KASAN, and
  C-only retain all eighteen complete implementations and no package helper,
  and C-only has no Rust migration object. Two entries keep GPL-only exports.
  The other sixteen entries, all helpers, and all controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass twelve cases at SMP1 and
  SMP4. Auxiliary Fallback, C-only, and KASAN test trees pass ten common cases
  at SMP1 and SMP4. The 14 focused runs select 156 cases, pass 149 cases, and
  skip seven expected SMP1 concurrency cases. All 16 startup checks reach
  only the expected missing-root panic. Adjacent ``blk_mq_tag_state``,
  ``blk_mq_request_state``, and ``block_request_queue_state`` suites pass
  9 of 9, 8 of 8, and 4 of 4 cases. KASAN, KASAN Native, and the KASAN test
  tree pass strict 2048-byte frame checks with eight byte-identical objects.
  The object audit confirms 144 entry instances and 11071 combined
  disassembled instructions. Every formal ``vmlinux.symvers`` retains the
  two selected GPL-only exports. The GPL external module resolves both exports
  and loads with status zero in Production SMP4. Proprietary and unexported
  entry probes are rejected, along with all 49 helper and seven control
  probes. Clippy, Rustdoc, focused Sphinx, strict checkpatch,
  ``git diff --check``, and seven negative package gates pass.

  Risk: A dispatch defect can prioritize scheduler work over residual flushes,
  reuse a budget token, dispatch an unbounded batch, or violate software-queue
  round-robin order. A resource defect can leak partial tag maps, release
  scheduler data with the wrong type, mis-order batch rollback, or publish a
  partial scheduler. A helper or fallback defect can expose a boundary symbol
  or move scheduler policy into C.

Native elevator switch state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-elevator-switch-state`.

  Rust directly defines ``elv_register()``, ``elv_unregister()``,
  ``elevator_alloc()``, ``elv_update_nr_hw_queues()``,
  ``elevator_set_default()``, ``elevator_set_none()``,
  ``elv_iosched_store()``, and ``elv_iosched_show()``. Rust owns registry
  lookup and duplicate admission, object initialization, sysfs selection,
  module-reference handoff, the two-stage switch, scheduler publication, old
  and new ownership, rollback, and final release. It also defines three
  unexported internal callbacks used by retained kobject and sysfs metadata.
  C retains request, queue, tag-set, gendisk, elevator, resource, ``io_cq``,
  list, kobject, attribute, and sysfs-entry layouts and registry, lock, bit,
  module, kobject, sysfs, allocator, cache, RCU, output, and diagnostic
  primitives plus complete fallback implementations. This package adds 44
  narrow helpers, three internal callbacks, and 13 Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all eight production entries and three internal callbacks. Their C objects
  define none of those entries or callbacks and retain exactly 44 helpers.
  Fallback, non-direct KASAN, and C-only retain all eight complete
  implementations and no package helper, callback, or control. C-only has no
  Rust migration object. Two entries keep GPL-only exports. The other six
  entries, all callbacks, helpers, and controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass 16 cases at SMP1 and SMP4.
  Auxiliary Fallback, C-only, and KASAN test trees pass six common cases at
  SMP1 and SMP4. The 14 focused runs select 164 cases, pass 157 cases, and
  skip seven expected SMP1 concurrency cases. All 16 startup checks reach
  only the expected missing-root panic. Adjacent ``blk_mq_scheduler_state``,
  ``blk_mq_request_state``, and ``block_request_queue_state`` suites pass
  12 of 12, 8 of 8, and 4 of 4 cases. KASAN, KASAN Native, and the KASAN test
  tree pass strict 2048-byte frame checks with eight byte-identical objects.
  The object audit confirms 64 production-entry instances with 7011 combined
  disassembled instructions, 15 callback instances, 220 helper instances, and
  52 isolated control instances. Every formal ``vmlinux.symvers``
  retains the two selected GPL-only exports. The GPL external module resolves
  both exports and loads with status zero in Production SMP4. Proprietary and
  unexported entry probes are rejected, along with all three callback, 44
  helper, and 13 control probes. Clippy, Rustdoc, focused Sphinx, strict
  checkpatch, ``git diff --check``, and seven negative package gates pass.

  Risk: A registration defect can admit a duplicate name, leak an ``io_cq``
  cache, or retire an RCU-managed cache too early. A switch defect can
  publish a partial scheduler, free old and new resources under the wrong
  owner, or restore queue protection before publication finishes. A show or
  callback defect can violate sysfs lock, dying-state, output, or
  missing-callback order. A helper or fallback defect can expose a boundary
  symbol or move elevator policy into C.

Native request timeout state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-request-timeout-state`.

  Rust directly defines ``__blk_mq_requeue_request()``,
  ``blk_mq_requeue_request()``, ``blk_mq_requeue_work()``,
  ``blk_mq_kick_requeue_list()``, ``blk_mq_delay_kick_requeue_list()``,
  ``blk_mq_rq_timed_out()``, ``blk_mq_req_expired()``,
  ``blk_mq_check_expired()``, ``blk_mq_handle_expired()``,
  ``blk_mq_timeout_work()``, ``blk_abort_request()``,
  ``blk_rq_timeout()``, and ``blk_add_timer()``. Rust owns requeue reset,
  list admission, lock and publication order, work-list selection, failure
  insertion priority, rolling scan admission, earliest-deadline tracking,
  timeout callback interpretation, timer replacement, queue cleanup, abort
  ordering, and timeout clamping. C retains request, queue, hardware-context,
  tag-set, tag-map, list, timer, workqueue, per-CPU reference, and completion
  layouts and list, lock, queue, tag iterator, workqueue, timer, RCU,
  diagnostic, and output primitives plus complete fallback implementations.
  This package adds 52 narrow helpers and seven Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all thirteen production entries. Their C objects define none of the entries
  and retain exactly 52 helpers. Fallback, non-direct KASAN, and C-only retain
  all thirteen complete implementations and no helper or control. C-only has
  no Rust migration object. Three entries keep ordinary exports and
  ``blk_abort_request()`` keeps its GPL-only export. The other nine entries,
  all helpers, and controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass all ten cases at SMP1 and
  SMP4. Auxiliary Fallback, C-only, and KASAN test trees pass all five common
  cases at SMP1 and SMP4. The 14 focused runs select 110 cases, pass 103
  cases, and skip seven expected SMP1 concurrency cases. All 16 startup checks
  reach only the expected missing-root panic. Adjacent
  ``blk_mq_scheduler_state``, ``blk_mq_request_state``, and
  ``block_request_queue_state`` suites pass 12 of 12, 8 of 8, and 4 of 4
  cases. KASAN, KASAN Native, and the KASAN test tree pass strict 2048-byte
  frame checks. Every formal ``vmlinux.symvers`` retains the selected ordinary
  and GPL exports. External-module probes preserve the export classes and
  reject unexported entries, helpers, and controls. Clippy, Rustdoc, focused
  Sphinx, strict checkpatch, ``git diff --check``, and seven negative package
  gates pass.

  Risk: A requeue defect can recover request state before tag and QoS
  accounting, violate queue lock order, or insert into the wrong destination.
  A scan defect can skip an expired request, lose the earliest deadline, call
  a timeout handler twice, or leak a queue reference. A timer or abort defect
  can clear the timeout guard too early, replace the rolling timer with a
  later deadline, or reverse deadline visibility and work publication.

Native block throttle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-block-throttle-state`.

  Rust directly defines ``throtl_pd_alloc()``, ``throtl_pd_init()``,
  ``throtl_pd_online()``, ``throtl_pd_offline()``, ``throtl_pd_free()``,
  ``tg_release()``, ``tg_update_carryover()``, ``tg_conf_updated()``,
  ``blk_throtl_init()``, ``throtl_pending_timer_fn()``,
  ``blk_throtl_dispatch_work_fn()``, ``blk_throtl_cancel_bios()``,
  ``__blk_throtl_bio()``, and ``blk_throtl_exit()``. Rust owns group
  allocation and rollback, lifecycle, inherited-rule state, carryover,
  configuration updates, queue activation and teardown, hierarchical
  service-tree order, BPS and IOPS charging, slice replenishment, dispatch
  timing, timer and work progression, cancellation order, and final release.
  C retains group, policy, service-queue, qnode, bio-list, queue, timer, work,
  and reference layouts and list, tree, lock, RCU, timer, workqueue,
  allocator, bio, time, arithmetic, and diagnostic primitives plus complete
  fallback implementations. This package adds 86 narrow helpers and seven
  Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all fourteen production entries. Their C objects define none of the entries
  and retain exactly 86 helpers. Fallback, non-direct KASAN, and C-only retain
  all fourteen complete implementations and no helper or control. C-only has
  no Rust migration object. Every entry, helper, and control remains
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics in
  changed files. Native, KASAN Native, KCSAN, and PREEMPT_RT pass all ten
  cases at SMP1 and SMP4. Auxiliary Fallback, C-only, and KASAN test trees pass
  all six common cases at SMP1 and SMP4. The 14 focused runs select 116 cases,
  pass 109 cases, and skip seven expected SMP1 concurrency cases. All 16
  startup checks reach only the expected missing-root panic. Adjacent
  ``elevator_switch_state``, ``blk_mq_scheduler_state``,
  ``blk_mq_request_timeout_state``, ``blk_mq_request_state``, and
  ``block_request_queue_state`` suites pass 16 of 16, 12 of 12, 10 of 10,
  8 of 8, and 4 of 4 cases. KASAN, KASAN Native, and the KASAN test tree pass
  strict 2048-byte frame checks with eight byte-identical objects. The object
  audit confirms 112 production-entry instances with 14564 combined
  disassembled instructions, 430 helper instances with 10760 instructions,
  and 28 isolated control instances with 485 instructions. Formal
  ``vmlinux.symvers`` files retain no selected package export. External-module
  probes reject all entries, helpers, and controls. Clippy, Rustdoc, focused
  Sphinx, strict checkpatch, ``git diff --check``, and seven negative package
  gates pass.

  Risk: A lifecycle defect can leak a qnode reference, free a group before
  its timer stops, or reuse throttle data after activation failure. A tree or
  queue defect can break round-robin fairness, dispatch the wrong direction,
  or corrupt the pending tree. A rate defect can apply the wrong carryover
  sign, mismatch overflow semantics, overcharge a limit, or resume too early.
  A cancellation or helper defect can release a bio before removal, move
  policy into C, or expose an unexported symbol.

Native gendisk lifecycle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-gendisk-lifecycle-state`.

  Rust directly defines ``__alloc_disk_node()``, ``__blk_alloc_disk()``,
  ``add_disk_final()``, ``__add_disk()``, ``add_disk_fwnode()``,
  ``device_add_disk()``, ``blk_report_disk_dead()``,
  ``__blk_mark_disk_dead()``, ``blk_mark_disk_dead()``,
  ``__del_gendisk()``, ``disable_elv_switch()``, ``del_gendisk()``,
  ``disk_release()``, and ``put_disk()``. Rust owns disk allocation and
  rollback order, device-number publication, registration rollback,
  hidden-device handling, death admission, partition reporting, removal
  ordering, queue drain and freeze decisions, elevator-switch serialization,
  queue ownership cleanup, reference release, and final release.
  C retains gendisk, block-device, queue, device, backing-device, kobject,
  and xarray layouts and allocation, reference, xarray, lock, device-model,
  sysfs, backing-device, block, callback, and diagnostic primitives plus
  complete fallback implementations. This package adds 106 narrow helpers
  and seven Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all fourteen production entries. Their C objects define none of the entries
  and retain exactly 106 helpers. Fallback, non-direct KASAN, and C-only
  retain all fourteen complete implementations and no helper or control.
  C-only has no Rust migration object. Four entries keep ordinary exports,
  two entries keep GPL-only exports, and the other eight entries, all
  helpers, and all controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass nine cases at SMP4 and
  eight cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and
  KASAN test trees pass seven cases at SMP4 and six cases with one expected
  skip at SMP1. The 14 focused runs select 114 cases, pass 107, and skip the
  seven expected SMP1 concurrency cases. All 16 startup checks reach only the
  expected missing-root panic. Adjacent ``elevator_switch_state``,
  ``blk_mq_scheduler_state``, ``blk_mq_request_timeout_state``,
  ``blk_mq_request_state``, and ``block_request_queue_state`` pass 16, 12,
  10, 8, and 4 cases. KASAN, KASAN Native, and the KASAN test tree pass strict
  2048-byte frame checks with eight byte-identical objects. The object audit
  confirms 112 entry instances with 6256 disassembled instructions, 530
  helper instances with 5129 instructions, and 28 isolated control instances
  with 605 instructions. Every formal ``vmlinux.symvers`` preserves four
  ordinary and two GPL-only exports. Eighteen external-module probes preserve
  those classes and reject eight unexported entries, all 106 helpers, and all
  seven controls. Clippy, Rustdoc, focused Sphinx, strict checkpatch,
  ``git diff --check``, and seven negative package gates pass.

  Risk: An allocation or registration defect can leak a queue or bdi
  reference, destroy a partially initialized xarray, publish an extended
  minor before rollback, or leave a device registered after failure. A death
  or removal defect can violate open-mutex reporting order, start drain
  twice, reverse backing-device and queue cleanup, or release a queue
  kobject early. A final-release or helper defect can invoke ``free_disk``
  for an unregistered disk, double-drop a queue reference, free the disk
  before its block device, change an export class, or move policy into C.

Native component framework state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-component-framework-state`.

  Rust directly defines ``component_compare_of()``,
  ``component_release_of()``, ``component_compare_dev()``,
  ``component_compare_dev_name()``, ``component_match_add_release()``,
  ``component_match_add_typed()``, ``component_master_add_with_match()``,
  ``component_master_del()``, ``component_master_is_bound()``,
  ``component_unbind_all()``, ``component_bind_all()``,
  ``component_add_typed()``, ``component_add()``, and ``component_del()``.
  Rust owns match allocation, growth, callbacks, and array release, aggregate
  and component publication, lookup, duplicate admission, devres group
  ordering, aggregate bring-up, forward bind, reverse unbind, partial-bind
  rollback, forced removal, and final release. C retains aggregate, component,
  match, and match-array layouts; entity lists; the recursive mutex; and
  allocator, devres, device-model, callback, debugfs, logging, and export
  primitives plus complete fallback implementations. This package adds 49
  narrow helpers, one fixed unexported callback, and seven Rust KUnit
  controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all fourteen production entries. Their C objects define none of the entries
  and retain exactly 49 helpers. Fallback, non-direct KASAN, and C-only retain
  all fourteen complete implementations and no helper or control. C-only has
  no Rust migration object. Two entries keep ordinary exports, twelve keep
  GPL-only exports, and all helpers, controls, and the callback remain
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without diagnostics. Native,
  KASAN Native, KCSAN, and PREEMPT_RT pass nine cases at SMP4 and eight cases
  with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN test
  trees pass seven cases at SMP4 and six cases with one expected skip at SMP1.
  The 14 focused runs select 114 cases, pass 107, and skip the seven expected
  SMP1 concurrency cases. All 16 startup checks reach only the expected
  missing-root panic. Adjacent ``driver_probe_state``, ``device_link_state``,
  and ``deferred_probe_state`` pass 8, 12, and 13 cases. Strict 2048-byte
  stack-frame checks pass and restored objects match their baselines byte for
  byte. The object audit confirms 112 entry instances with 7161 disassembled
  instructions, 245 helper instances with 2789 instructions, 28 isolated
  control instances with 509 instructions, and five callback instances with
  148 instructions. Every formal ``vmlinux.symvers`` preserves two ordinary
  and twelve GPL-only exports. Twenty-one external-module probes preserve
  those classes, allow proprietary use of both ordinary exports, and reject
  the callback, all 49 helpers, and all seven controls. Clippy, Rustdoc,
  focused Sphinx, strict checkpatch, ``git diff --check``, and seven negative
  package gates pass.

  Risk: An allocation or publication defect can retain an unreachable
  component in a match, expose an incomplete aggregate, or leak a devres
  group. A lookup or duplicate defect can attach one component to the wrong
  aggregate or skip a required component. A bind or rollback defect can leave
  an aggregate bound after partial failure or invoke an unbind callback for an
  unbound component. A removal or helper defect can remove a component while
  its aggregate remains bound, free a component before match detachment,
  change an export class, expose the callback or helpers, or move ordering
  policy into C.

Native generic power-domain state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-power-domain-state`.

  Rust directly defines ``pm_genpd_add_device()``,
  ``pm_genpd_remove_device()``, ``pm_genpd_add_subdomain()``,
  ``pm_genpd_remove_subdomain()``, ``pm_genpd_remove()``,
  ``dev_pm_genpd_set_next_wakeup()``, ``dev_pm_genpd_get_next_hrtimer()``,
  ``dev_pm_genpd_synced_poweroff()``, ``dev_pm_genpd_set_hwmode()``,
  ``dev_pm_genpd_get_hwmode()``, ``dev_pm_genpd_rpm_always_on()``,
  ``dev_pm_genpd_is_on()``, ``dev_pm_genpd_suspend()``, and
  ``dev_pm_genpd_resume()``. Rust owns device admission and rollback, CPU-mask
  propagation, subdomain linkage, hierarchy cleanup, hardware-mode cache
  retention, wakeup and runtime always-on state, counters, and synchronous
  suspend and resume ordering. C retains shared power-domain layouts, lock
  selection, lists, atomics, allocator, QoS and OPP calls, callbacks, debugfs,
  workqueues, logging, and complete fallback implementations. This package
  adds 55 narrow helpers, seven fixed internal Rust bridges, seven Rust KUnit
  controls, and one unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all fourteen production entries. Their C objects define none of the entries
  and retain exactly 55 helpers. Fallback, non-direct KASAN, and C-only retain
  all fourteen complete implementations and no helper, bridge, or control.
  C-only has no Rust migration object. All fourteen entries keep GPL-only
  exports, and every helper, bridge, control, and KUnit bridge remains
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass ten cases at SMP4 and nine
  cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
  test trees pass eight cases at SMP4 and seven cases with one expected skip
  at SMP1. The 14 focused runs select 128 cases, pass 121, and skip the seven
  expected SMP1 concurrency cases. All 16 startup checks reach only the
  expected missing-root panic. Adjacent driver-core suites pass 70 cases.
  Strict 2048-byte stack-frame checks pass and restored objects match their
  baselines byte for byte. The object audit confirms 112 entry instances with
  7311 disassembled instructions, 275 helper instances with 4343
  instructions, 28 isolated control instances with 505 instructions, 35
  isolated bridge instances with 409 instructions, and four isolated KUnit C
  bridge instances with 89 instructions. Every formal ``vmlinux.symvers``
  preserves fourteen GPL-only exports and no ordinary, helper, bridge,
  control, or KUnit bridge export. Twenty-one external-module probes preserve
  those classes, reject proprietary use, and reject the unexported symbols.
  Clippy, Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``,
  and seven negative package gates pass.

  Risk: An admission or removal defect can publish device state before attach
  or QoS completion, retain a CPU bit, free a domain with a provider, device,
  or child link, remove a busy subdomain, or leak a link endpoint. A hardware
  or synchronous defect can publish a new cache after failed callback work,
  lock parent and child domains in the wrong order, change status before
  counts permit it, or expose a partially powered hierarchy. A helper or
  boundary defect can move rollback policy into C, change an export class, or
  expose a helper, bridge, or control.

Native device uevent state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-device-uevent-state`.

  Rust directly defines ``kobject_uevent_env()``, ``kobject_uevent()``,
  ``kobject_synth_uevent()``, ``dev_uevent_filter()``, ``dev_uevent_name()``,
  and ``dev_uevent()``. Rust owns kset lookup, suppression and filtering,
  subsystem selection, environment assembly, caller variables, add and
  remove flags, modalias removal, sequence publication, network and
  usermode-helper selection, synthetic parsing, device callback order, and
  cleanup. C retains shared layouts and field access, allocation, variadic
  formatting, raw state and atomics, namespace lookup, delivery,
  device-model and callback ABI, OF dispatch, logging, and complete fallback
  implementations. This package adds 83 narrow helpers, nine Rust KUnit
  controls, and two unexported KUnit-only C bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all six production entries. Their C objects define none of the entries and
  retain exactly 83 helpers. Fallback, non-direct KASAN, and C-only retain
  all six complete implementations and no helper, control, or KUnit bridge.
  C-only has no Rust migration object. The two public kobject entries keep
  GPL-only exports, the other four entries remain unexported, and every
  helper, control, and KUnit bridge remains unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass ten cases at SMP4 and nine
  cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
  test trees pass eight cases at SMP4 and seven cases with one expected skip
  at SMP1. The 14 focused runs select 128 cases, pass 121, and skip the seven
  expected SMP1 concurrency cases. All 16 startup checks reach only the
  expected missing-root panic. Adjacent driver-core suites pass 70 cases.
  Strict 2048-byte stack-frame checks pass and restored objects match their
  baselines byte for byte. The object audit confirms 48 entry instances with
  5839 disassembled instructions, 415 helper instances with 3990
  instructions, 36 isolated control instances with 513 instructions, and
  eight KUnit-only C bridge instances with 29 instructions. Every formal
  ``vmlinux.symvers`` preserves two GPL-only exports and no ordinary,
  helper, control, or KUnit bridge export. Twenty-one external-module probes
  preserve those classes, allow GPL modules to resolve both GPL-only entries,
  reject proprietary use, and reject the four unexported entries, all 83
  helpers, and all nine controls. Clippy, Rustdoc, focused Sphinx, strict
  checkpatch, ``git diff --check``, and seven negative package gates pass.

  Risk: A kset, filtering, assembly, parsing, or cleanup defect can publish a
  dropped event, change field order, omit caller data, publish add or
  sequence state before a stopped gate, accept malformed synthetic input, or
  leak a temporary environment. A delivery or callback defect can select the
  wrong network target, enter the helper for a non-initial namespace,
  double-free transferred state, skip the retained driver lock, reorder
  device callbacks, or omit OF data. A boundary defect can change an export
  class, expose private symbols, incomplete the C fallback, or move policy
  into C.

Native firmware loader state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-firmware-load-state`.

  Rust directly defines 30 firmware-loader state entries. Rust owns request
  initialization, state writes and wait-result selection, duplicate lookup,
  reference publication, final release order, assignment rollback, batched
  and pending abort propagation, fallback policy, usermode-helper lock order,
  sysfs publication and cleanup, and timeout restoration. C retains shared
  layouts and field access, locking, completion waits, lists, references,
  allocation, payload release, filesystem and device-model operations,
  usermode-helper calls, security callbacks, logging, and complete fallback
  implementations. This package adds 79 narrow helpers, eight Rust KUnit
  controls, and ten unexported KUnit-only C bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 30 entries. Their C objects define none of the entries and retain
  exactly 79 helpers. Fallback, non-direct KASAN, and C-only retain all 30
  complete implementations and no helper, control, or KUnit bridge. C-only
  has no Rust migration object. All 30 entries, 79 helpers, eight controls,
  and ten KUnit bridges remain unexported, and every formal
  ``vmlinux.symvers`` contains no package export.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass eleven cases at SMP4 and
  ten cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and
  KASAN test trees pass nine cases at SMP4 and eight cases with one expected
  skip at SMP1. The 14 focused runs select 142 cases, pass 135, and skip the
  seven expected SMP1 concurrency cases. All 16 startup checks reach only the
  expected missing-root panic. Adjacent firmware and driver-core suites pass.
  Strict 2048-byte stack-frame checks pass and restored objects match their
  baselines byte for byte. The object audit confirms 240 entry instances with
  7911 instructions, 395 helper instances with 3612 instructions, 32 isolated
  control instances with 540 instructions, and 40 KUnit-only C bridge
  instances with 352 instructions. Twenty-four external-module probes reject
  package symbols in Native, Fallback, and Production. Clippy, Rustdoc,
  focused Sphinx, strict checkpatch, ``git diff --check``, and seven negative
  package gates pass.

  Risk: A state, wait, lookup, reference, release, assignment, abort,
  fallback, or cleanup defect can publish state early, batch a partial
  request, leak or double-release an object, unlock a spinlock, abort the
  wrong pending group, leave a request linked, retain the usermode-helper
  lock, delete an unpublished device, publish uevent data while suppressed,
  select the wrong timeout, or return a wrong wait or fallback result. A
  boundary defect can expose a private symbol, omit a complete C fallback
  body, or move policy into C.

Native device attribute-group state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-device-attribute-group-state`.

  Rust directly defines 19 sysfs and device attribute-group entries. Rust
  owns visibility selection, regular and binary admission, permission
  masking, ordered file creation, update replacement, named directory
  publication and removal, batch and merge rollback, device group and special
  attribute order, managed-resource ownership, and final release. C retains
  shared layouts and callback ABI, ownership lookup, kernfs and sysfs file
  primitives, allocation and references, ACPI physical-location acquisition,
  diagnostics, and complete fallback implementations. This package adds 51
  narrow helpers, eight Rust KUnit controls, and one unexported KUnit-only C
  bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 19 entries. Their C objects define none of the entries and retain
  exactly 51 helpers. Fallback, non-direct KASAN, and C-only retain all 19
  complete implementations and no helper, control, or KUnit bridge. C-only
  has no Rust migration object. Eleven public entries remain GPL-only. Eight
  internal entries, 51 helpers, eight controls, and the bridge remain
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass ten cases at SMP4 and nine
  cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
  test trees pass eight cases at SMP4 and seven cases with one expected skip
  at SMP1. The 14 focused runs select 128 cases, pass 121, and skip the seven
  expected SMP1 concurrency cases. All 16 startup checks reach only the
  expected missing-root panic. Adjacent driver-core, sysfs, PM runtime,
  devres, QoS, and device uevent suites pass 80 cases. Strict 2048-byte
  stack-frame checks pass and restored objects match their baselines byte for
  byte. The object audit confirms 209 entry instances with 17085
  instructions, 255 helper instances with 2019 instructions, 32 isolated
  control instances with 286 instructions, and seven KUnit-only C bridge
  instances with 22 instructions. Every formal ``vmlinux.symvers`` preserves
  eleven GPL-only exports and no internal package export. Thirty
  external-module probes preserve those classes, allow GPL modules to resolve
  all 11 public entries, reject proprietary use, and reject all eight
  internal entries, 51 helpers, eight controls, and one bridge. Clippy,
  Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``, and seven
  negative package gates pass.

  Risk: A visibility, callback-index, update, or permission defect can expose
  or omit the wrong file or directory. An order or rollback defect can leave
  a partial group, retain a merged file, remove a preceding group in the
  wrong order, leak a kernfs reference, publish device type groups before
  class groups, remove a special file that was never added, or leak or
  double-free physical-location and devres state. A boundary defect can
  export an internal symbol, drop a GPL class, break the inline module
  wrapper, or leave C fallback incomplete.

Native driver asynchronous-probe state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-driver-async-probe-state`.

  Rust directly defines ten asynchronous-probe state entries. Rust owns
  boot-option policy, driver admission, synchronous-first and
  asynchronous-second scans, driver-side async-slot admission, occupied and
  stale-device rejection, scheduling-failure retry, extra device-reference
  ownership, completion order, subsystem-reference lifetime, and device-lock
  release. C retains shared layouts and field access, device and parent
  locks, references, bus iteration, match and probe callbacks, deferred
  admission, runtime PM, asynchronous scheduling, diagnostics, and complete
  fallback implementations. This package adds 42 narrow helpers, eight Rust
  KUnit controls, and one unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all ten entries. Their C objects define none of the entries and retain
  exactly 42 helpers. Fallback, non-direct KASAN, and C-only retain all ten
  complete implementations and no helper, control, or KUnit bridge. C-only
  has no Rust migration object. Both public entries remain GPL-only. Eight
  internal entries, 42 helpers, eight controls, and the bridge remain
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass 11 cases at SMP4 and ten
  cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
  test trees pass nine cases at SMP4 and eight cases with one expected skip
  at SMP1. The 14 focused runs select 142 cases, pass 135, and skip the seven
  expected SMP1 concurrency cases. Two additional KCSAN rounds and one RT
  repeat pass 33 cases. All 16 startup checks reach only the expected
  missing-root panic. Adjacent driver-core, component, probe, device-link,
  deferred-probe, attribute-group, and lifecycle suites pass 67 cases.
  Strict 2048-byte stack-frame checks pass and restored objects match their
  baselines byte for byte. The object audit confirms 110 entry instances
  with 7519 instructions, 210 helper instances with 1819 instructions, 32
  isolated control instances with 249 instructions, and seven KUnit-only C
  bridge instances with 673 instructions. Thirty external-module probes
  allow GPL modules to resolve ``device_attach()`` and ``driver_attach()``,
  reject proprietary use, and reject both GPL and proprietary modules for
  every internal entry, 42 helpers, eight controls, and one bridge. Clippy,
  Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``, and seven
  negative package gates pass.

  Risk: A policy, scan, slot, reference, completion, or boundary defect can
  admit or probe the wrong driver, skip a synchronous retry, overwrite an
  async slot, schedule after rejected admission, retain the device lock,
  leak or double-release a device, runtime-PM, scheduler, or subsystem
  reference, probe a stale device, reorder completion, expose a private
  symbol, or leave C fallback incomplete.

Native epoll watch state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-epoll-watch-state`.

  Rust directly defines ten eventpoll watch state entries. Rust owns
  descriptor transaction ordering, duplicate and missing lookup, ADD, DEL,
  and MOD selection, exclusive-watch validation, eventmask expansion, quota
  and attachment rollback, wait-hook installation, initial and modified
  readiness publication, wakeup-source lifetime, single-item removal,
  watched-file close loops, callback quiescence before tree removal,
  eventpoll close ordering, final-reference decisions, and final release.
  C retains shared layouts, descriptor and poll callback ABI, nested-topology
  and reverse-path checks, RB-tree and list primitives, locks, sequence,
  reference, RCU, allocator, waitqueue, wakeup-source, PM, diagnostics, and
  complete fallback implementations. This package adds 61 narrow helpers,
  four Rust KUnit controls, and one unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all ten entries. Their C objects define none of the entries and retain
  exactly 61 helpers. Fallback, non-direct KASAN, and C-only retain all ten
  complete implementations and no helper, control, or KUnit bridge. C-only
  has no Rust migration object. All ten entries, 61 helpers, four controls,
  and the bridge remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases at SMP4 and
  seven cases plus one expected skip at SMP1. Auxiliary Fallback-test,
  C-only-test, and KASAN-test pass six cases at SMP4 and five cases plus one
  expected skip at SMP1. The 14 focused runs select 100 cases, pass 93, and
  skip the seven expected SMP1 concurrency cases. Five adjacent suites pass
  36 cases. All 16 startup checks reach only the expected missing-root panic.
  KASAN, KASAN Native, and KASAN-test pass strict 2048-byte stack-frame checks,
  and rebuilt objects match default-frame objects byte for byte. The object
  audit confirms 80 entry instances with 9736 instructions, 305 helper
  instances with 6695 instructions, 16 Rust control instances with 173
  instructions, and four KUnit-only C bridge instances with 752 instructions.
  Twenty-four external-module probes reject GPL and proprietary access to
  every entry, helper, control, and bridge. Clippy, Rustdoc, focused Sphinx,
  strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
  negative package gates pass.

  Risk: A transaction, insertion, modification, removal, close, reference, or
  boundary defect can accept duplicate state, skip required validation,
  publish before attachment, retain quota or a reverse link, invert callback
  and tree teardown, lose a file or eventpoll reference, free before RCU
  readers, expose a private symbol, or leave Fallback incomplete.

Native usermode-helper state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-usermode-helper-state`.

  Rust directly defines sixteen usermode-helper state entries. Rust owns
  request setup and field order, static-path and empty-path admission,
  running-helper accounting, disable-depth publication and timeout rollback,
  read-lock retry and timeout retention, wait-mode selection, completion
  ownership, killable recovery, work dispatch, synchronous process waiting,
  asynchronous signal, umask, nice, credential, init-callback, initramfs,
  exec, result, and exit order, final request cleanup, and monotonic
  capability-mask intersection. C retains shared layouts, allocation and
  callback ABI, workqueue, task, signal, wait, credential, exec, exit, lock,
  completion, atomic, wakeup, sysctl, static-path, diagnostics, export, and
  early-init registration boundaries plus complete fallback implementations.
  This package adds 58 narrow helpers, four Rust KUnit controls, and one
  unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all sixteen entries. Their C objects define none of the entries and retain
  exactly 58 helpers. Fallback, non-direct KASAN, and C-only retain all
  sixteen complete implementations and no helper, control, or KUnit bridge.
  C-only has no Rust migration object. Three public request entries remain
  ordinary exports, three public read-lock entries remain GPL-only, and ten
  internal entries, 58 helpers, four controls, and the bridge remain
  unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without diagnostics. The
  four Rust KUnit classes pass eight cases at SMP4 and seven cases plus one
  expected skip at SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test
  pass six cases at SMP4 and five cases plus one expected skip at SMP1. The
  14 focused runs select 100 cases, pass 93, and skip the seven expected SMP1
  concurrency cases. Four adjacent suites pass 43 cases on Native SMP4. All
  16 formal startup checks reach only the expected missing-root panic, and
  KASAN, KASAN Native, and KASAN-test pass strict 2048-byte frame checks with
  byte-identical object restore. The object audit confirms 128 entry
  instances, 290 helper instances, 16 Rust controls, and four bridges.
  Thirty-six external-module ABI probes preserve the ordinary and GPL-only
  exports and reject every internal, helper, control, and bridge symbol.

  Risk: A setup, admission, dispatch, credential, wait, completion, lock, or
  capability defect can lose or double-free a request, invert publication or
  cleanup order, hang a waiter or helper disable, admit after disable, leak a
  callback or credential, skip an initramfs or signal boundary, change an
  export class, expose a private symbol, or leave C fallback incomplete.

Native key lifecycle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-key-lifecycle-state`.

  Rust directly defines thirteen key lifecycle entries. Rust owns quota
  reservation and rollback, serial-tree lookup and reference admission,
  preparse and type-callback order, construction serialization, positive and
  negative state publication, keyring restriction and edit commit order,
  notification, authorization invalidation, expiry and GC scheduling,
  create/update selection, update publication, timeout, revocation,
  invalidation, generic payload transfer, final reference accounting, and
  final graveyard cleanup. C retains shared randomized layouts, allocation
  and type registry, keyring edits, callbacks, LSM hooks, locks, trees,
  references, GC scan and reaping, export metadata, diagnostics, and complete
  fallback implementations. This package adds 94 narrow helpers and five Rust
  KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all thirteen entries. Their C objects define none of the entries and retain
  exactly 94 helpers. Fallback, non-direct KASAN, and C-only retain all
  thirteen complete implementations and no helper or control. C-only has no
  Rust migration object. Eleven entries remain ordinary exports,
  ``key_set_timeout()`` remains GPL-only, and ``key_gc_unused_keys()``,
  ninety-four helpers, and five controls remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases at SMP4 and
  seven cases plus one expected skip at SMP1. Auxiliary Fallback-test,
  C-only-test, and KASAN-test pass seven cases at SMP4 and six cases plus one
  expected skip at SMP1. The 14 focused runs select 106 cases, pass 99, and
  skip the seven expected SMP1 concurrency cases. Four adjacent suites pass
  42 cases on Native SMP4. All 16 startup checks reach only the expected
  missing-root panic. KASAN, KASAN Native, and KASAN-test pass strict
  2048-byte stack-frame checks, and rebuilt objects match default-frame
  objects byte for byte. The object audit confirms 104 entry instances with
  6739 instructions, 470 helper instances with 4753 instructions, 20 Rust
  controls with 290 instructions, and four focused KUnit object instances with
  29032 instructions. Thirty-six external-module probes preserve the eleven
  ordinary, one GPL-only, and three retained ordinary exports, and reject
  both license classes for one internal entry, 94 helpers, and five controls.
  Clippy, Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``,
  commit-email checkpatch, and seven negative package gates pass.

  Risk: A quota, lookup, construction, update, timeout, revocation,
  invalidation, generic-payload, reference, GC, or boundary defect can publish
  state or length early, accept an overflow, leak or double-free preparse or
  payload ownership, commit a restricted link, move a revocation time, return
  a key user too early, free a live key, change an export class, expose a
  private symbol, or leave Fallback incomplete.

Native BPF program reference state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-bpf-program-ref-state`.

  Rust directly defines nineteen BPF program reference and release entries.
  Rust owns bulk reference arithmetic, zero-to-one acquisition, fd validation
  and type/offload admission, stable ID lookup and dead-entry retry,
  final-reference accounting, hardirq and IRQ-disabled deferral, unload
  observation and ID retirement, metadata release, RCU grace-period mode
  selection, program-free scheduling, destination-program and token release,
  final auxiliary and JIT cleanup, and allocation release. C retains shared
  program and callback layouts, allocation, IDR and fd publication, the file
  operations ABI, runtime and JIT selection, map, BTF, module, security, perf,
  cgroup, struct-ops, device, stream, callchain, trampoline, atomic, lock, IRQ,
  RCU, workqueue, allocator, per-CPU, diagnostics, export metadata, and
  complete fallback boundaries. This package adds 75 narrow helpers, five Rust
  KUnit controls, and one unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all nineteen entries. Their C objects define none of the entries and retain
  exactly 75 helpers. Fallback, non-direct KASAN, and C-only retain all
  nineteen complete implementations and no helper, control, or KUnit bridge.
  C-only has no Rust migration object. Seven entries remain GPL-only exports,
  twelve entries remain unexported, one retained entry remains an ordinary
  export, and two retained entries remain GPL-only exports. The 75 helpers,
  five controls, KUnit bridge, and internal entries remain unexported.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass eight cases at
  SMP4 and seven cases plus one expected skip at SMP1. Auxiliary
  Fallback-test, C-only-test, and KASAN-test pass six cases at SMP4 and five
  cases plus one expected skip at SMP1. The 14 focused runs select 100 cases,
  pass 93, and skip the seven expected SMP1 concurrency cases. Four adjacent
  suites pass 25 cases on Native SMP4. All 16 startup checks reach only the
  expected missing-root panic. KASAN, KASAN Native, and KASAN-test pass strict
  2048-byte stack-frame checks for eleven objects, and rebuilt objects match
  default-frame objects byte for byte. The object audit confirms 152 entry
  instances with 5960 instructions, 375 helper instances with 3567
  instructions, 20 Rust controls with 290 instructions, and four focused KUnit
  object instances with 25701 instructions. Thirty-six external-module probes
  preserve the export classes and reject both license classes for twelve
  internal entries, 75 helpers, five controls, and the KUnit bridge. Clippy,
  Rustdoc, focused Sphinx, changed-hunk clang-format, strict checkpatch,
  ``git diff --check``, commit-email checkpatch, and seven negative package
  gates pass.

  Risk: A reference, fd, admission, lookup, final-put, grace-period, free, or
  boundary defect can race zero-to-one acquisition, return a dead program,
  leak an fd handle, bypass type or offload policy, retain the IDR lock,
  remove an ID early, lose hardirq deferral, select the wrong RCU mode,
  release protected metadata or owned state in the wrong order, change an
  export class, expose a private symbol, retain a C tail-call adapter, move
  owned policy into C, or leave Fallback incomplete.

Native BPF map lifecycle state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-bpf-map-lifecycle-state`.

  Rust directly defines thirteen BPF map reference and final-release entries.
  Rust owns map and user reference arithmetic, zero-to-one admission, fd
  validation and temporary-handle release, IDR iteration and retry,
  user-reference callback selection, final-put deferral, sleepable-reference
  observation, RCU grace-period mode selection, work scheduling, release
  callback order, security and accounting teardown order, and final map
  cleanup. C retains shared map and callback layouts, map and ID allocation,
  IDR and fd publication, the file-operations ABI, map-specific callbacks,
  security, memcg, owner, BTF, exclusion-hash, atomic, lock, RCU, workqueue,
  migration, allocator, diagnostics, export metadata, and complete fallback
  boundaries. This package adds 44 narrow helpers, five Rust KUnit controls,
  and one unexported KUnit-only C bridge.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all thirteen entries. Their C objects define none of the entries and retain
  exactly 44 helpers. Fallback, non-direct KASAN, and C-only retain all
  thirteen complete implementations and no helper or Rust control. C-only has
  no Rust migration object. Four entries remain GPL-only exports,
  ``bpf_map_get()`` remains an ordinary export with its ``BPF_INTERNAL``
  namespace restriction, and eight entries remain unexported. All 44 helpers,
  five controls, the KUnit bridge, and internal entries remain unexported.

  Test: Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass
  without compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT
  with lockdep pass eight cases at SMP4 and seven cases plus one expected skip
  at SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases
  at SMP4 and five cases plus one expected skip at SMP1. The 14 focused runs
  select 100 cases, pass 93, and skip the seven expected SMP1 concurrency
  cases. Four adjacent suites pass 28 cases on SMP4. All 16 startup checks
  reach only the expected missing-root panic. KASAN, KASAN Native, and
  KASAN-test pass strict 2048-byte stack-frame checks for eight objects, and
  rebuilt objects match default-frame objects byte for byte. The object audit
  confirms 104 entry instances with 3122 instructions, 220 helper instances
  with 2124 instructions, 20 Rust controls with 266 instructions, and four
  focused KUnit object instances with 17554 instructions. Thirty-six
  external-module probes preserve the GPL-only and namespace export contracts
  and reject both license classes for eight internal entries, 44 helpers, five
  controls, and the KUnit bridge. Clippy, Rustdoc, focused Sphinx,
  changed-hunk clang-format, strict checkpatch, ``git diff --check``,
  commit-email checkpatch, and seven negative package gates pass.

  Risk: A reference, fd, admission, IDR, final-put, grace-period, callback, or
  cleanup defect can race zero-to-one acquisition, return a dead map, leak an
  fd handle, retain the IDR lock, remove an ID early, select the wrong
  grace-period mode, release security, memcg, owner, exclusion-hash,
  map-specific, BTF-record, BTF, or allocation state too early, change an
  export class, omit the ``BPF_INTERNAL`` namespace restriction, expose a
  private symbol, retain a C tail-call adapter, move owned policy into C, or
  leave Fallback incomplete.

Native audit rule state
  Status: ``migrated``.

  Evidence: :doc:`native-wave7-audit-rule-state`.

  Rust directly defines five unexported audit rule mutation, deletion,
  duplication, LSM-refresh, and RCU-release entries. Rust owns rule-data
  validation, field conversion admission, equality and lookup policy, list
  and priority ordering, duplicate rejection, watch, tree, and executable
  publication, deletion synchronization, duplication rollback, LSM
  replacement or retirement, rule and legacy signal accounting, and final
  release order. C retains shared audit layouts, allocation and storage
  release, mutex and RCU primitives, string unpacking, UID and GID conversion,
  LSM callbacks, watch and tree ownership, executable marks, classification
  tables, diagnostics, standalone rule-list query and netlink presentation,
  runtime filtering, and complete fallback boundaries. This package adds 63
  narrow helpers, five Rust KUnit controls, and 17 unexported KUnit-only C
  bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all five entries. Their C objects define none of the entries and retain
  exactly 63 helpers. Fallback, non-direct KASAN, and C-only retain all five
  complete implementations and no helper or Rust control. C-only has no Rust
  migration object. All five entries remain unexported. All 63 helpers, five
  controls, 17 KUnit bridges, and retained query, classification, and filter
  entries remain unexported.

  Test: Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass
  without compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT
  with lockdep pass eight cases at SMP4 and seven cases plus one expected skip
  at SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases
  at SMP4 and five cases plus one expected skip at SMP1. The 14 focused runs
  select 100 cases, pass 93, and skip the seven expected SMP1 concurrency
  cases. Four adjacent suites pass 28 cases on SMP4. All 16 startup checks
  reach only the expected missing-root panic. KASAN, KASAN Native, and
  KASAN-test pass strict 2048-byte stack-frame checks for eight objects, and
  rebuilt objects match default-frame objects byte for byte. The object audit
  confirms 40 entry instances with 6209 instructions, 315 helper instances
  with 4004 instructions, 20 Rust controls with 286 instructions, 68 KUnit
  bridge instances with 1354 instructions, and four focused KUnit object
  instances with 41947 instructions. Twenty-four external-module probes reject
  both license classes for five entries, 63 helpers, five controls, and 17
  KUnit bridges. Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format,
  strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
  negative package gates pass.

  Risk: A construction, lookup, ordering, deletion, update, or release defect
  can accept an invalid field, duplicate a key, publish the wrong priority or
  list order, race an RCU reader, retain ``audit_filter_mutex``, detach watch,
  tree, or executable ownership incorrectly, miscount legacy signal classes,
  leak temporary state, release owned state too early, expose a private
  symbol, retain a C tail-call adapter, move owned policy into C, make direct
  Rust and C validation inconsistent, or leave Fallback incomplete.

Native netlink port state
-------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave7-netlink-port-state`.

  Rust directly defines five unexported netlink port membership, namespace
  lookup, destination acquisition, automatic allocation, and retirement
  entries. Rust owns bound and duplicate admission, hash publication and
  visibility order, socket-reference acquisition and rollback, RCU lookup
  scope, connected-destination policy, negative rover selection and retry,
  removal order, and listener and generic destructing accounting. C retains
  shared socket and table layouts, rhashtable callbacks and operations, table
  and socket locks, RCU and reference primitives, listener and multicast
  storage, generic-netlink accounting, socket and module lifecycles, existing
  export metadata, and complete fallback boundaries. This package adds 29
  narrow helpers, five Rust KUnit controls, and 16 unexported KUnit-only C
  bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all five entries. Their C objects define none of the entries and retain
  exactly 29 helpers. Fallback, non-direct KASAN, and C-only retain all five
  complete implementations and no helper or Rust control. C-only has no Rust
  migration object. All five entries remain unexported. The 29 helpers, five
  controls, 16 KUnit bridges, and retained C ports remain unexported. Existing
  ``nl_table`` and ``nl_table_lock`` exports retain their GPL-only class.

  Test: Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics.
  Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass eight cases at
  SMP4 and seven cases plus one expected skip at SMP1. Auxiliary Fallback-test,
  C-only-test, and KASAN-test pass six cases at SMP4 and five cases plus one
  expected skip at SMP1. The 14 focused runs select 100 cases, pass 93, and
  skip the seven expected SMP1 concurrency cases. Four adjacent suites pass
  33 cases on SMP4. All 16 startup checks reach only the expected missing-root
  panic. KASAN, KASAN Native, and KASAN-test pass strict 2048-byte stack-frame
  checks for eight objects, and rebuilt objects match default-frame objects
  byte for byte. The object audit confirms 40 entry instances with 4521
  instructions, 145 helper instances with 4630 instructions, 20 Rust controls
  with 262 instructions, 64 KUnit bridges with 1230 instructions, and four
  focused KUnit object instances with 20173 instructions. Twenty-four
  external-module probes reject both license classes for five internal
  entries, 29 helpers, five controls, and 16 KUnit bridges; six additional
  probes preserve ``nl_table`` and ``nl_table_lock`` as GPL-only exports.
  Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format, strict
  checkpatch, ``git diff --check``, commit-email checkpatch, and seven negative
  package gates pass.

  Risk: An admission or insertion defect can publish an unbound or duplicate
  port, leak or double-release a socket reference, expose a hash entry before
  publication completion, retain socket locking, mistranslate a duplicate or
  backend error, or race an RCU lookup reader. A lookup, destination,
  automatic-binding, or removal defect can hold the wrong namespace or
  protocol, accept a rejected connected destination, misorder the negative
  rover, loop after exhaustion, leak the hash reference, update listeners
  incorrectly, or release the table writer lock early. A boundary defect can
  expose a private symbol, change an existing GPL-only export class, retain a
  C tail-call adapter, move owned policy into C, or leave Fallback incomplete.

Native io_uring submission state
--------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave7-io-uring-submission-state`.

  Rust directly defines thirteen unexported io_uring SQE submission,
  initialization, restriction policy, link, queueing, batch, and publication
  entries. Rust owns batch admission, SQ selection, request
  initialization and policy, drain and plug rollback, credential lifetime,
  link failure propagation, SQE-copy ownership, asynchronous routing,
  completion fallback, batch end order, and SQ-head publication. C retains
  shared ring, request, task, plug, credential, BPF, and restriction layouts;
  SQE user memory and publication primitives; request and task allocators;
  opcode and BPF callbacks; locks; poll, task-work, io-wq, drain, plug, and
  completion lifecycles; broader io_uring ownership; and complete fallback
  boundaries. This package adds 76 narrow helpers, five Rust KUnit controls,
  and 18 unexported KUnit-only C bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all thirteen entries. Their C objects define none of the entries and retain
  exactly 76 helpers. Fallback, non-direct KASAN, and C-only retain all
  thirteen complete implementations and no helper or Rust control. C-only has
  no Rust migration object. All thirteen entries remain unexported. The 76
  helpers, five controls, 18 KUnit bridges, and retained internal boundaries
  remain unexported. Existing ``io_uring`` exports outside this package retain
  their classes.

  Test: Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass
  without compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT
  with lockdep pass ten cases at SMP4 and nine cases plus one expected skip at
  SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test pass eight cases
  at SMP4 and seven cases plus one expected skip at SMP1. The 14 focused runs
  select 128 cases, pass 121, and skip the seven expected SMP1 concurrency
  cases. Four adjacent suites pass 27 cases on SMP4. All 16 startup checks
  reach only the expected missing-root panic. KASAN, KASAN Native, and
  KASAN-test pass strict 2048-byte stack-frame checks for eight objects, and
  rebuilt objects match default-frame objects byte for byte. The object audit
  confirms 104 entry instances with 10063 instructions, 380 helper instances
  with 4706 instructions, 20 Rust controls with 298 instructions, 72 KUnit
  bridge instances with 2569 instructions, and four focused KUnit object
  instances with 31764 instructions. Twenty-four external-module probes reject
  both license classes for thirteen entries, 76 helpers, five controls, and 18
  KUnit bridges. Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format,
  strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
  negative package gates pass.

  Risk: A batch, selection, initialization, policy, credential, link, copy,
  queueing, or rollback defect can admit the wrong SQE count, reserve or return
  task references incorrectly, publish a head too early, leak a credential or
  request, change drain or plug state, queue outside inline issue, select the
  wrong asynchronous owner, or leave Fallback incomplete. A boundary defect
  can expose a private symbol, retain a C tail-call adapter, move owned policy
  into C, or make direct Rust and C behavior inconsistent.

Native performance-event context state
--------------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave7-perf-context-state`.

  Rust directly defines 23 unexported performance-event context and task
  lifecycle entries plus three internal RCU final-release callbacks. Rust owns
  context references, lock retry and revalidation, task pinning, clone
  publication, PMU-context retirement, task initialization, inheritance
  rollback, relation destruction, exit ordering, and final release. C retains
  shared event, context, PMU, CPU, task, and group layouts; allocation, atomic,
  lock, RCU, barrier, wait, and task-reference primitives; event inheritance,
  scheduling, exit, and CPU-detach callbacks; event installation and
  migration; broader perf ownership; and complete fallback boundaries. This
  package adds 110 narrow helpers, four Rust KUnit controls, and 50 unexported
  KUnit-only C bridges.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all 26 callbacks and entries. Their C objects define none of those entries
  and retain exactly 110 helpers. Fallback, non-direct KASAN, and C-only retain
  all 23 complete C production bodies and complete C-native RCU release
  behavior, with no Rust callback, helper, or Rust control. C-only has no Rust
  migration object. The 23 production definitions remain unexported in every
  build, and the three Rust callbacks remain unexported in every direct build.
  The helpers, controls, bridges, and retained internal
  boundaries remain unexported. Existing exports retain their classes,
  including nine GPL-only entries in ``kernel/events/core.c``.

  Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
  compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with
  lockdep pass eight cases at SMP4 and seven plus one expected skip at SMP1.
  Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases at SMP4
  and five plus one expected skip at SMP1. The exact failure selector passes on
  SMP1 and SMP4, the adjacent frozen Wave 6 suite passes nine cases at SMP4
  and eight plus one expected skip at SMP1, and all 16 startup checks reach
  only the expected missing-root panic. All 34 runtime logs are free of
  warnings and sanitizer or lockdep diagnostics.

  KASAN, KASAN Native, and KASAN-test pass strict 2048-byte frame checks for
  eight objects and byte-identical default restoration. The object audit
  confirms 199 entry/callback instances with 10702 instructions, 550 helper
  instances with 5718 instructions, 16 Rust controls with 193 instructions,
  200 KUnit bridges with 1591 instructions, and four KUnit objects with 20383
  instructions. Thirty external-module probes confirm no private export for
  both license classes and preserve all nine GPL-only exports. Clippy, Rustdoc,
  focused Sphinx, changed-hunk clang-format, strict checkpatch,
  ``git diff --check``, commit-email checkpatch, and seven negative package
  gates pass.

  Risk: A context or PMU reference defect can double-release, retire too early,
  leak a task reference, or free an embedded per-CPU context from the wrong
  allocation. A lock or inheritance defect can release in the wrong order,
  suppress parent rotation after a failed fork, publish a clone prematurely,
  or keep or drop a parent reference incorrectly. A task lifecycle defect can
  detach owner events too late, release a task before tombstoning, skip
  rollback waiting, or order exit callbacks incorrectly. A boundary defect can
  expose a private symbol, retain a C tail-call adapter, move owned policy into
  C, or leave Fallback incomplete.

Native crypto transform state
-----------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave7-crypto-transform-state`.

  Rust directly defines seven GPL-only crypto transform production entries.
  Rust owns transform sizing and allocation, embedded transform placement,
  frontend and optional algorithm initialization selection, failure exit
  ordering, named lookup retry and fatal-signal handling, spawn reference
  acquisition and flag validation, dying-algorithm publication, algorithm and
  module reference transfer, and final sensitive release. C retains shared
  algorithm, frontend, transform, and spawn layouts; error-pointer,
  fatal-signal, allocator, and sensitive-release primitives; context and exit
  sizing; read-locked spawn lookup; algorithm registry, lookup, module loading,
  registration, per-type frontends, and complete fallback implementations.
  This package adds 11 narrow helpers and four Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
  all seven production entries. Their C objects define none of those entries
  and retain exactly 11 helpers. Fallback, non-direct KASAN, and C-only retain
  all seven complete C production bodies with no helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The
  production definitions retain their GPL-only classes, while the helpers and
  controls remain unexported. Existing algorithm lookup, registration, module
  reference, spawn, and destruction exports retain their exact signatures and
  classes.

  Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
  compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with
  lockdep pass seven cases at SMP4 and six plus one expected skip at SMP1.
  Auxiliary Fallback-test, C-only-test, and KASAN-test pass five cases at SMP4
  and four plus one expected skip at SMP1. The exact failure selector passes on
  SMP1 and SMP4, the adjacent frozen ``hash`` suite passes two cases at both
  CPU counts, and all 16 startup checks reach only the expected missing-root
  panic. All 34 runtime logs are free of warnings and sanitizer or lockdep
  diagnostics.

  KASAN, KASAN Native, and KASAN-test pass strict 2048-byte frame checks for 11
  object instances and byte-identical default restoration. The object audit
  confirms 56 entry instances with 4115 instructions, 55 helper instances with
  719 instructions, 16 Rust controls with 181 instructions, and four focused
  KUnit objects with 17990 instructions. Twenty-four external-module probes
  reject both licenses for 11 helpers and four controls and preserve all seven
  GPL-only entries plus ten retained GPL-only exports. The helper/adapter
  audit confirms zero public C tail-call adapters and the expected ``+980/-0``
  C-side change. Clippy, Rustdoc, focused Sphinx, changed-hunk clang-format,
  strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
  negative package gates pass.

  Risk: An algorithm or module reference defect can leak, double-release, or
  publish a dead spawn reference. A callback-order defect can invoke the wrong
  frontend or algorithm exit, skip rollback, mark a retryable result dying, or
  return a misencoded error pointer. A layout or allocation defect can
  misplace or under-size the embedded transform, use the wrong NUMA node,
  retain sensitive data, or make direct Rust and C fallback behavior
  inconsistent. A boundary defect can expose a private symbol, retain a public
  C tail-call adapter, or move owned lifecycle policy into C.

Native DMA-buf buffer lifecycle state
-------------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-dmabuf-buffer-lifecycle-state`.

  Rust directly defines eleven DMA-buf buffer lifecycle production entries.
  Rust owns export validation, exporter-module acquisition, anonymous-file and
  fd ordering, reservation placement, zeroed buffer allocation and
  initialization, field and file publication, global-list publication,
  live-object iteration and reference handoff, list removal, every
  pre-publication rollback, and final exporter, reservation, module, name, and
  buffer release. C retains shared DMA-buf, export-info, operations, file,
  inode, dentry, reservation, and list layouts; VFS and fd-table primitives;
  module references; allocator and final-free contracts; the global list mutex;
  exporter callback ABI; tracepoints; export metadata; and complete fallback
  implementations. This package adds 33 narrow helpers and four Rust KUnit
  controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects define all eleven production entries. Their C objects define none of
  those entries and retain exactly 33 helpers. Fallback, non-direct KASAN, and
  C-only retain all eleven complete C production bodies with no helper, Rust
  control, or package Rust definition. C-only has no Rust migration object.
  The five public entries retain their GPL-only ``DMA_BUF`` namespace classes,
  while the six remaining entries, helpers, and controls remain unexported.
  Existing attachment, mapping, sync-file, import/export, and ioctl exports
  retain their exact signatures and classes.

  The focused, fallback, C-only, KASAN-test, adjacent, failure-only, startup,
  strict-frame, object, symbol, and external-module validation matrices test
  creation, repeated reference transfer, invalid callback validation, injected
  failures, rollback recovery, live iteration, concurrent removal, final
  release, export class, namespace ABI, and complete C fallback behavior.

  Risk: A reference-order defect can double-release an exporter module or
  finalize a caller-owned reservation, while a failed unwind can leak a file,
  module reference, or buffer allocation. A publication defect can expose a
  buffer before its fields, reservation, or file linkage is complete, hold the
  wrong traversal reference, or remove list membership after final release. A
  layout defect can misidentify the embedded reservation or corrupt ABI state.
  A boundary defect can relax the constrained GPL export, expose a private
  symbol, retain a public C tail-call adapter, or move lifecycle policy into C.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named layout, primitive, or callback contract without changing the C ABI,
  concurrency, or lifetime ownership. This package exits only when the direct
  entries, 33 helpers, complete C fallback, eight formal and four auxiliary
  builds, focused and failure matrices, adjacent regression, startup checks,
  strict frames, object and disassembly ownership, external-module ABI, lint,
  documentation, and package gates pass.

Native common-clock notifier state
----------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-clock-notifier-state`.

  Rust directly defines common-clock notifier registration, unregistration,
  device-managed registration, and internal rate-change dispatch. Rust owns
  one-association-per-clock reuse, notifier-count accounting after successful
  chain operations, SRCU publication and rollback, final list and object
  cleanup, device-resource publication, dispatch payload construction, stop
  ordering, and final release. C retains the private clock-core layout and
  counter accessors, reentrant prepare lock, global notifier list, SRCU
  primitives, allocator, devres record and release callback, notifier callback
  ABI, export metadata, and complete fallback implementations. This package
  adds 22 narrow helpers and five Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects define all four production entries. Their C objects define none of
  those entries and retain exactly 22 helpers. Fallback, non-direct KASAN, and
  C-only retain all four complete C bodies with no helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The three
  public entries retain their GPL-only classes without a namespace, while
  ``__clk_notify()``, helpers, and controls remain unexported.

  The focused, fallback, C-only, KASAN-test, adjacent, failure-only, startup,
  strict-frame, object, symbol, and external-module matrices test association
  reuse, duplicate and missing handlers, PRE/POST/ABORT dispatch, stop-mask
  ordering, device teardown, injected chain and allocation failures, recovery,
  SMP4 concurrency, and complete C fallback behavior.

  Risk: A prepare-lock order defect can deadlock or violate reentrant common
  clock ownership. A publication defect can expose or leak a notifier
  association, corrupt notifier counts, free an active chain, or drop a
  device-managed registration. A dispatch defect can pass the wrong clock
  payload or fail to stop immediately. A boundary defect can relax a GPL-only
  class, export a helper or control, retain a C tail-call adapter, or diverge
  from the corrected fallback rollback.

  Exit condition: Remove a retained boundary row only when Rust can own it
  without changing the C ABI, lock order, SRCU guarantees, or lifetime
  ownership. This package exits only when the four direct entries, 22 helpers,
  complete C fallback, eight formal and four auxiliary builds, focused and
  failure matrices, adjacent regression, startup checks, strict frames, object
  and disassembly ownership, external-module ABI, lint, documentation, and
  package gates pass.

Native reset-control state
--------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-reset-control-state`.

  Rust directly defines all 22 production entries:
  ``reset_control_reset()``, ``reset_control_bulk_reset()``,
  ``reset_control_rearm()``, ``reset_control_assert()``,
  ``reset_control_bulk_assert()``, ``reset_control_deassert()``,
  ``reset_control_bulk_deassert()``, ``reset_control_status()``,
  ``reset_control_acquire()``, ``reset_control_bulk_acquire()``,
  ``reset_control_release()``, ``reset_control_bulk_release()``,
  ``reset_control_put()``, ``reset_control_bulk_put()``,
  ``__reset_control_bulk_get()``, ``__devm_reset_control_get()``,
  ``__devm_reset_control_bulk_get()``, ``__device_reset()``,
  ``fwnode_reset_control_array_get()``,
  ``devm_reset_control_array_get()``,
  ``reset_control_state_get_internal()``, and
  ``reset_control_state_detach_controller()``. Rust owns handle reuse,
  exclusive and shared mode checks, reference and action-counter accounting,
  acquisition and provider detachment publication, fixed bulk and array
  traversal, rollback, device-managed release, and final object cleanup. C
  retains the reset-control layouts, provider registry and firmware lookup,
  provider and handle locks, SRCU, list and reference primitives, allocation,
  device-resource callbacks, reset-GPIO and software-node lifetime, callback
  and diagnostic ABI, export metadata, and complete fallback implementations.
  This package adds 56 narrow helpers and five Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects define all 22 production entries. Their C objects define none of
  those entries and retain exactly 56 helpers. Fallback, non-direct KASAN, and
  C-only retain all 22 complete C bodies with no helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The 20 public
  entries retain their GPL-only classes without a namespace; the two internal
  state entries, helpers, controls, and six retained provider entries retain
  their original exported or unexported status.

  The focused, fallback, C-only, KASAN-test, adjacent, failure-only, startup,
  strict-frame, object, symbol, and external-module matrices test handle reuse,
  fixed traversal and rollback, shared counters, provider detachment, injected
  allocation and action failures, recovery, SMP4 concurrency, device-managed
  teardown, export class, public-header ABI, and complete C fallback behavior.

  Risk: A lock-order or publication defect can disclose an incomplete handle,
  lose provider or device ownership, deadlock registration and removal, or
  free state still observed through SRCU. An action, bulk, or array defect can
  corrupt shared counters, reverse fixed traversal, roll back the wrong
  prefix, release an acquired handle, or hide a provider error. A boundary
  defect can lose a GPL-only export, expose a helper or control, retain a C
  public tail-call adapter, reuse a freed software node, or make Native and
  complete C behavior diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named contract without changing the C ABI, lock order, SRCU guarantees,
  device ownership, or final-release timing. This package exits only when all
  22 direct entries, 56 justified helpers, complete C fallback, eight formal
  and four auxiliary builds, focused and failure matrices, adjacent
  regression, startup checks, strict frames, object and disassembly ownership,
  external-module ABI, lint, documentation, and package gates pass.

Native GPIO descriptor state
----------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-gpio-descriptor-state`.

  Rust directly defines all 28 production entries:
  ``fwnode_gpiod_get_index()``, ``gpiod_get()``,
  ``gpiod_get_optional()``, ``gpiod_get_index()``,
  ``gpiod_get_index_optional()``, ``gpiod_get_array()``,
  ``gpiod_get_array_optional()``, ``gpiod_put()``,
  ``gpiod_put_array()``, ``gpiochip_request_own_desc()``,
  ``gpiochip_free_own_desc()``, all nine ``devm_gpiod_*`` entries and
  ``devm_fwnode_gpiod_get_index()`` acquisition, release, and unhinge
  entries, ``gpiod_find_and_request()``, ``gpiod_request_commit()``,
  ``gpiod_request()``, ``gpiod_free_commit()``, ``gpiod_free()``,
  ``gpiod_configure_flags()``, and ``gpiod_hog()``. Rust owns request and
  label publication, module and device reference acquisition, lookup and
  configuration rollback, fixed-array growth and prefix cleanup, provider
  ownership, hog state, device-managed publication, and final release. C
  retains provider registration, firmware and platform lookup policy, shared
  proxy state, post-acquisition direction and value operations, IRQ,
  character-device, sysfs and pinctrl policy, private layouts, SRCU and RCU,
  locks, provider callbacks, allocators, bitmaps, devres callback ABIs,
  diagnostics, export metadata, and complete fallback implementations. This
  package adds 74 narrow helpers and four Rust KUnit controls.

  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects define all 28 production entries. Their C objects define none of
  those entries and retain exactly 74 helpers. Fallback, non-direct KASAN, and
  C-only retain all 28 complete C bodies with no helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The 21 public
  entries retain their GPL-only classes without a namespace; the seven
  internal state entries, helpers, and controls remain unexported.

  The focused, fallback, C-only, KASAN-test, adjacent, failure-only, startup,
  strict-frame, object, symbol, and external-module matrices test lookup and
  request ordering, label replacement, configuration rollback, complete
  fixed-array rollback, provider and hog ownership, device-managed teardown,
  provider detachment, injected failures and recovery, SMP4 contention,
  export class, public-header ABI, and complete C fallback behavior.

  Risk: A publication or reference defect can expose requested state before
  provider ownership is ready, double-drop provider ownership, retire a live
  label, or clear state while a concurrent provider operation observes it. A
  configuration, array, managed, or hog defect can omit a rollback callback,
  leak the member whose fast-path growth failed, retain wrong bitmap masks,
  attach an incomplete devres action, or resurrect a failed hog bit. A
  boundary defect can lose a GPL-only export, expose a helper or control,
  retain a C public tail-call adapter, duplicate a layout, or make Native and
  complete C behavior diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named contract without changing the C ABI, SRCU/RCU guarantees, reference
  ownership, or final-release timing. This package exits only when all 28
  direct entries, 74 justified helpers, complete C fallback, eight formal and
  four auxiliary builds, focused and failure matrices, adjacent regression,
  startup checks, strict frames, object and disassembly ownership,
  external-module ABI, lint, documentation, and package gates pass.

Native regulator handle state
-----------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-regulator-handle-state`.

  Rust directly defines all 23 production entries:
  ``regulator_get()``, ``regulator_get_exclusive()``,
  ``regulator_get_optional()``, ``regulator_put()``,
  ``regulator_bulk_get()``, ``regulator_bulk_free()``,
  ``devm_regulator_get()``, ``devm_regulator_get_exclusive()``,
  ``devm_regulator_get_optional()``, ``devm_regulator_put()``,
  ``devm_regulator_bulk_get()``,
  ``devm_regulator_bulk_get_exclusive()``,
  ``devm_regulator_bulk_get_const()``,
  ``devm_regulator_bulk_put()``, and the internal
  ``_regulator_get_common_check()``, ``_regulator_get()``,
  ``_regulator_get_common()``, ``create_regulator()``,
  ``destroy_regulator()``, ``_regulator_put()``,
  ``_regulator_bulk_get()``, ``_devm_regulator_get()``, and
  ``_devm_regulator_bulk_get()`` entries. Rust owns lookup-result transfer,
  handle allocation and publication, provider references, ``open_count`` and
  exclusive state under the provider lock, initial status and supply
  propagation, every rollback, fixed bulk ordering, device-managed
  publication, and final release. C retains provider registration and lookup
  policy, provider handle state, operational enable and voltage state,
  hardware callbacks, layouts, locks, allocators, references, auxiliary
  interfaces, devres callbacks, diagnostics, export metadata, and complete
  fallback implementations. This package adds 51 narrow helpers and four Rust
  KUnit controls.

  The Stage A5 audit rejected the composite regulator lifecycle candidate
  because provider registration and hardware state do not share one closed
  ownership domain with a consumer handle. It accepted only consumer-handle
  construction, publication, and release.

  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects define all 23 production entries. Their C objects define none of
  those entries and retain exactly 51 helpers. Fallback, non-direct KASAN, and
  C-only retain all 23 complete C bodies with no helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The 14 public
  entries retain their GPL-only classes without a namespace; the nine
  internal entries, helpers, and controls remain unexported.

  The focused, failure-only, Fallback-test, C-only-test, KASAN-test,
  adjacent, startup, strict-frame, object, symbol, helper/adapter, and
  external-module matrices exercise provider-locked publication,
  exclusive/shared conflicts, enabled supply propagation and rollback, fixed
  bulk rollback and release, managed and automatic teardown, concurrent
  acquisition, failure recovery, export class, header ABI, and complete C
  fallback behavior.

  Risk: A lock-order or publication defect can expose an incomplete handle,
  lose an ``open_count`` update, clear an active exclusive owner, double-drop
  provider ownership, leave a failed exclusive acquisition enabled, or attach
  an incomplete devres record. A supplied failure can retain ``use_count``,
  roll back the wrong bulk prefix, omit a callback, or make Native and
  complete C behavior diverge. A boundary defect can expose a helper or
  internal entry or remove GPL-only export metadata.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named contract without changing the public ABI, provider lock order,
  reference ownership, or final-release timing. This package exits only when
  all 23 direct entries, 51 justified helpers, complete C fallback, eight
  formal and four auxiliary builds, focused and failure matrices, adjacent
  regression, startup checks, strict frames, object and disassembly
  ownership, external-module ABI, lint, documentation, and package gates
  pass.

Native PHY provider registry state
----------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-phy-provider-registry-state`.

  Rust directly defines all five production entries:
  ``__of_phy_provider_register()``,
  ``__devm_of_phy_provider_register()``,
  ``of_phy_provider_unregister()``,
  ``devm_of_phy_provider_unregister()``, and the internal
  ``of_phy_provider_lookup()`` entry. Rust owns provider allocation and
  initialization, child-node ancestry validation, provider-list publication,
  lookup traversal, device-managed record publication, rollback, OF child
  references, and final provider release. C retains public layouts, the global
  mutex and list primitives, OF node primitives, allocation, devres callback
  ABI, error and warning machinery, export metadata, the remaining 35 PHY
  operations, and complete fallback implementations. This package adds 25
  narrow helpers and four Rust KUnit controls.

  The Stage A6 audit rejected the composite ``phy-provider-state`` candidate
  because PHY device class and hardware state, runtime PM, regulator handles,
  consumer references, software lookup, provider registration, and OF
  translation do not share one closed ownership domain. It accepted only the
  provider object and global-registry lifecycle.

  ``CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE`` defaults to enabled when ``RUST``
  and ``GENERIC_PHY`` are enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with
  lockdep, and Production Rust objects define all five entries. Their C objects
  define none of those entries and retain exactly 25 helpers. Fallback,
  non-direct KASAN, and C-only retain all five complete C bodies with no
  package helper, Rust control, or package Rust definition. C-only has no Rust
  migration object. The four public entries retain their GPL-only classes
  without a namespace; the internal lookup, helpers, and controls remain
  unexported.

  The focused, failure-only, Fallback-test, C-only-test, KASAN-test, adjacent,
  startup, strict-frame, object, symbol, helper/adapter, and external-module
  matrices exercise provider registration order, invalid ancestry, exact and
  direct-child lookup, managed and automatic teardown, missing-record warning,
  allocation and publication rollback, four-worker concurrency, export class,
  header ABI, and complete C fallback behavior.

  Risk: A publication defect can expose an incomplete provider, lose list
  membership, or free an object while retained C lookup still borrows it. An
  ancestry or node-reference defect can accept the wrong node or leak a child
  reference. A managed-lifetime defect can leave a failed registration visible
  or release a record that does not match the exact provider pointer. A
  boundary defect can change ``struct phy_provider`` ABI, retain a C public
  adapter, lose GPL-only export metadata, expose a helper or internal entry,
  or make Native and complete C behavior diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named contract without changing the public ABI, provider mutex order, OF
  node reference lifetime, devres callback ABI, or final-release timing. This
  package exits only when all five direct entries, 25 justified helpers,
  complete C fallback, eight formal and four auxiliary builds, focused and
  failure matrices, adjacent regression, startup checks, strict frames, object
  and disassembly ownership, external-module ABI, lint, documentation, and
  package gates pass.

Native queued spinlock slow-path state
--------------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-qspinlock-slowpath-state`.

  Rust directly defines the production ``queued_spin_lock_slowpath()`` entry.
  Rust owns pending ownership and rollback, per-CPU nested-node selection,
  MCS node initialization, queue-tail publication, predecessor linking, local
  waiter observation, final acquisition, successor handoff, node-exhaustion
  recovery, tracing order, and final node-count release. C retains qspinlock
  atomics and ordering, per-CPU node storage and addressing, MCS field access,
  barriers and relaxation, the architecture virtual-spin override, contention
  and lock-stat observability, paravirtual spinlocks, and ordinary export
  metadata. This package adds 33 narrow helpers and four Rust KUnit controls.

  The Stage B1 audit rejected the composite ``raw-spinlock-entry-state``
  candidate because the ``_raw_spin_*`` entry set and its inline, debug,
  lockdep, interrupt, and architecture implementations do not form one closed
  ownership domain. It accepted only the native non-paravirtual qspinlock
  slow-path state machine.

  ``CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE`` depends on ``RUST``, ``SMP``,
  ``QUEUED_SPINLOCKS``, and ``!PARAVIRT_SPINLOCKS`` and defaults to enabled.
  Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
  objects directly define the slow path. Their C objects define no selected
  slow-path body and retain exactly 33 helpers. Fallback, non-direct KASAN, and
  C-only retain the complete C body with no package helper, Rust control, or
  package Rust definition. C-only has no Rust migration object. The entry
  retains its ordinary export class and empty namespace; helpers and controls
  remain unexported. The Native definition remains inside ``.spinlock.text``.

  The focused, failure-only, Fallback-test, C-only-test, KASAN-test, adjacent,
  startup, strict-frame, object, symbol, helper/adapter, and external-module
  matrices exercise pending acquisition and rollback, queued handoff, injected
  node exhaustion, direct-spin recovery, four-worker concurrency, export class,
  public layout ABI, section placement, and complete C fallback behavior.
  The final evidence records 14 focused boots with 84 selected cases (53
  eligible passes, 31 expected skips, no failures), 46 adjacent cases with 44
  passes and two expected skips, 16 expected missing-root startup boots,
  byte-identical strict-frame restoration across 12 trees and 30 objects, 24
  external-module ABI probes, and seven rejected negative mutations. Linked
  definitions occur once in each of the five direct configurations and remain
  between ``__lock_text_start`` and ``__lock_text_end``.

  Risk: A pending or queue-order defect can strand a waiter or expose a partial
  MCS node. A handoff or nested-count defect can expose two owners or reuse a
  live node. A boundary defect can weaken ordering, bypass architecture
  virtual-spin policy, leave the entry outside ``.spinlock.text``, retain a
  public adapter, lose ordinary export metadata, expose a helper, or make
  Native and complete C fallback diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named atomic, per-CPU, MCS, architecture, tracing, or paravirtual contract
  without changing ``struct qspinlock`` or ``struct mcs_spinlock`` ABI,
  ``.spinlock.text`` membership, export class, or acquisition ordering. This
  package exits only when the direct entry, 33 justified helpers, complete C
  fallback, eight formal and four auxiliary builds, focused and failure
  matrices, adjacent regression, startup checks, strict frames, object and
  disassembly ownership, external-module ABI, lint, documentation, and package
  gates pass.

Native optimistic-spin queue state
----------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-osq-wait-queue-state`.

  Rust directly defines the production ``osq_lock()`` and ``osq_unlock()``
  entries. Rust owns private node initialization, tail publication,
  predecessor linking, local wait outcomes, cancellation Steps A/B/C,
  successor stabilization, unlock fast/second/final paths, exact ownership
  handoff, and release. C retains queue and node layouts, shared-aligned
  per-CPU storage, tail encoding and CPU decoding, mixed-architecture atomics
  and ordering, scheduler and virtual-CPU wait predicates, inline
  initialization and lock checks, mutex/rwsem ownership policies, ordinary
  unexported visibility, and complete fallback metadata and bodies. This
  package adds 21 narrow helpers and four Rust KUnit controls.

  The Stage B2 audit accepted the closed optimistic-spin queue protocol formed
  by the pair of entries. It rejected the header inline initialization and
  lock-check helpers, mutex/rwsem callers, and individual atomic operations as
  independent package entries because they do not own the complete queue
  lifecycle.

  ``CONFIG_RUST_OSQ_WAIT_QUEUE_STATE`` depends on ``RUST``, ``SMP``, and
  ``LOCK_SPIN_ON_OWNER`` and defaults to enabled. Native, KASAN Native, KCSAN,
  PREEMPT_RT with lockdep, and Production Rust objects directly define both
  entries. Their C objects define neither entry and retain exactly 21 helpers.
  Fallback, non-direct KASAN, and C-only retain both complete C bodies with no
  package helper, Rust control, or package Rust definition. C-only has no Rust
  migration object. Both entries remain unexported; helpers and controls do
  not appear in a module export table.

  The native helper block performs only named layout, per-CPU
  address-projection, atomic, ordering, relaxation, monitor-wait, and
  ownership-link operations. Rust selects insertion, tail exchange, local wait
  outcome, cancellation stability, tail recovery, successor splicing, unlock
  selection, and handoff. No public-name C tail-call adapter or duplicate
  Native body exists.

  The integration evidence records 14 focused boots with 84 selected cases
  (53 eligible passes, 31 expected CPU-count or Native-only skips, no
  failures), 42 adjacent mutex/rwsem cases with all 42 passing, 16 expected
  missing-root startup boots, and byte-identical strict-frame restoration over
  12 trees and 31 objects. Eight formal and four auxiliary unchanged-source
  ``LLVM=1 W=1`` builds pass with zero diagnostics. Object, link,
  disassembly, helper/adapter, and symbol audits establish direct Rust
  ownership and unexported status. All 24 external-module GPL/Proprietary
  probes produce the required rejection or public inline-ABI result, and all
  seven negative package gates reject their targeted mutations.

  Risk: A publication-order defect can expose an uninitialized per-CPU node or
  link it before the tail is visible. A cancellation defect can remove a link
  with an unstable predecessor, leave a stale successor predecessor, or lose
  the tail. A handoff defect can strand a successor or admit two owners. A
  boundary defect can weaken atomic ordering, change queue or node layout,
  retain a public C adapter, expose a helper or control, add export metadata,
  reuse a per-CPU node concurrently, or let Native and complete C fallback
  diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named layout, atomic, ordering, per-CPU, scheduler, or virtualization
  contract without changing the encoded-CPU tail sentinel, shared-aligned node
  lifetime, preemption-disabled ownership interval, unexported visibility, or
  acquisition and release ordering. This package exits only when both direct
  entries, 21 justified helpers, complete C fallback and C-only bodies, eight
  formal and four auxiliary builds, focused and failure matrices, adjacent
  consumers, startup checks, strict frames, object and disassembly ownership,
  external-module ABI, negative gates, lint, documentation, and package gates
  pass.

Native RT-mutex priority-inheritance chain state
------------------------------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-rtmutex-pi-chain-state`.

  Rust directly defines the internal production transition
  ``rt_mutex_adjust_prio_chain()``. Rust owns depth accounting, reverse-order
  wait-lock acquisition and retry, chain-stability checks, requeue selection,
  scheduling-key refresh, owner PI publication, priority adjustment,
  deadlock detection, ownerless wake selection, task-reference transfer, and
  every terminal rollback path. C retains the shared RT-mutex, waiter, and
  task layouts; raw locks and IRQ state; intrusive waiter-tree and PI-tree
  operations; task-reference primitives; scheduler priority and wake
  delivery; diagnostics, ordinary internal linkage, and complete fallback
  bodies. This package adds 31 narrow helpers and four Rust KUnit controls.

  The Stage B3 audit rejected the fixed ``rtmutex-proxy-state`` candidate
  because its six operations delegate enqueue, PI chain propagation, blocking,
  dequeueing, deboost, and rollback decisions to complete shared C state
  machines. It accepted the replacement chain transition because Rust owns
  the entire loop and all publication, retry, ownership, and final-release
  decisions.

  ``CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE`` depends on ``RUST`` and
  ``RT_MUTEXES`` and defaults to enabled. Native, KASAN Native, KCSAN,
  PREEMPT_RT with lockdep, and Production Rust objects directly define the
  transition. Applicable C objects define no copy and retain exactly 31
  helpers. Fallback, non-direct KASAN, and C-only retain the exact baseline C
  body with no package helper, Rust control, or Rust definition. C-only has no
  Rust migration object. The transition remains unexported; helpers and
  controls do not appear in a module export table.

  The helper block performs only named layout reads, raw-lock and IRQ
  primitives, indivisible waiter/PI tree operations, task-reference
  primitives, scheduler effects, relaxation, and diagnostics. Rust selects
  retry, exit, deadlock, requeue, priority publication, owner, wake, and
  final-release policy. No production C body or tail-call adapter defines the
  transition.

  The integration evidence records 14 focused boots with 98 selected cases,
  all passing, nine adjacent boots with 102 selected cases, all passing, 16
  expected missing-root startup boots, and byte-identical strict-frame
  restoration over 12 trees and 37 objects. Four adjacent suites run at SMP1
  and SMP4; the frozen direct-consumer ``rtmutex_pi_transition`` suite passes
  8/8 at SMP4 and is not rewritten for its unchanged SMP1 block/wake harness
  limitation. Eight formal and four auxiliary unchanged-source
  ``LLVM=1 W=1`` builds pass with zero diagnostics. Object, linked-layout,
  disassembly, helper/adapter, and symbol audits establish direct Rust
  ownership, the complete inverse-configuration C body, and unexported status.
  All 48 external-module GPL/Proprietary probes produce the required rejection
  or public API result, and all seven negative package gates reject their
  targeted mutations.

  Risk: A lock-order defect can sleep while holding ``pi_lock`` or leave IRQs
  disabled. A requeue or publication defect can corrupt either waiter tree,
  publish priority before the owner PI tree is stable, miss a top-waiter
  change, or wake a stale waiter. A lifetime defect can free a task while the
  chain still owns or borrows it. A boundary defect can retain a C production
  adapter, let a helper choose policy, expose the entry or controls, duplicate
  the body in an RT context, or let Native and C-only behavior diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named layout, primitive, lock, tree operation, scheduler effect, or
  diagnostic without changing the ABI, reverse lock order, task-reference
  lifetime, publication order, or unexported class. This package exits only
  when the direct transition, 31 helpers, exact complete C fallback and
  C-only bodies, all applicable RT contexts, eight formal and four auxiliary
  builds, focused and failure matrices, adjacent regression, startup checks,
  strict frames, object and linked-disassembly ownership, external-module
  ABI, seven negative gates, lint, documentation, and package gates pass.

Native mutex slow-path state
----------------------------

  Status: ``migrated``.

  Evidence: :doc:`native-wave8-mutex-slowpath-state`.

  Rust directly defines ``rust_mutex_lock_slow()`` and
  ``rust_mutex_unlock_slow()`` in
  ``rust/kernel/mutex_slowpath_state.rs``. Rust owns the complete non-RT
  contended acquisition and slow-unlock policy: optimistic owner waiting,
  waiter and list publication, blocked-on and task-state ordering, signal and
  wound/wait cancellation, schedule and retry ordering, proxy-donor selection,
  direct handoff, wake publication, and final task-reference release. C
  retains mutex, waiter, task, owner, and wake-queue layouts; raw locks and
  IRQ discipline; scheduler, task-state, blocked-on, reference, and wake
  primitives; intrusive waiter-list operations; wound/wait independent policy;
  debug, lockdep, trace, and diagnostic contracts; and complete fallback and
  C-only bodies. This package adds 50 narrow helpers and four Rust KUnit
  controls.

  The Stage B4 audit accepted the fixed ``mutex-slowpath-state`` candidate.
  The two slow transitions already form the live internal call edge from the
  frozen Wave 7 direct Rust public wrappers. Rust owns the full decision state
  after that prelude, including every retry, cancellation, handoff, wake, and
  final-release path. The public mutex and wound/wait entries remain frozen
  Wave 7 Rust definitions and are not reopened.

  ``CONFIG_RUST_MUTEX_SLOWPATH_STATE`` depends on ``RUST``, ``RUST_MUTEX``,
  and ``!PREEMPT_RT`` and defaults to enabled. Native, KASAN Native, KCSAN,
  and Production Rust objects directly define both transitions. Their C
  objects define neither transition and retain exactly 50 helpers. Fallback,
  non-direct KASAN, and C-only retain both complete original C bodies with no
  package helper, Rust control, or Rust slow definition. C-only has no Rust
  migration object. The record marks both internal entries as not required
  in C-only because C uses the original public entries directly; Fallback C
  still defines both slow transitions, while C-only symbol absence is checked.
  PREEMPT_RT with lockdep records the package and KUnit
  configuration disabled and keeps the established real-time mutex
  implementation. Both selected transitions remain unexported; helpers and
  controls do not appear in a module export table.

  The helper block performs only individually named layout reads, raw-lock
  and IRQ operations, scheduler and task-state effects, task-reference
  primitives, blocked-on operations, intrusive list operations, owner and
  tracing annotations, debug checks, wake-queue initialization, and separate
  wound/wait policy operations. Rust selects every optimistic, retry,
  cancellation, handoff, wake, and reference-release decision. No public C
  entry or C tail-call adapter supplies either transition, and the frozen Wave
  7 contention-end helper is reused rather than duplicated.

  The integration evidence records 14 focused boots and 112 selected cases,
  all passing with no skips or failures; eight exact single-case selector
  boots; eight adjacent mutex/rwsem/semaphore/waitqueue boots covering 94
  cases, all passing; six formal RT adjacent boots covering 66 cases, all
  passing; two auxiliary qspinlock RT boots with 2 passes and 4 explicitly
  justified virtualization skips per boot; and 16 expected missing-root
  startup boots. One preliminary run of the frozen B3
  ``rtmutex_pi_chain_state_failure_recovery`` case repeated a previously
  recorded run-to-run ``failure_count=0`` observation; the full rerun passed
  7/7 at SMP1 and SMP4, and B3/B4 RT mutex and test objects remain
  byte-identical.

  Eight formal and six auxiliary unchanged-source ``LLVM=1 W=1`` builds pass
  with zero diagnostics. Object, linked-layout, disassembly, helper/adapter,
  and symbol audits establish direct Rust ownership, exact complete inverse
  bodies, baseline function-instruction equality for non-direct and RT
  objects, ``.sched.text`` placement, and unexported status. Strict-frame
  restoration over 14 trees and 41 objects is byte-identical. All 48
  external-module GPL/Proprietary probes produce the required rejection or
  ordinary/GPL-only API result, and all seven negative package gates reject
  their targeted mutations.

  The generic Wave 8 package reporter previously assumed every non-direct,
  non-Fallback build enables a package's discovered feature and KUnit config.
  The B4 Kconfig explicitly disables both under PREEMPT_RT. The minimal
  support correction keeps required ``RUST`` class expectations, treats
  recorded discovered feature and KUnit expectations as authoritative when
  checked against the actual ``.config``, and makes KUnit-object presence
  follow that recorded value. Regression tests cover accepted RT disablement,
  registered KUnit absence, and continued rejection of a missing Native
  object.

  Risk: A lock or publication defect can expose an incomplete waiter or
  blocked-on relation, run wounding before visibility, sleep with a raw lock
  held, or deadlock against ordinary lock order. A cancellation or retry
  defect can leave stale task state, remove the wrong waiter, or fail to roll
  back injected failure. A handoff defect can wake without publishing
  ownership, leak or double-release a task reference, or release a target
  before it can run. A boundary or record defect can retain a public C
  adapter, let a helper choose policy, expose an entry, helper, or control,
  omit a complete inverse body, misdescribe the RT-disabled configuration, or
  let Native and complete C behavior diverge.

  Exit condition: Remove a retained boundary row only when Rust can own its
  named layout, primitive, scheduler effect, list operation, debug contract,
  or wound/wait policy without changing the shared ABI, lock order,
  publication order, task-reference lifetime, or RT representation. This
  package exits only when both direct transitions, 50 justified helpers,
  complete C fallback and C-only bodies, the explicit disabled RT
  configuration, eight formal and six auxiliary builds, focused and failure
  matrices, adjacent and RT regression, startup checks, strict frames, object
  and disassembly ownership, external-module ABI, seven negative gates, lint,
  documentation, and package gates pass.

Native rwsem wake state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-rwsem-wake-state`.

  Rust directly defines ``rust_rwsem_down_read_slowpath()``,
  ``rust_rwsem_down_write_slowpath()``, ``rust_rwsem_wake()``, and
  ``rust_rwsem_downgrade_wake()`` in
  ``rust/kernel/rwsem_wake_state.rs``. Rust owns the complete non-RT
  contention and wake policy: reader stealing and queuing, optimistic writer
  spinning, owner-state observation, timeout and RT handoff, signal
  cancellation, reader batching, waiter removal, task-reference transfer,
  wake-queue ordering, injected-failure rollback, and final task-state and
  lock-state restoration. C retains rwsem, waiter, task, owner, and wake-queue
  layouts; raw wait locks and IRQ discipline; atomic and owner primitives;
  intrusive lists; scheduler and task-state effects; hung-task, trace,
  debug, and lock-event contracts; frozen Wave 7 and Wave 8 primitives; and
  complete fallback and C-only paths. This package adds 55 narrow helpers and
  four Native-only KUnit controls.

  The Stage B5 audit accepted the fixed ``rwsem-wake-state`` candidate. The
  four selected internal entries already form the live call edge after the
  frozen Wave 7 public rwsem fast paths. Moving them into Rust transfers the
  complete reader/writer queue, optimistic-spin, wake-classification, task
  reference, and cancellation state without reopening the frozen public
  rwsem entries or ``rwsem_core.rs``.

  ``CONFIG_RUST_RWSEM_WAKE_STATE`` depends on ``RUST``, ``RUST_RWSEM``, and
  ``!PREEMPT_RT`` and defaults to enabled. Native, KASAN Native, KCSAN, and
  Production Rust objects directly define all four entries; their C objects
  define none and retain exactly 55 helpers. Fallback and non-direct KASAN
  keep the frozen public Rust layer and compile the four complete C adapters
  plus the original slow, wait, wake, and spin state with no B5 helper or
  Rust definition. C-only compiles the original public C entries and complete
  C state directly, so the four internal Rust glue entries are absent and
  recorded as not required in C-only. PREEMPT_RT accurately disables the
  package and KUnit option and contains no B5 symbol. The entries, helpers,
  and controls remain unexported.

  The original C state is preserved. Moving
  ``rust_rwsem_clear_nonspinnable()`` outside the package conditional keeps
  the frozen Wave 7 helper available without changing its predicated atomic
  ``RWSEM_NONSPINNABLE`` clear. The remaining 1209-line C body is byte-equal
  to B4 when the package is disabled. Normalized disassembly finds no other
  changed, missing, or extra function in Fallback or KASAN, no changed
  function in C-only, and a byte-identical RT object.

  Focused evidence records 14 boots and 112 passing cases with no skips or
  failures, plus eight exact single-case selector boots passing 8/8. Eight
  adjacent mutex/rwsem/semaphore/waitqueue boots cover 94 passing cases.
  Eight PREEMPT_RT adjacent boots select 78 cases: 70 pass and eight
  qspinlock cases skip with their established hypervisor expectation. A
  preliminary run repeated the known frozen B3 rtmutex failure-injection
  diagnostic without changing its object; the low-concurrency rerun passes.
  All 16 formal startup boots reach only the expected missing-root panic.

  Fourteen unchanged-source ``LLVM=1 W=1`` builds pass with zero diagnostics.
  Object, helper/adapter, linked-layout, disassembly, and export audits cover
  every applicable tree and prove direct Rust ownership, exact fallback and
  C-only bodies, ``.text`` placement, and symbol isolation. Strict frames
  restore 42 target objects byte-identically across 14 trees. Native and
  Production Clippy restore their ordinary objects byte-identically. All 48
  GPL/Proprietary external-module probes produce the required rejection,
  ordinary API success, and GPL-only control result. Seven negative package
  gates reject export, helper, fallback, direct-definition, leaked-definition,
  and malformed-record mutations.

  Risk: A layout, count, or owner defect can corrupt waiter membership,
  ownership flags, or optimistic-spin observation. A lock or ordering defect
  can expose an incomplete waiter, hold a raw lock across scheduling or
  wake decisions, miss a signal, or deadlock. A reference or batching defect
  can wake a task without a live reference, clear the pointer too early, or
  leave a count flag behind. A boundary or inverse defect can retain a C
  adapter, let a helper choose policy, expose a symbol, change an export
  class, compile B5 code under RT, or lose complete C behavior.

  Exit condition: Remove a retained boundary only when Rust can own its named
  layout, atomic, raw-lock, scheduler, list, reference, wake, or diagnostic
  contract without changing the public ABI, publication order, task lifetime,
  export class, or RT representation. The package exits only after all four
  direct entries, 55 helpers, complete fallback and C-only paths, focused and
  adjacent matrices, startup, strict frames, linked disassembly, external
  ABI, seven negative gates, lint, documentation, and package gates pass.

Native scheduler NOHZ CPU wake state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-wake-nohz-cpu-state`.

  Rust directly defines ``wake_up_nohz_cpu()`` in
  ``rust/kernel/sched_wake_nohz_cpu_state.rs``. Rust owns offline suppression,
  the full-NOHZ continuation, the local stopped-tick decision, remote
  full-NOHZ selection, current-CPU suppression, ordinary idle-task
  publication, the single atomic reschedule-and-polling result, IPI versus
  no-IPI trace selection, injected-failure abort and retry, and terminal
  return ordering. C retains CPU, full-NOHZ, current-CPU, and stopped-tick
  queries; runqueue idle-task and thread-info layouts; the exact thread-flag
  atomic primitive; full-NOHZ IRQ-work queueing; architecture IPI delivery;
  tracepoint contracts; and complete fallback and C-only paths. The package
  adds nine narrow helpers and five Native-only KUnit controls.

  The Stage B6 audit rejected the fixed ``wake-affinity-state`` candidate
  because its wake, affinity, placement, completion, and wait-queue entries
  are already frozen Wave 7 Rust direct definitions. It accepted the closed
  ``wake_up_nohz_cpu()`` timer-publication boundary instead. The entry has one
  live in-tree call edge and owns classification, publication, and action
  order without reopening accepted work.

  ``CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE`` depends on ``RUST`` and
  ``NO_HZ_COMMON`` and defaults to enabled. Native, KASAN Native, KCSAN,
  PREEMPT_RT with lockdep, and Production Rust objects directly define the
  entry; their C objects define no public entry and retain exactly nine
  helpers. Fallback and non-direct KASAN compile the complete original C
  entry with no B6 helper or Rust definition. C-only compiles that same
  complete C entry directly without Rust. The entry, helpers, and controls
  remain unexported.

  The original 75-line C wake block is preserved byte-for-byte under the
  fallback guard. Exact-config normalized disassembly finds zero changed,
  missing, or extra functions in Fallback, KASAN, and C-only; Production
  differs only by removing ``wake_up_nohz_cpu()`` from C and adding nine
  helpers. All 119 pre-existing scheduler helpers are preserved, and the 11
  selected frozen Wave 7 scheduler, wait-queue, completion, and publication
  Rust functions remain code-identical.

  Focused evidence records 16 boots and 112 passing cases with no skips or
  failures, plus ten exact single-case selector boots passing 10/10. Native
  and PREEMPT_RT adjacent matrices each contain eight boots selecting 140
  cases: 133 pass and seven SMP1 cases skip because they require two online
  CPUs. ``timer_wheel`` crosses the sole production caller edge;
  ``sched_wake``, ``timerqueue``, and ``tick_broadcast_state`` cover scheduler
  wake, linked timer ordering, and per-CPU tick transitions. A frozen
  ``hrtimer_core`` RT failure and warning reproduce with B6 enabled and
  disabled and are recorded separately rather than attributed to B6. All 16
  formal startup boots reach only the expected missing-root panic.

  Fourteen cold ``LLVM=1 W=1`` builds exit zero and reproduce 11 unique
  kernel-doc diagnostics in eight untouched baseline files. Every diagnostic
  is classified against unchanged paths, with no B6 source diagnostic; the
  final 14-tree incremental matrix builds with zero diagnostic lines. Strict
  frames restore 44 objects across 14 trees byte-identically. Native and
  Production Clippy restore their objects byte-identically. The 48
  GPL/Proprietary external-module probes reject the private entry, helpers,
  and controls for both license classes, resolve inline and ordinary APIs,
  and reject proprietary GPL-only use. Seven negative package gates reject
  export-class, helper, fallback, direct-definition, leaked-definition, and
  malformed-record mutations.

  Risk: A CPU, runqueue, task, or thread-info projection defect can query the
  wrong target, dereference a non-live idle task, or alter the atomic
  publication. A branch-order defect can wake an offline CPU, query local
  tick state for a remote target, miss a stopped-tick kick, return before
  full-NOHZ continuation, or choose an IPI and trace from different polling
  observations. An inverse or visibility defect can retain a C tail-call
  adapter, let a helper decide policy, expose the entry, helper, or control,
  or lose the complete C fallback or C-only entry.

  Exit condition: Remove a retained boundary only when Rust can own its CPU,
  layout, atomic, IRQ-work, IPI, or trace contract without changing the
  original publication order, racing fetch-or result, caller's offline race,
  export class, or PREEMPT_RT behavior. The package exits only after the
  direct entry, nine helpers, complete C inverse paths, all focused and
  adjacent matrices, startup, strict frames, linked disassembly, external
  ABI, seven negative gates, lint, documentation, and package gate pass.

Native dynamic POSIX clock state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-posix-clock-state`.

  Rust directly defines ``posix_clock_register()``,
  ``posix_clock_unregister()``, ``posix_clock_read()``,
  ``posix_clock_poll()``, ``posix_clock_ioctl()``,
  ``posix_clock_open()``, ``posix_clock_release()``,
  ``pc_clock_adjtime()``, ``pc_clock_gettime()``,
  ``pc_clock_getres()``, and ``pc_clock_settime()`` in
  ``rust/kernel/posix_clock_state.rs``. Rust owns registration publication
  and failure rollback, zombie transitions, open context and device-reference
  lifetime, file-operation guard and callback dispatch, descriptor lookup,
  write-mode and strict timespec validation order, callback failure recovery,
  and final release. C retains the shared layouts, read-write-semaphore
  operations, character-device and device primitives, allocator, device and
  file references, inode and file layout projections, time validation, nine
  optional driver callback ABI invocations, callback tables, diagnostics,
  GPL export metadata, and complete fallback and C-only implementations. This
  package adds 27 narrow helpers, five C KUnit table accessors, and four
  Native-only Rust KUnit controls.

  The Stage C1 audit rejected the fixed ``timer-wheel-enqueue-state``
  candidate because frozen Wave 7 ``rust/kernel/timer_wheel.rs`` already
  directly defines 19 timer-wheel entries and Wave 5 completed its pending,
  stack-lifetime, and rounding work. It accepted ``posix-clock-state`` as the
  closed dynamic clock lifecycle and ABI boundary in
  ``kernel/time/posix-clock.c`` without reopening timer-wheel ownership.

  ``CONFIG_RUST_POSIX_CLOCK_STATE`` depends on ``RUST`` and ``POSIX_TIMERS``
  and defaults to enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with
  lockdep, and Production Rust objects directly define all eleven entries;
  their C objects define none and retain exactly 27 helpers. Fallback and
  non-direct KASAN keep the complete original C implementation with no
  package helper, Rust entry, or control. C-only constructs the same complete
  C implementation directly with Rust disabled. The two registration entries
  retain their GPL-only public export class through C-owned metadata; the
  five file callbacks, four dynamic clock ABI entries, helpers, and controls
  remain unexported.

  The original fallback region is preserved byte-for-byte after relocating
  only the two configuration-independent GPL export records. The two
  C-owned callback tables retain no entry body in Native builds and point
  directly at Rust definitions. Post-open failure injection pairs a
  successful driver open with its driver release callback before dropping
  an acquired device reference or freeing the unpublished context.

  Focused tests cover registration failure, lifecycle and zombie rejection,
  open callback failure, read/poll/ioctl dispatch, the four file-backed clock
  ABI entries and validation precedence, descriptor teardown, all six Native
  failure points with recovery, and four-worker concurrent dispatch. Adjacent
  tests exercise ``posix_timer_clock_state``, ``posix_cpu_timer_state``,
  ``timerfd_state``, and ``alarmtimer_state`` across Native and PREEMPT_RT
  configurations. Every focused case enters the selected implementation
  through the published file-operation or dynamic-clock table. The final
  matrices passed 13 builds, 14 focused starts with 106 selected cases and no
  failure, eight exact selectors, 16 adjacent starts with 92 selected cases
  per configuration, 16 startup boots, 41 strict-frame objects, 48
  external-module probes, and seven negative gates. The package document
  records the evidence details.

  Risk: A layout or identity defect can select the wrong clock or accept a
  non-clock file. A lock, publication, lifetime, or rollback defect can expose
  a device or zombie state out of order, miss a paired driver release, free a
  context while a callback uses it, or release a device or file reference
  twice. A dispatch defect can reverse permission and timespec validation,
  change a missing-callback error, release a guard early, or truncate a
  callback result. An inverse or export defect can retain a C adapter, change
  the GPL classes, expose an internal symbol, or lose complete fallback or
  C-only behavior.

  Exit condition: Remove a retained boundary only when Rust can own its named
  layout exchange, semaphore, device, reference, allocator, validation, or
  callback primitive without changing the public structure ABI, lock and
  publication order, reference lifetime, callback result contract, or export
  class. The package exits only after all eleven direct entries, 27 helpers,
  five test-only table accessors, complete C fallback and C-only
  implementations, all build and test
  matrices, startup, strict frames, object and disassembly ownership,
  external-module ABI, seven negative gates, lint, documentation, and package
  gates pass.

Native timer tick-device state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-tick-device-state`.

  Rust directly defines ``tick_get_device()``,
  ``tick_is_oneshot_available()``, ``tick_handle_periodic()``,
  ``tick_setup_periodic()``, ``tick_install_replacement()``,
  ``tick_check_replacement()``, ``tick_check_new_device()``,
  ``tick_broadcast_oneshot_control()``, ``tick_cpu_dying()``,
  ``tick_shutdown()``, ``tick_suspend_local()``, ``tick_resume_local()``,
  ``tick_suspend()``, ``tick_resume()``, ``tick_freeze()``,
  ``tick_unfreeze()``, ``tick_program_event()``, ``tick_resume_oneshot()``,
  ``tick_setup_oneshot()``, ``tick_switch_to_oneshot()``,
  ``tick_oneshot_mode_active()``, and ``tick_init_highres()`` in
  ``rust/kernel/tick_device_state.rs``. Rust owns replacement selection,
  module-reference rollback, periodic and one-shot setup, handler and expiry
  preservation, deadline programming and retry, accounting dispatch, suspend
  and resume order, last/first-CPU freeze decisions, timekeeping ownership
  handoff, shutdown publication, and final device detachment. C retains the
  shared tick and clock-event layouts, per-CPU lookup, CPU masks and IRQ
  affinity, raw locks and seqcounts, field projections, timekeeping and
  scheduler callback bridges, diagnostics, module references, GPL export
  metadata, and complete fallback and C-only implementations. The package
  adds 58 narrow helpers and four Native-only Rust KUnit controls.

  The Stage C2 audit rejected the fixed ``hrtimer-schedule-state`` candidate
  because frozen Wave 5 and Wave 7 ``rust/kernel/hrtimer_core.rs`` already
  directly defines the schedule, cancellation, expiry, callback, interrupt,
  rearm, next-event, migration, and sleeper state. It accepted
  ``tick-device-state`` as the remaining direct C tick-device state in
  ``kernel/time/tick-common.c`` and ``kernel/time/tick-oneshot.c`` without
  reopening the frozen clock-event, tick-broadcast, hrtimer, or CPU-hotplug
  boundaries.

  ``CONFIG_RUST_TICK_DEVICE_STATE`` depends on ``RUST``,
  ``GENERIC_CLOCKEVENTS``, ``TICK_ONESHOT``,
  ``RUST_CLOCKEVENT_STATE``, and the frozen broadcast prerequisite when
  broadcast is configured, and defaults to enabled. Native, KASAN Native,
  KCSAN, PREEMPT_RT with lockdep, Production, and adjacent Rust objects
  directly define all configured entries; their C objects define none and
  retain exactly 58 helpers. Fallback, non-direct KASAN, Fallback-test, and
  KASAN-test retain the complete original C implementation with no package
  helper, Rust entry, or Rust control. C-only builds the same complete C
  implementation directly with Rust disabled. The source delta is
  insertion-only relative to Stage C1, preserving the original fallback lines.

  ``tick_broadcast_oneshot_control()`` remains the single GPL-only export
  through C-owned metadata. The other 21 entries, all helpers, and all test
  controls remain unexported. No C public entry tail-calls an implementation
  private Rust function.

  Focused tests cover replacement selection, one-shot and periodic setup,
  four-worker SMP4 concurrency, module-reference and exchange rollback,
  programming failure recovery, nested freeze and resume, suspend/resume and
  shutdown publication, and one-shot transition. Adjacent tests cover
  ``clockevent-state``, ``tick_broadcast_state``, ``hrtimer_core``,
  ``timerfd_state``, ``timerqueue``, and ``alarmtimer_state`` in Native and
  real PREEMPT_RT roles. Every case enters a selected production definition
  directly.

  The bounded KUnit fixture is task-owned and IRQ-guarded. A failed isolated
  selector exposed deferred hrtimer rearm at IRQ exit while a global fake
  context still named a NULL test event device. The fixture now disables
  local interrupts before publishing the fake context, clears it before
  restoring interrupts, and uses the same cleanup for explicit completion,
  failed assertions, and KUnit actions. Other CPUs reject the owner check,
  and deferred work cannot execute on the owning CPU while its context is
  live. Five consecutive isolated SMP4 selector runs after the correction
  passed without a fatal diagnostic.

  The final matrices passed 13 ``LLVM=1 W=1`` roles with zero diagnostics;
  14 focused starts selecting 96 cases with 89 passes, seven expected SMP1
  skips, and no failures; nine exact single-case selector boots; 24 adjacent
  starts selecting 292 cases with 290 passes, two expected skips, and no
  failures; and 16 startup-only SMP1/SMP4 boots with only the expected
  missing-root panic. Object, disassembly, export, helper/adapter, and
  external-module audits prove all configured direct entries, exact helper
  ownership, complete inverse bodies, one GPL-only entry, and 21 unexported
  entries. The package document records the full evidence.

  Risk: A selection or module-reference defect can replace a better device,
  leak or double-release ownership, or change the current device before a
  failed transaction completes. A setup or programming defect can publish a
  handler before registration, skip seqcount retry or one-shot reactivation,
  advance the wrong deadline, or return before the underlying callback
  accepts it. A suspend, freeze, handoff, or shutdown defect can reverse
  local/broadcast order, leak freeze depth, call timekeeping on the wrong CPU,
  or expose a NULL event pointer before exchange. A fixture defect can let
  real timer interrupts consume a test-bound tick device.

  Exit condition: Remove a retained boundary only when Rust can own its named
  layout, per-CPU lookup, raw lock, seqcount, mask, affinity, field exchange,
  timekeeping, scheduler, hrtimer, diagnostic, or export primitive without
  changing the public layout ABI, lock and publication order, callback result
  contract, or export class. The package exits only after all configured
  entries are direct Rust definitions, C retains exactly 58 helpers and no
  selected body, complete fallback and C-only implementations remain, and all
  build, focused, adjacent, startup, strict-frame, object, disassembly,
  external-module ABI, negative-gate, lint, documentation, and package checks
  pass.

Native NTP frequency and phase state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-ntp-frequency-state`.

  Rust directly defines ``ntp_clear()``, ``ntp_tick_length()``,
  ``ntp_get_skew_delta()``, ``ntp_drain_skew()``, ``ntp_get_next_leap()``,
  ``second_overflow()``, ``ntp_notify_cmos_timer()``, ``ntp_adjtimex()``,
  ``ntp_init()``, ``ntp_tick_adj_setup()``, ``sync_hw_clock()``, and
  ``sync_timer_callback()`` in ``rust/kernel/ntp_frequency_state.rs``. Rust
  owns state clearing and reset publication, frequency recalculation, PLL/FLL
  offset selection, linear and exponential skew draining, opposing-offset
  settlement, leap transition and error growth, timex application and
  response formatting, RTC-window selection, retry and periodic expiry,
  timer/work ordering, boot initialization, and boot-parameter scaling and
  rollback. C retains the shared NTP/timex/audit/callback layouts, live
  storage, NTP and real-time reads, frozen hrtimer and workqueue primitives,
  persistent-clock and RTC-class boundaries, audit and parser helpers,
  diagnostics, the reviewed unowned status observation, and complete
  fallback, C-only, and ``NTP_PPS`` implementations. The package adds 21
  narrow helpers and four Native-only Rust KUnit controls.

  ``CONFIG_RUST_NTP_FREQUENCY_STATE`` depends on ``RUST``,
  ``RUST_HRTIMER_ENTRY``, ``!NTP_PPS``, and
  ``GENERIC_CMOS_UPDATE || RTC_SYSTOHC``, and defaults to enabled. Native,
  KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent Rust
  objects directly define all 12 entries; their C objects retain exactly 21
  helpers and no selected body. Fallback, non-direct KASAN, Fallback-test, and
  KASAN-test retain the complete original C implementation with no package
  helper, Rust entry, or Rust control. C-only builds that implementation with
  Rust disabled. A ``CONFIG_NTP_PPS`` fallback separately retains the original
  C package, unexported ``__hardpps()`` state, and ordinary exported
  ``hardpps()`` wrapper.

  All 12 selected entries are unexported. The PPS fallback preserves the
  original ordinary ``hardpps()`` export and GPL-only calling contract. No C
  public entry tail-calls a private Rust implementation.

  Focused tests cover frequency recalculation and skew drains, timex
  application and leap transitions, RTC window and retry policy,
  boot-parameter parse failure and rollback, Native-only persistent-clock and
  RTC failure recovery, and four-worker SMP4 concurrency. Adjacent tests cover
  ``timekeeping_read_state``, ``posix-timer-clock-state``,
  ``posix_cpu_timer_state``, ``tick_device_state``, ``timerfd_state``, and
  ``clockevent-state`` in Native and real PREEMPT_RT roles.

  The final matrices passed 14 ``LLVM=1 W=1`` roles with zero diagnostics; 14
  focused starts selecting 78 cases with 71 passes, seven expected SMP1 skips,
  and no failures; 24 adjacent starts selecting 236 cases with 234 passes,
  two expected skips, and no failures; and 16 startup-only SMP1/SMP4 boots
  with only the expected missing-root panic. Object and disassembly audits,
  26 helper/adapter checks, 62 external-module probes, and 46 strict-frame
  objects prove direct Rust ownership, exact helper retention, complete
  inverse bodies, unexported selected entries, and the retained PPS export
  class. The package document records all lint, documentation, negative-gate,
  and package evidence.

  Risk: An arithmetic or transition defect can publish the wrong frequency,
  lose an independent adjustment, corrupt leap or error state, or leave a
  partially applied timex request. A callback-order defect can queue work
  while the timer is still outstanding, republish a timer before the current
  attempt completes, or lose a retry after a hardware failure. A hardware
  boundary defect can change persistent/RTC fallback order, local-time
  adjustment, retry interval, or device-open lifetime. A test-fixture scope
  defect can let a real callback consume fake NTP state.

  Exit condition: Remove a retained boundary only when Rust can own its named
  layout, live storage, clock read, hrtimer or workqueue primitive, hardware
  boundary, audit or parser ABI, diagnostic, reviewed observation, or export
  contract without changing lock or publication order, callback lifetime or
  result, hardware fallback semantics, or public export class. The package
  exits only after all selected entries are direct Rust definitions, C retains
  exactly 21 narrow helpers and no selected body, complete fallback, C-only,
  and PPS implementations remain, and all build, focused, failure, adjacent,
  startup, strict-frame, object, disassembly, external-module ABI, negative
  gate, lint, documentation, and package checks pass.

Native time namespace state
  Status: ``migrated``.

  Evidence: :doc:`native-wave8-time-namespace-state`.

  Rust directly defines ``do_timens_ktime_to_host()``, ``copy_time_ns()``,
  ``free_time_ns()``, ``timens_on_fork()``, ``proc_timens_show_offsets()``,
  ``proc_timens_set_offset()``, ``time_ns_init()``, ``timens_get()``,
  ``timens_for_children_get()``, ``timens_put()``, ``timens_install()``, and
  ``timens_owner()`` in ``rust/kernel/time_namespace_state.rs``. Rust owns
  bounded ktime conversion, namespace sharing and clone publication, complete
  allocation rollback, final release, task-locked reference acquisition, fork
  and install transitions, proc display and offset validation, freeze policy,
  and owner lookup. C retains randomized layouts, allocation and namespace
  tree state, task/nsproxy and offset locks, reference and ucount accounting,
  VDSO handoff, clock reads, capability predicates, seq-file and error-pointer
  ABI, export metadata, and complete fallback, C-only, and ``TIME_NS=n``
  implementations. The package adds 45 narrow helpers and four Native-only
  Rust KUnit controls.

  ``CONFIG_RUST_TIME_NAMESPACE_STATE`` depends on ``RUST`` and ``TIME_NS``,
  and defaults to enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with
  lockdep, Production, and adjacent Rust objects directly define all 12
  entries; their C objects retain exactly 45 helpers and no selected body.
  Fallback, non-direct KASAN, Fallback-test, and KASAN-test retain the complete
  original C implementation with no package helper, Rust entry, or Rust
  control. C-only builds that implementation with Rust disabled. The
  ``TIME_NS=n`` role resolves the package option to ``n`` and contains neither
  the namespace object nor any selected ABI.

  ``do_timens_ktime_to_host()`` retains its GPL-only export through the
  unchanged C export site. The other eleven entries, all helpers, and all test
  controls are unexported. No C public entry tail-calls a private Rust
  implementation.

  Focused tests cover ktime bounds, clone sharing and rollback closure, final
  release order, install and proc access, offset validation and freeze,
  failure injection and fork recovery, and four-worker SMP4 concurrency.
  Adjacent tests cover ``time_namespace_state``, ``pid_namespace_state``,
  ``user_namespace_state``, ``unshare_setns_state``, ``nsproxy_lifecycle``,
  ``timerfd_state``, and ``posix-timer-clock-state`` in Native and real
  PREEMPT_RT contexts.

  The final matrices passed 14 ``LLVM=1 W=1`` roles with zero compiler
  diagnostics; 18 focused starts selecting 126 cases with 117 passes, nine
  expected SMP1 skips, and no failures; 28 adjacent starts selecting 248 cases
  with 246 passes, two expected skips, and no failures; and 16 startup-only
  SMP1/SMP4 boots with only the expected missing-root panic. Object,
  disassembly, helper/adapter, export, external-module ABI, and strict-frame
  audits prove direct Rust ownership, the exact 45-helper boundary, complete
  inverse bodies, the GPL-only public entry, and the eleven internal entries.

  Risk: A reference, allocation, or rollback defect can leak or double-release
  a namespace, ucount, user namespace, embedded common object, or VDSO page.
  A lock or publication defect can expose an unvalidated offset, freeze
  offsets while writing them, replace a namespace before acquiring its
  successor reference, or perform an unsafe metadata read outside the
  retained lock.

  Exit condition: Remove a retained boundary only when Rust can own its named
  layout, allocator or RCU operation, lock, reference count, nsproxy or task
  primitive, VDSO freeze handoff, clock read, capability check, display ABI,
  or export contract without changing the public layout, lock and publication
  order, reference lifetime, rollback behavior, or export class. The package
  exits only after all 12 selected entries are direct Rust definitions, C
  retains exactly 45 narrow helpers and no selected body, complete Fallback
  and C-only implementations remain, and all build, focused, failure,
  concurrency, adjacent, startup, strict-frame, object, disassembly,
  external-module ABI, negative-gate, lint, documentation, and package checks
  pass.

Native clocksource suspend state
--------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-clocksource-suspend-state`.

Rust directly defines ``clocksource_start_suspend_timing()``,
``clocksource_stop_suspend_timing()``, ``clocksource_suspend()``,
``clocksource_resume()``, ``clocksource_is_suspend()``,
``__clocksource_suspend_select()``, and ``clocksource_suspend_select()`` in
``rust/kernel/clocksource_suspend_state.rs``. Rust owns suspend-source rating,
replacement and fallback decisions, timing snapshot publication, enable and
disable decisions, elapsed-cycle acceptance, callback order, injected-failure
rollback, and watchdog resume handoff. C retains clocksource layouts and list
nodes, callback and cycle-conversion ABI, warnings, the registration mutex,
lock-phase rules, and complete Fallback and C-only implementations. The
package retains 23 narrow helpers and four Native-only Rust KUnit controls.

``CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE`` depends on ``RUST`` and defaults to
enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production,
and adjacent Rust objects directly define all seven entries and reference
exactly 23 helpers. Fallback, non-direct KASAN, Fallback-test, and KASAN-test
compile the complete C state machine with no package helper, direct Rust
entry, or Rust control. C-only and C-only-test disable Rust and compile that
same implementation directly. All seven C entry definitions remain present
in Fallback and C-only objects.

All seven entries, all 23 helpers, and all test controls are unexported. The
retained ``EXPORT_SYMBOL_GPL(clocks_calc_mult_shift)`` and ordinary
``EXPORT_SYMBOL(clocksource_unregister)`` keep their original license classes.
No C public entry tail-calls a private Rust implementation.

Focused tests cover replacement selection, non-stop warnings, failed enable
rollout, forward/equal/backward timing, callback order, six Native failure
injections with rollback recovery, and four-worker SMP4 concurrency. Adjacent
tests cover ``clocksource_suspend_state``, ``clockevent-state``,
``clocksource_watchdog_state``, ``timekeeping-write-state``,
``tick_device_state``, and ``ntp_frequency_state`` in Native and real
PREEMPT_RT configurations.

The final matrices passed 13 ``LLVM=1 W=1`` roles with zero compiler
diagnostics; 18 focused starts selecting 108 cases with 99 passes, nine
expected SMP1 skips, and no failures; 24 adjacent starts selecting 192 cases
with 186 passes, six expected SMP1 skips, and no failures; and 16
startup-only SMP1/SMP4 boots with only the expected missing-root panic.
Object, disassembly, helper/adapter, export, external-module ABI, and
strict-frame audits prove direct Rust ownership, the exact 23-helper
boundary, complete Fallback and C-only implementations, unexported entries,
and unchanged GPL-only and ordinary exports. The adjacent final run used
serial KVM acceleration to exercise the frozen ``clockevent-state`` suite's
100-microsecond expiry without changing that suite or its implementation.

Risk: A selection defect can choose a stopping source, preserve a source that
an ordinary fallback removed, miss a warning, or publish the wrong current
pointer. Timing or callback-order defect can publish before enable succeeds,
accept an equal or backward cycle, omit required disable cleanup, reverse
callback order, omit watchdog resume, or call a callback after release. An
export or fallback defect can expose a helper or selected entry, change the
retained GPL or ordinary class, call back into Rust from C, or lose an
internal C state boundary.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, list entry, callback ABI, cycle conversion, diagnostic, lock phase,
watchdog handoff, or export contract without changing public layout, timing
semantics, callback lifetime and order, rollback behavior, or export class.
The package exits only after all seven entries are direct Rust definitions,
C retains exactly 23 helpers and no selected body in direct roles, complete
Fallback and C-only implementations remain, and all build, focused, failure,
concurrency, adjacent, startup, strict-frame, object, disassembly,
external-module ABI, negative-gate, lint, documentation, and package checks
pass.

Native softirq action state
---------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-softirq-action-state`.

Rust directly defines 15 non-RT generic softirq production entries in
``rust/kernel/softirq_action_state.rs``: registration, pending-bit raise,
non-RT dispatch, architecture stack entry, invocation selection, tasklet
initialization, forced timer handling, and ksoftirqd/ktimerd control. Rust
owns publication order, callback selection and invocation order, bounded
restart and wake policy, context and preemption-count restoration,
injected-failure rollback, and final cleanup. C retains the public action and
per-CPU pending layouts, projections, interrupt and context primitives,
callbacks, accounting and tracepoints, architecture stack switching,
tasklet queue initialization, daemon registration and teardown, and complete
Fallback, C-only, and PREEMPT_RT implementations. The package retains exactly
47 narrow helpers and eight Native-only Rust KUnit controls.

``CONFIG_RUST_SOFTIRQ_ACTION_STATE`` depends on ``RUST``, ``!PREEMPT_RT``, and
``IRQ_FORCED_THREADING`` and defaults to enabled. Native, KASAN Native, KCSAN,
Production, and Native adjacent Rust objects directly define all 15 entries
and reference exactly 47 helpers. Fallback, KASAN Fallback, and C-only keep
Rust disabled for this state and compile the complete original non-RT C
machine with no helper or selected Rust definition. The temporary
Fallback-test, KASAN-test, and C-only-test roles exercise the public
inverse behavior before their formal trees are restored. PREEMPT_RT with
lockdep resolves the non-RT package and focused test option off and retains
its independent local-lock, preemptible-BH, softirq-flush, ksoftirqd, and
ktimerd implementation.

All 15 selected entries are unexported; ``__do_softirq()`` retains
``.softirqentry.text`` and ``softirq_init()`` retains ``.init.text``. All 47
helpers and all eight Native controls are also unexported. The retained
ordinary ``_local_interrupt_save_state()`` API links for both external-module
license classes, while retained GPL-only ``irq_work_sync()`` links only for
GPL modules in Native, Fallback, C-only, and Production. No public C entry
tail-calls a private Rust body.

Focused tests cover registration publication and rollback, coalescing and
wake suppression, ascending dispatch and bounded restart, callback preemption
repair, failure injection with clean retry, daemon handoff and production
daemon state, public raise and empty dispatch, architecture entry selection,
and isolated four-worker SMP4 concurrency. Fallback, KASAN-test, and C-only
cases exercise only public inverse entries and restore every per-CPU bitmap.
Adjacent tests cover ``tasklet_lifecycle``, ``irq-thread-state``,
``irq_work``, ``hrtimer_core``, ``timerqueue``, and
``rcu_callback_lifecycle`` in Native, Fallback-test, and real PREEMPT_RT
roles.

The final build matrix passes nine ``LLVM=1 W=1`` roles with zero compiler
diagnostics. The focused matrix starts 12 kernels, selects 66 cases, passes
63, skips three expected SMP1 concurrency cases, and fails none. Fifteen
exact selectors pass. The adjacent matrix starts 36 kernels, selects 356
cases, passes 346, skips ten expected SMP1 concurrency cases, and fails none.
All 16 startup-only SMP1/SMP4 boots produce only the expected missing-root
panic. Nine trees pass strict-frame checks on 32 objects with configuration
and object bytes restored unchanged. Object, helper/adapter, export, and
disassembly audits prove 15 direct Rust definitions, exactly 47 referenced
helpers, no selected C body in direct roles, complete inverse and RT bodies,
the exact section placement, no unexpected export, and direct relocations to
the Rust stack entry. All 48 external-module probes and all seven negative
gates pass or reject their intended mutations.

Risk: A layout or projection defect can corrupt a per-CPU pending bitmap,
select the wrong callback, or break architecture stack entry. A transition
defect can drop or duplicate published work, invoke callbacks in the wrong
order or context, lose ``PF_MEMALLOC``, skip accounting or lockdep
transitions, repair an unrelated preemption count, mishandle bounded
restarts, wake the wrong daemon, or retain partial state after rollback. A
configuration or ownership defect can expose a helper or control, select C
through an adapter, mix RT state into non-RT Rust, lose a complete fallback
body, or make direct and inverse behavior diverge.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, field, callback ABI, stack-switch contract, context primitive,
accounting transition, registration policy, RT rule, or export metadata
without changing storage ownership, IRQ/preempt semantics, callback lifetime
and order, restart and wake behavior, rollback result, or export class. The
package exits only after direct roles contain all 15 Rust bodies and exactly
47 justified helpers, inverse roles retain the complete C implementation
with no helper or Rust definition leakage, RT retains its independent C
path, and all build, focused failure and concurrency, selector, adjacent,
startup, strict-frame, ownership, disassembly, external-module ABI, seven
negative-gate, lint, documentation, and package checks pass.

Native IRQ descriptor reference state
-------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-irq-descriptor-ref-state`.

Rust directly defines the sparse IRQ descriptor reference and final-release
chain: ``irq_desc_ref_init()``, ``irq_desc_get_ref()``,
``irq_desc_put_ref()``, ``irq_desc_free_rcu()``, ``delayed_free_desc()``, and
``irq_kobj_release()``. Rust owns initial publication, live acquisition,
non-final and final release, the single RCU handoff, delayed kobject release,
fault rollback, and the masks/per-CPU/storage cleanup order. C retains the
sparse descriptor and embedded ``rcuref``, RCU-head, kobject, cpumask, and
per-CPU-statistics layouts; atomic and grace-period primitives; kobject
reference semantics; allocator operations; and the complete sparse Fallback
and C-only implementations. The independent dense static-array path remains
unchanged. The package adds ten narrow helpers and seven Native-only Rust
KUnit controls.

``CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE`` depends on ``RUST`` and
``SPARSE_IRQ`` and defaults to enabled. Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, Production, Native adjacent, and RT adjacent Rust
objects define all six entries and reference all ten helpers. Fallback,
non-direct KASAN, and C-only retain all six complete C bodies with no helper
or Rust state leakage. Fallback-test, C-only-test, and KASAN-test execute the
same public sparse lifecycle through the C entries.

All six entries, ten helpers, and seven controls are unexported. External
module probes compile the unchanged sparse descriptor layout for both license
classes, reject every selected, helper, or control link for both classes, and
show that retained GPL-only ``call_rcu()`` remains GPL-only while ordinary
``kobject_put()`` remains linkable by both. No public C entry tail-calls a
private Rust body.

Focused tests cover initialization, get and put state, three failure
injections with rollback and retry, direct RCU scheduling, delayed kobject
handoff, final cleanup order, the real sparse allocation/teardown lifecycle,
and isolated four-worker SMP4 concurrency. Adjacent tests cover descriptor
action, domain, affinity, thread, IRQ-work, and RCU callback state in Native,
Fallback-test, and real PREEMPT_RT roles. The final matrices pass 13
``LLVM=1 W=1`` roles, 12 focused starts with 36 selected cases and three
expected SMP1 skips, 17 exact-selector starts, 36 adjacent starts with 218
selected cases and seven expected SMP1 skips, and 16 startup-only boots.
Ownership across 13 roles, disassembly across seven direct roles, strict
frames on 36 objects, all 48 external-module probes, and all seven negative
gates pass.

Risk: A reference ordering defect can revive a dead descriptor, drop a live
reference, schedule RCU twice, or free while a reader remains. A callback
defect can publish kobject release before the grace period, reorder mask,
per-CPU, and descriptor cleanup, or clean up twice. A configuration defect can
leak helpers or controls, create a C adapter, alter embedded ABI, or change
dense descriptor semantics.

Exit condition: Remove a retained row only when Rust can own its named layout,
atomic primitive, RCU grace period, kobject reference model, allocator, or
export contract without changing descriptor bytes, reference ordering,
callback ABI, rollback result, or cleanup order. The package exits only after
all six direct definitions, exactly ten referenced helpers, complete sparse
Fallback and C-only paths, independent dense semantics, and every required
build, behavior, concurrency, adjacent, startup, frame, ownership, ABI,
negative-gate, lint, documentation, and package check pass.

Native IRQ chip transition state
--------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-irq-chip-transition-state`.

Rust directly defines thirteen production entries: activation,
managed startup, startup, managed CPU-hotplug restart, mask, mask-ack,
unmask, threaded unmask, disable, shutdown, shutdown-and-deactivation, and
per-CPU enable and disable. Rust owns descriptor state publication, disable
depth, callback selection and ordering, managed activation, resend handling,
warning decisions, failure rollback, and per-CPU bit publication. C retains
the descriptor, IRQ-data, chip, cpumask, and lock layouts; state and mask
projections; callback ABI; warning formatting; the frozen domain, affinity,
and resend entries; and complete Fallback and C-only implementations. The
package retains exactly 21 narrow helpers and fourteen Native-only Rust KUnit
controls.

The Stage D3 audit rejected the fixed ``irq-chip-driver-state`` candidate
because handler installation, flow dispatch, hierarchical delegation, PM
references, and CPU on/offline sweeps belong to unrelated lifecycles. The
accepted replacement owns only the closed transition between an installed
chip and its callback, publication, depth, resend, domain, or per-CPU result.

``CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE`` depends on ``RUST`` and defaults to
enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production,
Native adjacent, and RT adjacent Rust objects define all thirteen entries.
The KUnit direct roles reference all 21 helpers. Production and the formal RT
role compile out the test-only ``percpu_test`` reference and retain the other
20 C helpers. Fallback, non-direct KASAN, and C-only retain all thirteen
complete C bodies with no package helper, direct Rust entry, or Rust test
control leakage.

All thirteen entries, all 21 helpers, and all fourteen controls are
unexported. External modules compile the unchanged descriptor, IRQ-data, and
irqchip layouts for GPL and proprietary licenses, reject every selected,
helper, or control link for both classes, and keep retained GPL-only
``irq_set_affinity()`` distinct from ordinary ``irq_set_chip()``. No public C
entry tail-calls a private Rust body.

Focused tests cover the public real-descriptor lifecycle, startup priority and
affinity order, managed activation and abort decisions, mask/ack/disable/
shutdown state, seven failure points with exact-state rollback and retry, and
isolated four-worker SMP4 concurrency. Adjacent tests cover descriptor
reference, descriptor action, domain, affinity, thread, IRQ-work, and RCU
callback state in Native, Fallback-test, and real PREEMPT_RT roles.

The final matrices pass 13 ``LLVM=1 W=1`` roles with zero package diagnostics;
14 focused starts select 54 cases with 50 passes, four expected SMP1 skips,
and no failures; 13 exact-selector starts pass all 18 selected cases; 42
adjacent starts select 278 cases with 268 passes, ten expected SMP1 skips,
and no failures; and 16 startup-only SMP1/SMP4 boots produce only the expected
missing-root panic. Ownership covers 13 roles, disassembly covers seven direct
roles, strict-frame restoration passes ten trees and 38 objects with exact
configuration and object restoration, all 48 external-module probes pass, and
all seven negative gates reject their intended mutations. Native and
Production Clippy and rustdoc are clean, with restored Rust objects
byte-identical to the formatted build objects.

Risk: A layout or projection defect can corrupt the state word, depth, chip
flags, callback table, or per-CPU mask. A transition defect can publish before
or after the wrong callback, lose managed-shutdown state, invoke EOI or
acknowledgment out of order, omit resend or domain work, or leave partial
state after rollback. A configuration or export defect can leak a helper or
control, retain a C adapter in a direct role, lose a complete fallback, or
expose an unexported boundary.

Exit condition: Remove a retained row only when Rust can own its named layout,
state word, mask, lock contract, callback ABI, frozen domain or resend entry,
diagnostic, allocator, or export metadata without changing descriptor bytes,
transition order, callback lifetime and context, rollback result, or
external-module ABI. The package exits only after all thirteen direct
definitions, the complete 21-helper boundary, full Fallback and C-only
implementations, and every required build, focused, failure, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.

Native IRQ enable and disable state
-----------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-irq-enable-disable-state`.

Rust directly defines eight IRQ nested disable and balanced enable production
entries in ``rust/kernel/irq_enable_disable.rs``: ``disable_irq_nosync()``,
``disable_irq()``, ``disable_hardirq()``, ``disable_nmi_nosync()``,
``__disable_irq()``, ``__enable_irq()``, ``enable_irq()``, and
``enable_nmi()``. Rust owns depth publication, zero-to-one chip-disable
selection, balanced-enable startup selection, warning decisions,
``IRQ_NOPROBE`` publication, NMI alias selection, synchronization ordering,
failure rollback, and final publication. C retains the descriptor, IRQ-data,
chip, state-bit, and lock layouts; descriptor lifetime; state projections;
retained synchronization primitives; diagnostics; frozen D3 chip transitions;
export metadata; and complete Fallback and C-only implementations. The
package retains exactly 15 narrow helpers and nine Native-only Rust KUnit
controls.

The Stage D4 audit rejected the fixed ``irq-manage-state`` candidate because
``kernel/irq/manage.c`` combines observation synchronization, frozen Wave 7
affinity and threaded-action lifecycles, request and action storage, trigger
and wake setup, resource and PM teardown, and the isolated depth protocol.
The accepted replacement owns only the nested disable/enable state transition
and its exact synchronization, warning, rollback, and alias behavior.

``CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE`` depends on ``RUST`` and defaults to
enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production,
Native adjacent, and RT adjacent Rust objects define all eight entries.
KUnit direct roles reference all 15 helpers; Production and the formal RT role
compile out the test-only noprobe read and retain 14 helper references while
C keeps the complete 15-helper inventory. Fallback, non-direct KASAN, and
C-only retain all eight complete C bodies with no direct definition, helper,
or Rust test-control leakage. C-only disables Rust and builds independently.

The four public exports keep their exact categories: ordinary
``disable_irq_nosync()``, ``disable_irq()``, and ``enable_irq()``, and
GPL-only ``disable_hardirq()``. The four internal entries are unexported.
All 15 helpers and nine controls are unexported. External modules compile the
unchanged descriptor, IRQ-data, and irqchip layouts under both licenses, while
retained ``synchronize_irq()`` and ``synchronize_hardirq()`` stay ordinary
exports.

Focused tests cover the public lifecycle, zero/nested/suspended/non-final
depth transitions, no-sync/full/hard-IRQ/NMI synchronization order, direct
NMI alias definitions, three injected failure points with exact rollback and
retry, and four isolated workers executing 64 nested cycles each at SMP4.
Adjacent tests cover the frozen D3 chip transition, D2 descriptor reference
and action state, domain, affinity, threaded IRQ, IRQ-work, and RCU callback
state.

The final matrices pass 13 ``LLVM=1 W=1`` build roles with zero package
diagnostics; 14 focused starts select 54 cases with 50 passes, four expected
SMP1 skips, and no failures; 13 exact-selector starts pass all 18 selected
cases; 52 adjacent starts select 312 cases with 299 passes, 13 expected SMP1
skips, and no failures; and ten formal SMP1/SMP4 startup-only boots produce
only the expected missing-root panic. Ownership covers 13 roles, disassembly
covers seven direct roles, strict-frame restoration passes ten roles and 24
objects with exact configuration and object restoration, all 48
external-module probes pass, and all seven negative gates reject their
intended mutations. Native and Production Clippy and rustdoc are clean, with
restored Clippy objects byte-identical to the formatted final builds.

Risk: A layout or projection defect can corrupt disable depth, suspended or
noprobe state, descriptor lifetime, or synchronization order. A transition
defect can issue a warning at the wrong depth, skip a zero-to-one chip
transition, reorder release and synchronization, or leave state changed after
rollback. A configuration or export defect can leak a helper or control,
retain a C tail-call adapter, omit a direct role, lose C-only support, or
change a public symbol's license category.

Exit condition: Remove a retained boundary only when Rust can own its named
descriptor layout, lock contract, lifetime, state projection, frozen
transition, synchronization primitive, diagnostic, allocator, or export
metadata without changing nested depth, lock order, callback lifetime,
rollback, or external-module ABI. The package exits only after all eight
direct definitions, the complete 15-helper boundary, full Fallback and
C-only implementations, and every required build, behavior, concurrency,
adjacent, startup, frame, ownership, disassembly, ABI, negative-gate, lint,
documentation, and package check pass.

Native IRQ move completion state
--------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-irq-move-completion-state`.

Rust directly defines five unexported production entries in
``rust/kernel/irq_move_completion_state.rs``:
``irq_fixup_move_pending()``, ``irq_force_complete_move()``,
``irq_move_masked_irq()``, ``__irq_move_irq()``, and
``irq_can_move_in_process_context()``. Rust owns pending-state comparison,
online-target selection, pending-bit and target-mask publication, hierarchy
callback selection, mask-move-unmask order, ``-EBUSY`` retry, failure
rollback, and final completion state. C retains descriptor, IRQ-data, chip,
pending-mask, and hierarchy layouts; descriptor lifetime and locks; chip and
affinity callback ABIs; frozen affinity programming; cpumask, CPU-online, and
diagnostic primitives; export metadata; and complete Fallback and C-only
implementations. The package retains exactly 21 narrow helpers and seven
Native-only Rust KUnit controls.

The Stage D5 audit rejected the fixed ``irq-pending-state`` candidate because
it crossed frozen Wave 7 ``irq-resend`` pending and replay state, frozen Wave 7
``irq-affinity-state`` pending-move creation, and x86 APIC vector completion
with target CPU/vector storage, timers, remote-IRR acknowledgment, and
architecture callbacks. The accepted replacement owns only generic completion
after those pending producers.

``CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE`` depends on ``RUST``, ``SMP``, and
``GENERIC_PENDING_IRQ`` and defaults to enabled.
``CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``GENERIC_PENDING_IRQ`` and defaults to ``KUNIT_ALL_TESTS``. Native, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, Production, Native adjacent, and RT
adjacent Rust objects define all five entries. Native, KASAN Native, KCSAN,
Native adjacent, and RT adjacent KUnit roles register the focused fixture and
contain all seven controls. Fallback, non-direct KASAN, Fallback-test,
C-only-test, and KASAN-test retain the complete original C state machine with
no direct Rust definition, helper, or control leakage. C-only disables Rust
and builds independently.

All five selected entries, 21 helpers, and seven controls are unexported. The
ordinary ``irq_set_chip()`` and GPL-only ``irq_set_affinity()`` exports remain
independent link probes. Both module license classes compile the unchanged
descriptor, IRQ-data, and irqchip layouts, link the ordinary export, reject
the GPL-only export without a GPL license, and reject every selected or
private symbol.

Focused tests cover the public lifecycle, pending absence and online-target
selection, forced cleanup, per-CPU rejection, empty and absent-callback exits,
``-EBUSY`` target preservation and retry, disabled and already-masked active
moves, callback order, hierarchy selection, deferred-move capability, three
injected failure points with rollback and retry, and four isolated workers
executing 64 cycles each at SMP4. Adjacent tests cover the frozen affinity
producer, D4 enable-disable state, D3 chip transitions, D2 descriptor
lifetime, domain and threaded ownership, CPU-hotplug migration, and frozen
Wave 7 resend separation.

The final matrices pass 13 ``LLVM=1 W=1`` build roles with zero package
diagnostics; 14 focused starts select 54 cases with 50 passes, four expected
SMP1 skips, and no failures; 13 exact-selector starts pass all 18 selected
suite/case results; 80 adjacent starts select 378 cases with 366 passes, 12
expected SMP1 skips, and no failures; and ten formal SMP1/SMP4 startup-only
boots produce only the expected missing-root panic. Ownership covers 13 roles,
disassembly covers seven direct roles, strict-frame restoration passes ten
roles and 24 objects with exact configuration and object restoration, all 48
external-module probes pass, and all seven negative gates reject their
intended mutations. Native and Production Clippy and rustdoc are clean, with
restored Clippy objects byte-identical to the formatted final builds.

Risk: A pending or ordering defect can lose or retain a target mask, clear the
pending bit on a failed move, program affinity while masked incorrectly,
invoke the wrong hierarchy callback, or leave partial state after rollback. A
configuration or metadata defect can retain a C tail-call adapter, leak a
helper or control, omit a direct role, lose C-only support, or change an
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

Native RCU work state
---------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-rcu-work-state`.

Rust directly defines three production entries in
``rust/kernel/rcu_work_state.rs``:
``rcu_work_rcufn()``, ``queue_rcu_work()``, and
``flush_rcu_work()``. Rust owns PENDING admission, duplicate and
disabled-inner-work rejection, target and callback publication order,
post-grace workqueue ordering, pending and idle flush selection, failure
rollback, and final publication. C retains work, RCU, and workqueue layouts;
atomic and IRQ primitives; callback and barrier ABIs; frozen workqueue queue
and flush implementations; workqueue lifetime and disabled-work diagnostics;
ordinary export metadata; and complete Fallback and C-only implementations.
The package retains exactly 15 narrow helpers and four Native-only Rust KUnit
controls.

The Stage D6 audit rejected the fixed ``delayed-work-state`` candidate because
delayed-work expiry, ordinary work cancellation, disabling, synchronous
draining, and re-enable operations share the governing ``work_struct`` state
word and workqueue execution core. Migrating only the delayed-work alias would
leave those C state machines in place, while expanding the package would
absorb the general workqueue lifecycle. The accepted replacement owns only
the closed RCU grace-period to frozen workqueue handoff.

``CONFIG_RUST_RCU_WORK_STATE`` depends on ``RUST`` and defaults to enabled.
``CONFIG_RCU_WORK_STATE_KUNIT_TEST`` depends on ``KUNIT`` and defaults to
``KUNIT_ALL_TESTS``. Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
Production, Native adjacent, and RT adjacent Rust objects define all three
entries. Native, KASAN Native, KCSAN, Native adjacent, and RT adjacent KUnit
roles register the focused fixture and contain all four controls. The
Production and formal PREEMPT_RT non-test roles compile out artificial
failure injection and reference 14 helpers; the direct KUnit roles retain all
15 helpers and save/restore rollback.

Fallback, non-direct KASAN, Fallback-test, C-only, C-only-test, and KASAN-test
retain the complete original callback, queue, and flush bodies with no
direct Rust definition, helper, or control leakage. C-only disables Rust and
builds independently. ``queue_rcu_work`` and ``flush_rcu_work`` retain their
ordinary export class in Native, Fallback, C-only, and Production.
``rcu_work_rcufn``, all 15 helpers, and all four controls are unexported.
Retained ``queue_work_on()`` remains ordinary and retained ``flush_work()``
remains GPL-only, providing independent export-class probes.

Focused tests cover the public lifecycle, duplicate admission, pending flush
behind a blocked workqueue item, idle flush, all three injected failures with
rollback and clean retry, eight reuse cycles, and four isolated workers
performing eight cycles each at SMP4 with 32 total completed items. Adjacent
tests cover the frozen RCU callback lifecycle, ordinary work lifecycle,
worker-pool lifecycle, rescuer state, and RCU tasks state in Native, inverse,
KASAN, and real PREEMPT_RT roles.

The final matrix passes 13 ``LLVM=1 W=1`` build roles with zero package
diagnostics; 14 focused starts select 54 cases with 50 passes, four expected
SMP1 skips, and no failures; 13 exact-selector starts pass all 18 selected
suite/case results; 50 adjacent starts select and pass all 298 cases; and ten
formal SMP1/SMP4 startup-only boots produce only the expected missing-root
panic. Ownership covers 13 roles, disassembly covers seven direct roles,
strict-frame restoration passes ten roles and 24 objects with exact
configuration and object restoration, all 48 external-module probes pass, and
all seven negative gates reject their intended mutations. Native and
Production Clippy and rustdoc are clean, with restored Clippy objects
byte-identical to the formatted final builds.

Risk: A PENDING, publication, ordering, flush, or rollback defect can admit
one work item twice, publish a callback before its target, execute work before
the grace period, lose the token after an injected failure, wait for the
wrong half, or report an idle/pending result inconsistent with real queue
state. A configuration or metadata defect can retain a C tail-call adapter,
leak a helper or control, compile artificial failures into Production, omit a
direct role, lose C-only support, or change an ordinary export category.

Exit condition: Remove a retained boundary only when Rust can own its named
work or RCU layout, atomic PENDING storage, IRQ-state rule, RCU callback ABI,
grace-period barrier, frozen workqueue entry, disabled-work warning, lifetime
contract, or export metadata without changing callback order, publication,
flush result, rollback, concurrency, or external-module ABI. The package exits
only after all three direct definitions, the complete 15-helper boundary, full
Fallback and C-only implementations, and every required build, focused,
failure, concurrency, adjacent, startup, frame, ownership, disassembly, ABI,
negative-gate, lint, documentation, and package check pass.

Native timecounter state
------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-timecounter-state`.

Rust directly defines ``timecounter_init()``, ``timecounter_read()``, and
``timecounter_read_delta()`` in ``rust/kernel/timecounter_state.rs``. Rust
owns callback order, wrapped cycle-delta calculation, mask selection,
fractional carry, state publication, nanosecond accumulation, and
test-only failure rollback. C retains the public cyclecounter and timecounter
layouts, callback ABI, field projections, inline conversion and adjustment
helpers, GPL export metadata, and complete Fallback and C-only
implementations. The package retains 14 narrow helpers and four Native-only
Rust KUnit controls.

``CONFIG_RUST_TIMECOUNTER_STATE`` depends on ``RUST`` and defaults to enabled.
Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects define all three entries and reference exactly 14 helpers.
Fallback, non-direct KASAN, Fallback-test, and KASAN-test compile the complete
C state machine with no package helper, direct Rust entry, or Rust control.
C-only and C-only-test disable Rust and compile that same implementation
directly. All three C entry definitions remain present in Fallback and C-only
objects.

``timecounter_init`` and ``timecounter_read`` retain their GPL-only export
class. The internal ``timecounter_read_delta`` entry, all 14 helpers, and all
test controls are unexported. Native, Fallback, C-only, and Production expose
the same selected callable symbol set. No C public entry tail-calls a private
Rust implementation.

Focused tests cover initialization and monotonic reads, forward wrap,
full-width masks, high shifts, fractional carry, parity with retained inline
conversion and adjustment helpers, the internal state entry, three Native
failure injections with rollback recovery, and four-worker SMP4 concurrency.
Adjacent tests cover ``clocksource_suspend_state``,
``clocksource_watchdog_state``, ``timekeeping-write-state``,
``clockevent-state``, ``tick_device_state``, and ``ntp_frequency_state`` in
Native and real PREEMPT_RT configurations.

The final matrices passed 13 ``LLVM=1 W=1`` roles with zero compiler
diagnostics; 18 focused starts selecting 108 cases with 99 passes, nine
expected SMP1 skips, and no failures; 24 adjacent starts selecting 192 cases
with 186 passes, six expected SMP1 skips, and no failures; and 16
startup-only SMP1/SMP4 boots with only the expected missing-root panic.
Object, disassembly, helper/adapter, export, external-module ABI, and
strict-frame audits prove direct Rust ownership, the exact 14-helper
boundary, complete Fallback and C-only implementations, both public GPL-only
classes, the unexported internal entry, and unchanged public layouts and
inline APIs.

Risk: A callback, ownership, or publication defect can read the wrong hardware
cycle, let concurrent callers overwrite another caller's anchor, publish a
partial fraction or anchor, wrap a full-width counter incorrectly, or return a
value inconsistent with the public inline conversion and adjustment APIs. A
rollback defect can leave a failed initialization or read partly published.
An export defect can expose the internal entry, a helper, or a test control,
change either GPL-only export class, or let Native and Fallback behavior
diverge.

Exit condition: Remove a retained boundary only when Rust can own its named
layout, field, callback ABI, cycle conversion, inline observation contract,
lock rule, or export metadata without changing public layout, callback and
pointer lifetime, serialization ownership, arithmetic result, publication
order, rollback result, or export class. The package exits only after all
three entries are direct Rust definitions, C retains exactly 14 narrow helpers
and no selected body in direct roles, complete Fallback and C-only
implementations remain, and all build, focused, failure, concurrency,
adjacent, startup, strict-frame, object, disassembly, external-module ABI,
negative-gate, lint, documentation, and package checks pass.

Native scheduler autogroup state
--------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-sched-autogroup-state`.

Rust directly defines thirteen production entries in
``rust/kernel/sched_autogroup.rs``. They own autogroup initialization and
final free; root-group and exiting-task selection; signal attachment of a
created autogroup; detachment to the permanent default; signal-lock
publication and movement of every thread; fork and exit reference transfer;
the boot-time ``noautogroup`` switch; nice authorization, rate limiting,
shares transaction, and rollback; reference-pinned proc display; and path
formatting. C retains the shared inter-object layouts, ``kref`` and rwsem
primitives, signal-handler locks and thread traversal, frozen scheduler
task-group creation/online/release/destroy/move/shares operations, RT alias
handling, policy and throttle state, security and capability checks, sysctl
and proc registration, formatting, RCU free execution, export metadata, and
the complete Fallback and C-only implementations. The package retains
exactly 54 narrow helpers and five Native-only Rust KUnit controls.

``CONFIG_RUST_SCHED_AUTOGROUP_STATE`` depends on ``RUST`` and
``SCHED_AUTOGROUP`` and defaults to enabled.
``CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST`` depends on ``KUNIT`` and
``SCHED_AUTOGROUP`` and defaults to ``KUNIT_ALL_TESTS``. Native, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, Production, Native adjacent, RT
adjacent, and RT-group direct Rust objects define all thirteen entries and
reference all 54 helpers. Native, KASAN Native, KCSAN, Native adjacent, RT
adjacent, and RT-group KUnit roles contain all five Rust controls.

Fallback, non-direct KASAN, Fallback-test, C-only, C-only-test, and KASAN-test
retain the complete original C implementation with no selected Rust
definition or control leakage. Twelve original C entry bodies remain in
``kernel/sched/autogroup.c``; the original binary-tree
``autogroup_task_group()`` fallback remains in ``kernel/sched/autogroup.h`` as
a noinline C object so its ownership is observable without making fallback
call Rust. C-only disables Rust and builds independently. Disabling
``SCHED_AUTOGROUP`` retains the original no-op inline path and exposes no
package definition, helper, or control.

``sched_autogroup_create_attach`` and ``sched_autogroup_detach`` retain their
ordinary export class. The other eleven entries, all 54 helpers, and all five
controls remain unexported. The two ordinary export records and Rust
automatic-export suppression keep Native, Fallback, C-only, and Production
tables identical. The retained GPL-only ``flush_work()`` probe independently
checks module license classification.

Focused tests cover the complete public lifecycle, delayed reference release,
selection under enabled, disabled, and exiting states, successful and rolled
back nice transactions, all five injected failures with clean retry, and four
isolated workers performing eight create/detach cycles each at SMP4. Exact
selectors separately run the full Native suite and each case, plus suite and
public-case probes through Fallback, C-only, and KASAN. Adjacent tests cover
``signal_struct_copy``, ``task_exit_orchestration``,
``cgroup_exit_sequence``, ``task_group_exit_sync``, ``sched_uclamp``, and
``sched_cfs_bandwidth`` across Native, Fallback, C-only, KASAN, and real
PREEMPT_RT roles.

The final matrices passed 15 ``LLVM=1 W=1`` roles with zero compiler
diagnostics; 18 focused starts selected 78 cases with 72 passes, six expected
SMP1 skips, and no failures; 13 exact-selector starts selected all 18 expected
suite/case results; 60 accepted adjacent starts selected and passed all 286
effective cases with no skip or fail; and ten startup-only SMP1/SMP4 frames
contained only the expected missing-root panic. One initial RT-adjacent SMP4
display run returned before the KTAP suite conclusion under twenty concurrent
QEMU instances; the exact configuration passed 3/3 in a direct replay, and the
complete RT-adjacent role then passed all 12 starts at lower concurrency. Both
the truncated log and successful replays remain archived.

Object ownership covers 15 roles and proves exact direct/fallback ownership,
54 helpers, and five controls. Linked disassembly covers eight direct roles.
Strict-frame restoration covers 11 roles and 38 objects with identical
configuration bytes, strict ``FRAME_WARN`` builds, and restored object hashes.
All 48 external-module probes pass, and all seven negative gates reject their
intended mutation. Native and Production Clippy and rustdoc are clean;
restored Native and Production objects are byte-identical to their formatted
builds. Rustfmt, focused Sphinx, changed-hunk clang-format, strict checkpatch,
diff, and commit-email checks pass.

Two narrowly scoped adjacent-test support commits are part of the baseline.
They make ``task_exit_orchestration`` wait for the final dead counter after
``kthread_stop_put()`` and guard that wait for inverse builds where the test
has no observation fields. The production task-exit state machine was not
changed.

Risk: A reference or publication defect can free an autogroup while another
signal owns it, expose a signal pointer before its replacement reference
exists, leave a failed thread move in the new group, move threads in the wrong
order, or lose RT aliases. A nice or display defect can leak a reference,
publish nice state without its shares transaction, omit the autogroup rwsem,
bypass the throttle, or return a partial path. A configuration or metadata
defect can retain a C tail-call adapter, leak a helper or control, omit a
direct entry, lose complete Fallback or C-only support, or change an ordinary
export category.

Exit condition: Remove a retained helper only when Rust can own its scheduler,
signal, reference, rwsem, task-group, policy, proc, security, formatting, or
export boundary without changing layout, lock scope, publication order,
thread movement, rollback, final release, concurrency, or external-module ABI.
The package exits only after all thirteen direct definitions, the complete
54-helper boundary, and five controls pass every build, focused, failure,
concurrency, adjacent, startup, strict-frame, ownership, disassembly, ABI,
negative-gate, lint, documentation, and package gate.

Native scheduler priority-change state
---------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-sched-priority-change-state`.

Rust directly defines ``set_user_nice()``, ``set_load_weight()``,
``sched_change_begin()``, and ``sched_change_end()`` in
``rust/kernel/sched_priority_change.rs``. They own nice admission,
runqueue-lock scope, DL/RT static-priority updates, ordinary and idle weight
selection, direct and callback load publication, normal and effective
priority publication, temporary dequeue and re-enqueue order, class-transition
callback order, preemption and rescheduling decisions, rollback, and lock
release. C retains the task, scheduling-class, runqueue, load-weight,
scheduling-context, and temporary storage layouts; task-runqueue lock and
clock update; weight tables and scaling; scheduler callback ABI; frozen queue
operations; export metadata; and complete Fallback and C-only
implementations. The package retains exactly 39 narrow helpers and five
Native-only Rust KUnit controls.

The package header defines ``sched_change_ctx`` and the C-owned
``rust_sched_priority_rq_flags`` lock bridge. The scheduler core proves the
bridge size and offsets match its private ``rq_flags`` with compile-time
assertions, then the retained task-runqueue helpers copy its interrupt flags,
lockdep cookie, and clock state into and out of the private layout. Rust never
inspects the private lock layout and cannot bind it as an opaque zero-sized
object.

``CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE`` depends on ``RUST`` and defaults
to enabled. Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production,
Native adjacent, RT adjacent, and RT-group direct roles compile all four
entries and reference all 39 helpers. Native, KASAN Native, KCSAN, Native
adjacent, RT adjacent, and RT-group KUnit roles contain all five controls.

Fallback, non-direct KASAN, Fallback-test, C-only, C-only-test,
``no-priority-change``, and KASAN-test retain all four original C bodies with
no selected Rust definition, helper, or control leakage. C-only disables
Rust and builds the same bodies independently. ``set_user_nice`` retains its
ordinary export class; the other three entries, all 39 helpers, and all five
controls remain unexported.

Focused tests cover a real lifecycle update, extreme and ordinary weight
selection, idle weights, DL/RT priority rules, matched temporary begin/end
cycles, real scheduling-class transitions through both implementations, all
three ordinary-path failure points, the FIFO and DEADLINE static and weight
rollback paths, clean retry, restored state, and four isolated workers each
performing eight nice-update cycles at SMP4. Adjacent tests cover
``sched_wake``, ``sched_uclamp``, ``sched_cfs_bandwidth``,
``task_exit_orchestration``, ``task_group_exit_sync``, and
``poll_select_state`` across Native, Fallback, C-only, KASAN, and real
PREEMPT_RT roles at SMP1 and SMP4.

Validation accepts only byte-identical Native and Production object
restoration after Clippy and rustdoc, exact runqueue-state restoration in
failure probes, direct Rust symbol ownership, empty direct C entry regions,
complete inverse C bodies, the 39-helper boundary and adapter net change,
unchanged ordinary and private export classes, the C-only independent build,
and all final field, startup, frame, ABI, negative-gate, documentation, and
package checks. The final E2 artifact counts are recorded in the package
checkpoint.

Risk: An incomplete lock bridge can lose interrupt or lockdep state; a wrong
lock or clock sequence can modify a task without its runqueue lock or enqueue
without a valid clock; a weight defect can invoke the wrong class callback;
a priority defect can overwrite an RT-inherited priority or skip the
``prio_changed`` callback; a class-change defect can omit, reverse, or
prematurely run switching and queue hooks; a rollback defect can leave a
partial static priority, weight, or normal priority visible. A configuration
or metadata defect can duplicate an export, expose a private entry or
helper, omit the direct body, or lose complete Fallback and C-only support.

Exit condition: Remove a retained boundary only when Rust can own its named
scheduler layout, runqueue lock or clock state, weight table or scaling,
callback ABI, frozen scheduler operation, or export metadata without changing
the shared layout, interrupt and lockdep restoration, lock scope,
publication order, callback order, queue state, rollback, concurrency, or
external-module ABI. The package exits only after all four direct entries,
C's exactly 39 helpers and five controls, the complete Fallback and C-only
paths, and every build, focused, failure, concurrency, adjacent, startup,
strict-frame, ownership, disassembly, external-module ABI, negative-gate,
lint, documentation, and package check passes.

Native scheduler affinity-change state
--------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-sched-affinity-change-state`.

Rust directly defines ``__set_cpus_allowed_ptr()``,
``__set_cpus_allowed_ptr_locked()``, ``set_cpus_allowed_ptr()``, and
``set_cpus_allowed_common()`` in
``rust/kernel/sched_affinity_change.rs``. The producer owns user-mask
intersection, validator selection, no-op and busy decisions, distributed
destination choice, mask snapshot and publication, pending installation or
reuse, CPU-stopper reservation, queued direct move, completion and
reference lifetime, failure rollback, and final lock release. The accepted
Wave 7 ``migration_cpu_stop()`` and ``select_fallback_rq()`` remain frozen
consumers and are not redefined by this package.

C retains task, runqueue, private runqueue-flags, affinity-context, pending,
completion, refcount, CPU-stopper, and cpumask layouts; pi and runqueue
locks with interrupt and lockdep restoration; runqueue lock transfer; mask
intersection, predicates, destination choice, weight, and mm-affinity
update; the scheduler-class callback and frozen priority-change adapter;
pending lifetime and completion primitives; the frozen migration consumer
ABI; stopper and direct-move primitives; diagnostics; export metadata; and
complete Fallback and C-only implementations. The package retains exactly
35 narrow helpers and five Native-only Rust KUnit controls.

The package header defines complete bridge layouts for private runqueue
flags, affinity context, pending request, and affinity snapshot. Static
assertions in ``kernel/sched/core.c`` prove the bridge sizes and every used
field offset against the corresponding C types. Rust uses the bridge only
through narrow projection, mutation, and completion helpers, so it cannot
interpret a private forward declaration as an incomplete zero-sized layout.

``CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE`` depends on Rust, SMP, and the
frozen scheduler priority-change implementation and defaults to enabled.
Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, Native
adjacent, RT adjacent, and RT-group direct roles compile all four entries and
define all 35 retained C helpers. Focused-test direct roles also reference
all 35 from Rust; Production and the formal RT non-test roles compile out
the injected-failure rollback path and reference the remaining 34. Native,
KASAN Native, KCSAN, Native adjacent, RT adjacent, and RT-group KUnit roles
contain all five controls.

Fallback, non-direct KASAN, Fallback-test, C-only, C-only-test,
``no-affinity-change``, and KASAN-test retain all four original C bodies with
no selected Rust definition, helper, or control leakage. C-only disables
Rust and builds the same bodies independently. ``set_cpus_allowed_ptr``
retains its GPL-only export class; the other three entries, all 35 helpers,
and all five controls remain unexported.

Focused tests cover public mask lifecycle, validation, migrate-disabled
pointer publication, a sleeping real task's queued move and completion, all
three Native failure points with rollback and clean retry, and four isolated
workers performing eight affinity changes against one target at SMP4.
SMP1 executes the valid no-op paths and skips only the migration-dependent
failure and four-worker cases. Adjacent tests cover ``sched_wake``,
``sched_uclamp``, ``sched_cfs_bandwidth``, ``sched_rt_place_pick``,
``sched_numa_hotplug``, and ``sched_stop_state`` across Native, Fallback,
C-only, KASAN, and real PREEMPT_RT roles at SMP1 and SMP4.

Validation accepts only direct Rust owner symbols, empty direct C entry
regions, complete inverse C bodies, exact 35-helper and five-control
boundaries, byte-identical Native and Production object restoration after
Clippy and rustdoc, unchanged GPL-only and private export classes, the
independent C-only build, complete Fallback behavior, and all final focused,
selector, failure, concurrency, adjacent, startup, strict-frame, ownership,
disassembly, external-module ABI, negative-gate, lint, documentation, and
package checks.

Risk: Treating private lock or pending storage as an incomplete Rust binding
can overwrite the stack, corrupt saved interrupt or lockdep state, queue a
dangling completion, or leave a waiter blocked. A lock, publication, or
stop-order defect can change affinity without both scheduler locks, publish
a partial mask, release the wrong runqueue after transfer, or complete
before stop work. A pending or reference defect can lose a later destination
update, return while another caller still uses stack storage, or fail to
complete the shared request. A configuration or metadata defect can expose
an internal entry, helper, or control, change the GPL-only export class,
omit a C body, or reintroduce a C tail-call adapter. A rollback defect can
leave a partial mask, pointer class, allowed-CPU count, or memory affinity
visible after an injected failure.

Exit condition: Remove a retained boundary only when Rust can own its named
scheduler layout, pi or runqueue lock state, mask source or predicate,
pending or completion lifetime, CPU-stopper contract, frozen consumer ABI,
or export metadata without changing lock order, interrupt and lockdep
restoration, publication order, stop reservation, completion, rollback,
concurrency, or external-module ABI. The package exits only after all four
entries are direct Rust definitions, C's exactly 35 helpers and five
controls remain, the complete Fallback and C-only paths remain, and every
build, focused, failure, concurrency, adjacent, startup, strict-frame,
ownership, disassembly, external-module ABI, negative-gate, lint,
documentation, and package check passes.

Native scheduler proxy-execution state
--------------------------------------

Status: ``migrated``.

Evidence: :doc:`native-wave8-sched-proxy-exec-state`.

Rust directly defines the sole internal production entry
``find_proxy_task()`` in ``rust/kernel/sched_proxy_exec_state.rs``. It owns
mutex blocked-on chain traversal, locked edge recheck, current-chain
classification, mutex-owner observation, missing and raced owner handling,
idle publication, donor deactivation, cross-runqueue migration, blocked-donor
publication and rollback, and the final scheduling result. The entry remains
unexported. The complete original C implementation remains under the disabled
Rust package option and is independently buildable in C-only mode.

The pre-change audit rejected the roadmap ``sched-migration-state``
candidate because it crossed frozen Wave 7 ``migration_cpu_stop()`` and
``select_fallback_rq()`` entries, the completed scheduler affinity producer,
inline migration-disable state, and the Wave 7 scheduler NUMA boundary. The
accepted ``sched-proxy-exec-state`` replacement leaves all of those state
machines unchanged and owns only the live chain decision made by
``find_proxy_task()``.

C retains task, mutex, runqueue, private runqueue-flags, scheduler-entity, and
scheduler-class layouts; task pi and runqueue lock scope; mutex wait-lock and
task blocked-lock order; blocked-on, owner, donor, classification, runqueue,
CPU, migration, and delayed-state projections; scheduler-class and idle
publication; donor blocking and deactivation; cross-runqueue lock release,
attach, reacquire, and wake-CPU preservation; diagnostics; and complete
Fallback and C-only implementations. The package retains exactly 36 narrow
helpers with the prefix ``rust_helper_sched_proxy_`` and seven Native-only
Rust controls with the prefix ``rust_sched_proxy_test_``. No helper defines or
transfers to the production entry, and no original C entry tail-calls Rust.

``CONFIG_RUST_SCHED_PROXY_EXEC_STATE`` depends on ``RUST``,
``SCHED_PROXY_EXEC``, and ``RUST_SCHED_AFFINITY_CHANGE_STATE`` and defaults
to enabled. ``CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST`` depends on
``KUNIT=y`` and ``SCHED_PROXY_EXEC`` and defaults to ``KUNIT_ALL_TESTS``.
Native, KASAN Native, KCSAN, Production, Native adjacent, and RT-group roles
compile the direct Rust entry and retain all 36 C helper definitions. Native,
KASAN Native, KCSAN, and RT-group focused roles contain all seven Rust
controls. Fallback, C-only, KASAN fallback, Fallback-test, C-only-test, and
KASAN-test contain no direct Rust entry, helper, or control. The formal
PREEMPT_RT, PREEMPT_RT adjacent, and ``no-proxy-exec`` roles disable
``SCHED_PROXY_EXEC`` and expose no package symbol in either object set.

The full C fallback retains the original ``proxy_set_task_cpu()`` through
``find_proxy_task()`` sequence byte-identically. The only source change is
the intended linkage change that makes the fallback entry observable outside
the guarded package implementation. C-only disables Rust and builds the same
function and helpers independently.

Focused tests cover a missing blocked-on mutex, a mutex with no owner, a real
owner chain through a held mutex, four-worker mutex contention, the complete
owner-edge action plan, and three admission, publication, or transition
failures with exact state restoration and clean retry. Four direct role
configurations and three complete-fallback configurations run at SMP1 and
SMP4.
Adjacent tests cover ``sched_wake_proxy_queue``, ``mutex_slowpath_state``,
``sched_wake``, ``sched_stop_state``, and ``sched-affinity-change-state``;
the mutex-slowpath suite is disabled by its existing PREEMPT_RT dependency.

Validation requires direct Rust global text ownership, absence of the entry
from direct C objects and inverse Rust objects, presence of the complete body
in Fallback and C-only C objects, the exact 36-helper boundary, no helper
transfer to the entry, and the full branch graph and helper-call graph in
linked disassembly. All fifteen role builds, fourteen focused starts, the
exact-selector cases, forty-eight adjacent starts, ten startup-only frames,
strict-frame byte restoration, fifty-six GPL/proprietary external-module
probes, seven negative package gates, Native and Production Clippy and
rustdoc, Rustfmt, changed-hunk formatting, strict checkpatch, diff checks,
and focused Sphinx with fatal warnings are required to pass.

``find_proxy_task``, all helpers, and all controls remain unexported in
Native, Fallback, C-only, and Production. The accepted ordinary
``sched_proxy_exec`` export remains usable by both module license classes in
Native, Fallback, and Production. C-only retains the frozen inline static-key
path, including rejection of its unexported backing key. The stable ordinary
``set_user_nice`` probe succeeds in all four builds. The independent GPL-only
``set_cpus_allowed_ptr`` probe retains its license restriction.
External-module layout probes compile the task and mutex fields projected by
the helpers.

Risk: An incomplete shared layout, wrong edge-lock order, early release, or
owner use after lock lifetime ends can deadlock, observe a torn edge, or use
a vanished task. A wrong idle, deactivation, or migration order can leave
scheduler-class state pointing at an unqueued donor, drop balance callbacks in
the wrong order, move to the wrong runqueue, or lose the saved wake CPU. A
publication or rollback defect can make an owner retain the wrong blocked
donor or return an unavailable scheduling context. A fallback or metadata
defect can expose an internal symbol, change ordinary or GPL-only ABI, omit a
complete C path, or reintroduce a C adapter to Rust.

Exit condition: Remove a retained boundary only when Rust can own its named
task, mutex, runqueue, lock, scheduler-class, queue, CPU-placement,
diagnostic, or export state without changing shared layout, lock order,
interrupt and lockdep restoration, owner lifetime, publication order,
deactivation, migration, rollback, concurrency, or external-module ABI. The
package exits only after ``find_proxy_task()`` is directly defined in Rust, C
retains exactly 36 narrow helpers, the complete Fallback and C-only
implementations remain, and every build, focused, failure, concurrency,
adjacent, startup, strict-frame, ownership, disassembly, external-module ABI,
negative-gate, lint, documentation, and package check passes.

Pending inventory
-----------------

The following major areas remain pending. The order follows dependency and
risk. Device drivers and peripheral subsystems remain behind the core work.

Remaining core object lifecycles
  Status: ``pending``.

  Complete the direct-entry and ownership review for object types beyond
  kobject, kset, class, and bus.

Lock and wait lifecycles
  Status: ``pending``.

  Complete the direct-entry and concurrency review.

Time and IRQ core
  Status: ``pending``.

  Complete the direct-entry and interrupt-context review.

Scheduling
  Status: ``pending``.

  Complete the direct-entry and lock-order review.

Memory management
  Status: ``pending``.

  Complete the direct-entry and fault-path review.

Signals and process lifecycles
  Status: ``pending``.

  Complete the direct-entry and lifetime review.

Core filesystem
  Status: ``pending``.

  Named-object creation, removal, rename, links, symlinks, mount namespaces,
  unmount propagation, truncate, and metadata commit are complete. The Wave 4
  VFS mutation stage is complete.

Core networking
  Status: ``pending``.

  The generic skb lifecycle is complete. Continue with the page and frame,
  receive, transmit, route, neighbour, UDP, and TCP production paths. The
  page, network, route, neighbour, UDP, TCP Wave 2, Wave 3 receive-entry,
  TCP established receive, TCP state-input, socket bind and connect, and
  socket listen and accept, socket send and receive message, skb clone and
  fragment state, skb fragment lifecycle, TCP output transition, TCP
  retransmission, and TCP close timer boundaries are complete. A broader
  networking inventory remains.

Device drivers
  Status: ``pending``.

  Begin after the core subsystems.

An earlier Rust algorithm with a C adapter is not listed as migrated. It
remains available in the ``rs`` baseline, but it must pass the direct-entry
audit before this ledger records it as complete.

Promotion rules
---------------

A component moves to ``migrated`` only after all of these conditions hold:

* Rust defines every production entry point for the selected scope.
* The native build excludes the corresponding C production implementation.
* Rust owns the component state machine, lifecycle, errors, and policy.
* Every retained boundary has an owner, reason, test, risk, and exit
  condition.
* Native, fallback, and C-only builds pass.
* Boot, focused KUnit, concurrency, KASAN, lockdep, PREEMPT_RT, Rustfmt,
  Clippy, Rustdoc, Sphinx, and checkpatch pass as applicable.
* Symbol inspection proves the production ownership claim.
