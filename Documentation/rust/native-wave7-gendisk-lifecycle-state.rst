.. SPDX-License-Identifier: GPL-2.0

Wave 7 native gendisk lifecycle state
=====================================

Scope
-----

This package moves gendisk allocation, registration, registration rollback,
death admission, removal, queue-switch serialization, reference release, and
final cleanup into native Rust. ``CONFIG_RUST_GENDISK_LIFECYCLE_STATE``
depends on ``RUST`` and ``BLOCK``. It is enabled by default when those
dependencies exist. Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these fourteen production entries:

* ``__alloc_disk_node()``
* ``__blk_alloc_disk()``
* ``add_disk_final()``
* ``__add_disk()``
* ``add_disk_fwnode()``
* ``device_add_disk()``
* ``blk_report_disk_dead()``
* ``__blk_mark_disk_dead()``
* ``blk_mark_disk_dead()``
* ``__del_gendisk()``
* ``disable_elv_switch()``
* ``del_gendisk()``
* ``disk_release()``
* ``put_disk()``

``__blk_alloc_disk()``, ``device_add_disk()``, ``del_gendisk()``, and
``put_disk()`` retain their ordinary exports. ``add_disk_fwnode()`` and
``blk_mark_disk_dead()`` retain their GPL-only exports. The other eight
entries remain unexported.

Rust owns allocation and rollback order, device-number publication,
registration rollback, partition and death transitions, removal ordering,
queue drain decisions, queue serialization, reference release, and final
resource cleanup. C retains gendisk, block-device, queue, device,
backing-device, kobject, and xarray layouts and retained allocations,
references, locks, device-model calls, sysfs calls, block-layer calls,
callbacks, and diagnostics. C also retains complete fallback and C-only
implementations.

Call composition
----------------

``__alloc_disk_node()`` allocates and initializes a zeroed disk. Rust
initializes the split bioset, allocates the backing device, creates the
whole-disk block device, initializes and publishes the partition table, and
initializes block-cgroup and zone state. It then initializes randomness,
device classification, the embedded device, disk sequence, queue linkage,
lockdep state, optional configuration state, and the queue kobject.

Each fallible initialization has a reverse cleanup path. A failed bioset
leaves only the disk allocation to free. A failed backing-device or
whole-disk allocation removes the preceding resources. A failed partition
insert or block-cgroup initialization destroys the initialized xarray,
detaches the whole-disk block device from the disk, drops its reference,
releases the backing device and bioset, and frees the disk allocation.

``__blk_alloc_disk()`` first allocates its owned request queue. Queue errors
keep their kernel error pointer. A failed disk allocation puts that queue and
returns ``-ENOMEM``. A successful allocation publishes the owned-queue state
bit and returns the disk.

``add_disk_final()`` adds the whole-disk block device, scans partitions when
capacity is nonzero, enables and publishes the disk uevent, applies backing
device limits, adds disk events, and publishes ``GD_ADDED`` in that order.
Hidden disks skip the block-device hash, scan, and uevent path while still
applying limits and initializing events.

``__add_disk()`` validates capacity, queue type, driver operations, zoning,
partition-count bounds, and minor ranges. Rust allocates the extended minor
when no major is supplied, prepares the embedded device, adds it, and then
initializes disk events, the block-class link, holder and slave directories,
queue registration, backing-device registration, ownership, and the backing
device link.

Every fallible registration step unwinds in reverse order: backing-device
link failure first unregisters the backing device, then unregisters the
queue and exits rq-qos state, removes slave and holder directories, removes
the block-class link and memalloc-noio mode, deletes the device, and frees
an extended minor when the selected major uses that range. A hidden disk
publishes its whole-disk device number only after all fallible steps succeed.

``add_disk_fwnode()`` serializes registration under the multi-queue tag-set
update read lock while memalloc-noio is set. ``device_add_disk()`` selects
the same registration path without a firmware node. Successful registration
then enters ``add_disk_final()``.

``__blk_mark_disk_dead()`` atomically admits the first death transition,
starts queue dying mode for an owned queue, clears capacity, and starts
queue drain. ``blk_mark_disk_dead()`` marks queue dying, performs the state
transition, and reports every partition as dead. The report uses one
reference-protected RCU walk and releases RCU before invoking the block
driver callback boundary.

``__del_gendisk()`` deletes disk events, holds the open mutex while unhashing
all partitions, reports a not-yet-dead disk without holding that mutex, then
admits death and drops partitions under the final open-mutex section.
Non-hidden disks remove and unregister backing-device state. The deletion
path then unregisters the queue, releases holder and slave directories,
clears statistics, removes the block-class link and memalloc-noio mode,
deletes the device, drains and synchronizes the queue, cancels throttling
and multi-queue work, exits rq-qos state, and applies the owned-queue,
unowned-queue, and drain-release transitions in order.

``disable_elv_switch()`` marks a multi-queue request queue as unable to
switch elevators under the tag-set update write lock. ``del_gendisk()``
invokes that transition, sets memalloc-noio, and holds the matching read
lock around the complete removal sequence.

``disk_release()`` removes tracing, exits an unregistered owned multi-queue
queue, releases block-cgroup and split-bioset state, disk events, random
state, zone resources, and the partition table, releases the queue kobject,
detaches the queue, and drops its reference. It invokes the driver's
``free_disk`` callback only for an added disk and finally drops the
whole-disk block device, which frees the gendisk and its backing device.
``put_disk()`` drops the matching embedded-device reference.

Retained helpers
----------------

The package adds 106 unexported helpers with the
``rust_helper_gendisk_lifecycle_`` prefix. All helpers are local to
``block/genhd.o``.

The helpers retain allocation, initialization, statistics, xarray, lock,
reference, device-model, sysfs, queue, backing-device, block-device, and
block-layer primitives. They also retain partition traversal, callback
delivery, check-flag access, and diagnostics where C layout or callback ABI
defines the boundary.

The helpers do not choose allocation rollback order, registration rollback
order, extended-minor recovery, hidden-device publication timing, death
admission, deletion ordering, queue freeze or drain policy, queue ownership
cleanup policy, apply rule isolation, or final release order. They remain
behind the native C objects.

Failure behavior
----------------

The native failure case injects one stop at each of twenty production
stages:

* Allocation: disk allocation, bioset initialization, backing-device
  allocation, whole-disk allocation, xarray insertion, block-cgroup
  initialization, and queue allocation.
* Registration: validation, extended-minor allocation, device addition,
  disk-event allocation, block-link creation, holder-directory creation,
  slave-directory creation, queue registration, backing-device registration,
  and backing-device-link creation.
* Removal and release: removal admission, complete gendisk release, and
  multi-queue elevator-switch serialization.

Each stop occurs before the selected stage changes its owned state. The
test verifies that the stop is consumed once, that the selected operation
fails without publishing partial registration state, and that a later call
can complete the operation.

The controls report the number of consumed failure observations. They can
reset all counters, trace state, and failure selection.

KUnit isolation
---------------

The ``gendisk_lifecycle_state`` suite has seven common cases in
``lib/tests/test_gendisk_lifecycle_state.c``:

* Owned and existing-queue allocation covers initialization, queue linkage,
  partition-table publication, and final release.
* Non-hidden registration covers block-device publication, bdi ownership,
  queue registration, deletion state, and final callback release.
* Hidden registration covers suppressed visibility, extended-device
  publication, deletion, and final release.
* Duplicate-name rollback covers device-add rollback, extended-minor release,
  state recovery, and retry.
* Death transition covers capacity clearing, queue dying state, repeated
  admission, deletion, and release.
* Multi-queue lifecycle covers tag-set allocation, queue registration,
  elevator-switch serialization, removal, and queue release.
* Four coordinated workers cover independent allocation, registration,
  deletion, and release under SMP4.

Two native-only cases cover:

* Failure recovery covers all twenty injectable stages, including rollback,
  retry, failed put, deletion admission, and multi-queue switch admission.
* Lifecycle trace covers the complete ordered allocation, registration,
  death, deletion, queue completion, reference release, callback, and final
  partition release sequence.

The KUnit object is ``lib/tests/test_gendisk_lifecycle_state.o``.
The seven controls use the ``rust_gendisk_lifecycle_test_`` prefix.
The controls exist only with the native Rust implementation and focused
KUnit option.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all fourteen selected entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust
objects define no package production entry, helper, or test control.

All 106 helpers and seven controls remain unexported. The four ordinary and
two GPL-only production exports retain their original export classes. No
helper or control appears in any formal ``vmlinux.symvers``. Modpost rejects
module probes for every unexported entry, helper, and control.

Risk
----

An allocation or registration defect can leak a queue or bdi reference,
free a partially initialized xarray entry, publish an extended minor before
rollback, or leave a device-model object registered after failure.

A death or removal defect can report partitions while holding the open
mutex, start drain twice, skip queue quiescing, reverse backing-device and
queue cleanup, or release a queue kobject before final release.

A final-release or helper defect can exit an unregistered owned queue at the
wrong time, invoke ``free_disk`` for an unregistered disk, double-drop a
queue kobject, free the disk before its block device, change an export
class, or move lifecycle policy into C.

Exit condition: Rust directly defines all fourteen production entries and
owns allocation, lifecycle, registration, rollback, death, removal,
serialization, release, and cleanup policy, while C retains only the named
layouts and primitives with complete Fallback, non-direct KASAN, and C-only
implementations.
Native, KASAN Native, KCSAN, PREEMPT_RT, and the auxiliary configurations
must pass the symbol, focused, fallback, adjacent, strict-frame, startup,
disassembly, lint, documentation, external-module, and package gates.

Validation
----------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production pass final ``LLVM=1 W=1`` builds without compiler diagnostics.
Native, KASAN Native, KCSAN, and PREEMPT_RT pass nine cases at SMP4 and eight
cases with one expected skip at SMP1. Auxiliary Fallback, C-only, and KASAN
test trees pass seven cases at SMP4 and six cases with one expected skip at
SMP1. The 14 focused runs select 114 cases, pass 107, and skip the seven
expected SMP1 concurrency cases.

All 16 formal startup checks reach only the expected missing-root panic.
Adjacent ``elevator_switch_state``, ``blk_mq_scheduler_state``,
``blk_mq_request_timeout_state``, ``blk_mq_request_state``, and
``block_request_queue_state`` pass 16, 12, 10, 8, and 4 cases. KASAN, KASAN
Native, and the KASAN test tree pass strict 2048-byte frame checks with eight
objects restored byte-identically.

The object audit confirms 112 entry instances with 6256 disassembled
instructions, 530 helper instances with 5129 instructions, and 28 isolated
control instances with 605 instructions. Helper and control definitions
remain isolated to their declared configuration classes. Eighteen
external-module probes across Native, Fallback, and Production preserve four
ordinary and two GPL-only exports. Proprietary modules reject only the two
GPL-only exports. Probes for eight unexported entries, all 106 helpers, and
all seven controls are rejected.

Clippy passes for Native and Production, and standard Rust objects restore
byte-identically. Focused Rustdoc and Sphinx builds pass. Changed-hunk
clang-format, strict checkpatch, and ``git diff --check`` pass. All seven
negative package gates report their expected failures.
