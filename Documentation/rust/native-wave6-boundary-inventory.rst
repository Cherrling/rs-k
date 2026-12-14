.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 6 retained-boundary inventory
==============================================

Purpose
-------

This page records every C or assembly boundary retained by a Wave 6 native
Rust package. Each boundary has an owner, a reason, a test, a risk, and an
exit condition.

A boundary is valid only when it is a layout, ABI contract, architecture
primitive, lock or RCU primitive, allocator or page-table primitive,
user-copy operation, callback ABI, hardware operation, or complete fallback.
A helper that selects production policy or forwards a production entry to C
is not a valid boundary.

Zone watermark state
--------------------

The package document is :doc:`native-wave6-zone-watermark-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zone and free-area layouts
     - MM
     - Shared allocator data
     - Focused suite and adjacent allocator suites
   * - Zone statistics and high-atomic counter
     - MM
     - Existing accounting primitives
     - Reservoir and fast-path cases
   * - Free-list membership and query
     - MM
     - Buddy allocator storage
     - Suitable-order and reservoir cases
   * - ``ALLOC_*`` ABI values
     - MM
     - C caller encoding
     - File-scope ``static_assert()`` checks
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only fast-path wrapper
     - MM
     - Reach the static fallback in C-only builds
     - KUnit matrix

The zone-layout risk is an offset or field change that makes Rust read the
wrong state. The statistic risk is a stat index or atomic-width mismatch. The
free-list risk is a membership or migration-type mismatch. The ABI risk is a
value drift between Rust and the C caller. The fallback risk is a missing or
partial C implementation.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. A new helper must replace
the boundary only when it moves the complete primitive, not an admission
decision.

The production entries and helpers remain unexported. The complete C fallback
is selected by ``CONFIG_RUST_ZONE_WATERMARK_STATE=n``.

Buddy block selection state
---------------------------

The package document is
:doc:`native-wave6-buddy-block-selection-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zone and free-area layouts
     - MM
     - Shared allocator data
     - Focused and adjacent allocator suites
   * - Free-list membership and first-page query
     - MM
     - Buddy allocator storage
     - Order-search and fallback cases
   * - Page-list detach and order expansion
     - MM
     - Buddy storage mutation primitive
     - Order-search and allocation suites
   * - Zone-locked trace event
     - MM
     - Existing tracepoint ABI
     - Diagnostic builds and code review
   * - Pageblock order and mobility policy
     - MM
     - Existing allocator policy reads
     - Claim-policy cases
   * - Migration-type and page-order values
     - MM
     - C caller and shared-layout contract
     - CMA, high-atomic, and build matrix
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only order-search entry
     - MM
     - Observe the shared Rust selector from KUnit
     - Native focused suite

The layout risk is a zone or free-area offset change that makes Rust read the
wrong list. The free-list risk is a membership, order, or migration-type
mismatch. The expansion risk is a detach or split primitive that publishes the
wrong remainder. The policy risk is a pageblock-order or mobility read that
selects a different claim decision. The ABI risk is migration-type or
page-order drift between C callers and Rust.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, and symbol matrix after a layout or contract change. The helpers
must retain one storage primitive or one policy read. A helper must not choose
a page, choose a fallback type, or forward a production entry to C.

The two production entries and six helpers remain unexported. The complete C
implementation is selected by
``CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE=n``.

Pageblock migratetype state
---------------------------

The package document is
:doc:`native-wave6-pageblock-migratetype-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Sparse-section and zone bitmap geometry
     - MM
     - Shared pageblock storage layout
     - Focused and adjacent allocator suites
   * - Pageblock bit count and word alignment
     - MM
     - Existing bitmap geometry
     - Build-time assertions and policy cases
   * - Consistent bitmap read
     - MM
     - Existing concurrency primitive
     - Read and failure-recovery cases
   * - Masked compare-exchange update
     - MM
     - Existing atomic bitmap primitive
     - Update helper and set-type cases
   * - Bit test, set, and clear
     - MM
     - Existing architecture bitmap operations
     - Standalone-bit access cases
   * - Pageblock and isolation warnings
     - MM
     - Existing diagnostic contract
     - Isolation configuration build and review
   * - Mobility policy read
     - MM
     - Existing allocator policy value
     - Normalization cases
   * - Migration, isolation, and bit constants
     - MM
     - Shared C caller contract
     - File-scope ``static_assert()`` checks
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only update wrapper
     - MM
     - Observe a non-zero in-word bit index from KUnit
     - Native focused suite

The layout risk is a sparse-section or zone bitmap offset change that makes
Rust access the wrong pageblock word. The bit-index risk is a mismatch
between the pageblock index, in-word index, and Rust flags. The atomic-update
risk is a mask shift or compare-exchange loop that changes an adjacent
pageblock. The isolation risk is a guard that returns before the original
masked update clears an active isolation bit. The warning risk is a changed
message or duplicate warning.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one mapping operation, one storage primitive, one policy read, or one
diagnostic. A helper must not choose a migration type, choose a standalone-bit
result, or forward a production entry to C.

The six production entries and eleven possible helpers remain unexported. Nine
helpers exist in every Native configuration. Two warning helpers exist only
with memory isolation. The complete C implementation is selected by
``CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE=n``.

Per-CPU allocator state
-----------------------

The package document is
:doc:`native-wave6-percpu-allocator-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Page, zone, free-area, and PCP layouts
     - MM
     - Shared allocator data
     - Focused and adjacent allocator suites
   * - Zone lock
     - MM
     - Existing interrupt-safe lock primitive
     - Bulk refill and concurrent allocation
   * - Per-CPU page lock and CPU pinning
     - MM
     - Existing local-lock contract
     - Refill, drain, and concurrent allocation
   * - ``__rmqueue()``
     - MM
     - Lower buddy removal primitive
     - Bulk refill
   * - Wave 5 page-list refill
     - MM
     - Earlier native page-list state
     - Refill and page allocation suites
   * - Wave 5 bulk release
     - MM
     - Earlier native free-list state
     - Decay and drain cases
   * - VM events and zone statistics
     - MM
     - Existing accounting primitives
     - Successful allocation and diagnostics
   * - ``ALLOC_*``, migration, and list values
     - MM
     - Shared C caller contract
     - File-scope ``static_assert()`` checks
   * - NUMA per-CPU layout access
     - MM
     - Existing topology storage
     - Zone and CPU drain cases
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only allocation and drain wrappers
     - MM
     - Reach static C fallback bodies from KUnit
     - Focused build and boot matrix

The layout risk is a PCP field or list offset change that makes Rust read or
update the wrong state. The locking risk is a missing CPU pin, zone-lock
misuse, or page-list unlock order change. The refill risk is a list index,
insertion-order, or accounting-order mismatch. The drain risk is a wrong
batch bound that leaves pages pending or releases too many pages at once. The
composition risk is a changed Wave 5 page-list or bulk-release contract.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one lock, primitive, layout operation, accounting operation, or read. A
helper must not select a list, choose a drain size, or forward a complete
production entry to C.

The five production entries, fifteen helpers, two test wrappers, and Rust
test controls remain unexported. The complete C implementation is selected by
``CONFIG_RUST_PERCPU_ALLOCATOR_STATE=n``.

Vmalloc address-space state
---------------------------

The package document is
:doc:`native-wave6-vmalloc-space-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Vmap area, node, rb-tree, and list layouts
     - MM
     - Shared address-space storage
     - Focused and adjacent vmalloc suites
   * - Free-area rb-tree augmentation
     - MM
     - Existing interval-tree primitive
     - Fit, search, and allocation cases
   * - Rb-tree and intrusive-list operations
     - MM
     - Existing storage primitives
     - Lookup, unlink, and merge cases
   * - Free, busy, and lazy node locks
     - MM
     - Existing concurrency boundaries
     - Failure recovery and four-worker concurrency
   * - Lower area allocation and split
     - MM
     - Existing page-size and allocator contract
     - Allocation and fit-classification cases
   * - Immediate free-area merge
     - MM
     - Existing augmented insertion primitive
     - Adjacent release and coalescing case
   * - Lazy page threshold and accounting
     - MM
     - Existing memory-pressure policy
     - Lazy release and scheduling cases
   * - Lazy workqueue and drain
     - MM
     - Existing workqueue primitive
     - Lazy threshold and drain case
   * - Vmap initialization and node geometry
     - MM
     - Existing topology storage
     - Lookup and node scan cases
   * - Encoded vmap-node identity
     - MM
     - Shared lazy-release format
     - Lazy node selection and file-scope checks
   * - Trace sinks
     - MM
     - Existing observability contract
     - Allocation and release cases
   * - KASAN population and reclaim notifier
     - MM
     - Existing allocation integration
     - Diagnostic build and native build matrix
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only merge and lazy wrappers
     - MM
     - Reach static allocator and workqueue state from KUnit
     - Native focused suite

The layout risk is a vmap-area, rb-tree, or list offset change that makes Rust
read or update the wrong interval. The search risk is a wrong augmentation
comparison, lower-bound update, or subtree rollback that hides a valid block
or selects a higher address. The fit risk is a wrong edge classification that
damages an adjacent area. The lookup risk is a node traversal order that misses
a spanning area. The release risk is a wrong busy-to-free order, failed merge,
or lazy node selection. The composition risk is a changed lower split,
allocation cache, workqueue, trace, or vmap initialization contract.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one lock, storage primitive, lower allocation operation, accounting
operation, trace, or workqueue operation. A helper must not choose a free
area, classify a fit, choose a lazy node, or forward a production entry to C.

The eight production entries, twenty-one helpers, two C test wrappers, and
Rust test controls remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_VMALLOC_SPACE_STATE=n``.

Memory-hotplug section state
----------------------------

The package document is
:doc:`native-wave6-memory-hotplug-section-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Sparse-section layout and section-map words
     - MM
     - Shared sparse-memory storage
     - Online, offline, and taint cases
   * - Page, zone, node, and memory-group fields
     - MM
     - Shared accounting layouts
     - Present-page accounting case
   * - Section online, early, and ZONE_DEVICE flags
     - MM
     - Shared sparse-memory format
     - Online, offline, and taint cases
   * - Section geometry and architecture memory ranges
     - MM
     - Existing sparse-memory contract
     - Section and isolation lifecycle cases
   * - Pageblock geometry and first-valid-page predicate
     - MM
     - Existing page-validity contract
     - Range and isolation cases
   * - Pageblock-local isolate and unisolate
     - MM
     - Existing page allocator boundary
     - Real isolation and rollback cases
   * - Zone locks and page flags
     - MM
     - Existing concurrency and page-state format
     - Isolation verification and diagnostic matrix
   * - Page reference counts and buddy order
     - MM
     - Existing allocator representation
     - Page scan and diagnostic matrix
   * - Deferred hugetlb release wait
     - MM
     - Existing deferred-free contract
     - Isolation verification case
   * - Page-isolation traces
     - MM
     - Existing observability contract
     - Success and failure isolation cases
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only map and failure controls
     - MM
     - Reach section maps and native failure stages
     - Native focused suite

The layout risk is a sparse-section, page, zone, memory-group, or pageblock
offset change that makes Rust read or update the wrong field. The publication
risk is a wrong section-map mask or accounting selection. The orchestration
risk is a wrong boundary order or incomplete rollback that leaves a pageblock
isolated. The scan risk is a wrong lock, page flag, reference-count, hugetlb
wait, or buddy-order decision that accepts a busy page or rejects a valid
offline page. The trace risk is a changed observation point during failure.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one layout read, geometry operation, pageblock-local primitive, lock
operation, accounting update, trace, or predicate. A helper must not choose a
section-map result, accounting class, isolation range, rollback boundary, or
page-scan result, or forward a production entry to C.

The seven production entries, thirty-one helpers, seven test controls, and
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE=n``.

Slab sheaf state
----------------

The package document is :doc:`native-wave6-slab-sheaf-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Sheaf, per-CPU, barn, and cache layouts
     - MM
     - Shared SLUB storage
     - Focused and adjacent slab suites
   * - Sheaf object arrays and capacity fields
     - MM
     - Shared variable-length storage
     - Prefill, refill, and oversize cases
   * - Per-CPU local lock
     - MM
     - Existing CPU-pinning primitive
     - Return, allocation, and concurrency cases
   * - IRQ-safe barn spinlock
     - MM
     - Existing interrupt-safe concurrency boundary
     - Barn error and four-worker cases
   * - Barn intrusive lists and entry counters
     - MM
     - Shared list format
     - Exchange, rollback, and precedence cases
   * - Empty-sheaf allocation and release
     - MM
     - Existing kmalloc and allocation-tagging integration
     - Prefill failure and oversize rollback
   * - Bulk slab object fill
     - MM
     - Existing lower allocator primitive
     - Refill and replacement cases
   * - KFENCE and sheaf pop storage
     - MM
     - Existing allocation diagnostic boundary
     - Allocation and failure-recovery cases
   * - Allocation hooks and trace
     - MM
     - Existing memory-cgroup, tagging, zeroing, and trace contract
     - Allocation cases and diagnostic matrix
   * - Sheaf statistics
     - MM
     - Existing observability contract
     - Native stage and focused behavior cases
   * - GFP, allocation-flag, and pfmemalloc bits
     - MM
     - Existing allocator policy format
     - Refill and pfmemalloc retry cases
   * - RCU callback, lockdep map, and RT deferred queue
     - MM
     - Existing callback and lock-context contract
     - Native, RT, and lockdep matrix
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only barn error wrapper
     - MM
     - Reach detached test sheaves and barn error paths
     - Native barn case
   * - Test-only object array accessor
     - MM
     - Verify an in-place refill uses the current object offset
     - Native partial-refill case

The layout risk is a sheaf, per-CPU, barn, or cache offset change that makes
Rust read or update the wrong field. The exchange risk is a wrong count, list
order, error priority, or lock mode that duplicates or loses a sheaf. The
refill risk is a wrong capacity or object offset that publishes a partial
sheaf, overwrites a live entry, or leaks bulk objects. The return risk is a
spare overwrite, wrong barn publication, or missing flush. The composition
risk is a changed hook, trace, statistic, KFENCE, local-lock, or RCU
contract. The RCU callback, lockdep map, and PREEMPT_RT deferred queue remain
together because they share one callback and lock-context contract.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one layout read, field update, lock operation, list operation, lower
allocation or release primitive, statistic, hook, trace, or policy-bit read.
A helper must not choose a sheaf, exchange a barn entry, select a return
path, pop an object, or forward a production entry to C.

The eleven production entries, forty helpers, two test-only C wrappers, Rust
test controls, and KUnit suite remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_SLAB_SHEAF_STATE=n``.

Slab cache shrink state
-----------------------

The package document is :doc:`native-wave6-slab-cache-shrink-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Cache, node, barn, and slab layouts
     - MM
     - Shared SLUB storage
     - Focused and adjacent slab suites
   * - Intrusive partial and discard lists
     - MM
     - Shared list format
     - Promotion and discard cases
   * - IRQ-safe node list lock
     - MM
     - Existing concurrency boundary
     - Focused and lockdep matrix
   * - Per-CPU cache flush
     - MM
     - Existing CPU context and sheaf contract
     - Reclaim, barn, and diagnostic cases
   * - Cache sheaf detection and barn shrink
     - MM
     - Existing sheaf ownership boundary
     - Barn and release case
   * - RCU barrier
     - MM
     - Existing callback grace-period contract
     - Shutdown and diagnostic matrix
   * - Empty-slab diagnostics
     - MM
     - Existing SLUB object inspection
     - Shutdown busy case
   * - Node slab accounting
     - MM
     - Existing debug and non-debug counter forms
     - Reclaim and promotion cases
   * - Discarded-slab release
     - MM
     - Existing page allocator and diagnostic boundary
     - Reclaim, barn, and stress cases
   * - Random sequence, per-CPU, statistics, and node release
     - MM
     - Existing final metadata ownership
     - Barn and release case
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only locked shutdown wrapper
     - MM
     - Exercise busy detection under the production lock contract
     - Native shutdown busy case

The layout risk is a cache, node, barn, or slab offset change that makes Rust
read or update the wrong field. The lock risk is a scan or promotion outside
``n->list_lock`` that races with allocation or free. The accounting risk is a
wrong empty-slab classification or node counter update. The sequence risk is
an early lock release, an early metadata release, or a missing RCU barrier.
The composition risk is a changed flush, barn, diagnostic, statistics, or
release contract.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
and symbol matrix after a layout or contract change. The helpers must retain
one layout read, field update, lock operation, list operation, lower release
primitive, diagnostic, statistic, or cache operation. A helper must not
choose a scan result, classify a slab, select promotion order, detect a busy
cache, or forward a production entry to C.

The five production entries, thirty-five helpers, test-only locked shutdown
wrapper, Rust test controls, and KUnit suite remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_SLAB_CACHE_SHRINK_STATE=n``.

Memory-cgroup object charge state
---------------------------------

The package document is :doc:`native-wave6-memcg-obj-charge-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Object-cgroup and per-CPU stock layouts
     - MM
     - Shared charge storage
     - Focused and adjacent slab suites
   * - Current-CPU stock local lock
     - MM
     - Existing preemption and hotplug boundary
     - Focused, KCSAN, and lockdep matrix
   * - Per-CPU stock storage and work items
     - MM
     - Existing CPU-local and workqueue ownership
     - Drain selection and concurrency cases
   * - Object-cgroup reference operations
     - MM
     - Existing percpu-ref lifetime rules
     - Rounding, drain, and failure cases
   * - Page charge and uncharge
     - MM
     - Existing memory-cgroup limit and reclaim boundary
     - Rounding and failure cases
   * - Slab and memory-cgroup statistics
     - MM
     - Existing statistic indexes and node ownership
     - Focused and `slab_*` cases
   * - RCU and memory-cgroup ancestry
     - MM
     - Existing hierarchy lifetime rules
     - Drain selection and diagnostic matrix
   * - Workqueue scheduling and CPU hotplug
     - MM
     - Existing CPU lifecycle and drain-worker boundary
     - Drain and concurrency cases
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only stock, fake-slot, statistic, and drain wrappers
     - MM
     - Observe and reset the production stock contract
     - Native and fallback focused cases

The layout risk is an object-cgroup or stock offset change that makes Rust
read or update the wrong field. The lock risk is stock access outside the
current-CPU local lock. The lifetime risk is a slot that publishes before an
object-cgroup reference or drops the reference before the slot is cleared.
The accounting risk is a wrong page and remainder split, flush threshold, or
statistic owner change. The sequence risk is a wrong slot drain order or a
subtree check outside RCU.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout read, field update, lock operation, reference operation,
lower accounting primitive, page charge, or workqueue observation. A helper
must not choose a stock slot, split pages and remainder, select a drain
victim, classify a subtree, or forward a public production entry to C.

The two public production entries and six internal Rust state entries remain
unexported. The thirty helpers, test-only stock, fake-slot, statistic, and
drain wrappers, Rust test controls, and KUnit suite also remain unexported.
The complete C implementation is selected by
``CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE=n``.

Memory-cgroup LRU state
-----------------------

The package document is :doc:`native-wave6-memcg-lru-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Memcg, per-node, lruvec, and statistic layouts
     - MM
     - Shared hierarchy and statistic storage
     - Focused native and fallback cases
   * - Per-CPU statistic and rstat propagation
     - MM
     - Existing CPU pinning and delayed aggregation contract
     - Update, concurrency, and diagnostic matrix
   * - Node and memory-cgroup ancestry
     - MM
     - Existing NUMA and dying-memcg lifetime rules
     - Reparent and diagnostic cases
   * - Per-lruvec lock and reparent lock order
     - MM
     - Existing folio and hierarchy serialization
     - v1, v2, MGLRU, and lockdep matrix
   * - Memory-cgroup statistic index and units
     - MM
     - Existing compact index and rstat contract
     - Read, clamp, normalization, and failure cases
   * - Zone LRU size storage
     - MM
     - Existing zone and LRU accounting layout
     - Size-transition and MGLRU cases
   * - MGLRU generation lists and counters
     - MM
     - Existing multi-generation list and page-count storage
     - Generation transfer and marker cases
   * - MGLRU memcg list lock, counters, and sequence
     - MM
     - Existing reclaim selection and RCU lifetime rules
     - Release and diagnostic cases
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only statistic, zone, generation, and release fixtures
     - MM
     - Isolate reader, reparent, and release transitions
     - Native and fallback focused cases

The layout risk is a statistic, zone-size, generation, or memcg-list offset
change that makes Rust read or update the wrong field. The accounting risk is
a wrong index, unit, clamp, sign, or active/inactive correction. The lifetime
risk is a dying-memcg redirect or reparent outside the original RCU and lru
lock contract. The MGLRU risk is a wrong generation, list splice, page count,
or release sequence. The composition risk is a changed per-CPU statistic,
rstat, trace, zone, or reclaim contract.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout read, field update, lock operation, per-CPU operation,
listing operation, lower statistic, diagnostic, or node operation. A helper
must not choose a statistic, clamp a value, normalize a unit, select a
reparent path, transfer a generation, or forward a production entry to C.

The seven core entries and three conditional V1 or MGLRU entries remain
unexported. The 32 core helpers and 18 optional MGLRU helpers, test-only
fixtures, Rust test controls, and KUnit suite also remain unexported. The
complete C implementation is selected by ``CONFIG_RUST_MEMCG_LRU_STATE=n``.

Swap slot state
---------------

The package document is :doc:`native-wave6-swap-slot-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Swap device, cluster, table, and folio layouts
     - MM
     - Shared slot and cache storage
     - Focused native, fallback, and adjacent suites
   * - Cluster, device, and global-cluster locks
     - MM
     - Existing allocation and release serialization
     - Focused and diagnostic matrix
   * - Per-CPU and sequential cluster storage
     - MM
     - Existing CPU-local and device-local candidate storage
     - Scan and next-candidate cases
   * - Swap table encoding and entry operations
     - MM
     - Existing compact count and cache representation
     - Allocation, put, release, and extended-count review
   * - Swap-cache folio and hibernation placeholders
     - MM
     - Existing folio cache and placeholder contract
     - Focused allocation and batch cases
   * - Reclaim callbacks and workqueue scheduling
     - MM
     - Existing folio and swap-device lifetime boundary
     - Fullness, failure, and diagnostic cases
   * - Memory-cgroup swap table through helpers
     - MM
     - Existing memcg charge and uncharge lifetime rules
     - Native and no-memcg matrix
   * - Zswap, architecture, and block invalidation
     - MM
     - Existing device and hardware cleanup boundary
     - Focused release and adjacent swap suites
   * - Intrusive lists, atomics, and availability list
     - MM
     - Existing lock and publication primitives
     - Range and concurrency cases
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only fixtures and locked wrappers
     - MM
     - Observe and reset the production slot contract
     - Native and fallback focused cases

The layout risk is a swap cluster, table, memcg-table, or folio offset change
that makes Rust read or update the wrong state. The scan risk is a wrong
candidate, order, count, or reclaim decision. The lock risk is a table or
cluster update outside the original lock and RCU contract. The count risk is
an inline or extended counter underflow. The transition risk is a repeated
list move or wrong empty, nonfull, fragment, full, or discard disposition. The
release risk is cache, memcg, device, barrier, and global-page accounting in
the wrong order.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout read, field update, lock operation, table operation,
swap-cache operation, reclaim callback, list operation, atomic operation,
hardware invalidation, or diagnostic. A helper must not choose a slot, change
a cluster count, select a release batch, or forward a production entry to C.

The ten production entries remain unexported. The 57 helpers, test-only
fixtures and wrappers, Rust test controls, and KUnit suite also remain
unexported. The complete C implementation is selected by
``CONFIG_RUST_SWAP_SLOT_STATE=n``.

CMA area state
--------------

The package document is :doc:`native-wave6-cma-area-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - CMA, range, page, and pageblock layouts
     - MM
     - Shared allocation and physical-memory storage
     - Focused native and fallback cases
   * - CMA slot array and global page total
     - MM
     - Existing early-boot slot and accounting contract
     - Area lifecycle and failure cases
   * - Memblock reservation and physical validity
     - MM
     - Existing early memory discovery and reservation boundary
     - Registration and diagnostic matrix
   * - Contiguous page allocator isolation
     - MM
     - Existing physical migration and allocation primitive
     - Allocation rollback and concurrency cases
   * - Bitmap, spinlock, and allocator mutex
     - MM
     - Existing candidate and physical-allocation serialization
     - Focused and diagnostic matrix
   * - Page conversion, tag, and refcount operations
     - MM
     - Existing page metadata and release contract
     - Allocation and release cases
   * - Diagnostics, tracing, VM counters, and sysfs
     - MM
     - Existing observability boundary
     - Native, fallback, and Production matrix
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only pageblock and failure fixtures
     - MM
     - Isolate metadata and rollback transitions
     - Native and fallback focused cases

The layout risk is a CMA, range, page, or pageblock offset change that makes
Rust read or update the wrong field. The admission risk is a missed
reservation, alignment, membership, or pageblock check. The activation risk
is a bitmap, zone, pageblock, or cleanup order error that loses pages or
corrupts the global total. The allocation risk is a wrong bitmap mask, offset,
candidate, retry, or rollback. The release risk is a page tag, refcount,
physical free, bitmap, count, trace, or accounting order change.

The exit condition for each boundary is a clean focused, diagnostic, ABI, and
symbol matrix after a layout or contract change. The helpers must retain one
layout read, field update, lock operation, bitmap operation, allocator
operation, page operation, diagnostic, trace, or accounting operation. A
helper must not select a slot, choose a range, change a bitmap, or forward a
production entry to C.

The 15 production entries remain unexported. The two existing public
allocator entries retain their GPL export class. The 68 helpers, test-only
fixtures and wrappers, Rust test controls, and KUnit suite remain unexported.
The complete C implementation is selected by
``CONFIG_RUST_CMA_AREA_STATE=n``.

Kernel clone state
------------------

The package document is :doc:`native-wave6-kernel-clone-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clone argument, task, PID, and completion layouts
     - Process
     - Shared construction and publication storage
     - Focused native and fallback cases
   * - Clone3 argument user copy
     - Process
     - Existing extensible size and user-pointer boundary
     - Clone3 validation cases
   * - User access and parent-TID writes
     - Process
     - Existing user-memory operations
     - Validation and task-creation cases
   * - Task construction and resource copying
     - Process
     - Existing process-object construction boundary
     - Focused and adjacent fork suites
   * - Ptrace state, tracepoints, and notifications
     - Process
     - Existing tracer and trace callback contract
     - Native, fallback, and diagnostic matrix
   * - PID references and namespace conversion
     - Process
     - Existing PID lifetime and namespace rules
     - Publication and failure cases
   * - Completion, task reference, and vfork wait
     - Process
     - Existing wait and wakeup mechanics
     - Vfork ordering review and focused cases
   * - Task lock, MGLRU registration, and scheduler publication
     - Scheduler
     - Existing publication and address-space synchronization
     - MGLRU, SMP4, and adjacent suites
   * - Architecture stack direction
     - Architecture
     - Existing stack-growth configuration
     - Stack validation cases
   * - Complete C fallback
     - Process
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Process
     - Observe native state transitions
     - Native focused suite

The layout risk is a clone argument, task, PID, or completion offset change
that makes Rust read or update the wrong state. The admission risk is a wrong
flag promotion, conflict, signal, stack, or address check. The concurrency
risk is a trace, PID write, vfork setup, MGLRU registration, or scheduler
publication outside the original order. The lifetime risk is a missing PID
or task reference release after a failed or interrupted vfork wait.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout query, user copy, callback, trace, lock, completion, task,
PID, scheduler, or architecture operation. A helper must not choose a clone
path, validate a flag, normalize a stack, select a ptrace event, or forward a
production entry to C.

The two production entries remain unexported. The 14 helpers, test-only
wrappers, Rust test controls, and KUnit suite also remain unexported. The
complete C implementation is selected by
``CONFIG_RUST_KERNEL_CLONE_STATE=n``.

Executable loader state
-----------------------

The package document is :doc:`native-wave6-execve-loader-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Binary-program, filename, file, task, PID, and credential layouts
     - Exec
     - Shared exec request and resource storage
     - Focused native and fallback cases
   * - Binary-program allocation and release
     - Exec
     - Existing open-exec and argument-page lifetime contract
     - Argument-fault and failure cleanup cases
   * - User and kernel argument counting and copying
     - Exec
     - Existing user-memory and kernel-string boundaries
     - Fault, success, and kernel-entry cases
   * - Credential preparation and abort
     - Security
     - Existing credential guard and rollback contract
     - Native, fallback, and diagnostic matrix
   * - Security and LSM decisions
     - Security
     - Existing final-binary policy boundary
     - Success and failure cases
   * - Address-space replacement
     - MM
     - Existing exec transition and MM publication boundary
     - Native exec-transition and adjacent suites
   * - Binary-format registry and load callbacks
     - Exec
     - Existing module reference and callback ABI
     - Interpreter and adjacent transition cases
   * - Scheduler, MM CID, rseq, accounting, and NUMA operations
     - Scheduler
     - Existing current-task transition primitives
     - Focused, SMP4, and diagnostic matrix
   * - File rotation, execfd, and open-exec references
     - VFS
     - Existing file lifetime and handover contract
     - Success, interpreter, and execfd review
   * - Audit, trace, ptrace, connector, and user-event callbacks
     - Observability
     - Existing notification ABI and order
     - Native, fallback, and Production matrix
   * - Complete C fallback
     - Exec
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only execution wrapper and controls
     - Exec
     - Execute an ELF and observe native stages
     - Native focused suite

The layout risk is a binary-program, filename, file, task, PID, or credential
offset change that makes Rust read or update the wrong state. The admission
risk is a wrong argument count, stack limit, NPROC, empty-argv, or kernel
entry decision. The commit risk is an unsafe-exec, security, MM CID, or
check-only order change. The loader risk is a wrong interpreter depth,
rotation, execfd, or module callback. The failure risk is a missed cleanup,
fatal signal, or exec-in-progress reset after commit begins.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one allocation, copy, field update, callback, trace, security,
scheduler, credential, file, or task operation. A helper must not select an
interpreter, choose a commit path, or forward a production entry to C.

The four production entries remain unexported. The 53 helpers, test-only
execution wrapper, Rust test controls, and KUnit suite also remain
unexported. The complete C implementation is selected by
``CONFIG_RUST_EXECVE_LOADER_STATE=n``.

Child wait and reap state
-------------------------

The package document is :doc:`native-wave6-wait-child-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, PID, signal, waitqueue, wait option, wait information, and resource layouts
     - Process
     - Shared process, signal, and wait request storage
     - Focused native and fallback cases
   * - Task-list read lock
     - Process
     - Existing task lifetime and search synchronization
     - Native, SMP4, lockdep, and diagnostic matrix
   * - Child and ptracee list storage and traversal
     - Process
     - Existing task-list layout and list contract
     - Selection, stop, and concurrent cases
   * - Task exit, ptrace, parent, and thread-group queries
     - Process
     - Existing task relationship and state contract
     - Eligibility and failure cases
   * - Zombie, stopped, and continued transitions
     - Process
     - Existing state change, accounting, and task release sequence
     - Focused real-child and adjacent signal suites
   * - Waitqueue callback, state, schedule, and removal
     - Scheduler
     - Existing waitqueue and scheduling primitives
     - Blocking, interruption, SMP4, and lockdep tests
   * - PID lookup and reference operations
     - Process
     - Existing PID namespace and lifetime rules
     - Selector, pidfd, waitid, and release paths
   * - User status copying
     - User access
     - Existing user-memory operation
     - Wait4 success and fault review
   * - Wait tracepoint
     - Observability
     - Existing trace callback contract
     - Native and fallback focused cases
   * - io_uring and user-mode-helper callers
     - Process
     - Existing kernel wait entry users
     - io_uring probe and adjacent caller review
   * - Complete C fallback
     - Process
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Process
     - Observe nine native wait stages
     - Native focused suite

The layout risk is a task, PID, signal, waitqueue, wait option, or result
offset change that makes Rust read or update the wrong state. The selection
risk is a wrong PID, clone, ptrace, exit-signal, or thread-group rule. The
concurrency risk is a lost wakeup, incorrect task-list ownership, or wrong
queue removal. The transition risk is a missed zombie reap, invalid stop or
continue result, or task state left locked. The lifetime risk is a retained
PID reference or misscheduled task.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout query, field update, list traversal, lock,
transition, waitqueue, scheduler, PID, user-copy, trace, or accounting
operation. A helper must not choose a selector, select a transition, own the
retry loop, or forward a production entry to C.

The six production entries remain unexported. The 41 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_WAIT_CHILD_STATE=n``.

Pidfd operation state
---------------------

The package document is :doc:`native-wave6-pidfd-operation-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - File, fd, pid, task, signal-information, namespace, and pidfs layouts
     - Process
     - Shared file, process, signal, and namespace storage
     - Focused native and fallback cases
   * - Descriptor lookup, reservation, installation, and release
     - VFS
     - Existing file-descriptor table contract
     - Rollback, concurrency, and adjacent caller tests
   * - Pidfs file allocation and operation tables
     - Process
     - Existing pidfs object and callback boundary
     - Open, lookup, poll, and diagnostic matrix
   * - PID and task reference operations
     - Process
     - Existing process lifetime rules
     - Lookup, signal, release, and concurrency cases
   * - Pidfs waitqueue lock and poll registration
     - Process
     - Existing readiness synchronization
     - Poll-before-exit and exit-notification cases
   * - RCU and task exit-state queries
     - Process
     - Existing task lifetime and delayed-leader contract
     - Poll state and lockdep matrix
   * - PID namespace ancestor access
     - Process
     - Existing namespace hierarchy storage
     - Signal admission and adjacent namespace review
   * - User and compat signal-information copy
     - User access
     - Existing siginfo ABI and copy primitive
     - Signal validation and compat build review
   * - Signal permission and delivery
     - Signal
     - Existing task, group, and process-group delivery primitives
     - Null signal, invalid scope, and adjacent signal suites
   * - Complete C fallback
     - Process
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Process
     - Observe fourteen native stages and rollback
     - Native focused suite

The layout risk is a file, fd, pid, task, namespace, or signal-information
offset change that makes Rust read or update the wrong state. The lifetime
risk is a missing PID, task, file, or descriptor release on success or
failure. The selection risk is a wrong PID, thread, process-group, or
namespace decision. The ordering risk is a poll registration after exit
inspection or a signal validation after dispatch. The ABI risk is a user or
compat signal-information mismatch.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout query, reference operation, descriptor
operation, lock, RCU section, waitqueue operation, user copy, namespace
query, or signal operation. A helper must not validate a pidfd request,
select a signal scope, compute poll readiness, own rollback, or forward a
production entry to C.

The nine production entries remain unexported. The 39 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_PIDFD_OPERATION_STATE=n``.

Remote process-memory access state
----------------------------------

The package document is :doc:`native-wave6-process-vm-access-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Iovec, iterator, task, mm, page, and VMA layouts
     - MM
     - Shared process, memory, and user-copy storage
     - Focused native and fallback cases
   * - User iovec import and compat conversion
     - User access
     - Existing iovec and compatibility ABI
     - Validation and compat build review
   * - Iovec and temporary page-array allocation
     - Allocator
     - Existing kernel allocation primitive and failure contract
     - Heap-boundary and failure cases
   * - Task lookup and reference lifetime
     - Process
     - Existing process lifetime rules
     - Lookup, cleanup, and concurrency cases
   * - Address-space access and mm reference lifetime
     - Process
     - Existing ptrace and mm lifetime rules
     - Access, cleanup, and diagnostic matrix
   * - Mmap read locking
     - MM
     - Existing address-space synchronization
     - KCSAN, lockdep, and SMP4 cases
   * - Remote page pinning and dirty publication
     - MM
     - Existing GUP and remote-memory contract
     - Read, write, partial-copy, and batch cases
   * - Page-copy iterator primitives
     - User access
     - Existing page and iterator copy contract
     - Content, partial, and adjacent iov tests
   * - Remote page unpinning
     - MM
     - Existing pinned-page release contract
     - Native failure control and diagnostic matrix
   * - Syscall ABI wrappers
     - Syscall
     - Existing readv and writev compatibility entry points
     - Native ABI, fallback, and C-only symbol checks
   * - Complete C fallback
     - MM
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - MM
     - Observe 13 native stages and cleanup order
     - Native focused suite

The layout risk is an iovec, iterator, task, mm, page, or VMA offset change
that makes Rust read or update the wrong state. The size risk is a wrong page
count or temporary-array capacity. The lifetime risk is a missing task or mm
release, leaked page array, or retained pinned page. The ordering risk is a
copy after unlock with an invalid mapping, dirty publication before copy, or
unpin before dirty publication. The ABI risk is a local or remote iovec
length, direction, or compatibility mismatch.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one iterator query, lock, compatibility query, or task
reference operation. A helper must not import vectors, choose a page batch,
own a reference, copy a page, publish dirtiness, convert a result, or forward
a production entry to C.

The four production entries remain unexported. The five helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_PROCESS_VM_ACCESS_STATE=n``.

Restartable-sequence transition state
-------------------------------------

The package document is :doc:`native-wave6-rseq-transition-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Rseq, event, ID, and task layouts
     - Process
     - Shared syscall, task, and user-area storage
     - Focused native, fallback, and ABI checks
   * - User rseq field initialization and ID reset
     - User access
     - Existing bounded user-write contract
     - Validation, unregister, and fault cases
   * - User-access fault-region selection
     - User access
     - Existing exception-table control flow
     - Native failure control and symbol review
   * - Unrecoverable user-area signal delivery
     - Signal
     - Existing SIGSEGV termination primitive
     - Unregister reset-fault review
   * - Generic IRQ and time-slice compile-time selection
     - Architecture
     - Existing build-time ABI and feature gates
     - Native, KASAN, KCSAN, MGLRU, and RT matrix
   * - Time-slice runtime static key
     - Scheduler
     - Existing feature availability state
     - Feature-on and feature-off registrations
   * - Registration, slice, and version publication
     - Process
     - Existing current-task state storage
     - Publication-order and SMP4 cases
   * - IRQ-protected task-state reset
     - Process
     - Existing task teardown primitive
     - Unregister, failure, and diagnostic cases
   * - Exit-to-user update activation
     - Process
     - Existing return-to-user event contract
     - Registration and adjacent return-path checks
   * - Syscall ABI wrappers
     - Syscall
     - Existing native and compat rseq entry points
     - Native, fallback, C-only, and disassembly checks
   * - Complete C fallback
     - Process
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Process
     - Observe nine native stages and recovery
     - Native focused suite

The layout risk is an rseq, event, ID, task, or publication-field offset
change that makes Rust read or update the wrong state. The ABI risk is a
wrong flag precedence, length, alignment, version, or feature rule. The
ordering risk is a user field after task publication, version before pointer
or slice state, task reset before user IDs, or a missed exit update. The
lifetime risk is a retained task registration after successful unregister or
an unsafe reset after a user-access fault.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout query, user-access operation, registration
snapshot or publication, signal operation, compile-time selection, runtime
feature query, reset, or exit-update operation. A helper must not select a
transition, validate flags or lengths, choose a version, order a reset,
convert a failure result, or forward a production entry to C.

The five production entries remain unexported. The 15 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_RSEQ_TRANSITION_STATE=n``.

User namespace lifecycle and ownership state
--------------------------------------------

The package document is :doc:`native-wave6-user-namespace-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - User namespace, credential, ucount, namespace, work, id-map, key, and
       sysctl layouts
     - Namespaces
     - Shared randomized kernel and process layouts
     - Focused native, fallback, and ABI checks
   * - User namespace ucount accounting
     - Namespaces
     - Existing quota ownership and restore contract
     - Admission, failure, release, and quota recovery cases
   * - Namespace state mutex
     - Namespaces
     - Existing parent flag synchronization
     - Creation and SMP4 concurrency cases
   * - Task credential RCU lookup and namespace RCU free
     - Namespaces
     - Existing task and namespace traversal lifetime
     - Get, install, release, and diagnostic cases
   * - Namespace-tree add, remove, and parent reference operations
     - Namespaces
     - Existing tree ordering and recursive parent ownership
     - Publication, release, and failure cases
   * - User namespace cache and id-map allocation and release
     - Memory
     - Existing allocator and object-size contracts
     - Failure, rollback, and symbol review
   * - Security and capability policy callbacks
     - Security
     - Existing LSM and capability admission contracts
     - Security failure, mapping, install, and owner cases
   * - Credential field conversion
     - Credentials
     - Existing securebits, capability, key-auth, and namespace layout
     - Creation, unshare, install, and adjacent credential tests
   * - User namespace keyring and key cleanup
     - Keys
     - Existing key registration, semaphore, and release primitives
     - Key-enabled creation and delayed release reviews
   * - User namespace and persistent keyring sysctls
     - Sysctl
     - Existing setup, retirement, and persistent register ownership
     - Successful creation and sysctl failure rollback
   * - Work initialization and schedule operations
     - Workqueue
     - Existing delayed release execution contract
     - Delayed release and quota restoration cases
   * - Proc-namespace callback table
     - Namespaces
     - Existing proc-namespace ABI and callback argument contract
     - Get, put, install, and owner cases
   * - Complete C fallback
     - Namespaces
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Namespaces
     - Observe 24 native creation, release, install, and owner stages
     - Native focused suite

The layout risk is an offset or size change in a user namespace, credential,
ucount, namespace, work, id-map, key, or sysctl structure. The admission risk
is quota before depth, a missing mapping or chroot check, or a discarded
security result. The ordering risk is credential conversion before sysctl
setup, tree publication before credential ownership, or RCU free before the
last namespace reader leaves. The lifetime risk is a release path that drops
quota without freeing the namespace or frees a parent before its final child
reference.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout snapshot or publication, quota operation,
policy query, allocation or free, credential field operation, namespace-tree
operation, workqueue operation, or subsystem callback. A helper must not
select admission, order publication, collect a parent, or forward a
production entry to C.

``__put_user_ns()`` remains a normal ``EXPORT_SYMBOL`` entry. The other eight
production entries remain unexported. The 57 helpers, Rust test controls, and
KUnit suite also remain unexported. The complete C implementation is selected
by ``CONFIG_RUST_USER_NAMESPACE_STATE=n``.

Namespace unshare and setns state
---------------------------------

The package document is :doc:`native-wave6-unshare-setns-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Process, credential, filesystem, file-table, and namespace proxy
       layouts
     - Core kernel
     - Shared task and process layouts
     - Focused native, fallback, C-only, and ABI checks
   * - Mount, user, UTS, IPC, PID, cgroup, network, and time namespace layouts
     - Namespaces
     - Shared namespace and callback layouts
     - Native, fallback, and C-only behavior cases
   * - Unshare and setns syscall shells
     - Syscalls
     - Existing syscall number and fd ABI
     - Syscall relocation and focused behavior cases
   * - Task, namespace proxy, and RCU locking
     - Core kernel
     - Existing task and namespace traversal lifetime
     - Target snapshot, SMP4 concurrency, KCSAN, and lockdep cases
   * - Filesystem and file-table copy primitives
     - VFS
     - Existing process state copy and publication contracts
     - Unshare success, failure, and cleanup cases
   * - Credential preparation, ucount conversion, and commit
     - Credentials
     - Existing credential ownership and accounting contract
     - Unshare, setns user namespace, and adjacent credential tests
   * - Namespace proxy construction, publication, and release
     - Namespaces
     - Existing native namespace proxy lifecycle package
     - Proxy preparation, switch, failure, and adjacent lifecycle tests
   * - Namespace copy and install callbacks
     - Namespaces
     - Existing per-namespace callback ABI
     - Installation order, success, and failure cases
   * - Capability and ptrace target admission
     - Security
     - Existing process access policy
     - PID target rejection and namespace installation cases
   * - Namespace reference operations
     - Namespaces
     - Existing PID, user, and proxy reference contracts
     - Snapshot cleanup, failure, and diagnostic cases
   * - Semaphore, shared memory, time namespace, and perf callbacks
     - IPC, Time, and Perf
     - Existing subsystem commit and notification contracts
     - Commit-stage simulation and adjacent behavior tests
   * - Complete C fallback
     - Namespaces
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Namespaces
     - Observe 29 native setns and unshare stages
     - Native focused suite

The layout risk is an offset or size change in a task, credential, filesystem,
file table, namespace proxy, or namespace structure. The admission risk is a
missing unshare flag implication or a setns flag accepted without a built
namespace type. The ordering risk is credential ucount conversion after
publication, a namespace proxy switch before installation validation, or
perf notification before commit. The lifetime risk is a target namespace
reference released before installation or a prepared resource still owned
after commit.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one compile-time flag query, layout snapshot or
publication, reference operation, allocation or free, lock or callback
wrapper, or namespace conversion. A helper must not select flags, order
preparation or commit, choose a target, or forward a production entry to C.

All seven production entries remain unexported. The 60 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_UNSHARE_SETNS_STATE=n``.

Capability transition state
---------------------------

The package document is :doc:`native-wave6-capability-transition-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Credential, task, executable, capability, identity, securebits, and
       prctl layouts
     - Core kernel
     - Shared task and process-security layouts
     - Focused native, fallback, C-only, and ABI checks
   * - File capability parsing and VFS capability decoding
     - VFS and Capability
     - Existing on-disk format, id mapping, and xattr contract
     - Exec loader, commoncap, and stage simulation tests
   * - Credential allocation, copy, commit, and abort
     - Credentials
     - Existing credential ownership and RCU contract
     - Capset, setuid, prctl, and adjacent credential tests
   * - Capability, namespace, and ptrace permission queries
     - Security
     - Existing effective-set and namespace ancestry policy
     - Admission, ptrace, SMP4, and adjacent security tests
   * - Capability audit and mixed setuid and file capability diagnosis
     - Audit and Capability
     - Existing audit record and diagnostic contract
     - Exec loader, commoncap, and stage simulation tests
   * - Shared capability bit, identity, and securebits conversion
     - Capability
     - Existing layout and bit representation
     - Native and fallback behavior cases
   * - LSM hook registration
     - Security
     - Fixed capability hook ABI
     - Native, fallback, C-only, and production boots
   * - Complete C fallback
     - Security
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Capability
     - Observe 31 native transition stages
     - Native focused suite

The layout risk is an offset or size change in a credential, executable,
task, capability, identity, or securebits structure. The admission risk is a
missing capset subset check, a ptrace downgrade skipped after an identity
change, or an ambient raise without matching permitted and inheritable
capabilities. The ordering risk is publishing effective capabilities before
the permitted set, applying audit after securebits cleanup, or committing a
credential before all admission checks. The lifetime risk is a prepared
credential committed on an error path or a borrowed current credential
released by a transition.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout snapshot or publication, identity or
capability conversion, permission query, credential allocation or commit,
file-capability input, or diagnostic callback. A helper must not select
admission, order a transition, or forward a production entry to C.

All four production entries remain unexported. The 24 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by
``CONFIG_RUST_CAPABILITY_TRANSITION_STATE=n``.

Keyring link state
------------------

The package document is :doc:`native-wave6-keyring-link-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Key, keyring, and associative-array layouts
     - Keys and Core kernel
     - Shared object and index-tree layout
     - Focused native, fallback, C-only, and ABI checks
   * - User key lookup, possession, and reference operations
     - Keys
     - Existing credential, namespace, and object lifetime contract
     - Link, unlink, move, clear, and failure cases
   * - Key permission and LSM callbacks
     - Security
     - Existing security policy ABI
     - KEEP, permission, and adjacent security tests
   * - Keyring semaphores and link serialization
     - Keys
     - Existing nested link and move lock order
     - SMP4 concurrency and lockdep cases
   * - Associative-array edits and keyring cycle detection
     - Keys
     - Existing replacement, cancellation, and publication contract
     - Link, move, failure, and same-ring cases
   * - Per-user key quota
     - Keys
     - Existing ownership and accounting contract
     - Link and move success and conflict cases
   * - Key change notifications
     - Keys
     - Existing watcher ABI
     - Link, unlink, clear, and adjacent notification coverage
   * - Administrative capability queries
     - Security
     - Existing current credential policy
     - Root-clear and ordinary clear cases
   * - Complete C fallback
     - Keys
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Keys
     - Observe 24 native clear, link, unlink, and move stages
     - Native focused suite

The layout risk is an offset or size change in a key, keyring index, or
associative-array node. The admission risk is a missing write, link, unlink,
administration, KEEP, or exclusive-move check. The ordering risk is a
permission lookup before its containing keyring, a link publication before a
restriction or cycle check, or a source unlink before destination admission.
The lifetime risk is a leaked lookup reference, a doubled release, or a
destination edit cancelled after its source link is removed.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one lookup, reference operation, flag query, capability
query, or underlying link primitive. A helper must not select lookup order,
KEEP admission, move conflict policy, reference unwind, or forward a
production entry to C.

All four production entries remain unexported. The six helpers, Rust test
controls, and KUnit suite also remain unexported. The existing ordinary
exports of the lower-level link, unlink, move, and clear primitives remain in
C. The complete C implementation is selected by
``CONFIG_RUST_KEYRING_LINK_STATE=n``.

Seccomp filter state
--------------------

The package document is :doc:`native-wave6-seccomp-filter-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, signal, credential, seccomp, filter, listener, and notification
       layouts
     - Core kernel
     - Shared process-security and lifetime layout
     - Focused native, fallback, C-only, and ABI checks
   * - Signal-handler and credential-guard locks
     - Core kernel
     - Existing interrupt and credential serialization contract
     - Strict, TSYNC, SMP4, and lockdep cases
   * - Native and compat ``sock_fprog`` copies
     - Syscall ABI
     - Existing 32-bit and 64-bit user-memory contract
     - Invalid, empty, and filter-install cases
   * - No-new-privileges and user-namespace capability queries
     - Security
     - Existing current credential and namespace policy
     - Privilege and fallback cases
   * - BPF allocation, validation, action cache, execution, and release
     - BPF and Seccomp
     - Existing classic BPF object and execution contract
     - Filter, action, failure, and adjacent suites
   * - Syscall register, ptrace, signal, audit, and process-exit operations
     - Architecture, Core kernel, and Audit
     - Existing syscall-entry and delivery ABI
     - Action probe and diagnostic builds
   * - Notification waits, files, descriptors, and user copying
     - Seccomp
     - Existing listener and notification ABI
     - Listener, user notification, cleanup, and KASAN cases
   * - Strict-mode syscall tables and TSC side effect
     - Architecture and Seccomp
     - Existing architecture primitive
     - Strict mode and ``TIF_NOTSC`` cases
   * - Thread-synchronization application
     - Core kernel
     - Existing task iteration and publication contract
     - TSYNC success, error, and SMP4 cases
   * - Complete C fallback
     - Seccomp
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Seccomp
     - Observe 50 native operation and action stages
     - Native focused suite

The layout risk is an offset or size change in a task, seccomp, filter,
listener, or BPF structure. The admission risk is a skipped no-new-privileges
or capability check, an invalid flag combination, a duplicate listener, or an
oversized filter path. The ordering risk is acquiring a lock before input
admission, publishing a filter before its chain and flags are valid, assigning
a mode before synchronization, or committing a listener on a failed
transition. The action risk is a wrong priority, errno cap, trace recheck,
signal, notification, audit, or skip decision.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout access, lock, user copy, capability query,
allocation or release, BPF operation, register access, callback, or
architecture primitive. A helper must not select operation, flags, action
priority, trace recheck, publication order, or another production decision.

All four production entries remain unexported. The 42 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_SECCOMP_FILTER_STATE=n``.

Syscall audit state
-------------------

The package document is :doc:`native-wave6-audit-syscall-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Audit context, name, auxiliary data, tree, timestamp, and reusable-state
       layouts
     - Audit
     - Shared audit lifetime and publication layout
     - Focused native, fallback, C-only, and ABI checks
   * - Current task audit context and global audit enablement
     - Audit
     - Existing task and audit serialization contract
     - Null, disabled, and SMP4 cases
   * - Global audit rule count and audit daemon task classification
     - Audit
     - Existing rule and daemon admission policy
     - Dummy and audit daemon observation cases
   * - Audit context allocation, release, publication, and tree cleanup
     - Audit
     - Existing reusable context and reference lifetime contract
     - Reset, killed-tree, failure, and KASAN cases
   * - Syscall architecture lookup and coarse realtime timestamp
     - Architecture and Timekeeping
     - Existing syscall and timestamp ABI
     - Entry publication cases
   * - Rule, permission, inode, and file filters
     - Audit
     - Existing audit selection and filesystem policy
     - Entry, exit, record, and adjacent audit cases
   * - Return-code normalization
     - Audit
     - Existing syscall exit ABI
     - Success, error, and restart-code cases
   * - Record generation, buffering, and netlink delivery
     - Audit
     - Existing record and delivery ABI
     - Record selection, adjacency, and diagnostic builds
   * - Invalid-context warnings and panic
     - Audit
     - Existing unrecoverable invariant diagnostic
     - Native focused suite
   * - Complete C fallback
     - Audit
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Audit
     - Observe 21 native entry and exit stages
     - Native focused suite

The layout risk is an offset or size change in an audit context, name,
auxiliary data, tree, timestamp, or reusable-state structure. The admission
risk is a missing null, global disablement, per-context disablement, unused
context, dummy, rule count, or audit daemon check. The ordering risk is
publishing entry fields before admission, filtering return data before its
fixup, selecting a record before both filters, or resetting before cleanup.
The lifetime risk is a leaked tree reference, a reused populated context, or
cleanup on a context selected for a concurrent task.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout access, global query, timestamp operation,
field publication, filter, record, diagnostic, or cleanup primitive. A
helper must not select entry admission, dummy policy, filter order, record
selection, reset order, or forward a production entry to C.

Both production entries remain unexported. The 20 helpers, five Rust test
controls, C test controls, and KUnit suite also remain unexported. The
complete C implementation is selected by
``CONFIG_RUST_AUDIT_SYSCALL_STATE=n``.

I/O iterator state
------------------

The package document is :doc:`native-wave6-iov-iter-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Iterator, I/O vector, kernel vector, block vector, folio-queue, and
       xarray layouts
     - VFS
     - Shared I/O layout and field ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Iterator initialization and count access
     - VFS
     - Shared anonymous-union layout
     - Initializer and count-transition cases
   * - User-address checks and maximum read and write count
     - Architecture and VFS
     - Existing user-copy admission contract
     - UBUF clamp and ``EFAULT`` cases
   * - Vector segment length, pointer, and segment-count operations
     - VFS
     - Shared vector layout and one-past-end pointer rules
     - IOVEC, KVEC, BVEC, exact-end, and SMP4 cases
   * - Folio-queue slot, folio size, and adjacent queue operations
     - VFS
     - Existing folio-queue layout and slot lifetime contract
     - FOLIOQ advance and revert cases
   * - Direction, range, and impossible-restore invariants
     - VFS
     - Existing unrecoverable and diagnostic contract
     - Native invariant cases and focused suite
   * - Iterator export metadata
     - VFS and Modules
     - Existing ordinary, GPL, and for-modules classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - VFS
     - Observe 36 native iterator stages
     - Native focused suite

The layout risk is an offset or size change in an iterator, vector,
block-vector, folio-queue, or xarray structure. The transition risk is a
wrong exact-end pointer, skipped segment, lost offset, wrong remaining count,
or incorrect restore pointer. The admission risk is a missing
``MAX_RW_COUNT`` clamp, invalid user range, direction check, or restore type
check. The export risk is a changed ordinary, GPL, or module-restricted
symbol.

The exit condition for each boundary is a clean focused, adjacent,
diagnostic, ABI, and symbol matrix after a layout or contract change. The
helpers must retain one layout operation, user check, segment access,
folio-queue operation, or invariant diagnostic. A helper must not select
advance, revert, completion, or restore order.

The 11 production entries retain nine ordinary exports, one GPL export, and
one for-modules export. The 21 helpers, five Rust test controls, C test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_IOV_ITER_STATE=n``.

Address-space state
-------------------

The package document is :doc:`native-wave6-address-space-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Address-space, inode, xarray, maple-tree, and folio layouts
     - MM and VFS
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Xarray, read-write semaphore, spinlock, and reverse-map tree
       initialization
     - MM and VFS
     - Existing lock and storage construction primitives
     - Initialization and concurrency cases
   * - Address-space exiting and empty-state access
     - MM and VFS
     - Existing flag and page-count contract
     - Final truncation and invalidation cases
   * - Reverse-map range lock and traversal
     - MM
     - Existing mapped-range tree and locking primitive
     - Actual page-table unmap cases
   * - Range truncation and range invalidation engines
     - MM and VFS
     - Existing page-cache lookup, removal, and callback boundary
     - Truncation, invalidation, and hole-punch cases
   * - Page-cache extension handling
     - MM and VFS
     - Existing folio dirty, writeback, and filesystem callback contract
     - Inode-size extension cases
   * - Address-space export metadata
     - MM and Modules
     - Existing ordinary and GPL export classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - MM and VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - MM and VFS
     - Observe 35 native address-space stages
     - Native focused suite

The layout risk is an offset or size change in an address space, inode,
xarray, reverse-map tree, or folio. The range risk is a wrong inclusive end,
missing saturation, or changed mapped-page result. The teardown risk is a
missing exiting flag, xarray lock cycle, or final truncate. The truncation
risk is a skipped unmap, wrong truncate order, or incorrect page-cache
extension handler. The export risk is a changed ordinary or GPL symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout operation, initializer, state query, lock cycle, or tree
traversal. A helper must not select range normalization, final teardown,
truncation order, inode-size transition, or hole-punch policy.

The nine production entries retain seven ordinary and two GPL exports. The 13
helpers, five Rust test controls, C test controls, and KUnit suite remain
unexported. The complete C implementation is selected by
``CONFIG_RUST_ADDRESS_SPACE_STATE=n``.

Splice and pipe-buffer state
----------------------------

The package document is :doc:`native-wave6-splice-pipe-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Pipe, pipe-buffer, splice, direct, file, iterator, vector, and page
       layouts
     - VFS
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Pipe ring access, occupancy fields, locks, waits, and wakeups
     - VFS
     - Existing ring lifetime and lock contract
     - Add, publication, wait, and SMP4 cases
   * - Pipe-buffer confirmation, references, release, and default operations
     - VFS
     - Existing page ownership and callback contract
     - Actor, routing, tee, and failure cases
   * - Page and vector allocation, bulk-page filling, and release
     - MM and VFS
     - Existing allocation and page-reference ownership
     - Real allocation failure and retry
   * - File mode, callback, kiocb, write-context, and fsnotify operations
     - VFS
     - Existing VFS and filesystem callback ABI
     - Copy, vectored-write, direct, routing, and tee cases
   * - Signal and scheduler progress primitives
     - VFS and Scheduler
     - Existing task and wait contract
     - Reader, signal, nonblocking, and wakeup cases
   * - Splice export metadata
     - VFS and Modules
     - Existing ordinary, GPL, and unexported classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - VFS
     - Observe 65 native splice stages
     - Native focused suite

The layout risk is an offset or size change in a pipe, pipe buffer, splice
descriptor, file, iterator, vector, or page. The ownership risk is a duplicate
page, lost reference, released unpublished descriptor, or retained descriptor.
The ordering risk is a wrong confirmation, actor, tail, wakeup, output-position,
or filesystem write-context order. The admission risk is a missing reader check,
full-pipe check, nonblocking check, offset restriction, range verification, or
append rejection. The export risk is a changed ordinary, GPL, or unexported
symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout access, lock or wait operation, allocation operation,
callback, signal or scheduler primitive, or fsnotify operation. A helper must
not select publication, actor progress, direct-pipe reuse, routing, linking,
tee, or completion order.

The 12 production entries retain seven ordinary, two GPL, and three unexported
classes. The 51 helpers, five Rust test controls, C test controls, and KUnit
suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_SPLICE_PIPE_STATE=n``.

Fsnotify event state
--------------------

The package document is :doc:`native-wave6-fsnotify-event-state`.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Fsnotify group, event, backend operation, waitqueue, and fasync layouts
     - VFS
     - Shared object layout and callback ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Notification spinlock, list access, and queue fields
     - VFS
     - Existing lock and intrusive-list contract
     - Insertion, removal, flush, and SMP4 checks
   * - Overflow identity and queued-event tests
     - VFS
     - Existing overflow-event ownership contract
     - Overflow, destroy, and failure checks
   * - Merge, insert, and backend free callback invocation
     - VFS
     - Existing backend callback ABI
     - Merge, insertion, destruction, and flush checks
   * - Waitqueue wakeup, fasync delivery, and SIGIO
     - VFS and Scheduler
     - Existing wait and signal contract
     - Real wake, adjacent inotify, and adjacent fanotify checks
   * - Fsnotify export metadata
     - VFS and Modules
     - Existing GPL-only and unexported classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - VFS
     - Observe 25 native fsnotify stages
     - Native focused suite

The layout risk is an offset or size change in a fsnotify group, event,
backend operation, waitqueue, or fasync state. The ordering risk is a wrong
shutdown admission, overflow replacement, merge result, tail publication,
insert callback, wake, or SIGIO order. The lifetime risk is a double free,
lost event, overflow destruction, or backend release under the notification
lock. The export risk is a changed GPL-only or unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout access, lock operation, list operation, callback invocation,
wait operation, or signal operation. A helper must not select shutdown,
overflow, merge, publication, destruction, or flush order.

The seven production entries retain one GPL-only and six unexported classes.
The 20 helpers, five Rust test controls, C test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_FSNOTIFY_EVENT_STATE=n``.

Dcache shrink state
-------------------

The package document is :doc:`native-wave6-dcache-shrink-state`.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Dentry, superblock, completion, shrink-list, LRU, mount, and inode
       layouts
     - VFS and MM
     - Shared object layout and dentry-lifetime ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Dentry and superblock locks, secondary-root lock, and RCU sections
     - VFS
     - Existing lock order and RCU lifetime contract
     - Parent, unmount, invalidation, and SMP4 checks
   * - LRU count and walk primitives
     - VFS and MM
     - Existing LRU isolation contract
     - Superblock shrink and concurrent checks
   * - Private shrink-list movement and processing
     - VFS
     - Existing dentry eviction contract
     - Parent, invalidation, and failure checks
   * - Dentry lifecycle kill primitive
     - VFS
     - Existing dentry-lock and reference ownership
     - Parent, persistent, and unmount checks
   * - Dentry reference acquisition, release, and completion waits
     - VFS
     - Existing reference and waiter lifetime
     - Busy, unmount, and concurrent checks
   * - Mount discovery, mount detachment, and secondary-root removal
     - VFS
     - Existing mount and superblock ownership
     - Invalidation and unmount checks
   * - Dentries-in-use diagnostics
     - VFS
     - Existing warning representation
     - Busy and diagnostic checks
   * - Dcache shrink export metadata
     - VFS and Modules
     - Existing ordinary and unexported classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - VFS
     - Observe 24 native dcache-shrink stages
     - Native focused suite

The layout risk is an offset or size change in a dentry, superblock,
completion waiter, shrink-list node, LRU node, mount, or inode. The lifetime
risk is a lost or duplicate dentry reference, a waiter attached after the kill
point, a freed victim during an RCU bridge, or a retained secondary root. The
ordering risk is a wrong lock, reschedule, shrink-list, mount-detach, or
root-teardown order. The admission risk is a dead-versus-killed mismatch or
an ordinary negative test for a whiteout or fallthrough entry. The export risk
is a changed ordinary or unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout access, lock or RCU operation, LRU or list operation,
callback adapter, wait operation, reference operation, or diagnostic. A helper
must not select parent shrinking, unmount root traversal, mount detachment, or
invalidation order.

The four production entries retain three ordinary and one unexported classes.
The 25 helpers, four Rust test controls, C test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_DCACHE_SHRINK_STATE=n``.

File-lock state
---------------

The package document is :doc:`native-wave6-file-lock-state`.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - File-lock, file-lock-core, file-lock-context, inode, and file layouts
     - VFS
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, and KASAN checks
   * - Per-context lock, global file-lock read lock, and global blocked lock
     - VFS
     - Existing lock order and wait lifetime contract
     - Test, apply, removal, VFS, and SMP4 checks
   * - POSIX, flock, lease, and global lock lists
     - VFS
     - Existing intrusive-list and hash ownership contract
     - Insert, merge, split, removal, and SMP4 checks
   * - POSIX owner, conflict, expirability, expiration, and deadlock helpers
     - VFS
     - Existing owner and callback ABI
     - Conflict, split, blocked, and deadlock checks
   * - Lock allocation, copying, global-list insertion, deletion, and disposal
     - VFS and MM
     - Existing allocation and reference ownership
     - Merge, split, failure, and cleanup checks
   * - Waitqueue wake operations and the blocked-request chain
     - VFS and Scheduler
     - Existing wait and wake contract
     - Blocked removal, deadlock, and SMP4 checks
   * - File-operation lock callbacks, diagnostics, and tracing
     - VFS
     - Existing callback and diagnostic ABI
     - VFS dispatch and focused checks
   * - File-lock ordinary and GPL export metadata
     - VFS and Modules
     - Existing ordinary and GPL-only classes
     - Symbol and external-module ABI checks
   * - Complete C fallback
     - VFS
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - VFS
     - Observe 28 native file-lock stages
     - Native focused suite

The layout risk is an offset or size change in a file lock, lock core, lock
context, inode, or file. The lifetime risk is a double free, lost temporary
lock, allocated lock published twice, blocked waiter released under the wrong
lock, or expired lock retained in the context list. The ordering risk is a
wrong context, global read, blocked, wake, unlink, merge, split, callback, or
disposal order. The admission risk is a missed conflict, same-owner
mistake, missing deadlock check, or wrong deferred result. The export risk is
a changed ordinary or GPL-only symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout access, lock operation, list or hash operation, allocation
or copy operation, callback adapter, wait or wake operation, or diagnostic. A
helper must not select conflict handling, merge, replacement, split, deferred
admission, dispatch, or cleanup order.

The seven production entries retain three ordinary and four GPL-only classes.
The 49 C helpers, Rust internal bridge, four Rust test controls, C test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_FILE_LOCK_STATE=n``.

BIO vector state
----------------

The package document is :doc:`native-wave6-bio-vector-state`.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - BIO, BIO vector, block-vector iterator, I/O iterator, page, and folio layouts
     - Block and MM
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, KASAN, and KCSAN checks
   * - BIO flags, vector count, maximum-vector count, size, and request flags
     - Block
     - Existing publication and flag contract
     - Append, merge, clone, advance, and SMP4 checks
   * - Page compatibility, page map, merge, page, offset, and length operations
     - MM
     - Existing page and segment contract
     - Page, folio, vmalloc, and concurrent checks
   * - Direct-mapping and vmalloc address translation and flush
     - MM
     - Existing virtual-memory mapping contract
     - Virt and vmalloc checks
   * - Iterator type, segment, count, advance, revert, and extraction operations
     - I/O iterator
     - Existing iterator and pinning contract
     - Bvec, extraction, alignment, failure, and SMP4 checks
   * - Page pin, unpin, allocation, release, dirty, and folio lock operations
     - MM
     - Existing page and folio lifetime contract
     - Release, dirty, free, KASAN, and failure checks
   * - Dirty workqueue lock, list, scheduling, and deferred release
     - Block and Workqueue
     - Existing interrupt-context to task-context handoff
     - Dirty check, KCSAN, lockdep, and SMP4 checks
   * - Integrity and crypto advancement operations
     - Block
     - Existing integrity and crypto order contract
     - Advance and adjacent BIO checks
   * - BIO vector ordinary, GPL-only, and unexported classes
     - Block and Modules
     - Existing module ABI
     - Symbol and external-module checks
   * - Complete C fallback
     - Block
     - Disabled and C-only builds
     - Fallback and C-only suite
   * - Test-only failure controls
     - Block
     - Observe 18 native BIO vector stages
     - Native focused suite

The layout risk is a change in a BIO, vector, iterator, page, or folio offset,
size, alignment, or ownership field. The lifetime risk is a lost or duplicate
page pin, allocated-page release, folio dirty publication, deferred BIO
reference, or vector slot. The ordering risk is a wrong merge, append,
extraction, rollback, copy, release, dirty, workqueue, integrity, crypto, or
iterator advance order. The admission risk is a clone, length, capacity,
page-map, alignment, or partial-progress mistake. The export risk is a changed
ordinary, GPL-only, or unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The helpers must
retain one layout access, page or folio operation, iterator operation, mapping
operation, workqueue publication, integrity operation, or diagnostic. A helper
must not select page admission, merge, append, extraction, rollback,
alignment, copy, release, dirty, or advance order.

The 15 production entries retain five ordinary, six GPL-only, and four
unexported classes. The 39 helpers, five Rust test controls, C test controls,
and KUnit suite remain unexported. The complete C implementation is selected
by ``CONFIG_RUST_BIO_VECTOR_STATE=n``.

BIO split state
---------------

The package document is :doc:`native-wave6-bio-split-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - BIO, vector, iterator, limit, device, queue, BIO-set, crypto, integrity, trace, and throttle layouts
     - Block
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, KASAN, and KCSAN checks
   * - Vector cursor, physical address, maximum segment size, and scatter-gather gap operations
     - Block
     - Existing vector and segment primitives
     - Alignment, gap, segment, failure, and concurrent checks
   * - Split allocation, chaining, and status completion
     - Block lifecycle
     - Existing allocation and completion ownership
     - Split, chain, completion, KASAN, and adjacent checks
   * - Trace, fault, throttle, and no-account submission operations
     - Block
     - Existing diagnostic and dispatch ABI
     - Dispatch, native failure, lockdep, and SMP4 checks
   * - Five lifecycle bridges
     - Block lifecycle
     - Crate-internal ownership handoff
     - Focused and adjacent lifecycle suites
   * - BIO split ordinary, GPL-only, and unexported classes
     - Block and Modules
     - Existing module ABI
     - Symbol, Module.symvers, and external-module checks
   * - Complete C fallback
     - Block
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Test-only failure controls
     - Block
     - Observe 23 native BIO split stages
     - Native focused suite

The layout risk is a change in a BIO, vector, iterator, limit, device, queue,
BIO-set, crypto, integrity, trace, error conversion, or throttle field. The
ordering risk is a wrong boundary, gap, segment, alignment, allocation,
chaining, trace, throttle, or submission order. The admission risk is a
missing atomic, no-wait, zone-append, discard, or write-zeroes restriction.
The lifetime risk is a lost parent completion reference or a split submitted
without its chain. The export risk is a changed ordinary, GPL-only, or
unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The 21 helpers must
retain one layout access, vector calculation, allocation mode, trace operation,
or dispatch primitive. A helper must not select a split boundary or forward a
production entry to C.

The eight production entries retain one ordinary, two GPL-only, and five
unexported classes. The 21 helpers, five lifecycle bridges, five Rust test
controls, C test controls, and KUnit suite remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_BIO_SPLIT_STATE=n``.

BIO integrity state
-------------------

The package document is :doc:`native-wave6-bio-integrity-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - BIO, vector, iterator, page, device, queue, profile, payload, metadata, and memory-pool layouts
     - Block
     - Shared object layout and field ABI
     - Native, fallback, C-only, ABI, KASAN, and KCSAN checks
   * - T10 checksum generation and verification
     - Block
     - Existing protection-information algorithms
     - Auto, filesystem, completion, and diagnostic checks
   * - User iterator extraction, pinning, coalescing, copying, and release
     - Block
     - Existing user-copy and physical-page primitives
     - Mapping, native failure, KASAN, and KCSAN checks
   * - Flexible payload allocation and metadata buffer pools
     - Block
     - Existing allocation and reclaim ownership
     - Payload, auto, filesystem, failure, and diagnostic checks
   * - Deferred verification workqueue delivery
     - Block
     - Existing workqueue and completion ABI
     - Auto completion, lockdep, and SMP4 checks
   * - Integrity ordinary, GPL-only, and unexported classes
     - Block and Modules
     - Existing module ABI
     - Symbol, Module.symvers, and external-module checks
   * - Complete C fallback
     - Block
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Test-only failure controls
     - Block
     - Observe 20 native BIO integrity stages
     - Native focused suite

The layout risk is a change in a BIO, vector, iterator, page, device, queue,
integrity profile, payload, app tag, integrity action, or memory-pool field.
The ordering risk is a wrong action, allocation, mapping, pin transfer, page
merge, clone, trim, generate, verify, or completion order. The lifetime risk
is a payload released before verification, a lost bounce-buffer owner, or a
pin transferred twice. The export risk is a changed ordinary, GPL-only, or
unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The 44 helpers must
retain one layout access, page or vector operation, extraction operation,
allocation operation, workqueue operation, or error conversion. A helper must
not select integrity state or forward a production entry to C.

The 21 production entries retain four ordinary, two GPL-only, and 15
unexported classes. The 44 helpers, five Rust test controls, C test controls,
and KUnit suite remain unexported. The complete C implementation is selected
by ``CONFIG_RUST_BIO_INTEGRITY_STATE=n``.

Request merge state
-------------------

The package document is :doc:`native-wave6-request-merge-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Request, BIO, queue, elevator, plug, and list layouts
     - Block
     - Shared object and linked-list storage
     - Native, fallback, C-only, ABI, and diagnostic checks
   * - Cgroup, integrity, crypto, atomic-write, and queue checks
     - Block
     - Existing compatibility and queue primitives
     - Eligibility, merge type, failure, and SMP4 checks
   * - Physical BIO back, front, and discard merges
     - Block
     - Existing request storage, tracing, and statistics
     - Plug, list, scheduler, and adjacent checks
   * - Elevator callback and hash lookup
     - Block
     - Existing scheduler callback ABI
     - Elevator selection and lockdep checks
   * - Request merge ordinary, GPL-only, and unexported classes
     - Block and Modules
     - Existing module ABI
     - Symbol, Module.symvers, and external-module checks
   * - Complete C fallback
     - Block
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Test-only failure controls
     - Block
     - Observe seven merge stages
     - Native focused suite

The layout risk is a change in a request, BIO, queue, elevator, plug, or list
field. The ordering risk is a wrong eligibility, cache, callback, plug, hash,
or scheduler order. The lifetime risk is a request released after a scheduler
merge or a merge published with the wrong adjacent request. The export risk is
a changed ordinary, GPL-only, or unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The 27 helpers must
retain one layout access, compatibility check, linked-list operation, callback,
hash lookup, physical merge operation, or error conversion. A helper must not
select merge state or forward a production entry to C.

The seven production entries retain one ordinary, two GPL-only, and four
unexported classes. The 27 helpers, five Rust test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE=n``.

Block-mq tag state
------------------

The package document is :doc:`native-wave6-blk-mq-tag-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Tag-map, sbitmap, hardware-queue, software-queue, and request layouts
     - Block
     - Shared allocation and queue state
     - Native, fallback, C-only, ABI, and diagnostic checks
   * - Sbitmap allocation, clear, resize, wait, and wake operations
     - Block
     - Existing bitmap and waitqueue primitives
     - Allocation, batch, resize, wait, and SMP4 checks
   * - Tag-map lock and active-user accounting
     - Block
     - Existing IRQ-safe lock and wake-batch ordering
     - Busy, idle, failure, and SMP4 checks
   * - Hardware-queue run, remap, request count, and trace operations
     - Block
     - Existing dispatch and callback boundary
     - Wait-loop, driver-tag, and lockdep checks
   * - Tag-map initialization, freeing, and iteration
     - Block
     - Existing allocation, RCU, and iterator lifetime
     - Focused and adjacent checks
   * - Unique-tag ordinary export
     - Block and Modules
     - Existing module ABI
     - Symbol, Module.symvers, and external-module checks
   * - Complete C fallback
     - Block
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Test-only failure and wait controls
     - Block
     - Observe ten tag stages and deterministic wakeup
     - Native focused suite

The layout risk is a change in a tag-map, sbitmap, hardware-queue,
software-queue, request, or tag-set field. The ordering risk is a wrong active
transition, wait registration, queue run, remap, inactive rollback, tag clear,
or wakeup. The lifetime risk is a tag released twice, returned without a
successful allocation, or hidden by an inactive hardware queue. The export risk
is a changed ordinary or unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The 21 helpers must
retain one layout access, bitmap operation, lock operation, wait primitive,
dispatch operation, trace event, or error conversion. A helper must not select
tag state or forward a production entry to C.

The 11 production entries retain one ordinary and ten unexported classes. The
21 helpers, six Rust test controls, and KUnit suite remain unexported. The
complete C implementation is selected by ``CONFIG_RUST_BLOCK_MQ_TAG_STATE=n``.

Writeback work state
--------------------

The package document is :doc:`native-wave6-writeback-io-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Writeback, inode, superblock, work, completion, and BDI layouts
     - Writeback
     - Shared queue, lifetime, and error state
     - Native, fallback, C-only, ABI, and diagnostic checks
   * - Work and inode locks, intrusive lists, and state bits
     - Writeback
     - Existing lock and atomic-bit contracts
     - FIFO, completion, start, and SMP4 checks
   * - Workqueue wake, delayed wake, RCU, and plug operations
     - Writeback
     - Existing scheduler and callback boundary
     - Worker, background, flusher, and lockdep checks
   * - Page and inode writeback execution
     - Writeback and Filesystems
     - Existing IO engine and filesystem callbacks
     - Explicit work, inode sync, adjacent, and diagnostic checks
   * - Dirty thresholds, periodic state, and accounting
     - Writeback
     - Existing global and per-BDI policy
     - Native policy order and fallback checks
   * - Trace events and writeback errors
     - Writeback
     - Existing observability and error propagation
     - Boot, failure, and external-module checks
   * - Ordinary inode-sync exports
     - Writeback and Modules
     - Existing module ABI
     - Symbol, Module.symvers, and external-module checks
   * - Complete C fallback
     - Writeback
     - Disabled and C-only builds
     - Fallback and C-only suites

The layout risk is a change in a writeback, inode, work, completion, or BDI
field. The ordering risk is a wrong FIFO removal, completion publication,
running bit, explicit and policy check order, or wakeup. The lifetime risk is
an auto-freed work item accessed after release or a completion pointer used
after its final decrement. The export risk is a changed ordinary or
unexported symbol.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change. The 44 helpers must
retain one layout access, lock operation, list operation, state bit, RCU
critical section, workqueue operation, threshold check, trace event, or error
conversion. A helper must not select work policy or forward a production entry
to C.

The 11 production entries retain two ordinary and nine unexported classes. The
44 helpers and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_WRITEBACK_IO_STATE=n``.

Futex wait, wake, and atomic wake
---------------------------------

The package document is :doc:`native-wave6-futex-wait-wake-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Futex key, hash bucket, queue, and plist layouts
     - Futex
     - Shared hashed-waiter storage
     - Native, fallback, C-only, and diagnostic checks
   * - Private-hash references and one and two-bucket locks
     - Futex
     - Existing reference and lock-order contract
     - Real, fault, PI, and SMP4 checks
   * - Atomic user access, operation decode, and fault repair
     - Architecture and Futex
     - Existing user-access and architecture atomic ABI
     - Atomic, failure, and diagnostic checks
   * - Wake callbacks, wake queues, timers, and restart state
     - Futex and Scheduler
     - Existing task wake and timer contracts
     - Wake, timeout, signal, and lockdep checks
   * - Production export classes
     - Futex and Modules
     - Existing internal-symbol boundary
     - Symbol, Module.symvers, and modpost checks
   * - Complete C fallback
     - Futex
     - Disabled and C-only builds
     - Fallback and C-only suites

The layout risk is a change in a futex key, hash bucket, queue, wake callback,
timer, restart block, task, or plist node. The ordering risk is a wrong
two-bucket lock order, atomic result publication, private or shared retry,
priority-inheritance rejection, wake limit, unlock, or queue flush. The
lifetime risk is a bucket reference released after a waiter is published or a
queue node observed after wake ownership moves. The export risk is an
unexported atomic-wake entry becoming accessible.

The exit condition for each boundary is a clean focused, diagnostic, ABI, and
symbol matrix after a layout or contract change. The 32 helpers must retain
one key, hash, lock, list, state, user-access, wake, timer, or error
operation. A helper must not select wait or wake policy or forward a
production entry to C.

All four production entries remain unexported. The 32 helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_FUTEX_WAIT_WAKE=n``.

Futex requeue and fixed PI wait
-------------------------------

The package document is :doc:`native-wave6-futex-requeue-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Futex key, queue, plist, and PI-state layout
     - Futex
     - Shared hashed waiter and PI ownership storage
     - Native, fallback, C-only, and diagnostic checks
   * - Fixed rtmutex waiter storage
     - Futex and Locking
     - Opaque rtmutex waiter layout and alignment
     - Build assertion, real PI, and diagnostic checks
   * - Bucket and PI mutex locks
     - Futex and Locking
     - Existing waiter and proxy-lock order
     - Contended, signal, timeout, and lockdep checks
   * - Requeue-state synchronization and early wake
     - Futex
     - Existing waiter and requeue publication protocol
     - Early wake, requeue, and repeat checks
   * - Timers and private-hash references
     - Futex and Time
     - Existing timeout and waiter-lifetime contract
     - Real wait, failure, and diagnostic checks
   * - Production export classes
     - Futex and Modules
     - Existing internal-symbol boundary
     - Symbol, Module.symvers, and modpost checks
   * - Complete C fallback
     - Futex
     - Disabled and C-only builds
     - Fallback and C-only suites

The layout risk is a change in a futex key, queue, plist node, PI state,
rtmutex waiter, timer, or private-hash reference. The ordering risk is a wrong
waiter initialization, target-key attachment, wait setup, requeue-state read,
early unqueue, owner repair, proxy wait, cleanup, unlock, or timer
destruction. The lifetime risk is a fixed waiter or timer released while the
requeue side still owns it, or a PI-state reference dropped twice. The export
risk is an unexported requeue or fixed-wait entry becoming accessible.

The fixed-wait storage is 256 bytes with 16-byte alignment. C static
assertions check the real rtmutex waiter size and alignment. The exit
condition for each boundary is a clean focused, diagnostic, ABI, and symbol
matrix after a layout or contract change.

The 63 helpers must retain one key, bucket, queue, lock, timer, rtmutex,
user-access, callback, or error operation. A helper must not select requeue or
wait policy or forward a production entry to C.

Both production entries remain unexported. The 63 helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_FUTEX_REQUEUE=n``.

Futex PI lock and unlock
------------------------

The package document is :doc:`native-wave6-futex-pi-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Futex key, bucket, queue, plist, and PI-state layout
     - Futex
     - Shared hashed waiter and PI owner storage
     - Native, fallback, C-only, and diagnostic checks
   * - Fixed rtmutex waiter storage
     - Futex and Locking
     - Opaque rtmutex waiter layout and alignment
     - Build assertion, real PI, and diagnostic checks
   * - Bucket, PI wait, and rtmutex lock order
     - Futex and Locking
     - Existing proxy and owner publication order
     - Contended, signal, fault, retry, and lockdep checks
   * - PI-state and task references
     - Futex and Scheduler
     - Existing owner and waiter lifetime contract
     - Handoff, stale waiter, repeat, and failure checks
   * - Timers, user access, and wake callbacks
     - Futex, Time, and Architecture
     - Existing timeout, fault, and dependent wake contract
     - Real wait, fault, and diagnostic checks
   * - Production export classes
     - Futex and Modules
     - Existing internal-symbol boundary
     - Symbol, Module.symvers, and modpost checks
   * - Complete C fallback
     - Futex
     - Disabled and C-only builds
     - Fallback and C-only suites

The layout risk is a change in a futex key, queue, plist node, PI state, task,
rtmutex waiter, timer, or private-hash reference. The ordering risk is a wrong
bucket lock, PI wait lock, proxy startup, owner publication, queue removal, or
dependent wake. The lifetime risk is a PI-state reference lost during stale
waiter removal or handoff. The export risk is an unexported lock or unlock
entry becoming accessible.

The fixed-wait storage is 256 bytes with 16-byte alignment. C static
assertions check the real rtmutex waiter size and alignment. The exit condition
for each boundary is a clean focused, diagnostic, ABI, and symbol matrix after
a layout or contract change.

The 43 helpers must retain one key, bucket, queue, lock, timer, rtmutex,
user-access, reference, callback, or error operation. A helper must select no
lock, unlock, retry, or handoff policy and must not forward a production entry
to C.

Both production entries remain unexported. The 43 helpers, Rust test controls,
and KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_FUTEX_PI_STATE=n``.

CFS bandwidth state
-------------------

The package document is
:doc:`native-wave6-sched-cfs-bandwidth-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Bandwidth and fair-runqueue layouts
     - Scheduler
     - Shared runtime, throttle, timer, and accounting storage
     - Focused, adjacent, and diagnostic matrices
   * - Static bandwidth-use key and slice sysctl
     - Scheduler
     - Compile-time fast path and global policy read
     - Runtime accounting and return cases
   * - Raw spinlocks and interrupt-save flags
     - Scheduler and Locking
     - Existing runqueue and bandwidth lock order
     - Period, slack, throttle, and lockdep cases
   * - RCU throttle list
     - Scheduler
     - Existing list lifetime and hierarchy ownership
     - Throttle, unthrottle, and distribution cases
   * - Hierarchy and task-work callbacks
     - Scheduler
     - Existing group walk and proxy execution contract
     - Throttle, unthrottle, and concurrency cases
   * - Runtime distribution and IPI mechanics
     - Scheduler
     - Existing lock juggling, remote unthrottle, and leaf repair
     - Period, slack, and concurrent task cases
   * - Hrtimer operations
     - Time and Scheduler
     - Existing period and slack timer contract
     - Period, slack, and startup cases
   * - Reschedule operation
     - Scheduler
     - Existing idle CPU wake primitive
     - Unthrottle and real-task cases
   * - Complete C fallback
     - Scheduler
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Scheduler
     - Observe state decisions and failure consumption
     - Native focused suite

The layout risk is a bandwidth or fair-runqueue offset change that makes Rust
read or update the wrong runtime, clock, list, or hierarchy state. The ordering
risk is a throttle-list addition, hierarchy freeze, flag publication, or donor
work setup in the wrong order. The unthrottle risk is skipped runtime catch-up,
an inverted load check, missing throttled-time accounting, or an unrepaired
leaf list. The timer risk is an idle or refresh-boundary decision that starts
distribution without valid runtime. The return risk is a missing reservation,
an early slack timer, or a tuple update outside the bandwidth lock.

The exit condition for each boundary is a clean focused, adjacent, diagnostic,
ABI, and symbol matrix after a layout or contract change.

The 56 helpers must retain one layout read, field update, lock operation, list
operation, hierarchy walk, task-work operation, hrtimer operation,
distribution primitive, or reschedule operation. A helper must not select a
refill, throttle, unthrottle, period, slack, or runtime-return transition and
must not forward a production entry to C.

All eight production entries remain unexported. The 56 helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE=n``.

Real-time group bandwidth state
-------------------------------

The package document is
:doc:`native-wave6-sched-rt-group-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task-group, bandwidth, runqueue, and flag layouts
     - Scheduler
     - Shared hierarchy and runtime storage
     - Focused, adjacent, and diagnostic matrices
   * - Raw bandwidth, runtime, and runqueue locks
     - Scheduler and Locking
     - Existing timer, hierarchy, and runqueue lock order
     - Period, excess, and lockdep cases
   * - Cpumask and hierarchy traversal
     - Scheduler
     - Existing topology and RCU traversal contract
     - Period, schedulability, and SMP1 cases
   * - Sibling runtime distribution
     - Scheduler
     - Existing multi-runqueue borrowing primitive
     - Borrowing and period cases
   * - Hrtimer operations
     - Time and Scheduler
     - Existing period and startup contract
     - Timer startup and real-task cases
   * - Runqueue clock, enqueue, and dequeue operations
     - Scheduler
     - Existing queue and reschedule contract
     - Overrun, excess, and concurrent RT cases
   * - Task and task-group reads
     - Scheduler
     - Shared classification and hierarchy storage
     - Admission and attach cases
   * - Complete C fallback
     - Scheduler
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Scheduler
     - Observe decisions and consume injected failures
     - Native focused suite

The layout risk is a task-group, bandwidth, runqueue, or flag offset mismatch.
The timer risk is an unbounded CPU iterator, skipped overrun accounting, stale
throttle state, or a wrong idle result. The excess risk is a zero-runtime
throttle, ignored priority boost, or dequeue without throttle publication. The
admission risk is an overflowing conversion, a protected root tuple, or a child
ratio greater than its parent.

The forty-eight helpers must retain one layout read, field update, lock
operation, iterator operation, hierarchy operation, timer operation, or
runqueue operation. A helper must not select an admission, timer-start,
runtime-excess, replenishment, unthrottle, configuration, or attach transition.

All fourteen production entries remain unexported. The helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_SCHED_RT_GROUP_STATE=n``.

Scheduler utilization clamp state
---------------------------------

The package document is
:doc:`native-wave6-sched-uclamp-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, runqueue, task-group, clamp, and bucket layouts
     - Scheduler
     - Shared request, effective, and accounting storage
     - Focused, adjacent, and diagnostic matrices
   * - Utilization clamp static branch
     - Scheduler
     - Existing monotonic fast-path activation contract
     - Request and real-task cases
   * - Raw task and runqueue locks
     - Scheduler and Locking
     - Existing active-task accounting lock order
     - Reaccount, concurrent, and lockdep cases
   * - RCU and CSS hierarchy traversal
     - Scheduler and Cgroups
     - Existing descendant and task membership contract
     - Group propagation and diagnostic cases
   * - Task group parent and effective storage
     - Scheduler
     - Existing group lifetime and hierarchy ownership
     - Effective value and group initialization cases
   * - Scheduler attribute and task class reads
     - Scheduler
     - Shared policy and delayed-task classification
     - Request and task lifecycle cases
   * - Bucket bitfields and warning mechanics
     - Scheduler
     - Existing compact runqueue storage and defensive contract
     - Aggregation, refresh, and diagnostic cases
   * - Sysctl and cgroup request storage
     - Scheduler
     - Existing policy input and exact percent storage
     - Request, adjacent, and production checks
   * - Complete C fallback
     - Scheduler
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Scheduler
     - Observe decisions and consume injected failures
     - Native focused suite

The layout risk is a task, runqueue, task group, clamp, bucket, or scheduler
attribute offset mismatch. The request risk is an accepted reversed or
out-of-range request, or static branch activation before validation. The
effective risk is a group cap applied after the system default or a stale
user-defined bit. The accounting risk is a double decrement, empty-bucket
overflow, stale aggregate maximum, or lost idle retention.

The fifty-two helpers must retain one layout read, field update, lock
operation, iterator operation, task walk, static branch operation, or warning
operation. A helper must not select a request reset, effective value, bucket
aggregation, reaccounting, initialization, or group propagation transition.

All twenty-one production entries remain unexported. The helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_SCHED_UCLAMP_STATE=n``.

Timerfd state
-------------

The package document is :doc:`native-wave6-timerfd-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Timerfd, hrtimer, alarm, file, iterator, and itimerspec layouts
     - Time and VFS
     - Shared descriptor, timer, callback, and user-copy storage
     - Focused, adjacent, and diagnostic matrices
   * - Waitqueue and cancellation-list locks
     - Time and Locking
     - Existing expiration and clock-change lock order
     - Read, settime, cancellation, and lockdep cases
   * - Hrtimer and alarm operations
     - Time
     - Existing clock-base, expiration, cancellation, and forward primitives
     - One-shot, periodic, and realtime cases
   * - Descriptor installation and release
     - VFS
     - Existing file descriptor and RCU lifetime contract
     - Lifecycle, concurrent, and production checks
   * - User itimerspec copies
     - Time and VFS
     - Existing user-access and compatibility-format boundary
     - Invalid input, output, and 32-bit compatibility checks
   * - Timer callbacks and file operations
     - Time and VFS
     - Existing callback and file-operation ABI
     - Expiration, poll, read, release, and adjacent cases
   * - Architecture syscall wrappers
     - Architecture
     - Existing syscall ABI and compatibility convention
     - Native, fallback, C-only, and ABI checks
   * - Complete C fallback
     - Time
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Time
     - Observe decisions and consume injected failures
     - Native focused suite

The layout risk is a timerfd, hrtimer, alarm, file, iterator, or itimerspec
offset mismatch. The cancellation risk is a stale list entry, missed clock
change, or canceled read that rearms. The timer risk is a lost periodic tick,
double expiration, or the wrong relative or absolute mode. The read risk is a
tick copied under the waitqueue lock or a canceled read that consumes state.

The forty-four helpers must retain one layout read, field update, lock
operation, time conversion, user copy, descriptor operation, timer operation,
callback handoff, or release operation. A helper must not select create
validity, cancellation policy, restart policy, poll readiness, read accounting,
timer replacement, or release order.

All fourteen production entries remain unexported. The helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_TIMERFD_STATE=n``.

Alarm timer state
-----------------

The package document is :doc:`native-wave6-alarmtimer-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Alarm, base, hrtimer, timerqueue, task, and POSIX timer layouts
     - Time, Scheduler, and POSIX
     - Shared timer, callback, sleep, and signal storage
     - Focused, adjacent, and diagnostic matrices
   * - Alarm base spinlock
     - Time and Locking
     - Existing queue and hrtimer ordering
     - Start, expiry, cancellation, and lockdep cases
   * - Hrtimer and timerqueue primitives
     - Time
     - Existing timer queue, setup, start, and cancellation operations
     - Expiry, replacement, and concurrent cases
   * - RTC selection and suspend handling
     - Time and RTC
     - Existing hardware alarm and suspend wakeup contract
     - RTC-backed clock and POSIX creation cases
   * - Alarm tracepoints
     - Tracing and Time
     - Existing tracepoint ABI and callback ordering
     - Start, expiry, cancellation, and diagnostic cases
   * - POSIX signal lock and delivery
     - POSIX and Time
     - Existing timer callback and signal queue contract
     - POSIX creation, arming, and adjacent cases
   * - Task sleep scheduling and stack hrtimer setup
     - Scheduler and Time
     - Existing sleep, restart, and stack lifetime contract
     - Fallback, adjacent, and compile matrices
   * - C POSIX callback wrappers and public exports
     - Time and POSIX
     - Existing POSIX operation ABI and GPL export class
     - Native, fallback, C-only, and ABI checks
   * - Complete C fallback
     - Time
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Time
     - Observe decisions and consume injected failures
     - Native focused suite

The layout risk is an alarm, base, timerqueue node, hrtimer, task, or POSIX
timer offset mismatch. The queue risk is a duplicate insertion, missing removal,
or removal while the callback still runs. The start risk is a relative expiry
treated as absolute or a queue transition without the matching hrtimer.

The forwarding risk is an undercount at an exact interval boundary or a
remaining-time sign error. The POSIX risk is a missing RTC or capability check,
a no-signal timer placed on the queue, or a signal delivered from the wrong
lock context.

The thirty-two helpers must retain one layout read, field update, lock operation,
timerqueue operation, hrtimer operation, time read, callback handoff, RTC check,
or POSIX timer operation. A helper must not select start validity,
cancellation policy, overrun accounting, clock mapping, timer creation policy,
or arming policy.

The seven public alarm API entries remain GPL-exported. The six clock, POSIX
timer, and delivery entries remain unexported. The helpers, Rust test controls,
and KUnit suite remain unexported. The complete C implementation is selected
by ``CONFIG_RUST_ALARMTIMER_STATE=n``.

POSIX CPU timer state
---------------------

The package document is :doc:`native-wave6-posix-cpu-timer-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Task, signal, POSIX timer, CPU timer, and timer-work layouts
     - Scheduler, POSIX, and Time
     - Shared task, signal, callback, and timer storage
     - Focused, adjacent, and diagnostic matrices
   * - Sighand and timer locks
     - Scheduler, POSIX, and Time
     - Existing timer queue and callback ordering
     - Timer lifecycle, retry, and lockdep cases
   * - RCU and PID lookup
     - Scheduler and Time
     - Existing task lifetime and reaping contract
     - Clock read, creation, rearm, and concurrent cases
   * - Cputime architecture and atomic sampling
     - Scheduler and Architecture
     - Existing accounting and scheduler runtime contract
     - Process and thread clock cases
   * - Timerqueue and expiry-list primitives
     - Time
     - Existing ordered queue and firing-list contract
     - Lifecycle, replacement, rearm, and exit cases
   * - Signal and task-work operations
     - POSIX, Scheduler, and Time
     - Existing signal delivery and callback contract
     - Native focused and adjacent cases
   * - Nanosleep and syscall adapters
     - POSIX, Time, and Architecture
     - Existing restart, signal, and syscall ABI
     - Fallback, adjacent, and compile matrices
   * - C fallback definitions
     - Time
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Time
     - Observe stages and consume injected failures
     - Native focused suite

The layout risk is a task, signal, timer, queue node, or work entry offset
mismatch. The replacement risk is a timer freed while its expiry list is
active. The rearm risk is an undercount at an exact interval boundary. The
process risk is a thread sample used for a process timer or a stale RLIMIT_CPU
expiry.

The twenty-seven helpers must retain one field operation, lock operation, RCU
or PID lookup, cputime sample, timerqueue operation, signal operation,
task-work initialization operation, or scalar conversion. A helper must not
select timer arm, replacement, cancellation, overrun, or queue-release policy.

All sixteen production entries remain unexported. The helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_POSIX_CPU_TIMER_STATE=n``.

Clocksource watchdog state
--------------------------

The package document is :doc:`native-wave6-clocksource-watchdog-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Clocksource and watchdog layouts
     - Time
     - Shared timer, list, timestamp, result, and per-CPU storage
     - Focused, adjacent, and diagnostic matrices
   * - IRQ-safe and raw watchdog locks
     - Time and Locking
     - Existing timer, work, result, and stop ordering
     - Timer, selection, demotion, and lockdep cases
   * - Timer and workqueue primitives
     - Time
     - Existing pinned timer and asynchronous reselection contract
     - Start, stop, reset, and concurrent policy cases
   * - Clocksource reads and conversion
     - Time and Architecture
     - Existing raw counter, modulus, and nanosecond conversion contract
     - Frequency limits, readout, and remote skew cases
   * - Per-CPU dispatch, CPU, and NUMA topology
     - Time, CPU, and NUMA
     - Existing call-single, online CPU, and node-distance contract
     - SMP1, SMP4, and remote timeout cases
   * - List, rating, selection, and logging
     - Time
     - Existing registration, demotion, and diagnostic contract
     - Selection, unstable, restart, and diagnostic cases
   * - C fallback definitions
     - Time
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Time
     - Observe stages and consume injected failures
     - Native focused suite

The lock risk is a timer interrupt arriving while a process-context caller
holds the watchdog spinlock. The result risk is a stale result retained for the
next watched source. The list risk is a missing watched source or a source added
from an already linked node.

The frequency risk is a source delta treated as unsigned. The remote risk is a
stale sequence result or a callback that still holds the call-single lock. The
reset risk is a retained timestamp after selection, suspend, or reference
replacement.

The sixty-three helpers must retain one field operation, lock operation, result
publication, sequence operation, callback dispatch, list operation, clocksource
read, timer operation, topology lookup, or logging operation. A helper must not
select frequency validity, CPU skew validity, unstable policy, watchdog
selection, reset order, or stop policy.

All fourteen production entries remain unexported. The helpers, Rust test
controls, and KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE=n``.

Timer tick broadcast state
--------------------------

The package document is :doc:`native-wave6-tick-broadcast-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Broadcast device and static masks
     - Time
     - Shared periodic, oneshot, pending, force, and online state
     - Focused, adjacent, and diagnostic matrices
   * - Raw broadcast lock
     - Time and Locking
     - Existing CPU entry, exit, install, and suspend ordering
     - Control, oneshot, offline, hotplug, and lockdep cases
   * - Clockevent operations
     - Time and Clockevents
     - Existing device exchange, shutdown, state, programming, and resume contract
     - Install, periodic, oneshot, suspend, and resume cases
   * - Callback bodies and hrtimer broadcasting
     - Time
     - Existing IRQ, hrtimer, and architecture delivery contract
     - Local shutdown, expired event, and hotplug pull cases
   * - Per-CPU device topology and module references
     - Time and Modules
     - Existing local-device, CPU lookup, and reference lifetime contract
     - SMP1, SMP4, replacement, and concurrent cases
   * - C fallback definitions
     - Time
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Time
     - Observe stages and consume injected failures
     - Native focused suite

The lock risk is a clockevent callback that enters broadcast code while the
broadcast lock is held. The install risk is a stale callback or an unbalanced
module reference after device replacement.

The oneshot risk is a missing pending, force, or active mask update. The exit
risk is a local timer programmed after its expiry. The hotplug risk is an
hrtimer broadcast assignment left bound to a dying CPU.

The sixty-five helpers must retain one field operation, lock operation, mask
operation, clockevent operation, callback dispatch, module operation, topology
lookup, or scalar operation. A helper must not own multi-step install,
periodic, oneshot, suspend, resume, offline, or hotplug ordering.

Sixteen production entries remain unexported. ``tick_broadcast_control()``
retains its existing GPL-only export. The helpers, Rust test controls, and
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_TICK_BROADCAST_STATE=n``.

Timekeeping read state
----------------------

The package document is :doc:`native-wave6-timekeeping-read-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Core and fast timekeeper layouts
     - Time
     - Shared readout bases, offsets, coarse values, and multigrain floor
     - Focused, adjacent, and diagnostic matrices
   * - Clocksource read and conversion
     - Time and Architecture
     - Existing counter, modulus, and nanosecond conversion contract
     - Fast, protected, and concurrent read cases
   * - Seqcount and latch primitives
     - Time and Locking
     - Existing protected snapshot and NMI-safe publication ordering
     - Forward progress, concurrency, and diagnostic cases
   * - Raw atomic access and warning emission
     - Time and Locking
     - Existing multigrain ownership, suspended warning, and no-instrument rules
     - Multigrain, suspended, and failure cases
   * - Scalar time conversion and fallback
     - Time
     - Bounded arithmetic and the complete C implementation
     - Representation, fallback, and C-only cases
   * - Native test controls and KUnit suite
     - Time
     - Observe stages and consume injected failures
     - Native focused suite

The NMI risk is a fast reader or helper that does not retain the ``notrace``
contract. The sequence risk is a protected reader that publishes before its
sequence validates.

The multigrain risk is reversed floor ordering or a stale losing compare-and-swap
value. The offset risk is a missed clock-was-set update or an early leap-second
adjustment.

The no-instrument risk is an instrumentation call from
``__ktime_get_real_seconds()``. The export risk is a helper or test control that
becomes visible to modules.

The nineteen helper entry points must retain one field operation, pointer
operation, sequence operation, atomic operation, warning operation, scalar
conversion, or clocksource operation. A helper must not own fast-reader retry,
clock-domain selection, multigrain comparison, hrtimer offset refresh, or failure
policy.

Four production entries remain unexported. Four retain ordinary exports.
Fifteen retain GPL-only exports. The helpers, Rust test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_TIMEKEEPING_READ_STATE=n``.

UDP send and checksum state
---------------------------

The package document is :doc:`native-wave6-udp-send-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, UDP, skb, flow, and cork layouts
     - Networking
     - Shared transport and IP output data
     - Focused, adjacent, and diagnostic matrices
   * - GSO and checksum field publication
     - Networking
     - Existing skb and UDP transport contract
     - GSO, no-check, partial, hardware, and software cases
   * - Socket lock and IP output
     - Networking
     - Existing pending publication and transmit ownership contract
     - Push, flush, splice, failure, and concurrent cases
   * - Checksum, statistics, and diagnostic primitives
     - Networking
     - Existing packet checksum and error-reporting contract
     - Linear and fragmented checksum, loopback, and failure cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe events and consume injected failures
     - Native focused suite

The layout risk is a socket, UDP, skb, flow, or cork offset mismatch. The GSO
risk is a segment size, count, or checksum policy that the IP output path cannot
carry. The ownership risk is a validation error that returns without consuming
the skb.

The pending risk is a push or flush that resets state before the previous
operation completes. The concurrency risk is a shared event counter that is
not atomic. The export risk is a helper or test control that becomes visible
to modules.

The forty-three helpers must retain one field operation, layout operation,
socket-lock operation, checksum operation, statistics operation, skb-drop
operation, or IP-output operation. A helper must not own GSO validation,
checksum selection, send error conversion, push, flush, or splice ordering.

Four production entries remain unexported. ``udp4_hwcsum()`` retains its
GPL-only export. ``udp_set_csum()`` retains its ordinary export. The helpers,
Rust test controls, and KUnit suite remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_UDP_SEND_STATE=n``.

UDP datagram receive state
--------------------------

The package document is :doc:`native-wave6-udp-receive-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, UDP, skb, queue, and message layouts
     - Networking
     - Shared transport, copy, and receive data
     - Focused, adjacent, and diagnostic matrices
   * - Reader and producer queue locks
     - Networking
     - Existing FIFO splice and receive-memory contract
     - Peek, truncate, ioctl, failure, and concurrent cases
   * - Checksum and statistics primitives
     - Networking
     - Existing packet validation and error accounting contract
     - Checksum retry, queue, and loopback cases
   * - Packet copy and control-message publication
     - Networking
     - Existing message iterator, address, and cmsg ABI
     - Receive, peek, truncate, and read-actor cases
   * - XFRM, netfilter, filter, and encapsulation callbacks
     - Networking
     - Existing input policy and socket callback contract
     - Queue admission and adjacent networking cases
   * - Multicast hash traversal and RCU protection
     - Networking
     - Existing UDP table and socket lookup contract
     - Multicast delivery and concurrent receive cases
   * - GSO segmentation and protocol resubmission
     - Networking
     - Existing UDP segmentation and IP input contract
     - GSO retry and adjacent receive cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe events and consume injected failures
     - Native focused suite

The truncation risk is a copy that publishes the wrong message length or loses
the peek offset. The checksum risk is a bad datagram that remains queued or
charges receive memory twice.

The ownership risk is an error path that returns without consuming the skb.
The multicast risk is a clone without an owner after a resubmission result.
The configuration risk is a helper dependency on the UDP core option.

The seventy-five helpers must retain one field operation, queue operation,
checksum operation, packet-copy operation, callback operation, statistics
operation, skb transition, or platform ioctl operation. A helper must not own
peek or truncation policy, retry ordering, delivery selection, error
conversion, or final packet ownership.

Four direct production entries and four internal production entries remain
unexported. The helpers, Rust test controls, and KUnit suite remain unexported.
The complete C implementation is selected by
``CONFIG_RUST_UDP_RECEIVE_STATE=n``.

TCP send admission and queue state
----------------------------------

The package document is :doc:`native-wave6-tcp-send-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, TCP, skb, and message layouts
     - Networking
     - Shared stream, iterator, and socket data
     - Focused, adjacent, and diagnostic matrices
   * - Socket lock and stream-memory wait
     - Networking
     - Existing socket serialization and timeout contract
     - Ordinary, wait, partial, and concurrent cases
   * - Page-fragment allocation and payload copy
     - Networking
     - Existing page, fragment, and memory-accounting contract
     - Copy, splice, and shutdown cases
   * - Zerocopy request and devmem binding lifetime
     - Networking
     - Existing ubuf, devmem, and completion callback contract
     - Zerocopy rejection and failure cases
   * - Fast Open request allocation and stream connect
     - Networking
     - Existing TFO feature, request, and connect contract
     - Fast Open rejection and failure cases
   * - TCP queue metadata and write-sequence primitives
     - Networking
     - Existing TCP write-queue and skb metadata contract
     - Locked send, EOR, splice EOF, and concurrent cases
   * - Push, transmit, timestamp, and wakeup callbacks
     - Networking
     - Existing output, poll, and transport callback contract
     - Ordinary, error, and adjacent output cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe stages and consume injected failures
     - Native focused suite

The Fast Open risk is a request that remains allocated or a failed connect that
publishes connection state. The zerocopy risk is an unreleased request or
devmem binding.

The wait risk is a completed partial send that loses its result or wakes the
wrong poll waiter. The queue risk is a write-sequence or skb end-sequence
publication before payload ownership is complete.

The sixty helpers must retain one field operation, allocation operation, copy
operation, queue operation, wait operation, callback operation, or transport
operation. A helper must not own send-mode selection, retry ordering, partial
result conversion, Fast Open ordering, or final allocation cleanup.

Four entries remain unexported, including the internal Fast Open and splice
entries. ``tcp_sendmsg()`` retains its ordinary export and
``tcp_sendmsg_locked()`` and ``tcp_rate_check_app_limited()`` retain their
GPL-only exports. Helpers, Rust test controls, and the KUnit suite remain
unexported. The complete C implementation is selected by
``CONFIG_RUST_TCP_SEND_STATE=n``.

TCP write-queue and memory state
--------------------------------

The package document is :doc:`native-wave6-tcp-write-queue-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, TCP, skb, and message layouts
     - Networking
     - Shared stream, queue, and socket data
     - Focused, adjacent, and diagnostic matrices
   * - Process-wide pressure and statistics
     - Networking
     - Existing advisory pressure and SNMP contract
     - Pressure publication and duration cases
   * - Stream memory and forward allocation
     - Networking
     - Existing socket memory-accounting contract
     - Write-budget, threshold, and concurrent cases
   * - TCP skb sequence, flags, and queue anchors
     - Networking
     - Existing TCP write-queue and skb metadata contract
     - Entail, push, purge, and concurrent cases
   * - Page-fragment and skb release primitives
     - Networking
     - Existing skb ownership and accounting contract
     - Purge and failure-recovery cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe stages and consume injected failures
     - Native focused suite

The pressure risk is a collision that loses the original duration start or
reports the wrong statistic transition. The write-budget risk is a forced
schedule that over-admits memory or leaves forward allocation stranded.

The queue risk is publishing skb sequence or flags before ownership, or freeing
a write skb after its queue anchor has been reused. The teardown risk is an
order mismatch between write queue, retransmit queue, and timestamp anchors.

The helpers retain one field read, field write, allocation, statistics,
queue operation, or transport operation. They do not own pressure collision,
write-budget fallback, queue publication order, or purge order. Six production
entries, helpers, and Rust test controls remain unexported. The ordinary
``tcp_stream_memory_free()`` export is retained. The complete C implementation
is selected by ``CONFIG_RUST_TCP_WRITE_QUEUE_STATE=n``.

TCP loss detection and recovery state
--------------------------------------

The package document is :doc:`native-wave6-tcp-loss-recovery-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, TCP, skb, and congestion-control layouts
     - Networking
     - Shared loss and recovery data
     - Focused, adjacent, and diagnostic matrices
   * - Timestamp-sorted and retransmit queues
     - Networking
     - Existing TCP queue storage and ordering
     - RACK scan, NewReno, and concurrency cases
   * - TCP skb loss and retransmit bits
     - Networking
     - Existing skb metadata contract
     - Loss accounting and failure cases
   * - Fragmentation and retransmit dispatch
     - Networking
     - Existing skb ownership and transmit primitives
     - NewReno and RACK timeout cases
   * - Congestion-control callbacks and statistics
     - Networking
     - Existing delivery and accounting contracts
     - Recovery entry and diagnostic builds
   * - RACK, retransmit, and RTO timers
     - Networking
     - Existing timer ownership
     - Timeout and rearm cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe stages and consume injected failures
     - Native focused suite

The accounting risk is a loss counter change before the retransmit hint, a
double-counted retransmission, or a lost bit published after queue removal.
The RACK risk is a reversed time comparison or a scan that crosses its sorted
boundary. The recovery risk is a lost undo state, a skipped congestion update,
or an early recovery publication.

Rust treats the TCP socket as opaque. C field helpers keep lockdep and
PREEMPT_RT layout variants aligned with their C callers.

The helpers retain one field access, queue operation, statistics operation,
timer operation, callback, or transport operation. They do not own loss
transitions, RACK window selection, queue scans, NewReno selection, undo
initialization, or recovery publication. The seven production entries,
helpers, test controls, and KUnit suite remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_TCP_LOSS_RECOVERY_STATE=n``.

Generic socket option state
---------------------------

The package document is :doc:`native-wave6-socket-option-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Socket, protocol, device, and namespace layouts
     - Networking
     - Shared option state and callback storage
     - Focused, adjacent, and diagnostic matrices
   * - Sockptr copy operations
     - Networking
     - Existing kernel and user address contract
     - Argument, result, and failure cases
   * - Protocol callbacks and socket lock
     - Networking
     - Existing callback and lock ownership
     - Transport, release, and concurrency cases
   * - BPF filter operations
     - Networking
     - Existing filter ownership and serialization
     - Rejection and adjacent socket suites
   * - Device bind and route operations
     - Networking
     - Existing device and route lifetime contract
     - Bind-device and pacing cases
   * - Timestamp and PHC operations
     - Networking
     - Existing hardware timestamp boundary
     - Timestamping and diagnostic builds
   * - Peer credential and security operations
     - Networking
     - Existing credential and security ownership
     - Metadata and adjacent lifecycle suites
   * - Memory accounting and reservation primitives
     - Networking
     - Existing socket memory ownership
     - Buffer and reservation cases
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only suites
   * - Native test controls and KUnit suite
     - Networking
     - Observe stages and consume injected failures
     - Native focused suite

The ordering risk is an unlocked option entering the locked path or a locked
error missing its release. The compatibility risk is a signed conversion,
integer width, capability order, timeout bound, or result length that differs
from the C owner. The callback risk is a protocol operation that observes a
different shared layout.

Rust treats the socket as opaque. C field helpers keep lockdep and PREEMPT_RT
layout variants aligned with their C callers.

The 54 helpers retain one field access, scalar limit, copy, callback, device
operation, security operation, BPF operation, credential operation, or
accounting primitive. They do not choose an option policy, error, lock
sequence, or result. The two production entries, helpers, test controls, and
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_SOCKET_OPTION_STATE=n``.

Driver probe state
------------------

The package document is :doc:`native-wave6-driver-probe-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device, driver, and bus layouts
     - Driver core
     - Shared matched-device state
     - Focused, adjacent, and diagnostic matrices
   * - Supplier and device-link state
     - Driver core
     - Existing dependency lifetime contract
     - Admission and defer cases
   * - Runtime-PM supplier and parent operations
     - Power management
     - Existing reference and barrier ownership
     - Real device lifecycle and RT diagnostics
   * - Pinctrl and DMA callbacks
     - Driver core
     - Existing architecture and firmware boundaries
     - Pinctrl, DMA, cleanup, and failure cases
   * - Sysfs, group, and state-synced attributes
     - Driver core
     - Existing kobject publication contract
     - Sysfs rollback and device lifecycle cases
   * - Bus notifications and bound state
     - Driver core
     - Existing notification ordering
     - Driver, device, and bus lifecycle cases
   * - Test-remove and unbind cleanup
     - Driver core
     - Existing debug lifecycle and teardown primitives
     - Cleanup-mask and adjacent lifecycle cases
   * - Complete C fallback
     - Driver core
     - Disabled and C-only builds
     - Fallback and C-only adjacent suites
   * - Native test controls and KUnit suite
     - Driver core
     - Observe stages and consume injected failures
     - Native focused suite

The admission risk is an unregistered or busy device that enters probe. The
deferral risk is a lost dependency result or an incorrect best-effort error
conversion. The rollback risk is a sysfs, DMA, power-domain, or devres action
that remains active after a later failure.

Rust treats the device and driver as opaque. C field helpers keep all layout,
lockdep, and PREEMPT_RT variants aligned with their C callers.

The 26 helpers retain one layout access, callback, cleanup, runtime-PM, sysfs,
pinctrl, DMA, notification, or logging operation. They do not choose a
cleanup path, normalize a callback error, repeat a test-remove bind, or publish
the final result. The direct entry, helpers, test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_DRIVER_PROBE_STATE=n``.

Device-link state
-----------------

The package document is :doc:`native-wave6-device-link-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device, link, class, and synchronized-state layouts
     - Driver core
     - Shared link and device state
     - Focused, adjacent, and diagnostic matrices
   * - Device-link and PM mutexes
     - Driver core
     - Existing lock order and serialization
     - Lifecycle and PREEMPT_RT suites
   * - Link kref and runtime-PM refcount
     - Driver core
     - Final release and accounting contract
     - Duplicate, rollback, and concurrent cases
   * - Runtime-PM calls
     - Power management
     - Existing reference and resume ownership
     - Real link lifecycle and RT diagnostics
   * - Firmware supplier traversal
     - Driver core
     - Existing firmware graph and lock contract
     - Supplier admission and defer cases
   * - Device registration and release
     - Driver core
     - Existing device and consumer lifetime
     - Promotion, cleanup, and purge cases
   * - Sysfs, class, and link diagnostics
     - Driver core
     - Existing device-model publication
     - Managed lifetime and boot cases
   * - Synchronized-state queue and callback
     - Driver core
     - Device lock and callback ownership
     - Pause, resume, and publication cases
   * - Complete C fallback
     - Driver core
     - Disabled and C-only builds
     - Fallback and C-only adjacent suites
   * - Native test controls and KUnit suite
     - Driver core
     - Observe stages and exercise real transitions
     - Native focused suite

The admission risk is an uninitialized supplier or an accepted reverse
dependency. The reference risk is a runtime-PM or kref reference that remains
after failed admission. The transition risk is an active consumer that remains
attached during supplier removal. The callback risk is synchronized state
published before the last managed consumer becomes active.

Rust treats device and link objects as opaque. C field helpers preserve layout,
lockdep, and PREEMPT_RT variants. The 61 helpers perform one layout, list,
reference, lock, runtime-PM, registration, firmware, sysfs, logging, callback,
or publication operation. They do not select admission, promotion, state,
unbind, purge, or synchronized-state policy.

``device_link_add()``, ``device_link_del()``, and ``device_link_remove()``
retain their existing GPL-only exports. The other 11 production entries,
internal synchronized-state accessor, helpers, test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_DEVICE_LINK_STATE=n``.

Runtime PM state
----------------

The package document is :doc:`native-wave6-pm-runtime-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device-power and status layouts
     - Power management
     - Shared runtime state
     - Focused and adjacent matrices
   * - Runtime-PM spinlock and interrupt state
     - Power management
     - Existing lock and IRQ contract
     - IRQ-safe, barrier, and PREEMPT_RT cases
   * - Waitqueue and task wait operation
     - Scheduler
     - Existing concurrent transition wait
     - Four-worker and barrier cases
   * - Runtime callbacks and return normalization
     - Power management
     - Existing driver callback ABI
     - Success and failure recovery cases
   * - Workqueue and hrtimer delivery
     - Power management
     - Existing asynchronous request delivery
     - Scheduled and autosuspend cases
   * - Time accounting and trace delivery
     - Power management
     - Existing observability and accounting contract
     - Lifecycle and build matrix
   * - Wake IRQ checks
     - Power management
     - Existing hardware wake integration
     - Suspend and resume callback cases
   * - Supplier traversal and runtime references
     - Device links
     - Existing supplier lifetime contract
     - Status and lifecycle cases
   * - Parent nested lock and child count
     - Device core
     - Existing parent-child lock order
     - Parent rejection and reference cases
   * - Sysfs, registration, and diagnostics
     - Driver core
     - Existing device-model publication
     - No-callback and adjacent suites
   * - Complete C fallback
     - Power management
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Power management
     - Observe stages and concurrent progress
     - Native focused suite

The reference risk is a leaked usage or parent reference. The transition risk
is a wrong status publication, lost deferred resume, or incorrect callback
failure recovery. The barrier risk is an early exit that retains the temporary
reference or pending request.

Rust treats the device and runtime callback state as opaque. C helpers preserve
layout, lockdep, PREEMPT_RT, and sanitizer variants. The 91 helpers perform one
lock, field, wait, callback, timer, workqueue, supplier, parent, trace, wake
IRQ, sysfs, registration, accounting, or diagnostic operation. They do not
select runtime admission, transition order, retry, barrier result, or final
status.

Sixteen public entries retain their existing GPL-only exports.
``pm_runtime_block_if_disabled()`` and ``pm_runtime_unblock()`` remain
unexported. The three internal locked entries, helpers, test controls, and
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_PM_RUNTIME_STATE=n``.

Sysfs attribute state
---------------------

The package document is :doc:`native-wave6-sysfs-attribute-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Kobject, kernfs, attribute, and sequence layouts
     - Driver core and VFS
     - Shared sysfs and kernfs ABI
     - Focused and adjacent matrices
   * - Kernfs locks, RCU, and active references
     - VFS
     - Existing concurrent removal contract
     - Active-protection, self-removal, and four-worker cases
   * - Kobject and kernfs create, find, and remove primitives
     - Driver core and VFS
     - Existing namespace and lifetime rules
     - Create, group, duplicate, and removal cases
   * - Sysfs and kernfs operation tables
     - Driver core
     - Existing callback selection ABI
     - Regular, prealloc, binary, mmap, and empty cases
   * - Kobject ownership and namespace lookup
     - Driver core
     - Existing user and namespace identity mapping
     - Creation and group cases
   * - Sequence and preallocated buffers
     - VFS
     - Existing page and offset contract
     - Show, read, error, and offset cases
   * - Binary size and I/O callbacks
     - Driver core
     - Existing file-size and callback ABI
     - Binary I/O, bounds, and callback-error cases
   * - Sysfs diagnostics
     - Driver core
     - Existing warnings and duplicate reporting
     - Invalid, duplicate, missing, and callback-error cases
   * - Complete C fallback
     - Driver core
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Driver core
     - Observe stages, failures, and concurrency
     - Native focused suite

The admission risk is a null or unregistered object that reaches a kernfs
primitive. The callback risk is an unbounded count, wrong buffer, wrong offset,
or lost callback result. The lifetime risk is a leaked object or node after a
failed group, active-protection, or self-removal path. The rollback risk is a
partially visible attribute batch.

Rust treats kobjects, kernfs nodes, attributes, operation tables, sequence
state, and callback state as opaque. C helpers preserve the layout, lock
assertion, sanitizer, and PREEMPT_RT variants. The 39 helpers perform one
field, lock, reference, kernfs, callback, sequence, inode, mode, or diagnostic
operation. They do not select admission, operation tables, rollback order,
group lookup, mode result, active-protection behavior, or final return value.

Twelve production entries retain their existing GPL-only exports. The two
internal add entries, five callbacks, helpers, test controls, and KUnit suite
remain unexported. The complete C implementation is selected by
``CONFIG_RUST_SYSFS_ATTRIBUTE_STATE=n``.

DMA mapping and synchronization state
-------------------------------------

The package document is :doc:`native-wave6-dma-mapping-sync-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - DMA, device, page, and VMA layouts
     - DMA mapping
     - Shared mapping ABI
     - Focused and adjacent matrices
   * - ``dma_map_ops`` layout and callback pointers
     - DMA mapping
     - Existing operations-table ABI
     - Operations, missing-callback, and query cases
   * - Scatter-list and scatter-gather table layouts
     - DMA mapping
     - Existing entry-count and ownership ABI
     - Mapping, query, error, and concurrent cases
   * - Architecture direct mapping and cache primitives
     - Architecture
     - Existing platform cache and address mapping
     - Direct mapping, KASAN, KCSAN, and PREEMPT_RT cases
   * - IOMMU mapping and synchronization primitives
     - IOMMU
     - Existing IOVA, domain, and hardware mapping
     - Route selection and build matrix
   * - Kernel strict-memory-instrumentation publication
     - DMA mapping and KMSAN
     - Existing physical and scatter-gather annotation
     - Direct and operations mapping cases
   * - DMA tracepoints
     - Tracing
     - Existing observable mapping sequence
     - Every focused configuration
   * - DMA API debug callbacks
     - DMA mapping
     - Existing mapping lifetime diagnostics
     - Focused, adjacent, and build matrices
   * - Direction, mask, coherence, duplicate, and scatter-error diagnostics
     - DMA mapping
     - Existing caller contract warnings
     - Admission, error, and build cases
   * - Complete C fallback
     - DMA mapping
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - DMA mapping
     - Observe stages, failures, and concurrency
     - Native focused suite

The route risk is a direct, architecture-direct, IOMMU, or operations-table
selection that violates the existing priority. The admission risk is a bad
direction, missing mask, unsupported MMIO combination, or false coherence
guarantee. The ownership risk is a failed scatter-gather map that publishes a
wrong entry count.

Rust treats DMA mappings, devices, operations tables, scatter lists, pages, and
VMAs as opaque. C helpers preserve the layout, callback, sanitizer, tracing,
and PREEMPT_RT variants. The 82 helpers perform one field, admission primitive,
route primitive, callback, query, warning, KMSAN, trace, or debug operation.
They do not select route priority, normalize a result, publish an entry count,
or publish skip-synchronization policy.

Six production entries retain their existing GPL-only exports. Twelve retain
ordinary exports. The internal scatter-gather entry and synchronization-policy
entry, helpers, test controls, and KUnit suite remain unexported. The complete
C implementation is selected by ``CONFIG_RUST_DMA_MAPPING_SYNC_STATE=n``.

Deferred-probe state
--------------------

The package document is :doc:`native-wave6-deferred-probe-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Device-private deferred node and reason layout
     - Driver core
     - Shared device-private ABI
     - Membership, reason, and adjacent lifecycle cases
   * - Pending list, active list, and mutex
     - Driver core
     - Existing queue serialization contract
     - Add, remove, promotion, SMP4, and KCSAN cases
   * - Trigger counter and deferred-probe flags
     - Driver core
     - Existing concurrent trigger and block contract
     - Retrigger, block, reset, and build cases
   * - Timeout value and delayed-work object
     - Driver core and workqueue
     - Existing boot timeout and timer delivery
     - Timeout decision and PREEMPT_RT cases
   * - Work object and retry work function callback
     - Driver core and workqueue
     - Existing asynchronous retry delivery
     - Retry loop and four-worker cases
   * - Device reference and PM list movement
     - Driver core and power management
     - Existing active-device lifetime and ordering
     - Queue ownership, runtime-PM, and adjacent cases
   * - Bus retry and parent locking
     - Driver core
     - Existing deferred bus probe contract
     - Concurrent queue and device lifecycle cases
   * - Firmware-device-link completion
     - Driver core
     - Existing timeout and initcall phases
     - Timeout transition and adjacent cases
   * - Reason formatting, allocation, and debugfs iteration
     - Driver core and debugfs
     - Existing diagnostic ownership
     - Reason, bounds, and lock cases
   * - Boot timeout parameter
     - Driver core
     - Existing command-line ABI
     - Timeout decision and build cases
   * - Complete C fallback
     - Driver core
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Driver core
     - Observe stages, failures, and concurrency
     - Native focused suite

The membership risk is a duplicate queue node or a leaked reason. The
promotion risk is a pending device that remains stranded after a successful
driver bind. The retry risk is an early device-reference release or a mutex
held across bus probing.

The timeout risk is a schedule after expiry or a lost timeout transition. The
initialization risk is a retry before enable, an early initcall publication, or
an incomplete firmware-device-link transition.

Rust treats devices, device-private state, list nodes, work objects, and timer
state as opaque. C helpers preserve the layout, mutex, workqueue, timer,
reference, PM, bus, firmware-link, diagnostics, and debugfs variants. The 43
helpers perform one retained operation. They do not select membership,
duplication, promotion, retry, blocking, dependency, timeout, or initcall
order.

The dependency-check entry retains its GPL-only export. The other eleven
production entries, helpers, test controls, and KUnit suite remain unexported.
The complete C implementation is selected by
``CONFIG_RUST_DEFERRED_PROBE_STATE=n``.

Memblock reservation state
--------------------------

The package document is :doc:`native-wave6-memblock-reservation-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Memblock type and region layouts
     - Memory management
     - Shared early-boot and architecture ABI
     - Synthetic type, fallback, and boot builds
   * - Memory and reserved region arrays
     - Memory management
     - Existing static, expanded, and slab-backed storage
     - Reservation, removal, and architecture matrix
   * - Range add, remove, isolate, split, merge, and growth
     - Memory management
     - Existing overlap, capacity, and allocation contract
     - Nonempty, interior-split, and failure cases
   * - Architecture-kept and memory-hotplug lifetimes
     - Architecture and memory management
     - Existing ``__init_memblock`` section and post-boot contract
     - Section audit and focused CPU matrix
   * - Physical and virtual address conversion
     - Architecture
     - Existing direct-map conversion boundary
     - Free dispatch and production boot
   * - Buddy reserved-page release
     - Page allocator
     - Existing page conversion, poisoning, and free primitive
     - Post-boot policy and boot matrix
   * - Kmemleak partial physical removal
     - Kmemleak
     - Existing allocation-tracking integration
     - Free path and fallback build
   * - Memblock diagnostics
     - Memory management
     - Existing early-boot debug format and caller address
     - Section, caller, and W=1 cases
   * - Complete C fallback
     - Memory management
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Memory management
     - Observe failures, stages, policies, and concurrency
     - Native focused suite

Rust treats memblock types, region arrays, physical addresses, and boot
allocations as opaque. Eleven C helpers preserve one range, conversion, print,
allocation, or test-visible primitive each. They do not select reservation
admission, suppress an error, choose a post-boot action, or select a reserved
flag.

The five production entries are unexported. The helpers, test controls, and
KUnit suite are also unexported. The complete C implementation is selected by
``CONFIG_RUST_MEMBLOCK_RESERVATION_STATE=n``.

The error risk is a lost range-add failure. The lifetime risk is a post-boot
removal or buddy release that runs before the slab allocator owns the range.
The section risk is an entry left in normal text while it references the
discarded memblock state. Focused tests therefore use ``MEMORY_HOTPLUG`` or
``ARCH_KEEP_MEMBLOCK`` to retain the range primitives.

The eight-build W=1 matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 84 focused cases with four expected SMP1 concurrency skips.
Two additional KCSAN stability rounds passed 42 cases with two expected skips.
The seven test configurations passed 424 adjacent memory cases. Production
SMP1 and SMP4 reached the expected missing-root-filesystem panic. The five
Rust entries use ``.init.text`` in Production, and modpost rejects imports of
all five entries.

Page-owner state
----------------

The package document is :doc:`native-wave6-page-owner-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Page-owner and page-extension layouts
     - Memory management
     - Shared per-page debug layout
     - Real page allocations and fallback builds
   * - Page-extension lookup and RCU lifetime
     - Memory management
     - Existing hotplug and extension storage contract
     - Allocation, free, split, and migration cases
   * - Page-extension iteration
     - Memory management
     - Existing RCU-safe range traversal
     - High-order split and migration copy
   * - Stack capture and recursion flag
     - Architecture and scheduler
     - Existing stack walk and current-task state
     - Publication and stack-balance cases
   * - Stack-depot and stack-list storage
     - Memory management
     - Existing handle, lock, and reference-count storage
     - Stack balance and concurrent state tests
   * - Page and folio conversion
     - Memory management
     - Existing folio layout and head-page contract
     - Migration reason and owner-copy cases
   * - Early page-owner lifecycle
     - Memory management
     - Existing boot parameter and page-extension callbacks
     - ``page_owner=on`` focused and Production boots
   * - Debugfs and read-only diagnostics
     - Memory management
     - Existing user copy, stack printing, and read-only traversal
     - W=1 build and Production boot
   * - Complete C fallback
     - Memory management
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Memory management
     - Observe failures, stages, counts, and concurrency
     - Native focused suite

Rust treats page-owner records, page extensions, stack records, and folios as
opaque outside the retained layout header. Fifteen C helpers preserve one
current-task, stack, iteration, reference-count, or address primitive each.
They do not select allocation, free, split, migration, or handle-transfer
policy.

The five production entries are unexported. Helpers, test controls, and the
KUnit suite are also unexported. The complete C implementation is selected by
``CONFIG_RUST_PAGE_OWNER_STATE=n``.

The ownership risk is a missing allocated bit or a wrong base-page count. The
migration risk is an unbalanced source and destination handle exchange. The
split risk is a stale order on a tail page extension. Focused tests use real
page extensions and actual allocation-free cycles.

The eight-build W=1 matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 72 focused cases with eight expected SMP1 concurrency skips.
Two additional KCSAN stability rounds passed 36 cases with four expected skips
and no new diagnostic. The seven test configurations passed 335 adjacent
page-allocator, pageblock, and folio-migration cases with seven expected SMP1
concurrency skips. Production SMP1 and SMP4 reached the expected
missing-root-filesystem panic. Native C retains no selected production entry,
and modpost rejects imports of all five entries.

Zswap pool state
----------------

The package document is :doc:`native-wave6-zswap-pool-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Zswap pool and crypto-context layouts
     - Memory management
     - Shared pool, reference, list, work, and compressor storage
     - Creation, failure, release, and fallback cases
   * - Crypto compressor and zsmalloc pool lifecycle
     - Crypto and memory management
     - Existing algorithm and compressed-pool allocators
     - Creation, rollback, and focused suites
   * - Per-CPU context allocation
     - Memory management
     - Existing per-CPU allocator and CPU lifecycle
     - CPU-hotplug rollback and SMP boots
   * - CPU-hotplug instance registration
     - CPU hotplug
     - Existing callback instance and teardown contract
     - Construction failure and destruction cases
   * - Per-CPU reference primitives
     - Memory management
     - Existing elimination and callback contract
     - Reference hold, empty, and release cases
   * - RCU list traversal and removal
     - RCU and memory management
     - Existing publication and grace-period contract
     - Current lookup, compressor lookup, and release cases
   * - Pools spinlock and lock assertion
     - Memory management
     - Existing pool-list serialization
     - Locked lookup, empty transition, and adjacent cases
   * - Workqueue storage and scheduling
     - Workqueue
     - Existing delayed-work publication contract
     - Delayed release and held-reference cases
   * - Global zswap pool state and tunables
     - Memory management
     - Existing compressor parameter and lifetime state
     - Boot, production, and fallback builds
   * - Diagnostics and lifetime static branch
     - Memory management
     - Existing created and destroyed diagnostics
     - Focused diagnostics and production boot
   * - Complete C fallback
     - Memory management
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Memory management
     - Observe failures, stages, and concurrency
     - Native focused suite

Rust treats pools, references, list nodes, work objects, crypto contexts, and
zsmalloc pools as opaque outside the retained layout header. Thirty C helpers
preserve one allocation, reference, list, lock, workqueue, conversion,
diagnostic, or lifetime operation each. They do not select construction
admission, rollback, lookup, reference ownership, list removal, release order,
or destruction order.

The ten production entries are unexported. Helpers, test controls, and the
KUnit suite are also unexported. The complete C implementation is selected by
``CONFIG_RUST_ZSWAP_POOL_STATE=n``.

The construction risk is an incomplete rollback that leaves CPU-hotplug,
per-CPU, zsmalloc, or reference state active. The lookup risk is a reference
acquired after death or a null current-pool dereference. The release risk is
an early destroy before RCU readers leave or a skipped cleanup after a
nonzero-reference warning.

The eight-build W=1 matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 52 focused cases with four expected SMP1 concurrency skips.
Two additional KCSAN stability rounds passed 26 cases with two expected skips
and no new diagnostic. The seven test configurations passed 335 adjacent
page-allocator, pageblock, and folio-migration cases with seven expected SMP1
concurrency skips. Production SMP1 and SMP4 reached the expected
missing-root-filesystem panic and reported the lzo pool. Native C retains the
30 helpers and no selected production entry, and modpost rejects imports of
all ten entries.

Userfaultfd context state
-------------------------

The package document is :doc:`native-wave6-userfaultfd-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Userfaultfd context layout
     - Memory management
     - Shared waitqueue, reference, feature, mm, and lock storage
     - Creation, API, reference, and release cases
   * - Anonymous inode and fd-table publication
     - VFS
     - Existing file and descriptor ownership contract
     - Creation and rollback cases
   * - Context slab cache
     - Memory management
     - Existing constructor and final-free contract
     - Creation and reference tests
   * - Waitqueues, refcounts, rwsem, and atomics
     - Kernel and memory management
     - Existing lock, wake, and final-reference primitives
     - Release, poll, and concurrent reference cases
   * - User copies and API ABI layout
     - Memory management
     - Existing userspace boundary
     - API negotiation and error cases
   * - Architecture feature and capability checks
     - Memory management and security
     - Existing page-table and capability contract
     - API negotiation and fallback builds
   * - VMA registration and unregistration
     - Memory management
     - Existing VMA ownership and page-table state
     - Release and adjacent page-fault suites
   * - Fault delivery and page-table operations
     - Memory management and architecture
     - Existing reverse-map, PTE, and wait contracts
     - Adjacent anonymous and write-protect fault suites
   * - UFFDIO operation bodies
     - Memory management
     - Existing copy, zeropage, move, poison, and protection operators
     - Ioctl dispatch and adjacent suites
   * - Runtime feature draining and set-mode body
     - Memory management
     - Existing mmap-lock and per-VMA drain contract
     - API and adjacent write-protect tests
   * - Release VMA cleanup and wake fanout
     - Memory management and scheduler
     - Existing waitqueue and process-exit contract
     - Release and held-reference cases
   * - Complete C fallback
     - Memory management
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Memory management
     - Observe failures, stages, and concurrency
     - Native focused suite

Rust treats the context, file, mm, waitqueues, and operation arguments as
opaque outside the retained layout headers. Forty-five C helpers preserve one
allocation, reference, file-table, user-copy, feature, poll, wake, ABI-decode,
or operation-body operation each. They do not select construction admission,
rollback, reference ownership, API acceptance, release order, or ioctl
operation.

The eleven production entries are unexported. Helpers, test controls, and the
KUnit suite are also unexported. The complete C implementation is selected by
``CONFIG_RUST_USERFAULTFD_STATE=n``.

The construction risk is an fd or context that outlives an mm reference that
was not retained. The lifetime risk is a final context free while a fault or
event still uses it. The negotiation risk is a partial one-time feature word.
The dispatch risk is acceptance of the wrong ioctl direction, type, or size.

The eight-build W=1 matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 44 focused cases with four expected SMP1 concurrency skips.
KCSAN passed two additional stability rounds with 22 more cases and two
expected skips.
The seven test configurations run the anonymous-page-fault,
write-protect-fault, and process-VM-access adjacent suites at SMP1 and SMP4.
These 14 boots passed 284 cases with no failures.
Production SMP1 and SMP4 reach the expected missing-root-filesystem panic.
Native C retains the helpers and no selected production entry, and modpost
rejects imports of all eleven entries.

io_uring request state
----------------------

The package document is :doc:`native-wave6-io-uring-request-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``io_kiocb`` and atomic-count layout
     - io_uring and kernel
     - Shared submission, io-wq, timeout, and completion storage
     - Reference transitions, fallback builds, and Production boot
   * - ``REQ_F_REFCOUNT`` flag
     - io_uring
     - Selects optional counted lifetime
     - Marked, unmarked, and one-shot initialization cases
   * - Data-race flag observation
     - Kernel concurrency
     - io-wq and the submitter can observe the flag concurrently
     - Four-worker release and KCSAN runs
   * - Zero or overflow observation
     - Atomic and memory-management primitives
     - Existing page-reference wrap-detection policy
     - Acquisition, release, and concurrent transition cases
   * - Warning sites
     - io_uring
     - Preserves missing-count and overflow diagnostics
     - Diagnostic builds and code review
   * - Flag and count initialization
     - io_uring primitives
     - Existing one-shot flag and atomic-store contract
     - Initialization and repeated-initialization cases
   * - Atomic conditional increment
     - Architecture atomics
     - Existing nonzero acquire primitive
     - Zero and nonzero acquisition cases
   * - Atomic increment, decrement, and decrement-test
     - Architecture atomics
     - Existing count transitions and final-report primitive
     - Intermediate, final, and concurrent transition cases
   * - io-wq, task-work, linked-request, and completion policy
     - io_uring
     - Existing execution and deferred completion ownership
     - Adjacent task-work and eventpoll suites
   * - Complete C fallback
     - io_uring
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - io_uring
     - Observe every selected entry and concurrency
     - Native focused suite

Rust treats the request, atomic count, flags, and execution state as opaque
outside the retained header. Eleven C helpers preserve one flag, overflow,
warning, initialization, or atomic operation each. They do not select
admission, counted lifetime, warning order, finality, or execution policy.

The seven production entries are unexported. Helpers, test controls, and the
KUnit suite are also unexported. The complete inline C implementation is
selected by ``CONFIG_RUST_IO_URING_REQUEST_STATE=n``.

The admission risk is an increment from zero or an unmarked request. The
overflow risk is a missed zero or near-overflow observation. The
initialization risk is a reset of a live count or a missing counted-lifetime
flag. The release risk is an intermediate reference reported as final. The
concurrency risk is lost finality under simultaneous io-wq and submitter
releases. The exit condition is one native definition for every selected
entry, a complete fallback, balanced references, and a clean validation
matrix.

The eight-build ``W=1`` matrix passed. Native, KASAN native, KCSAN, and
PREEMPT_RT passed 44 focused cases with four expected SMP1 concurrency skips.
Two additional KCSAN stability rounds passed 22 cases with two expected skips.
The seven test configurations passed 290 adjacent refcount, task-work, and
eventpoll cases. Production SMP1 and SMP4 reached the expected
missing-root-filesystem panic. Native C retains the 11 helpers and no selected
production entry, and modpost rejects imports of all seven entries.

Netlink message state
---------------------

The package document is :doc:`native-wave6-netlink-message-state`.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``sk_buff``, ``nlmsghdr``, and ``nlmsgerr`` layouts
     - Networking and UAPI
     - Shared on-wire and socket-buffer message format
     - Header, ACK payload, and fallback cases
   * - Netlink socket and callback context
     - Networking
     - Existing socket ownership and input callback ABI
     - Real-socket ACK, notify, and receive cases
   * - Socket-buffer allocation and tailroom
     - Networking memory primitives
     - Existing allocation and linear-data contract
     - Construction and ACK failure rollback
   * - Tail, put, pull, length, and free operations
     - Networking memory primitives
     - Existing linear-data movement and final release
     - Aligned messages and concurrent construction
   * - Socket-buffer user reference
     - Refcount
     - Existing notification fan-out ownership
     - Multicast/report sequencing and adjacent suites
   * - Capped-ACK flag
     - Netlink socket
     - Existing per-socket ACK ABI selection
     - Capped and uncapped ACK cases
   * - Extended-ACK length and fill
     - Netlink policy and UAPI
     - Existing attribute and policy encoding
     - Extended ACK, warning, and adjacent socket cases
   * - Unicast and multicast transmission
     - Networking
     - Existing destination lookup and queueing
     - ACK, notify, held-reference, and error cases
   * - Socket error publication
     - Networking
     - Existing ``sk_err`` and error-report callback
     - ACK allocation failure and KCSAN runs
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native test controls and KUnit suite
     - Networking
     - Observe failures, stages, and concurrency
     - Native focused suite

Rust treats socket buffers, netlink sockets, message headers, extended-ACK
records, and callbacks as opaque outside the retained headers. Eighteen C
helpers preserve one allocation, movement, context, flag, encoding,
transmission, or error operation each. They do not select message admission,
ACK layout, rollback, receive validation, request removal, or notification
ordering.

The four production entries retain ordinary exports. Helpers, test controls,
and the KUnit suite remain unexported. The complete C implementation is
selected by ``CONFIG_RUST_NETLINK_MESSAGE_STATE=n``.

The construction risk is an incorrect aligned length or tailroom decision.
The ACK risk is an incomplete capped or uncapped message and failed rollback.
The receive risk is callback admission for an invalid message or removal of
the wrong length. The notification risk is an unbalanced socket-buffer
reference or overwritten delivery error. The exit condition is one native
definition for every selected entry, a complete fallback, balanced message
ownership, and a clean validation matrix.

Generic XDP action state
------------------------

The package document is :doc:`native-wave6-xdp-action-state`.

.. list-table::
   :widths: 31 18 29 22
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``bpf_net_context`` layout and current-task publication
     - BPF and networking
     - Existing per-task BPF context contract
     - Public entry and nested-context checks
   * - skb headroom and copy preparation
     - Networking memory
     - Existing socket-buffer storage and copy-on-write primitive
     - Action table and adjacent SKB suites
   * - XDP program execution
     - BPF
     - Existing dispatcher and program-lifetime contract
     - Native, diagnostic, and Production builds
   * - Generic redirect dispatch
     - Networking
     - Existing redirect-map queue ownership
     - Redirect success and failure table cases
   * - ``sk_buff`` and transmit-queue layouts
     - Networking
     - Shared frame and device queue state
     - Focused direct-entry and adjacent suites
   * - Hard TX lock and driver transmit callback
     - Networking drivers
     - Existing device lock and hardware completion contract
     - TX-ready and completion code review
   * - XDP warning, exception trace, and dev TX drop statistic
     - Networking diagnostics
     - Existing tracepoint and device statistic ABI
     - Invalid, aborted, and diagnostic builds
   * - skb release and reason encoding
     - Networking memory
     - Existing final free primitive
     - Focused reference-balance and KASAN runs
   * - Redirect-map queues and deferred flush
     - Networking
     - Separate ``xdp_do_redirect*()`` and ``xdp_do_flush()`` state
     - Audited for a later redirect-queue package
   * - Complete C fallback
     - Networking
     - Disabled and C-only builds
     - Fallback and C-only builds
   * - Native action-plan, ownership, and concurrency controls
     - Networking
     - Observe every verdict and one final release
     - Native focused suite

Rust treats the skb, XDP buffer, BPF program, network device, transmit queue,
and BPF context as opaque outside the retained headers. Sixteen helpers
preserve one context, preparation, execution, redirect, queue, lock,
transmit, completion, diagnostic, statistic, or free operation each. They do
not select a verdict or final skb ownership.

``do_xdp_generic()`` retains its GPL export. ``generic_xdp_tx()`` remains
unexported. Helpers, test controls, and the KUnit suite remain unexported. The
complete C implementation is selected by ``CONFIG_RUST_XDP_ACTION_STATE=n``.

The verdict risk is a passed frame released or a dropped frame retained. The
context risk is a return path that leaves BPF state set. The transmit risk is
a driver-owned frame released or an unconsumed frame retained. The diagnostic
risk is a missing or reordered warning and exception trace. The exit condition
is one native definition for both selected entries, a complete fallback,
balanced ownership, and a clean validation matrix.

Tracepoint probe state
----------------------

The package document is :doc:`native-wave6-tracepoint-state`.

.. list-table::
   :widths: 31 18 29 22
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - ``struct tracepoint``, ``tracepoint_func``, and ``tracepoint_ext``
     - Tracing
     - Shared callback, extension, static-call, and static-key layout
     - Focused, adjacent, and external-module ABI builds
   * - ``tracepoints_mutex``
     - Tracing
     - Existing global serialization contract
     - Four-worker and adjacent suites
   * - Probe allocation and deferred free
     - Memory management
     - Existing slab and RCU or SRCU primitive
     - Allocation-failure and KASAN cases
   * - Extension registration callbacks
     - Tracing subsystems
     - Existing subsystem callback ABI
     - Extension lifecycle and rollback cases
   * - Permanent no-op probe
     - Tracing
     - Existing removal degradation primitive
     - Removal allocation failure and re-registration
   * - Static-key and static-call operations
     - Core jump labels
     - Existing code-patching boundary
     - Real static-call execution and SMP runs
   * - RCU and SRCU transition snapshots
     - RCU
     - Existing grace-period implementation
     - Zero-to-one, many-to-one, and one-to-zero cases
   * - Built-in tracepoint pointer section
     - Linker and tracing
     - Existing linker-generated section contract
     - Built-in iteration case
   * - Module tracepoints and module notifier
     - Modules and tracing
     - Separate module list and callback boundary
     - Audited as a later module-tracepoint package
   * - Complete C fallback
     - Tracing
     - Disabled and C-only builds
     - Fallback and C-only symbol audit
   * - Failure controls and KUnit suite
     - Tracing
     - Observe allocation and transition failures
     - Native focused suite

Rust treats tracepoint records, callback arrays, extension records, static
keys, static calls, mutexes, and RCU snapshots as opaque outside the retained
headers. Twenty-two helpers preserve one lock, callback, allocation,
publication, synchronization, warning, or section operation each. They do not
select priority order, duplicate admission, replacement layout, rollback, or
transition synchronization.

All five selected entries retain GPL exports. Helpers, test controls, and the
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_TRACEPOINT_STATE=n``.

The ordering risk is a wrong callback position or accepted duplicate. The
publication risk is a static call or RCU pointer that exposes an incomplete
array. The transition risk is stale data after a many-to-one or one-zero-one
sequence. The cleanup risk is an unbalanced extension callback or an array
released before its grace period. The exit condition is one native definition
for every selected entry, a complete fallback, exact publication order,
balanced callback lifetime, and a clean validation matrix.

Performance-event execution state
---------------------------------

The package document is :doc:`native-wave6-perf-event-state`.

.. list-table::
   :widths: 31 18 29 22
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Event, context, and PMU layouts
     - Performance events
     - Shared state, timing, PMU, and callback layout
     - Focused, adjacent, and ABI builds
   * - Context, CPU, and child locks
     - Performance events
     - Existing event control and child serialization contract
     - Four-worker, error recovery, and RT lockdep runs
   * - Cross-CPU event-function calls
     - Performance events
     - Existing CPU and task context dispatch primitive
     - Enable, disable, failure, and SMP4 cases
   * - Time accounting and context time freeze
     - Performance events
     - Existing scheduler time source and interval primitive
     - Pause, read, and state crossing checks
   * - Active, sibling, and child list traversal
     - Performance events
     - Existing protected list representation
     - Group rollback and child aggregation cases
   * - cgroup enable and disable hooks
     - Performance events and cgroups
     - Existing cgroup event state callback ABI
     - Enable, disable, and pending disable cases
   * - PMU add, delete, transaction, throttle, and stop callbacks
     - PMU drivers
     - Existing hardware programming and transaction contract
     - Failure injection, rollback, and external ABI checks
   * - Active, frequency, exclusive, and event-limit counters
     - Performance events
     - Existing per-CPU and per-event accounting fields
     - Group, refresh, pause, and concurrency cases
   * - Address-filter lock, generation, and PMU sync callback
     - Performance events and PMU drivers
     - Existing filter list and hardware synchronization contract
     - Generation, inherited-filter, and ABI checks
   * - Retained local and atomic disable entries
     - Performance events
     - Existing caller and interrupt-context entry contract
     - Adjacent hardware-breakpoint and diagnostic runs
   * - Complete C fallback
     - Performance events
     - Disabled and C-only builds
     - Fallback and C-only symbol audit
   * - Native transition, failure, and concurrency controls
     - Performance events
     - Observe every transition and injected failure
     - Native focused suite

Rust treats event, context, PMU, timing, and filter records as opaque outside
the retained headers. Seventy-five helpers preserve one lock, callback,
dispatch, traversal, counter, time, warning, or filter operation each. They do
not select an enable or disable transition, group rollback, refresh admission,
pause result, read aggregate, or filter generation decision.

All six selected entries retain GPL exports. Helpers, test controls, and the
KUnit suite remain unexported. The complete C implementation is selected by
``CONFIG_RUST_PERF_EVENT_STATE=n``.

The publication risk is ACTIVE with a stale ``oncpu``. The grouping risk is an
unbalanced PMU add or an incomplete rollback. The control risk is an incorrect
refresh, pause, count aggregate, or filter sync. The exit condition is one
native definition for every selected entry, a complete fallback, exact state
and rollback order, balanced publication, and a clean validation matrix.

Pending boundaries
------------------

The Stage G gate passed and is recorded in :doc:`native-wave6-stage-g`.
The Stage H gate passed and is recorded in :doc:`native-wave6-stage-h`.
The Stage I gate passed and is recorded in :doc:`native-wave6-stage-i`.
The Stage J gate passed and is recorded in :doc:`native-wave6-stage-j`.
The Stage K gate passed and is recorded in :doc:`native-wave6-stage-k`.
The Stage L gate passed and is recorded in :doc:`native-wave6-stage-l`.
The Stage M gate passed and is recorded in :doc:`native-wave6-stage-m`.
The Stage N gate passed and is recorded in :doc:`native-wave6-stage-n`.
The Stage O gate passed and is recorded in :doc:`native-wave6-stage-o`.
The six Stage L packages are recorded in
:doc:`native-wave6-bio-vector-state`, :doc:`native-wave6-bio-split-state`,
:doc:`native-wave6-bio-integrity-state`,
:doc:`native-wave6-request-merge-state`,
:doc:`native-wave6-blk-mq-tag-state`, and
:doc:`native-wave6-writeback-io-state`.
Stage P follows the package order in
:doc:`native-wave6-roadmap`. ``driver-probe-state``, ``device-link-state``,
``pm-runtime-state``, and ``sysfs-attribute-state`` have the ownership claims
recorded above. ``dma-mapping-sync-state`` also has its ownership claim
recorded above. ``deferred-probe-state`` has its ownership claim recorded
above. Stage P now has ownership claims for all six packages.

The Stage P gate passed and is recorded in :doc:`native-wave6-stage-p`.
The integrated image selected the six Stage P suites at SMP1 and SMP4.
All 158 selected cases passed.
The package matrices retained the fallback, C-only, KASAN, KCSAN,
PREEMPT_RT, symbol, ABI, and Production evidence recorded above.

The first optional package, ``memblock-reservation-state``, has its ownership
claim recorded above. The second optional package, ``page-owner-state``, also
has its ownership claim recorded above. The third optional package,
``zswap-pool-state``, also has its ownership claim and validation evidence
recorded above. The fourth optional package, ``userfaultfd-state``, also has
its ownership claim and validation evidence recorded above. The fifth
optional package, ``io-uring-request-state``, moves the counted request
reference state to Rust. It owns conditional acquisition, intermediate and
final release, overflow admission, warning ordering, and one-shot optional
refcount initialization for ``io_kiocb``. The io_uring and block request APIs
use distinct names so one bindgen translation unit can include both
subsystems. C retains the request and atomic layouts, flag and warning
primitives, io-wq, task-work, linked-request, and completion policy. Eleven
helpers expose one retained primitive each. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT, symbol, ABI, and Production evidence is recorded after the
package matrix. The fifth optional package is complete.

The sixth optional package, ``netlink-message-state``, moves message
construction, acknowledgment, request-stream validation, and notification
selection to Rust. It owns size and alignment decisions, capped and uncapped
ACK layout, partial-ACK rollback, callback result handling, message removal,
multicast and report ordering, and delivery error normalization. C retains
message, socket, callback, and extended-ACK layouts, socket-buffer and
transmission primitives, policy encoding, and the complete fallback. Eighteen
helpers expose one retained primitive each. Native, fallback, C-only, KASAN,
KCSAN, PREEMPT_RT, symbol, ABI, and Production evidence is recorded after the
package matrix. The sixth optional package is complete. The next optional
package was ``xdp-action-state``.

The seventh optional package, ``xdp-action-state``, moves generic XDP action
selection and direct transmit ownership to Rust. It owns PASS, DROP, TX,
REDIRECT, ABORTED, and invalid verdict selection, warning and exception order,
BPF network context lifetime, redirect failure handling, transmit completion
selection, and final skb release. C retains skb preparation, BPF execution,
redirect queues, transmit locks, driver callbacks, diagnostics, statistics,
and the complete fallback. Sixteen helpers expose one retained primitive each.
Native, fallback, C-only, KASAN, KCSAN, PREEMPT_RT, symbol, ABI, and Production
evidence passed. The focused matrix passed 54 cases with six expected SMP1
concurrency skips. Seven test configurations passed 630 adjacent network RX,
network TX, skb fragment, and skb lifecycle cases. The seventh optional
package is complete. The next optional package is ``tracepoint-state``.

The eighth optional package, ``tracepoint-state``, moves tracepoint probe
registration, priority ordering, unregistration, and built-in iteration to
Rust. It owns duplicate detection, probe-array replacement, allocation
rollback, permanent stub degradation, static-key and static-call publication
order, RCU and SRCU transition state, extension rollback, and built-in section
traversal. C retains tracepoint and probe layouts, the global mutex,
allocation and deferred-release primitives, static-key and static-call
operations, extension callbacks, linker-section access, and the complete
fallback. Twenty-two helpers expose one retained primitive each. Native,
fallback, C-only, KASAN, KCSAN, PREEMPT_RT, symbol, ABI, and Production
evidence passed. The focused matrix passed 102 cases with six expected SMP1
concurrency skips. Seven test configurations passed 98 adjacent kprobes cases.
The eighth optional package is complete. The next optional package is
``rust-migration-gate-tool``.

The ninth optional package, ``perf-event-state``, moves performance-event
enable, disable, refresh, pause, value read, and address-filter synchronization
to Rust. It also owns the shared event and group schedule transitions, local
and cross-CPU selection, PMU transaction rollback, pending disable, ERROR
recovery, child aggregation, and filter generation publication. C retains
event, context, and PMU layouts, locking primitives, cross-CPU calls,
timekeeping, cgroup hooks, traversal, PMU callbacks, and the complete fallback.
Seventy-five helpers expose one retained primitive each. Native, fallback,
C-only, KASAN, KCSAN, PREEMPT_RT, symbol, ABI, and Production evidence passed.
The focused matrix passed 102 cases with six expected SMP1 concurrency skips.
Seven test configurations passed 63 adjacent ``hw_breakpoint`` cases and
recorded 63 expected SMP1 constraint skips across 14 boots. The ninth optional
package is complete. The next optional package was
``rust-migration-gate-tool``.

Native Rust migration gate tool
-------------------------------

The package document is
:doc:`native-wave6-rust-migration-gate-tool`.

This package is a host tool. It retains no C kernel boundary. Its retained
boundaries connect migration declarations to repository history, host tools,
build evidence, and package records.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Roadmap, package, coverage, stage-gate, and boundary documents
     - Rust maintainers
     - Human-authored source and status declarations
     - Parser tests and the whole-wave report
   * - MAINTAINERS and Git history
     - Rust maintainers and subsystem owners
     - Ownership and commit provenance
     - Maintainer, commit, and Kconfig tests
   * - Host Git, nm, objdump, and build directories
     - Build owner
     - Source, configuration, ELF, disassembly, and export evidence
     - Strict positive and negative record tests
   * - JSON package records
     - Package owner
     - Declare expected entries, helpers, tests, objects, and export classes
     - Schema and ownership-bypass tests

The risk is a parser that accepts incomplete evidence, a record that narrows a
symbol, helper, or test claim, or a build directory assigned to the wrong
configuration class. The exit condition is a clean parser and bypass test
matrix, a passing whole-wave report, strict positive evidence for
``perf-event-state``, and no unverified declaration in a passing report.

The tenth optional package is complete.

Review rules
------------

Review the inventory before a package changes a shared layout, lock order,
callback ABI, statistic index, or export class. Review it again at each stage
gate.

An inventory row must not be deleted to make a package pass. Replace the
boundary with a complete native primitive or record why the boundary remains.
