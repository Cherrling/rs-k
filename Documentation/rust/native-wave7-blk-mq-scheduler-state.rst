.. SPDX-License-Identifier: GPL-2.0

Wave 7 native block-mq scheduler state
======================================

Scope
-----

This package moves block-mq scheduler restart, dispatch, merge admission,
debugfs, resource allocation, batch rollback, initialization, and teardown
into native Rust.
``CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE`` depends on ``RUST``, ``BLOCK``, and
``RUST_BLOCK_MQ_REQUEST_STATE``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these eighteen production entries:

* ``blk_mq_sched_mark_restart_hctx()``
* ``__blk_mq_sched_restart()``
* ``blk_mq_sched_dispatch_requests()``
* ``blk_mq_sched_bio_merge()``
* ``blk_mq_sched_try_insert_merge()``
* ``blk_mq_sched_reg_debugfs()``
* ``blk_mq_sched_unreg_debugfs()``
* ``blk_mq_free_sched_tags()``
* ``blk_mq_free_sched_res()``
* ``blk_mq_free_sched_res_batch()``
* ``blk_mq_free_sched_ctx_batch()``
* ``blk_mq_alloc_sched_ctx_batch()``
* ``blk_mq_alloc_sched_tags()``
* ``blk_mq_alloc_sched_res()``
* ``blk_mq_alloc_sched_res_batch()``
* ``blk_mq_init_sched()``
* ``blk_mq_sched_free_rqs()``
* ``blk_mq_exit_sched()``

The two restart and insertion-merge entries keep GPL-only exports.
The other sixteen entries remain unexported.
Rust owns scheduler restart publication, residual dispatch priority,
scheduler and software-queue selection, dispatch budgets, request and tag
ordering, merge admission, tag-map allocation and rollback, scheduler
resource publication, per-hardware cleanup, and final scheduler release.
C retains request, queue, context, hardware-context, elevator, tag, list,
and XArray layouts.
C also retains list, lock, bit, memory-barrier, time, tag-map, budget,
callback, allocator, debugfs, and invariant primitives.

Call composition
----------------

``blk_mq_sched_mark_restart_hctx()`` tests the retained restart bit and
publishes it only when it is clear.
``__blk_mq_sched_restart()`` clears that bit and executes the retained
memory barrier before it runs the hardware queue.
The barrier preserves the ordering between restart publication, dispatch
list inspection, and delayed queue reruns.

``blk_mq_sched_dispatch_requests()`` returns without dispatch when the
hardware queue is stopped or the request queue is quiesced.
Rust first handles residual requests in ``hctx->dispatch``.
It inspects the dispatch list before locking it, splices live entries into
a local list under the retained hardware-context lock, and marks a restart
while residual work is present.
If residual dispatch fails, Rust returns without consuming scheduler
requests.
After successful residual dispatch, Rust continues to scheduler or software
queue dispatch.

When a scheduler is installed, Rust selects its dispatch loop.
The loop respects the retained ``has_work`` callback, checks for residual
dispatch work before each iteration, obtains a dispatch budget, dequeues one
request through the scheduler callback, assigns its budget token, and asks
the retained driver tag path for a hardware tag.
Rust stops at the retained dispatch limit, the empty callback result, budget
failure, or tag failure.
If no request is dispatched after a budget release, Rust schedules the
retained delayed rerun.
Requests from multiple hardware contexts are sorted by their retained
hardware-context mapping and dispatched in homogeneous batches.
Rust dispatches a single-hardware-context batch without sorting.
If residual work appears while the scheduler loop is active, Rust returns
the retained retry signal.

Without an installed scheduler, Rust uses software-queue dispatch when
dispatch is busy.
It fetches the next request from the selected software queue, releases a
budget when no request is available, and advances ``dispatch_from`` to the
next hardware-context software queue.
This preserves the round-robin selection order.
Otherwise Rust flushes all busy software queues through the retained
primitive and dispatches the resulting list.
The outer dispatch entry permits two retry attempts for the retained ready
signal and requests a delayed hardware-queue run after the second attempt.

``blk_mq_sched_bio_merge()`` first selects a scheduler merge callback when
one exists.
Without a callback, Rust maps the BIO operation to the current software and
hardware contexts.
It rejects an empty software request list without taking the software-queue
lock.
For a nonempty list, Rust takes the retained software-queue lock, executes
the retained reverse BIO merge scan, and releases the lock.

``blk_mq_sched_try_insert_merge()`` evaluates request mergeability from live
operation and request flags before it calls the retained elevator insertion
attempt.
Rust rejects non-mergeable requests and non-mergeable operations before any
list mutation.

``blk_mq_sched_reg_debugfs()`` and ``blk_mq_sched_unreg_debugfs()`` preserve
the retained debugfs locking protocol.
Rust registers or unregisters the scheduler and every hardware context in
the required order while holding the corresponding memory-save or
no-restore lock.

``blk_mq_alloc_sched_tags()`` selects one shared scheduler tag map or one map
per hardware queue.
It allocates the flexible scheduler-tag owner, installs the requested
depths, and allocates maps in index order.
If any map allocation fails, Rust releases every completed map and the
flexible owner.
``blk_mq_free_sched_tags()`` selects the same shared or per-queue layout and
releases the maps before the owner.

``blk_mq_alloc_sched_res()`` combines scheduler tags with optional scheduler
data.
Rust distinguishes an absent data callback from a callback that returns
``NULL`` or an error pointer.
When scheduler tags exist and data allocation fails, Rust releases the tags
before it reports ``-ENOMEM``.
``blk_mq_free_sched_res()`` releases installed tags first and scheduler data
second.
Each released pointer is cleared after successful release.

``blk_mq_alloc_sched_ctx_batch()`` walks the tag-set queue list.
Rust allocates one batch context and inserts it by queue identifier.
Insertion failure releases the new context and reports ``-ENOMEM``.
Completed contexts remain in the XArray for the caller or a later rollback.
``blk_mq_free_sched_ctx_batch()`` erases and releases every context.

``blk_mq_alloc_sched_res_batch()`` allocates resources for every scheduler
enabled queue while the retained tag-set lock is held.
Rust records each context's scheduler type before resource allocation.
If a queue allocation or lookup fails, Rust traverses completed queue
records in reverse order and releases their scheduler tags and data with
their recorded types.
``blk_mq_free_sched_res_batch()`` walks scheduler-enabled queues in tag-list
order, loads each live batch context, and releases its resources.
It preserves the retained warning for a missing batch context.

``blk_mq_init_sched()`` allocates the elevator object, publishes scheduler
tag maps, invokes the retained scheduler initialization callback, and then
initializes each hardware context.
When queue initialization fails, Rust clears the installed tag maps,
releases the newly allocated elevator, and clears the queue scheduler
without reporting a partially initialized scheduler.
When hardware-context initialization fails, Rust exits scheduler callbacks
in reverse lifecycle order, clears all scheduler-owned data and tag maps,
marks the elevator dying, and releases it.
Success retains callback publication and initialization order.

``blk_mq_sched_free_rqs()`` frees the shared scheduler request map or every
installed per-hardware request map.
``blk_mq_exit_sched()`` invokes every live per-hardware exit callback, invokes
the queue scheduler exit callback, detaches scheduler tag maps, marks the
elevator dying, and clears the queue scheduler.

Retained helpers
----------------

The package adds 49 unexported helpers with the
``rust_helper_blk_mq_scheduler_`` prefix in ``block/blk-mq-sched.c``.
All helpers remain local to the native C object.

The groups retain only narrow primitives and shared-layout access:

* Eight bit, memory-barrier, time, and rescheduling helpers read and update
  hardware-context and elevator flags and perform barrier, jiffies, time
  comparison, and reschedule checks.
* Eleven list and shared-layout helpers initialize and test list heads, find
  embedded requests and queues, add requests at the head or tail, cut lists,
  and splice scheduler or dispatch lists.
* Seven context and locking helpers select current software and hardware
  contexts, read and write dispatch selection, and acquire or release the
  retained context locks.
* Six budget, tag, stop, quiesce, and shared-map helpers retain dispatch
  budget acquisition and release, budget-token assignment, driver-tag
  lookup, hardware-context stop checks, queue-quiesce checks, and shared-tag
  classification.
* Eight allocation and XArray helpers retain default request depth,
  scheduler-tag and context allocators, XArray insertion and lookup, the
  tag-set lock assertion, and the once warning.
* Nine debugfs helpers retain the memory-save and no-restore protocols plus
  scheduler and per-hardware registration and unregistration.

The helpers do not select dispatch priority, retry limits, merge admission,
budget ownership, tag-map layouts, rollback order, callback order, or
scheduler publication policy.

Failure behavior
----------------

The native failure case injects one failure at each of ten scheduler-state
stages:
batch-context allocation, batch-context insertion, scheduler-tag
allocation, scheduler-data allocation, resource-batch allocation, scheduler
initialization, hardware-context initialization, dispatch-budget
acquisition, request dispatch, and merge admission.

A batch-context allocation or insertion failure leaves the XArray empty.
A scheduler-tag failure releases all partial maps.
A scheduler-data failure releases the newly allocated scheduler tags.
A resource-batch failure releases resources for completed queue records in
reverse order.
Queue scheduler initialization failure removes installed tag maps and the
new elevator.
Hardware-context initialization failure invokes completed hardware exits,
removes all scheduler data and tag maps, and releases the elevator.
A budget failure releases the acquired budget and leaves the request idle.
A dispatch failure leaves the request idle and releases its acquired budget.
A merge failure reports no merge and leaves the request and free list
available.

The same cases then execute the valid path.
The controls report ten consumed failures and an empty trace after reset.

KUnit isolation
---------------

The ``blk_mq_scheduler_state`` suite has ten common cases in
``lib/tests/test_blk_mq_scheduler_state.c``:

* Restart covers repeated mark requests, restart-bit clearing, barrier order,
  and queue-run publication.
* Residual dispatch covers the dispatch-list priority, restart publication,
  empty scheduler work, and final cleanup.
* Multi-hardware-context dispatch covers work checks, budgets, tag
  acquisition, hardware-context sorting, homogeneous batching, and budget
  token ownership.
* Software-queue dispatch covers busy dispatch, one request per queue,
  bitmap clearing, budget release, and round-robin ``dispatch_from``
  advancement.
* BIO merge covers scheduler callback priority, the software-queue fallback,
  list emptiness, merge rejection, lock order, and cleanup.
* Insert merge covers accepted discard merge and rejection for flush,
  write-zeroes, zone append, driver requests, no-merge, FUA, preflush,
  started, flush-sequence, and special-payload requests.
* Resource allocation covers shared and per-queue scheduler tags, optional
  scheduler data, absent callbacks, error pointers, and release clearing.
* Resource batch covers context allocation, per-queue resource allocation,
  resource-batch release, context release, and XArray emptying.
* Initialization and exit cover scheduler tags, scheduler data, debugfs lock
  protocol, request-map release, hardware and scheduler callbacks, dying
  publication, queue detachment, and both initialization failure orders.
* Four coordinated workers perform 64 rounds each of restart, merge, BIO
  merge, dispatch, scheduler-tag allocation, and scheduler-tag release.

Two native-only cases cover:

* All ten injected failures and the valid recovery path after each failure.
* Ordered stage capture, per-stage count isolation, repeated stage counts,
  and exact trace order.

Rust adds seven focused controls with the
``rust_blk_mq_scheduler_state_test_`` prefix:

* ``reset()`` and ``capture()`` isolate observation state.
* ``fail_next()`` and ``failure_count()`` inject and report one stage failure.
* ``count()`` reports per-stage execution.
* ``trace_count()`` and ``trace_at()`` report ordered execution stages.

The controls exist only with the native Rust implementation and focused KUnit
option.
The KUnit object is ``lib/tests/test_blk_mq_scheduler_state.o``.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all eighteen selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package production
entry, helper, or test control.

The two original production entries keep GPL-only exports.
The other sixteen entries, every helper, and every control remain
unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
Final formal images are Native ``#38``, Fallback ``#4``, C-only ``#4``,
KASAN ``#5``, KASAN Native ``#10``, KCSAN ``#9``, PREEMPT_RT ``#9``,
and Production ``#6``.
Auxiliary Fallback, C-only, and KASAN test images are all ``#6``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all twelve cases at SMP1
and SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass the ten
common cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
KCSAN uses ``nohz=off``.
The 14 focused runs cover 156 selected cases.
They pass 149 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 image executes the existing ``blk_mq_tag_state``
suite and passes all nine cases.
It executes the ``blk_mq_request_state`` suite and passes all eight cases.
It also executes the ``block_request_queue_state`` suite and passes all four
cases.
These runs exercise adjacent tag and request state in an image that also
contains the native scheduler entries.

KASAN, KASAN Native, and the KASAN test configuration rebuild their package
Rust, C, and KUnit objects under a 2048-byte compiler frame-warning threshold.
The strict builds report no compiler diagnostic.
Every rebuilt object matches its 4096-byte object byte for byte.
The default restored objects match their pre-strict objects byte for byte.
Focused and startup checks remain valid after the byte-identical restore.

Native and Production Clippy pass.
Each restored standard Rust object matches its Clippy baseline byte for byte.
Native and Production Rustdoc pass.

Object and ABI evidence
-----------------------

The object audit covers 144 non-empty entry instances across the eight formal
classes and 11071 combined disassembled instructions.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all eighteen production entries and no package helper.
Their C objects define no selected production entry and exactly 49 helpers.
Native, KASAN Native, KCSAN, and PREEMPT_RT Rust objects also define the
seven isolated KUnit controls.
The Production Rust object defines no control.
Fallback, non-direct KASAN, and C-only C objects retain all eighteen complete
entry bodies and no package helper.
Their Rust objects define no package production entry, helper, or control.
C-only has no Rust migration object.

Every formal class contains one non-empty definition for every selected
entry.
The two selected GPL entries appear in every ``vmlinux.symvers``.
No selected helper, control, or other entry is exported.

A GPL external module resolves the two selected exports.
The Production SMP4 image loads that module with status zero and powers off
cleanly.
A proprietary module is rejected by modpost for both GPL-only exports.
A helper probe is rejected for all 49 helpers.
An unexported-entry probe is rejected for all sixteen unexported entries.
A control probe is rejected for all seven controls.

Risk
----

A dispatch defect can prioritize scheduler work over residual flushes,
reuse a budget token, dispatch an unbounded batch, or violate software-queue
round-robin order.
A merge defect can admit an unmergeable operation or mutate a request after
a failed insertion attempt.
A resource defect can leak partial tag maps, release scheduler data with the
wrong type, mis-order batch rollback, publish a partially initialized
scheduler, or clear a live callback mapping too early.
A helper or fallback defect can expose a boundary symbol, change export
class, or move scheduler policy into C.

Exit condition: Rust directly defines all eighteen production entries, owns
restart, dispatch, budgets, merge admission, tag and resource allocation,
rollback, debugfs, initialization, teardown, and final release decisions, and
C retains only the named layouts and primitives with complete Fallback,
non-direct KASAN, and C-only implementations. Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production must pass the symbol, focused, fallback, adjacent,
strict-frame, startup, disassembly, lint, documentation, external-module,
and package gates.
