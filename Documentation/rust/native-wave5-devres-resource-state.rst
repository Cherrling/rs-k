.. SPDX-License-Identifier: GPL-2.0-only

Wave 5 devres resource-list state
=================================

Scope
-----

This package adds native Rust ownership to the device resource-management
list. It selects ``CONFIG_RUST_DEVRES_RESOURCE_STATE`` and keeps the complete
C implementation available when the option is disabled.

The package covers generic resource-node insertion and exact-node removal.
Managed allocation, group boundaries, release callbacks, and final device
teardown remain in C.

Direct entries
--------------

Rust directly defines ``devres_node_add()`` and ``devres_node_remove()``.

Both entries remain unexported. Native Rust provides the production
definitions, while fallback and C-only builds provide the original C
definitions.

Rust ownership
--------------

Rust owns the IRQ-save lock scope, empty-state admission order, tail
insertion, reverse identity search, exact-node unlinking, removal logging
order, and the boolean removal result.

C retains the ``device`` and ``devres_node`` layouts, spinlock and intrusive
list primitives, trace and debug sinks, allocation, callback release, group
semantics, final device teardown, and diagnostics. The helper ABI is in
``include/linux/devres-resource-state-rust.h``.

Failure behavior
----------------

An unqueued node cannot enter the resource list. A non-empty node keeps the
original fatal contract because a second insertion would corrupt the
intrusive links.

A missing or foreign node makes removal return ``false`` without changing the
list. The focused KUnit can inject a failure after reverse lookup finds the
exact target. Removal returns ``false`` and leaves the node queued. A second
call without injection removes the node normally.

KUnit cases
-----------

The ``devres_resource_state`` suite covers tail ordering, foreign-node
rejection, repeated removal, reinsertion, failure recovery, and four
concurrent workers. Each worker repeatedly adds and removes two private
nodes against one shared device.

Native, KASAN, and PREEMPT_RT with lockdep include the failure-recovery case.
Fallback and C-only run the behavior and concurrency cases.

Validation record
-----------------

Native, Fallback, C-only, KASAN, and PREEMPT_RT with lockdep passed SMP1 and
SMP4. The ten boots passed 26 cases with no failures and no skips.

Native, KASAN, PREEMPT_RT with lockdep, and production define both entries in
``rust/kernel.o``. Fallback and C-only define both entries in
``drivers/base/devres.o`` and define neither entry in the Rust object. Both
production entries remain unexported and absent from ``Module.symvers``.

The Native SMP4 cross-layer boot passed the three devres cases and 13
``device-lifecycle``, ``platform-device-devm``, and ``root-device-devm``
cases. The Production SMP4 image loads a GPL module that imports
``devres_free()``. Modpost rejects the matching proprietary module because
the entry remains GPL-only.

Reverse disassembly confirms IRQ-save lock acquisition, log and empty-state
checks, tail insertion, reverse link traversal, exact identity comparison,
unlink, removal logging, lock restoration, and the exact-match return
decision.

The package passes rustfmt, Clippy, Rustdoc, focused Sphinx, changed-line
clang-format, W=1, strict checkpatch, the Kconfig symbol scan, and
``git diff --check``.

Risk
----

A wrong lock scope can interleave list mutation with release. A wrong
insertion may reverse resource unwinding. A wrong identity check can remove
another resource. A missed unlink can retain a released object. A wrong
return decision can make a Rust owner drop storage while the device still
references it.
