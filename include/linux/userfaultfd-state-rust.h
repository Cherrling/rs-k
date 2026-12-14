/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_USERFAULTFD_STATE_RUST_H
#define _LINUX_USERFAULTFD_STATE_RUST_H

#include <linux/mm.h>
#include <linux/poll.h>
#include <linux/types.h>
#include <linux/userfaultfd_k.h>

#define RUST_USERFAULTFD_FEATURE_INITIALIZED 0x80000000ULL
#define RUST_USERFAULTFD_API 0xAAULL
#define RUST_USERFAULTFD_API_IOCTLS \
	((1ULL << 0) | (1ULL << 1) | (1ULL << 10) | (1ULL << 63))

enum rust_userfaultfd_ioctl_kind {
	RUST_USERFAULTFD_IOCTL_UNKNOWN,
	RUST_USERFAULTFD_IOCTL_API,
	RUST_USERFAULTFD_IOCTL_REGISTER,
	RUST_USERFAULTFD_IOCTL_UNREGISTER,
	RUST_USERFAULTFD_IOCTL_WAKE,
	RUST_USERFAULTFD_IOCTL_COPY,
	RUST_USERFAULTFD_IOCTL_ZEROPAGE,
	RUST_USERFAULTFD_IOCTL_MOVE,
	RUST_USERFAULTFD_IOCTL_WRITEPROTECT,
	RUST_USERFAULTFD_IOCTL_CONTINUE,
	RUST_USERFAULTFD_IOCTL_POISON,
	RUST_USERFAULTFD_IOCTL_RWPROTECT,
	RUST_USERFAULTFD_IOCTL_SET_MODE,
};

#ifdef CONFIG_RUST_USERFAULTFD_STATE

int new_userfaultfd(int flags);
void userfaultfd_ctx_get(struct userfaultfd_ctx *ctx);
void userfaultfd_ctx_put(struct userfaultfd_ctx *ctx);
unsigned int userfaultfd_features(struct userfaultfd_ctx *ctx);
bool userfaultfd_is_initialized(struct userfaultfd_ctx *ctx);
bool userfaultfd_wp_async_ctx(struct userfaultfd_ctx *ctx);
bool userfaultfd_rwp_async_ctx(struct userfaultfd_ctx *ctx);
int userfaultfd_api(struct userfaultfd_ctx *ctx, unsigned long arg);
int userfaultfd_release(struct inode *inode, struct file *file);
__poll_t userfaultfd_poll(struct file *file, poll_table *wait);
long userfaultfd_ioctl(struct file *file, unsigned int cmd, unsigned long arg);

struct userfaultfd_ctx *rust_helper_userfaultfd_ctx_alloc(void);
void rust_helper_userfaultfd_ctx_free(struct userfaultfd_ctx *ctx);
struct mm_struct *rust_helper_userfaultfd_current_mm(void);
void rust_helper_userfaultfd_init_ref(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_init_map_lock(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_init_mmap_changing(struct userfaultfd_ctx *ctx);
struct file *rust_helper_userfaultfd_file_create(struct userfaultfd_ctx *ctx,
						 int flags);
int rust_helper_userfaultfd_file_error(struct file *file);
void rust_helper_userfaultfd_file_mark_nowait(struct file *file);
void rust_helper_userfaultfd_mm_grab(struct userfaultfd_ctx *ctx);
int rust_helper_userfaultfd_file_publish(struct file *file, int flags);

void rust_helper_userfaultfd_ref_inc(struct userfaultfd_ctx *ctx);
bool rust_helper_userfaultfd_ref_tryput(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_warn_waitqueues(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_mm_drop(struct userfaultfd_ctx *ctx);

void rust_helper_userfaultfd_mark_released(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_release_all(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_wake_faults_all(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_wake_events(struct userfaultfd_ctx *ctx);
void rust_helper_userfaultfd_wake_poll_hup(struct userfaultfd_ctx *ctx);

unsigned int rust_helper_userfaultfd_read_features(struct userfaultfd_ctx *ctx);
int rust_helper_userfaultfd_api_copy_from(struct uffdio_api *api,
					  unsigned long arg);
int rust_helper_userfaultfd_api_copy_to(struct uffdio_api *api,
					unsigned long arg);
int rust_helper_userfaultfd_api_clear_copy_to(unsigned long arg);
u64 rust_helper_userfaultfd_api_available_features(void);
bool rust_helper_userfaultfd_capable_ptrace(void);
unsigned int rust_helper_userfaultfd_ctx_features(u64 features);
unsigned int
rust_helper_userfaultfd_cmpxchg_features(struct userfaultfd_ctx *ctx,
					 unsigned int expected,
					 unsigned int new_value);

void rust_helper_userfaultfd_poll_wait(struct file *file,
				       struct userfaultfd_ctx *ctx,
				       poll_table *wait);
bool rust_helper_userfaultfd_file_nonblock(const struct file *file);
void rust_helper_userfaultfd_poll_memory_barrier(void);
bool rust_helper_userfaultfd_fault_pending_active(struct userfaultfd_ctx *ctx);
bool rust_helper_userfaultfd_event_active(struct userfaultfd_ctx *ctx);

enum rust_userfaultfd_ioctl_kind
rust_helper_userfaultfd_ioctl_kind(unsigned int cmd);
int rust_helper_userfaultfd_register(struct userfaultfd_ctx *ctx,
				     unsigned long arg);
int rust_helper_userfaultfd_unregister(struct userfaultfd_ctx *ctx,
				       unsigned long arg);
int rust_helper_userfaultfd_wake(struct userfaultfd_ctx *ctx,
				 unsigned long arg);
int rust_helper_userfaultfd_copy(struct userfaultfd_ctx *ctx,
				 unsigned long arg);
int rust_helper_userfaultfd_zeropage(struct userfaultfd_ctx *ctx,
				     unsigned long arg);
int rust_helper_userfaultfd_move(struct userfaultfd_ctx *ctx,
				 unsigned long arg);
int rust_helper_userfaultfd_writeprotect(struct userfaultfd_ctx *ctx,
					 unsigned long arg);
int rust_helper_userfaultfd_continue(struct userfaultfd_ctx *ctx,
				     unsigned long arg);
int rust_helper_userfaultfd_poison(struct userfaultfd_ctx *ctx,
				   unsigned long arg);
int rust_helper_userfaultfd_rwprotect(struct userfaultfd_ctx *ctx,
				      unsigned long arg);
int rust_helper_userfaultfd_set_mode(struct userfaultfd_ctx *ctx,
				     unsigned long arg);

#endif /* CONFIG_RUST_USERFAULTFD_STATE */

#ifdef CONFIG_USERFAULTFD_STATE_KUNIT_TEST

#define RUST_USERFAULTFD_TEST_STAGE_CREATE 0
#define RUST_USERFAULTFD_TEST_STAGE_PUBLISH 1
#define RUST_USERFAULTFD_TEST_STAGE_API 2
#define RUST_USERFAULTFD_TEST_STAGE_RELEASE 3
#define RUST_USERFAULTFD_TEST_STAGE_COUNT 4

u32 rust_userfaultfd_test_count(u32 stage);
u32 rust_userfaultfd_test_failure_count(void);
void rust_userfaultfd_test_reset(void);
void rust_userfaultfd_test_fail_next(u32 stage);
bool rust_userfaultfd_test_stage(u32 stage);

#endif /* CONFIG_USERFAULTFD_STATE_KUNIT_TEST */

#endif /* _LINUX_USERFAULTFD_STATE_RUST_H */
