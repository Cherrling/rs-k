// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/capability.h>
#include <linux/capability-transition-state-rust.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/kthread.h>
#include <linux/prctl.h>
#include <linux/sched.h>
#include <linux/security.h>
#include <linux/securebits.h>
#include <linux/uidgid.h>

#define CAPABILITY_TEST_WORKERS 4
#define CAPABILITY_TEST_ROUNDS 128
#define CAPABILITY_TEST_TIMEOUT (5 * HZ)

struct capability_test_worker {
	struct completion done;
	atomic_t errors;
};

static kernel_cap_t capability_test_cap(unsigned int cap)
{
	kernel_cap_t result = { .val = BIT_ULL(cap) };

	return result;
}

static struct cred *capability_test_prepared_cred(struct kunit *test)
{
	struct cred *cred = prepare_creds();

	KUNIT_ASSERT_NOT_NULL(test, cred);
	return cred;
}

static void capability_test_capset(struct kunit *test)
{
	const struct cred *old = current_cred();
	kernel_cap_t empty = CAP_EMPTY_SET;
	kernel_cap_t chown = capability_test_cap(CAP_CHOWN);
	kernel_cap_t dac_override = capability_test_cap(CAP_DAC_OVERRIDE);
	kernel_cap_t invalid = { .val = BIT_ULL(63) };
	struct cred *new = capability_test_prepared_cred(test);

	KUNIT_ASSERT_TRUE(test, cap_raised(old->cap_permitted, CAP_CHOWN));
	new->cap_effective = CAP_EMPTY_SET;
	new->cap_inheritable = CAP_EMPTY_SET;
	new->cap_permitted = chown;
	new->cap_ambient = chown;

	KUNIT_EXPECT_EQ(test, -EPERM,
			cap_capset(new, old, &dac_override, &empty, &chown));
	KUNIT_EXPECT_EQ(test, -EPERM,
			cap_capset(new, old, &empty, &empty, &invalid));
	KUNIT_EXPECT_EQ(test, -EPERM,
			cap_capset(new, old, &empty, &invalid, &chown));

	KUNIT_EXPECT_EQ(test, 0, cap_capset(new, old, &empty, &empty, &chown));
	KUNIT_EXPECT_TRUE(test, cap_isclear(new->cap_ambient));
	KUNIT_EXPECT_TRUE(test, cap_isidentical(new->cap_permitted, chown));

	new->cap_ambient = chown;
	KUNIT_EXPECT_EQ(test, 0, cap_capset(new, old, &empty, &chown, &chown));
	KUNIT_EXPECT_TRUE(test, cap_isidentical(new->cap_ambient, chown));
	abort_creds(new);
}

static void capability_test_fix_setuid(struct kunit *test)
{
	const struct cred *old = current_cred();
	kernel_cap_t full = CAP_FULL_SET;
	kernel_cap_t fs_cleared;
	struct cred *new;
	kuid_t nonroot = KUIDT_INIT(1);

	if (!uid_eq(current_euid(), GLOBAL_ROOT_UID) ||
	    issecure(SECURE_NO_SETUID_FIXUP) || issecure(SECURE_KEEP_CAPS))
		kunit_skip(test, "requires the default root credential state");

	new = capability_test_prepared_cred(test);
	new->uid = nonroot;
	new->euid = nonroot;
	new->suid = nonroot;
	new->cap_effective = full;
	new->cap_permitted = full;
	new->cap_ambient = capability_test_cap(CAP_CHOWN);

	KUNIT_EXPECT_EQ(test, 0, cap_task_fix_setuid(new, old, LSM_SETID_ID));
	KUNIT_EXPECT_TRUE(test, cap_isclear(new->cap_effective));
	KUNIT_EXPECT_TRUE(test, cap_isclear(new->cap_permitted));
	KUNIT_EXPECT_TRUE(test, cap_isclear(new->cap_ambient));

	new->uid = old->uid;
	new->euid = old->euid;
	new->suid = old->suid;
	new->fsuid = nonroot;
	new->cap_effective = full;
	new->cap_permitted = full;
	fs_cleared = cap_drop_fs_set(full);
	KUNIT_EXPECT_EQ(test, 0, cap_task_fix_setuid(new, old, LSM_SETID_FS));
	KUNIT_EXPECT_TRUE(test,
			  cap_isidentical(new->cap_effective, fs_cleared));
	KUNIT_EXPECT_EQ(test, -EINVAL, cap_task_fix_setuid(new, old, 0));
	abort_creds(new);
}

static void capability_test_prctl(struct kunit *test)
{
	const struct cred *cred = current_cred();
	int securebits = cap_task_prctl(PR_GET_SECUREBITS, 0, 0, 0, 0);

	KUNIT_EXPECT_EQ(test, cred->securebits, securebits);
	KUNIT_EXPECT_EQ(test, !!issecure(SECURE_KEEP_CAPS),
			cap_task_prctl(PR_GET_KEEPCAPS, 0, 0, 0, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			cap_task_prctl(PR_CAPBSET_READ, CAP_LAST_CAP + 1, 0, 0,
				       0));
	KUNIT_EXPECT_EQ(test, !!cap_raised(cred->cap_bset, CAP_CHOWN),
			cap_task_prctl(PR_CAPBSET_READ, CAP_CHOWN, 0, 0, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			cap_task_prctl(PR_CAP_AMBIENT, PR_CAP_AMBIENT_IS_SET,
				       CAP_LAST_CAP + 1, 0, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			cap_task_prctl(PR_SET_KEEPCAPS, 2, 0, 0, 0));
	KUNIT_EXPECT_EQ(test, -EPERM,
			cap_task_prctl(PR_SET_SECUREBITS, BIT(31), 0, 0, 0));
}

static int capability_test_worker(void *data)
{
	struct capability_test_worker *worker = data;
	const struct cred *old = current_cred();
	kernel_cap_t empty = CAP_EMPTY_SET;
	kernel_cap_t chown = capability_test_cap(CAP_CHOWN);
	int index;

	for (index = 0; index < CAPABILITY_TEST_ROUNDS; index++) {
		struct cred *new = prepare_creds();

		if (!new) {
			atomic_inc(&worker->errors);
			break;
		}
		new->cap_effective = CAP_EMPTY_SET;
		new->cap_inheritable = CAP_EMPTY_SET;
		new->cap_permitted = chown;
		new->cap_ambient = chown;
		if (cap_capset(new, old, &empty, &empty, &chown) ||
		    !cap_isclear(new->cap_ambient))
			atomic_inc(&worker->errors);
		abort_creds(new);

		if (cap_task_prctl(PR_GET_SECUREBITS, 0, 0, 0, 0) < 0)
			atomic_inc(&worker->errors);
	}

	complete(&worker->done);
	return 0;
}

static void capability_test_concurrent(struct kunit *test)
{
	struct capability_test_worker workers[CAPABILITY_TEST_WORKERS];
	struct task_struct *tasks[CAPABILITY_TEST_WORKERS];
	bool timed_out = false;
	int index;

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < CAPABILITY_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(capability_test_worker,
					   &workers[index], "cap-transition-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < CAPABILITY_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 CAPABILITY_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < CAPABILITY_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_CAPABILITY_TRANSITION_STATE
static void capability_test_failure_stages(struct kunit *test)
{
	unsigned int count;
	unsigned int stage;
	int result;

	for (stage = 0; stage < RUST_CAPABILITY_TEST_STAGE_COUNT; stage++) {
		rust_capability_test_reset();
		rust_capability_test_fail_next(stage);
		result = rust_capability_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U,
				    rust_capability_test_failure_count(),
				    "stage %u", stage);
		count = rust_capability_test_count(stage);
		KUNIT_EXPECT_GT_MSG(test, count, 0, "stage %u", stage);
	}
}
#endif

static struct kunit_case capability_test_cases[] = {
	KUNIT_CASE(capability_test_capset),
	KUNIT_CASE(capability_test_fix_setuid),
	KUNIT_CASE(capability_test_prctl),
	KUNIT_CASE(capability_test_concurrent),
#ifdef CONFIG_RUST_CAPABILITY_TRANSITION_STATE
	KUNIT_CASE(capability_test_failure_stages),
#endif
	{}
};

static struct kunit_suite capability_test_suite = {
	.name = "capability_transition_state",
	.test_cases = capability_test_cases,
};

kunit_test_suite(capability_test_suite);
