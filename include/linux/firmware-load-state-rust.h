/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_FIRMWARE_LOAD_STATE_RUST_H
#define _LINUX_FIRMWARE_LOAD_STATE_RUST_H

#include <linux/firmware.h>
#include <linux/kref.h>
#include <linux/list.h>
#include <linux/types.h>

struct firmware_cache;
struct fw_priv;
struct fw_sysfs;

#ifdef CONFIG_RUST_FIRMWARE_LOAD_STATE
/*
 * Native policy and sequencing entries.  Rust owns all state selection,
 * lookup admission, reference publication, abort propagation, fallback
 * admission, load ordering, and timeout restoration behind these entries.
 */
struct fw_priv *__allocate_fw_priv(const char *fw_name,
				   struct firmware_cache *fwc, void *dbuf,
				   size_t size, size_t offset, u32 opt_flags);
struct fw_priv *__lookup_fw_priv(const char *fw_name);
int alloc_lookup_fw_priv(const char *fw_name, struct firmware_cache *fwc,
			 struct fw_priv **fw_priv, void *dbuf, size_t size,
			 size_t offset, u32 opt_flags);
void __free_fw_priv(struct kref *ref);
void free_fw_priv(struct fw_priv *fw_priv);
int assign_fw(struct firmware *fw, struct device *device);
void fw_abort_batch_reqs(struct firmware *fw);

void __fw_load_abort(struct fw_priv *fw_priv);
void fw_load_abort(struct fw_sysfs *fw_sysfs);
void fw_fallback_set_cache_timeout(void);
void fw_fallback_set_default_timeout(void);
long firmware_loading_timeout(void);
int fw_sysfs_wait_timeout(struct fw_priv *fw_priv, long timeout);
void kill_pending_fw_fallback_reqs(bool kill_all);

int fw_load_sysfs_fallback(struct fw_sysfs *fw_sysfs, long timeout);
int fw_load_from_user_helper(struct firmware *firmware, const char *name,
			     struct device *device, u32 opt_flags);
bool fw_force_sysfs_fallback(u32 opt_flags);
bool fw_run_sysfs_fallback(u32 opt_flags);
int firmware_fallback_sysfs(struct firmware *fw, const char *name,
			    struct device *device, u32 opt_flags, int ret);

/*
 * Shared firmware state, private loader object, cache-list, lock, reference,
 * and allocator primitives.
 */
void rust_helper_firmware_load_state_completion_init(struct fw_priv *fw_priv);
int rust_helper_firmware_load_state_status_get(const struct fw_priv *fw_priv);
void rust_helper_firmware_load_state_status_set(struct fw_priv *fw_priv,
						int status);
long rust_helper_firmware_load_state_wait_raw(struct fw_priv *fw_priv,
					      long timeout);
void rust_helper_firmware_load_state_complete(struct fw_priv *fw_priv);

bool rust_helper_firmware_load_priv_is_paged_get(const struct fw_priv *fw_priv);
void rust_helper_firmware_load_priv_is_paged_set(struct fw_priv *fw_priv,
						 bool is_paged);
bool rust_helper_firmware_load_priv_need_uevent_get(
	const struct fw_priv *fw_priv);
void rust_helper_firmware_load_priv_need_uevent_set(struct fw_priv *fw_priv,
						    bool need_uevent);
size_t rust_helper_firmware_load_priv_size_get(const struct fw_priv *fw_priv);
void *rust_helper_firmware_load_priv_data_get(const struct fw_priv *fw_priv);
u32 rust_helper_firmware_load_priv_opt_flags_get(const struct fw_priv *fw_priv);
size_t rust_helper_firmware_load_priv_allocated_size_get(
	const struct fw_priv *fw_priv);
const char *
rust_helper_firmware_load_priv_name_get(const struct fw_priv *fw_priv);
struct firmware_cache *
rust_helper_firmware_load_priv_fwc_get(struct fw_priv *fw_priv);

void rust_helper_firmware_load_priv_kref_get(struct fw_priv *fw_priv);
int rust_helper_firmware_load_priv_kref_put(struct fw_priv *fw_priv,
					    void (*release)(struct kref *ref));
struct fw_priv *rust_helper_firmware_load_priv_from_kref(struct kref *ref);
struct fw_priv *rust_helper_firmware_load_priv_alloc(const char *fw_name,
						     struct firmware_cache *fwc,
						     void *dbuf, size_t size,
						     size_t offset,
						     u32 opt_flags);
void rust_helper_firmware_load_priv_free_paged_payload(struct fw_priv *fw_priv);
void rust_helper_firmware_load_priv_free_raw_payload(struct fw_priv *fw_priv);
void rust_helper_firmware_load_priv_free_name(struct fw_priv *fw_priv);
void rust_helper_firmware_load_priv_free_struct(struct fw_priv *fw_priv);

struct list_head *
rust_helper_firmware_load_cache_head(struct firmware_cache *fwc);
void rust_helper_firmware_load_cache_lock(struct firmware_cache *fwc);
void rust_helper_firmware_load_cache_unlock(struct firmware_cache *fwc);
struct list_head *rust_helper_firmware_load_priv_list(struct fw_priv *fw_priv);
struct fw_priv *
rust_helper_firmware_load_priv_from_list(struct list_head *node);
struct list_head *rust_helper_firmware_load_pending_head(void);
struct list_head *
rust_helper_firmware_load_priv_pending(struct fw_priv *fw_priv);
struct fw_priv *
rust_helper_firmware_load_priv_from_pending(struct list_head *node);
struct list_head *rust_helper_firmware_load_list_next(struct list_head *node);
void rust_helper_firmware_load_list_init(struct list_head *node);
void rust_helper_firmware_load_list_add(struct list_head *node,
					struct list_head *head);
void rust_helper_firmware_load_list_del(struct list_head *node);
void rust_helper_firmware_load_list_del_init(struct list_head *node);
bool rust_helper_firmware_load_priv_name_equal(const struct fw_priv *fw_priv,
					       const char *name);

void rust_helper_firmware_load_global_mutex_lock(void);
void rust_helper_firmware_load_global_mutex_unlock(void);
bool rust_helper_firmware_load_global_abort_get(void);
void rust_helper_firmware_load_global_abort_set(bool abort_all);
struct firmware_cache *rust_helper_firmware_load_global_cache_get(void);
int rust_helper_firmware_load_cache_state_get(struct firmware_cache *fwc);
void rust_helper_firmware_load_cache_piggyback(struct fw_priv *fw_priv);
int rust_helper_firmware_load_add_devm_name(struct device *device,
					    const char *name);
void rust_helper_firmware_load_set_page_data(struct fw_priv *fw_priv,
					     struct firmware *fw);

/*
 * Fallback configuration, timeout, security, usermode-helper lock, device
 * publication, callback ABI, and diagnostic primitives.
 */
int rust_helper_firmware_load_fallback_force_get(void);
int rust_helper_firmware_load_fallback_ignore_get(void);
int rust_helper_firmware_load_fallback_old_timeout_get(void);
void rust_helper_firmware_load_fallback_old_timeout_set(int timeout);
int rust_helper_firmware_load_fallback_timeout_get(void);
void rust_helper_firmware_load_fallback_timeout_set(int timeout);
long rust_helper_firmware_load_timeout_max(void);
long rust_helper_firmware_load_timeout_schedule(void);
long rust_helper_firmware_load_timeout_hz(void);
int rust_helper_firmware_load_security_load_data(void);
long rust_helper_firmware_load_umh_read_lock_wait(long timeout);
int rust_helper_firmware_load_umh_read_trylock(void);
void rust_helper_firmware_load_umh_read_unlock(void);

struct fw_sysfs *
rust_helper_firmware_load_create_instance(struct firmware *fw, const char *name,
					  struct device *device, u32 opt_flags);
int rust_helper_firmware_load_instance_error(struct fw_sysfs *fw_sysfs);
void rust_helper_firmware_load_instance_set_priv(struct fw_sysfs *fw_sysfs,
						 struct fw_priv *fw_priv);
struct fw_priv *
rust_helper_firmware_load_instance_priv_get(struct fw_sysfs *fw_sysfs);
int rust_helper_firmware_load_device_add(struct device *device);
void rust_helper_firmware_load_device_del(struct device *device);
void rust_helper_firmware_load_device_put(struct device *device);
void rust_helper_firmware_load_device_uevent_suppress(struct device *device,
						      bool suppress);
int rust_helper_firmware_load_device_uevent_add(struct device *device);

void rust_helper_firmware_load_log_priv_alloc(const char *name,
					      const struct fw_priv *fw_priv);
void rust_helper_firmware_load_log_priv_batched(void);
void rust_helper_firmware_load_log_priv_free(const struct fw_priv *fw_priv);
void rust_helper_firmware_load_log_device_add(struct device *device);
void rust_helper_firmware_load_log_timeout(struct device *device,
					   const char *name);
void rust_helper_firmware_load_log_locked(struct device *device,
					  const char *name, int error);
int rust_helper_firmware_load_warn_locked(int error);
void rust_helper_firmware_load_log_device_request(struct device *device,
						  const char *name);
void rust_helper_firmware_load_log_fallback_warn(struct device *device,
						 const char *name);
void rust_helper_firmware_load_log_fallback_debug(struct device *device,
						  const char *name);
void rust_helper_firmware_load_log_ignore_once(void);
#endif /* CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifdef CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST
void firmware_load_state_test_pending_add(struct fw_priv *fw_priv);
bool firmware_load_state_test_pending_contains(struct fw_priv *fw_priv);
bool firmware_load_state_test_pending_empty(void);
int firmware_load_state_test_load_sysfs_fallback(struct fw_sysfs *fw_sysfs,
						 long timeout);
long firmware_load_state_test_loading_timeout(void);
int firmware_load_state_test_wait_timeout(struct fw_priv *fw_priv,
					  long timeout);
bool firmware_load_state_test_force_fallback(u32 opt_flags);
bool firmware_load_state_test_run_fallback(u32 opt_flags);
int firmware_load_state_test_cache_state_get(void);
void firmware_load_state_test_cache_state_set(int state);

#ifdef CONFIG_RUST_FIRMWARE_LOAD_STATE
#define RUST_FIRMWARE_LOAD_TEST_LOOKUP_EXISTING 0
#define RUST_FIRMWARE_LOAD_TEST_LOOKUP_ALLOCATE 1
#define RUST_FIRMWARE_LOAD_TEST_LOOKUP_PUBLISH 2
#define RUST_FIRMWARE_LOAD_TEST_ASSIGN_DEVRES 3
#define RUST_FIRMWARE_LOAD_TEST_ASSIGN_PIGGYBACK 4
#define RUST_FIRMWARE_LOAD_TEST_ASSIGN_PUBLISH 5
#define RUST_FIRMWARE_LOAD_TEST_ABORT_BATCH 6
#define RUST_FIRMWARE_LOAD_TEST_ABORT_PENDING 7
#define RUST_FIRMWARE_LOAD_TEST_FALLBACK_SAVE_TIMEOUT 8
#define RUST_FIRMWARE_LOAD_TEST_FALLBACK_SET_TIMEOUT 9
#define RUST_FIRMWARE_LOAD_TEST_FALLBACK_RESTORE_TIMEOUT 10
#define RUST_FIRMWARE_LOAD_TEST_POLICY_SECURITY 11
#define RUST_FIRMWARE_LOAD_TEST_POLICY_LOG_IGNORE 12
#define RUST_FIRMWARE_LOAD_TEST_UMH_WAIT 13
#define RUST_FIRMWARE_LOAD_TEST_UMH_TRYLOCK 14
#define RUST_FIRMWARE_LOAD_TEST_INSTANCE_CREATE 15
#define RUST_FIRMWARE_LOAD_TEST_FALLBACK_LOAD 16
#define RUST_FIRMWARE_LOAD_TEST_FALLBACK_ASSIGN 17
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_SUPPRESS 18
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_DEVICE_ADD 19
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_ABORT_CHECK 20
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_PENDING_ADD 21
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_UEVENT_SET 22
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_UEVENT_PUBLISH 23
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_WAIT 24
#define RUST_FIRMWARE_LOAD_TEST_SYSFS_CLEANUP 25

void rust_firmware_load_state_test_reset(void);
void rust_firmware_load_state_test_capture(bool enabled);
void rust_firmware_load_state_test_scope(const struct fw_priv *fw_priv);
void rust_firmware_load_state_test_fail_next(unsigned int stage);
unsigned int rust_firmware_load_state_test_failure_count(void);
unsigned int rust_firmware_load_state_test_stage_count(unsigned int stage);
unsigned int rust_firmware_load_state_test_trace_count(void);
unsigned int rust_firmware_load_state_test_trace_at(unsigned int index);
#endif /* CONFIG_RUST_FIRMWARE_LOAD_STATE */
#endif /* CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST */

#endif /* _LINUX_FIRMWARE_LOAD_STATE_RUST_H */
