// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/audit-rule-state-rust.h>
#include <linux/audit.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/err.h>
#include <linux/fs.h>
#include <linux/fs_struct.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/slab.h>

#define AUDIT_RULE_STATE_TEST_WORKERS 4
#define AUDIT_RULE_STATE_TEST_ROUNDS 16
#define AUDIT_RULE_STATE_TEST_TIMEOUT (20 * HZ)
#define AUDIT_RULE_STATE_TEST_LEAF "audit-rule-state-test"
#define AUDIT_RULE_STATE_TEST_PATH "/" AUDIT_RULE_STATE_TEST_LEAF

static DEFINE_MUTEX(audit_rule_state_test_mutex);

static struct audit_rule_data *
audit_rule_state_test_alloc(u32 listnr, u32 action, u32 field_count,
			    size_t buflen, bool prepend)
{
	struct audit_rule_data *data;

	data = kzalloc(struct_size(data, buf, buflen), GFP_KERNEL);
	if (!data)
		return NULL;

	data->flags = listnr;
	if (prepend)
		data->flags |= AUDIT_FILTER_PREPEND;
	data->action = action;
	data->field_count = field_count;
	data->buflen = buflen;
	return data;
}

static size_t audit_rule_state_test_size(const struct audit_rule_data *data)
{
	return struct_size(data, buf, data->buflen);
}

static struct audit_rule_data *audit_rule_state_test_key_rule(u32 listnr,
							      u32 action,
							      const char *key,
							      bool prepend)
{
	struct audit_rule_data *data;
	size_t keylen;

	keylen = strlen(key);
	data = audit_rule_state_test_alloc(listnr, action, 1, keylen, prepend);
	if (!data)
		return NULL;

	data->fields[0] = AUDIT_FILTERKEY;
	data->values[0] = keylen;
	data->fieldflags[0] = AUDIT_EQUAL;
	memcpy(data->buf, key, keylen);
	return data;
}

static struct audit_rule_data *
audit_rule_state_test_path_rule(u32 listnr, u32 operation, u32 path_type,
				const char *path, const char *key)
{
	struct audit_rule_data *data;
	size_t keylen;
	size_t pathlen;

	pathlen = strlen(path);
	keylen = strlen(key);
	data = audit_rule_state_test_alloc(listnr, AUDIT_NEVER, 2,
					   pathlen + keylen, false);
	if (!data)
		return NULL;

	data->fields[0] = path_type;
	data->values[0] = pathlen;
	data->fieldflags[0] = operation;
	data->fields[1] = AUDIT_FILTERKEY;
	data->values[1] = keylen;
	data->fieldflags[1] = AUDIT_EQUAL;
	memcpy(data->buf, path, pathlen);
	memcpy(data->buf + pathlen, key, keylen);
	return data;
}

static struct audit_rule_data *
audit_rule_state_test_lsm_rule(const char *context, const char *key)
{
	struct audit_rule_data *data;
	size_t contextlen;
	size_t keylen;

	contextlen = strlen(context);
	keylen = strlen(key);
	data = audit_rule_state_test_alloc(AUDIT_FILTER_USER, AUDIT_NEVER, 2,
					   contextlen + keylen, false);
	if (!data)
		return NULL;

	data->fields[0] = AUDIT_SUBJ_USER;
	data->values[0] = contextlen;
	data->fieldflags[0] = AUDIT_EQUAL;
	data->fields[1] = AUDIT_FILTERKEY;
	data->values[1] = keylen;
	data->fieldflags[1] = AUDIT_EQUAL;
	memcpy(data->buf, context, contextlen);
	memcpy(data->buf + contextlen, key, keylen);
	return data;
}

#ifdef CONFIG_RUST_AUDIT_RULE_STATE
static struct audit_rule_data *
audit_rule_state_test_lsm_path_rule(u32 path_type, const char *context,
				    const char *path, const char *key)
{
	struct audit_rule_data *data;
	size_t contextlen;
	size_t keylen;
	size_t pathlen;

	contextlen = strlen(context);
	pathlen = strlen(path);
	keylen = strlen(key);
	data = audit_rule_state_test_alloc(AUDIT_FILTER_EXIT, AUDIT_NEVER, 3,
					   contextlen + pathlen + keylen,
					   false);
	if (!data)
		return NULL;

	data->fields[0] = AUDIT_SUBJ_USER;
	data->values[0] = contextlen;
	data->fieldflags[0] = AUDIT_EQUAL;
	data->fields[1] = path_type;
	data->values[1] = pathlen;
	data->fieldflags[1] = AUDIT_EQUAL;
	data->fields[2] = AUDIT_FILTERKEY;
	data->values[2] = keylen;
	data->fieldflags[2] = AUDIT_EQUAL;
	memcpy(data->buf, context, contextlen);
	memcpy(data->buf + contextlen, path, pathlen);
	memcpy(data->buf + contextlen + pathlen, key, keylen);
	return data;
}
#endif

static struct audit_rule_data *
audit_rule_state_test_signal_rule(const char *key, bool prepend)
{
	struct audit_rule_data *data;
	unsigned int bit;

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_EXIT, AUDIT_NEVER,
					      key, prepend);
	if (!data)
		return NULL;

	bit = AUDIT_BITMASK_SIZE * 32 - AUDIT_CLASS_SIGNAL - 1;
	data->mask[AUDIT_WORD(bit)] |= AUDIT_BIT(bit);
	return data;
}

static struct audit_rule_data *
audit_rule_state_test_raw_rule(u32 listnr, u32 field_type, u32 value, u32 op)
{
	struct audit_rule_data *data;

	data = audit_rule_state_test_alloc(listnr, AUDIT_NEVER, 1, 0, false);
	if (!data)
		return NULL;

	data->fields[0] = field_type;
	data->values[0] = value;
	data->fieldflags[0] = op;
	return data;
}

static int audit_rule_state_test_change(struct audit_rule_data *data, int type)
{
	return audit_rule_change(type, 1, data,
				 audit_rule_state_test_size(data));
}

static int audit_rule_state_test_add_key(u32 listnr, const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_key_rule(listnr, AUDIT_NEVER, key, false);
	if (!data)
		return -ENOMEM;
	ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
	kfree(data);
	return ret;
}

static int audit_rule_state_test_del_key(u32 listnr, const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_key_rule(listnr, AUDIT_NEVER, key, false);
	if (!data)
		return -ENOMEM;
	ret = audit_rule_state_test_change(data, AUDIT_DEL_RULE);
	kfree(data);
	return ret;
}

static int audit_rule_state_test_add_path(u32 listnr, u32 path_type,
					  const char *path, const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_path_rule(listnr, AUDIT_EQUAL, path_type,
					       path, key);
	if (!data)
		return -ENOMEM;
	ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
	kfree(data);
	return ret;
}

static int audit_rule_state_test_del_path(u32 listnr, u32 path_type,
					  const char *path, const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_path_rule(listnr, AUDIT_EQUAL, path_type,
					       path, key);
	if (!data)
		return -ENOMEM;
	ret = audit_rule_state_test_change(data, AUDIT_DEL_RULE);
	kfree(data);
	return ret;
}

static int audit_rule_state_test_add_lsm(const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_lsm_rule("root", key);
	if (!data)
		return -ENOMEM;
	audit_rule_state_test_force_lsm_error(0);
	ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
	kfree(data);
	return ret;
}

static int audit_rule_state_test_del_lsm(const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_lsm_rule("root", key);
	if (!data)
		return -ENOMEM;
	audit_rule_state_test_force_lsm_error(0);
	ret = audit_rule_state_test_change(data, AUDIT_DEL_RULE);
	kfree(data);
	return ret;
}

#ifdef CONFIG_RUST_AUDIT_RULE_STATE
static int audit_rule_state_test_add_lsm_path(u32 path_type, const char *path,
					      const char *key)
{
	struct audit_rule_data *data;
	int ret;

	data = audit_rule_state_test_lsm_path_rule(path_type, "root", path,
						   key);
	if (!data)
		return -ENOMEM;
	audit_rule_state_test_force_lsm_error(0);
	ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
	kfree(data);
	return ret;
}
#endif

static void audit_rule_state_test_expect_key(struct kunit *test,
					     const struct audit_krule *rule,
					     const char *expected)
{
	const char *key;

	KUNIT_EXPECT_NOT_NULL(test, rule);
	key = audit_rule_state_test_rule_key(rule);
	KUNIT_EXPECT_NOT_NULL(test, key);
	if (key)
		KUNIT_EXPECT_STREQ(test, key, expected);
}

#ifdef CONFIG_RUST_AUDIT_RULE_STATE
static void audit_rule_state_test_recover(struct kunit *test, const char *key)
{
	struct audit_krule *rule;

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_key(AUDIT_FILTER_USER, key));
	rule = audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_FILTERKEY);
	audit_rule_state_test_expect_key(test, rule, key);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_key(AUDIT_FILTER_USER, key));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_USER,
						       AUDIT_FILTERKEY));
}
#endif

static void audit_rule_state_test_validation(struct kunit *test)
{
	struct audit_rule_data *data;
	const char *key = "audit-validation-key";
	u32 bad_list;

	data = audit_rule_state_test_key_rule(0xff, AUDIT_NEVER, key, false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_USER, AUDIT_POSSIBLE,
					      key, false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_USER, AUDIT_NEVER,
					      key, false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	data->field_count = AUDIT_MAX_FIELDS + 1;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_USER, AUDIT_NEVER,
					      key, false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	data->fieldflags[0] = 0x01000000;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_raw_rule(AUDIT_FILTER_USER, 0xffff,
					      AUDIT_EQUAL, AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_raw_rule(AUDIT_FILTER_USER, AUDIT_UID,
					      U32_MAX, AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_raw_rule(AUDIT_FILTER_USER, AUDIT_GID,
					      U32_MAX, AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_raw_rule(
		AUDIT_FILTER_USER, AUDIT_LOGINUID_SET, 2, AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_raw_rule(AUDIT_FILTER_FS, AUDIT_UID, 0,
					      AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_path_rule(AUDIT_FILTER_USER, AUDIT_EQUAL,
					       AUDIT_WATCH, "/audit-watch",
					       key);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_path_rule(AUDIT_FILTER_USER, AUDIT_EQUAL,
					       AUDIT_DIR, "/audit-dir", key);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_path_rule(AUDIT_FILTER_EXIT, AUDIT_EQUAL,
					       AUDIT_WATCH, "/audit-watch/",
					       key);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_FS, AUDIT_NEVER, key,
					      false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	data->fields[0] = AUDIT_UID;
	data->values[0] = 0;
	data->fieldflags[0] = AUDIT_EQUAL;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);

	bad_list = AUDIT_FILTER_URING_EXIT;
	data = audit_rule_state_test_raw_rule(bad_list, AUDIT_PERM, 0,
					      AUDIT_EQUAL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);
}

static void audit_rule_state_test_add_dedup_priority(struct kunit *test)
{
	struct audit_rule_data *data;
	struct audit_krule *duplicate;
	struct audit_krule *first;
	struct audit_krule *second;
	struct audit_krule *third;
	struct audit_krule *previous;
	u64 first_priority;
	u64 second_priority;
	u64 third_priority;
	int base_rules;
	int base_signals;

	base_rules = audit_rule_state_test_entry_count();
	base_signals = audit_rule_state_test_signal_count();
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_key(AUDIT_FILTER_EXIT,
						      "audit-dedup"));
	duplicate =
		audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_FILTERKEY);
	audit_rule_state_test_expect_key(test, duplicate, "audit-dedup");
	KUNIT_EXPECT_EQ(test, -EEXIST,
			audit_rule_state_test_add_key(AUDIT_FILTER_EXIT,
						      "audit-dedup"));
	KUNIT_EXPECT_EQ(test, base_rules + 1,
			audit_rule_state_test_entry_count());
	KUNIT_EXPECT_EQ(test, base_signals,
			audit_rule_state_test_signal_count());
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_key(AUDIT_FILTER_EXIT,
						      "audit-dedup"));
	audit_rule_state_test_drain_rcu();

	data = audit_rule_state_test_signal_rule("audit-signal", false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	KUNIT_EXPECT_EQ(test, base_rules + 1,
			audit_rule_state_test_entry_count());
	KUNIT_EXPECT_EQ(test, base_signals + 1,
			audit_rule_state_test_signal_count());
	kfree(data);
	data = audit_rule_state_test_signal_rule("audit-signal", false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_change(data, AUDIT_DEL_RULE));
	kfree(data);
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_EQ(test, base_rules, audit_rule_state_test_entry_count());
	KUNIT_EXPECT_EQ(test, base_signals,
			audit_rule_state_test_signal_count());

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_EXIT, AUDIT_NEVER,
					      "audit-priority-1", true);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);
	first = audit_rule_state_test_find_key(AUDIT_FILTER_EXIT,
					       "audit-priority-1");
	audit_rule_state_test_expect_key(test, first, "audit-priority-1");

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_EXIT, AUDIT_NEVER,
					      "audit-priority-2", true);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);
	second = audit_rule_state_test_find_key(AUDIT_FILTER_EXIT,
						"audit-priority-2");
	audit_rule_state_test_expect_key(test, second, "audit-priority-2");
	previous = audit_rule_state_test_previous(first);
	KUNIT_EXPECT_PTR_EQ(test, second, previous);

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_EXIT, AUDIT_NEVER,
					      "audit-priority-3", false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_change(data, AUDIT_ADD_RULE));
	kfree(data);
	third = audit_rule_state_test_find_key(AUDIT_FILTER_EXIT,
					       "audit-priority-3");
	audit_rule_state_test_expect_key(test, third, "audit-priority-3");

	first_priority = audit_rule_state_test_rule_prio(first);
	second_priority = audit_rule_state_test_rule_prio(second);
	third_priority = audit_rule_state_test_rule_prio(third);
	KUNIT_EXPECT_TRUE(test, first_priority < second_priority);
	KUNIT_EXPECT_GT(test, first_priority, third_priority);
	KUNIT_EXPECT_PTR_EQ(test, second,
			    audit_rule_state_test_top(AUDIT_FILTER_EXIT));
	KUNIT_EXPECT_EQ(test, base_rules + 3,
			audit_rule_state_test_entry_count());

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_key(AUDIT_FILTER_EXIT,
						      "audit-priority-2"));
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_key(AUDIT_FILTER_EXIT,
						      "audit-priority-1"));
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_key(AUDIT_FILTER_EXIT,
						      "audit-priority-3"));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_EQ(test, base_rules, audit_rule_state_test_entry_count());
	KUNIT_EXPECT_EQ(test, base_signals,
			audit_rule_state_test_signal_count());
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_EXIT));
}

static void audit_rule_state_test_delete_ownership(struct kunit *test)
{
	struct audit_krule *rule;
	struct fs_struct *old_fs;
	int base_rules;

	old_fs = __override_init_fs();
	base_rules = audit_rule_state_test_entry_count();
	KUNIT_EXPECT_EQ(
		test, 0,
		audit_rule_state_test_add_path(AUDIT_FILTER_EXIT, AUDIT_WATCH,
					       AUDIT_RULE_STATE_TEST_PATH,
					       "audit-watch-rule"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_WATCH);
	audit_rule_state_test_expect_key(test, rule, "audit-watch-rule");
	KUNIT_EXPECT_EQ(
		test, 0,
		audit_rule_state_test_del_path(AUDIT_FILTER_EXIT, AUDIT_WATCH,
					       AUDIT_RULE_STATE_TEST_PATH,
					       "audit-watch-rule"));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_EXIT,
						       AUDIT_WATCH));

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_path(
				AUDIT_FILTER_EXIT, AUDIT_DIR,
				AUDIT_RULE_STATE_TEST_PATH, "audit-tree-rule"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_DIR);
	audit_rule_state_test_expect_key(test, rule, "audit-tree-rule");
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_path(
				AUDIT_FILTER_EXIT, AUDIT_DIR,
				AUDIT_RULE_STATE_TEST_PATH, "audit-tree-rule"));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_EXIT,
						       AUDIT_DIR));

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_path(
				AUDIT_FILTER_EXIT, AUDIT_EXE,
				AUDIT_RULE_STATE_TEST_PATH, "audit-exe-rule"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_EXE);
	audit_rule_state_test_expect_key(test, rule, "audit-exe-rule");
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_path(
				AUDIT_FILTER_EXIT, AUDIT_EXE,
				AUDIT_RULE_STATE_TEST_PATH, "audit-exe-rule"));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_EXIT,
						       AUDIT_EXE));
	KUNIT_EXPECT_EQ(test, base_rules, audit_rule_state_test_entry_count());
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_EXIT));
	__revert_init_fs(old_fs);
}

static void audit_rule_state_test_duplication(struct kunit *test)
{
	struct audit_krule *rule;
	struct fs_struct *old_fs;

	old_fs = __override_init_fs();
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_lsm("audit-dupe-lsm"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_SUBJ_USER);
	audit_rule_state_test_expect_key(test, rule, "audit-dupe-lsm");
	KUNIT_EXPECT_EQ(test, 0, audit_rule_state_test_direct_dupe_cycle(rule));
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_lsm("audit-dupe-lsm"));
	audit_rule_state_test_drain_rcu();

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_path(
				AUDIT_FILTER_EXIT, AUDIT_EXE,
				AUDIT_RULE_STATE_TEST_PATH, "audit-dupe-exe"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_EXE);
	audit_rule_state_test_expect_key(test, rule, "audit-dupe-exe");
	KUNIT_EXPECT_EQ(test, 0, audit_rule_state_test_direct_dupe_cycle(rule));
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_path(
				AUDIT_FILTER_EXIT, AUDIT_EXE,
				AUDIT_RULE_STATE_TEST_PATH, "audit-dupe-exe"));
	audit_rule_state_test_drain_rcu();
	__revert_init_fs(old_fs);
}

static void audit_rule_state_test_lsm_update(struct kunit *test)
{
	struct audit_krule *old_rule;
	struct audit_krule *new_rule;

	audit_rule_state_test_reset_state();
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_lsm("audit-lsm-update"));
	old_rule =
		audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_SUBJ_USER);
	audit_rule_state_test_expect_key(test, old_rule, "audit-lsm-update");
	audit_rule_state_test_force_lsm_known(true);
	KUNIT_EXPECT_EQ(test, 0, audit_update_lsm_rules());
	audit_rule_state_test_drain_rcu();
	new_rule =
		audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_SUBJ_USER);
	KUNIT_EXPECT_TRUE(test, old_rule != new_rule);
	audit_rule_state_test_expect_key(test, new_rule, "audit-lsm-update");

	audit_rule_state_test_force_lsm_error(-ENOMEM);
	KUNIT_EXPECT_EQ(test, -ENOMEM, audit_update_lsm_rules());
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_USER,
						       AUDIT_SUBJ_USER));
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_USER));
	audit_rule_state_test_reset_state();
}

struct audit_rule_state_test_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	atomic_t errors;
	unsigned int index;
	unsigned int rounds;
};

static int audit_rule_state_test_worker(void *arg)
{
	struct audit_rule_state_test_worker *worker = arg;
	unsigned int round;

	complete(&worker->ready);
	wait_for_completion(&worker->go);
	for (round = 0; round < worker->rounds; round++) {
		char key[32];
		int ret;

		scnprintf(key, sizeof(key), "audit-worker-%u-%u", worker->index,
			  round);
		ret = audit_rule_state_test_add_key(AUDIT_FILTER_USER, key);
		if (ret) {
			atomic_set(&worker->errors, ret);
			break;
		}
		ret = audit_rule_state_test_del_key(AUDIT_FILTER_USER, key);
		if (ret) {
			atomic_set(&worker->errors, ret);
			break;
		}
	}
	complete(&worker->done);
	return 0;
}

static void audit_rule_state_test_concurrency(struct kunit *test)
{
	struct audit_rule_state_test_worker
		workers[AUDIT_RULE_STATE_TEST_WORKERS];
	struct task_struct *tasks[AUDIT_RULE_STATE_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < AUDIT_RULE_STATE_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	for (index = 0; index < AUDIT_RULE_STATE_TEST_WORKERS; index++) {
		init_completion(&workers[index].ready);
		init_completion(&workers[index].go);
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].index = index;
		workers[index].rounds = AUDIT_RULE_STATE_TEST_ROUNDS;
		tasks[index] = kthread_run(audit_rule_state_test_worker,
					   &workers[index],
					   "audit-rule-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < AUDIT_RULE_STATE_TEST_WORKERS; index++)
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&workers[index].ready,
						AUDIT_RULE_STATE_TEST_TIMEOUT));
	for (index = 0; index < AUDIT_RULE_STATE_TEST_WORKERS; index++)
		complete(&workers[index].go);
	for (index = 0; index < AUDIT_RULE_STATE_TEST_WORKERS; index++)
		if (!wait_for_completion_timeout(&workers[index].done,
						 AUDIT_RULE_STATE_TEST_TIMEOUT))
			timed_out = true;
	for (index = 0; index < AUDIT_RULE_STATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_USER));
}

#ifdef CONFIG_RUST_AUDIT_RULE_STATE
static void audit_rule_state_test_direct_entries(struct kunit *test)
{
	struct audit_rule_data *data;
	struct audit_krule *rule;
	struct audit_krule *updated;
	unsigned int stage;

	data = audit_rule_state_test_key_rule(AUDIT_FILTER_USER, AUDIT_NEVER,
					      "audit-short-payload", false);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			audit_rule_change(AUDIT_ADD_RULE, 1, data,
					  sizeof(*data) - 1));
	kfree(data);

	rust_audit_rule_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_key(AUDIT_FILTER_USER,
						      "audit-direct-entry"));
	rule = audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_FILTERKEY);
	audit_rule_state_test_expect_key(test, rule, "audit-direct-entry");
	KUNIT_EXPECT_EQ(test, 0, audit_rule_state_test_direct_dupe_cycle(rule));
	KUNIT_EXPECT_EQ(test, 0, audit_rule_state_test_direct_delete(rule));
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    audit_rule_state_test_find(AUDIT_FILTER_USER,
						       AUDIT_FILTERKEY));

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_lsm("audit-direct-update"));
	audit_rule_state_test_force_lsm_known(true);
	KUNIT_EXPECT_EQ(test, 0, audit_update_lsm_rules());
	audit_rule_state_test_drain_rcu();
	updated =
		audit_rule_state_test_find(AUDIT_FILTER_USER, AUDIT_SUBJ_USER);
	audit_rule_state_test_expect_key(test, updated, "audit-direct-update");
	audit_rule_state_test_reset_state();
	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_del_lsm("audit-direct-update"));
	audit_rule_state_test_drain_rcu();

	for (stage = 0; stage < 5; stage++)
		KUNIT_EXPECT_GE(test, rust_audit_rule_state_test_count(stage),
				1);
	KUNIT_EXPECT_GE(test,
			rust_audit_rule_state_test_count(
				AUDIT_RULE_STATE_TEST_STAGE_COUNT - 2),
			1);
	KUNIT_EXPECT_GE(test,
			rust_audit_rule_state_test_count(
				AUDIT_RULE_STATE_TEST_STAGE_COUNT - 1),
			1);
	KUNIT_EXPECT_EQ(test, 0, rust_audit_rule_state_test_failure_count());
}

static noinline int audit_rule_state_test_failure_0_2(struct kunit *test,
						      unsigned int stage)
{
	struct audit_krule *rule;
	int ret = -EINVAL;

	switch (stage) {
	case 0:
		ret = audit_rule_state_test_add_key(AUDIT_FILTER_USER,
						    "audit-fail-0");
		break;
	case 1:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_key(AUDIT_FILTER_USER,
							      "audit-fail-1"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_FILTERKEY);
		audit_rule_state_test_expect_key(test, rule, "audit-fail-1");
		ret = audit_rule_state_test_direct_delete(rule);
		KUNIT_EXPECT_PTR_EQ(
			test, rule,
			audit_rule_state_test_find(AUDIT_FILTER_USER,
						   AUDIT_FILTERKEY));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_delete(rule));
		break;
	case 2:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_key(AUDIT_FILTER_USER,
							      "audit-fail-2"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_FILTERKEY);
		ret = audit_rule_state_test_direct_dupe_cycle(rule);
		KUNIT_EXPECT_PTR_EQ(
			test, rule,
			audit_rule_state_test_find(AUDIT_FILTER_USER,
						   AUDIT_FILTERKEY));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_dupe_cycle(rule));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_key(AUDIT_FILTER_USER,
							      "audit-fail-2"));
		break;
	}
	return ret;
}

static noinline int audit_rule_state_test_failure_3_5(struct kunit *test,
						      unsigned int stage)
{
	struct audit_krule *rule;
	int ret = -EINVAL;

	switch (stage) {
	case 3:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_key(AUDIT_FILTER_USER,
							      "audit-fail-3"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_FILTERKEY);
		ret = audit_rule_state_test_direct_free_twice(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_key(AUDIT_FILTER_USER,
							      "audit-fail-3"));
		break;
	case 4:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_lsm("audit-fail-4"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		audit_rule_state_test_force_lsm_known(true);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_SUBJ_USER);
		ret = audit_update_lsm_rules();
		KUNIT_EXPECT_PTR_EQ(
			test, rule,
			audit_rule_state_test_find(AUDIT_FILTER_USER,
						   AUDIT_SUBJ_USER));
		KUNIT_EXPECT_EQ(test, 0, audit_update_lsm_rules());
		audit_rule_state_test_reset_state();
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_lsm("audit-fail-4"));
		break;
	case 5:
		ret = audit_rule_state_test_add_key(AUDIT_FILTER_USER,
						    "audit-fail-5");
		break;
	}
	return ret;
}

static noinline int audit_rule_state_test_failure_6_10(struct kunit *test,
						       unsigned int stage)
{
	struct audit_rule_data *data;
	int ret = -EINVAL;

	switch (stage) {
	case 6:
		ret = audit_rule_state_test_add_key(AUDIT_FILTER_USER,
						    "audit-fail-6");
		break;
	case 7:
		data = audit_rule_state_test_lsm_rule("root", "audit-fail-7");
		KUNIT_EXPECT_NOT_NULL(test, data);
		if (!data)
			break;
		ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
		kfree(data);
		break;
	case 8:
		data = audit_rule_state_test_path_rule(
			AUDIT_FILTER_EXIT, AUDIT_EQUAL, AUDIT_WATCH,
			AUDIT_RULE_STATE_TEST_PATH, "audit-fail-8");
		KUNIT_EXPECT_NOT_NULL(test, data);
		if (!data)
			break;
		ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
		kfree(data);
		break;
	case 9:
		ret = audit_rule_state_test_add_path(AUDIT_FILTER_EXIT,
						     AUDIT_DIR,
						     AUDIT_RULE_STATE_TEST_PATH,
						     "audit-fail-9");
		break;
	case 10:
		ret = audit_rule_state_test_add_path(AUDIT_FILTER_EXIT,
						     AUDIT_EXE,
						     AUDIT_RULE_STATE_TEST_PATH,
						     "audit-fail-10");
		break;
	}
	return ret;
}

static noinline int audit_rule_state_test_failure_11_15(struct kunit *test,
							unsigned int stage)
{
	struct audit_rule_data *data;
	int ret = -EINVAL;

	switch (stage) {
	case 11:
		ret = audit_rule_state_test_add_key(AUDIT_FILTER_USER,
						    "audit-fail-11");
		break;
	case 12:
		ret = audit_rule_state_test_add_path(AUDIT_FILTER_EXIT,
						     AUDIT_DIR,
						     AUDIT_RULE_STATE_TEST_PATH,
						     "audit-fail-12");
		break;
	case 13:
		data = audit_rule_state_test_path_rule(
			AUDIT_FILTER_EXIT, AUDIT_EQUAL, AUDIT_WATCH,
			AUDIT_RULE_STATE_TEST_PATH, "audit-fail-13");
		KUNIT_EXPECT_NOT_NULL(test, data);
		if (!data)
			break;
		ret = audit_rule_state_test_change(data, AUDIT_ADD_RULE);
		kfree(data);
		break;
	case 14:
		ret = audit_rule_state_test_add_path(AUDIT_FILTER_EXIT,
						     AUDIT_DIR,
						     AUDIT_RULE_STATE_TEST_PATH,
						     "audit-fail-14");
		break;
	case 15:
		ret = audit_rule_state_test_del_key(AUDIT_FILTER_USER,
						    "audit-fail-15");
		break;
	}
	return ret;
}

static noinline int audit_rule_state_test_failure_16_18(struct kunit *test,
							unsigned int stage)
{
	struct audit_krule *rule;
	int ret = -EINVAL;

	switch (stage) {
	case 16:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_key(AUDIT_FILTER_USER,
							      "audit-fail-16"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_FILTERKEY);
		ret = audit_rule_state_test_direct_dupe_cycle(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_dupe_cycle(rule));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_key(AUDIT_FILTER_USER,
							      "audit-fail-16"));
		break;
	case 17:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_lsm("audit-fail-17"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_SUBJ_USER);
		ret = audit_rule_state_test_direct_dupe_cycle(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_dupe_cycle(rule));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_lsm("audit-fail-17"));
		break;
	case 18:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_lsm("audit-fail-18"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_SUBJ_USER);
		ret = audit_rule_state_test_direct_dupe_cycle(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_dupe_cycle(rule));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_lsm("audit-fail-18"));
		break;
	}
	return ret;
}

static noinline int audit_rule_state_test_failure_19_21(struct kunit *test,
							unsigned int stage)
{
	struct audit_krule *rule;
	int ret = -EINVAL;

	switch (stage) {
	case 19:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_path(
					AUDIT_FILTER_EXIT, AUDIT_EXE,
					AUDIT_RULE_STATE_TEST_PATH,
					"audit-fail-19"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_EXIT, AUDIT_EXE);
		ret = audit_rule_state_test_direct_dupe_cycle(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_direct_dupe_cycle(rule));
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_path(
					AUDIT_FILTER_EXIT, AUDIT_EXE,
					AUDIT_RULE_STATE_TEST_PATH,
					"audit-fail-19"));
		break;
	case 20:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_lsm("audit-fail-20"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		audit_rule_state_test_force_lsm_known(true);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_SUBJ_USER);
		ret = audit_update_lsm_rules();
		KUNIT_EXPECT_PTR_EQ(
			test, rule,
			audit_rule_state_test_find(AUDIT_FILTER_USER,
						   AUDIT_SUBJ_USER));
		KUNIT_EXPECT_EQ(test, 0, audit_update_lsm_rules());
		audit_rule_state_test_reset_state();
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_lsm("audit-fail-20"));
		break;
	case 21:
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_add_key(AUDIT_FILTER_USER,
							      "audit-fail-21"));
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		rule = audit_rule_state_test_find(AUDIT_FILTER_USER,
						  AUDIT_FILTERKEY);
		ret = audit_rule_state_test_direct_free_twice(rule);
		KUNIT_EXPECT_EQ(test, 0,
				audit_rule_state_test_del_key(AUDIT_FILTER_USER,
							      "audit-fail-21"));
		break;
	}
	return ret;
}

static void audit_rule_state_test_failure_rollback(struct kunit *test)
{
	struct audit_krule *remaining;
	struct fs_struct *old_fs;
	unsigned int stage;
	int ret;

	old_fs = __override_init_fs();
	for (stage = 0; stage < AUDIT_RULE_STATE_TEST_STAGE_COUNT; stage++) {
		rust_audit_rule_state_test_reset();
		rust_audit_rule_state_test_fail_next(stage);
		if (stage < 3)
			ret = audit_rule_state_test_failure_0_2(test, stage);
		else if (stage < 6)
			ret = audit_rule_state_test_failure_3_5(test, stage);
		else if (stage < 11)
			ret = audit_rule_state_test_failure_6_10(test, stage);
		else if (stage < 16)
			ret = audit_rule_state_test_failure_11_15(test, stage);
		else if (stage < 19)
			ret = audit_rule_state_test_failure_16_18(test, stage);
		else
			ret = audit_rule_state_test_failure_19_21(test, stage);

		if (stage == 3 || stage == 21)
			KUNIT_EXPECT_EQ(test, 0, ret);
		else
			KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(test, 1,
				rust_audit_rule_state_test_failure_count());
		KUNIT_EXPECT_GE(test, rust_audit_rule_state_test_count(stage),
				1);
		switch (stage) {
		case 12:
		case 14:
			remaining = audit_rule_state_test_find(
				AUDIT_FILTER_EXIT, AUDIT_FILTERKEY);
			KUNIT_EXPECT_PTR_EQ(test, NULL, remaining);
			KUNIT_EXPECT_EQ(test, 0,
					audit_rule_state_test_add_path(
						AUDIT_FILTER_EXIT, AUDIT_DIR,
						AUDIT_RULE_STATE_TEST_PATH,
						"audit-fail-recover"));
			KUNIT_EXPECT_EQ(test, 0,
					audit_rule_state_test_del_path(
						AUDIT_FILTER_EXIT, AUDIT_DIR,
						AUDIT_RULE_STATE_TEST_PATH,
						"audit-fail-recover"));
			break;
		case 0:
		case 5:
		case 6:
		case 7:
		case 8:
		case 9:
		case 10:
		case 11:
		case 13:
		case 15:
			audit_rule_state_test_recover(test,
						      "audit-fail-recover");
			break;
		}
		audit_rule_state_test_drain_rcu();
	}

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_lsm_path(
				AUDIT_DIR, AUDIT_RULE_STATE_TEST_PATH,
				"audit-fail-tree-update"));
	audit_rule_state_test_force_lsm_known(true);
	audit_rule_state_test_force_lsm_error(-ENOMEM);
	KUNIT_EXPECT_EQ(test, -ENOMEM, audit_update_lsm_rules());
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(
		test, NULL,
		audit_rule_state_test_find_key(AUDIT_FILTER_EXIT,
					       "audit-fail-tree-update"));
	audit_rule_state_test_reset_state();

	KUNIT_EXPECT_EQ(test, 0,
			audit_rule_state_test_add_lsm_path(
				AUDIT_WATCH, AUDIT_RULE_STATE_TEST_PATH,
				"audit-fail-watch-update"));
	audit_rule_state_test_force_lsm_known(true);
	audit_rule_state_test_force_lsm_error(-ENOMEM);
	KUNIT_EXPECT_EQ(test, -ENOMEM, audit_update_lsm_rules());
	audit_rule_state_test_drain_rcu();
	KUNIT_EXPECT_PTR_EQ(
		test, NULL,
		audit_rule_state_test_find_key(AUDIT_FILTER_EXIT,
					       "audit-fail-watch-update"));
	audit_rule_state_test_reset_state();
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_USER));
	KUNIT_EXPECT_TRUE(test,
			  audit_rule_state_test_lists_empty(AUDIT_FILTER_EXIT));
	__revert_init_fs(old_fs);
}
#endif /* CONFIG_RUST_AUDIT_RULE_STATE */

static struct kunit_case audit_rule_state_test_cases[] = {
	KUNIT_CASE(audit_rule_state_test_validation),
	KUNIT_CASE(audit_rule_state_test_add_dedup_priority),
	KUNIT_CASE(audit_rule_state_test_delete_ownership),
	KUNIT_CASE(audit_rule_state_test_duplication),
	KUNIT_CASE(audit_rule_state_test_lsm_update),
	KUNIT_CASE(audit_rule_state_test_concurrency),
#ifdef CONFIG_RUST_AUDIT_RULE_STATE
	KUNIT_CASE(audit_rule_state_test_direct_entries),
	KUNIT_CASE(audit_rule_state_test_failure_rollback),
#endif
	{}
};

static int audit_rule_state_test_prepare_path(void)
{
	struct path root;
	struct dentry *child;
	struct dentry *created;
	struct qstr name = QSTR_INIT(AUDIT_RULE_STATE_TEST_LEAF,
				     sizeof(AUDIT_RULE_STATE_TEST_LEAF) - 1);
	int error;

	error = kern_path("/", LOOKUP_DIRECTORY, &root);
	if (error)
		return error;

	child = start_creating(&nop_mnt_idmap, root.dentry, &name);
	if (IS_ERR(child)) {
		path_put(&root);
		return PTR_ERR(child);
	}

	created = vfs_mkdir(&nop_mnt_idmap, root.dentry->d_inode, child, 0755,
			    NULL);
	if (IS_ERR(created)) {
		error = PTR_ERR(created);
		if (error == -EEXIST)
			error = 0;
	} else {
		end_creating(created);
		error = 0;
	}
	if (!error) {
		struct path probe;

		error = kern_path(AUDIT_RULE_STATE_TEST_PATH, 0, &probe);
		if (!error)
			path_put(&probe);
	}
	path_put(&root);
	return error;
}

static void audit_rule_state_test_remove_path(void)
{
	struct path root;
	struct dentry *child;
	struct qstr name = QSTR_INIT(AUDIT_RULE_STATE_TEST_LEAF,
				     sizeof(AUDIT_RULE_STATE_TEST_LEAF) - 1);

	if (kern_path("/", LOOKUP_DIRECTORY, &root))
		return;
	child = start_removing(&nop_mnt_idmap, root.dentry, &name);
	if (!IS_ERR(child)) {
		vfs_rmdir(&nop_mnt_idmap, root.dentry->d_inode, child, NULL);
		end_removing(child);
	}
	path_put(&root);
}

static int audit_rule_state_test_suite_init(struct kunit_suite *suite)
{
	int error;

	mutex_lock(&audit_rule_state_test_mutex);
	audit_rule_state_test_reset_state();
	audit_rule_state_test_drain_rcu();
	error = audit_rule_state_test_prepare_path();
	if (error) {
		mutex_unlock(&audit_rule_state_test_mutex);
		return error;
	}
	return 0;
}

static void audit_rule_state_test_suite_exit(struct kunit_suite *suite)
{
	audit_rule_state_test_reset_state();
	audit_rule_state_test_drain_rcu();
	audit_rule_state_test_remove_path();
	mutex_unlock(&audit_rule_state_test_mutex);
}

static struct kunit_suite audit_rule_state_test_suite = {
	.name = "audit_rule_state",
	.suite_init = audit_rule_state_test_suite_init,
	.suite_exit = audit_rule_state_test_suite_exit,
	.test_cases = audit_rule_state_test_cases,
};

kunit_test_suite(audit_rule_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native audit rule state");
MODULE_LICENSE("GPL");
