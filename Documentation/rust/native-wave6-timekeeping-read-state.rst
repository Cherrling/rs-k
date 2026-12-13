.. SPDX-License-Identifier: GPL-2.0

Native timekeeping read state
=============================

Scope
-----

This package moves the central timekeeping read paths to Rust. It is the sixth
package in Stage N of Wave 6.

``CONFIG_RUST_TIMEKEEPING_READ_STATE`` selects the Rust production entries. The
complete C implementation remains available when the option is disabled or Rust
is unavailable.

Direct entries
--------------

Rust defines these production entries:

* ``ktime_get_mono_fast_ns()``.
* ``ktime_get_raw_fast_ns()``.
* ``ktime_get_boot_fast_ns()``.
* ``ktime_get_tai_fast_ns()``.
* ``ktime_get_real_fast_ns()``.
* ``ktime_get_real_ts64()``.
* ``ktime_get()``.
* ``ktime_get_resolution_ns()``.
* ``ktime_get_with_offset()``.
* ``ktime_get_coarse_with_offset()``.
* ``ktime_mono_to_any()``.
* ``ktime_get_raw()``.
* ``ktime_get_ts64()``.
* ``ktime_get_seconds()``.
* ``ktime_get_real_seconds()``.
* ``__ktime_get_real_seconds()``.
* ``ktime_get_raw_ts64()``.
* ``getboottime64()``.
* ``ktime_get_coarse_real_ts64()``.
* ``ktime_get_coarse_real_ts64_mg()``.
* ``ktime_get_real_ts64_mg()``.
* ``ktime_get_coarse_ts64()``.
* ``ktime_get_update_offsets_now()``.

Rust owns fast latch retry, protected timekeeper snapshots, offset and coarse
selection, aggregate conversion, multigrain floor ordering, seconds access, and
hrtimer offset refresh.

Four entries remain unexported. Four entries retain ordinary exports. Fifteen
entries retain GPL-only exports, including ``getboottime64()``. Native export
metadata stays in ``rust/exports.c``. The complete C fallback retains the
original export metadata next to each definition.

Fast readers
------------

The five NMI-safe readers are compiled in a separate Rust object. Rust does not
provide a function attribute equivalent to the C ``notrace`` marker.

The separate object uses ``-Zpatchable-function-entry=0``. This removes the
instrumentation entry sites from every fast reader while the object retains one
direct Rust definition for each entry.

The timekeeper lookup, latch begin and retry, published-base selection, and
nanosecond conversion helpers are ``notrace``. The helpers expose one primitive
each and do not own latch retry or reader selection. The five GPL-only fast
reader exports remain in ``rust/exports.c`` because the automatic exporter scans
the main kernel Rust object.

Retained
--------

C retains the core and fast timekeeper layouts, clocksource read and conversion,
seqcount latch and protected read primitives, raw atomic access, warning
emission, scalar time conversion, and the no-instrument scalar accessor. C also
retains the complete fallback.

Nineteen narrow helper entry points expose one field, pointer, sequence, atomic,
warning, conversion, or clocksource operation each. A helper does not select a
clock domain, own a retry loop, compare multigrain candidates, refresh timer
offsets, or choose a failure transition.

Read ordering
-------------

Fast monotonic, raw, boot, TAI, and realtime reads use the latch-published
readout pair. The reader selects the pair from the latch sequence, computes the
nanosecond delta, and retries if the latch changes.

Protected realtime, monotonic, raw, coarse, seconds, boot-time, and multigrain
reads use the core seqcount. The reader does not publish a snapshot until the
sequence validates.

Multigrain coarse time compares the coarse realtime snapshot with the atomic
floor converted into realtime. Multigrain fine time attempts to publish a newer
monotonic floor and accepts the winning floor after a failed compare-and-swap.

Hrtimer offset refresh returns the monotonic base and replaces wall offsets only
when the clock-was-set sequence changes. Leap insertion subtracts one second from
the realtime offset.

Focused
-------

``CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST`` registers the
``timekeeping_read_state`` suite.

Native configurations run seven cases. Fallback and C-only configurations run
five cases. Coverage includes fast paths, timespec representations, wall
offsets, coarse and multigrain ordering, four concurrent workers, failure
injection, and stage counters.

Validation
----------

The focused suite must pass at SMP1 and SMP4. The complete Stage N timer matrix
must pass at SMP1 and SMP4.

Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT with lockdep, and production
configurations must pass W=1 builds. Symbol inspection must show one production
definition for each entry. The fast object must contain no patchable function
entries. Helpers and test controls must remain unexported.

Risks
-----

The NMI risk is an instrumented fast reader or a helper that loses the
``notrace`` contract. The sequence risk is a snapshot published before its
seqcount validates.

The multigrain risk is reversed floor ordering or a stale losing compare-and-swap
value. The offset risk is a missed clock-was-set update or a leap adjustment
applied before the threshold.

The no-instrument risk is an instrumentation call from
``__ktime_get_real_seconds()``. The export risk is a new helper or test symbol
that becomes visible to modules.

The exit condition is one production definition for each entry in every
configuration class and a clean focused, adjacent, diagnostic, ABI, and symbol
matrix.
