.. SPDX-License-Identifier: GPL-2.0

Wave 7 native block-mq request state
====================================

Scope
-----

This package moves block-mq request allocation, start, completion, end, and
release into native Rust.
``CONFIG_RUST_BLOCK_MQ_REQUEST_STATE`` depends on ``RUST``, ``BLOCK``,
``RUST_BLOCK_MQ_TAG_STATE``, and ``RUST_BLOCK_REQUEST_QUEUE_STATE``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these five ordinary production entries:

* ``blk_mq_alloc_request()``
* ``blk_mq_start_request()``
* ``blk_mq_complete_request()``
* ``__blk_mq_end_request()``
* ``blk_mq_end_request()``

Rust directly defines these three GPL-only production entries:

* ``blk_mq_alloc_request_hctx()``
* ``blk_mq_complete_request_remote()``
* ``blk_mq_free_request()``

Rust owns cache admission, queue entry, cached and batched allocation, tag
selection and retry order, scheduler admission, late initialization,
active-request accounting, start publication, local and remote completion,
request accounting, end-I/O dispatch, reference release, and final tag return.
C retains layouts and narrow queue, tag, reference, timer, IPI, softirq,
accounting, crypto, integrity, packet, and callback primitives.

Call composition
----------------

``blk_mq_alloc_request()`` first checks the retained plug cache.
Rust accepts a cached request only when its queue matches and its hardware
context type exactly matches the requested operation.
It pops the matched request, updates the command flags, reinitializes the
queue list, and performs late initialization.

When the cache is empty, Rust fills it from the plug batch count.
Rust enters the queue once and owns the resulting queue reference.
The allocator maps a software queue to a hardware context and selects the
ordinary or scheduler tag set.
Batch allocation can consume multiple tags in one call.
If a batch returns no request, allocation falls back to one-tag retry.
A sleeping tag wait is permitted only when the caller did not request
``BLK_MQ_REQ_NOWAIT``.

Rust initializes each selected request from live allocation data.
It clears packet, segment, timeout, end-I/O, and numerical state before
publication.
Late initialization either enters scheduler state or keeps the request
outside the scheduler.
When late initialization fails, Rust removes the acquired tag, reverses
active-request accounting, and releases the queue reference.

``blk_mq_alloc_request_hctx()`` records the allocation timestamp before it
validates flags or the hardware-context index.
Rust requires ``BLK_MQ_REQ_NOWAIT`` and ``BLK_MQ_REQ_RESERVED``.
It rejects an invalid index with ``-EIO``.
After queue entry, Rust checks that the hardware context is mapped, has tags,
and has an online CPU.
It selects the software queue for that CPU and chooses scheduler or driver
tags from retained queue state.
Every rejected path releases the queue reference exactly once.

``blk_mq_start_request()`` traces issue.
Rust records submission statistics only for a statistics queue and a
non-passthrough request.
It selects the retained QoS issue path, warns on a non-idle request, adds the
timeout timer, publishes the in-flight state, and stores the request in the
driver tag map.
Rust prepares integrity metadata only for an integrity write.
For a polled packet, Rust writes the hardware queue cookie after the state and
tag publication.

``blk_mq_complete_request_remote()`` marks the request complete.
Rust keeps completion local for a one-context hardware queue on the current
CPU and for a polled request.
For other requests, Rust evaluates the retained same-completion policy.
It checks forced interrupt threading, CPU cache sharing, equal CPU capacity,
and CPU online state.
The selected IPI path sends the retained completion IPI.
The single-hardware-queue path raises the retained block softirq.
The helper for that path retains only the low-level preempt, list, and
softirq primitive.
Rust owns the path selection and return value.
``blk_mq_complete_request()`` calls the remote path first and calls the
retained direct completion callback only when Rust selects local completion.

``__blk_mq_end_request()`` performs completion accounting when retained flags
require it.
Rust then finishes zone and scheduler state and clears scheduler-use state.
If the request has an end-I/O callback, Rust calls the retained QoS completion
path and invokes the callback.
Rust calls final release only when the callback returns ``RQ_END_IO_FREE`` or
when no callback exists.

``blk_mq_end_request()`` first obtains the remaining request byte count.
Rust calls the retained packet/BIO advancement boundary through
``rust_helper_blk_mq_request_update()``.
A nonzero result raises the retained completion invariant.
The successful path enters the same internal end sequence as
``__blk_mq_end_request()``.

``blk_mq_free_request()`` finishes zone and scheduler state, performs QoS
completion, and publishes the idle state.
Rust drops one request reference.
The final-reference path clears the hardware mapping, releases crypto and
power-management state, returns driver and scheduler tags, decrements active
requests, restarts the scheduler, and releases the queue reference.

Retained helpers
----------------

The package adds 58 unexported helpers with the
``rust_helper_blk_mq_request_`` prefix in ``block/blk-mq.c``.
The groups retain only narrow primitives and shared-layout access:

* Ten plug, request-list, software-queue, and hardware-queue helpers read the
  current plug, empty, peek, pop, add, and initialize request lists, and
  select queue contexts.
* Twenty-four request, queue, tag, timer, trace, QoS, integrity, and time
  helpers read queue flags atomically, initialize request fields, manage
  active counts, handle sleep and prefetch, and enter retained start paths.
  The allocation-time helper reads the retained queue policy.
  The poll-cookie helper writes the retained cookie with ``WRITE_ONCE``.
  The integrity-preparation helper is a no-op when
  ``CONFIG_BLK_DEV_INTEGRITY`` is disabled.
* Eight completion helpers read current CPU and topology policy, select an
  online target, and perform IPI, softirq, or direct callback primitives.
  Rust owns every local or remote completion decision.
* Sixteen completion, release, accounting, callback, and diagnostic helpers
  retain zone and scheduler finish, QoS completion, reference drop, crypto
  and power-management release, scheduler restart, statistics, accounting,
  end-I/O invocation, packet advancement, byte lookup, state access, and
  invariant diagnostics.

C retains request, request-queue, hardware-queue, software-queue, tag, plug,
packet, scheduler, and completion layouts.
C also retains request lists, tag maps, queue references, active counts,
timers, timer callbacks, IPI and softirq delivery, CPU topology, accounting,
crypto, integrity, QoS, and end-I/O callbacks.
C retains ``blk_update_request()`` behind the narrow packet/BIO advancement
helper.
The helpers do not select cache admission, allocation retry, rollback,
completion locality, accounting order, or release policy.

Rust adds five unexported internal bridges:

* ``rust_blk_mq_request_alloc()``
* ``rust_blk_mq_request_late_init()``
* ``rust_blk_mq_request_finish()``
* ``rust_blk_mq_request_free_final()``
* ``rust_blk_mq_request_end_acct()``

Retained C allocation, cache, batch, completion, and caller helpers enter
these bridges in native builds.
The bridges remain absent in Fallback and C-only builds.
They are not public production entries and remain unexported.

Failure behavior
----------------

The focused failure case injects failure at all ten request-state stages:
allocation, cache, queue entry, batch, tag, late initialization, start,
remote completion, end, and free.

An allocation failure returns an error pointer and releases no retained queue
reference after failure.
A cache failure falls back to ordinary allocation.
A queue-entry failure returns its retained error without a held reference.
A batch failure falls back to single-tag allocation.
A tag failure without wait returns ``-EWOULDBLOCK`` and releases the queue
reference.
A late-initialization failure reverses active accounting, returns the tag,
and releases the queue reference.

A start failure leaves the request idle and does not arm the timeout through
the failed stage.
A remote-completion failure leaves the request in flight.
The retry can publish complete state and select a valid path.
An end failure preserves the hardware mapping and request reference.
The retry completes accounting and release.
A free failure preserves the hardware mapping and request reference.
The retry returns the final tag and releases the final reference.

KUnit isolation
---------------

The ``blk_mq_request_state`` suite has six common cases in
``lib/tests/test_blk_mq_request_state.c``:

* Allocation and release cover ordinary queue entry, tag acquisition, request
  initialization, idle state, reference drop, tag return, and hardware mapping
  removal.
* Cached and batched allocation cover plug fill, host type matching, batch
  return, remaining count updates, and multiple request release.
* Specified hardware-context allocation covers flag validation, index bounds,
  queue entry, mapped-context selection, reserved tags, allocation, and
  cleanup.
* Lifecycle cover start, in-flight state, timeout publication, tag-map
  publication, completion state, request accounting, end-I/O dispatch, and
  final release.
* End-I/O cover free-return, retained-owner return, QoS completion, direct
  callback, final reference handling, and cleanup.
* Four coordinated workers perform 64 rounds each of allocation, start,
  completion, accounting, end, and release.

Two native-only cases cover:

* All ten injected failures and the valid recovery path after each failure.
* Ordered stage capture, per-stage count isolation, and exact trace order.

Rust adds seven focused controls with the
``rust_blk_mq_request_state_test_`` prefix:

* ``reset()`` and ``capture()`` isolate observation state.
* ``fail_next()`` and ``failure_count()`` inject and report one stage failure.
* ``count()`` reports per-stage execution.
* ``trace_count()`` and ``trace_at()`` report ordered execution stages.

The controls exist only with the native Rust implementation and focused KUnit
option.
The KUnit object is ``lib/tests/test_blk_mq_request_state.o``.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all eight selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package production entry,
internal bridge, helper, or test control.

The five ordinary entries keep ordinary exports.
The three GPL entries keep GPL-only exports.
Every helper, internal bridge, and test control remains unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT
with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
Final formal images are Native ``#29``, Fallback ``#3``, C-only ``#3``,
KASAN ``#4``, KASAN Native ``#8``, KCSAN ``#7``, PREEMPT_RT ``#7``,
and Production ``#4``.
Auxiliary Fallback, C-only, and KASAN test images are all ``#5``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all eight cases at SMP1 and
SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass the six common
cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
KCSAN uses ``nohz=off``.
The 14 focused runs cover 100 selected cases.
They pass 93 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 run executes the existing ``blk_mq_tag_state`` suite
and passes all nine cases.
It also executes the ``block_request_queue_state`` suite and passes all four
cases.
These runs exercise adjacent tag and request-queue state in an image that also
contains the native request entries.

KASAN rebuilds its package Rust and C objects while applying a 2048-byte
compiler frame-warning threshold.
KASAN Native and the KASAN test configuration rebuild their package Rust, C,
and KUnit objects under the same threshold.
The strict builds report no compiler diagnostic.
Every rebuilt object matches its 4096-byte object byte for byte.
The default restored objects match those archives byte for byte.
Focused and startup checks remain valid after the byte-identical restore.

Native and Production Clippy pass with byte-identical restored Rust objects.
Native and Production Rustdoc pass.
Targeted Rustfmt, new-file clang-format, and changed-hunk
``block/blk-mq.c`` clang-format pass.
Strict checkpatch reports zero errors, warnings, or checks after it ignores
the documented file-path, clang-format line-break, retained invariant, and
retained sleep categories.
Focused Sphinx reports only the two existing cross-reference warnings in
``Documentation/rust/index.rst`` and
``Documentation/rust/quick-start.rst``.
``git diff --check`` passes.

Object and ABI evidence
-----------------------

The object audit covers 64 non-empty entry instances across the eight formal
classes.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all eight production entries and no package helper.
Their C objects define no selected production entry and exactly 58 helpers.
Native, KASAN Native, KCSAN, and PREEMPT_RT Rust objects also define the five
internal bridges and seven controls.
The Production Rust object defines the five bridges and no control.
Fallback, non-direct KASAN, and C-only C objects retain all eight complete
entry bodies and no package helper.
Their Rust objects define no package production entry, bridge, or control.

The direct entry audit verifies 8054 combined disassembled instructions.
Each formal class contains one non-empty definition for each selected entry.
Five ordinary exports and three GPL-only exports appear in every
``vmlinux.symvers``.
No helper, bridge, or control symbol is exported.

An ordinary external module resolves the five ordinary entries and builds
successfully.
A GPL external module resolves all eight entries.
The Production SMP4 image loads that GPL module with status zero and powers
off cleanly.
A proprietary module is rejected by modpost for all three GPL-only exports.
A helper probe that references all 58 helpers is rejected by modpost, with ten
reported undefined symbols and 48 suppressed unresolved-symbol warnings.
A bridge probe is rejected for all five bridges.
A control probe is rejected for all seven controls.
Seven negative package gates reject a wrong export class, wrong helper count,
wrong helper prefix, Fallback Rust definition, missing Fallback C body,
missing Native Rust definition, and malformed record.

Risk
----

An allocation defect can accept a cached request from another queue or host
type, leak a queue reference, wait in a no-wait path, or return a tag after a
failed late initialization.
A start defect can arm a timer before state publication, publish a stale tag
map entry, or prepare integrity data for the wrong operation.
A completion defect can send an IPI to the wrong CPU, raise a softirq after
local completion selection, or mark an idle request complete.
An end defect can account after scheduler finish, lose an end-I/O callback,
release a request twice, or advance the packet chain after request completion.
A helper or fallback defect can hide an entry body, change an export class,
expose a boundary symbol, or move request policy into C.

Exit condition: Rust directly defines all eight production entries, owns
allocation, caching, queue entry, batching, tag retry, late initialization,
start publication, completion selection, accounting, end-I/O, and final
release decisions, and C retains only the named layouts and primitives with
complete Fallback, non-direct KASAN, and C-only implementations. Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production must pass the symbol, focused,
fallback, adjacent, concurrency, startup, disassembly, lint, documentation,
byte-comparison, external-module, and package gates.
