// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/slab-cache-lifecycle-rust.h>
#include <linux/workqueue.h>

#define SLAB_CACHE_WORKERS 4
#define SLAB_CACHE_TIMEOUT_MS 5000

struct slab_cache_object {
	u64 first;
	u64 second;
};

struct slab_cache_aligned_object {
	u8 data[65];
};

struct slab_cache_worker {
	struct work_struct work;
	struct completion done;
	char name[32];
	int error;
};

static void slab_cache_destroy_action(void *data)
{
	kmem_cache_destroy(data);
}

static struct kmem_cache *slab_cache_create(struct kunit *test,
					    const char *name)
{
	struct kmem_cache *cache;

	cache = kmem_cache_create(name, sizeof(struct slab_cache_object), 0,
				  SLAB_NO_MERGE, NULL);
	KUNIT_ASSERT_NOT_NULL(test, cache);
	return cache;
}

static void slab_cache_lifecycle(struct kunit *test)
{
	struct slab_cache_object *object;
	struct kmem_cache *cache;

	cache = slab_cache_create(test, "rust_slab_cache_lifecycle");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 cache));

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	object->first = 0x123456789abcdef0ULL;
	object->second = ~object->first;
	kmem_cache_free(cache, object);

	KUNIT_EXPECT_EQ(test, 0, kmem_cache_shrink(cache));
	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_cache_destroy_action, cache);
}

static void slab_cache_no_merge(struct kunit *test)
{
	struct kmem_cache *first;
	struct kmem_cache *second;

	first = slab_cache_create(test, "rust_slab_cache_first");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 first));
	second = slab_cache_create(test, "rust_slab_cache_second");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 second));

	KUNIT_EXPECT_PTR_NE(test, first, second);

	kmem_cache_destroy(second);
	kunit_remove_action(test, slab_cache_destroy_action, second);
	kmem_cache_destroy(first);
	kunit_remove_action(test, slab_cache_destroy_action, first);
}

static void slab_cache_noop_ctor(void *object)
{
	(void)object;
}

static void slab_cache_ctor_no_merge(struct kunit *test)
{
	struct kmem_cache *first;
	struct kmem_cache *second;

	first = kmem_cache_create("rust_slab_ctor_first",
				  sizeof(struct slab_cache_object), 0, 0,
				  slab_cache_noop_ctor);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 first));
	second = kmem_cache_create("rust_slab_ctor_second",
				   sizeof(struct slab_cache_object), 0, 0,
				   slab_cache_noop_ctor);
	KUNIT_ASSERT_NOT_NULL(test, second);

	KUNIT_EXPECT_PTR_NE(test, first, second);

	kmem_cache_destroy(second);
	kmem_cache_destroy(first);
	kunit_remove_action(test, slab_cache_destroy_action, first);
}

static void slab_cache_alignment(struct kunit *test)
{
	struct slab_cache_aligned_object *object;
	struct kmem_cache_args args = {};
	struct kmem_cache *hwcache;
	struct kmem_cache *custom;

	hwcache = __kmem_cache_create_args("rust_slab_hwcache_align",
					   sizeof(*object), &args,
					   SLAB_NO_MERGE | SLAB_HWCACHE_ALIGN);
	KUNIT_ASSERT_NOT_NULL(test, hwcache);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 hwcache));
	KUNIT_EXPECT_GE(test, args.align, L1_CACHE_BYTES);
	KUNIT_EXPECT_EQ(test, 0U, args.align & (args.align - 1));

	object = kmem_cache_alloc(hwcache, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, object);
	KUNIT_EXPECT_EQ(test, 0UL, (unsigned long)object % args.align);
	kmem_cache_free(hwcache, object);

	args.align = 256;
	custom = __kmem_cache_create_args("rust_slab_custom_align",
					  sizeof(struct slab_cache_object),
					  &args, SLAB_NO_MERGE);
	KUNIT_ASSERT_NOT_NULL(test, custom);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 custom));
	KUNIT_EXPECT_GE(test, args.align, 256U);

	kmem_cache_destroy(custom);
	kunit_remove_action(test, slab_cache_destroy_action, custom);
	kmem_cache_destroy(hwcache);
	kunit_remove_action(test, slab_cache_destroy_action, hwcache);
}

static void slab_cache_invalid_args(struct kunit *test)
{
	struct kmem_cache_args args = {
		.use_freeptr_offset = true,
		.freeptr_offset = sizeof(struct slab_cache_object),
	};
	struct kmem_cache *cache;

	cache = __kmem_cache_create_args("rust_slab_bad_freeptr",
					 sizeof(struct slab_cache_object),
					 &args, SLAB_NO_MERGE);
	KUNIT_EXPECT_NULL(test, cache);

	args = (struct kmem_cache_args){};
	cache = __kmem_cache_create_args("rust_slab_bad_flags",
					 sizeof(struct slab_cache_object),
					 &args, (slab_flags_t)BIT(31));
	KUNIT_EXPECT_NULL(test, cache);
}

#ifdef CONFIG_DEBUG_VM
static void slab_cache_debug_vm_rejections(struct kunit *test)
{
	struct kmem_cache_args args = {};
	struct kmem_cache *cache;
	unsigned int too_big;

	if (KMALLOC_MAX_SIZE > UINT_MAX) {
		kunit_skip(test,
			   "invalid unsigned object size is unrepresentable");
		return;
	}

	cache = __kmem_cache_create_args(NULL, sizeof(struct slab_cache_object),
					 &args, SLAB_NO_MERGE);
	KUNIT_EXPECT_NULL(test, cache);

	too_big = KMALLOC_MAX_SIZE + 1;
	cache = __kmem_cache_create_args("rust_slab_too_big", too_big, &args,
					 SLAB_NO_MERGE);
	KUNIT_EXPECT_NULL(test, cache);
}
#endif

static void slab_cache_null_destroy(struct kunit *test)
{
	kmem_cache_destroy(NULL);
}

#ifdef CONFIG_RUST_SLAB_CACHE_LIFECYCLE
static void slab_cache_merge_alias(struct kunit *test)
{
	struct kmem_cache *first;
	struct kmem_cache *second;

	if (IS_ENABLED(CONFIG_KASAN) ||
	    !rust_helper_slab_test_merge_enabled()) {
		kunit_skip(test, "slab cache merging is disabled");
		return;
	}

	first = kmem_cache_create("rust_slab_alias_first",
				  sizeof(struct slab_cache_object), 0, 0, NULL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 first));
	second = kmem_cache_create("rust_slab_alias_second",
				   sizeof(struct slab_cache_object), 0, 0,
				   NULL);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_EXPECT_PTR_EQ(test, first, second);

	kmem_cache_destroy(second);

	second = kmem_cache_alloc(first, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);
	kmem_cache_free(first, second);
	kmem_cache_destroy(first);
	kunit_remove_action(test, slab_cache_destroy_action, first);
}

static void slab_cache_create_failures(struct kunit *test)
{
	struct kmem_cache_args args = {
		.align = __alignof__(struct slab_cache_object),
	};
	struct kmem_cache *cache;

	rust_slab_test_reset();
	rust_slab_test_fail_next(RUST_SLAB_TEST_FAIL_CREATE_NAME);
	cache = __kmem_cache_create_args("rust_slab_fail_name",
					 sizeof(struct slab_cache_object),
					 &args, SLAB_NO_MERGE);
	KUNIT_EXPECT_NULL(test, cache);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_test_failure_count());

	rust_slab_test_reset();
	rust_slab_test_fail_next(RUST_SLAB_TEST_FAIL_CREATE_CACHE);
	cache = __kmem_cache_create_args("rust_slab_fail_cache",
					 sizeof(struct slab_cache_object),
					 &args, SLAB_NO_MERGE);
	KUNIT_EXPECT_NULL(test, cache);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_test_failure_count());
	rust_slab_test_reset();
}

static void slab_cache_destroy_shrink_failures(struct kunit *test)
{
	struct slab_cache_object *object;
	struct kmem_cache *cache;
	int ret;

	cache = slab_cache_create(test, "rust_slab_destroy_failures");
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, slab_cache_destroy_action,
					 cache));

	rust_slab_test_reset();
	rust_slab_test_fail_next(RUST_SLAB_TEST_FAIL_SHRINK);
	ret = kmem_cache_shrink(cache);
	KUNIT_EXPECT_EQ(test, -EAGAIN, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_test_failure_count());

	rust_slab_test_reset();
	rust_slab_test_fail_next(RUST_SLAB_TEST_FAIL_DESTROY_EARLY);
	kmem_cache_destroy(cache);
	KUNIT_EXPECT_EQ(test, 1, rust_slab_test_failure_count());

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	KUNIT_EXPECT_NOT_NULL(test, object);
	if (object)
		kmem_cache_free(cache, object);

	rust_slab_test_reset();
	kmem_cache_destroy(cache);
	kunit_remove_action(test, slab_cache_destroy_action, cache);
}
#endif

static void slab_cache_worker(struct work_struct *work)
{
	struct slab_cache_worker *worker =
		container_of(work, struct slab_cache_worker, work);
	struct slab_cache_object *object;
	struct kmem_cache *cache;

	cache = kmem_cache_create(worker->name,
				  sizeof(struct slab_cache_object), 0,
				  SLAB_NO_MERGE, NULL);
	if (!cache) {
		worker->error = -ENOMEM;
		goto done;
	}

	object = kmem_cache_alloc(cache, GFP_KERNEL);
	if (!object) {
		worker->error = -ENOMEM;
		goto destroy;
	}
	object->first = (unsigned long)worker;
	object->second = object->first;
	kmem_cache_free(cache, object);

	worker->error = kmem_cache_shrink(cache);
	if (worker->error)
		goto destroy;

destroy:
	kmem_cache_destroy(cache);
done:
	complete(&worker->done);
}

static void slab_cache_concurrent_lifecycle(struct kunit *test)
{
	struct slab_cache_worker *workers;
	unsigned int index;

	workers = kunit_kcalloc(test, SLAB_CACHE_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < SLAB_CACHE_WORKERS; index++) {
		scnprintf(workers[index].name, sizeof(workers[index].name),
			  "rust_slab_worker_%u", index);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, slab_cache_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	for (index = 0; index < SLAB_CACHE_WORKERS; index++) {
		unsigned long remaining;
		unsigned long timeout;

		timeout = msecs_to_jiffies(SLAB_CACHE_TIMEOUT_MS);
		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		KUNIT_ASSERT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}
}

static struct kunit_case slab_cache_lifecycle_test_cases[] = {
	KUNIT_CASE(slab_cache_lifecycle),
	KUNIT_CASE(slab_cache_no_merge),
	KUNIT_CASE(slab_cache_ctor_no_merge),
	KUNIT_CASE(slab_cache_alignment),
	KUNIT_CASE(slab_cache_invalid_args),
#ifdef CONFIG_DEBUG_VM
	KUNIT_CASE(slab_cache_debug_vm_rejections),
#endif
	KUNIT_CASE(slab_cache_null_destroy),
#ifdef CONFIG_RUST_SLAB_CACHE_LIFECYCLE
	KUNIT_CASE(slab_cache_merge_alias),
	KUNIT_CASE(slab_cache_create_failures),
	KUNIT_CASE(slab_cache_destroy_shrink_failures),
#endif
	KUNIT_CASE(slab_cache_concurrent_lifecycle),
	{}
};

static struct kunit_suite slab_cache_lifecycle_test_suite = {
	.name = "slab_cache_lifecycle",
	.test_cases = slab_cache_lifecycle_test_cases,
};

kunit_test_suite(slab_cache_lifecycle_test_suite);
