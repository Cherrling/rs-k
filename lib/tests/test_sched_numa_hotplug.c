// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/sched.h>
#include <linux/sched/topology-rust.h>
#include <linux/topology.h>

#define SCHED_NUMA_WORKERS 4
#define SCHED_NUMA_WORKER_LOOPS 64
#define SCHED_NUMA_QUERY_LOOPS 512
#define SCHED_NUMA_TIMEOUT_MS 30000

struct sched_numa_worker {
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *errors;
	unsigned int cpu;
	int index;
};

static bool sched_numa_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(SCHED_NUMA_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static bool sched_numa_valid_result(const struct cpumask *cpus, int result)
{
	return result >= 0 && result < nr_cpu_ids &&
	       cpumask_test_cpu(result, cpus);
}

static int sched_numa_worker_thread(void *data)
{
	struct sched_numa_worker *worker = data;
	int i;

	atomic_inc(worker->ready);
	while (!atomic_read(worker->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	for (i = 0; i < SCHED_NUMA_WORKER_LOOPS; i++) {
		int closest;
		int nth;

		sched_domains_mutex_lock();
		sched_domains_numa_masks_clear(worker->cpu);
		sched_domains_numa_masks_set(worker->cpu);
		sched_domains_mutex_unlock();

		closest = sched_numa_find_closest(cpu_online_mask, worker->cpu);
		if (closest != nr_cpu_ids &&
		    !sched_numa_valid_result(cpu_online_mask, closest))
			atomic_inc(worker->errors);

		nth = sched_numa_find_nth_cpu(cpu_online_mask,
					      (i + worker->index) % 2,
					      NUMA_NO_NODE);
		if (nth < nr_cpu_ids && !sched_numa_valid_result(cpu_online_mask, nth))
			atomic_inc(worker->errors);
	}

	atomic_inc(worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void sched_numa_update_decision(struct kunit *test)
{
	unsigned int cpu = cpumask_first(cpu_online_mask);
	int node;

	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "no online CPU");

	node = cpu_to_node(cpu);
	if (cpumask_weight(cpumask_of_node(node)) <= 1)
		kunit_skip(test,
			   "topology refresh test needs two CPUs in one node");

	/* Neither callback may rebuild a node that still has other CPUs. */
	sched_update_numa(cpu, true);
	sched_update_numa(cpu, false);
}

static void sched_numa_query_topology(struct kunit *test)
{
	cpumask_var_t online;
	unsigned int cpu;
	unsigned int second;
	int result;

	KUNIT_ASSERT_TRUE(test, zalloc_cpumask_var(&online, GFP_KERNEL));
	cpumask_copy(online, cpu_online_mask);
	KUNIT_ASSERT_FALSE(test, cpumask_empty(online));

	for_each_cpu(cpu, online) {
		result = sched_numa_find_closest(online, cpu);
		KUNIT_EXPECT_TRUE(test,
				  sched_numa_valid_result(online, result));

		result = sched_numa_find_nth_cpu(online, 0, NUMA_NO_NODE);
		KUNIT_EXPECT_EQ(test, result, cpumask_first(online));

		result = sched_numa_find_nth_cpu(online, 0, cpu_to_node(cpu));
		KUNIT_EXPECT_TRUE(test,
				  sched_numa_valid_result(online, result));
	}

	second = cpumask_next(cpumask_first(online), online);
	result = sched_numa_find_nth_cpu(online, 1, NUMA_NO_NODE);
	KUNIT_EXPECT_EQ(test, result, second);

	result = sched_numa_find_nth_cpu(online, nr_cpu_ids, NUMA_NO_NODE);
	KUNIT_EXPECT_GE(test, result, nr_cpu_ids);

	free_cpumask_var(online);
}

static void sched_numa_mask_visibility(struct kunit *test)
{
	cpumask_var_t single;
	unsigned int cpu = cpumask_first(cpu_online_mask);
	int node;
	int levels;
	bool before;
	bool cleared;
	bool restored;
	int cleared_result;
	int restored_result;

	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "no online CPU");
	node = cpu_to_node(cpu);
	levels = sched_numa_hotplug_test_levels();
	if (levels <= 0)
		kunit_skip(test, "scheduler NUMA masks are not initialized");

	KUNIT_ASSERT_TRUE(test, zalloc_cpumask_var(&single, GFP_KERNEL));
	cpumask_clear(single);
	cpumask_set_cpu(cpu, single);

	sched_domains_mutex_lock();
	before = sched_numa_hotplug_test_mask_test(0, node, cpu);
	if (!before) {
		sched_domains_mutex_unlock();
		free_cpumask_var(single);
		kunit_skip(test, "CPU is absent from its local NUMA mask");
	}

	sched_domains_numa_masks_clear(cpu);
	cleared = sched_numa_hotplug_test_mask_test(0, node, cpu);
	cleared_result = sched_numa_find_closest(single, cpu);
	sched_domains_numa_masks_set(cpu);
	restored = sched_numa_hotplug_test_mask_test(0, node, cpu);
	restored_result = sched_numa_find_closest(single, cpu);
	sched_domains_mutex_unlock();

	KUNIT_EXPECT_FALSE(test, cleared);
	KUNIT_EXPECT_EQ_MSG(test, cleared_result, nr_cpu_ids,
			    "cleared CPU remained visible through NUMA masks");
	KUNIT_EXPECT_TRUE(test, restored);
	KUNIT_EXPECT_EQ(test, restored_result, cpu);

	free_cpumask_var(single);
}

static void sched_numa_llc_release_shared(struct kunit *test)
{
	unsigned int cpu = cpumask_first(cpu_online_mask);
	int lid;
	bool shared;
	int released;

	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "no online CPU");

	sched_domains_mutex_lock();
	lid = sched_numa_hotplug_test_llc_id(cpu);
	shared = sched_numa_hotplug_test_llc_shared(cpu);
	sched_domains_mutex_unlock();

	if (lid == -1 || !shared)
		kunit_skip(test,
			   "LLC release test needs a shared assigned LLC ID");

	sched_domains_free_llc_id(cpu);

	sched_domains_mutex_lock();
	released = sched_numa_hotplug_test_llc_id(cpu);
	sched_numa_hotplug_test_set_llc_id(cpu, lid);
	sched_domains_mutex_unlock();

	KUNIT_EXPECT_EQ(test, released, -1);
}

static void sched_numa_concurrent_hotplug_queries(struct kunit *test)
{
	struct sched_numa_worker workers[SCHED_NUMA_WORKERS] = {};
	struct task_struct *tasks[SCHED_NUMA_WORKERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	unsigned int cpus[SCHED_NUMA_WORKERS];
	unsigned int cpu;
	int started = 0;
	int nr_cpus = 0;
	int i;

	for_each_online_cpu(cpu) {
		if (nr_cpus == ARRAY_SIZE(cpus))
			break;
		cpus[nr_cpus++] = cpu;
	}
	if (nr_cpus < 2)
		kunit_skip(test,
			   "concurrent hotplug test needs two online CPUs");

	for (i = 0; i < nr_cpus; i++) {
		workers[i].ready = &ready;
		workers[i].start = &start;
		workers[i].done = &done;
		workers[i].errors = &errors;
		workers[i].cpu = cpus[i];
		workers[i].index = i;
		tasks[i] = kthread_run(sched_numa_worker_thread, &workers[i],
				       "sched-numa-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			KUNIT_FAIL(test, "failed to start NUMA hotplug worker");
			goto cleanup;
		}
		started++;
	}

	if (!sched_numa_wait_for(&ready, nr_cpus)) {
		KUNIT_FAIL(test, "NUMA hotplug workers did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);

	for (i = 0; i < SCHED_NUMA_QUERY_LOOPS; i++) {
		int result = sched_numa_find_closest(cpu_online_mask, cpus[0]);

		if (result != nr_cpu_ids &&
		    !sched_numa_valid_result(cpu_online_mask, result))
			atomic_inc(&errors);
		if (!(i & 63))
			cond_resched();
	}

	if (!sched_numa_wait_for(&done, nr_cpus)) {
		KUNIT_FAIL(test, "NUMA hotplug workers did not finish");
		goto cleanup;
	}
	KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);

cleanup:
	atomic_set(&start, 1);
	for (i = 0; i < started; i++)
		kthread_stop(tasks[i]);

	sched_domains_mutex_lock();
	for (i = 0; i < nr_cpus; i++)
		sched_domains_numa_masks_set(cpus[i]);
	sched_domains_mutex_unlock();
}

static void sched_numa_repeat_worker_lifecycles(struct kunit *test)
{
	struct sched_numa_worker worker = {};
	struct task_struct *task;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	unsigned int cpu = cpumask_first(cpu_online_mask);
	int i;

	if (cpu >= nr_cpu_ids)
		kunit_skip(test, "no online CPU");

	worker.ready = &ready;
	worker.start = &start;
	worker.done = &done;
	worker.errors = &errors;
	worker.cpu = cpu;

	for (i = 0; i < 4; i++) {
		atomic_set(&ready, 0);
		atomic_set(&start, 0);
		atomic_set(&done, 0);
		atomic_set(&errors, 0);
		task = kthread_run(sched_numa_worker_thread, &worker,
				   "sched-numa-repeat");
		if (IS_ERR_OR_NULL(task)) {
			KUNIT_FAIL(test, "failed to start repeated NUMA worker");
			return;
		}
		if (!sched_numa_wait_for(&ready, 1)) {
			KUNIT_FAIL(test, "repeated NUMA worker did not become ready");
			kthread_stop(task);
			return;
		}
		atomic_set(&start, 1);
		if (!sched_numa_wait_for(&done, 1)) {
			KUNIT_FAIL(test, "repeated NUMA worker did not finish");
			kthread_stop(task);
			return;
		}
		KUNIT_EXPECT_EQ(test, kthread_stop(task), 0);
		KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);
	}
}

#ifdef CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE
static void sched_numa_rust_decisions(struct kunit *test)
{
	static const unsigned int weights[] = { 1, 3, 6 };
	struct rust_sched_hotplug_hop_state plan;

	KUNIT_EXPECT_TRUE(test, rust_sched_hotplug_test_edge(1));
	KUNIT_EXPECT_FALSE(test, rust_sched_hotplug_test_edge(0));
	KUNIT_EXPECT_FALSE(test, rust_sched_hotplug_test_edge(2));

	plan = rust_sched_hotplug_test_find_hop(weights, ARRAY_SIZE(weights),
						0);
	KUNIT_EXPECT_TRUE(test, plan.found);
	KUNIT_EXPECT_EQ(test, plan.hop, 0);
	KUNIT_EXPECT_EQ(test, plan.weight, 0);

	plan = rust_sched_hotplug_test_find_hop(weights, ARRAY_SIZE(weights),
						1);
	KUNIT_EXPECT_TRUE(test, plan.found);
	KUNIT_EXPECT_EQ(test, plan.hop, 1);
	KUNIT_EXPECT_EQ(test, plan.weight, 1);

	plan = rust_sched_hotplug_test_find_hop(weights, ARRAY_SIZE(weights),
						3);
	KUNIT_EXPECT_TRUE(test, plan.found);
	KUNIT_EXPECT_EQ(test, plan.hop, 2);
	KUNIT_EXPECT_EQ(test, plan.weight, 3);

	plan = rust_sched_hotplug_test_find_hop(weights, ARRAY_SIZE(weights),
						6);
	KUNIT_EXPECT_FALSE(test, plan.found);

	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_llc_decision(-1, 4, false),
			RUST_SCHED_HOTPLUG_LLC_NOOP);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_llc_decision(0, 4, true),
			RUST_SCHED_HOTPLUG_LLC_KEEP);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_llc_decision(0, 4, false),
			RUST_SCHED_HOTPLUG_LLC_RELEASE);
	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_adjust_max_lid(true, 2, 5), 2);
	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_adjust_max_lid(false, 2, 5), 5);
}

static void sched_numa_rust_stage_order(struct kunit *test)
{
	unsigned int stage;
	bool observed;

	rust_sched_hotplug_test_reset();
	for (stage = 0; stage < RUST_SCHED_HOTPLUG_STAGE_COUNT; stage++)
		KUNIT_EXPECT_TRUE(test,
				  rust_sched_hotplug_test_observe_stage(stage));

	for (stage = 0; stage < RUST_SCHED_HOTPLUG_STAGE_COUNT; stage++)
		KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_count(stage), 1);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_failure_count(), 0);
	observed =
		rust_sched_hotplug_test_observe_stage(RUST_SCHED_HOTPLUG_STAGE_COUNT);
	KUNIT_EXPECT_FALSE(test, observed);
}

static void sched_numa_rust_failure_injection(struct kunit *test)
{
	unsigned int free_stage = RUST_SCHED_HOTPLUG_STAGE_FREE_ENTRY;
	unsigned int cpu = cpumask_first(cpu_online_mask);

	KUNIT_ASSERT_LT(test, cpu, nr_cpu_ids);

	rust_sched_hotplug_test_reset();
	rust_sched_hotplug_test_fail_next(RUST_SCHED_HOTPLUG_STAGE_UPDATE_ENTRY);
	sched_update_numa(cpu, true);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_failure_count(), 1);
	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_count(RUST_SCHED_HOTPLUG_STAGE_UPDATE_ENTRY),
			1);
	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_count(RUST_SCHED_HOTPLUG_STAGE_UPDATE_NODE),
			0);

	rust_sched_hotplug_test_reset();
	rust_sched_hotplug_test_fail_next(RUST_SCHED_HOTPLUG_STAGE_CLOSEST_ENTRY);
	KUNIT_EXPECT_EQ(test, sched_numa_find_closest(cpu_online_mask, cpu),
			nr_cpu_ids);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_failure_count(), 1);

	rust_sched_hotplug_test_reset();
	rust_sched_hotplug_test_fail_next(RUST_SCHED_HOTPLUG_STAGE_NTH_ENTRY);
	KUNIT_EXPECT_EQ(test,
			sched_numa_find_nth_cpu(cpu_online_mask, 0,
						cpu_to_node(cpu)),
			nr_cpu_ids);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_failure_count(), 1);

	rust_sched_hotplug_test_reset();
	rust_sched_hotplug_test_fail_next(free_stage);
	sched_domains_free_llc_id(cpu);
	KUNIT_EXPECT_EQ(test, rust_sched_hotplug_test_failure_count(), 1);
	KUNIT_EXPECT_EQ(test,
			rust_sched_hotplug_test_count(RUST_SCHED_HOTPLUG_STAGE_FREE_LOCK),
			0);
	KUNIT_EXPECT_FALSE(test, rust_sched_hotplug_test_should_fail(free_stage));
}
#endif

static struct kunit_case sched_numa_cases[] = {
	KUNIT_CASE(sched_numa_update_decision),
	KUNIT_CASE(sched_numa_query_topology),
	KUNIT_CASE(sched_numa_mask_visibility),
	KUNIT_CASE(sched_numa_llc_release_shared),
	KUNIT_CASE(sched_numa_concurrent_hotplug_queries),
	KUNIT_CASE(sched_numa_repeat_worker_lifecycles),
#ifdef CONFIG_RUST_SCHED_HOTPLUG_ISOLATION_STATE
	KUNIT_CASE(sched_numa_rust_decisions),
	KUNIT_CASE(sched_numa_rust_stage_order),
	KUNIT_CASE(sched_numa_rust_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_numa_suite = {
	.name = "sched_numa_hotplug",
	.test_cases = sched_numa_cases,
};

kunit_test_suite(sched_numa_suite);

MODULE_DESCRIPTION("KUnit tests for scheduler NUMA hotplug and isolation");
MODULE_LICENSE("GPL");
