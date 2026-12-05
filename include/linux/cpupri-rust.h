/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CPUPRI_RUST_H
#define _LINUX_CPUPRI_RUST_H

#include <linux/cpupri.h>

struct task_struct;

#ifdef CONFIG_RUST_CPUPRI_TOPOLOGY_MASK_STATE

bool rust_cpupri_alloc_mask(struct cpupri_vec *vec);
void rust_cpupri_free_mask(struct cpupri_vec *vec);
void rust_cpupri_reset_count(struct cpupri_vec *vec);

#define RUST_CPUPRI_TOPOLOGY_STAGE_INIT_ENTRY 0
#define RUST_CPUPRI_TOPOLOGY_STAGE_VECTOR_RESET 1
#define RUST_CPUPRI_TOPOLOGY_STAGE_MASK_ALLOC 2
#define RUST_CPUPRI_TOPOLOGY_STAGE_CPU_ARRAY 3
#define RUST_CPUPRI_TOPOLOGY_STAGE_CPU_POPULATE 4
#define RUST_CPUPRI_TOPOLOGY_STAGE_INIT_RETURN 5
#define RUST_CPUPRI_TOPOLOGY_STAGE_CLEANUP_ENTRY 6
#define RUST_CPUPRI_TOPOLOGY_STAGE_MASK_FREE 7
#define RUST_CPUPRI_TOPOLOGY_STAGE_CPU_ARRAY_FREE 8
#define RUST_CPUPRI_TOPOLOGY_STAGE_CLEANUP_RETURN 9
#define RUST_CPUPRI_TOPOLOGY_STAGE_COUNT 10

#ifdef CONFIG_KUNIT
void rust_cpupri_topology_test_reset(void);
unsigned int rust_cpupri_topology_test_count(unsigned int stage);
unsigned int rust_cpupri_topology_test_failure_count(void);
void rust_cpupri_topology_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_CPUPRI_TOPOLOGY_MASK_STATE */

#ifdef CONFIG_RUST_CPUPRI

typedef bool cpupri_fitness_fn(struct task_struct *p, int cpu);

struct cpumask *rust_cpupri_vec_mask(struct cpupri *cp, int priority);
void rust_cpupri_warn_bad_task_priority(int priority);
void rust_cpupri_bug_bad_priority(int priority);

#endif /* CONFIG_RUST_CPUPRI */

#endif /* _LINUX_CPUPRI_RUST_H */
