.. SPDX-License-Identifier: GPL-2.0

Native skb fragment lifecycle
=============================

Status and scope
----------------

``CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE`` selects native Rust for RX fragment
coalescing, socket page-fragment refill, page-fragment append, paged skb
allocation, page-pool copy-on-write, and XDP copy-on-write admission. The
option depends on ``CONFIG_NET``, ``CONFIG_RUST``,
``CONFIG_RUST_SKB_LIFECYCLE``, and ``CONFIG_RUST_SKB_CLONE_FRAGMENT``. The
complete C implementations remain available when this option is disabled.

Rust directly defines these production entries:

* ``skb_coalesce_rx_frag()``.
* ``skb_page_frag_refill()``.
* ``skb_append_pagefrags()``.
* ``alloc_skb_with_frags()``.
* ``skb_pp_cow_data()``.
* ``skb_cow_data_for_xdp()``.

The ordinary exports are ``skb_coalesce_rx_frag()``,
``skb_page_frag_refill()``, ``alloc_skb_with_frags()``,
``skb_pp_cow_data()``, and ``skb_cow_data_for_xdp()``.
``skb_append_pagefrags()`` remains GPL-only.

Ownership
---------

Rust owns these production decisions:

* Fragment length, skb length, paged length, and true-size publication.
* Socket page reuse, stale page release, high-order allocation, and order-zero
  fallback.
* Fragment coalescing, managed zero-copy downgrade, reference acquisition,
  fragment capacity, and failed publication rollback.
* Paged allocation validation, page-order reduction, true-size charging, and
  complete allocation unwind.
* Page-pool copy validation, head construction, reserve and header order,
  linear and paged copying, header-offset adjustment, and final publication.
* XDP fragment capability rejection and copy-on-write dispatch.
* Every allocation, copy, and publication failure checkpoint.

C retains skb and shared-info layouts, page, page-fragment, and page-pool
layouts, BPF layouts, allocator access, page references, zero-copy conversion,
page-pool recycling, copy primitives, DMA, and hardware boundaries.

The helper ABI is in ``include/linux/skb-fragment-lifecycle-rust.h``. The
page-pool skb builder enters the required bottom-half scope around the NAPI skb
cache. The helper does not retain a second fragment state machine.

Fragment updates
----------------

``skb_coalesce_rx_frag()`` checks the requested length against the accounting
charge before it changes fragment state. It then grows the selected fragment,
the skb length and paged length, and the skb true size in that order.

``skb_page_frag_refill()`` first resets a single-user page whose offset reached
the end. A shared page is reused only when the requested size fits. Otherwise,
Rust releases the old page reference and starts a new allocation.

The refill path tries the build-time page order unless the high-order disable
key or the page allocator rejects the request. A rejected high-order request
falls back to order zero. The new page and size remain unpublished until the
allocation succeeds.

``skb_append_pagefrags()`` coalesces contiguous data with the final fragment
without taking another reference. A separate extent downgrades managed
zero-copy state before Rust acquires the page reference and fills the next
fragment slot. The capacity check leaves the skb unchanged when no slot is
available.

Paged allocation
----------------

``alloc_skb_with_frags()`` publishes ``-EMSGSIZE`` before validating the
maximum paged data length. After validation, it publishes ``-ENOBUFS`` and
allocates the linear skb head.

Rust reduces the allocation order until each requested page extent is useful.
A failed high-order allocation reduces the order and tries again. A failed
order-zero allocation releases the unpublished skb head. A failure after page
allocation releases the page before the skb.

Each accepted page becomes one fragment. Rust charges the complete page-order
size to the skb true size, reduces the remaining data length, and increments
the fragment count.

Page-pool copy-on-write
-----------------------

``skb_pp_cow_data()`` rejects data that cannot fit the linear head plus the
maximum fragment count. It allocates the page-pool head, builds an skb from
that head, reserves the requested headroom, copies the skb header, marks the
new skb for page-pool recycling, and copies the linear extent.

Rust copies and publishes the linear extent before it scans the paged tail.
Each tail extent gets a page-pool allocation, a published fragment slot, and a
fragment copy. Rust releases the complete new skb on failure. The original skb
is consumed only after the complete copy is ready, then Rust publishes the new
skb through the caller pointer.

``skb_cow_data_for_xdp()`` rejects a program without XDP fragment support
before it enters the page-pool path. An accepted request uses the build-time
XDP headroom and the same copy-on-write state machine.

Focused KUnit
-------------

``CONFIG_SKB_FRAGMENT_LIFECYCLE_KUNIT_TEST`` enables
``lib/tests/skb_fragment_lifecycle_kunit.c``. The suite has nine native cases:

* RX fragment coalescing.
* Page reuse, stale-page replacement, and refill.
* Fragment append, coalescing, and capacity rejection.
* Paged skb allocation and order reduction.
* Page-pool copy-on-write and data verification.
* XDP capability rejection and admission.
* Four concurrent fragment workers.
* High-order to order-zero fallback.
* All 45 failure checkpoints.

The behavior cases also run with the C fallback and a C-only build. Those
builds register seven cases. The high-order control and failure-injection
cases run only with native Rust.

Validation record
-----------------

Native, KASAN, and PREEMPT_RT with lockdep KUnit runs pass nine cases on SMP1
and SMP4. Fallback and C-only runs pass seven behavior cases on SMP1 and SMP4.

All ten production boots reach the expected missing-root-filesystem panic.
The KASAN boots report no KASAN failure. The PREEMPT_RT boots report no lock
dependency failure or NAPI cache context warning.

Native ``rust/kernel.o`` defines all six production entries. Native
``net/core/skbuff.o`` and ``net/core/sock.o`` contain references and the helper
ABI, but no duplicate production definitions. Fallback and C-only objects
retain the complete C implementations.

The six entries retain their historical ordinary or GPL-only export class.
The production linked image contains no skb fragment lifecycle test symbol.
None of the test controls enter ``Module.symvers``.

Risk and reopening conditions
-----------------------------

A wrong fragment update can overrun the fragment accounting or make the skb
length disagree with its data. A wrong refill decision can free a page still
used by another owner, while a wrong allocation unwind can leak a page or skb.

A wrong copy-on-write transition can publish a partial skb, copy from released
storage, or consume the source without replacing it. A wrong page-pool return
can recycle a page before all fragment users release it.

Reopen this boundary if skb, shared-info, page-fragment, page-pool, or BPF
layout requirements change. Also reopen it if page allocation flags, page
reuse policy, fragment limits, page-order selection, NAPI skb construction,
zero-copy conversion, page-pool recycling, copy order, or XDP admission
semantics change.
