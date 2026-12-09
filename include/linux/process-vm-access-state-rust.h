/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PROCESS_VM_ACCESS_STATE_RUST_H
#define _LINUX_PROCESS_VM_ACCESS_STATE_RUST_H

#include <linux/mm_types.h>
#include <linux/types.h>
#include <linux/uio.h>

struct task_struct;

int process_vm_rw_pages(struct page **pages, unsigned int offset, size_t len,
			struct iov_iter *iter, int vm_write);
int process_vm_rw_single_vec(unsigned long addr, unsigned long len,
			     struct iov_iter *iter, struct page **process_pages,
			     struct mm_struct *mm, struct task_struct *task,
			     int vm_write);
ssize_t process_vm_rw_core(pid_t pid, struct iov_iter *iter,
			   const struct iovec *rvec, unsigned long riovcnt,
			   unsigned long flags, int vm_write);
ssize_t process_vm_rw(pid_t pid, const struct iovec __user *lvec,
		      unsigned long liovcnt, const struct iovec __user *rvec,
		      unsigned long riovcnt, unsigned long flags, int vm_write);

#ifdef CONFIG_RUST_PROCESS_VM_ACCESS_STATE

size_t rust_helper_process_vm_iov_iter_count(const struct iov_iter *iter);
void rust_helper_process_vm_mmap_read_lock(struct mm_struct *mm);
void rust_helper_process_vm_mmap_read_unlock(struct mm_struct *mm);
bool rust_helper_process_vm_in_compat_syscall(void);
void rust_helper_process_vm_put_task_struct(struct task_struct *task);

#ifdef CONFIG_PROCESS_VM_ACCESS_STATE_KUNIT_TEST
#define RUST_PROCESS_VM_TEST_VALIDATE 0
#define RUST_PROCESS_VM_TEST_IMPORT_LOCAL 1
#define RUST_PROCESS_VM_TEST_IMPORT_REMOTE 2
#define RUST_PROCESS_VM_TEST_PAGE_COUNT 3
#define RUST_PROCESS_VM_TEST_ALLOCATE 4
#define RUST_PROCESS_VM_TEST_TASK_LOOKUP 5
#define RUST_PROCESS_VM_TEST_MM_ACCESS 6
#define RUST_PROCESS_VM_TEST_VECTOR 7
#define RUST_PROCESS_VM_TEST_PIN 8
#define RUST_PROCESS_VM_TEST_COPY 9
#define RUST_PROCESS_VM_TEST_UNPIN 10
#define RUST_PROCESS_VM_TEST_PARTIAL 11
#define RUST_PROCESS_VM_TEST_CLEANUP 12
#define RUST_PROCESS_VM_TEST_STAGE_COUNT 13

void rust_process_vm_access_test_reset(void);
u32 rust_process_vm_access_test_count(u32 stage);
u32 rust_process_vm_access_test_failure_count(void);
void rust_process_vm_access_test_fail_next(u32 stage);
int rust_process_vm_access_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_PROCESS_VM_ACCESS_STATE */

#endif /* _LINUX_PROCESS_VM_ACCESS_STATE_RUST_H */
