/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_BRK_RUST_H
#define _LINUX_BRK_RUST_H

#include <linux/list.h>
#include <linux/mm.h>

struct rust_brk_state;
struct pt_regs;

#ifdef CONFIG_RUST_BRK

struct rust_brk_state {
	struct mm_struct *mm;
	unsigned long brk;
	struct vma_iterator vmi;
	struct list_head uf;
};

long __x64_sys_brk(const struct pt_regs *regs);
#ifdef CONFIG_IA32_EMULATION
long __ia32_sys_brk(const struct pt_regs *regs);
#endif

struct mm_struct *rust_helper_brk_current_mm(void);
void rust_helper_brk_userfault_init(struct rust_brk_state *state);
int rust_helper_brk_write_lock_killable(struct rust_brk_state *state);
void rust_helper_brk_write_unlock(struct rust_brk_state *state);
unsigned long rust_helper_brk_current(struct rust_brk_state *state);
unsigned long rust_helper_brk_start(struct rust_brk_state *state);
bool rust_helper_brk_use_end_data(void);
unsigned long rust_helper_brk_end_data(struct rust_brk_state *state);
int rust_helper_brk_check_data_rlimit(struct rust_brk_state *state);
void rust_helper_brk_iterator_init(struct rust_brk_state *state,
				   unsigned long addr);
struct vm_area_struct *
rust_helper_brk_find(struct rust_brk_state *state, unsigned long end);
unsigned long rust_helper_brk_vma_start(struct vm_area_struct *vma);
unsigned long rust_helper_brk_stack_guard_gap(void);
unsigned long rust_helper_brk_vma_start_gap(struct vm_area_struct *vma);
struct vm_area_struct *rust_helper_brk_vma_prev(struct rust_brk_state *state);
int rust_helper_brk_check_limits(unsigned long addr, unsigned long len);
int rust_helper_brk_expand(struct rust_brk_state *state,
			   struct vm_area_struct *vma,
			   unsigned long start, unsigned long len);
int rust_helper_brk_align_unmap(struct rust_brk_state *state,
				struct vm_area_struct *vma,
				unsigned long start, unsigned long end);
bool rust_helper_brk_should_populate(struct rust_brk_state *state);
void rust_helper_brk_set_address(struct rust_brk_state *state,
				 unsigned long value);
void rust_helper_brk_userfault_complete(struct rust_brk_state *state);
void rust_helper_brk_populate(unsigned long start, unsigned long len);

#endif /* CONFIG_RUST_BRK */

#ifdef CONFIG_BRK_ENTRY_STATE_KUNIT_TEST

enum rust_brk_entry_state_test_stage {
	RUST_BRK_ENTRY_STATE_TEST_ENTRY = 1,
	RUST_BRK_ENTRY_STATE_TEST_LOCK,
	RUST_BRK_ENTRY_STATE_TEST_VALIDATE,
	RUST_BRK_ENTRY_STATE_TEST_SAME_PAGE,
	RUST_BRK_ENTRY_STATE_TEST_SHRINK,
	RUST_BRK_ENTRY_STATE_TEST_UNMAP,
	RUST_BRK_ENTRY_STATE_TEST_EXPAND,
	RUST_BRK_ENTRY_STATE_TEST_PUBLISH,
	RUST_BRK_ENTRY_STATE_TEST_POPULATE,
	RUST_BRK_ENTRY_STATE_TEST_STAGE_COUNT,
};

void rust_brk_entry_state_test_reset(void);
void rust_brk_entry_state_test_fail_next(unsigned int stage);
unsigned int rust_brk_entry_state_test_failures(void);
unsigned int rust_brk_entry_state_test_count(unsigned int stage);

#endif

#endif /* _LINUX_BRK_RUST_H */
