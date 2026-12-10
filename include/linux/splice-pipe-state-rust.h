/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SPLICE_PIPE_STATE_RUST_H
#define _LINUX_SPLICE_PIPE_STATE_RUST_H

#include <linux/splice.h>

#ifdef CONFIG_RUST_SPLICE_PIPE_STATE

ssize_t splice_file_to_pipe(struct file *in, struct pipe_inode_info *opipe,
			    loff_t *offset, size_t len, unsigned int flags);

unsigned int rust_helper_splice_pipe_head(const struct pipe_inode_info *pipe);
unsigned int rust_helper_splice_pipe_tail(const struct pipe_inode_info *pipe);
void rust_helper_splice_pipe_set_head(struct pipe_inode_info *pipe,
				      unsigned int head);
void rust_helper_splice_pipe_set_tail(struct pipe_inode_info *pipe,
				      unsigned int tail);
struct pipe_buffer *rust_helper_splice_pipe_buffer(struct pipe_inode_info *pipe,
						   unsigned int slot);
int rust_helper_splice_pipe_buf_confirm(struct pipe_inode_info *pipe,
					struct pipe_buffer *buf);
bool rust_helper_splice_pipe_buf_get(struct pipe_inode_info *pipe,
				     struct pipe_buffer *buf);
void rust_helper_splice_pipe_buf_release(struct pipe_inode_info *pipe,
					 struct pipe_buffer *buf);
const struct pipe_buf_operations *rust_helper_splice_default_pipe_ops(void);

void rust_helper_splice_wakeup_readers(struct pipe_inode_info *pipe);
void rust_helper_splice_wakeup_writers(struct pipe_inode_info *pipe);
void rust_helper_splice_send_sigpipe(void);
bool rust_helper_splice_signal_pending(void);
void rust_helper_splice_clear_nowait(struct file *file);
bool rust_helper_splice_file_readable(const struct file *file);
bool rust_helper_splice_file_writable(const struct file *file);
bool rust_helper_splice_file_seekable(const struct file *file);
bool rust_helper_splice_file_pread(const struct file *file);
bool rust_helper_splice_file_pwrite(const struct file *file);
bool rust_helper_splice_file_has_splice_read(const struct file *file);
bool rust_helper_splice_file_has_write_iter(const struct file *file);
bool rust_helper_splice_file_requires_copy(const struct file *file);
ssize_t rust_helper_splice_call_splice_read(struct file *file, loff_t *ppos,
					    struct pipe_inode_info *pipe,
					    size_t len, unsigned int flags);
ssize_t rust_helper_splice_call_read_iter(struct file *file,
					  struct kiocb *kiocb,
					  struct iov_iter *iter);
ssize_t rust_helper_splice_call_write_iter(struct file *file,
					   struct kiocb *kiocb,
					   struct iov_iter *iter);
ssize_t rust_helper_splice_write_from_pipe(struct pipe_inode_info *pipe,
					   struct file *out, loff_t *ppos,
					   size_t len, unsigned int flags);
ssize_t rust_helper_splice_warn_unsupported(struct file *file, const char *op);

void rust_helper_splice_file_start_write(struct file *file);
void rust_helper_splice_file_end_write(struct file *file);
void rust_helper_splice_assert_file_write_started(struct file *file);
void rust_helper_splice_file_accessed(struct file *file);
void rust_helper_splice_fsnotify_access(struct file *file);
void rust_helper_splice_fsnotify_modify(struct file *file);

struct bio_vec *rust_helper_splice_alloc_bvec(unsigned int count);
struct page **rust_helper_splice_alloc_pages(unsigned int count);
unsigned int rust_helper_splice_alloc_bulk_pages(struct page **pages,
						 unsigned int count);
void rust_helper_splice_release_pages(struct page **pages, unsigned int count);
void rust_helper_splice_free(const void *ptr);
void rust_helper_splice_bvec_set_page(struct bio_vec *bvec, struct page *page,
				      size_t len, size_t offset);
void rust_helper_splice_init_sync_kiocb(struct kiocb *kiocb, struct file *file);
void rust_helper_splice_warn_exceeded(ssize_t ret, size_t total, size_t left);
void rust_helper_splice_cond_resched(void);

struct pipe_inode_info *rust_helper_splice_current_pipe(void);
void rust_helper_splice_set_current_pipe(struct pipe_inode_info *pipe);

int rust_helper_splice_call_actor(splice_actor *actor,
				  struct pipe_inode_info *pipe,
				  struct pipe_buffer *buf,
				  struct splice_desc *sd);
int rust_helper_splice_call_direct_actor(splice_direct_actor *actor,
					 struct pipe_inode_info *pipe,
					 struct splice_desc *sd);
splice_direct_actor *rust_helper_splice_direct_file_actor(void);
splice_direct_actor *rust_helper_splice_file_range_actor(void);
void rust_helper_splice_set_direct_eof(struct splice_desc *sd);
void rust_helper_splice_call_eof(struct splice_desc *sd);
void rust_helper_splice_release_spd(struct splice_pipe_desc *spd,
				    unsigned int index);

#endif /* CONFIG_RUST_SPLICE_PIPE_STATE */

#ifdef CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST

void rust_splice_pipe_test_reset(void);
u32 rust_splice_pipe_test_count(u32 stage);
u32 rust_splice_pipe_test_failure_count(void);
void rust_splice_pipe_test_fail_next(u32 stage);
int rust_splice_pipe_test_simulate_failure(u32 stage);

#define RUST_SPLICE_TEST_COPY_ENTRY 0
#define RUST_SPLICE_TEST_COPY_USAGE 1
#define RUST_SPLICE_TEST_COPY_ALLOC 2
#define RUST_SPLICE_TEST_COPY_PAGES 3
#define RUST_SPLICE_TEST_COPY_READ 4
#define RUST_SPLICE_TEST_COPY_RELEASE 5
#define RUST_SPLICE_TEST_COPY_PUBLISH 6
#define RUST_SPLICE_TEST_TO_PIPE_ENTRY 7
#define RUST_SPLICE_TEST_TO_PIPE_READERS 8
#define RUST_SPLICE_TEST_TO_PIPE_INSERT 9
#define RUST_SPLICE_TEST_TO_PIPE_RELEASE 10
#define RUST_SPLICE_TEST_ADD_ENTRY 11
#define RUST_SPLICE_TEST_ADD_READERS 12
#define RUST_SPLICE_TEST_ADD_FULL 13
#define RUST_SPLICE_TEST_ADD_PUBLISH 14
#define RUST_SPLICE_TEST_NEXT_ENTRY 15
#define RUST_SPLICE_TEST_NEXT_SIGNAL 16
#define RUST_SPLICE_TEST_NEXT_EOF 17
#define RUST_SPLICE_TEST_NEXT_NONBLOCK 18
#define RUST_SPLICE_TEST_NEXT_WAKE 19
#define RUST_SPLICE_TEST_FEED_CONFIRM 20
#define RUST_SPLICE_TEST_FEED_ACTOR 21
#define RUST_SPLICE_TEST_FEED_RELEASE 22
#define RUST_SPLICE_TEST_FEED_COMPLETE 23
#define RUST_SPLICE_TEST_FROM_ENTRY 24
#define RUST_SPLICE_TEST_FROM_NEXT 25
#define RUST_SPLICE_TEST_FROM_FEED 26
#define RUST_SPLICE_TEST_FROM_END 27
#define RUST_SPLICE_TEST_ITER_ENTRY 28
#define RUST_SPLICE_TEST_ITER_ALLOC 29
#define RUST_SPLICE_TEST_ITER_NEXT 30
#define RUST_SPLICE_TEST_ITER_REBUILD 31
#define RUST_SPLICE_TEST_ITER_WRITE 32
#define RUST_SPLICE_TEST_ITER_CONSUME 33
#define RUST_SPLICE_TEST_ITER_END 34
#define RUST_SPLICE_TEST_VFS_ENTRY 35
#define RUST_SPLICE_TEST_VFS_VERIFY 36
#define RUST_SPLICE_TEST_READ_ENTRY 37
#define RUST_SPLICE_TEST_READ_COPY 38
#define RUST_SPLICE_TEST_READ_DISPATCH 39
#define RUST_SPLICE_TEST_DIRECT_ENTRY 40
#define RUST_SPLICE_TEST_DIRECT_SEEK 41
#define RUST_SPLICE_TEST_DIRECT_PIPE 42
#define RUST_SPLICE_TEST_DIRECT_READ 43
#define RUST_SPLICE_TEST_DIRECT_ACTOR 44
#define RUST_SPLICE_TEST_DIRECT_EOF 45
#define RUST_SPLICE_TEST_DIRECT_RELEASE 46
#define RUST_SPLICE_TEST_DIRECT_DONE 47
#define RUST_SPLICE_TEST_WRAP_ENTRY 48
#define RUST_SPLICE_TEST_WRAP_MODE 49
#define RUST_SPLICE_TEST_WRAP_APPEND 50
#define RUST_SPLICE_TEST_WRAP_UPDATE 51
#define RUST_SPLICE_TEST_RANGE_ENTRY 52
#define RUST_SPLICE_TEST_RANGE_LOCK 53
#define RUST_SPLICE_TEST_DO_SPLICE_ENTRY 54
#define RUST_SPLICE_TEST_DO_SPLICE_MODE 55
#define RUST_SPLICE_TEST_DO_SPLICE_DUAL 56
#define RUST_SPLICE_TEST_DO_SPLICE_PIPE_OUT 57
#define RUST_SPLICE_TEST_DO_SPLICE_PIPE_IN 58
#define RUST_SPLICE_TEST_DO_SPLICE_NOTIFY 59
#define RUST_SPLICE_TEST_TEE_ENTRY 60
#define RUST_SPLICE_TEST_TEE_MODE 61
#define RUST_SPLICE_TEST_TEE_PREP 62
#define RUST_SPLICE_TEST_TEE_LINK 63
#define RUST_SPLICE_TEST_TEE_NOTIFY 64
#define RUST_SPLICE_TEST_STAGE_COUNT 65

#endif /* CONFIG_SPLICE_PIPE_STATE_KUNIT_TEST */

#endif /* _LINUX_SPLICE_PIPE_STATE_RUST_H */
