.. SPDX-License-Identifier: GPL-2.0

Wave 7 native socket receive-queue state
========================================

Scope
-----

This package moves socket receive-queue admission, filter-result
translation, backlog policy, queue insertion, queue purge, and skb
coalescing into Rust.
``CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE`` depends on ``RUST`` and is
enabled by default. Disabling the option restores complete C
implementations.
C-only builds disable every Rust migration option.

Rust directly defines these seven production entries:

* ``__sock_queue_rcv_skb()``
* ``sock_queue_rcv_skb_reason()``
* ``__sk_receive_skb()``
* ``skb_queue_purge_reason()``
* ``skb_queue_head()``
* ``skb_queue_tail()``
* ``skb_try_coalesce()``

All seven keep their existing ordinary exports.
The export declarations remain in ``net/core/sock.c`` and
``net/core/skbuff.c`` after the complete fallback definitions.

Rust owns receive-buffer admission, drop-reason translation, memory
accounting admission, pfmemalloc admission, lock selection, backlog
admission and rollback, socket reference completion, queue insertion and
purge order, and coalescing eligibility, data movement, page ownership,
accounting, and completion.

Retained helpers
----------------

The package adds 57 helpers in ``net/core/sock.c`` and
``net/core/skbuff.c`` under the
``rust_helper_socket_receive_queue_`` prefix.
All 57 remain unexported.
The header ``include/linux/socket-receive-queue-state-rust.h`` declares
the complete boundary.

The 28 helpers in ``net/core/sock.c`` retain socket receive state,
filter callbacks, locks, backlog operations, drops, and completion:

* ``rmem_alloc()``, ``rcvbuf()``, ``backlog_len()``, ``has_account()``,
  and ``forward_alloc()`` retain narrow socket accounting and limit
  values.
* ``skb_pfmemalloc()``, ``sock_dead()``, and ``sock_memalloc()`` retain
  three socket or skb truth values.
* ``drops_inc()``, ``trace_full()``, ``clear_dev()``, ``set_owner_r()``,
  ``force_dst()``, and ``set_dropcount()`` retain drop accounting,
  tracing, ownership assignment, and destination publication.
* ``backlog_insert()`` and ``backlog_len_add()`` retain the two backlog
  mutations.
* ``filter_reason()`` and ``filter_trim()`` retain the socket filter and
  trim callbacks.
* ``bh_lock_nested()``, ``bh_lock()``, ``bh_unlock()``,
  ``owned_by_user()``, ``lockdep_acquire()``, and
  ``lockdep_release()`` retain lock acquisition, observation, and
  lockdep annotations.
* ``backlog_rcv()``, ``drop()``, ``data_ready()``, and ``ref_drop()``
  retain callback dispatch, skb destruction, wake publication, and
  socket reference release.

The 29 helpers in ``net/core/skbuff.c`` retain queue, page, fragment,
and accounting primitives:

* ``empty_lockless()``, ``init()``, ``lock_irqsave()``,
  ``unlock_irqrestore()``, ``splice_init()``, ``dequeue_private()``,
  ``free()``, ``insert_tail()``, and ``insert_head()`` retain queue and
  list operations.
* ``cloned()``, ``pp_recycle()``, ``frags_readable()``, ``zcopy()``,
  ``tailroom()``, ``headlen()``, ``head_locked()``, ``shinfo()``,
  ``end_offset()``, and ``copy_bits()`` retain coalescing eligibility,
  layout access, and linear copying.
* ``put()``, ``head_page()``, ``page_address()``, ``fill_page_desc()``,
  ``pp_frag_ref()``, ``frag_ref()``, and ``copy_frags()`` retain data
  movement and page or fragment ownership.
* ``warn_delta()``, ``skb_aligned_size()``, and
  ``shinfo_aligned_size()`` retain the diagnostic and allocation-size
  observations.

Rust owns every admission, filter-result, lock-mode, backlog, rollback,
queue-order, purge-order, coalescing, page-transfer, and completion
decision.
C retains shared socket, skb, queue, page, fragment, and accounting
layouts.
C also retains the queue, page, fragment, memory-accounting, filter,
socket-lock, callback, tracing, and diagnostic primitives.
C does not forward any of the seven selected entries to Rust.

Rust ownership
--------------

Socket receive admission
------------------------

``__sock_queue_rcv_skb()`` first compares receive memory against the
receive-buffer limit.
A full socket records a drop and invokes the receive-queue trace before
it returns ``-ENOMEM``.

For an unaccounted socket, Rust accepts memory admission immediately.
For an accounted socket, Rust computes the byte amount beyond the
forward-allocation credit.
A non-positive amount needs no memory schedule.
Otherwise Rust invokes the direct Rust ``__sk_mem_schedule()`` entry and
accepts the nonzero success result.
A pfmemalloc skb can also pass memory admission.
Failed memory admission records a drop and returns ``-ENOBUFS``.

Rust clears the network device, assigns receive ownership, and forces
the destination before it enters the receive-queue lock.
Under that lock, Rust copies the drop count, inserts the skb at the
tail, and releases the lock.
An undead socket then receives its data-ready callback.

``sock_queue_rcv_skb_reason()`` invokes the socket filter first.
A filter drop returns its reason without changing the receive queue.
Accepted skbs call the direct Rust receive entry.
Rust translates ``-ENOMEM`` to the receive-buffer reason,
``-ENOBUFS`` to the protocol-memory reason, and every other result to no
drop.

Receive and backlog policy
--------------------------

``__sk_receive_skb()`` invokes the trim-aware filter callback.
A filter drop destroys the skb and consumes the socket reference when
``refcounted`` is true.
Accepted skbs clear the device before Rust evaluates the combined
backlog and receive-memory limit.
A full combined limit follows the same drop and completion path with the
receive-buffer reason.

Rust chooses the nested or ordinary bottom-half socket lock from the
supplied ``nested`` value.
When user code does not own the socket, Rust annotates the lockdep
trylock state, invokes the backlog receive callback, and releases the
annotation.
When user code owns the socket, Rust treats queue fullness and
pfmemalloc eligibility as admission decisions.
It forces the destination, inserts the skb into the backlog, and adds
the skb size to the backlog length.

Backlog admission failure releases the socket lock.
``-ENOMEM`` selects the pfmemalloc drop reason and ``-ENOBUFS`` selects
the backlog drop reason.
Rust records the drop, destroys the skb, and consumes a supplied socket
reference in the same order on every rejection path.
Successful callback and backlog paths release the lock and reference
before they return ``NET_RX_SUCCESS``.

Queue purge and insertion
-------------------------

``skb_queue_purge_reason()`` checks an empty queue without a lock before
it initializes temporary storage.
Rust locks the original queue, splices it into temporary storage, and
unlocks the original queue before destruction begins.
It then dequeues each skb, destroys it with the supplied reason, and
repeats until the temporary queue is empty.
This publication order prevents a long free sequence from holding the
original queue lock.

``skb_queue_head()`` and ``skb_queue_tail()`` use the shared insertion
policy.
Rust acquires the queue lock, selects one retained head or tail
primitive, releases the lock, and completes only after the insertion.

Skb coalescing
--------------

``skb_try_coalesce()`` publishes a false stolen-fragment result before
admission and failure returns.
Rust rejects a cloned destination, a page-pool recycling mismatch, or a
fragment-readability mismatch before it changes ownership or accounting.

When the source skb has readable linear data and that data fits in
destination tailroom, Rust copies the data into the destination linear
area and reports zero truesize change.
Rust rejects a source or destination frag list and zero-copy state before
it transfers fragments.

For a source with a linear head, Rust checks the combined fragment count
and the source head-lock state.
It converts the source head page into one destination fragment, marks
that source head as stolen, and computes the source allocation retained
by the destination.
For a fragment-only source, Rust computes the retained allocation from
the end offset and both aligned allocation prefixes.

Rust then copies the source fragment list, updates destination fragment
count, propagates the shared-fragment flag, clears source fragments when
the source is not cloned, and retains page-pool references when the
source requests them.
Finally Rust adds the computed truesize delta, source length, and
fragment data length to the destination before it reports success.
The direct entry owns the final publication of the stolen flag, delta,
and successful coalescing state.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations
of all seven selected entries.
The 57 helpers are absent from those C objects.
C-only has no Rust migration object.
All seven ordinary export declarations remain in the C integration
sources.
All 57 helpers, eight native test controls, and package KUnit symbols
remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds ten common KUnit cases in
``lib/tests/socket_receive_queue_state_kunit.c``.
They run with the Rust implementation and every complete C
implementation:

* Direct and reasonful receive insertion, receive-buffer rejection,
  ownership, accounting, and data-ready publication.
* Protocol-memory admission failure, rollback, and reason translation.
* Immediate backlog callback, owned-socket backlog insertion, backlog
  limit rejection, and pfmemalloc handling.
* Head and tail insertion order.
* Empty and populated queue purge order with destructor completion.
* Linear coalescing and unchanged destination truesize.
* Stolen-head coalescing and destination fragment publication.
* Fragment-list coalescing, reference retention, and accounting delta.
* Clone, page-pool, unreadable frag, frag-list, zero-copy, body-fit, and
  fragment-count coalescing rejections.
* Four coordinated workers that repeat insertion and purge cycles.

The three native-only cases cover:

* Direct observation of all seven entries through entry, progress,
  rollback, and completion stages.
* Entry and progress failure injection for all seven entries, rollback
  to live state, and a further purge guard that leaves a populated queue
  intact.
* Retained receive, reason, queue, insertion, purge, and coalescing trace
  order for successful and failure paths.

Failure injection covers entry and progress only.
The test constructor and per-entry, failure, order, and completion
helpers use ``noinline_for_stack``.
This keeps each KASAN-expanded package test frame below the 2048-byte
limit without a package-specific compiler exemption.

Rust adds eight focused KUnit controls with the prefix
``rust_socket_receive_queue_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and
  ``trace_at()`` report injected outcomes, stage counts, and operation
  order.

These controls live outside the 57 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/socket_receive_queue_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 13-case
suite at SMP1 and SMP4.
The eight starts select 104 cases.
Every selected case passes without a failure, skip, or runtime
diagnostic.
KCSAN runs with ``nohz=off``.

Temporary fallback, C-only, and non-direct KASAN test configurations pass
the ten common cases at SMP1 and SMP4.
The six starts select 60 cases.
Every selected case passes without a failure, skip, or runtime
diagnostic.
The final fallback, non-direct KASAN, and C-only configurations restore
KUnit to disabled.

An adjacent Native tree enables the current package, 13 selected socket,
SKB, TCP, UDP, and netlink suites, and KUnit's full filter.
The final adjacent image number is 28.
The final SMP4 start displays 34 visible suites, reports pass totals for
23 suites, and contains 583 passing case instances.
Every case passes without a failure, skip, or runtime diagnostic.
The final run uses ``kunit.filter_glob=*`` with ``kunit.autorun=1``.

Build, object, and export evidence
----------------------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT, and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final formatted-source image numbers are Native 6, fallback 15,
C-only 14, KASAN 16, KASAN Native 11, KCSAN 13, PREEMPT_RT 12, and
Production 8.
The final formatted-source KUnit image numbers for the temporary fallback,
C-only, and non-direct KASAN test trees are 15, 14, and 15.
All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

The final KASAN full-image links use a documented 4096-byte compatibility
threshold for unrelated existing frames.
The package KUnit test frames use no package-specific compiler exemption.
KASAN and KASAN Native separately rebuild the package Rust and C objects
and present KUnit object under the normal 2048-byte limit.
Every rebuilt object matches its saved final formatted-source image
object byte for byte.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects
define all seven direct entries.
Their C ``net/core/sock.o`` and ``net/core/skbuff.o`` objects define none
of the entries and retain exactly 57 package helpers, 28 in the first
object and 29 in the second.
Fallback, non-direct KASAN, and C-only C objects retain all seven
complete implementations and define no package helpers.
C-only has no Rust migration object.
The final object audit covers eight classes and 56 entry instances with
no failure.
The final KUnit isolation audit finds the exact eight Rust controls and
one ``lib/tests/socket_receive_queue_state_kunit.o`` object only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control
or KUnit object.

Each final ``vmlinux.symvers`` retains ordinary exports for all seven
entries.
The Production ``Module.symvers`` generated by the final module build
retains the same seven ordinary exports.
All 57 helpers and eight Rust controls receive no export.
Four external-module probes run against final Production.
The GPL and proprietary probes resolve all seven ordinary symbols and
build.
The helper probe references all 57 helpers.
Modpost reports 10 unresolved symbols and suppresses 47 more before it
rejects the module.
The control probe explicitly enables the control declarations while it
links against the final Production symbol set.
It references the eight Rust controls.
Modpost reports eight unresolved symbols before it rejects the module.

Final disassembly contains one non-empty body for each direct entry in
every configuration class.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 1540, 666, 686, 3016, 2762, 1540, 1537, and 481
instructions across their seven direct entries.
All 56 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native focused and complete Production Clippy pass without lint
diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
The remaining focused Sphinx warnings are existing references in
``Documentation/rust/index.rst`` and
``Documentation/rust/quick-start.rst``.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or
checks after the documented ignores for new-file paths and required
multi-line call opening lines.
The package gate passes every source, configuration, build, object,
helper, export, KUnit-isolation, documentation, startup, and symbol
check.
Its only remaining failures are the intentional absence of the Stage I
gate document and Stage I package-order entry.
Seven negative records fail for wrong export class, wrong helper count,
wrong helper prefix, a Fallback Rust definition, missing Fallback C
definitions, a missing Native Rust definition, and malformed JSON.

Risk
----

An admission defect can accept a full receive queue, skip a drop count,
misclassify protocol-memory or pfmemalloc rejection, charge an
unaccounted socket, or return a wrong drop reason.

A receive-path defect can call the filter twice, choose the wrong socket
lock, add a backlog item before admission, omit lock release, leak or
release a socket reference twice, or fail to destroy a rejected skb.

A backlog defect can exceed the combined limit, admit pfmemalloc on a
non-memalloc socket, force the destination before rejection, fail to add
the backlog length, or leave the socket locked on rollback.

A purge defect can free under the original queue lock, lose or duplicate
an skb, stop before the temporary queue is empty, or use the wrong drop
reason.

An insertion defect can acquire the lock after mutation, insert at the
wrong end, release before mutation completes, or publish completion after
rollback.

A coalescing defect can accept a clone or incompatible page-pool state,
copy a zero-copy or unreadable skb, overrun tailroom or fragment capacity,
steal a locked head, lose a page or fragment reference, propagate the
shared flag too late, clear fragments on a cloned source, compute the
wrong truesize delta, or report success before updating destination
state.

A helper or fallback defect can own a final decision in C, hide an entry
body, duplicate ownership, change an export class, expose a helper or
test control, or move a Rust policy into a retained primitive.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, helper, helper prefix, KUnit control, or export
  class changes.
* A socket, skb, queue, page, fragment, memory-accounting, filter, lock,
  callback, drop, or shared layout changes.
* Receive admission, filter translation, lock selection, backlog
  admission, rollback, socket reference completion, insertion, purge,
  coalescing, page transfer, or truesize accounting changes.
* A retained socket, queue, page, fragment, memory, lock, callback, drop,
  trace, or fallback primitive changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout,
memory-accounting primitive, queue or list operation, lock primitive,
callback, drop, trace, page or fragment transfer, or fallback body
without an opaque projection or unguarded shared access.

This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT,
and Production directly define all seven entries, preserve all seven
ordinary export classes, and retain all 57 helpers and eight controls
unexported.

All five native classes retain exactly 57 helpers in C.
Fallback, non-direct KASAN, and C-only retain complete implementations.
The package passes the symbol, disassembly, ABI, focused, adjacent,
documentation, lint, startup, byte-comparison, negative-record, and
package gates.
