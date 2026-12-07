/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native pageblock migratetype state.
 */

#ifndef _LINUX_PAGEBLOCK_MIGRATETYPE_STATE_RUST_H
#define _LINUX_PAGEBLOCK_MIGRATETYPE_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/mmzone.h>
#include <linux/pageblock-flags.h>
#include <linux/page-isolation.h>
#include <linux/types.h>

#define RUST_PAGEBLOCK_MIGRATETYPE_MASK 0x7UL
#define RUST_PAGEBLOCK_STANDALONE_START 3

#ifdef CONFIG_MEMORY_ISOLATION
#define RUST_PAGEBLOCK_NR_BITS 5
#define RUST_PAGEBLOCK_ISO_BIT 0x10UL
#define RUST_PAGEBLOCK_ISO_MASK RUST_PAGEBLOCK_ISO_BIT
#else
#define RUST_PAGEBLOCK_NR_BITS 4
#define RUST_PAGEBLOCK_ISO_BIT 0UL
#define RUST_PAGEBLOCK_ISO_MASK 0UL
#endif

#define RUST_PAGEBLOCK_STAGE_ENTRY 0
#define RUST_PAGEBLOCK_STAGE_NORMALIZE 1
#define RUST_PAGEBLOCK_STAGE_ISOLATE_GUARD 2
#define RUST_PAGEBLOCK_STAGE_MAP 3
#define RUST_PAGEBLOCK_STAGE_READ 4
#define RUST_PAGEBLOCK_STAGE_BIT 5
#define RUST_PAGEBLOCK_STAGE_WRITE 6
#define RUST_PAGEBLOCK_STAGE_WARNING 7
#define RUST_PAGEBLOCK_STAGE_COUNT 8

#ifdef CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE

void set_pageblock_migratetype(struct page *page, enum migratetype migratetype);

unsigned long rust_helper_pageblock_pfn(const struct page *page);
void rust_helper_pageblock_word_and_bitidx(const struct page *page,
					   unsigned long pfn,
					   unsigned long **bitmap_word,
					   unsigned long *bitidx);
unsigned long rust_helper_pageblock_read_word(unsigned long *bitmap_word);
void rust_helper_pageblock_update_word(unsigned long *bitmap_word,
				       unsigned long bitidx,
				       unsigned long flags, unsigned long mask);
bool rust_helper_pageblock_test_bit(unsigned long *bitmap_word,
				    unsigned long bitidx);
void rust_helper_pageblock_set_bit(unsigned long *bitmap_word,
				   unsigned long bitidx);
void rust_helper_pageblock_clear_bit(unsigned long *bitmap_word,
				     unsigned long bitidx);
bool rust_helper_pageblock_mobility_disabled(void);
void rust_helper_pageblock_warn_invalid_bit(void);
#ifdef CONFIG_MEMORY_ISOLATION
void rust_helper_pageblock_warn_isolate_migratetype(void);
void rust_helper_pageblock_warn_active_isolate(void);
#endif

#ifdef CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST
bool rust_pageblock_migratetype_state_test_is_standalone(unsigned int pb_bit);
int rust_pageblock_migratetype_state_test_normalize(int migratetype,
						    bool mobility_disabled);
int rust_pageblock_migratetype_state_test_decode(unsigned long flags);
unsigned long rust_pageblock_migratetype_state_test_merge(unsigned long word,
							  unsigned long flags,
							  unsigned long mask,
							  unsigned int bitidx);
unsigned long rust_pageblock_migratetype_state_test_update(unsigned long word,
							   unsigned long bitidx,
							   unsigned long flags,
							   unsigned long mask);
void rust_pageblock_migratetype_state_test_reset(void);
unsigned int rust_pageblock_migratetype_state_test_count(unsigned int stage);
unsigned int rust_pageblock_migratetype_state_test_failure_count(void);
void rust_pageblock_migratetype_state_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_PAGEBLOCK_MIGRATETYPE_STATE */

#endif /* _LINUX_PAGEBLOCK_MIGRATETYPE_STATE_RUST_H */
