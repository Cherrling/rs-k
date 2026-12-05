/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native buddy and zone allocator state.
 */

#ifndef _LINUX_BUDDY_ZONE_ALLOCATOR_STATE_RUST_H
#define _LINUX_BUDDY_ZONE_ALLOCATOR_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/types.h>

struct page;

#ifdef CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE

unsigned long
rust_helper_buddy_zone_allocator_page_address(const struct page *page);

#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_GET_FREE_ENTRY 0
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_GET_FREE_RETURN 1
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_ZEROED_ENTRY 2
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_ZEROED_RETURN 3
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_EXACT_ENTRY 4
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_EXACT_RETURN 5
#define RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_COUNT 6

#ifdef CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST

void rust_buddy_zone_allocator_state_test_reset(void);
unsigned int rust_buddy_zone_allocator_state_test_count(unsigned int stage);
unsigned int rust_buddy_zone_allocator_state_test_failure_count(void);
void rust_buddy_zone_allocator_state_test_fail_next(unsigned int stage);
unsigned int rust_buddy_zone_allocator_state_test_last_gfp(void);
unsigned int rust_buddy_zone_allocator_state_test_last_order(void);

#endif /* CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE */

#endif /* _LINUX_BUDDY_ZONE_ALLOCATOR_STATE_RUST_H */
