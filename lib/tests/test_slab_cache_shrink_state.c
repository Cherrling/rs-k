// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/slab-cache-shrink-state-rust.h>
#include <linux/workqueue.h>

#define SHRINK_TEST_OBJECTS 512U
#define SHRINK_TEST_WORK_OBJECTS 128U
#define SHRINK_TEST_WORKERS 4U
#define SHRINK_TEST_TIMEOUT_MS 30000U

static struct kunit_resource shrink_test_errors_resource;
static int shrink_test_slab_errors;

struct shrink_test_object {
	u64 value;
	u64 inverse;
};

struct shrink_test_worker {
	struct work_struct work;
	struct completion done;
	struct kmem_cache *cache;
	char name[32];
	int error;
};

static void shrink_test_reset(void)
{
#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
	rust_slab_cache_shrink_state_test_reset();
#endif
}

static void shrink_test_expect_count(struct kunit *test, unsigned int stage,
				     unsigned int minimum)
{
#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
	KUNIT_EXPECT_GE(test, rust_slab_cache_shrink_state_test_count(stage),
			minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void shrink_test_cache_destroy(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *shrink_test_create_raw(const char *name,
						 struct kmem_cache_args *args)
{
	return __kmem_cache_create_args(name, sizeof(struct shrink_test_object),
					args, SLAB_NO_MERGE);
}

static struct kmem_cache *shrink_test_cache_create(struct kunit *test,
						   const char *name,
						   unsigned int sheaf_capacity)
{
	struct kmem_cache_args args = {
		.sheaf_capacity = sheaf_capacity,
	};
	struct kmem_cache *cache;

	cache = shrink_test_create_raw(name, &args);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, shrink_test_cache_destroy,
					 cache));

	return cache;
}

static void shrink_test_cache_drop(struct kunit *test, struct kmem_cache *cache)
{
	kmem_cache_destroy(cache);
	kunit_remove_action(test, shrink_test_cache_destroy, cache);
}

static void shrink_test_object_init(struct shrink_test_object *object,
				    unsigned int value)
{
	object->value = value;
	object->inverse = ~object->value;
}

static void shrink_test_object_free(struct kmem_cache *cache, void **objects,
				    unsigned int count)
{
	while (count) {
		count--;
		if (objects[count]) {
			kmem_cache_free(cache, objects[count]);
			objects[count] = NULL;
		}
	}
}

static void shrink_test_reclaim(struct kunit *test)
{
	struct kmem_cache *cache;
	void **objects;
	unsigned int index;

	cache = shrink_test_cache_create(test, "rust_shrink_reclaim", 0);
	objects = kunit_kcalloc(test, SHRINK_TEST_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	for (index = 0; index < SHRINK_TEST_OBJECTS; index++) {
		struct shrink_test_object *object;

		object = kmem_cache_alloc(cache, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		shrink_test_object_init(object, index);
		objects[index] = object;
	}

	shrink_test_object_free(cache, objects, SHRINK_TEST_OBJECTS);
	shrink_test_reset();
#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
	KUNIT_EXPECT_FALSE(test, __kmem_cache_empty(cache));
#endif
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
	KUNIT_EXPECT_TRUE(test, __kmem_cache_empty(cache));
#endif
	shrink_test_expect_count(test, RUST_SLAB_CACHE_SHRINK_STAGE_FLUSH, 1);
	shrink_test_expect_count(test, RUST_SLAB_CACHE_SHRINK_STAGE_DISCARD, 1);

	shrink_test_cache_drop(test, cache);
}

static void shrink_test_promotion(struct kunit *test)
{
	struct kmem_cache *cache;
	void **objects;
	unsigned int index;
	int ret;

	cache = shrink_test_cache_create(test, "rust_shrink_promotion", 0);
	objects = kunit_kcalloc(test, SHRINK_TEST_OBJECTS, sizeof(*objects),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects);

	for (index = 0; index < SHRINK_TEST_OBJECTS; index++) {
		struct shrink_test_object *object;

		object = kmem_cache_alloc(cache, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		shrink_test_object_init(object, index);
		objects[index] = object;
	}

	kmem_cache_free(cache, objects[SHRINK_TEST_OBJECTS - 1]);
	objects[SHRINK_TEST_OBJECTS - 1] = NULL;
	shrink_test_reset();

	ret = kmem_cache_shrink(cache);
	KUNIT_EXPECT_NE(test, 0, ret);
	shrink_test_expect_count(test, RUST_SLAB_CACHE_SHRINK_STAGE_PROMOTE, 1);

	shrink_test_object_free(cache, objects, SHRINK_TEST_OBJECTS);
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
	shrink_test_cache_drop(test, cache);
}

static void shrink_test_barn_and_release(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_sheaf *first;
	struct slab_sheaf *second;
	unsigned int stage;

	cache = shrink_test_cache_create(test, "rust_shrink_barn", 8);
	first = kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 8);
	second = kmem_cache_prefill_sheaf(cache, GFP_KERNEL, 8);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	kmem_cache_return_sheaf(cache, GFP_KERNEL, first);
	kmem_cache_return_sheaf(cache, GFP_KERNEL, second);
	shrink_test_reset();

	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
	shrink_test_expect_count(test, RUST_SLAB_CACHE_SHRINK_STAGE_BARN, 1);

	shrink_test_reset();
	shrink_test_cache_drop(test, cache);
	stage = RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_ENTRY;
	shrink_test_expect_count(test, stage, 1);
	stage = RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_ENTRY;
	shrink_test_expect_count(test, stage, 1);
	stage = RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_NODES;
	shrink_test_expect_count(test, stage, 1);
}

#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
static void shrink_test_fail_next(unsigned int stage)
{
	rust_slab_cache_shrink_state_test_fail_next(stage);
}

static void shrink_test_failure_recovery(struct kunit *test)
{
	struct kmem_cache *cache;
	int ret;

	cache = shrink_test_cache_create(test, "rust_shrink_failure", 0);
	shrink_test_reset();
	shrink_test_fail_next(RUST_SLAB_CACHE_SHRINK_STAGE_ENTRY);

	ret = __kmem_cache_shrink(cache);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1,
			rust_slab_cache_shrink_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, __kmem_cache_shrink(cache));
	KUNIT_EXPECT_TRUE(test, __kmem_cache_empty(cache));

	shrink_test_cache_drop(test, cache);
}
#endif

static void shrink_test_shutdown_discard(struct kunit *test)
{
	struct kmem_cache *cache;
	struct shrink_test_object *object;

	cache = shrink_test_cache_create(test, "rust_shrink_discard", 0);
	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kmem_cache_free(cache, object);

	shrink_test_reset();
	KUNIT_EXPECT_EQ(test, 0, rust_slab_shrink_test_shutdown(cache));
	shrink_test_expect_count(test,
				 RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BUSY, 0);

	shrink_test_cache_drop(test, cache);
	shrink_test_expect_count(test,
				 RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_NODES, 1);
}

static void shrink_test_shutdown_busy(struct kunit *test)
{
	struct kmem_cache *cache;
	struct shrink_test_object *object;
	int ret;

	cache = shrink_test_cache_create(test, "rust_shrink_busy", 0);
	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);

	shrink_test_reset();
	ret = rust_slab_shrink_test_shutdown(cache);
	KUNIT_EXPECT_EQ(test, 1, ret);
	shrink_test_expect_count(test,
				 RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BUSY, 1);
	KUNIT_EXPECT_GE(test, shrink_test_slab_errors, 1);

	kmem_cache_free(cache, object);
	shrink_test_cache_drop(test, cache);
}

static void shrink_test_worker(struct work_struct *work)
{
	struct shrink_test_worker *worker =
		container_of(work, struct shrink_test_worker, work);
	struct kmem_cache_args args = {};
	void **objects;
	unsigned int index;

	objects =
		kcalloc(SHRINK_TEST_WORK_OBJECTS, sizeof(*objects), GFP_KERNEL);
	if (!objects) {
		worker->error = -ENOMEM;
		goto done;
	}

	worker->cache = shrink_test_create_raw(worker->name, &args);
	if (!worker->cache) {
		worker->error = -ENOMEM;
		goto free_objects;
	}

	for (index = 0; index < SHRINK_TEST_WORK_OBJECTS; index++) {
		struct shrink_test_object *object;

		object = kmem_cache_alloc(worker->cache, GFP_KERNEL);
		if (!object) {
			worker->error = -ENOMEM;
			goto free_all;
		}
		shrink_test_object_init(object, index);
		objects[index] = object;
	}

	shrink_test_object_free(worker->cache, objects,
				SHRINK_TEST_WORK_OBJECTS);
	worker->error = kmem_cache_shrink(worker->cache);

free_all:
	shrink_test_object_free(worker->cache, objects,
				SHRINK_TEST_WORK_OBJECTS);
	kmem_cache_destroy(worker->cache);
free_objects:
	kfree(objects);
done:
	complete(&worker->done);
}

static unsigned long shrink_test_wait(struct shrink_test_worker *worker,
				      unsigned long timeout)
{
	return wait_for_completion_timeout(&worker->done, timeout);
}

static void shrink_test_concurrent(struct kunit *test)
{
	struct shrink_test_worker workers[SHRINK_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent shrink checks need two online CPUs");

	for (index = 0; index < SHRINK_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		scnprintf(workers[index].name, sizeof(workers[index].name),
			  "rust_shrink_worker_%u", index);
		INIT_WORK(&workers[index].work, shrink_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	timeout = msecs_to_jiffies(SHRINK_TEST_TIMEOUT_MS);
	for (index = 0; index < SHRINK_TEST_WORKERS; index++) {
		struct shrink_test_worker *worker = &workers[index];
		unsigned long remaining;

		remaining = shrink_test_wait(worker, timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

static struct kunit_case slab_cache_shrink_state_test_cases[] = {
	KUNIT_CASE(shrink_test_reclaim),
	KUNIT_CASE(shrink_test_promotion),
	KUNIT_CASE(shrink_test_barn_and_release),
	KUNIT_CASE(shrink_test_shutdown_discard),
	KUNIT_CASE(shrink_test_shutdown_busy),
#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE
	KUNIT_CASE(shrink_test_failure_recovery),
#endif
	KUNIT_CASE(shrink_test_concurrent),
	{}
};

static int slab_cache_shrink_state_test_init(struct kunit *test)
{
	shrink_test_slab_errors = 0;
	kunit_add_named_resource(test, NULL, NULL, &shrink_test_errors_resource,
				 "slab_errors", &shrink_test_slab_errors);
	return 0;
}

static struct kunit_suite slab_cache_shrink_state_test_suite = {
	.name = "slab_cache_shrink_state",
	.init = slab_cache_shrink_state_test_init,
	.test_cases = slab_cache_shrink_state_test_cases,
};

kunit_test_suite(slab_cache_shrink_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for slab cache shrink state");
MODULE_LICENSE("GPL");
