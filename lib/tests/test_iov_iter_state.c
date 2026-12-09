// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/bvec.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/folio_queue.h>
#include <linux/fs.h>
#include <linux/iov-iter-state-rust.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/sched.h>
#include <linux/uio.h>

#define IOV_ITER_TEST_WORKERS 4
#define IOV_ITER_TEST_ROUNDS 128
#define IOV_ITER_TEST_TIMEOUT (5 * HZ)

struct iov_iter_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static void iov_iter_test_initializers(struct kunit *test)
{
	struct iovec iovec[2] = {
		{ .iov_len = 10 },
		{ .iov_len = 20 },
	};
	struct kvec kvec[2] = {
		{ .iov_len = 30 },
		{ .iov_len = 40 },
	};
	struct bio_vec bvec[2] = {
		{ .bv_len = 50 },
		{ .bv_len = 60 },
	};
	struct folio_queue *folioq;
	struct xarray xarray = {};
	struct iov_iter_state state;
	struct iov_iter iter;

	iov_iter_init(&iter, ITER_DEST, iovec, ARRAY_SIZE(iovec), 30);
	KUNIT_EXPECT_EQ(test, ITER_IOVEC, iter.iter_type);
	KUNIT_EXPECT_FALSE(test, iter.data_source);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 30U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, (const void *)iovec,
			    (const void *)iter.__iov);

	iov_iter_save_state(&iter, &state);
	iov_iter_advance(&iter, 12);
	KUNIT_EXPECT_EQ(test, 1UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 2U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &iovec[1], iter.__iov);
	iov_iter_restore(&iter, &state);
	KUNIT_EXPECT_EQ(test, 30U, iter.count);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 0U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, (const void *)iovec,
			    (const void *)iter.__iov);

	iov_iter_kvec(&iter, ITER_SOURCE, kvec, ARRAY_SIZE(kvec), 70);
	KUNIT_EXPECT_EQ(test, ITER_KVEC, iter.iter_type);
	KUNIT_EXPECT_TRUE(test, iter.data_source);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 70U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, (const void *)kvec, (const void *)iter.kvec);

	iov_iter_bvec(&iter, ITER_DEST, bvec, ARRAY_SIZE(bvec), 110);
	KUNIT_EXPECT_EQ(test, ITER_BVEC, iter.iter_type);
	KUNIT_EXPECT_FALSE(test, iter.data_source);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 110U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, (const void *)bvec, (const void *)iter.bvec);

	folioq = kunit_kzalloc(test, sizeof(*folioq), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, folioq);
	iov_iter_folio_queue(&iter, ITER_DEST, folioq, 2, 3, 4096);
	KUNIT_EXPECT_EQ(test, ITER_FOLIOQ, iter.iter_type);
	KUNIT_EXPECT_EQ(test, 2, iter.folioq_slot);
	KUNIT_EXPECT_EQ(test, 3U, iter.iov_offset);
	KUNIT_EXPECT_EQ(test, 4096U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, folioq, iter.folioq);

	iov_iter_xarray(&iter, ITER_DEST, &xarray, 1234, 8192);
	KUNIT_EXPECT_EQ(test, ITER_XARRAY, iter.iter_type);
	KUNIT_EXPECT_EQ(test, 1234, iter.xarray_start);
	KUNIT_EXPECT_EQ(test, 8192U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, &xarray, iter.xarray);

	iov_iter_discard(&iter, ITER_DEST, 512);
	KUNIT_EXPECT_EQ(test, ITER_DISCARD, iter.iter_type);
	KUNIT_EXPECT_FALSE(test, iter.data_source);
	KUNIT_EXPECT_EQ(test, 512U, iter.count);
}

static void iov_iter_test_kvec_transitions(struct kunit *test)
{
	struct kvec kvec[3] = {
		{ .iov_len = 4 },
		{ .iov_len = 6 },
		{ .iov_len = 8 },
	};
	struct iov_iter iter;

	iov_iter_kvec(&iter, ITER_DEST, kvec, ARRAY_SIZE(kvec), 18);

	iov_iter_advance(&iter, 5);
	KUNIT_EXPECT_EQ(test, 13U, iter.count);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 1U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &kvec[1], iter.kvec);

	iov_iter_advance(&iter, 7);
	KUNIT_EXPECT_EQ(test, 6U, iter.count);
	KUNIT_EXPECT_EQ(test, 1UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 2U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &kvec[2], iter.kvec);
	KUNIT_EXPECT_EQ(test, 6U, iov_iter_single_seg_count(&iter));

	iov_iter_revert(&iter, 2);
	KUNIT_EXPECT_EQ(test, 8U, iter.count);
	KUNIT_EXPECT_EQ(test, 0U, iter.iov_offset);

	iov_iter_revert(&iter, 6);
	KUNIT_EXPECT_EQ(test, 14U, iter.count);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 0U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &kvec[1], iter.kvec);

	iov_iter_advance(&iter, 100);
	KUNIT_EXPECT_EQ(test, 0U, iter.count);
	KUNIT_EXPECT_EQ(test, 0UL, iter.nr_segs);
	KUNIT_EXPECT_PTR_EQ(test, &kvec[3], iter.kvec);
}

static void iov_iter_test_bvec_transitions(struct kunit *test)
{
	struct bio_vec bvec[3] = {
		{ .bv_len = 5 },
		{ .bv_len = 7 },
		{ .bv_len = 9 },
	};
	struct iov_iter_state state;
	struct iov_iter iter;

	iov_iter_bvec(&iter, ITER_SOURCE, bvec, ARRAY_SIZE(bvec), 21);
	iov_iter_save_state(&iter, &state);
	iov_iter_advance(&iter, 6);

	KUNIT_EXPECT_EQ(test, 15U, iter.count);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 1U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &bvec[1], iter.bvec);
	KUNIT_EXPECT_EQ(test, 6U, iov_iter_single_seg_count(&iter));

	iov_iter_restore(&iter, &state);
	KUNIT_EXPECT_EQ(test, 21U, iter.count);
	KUNIT_EXPECT_EQ(test, 3UL, iter.nr_segs);
	KUNIT_EXPECT_PTR_EQ(test, (const void *)bvec, (const void *)iter.bvec);

	iov_iter_advance(&iter, 13);
	KUNIT_EXPECT_EQ(test, 8U, iter.count);
	KUNIT_EXPECT_EQ(test, 1UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 1U, iter.iov_offset);
	KUNIT_EXPECT_PTR_EQ(test, &bvec[2], iter.bvec);

	iov_iter_revert(&iter, 2);
	KUNIT_EXPECT_EQ(test, 10U, iter.count);
	KUNIT_EXPECT_EQ(test, 2UL, iter.nr_segs);
	KUNIT_EXPECT_EQ(test, 6U, iter.iov_offset);
}

static void iov_iter_test_other_types(struct kunit *test)
{
	struct folio_queue *folioq;
	struct xarray xarray = {};
	struct iov_iter iter;

	folioq = kunit_kzalloc(test, sizeof(*folioq), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, folioq);
	iov_iter_folio_queue(&iter, ITER_DEST, folioq, 0, 0,
			     3 * PAGE_SIZE + 17);

	iov_iter_advance(&iter, PAGE_SIZE + 123);
	KUNIT_EXPECT_EQ(test, 2 * PAGE_SIZE - 106U, iter.count);
	KUNIT_EXPECT_EQ(test, 1, iter.folioq_slot);
	KUNIT_EXPECT_EQ(test, 123U, iter.iov_offset);
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, iov_iter_single_seg_count(&iter));

	iov_iter_revert(&iter, PAGE_SIZE + 123);
	KUNIT_EXPECT_EQ(test, 3 * PAGE_SIZE + 17U, iter.count);
	KUNIT_EXPECT_EQ(test, 0, iter.folioq_slot);
	KUNIT_EXPECT_EQ(test, 0U, iter.iov_offset);

	iov_iter_xarray(&iter, ITER_DEST, &xarray, 100, 1000);
	iov_iter_advance(&iter, 300);
	KUNIT_EXPECT_EQ(test, 300U, iter.iov_offset);
	KUNIT_EXPECT_EQ(test, 700U, iter.count);
	iov_iter_revert(&iter, 100);
	KUNIT_EXPECT_EQ(test, 200U, iter.iov_offset);
	KUNIT_EXPECT_EQ(test, 800U, iter.count);
	KUNIT_EXPECT_EQ(test, 800U, iov_iter_single_seg_count(&iter));

	iov_iter_discard(&iter, ITER_DEST, 100);
	iov_iter_advance(&iter, 40);
	KUNIT_EXPECT_EQ(test, 60U, iter.count);
	iov_iter_revert(&iter, 20);
	KUNIT_EXPECT_EQ(test, 80U, iter.count);
}

static void iov_iter_test_import_ubuf(struct kunit *test)
{
	unsigned long mapped;
	void __user *buf;
	struct iov_iter iter;

	mapped = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			       MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, mapped);
	buf = (void __user *)mapped;

	KUNIT_EXPECT_EQ(test, 0, import_ubuf(ITER_DEST, buf, 123, &iter));
	KUNIT_EXPECT_EQ(test, ITER_UBUF, iter.iter_type);
	KUNIT_EXPECT_FALSE(test, iter.data_source);
	KUNIT_EXPECT_EQ(test, 123U, iter.count);
	KUNIT_EXPECT_PTR_EQ(test, buf, iter.ubuf);

	KUNIT_EXPECT_EQ(test, -EFAULT,
			import_ubuf(ITER_DEST, (void __user *)~0UL, 1, &iter));

	KUNIT_EXPECT_EQ(test, 0,
			import_ubuf(ITER_DEST, buf, MAX_RW_COUNT + PAGE_SIZE,
				    &iter));
	KUNIT_EXPECT_EQ(test, (size_t)MAX_RW_COUNT, iter.count);
}

static int iov_iter_test_concurrent_worker(void *data)
{
	struct iov_iter_test_worker *worker = data;
	struct kvec kvec[2];
	unsigned int round;

	for (round = 0; round < IOV_ITER_TEST_ROUNDS; round++) {
		struct iov_iter iter;

		kvec[0].iov_len = 3 + worker->index;
		kvec[1].iov_len = 5 + worker->index;
		iov_iter_kvec(&iter, ITER_DEST, kvec, ARRAY_SIZE(kvec),
			      kvec[0].iov_len + kvec[1].iov_len);
		iov_iter_advance(&iter, kvec[0].iov_len + 1);
		if (iter.count != kvec[1].iov_len - 1 || iter.nr_segs != 1 ||
		    iter.iov_offset != 1 ||
		    iov_iter_single_seg_count(&iter) != kvec[1].iov_len - 1)
			atomic_inc(&worker->errors);

		iov_iter_revert(&iter, kvec[0].iov_len + 1);
		if (iter.count != kvec[0].iov_len + kvec[1].iov_len ||
		    iter.nr_segs != 2 || iter.iov_offset != 0)
			atomic_inc(&worker->errors);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void iov_iter_test_concurrent(struct kunit *test)
{
	struct iov_iter_test_worker workers[IOV_ITER_TEST_WORKERS];
	struct task_struct *tasks[IOV_ITER_TEST_WORKERS];
	bool timed_out = false;
	int index;

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < IOV_ITER_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		tasks[index] = kthread_run(iov_iter_test_concurrent_worker,
					   &workers[index], "iov-iter-state-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < IOV_ITER_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 IOV_ITER_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < IOV_ITER_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_IOV_ITER_STATE
static void iov_iter_test_native_controls(struct kunit *test)
{
	unsigned int stage;
	unsigned int failures;
	int result;

	for (stage = 0; stage < RUST_IOV_ITER_TEST_STAGE_COUNT; stage++) {
		rust_iov_iter_state_test_reset();
		rust_iov_iter_state_test_fail_next(stage);
		result = rust_iov_iter_state_test_simulate_failure(stage);
		failures = rust_iov_iter_state_test_failure_count();
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U, failures, "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test, rust_iov_iter_state_test_count(stage),
				    0, "stage %u", stage);
	}
}
#endif

static struct kunit_case iov_iter_test_cases[] = {
	KUNIT_CASE(iov_iter_test_initializers),
	KUNIT_CASE(iov_iter_test_kvec_transitions),
	KUNIT_CASE(iov_iter_test_bvec_transitions),
	KUNIT_CASE(iov_iter_test_other_types),
	KUNIT_CASE(iov_iter_test_import_ubuf),
	KUNIT_CASE(iov_iter_test_concurrent),
#ifdef CONFIG_RUST_IOV_ITER_STATE
	KUNIT_CASE(iov_iter_test_native_controls),
#endif
	{}
};

static struct kunit_suite iov_iter_test_suite = {
	.name = "iov_iter_state",
	.test_cases = iov_iter_test_cases,
};

kunit_test_suite(iov_iter_test_suite);
