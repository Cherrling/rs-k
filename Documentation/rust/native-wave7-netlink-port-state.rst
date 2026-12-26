.. SPDX-License-Identifier: GPL-2.0

Wave 7 native netlink port state
================================

Scope
-----

This optional package moves netlink port membership, namespace lookup,
automatic port allocation, destination acquisition, and retirement from C
into native Rust. It owns the per-protocol hash-table state machine while C
retains the socket, rhashtable, listener, lock, RCU, callback, and broader
netlink lifecycle boundaries.

``CONFIG_RUST_NETLINK_PORT_STATE`` depends on ``RUST`` and ``NET`` and is
enabled by default. Disabling it restores complete C implementations. C-only
builds disable Rust and retain the same complete C implementations.

Rust directly defines these five production entries:

* ``netlink_lookup()`` for namespace-scoped protocol-table lookup.
* ``netlink_insert()`` for explicit port admission and publication.
* ``netlink_getsockbyportid()`` for checked destination acquisition.
* ``netlink_autobind()`` for automatic candidate selection and collision
  retry.
* ``netlink_remove()`` for hash removal and retirement accounting.

The five entries are internal kernel symbols today and remain unexported. C
callers resolve the direct Rust definitions when the package is enabled. No C
public wrapper tail-calls Rust and no new export metadata is added.

Ownership
---------

Rust owns protocol-table selection, RCU read-side scope, namespace and port ID
identity, bound and duplicate admission, socket-reference acquisition,
duplicate and overflow error translation, publication barriers, lookup hold
acquisition, connected-destination acceptance, automatic process-port
selection, collision probes, negative rover selection, retry, concurrent-bind
normalization, hash removal, listener and generic accounting order, and every
rollback and final reference release.

C retains the exact layouts of ``struct netlink_sock``, ``struct sock``,
``struct netlink_table``, ``struct rhashtable``, ``struct listeners``, socket
bind nodes, wait queues, and the rhashtable compare key. C also retains
``nl_table``, ``nl_table_lock``, listener masks, multicast membership,
protocol callbacks, generic-netlink destructing state, and module ownership.

C owns these retained boundaries:

* The rhashtable backend and ``netlink_hash()``, ``netlink_compare()``, and
  ``netlink_rhashtable_params`` callback ABI.
* ``netlink_table_grab()``, ``netlink_table_ungrab()``, table reader and writer
  waiter synchronization, socket locking, socket references, and RCU
  primitives.
* Listener-mask storage and refresh, multicast bind-node mutation, generic
  destructing atomics, randomness, rescheduling, memory barriers, and
  error-pointer construction.
* Socket creation, bind, connect, release, kernel socket registration, unicast
  and broadcast delivery, dump callbacks, group changes, and wait queues.
* Complete C fallback and C-only implementations.

No retained helper chooses a port ID candidate, selects insertion error
translation, accepts or rejects a lookup or connected destination, orders
publication or removal, or chooses rollback.

Call composition
----------------

``netlink_lookup()`` enters the RCU read side, performs a namespace and port
keyed lookup, acquires a socket reference before leaving RCU, and returns the
caller-owned reference or ``NULL``. Every early exit releases the RCU read
lock and any reference already acquired.

``netlink_insert()`` acquires the socket lock, admits an equal-portid rebind,
rejects a changed port ID on a bound socket, publishes the requested port ID,
holds a socket reference, inserts into the protocol rhashtable, translates
duplicate and backend-busy failures, establishes the visibility barrier, and
publishes ``bound`` before releasing the socket lock. Insertion failure
releases the added reference and socket lock.

``netlink_getsockbyportid()`` obtains a destination through the Rust lookup
entry, maps absence to ``-ECONNREFUSED``, checks the concurrently mutable
connected destination policy, and releases an unwanted reference before
returning an error. Success transfers one held destination reference.

``netlink_autobind()`` derives its first candidate from the current process,
probes namespace and protocol collisions under RCU, selects a randomized first
negative rover and deterministic subsequent negative rovers, retries insertion
conflicts, and normalizes a concurrent-bind ``-EBUSY`` result. It publishes a
port ID only through the Rust insertion state machine.

``netlink_remove()`` removes hash membership and consumes the held insertion
reference when that removal succeeds. It then takes table synchronization,
removes multicast bind membership and refreshes listeners when subscriptions
exist, increments generic-destructing accounting for generic-netlink sockets,
and releases table synchronization. Removal remains idempotent after a
successful hash unlink.

Retained helpers
----------------

The package adds exactly 29 unexported helpers with the
``rust_helper_netlink_port_`` prefix in ``net/netlink/af_netlink.c``. Their
shared header is ``include/linux/netlink-port-state-rust.h``.

The helpers expose protocol-table and socket field access, socket lock and
reference primitives, RCU read lock and unlock, rhashtable keyed lookup,
insertion, and removal, table writer grab and ungrab, multicast bind-node
removal and listener refresh, generic destructing count, current task,
randomness, rescheduling, memory barriers, error-pointer construction, and
KUnit-only state observation and failure controls.

All five direct build classes retain the 29 helpers in
``net/netlink/af_netlink.o``. Fallback, non-direct KASAN, and C-only retain
none. The helpers remain unexported.

Failure behavior
----------------

Rust exposes 16 failure gates across the five direct production entries and
their lookup, insertion, destination-acquisition, automatic-allocation, and
retirement state machines:

1. ``LookupEntry``.
2. ``InsertEntry``.
3. ``GetsockEntry``.
4. ``AutobindEntry``.
5. ``RemoveEntry``.
6. ``LookupRcu``.
7. ``LookupFound``.
8. ``LookupHeld``.
9. ``InsertLocked``.
10. ``InsertHeld``.
11. ``InsertHashed``.
12. ``RemoveHashed``.
13. ``AutobindProbe``.
14. ``AutobindInsert``.
15. ``GetsockFound``.
16. ``GetsockChecked``.

The Rust-only rollback case injects every gate and checks the returned error,
the reached stage, and the surviving state. Socket and lookup failures release
the required references and RCU scope. Insertion failures restore the
unbound, unhashed, caller-owned socket state before a successful retry.
Removal failures leave the socket lookupable and a later removal completes
both hash and listener retirement. Destination failures release the temporary
destination reference before a successful retry. Every stage is followed by a
successful operation that proves recovery.

KUnit isolation
---------------

``CONFIG_NETLINK_PORT_STATE_KUNIT_TEST`` registers the
``netlink_port_state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=netlink_port_state

The eight cases are:

1. Explicit insertion, equal-portid rebind, duplicate rejection, and removal.
2. Namespace-scoped lookup, held references, and absent port handling.
3. Connected-destination acceptance, mismatch rejection, and reference
   release.
4. Hash removal, held-reference consumption, subscriptions, listener refresh,
   and generic destructing count.
5. Automatic process-port binding, collision handling, and negative rover
   selection.
6. Four workers concurrently inserting, looking up, and removing isolated
   ports.
7. Direct-entry and KUnit control observation.
8. All 16 injected failures and bounded rollback recovery.

The six common behavior cases also run with the complete C implementation.
The Rust-only direct-entry and rollback cases exist only when the Rust package
is enabled. The focused object is ``lib/tests/netlink_port_state_kunit.o``.

The KUnit-only C harness creates live netlink sockets, observes socket and
listener state, exercises subscription removal and generic accounting, drives
the Rust bridge from the focused suite, and drains RCU with ``rcu_barrier()``.
The C bridge uses the ``netlink_port_state_test_`` prefix. Five Rust controls
use the ``rust_netlink_port_state_test_`` prefix. All bridge and control
symbols are unexported and exist only in KUnit-enabled configurations.

The four-worker case performs 16 isolated insertion, lookup, and removal
rounds per worker at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all five
entries. Their C objects define no package helper or Rust control. C-only has
no Rust migration object. Fallback and non-direct KASAN Rust objects define no
package entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies, keep the package
Rust definition absent, and use the same KUnit-only harness.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=netlink-message-state
   kunit.filter_glob=rcu_callback_lifecycle
   kunit.filter_glob=refcount
   kunit.filter_glob=socket_receive_queue_state

They cover neighboring netlink message handling, RCU callback ordering and
grace periods, atomic reference transitions, and socket receive ownership.

Export and external-module ABI
------------------------------

All five selected entries are unexported. The 29 helpers, five Rust controls,
16 KUnit-only C bridges, and five direct entries are absent from every formal
``vmlinux.symvers``. External-module probes cover Native, Fallback, and
Production and confirm that both GPL and proprietary modules are rejected for
every selected entry, helper, Rust control, and KUnit bridge.

The existing ``nl_table`` and ``nl_table_lock`` exports remain C-owned. Their
GPL-only class is preserved in Native, Fallback, and Production: GPL probes
resolve both symbols and proprietary probes receive GPL-incompatibility
rejection. No new ordinary, GPL-only, or namespace export is introduced.

Risk
----

An admission or insertion defect can publish an unbound or duplicate port,
leak or double-release a socket reference, expose the hash entry before its
publication state, retain socket locking, mistranslate a duplicate or backend
error, or race a namespace lookup reader.

A lookup or destination defect can hold the wrong protocol or namespace,
return a socket without a reference, retain RCU scope, release a reference too
early, or accept a connected destination that rejects its caller.

An automatic-binding defect can fail to probe collisions, bias or misorder the
negative rover, loop after exhaustion, misnormalize concurrent binding, or
publish a partially initialized socket. A removal defect can leak the held
hash reference, update listeners with the wrong membership, skip generic
destructing accounting, or release the table writer lock before all state is
complete.

A boundary or isolation defect can expose a private symbol, retain a C
tail-call adapter, move owned policy into C, omit a fallback body, or leave the
direct Rust and C paths inconsistent.

Exit condition: Remove a retained boundary row only when Rust can own its
layout projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all five entries; their C objects
retain exactly 29 helpers; Fallback, non-direct KASAN, and C-only retain all
five complete implementations; and the build, focused, fallback, adjacent,
failure, startup, strict-frame, disassembly, external-module, lint,
documentation, and package gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
pass eight cases at SMP4 and seven cases plus one expected skip at SMP1.
Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases at SMP4
and five cases plus one expected skip at SMP1. The 14 focused runs select 100
cases, pass 93, and skip the seven expected SMP1 concurrency cases.

The four adjacent suites pass 33 cases on SMP4. All 16 formal startup checks
reach only the expected missing-root panic. KASAN, KASAN Native, and KASAN-test
pass strict 2048-byte stack-frame builds for eight objects, and every rebuilt
object matches its default-frame object byte for byte.

The object audit confirms 40 production-entry instances with 4521
instructions, 145 helper instances with 4630 instructions, 20 isolated Rust
control instances with 262 instructions, 64 KUnit bridge instances with 1230
instructions, and four focused KUnit object instances with 20173
instructions. Every formal ``vmlinux.symvers`` contains no selected entry,
helper, Rust control, or KUnit bridge export.

Twenty-four external-module probes across Native, Fallback, and Production
reject both GPL and proprietary licenses for the five entries, 29 helpers,
five Rust controls, and 16 KUnit bridges. Six additional probes preserve the
existing GPL-only class of ``nl_table`` and ``nl_table_lock`` in all three
builds.

The helper and adapter audit confirms 29 declarations, 29 C definitions, and
29 Rust uses with no outside prefix, no exported helper, five direct Rust
entries, zero public C tail-call adapters, five C fallback bodies, and the
expected ``+291/-5`` C change (286 net lines). Scoped Rustfmt, Native and
Production Clippy, full Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
negative package gates pass.
