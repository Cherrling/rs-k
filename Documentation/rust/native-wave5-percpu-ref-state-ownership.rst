.. SPDX-License-Identifier: GPL-2.0

Wave 5 per-CPU reference state ownership
========================================

Scope
-----

This package moves the remaining ``percpu_ref`` state fast paths from inline
C to native Rust. It extends the existing Rust lifecycle state machine with
get, tryget, live-tryget, and put.

The package contains eight direct production entries:

* ``percpu_ref_get_many()``
* ``percpu_ref_get()``
* ``percpu_ref_tryget_many()``
* ``percpu_ref_tryget()``
* ``percpu_ref_tryget_live_rcu()``
* ``percpu_ref_tryget_live()``
* ``percpu_ref_put_many()``
* ``percpu_ref_put()``

Native ``include/linux/percpu-refcount.h`` declares these entries as
out-of-line functions. C callers enter Rust directly. There is no C
forwarding wrapper.

Entry ownership
---------------

Rust reads the encoded per-CPU pointer and mode flags under RCU. It selects
the per-CPU counter or the backing atomic-long counter. C performs only the
selected primitive.

``percpu_ref_get_many()`` adds references without a zero check.
``percpu_ref_tryget_many()`` uses atomic-long add-unless-zero in atomic mode.
Per-CPU mode succeeds because the initial reference protects the object.

``percpu_ref_tryget_live_rcu()`` requires an RCU read-side critical section.
Rust checks the dead flag and rejects killed or dead references.
``percpu_ref_tryget_live()`` owns the surrounding RCU section.

``percpu_ref_put_many()`` subtracts from the selected counter. In atomic mode,
the zero result selects and invokes the release callback stored in
``percpu_ref_data``.

The eight entries use ordinary exports because they replace caller-facing
inline functions. The nine lifecycle entries retain their GPL exports.

Retained boundary
-----------------

``rust/kernel/percpu_refcount.rs`` owns the production entry bodies, mode
selection, live admission, zero testing, release callback selection, and the
existing lifecycle state machine.

``lib/percpu-refcount.c`` retains these primitive helpers:

* RCU read-side lock, unlock, and held-state diagnostics.
* Per-CPU add and subtract.
* Atomic-long add-unless-zero, increment-not-zero, and subtract-and-test.
* ``READ_ONCE()``, ``WRITE_ONCE()``, and release-store access.
* Switch locking, waiting, RCU queueing, and callback conversion.
* Per-CPU and backing allocation, counter collection, and diagnostics.

These helpers do not select per-CPU or atomic mode. Rust classifies the state
and chooses every fast-path operation.

Native builds exclude the eight C inline bodies through
``CONFIG_RUST_PERCPU_REFCOUNT``. A per-CPU fallback build keeps
``CONFIG_RUST_PERCPU_REFCOUNT=n`` with Rust still enabled. C-only builds
retain the complete original implementation.

Failure behavior
----------------

The focused suite starts a reference in dead mode and verifies that every
tryget form rejects it. Reinitialization then exercises all eight entries,
balanced reference counts, and exactly one release callback.

The four-worker concurrent case runs every get, tryget, and put form while
the main thread performs 20 per-CPU to atomic to per-CPU switch cycles.
Workers count unexpected live-tryget failures.

Validation gate
---------------

The package must pass these checks:

* Native, per-CPU fallback, C-only, KASAN, and PREEMPT_RT with lockdep.
* SMP1 and SMP4 boots for every configuration.
* Focused KUnit, dead-state failure, release dispatch, and SMP4 concurrency.
* Native adjacent percpu-ref, refcount, kref, lockref, dec-and-lock, and
  kobject suites.
* Symbol ownership, export class, and external module ABI checks.
* Disassembly review and C helper delta review.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, ``W=1``, strict checkpatch, and
  ``git diff --check``.

Validation record
-----------------

The ten production boots passed all eight cases, for 80 passing cases. No log
contains a KASAN report, lockdep complaint, ``BUG``, Oops, warning, or failed
test. The native SMP4 image also passed 44 adjacent cases.

Native ``rust/kernel.o`` defines all eight new entries and all nine lifecycle
entries. Native ``lib/percpu-refcount.o`` defines none of the seventeen
production bodies. Fallback and C-only objects contain the complete C
implementation.

Native and fallback module builds passed modpost. A non-GPL external module
resolved all eight ordinary state exports against native. A GPL-compatible
build of the same API compiled the state paths inline in the fallback and
C-only configurations.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* ``percpu_ref`` layout, flag encoding, or count bias changes.
* A C helper starts to select mode, admission, zero, or release policy.
* Rust gains reviewed abstractions for the same RCU and per-CPU operations.
* A supported architecture cannot provide the retained primitives.
* A state entry changes its export class or module resolution rule.
* The confirmation or release protocol gains a new ordering rule.
