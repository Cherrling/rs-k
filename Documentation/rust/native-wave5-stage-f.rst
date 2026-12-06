.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage F checkpoint
=========================

Scope
-----

Stage F establishes native Rust ownership for signal-set and pending state,
task notify and freezer state, file-descriptor lookup and release state, BIO
request state, socket transport ownership, TCP option and timeout selection,
and route and neighbour state.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. Stage F starts after the Stage E
checkpoint and contains seven production packages. It is the final mandatory
stage in the Wave 5 program.

Each package defines its selected production entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

.. list-table::
   :header-rows: 1
   :widths: 10 60 25

   * - Order
     - Package
     - Commit
   * - F1
     - ``signal-queue-state-ownership``
     - ``4f16a28731e7``
   * - F2
     - ``signal-task-freezer-state``
     - ``2378824d24bd``
   * - F3
     - ``fd-file-rcu-state``
     - ``52e3442b4ada``
   * - F4
     - ``bio-request-state``
     - ``e3525588aa77``
   * - F5
     - ``socket-transport-owner-state``
     - ``94c9a6cdf2c2``
   * - F6
     - ``tcp-option-congestion-state``
     - ``fe8ffe78ea1a``
   * - F7
     - ``route-neighbour-state``
     - ``628dcfe2ecae``

The stage adds 56 direct Rust production definitions. Rust now owns these
production decisions:

* Signal-bit selection, set construction, pending initialization, valid
  signal bounds, notify transitions, wake decisions, fatal-signal filtering,
  and wait-state classification.
* File-descriptor lookup, speculative-access masking, close-on-exec
  classification, borrowed and cloned release state, and put ordering.
* BIO flag transitions, data classification, reference acquisition, and
  list transitions.
* Message-peek offset classification, forward and backward adjustment,
  socket ownership checks, and ownership release ordering.
* TCP ECN mode selection, half-window clamping, stored RTO access,
  destination metric precedence, and final minimum RTO selection.
* Input and output route-direction classification, neighbour key equality,
  confirmation, reference transitions, final destruction, use updates, and
  event admission.

C retains pending and signal-set layouts, task and freezer layouts, kernel
locks and wake primitives, fdtable and file layouts, BIO and request layouts,
atomics and memory barriers, socket and transport layouts, socket locks,
TCP and inet connection layouts, destination caches and metrics, route and
neighbour layouts, refcounts, hash tables, RCU, timers, callbacks, and the
complete fallback implementations.

Integrated runtime gate
-----------------------

The final ten-boot matrix used one initramfs for each configuration and CPU
count. The initramfs triggered all seven Stage F suites through debugfs.

Every configuration used 3 GiB of guest memory. Native, fallback, C-only,
KASAN, and PREEMPT_RT with lockdep each ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1
   :widths: 30 35 35

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 30 pass, 7 skip
     - 37 of 37
   * - Fallback
     - 23 pass, 7 skip
     - 30 of 30
   * - C-only
     - 23 pass, 7 skip
     - 30 of 30
   * - KASAN
     - 30 pass, 7 skip
     - 37 of 37
   * - PREEMPT_RT with lockdep
     - 30 pass, 7 skip
     - 37 of 37

The ten boots executed 342 selected cases. The matrix passed 307 cases and
skipped 35 expected SMP1 concurrency cases. No case failed.

The SMP4 suite results are:

.. list-table::
   :header-rows: 1
   :widths: 55 25 25

   * - Suite
     - Native, KASAN, RT
     - Fallback, C-only
   * - ``signal_queue_state``
     - 6 of 6
     - 5 of 5
   * - ``signal_task_freezer_state``
     - 6 of 6
     - 5 of 5
   * - ``fd_file_rcu_state``
     - 6 of 6
     - 5 of 5
   * - ``bio_request_state``
     - 5 of 5
     - 4 of 4
   * - ``socket_transport_owner_state``
     - 4 of 4
     - 3 of 3
   * - ``tcp_option_congestion_state``
     - 5 of 5
     - 4 of 4
   * - ``route_neighbour_state``
     - 5 of 5
     - 4 of 4

The expected SMP1 misses cover the concurrent signal, file, BIO, socket, TCP,
and route cases. Fallback and C-only expose fewer cases because Native-only
state and failure-injection cases are not built.

Diagnostic matrix
-----------------

All five diagnostic configurations used ``LLVM=1``. All six final build
configurations used ``W=1``, including the production configuration.

* Native Rust with all seven Stage F state options enabled.
* Matching fallback with all seven Stage F state options disabled.
* C-only with ``CONFIG_RUST=n``.
* Generic inline KASAN with every Stage F state option enabled.
* PREEMPT_RT with lockdep and every Stage F state option enabled.
* Production with the Stage F state options enabled and KUnit disabled.

No Stage F build log contains a compiler warning. No Stage F boot log contains
a KASAN report, lockdep complaint, RCU warning, ``BUG``, warning, Oops, RCU
stall, or unexpected panic.

The gate includes three test and diagnostic corrections:

* ``14554c78ecb2`` holds the RCU read lock for every TCP RTO test call. This
  removes a suspicious RCU usage warning from the RT SMP4 boot.
* ``5974369f6d3d`` sends invalid and unknown Maple Tree store types through
  the fatal Rust path. This removes the KASAN objtool noreturn warning.
* The integrated test initramfs writes its completion marker directly to the
  serial console after pending KUnit output drains.

Cross-package invariants
------------------------

The integrated matrix checks these Stage F contracts:

* Signal sets, pending state, notify state, fatal-signal filters, and freezer
  wait decisions preserve their ordering and bounds.
* File lookup preserves the nospec mask and each borrowed or cloned release
  path preserves its final reference transition.
* BIO flags, data classification, reference acquisition, and intrusive list
  transitions preserve the caller-visible order.
* Socket peek offsets preserve active and inactive state, clamp backward
  movement, and retain ownership release order.
* TCP ECN and half-window decisions remain independent. RTO destination
  access runs under RCU protection and preserves locked-metric precedence.
* Route direction, neighbour key equality, confirmation, reference release,
  use updates, and event admission preserve the lifecycle order.
* Fallback and C-only builds retain the complete historical behavior.

Static and ABI gate
-------------------

Every Stage F package passed targeted ``W=1`` builds for its configuration
class. Every package also passed rustfmt, Clippy, Rustdoc, focused Sphinx,
changed-line clang-format, strict checkpatch, the Kconfig symbol scan, and
``git diff --check``.

Native, KASAN, PREEMPT_RT with lockdep, and production ``rust/kernel.o``
objects define all 56 Stage F entries. Fallback and C-only Rust objects define
none of them. Each linked image has one strong definition for each entry.

No Stage F production entry or helper is exported. Each package builds a
complete eight-entry GPL module that imports no migrated entry. One load-safe
proprietary probe per package imports no migrated or GPL-only entry. The
production SMP4 image loads the modules and each initialization path returns
zero.

The production image contains no Stage F test object, suite, or selector.
Retained helpers and unexported production entries remain absent from
``Module.symvers``.

Disassembly in the package records confirms direct Rust bodies for each
selected entry. The retained C helpers expose layouts, locks, RCU access,
atomics, lists, references, timers, callbacks, destination and neighbour
state, and the complete fallback implementations. No Stage F production entry
uses a C adapter, forwarding wrapper, or post-processing callback.

Gate decision
-------------

Stage F passes. All seven packages are complete. The ten-boot matrix passed
307 of 342 selected cases and skipped 35 expected SMP1 concurrency cases. No
Stage F package remains pending in the roadmap.

The mandatory Wave 5 program now contains 42 completed production packages
and six passing stage gates. Optional expansion packages remain separate from
the mandatory checkpoint.
