/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MAPLE_TREE_ENTRY_STATE_RUST_H
#define _LINUX_MAPLE_TREE_ENTRY_STATE_RUST_H

#include <linux/maple_tree.h>
#include <linux/types.h>

#ifdef CONFIG_RUST_MAPLE_TREE_ENTRY_STATE

bool rust_helper_maple_tree_entry_state_external_lock(const struct maple_tree *mt);
void rust_helper_maple_tree_entry_state_lock(struct maple_tree *mt);
void rust_helper_maple_tree_entry_state_unlock(struct maple_tree *mt);
bool rust_helper_maple_tree_entry_state_gfp_allow_blocking(gfp_t gfp);
gfp_t rust_helper_maple_tree_entry_state_gfp_nofail(void);
void rust_helper_maple_tree_entry_state_might_alloc(void);
void rust_helper_maple_tree_entry_state_bad_store(const struct ma_state *mas,
						  void *entry);
void rust_helper_maple_tree_entry_state_set_error(struct ma_state *mas, int err);
void rust_helper_maple_tree_entry_state_descend(struct ma_wr_state *wr_mas);
void rust_helper_maple_tree_entry_state_destroy(struct ma_state *mas);

#ifdef CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST

#define RUST_MAPLE_TREE_ENTRY_STATE_NEXT		1
#define RUST_MAPLE_TREE_ENTRY_STATE_NEXT_RANGE		2
#define RUST_MAPLE_TREE_ENTRY_STATE_PREV		3
#define RUST_MAPLE_TREE_ENTRY_STATE_PREV_RANGE		4
#define RUST_MAPLE_TREE_ENTRY_STATE_FIND		5
#define RUST_MAPLE_TREE_ENTRY_STATE_FIND_RANGE		6
#define RUST_MAPLE_TREE_ENTRY_STATE_FIND_REV		7
#define RUST_MAPLE_TREE_ENTRY_STATE_FIND_RANGE_REV	8
#define RUST_MAPLE_TREE_ENTRY_STATE_PREALLOCATE		9
#define RUST_MAPLE_TREE_ENTRY_STATE_STORE		10
#define RUST_MAPLE_TREE_ENTRY_STATE_STORE_GFP		11
#define RUST_MAPLE_TREE_ENTRY_STATE_STORE_PREALLOC	12
#define RUST_MAPLE_TREE_ENTRY_STATE_ERASE		13
#define RUST_MAPLE_TREE_ENTRY_STATE_DESTROY		14

#define RUST_MAPLE_TREE_ENTRY_STATE_STAGE_ENTRY		0
#define RUST_MAPLE_TREE_ENTRY_STATE_STAGE_COMPLETE	1

void rust_maple_tree_entry_state_test_reset(void);
void rust_maple_tree_entry_state_test_fail_next(u32 entry);
u32 rust_maple_tree_entry_state_test_failures(void);
u32 rust_maple_tree_entry_state_test_count(u32 entry, u32 stage);

#endif /* CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_MAPLE_TREE_ENTRY_STATE */

#endif /* _LINUX_MAPLE_TREE_ENTRY_STATE_RUST_H */
