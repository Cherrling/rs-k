/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust file descriptor lookup and lightweight file state.
 */

#ifndef _LINUX_FD_FILE_RCU_RUST_H
#define _LINUX_FD_FILE_RCU_RUST_H

#include <linux/types.h>

struct fdtable;
struct file;
struct files_struct;

/*
 * Either a reference to struct file plus flags, or empty represented by zero.
 * The flags are stored in the low pointer bits.
 */
struct fd {
	unsigned long word;
};

#define FDPUT_FPUT 1
#define FDPUT_POS_UNLOCK 2

#define RUST_FD_FILE_RCU_TEST_FAIL_LOOKUP 1
#define RUST_FD_FILE_RCU_TEST_EVENT_FPUT 1
#define RUST_FD_FILE_RCU_TEST_EVENT_POS_UNLOCK 2

#ifdef CONFIG_RUST_FD_FILE_RCU_STATE

#ifndef MODULE

struct file *files_lookup_fd_raw(struct files_struct *files, unsigned int fd);
struct file *files_lookup_fd_locked(struct files_struct *files,
				    unsigned int fd);
bool close_on_exec(unsigned int fd, const struct files_struct *files);

bool fd_empty(struct fd fd);
struct fd BORROWED_FD(struct file *file);
struct fd CLONED_FD(struct file *file);
void fdput(struct fd fd);
void fdput_pos(struct fd fd);

#endif /* !MODULE */

struct fdtable *rust_helper_fd_file_rcu_raw_table(struct files_struct *files);
struct fdtable *
rust_helper_fd_file_rcu_checked_table(const struct files_struct *files);
unsigned int rust_helper_fd_file_rcu_max_fds(const struct fdtable *fdt);
unsigned long rust_helper_fd_file_rcu_nospec_mask(unsigned int fd,
						  unsigned int max_fds);
struct file *rust_helper_fd_file_rcu_entry_raw(const struct fdtable *fdt,
					       unsigned long index);
bool rust_helper_fd_file_rcu_test_bit(const unsigned long *bitmap,
				      unsigned int bit);
void rust_helper_fd_file_rcu_assert_locked(struct files_struct *files);
void rust_helper_fd_file_rcu_fput(struct file *file);
void rust_helper_fd_file_rcu_unlock_pos(struct file *file);

#ifdef CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST

bool rust_helper_fd_file_rcu_test_failure(unsigned int stage);
void rust_fd_file_rcu_test_fail_next(unsigned int stage);
void rust_fd_file_rcu_test_reset(void);
unsigned int rust_fd_file_rcu_test_failure_count(void);
unsigned int rust_fd_file_rcu_test_event_count(void);
unsigned int rust_fd_file_rcu_test_event(unsigned int index);
void rust_fd_file_rcu_record_event(unsigned int event);

#endif

#endif /* CONFIG_RUST_FD_FILE_RCU_STATE */

#endif /* _LINUX_FD_FILE_RCU_RUST_H */
