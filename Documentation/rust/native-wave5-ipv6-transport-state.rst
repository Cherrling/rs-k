.. SPDX-License-Identifier: GPL-2.0-only

Wave 5 IPv6 transport dispatcher state
======================================

Scope
-----

This package moves IPv6 protocol and offload dispatcher registration into
native Rust. It selects ``CONFIG_RUST_IPV6_TRANSPORT_STATE`` and keeps the
complete C implementation available when the option is disabled.

The package covers protocol handler admission and removal, offload handler
admission and removal, duplicate rejection, and owner-checked removal.

Direct entries
--------------

Rust directly defines ``inet6_add_protocol()``, ``inet6_del_protocol()``,
``inet6_add_offload()``, and ``inet6_del_offload()``.

All four entries retain their ordinary ``EXPORT_SYMBOL()`` class. Native Rust
provides the production definitions, while fallback and C-only builds provide
the original C definitions.

Rust ownership
--------------

Rust owns duplicate detection, owner validation, successful admission, failure
rollback, removal result, and read-copy-update quiescence ordering.

C retains the ``inet6_protos`` and ``inet6_offloads`` arrays, protocol and
offload layouts, atomic compare-exchange, ``synchronize_net()``, and packet
dispatch policy. The helper ABI is in
``include/linux/ipv6-transport-state-rust.h``.

Failure behavior
----------------

Registration fails with ``-1`` when a dispatcher slot is occupied. Removal
fails with ``-1`` when the supplied handler does not own the slot.

The focused KUnit can fail protocol and offload registration after a handler
installs. Rust removes that handler, waits for readers, and returns ``-EIO``.
A second registration succeeds.

KUnit cases
-----------

The ``ipv6_transport_state`` suite covers protocol lifecycle, offload
lifecycle, duplicate rejection, wrong-owner removal, failure rollback, and four
concurrent workers for each dispatcher.

Native, KASAN, and PREEMPT_RT with lockdep include the failure-recovery case.
Fallback and C-only run the behavior and concurrency cases.

Validation record
-----------------

Native, Fallback, C-only, KASAN, PREEMPT_RT with lockdep, and Production
passed ``W=1`` builds. The ten-boot matrix covered each test configuration at
SMP1 and SMP4. It passed 46 cases with no failures and no skips.

Native, KASAN, PREEMPT_RT, and Production place all four direct entries in
``rust/kernel.o``. Fallback and C-only place all four entries in
``net/ipv6/protocol.o``. Every configuration reports the ordinary
``EXPORT_SYMBOL`` class in ``Module.symvers``.

The Production SMP4 image loaded a proprietary module that imports all four
entries. The module load status was zero. The final Production disassembly
shows protocol and offload compare-exchange, duplicate and owner-checked
returns, failed-registration rollback, and network quiescence on removal.

Clippy, Rustdoc, strict checkpatch, changed-line clang-format, Rust format
checks, Sphinx, and ``git diff --check`` passed.

Risk
----

A duplicate admission can replace another protocol owner. A wrong removal can
unpublish an active handler. Missing quiescence after removal can return a
handler to its module while packet readers still use it. A changed export class
can break existing external users.
