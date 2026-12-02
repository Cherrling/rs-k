/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared link and symlink state for the native Rust namei implementation.
 */

#ifndef _LINUX_NAMEI_LINK_SYMLINK_RUST_H
#define _LINUX_NAMEI_LINK_SYMLINK_RUST_H

#include <linux/dcache.h>
#include <linux/filelock.h>
#include <linux/fs.h>

#ifdef CONFIG_RUST_NAMEI_LINK_SYMLINK

struct inode *rust_helper_namei_link_source_inode(struct dentry *dentry);
unsigned int rust_helper_namei_link_max_links(struct inode *dir);
unsigned int rust_helper_namei_link_nlink(struct inode *inode);
bool rust_helper_namei_link_is_linkable(struct inode *inode);
void rust_helper_namei_link_clear_linkable(struct inode *inode);

int rust_helper_namei_link_may_create(struct mnt_idmap *idmap,
				      struct inode *dir, struct dentry *dentry);
bool rust_helper_namei_link_same_superblock(struct inode *dir,
					    struct inode *inode);
bool rust_helper_namei_link_has_ineligible_flags(struct inode *inode);
bool rust_helper_namei_link_has_unmapped_id(struct mnt_idmap *idmap,
					    struct inode *inode);
bool rust_helper_namei_link_has_link(struct inode *dir);
bool rust_helper_namei_link_is_dir(struct inode *inode);
int rust_helper_namei_link_security(struct dentry *old_dentry,
				    struct inode *dir,
				    struct dentry *new_dentry);
void rust_helper_namei_link_lock_inode(struct inode *inode);
void rust_helper_namei_link_unlock_inode(struct inode *inode);
int rust_helper_namei_link_dir_deleg(struct inode *dir,
				     struct delegated_inode *delegated);
int rust_helper_namei_link_inode_deleg(struct inode *inode,
				       struct delegated_inode *delegated);
int rust_helper_namei_link_fs_link(struct dentry *old_dentry, struct inode *dir,
				   struct dentry *new_dentry);
void rust_helper_namei_link_fsnotify(struct inode *dir, struct inode *inode,
				     struct dentry *new_dentry);

int rust_helper_namei_symlink_may_create(struct mnt_idmap *idmap,
					 struct inode *dir,
					 struct dentry *dentry);
bool rust_helper_namei_symlink_has_callback(struct inode *dir);
int rust_helper_namei_symlink_security(struct inode *dir, struct dentry *dentry,
				       const char *oldname);
int rust_helper_namei_symlink_dir_deleg(struct inode *dir,
					struct delegated_inode *delegated);
int rust_helper_namei_symlink_fs_symlink(struct mnt_idmap *idmap,
					 struct inode *dir,
					 struct dentry *dentry,
					 const char *oldname);
void rust_helper_namei_symlink_fsnotify(struct inode *dir,
					struct dentry *dentry);

#ifdef CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST

#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SOURCE_INODE 0
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_MAY_CREATE 1
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SAME_SUPERBLOCK 2
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_INODE_FLAGS 3
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_IDMAP 4
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_CALLBACK_CHECK 5
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_DIRECTORY 6
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SECURITY 7
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_TARGET_LOCK 8
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_COUNT 9
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_LIMIT 10
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_DIR_DELEGATION 11
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_INODE_DELEGATION 12
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_FILESYSTEM 13
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINKABLE_CLEAR 14
#define RUST_NAMEI_LINK_SYMLINK_TEST_LINK_NOTIFY 15
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_MAY_CREATE 16
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_CALLBACK_CHECK 17
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_SECURITY 18
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_DELEGATION 19
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_FILESYSTEM 20
#define RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_NOTIFY 21
#define RUST_NAMEI_LINK_SYMLINK_TEST_STAGE_COUNT 22

void rust_namei_link_symlink_test_reset(void);
void rust_namei_link_symlink_test_fail_next(unsigned int stage);
int rust_namei_link_symlink_test_count(unsigned int stage);
int rust_namei_link_symlink_test_failure_count(void);

#endif /* CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST */
#endif /* CONFIG_RUST_NAMEI_LINK_SYMLINK */

#endif /* _LINUX_NAMEI_LINK_SYMLINK_RUST_H */
