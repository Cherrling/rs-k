// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/kthread.h>
#include <linux/slab-object-layout-state-rust.h>
#include <linux/slab.h>

#define LAYOUT_BULK_COUNT 16
#define LAYOUT_WORKERS 4
#define LAYOUT_ITERATIONS 64
#define LAYOUT_TIMEOUT_MS 5000

struct layout_object {
	u64 first;
	u64 second;
};

struct layout_worker {
	struct completion done;
	struct kmem_cache *cache;
	atomic_t errors;
};

static void layout_cache_destroy(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *layout_cache_create(struct kunit *test,
					      const char *name)
{
	struct kmem_cache *cache;

	cache = kmem_cache_create(name, sizeof(struct layout_object), 0,
				  SLAB_NO_MERGE, NULL);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, layout_cache_destroy, cache));
	return cache;
}

static void layout_cache_drop(struct kunit *test, struct kmem_cache *cache)
{
	kmem_cache_destroy(cache);
	kunit_remove_action(test, layout_cache_destroy, cache);
}

static void layout_object_init(struct layout_object *object, u64 value)
{
	object->first = value;
	object->second = ~value;
}

static void layout_available(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, slab_is_available());
}

static void layout_sensitive_sentinels(struct kunit *test)
{
	void *zero;

	KUNIT_EXPECT_EQ(test, 0, ksize(NULL));
	kfree_sensitive(NULL);

	zero = kmalloc(0, GFP_KERNEL);
	KUNIT_ASSERT_PTR_EQ(test, ZERO_SIZE_PTR, zero);
	KUNIT_EXPECT_EQ(test, 0, ksize(zero));
	kfree_sensitive(zero);
}

static void layout_sensitive_clear(struct kunit *test)
{
	struct layout_object *object;
	size_t allocated;
#if defined(CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE) && \
	defined(CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST)
	unsigned char *bytes;
	size_t index;
#endif

	object = kmalloc_obj(*object, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	allocated = ksize(object);
	KUNIT_ASSERT_GE(test, allocated, sizeof(*object));
	memset(object, 0xa5, allocated);

#if defined(CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE) && \
	defined(CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST)
	rust_slab_layout_test_reset();
	rust_slab_layout_test_fail_next(
		RUST_SLAB_LAYOUT_TEST_FAIL_SENSITIVE_RELEASE);
	kfree_sensitive(object);
	KUNIT_ASSERT_EQ(test, 1, rust_slab_layout_test_failure_count());

	bytes = (unsigned char *)object;
	for (index = 0; index < allocated; index++)
		KUNIT_ASSERT_EQ(test, 0, bytes[index]);

	rust_slab_layout_test_reset();
	kfree_sensitive(object);
#else
	kfree_sensitive(object);
#endif
}

static void layout_nolock_roundtrip(struct kunit *test)
{
	struct layout_object *object;

	kfree_nolock(NULL);
	kfree_nolock(ZERO_SIZE_PTR);

	object = kmalloc_nolock(sizeof(*object), GFP_KERNEL, NUMA_NO_NODE);
	KUNIT_ASSERT_NOT_NULL(test, object);
	layout_object_init(object, 0x123456789abcdef0ULL);
	KUNIT_EXPECT_EQ(test, object->second, ~object->first);
	kfree_nolock(object);
}

static void layout_nolock_large_rejected(struct kunit *test)
{
	void *large;
	size_t size = KMALLOC_MAX_CACHE_SIZE + PAGE_SIZE;

	large = kmalloc(size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, large);
	*(u8 *)large = 0x5a;
	*((u8 *)large + size - 1) = 0xa5;

	kunit_warning_suppress(test)
	{
		kfree_nolock(large);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	kfree(large);
}

static void layout_bulk_empty(struct kunit *test)
{
	kmem_cache_free_bulk(NULL, 0, NULL);
	KUNIT_SUCCEED(test);
}

static void layout_bulk_general(struct kunit *test)
{
	void *objects[LAYOUT_BULK_COUNT];
	struct layout_object *object;
	size_t large_size = KMALLOC_MAX_CACHE_SIZE + PAGE_SIZE;
	unsigned int index;

	for (index = 0; index < LAYOUT_BULK_COUNT - 1; index++) {
		object = kmalloc_obj(*object, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		layout_object_init(object, index);
		objects[index] = object;
	}

	objects[LAYOUT_BULK_COUNT - 1] = kmalloc(large_size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, objects[LAYOUT_BULK_COUNT - 1]);
	memset(objects[LAYOUT_BULK_COUNT - 1], 0x5a, large_size);

	kmem_cache_free_bulk(NULL, LAYOUT_BULK_COUNT, objects);
}

static void layout_bulk_cache(struct kunit *test)
{
	struct kmem_cache *cache;
	void *objects[LAYOUT_BULK_COUNT];
	struct layout_object *object;
	unsigned int index;

	cache = layout_cache_create(test, "rust_slab_layout_bulk");
	for (index = 0; index < LAYOUT_BULK_COUNT; index++) {
		object = kmem_cache_alloc(cache, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		layout_object_init(object, index);
		objects[index] = object;
	}

	kmem_cache_free_bulk(cache, LAYOUT_BULK_COUNT, objects);
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
	layout_cache_drop(test, cache);
}

#ifdef CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE
static void layout_failures(struct kunit *test)
{
	struct kmem_cache *cache;
	struct layout_object *object;
	void *objects[LAYOUT_BULK_COUNT];
	unsigned int index;

	object = kmalloc_nolock(sizeof(*object), GFP_KERNEL, NUMA_NO_NODE);
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_slab_layout_test_reset();
	rust_slab_layout_test_fail_next(
		RUST_SLAB_LAYOUT_TEST_FAIL_NOLOCK_START);
	kfree_nolock(object);
	KUNIT_ASSERT_EQ(test, 1, rust_slab_layout_test_failure_count());
	rust_slab_layout_test_reset();
	kfree_nolock(object);

	cache = layout_cache_create(test, "rust_slab_layout_failure");
	for (index = 0; index < LAYOUT_BULK_COUNT; index++) {
		object = kmem_cache_alloc(cache, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, object);
		objects[index] = object;
	}

	rust_slab_layout_test_fail_next(RUST_SLAB_LAYOUT_TEST_FAIL_BULK_START);
	kmem_cache_free_bulk(cache, LAYOUT_BULK_COUNT, objects);
	KUNIT_ASSERT_EQ(test, 1, rust_slab_layout_test_failure_count());
	rust_slab_layout_test_reset();
	kmem_cache_free_bulk(cache, LAYOUT_BULK_COUNT, objects);
	layout_cache_drop(test, cache);
}
#endif

static bool layout_worker_cache_batch(struct layout_worker *worker)
{
	void *objects[8];
	struct layout_object *object;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(objects); index++) {
		object = kmem_cache_alloc(worker->cache, GFP_KERNEL);
		if (!object) {
			while (index)
				kmem_cache_free(worker->cache,
						objects[--index]);
			return false;
		}
		layout_object_init(object, index);
		objects[index] = object;
	}
	kmem_cache_free_bulk(worker->cache, ARRAY_SIZE(objects), objects);
	return true;
}

static int layout_worker(void *data)
{
	struct layout_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < LAYOUT_ITERATIONS; iteration++) {
		struct layout_object *object;
		void *objects[8];
		unsigned int index;

		for (index = 0; index < ARRAY_SIZE(objects); index++) {
			object = kmalloc_obj(*object, GFP_KERNEL);
			if (!object) {
				while (index)
					kfree(objects[--index]);
				goto fail;
			}
			layout_object_init(object, iteration + index);
			objects[index] = object;
		}
		kmem_cache_free_bulk(NULL, ARRAY_SIZE(objects), objects);

		object = kmalloc_nolock(sizeof(*object), GFP_KERNEL,
					NUMA_NO_NODE);
		if (!object)
			goto fail;
		layout_object_init(object, iteration);
		kfree_nolock(object);

		object = kmalloc_obj(*object, GFP_KERNEL);
		if (!object)
			goto fail;
		layout_object_init(object, ~iteration);
		kfree_sensitive(object);

		if (!layout_worker_cache_batch(worker))
			goto fail;
	}

	complete(&worker->done);
	return 0;

fail:
	atomic_inc(&worker->errors);
	complete(&worker->done);
	return 0;
}

static void layout_bulk_concurrent(struct kunit *test)
{
	struct layout_worker workers[LAYOUT_WORKERS];
	struct task_struct *tasks[LAYOUT_WORKERS];
	struct kmem_cache *cache;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent slab layout needs two online CPUs");

	cache = layout_cache_create(test, "rust_slab_layout_concurrent");
	for (index = 0; index < LAYOUT_WORKERS; index++) {
		workers[index].cache = cache;
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(layout_worker, &workers[index],
					   "slab-layout-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < LAYOUT_WORKERS; index++) {
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    msecs_to_jiffies(LAYOUT_TIMEOUT_MS)))
			timed_out = true;
	}

	for (index = 0; index < LAYOUT_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	layout_cache_drop(test, cache);
}

static struct kunit_case slab_object_layout_state_test_cases[] = {
	KUNIT_CASE(layout_available),
	KUNIT_CASE(layout_sensitive_sentinels),
	KUNIT_CASE(layout_sensitive_clear),
	KUNIT_CASE(layout_nolock_roundtrip),
	KUNIT_CASE(layout_nolock_large_rejected),
	KUNIT_CASE(layout_bulk_empty),
	KUNIT_CASE(layout_bulk_general),
	KUNIT_CASE(layout_bulk_cache),
#ifdef CONFIG_RUST_SLAB_OBJECT_LAYOUT_STATE
	KUNIT_CASE(layout_failures),
#endif
	KUNIT_CASE(layout_bulk_concurrent),
	{}
};

static struct kunit_suite slab_object_layout_state_test_suite = {
	.name = "slab_object_layout_state",
	.test_cases = slab_object_layout_state_test_cases,
};

kunit_test_suite(slab_object_layout_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for slab object layout state");
MODULE_LICENSE("GPL");
