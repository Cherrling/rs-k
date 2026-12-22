.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket memory state
=================================

Scope
-----

This package moves socket memory accounting and pressure admission into Rust.
``CONFIG_RUST_SOCKET_MEMORY_STATE`` depends on ``RUST`` and is enabled by
default. Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these five production entries:

* ``__sk_mem_raise_allocated()``
* ``__sk_mem_schedule()``
* ``__sk_mem_reduce_allocated()``
* ``__sk_mem_reclaim()``
* ``__sk_charge()``

The five-entry production audit contains these five direct Rust definitions.
``__sk_mem_schedule()`` and ``__sk_mem_reclaim()`` keep their ordinary
exports. The other three direct entries remain unexported. The two export
declarations remain in ``net/core/sock.c`` behind the complete fallback
definitions.

Rust owns byte-to-page conversion, soft, pressure, and hard limit decisions,
minimum-buffer guarantees, global-pressure fairness, stream send-buffer
moderation, forced admission, memcg admission and rollback, bypass
accounting, forward-allocation rollback, and reclaim rounding and order.

Retained helpers
----------------

The package adds 27 helpers in ``net/core/sock.c`` under the
``rust_helper_socket_memory_`` prefix. All 27 remain unexported. The header
``include/linux/socket-memory-state-rust.h`` declares the complete boundary.

Fourteen helpers expose narrow socket or protocol state:

* ``bypass()`` retains the protocol-accounting bypass flag.
* ``allocated()``, ``limit()``, and ``sockets_allocated()`` retain the
  accounting total, one protocol limit, and the global socket count.
* ``has_pressure()`` and ``under_global_pressure()`` retain the per-protocol
  pressure bit and global-pressure observation.
* ``rmem_alloc()``, ``wmem_queued()``, ``wmem_alloc()``, ``sndbuf()``, and
  ``forward_alloc()`` retain the five live buffer counters.
* ``wmem0()`` and ``rmem0()`` retain the protocol minimum values.
* ``type()`` retains the socket type.

Six helpers retain accounting or pressure mutations:

* ``allocated_add()`` and ``allocated_sub()`` retain per-CPU allocated byte
  accounting.
* ``enter_pressure()`` and ``leave_pressure()`` retain protocol pressure
  callbacks.
* ``forward_alloc_add()`` retains signed forward-allocation updates.
* ``moderate_sndbuf()`` retains stream send-buffer moderation.

Six helpers retain memcg and slab charging:

* ``memcg_enabled()``, ``memcg_present()``, ``memcg_charge()``, and
  ``memcg_uncharge()`` retain socket memcg state and charge operations.
* ``charge_gfp()`` retains the memcg charge flags for the current caller.
* ``kmem_cache_charge()`` retains the retained slab post-charge operation.

One helper, ``trace_limit()``, retains the limit-exceeded trace event.
No helper selects allocation admission, limit thresholds, minimum buffering,
global-pressure fairness, stream moderation, forced admission, memcg policy,
bypass behavior, forward-allocation rollback, decrease order, or reclaim
rounding.

Rust ownership
--------------

Rust owns allocation admission, all limit comparisons, pressure transitions,
minimum-buffer checks, global-pressure fairness, stream moderation, forced
memcg charging, and success or rollback selection. Every decision reads the
retained state through the helper boundary and invokes retained mutations and
diagnostics in a fixed order.

Admission and limits
--------------------

``__sk_mem_raise_allocated()`` first adds the requested page amount unless
the socket bypasses protocol accounting. It then attempts the memcg charge
when that accounting is enabled.
A failed memcg charge returns through rollback.
Rust subtracts the per-CPU allocation and reverses a successful charge before
it returns zero.

For accounted sockets, Rust returns success without protocol limits for a
zero total. It otherwise evaluates the soft, pressure, and hard limits in
order.
Rust leaves pressure after the soft-limit comparison. It enters pressure for
totals above the pressure threshold.
Totals above the hard limit enter the suppression path.

Minimum-buffer guarantees follow the limit checks. Receive admission succeeds
while receive bytes remain below the receive minimum. Stream send admission
succeeds while queued bytes remain below its minimum. Datagram send admission
uses write-allocated bytes instead of queued bytes.

When the protocol has pressure, global-pressure admission succeeds without
global pressure. Under global pressure, Rust computes the fair limit from the
global socket count and the current receive, queued-send, and forward-allocated
pages. A limit below the fair total suppresses admission.

Suppression removes the per-CPU allocation before returning zero. When a
charge succeeded, Rust also reverses the memcg charge. The trace event records
the pre-rollback allocated value and the kind.

Stream send-buffer moderation and forcing
-----------------------------------------

For a stream send allocation, Rust moderates the retained send buffer before
the suppression path.
The existing byte addition and comparison against the moderated send buffer
select forced admission.
When memcg is enabled and the current attempt has not charged, Rust selects
the no-failure charge flags, forces one memcg charge, and returns success
without suppressing the protocol allocation.
All other moderation outcomes use the normal suppression path.

Forward-allocation state and reclaim
------------------------------------

``__sk_mem_schedule()`` converts bytes to page counts with upward rounding,
adds the rounded byte amount to forward allocation, and calls the direct Rust
admission entry. A failed admission removes the exact rounded bytes it added.
The entry returns the admission result only after that rollback.

``__sk_mem_reduce_allocated()`` reverses memcg charging before it checks the
bypass flag. A bypassed socket then returns without changing protocol
allocation or pressure. Other sockets subtract per-CPU allocation. Under
global pressure, Rust leaves pressure when the remaining allocation is below
the soft limit.

``__sk_mem_reclaim()`` rounds the requested byte amount down to pages. It
removes the rounded byte amount from forward allocation and then calls the
direct Rust reduce entry with the page count.
A sub-page request therefore changes neither counter.

Forced socket charging
----------------------

``__sk_charge()`` forces the no-failure allocation flag. When the socket has
memcg state, Rust combines the live forward-allocation and receive-allocation
counts and charges their upward-rounded page total. It then invokes the
retained slab post-charge operation with the same forced flags.

C retains socket, protocol, atomic, per-CPU, memcg, slab, tracepoint, and
shared accounting layouts. C also retains per-CPU allocation primitives,
memcg and slab charging, pressure callbacks, narrow field access, tracing, and
complete fallback implementations.
C does not forward any of the five selected entries to Rust.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all five selected entries.
The 27 helpers are absent from those C objects.
C-only has no Rust migration object.
The two ordinary export declarations for ``__sk_mem_schedule()`` and
``__sk_mem_reclaim()`` remain in ``net/core/sock.c``.
All 27 helpers, eight native test controls, and package KUnit symbols remain
unexported.

KUnit, failure, and isolation
-----------------------------

The package adds eight common KUnit cases in
``lib/tests/socket_memory_state_kunit.c``.
They run with the native Rust implementation and every complete C
implementation:

* Schedule and reclaim rounding, forward-allocation rollback, and final
  accounting.
* Soft, pressure, and hard limit transitions and failed-allocation rollback.
* Receive, stream-send, and datagram-send minimum-buffer guarantees.
* Global-pressure fairness and equal-total acceptance or suppression.
* Stream send-buffer moderation, forced memcg charging, and locked buffers.
* Bypass accounting, decrease and reclaim order, and forced socket charging.
* Accounting transitions, pressure clearing, sub-page reclaim, and protocol
  callbacks.
* Four coordinated workers that repeat schedule and reclaim cycles.

The three native-only cases cover:

* Direct observation of all five entries through entry, progress, and
  completion stages.
* A complete five-entry by two-stage failure matrix.
  Each injected failure consumes the injection, records rollback, suppresses
  completion, and returns before a live allocation, accounting, or pressure
  mutation.
* Retained accounting, limit, pressure, moderation, charge, trace, and rollback
  order for all five entries, including successful and failed memcg paths.

Failure injection covers entry and progress only.
The test constructor and per-entry, failure, order, and completion helpers use
``noinline_for_stack``.
This keeps each KASAN-expanded package test frame below the 2048-byte limit.

Rust adds eight focused KUnit controls with the prefix
``rust_socket_memory_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 27 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_memory_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 11-case
suite at SMP1 and SMP4.
The eight starts select 88 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass the
eight common cases at SMP1 and SMP4.
The six starts select 48 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package, 14 selected socket, SKB,
TCP, UDP, netlink, and generic network suites, and KUnit's full filter.
The final adjacent image number is 25.
The final SMP4 start displays 34 visible suites, reports pass totals for 23
suites, and contains 581 passing case instances.
Every case passes without a failure, skip, or runtime diagnostic.
The final run uses ``kunit.filter_glob=*`` because KUnit accepts one filter
glob.
Earlier logs with invalid comma-separated filters remain as superseded
negative evidence.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final-source KUnit build image numbers are Native 10, KASAN Native 8,
KCSAN 8, and PREEMPT_RT 8.
The temporary KUnit image numbers are all 12 for fallback, C-only, and
non-direct KASAN.
The final-source KUnit-disabled startup image numbers are fallback 12,
C-only 12, KASAN 11, and Production 4.
The Native 10, KASAN Native 8, KCSAN 8, and PREEMPT_RT 8 images also pass the
KUnit-disabled startup checks.
All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

The final KASAN full-image links use a documented 4096-byte compatibility
threshold for unrelated existing frames.
The package KUnit test frames use no package-specific compiler exemption.
KASAN and KASAN Native separately rebuild the package Rust and C objects and
present KUnit object under the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all five direct entries.
Their C ``net/core/sock.o`` objects define none of the five entries and retain
exactly 27 package helpers.
Fallback, non-direct KASAN, and C-only C objects retain all five complete
implementations and define no package helpers.
C-only has no Rust migration object.
The final object audit covers eight classes and 40 entry instances with no
failure.
The final KUnit isolation audit finds the exact eight Rust controls, three C
memcg controls, and one ``lib/tests/socket_memory_state_kunit.o`` object only
in Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``vmlinux.symvers`` retains ordinary exports for
``__sk_mem_schedule()`` and ``__sk_mem_reclaim()``.
The Production ``Module.symvers`` generated by the final module build retains
the same two ordinary exports.
The other three entries, all 27 helpers, three C controls, and eight Rust
controls receive no export.
Five external-module probes run against final Production.
The GPL and proprietary probes resolve both ordinary symbols and build.
The unexported-entry probe is rejected for all three non-exported entries.
The helper probe references all 27 helpers.
Modpost reports 10 unresolved symbols and suppresses 17 more before rejecting
the module.
The control probe explicitly enables the control declarations while it links
against the final Production symbol set.
It references the eight Rust controls and three C controls.
Modpost reports 10 unresolved symbols and suppresses one more before rejecting
the module.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 1189, 299, 283, 1109, 1684, 1189, 1189, and 265
instructions across their five direct entries.
All 40 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native and complete Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or checks.
The package gate passes with all eight final build paths and symbol evidence.
Seven negative records fail for wrong export class, wrong helper count, wrong
helper prefix, fallback Rust definitions, missing fallback C definitions,
missing native Rust direct definition, and malformed record input.

Risk
----

A limit defect can select the wrong threshold, clear or publish pressure in
the wrong order, suppress a minimum-buffer allocation, accept an allocation
above the hard limit, or give the wrong socket the global-pressure fair
share.

A rollback defect can leave the per-CPU allocation charged, fail to reverse a
memcg charge, remove the wrong forward-allocation bytes, or return success
after suppression.

A moderation defect can evaluate the wrong socket type, ignore queued bytes or
the moderated send buffer, skip forced charging, force a charge when memcg is
disabled, or return with an unaccounted allocation.

A decrease or reclaim defect can uncharge memcg bytes for a bypassed socket,
subtract per-CPU accounting after bypass, remove a rounded-down amount that
was not rounded down, clear pressure too early, or skip a later entry.

A forced-charge defect can omit the no-failure flag, charge forward and receive
bytes separately, use their rounded byte total instead of rounded pages, skip
the slab post-charge, or invoke it before memcg charging succeeds.

A helper or fallback defect can hide an entry body, duplicate ownership, leak
an export, expose a helper or test control, or move a Rust-owned decision into
C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, helper, helper prefix, KUnit control, or export class
  changes.
* Socket, protocol, atomic, per-CPU, accounting, memcg, slab, tracepoint, or
  shared limit layouts change.
* Byte-to-page rounding, soft, pressure, or hard limits, minimum buffers,
  global-pressure fairness, stream moderation, forced charging, bypass
  accounting, forward-allocation rollback, decrease order, or reclaim
  rounding changes.
* A retained accounting, pressure, memcg, slab, field-access, or diagnostic
  boundary changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, atomic
accounting, per-CPU total, memcg charge, slab charge, pressure callback,
field-access, trace, or fallback primitive without an opaque projection or
unguarded shared access.

This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, preserve the two ordinary and
three unexported direct classes, and retain all 27 helpers and eight controls
unexported.

All five native classes retain exactly 27 helpers in C and complete fallback,
non-direct KASAN, and C-only implementations.
They pass the symbol, disassembly, ABI, focused, adjacent, documentation,
lint, startup, byte-comparison, negative-record, and package gates.
