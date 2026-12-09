/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_USER_NAMESPACE_STATE_RUST_H
#define _LINUX_USER_NAMESPACE_STATE_RUST_H

#include <linux/cred.h>
#include <linux/ns_common.h>
#include <linux/proc_ns.h>
#include <linux/types.h>
#include <linux/user_namespace.h>
#include <linux/workqueue.h>

struct rust_userns_parent {
	struct user_namespace *parent;
	int level;
	kuid_t owner;
	kgid_t group;
};

#ifdef CONFIG_RUST_USER_NAMESPACE_STATE

struct ns_common *userns_get(struct task_struct *task);
void userns_put(struct ns_common *ns);
int userns_install(struct nsset *nsset, struct ns_common *ns);
struct user_namespace *userns_owner(struct ns_common *ns);
struct ns_common *ns_get_owner(struct ns_common *ns);

void user_namespace_release(struct work_struct *work);

void rust_helper_userns_parent_snapshot(const struct cred *cred,
					struct rust_userns_parent *snapshot);
struct ucounts *
rust_helper_userns_inc_user_namespaces(struct user_namespace *parent,
				       kuid_t owner);
bool rust_helper_userns_current_chrooted(void);
bool rust_helper_userns_kuid_has_mapping(struct user_namespace *parent,
					 kuid_t owner);
bool rust_helper_userns_kgid_has_mapping(struct user_namespace *parent,
					 kgid_t group);
int rust_helper_userns_security_create(struct cred *cred);
struct user_namespace *rust_helper_userns_alloc(void);
bool rust_helper_userns_cred_has_setfcap(const struct cred *cred);
void rust_helper_userns_set_parent_could_setfcap(struct user_namespace *ns,
						 bool value);
int rust_helper_userns_common_init(struct user_namespace *ns);
void rust_helper_userns_set_identity(struct user_namespace *ns,
				     const struct rust_userns_parent *snapshot);
void rust_helper_userns_init_work(struct user_namespace *ns,
				  void (*release)(struct work_struct *work));
void rust_helper_userns_init_ucount_max(struct user_namespace *ns);
unsigned long rust_helper_userns_rlimit(int type);
unsigned int rust_helper_userns_current_uid(void);
struct user_namespace *rust_helper_userns_current_user_ns(void);
struct user_namespace *rust_helper_userns_init_user_ns(void);
void rust_helper_userns_set_rlimit_max(struct user_namespace *ns,
				       enum rlimit_type type,
				       unsigned long value);
void rust_helper_userns_set_ucounts(struct user_namespace *ns,
				    struct ucounts *ucounts);
unsigned long
rust_helper_userns_inherit_flags(const struct user_namespace *parent);
void rust_helper_userns_set_flags(struct user_namespace *ns,
				  unsigned long flags);
void rust_helper_userns_init_keyrings(struct user_namespace *ns);
bool rust_helper_userns_setup_sysctls(struct user_namespace *ns);
void rust_helper_userns_schedule_release(struct user_namespace *ns);
void rust_helper_userns_tree_add(struct user_namespace *ns);

unsigned int rust_helper_userns_cred_securebits(const struct cred *cred);
void rust_helper_userns_set_cred_securebits(struct cred *cred,
					    unsigned int securebits);
void rust_helper_userns_set_cred_capabilities(struct cred *cred);
void rust_helper_userns_drop_request_key_auth(struct cred *cred);
void rust_helper_userns_set_cred_user_ns(struct cred *cred,
					 struct user_namespace *ns);
struct user_namespace *rust_helper_userns_cred_user_ns(const struct cred *cred);

void rust_helper_userns_put_persistent_register(struct user_namespace *ns);
void rust_helper_userns_free_common(struct user_namespace *ns);
void rust_helper_userns_free_cache(struct user_namespace *ns);
void rust_helper_userns_dec_user_namespaces(struct ucounts *ucounts);

struct user_namespace *rust_helper_userns_from_work(struct work_struct *work);
struct user_namespace *
rust_helper_userns_parent(const struct user_namespace *ns);
struct ucounts *rust_helper_userns_ucounts(const struct user_namespace *ns);
void rust_helper_userns_tree_remove(struct user_namespace *ns);
void rust_helper_userns_free_maps(struct user_namespace *ns);
void rust_helper_userns_free_binfmt_misc(struct user_namespace *ns);
void rust_helper_userns_retire_sysctls(struct user_namespace *ns);
void rust_helper_userns_key_free(struct user_namespace *ns);
void rust_helper_userns_free_rcu(struct user_namespace *ns);
bool rust_helper_userns_put_parent(struct user_namespace *parent);

struct user_namespace *rust_helper_userns_from_common(struct ns_common *ns);
struct ns_common *rust_helper_userns_to_common(struct user_namespace *ns);
bool rust_helper_userns_thread_group_empty(void);
bool rust_helper_userns_current_fs_single_user(void);
bool rust_helper_userns_ns_capable_admin(struct user_namespace *ns);
struct cred *rust_helper_userns_nsset_cred(struct nsset *nsset);
struct user_namespace *rust_helper_userns_get(struct user_namespace *ns);
void rust_helper_userns_put(struct user_namespace *ns);
int rust_helper_userns_set_cred_ucounts(struct cred *cred);

struct user_namespace *rust_helper_userns_task_get(struct task_struct *task);
struct user_namespace *rust_helper_userns_owner_callback(struct ns_common *ns);
struct ns_common *rust_helper_userns_error_permission(void);

#ifdef CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST
#define RUST_USER_NS_TEST_ENTRY 0
#define RUST_USER_NS_TEST_ADMISSION 1
#define RUST_USER_NS_TEST_QUOTA 2
#define RUST_USER_NS_TEST_POLICY 3
#define RUST_USER_NS_TEST_ALLOCATE 4
#define RUST_USER_NS_TEST_COMMON_INIT 5
#define RUST_USER_NS_TEST_IDENTITY 6
#define RUST_USER_NS_TEST_LIMITS 7
#define RUST_USER_NS_TEST_FLAGS 8
#define RUST_USER_NS_TEST_KEYRINGS 9
#define RUST_USER_NS_TEST_SYSCTLS 10
#define RUST_USER_NS_TEST_CREDENTIAL 11
#define RUST_USER_NS_TEST_PUBLISH 12
#define RUST_USER_NS_TEST_COMPLETE 13
#define RUST_USER_NS_TEST_RELEASE_ENTRY 14
#define RUST_USER_NS_TEST_RELEASE_TREE 15
#define RUST_USER_NS_TEST_RELEASE_MAPS 16
#define RUST_USER_NS_TEST_RELEASE_OPTIONAL 17
#define RUST_USER_NS_TEST_RELEASE_COMMON 18
#define RUST_USER_NS_TEST_RELEASE_RCU 19
#define RUST_USER_NS_TEST_RELEASE_QUOTA 20
#define RUST_USER_NS_TEST_RELEASE_PARENT 21
#define RUST_USER_NS_TEST_INSTALL 22
#define RUST_USER_NS_TEST_OWNER 23
#define RUST_USER_NS_TEST_STAGE_COUNT 24

void rust_user_namespace_test_reset(void);
u32 rust_user_namespace_test_count(u32 stage);
u32 rust_user_namespace_test_failure_count(void);
void rust_user_namespace_test_fail_next(u32 stage);
int rust_user_namespace_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_USER_NAMESPACE_STATE */

#endif /* _LINUX_USER_NAMESPACE_STATE_RUST_H */
