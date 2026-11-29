.. SPDX-License-Identifier: GPL-2.0-only

Native network transmit queues and qdisc policy
================================================

Introduction
------------

``CONFIG_RUST_NETWORK_TX_QDISC`` selects native Rust for transmit queue
selection, noqueue transmission, generic qdisc enqueue and dequeue, driver
retry, transmit budgets, qdisc creation, and qdisc reset. The option builds on
the native Rust network-device, NAPI, and receive-dispatch boundaries.

Rust defines these seven production symbols with ordinary exports:

* ``dev_pick_tx_zero()``
* ``sk_tx_queue_get()``
* ``netdev_pick_tx()``
* ``__dev_queue_xmit()``
* ``__dev_direct_xmit()``
* ``qdisc_create_dflt()``
* ``qdisc_reset()``

Rust defines one production symbol with a GPL export:

* ``validate_xmit_skb_list()``

Rust also defines these internal entries:

* ``netdev_core_pick_tx()``
* ``__dev_xmit_skb()``
* ``sch_direct_xmit()``
* ``dequeue_skb()``
* ``qdisc_restart()``
* ``__qdisc_run()``
* ``qdisc_alloc()``

The internal entries have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Packet header, length, timestamp, and drop-reason preparation.
* Cgroup network priority selection and priority-map bounds checking.
* Egress netfilter, traffic-control, and queue-bypass sequencing.
* Socket transmit-cache reuse and reselection age.
* XPS, transmit hash, driver selection, queue clamp, and final queue choice.
* Noqueue ownership, recursion protection, queue-stop, and driver-busy results.
* Lockless and locked qdisc bypass decisions.
* Deferred-list burst limit, drain order, and deactivation handling.
* Default-qdisc enqueue, batching, validation, and transmit retry.
* Stopped, frozen, and driver-stopped queue handling.
* Driver busy probes, skb requeue, and retry eligibility.
* Transmit weight, packet quota, exhaustion, and reschedule policy.
* Qdisc allocation rollback, default initialization rollback, module
  reference transfer, parent assignment, and publication order.
* Qdisc-specific reset invocation, retry-queue purge, and generic reset counts.
* Transmit drop accounting and final skb ownership.

C retains these primitives:

* skb, Qdisc, Qdisc operations, network-device, transmit-queue, XPS, socket,
  child-qdisc, and statistics layouts.
* RTNL, qdisc locks, driver hard locks, lockless qdisc locks, RCU, and
  bottom-half context.
* skb queues, intrusive llist publication, list splicing, reference handling,
  timestamping, tracing, and per-CPU statistics.
* Queue allocation, per-CPU allocation, qdisc storage allocation, and the slab
  allocator.
* Driver ``ndo_select_queue`` and ``ndo_start_xmit`` callbacks.
* Qdisc-specific ``enqueue``, ``dequeue``, ``init``, ``reset``, and
  ``destroy`` callbacks.
* Traffic control, netfilter, XDP, checksum, GSO, VLAN, XFRM, list, and feature
  validation primitives.
* The original ordinary and GPL export metadata.

The helper ABI is in ``include/linux/network-tx-qdisc-rust.h``. Helpers
translate layouts, perform low-level list and lock operations, allocate
objects, invoke external callbacks, and preserve diagnostics. They do not
define a production transmit or qdisc entry.

Packet preparation and queue selection
--------------------------------------

``__dev_queue_xmit()`` prepares the skb headers and packet-length data before
Rust enters an RCU bottom-half scope. Rust applies the cgroup priority only
when the skb has no priority. The RCU-protected priority map, full socket, and
map length remain C layout operations. Rust owns the admission checks and
bounds check.

Rust then performs egress netfilter, traffic-control egress, and queue-bypass
sequencing. It restores the task-scoped bypass state on every consumed and
continued path. A forced queue mapping from egress is accepted only when the
saved bypass state requests it.

Rust drops the destination or forces a reference according to the device
flags. ``netdev_core_pick_tx()`` then uses a driver selection callback when
available, or falls back to ``netdev_pick_tx()``. The result is clamped to the
real transmit queue count before Rust records the queue mapping.

``netdev_pick_tx()`` first checks the socket transmit cache. A full socket
uses the namespace reselection age. Out-of-order packets, invalid cached
queues, and expired mappings select a new queue through XPS and the existing
transmit hash. Rust updates the socket cache only when a full socket has a live
destination cache.

Noqueue transmit
----------------

When the selected qdisc has no enqueue callback, Rust checks the device up
state, transmit-queue ownership, and recursion limit. It validates the skb
outside the driver lock. An asynchronous XFRM result returns success without a
second free. Other validation failures update the transmit drop count when
they own and drop the skb.

Rust takes the driver hard lock, checks the stopped state, increments the
recursion guard, and invokes the existing hard-start primitive. A virtual
device that returns an unconsumed skb is reported and dropped with the retained
recursion-limit reason.

``__dev_direct_xmit()`` follows the running and carrier checks before
validation. A generated replacement list is dropped. Rust then records the
requested queue mapping, takes the hard lock, checks driver stop and freeze
state, and invokes the driver callback with bottom halves disabled.

Qdisc enqueue and bypass
------------------------

``__dev_xmit_skb()`` computes the qdisc packet length and records the generic
qdisc drop reason. For a lockless qdisc, Rust checks empty state, can-bypass,
and the running sequence lock. A retest after acquiring the lock prevents a
concurrent requeue from being overtaken.

An empty bypass sends the skb directly and continues the qdisc when more work
appears. Otherwise Rust enqueues the skb, runs the qdisc, releases the running
state, and frees every traffic-control drop list produced by the callbacks.

Locked qdiscs publish skbs through the qdisc deferred llist. Rust reads the
configured burst limit and chooses whether the publisher is the first drainer.
C retains the compare-exchange loop that inserts the intrusive node. A
publisher that finds an earlier node returns success. The first publisher
takes the qdisc lock, detaches and reverses the chain, clears the deferred
count, and drains it.

A deactivated qdisc transfers every deferred skb to the traffic-control drop
list. A single skb can use can-bypass only when the qdisc is empty and no older
skb is waiting. Other chains are enqueued in order, and the qdisc is run once
after the batch.

Dequeue and transmit retry
--------------------------

``dequeue_skb()`` first drains the qdisc retry list. A retry skb is already
validated unless XFRM offload requests validation. Rust checks the target
transmit queue before removing the retry skb. A stopped target clears or
restores the missed and draining bits through the existing helper.

The bad-txq list handles skbs whose target queue changed. Rust checks the
target queue while holding the qdisc lock for lockless qdiscs. A stopped target
returns the retained XOFF sentinel.

Normal dequeue calls the qdisc-specific callback. A one-transmit-queue qdisc
forms a byte-limited bulk chain. Other qdiscs form a bounded chain only from
skbs with the same queue mapping. Mismatched skbs return to the bad-txq list.
Rust keeps the head of the chain separate from its tail while it builds the
batch.

``sch_direct_xmit()`` releases the qdisc lock around validation and the driver
lock. It requeues the remaining chain after XFRM deferred processing, a
stopped queue, or an incomplete driver result. ``NETDEV_TX_BUSY`` retries
without a warning. Other incomplete driver results retain the diagnostic.

Lockless qdisc retries are inserted at the head of the retry queue and mark
missed work. Locked qdisc retries schedule the qdisc through the existing
network transmit action.

``__qdisc_run()`` consumes the transmit weight. Each successful direct
transmit subtracts its packet batch count. Exhaustion marks missed work for a
lockless qdisc or schedules a locked qdisc.

Qdisc creation and reset
------------------------

``qdisc_alloc()`` rejects a missing device queue and allocates the qdisc and
private storage through C. Rust initializes both skb queues and basic
statistics before initializing the qdisc lock. A per-CPU-statistics qdisc
allocates basic and queue statistics separately.

Rust rolls back the queue lock and raw object if the basic-statistics
allocation fails. If the queue-statistics allocation fails, Rust frees the
basic statistics first. The sequence lock, operation table, flags, callbacks,
device queue, device reference, and initial reference count become visible
only after all optional storage exists.

``qdisc_create_dflt()`` takes the module reference before allocation. A failed
allocation returns the reference. Rust assigns the parent and invokes the
qdisc-specific initializer. A failed initializer releases the qdisc and module
reference through the existing put path.

``qdisc_reset()`` traces the reset, invokes the qdisc-specific reset callback,
purges the retry and bad-txq lists, and writes zero qlen and backlog. The
caller retains the required qdisc and optional lockless sequence locks.

Focused KUnit
-------------

``CONFIG_NETWORK_TX_QDISC_KUNIT_TEST`` enables
``lib/tests/network_tx_qdisc_kunit.c``. Native Rust runs ten cases. Fallback
and C-only configurations run eight cases. The cases cover:

* Multi-queue selection callbacks, queue zero, mapping, and pointer selection.
* Default qdisc creation, enqueue, reset, and release.
* Real noqueue transmission through ``dev_queue_xmit()``.
* Real multiqueue qdisc transmission through the device stack.
* A stopped queue, deferred packet, wake, and eventual transmission.
* ``NETDEV_TX_BUSY``, requeue, retry, and final success.
* Direct transmit success and down-device drop.
* Byte-limited dequeue batching and explicit packet-budget accounting.
* Qdisc allocation, per-CPU allocation, and initializer failure injection.
* Four concurrent transmit workers on a multiqueue qdisc device.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with
ten of ten cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and SMP4
with eight of eight cases. Every boot powered down normally.

Native ``rust/kernel.o`` defines all fifteen entries. Native
``net/core/dev.o`` and ``net/sched/sch_generic.o`` define none of them.
Fallback and C-only objects retain the eight externally visible production
entries and their local policy functions. Native ``Module.symvers`` contains
seven ordinary exports, one GPL export, and no private exports.

An external GPL module links all eight public entries. An external proprietary
module links the seven ordinary entries. Both license classes reject each of
the seven internal entries. Reverse disassembly shows the Rust priority,
selection, egress, bypass, deferred-drain, batch, retry, budget, allocation,
and reset paths.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass. The
``W=1`` build compiled every changed package file. It then stopped on the
existing unrelated ``fs/proc/proc_sysctl.c`` unused-variable warning. Strict
checkpatch reports no errors or checks. It reports only the reviewed C export
metadata placement after the conditional fallback block and the false-positive
``NR_CPUS`` check for the encoded ``sender_cpu`` sentinel.

Risk and reopening conditions
-----------------------------

A wrong queue choice can transmit on a stopped or invalid queue. A wrong
bypass decision can reorder packets or bypass required validation. A wrong
deferred-list drain can lose an skb or run the qdisc concurrently.

A wrong retry decision can free an skb while the driver still owns it or retain
it twice. A wrong budget result can starve a queue or exceed the configured
work limit. A wrong allocation rollback can leak a module, device reference,
per-CPU allocation, or qdisc.

Reopen this boundary if skb, Qdisc, Qdisc operations, network-device,
transmit-queue, XPS, socket, statistics, or qdisc private layouts change. Also
reopen it for driver result semantics, queue state bits, qdisc lock modes,
traffic-control egress, netfilter egress, XPS selection, socket reselection,
XFRM offload, transmit weight, deferred-list ordering, or export contracts.
