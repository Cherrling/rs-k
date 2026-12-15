/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MPROTECT_ENTRY_STATE_RUST_H
#define _LINUX_MPROTECT_ENTRY_STATE_RUST_H

#include <linux/mprotect-rust.h>

struct mmu_gather;
struct rust_mprotect_state;
struct vma_iterator;
struct vm_area_struct;

int do_mprotect_pkey(unsigned long start, size_t len, unsigned long prot,
		     int pkey);

#ifdef CONFIG_RUST_MPROTECT_ENTRY_STATE

void rust_helper_mprotect_entry_state_fx(struct rust_mprotect_state *state,
					 struct vma_iterator *vmi,
					 struct mmu_gather *tlb,
					 struct vm_area_struct *vma,
					 struct vm_area_struct **pprev,
					 vm_flags_t newflags);
void rust_helper_mprotect_entry_state_do(struct rust_mprotect_state *state,
					 unsigned long start, size_t len,
					 unsigned long prot, int pkey,
					 struct vma_iterator *vmi,
					 struct mmu_gather *tlb);

#endif /* CONFIG_RUST_MPROTECT_ENTRY_STATE */

#ifdef CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST

enum rust_mprotect_entry_state_test_stage {
	RUST_MPROTECT_ENTRY_STATE_TEST_FIXUP = 1,
	RUST_MPROTECT_ENTRY_STATE_TEST_DO,
	RUST_MPROTECT_ENTRY_STATE_TEST_STAGE_COUNT,
};

void rust_mprotect_entry_state_test_reset(void);
void rust_mprotect_entry_state_test_fail_next(unsigned int stage);
unsigned int rust_mprotect_entry_state_test_failures(void);
unsigned int rust_mprotect_entry_state_test_count(unsigned int stage);

#endif /* CONFIG_MPROTECT_ENTRY_STATE_KUNIT_TEST */

#endif /* _LINUX_MPROTECT_ENTRY_STATE_RUST_H */
