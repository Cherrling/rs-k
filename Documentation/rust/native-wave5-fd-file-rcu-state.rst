.. SPDX-License-Identifier: GPL-2.0

Wave 5 file-descriptor and lightweight file state
=================================================

Scope
-----

This package moves file-descriptor lookup, close-on-exec classification, and
lightweight file state decisions into native Rust. It is the third production
package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_FD_FILE_RCU_STATE``. It depends on Rust and
defaults to enabled.

Direct entries
--------------

The package moves ``files_lookup_fd_raw()``, ``files_lookup_fd_locked()``,
``close_on_exec()``, ``fd_empty()``, ``BORROWED_FD()``, ``CLONED_FD()``,
``fdput()``, and ``fdput_pos()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns descriptor-table selection, nospec index selection, returned-pointer
masking, locked lookup ordering, close-on-exec classification, empty and
borrowed and cloned state construction, reference-release decisions, and
position-unlock ordering.

C retains fdtable and file layouts, RCU and nospec primitives, lock checks,
bitmap primitives, file references, position unlocking, and the complete
module fallback.

Failure behavior
----------------

A task-scoped KUnit checkpoint can force a successful descriptor lookup to
return null. The next normal lookup uses the complete masked lookup path.

Focused tests
-------------

The ``fd_file_rcu_state`` suite covers positive and out-of-bounds raw and
locked lookup, close-on-exec transitions, empty and borrowed and cloned state,
release decisions, position-unlock ordering, forced failure recovery, and
four-worker descriptor lookup and classification stress.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and LLD
21.1.8, Rust 1.97.1, and QEMU 11.1.3.

The ten focused boots pass 51 cases with five expected SMP1 concurrency
skips. Five SMP4 adjacent boots pass 137 cases across descriptor, fdtable,
file lifecycle, execve transition, and task duplication suites.

Native, KASAN, PREEMPT_RT with lockdep, and production define all eight
entries in ``rust/kernel.o``. Fallback and C-only define none.

The helper ABI adds nine RCU, nospec, bitmap, lock, release, and ordering
helpers. Rust directly owns every selected entry. There are no C adapters,
tail-call forwarding wrappers, or post-processing callbacks for migrated
decisions.

The production image contains no fd-file test object or selector. No migrated
entry or helper is exported. Reverse disassembly shows the nospec mask and
pointer mask, locked lookup ordering, close-on-exec bitmap read, reference
flag test, and position-unlock-before-release sequence.

The complete eight-entry GPL module object builds against every
configuration and imports none of the migrated entries. Its original inline
code retains the pre-existing RCU and lock dependencies. A five-entry
load-safe proprietary light-state probe builds with no GPL-only dependency,
and the production SMP4 image loads the full module and proprietary probe
with both initialization paths returning zero.

The package passes targeted rustfmt, Clippy, Rustdoc, focused Sphinx,
clang-format, W=1 across all five configurations, strict checkpatch, and
``git diff --check``.

Risk: A wrong nospec mask can expose the wrong descriptor entry. A wrong
release bit can leak a file reference or release an unowned reference. A wrong
position-unlock order can leave the file position locked or release the file
too early. A layout or flag change can break loadable-module ABI.
