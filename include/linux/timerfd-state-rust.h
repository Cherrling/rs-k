/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TIMERFD_STATE_RUST_H
#define _LINUX_TIMERFD_STATE_RUST_H

#include <linux/ktime.h>
#include <linux/time64.h>
#include <linux/types.h>

struct fd;
struct file;
struct inode;
struct iov_iter;
struct itimerspec64;
struct kiocb;
struct poll_table_struct;
struct timerfd_ctx;

#ifdef CONFIG_RUST_TIMERFD_STATE

void timerfd_triggered(struct timerfd_ctx *ctx);
void timerfd_setup_cancel(struct timerfd_ctx *ctx, int flags);
bool timerfd_canceled(struct timerfd_ctx *ctx);
ktime_t timerfd_get_remaining(struct timerfd_ctx *ctx);
u64 timerfd_restart(struct timerfd_ctx *ctx);
int timerfd_setup(struct timerfd_ctx *ctx, int flags,
		  const struct itimerspec64 *ktmr);
int timerfd_release(struct inode *inode, struct file *file);
__poll_t timerfd_poll(struct file *file, struct poll_table_struct *wait);
ssize_t timerfd_read_iter(struct kiocb *iocb, struct iov_iter *to);
long rust_timerfd_create(int clockid, int flags);
long rust_timerfd_settime(int ufd, int flags, const void __user *utmr,
			  void __user *otmr);
long rust_timerfd_gettime(int ufd, void __user *otmr);
int do_timerfd_settime(int ufd, int flags, const struct itimerspec64 *new,
		       struct itimerspec64 *old);
int do_timerfd_gettime(int ufd, struct itimerspec64 *t);

struct file *rust_helper_timerfd_fdget(unsigned int ufd, struct fd *out);
void rust_helper_timerfd_fdput(struct fd *out);
bool rust_helper_timerfd_file_is_ctx(struct file *file);
struct timerfd_ctx *rust_helper_timerfd_file_ctx(struct file *file);
unsigned int rust_helper_timerfd_file_flags(struct file *file);
unsigned int rust_helper_timerfd_iocb_flags(struct kiocb *iocb);
size_t rust_helper_timerfd_iter_count(struct iov_iter *iter);
size_t rust_helper_timerfd_copy_to_iter(const void *src, size_t size,
					struct iov_iter *iter);
bool rust_helper_timerfd_itimer_valid(const struct itimerspec64 *ktmr);
int rust_helper_timerfd_get_itimerspec64(struct itimerspec64 *dst,
					 const void __user *src);
int rust_helper_timerfd_put_itimerspec64(const struct itimerspec64 *src,
					 void __user *dst);
ktime_t rust_helper_timerfd_timespec_to_ktime(const struct timespec64 *ts);
void rust_helper_timerfd_ktime_to_timespec(struct timespec64 *ts,
					   ktime_t value);
ktime_t rust_helper_timerfd_mono_to_real(void);
ktime_t rust_helper_timerfd_timens_to_host(int clockid, ktime_t value);

int rust_helper_timerfd_create_install(int clockid, unsigned int flags);
void rust_helper_timerfd_lock(struct timerfd_ctx *ctx, unsigned long *flags);
void rust_helper_timerfd_unlock(struct timerfd_ctx *ctx, unsigned long flags);
void rust_helper_timerfd_assert_locked(struct timerfd_ctx *ctx);
int rust_helper_timerfd_wait_locked(struct timerfd_ctx *ctx);
void rust_helper_timerfd_poll_wait(struct file *file, struct timerfd_ctx *ctx,
				   struct poll_table_struct *wait);
void rust_helper_timerfd_wake_locked(struct timerfd_ctx *ctx);

int rust_helper_timerfd_clockid(struct timerfd_ctx *ctx);
bool rust_helper_timerfd_is_alarm(struct timerfd_ctx *ctx);
u64 rust_helper_timerfd_ticks(struct timerfd_ctx *ctx);
void rust_helper_timerfd_set_ticks(struct timerfd_ctx *ctx, u64 ticks);
u16 rust_helper_timerfd_expired(struct timerfd_ctx *ctx);
void rust_helper_timerfd_set_expired(struct timerfd_ctx *ctx, u16 expired);
ktime_t rust_helper_timerfd_interval(struct timerfd_ctx *ctx);
void rust_helper_timerfd_set_interval(struct timerfd_ctx *ctx, ktime_t value);
ktime_t rust_helper_timerfd_moffs(struct timerfd_ctx *ctx);
void rust_helper_timerfd_set_moffs(struct timerfd_ctx *ctx, ktime_t value);
void rust_helper_timerfd_set_settime_flags(struct timerfd_ctx *ctx, u16 flags);
bool rust_helper_timerfd_might_cancel(struct timerfd_ctx *ctx);
void rust_helper_timerfd_update_cancel(struct timerfd_ctx *ctx, bool cancel);

void rust_helper_timerfd_timer_init(struct timerfd_ctx *ctx, bool relative);
bool rust_helper_timerfd_timer_start(struct timerfd_ctx *ctx, ktime_t expires,
				     bool relative);
int rust_helper_timerfd_timer_try_cancel(struct timerfd_ctx *ctx);
void rust_helper_timerfd_timer_cancel_wait(struct timerfd_ctx *ctx);
void rust_helper_timerfd_timer_cancel(struct timerfd_ctx *ctx);
u64 rust_helper_timerfd_timer_forward(struct timerfd_ctx *ctx,
				      ktime_t interval);
ktime_t rust_helper_timerfd_timer_remaining(struct timerfd_ctx *ctx);
ktime_t rust_helper_timerfd_timer_expires(struct timerfd_ctx *ctx);
void rust_helper_timerfd_free(struct timerfd_ctx *ctx);

#ifdef CONFIG_TIMERFD_STATE_KUNIT_TEST

#define RUST_TIMERFD_STAGE_CREATE 0
#define RUST_TIMERFD_STAGE_CANCEL 1
#define RUST_TIMERFD_STAGE_TRIGGER 2
#define RUST_TIMERFD_STAGE_REMAINING 3
#define RUST_TIMERFD_STAGE_RESTART 4
#define RUST_TIMERFD_STAGE_SETUP 5
#define RUST_TIMERFD_STAGE_RELEASE 6
#define RUST_TIMERFD_STAGE_POLL 7
#define RUST_TIMERFD_STAGE_READ 8
#define RUST_TIMERFD_STAGE_SETTIME 9
#define RUST_TIMERFD_STAGE_GETTIME 10
#define RUST_TIMERFD_STAGE_COUNT 11

struct rust_timerfd_cancel_result {
	bool canceled;
	ktime_t moffs;
};

struct rust_timerfd_read_result {
	s64 ret;
	u64 ticks;
	u16 expired;
	bool restart;
};

void rust_timerfd_state_test_reset(void);
u32 rust_timerfd_state_test_count(u32 stage);
u32 rust_timerfd_state_test_failure_count(void);
void rust_timerfd_state_test_fail_next(u32 stage);
int rust_timerfd_state_test_create(int clockid, unsigned int flags,
				   bool wake_alarm);
bool rust_timerfd_state_test_cancel(int clockid, unsigned int flags);
u64 rust_timerfd_state_test_trigger(u64 ticks);
struct rust_timerfd_cancel_result
rust_timerfd_state_test_cancel_state(bool might_cancel, ktime_t moffs,
				     ktime_t now);
struct rust_timerfd_read_result
rust_timerfd_state_test_read(size_t count, bool nonblock, u64 ticks,
			     u16 expired, ktime_t interval);
void rust_timerfd_state_test_observe_all(void);

#endif /* CONFIG_TIMERFD_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_TIMERFD_STATE */

#ifdef CONFIG_TIMERFD_STATE_KUNIT_TEST
long timerfd_state_test_create(int clockid, int flags);
int timerfd_state_test_settime(int ufd, int flags,
			       const struct itimerspec64 *new,
			       struct itimerspec64 *old);
int timerfd_state_test_gettime(int ufd, struct itimerspec64 *value);
int timerfd_state_test_timer_clockid(int ufd);
long timerfd_test_settime_user(int ufd, int flags, const void __user *utmr,
			       void __user *otmr);
long timerfd_test_gettime_user(int ufd, void __user *otmr);
#endif

#endif /* _LINUX_TIMERFD_STATE_RUST_H */
