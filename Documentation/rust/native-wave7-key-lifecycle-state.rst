.. SPDX-License-Identifier: GPL-2.0

Wave 7 native key lifecycle state
=================================

Scope
-----

This optional package moves key quota reservation, serial lookup, positive
and negative construction, create and update selection, timeout, revocation,
invalidation, generic payload publication, final reference release, and final
graveyard cleanup into native Rust.

``CONFIG_RUST_KEY_LIFECYCLE_STATE`` depends on ``RUST`` and ``KEYS`` and is
enabled by default. Disabling it restores complete C implementations. C-only
builds disable Rust and retain those implementations.

Rust directly defines these thirteen production entries:

* The eleven ordinary-exported entries ``key_payload_reserve()``,
  ``key_instantiate_and_link()``, ``key_reject_and_link()``, ``key_put()``,
  ``key_lookup()``, ``key_create_or_update()``, ``key_create()``,
  ``key_update()``, ``key_revoke()``, ``key_invalidate()``, and
  ``generic_key_instantiate()``.
* The GPL-only-exported ``key_set_timeout()``.
* The unexported GC final-cleanup entry ``key_gc_unused_keys()``.

The eleven ordinary exports and one GPL-only export keep their exact class.
``key_gc_unused_keys()`` remains unexported. The retained C ordinary exports
``key_alloc()``, ``register_key_type()``, and ``unregister_key_type()`` keep
their original owners.

Ownership
---------

Rust owns quota-delta admission and rollback, serial-tree lookup and
reference acquisition, preparse ownership, type-callback order, construction
serialization, positive and negative state publication, keyring-lock,
restriction, edit, commit, and unwind order, notification order,
authorization-key invalidation, expiry and GC scheduling, create versus update
selection, permission ordering, allocation rollback, revocation and
invalidation test-and-set publication, final-reference accounting, and final
graveyard cleanup order.

C retains the exact randomized and shared layouts of ``struct key``,
``struct key_user``, ``struct key_type``, ``struct keyring_index_key``,
``struct key_preparsed_payload``, ``struct key_restriction``,
``struct assoc_array_edit``, ``struct rb_root``, ``struct rb_node``,
``struct list_head``, and the GC work and timer baselines.

C also retains key allocation and description ownership, key-user lookup and
release, slab allocation, LSM allocation and post-create hooks, domain-tag
references, random serial insertion, the key-type registry and reap, keyring
assoc-array edit and restriction operations, permission and type callbacks,
notifications, locks, atomics, references, trees, lists, RCU, timers,
workqueues, time, diagnostics, export metadata, and complete fallback bodies.

Call composition
----------------

``key_payload_reserve()`` computes the requested data-length delta under the
key user's quota lock. It rejects positive growth that overflows or exceeds
the user's maximum without changing quota fields, publishes the new quota
length only after the locked update succeeds, and publishes ``datalen`` only
when the complete reservation succeeds.

``key_lookup()`` descends the serial RB tree under ``key_serial_lock``,
acquires a reference only through ``refcount_inc_not_zero()``, unlocks on
every path, and returns ``-ENOKEY`` for a missing or already-dead key.

``key_instantiate_and_link()`` initializes and invokes optional type
preparse, acquires the target keyring lock and restriction state before
construction, prepares an assoc-array edit, invokes the restriction check,
then serializes the uninstantiated-to-positive transition. On success it
increments the instantiated count, publishes the positive state, notifies
watchers, clears and wakes user construction, propagates a keyring KEEP flag,
commits the link, invalidates an optional authorization key, and publishes
any expiry before waking. Every failure unwinds link ownership, preparse
ownership, and locks in reverse order.

``key_reject_and_link()`` applies the same keyring restriction admission
before serialized construction. It records a negative key error as the new
state, increments the negative-instantiated count, notifies, publishes
timeout expiry, clears and wakes user construction, commits the optional
link, and invalidates an optional authorization key. It preserves the
original link result on success and construction error on failure.

``key_create_or_update()`` and ``key_create()`` share the type lookup,
description admission, optional preparse, index-key and assoc-array edit,
restriction and permission order, existing-key lookup, allocation admission,
construction, security notification, and final cleanup sequence.
``key_create_or_update()`` invokes only types that support update and maps an
existing match through ``key_update()`` semantics. ``key_create()`` rejects
an existing match with ``-EEXIST``. Allocation, link, index, and callback
failure paths consume acquired type, preparse, key, and edit ownership in the
original order.

``key_update()`` checks write permission and update-callback availability,
preparses an optional payload, then serializes the replacement and
negative-to-positive publication under the key semaphore. A successful
callback publishes the positive state and update notification; the preparse
payload is released on every path.

``key_set_timeout()`` serializes expiry replacement under the key semaphore.
A zero timeout publishes ``TIME64_MAX``; a positive timeout publishes the
converted absolute time and schedules expiry GC in the retained primitive.

``key_revoke()`` serializes the first revocation under a nested key-semaphore
write acquisition, publishes ``KEY_FLAG_REVOKED``, notifies watchers, invokes
an optional type revoke callback, records the earliest revocation time, and
schedules key expiration. Repeated revocation does not invoke the callback or
move the recorded time.

``key_invalidate()`` tests the flag before acquiring the nested semaphore,
uses test-and-set publication for the first invalidation, notifies watchers,
schedules link GC, and releases the semaphore on every outcome.

``generic_key_instantiate()`` reserves the preparsed quota length, publishes
the payload through the retained RCU/assignment helper, and transfers
preparse payload ownership. A final commit gate restores the original data
length before returning failure, leaving the preparse payload owned by its
caller.

``key_put()`` consumes one non-null reference. The final reference returns
quota under the key-user lock, clears ``KEY_FLAG_USER_ALIVE`` with the
retained unlock primitive, and schedules immediate GC only after that
publication.

``key_gc_unused_keys()`` receives keys that the retained reaper has already
removed from the serial tree. For each key it removes it from the graveyard,
removes watchers, destroys a positive payload through an optional type
callback, releases security and instantiated accounting, returns the key-user
and domain-tag references, frees the description, and zeroes and releases the
object in that order.

Retained helpers
----------------

The package adds exactly 94 unexported helpers with the
``rust_helper_key_lifecycle_`` prefix in ``security/keys/key.c``. The shared
header is ``include/linux/key-lifecycle-state-rust.h``.

The helpers expose key and type field projections, serial and RB-tree
operations, user-quota accounting, reference and state transitions, flag
test-and-set operations, key-type preparse, instantiate, update, revoke, and
destroy callbacks, keyring link and restriction operations, permissions,
LSM notification, allocation, notification, expiry, revocation time, GC
schedule, watcher and final cleanup primitives.

No helper chooses quota rollback, lookup reference admission, construction
or update ordering, restriction admission, create/update selection, link
commit, revocation timing, invalidation publication, GC schedule, final
reference responsibility, or graveyard cleanup order.

All five Rust direct classes retain the 94 helpers in their C objects.
Fallback, non-direct KASAN, and C-only retain none. The helpers remain
unexported.

Failure behavior
----------------

Rust exposes thirteen production-entry failure gates, one for each direct
entry. Each gate returns before the entry consumes caller state: quota
reservation leaves ``datalen`` unchanged, construction leaves the key
uninstantiated and the ring untouched, serial lookup returns a controlled
error without acquiring a reference, timeout leaves expiry unchanged, and GC
leaves its graveyard batch intact.

Ten additional rollback gates cover quota reservation, preparse, positive
construction, negative construction, lookup reference acquisition, index
preparation, link preparation, allocation, update callback, and generic
payload commit. The focused failure-and-rollback case exercises all 23 gates
and verifies exact payload, quota, reference, link, state, notification, and
cleanup recovery.

KUnit isolation
---------------

``CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST`` registers the
``key_lifecycle_state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=key_lifecycle_state

The eight original cases run with Rust:

1. Quota reservation and generic payload transfer.
2. Serial lookup, reference counting, and final release.
3. Positive and negative construction, keyring link, and update.
4. Create, create-or-update, update selection, and rejection.
5. Timeout, revocation, and invalidation publication.
6. Final graveyard cleanup order.
7. Four workers exercising lookup, quota, and lifecycle transitions.
8. All thirteen entry gates and ten rollback gates.

The seven behavior cases above also run with the complete C implementation.
The focused object is ``lib/tests/key_lifecycle_state_kunit.o``. Five Rust
controls use the ``rust_key_lifecycle_test_`` prefix. They exist only in Rust
direct builds with the focused test option.

The KUnit-only C harness creates isolated keys and keyrings, detaches
graveyard candidates, observes retained counters and state, and reports exact
cleanup results. Its helpers remain local to the focused test object, which
exists only with the focused test option.

The slow concurrency case runs at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all
thirteen entries. Their C objects define no package helper. C-only has no
Rust migration object. Fallback and non-direct KASAN Rust objects define no
package entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable
the seven common behavior cases. They retain complete C bodies, disable the
package Rust definition, and use the same KUnit-only harness.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=keyring_link_state
   kunit.filter_glob=cred_lifecycle
   kunit.filter_glob=kthread_lifecycle_state
   kunit.filter_glob=signal_control_state

Export and external-module ABI
------------------------------

Eleven lifecycle entries remain ordinary exports, and
``key_set_timeout()`` remains GPL-only. The retained ``key_alloc()``,
``register_key_type()``, and ``unregister_key_type()`` entries remain
ordinary exports.

``key_gc_unused_keys()``, all 94 helpers, and five Rust controls remain
unexported and do not appear in a formal ``vmlinux.symvers``.

External-module probes cover Native, Fallback, and Production. GPL and
proprietary modules resolve the eleven ordinary lifecycle entries and three
retained ordinary entries. GPL modules resolve the GPL-only
``key_set_timeout()``; proprietary modules fail that resolution. Both license
classes fail for ``key_gc_unused_keys()``, every helper, and control.

Risk
----

A quota or reference defect can publish a length before quota succeeds,
accept overflow, return quota twice, admit a dead reference, free a live key,
or schedule GC before final-user publication.

A construction or update defect can serialize after state publication,
commit a restricted link, leak or double-free preparse ownership, invert
notification and expiry order, commit a failed update, or leave an edit,
lock, type reference, or negative-instantiated count behind.

A revocation or invalidation defect can invoke a callback twice, move the
earliest revocation time, omit wakeup or GC, publish state without serialized
ownership, or release the wrong semaphore.

A GC defect can destroy a negative payload, release accounting before the
type callback, return a key user or tag too early, or free a watcher-visible
object. A boundary or isolation defect can change an export class, expose a
helper or control, retain a C tail-call adapter, move owned policy into C, or
leave Fallback incomplete.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all thirteen entries, their C
objects retain exactly 94 helpers, all eleven ordinary and one GPL-only
exports preserve their classes, Fallback, non-direct KASAN, and C-only retain
all thirteen complete C implementations, every internal symbol remains
unexported, and the build, focused, fallback, adjacent, failure, startup,
frame, disassembly, external-module, lint, documentation, and package gates
pass.

Validation
----------

Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics. Native,
KASAN Native, KCSAN, and PREEMPT_RT pass eight cases at SMP4 and seven cases
plus one expected skip at SMP1. Auxiliary Fallback-test, C-only-test, and
KASAN-test pass seven cases at SMP4 and six cases plus one expected skip at
SMP1. The 14 focused runs select 106 cases, pass 99, and skip the seven
expected SMP1 concurrency cases.

Four adjacent suites pass 42 cases on Native SMP4. All 16 formal startup
checks reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds, and every rebuilt object
matches its default-frame object byte for byte.

The formal object audit confirms 104 production-entry instances with 6739
instructions, 470 helper instances with 4753 instructions, 20 isolated Rust
control instances with 290 instructions, and four focused KUnit object
instances with 29032 instructions. Every formal ``vmlinux.symvers`` contains
exactly eleven ordinary exports, one GPL-only export, and no internal entry,
helper, or control.

Thirty-six external-module probes across Native, Fallback, and Production
confirm that GPL and proprietary modules resolve the eleven ordinary
lifecycle entries and three retained ordinary entries, GPL modules resolve
``key_set_timeout()``, proprietary modules reject it, and both license classes
are rejected for ``key_gc_unused_keys()``, 94 helpers, and five controls.

Scoped Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, ``git diff --check``,
commit-email checkpatch, and seven negative package gates pass.
