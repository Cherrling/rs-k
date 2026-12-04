.. SPDX-License-Identifier: GPL-2.0

Wave 5 object-pool ring state ownership
=======================================

Scope
-----

This package moves the remaining object-pool ring state paths to native
Rust. Rust now defines every public native object-pool entry.

The package contains two new direct production entries:

* ``objpool_pop()``
* ``objpool_push()``

Rust also retains the four previously migrated initialization, free, drop,
and finalization entries.

Entry ownership
---------------

Rust owns possible-CPU traversal, per-slot selection, ring head and tail
movement, sequence checks, reserved-entry publication, and object retrieval.
C callers enter Rust directly. There is no C forwarding wrapper.

``objpool_pop()`` saves the local IRQ state and obtains the current raw CPU.
It visits possible CPUs in wrap order from that CPU. For each slot, Rust loads
the head with acquire ordering and checks the last published sequence. The
original fast path observes ``last`` once for the empty check and again for
the sequence-gap check. Rust preserves both observations so an update that
races with the first observation can make the object available.

Rust loads the selected entry before a release compare-exchange advances the
head. A failed compare-exchange retries with the observed head.

``objpool_push()`` saves the local IRQ state and selects the current raw CPU
slot. Rust reserves the tail with an acquire compare-exchange. It then stores
the object in the reserved entry and publishes the new sequence through
``last`` with release ordering. Rust preserves unsigned sequence arithmetic,
including short-sequence wraparound and the overrun diagnostic condition.

The two former inline entries use GPL exports in native builds. All six
native object-pool entries use the existing public object-pool GPL class.

Retained boundary
-----------------

``rust/kernel/objpool.rs`` owns all six production entry bodies and every
ring queue decision.

``include/linux/objpool-rust.h`` and ``lib/objpool.c`` retain only these
shared layout, architecture, topology, and allocation primitives:

* The packed ``objpool_slot`` and ``objpool_head`` layouts.

* IRQ-state save and restore.

* Current raw CPU identity and possible-CPU queries.

* The one-time overrun warning site.

* CPU-local slot and pointer-array allocation.

* ``vmalloc`` and ``kmalloc`` selection and slot release.

* Initialization callbacks, final cleanup callbacks, and their context.

* ``refcount_t`` transitions.

These helpers do not scan the ring, advance a sequence, select an entry,
reserve a slot, publish an object, or choose the pool release decision.

Native builds exclude the complete C pop and push implementations through
``CONFIG_RUST_OBJPOOL``. A Rust-enabled fallback build keeps
``CONFIG_RUST_OBJPOOL=n`` and uses the complete C implementation. C-only
builds retain the same implementation.

Failure behavior
----------------

The pop path returns a null pointer when no possible-CPU slot contains an
available object. The push path returns zero after publication.

The ring sequence is a 32-bit counter and can wrap. The gap and tail
difference checks use unsigned wrapping arithmetic. A detected overrun calls
the original one-time warning site. The existing overrun stress cases
exercise this condition without losing objects.

The eighth focused KUnit case starts four workers. Each worker performs 1000
pop and push cycles on shared markers. Empty-pop retries do not complete a
cycle. The case requires all workers to complete, exactly 4000 successful
cycles, zero errors, and no marker corruption.

Validation gate
---------------

The package must pass these checks:

* Native debug, Rust fallback debug, C-only debug, KASAN debug, and
  PREEMPT_RT with lockdep.

* SMP1 and SMP4 boots for every configuration.

* Eight focused cases on every boot and a four-worker concurrent case.

* Native, fallback, and C-only SMP4 object-pool stress modules.

* Native SMP4 adjacent rethook and kprobes consumers.

* Symbol ownership, GPL export class, external module ABI, and disassembly
  checks.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, five ``W=1`` builds, strict
  checkpatch, changed-line clang-format, and ``git diff --check``.

Validation record
-----------------

The ten focused production boots passed all eight cases, for 80 passing
cases. No log contains a KASAN report, lockdep complaint, ``BUG``, Oops, RCU
stall, or panic.

Native SMP4 ``kprobes_test`` passed 7 of 7 cases. This run exercised rethook
and its object-pool consumer.

Native, fallback, and C-only SMP4 stress runs completed all ten synchronous,
interrupt, asynchronous, overrun, slab, and ``vmalloc`` cases. Every case
reported a zero kmalloc difference and a zero vmalloc difference. The
overrun cases intentionally recorded expected misses. The stress module
returns ``-EAGAIN`` after it completes, so initramfs module insertion reports
status 11 by design.

Native ``rust/kernel.o`` defines all six public entries. Native
``lib/objpool.o`` defines none of them. Fallback and C-only objects define the
four out-of-line entries and compile the pop and push state paths inline.

Native ``Module.symvers`` records all six entries as ``EXPORT_SYMBOL_GPL``.
Fallback and C-only ``Module.symvers`` files record the four out-of-line
entries. Their pop and push calls compile inline. An external GPL module
builds against each configuration and references all six entries. Native
imports all six symbols. Fallback and C-only import the four out-of-line
symbols and compile the two state paths. Module post-processing reports no
warning.

Disassembly confirms direct Rust CPU traversal and ring compare-exchange
loops. It also confirms calls to the retained IRQ, CPU identity, and overrun
helpers. The C object no longer contains an object-pop forwarding helper.

The KASAN build emits one existing objtool noreturn warning for
``rust_maple_tree_store_complex()``. It is outside the object-pool delta.

Review conditions
-----------------

Reopen the retained boundary decision if any of these conditions changes:

* The packed ring layout, sequence encoding, or mask contract changes.

* Atomic ordering, compare-exchange, or publication order changes.

* Possible-CPU traversal or current-CPU identity changes.

* The overrun diagnostic condition or report frequency changes.

* Rust stops defining a public object-pool entry.

* A C helper starts to select a slot, advance a sequence, read an entry, or
  publish an object.

* A fallback object starts to use a native Rust object-pool symbol.

* The GPL export class changes.

* Another architecture or debug configuration passes the complete validation
  gate.
