.. SPDX-License-Identifier: GPL-2.0-only

Native TCP state receive input
==============================

Introduction
------------

``CONFIG_RUST_TCP_STATE_INPUT`` selects native Rust for the TCP state
receive entry. Rust directly defines the production
``tcp_rcv_state_process()`` symbol. The complete C implementation remains
available when the option is disabled.

The entry receives segments in every TCP state except established and
time-wait. Established input uses the separate native entry. This migration
owns state dispatch, validation order, ACK error classification, listener and
SYN-SENT admission, SYN-RECEIVED establishment, FIN-WAIT transitions,
closing-state completion, urgent-data ordering, and receive-queue transfer.

Rust-owned policy
-----------------

Rust owns these receive decisions:

* Drop a segment for a socket in ``TCP_CLOSE``.
* Reject ACK, RST, FIN-with-SYN, and other invalid listener segments in the
  original order.
* Enter the retained listener connection-request callback and consume a valid
  SYN.
* Run the retained SYN-SENT algorithm, classify its return value, and finish
  its urgent-data and send-check recovery.
* Detect a Fast Open request, validate it, and preserve its encoded drop
  reason.
* Require ACK, RST, or SYN before slow-path validation.
* Classify zero and negative ACK results for SYN-RECEIVED and closing states.
* Advance SYN-RECEIVED through authentication, state publication, socket
  wakeup, sequence and window initialization, pacing, MSS, AccECN, fast-path,
  and pending-shutdown transitions.
* Run FIN-WAIT-1 transfer cleanup, FIN-WAIT-2 publication, dead-socket abort,
  linger, FIN timer, keepalive timer, and time-wait selection.
* Consume completed CLOSING and LAST-ACK segments after time-wait creation or
  final metrics and teardown.
* Run urgent-data processing and the state-dependent receive-queue rules for
  CLOSE-WAIT, CLOSING, LAST-ACK, FIN-WAIT, and ESTABLISHED.
* Run MPTCP subflow option policy, receive-side abort recovery, and final send
  checks with the original ordering.
* Drop, consume, or return every segment through exactly one ownership path.

Retained C boundary
-------------------

C retains these layouts and primitives:

* ``struct sk_buff``, ``struct sock``, ``struct tcp_sock``, request, child,
  timer, and protocol control-block layouts.
* Listener connection-request, SYN-SENT, Fast Open, child, and request
  algorithms.
* ACK, PAWS, sequence, timestamp, option, authentication, congestion-control,
  MPTCP, urgent-data, and receive-queue algorithms.
* Socket and bottom-half locks, RCU, timers, time-wait creation, metrics,
  traces, statistics, callbacks, and packet transmission.
* The complete C state receive entry and all original export metadata.

The helper ABI is in ``include/linux/tcp-state-input-rust.h``. Each helper
performs one layout-sensitive primitive or protocol operation. Rust owns the
ordering and branch policy that connects those operations.

Early state admission
---------------------

Rust snapshots socket state and packet control flags before changing receive
state. A CLOSE segment is dropped internally with
``SKB_DROP_REASON_TCP_CLOSE`` and returns zero, matching the original function
contract.

Listener admission rejects an ACK immediately. RST, SYN-with-FIN, and other
invalid combinations are dropped internally. A valid SYN enters the retained
connection-request callback and the skb is consumed.

SYN-SENT input uses the retained SYN-SENT algorithm. Non-negative results are
return values from that algorithm. A negative Fast Open result runs urgent-data
processing, releases the skb, and runs the data send check.

Slow-path validation
--------------------

Rust refreshes the socket, resets timestamp observation, checks the Fast Open
request, and requires a valid control flag. It then calls the retained PAWS and
sequence validation. Validation failure consumes the skb and returns zero.

Rust passes ``FLAG_SLOWPATH``, ``FLAG_UPDATE_TS_RECENT``, and
``FLAG_NO_CHALLENGE_ACK`` to ACK processing. A zero ACK result for SYN-RECEIVED
returns ``SKB_DROP_REASON_TCP_OLD_ACK``. A negative ACK result is converted
back to a positive reason. Closing states send a challenge ACK, drop the skb,
and continue with a successful return.

SYN-RECEIVED establishment
--------------------------

Rust limits SYN-ACK delivery accounting, RTT measurement, and MSS adjustment
to their original conditions. Fast Open and ordinary passive establishment
use separate retained transfer initialization.

Rust then sequences authentication, a memory barrier, ESTABLISHED publication,
state-change notification, crossed-SYN wakeup, sequence and window
initialization, pacing, last-send time, receive MSS, AccECN accounting, fast
path activation, and pending send shutdown.

Closing transitions
-------------------

FIN-WAIT-1 input runs Fast Open cleanup before checking whether all sent data
is acknowledged. Rust publishes FIN-WAIT-2 and records send shutdown, confirms
the route, and wakes a non-dead socket.

A dead socket with negative linger aborts immediately. An out-of-order FIN
after close can disable active Fast Open and abort. Otherwise Rust selects the
keepalive timer or FIN-WAIT-2 time-wait transition from the computed FIN time
and socket ownership.

CLOSING input creates time-wait when all sent data is acknowledged. LAST-ACK
input updates metrics and completes teardown. Both paths consume the skb and
return zero.

Urgent data and receive queue
-----------------------------

Rust checks urgent data before processing segment text. CLOSE-WAIT, CLOSING,
and LAST-ACK reject out-of-order data unless the retained MPTCP option policy
accepts it. FIN-WAIT states reject post-shutdown out-of-order data with a reset.
Accepted data enters the retained receive queue.

Rust inspects the state again after queue insertion because the queue can move
the socket to time-wait. A socket that is not closed runs the data and ACK send
checks. A segment that did not enter the queue is dropped with the final reason.

Focused KUnit
-------------

``CONFIG_TCP_STATE_INPUT_KUNIT_TEST`` adds nine cases:

* Drop a segment for a CLOSE socket.
* Reject an ACK on a real listener.
* Drop a reset received by a real listener.
* Process a valid SYN through a real listener request.
* Reject an invalid ACK in SYN-SENT and return its reset reason.
* Queue data received in FIN-WAIT-1.
* Queue data received in ESTABLISHED.
* Inject a failure after validation.
* Complete four concurrent established receives.

The tests use real TCP sockets, listener requests, routes, and skbs. Native
runs inspect state, ACK, queue, consume, and drop events. Fallback and C-only
runs validate the same return and ownership behavior without reading Rust-only
event state.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust entry       9 of 9         9 of 9
C fallback            Rust enabled, C entry        8 of 8         8 of 8
C-only                ``CONFIG_RUST=n``            8 of 8         8 of 8
Lockdep               PROVE_LOCKING                9 of 9         9 of 9
KASAN                 Generic inline KASAN         9 of 9         9 of 9
====================  ==========================  =============  =============

The full native KUnit run covers the focused case and adjacent TCP, receive,
routing, and networking suites with 223 passes, one skip, and no failures.
Native ``rust/kernel.o`` defines ``tcp_rcv_state_process()``. Native
``net/ipv4/tcp_input.o`` does not define the entry. Fallback and C-only
``net/ipv4/tcp_input.o`` objects retain the complete C entry.
``Module.symvers`` contains no export for the internal migrated symbol.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, focused ``W=1``,
clang-format, strict checkpatch, and ``git diff --check`` cover the final
source state.

Risk and reopening conditions
-----------------------------

A wrong early-state dispatch can consume or return a segment under the wrong
contract. A wrong ACK classification can reset a valid connection or continue
a failed handshake. A wrong SYN-RECEIVED publication can expose incomplete
sequence, window, authentication, or congestion-control state.

A wrong FIN transition can leak a timer, destroy a live socket, or retain a
closed socket. A wrong receive-queue transition can double-free an skb or lose
payload. A wrong state read after queue insertion can suppress required send
checks.

Reopen this boundary if listener request, SYN-SENT, Fast Open, ACK, PAWS,
authentication, SYN-RECEIVED, FIN-WAIT, CLOSING, LAST-ACK, time-wait, MPTCP,
urgent-data, receive-queue, or return-reason contracts change.
