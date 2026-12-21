// SPDX-License-Identifier: GPL-2.0
/*
 * Non-trivial C macros cannot be used in Rust. Similarly, inlined C functions
 * cannot be called either. This file explicitly creates functions ("helpers")
 * that wrap those so that they can be called from Rust.
 *
 * Sorted alphabetically.
 */

#include <linux/compiler_types.h>

#ifdef __BINDGEN__
// Omit `inline` for bindgen as it ignores inline functions.
#define __rust_helper
#else
// The helper functions are all inline functions.
//
// We use `__always_inline` here to bypass LLVM inlining checks, in case the
// helpers are inlined directly into Rust CGUs.
//
// The LLVM inlining checks are false positives:
// * LLVM doesn't want to inline functions compiled with
//   `-fno-delete-null-pointer-checks` with code compiled without.
//   The C CGUs all have this enabled and Rust CGUs don't. Inlining is okay
//   since this is one of the hardening features that does not change the ABI,
//   and we shouldn't have null pointer dereferences in these helpers.
// * LLVM doesn't want to inline functions with different list of builtins. C
//   side has `-fno-builtin-wcslen`; `wcslen` is not a Rust builtin, so they
//   should be compatible, but LLVM does not perform inlining due to attributes
//   mismatch.
// * clang and Rust doesn't have the exact target string. Clang generates
//   `+cmov,+cx8,+fxsr` but Rust doesn't enable them (in fact, Rust will
//   complain if `-Ctarget-feature=+cmov,+cx8,+fxsr` is used). x86-64 always
//   enable these features, so they are in fact the same target string, but
//   LLVM doesn't understand this and so inlining is inhibited. This can be
//   bypassed with `--ignore-tti-inline-compatible`, but this is a hidden
//   option.
#define __rust_helper __always_inline
#endif

#include "atomic.c"
#include "atomic_ext.c"
#include "auxiliary.c"
#include "barrier.c"
#include "binder.c"
#ifdef CONFIG_RUST_BIO_REQUEST_STATE
#include "bio_request_state.c"
#endif
#include "bitmap.c"
#include "bitops.c"
#include "blk.c"
#include "bug.c"
#include "build_assert.c"
#include "build_bug.c"
#include "clk.c"
#include "complete_signal.c"
#include "completion.c"
#include "cpu.c"
#include "cpufreq.c"
#include "cpumask.c"
#include "cred.c"
#ifdef CONFIG_RUST_CGROUP_TASK_MIGRATION_STATE
#include "cgroup_task_migration.c"
#endif
#ifdef CONFIG_RUST_CGROUP_RELEASE_STATE
#include "cgroup_release.c"
#endif
#ifdef CONFIG_RUST_CPU_HOTPLUG_STATE
#include "cpu_hotplug_state.c"
#endif
#include "device.c"
#include "dma.c"
#ifdef CONFIG_DMA_SHARED_BUFFER
#include "dma-resv.c"
#endif
#include "drm.c"
#include "drm_gpuvm.c"
#include "err.c"
#ifdef CONFIG_RUST_FD_FILE_RCU_STATE
#include "fd_file_rcu.c"
#endif
#include "fs.c"
#include "fwctl.c"
#ifdef CONFIG_RUST_GENRADIX
#include "genradix.c"
#endif
#include "gpu.c"
#include "interrupt.c"
#include "io.c"
#include "irq.c"
#ifdef CONFIG_RUST_ITIMER
#include "itimer.c"
#endif
#include "jump_label.c"
#ifdef CONFIG_RUST_KLIST
#include "klist.c"
#endif
#include "kunit.c"
#include "list.c"
#ifdef CONFIG_RUST_LIST_LRU
#include "list_lru.c"
#include "list_lru_memcg_state.c"
#endif
#ifdef CONFIG_RUST_LOCKREF
#include "lockref.c"
#endif
#include "maple_tree.c"
#include "mm.c"
#include "mutex.c"
#include "net/genetlink.c"
#include "of.c"
#include "page.c"
#include "pci.c"
#include "pid.c"
#include "pid_allocation.c"
#include "pid_association.c"
#include "pid_number.c"
#include "pid_namespace.c"
#include "platform.c"
#include "poll.c"
#include "processor.c"
#include "property.c"
#include "pwm.c"
#include "rbtree.c"
#include "rcu.c"
#include "refcount.c"
#include "regulator.c"
#ifdef CONFIG_RUST_ROUTE_NEIGHBOUR_STATE
#include "route_neighbour_state.c"
#endif
#ifdef CONFIG_RUST_RCUWAIT
#include "rcuwait.c"
#endif
#include "scatterlist.c"
#include "security.c"
#include "serdev.c"
#ifdef CONFIG_RUST_SEND_SIGNAL
#include "send_signal.c"
#endif
#ifdef CONFIG_RUST_SIGNAL_CONTROL_STATE
#include "signal_control.c"
#endif
#ifdef CONFIG_RUST_PREPARE_SIGNAL
#include "prepare_signal.c"
#endif
#ifdef CONFIG_RUST_SIGNAL_DEQUEUE
#include "signal_dequeue.c"
#endif
#ifdef CONFIG_RUST_SIGNAL_PENDING_RECALC
#include "signal_pending_recalc.c"
#endif
#ifdef CONFIG_RUST_EXIT_SIGNALS
#include "signal_exit.c"
#endif
#include "signal.c"
#include "signal_retarget.c"
#ifdef CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE
#include "signal_task_freezer.c"
#endif
#include "signal_wake_state.c"
#include "slab.c"
#ifdef CONFIG_RUST_SOCKET_TRANSPORT_OWNER_STATE
#include "socket_transport_owner_state.c"
#endif
#ifdef CONFIG_RUST_TCP_OPTION_CONGESTION_STATE
#include "tcp_option_congestion_state.c"
#endif
#include "spinlock.c"
#include "string.c"
#include "srcu.c"
#include "sync.c"
#include "task.c"
#include "task_exit_notify.c"
#ifdef CONFIG_RUST_TASK_FORK_CONTROL
#include "task_fork.c"
#endif
#include "task_group_exit_sync.c"
#include "task_release.c"
#include "time.c"
#include "uaccess.c"
#include "usb.c"
#include "vmalloc.c"
#include "wait.c"
#include "workqueue.c"
#include "xarray.c"
