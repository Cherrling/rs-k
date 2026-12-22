/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_POLL_SELECT_STATE_RUST_H
#define _LINUX_POLL_SELECT_STATE_RUST_H

#include <linux/compat.h>
#include <linux/key.h>
#include <linux/ktime.h>
#include <linux/personality.h>
#include <linux/poll.h>
#include <linux/restart_block.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/time64.h>

struct poll_table_page {
	struct poll_table_page *next;
	struct poll_table_entry *entry;
	struct poll_table_entry entries[];
};

struct poll_list {
	struct poll_list *next;
	unsigned int len;
	struct pollfd entries[] __counted_by(len);
};

struct poll_select_fd_set {
	unsigned long *in;
	unsigned long *out;
	unsigned long *ex;
	unsigned long *res_in;
	unsigned long *res_out;
	unsigned long *res_ex;
};

enum poll_select_time_type {
	PT_TIMEVAL = 0,
	PT_OLD_TIMEVAL = 1,
	PT_TIMESPEC = 2,
	PT_OLD_TIMESPEC = 3,
};

#ifdef CONFIG_RUST_POLL_SELECT_STATE

struct task_struct *rust_helper_poll_select_current_task(void);
int rust_helper_poll_select_current_nice(void);
u64 rust_helper_poll_select_timer_slack(void);
bool rust_helper_poll_select_sticky_timeouts(void);
void rust_helper_poll_select_ktime_get_ts(struct timespec64 *to);
bool rust_helper_poll_select_timespec_valid(const struct timespec64 *ts);
struct timespec64
rust_helper_poll_select_timespec_sub(const struct timespec64 *lhs,
				     const struct timespec64 *rhs);
struct timespec64
rust_helper_poll_select_timespec_add_safe(const struct timespec64 *lhs,
					  const struct timespec64 *rhs);
ktime_t rust_helper_poll_select_timespec_to_ktime(const struct timespec64 *ts);
bool rust_helper_poll_select_signal_pending(void);
void rust_helper_poll_select_cond_resched(void);
bool rust_helper_poll_select_need_resched(void);
void rust_helper_poll_select_set_current_state(long state);
void rust_helper_poll_select_reset_current_state(long state);
int rust_helper_poll_select_schedule_hrtimeout(ktime_t *expires,
					       unsigned long slack,
					       enum hrtimer_mode mode);
void rust_helper_poll_select_store_triggered(struct poll_wqueues *pwq,
					     int value);
void rust_helper_poll_select_mark_triggered(struct poll_wqueues *pwq);
void rust_helper_poll_select_restore_sigmask(bool interrupted);

void rust_helper_poll_select_init_wait(struct poll_table_entry *entry,
				       wait_queue_func_t func, void *private);
int rust_helper_poll_select_default_wake(struct task_struct *task,
					 unsigned int mode, int sync,
					 void *key);
void rust_helper_poll_select_add_wait(struct wait_queue_head *wq_head,
				      struct wait_queue_entry *entry);
void rust_helper_poll_select_remove_wait(struct wait_queue_head *wq_head,
					 struct wait_queue_entry *entry);
struct file *rust_helper_poll_select_get_file(struct file *file);
void rust_helper_poll_select_put_file(struct file *file);
void *rust_helper_poll_select_alloc_page(void);
void rust_helper_poll_select_free_page(void *page);

void rust_helper_poll_select_rcu_read_lock(void);
void rust_helper_poll_select_rcu_read_unlock(void);
unsigned int rust_helper_poll_select_max_fds(void);
unsigned long *rust_helper_poll_select_open_fds_at(unsigned long word);
__poll_t rust_helper_poll_select_poll_fd(int fd, poll_table *wait);
bool rust_helper_poll_select_net_busy_loop_on(void);
unsigned long rust_helper_poll_select_busy_loop_time(void);
bool rust_helper_poll_select_busy_loop_timeout(unsigned long start);

unsigned long rust_helper_poll_select_copy_from_user(void *to,
						     const void __user *from,
						     unsigned long len);
unsigned long rust_helper_poll_select_copy_to_user_no_fault(void __user *to,
							    const void *from,
							    unsigned long len);
void *rust_helper_poll_select_alloc_bits(unsigned long size);
void rust_helper_poll_select_free_bits(void *bits);
void *rust_helper_poll_select_alloc_compat_bits(unsigned long count,
						unsigned long size);
#ifdef CONFIG_COMPAT
int rust_helper_poll_select_compat_get_fd_set(unsigned long nr,
					      compat_ulong_t __user *user,
					      unsigned long *kernel);
int rust_helper_poll_select_compat_put_fd_set(unsigned long nr,
					      compat_ulong_t __user *user,
					      unsigned long *kernel);
#endif

int rust_helper_poll_select_get_timeval(struct __kernel_old_timeval *tv,
					const void __user *user);
int rust_helper_poll_select_get_old_timeval(struct old_timeval32 *tv,
					    const void __user *user);
int rust_helper_poll_select_get_timespec(struct timespec64 *ts,
					 const void __user *user);
int rust_helper_poll_select_get_old_timespec(struct timespec64 *ts,
					     const void __user *user);
int rust_helper_poll_select_put_timeval(void __user *user,
					const struct timespec64 *ts);
int rust_helper_poll_select_put_old_timeval(void __user *user,
					    const struct timespec64 *ts);
int rust_helper_poll_select_put_timespec(void __user *user,
					 const struct timespec64 *ts);
int rust_helper_poll_select_put_old_timespec(void __user *user,
					     const struct timespec64 *ts);
int rust_helper_poll_select_set_user_sigmask(const sigset_t __user *mask,
					     size_t size);
#ifdef CONFIG_COMPAT
/* clang-format off */
int
rust_helper_poll_select_set_compat_sigmask(const compat_sigset_t __user *mask,
					   compat_size_t size);
/* clang-format on */
#endif

unsigned long rust_helper_poll_select_nofile_rlimit(void);
struct poll_list *rust_helper_poll_select_alloc_poll_list(unsigned int len);
void rust_helper_poll_select_free_poll_list(struct poll_list *list);
unsigned long
rust_helper_poll_select_copy_pollfds(struct pollfd *to,
				     const struct pollfd __user *from,
				     unsigned int count);
int rust_helper_poll_select_put_pollfds(struct pollfd __user *to,
					const struct poll_list *list,
					unsigned int count);
u16 rust_helper_poll_select_mangle(__poll_t mask);
__poll_t rust_helper_poll_select_demangle(u16 mask);

struct restart_block *rust_helper_poll_select_restart_block(void);
long rust_helper_poll_select_set_restart_fn(struct restart_block *restart_block,
					    long (*fn)(struct restart_block *));

int rust_poll_select_do_select(int n, struct poll_select_fd_set *fds,
			       struct timespec64 *end_time);
int rust_poll_select_do_poll(struct poll_list *list,
			     struct timespec64 *end_time);
int rust_poll_select_do_sys_poll(struct pollfd __user *ufds, unsigned int nfds,
				 struct timespec64 *end_time);
long rust_poll_select_do_restart_poll(struct restart_block *restart_block);
long rust_poll_select_kern_select(int n, fd_set __user *inp,
				  fd_set __user *outp, fd_set __user *exp,
				  struct __kernel_old_timeval __user *tvp);
long rust_poll_select_pselect(int n, fd_set __user *inp, fd_set __user *outp,
			      fd_set __user *exp, const void __user *tsp,
			      const sigset_t __user *sigmask, size_t sigsetsize,
			      enum poll_select_time_type type);
long rust_poll_select_poll(struct pollfd __user *ufds, unsigned int nfds,
			   int timeout_msecs);
long rust_poll_select_ppoll(struct pollfd __user *ufds, unsigned int nfds,
			    const void __user *tsp,
			    const sigset_t __user *sigmask, size_t sigsetsize,
			    enum poll_select_time_type type);
#ifdef CONFIG_COMPAT
long rust_poll_select_compat_select(int n, compat_ulong_t __user *inp,
				    compat_ulong_t __user *outp,
				    compat_ulong_t __user *exp,
				    const void __user *tvp);
long rust_poll_select_compat_pselect(int n, compat_ulong_t __user *inp,
				     compat_ulong_t __user *outp,
				     compat_ulong_t __user *exp,
				     const void __user *tsp,
				     const compat_sigset_t __user *sigmask,
				     compat_size_t sigsetsize,
				     enum poll_select_time_type type);
long rust_poll_select_compat_ppoll(struct pollfd __user *ufds,
				   unsigned int nfds, const void __user *tsp,
				   const compat_sigset_t __user *sigmask,
				   compat_size_t sigsetsize,
				   enum poll_select_time_type type);
#endif

#endif /* CONFIG_RUST_POLL_SELECT_STATE */

#ifdef CONFIG_POLL_SELECT_STATE_KUNIT_TEST
int poll_select_kunit_do_select(int n, struct poll_select_fd_set *fds,
				struct timespec64 *end_time);
int poll_select_kunit_do_poll(struct poll_list *list,
			      struct timespec64 *end_time);
int poll_select_kunit_do_sys_poll(struct pollfd __user *ufds, unsigned int nfds,
				  struct timespec64 *end_time);
long poll_select_kunit_restart_poll(struct restart_block *restart_block);
#ifdef CONFIG_COMPAT
long poll_select_kunit_compat_select(int n, compat_ulong_t __user *inp,
				     compat_ulong_t __user *outp,
				     compat_ulong_t __user *exp,
				     const void __user *tvp);
long poll_select_kunit_compat_pselect(int n, compat_ulong_t __user *inp,
				      compat_ulong_t __user *outp,
				      compat_ulong_t __user *exp,
				      const void __user *tsp,
				      const void __user *sig,
				      enum poll_select_time_type type);
#endif
#endif

#ifdef CONFIG_RUST_POLL_SELECT_STATE
#ifdef CONFIG_POLL_SELECT_STATE_KUNIT_TEST
#define RUST_POLL_SELECT_TEST_STAGE_ENTRY 0
#define RUST_POLL_SELECT_TEST_STAGE_PROGRESS 1
#define RUST_POLL_SELECT_TEST_STAGE_ROLLBACK 2
#define RUST_POLL_SELECT_TEST_STAGE_COMPLETE 3
#define RUST_POLL_SELECT_TEST_STAGE_COUNT 4

#define RUST_POLL_SELECT_TEST_ENTRY_ACCURACY 1
#define RUST_POLL_SELECT_TEST_ENTRY_INIT 2
#define RUST_POLL_SELECT_TEST_ENTRY_FREE 3
#define RUST_POLL_SELECT_TEST_ENTRY_TIMEOUT 4
#define RUST_POLL_SELECT_TEST_ENTRY_SELECT 5
#define RUST_POLL_SELECT_TEST_ENTRY_COUNT 5

#define RUST_POLL_SELECT_TEST_TRACE_TIME 1
#define RUST_POLL_SELECT_TEST_TRACE_WAIT_ALLOC 2
#define RUST_POLL_SELECT_TEST_TRACE_WAIT_FILE 3
#define RUST_POLL_SELECT_TEST_TRACE_WAIT_ADD 4
#define RUST_POLL_SELECT_TEST_TRACE_WAIT_REMOVE 5
#define RUST_POLL_SELECT_TEST_TRACE_PAGE_FREE 6
#define RUST_POLL_SELECT_TEST_TRACE_SELECT_INIT 7
#define RUST_POLL_SELECT_TEST_TRACE_SELECT_POLL 8
#define RUST_POLL_SELECT_TEST_TRACE_WAIT_WAKE 9
#define RUST_POLL_SELECT_TEST_TRACE_SELECT_FREE 10
#define RUST_POLL_SELECT_TEST_TRACE_TIMEOUT 11
#define RUST_POLL_SELECT_TEST_TRACE_FINISH 12

void rust_poll_select_test_reset(void);
void rust_poll_select_test_scope(bool isolated);
void rust_poll_select_test_capture(bool active);
void rust_poll_select_test_fail_next(u32 entry, u32 stage);
u32 rust_poll_select_test_failure_count(void);
u32 rust_poll_select_test_count(u32 entry, u32 stage);
u32 rust_poll_select_test_trace_count(void);
u32 rust_poll_select_test_trace_at(u32 index);
#endif
#endif /* CONFIG_RUST_POLL_SELECT_STATE */

#endif /* _LINUX_POLL_SELECT_STATE_RUST_H */
