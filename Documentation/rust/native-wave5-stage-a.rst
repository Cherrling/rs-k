.. SPDX-License-Identifier: GPL-2.0

Wave 5 stage A checkpoint
=========================

Scope
-----

Stage A establishes the reference-bearing objects consumed by later stages.
It covers fast refcount state, per-CPU references, packed lockref and kref
state, closures, task work, object pools, and cgroup subsystem-state
references.

The roadmap baseline is
``da37dc518535144d3533231bd1beca8b874f7872``. The audit commit
``5a463f951467`` records the Stage A package boundaries and retained C
primitives.

Each production package defines its selected entries directly in Rust. Each
package keeps complete C fallback and C-only behavior.

Package record
--------------

================  ==================================  ==========================================
Order             Package                             Commit
================  ==================================  ==========================================
A1                ``refcount-fastpath-state``         ``440e2d4a6b56``, ``52ebfc512b47``
A2                ``percpu-ref-state-ownership``      ``e39885fb5c73``
A3                ``lockref-kref-state-ownership``    ``8b107f0db7a2``
A4                ``closure-state-ownership``         ``dab31804c24c``
A5                ``task-work-state-ownership``       ``de6fdacfb58d``
A6                ``object-pool-state-ownership``     ``e20b041cd5c9``
A7                ``cgroup-css-lifecycle``            ``c521addc8441``
================  ==================================  ==========================================

Rust now owns these production decisions:

* Basic, release, and observed refcount state.
* Per-CPU reference mode, admission, zero testing, and release selection.
* Packed lockref construction and dead or zero classification.
* Closure construction, counting, parent acquisition, and stopped state.
* Task-work initialization, pending inspection, and exit dispatch.
* Object-pool ring movement, sequence checks, and slot publication.
* Cgroup CSS no-reference handling and all get, put, and tryget selection.

C retains atomic and architecture primitives, per-CPU arithmetic, RCU and
preemption boundaries, task and CSS layouts, interrupt state, allocation,
diagnostics, and complete fallback definitions.

Integrated runtime gate
-----------------------

The final native all-suite image reached all 355 top-level KUnit suites at
SMP1 and SMP4. All Stage A suites passed in both configurations:

====================  ===========  ===========  ===========
Suite                 SMP1 result  SMP4 result  Total cases
====================  ===========  ===========  ===========
refcount              9 of 9       9 of 9       9
percpu_ref            8 of 8       8 of 8       8
kref                  4 of 4       4 of 4       4
lockref               6 of 6       6 of 6       6
closure               12 of 12     12 of 12     12
task_work             7 of 7       7 of 7       7
objpool               8 of 8       8 of 8       8
cgroup_css            3 of 3       3 of 3       3
====================  ===========  ===========  ===========

The Stage A total is 57 of 57 cases at each CPU count. The final object-pool
KASAN image passed all eight ``objpool`` cases.

The all-suite image also reports unrelated failures outside Stage A:
``fdtable_lifecycle``, ``tcp_v4_receive_entry``, ``klist``,
``amdv1_iommu_test``, ``amdv1_fmt_test``, ``vtdss_iommu_test``,
``vtdss_fmt_test``, ``x86_64_iommu_test``, and ``x86_64_fmt_test`` at SMP1.
The SMP4 run has the same list without ``klist`` and adds
``reclaim_folio_scan``. These suites do not use Stage A entries and do not
block the stage gate.

Diagnostic matrix
-----------------

The final cgroup CSS image ran after the last test assertion changed:

================  ==============================  =======  =======
Configuration     Features                        SMP1     SMP4
================  ==============================  =======  =======
Native            Rust CSS, debug C layout        3 of 3   3 of 3
Fallback          C CSS, debug C layout           3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust CSS, generic KASAN         3 of 3   3 of 3
Lockdep           Rust CSS, PREEMPT_RT, lockdep   3 of 3   3 of 3
================  ==============================  =======  =======

This matrix passed 30 of 30 cases in 10 boots. The concurrent case requires
exactly 1000 successful cycles from each of four workers, exactly 4000 total
successes, zero errors, one release callback, and a zero final count.

The complete cgroup CSS package matrix also passed 42 of 42 cases in 14
boots, including separate Native and fallback debug-mode images. Native,
KASAN, and PREEMPT_RT SMP4 ``cgroup_exit_sequence`` runs passed 9 of 9
adjacent cases. Native SMP4 ``kprobes_test`` passed 7 of 7 cases.

Static and ABI gate
-------------------

Five targeted ``W=1`` builds passed without warnings. Clippy, Rustdoc,
targeted Rustfmt, changed-line clang-format, and ``git diff --check`` passed.
Strict checkpatch reported zero errors, warnings, and checks.

Native Rust defines all six cgroup CSS entries and native
``kernel/cgroup/cgroup.o`` defines none. Debug-enabled fallback defines all
six in C. C-only and non-debug fallback keep the entries inline. Native and
debug-enabled fallback images export all six entries as
``EXPORT_SYMBOL_GPL``.

External GPL modules import all six entries from Native and fallback images.
The C-only module compiles the entries inline. Disassembly shows direct
``CSS_NO_REF`` tests in Rust followed by direct per-CPU reference operations.

Cross-package invariants
------------------------

The integrated matrix checks these Stage A contracts:

* Reference acquisition never publishes a zero or dead object as live.
* Per-CPU reference dispatch selects one mode and preserves release order.
* Packed lockref state keeps count and lock state coherent.
* Closure acquisition and release preserve wait and completion ordering.
* Task work remains pending until its callback is claimed and dispatched.
* Object-pool publication exposes a slot only after its sequence and
  ownership fields are coherent.
* CSS no-reference objects bypass the embedded count, while counted objects
  preserve matched get and put operations.
* Fallback and C-only builds retain complete historical behavior.

Gate decision
-------------

Stage A passes. All seven packages are complete. All 57 Stage A cases pass
at SMP1 and SMP4, the final configuration matrix passes, and no Stage A
package remains pending in the roadmap.

Stage B may start with ``mutex-owner-state``. Stage B must preserve the
reference lifetime, release, and publication contracts recorded here.
