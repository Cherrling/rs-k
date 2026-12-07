/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native memory-hotplug section state.
 */

#ifndef _LINUX_MEMORY_HOTPLUG_SECTION_STATE_RUST_H
#define _LINUX_MEMORY_HOTPLUG_SECTION_STATE_RUST_H

#include <linux/memory.h>
#include <linux/memory_hotplug.h>
#include <linux/page-isolation.h>
#include <linux/types.h>

#define RUST_MHS_STAGE_SECTION_ONLINE_ENTRY 0
#define RUST_MHS_STAGE_SECTION_ONLINE_SET 1
#define RUST_MHS_STAGE_SECTION_OFFLINE_ENTRY 2
#define RUST_MHS_STAGE_SECTION_OFFLINE_CLEAR 3
#define RUST_MHS_STAGE_PRESENT_ENTRY 4
#define RUST_MHS_STAGE_PRESENT_EARLY 5
#define RUST_MHS_STAGE_PRESENT_ZONE 6
#define RUST_MHS_STAGE_PRESENT_NODE 7
#define RUST_MHS_STAGE_PRESENT_GROUP 8
#define RUST_MHS_STAGE_TAINT_ENTRY 9
#define RUST_MHS_STAGE_TAINT_SET 10
#define RUST_MHS_STAGE_ISOLATE_ENTRY 11
#define RUST_MHS_STAGE_ISOLATE_FIRST 12
#define RUST_MHS_STAGE_ISOLATE_MIDDLE 13
#define RUST_MHS_STAGE_ISOLATE_LAST 14
#define RUST_MHS_STAGE_ISOLATE_ROLLBACK 15
#define RUST_MHS_STAGE_UNDO_ENTRY 16
#define RUST_MHS_STAGE_UNDO_UNSET 17
#define RUST_MHS_STAGE_TEST_ENTRY 18
#define RUST_MHS_STAGE_TEST_ISOLATE 19
#define RUST_MHS_STAGE_TEST_SCAN 20
#define RUST_MHS_STAGE_TEST_BUSY 21
#define RUST_MHS_STAGE_DONE 22
#define RUST_MHS_STAGE_COUNT 23

#define RUST_MHS_PB_ISOLATE_MODE_MEM_OFFLINE PB_ISOLATE_MODE_MEM_OFFLINE
#define RUST_MHS_PB_ISOLATE_MODE_CMA_ALLOC PB_ISOLATE_MODE_CMA_ALLOC
#define RUST_MHS_PB_ISOLATE_MODE_OTHER PB_ISOLATE_MODE_OTHER

#ifdef CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE

void online_mem_sections(unsigned long start_pfn, unsigned long end_pfn);
void offline_mem_sections(unsigned long start_pfn, unsigned long end_pfn);
void adjust_present_page_count(struct page *page, struct memory_group *group,
			       long nr_pages);
void section_taint_zone_device(unsigned long pfn);
int start_isolate_page_range(unsigned long start_pfn, unsigned long end_pfn,
			     enum pb_isolate_mode mode);
void undo_isolate_page_range(unsigned long start_pfn, unsigned long end_pfn);
int test_pages_isolated(unsigned long start_pfn, unsigned long end_pfn,
			enum pb_isolate_mode mode);

struct mem_section *rust_helper_mhs_section_from_pfn(unsigned long pfn);
unsigned long rust_helper_mhs_section_map_get(struct mem_section *section);
void rust_helper_mhs_section_map_set(struct mem_section *section,
				     unsigned long map);
unsigned long rust_helper_mhs_section_online_flag(void);
unsigned long rust_helper_mhs_section_taint_zone_device_flag(void);
bool rust_helper_mhs_section_early(struct page *page);
unsigned long rust_helper_mhs_pages_per_section(void);

struct zone *rust_helper_mhs_page_zone(struct page *page);
bool rust_helper_mhs_zone_is_movable(struct zone *zone);
void rust_helper_mhs_adjust_early_pages(struct zone *zone, long nr_pages);
void rust_helper_mhs_adjust_zone_present(struct zone *zone, long nr_pages);
void rust_helper_mhs_adjust_node_present(struct zone *zone, long nr_pages);
void rust_helper_mhs_adjust_group_pages(struct memory_group *group,
					bool movable, long nr_pages);

unsigned long rust_helper_mhs_pageblock_start_pfn(unsigned long pfn);
unsigned long rust_helper_mhs_pageblock_align(unsigned long pfn);
unsigned long rust_helper_mhs_pageblock_nr_pages(void);
struct page *rust_helper_mhs_first_valid_page(unsigned long pfn,
					      unsigned long nr_pages);
struct page *rust_helper_mhs_pfn_to_page(unsigned long pfn);
int rust_helper_mhs_isolate_single_pageblock(unsigned long boundary_pfn,
					     enum pb_isolate_mode mode,
					     bool isolate_before,
					     bool skip_isolation);
int rust_helper_mhs_set_migratetype_isolate(struct page *page,
					    enum pb_isolate_mode mode,
					    unsigned long start_pfn,
					    unsigned long end_pfn);
void rust_helper_mhs_unset_migratetype_isolate(struct page *page);
bool rust_helper_mhs_is_migrate_isolate_page(struct page *page);
void rust_helper_mhs_wait_for_freed_hugetlb_folios(void);
void rust_helper_mhs_zone_lock(struct zone *zone, unsigned long *flags);
void rust_helper_mhs_zone_unlock(struct zone *zone, unsigned long flags);
bool rust_helper_mhs_page_buddy(struct page *page);
unsigned int rust_helper_mhs_buddy_order(struct page *page);
bool rust_helper_mhs_page_hwpoison(struct page *page);
bool rust_helper_mhs_page_offline(struct page *page);
int rust_helper_mhs_page_count(struct page *page);
void rust_helper_mhs_trace_test_pages_isolated(unsigned long start_pfn,
					       unsigned long end_pfn,
					       unsigned long tested_pfn);

#ifdef CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST
unsigned long rust_mhs_test_section_map_get(unsigned long pfn);
void rust_mhs_test_section_map_set(unsigned long pfn, unsigned long map);
void rust_mhs_test_set_dry_run(bool enable);
void rust_mhs_test_reset(void);
unsigned int rust_mhs_test_count(unsigned int stage);
unsigned int rust_mhs_test_failure_count(void);
void rust_mhs_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_MEMORY_HOTPLUG_SECTION_STATE */

#endif /* _LINUX_MEMORY_HOTPLUG_SECTION_STATE_RUST_H */
