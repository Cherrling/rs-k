/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MMAP_REGION_RUST_H
#define _LINUX_MMAP_REGION_RUST_H

#include <linux/types.h>

struct rust_mmap_region_state;

#ifdef CONFIG_RUST_MMAP_REGION

#include <linux/list.h>
#include <linux/mm_types.h>

struct rust_mmap_region_state {
	struct mm_struct *mm;
	struct file *file;
	unsigned long addr;
	unsigned long len;
	vma_flags_t vma_flags;
	unsigned long pgoff;
	struct list_head *uf;
	unsigned long ret;
};

unsigned long mmap_region(struct file *file, unsigned long addr,
			  unsigned long len, vma_flags_t vma_flags,
			  unsigned long pgoff, struct list_head *uf);

struct mm_struct *rust_helper_mmap_region_current_mm(void);
void
rust_helper_mmap_region_assert_write_locked(struct rust_mmap_region_state *state);
bool
rust_helper_mmap_region_deny_write_exec(struct rust_mmap_region_state *state);
bool rust_helper_mmap_region_arch_valid(struct rust_mmap_region_state *state);
bool
rust_helper_mmap_region_shared_maywrite(struct rust_mmap_region_state *state);
int
rust_helper_mmap_region_map_writable(struct rust_mmap_region_state *state);
void
rust_helper_mmap_region_unmap_writable(struct rust_mmap_region_state *state);
void rust_helper_mmap_region_create(struct rust_mmap_region_state *state);
unsigned long
rust_helper_mmap_region_ret(struct rust_mmap_region_state *state);
void
rust_helper_mmap_region_validate_mm(struct rust_mmap_region_state *state);

#endif /* CONFIG_RUST_MMAP_REGION */

#ifdef CONFIG_VMA_REGION_STATE_KUNIT_TEST

enum rust_vma_region_state_test_stage {
	RUST_VMA_REGION_STATE_TEST_ENTRY = 1,
	RUST_VMA_REGION_STATE_TEST_LOCK,
	RUST_VMA_REGION_STATE_TEST_DENY_WRITE_EXEC,
	RUST_VMA_REGION_STATE_TEST_ARCH_VALIDATE,
	RUST_VMA_REGION_STATE_TEST_WRITABLE_MAP,
	RUST_VMA_REGION_STATE_TEST_CREATE,
	RUST_VMA_REGION_STATE_TEST_WRITABLE_UNMAP,
	RUST_VMA_REGION_STATE_TEST_FINALIZE,
	RUST_VMA_REGION_STATE_TEST_STAGE_COUNT,
};

void rust_vma_region_state_test_reset(void);
void rust_vma_region_state_test_fail_next(unsigned int stage);
unsigned int rust_vma_region_state_test_failures(void);
unsigned int rust_vma_region_state_test_count(unsigned int stage);

#endif /* CONFIG_VMA_REGION_STATE_KUNIT_TEST */

#endif /* _LINUX_MMAP_REGION_RUST_H */
