/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FS_CONTEXT_STATE_RUST_H
#define _LINUX_FS_CONTEXT_STATE_RUST_H

#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/fs_parser.h>

#define RUST_FS_CONTEXT_TEST_STAGE_ENTRY 0
#define RUST_FS_CONTEXT_TEST_STAGE_PROGRESS 1
#define RUST_FS_CONTEXT_TEST_STAGE_ROLLBACK 2
#define RUST_FS_CONTEXT_TEST_STAGE_COMPLETE 3
#define RUST_FS_CONTEXT_TEST_STAGE_COUNT 4

#define RUST_FS_CONTEXT_TEST_ENTRY_SOURCE 1
#define RUST_FS_CONTEXT_TEST_ENTRY_PARAM 2
#define RUST_FS_CONTEXT_TEST_ENTRY_QSTR 3
#define RUST_FS_CONTEXT_TEST_ENTRY_MONOLITHIC_SEP 4
#define RUST_FS_CONTEXT_TEST_ENTRY_GENERIC_MONOLITHIC 5
#define RUST_FS_CONTEXT_TEST_ENTRY_FOR_MOUNT 6
#define RUST_FS_CONTEXT_TEST_ENTRY_FOR_RECONFIGURE 7
#define RUST_FS_CONTEXT_TEST_ENTRY_FOR_SUBMOUNT 8
#define RUST_FS_CONTEXT_TEST_ENTRY_DROP_LOCKED 9
#define RUST_FS_CONTEXT_TEST_ENTRY_DUP 10
#define RUST_FS_CONTEXT_TEST_ENTRY_PUT 11
#define RUST_FS_CONTEXT_TEST_ENTRY_PARSE_MOUNT_DATA 12
#define RUST_FS_CONTEXT_TEST_ENTRY_CLEAN 13
#define RUST_FS_CONTEXT_TEST_ENTRY_FINISH 14
#define RUST_FS_CONTEXT_TEST_ENTRY_COUNT 14

#define RUST_FS_CONTEXT_TEST_TRACE_ALLOC_OBJECT 1
#define RUST_FS_CONTEXT_TEST_TRACE_INIT_MUTEX 2
#define RUST_FS_CONTEXT_TEST_TRACE_CURRENT_CRED 3
#define RUST_FS_CONTEXT_TEST_TRACE_CURRENT_NET 4
#define RUST_FS_CONTEXT_TEST_TRACE_GET_FILESYSTEM 5
#define RUST_FS_CONTEXT_TEST_TRACE_GET_USER_NS 6
#define RUST_FS_CONTEXT_TEST_TRACE_INC_ACTIVE 7
#define RUST_FS_CONTEXT_TEST_TRACE_GET_DENTRY 8
#define RUST_FS_CONTEXT_TEST_TRACE_INIT_CALLBACK 9
#define RUST_FS_CONTEXT_TEST_TRACE_DUP_OBJECT 10
#define RUST_FS_CONTEXT_TEST_TRACE_GET_CRED 11
#define RUST_FS_CONTEXT_TEST_TRACE_GET_LOG_REF 12
#define RUST_FS_CONTEXT_TEST_TRACE_DUP_CALLBACK 13
#define RUST_FS_CONTEXT_TEST_TRACE_SECURITY_DUP 14
#define RUST_FS_CONTEXT_TEST_TRACE_SOURCE_TAKE 15
#define RUST_FS_CONTEXT_TEST_TRACE_INVALID_LOG 16
#define RUST_FS_CONTEXT_TEST_TRACE_LSM_OPTIONS 17
#define RUST_FS_CONTEXT_TEST_TRACE_PARSE_PARAM 18
#define RUST_FS_CONTEXT_TEST_TRACE_SOURCE_FALLBACK 19
#define RUST_FS_CONTEXT_TEST_TRACE_ROOT_RELEASE 20
#define RUST_FS_CONTEXT_TEST_TRACE_FREE_CALLBACK 21
#define RUST_FS_CONTEXT_TEST_TRACE_SECURITY_FREE 22
#define RUST_FS_CONTEXT_TEST_TRACE_PUT_REFS 23
#define RUST_FS_CONTEXT_TEST_TRACE_PUT_LOG 24
#define RUST_FS_CONTEXT_TEST_TRACE_FINAL_FREE 25

int parse_monolithic_mount_data(struct fs_context *fc, void *data);
void vfs_clean_context(struct fs_context *fc);
int finish_clean_context(struct fs_context *fc);

#ifdef CONFIG_RUST_FS_CONTEXT_STATE

#define RUST_FS_CONTEXT_SB_NOUSER 0x80000000U

struct fs_context *rust_helper_fs_context_alloc_object(gfp_t gfp);
struct fs_context *
rust_helper_fs_context_dup_object(const struct fs_context *src, gfp_t gfp);
void rust_helper_fs_context_free_memory(void *ptr);
void rust_helper_fs_context_init_mutex(struct fs_context *fc);
const struct cred *rust_helper_fs_context_get_current_cred(void);
void rust_helper_fs_context_get_cred(const struct cred *cred);
void rust_helper_fs_context_put_cred(const struct cred *cred);
struct net *rust_helper_fs_context_get_current_net(void);
void rust_helper_fs_context_get_net(struct net *net);
void rust_helper_fs_context_put_net(struct net *net);
struct user_namespace *
rust_helper_fs_context_get_user_ns(struct user_namespace *ns);
void rust_helper_fs_context_put_user_ns(struct user_namespace *ns);
struct dentry *rust_helper_fs_context_get_dentry(struct dentry *dentry);
void rust_helper_fs_context_inc_super_active(struct dentry *reference);
void rust_helper_fs_context_get_log_ref(struct fc_log *log);
bool rust_helper_fs_context_dec_log_ref(struct fc_log *log);
unsigned int rust_helper_fs_context_set_flag_token(const char *key);
unsigned int rust_helper_fs_context_clear_flag_token(const char *key);
char *rust_helper_fs_context_dup_qstr(const struct qstr *value, gfp_t gfp);
struct qstr rust_helper_fs_context_value_qstr(const char *value);
void rust_helper_fs_context_log_invalid(struct fs_context *fc,
					const char *message);
void rust_helper_fs_context_log_unknown(struct fs_context *fc,
					struct fs_parameter *param);

#ifdef CONFIG_FS_CONTEXT_STATE_KUNIT_TEST

void rust_fs_context_test_reset(void);
void rust_fs_context_test_scope(bool isolated);
void rust_fs_context_test_capture(bool active);
void rust_fs_context_test_fail_next(u32 entry, u32 stage);
u32 rust_fs_context_test_failure_count(void);
u32 rust_fs_context_test_count(u32 entry, u32 stage);
u32 rust_fs_context_test_trace_count(void);
u32 rust_fs_context_test_trace_at(u32 index);

#endif /* CONFIG_FS_CONTEXT_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_FS_CONTEXT_STATE */

#endif /* _LINUX_FS_CONTEXT_STATE_RUST_H */
