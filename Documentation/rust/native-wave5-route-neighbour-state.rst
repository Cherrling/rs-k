.. SPDX-License-Identifier: GPL-2.0

Wave 5 route and neighbour state
================================

Scope
-----

This package moves route-direction classification, neighbour key comparison,
confirmation, reference transitions, and event admission into native Rust. It
is the seventh production package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_ROUTE_NEIGHBOUR_STATE``. It depends on IPv4
networking, Rust, and native route and neighbour lifecycle ownership, and it
defaults to enabled.

Direct entries
--------------

The package moves ``rt_is_input_route()``, ``rt_is_output_route()``,
``neigh_key_eq32()``, ``neigh_key_eq128()``, ``neigh_confirm()``,
``neigh_release()``, ``neigh_clone()``, and ``neigh_event_send()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns input and output route-direction decisions, 32-bit and 128-bit
neighbour key equality, confirmation timestamp publication, reference
acquisition and release, final-destruction selection, neighbour use updates,
and event-state admission.

C retains route and neighbour layouts, key storage, refcounts, read-once
access, jiffies, event resolution, destruction, hash tables, locks, RCU,
timers, output paths, and the complete module fallback.

Failure behavior
----------------

Task-scoped KUnit checkpoints can stop each of the eight selected transitions
before it reads state. The next call uses the complete transition. Helper
events record route-direction, key-word, confirmation, reference, destruction,
use, state, and event-core observations.

Focused tests
-------------

The ``route_neighbour_state`` suite covers both route directions, matching and
mismatching 32-bit and 128-bit keys, null confirmation, confirmation
publication, reference acquisition and release, event-ready and event-needing
states, all eight forced failure recoveries, and four-worker stress.

Validation record
-----------------

The final validation uses Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3.

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the focused
suite at SMP1 and SMP4. The ten boots passed 41 cases with five expected SMP1
concurrency skips. Five adjacent SMP4 boots passed 62 cases across the route
and neighbour lifecycle and state suites.

Native, KASAN, PREEMPT_RT with lockdep, and production define all eight entries
in ``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported.

The helper ABI adds route-direction, key-word, confirmation, reference,
destruction, use, state, and event-core primitives. There are no C adapters,
forwarding wrappers, or post-processing callbacks for the selected decisions.
Reverse disassembly confirms route direction, key comparison, confirmation
ordering, reference transitions, use updates, and event admission.

The complete eight-entry GPL module builds against every configuration and
imports no migrated entry. A load-safe proprietary probe imports no migrated
or GPL-only entry. The production SMP4 image loads both modules and both
initialization paths return zero. The production image has no route and
neighbour state test object, suite, or selector.

The package passes targeted rustfmt, Clippy, Rustdoc, focused Sphinx,
clang-format, W=1 across six configurations, strict checkpatch, and
``git diff --check``.

Risk: A wrong route direction can misclassify ingress and egress. A wrong key
comparison can return a neighbour for another address. A wrong reference
transition can destroy a live neighbour or leak it. A wrong event predicate
can bypass resolution or start it for a usable entry.
