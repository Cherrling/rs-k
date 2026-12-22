.. SPDX-License-Identifier: GPL-2.0

Wave 7 stage H gate
===================

Scope
-----

Stage H closes superblock synchronization, inode cache shrink, filesystem
notification groups, pipe buffers, filesystem context, and poll/select state.

The stage contains six mandatory production packages.
Each package directly defines its selected production entries in Rust and
retains complete C fallback and C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - H1
     - ``superblock-sync-state``
     - ``9f9415309fa6``
   * - H2
     - ``inode-shrink-state``
     - ``7ebd9f94c52e``
   * - H3
     - ``fsnotify-group-state``
     - ``22114a698376``
   * - H4
     - ``pipe-buffer-state``
     - ``7f7ef4fb9fa8``
   * - H5
     - ``fs-context-state``
     - ``9adbf2eb3354``
   * - H6
     - ``poll-select-state``
     - ``f4df0f194c2d``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects directly
define the selected entries in ``rust/kernel.o``.
The six packages directly define 52 production entries.
Their package C objects retain 191 named ``rust_helper_*`` helpers.

* H1 defines five superblock-synchronization entries and adds 27
  ``rust_helper_super_sync_*`` helpers.
  It adds six Rust KUnit controls.
* H2 defines three inode-shrink entries and adds 23
  ``rust_helper_inode_shrink_*`` helpers.
  It adds six Rust KUnit controls.
* H3 defines six filesystem-notification group entries and adds 23
  ``rust_helper_fsnotify_*`` helpers.
  It adds ten Rust KUnit controls.
* H4 defines 19 pipe-buffer entries and adds 36 unconditional
  ``rust_helper_pipe_*`` helpers.
  It adds eight Rust KUnit controls.
* H5 defines 14 filesystem-context entries and adds 22
  ``rust_helper_fs_context_*`` helpers.
  It adds eight Rust KUnit controls.
* H6 defines five poll/select entries, 11 private Rust bridges, and 60
  ``rust_helper_poll_select_*`` helpers.
  It adds eight Rust KUnit controls.

The 46 Rust KUnit controls are observers, test controls, and failure controls.
They remain outside the 191-helper production boundary.
The package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT.
Production, Fallback, KASAN fallback, and C-only expose no package KUnit
controls.

Rust owns admission, progression, ordering, rollback, publication, reference
transfer, wakeup, timeout, restart, and completion.
C retains superblock, inode, LRU, notification, pipe, buffer, filesystem
context, wait-table, bitmap, descriptor, task, signal, time, file, list, lock,
RCU, callback, and complete fallback layouts and bodies.

The original export classes remain unchanged.
The 52 selected entries contain 16 ordinary exports, three GPL-only exports,
and 33 unexported entries.

* H1 keeps two ordinary exports and three unexported entries.
* H2 keeps ``evict_inodes()`` GPL-only and two entries unexported.
* H3 keeps two GPL-only exports and four unexported entries.
* H4 keeps three ordinary exports and 16 unexported entries.
* H5 keeps nine ordinary exports and five unexported entries.
* H6 keeps two ordinary exports and three unexported entries.

H5 retains the complete variadic ``logfc()`` formatting entry in C with its
existing ordinary export.
H6 retains 11 private C-to-Rust bridges. The bridges, all package helpers,
all KUnit controls, and all package KUnit object symbols remain unexported.

Integrated runtime gate
-----------------------

The final Stage H matrix used Native image ``#6``, KASAN Native image ``#5``,
KCSAN image ``#5``, and PREEMPT_RT image ``#5``.
The four gate builds enabled all six H package KUnit configurations and
disabled ``CONFIG_KUNIT_ALL_TESTS``.
Each exact KUnit selector ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - SMP1 native classes
     - SMP4 native classes
     - SMP1 PREEMPT_RT
     - SMP4 PREEMPT_RT
   * - ``superblock_sync_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - ``inode_shrink_state``
     - 12 pass
     - 12 pass
     - 12 pass
     - 12 pass
   * - ``fsnotify_group_state``
     - 10 pass
     - 10 pass
     - 10 pass
     - 10 pass
   * - ``pipe_buffer_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - ``fs_context_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - ``poll_select_state``
     - 11 pass
     - 11 pass
     - 11 pass
     - 11 pass
   * - Total
     - 67 pass
     - 67 pass
     - 67 pass
     - 67 pass

The native-class columns cover Native, KASAN Native, and KCSAN.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 67 pass
     - 67 pass
   * - KASAN Native
     - 67 pass
     - 67 pass
   * - KCSAN
     - 67 pass
     - 67 pass
   * - PREEMPT_RT with lockdep
     - 67 pass
     - 67 pass
   * - Total
     - 268 pass
     - 268 pass

The 48 focused starts selected 536 cases.
All 536 passed with no failure, skip, or runtime diagnostic.
KCSAN ran with ``nohz=off``.

Adjacent and startup coverage
-----------------------------

Each package ran an expanding Native SMP4 adjacent matrix:

.. list-table::
   :header-rows: 1

   * - Package
     - Starts
     - Suites covered
     - Case instances
   * - H1
     - 17
     - 24
     - 206 pass
   * - H2
     - 17
     - 24
     - 206 pass
   * - H3
     - 19
     - 19
     - 171 pass
   * - H4
     - 21
     - 21
     - 182 pass
   * - H5
     - 21
     - 21
     - 182 pass
   * - H6
     - 24
     - 24
     - 202 pass
   * - Cumulative
     - 119
     - 133
     - 1149 pass

All selected matrices passed without failure, skip, or runtime diagnostic.
The matrices contain overlapping suites, so the cumulative suite count does
not represent unique suites across Stage H.

All 48 final Stage H package build classes passed ``LLVM=1 W=1``.
The four final gate builds also passed ``LLVM=1 W=1``.
The KASAN Native gate build uses the documented 4096-byte compatibility
threshold only for unrelated existing frames.
The fixed 2048-byte KASAN and KASAN Native package-object rebuilds match the
objects used by the final package image links byte for byte.

Final KUnit-disabled startup coverage contains 96 starts.
Each package runs at SMP1 and SMP4 across all eight configuration classes.
Every start reaches only the expected missing-root-filesystem panic.
No startup command line enables KUnit auto-run.
KCSAN startup uses ``nohz=off``.
No start reports an unexpected ``BUG``, warning, Oops, KASAN report, KCSAN
report, RCU stall, or lock-dependency complaint.

Diagnostics and failure recovery
--------------------------------

Every package exercised injected failures and restored paths:

* H1 injects entry and progress failures through all five entries.
  It preserves lock, reference, callback, and work state and recovers
  writeback, traversal, global sync, emergency work, rollback, and completion.
* H2 injects entry and progress failures through all three entries.
  It preserves cache, superblock, inode, LRU, lock, and reference state and
  recovers counting, scanning, filtering, rescheduling, eviction, and disposal.
* H3 injects entry and progress failures through all six entries.
  It preserves group, lock, list, waitqueue, mark, reference, and asynchronous
  state and recovers allocation, shutdown, destruction, overflow, flush, and
  notification paths.
* H4 injects entry and progress failures through all 19 entries.
  It preserves pipe, user, page, quota, lock, ring, waitqueue, and file state
  and recovers allocation, resize, read, write, merge, packet, FIFO,
  watchqueue, wake, and teardown paths.
* H5 injects entry and progress failures through all 14 entries.
  It preserves context, source, reference, lock, callback, security, root, and
  storage state and recovers allocation, parsing, duplication, cleanup,
  reinitialization, and teardown.
* H6 injects entry and progress failures through all five entries.
  It preserves wait-table, bitmap, file, descriptor, task, signal, time,
  restart, callback, and storage state and recovers select, poll, chunk,
  busy-poll, wake, timeout, compat, output, and release paths.

All six packages run four-worker concurrency, deterministic repeats where
defined, failure injection, rollback, operation-order, and focused KUnit cases.
The final focused, adjacent, fallback, C-only, KASAN Native, KCSAN, and
PREEMPT_RT logs contain no unexpected diagnostic.
PREEMPT_RT enabled lockdep.

Static and ABI gate
-------------------

All 48 package class build logs and the four gate build logs pass
``LLVM=1 W=1`` with no compiler warning or error.
Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects own all
52 selected entries.
Their package C objects define none of the selected entries and retain the
recorded helper counts.
Fallback, KASAN, and C-only C objects own every complete C implementation.
C-only builds no Rust migration object.

All eight final ``vmlinux.symvers`` sets preserve 16 ordinary exports, three
GPL-only exports, and 33 unexported selected entries.
No selected entry, helper, private bridge, KUnit control, or Rust observer
appears as a module export.
The retained C ``logfc()`` entry preserves its ordinary export.
External-module probes enforce the export classes for Native, Fallback, or
Production as each package requires.
The 55 probes enforce ordinary and GPL-only resolution classes and reject
selected unexported entries, production helper sets, and native test controls
where those probes cover them.

Disassembly contains one non-empty body for every selected entry in every
configuration class.
The package object audits cover 416 entry instances in eight classes and
report no missing or empty entry.
The strict 2048-byte object rebuilds and saved-object comparisons report no
mismatch.

Each package rejects seven negative records for wrong export class, helper
count, helper prefix, a Fallback Rust definition, a missing Fallback C
object, a missing Native Rust object, and malformed JSON.
All 42 negative variants are rejected as intended.

Package Rustfmt, Clippy, Rustdoc, focused Sphinx, changed-hunk
``clang-format``, strict checkpatch, commit-email checkpatch, and
``git diff --check`` pass.
Focused Sphinx reports only existing unrelated documentation warnings.
Preserved failed or interrupted attempts remain in their numbered logs and
are excluded from final evidence.

Open risks
----------

The six retained-boundary inventories record the remaining integration risks:

* A superblock-synchronization defect can weaken read-only admission, reverse
  metadata or block-device phases, lose a callback error, hold traversal
  locking out of order, release a passive reference early, or publish
  emergency completion before ownership transfer.
* An inode-shrink defect can dereference an unborn superblock, omit a count
  barrier, ignore filesystem availability, scan in the wrong phase order,
  release the shared lock early, evict an ineligible inode, or dispose the
  current cursor.
* A notification-group defect can expose partial allocation, lose or duplicate
  a reference, publish shutdown after unlock, flush before users or mark
  workers leave, free overflow in the wrong order, or return a raw fasync
  result.
* A pipe-buffer defect can lose a page reference, steal a shared or charged
  page, publish the wrong ring or quota state, reverse wrapped copy order,
  merge a packet, lose a wake, or release storage before its final owner
  leaves.
* A filesystem-context defect can transfer source ownership before validation,
  reverse security and callback order, accept malformed parameters, duplicate
  a reference early, clear a live callback owner, publish cleanup readiness
  too early, or release an owner twice.
* A poll/select defect can skip timeout validation, overwrite a wait entry,
  accept a closed descriptor, count readiness twice, expose partial chunk
  output, wake on a key mismatch, store stale restart state, or release bitmap
  or wait storage before completion.

Object, failure, concurrency, diagnostic, adjacent, ABI, disassembly, and
startup evidence covers these risks.
Their exit conditions remain in the per-package Risk sections and the Wave 7
retained-boundary inventory.
No final Stage H evidence reports an unexplained defect.

Gate decision
-------------

Stage H passes.
All six packages are complete.
The 48 integrated focused starts passed 536 of 536 cases.
The cumulative adjacent evidence passed 1149 of 1149 case instances.
All final build, object, helper, export, external-module, disassembly,
negative-gate, and startup audits report no mismatch.

No Stage H package or gate dependency remains pending.
Wave 7 progress is now 47 completed mandatory packages and eight completed
stage gates.
Stage I may start with ``socket-memory-state``.
