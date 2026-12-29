/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_POSIX_CLOCK_STATE_RUST_H
#define _LINUX_POSIX_CLOCK_STATE_RUST_H

#include <linux/posix-clock.h>
#include <linux/time64.h>
#include <linux/types.h>

struct file;
struct file_operations;
struct inode;
struct k_clock;

#ifdef CONFIG_RUST_POSIX_CLOCK_STATE

ssize_t posix_clock_read(struct file *fp, char __user *buf, size_t count,
			 loff_t *ppos);
__poll_t posix_clock_poll(struct file *fp, poll_table *wait);
long posix_clock_ioctl(struct file *fp, unsigned int cmd, unsigned long arg);
int posix_clock_open(struct inode *inode, struct file *fp);
int posix_clock_release(struct inode *inode, struct file *fp);

int pc_clock_adjtime(clockid_t id, struct __kernel_timex *tx);
int pc_clock_gettime(clockid_t id, struct timespec64 *ts);
int pc_clock_getres(clockid_t id, struct timespec64 *ts);
int pc_clock_settime(clockid_t id, const struct timespec64 *ts);

#define RUST_POSIX_CLOCK_STAGE_REGISTER_ENTRY 0U
#define RUST_POSIX_CLOCK_STAGE_REGISTER_INIT 1U
#define RUST_POSIX_CLOCK_STAGE_REGISTER_ADD 2U
#define RUST_POSIX_CLOCK_STAGE_REGISTER_PUBLISHED 3U
#define RUST_POSIX_CLOCK_STAGE_REGISTER_FAILURE 4U
#define RUST_POSIX_CLOCK_STAGE_UNREGISTER_ENTRY 5U
#define RUST_POSIX_CLOCK_STAGE_UNREGISTER_REMOVED 6U
#define RUST_POSIX_CLOCK_STAGE_UNREGISTER_ZOMBIE 7U
#define RUST_POSIX_CLOCK_STAGE_UNREGISTER_RELEASED 8U
#define RUST_POSIX_CLOCK_STAGE_OPEN_ENTRY 9U
#define RUST_POSIX_CLOCK_STAGE_OPEN_GUARD_ACQUIRED 10U
#define RUST_POSIX_CLOCK_STAGE_OPEN_ZOMBIE_REJECTED 11U
#define RUST_POSIX_CLOCK_STAGE_OPEN_ALLOCATED 12U
#define RUST_POSIX_CLOCK_STAGE_OPEN_CALLBACK 13U
#define RUST_POSIX_CLOCK_STAGE_OPEN_CALLBACK_FAILURE 14U
#define RUST_POSIX_CLOCK_STAGE_OPEN_DEVICE_REF 15U
#define RUST_POSIX_CLOCK_STAGE_OPEN_ROLLBACK_DEVICE_REF 16U
#define RUST_POSIX_CLOCK_STAGE_OPEN_PUBLISHED 17U
#define RUST_POSIX_CLOCK_STAGE_FILE_ENTRY 18U
#define RUST_POSIX_CLOCK_STAGE_FILE_GUARD_ACQUIRED 19U
#define RUST_POSIX_CLOCK_STAGE_FILE_GUARD_REJECTED 20U
#define RUST_POSIX_CLOCK_STAGE_FILE_CALLBACK 21U
#define RUST_POSIX_CLOCK_STAGE_FILE_GUARD_RELEASED 22U
#define RUST_POSIX_CLOCK_STAGE_RELEASE_ENTRY 23U
#define RUST_POSIX_CLOCK_STAGE_RELEASE_CALLBACK 24U
#define RUST_POSIX_CLOCK_STAGE_RELEASE_DEVICE_PUT 25U
#define RUST_POSIX_CLOCK_STAGE_RELEASE_FREED 26U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_ENTRY 27U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_FILE_REF 28U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_CLOCK_GUARD 29U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_CALLBACK 30U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_GUARD_RELEASED 31U
#define RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_FILE_RELEASED 32U
#define RUST_POSIX_CLOCK_STAGE_FAILURE_INJECTED 33U
#define RUST_POSIX_CLOCK_STAGE_COUNT 34U

#define RUST_POSIX_CLOCK_FAILURE_REGISTER_ADD 0U
#define RUST_POSIX_CLOCK_FAILURE_OPEN_ALLOC 1U
#define RUST_POSIX_CLOCK_FAILURE_OPEN_DEVICE_REF 2U
#define RUST_POSIX_CLOCK_FAILURE_OPEN_PUBLISH 3U
#define RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_LOOKUP 4U
#define RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_CALLBACK 5U

void rust_helper_posix_clock_rwsem_init(struct posix_clock *clk);
void rust_helper_posix_clock_cdev_init(struct posix_clock *clk);
int rust_helper_posix_clock_device_add(struct posix_clock *clk,
				       struct device *dev);
void rust_helper_posix_clock_device_del(struct posix_clock *clk);
void rust_helper_posix_clock_report_add_failure(struct device *dev);

void rust_helper_posix_clock_rwsem_down_read(struct posix_clock *clk);
void rust_helper_posix_clock_rwsem_up_read(struct posix_clock *clk);
void rust_helper_posix_clock_rwsem_down_write(struct posix_clock *clk);
void rust_helper_posix_clock_rwsem_up_write(struct posix_clock *clk);

struct posix_clock *rust_helper_posix_clock_from_inode(struct inode *inode);
struct posix_clock_context *rust_helper_posix_clock_alloc_context(void);
void rust_helper_posix_clock_free_context(struct posix_clock_context *context);
void rust_helper_posix_clock_device_get(struct device *dev);
void rust_helper_posix_clock_device_put(struct device *dev);
struct file *rust_helper_posix_clock_get_file(clockid_t id);
void rust_helper_posix_clock_file_put(struct file *file);
bool rust_helper_posix_clock_is_clock_file(const struct file *file);
bool rust_helper_posix_clock_timespec_valid(const struct timespec64 *ts);

int rust_helper_posix_clock_invoke_open(struct posix_clock_context *context,
					fmode_t mode);
int rust_helper_posix_clock_invoke_release(struct posix_clock_context *context);
ssize_t rust_helper_posix_clock_invoke_read(struct posix_clock_context *context,
					    uint flags, char __user *buf,
					    size_t count);
__poll_t
rust_helper_posix_clock_invoke_poll(struct posix_clock_context *context,
				    struct file *file, poll_table *wait);
long rust_helper_posix_clock_invoke_ioctl(struct posix_clock_context *context,
					  unsigned int cmd, unsigned long arg);
int rust_helper_posix_clock_invoke_adjtime(struct posix_clock *clk,
					   struct __kernel_timex *tx);
int rust_helper_posix_clock_invoke_gettime(struct posix_clock *clk,
					   struct timespec64 *ts);
int rust_helper_posix_clock_invoke_getres(struct posix_clock *clk,
					  struct timespec64 *ts);
int rust_helper_posix_clock_invoke_settime(struct posix_clock *clk,
					   const struct timespec64 *ts);

#endif /* CONFIG_RUST_POSIX_CLOCK_STATE */

#if defined(CONFIG_RUST_POSIX_CLOCK_STATE) && \
	defined(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)

void rust_posix_clock_state_test_reset(void);
unsigned int rust_posix_clock_state_test_count(unsigned int stage);
unsigned int rust_posix_clock_state_test_failure_count(void);
void rust_posix_clock_state_test_fail_next(unsigned int failure);

#endif

#ifdef CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST

const struct file_operations *posix_clock_state_test_fops(void);
int posix_clock_state_test_adjtime(clockid_t id, struct __kernel_timex *tx);
int posix_clock_state_test_gettime(clockid_t id, struct timespec64 *ts);
int posix_clock_state_test_getres(clockid_t id, struct timespec64 *ts);
int posix_clock_state_test_settime(clockid_t id, const struct timespec64 *ts);

#endif

#endif /* _LINUX_POSIX_CLOCK_STATE_RUST_H */
