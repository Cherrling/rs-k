.. SPDX-License-Identifier: GPL-2.0

Wave 6 generic XDP action state
===============================

Scope
-----

This optional package moves generic XDP action selection and direct transmit
ownership to native Rust.

Rust directly defines two production entries:

* ``do_xdp_generic()``.
* ``generic_xdp_tx()``.

Rust owns the action table, invalid and aborted diagnostics, BPF network
context lifetime, redirect failure handling, direct transmit queue decisions,
and final socket-buffer release.

C retains skb headroom and copy preparation, BPF program execution, redirect
queues, transmit locks and driver callbacks, tracepoints, statistics, and the
complete fallback.

Entry audit
-----------

``do_xdp_generic()`` is an exported generic-XDP production entry. It runs one
program and turns its verdict into packet pass, drop, redirect, or direct TX.

``generic_xdp_tx()`` is a production transmit entry used by generic XDP,
device-map redirect, and CPU-map redirect. It selects a queue, transmits under
the hard TX lock, and releases a frame that the driver did not complete.

``bpf_prog_run_xdp()`` is a static inline wrapper. It is not an out-of-line
entry and remains part of the retained BPF execution primitive.

``xdp_do_redirect()``, ``xdp_do_redirect_frame()``, and ``xdp_do_flush()`` are
real exported entries. They own redirect-map queues and deferred flush state.
This package audits them but does not select them. A later redirect-queue
package must move their target selection, queue ownership, and flush order.

Action ownership
----------------

Rust classifies every verdict before it changes socket-buffer ownership.

.. list-table::
   :widths: 17 24 59
   :header-rows: 1

   * - Verdict
     - Result
     - Ownership and diagnostics
   * - ``XDP_PASS``
     - Pass
     - The skb remains owned by the receive path.
   * - ``XDP_DROP``
     - Drop
     - Rust releases the skb once and clears the caller pointer.
   * - ``XDP_ABORTED``
     - Drop
     - Rust emits the exception trace and releases the skb.
   * - ``XDP_TX``
     - Drop after TX
     - The transmit path consumes or retains the skb. Rust returns
       ``XDP_DROP``.
   * - ``XDP_REDIRECT``
     - Drop after redirect
     - The redirect path consumes the skb on success. Rust releases it on
       failure and returns ``XDP_DROP``.
   * - Invalid value
     - Drop
     - Rust emits the invalid-action warning, emits the exception trace, and
       releases the skb.

The BPF network context starts before skb preparation and BPF execution.
Action drops occur before context clear, which preserves the original callback
visibility. Redirect failure and direct TX complete before context clear.

Rust clears the context on every return path. A nested context remains owned by
its outer caller.

Direct transmit
---------------

``generic_xdp_tx()`` selects the transmit queue and current CPU. Rust acquires
the hard TX lock and checks whether the queue is frozen or stopped.

If the queue is ready, Rust starts the driver transmit operation and asks the
retained completion primitive whether the driver consumed the skb. An
unconsumed frame emits the XDP TX exception, increments the device TX drop
counter, and releases the skb after the lock is released.

The helper boundary does not decide whether to transmit or release a frame. It
performs one queue selection, lock, hardware callback, completion query,
diagnostic, statistic, or free operation.

Retained boundary
-----------------

``rust/kernel/xdp_action_state.rs`` defines the production entries.
``include/linux/xdp-action-state-rust.h`` publishes the helper and test ABI.
The existing network headers publish the production entry signatures.

Sixteen helpers expose:

* BPF network context set and clear.
* Generic XDP preparation and program execution.
* Generic redirect dispatch.
* skb device access.
* Invalid-action warning and XDP exception tracing.
* Reason-coded skb release.
* Transmit queue selection and current-CPU access.
* Hard TX lock and unlock.
* Queue-ready, driver-start, and completion queries.
* Transmit exception, statistic, and final-release operation.

The helpers do not select a verdict, decide context order, decide redirect
success, decide whether to release a transmit frame, or forward a selected
production entry to C.

Failure behavior
----------------

An skb preparation failure returns ``XDP_DROP``. Rust then releases the live
skb with the action-drop path.

A failed generic redirect returns ``XDP_DROP`` and releases the skb with
``SKB_DROP_REASON_XDP``. A successful redirect transfers skb ownership and
leaves no retained reference.

The focused ownership test takes one extra skb reference. Each drop verdict
removes exactly one reference and clears the caller pointer. The test releases
the remaining reference afterward.

Validation gate
---------------

``CONFIG_XDP_ACTION_STATE_KUNIT_TEST`` registers the ``xdp-action-state``
suite.

The suite has five cases:

1. Every valid verdict, invalid verdicts, redirect success, and redirect
   failure in the shared action table.
2. The public ``do_xdp_generic()`` null-program path and context reset.
3. Real classic BPF programs for PASS, DROP, ABORTED, redirect failure, and an
   invalid verdict through the public entry.
4. Drop ownership for ``XDP_DROP``, ``XDP_ABORTED``, and invalid verdicts.
5. Four concurrent action planners.

SMP1 runs four cases and skips the four-worker case. SMP4 runs all five.

The focused run passed four cases at SMP1 with one expected skip. SMP4 passed
all five cases.

The package validation matrix uses Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production configurations with
``LLVM=1 W=1``.

Native, KASAN Native, KCSAN, and PREEMPT_RT passed the focused suite at SMP1
and SMP4. KCSAN also passed two stability rounds. The 12 boots passed 54 cases
with six expected SMP1 concurrency skips.

All seven test configurations passed the ``network_rx_dispatch``,
``network_tx_qdisc``, ``skb_fragment_lifecycle``, and ``skb_lifecycle``
adjacent suites at SMP1 and SMP4. The 56 boots passed 630 cases with no
skips.

Native Rust defines both selected entries in ``rust/kernel.o``. Native
``net/core/dev.o`` defines none of them and defines only the retained helpers.
Fallback and C-only configurations retain both C implementations.

``do_xdp_generic()`` retains its GPL export. ``generic_xdp_tx()`` remains
unexported. A GPL external-module probe linked against ``do_xdp_generic()``.
Native and Production Clippy, Rustdoc, targeted Rustfmt, changed-hunk
clang-format, focused Rust Sphinx, and ``git diff --check`` passed.
Production SMP1 and SMP4 reached only the expected missing-root panic.

Risks
-----

The action risk is a wrong ownership decision for pass, drop, redirect, or TX.
The context risk is a return path that leaves the current BPF context set.
The transmit risk is a released driver-owned frame or a retained unconsumed
frame. The diagnostic risk is a missing or reordered invalid-action warning
and exception trace.

The exit condition is one native definition for both entries, a complete C
fallback, balanced skb ownership, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and Production boot matrix.
