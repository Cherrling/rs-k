/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for native Rust dcache shrink state.
 */

#ifndef _LINUX_DCACHE_SHRINK_STATE_RUST_H
#define _LINUX_DCACHE_SHRINK_STATE_RUST_H

#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/list.h>
#include <linux/list_lru.h>
#include <linux/types.h>

enum dcache_shrink_walk_result {
	DCACHE_SHRINK_WALK_CONTINUE,
	DCACHE_SHRINK_WALK_QUIT,
	DCACHE_SHRINK_WALK_NORETRY,
	DCACHE_SHRINK_WALK_SKIP,
};

struct completion_list {
	struct completion_list *next;
	struct completion completion;
};

typedef enum lru_status (*rust_dcache_lru_isolate_fn)(struct list_head *item,
						      struct list_lru_one *lru,
						      void *arg);

void shrink_dcache_for_umount(struct super_block *sb);

void rust_helper_dcache_shrink_list_init(struct list_head *head);
bool rust_helper_dcache_shrink_list_empty(const struct list_head *head);
bool rust_helper_dcache_shrink_need_resched(void);
void rust_helper_dcache_shrink_cond_resched(void);
unsigned long rust_helper_dcache_lru_walk(struct super_block *sb,
					  rust_dcache_lru_isolate_fn isolate,
					  void *arg, unsigned long nr_to_walk);
unsigned long rust_helper_dcache_shrink_lru_count(struct super_block *sb);

void rust_helper_dcache_shrink_walk(struct dentry *parent, void *data,
				    int (*enter)(void *, struct dentry *));
bool rust_helper_dcache_shrink_children_empty(const struct dentry *dentry);
bool rust_helper_dcache_shrink_mountpoint(const struct dentry *dentry);
bool rust_helper_dcache_shrink_no_inode(const struct dentry *dentry);
void rust_helper_dcache_shrink_warn_busy(const struct dentry *dentry);

bool rust_helper_dcache_shrink_lockref_dead(const struct dentry *dentry);
bool rust_helper_dcache_shrink_waiter_push(struct dentry *dentry,
					   struct completion_list *waiter);
void rust_helper_dcache_shrink_waiter_wait(struct completion_list *waiter);

void rust_helper_dcache_shrink_clear_persistent(struct dentry *dentry);
struct dentry *rust_helper_dcache_shrink_dget_dlock(struct dentry *dentry);
void rust_helper_dcache_shrink_detach_mounts(struct dentry *dentry);

void rust_helper_dcache_shrink_assert_umount_write(struct super_block *sb);
struct dentry *rust_helper_dcache_shrink_root(struct super_block *sb);
void rust_helper_dcache_shrink_set_root_null(struct super_block *sb);
void rust_helper_dcache_shrink_roots_lock(struct super_block *sb);
void rust_helper_dcache_shrink_roots_unlock(struct super_block *sb);
struct dentry *
rust_helper_dcache_shrink_first_secondary_root(struct super_block *sb);
bool rust_helper_dcache_secondary_root_unhashed(const struct dentry *dentry);
void rust_helper_dcache_shrink_unlink_secondary_root(struct dentry *dentry);

#ifdef CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST

void rust_dcache_shrink_test_reset(void);
unsigned int rust_dcache_shrink_test_count(unsigned int stage);
unsigned int rust_dcache_shrink_test_failure_count(void);
void rust_dcache_shrink_test_fail_next(unsigned int stage);

#define RUST_DCACHE_SHRINK_STAGE_SB_ENTRY 0
#define RUST_DCACHE_SHRINK_STAGE_SB_WALK 1
#define RUST_DCACHE_SHRINK_STAGE_SB_SHRINK_LIST 2
#define RUST_DCACHE_SHRINK_STAGE_PARENT_ENTRY 3
#define RUST_DCACHE_SHRINK_STAGE_FIRST_COLLECT 4
#define RUST_DCACHE_SHRINK_STAGE_FIRST_DISPOSE 5
#define RUST_DCACHE_SHRINK_STAGE_RESCHED 6
#define RUST_DCACHE_SHRINK_STAGE_SECOND_COLLECT 7
#define RUST_DCACHE_SHRINK_STAGE_VICTIM 8
#define RUST_DCACHE_SHRINK_STAGE_VICTIM_WAIT 9
#define RUST_DCACHE_SHRINK_STAGE_VICTIM_KILL 10
#define RUST_DCACHE_SHRINK_STAGE_UMOUNT_ENTRY 11
#define RUST_DCACHE_SHRINK_STAGE_ROOT_DETACH 12
#define RUST_DCACHE_SHRINK_STAGE_SECONDARY_ROOT 13
#define RUST_DCACHE_SHRINK_STAGE_SECONDARY_LOCK 14
#define RUST_DCACHE_SHRINK_STAGE_SECONDARY_WAIT 15
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_ENTRY 16
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_UNHASHED 17
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_DROP 18
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_NEGATIVE 19
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_PARENT 20
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_VICTIM 21
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_DETACH 22
#define RUST_DCACHE_SHRINK_STAGE_INVALIDATE_FINAL 23
#define RUST_DCACHE_SHRINK_STAGE_COUNT 24

#endif /* CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST */

#endif /* _LINUX_DCACHE_SHRINK_STATE_RUST_H */
