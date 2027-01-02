// SPDX-License-Identifier: GPL-2.0

//! The `kernel` crate.
//!
//! This crate contains the kernel APIs that have been ported or wrapped for
//! usage by Rust code in the kernel and is shared by all of them.
//!
//! In other words, all the rest of the Rust code in the kernel (e.g. kernel
//! modules written in Rust) depends on [`core`] and this crate.
//!
//! If you need a kernel C API that is not ported or wrapped yet here, then
//! do so first instead of bypassing this crate.

#![no_std]
//
// Please see https://github.com/Rust-for-Linux/linux/issues/2 for details on
// the unstable features in use.
//
// Stable since Rust 1.87.0.
#![feature(unsigned_is_multiple_of)]
//
// Stable since Rust 1.89.0.
#![feature(generic_arg_infer)]
//
// Expected to become stable.
#![feature(arbitrary_self_types)]
#![feature(derive_coerce_pointee)]
//
// To be determined.
#![feature(used_with_arg)]
//
// `return_address()` has no stable equivalent. Use it to preserve allocation
// caller addresses and the caller address stored by debug closures.
#![cfg_attr(
    any(
        CONFIG_RUST_SLAB_OBJECT_ALLOC,
        CONFIG_RUST_MEMBLOCK_RESERVATION_STATE,
        all(CONFIG_RUST_CLOSURE, CONFIG_DEBUG_CLOSURES)
    ),
    feature(core_intrinsics)
)]
#![cfg_attr(
    any(
        CONFIG_RUST_SLAB_OBJECT_ALLOC,
        all(CONFIG_RUST_CLOSURE, CONFIG_DEBUG_CLOSURES)
    ),
    allow(internal_features)
)]
//
// `feature(file_with_nul)` is stable since Rust 1.92.0. Before Rust 1.89.0, it did not exist, so
// enable it conditionally.
#![cfg_attr(CONFIG_RUSTC_HAS_FILE_WITH_NUL, feature(file_with_nul))]

// Ensure conditional compilation based on the kernel configuration works;
// otherwise we may silently break things like initcall handling.
#[cfg(not(CONFIG_RUST))]
compile_error!("Missing kernel configuration for conditional compilation");

// Allow proc-macros to refer to `::kernel` inside the `kernel` crate (this crate).
extern crate self as kernel;

pub use ffi;

pub mod acpi;
pub mod alloc;
#[cfg(CONFIG_AUXILIARY_BUS)]
pub mod auxiliary;
#[cfg(CONFIG_RUST_BIO_BLOCK_LIFECYCLE)]
mod bio_block_lifecycle;
#[cfg(CONFIG_RUST_BIO_INTEGRITY_STATE)]
mod bio_integrity_state;
#[cfg(CONFIG_RUST_BIO_REQUEST_STATE)]
mod bio_request_state;
#[cfg(CONFIG_RUST_BIO_SPLIT_STATE)]
mod bio_split_state;
#[cfg(CONFIG_RUST_BIO_VECTOR_STATE)]
mod bio_vector_state;
#[cfg(CONFIG_RUST_BLOCK_REQUEST_QUEUE_STATE)]
mod block_request_queue_state;
#[cfg(CONFIG_RUST_BLOCK_MQ_TAG_STATE)]
mod blk_mq_tag_state;
#[cfg(CONFIG_RUST_BLOCK_MQ_REQUEST_STATE)]
mod blk_mq_request_state;
#[cfg(CONFIG_RUST_BLOCK_MQ_SCHEDULER_STATE)]
mod blk_mq_scheduler_state;
#[cfg(CONFIG_RUST_ELEVATOR_SWITCH_STATE)]
mod elevator_switch_state;
#[cfg(CONFIG_RUST_REQUEST_TIMEOUT_STATE)]
mod request_timeout_state;
#[cfg(CONFIG_RUST_BLOCK_THROTTLE_STATE)]
mod block_throttle_state;
#[cfg(CONFIG_RUST_GENDISK_LIFECYCLE_STATE)]
mod gendisk_lifecycle_state;
#[cfg(CONFIG_RUST_COMPONENT_FRAMEWORK_STATE)]
mod component_framework_state;
#[cfg(CONFIG_RUST_POWER_DOMAIN_STATE)]
mod power_domain_state;
#[cfg(CONFIG_RUST_DEVICE_UEVENT_STATE)]
mod device_uevent_state;
#[cfg(CONFIG_RUST_FIRMWARE_LOAD_STATE)]
mod firmware_load_state;
#[cfg(CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE)]
mod device_attribute_group_state;
#[cfg(CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE)]
mod driver_async_probe_state;
#[cfg(CONFIG_RUST_BLOCK_REQUEST_MERGE_STATE)]
mod request_merge_state;
#[cfg(CONFIG_RUST_IPV6_TRANSPORT_STATE)]
mod ipv6_transport_state;
pub mod bitfield;
pub mod bitmap;
#[cfg(CONFIG_RUST_BITMAP_OPS)]
mod bitmap_ops;
pub mod bits;
#[cfg(CONFIG_BLOCK)]
pub mod block;
#[cfg(CONFIG_RUST_BRK)]
mod brk;
#[cfg(CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE)]
mod buddy_zone_allocator_state;
#[cfg(CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE)]
mod buddy_block_selection_state;
#[cfg(CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE)]
mod pageblock_migratetype_state;
#[cfg(CONFIG_RUST_PERCPU_ALLOCATOR_STATE)]
mod percpu_allocator_state;
#[cfg(CONFIG_RUST_BTREE)]
mod btree;
pub mod bug;
pub mod build_assert;
#[cfg(CONFIG_RUST_BUS)]
mod bus;
#[cfg(CONFIG_RUST_CLASS)]
mod class;
pub mod clk;
#[cfg(CONFIG_RUST_CLOSURE)]
mod closure;
#[cfg(CONFIG_RUST_CMA_AREA_STATE)]
mod cma_area_state;
#[cfg(CONFIG_RUST_PAGE_OWNER_STATE)]
mod page_owner_state;
#[cfg(CONFIG_RUST_ZSWAP_POOL_STATE)]
mod zswap_pool_state;
#[cfg(CONFIG_RUST_USERFAULTFD_STATE)]
mod userfaultfd_state;
#[cfg(CONFIG_RUST_IO_URING_REQUEST_STATE)]
mod io_uring_request_state;
#[cfg(CONFIG_RUST_IO_URING_SUBMISSION_STATE)]
mod io_uring_submission_state;
#[cfg(CONFIG_RUST_MEMBLOCK_RESERVATION_STATE)]
mod memblock_reservation_state;
#[cfg(CONFIG_RUST_COMPLETE_SIGNAL)]
mod complete_signal;
#[cfg(CONFIG_RUST_COMPLETION)]
mod completion_core;
#[cfg(CONFIG_CONFIGFS_FS)]
pub mod configfs;
#[cfg(CONFIG_RUST_COPY_MM)]
mod copy_mm;
pub mod cpu;
#[cfg(CONFIG_CPU_FREQ)]
pub mod cpufreq;
pub mod cpumask;
#[cfg(CONFIG_RUST_CPUPRI)]
mod cpupri_core;
#[cfg(CONFIG_RUST_CPUPRI_TOPOLOGY_MASK_STATE)]
mod cpupri_topology;
pub mod cred;
#[cfg(CONFIG_RUST_CRED_LIFECYCLE)]
mod cred_lifecycle;
pub mod debugfs;
#[cfg(CONFIG_RUST_DEC_AND_LOCK)]
mod dec_and_lock;
#[cfg(CONFIG_RUST_DENTRY_INODE_LOCK_STATE)]
mod dentry_inode_lock_state;
#[cfg(CONFIG_RUST_DENTRY_LIFECYCLE)]
mod dentry_lifecycle;
#[cfg(CONFIG_RUST_DCACHE_SHRINK_STATE)]
mod dcache_shrink_state;
#[cfg(CONFIG_RUST_FILE_LOCK_STATE)]
mod file_lock_state;
pub mod device;
#[cfg(CONFIG_RUST_DEVICE)]
mod device_core;
#[cfg(CONFIG_RUST_DEVICE_LINK_STATE)]
mod device_link_state;
pub mod device_id;
pub mod devres;
#[cfg(CONFIG_RUST_DEVRES_RESOURCE_STATE)]
mod devres_resource_state;
#[cfg(CONFIG_RUST_PM_RUNTIME_STATE)]
mod pm_runtime_state;
pub mod dma;
#[cfg(CONFIG_RUST_DMAPOOL)]
mod dmapool;
pub mod driver;
#[cfg(CONFIG_RUST_DRIVER)]
mod driver_core;
#[cfg(CONFIG_RUST_DRIVER_PROBE_STATE)]
mod driver_probe_state;
#[cfg(CONFIG_RUST_DEFERRED_PROBE_STATE)]
mod deferred_probe_state;
#[cfg(CONFIG_RUST_DMA_MAPPING_SYNC_STATE)]
mod dma_mapping_sync_state;
#[cfg(CONFIG_DRM = "y")]
pub mod drm;
#[cfg(CONFIG_RUST_DUP_MMAP)]
mod dup_mmap;
#[cfg(CONFIG_RUST_DUP_TASK_STRUCT)]
mod dup_task_struct;
pub mod error;
#[cfg(CONFIG_RUST_EXIT_MMAP)]
mod exit_mmap;
#[cfg(CONFIG_RUST_EXIT_SIGNALS)]
mod exit_signals;
#[cfg(CONFIG_RUST_TASK_FORK_CONTROL)]
mod task_fork_control;
#[cfg(CONFIG_RUST_TASK_FORK_PUBLICATION)]
mod task_fork_publication;
#[cfg(CONFIG_RUST_KERNEL_CLONE_STATE)]
mod kernel_clone_state;
#[cfg(CONFIG_RUST_KTHREAD_LIFECYCLE_STATE)]
mod kthread_lifecycle_state;
#[cfg(CONFIG_RUST_TASK_EXIT_ORCHESTRATION)]
mod task_exit_orchestration;
#[cfg(CONFIG_RUST_CGROUP_CSS)]
mod cgroup_css;
#[cfg(CONFIG_RUST_CGROUP_EXIT_SEQUENCE)]
mod cgroup_exit_sequence;
#[cfg(CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE)]
mod cgroup_task_migration_state;
#[cfg(CONFIG_RUST_CGROUP_RELEASE_STATE)]
mod cgroup_release_state;
#[cfg(CONFIG_RUST_CPU_HOTPLUG_STATE)]
mod cpu_hotplug_state;
#[cfg(CONFIG_RUST_PTRACE_STOP_CONTINUE)]
mod ptrace_stop_continue;
#[cfg(CONFIG_RUST_SIGNAL_DELIVERY)]
mod signal_delivery;
#[cfg(CONFIG_RUST_EXECVE_LOADER_STATE)]
mod execve_loader_state;
#[cfg(CONFIG_RUST_EXECVE_TRANSITION)]
mod execve_transition;
#[cfg(CONFIG_RUST_WAIT_CHILD_STATE)]
mod wait_child_state;
#[cfg(CONFIG_RUST_PIDFD_OPERATION_STATE)]
mod pidfd_operation_state;
#[cfg(CONFIG_RUST_PROCESS_VM_ACCESS_STATE)]
mod process_vm_access_state;
#[cfg(CONFIG_RUST_RSEQ_TRANSITION_STATE)]
mod rseq_transition_state;
#[cfg(CONFIG_RUST_USER_NAMESPACE_STATE)]
mod user_namespace_state;
#[cfg(CONFIG_RUST_UNSHARE_SETNS_STATE)]
mod unshare_setns_state;
#[cfg(CONFIG_RUST_CAPABILITY_TRANSITION_STATE)]
mod capability_transition_state;
#[cfg(CONFIG_RUST_KEYRING_LINK_STATE)]
mod keyring_link_state;
#[cfg(CONFIG_RUST_SECCOMP_FILTER_STATE)]
mod seccomp_filter_state;
#[cfg(CONFIG_RUST_AUDIT_SYSCALL_STATE)]
mod audit_syscall_state;
#[cfg(CONFIG_RUST_IOV_ITER_STATE)]
mod iov_iter_state;
#[cfg(CONFIG_RUST_ADDRESS_SPACE_STATE)]
mod address_space_state;
#[cfg(CONFIG_RUST_SPLICE_PIPE_STATE)]
mod splice_pipe_state;
#[cfg(CONFIG_RUST_FSNOTIFY_EVENT_STATE)]
mod fsnotify_event_state;
#[cfg(CONFIG_RUST_FSNOTIFY_GROUP_STATE)]
mod fsnotify_group_state;
#[cfg(CONFIG_RUST_PIPE_BUFFER_STATE)]
mod pipe_buffer_state;
#[cfg(CONFIG_RUST_FS_CONTEXT_STATE)]
mod fs_context_state;
#[cfg(CONFIG_RUST_POLL_SELECT_STATE)]
mod poll_select_state;
#[cfg(CONFIG_RUST_SOCKET_MEMORY_STATE)]
mod socket_memory_state;
#[cfg(CONFIG_RUST_SOCKET_RECEIVE_QUEUE_STATE)]
mod socket_receive_queue_state;
#[cfg(CONFIG_RUST_SOCKET_ERROR_STATE)]
mod socket_error_state;
#[cfg(CONFIG_RUST_SOCKET_FILTER_STATE)]
mod socket_filter_state;
#[cfg(CONFIG_RUST_SOCKET_WAKE_STATE)]
mod socket_wake_state;
#[cfg(CONFIG_RUST_SOCKET_CGROUP_STATE)]
mod socket_cgroup_state;
pub mod faux;
#[cfg(CONFIG_RUST_FDTABLE_LIFECYCLE)]
mod fdtable_lifecycle;
#[cfg(CONFIG_RUST_FD_FILE_RCU_STATE)]
mod fd_file_rcu_state;
#[cfg(CONFIG_RUST_FILE_LIFECYCLE)]
mod file_lifecycle;
#[cfg(CONFIG_RUST_FILEMAP_PAGE_CACHE)]
mod filemap_page_cache;
#[cfg(CONFIG_RUST_FILEMAP_READAHEAD)]
mod filemap_readahead;
#[cfg(CONFIG_RUST_FOLIO_PAGE_CACHE_STATE)]
mod folio_page_cache_state;
#[cfg(CONFIG_RUST_RECLAIM_MIGRATION_WRITEBACK_STATE)]
mod reclaim_migration_writeback_state;
#[cfg(CONFIG_RUST_WRITEBACK_FLUSHER)]
mod writeback_flusher;
#[cfg(CONFIG_RUST_WRITEBACK_IO_STATE)]
mod writeback_io_state;
#[cfg(CONFIG_RUST_FOLIO_WRITEBACK)]
mod folio_writeback;
#[cfg(CONFIG_RUST_FIND_BIT)]
mod find_bit;
#[cfg(CONFIG_RUST_FW_LOADER_ABSTRACTIONS)]
pub mod firmware;
pub mod fmt;
pub mod fs;
#[cfg(CONFIG_RUST_FWCTL_ABSTRACTIONS)]
pub mod fwctl;
#[cfg(CONFIG_RUST_FUTEX_WAIT_WAKE)]
mod futex_wait_wake;
#[cfg(CONFIG_RUST_FUTEX_REQUEUE)]
mod futex_requeue;
#[cfg(CONFIG_RUST_FUTEX_PI_OWNER)]
mod futex_pi_owner;
#[cfg(CONFIG_RUST_FUTEX_PI_STATE)]
mod futex_pi_state;
#[cfg(CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT)]
mod futex_robust_list_exit;
#[cfg(CONFIG_RUST_RTMUTEX_PI_TRANSITION)]
mod rtmutex_pi_transition;
#[cfg(CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE)]
mod workqueue_pool_lifecycle;
#[cfg(CONFIG_RUST_WORKQUEUE_RESCUER_STATE)]
mod workqueue_rescuer_state;
#[cfg(CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE)]
mod workqueue_work_lifecycle;
#[cfg(CONFIG_RUST_RCU_CALLBACK_LIFECYCLE)]
mod rcu_callback_lifecycle;
#[cfg(CONFIG_RUST_RCU_GP_STATE)]
mod rcu_gp_state;
#[cfg(CONFIG_RUST_RCU_TASKS_STATE)]
mod rcu_tasks_state;
#[cfg(CONFIG_RUST_SRCU_GP_STATE)]
mod srcu_gp_state;
#[cfg(CONFIG_RUST_GENRADIX)]
mod genradix;
#[cfg(CONFIG_GPU_BUDDY = "y")]
pub mod gpu;
#[cfg(CONFIG_RUST_HRTIMER)]
mod hrtimer_core;
#[cfg(CONFIG_I2C = "y")]
pub mod i2c;
pub mod id_pool;
#[cfg(CONFIG_RUST_IDR_ALLOC)]
mod idr_alloc;
#[cfg(CONFIG_RUST_IDR_NEXT)]
mod idr_next;
#[doc(hidden)]
pub mod impl_flags;
pub mod init;
#[cfg(CONFIG_RUST_INODE_LIFECYCLE)]
mod inode_lifecycle;
#[cfg(CONFIG_RUST_INODE_SHRINK_STATE)]
mod inode_shrink_state;
pub mod interop;
pub mod interrupt;
#[cfg(CONFIG_RUST_INTERVAL_TREE)]
mod interval_tree;
pub mod io;
pub mod ioctl;
pub mod iommu;
pub mod iov;
pub mod irq;
#[cfg(CONFIG_RUST_IRQ_DESCRIPTOR_ACTION_STATE)]
mod irq_descriptor;
#[cfg(CONFIG_RUST_IRQ_DESCRIPTOR_REF_STATE)]
mod irq_descriptor_ref;
#[cfg(CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE)]
mod irq_chip_transition;
#[cfg(CONFIG_RUST_IRQ_ENABLE_DISABLE_STATE)]
mod irq_enable_disable;
#[cfg(CONFIG_RUST_IRQ_MOVE_COMPLETION_STATE)]
mod irq_move_completion_state;
#[cfg(CONFIG_RUST_RCU_WORK_STATE)]
mod rcu_work_state;
#[cfg(CONFIG_RUST_IRQ_AFFINITY_STATE)]
mod irq_affinity_state;
#[cfg(CONFIG_RUST_IRQ_THREAD_STATE)]
mod irq_thread_state;
#[cfg(CONFIG_RUST_IRQ_DOMAIN_STATE)]
mod irq_domain_state;
#[cfg(CONFIG_RUST_IRQ_EVENT)]
mod irq_event;
#[cfg(CONFIG_RUST_IRQ_RESEND)]
mod irq_resend;
#[cfg(CONFIG_RUST_IRQ_SPURIOUS)]
mod irq_spurious;
#[cfg(CONFIG_RUST_IRQ_WORK)]
mod irq_work;
#[cfg(CONFIG_RUST_TASKLET_LIFECYCLE)]
mod tasklet_lifecycle;
#[cfg(CONFIG_RUST_SOFTIRQ_ACTION_STATE)]
mod softirq_action_state;
#[cfg(CONFIG_RUST_EVENTPOLL_READY_LIST)]
mod eventpoll_ready_list;
#[cfg(CONFIG_RUST_EPOLL_WATCH_STATE)]
mod epoll_watch;
#[cfg(CONFIG_RUST_USERMODE_HELPER_STATE)]
mod usermode_helper_state;
#[cfg(CONFIG_RUST_KEY_LIFECYCLE_STATE)]
mod key_lifecycle_state;
#[cfg(CONFIG_RUST_BPF_PROG_REF_STATE)]
mod bpf_prog_ref_state;
#[cfg(CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE)]
mod bpf_map_lifecycle;
#[cfg(CONFIG_RUST_AUDIT_RULE_STATE)]
mod audit_rule_state;
#[cfg(CONFIG_RUST_ITIMER)]
mod itimer_core;
#[cfg(CONFIG_RUST_TIMERFD_STATE)]
mod timerfd_state;
#[cfg(CONFIG_RUST_ALARMTIMER_STATE)]
mod alarmtimer_state;
#[cfg(CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE)]
mod clocksource_watchdog_state;
#[cfg(CONFIG_RUST_CLOCKSOURCE_SUSPEND_STATE)]
mod clocksource_suspend_state;
#[cfg(CONFIG_RUST_TIMECOUNTER_STATE)]
mod timecounter_state;
#[cfg(CONFIG_RUST_CLOCKEVENT_STATE)]
mod clockevent_state;
#[cfg(CONFIG_RUST_TICK_BROADCAST_STATE)]
mod tick_broadcast_state;
#[cfg(CONFIG_RUST_TICK_DEVICE_STATE)]
mod tick_device_state;
#[cfg(CONFIG_RUST_NTP_FREQUENCY_STATE)]
mod ntp_frequency_state;
#[cfg(CONFIG_RUST_TIME_NAMESPACE_STATE)]
mod time_namespace_state;
#[cfg(CONFIG_RUST_TIMEKEEPING_READ_STATE)]
mod timekeeping_read_state;
#[cfg(CONFIG_RUST_TIMEKEEPING_WRITE_STATE)]
mod timekeeping_write_state;
#[cfg(CONFIG_RUST_POSIX_TIMER_CLOCK_STATE)]
mod posix_timer_clock_state;
#[cfg(CONFIG_RUST_POSIX_CLOCK_STATE)]
mod posix_clock_state;
#[cfg(CONFIG_RUST_POSIX_CPU_TIMER_STATE)]
mod posix_cpu_timer_state;
pub mod jump_label;
#[cfg(CONFIG_RUST_KFIFO)]
mod kfifo;
#[cfg(CONFIG_RUST_KLIST)]
mod klist;
#[cfg(CONFIG_RUST_KOBJECT)]
mod kobject;
#[cfg(CONFIG_RUST_KREF)]
mod kref;
#[cfg(CONFIG_RUST_KSET)]
mod kset;
#[cfg(CONFIG_KUNIT)]
pub mod kunit;
pub mod list;
#[cfg(CONFIG_RUST_LIST_LRU)]
mod list_lru;
#[cfg(CONFIG_RUST_LIST_SORT)]
mod list_sort;
#[cfg(CONFIG_RUST_LLIST)]
mod llist;
#[cfg(CONFIG_RUST_LOCKREF)]
mod lockref;
pub mod maple_tree;
#[cfg(any(CONFIG_RUST_MAPLE_TREE_LOAD, CONFIG_RUST_MAPLE_TREE_WALK))]
mod maple_tree_core;
#[cfg(CONFIG_RUST_MAPLE_TREE_ENTRY_STATE)]
mod maple_tree_entry_state;
#[cfg(CONFIG_RUST_MAPLE_TREE_FIND)]
mod maple_tree_find;
#[cfg(CONFIG_RUST_MAPLE_TREE_LEAF_GAP)]
mod maple_tree_leaf_gap;
#[cfg(CONFIG_RUST_MAPLE_TREE_LOAD)]
mod maple_tree_load;
#[cfg(CONFIG_RUST_MAPLE_TREE_NEXT)]
mod maple_tree_next;
#[cfg(CONFIG_RUST_MAPLE_TREE_NODE_ALLOC)]
mod maple_tree_node_alloc;
#[cfg(CONFIG_RUST_MAPLE_TREE_PREALLOC)]
mod maple_tree_prealloc;
#[cfg(CONFIG_RUST_MAPLE_TREE_PREV)]
mod maple_tree_prev;
#[cfg(CONFIG_RUST_MAPLE_TREE_STORE_ENTRY)]
mod maple_tree_store;
#[cfg(CONFIG_RUST_MAPLE_TREE_WALK)]
mod maple_tree_walk;
#[cfg(CONFIG_RUST_MEMCG_LRU_STATE)]
mod memcg_lru_state;
#[cfg(CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE)]
mod memcg_obj_charge_state;
#[cfg(CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE)]
mod memory_hotplug_section_state;
pub mod miscdevice;
pub mod mm;
#[cfg(CONFIG_RUST_MM_LIFETIME)]
mod mm_core;
#[cfg(CONFIG_RUST_MM_LIFETIME_STATE)]
mod mm_lifetime_state;
#[cfg(CONFIG_RUST_MM_TEARDOWN)]
mod mm_teardown;
#[cfg(CONFIG_RUST_MM_TEARDOWN_STATE)]
mod mm_teardown_entry_state;
#[cfg(CONFIG_RUST_MMAP_ENTRY)]
mod mmap_entry;
#[cfg(CONFIG_RUST_MMAP_REGION)]
mod mmap_region;
#[cfg(CONFIG_RUST_MMAP_REGION_COMPLETE)]
mod mmap_region_complete;
#[cfg(CONFIG_RUST_MMAP_REGION_CREATE)]
mod mmap_region_create;
#[cfg(CONFIG_RUST_MMAP_REGION_FILE)]
mod mmap_region_file;
#[cfg(CONFIG_RUST_MMAP_REGION_NEW_VMA)]
mod mmap_region_new_vma;
#[cfg(CONFIG_RUST_MMAP_REGION_PREPARE)]
mod mmap_region_prepare;
#[cfg(CONFIG_RUST_MMAP_REGION_SETUP)]
mod mmap_region_setup;
pub mod module;
pub mod module_param;
#[cfg(CONFIG_RUST_MOVE_PAGE_TABLES)]
mod move_page_tables;
#[cfg(CONFIG_RUST_MOVE_PGT_ENTRY)]
mod move_pgt_entry;
#[cfg(CONFIG_RUST_MPROTECT)]
mod mprotect;
#[cfg(CONFIG_RUST_MPROTECT_ENTRY_STATE)]
mod mprotect_entry_state;
#[cfg(CONFIG_RUST_MOUNT_NAMESPACE)]
mod mount_namespace;
#[cfg(CONFIG_RUST_NAMEI_CREATE)]
mod namei_create;
#[cfg(CONFIG_RUST_NAMEI_LINK_SYMLINK)]
mod namei_link_symlink;
#[cfg(CONFIG_RUST_NAMEI_REMOVE)]
mod namei_remove;
#[cfg(CONFIG_RUST_NAMEI_RENAME)]
mod namei_rename;
#[cfg(CONFIG_RUST_MREMAP_BATCH)]
mod mremap_batch;
#[cfg(CONFIG_RUST_MREMAP_COPY)]
mod mremap_copy;
#[cfg(CONFIG_RUST_MREMAP_ENTRY)]
mod mremap_entry;
#[cfg(CONFIG_RUST_MREMAP_ENTRY_STATE)]
mod mremap_entry_state;
#[cfg(CONFIG_RUST_MREMAP_MOVE)]
mod mremap_move;
#[cfg(CONFIG_RUST_MREMAP_RESIZE)]
mod mremap_resize;
#[cfg(CONFIG_RUST_MREMAP_TO)]
mod mremap_to;
#[cfg(CONFIG_RUST_MUTEX)]
mod mutex_core;
#[cfg(CONFIG_RUST_MUTEX_SLOWPATH_STATE)]
mod mutex_slowpath_state;
#[cfg(CONFIG_RUST_NAPI_LIFECYCLE)]
mod napi_lifecycle;
#[cfg(CONFIG_NET)]
pub mod net;
#[cfg(CONFIG_RUST_NETDEV_LIFECYCLE)]
mod netdev_lifecycle;
#[cfg(CONFIG_RUST_NETFILTER_HOOK_STATE)]
mod netfilter_hook_state;
#[cfg(CONFIG_RUST_NETFILTER_CONNTRACK_STATE)]
mod netfilter_conntrack_state;
#[cfg(CONFIG_RUST_NETFILTER_VERDICT_STATE)]
mod netfilter_verdict_state;
#[cfg(CONFIG_RUST_NETLINK_MESSAGE_STATE)]
mod netlink_message_state;
#[cfg(CONFIG_RUST_NETLINK_PORT_STATE)]
mod netlink_port_state;
#[cfg(CONFIG_RUST_NETWORK_RX_DISPATCH)]
mod network_rx_dispatch;
#[cfg(CONFIG_RUST_NETWORK_TX_QDISC)]
mod network_tx_qdisc;
#[cfg(CONFIG_RUST_XDP_ACTION_STATE)]
mod xdp_action_state;
#[cfg(CONFIG_RUST_PERF_EVENT_STATE)]
mod perf_event_state;
#[cfg(CONFIG_RUST_PERF_CONTEXT_STATE)]
mod perf_context_state;
#[cfg(CONFIG_RUST_CRYPTO_TRANSFORM_STATE)]
mod crypto_transform_state;
#[cfg(CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE)]
mod dmabuf_buffer_lifecycle;
#[cfg(CONFIG_RUST_CLOCK_NOTIFIER_STATE)]
mod clock_notifier;
#[cfg(CONFIG_RUST_RESET_CONTROL_STATE)]
mod reset_control;
#[cfg(CONFIG_RUST_GPIO_DESCRIPTOR_STATE)]
mod gpio_descriptor;
#[cfg(CONFIG_RUST_REGULATOR_HANDLE_STATE)]
mod regulator_handle;
#[cfg(CONFIG_RUST_PHY_PROVIDER_REGISTRY_STATE)]
mod phy_provider_registry;
#[cfg(CONFIG_RUST_TRACEPOINT_STATE)]
mod tracepoint_state;
#[cfg(CONFIG_RUST_NSPROXY_LIFECYCLE)]
mod nsproxy_lifecycle;
pub mod num;
#[cfg(CONFIG_RUST_OBJPOOL)]
mod objpool;
pub mod of;
#[cfg(CONFIG_RUST_OPEN_ENTRY)]
mod open_entry;
#[cfg(CONFIG_PM_OPP)]
pub mod opp;
pub mod page;
#[cfg(CONFIG_RUST_PAGE_ALLOC_FREE)]
mod page_alloc_free;
#[cfg(CONFIG_RUST_PAGE_FAULT_CORE)]
mod page_fault_core;
#[cfg(CONFIG_RUST_RMAP_MAP_UNMAP)]
mod rmap_map_unmap;
#[cfg(CONFIG_RUST_ANON_VMA_STATE)]
mod anon_vma_state;
#[cfg(CONFIG_RUST_ANON_PAGE_FAULT)]
mod anon_page_fault;
#[cfg(CONFIG_RUST_FILE_PAGE_FAULT)]
mod file_page_fault;
#[cfg(CONFIG_RUST_SWAP_PAGE_FAULT)]
mod swap_page_fault;
#[cfg(CONFIG_RUST_RECLAIM_FOLIO_SCAN)]
mod reclaim_folio_scan;
#[cfg(CONFIG_RUST_FOLIO_MIGRATION)]
mod folio_migration;
#[cfg(CONFIG_RUST_WRITE_PROTECT_FAULT)]
mod write_protect_fault;
#[cfg(CONFIG_RUST_PAGE_FOLIO_RELEASE)]
mod page_folio_release;
#[cfg(CONFIG_RUST_PAGE_FRAG_LIFECYCLE)]
mod page_frag_lifecycle;
#[cfg(CONFIG_RUST_PCP_PAGE_LIFECYCLE)]
mod pcp_page_lifecycle;
#[cfg(CONFIG_RUST_PAGE_POOL_LIFECYCLE)]
mod page_pool_lifecycle;
#[cfg(CONFIG_RUST_PAGE_TABLE_MAP_STATE)]
mod page_table_map_state;
#[cfg(CONFIG_RUST_PAGE_TABLE_WALK_STATE)]
mod page_table_walk_state;
#[cfg(CONFIG_RUST_GUP_PIN_STATE)]
mod gup_pin_state;
#[cfg(CONFIG_RUST_DIRECT_RECLAIM_STATE)]
mod direct_reclaim_state;
#[cfg(CONFIG_RUST_KSWAPD_STATE)]
mod kswapd_state;
#[cfg(CONFIG_RUST_COMPACTION_STATE)]
mod compaction_state;
#[cfg(CONFIG_RUST_MLOCK_STATE)]
mod mlock_state;
#[cfg(CONFIG_RUST_NUMA_MEMPOLICY_STATE)]
mod numa_mempolicy_state;
#[cfg(CONFIG_RUST_OOM_KILL_STATE)]
mod oom_kill_state;
#[cfg(CONFIG_RUST_PATH_LOOKUP)]
mod path_lookup;
#[cfg(CONFIG_PCI)]
pub mod pci;
#[cfg(CONFIG_RUST_PERCPU_REFCOUNT)]
mod percpu_refcount;
#[cfg(CONFIG_RUST_PID_ALLOCATION)]
mod pid_allocation;
#[cfg(CONFIG_RUST_PID_ASSOCIATION)]
mod pid_association;
#[cfg(CONFIG_RUST_PID_LIFECYCLE)]
mod pid_lifecycle;
pub mod pid_namespace;
#[cfg(CONFIG_RUST_PID_NAMESPACE_STATE)]
pub(crate) mod pid_namespace_state;
#[cfg(CONFIG_RUST_PID_NUMBER)]
mod pid_number;
pub mod platform;
#[cfg(CONFIG_RUST_PLIST)]
mod plist;
pub mod prelude;
#[cfg(CONFIG_RUST_PREPARE_SIGNAL)]
mod prepare_signal;
pub mod print;
pub mod processor;
pub mod ptr;
#[cfg(CONFIG_RUST_PWM_ABSTRACTIONS)]
pub mod pwm;
pub mod rbtree;
#[cfg(CONFIG_RUST_RCUWAIT)]
mod rcuwait;
#[cfg(CONFIG_RUST_REFCOUNT)]
mod refcount_core;
pub mod regulator;
pub mod revocable;
#[cfg(CONFIG_RUST_ROUTE_NEIGH_LIFECYCLE)]
mod route_neigh_lifecycle;
#[cfg(CONFIG_RUST_ROUTE_NEIGHBOUR_STATE)]
mod route_neighbour_state;
#[cfg(CONFIG_RUST_IPV4_ROUTE_LOOKUP_STATE)]
mod ipv4_route_lookup_state;
#[cfg(CONFIG_RUST_IPV6_ROUTE_LOOKUP_STATE)]
mod ipv6_route_lookup_state;
#[cfg(CONFIG_RUST_GRO_AGGREGATE_STATE)]
mod gro_aggregate_state;
#[cfg(CONFIG_RUST_GSO_SEGMENT_STATE)]
mod gso_segment_state;
#[cfg(CONFIG_RUST_RWLOCK)]
mod rwlock_core;
#[cfg(CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE)]
mod qspinlock_state;
#[cfg(CONFIG_RUST_OSQ_WAIT_QUEUE_STATE)]
mod osq_lock_state;
#[cfg(CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE)]
mod rtmutex_pi_chain_state;
#[cfg(CONFIG_RUST_RWSEM)]
mod rwsem_core;
#[cfg(CONFIG_RUST_RWSEM_WAKE_STATE)]
mod rwsem_wake_state;
#[cfg(CONFIG_RUST_SCHED_WAKE_NOHZ_CPU_STATE)]
mod sched_wake_nohz_cpu_state;
#[cfg(CONFIG_RUST_PERCPU_RWSEM_STATE)]
mod percpu_rwsem_state;
#[cfg(CONFIG_RUST_STOP_MACHINE_STATE)]
mod stop_machine_state;
pub mod safety;
pub mod scatterlist;
#[cfg(any(
    CONFIG_RUST_SCHED_WAKE_STATE,
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_RESCHED_CPU,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_SELECT_TASK_RQ,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_BLOCK_TASK,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_RQ_OPS,
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
mod sched_core;
#[cfg(CONFIG_RUST_SCHED_DL_ADMIT_PICK)]
mod sched_dl;
#[cfg(CONFIG_RUST_SCHED_FAIR_PICK)]
mod sched_fair_pick;
#[cfg(CONFIG_RUST_SCHED_FAIR_DEQUEUE)]
mod sched_fair_dequeue;
#[cfg(CONFIG_RUST_SCHED_FAIR_ENQUEUE)]
mod sched_fair_enqueue;
#[cfg(CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE)]
mod sched_fair_entity;
#[cfg(CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING)]
mod sched_fair_runtime;
#[cfg(CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE)]
mod sched_cfs_bandwidth;
#[cfg(CONFIG_RUST_SCHED_AUTOGROUP_STATE)]
mod sched_autogroup;
#[cfg(CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE)]
mod sched_priority_change;
#[cfg(CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE)]
mod sched_affinity_change;
#[cfg(CONFIG_RUST_SCHED_PROXY_EXEC_STATE)]
mod sched_proxy_exec_state;
#[cfg(CONFIG_RUST_SCHED_WAIT_STATISTICS_STATE)]
mod sched_wait_statistics_state;
#[cfg(CONFIG_RUST_SCHED_RT_SYSCTL_STATE)]
mod sched_rt_sysctl_state;
#[cfg(CONFIG_RUST_SCHED_PELT_STATE)]
mod sched_pelt_state;
#[cfg(CONFIG_RUST_SCHED_IDLE_STATE)]
mod sched_idle_state;
#[cfg(CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE)]
mod sched_dl_bandwidth_state;
#[cfg(CONFIG_RUST_SCHED_NUMA_BALANCE_STATE)]
mod sched_numa_balance_state;
#[cfg(CONFIG_RUST_SCHED_PSI_STATE)]
mod sched_psi_state;
#[cfg(CONFIG_RUST_SCHED_STOP_STATE)]
mod sched_stop_state;
#[cfg(CONFIG_RUST_SCHED_RT_GROUP_STATE)]
mod sched_rt_group;
#[cfg(CONFIG_RUST_SCHED_UCLAMP_STATE)]
mod sched_uclamp;
#[cfg(CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING)]
mod sched_fair_idle;
#[cfg(CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE)]
mod sched_fair_wake;
#[cfg(CONFIG_RUST_SCHED_FAIR_TASK_TICK)]
mod sched_fair_tick;
#[cfg(CONFIG_RUST_SCHED_RT_PLACE_PICK)]
mod sched_rt;
#[cfg(CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE)]
mod sched_rt_dl;
#[cfg(CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE)]
mod sched_rq_lock;
#[cfg(CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE)]
mod sched_load;
#[cfg(CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE)]
mod sched_hotplug;
#[cfg(CONFIG_RUST_SCHED_LOAD_BALANCE)]
mod sched_load_balance;
#[cfg(CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE)]
mod sched_wake_proxy;
#[cfg(CONFIG_RUST_SCHED_TASK_MIGRATION_AFFINITY)]
mod sched_task_migration;
pub mod security;
#[cfg(CONFIG_RUST_SEMAPHORE)]
mod semaphore_core;
#[cfg(CONFIG_RUST_SEND_SIGNAL)]
mod send_signal;
pub mod seq_file;
#[cfg(CONFIG_RUST_SERIAL_DEV_BUS_ABSTRACTIONS)]
pub mod serdev;
#[cfg(CONFIG_RUST_SIGNAL_CONTROL_STATE)]
mod signal_control_state;
#[cfg(CONFIG_RUST_SIGNAL_DEQUEUE)]
mod signal_dequeue;
#[cfg(CONFIG_RUST_SIGNAL_PENDING_RECALC)]
mod signal_pending_recalc;
#[cfg(CONFIG_RUST_SIGNAL_QUEUE_STATE)]
mod signal_queue_state;
#[cfg(CONFIG_RUST_SIGNAL_RETARGET)]
mod signal_retarget;
#[cfg(CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE)]
mod signal_task_freezer;
#[cfg(CONFIG_RUST_SIGNAL_STRUCT_COPY)]
mod signal_struct_copy;
#[cfg(CONFIG_RUST_SIGNAL_WAKE_SELECT)]
mod signal_wake_select;
#[cfg(CONFIG_RUST_SIGNAL_WAKE_STATE)]
mod signal_wake_state;
pub mod sizes;
#[cfg(CONFIG_RUST_SKB_LIFECYCLE)]
mod skb_lifecycle;
#[cfg(CONFIG_RUST_SKB_CLONE_FRAGMENT)]
mod skb_clone_fragment;
#[cfg(CONFIG_RUST_SKB_FRAGMENT_LIFECYCLE)]
mod skb_fragment_lifecycle;
#[cfg(CONFIG_RUST_TCP_OUTPUT_TRANSITION)]
mod tcp_output_transition;
#[cfg(CONFIG_RUST_TCP_CLOSE_TIMERS)]
mod tcp_close_timers;
#[cfg(CONFIG_RUST_TCP_LOSS_RECOVERY_STATE)]
mod tcp_loss_recovery_state;
#[cfg(CONFIG_RUST_TCP_RETRANSMIT_PATH)]
mod tcp_retransmit_path;
#[cfg(CONFIG_RUST_TCP_SEND_STATE)]
mod tcp_send_state;
#[cfg(CONFIG_RUST_TCP_WRITE_QUEUE_STATE)]
mod tcp_write_queue_state;
#[cfg(CONFIG_RUST_SLAB_CACHE_LIFECYCLE)]
mod slab_cache_lifecycle;
#[cfg(CONFIG_RUST_SLAB_CACHE_SHRINK_STATE)]
mod slab_cache_shrink_state;
#[cfg(CONFIG_RUST_SLAB_OBJECT_ALLOC)]
mod slab_object_alloc;
#[cfg(CONFIG_RUST_SLAB_OBJECT_FREE)]
mod slab_object_free;
#[cfg(CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE)]
mod slab_object_layout_state;
#[cfg(CONFIG_RUST_SLAB_SHEAF_STATE)]
mod slab_sheaf_state;
#[cfg(CONFIG_SOC_BUS)]
pub mod soc;
#[cfg(CONFIG_RUST_SOCKET_LIFECYCLE)]
mod socket_lifecycle;
#[cfg(CONFIG_RUST_SOCKET_BIND_CONNECT)]
mod socket_bind_connect;
#[cfg(CONFIG_RUST_SOCKET_LISTEN_ACCEPT)]
mod socket_listen_accept;
#[cfg(CONFIG_RUST_SOCKET_SENDMSG_RECVMSG)]
mod socket_sendmsg_recvmsg;
#[cfg(CONFIG_RUST_SOCKET_OPTION_STATE)]
mod socket_option_state;
#[cfg(CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE)]
mod socket_transport_owner_state;
#[doc(hidden)]
pub mod std_vendor;
pub mod str;
#[cfg(CONFIG_RUST_TCP_OPTION_CONGESTION_STATE)]
mod tcp_option_congestion_state;
#[cfg(CONFIG_RUST_SUPERBLOCK_LIFECYCLE)]
mod superblock_lifecycle;
#[cfg(CONFIG_RUST_SUPERBLOCK_SYNC_STATE)]
mod superblock_sync_state;
#[cfg(CONFIG_RUST_SWAIT)]
mod swait_core;
#[cfg(CONFIG_RUST_SWAP_SLOT_STATE)]
mod swap_slot_state;
#[cfg(CONFIG_RUST_SYSFS_ATTRIBUTE_STATE)]
mod sysfs_attribute_state;
pub mod sync;
pub mod task;
#[cfg(CONFIG_RUST_TASK_EXIT_NOTIFY)]
mod task_exit_notify;
#[cfg(CONFIG_RUST_TASK_GROUP_EXIT_SYNC)]
mod task_group_exit_sync;
#[cfg(CONFIG_RUST_TASK_RELEASE)]
mod task_release;
#[cfg(CONFIG_RUST_TASK_TEARDOWN)]
mod task_teardown;
#[cfg(CONFIG_RUST_TASK_WORK)]
mod task_work;
#[cfg(CONFIG_RUST_TCP_CONNECTION_CORE)]
mod tcp_connection;
#[cfg(CONFIG_RUST_TCP_ESTABLISHED_INPUT)]
mod tcp_established_input;
#[cfg(CONFIG_RUST_TCP_STATE_INPUT)]
mod tcp_state_input;
#[cfg(CONFIG_RUST_TCP_V4_RECEIVE_ENTRY)]
mod tcp_v4_receive;
pub mod time;
#[cfg(CONFIG_RUST_TIMERQUEUE)]
mod timerqueue_core;
#[cfg(CONFIG_RUST_TIMER_WHEEL)]
mod timer_wheel;
#[cfg(CONFIG_RUST_TRUNCATE_METADATA)]
mod truncate_metadata;
pub mod tracepoint;
pub mod transmute;
pub mod types;
pub mod uaccess;
#[cfg(CONFIG_RUST_UDP_CORE)]
mod udp_core;
#[cfg(CONFIG_RUST_UDP_RECEIVE_STATE)]
mod udp_receive_state;
#[cfg(CONFIG_RUST_UDP_SEND_STATE)]
mod udp_send_state;
#[cfg(CONFIG_USB = "y")]
pub mod usb;
#[cfg(CONFIG_RUST_UNMOUNT_PROPAGATION)]
mod unmount_propagation;
#[cfg(CONFIG_RUST_VFS_IO)]
mod vfs_io;
#[cfg(CONFIG_RUST_VFSMOUNT_LIFECYCLE)]
mod vfsmount_lifecycle;
#[cfg(CONFIG_RUST_VMA_COPY)]
mod vma_copy;
#[cfg(CONFIG_RUST_VMA_EXPAND)]
mod vma_expand;
#[cfg(CONFIG_RUST_VMA_MERGE_COMMIT)]
mod vma_merge_commit;
#[cfg(CONFIG_RUST_VMA_MERGE_COMPAT)]
mod vma_merge_compat;
#[cfg(CONFIG_RUST_VMA_MERGE_EXISTING)]
mod vma_merge_existing;
#[cfg(CONFIG_RUST_VMA_MERGE_NEW_RANGE)]
mod vma_merge_new_range;
#[cfg(CONFIG_RUST_VMA_MODIFY)]
mod vma_modify;
#[cfg(CONFIG_RUST_VMA_MODIFY_STATE)]
mod vma_modify_state;
#[cfg(CONFIG_RUST_VMA_MUNMAP_COMPLETE)]
mod vma_munmap_complete;
#[cfg(CONFIG_RUST_VMA_MUNMAP_GATHER)]
mod vma_munmap_gather;
#[cfg(CONFIG_RUST_VMA_PREPARE_COMPLETE)]
mod vma_prepare_complete;
#[cfg(CONFIG_RUST_VMA_REGION_TEARDOWN)]
mod vma_region_teardown;
#[cfg(CONFIG_RUST_VMA_SHRINK)]
mod vma_shrink;
#[cfg(CONFIG_RUST_VMA_SPLIT)]
mod vma_split;
#[cfg(CONFIG_RUST_VMA_STATE)]
mod vma_state;
#[cfg(CONFIG_RUST_VMA_UNMAP)]
mod vma_unmap;
#[cfg(CONFIG_RUST_VMALLOC_AREA_LIFECYCLE)]
mod vmalloc_area_lifecycle;
#[cfg(CONFIG_RUST_VMALLOC_AREA_STATE)]
mod vmalloc_area_state;
#[cfg(CONFIG_RUST_VMALLOC_SPACE_STATE)]
mod vmalloc_space_state;
#[cfg(CONFIG_RUST_WAIT_BIT)]
mod wait_bit_core;
#[cfg(CONFIG_RUST_WAITQUEUE)]
mod waitqueue_core;
pub mod workqueue;
pub mod xarray;
#[cfg(CONFIG_RUST_XARRAY_ALLOC)]
mod xarray_alloc;
#[cfg(CONFIG_RUST_XARRAY_CREATE)]
mod xarray_create;
#[cfg(CONFIG_RUST_XARRAY_CREATE_RANGE)]
mod xarray_create_range;
#[cfg(CONFIG_RUST_XARRAY_DELETE_NODE)]
mod xarray_delete_node;
#[cfg(CONFIG_RUST_XARRAY_DESTROY)]
mod xarray_destroy;
#[cfg(CONFIG_RUST_XARRAY_ENTRY_STATE)]
mod xarray_entry_state;
#[cfg(CONFIG_RUST_XARRAY_EXPAND)]
mod xarray_expand;
#[cfg(CONFIG_RUST_XARRAY_FIND)]
mod xarray_find;
#[cfg(CONFIG_RUST_XARRAY_FIND_CONFLICT)]
mod xarray_find_conflict;
#[cfg(CONFIG_RUST_XARRAY_FIND_MARKED)]
mod xarray_find_marked;
#[cfg(CONFIG_RUST_XARRAY_FREE_NODES)]
mod xarray_free_nodes;
#[cfg(CONFIG_RUST_XARRAY_LOAD)]
mod xarray_load;
#[cfg(CONFIG_RUST_XARRAY_MARKS)]
mod xarray_marks;
#[cfg(CONFIG_RUST_XARRAY_NEXT_PREV)]
mod xarray_next_prev;
#[cfg(CONFIG_RUST_XARRAY_NOMEM)]
mod xarray_nomem;
#[cfg(CONFIG_RUST_XARRAY_PAUSE)]
mod xarray_pause;
#[cfg(CONFIG_RUST_XARRAY_RANGE_STORE)]
mod xarray_range_store;
#[cfg(CONFIG_RUST_XARRAY_SPLIT)]
mod xarray_split;
#[cfg(CONFIG_RUST_XARRAY_SQUASH_MARKS)]
mod xarray_squash;
#[cfg(CONFIG_RUST_XARRAY_STORE)]
mod xarray_store;
#[cfg(CONFIG_RUST_ZONE_WATERMARK_STATE)]
mod zone_watermark_state;

#[doc(hidden)]
pub use bindings;
pub use macros;
pub use module::{
    InPlaceModule,
    Module,
    ModuleMetadata,
    ThisModule, //
};
pub use uapi;

/// Prefix to appear before log messages printed from within the `kernel` crate.
const __LOG_PREFIX: &[u8] = b"rust_kernel\0";

/// Dummy module type for `#[vtable]` `impl` blocks within the `kernel` crate (e.g. KUnit tests).
// The `allow` is needed since it may be unused (e.g. KUnit tests may be disabled).
#[allow(dead_code)]
struct LocalModule;

impl ModuleMetadata for LocalModule {
    const NAME: &'static str::CStr = c"rust_kernel";

    const THIS_MODULE: ThisModule = {
        // SAFETY: `try_module_get`/`module_put` handle null module pointers gracefully.
        unsafe { ThisModule::from_ptr(core::ptr::null_mut()) }
    };
}

#[cfg(not(testlib))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    pr_emerg!("{}\n", info);
    // SAFETY: FFI call.
    unsafe { bindings::BUG() };
}

/// Produces a pointer to an object from a pointer to one of its fields.
///
/// If you encounter a type mismatch due to the [`Opaque`] type, then use [`Opaque::cast_into`] or
/// [`Opaque::cast_from`] to resolve the mismatch.
///
/// [`Opaque`]: crate::types::Opaque
/// [`Opaque::cast_into`]: crate::types::Opaque::cast_into
/// [`Opaque::cast_from`]: crate::types::Opaque::cast_from
///
/// # Safety
///
/// The pointer passed to this macro, and the pointer returned by this macro, must both be in
/// bounds of the same allocation.
///
/// # Examples
///
/// ```
/// # use kernel::container_of;
/// struct Test {
///     a: u64,
///     b: u32,
/// }
///
/// let test = Test { a: 10, b: 20 };
/// let b_ptr: *const _ = &test.b;
/// // SAFETY: The pointer points at the `b` field of a `Test`, so the resulting pointer will be
/// // in-bounds of the same allocation as `b_ptr`.
/// let test_alias = unsafe { container_of!(b_ptr, Test, b) };
/// assert!(core::ptr::eq(&test, test_alias));
/// ```
#[macro_export]
macro_rules! container_of {
    ($field_ptr:expr, $Container:ty, $($fields:tt)*) => {{
        let offset: usize = ::core::mem::offset_of!($Container, $($fields)*);
        let field_ptr = $field_ptr;
        let container_ptr = field_ptr.byte_sub(offset).cast::<$Container>();
        $crate::assert_same_type(field_ptr, (&raw const (*container_ptr).$($fields)*).cast_mut());
        container_ptr
    }}
}

/// Helper for [`container_of!`].
#[doc(hidden)]
pub fn assert_same_type<T>(_: T, _: T) {}

/// Helper for `.rs.S` files.
#[doc(hidden)]
#[macro_export]
macro_rules! concat_literals {
    ($( $asm:literal )* ) => {
        ::core::concat!($($asm),*)
    };
}

/// Wrapper around `asm!` configured for use in the kernel.
///
/// Uses a semicolon to avoid parsing ambiguities, even though this does not match native `asm!`
/// syntax.
// For x86, `asm!` uses intel syntax by default, but we want to use at&t syntax in the kernel.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[macro_export]
macro_rules! asm {
    ($($asm:expr),* ; $($rest:tt)*) => {
        ::core::arch::asm!( $($asm)*, options(att_syntax), $($rest)* )
    };
}

/// Wrapper around `asm!` configured for use in the kernel.
///
/// Uses a semicolon to avoid parsing ambiguities, even though this does not match native `asm!`
/// syntax.
// For non-x86 arches we just pass through to `asm!`.
#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
#[macro_export]
macro_rules! asm {
    ($($asm:expr),* ; $($rest:tt)*) => {
        ::core::arch::asm!( $($asm)*, $($rest)* )
    };
}

/// Gets the C string file name of a [`Location`].
///
/// If `Location::file_as_c_str()` is not available, returns a string that warns about it.
///
/// [`Location`]: core::panic::Location
///
/// # Examples
///
/// ```
/// # use kernel::file_from_location;
///
/// #[track_caller]
/// fn foo() {
///     let caller = core::panic::Location::caller();
///
///     // Output:
///     // - A path like "rust/kernel/example.rs" if `file_as_c_str()` is available.
///     // - "<Location::file_as_c_str() not supported>" otherwise.
///     let caller_file = file_from_location(caller);
///
///     // Prints out the message with caller's file name.
///     pr_info!("foo() called in file {caller_file:?}\n");
///
///     # if cfg!(CONFIG_RUSTC_HAS_FILE_WITH_NUL) {
///     #     assert_eq!(Ok(caller.file()), caller_file.to_str());
///     # }
/// }
///
/// # foo();
/// ```
#[inline]
pub fn file_from_location<'a>(loc: &'a core::panic::Location<'a>) -> &'a core::ffi::CStr {
    #[cfg(CONFIG_RUSTC_HAS_FILE_AS_C_STR)]
    {
        loc.file_as_c_str()
    }

    #[cfg(all(CONFIG_RUSTC_HAS_FILE_WITH_NUL, not(CONFIG_RUSTC_HAS_FILE_AS_C_STR)))]
    {
        loc.file_with_nul()
    }

    #[cfg(not(CONFIG_RUSTC_HAS_FILE_WITH_NUL))]
    {
        let _ = loc;
        c"<Location::file_as_c_str() not supported>"
    }
}
