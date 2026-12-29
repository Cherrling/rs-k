.. SPDX-License-Identifier: GPL-2.0

Wave 8 native dynamic POSIX clock state
=======================================

Scope
-----

This Stage C1 package moves the complete dynamic POSIX clock registration,
file-operation, descriptor, and file-backed clock ABI state machine from C
into Rust. Rust directly defines all eleven production entries. Rust owns
registration initialization and publication, failure rollback, unregistration
and zombie publication, open context allocation and publication, device
reference lifetime, file-operation guard and callback dispatch, descriptor
lookup, access and timespec validation order, callback failure recovery, and
final release.

The fixed ``timer-wheel-enqueue-state`` candidate was rejected before code
changes. Frozen Wave 7 ``rust/kernel/timer_wheel.rs`` already directly
defines 19 timer-wheel entries covering enqueue, update, cancellation,
migration, expiration, pending observation, stack lifetime, and rounding;
Wave 5 completed that accepted boundary. A Wave 8 package would duplicate or
rewrite frozen direct Rust work. The pre-change audit therefore accepted
``posix-clock-state``, an independent closed lifetime and ABI boundary in
``kernel/time/posix-clock.c``, as the Stage C1 replacement.

In-tree dynamic clock drivers call ``posix_clock_register()`` and
``posix_clock_unregister()``. The C file-operation and ``k_clock`` tables
publish the other nine entry addresses. The C tables remain callback ABI
data that point directly to Rust definitions; no C public entry or tail-call
adapter supplies the selected state in Native, KASAN Native, KCSAN,
PREEMPT_RT, or Production builds.

``CONFIG_RUST_POSIX_CLOCK_STATE`` depends on ``RUST`` and ``POSIX_TIMERS``
and defaults to enabled. The ``POSIX_CLOCK_STATE_KUNIT_TEST`` option depends
on ``KUNIT=y`` and ``POSIX_TIMERS``. Disabling the package with Rust enabled
restores the complete original C implementation, including all eleven
production entries. C-only disables the Rust package and compiles the same
complete original C implementation directly.

Production entries
------------------

Rust directly defines the following eleven production entries in
``rust/kernel/posix_clock_state.rs``:

* ``posix_clock_register()``
* ``posix_clock_unregister()``
* ``posix_clock_read()``
* ``posix_clock_poll()``
* ``posix_clock_ioctl()``
* ``posix_clock_open()``
* ``posix_clock_release()``
* ``pc_clock_adjtime()``
* ``pc_clock_gettime()``
* ``pc_clock_getres()``
* ``pc_clock_settime()``

``posix_clock_register()`` and ``posix_clock_unregister()`` retain their
original GPL-only public export class. The five file-operation entries and
four dynamic clock ABI entries are unexported. All eleven linked definitions
are single non-empty ``.text`` functions. The C object in every native role
defines none of these functions and retains only helpers, callback tables,
and the relocated GPL export metadata.

Registration initializes the clock read-write semaphore and embedded
character device, adds the cdev/device pair, and only then publishes
``cdev.owner`` and ``dev``. A failed add returns the original error, reports
it through the retained diagnostic helper, and leaves the unregistered clock
without a published device or owner. KUnit can inject the add failure before
the primitive; that path performs the same terminal state without issuing a
spurious device diagnostic.

Unregistration removes the cdev/device pair, acquires the write side of the
clock semaphore after removal, publishes ``zombie = true``, releases the
write guard, and drops the registration's device reference. Established
readers finish before zombie publication becomes visible, and no new open or
descriptor lookup can pass the zombie gate afterward.

Open obtains the clock from ``inode->i_cdev``, acquires a read guard, rejects
a zombie before allocation, allocates and initializes one context, invokes
the optional driver open callback, and takes one device reference only after
the callback succeeds. Publication of ``file->private_data`` occurs only
after both the callback and the reference succeed. Allocation, callback, and
simulated reference or publication failures preserve the matching rollback:
an unpublished context is freed, a driver open that already succeeded is
paired with its driver release callback, any acquired device reference is
dropped in release order, and the acquired clock guard is released exactly
once.

Read, poll, and ioctl acquire the same read-side zombie gate, dispatch through
the optional driver callback under that guard, and release the guard after
the callback result is fixed. Release invokes the optional driver release
callback, drops the context's device reference, frees the context, and clears
``file->private_data``.

The four descriptor ABI entries obtain one file reference, verify the exact
file-open identity and published private data, and acquire a clock read
guard. Error paths release only the references and guards they acquired.
``pc_clock_adjtime()`` checks write mode when modification modes are
requested; ``pc_clock_settime()`` validates the strict timespec before
descriptor lookup and then checks write mode; ``pc_clock_gettime()`` and
``pc_clock_getres()`` perform no mode check. Driver callbacks run under the
clock guard, after which the guard and file reference are released in the
original order.

Ownership and concurrency
-------------------------

The registered clock stores one registration device reference. Each
successfully opened file stores one context and one independent device
reference. A file's reference keeps its clock storage live while the context
and device reference are valid. Release consumes exactly the reference and
context from that file. The caller serializes registration for one clock;
unregistration is the matching terminal call.

The clock read-write semaphore publishes the zombie transition. Open takes a
read guard before inspecting zombie state or allocating a context.
File-operation callbacks and all descriptor ABI entries keep their read guard
through descriptor validation, driver callback dispatch, and cleanup.
Unregistration removes external device visibility first, then takes the
write side so every established reader completes before zombie publication.
It drops the registration reference only after that publication.

The descriptor's file reference prevents the context and its clock pointer
from disappearing while lookup and callback dispatch are in progress. Guard
order is clock guard first, then file reference; reverse release order drops
the clock read guard before the file reference.
Failure injection acquires no extra guard and releases no guard or reference
twice.

Rust owns all allocation, reference, publication, rollback, guard, and final
release decisions. C helpers exchange one shared field or execute one
indivisible lock, reference, layout, validation, allocation, device, file, or
driver-callback primitive.

Shared layouts
--------------

C remains authoritative for:

* ``struct posix_clock``, including ``ops``, the embedded ``cdev``, device
  pointer, read-write semaphore, and zombie field;
* ``struct posix_clock_context``, including clock, file, and driver-private
  pointers;
* ``struct posix_clock_operations``, including its owner and all nine
  callback signatures;
* the public device, character-device, file, inode, file-operation,
  read-write-semaphore, timespec, timex, and POSIX clockid layouts;
* the static ``posix_clock_file_operations`` and ``clock_posix_dynamic``
  callback tables; and
* the public dynamic clock registration header and external-module ABI.

Rust projects these representations through generated bindings and bindgen
constants. Rust does not define parallel layouts. The frozen file-mode ABI
bit used for write-permission checks is named in Rust with the same value as
the C header. All public structure sizes, fields, callback signatures, and
external module dependency remain C-owned.

Retained C boundaries
---------------------

Rust stops at these named boundaries:

* Read-write-semaphore initialization and read/write acquire and release.
  C owns the lock layout, architecture operation, and lockdep annotation;
  Rust owns every acquisition and release position and ordering.
* Character-device initialization, cdev/device add, and cdev/device delete.
  C owns the device model, major/minor mapping, sysfs lifetime, and
  registration diagnostic; Rust owns publication order, success fields, and
  terminal cleanup.
* Context allocation and free. C owns the allocator contract; Rust owns when
  storage is allocated, initialized, published, rolled back, or freed.
* Device and file reference get and put. C owns the reference primitives;
  Rust owns which registration, open context, or descriptor acquires and
  releases each reference.
* Inode-to-clock retrieval, dynamic clockid-to-file lookup, file identity, and
  file private-data access. C owns the shared layout projections and exact
  original file-open identity check; Rust owns lookup, validation, and
  failure order.
* Strict timespec validation. C owns the shared validity predicate; Rust owns
  when validation runs relative to descriptor lookup and write-mode checks.
* Invocation and result projection for the nine optional driver callbacks.
  C owns callback signatures and layout access; Rust owns optional-callback
  selection, guard lifetime, argument forwarding, original return conversion,
  and rollback.
* The C callback tables, module owner, registration error diagnostic, GPL
  export metadata, and printf ABI. The tables point directly to Rust
  functions; they do not tail-call adapters.
* The complete original C implementation under inverse configuration and for
  C-only.

No helper chooses registration or zombie publication, allocates policy or
rollback order, selects device or file ownership, chooses optional callback
semantics, decides permission or validation order, or performs final
release. No C entry tail-calls Rust.

Retained helpers
----------------

Native, KASAN Native, KCSAN, PREEMPT_RT, Production, and adjacent Rust
objects reference exactly 27 helpers with the ``rust_helper_posix_clock_``
prefix. Their declarations are in ``include/linux/posix-clock-state-rust.h``
and their definitions are in ``kernel/time/posix-clock.c``.

* Five preserve read-write-semaphore initialization and read/write guard
  operations.
* Three preserve character-device initialization, cdev/device add, and
  cdev/device delete.
* One preserves the original registration error diagnostic.
* One preserves the inode-to-clock layout lookup.
* Two preserve context allocation and free.
* Two preserve device reference get and put.
* Two preserve file reference get and put.
* One preserves the exact file-open identity and private-data observation.
* One preserves strict timespec validation.
* Nine preserve optional driver callback invocation with their unchanged C ABI
  signatures.

The four ``rust_posix_clock_state_test_`` controls reset observations, read a
stage count, read a consumed failure count, and arm one failure point. They
exist only in Native test configurations and are absent from Production and
every inverse build. All helpers and controls are unexported and absent from
module export tables.

The C KUnit surface additionally exposes ``posix_clock_state_test_fops()``
and four table-slot call accessors only under
``CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST``. The file-operations accessor returns
the published table, and each clock accessor invokes one published
``clock_posix_dynamic`` slot. These five test-only symbols do not define a
production entry, are absent from Production, and are unexported. In Native
the published slots reach direct Rust definitions; in Fallback and C-only
they reach the complete original C definitions.

Configuration and fallback
--------------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, Production, and adjacent
Rust objects directly define all eleven entries and reference exactly the 27
helpers. Their C objects define the 27 helpers, no selected entry body, the
callback tables, and the C-owned GPL export metadata.

Fallback, non-direct KASAN, Fallback-test, and KASAN-test keep Rust enabled,
disable the package, and compile the complete original C implementation with
no package helper, direct Rust entry, or control. C-only and C-only-test
disable Rust and compile the same complete original C implementation
directly. The original fallback region is byte-exact after the two
configuration-independent GPL export records are relocated outside it.

C-only retains the full C implementation for all eleven entries, including
the two public lifecycle exports. The record therefore marks every entry as
required in C-only. Fallback C also retains all eleven complete bodies. No
fallback or C-only object contains a Rust definition of a selected entry.

The registration exports remain in C so their GPL-only metadata class cannot
vary by configuration. The nine internal entries, 27 helpers, and four test
controls are explicitly unexported. Rust automatic export generation skips
the two C-owned GPL names.

Focused and adjacent tests
--------------------------

The focused suite is ``posix_clock_state`` in
``lib/tests/test_posix_clock_state.c``. Its exact selectors are:

.. code-block:: text

   kunit.filter_glob=posix_clock_state
   kunit.filter_glob=posix_clock_state.posix_clock_test_registration_failure
   kunit.filter_glob=posix_clock_state.posix_clock_test_lifecycle
   kunit.filter_glob=posix_clock_state.posix_clock_test_open_failure
   kunit.filter_glob=posix_clock_state.posix_clock_test_file_dispatch
   kunit.filter_glob=posix_clock_state.posix_clock_test_dynamic_clock_abi
   kunit.filter_glob=posix_clock_state.posix_clock_test_descriptor_zombie
   kunit.filter_glob=posix_clock_state.posix_clock_test_failure_recovery
   kunit.filter_glob=posix_clock_state.posix_clock_test_concurrent_four_workers

The eight Native cases cover failed registration and rollback, registration
and zombie lifecycle, driver open failure, read/poll/ioctl dispatch, the four
file-backed dynamic clock ABI entries and error precedence, descriptor
lookup after unregistration, all six injected failures with recovery, and
four workers on SMP4 racing read, poll, and ioctl dispatch against
unregistration.

The injected Native cases cover registration add, context allocation, the
device-reference step after a successful driver open, context publication,
descriptor lookup, and descriptor callback dispatch. The two post-open
failures invoke the matching driver release callback before dropping any
device reference and freeing the unpublished context. Fallback, C-only, and
KASAN-test run the seven observable shared cases; the Native-only injection
case is absent.

Every focused case enters the selected production implementation through the
published file-operation or ``clock_posix_dynamic`` callback table. It does
not bypass the table with an undeclared or duplicated entry wrapper.

The focused matrix runs Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep,
Fallback-test, C-only-test, and KASAN-test at SMP1 and SMP4. Exact
single-case selector boots run every focused case independently.

Adjacent coverage selects the four live consumers of the C callback tables:
``posix_timer_clock_state``, ``posix_cpu_timer_state``, ``timerfd_state``,
and ``alarmtimer_state``. Both Native adjacent and PREEMPT_RT with lockdep
adjacent configurations run those suites at SMP1 and SMP4.

Validation
----------

The final source-aligned matrices passed:

* All 13 ``LLVM=1 W=1`` build roles passed, covering the eight formal
  configurations (Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
  PREEMPT_RT with lockdep, and Production) plus five focused/adjacent roles.
  The RT configurations record ``CONFIG_PREEMPT_RT=y``,
  ``CONFIG_EXPERT=y``, and all four required lockdep options.
* The focused KUnit matrix started 14 kernels at SMP1 and SMP4, selected 106
  cases, passed 99, skipped seven expected SMP1 multi-CPU concurrency cases,
  and failed none. The eight exact selector boots all passed one selected
  case each.
* Native adjacent and PREEMPT_RT with lockdep adjacent each started eight
  kernels, selected 92 cases, passed all 92, and failed none. The RT matrix
  uses KVM and serializes its boots because the frozen
  ``alarmtimer_test_expiry`` case uses a one-millisecond boottime window and
  ``timerfd_test_periodic_rearm`` samples a two-millisecond periodic boundary.
  Two TCG attempts each exposed one contract-consistent boundary observation
  (a deadline already expired before start, or zero remaining time while the
  periodic callback sampled). Two consecutive KVM serial matrices passed all
  92 cases at both SMP settings.
* All 16 startup-only boots passed across the eight formal configurations at
  SMP1 and SMP4 and produced only the expected missing-root panic.
* Object and linked-disassembly ownership passed in all 13 roles: both public
  lifecycle entries remain GPL-only, nine entries remain unexported, Native
  direct roles define all 11 in Rust, and Fallback/C-only direct roles retain
  all 11 in C. The two `vmlinux`/`bzImage` relinks needed after safety-comment
  lint fixes kept every compared package object byte-identical.
* Helper/adapter net changes passed: Native replaces all 11 baseline C bodies
  with direct Rust definitions, retains exactly 27 helpers, preserves the
  original fallback region byte-for-byte, and adds no production tail-call
  adapter. Strict-frame checks passed 41 objects across 13 trees at 2048 or
  4096 bytes and restored identical configurations and object bytes.
* All 48 external-module probes passed their expected GPL, proprietary,
  unexported, layout, and ordinary-API link classes. All seven negative gates
  rejected wrong export, helper-count, helper-prefix, missing Fallback C,
  missing Native Rust definition, Fallback Rust leakage, and malformed
  records.
* Package rustfmt, Native and Production Clippy with byte-identical restore,
  and Native and Production rustdoc passed without diagnostics. Focused
  Sphinx produced exactly the two baseline-known cross-reference warnings
  and no warning in the package or its updated ledgers. Changed-hunk/new-file
  clang-format and diff whitespace passed. Strict checkpatch reported zero
  errors and zero checks, with only the repository's file-addition
  ``MAINTAINERS`` advisory although ``MAINTAINERS`` is updated. The signed
  commit's email format check is recorded before publication.

Review conditions
-----------------

* Reopen the direct-entry boundary if C retains any of the eleven selected
  bodies or a tail-call adapter, or if a retained helper chooses registration,
  zombie, ownership, permission, callback, rollback, or release policy.
* Reopen the lifecycle and publication boundary if registration exposes a
  device before its owner, unregistration publishes zombie state before
  excluding readers, open publishes a context before callback and device
  reference success, or release changes device-reference, callback, context,
  or file-private-data order.
* Reopen the descriptor boundary if dynamic clock lookup accepts a different
  file-open identity, omits strict timespec validation, changes write-mode
  positions, or releases the clock guard or file reference out of order.
* Reopen the inverse boundary if disabling the package changes the original
  C implementation, C-only loses any complete C entry, Rust compiles a
  selected entry into Fallback or C-only, or GPL-only metadata changes class.
* Reopen the concurrency boundary if open or file operations bypass the
  read-side zombie gate, unregistration permits a new reader after zombie
  publication, or a context or device reference can be released twice.

Risk
----

A layout or identity defect can select the wrong clock from an inode, accept
a non-clock file as a dynamic clock descriptor, or read a stale private-data
pointer. A lock or publication defect can remove the cdev before excluding
readers, publish zombie state too early, hold a guard across the wrong cleanup
step, or release the file reference before the clock callback completes.

A lifetime defect can leak a context, take a device reference on failed open,
free a context while its callback is active, invoke no paired driver release
callback after a post-open rollback, or double-put a registration or open
device reference. A dispatch defect can reverse write permission and strict
timespec validation, skip the zombie gate, truncate a callback result
incorrectly, choose a missing callback's error incorrectly, or release the
clock guard before callback completion.

An inverse or visibility defect can retain a public C adapter, let a helper
choose policy, expose an internal entry, helper, or control, change the two
GPL-only registration classes, lose the complete C fallback or C-only path,
or make Native and C behavior diverge.

Exit condition: The package exits only after all eleven direct entries,
exactly 27 justified helpers, complete C fallback and C-only implementations,
eight formal and five auxiliary builds, focused failure and concurrency
matrices, adjacent and PREEMPT_RT regression, SMP1 and SMP4 startup checks,
strict-frame restoration, linked layout and disassembly ownership,
external-module ABI checks, seven negative gates, lint, documentation, and
one signed-off commit published atomically to the package branch, ``master``,
and ``rs`` all pass. Stage C remains open for its remaining packages and
later integrated gate.
