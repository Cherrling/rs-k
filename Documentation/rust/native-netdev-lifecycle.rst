.. SPDX-License-Identifier: GPL-2.0-only

Native network-device lifecycle
===============================

Introduction
------------

``CONFIG_RUST_NETDEV_LIFECYCLE`` selects native Rust for network-device
allocation, registration, unregistration, and final release. The option builds
on the native Rust page, BIO, and network-object lifecycle boundaries.

Rust defines these seven production symbols with ordinary exports:

* ``alloc_netdev_mqs()``
* ``free_netdev()``
* ``register_netdevice()``
* ``register_netdev()``
* ``unregister_netdevice_queue()``
* ``unregister_netdevice_many()``
* ``unregister_netdev()``

Rust defines this production symbol with a GPL export:

* ``alloc_netdev_dummy()``

Rust also defines this internal entry:

* ``unregister_netdevice_many_notify()``

The internal entry has no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Network-device storage allocation rollback.
* Device initialization and queue-size validation.
* Requested queue-count propagation and NAPI configuration sizing.
* Registration validation, retry order, and rollback.
* Device-name and interface-index reservation.
* Default feature, VLAN, MPLS, encapsulation, and tunnel preparation.
* Registration state transitions and notifier phase handling.
* Global device publication and failed-notifier teardown handoff.
* Operationally locked and lock-free close phases.
* Multi-device unregister grouping, ordering, and completion.
* Driver, address, RSS, BPF, XDP, scheduler, and kobject teardown order.
* Registered-reference handoff, deferred release, and final-free selection.

C retains these primitives:

* Network-device, queue, namespace, kobject, notifier, and callback layouts.
* RTNL, namespace RTNL, device-operation, and object locks.
* Transmit, receive, ingress, per-CPU, NAPI, and XDP storage.
* Slab, kmalloc, kvzalloc, per-CPU, and reference-tracker allocation.
* Driver callbacks, notifier delivery, netlink construction, and uevents.
* Address lists, RSS state, sysfs, XPS, BPF, and scheduler operations.
* The original ordinary and GPL export metadata.

The helper ABI is in ``include/linux/netdev-lifecycle-rust.h``. The helpers
translate layouts, allocate and free storage, enforce lock preconditions,
deliver callbacks, and perform netlink, notifier, kobject, queue, scheduler,
and BPF primitives. They do not define a production lifecycle entry.

Allocation
----------

``alloc_netdev_mqs()`` retains the original fatal name-length check before it
allocates storage. Zero transmit queues and zero receive queues produce the
original diagnostics and fail allocation.

Rust allocates the flexible private-data area, reference state, address lists,
and fixed layout. It invokes the driver setup callback, applies the no-queue
fallback when the callback leaves the transmit queue length at zero, and sets
the requested queue counts.

Rust then allocates transmit queues, receive queues, ethtool state, pending
configuration, and NAPI configuration from the larger queue count. Every
failure after the initial object allocation calls the final release path.
Successful allocation copies the name, records its assignment type, installs
the default ethtool operations, and initializes network-filter hooks.

``alloc_netdev_dummy()`` is a thin Rust policy entry over
``alloc_netdev_mqs()``. It supplies the fixed dummy name, setup callback, and
one transmit and receive queue. The setup callback initializes the dummy
device through the C layout primitive.

Registration
------------

``register_netdevice()`` validates the boot phase, RTNL, sleep context,
uninitialized state, namespace, and ethtool operations. It initializes RSS and
address locks and resolves a unique name before it creates the name node.

The driver initialization callback runs after name-node creation. A callback
failure releases the name node. A positive callback result becomes ``-EIO``.
Rust then rejects invalid VLAN acceleration operations and warns when the
synchronous receive-mode callback lacks its asynchronous counterpart.

Rust allocates per-CPU statistics and reserves the requested interface index.
It applies default and legacy features across device, VLAN, MPLS, and
encapsulation feature sets. The ``NETDEV_POST_INIT`` notifier runs next.
A failure at this phase rolls back the index, statistics, driver state, and
name node.

Rust registers the kobject and records the registration state. A kobject
failure sends ``NETDEV_PRE_UNINIT`` and performs the same rollback. Successful
kobject registration enables features, marks the device present, initializes
linkwatch and the scheduler, takes the registered reference, lists the device,
adds address randomness, and copies a permanent address when applicable.

A failure from ``NETDEV_REGISTER`` disables automatic free and queues the
device through the full unregister path. Successful registration sends the
device uevent and ``RTM_NEWLINK`` message.

``register_netdev()`` obtains the namespace RTNL lock with a killable wait.
It returns ``-EINTR`` when the wait is interrupted. Otherwise it calls
``register_netdevice()`` and releases the namespace lock.

Unregistration
--------------

``unregister_netdevice_queue()`` retains the RTNL and boot-phase checks. It
also checks the small-RTNL unregister-list state. A null list head starts one-
device unregistration. A supplied head receives the device at the list head.

``unregister_netdevice_many()`` forwards to the unexported
``unregister_netdevice_many_notify()`` with no port ID or netlink message.
The notify entry requires RTNL and returns immediately for an empty list.

The first list pass removes devices that never reached registration and marks
registered devices for dismantling. Next Rust closes devices that need the
operation lock, then closes the remaining devices without that lock. The close
phase also unlinks the devices from the global list.

Rust sets every device to ``NETREG_UNREGISTERING``. It flushes receive
backlogs and waits for one network grace period. For each device it runs the
operation-locked shutdown, traffic-control, XDP, memory-provider, and work
cancellation sequence. It then unregisters BPF state, disables offload
statistics, sends ``NETDEV_UNREGISTER``, and builds the ``RTM_DELLINK``
message.

The teardown pass flushes unicast and multicast addresses, releases RSS state,
sends ``NETDEV_PRE_UNINIT``, calls driver and private destructors, destroys RSS
locks, and flushes traffic shapers. A second grace period covers deferred
device teardown.

Rust removes the small-RTNL debug list entry, drops the registered reference,
and transfers each device to the todo list. It accounts for every transferred
device and removes the caller's list head.

``unregister_netdev()`` acquires the network-device RTNL lock, queues one
device for unregistration, and releases the lock.

Final release
-------------

``free_netdev()`` defers release when unregister completion already owns the
device. Otherwise Rust frees configuration, transmit and receive queues,
ingress state, address lists, NAPI state, CPU mappings, reference trackers,
per-CPU references, core statistics, XDP bulk queues, physical-link topology,
and the device lock.

An uninitialized or dummy device is released directly. A fully unregistered
device is checked, marked released, and put through its embedded device
lifetime. These branches preserve the original ownership boundary between the
network-device allocation and the kobject.

Focused KUnit
-------------

``CONFIG_NETDEV_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/netdev_lifecycle_kunit.c``. Native Rust runs ten cases. Fallback
and C-only configurations run seven cases. The cases cover:

* Allocation, queue storage, configuration, and final release.
* Zero transmit and receive queue rejection.
* Dummy-device allocation and release.
* Registration and unregistration.
* Duplicate-name rejection and recovery.
* Multi-device queued unregistration.
* Four concurrent allocation workers.
* Driver-initialization rollback.
* Injected allocation failures.
* Injected registration and post-init failures.

The test-only failure state belongs to the task that armed it. Concurrent
workers cannot consume another test's injected failure.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with ten
of ten cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and SMP4
with seven of seven cases. Every boot powered down normally.

Native ``rust/kernel.o`` defines all eight exported entries and the internal
notify entry. Native ``net/core/dev.o`` defines none of them. Fallback and
C-only objects retain all eight production entries. Native
``Module.symvers`` contains seven ordinary exports, one GPL export, and no
private exports.

External GPL and non-GPL modules linked the expected public entries. Both
license classes rejected ``unregister_netdevice_many_notify()``. Reverse
disassembly shows the Rust allocation, registration, unregistration, and
release paths.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass.
Strict checkpatch reports only retained fatal checks, export metadata
placement, and its file-maintainer heuristic. It reports no errors or style
checks.

Risk and reopening conditions
-----------------------------

A wrong allocation rollback can leak queues, per-CPU state, or an embedded
kobject. A wrong registration phase can publish a partially initialized device
or leave a driver resource attached. A wrong unregister phase can free a
device while a driver, notifier, BPF program, XDP path, or receive queue still
uses it. A wrong final-release branch can double-free the device or leak the
embedded object.

Reopen this boundary if network-device, queue, NAPI, notifier, kobject,
netlink, address, RSS, BPF, XDP, scheduler, or traffic-control layouts change.
Also reopen it for RTNL or operation-lock semantics, driver callback order,
registered references, deferred release, or multi-device unregister phases.
