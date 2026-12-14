.. SPDX-License-Identifier: GPL-2.0

Wave 6 netlink message state
============================

Scope
-----

This optional package moves central netlink message construction,
acknowledgment, receive validation, and notification delivery selection to
native Rust.

Rust directly defines four production entries:

* ``__nlmsg_put()``.
* ``netlink_ack()``.
* ``netlink_rcv_skb()``.
* ``nlmsg_notify()``.

Rust owns header construction, aligned payload admission, ACK capture and
error-payload selection, extended-ACK admission, allocation rollback, request
stream validation, callback result handling, request removal, multicast and
report reference ordering, and delivery error normalization.

C retains the ``sk_buff``, ``nlmsghdr``, ``nlmsgerr``, extended-ACK, netlink
socket, and callback layouts. It also retains socket-buffer allocation and
tailroom primitives, unicast and broadcast transmission, netlink
``test_bit()`` state, extended-ACK attribute encoding, policy dumps, warning
sites, and the complete fallback.

Entry ownership
---------------

``__nlmsg_put()`` reserves one aligned message and writes every fixed header
field. Rust checks all size arithmetic before it publishes the tail movement.
It also zeroes only the alignment padding after the requested payload.

``netlink_ack()`` selects capped or uncapped error payloads. Rust includes the
original request only when the caller did not request capping. It computes
extended-ACK admission through the retained encoder, allocates the exact
aligned message, copies the nested request header and payload, fills extended
ACK attributes, finalizes the outer length, and unicasts the result.

Construction failure rolls back the unpublished ACK socket buffer. Rust then
sets ``ENOBUFS`` on the retained request socket and reports the error through
the existing socket callback.

``netlink_rcv_skb()`` owns the complete request-stream loop. It validates every
header length against the remaining input, skips non-request and control
messages, invokes the retained callback ABI, suppresses ACKs for ``-EINTR``,
and acknowledges errors or explicit ACK requests. It removes exactly one
aligned message or the remaining bytes after every iteration.

``nlmsg_notify()`` owns multicast and report selection. Rust excludes the
report port from multicast only when both paths are active, balances the
additional socket-buffer reference, normalizes ``-ESRCH`` multicast failure,
and preserves the first delivery error.

Retained boundary
-----------------

``rust/kernel/netlink_message_state.rs`` defines the four direct production
entries. ``include/linux/netlink-message-state-rust.h`` publishes their
signatures and the retained helper ABI.

``net/netlink/message_state.c`` and ``net/netlink/af_netlink.c`` supply 18
narrow helpers for:

* Socket-buffer allocation, tail, put, pull, length, tailroom, free, and user
  reference operations.
* Input socket, netlink context, port ID, and message-header access.
* Capped-ACK state.
* Extended-ACK length and fill operations.
* Socket error publication.
* Unicast and multicast adapters.

The helpers do not select ACK capture, payload layout, allocation size,
rollback, receive validation, callback handling, request removal, or delivery
order.

Failure behavior
----------------

The package injects an ACK-entry failure and a partial-ACK failure after the
nested error record is initialized. Each failure publishes ``ENOBUFS``,
increments the failure counter once, and leaves no ACK queued. The partial-ACK
path releases the unpublished skb after nested record initialization.

Malformed and partial request streams return without invoking the callback.
Non-request and control messages remove one aligned message without delivery.
An ``-EINTR`` callback result suppresses ACK delivery and still removes the
message.

Validation gate
---------------

``CONFIG_NETLINK_MESSAGE_STATE_KUNIT_TEST`` registers the
``netlink-message-state`` suite.

The suite has six cases:

1. Direct header construction, alignment, field, and padding behavior.
2. Receive-stream validation, callback admission, malformed input,
   non-request and control messages, and ``-EINTR``.
3. Uncapped ACK payload, extended ACK attributes, capped ACK payload, and real
   Netlink socket delivery.
4. Notification unicast, transfer ownership, and no-report ownership.
5. ACK entry and partial-construction failure rollback, stage counters,
   bounds, and reset.
6. Four concurrent message-construction workers.

SMP1 runs five cases and skips the four-worker concurrency case. SMP4 runs all
six.

The validation matrix uses at least Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production configurations with
``LLVM=1 W=1``.

Native, KASAN Native, KCSAN, and PREEMPT_RT run the focused suite at SMP1 and
SMP4. This is 44 focused cases with four expected SMP1 concurrency skips.
KCSAN also runs two additional stability rounds.

All test configurations run the ``skb_lifecycle``,
``skb_fragment_lifecycle``, and ``socket_sendmsg_recvmsg`` adjacent suites at
SMP1 and SMP4. The seven configurations pass 412 executions across 206
distinct selected adjacent cases.

Native configurations define all four production entries in
``rust/kernel.o``. Native netlink objects define only the narrow helpers and
the existing ordinary export metadata. Fallback and C-only configurations
retain the complete C implementation. A GPL external-module probe links with
all four ordinary exports.

Risks
-----

The construction risk is an alignment, length, or tailroom error that exposes
an incomplete message. The ACK risk is a lost request payload, an incomplete
extended ACK, or an unpublished skb retained after failure. The receive risk
is a callback on an invalid message or removal of the wrong byte count. The
notification risk is an unbalanced skb reference or a multicast error that
replaces a more important report error.

The exit condition is one native definition for every selected entry, a
complete C fallback, balanced message ownership, and a clean focused,
adjacent, diagnostic, symbol, ABI, documentation, and Production boot matrix.
