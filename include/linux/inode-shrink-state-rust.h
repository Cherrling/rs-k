/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_INODE_SHRINK_STATE_RUST_H
#define _LINUX_INODE_SHRINK_STATE_RUST_H

#include <linux/fs.h>
#include <linux/shrinker.h>
#include <linux/types.h>

#define RUST_INODE_SHRINK_TEST_ENTRY_CACHE_COUNT 1
#define RUST_INODE_SHRINK_TEST_ENTRY_CACHE_SCAN 2
#define RUST_INODE_SHRINK_TEST_ENTRY_EVICT_INODES 3
#define RUST_INODE_SHRINK_TEST_ENTRY_COUNT 3

#define RUST_INODE_SHRINK_TEST_STAGE_ENTRY 0
#define RUST_INODE_SHRINK_TEST_STAGE_PROGRESS 1
#define RUST_INODE_SHRINK_TEST_STAGE_ROLLBACK 2
#define RUST_INODE_SHRINK_TEST_STAGE_COMPLETE 3

#ifdef CONFIG_RUST_INODE_SHRINK_STATE

unsigned long super_cache_scan(struct shrinker *shrink,
			       struct shrink_control *sc);
unsigned long super_cache_count(struct shrinker *shrink,
				struct shrink_control *sc);
void evict_inodes(struct super_block *sb);

struct super_block *rust_helper_inode_shrink_super(struct shrinker *shrink);
bool rust_helper_inode_shrink_reclaim_allowed(struct shrink_control *sc);
bool rust_helper_inode_shrink_trylock_shared(struct super_block *sb);
void rust_helper_inode_shrink_unlock_shared(struct super_block *sb);
bool rust_helper_inode_shrink_born(struct super_block *sb);
void rust_helper_inode_shrink_read_barrier(void);
bool rust_helper_inode_shrink_has_nr_cached_objects(struct super_block *sb);
long rust_helper_inode_shrink_nr_cached_objects(struct super_block *sb,
						struct shrink_control *sc);
long rust_helper_inode_shrink_dentry_count(struct super_block *sb,
					   struct shrink_control *sc);
long rust_helper_inode_shrink_inode_count(struct super_block *sb,
					  struct shrink_control *sc);
unsigned long rust_helper_inode_shrink_nr_to_scan(struct shrink_control *sc);
void rust_helper_inode_shrink_set_nr_to_scan(struct shrink_control *sc,
					     unsigned long nr);
long rust_helper_inode_shrink_scan_dcache(struct super_block *sb,
					  struct shrink_control *sc);
long rust_helper_inode_shrink_scan_icache(struct super_block *sb,
					  struct shrink_control *sc);
long rust_helper_inode_shrink_free_cached_objects(struct super_block *sb,
						  struct shrink_control *sc);
unsigned long rust_helper_inode_shrink_share(unsigned long nr_to_scan,
					     long objects, long total);
unsigned long rust_helper_inode_shrink_pressure_ratio(long total);

void rust_helper_inode_shrink_lock_sb_inodes(struct super_block *sb);
void rust_helper_inode_shrink_unlock_sb_inodes(struct super_block *sb);
struct inode *rust_helper_inode_shrink_first_sb_inode(struct super_block *sb);
struct inode *rust_helper_inode_shrink_next_sb_inode(struct inode *inode);
bool rust_helper_inode_shrink_need_resched(void);
void rust_helper_inode_shrink_dispose_add(struct inode *inode,
					  struct list_head *head);

#ifdef CONFIG_INODE_SHRINK_STATE_KUNIT_TEST
void rust_inode_shrink_test_reset(void);
void rust_inode_shrink_test_scope(bool isolated);
void rust_inode_shrink_test_capture(bool active);
void rust_inode_shrink_test_fail_next(u32 entry, u32 stage);
u32 rust_inode_shrink_test_failure_count(void);
u32 rust_inode_shrink_test_count(u32 entry, u32 stage);
#endif

#endif /* CONFIG_RUST_INODE_SHRINK_STATE */

#endif /* _LINUX_INODE_SHRINK_STATE_RUST_H */
