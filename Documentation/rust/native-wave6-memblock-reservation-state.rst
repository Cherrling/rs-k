.. SPDX-License-Identifier: GPL-2.0

Wave 6 memblock reservation state
=================================

Scope
-----

This optional package moves memblock reservation admission, boot-memory free
dispatch, reserved-flag selection, and post-boot free policy to Rust.

Rust directly defines these production entries:

* ``__memblock_reserve()``.
* ``memblock_free()``.
* ``memblock_phys_free()``.
* ``memblock_reserved_mark_noinit()``.
* ``memblock_reserved_mark_kern()``.

C callers enter the Rust bodies directly when
``CONFIG_RUST_MEMBLOCK_RESERVATION_STATE`` is enabled. The complete original C
implementation remains available when the option is disabled.

The five entries are unexported. Helpers, test controls, and the KUnit suite
also remain unexported.

Ownership
---------

Rust owns reservation admission and propagation of the range-add result. A
zero-size request remains a successful no-op after the retained diagnostic.

Rust owns virtual and physical free dispatch. A null virtual reservation
returns without conversion. A valid virtual reservation is converted to a
physical range and enters the physical free implementation.

Rust owns the post-boot decision to remove the range from the reserved
memblock type. Removal occurs before slab availability or while the
architecture retains memblock state.

Rust owns the decision to return reserved pages to the buddy allocator. Release
occurs only after slab availability.

Rust owns the two reserved flag selections. The no-init entry selects
``MEMBLOCK_RSRV_NOINIT``. The kernel entry selects ``MEMBLOCK_RSRV_KERN``.

C retains the following boundaries:

* The ``struct memblock``, ``struct memblock_type``, and
  ``struct memblock_region`` layouts.
* Static, expanded, and slab-backed region arrays.
* Range capacity, overlap, isolation, split, insert, remove, and merge rules.
* Array growth and allocation.
* Architecture-kept and memory-hotplug lifetimes.
* Virtual and physical address conversion.
* Page conversion, poisoning, and buddy release.
* Kmemleak integration.
* Memblock debug formatting.
* The complete C fallback.

The package uses 11 narrow C helpers. Each helper maps one range operation,
section-compatible diagnostic, address conversion, policy read, page release,
kmemleak operation, or reserved-type access. No helper selects reservation
admission, free policy, or a reserved flag.

Section behavior
----------------

The original entries use ``__init_memblock``. That macro is empty when
``CONFIG_ARCH_KEEP_MEMBLOCK`` or ``CONFIG_MEMORY_HOTPLUG`` retains memblock
state. Otherwise it selects init text.

The Rust definitions and the range helpers follow the same condition. In a
production image without either retaining option, the five entries and their
init-only helpers are in ``.init.text``. In a retained-state or KUnit image,
they remain in normal text.

The focused KUnit option depends on ``MEMORY_HOTPLUG`` or
``ARCH_KEEP_MEMBLOCK``. KUnit runs after init memory is released. The
dependency keeps the retained range primitives valid for post-boot tests.

Free behavior
-------------

The physical free path first removes the range from kmemleak tracking. It then
checks whether the reserved memblock copy must be removed. If the slab
allocator is unavailable, Rust removes the reserved range. If the architecture
keeps memblock state, Rust also removes it.

The buddy-release path runs only when the slab allocator is available. It
passes the original base and size to the retained reserved-area release
primitive.

The virtual free path preserves the original caller address in diagnostics.
The physical free path also preserves the address of its direct caller, which
is the Rust virtual free entry when that path is used.

Focused tests
-------------

``CONFIG_MEMBLOCK_RESERVATION_STATE_KUNIT_TEST`` registers the
``memblock-reservation-state`` suite.

The suite has 11 cases:

1. Nonempty synthetic reservation.
2. Zero-size reservation.
3. Interior removal and range splitting.
4. No-init reserved marking.
5. Kernel reserved marking.
6. Post-boot reserved-range removal policy.
7. Post-boot buddy-release policy.
8. Production empty and null paths.
9. One-shot failure injection for all five production entries.
10. Stage coverage, bounds, failure consumption, and reset.
11. Four concurrent observers.

SMP1 runs ten cases and skips only the concurrency case. SMP4 runs all 11.

Validation
----------

The final matrix uses eight W=1 configurations:

* Native.
* Fallback.
* C-only.
* KASAN fallback.
* KASAN native.
* KCSAN.
* PREEMPT_RT with lockdep.
* Production.

Native, KASAN native, KCSAN, and PREEMPT_RT run the focused suite at SMP1 and
SMP4. These eight boots pass 84 focused cases and skip four SMP1 concurrency
cases. KCSAN also runs two additional SMP1 and SMP4 rounds. Those four boots
pass 42 cases and skip two SMP1 concurrency cases.

All seven test configurations run the ``page_alloc_free``,
``page_frag_lifecycle``, and ``vmalloc_area_lifecycle`` adjacent suites at
SMP1 and SMP4. The 14 configuration and CPU cells pass 424 adjacent cases.
The selected focused, stability, and adjacent matrix passes 550 cases.

Fallback and C-only retain the complete C implementation and use no native
memblock helper. Production runs with KUnit disabled and tests the init-text
ownership path. SMP1 and SMP4 reach the expected missing-root-filesystem
panic.

Native configurations define all five production entries in
``rust/kernel.o``. The native C object retains the 11 helpers and no selected
production entry. Production places the five Rust entries and their init-only
helpers in ``.init.text`` without a modpost warning. ``Module.symvers``
contains no production, helper, test-control, or suite symbol. Modpost rejects
imports of all five production entries.

KASAN retains four known unrelated frame-size warnings in the fallback build.
KASAN native, KCSAN, and PREEMPT_RT with lockdep report no package
diagnostic. KCSAN runs with ``nohz=off``.

Rustfmt, Native and Production Clippy, Rustdoc, changed-line clang-format,
strict checkpatch, and ``git diff --check`` pass. The Rust Sphinx target has
two existing documentation-label warnings outside this package.

Risks
-----

The reservation risk is a lost range-add error or a successful result after a
partial insert.

The free risk is a buddy release before the slab allocator owns the pages or a
reserved-state removal in the wrong lifetime.

The section risk is an early-only entry left reachable after its memblock state
is discarded.

The exit condition is one native definition for every selected entry, a
complete C fallback, matching section ownership, and a clean focused,
adjacent, diagnostic, symbol, documentation, and production boot matrix.
