/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust page-fault core.
 */

#ifndef _LINUX_PAGE_FAULT_CORE_RUST_H
#define _LINUX_PAGE_FAULT_CORE_RUST_H

#include <linux/mm_types.h>
#include <linux/types.h>

struct pt_regs;
struct vm_area_struct;

#define RUST_PAGE_FAULT_FLAG_WRITE		0x0001U
#define RUST_PAGE_FAULT_FLAG_ALLOW_RETRY	0x0004U
#define RUST_PAGE_FAULT_FLAG_RETRY_NOWAIT	0x0008U
#define RUST_PAGE_FAULT_FLAG_KILLABLE		0x0010U
#define RUST_PAGE_FAULT_FLAG_USER		0x0040U
#define RUST_PAGE_FAULT_FLAG_REMOTE		0x0080U
#define RUST_PAGE_FAULT_FLAG_INSTRUCTION	0x0100U
#define RUST_PAGE_FAULT_FLAG_UNSHARE		0x0400U
#define RUST_PAGE_FAULT_FLAG_VMA_LOCK		0x1000U

#define RUST_PAGE_FAULT_VM_FAULT_OOM		0x00000001U
#define RUST_PAGE_FAULT_VM_FAULT_SIGBUS		0x00000002U
#define RUST_PAGE_FAULT_VM_FAULT_SIGSEGV	0x00000040U
#define RUST_PAGE_FAULT_VM_FAULT_RETRY		0x00000400U
#define RUST_PAGE_FAULT_VM_FAULT_COMPLETED	0x00004000U

static_assert(FAULT_FLAG_WRITE == RUST_PAGE_FAULT_FLAG_WRITE);
static_assert(FAULT_FLAG_ALLOW_RETRY == RUST_PAGE_FAULT_FLAG_ALLOW_RETRY);
static_assert(FAULT_FLAG_RETRY_NOWAIT == RUST_PAGE_FAULT_FLAG_RETRY_NOWAIT);
static_assert(FAULT_FLAG_KILLABLE == RUST_PAGE_FAULT_FLAG_KILLABLE);
static_assert(FAULT_FLAG_USER == RUST_PAGE_FAULT_FLAG_USER);
static_assert(FAULT_FLAG_REMOTE == RUST_PAGE_FAULT_FLAG_REMOTE);
static_assert(FAULT_FLAG_INSTRUCTION == RUST_PAGE_FAULT_FLAG_INSTRUCTION);
static_assert(FAULT_FLAG_UNSHARE == RUST_PAGE_FAULT_FLAG_UNSHARE);
static_assert(FAULT_FLAG_VMA_LOCK == RUST_PAGE_FAULT_FLAG_VMA_LOCK);
static_assert(VM_FAULT_OOM == RUST_PAGE_FAULT_VM_FAULT_OOM);
static_assert(VM_FAULT_SIGBUS == RUST_PAGE_FAULT_VM_FAULT_SIGBUS);
static_assert(VM_FAULT_SIGSEGV == RUST_PAGE_FAULT_VM_FAULT_SIGSEGV);
static_assert(VM_FAULT_RETRY == RUST_PAGE_FAULT_VM_FAULT_RETRY);
static_assert(VM_FAULT_COMPLETED == RUST_PAGE_FAULT_VM_FAULT_COMPLETED);

#ifdef CONFIG_RUST_PAGE_FAULT_CORE

vm_fault_t __handle_mm_fault(struct vm_area_struct *vma, unsigned long address,
			     unsigned int flags);
void rust_helper_page_fault_prepare(void);
struct mm_struct *rust_helper_page_fault_mm(struct vm_area_struct *vma);
bool rust_helper_page_fault_vma_is_cow(struct vm_area_struct *vma);
bool rust_helper_page_fault_vma_is_hugetlb(struct vm_area_struct *vma);
bool rust_helper_page_fault_vma_maywrite(struct vm_area_struct *vma);
bool rust_helper_page_fault_vma_write(struct vm_area_struct *vma);
bool rust_helper_page_fault_vma_is_droppable(struct vm_area_struct *vma);
bool rust_helper_page_fault_access_permitted(struct vm_area_struct *vma,
					      bool write, bool instruction,
					      bool remote);
bool rust_helper_page_fault_warn_once(bool condition);

void rust_helper_page_fault_enter_user(void);
void rust_helper_page_fault_exit_user(void);
void rust_helper_page_fault_enter_lru(struct vm_area_struct *vma);
void rust_helper_page_fault_exit_lru(void);
bool rust_helper_page_fault_task_in_oom(void);
void rust_helper_page_fault_sync_oom(void);

vm_fault_t rust_helper_page_fault_hugetlb(struct vm_area_struct *vma,
					  unsigned long address,
					  unsigned int flags);
vm_fault_t rust_helper_page_fault_core(struct vm_area_struct *vma,
				       unsigned long address,
				       unsigned int flags);
void rust_helper_page_fault_account(struct mm_struct *mm, struct pt_regs *regs,
				    unsigned long address, unsigned int flags,
				    vm_fault_t ret);

#ifdef CONFIG_PAGE_FAULT_CORE_KUNIT_TEST
#define RUST_PAGE_FAULT_TEST_FAIL_ACCESS		1
#define RUST_PAGE_FAULT_TEST_FAIL_FAULT			2

vm_fault_t rust_helper_page_fault_test_failure(unsigned int stage);
void rust_page_fault_test_fail_next(unsigned int stage, vm_fault_t failure);
unsigned int rust_page_fault_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_PAGE_FAULT_CORE */

#endif /* _LINUX_PAGE_FAULT_CORE_RUST_H */
