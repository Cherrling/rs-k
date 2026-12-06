// SPDX-License-Identifier: GPL-2.0

#include <linux/fd-file-rcu-rust.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/nospec.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>

__rust_helper struct fdtable *
rust_helper_fd_file_rcu_raw_table(struct files_struct *files)
{
	return rcu_dereference_raw(files->fdt);
}

__rust_helper struct fdtable *
rust_helper_fd_file_rcu_checked_table(const struct files_struct *files)
{
	return files_fdtable(files);
}

__rust_helper unsigned int
rust_helper_fd_file_rcu_max_fds(const struct fdtable *fdt)
{
	return fdt->max_fds;
}

__rust_helper unsigned long
rust_helper_fd_file_rcu_nospec_mask(unsigned int fd, unsigned int max_fds)
{
	return array_index_mask_nospec(fd, max_fds);
}

__rust_helper struct file *
rust_helper_fd_file_rcu_entry_raw(const struct fdtable *fdt,
				  unsigned long index)
{
	return rcu_dereference_raw(fdt->fd[index]);
}

__rust_helper bool rust_helper_fd_file_rcu_test_bit(const unsigned long *bitmap,
						    unsigned int bit)
{
	return test_bit(bit, bitmap);
}

__rust_helper void
rust_helper_fd_file_rcu_assert_locked(struct files_struct *files)
{
	RCU_LOCKDEP_WARN(!lockdep_is_held(&files->file_lock),
			 "suspicious rcu_dereference_check() usage");
}

#ifdef CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST
static struct task_struct *rust_fd_file_rcu_test_owner;
static unsigned int rust_fd_file_rcu_test_failures;
static unsigned int rust_fd_file_rcu_test_failure_count_value;
static unsigned int rust_fd_file_rcu_test_events[8];
static unsigned int rust_fd_file_rcu_test_event_count_value;

void rust_fd_file_rcu_record_event(unsigned int event)
{
	unsigned int index;

	if (READ_ONCE(rust_fd_file_rcu_test_owner) != current)
		return;

	index = READ_ONCE(rust_fd_file_rcu_test_event_count_value);
	if (index < ARRAY_SIZE(rust_fd_file_rcu_test_events))
		WRITE_ONCE(rust_fd_file_rcu_test_events[index], event);
	WRITE_ONCE(rust_fd_file_rcu_test_event_count_value, index + 1);
}
#endif

__rust_helper void rust_helper_fd_file_rcu_fput(struct file *file)
{
#ifdef CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST
	rust_fd_file_rcu_record_event(RUST_FD_FILE_RCU_TEST_EVENT_FPUT);
#endif
	fput(file);
}

__rust_helper void rust_helper_fd_file_rcu_unlock_pos(struct file *file)
{
#ifdef CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST
	rust_fd_file_rcu_record_event(RUST_FD_FILE_RCU_TEST_EVENT_POS_UNLOCK);
#endif
	__f_unlock_pos(file);
}

#ifdef CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST
bool rust_helper_fd_file_rcu_test_failure(unsigned int stage)
{
	if (READ_ONCE(rust_fd_file_rcu_test_owner) != current ||
	    READ_ONCE(rust_fd_file_rcu_test_failures) != stage)
		return false;

	WRITE_ONCE(rust_fd_file_rcu_test_failures, 0);
	rust_fd_file_rcu_test_failure_count_value++;
	return true;
}

void rust_fd_file_rcu_test_fail_next(unsigned int stage)
{
	WRITE_ONCE(rust_fd_file_rcu_test_failures, stage);
	WRITE_ONCE(rust_fd_file_rcu_test_owner, current);
}

void rust_fd_file_rcu_test_reset(void)
{
	rust_fd_file_rcu_test_failures = 0;
	rust_fd_file_rcu_test_failure_count_value = 0;
	rust_fd_file_rcu_test_event_count_value = 0;
	WRITE_ONCE(rust_fd_file_rcu_test_owner, current);
}

unsigned int rust_fd_file_rcu_test_failure_count(void)
{
	return rust_fd_file_rcu_test_failure_count_value;
}

unsigned int rust_fd_file_rcu_test_event_count(void)
{
	return READ_ONCE(rust_fd_file_rcu_test_event_count_value);
}

unsigned int rust_fd_file_rcu_test_event(unsigned int index)
{
	if (index >= ARRAY_SIZE(rust_fd_file_rcu_test_events))
		return 0;

	return READ_ONCE(rust_fd_file_rcu_test_events[index]);
}
#endif
