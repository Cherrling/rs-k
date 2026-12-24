.. SPDX-License-Identifier: GPL-2.0

Wave 7 native elevator switch state
===================================

Scope
-----

This package moves elevator object allocation, registry management, scheduler
selection, default and no-scheduler switching, hardware queue-count
reattachment, switch publication, rollback, and final release into native
Rust.
``CONFIG_RUST_ELEVATOR_SWITCH_STATE`` depends on ``RUST``, ``BLOCK``, and
``RUST_BLOCK_MQ_SCHEDULER_STATE``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these eight production entries:

* ``elv_register()``
* ``elv_unregister()``
* ``elevator_alloc()``
* ``elv_update_nr_hw_queues()``
* ``elevator_set_default()``
* ``elevator_set_none()``
* ``elv_iosched_store()``
* ``elv_iosched_show()``

The two registration entries keep GPL-only exports.
The other six entries remain unexported.

Rust also defines three unexported C ABI callbacks used by retained kobject
and sysfs metadata:

* ``rust_elevator_release()``
* ``rust_elevator_attr_show()``
* ``rust_elevator_attr_store()``

These callbacks are internal ABI definitions and are not selected production
entries.
Rust owns registry lookup and duplicate admission, object initialization,
sysfs selection, module-reference handoff, the two-stage switch transaction,
publication order, resource ownership, rollback, and final release.
C retains request-queue, tag-set, gendisk, elevator-type, elevator-queue,
resource, ``io_cq``, list, kobject, type, attribute, sysfs-entry, mutex, and
slab-cache layouts.
C also retains registry storage, spinlocks, bitops, module loading,
kobject and sysfs primitives, allocators, cache and RCU barriers, diagnostics,
original export metadata, and complete fallback and C-only implementations.

Call composition
----------------

``elevator_alloc()`` allocates an elevator object, takes one type reference,
stores the selected type, initializes its embedded kobject, sysfs mutex, and
request hash, and transfers the supplied scheduler resources into the object.
This preserves the original ownership transfer before the object becomes
visible to queue registration.

``elv_register()`` first validates mandatory finish, insertion, and dispatch
callbacks.
When the type requests an ``io_cq`` cache, Rust validates its size and
alignment against the shared layout, formats the retained cache name, creates
the cache, and stores it in the type.
Under the registry lock, Rust rejects a duplicate canonical or alias name.
Duplicate rejection destroys the optional cache and reports ``-EBUSY``.
A successful registration appends the type to the global list in tail order
and reports the retained message after unlocking.

``elv_unregister()`` removes the type from the global registry under the
retained lock.
When the type owns an ``io_cq`` cache, Rust waits for the retained RCU barrier,
destroys the cache, and clears the cache pointer.
The clear occurs only after cache destruction so concurrent teardown cannot
observe a live cache reference after retirement.

``elevator_set_default()`` always clears the retained no-elevator-switch flag.
It then honors ``BLK_MQ_F_NO_SCHED_BY_DEFAULT``, takes one reference to the
retained ``mq-deadline`` type, and switches only single-hardware-queue or
shared-tag devices.
Rust reports a negative switch result and releases the outer type reference
after the transaction.

``elevator_set_none()`` forms a retained no-scheduler selection, runs the
two-stage switch transaction, and reports a negative result.
The no-scheduler path clears ``QUEUE_FLAG_SQ_SCHED``, publishes a null queue
scheduler, and restores request and asynchronous depths from the tag-set
queue depth.

``elv_iosched_store()`` rejects an unregistered queue before name processing.
Rust copies and strips the requested name, resolves an external module before
queue freezing, and acquires a type reference for the outer transaction.
It uses a nonblocking writer acquisition of ``update_nr_hwq_lock``.
A failed acquisition reports ``-EBUSY`` without changing scheduler state.
After acquisition, the retained no-elevator-switch gate reports ``-ENOENT``.
On success, Rust runs the two-stage transaction and reports the accepted byte
count.
The code releases the writer lock on every acquired path and releases the
outer type reference on every exit path.

``elv_update_nr_hw_queues()`` accepts a queue already frozen by its caller.
Rust starts with the retained ``-ENODEV`` result and reattaches only when a
type is supplied, the queue is registered, and the queue is not dying.
It holds the elevator mutex across one switch, restores the caller's queue
freeze count without memory restoration, and completes registration after a
successful switch.
Rust frees prepared scheduler resources whenever the switch leaves no
published new scheduler.

``elv_iosched_show()`` holds the elevator mutex while it identifies the current
scheduler.
It writes ``[none]`` or an unbracketed ``none`` entry, then walks the global
registry under its retained lock.
The current scheduler name is bracketed and every other registered scheduler
name is unbracketed.
Rust appends the retained newline before it releases the elevator mutex.

Two-stage switch ownership
--------------------------

The outer switch transaction runs while the caller holds the tag-set
``update_nr_hwq_lock`` writer lock.
For a non-``none`` request, Rust first allocates scheduler resources into the
change context.
It then freezes the queue, cancels retained dispatch work, acquires the
elevator mutex, and decides whether a switch is necessary.
The existing scheduler type and alias comparison decides whether the request
is already installed.

Inside the switch, Rust takes one reference to the requested type, quiesces
the queue, moves the old scheduler into the change context, and retires it.
For a new scheduler, Rust initializes scheduler state from the prepared
resources and records the published new elevator.
For no scheduler, Rust clears the scheduler flag and restores the hardware
depths from the tag set.
Only a successful selection emits the retained switch trace.
Rust always unquiesces the queue, reports an initialization failure, and
releases the internal type reference before it returns.

After the elevator mutex releases, Rust restores the caller's queue freeze
count.
On a successful switch, completion retires the old scheduler.
Rust unregisters its kobject, sysfs, and debugfs state, frees its scheduler
tags before its scheduler data, and releases its final kobject reference.
Rust then registers the new scheduler through kobject, attribute, uevent, and
debugfs publication in retained order.

If new registration fails after publication, Rust freezes the queue again,
retires the new scheduler under the elevator mutex, unfreezes the queue, frees
the prepared scheduler tags and data, and releases the final new kobject
reference.
If a switch was never published, completion frees the still-owned prepared
resources.
The separate old and new ownership paths prevent a failed new registration
from also retiring the already drained old scheduler.

The kobject release callback releases the type reference retained by object
allocation and frees the elevator storage last.
The sysfs callbacks resolve the embedded elevator object and entry, hold the
sysfs mutex, reject a missing callback with ``-EIO``, reject a dying elevator
with ``-ENODEV``, and invoke a live retained callback before unlocking.

Retained helpers
----------------

The package adds 44 unexported helpers with the
``rust_helper_elevator_switch_`` prefix in ``block/elevator.c``.
It also defines the three internal Rust callbacks listed in the scope.
All 47 C boundary definitions remain local to the native C and Rust objects.

The 44 helpers retain narrow layouts and primitives:

* Nine registry and type helpers access the retained registry head and lock,
  add and delete list nodes, recover embedded elevator types, and take or put
  live module references.
* Twelve object-layout and invariant helpers allocate and free elevator
  storage, return the retained kobject type, initialize the sysfs mutex and
  hash, recover embedded elevator and entry objects, read and update flags,
  and assert elevator-lock or tag-set-lock ownership.
* Seven queue-lifecycle and diagnostic helpers clear I/O contexts, emit
  conditional warnings, freeze and unfreeze queues with or without memory
  restoration, and read queue flags.
* Nine cache, registration, and selection helpers report shared ``io_cq``
  size and alignment, format and create caches, report registration, add and
  remove kobject or attribute state, request scheduler modules, and copy and
  strip sysfs names.
* Seven trace and output helpers emit switch, default, none, and conditional
  warnings and format none, type, and newline output for sysfs.

The helpers do not select registry order, duplicate policy, cache lifetime,
switch publication, lock acquisition policy, old or new ownership, rollback
order, sysfs selection, or final release.

Failure behavior
----------------

The native failure and rollback cases exercise mandatory callback rejection,
``io_cq`` sizing rejection, cache creation failure, kobject-add failure,
registration failure after a committed switch, scheduler resource allocation
failure, scheduler initialization failure, and queue-count reattachment
without a live registered queue.

A cache creation failure leaves the type unregistered.
A duplicate registry name destroys the duplicate owner's optional cache and
leaves the canonical type registered.
A failed kobject add clears no registered flag, and the caller releases the
elevator object.
Queue attribute creation failure preserves the original registration result
and continues uevent, debugfs, and registered publication.

An initialization failure drains and retires the old scheduler, leaves the
queue without a scheduler, does not emit switch trace, and frees the prepared
new resources.
A resource allocation failure does not freeze or modify the queue.
A failed new registration after a committed switch locks and retires the new
scheduler, restores queue freeze state, frees prepared resources, releases the
kobject, and clears both the queue scheduler and the context resource pointer.
Queue-count reattachment with a dying, unregistered, or type-less context
leaves the scheduler unchanged, restores queue freeze state, and frees
unpublished resources.

The valid paths then prove that cache retirement clears the type field, queue
registration and unregistration emit retained kobject and debugfs order,
old-to-new and old-to-none switches preserve ownership, and reattachment
publishes the new scheduler before final resource cleanup.

KUnit isolation
---------------

The ``elevator_switch_state`` suite has six common behavior cases in
``lib/tests/test_elevator_switch_state.c``:

* Elevator allocation covers type reference ownership, initialized layout,
  resource transfer, and final kobject release.
* Registry lifecycle creates real ``io_cq`` caches, rejects a duplicate type,
  retires the duplicate cache, unregisters the canonical type, and clears its
  cache pointer.
* Scheduler display covers the current bracketed entry, ``none`` selection,
  registered-name visibility, output order, and final newline.
* Store errors cover the unregistered queue, retained no-switch gate, and busy
  update writer rejection without state mutation.
* Default flag gating covers unconditional selector-flag clearing and the
  retained no-scheduler-by-default stop condition.
* Four coordinated workers perform 16 rounds each of registration, scheduler
  display, concurrency, and unregistration.

Ten native-only cases cover:

* Attribute callbacks cover missing callbacks, dying-state rejection, lock
  order, and live callback invocation.
* Registration validation covers every mandatory callback, both cache layout
  checks, and injected cache creation failure.
* Queue registration covers kobject, attribute, uevent, and debugfs order,
  attribute failure retention, unregistration order, and kobject-add rollback.
* Old-to-none and old-to-new switches cover quiesce, retirement, publication,
  trace, old resource cleanup, and final registered state.
* Initialization, resource, and committed-registration failures cover each
  rollback owner and resource state.
* Queue-count reattachment covers disabled and registered paths, unfreeze
  order, completion, resource cleanup, and restored queue depth.
* A valid no-scheduler store covers writer acquisition and release, queue
  transaction stages, accepted length, and restored hardware depth.

Rust adds 13 focused controls with the
``rust_elevator_switch_state_test_`` prefix:

* ``reset()``, ``capture()``, ``fail_next()``, ``set_result()``,
  ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  isolate stage injection, counts, and ordered observations.
* ``change()``, ``switch()``, ``change_done()``, ``register_queue()``, and
  ``unregister_queue()`` route fixture state to the retained internal stages.

The controls exist only with the native Rust implementation and focused KUnit
option.
The KUnit object is ``lib/tests/test_elevator_switch_state.o``.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all eight selected entries.
Their C objects contain no package helper or Rust callback.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package production entry,
internal callback, helper, or test control.

The two registration entries keep GPL-only exports.
The other six entries, three internal callbacks, 44 helpers, and 13 controls
remain unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
Final formal images are Native ``#42``, Fallback ``#6``, C-only ``#6``,
KASAN ``#7``, KASAN Native ``#12``, KCSAN ``#11``, PREEMPT_RT ``#11``,
and Production ``#8``.
Auxiliary Fallback, C-only, and KASAN test images are ``#9``, ``#9``, and
``#8``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all 16 cases at SMP1 and SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass all six common
cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
KCSAN uses ``nohz=off``.
The 14 focused runs cover 164 selected cases.
They pass 157 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 image executes the existing
``blk_mq_scheduler_state``, ``blk_mq_request_state``, and
``block_request_queue_state`` suites.
They pass 12 of 12, 8 of 8, and 4 of 4 cases.
KASAN, KASAN Native, and the KASAN test configuration pass strict 2048-byte
frame checks with eight byte-identical objects.

Object and ABI evidence
-----------------------

The object audit covers 64 non-empty production-entry definitions across the
eight formal classes with 7011 combined disassembled instructions.
It also covers 15 internal callback definitions, 220 helper definitions, and
52 isolated control definitions.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all eight production entries and three internal callbacks, and no package
helper.
Their C objects define no selected production entry, three internal callbacks,
or helper, and retain exactly 44 helpers.
Native, KASAN Native, KCSAN, and PREEMPT_RT Rust objects also define the 13
isolated controls.
The Production Rust object defines no control.
Fallback, non-direct KASAN, and C-only C objects retain all eight complete
entry bodies and no package helper or callback.
Their Rust objects define no package production entry, callback, helper, or
control.
C-only has no Rust migration object.

The two selected GPL entries appear in every ``vmlinux.symvers``.
No selected helper, callback, control, or other entry is exported.

A GPL external module resolves ``elv_register`` and ``elv_unregister``.
The Production SMP4 image loads that module with status zero and powers off
cleanly.
A proprietary module is rejected by modpost for both GPL-only exports.
An unexported probe is rejected for all six unexported production entries,
three internal callbacks, and 13 controls.
A helper probe is rejected for all 44 helpers.
Clippy passes Native and Production, and each restored standard Rust object
matches its Clippy baseline byte for byte.
Rustdoc, focused Sphinx, strict checkpatch, email-format checkpatch,
``git diff --check``, and seven negative package gates pass.

Risk
----

A registration defect can admit a duplicate name, leak an ``io_cq`` cache, or
retire an RCU-managed cache too early.
A selection defect can acquire the wrong lock count, ignore a no-switch gate,
or release a type reference twice.
A switch defect can publish a partial scheduler, free old and new resources
under the wrong owner, or restore queue protection before publication finishes.
A show or callback defect can violate sysfs lock, dying-state, output, or
missing-callback order.
A helper or fallback defect can expose a boundary symbol, change an export
class, or move elevator policy into C.

Exit condition: Rust directly defines all eight production entries and owns
registry, object initialization, selection, publication, ownership, rollback,
and release decisions, while C retains only the named layouts and primitives
with complete Fallback, non-direct KASAN, and C-only implementations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production must pass the symbol,
focused, fallback, adjacent, strict-frame, startup, disassembly, lint,
documentation, external-module, and package gates.
