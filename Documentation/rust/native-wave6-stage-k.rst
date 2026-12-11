.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage K checkpoint
=========================

Scope
-----

Stage K moves I/O iterators, address spaces, splice and pipe state, fsnotify
queues, dcache shrinking, and file locks into native Rust.

The stage contains six mandatory production packages. Each package defines
its selected production entries directly in Rust and retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - K1
     - ``iov-iter-state``
     - ``85e676bc4775``
   * - K2
     - ``address-space-state``
     - ``73eaedaccd43``
   * - K3
     - ``splice-pipe-state``
     - ``74eb0b549600``
   * - K4
     - ``fsnotify-event-state``
     - ``8806fd39cfdb``
   * - K5
     - ``dcache-shrink-state``
     - ``ba87fd9547e0``
   * - K6
     - ``file-lock-state``
     - ``e1f72fcb2a2f``

Rust ownership
--------------

Rust owns these production decisions:

* I/O iterator type selection, UBUF admission, vector and folio-queue
  traversal, advance, revert, single-segment completion, and restore.
* Address-space initialization, range normalization, mapped-range
  publication, truncate and invalidate order, inode-size transitions, and
  failure recovery.
* Pipe occupancy, buffer publication and release, copied-page ownership,
  splice actor progress, direct-pipe reuse, VFS routing, and tee linking.
* Fsnotify cookie allocation, shutdown admission, overflow selection, merge
  dispatch, queue publication, wake and SIGIO order, removal, and flush.
* Dcache unused-entry selection, persistent-reference removal, victim
  waiting, unmount-root teardown, submount discovery, and invalidation.
* POSIX lock conflict, blocked admission, same-owner merge, replacement,
  split, deferred removal, VFS callback dispatch, and final cleanup.

C retains iterator, address-space, inode, pipe, splice, fsnotify, dentry,
file-lock, mount, and file layouts. C also retains locks, RCU and intrusive
list primitives, wait and wake operations, allocation, page and folio
operations, callbacks, diagnostics, hardware boundaries, and every fallback
body.

Integrated runtime gate
-----------------------

The unified Native image enabled all six Stage K suites. Each diagnostic
configuration retained the full Native case set.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``iov-iter-state``
     - 7
     - 6
     - 6
     - 7
   * - ``address-space-state``
     - 7
     - 6
     - 6
     - 7
   * - ``splice-pipe-state``
     - 10
     - 9
     - 9
     - 10
   * - ``fsnotify-event-state``
     - 10
     - 9
     - 9
     - 10
   * - ``dcache-shrink-state``
     - 9
     - 8
     - 8
     - 9
   * - ``file-lock-state``
     - 7
     - 6
     - 6
     - 7
   * - Total per boot
     - 50
     - 44
     - 44
     - 50

The diagnostic configurations were KASAN, KCSAN, MGLRU, and PREEMPT_RT
with lockdep. Each configuration ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 50 pass
     - 50 pass
   * - Fallback
     - 44 pass
     - 44 pass
   * - C-only
     - 44 pass
     - 44 pass
   * - KASAN
     - 50 pass
     - 50 pass
   * - KCSAN
     - 50 pass
     - 50 pass
   * - MGLRU
     - 50 pass
     - 50 pass
   * - PREEMPT_RT with lockdep
     - 50 pass
     - 50 pass

The matrix used 14 KUnit boots. It selected 676 Stage K cases, passed all
676, and skipped none.

Fallback and C-only expose fewer native failure-control and state-observation
cases. KASAN, KCSAN, MGLRU, and PREEMPT_RT preserve the full Native case set.

KASAN logs contain the known QEMU boot CPU interrupt report before the
suites. No report names a Stage K state machine or test. KCSAN used
``nohz=off`` and reported no data race. PREEMPT_RT enabled RCU lockdep
checking and the lock dependency validator. It reported no lock, RCU,
atomic-sleep, or interrupt-context diagnostic.

Adjacent filesystem gate
------------------------

The final Native image ran the adjacent iterator, page-cache, dentry, mount,
path, and VFS I/O suites at SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Result
   * - ``iov_iter``
     - 17 pass
   * - ``filemap_page_cache``
     - 14 pass
   * - ``dentry_inode_lock_state``
     - 4 pass
   * - ``vfsmount_lifecycle``
     - 11 pass
   * - ``path_lookup``
     - 7 pass
   * - ``vfs_io``
     - 20 pass
   * - Total
     - 73 pass

The adjacent image passed ``LLVM=1 W=1`` with no compiler warning. The
adjacent runs reported no failure, KASAN report, KCSAN report, lock
diagnostic, Oops, or unexpected panic.

Focused package gate
--------------------

Each package also ran its own focused matrix before this integrated gate.
As the final Stage K package, file-lock passed 80 focused cases across six
configurations with no failures or skips. Native, KASAN, KCSAN, and
PREEMPT_RT passed seven cases at SMP1 and SMP4. Fallback and C-only passed
six behavior cases at each CPU count.

Production and ABI gate
-----------------------

Production SMP1 and SMP4 completed the vfork probe with
``VFORK_PROBE_EXIT=0``. Production has ``CONFIG_KUNIT=n`` and contains no
Stage K suite registration or test-control symbol.

.. list-table::
   :header-rows: 1

   * - Package
     - Production entries
     - C helpers
   * - ``iov-iter-state``
     - 11
     - 21
   * - ``address-space-state``
     - 9
     - 13
   * - ``splice-pipe-state``
     - 12
     - 51
   * - ``fsnotify-event-state``
     - 7
     - 20
   * - ``dcache-shrink-state``
     - 4
     - 25
   * - ``file-lock-state``
     - 7
     - 49
   * - Total
     - 50
     - 179

Native ``rust/kernel.o`` defines all 50 production entries. The C object that
owns each subsystem defines the declared helpers in Native images and no
same-named production entry. Fallback and C-only retain the original
production control flow and define no package helper.

The 50 entries retain 29 ordinary, 10 GPL-only, one restricted to
``vmw_vsock_virtio_transport_common``, and 10 unexported classes. None of
the 179 C helpers, the Rust file-lock bridge, the package test controls, or
the package KUnit suites is exported. No selected production entry forwards
to a same-named C body in a Native configuration.

Production SMP1 and SMP4 loaded 12 positive external modules. These modules
covered every ordinary and GPL-only entry and loaded the restricted iterator
module under its required name. Six negative modules referenced the
unexported classes. Modpost rejected each negative module. The same modules
failed at runtime with exit status 2 and an unknown-symbol diagnostic.

The six Rust files pass rustfmt. The new C interfaces and tests pass
clang-format. Clippy, Rustdoc, and the Rust Sphinx subset pass. Strict
checkpatch reports zero errors, warnings, and checks for the package and gate
changes. ``git diff --check`` passes.

Gate decision
-------------

Stage K passes. All six packages are complete.

The six Stage K suites passed all 676 selected cases across the 14-boot
matrix. The SMP4 adjacent filesystem matrix passed all 73 cases. Production
SMP1 and SMP4 loaded every accessible ABI class and rejected every tested
unexported bridge.

Wave 6 progress is now 30 completed mandatory packages and five completed
stage gates. Stage L may start with ``bio-vector-state``.
