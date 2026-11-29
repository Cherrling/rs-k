/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust page-pool lifecycle.
 */

#ifndef _LINUX_PAGE_POOL_LIFECYCLE_RUST_H
#define _LINUX_PAGE_POOL_LIFECYCLE_RUST_H

#include <linux/dma-direction.h>
#include <linux/gfp_types.h>
#include <linux/types.h>
#include <net/page_pool/types.h>
#include <net/xdp.h>

struct delayed_work;
struct device;
struct napi_struct;
struct net_iov;
struct page;
struct page_pool_params;
struct work_struct;
struct xdp_mem_info;

#define RUST_PAGE_POOL_FLAG_DMA_MAP			PP_FLAG_DMA_MAP
#define RUST_PAGE_POOL_FLAG_DMA_SYNC_DEV		PP_FLAG_DMA_SYNC_DEV
#define RUST_PAGE_POOL_FLAG_SYSTEM_POOL			PP_FLAG_SYSTEM_POOL
#define RUST_PAGE_POOL_FLAG_ALLOW_UNREADABLE_NETMEM	\
	PP_FLAG_ALLOW_UNREADABLE_NETMEM
#define RUST_PAGE_POOL_FLAG_ALL			PP_FLAG_ALL

#define RUST_PAGE_POOL_DMA_FROM_DEVICE			DMA_FROM_DEVICE
#define RUST_PAGE_POOL_DMA_BIDIRECTIONAL		DMA_BIDIRECTIONAL

#define RUST_PAGE_POOL_ALLOC_CACHE_REFILL		PP_ALLOC_CACHE_REFILL
#define RUST_PAGE_POOL_ALLOC_CACHE_SIZE			PP_ALLOC_CACHE_SIZE
#define RUST_PAGE_POOL_MAX_RING_SIZE			16384U
#define RUST_PAGE_POOL_MAX_PAGE_ORDER			MAX_PAGE_ORDER
#define RUST_PAGE_POOL_BIAS_MAX				(LONG_MAX >> 1)
#define RUST_PAGE_POOL_BULK				XDP_BULK_QUEUE_SIZE

#define RUST_PAGE_POOL_ALLOC_STAT_FAST			1
#define RUST_PAGE_POOL_ALLOC_STAT_SLOW			2
#define RUST_PAGE_POOL_ALLOC_STAT_SLOW_HIGH_ORDER	3
#define RUST_PAGE_POOL_ALLOC_STAT_EMPTY			4
#define RUST_PAGE_POOL_ALLOC_STAT_REFILL		5
#define RUST_PAGE_POOL_ALLOC_STAT_WAIVE			6

#define RUST_PAGE_POOL_RECYCLE_STAT_CACHED		1
#define RUST_PAGE_POOL_RECYCLE_STAT_CACHE_FULL		2
#define RUST_PAGE_POOL_RECYCLE_STAT_RING		3
#define RUST_PAGE_POOL_RECYCLE_STAT_RING_FULL		4
#define RUST_PAGE_POOL_RECYCLE_STAT_RELEASED_REFCNT	5

#define RUST_PAGE_POOL_TEST_FAIL_ALLOC_PAGES		1
#define RUST_PAGE_POOL_TEST_FAIL_BULK_ALLOC		2
#define RUST_PAGE_POOL_TEST_FAIL_DMA_MAP		3
#define RUST_PAGE_POOL_TEST_FAIL_STATS			4
#define RUST_PAGE_POOL_TEST_FAIL_RING			5
#define RUST_PAGE_POOL_TEST_FAIL_PROVIDER_INIT		6
#define RUST_PAGE_POOL_TEST_FAIL_LIST			7

#ifdef CONFIG_RUST_PAGE_POOL_LIFECYCLE

s32 page_pool_inflight(const struct page_pool *pool, bool strict);
void page_pool_set_pp_info(struct page_pool *pool, netmem_ref netmem);
void page_pool_clear_pp_info(netmem_ref netmem);

struct page_pool *
rust_helper_page_pool_alloc(const struct page_pool_params *params);
struct page_pool *rust_helper_page_pool_err_ptr(int err);
void rust_helper_page_pool_free(struct page_pool *pool);
void rust_helper_page_pool_copy_params(struct page_pool *pool,
				       const struct page_pool_params *params);

unsigned int rust_helper_page_pool_flags(const struct page_pool *pool);
unsigned int rust_helper_page_pool_order(const struct page_pool *pool);
unsigned int rust_helper_page_pool_pool_size(const struct page_pool *pool);
unsigned int rust_helper_page_pool_max_len(const struct page_pool *pool);
unsigned int rust_helper_page_pool_offset(const struct page_pool *pool);
int rust_helper_page_pool_nid(const struct page_pool *pool);
void rust_helper_page_pool_set_nid(struct page_pool *pool, int nid);
int rust_helper_page_pool_numa_mem_id(void);
enum dma_data_direction
rust_helper_page_pool_dma_dir(const struct page_pool *pool);
struct device *rust_helper_page_pool_dev(const struct page_pool *pool);
struct napi_struct *rust_helper_page_pool_napi(const struct page_pool *pool);
void *rust_helper_page_pool_init_arg(const struct page_pool *pool);

void rust_helper_page_pool_set_cpuid(struct page_pool *pool, int cpuid);
int rust_helper_page_pool_cpuid(const struct page_pool *pool);
void rust_helper_page_pool_set_sync_for_cpu(struct page_pool *pool, bool value);
void rust_helper_page_pool_set_dma_map(struct page_pool *pool, bool value);
bool rust_helper_page_pool_dma_map(const struct page_pool *pool);
void rust_helper_page_pool_set_dma_sync(struct page_pool *pool, bool value);
bool rust_helper_page_pool_dma_sync(const struct page_pool *pool);
void rust_helper_page_pool_set_has_init(struct page_pool *pool, bool value);
bool rust_helper_page_pool_has_init(const struct page_pool *pool);
bool rust_helper_page_pool_init_callback_set(const struct page_pool *pool);
void rust_helper_page_pool_set_system(struct page_pool *pool, bool value);

int rust_helper_page_pool_stats_init(struct page_pool *pool, bool system);
void rust_helper_page_pool_stats_destroy(struct page_pool *pool);
void rust_helper_page_pool_alloc_stat_inc(struct page_pool *pool,
					  unsigned int stat);
void rust_helper_page_pool_recycle_stat_inc(struct page_pool *pool,
					    unsigned int stat);
void rust_helper_page_pool_recycle_stat_add(struct page_pool *pool,
					    unsigned int stat, u64 value);

int rust_helper_page_pool_ring_init(struct page_pool *pool,
				    unsigned int size);
void rust_helper_page_pool_ring_cleanup(struct page_pool *pool);
bool rust_helper_page_pool_ring_empty(const struct page_pool *pool);
netmem_ref rust_helper_page_pool_ring_consume(struct page_pool *pool);
netmem_ref rust_helper_page_pool_ring_consume_bh(struct page_pool *pool);
int rust_helper_page_pool_ring_produce(struct page_pool *pool,
				       netmem_ref netmem);
bool rust_helper_page_pool_producer_lock(struct page_pool *pool);
void rust_helper_page_pool_producer_unlock(struct page_pool *pool,
					   bool in_softirq);

void rust_helper_page_pool_init_counts(struct page_pool *pool);
u32 rust_helper_page_pool_hold_inc(struct page_pool *pool);
u32 rust_helper_page_pool_hold_read(const struct page_pool *pool);
u32 rust_helper_page_pool_release_inc(struct page_pool *pool);
u32 rust_helper_page_pool_release_read(const struct page_pool *pool);
bool rust_helper_page_pool_user_put(struct page_pool *pool);
void rust_helper_page_pool_user_get(struct page_pool *pool);

void rust_helper_page_pool_xa_init(struct page_pool *pool);
void rust_helper_page_pool_xa_destroy(struct page_pool *pool);
bool rust_helper_page_pool_xa_empty(const struct page_pool *pool);
void rust_helper_page_pool_unmap_all_dma(struct page_pool *pool);
void rust_helper_page_pool_synchronize_net(void);
bool rust_helper_page_pool_dma_dev_need_sync(const struct page_pool *pool);

void rust_helper_page_pool_bind_provider(struct page_pool *pool);
bool rust_helper_page_pool_has_provider(const struct page_pool *pool);
bool rust_helper_page_pool_provider_active(const struct page_pool *pool);
bool rust_helper_page_pool_provider_rodata(const struct page_pool *pool);
int rust_helper_page_pool_provider_init(struct page_pool *pool);
void rust_helper_page_pool_provider_warn_init(int err);
void rust_helper_page_pool_provider_destroy(struct page_pool *pool);
void rust_helper_page_pool_provider_activate(void);
void rust_helper_page_pool_provider_deactivate(void);
netmem_ref rust_helper_page_pool_provider_alloc(struct page_pool *pool,
						gfp_t gfp);
bool rust_helper_page_pool_provider_release(struct page_pool *pool,
					    netmem_ref netmem);

u32 rust_helper_page_pool_alloc_count(const struct page_pool *pool);
netmem_ref rust_helper_page_pool_alloc_pop(struct page_pool *pool);
void rust_helper_page_pool_alloc_push(struct page_pool *pool,
				      netmem_ref netmem);
netmem_ref rust_helper_page_pool_alloc_get(const struct page_pool *pool,
					   unsigned int index);
void rust_helper_page_pool_alloc_set(struct page_pool *pool,
				     unsigned int index, netmem_ref netmem);
void rust_helper_page_pool_alloc_clear(struct page_pool *pool,
				       unsigned int count);
void *rust_helper_page_pool_alloc_array(struct page_pool *pool);

netmem_ref rust_helper_page_pool_frag_page(const struct page_pool *pool);
void rust_helper_page_pool_set_frag_page(struct page_pool *pool,
					 netmem_ref netmem);
long rust_helper_page_pool_frag_users(const struct page_pool *pool);
void rust_helper_page_pool_set_frag_users(struct page_pool *pool, long users);
unsigned int rust_helper_page_pool_frag_offset(const struct page_pool *pool);
void rust_helper_page_pool_set_frag_offset(struct page_pool *pool,
					   unsigned int offset);
unsigned int rust_helper_page_pool_frag_align(unsigned int size);
void rust_helper_page_pool_warn_frag_size(unsigned int size,
					  unsigned int max_size);

struct page *rust_helper_page_pool_alloc_pages_node(struct page_pool *pool,
						    gfp_t gfp);
int rust_helper_page_pool_alloc_pages_bulk(struct page_pool *pool, gfp_t gfp,
					   unsigned int count, void *array);
gfp_t rust_helper_page_pool_atomic_nowarn(gfp_t gfp);
bool rust_helper_page_pool_gfp_is_atomic(gfp_t gfp);
struct page *rust_helper_page_pool_netmem_to_page(netmem_ref netmem);
netmem_ref rust_helper_page_pool_page_to_netmem(struct page *page);
void rust_helper_page_pool_put_page(struct page *page);

bool rust_helper_page_pool_dma_map_netmem(struct page_pool *pool,
					  netmem_ref netmem, gfp_t gfp);
void rust_helper_page_pool_dma_release_netmem(struct page_pool *pool,
					      netmem_ref netmem);
void rust_helper_page_pool_dma_sync_for_device(struct page_pool *pool,
					       netmem_ref netmem,
					       u32 dma_sync_size);

bool rust_helper_page_pool_netmem_is_net_iov(netmem_ref netmem);
bool rust_helper_page_pool_netmem_is_pfmemalloc(netmem_ref netmem);
bool rust_helper_page_pool_netmem_is_pref_nid(netmem_ref netmem, int nid);
netmem_ref rust_helper_page_pool_netmem_compound_head(netmem_ref netmem);
int rust_helper_page_pool_netmem_ref_count(netmem_ref netmem);
long rust_helper_page_pool_netmem_unref(netmem_ref netmem, long count);
struct page_pool *rust_helper_page_pool_netmem_pp(netmem_ref netmem);
void rust_helper_page_pool_netmem_set_pp(netmem_ref netmem,
					 struct page_pool *pool);
void rust_helper_page_pool_netmem_or_magic(netmem_ref netmem);
void rust_helper_page_pool_netmem_fragment(netmem_ref netmem, long count);
void rust_helper_page_pool_netmem_clear(netmem_ref netmem);
void rust_helper_page_pool_call_init_callback(struct page_pool *pool,
					      netmem_ref netmem);

void rust_helper_page_pool_trace_hold(struct page_pool *pool,
				      netmem_ref netmem, u32 count);
void rust_helper_page_pool_trace_release(struct page_pool *pool,
					 netmem_ref netmem, u32 count);
void rust_helper_page_pool_trace_release_stats(const struct page_pool *pool,
					       s32 inflight, u32 hold,
					       u32 release);
void rust_helper_page_pool_trace_update_nid(struct page_pool *pool, int nid);

bool rust_helper_page_pool_in_softirq(void);
bool rust_helper_page_pool_preempt_rt(void);
unsigned int rust_helper_page_pool_smp_processor_id(void);
unsigned int
rust_helper_page_pool_napi_list_owner(const struct napi_struct *napi);
void rust_helper_page_pool_assert_no_hardirq(void);

int rust_helper_page_pool_list(struct page_pool *pool);
void rust_helper_page_pool_unlist(struct page_pool *pool);
void rust_helper_page_pool_detached(struct page_pool *pool);
void rust_helper_page_pool_warn_create(const char *name, int cpuid, int err);
void rust_helper_page_pool_warn_refcount(const char *name, int count);
void rust_helper_page_pool_warn_inflight(int inflight);
void rust_helper_page_pool_warn_stalled(const struct page_pool *pool,
					int inflight, int seconds);
void rust_helper_page_pool_warn_napi_assignment(void);
void rust_helper_page_pool_disconnect(struct page_pool *pool);
void *rust_helper_page_pool_netdev(const struct page_pool *pool);
void *rust_helper_page_pool_netdev_poison(void);
u32 rust_helper_page_pool_user_id(const struct page_pool *pool);

void rust_helper_page_pool_set_xdp_mem(struct page_pool *pool,
				       void (*disconnect)(void *),
				       const struct xdp_mem_info *mem);
void rust_helper_page_pool_set_napi(struct page_pool *pool,
				    struct napi_struct *napi);
void rust_helper_page_pool_assert_napi_no_race(struct page_pool *pool);
bool rust_helper_page_pool_napi_equal(const struct page_pool *pool,
				      const struct napi_struct *napi);
bool rust_helper_page_pool_napi_set(const struct page_pool *pool);
void rust_helper_page_pool_set_destroy_count(struct page_pool *pool, u64 count);
u64 rust_helper_page_pool_destroy_count(const struct page_pool *pool);

void rust_helper_page_pool_init_release_work(struct page_pool *pool,
					     void (*work)(struct work_struct *));
void rust_helper_page_pool_schedule_release_work(struct page_pool *pool);
struct page_pool *
rust_helper_page_pool_from_release_work(struct work_struct *work);
void rust_helper_page_pool_set_defer_times(struct page_pool *pool);
bool rust_helper_page_pool_defer_warn_due(const struct page_pool *pool);
int rust_helper_page_pool_defer_seconds(const struct page_pool *pool);
void rust_helper_page_pool_defer_warn_again(struct page_pool *pool);
void rust_page_pool_release_retry(struct work_struct *work);

#ifdef CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST

bool rust_helper_page_pool_test_failure(unsigned int stage);
void rust_page_pool_test_fail_next(unsigned int stage);
void rust_page_pool_test_reset(void);
unsigned int rust_page_pool_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_PAGE_POOL_LIFECYCLE */

#ifdef CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST

void rust_page_pool_test_destroyed(void);
unsigned int rust_page_pool_test_destroy_count(void);

#endif

#endif /* _LINUX_PAGE_POOL_LIFECYCLE_RUST_H */
