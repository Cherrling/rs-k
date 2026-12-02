/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared removal state and helpers for the native Rust namei implementation.
 */

#ifndef _LINUX_NAMEI_REMOVE_RUST_H
#define _LINUX_NAMEI_REMOVE_RUST_H

#include <linux/filelock.h>
#include <linux/fs.h>
#include <linux/namei.h>

#ifdef CONFIG_RUST_NAMEI_REMOVE

int rust_helper_namei_remove_lookup_one(struct mnt_idmap *idmap,
					struct qstr *name,
					struct dentry *parent);
int rust_helper_namei_remove_lookup_noperm(struct qstr *name,
					   struct dentry *parent);
int rust_helper_namei_remove_lock_parent(struct dentry *parent, bool killable);
struct dentry *rust_helper_namei_remove_lookup_child(struct dentry *parent,
						     struct qstr *name);
void rust_helper_namei_remove_unlock_parent(struct dentry *parent);

struct inode *rust_helper_namei_remove_parent_inode(struct dentry *dentry);
struct inode *rust_helper_namei_remove_inode(struct dentry *dentry);
bool rust_helper_namei_remove_is_dead(struct inode *dir);
bool rust_helper_namei_remove_same_parent(struct dentry *parent,
					  struct dentry *child);
bool rust_helper_namei_remove_is_hashed(struct dentry *dentry);
bool rust_helper_namei_remove_is_negative(struct dentry *dentry);
struct dentry *rust_helper_namei_remove_dget(struct dentry *dentry);

int rust_helper_namei_remove_may_delete(struct mnt_idmap *idmap,
					struct inode *dir,
					struct dentry *dentry);
bool rust_helper_namei_remove_has_unlink(struct inode *dir);
void rust_helper_namei_remove_lock_target(struct inode *target);
void rust_helper_namei_remove_unlock_target(struct inode *target);
bool rust_helper_namei_remove_is_swapfile(struct inode *target);
bool rust_helper_namei_remove_is_mountpoint(struct dentry *dentry);
int rust_helper_namei_remove_security(struct inode *dir, struct dentry *dentry);
int rust_helper_namei_remove_parent_deleg(struct inode *dir,
					  struct delegated_inode *delegated);
int rust_helper_namei_remove_target_deleg(struct inode *target,
					  struct delegated_inode *delegated);
int rust_helper_namei_remove_fs_unlink(struct inode *dir,
				       struct dentry *dentry);
void rust_helper_namei_remove_detach_mounts(struct dentry *dentry);
bool rust_helper_namei_remove_is_nfsfs_renamed(struct dentry *dentry);
void rust_helper_namei_remove_fsnotify_unlink(struct inode *dir,
					      struct dentry *dentry);
void rust_helper_namei_remove_fsnotify_link_count(struct inode *target);
void rust_helper_namei_remove_delete_notify(struct inode *dir,
					    struct dentry *dentry);

#ifdef CONFIG_NAMEI_REMOVE_KUNIT_TEST

#define RUST_NAMEI_REMOVE_TEST_LOOKUP_PERMISSION 0
#define RUST_NAMEI_REMOVE_TEST_PARENT_LOCK 1
#define RUST_NAMEI_REMOVE_TEST_LOOKUP_CHILD 2
#define RUST_NAMEI_REMOVE_TEST_DENTRY_STATE 3
#define RUST_NAMEI_REMOVE_TEST_MAY_DELETE 4
#define RUST_NAMEI_REMOVE_TEST_CALLBACK_CHECK 5
#define RUST_NAMEI_REMOVE_TEST_TARGET_LOCK 6
#define RUST_NAMEI_REMOVE_TEST_SWAPFILE 7
#define RUST_NAMEI_REMOVE_TEST_MOUNTPOINT 8
#define RUST_NAMEI_REMOVE_TEST_SECURITY 9
#define RUST_NAMEI_REMOVE_TEST_PARENT_DELEGATION 10
#define RUST_NAMEI_REMOVE_TEST_TARGET_DELEGATION 11
#define RUST_NAMEI_REMOVE_TEST_FS_UNLINK 12
#define RUST_NAMEI_REMOVE_TEST_DETACH 13
#define RUST_NAMEI_REMOVE_TEST_NOTIFY 14
#define RUST_NAMEI_REMOVE_TEST_STAGE_COUNT 15

void rust_namei_remove_test_reset(void);
void rust_namei_remove_test_fail_next(unsigned int stage);
int rust_namei_remove_test_count(unsigned int stage);
int rust_namei_remove_test_failure_count(void);

#endif /* CONFIG_NAMEI_REMOVE_KUNIT_TEST */
#endif /* CONFIG_RUST_NAMEI_REMOVE */

#endif /* _LINUX_NAMEI_REMOVE_RUST_H */
