/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared creation state and helpers for the native Rust namei implementation.
 */

#ifndef _LINUX_NAMEI_CREATE_RUST_H
#define _LINUX_NAMEI_CREATE_RUST_H

#include <linux/filelock.h>
#include <linux/fs.h>
#include <linux/namei.h>

#ifdef CONFIG_RUST_NAMEI_CREATE

int rust_helper_namei_create_lookup_one(struct mnt_idmap *idmap,
					struct qstr *name,
					struct dentry *parent);
int rust_helper_namei_create_lookup_noperm(struct qstr *name,
					   struct dentry *parent);
int rust_helper_namei_create_lock_parent(struct dentry *parent, bool killable);
struct dentry *rust_helper_namei_create_lookup_child(struct dentry *parent,
						     struct qstr *name);
void rust_helper_namei_create_unlock_parent(struct dentry *parent);

struct inode *rust_helper_namei_create_inode(struct dentry *dentry);
struct inode *rust_helper_namei_create_parent_inode(struct dentry *dentry);
bool rust_helper_namei_create_is_dead(struct inode *dir);
bool rust_helper_namei_create_same_parent(struct dentry *parent,
					  struct dentry *child);
bool rust_helper_namei_create_is_hashed(struct dentry *dentry);
bool rust_helper_namei_create_is_positive(struct dentry *dentry);
struct dentry *rust_helper_namei_create_dget(struct dentry *dentry);

bool rust_helper_namei_create_has_create(struct inode *dir);
int rust_helper_namei_create_may_create(struct mnt_idmap *idmap,
					struct inode *dir,
					struct dentry *dentry);
umode_t rust_helper_namei_create_prepare_mode(struct mnt_idmap *idmap,
					      struct inode *dir, umode_t mode);
int rust_helper_namei_create_security(struct inode *dir, struct dentry *dentry,
				      umode_t mode);
int rust_helper_namei_create_break_deleg(struct inode *dir,
					 struct delegated_inode *delegated);
int rust_helper_namei_create_fs_create(struct mnt_idmap *idmap,
				       struct inode *dir, struct dentry *dentry,
				       umode_t mode);
void rust_helper_namei_create_fsnotify(struct inode *dir,
				       struct dentry *dentry);

#ifdef CONFIG_NAMEI_CREATE_KUNIT_TEST

#define RUST_NAMEI_CREATE_TEST_LOOKUP_PERMISSION 0
#define RUST_NAMEI_CREATE_TEST_PARENT_LOCK 1
#define RUST_NAMEI_CREATE_TEST_LOOKUP_CHILD 2
#define RUST_NAMEI_CREATE_TEST_DENTRY_STATE 3
#define RUST_NAMEI_CREATE_TEST_MAY_CREATE 4
#define RUST_NAMEI_CREATE_TEST_PREPARE_MODE 5
#define RUST_NAMEI_CREATE_TEST_SECURITY 6
#define RUST_NAMEI_CREATE_TEST_DELEGATION 7
#define RUST_NAMEI_CREATE_TEST_FS_CREATE 8
#define RUST_NAMEI_CREATE_TEST_NOTIFY 9
#define RUST_NAMEI_CREATE_TEST_STAGE_COUNT 10

void rust_namei_create_test_reset(void);
void rust_namei_create_test_fail_next(unsigned int stage);
int rust_namei_create_test_count(unsigned int stage);
int rust_namei_create_test_failure_count(void);

#endif /* CONFIG_NAMEI_CREATE_KUNIT_TEST */
#endif /* CONFIG_RUST_NAMEI_CREATE */

#endif /* _LINUX_NAMEI_CREATE_RUST_H */
