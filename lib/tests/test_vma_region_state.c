// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/file.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/mmap-region-rust.h>
#include <linux/sched/mm.h>
#include <linux/shmem_fs.h>

#define VMA_REGION_TEST_WORKERS 4
#define VMA_REGION_TEST_ITERATIONS 64
#define VMA_REGION_TEST_TIMEOUT (10 * HZ)

struct vma_region_test_worker_context {
	struct mm_struct *mm;
	unsigned long address;
	struct completion complete;
	atomic_t *done;
	atomic_t *errors;
};

struct vma_region_test_workers {
	struct task_struct *tasks[VMA_REGION_TEST_WORKERS];
};

static void vma_region_test_reset(void)
{
	rust_vma_region_state_test_reset();
}

static unsigned int vma_region_test_count(unsigned int stage)
{
	return rust_vma_region_state_test_count(stage);
}

static vma_flags_t vma_region_test_flags(unsigned long prot,
					 unsigned long flags)
{
	vm_flags_t legacy;
	vma_flags_t vma_flags;

	legacy = calc_vm_prot_bits(prot, 0);
	legacy |= calc_vm_flag_bits(NULL, flags);
	vma_flags = legacy_to_vma_flags(legacy);
	vma_flags_set_mask(&vma_flags, current->mm->def_vma_flags);
	vma_flags_set(&vma_flags, VMA_MAYREAD_BIT, VMA_MAYWRITE_BIT,
		      VMA_MAYEXEC_BIT);

	switch (flags & MAP_TYPE) {
	case MAP_SHARED:
		vma_flags_set(&vma_flags, VMA_SHARED_BIT, VMA_MAYSHARE_BIT);
		break;
	case MAP_PRIVATE:
		break;
	default:
		WARN_ON_ONCE(1);
		break;
	}

	return vma_flags;
}

static unsigned long vma_region_test_call(struct file *file, unsigned long addr,
					  unsigned long len, unsigned long prot,
					  unsigned long flags,
					  unsigned long pgoff)
{
	vma_flags_t vma_flags = vma_region_test_flags(prot, flags);
	unsigned long ret;

	mmap_write_lock(current->mm);
	ret = mmap_region(file, addr, len, vma_flags, pgoff, NULL);
	mmap_write_unlock(current->mm);

	return ret;
}

static unsigned long vma_region_test_find_hole(unsigned long len)
{
	unsigned long address;

	address = vm_mmap(NULL, 0, len, PROT_READ | PROT_WRITE,
			  MAP_PRIVATE | MAP_ANONYMOUS, 0);
	if (IS_ERR_VALUE(address))
		return address;
	if (vm_munmap(address, len))
		return (unsigned long)ERR_PTR(-ENOMEM);

	return address;
}

static unsigned int vma_region_test_map_count(struct mm_struct *mm)
{
	unsigned int map_count;

	mmap_read_lock(mm);
	map_count = mm->map_count;
	mmap_read_unlock(mm);

	return map_count;
}

static bool vma_region_test_intersects(struct mm_struct *mm, unsigned long addr,
				       unsigned long len)
{
	struct vm_area_struct *vma;
	bool intersects;

	mmap_read_lock(mm);
	vma = find_vma_intersection(mm, addr, addr + len);
	intersects = !!vma;
	mmap_read_unlock(mm);

	return intersects;
}

static void vma_region_test_put_file(void *data)
{
	fput(data);
}

static void vma_region_test_mdwe_rejection(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long address;
	unsigned long ret;
	unsigned int before;
	unsigned int count;
	unsigned int stage;
	bool had_mdwe;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	address = vma_region_test_find_hole(PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	before = vma_region_test_map_count(mm);

	had_mdwe = mm_flags_test(MMF_HAS_MDWE, mm);
	if (!had_mdwe)
		mm_flags_set(MMF_HAS_MDWE, mm);
	vma_region_test_reset();

	ret = vma_region_test_call(NULL, address, PAGE_SIZE,
				   PROT_READ | PROT_WRITE | PROT_EXEC,
				   MAP_PRIVATE | MAP_ANONYMOUS,
				   address >> PAGE_SHIFT);

	if (!had_mdwe)
		mm_flags_clear(MMF_HAS_MDWE, mm);

	KUNIT_EXPECT_EQ(test, -EACCES, (long)ret);
	KUNIT_EXPECT_EQ(test, before, vma_region_test_map_count(mm));
	KUNIT_EXPECT_FALSE(test,
			   vma_region_test_intersects(mm, address, PAGE_SIZE));
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_ENTRY);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_LOCK);
	KUNIT_EXPECT_EQ(test, 1, count);
	stage = RUST_VMA_REGION_STATE_TEST_DENY_WRITE_EXEC;
	count = vma_region_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_ARCH_VALIDATE);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_CREATE);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_FINALIZE);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void vma_region_test_mapping_lifecycle(struct kunit *test)
{
	struct mm_struct *mm;
	unsigned long address;
	unsigned long ret;
	unsigned int before;
	unsigned int count;
	unsigned int stage;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	address = vma_region_test_find_hole(PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	before = vma_region_test_map_count(mm);
	vma_region_test_reset();

	ret = vma_region_test_call(NULL, address, PAGE_SIZE,
				   PROT_READ | PROT_WRITE,
				   MAP_PRIVATE | MAP_ANONYMOUS,
				   address >> PAGE_SHIFT);

	KUNIT_EXPECT_EQ(test, address, ret);
	KUNIT_EXPECT_EQ(test, before + 1, vma_region_test_map_count(mm));
	KUNIT_EXPECT_TRUE(test,
			  vma_region_test_intersects(mm, address, PAGE_SIZE));
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_ENTRY);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_LOCK);
	KUNIT_EXPECT_EQ(test, 1, count);
	stage = RUST_VMA_REGION_STATE_TEST_DENY_WRITE_EXEC;
	count = vma_region_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_ARCH_VALIDATE);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_WRITABLE_MAP);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_CREATE);
	KUNIT_EXPECT_EQ(test, 1, count);
	stage = RUST_VMA_REGION_STATE_TEST_WRITABLE_UNMAP;
	count = vma_region_test_count(stage);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_FINALIZE);
	KUNIT_EXPECT_EQ(test, 1, count);

	KUNIT_ASSERT_EQ(test, 0, vm_munmap(address, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before, vma_region_test_map_count(mm));
	KUNIT_EXPECT_FALSE(test,
			   vma_region_test_intersects(mm, address, PAGE_SIZE));
}

static void vma_region_test_writable_file_rollback(struct kunit *test)
{
	struct mm_struct *mm;
	struct file *file;
	unsigned long address;
	unsigned long ret;
	unsigned int before;
	unsigned int count;
	unsigned int stage;
	int ret_add_action;

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	mm = current->mm;
	address = vma_region_test_find_hole(PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(address));
	file = shmem_file_setup("[vma-region-state]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, file);
	ret_add_action = kunit_add_action(test, vma_region_test_put_file, file);
	KUNIT_ASSERT_EQ(test, 0, ret_add_action);

	before = vma_region_test_map_count(mm);
	vma_region_test_reset();
	rust_vma_region_state_test_fail_next(RUST_VMA_REGION_STATE_TEST_CREATE);

	ret = vma_region_test_call(file, address, PAGE_SIZE,
				   PROT_READ | PROT_WRITE, MAP_SHARED, 0);

	KUNIT_EXPECT_EQ(test, -ENOMEM, (long)ret);
	KUNIT_EXPECT_EQ(test, before, vma_region_test_map_count(mm));
	KUNIT_EXPECT_FALSE(test,
			   vma_region_test_intersects(mm, address, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&file->f_mapping->i_mmap_writable));
	KUNIT_EXPECT_EQ(test, 1, rust_vma_region_state_test_failures());
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_WRITABLE_MAP);
	KUNIT_EXPECT_EQ(test, 1, count);
	stage = RUST_VMA_REGION_STATE_TEST_WRITABLE_UNMAP;
	count = vma_region_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_FINALIZE);
	KUNIT_EXPECT_EQ(test, 1, count);

	vma_region_test_reset();
	ret = vma_region_test_call(file, address, PAGE_SIZE,
				   PROT_READ | PROT_WRITE, MAP_SHARED, 0);

	KUNIT_EXPECT_EQ(test, address, ret);
	KUNIT_EXPECT_EQ(test, before + 1, vma_region_test_map_count(mm));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&file->f_mapping->i_mmap_writable));
	KUNIT_EXPECT_EQ(test, 0, rust_vma_region_state_test_failures());
	KUNIT_ASSERT_EQ(test, 0, vm_munmap(address, PAGE_SIZE));
	KUNIT_EXPECT_EQ(test, before, vma_region_test_map_count(mm));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&file->f_mapping->i_mmap_writable));
}

static int vma_region_test_worker(void *data)
{
	struct vma_region_test_worker_context *context = data;
	unsigned int iteration;
	unsigned long ret;
	vma_flags_t vma_flags;

	kthread_use_mm(context->mm);

	for (iteration = 0; iteration < VMA_REGION_TEST_ITERATIONS;
	     iteration++) {
		vma_flags = vma_region_test_flags(PROT_READ | PROT_WRITE,
						  MAP_PRIVATE | MAP_ANONYMOUS);
		mmap_write_lock(context->mm);
		ret = mmap_region(NULL, context->address, PAGE_SIZE, vma_flags,
				  context->address >> PAGE_SHIFT, NULL);
		mmap_write_unlock(context->mm);
		if (ret != context->address ||
		    vm_munmap(context->address, PAGE_SIZE)) {
			atomic_inc(context->errors);
			break;
		}
	}

	atomic_inc(context->done);
	complete(&context->complete);
	while (!kthread_should_stop())
		schedule();

	kthread_unuse_mm(context->mm);
	return 0;
}

static void vma_region_test_stop_workers(void *data)
{
	struct vma_region_test_workers *workers = data;
	unsigned int index;

	for (index = 0; index < VMA_REGION_TEST_WORKERS; index++) {
		if (!IS_ERR_OR_NULL(workers->tasks[index]))
			kthread_stop(workers->tasks[index]);
	}
}

static void vma_region_test_concurrent(struct kunit *test)
{
	struct vma_region_test_worker_context *contexts;
	struct vma_region_test_workers *workers;
	unsigned long base;
	unsigned long timeout;
	unsigned int before;
	unsigned int index;
	unsigned int count;
	atomic_t done;
	atomic_t errors;
	int ret;

	if (num_online_cpus() < VMA_REGION_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
	base = vma_region_test_find_hole((2 * VMA_REGION_TEST_WORKERS - 1) *
					 PAGE_SIZE);
	KUNIT_ASSERT_FALSE(test, IS_ERR_VALUE(base));
	before = vma_region_test_map_count(current->mm);

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	contexts = kunit_kcalloc(test, VMA_REGION_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);

	ret = kunit_add_action_or_reset(test, vma_region_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	atomic_set(&done, 0);
	atomic_set(&errors, 0);
	vma_region_test_reset();

	for (index = 0; index < VMA_REGION_TEST_WORKERS; index++) {
		init_completion(&contexts[index].complete);
		contexts[index].mm = current->mm;
		contexts[index].address = base + index * 2 * PAGE_SIZE;
		contexts[index].done = &done;
		contexts[index].errors = &errors;
		workers->tasks[index] = kthread_run(vma_region_test_worker,
						    &contexts[index],
						    "vma-region-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(workers->tasks[index]));
	}

	for (index = 0; index < VMA_REGION_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&contexts[index].complete,
						      VMA_REGION_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, VMA_REGION_TEST_WORKERS, atomic_read(&done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, before, vma_region_test_map_count(current->mm));
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_ENTRY);
	KUNIT_EXPECT_EQ(test,
			VMA_REGION_TEST_WORKERS * VMA_REGION_TEST_ITERATIONS,
			count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_CREATE);
	KUNIT_EXPECT_EQ(test,
			VMA_REGION_TEST_WORKERS * VMA_REGION_TEST_ITERATIONS,
			count);
	count = vma_region_test_count(RUST_VMA_REGION_STATE_TEST_FINALIZE);
	KUNIT_EXPECT_EQ(test,
			VMA_REGION_TEST_WORKERS * VMA_REGION_TEST_ITERATIONS,
			count);

	kunit_remove_action(test, vma_region_test_stop_workers, workers);
	vma_region_test_stop_workers(workers);
}

static struct kunit_case vma_region_state_test_cases[] = {
	KUNIT_CASE(vma_region_test_mdwe_rejection),
	KUNIT_CASE(vma_region_test_mapping_lifecycle),
	KUNIT_CASE(vma_region_test_writable_file_rollback),
	KUNIT_CASE(vma_region_test_concurrent),
	{}
};

static struct kunit_suite vma_region_state_test_suite = {
	.name = "vma-region-state",
	.test_cases = vma_region_state_test_cases,
};

kunit_test_suite(vma_region_state_test_suite);
