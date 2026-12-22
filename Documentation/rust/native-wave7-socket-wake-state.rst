.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket wake state
===============================

Scope
-----

This package moves default socket wake callbacks, writeability admission,
asynchronous notification selection, SIGURG dispatch, waitqueue wake selection,
RCU ordering, and callback completion into Rust.
``CONFIG_RUST_SOCKET_WAKE_STATE`` depends on ``RUST`` and is enabled by
default. Disabling the option restores complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these seven production entries:

* ``sock_def_wakeup()``
* ``sock_def_error_report()``
* ``sock_def_readable()``
* ``sock_def_write_space()``
* ``sock_def_write_space_wfree()``
* ``sk_send_sigurg()``
* ``sock_wake_async()``

``sk_send_sigurg()`` and ``sock_wake_async()`` keep their ordinary exports.
The other five entries remain unexported. Their export declarations stay in
``net/core/sock.c`` after the complete fallback definitions. The five former
static entries are now unexported global production calls with declarations
in ``include/linux/socket-wake-state-rust.h``.

Rust owns RCU scope, socket-wait observation, sleeper and active-wait tests,
waitqueue selection, writeability admission, memory-barrier placement,
asynchronous flag transitions, SIGIO and SIGURG selection, signal dispatch
completion, and callback completion.

Call composition
----------------

Production socket callbacks call the seven direct entries. The fallback and
C-only paths call the same complete C implementations.
``sock_def_error_report()``, ``sock_def_readable()``,
``sock_def_write_space()``, ``sock_def_write_space_wfree()``, and
``sk_send_sigurg()`` call the direct Rust ``sock_wake_async()`` entry when the
asynchronous-notification flag and state conditions require it. No C wrapper
forwards one entry to another.

``sock_def_write_space_wfree()`` runs under an RCU read section owned by its
caller. Rust preserves that contract, checks the supplied write-memory totals,
places the barrier after the caller's atomic publication, observes the
active waitqueue, and completes asynchronous notification.

Retained helpers
----------------

The package adds 19 unexported helpers in ``net/core/sock.c`` under the
``rust_helper_socket_wake_`` prefix. No package helper remains in
``net/socket.c``. The header ``include/linux/socket-wake-state-rust.h``
declares the complete boundary.

Three helpers retain RCU and socket-wait layout access:

* ``rcu_read_lock()`` and ``rcu_read_unlock()`` retain read-side entry and
  exit.
* ``read_wq()`` retains protected access to ``sk->sk_wq``.

Eight helpers retain waitqueue observation, wake, writeability, and barrier
primitives:

* ``has_sleeper()``, ``wq_active()``, and the RCU helper above retain
  sleeper and active-wait tests.
* ``all()``, ``poll()``, and ``sync_poll()`` retain waitqueue wake operations.
* ``writeable()`` and ``writeable_wmem()`` retain socket writeability
  predicates.
* ``after_atomic()`` retains the memory barrier after atomic publication.

Five helpers retain trace and asynchronous-flag operations:

* ``trace_data_ready()`` retains the socket data-ready tracepoint.
* ``async_enabled()`` and ``has_fasync()`` retain socket and waitqueue async
  state observation.
* ``waitdata_bit()`` and ``test_clear_nospace()`` retain waitqueue flag
  observation and atomic clear.

Three helpers retain file and signal dispatch:

* ``socket_file()`` and ``send_sigurg()`` retain socket-file observation and
  SIGURG delivery.
* ``kill_fasync()`` retains SIGIO and SIGURG asynchronous signal dispatch.

Rust owns every admission, sleeper test, wake choice, async flag branch,
signal choice, RCU interval, barrier location, and completion order.
C retains socket, socket-wait, waitqueue, file, signal, and asynchronous
notification layouts.
C also retains RCU, waitqueue, barrier, writeability, trace, socket flag,
signal, and asynchronous-dispatch primitives.

Rust ownership
--------------

Default callbacks
-----------------

``sock_def_wakeup()`` enters RCU, reads the socket wait object, wakes all
interruptible waiters only when the waitqueue has sleepers, exits RCU, and
completes.

``sock_def_error_report()`` enters RCU, wakes error poll waiters through the
non-synchronous poll primitive when a sleeper exists, dispatches
``SOCK_WAKE_IO`` with ``POLLERR`` when asynchronous notification is enabled,
exits RCU, and completes.

``sock_def_readable()`` emits the retained data-ready trace first.
It then enters RCU, wakes readable waiters through the synchronous poll
primitive with the read mask when a sleeper exists, and dispatches
``SOCK_WAKE_WAITD`` with ``POLLIN`` when asynchronous notification is enabled.
Rust exits RCU before it completes.

Write space and completion
--------------------------

``sock_def_write_space()`` enters RCU and admits the callback only when the
socket is writeable.
On admission, Rust reads the wait object, wakes write poll waiters
synchronously when a sleeper exists, dispatches ``SOCK_WAKE_SPACE`` with
``POLLOUT`` when asynchronous notification is enabled, and exits RCU.

``sock_def_write_space_wfree()`` does not enter a new RCU section.
Rust first applies the write-memory writeability predicate to the supplied
``wmem_alloc`` value.
If it admits the callback, Rust performs the post-atomic barrier before it
reads the wait object.
An active waitqueue receives a synchronous write-poll wake.
Rust then dispatches ``SOCK_WAKE_SPACE`` with ``POLLOUT`` when asynchronous
notification is enabled.

SIGURG and asynchronous notification
------------------------------------

``sk_send_sigurg()`` reads the socket file and returns when no file exists.
It calls the retained SIGURG dispatcher and returns when delivery fails.
After successful delivery, an asynchronous-notification socket enters RCU,
reads the wait object, and calls the direct Rust ``sock_wake_async()`` entry
with ``SOCK_WAKE_URG`` and ``POLLPRI``.
No asynchronous wake runs when the socket lacks the async flag.

``sock_wake_async()`` returns ``-1`` when the wait object is absent or has no
asynchronous list.
For ``SOCK_WAKE_WAITD``, Rust dispatches SIGIO only when the waitdata flag is
clear.
For ``SOCK_WAKE_SPACE``, Rust atomically clears the no-space flag and
dispatches SIGIO only when that flag was set.
``SOCK_WAKE_IO`` dispatches SIGIO directly.
``SOCK_WAKE_URG`` dispatches SIGURG directly.
Unknown modes complete without dispatch.
A present asynchronous list returns zero after completion.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all seven selected entries.
The 19 helpers are absent from those C objects.
C-only has no Rust migration object.
The two ordinary export declarations remain in C integration metadata.
All five unexported entries, all 19 helpers, eight native test controls, and
package KUnit symbols remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds six common KUnit cases in
``lib/tests/socket_wake_state_kunit.c``. They run with the Rust
implementation and every complete C implementation:

* Default socket allocation and callback assignment through the public socket
  initialization path.
* Asynchronous notification for absent lists, waitdata and no-space flag
  transitions, IO, urgent, and unknown modes.
* Default wakeup, error-report, and readable waitqueue callbacks.
* Write-space rejection, admitted write-space wake, and write-memory
  completion with admitted and rejected states.
* SIGURG behavior without and with a socket file and asynchronous state.
* Four coordinated workers that dispatch 64 write-space notifications each
  against one shared asynchronous waitqueue.

The four native-only cases cover:

* Direct observation of all seven entries through entry, progress, rollback,
  and completion stages.
* Entry and progress failure injection for all seven entries with 14 consumed
  failures and no callback, flag-clear, or completion side effect.
* Readable and error-report callback trace, RCU, sleeper, waitqueue, async,
  signal, and completion order.
* Write-space, write-memory completion, and SIGURG retained-operation order.

Rust adds eight focused KUnit controls with the prefix
``rust_socket_wake_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 19 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_wake_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 10-case
suite at SMP1 and SMP4.
The eight starts select 80 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass the
six common cases at SMP1 and SMP4.
The six starts select 36 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

The adjacent Native tree enables the current package, socket memory, socket
receive queue, socket error, socket filter, socket lifecycle and operation
suites, SKB suites, TCP, UDP, and the KUnit full filter.
The final adjacent image number is 39.
Each final SMP4 start displays 37 visible suites, reports pass totals for 26
suites, contains 618 passing case instances, and passes the socket-filter
suite 13/13 and the socket-wake suite 10/10.
Each case passes without a failure or skip.
Each final run uses ``kunit.filter_glob=*`` with ``kunit.enable=1`` and
``kunit.autorun=1``.

An initial final adjacent run exposed a pre-existing race in the package 51
failure-injection harness. A deferred socket-filter RCU callback could consume
the fail marker armed for the next case, and the case then released the same
BPF program twice. Commit ``30ef0ef5d9ca`` drains RCU callbacks between failure
iterations. That fix is separate from this package and merged before these
final package builds. Three consecutive adjacent starts on image 39 pass
without a diagnostic after the fix.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error. They contain only the
existing ignored ``Documentation/.renames.txt`` message.
The final formatted-source image numbers are Native 21, fallback 23, C-only
22, KASAN 24, KASAN Native 22, KCSAN 23, PREEMPT_RT 22, and Production 17.
The final temporary fallback, C-only, and KASAN KUnit image numbers are 23.

The KASAN full-image build uses a documented 4096-byte compatibility threshold
for unrelated existing frames.
KASAN and KASAN Native rebuild the package Rust, callback, and present KUnit
objects with a 2048-byte command-line warning threshold.
Every rebuilt package object matches its saved final-image object byte for
byte under the restored 4096-byte configuration.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all seven direct entries.
Their C ``net/core/sock.o`` objects define none of the entries and retain
exactly 19 package helpers. Their ``net/socket.o`` objects retain none.
Fallback, non-direct KASAN, and C-only ``sock.o`` objects retain all seven
complete implementations and define no package helper.
C-only has no Rust migration object.
The final object audit covers eight classes and 56 entry instances with no
failure.
The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/socket_wake_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``vmlinux.symvers`` retains the ordinary export for
``sk_send_sigurg()`` and ``sock_wake_async()``.
The five callback entries receive no export.
The Production ``Module.symvers`` generated by the final module build retains
the same two export classes and no callback entry export.
All 19 helpers and eight Rust controls receive no export.

Four external-module probes run against final Production.
The GPL probe resolves both ordinary exports and builds.
The proprietary probe references and resolves both ordinary exports and
builds.
The helper probe references all 19 helpers.
Modpost reports ten unresolved symbols and suppresses nine more before it
rejects the module.
The control probe explicitly enables the control declarations while it links
against the final Production symbol set.
It references the eight Rust controls.
Modpost reports eight unresolved symbols before it rejects the module.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 904, 208, 201, 467, 1398, 904, 904, and 264 instructions
across their seven entry bodies.
All 56 entry instances contain at least one instruction.
The combined disassembled total is 5250 instructions.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

Static validation evidence
--------------------------

Direct Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native focused and Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or checks.
The package gate passes every source, configuration, build, object, helper,
export, KUnit-isolation, documentation, startup, and symbol check.
Its only remaining failures are the intentional absence of the Stage I gate
document and Stage I package-order entry.
Seven negative records fail for wrong export class, wrong helper count,
wrong helper prefix, a Fallback Rust definition, missing Fallback C
definitions, a missing Native Rust definition, and malformed JSON.

Risk
----

A wakeup defect can enter RCU too late, wake without a sleeper, choose the
wrong waitqueue mask, or leave RCU before callback completion.

An asynchronous defect can dispatch without an asynchronous list, use the wrong
signal or band, ignore a set or clear flag, skip the no-space transition, or
return success after an absent-list rejection.

A writeability defect can admit a full socket, compare the wrong memory total,
place the barrier before publication, observe the waitqueue outside the
required RCU contract, or skip the active-wait test.

A SIGURG defect can dereference an absent socket file, continue after signal
dispatch failure, dispatch without the asynchronous socket flag, or read the
wait object outside RCU.

A helper or fallback defect can hide an entry body, duplicate a callback,
move a wake or signal decision into C, change an export class, expose a helper
or test control, or remove a complete fallback.
