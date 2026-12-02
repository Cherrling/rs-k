// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/anon-page-fault-rust.h>
#include <linux/completion.h>
#include <linux/fdtable.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/oom.h>
#include <linux/sched.h>
#include <linux/swap.h>
#include <linux/uaccess.h>

#define ANON_FAULT_TEST_TIMEOUT		(5 * HZ)
#define ANON_FAULT_TEST_WORKERS		4
#define ANON_FAULT_TEST_ITERATIONS	32

struct anon_fault_test_worker {
	struct completion done;
	struct mm_struct *mm;
	unsigned long address;
	atomic_t errors;
};

struct anon_fault_test_state {
	bool present;
	bool zero_page;
	bool anon;
	bool lru;
	int mapcount;
	long anonpages;
};

static unsigned long anon_fault_test_map(struct kunit *test,
					 unsigned long length,
					 unsigned long flags)
{
	unsigned long address;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	address = vm_mmap(NULL, 0, length, PROT_READ | PROT_WRITE, flags, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	return address;
}

static void anon_fault_test_disable_thp(struct kunit *test,
					unsigned long address,
					unsigned long length)
{
#ifdef CONFIG_TRANSPARENT_HUGEPAGE
	KUNIT_ASSERT_EQ(test, 0,
			do_madvise(current->mm, address, length,
				   MADV_NOHUGEPAGE));
#else
	(void)test;
	(void)address;
	(void)length;
#endif
}

static void anon_fault_test_unmap(unsigned long address, unsigned long length)
{
	if (address)
		vm_munmap(address, length);
}

/*
 * Returns with the mmap read lock held. The caller must release the lock
 * unless the fault result transferred that responsibility.
 */
static struct vm_area_struct *
anon_fault_test_lock_vma(struct kunit *test, unsigned long address,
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

static vm_fault_t anon_fault_test_handle_locked(struct kunit *test,
						unsigned long address,
						unsigned long length,
						bool write)
{
	struct vm_area_struct *vma;
	unsigned int flags = FAULT_FLAG_DEFAULT | FAULT_FLAG_USER;
	unsigned int attempt;

	if (write)
		flags |= FAULT_FLAG_WRITE;

	for (attempt = 0; attempt < 4; attempt++) {
		vm_fault_t ret;

		vma = anon_fault_test_lock_vma(test, address, length);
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

static void anon_fault_test_snapshot(struct kunit *test, unsigned long address,
				     struct anon_fault_test_state *state)
{
	struct vm_area_struct *vma;
	struct mm_struct *mm = current->mm;
	struct page *page;
	spinlock_t *ptl; /* Page-table lock. */
	pte_t *ptep;
	pte_t pte;
	pmd_t *pmd;

	*state = (struct anon_fault_test_state) {};
	KUNIT_ASSERT_NOT_NULL(test, mm);
	lru_add_drain_all();
	mmap_read_lock(mm);
	vma = find_vma(mm, address);
	if (!vma || address < vma->vm_start || address >= vma->vm_end) {
		mmap_read_unlock(mm);
		KUNIT_FAIL(test, "snapshot address is not covered by one VMA");
		return;
	}

	state->anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	pmd = pmd_offset(pud_offset(p4d_offset(pgd_offset(mm, address),
					       address), address), address);
	if (pmd_none(*pmd))
		goto out;

	ptep = pte_offset_map_lock(mm, pmd, address, &ptl);
	if (!ptep)
		goto out;
	pte = ptep_get(ptep);
	if (pte_present(pte)) {
		state->present = true;
		state->zero_page = is_zero_pfn(pte_pfn(pte));
		page = vm_normal_page(vma, address, pte);
		if (page) {
			struct folio *folio = page_folio(page);

			state->anon = folio_test_anon(folio);
			state->lru = folio_test_lru(folio);
			state->mapcount = folio_mapcount(folio);
		}
	}
	pte_unmap_unlock(ptep, ptl);
out:
	mmap_read_unlock(mm);
}

#ifdef CONFIG_RUST_ANON_PAGE_FAULT
static unsigned int anon_fault_test_count(unsigned int stage)
{
	return rust_anon_page_fault_test_count(stage);
}

static void anon_fault_test_reset(void)
{
	rust_anon_page_fault_test_reset();
}
#else
static void anon_fault_test_reset(void)
{
}
#endif

static void anon_fault_test_read_write_paths(struct kunit *test)
{
	struct anon_fault_test_state state;
	unsigned long addresses;
	long anonpages;
	char value = 0x5a;
	char readback = 0;
	vm_fault_t ret;
#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	unsigned int publishes;
#endif

	anon_fault_test_reset();
	addresses = anon_fault_test_map(test, 2 * PAGE_SIZE,
					MAP_PRIVATE | MAP_ANONYMOUS);
	anon_fault_test_disable_thp(test, addresses, 2 * PAGE_SIZE);
	anonpages = get_mm_counter_sum(current->mm, MM_ANONPAGES);

	ret = anon_fault_test_handle_locked(test, addresses, PAGE_SIZE, false);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, addresses, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.zero_page);
	KUNIT_EXPECT_FALSE(test, state.anon);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);
	KUNIT_EXPECT_EQ(test, 0UL,
			copy_from_user(&readback,
				       (void __user *)addresses, sizeof(value)));
	KUNIT_EXPECT_EQ(test, 0, readback);

	ret = anon_fault_test_handle_locked(test, addresses + PAGE_SIZE,
					    PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, addresses + PAGE_SIZE, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_FALSE(test, state.zero_page);
	KUNIT_EXPECT_TRUE(test, state.anon);
	KUNIT_EXPECT_TRUE(test, state.lru);
	KUNIT_EXPECT_EQ(test, 1, state.mapcount);
	KUNIT_EXPECT_EQ(test, anonpages + 1, state.anonpages);
	KUNIT_EXPECT_EQ(test, 0,
			copy_to_user((void __user *)(addresses + PAGE_SIZE),
				     &value, sizeof(value)));
	readback = 0;
	KUNIT_EXPECT_EQ(test, 0,
			copy_from_user(&readback,
				       (void __user *)(addresses + PAGE_SIZE),
				       sizeof(readback)));
	KUNIT_EXPECT_EQ(test, value, readback);

#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	publishes = anon_fault_test_count(RUST_ANON_FAULT_TEST_MAP_PUBLISH);
	ret = anon_fault_test_handle_locked(test, addresses + PAGE_SIZE,
					    PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, publishes,
			anon_fault_test_count(RUST_ANON_FAULT_TEST_MAP_PUBLISH));
#endif
	anon_fault_test_unmap(addresses, 2 * PAGE_SIZE);
}

static void anon_fault_test_shared_without_vm_ops(struct kunit *test)
{
	const struct vm_operations_struct *saved_ops;
	struct vm_area_struct *vma;
	struct mm_struct *mm;
	unsigned long address;
	vm_fault_t ret;

	address = anon_fault_test_map(test, PAGE_SIZE,
				      MAP_SHARED | MAP_ANONYMOUS);
	mm = current->mm;

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	saved_ops = vma->vm_ops;
	vma->vm_ops = NULL;
	mmap_write_unlock(mm);

	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);

	mmap_write_lock(mm);
	vma = find_vma(mm, address);
	KUNIT_ASSERT_NOT_NULL(test, vma);
	vma->vm_ops = saved_ops;
	mmap_write_unlock(mm);
	anon_fault_test_unmap(address, PAGE_SIZE);
}

static void anon_fault_test_unstable_address(struct kunit *test)
{
	struct anon_fault_test_state state;
	struct mm_struct *mm;
	unsigned long address;
	long anonpages;
	vm_fault_t ret;

	address = anon_fault_test_map(test, PAGE_SIZE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	mm = current->mm;
	anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);

	mm_flags_set(MMF_UNSTABLE, mm);
	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, false);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);

	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);
	mm_flags_clear(MMF_UNSTABLE, mm);

	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, false);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.zero_page);
	anon_fault_test_unmap(address, PAGE_SIZE);
}

#ifdef CONFIG_RUST_ANON_PAGE_FAULT
static void anon_fault_test_injected_failures(struct kunit *test)
{
	struct anon_fault_test_state state;
	unsigned long address;
	unsigned int before;
	unsigned int failures = 0;
	long anonpages;
	vm_fault_t ret;

	address = anon_fault_test_map(test, PAGE_SIZE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	anonpages = get_mm_counter_sum(current->mm, MM_ANONPAGES);
	anon_fault_test_reset();

#define ANON_FAULT_TEST_FAIL(stage, write, expected) do {			\
	const unsigned int anon_stage = (stage);				\
										\
	before = anon_fault_test_count(anon_stage);				\
	rust_helper_anon_fault_test_fail_next(anon_stage);			\
	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, write);	\
	failures++;								\
	KUNIT_EXPECT_EQ(test, (expected), ret & VM_FAULT_ERROR);		\
	KUNIT_EXPECT_EQ(test, before + 1,					\
			anon_fault_test_count(anon_stage));			\
	anon_fault_test_snapshot(test, address, &state);			\
	KUNIT_EXPECT_FALSE(test, state.present);				\
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);			\
} while (0)

	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_PREPARE_VMA, true,
			     VM_FAULT_OOM);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_PREPARE_LOCK, true,
			     VM_FAULT_OOM);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_PTE_ALLOC, true,
			     VM_FAULT_OOM);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_SHARED, true,
			     VM_FAULT_SIGBUS);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_ANON_PREPARE, true,
			     VM_FAULT_OOM);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_ALLOC, true,
			     VM_FAULT_OOM);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_MAP_LOCK, true, 0);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_MAP_CHANGED, true, 0);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_MAP_STABLE, true,
			     VM_FAULT_SIGBUS);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_MAP_PUBLISH, true, 0);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_ZERO_LOCK, false, 0);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_ZERO_CHANGED, false, 0);
	ANON_FAULT_TEST_FAIL(RUST_ANON_FAULT_TEST_ZERO_STABLE, false,
			     VM_FAULT_SIGBUS);
#undef ANON_FAULT_TEST_FAIL

	KUNIT_EXPECT_EQ(test, failures,
			rust_anon_page_fault_test_failure_count());
	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, 0, ret & VM_FAULT_ERROR);
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_TRUE(test, state.present);
	KUNIT_EXPECT_TRUE(test, state.anon);
	KUNIT_EXPECT_EQ(test, anonpages + 1, state.anonpages);
	anon_fault_test_unmap(address, PAGE_SIZE);
}

static void anon_fault_test_userfaultfd(struct kunit *test)
{
#ifdef CONFIG_USERFAULTFD
	struct anon_fault_test_state state;
	unsigned long address;
	unsigned int failures;
	long anonpages;
	vm_fault_t ret;
	int fd;

	address = anon_fault_test_map(test, 2 * PAGE_SIZE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	fd = rust_helper_anon_fault_test_userfaultfd_setup(
		address, address + 2 * PAGE_SIZE);
	KUNIT_ASSERT_GE(test, fd, 0);
	anonpages = get_mm_counter_sum(current->mm, MM_ANONPAGES);
	anon_fault_test_reset();

	rust_helper_anon_fault_test_fail_next(
		RUST_ANON_FAULT_TEST_ZERO_UFFD);
	ret = anon_fault_test_handle_locked(test, address, PAGE_SIZE, false);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1,
			anon_fault_test_count(RUST_ANON_FAULT_TEST_ZERO_UFFD));
	failures = rust_anon_page_fault_test_failure_count();
	KUNIT_EXPECT_EQ(test, 1, failures);
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);

	rust_helper_anon_fault_test_fail_next(
		RUST_ANON_FAULT_TEST_MAP_UFFD);
	ret = anon_fault_test_handle_locked(test, address + PAGE_SIZE,
					    PAGE_SIZE, true);
	KUNIT_EXPECT_EQ(test, VM_FAULT_SIGBUS, ret & VM_FAULT_ERROR);
	KUNIT_EXPECT_EQ(test, 1,
			anon_fault_test_count(RUST_ANON_FAULT_TEST_MAP_UFFD));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_anon_page_fault_test_failure_count());
	anon_fault_test_snapshot(test, address + PAGE_SIZE, &state);
	KUNIT_EXPECT_FALSE(test, state.present);
	KUNIT_EXPECT_EQ(test, anonpages, state.anonpages);

	KUNIT_EXPECT_EQ(test, 0, vm_munmap(address, 2 * PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
#else
	kunit_skip(test, "CONFIG_USERFAULTFD is disabled");
#endif
}
#endif

static int anon_fault_test_worker(void *data)
{
	struct anon_fault_test_worker *worker = data;
	unsigned int iteration;

	kthread_use_mm(worker->mm);
	for (iteration = 0; iteration < ANON_FAULT_TEST_ITERATIONS; iteration++) {
		struct vm_area_struct *vma;
		vm_fault_t ret;
		unsigned int attempt;

		for (attempt = 0; attempt < 4; attempt++) {
			mmap_read_lock(worker->mm);
			vma = find_vma(worker->mm, worker->address);
			if (!vma || worker->address < vma->vm_start ||
			    worker->address + PAGE_SIZE > vma->vm_end) {
				atomic_inc(&worker->errors);
				mmap_read_unlock(worker->mm);
				goto out;
			}
			ret = handle_mm_fault(vma, worker->address,
					      FAULT_FLAG_DEFAULT |
					      FAULT_FLAG_WRITE |
					      FAULT_FLAG_USER, NULL);
			if (ret & VM_FAULT_RETRY)
				continue;
			if (!(ret & VM_FAULT_COMPLETED))
				mmap_read_unlock(worker->mm);
			if (ret & VM_FAULT_ERROR)
				atomic_inc(&worker->errors);
			break;
		}
		if (attempt == 4)
			atomic_inc(&worker->errors);
		if (atomic_read(&worker->errors))
			break;
	}
out:
	kthread_unuse_mm(worker->mm);
	mmput(worker->mm);

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void anon_fault_test_concurrent(struct kunit *test)
{
	struct anon_fault_test_worker workers[ANON_FAULT_TEST_WORKERS] = {};
	struct task_struct *tasks[ANON_FAULT_TEST_WORKERS] = {};
	struct anon_fault_test_state state;
	struct mm_struct *mm;
	unsigned long address;
	long anonpages;
	unsigned int index;
	bool timed_out = false;
#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	unsigned int publishes;
#endif

	address = anon_fault_test_map(test,
				      ANON_FAULT_TEST_WORKERS * PAGE_SIZE,
				      MAP_PRIVATE | MAP_ANONYMOUS);
	anon_fault_test_disable_thp(test, address,
				    ANON_FAULT_TEST_WORKERS * PAGE_SIZE);
	mm = current->mm;
	anonpages = get_mm_counter_sum(mm, MM_ANONPAGES);
	anon_fault_test_reset();
#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	publishes = anon_fault_test_count(RUST_ANON_FAULT_TEST_MAP_PUBLISH);
#endif

	for (index = 0; index < ANON_FAULT_TEST_WORKERS; index++) {
		workers[index].mm = mm;
		workers[index].address = address + index * PAGE_SIZE;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		mmget(mm);
		tasks[index] = kthread_run(anon_fault_test_worker,
					   &workers[index],
					   "anon-page-fault-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ANON_FAULT_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 ANON_FAULT_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ANON_FAULT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	for (index = 0; index < ANON_FAULT_TEST_WORKERS; index++) {
		anon_fault_test_snapshot(test, address + index * PAGE_SIZE,
					 &state);
		KUNIT_EXPECT_TRUE(test, state.present);
		KUNIT_EXPECT_FALSE(test, state.zero_page);
		KUNIT_EXPECT_TRUE(test, state.anon);
		KUNIT_EXPECT_TRUE(test, state.lru);
	}
#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	KUNIT_EXPECT_GE(test,
			anon_fault_test_count(RUST_ANON_FAULT_TEST_MAP_PUBLISH),
			publishes + ANON_FAULT_TEST_WORKERS);
#endif
	anon_fault_test_snapshot(test, address, &state);
	KUNIT_EXPECT_EQ(test, anonpages + ANON_FAULT_TEST_WORKERS,
			state.anonpages);
	anon_fault_test_unmap(address,
			      ANON_FAULT_TEST_WORKERS * PAGE_SIZE);
}

static struct kunit_case anon_page_fault_test_cases[] = {
	KUNIT_CASE(anon_fault_test_read_write_paths),
	KUNIT_CASE(anon_fault_test_shared_without_vm_ops),
	KUNIT_CASE(anon_fault_test_unstable_address),
#ifdef CONFIG_RUST_ANON_PAGE_FAULT
	KUNIT_CASE(anon_fault_test_injected_failures),
	KUNIT_CASE(anon_fault_test_userfaultfd),
#endif
	KUNIT_CASE(anon_fault_test_concurrent),
	{}
};

static struct kunit_suite anon_page_fault_test_suite = {
	.name = "anon_page_fault",
	.test_cases = anon_page_fault_test_cases,
};

kunit_test_suite(anon_page_fault_test_suite);

MODULE_DESCRIPTION("KUnit tests for anonymous page faults");
MODULE_LICENSE("GPL");
