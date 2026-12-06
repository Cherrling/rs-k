// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/kallsyms.h>
#include <linux/mm.h>
#include <linux/string.h>
#include <linux/vmalloc-area-lifecycle-rust.h>
#include <linux/vmalloc.h>
#include <linux/workqueue.h>

#define VMALLOC_AREA_WORKERS 4
#define VMALLOC_AREA_ITERATIONS 32
#define VMALLOC_AREA_SPARSE_ITERATIONS 16
#define VMALLOC_AREA_TIMEOUT_MS 5000

struct vmalloc_area_worker {
	struct work_struct work;
	struct completion done;
	int error;
};

static void vmap_vunmap_entry(struct kunit *test)
{
	struct page *pages[2];
	void *addr;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(pages); index++) {
		pages[index] = alloc_page(GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, pages[index]);
	}

	addr = vmap(pages, ARRAY_SIZE(pages), VM_MAP, PAGE_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	memset(addr, 0x5a, PAGE_SIZE * ARRAY_SIZE(pages));
	KUNIT_EXPECT_EQ(test, 0x5au, *(u8 *)(addr + PAGE_SIZE - 1));
	KUNIT_EXPECT_EQ(test, 0x5au, *(u8 *)(addr + 2 * PAGE_SIZE - 1));
	vunmap(addr);

	for (index = 0; index < ARRAY_SIZE(pages); index++)
		__free_page(pages[index]);
}

static void vfree_entry(struct kunit *test)
{
	size_t size = 2 * PAGE_SIZE;
	u8 *addr;

	addr = vmalloc(size);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	addr[0] = 0x3c;
	addr[size - 1] = 0xc3;
	KUNIT_EXPECT_EQ(test, 0x3cu, addr[0]);
	KUNIT_EXPECT_EQ(test, 0xc3u, addr[size - 1]);
	vfree(addr);
}

static void reserved_area_entry(struct kunit *test)
{
	struct vm_struct *area;

	area = get_vm_area_caller(PAGE_SIZE, VM_IOREMAP, __func__);
	KUNIT_ASSERT_NOT_NULL(test, area);
	KUNIT_EXPECT_PTR_EQ(test, area, find_vm_area(area->addr));
	KUNIT_EXPECT_NE(test, 0, area->flags & VM_IOREMAP);
	free_vm_area(area);
}

static void null_and_zero_entry(struct kunit *test)
{
	struct page *page;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	KUNIT_EXPECT_PTR_EQ(test, NULL, vmap(&page, 0, VM_MAP, PAGE_KERNEL));
	vfree(NULL);
	vunmap(NULL);

	__free_page(page);
}

static void invalid_flags_entry(struct kunit *test)
{
	struct page *page;
	void *addr;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	kunit_warning_suppress(test)
	{
		addr = vmap(&page, 1, VM_FLUSH_RESET_PERMS, PAGE_KERNEL);
		KUNIT_EXPECT_PTR_EQ(test, NULL, addr);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	kunit_warning_suppress(test)
	{
		addr = vmap(&page, 1, VM_MAP | VM_NO_GUARD, PAGE_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, addr);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
	vunmap(addr);

	__free_page(page);
}

static void sparse_map_unmap_entry(struct kunit *test)
{
	struct vm_struct *area;
	struct page *pages[2];
	unsigned long start;
	int ret;

	pages[0] = alloc_page(GFP_KERNEL);
	pages[1] = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pages[0]);
	KUNIT_ASSERT_NOT_NULL(test, pages[1]);

	area = get_vm_area_caller(ARRAY_SIZE(pages) * PAGE_SIZE, VM_SPARSE,
				  __func__);
	KUNIT_ASSERT_NOT_NULL(test, area);
	start = (unsigned long)area->addr;

	ret = vm_area_map_pages(area, start,
				start + ARRAY_SIZE(pages) * PAGE_SIZE, pages);
	KUNIT_ASSERT_EQ(test, 0, ret);
	memset(area->addr, 0xa5, ARRAY_SIZE(pages) * PAGE_SIZE);
	KUNIT_EXPECT_EQ(test, 0xa5u, *(u8 *)(area->addr + PAGE_SIZE - 1));
	KUNIT_EXPECT_EQ(test, 0xa5u, *(u8 *)(area->addr + 2 * PAGE_SIZE - 1));

	vm_area_unmap_pages(area, start, start + ARRAY_SIZE(pages) * PAGE_SIZE);
	free_vm_area(area);
	__free_page(pages[1]);
	__free_page(pages[0]);
}

static void sparse_invalid_state_entry(struct kunit *test)
{
	struct vm_struct *area;
	struct page *pages[1];
	unsigned long area_start;
	unsigned long end;
	int ret;

	pages[0] = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pages[0]);
	area = get_vm_area_caller(PAGE_SIZE, VM_SPARSE, __func__);
	KUNIT_ASSERT_NOT_NULL(test, area);
	area_start = (unsigned long)area->addr;

	area->flags |= VM_FLUSH_RESET_PERMS;
	kunit_warning_suppress(test)
	{
		ret = vm_area_map_pages(area, area_start,
					area_start + PAGE_SIZE, pages);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
	area->flags &= ~VM_FLUSH_RESET_PERMS;

	area->flags |= VM_NO_GUARD;
	kunit_warning_suppress(test)
	{
		ret = vm_area_map_pages(area, area_start,
					area_start + PAGE_SIZE, pages);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
	area->flags &= ~VM_NO_GUARD;

	area->flags &= ~VM_SPARSE;
	kunit_warning_suppress(test)
	{
		ret = vm_area_map_pages(area, area_start,
					area_start + PAGE_SIZE, pages);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
	area->flags |= VM_SPARSE;

	end = area_start + area->size + PAGE_SIZE;
	ret = vm_area_map_pages(area, area_start, end, pages);
	KUNIT_EXPECT_EQ(test, -ERANGE, ret);

	end = area_start + ((totalram_pages() + 1) << PAGE_SHIFT);
	ret = vm_area_map_pages(area, area_start, end, pages);
	KUNIT_EXPECT_EQ(test, -E2BIG, ret);

	vm_area_unmap_pages(area, area_start, area_start + 2 * PAGE_SIZE);
	free_vm_area(area);
	__free_page(pages[0]);
}

static void vmalloc_area_worker(struct work_struct *work)
{
	struct vmalloc_area_worker *worker =
		container_of(work, struct vmalloc_area_worker, work);
	unsigned int index;

	for (index = 0; index < VMALLOC_AREA_ITERATIONS; index++) {
		struct page *page;
		void *vmap_addr;
		u8 *vfree_addr;

		page = alloc_page(GFP_KERNEL);
		if (!page) {
			worker->error = -ENOMEM;
			break;
		}

		vmap_addr = vmap(&page, 1, VM_MAP, PAGE_KERNEL);
		if (!vmap_addr) {
			__free_page(page);
			worker->error = -ENOMEM;
			break;
		}
		*(u8 *)vmap_addr = index;
		vunmap(vmap_addr);
		__free_page(page);

		vfree_addr = vmalloc(PAGE_SIZE);
		if (!vfree_addr) {
			worker->error = -ENOMEM;
			break;
		}
		vfree_addr[0] = ~index;
		vfree(vfree_addr);
	}

	complete(&worker->done);
}

static void vmalloc_area_sparse_worker(struct work_struct *work)
{
	struct vmalloc_area_worker *worker =
		container_of(work, struct vmalloc_area_worker, work);
	unsigned int index;

	for (index = 0; index < VMALLOC_AREA_SPARSE_ITERATIONS; index++) {
		struct vm_struct *area;
		struct page *page;
		unsigned long start;
		int ret;

		page = alloc_page(GFP_KERNEL);
		if (!page) {
			worker->error = -ENOMEM;
			break;
		}

		area = get_vm_area_caller(PAGE_SIZE, VM_SPARSE, __func__);
		if (!area) {
			__free_page(page);
			worker->error = -ENOMEM;
			break;
		}
		start = (unsigned long)area->addr;
		ret = vm_area_map_pages(area, start, start + PAGE_SIZE, &page);
		if (ret) {
			free_vm_area(area);
			__free_page(page);
			worker->error = ret;
			break;
		}
		*(u8 *)area->addr = index;
		vm_area_unmap_pages(area, start, start + PAGE_SIZE);
		free_vm_area(area);
		__free_page(page);
	}

	complete(&worker->done);
}

static void concurrent_entry(struct kunit *test)
{
	struct vmalloc_area_worker *workers;
	unsigned int index;

	workers = kunit_kcalloc(test, VMALLOC_AREA_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < VMALLOC_AREA_WORKERS; index++) {
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, vmalloc_area_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < VMALLOC_AREA_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(VMALLOC_AREA_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

static void sparse_concurrent_entry(struct kunit *test)
{
	struct vmalloc_area_worker *workers;
	unsigned int index;

	workers = kunit_kcalloc(test, VMALLOC_AREA_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < VMALLOC_AREA_WORKERS; index++) {
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, vmalloc_area_sparse_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < VMALLOC_AREA_WORKERS; index++) {
		unsigned long timeout =
			msecs_to_jiffies(VMALLOC_AREA_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

#ifdef CONFIG_RUST_VMALLOC_AREA_LIFECYCLE
#ifdef CONFIG_RUST_VMALLOC_AREA_STATE
static void sparse_failure_retry_entry(struct kunit *test)
{
	struct vm_struct *area;
	struct page *page;
	unsigned long start;
	unsigned int stage;
	int ret;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	area = get_vm_area_caller(PAGE_SIZE, VM_SPARSE, __func__);
	KUNIT_ASSERT_NOT_NULL(test, area);
	start = (unsigned long)area->addr;

	rust_helper_vmalloc_area_test_reset();
	stage = RUST_VMALLOC_AREA_TEST_FAIL_STATE_MAP;
	rust_helper_vmalloc_area_test_fail_next(stage);
	ret = vm_area_map_pages(area, start, start + PAGE_SIZE, &page);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_helper_vmalloc_area_test_failure_count());

	ret = vm_area_map_pages(area, start, start + PAGE_SIZE, &page);
	KUNIT_ASSERT_EQ(test, 0, ret);
	vm_area_unmap_pages(area, start, start + PAGE_SIZE);
	free_vm_area(area);
	__free_page(page);
	rust_helper_vmalloc_area_test_reset();
}
#endif

static void caller_propagation_entry(struct kunit *test)
{
	struct page *page;
	void *addr;
	unsigned long recorded;
#ifdef CONFIG_KALLSYMS_ALL
	const char *symbol;
	char namebuf[KSYM_NAME_LEN];
	char *modname;
#endif

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	rust_helper_vmalloc_area_test_reset();
	rust_helper_vmalloc_area_test_track_caller();
	addr = vmap(&page, 1, VM_MAP, PAGE_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	recorded = rust_helper_vmalloc_area_test_last_caller();
	KUNIT_ASSERT_NE(test, 0, recorded);
#ifdef CONFIG_KALLSYMS_ALL
	symbol = kallsyms_lookup(recorded, NULL, NULL, &modname, namebuf);
	KUNIT_ASSERT_NOT_NULL(test, symbol);
	KUNIT_EXPECT_NULL(test, modname);
	KUNIT_EXPECT_STREQ(test, "caller_propagation_entry", symbol);
#endif
	vunmap(addr);
	__free_page(page);
	rust_helper_vmalloc_area_test_reset();
}

static void failure_entry(struct kunit *test)
{
	struct page *page;
	void *addr;
	unsigned int stage;

	page = alloc_page(GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	rust_helper_vmalloc_area_test_reset();
	stage = RUST_VMALLOC_AREA_TEST_FAIL_AREA;
	rust_helper_vmalloc_area_test_fail_next(stage);
	addr = vmap(&page, 1, VM_MAP, PAGE_KERNEL);
	KUNIT_EXPECT_PTR_EQ(test, NULL, addr);
	KUNIT_EXPECT_EQ(test, 1, rust_helper_vmalloc_area_test_failure_count());

	rust_helper_vmalloc_area_test_reset();
	stage = RUST_VMALLOC_AREA_TEST_FAIL_MAP;
	rust_helper_vmalloc_area_test_fail_next(stage);
	addr = vmap(&page, 1, VM_MAP, PAGE_KERNEL);
	KUNIT_EXPECT_PTR_EQ(test, NULL, addr);
	KUNIT_EXPECT_EQ(test, 1, rust_helper_vmalloc_area_test_failure_count());

	rust_helper_vmalloc_area_test_reset();
	addr = vmap(&page, 1, VM_MAP, PAGE_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	vunmap(addr);
	__free_page(page);
}
#endif

static struct kunit_case vmalloc_area_lifecycle_test_cases[] = {
	KUNIT_CASE(vmap_vunmap_entry),
	KUNIT_CASE(vfree_entry),
	KUNIT_CASE(reserved_area_entry),
	KUNIT_CASE(null_and_zero_entry),
	KUNIT_CASE(invalid_flags_entry),
	KUNIT_CASE(sparse_map_unmap_entry),
	KUNIT_CASE(sparse_invalid_state_entry),
	KUNIT_CASE(sparse_concurrent_entry),
#ifdef CONFIG_RUST_VMALLOC_AREA_LIFECYCLE
	KUNIT_CASE(caller_propagation_entry),
	KUNIT_CASE(failure_entry),
#endif
#ifdef CONFIG_RUST_VMALLOC_AREA_STATE
	KUNIT_CASE(sparse_failure_retry_entry),
#endif
	KUNIT_CASE(concurrent_entry),
	{}
};

static struct kunit_suite vmalloc_area_lifecycle_test_suite = {
	.name = "vmalloc_area_lifecycle",
	.test_cases = vmalloc_area_lifecycle_test_cases,
};

kunit_test_suite(vmalloc_area_lifecycle_test_suite);
