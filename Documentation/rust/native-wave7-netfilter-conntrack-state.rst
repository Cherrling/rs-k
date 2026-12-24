.. SPDX-License-Identifier: GPL-2.0

Wave 7 native netfilter connection-tracking state
=================================================

Scope
-----

This package moves connection lookup, tuple-collision lookup, insertion,
confirmation, deletion, and accounting-assisted expiry into native Rust.
``CONFIG_RUST_NETFILTER_CONNTRACK_STATE`` depends on ``RUST`` and
``NF_CONNTRACK=y``.
It is enabled by default when both dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these six GPL-only production entries:

* ``nf_conntrack_find_get()``
* ``nf_conntrack_tuple_taken()``
* ``nf_conntrack_hash_check_insert()``
* ``__nf_conntrack_confirm()``
* ``nf_ct_delete()``
* ``nf_ct_kill_acct()``

Rust also defines the unexported ``rust_nf_ct_state_gc_expired()`` recovery
entry used by retained C GC and early-drop callers in native builds.

Rust owns connection lookup and restart, expired-entry recovery,
tuple-collision lookup, chain traversal and limits, insertion publication,
clash resolution, confirmation order, deletion rollback, accounting-assisted
kill, reference transfer, and completion order.

Call composition
----------------

``nf_conntrack_find_get()`` opens one RCU scope and hashes the original zone.
Rust traverses the selected bucket and calls expired-entry recovery for an
expired member.
It qualifies live members through the retained tuple, zone, confirmation, and
network comparison.
For a match, Rust acquires one reference, reads status after the acquired
reference, and rechecks the key before returning the hash node.
Candidate reuse releases the temporary reference and returns no match.
If the original zone has no result and the reply zone differs, Rust repeats
the traversal in the reply zone before closing RCU.

``nf_conntrack_tuple_taken()`` opens one RCU scope and hashes the reply zone.
Rust skips the ignored connection, recovers expired entries, and checks live
keys.
Rust treats a matching different connection as taken unless both original
tuples and original zones are equal.
The taken path increments the retained found statistic and closes RCU.
A nulls-value mismatch restarts the traversal and increments the restart
statistic.

``nf_conntrack_hash_check_insert()`` disables bottom halves and retries a
generation snapshot until both bucket locks are acquired.
Rust computes both hashes, chooses a randomized chain limit from the retained
range, and scans original and reply chains.
The selected key wins before the chain-length rejection check.
Rejection releases both locks and bottom-half exclusion without publishing
links or references.
The successful path orders the reference count before two retained
``hlist_nulls`` insertions, unlocks both buckets, increments the insertion
statistic, and enables bottom halves.

``__nf_conntrack_confirm()`` passes reply-direction packets immediately.
For original traffic, it disables bottom halves and retries the generation
lock protocol.
Rust rejects already-confirmed entries with the retained warning and rejects
dying entries through the insert-failure statistic.
Rust scans original and reply chains with the selected limit.

When a chain entry clashes, Rust first checks the winner protocol's retained
clash property.
It attempts exact and reverse flow merge with reference acquisition,
accounting merge, packet reference reset, and transfer to the winner.
If that fails, Rust searches the reply chain for another exact tuple and
attempts the same merge.
A failure on either merge takes the outer drop path and increments the drop
and insert-failure statistics.
If the reply tuple is unique, Rust publishes the loser only in the reply
hash direction, with a fixed one-second timeout, the NAT-clash status, an
acquired reference, and a fake original node.
The confirmation bit follows list publication.

With no clash, Rust converts the relative timeout to an absolute timeout,
acquires the hash reference, starts the retained timestamp extension, adds
the original then reply hash nodes, orders the confirmation bit after those
links, and releases both locks.
It then caches helper and creation events from the stable confirmed state.
Every path releases bottom-half exclusion and records completion exactly
once.

``nf_ct_delete()`` performs the retained atomic dying transition first.
Repeated deletion returns false without transferring a reference.
Rust stops the timestamp extension and requests retained destroy-event
delivery.
If delivery fails, Rust destroys helper state, disables bottom halves,
unlinks both hash directions, removes expectations, moves the dying object
to the retained event list, enables bottom halves, and requests failed-event
redelivery.
The normal path handles pending event work, destroys helper state, unlinks
both directions and expectations, releases bottom halves, and transfers the
caller reference to final destruction.

``nf_ct_kill_acct()`` updates the retained packet and byte counters for the
packet direction, then enters the common deletion state.

Retained helpers
----------------

The package adds 69 unexported helpers with the
``rust_helper_nf_ct_`` prefix in ``net/netfilter/nf_conntrack_core.c``.
The groups retain only narrow primitives and shared-layout access:

* Twelve locking, ordering, RCU, bottom-half, sequence, random, completion,
  and warning helpers provide the retained synchronization primitives.
  ``rust_helper_nf_ct_random_below()`` supplies only a random primitive.
  Rust adds the retained minimum and random span and owns the resulting
  chain limit.
* Eight hash-list helpers read snapshots, buckets, first and next nodes,
  nulls values, embedded tuple hashes, and owning conntrack objects.
* Fourteen tuple, zone, network, flow-match, clash-property, master, and
  helper accessors read retained shared state.
* Fifteen reference, status, timeout, clock, and timestamp helpers perform
  retained atomic, state-transition, and timestamp extension operations.
* Five packet helpers read and update retained conntrack attachment and
  packet length.
* Four hash helpers add, remove, and fake hash nodes and remove pending
  expectations.
* Eleven accounting, statistic, helper-destruction, event-report, event-cache,
  dying-list, and event-work helpers enter retained integration paths.

C retains conntrack, tuple, zone, hash, extension, packet, and event-cache
layouts.
C also retains spinlock, sequence, RCU, bottom-half, reference, list, hash,
accounting, event, and diagnostic primitives.
The helpers do not choose lookup, retry, expiry, insertion, clash, rollback,
publication, or completion policy.

The pre-existing C ``nf_ct_gc_expired()`` caller wrapper is compiled only as
the complete fallback body.
With native mode, retained C GC and early-drop callers enter the unexported
Rust recovery entry.

Failure behavior
----------------

Insertion rejection leaves both hash links unpublished and preserves the
caller reference.
Rust releases both retained locks and bottom-half exclusion on every
rejection or chain-limit failure.

Confirmation failure preserves the unconfirmed packet reference.
A chain-limit rejection releases no hash reference and returns dropped
packets through the retained packet lifecycle.
A clash merge transfers the packet only after acquiring the committed entry.
A failed second-direction merge increments both retained rejection
statistics before returning the same drop verdict.

Deletion failure removes both hash links and marks the object dying.
The retained event-redelivery path owns the final release in event-enabled
builds.
Repeated deletion observes the dying bit without a second reference transfer.
The focused event-disabled KUnit class releases its explicitly retained test
reference after validating both paths.

Rust recovers expired entries by acquiring a temporary reference, ordering
status observation after that acquisition, confirming expiration and
non-dying state, and deleting the entry.
The temporary reference is released on every return path.

KUnit isolation
---------------

The ``netfilter_conntrack_state`` suite has four common cases in
``lib/tests/netfilter_conntrack_state_kunit.c``:

* Lookup and tuple-taken lifecycle cover both hash directions, reference
  acquisition, equal-original collision policy, found statistics, and expiry
  recovery.
* Insertion and clash handling cover duplicate rejection in both directions,
  exact and reverse merge, TCP drop policy, reply-direction collision drops,
  reference transfer, and both rejection statistics.
* Confirmation and deletion cover accepted and reply-direction confirmation,
  dying rejection, accounting-assisted kill, normal deletion, and repeated
  deletion.
* Four coordinated workers perform 64 rounds each of allocation,
  confirmation, both lookup directions, tuple checks, deletion, and absence
  checks.

Four native-only cases cover:

* Injected insertion chain-limit rejection and recovery after the blocker
  is removed.
* Injected confirmation chain-limit rejection and later exact merge recovery.
* Injected destroy-event failure, repeated-delete behavior, explicit release,
  normal recovery, and the retained C-side GC entry.
* Global and task-scoped capture isolation, warning suppression, stage
  counters, and an exact insertion failure trace.

Rust adds ten focused controls with the prefix ``rust_nf_ct_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``suppress_warn()`` isolate
  observation and the retained warning.
* ``force_chain_limit()`` and ``force_delete_failure()`` inject a chain limit
  and a destroy-event failure.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected failures, entry-stage counts, and ordered traces.

The controls exist only with the native Rust implementation and focused
KUnit option.
The KUnit object is ``lib/tests/netfilter_conntrack_state_kunit.o``.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all six selected entries and the GC recovery caller.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package entry, internal
recovery entry, helper, or test control.
All six selected entries keep their original GPL-only export class.
Every helper, internal recovery entry, and test control remains unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
Final formal images are Native ``#7``, Fallback ``#1``, C-only ``#1``,
KASAN ``#2``, KASAN Native ``#6``, KCSAN ``#5``, PREEMPT_RT ``#5``,
and Production ``#2``.
Auxiliary Fallback, C-only, and KASAN test images are all ``#3``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all eight cases at SMP1 and
SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass the four
common cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
The 14 focused runs cover 88 selected cases.
They pass 81 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 run executes the existing ``netfilter_hook_state``
suite and passes all seven cases.
It also executes the ``netfilter_verdict_state`` suite and passes all eight
cases.
These runs exercise adjacent hook and verdict state in an image that also
contains the native conntrack entries.

KASAN rebuilds its package Rust and C objects while applying a 2048-byte
compiler frame-warning threshold.
KASAN Native and the KASAN test configuration rebuild their package Rust, C,
and KUnit objects under the same threshold.
The strict builds report no compiler diagnostic.
Every rebuilt object matches its 4096-byte object byte for byte.
The default restored objects match those archives byte for byte.
Focused and startup checks remain valid after the byte-identical restore.

Object and ABI evidence
-----------------------

The object audit covers 48 entry instances across the eight formal classes.
Direct Rust objects contain exactly six production entries and the
unexported internal GC recovery entry.
Sixty-nine production helpers remain in each direct C object, and ten
controls remain in each KUnit-enabled Rust object.
Production and non-KUnit objects contain no control.
Fallback, non-direct KASAN, and C-only retain exactly six C entry bodies and
no package helper.

The direct entry audit verifies 11835 combined disassembled instructions.
Each formal class contains one non-empty definition for each selected entry.
All six entries appear as GPL-only exports in every ``vmlinux.symvers``.
No helper, control, or internal recovery symbol is exported.

A GPL external module resolves all six GPL-only production exports.
The Production SMP4 image loads that module with status zero.
A proprietary module is rejected by modpost for all six export classes.
A helper probe that references all 69 helpers is rejected by modpost, with
10 reported undefined symbols and 59 suppressed unresolved-symbol warnings.
A control probe that references all ten controls is rejected by modpost.

Risk
----

A lookup defect can close RCU early, increment a stale reference, miss a
reply-zone fallback, ignore a restart marker, or keep an expired entry.
A tuple-collision defect can report an identical original flow as taken or
skip the ignored entry.
A chain defect can apply the wrong limit, test the limit before a key, leak
a bucket lock, publish an unconfirmed object, or increment the wrong
statistic.
A clash defect can merge an unlike flow, fail to release the loser, publish
the reply-only object before status, or omit the outer drop counters.
A deletion defect can leave one hash direction linked, transfer a reference
twice, skip failed-event rollback, or publish the dying state before the
single-winner transition.
A helper or fallback defect can hide an entry body, change an export class,
expose a boundary symbol, or move conntrack policy into C.

Exit condition: Rust directly defines all six production entries and the
internal recovery entry, owns every lookup, retry, expiry, limit, insertion,
clash, rollback, publication, reference-transfer, and completion decision,
and C retains only the named layouts and primitives with complete Fallback,
non-direct KASAN, and C-only implementations. Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production must pass the symbol, focused, fallback, adjacent,
concurrency, startup, disassembly, lint, documentation, byte-comparison,
external-module, and package gates.
