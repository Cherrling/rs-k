/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust writeback flusher.
 */

#ifndef _LINUX_WRITEBACK_FLUSHER_RUST_H
#define _LINUX_WRITEBACK_FLUSHER_RUST_H

#include <linux/list.h>
#include <linux/types.h>

struct bdi_writeback;
struct inode;
struct super_block;
struct wb_writeback_work;

#ifdef CONFIG_RUST_WRITEBACK_FLUSHER

void rust_wb_queue_io_core(struct bdi_writeback *wb,
			   struct wb_writeback_work *work,
			   unsigned long dirtied_before, bool for_sync,
			   struct list_head *tmp);

bool rust_wb_list_empty(const struct list_head *head);
struct list_head *rust_wb_list_prev(const struct list_head *node);
void rust_wb_list_move(struct list_head *node, struct list_head *head);
void rust_wb_list_splice_init(struct list_head *list, struct list_head *head);
struct inode *rust_wb_inode_from_io_list(struct list_head *node);
void rust_wb_inode_lock(struct inode *inode);
void rust_wb_inode_unlock(struct inode *inode);
void rust_wb_inode_set_sync_queued(struct inode *inode);
bool rust_wb_inode_dirtied_after(struct inode *inode,
				 unsigned long dirtied_before);
struct super_block *rust_wb_inode_sb(struct inode *inode);
bool rust_wb_is_blkdev_sb(struct super_block *sb);
bool rust_wb_io_lists_populated(struct bdi_writeback *wb);
unsigned long rust_wb_default_dirty_time_cutoff(void);
void rust_wb_trace_queue_io(struct bdi_writeback *wb,
			    struct wb_writeback_work *work,
			    unsigned long dirtied_before, int moved);

#endif /* CONFIG_RUST_WRITEBACK_FLUSHER */

#ifdef CONFIG_WRITEBACK_FLUSHER_KUNIT_TEST
void rust_wb_queue_io_for_test(struct bdi_writeback *wb,
			       unsigned long dirtied_before, bool for_sync);
unsigned long rust_wb_dirty_time_cutoff_for_test(void);
#endif /* CONFIG_WRITEBACK_FLUSHER_KUNIT_TEST */

#endif /* _LINUX_WRITEBACK_FLUSHER_RUST_H */
