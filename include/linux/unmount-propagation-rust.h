/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Shared unmount and propagation state for the native Rust implementation.
 */

#ifndef _LINUX_UNMOUNT_PROPAGATION_RUST_H
#define _LINUX_UNMOUNT_PROPAGATION_RUST_H

#include <linux/mount.h>
#include <linux/path.h>
#include <linux/types.h>

struct list_head;
struct mnt_namespace;
struct mount;
struct super_block;

enum umount_tree_flags {
	UMOUNT_SYNC = 1,
	UMOUNT_PROPAGATE = 2,
	UMOUNT_COVER = 4,
};

void umount_tree(struct mount *mnt, enum umount_tree_flags how);
int path_umount(const struct path *path, int flags);

#ifdef CONFIG_RUST_UNMOUNT_PROPAGATION

struct mount *rust_helper_unmount_real_mount(const struct path *path);
struct super_block *rust_helper_unmount_super(const struct mount *mnt);
struct mnt_namespace *rust_helper_unmount_ns(const struct mount *mnt);
bool rust_helper_unmount_may_mount(void);
bool rust_helper_unmount_path_mounted(const struct path *path);
bool rust_helper_unmount_check_mnt(const struct mount *mnt);
bool rust_helper_unmount_locked(const struct mount *mnt);
bool rust_helper_unmount_force_capable(const struct super_block *sb);
int rust_helper_unmount_security(struct mount *mnt, int flags);
bool rust_helper_unmount_current_root(const struct mount *mnt);
bool rust_helper_unmount_has_children(const struct mount *mnt);
unsigned int rust_helper_unmount_count(struct mount *mnt);
bool rust_helper_unmount_expiry_exchange(struct mount *mnt);
void rust_helper_unmount_umount_begin(struct mount *mnt);
bool rust_helper_unmount_root_capable(const struct super_block *sb);
int rust_helper_unmount_root_remount(struct super_block *sb);
bool rust_helper_unmount_has_parent(const struct mount *mnt);
void rust_helper_unmount_inc_event(void);
void rust_helper_unmount_namespace_lock(void);
void rust_helper_unmount_namespace_unlock(void);
void rust_helper_unmount_mount_lock(void);
void rust_helper_unmount_mount_unlock(void);
void rust_helper_unmount_shrink_submounts(struct mount *mnt);
bool rust_helper_unmount_busy(struct mount *mnt, unsigned int count);
void rust_helper_unmount_dput(const struct path *path);
void rust_helper_unmount_mntput_no_expire(struct mount *mnt);

void rust_helper_unmount_init_list(struct list_head *list);
void rust_helper_unmount_propagate_unlock(struct mount *mnt);
void rust_helper_unmount_warn_marked(struct mount *mnt);
void rust_helper_unmount_mark(struct mount *mnt);
bool rust_helper_unmount_ns_attached(const struct mount *mnt);
void rust_helper_unmount_move_from_ns(struct mount *mnt);
void rust_helper_unmount_add_tail(struct list_head *list, struct mount *mnt);
struct mount *rust_helper_unmount_next(struct mount *mnt, struct mount *root);
struct mount *rust_helper_unmount_first(struct list_head *list);
struct mount *rust_helper_unmount_next_in_list(struct mount *mnt,
					       struct list_head *list);
void rust_helper_unmount_hide(struct mount *mnt);
void rust_helper_unmount_propagate(struct list_head *list);
void rust_helper_unmount_bulk_make_private(struct list_head *list);
bool rust_helper_unmount_list_empty(struct list_head *list);
void rust_helper_unmount_del_expire(struct mount *mnt);
void rust_helper_unmount_del_list(struct mount *mnt);
void rust_helper_unmount_dec_nr_mounts(struct mnt_namespace *ns);
void rust_helper_unmount_touch_ns(struct mnt_namespace *ns);
void rust_helper_unmount_clear_ns(struct mount *mnt);
void rust_helper_unmount_set_sync(struct mount *mnt);
bool rust_helper_unmount_parent_umount(const struct mount *mnt);
void rust_helper_unmount_leave_cover(struct mount *mnt);
void rust_helper_unmount_detach(struct mount *mnt);
void rust_helper_unmount_queue(struct mount *mnt);
void rust_helper_unmount_notify(struct mount *mnt);

#ifdef CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST

#define RUST_UNMOUNT_TEST_CAN_ENTRY 0
#define RUST_UNMOUNT_TEST_CAN_PERMISSION 1
#define RUST_UNMOUNT_TEST_CAN_MOUNTED 2
#define RUST_UNMOUNT_TEST_CAN_NAMESPACE 3
#define RUST_UNMOUNT_TEST_CAN_LOCKED 4
#define RUST_UNMOUNT_TEST_CAN_FORCE_CAPABILITY 5
#define RUST_UNMOUNT_TEST_DO_SECURITY 6
#define RUST_UNMOUNT_TEST_DO_EXPIRE_ROOT_FLAGS 7
#define RUST_UNMOUNT_TEST_DO_EXPIRE_LOCK 8
#define RUST_UNMOUNT_TEST_DO_EXPIRE_CHILDREN 9
#define RUST_UNMOUNT_TEST_DO_EXPIRE_COUNT 10
#define RUST_UNMOUNT_TEST_DO_EXPIRE_MARK 11
#define RUST_UNMOUNT_TEST_DO_FORCE_CALLBACK 12
#define RUST_UNMOUNT_TEST_DO_ROOT_CHECK 13
#define RUST_UNMOUNT_TEST_DO_ROOT_CAPABILITY 14
#define RUST_UNMOUNT_TEST_DO_ROOT_REMOUNT 15
#define RUST_UNMOUNT_TEST_DO_NAMESPACE_LOCK 16
#define RUST_UNMOUNT_TEST_DO_NAMESPACE_CHECK 17
#define RUST_UNMOUNT_TEST_DO_LOCKED_CHECK 18
#define RUST_UNMOUNT_TEST_DO_PARENT_CHECK 19
#define RUST_UNMOUNT_TEST_DO_EVENT 20
#define RUST_UNMOUNT_TEST_DO_DETACH 21
#define RUST_UNMOUNT_TEST_DO_SHRINK 22
#define RUST_UNMOUNT_TEST_DO_BUSY 23
#define RUST_UNMOUNT_TEST_DO_SYNC 24
#define RUST_UNMOUNT_TEST_DO_PATH_DROP 25
#define RUST_UNMOUNT_TEST_TREE_ENTRY 26
#define RUST_UNMOUNT_TEST_TREE_PROPAGATE_UNLOCK 27
#define RUST_UNMOUNT_TEST_TREE_GATHER 28
#define RUST_UNMOUNT_TEST_TREE_HIDE_CHILDREN 29
#define RUST_UNMOUNT_TEST_TREE_PROPAGATE_GATHER 30
#define RUST_UNMOUNT_TEST_TREE_BULK_PRIVATE 31
#define RUST_UNMOUNT_TEST_TREE_DRAIN_ENTRY 32
#define RUST_UNMOUNT_TEST_TREE_EXPIRE_LIST 33
#define RUST_UNMOUNT_TEST_TREE_NAMESPACE_ACCOUNTING 34
#define RUST_UNMOUNT_TEST_TREE_CLEAR_NAMESPACE 35
#define RUST_UNMOUNT_TEST_TREE_SYNC_FLAG 36
#define RUST_UNMOUNT_TEST_TREE_COVER 37
#define RUST_UNMOUNT_TEST_TREE_DETACH 38
#define RUST_UNMOUNT_TEST_TREE_QUEUE 39
#define RUST_UNMOUNT_TEST_TREE_NOTIFY 40
#define RUST_UNMOUNT_TEST_STAGE_COUNT 41

void rust_unmount_test_reset(void);
void rust_unmount_test_fail_next(unsigned int stage);
int rust_unmount_test_count(unsigned int stage);
int rust_unmount_test_failure_count(void);
void rust_unmount_test_tree(struct mount *mnt, unsigned int how);

#endif /* CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST */
#endif /* CONFIG_RUST_UNMOUNT_PROPAGATION */

#endif /* _LINUX_UNMOUNT_PROPAGATION_RUST_H */
