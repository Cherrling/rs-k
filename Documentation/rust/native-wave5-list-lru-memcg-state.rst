.. SPDX-License-Identifier: GPL-2.0

Wave 5 list_lru memcg state
===========================

Scope
-----

This package moves memcg-aware list_lru slice selection and lock-state
handling into native Rust. It extends the earlier node-local list_lru
migration.

The package adds ``CONFIG_RUST_LIST_LRU_MEMCG_STATE``. It depends on
``CONFIG_RUST_LIST_LRU`` and defaults to enabled.

Direct entries
--------------

The package moves ``list_lru_lock()``, ``list_lru_unlock()``,
``list_lru_lock_irq()``, ``list_lru_unlock_irq()``,
``list_lru_lock_irqsave()``, and ``list_lru_unlock_irqrestore()``.

Built-in callers use the Rust bodies. Fallback builds retain the original C
lock and unlock implementations.

Rust ownership
--------------

Rust owns memcg-index lookup order, RCU lifetime, stale-slice detection and
rollback, skip-empty results, dying-memcg parent fallback, and selection
between plain, IRQ, and IRQ-save lock modes. Existing Rust add, delete, and
walk paths use the same lock state machine.

C retains list_lru and mem_cgroup layouts, xarray and kmem-cache index
access, RCU primitives, spinlocks and IRQ state, parent lookup, dying-state
checks, diagnostics, and the complete C fallback.

Failure behavior
----------------

Task-scoped KUnit checkpoints can mark a live slice as stale after it is
locked. The state machine must unlock the slice, release RCU, and either
retry the lock or return an empty result for a skip-empty walk. The next
public lock or walk call uses the complete transition.

Focused tests
-------------

The ``list_lru`` suite covers plain, IRQ, and IRQ-save lock modes, locked
slice identity, stale-slice rollback, skip-empty failure recovery, existing
add, delete, isolate, count, walk, retry, and stop statuses, and four-worker
stress.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the
focused suite at SMP1 and SMP4. Native, KASAN, and PREEMPT_RT passed 14 cases
on each boot. Fallback and C-only passed 13 cases on each boot. The ten
boots passed 134 cases with no skips.

Five final SMP4 boots after the last source change covered Native, fallback,
C-only, KASAN, and PREEMPT_RT with lockdep. They passed 68 cases with no
skips.

An additional KASAN configuration enables ``CONFIG_MEMCG`` and the new state
option. Its Rust crate, memcg-aware list_lru implementation, and test object
build with ``W=1``. Its final SMP4 boot passed 14 cases.

Native, KASAN, PREEMPT_RT with lockdep, and production define all six entries
in ``rust/kernel.o``. Fallback and C-only define none. The entries retain
their original unexported symbol class. Reverse disassembly confirms the RCU
lookup loop, stale-slice rollback, parent fallback, and all three lock modes.

The helper ABI adds only memcg lookup, state observation, RCU, spinlock, and
diagnostic primitives. There are no C adapters, forwarding wrappers, or
post-processing callbacks for the selected lock state.

A GPL lifecycle module calls the exported list_lru create, add, walk, delete,
and destroy paths. A proprietary module imports no migrated entry and no
GPL-only symbol. Both modules load in the production SMP4 boot with status
zero.

The package passes rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, W=1, strict checkpatch, the Kconfig symbol scan, and
``git diff --check``.

Risk: A wrong RCU order can expose a freed memcg slice. A missed stale-slice
check can modify a slice during reparenting. A wrong parent transition can
lock the child while its items move to the parent. A wrong IRQ mode can
restore interrupts early or unlock with the wrong primitive.
