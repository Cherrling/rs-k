/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_NUMA_MEMPOLICY_STATE_RUST_H
#define _LINUX_NUMA_MEMPOLICY_STATE_RUST_H

#include <linux/mempolicy.h>
#include <linux/mm.h>
#include <linux/mmzone.h>
#include <linux/nodemask.h>
#include <linux/sched.h>
#include <linux/types.h>

struct task_struct;
struct vm_area_struct;

#ifdef CONFIG_RUST_NUMA_MEMPOLICY_STATE

enum {
	RUST_MEMPOLICY_ENTRY_GET_TASK = 1,
	RUST_MEMPOLICY_ENTRY_GET_VMA_RAW = 2,
	RUST_MEMPOLICY_ENTRY_GET_VMA = 3,
	RUST_MEMPOLICY_ENTRY_REBIND_TASK = 4,
	RUST_MEMPOLICY_ENTRY_REBIND_MM = 5,
	RUST_MEMPOLICY_ENTRY_APPLY_ZONE = 6,
	RUST_MEMPOLICY_ENTRY_OOM_DOMAIN = 7,
	RUST_MEMPOLICY_ENTRY_INIT_NODEMASK = 8,
	RUST_MEMPOLICY_STAGE_ENTRY = 0,
	RUST_MEMPOLICY_STAGE_PROGRESS = 1,
	RUST_MEMPOLICY_STAGE_ROLLBACK = 2,
	RUST_MEMPOLICY_STAGE_COMPLETE = 3,

	RUST_MEMPOLICY_DEFAULT = MPOL_DEFAULT,
	RUST_MEMPOLICY_PREFERRED = MPOL_PREFERRED,
	RUST_MEMPOLICY_BIND = MPOL_BIND,
	RUST_MEMPOLICY_INTERLEAVE = MPOL_INTERLEAVE,
	RUST_MEMPOLICY_LOCAL = MPOL_LOCAL,
	RUST_MEMPOLICY_PREFERRED_MANY = MPOL_PREFERRED_MANY,
	RUST_MEMPOLICY_WEIGHTED_INTERLEAVE = MPOL_WEIGHTED_INTERLEAVE,
	RUST_MEMPOLICY_MAX = MPOL_MAX,
	RUST_MEMPOLICY_F_STATIC_NODES = MPOL_F_STATIC_NODES,
	RUST_MEMPOLICY_F_RELATIVE_NODES = MPOL_F_RELATIVE_NODES,
	RUST_MEMPOLICY_ZONE_MOVABLE = ZONE_MOVABLE,
	RUST_MEMPOLICY_NUMA_NO_NODE = NUMA_NO_NODE,
};

void rust_mempolicy_rebind_policy(struct mempolicy *pol,
				  const nodemask_t *newmask);

struct mempolicy *rust_helper_mempolicy_task_policy(struct task_struct *task);
struct task_struct *rust_helper_mempolicy_current(void);
int rust_helper_mempolicy_numa_node_id(void);
struct mempolicy *rust_helper_mempolicy_preferred_policy(int node);
struct mempolicy *rust_helper_mempolicy_default_policy(void);
unsigned short rust_helper_mempolicy_mode(const struct mempolicy *pol);
unsigned short rust_helper_mempolicy_flags(const struct mempolicy *pol);
bool rust_helper_mempolicy_store_user_nodemask(const struct mempolicy *pol);

struct mempolicy *
rust_helper_mempolicy_vma_policy(const struct vm_area_struct *vma);
bool rust_helper_mempolicy_vma_has_get_policy(const struct vm_area_struct *vma);
struct mempolicy *
rust_helper_mempolicy_vma_call_get_policy(struct vm_area_struct *vma,
					  unsigned long addr, pgoff_t *ilx);
unsigned long
rust_helper_mempolicy_vma_start_pgoff(const struct vm_area_struct *vma);
unsigned long
rust_helper_mempolicy_linear_page_delta(const struct vm_area_struct *vma,
					unsigned long addr);
void rust_helper_mempolicy_vma_start_write(struct vm_area_struct *vma);

void rust_helper_mempolicy_mmap_write_lock(struct mm_struct *mm);
void rust_helper_mempolicy_mmap_write_unlock(struct mm_struct *mm);
void rust_helper_mempolicy_vma_iter_init(struct vma_iterator *vmi,
					 struct mm_struct *mm,
					 unsigned long addr);
struct vm_area_struct *
rust_helper_mempolicy_vma_iter_next(struct vma_iterator *vmi);

void rust_helper_mempolicy_task_lock(struct task_struct *task);
void rust_helper_mempolicy_task_unlock(struct task_struct *task);

nodemask_t *rust_helper_mempolicy_nodes(struct mempolicy *pol);
nodemask_t *rust_helper_mempolicy_user_nodes(struct mempolicy *pol);
nodemask_t *rust_helper_mempolicy_cpuset_nodes(struct mempolicy *pol);
void rust_helper_mempolicy_set_nodes(struct mempolicy *pol,
				     const nodemask_t *nodes);
void rust_helper_mempolicy_set_cpuset(struct mempolicy *pol,
				      const nodemask_t *nodes);
bool rust_helper_mempolicy_nodes_empty(const nodemask_t *nodes);
bool rust_helper_mempolicy_nodes_equal(const nodemask_t *left,
				       const nodemask_t *right);
bool rust_helper_mempolicy_nodes_intersects(const nodemask_t *left,
					    const nodemask_t *right);
void rust_helper_mempolicy_nodes_copy(nodemask_t *dest, const nodemask_t *src);
void rust_helper_mempolicy_nodes_and(nodemask_t *dest, const nodemask_t *left,
				     const nodemask_t *right);
void rust_helper_mempolicy_nodes_remap(nodemask_t *dest,
				       const nodemask_t *nodes,
				       const nodemask_t *oldmask,
				       const nodemask_t *newmask);
void rust_helper_mempolicy_relative_nodemask(nodemask_t *dest,
					     const nodemask_t *user,
					     const nodemask_t *allowed);
void rust_helper_mempolicy_init_nodemask_node(nodemask_t *mask, int node);
const nodemask_t *rust_helper_mempolicy_high_memory_nodes(void);

enum zone_type rust_helper_mempolicy_policy_zone(void);
void rust_helper_mempolicy_bug_on_zone_movable(enum zone_type zone);
__noreturn void rust_helper_mempolicy_bug(void);

#ifdef CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST

void rust_mempolicy_state_test_reset(void);
void rust_mempolicy_state_test_schedule_bypass(u32 count);
void rust_mempolicy_state_test_fail_next(u32 entry);
void rust_mempolicy_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_mempolicy_state_test_failures(void);
u32 rust_mempolicy_state_test_count(u32 entry, u32 stage);
s64 rust_mempolicy_state_test_run(u32 entry);
bool rust_mempolicy_state_test_policy(void);
bool rust_mempolicy_state_test_state_clear(void);
bool rust_mempolicy_state_test_current_thread(void);

#endif /* CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_NUMA_MEMPOLICY_STATE */

#endif /* _LINUX_NUMA_MEMPOLICY_STATE_RUST_H */
