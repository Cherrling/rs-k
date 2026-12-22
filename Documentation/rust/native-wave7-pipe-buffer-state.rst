.. SPDX-License-Identifier: GPL-2.0

Wave 7 native pipe-buffer state
===============================

Scope
-----

This package closes pipe-buffer ownership, anonymous and FIFO pipe I/O,
quota accounting, allocation, ring resizing, size control, file lookup, and
final release.
``CONFIG_RUST_PIPE_BUFFER_STATE`` depends on ``RUST`` and
``RUST_SPLICE_PIPE_STATE``.
It selects direct Rust definitions for 19 production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 19 production entries:

* ``generic_pipe_buf_try_steal()``
* ``generic_pipe_buf_get()``
* ``generic_pipe_buf_release()``
* ``anon_pipe_buf_try_steal()``
* ``anon_pipe_buf_release()``
* ``account_pipe_buffers()``
* ``too_many_pipe_buffers_soft()``
* ``too_many_pipe_buffers_hard()``
* ``pipe_is_unprivileged_user()``
* ``alloc_pipe_info()``
* ``free_pipe_info()``
* ``round_pipe_size()``
* ``pipe_resize_ring()``
* ``get_pipe_info()``
* ``pipe_fcntl()``
* ``anon_pipe_read()``
* ``anon_pipe_write()``
* ``fifo_pipe_read()``
* ``fifo_pipe_write()``

The three generic pipe-buffer entries keep their existing ordinary export
class through ``rust_non_gpl_exports`` and the retained C export metadata.
The other 16 entries remain unexported.
The 36 unconditional helpers, the conditional watchqueue helper, eight native
test controls, and KUnit object symbols receive no module export.

Rust ownership
--------------

Rust owns generic and anonymous page reference, steal, lock, pool fill, trim,
and release decisions.
Rust owns user accounting, quota selection and rollback, capability decisions,
pipe allocation and initialization order, ring resize and publication order,
pipe lookup, ``fcntl`` size control, and final teardown.
Rust also owns anonymous read and write state, buffer merge and packet
decisions, page preallocation, watchqueue loss and splice rejection, wait and
wake order, signal and asynchronous notification order, and FIFO timestamp
conversion.

C retains pipe, buffer, user, file, iterator, waitqueue, mutex, preallocation,
page, watchqueue, and operation layouts.
C also retains page and ring allocation, copy, page lock and memory-control
primitives, waitqueue and wake primitives, signal and asynchronous helpers,
watchqueue helpers, filesystem write-context primitives, and the complete
original implementations.
C does not forward any of the 19 selected entries to Rust.

Generic and anonymous buffer ownership
--------------------------------------

``generic_pipe_buf_get()`` attempts to acquire one page reference through the
retained page primitive.
``generic_pipe_buf_try_steal()`` succeeds only when the page has one reference
and locks that page before returning ownership.
``generic_pipe_buf_release()`` drops one owned page reference.

``anon_pipe_buf_try_steal()`` rejects pages that do not have one reference.
For a unique page, Rust first uncharges memory-control ownership, then sets
the page locked bit through the folio primitive.
Rust returns the page only after both retained operations run.

``anon_pipe_buf_release()`` returns a uniquely owned page to the pipe's
preallocation pool when the pool has space.
Rust retains the page in the pool or drops it outside the pool.
Rust owns the pool population and trimming order, including the cap imposed by
the original read and write paths.

Accounting, limits, and allocation
-----------------------------------

``account_pipe_buffers()`` applies the original atomic delta to the user's
pipe-buffer count and returns the resulting count.
The soft and hard limit entries compare a nonzero configured limit against the
supplied user count.
``pipe_is_unprivileged_user()`` requires the current task to lack both the
resource and administrative capabilities.

``alloc_pipe_info()`` first acquires the current user reference and snapshots
the maximum pipe size.
Rust requests a zeroed retained pipe object with accounted kernel allocation.
If the pipe cannot hold its default ring and the task cannot overcommit, Rust
reduces the ring budget to the retained maximum.

Rust charges the selected ring size before allocating the ring.
An unprivileged user above the soft limit is reduced to the retained minimum.
An unprivileged user above the hard limit is released completely and fails.
Ring allocation failure releases both the accounting charge and the allocated
object and user reference.

After ring allocation, Rust initializes both waitqueues, publishes the ring
and user fields, and initializes the retained mutex in order.
Rust returns failure before exposing an uninitialized pipe.
Failure injection at entry or progress rolls back before allocation or live
side effects.

Rust owns successful publication only after every retained initializer runs.

Resizing, size control, and lookup
-----------------------------------

``round_pipe_size()`` rejects a size above the retained limit, rounds below
page size to one page, and otherwise selects the next power of two.

``pipe_resize_ring()`` allocates a temporary ring before taking the retained
waitqueue spinlock.
Rust rejects sizes outside the retained index type, releases the allocation
and lock on insufficient ring capacity, and copies wrapped occupied buffers in
their original order.
Rust frees the old ring, publishes the new ring and head and tail, updates
accounted use, releases the lock, and wakes writers in the original order.
An error retains the old ring and rolls back the entry.

``get_pipe_info()`` obtains the file private pipe, validates pipe file
identity, and rejects watchqueue pipes for splice when requested.
``pipe_fcntl()`` obtains the live pipe, takes its mutex, and selects size read
or resize behavior.
Rust rejects watchqueue resizing, checks maximum size and quota, rolls back
accounting on resize failure, and returns the retained byte or error
conversion.

Anonymous and FIFO I/O
----------------------

``anon_pipe_read()`` acquires the pipe as the producer publishes it.
Rust reads the watchqueue loss notice before ordinary buffers, confirms and
copies each buffer, releases consumed pages, publishes tail after release, and
trims surplus pool entries after unlocking.
Rust wakes the writer when consumption creates room, wakes the next reader
when incomplete consumption can continue, and dispatches asynchronous readers
after tail publication.

Rust preserves blocking, ``O_NONBLOCK`` and ``IOCB_NOWAIT`` selection,
restart and signal decisions, reader and writer counts, and zero-length read
behavior.

``anon_pipe_write()`` rejects watchqueue pipes, preallocates and fills pages
under retained serialization, merges into mergeable buffers, and creates
separate packet buffers when requested.
Rust copies input, publishes the new buffer and head, trims and unlocks the
pool, wakes readers, dispatches asynchronous writers, updates file access
state, and converts signal and error results.
Entry or progress failure returns retained ``ENOMEM`` before dereferencing its
inputs or changing the pipe.

``fifo_pipe_read()`` delegates to the anonymous read state and updates file
access state only after a positive result.
``fifo_pipe_write()`` delegates to the anonymous write state.
After a positive result, Rust attempts the retained filesystem write context,
updates file time when that context is held, and releases the matching
context.
Rust returns any timestamp error instead of the anonymous write result.

Final release
-------------

``free_pipe_info()`` clears the live watchqueue, releases the pipe's final
quota accounting and user reference, releases every published ring buffer
through its operation callback, drops the remaining watchqueue reference, and
releases every retained page in the preallocation pool.
Rust then frees the ring and pipe allocations in that order.
No page, quota, user, buffer, or watchqueue owner remains after completion.

Retained C helpers and fallback
-------------------------------

The package adds 36 unconditional helpers in ``fs/pipe.c`` under the
``rust_helper_pipe_`` prefix.
The header ``include/linux/pipe-buffer-state-rust.h`` declares the complete
unconditional boundary.

Twelve helpers retain allocation and accounting primitives:

* ``alloc_info()`` and ``free_info()`` retain pipe-object allocation.
* ``alloc_bufs()`` and ``free_bufs()`` retain ring allocation.
* ``current_user()``, ``put_user()``, and ``account_user()`` retain current
  user ownership and atomic pipe-buffer accounting.
* ``max_size()``, ``soft_limit()``, and ``hard_limit()`` retain synchronized
  limit reads.
* ``can_overcommit()`` and ``can_admin()`` retain capability checks.

Ten helpers retain pipe observation and serialization primitives:

* ``init_rd_wait()``, ``init_wr_wait()``, and ``init_mutex()`` initialize
  retained waitqueue and mutex storage.
* ``read_head_acquire()`` and ``read_head_tail_once()`` retain the original
  buffer publication and index reads.
* ``read_readers_once()``, ``read_writers_once()``, and
  ``read_max_usage_once()`` retain synchronized pipe counters.
* ``lock_rd_wait()`` and ``unlock_rd_wait()`` retain the original ring and
  watchqueue publication lock.

Eleven helpers retain page and copy primitives:

* ``alloc_page()``, ``put_page()``, and ``page_count()`` retain page lifetime
  primitives.
* ``try_get_page()``, ``lock_page()``, and ``set_page_locked()`` retain page
  reference and lock transitions.
* ``memcg_uncharge_page()`` retains the memory-control transition.
* ``copy_page_from_iter()`` and ``copy_page_to_iter()`` retain page copy.
* ``copy_to_iter()`` and ``iov_count()`` retain byte and iterator copy.

Three helpers retain callback, file, and filesystem-write primitives:

* ``anon_buf_ops()`` returns the retained anonymous operation table.
* ``file_is_pipe()`` checks the retained file operation identity.
* ``file_start_write_trylock()`` retains the FIFO timestamp write context.

The conditional ``make_loss_notice()`` helper is present only with
``CONFIG_WATCH_QUEUE``.
The conditional declaration is in
``include/linux/pipe-watch-queue-state-rust.h``.
It is the 37th package helper in that diagnostic configuration.

The package reuses the earlier splice-pipe helpers for head, tail, slot,
buffer release, buffer confirmation, signal, access, and write-context end
operations.
It also reuses retained waitqueue, asynchronous, and watchqueue interfaces.
Those interfaces are outside the 36 unconditional package helpers.
No new helper chooses a policy, allocation, accounting, loop, copy, shrink,
resize, merge, packet, wake, fasync, signal, timestamp, watchqueue, teardown,
or completion decision.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all 19 entries.
The 36 package helpers are absent from those C objects.
C-only has no Rust migration object.
The existing ordinary export metadata for the three generic entries remains
in ``fs/pipe.c``.
All production helpers, eight package test controls, and package KUnit symbols
remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds eight common KUnit cases in
``lib/tests/pipe_buffer_state_kunit.c``.
They run with the native Rust implementation and every complete C
implementation:

* Pipe allocation, initialization, lookup, size read and write, rounding, and
  freeing.
* Buffer merge across repeated writes and consumption through anonymous read.
* Packet buffer separation and one-packet consumption through ``O_DIRECT``.
* Wrapped ring copying, successful resize, and busy-resize preservation.
* Generic reference, steal, release, anonymous pool return, and anonymous
  steal.
* User accounting, soft and hard limits, and capability classification.
* FIFO read and write wrappers using retained filesystem behavior.
* Four coordinated writers filling a shared pipe before one complete read.

The three native-only cases cover:

* Direct observation of all 19 entries through entry, progress, and completion
  stages, including retained allocation, copy, publication, wake, and resize
  trace order.
* A complete 19-entry by two-stage failure matrix.
  Each entry or progress injection consumes the injection, records rollback,
  suppresses completion, and returns before live input dereference or side
  effects.
* Retained ordering from allocation through write, ring resize, count
  observation, and teardown.

Failure injection covers entry and progress only.
Rust adds eight focused KUnit controls with the prefix
``rust_pipe_buffer_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated entry and failure observation.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and trace order.

These controls live outside the 36 production helpers and are absent from the
final Production, Fallback, non-direct KASAN, and C-only builds.
The KUnit object is ``lib/tests/pipe_buffer_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

The suite uses real pipe rings, accounted pages, page locks, waitqueues,
mutexes, preallocation pools, FIFO files, four kthread workers, and real
data-copy paths.
The matrix covers allocation and teardown, ring publication, quotas, read
and write ordering, merge, packet separation, FIFO behavior, failure recovery,
rollback, operation order, KASAN, KCSAN, PREEMPT_RT with lockdep, and full
startup.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 11-case
suite at SMP1 and SMP4.
The eight starts select 88 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.
Native also passes six consecutive final-source SMP4 stress starts with 66
selected cases.

Temporary Fallback, C-only, and non-direct KASAN configurations pass the eight
common cases at SMP1 and SMP4.
The six starts select 48 cases.
Every case passes without a failure, skip, or runtime diagnostic.
The final Fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

A ``CONFIG_WATCH_QUEUE=y`` diagnostic Native build passes the 11-case focused
SMP4 run and retains 37 package helpers, including
``rust_helper_pipe_make_loss_notice()``.

An adjacent Native tree enables the current package and existing filesystem,
lock, namespace, signal, VFS, inode, dentry, superblock, and eventpoll suites.
Twenty-one categorized SMP4 starts cover 21 suites and 182 case instances.
Every selected case passes without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final KUnit-enabled build image numbers are Native 65, KASAN Native 45,
KCSAN 46, and PREEMPT_RT 43.
The final KUnit-disabled startup image numbers are Native
64, Fallback 42, C-only 38, KASAN 37, KASAN Native 44, KCSAN 45,
PREEMPT_RT 42, and Production 29.
Every startup check uses the final package-disabled configuration and reaches
exactly one expected missing-root panic without another runtime diagnostic.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 19 entries.
Their C ``fs/pipe.o`` objects define none of the entries and retain exactly
36 package helpers.
Fallback and non-direct KASAN C objects retain all 19 complete
implementations and define no package helpers.
C-only retains all 19 complete implementations and no package helpers and has
no Rust migration object.
The final object audit covers eight classes and 152 entry instances.

The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/pipe_buffer_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the linked object.

KASAN full-image links use the documented compatibility threshold because
unrelated existing ``vfs_coredump()`` and ``ethtool_cmis_fw_update()`` frames
exceed the normal limit.
KASAN and KASAN Native separately rebuild the package Rust, C, and KUnit
objects under the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

The final ``vmlinux.symvers`` and ``Module.symvers`` sets retain ordinary
exports for ``generic_pipe_buf_try_steal()``, ``generic_pipe_buf_get()``, and
``generic_pipe_buf_release()``.
The 16 unexported entries, 36 production helpers, and eight test controls
receive no export.
Five external-module probes run against final Production.
The GPL and proprietary probes resolve all three ordinary entries and build.
The unexported-entry probe is rejected for all 16 non-exported symbols.
The helper probe references all 36 helpers and is rejected by modpost.
The control probe references all eight native controls and is rejected by
modpost.

Final disassembly contains one non-empty body for each entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 1128, 1231, 1256, 3315, 1697, 1128, 1116, and
489 instructions across their 19 entries.
All 152 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Changed-hunk ``clang-format`` and direct checks on the new C header and KUnit
source pass.
Native focused Clippy and complete Production Clippy pass without lint
diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch checkpatch reports no errors, warnings, or checks.

Risk: A pipe-buffer defect can lose a page reference, steal a shared or
charged page, lock the wrong page, return a page to the wrong pool, or leak a
retained page. An accounting defect can publish the wrong user or ring charge,
reject a privileged caller, allow an unprivileged caller above a limit, or
leave quota charged after failure. An allocation defect can expose a
half-initialized pipe, leak the ring, object, or user reference, or free shared
storage. A resizing defect can write outside the copied range, reverse wrapped
order, publish a partial ring, fail to roll back quota, or wake with the wrong
serialization state. A read or write defect can merge a packet, reverse buffer
publication and tail release, block after data is available, lose a wake or
signal, dispatch asynchronous I/O in the wrong order, or expose a freed page.
A lookup or ``fcntl`` defect can accept a non-pipe, splice a watchqueue pipe,
or apply a size without its quota and capacity checks. A FIFO defect can
update file time without the write context or after a failed operation. A
free defect can release a ring, page, user, buffer, or watchqueue owner twice
or free storage before its final user, callback, or watchqueue owner leaves.
A helper or fallback defect can hide an entry body, duplicate ownership, leak
an export, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, conditional helper, or
  export class changes.
* Pipe, buffer, user, file, iterator, waitqueue, mutex, preallocation, page,
  watchqueue, or operation layouts change.
* Allocation, accounting, quota, capability, ring copy, publication, resize,
  ``fcntl``, merge, packet, wait, wake, fasync, signal, FIFO timestamp,
  watchqueue, or final-release policy changes.
* A retained splice, waitqueue, asynchronous, filesystem, or fallback boundary
  changes.
* Native, fallback, KUnit, adjacent, watchqueue, diagnostic, startup, ABI,
  object, disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, operation,
lock, waitqueue, page, memory-control, filesystem, watchqueue, callback, or
fallback body without an opaque projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 19 entries, preserve the export classes, keep
the 36 unconditional helpers and conditional watchqueue helper, retain
complete Fallback, non-direct KASAN, and C-only implementations, and pass the
symbol, disassembly, ABI, focused, adjacent, diagnostic, documentation, lint,
and startup gates.
