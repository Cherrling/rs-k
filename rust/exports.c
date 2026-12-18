// SPDX-License-Identifier: GPL-2.0
/*
 * A hack to export Rust symbols for loadable modules without having to redo
 * the entire `include/linux/export.h` logic in Rust.
 *
 * This requires Rust's new/future `v0` mangling scheme because the default one
 * ("legacy") uses invalid characters for C identifiers (thus we cannot use the
 * `EXPORT_SYMBOL_*` macros).
 *
 * All symbols are exported as GPL-only to guarantee no GPL-only feature is
 * accidentally exposed.
 */

#include <linux/export.h>

#ifdef CONFIG_RUST_MM_LIFETIME_STATE
#include <linux/mm-lifetime-state-rust.h>
#endif

#ifdef CONFIG_RUST_VMA_STATE
#include <linux/vma-state-rust.h>
#endif

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE
#include <linux/folio-page-cache-state-rust.h>
#endif

#define EXPORT_SYMBOL_RUST_GPL(sym) extern int sym; EXPORT_SYMBOL_GPL(sym)
#define DEFINE_RUST_EXPORTED(sym) extern int sym

#include "exports_core_generated.h"
#include "exports_bindings_generated.h"
#include "exports_kernel_generated.h"

#ifndef CONFIG_RUST_INLINE_HELPERS
#include "exports_helpers_generated.h"
#endif

#ifdef CONFIG_RUST_TIMEKEEPING_READ_STATE
#include <linux/timekeeping-read-exports.h>

EXPORT_SYMBOL_RUST_GPL(ktime_get_mono_fast_ns);
EXPORT_SYMBOL_RUST_GPL(ktime_get_raw_fast_ns);
EXPORT_SYMBOL_RUST_GPL(ktime_get_boot_fast_ns);
EXPORT_SYMBOL_RUST_GPL(ktime_get_tai_fast_ns);
EXPORT_SYMBOL_RUST_GPL(ktime_get_real_fast_ns);

_EXPORT_SYMBOL(ktime_get_real_ts64, "");
_EXPORT_SYMBOL(ktime_get_raw_ts64, "");
_EXPORT_SYMBOL(ktime_get_coarse_real_ts64, "");
_EXPORT_SYMBOL(ktime_get_coarse_ts64, "");

#endif /* CONFIG_RUST_TIMEKEEPING_READ_STATE */

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE
#include <linux/timekeeping-write-exports.h>

_EXPORT_SYMBOL(do_settimeofday64, "");
#endif /* CONFIG_RUST_TIMEKEEPING_WRITE_STATE */

#ifdef CONFIG_RUST_UDP_SEND_STATE
#include <linux/udp-send-exports.h>

_EXPORT_SYMBOL(udp4_hwcsum, "GPL");
_EXPORT_SYMBOL(udp_set_csum, "");

#endif /* CONFIG_RUST_UDP_SEND_STATE */

#ifdef CONFIG_RUST_MM_LIFETIME_STATE

_EXPORT_SYMBOL(mm_flags_test, "");
_EXPORT_SYMBOL(mm_flags_test_and_set, "");
_EXPORT_SYMBOL(mm_flags_test_and_clear, "");
_EXPORT_SYMBOL(mm_flags_set, "");
_EXPORT_SYMBOL(mm_flags_clear, "");
_EXPORT_SYMBOL(mm_flags_clear_all, "");

#endif /* CONFIG_RUST_MM_LIFETIME_STATE */

#ifdef CONFIG_RUST_VMA_STATE

_EXPORT_SYMBOL(vma_init, "");
_EXPORT_SYMBOL(vm_flags_init, "");
_EXPORT_SYMBOL(vm_flags_reset, "");
_EXPORT_SYMBOL(vma_flags_reset_once, "");
_EXPORT_SYMBOL(vm_flags_set, "");
_EXPORT_SYMBOL(vm_flags_clear, "");
_EXPORT_SYMBOL(__vm_flags_mod, "");
_EXPORT_SYMBOL(vm_flags_mod, "");

#endif /* CONFIG_RUST_VMA_STATE */

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE

_EXPORT_SYMBOL(folio_flush_mapping, "");
_EXPORT_SYMBOL(folio_inode, "");
_EXPORT_SYMBOL(mapping_large_folio_support, "");
_EXPORT_SYMBOL(mapping_pmd_folio_support, "");
_EXPORT_SYMBOL(mapping_max_folio_size, "");

#endif /* CONFIG_RUST_FOLIO_PAGE_CACHE_STATE */

#ifdef CONFIG_RUST_IPV6_TRANSPORT_STATE

struct inet6_protocol;
struct net_offload;

int inet6_add_protocol(const struct inet6_protocol *prot,
		       unsigned char protocol);
EXPORT_SYMBOL(inet6_add_protocol);
int inet6_del_protocol(const struct inet6_protocol *prot,
		       unsigned char protocol);
EXPORT_SYMBOL(inet6_del_protocol);
int inet6_add_offload(const struct net_offload *prot, unsigned char protocol);
EXPORT_SYMBOL(inet6_add_offload);
int inet6_del_offload(const struct net_offload *prot, unsigned char protocol);
EXPORT_SYMBOL(inet6_del_offload);

#endif /* CONFIG_RUST_IPV6_TRANSPORT_STATE */

#ifdef CONFIG_RUST_NETFILTER_HOOK_STATE

struct net;
struct nf_hook_ops;

int nf_register_net_hook(struct net *net, const struct nf_hook_ops *reg);
EXPORT_SYMBOL(nf_register_net_hook);
void nf_unregister_net_hook(struct net *net, const struct nf_hook_ops *reg);
EXPORT_SYMBOL(nf_unregister_net_hook);
int nf_register_net_hooks(struct net *net, const struct nf_hook_ops *reg,
			  unsigned int n);
EXPORT_SYMBOL(nf_register_net_hooks);
void nf_unregister_net_hooks(struct net *net, const struct nf_hook_ops *reg,
			     unsigned int n);
EXPORT_SYMBOL(nf_unregister_net_hooks);

#endif /* CONFIG_RUST_NETFILTER_HOOK_STATE */

#ifdef CONFIG_RUST_NETLINK_MESSAGE_STATE

DEFINE_RUST_EXPORTED(__nlmsg_put);
EXPORT_SYMBOL(__nlmsg_put);
DEFINE_RUST_EXPORTED(netlink_ack);
EXPORT_SYMBOL(netlink_ack);
DEFINE_RUST_EXPORTED(netlink_rcv_skb);
EXPORT_SYMBOL(netlink_rcv_skb);
DEFINE_RUST_EXPORTED(nlmsg_notify);
EXPORT_SYMBOL(nlmsg_notify);

#endif /* CONFIG_RUST_NETLINK_MESSAGE_STATE */

#ifdef CONFIG_RUST_XDP_ACTION_STATE

DEFINE_RUST_EXPORTED(do_xdp_generic);
EXPORT_SYMBOL_RUST_GPL(do_xdp_generic);

#endif /* CONFIG_RUST_XDP_ACTION_STATE */

#ifdef CONFIG_RUST_TRACEPOINT_STATE

DEFINE_RUST_EXPORTED(tracepoint_probe_register_prio_may_exist);
EXPORT_SYMBOL_RUST_GPL(tracepoint_probe_register_prio_may_exist);
DEFINE_RUST_EXPORTED(tracepoint_probe_register_prio);
EXPORT_SYMBOL_RUST_GPL(tracepoint_probe_register_prio);
DEFINE_RUST_EXPORTED(tracepoint_probe_register);
EXPORT_SYMBOL_RUST_GPL(tracepoint_probe_register);
DEFINE_RUST_EXPORTED(tracepoint_probe_unregister);
EXPORT_SYMBOL_RUST_GPL(tracepoint_probe_unregister);
DEFINE_RUST_EXPORTED(for_each_kernel_tracepoint);
EXPORT_SYMBOL_RUST_GPL(for_each_kernel_tracepoint);

#endif /* CONFIG_RUST_TRACEPOINT_STATE */

#ifdef CONFIG_RUST_PERF_EVENT_STATE

DEFINE_RUST_EXPORTED(perf_event_disable);
EXPORT_SYMBOL_RUST_GPL(perf_event_disable);
DEFINE_RUST_EXPORTED(perf_event_enable);
EXPORT_SYMBOL_RUST_GPL(perf_event_enable);
DEFINE_RUST_EXPORTED(perf_event_refresh);
EXPORT_SYMBOL_RUST_GPL(perf_event_refresh);
DEFINE_RUST_EXPORTED(perf_event_pause);
EXPORT_SYMBOL_RUST_GPL(perf_event_pause);
DEFINE_RUST_EXPORTED(perf_event_read_value);
EXPORT_SYMBOL_RUST_GPL(perf_event_read_value);
DEFINE_RUST_EXPORTED(perf_event_addr_filters_sync);
EXPORT_SYMBOL_RUST_GPL(perf_event_addr_filters_sync);

#endif /* CONFIG_RUST_PERF_EVENT_STATE */

// For modules using `rust/build_error.rs`.
#ifdef CONFIG_RUST_BUILD_ASSERT_ALLOW
EXPORT_SYMBOL_RUST_GPL(rust_build_error);
#endif
