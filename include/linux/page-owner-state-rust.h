/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PAGE_OWNER_STATE_RUST_H
#define _LINUX_PAGE_OWNER_STATE_RUST_H

#include <linux/gfp_types.h>
#include <linux/migrate_mode.h>
#include <linux/page_owner.h>
#include <linux/page_ext.h>
#include <linux/sched.h>
#include <linux/stackdepot.h>
#include <linux/types.h>

struct page_owner {
	unsigned short order;
	short last_migrate_reason;
	gfp_t gfp_mask;
	depot_stack_handle_t handle;
	depot_stack_handle_t free_handle;
	u64 ts_nsec;
	u64 free_ts_nsec;
	char comm[TASK_COMM_LEN];
	pid_t pid;
	pid_t tgid;
	pid_t free_pid;
	pid_t free_tgid;
};

struct rust_page_owner_task {
	pid_t pid;
	pid_t tgid;
	char comm[TASK_COMM_LEN];
	bool in_page_owner;
};

#ifdef CONFIG_RUST_PAGE_OWNER_STATE

#define RUST_PAGE_OWNER_STACK_DEPTH 16
#define RUST_PAGE_OWNER_TRACE_SKIP 3

#define RUST_PAGE_OWNER_TEST_STAGE_SET 0
#define RUST_PAGE_OWNER_TEST_STAGE_RESET 1
#define RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON 2
#define RUST_PAGE_OWNER_TEST_STAGE_SPLIT 3
#define RUST_PAGE_OWNER_TEST_STAGE_COPY 4
#define RUST_PAGE_OWNER_TEST_STAGE_COUNT 5

void rust_helper_page_owner_current(struct rust_page_owner_task *task);
void rust_helper_page_owner_set_in_page_owner(bool in_page_owner);
unsigned int rust_helper_page_owner_trace_save(unsigned long *entries,
					       unsigned int size,
					       unsigned int skip);
depot_stack_handle_t rust_helper_page_owner_stack_save(unsigned long *entries,
						       unsigned int nr_entries,
						       gfp_t flags);
depot_stack_handle_t rust_helper_page_owner_dummy_handle(void);
depot_stack_handle_t rust_helper_page_owner_failure_handle(void);
depot_stack_handle_t rust_helper_page_owner_early_handle(void);
void rust_helper_page_owner_stack_inc(depot_stack_handle_t handle,
				      gfp_t gfp_mask, int nr_base_pages);
bool rust_helper_page_owner_stack_dec(depot_stack_handle_t handle,
				      int nr_base_pages);
void rust_helper_page_owner_warn_zero(depot_stack_handle_t handle);
u64 rust_helper_page_owner_local_clock(void);
struct page *rust_helper_page_owner_folio_page(struct folio *folio);

struct page_ext *rust_helper_page_owner_iter_begin(struct page_ext_iter *iter,
						   const struct page *page,
						   unsigned long count);
struct page_ext *rust_helper_page_owner_iter_next(struct page_ext_iter *iter,
						  unsigned long count);
struct page_owner *rust_helper_page_owner_from_ext(struct page_ext *page_ext);

#endif /* CONFIG_RUST_PAGE_OWNER_STATE */

#ifdef CONFIG_PAGE_OWNER_STATE_KUNIT_TEST

struct page_owner_view {
	bool owner_present;
	bool allocated;
	unsigned short order;
	short last_migrate_reason;
	gfp_t gfp_mask;
	depot_stack_handle_t handle;
	depot_stack_handle_t free_handle;
	u64 ts_nsec;
	u64 free_ts_nsec;
	char comm[TASK_COMM_LEN];
	pid_t pid;
	pid_t tgid;
	pid_t free_pid;
	pid_t free_tgid;
};

bool rust_page_owner_test_observe(const struct page *page,
				  struct page_owner_view *observation);
depot_stack_handle_t rust_page_owner_test_dummy_handle(void);
int rust_page_owner_test_stack_count(depot_stack_handle_t handle);
void rust_page_owner_test_reset(void);
void rust_page_owner_test_stop(void);
u32 rust_page_owner_test_count(u32 stage);
u32 rust_page_owner_test_failure_count(void);
void rust_page_owner_test_fail_next(u32 stage);
bool rust_page_owner_test_stage(u32 stage);
void rust_page_owner_test_observe_concurrent(void);

#endif /* CONFIG_PAGE_OWNER_STATE_KUNIT_TEST */

#endif /* _LINUX_PAGE_OWNER_STATE_RUST_H */
