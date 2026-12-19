/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_NUMA_BALANCE_STATE_RUST_H
#define _LINUX_SCHED_NUMA_BALANCE_STATE_RUST_H

#include <linux/refcount_types.h>
#include <linux/spinlock_types.h>
#include <linux/types.h>

struct callback_head;
struct cpumask;
struct folio;
struct mm_struct;
struct pglist_data;
struct rq;
struct sched_domain;
struct task_struct;
struct vma_iterator;
struct vma_numab_state;
struct vm_area_struct;
struct zone;

#ifdef CONFIG_NUMA_BALANCING

/*
 * Retained NUMA group and placement layouts. Rust uses the generated views
 * while C retains the allocator, intrusive locks, RCU lifetime, and the
 * shared array representation.
 */
struct numa_group {
	refcount_t refcount;
	spinlock_t lock; /* nr_tasks, tasks */
	int nr_tasks;
	pid_t gid;
	int active_nodes;
	struct rcu_head rcu;
	unsigned long total_faults;
	unsigned long max_faults_cpu;
	/*
	 * faults[] array is split into two regions: faults_mem and faults_cpu.
	 *
	 * Faults_cpu is used to decide whether memory should move
	 * towards the CPU. As a consequence, these stats are weighted
	 * more by CPU use than by memory faults.
	 */
	unsigned long faults[];
};

enum numa_type { node_has_spare = 0, node_fully_busy, node_overloaded };

struct numa_stats {
	unsigned long load;
	unsigned long runnable;
	unsigned long util;
	unsigned long compute_capacity;
	unsigned int nr_running;
	unsigned int weight;
	enum numa_type node_type;
	int idle_cpu;
};

struct task_numa_env {
	struct task_struct *p;
	int src_cpu;
	int src_nid;
	int dst_cpu;
	int dst_nid;
	int imb_numa_nr;
	struct numa_stats src_stats;
	struct numa_stats dst_stats;
	int imbalance_pct;
	int dist;
	struct task_struct *best_task;
	long best_imp;
	int best_cpu;
};

#endif /* CONFIG_NUMA_BALANCING */

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE

#define RUST_SCHED_NUMA_FAULT_TYPES 2U
#define RUST_SCHED_NUMA_FAULT_STATS 4U
#define RUST_SCHED_NUMA_FAULT_BUCKETS 8U
#define RUST_SCHED_NUMA_STAT_MEM 0U
#define RUST_SCHED_NUMA_STAT_CPU 1U
#define RUST_SCHED_NUMA_STAT_MEMBUF 2U
#define RUST_SCHED_NUMA_STAT_CPUBUF 3U
#define RUST_SCHED_NUMA_TOPOLOGY_DIRECT 0
#define RUST_SCHED_NUMA_TOPOLOGY_GLUELESS 1
#define RUST_SCHED_NUMA_TOPOLOGY_BACKPLANE 2
#define RUST_SCHED_NUMA_MAX_SCAN_WINDOW 2560U
#define RUST_SCHED_NUMA_ACTIVE_NODE_FRACTION 3U
#define RUST_SCHED_NUMA_PERIOD_SLOTS 10
#define RUST_SCHED_NUMA_PERIOD_THRESHOLD 7
#define RUST_SCHED_NUMA_MIGRATION_ADJUST_STEPS 16U
#define RUST_SCHED_NUMA_SMALLIMP 30
#define RUST_SCHED_NUMA_TNF_MIGRATED 0x01
#define RUST_SCHED_NUMA_TNF_NO_GROUP 0x02
#define RUST_SCHED_NUMA_TNF_SHARED 0x04
#define RUST_SCHED_NUMA_TNF_FAULT_LOCAL 0x08
#define RUST_SCHED_NUMA_TNF_MIGRATE_FAIL 0x10
#define RUST_SCHED_NUMA_SKIP_UNSUITABLE 0
#define RUST_SCHED_NUMA_SKIP_SHARED_RO 1
#define RUST_SCHED_NUMA_SKIP_INACCESSIBLE 2
#define RUST_SCHED_NUMA_SKIP_SCAN_DELAY 3
#define RUST_SCHED_NUMA_SKIP_PID_INACTIVE 4
#define RUST_SCHED_NUMA_SKIP_IGNORE_PID 5
#define RUST_SCHED_NUMA_SKIP_SEQ_COMPLETED 6

void account_numa_enqueue(struct rq *rq, struct task_struct *p);
void account_numa_dequeue(struct rq *rq, struct task_struct *p);
pid_t task_numa_group_id(struct task_struct *p);
bool should_numa_migrate_memory(struct task_struct *p, struct folio *folio,
				int src_nid, int dst_cpu);
int task_numa_migrate(struct task_struct *p);
void numa_migrate_preferred(struct task_struct *p);
void task_numa_placement(struct task_struct *p);
void task_numa_free(struct task_struct *p, bool final);
void task_numa_fault(int last_cpupid, int mem_node, int pages, int flags);
void task_numa_work(struct callback_head *work);
void init_numa_balancing(u64 init_flags, struct task_struct *p);
void task_tick_numa(struct rq *rq, struct task_struct *curr);
void update_scan_period(struct task_struct *p, int new_cpu);

/* Retained clock, topology, and scheduler queries. */
int rust_helper_sched_numa_nr_cpu_ids(void);
int rust_helper_sched_numa_nr_node_ids(void);
unsigned int rust_helper_sched_numa_page_shift(void);
unsigned long rust_helper_sched_numa_jiffies(void);
unsigned int rust_helper_sched_numa_jiffies_to_msecs(unsigned long j);
unsigned long rust_helper_sched_numa_msecs_to_jiffies(unsigned int msecs);
u64 rust_helper_sched_numa_tick_nsec(void);
unsigned int rust_helper_sched_numa_hz(void);
u64 rust_helper_sched_numa_load_avg_max(void);
u32 rust_helper_sched_numa_scan_period_min(void);
u32 rust_helper_sched_numa_scan_period_max(void);
u32 rust_helper_sched_numa_scan_size(void);
u32 rust_helper_sched_numa_scan_delay(void);
u32 rust_helper_sched_numa_hot_threshold(void);
u32 rust_helper_sched_numa_promote_rate_limit(void);
int rust_helper_sched_numa_mode(void);
bool rust_helper_sched_numa_time_before(unsigned long a, unsigned long b);
bool rust_helper_sched_numa_time_after(unsigned long a, unsigned long b);
int rust_helper_sched_numa_topology_type(void);
int rust_helper_sched_numa_max_distance(void);
int rust_helper_sched_numa_node_distance(int src, int dst);
bool rust_helper_sched_numa_find_distance(int distance);
bool rust_helper_sched_numa_node_online(int nid);
bool rust_helper_sched_numa_node_has_cpu(int nid);
bool rust_helper_sched_numa_node_has_memory(int nid);
bool rust_helper_sched_numa_node_is_toptier(int nid);
int rust_helper_sched_numa_nearest_cpu_node(int nid);

/* Retained task, RCU, reference, and NUMA-group primitives. */
struct task_struct *rust_helper_sched_numa_current(void);
int rust_helper_sched_numa_cpu_to_node(int cpu);
int rust_helper_sched_numa_task_node(const struct task_struct *task);
int rust_helper_sched_numa_task_cpu(const struct task_struct *task);
bool rust_helper_sched_numa_static_enabled(void);
bool rust_helper_sched_numa_task_can_run(const struct task_struct *task,
					 int cpu);
void rust_helper_sched_numa_rcu_read_lock(void);
void rust_helper_sched_numa_rcu_read_unlock(void);
struct numa_group *
rust_helper_sched_numa_task_group_curr(const struct task_struct *task);
struct numa_group *
rust_helper_sched_numa_task_group_rcu(const struct task_struct *task);
struct numa_group *
rust_helper_sched_numa_task_group_raw(const struct task_struct *task);
void rust_helper_sched_numa_task_group_store(struct task_struct *task,
					     struct numa_group *group);
void rust_helper_sched_numa_task_group_clear(struct task_struct *task);
void rust_helper_sched_numa_group_lock_init(struct numa_group *group);
void rust_helper_sched_numa_group_lock_irq(struct numa_group *group);
void rust_helper_sched_numa_group_unlock_irq(struct numa_group *group);
void rust_helper_sched_numa_group_lock_nested(struct numa_group *group);
void rust_helper_sched_numa_group_unlock(struct numa_group *group);
void rust_helper_sched_numa_group_lock_irqsave(struct numa_group *group,
					       unsigned long *flags);
void rust_helper_sched_numa_group_unlock_irqrestore(struct numa_group *group,
						    unsigned long flags);
unsigned int
rust_helper_sched_numa_refcount_read(const struct numa_group *group);
void rust_helper_sched_numa_refcount_set(struct numa_group *group,
					 unsigned int value);
bool rust_helper_sched_numa_refcount_inc(struct numa_group *group);
bool rust_helper_sched_numa_refcount_dec_and_test(struct numa_group *group);
struct numa_group *rust_helper_sched_numa_alloc_group(unsigned int size);
void rust_helper_sched_numa_free_group_rcu(struct numa_group *group);
unsigned long rust_helper_sched_numa_task_fault(const struct task_struct *task,
						unsigned int index);
void rust_helper_sched_numa_task_fault_set(struct task_struct *task,
					   unsigned int index,
					   unsigned long value);
unsigned long rust_helper_sched_numa_group_fault(const struct numa_group *group,
						 unsigned int index);
void rust_helper_sched_numa_group_fault_set(struct numa_group *group,
					    unsigned int index,
					    unsigned long value);
unsigned long *rust_helper_sched_numa_alloc_faults(unsigned int count);
void rust_helper_sched_numa_free_faults(unsigned long *faults);

/*
 * Retained CPU-prefix, folio, and memory-tier primitives.
 */
int rust_helper_sched_numa_cpu_pid_to_cpupid(int cpu, pid_t pid);
bool rust_helper_sched_numa_cpupid_valid(int cpupid);
bool rust_helper_sched_numa_cpupid_first(int cpupid);
bool rust_helper_sched_numa_cpupid_unset(int cpupid);
bool rust_helper_sched_numa_cpupid_matches(const struct task_struct *task,
					   int cpupid);
int rust_helper_sched_numa_cpupid_cpu(int cpupid);
int rust_helper_sched_numa_cpupid_node(int cpupid);
bool rust_helper_sched_numa_folio_access_time(const struct folio *folio);
unsigned int rust_helper_sched_numa_folio_nr_pages(const struct folio *folio);
int rust_helper_sched_numa_folio_xchg_cpupid(struct folio *folio, int cpupid);
int rust_helper_sched_numa_folio_xchg_access_time(struct folio *folio,
						  int access_time);
unsigned int rust_helper_sched_numa_page_access_time_mask(void);
struct pglist_data *rust_helper_sched_numa_node_data(int nid);
unsigned long
rust_helper_sched_numa_pgdat_present_pages(const struct pglist_data *pgdat);
int rust_helper_sched_numa_pgdat_nr_zones(const struct pglist_data *pgdat);
struct zone *rust_helper_sched_numa_pgdat_zone(struct pglist_data *pgdat,
					       int index);
bool rust_helper_sched_numa_zone_populated(const struct zone *zone);
bool rust_helper_sched_numa_zone_watermark_ok(const struct zone *zone,
					      unsigned long enough_wmark);
void rust_helper_sched_numa_mod_promote_candidate(struct pglist_data *pgdat,
						  long pages);
void rust_helper_sched_numa_mod_promote_candidate_nrl(struct pglist_data *pgdat,
						      long pages);
unsigned long
rust_helper_sched_numa_promote_candidate(const struct pglist_data *pgdat);
unsigned int
rust_helper_sched_numa_cmpxchg_rate_start(struct pglist_data *pgdat,
					  unsigned int old, unsigned int new);
unsigned int rust_helper_sched_numa_cmpxchg_threshold_start(
	struct pglist_data *pgdat, unsigned int old, unsigned int new);

/* Retained scheduler statistics, migration, and topology primitives. */
unsigned long rust_helper_sched_numa_task_h_load(struct task_struct *task);
unsigned long rust_helper_sched_numa_cpu_load(struct rq *rq);
unsigned long rust_helper_sched_numa_cpu_runnable(struct rq *rq);
unsigned long rust_helper_sched_numa_cpu_util_cfs(int cpu);
unsigned long rust_helper_sched_numa_capacity_of(int cpu);
unsigned int rust_helper_sched_numa_rq_nr_running(const struct rq *rq);
unsigned int rust_helper_sched_numa_rq_h_nr_runnable(const struct rq *rq);
unsigned int rust_helper_sched_numa_rq_nr_numa_running(const struct rq *rq);
void rust_helper_sched_numa_rq_set_nr_numa_running(struct rq *rq,
						   unsigned int value);
unsigned int
rust_helper_sched_numa_rq_nr_preferred_running(const struct rq *rq);
void rust_helper_sched_numa_rq_set_nr_preferred_running(struct rq *rq,
							unsigned int value);
unsigned int rust_helper_sched_numa_rq_migrate_on(const struct rq *rq);
bool rust_helper_sched_numa_idle_cpu(int cpu);
int rust_helper_sched_numa_adjust_imbalance(int imbalance, int dst_running,
					    int imb_numa_nr);
int rust_helper_sched_numa_xchg_migrate_on(struct rq *rq, int value);
void rust_helper_sched_numa_store_migrate_on(struct rq *rq, int value);
struct cpumask *rust_helper_sched_numa_node_cpumask(int nid);
unsigned int rust_helper_sched_numa_cpumask_weight(const struct cpumask *mask);
bool rust_helper_sched_numa_cpumask_test(const struct cpumask *mask, int cpu);
struct sched_domain *rust_helper_sched_numa_sd(int cpu);
bool rust_helper_sched_numa_smt_active(void);
bool rust_helper_sched_numa_test_idle_cores(int cpu);
bool rust_helper_sched_numa_is_core_idle(int cpu);
void rust_helper_sched_numa_set_preferred(struct task_struct *task, int nid);
int rust_helper_sched_numa_migrate_task(struct task_struct *task, int cpu);
int rust_helper_sched_numa_migrate_swap(struct task_struct *task,
					struct task_struct *swap, int dst_cpu,
					int src_cpu);
struct task_struct *rust_helper_sched_numa_cpu_curr(int cpu);
struct rq *rust_helper_sched_numa_cpu_rq(int cpu);
void rust_helper_sched_numa_get_task(struct task_struct *task);
void rust_helper_sched_numa_put_task(struct task_struct *task);
bool rust_helper_sched_numa_same_mm(struct task_struct *dst,
				    struct task_struct *src);
unsigned long
rust_helper_sched_numa_group_faults_private(const struct numa_group *group);
unsigned long
rust_helper_sched_numa_group_faults_shared(const struct numa_group *group);

/* Retained memory-map, VMA, task-work, and page-table primitives. */
unsigned long rust_helper_sched_numa_mm_rss(const struct mm_struct *mm);
int rust_helper_sched_numa_mm_users(const struct mm_struct *mm);
int rust_helper_sched_numa_current_threads(void);
bool rust_helper_sched_numa_cpuset_single_node(void);
void rust_helper_sched_numa_trace_cpuset_skip(void);
bool rust_helper_sched_numa_mmap_read_trylock(struct mm_struct *mm);
void rust_helper_sched_numa_mmap_read_unlock(struct mm_struct *mm);
unsigned long rust_helper_sched_numa_mm_next_scan(const struct mm_struct *mm);
void rust_helper_sched_numa_mm_set_next_scan(struct mm_struct *mm,
					     unsigned long value);
unsigned long rust_helper_sched_numa_mm_scan_offset(const struct mm_struct *mm);
void rust_helper_sched_numa_mm_set_scan_offset(struct mm_struct *mm,
					       unsigned long value);
int rust_helper_sched_numa_mm_scan_seq(const struct mm_struct *mm);
void rust_helper_sched_numa_mm_set_scan_seq(struct mm_struct *mm, int value);
bool rust_helper_sched_numa_try_cmpxchg_next_scan(struct mm_struct *mm,
						  unsigned long *old,
						  unsigned long new);
bool rust_helper_sched_numa_vma_migratable(const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_policy_mof(const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_is_hugetlb(const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_mixedmap(const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_shared_readonly(
	const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_accessible(const struct vm_area_struct *vma);
bool rust_helper_sched_numa_vma_pid_active(const struct mm_struct *mm,
					   const struct vm_area_struct *vma);
unsigned long
rust_helper_sched_numa_vma_start(const struct vm_area_struct *vma);
unsigned long rust_helper_sched_numa_vma_end(const struct vm_area_struct *vma);
void rust_helper_sched_numa_trace_vma_skip(const struct mm_struct *mm,
					   const struct vm_area_struct *vma,
					   int reason);
void rust_helper_sched_numa_vma_iter_init(struct vma_iterator *iter,
					  struct mm_struct *mm,
					  unsigned long start);
void rust_helper_sched_numa_vma_iter_set(struct vma_iterator *iter,
					 unsigned long start);
struct vm_area_struct *
rust_helper_sched_numa_vma_iter_next(struct vma_iterator *iter);
struct vma_numab_state *rust_helper_sched_numa_alloc_vma_state(void);
void rust_helper_sched_numa_free_vma_state(struct vma_numab_state *state);
bool rust_helper_sched_numa_cmpxchg_vma_state(struct vm_area_struct *vma,
					      struct vma_numab_state *state);
unsigned long
rust_helper_sched_numa_change_prot_numa(struct vm_area_struct *vma,
					unsigned long start, unsigned long end);
unsigned long rust_helper_sched_numa_scan_end(unsigned long start,
					      unsigned long pages,
					      unsigned long vma_end);
void rust_helper_sched_numa_cond_resched(void);
void rust_helper_sched_numa_init_task_work(
	struct callback_head *work, void (*function)(struct callback_head *));
int rust_helper_sched_numa_task_work_add(struct task_struct *task,
					 struct callback_head *work);
struct task_struct *
rust_helper_sched_numa_task_from_work(struct callback_head *work);

/* Retained warnings and trace callbacks. */
void rust_helper_sched_numa_warn_once(bool condition);
bool rust_helper_sched_numa_irqs_disabled(void);
void rust_helper_sched_numa_trace_stick(struct task_struct *task, int src_cpu,
					struct task_struct *swap, int dst_cpu);

/* Native policy queries retained for adjacent scheduler load-balance code. */
unsigned long rust_sched_numa_task_weight(struct task_struct *task, int nid,
					  int distance);
unsigned long rust_sched_numa_group_weight(struct task_struct *task, int nid,
					   int distance);

/* Retained operations on unrelated scheduler-cache and task accounting. */
void rust_helper_sched_numa_update_footprint(struct task_struct *task,
					     long diff);

#endif /* CONFIG_RUST_SCHED_NUMA_BALANCE_STATE */

#ifdef CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST

#define RUST_SCHED_NUMA_TEST_STAGE_ENTRY 0U
#define RUST_SCHED_NUMA_TEST_STAGE_PROGRESS 1U
#define RUST_SCHED_NUMA_TEST_STAGE_ROLLBACK 2U
#define RUST_SCHED_NUMA_TEST_STAGE_COMPLETE 3U
#define RUST_SCHED_NUMA_TEST_STAGE_COUNT 4U

#define RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE 1U
#define RUST_SCHED_NUMA_TEST_ENTRY_DEQUEUE 2U
#define RUST_SCHED_NUMA_TEST_ENTRY_GROUP_ID 3U
#define RUST_SCHED_NUMA_TEST_ENTRY_SHOULD_MIGRATE 4U
#define RUST_SCHED_NUMA_TEST_ENTRY_MIGRATE 5U
#define RUST_SCHED_NUMA_TEST_ENTRY_MIGRATE_PREFERRED 6U
#define RUST_SCHED_NUMA_TEST_ENTRY_PLACEMENT 7U
#define RUST_SCHED_NUMA_TEST_ENTRY_FREE 8U
#define RUST_SCHED_NUMA_TEST_ENTRY_FAULT 9U
#define RUST_SCHED_NUMA_TEST_ENTRY_WORK 10U
#define RUST_SCHED_NUMA_TEST_ENTRY_INIT 11U
#define RUST_SCHED_NUMA_TEST_ENTRY_TICK 12U
#define RUST_SCHED_NUMA_TEST_ENTRY_UPDATE_SCAN 13U
#define RUST_SCHED_NUMA_TEST_ENTRY_COUNT 13U

#define RUST_SCHED_NUMA_TEST_NODE_HAS_SPARE 0U
#define RUST_SCHED_NUMA_TEST_NODE_FULLY_BUSY 1U
#define RUST_SCHED_NUMA_TEST_NODE_OVERLOADED 2U

struct rust_sched_numa_test_account_plan {
	u32 numa;
	u32 preferred;
};

struct rust_sched_numa_test_scan_input {
	u32 period;
	unsigned long local;
	unsigned long remote;
	unsigned long shared;
	unsigned long private;
	unsigned long failed;
	u32 minimum;
	u32 maximum;
	u32 period_maximum;
};

struct rust_sched_numa_test_scan_plan {
	u32 period;
	bool update_deadline;
};

struct rust_sched_numa_test_budget {
	long pages;
	long virtual_pages;
};

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE

void rust_sched_numa_test_reset(void);
void rust_sched_numa_test_scope(bool isolated);
void rust_sched_numa_test_capture(bool active);
void rust_sched_numa_test_fail_next(u32 entry, u32 stage);
u32 rust_sched_numa_test_failure_count(void);
u32 rust_sched_numa_test_count(u32 entry, u32 stage);
bool rust_sched_numa_test_state_clear(void);
void rust_sched_numa_test_exercise(u32 entry);
void rust_sched_numa_test_observe_all(void);

#ifdef CONFIG_NUMA_BALANCING

u32 rust_sched_numa_test_scan_windows(u32 scan_size, unsigned long rss,
				      u32 page_shift);
u32 rust_sched_numa_test_scaled_scan_period(u32 base, unsigned long refs,
					    unsigned long shared,
					    unsigned long private);
struct rust_sched_numa_test_scan_plan
rust_sched_numa_test_scan_period(struct rust_sched_numa_test_scan_input input);
struct rust_sched_numa_test_account_plan
rust_sched_numa_test_account_plan(int preferred, int node, bool enqueue);
u32 rust_sched_numa_test_classify(unsigned long compute_capacity,
				  unsigned long util, unsigned long runnable,
				  u32 nr_running, u32 weight,
				  int imbalance_pct);
bool rust_sched_numa_test_load_too_imbalanced(long src_load, long dst_load,
					      long src_capacity,
					      long dst_capacity,
					      long original_src_load,
					      long original_dst_load);
unsigned long
rust_sched_numa_test_scaled_cpu_faults(u64 runtime, u64 period,
				       unsigned long buffered_cpu,
				       unsigned long total_faults);
struct rust_sched_numa_test_budget
rust_sched_numa_test_update_scan_budget(long pages, long virtual_pages,
					long scanned_pages,
					unsigned long pte_updates);
int rust_sched_numa_test_correct_idle_cpu(int cpu, int best_cpu, bool cpu_idle,
					  bool best_cpu_idle);
bool rust_sched_numa_test_compare_stop(bool may_move, bool selected_is_null,
				       int best_cpu, bool best_cpu_idle,
				       bool best_task_present,
				       int best_task_preferred, int src_nid);

#endif /* CONFIG_NUMA_BALANCING */

#endif /* CONFIG_RUST_SCHED_NUMA_BALANCE_STATE */

#endif /* CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST */

#endif /* _LINUX_SCHED_NUMA_BALANCE_STATE_RUST_H */
