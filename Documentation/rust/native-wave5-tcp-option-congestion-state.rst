.. SPDX-License-Identifier: GPL-2.0

Wave 5 TCP option and congestion state
======================================

Scope
-----

This package moves TCP ECN mode classification, half-window packet sizing, and
retransmission timeout selection into native Rust. It is the sixth production
package in Stage F of Wave 5.

The package adds ``CONFIG_RUST_TCP_OPTION_CONGESTION_STATE``. It depends on
IPv4 networking, Rust, and native socket transport ownership state, and it
defaults to enabled.

Direct entries
--------------

The package moves ``tcp_ecn_mode_any()``, ``tcp_ecn_mode_rfc3168()``,
``tcp_ecn_mode_accecn()``, ``tcp_ecn_disabled()``,
``tcp_ecn_mode_pending()``, ``tcp_bound_to_half_wnd()``,
``tcp_rto_max()``, and ``tcp_rto_min()``.

Built-in callers use the Rust bodies. Loadable modules, fallback builds, and
C-only builds retain the original inline implementations.

Rust ownership
--------------

Rust owns ECN mode masks and exact-mode decisions, disabled and pending
classification, peer-window cutoff selection, packet-size clamping, stored
RTO reads, destination RTO precedence, and final timeout selection.

C retains TCP and inet connection socket layouts, ``READ_ONCE()`` field
access, destination cache and metric access, timers, TCP options, congestion
callbacks, packet paths, and the complete module fallback.

Failure behavior
----------------

Task-scoped KUnit checkpoints can stop each of the eight selected transitions
before it reads state. The next call uses the complete transition. Helper
events record ECN, window, header, RTO, and destination-metric reads.

Focused tests
-------------

The ``tcp_option_congestion_state`` suite covers all ECN mode combinations,
unrelated ECN flags, narrow and wide peer windows, retransmission timeout
reads, absent and locked destination metrics, all eight forced failure
recoveries, and four-worker stress.

Validation record
-----------------

The final validation uses Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3.

Native, fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed the focused
suite at SMP1 and SMP4. The ten boots passed 41 cases with five expected SMP1
concurrency skips. Five adjacent SMP4 boots completed with no failures across
the surrounding TCP suites.

Native, KASAN, PREEMPT_RT with lockdep, and production define all eight entries
in ``rust/kernel.o``. Fallback and C-only define none. No entry or helper is
exported.

The helper ABI adds TCP field, retransmission timeout, destination metric, and
test observation primitives. There are no C adapters, forwarding wrappers, or
post-processing callbacks for the selected decisions. Reverse disassembly
confirms the ECN mode masks, half-window arithmetic, header-size clamp, stored
RTO read, and destination override.

The complete eight-entry GPL module builds against every configuration and
imports no migrated entry. A load-safe proprietary probe imports no migrated
or GPL-only entry. The production SMP4 image loads both modules and both
initialization paths return zero. The production image has no TCP option test
object, suite, or selector.

The package passes targeted rustfmt, Clippy, Rustdoc, focused Sphinx,
clang-format, W=1 across six configurations, strict checkpatch, and
``git diff --check``.

Risk: A wrong ECN mask can select an incompatible negotiation mode. A wrong
window cutoff can over-segment a transport. A wrong RTO precedence can use an
unlocked destination metric or violate the configured minimum.
