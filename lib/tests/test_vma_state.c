// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mmap_lock.h>
#include <linux/mm.h>
#include <linux/sched.h>

#define VMA_STATE_TEST_TIMEOUT_MS 30000
#define VMA_STATE_TEST_WORKERS 4
#define VMA_STATE_TEST_UPDATES 1000

static bool vma_state_test_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(VMA_STATE_TEST_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static struct vm_area_struct *vma_state_test_alloc(struct kunit *test)
{
	struct mm_struct *mm = mm_alloc();
	struct vm_area_struct *vma;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	vma = vm_area_alloc(mm);
	if (!vma) {
		mmput(mm);
		KUNIT_FAIL(test, "failed to allocate a VMA");
		return NULL;
	}

	return vma;
}

static void vma_state_test_free(struct kunit *test, struct vm_area_struct *vma)
{
	struct mm_struct *mm = vma->vm_mm;

	vm_area_free(vma);
	mmput(mm);
}

static void vma_state_test_init_fields(struct kunit *test)
{
	struct vm_area_struct storage;
	struct mm_struct *mm = mm_alloc();

	KUNIT_ASSERT_NOT_NULL(test, mm);
	memset(&storage, 0xa5, sizeof(storage));
	vma_init(&storage, mm);

	KUNIT_EXPECT_PTR_EQ(test, mm, storage.vm_mm);
	KUNIT_EXPECT_PTR_EQ(test, &vma_dummy_vm_ops, storage.vm_ops);
	KUNIT_EXPECT_TRUE(test, list_empty(&storage.anon_vma_chain));
	KUNIT_EXPECT_TRUE(test, vma_flags_empty(&storage.flags));
#ifdef CONFIG_PER_VMA_LOCK
	KUNIT_EXPECT_EQ(test, UINT_MAX, storage.vm_lock_seq);
	KUNIT_EXPECT_EQ(test, 0, refcount_read(&storage.vm_refcnt));
#endif

	mmput(mm);
}

static void vma_state_test_flags_init(struct kunit *test)
{
	struct vm_area_struct *vma = vma_state_test_alloc(test);

	if (!vma)
		return;

	vm_flags_init(vma, VM_READ | VM_WRITE);
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_EXEC_BIT));
	KUNIT_EXPECT_EQ(test, 2, vma_flags_count(&vma->flags));

	vm_flags_init(vma, VM_EXEC);
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_EXEC_BIT));
	KUNIT_EXPECT_EQ(test, 1, vma_flags_count(&vma->flags));

	vma_state_test_free(test, vma);
}

static void vma_state_test_flags_reset(struct kunit *test)
{
	struct vm_area_struct *vma = vma_state_test_alloc(test);
	struct mm_struct *mm;

	if (!vma)
		return;

	mm = vma->vm_mm;
	vm_flags_init(vma, VM_WRITE | VM_DONTDUMP);
	mmap_write_lock(mm);
	vma_start_write(vma);
	vm_flags_reset(vma, VM_READ | VM_MAYREAD);
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_MAYREAD_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_DONTDUMP_BIT));
	KUNIT_EXPECT_EQ(test, 2, vma_flags_count(&vma->flags));
	mmap_write_unlock(mm);

	vma_state_test_free(test, vma);
}

static void vma_state_test_flags_reset_once(struct kunit *test)
{
	vma_flags_t flags = mk_vma_flags(VMA_READ_BIT, VMA_MAYREAD_BIT);
	struct vm_area_struct *vma = vma_state_test_alloc(test);
	struct mm_struct *mm;

	if (!vma)
		return;

	mm = vma->vm_mm;
	vm_flags_init(vma, VM_WRITE | VM_DONTDUMP);
	mmap_write_lock(mm);
	vma_start_write(vma);
	vma_flags_reset_once(vma, &flags);
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_MAYREAD_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_DONTDUMP_BIT));
	KUNIT_EXPECT_TRUE(test, vma_flags_same_pair(&vma->flags, &flags));
	mmap_write_unlock(mm);

	vma_state_test_free(test, vma);
}

static void vma_state_test_flags_mod_unlocked(struct kunit *test)
{
	struct vm_area_struct *vma = vma_state_test_alloc(test);

	if (!vma)
		return;

	vm_flags_init(vma, VM_READ | VM_DONTDUMP);
	__vm_flags_mod(vma, VM_WRITE | VM_EXEC, VM_READ | VM_DONTDUMP);
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_EXEC_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_DONTDUMP_BIT));
	KUNIT_EXPECT_EQ(test, 2, vma_flags_count(&vma->flags));

	vma_state_test_free(test, vma);
}

static void vma_state_test_flags_mod_locked(struct kunit *test)
{
	struct vm_area_struct *vma = vma_state_test_alloc(test);
	struct mm_struct *mm;

	if (!vma)
		return;

	mm = vma->vm_mm;
	vm_flags_init(vma, VM_READ | VM_DONTDUMP);
	mmap_write_lock(mm);
	vm_flags_mod(vma, VM_WRITE | VM_EXEC, VM_READ | VM_DONTDUMP);
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_READ_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_WRITE_BIT));
	KUNIT_EXPECT_TRUE(test, vma_test(vma, VMA_EXEC_BIT));
	KUNIT_EXPECT_FALSE(test, vma_test(vma, VMA_DONTDUMP_BIT));
	KUNIT_EXPECT_EQ(test, 2, vma_flags_count(&vma->flags));
	mmap_write_unlock(mm);

	vma_state_test_free(test, vma);
}

#ifdef CONFIG_RUST_VMA_STATE
static void vma_state_test_stage_order(struct kunit *test)
{
	vma_flags_t flags = mk_vma_flags(VMA_READ_BIT, VMA_MAYREAD_BIT);
	struct vm_area_struct storage;
	struct mm_struct *mm = mm_alloc();
	unsigned int stage;

	KUNIT_ASSERT_NOT_NULL(test, mm);
	rust_vma_state_test_reset();
	vma_init(&storage, mm);
	vm_flags_init(&storage, VM_WRITE);

	mmap_write_lock(mm);
	vma_start_write(&storage);
	vm_flags_reset(&storage, VM_READ);
	vma_flags_reset_once(&storage, &flags);
	vm_flags_set(&storage, VM_EXEC);
	vm_flags_clear(&storage, VM_EXEC);
	vm_flags_mod(&storage, VM_WRITE, VM_READ);
	mmap_write_unlock(mm);
	__vm_flags_mod(&storage, VM_EXEC, VM_WRITE);

	for (stage = 0; stage < RUST_VMA_STATE_STAGE_COUNT; stage++)
		KUNIT_EXPECT_EQ(test, 1, rust_vma_state_test_count(stage));
	stage = RUST_VMA_STATE_STAGE_COUNT;
	KUNIT_EXPECT_EQ(test, 0, rust_vma_state_test_count(stage));

	mmput(mm);
}

static void vma_state_test_failure_injection(struct kunit *test)
{
	struct vm_area_struct *vma = vma_state_test_alloc(test);
	struct mm_struct *mm;

	if (!vma)
		return;

	mm = vma->vm_mm;
	rust_vma_state_test_reset();
	rust_vma_state_test_fail_next(RUST_VMA_STATE_STAGE_FLAGS_SET_RETURN);
	mmap_write_lock(mm);
	vm_flags_set(vma, VM_READ);
	mmap_write_unlock(mm);
	KUNIT_EXPECT_EQ(test, 1, rust_vma_state_test_failure_count());

	rust_vma_state_test_fail_next(RUST_VMA_STATE_STAGE_VMA_INIT_ENTRY);
	vma_init(vma, mm);
	KUNIT_EXPECT_EQ(test, 2, rust_vma_state_test_failure_count());

	vma_state_test_free(test, vma);
}
#endif

struct vma_state_worker {
	struct mm_struct *mm;
	struct task_struct *task;
	atomic_t ready;
	atomic_t start;
	atomic_t done;
	atomic_t failures;
};

static int vma_state_worker(void *data)
{
	struct vma_state_worker *worker = data;
	struct vm_area_struct vma;
	unsigned int iteration;

	atomic_inc(&worker->ready);
	while (!atomic_read(&worker->start)) {
		if (kthread_should_stop())
			return 0;
		cpu_relax();
	}

	for (iteration = 0; iteration < VMA_STATE_TEST_UPDATES; iteration++) {
		vma_init(&vma, worker->mm);
		vm_flags_init(&vma, VM_READ | VM_DONTDUMP);
		if (!vma_test(&vma, VMA_READ_BIT))
			atomic_inc(&worker->failures);
		__vm_flags_mod(&vma, VM_WRITE, VM_READ | VM_DONTDUMP);
		if (!vma_test(&vma, VMA_WRITE_BIT) ||
		    vma_test(&vma, VMA_READ_BIT) ||
		    vma_test(&vma, VMA_DONTDUMP_BIT))
			atomic_inc(&worker->failures);
	}

	atomic_inc(&worker->done);
	return 0;
}

static void vma_state_test_concurrent_workers(struct kunit *test)
{
	struct vma_state_worker workers[VMA_STATE_TEST_WORKERS];
	struct mm_struct *mm;
	int failures = 0;
	int created = 0;
	int i;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent VMA state needs two online CPUs");

	mm = mm_alloc();
	KUNIT_ASSERT_NOT_NULL(test, mm);
	memset(workers, 0, sizeof(workers));

	for (i = 0; i < VMA_STATE_TEST_WORKERS; i++) {
		workers[i].mm = mm;
		atomic_set(&workers[i].ready, 0);
		atomic_set(&workers[i].start, 0);
		atomic_set(&workers[i].done, 0);
		atomic_set(&workers[i].failures, 0);
		workers[i].task = kthread_run(vma_state_worker, &workers[i],
					      "vma-state-%d", i);
		if (IS_ERR(workers[i].task)) {
			workers[i].task = NULL;
			break;
		}
		created++;
	}

	if (created != VMA_STATE_TEST_WORKERS) {
		for (i = 0; i < created; i++) {
			atomic_set(&workers[i].start, 1);
			kthread_stop(workers[i].task);
		}
		mmput(mm);
		KUNIT_FAIL(test, "failed to create all VMA state workers");
		return;
	}

	for (i = 0; i < VMA_STATE_TEST_WORKERS; i++)
		if (!vma_state_test_wait_for(&workers[i].ready, 1))
			break;
	if (i != VMA_STATE_TEST_WORKERS) {
		for (i = 0; i < VMA_STATE_TEST_WORKERS; i++)
			kthread_stop(workers[i].task);
		mmput(mm);
		KUNIT_FAIL(test, "VMA state workers did not become ready");
		return;
	}

	for (i = 0; i < VMA_STATE_TEST_WORKERS; i++)
		atomic_set(&workers[i].start, 1);
	for (i = 0; i < VMA_STATE_TEST_WORKERS; i++)
		if (!vma_state_test_wait_for(&workers[i].done, 1))
			break;
	if (i != VMA_STATE_TEST_WORKERS) {
		for (i = 0; i < VMA_STATE_TEST_WORKERS; i++)
			kthread_stop(workers[i].task);
		mmput(mm);
		KUNIT_FAIL(test, "VMA state workers did not complete");
		return;
	}

	for (i = 0; i < VMA_STATE_TEST_WORKERS; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(workers[i].task));
		failures += atomic_read(&workers[i].failures);
	}

	KUNIT_EXPECT_EQ(test, 0, failures);
	mmput(mm);
}

static struct kunit_case vma_state_test_cases[] = {
	KUNIT_CASE(vma_state_test_init_fields),
	KUNIT_CASE(vma_state_test_flags_init),
	KUNIT_CASE(vma_state_test_flags_reset),
	KUNIT_CASE(vma_state_test_flags_reset_once),
	KUNIT_CASE(vma_state_test_flags_mod_unlocked),
	KUNIT_CASE(vma_state_test_flags_mod_locked),
#ifdef CONFIG_RUST_VMA_STATE
	KUNIT_CASE(vma_state_test_stage_order),
	KUNIT_CASE(vma_state_test_failure_injection),
#endif
	KUNIT_CASE(vma_state_test_concurrent_workers),
	{}
};

static struct kunit_suite vma_state_test_suite = {
	.name = "vma_state",
	.test_cases = vma_state_test_cases,
};

kunit_test_suite(vma_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for VMA construction and flag state");
MODULE_LICENSE("GPL");
