.. SPDX-License-Identifier: GPL-2.0

Wave 5 socket transport and ownership state
===========================================

Scope
-----

This package moves message-peek offset classification and socket ownership
state decisions into native Rust. It is the fifth production package in Stage
F of Wave 5.

The package adds ``CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE``. It depends on
networking, Rust, and the native Rust socket lifecycle, and it defaults to
enabled.

Direct entries
--------------

The package moves ``sk_peek_offset()``, ``sk_peek_offset_bwd()``,
``sk_peek_offset_fwd()``, ``sock_owned_by_me()``,
``sock_not_owned_by_me()``, ``sock_owned_by_user()``,
``sock_owned_by_user_nocheck()``, and ``sock_release_ownership()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns message-peek classification, forward and backward offset
adjustment, zero clamping, socket ownership decisions, lockdep-check
ordering, and ownership release ordering.

C retains sock and socket-lock layouts, ``READ_ONCE()`` and ``WRITE_ONCE()``
field access, lockdep checks, network diagnostics, socket locks, the lockdep
release primitive, and the complete module fallback.

Failure behavior
----------------

Task-scoped KUnit checkpoints can stop each of the eight selected transitions
before it changes state or checks a lock. The next call uses the complete
transition. The ownership-ordering case records the dummy lock check, release
check, owner clear, and lockdep release sequence.

Focused tests
-------------

The ``socket_transport_owner_state`` suite covers peek and non-peek
classification, active and inactive offsets, backward underflow clamping,
forward adjustment, ownership checks with and without lockdep, all eight
forced failure recoveries, release ordering, and four-worker stress.

Validation record
-----------------

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep use Clang and LLD
21.1.8, Rust 1.97.1, and QEMU 11.1.3.

The ten focused boots pass 31 cases with five expected SMP1 concurrency
skips. Five adjacent SMP4 boots pass 80 cases across socket lifecycle, bind
and connect, listen and accept, send and receive, and transport ownership
suites.

Native, KASAN, PREEMPT_RT with lockdep, and production define all eight
entries in ``rust/kernel.o``. Fallback and C-only define none.

The helper ABI adds offset, ownership, lock-check, and release primitives.
Test-only event and failure controls use non-inline hooks so static KUnit
state stays in the helper object. There are no C adapters, forwarding
wrappers, or post-processing callbacks for the selected decisions.

The production image contains no socket transport test object, suite, or
selector. No migrated entry or helper is exported. Reverse disassembly shows
the ``MSG_PEEK`` test, offset arithmetic and clamp, ownership read, lock-check
ordering, owner clear, and lockdep release sequence.

The complete eight-entry GPL module object builds against every configuration
and imports no migrated entry. A load-safe proprietary light-state probe
imports no migrated or GPL-only entry. The production SMP4 image loads both
modules and both initialization paths return zero.

The package passes targeted rustfmt, Clippy, Rustdoc, focused Sphinx,
clang-format, W=1 across all six configurations, strict checkpatch, and
``git diff --check``.

Risk: A wrong ``MSG_PEEK`` classification can return an inactive offset. A
wrong offset operation can underflow or move the next read. A wrong ownership
read can misclassify user ownership. A wrong check or release order can
break lockdep state or release ownership too early.
