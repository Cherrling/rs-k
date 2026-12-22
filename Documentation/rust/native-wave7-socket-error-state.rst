.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket error state
================================

Scope
-----

This package moves active socket error collection and clear, socket error
report publication, error-queue admission and accounting, error-queue
dequeue reconciliation, and error-message receive publication into Rust.
``CONFIG_RUST_SOCKET_ERROR_STATE`` depends on ``RUST`` and is enabled by
default. Disabling the option restores complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these five production entries:

* ``sock_error()``
* ``sk_error_report()``
* ``sock_queue_err_skb()``
* ``sock_dequeue_err_skb()``
* ``sock_recv_errqueue()``

The four exported entries keep their existing ordinary exports. Their export
declarations remain in ``net/core/sock.c`` and ``net/core/skbuff.c`` after the
complete fallback definitions. ``sock_error()`` was an unexported static
inline in ``include/net/sock.h``. It is now an unexported production call and
is declared rather than defined in that header.

Rust owns the active-error fast-path check and atomic clear order, callback
and trace publication, error-queue capacity admission, skb ownership and
accounting, queue and dequeue state reconciliation, report ordering, receive
truncation, copy-failure rollback, timestamp and extended-error publication,
control-message and flag publication, and destruction completion.

Error ownership overlap
-----------------------

The earlier ``socket_option_state`` package owns the combined ``SO_ERROR``
getsockopt result. Its Rust implementation reads the active error through the
existing socket-option value helper. That C helper now invokes the direct
Rust ``sock_error()`` entry. If the active error is zero, the Rust
socket-option implementation reads ``sk_err_soft`` and clears it when it is
nonzero.

This package owns only direct active-error collection and clear through
``sock_error()``. It never reads or clears ``sk_err_soft``.
The two packages therefore own separate decisions. ``socket_option_state``
owns the combined result fallback, and ``socket_error_state`` owns one direct
active-error transition.

The C fallback getsockopt path keeps the same composition. It calls the direct
``sock_error()`` entry and conditionally clears ``sk_err_soft`` in its case
branch.

Retained helpers
----------------

The package adds 26 helpers in ``net/core/sock.c`` and ``net/core/skbuff.c``
under the ``rust_helper_socket_error_`` prefix.
All 26 remain unexported.
The header ``include/linux/socket-error-state-rust.h`` declares the complete
boundary.

Ten helpers in ``net/core/sock.c`` retain socket error state and callback
operations:

* ``read_active()``, ``exchange_active()``, and ``set_active()`` retain active
  error observation and update primitives.
* ``read_family()`` retains family observation.
* ``report_callback()`` and ``trace_inet_report()`` retain callback and trace
  dispatch.
* ``rmem_alloc()``, ``rcvbuf()``, and ``rmem_add()`` retain receive-memory
  observation and accounting.
* ``is_dead()`` retains the socket-dead state observation.

Sixteen helpers in ``net/core/skbuff.c`` retain queue, ownership, timestamp,
copy, and destruction operations:

* ``queue_empty_lockless()``, ``queue_lock_irqsave()``,
  ``queue_unlock_irqrestore()``, ``queue_dequeue()``, and ``queue_peek()``
  retain error-queue lock and list operations.
* ``skb_orphan()``, ``skb_set_sk()``, ``skb_set_rmem_destructor()``,
  ``skb_mark_outgoing()``, ``skb_force_dst()``, and ``skb_free()`` retain
  ownership, destructor, marker, destination, and destruction primitives.
* ``skb_origin()`` and ``skb_errno()`` retain extended-error observation.
* ``skb_copy_msg()`` and ``skb_recv_timestamp()`` retain user-copy and
  timestamp publication.
* ``skb_copy_extended()`` retains extended-error metadata copying.

Rust owns every capacity decision, clear and reconciliation decision,
ownership transfer, accounting order, report order, rollback, truncation,
publication order, and completion.
C retains shared socket, skb, queue, and error layouts.
C also retains atomics, callbacks, tracing, queue locks and list operations,
ownership and destructor installation, destination forcing, metadata access,
user copying, timestamps, destruction, and diagnostics.
C does not forward any of the five selected entries to Rust.

Rust ownership
--------------

Active-error collection and report
----------------------------------

``sock_error()`` reads the active error before it takes the exchange
fast-path decision.
A zero value returns zero without an atomic update.
A nonzero value returns the stored value through an atomic exchange with
zero, then presents the negative errno.
The entry never changes ``sk_err_soft``.

``sk_error_report()`` invokes the socket report callback first.
Rust then reads the socket family.
An IPv4 or IPv6 family selects one inet error trace after the callback.
Other families return after the callback.

Error-queue admission and ownership
-----------------------------------

``sock_queue_err_skb()`` reads receive-memory use and the receive-buffer
limit before it inspects the skb size.
A sum at or above the limit returns ``-ENOMEM``.
The rejected skb keeps its original clear socket and destructor state.

For an accepted skb, Rust performs these operations in order:

* Orphan the skb.
* Assign the socket and the receive-memory destructor.
* Add the skb size to receive-memory use.
* Publish the outgoing marker.
* Force the destination reference.
* Insert the skb at the error-queue tail under the queue lock.

Rust then observes the dead-socket state.
An undead socket receives the error report after queue publication.
A dead socket receives no report.
The accepted skb transfers ownership to the socket.

Dequeue and adjacent-error reconciliation
-----------------------------------------

``sock_dequeue_err_skb()`` checks the queue without a lock.
An empty queue returns null.
Rust locks the queue and removes one skb.
Rust then peeks at the new queue head while the lock is held.
An IPv4 or IPv6 ICMP adjacent skb publishes its error number to the active
error before unlock.

Rust unlocks the queue before it reads the removed skb origin.
An ICMP removed skb clears the active error when the adjacent skb did not
select that error.
Rust reports the socket error when any adjacent skb remains.
It returns the removed skb to the caller.

Error-message receive and rollback
----------------------------------

``sock_recv_errqueue()`` first dequeues one error skb.
An empty queue returns ``-EAGAIN`` and leaves message flags unchanged.

Rust compares skb length with the supplied limit.
A larger skb selects ``MSG_TRUNC`` and reduces the requested copy length.
Rust then copies the datagram into the message iterator.
A copy failure frees the dequeued skb, returns the copy error, and preserves
the already selected truncation state.

For a successful copy, Rust publishes the socket receive timestamp.
Rust copies the extended error into a temporary object and invokes the
control-message publication callback.
Rust then selects ``MSG_ERRQUEUE``, frees the skb, and returns the copied
length.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all five selected entries.
The 26 helpers are absent from those C objects.
C-only has no Rust migration object.
All four ordinary export declarations remain in the C integration sources.
``sock_error()``, all 26 helpers, eight native test controls, and package
KUnit symbols remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds nine common KUnit cases in
``lib/tests/socket_error_state_kunit.c``.
They run with the Rust implementation and every complete C implementation:

* Active-error collection, clear, fast-path zero, and separate soft-error
  preservation.
* Callback publication by non-inet and inet families.
* Queue acceptance, ownership transfer, accounting, marker, destination,
  report order, and destruction.
* Queue capacity rejection, preserved ownership, and dead-socket behavior.
* Dequeue with IPv4 and IPv6 ICMP adjacency, active-error selection and clear,
  report order, and empty-queue behavior.
* Receive success with datagram, control-message, extended-error, flag, and
  accounting publication.
* Receive truncation and control-message publication.
* Receive copy failure with control-buffer preservation and skb destruction.
* Four coordinated workers that collect active errors and dequeue one skb.

The three native-only cases cover:

* Direct observation of all five entries through entry, progress, rollback,
  and completion stages.
* Entry and progress failure injection for all five entries, rollback to live
  state, and ten consumed failures.
* Retained active, report, queue, dequeue, receive, and report trace order for
  success, rejection, empty, and failure paths.

Failure injection covers entry and progress only.
The test constructor and per-entry, failure, order, and completion helpers use
``noinline_for_stack``.
This keeps each KASAN-expanded package test frame below the 2048-byte limit
without a package-specific compiler exemption.

Rust adds eight focused KUnit controls with the prefix
``rust_socket_error_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 26 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_error_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 12-case
suite at SMP1 and SMP4.
The eight starts select 96 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass
the nine common cases at SMP1 and SMP4.
The six starts select 54 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package, socket memory, socket
receive queue, socket lifecycle and operation suites, SKB suites, TCP, UDP,
and the KUnit full filter.
The final adjacent image number is 30.
The final SMP4 start displays 35 visible suites, reports pass totals for 24
suites, and contains 595 passing case instances.
Every case passes without a failure or skip.
The final run uses ``kunit.filter_glob=*`` with ``kunit.enable=1`` and
``kunit.autorun=1``.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final formatted-source image numbers are Native 3, fallback 17, C-only 16,
KASAN 18, KASAN Native 14, KCSAN 15, PREEMPT_RT 14, and Production 10.

The KASAN full-image build uses a documented 4096-byte compatibility threshold
for unrelated existing frames.
The initial 2048 threshold run retains the unrelated frame failures.
The package KUnit test frames use no package-specific compiler exemption.
KASAN and KASAN Native separately rebuild the package Rust and C objects and
present KUnit objects under the normal 2048-byte limit.
Every rebuilt package object matches its saved final-image object byte for
byte.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all five direct entries.
Their C ``net/core/sock.o`` and ``net/core/skbuff.o`` objects define none of
the entries and retain exactly 26 package helpers, ten in the first object and
16 in the second.
Fallback, non-direct KASAN, and C-only C objects retain all five complete
implementations and define no package helpers.
C-only has no Rust migration object.
The final object audit covers eight classes and 40 entry instances with no
failure.
The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/socket_error_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``vmlinux.symvers`` retains ordinary exports for the four exported
entries and contains no export for ``sock_error()``.
The Production ``Module.symvers`` generated by the final module build retains
the same four ordinary exports and no ``sock_error()`` export.
All 26 helpers and eight Rust controls receive no export.
Four external-module probes run against final Production.
The GPL and proprietary probes resolve all four ordinary symbols and build.
The helper probe references all 26 helpers.
Modpost reports ten unresolved symbols and suppresses 16 more before it
rejects the module.
The control probe explicitly enables the control declarations while it links
against the final Production symbol set.
It references the eight Rust controls.
Modpost reports eight unresolved symbols before it rejects the module.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 983, 298, 298, 915, 1684, 996, 996, and 243 instructions
across their five direct entries.
All 40 entry instances contain at least one instruction.
The combined disassembled total is 6413 instructions.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

Static validation evidence
--------------------------

Direct Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native focused and complete Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or checks
after the documented ignores for new-file paths and required multi-line call
opening lines.
The package gate passes every source, configuration, build, object, helper,
export, KUnit-isolation, documentation, startup, and symbol check.
Its only remaining failures are the intentional absence of the Stage I gate
document and Stage I package-order entry.
Seven negative records fail for wrong export class, wrong helper count,
wrong helper prefix, a Fallback Rust definition, missing Fallback C
definitions, a missing Native Rust definition, and malformed JSON.

The repository-wide ``make LLVM=1 rustfmtcheck`` retains the existing baseline
failures in unrelated Rust files.
This package changes no runtime Rust file named by that failure.
Direct Rustfmt and focused build validation cover the package source.

Risk
----

An active-error defect can skip the atomic exchange, clear a zero value,
consume a soft error, return the wrong sign, or clear another concurrent
error.

A report defect can call the callback twice, skip the callback, select the
inet trace for the wrong family, or publish the trace before the callback.

A queue defect can accept a full socket, take skb ownership on rejection,
account before ownership transfer, omit the destructor or outgoing marker,
force the destination too late, publish the queue before insertion, or report
a dead socket.

A dequeue defect can inspect the adjacent skb outside the lock, select the
wrong active error, clear an adjacent ICMP error, report an empty successor,
or return without unlocking.

A receive defect can truncate a zero-length queue state, publish a partial
message, corrupt control data on copy failure, leak the dequeued skb, publish
the timestamp or extended error before copy completion, or return before
destruction.

A helper or fallback defect can own a final decision in C, hide an entry body,
duplicate ownership, change an export class, expose a helper or test control,
or move a Rust policy into a retained primitive.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, helper, helper prefix, KUnit control, or export class
  changes.
* The socket-option active-error composition changes.
* A socket, skb, queue, error, memory-accounting, callback, trace, destructor,
  destination, timestamp, user-copy, or shared layout changes.
* Active-error collection, report selection, queue admission, ownership
  transfer, dequeue reconciliation, receive truncation, rollback, publication
  order, or destruction changes.
* A retained socket, queue, skb, callback, copy, timestamp, trace, or fallback
  primitive changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, atomic
state transition, queue admission, ownership transfer, callback, trace,
copy, timestamp, or fallback body without an opaque projection or unguarded
shared access.

This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, preserve the four ordinary
exports and the unexported ``sock_error()`` entry, and retain all 26 helpers
and eight controls unexported.

All five native classes retain exactly 26 helpers in C.
Fallback, non-direct KASAN, and C-only retain complete implementations.
The package passes the symbol, disassembly, ABI, focused, adjacent,
documentation, lint, startup, byte-comparison, negative-record, and package
gates.
