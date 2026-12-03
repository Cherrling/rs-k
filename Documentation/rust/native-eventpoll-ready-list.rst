.. SPDX-License-Identifier: GPL-2.0-only

Native eventpoll ready-list state
=================================

Status and scope
----------------

``CONFIG_RUST_EVENTPOLL_READY_LIST`` selects native Rust for eventpoll
availability checks, ready-list scans, poll callbacks, overflow handling, and
event delivery. The native build excludes the corresponding C definitions.
The complete C implementations remain available when this option is disabled.

Rust directly defines these production entries:

* ``ep_events_available()``.
* ``ep_start_scan()`` and ``ep_done_scan()``.
* ``ep_poll_callback()``.
* ``ep_deliver_event()`` and ``ep_send_events()``.

All six entries remain unexported.

Ownership
---------

Rust owns these production decisions:

* Ready-list and scan-batch transitions.
* Scan sequence and overflow-list entry and exit order.
* Poll callback event filtering and duplicate suppression.
* Overflow insertion and scan-completion requeue order.
* Eventpoll and poll wait-queue wake selection.
* Exclusive and non-exclusive callback results.
* ``POLLFREE`` wait-entry removal and publication.
* User-copy failure recovery and ready-event retry.
* Oneshot masking and level-triggered requeue.
* Fatal-signal and maximum-event termination.

C retains the eventpoll, epitem, and poll wait layouts. C also retains spinlock,
seqcount, list, waitqueue, RCU, and wakeup-source primitives. C keeps poll
callback registration, file pinning, user-copy helpers, and the complete
fallback implementations.

The helper ABI is in ``include/linux/eventpoll-ready-list-rust.h``. C helpers
expose shared layouts, synchronization, and callback primitives. They do not
retain a second ready-list state machine.

Ready-list scans
----------------

``ep_start_scan()`` holds the eventpoll lock, begins the sequence write
section, splices the ready list into the caller's private scan batch, and
enters scan mode. Poll callbacks that arrive during the scan queue items on the
overflow list.

``ep_done_scan()`` holds the eventpoll lock and drains the overflow list in its
reverse insertion order. It removes the overflow marker before it tests
whether the caller still owns the item on the scan batch. Items that remain on
the scan batch are not added twice.

Rust exits scan mode inside the sequence write section, merges the remaining
scan batch, ends the sequence write section, relaxes the eventpoll wakeup
source, and wakes an eventpoll waiter when the merged ready list is not empty.

Poll callbacks
--------------

``ep_poll_callback()`` records the busy-poll NAPI identifier under the
eventpoll lock. A callback with no public event bits, or with a key that does
not match the item mask, skips ready-list and waitqueue activity.

The callback still performs the common unlock path. A non-exclusive item
returns one, as the C waitqueue contract requires. A ``POLLFREE`` callback
removes the wait entry and publishes a null waitqueue head even when the item
mask currently rejects the event key.

For an accepted event, Rust queues one item on the scan overflow list or the
ready list. Both paths suppress duplicate insertion. Rust then selects optional
synchronous eventpoll wakeup, poll wakeup after unlock, and the callback result
from the exclusive state.

Event delivery
--------------

``ep_send_events()`` returns ``-EINTR`` for a pending fatal signal. Otherwise,
it initializes a private poll table and scan batch, holds the eventpoll mutex,
and walks the scan batch without the eventpoll lock.

For each item, Rust updates wakeup-source ownership, removes the item from the
scan batch, and repeats the watched-file poll under the eventpoll mutex. No
event keeps the item off the ready list until a later callback queues it
again.

Rust copies a ready event to user memory. A copy fault inserts the item at the
head of the remaining scan batch and preserves ``-EFAULT`` in the result. Rust
then completes the scan, which restores the item to the ready list.

After a successful copy, Rust clears public interest bits for a oneshot item.
A level-triggered item returns to the ready-list tail for the next wait. An
edge-triggered item stays off the ready list.

Focused KUnit
-------------

``CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST`` enables
``lib/tests/eventpoll_ready_list_kunit.c``. The suite has five cases:

* Ready-list scan entry, availability, and completion.
* Callback filtering, duplicate suppression, and overflow ordering.
* Oneshot, level-triggered, edge-triggered, and empty re-poll policy.
* User-copy failure recovery and zero-event termination.
* Four concurrent callback workers over 256 items.

All five behavior cases run with native Rust, the C fallback, and a C-only
build. Native runs also verify the callback disabled, filter, overflow, and
wake stages. The disabled-item test exercises ``POLLFREE`` on the common exit
path.

Validation record
-----------------

Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass five cases on SMP1
and SMP4. Fallback and C-only runs pass the same five behavior cases on SMP1
and SMP4.

All ten production boots reached the expected missing-root-filesystem panic.
The KASAN boots reported no KASAN failure. The PREEMPT_RT with lockdep boots
reported no lock dependency failure.

Native ``rust/kernel.o`` defines all six production entries. Native
``fs/eventpoll.o`` contains references and the helper ABI, but no duplicate
production definition. Fallback and C-only objects retain the complete C
implementation. The production linked image contains no eventpoll ready-list
test symbol.

None of the six entries or the two test controls enter ``Module.symvers``.
Disassembly shows Rust callback filtering, exclusive-result selection,
overflow insertion, and helper-based unlock paths in the linked image.

Focused rustfmt, Clippy, Rustdoc, Rust Sphinx generation, strict checkpatch,
and ``git diff --check`` pass. The focused Sphinx build reports only the
pre-existing unresolved ``../process/kernel-docs`` reference.

The ``W=1`` builds compile ``fs/eventpoll.o`` in native, fallback, C-only, and
PREEMPT_RT configurations without a package warning. A strict whole-tree
``W=1`` build stops on the existing ``fs/proc/proc_sysctl.c`` unused-variable
warning. With that pre-existing warning nonfatal, all four whole-tree builds
complete and report no warning in this package.

Retained boundaries
-------------------

The eventpoll boundary is valid only while shared eventpoll and epitem
layouts, spinlock and seqcount transitions, intrusive list operations,
waitqueue callbacks, RCU and wakeup-source primitives, poll callback
registration, file pinning, user-copy helpers, and the unexported entry policy
remain named C boundaries. Rust defines every production entry and owns every
ready, overflow, delivery, wake, copy-failure, oneshot, and requeue decision.

Risk and reopening conditions
-----------------------------

A wrong scan transition can lose a callback, duplicate a ready item, or expose
an item after its lifetime ends. A wrong overflow merge can reverse events or
leave a scan batch linked twice.

A wrong callback result can suppress an eventpoll wake. A missed ``POLLFREE``
unlock path can leave a torn-down wait entry linked. A wrong delivery rollback
can lose events after a user-copy fault, while a wrong terminal transition can
requeue a oneshot or edge-triggered item.

Reopen this boundary if eventpoll, epitem, or poll waitqueue layouts change.
Also reopen it if scan mode encoding, sequence protection, callback results,
``POLLFREE`` publication, wakeup ordering, user-copy behavior, or oneshot and
edge semantics change.
