// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/kallsyms.h>
#include <linux/slab-object-free-rust.h>
#include <linux/workqueue.h>

#define SLAB_FREE_WORKERS 4
#define SLAB_FREE_ITERATIONS 64
#define SLAB_FREE_TIMEOUT_MS 5000

struct free_object {
	u64 first;
	u64 second;
};

static size_t free_object_size = sizeof(struct free_object);
static size_t free_object_large_size = KMALLOC_MAX_CACHE_SIZE + PAGE_SIZE;

struct free_worker {
	struct work_struct work;
	struct completion done;
	struct kmem_cache *cache;
	int error;
};

static void free_cache_destroy(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *free_cache_create(struct kunit *test,
					    const char *name)
{
	struct kmem_cache *cache;

	cache = kmem_cache_create(name, sizeof(struct free_object), 0,
				  SLAB_NO_MERGE, NULL);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	return cache;
}

static void free_object_validate(struct kunit *test, struct free_object *object)
{
	KUNIT_ASSERT_NOT_NULL(test, object);
	object->first = 0x123456789abcdef0ULL;
	object->second = ~object->first;
	KUNIT_EXPECT_EQ(test, object->second, ~object->first);
}

static void free_cache_entry(struct kunit *test)
{
	struct kmem_cache *cache;
	struct free_object *object;

	cache = free_cache_create(test, "rust_slab_free_cache");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	free_object_validate(test, object);
	kmem_cache_free(cache, object);

	kmem_cache_destroy(cache);
	kunit_remove_action(test, free_cache_destroy, cache);
}

static void free_general_entry(struct kunit *test)
{
	struct free_object *object;
	void *large;
	size_t size = READ_ONCE(free_object_size);

	object = kmalloc(size, GFP_KERNEL);
	free_object_validate(test, object);
	kfree(object);

	large = kmalloc(READ_ONCE(free_object_large_size), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, large);
	*(u8 *)large = 0x5a;
	*((u8 *)large + free_object_large_size - 1) = 0xa5;
	kfree(large);

	kfree(NULL);
}

static void free_zero_size(struct kunit *test)
{
	void *object;

	object = kmalloc(0, GFP_KERNEL);
	KUNIT_EXPECT_PTR_EQ(test, ZERO_SIZE_PTR, object);
	kfree(object);
}

#ifdef CONFIG_SLAB_FREELIST_HARDENED
static void free_invalid_cache(struct kunit *test)
{
	struct kmem_cache *first;
	struct kmem_cache *second;
	struct free_object *object;

	first = free_cache_create(test, "rust_slab_free_first");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, first));
	second = free_cache_create(test, "rust_slab_free_second");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, second));

	object = kmem_cache_alloc(first, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kunit_warning_suppress(test)
	{
		kmem_cache_free(second, object);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
	kmem_cache_free(first, object);

	kmem_cache_destroy(second);
	kunit_remove_action(test, free_cache_destroy, second);
	kmem_cache_destroy(first);
	kunit_remove_action(test, free_cache_destroy, first);
}
#endif

#ifdef CONFIG_RUST_SLAB_OBJECT_FREE
static void free_caller_propagation(struct kunit *test)
{
	struct kmem_cache *cache;
	struct free_object *object;
	unsigned long recorded;
#ifdef CONFIG_KALLSYMS_ALL
	const char *symbol;
	char namebuf[KSYM_NAME_LEN];
	char *modname;
#endif

	cache = free_cache_create(test, "rust_slab_free_caller");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kmem_cache_free(cache, object);
	recorded = rust_slab_free_test_last_caller();
	KUNIT_ASSERT_NE(test, 0, recorded);
#ifdef CONFIG_KALLSYMS_ALL
	symbol = kallsyms_lookup(recorded, NULL, NULL, &modname, namebuf);
	KUNIT_ASSERT_NOT_NULL(test, symbol);
	KUNIT_EXPECT_NULL(test, modname);
	KUNIT_EXPECT_STREQ(test, "free_caller_propagation", symbol);
#endif

	object = kmalloc(READ_ONCE(free_object_size), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kfree(object);
	recorded = rust_slab_free_test_last_caller();
	KUNIT_ASSERT_NE(test, 0, recorded);
#ifdef CONFIG_KALLSYMS_ALL
	symbol = kallsyms_lookup(recorded, NULL, NULL, &modname, namebuf);
	KUNIT_ASSERT_NOT_NULL(test, symbol);
	KUNIT_EXPECT_NULL(test, modname);
	KUNIT_EXPECT_STREQ(test, "free_caller_propagation", symbol);
#endif

	kmem_cache_destroy(cache);
	kunit_remove_action(test, free_cache_destroy, cache);
}

static void free_failures(struct kunit *test)
{
	struct kmem_cache *cache;
	struct free_object *object;
	void *large;

	cache = free_cache_create(test, "rust_slab_free_failure");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_slab_free_test_reset();
	rust_slab_free_test_fail_next(RUST_SLAB_FREE_TEST_FAIL_SLAB);
	kmem_cache_free(cache, object);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_free_test_failure_count());
	rust_slab_free_test_reset();
	kmem_cache_free(cache, object);

	object = kmalloc(READ_ONCE(free_object_size), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	rust_slab_free_test_fail_next(RUST_SLAB_FREE_TEST_FAIL_SLAB);
	kfree(object);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_free_test_failure_count());
	rust_slab_free_test_reset();
	kfree(object);

	large = kmalloc(READ_ONCE(free_object_large_size), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, large);
	rust_slab_free_test_fail_next(RUST_SLAB_FREE_TEST_FAIL_LARGE);
	kfree(large);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_free_test_failure_count());
	rust_slab_free_test_reset();
	kfree(large);

	kmem_cache_destroy(cache);
	kunit_remove_action(test, free_cache_destroy, cache);
}
#endif

static void free_lifecycle(struct kunit *test)
{
	struct kmem_cache *cache;
	struct free_object *object;

	cache = free_cache_create(test, "rust_slab_free_lifecycle");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	kmem_cache_free(cache, object);
	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));

	kmem_cache_destroy(cache);
	kunit_remove_action(test, free_cache_destroy, cache);
}

static void free_worker(struct work_struct *work)
{
	struct free_worker *worker =
		container_of(work, struct free_worker, work);
	size_t size = READ_ONCE(free_object_size);
	unsigned int index;

	for (index = 0; index < SLAB_FREE_ITERATIONS; index++) {
		struct free_object *cache_object;
		struct free_object *general_object;

		cache_object = kmem_cache_alloc(worker->cache, GFP_KERNEL);
		if (!cache_object) {
			worker->error = -ENOMEM;
			break;
		}
		cache_object->first = index;
		cache_object->second = ~cache_object->first;

		general_object = kmalloc(size, GFP_KERNEL);
		if (!general_object) {
			kmem_cache_free(worker->cache, cache_object);
			worker->error = -ENOMEM;
			break;
		}
		general_object->first = cache_object->second;
		general_object->second = ~general_object->first;

		kfree(general_object);
		kmem_cache_free(worker->cache, cache_object);
	}

	complete(&worker->done);
}

static void free_concurrent(struct kunit *test)
{
	struct free_worker *workers;
	struct kmem_cache *cache;
	unsigned int index;

	cache = free_cache_create(test, "rust_slab_free_concurrent");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, free_cache_destroy, cache));

	workers = kunit_kcalloc(test, SLAB_FREE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < SLAB_FREE_WORKERS; index++) {
		workers[index].cache = cache;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, free_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < SLAB_FREE_WORKERS; index++) {
		unsigned long timeout = msecs_to_jiffies(SLAB_FREE_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	kmem_cache_destroy(cache);
	kunit_remove_action(test, free_cache_destroy, cache);
}

static struct kunit_case slab_object_free_test_cases[] = {
	KUNIT_CASE(free_cache_entry),
	KUNIT_CASE(free_general_entry),
	KUNIT_CASE(free_zero_size),
#ifdef CONFIG_SLAB_FREELIST_HARDENED
	KUNIT_CASE(free_invalid_cache),
#endif
#ifdef CONFIG_RUST_SLAB_OBJECT_FREE
	KUNIT_CASE(free_caller_propagation),
	KUNIT_CASE(free_failures),
#endif
	KUNIT_CASE(free_lifecycle),
	KUNIT_CASE(free_concurrent),
	{}
};

static struct kunit_suite slab_object_free_test_suite = {
	.name = "slab_object_free",
	.test_cases = slab_object_free_test_cases,
};

kunit_test_suite(slab_object_free_test_suite);
