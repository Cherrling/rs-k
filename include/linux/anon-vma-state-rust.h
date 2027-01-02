/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_ANON_VMA_STATE_RUST_H
#define _LINUX_ANON_VMA_STATE_RUST_H

#include <linux/mm_types.h>
#include <linux/types.h>

struct anon_vma;
struct anon_vma_chain;
struct mm_struct;
struct vm_area_struct;

#define RUST_ANON_VMA_STATE_OP_SPLIT 0U
#define RUST_ANON_VMA_STATE_OP_MERGE_UNFAULTED 1U
#define RUST_ANON_VMA_STATE_OP_REMAP 2U
#define RUST_ANON_VMA_STATE_OP_FORK 3U

#ifdef CONFIG_RUST_ANON_VMA_STATE

/*
 * Existing shared final-release and interval-tree consumers. Rust owns the
 * selected operation's final-root decision through the narrow helpers below;
 * unrelated rmap callers continue to retain __put_anon_vma().
 */
void __put_anon_vma(struct anon_vma *anon_vma);
void anon_rmap_tree_insert(struct anon_vma_chain *avc,
			   struct anon_vma *anon_vma);
void anon_rmap_tree_remove(struct anon_vma_chain *avc,
			   struct anon_vma *anon_vma);

/*
 * Narrow allocation, layout, lock, list, tree-query, predicate, and
 * diagnostic primitives retained in mm/rmap.c and mm/vma.c.
 */
struct anon_vma *rust_helper_anon_vma_state_anon_vma_alloc_raw(void);
void rust_helper_anon_vma_state_anon_vma_init_fields(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_free(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_ref_get(struct anon_vma *anon_vma);
bool rust_helper_anon_vma_state_anon_vma_ref_put(struct anon_vma *anon_vma);
struct anon_vma *
rust_helper_anon_vma_state_anon_vma_root(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_set_root(struct anon_vma *anon_vma,
						  struct anon_vma *root);
struct anon_vma *
rust_helper_anon_vma_state_anon_vma_parent(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_set_parent(struct anon_vma *anon_vma,
						    struct anon_vma *parent);
void rust_helper_anon_vma_state_anon_vma_children_inc(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_children_dec(struct anon_vma *anon_vma);
unsigned long
rust_helper_anon_vma_state_anon_vma_children(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_active_inc(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_active_dec(struct anon_vma *anon_vma);
unsigned long
rust_helper_anon_vma_state_anon_vma_active(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_lock_write(struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_anon_vma_unlock_write(struct anon_vma *anon_vma);
bool rust_helper_anon_vma_state_anon_vma_tree_empty(struct anon_vma *anon_vma);

struct anon_vma *
rust_helper_anon_vma_state_vma_anon_vma(struct vm_area_struct *vma);
void rust_helper_anon_vma_state_vma_store_release_anon_vma(
	struct vm_area_struct *vma, struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_vma_store_anon_vma(struct vm_area_struct *vma,
						   struct anon_vma *anon_vma);
bool rust_helper_anon_vma_state_vma_chain_singular(struct vm_area_struct *vma);
struct anon_vma *
rust_helper_anon_vma_state_vma_anon_vma_once(struct vm_area_struct *vma);
void rust_helper_anon_vma_state_page_table_lock(struct vm_area_struct *vma);
void rust_helper_anon_vma_state_page_table_unlock(struct vm_area_struct *vma);

struct anon_vma_chain *rust_helper_anon_vma_state_chain_alloc(void);
void rust_helper_anon_vma_state_chain_free(
	struct anon_vma_chain *anon_vma_chain);
void rust_helper_anon_vma_state_chain_assign(
	struct vm_area_struct *vma, struct anon_vma_chain *anon_vma_chain,
	struct anon_vma *anon_vma);
void rust_helper_anon_vma_state_chain_unlink(
	struct anon_vma_chain *anon_vma_chain);
struct anon_vma_chain *
rust_helper_anon_vma_state_chain_first(struct vm_area_struct *vma);
struct anon_vma_chain *
rust_helper_anon_vma_state_chain_last(struct vm_area_struct *vma);
struct anon_vma_chain *
rust_helper_anon_vma_state_chain_next(struct vm_area_struct *vma,
				      struct anon_vma_chain *anon_vma_chain);
struct anon_vma_chain *
rust_helper_anon_vma_state_chain_prev(struct vm_area_struct *vma,
				      struct anon_vma_chain *anon_vma_chain);
struct anon_vma *rust_helper_anon_vma_state_chain_anon_vma(
	struct anon_vma_chain *anon_vma_chain);

void rust_helper_anon_vma_state_mmap_assert_locked(struct vm_area_struct *vma);
void rust_helper_anon_vma_state_might_sleep(void);
void rust_helper_anon_vma_state_check_clone(struct vm_area_struct *dst,
					    struct vm_area_struct *src,
					    unsigned int operation);
void rust_helper_anon_vma_state_warn_unfaulted_chain(struct vm_area_struct *vma);
void rust_helper_anon_vma_state_warn_unlink_counts(struct anon_vma *anon_vma);

struct vm_area_struct *
rust_helper_anon_vma_state_vma_next_neighbor(struct vm_area_struct *vma);
struct vm_area_struct *
rust_helper_anon_vma_state_vma_prev_neighbor(struct vm_area_struct *vma);
bool rust_helper_anon_vma_state_flags_compatible(struct vm_area_struct *a,
						 struct vm_area_struct *b);
bool rust_helper_anon_vma_state_mempolicy_equal(struct vm_area_struct *a,
						struct vm_area_struct *b);
bool rust_helper_anon_vma_state_file_equal(struct vm_area_struct *a,
					   struct vm_area_struct *b);
bool rust_helper_anon_vma_state_vmas_adjacent(struct vm_area_struct *a,
					      struct vm_area_struct *b);
bool rust_helper_anon_vma_state_offsets_compatible(struct vm_area_struct *a,
						   struct vm_area_struct *b);

/*
 * Native-only stage counters and one-shot failure selection. A failure is
 * consumed only by an entry operating on the exact C-owned VMA pointer
 * registered by the focused test.
 */
#define RUST_ANON_VMA_STATE_STAGE_FIND_ENTRY 0
#define RUST_ANON_VMA_STATE_STAGE_FIND_NEXT 1
#define RUST_ANON_VMA_STATE_STAGE_FIND_PREV 2
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_ENTRY 3
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_CHAIN_ALLOC 4
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_FIND 5
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_ANON_ALLOC 6
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_LOCK 7
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_PUBLISH 8
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_ROLLBACK 9
#define RUST_ANON_VMA_STATE_STAGE_PREPARE_DONE 10
#define RUST_ANON_VMA_STATE_STAGE_CLONE_ENTRY 11
#define RUST_ANON_VMA_STATE_STAGE_CLONE_CHECK 12
#define RUST_ANON_VMA_STATE_STAGE_CLONE_CHAIN_ALLOC 13
#define RUST_ANON_VMA_STATE_STAGE_CLONE_CHAINS_ALLOCATED 14
#define RUST_ANON_VMA_STATE_STAGE_CLONE_LOCK 15
#define RUST_ANON_VMA_STATE_STAGE_CLONE_PUBLISH 16
#define RUST_ANON_VMA_STATE_STAGE_CLONE_ROLLBACK 17
#define RUST_ANON_VMA_STATE_STAGE_CLONE_DONE 18
#define RUST_ANON_VMA_STATE_STAGE_FORK_ENTRY 19
#define RUST_ANON_VMA_STATE_STAGE_FORK_ANON_ALLOC 20
#define RUST_ANON_VMA_STATE_STAGE_FORK_CHAIN_ALLOC 21
#define RUST_ANON_VMA_STATE_STAGE_FORK_CLONE_DONE 22
#define RUST_ANON_VMA_STATE_STAGE_FORK_REUSE_CLEANUP 23
#define RUST_ANON_VMA_STATE_STAGE_FORK_NEW_INIT 24
#define RUST_ANON_VMA_STATE_STAGE_FORK_PUBLISHED 25
#define RUST_ANON_VMA_STATE_STAGE_FORK_DONE 26
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_ENTRY 27
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_LOCK 28
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_REMOVE 29
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_CLEAR 30
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_UNLOCK 31
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_RELEASE 32
#define RUST_ANON_VMA_STATE_STAGE_UNLINK_DONE 33
#define RUST_ANON_VMA_STATE_STAGE_COUNT 34

#define RUST_ANON_VMA_STATE_FAIL_PREPARE_CHAIN 0
#define RUST_ANON_VMA_STATE_FAIL_PREPARE_ANON 1
#define RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_FIRST 2
#define RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_SECOND 3
#define RUST_ANON_VMA_STATE_FAIL_FORK_ANON 4
#define RUST_ANON_VMA_STATE_FAIL_FORK_CHAIN 5

#ifdef CONFIG_ANON_VMA_STATE_KUNIT_TEST

void rust_anon_vma_state_test_reset(void);
u32 rust_anon_vma_state_test_count(u32 stage);
u32 rust_anon_vma_state_test_failure_count(void);
void rust_anon_vma_state_test_fail_next(u32 failure, void *scope);
u32 rust_anon_vma_state_test_last_stage(void);
u32 rust_anon_vma_state_test_last_failure(void);

#endif /* CONFIG_ANON_VMA_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_ANON_VMA_STATE */

/*
 * Focused test bridge. It observes the selected production implementation and
 * uses the actual direct entries; no production caller or inverse build
 * contains these helpers.
 */
#ifdef CONFIG_ANON_VMA_STATE_KUNIT_TEST

struct anon_vma_state_test_snapshot {
	struct anon_vma *active;
	struct anon_vma *root;
	struct anon_vma *parent;
	unsigned long chain_count;
	unsigned long num_children;
	unsigned long num_active_vmas;
	int refcount;
	bool tree_empty;
	bool root_is_self;
};

int anon_vma_state_test_add_vma(struct mm_struct *mm, unsigned long start,
				unsigned long end, unsigned long flags,
				unsigned long pgoff, unsigned long anon_pgoff,
				struct vm_area_struct **out);
struct vm_area_struct *anon_vma_state_test_vma(struct mm_struct *mm,
					       unsigned long start);
int anon_vma_state_test_prepare(struct vm_area_struct *vma);
struct anon_vma *anon_vma_state_test_find_mergeable(struct vm_area_struct *vma);
struct vm_area_struct *anon_vma_state_test_clone(struct vm_area_struct *src,
						 unsigned int operation);
struct vm_area_struct *anon_vma_state_test_fork(struct vm_area_struct *src,
						struct mm_struct *dst_mm);
void anon_vma_state_test_unlink(struct vm_area_struct *vma);
void anon_vma_state_test_free_vma(struct vm_area_struct *vma);
void anon_vma_state_test_snapshot(struct vm_area_struct *vma,
				  struct anon_vma_state_test_snapshot *snapshot);

#endif /* CONFIG_ANON_VMA_STATE_KUNIT_TEST */

#endif /* _LINUX_ANON_VMA_STATE_RUST_H */
