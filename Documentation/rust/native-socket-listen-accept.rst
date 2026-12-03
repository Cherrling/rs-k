.. SPDX-License-Identifier: GPL-2.0

Native socket listen and accept state
=====================================

Introduction
------------

``CONFIG_RUST_SOCKET_LISTEN_ACCEPT`` selects native Rust for generic listen
and kernel accept dispatch, IPv4 listener publication, request and accept
queue transfer, TCP SYN admission, and listener teardown.

Rust directly defines ``__sys_listen_socket()``, ``kernel_listen()``,
``kernel_accept()``, ``__inet_listen_sk()``, ``inet_listen()``,
``inet_csk_listen_start()``, ``inet_csk_accept()``, ``__inet_accept()``,
``inet_accept()``, ``inet_csk_reqsk_queue_add()``,
``inet_csk_listen_stop()``, ``tcp_conn_request_admission()``, and
``tcp_get_syncookie_mss()``.

The native build excludes the corresponding C production implementations.
C fallback and C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Generic listen backlog clamping, LSM ordering, and protocol dispatch.

* Kernel-space listen callback selection.

* Kernel-space accept child creation, failure cleanup, callback dispatch, and
  socket-operation publication.

* IPv4 listener lock scope, socket-state and socket-type validation, backlog
  update, TFO setup, listener start, and BPF notification ordering.

* Port reservation, source-port publication, destination reset, listener hash
  publication, and close-state rollback.

* Accept wait, request dequeue, empty-queue result, TFO ownership transfer,
  listener unlock, request release, and child lock initialization.

* IPv4 accept protocol callback selection, child lock scope, memcg and RPS
  ordering, child-state validation, socket graft, and publication rollback.

* Accept-queue insertion, non-listener child cleanup, backlog accounting, and
  queue-lock release.

* Listener close queue drain, child ownership, reuseport migration, request
  clone rollback, TFO reset queue cleanup, and reschedule order.

* SYN queue admission, syncookie policy, accept-queue overflow accounting, and
  syncookie MSS selection.

C retains these primitives:

* Socket, sock, request-sock, and request-queue layouts.

* Socket allocation and release, request allocation, request references, and
  child socket destruction.

* Socket, accept-queue, TFO, child, and bottom-half lock primitives.

* Wait primitives and receive-timeout policy.

* LSM and BPF hooks.

* Protocol callbacks, socket graft, memcg and RPS accounting, reuseport
  migration, hash and port helpers, routing, RCU, and network statistics.

* The complete fallback implementations.

Rust uses C layout helpers for fields whose offsets can change with lock
configuration. This requirement covers the ``sock`` acknowledgment backlog,
request child and TFO fields, request-operation names, and TCP request-operation
clamp values. Rust does not reproduce those structure layouts.

The helper ABI is in ``include/linux/socket-listen-accept-rust.h``.

Generic listen and accept
-------------------------

``__sys_listen_socket()`` clamps the requested backlog to ``somaxconn``,
runs the listen security hook, and calls the socket operation only after the
security hook succeeds.

``kernel_listen()`` calls the socket listen operation directly. Kernel-space
listen skips the LSM hook.

``kernel_accept()`` reads the listener identity and creates an uninitialized
kernel child with ``sock_create_lite()``. A create failure leaves the output
child null. A callback failure releases the child and clears the output
pointer. A successful callback publishes the listener socket-operation table
and acquires one module reference.

IPv4 listen sequence
--------------------

``inet_listen()`` acquires the socket lock and owns its release.
``__inet_listen_sk()`` then preserves this state machine:

1. Accept ``TCP_CLOSE`` or ``TCP_LISTEN``.
2. Publish the requested maximum accept backlog.
3. Return after the backlog update for an existing listener.
4. Configure TFO when the namespace policy requires it and no TFO queue is
   present.
5. Start listener publication.
6. Run the TCP listen BPF callback after successful publication.

``inet_csk_listen_start()`` preserves this sequence:

1. Reject a selected ULP without a clone operation.
2. Allocate or reset the accept queue.
3. Clear the acknowledgment backlog.
4. Initialize delayed-ACK state.
5. Publish ``TCP_LISTEN`` before port validation.
6. Reserve the requested local port.
7. Publish the source port and reset the destination cache.
8. Insert the listener into the protocol hash.
9. Return to ``TCP_CLOSE`` after a port or hash failure.

IPv4 accept sequence
--------------------

``inet_csk_accept()`` acquires the listener lock and owns its release. An
empty accept queue waits only when the receive timeout permits it. The accept
result records ``EAGAIN`` for a nonblocking or expired wait and ``EINVAL`` for
a non-listener.

After dequeue, Rust records whether the queue became empty and reads the child
from the request. For a TCP TFO request, Rust takes the TFO lock and transfers
the child only while the request still identifies the listener. Rust releases
the listener lock before request release and child lock initialization.

``inet_accept()`` calls the protocol accept callback. If the callback succeeds,
Rust locks the child and publishes it in this order:

1. Optional memcg allocation and socket charge.
2. RPS flow recording.
3. Accepted child-state validation.
4. Zero-copy socket flag copy.
5. Socket graft.
6. ``SS_CONNECTED`` publication.

Rust unlocks the child after publication. A failed publication releases the
child reference before returning the error.

Accept-queue insertion and close
--------------------------------

``inet_csk_reqsk_queue_add()`` holds the accept-queue lock across the listener
state check and queue append. A non-listener request runs the original child
forget path before the lock releases and returns no child.

A successful append links the request, publishes the child, and increments the
listener backlog.

``inet_csk_listen_stop()`` drains the accept queue under the original child
and bottom-half lock contract. Each child has a temporary hold. A reuseport
migration clones the request and inserts it into the replacement listener.

If migration fails, Rust runs child forget on the old listener. If queue
insertion fails, the queue-add operation owns the child cleanup. Every drained
request releases one reference. The close path then releases all detached TFO
reset requests and preserves the empty-backlog assertion.

SYN admission and syncookies
----------------------------

``tcp_conn_request_admission()`` skips queue limits and syncookie selection
when a TIME-WAIT conversion supplied an initial sequence number. Otherwise it
checks the syncookie policy and full request queue.

The function selects a cookie when the policy is "always" or the request queue
is full. A failed SYN-flood acceptance drops the request. A full accept queue
increments the listen-overflow statistic and drops the request.

``tcp_get_syncookie_mss()`` repeats the policy and flood checks, rejects a full
accept queue, parses the advertised MSS, and falls back to the address-family
request clamp when no MSS option is usable.

Focused KUnit
-------------

``CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST`` enables
``lib/tests/test_socket_listen_accept.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute eight cases:

* Generic, kernel, and IPv4 listen backlog changes.
* TCP listen publication, request establishment, accept dequeue, and child
  publication.
* Nonblocking empty-queue cleanup.
* TFO listener queue setup.
* Listener close with queued children.
* Accept-queue full admission.
* Failure injection at all 44 decision, callback, lock, and cleanup stages.
* Four work items that each complete three concurrent listen and accept cycles.

Fallback and C-only configurations execute the six behavior cases that do not
require native failure injection. Native uses synthetic TCP SYN and ACK
packets on the loopback device and looks up the request in the established hash
table. C-only constructs an established request and child explicitly because
it has no adjacent Rust TCP receive path.

Validation
----------

============================  ========  ========  ========
Configuration                 SMP1      SMP4      Total
============================  ========  ========  ========
Native                         8         8        16
KASAN Native                   8         8        16
PREEMPT_RT with lockdep        8         8        16
C fallback                     6         6        12
C-only                         6         6        12
============================  ========  ========  ========

All 72 focused cases passed. None failed or skipped.

Native, fallback, C-only, and PREEMPT_RT with lockdep production boots used
``kunit.enable=0``. Every SMP1 and SMP4 image reached the expected
missing-root-filesystem panic without an unexpected warning, BUG, Oops, KASAN
report, or lockdep report.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all 13 selected production entries. Native
``net/socket.o``, ``net/ipv4/af_inet.o``,
``net/ipv4/inet_connection_sock.o``, and ``net/ipv4/tcp_input.o`` contain
undefined references and export metadata for the selected entries, but no
duplicate production definitions.

Fallback and C-only objects define the public entries in C. C-only retains the
original SYN admission logic inside ``tcp_conn_request()`` and does not define
the native Rust admission entry.

The existing ordinary exports retain ``EXPORT_SYMBOL``:

* ``kernel_listen()``
* ``kernel_accept()``
* ``inet_listen()``
* ``inet_accept()``

The existing GPL export retains ``EXPORT_SYMBOL_GPL``:

* ``__inet_accept()``

No Rust helper, internal entry, or Rust test symbol appears in
``vmlinux.symvers``.

Disassembly shows that Rust contains the listen validation, listener
publication and rollback, accept wait and dequeue, TFO transfer, child
publication, queue admission, listener close, syncookie, and MSS state
transitions. The C objects contain no public tail-call adapter.

Failure handling
----------------

A generic listen security failure suppresses the protocol listen callback.

A failed listener port or hash operation returns the socket to ``TCP_CLOSE``.
An existing listener keeps its published backlog after a backlog-only update.

An accept child creation or callback failure releases the temporary child and
clears the caller output. A dequeue failure after request removal forgets the
child and releases the request. A child publication failure releases the child
without grafting it into the result socket.

An accept-queue insertion failure forgets the child before returning no child.
Listener close migrates a child when reuseport permits it. Otherwise it
forgets the child and releases the request.

Risk and reopening conditions
-----------------------------

This boundary changes listener identity, accept ownership, child liveness, and
SYN queue admission. A wrong backlog update can admit too many children. A
wrong rollback can leave a failed socket visible as a listener. A wrong queue
decision can leak a child, double-release a request, or publish an unconnected
child. A wrong admission decision can change SYN flood resistance or accept
queue accounting.

Reopen this boundary if socket state, backlog, request queue, TFO, reuseport,
LSM or BPF ordering, syncookie policy, protocol callback ownership, socket
grafting, lock scope, child destruction, or network namespace limits change.
