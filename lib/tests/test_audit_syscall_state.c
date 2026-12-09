// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/audit.h>
#include <linux/audit-syscall-state-rust.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define AUDIT_STATE_TEST_WORKERS 4
#define AUDIT_STATE_TEST_ROUNDS 32
#define AUDIT_STATE_TEST_TIMEOUT (5 * HZ)

struct audit_state_test_guard {
	struct audit_context *original_context;
	struct audit_context *context;
	u32 enabled;
	int rules;
};

struct audit_state_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static void audit_state_test_store_context(struct audit_state_test_guard *guard,
					   struct audit_context *context)
{
	/* clang-format off */
	guard->context = context;
	/* clang-format on */
}

static void audit_state_test_restore(void *data)
{
	struct audit_state_test_guard *guard = data;

	rust_audit_test_set_enabled(guard->enabled);
	rust_audit_test_set_rules(guard->rules);
}

static struct audit_state_test_guard *audit_state_test_init(struct kunit *test)
{
	struct audit_state_test_guard *guard =
		kunit_kzalloc(test, sizeof(*guard), GFP_KERNEL);

	KUNIT_ASSERT_NOT_NULL(test, guard);
	*guard = (struct audit_state_test_guard){
		.original_context = rust_audit_test_get_context(),
		.enabled = audit_enabled,
		.rules = audit_n_rules,
	};
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, audit_state_test_restore,
					 guard));
	return guard;
}

static void
audit_state_test_context_create(struct kunit *test,
				struct audit_state_test_guard *guard, int state)
{
	audit_state_test_store_context(guard,
				       rust_audit_test_context_new(state));
	KUNIT_ASSERT_NOT_NULL(test, guard->context);
	rust_audit_test_set_context(guard->context);
}

static void audit_state_test_finish(struct audit_state_test_guard *guard)
{
	rust_audit_test_set_context(guard->original_context);
	if (guard->context)
		rust_audit_test_context_free(guard->context);
	audit_state_test_store_context(guard, NULL);
}

static void audit_state_test_null_and_disabled(struct kunit *test)
{
	struct audit_state_test_guard *guard = audit_state_test_init(test);
	struct rust_audit_context_snapshot snapshot;

	rust_audit_test_set_enabled(true);
	rust_audit_test_set_rules(1);
	rust_audit_test_set_context(NULL);

	__audit_syscall_entry(11, 21, 22, 23, 24);
	__audit_syscall_exit(1, 0);

	audit_state_test_context_create(test, guard, RUST_AUDIT_STATE_DISABLED);
	__audit_syscall_entry(31, 41, 42, 43, 44);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_UNUSED, snapshot.kind);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_DISABLED,
			snapshot.current_state);
	KUNIT_EXPECT_EQ(test, 0, snapshot.major);

	rust_audit_test_set_enabled(false);
	__audit_syscall_entry(51, 61, 62, 63, 64);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_UNUSED, snapshot.kind);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_DISABLED,
			snapshot.current_state);
	KUNIT_EXPECT_EQ(test, 0, snapshot.major);
	audit_state_test_finish(guard);
}

static void audit_state_test_build_entry_and_reset(struct kunit *test)
{
	struct audit_state_test_guard *guard = audit_state_test_init(test);
	struct rust_audit_context_snapshot snapshot;

	audit_state_test_context_create(test, guard, RUST_AUDIT_STATE_BUILD);
	rust_audit_test_set_enabled(true);
	rust_audit_test_set_rules(1);

	__audit_syscall_entry(101, 201, 202, 203, 204);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_SYSCALL, snapshot.kind);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_BUILD, snapshot.state);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_BUILD, snapshot.current_state);
	KUNIT_EXPECT_FALSE(test, snapshot.dummy);
	KUNIT_EXPECT_EQ(test, 101, snapshot.major);
	KUNIT_EXPECT_EQ(test, 201UL, snapshot.argv[0]);
	KUNIT_EXPECT_EQ(test, 202UL, snapshot.argv[1]);
	KUNIT_EXPECT_EQ(test, 203UL, snapshot.argv[2]);
	KUNIT_EXPECT_EQ(test, 204UL, snapshot.argv[3]);
	KUNIT_EXPECT_NE(test, 0, snapshot.stamp_sec);

#ifdef CONFIG_RUST_AUDIT_SYSCALL_STATE
	rust_helper_audit_return_fixup(guard->context, 0, -ERESTARTSYS);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, -EINTR, snapshot.return_code);
	KUNIT_EXPECT_NE(test, 0, snapshot.return_valid);
#endif

	__audit_syscall_exit(0, -ERESTARTSYS);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_UNUSED, snapshot.kind);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_BUILD, snapshot.current_state);
	KUNIT_EXPECT_EQ(test, 0, snapshot.major);
	KUNIT_EXPECT_EQ(test, 0UL, snapshot.argv[0]);
	KUNIT_EXPECT_EQ(test, 0, snapshot.return_code);
	KUNIT_EXPECT_EQ(test, 0, snapshot.return_valid);
	KUNIT_EXPECT_EQ(test, 0U, snapshot.name_count);
	audit_state_test_finish(guard);
}

static void audit_state_test_dummy_skip(struct kunit *test)
{
	struct audit_state_test_guard *guard = audit_state_test_init(test);
	struct rust_audit_context_snapshot snapshot;

	audit_state_test_context_create(test, guard, RUST_AUDIT_STATE_RECORD);
	rust_audit_test_set_enabled(true);
	rust_audit_test_set_rules(0);

	__audit_syscall_entry(301, 401, 402, 403, 404);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_SYSCALL, snapshot.kind);
	KUNIT_EXPECT_TRUE(test, snapshot.dummy);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_RECORD, snapshot.current_state);

	__audit_syscall_exit(1, 0);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_UNUSED, snapshot.kind);
	KUNIT_EXPECT_TRUE(test, snapshot.dummy);
	KUNIT_EXPECT_EQ(test, 301, snapshot.major);
	audit_state_test_finish(guard);
}

static void audit_state_test_record_exit(struct kunit *test)
{
	struct audit_state_test_guard *guard = audit_state_test_init(test);
	struct rust_audit_context_snapshot snapshot;

	audit_state_test_context_create(test, guard, RUST_AUDIT_STATE_RECORD);
	rust_audit_test_set_enabled(true);
	rust_audit_test_set_rules(1);

	__audit_syscall_entry(501, 601, 602, 603, 604);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_SYSCALL, snapshot.kind);
	KUNIT_EXPECT_FALSE(test, snapshot.dummy);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_RECORD, snapshot.current_state);

	__audit_syscall_exit(1, 0);
	rust_audit_test_snapshot(guard->context, &snapshot);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_CTX_UNUSED, snapshot.kind);
	KUNIT_EXPECT_EQ(test, RUST_AUDIT_STATE_RECORD, snapshot.current_state);
	KUNIT_EXPECT_EQ(test, 0, snapshot.major);
	KUNIT_EXPECT_EQ(test, 0U, snapshot.name_count);
	audit_state_test_finish(guard);
}

static int audit_state_test_concurrent_worker(void *data)
{
	struct audit_state_test_worker *worker = data;
	struct audit_context *context;
	struct rust_audit_context_snapshot snapshot;
	unsigned int round;

	context = rust_audit_test_context_new(RUST_AUDIT_STATE_RECORD);
	if (!context) {
		atomic_inc(&worker->errors);
		complete(&worker->done);
		return 0;
	}
	rust_audit_test_set_context(context);

	for (round = 0; round < AUDIT_STATE_TEST_ROUNDS; round++) {
		int major = 700 + worker->index * 100 + round;

		__audit_syscall_entry(major, round, round + 1, round + 2,
				      round + 3);
		rust_audit_test_snapshot(context, &snapshot);
		if (snapshot.kind != RUST_AUDIT_CTX_SYSCALL ||
		    !snapshot.dummy || snapshot.major != major)
			atomic_inc(&worker->errors);
		__audit_syscall_exit(1, round);
		rust_audit_test_snapshot(context, &snapshot);
		if (snapshot.kind != RUST_AUDIT_CTX_UNUSED)
			atomic_inc(&worker->errors);
	}

	rust_audit_test_set_context(NULL);
	rust_audit_test_context_free(context);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void audit_state_test_concurrent(struct kunit *test)
{
	struct audit_state_test_guard *guard = audit_state_test_init(test);
	struct audit_state_test_worker workers[AUDIT_STATE_TEST_WORKERS];
	struct task_struct *tasks[AUDIT_STATE_TEST_WORKERS];
	bool timed_out = false;
	int index;

	rust_audit_test_set_context(NULL);
	rust_audit_test_set_enabled(true);
	rust_audit_test_set_rules(0);

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < AUDIT_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		tasks[index] = kthread_run(audit_state_test_concurrent_worker,
					   &workers[index], "audit-state-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < AUDIT_STATE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 AUDIT_STATE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < AUDIT_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	audit_state_test_finish(guard);
}

#ifdef CONFIG_RUST_AUDIT_SYSCALL_STATE
static void audit_state_test_native_controls(struct kunit *test)
{
	unsigned int stage;
	unsigned int failures;
	int result;

	for (stage = 0; stage < RUST_AUDIT_TEST_STAGE_COUNT; stage++) {
		rust_audit_syscall_state_test_reset();
		rust_audit_syscall_state_test_fail_next(stage);
		result = rust_audit_syscall_state_test_simulate_failure(stage);
		failures = rust_audit_syscall_state_test_failure_count();
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U, failures, "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_audit_syscall_state_test_count(stage),
				    0, "stage %u", stage);
	}
}
#endif

static struct kunit_case audit_state_test_cases[] = {
	KUNIT_CASE(audit_state_test_null_and_disabled),
	KUNIT_CASE(audit_state_test_build_entry_and_reset),
	KUNIT_CASE(audit_state_test_dummy_skip),
	KUNIT_CASE(audit_state_test_record_exit),
	KUNIT_CASE(audit_state_test_concurrent),
#ifdef CONFIG_RUST_AUDIT_SYSCALL_STATE
	KUNIT_CASE(audit_state_test_native_controls),
#endif
	{}
};

static struct kunit_suite audit_state_test_suite = {
	.name = "audit_syscall_state",
	.test_cases = audit_state_test_cases,
};

kunit_test_suite(audit_state_test_suite);
