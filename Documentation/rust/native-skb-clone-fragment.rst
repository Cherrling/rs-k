.. SPDX-License-Identifier: GPL-2.0

Native Rust skb clone and fragment state
========================================

Status and scope
----------------

The ``CONFIG_RUST_SKB_CLONE_FRAGMENT`` option selects native Rust for
private-head skb copies, head expansion, full-copy expansion, fragment
splitting, fragment shifting, and shared-head uncloning. The option depends on
``CONFIG_NET``, ``CONFIG_RUST``, and ``CONFIG_RUST_SKB_LIFECYCLE``. The complete
C implementation remains available when this option is disabled or
``CONFIG_RUST`` is disabled.

Entry points and ownership
--------------------------

Rust directly defines:

* ``__pskb_copy_fclone()``

* ``pskb_expand_head()``

* ``__skb_unclone_keeptruesize()``

* ``skb_copy_expand()``

* ``skb_split()``

* ``skb_shift()``

Rust owns allocation-size decisions, linear copy order, paged fragment and
frag-list reference acquisition, zero-copy sharing, allocation failure
unwind, head publication, header-offset movement, true-size adjustment,
fragment split boundaries, partial page splits, fragment transfer, coalescing,
compaction, and rollback.

The ordinary exports are ``__pskb_copy_fclone()``, ``pskb_expand_head()``,
``skb_copy_expand()``, and ``skb_split()``. ``__skb_unclone_keeptruesize()``
and ``skb_shift()`` remain unexported.

Retained C boundaries
---------------------

``include/linux/skb-clone-fragment-rust.h`` defines the narrow helper ABI.
Rust uses the helpers for shared layouts, allocator access, linear copies,
page and frag references, zero-copy conversion, orphan callbacks, checksum
state, header-offset updates, and page-pool recycling.

C retains the skb and shared-info layouts. C also retains slab and page
allocation, page and netmem reference primitives, zero-copy conversion,
fragment orphan callbacks, checksum state, page-pool recycling, DMA, and
hardware boundaries.

Native ``net/core/skbuff.o`` contains no definition of the six selected
entries. It retains export metadata for the four ordinary exports and
internal call relocations. Fallback and C-only ``net/core/skbuff.o`` retain
all six definitions.

Copy transitions
----------------

``__pskb_copy_fclone()`` gives the new skb a private linear head and shares
the paged tail. Every copied fragment publishes its destination slot before
its source reference is acquired. A failure after that point is released
through the destination fragment count.

The frag-list pointer is published only after the clone header checkpoint.
Every list member then receives one shell reference. A failure before list
reference acquisition leaves no list pointer in the destination.

``pskb_expand_head()`` keeps the new head unpublished until every source
reference has moved. The old shared data is released only after fragment,
frag-list, and zero-copy references have been acquired. An allocation or
orphan failure leaves the original skb unchanged.

On ``NET_SKBUFF_DATA_USES_OFFSET`` builds, ``skb->head`` remains the allocation
base. ``skb->data`` and ``skb->tail`` move by ``nhead`` while ``skb->end``
remains the allocation-relative shared-info offset. The shared-info prefix is
copied to ``data + SKB_WITH_OVERHEAD(allocation_size)``.

``skb_copy_expand()`` computes the source header-copy extent before touching
the destination. It copies only after the destination reserve and length are
published. Any failure after the private copy exists releases the complete
new skb.

Split and shift transitions
---------------------------

An inside-header split copies the remaining linear bytes, moves fragment
ownership without changing references, and clears the source paged length.
A paged split moves complete fragments without reference changes. A fragment
crossing the split boundary keeps its first extent in the source and receives
one new reference for the destination extent.

``skb_shift()`` rejects linear-source and zero-copy cases before changing
state. It checks target coalescing and capacity before uncloning either skb.
The target fragment count, coalesced reference drop, source compaction, shared
fragment flags, checksum state, and length accounting publish in that order.

``__skb_unclone_keeptruesize()`` restores the saved shared-info offset and
true size after head expansion. It moves the initialized shared-info prefix
to the restored end offset with an overlap-safe copy.

Failure injection
-----------------

``CONFIG_SKB_CLONE_FRAGMENT_KUNIT_TEST`` enables 80 stage counters and one-shot
failure checkpoints. The stages cover clone copy, head expansion, full-copy
expansion, inside-header split, paged split, partial coalescing, full and
partial fragment transfer, merge, compaction, checksum, flags, and length
publication.

Behavior cases run with either the C implementation or the native Rust
implementation selected. Rust-only failure injection runs only with the
native implementation.

Validation gate
---------------

The unit must pass:

* Native Rust, Rust fallback, and C-only builds.

* SMP1 and SMP4 boots.

* KASAN, lockdep, ``PROVE_LOCKING``, and PREEMPT_RT.

* Private-head copies with fragments and frag lists.

* Cloned head expansion, true-size preservation, and shared-head uncloning.

* Full-copy expansion of nonlinear skbs.

* Inside-header and inside-fragment splits.

* Full, partial, and coalesced fragment shifts.

* All 80 failure checkpoints and four concurrent work items.

* Symbol placement, export class, module ABI, and disassembly.

* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check``.

Validation results
------------------

Validation uses base commit
``833f8822d7e89caaaa83699991a03dff26424742``.

================  ==========================  =========================
Build             Runtime                     Result
================  ==========================  =========================
Native Rust       SMP1                        KUnit 11 of 11
Native Rust       SMP4                        KUnit 11 of 11
KASAN Rust        SMP1                        KUnit 11 of 11
KASAN Rust        SMP4                        KUnit 11 of 11
PREEMPT_RT        SMP1                        KUnit 11 of 11
PREEMPT_RT        SMP4                        KUnit 11 of 11
Fallback          SMP1                        KUnit 10 of 10
Fallback          SMP4                        KUnit 10 of 10
C-only            SMP1                        KUnit 10 of 10
C-only            SMP4                        KUnit 10 of 10
================  ==========================  =========================

Every boot completed without a failed KUnit case, BUG, oops, KASAN report, or
lockdep complaint. Fallback and C-only omit the Rust-only failure-injection
case. PREEMPT_RT validation also enables lockdep and ``PROVE_LOCKING``.

Native, fallback, and C-only production boots reached the expected
missing-root-filesystem panic on SMP1 and SMP4. Native ``rust/kernel.o``
defines all six entries. Native ``net/core/skbuff.o`` defines none.

Risk
----

A wrong paged or frag-list reference decision can free page or skb memory while
another owner still reads it. A wrong failure sequence can leak a fragment,
list member, page pool entry, or zero-copy user argument.

A wrong head publication order can calculate shared-info from a transient
head or end offset. A wrong split or shift boundary can duplicate an extent,
leave an unowned fragment, or report a length that disagrees with paged data.

Review conditions
-----------------

Reopen this boundary decision if any of these conditions changes:

* The skb, shared-info, fragment, frag-list, head-fragment, or page-pool layout
  changes.

* Fragment reference, orphan callback, zero-copy, checksum, or recycling
  semantics change.

* Head allocation, alignment, or ``SKB_WITH_OVERHEAD`` policy changes.

* Split or shift ownership rules change.

* Kernel Rust gains safe direct interfaces for a retained primitive.
