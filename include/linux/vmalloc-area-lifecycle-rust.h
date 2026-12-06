/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust vmalloc area lifecycle.
 */

#ifndef _LINUX_VMALLOC_AREA_LIFECYCLE_RUST_H
#define _LINUX_VMALLOC_AREA_LIFECYCLE_RUST_H

#include <linux/mm_types.h>
#include <linux/vmalloc.h>

#define RUST_VMALLOC_AREA_TEST_FAIL_AREA 1
#define RUST_VMALLOC_AREA_TEST_FAIL_MAP 2
#define RUST_VMALLOC_AREA_TEST_FAIL_STATE_MAP 3

#ifdef CONFIG_RUST_VMALLOC_AREA_LIFECYCLE

struct vm_struct *rust_helper_vmalloc_area_get(unsigned long size,
					       unsigned long flags,
					       unsigned long start,
					       unsigned long end,
					       const void *caller);
struct vm_struct *rust_helper_vmalloc_area_find(const void *addr);
struct vm_struct *rust_helper_vmalloc_area_remove(const void *addr);
int rust_helper_vmalloc_area_map(unsigned long addr, unsigned long size,
				 pgprot_t prot, struct page **pages);
unsigned long rust_helper_vmalloc_area_start(void);
unsigned long rust_helper_vmalloc_area_end(void);
void rust_helper_vmalloc_area_reset_perms(struct vm_struct *area);
void rust_helper_vmalloc_area_free_pages(struct vm_struct *area);
bool rust_helper_vmalloc_area_in_interrupt(void);
bool rust_helper_vmalloc_area_count_valid(unsigned int count);
bool rust_helper_vmalloc_area_page_aligned(const void *addr);
bool rust_helper_vmalloc_area_warn_reset_perms(unsigned long flags);
bool rust_helper_vmalloc_area_warn_no_guard(unsigned long flags);
void rust_helper_vmalloc_area_warn_bad_address(const void *addr);
void rust_helper_vmalloc_area_warn_missing(const void *addr, bool unmap);
void rust_helper_vmalloc_area_kmemleak_free(const void *addr);
void rust_helper_vmalloc_area_defer_free(const void *addr);
void rust_helper_vmalloc_area_bug_on_nmi(void);
void rust_helper_vmalloc_area_bug_on_interrupt(void);
void rust_helper_vmalloc_area_bug_on_mismatch(bool mismatch);

#ifdef CONFIG_VMALLOC_AREA_LIFECYCLE_KUNIT_TEST

bool rust_helper_vmalloc_area_test_failure(unsigned int stage);
void rust_helper_vmalloc_area_test_fail_next(unsigned int stage);
void rust_helper_vmalloc_area_test_track_caller(void);
void rust_helper_vmalloc_area_test_reset(void);
unsigned int rust_helper_vmalloc_area_test_failure_count(void);
unsigned long rust_helper_vmalloc_area_test_last_caller(void);

#endif

#endif /* CONFIG_RUST_VMALLOC_AREA_LIFECYCLE */

#endif /* _LINUX_VMALLOC_AREA_LIFECYCLE_RUST_H */
