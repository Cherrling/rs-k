.. SPDX-License-Identifier: GPL-2.0-only

Wave 5 request-queue entry state
================================

Scope
-----

This package moves request-queue drain and entry admission into native Rust.
It selects ``CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE`` and keeps the complete C
implementation available when the option is disabled.

The package covers queue drain start, usage-reference admission, and usage
reference release. The BIO-specific blocking fallback remains in C.

Direct entries
--------------

Rust directly defines ``blk_queue_start_drain()``, ``blk_queue_enter()``, and
``blk_queue_exit()``.

All three entries remain unexported. Native Rust provides the production
definitions, while fallback and C-only builds provide the original C
definitions.

Rust ownership
--------------

Rust owns drain result propagation, hardware-queue wake selection, wait-loop
state, NOWAIT error ordering, dying error ordering, usage-reference rollback,
lockdep publication, and usage-reference release.

C retains the ``request_queue`` layout, per-CPU references, the freeze mutex
and waitqueue, PM status, lockdep maps, hardware-queue wake primitives, BIO
error handling, and dispatch. The helper ABI is in
``include/linux/block-request-queue-state-rust.h``.

Failure behavior
----------------

A frozen queue rejects a NOWAIT entry with ``-EAGAIN``. A blocking entry waits
for the freeze to end unless the queue becomes dying, in which case it
returns ``-ENODEV``.

The focused KUnit can fail an entry after it acquires a usage reference.
Rust releases that reference and returns ``-EIO``. A second entry succeeds.

KUnit cases
-----------

The ``block_request_queue_state`` suite covers live entry and exit, nested
drain, NOWAIT rejection, dying rejection, freeze recovery, reference
rollback, and four concurrent workers.

Native, KASAN, and PREEMPT_RT with lockdep include the failure-recovery case.
Fallback and C-only run the behavior and concurrency cases.

Validation record
-----------------

Native, Fallback, C-only, KASAN, PREEMPT_RT with lockdep, and Production
passed ``W=1`` builds. The ten-boot matrix covered each configuration at SMP1
and SMP4. It passed 36 cases with no failures and no skips. A Native SMP4
adjacent boot passed four request-queue cases and ten BIO block lifecycle
cases.

Native, KASAN, PREEMPT_RT, and Production place all three direct entries in
``rust/kernel.o``. Fallback and C-only place all three entries in
``block/blk-core.o``. All three entries remain unexported and absent from
``Module.symvers``.

The Production SMP4 image loaded a proprietary module that imports the
existing ordinary ``blk_put_queue()`` entry. The module load status was zero.
The migrated internal entries remain unavailable to external modules.

The final Production disassembly shows the freeze result return, hardware
queue wake selection, wait loop, ``-EAGAIN`` NOWAIT return, ``-ENODEV`` dying
return, lockdep publication, and usage-reference release.

Clippy, Rustdoc, strict checkpatch, changed-line clang-format, Rust format
checks, Sphinx, and ``git diff --check`` passed.

Risk
----

A wrong wake decision can deadlock a frozen queue. Wrong error ordering can
convert a dying queue into a retry loop. A missing rollback leaks a usage
reference and prevents queue freeze completion. A wrong exit path can release
a queue reference while I/O is active.
