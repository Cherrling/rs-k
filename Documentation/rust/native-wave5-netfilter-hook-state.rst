.. SPDX-License-Identifier: GPL-2.0-only

Wave 5 netfilter hook registration state
========================================

Scope
-----

This package moves netfilter hook registration and removal into native Rust.
It selects ``CONFIG_RUST_NETFILTER_HOOK_STATE`` and keeps the complete C
implementation available when the option is disabled.

The package covers single-family registration, INET dual-family registration,
single removal, hook-array registration, hook-array removal, partial
registration rollback, and removal ordering.

Direct entries
--------------

Rust directly defines ``nf_register_net_hook()``,
``nf_unregister_net_hook()``, ``nf_register_net_hooks()``, and
``nf_unregister_net_hooks()``.

All four entries retain their ordinary ``EXPORT_SYMBOL()`` class. Native Rust
provides the production definitions. Fallback and C-only builds provide the
original C definitions.

Rust ownership
--------------

Rust owns per-protocol dispatch, INET IPv4 and IPv6 fanout, rollback after a
failed second-family registration, forward-order batch registration,
forward-order removal, and partial-batch rollback.

C retains the ``netns_nf`` and ``nf_hook_ops`` layouts, hook arrays, storage,
priority insertion, mutex protection, RCU publication and reclaim, ingress
and egress accounting, jump-label state, queue-drop notification, and
per-protocol registration primitives. The helper ABI is in
``include/linux/netfilter-hook-state-rust.h``.

Failure behavior
----------------

An INET hook registers with IPv4 first and IPv6 second. If IPv6 registration
fails, Rust removes the IPv4 registration and returns the original error.

Hook-array registration returns the first error. Rust removes every preceding
entry before it returns. Batch removal processes entries in forward order.

The focused KUnit can fail IPv6 registration after IPv4 succeeds. It can also
fail a batch after the first entry registers. Both cases verify complete
rollback and a consumed failure injection.

KUnit cases
-----------

The ``netfilter_hook_state`` suite covers IPv4 lifecycle, INET dual-family
fanout, ingress rejection, batch lifecycle, batch rollback, injected failure
recovery, and four concurrent INET registrations.

Native, KASAN, and PREEMPT_RT with lockdep include the failure-recovery case.
Fallback and C-only run the behavior and concurrency cases.

Validation record
-----------------

Native, Fallback, C-only, KASAN, PREEMPT_RT with lockdep, and Production
passed ``W=1`` builds. The ten-boot matrix covered each test configuration at
SMP1 and SMP4. It passed 66 cases with no failures and no skips.

Native, KASAN, PREEMPT_RT, and Production place all four direct entries in
``rust/kernel.o``. Fallback and C-only place all four entries in
``net/netfilter/core.o``. Every configuration reports the ordinary
``EXPORT_SYMBOL`` class in ``Module.symvers``.

The Production SMP4 image loaded a proprietary module that imports all four
entries. The module load status was zero. The Native SMP4 adjacent run passed
seven netfilter hook cases and fourteen network receive dispatch cases.

Clippy, Rustdoc, strict checkpatch, changed-line clang-format, Rust format
checks, focused Sphinx, and ``git diff --check`` passed. The full Sphinx build
completed without a diagnostic for this page. Existing documentation-tree
diagnostics remain.

Risk
----

A lost IPv4 rollback leaks a registered hook after INET registration fails.
A batch rollback error leaves a partially registered array. Wrong removal
order can expose a stale callback while a later hook still depends on its
position. A changed export class can break existing external users.
