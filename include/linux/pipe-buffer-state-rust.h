/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PIPE_BUFFER_STATE_RUST_H
#define _LINUX_PIPE_BUFFER_STATE_RUST_H

#include <linux/fs.h>
#include <linux/mm.h>
#include <linux/pipe_fs_i.h>
#include <linux/splice.h>
#include <linux/uio.h>

/*
 * Numeric expansions of GFP_HIGHUSER | __GFP_ACCOUNT and
 * GFP_KERNEL_ACCOUNT | __GFP_NOWARN for bindgen.
 */
#define RUST_PIPE_GFP_PAGE 0x500CC2U
#define RUST_PIPE_GFP_RING 0x402CC0U

#define RUST_PIPE_BUFFER_TEST_STAGE_ENTRY 0
#define RUST_PIPE_BUFFER_TEST_STAGE_PROGRESS 1
#define RUST_PIPE_BUFFER_TEST_STAGE_ROLLBACK 2
#define RUST_PIPE_BUFFER_TEST_STAGE_COMPLETE 3
#define RUST_PIPE_BUFFER_TEST_STAGE_COUNT 4

#define RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_TRY_STEAL 1
#define RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_GET 2
#define RUST_PIPE_BUFFER_TEST_ENTRY_GENERIC_RELEASE 3
#define RUST_PIPE_BUFFER_TEST_ENTRY_ANON_TRY_STEAL 4
#define RUST_PIPE_BUFFER_TEST_ENTRY_ANON_RELEASE 5
#define RUST_PIPE_BUFFER_TEST_ENTRY_ACCOUNT 6
#define RUST_PIPE_BUFFER_TEST_ENTRY_SOFT_LIMIT 7
#define RUST_PIPE_BUFFER_TEST_ENTRY_HARD_LIMIT 8
#define RUST_PIPE_BUFFER_TEST_ENTRY_UNPRIVILEGED 9
#define RUST_PIPE_BUFFER_TEST_ENTRY_ALLOC 10
#define RUST_PIPE_BUFFER_TEST_ENTRY_FREE 11
#define RUST_PIPE_BUFFER_TEST_ENTRY_ROUND 12
#define RUST_PIPE_BUFFER_TEST_ENTRY_RESIZE 13
#define RUST_PIPE_BUFFER_TEST_ENTRY_GET_INFO 14
#define RUST_PIPE_BUFFER_TEST_ENTRY_FCNTL 15
#define RUST_PIPE_BUFFER_TEST_ENTRY_ANON_READ 16
#define RUST_PIPE_BUFFER_TEST_ENTRY_ANON_WRITE 17
#define RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_READ 18
#define RUST_PIPE_BUFFER_TEST_ENTRY_FIFO_WRITE 19
#define RUST_PIPE_BUFFER_TEST_ENTRY_COUNT 19

#define RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_OBJECT 1
#define RUST_PIPE_BUFFER_TEST_TRACE_INIT_RD_WAIT 2
#define RUST_PIPE_BUFFER_TEST_TRACE_INIT_WR_WAIT 3
#define RUST_PIPE_BUFFER_TEST_TRACE_INIT_MUTEX 4
#define RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_BUFS 5
#define RUST_PIPE_BUFFER_TEST_TRACE_LOCK 6
#define RUST_PIPE_BUFFER_TEST_TRACE_MERGE 7
#define RUST_PIPE_BUFFER_TEST_TRACE_ALLOC_PAGE 8
#define RUST_PIPE_BUFFER_TEST_TRACE_COPY 9
#define RUST_PIPE_BUFFER_TEST_TRACE_PUBLISH 10
#define RUST_PIPE_BUFFER_TEST_TRACE_UNLOCK 11
#define RUST_PIPE_BUFFER_TEST_TRACE_TRIM 12
#define RUST_PIPE_BUFFER_TEST_TRACE_WAKE_READER 13
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_ALLOC 14
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_LOCK 15
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_COPY 16
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_PUBLISH 17
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_UNLOCK 18
#define RUST_PIPE_BUFFER_TEST_TRACE_RING_WAKE 19

ssize_t anon_pipe_read(struct kiocb *iocb, struct iov_iter *to);
ssize_t anon_pipe_write(struct kiocb *iocb, struct iov_iter *from);
ssize_t fifo_pipe_read(struct kiocb *iocb, struct iov_iter *to);
ssize_t fifo_pipe_write(struct kiocb *iocb, struct iov_iter *from);
bool anon_pipe_buf_try_steal(struct pipe_inode_info *pipe,
			     struct pipe_buffer *buf);
void anon_pipe_buf_release(struct pipe_inode_info *pipe,
			   struct pipe_buffer *buf);

#ifdef CONFIG_RUST_PIPE_BUFFER_STATE

struct pipe_inode_info *rust_helper_pipe_alloc_info(gfp_t gfp);
void rust_helper_pipe_free_info(struct pipe_inode_info *pipe);
struct pipe_buffer *rust_helper_pipe_alloc_bufs(unsigned int nr_slots,
						gfp_t gfp);
void rust_helper_pipe_free_bufs(struct pipe_buffer *bufs);
struct user_struct *rust_helper_pipe_current_user(void);
void rust_helper_pipe_put_user(struct user_struct *user);
unsigned long rust_helper_pipe_account_user(struct user_struct *user,
					    unsigned long old,
					    unsigned long new);
unsigned int rust_helper_pipe_max_size(void);
unsigned long rust_helper_pipe_soft_limit(void);
unsigned long rust_helper_pipe_hard_limit(void);
bool rust_helper_pipe_can_overcommit(void);
bool rust_helper_pipe_can_admin(void);

void rust_helper_pipe_init_rd_wait(struct pipe_inode_info *pipe);
void rust_helper_pipe_init_wr_wait(struct pipe_inode_info *pipe);
void rust_helper_pipe_init_mutex(struct pipe_inode_info *pipe);
unsigned int rust_helper_pipe_read_head_acquire(struct pipe_inode_info *pipe);
void rust_helper_pipe_read_head_tail_once(struct pipe_inode_info *pipe,
					  unsigned int *head,
					  unsigned int *tail);
unsigned int rust_helper_pipe_read_readers_once(struct pipe_inode_info *pipe);
unsigned int rust_helper_pipe_read_writers_once(struct pipe_inode_info *pipe);
unsigned int rust_helper_pipe_read_max_usage_once(struct pipe_inode_info *pipe);
void rust_helper_pipe_lock_rd_wait(struct pipe_inode_info *pipe);
void rust_helper_pipe_unlock_rd_wait(struct pipe_inode_info *pipe);

struct page *rust_helper_pipe_alloc_page(gfp_t gfp);
void rust_helper_pipe_put_page(struct page *page);
int rust_helper_pipe_page_count(struct page *page);
bool rust_helper_pipe_try_get_page(struct page *page);
void rust_helper_pipe_lock_page(struct page *page);
void rust_helper_pipe_set_page_locked(struct page *page);
void rust_helper_pipe_memcg_uncharge_page(struct page *page);
size_t rust_helper_pipe_copy_page_from_iter(struct page *page, size_t offset,
					    size_t len, struct iov_iter *iter);
size_t rust_helper_pipe_copy_page_to_iter(struct page *page, size_t offset,
					  size_t len, struct iov_iter *iter);
size_t rust_helper_pipe_copy_to_iter(const void *from, size_t len,
				     struct iov_iter *iter);
size_t rust_helper_pipe_iov_count(const struct iov_iter *iter);
#ifdef CONFIG_WATCH_QUEUE
#include <linux/pipe-watch-queue-state-rust.h>
#endif

const struct pipe_buf_operations *rust_helper_pipe_anon_buf_ops(void);
bool rust_helper_pipe_file_is_pipe(struct file *file);
bool rust_helper_pipe_file_start_write_trylock(struct file *file);

#endif /* CONFIG_RUST_PIPE_BUFFER_STATE */

#ifdef CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST

#ifdef CONFIG_RUST_PIPE_BUFFER_STATE

void rust_pipe_buffer_test_reset(void);
void rust_pipe_buffer_test_scope(bool isolated);
void rust_pipe_buffer_test_capture(bool active);
void rust_pipe_buffer_test_fail_next(u32 entry, u32 stage);
u32 rust_pipe_buffer_test_failure_count(void);
u32 rust_pipe_buffer_test_count(u32 entry, u32 stage);
u32 rust_pipe_buffer_test_trace_count(void);
u32 rust_pipe_buffer_test_trace_at(u32 index);

#endif /* CONFIG_RUST_PIPE_BUFFER_STATE */

#endif /* CONFIG_PIPE_BUFFER_STATE_KUNIT_TEST */

#endif /* _LINUX_PIPE_BUFFER_STATE_RUST_H */
