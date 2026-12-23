.. SPDX-License-Identifier: GPL-2.0

Wave 7 native netfilter verdict state
=====================================

Scope
-----

This package moves netfilter verdict evaluation and packet-list traversal
into native Rust.
``CONFIG_RUST_NETFILTER_VERDICT_STATE`` depends on ``RUST`` and
``NETFILTER=y``.
It is enabled by default when both dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these two production entries:

* ``nf_hook_slow()``
* ``nf_hook_slow_list()``

Both entries keep their ordinary ``EXPORT_SYMBOL()`` class.

Rust owns entry traversal, verdict classification, drop-error mapping,
packet consumption, queue continuation, packet-list ownership movement,
failure cleanup, and completion order.

Call composition
----------------

``nf_hook_slow()`` starts at the caller-supplied hook index and reads the
retained hook-entry count.
Rust owns the loop and every verdict transition.

For ``NF_ACCEPT``, Rust advances to the next retained entry.
For ``NF_DROP``, Rust consumes the packet with the netfilter-drop reason and
returns the encoded error.
An unencoded drop maps to ``-EPERM``.
For ``NF_QUEUE``, Rust calls the retained queue boundary.
A result of one continues traversal at the next entry.
Any other result ends traversal and returns that queue result.
For ``NF_STOLEN``, Rust returns the encoded error without releasing the
packet.
For any other verdict class, Rust emits the retained invalid-verdict
diagnostic and returns zero.
The entry returns one after every retained hook accepts the packet.

``nf_hook_slow_list()`` initializes a temporary accepted-packet list.
Rust removes one packet from the input list at a time, evaluates it through
``nf_hook_slow()`` at index zero, and appends only a result of one to the
temporary list.
When the input list is empty, Rust splices accepted packets back onto the
input list in original order.
Consumed packets do not enter the restored list.

Retained helpers
----------------

The package adds nine unexported helpers with the
``rust_helper_nf_verdict_`` prefix in ``net/netfilter/core.c``:

* ``rust_helper_nf_verdict_entry_count()`` reads the retained entry count.
* ``rust_helper_nf_verdict_call()`` invokes one retained hook callback.
* ``rust_helper_nf_verdict_queue()`` invokes the queue transition.
* ``rust_helper_nf_verdict_drop()`` releases a packet with the
  netfilter-drop reason.
* ``rust_helper_nf_verdict_warn_invalid()`` emits the fatal invalid-verdict
  diagnostic.
* ``rust_helper_nf_verdict_list_init()`` initializes a list head.
* ``rust_helper_nf_verdict_list_take_first()`` removes the first packet.
* ``rust_helper_nf_verdict_list_append()`` appends an accepted packet.
* ``rust_helper_nf_verdict_list_splice()`` restores accepted packets.

C retains the hook-entry, hook-state, packet, and list layouts.
C also retains callback invocation, packet release, queue integration, list
operations, invalid-verdict diagnostics, and complete fallback
implementations.
The helpers perform one retained operation.
They contain no verdict-selection or list-order policy.

Failure behavior
----------------

Verdict traversal does not publish intermediate state, so no rollback of
published data is required.
Rust still controls failure cleanup and continuation order.

A terminal queue failure consumes the packet reference.
Rust returns ``-EIO`` for an injected terminal queue failure and records one
consumed failure.
A later invocation without injection recovers and completes traversal.

List traversal isolates per-packet failures.
Accepted packets before and after a failed packet remain in original order.
A failed packet is removed from the restored list.
A later injected queue bypass keeps the packet and continues the verdict
sequence.

KUnit isolation
---------------

The ``netfilter_verdict_state`` suite has four common cases in
``lib/tests/netfilter_verdict_state_kunit.c``:

* Forward traversal and start-index entry cover accepted hooks and an empty
  hook-entry array.
* Drop and stolen verdicts cover unencoded and encoded error mapping and
  packet-reference consumption.
* Packet-list traversal covers three verdict classes, accepted ordering,
  packet release, and restored list membership.
* Four coordinated workers perform 64 packet and packet-list rounds each.

Four native-only cases cover:

* Terminal queue failure and later bypass recovery for one packet.
* Terminal queue failure and later bypass recovery for a packet list.
* Invalid-verdict completion without consuming the packet.
* Rust stage counters and ordered one-packet and list traces.

Rust adds nine focused controls with the prefix ``rust_nf_verdict_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``suppress_warn()`` isolate
  observation and diagnostics.
* ``queue_next()`` selects a terminal or bypass queue result.
* ``failure_count()`` consumes and reports terminal failure counting.
* ``count()``, ``trace_count()``, and ``trace_at()`` report stage and trace
  results.

The controls exist only with the native Rust implementation and focused
KUnit option.
The KUnit object is ``lib/tests/netfilter_verdict_state_kunit.o``.
Formal Fallback, non-direct KASAN, and C-only builds disable this option.
Their behavior runs use auxiliary ``fallback-test``, ``conly-test``, and
``kasan-test`` configurations.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
both selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN Rust objects define no package entry, helper,
or test control.
Both entries keep their original ordinary export class.
Every helper and test control remains unexported.

Build and runtime evidence
--------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep, and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
Final formal images are Native ``#5``, Fallback ``#2``, C-only ``#2``,
KASAN ``#2``, KASAN Native ``#3``, KCSAN ``#3``, PREEMPT_RT ``#3``,
and Production ``#2``.
Auxiliary Fallback, C-only, and KASAN test images are all ``#2``.

Native, KASAN Native, KCSAN, and PREEMPT_RT pass all eight cases at SMP1 and
SMP4.
Auxiliary Fallback, C-only, and KASAN test configurations pass the four
common cases at SMP1 and SMP4.
SMP1 skips only the four-worker concurrency case.
The 14 focused runs cover 88 selected cases.
They pass 81 cases, skip seven expected SMP1 cases, and report no failure.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

An adjacent Native SMP4 run executes the existing ``netfilter_hook_state``
suite and passes all seven cases.
This run exercises hook registration and removal in an image that also
contains the native verdict entries.

KASAN, KASAN Native, and the KASAN test configuration rebuild their package
Rust, C, and KUnit objects while applying a 2048-byte C frame-warning
threshold.
Their strict builds report no compiler diagnostic.
Every rebuilt object matches its 4096-byte object byte for byte.
The default restored objects match those archives byte for byte.
Focused and startup checks pass again after the restore.

Native and Production Clippy pass.
Their restored Rust objects match the final archives byte for byte.

All seven negative package gates reject their corrupt inputs: wrong export
class, helper count eight, wrong helper prefix, fallback Rust definition,
missing fallback C definition, missing Native Rust definition, and malformed
JSON.

Targeted Rustfmt passes the package Rust source.
Clang-format passes the new C header and KUnit source, and changed-hunk
clang-format leaves the two C implementation files unchanged.
Complete Rustdoc and focused Sphinx pass.
``git diff --check`` passes.
Strict patch and commit checkpatch report no errors, warnings, or checks
after ignoring the generic ``FILE_PATH_CHANGES`` new-file prompt.

Object and ABI evidence
-----------------------

The object audit covers 16 entry instances across the eight formal classes.
Direct Rust objects contain exactly two entries, nine production helpers
remain in the C object, and nine controls remain in each KUnit-enabled Rust
object.
Production and non-KUnit objects contain no control.
Fallback, non-direct KASAN, and C-only retain exactly two C entry bodies and
no package helper.

The direct entry audit verifies 1693 combined disassembled instructions.
Each formal class contains one non-empty definition for each selected entry.
Both entries appear as ordinary exports in every ``Module.symvers``.
No helper, control, or boundary symbol is exported.

GPL and proprietary external modules both resolve
``nf_hook_slow()`` and ``nf_hook_slow_list()``.
The Production SMP4 image loads both modules with status zero.
A helper probe that references all nine helpers is rejected by modpost.
A control probe that references all nine controls is rejected by modpost.

Risk
----

A verdict-class defect can skip an accepted hook, return the wrong drop
error, continue after a terminal queue result, or consume a stolen packet.
A traversal defect can start at the wrong index, omit a final hook, or return
success before all entries accept.
A list defect can restore a consumed packet, reverse accepted order, or omit
an accepted packet after a failure.
A helper or fallback defect can hide an entry body, change an export class,
expose a helper or control, or move verdict policy into C.

Exit condition: Rust directly defines both production entries and owns every
verdict, queue, failure, list-order, and completion decision. C retains only
the named layout, callback, packet-release, queue, list, and diagnostic
boundaries with complete Fallback, non-direct KASAN, and C-only
implementations. Native, KASAN Native, KCSAN, PREEMPT_RT, and Production
must pass the symbol, focused, fallback, adjacent, concurrency, startup,
disassembly, lint, documentation, byte-comparison, external-module, and
package gates.
