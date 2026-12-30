// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/capability.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/err.h>
#include <linux/errno.h>
#include <linux/file.h>
#include <linux/irqflags.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/nsproxy.h>
#include <linux/proc_ns.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/seq_file.h>
#include <linux/smp.h>
#include <linux/string.h>
#include <linux/syscalls.h>
#include <linux/time.h>
#include <linux/time_namespace.h>
#include <linux/time-namespace-state-rust.h>
#include <linux/user_namespace.h>

#define TIME_NAMESPACE_TEST_WORKERS 4
#define TIME_NAMESPACE_TEST_ROUNDS 32
#define TIME_NAMESPACE_TEST_TIMEOUT (30 * HZ)

enum time_namespace_test_stage {
	TIME_NAMESPACE_TEST_STAGE_NONE,
	TIME_NAMESPACE_TEST_STAGE_DO_TIMENS,
	TIME_NAMESPACE_TEST_STAGE_CURRENT_GET,
	TIME_NAMESPACE_TEST_STAGE_CURRENT_PUT,
	TIME_NAMESPACE_TEST_STAGE_CHILDREN_GET,
	TIME_NAMESPACE_TEST_STAGE_CHILDREN_PUT,
	TIME_NAMESPACE_TEST_STAGE_COPY,
	TIME_NAMESPACE_TEST_STAGE_COPY_PUT,
	TIME_NAMESPACE_TEST_STAGE_SET_OFFSET,
	TIME_NAMESPACE_TEST_STAGE_COMPLETE,
};

static const struct file_operations time_namespace_test_fops = {};

struct time_namespace_test_child {
	struct completion ready;
	struct completion release;
	struct task_struct *task;
	struct time_namespace *ns;
	int ret;
	pid_t pid;
	bool started;
};

struct time_namespace_test_install_job {
	struct completion done;
	struct task_struct *task;
	struct time_namespace *target;
	bool task_stopped;
	int ret;
	bool valid;
};

struct time_namespace_test_fork_job {
	struct completion done;
	struct task_struct *task;
	struct time_namespace *source;
	struct time_namespace *target;
	int unshare_ret;
	int exec_ret;
	bool task_stopped;
	bool valid;
};

struct time_namespace_test_concurrent {
	struct completion started;
	struct completion done;
	struct completion *start_gate;
	struct time_namespace_test_child *child;
	struct file *file;
	unsigned int index;
	atomic_t loops;
	atomic_t errors;
	atomic_t stage;
	atomic_t result;
};

struct time_namespace_test_workers {
	struct time_namespace_test_concurrent jobs[TIME_NAMESPACE_TEST_WORKERS];
	struct task_struct *tasks[TIME_NAMESPACE_TEST_WORKERS];
	struct completion start_gate;
	bool task_refs[TIME_NAMESPACE_TEST_WORKERS];
};

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
struct time_namespace_state_test_fixture {
	struct time_namespace_state_test_context context;
	struct time_namespace current_ns;
	struct time_namespace child_ns;
	struct time_namespace allocated_ns;
	struct user_namespace user_ns;
	struct nsproxy nsproxy;
	struct nsset nsset;
	unsigned long flags;
	bool irq_saved;
};
#endif

static void
time_namespace_test_stop_child_raw(struct time_namespace_test_child *child)
{
	int status;

	if (!child->started)
		return;
	complete(&child->release);
	kernel_wait(child->pid, &status);
	child->started = false;
}

static void time_namespace_test_child_action(void *data)
{
	struct time_namespace_test_child *child = data;

	time_namespace_test_stop_child_raw(child);
}

static void time_namespace_test_file_action(void *data)
{
	fput(data);
}

static int time_namespace_test_child_exec(void *data)
{
	struct time_namespace_test_child *child = data;
	struct nsproxy *nsproxy;

	child->ret = ksys_unshare(CLONE_NEWTIME);
	nsproxy = current->nsproxy;
	if (!child->ret && nsproxy && nsproxy->time_ns_for_children) {
		child->task = current;
		child->ns = nsproxy->time_ns_for_children;
	} else if (!child->ret) {
		child->ret = -EINVAL;
	}

	complete(&child->ready);
	wait_for_completion(&child->release);
	do_exit(0);
}

static struct time_namespace_test_child *
time_namespace_test_start_child(struct kunit *test)
{
	struct time_namespace_test_child *child;
	int ret;

	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, child);
	init_completion(&child->ready);
	init_completion(&child->release);
	ret = kunit_add_action_or_reset(test, time_namespace_test_child_action,
					child);
	KUNIT_ASSERT_EQ(test, 0, ret);

	kernel_sigaction(SIGCHLD, SIG_DFL);
	child->pid = user_mode_thread(time_namespace_test_child_exec, child,
				      SIGCHLD);
	KUNIT_ASSERT_GT(test, child->pid, 0);
	child->started = true;
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(
				&child->ready, TIME_NAMESPACE_TEST_TIMEOUT),
			0);
	KUNIT_ASSERT_EQ(test, 0, child->ret);
	KUNIT_ASSERT_NOT_NULL(test, child->task);
	KUNIT_ASSERT_NOT_NULL(test, child->ns);
	KUNIT_ASSERT_PTR_NE(test, &init_time_ns, child->ns);
	return child;
}

static void
time_namespace_test_stop_child(struct kunit *test,
			       struct time_namespace_test_child *child)
{
	int status = 0;

	if (!child->started)
		return;
	complete(&child->release);
	child->started = false;
	KUNIT_EXPECT_EQ(test, child->pid, kernel_wait(child->pid, &status));
	KUNIT_EXPECT_EQ(test, 0, status);
}

static struct file *time_namespace_test_file(struct kunit *test)
{
	struct file *file;
	int ret;

	file = anon_inode_getfile("[time-namespace-state]",
				  &time_namespace_test_fops, NULL, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	ret = kunit_add_action_or_reset(test, time_namespace_test_file_action,
					file);
	KUNIT_ASSERT_EQ(test, 0, ret);
	return file;
}

static void time_namespace_test_require_capabilities(struct kunit *test)
{
	if (!capable(CAP_SYS_ADMIN))
		kunit_skip(test, "time namespace creation needs CAP_SYS_ADMIN");
	if (!capable(CAP_SYS_TIME))
		kunit_skip(test,
			   "time namespace offset updates need CAP_SYS_TIME");
}

static long time_namespace_test_ucount(void)
{
	struct ucounts *ucounts = current_cred()->ucounts;

	return atomic_long_read(&ucounts->ucount[UCOUNT_TIME_NAMESPACES]);
}

static void time_namespace_test_show(struct kunit *test,
				     struct task_struct *task)
{
	const size_t size = 256;
	char *buf;
	struct seq_file seq = {};

	buf = kunit_kzalloc(test, size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, buf);
	seq.buf = buf;
	seq.size = size;
	proc_timens_show_offsets(task, &seq);
	KUNIT_EXPECT_GT(test, seq.count, 0);
	KUNIT_EXPECT_LT(test, seq.count, size);
	if (seq.count < size)
		buf[seq.count] = '\0';
	KUNIT_EXPECT_NOT_NULL(test, strstr(buf, "monotonic"));
	KUNIT_EXPECT_NOT_NULL(test, strstr(buf, "boottime"));
}

static struct timespec64 time_namespace_test_timespec(time64_t seconds,
						      long nanoseconds)
{
	return (struct timespec64){
		.tv_sec = seconds,
		.tv_nsec = nanoseconds,
	};
}

static void time_namespace_state_test_translation_bounds(struct kunit *test)
{
	const ktime_t monotonic_offset = ktime_set(10, 500 * NSEC_PER_USEC);
	const ktime_t boottime_offset = ktime_set(20, 750 * NSEC_PER_USEC);
	struct timespec64 monotonic = time_namespace_test_timespec(10, 500000);
	struct timespec64 boottime = time_namespace_test_timespec(20, 750000);
	struct timens_offsets offsets = {
		.monotonic = monotonic,
		.boottime = boottime,
	};
	const ktime_t arbitrary = ktime_set(100, 123456789);

	KUNIT_EXPECT_EQ(test, 0,
			do_timens_ktime_to_host(CLOCK_MONOTONIC,
						monotonic_offset, &offsets));
	KUNIT_EXPECT_EQ(test, 123,
			do_timens_ktime_to_host(CLOCK_MONOTONIC,
						monotonic_offset + 123,
						&offsets));
	KUNIT_EXPECT_EQ(test, 0,
			do_timens_ktime_to_host(CLOCK_MONOTONIC,
						monotonic_offset - 1,
						&offsets));
	KUNIT_EXPECT_EQ(test, 777,
			do_timens_ktime_to_host(CLOCK_BOOTTIME,
						boottime_offset + 777,
						&offsets));
	KUNIT_EXPECT_EQ(test, 888,
			do_timens_ktime_to_host(CLOCK_BOOTTIME_ALARM,
						boottime_offset + 888,
						&offsets));
	KUNIT_EXPECT_EQ(test, arbitrary,
			do_timens_ktime_to_host(CLOCK_REALTIME, arbitrary,
						&offsets));

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;

		fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, fixture);
		ctx = &fixture->context;

		local_irq_save(fixture->flags);
		fixture->irq_saved = true;
		time_namespace_state_test_attach(ctx);
		time_namespace_state_test_add_owner(current);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, 55,
				do_timens_ktime_to_host(CLOCK_MONOTONIC,
							monotonic_offset + 55,
							&offsets));
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_DO_TIMENS,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);
		time_namespace_state_test_clear_owner(current);
		time_namespace_state_test_detach(ctx);
		rust_time_namespace_state_test_reset();
		local_irq_restore(fixture->flags);
		fixture->irq_saved = false;
	}
#endif
}

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
static void time_namespace_test_fake_finish(void *data)
{
	struct time_namespace_state_test_fixture *fixture = data;
	struct time_namespace_state_test_context *ctx = &fixture->context;

	if (!fixture->irq_saved)
		return;
	time_namespace_state_test_clear_owner(current);
	time_namespace_state_test_detach(ctx);
	rust_time_namespace_state_test_reset();
	local_irq_restore(fixture->flags);
	fixture->irq_saved = false;
}

static struct time_namespace_state_test_fixture *
time_namespace_test_fake_prepare(struct kunit *test)
{
	struct time_namespace_state_test_fixture *fixture;
	struct time_namespace_state_test_context *ctx;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	ctx = &fixture->context;
	ret = kunit_add_action_or_reset(test, time_namespace_test_fake_finish,
					fixture);
	KUNIT_ASSERT_EQ(test, 0, ret);

	ctx->user_token = (unsigned long)&fixture->user_ns;
	ctx->ucounts_token = (unsigned long)&fixture->nsset;
	ctx->current_ns_token = (unsigned long)&fixture->current_ns;
	ctx->child_ns_token = (unsigned long)&fixture->child_ns;
	ctx->allocated_ns_token = (unsigned long)&fixture->allocated_ns;
	ctx->nsproxy_token = (unsigned long)&fixture->nsproxy;
	ctx->nsset_token = (unsigned long)&fixture->nsset;
	ctx->nsset_user_token = (unsigned long)&init_user_ns;
	ctx->view.user_ns = &init_user_ns;
	ctx->view.monotonic = time_namespace_test_timespec(42, 111);
	ctx->view.boottime = time_namespace_test_timespec(84, 222);
	ctx->monotonic_now = time_namespace_test_timespec(1000, 333);
	ctx->boottime_now = time_namespace_test_timespec(2000, 444);
	ctx->single_threaded = true;
	ctx->namespace_admin = true;
	ctx->cred_admin = true;
	ctx->file_capability = true;

	local_irq_save(fixture->flags);
	fixture->irq_saved = true;
	time_namespace_state_test_attach(ctx);
	time_namespace_state_test_add_owner(current);
	rust_time_namespace_state_test_reset();
	return fixture;
}

static void time_namespace_test_check_ops(
	struct kunit *test, struct time_namespace_state_test_context *ctx,
	const unsigned int *expected, unsigned int expected_count)
{
	unsigned int index;

	KUNIT_EXPECT_EQ(test, expected_count, ctx->op_count);
	for (index = 0; index < expected_count && index < ctx->op_count;
	     index++) {
		KUNIT_EXPECT_EQ(test, expected[index], ctx->op_steps[index]);
	}
}
#endif

static void time_namespace_state_test_clone_rollback(struct kunit *test)
{
	struct timens_offsets source_offsets = {
		.monotonic = time_namespace_test_timespec(123, 456),
		.boottime = time_namespace_test_timespec(789, 101112),
	};
	struct time_namespace *source;
	struct time_namespace *same;
	struct time_namespace *clone;
	long ucount_before;

	time_namespace_test_require_capabilities(test);
	ucount_before = time_namespace_test_ucount();
	source = copy_time_ns(CLONE_NEWTIME, &init_user_ns, &init_time_ns);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	KUNIT_EXPECT_PTR_EQ(test, &init_user_ns, source->user_ns);
	KUNIT_ASSERT_NOT_NULL(test, source->ucounts);
	KUNIT_EXPECT_EQ(test, 1U, ns_ref_read(source));
	KUNIT_EXPECT_FALSE(test, source->frozen_offsets);
	KUNIT_EXPECT_EQ(test, ucount_before + 1, time_namespace_test_ucount());

	same = copy_time_ns(0, &init_user_ns, source);
	KUNIT_EXPECT_PTR_EQ(test, source, same);
	KUNIT_EXPECT_EQ(test, 2U, ns_ref_read(source));
	put_time_ns(same);
	KUNIT_EXPECT_EQ(test, 1U, ns_ref_read(source));

	source->offsets = source_offsets;
	source->frozen_offsets = true;
	clone = copy_time_ns(CLONE_NEWTIME, &init_user_ns, source);
	KUNIT_ASSERT_FALSE(test, IS_ERR(clone));
	KUNIT_EXPECT_PTR_NE(test, source, clone);
	KUNIT_EXPECT_PTR_EQ(test, &init_user_ns, clone->user_ns);
	KUNIT_EXPECT_EQ(test, source_offsets.monotonic.tv_sec,
			clone->offsets.monotonic.tv_sec);
	KUNIT_EXPECT_EQ(test, source_offsets.monotonic.tv_nsec,
			clone->offsets.monotonic.tv_nsec);
	KUNIT_EXPECT_EQ(test, source_offsets.boottime.tv_sec,
			clone->offsets.boottime.tv_sec);
	KUNIT_EXPECT_EQ(test, source_offsets.boottime.tv_nsec,
			clone->offsets.boottime.tv_nsec);
	KUNIT_EXPECT_FALSE(test, clone->frozen_offsets);
	KUNIT_EXPECT_EQ(test, ucount_before + 2, time_namespace_test_ucount());

	put_time_ns(clone);
	put_time_ns(source);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, ucount_before, time_namespace_test_ucount());

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;
		static const unsigned int vdso_unwind[] = {
			TIME_NAMESPACE_STATE_TEST_OP_GET_UCOUNTS,
			TIME_NAMESPACE_STATE_TEST_OP_ALLOC,
			TIME_NAMESPACE_STATE_TEST_OP_FREE,
			TIME_NAMESPACE_STATE_TEST_OP_PUT_UCOUNTS,
		};
		static const unsigned int common_unwind[] = {
			TIME_NAMESPACE_STATE_TEST_OP_GET_UCOUNTS,
			TIME_NAMESPACE_STATE_TEST_OP_ALLOC,
			TIME_NAMESPACE_STATE_TEST_OP_VDSO_ALLOC,
			TIME_NAMESPACE_STATE_TEST_OP_VDSO_FREE,
			TIME_NAMESPACE_STATE_TEST_OP_FREE,
			TIME_NAMESPACE_STATE_TEST_OP_PUT_UCOUNTS,
		};
		static const unsigned int copy_commit[] = {
			TIME_NAMESPACE_STATE_TEST_OP_GET_UCOUNTS,
			TIME_NAMESPACE_STATE_TEST_OP_ALLOC,
			TIME_NAMESPACE_STATE_TEST_OP_VDSO_ALLOC,
			TIME_NAMESPACE_STATE_TEST_OP_COMMON_INIT,
			TIME_NAMESPACE_STATE_TEST_OP_GET_USER,
			TIME_NAMESPACE_STATE_TEST_OP_SET_UCOUNTS,
			TIME_NAMESPACE_STATE_TEST_OP_SET_USER,
			TIME_NAMESPACE_STATE_TEST_OP_SET_MONOTONIC,
			TIME_NAMESPACE_STATE_TEST_OP_SET_BOOTTIME,
			TIME_NAMESPACE_STATE_TEST_OP_SET_FROZEN,
			TIME_NAMESPACE_STATE_TEST_OP_TREE_ADD,
		};
		struct time_namespace *result;
		unsigned int failure;

		fixture = time_namespace_test_fake_prepare(test);
		ctx = &fixture->context;

		for (failure = TIME_NAMESPACE_STATE_TEST_FAILURE_UCOUNT;
		     failure <= TIME_NAMESPACE_STATE_TEST_FAILURE_COMMON;
		     failure++) {
			int err =
				failure == TIME_NAMESPACE_STATE_TEST_FAILURE_UCOUNT ?
					-ENOSPC :
					-ENOMEM;

			time_namespace_state_test_clear_counts(ctx);
			ctx->view.user_ns = &init_user_ns;
			ctx->view.ucounts = NULL;
			rust_time_namespace_state_test_reset();
			rust_time_namespace_state_test_fail_next(failure);
			result = copy_time_ns(
				CLONE_NEWTIME, &init_user_ns,
				(struct time_namespace *)ctx->current_ns_token);
			KUNIT_EXPECT_TRUE(test, IS_ERR(result));
			KUNIT_EXPECT_EQ_MSG(test, err, PTR_ERR(result),
					    "failure %u", failure);
			KUNIT_EXPECT_EQ(
				test, 1,
				rust_time_namespace_state_test_failure_count());
			KUNIT_EXPECT_GT(
				test,
				rust_time_namespace_state_test_count(
					TIME_NAMESPACE_STATE_TEST_ENTRY_COPY,
					TIME_NAMESPACE_STATE_TEST_STAGE_ROLLBACK),
				0);

			switch (failure) {
			case TIME_NAMESPACE_STATE_TEST_FAILURE_UCOUNT:
				KUNIT_EXPECT_EQ(test, 0, ctx->ucount_inc_calls);
				KUNIT_EXPECT_EQ(test, 0, ctx->ucount_dec_calls);
				break;
			case TIME_NAMESPACE_STATE_TEST_FAILURE_ALLOC:
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_inc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_dec_calls);
				KUNIT_EXPECT_EQ(test, 0, ctx->alloc_calls);
				break;
			case TIME_NAMESPACE_STATE_TEST_FAILURE_VDSO:
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_inc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_dec_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->alloc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->free_calls);
				KUNIT_EXPECT_EQ(test, 0, ctx->vdso_alloc_calls);
				time_namespace_test_check_ops(
					test, ctx, vdso_unwind,
					ARRAY_SIZE(vdso_unwind));
				break;
			case TIME_NAMESPACE_STATE_TEST_FAILURE_COMMON:
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_inc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->ucount_dec_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->alloc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->vdso_alloc_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->vdso_free_calls);
				KUNIT_EXPECT_EQ(test, 1, ctx->free_calls);
				time_namespace_test_check_ops(
					test, ctx, common_unwind,
					ARRAY_SIZE(common_unwind));
				break;
			default:
				KUNIT_FAIL(test, "bad failure class");
			}
		}

		time_namespace_state_test_clear_counts(ctx);
		ctx->view.user_ns = &init_user_ns;
		ctx->view.ucounts = NULL;
		ctx->view.monotonic = time_namespace_test_timespec(321, 654);
		ctx->view.boottime = time_namespace_test_timespec(987, 123);
		rust_time_namespace_state_test_reset();
		result = copy_time_ns(
			CLONE_NEWTIME, &init_user_ns,
			(struct time_namespace *)ctx->current_ns_token);
		KUNIT_EXPECT_FALSE(test, IS_ERR(result));
		KUNIT_EXPECT_PTR_EQ(
			test, (struct time_namespace *)ctx->allocated_ns_token,
			result);
		KUNIT_EXPECT_PTR_EQ(test, &fixture->user_ns, ctx->view.user_ns);
		KUNIT_EXPECT_PTR_EQ(test, (struct ucounts *)ctx->ucounts_token,
				    ctx->view.ucounts);
		KUNIT_EXPECT_EQ(test, 321, ctx->view.monotonic.tv_sec);
		KUNIT_EXPECT_EQ(test, 123, ctx->view.boottime.tv_nsec);
		KUNIT_EXPECT_FALSE(test, ctx->view.frozen_offsets);
		time_namespace_test_check_ops(test, ctx, copy_commit,
					      ARRAY_SIZE(copy_commit));
		KUNIT_EXPECT_EQ(test, 0,
				rust_time_namespace_state_test_failure_count());
		KUNIT_EXPECT_EQ(test, 1, ctx->tree_add_calls);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_COPY,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);
		time_namespace_test_fake_finish(fixture);
	}
#endif
}

static void time_namespace_state_test_release_order(struct kunit *test)
{
	struct time_namespace *ns;
	long ucount_before;

	time_namespace_test_require_capabilities(test);
	ucount_before = time_namespace_test_ucount();
	ns = copy_time_ns(CLONE_NEWTIME, &init_user_ns, &init_time_ns);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ns));
	KUNIT_EXPECT_EQ(test, ucount_before + 1, time_namespace_test_ucount());

	ns_ref_inc(ns);
	put_time_ns(ns);
	KUNIT_EXPECT_EQ(test, ucount_before + 1, time_namespace_test_ucount());
	put_time_ns(ns);
	KUNIT_EXPECT_EQ(test, ucount_before, time_namespace_test_ucount());
	rcu_barrier();

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;
		static const unsigned int release[] = {
			TIME_NAMESPACE_STATE_TEST_RELEASE_TREE,
			TIME_NAMESPACE_STATE_TEST_RELEASE_UCOUNT,
			TIME_NAMESPACE_STATE_TEST_RELEASE_USER,
			TIME_NAMESPACE_STATE_TEST_RELEASE_COMMON,
			TIME_NAMESPACE_STATE_TEST_RELEASE_VDSO,
			TIME_NAMESPACE_STATE_TEST_RELEASE_RCU,
		};
		unsigned int index;

		fixture = time_namespace_test_fake_prepare(test);
		ctx = &fixture->context;
		ctx->view.ucounts = (struct ucounts *)ctx->ucounts_token;
		ctx->ref_put_result = 0;
		time_namespace_state_test_clear_counts(ctx);
		ctx->returned_common_token = ctx->current_ns_token;
		rust_time_namespace_state_test_reset();
		timens_put(&ctx->common);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_put_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->tree_remove_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->release_count);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_PUT,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		ctx->ref_put_result = 1;
		time_namespace_state_test_clear_counts(ctx);
		ctx->returned_common_token = ctx->current_ns_token;
		rust_time_namespace_state_test_reset();
		timens_put(&ctx->common);
		KUNIT_EXPECT_EQ(test, 1, ctx->tree_remove_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->ucount_dec_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->user_put_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->common_free_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->vdso_free_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->free_rcu_calls);
		KUNIT_EXPECT_EQ(test, ARRAY_SIZE(release), ctx->release_count);
		for (index = 0; index < ARRAY_SIZE(release); index++)
			KUNIT_EXPECT_EQ(test, release[index],
					ctx->release_steps[index]);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		free_time_ns((struct time_namespace *)ctx->current_ns_token);
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_put_calls);
		KUNIT_EXPECT_EQ(test, ARRAY_SIZE(release), ctx->release_count);
		for (index = 0; index < ARRAY_SIZE(release); index++)
			KUNIT_EXPECT_EQ(test, release[index],
					ctx->release_steps[index]);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_FREE,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);
		time_namespace_test_fake_finish(fixture);
	}
#endif
}

static int time_namespace_test_install_exec(void *data)
{
	struct time_namespace_test_install_job *job = data;
	struct nsset set = {};
	struct nsproxy *proxy = NULL;
	struct mm_struct *mm;
	int ret;

	mm = mm_alloc();
	if (!mm) {
		job->ret = -ENOMEM;
		goto out;
	}
	kthread_use_mm(mm);
	ret = unshare_nsproxy_namespaces(CLONE_NEWTIME, &proxy, NULL, NULL);
	if (ret) {
		job->ret = ret;
	} else {
		set.nsproxy = proxy;
		set.cred = current_cred();
		job->ret = timens_operations.install(&set, &job->target->ns);
		job->valid = job->ret == 0 && proxy->time_ns == job->target &&
			     proxy->time_ns_for_children == job->target;
	}
	if (proxy)
		put_nsproxy(proxy);
	kthread_unuse_mm(mm);
	mmput(mm);
out:
	complete(&job->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void time_namespace_test_install_cleanup(void *data)
{
	struct time_namespace_test_install_job *job = data;

	if (!job->task || job->task_stopped)
		return;
	kthread_stop_put(job->task);
	job->task = NULL;
	job->task_stopped = true;
}

static void time_namespace_test_check_install(struct kunit *test,
					      struct time_namespace *target)
{
	struct time_namespace_test_install_job *job;
	struct task_struct *task;
	int ret;

	job = kunit_kzalloc(test, sizeof(*job), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, job);
	job->target = target;
	init_completion(&job->done);
	ret = kunit_add_action_or_reset(
		test, time_namespace_test_install_cleanup, job);
	KUNIT_ASSERT_EQ(test, 0, ret);
	task = kthread_run(time_namespace_test_install_exec, job,
			   "time-namespace-install");
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	get_task_struct(task);
	job->task = task;
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(
				&job->done, TIME_NAMESPACE_TEST_TIMEOUT),
			0);
	KUNIT_EXPECT_EQ(test, 0, job->ret);
	KUNIT_EXPECT_TRUE(test, job->valid);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	job->task = NULL;
	job->task_stopped = true;
}

static void
time_namespace_state_test_install_and_proc_access(struct kunit *test)
{
	struct time_namespace *target;
	struct ns_common *common;

	time_namespace_test_require_capabilities(test);
	KUNIT_ASSERT_NOT_NULL(test, current->nsproxy);

	common = timens_operations.get(current);
	KUNIT_ASSERT_NOT_NULL(test, common);
	KUNIT_EXPECT_PTR_EQ(test, &current->nsproxy->time_ns->ns, common);
	timens_operations.put(common);

	common = timens_for_children_operations.get(current);
	KUNIT_ASSERT_NOT_NULL(test, common);
	KUNIT_EXPECT_PTR_EQ(test, &current->nsproxy->time_ns_for_children->ns,
			    common);
	timens_for_children_operations.put(common);
	KUNIT_EXPECT_PTR_EQ(test, &init_user_ns,
			    timens_operations.owner(&init_time_ns.ns));
	time_namespace_test_show(test, current);

	target = copy_time_ns(CLONE_NEWTIME, &init_user_ns, &init_time_ns);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	time_namespace_test_check_install(test, target);
	KUNIT_EXPECT_EQ(test, 1, ns_ref_read(target));
	put_time_ns(target);
	rcu_barrier();

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;
		struct ns_common *result;
		static const unsigned int get_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK,
		};
		static const unsigned int show_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK,
			TIME_NAMESPACE_STATE_TEST_OP_SEQ,
			TIME_NAMESPACE_STATE_TEST_OP_SEQ,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
		};
		static const unsigned int install_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
			TIME_NAMESPACE_STATE_TEST_OP_SET_CURRENT,
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
			TIME_NAMESPACE_STATE_TEST_OP_SET_CHILDREN,
		};

		fixture = time_namespace_test_fake_prepare(test);
		ctx = &fixture->context;
		ctx->ref_put_result = 0;

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		result = timens_get(NULL);
		KUNIT_ASSERT_NOT_NULL(test, result);
		KUNIT_EXPECT_PTR_EQ(test, &ctx->common, result);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->task_lock_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->task_unlock_calls);
		time_namespace_test_check_ops(test, ctx, get_ops,
					      ARRAY_SIZE(get_ops));
		timens_put(result);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_put_calls);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_GET,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		result = timens_for_children_get(NULL);
		KUNIT_ASSERT_NOT_NULL(test, result);
		KUNIT_EXPECT_PTR_EQ(test, &ctx->common, result);
		time_namespace_test_check_ops(test, ctx, get_ops,
					      ARRAY_SIZE(get_ops));
		timens_put(result);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_GET_CHILDREN,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		ctx->nsproxy_token = 0;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_NULL(test, timens_get(NULL));
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->task_lock_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->task_unlock_calls);
		ctx->nsproxy_token = (unsigned long)&fixture->nsproxy;

		time_namespace_state_test_clear_counts(ctx);
		ctx->returned_common_token = 0;
		ctx->ref_put_result = 0;
		rust_time_namespace_state_test_reset();
		proc_timens_show_offsets(NULL, NULL);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_put_calls);
		KUNIT_EXPECT_EQ(test, 2, ctx->seq_calls);
		KUNIT_EXPECT_EQ(test, CLOCK_MONOTONIC, ctx->seq_clocks[0]);
		KUNIT_EXPECT_EQ(test, CLOCK_BOOTTIME, ctx->seq_clocks[1]);
		KUNIT_EXPECT_EQ(test, 42, ctx->seq_values[0].tv_sec);
		KUNIT_EXPECT_EQ(test, 84, ctx->seq_values[1].tv_sec);
		time_namespace_test_check_ops(test, ctx, show_ops,
					      ARRAY_SIZE(show_ops));
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_PROC_SHOW,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		ctx->view.user_ns = &fixture->user_ns;
		ctx->nsset_user_token = (unsigned long)&init_user_ns;
		ctx->returned_common_token =
			(unsigned long)&fixture->allocated_ns;
		ctx->single_threaded = false;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EUSERS,
				timens_install(NULL, &ctx->common));
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->nsproxy_set_current_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->nsproxy_set_children_calls);

		ctx->single_threaded = true;
		ctx->namespace_admin = false;
		ctx->cred_admin = true;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EPERM,
				timens_install(NULL, &ctx->common));
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 2, ctx->capability_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->nsproxy_set_current_calls);

		ctx->namespace_admin = true;
		ctx->cred_admin = false;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EPERM,
				timens_install(NULL, &ctx->common));
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 2, ctx->capability_calls);

		ctx->namespace_admin = true;
		ctx->cred_admin = true;
		time_namespace_state_test_clear_counts(ctx);
		ctx->returned_common_token =
			(unsigned long)&fixture->allocated_ns;
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, 0, timens_install(NULL, &ctx->common));
		KUNIT_EXPECT_EQ(test, 2, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 2, ctx->ref_put_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->nsproxy_set_current_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->nsproxy_set_children_calls);
		KUNIT_EXPECT_EQ(test, (unsigned long)&fixture->allocated_ns,
				ctx->current_ns_token);
		KUNIT_EXPECT_EQ(test, (unsigned long)&fixture->allocated_ns,
				ctx->child_ns_token);
		time_namespace_test_check_ops(test, ctx, install_ops,
					      ARRAY_SIZE(install_ops));
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_INSTALL,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		KUNIT_EXPECT_PTR_EQ(test, &fixture->user_ns,
				    timens_owner(&ctx->common));
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_OWNER,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		time_namespace_test_fake_finish(fixture);
	}
#endif
}

static void time_namespace_state_test_offset_validation(struct kunit *test)
{
	struct time_namespace_test_child *child;
	struct file *file;
	struct proc_timens_offset update[2] = {
		{
			.clockid = CLOCK_MONOTONIC,
			.val = time_namespace_test_timespec(123, 456),
		},
		{
			.clockid = CLOCK_BOOTTIME,
			.val = time_namespace_test_timespec(234, 789),
		},
	};
	struct proc_timens_offset invalid_clock = {
		.clockid = CLOCK_REALTIME,
	};
	struct proc_timens_offset invalid_range = {
		.clockid = CLOCK_MONOTONIC,
		.val = {
			.tv_sec = KTIME_SEC_MAX + 1,
		},
	};
	struct proc_timens_offset result_range = {
		.clockid = CLOCK_BOOTTIME,
		.val = {
			.tv_sec = KTIME_SEC_MAX,
		},
	};
	struct proc_timens_offset invalid_nsec = {
		.clockid = CLOCK_MONOTONIC,
		.val = time_namespace_test_timespec(1, -1),
	};
	struct proc_timens_offset huge_nsec = {
		.clockid = CLOCK_MONOTONIC,
		.val = time_namespace_test_timespec(1, NSEC_PER_SEC),
	};
	struct proc_timens_offset mixed[2] = {
		update[0],
		invalid_clock,
	};
	struct timespec64 original_monotonic;
	struct timespec64 original_boottime;
	long ucount_before;

	time_namespace_test_require_capabilities(test);
	ucount_before = time_namespace_test_ucount();
	file = time_namespace_test_file(test);
	child = time_namespace_test_start_child(test);
	KUNIT_EXPECT_FALSE(test, child->ns->frozen_offsets);
	original_monotonic = child->ns->offsets.monotonic;
	original_boottime = child->ns->offsets.boottime;

	KUNIT_EXPECT_EQ(test, -EINVAL,
			proc_timens_set_offset(file, child->task,
					       &invalid_clock, 1));
	KUNIT_EXPECT_EQ(test, -ERANGE,
			proc_timens_set_offset(file, child->task,
					       &invalid_range, 1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			proc_timens_set_offset(file, child->task, &invalid_nsec,
					       1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			proc_timens_set_offset(file, child->task, &huge_nsec,
					       1));
	KUNIT_EXPECT_EQ(test, -ERANGE,
			proc_timens_set_offset(file, child->task, &result_range,
					       1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			proc_timens_set_offset(file, child->task, mixed,
					       ARRAY_SIZE(mixed)));
	KUNIT_EXPECT_EQ(test, original_monotonic.tv_sec,
			child->ns->offsets.monotonic.tv_sec);
	KUNIT_EXPECT_EQ(test, original_monotonic.tv_nsec,
			child->ns->offsets.monotonic.tv_nsec);
	KUNIT_EXPECT_EQ(test, original_boottime.tv_sec,
			child->ns->offsets.boottime.tv_sec);
	KUNIT_EXPECT_EQ(test, original_boottime.tv_nsec,
			child->ns->offsets.boottime.tv_nsec);

	KUNIT_EXPECT_EQ(test, 0,
			proc_timens_set_offset(file, child->task, update,
					       ARRAY_SIZE(update)));
	KUNIT_EXPECT_EQ(test, update[0].val.tv_sec,
			child->ns->offsets.monotonic.tv_sec);
	KUNIT_EXPECT_EQ(test, update[0].val.tv_nsec,
			child->ns->offsets.monotonic.tv_nsec);
	KUNIT_EXPECT_EQ(test, update[1].val.tv_sec,
			child->ns->offsets.boottime.tv_sec);
	KUNIT_EXPECT_EQ(test, update[1].val.tv_nsec,
			child->ns->offsets.boottime.tv_nsec);
	time_namespace_test_show(test, child->task);

	child->ns->frozen_offsets = true;
	KUNIT_EXPECT_EQ(test, -EACCES,
			proc_timens_set_offset(file, child->task, update,
					       ARRAY_SIZE(update)));
	KUNIT_EXPECT_EQ(test, update[0].val.tv_sec,
			child->ns->offsets.monotonic.tv_sec);
	KUNIT_EXPECT_EQ(test, update[1].val.tv_sec,
			child->ns->offsets.boottime.tv_sec);

	time_namespace_test_stop_child(test, child);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, ucount_before, time_namespace_test_ucount());

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;
		struct proc_timens_offset recovery = {
			.clockid = CLOCK_MONOTONIC,
			.val = time_namespace_test_timespec(9, 7),
		};
		static const unsigned int rejected_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
		};
		static const unsigned int valid_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK,
			TIME_NAMESPACE_STATE_TEST_OP_MONOTONIC_READ,
			TIME_NAMESPACE_STATE_TEST_OP_BOOTTIME_READ,
			TIME_NAMESPACE_STATE_TEST_OP_MUTEX_LOCK,
			TIME_NAMESPACE_STATE_TEST_OP_SET_MONOTONIC,
			TIME_NAMESPACE_STATE_TEST_OP_SET_BOOTTIME,
			TIME_NAMESPACE_STATE_TEST_OP_MUTEX_UNLOCK,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
		};
		struct timespec64 unchanged;

		fixture = time_namespace_test_fake_prepare(test);
		ctx = &fixture->context;
		ctx->view.ucounts = (struct ucounts *)ctx->ucounts_token;
		ctx->view.frozen_offsets = false;
		ctx->monotonic_now = time_namespace_test_timespec(100, 0);
		ctx->boottime_now = time_namespace_test_timespec(200, 0);
		unchanged = ctx->view.monotonic;

		ctx->file_capability = false;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EPERM,
				proc_timens_set_offset(NULL, NULL, update,
						       ARRAY_SIZE(update)));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->nsproxy_set_current_calls);
		time_namespace_test_check_ops(test, ctx, rejected_ops,
					      ARRAY_SIZE(rejected_ops));

		ctx->file_capability = true;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EINVAL,
				proc_timens_set_offset(NULL, NULL,
						       &invalid_clock, 1));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);
		KUNIT_EXPECT_EQ(test, unchanged.tv_sec,
				ctx->view.monotonic.tv_sec);

		ctx->boottime_now = time_namespace_test_timespec(200, 0);
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -ERANGE,
				proc_timens_set_offset(NULL, NULL,
						       &invalid_range, 1));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EINVAL,
				proc_timens_set_offset(NULL, NULL,
						       &invalid_nsec, 1));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EINVAL,
				proc_timens_set_offset(NULL, NULL, &huge_nsec,
						       1));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);

		ctx->boottime_now.tv_sec = KTIME_SEC_MAX / 2;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -ERANGE,
				proc_timens_set_offset(NULL, NULL,
						       &result_range, 1));
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EINVAL,
				proc_timens_set_offset(NULL, NULL, mixed,
						       ARRAY_SIZE(mixed)));
		KUNIT_EXPECT_EQ(test, 1, ctx->monotonic_now_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->boottime_now_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->mutex_lock_calls);
		KUNIT_EXPECT_EQ(test, unchanged.tv_sec,
				ctx->view.monotonic.tv_sec);

		ctx->boottime_now = time_namespace_test_timespec(200, 0);
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, 0,
				proc_timens_set_offset(NULL, NULL, update,
						       ARRAY_SIZE(update)));
		KUNIT_EXPECT_EQ(test, 1, ctx->monotonic_now_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->boottime_now_calls);
		KUNIT_EXPECT_EQ(test, update[0].val.tv_sec,
				ctx->view.monotonic.tv_sec);
		KUNIT_EXPECT_EQ(test, update[1].val.tv_nsec,
				ctx->view.boottime.tv_nsec);
		time_namespace_test_check_ops(test, ctx, valid_ops,
					      ARRAY_SIZE(valid_ops));

		ctx->view.frozen_offsets = true;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, -EACCES,
				proc_timens_set_offset(NULL, NULL, update,
						       ARRAY_SIZE(update)));
		KUNIT_EXPECT_EQ(test, 1, ctx->mutex_lock_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->nsproxy_set_current_calls);
		KUNIT_EXPECT_EQ(test, update[0].val.tv_sec,
				ctx->view.monotonic.tv_sec);

		ctx->view.frozen_offsets = false;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		KUNIT_EXPECT_EQ(test, 0,
				proc_timens_set_offset(NULL, NULL, &recovery,
						       1));
		KUNIT_EXPECT_EQ(test, recovery.val.tv_sec,
				ctx->view.monotonic.tv_sec);
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_PROC_SET,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);
		time_namespace_test_fake_finish(fixture);
	}
#endif
}

static void time_namespace_test_fork_cleanup(void *data)
{
	struct time_namespace_test_fork_job *job = data;

	if (job->task && !job->task_stopped) {
		kthread_stop_put(job->task);
		job->task = NULL;
		job->task_stopped = true;
	}
	if (job->target) {
		put_time_ns(job->target);
		job->target = NULL;
	}
}

static int time_namespace_test_fork_worker(void *data)
{
	struct time_namespace_test_fork_job *job = data;
	struct nsproxy *old;
	struct nsproxy *pending = NULL;
	struct nsproxy *current_nsproxy;
	struct mm_struct *mm;
	bool moved = false;
	bool old_transferred = false;
	bool old_acquired = false;
	bool mm_in_use = false;

	old = current->nsproxy;
	mm = mm_alloc();
	if (!old || !mm) {
		if (mm)
			mmput(mm);
		job->unshare_ret = -ENOMEM;
		goto out;
	}
	kthread_use_mm(mm);
	mm_in_use = true;
	get_nsproxy(old);
	old_acquired = true;

	job->source = old->time_ns;
	job->unshare_ret =
		unshare_nsproxy_namespaces(CLONE_NEWTIME, &pending, NULL, NULL);
	if (job->unshare_ret)
		goto out;

	switch_task_namespaces(current, pending);
	pending = NULL;
	moved = true;

	job->exec_ret = exec_task_namespaces();
	if (job->exec_ret)
		goto out;

	current_nsproxy = current->nsproxy;
	job->target = current_nsproxy->time_ns_for_children;
	get_time_ns(job->target);
	job->valid = current_nsproxy->time_ns == job->target &&
		     job->target != job->source;
	switch_task_namespaces(current, old);
	moved = false;
	old_transferred = true;

out:
	if (moved) {
		switch_task_namespaces(current, old);
		moved = false;
		old_transferred = true;
	}
	if (old_acquired && !old_transferred)
		put_nsproxy(old);
	if (pending)
		put_nsproxy(pending);
	if (mm_in_use)
		kthread_unuse_mm(mm);
	if (mm)
		mmput(mm);
	complete(&job->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void time_namespace_state_test_fork_commit_recovery(struct kunit *test)
{
	struct time_namespace_test_fork_job *job;
	struct task_struct *task;
	int ret;

	time_namespace_test_require_capabilities(test);
	job = kunit_kzalloc(test, sizeof(*job), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, job);
	init_completion(&job->done);
	ret = kunit_add_action_or_reset(test, time_namespace_test_fork_cleanup,
					job);
	KUNIT_ASSERT_EQ(test, 0, ret);

	task = kthread_create_on_cpu(time_namespace_test_fork_worker, job, 0,
				     "time-namespace-fork");
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	get_task_struct(task);
	job->task = task;
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	KUNIT_ASSERT_GT(test,
			wait_for_completion_timeout(
				&job->done, TIME_NAMESPACE_TEST_TIMEOUT),
			0);
	KUNIT_EXPECT_EQ(test, 0, job->unshare_ret);
	KUNIT_EXPECT_EQ(test, 0, job->exec_ret);
	KUNIT_EXPECT_TRUE(test, job->valid);
	KUNIT_ASSERT_NOT_NULL(test, job->target);
	KUNIT_EXPECT_PTR_NE(test, job->source, job->target);
#ifdef CONFIG_TIME_NS_VDSO
	KUNIT_EXPECT_TRUE(test, job->target->frozen_offsets);
#endif
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	job->task = NULL;
	job->task_stopped = true;
	put_time_ns(job->target);
	job->target = NULL;
	rcu_barrier();

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE
	{
		struct time_namespace_state_test_fixture *fixture;
		struct time_namespace_state_test_context *ctx;
		static const unsigned int fork_ops[] = {
			TIME_NAMESPACE_STATE_TEST_OP_REF_INC,
			TIME_NAMESPACE_STATE_TEST_OP_REF_PUT,
			TIME_NAMESPACE_STATE_TEST_OP_SET_CURRENT,
			TIME_NAMESPACE_STATE_TEST_OP_COMMIT,
		};

		fixture = time_namespace_test_fake_prepare(test);
		ctx = &fixture->context;
		ctx->ref_put_result = 0;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		timens_on_fork(NULL, NULL);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->ref_put_calls);
		KUNIT_EXPECT_EQ(test, 1, ctx->commit_calls);
		KUNIT_EXPECT_EQ(test, ctx->child_ns_token,
				ctx->current_ns_token);
		time_namespace_test_check_ops(test, ctx, fork_ops,
					      ARRAY_SIZE(fork_ops));
		KUNIT_EXPECT_GT(
			test,
			rust_time_namespace_state_test_count(
				TIME_NAMESPACE_STATE_TEST_ENTRY_FORK,
				TIME_NAMESPACE_STATE_TEST_STAGE_COMPLETE),
			0);

		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		timens_on_fork(NULL, NULL);
		KUNIT_EXPECT_EQ(test, 0, ctx->op_count);
		KUNIT_EXPECT_EQ(test, 0, ctx->ref_inc_calls);
		KUNIT_EXPECT_EQ(test, 0, ctx->commit_calls);

		ctx->current_ns_token = (unsigned long)&fixture->current_ns;
		ctx->child_ns_token = (unsigned long)&fixture->child_ns;
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		rust_time_namespace_state_test_fail_next(
			TIME_NAMESPACE_STATE_TEST_FAILURE_ALLOC);
		KUNIT_EXPECT_TRUE(
			test, IS_ERR(copy_time_ns(CLONE_NEWTIME, &init_user_ns,
						  (struct time_namespace *)ctx
							  ->current_ns_token)));
		KUNIT_EXPECT_EQ(test, 1,
				rust_time_namespace_state_test_failure_count());
		time_namespace_state_test_clear_counts(ctx);
		rust_time_namespace_state_test_reset();
		timens_on_fork(NULL, NULL);
		KUNIT_EXPECT_EQ(test, 1, ctx->commit_calls);
		KUNIT_EXPECT_EQ(test, ctx->child_ns_token,
				ctx->current_ns_token);
		time_namespace_test_fake_finish(fixture);
	}
#endif
}

static int time_namespace_test_concurrent_worker(void *data)
{
	struct time_namespace_test_concurrent *worker = data;
	unsigned int index;

	complete(&worker->started);
	wait_for_completion(worker->start_gate);
	for (index = 0; index < TIME_NAMESPACE_TEST_ROUNDS; index++) {
		struct proc_timens_offset offsets[2] = {};
		struct time_namespace *ns;
		struct ns_common *common;
		int ret;

		atomic_set(&worker->stage, TIME_NAMESPACE_TEST_STAGE_DO_TIMENS);
		ret = do_timens_ktime_to_host(
			CLOCK_MONOTONIC, ktime_set(500, 123456),
			&(struct timens_offsets){
				.monotonic =
					time_namespace_test_timespec(500, 0),
			});
		atomic_set(&worker->result, ret);
		if (ret != 123456)
			break;

		atomic_set(&worker->stage,
			   TIME_NAMESPACE_TEST_STAGE_CURRENT_GET);
		common = timens_operations.get(current);
		atomic_set(&worker->result, common ? 0 : -ENOENT);
		if (!common)
			break;
		atomic_set(&worker->stage,
			   TIME_NAMESPACE_TEST_STAGE_CURRENT_PUT);
		timens_operations.put(common);
		atomic_set(&worker->stage,
			   TIME_NAMESPACE_TEST_STAGE_CHILDREN_GET);
		common = timens_for_children_operations.get(current);
		atomic_set(&worker->result, common ? 0 : -ENOENT);
		if (!common)
			break;
		atomic_set(&worker->stage,
			   TIME_NAMESPACE_TEST_STAGE_CHILDREN_PUT);
		timens_for_children_operations.put(common);

		atomic_set(&worker->stage, TIME_NAMESPACE_TEST_STAGE_COPY);
		ns = copy_time_ns(CLONE_NEWTIME, &init_user_ns, &init_time_ns);
		atomic_set(&worker->result, IS_ERR(ns) ? PTR_ERR(ns) : 0);
		if (IS_ERR(ns))
			break;
		atomic_set(&worker->stage, TIME_NAMESPACE_TEST_STAGE_COPY_PUT);
		if (ns == &init_time_ns || ns->frozen_offsets ||
		    ns->offsets.monotonic.tv_sec ||
		    ns->offsets.boottime.tv_sec) {
			atomic_set(&worker->result, -EBADMSG);
			put_time_ns(ns);
			break;
		}
		put_time_ns(ns);

		offsets[0].clockid = CLOCK_MONOTONIC;
		offsets[0].val.tv_sec = 100000 + worker->index * 1000 + index;
		offsets[0].val.tv_nsec = worker->index;
		offsets[1] = (struct proc_timens_offset) {
			.clockid = CLOCK_BOOTTIME,
			.val = {
				.tv_sec = offsets[0].val.tv_sec + 1,
				.tv_nsec = offsets[0].val.tv_nsec + 16,
			},
		};
		atomic_set(&worker->stage,
			   TIME_NAMESPACE_TEST_STAGE_SET_OFFSET);
		ret = proc_timens_set_offset(worker->file, worker->child->task,
					     offsets, ARRAY_SIZE(offsets));
		atomic_set(&worker->result, ret);
		if (ret)
			break;
		atomic_inc(&worker->loops);
		cond_resched();
	}
	if (index == TIME_NAMESPACE_TEST_ROUNDS) {
		atomic_set(&worker->stage, TIME_NAMESPACE_TEST_STAGE_COMPLETE);
		atomic_set(&worker->result, 0);
	}
	if (index != TIME_NAMESPACE_TEST_ROUNDS)
		atomic_inc(&worker->errors);
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void time_namespace_test_concurrent_cleanup(void *data)
{
	struct time_namespace_test_workers *workers = data;
	unsigned int index;

	complete_all(&workers->start_gate);
	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++) {
		if (!workers->task_refs[index])
			continue;
		kthread_stop_put(workers->tasks[index]);
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}
}

static void
time_namespace_state_test_concurrent_four_workers(struct kunit *test)
{
	struct time_namespace_test_workers *workers;
	struct time_namespace_test_child *child;
	struct file *file;
	struct task_struct *task;
	static const char *const names[TIME_NAMESPACE_TEST_WORKERS] = {
		"time-namespace-0",
		"time-namespace-1",
		"time-namespace-2",
		"time-namespace-3",
	};
	unsigned int online = num_online_cpus();
	unsigned int cpu;
	unsigned int index;
	long ucount_before;

	if (online < 2)
		kunit_skip(test, "four-worker concurrency requires SMP");
	time_namespace_test_require_capabilities(test);
	ucount_before = time_namespace_test_ucount();
	file = time_namespace_test_file(test);
	child = time_namespace_test_start_child(test);

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->start_gate);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, time_namespace_test_concurrent_cleanup,
				workers));

	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++) {
		init_completion(&workers->jobs[index].started);
		init_completion(&workers->jobs[index].done);
		workers->jobs[index].child = child;
		workers->jobs[index].file = file;
		workers->jobs[index].start_gate = &workers->start_gate;
		workers->jobs[index].index = index;
		atomic_set(&workers->jobs[index].loops, 0);
		atomic_set(&workers->jobs[index].errors, 0);
		atomic_set(&workers->jobs[index].stage,
			   TIME_NAMESPACE_TEST_STAGE_NONE);
		atomic_set(&workers->jobs[index].result, 0);
		cpu = index % online;
		task = kthread_create_on_cpu(
			time_namespace_test_concurrent_worker,
			&workers->jobs[index], cpu, names[index]);
		KUNIT_ASSERT_FALSE(test, IS_ERR(task));
		get_task_struct(task);
		workers->tasks[index] = task;
		workers->task_refs[index] = true;
	}

	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1,
				wake_up_process(workers->tasks[index]));
	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++)
		KUNIT_ASSERT_GT(test,
				wait_for_completion_timeout(
					&workers->jobs[index].started,
					TIME_NAMESPACE_TEST_TIMEOUT),
				0);
	complete_all(&workers->start_gate);
	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers->jobs[index].done,
						 TIME_NAMESPACE_TEST_TIMEOUT)) {
			KUNIT_FAIL(
				test,
				"worker %u timed out at stage %d with result %d after %d completed loops and %d errors\n",
				index, atomic_read(&workers->jobs[index].stage),
				atomic_read(&workers->jobs[index].result),
				atomic_read(&workers->jobs[index].loops),
				atomic_read(&workers->jobs[index].errors));
			return;
		}
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&workers->jobs[index].errors));
		KUNIT_EXPECT_EQ(test, TIME_NAMESPACE_TEST_ROUNDS,
				atomic_read(&workers->jobs[index].loops));
		KUNIT_EXPECT_EQ(test, TIME_NAMESPACE_TEST_STAGE_COMPLETE,
				atomic_read(&workers->jobs[index].stage));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&workers->jobs[index].result));
	}
	for (index = 0; index < TIME_NAMESPACE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop_put(workers->tasks[index]));
		workers->tasks[index] = NULL;
		workers->task_refs[index] = false;
	}

	KUNIT_EXPECT_EQ(test, child->ns->offsets.monotonic.tv_sec + 1,
			child->ns->offsets.boottime.tv_sec);
	KUNIT_EXPECT_EQ(test, child->ns->offsets.monotonic.tv_nsec + 16,
			child->ns->offsets.boottime.tv_nsec);
	KUNIT_EXPECT_LT(test, child->ns->offsets.monotonic.tv_nsec,
			TIME_NAMESPACE_TEST_WORKERS);

	time_namespace_test_stop_child(test, child);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, ucount_before, time_namespace_test_ucount());
}

static struct kunit_case time_namespace_state_test_cases[] = {
	KUNIT_CASE(time_namespace_state_test_translation_bounds),
	KUNIT_CASE(time_namespace_state_test_clone_rollback),
	KUNIT_CASE(time_namespace_state_test_release_order),
	KUNIT_CASE(time_namespace_state_test_install_and_proc_access),
	KUNIT_CASE(time_namespace_state_test_offset_validation),
	KUNIT_CASE(time_namespace_state_test_fork_commit_recovery),
	KUNIT_CASE(time_namespace_state_test_concurrent_four_workers),
	{}
};

static struct kunit_suite time_namespace_state_test_suite = {
	.name = "time_namespace_state",
	.test_cases = time_namespace_state_test_cases,
};

kunit_test_suite(time_namespace_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native time namespace state");
MODULE_LICENSE("GPL");
