.. SPDX-License-Identifier: GPL-2.0

Rust
====

Documentation related to Rust within the kernel. To start using Rust
in the kernel, please read the quick-start.rst guide.


Code documentation
------------------

Given a kernel configuration, the kernel may generate Rust code documentation,
i.e. HTML rendered by the ``rustdoc`` tool.

.. only:: rustdoc and html

	This kernel documentation was built with `Rust code documentation
	<rustdoc/kernel/index.html>`_.

.. only:: not rustdoc and html

	This kernel documentation was not built with Rust code documentation.

A pregenerated version is provided at:

	https://rust.docs.kernel.org

Please see the :ref:`Code documentation <rust_code_documentation>` section for
more details.

.. toctree::
    :maxdepth: 1

    quick-start
    general-information
    coding-guidelines
    arch-support
    testing
    native-port-roadmap
    native-direct-entry-audit
    native-cred-lifecycle
    native-nsproxy-lifecycle
    native-file-lifecycle
    native-fdtable-lifecycle
    native-dentry-lifecycle
    native-inode-lifecycle
    native-superblock-lifecycle
    native-vfsmount-lifecycle
    native-path-lookup
    native-open-entry
    native-namei-create
    native-namei-link-symlink
    native-namei-remove
    native-namei-rename
    native-mount-namespace
    native-unmount-propagation
    native-truncate-metadata
    native-vfs-io
    native-socket-bind-connect
    native-socket-listen-accept
    native-socket-sendmsg-recvmsg
    native-socket-lifecycle
    native-skb-lifecycle
    native-skb-clone-fragment
    native-skb-fragment-lifecycle
    native-tcp-output-transition
    native-tcp-retransmit-path
    native-tcp-close-timers
    native-page-folio-release
    native-page-alloc-free
    native-slab-cache-lifecycle
    native-slab-object-alloc
    native-slab-object-free
    native-vmalloc-area-lifecycle
    native-filemap-page-cache
    native-page-fault-core
    native-rmap-map-unmap
    native-anon-page-fault
    native-file-page-fault
    native-swap-page-fault
    native-write-protect-fault
    native-reclaim-folio-scan
    native-folio-migration
    native-page-frag-lifecycle
    native-pcp-page-lifecycle
    native-page-pool-lifecycle
    native-bio-block-lifecycle
    native-netdev-lifecycle
    native-napi-lifecycle
    native-network-rx-dispatch
    native-network-tx-qdisc
    native-route-neigh-lifecycle
    native-udp-core
    native-tcp-connection-core
    native-tcp-v4-receive
    native-tcp-established-input
    native-tcp-state-input
    native-task-fork-control
    native-task-fork-publication
    native-task-exit-orchestration
    native-cgroup-css
    native-cgroup-exit-sequence
    native-ptrace-stop-continue
    native-signal-delivery-loop
    native-execve-transition
    native-fair-enqueue-state
    native-fair-dequeue-state
    native-fair-runtime-accounting
    native-fair-wake-affine
    native-fair-task-tick
    native-fair-idle-sibling
    native-rt-place-pick
    native-wave4-stage-a
    native-wave4-stage-b
    native-wave4-stage-c
    native-wave4-stage-d
    native-wave4-stage-e
    native-wave4-stage-f
    native-wave5-roadmap
    native-wave5-refcount-fastpath-state
    native-wave5-percpu-ref-state-ownership
    native-wave5-lockref-kref-state-ownership
    native-wave5-closure-state-ownership
    native-wave5-completion-state-ownership
    native-wave5-task-work-state-ownership
    native-wave5-object-pool-state-ownership
    native-wave5-cgroup-css-lifecycle
    native-wave5-stage-a
    native-wave5-mutex-owner-state
    native-wave5-ww-mutex-state
    native-wave5-rwsem-state-ownership
    native-wave5-qrwlock-state-ownership
    native-wave5-semaphore-state-ownership
    native-wave5-waitqueue-swait-rcuwait-state
    native-wave5-stage-b
    native-wave5-timer-wheel-state-hotplug
    native-wave5-hrtimer-clockevent-state
    native-wave5-posix-itimer-state
    native-wave5-irq-work-delivery-state
    native-wave5-irq-descriptor-action-state
    native-wave5-irq-resend-spurious-state
    native-wave5-tasklet-softirq-state
    native-wave5-stage-c
    native-wave5-sched-rq-lock-preemption-state
    native-wave5-sched-wake-proxy-queue-state
    native-wave5-fair-entity-hierarchy-state
    native-wave5-rt-dl-runtime-state
    native-wave5-cpupri-topology-mask-state
    native-wave5-load-idle-balance-state
    native-wave5-sched-hotplug-isolation-state
    native-wave5-stage-d
    native-wave5-mm-lifetime-state-ownership
    native-wave5-vma-maple-tree-state
    native-wave5-buddy-zone-allocator-state
    native-port-coverage
    dup-task-struct
    task-teardown
    task-release
    task-group-exit-sync
    complete-signal
    send-signal
    prepare-signal
    signal-dequeue
    signal-pending-recalc
    signal-retarget
    signal-exit
    signal-struct-copy
    signal-wake-select
    signal-wake-state
    task-exit-notify
    pid-allocation
    pid-association
    pid-number
    pid-lifecycle
    native-irq-event
    native-irq-spurious
    native-irq-resend
    native-irq-work
    native-tasklet-lifecycle
    native-eventpoll-ready-list
    native-rcuwait
    native-closure
    native-task-work
    mm-lifetime
    mm-teardown
    brk
    mmap-entry
    mmap-region
    mmap-region-complete
    mmap-region-create
    mmap-region-file
    mmap-region-new-vma
    mmap-region-prepare
    mmap-region-setup
    mprotect
    exit-mmap
    vma-unmap
    vma-munmap-complete
    vma-munmap-gather
    vma-merge-compat
    vma-merge-commit
    vma-merge-existing
    vma-merge-new-range
    vma-prepare-complete
    vma-region-teardown
    vma-copy
    move-pgt-entry
    move-page-tables
    mremap-batch
    mremap-copy
    mremap-entry
    mremap-move
    mremap-to
    mremap-resize
    vma-expand
    vma-shrink
    vma-modify
    vma-split
    copy-mm
    dup-mmap
    sched
    native-sched-fair-pick
    native-sched-load-balance
    native-sched-task-migration
    cpupri
    native-dl-admit-pick
    native-futex-wait-wake
    native-futex-requeue
    native-futex-pi-owner
    native-robust-list-exit-cleanup
    native-rtmutex-pi-transition
    native-workqueue-pool-lifecycle
    native-workqueue-work-lifecycle
    native-rcu-callback-lifecycle
    itimer
    timerqueue
    native-timer-wheel
    native-folio-writeback
    native-filemap-readahead
    native-writeback-flusher
    hrtimer
    completion
    mutex
    rwsem
    rwlock
    semaphore
    waitqueue
    wait-bit
    native-find-bit
    native-bitmap-ops
    native-btree-entry
    native-btree-traversal
    native-btree-structural
    native-btree-visitors
    native-list-sort
    native-plist
    native-rbtree
    native-interval-tree
    native-kref
    native-dec-and-lock
    native-klist
    native-dmapool
    native-llist
    native-kobject
    native-kset
    native-class
    native-bus
    native-driver
    native-device
    native-list-lru
    native-kfifo
    native-objpool
    native-genradix
    native-maple-tree-load
    native-maple-tree-walk
    native-maple-tree-next
    native-maple-tree-prev
    native-maple-tree-find
    native-maple-tree-prealloc
    native-maple-tree-node-alloc
    native-maple-tree-store
    native-maple-tree-node-store
    native-maple-tree-spanning-store
    native-maple-tree-leaf-gap
    native-maple-tree-node-copy
    native-maple-tree-split-store
    native-maple-tree-rebalance-store
    native-maple-tree-root-store
    native-idr-alloc
    native-idr-next
    native-xarray-alloc
    native-xarray-create
    native-xarray-create-range
    native-xarray-delete-node
    native-xarray-destroy
    native-xarray-expand
    native-xarray-find
    native-xarray-find-conflict
    native-xarray-find-marked
    native-xarray-free-nodes
    native-xarray-load
    native-xarray-marks
    native-xarray-next-prev
    native-xarray-nomem
    native-xarray-pause
    native-xarray-range-store
    native-xarray-split
    native-xarray-squash
    native-xarray-store
    native-xarray-try-split
    native-percpu-refcount
    refcount
    native-lockref
    swait

You can also find learning materials for Rust in its section in
:doc:`../process/kernel-docs`.
