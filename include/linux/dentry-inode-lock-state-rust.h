/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust dentry and inode-lock state.
 */

#ifndef _LINUX_DENTRY_INODE_LOCK_STATE_RUST_H
#define _LINUX_DENTRY_INODE_LOCK_STATE_RUST_H

#include <linux/types.h>

struct dentry;
struct inode;

#define RUST_DENTRY_INODE_LOCK_TEST_FAIL_TRY 1

#ifdef CONFIG_RUST_DENTRY_INODE_LOCK_STATE

unsigned int rust_helper_dentry_inode_lock_flags(const struct dentry *dentry);
struct inode *
rust_helper_dentry_inode_lock_inode_rcu(const struct dentry *dentry);
void rust_helper_dentry_inode_lock_rwsem_down_write(struct inode *inode);
int rust_helper_dentry_inode_lock_rwsem_trylock(struct inode *inode);
void rust_helper_dentry_inode_lock_rwsem_up_write(struct inode *inode);
int rust_helper_dentry_inode_lock_rwsem_is_locked(struct inode *inode);

#ifdef CONFIG_DENTRY_INODE_LOCK_STATE_KUNIT_TEST

bool rust_helper_dentry_inode_lock_test_failure(unsigned int stage);
void rust_dentry_inode_lock_test_fail_next(unsigned int stage);
void rust_dentry_inode_lock_test_reset(void);
unsigned int rust_dentry_inode_lock_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_DENTRY_INODE_LOCK_STATE */

#endif /* _LINUX_DENTRY_INODE_LOCK_STATE_RUST_H */
