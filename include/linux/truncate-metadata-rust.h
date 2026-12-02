/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared truncate and metadata state for the native Rust implementation.
 */

#ifndef _LINUX_TRUNCATE_METADATA_RUST_H
#define _LINUX_TRUNCATE_METADATA_RUST_H

#include <linux/fs.h>
#include <linux/time64.h>
#include <linux/types.h>

struct delegated_inode;
struct dentry;
struct inode;
struct mnt_idmap;
struct path;

#ifdef CONFIG_RUST_TRUNCATE_METADATA

struct inode *rust_helper_truncate_dentry_inode(struct dentry *dentry);
int rust_helper_truncate_needs_remove_privs(struct mnt_idmap *idmap,
					    struct dentry *dentry);
int rust_helper_truncate_inode_lock_killable(struct inode *inode);
void rust_helper_truncate_inode_unlock(struct inode *inode);

void rust_helper_truncate_warn_unlocked(struct inode *inode);
int rust_helper_truncate_may_setattr(struct mnt_idmap *idmap,
				     struct inode *inode,
				     unsigned int ia_valid);
umode_t rust_helper_truncate_inode_mode(const struct inode *inode);
void rust_helper_truncate_clear_nosec(struct inode *inode);
struct timespec64 rust_helper_truncate_current_time(struct inode *inode);
struct timespec64 rust_helper_truncate_timestamp(struct timespec64 time,
						 struct inode *inode);
int rust_helper_truncate_security_need_killpriv(struct dentry *dentry);
__noreturn void rust_helper_truncate_bug(void);

bool rust_helper_truncate_uid_has_mapping(struct mnt_idmap *idmap,
					  const struct inode *inode,
					  vfsuid_t vfsuid);
bool rust_helper_truncate_gid_has_mapping(struct mnt_idmap *idmap,
					  const struct inode *inode,
					  vfsgid_t vfsgid);
bool rust_helper_truncate_uid_valid(struct mnt_idmap *idmap,
				    const struct inode *inode);
bool rust_helper_truncate_gid_valid(struct mnt_idmap *idmap,
				    const struct inode *inode);
int rust_helper_truncate_security_setattr(struct mnt_idmap *idmap,
					  struct dentry *dentry,
					  struct iattr *attr);
int rust_helper_truncate_try_break_deleg(struct inode *inode,
					 struct delegated_inode *delegated);
bool rust_helper_truncate_has_setattr(const struct inode *inode);
int rust_helper_truncate_fs_setattr(struct mnt_idmap *idmap,
				    struct dentry *dentry, struct iattr *attr);
int rust_helper_truncate_simple_setattr(struct mnt_idmap *idmap,
					struct dentry *dentry,
					struct iattr *attr);
void rust_helper_truncate_notify(struct dentry *dentry, unsigned int ia_valid);
void rust_helper_truncate_post_setattr(struct mnt_idmap *idmap,
				       struct dentry *dentry,
				       unsigned int ia_valid);

#ifdef CONFIG_TRUNCATE_METADATA_KUNIT_TEST

#define RUST_TRUNCATE_TEST_DO_ENTRY 0
#define RUST_TRUNCATE_TEST_DO_VALIDATE 1
#define RUST_TRUNCATE_TEST_DO_FILE 2
#define RUST_TRUNCATE_TEST_DO_NEEDS_PRIVS 3
#define RUST_TRUNCATE_TEST_DO_KILL_PRIVS 4
#define RUST_TRUNCATE_TEST_DO_LOCK 5
#define RUST_TRUNCATE_TEST_DO_NOTIFY 6
#define RUST_TRUNCATE_TEST_DO_UNLOCK 7
#define RUST_TRUNCATE_TEST_NOTIFY_ENTRY 8
#define RUST_TRUNCATE_TEST_NOTIFY_LOCK 9
#define RUST_TRUNCATE_TEST_NOTIFY_MAY_SETATTR 10
#define RUST_TRUNCATE_TEST_NOTIFY_SYMLINK 11
#define RUST_TRUNCATE_TEST_NOTIFY_NOSEC 12
#define RUST_TRUNCATE_TEST_NOTIFY_TIME 13
#define RUST_TRUNCATE_TEST_NOTIFY_ATIME 14
#define RUST_TRUNCATE_TEST_NOTIFY_CTIME 15
#define RUST_TRUNCATE_TEST_NOTIFY_MTIME 16
#define RUST_TRUNCATE_TEST_NOTIFY_NEED_KILL 17
#define RUST_TRUNCATE_TEST_NOTIFY_KILL_SUID 18
#define RUST_TRUNCATE_TEST_NOTIFY_KILL_SGID 19
#define RUST_TRUNCATE_TEST_NOTIFY_NOOP 20
#define RUST_TRUNCATE_TEST_NOTIFY_UID_MAP 21
#define RUST_TRUNCATE_TEST_NOTIFY_GID_MAP 22
#define RUST_TRUNCATE_TEST_NOTIFY_UID_VALID 23
#define RUST_TRUNCATE_TEST_NOTIFY_GID_VALID 24
#define RUST_TRUNCATE_TEST_NOTIFY_SECURITY 25
#define RUST_TRUNCATE_TEST_NOTIFY_DELEG 26
#define RUST_TRUNCATE_TEST_NOTIFY_SETATTR 27
#define RUST_TRUNCATE_TEST_NOTIFY_FSNOTIFY 28
#define RUST_TRUNCATE_TEST_NOTIFY_POST 29
#define RUST_TRUNCATE_TEST_STAGE_COUNT 30

void rust_truncate_test_reset(void);
void rust_truncate_test_fail_next(unsigned int stage);
int rust_truncate_test_count(unsigned int stage);
int rust_truncate_test_failure_count(void);

#endif /* CONFIG_TRUNCATE_METADATA_KUNIT_TEST */
#endif /* CONFIG_RUST_TRUNCATE_METADATA */

#endif /* _LINUX_TRUNCATE_METADATA_RUST_H */
