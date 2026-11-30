.. SPDX-License-Identifier: GPL-2.0-only

Native IPv4 TCP receive entry
=============================

Introduction
------------

``CONFIG_RUST_TCP_V4_RECEIVE_ENTRY`` selects native Rust for the IPv4 TCP
receive entry. Rust directly defines the production ``tcp_v4_rcv()`` symbol.
The complete C implementation remains available when the option is disabled.

The entry sits above ``tcp_v4_do_rcv()``. The connection core owns established
and listener receive dispatch. This migration owns admission to that dispatch
and every lookup, request, time-wait, backlog, and ownership decision that
precedes it.

Rust-owned policy
-----------------

Rust owns these receive decisions:

* Reject packets that are not addressed to this host.
* Count input segments and validate the TCP header length.
* Start checksum validation before socket lookup.
* Look up an IPv4 TCP socket and retain its reference class.
* Route request-socket packets through XFRM, authentication, checksum, filter,
  listener migration, and request checking.
* Restart lookup after a request migration race or a stolen request.
* Route time-wait packets through policy, checksum, SYN recall, ACK, and reset
  outcomes.
* Apply minimum TTL, XFRM, TCP authentication, netfilter, and socket filter
  policy after lookup.
* Select direct receive or socket backlog admission.
* Release listener, request, child, time-wait, and socket references on every
  success and failure path.
* Transfer the skb to direct receive, backlog, reset, or final drop paths.

Retained C boundary
-------------------

C retains these layouts and primitives:

* ``struct sk_buff``, ``struct sock``, request, time-wait, route, and timer
  layouts.
* IPv4 and TCP lookup, hash, reuseport, XFRM, authentication, checksum,
  filter, netfilter, and request algorithms.
* Socket and bottom-half locks, RCU, receive statistics, tracing, reset
  construction, and packet transmission.
* Request checking, child processing, time-wait state processing, cookie
  handling, and the ``tcp_v4_do_rcv()`` protocol callback.
* The complete C receive entry and all original export metadata.

The helper ABI is in ``include/linux/tcp-v4-receive-rust.h``. Each helper
performs a single kernel primitive or protocol callback. Rust owns the
ordering and branch policy that connects those operations.

Lookup and request processing
-----------------------------

The initial lookup has four outcomes:

* No socket enters checksum recovery, reset transmission, and final drop.
* An established or listening socket enters the common process path.
* A request receive socket enters request authentication and migration.
* A time-wait socket enters its dedicated state path.

The request path releases the listener reference if reuseport migration fails
and restarts lookup. If another CPU created the full socket and consumed the
request, Rust restores the original IPv4 control block and restarts lookup.
This avoids discarding a packet that now has a valid child socket.

When ``tcp_check_req()`` returns a child, Rust hands the child to backlog
processing. A child processing failure sends a reset, releases the child and
listener references, and drops the skb.

Time-wait processing
--------------------

Rust applies XFRM and checksum policy before time-wait state processing. A
new SYN can recall a listener. Rust then releases the time-wait socket and
continues through the normal listener path with the recalled listener.

ACK, out-of-window ACK, and SUCCESS outcomes consume the time-wait reference
through their C protocol operations. Reset and SYN-policy failures release
the time-wait reference explicitly. Every outcome leaves the skb owned by
exactly one completion path.

Process and backlog
-------------------

After lookup, Rust applies TTL, XFRM, authentication, netfilter, and socket
filter policy. Header control-block restoration occurs after filtering.
Listener packets call ``tcp_v4_do_rcv()`` directly.

Other packets update the incoming CPU, take the bottom-half socket lock, and
update segment statistics. Rust calls direct receive when userspace does not
own the socket. If userspace owns the socket, Rust calls ``tcp_add_backlog()``
and leaves the skb queued on success. A backlog failure releases the socket
lock and returns the drop reason to Rust.

Focused KUnit
-------------

``CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST`` adds eight cases:

* Reject a packet with ``PACKET_OTHERHOST`` before lookup.
* Reject a TCP header with a too-small data offset.
* Reject a packet with a bad TCP checksum.
* Send a reset for a valid no-socket segment.
* Dispatch a SYN through a real loopback listener.
* Find a real request socket on SYN retransmission.
* Inject a process failure before listener dispatch.
* Complete four concurrent no-socket receives.

The tests use real IPv4 routes, skbs, listeners, request sockets, checksum
state, and protocol lookup. Native and Rust-connection runs verify request
publication. Native runs also inspect production branch events and the
process failure injection. C-only runs verify listener stability without
transferring request ownership away from the retained connection core.

Validation
----------

====================  ==========================  =============  =============
Configuration         Features                    SMP4           SMP1
====================  ==========================  =============  =============
Native                PREEMPT_RT, Rust entry       8 of 8         8 of 8
C fallback            Rust enabled, C entry        7 of 7         7 of 7
C-only                ``CONFIG_RUST=n``            7 of 7         7 of 7
Lockdep               PROVE_LOCKING                8 of 8         8 of 8
KASAN                 Generic inline KASAN         8 of 8         8 of 8
====================  ==========================  =============  =============

The full native KUnit run covers TCP connection, UDP, network receive
dispatch, routing, and adjacent networking suites with 206 passes, one skip,
and no failures. Native ``rust/kernel.o`` defines ``tcp_v4_rcv()``. Native
``net/ipv4/af_inet.o`` contains an absolute relocation to the Rust definition
for its protocol handler table. Native ``net/ipv4/tcp_ipv4.o`` and C-only
``net/ipv4/tcp_ipv4.o`` are checked for the expected fallback ownership.
``Module.symvers`` contains no export for the internal migrated entry.

Rustfmt, Clippy, Rustdoc, focused Sphinx generation, focused ``W=1``,
clang-format, strict checkpatch, and ``git diff --check`` cover the final
source state.

Risk and reopening conditions
-----------------------------

A wrong lookup transition can deliver a packet to the wrong socket. A missed
lookup or request reference release can retain a socket or listener. A wrong
request restart can discard a valid child handshake. A wrong time-wait path
can kill a connection too early or leak a time-wait socket. A wrong backlog
transition can double-free or reorder a segment.

Reopen this boundary if socket lookup, request checking, time-wait processing,
receive control blocks, socket locks, backlog state, filters, security policy,
receive statistics, or the return contract of ``tcp_v4_do_rcv()`` changes.
