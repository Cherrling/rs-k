/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_OOM_KILL_STATE_RUST_H
#define _LINUX_OOM_KILL_STATE_RUST_H

#include <linux/maple_tree.h>
#include <linux/memcontrol.h>
#include <linux/mm.h>
#include <linux/notifier.h>
#include <linux/oom.h>
#include <linux/sched.h>
#include <linux/timer.h>
#include <linux/types.h>
#include <linux/wait.h>

struct pt_regs;

#ifdef CONFIG_RUST_OOM_KILL_STATE

enum {
	RUST_OOM_ENTRY_FIND_TASK_MM = 1,
	RUST_OOM_ENTRY_BADNESS = 2,
	RUST_OOM_ENTRY_EXIT_VICTIM = 3,
	RUST_OOM_ENTRY_KILLER_ENABLE = 4,
	RUST_OOM_ENTRY_KILLER_DISABLE = 5,
	RUST_OOM_ENTRY_REGISTER_NOTIFIER = 6,
	RUST_OOM_ENTRY_UNREGISTER_NOTIFIER = 7,
	RUST_OOM_ENTRY_OUT_OF_MEMORY = 8,
	RUST_OOM_ENTRY_PAGEFAULT = 9,
	RUST_OOM_ENTRY_PROCESS_MRELEASE_X64 = 10,
	RUST_OOM_ENTRY_PROCESS_MRELEASE_IA32 = 11,
	RUST_OOM_STAGE_ENTRY = 0,
	RUST_OOM_STAGE_PROGRESS = 1,
	RUST_OOM_STAGE_ROLLBACK = 2,
	RUST_OOM_STAGE_COMPLETE = 3,

	RUST_OOM_MMF_OOM_SKIP = MMF_OOM_SKIP,
	RUST_OOM_MMF_OOM_REAP_QUEUED = MMF_OOM_REAP_QUEUED,
	RUST_OOM_MMF_UNSTABLE = MMF_UNSTABLE,
	RUST_OOM_VM_HUGETLB = VM_HUGETLB,
	RUST_OOM_VM_PFNMAP = VM_PFNMAP,
	RUST_OOM_VM_SHARED = VM_SHARED,
	RUST_OOM_CONSTRAINT_NONE = CONSTRAINT_NONE,
	RUST_OOM_CONSTRAINT_CPUSET = CONSTRAINT_CPUSET,
	RUST_OOM_CONSTRAINT_MEMORY_POLICY = CONSTRAINT_MEMORY_POLICY,
	RUST_OOM_CONSTRAINT_MEMCG = CONSTRAINT_MEMCG,
};

long __x64_sys_process_mrelease(const struct pt_regs *regs);
#ifdef CONFIG_IA32_EMULATION
long __ia32_sys_process_mrelease(const struct pt_regs *regs);
#endif

struct task_struct *rust_helper_oom_current(void);
struct mm_struct *rust_helper_oom_task_mm(const struct task_struct *task);
void rust_helper_oom_task_lock(struct task_struct *task);
void rust_helper_oom_task_unlock(struct task_struct *task);
int rust_helper_oom_task_oom_score_adj(const struct task_struct *task);
struct mm_struct *rust_helper_oom_task_oom_mm(const struct task_struct *task);
bool rust_helper_oom_task_has_core_state(const struct task_struct *task);
bool rust_helper_oom_task_group_exit(const struct task_struct *task);
bool rust_helper_oom_thread_group_empty(const struct task_struct *task);
bool rust_helper_oom_task_pf_exiting(const struct task_struct *task);
bool rust_helper_oom_task_oom_origin(const struct task_struct *task);
bool rust_helper_oom_task_is_global_init(const struct task_struct *task);
bool rust_helper_oom_task_is_kthread(const struct task_struct *task);
bool rust_helper_oom_task_in_vfork(const struct task_struct *task);
bool rust_helper_oom_task_test_set_tif_memdie(struct task_struct *task);
void rust_helper_oom_task_clear_tif_memdie(struct task_struct *task);
void rust_helper_oom_task_bind_oom_mm(struct task_struct *task,
				      struct mm_struct *mm);
void rust_helper_oom_task_get(struct task_struct *task);
void rust_helper_oom_task_put(struct task_struct *task);
bool rust_helper_oom_same_thread_group(const struct task_struct *left,
				       const struct task_struct *right);
bool rust_helper_oom_process_shares_mm(const struct task_struct *task,
				       const struct mm_struct *mm);
bool rust_helper_oom_task_cpuset_eligible(struct task_struct *task,
					  struct oom_control *oc);
void rust_helper_oom_rcu_read_lock(void);
void rust_helper_oom_rcu_read_unlock(void);
struct task_struct *rust_helper_oom_thread_first(struct task_struct *task);
struct task_struct *rust_helper_oom_thread_next_after(struct task_struct *task);
struct task_struct *rust_helper_oom_process_head(void);
struct task_struct *rust_helper_oom_process_next(struct task_struct *task);
bool rust_helper_oom_fatal_signal_pending_current(void);
void rust_helper_oom_task_thaw(struct task_struct *task);
void rust_helper_oom_trace_mark_victim(struct task_struct *task);
void rust_helper_oom_send_sigkill(struct task_struct *task);

void rust_helper_oom_mm_get(struct mm_struct *mm);
void rust_helper_oom_mm_put(struct mm_struct *mm);
int rust_helper_oom_mm_users(const struct mm_struct *mm);
bool rust_helper_oom_mm_flags_test(const struct mm_struct *mm,
				   unsigned int flag);
void rust_helper_oom_mm_flags_set(struct mm_struct *mm, unsigned int flag);
bool rust_helper_oom_mm_flags_test_and_set(struct mm_struct *mm,
					   unsigned int flag);
unsigned long rust_helper_oom_mm_rss_sum(const struct mm_struct *mm);
unsigned long rust_helper_oom_mm_swapents(const struct mm_struct *mm);
unsigned long rust_helper_oom_mm_pgtables_bytes(const struct mm_struct *mm);
unsigned long rust_helper_oom_page_size(void);
bool rust_helper_oom_mmap_read_trylock(struct mm_struct *mm);
bool rust_helper_oom_mmap_read_lock_killable(struct mm_struct *mm);
void rust_helper_oom_mmap_read_unlock(struct mm_struct *mm);
void rust_helper_oom_mas_rev_init(struct ma_state *mas, struct mm_struct *mm);
struct vm_area_struct *rust_helper_oom_mas_rev_next(struct ma_state *mas);
unsigned long rust_helper_oom_vma_flags(const struct vm_area_struct *vma);
bool rust_helper_oom_vma_is_anonymous(const struct vm_area_struct *vma);
bool rust_helper_oom_zap_vma(struct vm_area_struct *vma);

bool rust_helper_oom_killer_disabled(void);
void rust_helper_oom_killer_set_disabled(bool disabled);
bool rust_helper_oom_mutex_lock_killable(void);
void rust_helper_oom_mutex_unlock(void);
void rust_helper_oom_victims_inc(void);
int rust_helper_oom_victims_dec_return(void);
void rust_helper_oom_victims_wake_all(void);
long rust_helper_oom_victims_wait(long timeout);
void rust_helper_oom_call_notifiers(unsigned long *freed);
int rust_helper_oom_register_notifier(struct notifier_block *nb);
int rust_helper_oom_unregister_notifier(struct notifier_block *nb);
int rust_helper_oom_sysctl_panic(void);
int rust_helper_oom_sysctl_allocating_task(void);
void rust_helper_oom_warn_if_disabled(void);

struct mem_cgroup *rust_helper_oom_oc_memcg(const struct oom_control *oc);
struct zonelist *rust_helper_oom_oc_zonelist(const struct oom_control *oc);
const nodemask_t *rust_helper_oom_oc_nodemask(const struct oom_control *oc);
void rust_helper_oom_oc_set_nodemask(struct oom_control *oc,
				     const nodemask_t *nodemask);
unsigned int rust_helper_oom_oc_gfp_mask(const struct oom_control *oc);
int rust_helper_oom_oc_order(const struct oom_control *oc);
unsigned long rust_helper_oom_oc_totalpages(const struct oom_control *oc);
void rust_helper_oom_oc_set_totalpages(struct oom_control *oc,
				       unsigned long totalpages);
struct task_struct *rust_helper_oom_oc_chosen(const struct oom_control *oc);
void rust_helper_oom_oc_set_chosen(struct oom_control *oc,
				   struct task_struct *chosen);
long rust_helper_oom_oc_chosen_points(const struct oom_control *oc);
void rust_helper_oom_oc_set_chosen_points(struct oom_control *oc, long points);
unsigned int rust_helper_oom_oc_constraint(const struct oom_control *oc);
void rust_helper_oom_oc_set_constraint(struct oom_control *oc,
				       unsigned int constraint);

unsigned long rust_helper_oom_memcg_max(struct mem_cgroup *memcg);
unsigned long rust_helper_oom_totalram_pages(void);
unsigned long rust_helper_oom_total_swap_pages(void);
unsigned int rust_helper_oom_gfp_zone(unsigned int gfp_mask);
bool rust_helper_oom_gfp_has_fs(unsigned int gfp_mask);
bool rust_helper_oom_gfp_thisnode(unsigned int gfp_mask);
bool rust_helper_oom_memory_nodes_subset(const nodemask_t *mask);
unsigned long rust_helper_oom_nodemask_present_pages(const nodemask_t *mask);
bool rust_helper_oom_zonelist_cpuset_limited(struct zonelist *zonelist,
					     unsigned int highest_zoneidx,
					     const nodemask_t *nodemask,
					     unsigned int gfp_mask);
unsigned long rust_helper_oom_cpuset_current_present_pages(void);
int rust_helper_oom_score_adj_min(void);

void rust_helper_oom_memcg_scan_tasks(struct mem_cgroup *memcg,
				      int (*visitor)(struct task_struct *,
						     void *),
				      void *arg);
struct mem_cgroup *
rust_helper_oom_memcg_get_oom_group(struct task_struct *victim,
				    struct mem_cgroup *memcg);
void rust_helper_oom_memcg_put(struct mem_cgroup *memcg);
void rust_helper_oom_memcg_group_kill_event(struct mem_cgroup *memcg);
void rust_helper_oom_memcg_print_group(struct mem_cgroup *memcg);
void rust_helper_oom_count_kill(struct mm_struct *mm);
bool rust_helper_oom_memcg_synchronize(void);

bool rust_helper_oom_task_ratelimit(void);
void rust_helper_oom_dump_header(struct oom_control *oc);
void rust_helper_oom_dump_victim(struct oom_control *oc,
				 struct task_struct *victim);
void rust_helper_oom_log_victim_exiting(const char *message,
					const struct task_struct *victim);
void rust_helper_oom_log_killed(const char *message,
				const struct task_struct *victim,
				const struct mm_struct *mm);
void rust_helper_oom_log_mm_pinned(const struct task_struct *victim,
				   const struct task_struct *pinned);
void rust_helper_oom_log_no_killable(void);
__noreturn void rust_helper_oom_panic(bool compulsory);
__noreturn void rust_helper_oom_panic_deadlock(void);
void rust_helper_oom_log_enabled(void);
void rust_helper_oom_log_disabled(void);
void rust_helper_oom_pagefault_log(void);

void rust_helper_oom_reaper_set_freezable(void);
void rust_helper_oom_reaper_wait(void);
void rust_helper_oom_reaper_lock_irq(void);
void rust_helper_oom_reaper_unlock_irq(void);
unsigned long rust_helper_oom_reaper_lock_irqsave(void);
void rust_helper_oom_reaper_unlock_irqrestore(unsigned long flags);
struct task_struct *rust_helper_oom_reaper_list(void);
void rust_helper_oom_reaper_list_set(struct task_struct *task);
struct task_struct *
rust_helper_oom_task_reaper_next(const struct task_struct *task);
void rust_helper_oom_task_reaper_next_set(struct task_struct *task,
					  struct task_struct *next);
void rust_helper_oom_reaper_wake_up(void);
void rust_helper_oom_reaper_trace_wake(struct task_struct *task);
struct task_struct *rust_helper_oom_task_from_timer(struct timer_list *timer);
void rust_helper_oom_reaper_timer_start(struct task_struct *task,
					void (*callback)(struct timer_list *));
void rust_helper_oom_reaper_schedule_retry(void);
void rust_helper_oom_reaper_trace_skip(struct task_struct *task);
void rust_helper_oom_reaper_trace_start(struct task_struct *task);
void rust_helper_oom_reaper_trace_finish(struct task_struct *task);
void rust_helper_oom_log_reap_success(const struct task_struct *task,
				      const struct mm_struct *mm);
void rust_helper_oom_log_reap_failed(struct task_struct *task);

long rust_helper_oom_pidfd_get_task(int pidfd, unsigned int *flags,
				    struct task_struct **task);

int rust_oom_reaper(void *unused);
void rust_oom_wake_reaper(struct timer_list *timer);
int rust_oom_evaluate_task(struct task_struct *task, void *arg);
int rust_oom_kill_memcg_member(struct task_struct *task, void *message);

#ifdef CONFIG_OOM_KILL_STATE_KUNIT_TEST

void rust_oom_kill_state_test_reset(void);
void rust_oom_kill_state_test_schedule_bypass(u32 count);
void rust_oom_kill_state_test_fail_next(u32 entry);
void rust_oom_kill_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_oom_kill_state_test_failures(void);
u32 rust_oom_kill_state_test_count(u32 entry, u32 stage);
s64 rust_oom_kill_state_test_run(u32 entry);
bool rust_oom_kill_state_test_policy(void);
bool rust_oom_kill_state_test_state_clear(void);
bool rust_oom_kill_state_test_current_thread(void);

#endif /* CONFIG_OOM_KILL_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_OOM_KILL_STATE */

#endif /* _LINUX_OOM_KILL_STATE_RUST_H */
