.. SPDX-License-Identifier: GPL-2.0

Native socket bind and connect
==============================

Introduction
------------

``CONFIG_RUST_SOCKET_BIND_CONNECT`` selects native Rust for generic socket
bind and connect dispatch, IPv4 local-identity validation, UDP peer
selection, and TCP stream connection state.

Rust directly defines ``__sys_bind_socket()``, ``connect_socket()``,
``kernel_bind()``, ``kernel_connect()``, ``inet_bind_sk()``, ``inet_bind()``,
``__inet_bind()``, ``inet_dgram_connect()``, ``__inet_stream_connect()``,
and ``inet_stream_connect()``.

The native build excludes the corresponding C production implementations.
C fallback and C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Generic bind and connect security-hook and protocol-callback ordering.

* Kernel-space address copy extent and callback dispatch.

* IPv4 protocol bind callback selection.

* IPv4 address-family and socket-state validation.

* Local-address route class, reachability, and nonlocal-address policy.

* Privileged-port capability checks.

* Socket lock acquisition and release.

* Candidate local-address publication and rollback.

* Port reservation, BPF post-bind ordering, and reservation rollback.

* Final bind publication and user-lock state.

* UDP disconnect, pre-connect, auto-bind, and connect ordering.

* TCP stream disconnect, connect, wait, signal, and close-state recovery.

* TCP error selection, disconnect accounting, and final socket state.

C retains these primitives:

* Socket, sock, protocol, address, and waitqueue layouts.

* User-copy, descriptor, inode, file, and namespace primitives.

* LSM and BPF hooks.

* Address-type, route, capability, and protocol callback helpers.

* Socket locks, wait primitives, signal diagnostics, and network statistics.

* The complete fallback implementations.

The helper ABI is in ``include/linux/socket-bind-connect.h``.

Generic dispatch
----------------

``__sys_bind_socket()`` runs the bind security hook before the protocol bind
callback. A security failure suppresses the callback.

``connect_socket()`` runs the connect security hook before the protocol
connect callback. A security failure suppresses the callback.

``kernel_bind()`` and ``kernel_connect()`` copy the caller-supplied address
extent into fixed-size kernel storage. They then call the selected protocol
operation directly. The kernel-space entry points do not run LSM hooks.

IPv4 bind sequence
------------------

``inet_bind()`` selects its socket's IPv4 sock. ``inet_bind_sk()`` then
preserves this sequence:

1. Read the current protocol table once.
2. Dispatch to a protocol-specific bind callback when present.
3. Validate the minimum IPv4 address length.
4. Run the pre-bind BPF hook and accept its revised length and flags.
5. Call ``__inet_bind()`` with the accepted parameters.

``__inet_bind()`` preserves this sequence:

1. Accept ``AF_INET`` or an all-zero ``AF_UNSPEC`` address.
2. Resolve the address route class.
3. Reject an invalid local address or a prohibited nonlocal address.
4. Reject a privileged port without the required capability.
5. Acquire the socket lock when the bind flags require it.
6. Require closed TCP state and an unassigned port.
7. Publish the candidate local address and device-use decision.
8. Reserve the requested port when the address-no-port policy requires it.
9. Run the post-bind BPF hook for ordinary binds.
10. Commit user-lock state, source port, route reset, and address reset.
11. Release the socket lock on every locked return path.

A port-reservation or post-bind-hook failure clears the candidate address and
returns the reserved port. A failure before reservation clears only the
candidate address. A successful publication does not roll back.

UDP connect sequence
--------------------

``inet_dgram_connect()`` reads the socket family prefix and protocol table
before changing peer state.

An ``AF_UNSPEC`` request calls the protocol disconnect callback directly.
Other addresses run the BPF pre-connect callback when enabled. A socket without
a local port is auto-bound before the final protocol connect callback.

The successful datagram path does not change ``socket.state``. This preserves
the original C behavior.

TCP connect sequence
--------------------

``inet_stream_connect()`` acquires the socket lock and owns its release.
``__inet_stream_connect()`` then preserves this state machine:

1. Process an explicit ``AF_UNSPEC`` disconnect before an existing connect.
2. Increment disconnect accounting and select the disconnect result state.
3. Return ``EISCONN`` for a connected socket.
4. Return ``EINPROGRESS`` or ``EALREADY`` for an existing connection attempt.
5. Require ``TCP_CLOSE`` before starting a new connect.
6. Run the protocol pre-connect callback when enabled.
7. Call the protocol connect callback.
8. Publish ``SS_CONNECTING`` only after a nonnegative callback result.
9. Preserve an immediate successful deferred connect.
10. Wait only while the TCP state requires a connection wait.
11. Return remaining time, signal, disconnect, or close-state results.
12. Publish ``SS_CONNECTED`` after successful completion.

A closed TCP state at completion selects the socket error or
``ECONNABORTED`` and runs disconnect recovery. A failed recovery publishes
``SS_DISCONNECTING``. A successful recovery publishes ``SS_UNCONNECTED``.

Focused KUnit
-------------

``CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST`` enables
``lib/tests/test_socket_bind_connect.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute seven cases:

* Generic bind and connect dispatch.
* Address-family, address-length, state, and duplicate-bind validation.
* UDP automatic local binding, connect, and ``AF_UNSPEC`` disconnect.
* TCP stream connect start, wait, wake, and completion.
* TCP close-state recovery and disconnect accounting.
* Failure injection at all 39 decision and callback-failure stages.
* Four work items that each complete four concurrent UDP bind and connect
  cycles.

Fallback and C-only configurations execute the six behavior cases that do not
require native failure injection.

An earlier test harness used one-shot kthreads. Native and fallback KASAN SMP4
runs reproduced a delayed task refcount underflow in both configurations. The
final harness uses the system workqueue. This preserves SMP concurrency while
isolating the package from the pre-existing task-release issue.

Validation
----------

============================  ========  ========  ========
Configuration                 SMP1      SMP4      Total
============================  ========  ========  ========
Native                         7         7        14
KASAN Native                   7         7        14
PREEMPT_RT with lockdep        7         7        14
C fallback                     6         6        12
C-only                         6         6        12
============================  ========  ========  ========

All 66 focused cases passed. None failed or skipped.

Native, fallback, and C-only production boots used ``kunit.enable=0``. Every
SMP1 and SMP4 image reached the expected missing-root-filesystem panic without
an unexpected warning, BUG, Oops, KASAN report, or lockdep report.

Symbol ownership
----------------

Native ``rust/kernel.o`` defines all ten selected production entries. Native
``net/socket.o`` and ``net/ipv4/af_inet.o`` contain undefined references and
ordinary export metadata for the selected entries, but no duplicate production
definitions.

Fallback and C-only objects define the complete entries in C.

The six existing ordinary exports retain ``EXPORT_SYMBOL``:

* ``kernel_bind()``
* ``kernel_connect()``
* ``inet_bind()``
* ``inet_dgram_connect()``
* ``__inet_stream_connect()``
* ``inet_stream_connect()``

No Rust helper, internal entry, or Rust test symbol appears in
``vmlinux.symvers``.

Disassembly shows that Rust contains the bind address validation, port
reservation, rollback, wait, signal, disconnect, and final state transitions.
The C objects contain no public tail-call adapter.

Failure handling
----------------

A security-hook failure suppresses the protocol bind or connect callback.
A bind pre-hook failure returns before address publication.

A failed port reservation leaves no published local address. A failed
post-bind hook releases the port and clears the candidate address. A failure
after publication releases the socket lock without undoing the committed bind.

TCP failures before connect preserve the previous socket state. Failures after
connect retain ``SS_CONNECTING`` when waiting remains valid. A closed TCP state
runs disconnect recovery before publication.

Risk and reopening conditions
-----------------------------

This boundary changes persistent socket identity and TCP connection state.
A wrong address check can publish an unreachable or unauthorized local
identity. A wrong rollback can release another bind's port. A wrong wait or
disconnect decision can report a successful connection for an aborted stream.

Reopen this boundary if address-family policy, local-address validation,
privileged-port checks, BPF pre-bind or post-bind policy, port reservation,
TCP state transitions, wait semantics, disconnect accounting, LSM hooks,
protocol callbacks, or socket locking changes.
