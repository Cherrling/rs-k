.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket filter state
=================================

Scope
-----

This package moves attached socket-filter charging, reference and RCU
publication, release, program attachment and replacement, packet execution
and trimming, drop selection, detach, and user-program preparation into Rust.
``CONFIG_RUST_SOCKET_FILTER_STATE`` depends on ``RUST`` and is enabled by
default. Disabling the option restores complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these ten production entries:

* ``__sk_filter_release()``
* ``sk_filter_release_rcu()``
* ``sk_filter_release()``
* ``__sk_filter_charge()``
* ``sk_filter_charge()``
* ``sk_filter_uncharge()``
* ``__sk_attach_prog()``
* ``sk_filter_trim_cap()``
* ``sk_attach_filter()``
* ``sk_detach_filter()``

``sk_filter_trim_cap()`` keeps its ordinary export. ``sk_attach_filter()``
and ``sk_detach_filter()`` keep their GPL-only exports. The other seven
entries remain unexported. Their export declarations stay in
``net/core/filter.c`` after the complete fallback definitions. The earlier
static entries are now unexported global production calls with declarations
in ``include/linux/socket-filter-state-rust.h``.

Rust owns filter memory admission and uncharge, reference increment and
decrement, RCU publication and final release, attachment replacement and
old-filter rollback, detached state completion, pfmemalloc admission,
ingress-cgroup and security-hook selection, RCU-protected filter observation,
packet execution, trim selection, and drop completion. Rust also sequences
classic-filter validation, allocation, user copy, length update, original
program storage, BPF preparation, and preparation cleanup.

Call composition
----------------

The earlier ``socket_receive_queue_state`` package keeps ownership of socket
receive admission and calls the direct Rust ``sk_filter_trim_cap()`` entry
through its retained C receive primitive. The socket-filter package owns the
selected trim result, packet length comparison, optional trimming, and drop
reason. It does not own receive-queue admission, memory-pressure accounting,
or receive completion.

The fallback receive path calls the same direct entry from C. No wrapper
forwards either package to the other.

Retained helpers
----------------

The package adds 34 unexported helpers in ``net/core/filter.c`` under the
``rust_helper_socket_filter_`` prefix. The header
``include/linux/socket-filter-state-rust.h`` declares the complete boundary.

Nine helpers retain packet execution and hook selection:

* ``sock_memalloc()``, ``pfmemalloc_stat()``, ``cgroup_ingress()``, and
  ``security_rcv()`` retain socket admission, statistic, and hook dispatch.
* ``rcu_read_lock()``, ``rcu_read_unlock()``, and ``read_rcu()`` retain the
  read-side critical section and RCU filter observation.
* ``run()`` retains BPF callback preservation and program execution.
* ``trim()`` retains packet trimming.

Eight helpers retain accounting and reference primitives:

* ``size()``, ``optmem_max()``, ``omem_alloc()``, ``omem_add()``, and
  ``omem_sub()`` retain socket-filter size and accounting operations.
* ``refcount_inc()``, ``refcount_dec()``, and ``refcount_set()`` retain
  socket-filter reference operations.

Ten helpers retain object, RCU, publication, and program operations:

* ``allocate()``, ``free()``, and ``from_rcu()`` retain socket-filter object
  allocation, destruction, and callback mapping.
* ``release_prog()`` retains complete release of a prepared program and its
  original filter. ``discard_prog()`` retains destruction of a program that
  has not completed BPF preparation.
* ``attach_read()``, ``attach_publish()``, and ``attach_unpublish()`` retain
  protected filter publication.
* ``set_prog()`` and ``is_locked()`` retain filter-program layout access and
  ``SOCK_FILTER_LOCKED`` observation.

Seven helpers retain user-program preparation primitives:

* ``check_basics()`` and ``classic_proglen()`` retain basic validation and
  classic byte-size calculation.
* ``alloc_prog()`` and ``copy_prog()`` retain BPF program allocation and
  user-copy execution.
* ``set_prog_len()`` and ``store_orig()`` retain length and original-filter
  storage.
* ``prepare()`` retains BPF syntax checking, JIT selection, and classic-to-
  eBPF migration.

Rust owns every capacity decision, reference transition, publication order,
replacement rollback, detach completion, admission and hook selection, trim
and drop decision, preparation order, and pre-preparation cleanup.
C retains socket, filter, BPF program, skb, and RCU layouts.
C also retains atomics, reference-count operations, BPF execution, hooks,
tracing, RCU primitives, allocation and destruction, user copying, program
preparation, and locks.

Rust ownership
--------------

Release and charging
--------------------

``__sk_filter_release()`` releases the BPF program and then frees the
socket-filter object.
``sk_filter_release_rcu()`` maps its callback to the containing filter and
uses the same release order.
``sk_filter_release()`` decrements the reference count and queues the RCU
callback only when that decrement reaches zero.

``__sk_filter_charge()`` admits a filter only when its size fits the socket
option-memory maximum and the wrapped current plus size total remains below
that maximum.
``sk_filter_charge()`` increments a live reference before charging.
A charge failure releases that added reference.
``sk_filter_uncharge()`` subtracts the filter size before it releases one
reference.

Attachment and replacement
--------------------------

``__sk_attach_prog()`` allocates a filter object, records the BPF program,
charges the socket, initializes one reference, reads any old filter, and
publishes the new filter.
Rust uncharges the old filter only after publication.
An allocation or charge failure leaves the socket-filter attachment state
unchanged.

``sk_attach_filter()`` first rejects a socket with
``SOCK_FILTER_LOCKED``.
Rust then validates the classic filter limits, calculates the user buffer
size, allocates a BPF program, copies instructions from user space, records
the length, stores the original filter, and asks the retained BPF
preparation primitive to verify and migrate the program.
Each pre-preparation failure releases only the object created so far.
The fault path uses ``discard_prog()`` because program preparation did not
complete.
The later attachment-failure path uses ``release_prog()`` because BPF
preparation completed and may own an original filter.

``sk_detach_filter()`` rejects a locked socket, reads the protected attached
filter, unpublishes it, and uncharges it.
An absent filter returns ``-ENOENT`` without changing attachment state.

Packet execution and trimming
-----------------------------

``sk_filter_trim_cap()`` rejects a pfmemalloc skb unless the socket can use
reserve memory.
It then runs the ingress-cgroup hook and socket-receive security hook.
Either nonzero hook result selects the corresponding socket-filter or
security drop reason.

Rust enters the RCU read section, reads the attached filter, preserves the
skb socket while it runs the program, and restores that socket afterward.
A zero program result selects ``-EPERM`` and a socket-filter drop.
A nonzero result trims to the larger of the cap and program result.
Any trim result selects a socket-filter drop.
Rust exits the RCU section before it returns the final drop reason.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all ten selected entries.
The 34 helpers are absent from those C objects.
C-only has no Rust migration object.
The three export declarations remain in C integration metadata.
All seven unexported entries, all 34 helpers, eight native test controls,
and package KUnit symbols remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds nine common KUnit cases in
``lib/tests/socket_filter_state_kunit.c``.
They run with the Rust implementation and every complete C implementation:

* Packet acceptance, program-result trimming, and cap selection.
* Packet drop, pfmemalloc rejection, reserve-socket admission, and trim
  failure selection.
* Charge limits, accounting, reference counts, and rejection.
* Uncharge ordering and release.
* Attachment, replacement accounting, old-filter release, detach completion,
  and absent-filter rejection.
* Attachment charge failure with preserved program ownership and socket
  state.
* Public lock rejection, validation rejection, user-copy failure, malformed
  program preparation failure, and successful attach and detach through a
  temporary KUnit user mapping.
* Direct release and RCU-release entries.
* Four coordinated workers that charge and uncharge one shared filter.

The four native-only cases cover:

* Direct observation of all ten entries through entry, progress, rollback,
  and completion stages.
* Entry and progress failure injection for all ten entries with 20 consumed
  failures and live-state rollback.
* Retained trim admission, hook, RCU, execution, trim, and unlock order.
* Attach preparation and publication order, followed by the stable
  user-copy-failure path and ``discard_prog()`` order.

The failure matrix is split into three ``noinline_for_stack`` helpers:
release, charge, and attachment.
This keeps every KASAN-expanded package test frame below the 2048-byte limit
without a package-specific compiler exemption.

Rust adds eight focused KUnit controls with the prefix
``rust_socket_filter_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 34 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_filter_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT final builds.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 13-case
suite at SMP1 and SMP4.
The eight starts select 104 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass
the nine common cases at SMP1 and SMP4.
The six starts select 54 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package, socket memory, socket
receive queue, socket error, socket lifecycle and operation suites, SKB
suites, TCP, UDP, and the KUnit full filter.
The final adjacent image number is 33.
The final SMP4 start displays 36 visible suites, reports pass totals for 25
suites, contains 608 passing case instances, and passes the socket-filter
suite 13/13.
Every case passes without a failure or skip.
The final run uses ``kunit.filter_glob=*`` with ``kunit.enable=1`` and
``kunit.autorun=1``.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final formatted-source image numbers are Native 15, fallback 20, C-only
19, KASAN 21, KASAN Native 19, KCSAN 20, PREEMPT_RT 19, and Production 14.
The final temporary fallback, C-only, and KASAN KUnit image numbers are 20.

The KASAN full-image build uses a documented 4096-byte compatibility threshold
for unrelated existing frames.
KASAN and KASAN Native rebuild the package Rust, filter, and present KUnit
objects with a 2048-byte command-line warning threshold.
Every rebuilt package object matches its saved final-image object byte for
byte under the restored 4096-byte configuration.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all ten direct entries.
Their C ``net/core/filter.o`` objects define none of the entries and retain
exactly 34 package helpers.
Fallback, non-direct KASAN, and C-only C filter objects retain all ten
complete implementations and define no package helpers.
C-only has no Rust migration object.
The final object audit covers eight classes and 80 entry instances with no
failure.
The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/socket_filter_state_kunit.o`` object only in Native, KASAN
Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final ``vmlinux.symvers`` retains the ordinary export for
``sk_filter_trim_cap()`` and the GPL-only exports for ``sk_attach_filter()``
and ``sk_detach_filter()``.
The seven lifecycle entries receive no export.
The Production ``Module.symvers`` generated by the final module build retains
the same three export classes and no lifecycle entry export.
All 34 helpers and eight Rust controls receive no export.

Four external-module probes run against final Production.
The GPL probe resolves the ordinary and both GPL-only exports and builds.
The proprietary probe references and resolves only the ordinary symbol and
builds.
The helper probe references all 34 helpers.
Modpost reports ten unresolved symbols and suppresses 24 more before it
rejects the module.
The control probe explicitly enables the control declarations while it links
against the final Production symbol set.
It references the eight Rust controls.
Modpost reports eight unresolved symbols before it rejects the module.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 1289, 437, 449, 1278, 1958, 1289, 1289, and 383
instructions across their ten direct entries.
All 80 entry instances contain at least one instruction.
The combined disassembled total is 8372 instructions.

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

The repository-wide ``make LLVM=1 rustfmtcheck`` retains the existing baseline
failures in unrelated Rust files.
This package changes no runtime Rust file named by that failure.
Direct Rustfmt and focused build validation cover the package source.

Risk
----

A release defect can decrement too early, skip the final callback, release
the program before its last reader, or leak a filter.

A charging defect can accept a full socket, wrap the accounting comparison,
skip a reference rollback, subtract the wrong size, or leave stale memory
accounting after detach.

A publication defect can replace before charging, uncharge before
publication, publish a locked socket, skip replacement rollback, or detach a
filter without clearing the published pointer.

A preparation defect can validate too late, copy too many or few bytes,
store the wrong length, leave an owned program after failure, or use the
wrong destructor for an unprepared program.

A helper or fallback defect can hide an entry body, duplicate ownership,
change an export class, expose a helper or test control, or move a Rust
policy decision into C.
