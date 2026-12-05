/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_TOPOLOGY_RUST_H
#define _LINUX_SCHED_TOPOLOGY_RUST_H

#include <linux/cpumask.h>
#include <linux/types.h>

struct cpumask;

void sched_update_numa(int cpu, bool online);
void sched_domains_numa_masks_set(unsigned int cpu);
void sched_domains_numa_masks_clear(unsigned int cpu);
int sched_numa_find_closest(const struct cpumask *cpus, int cpu);
int sched_numa_find_nth_cpu(const struct cpumask *cpus, int cpu, int node);
void sched_domains_free_llc_id(int cpu);

#ifdef CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE

int rust_helper_sched_hotplug_cpu_node(unsigned int cpu);
unsigned int rust_helper_sched_hotplug_node_cpu_weight(int node);
int rust_helper_sched_hotplug_numa_levels(void);
bool rust_helper_sched_hotplug_node_has_cpu(int node);
int rust_helper_sched_hotplug_numa_distance(unsigned int level);
void rust_helper_sched_hotplug_topology_reset(void);
void rust_helper_sched_hotplug_topology_init(int offline_node);
bool rust_helper_sched_hotplug_mask_exists(unsigned int level, int node);
void rust_helper_sched_hotplug_mask_set(unsigned int cpu, unsigned int level,
					int node);
void rust_helper_sched_hotplug_mask_clear(unsigned int cpu, unsigned int level,
					  int node);
bool rust_helper_sched_hotplug_masks_present(void);
const struct cpumask *rust_helper_sched_hotplug_mask(unsigned int level, int node);
unsigned int rust_helper_sched_hotplug_nth_and(unsigned int cpu,
					       const struct cpumask *first,
					       const struct cpumask *second);
unsigned int rust_helper_sched_hotplug_nth_and_andnot(unsigned int cpu,
						      const struct cpumask *first,
						      const struct cpumask *second,
						      const struct cpumask *third);
unsigned int rust_helper_sched_hotplug_nth_online(unsigned int cpu,
						  const struct cpumask *cpus);
unsigned int rust_helper_sched_hotplug_weight_and(const struct cpumask *first,
						  const struct cpumask *second);
unsigned int
rust_helper_sched_hotplug_any_and_distribute(const struct cpumask *first,
					     const struct cpumask *second);
int rust_helper_sched_hotplug_nearest_cpu_node(int node);
int rust_helper_sched_hotplug_llc_id(unsigned int cpu);
void rust_helper_sched_hotplug_set_llc_id(unsigned int cpu, int id);
const struct cpumask *rust_helper_sched_hotplug_llc_mask(unsigned int cpu);
void rust_helper_sched_hotplug_clear_llc_slot(unsigned int id);
int rust_helper_sched_hotplug_last_llc_slot(void);
int rust_helper_sched_hotplug_max_lid(void);
void rust_helper_sched_hotplug_set_max_lid(int max_lid);

#define RUST_SCHED_HOTPLUG_LLC_NOOP 0
#define RUST_SCHED_HOTPLUG_LLC_KEEP 1
#define RUST_SCHED_HOTPLUG_LLC_RELEASE 2

#ifdef CONFIG_KUNIT

struct rust_sched_hotplug_hop_state {
	bool found;
	int hop;
	unsigned int weight;
};

#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_ENTRY 0
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_NODE 1
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_FIRST_LAST 2
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_DECISION 3
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_RESET 4
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_INIT 5
#define RUST_SCHED_HOTPLUG_STAGE_UPDATE_RETURN 6
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_ENTRY 7
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_LEVELS 8
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_NODE 9
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_DISTANCE 10
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_STORE 11
#define RUST_SCHED_HOTPLUG_STAGE_MASK_SET_RETURN 12
#define RUST_SCHED_HOTPLUG_STAGE_MASK_CLEAR_ENTRY 13
#define RUST_SCHED_HOTPLUG_STAGE_MASK_CLEAR_LEVELS 14
#define RUST_SCHED_HOTPLUG_STAGE_MASK_CLEAR_EXISTS 15
#define RUST_SCHED_HOTPLUG_STAGE_MASK_CLEAR_STORE 16
#define RUST_SCHED_HOTPLUG_STAGE_MASK_CLEAR_RETURN 17
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_ENTRY 18
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_RCU 19
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_NODE 20
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_MASKS 21
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_HOP 22
#define RUST_SCHED_HOTPLUG_STAGE_CLOSEST_RETURN 23
#define RUST_SCHED_HOTPLUG_STAGE_NTH_ENTRY 24
#define RUST_SCHED_HOTPLUG_STAGE_NTH_NO_NODE 25
#define RUST_SCHED_HOTPLUG_STAGE_NTH_NEAREST 26
#define RUST_SCHED_HOTPLUG_STAGE_NTH_MASKS 27
#define RUST_SCHED_HOTPLUG_STAGE_NTH_SEARCH 28
#define RUST_SCHED_HOTPLUG_STAGE_NTH_SELECT 29
#define RUST_SCHED_HOTPLUG_STAGE_NTH_RETURN 30
#define RUST_SCHED_HOTPLUG_STAGE_FREE_ENTRY 31
#define RUST_SCHED_HOTPLUG_STAGE_FREE_LOCK 32
#define RUST_SCHED_HOTPLUG_STAGE_FREE_LID 33
#define RUST_SCHED_HOTPLUG_STAGE_FREE_SCAN 34
#define RUST_SCHED_HOTPLUG_STAGE_FREE_OWNER 35
#define RUST_SCHED_HOTPLUG_STAGE_FREE_CLEAR_CURRENT 36
#define RUST_SCHED_HOTPLUG_STAGE_FREE_BIT_CLEAR 37
#define RUST_SCHED_HOTPLUG_STAGE_FREE_MAX 38
#define RUST_SCHED_HOTPLUG_STAGE_FREE_UNLOCK 39
#define RUST_SCHED_HOTPLUG_STAGE_FREE_RETURN 40
#define RUST_SCHED_HOTPLUG_STAGE_COMPLETE 41
#define RUST_SCHED_HOTPLUG_STAGE_COUNT 42

bool rust_sched_hotplug_test_edge(unsigned int node_cpu_weight);
struct rust_sched_hotplug_hop_state
rust_sched_hotplug_test_find_hop(const unsigned int *weights,
				 unsigned int levels, unsigned int nth);
unsigned int rust_sched_hotplug_test_llc_decision(int lid, int nr_cpus,
						  bool sibling_owner);
int rust_sched_hotplug_test_adjust_max_lid(bool released, unsigned int last,
					   int max_lid);
bool rust_sched_hotplug_test_observe_stage(unsigned int stage);
void rust_sched_hotplug_test_reset(void);
unsigned int rust_sched_hotplug_test_count(unsigned int stage);
unsigned int rust_sched_hotplug_test_failure_count(void);
void rust_sched_hotplug_test_fail_next(unsigned int stage);
bool rust_sched_hotplug_test_should_fail(unsigned int stage);

#endif /* CONFIG_KUNIT */

#endif /* CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE */

#ifdef CONFIG_SCHED_NUMA_HOTPLUG_KUNIT_TEST

int sched_numa_hotplug_test_levels(void);
bool sched_numa_hotplug_test_mask_test(unsigned int level, int node,
				       unsigned int cpu);
int sched_numa_hotplug_test_llc_id(unsigned int cpu);
void sched_numa_hotplug_test_set_llc_id(unsigned int cpu, int id);
bool sched_numa_hotplug_test_llc_shared(unsigned int cpu);

#endif /* CONFIG_SCHED_NUMA_HOTPLUG_KUNIT_TEST */

#endif /* _LINUX_SCHED_TOPOLOGY_RUST_H */
