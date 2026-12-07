/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native vmalloc space state.
 */

#ifndef _LINUX_VMALLOC_SPACE_STATE_RUST_H
#define _LINUX_VMALLOC_SPACE_STATE_RUST_H

#include <linux/types.h>
#include <linux/vmalloc.h>

#define RUST_VMALLOC_SPACE_STAGE_ALLOC_ENTRY 0
#define RUST_VMALLOC_SPACE_STAGE_ALLOC_SEARCH 1
#define RUST_VMALLOC_SPACE_STAGE_ALLOC_MISS 2
#define RUST_VMALLOC_SPACE_STAGE_ALLOC_CLIP 3
#define RUST_VMALLOC_SPACE_STAGE_FIND_ENTRY 4
#define RUST_VMALLOC_SPACE_STAGE_FIND_NODE 5
#define RUST_VMALLOC_SPACE_STAGE_FIND_HIT 6
#define RUST_VMALLOC_SPACE_STAGE_FIND_MISS 7
#define RUST_VMALLOC_SPACE_STAGE_UNLINK_ENTRY 8
#define RUST_VMALLOC_SPACE_STAGE_UNLINK_HIT 9
#define RUST_VMALLOC_SPACE_STAGE_UNLINK_MISS 10
#define RUST_VMALLOC_SPACE_STAGE_FREE_BUSY 11
#define RUST_VMALLOC_SPACE_STAGE_FREE_MERGE 12
#define RUST_VMALLOC_SPACE_STAGE_LAZY_ENTRY 13
#define RUST_VMALLOC_SPACE_STAGE_LAZY_QUEUE 14
#define RUST_VMALLOC_SPACE_STAGE_LAZY_SCHEDULE 15
#define RUST_VMALLOC_SPACE_STAGE_LAZY_SKIP 16
#define RUST_VMALLOC_SPACE_STAGE_DONE 17
#define RUST_VMALLOC_SPACE_STAGE_COUNT 18

#ifdef CONFIG_RUST_VMALLOC_SPACE_STATE

struct vmap_area *find_vmap_lowest_match(struct rb_root *root,
					 unsigned long size,
					 unsigned long align,
					 unsigned long vstart,
					 bool adjust_search_size);
bool is_within_this_va(struct vmap_area *va, unsigned long size,
		       unsigned long align, unsigned long vstart);
int classify_va_fit_type(struct vmap_area *va, unsigned long nva_start_addr,
			 unsigned long size);
unsigned long __alloc_vmap_area(struct rb_root *root, struct list_head *head,
				unsigned long size, unsigned long align,
				unsigned long vstart, unsigned long vend);
struct vmap_area *find_vmap_area(unsigned long addr);
struct vmap_area *find_unlink_vmap_area(unsigned long addr);
void free_vmap_area(struct vmap_area *va);
void free_vmap_area_noflush(struct vmap_area *va);

struct vmap_area *rust_helper_vmalloc_space_va_from_node(struct rb_node *node);
unsigned long rust_helper_vmalloc_space_left_max(struct rb_node *node);
unsigned long rust_helper_vmalloc_space_right_max(struct rb_node *node);
struct rb_node *rust_helper_vmalloc_space_parent(struct rb_node *node);
unsigned long
rust_helper_vmalloc_space_va_alloc(struct vmap_area *va, struct rb_root *root,
				   struct list_head *head, unsigned long size,
				   unsigned long align, unsigned long vstart,
				   unsigned long vend);
void rust_helper_vmalloc_space_debug_check(struct rb_root *root,
					   struct list_head *head,
					   unsigned long size,
					   unsigned long align,
					   unsigned long vstart);
bool rust_helper_vmalloc_space_initialized(void);
unsigned int rust_helper_vmalloc_space_node_count(void);
unsigned int rust_helper_vmalloc_space_addr_node_id(unsigned long addr);
bool rust_helper_vmalloc_space_is_error_value(unsigned long value);
struct vmap_area *rust_helper_vmalloc_space_busy_scan(unsigned long addr,
						      unsigned int node_id,
						      bool unlink);
void rust_helper_vmalloc_space_busy_unlink(struct vmap_area *va);
void rust_helper_vmalloc_space_free_merge(struct vmap_area *va);
bool rust_helper_vmalloc_space_warn_on_nonempty_list(struct vmap_area *va);
unsigned long rust_helper_vmalloc_space_lazy_max_pages(void);
unsigned int rust_helper_vmalloc_space_decode_node_id(unsigned long flags);
bool rust_helper_vmalloc_space_node_id_valid(unsigned int node_id);
unsigned long rust_helper_vmalloc_space_lazy_add(unsigned long pages);
void rust_helper_vmalloc_space_lazy_insert(struct vmap_area *va,
					   unsigned int node_id);
void rust_helper_vmalloc_space_trace_free(unsigned long start,
					  unsigned long nr_lazy,
					  unsigned long nr_lazy_max);
void rust_helper_vmalloc_space_schedule_drain(void);

#ifdef CONFIG_VMALLOC_SPACE_STATE_KUNIT_TEST
void rust_vmalloc_space_state_test_reset(void);
unsigned int rust_vmalloc_space_state_test_count(unsigned int stage);
unsigned int rust_vmalloc_space_state_test_failure_count(void);
void rust_vmalloc_space_state_test_fail_next(unsigned int stage);
void rust_vmalloc_space_state_test_set_lazy_max(unsigned long lazy_max);
void rust_vmalloc_space_state_test_wait_for_drain(void);
unsigned long rust_vmalloc_space_state_test_merge(void);
#endif

#endif /* CONFIG_RUST_VMALLOC_SPACE_STATE */

#endif /* _LINUX_VMALLOC_SPACE_STATE_RUST_H */
