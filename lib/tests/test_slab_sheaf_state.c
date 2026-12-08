// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/slab-sheaf-state-rust.h>
#include <linux/slab.h>

#define SHEAF_TEST_CAPACITY 8U
#define SHEAF_TEST_MAX_OBJECTS 256U
#define SHEAF_TEST_OVERSIZE 1024U
#define SHEAF_TEST_WORKERS 4U
#define SHEAF_TEST_ITERATIONS 64U
#define SHEAF_TEST_TIMEOUT_MS 30000U

struct sheaf_test_object {
	u64 value;
	u64 inverse;
};

struct sheaf_test_worker {
	struct completion done;
	struct kmem_cache *cache;
	atomic_t errors;
};

static void sheaf_test_reset(void)
{
#ifdef CONFIG_RUST_SLAB_SHEAF_STATE
	rust_slab_sheaf_state_test_reset();
#endif
}

static void sheaf_test_expect_count(struct kunit *test, unsigned int stage,
				    unsigned int minimum)
{
#ifdef CONFIG_RUST_SLAB_SHEAF_STATE
	KUNIT_EXPECT_GE(test, rust_slab_sheaf_state_test_count(stage), minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void sheaf_test_cache_destroy(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *sheaf_test_cache_create(struct kunit *test,
						  const char *name)
{
	struct kmem_cache_args args = {
		.align = 0,
		.sheaf_capacity = SHEAF_TEST_CAPACITY,
	};
	struct kmem_cache *cache;

	cache = __kmem_cache_create_args(name, sizeof(struct sheaf_test_object),
					 &args, SLAB_NO_MERGE);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, sheaf_test_cache_destroy,
					 cache));

	return cache;
}

static void sheaf_test_cache_drop(struct kunit *test, struct kmem_cache *cache)
{
	kmem_cache_destroy(cache);
	kunit_remove_action(test, sheaf_test_cache_destroy, cache);
}

static void sheaf_test_object_init(struct sheaf_test_object *object,
				   unsigned int value)
{
	object->value = value;
	object->inverse = ~object->value;
}

static void sheaf_test_object_free(struct kmem_cache *cache, void **objects,
				   unsigned int count)
{
	while (count)
		kmem_cache_free(cache, objects[--count]);
}

static unsigned int sheaf_test_empty(struct kunit *test,
				     struct kmem_cache *cache,
				     struct slab_sheaf *sheaf, void **objects)
{
	unsigned int count = 0;

	while (count < SHEAF_TEST_MAX_OBJECTS) {
		struct sheaf_test_object *object;

		object = kmem_cache_alloc_from_sheaf(cache, GFP_KERNEL, sheaf);
		if (!object)
			break;
		sheaf_test_object_init(object, count);
		objects[count++] = object;
	}

	KUNIT_ASSERT_GT(test, count, 0);
	KUNIT_ASSERT_LT(test, count, SHEAF_TEST_MAX_OBJECTS);
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_sheaf_size(sheaf));
	KUNIT_EXPECT_NULL(test, kmem_cache_alloc_from_sheaf(cache, GFP_KERNEL,
							    sheaf));
	return count;
}

static void sheaf_test_prefill_and_allocate(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *sheaf;
	void **objects;
	unsigned int count;

	cache = sheaf_test_cache_create(test, "rust_sheaf_prefill");
	sheaf_test_reset();
	objects = kunit_kcalloc(test, SHEAF_TEST_MAX_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	sheaf = kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 4);
	KUNIT_ASSERT_NOT_NULL(test, sheaf);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf), 4);

	count = sheaf_test_empty(test, cache, sheaf, objects);
	sheaf_test_object_free(cache, objects, count);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, sheaf);

	sheaf_test_expect_count(test, RUST_SLAB_SHEAF_STAGE_PREFILL_ENTRY, 1);
	sheaf_test_expect_count(test, RUST_SLAB_SHEAF_STAGE_ALLOC_POP, 1);
	sheaf_test_cache_drop(test, cache);
}

static void sheaf_test_oversize_and_refill(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *sheaf;
	struct slab_sheaf *null_sheaf = NULL;
	void **objects;
	unsigned int count;
	unsigned int requested;
	int ret;

	cache = sheaf_test_cache_create(test, "rust_sheaf_refill");
	sheaf_test_reset();
	objects = kunit_kcalloc(test, SHEAF_TEST_MAX_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	sheaf = kmem_cache_prefill_sheaf(cache, GFP_KERNEL,
					 SHEAF_TEST_OVERSIZE);
	KUNIT_ASSERT_NOT_NULL(test, sheaf);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf),
			SHEAF_TEST_OVERSIZE);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, sheaf);

	sheaf = kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 1);
	KUNIT_ASSERT_NOT_NULL(test, sheaf);
	count = sheaf_test_empty(test, cache, sheaf, objects);
	requested = count;

	ret = kmem_cache_refill_sheaf(cache, GFP_KERNEL, &sheaf, requested);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf), requested);

	requested = kmem_cache_sheaf_size(sheaf) + SHEAF_TEST_CAPACITY + 1;
	ret = kmem_cache_refill_sheaf(cache, GFP_KERNEL, &sheaf, requested);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf), requested);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			kmem_cache_refill_sheaf(cache, GFP_KERNEL, NULL, 1));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			kmem_cache_refill_sheaf(cache, GFP_KERNEL, &null_sheaf,
						1));

	sheaf_test_object_free(cache, objects, count);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, sheaf);
	sheaf_test_cache_drop(test, cache);
}

#ifdef CONFIG_RUST_SLAB_SHEAF_STATE
static void sheaf_test_oversize_partial_refill(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *sheaf;
	void **objects;
	void *anchor;
	void *replaced;
	unsigned int count;
	unsigned int old_size;
	int ret;

	cache = sheaf_test_cache_create(test, "rust_sheaf_partial_refill");
	sheaf_test_reset();
	objects = kunit_kcalloc(test, SHEAF_TEST_MAX_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	sheaf = kmem_cache_prefill_sheaf(cache, GFP_KERNEL,
					 SHEAF_TEST_OVERSIZE);
	KUNIT_ASSERT_NOT_NULL(test, sheaf);

	for (count = 0; count < SHEAF_TEST_MAX_OBJECTS; count++) {
		objects[count] =
			kmem_cache_alloc_from_sheaf(cache, GFP_KERNEL, sheaf);
		KUNIT_ASSERT_NOT_NULL(test, objects[count]);
	}

	old_size = kmem_cache_sheaf_size(sheaf);
	KUNIT_ASSERT_EQ(test, SHEAF_TEST_OVERSIZE - count, old_size);
	anchor = rust_slab_sheaf_test_object(sheaf, 0);
	KUNIT_ASSERT_NOT_NULL(test, anchor);
	replaced = rust_slab_sheaf_test_object(sheaf, old_size);
	KUNIT_ASSERT_NOT_NULL(test, replaced);

	ret = kmem_cache_refill_sheaf(cache, GFP_KERNEL, &sheaf, old_size + 1);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf), old_size + 1);
	KUNIT_EXPECT_PTR_EQ(test, anchor,
			    rust_slab_sheaf_test_object(sheaf, 0));
	KUNIT_EXPECT_NOT_NULL(test,
			      rust_slab_sheaf_test_object(sheaf, old_size));
	KUNIT_EXPECT_PTR_NE(test, replaced,
			    rust_slab_sheaf_test_object(sheaf, old_size));

	sheaf_test_object_free(cache, objects, count);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, sheaf);
	sheaf_test_cache_drop(test, cache);
}
#endif

static void sheaf_test_return_paths(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *first;
	struct slab_sheaf *second;
	void **objects;
	unsigned int capacity;
	unsigned int index;

	cache = sheaf_test_cache_create(test, "rust_sheaf_return");
	sheaf_test_reset();

	first = kmem_cache_prefill_sheaf(cache, GFP_KERNEL,
					 SHEAF_TEST_CAPACITY);
	second = kmem_cache_prefill_sheaf(cache, GFP_KERNEL,
					  SHEAF_TEST_CAPACITY);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	capacity = kmem_cache_sheaf_size(first);
	KUNIT_ASSERT_GT(test, capacity, 0);
	KUNIT_ASSERT_EQ(test, capacity, kmem_cache_sheaf_size(second));
	objects =
		kunit_kcalloc(test, capacity + 1, sizeof(*objects), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	kmem_cache_return_sheaf(cache, GFP_KERNEL, first);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, second);

	for (index = 0; index <= capacity; index++) {
		struct sheaf_test_object *object;

		object = kmem_cache_alloc(cache, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		sheaf_test_object_init(object, index);
		objects[index] = object;
	}

	for (index = 0; index <= capacity; index++)
		kmem_cache_free(cache, objects[index]);

	sheaf_test_expect_count(test, RUST_SLAB_SHEAF_STAGE_RETURN_FAST, 1);
	sheaf_test_expect_count(test, RUST_SLAB_SHEAF_STAGE_RETURN_SLOW, 1);
	sheaf_test_expect_count(test, RUST_SLAB_SHEAF_STAGE_BARN_REPLACE_EMPTY,
				1);
	sheaf_test_cache_drop(test, cache);
}

#ifdef CONFIG_RUST_SLAB_SHEAF_STATE
static void sheaf_test_fail_next(unsigned int stage)
{
	rust_slab_sheaf_state_test_fail_next(stage);
}

static void sheaf_test_failure_recovery(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *sheaf;
	struct sheaf_test_object *object;
	void **objects;
	unsigned int count;
	unsigned int requested;
	int ret;

	cache = sheaf_test_cache_create(test, "rust_sheaf_failure");
	sheaf_test_reset();
	objects = kunit_kcalloc(test, SHEAF_TEST_MAX_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);
	sheaf_test_fail_next(RUST_SLAB_SHEAF_STAGE_PREFILL_ENTRY);
	KUNIT_EXPECT_NULL(test, kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_slab_sheaf_state_test_failure_count());

	sheaf_test_reset();
	sheaf_test_fail_next(RUST_SLAB_SHEAF_STAGE_PREFILL_REFILL);
	KUNIT_EXPECT_NULL(test, kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 1));
	KUNIT_EXPECT_EQ(test, 1, rust_slab_sheaf_state_test_failure_count());

	sheaf_test_reset();
	sheaf = kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 1);
	KUNIT_ASSERT_NOT_NULL(test, sheaf);
	requested = kmem_cache_sheaf_size(sheaf);
	count = sheaf_test_empty(test, cache, sheaf, objects);
	KUNIT_ASSERT_EQ(test, requested, count);

	sheaf_test_fail_next(RUST_SLAB_SHEAF_STAGE_REFILL_CAPACITY);
	ret = kmem_cache_refill_sheaf(cache, GFP_KERNEL, &sheaf, requested);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_sheaf_size(sheaf));
	KUNIT_EXPECT_EQ(test, 1, rust_slab_sheaf_state_test_failure_count());

	ret = kmem_cache_refill_sheaf(cache, GFP_KERNEL, &sheaf, requested);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_GE(test, kmem_cache_sheaf_size(sheaf), requested);

	rust_slab_sheaf_state_test_reset();
	rust_slab_sheaf_state_test_fail_next(RUST_SLAB_SHEAF_STAGE_ALLOC_POP);
	KUNIT_EXPECT_NULL(test, kmem_cache_alloc_from_sheaf(cache, GFP_KERNEL,
							    sheaf));
	KUNIT_EXPECT_EQ(test, 1, rust_slab_sheaf_state_test_failure_count());
	object = kmem_cache_alloc_from_sheaf(cache, GFP_KERNEL, sheaf);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kmem_cache_free(cache, object);

	sheaf_test_object_free(cache, objects, count);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, sheaf);
	sheaf_test_cache_drop(test, cache);
}

static void sheaf_test_barn_exchange(struct kunit *test)
{
	struct kmem_cache *cache;
	const unsigned int expected = RUST_SLAB_SHEAF_TEST_BARN_E2BIG |
				      RUST_SLAB_SHEAF_TEST_BARN_ENOMEM |
				      RUST_SLAB_SHEAF_TEST_BARN_EBUSY |
				      RUST_SLAB_SHEAF_TEST_BARN_PRIORITY;
	unsigned int result;

	cache = sheaf_test_cache_create(test, "rust_sheaf_barn_exchange");
	result = rust_slab_sheaf_test_barn_exchange(cache);
	KUNIT_EXPECT_EQ(test, expected, result);
	sheaf_test_cache_drop(test, cache);
}
#endif

static int sheaf_test_worker(void *data)
{
	struct sheaf_test_worker *worker = data;
	void *objects[SHEAF_TEST_WORKERS];
	unsigned int iteration;

	for (iteration = 0; iteration < SHEAF_TEST_ITERATIONS; iteration++) {
		struct slab_sheaf *sheaf;
		unsigned int index;

		sheaf = kmem_cache_prefill_sheaf(worker->cache, GFP_KERNEL,
						 ARRAY_SIZE(objects));
		if (!sheaf)
			goto fail;

		for (index = 0; index < ARRAY_SIZE(objects); index++) {
			struct sheaf_test_object *object;

			object = kmem_cache_alloc_from_sheaf(worker->cache,
							     GFP_KERNEL, sheaf);
			if (!object) {
				kmem_cache_return_sheaf(worker->cache,
							GFP_KERNEL, sheaf);
				goto fail;
			}
			sheaf_test_object_init(object, iteration + index);
			objects[index] = object;
		}

		for (index = 0; index < ARRAY_SIZE(objects); index++)
			kmem_cache_free(worker->cache, objects[index]);
		kmem_cache_return_sheaf(worker->cache, GFP_KERNEL, sheaf);
		cond_resched();
	}

	complete(&worker->done);
	return 0;

fail:
	atomic_inc(&worker->errors);
	complete(&worker->done);
	return 0;
}

static void sheaf_test_concurrent(struct kunit *test)
{
	struct sheaf_test_worker workers[SHEAF_TEST_WORKERS] = {};
	struct task_struct *tasks[SHEAF_TEST_WORKERS] = {};
	struct kmem_cache *cache;
	unsigned int index;
	bool timed_out = false;
	unsigned long wait;
	unsigned long timeout;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent sheaf checks need two online CPUs");

	cache = sheaf_test_cache_create(test, "rust_sheaf_concurrent");
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		workers[index].cache = cache;
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(sheaf_test_worker, &workers[index],
					   "slab-sheaf-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	timeout = msecs_to_jiffies(SHEAF_TEST_TIMEOUT_MS);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		struct sheaf_test_worker *worker = &workers[index];

		wait = wait_for_completion_timeout(&worker->done, timeout);
		if (!wait)
			timed_out = true;
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	sheaf_test_cache_drop(test, cache);
}

static struct kunit_case slab_sheaf_state_test_cases[] = {
	KUNIT_CASE(sheaf_test_prefill_and_allocate),
	KUNIT_CASE(sheaf_test_oversize_and_refill),
	KUNIT_CASE(sheaf_test_return_paths),
#ifdef CONFIG_RUST_SLAB_SHEAF_STATE
	KUNIT_CASE(sheaf_test_oversize_partial_refill),
	KUNIT_CASE(sheaf_test_failure_recovery),
	KUNIT_CASE(sheaf_test_barn_exchange),
#endif
	KUNIT_CASE(sheaf_test_concurrent),
	{}
};

static struct kunit_suite slab_sheaf_state_test_suite = {
	.name = "slab_sheaf_state",
	.test_cases = slab_sheaf_state_test_cases,
};

kunit_test_suite(slab_sheaf_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for slab sheaf state");
MODULE_LICENSE("GPL");
