.. SPDX-License-Identifier: GPL-2.0

Native Rust port roadmap
========================

Purpose
-------

This page defines the native Rust migration waves from core object lifecycles
toward memory management, block I/O, and networking. Wave 1 uses this sequence:

credentials -> namespaces -> files -> file descriptors -> dentries -> inodes
-> superblocks -> mounts -> path lookup -> open -> VFS I/O -> sockets ->
socket buffers.

The wave moves production ownership of validation, reference transitions,
rollback, dispatch order, and lifecycle decisions into Rust. It does not
remove the C layouts, callbacks, allocator primitives, locks, RCU primitives,
user-copy helpers, or architecture code that make those decisions possible.

Status values
-------------

``pending``
  The unit has not started.

``in-progress``
  Implementation or validation is active.

``complete``
  The unit meets its ownership, fallback, test, ABI, documentation, and static
  analysis requirements.

``boundary-retained``
  The unit cannot provide a safe native Rust ownership boundary. The evidence,
  risk, and reopening conditions are recorded.

``blocked``
  The unit needs new authority or an external state change.

Wave 1 work packages
--------------------

================  ==========================  =============  =====================================================
Order             Unit                        Status         Primary ownership
================  ==========================  =============  =====================================================
1                 ``direct-entry-audit``      complete       Helper and adapter classification.
2                 ``cred-lifecycle``          complete       Credential creation, commit, abort, and release.
3                 ``nsproxy-lifecycle``       complete       Namespace proxy copy, switch, and teardown.
4                 ``file-lifecycle``          complete       File creation, close, delayed close, and release.
5                 ``fdtable-lifecycle``       complete       FD allocation, growth, lookup, and RCU release.
6                 ``dentry-lifecycle``        complete       Dentry reference, retention, and release.
7                 ``inode-lifecycle``         complete       Inode allocation, reference, LRU, and destruction.
8                 ``superblock-lifecycle``    complete       Superblock allocation, activation, and teardown.
9                 ``vfsmount-lifecycle``      complete       Mount clone, reference, detach, and release.
10                ``path-lookup``             complete       Name resolution control flow and rollback.
11                ``open-entry``              complete       Open dispatch, completion, and cleanup.
12                ``vfs-io``                  complete       Read, write, seek, and operation dispatch.
13                ``socket-lifecycle``        complete       Socket allocation, reference, close, and release.
14                ``skb-lifecycle``           complete       SKB allocation, clone, recycle, and destruction.
================  ==========================  =============  =====================================================

Wave 2 work packages
--------------------

Wave 2 moves from the generic page and folio release boundary through page
allocation, page cache, faults, fragmentation and pools, block I/O, network
device and NAPI flow, receive and transmit paths, route and neighbour state,
and finally UDP and TCP connection state.

================  ==========================  =============  =====================================================
Order             Unit                        Status         Primary ownership
================  ==========================  =============  =====================================================
1                 ``page-folio-release``      complete       Final page and folio reference release.
2                 ``page-alloc-free``         complete       Page allocation and free policy.
3                 ``filemap-page-cache``      complete       Page-cache insertion, lookup, and removal.
4                 ``page-fault-core``         complete       Fault validation, retry, and completion.
5                 ``page-frag-lifecycle``     complete       Page-fragment allocation and recycling.
6                 ``page-pool-lifecycle``     complete       Page-pool entry and drain lifecycle.
7                 ``bio-block-lifecycle``     complete       BIO allocation, chaining, submission, and end I/O.
8                 ``netdev-lifecycle``        complete       Network-device registration and teardown.
9                 ``napi-lifecycle``          complete       NAPI registration, scheduling, and completion.
10                ``network-rx-dispatch``     complete       Receive validation and protocol dispatch.
11                ``network-tx-qdisc``        complete       Transmit queue selection and queue discipline flow.
12                ``route-neigh-lifecycle``   complete       Route and neighbour lookup and release.
13                ``udp-core``                complete       UDP socket and datagram flow state.
14                ``tcp-connection-core``     complete       TCP connection and request state.
================  ==========================  =============  =====================================================

Wave 3 work packages
--------------------

Wave 3 starts at the slab allocator core and then expands through virtual
memory, scheduler balancing, timer and writeback state, and the TCP receive
state machine. Each package moves a complete production boundary before the
next package starts.

================  ============================  =============  =====================================================
Order             Unit                          Status         Primary ownership
================  ============================  =============  =====================================================
1                 ``slab-cache-lifecycle``      complete        Cache creation, merge, rollback, destruction, shrink.
2                 ``slab-object-alloc``         complete        Per-cache and general object allocation policy.
3                 ``slab-object-free``          complete       Per-cache and general object free policy.
4                 ``vmalloc-area-lifecycle``    complete       Virtual-area allocation, publication, and release.
5                 ``sched-fair-pick``           complete       Fair-class runqueue selection and task pickup.
6                 ``sched-load-balance``        complete       Periodic and idle load-balancing control.
7                 ``task-migration-affinity``   complete       Migration queue and affinity transition policy.
8                 ``timer-wheel``               complete       Timer insertion, cascade, expiry, and migration.
9                 ``folio-dirty-writeback``     complete       Dirtying, writeback marks, and completion.
10                ``filemap-readahead``         complete       Read-ahead sizing, window advance, and retry.
11                ``writeback-flusher``         complete       Dirty inode selection and flusher state.
12                ``tcp-v4-receive-entry``      complete       IPv4 TCP receive admission and dispatch.
13                ``tcp-established-input``     complete       Established receive input and data transition.
14                ``tcp-state-input``           complete       TCP state-machine input transitions.
================  ============================  =============  =====================================================

Wave 4 work packages
--------------------

Wave 4 expands from process creation and exit through scheduler state,
asynchronous concurrency, memory faults and reclaim, VFS namespace mutations,
and TCP send and close state. It starts with process creation because every
later package must preserve the task, signal, PID, scheduler, and rollback
contracts established at that boundary.

=====  =====  ============================  =============  =============================
Stage  Order  Unit                          Status         Primary ownership
=====  =====  ============================  =============  =============================
A      1      ``task-fork-control``         complete       Task construction and unwind.
A      2      ``task-fork-publication``     complete       Scheduler publication and activation.
A      3      ``task-exit-orchestration``   complete       Exit ordering and terminal handoff.
A      4      ``cgroup-exit-sequence``      complete       Cgroup release sequencing.
A      5      ``ptrace-stop-continue``      complete       Stop, continue, and attach state.
A      6      ``signal-delivery-loop``      complete       Pending and delivered signals.
A      7      ``execve-transition``         complete       Exec credential and MM commit.
B      8      ``fair-enqueue-state``        complete       Fair enqueue and task state.
B      9      ``fair-dequeue-state``        complete       Fair dequeue and state cleanup.
B      10     ``fair-runtime-accounting``   complete       Runtime, load, and clock policy.
B      11     ``fair-wake-affine``          complete       Wakeup placement and affinity.
B      12     ``fair-idle-sibling``         complete       Idle CPU and sibling selection.
B      13     ``rt-place-pick``             complete       Real-time placement and pickup.
B      14     ``deadline-admit-pick``       complete       Admission and earliest-deadline selection.
C      15     ``futex-wait-wake``           complete       Wait, wake, and timeout transitions.
C      16     ``futex-requeue``             complete       Requeue validation and move atomicity.
C      17     ``futex-pi-owner``            complete       PI owner and waiter chain state.
C      18     ``rtmutex-pi-transition``     complete       PI lock and owner transitions.
C      19     ``workqueue-pool-lifecycle``  complete       Worker-pool create and teardown.
C      20     ``workqueue-work-lifecycle``  complete       Work queue, execute, and completion.
C      21     ``rcu-callback-lifecycle``    complete       Callback queue, invoke, and release.
D      22     ``rmap-map-unmap``            complete       Reverse-map insertion and removal.
D      23     ``anon-page-fault``           complete       Anonymous fault and PTE state.
D      24     ``file-page-fault``           complete       File-backed fault and read policy.
D      25     ``swap-page-fault``           complete       Swap-in and migration policy.
D      26     ``write-protect-fault``       complete       COW and write-protect transitions.
D      27     ``reclaim-folio-scan``        complete       Reclaim isolation and scan state.
D      28     ``folio-migration``           complete       Folio move and rollback state.
E      29     ``namei-create``              complete       Creation lookup and commit.
E      30     ``namei-remove``              complete       Remove lookup and rollback.
E      31     ``namei-rename``              complete       Rename validation and exchange.
E      32     ``namei-link-symlink``        complete       Link and symlink mutation state.
E      33     ``mount-namespace``           complete       Mount namespace attach and clone.
E      34     ``unmount-propagation``       complete       Unmount and propagation order.
E      35     ``truncate-metadata``         complete       Truncate and metadata commit.
F      36     ``socket-bind-connect``       complete       Local identity and connect state.
F      37     ``socket-listen-accept``      complete       Listener and accept transitions.
F      38     ``socket-sendmsg-recvmsg``    complete       Message copy and ownership transfer.
F      39     ``skb-clone-fragment``        complete       SKB clone and fragment ownership.
F      40     ``tcp-output-transition``     complete       Output queue and send transitions.
F      41     ``tcp-retransmit-path``       complete       Retransmit selection and recovery.
F      42     ``tcp-close-timers``          complete       Close state and timer ownership.
=====  =====  ============================  =============  =============================

Wave 4 stage gates
------------------

Each stage contains seven production packages. A stage gate opens only after
all seven packages pass their focused, fallback, C-only, diagnostic, symbol,
documentation, and static-analysis checks.

The stage order is process runtime, scheduler classes, asynchronous
concurrency, memory faults and reclaim, VFS mutations, and TCP send and close
state. A task checkpoint is recorded every 12 hours. A failed stage gate blocks
the next stage.

Unit dependencies
-----------------

Credentials and namespaces come first because file creation, security
accounting, and namespace visibility consume both.

Files and file descriptors come before dentries and inodes because VFS object
lifetime tests need a stable open-file path.

Dentries, inodes, superblocks, and mounts form one dependency chain. A later
unit can start only after the earlier unit records its retained C boundary.

Path lookup and open consume the complete object lifetime chain. VFS I/O then
uses the resulting open-file state.

Sockets reuse credential, file, namespace, wait, and socket-buffer ownership.
SKB work depends on page, slab, socket, and network-device accounting
primitives.

Wave 2 starts with page release because page cache, faults, BIO, drivers, and
network receive paths all return pages through that lifecycle. Page allocation
must precede page cache and fault work because both depend on the allocator
success and failure contract.

Page fragmentation and pools feed BIO and network receive paths. Network device
and NAPI lifecycles must precede receive and transmit dispatch. Route and
neighbour state must precede transport connection work. TCP is last because it
depends on page, BIO, device, NAPI, receive, transmit, route, neighbour, and UDP
contracts.

Wave 3 begins with slab cache lifecycle because object allocation and free
consume its creation, merge, and destruction contract. Virtual-area lifecycle
follows before scheduler and writeback work that can allocate or reclaim kernel
memory.

Fair-class task selection precedes load balance because balancing moves tasks
between runqueues selected by the fair class. Migration queue and affinity
policy follows both scheduler boundaries. Timer-wheel migration depends on the
task and CPU movement contracts.

Folio dirty state precedes filemap read-ahead and writeback flusher work.
Writeback completion requires both dirty-state and timer boundaries to be
stable. TCP receive work is last because it consumes slab, timer, memory, and
page-cache contracts from the earlier packages.

Per-unit completion gate
------------------------

Every production unit must satisfy these requirements:

* Rust defines the selected production entry points.
* Native C objects contain no duplicate public entry definition.
* C public functions do not tail-call Rust and call the result migrated.
* C fallback and C-only configurations retain the complete implementation.
* Focused KUnit covers normal transitions, errors, rollback, and final
  release.
* Native, fallback, and C-only builds pass.
* SMP1 and SMP4 boots pass.
* Export class, external module ABI, and symbol placement are checked.
* Disassembly proves that the selected C entry is absent or contains only the
  documented primitive boundary.
* Rustfmt, Clippy, Rustdoc, focused Sphinx, strict checkpatch, and
  ``git diff --check`` pass.

Credential, namespace, file, dentry, inode, mount, socket, and SKB units must
also pass KASAN, lockdep, and PREEMPT_RT. They must include a concurrent test,
a failure-injection test, and a cross-layer integration test.

Completion and merge policy
---------------------------

Each unit uses one ``rs-core/<unit>`` branch from the latest ``origin/master``.
A unit may use several focused commits, but unrelated migrations must not
share a commit.

The unit branch is merged to ``rs`` and ``master`` only after its complete
validation matrix passes. The three branches are pushed atomically.

An oversized unit continues until its acceptance gate passes or an
evidence-backed boundary decision replaces the implementation. A failed unit
blocks later units instead of accumulating unverified migration work.

Wave 5 work packages
--------------------

Wave 5 closes shared-state and second-layer entry boundaries left by Waves 1
through 4. It starts with reference-bearing objects and moves outward through
locking, time, scheduling, memory management, signals, block I/O, and
networking. The exact entry set and startup audit are in
:doc:`native-wave5-roadmap`.

The wave has six stages with seven packages per stage. Wave 5 uses the same
fallback, direct-entry, diagnostic, ABI, documentation, and atomic-push gates
as Wave 4.
