.. SPDX-License-Identifier: GPL-2.0

Wave 8 stage A gate
===================

Scope
-----

Stage A closes direct native Rust state in common driver resource
frameworks: DMA-buf buffer ownership, common-clock notifier lifecycle,
reset-control handle state, GPIO descriptor state, regulator consumer-handle
state, and generic PHY provider-registry state.

The stage contains six mandatory production packages. Each package directly
defines its selected production entries in Rust and retains complete C
fallback and independently buildable C-only implementations.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - A1
     - ``dmabuf-buffer-lifecycle-state``
     - ``2618387d83f53f3f8d6d780ae5dbda731c5bd6f6``
   * - A2
     - ``clock-notifier-state``
     - ``2d214ef56caa4c466fb0932a2100faf967004327``
   * - A3
     - ``reset-control-state``
     - ``49b7fc76f4da36bb5a94ac620fb0d1f8e55a2932``
   * - A4
     - ``gpio-descriptor-state``
     - ``6ad199fd83120b04a518fb497dfde8a019c885bf``
   * - A5
     - ``regulator-handle-state``
     - ``12ad9ff926d7fcaa4c91ec2736ee59cca8801ac5``
   * - A6
     - ``phy-provider-registry-state``
     - ``d843c233ae61b610f6f8e0bca3b85c5345af937b``

Direct-entry ownership
----------------------

Native, KASAN Native, KCSAN, PREEMPT_RT with lockdep, and Production Rust
objects directly define the selected production entries in ``rust/kernel.o``.
The six packages directly define 93 production entries and retain 261 named
helpers.

* A1 defines 11 DMA-buf buffer-lifecycle entries and adds 33 helpers plus four
  Rust KUnit controls. It owns export construction, file and reference
  transfer, live-object iteration, list publication and removal, and final
  release.
* A2 defines four common-clock notifier entries and adds 22 helpers plus five
  Rust KUnit controls. It owns notifier-object reuse, SRCU publication,
  dispatch order, device-managed lifetime, accounting, rollback, and final
  release.
* A3 defines 22 reset-control entries and adds 56 helpers plus five Rust KUnit
  controls. It owns handle reuse, exclusive and shared ownership, action
  state, bulk and array rollback, provider detachment, managed lifetime, and
  final release.
* A4 defines 28 GPIO descriptor entries and adds 74 helpers plus four Rust
  KUnit controls. It owns request publication, label retirement, descriptor
  configuration, array rollback, hog and device-managed lifetime, and final
  release.
* A5 defines 23 regulator consumer-handle entries and adds 51 helpers plus
  four Rust KUnit controls. It owns handle construction, provider references,
  consumer-list and exclusive publication, fixed-order bulk rollback,
  device-managed publication, and final release.
* A6 defines five generic PHY provider-registry entries and adds 25 helpers
  plus four Rust KUnit controls. It owns provider allocation and
  initialization, ancestry validation, registry publication and lookup, devres
  publication and rollback, OF child references, and final release.

The 26 Rust KUnit controls remain outside the 261-helper production boundary.
Package KUnit objects occur only in Native, KASAN Native, KCSAN, and
PREEMPT_RT. Production, Fallback, KASAN, and C-only expose no package KUnit
controls.

C retains the DMA-buf, clock, reset, GPIO, regulator, PHY, device, OF,
device-resource, module, allocation, locking, SRCU and RCU, callback,
diagnostic, and architecture primitives named by each retained-boundary table.
C also retains every complete fallback and independently buildable C-only
body. No public C entry is a tail-call adapter to Rust.

The 93 selected entries preserve 67 GPL-only exports and 26 unexported
entries; no selected entry is ordinary-exported. The retained export metadata
stays outside the implementation switches. Every helper, internal entry, test
control, and package KUnit symbol remains unexported.

Integrated runtime gate
-----------------------

The final Stage A integration builds enabled all six package state and KUnit
configurations, kept ``CONFIG_KUNIT_ALL_TESTS`` and ``CONFIG_OF_DYNAMIC``
disabled, and built Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
at ``LLVM=1 W=1``. Each exact package suite ran in all four configuration
classes at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Cases per start
     - SMP1 across four classes
     - SMP4 across four classes
   * - ``dmabuf-buffer-lifecycle-state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``clock-notifier-state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - ``reset-control-state``
     - 9
     - 32 pass, 4 expected skip
     - 36 pass
   * - ``gpio-descriptor-state``
     - 9
     - 32 pass, 4 expected skip
     - 36 pass
   * - ``regulator-handle-state``
     - 10
     - 36 pass, 4 expected skip
     - 40 pass
   * - ``phy-provider-registry-state``
     - 8
     - 28 pass, 4 expected skip
     - 32 pass
   * - Total
     - 52
     - 184 pass, 24 expected skip
     - 208 pass

The four configuration classes are Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1 across six suites
     - SMP4 across six suites
   * - Native
     - 46 pass, 6 expected skip
     - 52 pass
   * - KASAN Native
     - 46 pass, 6 expected skip
     - 52 pass
   * - KCSAN
     - 46 pass, 6 expected skip
     - 52 pass
   * - PREEMPT_RT with lockdep
     - 46 pass, 6 expected skip
     - 52 pass
   * - Total
     - 184 pass, 24 expected skip
     - 208 pass

The 48 integrated starts selected 416 cases. All 392 eligible cases passed.
The 24 SMP1 concurrency cases skipped as expected. No case failed, and no
start reported an unexpected runtime diagnostic. KCSAN ran with ``nohz=off``.

Diagnostics and failure recovery
--------------------------------

Each package ran its focused suite in Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4, plus complete C Fallback, C-only, and
KASAN-test auxiliary runs. All focused and auxiliary logs contain no unexpected
``BUG``, ``WARNING``, Oops, KASAN report, KCSAN report, lock dependency
complaint, RCU stall, or call trace.

Every package also ran its exact failure-only selector in all four direct KUnit
configuration classes at SMP1 and SMP4. The 48 failure-only boots verified
one-shot failures and successful retry without stale publication or final
release:

* A1 restores buffer, fd, reference, iteration, and final-release state.
* A2 restores notifier association, SRCU publication, accounting, and devres
  state after dispatch and registration failures.
* A3 restores shared and exclusive access, action state, bulk prefixes, array
  ownership, and device-managed records.
* A4 restores descriptor request, label, configuration, array, hog, and shadow
  state.
* A5 restores provider references, consumer membership, exclusive ownership,
  enable state, bulk prefixes, and managed records.
* A6 restores provider list membership, OF child references, devres records,
  and provider allocation after registration and publication failures.

Adjacent and startup coverage
-----------------------------

Each package retained its recorded adjacent regression matrix. The final A1
``dma-buf-*`` run selected 76 cases and passed 75 with one expected SMP1
concurrency skip. The A2 ``clk*`` run covered 28 top-level suites and 130 leaf
cases, passing 80 and taking 50 documented configuration skips. A3 passed the
three-case device-resource and six-case software-node suites at SMP1 and SMP4.
A4 passed the lookup, probe-order, one-case unbind, and hog suites at both CPU
counts. A5 passed the device-resource and software-node suites at both CPU
counts. A6 passed the 16-case PHY common-properties, three-case device-resource,
and six-case software-node suites at SMP1 and SMP4. No adjacent run reported an
ordinary failure or unexpected skip; its recorded configuration skips remain
documented in the package evidence.

All 96 package startup runs across the eight formal configurations at SMP1 and
SMP4 reached only the expected missing-root-filesystem panic. KUnit was
disabled or absent, and no startup run produced an unexpected KUnit trace or
other fatal diagnostic.

Static and ABI gate
-------------------

Each package passed Native, Fallback, C-only, KASAN, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production ``LLVM=1 W=1`` builds plus four
auxiliary test/adjacent builds. The forced package-object rebuilds produced
zero warning or error diagnostics attributable to Stage A sources and valid
``bzImage`` outputs.

Strict 2048-byte ordinary and 4096-byte KASAN frame checks passed for every
package and restored both the configuration and package objects byte for byte.
Object and disassembly audits verified direct Rust entry ownership in all five
direct classes, C helper isolation, complete fallback and C-only bodies,
package KUnit object placement, and no public C tail-call adapters. Helper and
adapter audits confirmed every named helper was declared, defined, referenced,
and unexported, with no helper outside the recorded prefix.

All formal ``vmlinux.symvers`` records preserve the original export classes and
namespaces. The six external-module ABI matrices passed 186 probes in total:
36 for A1 and 30 for each of A2 through A6. They resolved public entries only
for GPL clients where required, rejected proprietary use of GPL-only exports,
and rejected both GPL and proprietary probes for private entries, helpers, and
controls. They also checked the package-specific public layouts, flags, and
function prototypes retained by each package.

Every package passed seven negative package gates for wrong export class,
helper count, helper prefix, missing C fallback bodies, missing Native Rust
direct definitions, injected definitions in Fallback Rust, and malformed
records. Clippy in Native and Production, byte-identical object restoration,
scoped Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format,
``git diff --check``, strict checkpatch, and commit-email checkpatch all passed
with only the documented repository formatting checks already present in the
package records.

Gate decision
-------------

Stage A passes. All six packages are complete and their commits are ancestors
of ``master`` and ``rs``. The integrated matrix passed 392 of 416 selected case
instances and skipped 24 expected SMP1 concurrency cases. No Stage A package or
gate dependency remains pending.

Wave 8 now has six completed mandatory packages and one completed stage gate.
Stage B may start with ``raw-spinlock-entry-state``.
