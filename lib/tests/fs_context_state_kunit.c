// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/dcache.h>
#include <linux/err.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/fs_parser.h>
#include <linux/fs-context-state-rust.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/nsproxy.h>
#include <linux/refcount.h>
#include <linux/rwsem.h>
#include <linux/sched.h>
#include <linux/slab.h>

#define FS_CONTEXT_TEST_WORKERS 4
#define FS_CONTEXT_TEST_ROUNDS 24
#define FS_CONTEXT_TEST_TIMEOUT (5 * HZ)

static atomic_t fs_context_test_init_calls;
static atomic_t fs_context_test_free_calls;
static atomic_t fs_context_test_dup_calls;
static atomic_t fs_context_test_parse_calls;
static atomic_t fs_context_test_monolithic_calls;
static atomic_t fs_context_test_init_result;
static atomic_t fs_context_test_dup_result;
static atomic_t fs_context_test_parse_result;
static atomic_t fs_context_test_monolithic_result;

static int fs_context_test_init(struct fs_context *fc);
static void fs_context_test_free(struct fs_context *fc);

static int fs_context_test_parse_param(struct fs_context *fc,
				       struct fs_parameter *param)
{
	atomic_inc(&fs_context_test_parse_calls);

	if (!strcmp(param->key, "accept"))
		return atomic_read(&fs_context_test_parse_result);

	return -ENOPARAM;
}

static int fs_context_test_parse_monolithic(struct fs_context *fc, void *data)
{
	atomic_inc(&fs_context_test_monolithic_calls);
	return atomic_read(&fs_context_test_monolithic_result);
}

static const struct fs_context_operations fs_context_test_no_monolithic_ops = {
	.free = fs_context_test_free,
	.dup = NULL,
	.parse_param = fs_context_test_parse_param,
};

static const struct fs_context_operations fs_context_test_no_dup_ops = {
	.free = fs_context_test_free,
	.parse_param = fs_context_test_parse_param,
	.parse_monolithic = fs_context_test_parse_monolithic,
};

static void fs_context_test_free(struct fs_context *fc)
{
	atomic_inc(&fs_context_test_free_calls);
}

static int fs_context_test_dup(struct fs_context *fc, struct fs_context *src_fc)
{
	atomic_inc(&fs_context_test_dup_calls);
	if (!atomic_read(&fs_context_test_dup_result))
		fc->fs_private = (void *)0x4321;
	return atomic_read(&fs_context_test_dup_result);
}

static const struct fs_context_operations fs_context_test_dup_ops = {
	.free = fs_context_test_free,
	.dup = fs_context_test_dup,
	.parse_param = fs_context_test_parse_param,
	.parse_monolithic = fs_context_test_parse_monolithic,
};

static int fs_context_test_init(struct fs_context *fc)
{
	atomic_inc(&fs_context_test_init_calls);
	fc->ops = &fs_context_test_dup_ops;
	return atomic_read(&fs_context_test_init_result);
}

static struct file_system_type fs_context_test_fs_type = {
	.name = "fs_context_state_test",
	.init_fs_context = fs_context_test_init,
	.kill_sb = kill_anon_super,
	.owner = NULL,
};

static const struct qstr fs_context_test_source_qstr = QSTR("qstr-source");

static void fs_context_test_reset_callbacks(void)
{
	atomic_set(&fs_context_test_init_calls, 0);
	atomic_set(&fs_context_test_free_calls, 0);
	atomic_set(&fs_context_test_dup_calls, 0);
	atomic_set(&fs_context_test_parse_calls, 0);
	atomic_set(&fs_context_test_monolithic_calls, 0);
	atomic_set(&fs_context_test_init_result, 0);
	atomic_set(&fs_context_test_dup_result, 0);
	atomic_set(&fs_context_test_parse_result, 0);
	atomic_set(&fs_context_test_monolithic_result, 0);
}

static struct fs_context *fs_context_test_create(struct kunit *test,
						 unsigned int sb_flags)
{
	struct fs_context *fc;

	fc = fs_context_for_mount(&fs_context_test_fs_type, sb_flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_ASSERT_NOT_NULL(test, fc);
	KUNIT_ASSERT_PTR_EQ(test, &fs_context_test_fs_type, fc->fs_type);
	KUNIT_ASSERT_NOT_NULL(test, fc->ops);
	return fc;
}

static struct super_block *fs_context_test_real_sb(struct kunit *test)
{
	struct fs_context *fc;
	struct super_block *sb;

	fc = fs_context_test_create(test, 0);
	sb = sget_fc(fc, NULL, set_anon_super_fc);
	KUNIT_ASSERT_FALSE(test, IS_ERR(sb));
	put_fs_context(fc);
	return sb;
}

static void fs_context_test_init_dentry(struct dentry *dentry,
					struct super_block *sb)
{
	memset(dentry, 0, sizeof(*dentry));
	dentry->d_sb = sb;
	lockref_init(&dentry->d_lockref);
}

static char *fs_context_test_colon_sep(char **options)
{
	return strsep(options, ":");
}

static void fs_context_test_parse_source_flags(struct kunit *test)
{
	struct fs_context *fc;
	struct fs_parameter param = {};
	char *string;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);

	param.key = "other";
	param.type = fs_value_is_flag;
	KUNIT_EXPECT_EQ(test, -ENOPARAM, vfs_parse_fs_param_source(fc, &param));

	param.key = "source";
	param.type = fs_value_is_flag;
	KUNIT_EXPECT_EQ(test, -EINVAL, vfs_parse_fs_param_source(fc, &param));
	KUNIT_EXPECT_NULL(test, fc->source);

	string = kstrdup("first", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, string);
	param.key = "source";
	param.type = fs_value_is_string;
	param.string = string;
	param.size = strlen(string);
	KUNIT_EXPECT_EQ(test, 0, vfs_parse_fs_param_source(fc, &param));
	KUNIT_EXPECT_PTR_EQ(test, string, fc->source);
	KUNIT_EXPECT_NULL(test, param.string);

	string = kstrdup("second", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, string);
	param.string = string;
	KUNIT_EXPECT_EQ(test, -EINVAL, vfs_parse_fs_param_source(fc, &param));
	KUNIT_EXPECT_PTR_EQ(test, string, param.string);
	KUNIT_EXPECT_STREQ(test, "first", fc->source);
	kfree(param.string);
	memset(&param, 0, sizeof(param));

	param.key = "ro";
	param.type = fs_value_is_flag;
	KUNIT_EXPECT_EQ(test, 0, vfs_parse_fs_param(fc, &param));
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags);
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags_mask);

	param.key = "rw";
	KUNIT_EXPECT_EQ(test, 0, vfs_parse_fs_param(fc, &param));
	KUNIT_EXPECT_EQ(test, 0U, fc->sb_flags & SB_RDONLY);
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags_mask);

	param.key = "sync";
	KUNIT_EXPECT_EQ(test, 0, vfs_parse_fs_param(fc, &param));
	KUNIT_EXPECT_EQ(test, SB_SYNCHRONOUS, fc->sb_flags);

	param.key = "accept";
	ret = vfs_parse_fs_param(fc, &param);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_parse_calls));

	param.key = "unknown";
	ret = vfs_parse_fs_param(fc, &param);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	put_fs_context(fc);

	fc = fs_context_test_create(test, 0);
	KUNIT_EXPECT_EQ(test, 0,
			vfs_parse_fs_qstr(fc, "source",
					  &fs_context_test_source_qstr));
	KUNIT_EXPECT_STREQ(test, "qstr-source", fc->source);
	KUNIT_EXPECT_EQ(test, 0, vfs_parse_fs_qstr(fc, "ro", NULL));
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags);
	put_fs_context(fc);
}

static void fs_context_test_monolithic_parse(struct kunit *test)
{
	struct fs_context *fc;
	char *data;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);

	data = kstrdup("ro,sync,accept", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0, generic_parse_monolithic(fc, data));
	KUNIT_EXPECT_EQ(test, SB_RDONLY | SB_SYNCHRONOUS, fc->sb_flags);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_parse_calls));
	kfree(data);

	data = kstrdup("=ignored:async:source=colon", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0,
			vfs_parse_monolithic_sep(fc, data,
						 fs_context_test_colon_sep));
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags);
	KUNIT_EXPECT_STREQ(test, "colon", fc->source);
	kfree(data);

	atomic_set(&fs_context_test_monolithic_result, -EIO);
	data = kstrdup("ro", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, -EIO, parse_monolithic_mount_data(fc, data));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&fs_context_test_monolithic_calls));
	kfree(data);

	atomic_set(&fs_context_test_monolithic_result, 0);
	fc->ops = &fs_context_test_no_monolithic_ops;
	data = kstrdup("rw,sync", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_EXPECT_EQ(test, 0, parse_monolithic_mount_data(fc, data));
	KUNIT_EXPECT_EQ(test, SB_SYNCHRONOUS, fc->sb_flags);
	kfree(data);

	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_reconfigure_submount(struct kunit *test)
{
	struct super_block *sb;
	struct dentry dentry;
	unsigned int original_flags;
	struct fs_context *fc;
	int active;

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_reset_callbacks();
	fs_context_test_init_dentry(&dentry, sb);
	original_flags = sb->s_flags;
	sb->s_flags = original_flags | SB_NOUSER;
	active = atomic_read(&sb->s_active);
	fc = fs_context_for_reconfigure(&dentry, SB_RDONLY, SB_RDONLY);
	KUNIT_EXPECT_TRUE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(fc));
	KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fs_context_test_init_calls));

	sb->s_flags = original_flags;
	fc = fs_context_for_reconfigure(&dentry, SB_RDONLY, SB_SYNCHRONOUS);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_RECONFIGURE,
			(unsigned int)fc->purpose);
	KUNIT_EXPECT_PTR_EQ(test, &dentry, fc->root);
	KUNIT_EXPECT_EQ(test, active + 1, atomic_read(&sb->s_active));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_init_calls));
	put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));

	fc = fs_context_for_submount(&fs_context_test_fs_type, &dentry);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_SUBMOUNT,
			(unsigned int)fc->purpose);
	KUNIT_EXPECT_NULL(test, fc->root);
	KUNIT_EXPECT_PTR_EQ(test, sb->s_user_ns, fc->user_ns);
	put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));
	deactivate_locked_super(sb);
}

static void fs_context_test_constructors(struct kunit *test)
{
	struct fs_context *fc;

	fs_context_test_reset_callbacks();
	fc = fs_context_for_mount(&fs_context_test_fs_type, SB_RDONLY);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_MOUNT, (unsigned int)fc->purpose);
	KUNIT_EXPECT_EQ(test, SB_RDONLY, fc->sb_flags);
	KUNIT_EXPECT_EQ(test, 0U, fc->sb_flags_mask);
	KUNIT_EXPECT_NOT_NULL(test, fc->cred);
	KUNIT_EXPECT_NOT_NULL(test, fc->net_ns);
	KUNIT_EXPECT_NOT_NULL(test, fc->user_ns);
	KUNIT_EXPECT_STREQ(test, fs_context_test_fs_type.name, fc->log.prefix);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&fc->uapi_mutex));
	KUNIT_EXPECT_TRUE(test, fc->need_free);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_init_calls));
	put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_free_calls));

	fs_context_test_reset_callbacks();
	atomic_set(&fs_context_test_init_result, -EIO);
	fc = fs_context_for_mount(&fs_context_test_fs_type, 0);
	KUNIT_EXPECT_TRUE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(fc));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_init_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fs_context_test_free_calls));

	atomic_set(&fs_context_test_init_result, 0);
	fs_context_test_reconfigure_submount(test);
}

static void fs_context_test_duplicate(struct kunit *test)
{
	struct fs_context *source;
	struct fs_context *copy;
	struct fc_log *log;

	fs_context_test_reset_callbacks();
	source = fs_context_test_create(test, 0);
	source->fs_private = (void *)0x1234;
	source->s_fs_info = (void *)0x5678;
	source->source = kstrdup("source", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, source->source);

	log = kzalloc_obj(*log);
	KUNIT_ASSERT_NOT_NULL(test, log);
	refcount_set(&log->usage, 1);
	source->log.log = log;
	logfc(log, source->log.prefix, 'e', "message %u", 7);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&log->usage));

	copy = vfs_dup_fs_context(source);
	KUNIT_ASSERT_FALSE(test, IS_ERR(copy));
	KUNIT_EXPECT_PTR_NE(test, source, copy);
	KUNIT_EXPECT_PTR_EQ(test, (void *)0x4321, copy->fs_private);
	KUNIT_EXPECT_NULL(test, copy->s_fs_info);
	KUNIT_EXPECT_NULL(test, copy->source);
	KUNIT_EXPECT_NULL(test, copy->security);
	KUNIT_EXPECT_PTR_EQ(test, source->fs_type, copy->fs_type);
	KUNIT_EXPECT_PTR_EQ(test, source->user_ns, copy->user_ns);
	KUNIT_EXPECT_PTR_EQ(test, source->net_ns, copy->net_ns);
	KUNIT_EXPECT_PTR_EQ(test, source->cred, copy->cred);
	KUNIT_EXPECT_PTR_EQ(test, log, copy->log.log);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&log->usage));
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&copy->uapi_mutex));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_dup_calls));

	put_fs_context(copy);
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&log->usage));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_free_calls));
	put_fs_context(source);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fs_context_test_free_calls));

	fs_context_test_reset_callbacks();
	source = fs_context_test_create(test, 0);
	source->ops = &fs_context_test_no_dup_ops;
	copy = vfs_dup_fs_context(source);
	KUNIT_EXPECT_TRUE(test, IS_ERR(copy));
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP, PTR_ERR(copy));
	put_fs_context(source);

	fs_context_test_reset_callbacks();
	source = fs_context_test_create(test, 0);
	atomic_set(&fs_context_test_dup_result, -EIO);
	copy = vfs_dup_fs_context(source);
	KUNIT_EXPECT_TRUE(test, IS_ERR(copy));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(copy));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_dup_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_free_calls));
	put_fs_context(source);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&fs_context_test_free_calls));
}

static void fs_context_test_clean_finish(struct kunit *test)
{
	struct fs_context *fc;
	void *private = &fs_context_test_init_result;
	void *fs_info = &fs_context_test_free_calls;
	int init_calls;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fc->fs_private = private;
	fc->s_fs_info = fs_info;
	fc->source = kstrdup("source", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fc->source);
	fc->sb_flags = SB_RDONLY;
	fc->exclusive = true;

	vfs_clean_context(fc);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_free_calls));
	KUNIT_EXPECT_FALSE(test, fc->need_free);
	KUNIT_EXPECT_NULL(test, fc->fs_private);
	KUNIT_EXPECT_NULL(test, fc->s_fs_info);
	KUNIT_EXPECT_NULL(test, fc->source);
	KUNIT_EXPECT_EQ(test, 0U, fc->sb_flags);
	KUNIT_EXPECT_FALSE(test, fc->exclusive);
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_RECONFIGURE,
			(unsigned int)fc->purpose);
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_AWAITING_RECONF,
			(unsigned int)fc->phase);

	init_calls = atomic_read(&fs_context_test_init_calls);
	KUNIT_EXPECT_EQ(test, 0, finish_clean_context(fc));
	KUNIT_EXPECT_EQ(test, init_calls + 1,
			atomic_read(&fs_context_test_init_calls));
	KUNIT_EXPECT_TRUE(test, fc->need_free);
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_RECONF_PARAMS,
			(unsigned int)fc->phase);
	KUNIT_EXPECT_EQ(test, 0, finish_clean_context(fc));
	KUNIT_EXPECT_EQ(test, init_calls + 1,
			atomic_read(&fs_context_test_init_calls));

	vfs_clean_context(fc);
	atomic_set(&fs_context_test_init_result, -EIO);
	KUNIT_EXPECT_EQ(test, -EIO, finish_clean_context(fc));
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_FAILED, (unsigned int)fc->phase);
	KUNIT_EXPECT_FALSE(test, fc->need_free);
	atomic_set(&fs_context_test_init_result, 0);
	put_fs_context(fc);
}

static void fs_context_test_drop_put_log(struct kunit *test)
{
	struct fs_context *fc;
	struct super_block *sb;
	struct dentry dentry;
	struct fc_log *log;
	unsigned int index;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	log = kzalloc_obj(*log);
	KUNIT_ASSERT_NOT_NULL(test, log);
	refcount_set(&log->usage, 1);
	fc->log.log = log;
	for (index = 0; index < 10; index++)
		logfc(log, fc->log.prefix, 'w', "message %u", index);
	KUNIT_EXPECT_EQ(test, 10, log->head);
	KUNIT_EXPECT_EQ(test, 2, log->tail);
	KUNIT_EXPECT_EQ(test, 0xff, log->need_free);
	for (index = 0; index < ARRAY_SIZE(log->buffer); index++)
		KUNIT_EXPECT_NOT_NULL(test, log->buffer[index]);
	put_fs_context(fc);

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_reset_callbacks();
	fs_context_test_init_dentry(&dentry, sb);
	fc = fs_context_for_reconfigure(&dentry, 0, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&sb->s_active));
	fc_drop_locked(fc);
	KUNIT_EXPECT_NULL(test, fc->root);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&sb->s_active));
	put_fs_context(fc);
	deactivate_super(sb);

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_reset_callbacks();
	fs_context_test_init_dentry(&dentry, sb);
	fc = fs_context_for_reconfigure(&dentry, 0, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&sb->s_active));
	put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&sb->s_active));
	deactivate_locked_super(sb);
}

static void fs_context_test_callback_errors(struct kunit *test)
{
	struct fs_context *fc;
	struct fs_context *copy;
	struct fs_parameter param = {};

	fs_context_test_reset_callbacks();
	atomic_set(&fs_context_test_init_result, -EIO);
	fc = fs_context_for_mount(&fs_context_test_fs_type, 0);
	KUNIT_EXPECT_TRUE(test, IS_ERR(fc));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(fc));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_init_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fs_context_test_free_calls));

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	atomic_set(&fs_context_test_parse_result, -EIO);
	param.key = "accept";
	param.type = fs_value_is_flag;
	KUNIT_EXPECT_EQ(test, -EIO, vfs_parse_fs_param(fc, &param));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_parse_calls));
	atomic_set(&fs_context_test_parse_result, 0);

	atomic_set(&fs_context_test_monolithic_result, -EIO);
	KUNIT_EXPECT_EQ(test, -EIO, parse_monolithic_mount_data(fc, NULL));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&fs_context_test_monolithic_calls));
	atomic_set(&fs_context_test_monolithic_result, 0);

	atomic_set(&fs_context_test_dup_result, -EIO);
	copy = vfs_dup_fs_context(fc);
	KUNIT_EXPECT_TRUE(test, IS_ERR(copy));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(copy));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&fs_context_test_dup_calls));
	atomic_set(&fs_context_test_dup_result, 0);
	put_fs_context(fc);
}

struct fs_context_test_worker {
	struct completion done;
	atomic_t errors;
};

struct fs_context_test_workers {
	struct fs_context_test_worker workers[FS_CONTEXT_TEST_WORKERS];
	struct task_struct *tasks[FS_CONTEXT_TEST_WORKERS];
};

struct fs_context_test_worker_args {
	struct fs_context_test_worker *worker;
};

static int fs_context_test_worker_round(void)
{
	struct fs_context *fc;
	struct fs_context *copy;
	struct fs_parameter param = {};
	char *source;
	int ret;

	fc = fs_context_for_mount(&fs_context_test_fs_type, 0);
	if (IS_ERR(fc))
		return PTR_ERR(fc);

	source = kstrdup("worker", GFP_KERNEL);
	if (!source) {
		put_fs_context(fc);
		return -ENOMEM;
	}
	param.key = "source";
	param.type = fs_value_is_string;
	param.string = source;
	param.size = strlen(source);
	ret = vfs_parse_fs_param_source(fc, &param);
	if (ret) {
		kfree(source);
		put_fs_context(fc);
		return ret;
	}

	copy = vfs_dup_fs_context(fc);
	if (IS_ERR(copy)) {
		put_fs_context(fc);
		return PTR_ERR(copy);
	}

	vfs_clean_context(fc);
	ret = finish_clean_context(fc);
	if (ret) {
		put_fs_context(copy);
		put_fs_context(fc);
		return ret;
	}
	put_fs_context(copy);
	put_fs_context(fc);
	return 0;
}

static int fs_context_test_worker(void *data)
{
	struct fs_context_test_worker_args *args = data;
	struct fs_context_test_worker *worker = args->worker;
	unsigned int round;

	for (round = 0; round < FS_CONTEXT_TEST_ROUNDS; round++) {
		if (fs_context_test_worker_round()) {
			atomic_inc(&worker->errors);
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static void fs_context_test_concurrent(struct kunit *test)
{
	struct fs_context_test_workers context = {};
	struct fs_context_test_worker_args args[FS_CONTEXT_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	fs_context_test_reset_callbacks();
	for (index = 0; index < FS_CONTEXT_TEST_WORKERS; index++) {
		init_completion(&context.workers[index].done);
		atomic_set(&context.workers[index].errors, 0);
		args[index].worker = &context.workers[index];
		context.tasks[index] =
			kthread_run(fs_context_test_worker, &args[index],
				    "fs-context-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(context.tasks[index]));
		get_task_struct(context.tasks[index]);
	}

	for (index = 0; index < FS_CONTEXT_TEST_WORKERS; index++)
		if (!wait_for_completion_timeout(&context.workers[index].done,
						 FS_CONTEXT_TEST_TIMEOUT))
			timed_out = true;

	for (index = 0; index < FS_CONTEXT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop_put(context.tasks[index]));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&context.workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test,
			FS_CONTEXT_TEST_WORKERS * FS_CONTEXT_TEST_ROUNDS * 2,
			atomic_read(&fs_context_test_init_calls));
	KUNIT_EXPECT_EQ(test, FS_CONTEXT_TEST_WORKERS * FS_CONTEXT_TEST_ROUNDS,
			atomic_read(&fs_context_test_dup_calls));
	KUNIT_EXPECT_EQ(test,
			FS_CONTEXT_TEST_WORKERS * FS_CONTEXT_TEST_ROUNDS * 3,
			atomic_read(&fs_context_test_free_calls));
}

#ifdef CONFIG_RUST_FS_CONTEXT_STATE

static void fs_context_test_expect_count(struct kunit *test, u32 entry,
					 u32 entry_count, u32 progress_count,
					 u32 rollback_count, u32 complete_count)
{
	static const u32 stages[] = {
		RUST_FS_CONTEXT_TEST_STAGE_ENTRY,
		RUST_FS_CONTEXT_TEST_STAGE_PROGRESS,
		RUST_FS_CONTEXT_TEST_STAGE_ROLLBACK,
		RUST_FS_CONTEXT_TEST_STAGE_COMPLETE,
	};
	const u32 expected[] = {
		entry_count,
		progress_count,
		rollback_count,
		complete_count,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++)
		KUNIT_EXPECT_EQ(test, expected[index],
				rust_fs_context_test_count(entry,
							   stages[index]));
}

static void fs_context_test_expect_trace_after(struct kunit *test, u32 code,
					       u32 *cursor)
{
	u32 count = rust_fs_context_test_trace_count();
	u32 index;

	for (index = *cursor; index < count; index++) {
		if (rust_fs_context_test_trace_at(index) == code) {
			*cursor = index + 1;
			return;
		}
	}

	KUNIT_FAIL(test, "missing trace %u after index %u", code, *cursor);
}

static void fs_context_test_arm(u32 entry, bool inject, u32 stage)
{
	rust_fs_context_test_reset();
	if (inject)
		rust_fs_context_test_fail_next(entry, stage);
	rust_fs_context_test_capture(true);
}

static noinline_for_stack void
fs_context_test_native_source_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	struct fs_parameter param = {};
	char *string;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	string = kstrdup("native-source", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, string);
	param.key = "source";
	param.type = fs_value_is_string;
	param.string = string;
	param.size = strlen(string);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_SOURCE, inject, stage);
	ret = vfs_parse_fs_param_source(fc, &param);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test, inject, !fc->source);
	if (inject) {
		KUNIT_EXPECT_PTR_EQ(test, string, param.string);
		kfree(param.string);
	} else {
		KUNIT_EXPECT_PTR_EQ(test, string, fc->source);
		KUNIT_EXPECT_NULL(test, param.string);
	}
	rust_fs_context_test_capture(false);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_param_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	struct fs_parameter param = {};
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	param.key = "ro";
	param.type = fs_value_is_flag;
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_PARAM, inject, stage);
	ret = vfs_parse_fs_param(fc, &param);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test, inject ? 0U : SB_RDONLY,
			fc->sb_flags & SB_RDONLY);
	rust_fs_context_test_capture(false);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_qstr_call(struct kunit *test, bool inject, u32 stage)
{
	const struct qstr value = QSTR("native-qstr");
	struct fs_context *fc;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_QSTR, inject, stage);
	ret = vfs_parse_fs_qstr(fc, "source", &value);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	if (inject)
		KUNIT_EXPECT_NULL(test, fc->source);
	else
		KUNIT_EXPECT_STREQ(test, "native-qstr", fc->source);
	rust_fs_context_test_capture(false);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_monolithic_call(struct kunit *test, bool inject,
				       u32 stage)
{
	struct fs_context *fc;
	char *data;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	data = kstrdup("ro", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_MONOLITHIC_SEP, inject,
			    stage);
	ret = vfs_parse_monolithic_sep(fc, data, fs_context_test_colon_sep);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test, inject ? 0U : SB_RDONLY,
			fc->sb_flags & SB_RDONLY);
	rust_fs_context_test_capture(false);
	kfree(data);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_generic_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	char *data;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	data = kstrdup("ro", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, data);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_GENERIC_MONOLITHIC,
			    inject, stage);
	ret = generic_parse_monolithic(fc, data);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test, inject ? 0U : SB_RDONLY,
			fc->sb_flags & SB_RDONLY);
	rust_fs_context_test_capture(false);
	kfree(data);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_mount_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;

	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_FOR_MOUNT, inject,
			    stage);
	fc = fs_context_for_mount(&fs_context_test_fs_type, 0);
	KUNIT_EXPECT_EQ(test, inject, IS_ERR(fc));
	if (inject) {
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(fc));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&fs_context_test_init_calls));
	} else {
		KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_MOUNT,
				(unsigned int)fc->purpose);
		KUNIT_EXPECT_TRUE(test, fc->need_free);
		KUNIT_EXPECT_EQ(test, 1,
				atomic_read(&fs_context_test_init_calls));
	}
	rust_fs_context_test_capture(false);
	if (!IS_ERR(fc))
		put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_reconfigure_call(struct kunit *test, bool inject,
					u32 stage)
{
	struct fs_context *fc;
	struct super_block *sb;
	struct dentry dentry = {};
	int active;

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_init_dentry(&dentry, sb);
	fs_context_test_reset_callbacks();
	active = atomic_read(&sb->s_active);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_FOR_RECONFIGURE, inject,
			    stage);
	fc = fs_context_for_reconfigure(&dentry, 0, 0);
	KUNIT_EXPECT_EQ(test, inject, IS_ERR(fc));
	if (inject)
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(fc));
	else
		KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_RECONFIGURE,
				(unsigned int)fc->purpose);
	KUNIT_EXPECT_EQ(test, inject ? active : active + 1,
			atomic_read(&sb->s_active));
	rust_fs_context_test_capture(false);
	if (!IS_ERR(fc))
		put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));
	deactivate_locked_super(sb);
}

static noinline_for_stack void
fs_context_test_native_submount_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	struct super_block *sb;
	struct dentry dentry = {};
	int active;

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_init_dentry(&dentry, sb);
	fs_context_test_reset_callbacks();
	active = atomic_read(&sb->s_active);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_FOR_SUBMOUNT, inject,
			    stage);
	fc = fs_context_for_submount(&fs_context_test_fs_type, &dentry);
	KUNIT_EXPECT_EQ(test, inject, IS_ERR(fc));
	if (inject)
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(fc));
	else
		KUNIT_EXPECT_EQ(test, FS_CONTEXT_FOR_SUBMOUNT,
				(unsigned int)fc->purpose);
	KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));
	rust_fs_context_test_capture(false);
	if (!IS_ERR(fc))
		put_fs_context(fc);
	deactivate_locked_super(sb);
}

static noinline_for_stack void
fs_context_test_native_drop_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	struct super_block *sb;
	struct dentry dentry = {};
	int active;

	fs_context_test_reset_callbacks();
	sb = fs_context_test_real_sb(test);
	fs_context_test_init_dentry(&dentry, sb);
	fc = fs_context_for_reconfigure(&dentry, 0, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	active = atomic_read(&sb->s_active);
	KUNIT_EXPECT_EQ(test, 2, active);
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_DROP_LOCKED, inject,
			    stage);
	fc_drop_locked(fc);
	if (inject) {
		KUNIT_EXPECT_PTR_EQ(test, &dentry, fc->root);
		KUNIT_EXPECT_EQ(test, active, atomic_read(&sb->s_active));
	} else {
		KUNIT_EXPECT_NULL(test, fc->root);
		KUNIT_EXPECT_EQ(test, 1, atomic_read(&sb->s_active));
	}
	rust_fs_context_test_capture(false);
	if (inject)
		fc_drop_locked(fc);
	put_fs_context(fc);
	deactivate_super(sb);
}

static noinline_for_stack void
fs_context_test_native_dup_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	struct fs_context *copy;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fc->fs_private = (void *)0x1234;
	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_DUP, inject, stage);
	copy = vfs_dup_fs_context(fc);
	KUNIT_EXPECT_EQ(test, inject, IS_ERR(copy));
	if (inject) {
		KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(copy));
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&fs_context_test_dup_calls));
	} else {
		KUNIT_EXPECT_PTR_EQ(test, (void *)0x4321, copy->fs_private);
		KUNIT_EXPECT_NULL(test, copy->s_fs_info);
		KUNIT_EXPECT_EQ(test, 1,
				atomic_read(&fs_context_test_dup_calls));
	}
	rust_fs_context_test_capture(false);
	if (!IS_ERR(copy))
		put_fs_context(copy);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_put_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_PUT, inject, stage);
	put_fs_context(fc);
	KUNIT_EXPECT_EQ(test, inject,
			atomic_read(&fs_context_test_free_calls) == 0);
	rust_fs_context_test_capture(false);
	if (inject)
		put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_parse_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_PARSE_MOUNT_DATA, inject,
			    stage);
	ret = parse_monolithic_mount_data(fc, NULL);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test, inject ? 0 : 1,
			atomic_read(&fs_context_test_monolithic_calls));
	rust_fs_context_test_capture(false);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_clean_call(struct kunit *test, bool inject, u32 stage)
{
	void *private = &fs_context_test_init_result;
	void *fs_info = &fs_context_test_free_calls;
	struct fs_context *fc;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	fc->fs_private = private;
	fc->s_fs_info = fs_info;
	fc->source = kstrdup("native-source", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fc->source);
	fc->sb_flags = SB_RDONLY;
	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_CLEAN, inject, stage);
	vfs_clean_context(fc);
	KUNIT_EXPECT_EQ(test, inject ? 0 : 1,
			atomic_read(&fs_context_test_free_calls));
	KUNIT_EXPECT_EQ(test, inject, fc->fs_private == private);
	KUNIT_EXPECT_EQ(test, inject, !!fc->source);
	KUNIT_EXPECT_EQ(test, inject ? SB_RDONLY : 0U, fc->sb_flags);
	rust_fs_context_test_capture(false);
	if (inject)
		vfs_clean_context(fc);
	put_fs_context(fc);
}

static noinline_for_stack void
fs_context_test_native_finish_call(struct kunit *test, bool inject, u32 stage)
{
	struct fs_context *fc;
	int ret;

	fs_context_test_reset_callbacks();
	fc = fs_context_test_create(test, 0);
	vfs_clean_context(fc);
	fs_context_test_reset_callbacks();
	fs_context_test_arm(RUST_FS_CONTEXT_TEST_ENTRY_FINISH, inject, stage);
	ret = finish_clean_context(fc);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	KUNIT_EXPECT_EQ(test,
			inject ? FS_CONTEXT_AWAITING_RECONF :
				 FS_CONTEXT_RECONF_PARAMS,
			(unsigned int)fc->phase);
	KUNIT_EXPECT_EQ(test, inject, !fc->need_free);
	rust_fs_context_test_capture(false);
	if (inject)
		KUNIT_EXPECT_EQ(test, 0, finish_clean_context(fc));
	put_fs_context(fc);
}

static void fs_context_test_native_done(struct kunit *test, u32 entry,
					bool inject, u32 stage)
{
	u32 progress = 1;

	if (inject && stage == RUST_FS_CONTEXT_TEST_STAGE_ENTRY)
		progress = 0;

	fs_context_test_expect_count(test, entry, 1, progress, inject, !inject);
	KUNIT_EXPECT_EQ(test, inject ? 1U : 0U,
			rust_fs_context_test_failure_count());
}

static void fs_context_test_native_call(struct kunit *test, u32 entry,
					bool inject, u32 stage)
{
	switch (entry) {
	case RUST_FS_CONTEXT_TEST_ENTRY_SOURCE:
		fs_context_test_native_source_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_PARAM:
		fs_context_test_native_param_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_QSTR:
		fs_context_test_native_qstr_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_MONOLITHIC_SEP:
		fs_context_test_native_monolithic_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_GENERIC_MONOLITHIC:
		fs_context_test_native_generic_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_FOR_MOUNT:
		fs_context_test_native_mount_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_FOR_RECONFIGURE:
		fs_context_test_native_reconfigure_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_FOR_SUBMOUNT:
		fs_context_test_native_submount_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_DROP_LOCKED:
		fs_context_test_native_drop_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_DUP:
		fs_context_test_native_dup_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_PUT:
		fs_context_test_native_put_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_PARSE_MOUNT_DATA:
		fs_context_test_native_parse_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_CLEAN:
		fs_context_test_native_clean_call(test, inject, stage);
		break;
	case RUST_FS_CONTEXT_TEST_ENTRY_FINISH:
		fs_context_test_native_finish_call(test, inject, stage);
		break;
	default:
		KUNIT_FAIL(test, "unknown direct entry %u", entry);
		return;
	}

	fs_context_test_native_done(test, entry, inject, stage);
}

static void fs_context_test_native_entries(struct kunit *test)
{
	u32 entry;

	for (entry = 1; entry <= RUST_FS_CONTEXT_TEST_ENTRY_COUNT; entry++)
		fs_context_test_native_call(test, entry, false, 0);
}

static void fs_context_test_native_failures(struct kunit *test)
{
	u32 entry;
	u32 stage;

	for (entry = 1; entry <= RUST_FS_CONTEXT_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_FS_CONTEXT_TEST_STAGE_ENTRY;
		     stage <= RUST_FS_CONTEXT_TEST_STAGE_PROGRESS; stage++)
			fs_context_test_native_call(test, entry, true, stage);
	}
}

static void fs_context_test_native_order(struct kunit *test)
{
	static const u32 expected_trace[] = {
		RUST_FS_CONTEXT_TEST_TRACE_ALLOC_OBJECT,
		RUST_FS_CONTEXT_TEST_TRACE_GET_FILESYSTEM,
		RUST_FS_CONTEXT_TEST_TRACE_CURRENT_CRED,
		RUST_FS_CONTEXT_TEST_TRACE_CURRENT_NET,
		RUST_FS_CONTEXT_TEST_TRACE_INIT_MUTEX,
		RUST_FS_CONTEXT_TEST_TRACE_GET_USER_NS,
		RUST_FS_CONTEXT_TEST_TRACE_INIT_CALLBACK,
		RUST_FS_CONTEXT_TEST_TRACE_SOURCE_TAKE,
		RUST_FS_CONTEXT_TEST_TRACE_DUP_OBJECT,
		RUST_FS_CONTEXT_TEST_TRACE_INIT_MUTEX,
		RUST_FS_CONTEXT_TEST_TRACE_GET_FILESYSTEM,
		RUST_FS_CONTEXT_TEST_TRACE_CURRENT_NET,
		RUST_FS_CONTEXT_TEST_TRACE_GET_USER_NS,
		RUST_FS_CONTEXT_TEST_TRACE_GET_CRED,
		RUST_FS_CONTEXT_TEST_TRACE_DUP_CALLBACK,
		RUST_FS_CONTEXT_TEST_TRACE_SECURITY_DUP,
		RUST_FS_CONTEXT_TEST_TRACE_FREE_CALLBACK,
		RUST_FS_CONTEXT_TEST_TRACE_SECURITY_FREE,
		RUST_FS_CONTEXT_TEST_TRACE_PUT_REFS,
		RUST_FS_CONTEXT_TEST_TRACE_FINAL_FREE,
		RUST_FS_CONTEXT_TEST_TRACE_FREE_CALLBACK,
		RUST_FS_CONTEXT_TEST_TRACE_SECURITY_FREE,
		RUST_FS_CONTEXT_TEST_TRACE_PUT_REFS,
		RUST_FS_CONTEXT_TEST_TRACE_FINAL_FREE,
	};
	struct fs_context *fc;
	struct fs_context *copy;
	struct fs_parameter param = {};
	char *source;
	u32 cursor = 0;
	unsigned int index;

	fs_context_test_reset_callbacks();
	rust_fs_context_test_reset();
	source = kstrdup("native-source", GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, source);
	param.key = "source";
	param.type = fs_value_is_string;
	param.string = source;
	param.size = strlen(source);

	rust_fs_context_test_capture(true);
	fc = fs_context_for_mount(&fs_context_test_fs_type, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	KUNIT_ASSERT_EQ(test, 0, vfs_parse_fs_param_source(fc, &param));
	copy = vfs_dup_fs_context(fc);
	KUNIT_ASSERT_FALSE(test, IS_ERR(copy));
	put_fs_context(copy);
	put_fs_context(fc);
	rust_fs_context_test_capture(false);

	for (index = 0; index < ARRAY_SIZE(expected_trace); index++)
		fs_context_test_expect_trace_after(test, expected_trace[index],
						   &cursor);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected_trace),
			rust_fs_context_test_trace_count());

	fs_context_test_expect_count(test, RUST_FS_CONTEXT_TEST_ENTRY_FOR_MOUNT,
				     1, 1, 0, 1);
	fs_context_test_expect_count(test, RUST_FS_CONTEXT_TEST_ENTRY_SOURCE, 1,
				     1, 0, 1);
	fs_context_test_expect_count(test, RUST_FS_CONTEXT_TEST_ENTRY_DUP, 1, 1,
				     0, 1);
	fs_context_test_expect_count(test, RUST_FS_CONTEXT_TEST_ENTRY_PUT, 2, 2,
				     0, 2);
}

#endif

static struct kunit_case fs_context_test_cases[] = {
	KUNIT_CASE(fs_context_test_parse_source_flags),
	KUNIT_CASE(fs_context_test_monolithic_parse),
	KUNIT_CASE(fs_context_test_constructors),
	KUNIT_CASE(fs_context_test_duplicate),
	KUNIT_CASE(fs_context_test_clean_finish),
	KUNIT_CASE(fs_context_test_drop_put_log),
	KUNIT_CASE(fs_context_test_callback_errors),
	KUNIT_CASE(fs_context_test_concurrent),
#ifdef CONFIG_RUST_FS_CONTEXT_STATE
	KUNIT_CASE(fs_context_test_native_entries),
	KUNIT_CASE(fs_context_test_native_failures),
	KUNIT_CASE(fs_context_test_native_order),
#endif
	{}
};

static struct kunit_suite fs_context_test_suite = {
	.name = "fs_context_state",
	.test_cases = fs_context_test_cases,
};

kunit_test_suite(fs_context_test_suite);
