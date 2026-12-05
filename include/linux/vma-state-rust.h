/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_VMA_STATE_RUST_H
#define _LINUX_VMA_STATE_RUST_H

struct mm_struct;
struct vm_area_struct;
struct vma_flags;

#ifdef CONFIG_RUST_VMA_STATE

void vma_init(struct vm_area_struct *vma, struct mm_struct *mm);
void vm_flags_init(struct vm_area_struct *vma, unsigned long flags);
void vm_flags_reset(struct vm_area_struct *vma, unsigned long flags);
void vma_flags_reset_once(struct vm_area_struct *vma, struct vma_flags *flags);
void vm_flags_set(struct vm_area_struct *vma, unsigned long flags);
void vm_flags_clear(struct vm_area_struct *vma, unsigned long flags);
void __vm_flags_mod(struct vm_area_struct *vma, unsigned long set,
		    unsigned long clear);
void vm_flags_mod(struct vm_area_struct *vma, unsigned long set,
		  unsigned long clear);

#ifdef CONFIG_VMA_STATE_KUNIT_TEST
#define RUST_VMA_STATE_STAGE_VMA_INIT_ENTRY 0
#define RUST_VMA_STATE_STAGE_VMA_INIT_RETURN 1
#define RUST_VMA_STATE_STAGE_FLAGS_INIT_ENTRY 2
#define RUST_VMA_STATE_STAGE_FLAGS_INIT_RETURN 3
#define RUST_VMA_STATE_STAGE_FLAGS_RESET_ENTRY 4
#define RUST_VMA_STATE_STAGE_FLAGS_RESET_RETURN 5
#define RUST_VMA_STATE_STAGE_FLAGS_RESET_ONCE_ENTRY 6
#define RUST_VMA_STATE_STAGE_FLAGS_RESET_ONCE_RETURN 7
#define RUST_VMA_STATE_STAGE_FLAGS_SET_ENTRY 8
#define RUST_VMA_STATE_STAGE_FLAGS_SET_RETURN 9
#define RUST_VMA_STATE_STAGE_FLAGS_CLEAR_ENTRY 10
#define RUST_VMA_STATE_STAGE_FLAGS_CLEAR_RETURN 11
#define RUST_VMA_STATE_STAGE_FLAGS_MOD_ENTRY 12
#define RUST_VMA_STATE_STAGE_FLAGS_MOD_RETURN 13
#define RUST_VMA_STATE_STAGE_FLAGS_MOD_UNLOCKED_ENTRY 14
#define RUST_VMA_STATE_STAGE_FLAGS_MOD_UNLOCKED_RETURN 15
#define RUST_VMA_STATE_STAGE_COUNT 16

void rust_vma_state_test_reset(void);
unsigned int rust_vma_state_test_count(unsigned int stage);
unsigned int rust_vma_state_test_failure_count(void);
void rust_vma_state_test_fail_next(unsigned int stage);
#endif /* CONFIG_VMA_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_VMA_STATE */

#endif /* _LINUX_VMA_STATE_RUST_H */
