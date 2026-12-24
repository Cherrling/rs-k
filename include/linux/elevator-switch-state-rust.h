/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust elevator registration and switch state.
 */

#ifndef _LINUX_ELEVATOR_SWITCH_STATE_RUST_H
#define _LINUX_ELEVATOR_SWITCH_STATE_RUST_H

#include <linux/list.h>
#include <linux/types.h>

struct attribute;
struct blk_mq_tag_set;
struct elv_change_ctx;
struct elv_fs_entry;
struct elevator_queue;
struct elevator_type;
struct kmem_cache;
struct kobject;
struct kobj_type;
struct request_queue;

#ifdef CONFIG_RUST_ELEVATOR_SWITCH_STATE

void rust_elevator_release(struct kobject *kobj);
ssize_t rust_elevator_attr_show(struct kobject *kobj, struct attribute *attr,
				char *page);
ssize_t rust_elevator_attr_store(struct kobject *kobj, struct attribute *attr,
				 const char *page, size_t length);

struct list_head *rust_helper_elevator_switch_registry_head(void);
void rust_helper_elevator_switch_registry_lock(void);
void rust_helper_elevator_switch_registry_unlock(void);
void rust_helper_elevator_switch_registry_add_tail(struct elevator_type *type);
void rust_helper_elevator_switch_registry_del_init(struct elevator_type *type);
struct elevator_type *
rust_helper_elevator_switch_type_from_list(const struct list_head *node);
bool rust_helper_elevator_switch_type_tryget(struct elevator_type *type);
void rust_helper_elevator_switch_type_get(struct elevator_type *type);
void rust_helper_elevator_switch_type_put(struct elevator_type *type);

struct elevator_queue *
rust_helper_elevator_switch_alloc_queue(struct request_queue *queue);
const struct kobj_type *rust_helper_elevator_switch_ktype(void);
void rust_helper_elevator_switch_sysfs_lock_init(
	struct elevator_queue *elevator);
void rust_helper_elevator_switch_hash_init(struct elevator_queue *elevator);
struct elevator_queue *
rust_helper_elevator_switch_queue_from_kobj(struct kobject *kobj);
const struct elv_fs_entry *
rust_helper_elevator_switch_entry_from_attribute(const struct attribute *attr);
void rust_helper_elevator_switch_free_queue(struct elevator_queue *elevator);
bool rust_helper_elevator_switch_test_flag(struct elevator_queue *elevator,
					   unsigned int flag);
bool rust_helper_elevator_switch_test_and_clear_flag(
	struct elevator_queue *elevator, unsigned int flag);
void rust_helper_elevator_switch_set_flag(struct elevator_queue *elevator,
					  unsigned int flag);
void rust_helper_elevator_switch_ioc_clear_queue(struct request_queue *queue);
void rust_helper_elevator_switch_assert_queue_lock(struct request_queue *queue);
void rust_helper_elevator_switch_assert_update_lock(struct blk_mq_tag_set *set);
bool rust_helper_elevator_switch_warn_once(bool condition);
bool rust_helper_elevator_switch_warn(bool condition);

unsigned int
rust_helper_elevator_switch_freeze_queue(struct request_queue *queue);
void rust_helper_elevator_switch_unfreeze_queue(struct request_queue *queue,
						unsigned int memflags);
void rust_helper_elevator_switch_unfreeze_queue_nomemrestore(
	struct request_queue *queue);
bool rust_helper_elevator_switch_queue_flag(struct request_queue *queue,
					    unsigned int flag);

size_t rust_helper_elevator_switch_icq_size(void);
size_t rust_helper_elevator_switch_icq_align(void);
void rust_helper_elevator_switch_format_icq_cache_name(
	struct elevator_type *type);
struct kmem_cache *
rust_helper_elevator_switch_create_icq_cache(struct elevator_type *type);
void rust_helper_elevator_switch_print_registered(
	const struct elevator_type *type);
int rust_helper_elevator_switch_add_kobject(struct request_queue *queue,
					    struct elevator_queue *elevator);
int rust_helper_elevator_switch_create_elevator_attr(
	struct elevator_queue *elevator, const struct elv_fs_entry *entry);
void rust_helper_elevator_switch_request_module(const char *name);
const char *rust_helper_elevator_switch_copy_and_strip_name(const char *page,
							    char *name);
void rust_helper_elevator_switch_trace_switch(struct request_queue *queue,
					      const char *name);
void rust_helper_elevator_switch_warn_switch(const char *name);
void rust_helper_elevator_switch_warn_default(const char *name, int error);
void rust_helper_elevator_switch_warn_none(int error);
int rust_helper_elevator_switch_format_none(char *page, bool is_current);
int rust_helper_elevator_switch_format_type(char *page, const char *name,
					    bool is_current);
int rust_helper_elevator_switch_format_newline(char *page);

#ifdef CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST

#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_ALLOC 0
#define RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTRY_ADD 1
#define RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTRY_DEL 2
#define RUST_ELEVATOR_SWITCH_STATE_TEST_ICQ_CACHE 3
#define RUST_ELEVATOR_SWITCH_STATE_TEST_RCU_BARRIER 4
#define RUST_ELEVATOR_SWITCH_STATE_TEST_CACHE_DESTROY 5
#define RUST_ELEVATOR_SWITCH_STATE_TEST_KOBJECT_ADD 6
#define RUST_ELEVATOR_SWITCH_STATE_TEST_SYSFS_ATTR 7
#define RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_DEBUGFS 8
#define RUST_ELEVATOR_SWITCH_STATE_TEST_REGISTER_UEVENT 9
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_UEVENT 10
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_KOBJECT 11
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UNREGISTER_DEBUGFS 12
#define RUST_ELEVATOR_SWITCH_STATE_TEST_IOC_CLEAR 13
#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREEZE 14
#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNFREEZE 15
#define RUST_ELEVATOR_SWITCH_STATE_TEST_CANCEL_WORK 16
#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_QUIESCE 17
#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_UNQUIESCE 18
#define RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_ALLOC 19
#define RUST_ELEVATOR_SWITCH_STATE_TEST_RESOURCE_FREE 20
#define RUST_ELEVATOR_SWITCH_STATE_TEST_INIT_SCHED 21
#define RUST_ELEVATOR_SWITCH_STATE_TEST_TRACE_SWITCH 22
#define RUST_ELEVATOR_SWITCH_STATE_TEST_CHANGE_DONE 23
#define RUST_ELEVATOR_SWITCH_STATE_TEST_OLD_RESOURCE_FREE 24
#define RUST_ELEVATOR_SWITCH_STATE_TEST_NEW_REGISTER 25
#define RUST_ELEVATOR_SWITCH_STATE_TEST_EXIT_RESOURCE_FREE 26
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_SWITCH 27
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_UNFREEZE 28
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_DONE 29
#define RUST_ELEVATOR_SWITCH_STATE_TEST_UPDATE_RESOURCE_FREE 30
#define RUST_ELEVATOR_SWITCH_STATE_TEST_STORE_TRYLOCK 31
#define RUST_ELEVATOR_SWITCH_STATE_TEST_MODULE_REQUEST 32
#define RUST_ELEVATOR_SWITCH_STATE_TEST_ATTR_SHOW 33
#define RUST_ELEVATOR_SWITCH_STATE_TEST_ATTR_STORE 34
#define RUST_ELEVATOR_SWITCH_STATE_TEST_ELEVATOR_EXIT 35
#define RUST_ELEVATOR_SWITCH_STATE_TEST_QUEUE_FREE 36
#define RUST_ELEVATOR_SWITCH_STATE_TEST_WARN_ONCE 37
#define RUST_ELEVATOR_SWITCH_STATE_TEST_WARN 38

void rust_elevator_switch_state_test_reset(void);
void rust_elevator_switch_state_test_capture(bool enable);
unsigned int rust_elevator_switch_state_test_count(unsigned int stage);
unsigned int rust_elevator_switch_state_test_failure_count(void);
void rust_elevator_switch_state_test_fail_next(unsigned int stage);
void rust_elevator_switch_state_test_set_result(unsigned int stage, int result);
unsigned int rust_elevator_switch_state_test_trace_count(void);
unsigned int rust_elevator_switch_state_test_trace_at(unsigned int index);
int rust_elevator_switch_state_test_change(struct request_queue *queue,
					   struct elv_change_ctx *ctx);
int rust_elevator_switch_state_test_switch(struct request_queue *queue,
					   struct elv_change_ctx *ctx);
int rust_elevator_switch_state_test_change_done(struct request_queue *queue,
						struct elv_change_ctx *ctx);
int rust_elevator_switch_state_test_register_queue(
	struct request_queue *queue, struct elevator_queue *elevator,
	bool uevent);
void rust_elevator_switch_state_test_unregister_queue(
	struct request_queue *queue, struct elevator_queue *elevator);

#endif /* CONFIG_BLK_MQ_ELEVATOR_SWITCH_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_ELEVATOR_SWITCH_STATE */

#endif /* _LINUX_ELEVATOR_SWITCH_STATE_RUST_H */
