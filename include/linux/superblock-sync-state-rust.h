/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SUPERBLOCK_SYNC_STATE_RUST_H
#define _LINUX_SUPERBLOCK_SYNC_STATE_RUST_H

#include <linux/fs.h>
#include <linux/types.h>
#include <linux/workqueue.h>

#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM 1
#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS 2
#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS_TYPE 3
#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_KSYS_SYNC 4
#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_EMERGENCY_SYNC 5
#define RUST_SUPERBLOCK_SYNC_TEST_ENTRY_COUNT 5

#define RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY 0
#define RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS 1
#define RUST_SUPERBLOCK_SYNC_TEST_STAGE_ROLLBACK 2
#define RUST_SUPERBLOCK_SYNC_TEST_STAGE_COMPLETE 3

#ifdef CONFIG_RUST_SUPERBLOCK_SYNC_STATE

int sync_filesystem(struct super_block *sb);
void iterate_supers(void (*f)(struct super_block *, void *), void *arg);
void iterate_supers_type(struct file_system_type *type,
			 void (*f)(struct super_block *, void *), void *arg);
void ksys_sync(void);
void emergency_sync(void);

struct super_block *rust_helper_super_sync_global_first(void);
struct super_block *rust_helper_super_sync_global_next(struct super_block *sb);
struct super_block *
rust_helper_super_sync_type_first(struct file_system_type *type);
struct super_block *rust_helper_super_sync_type_next(struct super_block *sb);
void rust_helper_super_sync_lock_global(void);
void rust_helper_super_sync_unlock_global(void);
bool rust_helper_super_sync_is_dying(struct super_block *sb);
bool rust_helper_super_sync_passive_get(struct super_block *sb);
bool rust_helper_super_sync_lock_shared(struct super_block *sb);
void rust_helper_super_sync_unlock_shared(struct super_block *sb);
void rust_helper_super_sync_put(struct super_block *sb);

bool rust_helper_super_sync_is_rdonly(struct super_block *sb);
bool rust_helper_super_sync_is_skip_sync(struct super_block *sb);
bool rust_helper_super_sync_has_sync_fs(struct super_block *sb);
void rust_helper_super_sync_warn_unlocked(struct super_block *sb);
void rust_helper_super_sync_writeback_inodes(struct super_block *sb);
int rust_helper_super_sync_call_sync_fs(struct super_block *sb, int wait);
void rust_helper_super_sync_inodes(struct super_block *sb);
int rust_helper_super_sync_blockdev_nowait(struct super_block *sb);
int rust_helper_super_sync_blockdev(struct super_block *sb);
void rust_helper_super_sync_wakeup_flushers(void);
void rust_helper_super_sync_bdevs(bool wait);
struct work_struct *rust_helper_super_sync_alloc_work(void);
void rust_helper_super_sync_init_work(struct work_struct *work,
				      void (*callback)(struct work_struct *));
void rust_helper_super_sync_schedule_work(struct work_struct *work);
void rust_helper_super_sync_free_work(struct work_struct *work);
void rust_helper_super_sync_print_emergency(void);

#ifdef CONFIG_SUPERBLOCK_SYNC_STATE_KUNIT_TEST
void rust_super_sync_test_reset(void);
void rust_super_sync_test_scope(bool isolated);
void rust_super_sync_test_capture(bool active);
void rust_super_sync_test_fail_next(u32 entry, u32 stage);
u32 rust_super_sync_test_failure_count(void);
u32 rust_super_sync_test_count(u32 entry, u32 stage);
#endif

#endif /* CONFIG_RUST_SUPERBLOCK_SYNC_STATE */

#endif /* _LINUX_SUPERBLOCK_SYNC_STATE_RUST_H */
