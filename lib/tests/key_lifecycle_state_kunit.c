// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/key.h>
#include <linux/key-lifecycle-state-rust.h>
#include <linux/key-type.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#define KEY_LIFECYCLE_TEST_WORKERS 4
#define KEY_LIFECYCLE_TEST_ROUNDS 64
#define KEY_LIFECYCLE_TEST_TIMEOUT (5 * HZ)

extern struct rb_root key_serial_tree;
extern spinlock_t key_serial_lock;
extern struct work_struct key_gc_work;

static const key_perm_t lifecycle_test_perm = KEY_POS_ALL | KEY_USR_ALL |
					      KEY_GRP_ALL | KEY_OTH_ALL;

static atomic_t lifecycle_test_instantiated;
static atomic_t lifecycle_test_updated;
static atomic_t lifecycle_test_revoked;
static atomic_t lifecycle_test_destroyed;

static int lifecycle_test_preparse(struct key_preparsed_payload *prep)
{
	void *payload;

	payload = kzalloc(16, GFP_KERNEL);
	if (!payload)
		return -ENOMEM;
	if (prep->data && prep->datalen)
		memcpy(payload, prep->data, min(prep->datalen, (size_t)16));
	prep->payload.data[0] = payload;
	prep->quotalen = 16;
	return 0;
}

static void lifecycle_test_free_preparse(struct key_preparsed_payload *prep)
{
	kfree(prep->payload.data[0]);
	prep->payload.data[0] = NULL;
}

static int lifecycle_test_instantiate(struct key *key,
				      struct key_preparsed_payload *prep)
{
	int ret;

	ret = generic_key_instantiate(key, prep);
	if (ret == 0)
		atomic_inc(&lifecycle_test_instantiated);
	return ret;
}

static int lifecycle_test_update(struct key *key,
				 struct key_preparsed_payload *prep)
{
	void *old;
	int ret;

	ret = key_payload_reserve(key, prep->quotalen);
	if (ret)
		return ret;

	old = key->payload.data[0];
	rcu_assign_keypointer(key, prep->payload.data[0]);
	prep->payload.data[0] = NULL;
	kfree(old);
	atomic_inc(&lifecycle_test_updated);
	return 0;
}

static void lifecycle_test_revoke(struct key *key)
{
	atomic_inc(&lifecycle_test_revoked);
}

static void lifecycle_test_destroy(struct key *key)
{
	kfree(key->payload.data[0]);
	key->payload.data[0] = NULL;
	atomic_inc(&lifecycle_test_destroyed);
}

static struct key_type lifecycle_test_type = {
	.name = "rust-key-lifecycle-test",
	.def_datalen = 16,
	.preparse = lifecycle_test_preparse,
	.free_preparse = lifecycle_test_free_preparse,
	.instantiate = lifecycle_test_instantiate,
	.update = lifecycle_test_update,
	.revoke = lifecycle_test_revoke,
	.destroy = lifecycle_test_destroy,
};

static int lifecycle_test_suite_init(struct kunit_suite *suite)
{
	return register_key_type(&lifecycle_test_type);
}

static void lifecycle_test_suite_exit(struct kunit_suite *suite)
{
	unregister_key_type(&lifecycle_test_type);
}

static void lifecycle_test_reset_events(void)
{
	atomic_set(&lifecycle_test_instantiated, 0);
	atomic_set(&lifecycle_test_updated, 0);
	atomic_set(&lifecycle_test_revoked, 0);
	atomic_set(&lifecycle_test_destroyed, 0);
}

static void lifecycle_test_drain(void)
{
	flush_work(&key_gc_work);
	synchronize_rcu();
	rcu_barrier();
	flush_work(&key_gc_work);
	synchronize_rcu();
	rcu_barrier();
	flush_work(&key_gc_work);
}

static struct key *lifecycle_test_alloc(const char *description, kuid_t uid,
					unsigned long flags)
{
	return key_alloc(&lifecycle_test_type, description, uid,
			 GLOBAL_ROOT_GID, current_cred(), lifecycle_test_perm,
			 flags, NULL);
}

static struct key *lifecycle_test_alloc_keyring(const char *description)
{
	return keyring_alloc(description, current_fsuid(), current_fsgid(),
			     current_cred(), lifecycle_test_perm,
			     KEY_ALLOC_NOT_IN_QUOTA, NULL, NULL);
}

static void lifecycle_test_put_keyring(struct key *keyring)
{
	if (!IS_ERR_OR_NULL(keyring)) {
		keyring_clear(keyring);
		key_put(keyring);
	}
}

static unsigned long lifecycle_test_ring_count(struct key *keyring)
{
	unsigned long count;

	down_read(&keyring->sem);
	count = keyring->keys.nr_leaves_on_tree;
	up_read(&keyring->sem);
	return count;
}

static void lifecycle_test_quota_payload(struct kunit *test)
{
	struct key_preparsed_payload prep = {};
	struct key *key;
	void *payload;

	lifecycle_test_reset_events();
	key = lifecycle_test_alloc("lifecycle-quota", KUIDT_INIT(12345),
				   KEY_ALLOC_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(key));
	KUNIT_ASSERT_EQ(test, 16, key->datalen);

	KUNIT_EXPECT_EQ(test, -EDQUOT, key_payload_reserve(key, 30000));
	KUNIT_EXPECT_EQ(test, 16, key->datalen);
	KUNIT_EXPECT_EQ(test, 0, key_payload_reserve(key, 64));
	KUNIT_EXPECT_EQ(test, 64, key->datalen);

	payload = kmalloc(32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, payload);
	prep.payload.data[0] = payload;
	prep.quotalen = 32;
	KUNIT_EXPECT_EQ(test, 0, generic_key_instantiate(key, &prep));
	KUNIT_EXPECT_EQ(test, 32, key->datalen);
	KUNIT_EXPECT_PTR_EQ(test, payload, key->payload.data[0]);
	KUNIT_EXPECT_NULL(test, prep.payload.data[0]);

	kfree(key->payload.data[0]);
	key->payload.data[0] = NULL;
	key_put(key);
	lifecycle_test_drain();
}

static void lifecycle_test_lookup_release(struct kunit *test)
{
	static const char payload[] = "lookup-payload";
	struct key *key;
	struct key *found;
	key_serial_t serial;
	int before;

	lifecycle_test_reset_events();
	key = lifecycle_test_alloc("lifecycle-lookup", KUIDT_INIT(12346),
				   KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(key));
	KUNIT_ASSERT_EQ(test, 0,
			key_instantiate_and_link(key, payload, sizeof(payload),
						 NULL, NULL));
	serial = key->serial;
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, key->state);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&key->usage));

	found = key_lookup(key->serial);
	KUNIT_ASSERT_FALSE(test, IS_ERR(found));
	KUNIT_EXPECT_PTR_EQ(test, key, found);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&key->usage));
	key_put(found);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&key->usage));

	before = atomic_read(&lifecycle_test_destroyed);
	key_put(key);
	lifecycle_test_drain();
	KUNIT_EXPECT_EQ(test, before + 1,
			atomic_read(&lifecycle_test_destroyed));
	found = key_lookup(serial);
	KUNIT_EXPECT_TRUE(test, IS_ERR(found));
	KUNIT_EXPECT_EQ(test, -ENOKEY, PTR_ERR(found));
}

static void lifecycle_test_construct_negative(struct kunit *test)
{
	static const char payload[] = "construct-payload";
	struct key *keyring, *positive, *negative;
	time64_t expiry;

	lifecycle_test_reset_events();
	keyring = lifecycle_test_alloc_keyring("lifecycle-construct-ring");
	positive = lifecycle_test_alloc("lifecycle-positive", KUIDT_INIT(12347),
					KEY_ALLOC_NOT_IN_QUOTA);
	negative = lifecycle_test_alloc("lifecycle-negative", KUIDT_INIT(12347),
					KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(keyring));
	KUNIT_ASSERT_FALSE(test, IS_ERR(positive));
	KUNIT_ASSERT_FALSE(test, IS_ERR(negative));

	KUNIT_EXPECT_EQ(test, 0,
			key_instantiate_and_link(positive, payload,
						 sizeof(payload), keyring,
						 NULL));
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, positive->state);
	KUNIT_EXPECT_EQ(test, 1, lifecycle_test_ring_count(keyring));

	KUNIT_EXPECT_EQ(test, 0,
			key_reject_and_link(negative, 60, ENOKEY, keyring,
					    NULL));
	KUNIT_EXPECT_EQ(test, -ENOKEY, negative->state);
	KUNIT_EXPECT_EQ(test, 2, lifecycle_test_ring_count(keyring));
	expiry = negative->expiry;
	KUNIT_EXPECT_GT(test, expiry, ktime_get_real_seconds());
	KUNIT_EXPECT_NE(test, TIME64_MAX, expiry);

	KUNIT_EXPECT_EQ(test, 0,
			key_update(make_key_ref(negative, false), payload,
				   sizeof(payload)));
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, negative->state);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&lifecycle_test_updated));

	lifecycle_test_put_keyring(keyring);
	key_put(positive);
	key_put(negative);
	lifecycle_test_drain();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&lifecycle_test_destroyed));
}

static void lifecycle_test_create_update(struct kunit *test)
{
	static const char payload[] = "create-payload";
	struct key *keyring;
	key_ref_t first, same, updated, extra;
	struct key *key;
	key_serial_t serial;

	lifecycle_test_reset_events();
	keyring = lifecycle_test_alloc_keyring("lifecycle-create-ring");
	KUNIT_ASSERT_FALSE(test, IS_ERR(keyring));

	first = key_create_or_update(make_key_ref(keyring, true),
				     lifecycle_test_type.name,
				     "lifecycle-created", payload,
				     sizeof(payload), KEY_PERM_UNDEF,
				     KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(first));
	key = key_ref_to_ptr(first);
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, key->state);
	KUNIT_EXPECT_EQ(test, 1, lifecycle_test_ring_count(keyring));

	same = key_create(make_key_ref(keyring, true), lifecycle_test_type.name,
			  "lifecycle-created", payload, sizeof(payload),
			  KEY_PERM_UNDEF, KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(same));
	KUNIT_EXPECT_EQ(test, -EEXIST, PTR_ERR(same));

	updated = key_create_or_update(make_key_ref(keyring, true),
				       lifecycle_test_type.name,
				       "lifecycle-created", payload,
				       sizeof(payload), KEY_PERM_UNDEF,
				       KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(updated));
	KUNIT_EXPECT_PTR_EQ(test, key, key_ref_to_ptr(updated));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&lifecycle_test_updated));
	serial = key->serial;

	key_ref_put(first);
	key_ref_put(updated);

	key = key_lookup(serial);
	KUNIT_ASSERT_FALSE(test, IS_ERR(key));
	KUNIT_EXPECT_EQ(test, 0,
			key_update(make_key_ref(key, true), payload,
				   sizeof(payload)));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&lifecycle_test_updated));
	key_put(key);

	extra = key_create(make_key_ref(keyring, true),
			   lifecycle_test_type.name, "lifecycle-created-two",
			   payload, sizeof(payload), KEY_PERM_UNDEF,
			   KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(extra));
	key_ref_put(extra);
	KUNIT_EXPECT_EQ(test, 2, lifecycle_test_ring_count(keyring));

	lifecycle_test_put_keyring(keyring);
	lifecycle_test_drain();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&lifecycle_test_destroyed));
}

static void lifecycle_test_timeout_revoke(struct kunit *test)
{
	static const char payload[] = "timeout-payload";
	struct key *key;
	time64_t before, expiry;

	lifecycle_test_reset_events();
	key = lifecycle_test_alloc("lifecycle-timeout", KUIDT_INIT(12348),
				   KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(key));
	KUNIT_ASSERT_EQ(test, 0,
			key_instantiate_and_link(key, payload, sizeof(payload),
						 NULL, NULL));

	before = ktime_get_real_seconds();
	key_set_timeout(key, 60);
	expiry = key->expiry;
	KUNIT_EXPECT_GT(test, expiry, before);
	KUNIT_EXPECT_NE(test, TIME64_MAX, expiry);
	key_set_timeout(key, 0);
	KUNIT_EXPECT_EQ(test, TIME64_MAX, key->expiry);

	key_revoke(key);
	KUNIT_EXPECT_TRUE(test, test_bit(KEY_FLAG_REVOKED, &key->flags));
	KUNIT_EXPECT_GE(test, key->revoked_at, before);
	key_revoke(key);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&lifecycle_test_revoked));

	key_invalidate(key);
	KUNIT_EXPECT_TRUE(test, test_bit(KEY_FLAG_INVALIDATED, &key->flags));

	key_put(key);
	lifecycle_test_drain();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&lifecycle_test_destroyed));
}

static void lifecycle_test_final_gc(struct kunit *test)
{
	static const char payload[] = "gc-payload";
	struct key *positive, *negative;
	int destroyed;

	lifecycle_test_reset_events();
	positive = lifecycle_test_alloc("lifecycle-gc-positive",
					KUIDT_INIT(12349),
					KEY_ALLOC_NOT_IN_QUOTA);
	negative = lifecycle_test_alloc("lifecycle-gc-negative",
					KUIDT_INIT(12349),
					KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(positive));
	KUNIT_ASSERT_FALSE(test, IS_ERR(negative));

	KUNIT_ASSERT_EQ(test, 0,
			key_instantiate_and_link(positive, payload,
						 sizeof(payload), NULL, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			key_reject_and_link(negative, 60, ENOKEY, NULL, NULL));

	destroyed = atomic_read(&lifecycle_test_destroyed);
	key_put(positive);
	key_put(negative);
	lifecycle_test_drain();
	KUNIT_EXPECT_EQ(test, destroyed + 1,
			atomic_read(&lifecycle_test_destroyed));
}

struct lifecycle_test_worker {
	struct completion done;
	atomic_t errors;
	struct key *shared;
	unsigned int index;
};

static int lifecycle_test_worker(void *data)
{
	struct lifecycle_test_worker *worker = data;
	static const char payload[] = "worker-payload";
	unsigned int round;

	for (round = 0; round < KEY_LIFECYCLE_TEST_ROUNDS; round++) {
		char description[64];
		struct key *own, *found;
		size_t data_len = 24 + (round % 8);

		found = key_lookup(worker->shared->serial);
		if (IS_ERR(found)) {
			atomic_inc(&worker->errors);
			break;
		}
		if (key_payload_reserve(found, data_len)) {
			key_put(found);
			atomic_inc(&worker->errors);
			break;
		}
		key_set_timeout(found, round & 1 ? 60 : 0);
		key_put(found);

		scnprintf(description, sizeof(description), "lifecycle-w%u-r%u",
			  worker->index, round);
		own = lifecycle_test_alloc(description, KUIDT_INIT(12350),
					   KEY_ALLOC_IN_QUOTA);
		if (IS_ERR(own)) {
			atomic_inc(&worker->errors);
			break;
		}
		if (key_instantiate_and_link(own, payload, sizeof(payload),
					     NULL, NULL)) {
			atomic_inc(&worker->errors);
			key_put(own);
			break;
		}
		found = key_lookup(own->serial);
		if (IS_ERR(found)) {
			atomic_inc(&worker->errors);
			key_put(own);
			break;
		}
		if (key_payload_reserve(found, 32)) {
			key_put(found);
			key_put(own);
			atomic_inc(&worker->errors);
			break;
		}
		key_put(found);
		key_put(own);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void lifecycle_test_concurrent(struct kunit *test)
{
	static const char payload[] = "shared-payload";
	struct lifecycle_test_worker workers[KEY_LIFECYCLE_TEST_WORKERS];
	struct task_struct *tasks[KEY_LIFECYCLE_TEST_WORKERS];
	struct key *shared;
	bool timed_out = false;
	int index;

	if (num_online_cpus() < KEY_LIFECYCLE_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	lifecycle_test_reset_events();
	shared = lifecycle_test_alloc("lifecycle-shared", KUIDT_INIT(12350),
				      KEY_ALLOC_IN_QUOTA);
	KUNIT_ASSERT_FALSE(test, IS_ERR(shared));
	KUNIT_ASSERT_EQ(test, 0,
			key_instantiate_and_link(shared, payload,
						 sizeof(payload), NULL, NULL));

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < KEY_LIFECYCLE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].shared = shared;
		workers[index].index = index;
		tasks[index] = kthread_run(lifecycle_test_worker,
					   &workers[index], "key-lifecycle-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < KEY_LIFECYCLE_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 KEY_LIFECYCLE_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < KEY_LIFECYCLE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);

	key_put(shared);
	lifecycle_test_drain();
}

#ifdef CONFIG_RUST_KEY_LIFECYCLE_STATE

static void lifecycle_test_arm_failure(unsigned int stage)
{
	rust_key_lifecycle_test_reset();
	rust_key_lifecycle_test_fail_next(stage);
}

static void lifecycle_test_expect_failure(struct kunit *test,
					  unsigned int stage)
{
	KUNIT_EXPECT_EQ(test, 1, rust_key_lifecycle_test_failure_count());
	KUNIT_EXPECT_GT(test, rust_key_lifecycle_test_count(stage), 0);
}

static struct key *lifecycle_test_detach_for_gc(const char *description)
{
	static const char payload[] = "bridge-payload";
	struct key *key;
	unsigned long flags;

	key = lifecycle_test_alloc(description, KUIDT_INIT(12351),
				   KEY_ALLOC_NOT_IN_QUOTA);
	if (IS_ERR(key))
		return key;
	if (key_instantiate_and_link(key, payload, sizeof(payload), NULL, NULL))
		return ERR_PTR(-EIO);

	spin_lock_irqsave(&key_serial_lock, flags);
	rb_erase(&key->serial_node, &key_serial_tree);
	spin_unlock_irqrestore(&key_serial_lock, flags);
	if (!refcount_dec_and_test(&key->usage))
		return ERR_PTR(-EIO);
	clear_bit_unlock(KEY_FLAG_USER_ALIVE, &key->flags);
	return key;
}

static const char lifecycle_test_failure_payload[] = "failure-payload";

static noinline void
lifecycle_test_entry_construct_failures(struct kunit *test, struct key *key,
					struct key *keyring)
{
	unsigned int stage;
	int result;

	stage = KEY_LIFECYCLE_TEST_PAYLOAD_ENTRY;
	lifecycle_test_arm_failure(stage);
	result = key_payload_reserve(key, 64);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 16, key->datalen);
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_INSTANTIATE_ENTRY;
	lifecycle_test_arm_failure(stage);
	result = key_instantiate_and_link(
		key, lifecycle_test_failure_payload,
		sizeof(lifecycle_test_failure_payload), keyring, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_UNINSTANTIATED, key->state);
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_REJECT_ENTRY;
	lifecycle_test_arm_failure(stage);
	result = key_reject_and_link(key, 60, ENOKEY, keyring, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_UNINSTANTIATED, key->state);
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_entry_reference_failures(struct kunit *test,
							     struct key *key)
{
	unsigned int stage;
	key_ref_t ref;

	stage = KEY_LIFECYCLE_TEST_PUT_ENTRY;
	lifecycle_test_arm_failure(stage);
	key_put(key);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&key->usage));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_LOOKUP_ENTRY;
	lifecycle_test_arm_failure(stage);
	ref = ERR_CAST(key_lookup(key->serial));
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_SET_TIMEOUT_ENTRY;
	lifecycle_test_arm_failure(stage);
	key_set_timeout(key, 60);
	KUNIT_EXPECT_EQ(test, TIME64_MAX, key->expiry);
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_entry_state_failures(struct kunit *test,
							 struct key *key)
{
	unsigned int stage;
	int result;

	stage = KEY_LIFECYCLE_TEST_UPDATE_ENTRY;
	lifecycle_test_arm_failure(stage);
	result = key_update(make_key_ref(key, false),
			    lifecycle_test_failure_payload,
			    sizeof(lifecycle_test_failure_payload));
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_REVOKE_ENTRY;
	lifecycle_test_arm_failure(stage);
	key_revoke(key);
	KUNIT_EXPECT_FALSE(test, test_bit(KEY_FLAG_REVOKED, &key->flags));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_INVALIDATE_ENTRY;
	lifecycle_test_arm_failure(stage);
	key_invalidate(key);
	KUNIT_EXPECT_FALSE(test, test_bit(KEY_FLAG_INVALIDATED, &key->flags));
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_entry_create_failures(struct kunit *test,
							  struct key *keyring)
{
	unsigned int stage;
	key_ref_t ref;

	stage = KEY_LIFECYCLE_TEST_CREATE_UPDATE_ENTRY;
	lifecycle_test_arm_failure(stage);
	ref = key_create_or_update(make_key_ref(keyring, true),
				   lifecycle_test_type.name,
				   "lifecycle-failure-create-update",
				   lifecycle_test_failure_payload,
				   sizeof(lifecycle_test_failure_payload),
				   KEY_PERM_UNDEF, KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_CREATE_ENTRY;
	lifecycle_test_arm_failure(stage);
	ref = key_create(make_key_ref(keyring, true), lifecycle_test_type.name,
			 "lifecycle-failure-create",
			 lifecycle_test_failure_payload,
			 sizeof(lifecycle_test_failure_payload), KEY_PERM_UNDEF,
			 KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_entry_generic_failure(struct kunit *test,
							  struct key *key)
{
	struct key_preparsed_payload prep = {};
	unsigned int stage;
	void *allocated;
	int result;

	allocated = kmalloc(32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, allocated);
	prep.payload.data[0] = allocated;
	prep.quotalen = 32;
	stage = KEY_LIFECYCLE_TEST_GENERIC_ENTRY;
	lifecycle_test_arm_failure(stage);
	result = generic_key_instantiate(key, &prep);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 16, key->datalen);
	KUNIT_EXPECT_PTR_EQ(test, allocated, prep.payload.data[0]);
	lifecycle_test_expect_failure(test, stage);
	kfree(prep.payload.data[0]);
}

static noinline void lifecycle_test_gc_entry_failure(struct kunit *test)
{
	struct list_head graveyard;
	struct key *detached;
	unsigned int stage;
	int destroyed;

	detached =
		lifecycle_test_detach_for_gc("lifecycle-failure-detached-gc");
	KUNIT_ASSERT_FALSE(test, IS_ERR(detached));
	INIT_LIST_HEAD(&graveyard);
	list_add_tail(&detached->graveyard_link, &graveyard);
	destroyed = atomic_read(&lifecycle_test_destroyed);
	stage = KEY_LIFECYCLE_TEST_GC_ENTRY;
	lifecycle_test_arm_failure(stage);
	key_gc_unused_keys(&graveyard);
	KUNIT_EXPECT_FALSE(test, list_empty(&graveyard));
	KUNIT_EXPECT_EQ(test, destroyed,
			atomic_read(&lifecycle_test_destroyed));
	lifecycle_test_expect_failure(test, stage);
	key_gc_unused_keys(&graveyard);
	KUNIT_EXPECT_TRUE(test, list_empty(&graveyard));
	KUNIT_EXPECT_EQ(test, destroyed + 1,
			atomic_read(&lifecycle_test_destroyed));
}

static noinline void lifecycle_test_construct_rollbacks(struct kunit *test,
							struct key *key,
							struct key *keyring)
{
	unsigned int stage;
	int result;

	stage = KEY_LIFECYCLE_TEST_PAYLOAD_QUOTA;
	lifecycle_test_arm_failure(stage);
	result = key_payload_reserve(key, 128);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 16, key->datalen);
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_INSTANTIATE_PREPARSE;
	lifecycle_test_arm_failure(stage);
	result = key_instantiate_and_link(
		key, lifecycle_test_failure_payload,
		sizeof(lifecycle_test_failure_payload), keyring, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_UNINSTANTIATED, key->state);
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_INSTANTIATE_LINKED;
	lifecycle_test_arm_failure(stage);
	result = key_instantiate_and_link(
		key, lifecycle_test_failure_payload,
		sizeof(lifecycle_test_failure_payload), keyring, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_UNINSTANTIATED, key->state);
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_reject_lookup_rollbacks(struct kunit *test,
							    struct key *key,
							    struct key *keyring)
{
	unsigned int stage;
	key_ref_t ref;
	int result;

	stage = KEY_LIFECYCLE_TEST_REJECT_CONSTRUCT;
	lifecycle_test_arm_failure(stage);
	result = key_reject_and_link(key, 60, ENOKEY, keyring, NULL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_UNINSTANTIATED, key->state);
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_LOOKUP_ACQUIRE;
	lifecycle_test_arm_failure(stage);
	ref = ERR_CAST(key_lookup(key->serial));
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&key->usage));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_CREATE_INDEX;
	lifecycle_test_arm_failure(stage);
	ref = key_create(make_key_ref(keyring, true), lifecycle_test_type.name,
			 "rollback-create-index",
			 lifecycle_test_failure_payload,
			 sizeof(lifecycle_test_failure_payload), KEY_PERM_UNDEF,
			 KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);
}

static noinline void lifecycle_test_create_update_rollbacks(struct kunit *test,
							    struct key *key,
							    struct key *keyring)
{
	struct key_preparsed_payload prep = {};
	unsigned int stage;
	void *allocated, *old_payload;
	key_ref_t ref;
	int result;

	stage = KEY_LIFECYCLE_TEST_CREATE_LINK;
	lifecycle_test_arm_failure(stage);
	ref = key_create(make_key_ref(keyring, true), lifecycle_test_type.name,
			 "rollback-create-link", lifecycle_test_failure_payload,
			 sizeof(lifecycle_test_failure_payload), KEY_PERM_UNDEF,
			 KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	stage = KEY_LIFECYCLE_TEST_CREATE_ALLOC;
	lifecycle_test_arm_failure(stage);
	ref = key_create(make_key_ref(keyring, true), lifecycle_test_type.name,
			 "rollback-create-alloc",
			 lifecycle_test_failure_payload,
			 sizeof(lifecycle_test_failure_payload), KEY_PERM_UNDEF,
			 KEY_ALLOC_NOT_IN_QUOTA);
	KUNIT_EXPECT_TRUE(test, IS_ERR(ref));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(ref));
	KUNIT_EXPECT_EQ(test, 0, lifecycle_test_ring_count(keyring));
	lifecycle_test_expect_failure(test, stage);

	rust_key_lifecycle_test_reset();
	KUNIT_ASSERT_EQ(
		test, 0,
		key_instantiate_and_link(key, lifecycle_test_failure_payload,
					 sizeof(lifecycle_test_failure_payload),
					 keyring, NULL));
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, key->state);
	KUNIT_EXPECT_EQ(test, 1, lifecycle_test_ring_count(keyring));
	old_payload = key->payload.data[0];

	stage = KEY_LIFECYCLE_TEST_UPDATE_CALLBACK;
	lifecycle_test_arm_failure(stage);
	result = key_update(make_key_ref(key, false),
			    lifecycle_test_failure_payload,
			    sizeof(lifecycle_test_failure_payload));
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, KEY_IS_POSITIVE, key->state);
	KUNIT_EXPECT_PTR_EQ(test, old_payload, key->payload.data[0]);
	lifecycle_test_expect_failure(test, stage);

	allocated = kmalloc(32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, allocated);
	prep.payload.data[0] = allocated;
	prep.quotalen = 32;
	stage = KEY_LIFECYCLE_TEST_GENERIC_COMMIT;
	lifecycle_test_arm_failure(stage);
	result = generic_key_instantiate(key, &prep);
	KUNIT_EXPECT_EQ(test, -ENOMEM, result);
	KUNIT_EXPECT_EQ(test, 16, key->datalen);
	KUNIT_EXPECT_PTR_EQ(test, old_payload, key->payload.data[0]);
	KUNIT_EXPECT_PTR_EQ(test, allocated, prep.payload.data[0]);
	lifecycle_test_expect_failure(test, stage);
	kfree(prep.payload.data[0]);
}

static void lifecycle_test_failure_and_rollback(struct kunit *test)
{
	struct key *key, *keyring;

	lifecycle_test_reset_events();
	key = lifecycle_test_alloc("lifecycle-failure-key", KUIDT_INIT(12352),
				   KEY_ALLOC_NOT_IN_QUOTA);
	keyring = lifecycle_test_alloc_keyring("lifecycle-failure-ring");
	KUNIT_ASSERT_FALSE(test, IS_ERR(key));
	KUNIT_ASSERT_FALSE(test, IS_ERR(keyring));

	/* Each helper stays below the KASAN stack-frame boundary. */
	lifecycle_test_entry_construct_failures(test, key, keyring);
	lifecycle_test_entry_reference_failures(test, key);
	lifecycle_test_entry_state_failures(test, key);
	lifecycle_test_entry_create_failures(test, keyring);
	lifecycle_test_entry_generic_failure(test, key);
	lifecycle_test_gc_entry_failure(test);

	lifecycle_test_construct_rollbacks(test, key, keyring);
	lifecycle_test_reject_lookup_rollbacks(test, key, keyring);
	lifecycle_test_create_update_rollbacks(test, key, keyring);

	lifecycle_test_put_keyring(keyring);
	key_put(key);
	lifecycle_test_drain();
}

#endif /* CONFIG_RUST_KEY_LIFECYCLE_STATE */

static struct kunit_case lifecycle_test_cases[] = {
	KUNIT_CASE(lifecycle_test_quota_payload),
	KUNIT_CASE(lifecycle_test_lookup_release),
	KUNIT_CASE(lifecycle_test_construct_negative),
	KUNIT_CASE(lifecycle_test_create_update),
	KUNIT_CASE(lifecycle_test_timeout_revoke),
	KUNIT_CASE(lifecycle_test_final_gc),
	KUNIT_CASE(lifecycle_test_concurrent),
#ifdef CONFIG_RUST_KEY_LIFECYCLE_STATE
	KUNIT_CASE(lifecycle_test_failure_and_rollback),
#endif
	{}
};

static struct kunit_suite lifecycle_test_suite = {
	.name = "key_lifecycle_state",
	.suite_init = lifecycle_test_suite_init,
	.suite_exit = lifecycle_test_suite_exit,
	.test_cases = lifecycle_test_cases,
};

kunit_test_suite(lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for key lifecycle state");
MODULE_LICENSE("GPL");
