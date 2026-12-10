.. SPDX-License-Identifier: GPL-2.0

Native splice and pipe-buffer state
===================================

Scope
-----

This package moves pipe-buffer publication, copied splice reads, actor
progress, vectored pipe writes, direct file splice, pipe-to-pipe movement,
file routing, file-range splice, and tee duplication into native Rust. It is
the third production package in Stage K of Wave 6.

The package adds ``CONFIG_RUST_SPLICE_PIPE_STATE`` as a Rust suboption. The
option depends on the native I/O iterator package. It defaults to enabled.
The complete C implementation remains available when the option is disabled
or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``splice_to_pipe()``.
* ``add_to_pipe()``.
* ``copy_splice_read()``.
* ``__splice_from_pipe()``.
* ``iter_file_splice_write()``.
* ``vfs_splice_read()``.
* ``splice_direct_to_actor()``.
* ``do_splice_direct()``.
* ``splice_file_range()``.
* ``splice_file_to_pipe()``.
* ``do_splice()``.
* ``do_tee()``.

Rust owns pipe occupancy transitions, pipe-buffer publication and release,
copied-page ownership, actor progress, retry and wakeup order, vectored writes,
private direct-pipe reuse, file-offset publication, nonblocking admission,
pipe linking, event notification, and failure recovery.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Pipe, pipe-buffer, splice descriptor, direct descriptor, file, iterator,
  buffer-vector, and page layouts.
* Pipe ring slot access, occupancy field access, locks, waits, and wakeups.
* Pipe-buffer confirmation, reference acquisition, release, and default
  operations.
* Pipe-double locking and current-task private-pipe storage.
* Page and buffer-vector allocation, bulk page allocation, and release.
* File mode checks, file callbacks, and synchronous kiocb initialization.
* Filesystem write-context operations and fsnotify access and modification.
* Signal delivery and scheduling progress.
* The complete C fallback.

The package uses 51 narrow C helpers. Each helper exposes one layout access,
lock or wait primitive, allocation operation, callback invocation, signal or
scheduler primitive, fsnotify operation, or descriptor operation. A helper
must not select the next production state-machine step or forward a production
entry to C.

Pipe publication and copied reads
---------------------------------

``splice_to_pipe()`` publishes a page-description array while the caller holds
the pipe lock. A pipe with no readers returns ``-EPIPE`` and releases every
descriptor entry. Otherwise, Rust fills available ring slots until the pipe is
full or the descriptor array is exhausted.

Each published slot receives the page, offset, length, private value, and
operations pointer from the descriptor. Rust updates the head after each slot
and releases every unpublished descriptor entry. A short publication returns
``-EAGAIN`` when no slot was available.

``add_to_pipe()`` transfers one prepared pipe buffer. Rust checks for a missing
reader and a full pipe before publication. Failure paths release the buffer.
Success transfers ownership to the selected ring slot.

``copy_splice_read()`` allocates null-initialized page and vector arrays and
then fills them with a bulk page allocation. The null initialization is
required because a bulk allocation can fill only the currently empty entries.
Rust copies the file read into those pages, preserves the synchronous file
position, releases unused pages, and publishes the successful prefix.

A read error of ``-EFAULT`` becomes ``-EAGAIN``. A short allocation releases
every page outside the successful prefix.

Actor and vectored-write progress
---------------------------------

``__splice_from_pipe()`` resets actor progress and advances a pipe under its
lock. Rust reports a signal, end-of-input, nonblocking failure, or a drained
buffer with no progress before it calls the actor.

For each confirmed buffer, the actor receives at most the published length and
the descriptor's remaining length. Rust advances the buffer offset, decrements
the buffer and descriptor lengths, and publishes the new file position. A fully
consumed buffer is released and the tail advances. Rust requests a writer
wakeup after a reader drains pipe data when writers are present.

``iter_file_splice_write()`` allocates one vector entry for each possible pipe
slot. Rust locks the pipe, advances the input state, and fills vectors from the
published ring. The output file's vectored-write callback runs without the pipe
lock. Rust then consumes the returned prefix, releases drained buffers, and
publishes the output position.

The vector is rebuilt if the pipe capacity grows. A failed allocation, failed
confirmation, or failed output write preserves the earlier successful count and
releases the vector and pipe lock.

Direct file splice
------------------

``splice_direct_to_actor()`` uses the task-private pipe or allocates a private
pipe. Rust preserves the caller's MORE flag, clears the input nonblocking flag,
reads one chunk at a time, and calls the direct actor after every read.

A failed actor restores the previous input position. A short actor restores the
position at the consumed prefix. A successful transfer publishes the input
position, releases a private pipe when required, clears the ring counters, and
marks the input file as accessed.

``do_splice_direct()`` selects the retained direct-file actor.
``splice_file_range()`` checks the retained write-start invariant, clamps the
range to the I/O iterator maximum, and selects the file-range actor.

Pipe linking, routing, and tee
------------------------------

``splice_file_to_pipe()`` locks the output pipe, waits for writable space,
performs the file splice read, unlocks the pipe, and wakes readers after a
successful publication.

``do_splice()`` validates input and output modes and routes the operation
between two pipes, a pipe and a file, or a file and a pipe. Rust preserves the
original offset restrictions, append rejection, nonblocking propagation, range
verification, and filesystem write context. A successful transfer publishes
fsnotify access and modification events.

Pipe-to-pipe movement uses ordered double locking. A full buffer moves without
another page reference. A partial buffer acquires a reference before
publication, clears gift and merge flags, and advances the input prefix. Rust
unlocks both pipes before it wakes affected readers and writers.

``do_tee()`` uses ordered double locking and duplicates pipe buffers without
consuming the input tail. A successful duplication wakes output readers and
publishes fsnotify access and modification events.

Failure behavior
----------------

The native test controls observe 65 state-machine stages. Each stage can
simulate an ``ENOMEM`` failure and record whether the production path reached
it.

Focused tests cover buffer addition, descriptor publication, actor progress,
copied reads, vectored writes, direct splice, file-range splice, routing, tee
duplication, a real allocation failure and retry, and four concurrent workers.

Focused tests
-------------

``CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST`` adds the ``splice_pipe_state`` suite.
The behavior cases run with the native Rust and C implementations.

The suite covers:

* Prepared-buffer addition and descriptor-array publication.
* Reader failure, full-pipe failure, and descriptor release.
* Actor partial progress, wakeup, and completion.
* Copied splice reads and page ownership.
* Vectored writes to a file callback.
* Direct file splice and bounded file-range splice.
* File routing and tee duplication.
* A real page-array allocation failure followed by a successful retry.
* Four concurrent splice workers.
* All 65 native stages and injected failures.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run ten
cases. Fallback and C-only configurations run nine behavior cases.

ABI behavior
------------

The 12 production entries keep their original export classes:

* Seven entries remain ordinary exports.
* ``splice_to_pipe()`` and ``vfs_splice_read()`` remain GPL-only.
* ``splice_file_to_pipe()``, ``do_splice()``, and ``do_tee()`` remain
  unexported.

The 51 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The automatic Rust GPL exporter skips all 12 production
entries so the retained C export annotations define the exact classes.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* The pipe, pipe-buffer, splice descriptor, file, iterator, vector, or page
  layout changes.
* Pipe occupancy, ring-slot ownership, lock order, wait order, or wakeup order
  changes.
* Page or vector allocation, bulk-page filling, page release, or pipe-buffer
  reference ownership changes.
* Actor confirmation, partial progress, short read, or direct-pipe reuse
  changes.
* File callback, filesystem write-context, signal, or fsnotify behavior
  changes.
* Pipe-to-pipe linking, tee duplication, offset restriction, or append
  rejection changes.
* A production entry changes export class.
* An unexported helper or test symbol becomes exported.
* A helper starts forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-11.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, adjacent,
  and Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT with lockdep passed ten cases on SMP1
  and ten cases on SMP4.
* Fallback and C-only passed nine behavior cases on SMP1 and nine behavior
  cases on SMP4.
* The adjacent upstream ``iov_iter`` suite passed 17 cases on SMP1 and 17 cases
  on SMP4.
* Production SMP1 and SMP4 loaded both ABI modules and completed the vfork
  probe with ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all 12 production entries.
  ``fs/splice.o`` retains the 51 helpers and has no package production body.
* A proprietary module imports the seven ordinary entries. A GPL module
  imports both GPL-only entries. Proprietary use of either GPL-only entry
  fails, and use of either unexported entry fails as undefined.
* The production image contains no package test object or test control.
* Reverse disassembly shows that native entries call narrow helpers and do not
  forward to a same-name C body.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, Sphinx, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks.
