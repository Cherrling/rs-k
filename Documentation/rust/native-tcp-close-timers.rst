.. SPDX-License-Identifier: GPL-2.0

Native TCP close and timer policy
=================================

Scope
-----

``tcp-close-timers`` is package 42 in the Wave 4 core execution-stack
migration. Rust directly defines the close-state table, FIN queueing,
``__tcp_close()``, orphan retry limits, write-timeout policy, zero-window
probe policy, and keepalive state selection.

The complete C implementation remains under
``#ifndef CONFIG_RUST_TCP_CLOSE_TIMERS``. Disabling the option selects the
historical close, FIN, and timer-policy code.

Close-state transition
----------------------

``tcp_close_state()`` reads the current TCP state and selects the next state
from the Rust transition table. An established connection and a half-open
receive connection enter ``TCP_FIN_WAIT1``. A passive-close connection enters
``TCP_LAST_ACK``. Closing, last-acknowledge, and FIN-wait states remain in
their current state. All other states enter ``TCP_CLOSE``.

Only the three FIN-producing transitions return the FIN action. Rust publishes
the selected state through the retained ``tcp_set_state()`` primitive before
the caller queues a FIN.

FIN publication
---------------

``tcp_send_fin()`` first selects the writable tail. If the write queue is
empty, Rust checks memory pressure. Under pressure, Rust can attach the FIN
to the last retransmit-queue skb and advance ``snd_nxt`` to represent the
sequence byte already sent.

When an unsent tail exists, Rust marks the FIN, extends ``end_seq``, and
advances ``write_seq`` in that order. Otherwise Rust allocates a control skb,
initializes it for the current ``write_seq``, queues it, and then starts
pending-frame transmission.

Close orchestration
-------------------

``__tcp_close()`` owns the close branch order:

1. Mark both directions shut down.
2. Stop a listener or drain the receive queue.
3. Select repair disconnect, unread-data reset, zero-linger abort, FIN, or a
   closed transition.
4. Wait for close progress.
5. Hold and orphan the socket under the BH lock.
6. Apply FIN-wait, lingering, out-of-memory, and namespace-exit policy.
7. Destroy a connection that reached ``TCP_CLOSE``.

C retains socket locking, backlog release, socket memory checks, reset
transmission, TIME_WAIT creation, waitqueues, fast-open request removal, and
socket destruction. Rust controls the order and result of each decision.

Timer policy
------------

Rust selects orphan retry limits from the network policy, soft ICMP errors,
and the current liveness state. The write-timeout policy distinguishes SYN
state limits, first-retry MTU probing, orphan policy, user timeout, resource
limits, blackhole notification, BPF notification, and destination rehash.

Rust also owns zero-window probe and keepalive decisions. These include probe
timestamps, user and retry limits, orphan resource handling, FIN_WAIT2
lingering, keepalive probe counts, send-wakeup results, and timer rearm
intervals.

C retains timer callbacks, timer queues, BH locking, socket ownership checks,
packet transmission, byte and packet counters, callbacks, and shared layouts.

Failure injection
-----------------

``CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST`` enables 97 stage counters and one
one-shot checkpoint for each stage. The test controls also force the FIN
memory-pressure branch and expose the close transition table directly.

Behavior cases run with either the C implementation or the native Rust
implementation selected. Transition, FIN-pressure, and failure-injection
cases run only with the native implementation.

Validation gate
---------------

The unit must pass:

* Native, KASAN, and PREEMPT_RT with lockdep KUnit runs with eight cases on
  SMP1 and SMP4.

* Fallback and C-only KUnit runs with four behavior cases on SMP1 and SMP4.

* FIN append, normal close, zero-linger close, timer policy, and four
  concurrent close workers.

* All 97 stage counters and 97 injected checkpoints.

* Native, fallback, C-only, KASAN, and PREEMPT_RT production boots on SMP1
  and SMP4.

* Symbol placement, export class, module ABI, and disassembly.

* A Native production build defines the seven entries once, omits all test
  controls, and adds no ``Module.symvers`` or ``ksymtab`` export. Native C
  objects contain references only. Fallback and C-only objects retain the
  complete C definitions.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Risk
----

A wrong close transition can send a FIN after a reset or leave a socket
reachable in a closed hash table. A wrong FIN merge can cover the wrong
sequence byte.

A wrong orphan or user-timeout policy can retain a useless socket or terminate
a live connection. A wrong keepalive or zero-window decision can stall a
connection or spin probes forever.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* TCP close-state, FIN sequence, lingering, or orphan rules change.

* Write-timeout, probe, keepalive, TIME_WAIT, or resource policy changes.

* Socket locking, timer callback, packet transmission, reset, or destruction
  ordering changes.

* Kernel Rust gains safe direct interfaces for a retained C primitive.
