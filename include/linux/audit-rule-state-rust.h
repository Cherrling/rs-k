/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_AUDIT_RULE_STATE_RUST_H
#define _LINUX_AUDIT_RULE_STATE_RUST_H

#include <linux/audit.h>
#include <linux/list.h>
#include <linux/rcupdate.h>

struct audit_entry;
struct audit_fsnotify_mark;
struct audit_krule;
struct audit_field;
struct audit_watch_ctx;

#if defined(CONFIG_AUDIT) && defined(CONFIG_AUDIT_RULE_STATE_KUNIT_TEST)

int audit_rule_state_test_entry_count(void);
int audit_rule_state_test_signal_count(void);
bool audit_rule_state_test_lists_empty(unsigned int listnr);
struct audit_krule *audit_rule_state_test_find(unsigned int listnr,
					       u32 filterkey_type);
struct audit_krule *audit_rule_state_test_find_key(unsigned int listnr,
						   const char *key);
struct audit_krule *audit_rule_state_test_top(unsigned int listnr);
struct audit_krule *audit_rule_state_test_previous(struct audit_krule *rule);
void audit_rule_state_test_reset_state(void);
void audit_rule_state_test_force_lsm_known(bool known);
void audit_rule_state_test_force_lsm_error(int error);
void audit_rule_state_test_free_rule(struct audit_krule *rule);
int audit_rule_state_test_direct_dupe_cycle(const struct audit_krule *rule);
int audit_rule_state_test_direct_delete(const struct audit_krule *rule);
#ifdef CONFIG_RUST_AUDIT_RULE_STATE
int audit_rule_state_test_direct_free_twice(const struct audit_krule *rule);
#endif
u64 audit_rule_state_test_rule_prio(const struct audit_krule *rule);
const char *audit_rule_state_test_rule_key(const struct audit_krule *rule);
void audit_rule_state_test_drain_rcu(void);

#define AUDIT_RULE_STATE_TEST_STAGE_COUNT 22

#endif /* CONFIG_AUDIT && CONFIG_AUDIT_RULE_STATE_KUNIT_TEST */

#ifdef CONFIG_RUST_AUDIT_RULE_STATE

struct audit_entry *rust_helper_audit_rule_entry_alloc(u32 field_count);
void rust_helper_audit_rule_entry_storage_free(struct audit_entry *entry);
void rust_helper_audit_rule_field_lsm_free(struct audit_field *field);
int rust_helper_audit_rule_lsm_init(struct audit_field *field, const char *str);
char *rust_helper_audit_rule_string_dup(const char *str);
void rust_helper_audit_rule_string_free(char *str);
char *rust_helper_audit_rule_string_unpack(void **bufp, size_t *remain,
					   size_t len);
bool rust_helper_audit_rule_uid_from_user(u32 value, kuid_t *uid);
bool rust_helper_audit_rule_gid_from_user(u32 value, kgid_t *gid);
bool rust_helper_audit_rule_lsm_known(const struct audit_krule *rule);
void rust_helper_audit_rule_warn_invalid_lsm(const char *str);
void rust_helper_audit_rule_warn_deprecated(const char *message);
void rust_helper_audit_rule_warn_bad_type(void);
void rust_helper_audit_rule_panic_update(void);
bool rust_helper_audit_rule_is_error(const void *ptr);
long rust_helper_audit_rule_ptr_err(const void *ptr);
void *rust_helper_audit_rule_error_ptr(long error);

int rust_helper_audit_rule_to_watch(struct audit_krule *rule, char *path,
				    int len, u32 op);
int rust_helper_audit_rule_make_tree(struct audit_krule *rule, char *pathname,
				     u32 op);
struct audit_fsnotify_mark *
rust_helper_audit_rule_alloc_mark(struct audit_krule *rule, char *pathname,
				  int len, struct audit_watch_ctx *ctx);
int rust_helper_audit_rule_add_watch(struct audit_krule *rule,
				     struct list_head **list);
int rust_helper_audit_rule_add_tree_rule(struct audit_krule *rule);
void rust_helper_audit_rule_remove_watch_rule(struct audit_krule *rule);
void rust_helper_audit_rule_remove_tree_rule(struct audit_krule *rule);
void rust_helper_audit_rule_remove_mark_rule(struct audit_krule *rule);
void rust_helper_audit_rule_remove_mark(struct audit_fsnotify_mark *mark);
void rust_helper_audit_rule_put_tree(struct audit_tree *tree);
void rust_helper_audit_rule_put_watch(struct audit_watch *watch);
void rust_helper_audit_rule_get_watch(struct audit_watch *watch);
int rust_helper_audit_rule_dupe_exe(struct audit_krule *new_rule,
				    struct audit_krule *old_rule,
				    struct audit_watch_ctx *ctx);
char *rust_helper_audit_rule_watch_path(struct audit_krule *rule);
char *rust_helper_audit_rule_tree_path(struct audit_krule *rule);
char *rust_helper_audit_rule_mark_path(struct audit_krule *rule);
bool rust_helper_audit_rule_string_equal(const char *left, const char *right);

void rust_helper_audit_rule_lock(void);
void rust_helper_audit_rule_unlock(void);
void rust_helper_audit_rule_synchronize_rcu(void);
void rust_helper_audit_rule_call_rcu(struct audit_entry *entry);
struct list_head *rust_helper_audit_rule_filter_head(unsigned int listnr);
struct list_head *rust_helper_audit_rule_rules_head(unsigned int listnr);
struct list_head *rust_helper_audit_rule_inode_head(u64 ino);
struct list_head *rust_helper_audit_rule_inode_bucket(unsigned int bucket);
struct audit_entry *
rust_helper_audit_rule_entry_from_list(const struct list_head *node);
struct audit_krule *
rust_helper_audit_rule_rule_from_list(const struct list_head *node);
struct audit_entry *
rust_helper_audit_rule_entry_from_rcu(const struct rcu_head *head);
struct audit_entry *
rust_helper_audit_rule_entry_from_rule(const struct audit_krule *rule);
void rust_helper_audit_rule_list_add(struct list_head *node,
				     struct list_head *head);
void rust_helper_audit_rule_list_add_tail(struct list_head *node,
					  struct list_head *head);
void rust_helper_audit_rule_list_add_rcu(struct list_head *node,
					 struct list_head *head);
void rust_helper_audit_rule_list_add_tail_rcu(struct list_head *node,
					      struct list_head *head);
void rust_helper_audit_rule_list_del(struct list_head *node);
void rust_helper_audit_rule_list_del_rcu(struct list_head *node);
void rust_helper_audit_rule_list_replace(struct list_head *old,
					 struct list_head *new);
void rust_helper_audit_rule_list_replace_rcu(struct list_head *old,
					     struct list_head *new);
void rust_helper_audit_rule_list_replace_init(struct list_head *old,
					      struct list_head *new);

void rust_helper_audit_rule_merge_class(unsigned int class, u32 *mask);
int rust_helper_audit_rule_class_bits(unsigned int class, const u32 *mask);
int rust_helper_audit_rule_classify_arch(int arch);
void rust_helper_audit_rule_count_inc(void);
void rust_helper_audit_rule_count_dec(void);
void rust_helper_audit_rule_signal_count_inc(void);
void rust_helper_audit_rule_signal_count_dec(void);
void rust_helper_audit_rule_log_change(const char *action,
				       const struct audit_krule *rule, int res);

#ifdef CONFIG_AUDIT_RULE_STATE_KUNIT_TEST

void rust_audit_rule_state_test_reset(void);
u32 rust_audit_rule_state_test_count(u32 stage);
u32 rust_audit_rule_state_test_failure_count(void);
void rust_audit_rule_state_test_fail_next(u32 stage);
int rust_audit_rule_state_test_simulate_failure(u32 stage);

#endif /* CONFIG_AUDIT_RULE_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_AUDIT_RULE_STATE */

#endif /* _LINUX_AUDIT_RULE_STATE_RUST_H */
