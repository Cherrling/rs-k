.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage F checkpoint
=========================

Scope
-----

Stage F moves the TCP send side into Rust. It covers socket identity and
connect, listener and accept transitions, message ownership, SKB clone and
fragment ownership, TCP output, retransmission, close, and timer policy.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
defines its production entries in Rust. Each package keeps complete C
fallback and C-only implementations.

The roadmap has 42 mandatory packages, with seven packages in each stage. The
Stage F package list is complete.

Package record
--------------

================================  ==============================  ==========================================
Order                             Package                         Commit
================================  ==============================  ==========================================
F36                               ``socket-bind-connect``         ``e4ef090c259a``
F37                               ``socket-listen-accept``        ``85e46486784b``
F38                               ``socket-sendmsg-recvmsg``      ``833f8822d7e8``
F39                               ``skb-clone-fragment``          ``908284292b23``
F40                               ``tcp-output-transition``       ``db3feb3e73ec``
F41                               ``tcp-retransmit-path``         ``a90b7ffce4d6``
F42                               ``tcp-close-timers``            ``e261f2ffec8f``
================================  ==============================  ==========================================

Rust now owns these production decisions:

* Local socket identity, bind conflict policy, connect validation, route
  selection, connect state publication, and failure unwind.
* Listen backlog changes, SYN and accept request construction, listener
  state, child publication, accept selection, and accept cleanup.
* Kernel and user message copy, control storage, ancillary data, send and
  receive state, batch results, timeout handling, and deferred errors.
* SKB clone policy, fragment ownership, header and payload attachment,
  shared-data transitions, and fragment release.
* TCP write-queue selection, MSS grooming, Nagle and TSO decisions, congestion
  checks, pending-frame dispatch, and output rollback.
* TCP retransmit selection, write-queue filtering, receive-window checks,
  fragmentation, collapse, ECN fallback, recovery state, and timer updates.
* TCP close transitions, FIN placement, receive draining, lingering and
  orphan policy, close destruction, write timeout, zero-window probes, and
  keepalive decisions.

C retains socket, TCP, SKB, page, and timer layouts. C also retains locks,
RCU, socket and page accounting, allocation, protocol callbacks, task and
waitqueue primitives, packet transmission, timers and callbacks, statistics,
BPF hooks, and complete fallback definitions.

Integrated runtime gate
-----------------------

The final Native image ran every Stage F suite group at SMP1 and SMP4. Each
group used a separate boot on the same image.

============================  ========  ========  ========
Suite                         SMP1      SMP4      Total
============================  ========  ========  ========
``socket_lifecycle``          13        13        26
``socket_bind_connect``       7         7         14
``socket_listen_accept``      8         8         16
``socket_sendmsg_recvmsg``    8         8         16
``skb_clone_fragment``        11        11        22
``tcp_output_transition``     6         6         12
``tcp_retransmit_path``       6         6         12
``tcp_close_timers``          8         8         16
============================  ========  ========  ========

The ten Native integrated boots reported 134 executions. All 134 passed.
None failed or skipped.

The focused package matrix ran separate package boots for every
configuration. It includes native behavior, every failure stage, and
concurrent worker cases.

================  ========  ========  ========
Configuration     SMP1      SMP4      Total
================  ========  ========  ========
Native            54        54        108
KASAN             54        54        108
PREEMPT_RT        54        54        108
C fallback        41        41        82
C-only            41        41        82
================  ========  ========  ========

The 70 focused suite boots reported 488 cases. All 488 passed. None failed
or skipped. The KASAN runs produced no KASAN report. The PREEMPT_RT lockdep
runs produced no dependency warning.

Production and symbol gate
--------------------------

Each package production configuration disables its focused KUnit tests. The
Native, fallback, C-only, KASAN, and PREEMPT_RT images start at SMP1 and SMP4
with ``kunit.enable=0``. Every boot reaches the expected missing-root-
filesystem panic.

Native ``rust/kernel.o`` defines each selected Stage F production entry once.
Native socket, SKB, and TCP objects contain undefined references or retained
C helpers, but no duplicate production definition. Fallback and C-only
objects retain the complete C definitions.

The existing public socket and TCP exports retain their ordinary export
classes. Internal Stage F entries and Rust test controls do not appear in
``Module.symvers`` or ``ksymtab``.

The F42 production audit found automatic GPL exports for seven internal
entries and seven test controls. ``rust/Makefile`` now masks those symbols.
The corrected production build defines seven entries, defines zero test
controls, and has zero package exports. The corrected KUnit build retains
direct test links and also has zero package exports.

Cross-package invariants
------------------------

The integrated tests check these Stage F contracts:

* Bind and connect publish local identity and connection state only after
  validation succeeds. Every rejected connect path releases locks, routes,
  ports, files, and socket ownership in the established order.
* Listener and accept publish a child only after request, protocol, and socket
  state are valid. A failed accept removes the request and releases the child.
* Message copy completes before ownership transfer. Partial batches report
  the accepted prefix and preserve the first deferred error.
* SKB clone and fragment operations preserve shared data, linear data, header
  ownership, and release order.
* Output removes an empty write tail only when sequence state permits it.
  Congestion, Nagle, TSO, and pending-frame decisions retain their order.
* Retransmit uses the selected write-queue head, receive window, and recovery
  state. Fragmentation and collapse preserve sequence coverage.
* Close publishes the selected TCP state before FIN placement. The FIN merge
  extends ``end_seq`` and ``write_seq`` in order.
* Close destruction releases the BH lock on every path, including the
  ``TCP_CLOSE`` destruction path.
* Write timeout, probe, and keepalive decisions preserve orphan, user-timeout,
  resource, callback, and timer rearm order.
* Complete C fallback and C-only builds retain the historical behavior.

Static gate
-----------

Focused Rustfmt, Clippy, Rustdoc, Rust Sphinx generation, strict checkpatch,
and ``git diff --check`` pass. The focused Sphinx build reports only the
existing cross-document warning for ``../process/kernel-docs``.

The F42 production and KUnit images pass full ``bzImage`` and module builds.
The final strict checkpatch reports zero errors, zero warnings, and zero
checks.

Gate decision
-------------

Stage F passes. All seven packages are complete. All Stage F suites pass at
SMP1 and SMP4 for Native, fallback, C-only, KASAN, and PREEMPT_RT lockdep
configurations. No Stage F package remains pending in the roadmap.

The six stage gates and all 42 planned production packages are now complete.
The TCP send-side boundary remains valid until socket layout, SKB ownership,
TCP sequence, congestion, timer, lock, callback, or packet-delivery contracts
change.
