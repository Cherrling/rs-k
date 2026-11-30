// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/kallsyms.h>
#include <linux/slab-object-alloc-rust.h>
#include <linux/workqueue.h>

#define SLAB_OBJECT_WORKERS 4
#define SLAB_OBJECT_ITERATIONS 64
#define SLAB_OBJECT_TIMEOUT_MS 5000

struct slab_object {
	u64 first;
	u64 second;
};

static size_t slab_object_size = sizeof(struct slab_object);
static size_t slab_object_large_size = KMALLOC_MAX_CACHE_SIZE + PAGE_SIZE;

struct slab_object_worker {
	struct work_struct work;
	struct completion done;
	struct kmem_cache *cache;
	int error;
};

static void slab_object_destroy_action(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *slab_object_cache_create(struct kunit *test,
						   const char *name)
{
	struct kmem_cache *cache;

	cache = kmem_cache_create(name, sizeof(struct slab_object), 0,
				  SLAB_NO_MERGE, NULL);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	return cache;
}

static void slab_object_validate(struct kunit *test, struct slab_object *object)
{
	KUNIT_ASSERT_NOT_NULL(test, object);
	object->first = 0x123456789abcdef0ULL;
	object->second = ~object->first;
	KUNIT_EXPECT_EQ(test, object->second, ~object->first);
}

static void slab_object_cache_entries(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_object *object;

	cache = slab_object_cache_create(test,
					 "rust_slab_object_cache_entries");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_object_destroy_action,
					 cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	slab_object_validate(test, object);
	kmem_cache_free(cache, object);

	object = kmem_cache_alloc_lru(cache, NULL, GFP_KERNEL);
	slab_object_validate(test, object);
	kmem_cache_free(cache, object);

	object = kmem_cache_alloc_node(cache, GFP_KERNEL, 0);
	slab_object_validate(test, object);
	kmem_cache_free(cache, object);

	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_object_destroy_action, cache);
}

static void slab_object_kmalloc_entries(struct kunit *test)
{
	struct slab_object *object;
	void *large;
	size_t object_size = READ_ONCE(slab_object_size);
	size_t large_size = READ_ONCE(slab_object_large_size);

	object = kmalloc(object_size, GFP_KERNEL);
	slab_object_validate(test, object);
	kfree(object);

	object = kmalloc_node(object_size, GFP_KERNEL, 0);
	slab_object_validate(test, object);
	kfree(object);

	large = kmalloc(large_size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, large);
	*(u8 *)large = 0x5a;
	*((u8 *)large + large_size - 1) = 0xa5;
	kfree(large);
}

static void slab_object_zero_size(struct kunit *test)
{
	void *object;

	object = kmalloc(0, GFP_KERNEL);
	KUNIT_EXPECT_PTR_EQ(test, ZERO_SIZE_PTR, object);
	kfree(object);
}

static void slab_object_cache_backed_kmalloc(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_object *object;

	cache = slab_object_cache_create(test, "rust_slab_object_backed");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_object_destroy_action,
					 cache));

	object = __kmalloc_cache_noprof(cache, GFP_KERNEL, sizeof(*object));
	slab_object_validate(test, object);
	kfree(object);

	object = __kmalloc_cache_node_noprof(cache, GFP_KERNEL, 0,
					     sizeof(*object));
	slab_object_validate(test, object);
	kfree(object);

	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_object_destroy_action, cache);
}

#ifdef CONFIG_SLAB_BUCKETS
static void slab_object_bucket_kmalloc(struct kunit *test)
{
	struct slab_object *object;
	size_t size = READ_ONCE(slab_object_size);

	object = kmem_buckets_alloc(&kmalloc_caches[KMALLOC_NORMAL], size,
				    GFP_KERNEL);
	slab_object_validate(test, object);
	kfree(object);
}
#endif

#ifdef CONFIG_RUST_SLAB_OBJECT_ALLOC
static void slab_object_caller_propagation(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_object *object;
	unsigned long recorded;
#ifdef CONFIG_KALLSYMS_ALL
	const char *symbol;
	char namebuf[KSYM_NAME_LEN];
	char *modname;
#endif

	cache = slab_object_cache_create(test, "rust_slab_object_caller");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_object_destroy_action,
					 cache));

	object = kmem_cache_alloc_noprof(cache, GFP_KERNEL);
	recorded = rust_slab_alloc_test_last_caller();
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_ASSERT_NE(test, 0, recorded);
#ifdef CONFIG_KALLSYMS_ALL
	symbol = kallsyms_lookup(recorded, NULL, NULL, &modname, namebuf);
	KUNIT_ASSERT_NOT_NULL(test, symbol);
	KUNIT_EXPECT_NULL(test, modname);
	KUNIT_EXPECT_STREQ(test, "slab_object_caller_propagation", symbol);
#endif
	kmem_cache_free(cache, object);

	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_object_destroy_action, cache);
}

static void slab_object_failures(struct kunit *test)
{
	struct slab_object *object;
	void *large;
	size_t object_size = READ_ONCE(slab_object_size);

	rust_slab_alloc_test_reset();
	rust_slab_alloc_test_fail_next(RUST_SLAB_ALLOC_TEST_FAIL_OBJECT);
	object = kmalloc(object_size, GFP_KERNEL);
	KUNIT_EXPECT_NULL(test, object);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_alloc_test_failure_count());

	rust_slab_alloc_test_reset();
	rust_slab_alloc_test_fail_next(RUST_SLAB_ALLOC_TEST_FAIL_LARGE);
	large = kmalloc(READ_ONCE(slab_object_large_size) + 1, GFP_KERNEL);
	KUNIT_EXPECT_NULL(test, large);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_alloc_test_failure_count());

	rust_slab_alloc_test_reset();
	rust_slab_alloc_test_fail_next(RUST_SLAB_ALLOC_TEST_FAIL_OBJECT);
	object = kmalloc(0, GFP_KERNEL);
	KUNIT_EXPECT_PTR_EQ(test, ZERO_SIZE_PTR, object);
	KUNIT_EXPECT_EQ(test, 0, rust_slab_alloc_test_failure_count());
	rust_slab_alloc_test_reset();
}
#endif

static void slab_object_lifecycle(struct kunit *test)
{
	struct kmem_cache *cache;
	struct slab_object *object;

	cache = slab_object_cache_create(test, "rust_slab_object_lifecycle");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_object_destroy_action,
					 cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	slab_object_validate(test, object);
	kmem_cache_free(cache, object);

	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_object_destroy_action, cache);
}

static void slab_object_worker(struct work_struct *work)
{
	struct slab_object_worker *worker =
		container_of(work, struct slab_object_worker, work);
	unsigned int index;
	size_t object_size = READ_ONCE(slab_object_size);

	for (index = 0; index < SLAB_OBJECT_ITERATIONS; index++) {
		struct slab_object *cache_object;
		struct slab_object *kmalloc_object;

		cache_object = kmem_cache_alloc(worker->cache, GFP_KERNEL);
		if (!cache_object) {
			worker->error = -ENOMEM;
			break;
		}
		cache_object->first = index;
		cache_object->second = ~cache_object->first;

		kmalloc_object = kmalloc(object_size, GFP_KERNEL);
		if (!kmalloc_object) {
			kmem_cache_free(worker->cache, cache_object);
			worker->error = -ENOMEM;
			break;
		}
		kmalloc_object->first = cache_object->second;
		kmalloc_object->second = ~kmalloc_object->first;

		kfree(kmalloc_object);
		kmem_cache_free(worker->cache, cache_object);
	}

	complete(&worker->done);
}

static void slab_object_concurrent(struct kunit *test)
{
	struct slab_object_worker *workers;
	struct kmem_cache *cache;
	unsigned int index;

	cache = slab_object_cache_create(test, "rust_slab_object_concurrent");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_object_destroy_action,
					 cache));

	workers = kunit_kcalloc(test, SLAB_OBJECT_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < SLAB_OBJECT_WORKERS; index++) {
		workers[index].cache = cache;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, slab_object_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < SLAB_OBJECT_WORKERS; index++) {
		unsigned long remaining;
		unsigned long timeout;

		timeout = msecs_to_jiffies(SLAB_OBJECT_TIMEOUT_MS);
		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_object_destroy_action, cache);
}

static struct kunit_case slab_object_alloc_test_cases[] = {
	KUNIT_CASE(slab_object_cache_entries),
	KUNIT_CASE(slab_object_kmalloc_entries),
	KUNIT_CASE(slab_object_zero_size),
	KUNIT_CASE(slab_object_cache_backed_kmalloc),
#ifdef CONFIG_SLAB_BUCKETS
	KUNIT_CASE(slab_object_bucket_kmalloc),
#endif
#ifdef CONFIG_RUST_SLAB_OBJECT_ALLOC
	KUNIT_CASE(slab_object_caller_propagation),
	KUNIT_CASE(slab_object_failures),
#endif
	KUNIT_CASE(slab_object_lifecycle),
	KUNIT_CASE(slab_object_concurrent),
	{}
};

static struct kunit_suite slab_object_alloc_test_suite = {
	.name = "slab_object_alloc",
	.test_cases = slab_object_alloc_test_cases,
};

kunit_test_suite(slab_object_alloc_test_suite);
