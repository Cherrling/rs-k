.. SPDX-License-Identifier: GPL-2.0

Wave 5 BIO request state
========================

Scope
-----

This package moves BIO flags, data-bearing classification, reference
acquisition, and intrusive BIO list operations into native Rust. It is the
fourth production package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_BIO_REQUEST_STATE``. It depends on Rust and
block support, and it defaults to enabled.

Direct entries
--------------

The package moves ``bio_flagged()``, ``bio_set_flag()``,
``bio_clear_flag()``, ``bio_has_data()``, ``bio_get()``,
``bio_list_add()``, ``bio_list_add_head()``, and ``bio_list_pop()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns BIO flag selection, data-bearing operation and size
classification, reference-flag acquisition ordering, list tail and head
linkage, and detached BIO link cleanup.

C retains BIO and BIO-list layouts, atomics, memory barriers, flag constants,
operation encoding, block queues, allocation, and driver callbacks.

Failure behavior
----------------

Task-scoped KUnit checkpoints can stop each selected transition before it
changes state. The next call uses the complete transition. A separate ordering
case confirms that BIO reference acquisition sets the flag before the atomic
barrier and then increments the count.

Focused tests
-------------

The ``bio_request_state`` suite covers repeated flag set and clear,
data-bearing and non-data operations, null BIO classification, reference
order, FIFO and LIFO list transitions, all eight forced failure recoveries,
and four-worker stress.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and LLD
21.1.8, Rust 1.97.1, and QEMU 11.1.3.

The ten focused boots pass 41 cases with five expected SMP1 concurrency
skips. Five adjacent SMP4 boots pass 71 cases across BIO request state and
allocation, cloning, chaining, waiting, splitting, trimming, submission, and
completion lifecycle suites.

Native, KASAN, PREEMPT_RT with lockdep, and production define all eight
entries in ``rust/kernel.o``. Fallback and C-only define none.

The helper ABI adds the atomic barrier and count primitives used by Rust. A
no-op event recorder provides test-only ordering evidence. There are no C
adapters, forwarding wrappers, or post-processing callbacks for the selected
state decisions.

The production image contains no BIO request-state test object or selector.
No migrated entry or helper is exported. Reverse disassembly shows the flag
test, operation predicate, ordered reference acquisition, list append, and
detaching pop.

The complete eight-entry GPL module and a load-safe proprietary probe build
against every configuration and import no migrated entry. The production
SMP4 image loads both modules and both initialization paths return zero.

The package passes targeted rustfmt, Clippy, Rustdoc, focused Sphinx,
clang-format, W=1 across all five configurations, strict checkpatch, and
``git diff --check``.

Risk: A wrong flag mask can corrupt unrelated BIO state. A wrong operation
classification can treat a data-less request as data-bearing. A wrong
reference order can publish a reference without the correct count. A wrong
list transition can lose a BIO or retain a detached link.
