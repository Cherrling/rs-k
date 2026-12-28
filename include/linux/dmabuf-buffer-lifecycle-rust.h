/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DMABUF_BUFFER_LIFECYCLE_RUST_H
#define _LINUX_DMABUF_BUFFER_LIFECYCLE_RUST_H

#include <linux/dma-buf.h>
#include <linux/dma-resv.h>
#include <linux/file.h>
#include <linux/fs.h>

#ifdef CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE

void __dma_buf_list_add(struct dma_buf *dmabuf);
void __dma_buf_list_del(struct dma_buf *dmabuf);
int dma_buf_file_release(struct inode *inode, struct file *file);
void dma_buf_release(struct dentry *dentry);

void *rust_helper_dmabuf_buffer_error_ptr(int error);
bool rust_helper_dmabuf_buffer_is_error(const void *ptr);
int rust_helper_dmabuf_buffer_error_value(const void *ptr);
void rust_helper_dmabuf_buffer_warn(bool condition);
void rust_helper_dmabuf_buffer_bug(bool condition);

bool rust_helper_dmabuf_buffer_try_module_get(struct module *owner);
void rust_helper_dmabuf_buffer_module_put(struct module *owner);

struct file *rust_helper_dmabuf_buffer_create_file(size_t size, int flags);
void *rust_helper_dmabuf_buffer_alloc(size_t size);
void rust_helper_dmabuf_buffer_free(void *ptr);
void rust_helper_dmabuf_buffer_free_file(struct file *file);

void rust_helper_dmabuf_buffer_init_state(struct dma_buf *dmabuf);
void rust_helper_dmabuf_buffer_bind_file(struct dma_buf *dmabuf,
					 struct file *file);
void rust_helper_dmabuf_buffer_resv_init(struct dma_resv *resv);
void rust_helper_dmabuf_buffer_resv_fini(struct dma_resv *resv);

void rust_helper_dmabuf_buffer_list_lock(void);
void rust_helper_dmabuf_buffer_list_unlock(void);
void rust_helper_dmabuf_buffer_list_add(struct dma_buf *dmabuf);
void rust_helper_dmabuf_buffer_list_del(struct dma_buf *dmabuf);
bool rust_helper_dmabuf_buffer_list_empty(const struct list_head *head);
struct dma_buf *rust_helper_dmabuf_buffer_list_first(void);
struct dma_buf *rust_helper_dmabuf_buffer_list_next(struct dma_buf *dmabuf);
bool rust_helper_dmabuf_buffer_file_ref_get(struct file *file);

struct file *rust_helper_dmabuf_buffer_fget(int fd);
void rust_helper_dmabuf_buffer_fput(struct file *file);
int rust_helper_dmabuf_buffer_fd_reserve(int flags);
void rust_helper_dmabuf_buffer_fd_install(int fd, struct file *file);
bool rust_helper_dmabuf_buffer_is_file(const struct file *file);

void rust_helper_dmabuf_buffer_ops_release(struct dma_buf *dmabuf);
void rust_helper_dmabuf_buffer_trace_export(struct dma_buf *dmabuf);
void rust_helper_dmabuf_buffer_trace_fd(struct dma_buf *dmabuf, int fd);
void rust_helper_dmabuf_buffer_trace_get(struct dma_buf *dmabuf, int fd);
void rust_helper_dmabuf_buffer_trace_put(struct dma_buf *dmabuf);

#endif /* CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE */

#ifdef CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST

#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_ENTRY 0
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_MODULE 1
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_FILE 2
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_BUFFER 3
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_READY 4
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_ENTRY 5
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_RESERVE 6
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_INSTALL_ENTRY 7
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_GET_ENTRY 8
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_GET_FILE 9
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_PUT_ENTRY 10
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_ITER_BEGIN_ENTRY 11
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_ITER_NEXT_ENTRY 12
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_LIST_ADD_ENTRY 13
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_LIST_DEL_ENTRY 14
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FILE_RELEASE_ENTRY 15
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_ENTRY 16
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_TRACE 17
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_TRACE 18
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_GET_TRACE 19
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_PUT_TRACE 20
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_PUBLISHED 21
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FILE_RELEASE_REMOVED 22
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_CALLED 23
#define RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_FINAL 24

#define RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_MODULE 0
#define RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_FILE 1
#define RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_BUFFER 2
#define RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_FD_RESERVE 3
#define RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_GET_FILE 4

void rust_dmabuf_buffer_lifecycle_test_reset(void);
u32 rust_dmabuf_buffer_lifecycle_test_count(u32 stage);
u32 rust_dmabuf_buffer_lifecycle_test_failure_count(void);
void rust_dmabuf_buffer_lifecycle_test_fail_next(u32 failure);

#endif /* CONFIG_DMABUF_BUFFER_LIFECYCLE_STATE_KUNIT_TEST */

#endif /* _LINUX_DMABUF_BUFFER_LIFECYCLE_RUST_H */
