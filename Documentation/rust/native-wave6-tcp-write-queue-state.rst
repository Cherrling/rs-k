.. SPDX-License-Identifier: GPL-2.0

Native TCP write-queue and memory state
=======================================

Scope
-----

This package moves TCP memory-pressure publication, stream-memory admission,
write-budget fallback, skb queue metadata, push marking, and write-queue purge
ordering to Rust. It is the fourth package in Stage O of Wave 6.

``CONFIG_RUST_TCP_WRITE_QUEUE_STATE`` selects the Rust production entries.
The complete C implementation remains available when the option is disabled or
Rust is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``tcp_enter_memory_pressure()``.
* ``tcp_leave_memory_pressure()``.
* ``tcp_stream_memory_free()``.
* ``tcp_wmem_schedule()``.
* ``tcp_mark_push()``.
* ``tcp_skb_entail()``.
* ``tcp_write_queue_purge()``.

Pressure state
--------------

The pressure entry checks the process-wide advisory bit before publishing a
timestamp. If the bit remains clear, Rust publishes the current kernel time and
increments the TCP memory-pressure statistic. A concurrent publication wins
the collision and receives no duplicate statistic.

The leave entry clears the same bit and accounts the elapsed duration. A zero
value means that another context already cleared pressure, so Rust does not add
a duplicate duration.

Stream memory
-------------

The stream-memory entry compares unsent bytes against the notsent low-water
mark. The wake form doubles the unsent byte count before comparison. A socket
under its send-buffer limit does not select the TCP low-water rejection path.

The write-budget entry first asks the socket memory accounting to schedule the
requested copy. If that fails, Rust applies the bounded fallback. It uses the
minimum write-buffer limit, forces only a positive remainder, and returns no
more than the available forward allocation.

Queue publication
-----------------

Rust marks a write skb for push by setting the push flag and publishing the
current write sequence as the pushed sequence.

The entail entry initializes the skb sequence and end sequence to the current
write sequence and initializes the TCP flags to ACK. Rust then releases the
header, applies packet security policy, queues the skb, charges its true size to
write memory, clears stale Nagle push state, and runs the idle-start check.

Queue teardown
--------------

Rust stops the busy chronograph, dequeues every write skb, removes its timestamp
anchor, and releases its write memory in queue order. After the write queue is
empty, Rust purges the retransmit queue, resets the timestamp-sorted anchor,
clears retransmit hints, and resets packet and backoff counters.

Retained
--------

C retains socket, TCP, skb, page-fragment, iterator, memory-accounting,
statistics, allocation, and transport layouts. C also retains queue storage,
skb release, memory scheduling, slow-start checks, statistics arrays, and the
complete fallback.

The helpers expose one field read, field write, allocation, statistics, queue,
or transport operation. A helper does not own pressure collision, write-budget
fallback, queue publication order, or purge order.

``tcp_stream_memory_free()`` retains its ordinary export. The other six
production entries and all Rust test controls remain unexported through
``rust_unexported_symbols`` in ``rust/Makefile``.

Focused
-------

``CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST`` registers the
``tcp_write_queue_state`` suite.

Native configurations run eight cases. Fallback and C-only configurations run
seven cases. Coverage includes pressure publication and collision, stream-memory
thresholds, write-budget scheduling, skb entail and metadata, push marking,
queue purge, four concurrent workers, and representative one-shot failure
injection.

Validation
----------

The focused suite must pass at SMP1 and SMP4. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT with lockdep, and production configurations must pass W=1
builds. The production configuration must boot at SMP1 and SMP4.

Symbol inspection must show one production definition for each entry. Native C
objects must not define the migrated entries. Fallback and C-only C objects
must define all seven entries. The ordinary stream-memory export must remain.

Risks
-----

The pressure risk is a collision that loses the duration start or records the
same interval twice. The write-budget risk is a forced schedule that over-admits
memory or leaves forward allocation stranded.

The queue risk is metadata publication before ownership, a charge applied after
the skb is no longer owned, or a stale Nagle push bit. The teardown risk is
freeing an skb before its anchor is detached or leaving retransmit state after
the write queue is empty.

The exit condition is one direct production definition for each entry, a
complete C fallback, a clean focused and diagnostic matrix, and a clean symbol
and ABI review.
