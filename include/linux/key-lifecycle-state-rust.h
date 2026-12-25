/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_KEY_LIFECYCLE_STATE_RUST_H
#define _LINUX_KEY_LIFECYCLE_STATE_RUST_H

#include <linux/key.h>
#include <linux/key-type.h>
#include <linux/errno.h>
#include <linux/list.h>
#include <linux/security.h>
#include <linux/time64.h>
#include <linux/watch_queue.h>

#ifdef CONFIG_RUST_KEY_LIFECYCLE_STATE

#define KEY_LIFECYCLE_TIME64_MAX TIME64_MAX
#define KEY_LIFECYCLE_STATE_UNINSTANTIATED KEY_IS_UNINSTANTIATED
#define KEY_LIFECYCLE_STATE_POSITIVE KEY_IS_POSITIVE
#define KEY_LIFECYCLE_FLAG_REVOKED KEY_FLAG_REVOKED
#define KEY_LIFECYCLE_FLAG_IN_QUOTA KEY_FLAG_IN_QUOTA
#define KEY_LIFECYCLE_FLAG_USER_CONSTRUCT KEY_FLAG_USER_CONSTRUCT
#define KEY_LIFECYCLE_FLAG_INVALIDATED KEY_FLAG_INVALIDATED
#define KEY_LIFECYCLE_FLAG_KEEP KEY_FLAG_KEEP
#define KEY_LIFECYCLE_FLAG_USER_ALIVE KEY_FLAG_USER_ALIVE
#define KEY_LIFECYCLE_NOTIFY_INSTANTIATED NOTIFY_KEY_INSTANTIATED
#define KEY_LIFECYCLE_NOTIFY_UPDATED NOTIFY_KEY_UPDATED
#define KEY_LIFECYCLE_NOTIFY_REVOKED NOTIFY_KEY_REVOKED
#define KEY_LIFECYCLE_NOTIFY_INVALIDATED NOTIFY_KEY_INVALIDATED

struct rust_key_lifecycle_type_view {
	size_t def_datalen;
	unsigned int flags;
	bool has_instantiate;
	bool has_preparse;
	bool has_update;
	bool has_revoke;
	bool has_destroy;
	bool has_read;
};

void key_gc_unused_keys(struct list_head *keys);

void rust_helper_key_lifecycle_lock_serial(void);
void rust_helper_key_lifecycle_unlock_serial(void);
struct rb_node *rust_helper_key_lifecycle_serial_root(void);
struct key *
rust_helper_key_lifecycle_serial_node_key(const struct rb_node *node);
bool rust_helper_key_lifecycle_ref_inc_not_zero(struct key *key);
bool rust_helper_key_lifecycle_ref_dec_and_test(struct key *key);
void rust_helper_key_lifecycle_lock_construction(void);
void rust_helper_key_lifecycle_unlock_construction(void);
void rust_helper_key_lifecycle_sem_down_write(struct key *key);
void rust_helper_key_lifecycle_sem_down_write_nested(struct key *key);
void rust_helper_key_lifecycle_sem_up_write(struct key *key);

bool rust_helper_key_lifecycle_flag_test(const struct key *key,
					 unsigned int bit);
bool rust_helper_key_lifecycle_flag_test_and_set(struct key *key,
						 unsigned int bit);
bool rust_helper_key_lifecycle_flag_test_and_clear(struct key *key,
						   unsigned int bit);
void rust_helper_key_lifecycle_flag_set(struct key *key, unsigned int bit);
void rust_helper_key_lifecycle_flag_clear_unlock(struct key *key,
						 unsigned int bit);
int rust_helper_key_lifecycle_state_read(struct key *key);
void rust_helper_key_lifecycle_state_store_release(struct key *key, int state);
void rust_helper_key_lifecycle_wake_user_construct(struct key *key);

unsigned long rust_helper_key_lifecycle_user_lock(struct key *key);
void rust_helper_key_lifecycle_user_unlock(struct key *key,
					   unsigned long flags);
int rust_helper_key_lifecycle_user_qnkeys(const struct key *key);
void rust_helper_key_lifecycle_user_set_qnkeys(struct key *key, int value);
int rust_helper_key_lifecycle_user_qnbytes(const struct key *key);
void rust_helper_key_lifecycle_user_set_qnbytes(struct key *key, int value);
unsigned int rust_helper_key_lifecycle_maxbytes(const struct key *key);
unsigned short rust_helper_key_lifecycle_quotalen(const struct key *key);
void rust_helper_key_lifecycle_set_quotalen(struct key *key,
					    unsigned short value);
unsigned short rust_helper_key_lifecycle_datalen(const struct key *key);
void rust_helper_key_lifecycle_set_datalen(struct key *key,
					   unsigned short value);
void rust_helper_key_lifecycle_user_nkeys_dec(struct key *key);
void rust_helper_key_lifecycle_user_nikeys_inc(struct key *key);
void rust_helper_key_lifecycle_user_nikeys_dec(struct key *key);
void rust_helper_key_lifecycle_user_put(struct key *key);

struct key_type *rust_helper_key_lifecycle_key_type(const struct key *key);
void rust_helper_key_lifecycle_type_view(
	const struct key_type *type, struct rust_key_lifecycle_type_view *view);
bool rust_helper_key_lifecycle_is_keyring(const struct key *key);
const char *rust_helper_key_lifecycle_description(const struct key *key);
key_serial_t rust_helper_key_lifecycle_serial(const struct key *key);
struct keyring_index_key *
rust_helper_key_lifecycle_key_index_key(struct key *key);
int rust_helper_key_lifecycle_preparse(struct key_type *type,
				       struct key_preparsed_payload *prep);
void rust_helper_key_lifecycle_free_preparse(
	struct key_type *type, struct key_preparsed_payload *prep);
int rust_helper_key_lifecycle_instantiate(struct key *key,
					  struct key_preparsed_payload *prep);
int rust_helper_key_lifecycle_update(struct key *key,
				     struct key_preparsed_payload *prep);
void rust_helper_key_lifecycle_revoke_type(struct key *key);
void rust_helper_key_lifecycle_destroy_type(struct key *key);

void rust_helper_key_lifecycle_preparse_init(struct key_preparsed_payload *prep,
					     const char *orig_description,
					     const void *data, size_t datalen,
					     size_t quotalen);
const char *rust_helper_key_lifecycle_preparse_description(
	const struct key_preparsed_payload *prep);
time64_t rust_helper_key_lifecycle_preparse_expiry(
	const struct key_preparsed_payload *prep);
size_t rust_helper_key_lifecycle_preparse_quotalen(
	const struct key_preparsed_payload *prep);
const union key_payload *rust_helper_key_lifecycle_preparse_payload(
	const struct key_preparsed_payload *prep);
void rust_helper_key_lifecycle_set_preparse_stage(
	struct key_preparsed_payload *prep, const struct key *key,
	const void *data, size_t datalen);
void rust_helper_key_lifecycle_set_create_stage(
	struct key_preparsed_payload *prep, const char *description,
	const void *data, size_t datalen, const struct key_type *type);
size_t rust_helper_key_lifecycle_strlen(const char *string);
void rust_helper_key_lifecycle_init_index_key(
	struct keyring_index_key *index_key, const char *description,
	const struct key_type *type, size_t desc_len);
void rust_helper_key_lifecycle_set_index_key(
	struct keyring_index_key *index_key);
void rust_helper_key_lifecycle_copy_payload(struct key *key,
					    struct key_preparsed_payload *prep);

bool rust_helper_key_lifecycle_key_is_error(const struct key *key);
long rust_helper_key_lifecycle_key_error(const struct key *key);
struct key *rust_helper_key_lifecycle_key_from_error(long error);
key_ref_t rust_helper_key_lifecycle_derive_key_ref(key_ref_t keyring_ref,
						   const struct key *key);
struct key *rust_helper_key_lifecycle_key_ref_key(key_ref_t key_ref);
bool rust_helper_key_lifecycle_key_ref_is_error(key_ref_t key_ref);
key_ref_t rust_helper_key_lifecycle_key_ref_from_error(long error);

int rust_helper_key_lifecycle_link_lock(
	struct key *keyring, const struct keyring_index_key *index_key);
int rust_helper_key_lifecycle_link_begin(
	struct key *keyring, const struct keyring_index_key *index_key,
	struct assoc_array_edit **edit);
void rust_helper_key_lifecycle_link(struct key *keyring, struct key *key,
				    struct assoc_array_edit **edit);
void rust_helper_key_lifecycle_link_end(
	struct key *keyring, const struct keyring_index_key *index_key,
	struct assoc_array_edit *edit);
bool rust_helper_key_lifecycle_has_restriction(const struct key *keyring);
bool rust_helper_key_lifecycle_restriction_has_check(const struct key *keyring);
int rust_helper_key_lifecycle_check_restriction(
	struct key *keyring, const struct key_type *type,
	const union key_payload *payload);
key_ref_t rust_helper_key_lifecycle_find_key_to_update(
	key_ref_t keyring_ref, const struct keyring_index_key *index_key);
int rust_helper_key_lifecycle_key_permission(key_ref_t key_ref,
					     enum key_need_perm need_perm);
struct key_type *rust_helper_key_lifecycle_type_lookup(const char *type);
void rust_helper_key_lifecycle_type_put(struct key_type *type);
int rust_helper_key_lifecycle_wait_for_construction(struct key *key,
						    bool interruptible);
int rust_helper_key_lifecycle_security_post(struct key *keyring,
					    struct key *key,
					    const void *payload, size_t plen,
					    unsigned long flags, bool update);
struct key *rust_helper_key_lifecycle_alloc_current(struct key_type *type,
						    const char *description,
						    key_perm_t perm,
						    unsigned long flags);
void rust_helper_key_lifecycle_notify(struct key *key, unsigned int subtype,
				      unsigned int aux);

time64_t rust_helper_key_lifecycle_now(void);
void rust_helper_key_lifecycle_set_expiry(struct key *key, time64_t expiry);
time64_t rust_helper_key_lifecycle_revoked_at(const struct key *key);
void rust_helper_key_lifecycle_set_revoked_at(struct key *key, time64_t value);
unsigned int rust_helper_key_lifecycle_gc_delay(void);
void rust_helper_key_lifecycle_schedule_gc(time64_t gc_at);
void rust_helper_key_lifecycle_schedule_gc_links(void);
void rust_helper_key_lifecycle_remove_watchers(struct key *key);
void rust_helper_key_lifecycle_security_free(struct key *key);
bool rust_helper_key_lifecycle_key_put_tag(struct key *key);
void rust_helper_key_lifecycle_free_description(struct key *key);
void rust_helper_key_lifecycle_zero_and_free(struct key *key);
bool rust_helper_key_lifecycle_graveyard_empty(const struct list_head *keys);
struct key *
rust_helper_key_lifecycle_graveyard_first(const struct list_head *keys);
void rust_helper_key_lifecycle_graveyard_remove(struct key *key);

#ifdef CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST

#define KEY_LIFECYCLE_TEST_PAYLOAD_ENTRY 0
#define KEY_LIFECYCLE_TEST_PAYLOAD_QUOTA 1
#define KEY_LIFECYCLE_TEST_INSTANTIATE_ENTRY 2
#define KEY_LIFECYCLE_TEST_INSTANTIATE_PREPARSE 3
#define KEY_LIFECYCLE_TEST_INSTANTIATE_LINKED 4
#define KEY_LIFECYCLE_TEST_REJECT_ENTRY 5
#define KEY_LIFECYCLE_TEST_REJECT_CONSTRUCT 6
#define KEY_LIFECYCLE_TEST_PUT_ENTRY 7
#define KEY_LIFECYCLE_TEST_LOOKUP_ENTRY 8
#define KEY_LIFECYCLE_TEST_LOOKUP_ACQUIRE 9
#define KEY_LIFECYCLE_TEST_SET_TIMEOUT_ENTRY 10
#define KEY_LIFECYCLE_TEST_CREATE_UPDATE_ENTRY 11
#define KEY_LIFECYCLE_TEST_CREATE_ENTRY 12
#define KEY_LIFECYCLE_TEST_CREATE_INDEX 13
#define KEY_LIFECYCLE_TEST_CREATE_LINK 14
#define KEY_LIFECYCLE_TEST_CREATE_ALLOC 15
#define KEY_LIFECYCLE_TEST_UPDATE_ENTRY 16
#define KEY_LIFECYCLE_TEST_UPDATE_CALLBACK 17
#define KEY_LIFECYCLE_TEST_REVOKE_ENTRY 18
#define KEY_LIFECYCLE_TEST_INVALIDATE_ENTRY 19
#define KEY_LIFECYCLE_TEST_GENERIC_ENTRY 20
#define KEY_LIFECYCLE_TEST_GENERIC_COMMIT 21
#define KEY_LIFECYCLE_TEST_GC_ENTRY 22
#define KEY_LIFECYCLE_TEST_STAGE_COUNT 23

void rust_key_lifecycle_test_reset(void);
u32 rust_key_lifecycle_test_count(u32 stage);
u32 rust_key_lifecycle_test_failure_count(void);
void rust_key_lifecycle_test_fail_next(u32 stage);
int rust_key_lifecycle_test_simulate_failure(u32 stage);

#endif /* CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_KEY_LIFECYCLE_STATE */

#endif /* _LINUX_KEY_LIFECYCLE_STATE_RUST_H */
