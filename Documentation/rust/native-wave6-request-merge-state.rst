.. SPDX-License-Identifier: GPL-2.0

Native request merge state
==========================

Scope
-----

This package moves request merge qualification and transition selection into
native Rust. It is the fourth package in Stage L of Wave 6.

The package adds ``CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE`` as a Rust suboption.
The option depends on the Rust and block layers. The complete C implementation
remains available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``blk_rq_merge_ok()``.
* ``blk_try_merge()``.
* ``elv_bio_merge_ok()``.
* ``elv_merge()``.
* ``blk_attempt_plug_merge()``.
* ``blk_bio_list_merge()``.
* ``blk_mq_sched_try_merge()``.

Rust owns request and BIO eligibility, merge type selection, elevator one-hit
and hash order, plug-list scans, software-queue scans, scheduler merge
dispatch, and the merge transition decision.

C retains request and BIO layouts, cgroup, integrity, crypto, and atomic-write
checks, physical BIO merge operations, request-list storage, elevator callbacks
and hash lookup, tracing, statistics, and the complete C fallback.

The package uses 27 narrow C helpers. Each helper exposes one layout access,
compatibility check, linked-list operation, queue flag, callback, hash lookup,
physical merge operation, or error conversion. A helper must not choose a
merge type, scan a list for a merge site, or forward a production entry to C.

Eligibility and merge type
--------------------------

Rust checks request and BIO merge enablement. It requires equal operations. It
then applies cgroup, integrity, crypto, write hint, write stream, I/O priority,
and atomic-write compatibility.

Rust selects discard merge before sector adjacency. A request end equal to the
BIO sector produces a back merge. A request start equal to the sector before
the BIO produces a front merge. The sector arithmetic retains unsigned wrap
behavior.

Elevator order
--------------

Rust rejects merges when the queue disables all merges or the BIO is not
mergeable. It tries the one-hit cache first. A successful merge type publishes
the cached request and returns that type.

When extended merges are enabled, Rust next checks the elevator hash. A valid
hash request produces a discard or back merge. If neither cache path succeeds,
Rust calls the retained elevator request callback.

Plug and list scans
-------------------

Rust checks the current task plug. It tries the tail request first. When the
plug can contain multiple queues, Rust scans the plug list and stops at the
first request for the selected queue.

Rust scans up to eight requests in reverse software-queue order. It continues
after a request that cannot merge. It returns immediately after a physical
merge or a failed compatible merge attempt.

Scheduler dispatch
------------------

Rust uses the elevator decision to select a request. Back and front merges then
pass through the scheduler compatibility callback and the retained physical
BIO merge operation. Rust publishes the adjacent request result when the
scheduler combines requests.

A discard merge uses the retained physical discard merge operation. A rejected
scheduler merge returns false without publishing a merged request.

Failure behavior
----------------

The native test controls observe seven production stages. The stages cover
eligibility, merge type, elevator eligibility, elevator selection, plug scan,
list scan, and scheduler dispatch.

Each stage can simulate one failure. The suite checks the failure result and
the failure count. It also checks that every production entry records its
stage. Native controls remain unexported.

Focused tests
-------------

``CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST`` adds the
``request_merge_state`` suite. The behavior cases run with either the C or
Rust implementation.

The suite covers:

* Request and BIO eligibility, including operation, write hint, and atomic
  write rejection.
* Back, front, discard, and absent merge types.
* Elevator eligibility and one-hit, callback, and disabled merge order.
* Plug scan and physical back merge.
* Software request-list scan and physical back merge.
* Scheduler front merge and adjacent request publication.
* Four concurrent workers with 256 merge-type iterations each.
* Native failure injection and stage observation.

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations run 10 cases.
Fallback and C-only configurations run eight behavior cases.

SMP4 passes the adjacent ``bio_block_lifecycle``, ``bio_request_state``,
``bio_vector_state``, ``bio_split_state``, ``bio_integrity_state``, and
``request_merge_state`` suites with 10, 5, 8, 11, 10, and 10 cases. SMP1
passes the same suites, with one design skip in ``bio_request_state``.

ABI behavior
------------

The seven production entries keep these export classes:

* ``elv_bio_merge_ok()`` remains an ordinary export.
* ``blk_bio_list_merge()`` and ``blk_mq_sched_try_merge()`` remain GPL-only
  exports.
* The remaining four entries remain unexported.

The 27 helpers, five Rust test controls, and KUnit suite remain unexported. The
automatic Rust exporter skips all production entries so the retained C export
annotations define the exact classes.

Review conditions
-----------------

Reopen the package if any of these conditions changes:

* The request, BIO, queue, elevator, plug, or list layout changes.
* Eligibility checks, operation equality, or write metadata checks change.
* Discard, sector, front, or back merge selection changes.
* Elevator cache order, hash order, callback order, or queue flags change.
* Plug scan order, multi-queue condition, or eight-entry list limit changes.
* Scheduler callback order, adjacent request publication, or discard handling
  changes.
* A production entry changes export class or module restriction.
* An unexported helper or test control becomes exported.
* A helper starts selecting merge state or forwarding a production entry to C.

Validation record
-----------------

The package passed the following validation on 2026-12-12.

* Native, Fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and
  Production passed ``LLVM=1 W=1`` builds.
* Native, KASAN, KCSAN, and PREEMPT_RT passed ten focused cases on SMP1 and
  SMP4. Fallback and C-only passed eight behavior cases on SMP1 and SMP4.
* Diagnostic runs reported no KASAN, KCSAN, lockdep, RCU, or atomic-sleep
  failure for the package.
* The adjacent BIO lifecycle, request-state, vector, split, integrity, and
  request-merge suites passed on SMP1 and SMP4.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Production ``rust/kernel.o`` defines all seven production entries.
* Production ``Module.symvers`` preserves the one ordinary, two GPL-only, and
  four unexported classifications.
* The Production image contains no package test object or test control.
* Ordinary and GPL modules load all exported entries. A negative module
  selects all four unexported entries and fails at modpost.
* Rustfmt, Clippy, Rustdoc, changed-line clang-format, and
  ``git diff --check`` pass. Strict checkpatch reports zero errors, warnings,
  and checks. ``MAINTAINERS`` covers the new files.
