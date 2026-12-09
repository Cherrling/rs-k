// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/limits.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/rseq.h>
#include <linux/rseq_entry.h>
#include <linux/rseq-transition-state-rust.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <linux/uaccess.h>

#define RSEQ_TEST_WORKERS 4
#define RSEQ_TEST_AREA_LEN 64
#define RSEQ_TEST_SIG 0x51e9u
#define RSEQ_TEST_WORKER_EXIT_CODE (0x42 << 8)

struct rseq_test_worker {
	void __user *area;
	long register_ret;
	long unregister_ret;
	u8 version;
	bool fields_ok;
};

#ifdef CONFIG_RUST_RSEQ_TRANSITION_STATE
static int rseq_test_simulate_failure(u32 stage)
{
	return rust_rseq_transition_test_simulate_failure(stage);
}
#endif

static void __user *rseq_test_map(struct kunit *test, size_t length)
{
	unsigned long address;

	KUNIT_ASSERT_GT(test, length, 0);
	address = kunit_vm_mmap(test, NULL, 0, length, PROT_READ | PROT_WRITE,
				MAP_ANONYMOUS | MAP_PRIVATE, 0);
	KUNIT_ASSERT_NE(test, 0, address);
	KUNIT_ASSERT_LT(test, address, (unsigned long)TASK_SIZE);
	return (void __user *)address;
}

static void rseq_test_cleanup(void *data)
{
	struct rseq_data *registration = &current->rseq;

	(void)data;
	if (!registration->usrptr)
		return;
	rseq_transition_operation(registration->usrptr, registration->len,
				  RSEQ_FLAG_UNREGISTER, registration->sig);
}

static void rseq_test_reset_current(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, rseq_test_cleanup, NULL));
	rseq_test_cleanup(NULL);
	KUNIT_ASSERT_NULL(test, current->rseq.usrptr);
}

static void rseq_test_expect_user_reset(struct kunit *test, void __user *area,
					bool unregistered)
{
	u64 rseq_cs;
	u32 cpu_id_start;
	u32 cpu_id;
	u32 node_id;
	u32 mm_cid;

	KUNIT_ASSERT_EQ(test, 0,
			get_user(rseq_cs,
				 &((struct rseq __user *)area)->rseq_cs));
	KUNIT_ASSERT_EQ(test, 0,
			get_user(cpu_id_start,
				 &((struct rseq __user *)area)->cpu_id_start));
	KUNIT_ASSERT_EQ(test, 0,
			get_user(cpu_id,
				 &((struct rseq __user *)area)->cpu_id));
	KUNIT_ASSERT_EQ(test, 0,
			get_user(node_id,
				 &((struct rseq __user *)area)->node_id));
	KUNIT_ASSERT_EQ(test, 0,
			get_user(mm_cid,
				 &((struct rseq __user *)area)->mm_cid));

	KUNIT_EXPECT_EQ(test, 0ULL, rseq_cs);
	if (unregistered) {
		KUNIT_EXPECT_EQ(test, 0, cpu_id_start);
		KUNIT_EXPECT_EQ(test, RSEQ_CPU_ID_UNINITIALIZED, cpu_id);
	}
	KUNIT_EXPECT_EQ(test, 0U, node_id);
	KUNIT_EXPECT_EQ(test, 0U, mm_cid);
}

static void rseq_test_register_and_unregister(struct kunit *test)
{
	void __user *area;
	u32 feature_flags;
	u8 expected_version;
	long retval;

	rseq_test_reset_current(test);
	area = rseq_test_map(test, RSEQ_TEST_AREA_LEN);

	retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
					   RSEQ_FLAG_SLICE_EXT_DEFAULT_ON,
					   RSEQ_TEST_SIG);
	KUNIT_ASSERT_EQ(test, 0, retval);
	KUNIT_EXPECT_PTR_EQ(test, area, current->rseq.usrptr);
	KUNIT_EXPECT_EQ(test, RSEQ_TEST_AREA_LEN, current->rseq.len);
	KUNIT_EXPECT_EQ(test, RSEQ_TEST_SIG, current->rseq.sig);

	expected_version = IS_ENABLED(CONFIG_GENERIC_IRQ_ENTRY) ? 2 : 1;
	KUNIT_EXPECT_EQ(test, expected_version, current->rseq.event.has_rseq);
	rseq_test_expect_user_reset(test, area, false);

	KUNIT_ASSERT_EQ(test, 0,
			get_user(feature_flags,
				 &((struct rseq __user *)area)->flags));
	if (expected_version > 1 && rseq_slice_extension_enabled()) {
		KUNIT_EXPECT_TRUE(
			test, feature_flags & RSEQ_CS_FLAG_SLICE_EXT_AVAILABLE);
		KUNIT_EXPECT_TRUE(test, feature_flags &
						RSEQ_CS_FLAG_SLICE_EXT_ENABLED);
	} else {
		KUNIT_EXPECT_EQ(test, 0U, feature_flags);
	}

	retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
					   RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG);
	KUNIT_EXPECT_EQ(test, 0, retval);
	KUNIT_EXPECT_NULL(test, current->rseq.usrptr);
	KUNIT_EXPECT_EQ(test, 0, current->rseq.len);
	KUNIT_EXPECT_EQ(test, 0, current->rseq.sig);
	KUNIT_EXPECT_EQ(test, 0, current->rseq.event.has_rseq);
	rseq_test_expect_user_reset(test, area, true);
}

static void rseq_test_validation(struct kunit *test)
{
	void __user *area;
	void __user *other;
	long retval;

	rseq_test_reset_current(test);
	area = rseq_test_map(test, RSEQ_TEST_AREA_LEN);
	other = rseq_test_map(test, RSEQ_TEST_AREA_LEN);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  0x4000, RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area, 31, 0, RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area, 0, 0, RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(NULL, 0, 0, RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area + 1, RSEQ_TEST_AREA_LEN,
						  0, RSEQ_TEST_SIG));

	KUNIT_ASSERT_EQ(test, 0,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(other, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EPERM,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG + 1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  RSEQ_FLAG_UNREGISTER | 0x4000,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(
				area, 32, RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EPERM,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  RSEQ_FLAG_UNREGISTER,
						  RSEQ_TEST_SIG + 1));
	KUNIT_ASSERT_EQ(test, 0,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  RSEQ_FLAG_UNREGISTER,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  RSEQ_FLAG_UNREGISTER,
						  RSEQ_TEST_SIG));

	retval = rseq_transition_operation(area, 32, 0, RSEQ_TEST_SIG);
	KUNIT_EXPECT_EQ(test, 0, retval);
	KUNIT_EXPECT_EQ(test, 1, current->rseq.event.has_rseq);
	KUNIT_EXPECT_EQ(test, 0,
			rseq_transition_operation(
				area, 32, RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG));
}

static int rseq_test_worker_exec(void *data)
{
	struct rseq_test_worker *worker = data;
	u64 rseq_cs;
	u32 cpu_id;

	worker->register_ret = rseq_transition_operation(
		worker->area, RSEQ_TEST_AREA_LEN, 0, RSEQ_TEST_SIG);
	worker->version = current->rseq.event.has_rseq;
	worker->fields_ok =
		!get_user(rseq_cs,
			  &((struct rseq __user *)worker->area)->rseq_cs) &&
		!get_user(cpu_id,
			  &((struct rseq __user *)worker->area)->cpu_id) &&
		rseq_cs == 0 && cpu_id == RSEQ_CPU_ID_UNINITIALIZED;
	worker->unregister_ret =
		rseq_transition_operation(worker->area, RSEQ_TEST_AREA_LEN,
					  RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG);
	do_exit(RSEQ_TEST_WORKER_EXIT_CODE + (worker->fields_ok ? 0 : 1));
	return 0;
}

static void rseq_test_concurrent(struct kunit *test)
{
	struct rseq_test_worker workers[RSEQ_TEST_WORKERS] = {};
	pid_t pids[RSEQ_TEST_WORKERS];
	void __user *areas;
	int status;
	int index;

	rseq_test_reset_current(test);
	areas = rseq_test_map(test, RSEQ_TEST_WORKERS * RSEQ_TEST_AREA_LEN);
	for (index = 0; index < RSEQ_TEST_WORKERS; index++) {
		workers[index].area = areas + index * RSEQ_TEST_AREA_LEN;
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pids[index] = user_mode_thread(rseq_test_worker_exec,
					       &workers[index], SIGCHLD);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}

	for (index = 0; index < RSEQ_TEST_WORKERS; index++) {
		status = -1;
		KUNIT_EXPECT_EQ(test, pids[index],
				kernel_wait(pids[index], &status));
		KUNIT_EXPECT_EQ(test, RSEQ_TEST_WORKER_EXIT_CODE, status);
		KUNIT_EXPECT_EQ(test, 0, workers[index].register_ret);
		KUNIT_EXPECT_EQ(test, 0, workers[index].unregister_ret);
		KUNIT_EXPECT_GT(test, workers[index].version, 0);
		KUNIT_EXPECT_TRUE(test, workers[index].fields_ok);
	}

#ifdef CONFIG_RUST_RSEQ_TRANSITION_STATE
	KUNIT_EXPECT_GE(
		test, rust_rseq_transition_test_count(RUST_RSEQ_TEST_COMPLETE),
		2 * RSEQ_TEST_WORKERS);
#endif
}

#ifdef CONFIG_RUST_RSEQ_TRANSITION_STATE
static void rseq_test_failure(struct kunit *test)
{
	void __user *area;
	u32 failures;
	u32 stage;
	long retval;

	rseq_test_reset_current(test);
	area = rseq_test_map(test, RSEQ_TEST_AREA_LEN);

	for (stage = 0; stage < RUST_RSEQ_TEST_STAGE_COUNT; stage++) {
		rust_rseq_transition_test_reset();
		rust_rseq_transition_test_fail_next(stage);
		failures = rust_rseq_transition_test_failure_count();
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
				    rseq_test_simulate_failure(stage),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_rseq_transition_test_failure_count(),
				    failures, "stage %u", stage);
	}

	for (stage = RUST_RSEQ_TEST_DISPATCH; stage <= RUST_RSEQ_TEST_PUBLISH;
	     stage++) {
		if (stage == RUST_RSEQ_TEST_FLAGS)
			continue;
		rust_rseq_transition_test_reset();
		rust_rseq_transition_test_fail_next(stage);
		retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						   RSEQ_TEST_SIG);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, retval, "stage %u", stage);
		KUNIT_EXPECT_NULL_MSG(test, current->rseq.usrptr, "stage %u",
				      stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_rseq_transition_test_count(stage), 0,
				    "stage %u", stage);
	}

	rust_rseq_transition_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG));

	rust_rseq_transition_test_reset();
	rust_rseq_transition_test_fail_next(RUST_RSEQ_TEST_FLAGS);
	retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
					   RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG);
	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_PTR_EQ(test, area, current->rseq.usrptr);

	for (stage = RUST_RSEQ_TEST_LOOKUP; stage <= RUST_RSEQ_TEST_RESET_IDS;
	     stage++) {
		rust_rseq_transition_test_reset();
		rust_rseq_transition_test_fail_next(stage);
		retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						   RSEQ_FLAG_UNREGISTER,
						   RSEQ_TEST_SIG);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, retval, "stage %u", stage);
		KUNIT_EXPECT_PTR_EQ_MSG(test, area, current->rseq.usrptr,
					"stage %u", stage);
	}

	rust_rseq_transition_test_reset();
	rust_rseq_transition_test_fail_next(RUST_RSEQ_TEST_RESET);
	retval = rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
					   RSEQ_FLAG_UNREGISTER, RSEQ_TEST_SIG);
	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_NULL(test, current->rseq.usrptr);

	rust_rseq_transition_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN, 0,
						  RSEQ_TEST_SIG));
	KUNIT_EXPECT_EQ(test, 0,
			rseq_transition_operation(area, RSEQ_TEST_AREA_LEN,
						  RSEQ_FLAG_UNREGISTER,
						  RSEQ_TEST_SIG));
}
#endif

static struct kunit_case rseq_test_cases[] = {
	KUNIT_CASE(rseq_test_register_and_unregister),
	KUNIT_CASE(rseq_test_validation),
	KUNIT_CASE(rseq_test_concurrent),
#ifdef CONFIG_RUST_RSEQ_TRANSITION_STATE
	KUNIT_CASE(rseq_test_failure),
#endif
	{}
};

static struct kunit_suite rseq_test_suite = {
	.name = "rseq_transition_state",
	.test_cases = rseq_test_cases,
};

kunit_test_suite(rseq_test_suite);

MODULE_DESCRIPTION(
	"KUnit tests for native restartable-sequence transition state");
MODULE_LICENSE("GPL");
