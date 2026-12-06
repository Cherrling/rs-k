/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for the native Rust vmalloc sparse-area state.
 */

#ifndef _LINUX_VMALLOC_AREA_STATE_RUST_H
#define _LINUX_VMALLOC_AREA_STATE_RUST_H

#include <linux/mm_types.h>
#include <linux/vmalloc.h>

#ifdef CONFIG_RUST_VMALLOC_AREA_STATE

bool rust_helper_vmalloc_area_state_warn_reset(const struct vm_struct *area);
bool rust_helper_vmalloc_area_state_warn_no_guard(const struct vm_struct *area);
bool rust_helper_vmalloc_area_state_warn_not_sparse(const struct vm_struct *area);
unsigned long rust_helper_vmalloc_area_state_total_pages(void);
bool rust_helper_vmalloc_area_state_range_valid(const struct vm_struct *area,
						unsigned long start,
						unsigned long end);
int rust_helper_vmalloc_area_state_map(unsigned long start, unsigned long end,
				       struct page **pages);
void rust_helper_vmalloc_area_state_unmap(unsigned long start,
					  unsigned long end);

#endif /* CONFIG_RUST_VMALLOC_AREA_STATE */

#endif /* _LINUX_VMALLOC_AREA_STATE_RUST_H */
