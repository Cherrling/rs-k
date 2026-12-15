/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_VMA_MODIFY_STATE_RUST_H
#define _LINUX_VMA_MODIFY_STATE_RUST_H

#include <linux/types.h>

struct vm_area_struct;
struct vma_iterator;
struct vma_merge_struct;
struct rust_vma_copy_state;

int __split_vma(struct vma_iterator *vmi, struct vm_area_struct *vma,
		unsigned long addr, int new_below);
int commit_merge(struct vma_merge_struct *vmg);
struct vm_area_struct *vma_modify(struct vma_merge_struct *vmg);

#ifdef CONFIG_RUST_VMA_MODIFY_STATE

void rust_helper_vma_modify_state_init(struct rust_vma_copy_state *state,
				       struct vm_area_struct **vmap,
				       unsigned long addr, unsigned long len,
				       pgoff_t pgoff, pgoff_t anon_pgoff,
				       bool *need_rmap_locks, bool keep_source);

#endif /* CONFIG_RUST_VMA_MODIFY_STATE */

#ifdef CONFIG_VMA_MODIFY_STATE_KUNIT_TEST

enum rust_vma_modify_state_test_stage {
	RUST_VMA_MODIFY_STATE_TEST_MODIFY = 1,
	RUST_VMA_MODIFY_STATE_TEST_EXPAND,
	RUST_VMA_MODIFY_STATE_TEST_SHRINK,
	RUST_VMA_MODIFY_STATE_TEST_SPLIT,
	RUST_VMA_MODIFY_STATE_TEST_COPY,
	RUST_VMA_MODIFY_STATE_TEST_COMMIT,
	RUST_VMA_MODIFY_STATE_TEST_COPY_LINK,
	RUST_VMA_MODIFY_STATE_TEST_STAGE_COUNT,
};

void rust_vma_modify_state_test_reset(void);
void rust_vma_modify_state_test_fail_next(unsigned int stage);
unsigned int rust_vma_modify_state_test_failures(void);
unsigned int rust_vma_modify_state_test_count(unsigned int stage);

#endif /* CONFIG_VMA_MODIFY_STATE_KUNIT_TEST */

#endif /* _LINUX_VMA_MODIFY_STATE_RUST_H */
