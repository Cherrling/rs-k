.. SPDX-License-Identifier: GPL-2.0-only

Native TCP connection and request state
=======================================

Introduction
------------

``CONFIG_RUST_TCP_CONNECTION_CORE`` selects native Rust for IPv4 TCP
connection establishment, SYN request admission, request receive-window
negotiation, connection receive dispatch, socket initialization, and socket
destruction. The option builds on the native Rust network receive, transmit,
route, neighbour, and UDP boundaries.

Rust directly defines these production symbols:

* ``tcp_v4_connect()``
* ``tcp_v4_conn_request()``
* ``tcp_openreq_init_rwin()``
* ``tcp_v4_do_rcv()``
* ``tcp_v4_init_sock()``
* ``tcp_v4_destroy_sock()``

All six entries remain internal and have no export metadata.

Ownership boundary
------------------

Rust owns these decisions:

* Outbound address validation and route-admission recovery.
* Source selection, destination publication, inherited timestamp reset, and
  extension-header accounting.
* SYN-SENT publication, connect hashing, selected-port route replacement,
  sequence and timestamp initialization, random identifier selection, and
  deferred Fast Open return.
* Every successful and failed completion path after connect preparation,
  including state, source-address, route-capability, and destination-port
  rollback.
* Broadcast and multicast SYN rejection and listener drop accounting.
* Request receive-window clamp selection, receive-buffer limits, BPF initial
  window input, MSS quantization, and window-scale publication.
* Platform receive-policy rejection, established fast-path selection,
  checksum recovery, listener SYN-cookie dispatch, child backlog handoff, and
  other-state receive processing.
* Reset transmission and skb drop selection after receive-policy, checksum, or
  state-machine errors.
* TCP socket base initialization and IPv4 operation installation.
* Final socket destruction order for user fragments, transmit timers,
  congestion control, upper-layer protocol state, write and out-of-order
  queues, bind-bucket release, Fast Open state, saved SYN state, and socket
  accounting.

C retains these primitives:

* Socket, TCP socket, request socket, time-wait socket, skb, route, timer, and
  network namespace layouts.
* Route lookup, hash insertion, port selection, Fast Open, congestion control,
  upper-layer protocol, write-queue, receive-state, reset, cookie, and
  transmission algorithms.
* Socket, listener, request, timer, and receive locks plus RCU and bottom-half
  context.
* Initial sequence generation, random identifiers, XFRM, packet security,
  tracing, statistics, and protocol callbacks.
* The original export metadata.

The helper ABI is in ``include/linux/tcp-connection-rust.h``. Helpers expose
layout fields, invoke retained protocol algorithms, and perform narrow
primitive operations. They do not define a production TCP entry.

Outbound connection
-------------------

``tcp_v4_connect()`` first checks the address length and IPv4 family. Rust
asks the route helper to create the initial route, records the original source
and destination ports, and restores the actual destination selected by the
route.

A multicast or broadcast route is rejected with ``ENETUNREACH``. A route error
also updates the out-of-route counter when its cause is ``ENETUNREACH``.
``connect_prepare()`` then publishes the selected source, resets inherited
timestamp state when the destination changes, records the destination port and
address, adds IP and push security overhead, and resets the MSS clamp.

Rust publishes ``TCP_SYN_SENT`` before connect hashing. A successful hash is
followed by transmit-hash selection and a route refresh for the selected
ports. The refreshed route installs socket route capabilities and the
timestamp resolution setting.

Rust then initializes the secure sequence and timestamp offset, the random IP
identifier, deferred Fast Open state, and the initial SYN. A deferred Fast Open
result returns immediately. Errors before that point close the state, reset
the bound source, release an uncommitted route, clear route capabilities, and
clear the destination port.

SYN request admission
---------------------

``tcp_v4_conn_request()`` rejects packets received through broadcast or
multicast routes. Rust updates listener drop accounting and consumes the
packet without creating request state. Unicast packets enter the retained TCP
request algorithm with the IPv4 request and address-family operations.

``tcp_openreq_init_rwin()`` reads listener space, clamped MSS, listener window
clamp, destination metrics, receive-buffer locks, BPF initial-window input, and
timestamp and window-scale option state.

An empty listener clamp falls back to the route window metric. A user receive
buffer lock limits a larger or unset clamp. A BPF initial window that exceeds
the listener space becomes the effective space, capped at ``INT_MAX``. Rust
subtracts the aligned timestamp option length from the MSS, applies the
retained initial-window algorithm, and publishes the receive window, clamp,
and scale into the request.

Connection receive
------------------

``tcp_v4_do_rcv()`` begins with the retained platform receive-policy check. A
policy drop updates input errors and transfers the skb to the drop helper.

An established socket enters the retained fast path, which stores receive
hashing and NAPI metadata and validates the cached destination before calling
the established receive state machine.

Other states complete checksum validation before state processing. A checksum
failure records the trace event and checksum and input counters, then drops the
packet with the TCP checksum reason.

For a listener, Rust runs SYN-cookie validation. A cookie can replace the
listener with a child socket. A child socket enters backlog processing and
releases its lookup reference. A backlog error sends a reset and drops the
packet. A non-listener socket records its receive hash.

Finally, Rust enters the retained TCP state machine. A zero result completes
the receive path. Any nonzero result selects reset transmission and skb drop.

Socket lifecycle
----------------

``tcp_v4_init_sock()`` calls the retained TCP base initializer and then
installs IPv4 connection operations and, when configured, IPv4 MD5 and
authentication operations and the destructor.

``tcp_v4_destroy_sock()`` performs every cleanup stage in protocol order. Rust
releases page-pool-backed user fragments, destroys the user-fragment xarray,
emits the destroy trace, clears transmit timers, removes congestion-control and
upper-layer protocol state, purges the write queue, runs the Fast Open
out-of-order check, and purges the out-of-order queue.

Rust then releases a bind bucket when present, checks that no Fast Open request
remains, frees any Fast Open request, destroys the Fast Open cipher, frees the
saved SYN, and decrements socket accounting.

Focused KUnit
-------------

``CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST`` enables
``lib/tests/tcp_connection_core_kunit.c``. Native Rust runs fourteen cases.
Fallback and C-only configurations run eight cases. The cases cover:

* TCP socket creation and final destruction.
* Short-address and wrong-family connection rejection.
* A successful route and connection start.
* Native connect-hash failure and rollback.
* Native route, selected-port route, and Fast Open failure rollback.
* Broadcast SYN rejection.
* Native listener state dispatch from a constructed IPv4/TCP packet.
* Request receive-window negotiation and Native window failure injection.
* Native request admission failure injection.
* Bad-checksum receive recovery and Native receive failure injection.
* IPv4 protocol delivery through ``tcp_v4_rcv()`` into Native receive
  dispatch.
* Four concurrent socket creation and destruction workers.

Validation
----------

Native, PREEMPT_RT, and DEBUG_VFS with PREEMPT_RT pass SMP1 and SMP4 with
fourteen of fourteen cases. Fallback, C-only, and KASAN with lockdep pass SMP1
and SMP4 with eight of eight cases. Every boot powers down normally.

Native ``rust/kernel.o`` defines all six entries. Native
``net/ipv4/tcp_ipv4.o`` and ``net/ipv4/tcp_minisocks.o`` define none of them.
Fallback and C-only objects retain the original entries. Native
``Module.symvers`` contains no export for any migrated entry.

GPL and proprietary external modules are rejected for all six internal
symbols. Reverse disassembly shows connection rollback, request window
selection, receive state dispatch, and ordered socket teardown branches.

Rustfmt, Rustfmt check, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
``git diff --check`` pass. Strict checkpatch reports only the retained Fast
Open invariant ``BUG_ON()``. The ``W=1`` build compiles the package objects.

Risk and reopening conditions
-----------------------------

A wrong connect transition can bind to the wrong address, leak a route, leave
a socket hashed after failure, or publish an invalid sequence. A wrong request
window can underflow the listener buffer, advertise an invalid scale, or
reject legitimate handshakes.

A wrong receive transition can bypass checksum or reset policy, lose an skb,
release a child reference twice, or enter the wrong TCP state machine. A wrong
destroy order can retain timers, queue state, upper-layer protocol state, or
bind-bucket references after the socket disappears.

Reopen this boundary if socket, TCP, request, route, skb, timer, or network
namespace layouts change. Also reopen it for route or source-selection
semantics, hash or port rules, Fast Open, receive-window selection, BPF socket
operations, checksum policy, reset policy, congestion-control cleanup,
upper-layer protocols, socket accounting, or export contracts.
