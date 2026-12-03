.. SPDX-License-Identifier: GPL-2.0

Native socket send and receive message state
============================================

Introduction
------------

``CONFIG_RUST_SOCKET_SENDMSG_RECVMSG`` selects native Rust for generic socket
send and receive dispatch, kernel message helpers, user message system calls,
and batched message system calls.

Rust directly defines ``sock_sendmsg_nosec()``, ``__sock_sendmsg()``,
``sock_sendmsg()``, ``kernel_sendmsg()``, ``sock_recvmsg_nosec()``,
``sock_recvmsg()``, ``kernel_recvmsg()``, ``__sys_sendto()``,
``__sys_recvfrom()``, ``__sys_sendmsg_sock()``, ``__sys_sendmsg()``,
``__sys_sendmmsg()``, ``__sys_recvmsg_sock()``, ``__sys_recvmsg()``, and
``__sys_recvmmsg()``.

The native build excludes the corresponding C production implementations.
C fallback and C-only configurations retain the complete C implementations.

Ownership boundary
------------------

Rust owns these decisions:

* Generic send and receive callback order, including the nosec fast path.

* Kernel message iterator setup and kernel callback dispatch.

* Descriptor reference lifetime, socket validation, and nonblocking flag
  propagation.

* Sendto buffer import and destination address selection.

* Recvfrom buffer import, sender address publication, and result ordering.

* User message header import, compat routing, iovec cleanup, and system-call
  result publication.

* Ancillary-data stack storage, allocation, compat conversion, publication,
  and cleanup.

* Sendmmsg batch clamping, ``MSG_BATCH`` lifetime, destination reuse, last
  entry handling, and partial results.

* Recvmsg state setup, receive callback selection, control length publication,
  and result cleanup.

* Recvmmsg timeout subtraction, partial results, deferred errors,
  ``MSG_WAITFORONE``, out-of-band stopping, and reschedule order.

* All native failure-injection stages and their rollback decisions.

C retains these primitives:

* Socket, sock, file, message, iovec, control-message, ancillary-buffer,
  socket-address, and time layouts.

* Descriptor lookup and release.

* User copies and iovec import and release.

* Protocol send and receive callbacks.

* LSM hooks, socket error state, tracing helpers, and protocol dispatch
  selection.

* Ancillary-data allocation.

* Scheduling and time primitives.

* Compatibility header conversion primitives.

* The complete fallback implementations.

The helper ABI is in ``include/linux/socket-sendmsg-recvmsg-rust.h``.

Generic send and receive
------------------------

``sock_sendmsg()`` runs the send security hook and then dispatches the
protocol callback. A security failure suppresses the callback.

``sock_sendmsg_nosec()`` skips the security hook and dispatches directly. A
protocol result of ``-EIOCBQUEUED`` is invalid for this path and preserves the
original kernel contract.

``kernel_sendmsg()`` initializes a kernel vector as the source iterator and
enters ``sock_sendmsg()``. ``kernel_recvmsg()`` initializes a kernel vector as
the destination iterator and enters ``sock_recvmsg()``.

The receive path has the same order. ``sock_recvmsg()`` runs the receive
security hook and then calls the protocol callback through
``sock_recvmsg_nosec()``.

Sendto and recvfrom
-------------------

``__sys_sendto()`` creates a zeroed message, imports the user source buffer,
acquires the descriptor, validates the socket, applies ``MSG_DONTWAIT`` for a
nonblocking file, and dispatches through ``__sock_sendmsg()``.

``__sys_recvfrom()`` creates a zeroed message, imports the user destination
buffer, acquires the descriptor, validates the socket, applies nonblocking
state, and dispatches through ``sock_recvmsg()``.

On receive success, Rust copies the sender address from local storage into the
user address and length outputs. An address publication failure returns
``-EFAULT``. A null address skips address publication.

Ancillary data
--------------

``SendControl`` owns the ancillary-data staging state for one send. Small
control extents use its aligned stack buffer. Large extents use temporary
socket memory accounting.

The compat path uses the C control-message conversion helper. The helper can
retain the stack buffer or publish a new allocation. Rust selects the matching
cleanup owner from the published pointer.

The normal path copies the user control extent into the selected storage and
publishes kernel control storage in the message before protocol dispatch.
``Drop`` releases socket memory for allocations after success and failure.

The receive path records the original control pointer and publishes the
populated control length after the protocol callback. The length calculation
covers both normal and compat message headers.

Sendmsg and sendmmsg
--------------------

``__sys_sendmsg()`` validates compat policy, resolves the descriptor, imports
the user message, and enters the shared send state machine.

The send state machine validates the control length, merges permitted message
flags, selects ancillary-data storage, and removes internal send flags. It
then applies nonblocking state and records the destination address after a
successful send.

``sendmmsg`` caches the complete destination address from its first successful
entry. A later matching address can skip the LSM decision and enter the nosec
protocol path. A different address runs the normal security path.

``__sys_sendmmsg()`` clamps the batch length to ``UIO_MAXIOV``. The batch sets
``MSG_BATCH`` for every entry except the last entry. Each successful entry
publishes its length. A failure returns the number of completed entries and
does not publish the failed entry.

The destination cache is reset for each system call. The cache stores the full
address storage, not just the current user pointer.

Recvmsg and recvmmsg
--------------------

``__sys_recvmsg()`` validates compat policy, resolves the descriptor, imports
the user message, and enters the shared receive state machine.

The receive state machine publishes message flags and address state before
dispatch. Only the first batch entry runs the LSM hook. Later entries use the
nosec path.

After dispatch, Rust publishes the sender address, message flags, and control
length. A protocol error returns before any successful result publication.

``__sys_recvmmsg()`` copies the requested timeout and enters the batch state
machine. Each successful entry publishes its length and reduces the remaining
timeout.

``MSG_WAITFORONE`` clears the wait only after the first datagram and adds
``MSG_DONTWAIT`` for later entries. An out-of-band result stops the batch.

The batch returns completed entries after a later error. ``-EAGAIN`` does not
publish a deferred socket error. Other partial errors are stored in the socket
error state after the successful entries are recorded.

Stress and failure paths
------------------------

The native implementation counts 80 ordered stages. Focused KUnit can inject a
failure at each stage.

The compatibility path preserves separate 32-bit message routing. It writes
the 32-bit ``msg_namelen`` field when address publication runs under
``TS_COMPAT``.

The focused concurrency test runs four independent socket directions. The
test covers send and receive helpers, user send and receive entries,
ancillary data, batches, timeouts, compat messages, and all failure stages.

Focused KUnit
-------------

``CONFIG_SOCKET_SENDMSG_RECVMSG_KUNIT_TEST`` enables
``lib/tests/test_socket_sendmsg_recvmsg.c``.

Native, KASAN, and PREEMPT_RT lockdep runs execute eight cases:

* Kernel send and receive helpers.

* User sendto and recvfrom.

* Large ancillary data and sendmsg and recvmsg.

* Sendmmsg and recvmmsg partial results.

* Recvmmsg timeout and ``MSG_WAITFORONE``.

* Compat message headers under x86-64.

* Four concurrent work items.

* All 80 failure stages.

Fallback and C-only runs execute seven behavior cases. They omit only the
native failure-injection case.

The tests use an ``AF_UNIX`` pair. This choice exercises the generic message
state machine without depending on loopback packet scheduling.

Native, KASAN, and PREEMPT_RT lockdep passed SMP1 and SMP4. Fallback and C-only
passed SMP1 and SMP4. Each production configuration reached the expected
missing-root-filesystem panic without a new bug, warning, KASAN report, lockdep
report, or RCU stall.

Symbol ownership
----------------

The existing ordinary exports retain ``EXPORT_SYMBOL``:

* ``sock_sendmsg()``
* ``kernel_sendmsg()``
* ``sock_recvmsg()``
* ``kernel_recvmsg()``

Internal dispatch functions, compat entries, and Rust test helpers do not
appear in ``vmlinux.symvers``. Disassembly shows that the C object contains no
public tail-call adapter for the native state machines.

Risk and reopening conditions
-----------------------------

This boundary changes message ownership, ancillary-data lifetime, address
publication, batch result order, and deferred errors. A wrong control-storage
decision can corrupt the stack or leak socket memory. A wrong callback order
can bypass or repeat an LSM decision. A wrong batch decision can publish a
failed length, reuse a stale address, or lose a deferred error.

Reopen this boundary if message, iovec, ancillary-data, descriptor, socket, or
batch layouts change. Also reopen it for changes to LSM ordering, protocol
callback contracts, user-copy helpers, socket memory accounting, compat
conversion, timeouts, scheduling, socket errors, or batch semantics.
