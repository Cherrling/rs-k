// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/page-fault-core-rust.h>
#include <linux/sched.h>
#include <linux/shmem_fs.h>
#include <linux/uaccess.h>

#define PAGE_FAULT_TEST_TIMEOUT		(5 * HZ)
#define PAGE_FAULT_TEST_WORKERS		4
#define PAGE_FAULT_TEST_ITERATIONS	32

struct page_fault_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	unsigned int errors;
};

static unsigned long page_fault_test_map(struct kunit *test, struct file *file,
					 unsigned long length,
					 unsigned long prot,
					 unsigned long flags)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(file, 0, length, prot, flags, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	KUNIT_ASSERT_NOT_NULL(test, current->mm);
	return address;
}

/*
 * Returns with the mmap read lock held. The caller must release the lock unless
 * the fault result transferred that responsibility.
 */
static struct vm_area_struct *
page_fault_test_lock_vma(struct kunit *test, unsigned long address,
			 unsigned long length)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address + length > vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "fault address is not covered by one VMA");
		return NULL;
	}
	return vma;
}

static void page_fault_test_unmap(unsigned long address, unsigned long length)
{
	if (address)
		vm_munmap(address, length);
}

static vm_fault_t page_fault_test_handle_locked(struct kunit *test,
						unsigned long address,
						unsigned long length,
						unsigned int flags)
{
	unsigned int attempt;

	for (attempt = 0; attempt < 4; attempt++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;

		vma = page_fault_test_lock_vma(test, address, length);
		KUNIT_ASSERT_NOT_NULL(test, vma);
		ret = handle_mm_fault(vma, address, flags, NULL);
		if (ret & VM_FAULT_RETRY)
			continue;
		if (!(ret & VM_FAULT_COMPLETED))
			mmap_read_unlock(current->mm);
		return ret;
	}

	KUNIT_FAIL(test, "fault kept returning VM_FAULT_RETRY");
	return VM_FAULT_SIGBUS;
}

static void page_fault_test_core_paths(struct kunit *test)
{
	struct vm_area_struct *vma;
	unsigned long address;
	unsigned long before;
	vm_fault_t ret;
	char value = 'R';

	address = page_fault_test_map(test, NULL, 2 * PAGE_SIZE,
				      PROT_READ | PROT_WRITE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	vma = page_fault_test_lock_vma(test, address, 2 * PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);

#ifdef CONFIG_RUST_PAGE_FAULT_CORE
	rust_page_fault_test_fail_next(RUST_PAGE_FAULT_TEST_FAIL_ACCESS,
				       VM_FAULT_SIGSEGV);
	ret = handle_mm_fault(vma, address, FAULT_FLAG_DEFAULT |
			      FAULT_FLAG_WRITE | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGSEGV, ret);

	rust_page_fault_test_fail_next(RUST_PAGE_FAULT_TEST_FAIL_FAULT,
				       VM_FAULT_SIGBUS);
	ret = handle_mm_fault(vma, address, FAULT_FLAG_DEFAULT |
			      FAULT_FLAG_WRITE | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret);

	rust_page_fault_test_fail_next(RUST_PAGE_FAULT_TEST_FAIL_FAULT,
				       VM_FAULT_OOM);
	ret = handle_mm_fault(vma, address, FAULT_FLAG_DEFAULT |
			      FAULT_FLAG_WRITE | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, VM_FAULT_OOM, ret);
#endif

	ret = handle_mm_fault(vma, address, FAULT_FLAG_DEFAULT |
			      FAULT_FLAG_WRITE | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	ret = handle_mm_fault(vma, address,
			      FAULT_FLAG_DEFAULT | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	ret = handle_mm_fault(vma, address, FAULT_FLAG_DEFAULT |
			      FAULT_FLAG_WRITE | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);

	before = current->min_flt;
	ret = handle_mm_fault(vma, address + PAGE_SIZE,
			      FAULT_FLAG_DEFAULT | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, before + 1, current->min_flt);

	mmap_read_unlock(current->mm);
	KUNIT_EXPECT_EQ(test, 0UL,
			copy_to_user((void __user *)address, &value, sizeof(value)));
	page_fault_test_unmap(address, 2 * PAGE_SIZE);
}

#ifdef CONFIG_RUST_PAGE_FAULT_CORE
static void page_fault_test_droppable_oom(struct kunit *test)
{
	struct vm_area_struct *vma;
	unsigned long address;
	vm_fault_t ret;

	address = page_fault_test_map(test, NULL, PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_DROPPABLE);
	vma = page_fault_test_lock_vma(test, address, PAGE_SIZE);
	KUNIT_ASSERT_NOT_NULL(test, vma);

	rust_page_fault_test_fail_next(RUST_PAGE_FAULT_TEST_FAIL_FAULT,
				       VM_FAULT_OOM);
	ret = handle_mm_fault(vma, address,
			      FAULT_FLAG_DEFAULT | FAULT_FLAG_USER, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);

	mmap_read_unlock(current->mm);
	page_fault_test_unmap(address, PAGE_SIZE);
}
#endif

static void page_fault_test_cross_layer_paths(struct kunit *test)
{
	struct address_space *mapping;
	struct file *file;
	unsigned long address;
	long nrpages;
	vm_fault_t ret;

	file = shmem_file_setup("[page-fault-core]", PAGE_SIZE, EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	mapping = file->f_mapping;
	nrpages = mapping->nrpages;

	address = page_fault_test_map(test, file, PAGE_SIZE,
				      PROT_READ | PROT_WRITE, MAP_SHARED);
	ret = page_fault_test_handle_locked(test, address, PAGE_SIZE,
					    FAULT_FLAG_DEFAULT |
					    FAULT_FLAG_WRITE |
					    FAULT_FLAG_USER);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	ret = page_fault_test_handle_locked(test, address, PAGE_SIZE,
					    FAULT_FLAG_DEFAULT |
					    FAULT_FLAG_UNSHARE |
					    FAULT_FLAG_USER);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);

	lru_add_drain_all();
	KUNIT_EXPECT_GE(test, mapping->nrpages, nrpages + 1);
	page_fault_test_unmap(address, PAGE_SIZE);
	fput(file);
}

static int page_fault_test_worker(void *data)
{
	struct page_fault_test_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < PAGE_FAULT_TEST_ITERATIONS; iteration++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;

		mmap_read_lock(worker->mm);
		vma = find_vma(worker->mm, worker->address);
		if (!vma || worker->address < vma->vm_start ||
		    worker->address + PAGE_SIZE > vma->vm_end) {
			worker->errors++;
			mmap_read_unlock(worker->mm);
			break;
		}
		ret = handle_mm_fault(vma, worker->address,
				      FAULT_FLAG_DEFAULT | FAULT_FLAG_WRITE |
				      FAULT_FLAG_USER, NULL);
		if (ret & VM_FAULT_ERROR) {
			worker->errors++;
			mmap_read_unlock(worker->mm);
			break;
		}
		mmap_read_unlock(worker->mm);
	}
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void page_fault_test_concurrent(struct kunit *test)
{
	struct page_fault_test_worker workers[PAGE_FAULT_TEST_WORKERS] = {};
	struct task_struct *tasks[PAGE_FAULT_TEST_WORKERS] = {};
	struct mm_struct *mm;
	unsigned long address;
	unsigned int index;
	bool timed_out = false;

	address = page_fault_test_map(test, NULL,
				      PAGE_FAULT_TEST_WORKERS * PAGE_SIZE,
				      PROT_READ | PROT_WRITE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	mm = current->mm;

	for (index = 0; index < PAGE_FAULT_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = address + index * PAGE_SIZE;
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(page_fault_test_worker,
					   &workers[index],
					   "page-fault-core-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < PAGE_FAULT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 PAGE_FAULT_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < PAGE_FAULT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	page_fault_test_unmap(address, PAGE_FAULT_TEST_WORKERS * PAGE_SIZE);
}

static struct kunit_case page_fault_core_test_cases[] = {
	KUNIT_CASE(page_fault_test_core_paths),
#ifdef CONFIG_RUST_PAGE_FAULT_CORE
	KUNIT_CASE(page_fault_test_droppable_oom),
#endif
	KUNIT_CASE(page_fault_test_cross_layer_paths),
	KUNIT_CASE(page_fault_test_concurrent),
	{}
};

static struct kunit_suite page_fault_core_test_suite = {
	.name = "page_fault_core",
	.test_cases = page_fault_core_test_cases,
};

kunit_test_suite(page_fault_core_test_suite);

MODULE_DESCRIPTION("KUnit tests for page-fault validation and dispatch");
MODULE_LICENSE("GPL");
