// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/firmware.h>
#include <linux/firmware-load-state-rust.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mutex.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/slab.h>
#include <linux/smp.h>
#include <linux/string.h>

#include "../../drivers/base/firmware_loader/firmware.h"
#include "../../drivers/base/firmware_loader/fallback.h"
#include "../../drivers/base/firmware_loader/sysfs.h"

#define FIRMWARE_LOAD_TEST_TIMEOUT_MS 30000

static atomic_t firmware_load_test_name = ATOMIC_INIT(0);

struct firmware_load_test_worker {
	struct fw_sysfs *instance;
	struct fw_priv *fw_priv;
	struct firmware *firmware;
	const char *name;
	u32 opt_flags;
	long timeout;
	int initial_ret;
	int result;
	bool full_fallback;
	struct completion done;
};

struct firmware_load_test_concurrent_worker {
	struct task_struct *task;
	struct completion done;
	bool failed;
	int id;
};

static void make_test_name(char *name, size_t size, const char *tag)
{
	snprintf(name, size, "firmware-load-kunit-%s-%u", tag,
		 atomic_inc_return(&firmware_load_test_name));
}

static noinline struct fw_priv *alloc_test_priv(struct kunit *test,
						const char *tag, u32 opt_flags,
						void *dbuf,
						size_t allocated_size)
{
	struct fw_priv *fw_priv;
	char name[64];
	int ret;

	make_test_name(name, sizeof(name), tag);
	ret = alloc_lookup_fw_priv(name, &fw_cache, &fw_priv, dbuf,
				   allocated_size, 0, opt_flags);
	KUNIT_ASSERT_EQ_MSG(test, 0, ret, "failed to allocate test request %s",
			    name);
	KUNIT_ASSERT_NOT_NULL(test, fw_priv);
	return fw_priv;
}

static noinline struct fw_sysfs *
create_test_instance(struct kunit *test, struct fw_priv *fw_priv,
		     const char *tag, u32 opt_flags,
		     struct firmware **firmware_out)
{
	struct fw_sysfs *fw_sysfs;
	struct firmware *firmware;
	char name[64];
	int ret;

	make_test_name(name, sizeof(name), tag);
	firmware = kunit_kzalloc(test, sizeof(*firmware), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, firmware);
	firmware->priv = fw_priv;

	fw_sysfs = fw_create_instance(firmware, name, NULL, opt_flags);
	ret = IS_ERR(fw_sysfs) ? PTR_ERR(fw_sysfs) : 0;
	KUNIT_ASSERT_EQ_MSG(test, 0, ret, "failed to create instance %s", name);
	fw_sysfs->fw_priv = fw_priv;
	if (firmware_out)
		*firmware_out = firmware;
	return fw_sysfs;
}

static noinline int firmware_load_test_worker(void *data)
{
	struct firmware_load_test_worker *worker = data;

	if (worker->full_fallback) {
		worker->result = firmware_fallback_sysfs(worker->firmware,
							 worker->name, NULL,
							 worker->opt_flags,
							 worker->initial_ret);
	} else {
		worker->result = firmware_load_state_test_load_sysfs_fallback(
			worker->instance, worker->timeout);
	}

	complete(&worker->done);
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
	return 0;
}

static noinline int firmware_load_test_concurrent_worker(void *data)
{
	struct firmware_load_test_concurrent_worker *worker = data;
	struct fw_priv *fw_priv;
	char name[64];
	int index;
	int ret;

	for (index = 0; index < 64; index++) {
		snprintf(name, sizeof(name), "firmware-load-concurrent-%d-%u",
			 worker->id, index);
		ret = alloc_lookup_fw_priv(name, &fw_cache, &fw_priv, NULL, 0,
					   0, 0);
		if (ret) {
			worker->failed = true;
			break;
		}

		fw_state_start(fw_priv);
		if (!fw_state_is_loading(fw_priv))
			worker->failed = true;
		fw_state_done(fw_priv);
		if (!fw_state_is_done(fw_priv))
			worker->failed = true;
		free_fw_priv(fw_priv);
		if (worker->failed)
			break;
	}

	complete(&worker->done);
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
	return 0;
}

static noinline bool firmware_load_test_wait_pending(struct fw_priv *fw_priv)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(FIRMWARE_LOAD_TEST_TIMEOUT_MS);

	while (!firmware_load_state_test_pending_contains(fw_priv) &&
	       time_before(jiffies, deadline)) {
		cond_resched();
	}
	return firmware_load_state_test_pending_contains(fw_priv);
}

static noinline bool
wait_for_fallback_pending(struct kunit *test,
			  struct firmware_load_test_worker *worker)
{
	if (firmware_load_test_wait_pending(worker->fw_priv))
		return true;

	KUNIT_FAIL(test, "fallback request did not enter the pending list");
	mutex_lock(&fw_lock);
	fw_state_aborted(worker->fw_priv);
	mutex_unlock(&fw_lock);
	complete_all(&worker->fw_priv->fw_st.completion);
	return false;
}

static noinline void finish_fallback_request(struct fw_priv *fw_priv)
{
	mutex_lock(&fw_lock);
	fw_state_start(fw_priv);
	fw_state_done(fw_priv);
	mutex_unlock(&fw_lock);
}

static noinline bool wait_for_worker(struct kunit *test,
				     struct firmware_load_test_worker *worker,
				     struct task_struct *task)
{
	bool completed;

	completed = wait_for_completion_timeout(
		&worker->done, msecs_to_jiffies(FIRMWARE_LOAD_TEST_TIMEOUT_MS));
	if (!completed) {
		mutex_lock(&fw_lock);
		fw_state_aborted(worker->fw_priv);
		mutex_unlock(&fw_lock);
		complete_all(&worker->fw_priv->fw_st.completion);
		KUNIT_FAIL(test, "fallback worker did not finish");
	}
	kthread_stop(task);
	return completed;
}

static noinline void
run_direct_sysfs_fallback(struct kunit *test,
			  struct firmware_load_test_worker *worker,
			  int expected_result, bool complete)
{
	struct task_struct *task;

	init_completion(&worker->done);
	task = kthread_run(firmware_load_test_worker, worker,
			   "firmware-load-kunit");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));

	if (complete) {
		KUNIT_EXPECT_TRUE(test,
				  wait_for_fallback_pending(test, worker));
		finish_fallback_request(worker->fw_priv);
	}

	if (wait_for_worker(test, worker, task))
		KUNIT_EXPECT_EQ(test, expected_result, worker->result);
}

static noinline void run_full_fallback(struct kunit *test,
				       struct firmware_load_test_worker *worker,
				       int expected_result, bool complete)
{
	struct task_struct *task;

	init_completion(&worker->done);
	task = kthread_run(firmware_load_test_worker, worker,
			   "firmware-full-kunit");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));

	if (complete) {
		KUNIT_EXPECT_TRUE(test,
				  wait_for_fallback_pending(test, worker));
		finish_fallback_request(worker->fw_priv);
	}

	if (wait_for_worker(test, worker, task))
		KUNIT_EXPECT_EQ(test, expected_result, worker->result);
}

static void firmware_load_state_test_state_transitions(struct kunit *test)
{
	struct fw_priv *fw_priv;

	fw_priv = alloc_test_priv(test, "state", FW_OPT_NOCACHE, NULL, 0);

	fw_state_init(fw_priv);
	KUNIT_EXPECT_EQ(test, FW_STATUS_UNKNOWN,
			READ_ONCE(fw_priv->fw_st.status));
	KUNIT_EXPECT_FALSE(test, fw_state_is_loading(fw_priv));
	KUNIT_EXPECT_FALSE(test, fw_state_is_done(fw_priv));
	KUNIT_EXPECT_FALSE(test, fw_state_is_aborted(fw_priv));

	fw_state_start(fw_priv);
	KUNIT_EXPECT_TRUE(test, fw_state_is_loading(fw_priv));
	fw_state_done(fw_priv);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));
	KUNIT_EXPECT_EQ(test, 0,
			firmware_load_state_test_wait_timeout(fw_priv, 1));

	fw_state_aborted(fw_priv);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			firmware_load_state_test_wait_timeout(fw_priv, 1));

	fw_state_init(fw_priv);
	KUNIT_EXPECT_EQ(test, -ETIMEDOUT,
			firmware_load_state_test_wait_timeout(fw_priv, 0));

	free_fw_priv(fw_priv);
}

static void firmware_load_state_test_lookup_batching(struct kunit *test)
{
	struct fw_priv *cached;
	struct fw_priv *shared;
	struct fw_priv *uncached;
	struct fw_priv *partial;
	u8 partial_data[8] = {};
	char name[64];
	int ret;

	make_test_name(name, sizeof(name), "cache");
	ret = alloc_lookup_fw_priv(name, &fw_cache, &cached, NULL, 0, 0, 0);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, list_empty(&cached->list));

	ret = alloc_lookup_fw_priv(name, &fw_cache, &shared, NULL, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_PTR_EQ(test, cached, shared);

	free_fw_priv(cached);
	KUNIT_EXPECT_FALSE(test, list_empty(&cached->list));
	free_fw_priv(shared);

	ret = alloc_lookup_fw_priv(name, &fw_cache, &uncached, NULL, 0, 0,
				   FW_OPT_NOCACHE);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, list_empty(&uncached->list));
	KUNIT_EXPECT_EQ(test, FW_OPT_NOCACHE, uncached->opt_flags);
	free_fw_priv(uncached);

	ret = alloc_lookup_fw_priv(name, &fw_cache, &partial, partial_data,
				   sizeof(partial_data), 4,
				   FW_OPT_NOCACHE | FW_OPT_PARTIAL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, (void *)partial_data, partial->data);
	KUNIT_EXPECT_EQ(test, (size_t)sizeof(partial_data),
			partial->allocated_size);
	free_fw_priv(partial);

	partial = NULL;
	ret = alloc_lookup_fw_priv("firmware-load-kunit-no-buffer", &fw_cache,
				   &partial, NULL, 0, 0, FW_OPT_PARTIAL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, partial);

	partial = NULL;
	ret = alloc_lookup_fw_priv("firmware-load-kunit-bad-offset", &fw_cache,
				   &partial, partial_data, sizeof(partial_data),
				   4, 0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, partial);
}

static void firmware_load_state_test_assignment(struct kunit *test)
{
	u8 data[16] = {};
	struct fw_priv *fw_priv;
	struct firmware firmware = {};
	int ret;

	fw_priv = alloc_test_priv(test, "assign", FW_OPT_NOCACHE, data,
				  sizeof(data));
	firmware.priv = fw_priv;

	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, -ENOENT, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);
	KUNIT_EXPECT_EQ(test, 0, firmware.size);

	fw_priv->size = sizeof(data);
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, fw_priv, firmware.priv);
	KUNIT_EXPECT_PTR_EQ(test, (void *)data, firmware.data);
	KUNIT_EXPECT_EQ(test, sizeof(data), firmware.size);

	fw_state_aborted(fw_priv);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, -ENOENT, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);

	free_fw_priv(fw_priv);
}

static void firmware_load_state_test_abort_and_pending(struct kunit *test)
{
	struct fw_priv *requester;
	struct fw_priv *uevent;

	requester = alloc_test_priv(test, "pending", FW_OPT_NOCACHE, NULL, 0);
	uevent = alloc_test_priv(test, "uevent", FW_OPT_NOCACHE, NULL, 0);
	requester->need_uevent = false;
	uevent->need_uevent = true;
	fw_load_abort_all = false;

	firmware_load_state_test_pending_add(uevent);
	firmware_load_state_test_pending_add(requester);
	KUNIT_EXPECT_FALSE(test, firmware_load_state_test_pending_empty());

	kill_pending_fw_fallback_reqs(false);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(requester));
	KUNIT_EXPECT_EQ(test, FW_STATUS_UNKNOWN,
			READ_ONCE(uevent->fw_st.status));
	KUNIT_EXPECT_TRUE(test,
			  firmware_load_state_test_pending_contains(uevent));
	KUNIT_EXPECT_FALSE(test, fw_load_abort_all);

	kill_pending_fw_fallback_reqs(true);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(uevent));
	KUNIT_EXPECT_TRUE(test, fw_load_abort_all);
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());

	fw_load_abort_all = false;
	free_fw_priv(requester);
	free_fw_priv(uevent);
}

static void firmware_load_state_test_policy_and_timeouts(struct kunit *test)
{
	struct firmware_fallback_config original = fw_fallback_config;

	fw_fallback_config.force_sysfs_fallback = 0;
	fw_fallback_config.ignore_sysfs_fallback = 0;
	fw_fallback_config.old_timeout = 0;
	fw_fallback_config.loading_timeout = 37;

	KUNIT_EXPECT_FALSE(test, firmware_load_state_test_force_fallback(0));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_force_fallback(
					FW_OPT_USERHELPER));
	KUNIT_EXPECT_FALSE(test, firmware_load_state_test_run_fallback(
					 FW_OPT_NOFALLBACK_SYSFS));
	KUNIT_EXPECT_TRUE(
		test, firmware_load_state_test_run_fallback(FW_OPT_USERHELPER));

	fw_fallback_config.ignore_sysfs_fallback = 1;
	KUNIT_EXPECT_FALSE(
		test, firmware_load_state_test_run_fallback(FW_OPT_USERHELPER));
	fw_fallback_config.ignore_sysfs_fallback = 0;
	fw_fallback_config.force_sysfs_fallback = 1;
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_run_fallback(0));
	fw_fallback_config.force_sysfs_fallback = 0;

	fw_fallback_set_cache_timeout();
	KUNIT_EXPECT_EQ(test, 37, fw_fallback_config.old_timeout);
	KUNIT_EXPECT_EQ(test, 10, fw_fallback_config.loading_timeout);
	fw_fallback_set_default_timeout();
	KUNIT_EXPECT_EQ(test, 37, fw_fallback_config.loading_timeout);
	KUNIT_EXPECT_EQ(test, 37L * HZ,
			firmware_load_state_test_loading_timeout());

	fw_fallback_config.loading_timeout = 0;
	KUNIT_EXPECT_EQ(test, MAX_JIFFY_OFFSET,
			firmware_load_state_test_loading_timeout());
	fw_fallback_config.loading_timeout = -1;
	KUNIT_EXPECT_EQ(test, MAX_JIFFY_OFFSET,
			firmware_load_state_test_loading_timeout());

	fw_fallback_config = original;
}

static void firmware_load_state_test_sysfs_terminal_checks(struct kunit *test)
{
	struct fw_priv *fw_priv;
	struct fw_sysfs *fw_sysfs;
	struct firmware *firmware;
	int ret;

	fw_priv = alloc_test_priv(test, "done", FW_OPT_NOCACHE, NULL, 0);
	fw_state_done(fw_priv);
	fw_sysfs = create_test_instance(test, fw_priv, "done-instance",
					FW_OPT_NOCACHE | FW_OPT_NO_WARN,
					&firmware);
	ret = firmware_load_state_test_load_sysfs_fallback(fw_sysfs, 1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "aborted", FW_OPT_NOCACHE, NULL, 0);
	fw_state_aborted(fw_priv);
	fw_sysfs = create_test_instance(test, fw_priv, "aborted-instance",
					FW_OPT_NOCACHE | FW_OPT_NO_WARN,
					&firmware);
	ret = firmware_load_state_test_load_sysfs_fallback(fw_sysfs, 1);
	KUNIT_EXPECT_EQ(test, -EINTR, ret);
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "abort-check", FW_OPT_NOCACHE, NULL, 0);
	fw_sysfs = create_test_instance(test, fw_priv, "abort-check-instance",
					FW_OPT_NOCACHE, &firmware);
	fw_load_abort(fw_sysfs);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	fw_sysfs = create_test_instance(test, fw_priv, "abort-done-instance",
					FW_OPT_NOCACHE, &firmware);
	fw_state_done(fw_priv);
	fw_load_abort(fw_sysfs);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));
	KUNIT_EXPECT_FALSE(test, fw_state_is_aborted(fw_priv));

	/* Release the two initialized instances that did not enter fallback. */
	put_device(&fw_sysfs->dev);
	free_fw_priv(fw_priv);
}

static void firmware_load_state_test_sysfs_wait_and_cleanup(struct kunit *test)
{
	u8 data[16] = {};
	struct firmware_load_test_worker worker = {};
	struct fw_priv *fw_priv;

	fw_priv = alloc_test_priv(test, "sysfs-wait",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker.fw_priv = fw_priv;
	worker.opt_flags = FW_OPT_NOCACHE | FW_OPT_NO_WARN;
	worker.timeout = 1;
	worker.instance =
		create_test_instance(test, fw_priv, "sysfs-wait-instance",
				     worker.opt_flags, &worker.firmware);

	run_direct_sysfs_fallback(test, &worker, 0, true);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);
}

static void firmware_load_state_test_full_fallback(struct kunit *test)
{
	struct firmware_fallback_config original = fw_fallback_config;
	struct firmware_load_test_worker worker = {};
	struct fw_priv *fw_priv;
	u8 data[16] = {};
	char name[64];

	fw_fallback_config.ignore_sysfs_fallback = 0;
	fw_fallback_config.force_sysfs_fallback = 0;
	make_test_name(name, sizeof(name), "full");
	fw_priv = alloc_test_priv(test, "full-priv",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = data[0] + sizeof(data);
	worker.fw_priv = fw_priv;
	worker.firmware =
		kunit_kzalloc(test, sizeof(*worker.firmware), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, worker.firmware);
	worker.firmware->priv = fw_priv;
	worker.name = name;
	worker.opt_flags = FW_OPT_USERHELPER | FW_OPT_NOCACHE | FW_OPT_NO_WARN;
	worker.full_fallback = true;
	worker.initial_ret = -ENOENT;

	run_full_fallback(test, &worker, 0, true);
	KUNIT_EXPECT_PTR_EQ(test, fw_priv, worker.firmware->priv);
	KUNIT_EXPECT_PTR_EQ(test, (void *)data, worker.firmware->data);
	KUNIT_EXPECT_EQ(test, fw_priv->size, worker.firmware->size);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));

	fw_fallback_config = original;
	free_fw_priv(fw_priv);
}

static void firmware_load_state_test_concurrent(struct kunit *test)
{
	struct firmware_load_test_concurrent_worker workers[4] = {};
	int started = 0;
	int index;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires concurrent CPUs");
		return;
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].id = index;
		init_completion(&workers[index].done);
		workers[index].task = kthread_run(
			firmware_load_test_concurrent_worker, &workers[index],
			"firmware-concurrent-kunit");
		if (IS_ERR_OR_NULL(workers[index].task)) {
			workers[index].task = NULL;
			break;
		}
		started++;
	}
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(workers), started);

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		bool completed;

		if (!workers[index].task)
			continue;
		completed = wait_for_completion_timeout(
			&workers[index].done,
			msecs_to_jiffies(FIRMWARE_LOAD_TEST_TIMEOUT_MS));
		KUNIT_EXPECT_TRUE(test, completed);
		kthread_stop(workers[index].task);
		KUNIT_EXPECT_FALSE(test, workers[index].failed);
	}
}

#ifdef CONFIG_RUST_FIRMWARE_LOAD_STATE
static noinline void firmware_load_state_test_failure_lookup(struct kunit *test)
{
	struct fw_priv *fw_priv;
	char failed_name[64];
	int ret;

	/*
	 * Lookup failure before duplicate admission must preserve the original
	 * reference and retry. Allocation and publication stops must roll back.
	 */
	fw_priv = alloc_test_priv(test, "failure-lookup", 0, NULL, 0);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_LOOKUP_EXISTING);
	{
		struct fw_priv *found = NULL;

		ret = alloc_lookup_fw_priv(fw_priv->fw_name, &fw_cache, &found,
					   NULL, 0, 0, 0);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		KUNIT_EXPECT_EQ(test, 1,
				rust_firmware_load_state_test_failure_count());
	}
	rust_firmware_load_state_test_reset();
	{
		struct fw_priv *found = NULL;

		ret = alloc_lookup_fw_priv(fw_priv->fw_name, &fw_cache, &found,
					   NULL, 0, 0, 0);
		KUNIT_EXPECT_EQ(test, 1, ret);
		KUNIT_EXPECT_PTR_EQ(test, fw_priv, found);
		free_fw_priv(found);
	}
	free_fw_priv(fw_priv);

	make_test_name(failed_name, sizeof(failed_name), "failure-new");
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_LOOKUP_ALLOCATE);
	{
		struct fw_priv *found = NULL;

		ret = alloc_lookup_fw_priv(failed_name, &fw_cache, &found, NULL,
					   0, 0, 0);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		KUNIT_EXPECT_EQ(test, 1,
				rust_firmware_load_state_test_failure_count());
	}

	make_test_name(failed_name, sizeof(failed_name), "failure-publish");
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_LOOKUP_PUBLISH);
	{
		struct fw_priv *found = NULL;

		ret = alloc_lookup_fw_priv(failed_name, &fw_cache, &found, NULL,
					   0, 0, 0);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		KUNIT_EXPECT_PTR_EQ(test, NULL, found);
		KUNIT_EXPECT_PTR_EQ(test, NULL, __lookup_fw_priv(failed_name));
	}
	rust_firmware_load_state_test_reset();
}

static noinline void
firmware_load_state_test_failure_assignment(struct kunit *test)
{
	struct fw_priv *fw_priv;
	struct firmware firmware;
	u8 data[16] = {};
	int original_cache_state;
	int ret;

	/*
	 * Assignment stops must preserve an unpublished firmware result.  The
	 * cache timeout and cache mode are restored before retry.
	 */
	fw_priv = alloc_test_priv(test, "failure-assign", FW_OPT_NOCACHE, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_ASSIGN_PUBLISH);
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);
	KUNIT_EXPECT_EQ(test, 0, firmware.size);
	rust_firmware_load_state_test_reset();
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_PTR_EQ(test, (void *)data, firmware.data);
	free_fw_priv(fw_priv);

	original_cache_state = firmware_load_state_test_cache_state_get();
	fw_priv = alloc_test_priv(test, "failure-cache", 0, NULL, 0);
	fw_priv->size = sizeof(data);
	firmware_load_state_test_cache_state_set(1);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_ASSIGN_PIGGYBACK);
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);
	firmware_load_state_test_cache_state_set(original_cache_state);
	rust_firmware_load_state_test_reset();
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-devm", FW_OPT_UEVENT, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_ASSIGN_DEVRES);
	ret = assign_fw(&firmware, (struct device *)data);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);
	rust_firmware_load_state_test_reset();
	ret = assign_fw(&firmware, NULL);
	KUNIT_EXPECT_EQ(test, 0, ret);
	free_fw_priv(fw_priv);
}

static noinline void firmware_load_state_test_failure_abort(struct kunit *test)
{
	struct fw_priv *fw_priv;
	struct firmware firmware;

	/*
	 * Batched and pending abort stops must leave every request untouched.
	 */
	fw_priv = alloc_test_priv(test, "failure-abort-batch", FW_OPT_NOCACHE,
				  NULL, 0);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_ABORT_BATCH);
	fw_abort_batch_reqs(&firmware);
	KUNIT_EXPECT_EQ(test, FW_STATUS_UNKNOWN,
			READ_ONCE(fw_priv->fw_st.status));
	rust_firmware_load_state_test_reset();
	fw_abort_batch_reqs(&firmware);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-abort-pending", FW_OPT_NOCACHE,
				  NULL, 0);
	fw_priv->need_uevent = false;
	firmware_load_state_test_pending_add(fw_priv);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_ABORT_PENDING);
	kill_pending_fw_fallback_reqs(false);
	KUNIT_EXPECT_EQ(test, FW_STATUS_UNKNOWN,
			READ_ONCE(fw_priv->fw_st.status));
	KUNIT_EXPECT_TRUE(test,
			  firmware_load_state_test_pending_contains(fw_priv));
	rust_firmware_load_state_test_reset();
	kill_pending_fw_fallback_reqs(false);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	free_fw_priv(fw_priv);
}

static noinline void
firmware_load_state_test_failure_timeout(struct kunit *test)
{
	struct firmware_fallback_config original_config = fw_fallback_config;

	/*
	 * Timeout save, set, and restore stops must preserve both values.
	 */
	fw_fallback_config.loading_timeout = 37;
	fw_fallback_config.old_timeout = 23;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_SAVE_TIMEOUT);
	fw_fallback_set_cache_timeout();
	KUNIT_EXPECT_EQ(test, 37, fw_fallback_config.loading_timeout);
	KUNIT_EXPECT_EQ(test, 23, fw_fallback_config.old_timeout);

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_SET_TIMEOUT);
	fw_fallback_set_cache_timeout();
	KUNIT_EXPECT_EQ(test, 37, fw_fallback_config.loading_timeout);
	KUNIT_EXPECT_EQ(test, 23, fw_fallback_config.old_timeout);
	rust_firmware_load_state_test_reset();
	fw_fallback_set_cache_timeout();
	KUNIT_EXPECT_EQ(test, 10, fw_fallback_config.loading_timeout);

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_RESTORE_TIMEOUT);
	fw_fallback_set_default_timeout();
	KUNIT_EXPECT_EQ(test, 10, fw_fallback_config.loading_timeout);
	rust_firmware_load_state_test_reset();
	fw_fallback_set_default_timeout();
	KUNIT_EXPECT_EQ(test, 37, fw_fallback_config.loading_timeout);
	fw_fallback_config = original_config;
}

static noinline void firmware_load_state_test_failure_helper(struct kunit *test)
{
	struct firmware_load_test_worker worker;
	struct fw_priv *fw_priv;
	struct firmware firmware;
	u8 data[16] = {};
	int ret;

	/*
	 * Security and usermode-helper stop gates must release every acquired
	 * lock and never invoke the next step.
	 */
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_POLICY_SECURITY);
	KUNIT_EXPECT_FALSE(test, fw_run_sysfs_fallback(FW_OPT_USERHELPER));
	KUNIT_EXPECT_EQ(test, 1, rust_firmware_load_state_test_failure_count());
	rust_firmware_load_state_test_reset();
	KUNIT_EXPECT_TRUE(test, fw_run_sysfs_fallback(FW_OPT_USERHELPER));

	fw_priv = alloc_test_priv(test, "failure-helper",
				  FW_OPT_USERHELPER | FW_OPT_NOCACHE |
					  FW_OPT_NO_WARN,
				  data, sizeof(data));
	fw_priv->size = sizeof(data);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_UMH_TRYLOCK);
	ret = firmware_fallback_sysfs(&firmware, fw_priv->fw_name, NULL,
				      fw_priv->opt_flags, -ENOENT);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_FALSE(test, fw_state_is_aborted(fw_priv));

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_INSTANCE_CREATE);
	ret = firmware_fallback_sysfs(&firmware, fw_priv->fw_name, NULL,
				      fw_priv->opt_flags, -ENOENT);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_FALSE(test, fw_state_is_aborted(fw_priv));

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_LOAD);
	ret = firmware_fallback_sysfs(&firmware, fw_priv->fw_name, NULL,
				      fw_priv->opt_flags, -ENOENT);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_FALSE(test, fw_state_is_aborted(fw_priv));

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_ASSIGN);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.firmware = &firmware;
	worker.name = fw_priv->fw_name;
	worker.opt_flags = fw_priv->opt_flags;
	worker.initial_ret = -ENOENT;
	worker.full_fallback = true;
	run_full_fallback(test, &worker, -EIO, true);
	KUNIT_EXPECT_PTR_EQ(test, NULL, firmware.data);
	rust_firmware_load_state_test_reset();
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.firmware = &firmware;
	worker.name = fw_priv->fw_name;
	worker.opt_flags = fw_priv->opt_flags;
	worker.initial_ret = -ENOENT;
	worker.full_fallback = true;
	run_full_fallback(test, &worker, 0, false);
	KUNIT_EXPECT_PTR_EQ(test, (void *)data, firmware.data);
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-umh-wait",
				  FW_OPT_USERHELPER | FW_OPT_NOWAIT |
					  FW_OPT_NOCACHE | FW_OPT_NO_WARN,
				  data, sizeof(data));
	fw_priv->size = sizeof(data);
	memset(&firmware, 0, sizeof(firmware));
	firmware.priv = fw_priv;
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_UMH_WAIT);
	ret = firmware_fallback_sysfs(&firmware, fw_priv->fw_name, NULL,
				      fw_priv->opt_flags, -ENOENT);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	free_fw_priv(fw_priv);
}

static noinline void firmware_load_state_test_failure_sysfs(struct kunit *test)
{
	struct firmware_load_test_worker worker;
	struct fw_priv *fw_priv;
	u8 data[16] = {};

	/*
	 * Sysfs publication stops before device_add must not delete an
	 * unpublished device. Later stops must delete the device and abort the
	 * linked request.
	 */
	rust_firmware_load_state_test_reset();
	fw_priv = alloc_test_priv(test, "failure-suppress",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance =
		create_test_instance(test, fw_priv, "failure-suppress-instance",
				     worker.opt_flags, &worker.firmware);
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_SUPPRESS);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);

	rust_firmware_load_state_test_reset();
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance = create_test_instance(test, fw_priv,
					       "failure-device-add-instance",
					       worker.opt_flags,
					       &worker.firmware);
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_DEVICE_ADD);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	rust_firmware_load_state_test_reset();
	fw_state_done(fw_priv);
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-abort-check",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance = create_test_instance(test, fw_priv,
					       "failure-abort-check-instance",
					       worker.opt_flags,
					       &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_ABORT_CHECK);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	fw_state_done(fw_priv);
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-pending-add",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance = create_test_instance(test, fw_priv,
					       "failure-pending-add-instance",
					       worker.opt_flags,
					       &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_PENDING_ADD);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	fw_state_done(fw_priv);
	free_fw_priv(fw_priv);

	fw_priv =
		alloc_test_priv(test, "failure-uevent-set",
				FW_OPT_NOCACHE | FW_OPT_NO_WARN | FW_OPT_UEVENT,
				data, sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance = create_test_instance(test, fw_priv,
					       "failure-uevent-set-instance",
					       worker.opt_flags,
					       &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_UEVENT_SET);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);

	fw_priv =
		alloc_test_priv(test, "failure-uevent-publish",
				FW_OPT_NOCACHE | FW_OPT_NO_WARN | FW_OPT_UEVENT,
				data, sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance = create_test_instance(
		test, fw_priv, "failure-uevent-publish-instance",
		worker.opt_flags, &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_UEVENT_PUBLISH);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-wait",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance =
		create_test_instance(test, fw_priv, "failure-wait-instance",
				     worker.opt_flags, &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_WAIT);
	run_direct_sysfs_fallback(test, &worker, -EIO, false);
	KUNIT_EXPECT_TRUE(test, fw_state_is_aborted(fw_priv));
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
	free_fw_priv(fw_priv);

	fw_priv = alloc_test_priv(test, "failure-cleanup",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker = (struct firmware_load_test_worker){};
	worker.fw_priv = fw_priv;
	worker.opt_flags = fw_priv->opt_flags;
	worker.instance =
		create_test_instance(test, fw_priv, "failure-cleanup-instance",
				     worker.opt_flags, &worker.firmware);
	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_fail_next(
		RUST_FIRMWARE_LOAD_TEST_SYSFS_CLEANUP);
	run_direct_sysfs_fallback(test, &worker, -EIO, true);
	KUNIT_EXPECT_TRUE(test, fw_state_is_done(fw_priv));
	free_fw_priv(fw_priv);

	rust_firmware_load_state_test_reset();
	KUNIT_EXPECT_TRUE(test, firmware_load_state_test_pending_empty());
}

static void firmware_load_state_test_failure_recovery(struct kunit *test)
{
	firmware_load_state_test_failure_lookup(test);
	firmware_load_state_test_failure_assignment(test);
	firmware_load_state_test_failure_abort(test);
	firmware_load_state_test_failure_timeout(test);
	firmware_load_state_test_failure_helper(test);
	firmware_load_state_test_failure_sysfs(test);
}

static void firmware_load_state_test_trace(struct kunit *test)
{
	static const u32 expected[] = {
		RUST_FIRMWARE_LOAD_TEST_POLICY_SECURITY,
		RUST_FIRMWARE_LOAD_TEST_UMH_TRYLOCK,
		RUST_FIRMWARE_LOAD_TEST_INSTANCE_CREATE,
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_LOAD,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_SUPPRESS,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_DEVICE_ADD,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_ABORT_CHECK,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_PENDING_ADD,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_WAIT,
		RUST_FIRMWARE_LOAD_TEST_SYSFS_CLEANUP,
		RUST_FIRMWARE_LOAD_TEST_FALLBACK_ASSIGN,
		RUST_FIRMWARE_LOAD_TEST_ASSIGN_PUBLISH,
	};
	struct firmware_fallback_config original = fw_fallback_config;
	struct firmware_load_test_worker worker = {};
	struct fw_priv *fw_priv;
	u8 data[16] = {};
	char name[64];
	u32 index;

	fw_fallback_config.ignore_sysfs_fallback = 0;
	fw_fallback_config.force_sysfs_fallback = 0;
	make_test_name(name, sizeof(name), "trace");
	fw_priv = alloc_test_priv(test, "trace-priv",
				  FW_OPT_NOCACHE | FW_OPT_NO_WARN, data,
				  sizeof(data));
	fw_priv->size = sizeof(data);
	worker.fw_priv = fw_priv;
	worker.firmware =
		kunit_kzalloc(test, sizeof(*worker.firmware), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, worker.firmware);
	worker.firmware->priv = fw_priv;
	worker.name = name;
	worker.opt_flags = FW_OPT_USERHELPER | FW_OPT_NOCACHE | FW_OPT_NO_WARN;
	worker.full_fallback = true;
	worker.initial_ret = -ENOENT;

	rust_firmware_load_state_test_reset();
	rust_firmware_load_state_test_scope(fw_priv);
	rust_firmware_load_state_test_capture(true);
	run_full_fallback(test, &worker, 0, true);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_firmware_load_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected); index++)
		KUNIT_EXPECT_EQ(test, expected[index],
				rust_firmware_load_state_test_trace_at(index));
	KUNIT_EXPECT_EQ(test, 1,
			rust_firmware_load_state_test_stage_count(
				RUST_FIRMWARE_LOAD_TEST_POLICY_SECURITY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_firmware_load_state_test_stage_count(
				RUST_FIRMWARE_LOAD_TEST_SYSFS_PENDING_ADD));
	KUNIT_EXPECT_EQ(test, 1,
			rust_firmware_load_state_test_stage_count(
				RUST_FIRMWARE_LOAD_TEST_FALLBACK_ASSIGN));
	rust_firmware_load_state_test_reset();
	fw_fallback_config = original;
	free_fw_priv(fw_priv);
}
#endif

static struct kunit_case firmware_load_state_test_cases[] = {
	KUNIT_CASE(firmware_load_state_test_state_transitions),
	KUNIT_CASE(firmware_load_state_test_lookup_batching),
	KUNIT_CASE(firmware_load_state_test_assignment),
	KUNIT_CASE(firmware_load_state_test_abort_and_pending),
	KUNIT_CASE(firmware_load_state_test_policy_and_timeouts),
	KUNIT_CASE(firmware_load_state_test_sysfs_terminal_checks),
	KUNIT_CASE(firmware_load_state_test_sysfs_wait_and_cleanup),
	KUNIT_CASE(firmware_load_state_test_full_fallback),
	KUNIT_CASE(firmware_load_state_test_concurrent),
#ifdef CONFIG_RUST_FIRMWARE_LOAD_STATE
	KUNIT_CASE(firmware_load_state_test_failure_recovery),
	KUNIT_CASE(firmware_load_state_test_trace),
#endif
	{}
};

static struct kunit_suite firmware_load_state_test_suite = {
	.name = "firmware_load_state",
	.test_cases = firmware_load_state_test_cases,
};

kunit_test_suite(firmware_load_state_test_suite);
