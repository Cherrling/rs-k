/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MREMAP_ENTRY_STATE_RUST_H
#define _LINUX_MREMAP_ENTRY_STATE_RUST_H

#include <linux/move-pgt-entry-rust.h>
#include <linux/types.h>

struct pagetable_move_control;
struct pt_regs;
struct rust_mremap_copy_state;
struct rust_move_page_tables_state;
struct vma_remap_struct;
struct vm_area_struct;

int copy_vma_and_data(struct vma_remap_struct *vrm,
		      struct vm_area_struct **new_vma_ptr);
unsigned long move_vma(struct vma_remap_struct *vrm);
unsigned long move_page_tables(struct pagetable_move_control *pmc);
bool move_pgt_entry(struct pagetable_move_control *pmc, enum pgt_entry entry,
		    void *old_entry, void *new_entry);
unsigned long mremap_to(struct vma_remap_struct *vrm);
unsigned long mremap_at(struct vma_remap_struct *vrm);
unsigned long remap_move(struct vma_remap_struct *vrm);
unsigned long do_mremap(struct vma_remap_struct *vrm);

#ifdef CONFIG_RUST_MREMAP_ENTRY_STATE

void rust_helper_mremap_entry_state_copy(struct rust_mremap_copy_state *state,
					 struct vma_remap_struct *vrm,
					 struct vm_area_struct **new_vma_ptr);
void rust_helper_mremap_entry_state_pt(struct rust_move_page_tables_state *state,
				       struct pagetable_move_control *pmc);

#endif /* CONFIG_RUST_MREMAP_ENTRY_STATE */

#ifdef CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST

enum rust_mremap_entry_state_test_stage {
	MREMAP_TEST_STAGE_COPY = 1,
	MREMAP_TEST_STAGE_MOVE_PGT_ENTRY,
	MREMAP_TEST_STAGE_MOVE_PAGE_TABLES,
	MREMAP_TEST_STAGE_MOVE_VMA,
	MREMAP_TEST_STAGE_MREMAP_TO,
	MREMAP_TEST_STAGE_MREMAP_AT,
	MREMAP_TEST_STAGE_REMAP_MOVE,
	MREMAP_TEST_STAGE_DO_MREMAP,
	MREMAP_TEST_STAGE_COUNT,
};

long __x64_sys_mremap(const struct pt_regs *regs);
void rust_mremap_entry_state_test_reset(void);
void rust_mremap_entry_state_test_fail_next(unsigned int stage);
unsigned int rust_mremap_entry_state_test_failures(void);
unsigned int rust_mremap_entry_state_test_count(unsigned int stage);

#endif /* CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST */

#endif /* _LINUX_MREMAP_ENTRY_STATE_RUST_H */
