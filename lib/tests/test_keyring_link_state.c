// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/capability.h>
#include <linux/cred.h>
#include <linux/completion.h>
#include <linux/key.h>
#include <linux/keyring-link-state-rust.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define KEYRING_TEST_WORKERS 4
#define KEYRING_TEST_ROUNDS 32
#define KEYRING_TEST_TIMEOUT (5 * HZ)

struct keyring_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int index;
};

static const key_perm_t keyring_test_perm = KEY_POS_ALL | KEY_USR_ALL |
					    KEY_GRP_ALL | KEY_OTH_ALL;

static struct key *keyring_test_alloc(const char *description,
				      unsigned long flags)
{
	return keyring_alloc(description, current_fsuid(), current_fsgid(),
			     current_cred(), keyring_test_perm,
			     KEY_ALLOC_NOT_IN_QUOTA | flags, NULL, NULL);
}

static void keyring_test_put(struct key *keyring)
{
	keyring_clear(keyring);
	key_put(keyring);
}

static unsigned long keyring_test_count(key_serial_t serial)
{
	struct key *keyring = key_lookup(serial);
	unsigned long count;

	if (IS_ERR(keyring))
		return 0;
	down_read(&keyring->sem);
	count = keyring->keys.nr_leaves_on_tree;
	up_read(&keyring->sem);
	key_put(keyring);
	return count;
}

static void keyring_test_link_unlink_clear(struct kunit *test)
{
	struct key *ring;
	struct key *target;

	ring = keyring_test_alloc("rust-keyring-test-link", 0);
	target = keyring_test_alloc("rust-keyring-test-target", 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ring));
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, ring->serial));
	KUNIT_EXPECT_EQ(test, 1, keyring_test_count(ring->serial));
	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, ring->serial));
	KUNIT_EXPECT_EQ(test, 1, keyring_test_count(ring->serial));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_unlink(target->serial, ring->serial));
	KUNIT_EXPECT_EQ(test, 0, keyring_test_count(ring->serial));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			keyctl_keyring_unlink(target->serial, ring->serial));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, ring->serial));
	KUNIT_EXPECT_EQ(test, 0, keyctl_keyring_clear(ring->serial));
	KUNIT_EXPECT_EQ(test, 0, keyring_test_count(ring->serial));
	KUNIT_EXPECT_EQ(test, 0, keyctl_keyring_clear(ring->serial));

	keyring_test_put(target);
	keyring_test_put(ring);
}

static void keyring_test_move(struct kunit *test)
{
	struct key *from;
	struct key *to;
	struct key *target;

	from = keyring_test_alloc("rust-keyring-test-move-from", 0);
	to = keyring_test_alloc("rust-keyring-test-move-to", 0);
	target = keyring_test_alloc("rust-keyring-test-move-target", 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(from));
	KUNIT_ASSERT_FALSE(test, IS_ERR(to));
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, from->serial));
	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_move(target->serial, from->serial,
					    to->serial, 0));
	KUNIT_EXPECT_EQ(test, 0, keyring_test_count(from->serial));
	KUNIT_EXPECT_EQ(test, 1, keyring_test_count(to->serial));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			keyctl_keyring_move(target->serial, from->serial,
					    to->serial, 0));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, from->serial));
	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_move(target->serial, from->serial,
					    from->serial, 0));
	KUNIT_EXPECT_EQ(test, 1, keyring_test_count(from->serial));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(target->serial, to->serial));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			keyctl_keyring_move(target->serial, from->serial,
					    to->serial, KEYCTL_MOVE_EXCL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			keyctl_keyring_move(target->serial, from->serial,
					    to->serial, KEYCTL_MOVE_EXCL << 1));

	keyring_test_put(target);
	keyring_test_put(to);
	keyring_test_put(from);
}

static void keyring_test_keep(struct kunit *test)
{
	struct key *ring;
	struct key *keep_ring;
	struct key *keep_target;

	ring = keyring_test_alloc("rust-keyring-test-keep-holder", 0);
	keep_ring = keyring_test_alloc("rust-keyring-test-keep-ring",
				       KEY_ALLOC_SET_KEEP);
	keep_target = keyring_test_alloc("rust-keyring-test-keep-target",
					 KEY_ALLOC_SET_KEEP);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ring));
	KUNIT_ASSERT_FALSE(test, IS_ERR(keep_ring));
	KUNIT_ASSERT_FALSE(test, IS_ERR(keep_target));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(ring->serial, keep_ring->serial));
	KUNIT_EXPECT_EQ(test, -EPERM, keyctl_keyring_clear(keep_ring->serial));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(keep_target->serial,
					    keep_ring->serial));
	KUNIT_EXPECT_EQ(test, -EPERM,
			keyctl_keyring_unlink(keep_target->serial,
					      keep_ring->serial));

	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_link(keep_target->serial, ring->serial));
	KUNIT_EXPECT_EQ(test, 0,
			keyctl_keyring_unlink(keep_target->serial,
					      ring->serial));

	keyring_test_put(keep_target);
	keyring_test_put(keep_ring);
	keyring_test_put(ring);
}

static int keyring_test_worker(void *data)
{
	struct keyring_test_worker *worker = data;
	int round;

	for (round = 0; round < KEYRING_TEST_ROUNDS; round++) {
		char from_desc[64];
		char to_desc[64];
		char target_desc[64];
		struct key *from;
		struct key *to;
		struct key *target;

		scnprintf(from_desc, sizeof(from_desc), "kr-w%u-r%d-from",
			  worker->index, round);
		scnprintf(to_desc, sizeof(to_desc), "kr-w%u-r%d-to",
			  worker->index, round);
		scnprintf(target_desc, sizeof(target_desc), "kr-w%u-r%d-target",
			  worker->index, round);
		from = keyring_test_alloc(from_desc, 0);
		to = keyring_test_alloc(to_desc, 0);
		target = keyring_test_alloc(target_desc, 0);
		if (IS_ERR(from) || IS_ERR(to) || IS_ERR(target)) {
			atomic_inc(&worker->errors);
			break;
		}

		if (keyctl_keyring_link(target->serial, from->serial) ||
		    keyctl_keyring_move(target->serial, from->serial,
					to->serial, 0) ||
		    keyctl_keyring_clear(to->serial) ||
		    keyring_test_count(from->serial) ||
		    keyring_test_count(to->serial))
			atomic_inc(&worker->errors);

		keyring_test_put(target);
		keyring_test_put(to);
		keyring_test_put(from);
	}

	complete(&worker->done);
	return 0;
}

static void keyring_test_concurrent(struct kunit *test)
{
	struct keyring_test_worker workers[KEYRING_TEST_WORKERS];
	struct task_struct *tasks[KEYRING_TEST_WORKERS];
	bool timed_out = false;
	int index;

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < KEYRING_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		tasks[index] = kthread_run(keyring_test_worker, &workers[index],
					   "keyring-link-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < KEYRING_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 KEYRING_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < KEYRING_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_KEYRING_LINK_STATE
static void keyring_test_failure_stages(struct kunit *test)
{
	unsigned int count;
	unsigned int stage;
	int result;

	for (stage = 0; stage < RUST_KEYRING_TEST_STAGE_COUNT; stage++) {
		rust_keyring_test_reset();
		rust_keyring_test_fail_next(stage);
		result = rust_keyring_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM, result, "stage %u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1U, rust_keyring_test_failure_count(),
				    "stage %u", stage);
		count = rust_keyring_test_count(stage);
		KUNIT_EXPECT_GT_MSG(test, count, 0, "stage %u", stage);
	}
}
#endif

static struct kunit_case keyring_test_cases[] = {
	KUNIT_CASE(keyring_test_link_unlink_clear),
	KUNIT_CASE(keyring_test_move),
	KUNIT_CASE(keyring_test_keep),
	KUNIT_CASE(keyring_test_concurrent),
#ifdef CONFIG_RUST_KEYRING_LINK_STATE
	KUNIT_CASE(keyring_test_failure_stages),
#endif
	{}
};

static struct kunit_suite keyring_test_suite = {
	.name = "keyring_link_state",
	.test_cases = keyring_test_cases,
};

kunit_test_suite(keyring_test_suite);
