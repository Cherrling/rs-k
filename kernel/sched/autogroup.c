// SPDX-License-Identifier: GPL-2.0

/*
 * Auto-group scheduling implementation:
 */

#include "autogroup.h"
#include "sched.h"
#include <linux/sched-autogroup-state-rust.h>

unsigned int __read_mostly sysctl_sched_autogroup_enabled = 1;
static struct autogroup autogroup_default;
#ifndef CONFIG_RUST_SCHED_AUTOGROUP_STATE
static atomic_t autogroup_seq_nr;
#else
static unsigned long autogroup_nice_next = INITIAL_JIFFIES;
#endif

#ifdef CONFIG_SYSCTL
static const struct ctl_table sched_autogroup_sysctls[] = {
	{
		.procname       = "sched_autogroup_enabled",
		.data           = &sysctl_sched_autogroup_enabled,
		.maxlen         = sizeof(unsigned int),
		.mode           = 0644,
		.proc_handler   = proc_dointvec_minmax,
		.extra1         = SYSCTL_ZERO,
		.extra2         = SYSCTL_ONE,
	},
};

static void __init sched_autogroup_sysctl_init(void)
{
	register_sysctl_init("kernel", sched_autogroup_sysctls);
}
#else /* !CONFIG_SYSCTL: */
#define sched_autogroup_sysctl_init() do { } while (0)
#endif /* !CONFIG_SYSCTL */

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE

struct autogroup *rust_helper_sched_autogroup_default(void)
{
	return &autogroup_default;
}

struct task_group *rust_helper_sched_autogroup_root_group(void)
{
	return &root_task_group;
}

struct autogroup *rust_helper_sched_autogroup_alloc(void)
{
	struct autogroup *ag;

	ag = kzalloc_obj(*ag);
	return ag;
}

void rust_helper_sched_autogroup_free(struct autogroup *ag)
{
	kfree(ag);
}

struct task_group *
rust_helper_sched_autogroup_autogroup_group(struct autogroup *ag)
{
	return ag->tg;
}

void rust_helper_sched_autogroup_autogroup_set_group(struct autogroup *ag,
						     struct task_group *tg)
{
	ag->tg = tg;
}

unsigned long rust_helper_sched_autogroup_id(struct autogroup *ag)
{
	return ag->id;
}

void rust_helper_sched_autogroup_set_id(struct autogroup *ag, unsigned long id)
{
	ag->id = id;
}

int rust_helper_sched_autogroup_nice(struct autogroup *ag)
{
	return ag->nice;
}

void rust_helper_sched_autogroup_set_nice(struct autogroup *ag, int nice)
{
	ag->nice = nice;
}

void rust_helper_sched_autogroup_kref_init(struct autogroup *ag)
{
	kref_init(&ag->kref);
}

void rust_helper_sched_autogroup_kref_get(struct autogroup *ag)
{
	kref_get(&ag->kref);
}

bool rust_helper_sched_autogroup_kref_put_dec(struct autogroup *ag)
{
	return refcount_dec_and_test(&ag->kref.refcount);
}

void rust_helper_sched_autogroup_lock_init(struct autogroup *ag)
{
	init_rwsem(&ag->lock);
}

void rust_helper_sched_autogroup_read_lock(struct autogroup *ag)
{
	down_read(&ag->lock);
}

void rust_helper_sched_autogroup_read_unlock(struct autogroup *ag)
{
	up_read(&ag->lock);
}

void rust_helper_sched_autogroup_write_lock(struct autogroup *ag)
{
	down_write(&ag->lock);
}

void rust_helper_sched_autogroup_write_unlock(struct autogroup *ag)
{
	up_write(&ag->lock);
}

bool rust_helper_sched_autogroup_task_lock(struct task_struct *task,
					   unsigned long *flags)
{
	return lock_task_sighand(task, flags);
}

void rust_helper_sched_autogroup_task_unlock(struct task_struct *task,
					     unsigned long flags)
{
	unlock_task_sighand(task, &flags);
}

struct task_struct *rust_helper_sched_autogroup_current(void)
{
	return current;
}

struct autogroup *
rust_helper_sched_autogroup_task_signal_autogroup(struct task_struct *task)
{
	return task->signal->autogroup;
}

void rust_helper_sched_autogroup_task_set_signal_autogroup(
	struct task_struct *task, struct autogroup *ag)
{
	task->signal->autogroup = ag;
}

struct autogroup *
rust_helper_sched_autogroup_signal_autogroup(struct signal_struct *signal)
{
	return signal->autogroup;
}

void rust_helper_sched_autogroup_signal_set_autogroup(
	struct signal_struct *signal, struct autogroup *ag)
{
	signal->autogroup = ag;
}

bool rust_helper_sched_autogroup_task_exiting(struct task_struct *task)
{
	return task->flags & PF_EXITING;
}

struct task_group *
rust_helper_sched_autogroup_task_autogroup_group(struct task_struct *task)
{
	return task->signal->autogroup->tg;
}

struct task_struct *
rust_helper_sched_autogroup_next_thread(struct task_struct *task)
{
	return next_thread(task);
}

struct task_group *rust_helper_sched_autogroup_create_group(void)
{
	struct task_group *tg = sched_create_group(&root_task_group);

	return IS_ERR(tg) ? NULL : tg;
}

void rust_helper_sched_autogroup_online_group(struct task_group *tg)
{
	sched_online_group(tg, &root_task_group);
}

void rust_helper_sched_autogroup_attach_rt_resources(struct task_group *tg)
{
#ifdef CONFIG_RT_GROUP_SCHED
	free_rt_sched_group(tg);
	tg->rt_se = root_task_group.rt_se;
	tg->rt_rq = root_task_group.rt_rq;
#else
	(void)tg;
#endif
}

void rust_helper_sched_autogroup_clear_rt_aliases(struct task_group *tg)
{
#ifdef CONFIG_RT_GROUP_SCHED
	tg->rt_se = NULL;
	tg->rt_rq = NULL;
#else
	(void)tg;
#endif
}

struct autogroup *
rust_helper_sched_autogroup_task_group_autogroup(struct task_group *tg)
{
	return tg->autogroup;
}

void rust_helper_sched_autogroup_task_group_set_autogroup(struct task_group *tg,
							  struct autogroup *ag)
{
	tg->autogroup = ag;
}

void rust_helper_sched_autogroup_release_group(struct task_group *tg)
{
	sched_release_group(tg);
}

void rust_helper_sched_autogroup_destroy_group(struct task_group *tg)
{
	sched_destroy_group(tg);
}

void rust_helper_sched_autogroup_move_task(struct task_struct *task)
{
	sched_move_task(task, true);
}

int rust_helper_sched_autogroup_set_shares(struct task_group *tg,
					   unsigned long shares)
{
	return sched_group_set_shares(tg, shares);
}

bool rust_helper_sched_autogroup_get_enabled(void)
{
	return READ_ONCE(sysctl_sched_autogroup_enabled);
}

void rust_helper_sched_autogroup_set_enabled_zero(void)
{
	WRITE_ONCE(sysctl_sched_autogroup_enabled, 0);
}

void rust_helper_sched_autogroup_sysctl_init(void)
{
	sched_autogroup_sysctl_init();
}

void rust_helper_sched_autogroup_warn_create(bool allocation_failed)
{
	if (printk_ratelimit())
		printk(KERN_WARNING "sched_autogroup: %s failure.\n",
		       allocation_failed ? "allocation" : "group creation");
}

void rust_helper_sched_autogroup_warn_move_lock(void)
{
	WARN_ON_ONCE(true);
}

int rust_helper_sched_autogroup_security_setnice(int nice)
{
	return security_task_setnice(current, nice);
}

bool rust_helper_sched_autogroup_can_nice(int nice)
{
	return can_nice(current, nice);
}

bool rust_helper_sched_autogroup_capable_admin(void)
{
	return capable(CAP_SYS_ADMIN);
}

unsigned long rust_helper_sched_autogroup_jiffies(void)
{
	return jiffies;
}

unsigned long rust_helper_sched_autogroup_hz(void)
{
	return HZ;
}

unsigned long rust_helper_sched_autogroup_rate_next(void)
{
	return autogroup_nice_next;
}

bool rust_helper_sched_autogroup_time_before(unsigned long before,
					     unsigned long after)
{
	return time_before(before, after);
}

void rust_helper_sched_autogroup_rate_set(unsigned long next)
{
	autogroup_nice_next = next;
}

unsigned long rust_helper_sched_autogroup_shares_for_nice(int nice)
{
	unsigned long idx = array_index_nospec(nice + 20, 40);

	return scale_load(sched_prio_to_weight[idx]);
}

void rust_helper_sched_autogroup_seq_show(struct seq_file *m, unsigned long id,
					  int nice)
{
	seq_printf(m, "/autogroup-%ld nice %d\n", id, nice);
}

int rust_helper_sched_autogroup_format_path(char *buf, int len,
					    unsigned long id)
{
	return snprintf(buf, len, "%s-%ld", "/autogroup", id);
}

#else /* !CONFIG_RUST_SCHED_AUTOGROUP_STATE */

void __init autogroup_init(struct task_struct *init_task)
{
	autogroup_default.tg = &root_task_group;
	kref_init(&autogroup_default.kref);
	init_rwsem(&autogroup_default.lock);
	init_task->signal->autogroup = &autogroup_default;
	sched_autogroup_sysctl_init();
}

void autogroup_free(struct task_group *tg)
{
	kfree(tg->autogroup);
}

static inline void autogroup_destroy(struct kref *kref)
{
	struct autogroup *ag = container_of(kref, struct autogroup, kref);

#ifdef CONFIG_RT_GROUP_SCHED
	/* We've redirected RT tasks to the root task group... */
	ag->tg->rt_se = NULL;
	ag->tg->rt_rq = NULL;
#endif
	sched_release_group(ag->tg);
	sched_destroy_group(ag->tg);
}

static inline void autogroup_kref_put(struct autogroup *ag)
{
	kref_put(&ag->kref, autogroup_destroy);
}

static inline struct autogroup *autogroup_kref_get(struct autogroup *ag)
{
	kref_get(&ag->kref);
	return ag;
}

static inline struct autogroup *autogroup_task_get(struct task_struct *p)
{
	struct autogroup *ag;
	unsigned long flags;

	if (!lock_task_sighand(p, &flags))
		return autogroup_kref_get(&autogroup_default);

	ag = autogroup_kref_get(p->signal->autogroup);
	unlock_task_sighand(p, &flags);

	return ag;
}

static inline struct autogroup *autogroup_create(void)
{
	struct autogroup *ag = kzalloc_obj(*ag);
	struct task_group *tg;

	if (!ag)
		goto out_fail;

	tg = sched_create_group(&root_task_group);
	if (IS_ERR(tg))
		goto out_free;

	kref_init(&ag->kref);
	init_rwsem(&ag->lock);
	ag->id = atomic_inc_return(&autogroup_seq_nr);
	ag->tg = tg;
#ifdef CONFIG_RT_GROUP_SCHED
	/*
	 * Autogroup RT tasks are redirected to the root task group
	 * so we don't have to move tasks around upon policy change,
	 * or flail around trying to allocate bandwidth on the fly.
	 * A bandwidth exception in __sched_setscheduler() allows
	 * the policy change to proceed.
	 */
	free_rt_sched_group(tg);
	tg->rt_se = root_task_group.rt_se;
	tg->rt_rq = root_task_group.rt_rq;
#endif /* CONFIG_RT_GROUP_SCHED */
	tg->autogroup = ag;

	sched_online_group(tg, &root_task_group);
	return ag;

out_free:
	kfree(ag);
out_fail:
	if (printk_ratelimit()) {
		printk(KERN_WARNING "autogroup_create: %s failure.\n",
			ag ? "sched_create_group()" : "kzalloc()");
	}

	return autogroup_kref_get(&autogroup_default);
}

bool task_wants_autogroup(struct task_struct *p, struct task_group *tg)
{
	if (tg != &root_task_group)
		return false;
	/*
	 * If we race with autogroup_move_group() the caller can use the old
	 * value of signal->autogroup but in this case sched_move_task() will
	 * be called again before autogroup_kref_put().
	 *
	 * However, there is no way sched_autogroup_exit_task() could tell us
	 * to avoid autogroup->tg, so we abuse PF_EXITING flag for this case.
	 */
	if (p->flags & PF_EXITING)
		return false;

	return true;
}

void sched_autogroup_exit_task(struct task_struct *p)
{
	/*
	 * We are going to call exit_notify() and autogroup_move_group() can't
	 * see this thread after that: we can no longer use signal->autogroup.
	 * See the PF_EXITING check in task_wants_autogroup().
	 */
	sched_move_task(p, true);
}

static void
autogroup_move_group(struct task_struct *p, struct autogroup *ag)
{
	struct autogroup *prev;
	struct task_struct *t;
	unsigned long flags;

	if (WARN_ON_ONCE(!lock_task_sighand(p, &flags)))
		return;

	prev = p->signal->autogroup;
	if (prev == ag) {
		unlock_task_sighand(p, &flags);
		return;
	}

	p->signal->autogroup = autogroup_kref_get(ag);
	/*
	 * We can't avoid sched_move_task() after we changed signal->autogroup,
	 * this process can already run with task_group() == prev->tg or we can
	 * race with cgroup code which can read autogroup = prev under rq->lock.
	 * In the latter case for_each_thread() can not miss a migrating thread,
	 * cpu_cgroup_attach() must not be possible after cgroup_task_exit()
	 * and it can't be removed from thread list, we hold ->siglock.
	 *
	 * If an exiting thread was already removed from thread list we rely on
	 * sched_autogroup_exit_task().
	 */
	for_each_thread(p, t)
		sched_move_task(t, true);

	unlock_task_sighand(p, &flags);
	autogroup_kref_put(prev);
}

/* Allocates GFP_KERNEL, cannot be called under any spinlock: */
void sched_autogroup_create_attach(struct task_struct *p)
{
	struct autogroup *ag = autogroup_create();

	autogroup_move_group(p, ag);

	/* Drop extra reference added by autogroup_create(): */
	autogroup_kref_put(ag);
}

/* Cannot be called under siglock. Currently has no users: */
void sched_autogroup_detach(struct task_struct *p)
{
	autogroup_move_group(p, &autogroup_default);
}

void sched_autogroup_fork(struct signal_struct *sig)
{
	sig->autogroup = autogroup_task_get(current);
}

void sched_autogroup_exit(struct signal_struct *sig)
{
	autogroup_kref_put(sig->autogroup);
}

static int __init setup_autogroup(char *str)
{
	sysctl_sched_autogroup_enabled = 0;

	return 1;
}

#ifdef CONFIG_PROC_FS

int proc_sched_autogroup_set_nice(struct task_struct *p, int nice)
{
	static unsigned long next = INITIAL_JIFFIES;
	struct autogroup *ag;
	unsigned long shares;
	int err, idx;

	if (nice < MIN_NICE || nice > MAX_NICE)
		return -EINVAL;

	err = security_task_setnice(current, nice);
	if (err)
		return err;

	if (nice < 0 && !can_nice(current, nice))
		return -EPERM;

	/* This is a heavy operation, taking global locks.. */
	if (!capable(CAP_SYS_ADMIN) && time_before(jiffies, next))
		return -EAGAIN;

	next = HZ / 10 + jiffies;
	ag = autogroup_task_get(p);

	idx = array_index_nospec(nice + 20, 40);
	shares = scale_load(sched_prio_to_weight[idx]);

	down_write(&ag->lock);
	err = sched_group_set_shares(ag->tg, shares);
	if (!err)
		ag->nice = nice;
	up_write(&ag->lock);

	autogroup_kref_put(ag);

	return err;
}

void proc_sched_autogroup_show_task(struct task_struct *p, struct seq_file *m)
{
	struct autogroup *ag = autogroup_task_get(p);

	if (!task_group_is_autogroup(ag->tg))
		goto out;

	down_read(&ag->lock);
	seq_printf(m, "/autogroup-%ld nice %d\n", ag->id, ag->nice);
	up_read(&ag->lock);

out:
	autogroup_kref_put(ag);
}
#endif /* CONFIG_PROC_FS */

int autogroup_path(struct task_group *tg, char *buf, int buflen)
{
	if (!task_group_is_autogroup(tg))
		return 0;

	return snprintf(buf, buflen, "%s-%ld", "/autogroup", tg->autogroup->id);
}

#endif /* !CONFIG_RUST_SCHED_AUTOGROUP_STATE */

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
extern int __init setup_autogroup(char *str);
#endif

__setup("noautogroup", setup_autogroup);

/* Export metadata remains in C so both implementations retain exact classes. */
EXPORT_SYMBOL(sched_autogroup_create_attach);
EXPORT_SYMBOL(sched_autogroup_detach);

#ifdef CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST

void sched_autogroup_test_set_enabled(bool enabled)
{
	WRITE_ONCE(sysctl_sched_autogroup_enabled, enabled ? 1 : 0);
}

struct task_group *
sched_autogroup_test_current_task_group(struct task_struct *task)
{
	return task_group(task);
}

struct task_group *sched_autogroup_test_root_task_group(void)
{
	return &root_task_group;
}

struct task_group *
sched_autogroup_test_signal_task_group(struct signal_struct *signal)
{
	return signal->autogroup ? signal->autogroup->tg : NULL;
}

#ifdef CONFIG_RUST_SCHED_AUTOGROUP_STATE
void sched_autogroup_test_reset_rate(void)
{
	autogroup_nice_next = jiffies;
}
#endif

#endif /* CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST */
