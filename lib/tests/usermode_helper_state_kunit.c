// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/capability.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/string.h>
#include <linux/sysctl.h>
#include <linux/umh.h>
#include <linux/usermode-helper-state-rust.h>

#define UMH_TEST_WORKERS 4
#define UMH_TEST_ITERATIONS 64
#define UMH_TEST_TIMEOUT (5 * HZ)
#define UMH_TEST_PATH "/nonexistent-usermode-helper"

static char umh_test_path[] = UMH_TEST_PATH;
static char *umh_test_empty_argv[] = { NULL };
static char *umh_test_empty_envp[] = { NULL };
static char *umh_test_invalid_argv[] = { umh_test_path, NULL };

struct umh_test_context {
	struct completion done;
	atomic_t cleanup_calls;
	atomic_t init_calls;
	int init_ret;
	int last_retval;
};

struct umh_test_read_wait {
	struct completion started;
	struct completion done;
	atomic_t result;
};

struct umh_test_worker {
	struct completion done;
	atomic_t errors;
	int iterations;
};

static long umh_test_bridge(int command, unsigned long arg0, unsigned long arg1,
			    unsigned long arg2)
{
	return usermode_helper_state_test_bridge(command, arg0, arg1, arg2);
}

static void umh_test_restore_action(void *data)
{
	umh_test_bridge(UMH_TEST_BRIDGE_RESET, 0, 0, 0);
	umh_test_bridge(UMH_TEST_BRIDGE_ENABLE, 0, 0, 0);
}

static int umh_test_reset_state(struct kunit *test)
{
	int ret;

	ret = umh_test_bridge(UMH_TEST_BRIDGE_RESET, 0, 0, 0);
	if (ret)
		return ret;
	return kunit_add_action_or_reset(test, umh_test_restore_action, NULL);
}

static void umh_test_cleanup(struct subprocess_info *info)
{
	struct umh_test_context *context = info->data;

	context->last_retval = info->retval;
	atomic_inc(&context->cleanup_calls);
	complete(&context->done);
}

static int umh_test_init(struct subprocess_info *info, struct cred *new)
{
	struct umh_test_context *context = info->data;

	atomic_inc(&context->init_calls);
	return context->init_ret;
}

static void umh_test_count_cleanup(struct subprocess_info *info)
{
	atomic_t *count = info->data;

	atomic_inc(count);
}

static void umh_test_context_init(struct umh_test_context *context)
{
	memset(context, 0, sizeof(*context));
	init_completion(&context->done);
	atomic_set(&context->cleanup_calls, 0);
	atomic_set(&context->init_calls, 0);
}

static bool umh_test_wait_running_zero(void)
{
	int index;

	for (index = 0; index < UMH_TEST_TIMEOUT; index++) {
		if (!umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0))
			return true;
		usleep_range(1000, 2000);
	}
	return !umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0);
}

static struct subprocess_info *umh_test_setup(const char *path, char **argv,
					      char **envp,
					      struct umh_test_context *context)
{
	return call_usermodehelper_setup(path, argv, envp, GFP_KERNEL,
					 umh_test_init, umh_test_cleanup,
					 context);
}

static void umh_test_setup_and_combined(struct kunit *test)
{
	struct umh_test_context context;
	struct subprocess_info *info;
	const char *path = "/bin/test-helper";
	int ret;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));
	umh_test_context_init(&context);
	info = call_usermodehelper_setup(path, umh_test_invalid_argv,
					 umh_test_empty_envp, GFP_KERNEL,
					 umh_test_init, umh_test_cleanup,
					 &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_PTR_EQ(test, info->argv, (char **)umh_test_invalid_argv);
	KUNIT_EXPECT_PTR_EQ(test, info->envp, (char **)umh_test_empty_envp);
	KUNIT_EXPECT_PTR_EQ(test, info->data, &context);
	KUNIT_EXPECT_EQ(test, 0, info->wait);
	KUNIT_EXPECT_EQ(test, 0, info->retval);
#ifdef CONFIG_STATIC_USERMODEHELPER
	KUNIT_EXPECT_STREQ(test, info->path, CONFIG_STATIC_USERMODEHELPER_PATH);
#else
	KUNIT_EXPECT_PTR_EQ(test, info->path, path);
#endif

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_FREE_INFO,
					(unsigned long)info, 0, 0));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	ret = call_usermodehelper(NULL, umh_test_empty_argv,
				  umh_test_empty_envp, UMH_WAIT_EXEC);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	ret = call_usermodehelper(UMH_TEST_PATH, umh_test_invalid_argv,
				  umh_test_empty_envp, UMH_WAIT_EXEC);
	KUNIT_EXPECT_EQ(test, -ENOENT, ret);
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
}

static void umh_test_validation_and_wait_modes(struct kunit *test)
{
	struct umh_test_context context;
	struct subprocess_info *info;
	int waits[] = {
		UMH_WAIT_EXEC,
		UMH_WAIT_EXEC | UMH_KILLABLE,
		UMH_WAIT_EXEC | UMH_FREEZABLE,
		UMH_WAIT_PROC,
	};
	int index;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));

	umh_test_context_init(&context);
	info = umh_test_setup(NULL, umh_test_empty_argv, umh_test_empty_envp,
			      &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	umh_test_context_init(&context);
	info = umh_test_setup("", umh_test_empty_argv, umh_test_empty_envp,
			      &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	ret = call_usermodehelper_exec(info, UMH_WAIT_EXEC);
#ifdef CONFIG_STATIC_USERMODEHELPER
	KUNIT_EXPECT_LT(test, ret, 0);
#else
	KUNIT_EXPECT_EQ(test, 0, ret);
#endif
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_SET_DISABLED,
					UMH_DISABLED, 0, 0));
	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_ENABLE, 0, 0, 0));

	for (index = 0; index < ARRAY_SIZE(waits); index++) {
		umh_test_context_init(&context);
		info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
				      umh_test_empty_envp, &context);
		KUNIT_ASSERT_NOT_NULL(test, info);
		ret = call_usermodehelper_exec(info, waits[index]);
		KUNIT_EXPECT_EQ(test, -ENOENT, ret);
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
		KUNIT_EXPECT_EQ(test, 0,
				umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0,
						0, 0));
	}
}

static void umh_test_work_and_completion_ownership(struct kunit *test)
{
	struct umh_test_context context;
	struct subprocess_info *info;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, 0, call_usermodehelper_exec(info, UMH_NO_WAIT));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&context.done,
							    UMH_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_TRUE(test, umh_test_wait_running_zero());

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->wait = UMH_WAIT_PROC;
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_EXEC_WORK,
					(unsigned long)info, 0, 0));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&context.done,
							    UMH_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, -ENOENT, context.last_retval);

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->wait = UMH_WAIT_EXEC;
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_EXEC_WORK,
					(unsigned long)info, 0, 0));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&context.done,
							    UMH_TEST_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, -ENOENT, context.last_retval);
}

static int umh_test_read_worker(void *data)
{
	struct umh_test_read_wait *wait = data;
	int ret;

	complete(&wait->started);
	ret = usermodehelper_read_trylock();
	atomic_set(&wait->result, ret);
	if (!ret)
		usermodehelper_read_unlock();
	complete(&wait->done);
	return 0;
}

static void umh_test_disable_and_read_lock_state(struct kunit *test)
{
	struct umh_test_read_wait wait = {};
	struct task_struct *task;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));

	KUNIT_EXPECT_EQ(test, -EINVAL, __usermodehelper_disable(UMH_ENABLED));
	KUNIT_EXPECT_EQ(test, 0, __usermodehelper_disable(UMH_DISABLED));
	KUNIT_EXPECT_EQ(test, UMH_DISABLED,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_DISABLED, 0, 0, 0));
	__usermodehelper_set_disable_depth(UMH_ENABLED);
	KUNIT_EXPECT_EQ(test, UMH_ENABLED,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_DISABLED, 0, 0, 0));

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_HELPER_LOCK, 0, 0, 0));
	KUNIT_EXPECT_EQ(test, 1,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_SET_TIMEOUT,
					msecs_to_jiffies(20), 0, 0));
	KUNIT_EXPECT_EQ(test, -EAGAIN, __usermodehelper_disable(UMH_FREEZING));
	KUNIT_EXPECT_EQ(test, UMH_ENABLED,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_DISABLED, 0, 0, 0));
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_HELPER_UNLOCK, 0, 0,
					0));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	KUNIT_EXPECT_EQ(test, -EINVAL, usermodehelper_read_lock_wait(-1));
	KUNIT_EXPECT_EQ(test, 0, usermodehelper_read_trylock());
	usermodehelper_read_unlock();
	KUNIT_EXPECT_EQ(test, 1, usermodehelper_read_lock_wait(1));
	usermodehelper_read_unlock();

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_SET_DISABLED,
					UMH_DISABLED, 0, 0));
	KUNIT_EXPECT_EQ(test, -EAGAIN, usermodehelper_read_trylock());
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_ENABLE, 0, 0, 0));

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_SET_DISABLED,
					UMH_FREEZING, 0, 0));
	KUNIT_EXPECT_EQ(test, 0, usermodehelper_read_lock_wait(0));
	init_completion(&wait.started);
	init_completion(&wait.done);
	atomic_set(&wait.result, -1);
	task = kthread_run(umh_test_read_worker, &wait, "umh-read-test");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&wait.started, HZ));
	usleep_range(10000, 20000);
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_ENABLE, 0, 0, 0));
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&wait.done,
							    UMH_TEST_TIMEOUT));
	ret = kthread_stop(task);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&wait.result));
}

static void umh_test_init_recovery_and_capability_policy(struct kunit *test)
{
	struct umh_test_context context;
	struct subprocess_info *info;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));

	umh_test_context_init(&context);
	context.init_ret = -EACCES;
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -EACCES,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.init_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	umh_test_context_init(&context);
	context.init_ret = 0;
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -ENOENT,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.init_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

#ifdef CONFIG_SYSCTL
	{
		struct umh_proc_call call = {};
		kernel_cap_t full = CAP_FULL_SET;
		char buffer[64];
		bool permitted;

		KUNIT_ASSERT_EQ(test, 0,
				umh_test_bridge(UMH_TEST_BRIDGE_SET_BSET,
						full.val, 0, 0));
		memset(buffer, 0, sizeof(buffer));
		call.buffer = buffer;
		call.len = sizeof(buffer) - 1;
		KUNIT_EXPECT_EQ(test, 0,
				umh_test_bridge(UMH_TEST_BRIDGE_CALL_BSET,
						(unsigned long)&call, 0, 0));
		KUNIT_EXPECT_GT(test, strlen(buffer), 0);
		KUNIT_EXPECT_NOT_NULL(test, strstr(buffer, "4294967295"));

		permitted = umh_test_bridge(UMH_TEST_BRIDGE_CAN_WRITE_CAPS, 0,
					    0, 0);
		strscpy(buffer, "65535 0\n", sizeof(buffer));
		call.write = 1;
		call.buffer = buffer;
		call.len = strlen(buffer);
		call.pos = 0;
		ret = umh_test_bridge(UMH_TEST_BRIDGE_CALL_BSET,
				      (unsigned long)&call, 0, 0);
		if (permitted) {
			KUNIT_EXPECT_EQ(test, 0, ret);
			KUNIT_EXPECT_EQ(
				test, 0xffffULL,
				umh_test_bridge(UMH_TEST_BRIDGE_GET_BSET, 0, 0,
						0));
		} else {
			KUNIT_EXPECT_EQ(test, -EPERM, ret);
			KUNIT_EXPECT_EQ(
				test, full.val,
				umh_test_bridge(UMH_TEST_BRIDGE_GET_BSET, 0, 0,
						0));
		}

		if (permitted) {
			strscpy(buffer, "4294967295 511\n", sizeof(buffer));
			call.write = 1;
			call.len = strlen(buffer);
			call.pos = 0;
			KUNIT_EXPECT_EQ(
				test, 0,
				umh_test_bridge(UMH_TEST_BRIDGE_CALL_BSET,
						(unsigned long)&call, 0, 0));
			KUNIT_EXPECT_EQ(
				test, 0xffffULL,
				umh_test_bridge(UMH_TEST_BRIDGE_GET_BSET, 0, 0,
						0));

			strscpy(buffer, "0 1\n", sizeof(buffer));
			call.write = 1;
			call.len = strlen(buffer);
			call.pos = 0;
			KUNIT_EXPECT_EQ(
				test, 0,
				umh_test_bridge(UMH_TEST_BRIDGE_CALL_INHERITABLE,
						(unsigned long)&call, 0, 0));
			KUNIT_EXPECT_EQ(
				test, 1ULL << 32,
				umh_test_bridge(UMH_TEST_BRIDGE_GET_INHERITABLE,
						0, 0, 0));
		}
	}
#endif
}

static int umh_test_concurrent_worker(void *data)
{
	struct umh_test_worker *worker = data;
	atomic_t cleanup_count = ATOMIC_INIT(0);
	int index;

	for (index = 0; index < worker->iterations; index++) {
		struct subprocess_info *info;
		int ret;

		info = call_usermodehelper_setup("", umh_test_empty_argv,
						 umh_test_empty_envp,
						 GFP_KERNEL, NULL,
						 umh_test_count_cleanup,
						 &cleanup_count);
		if (!info) {
			atomic_inc(&worker->errors);
			continue;
		}
#ifdef CONFIG_STATIC_USERMODEHELPER
		if (umh_test_bridge(UMH_TEST_BRIDGE_FREE_INFO,
				    (unsigned long)info, 0, 0))
			atomic_inc(&worker->errors);
		ret = 0;
#else
		ret = call_usermodehelper_exec(info, UMH_WAIT_EXEC);
#endif
		if (ret) {
			atomic_inc(&worker->errors);
			continue;
		}
		if (umh_test_bridge(UMH_TEST_BRIDGE_HELPER_LOCK, 0, 0, 0) ||
		    umh_test_bridge(UMH_TEST_BRIDGE_HELPER_UNLOCK, 0, 0, 0))
			atomic_inc(&worker->errors);
		if (atomic_read(&cleanup_count) != index + 1)
			atomic_inc(&worker->errors);
	}
	complete(&worker->done);
	return 0;
}

static void umh_test_concurrent_requests(struct kunit *test)
{
	struct umh_test_worker workers[UMH_TEST_WORKERS] = {};
	struct task_struct *tasks[UMH_TEST_WORKERS] = {};
	int index;
	bool timed_out = false;

	if (num_online_cpus() < UMH_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");
	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));

	for (index = 0; index < UMH_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].iterations = UMH_TEST_ITERATIONS;
		tasks[index] = kthread_run(umh_test_concurrent_worker,
					   &workers[index], "umh-state-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}
	for (index = 0; index < UMH_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 UMH_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < UMH_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
}

#ifdef CONFIG_RUST_USERMODE_HELPER_STATE
static void umh_test_expect_stage(struct kunit *test, unsigned int stage)
{
	KUNIT_EXPECT_GE(test, rust_usermode_helper_state_test_count(stage), 1);
}

static void umh_test_failure_entries(struct kunit *test)
{
	struct umh_test_context context;
	DECLARE_COMPLETION_ONSTACK(done);
	struct subprocess_info *info;
	unsigned int expected = 0;
	unsigned int stage;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));
	rust_usermode_helper_state_test_reset();

	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_READ_TRYLOCK);
	KUNIT_EXPECT_EQ(test, -EIO, usermodehelper_read_trylock());
	expected++;

	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_READ_LOCK_WAIT);
	KUNIT_EXPECT_EQ(test, -EIO, usermodehelper_read_lock_wait(0));
	expected++;

	KUNIT_EXPECT_EQ(test, 1, usermodehelper_read_lock_wait(1));
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_READ_UNLOCK);
	usermodehelper_read_unlock();
	usermodehelper_read_unlock();
	expected++;

	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_SET_DISABLE);
	__usermodehelper_set_disable_depth(UMH_FREEZING);
	KUNIT_EXPECT_EQ(test, UMH_ENABLED,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_DISABLED, 0, 0, 0));
	expected++;

	rust_usermode_helper_state_test_fail_next(RUST_UMH_TEST_STAGE_DISABLE);
	KUNIT_EXPECT_EQ(test, -EIO, __usermodehelper_disable(UMH_FREEZING));
	KUNIT_EXPECT_EQ(test, UMH_ENABLED,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_DISABLED, 0, 0, 0));
	expected++;

	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_HELPER_LOCK);
	helper_lock();
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
	expected++;

	helper_lock();
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_HELPER_UNLOCK);
	helper_unlock();
	KUNIT_EXPECT_EQ(test, 1,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
	helper_unlock();
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_FREE_INFO);
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&context.cleanup_calls));
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->complete = &done;
	rust_usermode_helper_state_test_fail_next(RUST_UMH_TEST_STAGE_COMPLETE);
	umh_complete(info);
	KUNIT_EXPECT_EQ(test, 0, wait_for_completion_timeout(&done, 1));
	umh_complete(info);
	KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(&done, 1));
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->wait = UMH_NO_WAIT;
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_EXEC_ASYNC);
	KUNIT_EXPECT_EQ(test, -EIO, call_usermodehelper_exec_async(info));
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->wait = UMH_WAIT_PROC;
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_EXEC_SYNC);
	call_usermodehelper_exec_sync(info);
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	info->wait = UMH_WAIT_EXEC;
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_EXEC_WORK);
	call_usermodehelper_exec_work(&info->work);
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	rust_usermode_helper_state_test_fail_next(RUST_UMH_TEST_STAGE_SETUP);
	KUNIT_EXPECT_NULL(test, call_usermodehelper_setup(
					UMH_TEST_PATH, umh_test_empty_argv,
					umh_test_empty_envp, GFP_KERNEL, NULL,
					NULL, NULL));
	expected++;

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	rust_usermode_helper_state_test_fail_next(RUST_UMH_TEST_STAGE_EXEC);
	KUNIT_EXPECT_EQ(test, -EIO,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	call_usermodehelper_freeinfo(info);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	expected++;

	rust_usermode_helper_state_test_fail_next(RUST_UMH_TEST_STAGE_CALL);
	KUNIT_EXPECT_EQ(
		test, -EIO,
		call_usermodehelper(UMH_TEST_PATH, umh_test_invalid_argv,
				    umh_test_empty_envp, UMH_WAIT_EXEC));
	expected++;

#ifdef CONFIG_SYSCTL
	{
		struct umh_proc_call call = {};
		char buffer[16] = {};

		call.buffer = buffer;
		call.len = sizeof(buffer);
		rust_usermode_helper_state_test_fail_next(
			RUST_UMH_TEST_STAGE_PROC_CAP);
		KUNIT_EXPECT_EQ(test, -EIO,
				umh_test_bridge(UMH_TEST_BRIDGE_CALL_BSET,
						(unsigned long)&call, 0, 0));
		expected++;
	}
#endif

	KUNIT_EXPECT_EQ(test, expected,
			rust_usermode_helper_state_test_failure_count());
	for (stage = 0; stage < expected; stage++)
		umh_test_expect_stage(test, stage);
}

static void umh_test_failure_rollback(struct kunit *test)
{
	struct umh_test_context context;
	struct subprocess_info *info;
	int ret;

	KUNIT_ASSERT_EQ(test, 0, umh_test_reset_state(test));
	rust_usermode_helper_state_test_reset();

	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_SETUP_ALLOC);
	KUNIT_EXPECT_EQ(
		test, -ENOMEM,
		call_usermodehelper(UMH_TEST_PATH, umh_test_invalid_argv,
				    umh_test_empty_envp, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	rust_usermode_helper_state_test_fail_next(
		RUST_UMH_TEST_STAGE_EXEC_QUEUE);
	KUNIT_EXPECT_EQ(test, -EIO,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	umh_test_context_init(&context);
	info = umh_test_setup(NULL, umh_test_empty_argv, umh_test_empty_envp,
			      &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));

	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_SET_DISABLED,
					UMH_DISABLED, 0, 0));
	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -EBUSY,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_ASSERT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_ENABLE, 0, 0, 0));

	umh_test_context_init(&context);
	context.init_ret = -EPERM;
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	ret = call_usermodehelper_exec(info, UMH_WAIT_EXEC);
	KUNIT_EXPECT_EQ(test, -EPERM, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.init_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

	umh_test_context_init(&context);
	info = umh_test_setup(UMH_TEST_PATH, umh_test_invalid_argv,
			      umh_test_empty_envp, &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, -ENOENT,
			call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
	KUNIT_EXPECT_EQ(test, 0,
			umh_test_bridge(UMH_TEST_BRIDGE_GET_RUNNING, 0, 0, 0));

#ifndef CONFIG_STATIC_USERMODEHELPER
	umh_test_context_init(&context);
	info = umh_test_setup("", umh_test_empty_argv, umh_test_empty_envp,
			      &context);
	KUNIT_ASSERT_NOT_NULL(test, info);
	KUNIT_EXPECT_EQ(test, 0, call_usermodehelper_exec(info, UMH_WAIT_EXEC));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&context.cleanup_calls));
#endif

	KUNIT_EXPECT_EQ(test, 2,
			rust_usermode_helper_state_test_failure_count());
	umh_test_expect_stage(test, RUST_UMH_TEST_STAGE_SETUP_ALLOC);
	umh_test_expect_stage(test, RUST_UMH_TEST_STAGE_EXEC_QUEUE);
}
#endif

static struct kunit_case usermode_helper_state_test_cases[] = {
	KUNIT_CASE(umh_test_setup_and_combined),
	KUNIT_CASE(umh_test_validation_and_wait_modes),
	KUNIT_CASE(umh_test_work_and_completion_ownership),
	KUNIT_CASE(umh_test_disable_and_read_lock_state),
	KUNIT_CASE(umh_test_init_recovery_and_capability_policy),
	KUNIT_CASE_SLOW(umh_test_concurrent_requests),
#ifdef CONFIG_RUST_USERMODE_HELPER_STATE
	KUNIT_CASE(umh_test_failure_entries),
	KUNIT_CASE(umh_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite usermode_helper_state_test_suite = {
	.name = "usermode-helper-state",
	.test_cases = usermode_helper_state_test_cases,
};

kunit_test_suite(usermode_helper_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for usermode-helper state");
MODULE_LICENSE("GPL");
