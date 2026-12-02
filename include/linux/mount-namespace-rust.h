/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared mount namespace state for the native Rust implementation.
 */

#ifndef _LINUX_MOUNT_NAMESPACE_RUST_H
#define _LINUX_MOUNT_NAMESPACE_RUST_H

#include <linux/fs_struct.h>
#include <linux/mnt_namespace.h>
#include <linux/nsproxy.h>
#include <linux/path.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_MOUNT_NAMESPACE

int mntns_install(struct nsset *nsset, struct ns_common *ns);

bool rust_helper_mount_ns_is_err(const void *value);
void *rust_helper_mount_ns_err_ptr(long error);
long rust_helper_mount_ns_ptr_err(const void *value);

struct mnt_namespace *
rust_helper_mount_ns_alloc(struct user_namespace *user_ns);
void rust_helper_mount_ns_get(struct mnt_namespace *ns);
struct mnt_namespace *rust_helper_mount_ns_from_common(struct ns_common *ns);
struct user_namespace *rust_helper_mount_ns_user_ns(struct mnt_namespace *ns);
bool rust_helper_mount_ns_same_user(struct mnt_namespace *ns,
				    struct user_namespace *user_ns);
bool rust_helper_mount_ns_is_anon(struct mnt_namespace *ns);
unsigned int rust_helper_mount_ns_nr_mounts(struct mnt_namespace *ns);

struct mount *rust_helper_mount_ns_root(struct mnt_namespace *ns);
struct dentry *rust_helper_mount_ns_root_dentry(struct mount *mnt);
struct vfsmount *rust_helper_mount_ns_root_mount(struct mount *mnt);
struct mount *rust_helper_mount_ns_next(struct mount *mnt, struct mount *root);
struct mount *rust_helper_mount_ns_skip_tree(struct mount *mnt);

void rust_helper_mount_ns_lock(void);
void rust_helper_mount_ns_unlock(void);
void rust_helper_mount_ns_lock_mounts(void);
void rust_helper_mount_ns_unlock_mounts(void);
void rust_helper_mount_ns_lock_tree(struct mount *root);

struct mount *rust_helper_mount_ns_clone_tree(struct mount *old,
					      int copy_flags);
struct mount *rust_helper_mount_ns_copy_tree(struct mount *old, int copy_flags);
int rust_helper_mount_ns_default_copy_flags(void);
int rust_helper_mount_ns_slave_flag(void);
void rust_helper_mount_ns_set_root(struct mnt_namespace *ns,
				   struct mount *root);
void rust_helper_mount_ns_add_mount(struct mnt_namespace *ns,
				    struct mount *mnt);
void rust_helper_mount_ns_inc_nr_mounts(struct mnt_namespace *ns);
void rust_helper_mount_ns_add_tree(struct mnt_namespace *ns);
void rust_helper_mount_ns_set_emptied(struct mnt_namespace *ns);

void rust_helper_mount_ns_set_empty_fs_paths(struct fs_struct *fs,
					     struct mount *root,
					     struct path *old_root,
					     struct path *old_pwd);
bool rust_helper_mount_ns_replace_root_mount(struct fs_struct *fs,
					     struct mount *old,
					     struct mount *new,
					     struct path *old_root);
bool rust_helper_mount_ns_replace_pwd_mount(struct fs_struct *fs,
					    struct mount *old,
					    struct mount *new,
					    struct path *old_pwd);

struct nsproxy *rust_helper_mount_ns_nsset_proxy(struct nsset *nsset);
struct fs_struct *rust_helper_mount_ns_nsset_fs(struct nsset *nsset);
struct user_namespace *rust_helper_mount_ns_nsset_user_ns(struct nsset *nsset);
bool rust_helper_mount_ns_install_capable(struct mnt_namespace *mnt_ns,
					  struct user_namespace *user_ns);
bool rust_helper_mount_ns_current_fs_exclusive(void);
struct mnt_namespace *rust_helper_mount_ns_nsproxy_mnt(struct nsproxy *nsproxy);
void rust_helper_mount_ns_nsproxy_set_mnt(struct nsproxy *nsproxy,
					  struct mnt_namespace *mnt_ns);
int rust_helper_mount_ns_lookup_root(struct mnt_namespace *mnt_ns,
				     struct path *root);
void rust_helper_mount_ns_set_fs_paths(struct fs_struct *fs,
				       const struct path *root);
void rust_helper_mount_ns_put(struct mnt_namespace *ns);
void rust_helper_mount_ns_path_put(const struct path *path);

#ifdef CONFIG_MOUNT_NAMESPACE_KUNIT_TEST

#define RUST_MOUNT_NS_TEST_COPY_ENTRY 0
#define RUST_MOUNT_NS_TEST_COPY_FAST_PATH 1
#define RUST_MOUNT_NS_TEST_COPY_ALLOCATE 2
#define RUST_MOUNT_NS_TEST_COPY_NAMESPACE_LOCK 3
#define RUST_MOUNT_NS_TEST_COPY_FLAGS 4
#define RUST_MOUNT_NS_TEST_COPY_TREE 5
#define RUST_MOUNT_NS_TEST_COPY_CROSS_USER_LOCK 6
#define RUST_MOUNT_NS_TEST_COPY_SET_ROOT 7
#define RUST_MOUNT_NS_TEST_COPY_EMPTY_FS_PATHS 8
#define RUST_MOUNT_NS_TEST_COPY_FULL_TRAVERSE 9
#define RUST_MOUNT_NS_TEST_COPY_NS_TREE_ADD 10
#define RUST_MOUNT_NS_TEST_INSTALL_CAPABILITY 11
#define RUST_MOUNT_NS_TEST_INSTALL_ANONYMOUS 12
#define RUST_MOUNT_NS_TEST_INSTALL_FS_USERS 13
#define RUST_MOUNT_NS_TEST_INSTALL_REFERENCE 14
#define RUST_MOUNT_NS_TEST_INSTALL_PROXY_SWAP 15
#define RUST_MOUNT_NS_TEST_INSTALL_ROOT_LOOKUP 16
#define RUST_MOUNT_NS_TEST_INSTALL_COMMIT 17
#define RUST_MOUNT_NS_TEST_STAGE_COUNT 18

void rust_mount_ns_test_reset(void);
void rust_mount_ns_test_fail_next(unsigned int stage);
int rust_mount_ns_test_count(unsigned int stage);
int rust_mount_ns_test_failure_count(void);

#endif /* CONFIG_MOUNT_NAMESPACE_KUNIT_TEST */
#endif /* CONFIG_RUST_MOUNT_NAMESPACE */

#endif /* _LINUX_MOUNT_NAMESPACE_RUST_H */
