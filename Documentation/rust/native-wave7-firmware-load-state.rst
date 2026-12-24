.. SPDX-License-Identifier: GPL-2.0

Wave 7 native firmware loader state
===================================

Scope
-----

This package moves firmware request lookup, state transition, completion and
wait-result selection, reference publication and final release ordering,
fallback admission, pending-request abortion, sysfs fallback loading, and
timeout restoration into native Rust. ``CONFIG_RUST_FIRMWARE_LOAD_STATE``
depends on ``RUST``, ``FW_LOADER``, ``FW_CACHE``, and
``FW_LOADER_USER_HELPER``. The option is enabled by default. Disabling it
restores complete C implementations. C-only builds disable Rust migration.

Rust directly defines these 30 production entries:

* ``fw_state_init()``
* ``__fw_state_check()``
* ``__fw_state_wait_common()``
* ``__fw_state_set()``
* ``fw_state_aborted()``
* ``fw_state_is_aborted()``
* ``fw_state_start()``
* ``fw_state_done()``
* ``fw_state_is_done()``
* ``fw_state_is_loading()``
* ``fw_state_wait()``
* ``__allocate_fw_priv()``
* ``__lookup_fw_priv()``
* ``alloc_lookup_fw_priv()``
* ``__free_fw_priv()``
* ``free_fw_priv()``
* ``assign_fw()``
* ``fw_abort_batch_reqs()``
* ``__fw_load_abort()``
* ``fw_load_abort()``
* ``fw_fallback_set_cache_timeout()``
* ``fw_fallback_set_default_timeout()``
* ``firmware_loading_timeout()``
* ``fw_sysfs_wait_timeout()``
* ``kill_pending_fw_fallback_reqs()``
* ``fw_load_sysfs_fallback()``
* ``fw_load_from_user_helper()``
* ``fw_force_sysfs_fallback()``
* ``fw_run_sysfs_fallback()``
* ``firmware_fallback_sysfs()``

All 30 entries remain unexported, matching the original loader-internal
linkage. Rust owns lookup admission, duplicate-reference selection, cache-list
publication, payload and name release order, assignment rollback, batched and
pending abort propagation, fallback policy, usermode-helper lock ordering,
sysfs device publication, uevent suppression, wait selection, cleanup, and
timeout save and restore.

C retains ``fw_priv``, ``fw_state``, ``firmware``, ``firmware_cache``, and
``fw_sysfs`` layouts. C also retains cache and global locks, spinlocks,
completion wait primitives, lists, references, allocation and deallocation,
paged-buffer operations, filesystem access, device-model operations,
usermode-helper locks and calls, security callbacks, logging, diagnostics,
export metadata, and complete fallback and C-only bodies.

Call composition
----------------

``fw_state_init()`` initializes the completion and publishes an unknown
status. State checks read the retained status. ``__fw_state_set()`` writes the
status once. A done or aborted state removes the request from the pending
list before completing all waiters. ``__fw_state_wait_common()`` preserves
the original result selection. A completed request returns zero. An aborted
completion returns ``-ENOENT``. A zero wait result returns ``-ETIMEDOUT``.
Another negative wait result is returned unchanged.

``__allocate_fw_priv()`` rejects a partial request without a destination
buffer and rejects an offset for a non-partial request. Allocation failure
returns no object. Successful allocation initializes state, cache link, and
pending link before the diagnostic call. ``alloc_lookup_fw_priv()`` holds the
cache spinlock while it checks and publishes the request list. Non-cacheable
and partial requests bypass duplicate lookup. A matching cached request takes
a reference and returns one. A new request takes the cache list only when it
is cacheable. A stopped publication frees the unlinked request.

``free_fw_priv()`` drops one reference under the cache spinlock. Only the last
reference enters ``__free_fw_priv()``. That terminal path logs the object,
removes its cache-list link, releases the spinlock, releases paged or raw
buffer data according to ownership, releases the name, and releases the
request object in that order. The cache spinlock is released on every live
reference branch.

``assign_fw()`` holds the global mutex and rejects an empty or aborted result.
For a device request with uevent caching, it adds the devres name before
publishing cache ownership. When cache start is active, it selects cache
piggyback before transferring page data. It publishes ``firmware`` fields
last. Every stopped gate releases the mutex before return.

``fw_abort_batch_reqs()`` aborts one failed batched request once under the
global mutex. ``kill_pending_fw_fallback_reqs()`` holds the same mutex while
it selects pending requests. A partial kill aborts requests that do not need
a uevent. A full kill aborts every pending request and publishes the global
abort state after traversal. ``__fw_load_abort()`` preserves the done and
already-aborted exclusions. ``fw_load_abort()`` obtains the request from the
sysfs instance before that decision.

``fw_run_sysfs_fallback()`` checks the ignore sysctl before fallback option
exclusion and the security callback. It rejects a negative security result and
otherwise applies force or caller policy. ``firmware_fallback_sysfs()``
preserves the direct lookup error when admission rejects fallback. It selects
warning or debug diagnostics before entering the helper path.

``fw_load_from_user_helper()`` selects the configured fallback timeout in
jiffies, with zero or negative seconds selecting the maximum jiffy value.
Synchronous callers trylock the usermode-helper read lock before instance
creation. Asynchronous callers wait for that lock and return ``-EBUSY`` on
expiry. Instance creation failure releases an acquired lock. Successful
sysfs loading assigns the result only after the fallback wait succeeds.

``fw_load_sysfs_fallback()`` selects paged storage before suppressing device
uevent. It publishes the device before adding the request to the pending list.
The mutex protects the global-abort, aborted, and early-done checks. A done
request can therefore bypass the pending list without waiting. After list
publication, Rust selects the requested uevent path or forces unlimited wait.
The uevent path sets ``need_uevent``, clears suppression, logs the request,
and publishes the event before waiting. Wait errors abort the request under
the global mutex. Aborted waits convert ``-ERESTARTSYS`` to ``-EINTR``. A
paged uevent request without data returns ``-ENOMEM``. Rust releases the
device last on every path.

``fw_fallback_set_cache_timeout()`` saves the configured timeout and selects
10 seconds. ``fw_fallback_set_default_timeout()`` restores the saved value.
Each operation checks its stop gate before either retained timeout changes.

Retained helpers
----------------

The package adds 79 unexported helpers with the
``rust_helper_firmware_load_`` prefix. The header declares every helper.
Forty-six helpers are local to ``drivers/base/firmware_loader/main.o`` and
33 helpers are local to ``drivers/base/firmware_loader/fallback.o``.

The main helpers retain raw state reads and writes, completion operations,
private request field access, reference operations, object and name
allocation, payload and structure release, list and cache primitives, global
lock and abort access, cache status and piggyback primitives, devres name
addition, firmware field transfer, and allocation/release diagnostics.

The fallback helpers retain pending-list access, configuration getters and
setters, timer constants, security callback dispatch, usermode-helper lock
primitives, sysfs instance creation and ownership access, device add, delete,
put, suppression, uevent dispatch, and diagnostics. Rust continues to choose
lookup admission, lock order, fallback order, abort selection, timeout
restoration, and cleanup.

All eight formal build classes and all three auxiliary KUnit test trees enable
``CONFIG_FW_LOADER_USER_HELPER=y``. This selects ``FW_LOADER_SYSFS`` and
``FW_LOADER_PAGED_BUF`` and compiles every helper and policy branch.

Failure behavior
----------------

The native failure case injects one stop at each of 26 gates:

* Lookup and assignment: duplicate admission, allocation, list publication,
  devres addition, cache piggyback, and firmware publication.
* Abort and timeout: batched abort, pending abort, timeout save, timeout set,
  and timeout restore.
* Admission and helper execution: security admission, ignore-log handling,
  asynchronous lock wait, synchronous lock try, instance creation, fallback
  load, and final assignment.
* Sysfs ownership: uevent suppression, device add, abort check, pending-list
  publication, uevent state selection, uevent publication, wait, and cleanup.

Stops occur before the selected state change. A stopped lookup leaves no cache
entry. A stopped assignment leaves ``firmware`` fields unpublished. A failed
abort leaves the request untouched. Timeout stops preserve both values. A
stopped helper releases every acquired usermode-helper lock and unpublished
device. A stopped sysfs publication deletes an already-published device and,
after pending attachment, aborts the linked request. Cleanup stops still
release the device and select the error result. The suite retries each
behavioral path after resetting failure state.

Rust observability records the 26 production gates. The trace case checks the
security check, helper lock, instance creation, fallback entry, suppression,
device publication, abort check, pending publication, wait, cleanup, final
assignment selection, and the assignment publication gate in exact order.

KUnit isolation
---------------

The ``firmware_load_state`` suite has nine common cases in
``lib/tests/test_firmware_load_state.c``:

* State transitions cover unknown, loading, done, aborted, completion,
  timeout, and retry initialization.
* Lookup batching covers cache publication, duplicate references, reference
  removal on final release, non-cacheable requests, partial requests,
  offset rejection, and allocation rollback.
* Assignment covers empty and aborted rejection, page-data publication, and
  retained ownership.
* Abort and pending cover partial and full pending selection, uevent
  retention, global abort publication, and list cleanup.
* Policy and timeouts cover force and caller policy, no-fallback exclusion,
  ignore admission, security admission, save and restore, positive timeout
  scaling, and unlimited timeout selection.
* Terminal sysfs checks cover pre-done and pre-aborted requests, cleanup, and
  abort-after-done protection.
* Sysfs wait and cleanup cover the pending list, completion, device deletion,
  and final device release.
* Full fallback covers admission, usermode-helper locking, sysfs publication,
  completion, assignment, and cleanup.
* Four coordinated workers allocate, transition, complete, and release 64
  unique cached requests each under SMP4.

Two native-only cases cover:

* Failure recovery covers all 26 production gates, rollback, lock release,
  device ownership, pending removal, retry, and trace reset.
* Lifecycle trace covers the complete 12-stage fallback and assignment order.

The KUnit object is ``lib/tests/test_firmware_load_state.o``. The eight Rust
controls use the ``rust_firmware_load_state_test_`` prefix. They exist only
with native Rust and the focused KUnit option.

Ten unexported KUnit-only C bridges expose pending membership, sysfs fallback
loading, timeout selection, fallback policy, and cache state. These bridges
enter native Rust policy entries in direct builds or the complete C
implementations in fallback builds.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all 30 selected entries. Their C objects contain no package helper. C-only has
no Rust migration object. Fallback and non-direct KASAN Rust objects define no
package production entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable
the test option for the nine common behavior cases. They retain complete C
implementations and enable no package Rust definitions.

All 30 entries, 79 helpers, eight Rust controls, and ten KUnit-only C bridges
remain unexported. No helper, control, or KUnit bridge enters a formal
``vmlinux.symvers``. Modpost rejects module probes for every production entry,
helper, control, and bridge.

Risk
----

A state or wait defect can publish a status before a stopped gate, fail to
remove a pending link, complete waiters in the wrong order, report timeout
instead of abort, or convert an unrelated wait error.

A lookup or release defect can share a non-cacheable request, publish a
partial request, leak a reference, remove a live cache entry, unlock the cache
spinlock twice, free payload before name or name before payload, or retain a
failed allocation.

An assignment or abort defect can add devres data twice, piggyback cache
ownership too early, expose firmware data before ownership is stable,
re-abort an already aborted request, abort the wrong pending group, or publish
global abort state before its transition.

A fallback defect can bypass the ignore or no-fallback policy, enter fallback
after a negative security result, retain the usermode-helper lock, delete an
unpublished device, publish uevent data while suppressed, wait with the wrong
timeout, or free a device before its request is detached.

A boundary defect can change an internal symbol into an export, expose a
helper, control, or bridge, omit a complete C fallback body, or move lookup,
wait, abort, admission, and cleanup policy into C.

Exit condition: Rust owns all 30 named production state entries, exact
lookup-layer ordering, state writes and wait selection, reference release,
fallback policy and timing, pending abortion, sysfs publication and cleanup,
and timeout restoration. C retains only the named layouts and primitives with
complete Fallback, non-direct KASAN, and C-only implementations.

Validation
----------

Eight final ``LLVM=1 W=1`` builds and three auxiliary test builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT pass eleven
cases at SMP4 and ten cases with one expected skip at SMP1. Auxiliary
Fallback, C-only, and KASAN test trees pass nine cases at SMP4 and eight cases
with one expected skip at SMP1. The 14 focused runs select 142 cases, pass
135, and skip the seven expected SMP1 concurrency cases.

All 16 startup checks reach only the expected missing-root panic. Adjacent
driver-core and firmware suites pass without regression. Strict 2048-byte
stack-frame checks pass and restored objects match their baselines byte for
byte. The object audit confirms 240 entry instances with 7911 instructions,
395 helper instances with 3612 instructions, 32 isolated control instances
with 540 instructions, and 40 KUnit-only C bridge instances with 352
instructions.

Every formal ``vmlinux.symvers`` contains no package export. Twenty-four
external-module probes preserve that isolation and reject proprietary and GPL
modules for every unexported entry, helper, control, and bridge. Clippy,
Rustdoc, focused Sphinx, strict checkpatch, ``git diff --check``, and seven
negative package gates pass.
