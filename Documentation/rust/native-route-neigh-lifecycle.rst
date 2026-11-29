.. SPDX-License-Identifier: GPL-2.0-only

Native route-destination and neighbour lifecycle
================================================

Introduction
------------

``CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE`` selects native Rust for generic
destination allocation, release, route-device detachment, neighbour lookup,
destruction, unresolved resolution, and neighbour output. The option builds on
the native Rust network receive and transmit boundaries.

Rust directly defines these nine production symbols with ordinary exports:

* ``dst_init()``
* ``dst_alloc()``
* ``dst_dev_put()``
* ``dst_release()``
* ``dst_release_immediate()``
* ``neigh_lookup()``
* ``neigh_destroy()``
* ``__neigh_event_send()``
* ``neigh_resolve_output()``

The list, event, resolve, count, and recursive-destroy helpers remain internal.

Ownership boundary
------------------

Rust owns these decisions:

* Destination object initialization order and optional feature fields.
* Destination GC-threshold admission before allocation.
* Destination counting, final-reference detection, and RCU ordering.
* Destination destructor ordering, metadata release, and XFRM child release.
* Route-device ifdown notification and blackhole-device transition.
* Neighbour hash selection, bucket traversal, device match, and key match.
* Neighbour reference acquisition and lookup statistics.
* Dead-entry validation, timer cancellation, queue purge, and final release.
* Unresolved, stale, delay, incomplete, probe, and failed event transitions.
* Immediate-probe selection and resolution timer scheduling.
* Resolution queue byte limits, queue eviction, and unresolved-drop statistics.
* Neighbour recent-use updates, header-cache initialization, and output retry.
* Hardware-header failure ownership and final skb drop.

C retains these primitives:

* ``dst_entry``, ``dst_ops``, ``neighbour``, ``neigh_table``,
  ``neigh_parms``, and hash-table layouts.
* Protocol hash functions, key comparisons, constructors, and neighbour
  operation callbacks.
* RCU, destination reference counting, neighbour locks, bottom-half context,
  timers, and memory barriers.
* Slab caches, per-CPU destination counters, blackhole devices, and metadata
  allocation.
* skb queues, skb references, destination forcing, and drop reasons.
* Network-device callbacks, hardware headers, and device transmit.
* Original ordinary export metadata.

The helper ABI is in ``include/linux/route-neigh-lifecycle-rust.h``. Helpers
translate layouts, perform low-level field and queue operations, invoke
callbacks, and preserve diagnostics. They do not define a production lifecycle
entry.

Destination lifecycle
---------------------

``dst_alloc()`` first checks whether the destination source needs forced GC.
Rust reads the configured threshold and invokes the protocol GC callback only
when counting is enabled and the live count exceeds the threshold.

Rust allocates the slab object and calls ``dst_init()``. Initialization holds
the device reference, installs metrics and protocol operations, resets feature
state, installs discard callbacks, initializes the RCU reference and uncached
route list, records the current jiffies, and adds the destination count last.

``dst_dev_put()`` marks the destination dead before invoking the protocol
ifdown callback. Rust then replaces both discard callbacks and the device
reference through a C helper. The destination remains countable while it
points at the blackhole device.

``dst_release()`` drops one RCU reference. The final reference resets metadata
destination caches, removes the count, and schedules the destruction callback.
``dst_release_immediate()`` performs the same count transition without an RCU
delay.

Rust destruction uses a read memory barrier, extracts an optional XFRM child,
invokes the protocol destroy callback, drops the device and lightweight tunnel
references, and chooses the metadata or slab release path. Rust releases the
XFRM child only after the parent storage is gone.

Neighbour lookup
----------------

``neigh_lookup()`` increments lookup statistics and enters one C RCU read-side
section. Rust reads the current hash table, applies the protocol hash to the
lookup key, selects the shifted bucket, and traverses live hash nodes.

A candidate must match the requested device and protocol key. Rust acquires a
reference with an atomic increment-if-nonzero. A successful acquisition records
a hit and returns the entry. The RCU section ends before return.

Neighbour destruction
---------------------

``neigh_destroy()`` records the destroy statistic. A live entry retains the
existing fatal diagnostic and remains untouched. A dead entry cancels its
timer, purges the address-resolution queue under the neighbour lock, clears the
queue byte count, invokes the device destroy callback, and drops device and
parameter references.

Rust removes the table entry count before scheduling RCU storage release. The
caller must remove hash and device-list nodes before this function.

Unresolved event state machine
------------------------------

``__neigh_event_send()`` takes the neighbour write lock and reads all timing and
queue parameters under that lock. Connected, delayed, and probing entries
return immediately.

A dead stale entry returns without consuming the skb. Other dead entries drop
the skb with the neighbour-dead reason. A non-resolving entry starts an
incomplete cycle when multicast or application probes exist. Rust resets the
probe count, cancels the old timer, records the transition time, and selects
either an immediate one-jiffy retry or a probe timer bounded below by 10 ms.

Entries without probe sources transition directly to failed and drop the skb.
Stale entries transition to delayed and schedule the configured delay timer.

An incomplete entry applies the configured queue byte limit. Rust removes old
skbs from the queue head, accounts their size, drops them with the queue-full
reason, and increments the unresolved-discard statistic. A retained skb gets a
destination reference, enters the queue tail, and updates the queue byte count.

An immediate probe unlocks the neighbour and uses the protocol solicit callback
through the retained probe primitive. Other paths unlock normally. Rust enables
the bottom-half context and traces the final result.

Neighbour output
----------------

``neigh_resolve_output()`` records recent use before inspecting the state.
Entries outside the connected, delayed, and probing sets enter the unresolved
event state machine with immediate probe allowed.

When resolution succeeds immediately, Rust initializes the hardware-header
cache if needed. It fills the header through the retained sequence-lock loop
and transmits through the device stack. A header failure assigns the
neighbour-header drop reason, consumes the skb, and returns ``-EINVAL``.

Focused KUnit
-------------

``CONFIG_ROUTE_NEIGH_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/route_neigh_lifecycle_kunit.c``. Native Rust runs eight cases.
Fallback and C-only configurations run seven cases. The cases cover:

* Destination initialization, counting, immediate release, and destructor
  invocation.
* Route-device detachment, ifdown callback, and blackhole transition.
* RCU destination release and deferred destruction.
* Native destination allocation failure injection.
* ARP neighbour creation, lookup hit, reference release, and device
  destruction callbacks.
* Unresolved event transition and timer state.
* Neighbour resolve-output header construction and real device transmit.
* Four concurrent lookup workers.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT passed SMP1 and SMP4 with
eight of eight cases. Fallback, C-only, and KASAN with lockdep passed SMP1 and
SMP4 with seven of seven cases. Every boot powered down normally.

Native ``rust/kernel.o`` defines all nine entries. Native ``net/core/dst.o``
and ``net/core/neighbour.o`` define none. Fallback and C-only objects retain
the nine entries and their local lifecycle policy. Native ``Module.symvers``
contains nine ordinary exports and no private exports.

An external GPL module and an external proprietary module link all nine public
entries. Both license classes reject the internal destroy and RCU-destroy
symbols. Reverse disassembly shows destination initialization and recursive
release, neighbour bucket lookup, event-state transitions, queue limits,
immediate probing, destruction ordering, and resolve output.

Rustfmt, Clippy, Rustdoc, focused Sphinx, and ``git diff --check`` pass. The
``W=1`` build compiled the package Rust, KUnit, destination, and neighbour
objects. It then stopped on the unrelated existing unused variable in
``fs/proc/proc_sysctl.c``. Strict checkpatch reports only the reviewed
new-file warning after the package added its MAINTAINERS entry.

Risk and reopening conditions
-----------------------------

A wrong destination reference transition can free a route while a reader still
uses it or leak its device, metadata, metrics, or XFRM child. A wrong GC
decision can overrun a protocol destination cache.

A wrong neighbour lookup can return a dead entry or acquire no reference. A
wrong event transition can lose an unresolved skb, run a stale queue, exceed a
byte limit, or schedule duplicate probes. A wrong destruction order can free a
neighbour while timer, RCU, or device users retain access.

Reopen this boundary if destination, neighbour, neighbour parameter, hash
table, device, skb queue, or statistics layouts change. Also reopen it for key
comparison, hash selection, timer semantics, NUD state bits, queue limits,
device callbacks, header operations, or export contracts.
