/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust writeback work state.
 */

#ifndef _LINUX_WRITEBACK_IO_STATE_RUST_H
#define _LINUX_WRITEBACK_IO_STATE_RUST_H

#include <linux/backing-dev-defs.h>
#include <linux/list.h>
#include <linux/types.h>
#include <linux/writeback.h>

/*
 * Passed into wb_writeback(), essentially a subset of writeback_control
 */
struct wb_writeback_work {
	long nr_pages;
	struct super_block *sb;
	enum writeback_sync_modes sync_mode;
	unsigned int tagged_writepages : 1;
	unsigned int for_kupdate : 1;
	unsigned int range_cyclic : 1;
	unsigned int for_background : 1;
	unsigned int for_sync : 1; /* sync(2) WB_SYNC_ALL writeback */
	unsigned int auto_free : 1; /* free on completion */
	enum wb_reason reason; /* why was writeback initiated? */

	struct list_head list; /* pending work list */
	struct wb_completion *done; /* set if the caller waits */
};

#ifdef CONFIG_RUST_WRITEBACK_IO_STATE

void finish_writeback_work(struct wb_writeback_work *work);
struct wb_writeback_work *get_next_work_item(struct bdi_writeback *wb);
long wb_do_writeback(struct bdi_writeback *wb);
void wb_start_writeback(struct bdi_writeback *wb, enum wb_reason reason);
void wb_wait_for_completion(struct wb_completion *done);
void wb_start_background_writeback(struct bdi_writeback *wb);
void wb_workfn(struct work_struct *work);
void wakeup_flusher_threads_bdi(struct backing_dev_info *bdi,
				enum wb_reason reason);
void wakeup_flusher_threads(enum wb_reason reason);
int write_inode_now(struct inode *inode, int sync);
int sync_inode_metadata(struct inode *inode, int wait);

bool rust_helper_wb_io_work_auto_free(const struct wb_writeback_work *work);
void rust_helper_wb_io_free_work(struct wb_writeback_work *work);
struct wb_completion *
rust_helper_wb_io_work_done(const struct wb_writeback_work *work);
bool rust_helper_wb_io_completion_dec(struct wb_completion *done);
void rust_helper_wb_io_completion_wake(struct wb_completion *done);
void rust_helper_wb_io_completion_begin(struct wb_completion *done);
void rust_helper_wb_io_completion_wait(struct wb_completion *done);

void rust_helper_wb_io_lock_work_list(struct bdi_writeback *wb);
void rust_helper_wb_io_unlock_work_list(struct bdi_writeback *wb);
bool rust_helper_wb_io_work_list_empty(const struct bdi_writeback *wb);
struct list_head *rust_helper_wb_io_work_list_first(struct bdi_writeback *wb);
void rust_helper_wb_io_list_del_init(struct list_head *node);
struct wb_writeback_work *
rust_helper_wb_io_work_from_list(struct list_head *node);

void rust_helper_wb_io_set_running(struct bdi_writeback *wb);
void rust_helper_wb_io_clear_running(struct bdi_writeback *wb);
void rust_helper_wb_io_trace_exec(struct bdi_writeback *wb,
				  struct wb_writeback_work *work);
long rust_helper_wb_io_execute_work(struct bdi_writeback *wb,
				    struct wb_writeback_work *work);
long rust_helper_wb_io_check_start_all(struct bdi_writeback *wb);
long rust_helper_wb_io_check_start_dontcache(struct bdi_writeback *wb);
long rust_helper_wb_io_check_old_data(struct bdi_writeback *wb);
long rust_helper_wb_io_check_background(struct bdi_writeback *wb);

struct bdi_writeback *rust_helper_wb_io_wb_from_work(struct work_struct *work);
void rust_helper_wb_io_set_worker_desc(const struct bdi_writeback *wb);
bool rust_helper_wb_io_current_is_rescuer(void);
bool rust_helper_wb_io_registered(const struct bdi_writeback *wb);
long rust_helper_wb_io_rescue(struct bdi_writeback *wb);
void rust_helper_wb_io_trace_pages_written(long pages);
void rust_helper_wb_io_wakeup(struct bdi_writeback *wb);
void rust_helper_wb_io_wakeup_delayed(struct bdi_writeback *wb);
void rust_helper_wb_io_trace_wake_background(struct bdi_writeback *wb);
bool rust_helper_wb_io_has_dirty_io(struct bdi_writeback *wb);
bool rust_helper_wb_io_dirty_interval_enabled(void);
bool rust_helper_wb_io_start_all_pending_or_set(struct bdi_writeback *wb);
void rust_helper_wb_io_set_start_reason(struct bdi_writeback *wb,
					enum wb_reason reason);

bool rust_helper_wb_io_bdi_has_dirty_io(struct backing_dev_info *bdi);
struct bdi_writeback *rust_helper_wb_io_next_wb(struct backing_dev_info *bdi,
						struct bdi_writeback *previous);
struct backing_dev_info *
rust_helper_wb_io_next_bdi(struct backing_dev_info *previous);
void rust_helper_wb_io_rcu_read_lock(void);
void rust_helper_wb_io_rcu_read_unlock(void);
void rust_helper_wb_io_flush_plug(void);

bool rust_helper_wb_io_mapping_can_writeback(struct inode *inode);
enum writeback_sync_modes rust_helper_wb_io_sync_mode(bool synchronous);
void rust_helper_wb_io_might_sleep(void);
int rust_helper_wb_io_writeback_single_inode(struct inode *inode,
					     struct writeback_control *wbc);

#endif /* CONFIG_RUST_WRITEBACK_IO_STATE */

#endif /* _LINUX_WRITEBACK_IO_STATE_RUST_H */
