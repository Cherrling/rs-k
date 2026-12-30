// SPDX-License-Identifier: GPL-2.0
/*
 * Author: Andrei Vagin <avagin@openvz.org>
 * Author: Dmitry Safonov <dima@arista.com>
 */

#include <linux/time_namespace.h>
#include <linux/user_namespace.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/clocksource.h>
#include <linux/seq_file.h>
#include <linux/proc_ns.h>
#include <linux/export.h>
#include <linux/nstree.h>
#include <linux/time.h>
#include <linux/slab.h>
#include <linux/cred.h>
#include <linux/err.h>
#include <linux/mm.h>
#include <linux/cleanup.h>

#include "namespace_internal.h"
#include <linux/time-namespace-state-rust.h>

#ifndef CONFIG_RUST_TIME_NAMESPACE_STATE
ktime_t do_timens_ktime_to_host(clockid_t clockid, ktime_t tim,
				struct timens_offsets *ns_offsets)
{
	ktime_t offset;

	switch (clockid) {
	case CLOCK_MONOTONIC:
		offset = timespec64_to_ktime(ns_offsets->monotonic);
		break;
	case CLOCK_BOOTTIME:
	case CLOCK_BOOTTIME_ALARM:
		offset = timespec64_to_ktime(ns_offsets->boottime);
		break;
	default:
		return tim;
	}

	/*
	 * Check that @tim value is in [offset, KTIME_MAX + offset]
	 * and subtract offset.
	 */
	if (tim < offset) {
		/*
		 * User can specify @tim *absolute* value - if it's lesser than
		 * the time namespace's offset - it's already expired.
		 */
		tim = 0;
	} else {
		tim = ktime_sub(tim, offset);
		if (unlikely(tim < 0))
			tim = KTIME_MAX;
	}

	return tim;
}
#endif /* !CONFIG_RUST_TIME_NAMESPACE_STATE */
EXPORT_SYMBOL_GPL(do_timens_ktime_to_host);

#ifndef CONFIG_RUST_TIME_NAMESPACE_STATE
static struct ucounts *inc_time_namespaces(struct user_namespace *ns)
{
	return inc_ucount(ns, current_euid(), UCOUNT_TIME_NAMESPACES);
}

static void dec_time_namespaces(struct ucounts *ucounts)
{
	dec_ucount(ucounts, UCOUNT_TIME_NAMESPACES);
}

/**
 * clone_time_ns - Clone a time namespace
 * @user_ns:	User namespace which owns a new namespace.
 * @old_ns:	Namespace to clone
 *
 * Clone @old_ns and set the clone refcount to 1
 *
 * Return: The new namespace or ERR_PTR.
 */
static struct time_namespace *clone_time_ns(struct user_namespace *user_ns,
					  struct time_namespace *old_ns)
{
	struct time_namespace *ns;
	struct ucounts *ucounts;
	int err;

	err = -ENOSPC;
	ucounts = inc_time_namespaces(user_ns);
	if (!ucounts)
		goto fail;

	err = -ENOMEM;
	ns = kzalloc_obj(*ns, GFP_KERNEL_ACCOUNT);
	if (!ns)
		goto fail_dec;

	err = timens_vdso_alloc_vvar_page(ns);
	if (err)
		goto fail_free;

	err = ns_common_init(ns);
	if (err)
		goto fail_free_page;

	ns->ucounts = ucounts;
	ns->user_ns = get_user_ns(user_ns);
	ns->offsets = old_ns->offsets;
	ns->frozen_offsets = false;
	ns_tree_add(ns);
	return ns;

fail_free_page:
	timens_vdso_free_vvar_page(ns);
fail_free:
	kfree(ns);
fail_dec:
	dec_time_namespaces(ucounts);
fail:
	return ERR_PTR(err);
}

/**
 * copy_time_ns - Create timens_for_children from @old_ns
 * @flags:	Cloning flags
 * @user_ns:	User namespace which owns a new namespace.
 * @old_ns:	Namespace to clone
 *
 * If CLONE_NEWTIME specified in @flags, creates a new timens_for_children;
 * adds a refcounter to @old_ns otherwise.
 *
 * Return: timens_for_children namespace or ERR_PTR.
 */
struct time_namespace *copy_time_ns(u64 flags,
	struct user_namespace *user_ns, struct time_namespace *old_ns)
{
	if (!(flags & CLONE_NEWTIME))
		return get_time_ns(old_ns);

	return clone_time_ns(user_ns, old_ns);
}
#endif /* !CONFIG_RUST_TIME_NAMESPACE_STATE */

DEFINE_MUTEX(timens_offset_lock);

#ifndef CONFIG_RUST_TIME_NAMESPACE_STATE
void free_time_ns(struct time_namespace *ns)
{
	ns_tree_remove(ns);
	dec_time_namespaces(ns->ucounts);
	put_user_ns(ns->user_ns);
	ns_common_free(ns);
	timens_vdso_free_vvar_page(ns);
	/* Concurrent nstree traversal depends on a grace period. */
	kfree_rcu(ns, ns.ns_rcu);
}

static struct ns_common *timens_get(struct task_struct *task)
{
	struct time_namespace *ns;
	struct nsproxy *nsproxy;

	guard(task_lock)(task);
	nsproxy = task->nsproxy;
	if (!nsproxy)
		return NULL;

	ns = nsproxy->time_ns;
	get_time_ns(ns);
	return &ns->ns;
}

static struct ns_common *timens_for_children_get(struct task_struct *task)
{
	struct time_namespace *ns;
	struct nsproxy *nsproxy;

	guard(task_lock)(task);
	nsproxy = task->nsproxy;
	if (!nsproxy)
		return NULL;

	ns = nsproxy->time_ns_for_children;
	get_time_ns(ns);
	return &ns->ns;
}

static void timens_put(struct ns_common *ns)
{
	put_time_ns(to_time_ns(ns));
}

static int timens_install(struct nsset *nsset, struct ns_common *new)
{
	struct nsproxy *nsproxy = nsset->nsproxy;
	struct time_namespace *ns = to_time_ns(new);

	if (!current_is_single_threaded())
		return -EUSERS;

	if (!ns_capable(ns->user_ns, CAP_SYS_ADMIN) ||
	    !ns_capable(nsset->cred->user_ns, CAP_SYS_ADMIN))
		return -EPERM;

	get_time_ns(ns);
	put_time_ns(nsproxy->time_ns);
	nsproxy->time_ns = ns;

	get_time_ns(ns);
	put_time_ns(nsproxy->time_ns_for_children);
	nsproxy->time_ns_for_children = ns;
	return 0;
}

void timens_on_fork(struct nsproxy *nsproxy, struct task_struct *tsk)
{
	struct ns_common *nsc = &nsproxy->time_ns_for_children->ns;
	struct time_namespace *ns = to_time_ns(nsc);

	/* create_new_namespaces() already incremented the ref counter */
	if (nsproxy->time_ns == nsproxy->time_ns_for_children)
		return;

	get_time_ns(ns);
	put_time_ns(nsproxy->time_ns);
	nsproxy->time_ns = ns;

	timens_commit(tsk, ns);
}

static struct user_namespace *timens_owner(struct ns_common *ns)
{
	return to_time_ns(ns)->user_ns;
}

static void show_offset(struct seq_file *m, int clockid, struct timespec64 *ts)
{
	char *clock;

	switch (clockid) {
	case CLOCK_BOOTTIME:
		clock = "boottime";
		break;
	case CLOCK_MONOTONIC:
		clock = "monotonic";
		break;
	default:
		clock = "unknown";
		break;
	}
	seq_printf(m, "%-10s %10lld %9ld\n", clock, ts->tv_sec, ts->tv_nsec);
}

void proc_timens_show_offsets(struct task_struct *p, struct seq_file *m)
{
	struct time_namespace *time_ns __free(time_ns) = NULL;
	struct ns_common *ns = timens_for_children_get(p);

	if (!ns)
		return;

	time_ns = to_time_ns(ns);

	show_offset(m, CLOCK_MONOTONIC, &time_ns->offsets.monotonic);
	show_offset(m, CLOCK_BOOTTIME, &time_ns->offsets.boottime);
}

int proc_timens_set_offset(struct file *file, struct task_struct *p,
			   struct proc_timens_offset *offsets, int noffsets)
{
	struct time_namespace *time_ns __free(time_ns) = NULL;
	struct ns_common *ns = timens_for_children_get(p);
	struct timespec64 tp;
	int i;

	if (!ns)
		return -ESRCH;

	time_ns = to_time_ns(ns);

	if (!file_ns_capable(file, time_ns->user_ns, CAP_SYS_TIME))
		return -EPERM;

	for (i = 0; i < noffsets; i++) {
		struct proc_timens_offset *off = &offsets[i];

		switch (off->clockid) {
		case CLOCK_MONOTONIC:
			ktime_get_ts64(&tp);
			break;
		case CLOCK_BOOTTIME:
			ktime_get_boottime_ts64(&tp);
			break;
		default:
			return -EINVAL;
		}

		if (off->val.tv_sec > KTIME_SEC_MAX || off->val.tv_sec < -KTIME_SEC_MAX)
			return -ERANGE;

		if (off->val.tv_nsec < 0 || off->val.tv_nsec >= NSEC_PER_SEC)
			return -EINVAL;

		tp = timespec64_add(tp, off->val);
		/*
		 * KTIME_SEC_MAX is divided by 2 to be sure that KTIME_MAX is
		 * still unreachable.
		 */
		if (tp.tv_sec < 0 || tp.tv_sec > KTIME_SEC_MAX / 2)
			return -ERANGE;
	}

	guard(mutex)(&timens_offset_lock);
	if (time_ns->frozen_offsets)
		return -EACCES;

	/* Don't report errors after this line */
	for (i = 0; i < noffsets; i++) {
		struct proc_timens_offset *off = &offsets[i];
		struct timespec64 *offset = NULL;

		switch (off->clockid) {
		case CLOCK_MONOTONIC:
			offset = &time_ns->offsets.monotonic;
			break;
		case CLOCK_BOOTTIME:
			offset = &time_ns->offsets.boottime;
			break;
		}

		*offset = off->val;
	}

	return 0;
}
#endif /* !CONFIG_RUST_TIME_NAMESPACE_STATE */

const struct proc_ns_operations timens_operations = {
	.name		= "time",
	.get		= timens_get,
	.put		= timens_put,
	.install	= timens_install,
	.owner		= timens_owner,
};

const struct proc_ns_operations timens_for_children_operations = {
	.name		= "time_for_children",
	.real_ns_name	= "time",
	.get		= timens_for_children_get,
	.put		= timens_put,
	.install	= timens_install,
	.owner		= timens_owner,
};

struct time_namespace init_time_ns = {
	.ns		= NS_COMMON_INIT(init_time_ns),
	.user_ns	= &init_user_ns,
	.frozen_offsets	= true,
};
EXPORT_SYMBOL_GPL(init_time_ns);

#ifndef CONFIG_RUST_TIME_NAMESPACE_STATE
void __init time_ns_init(void)
{
	ns_tree_add(&init_time_ns);
}
#endif /* !CONFIG_RUST_TIME_NAMESPACE_STATE */

#ifdef CONFIG_RUST_TIME_NAMESPACE_STATE

#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
static struct time_namespace_state_test_context
	*time_namespace_state_test_context;

static struct time_namespace_state_test_context *
time_namespace_state_test_current_context(void)
{
	struct time_namespace_state_test_context *ctx;
	int owner;

	if (!in_task() || !irqs_disabled())
		return NULL;

	/* Acquire pairs with the fixture publication in attach(). */
	ctx = smp_load_acquire(&time_namespace_state_test_context);
	if (!ctx || !READ_ONCE(ctx->active))
		return NULL;

	for (owner = 0; owner < ARRAY_SIZE(ctx->owners); owner++) {
		if (READ_ONCE(ctx->owners[owner]) == current)
			return ctx;
	}

	return NULL;
}

static void time_namespace_state_test_record_release(
	struct time_namespace_state_test_context *ctx, unsigned int step)
{
	if (ctx->release_count < ARRAY_SIZE(ctx->release_steps))
		ctx->release_steps[ctx->release_count++] = step;
}

static void time_namespace_state_test_record_op(
	struct time_namespace_state_test_context *ctx, unsigned int step)
{
	if (ctx->op_count < ARRAY_SIZE(ctx->op_steps))
		ctx->op_steps[ctx->op_count++] = step;
}

bool time_namespace_state_test_active(void)
{
	return time_namespace_state_test_current_context() != NULL;
}

void time_namespace_state_test_attach(
	struct time_namespace_state_test_context *ctx)
{
	raw_spin_lock_init(&ctx->lock);
	WRITE_ONCE(ctx->active, true);
	/* Release publishes the initialized fixture to test-only readers. */
	smp_store_release(&time_namespace_state_test_context, ctx);
}

void time_namespace_state_test_detach(
	struct time_namespace_state_test_context *ctx)
{
	/* Release retires the fixture before clearing its task owners. */
	smp_store_release(&time_namespace_state_test_context, NULL);
	WRITE_ONCE(ctx->active, false);
	for (int owner = 0; owner < ARRAY_SIZE(ctx->owners); owner++)
		WRITE_ONCE(ctx->owners[owner], NULL);
}

void time_namespace_state_test_add_owner(struct task_struct *task)
{
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_context;

	if (!ctx)
		return;

	for (int owner = 0; owner < ARRAY_SIZE(ctx->owners); owner++) {
		if (!READ_ONCE(ctx->owners[owner])) {
			WRITE_ONCE(ctx->owners[owner], task);
			return;
		}
	}
}

void time_namespace_state_test_clear_owner(struct task_struct *task)
{
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_context;

	if (!ctx)
		return;

	for (int owner = 0; owner < ARRAY_SIZE(ctx->owners); owner++) {
		if (READ_ONCE(ctx->owners[owner]) == task) {
			WRITE_ONCE(ctx->owners[owner], NULL);
			return;
		}
	}
}

void time_namespace_state_test_clear_counts(
	struct time_namespace_state_test_context *ctx)
{
	ctx->seq_calls = 0;
	ctx->alloc_calls = 0;
	ctx->free_calls = 0;
	ctx->common_init_calls = 0;
	ctx->common_free_calls = 0;
	ctx->tree_add_calls = 0;
	ctx->tree_remove_calls = 0;
	ctx->ucount_inc_calls = 0;
	ctx->ucount_dec_calls = 0;
	ctx->user_get_calls = 0;
	ctx->user_put_calls = 0;
	ctx->vdso_alloc_calls = 0;
	ctx->vdso_free_calls = 0;
	ctx->free_rcu_calls = 0;
	ctx->ref_inc_calls = 0;
	ctx->ref_put_calls = 0;
	ctx->task_lock_calls = 0;
	ctx->task_unlock_calls = 0;
	ctx->nsproxy_set_current_calls = 0;
	ctx->nsproxy_set_children_calls = 0;
	ctx->commit_calls = 0;
	ctx->mutex_lock_calls = 0;
	ctx->mutex_unlock_calls = 0;
	ctx->monotonic_now_calls = 0;
	ctx->boottime_now_calls = 0;
	ctx->release_count = 0;
	ctx->op_count = 0;
	ctx->capability_calls = 0;
	ctx->returned_common_token = 0;
}

struct time_namespace *time_namespace_state_test_current_namespace(
	struct time_namespace_state_test_context *ctx)
{
	return (struct time_namespace *)ctx->current_ns_token;
}

struct time_namespace *time_namespace_state_test_child_namespace(
	struct time_namespace_state_test_context *ctx)
{
	return (struct time_namespace *)ctx->child_ns_token;
}

struct time_namespace *time_namespace_state_test_allocated_namespace(
	struct time_namespace_state_test_context *ctx)
{
	return (struct time_namespace *)ctx->allocated_ns_token;
}

struct nsproxy *
time_namespace_state_test_nsproxy(struct time_namespace_state_test_context *ctx)
{
	return (struct nsproxy *)ctx->nsproxy_token;
}

struct nsset *
time_namespace_state_test_nsset(struct time_namespace_state_test_context *ctx)
{
	return (struct nsset *)ctx->nsset_token;
}
#endif /* CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST */

void rust_helper_time_namespace_state_metadata(
	const struct time_namespace *ns,
	struct time_namespace_state_metadata *metadata)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		metadata->user_ns = ctx->view.user_ns;
		metadata->ucounts = ctx->view.ucounts;
		return;
	}
#endif
	metadata->user_ns = ns->user_ns;
	metadata->ucounts = ns->ucounts;
}

void rust_helper_time_namespace_state_offsets(
	const struct time_namespace *ns,
	struct time_namespace_state_offsets *offsets)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		offsets->monotonic = ctx->view.monotonic;
		offsets->boottime = ctx->view.boottime;
		return;
	}
#endif
	offsets->monotonic = ns->offsets.monotonic;
	offsets->boottime = ns->offsets.boottime;
}

bool rust_helper_time_namespace_state_frozen(const struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return ctx->view.frozen_offsets;
#endif
	return ns->frozen_offsets;
}

static void rust_helper_time_namespace_state_set_user_ns_value(
	struct time_namespace *ns, struct user_namespace *user_ns)
{
	ns->user_ns = user_ns;
}

void rust_helper_time_namespace_state_set_user_ns(
	struct time_namespace *ns, struct user_namespace *user_ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_USER);
		ctx->view.user_ns = user_ns;
		return;
	}
#endif
	rust_helper_time_namespace_state_set_user_ns_value(ns, user_ns);
}

static void
rust_helper_time_namespace_state_set_ucounts_value(struct time_namespace *ns,
						   struct ucounts *ucounts)
{
	ns->ucounts = ucounts;
}

void rust_helper_time_namespace_state_set_ucounts(struct time_namespace *ns,
						  struct ucounts *ucounts)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_UCOUNTS);
		ctx->view.ucounts = ucounts;
		return;
	}
#endif
	rust_helper_time_namespace_state_set_ucounts_value(ns, ucounts);
}

void rust_helper_time_namespace_state_set_monotonic(
	struct time_namespace *ns, const struct timespec64 *offset)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_MONOTONIC);
		ctx->view.monotonic = *offset;
		return;
	}
#endif
	ns->offsets.monotonic = *offset;
}

void rust_helper_time_namespace_state_set_boottime(
	struct time_namespace *ns, const struct timespec64 *offset)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_BOOTTIME);
		ctx->view.boottime = *offset;
		return;
	}
#endif
	ns->offsets.boottime = *offset;
}

void rust_helper_time_namespace_state_set_frozen(struct time_namespace *ns,
						 bool frozen_offsets)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_FROZEN);
		ctx->view.frozen_offsets = frozen_offsets;
		return;
	}
#endif
	ns->frozen_offsets = frozen_offsets;
}

struct time_namespace *rust_helper_time_namespace_state_alloc(void)
{
	struct time_namespace *ns;
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_ALLOC);
		ctx->alloc_calls++;
		return (struct time_namespace *)ctx->allocated_ns_token;
	}
#endif
	ns = kzalloc_obj(*ns, GFP_KERNEL_ACCOUNT);
	return ns;
}

void rust_helper_time_namespace_state_free(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_FREE);
		ctx->free_calls++;
		return;
	}
#endif
	kfree(ns);
}

int rust_helper_time_namespace_state_common_init(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_COMMON_INIT);
		ctx->common_init_calls++;
		return 0;
	}
#endif
	return ns_common_init(ns);
}

void rust_helper_time_namespace_state_common_free(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_COMMON_FREE);
		ctx->common_free_calls++;
		time_namespace_state_test_record_release(ctx, 4);
		return;
	}
#endif
	ns_common_free(ns);
}

void rust_helper_time_namespace_state_tree_add(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_TREE_ADD);
		ctx->tree_add_calls++;
		return;
	}
#endif
	ns_tree_add(ns);
}

void rust_helper_time_namespace_state_tree_remove(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_TREE_REMOVE);
		ctx->tree_remove_calls++;
		time_namespace_state_test_record_release(ctx, 1);
		return;
	}
#endif
	ns_tree_remove(ns);
}

struct ucounts *
rust_helper_time_namespace_state_inc_ucount(struct user_namespace *user_ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_GET_UCOUNTS);
		ctx->ucount_inc_calls++;
		return (struct ucounts *)ctx->ucounts_token;
	}
#endif
	return inc_ucount(user_ns, current_euid(), UCOUNT_TIME_NAMESPACES);
}

void rust_helper_time_namespace_state_dec_ucount(struct ucounts *ucounts)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_PUT_UCOUNTS);
		ctx->ucount_dec_calls++;
		time_namespace_state_test_record_release(ctx, 2);
		return;
	}
#endif
	dec_ucount(ucounts, UCOUNT_TIME_NAMESPACES);
}

struct user_namespace *
rust_helper_time_namespace_state_get_user_ns(struct user_namespace *user_ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_GET_USER);
		ctx->user_get_calls++;
		return (struct user_namespace *)ctx->user_token;
	}
#endif
	return get_user_ns(user_ns);
}

void rust_helper_time_namespace_state_put_user_ns(struct user_namespace *user_ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_PUT_USER);
		ctx->user_put_calls++;
		time_namespace_state_test_record_release(ctx, 3);
		return;
	}
#endif
	put_user_ns(user_ns);
}

int rust_helper_time_namespace_state_vdso_alloc(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_VDSO_ALLOC);
		ctx->vdso_alloc_calls++;
		return 0;
	}
#endif
	return timens_vdso_alloc_vvar_page(ns);
}

void rust_helper_time_namespace_state_vdso_free(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_VDSO_FREE);
		ctx->vdso_free_calls++;
		time_namespace_state_test_record_release(ctx, 5);
		return;
	}
#endif
	timens_vdso_free_vvar_page(ns);
}

void rust_helper_time_namespace_state_free_rcu(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_FREE_RCU);
		ctx->free_rcu_calls++;
		time_namespace_state_test_record_release(ctx, 6);
		return;
	}
#endif
	kfree_rcu(ns, ns.ns_rcu);
}

void rust_helper_time_namespace_state_ref_inc(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_REF_INC);
		ctx->ref_inc_calls++;
		return;
	}
#endif
	ns_ref_inc(ns);
}

bool rust_helper_time_namespace_state_ref_put(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_REF_PUT);
		ctx->ref_put_calls++;
		return ctx->ref_put_result;
	}
#endif
	return ns_ref_put(ns);
}

struct ns_common *
rust_helper_time_namespace_state_common(struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		ctx->returned_common_token = (unsigned long)ns;
		return &ctx->common;
	}
#endif
	return &ns->ns;
}

struct time_namespace *
rust_helper_time_namespace_state_from_common(struct ns_common *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct time_namespace *)ctx->returned_common_token;
#endif
	return to_time_ns(ns);
}

void rust_helper_time_namespace_state_task_lock(struct task_struct *task)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_TASK_LOCK);
		ctx->task_lock_calls++;
		return;
	}
#endif
	task_lock(task);
}

void rust_helper_time_namespace_state_task_unlock(struct task_struct *task)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_TASK_UNLOCK);
		ctx->task_unlock_calls++;
		return;
	}
#endif
	task_unlock(task);
}

struct nsproxy *
rust_helper_time_namespace_state_task_nsproxy(struct task_struct *task)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct nsproxy *)ctx->nsproxy_token;
#endif
	return task->nsproxy;
}

struct time_namespace *
rust_helper_time_namespace_state_nsproxy_current(struct nsproxy *nsproxy)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct time_namespace *)ctx->current_ns_token;
#endif
	return nsproxy->time_ns;
}

struct time_namespace *
rust_helper_time_namespace_state_nsproxy_children(struct nsproxy *nsproxy)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct time_namespace *)ctx->child_ns_token;
#endif
	return nsproxy->time_ns_for_children;
}

void rust_helper_time_namespace_state_set_nsproxy_current(
	struct nsproxy *nsproxy, struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_CURRENT);
		ctx->nsproxy_set_current_calls++;
		ctx->current_ns_token = (unsigned long)ns;
		return;
	}
#endif
	nsproxy->time_ns = ns;
}

void rust_helper_time_namespace_state_set_nsproxy_children(
	struct nsproxy *nsproxy, struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SET_CHILDREN);
		ctx->nsproxy_set_children_calls++;
		ctx->child_ns_token = (unsigned long)ns;
		return;
	}
#endif
	nsproxy->time_ns_for_children = ns;
}

struct nsproxy *
rust_helper_time_namespace_state_nsset_nsproxy(struct nsset *nsset)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct nsproxy *)ctx->nsproxy_token;
#endif
	return nsset->nsproxy;
}

struct user_namespace *
rust_helper_time_namespace_state_nsset_cred_user_ns(struct nsset *nsset)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return (struct user_namespace *)ctx->nsset_user_token;
#endif
	return nsset->cred->user_ns;
}

bool rust_helper_time_namespace_state_current_single_threaded(void)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return ctx->single_threaded;
#endif
	return current_is_single_threaded();
}

bool rust_helper_time_namespace_state_ns_capable(struct user_namespace *user_ns,
						 int cap)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		ctx->capability_calls++;
		return user_ns == ctx->view.user_ns ? ctx->namespace_admin :
						      ctx->cred_admin;
	}
#endif
	return ns_capable(user_ns, cap);
}

bool rust_helper_time_namespace_state_file_ns_capable(
	struct file *file, struct user_namespace *user_ns, int cap)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx)
		return ctx->file_capability;
#endif
	return file_ns_capable(file, user_ns, cap);
}

void rust_helper_time_namespace_state_timens_commit(struct task_struct *task,
						    struct time_namespace *ns)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_COMMIT);
		ctx->commit_calls++;
		return;
	}
#endif
	timens_commit(task, ns);
}

void rust_helper_time_namespace_state_monotonic_now(struct timespec64 *ts)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_MONOTONIC_READ);
		ctx->monotonic_now_calls++;
		*ts = ctx->monotonic_now;
		return;
	}
#endif
	ktime_get_ts64(ts);
}

void rust_helper_time_namespace_state_boottime_now(struct timespec64 *ts)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_BOOTTIME_READ);
		ctx->boottime_now_calls++;
		*ts = ctx->boottime_now;
		return;
	}
#endif
	ktime_get_boottime_ts64(ts);
}

ktime_t
rust_helper_time_namespace_state_timespec_to_ktime(const struct timespec64 *ts)
{
	return timespec64_to_ktime(*ts);
}

void rust_helper_time_namespace_state_mutex_lock(void)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		raw_spin_lock(&ctx->lock);
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_MUTEX_LOCK);
		ctx->mutex_lock_calls++;
		return;
	}
#endif
	mutex_lock(&timens_offset_lock);
}

void rust_helper_time_namespace_state_mutex_unlock(void)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_MUTEX_UNLOCK);
		ctx->mutex_unlock_calls++;
		raw_spin_unlock(&ctx->lock);
		return;
	}
#endif
	mutex_unlock(&timens_offset_lock);
}

void rust_helper_time_namespace_state_seq_offset(struct seq_file *m,
						 const char *clock,
						 const struct timespec64 *ts)
{
#ifdef CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST
	struct time_namespace_state_test_context *ctx =
		time_namespace_state_test_current_context();

	if (ctx) {
		unsigned int index = ctx->seq_calls;

		if (index < ARRAY_SIZE(ctx->seq_values)) {
			ctx->seq_clocks[index] = clock[0] == 'b' ?
							 CLOCK_BOOTTIME :
							 CLOCK_MONOTONIC;
			ctx->seq_values[index] = *ts;
		}
		time_namespace_state_test_record_op(
			ctx, TIME_NAMESPACE_STATE_TEST_OP_SEQ);
		ctx->seq_calls++;
		return;
	}
#endif
	seq_printf(m, "%-10s %10lld %9ld\n", clock, ts->tv_sec, ts->tv_nsec);
}

struct time_namespace *rust_helper_time_namespace_state_err_ptr(long error)
{
	return ERR_PTR(error);
}

#endif /* CONFIG_RUST_TIME_NAMESPACE_STATE */
