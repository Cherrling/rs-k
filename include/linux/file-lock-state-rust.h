/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for native Rust file-lock state.
 */

#ifndef _LINUX_FILE_LOCK_STATE_RUST_H
#define _LINUX_FILE_LOCK_STATE_RUST_H

#include <linux/filelock.h>
#include <linux/fs.h>
#include <linux/list.h>

struct inode *rust_helper_file_lock_inode(struct file *file);
struct file_lock_context *rust_helper_file_lock_context(struct inode *inode);
struct file_lock_context *rust_helper_file_lock_get_context(struct inode *inode,
							    unsigned int type);

struct file_lock *
rust_helper_file_lock_posix_first(struct file_lock_context *ctx);
struct file_lock *rust_helper_file_lock_next(struct file_lock_context *ctx,
					     struct file_lock *fl);
bool rust_helper_file_lock_same_owner(struct file_lock *first,
				      struct file_lock *second);
bool rust_helper_file_lock_posix_conflict(struct file_lock *first,
					  struct file_lock *second);
bool rust_helper_file_lock_posix_test_conflict(struct file_lock *first,
					       struct file_lock *second);

bool rust_helper_file_lock_expirable(struct file_lock *fl);
void rust_helper_file_lock_expire(struct file_lock *fl);

struct file_lock *rust_helper_file_lock_alloc(void);
void rust_helper_file_lock_free(struct file_lock *fl);
void rust_helper_file_lock_copy(struct file_lock *dst, struct file_lock *src);
void rust_helper_file_lock_copy_conflock(struct file_lock *dst,
					 struct file_lock *src);
void rust_helper_file_lock_move_blocks(struct file_lock *dst,
				       struct file_lock *src);

void rust_helper_file_lock_dispose_init(struct list_head *dispose);
void rust_helper_file_lock_insert_before(struct file_lock *fl,
					 struct file_lock *before);
void rust_helper_file_lock_insert_tail(struct file_lock_context *ctx,
				       struct file_lock *fl);
void rust_helper_file_lock_delete(struct file_lock *fl,
				  struct list_head *dispose);
void rust_helper_file_lock_dispose(struct list_head *dispose);
void rust_helper_file_lock_wake_blocks(struct file_lock *fl);

void rust_helper_file_lock_ctx_lock(struct file_lock_context *ctx);
void rust_helper_file_lock_ctx_unlock(struct file_lock_context *ctx);
void rust_helper_file_lock_rwsem_down(void);
void rust_helper_file_lock_rwsem_up(void);
bool rust_helper_file_lock_posix_empty_careful(struct file_lock_context *ctx);
bool rust_helper_file_lock_has_locks(struct file_lock_context *ctx);

struct file_lock_core *
rust_helper_file_lock_blocker_acquire(struct file_lock *fl);
void rust_helper_file_lock_blocker_release(struct file_lock *fl,
					   struct file_lock_core *blocker);
bool rust_helper_file_lock_blocked_requests_empty(struct file_lock *fl);
void rust_helper_file_lock_blocked_lock(void);
void rust_helper_file_lock_blocked_unlock(void);
void rust_helper_file_lock_wake_blocked(struct file_lock *fl);
void rust_helper_file_lock_unlink_block(struct file_lock *fl);
bool rust_helper_file_lock_deadlock(struct file_lock *request,
				    struct file_lock *blocker);
void rust_helper_file_lock_insert_block(struct file_lock *blocker,
					struct file_lock *waiter);

unsigned int rust_helper_file_lock_type(struct file_lock *fl);
void rust_helper_file_lock_set_type(struct file_lock *fl, unsigned int type);
unsigned int rust_helper_file_lock_flags(struct file_lock *fl);
loff_t rust_helper_file_lock_start(struct file_lock *fl);
void rust_helper_file_lock_set_start(struct file_lock *fl, loff_t start);
loff_t rust_helper_file_lock_end(struct file_lock *fl);
void rust_helper_file_lock_set_end(struct file_lock *fl, loff_t end);

bool rust_helper_file_lock_has_op(struct file *file);
int rust_helper_file_lock_call(struct file *file, unsigned int cmd,
			       struct file_lock *fl);
void rust_helper_file_lock_warn_test(struct file *file, struct file_lock *fl);
void rust_helper_file_lock_warn_mismatch(struct file *file,
					 struct file_lock *fl);
void rust_helper_file_lock_warn_deferred(int error);
void rust_helper_file_lock_trace_posix(struct inode *inode,
				       struct file_lock *fl, int error);
int rust_helper_file_lock_posix_lock_inode(struct inode *inode,
					   struct file_lock *request,
					   struct file_lock *conflock);

#ifdef CONFIG_FILE_LOCK_STATE_KUNIT_TEST

void rust_file_lock_state_test_reset(void);
unsigned int rust_file_lock_state_test_count(unsigned int stage);
unsigned int rust_file_lock_state_test_failure_count(void);
void rust_file_lock_state_test_fail_next(unsigned int stage);

#define RUST_FILE_LOCK_STAGE_POSIX_TEST_ENTRY 0
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_CONTEXT 1
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_LOCKED 2
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_EXPIRE 3
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_CONFLICT 4
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_COPY 5
#define RUST_FILE_LOCK_STAGE_POSIX_TEST_EMPTY 6
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_ENTRY 7
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_EMPTY 8
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_LOCKED 9
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_STATUS 10
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_WAKE 11
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_UNLINK 12
#define RUST_FILE_LOCK_STAGE_DELETE_BLOCK_UNLOCKED 13
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_ENTRY 14
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_CONTEXT 15
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_ALLOC 16
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_CONFLICT 17
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_DEFERRED 18
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_EXPIRE 19
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_MERGE 20
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_REPLACE 21
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_SPLIT 22
#define RUST_FILE_LOCK_STAGE_POSIX_LOCK_CLEANUP 23
#define RUST_FILE_LOCK_STAGE_VFS_TEST_ENTRY 24
#define RUST_FILE_LOCK_STAGE_VFS_LOCK_ENTRY 25
#define RUST_FILE_LOCK_STAGE_VFS_CANCEL_ENTRY 26
#define RUST_FILE_LOCK_STAGE_INODE_HAS_LOCKS_ENTRY 27
#define RUST_FILE_LOCK_STAGE_COUNT 28

#endif /* CONFIG_FILE_LOCK_STATE_KUNIT_TEST */

#endif /* _LINUX_FILE_LOCK_STATE_RUST_H */
