/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DEVICE_UEVENT_STATE_RUST_H
#define _LINUX_DEVICE_UEVENT_STATE_RUST_H

#include <linux/device.h>
#include <linux/kobject.h>
#include <linux/kobject_ns.h>
#include <linux/uidgid.h>

struct subsys_private;

#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
int dev_uevent_filter(const struct kobject *kobj);
const char *dev_uevent_name(const struct kobject *kobj);
int dev_uevent(const struct kobject *kobj, struct kobj_uevent_env *env);

/*
 * Shared kobject uevent primitives retain allocation, fixed-format
 * variable insertion, raw state access, callback ABI, sequence atomics,
 * namespace lookup, delivery, and diagnostics.
 */
struct kobj_uevent_env *rust_helper_device_uevent_env_alloc(void);
void rust_helper_device_uevent_memory_free(const void *ptr);
char *rust_helper_device_uevent_get_path(const struct kobject *kobj);

int rust_helper_device_uevent_add_action(struct kobj_uevent_env *env,
					 const char *action);
int rust_helper_device_uevent_add_devpath(struct kobj_uevent_env *env,
					  const char *devpath);
int rust_helper_device_uevent_add_subsystem(struct kobj_uevent_env *env,
					    const char *subsystem);
int rust_helper_device_uevent_add_caller(struct kobj_uevent_env *env,
					 const char *value);
int rust_helper_device_uevent_add_seqnum(struct kobj_uevent_env *env,
					 u64 seqnum);
int rust_helper_device_uevent_add_synth_uuid(struct kobj_uevent_env *env,
					     const char *buf);
int rust_helper_device_uevent_add_synth_arg(struct kobj_uevent_env *env,
					    const char *key, size_t key_len,
					    const char *value,
					    size_t value_len);

u64 rust_helper_device_uevent_seqnum_next(void);

struct kset *rust_helper_device_uevent_kobj_kset(const struct kobject *kobj);
struct kobject *
rust_helper_device_uevent_kobj_parent(const struct kobject *kobj);
const struct kobj_type *
rust_helper_device_uevent_kobj_ktype(const struct kobject *kobj);

const struct kset_uevent_ops *
rust_helper_device_uevent_kset_ops(const struct kset *kset);
struct kobject *rust_helper_device_uevent_kset_parent(const struct kset *kset);
const char *rust_helper_device_uevent_kset_name(const struct kset *kset);

bool rust_helper_device_uevent_has_filter(const struct kset_uevent_ops *ops);
int rust_helper_device_uevent_call_filter(const struct kset_uevent_ops *ops,
					  const struct kobject *kobj);
bool rust_helper_device_uevent_has_name(const struct kset_uevent_ops *ops);
const char *
rust_helper_device_uevent_call_name(const struct kset_uevent_ops *ops,
				    const struct kobject *kobj);
bool rust_helper_device_uevent_has_uevent(const struct kset_uevent_ops *ops);
int rust_helper_device_uevent_call_uevent(const struct kset_uevent_ops *ops,
					  const struct kobject *kobj,
					  struct kobj_uevent_env *env);

const struct kobj_ns_type_operations *
rust_helper_device_uevent_ns_ops(const struct kobject *kobj);
enum kobj_ns_type rust_helper_device_uevent_ns_ops_type(
	const struct kobj_ns_type_operations *ops);
bool rust_helper_device_uevent_ns_has_netlink(
	const struct kobj_ns_type_operations *ops);
const struct ns_common *
rust_helper_device_uevent_kobject_namespace(const struct kobject *kobj);

int rust_helper_device_uevent_add_major(struct kobj_uevent_env *env,
					unsigned int major);
int rust_helper_device_uevent_add_minor(struct kobj_uevent_env *env,
					unsigned int minor);
int rust_helper_device_uevent_add_devname(struct kobj_uevent_env *env,
					  const char *name);
int rust_helper_device_uevent_add_devmode(struct kobj_uevent_env *env,
					  unsigned int mode);
int rust_helper_device_uevent_add_devuid(struct kobj_uevent_env *env,
					 uid_t uid);
int rust_helper_device_uevent_add_devgid(struct kobj_uevent_env *env,
					 gid_t gid);
int rust_helper_device_uevent_add_devtype(struct kobj_uevent_env *env,
					  const char *name);
int rust_helper_device_uevent_add_driver(struct kobj_uevent_env *env,
					 const char *name);

void rust_helper_device_uevent_log_no_kset(const struct kobject *kobj);
void rust_helper_device_uevent_log_suppressed(const struct kobject *kobj);
void rust_helper_device_uevent_log_filtered(const struct kobject *kobj);
void rust_helper_device_uevent_log_unset_subsystem(const struct kobject *kobj);
void rust_helper_device_uevent_log_event_error(const struct kobject *kobj,
					       int error);
void rust_helper_device_uevent_log_synth_error(const char *devpath,
					       const char *message);

#ifdef CONFIG_NET
struct sock *rust_helper_device_uevent_ns_sock(const struct ns_common *ns);
int rust_helper_device_uevent_broadcast_untagged(struct kobj_uevent_env *env,
						 const char *action_string,
						 const char *devpath);
int rust_helper_device_uevent_broadcast_tagged(struct sock *sock,
					       struct kobj_uevent_env *env,
					       const char *action_string,
					       const char *devpath);
#endif

#ifdef CONFIG_UEVENT_HELPER
bool rust_helper_device_uevent_helper_enabled(void);
int rust_helper_device_uevent_add_home(struct kobj_uevent_env *env);
int rust_helper_device_uevent_add_path(struct kobj_uevent_env *env);
const struct ns_common *
rust_helper_device_uevent_ns_initial(const struct kobj_ns_type_operations *ops);
int rust_helper_device_uevent_usermode_argv(struct kobj_uevent_env *env,
					    const char *subsystem);
int rust_helper_device_uevent_usermode_run(struct kobj_uevent_env *env,
					   bool *consumed);
#endif

/*
 * Device callback primitives retain private device layouts, device-model
 * lookup, devnode allocation, UID/GID conversion, bus locks, READ_ONCE,
 * OF callbacks, and diagnostic formatting.
 */
const struct kobj_type *rust_helper_device_uevent_ktype(void);
const struct device *
rust_helper_device_uevent_to_device(const struct kobject *kobj);
const struct bus_type *rust_helper_device_uevent_bus(const struct device *dev);
const struct class *rust_helper_device_uevent_class(const struct device *dev);
const struct device_type *
rust_helper_device_uevent_type(const struct device *dev);
const char *rust_helper_device_uevent_bus_name(const struct bus_type *bus);
const char *rust_helper_device_uevent_class_name(const struct class *class);
const char *rust_helper_device_uevent_type_name(const struct device_type *type);
unsigned int rust_helper_device_uevent_major(const struct device *dev);
unsigned int rust_helper_device_uevent_minor(const struct device *dev);

const char *rust_helper_device_uevent_get_devnode(const struct device *dev,
						  umode_t *mode, kuid_t *uid,
						  kgid_t *gid,
						  const char **tmp);
kuid_t rust_helper_device_uevent_root_uid(void);
kgid_t rust_helper_device_uevent_root_gid(void);
bool rust_helper_device_uevent_uid_eq_root(kuid_t uid);
bool rust_helper_device_uevent_gid_eq_root(kgid_t gid);
uid_t rust_helper_device_uevent_from_kuid(kuid_t uid);
gid_t rust_helper_device_uevent_from_kgid(kgid_t gid);

struct subsys_private *
rust_helper_device_uevent_get_bus_subsys(const struct bus_type *bus);
void rust_helper_device_uevent_put_bus_subsys(struct subsys_private *sp);
void rust_helper_device_uevent_drivers_lock(struct subsys_private *sp);
void rust_helper_device_uevent_drivers_unlock(struct subsys_private *sp);
struct device_driver *
rust_helper_device_uevent_read_driver(const struct device *dev);
const char *
rust_helper_device_uevent_driver_name(const struct device_driver *driver);

bool rust_helper_device_uevent_has_bus_callback(const struct device *dev);
int rust_helper_device_uevent_call_bus(const struct device *dev,
				       struct kobj_uevent_env *env);
bool rust_helper_device_uevent_has_class_callback(const struct device *dev);
int rust_helper_device_uevent_call_class(const struct device *dev,
					 struct kobj_uevent_env *env);
bool rust_helper_device_uevent_has_type_callback(const struct device *dev);
int rust_helper_device_uevent_call_type(const struct device *dev,
					struct kobj_uevent_env *env);
void rust_helper_device_uevent_of(const struct device *dev,
				  struct kobj_uevent_env *env);

void rust_helper_device_uevent_log_bus_error(const struct device *dev,
					     int error);
void rust_helper_device_uevent_log_class_error(const struct device *dev,
					       int error);
void rust_helper_device_uevent_log_type_error(const struct device *dev,
					      int error);
#endif /* CONFIG_RUST_DEVICE_UEVENT_STATE */

#ifdef CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST
const struct kset_uevent_ops *device_uevent_state_test_ops(void);
void device_uevent_state_test_zap_modalias_env(struct kobj_uevent_env *env);

#ifdef CONFIG_RUST_DEVICE_UEVENT_STATE
#define RUST_DEVICE_UEVENT_TEST_ENV_ALLOC 0
#define RUST_DEVICE_UEVENT_TEST_PATH_ALLOC 1
#define RUST_DEVICE_UEVENT_TEST_ACTION_VAR 2
#define RUST_DEVICE_UEVENT_TEST_DEVPATH_VAR 3
#define RUST_DEVICE_UEVENT_TEST_SUBSYSTEM_VAR 4
#define RUST_DEVICE_UEVENT_TEST_CALLER_VAR 5
#define RUST_DEVICE_UEVENT_TEST_KSET_EVENT 6
#define RUST_DEVICE_UEVENT_TEST_ADD_FLAG 7
#define RUST_DEVICE_UEVENT_TEST_UNBIND_ZAP 8
#define RUST_DEVICE_UEVENT_TEST_SEQUENCE 9
#define RUST_DEVICE_UEVENT_TEST_NET_BROADCAST 10
#define RUST_DEVICE_UEVENT_TEST_SYNTH_ENV_ALLOC 11
#define RUST_DEVICE_UEVENT_TEST_SYNTH_UUID_VAR 12
#define RUST_DEVICE_UEVENT_TEST_SYNTH_ARG_VAR 13
#define RUST_DEVICE_UEVENT_TEST_SYNTH_DISPATCH 14
#define RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_UNTAGGED 15
#define RUST_DEVICE_UEVENT_TEST_NET_BROADCAST_TAGGED 16

void rust_device_uevent_state_test_reset(void);
void rust_device_uevent_state_test_scope(const struct kobject *kobj);
void rust_device_uevent_state_test_capture(bool enable);
unsigned int rust_device_uevent_state_test_count(unsigned int stage);
unsigned int rust_device_uevent_state_test_failure_count(void);
void rust_device_uevent_state_test_fail_next(unsigned int stage);
unsigned int rust_device_uevent_state_test_trace_count(void);
unsigned int rust_device_uevent_state_test_trace_at(unsigned int index);
void rust_device_uevent_state_test_zap_modalias_env(struct kobj_uevent_env *env);
#endif /* CONFIG_RUST_DEVICE_UEVENT_STATE */
#endif /* CONFIG_DEVICE_UEVENT_STATE_KUNIT_TEST */

#endif /* _LINUX_DEVICE_UEVENT_STATE_RUST_H */
