.. SPDX-License-Identifier: GPL-2.0-only

Wave 5 vmalloc sparse-area state
================================

Scope
-----

This package adds a second production layer to the native vmalloc area
migration. It selects ``CONFIG_RUST_VMALLOC_AREA_STATE`` when the earlier
lifecycle option is enabled.

The package moves sparse-area page mapping and unmapping policy into Rust.
The existing lifecycle package continues to own area creation, publication,
removal, and release.

Direct entries
--------------

Rust directly defines ``vm_area_map_pages()`` and
``vm_area_unmap_pages()``.

Both entries remain unexported. The complete C definitions remain available
when the state option is disabled.

Rust ownership
--------------

Rust owns sleep-state admission, reset-perm rejection, no-guard rejection,
sparse identity checks, total-page admission, range admission, error order,
mapping failure recovery, and map or unmap dispatch.

C retains the ``vm_struct`` and page layouts, page-table traversal,
protection values, virtual-range invalidation, cache flushing, TLB
maintenance, and diagnostics. The helper ABI is in
``include/linux/vmalloc-area-state-rust.h``.

Failure behavior
----------------

The focused KUnit state can fail sparse mapping after all validation passes.
The call returns ``-ENOMEM`` without touching the page table. A second call
uses the complete transition and succeeds.

Invalid flags return ``-EINVAL`` after the original one-time warning. A range
that exceeds physical memory returns ``-E2BIG``. A range outside the area
returns ``-ERANGE``. An invalid unmap range returns without a page-table
operation.

KUnit cases
-----------

The existing ``vmalloc_area_lifecycle`` suite gains these cases:

* Sparse two-page mapping, data access, unmapping, and area release.
* Reset-perm, no-guard, sparse, physical-count, and area-range rejection.
* Intercepted mapping failure and retry.
* Four concurrent sparse-area map and unmap workers.

Native, KASAN, and PREEMPT_RT with lockdep run 12 cases. Fallback and C-only
run 9 cases.

Validation record
-----------------

Native, Fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed SMP1 and
SMP4. The ten boots passed 108 cases with no failures and no skips.

Native, KASAN, PREEMPT_RT with lockdep, and production define both entries in
``rust/kernel.o``. Fallback and C-only define both entries in ``mm/vmalloc.o``
and define neither entry in the Rust object. ``Module.symvers`` contains
neither entry.

The Production SMP4 image loads an ordinary-export GPL module and a
load-safe proprietary probe. Both loads return status zero.

Reverse disassembly confirms sleep-state admission, three flag checks,
total-page and range admission, the failure return, and separate map and
unmap helper dispatch.

The package passes rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, W=1, strict checkpatch, the Kconfig symbol scan, and
``git diff --check``.

Risk
----

A wrong flag decision can map into a non-sparse or direct-map-sensitive
area. Wrong page admission can permit an unbounded mapping. Wrong range
admission can modify another virtual area. Wrong failure recovery can publish
a partial mapping. Wrong map or unmap ordering can leave stale translations
or release a live page.
