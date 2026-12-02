/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared rename state and helpers for the native Rust namei implementation.
 */

#ifndef _LINUX_NAMEI_RENAME_RUST_H
#define _LINUX_NAMEI_RENAME_RUST_H

#include <linux/dcache.h>
#include <linux/filelock.h>
#include <linux/fs.h>
#include <linux/namei.h>

#ifdef CONFIG_RUST_NAMEI_RENAME

int rust_namei_rename_start_no_permission(struct renamedata *rd,
					  int lookup_flags,
					  struct qstr *old_last,
					  struct qstr *new_last);
int rust_helper_namei_rename_lookup_create(void);
int rust_helper_namei_rename_lookup_excl_flag(void);
int rust_helper_namei_rename_lookup_target(void);
int rust_helper_namei_rename_lookup(struct mnt_idmap *idmap, struct qstr *name,
				    struct dentry *parent);
struct dentry *rust_helper_namei_rename_lookup_excl(struct qstr *name,
						    struct dentry *parent,
						    int flags);
struct dentry *rust_helper_namei_rename_lock(struct dentry *old_parent,
					     struct dentry *new_parent);
struct dentry *rust_helper_namei_rename_lock_child(struct dentry *old_dentry,
						   struct dentry *new_parent);
void rust_helper_namei_rename_unlock(struct dentry *old_parent,
				     struct dentry *new_parent);

struct mnt_idmap *rust_helper_namei_rename_idmap(struct renamedata *rd);
struct dentry *rust_helper_namei_rename_old_parent(struct renamedata *rd);
struct dentry *rust_helper_namei_rename_old_dentry(struct renamedata *rd);
struct dentry *rust_helper_namei_rename_new_parent(struct renamedata *rd);
struct dentry *rust_helper_namei_rename_new_dentry(struct renamedata *rd);
struct delegated_inode *
rust_helper_namei_rename_delegated(struct renamedata *rd);
unsigned int rust_helper_namei_rename_flags(struct renamedata *rd);
void rust_helper_namei_rename_set_old_dentry(struct renamedata *rd,
					     struct dentry *dentry);
void rust_helper_namei_rename_set_new_dentry(struct renamedata *rd,
					     struct dentry *dentry);
void rust_helper_namei_rename_set_old_parent(struct renamedata *rd,
					     struct dentry *dentry);

struct inode *rust_helper_namei_rename_dentry_inode(struct dentry *dentry);
struct inode *rust_helper_namei_rename_parent_inode(struct dentry *dentry);
struct dentry *rust_helper_namei_rename_parent_of(struct dentry *dentry);
bool rust_helper_namei_rename_is_dir(struct dentry *dentry);
bool rust_helper_namei_rename_is_positive(struct dentry *dentry);
bool rust_helper_namei_rename_is_unhashed(struct dentry *dentry);
bool rust_helper_namei_rename_same_parent(struct dentry *parent,
					  struct dentry *dentry);
struct dentry *rust_helper_namei_rename_dget(struct dentry *dentry);
void rust_helper_namei_rename_dput(struct dentry *dentry);

int rust_helper_namei_rename_may_delete(struct mnt_idmap *idmap,
					struct inode *dir,
					struct dentry *dentry, bool is_dir);
int rust_helper_namei_rename_may_create(struct mnt_idmap *idmap,
					struct inode *dir,
					struct dentry *dentry);
bool rust_helper_namei_rename_has_rename(struct inode *dir);
int rust_helper_namei_rename_permission(struct mnt_idmap *idmap,
					struct inode *inode, int mask);
int rust_helper_namei_rename_security(struct inode *old_dir,
				      struct dentry *old_dentry,
				      struct inode *new_dir,
				      struct dentry *new_dentry,
				      unsigned int flags);
void rust_helper_namei_rename_snapshot(struct name_snapshot *name,
				       struct dentry *dentry);
void rust_helper_namei_rename_release_snapshot(struct name_snapshot *name);

void rust_helper_namei_rename_lock_source_child(struct inode *source);
void rust_helper_namei_rename_lock_target_child(struct inode *target);
void rust_helper_namei_rename_lock_source(struct inode *source);
void rust_helper_namei_rename_lock_target(struct inode *target);
void rust_helper_namei_rename_lock_two_nondirectories(struct inode *source,
						      struct inode *target);
void rust_helper_namei_rename_unlock_source(struct inode *source);
void rust_helper_namei_rename_unlock_target(struct inode *target);

bool rust_helper_namei_rename_is_swapfile(struct inode *inode);
bool rust_helper_namei_rename_is_mountpoint(struct dentry *dentry);
unsigned int rust_helper_namei_rename_max_links(struct inode *dir);
unsigned int rust_helper_namei_rename_nlink(struct inode *dir);

/* clang-format off */
int rust_helper_namei_rename_source_dir_deleg(struct inode *dir,
					      bool same_dir,
					      struct delegated_inode *delegated);
/* clang-format on */
int rust_helper_namei_rename_dest_dir_deleg(struct inode *dir,
					    struct delegated_inode *delegated);
int rust_helper_namei_rename_source_deleg(struct inode *inode,
					  struct delegated_inode *delegated);
int rust_helper_namei_rename_target_deleg(struct inode *inode,
					  struct delegated_inode *delegated);
int rust_helper_namei_rename_fs_rename(struct renamedata *rd,
				       struct inode *old_dir,
				       struct inode *new_dir,
				       struct dentry *old_dentry,
				       struct dentry *new_dentry);

void rust_helper_namei_rename_retire_directory_target(struct dentry *dentry,
						      struct inode *target);
void rust_helper_namei_rename_detach_mounts(struct dentry *dentry);
bool rust_helper_namei_rename_fs_does_d_move(struct inode *old_dir);
void rust_helper_namei_rename_d_move(struct dentry *old_dentry,
				     struct dentry *new_dentry);
void rust_helper_namei_rename_d_exchange(struct dentry *old_dentry,
					 struct dentry *new_dentry);
void rust_helper_namei_rename_notify(struct inode *old_dir,
				     struct inode *new_dir,
				     struct name_snapshot *old_name,
				     bool is_dir, struct inode *target,
				     struct dentry *old_dentry);
void rust_helper_namei_rename_notify_exchange(struct inode *new_dir,
					      struct inode *old_dir,
					      struct dentry *old_dentry,
					      bool new_is_dir,
					      struct dentry *new_dentry);

#ifdef CONFIG_NAMEI_RENAME_KUNIT_TEST

#define RUST_NAMEI_RENAME_TEST_LOOKUP_PERMISSION_OLD 0
#define RUST_NAMEI_RENAME_TEST_LOOKUP_PERMISSION_NEW 1
#define RUST_NAMEI_RENAME_TEST_RENAME_LOCK 2
#define RUST_NAMEI_RENAME_TEST_LOOKUP_OLD 3
#define RUST_NAMEI_RENAME_TEST_LOOKUP_NEW 4
#define RUST_NAMEI_RENAME_TEST_TRAP_CHECK 5
#define RUST_NAMEI_RENAME_TEST_DENTRY_STATE 6
#define RUST_NAMEI_RENAME_TEST_SOURCE_TARGET 7
#define RUST_NAMEI_RENAME_TEST_MAY_DELETE_OLD 8
#define RUST_NAMEI_RENAME_TEST_MAY_CREATE_OR_DELETE_NEW 9
#define RUST_NAMEI_RENAME_TEST_CALLBACK_CHECK 10
#define RUST_NAMEI_RENAME_TEST_CROSS_DIR_PERMISSION 11
#define RUST_NAMEI_RENAME_TEST_SECURITY 12
#define RUST_NAMEI_RENAME_TEST_SNAPSHOT 13
#define RUST_NAMEI_RENAME_TEST_CHILD_LOCK 14
#define RUST_NAMEI_RENAME_TEST_SWAPFILE 15
#define RUST_NAMEI_RENAME_TEST_MOUNTPOINT 16
#define RUST_NAMEI_RENAME_TEST_LINK_LIMIT 17
#define RUST_NAMEI_RENAME_TEST_SOURCE_DIR_DELEGATION 18
#define RUST_NAMEI_RENAME_TEST_DEST_DIR_DELEGATION 19
#define RUST_NAMEI_RENAME_TEST_SOURCE_DELEGATION 20
#define RUST_NAMEI_RENAME_TEST_TARGET_DELEGATION 21
#define RUST_NAMEI_RENAME_TEST_FS_RENAME 22
#define RUST_NAMEI_RENAME_TEST_DETACH 23
#define RUST_NAMEI_RENAME_TEST_DENTRY_MOVE 24
#define RUST_NAMEI_RENAME_TEST_NOTIFY 25
#define RUST_NAMEI_RENAME_TEST_STAGE_COUNT 26

void rust_namei_rename_test_reset(void);
void rust_namei_rename_test_fail_next(unsigned int stage);
int rust_namei_rename_test_count(unsigned int stage);
int rust_namei_rename_test_failure_count(void);

#endif /* CONFIG_NAMEI_RENAME_KUNIT_TEST */
#endif /* CONFIG_RUST_NAMEI_RENAME */

#endif /* _LINUX_NAMEI_RENAME_RUST_H */
