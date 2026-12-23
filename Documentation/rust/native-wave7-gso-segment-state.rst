.. SPDX-License-Identifier: GPL-2.0

Wave 7 native GSO segment state
===============================

Scope
-----

This package moves Ethernet and MAC GSO dispatch, length validation,
fragment-list conversion, partial-segment planning, output composition,
rollback, and completion into Rust.
``CONFIG_RUST_GSO_SEGMENT_STATE`` depends on ``NET`` and ``RUST``.
It is enabled by default when those dependencies exist.
Disabling the option restores complete C implementations.
C-only builds disable Rust migration.

Rust directly defines these seven production entries:

* ``skb_eth_gso_segment()``
* ``skb_mac_gso_segment()``
* ``__skb_gso_segment()``
* ``skb_gso_validate_network_len()``
* ``skb_gso_validate_mac_len()``
* ``skb_segment_list()``
* ``skb_segment()``

The three dispatch and complete-segmentation entries keep their ordinary
exports. The two validation entries and both composition entries keep GPL-only
exports.

Rust owns protocol selection, validation, feature admission, fragment-list
conversion, partial planning, segment composition, accounting order, rollback,
socket-ownership transfer, and completion.

Call composition
----------------

``__skb_gso_segment()`` copies packet headers when the checksum state requires
it. It applies device partial-feature admission, clears partial support when
the packet cannot accept it, resets the GSO callback and MAC state, and calls
the direct Rust ``skb_mac_gso_segment()`` entry. It warns on an unexpected
offload result without an error.

``skb_mac_gso_segment()`` resolves the network protocol, removes the MAC header
for the duration of dispatch, searches the RCU-protected offload list, invokes
the selected callback, restores the MAC header, and returns the callback
result.
``skb_eth_gso_segment()`` selects an offload by Ethernet protocol and invokes
its segmentation callback inside one RCU read section.

``skb_gso_validate_network_len()`` and
``skb_gso_validate_mac_len()`` compare a planned segment length with the
caller limit. For a normal GSO packet, Rust computes the transport, network,
or MAC segment length from retained header offsets.
For ``GSO_BY_FRAGS``, Rust walks the complete fragment list and checks each
segment candidate against the limit.

``skb_segment_list()`` turns the retained fragment list into a linked segment
list. Rust decides when each member needs a clone or header copy, preserves
the original list on allocation failure, adjusts headers and lengths, and
restores packet ownership on success.

``skb_segment()`` builds a segment plan, chooses partial or normal
segmentation, allocates each output packet, copies or shares payload data,
updates checksum and fragment accounting, and publishes the final linked
output list. Rust frees every partial output on failure and transfers socket
ownership from the input packet to the final output segment.

Retained helpers
----------------

The package adds 89 unexported helpers under the ``rust_helper_gso_`` prefix.
Thirty-three helpers live in ``net/core/gso.c`` and 56 live in
``net/core/skbuff.c``.

The 33 helpers in ``net/core/gso.c`` retain RCU read locking, offload traversal,
protocol and feature lookup, callback invocation, packet pull and push
primitives, MAC header state, checksum and GSO feature predicates, callback
field access, and standard error-pointer construction.
These helpers expose fixed packet and callback layouts.
Rust selects every protocol, admission, rollback, and completion transition.

The 56 helpers in ``net/core/skbuff.c`` retain packet and shared-info field
access, packet allocation, clone, copy, free, and reference operations,
checksum and copy primitives, fragment descriptors and reference accounting,
linearization, socket-ownership transfer, and diagnostics.
They also expose the packet lengths, headroom, headers, fragment flags, and
shared-info fields required by the segment plan.
They do not choose a segmentation path.

C retains packet, shared-info, offload, net-device, and GSO callback layouts.
C also retains page and fragment storage, allocation and release, packet
copying, checksum calculation, linearization, offload callbacks, hardware
alignment rules, and complete fallback implementations.

Rust ownership
--------------

Dispatch and validation
-----------------------

Rust controls each offload list walk, callback admission, RCU scope, header
temporarily removed for MAC dispatch, and result classification.
The C callback helper invokes only the selected callback from the retained
registration layout.

Rust evaluates the checksum state, device partial features, GSO feature
compatibility, callback-body initialization, MAC-header state, and the
bad-offload warning.
A missing protocol returns ``-EINVAL``.
An absent callback returns ``-EPROTONOSUPPORT``.
Allocation failures return ``-ENOMEM``.

Length validation uses retained header-offset reads and shared-info fields.
Rust owns the transport length from TCP, SCTP, or UDP metadata, adds the
network or MAC header span, and applies the strict greater-than limit.
For fragment-list packets, Rust owns the complete list walk and accumulates
the candidate length from each packet.

Fragment-list conversion
------------------------

Rust owns the fragment-list ownership conversion in ``skb_segment_list()``.
It removes the fragment list from the parent shared info before linking
members. For every shared member, Rust selects a clone and attempts an
unclone before publication.
Rust copies the parent header into each member, updates network, transport,
and MAC offsets, copies tunnel-header bytes, and checks whether each member
requires linearization.

On failure, Rust reconnects the remaining input list, resets the parent
``next`` pointer, frees only members already linked into the output list, and
returns ``-ENOMEM``.
On success, Rust subtracts the converted data and length from the parent,
clears GSO state, records the final member in ``prev``, linearizes the parent
when required, and acquires the returned parent reference.

Segment planning and composition
--------------------------------

``prepare_segment()`` reads the GSO size, type, fragment list, header offset,
tunnel length, packet length, and linear length.
Rust disables scatter-gather admission when a dodgy GSO packet contains a
fragment-list member that cannot use a head fragment.
It pushes the MAC offset, resolves the network protocol, evaluates checksum
features, and decides whether partial segmentation is available.

For partial segmentation, Rust validates a uniform fragment-list size when
the device does not advertise partial GSO.
It counts complete segments, limits the partial segment count, derives the
planned GSO size, and prepares a multi-packet plan.
Rust owns the oversized-GSO diagnostic and the conversion from an invalid
partial plan to a normal plan.

``finish_prepare()`` owns fragment orphaning, retained headroom and linear
position reads, and the initial fragment count.
``segment_one()`` owns allocation, source selection, shared-fragment cloning,
data copies, checksum selection, fragment trimming, zero-copy references,
fragment publication, length and truesize accounting, and per-segment commit
state.

Rust selects a fragment-list clone, an allocated segment, or a shared fragment
source for each output packet.
It chooses linear data copy, checksum copy, or shared page fragments from the
plan.
On every failure, ``skb_segment()`` frees all output segments already created
and returns the recorded negative error.
On success, Rust sets the head ``prev`` pointer to the tail, publishes partial
GSO state, clears the dodgy flag, transfers socket ownership, and returns the
head of the output list.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all seven selected entries.
Their C objects contain no package helper.
C-only has no Rust migration object.
Fallback and non-direct KASAN retain the Rust object but define no package
entry, helper, or test control in it.
All seven entries keep the original export class.
Every helper and test control remains unexported.

KUnit, failure, and isolation
-----------------------------

The package adds five common KUnit cases in
``lib/tests/gso_segment_state_kunit.c``. They run with the native Rust
implementation and every complete C implementation:

* Length validation checks network and MAC limits for a normal packet and a
  ``GSO_BY_FRAGS`` fragment list.
* Dispatch checks Ethernet, MAC, and complete GSO dispatch through a real
  registered offload.
* Fragment-list conversion checks parent reuse, three linked segment lengths,
  restored MAC headers, and copied header bytes.
* Partial segmentation checks a two-segment partial output, the last segment
  size, and the output-tail ``prev`` pointer.
* Four coordinated workers perform 64 complete segmentation rounds on
  independent packets.

The two native-only cases cover:

* Eight injected failures across validation, dispatch, planning, segment
  creation, and fragment-list conversion verify exact consumed-failure
  counting and successful recovery.
* Rust stage counters and ordered trace records verify validation, planning,
  creation, commit, and completion sequencing.

Rust adds eight focused KUnit controls with the prefix
``rust_gso_segment_test_``:

* ``reset()``, ``scope()``, and ``capture()`` select isolated observation.
* ``fail_next()`` injects one entry and transition failure.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report failure, stage, and trace results.

These controls live outside the 89 production helpers and are absent from
Production, fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/gso_segment_state_kunit.o``.
It exists in every build that enables the focused KUnit option, including
fallback and C-only builds that retain complete C implementations.
The final fallback, C-only, non-direct KASAN, and Production build classes
disable this option.
Their focused behavior runs use auxiliary ``fallback-test``,
``conly-test``, and ``kasan-test`` trees.

Test and build evidence
-----------------------

The final Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
Their final logs report no compiler warning or error.
The final formal images use image numbers 6, 3, 3, 6, 6, 5, 5, and 6 in that
order.

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the seven-case
suite at SMP1 and SMP4.
Auxiliary ``fallback-test``, ``conly-test``, and ``kasan-test`` trees pass the
five common cases at SMP1 and SMP4.
SMP1 skips the four-worker concurrency case.
The 14 focused runs execute 79 cases with no failure and seven expected SMP1
concurrency skips.

An adjacent Native ``net_core`` run passes all 12 cases. It directly exercises
no-GSO packets, linear and fragmented packets, pure and non-uniform fragment
lists, GSO partial, fragment-list conversion, and GSO by fragments.

All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Each check reaches only the expected missing-root panic and reports no other
runtime diagnostic.

KASAN, KASAN Native, and the KASAN fallback test tree rebuild their present
package Rust, GSO, skbuff, and KUnit objects with a 2048-byte warning
threshold.
All strict builds report no compiler diagnostic and every rebuilt object
matches its final 4096-byte object byte for byte.
The restored objects also match the saved final objects.
Focused and startup checks repeat successfully after the restore.

Object and export evidence
--------------------------

The final object audit covers eight formal classes and 56 entry instances
with no failure.
Native, fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production contain 859, 1408, 1439, 5730, 1170, 859, 859, and 633
instructions across their seven entry bodies.
The combined disassembled total is 12957 instructions.
Every entry body is non-empty.

Within the eight formal classes, the KUnit isolation audit finds the exact
eight Rust controls and one ``lib/tests/gso_segment_state_kunit.o`` object only
in Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, fallback, non-direct KASAN, and C-only contain no test control or
KUnit object.

Each final symbol table preserves the three ordinary exports.
Both validation entries and both composition entries preserve GPL-only
exports.
All 89 helpers and all eight controls receive no export.

Five external-module probes run against the final Production tree and its
formally generated symbol table.
The GPL probe resolves all seven production exports.
The proprietary probe resolves only the three ordinary exports and fails when
it references the four GPL-only entries.
The helper probe references all 89 helpers and fails modpost for every one.
The control probe references all eight controls and fails modpost for every
one.

All seven negative package gates reject their corrupt inputs: wrong export
class, helper count 88, wrong helper prefix, fallback Rust definition,
missing fallback C definition, missing Native Rust definition, and malformed
JSON.

Static validation evidence
--------------------------

The package Rust source passes direct Rustfmt.
Direct clang-format passes the new C header and KUnit source, and
changed-hunk clang-format covers the two C implementation files.
Native and Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict patch and commit checkpatch report no errors or warnings.
Strict checkpatch applies documented suppressions for file path changes,
open-ended lines, and the retained fatal invariant in
``rust_helper_gso_bug()``.

Review conditions
-----------------

* Reopen packet and shared-info access if a retained helper changes a packet
  field without a proven owner, lifetime, or rollback contract.
* Reopen offload admission if packet type, priority, callback presence, or
  RCU registration rules change.
* Reopen segment composition if allocation, sharing, checksum, or linearization
  semantics change.
* Reopen fallback isolation if a selected entry has a different ABI or export
  class in Rust and C.

Risk
----

A protocol or offload defect can select the wrong segmentation callback, omit
RCU protection, dispatch without MAC headers, retain altered MAC state, or
return the wrong error class.
A length defect can omit a tunnel or transport header, use the wrong network
or MAC span, skip a fragment-list member, or accept a segment above the limit.

An admission defect can accept an incompatible partial plan, retain
scatter-gather for a non-linear fragment member, lose a device partial
feature, or classify a dodgy packet incorrectly.
An allocation defect can link a failed packet, leak a clone, linearize after
publication, or return a partial output list.
An accounting defect can copy shared data twice, retain a fragment reference,
set the wrong checksum, overrun a segment, lose the tail pointer, or free an
owned packet.
A socket-ownership defect can transfer the release credit to the wrong
segment or retain the input owner after publication.

Exit condition: This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all seven entries, preserve three
ordinary exports and four GPL-only exports, retain exactly 89 helpers in C,
retain complete Fallback, non-direct KASAN, and C-only implementations, and
pass the symbol, disassembly, focused, fallback, adjacent, documentation,
lint, startup, byte-comparison, and package gates.
