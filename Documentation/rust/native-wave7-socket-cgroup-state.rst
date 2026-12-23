.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket cgroup state
=================================

Scope
-----

This package moves socket cgroup allocation, cloning, release, and
receive-time policy transfer into Rust.
``CONFIG_RUST_SOCKET_CGROUP_STATE`` depends on ``RUST``, ``CGROUPS``,
``SOCK_CGROUP_DATA``, ``CGROUP_NET_CLASSID``, and ``CGROUP_NET_PRIO``.
It is enabled by default when those dependencies exist. Disabling the option
restores complete C implementations. C-only builds disable every Rust
migration option.

Rust directly defines these four production entries:

* ``cgroup_sk_alloc()``
* ``cgroup_sk_clone()``
* ``cgroup_sk_free()``
* ``__receive_sock()``

All four entries remain unexported. Their original declarations remain in
``include/linux/cgroup.h`` and ``include/net/sock.h``.

Rust owns interrupt-context selection, current-task default-cgroup
acquisition, reference retry, RCU duration, publication order, BPF-reference
pairing, clone and release reference order, file-to-socket admission, and
receive-time network-priority and class update order.

Call composition
----------------

Production socket allocation and clone paths call the four direct entries.
The fallback and C-only paths call complete C implementations of all four
entries.

The native socket-lifecycle package calls the Rust
``cgroup_sk_alloc()`` and ``cgroup_sk_free()`` entries directly. Rust also
owns the inline priority and class update sequence used after allocation.
This replaces four old C socket-lifecycle adapter helpers:
``rust_helper_sock_cgroup_alloc()``,
``rust_helper_sock_cgroup_free()``,
``rust_helper_sock_update_classid()``, and
``rust_helper_sock_update_netprioidx()``.
One new socket-layout pointer helper supplies the embedded
``sock_cgroup_data`` object to Rust.

If a configuration enables ``RUST_SOCKET_LIFECYCLE`` while it disables
``RUST_SOCKET_CGROUP_STATE``, the older lifecycle helpers retain their
complete C policy path. No helper forwards a native entry to another native
entry.

Retained helpers
----------------

The package adds 20 unexported helpers under the
``rust_helper_socket_cgroup_`` prefix. Thirteen helpers are in
``kernel/cgroup/cgroup.c`` and seven are in ``net/core/sock.c``.

Thirteen cgroup helpers retain RCU, context, lookup, and reference
operations:

* ``rcu_read_lock()`` and ``rcu_read_unlock()`` retain read-side entry and
  exit.
* ``in_interrupt()`` retains context detection.
* ``default_root()`` and ``current_default_cgroup()`` retain the root and
  task css-set lookups.
* ``cgroup_tryget()``, ``cgroup_get()``, and ``cgroup_put()`` retain cgroup
  reference primitives.
* ``bpf_get()`` and ``bpf_put()`` retain cgroup BPF reference primitives.
* ``cpu_relax()`` retains the architecture relaxation instruction.
* ``publish_cgroup()`` and ``cgroup_ptr()`` retain socket-cgroup pointer
  field access.

Seven socket helpers retain file, socket, task policy, and legacy field
access:

* ``sock_from_file()`` retains file-to-socket lookup.
* ``socket_data()`` and ``sock_data()`` return the embedded
  ``sock_cgroup_data`` field.
* ``current_netprio_index()`` and ``current_classid()`` retain task-css
  observation.
* ``publish_prioidx()`` and ``publish_classid()`` retain legacy field writes.

Rust owns every context branch, retry, reference pairing, publication order,
field update order, and completion order.
C retains cgroup, task, css-set, socket, file, and socket-cgroup-data layouts.
C also retains cgroup, BPF, RCU, context, lookup, and field primitives.

Rust ownership
--------------

Allocation
----------

``cgroup_sk_alloc()`` enters RCU and tests the interrupt context.
In interrupt context, Rust selects the default hierarchy root and obtains a
normal cgroup reference.
In task context, Rust obtains the current task's default cgroup under RCU and
retries ``cgroup_tryget()`` after each ``cpu_relax()`` until it succeeds.
Rust publishes the selected cgroup pointer, obtains the matching cgroup BPF
reference, exits RCU, and completes.

The allocation path never associates a socket with the interrupted task's
cgroup. It publishes the pointer before obtaining the BPF reference, as the
original implementation does.

Clone and release
-----------------

``cgroup_sk_clone()`` reads the cgroup pointer from the copied socket-cgroup
data, obtains a cgroup reference, obtains a BPF reference, and completes.
It does not require a live cgroup because cloned sockets can retain
already-removed cgroups.

``cgroup_sk_free()`` reads the same pointer, releases the BPF reference
first, releases the cgroup reference second, and completes.
The BPF release always precedes the final cgroup release.

Receive policy
--------------

``__receive_sock()`` maps the received file to a socket.
If it is not a socket file, Rust completes without changing cgroup state.
For a socket file, Rust updates the legacy network-priority index first and
the class identifier second.
The priority update returns immediately in interrupt context.
The class update writes zero in interrupt context because task class lookup
is not valid there.
In task context, Rust opens an RCU read section, observes the current task's
subsystem state, exits RCU, and writes the resulting value to the socket.

The native socket-lifecycle path preserves its original allocation update
order: it updates the class identifier before the network-priority index.
The receive path preserves its original opposite order: it updates network
priority before the class identifier.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all four selected entries.
The 20 helpers are absent from those C objects.
C-only has no Rust migration object.
All four entries, all 20 helpers, nine native test controls, and package
KUnit symbols remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds four common KUnit cases in
``lib/tests/socket_cgroup_state_kunit.c``.
They run with the Rust implementation and every complete C implementation:

* Direct allocation, clone, and paired release of a socket-cgroup-data
  object.
* Repeated receive updates through a real socket file and a no-op through a
  non-socket file.
* Public kernel-socket allocation through ``sk_alloc()`` and verification of
  its cgroup, priority, and class fields.
* Four coordinated workers that perform 64 allocation, clone, and release
  cycles each.

The four native-only cases cover:

* Direct observation of all four entries through entry, progress, rollback,
  and completion stages.
* Entry and progress failure injection for all four entries with eight
  consumed failures and no published pointer, signal, field update, or
  completion side effect.
* Exact allocation, clone, and release trace order.
* Interrupt-context allocation, receive update order, and interrupt-context
  receive bypass.

Rust adds nine focused KUnit controls with the prefix
``rust_socket_cgroup_test_``:

* ``reset()``, ``scope()``, ``capture()``, ``in_interrupt()``, and
  ``fail_next()`` configure isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 20 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_cgroup_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the eight-case
suite at SMP1 and SMP4.
The eight starts select 64 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass the
four common cases at SMP1 and SMP4.
The six starts select 24 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

The final adjacent Native image number is 40.
It enables this package, socket memory, socket receive queue, socket error,
socket filter, socket wake, socket lifecycle, SKB, TCP, UDP, and the KUnit
full filter.
Each of three consecutive final SMP4 starts displays 39 visible suites,
reports pass totals for 28 suites, contains 637 passing case instances, and
passes all six Stage I socket suites.
Each case passes without a failure or skip.
Each final run uses ``kunit.filter_glob=*`` with ``kunit.enable=1`` and
``kunit.autorun=1``.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
They contain only the existing ignored ``Documentation/.renames.txt`` message.
The final formatted-source image numbers are Native 2, fallback 4, C-only 6,
KASAN 15, KASAN Native 7, KCSAN 10, PREEMPT_RT 12, and Production 14.

The KASAN full-image builds use a documented 4096-byte compatibility threshold
for unrelated existing frames.
KASAN and KASAN Native rebuild the four or five package Rust, callback, and
present KUnit objects with a 2048-byte command-line warning threshold.
Every rebuilt package object matches its final-image object byte for byte
under the restored 4096-byte configuration.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all four direct entries.
Their C objects define none of the entries and retain exactly 20 package
helpers, 13 in ``kernel/cgroup/cgroup.c`` and seven in
``net/core/sock.c``. The C ``net/socket.o`` objects retain no package helper.
Fallback, non-direct KASAN, and C-only C objects retain all four complete
implementations and define no package helper.
C-only has no Rust migration object.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production C objects contain none
of the four old socket-lifecycle adapters.
Fallback and non-direct KASAN retain all four adapters for their complete C
socket-lifecycle policy path.
C-only does not build the Rust socket-lifecycle object.

The final object audit covers eight classes and 32 entry instances with no
failure.
The final KUnit isolation audit finds the exact nine Rust controls and one
``lib/tests/socket_cgroup_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``vmlinux.symvers`` contains no export for any of the four entries.
The Production ``Module.symvers`` contains no entry export.
All 20 helpers and nine Rust controls receive no export.

Four external-module probes run against final Production.
The GPL and proprietary probes reference all four entries.
Modpost reports all four entries undefined before it rejects each module.
The helper probe references all 20 helpers.
Modpost reports ten unresolved symbols and suppresses ten more before it
rejects the module.
The control probe enables the control declarations and references all nine
controls.
Modpost reports all nine controls undefined before it rejects the module.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 495, 78, 141, 246, 771, 495, 495, and 88 instructions
across their four entry bodies.
All 32 entry instances contain at least one instruction.
The combined disassembled total is 2809 instructions.

Static validation evidence
--------------------------

Direct Rustfmt passes the final Rust sources.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native and Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict patch and commit checkpatch report no errors, warnings, or checks.
The package gate passes every source, configuration, build, object, helper,
export, KUnit-isolation, documentation, startup, and symbol check.
Its only remaining failures are the intentional absence of the Stage I gate
document and Stage I package-order entry.
Seven negative records fail for wrong export class, wrong helper count,
wrong helper prefix, a Fallback Rust definition, missing Fallback C
definitions, a missing Native Rust definition, and malformed JSON.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

Risk
----

An allocation defect can select the interrupted task's cgroup, retry without
relaxing, publish before acquiring a reference, omit the BPF pair, or exit
RCU before publication completes.

A clone or release defect can release BPF state after the cgroup, duplicate a
reference pair, skip a reference, or release a live socket's cgroup too
early.

A receive defect can update class identity before network priority, write
non-zero class identity in interrupt context, use a stale task lookup, update
a non-socket file, or change the native socket-lifecycle allocation order.

A helper or fallback defect can hide an entry body, retain a C policy adapter,
change an export class, expose a helper or control, or remove a complete
fallback.
