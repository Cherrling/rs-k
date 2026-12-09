/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_KEYRING_LINK_STATE_RUST_H
#define _LINUX_KEYRING_LINK_STATE_RUST_H

#include <linux/key.h>
#include <linux/keyctl.h>

struct rust_keyring_lookup {
	key_ref_t key_ref;
	struct key *key;
	long error;
};

long keyctl_keyring_clear(key_serial_t ringid);
long keyctl_keyring_link(key_serial_t id, key_serial_t ringid);
long keyctl_keyring_move(key_serial_t id, key_serial_t from_ringid,
			 key_serial_t to_ringid, unsigned int flags);
long keyctl_keyring_unlink(key_serial_t id, key_serial_t ringid);

#ifdef CONFIG_RUST_KEYRING_LINK_STATE

#define RUST_KEYCTL_MOVE_EXCL KEYCTL_MOVE_EXCL

void rust_helper_keyring_lookup(key_serial_t id, unsigned long flags,
				enum key_need_perm need_perm,
				struct rust_keyring_lookup *lookup);
void rust_helper_keyring_ref_put(key_ref_t key_ref);
bool rust_helper_keyring_is_keep(const struct key *key);
bool rust_helper_keyring_both_keep(const struct key *first,
				   const struct key *second);
bool rust_helper_keyring_capable_sys_admin(void);
bool rust_helper_keyring_root_can_clear(const struct key *key);

#ifdef CONFIG_KEYRING_LINK_STATE_KUNIT_TEST
#define RUST_KEYRING_TEST_CLEAR_ENTRY 0
#define RUST_KEYRING_TEST_CLEAR_LOOKUP 1
#define RUST_KEYRING_TEST_CLEAR_OVERRIDE 2
#define RUST_KEYRING_TEST_CLEAR_KEEP 3
#define RUST_KEYRING_TEST_CLEAR_COMMIT 4
#define RUST_KEYRING_TEST_CLEAR_CLEANUP 5
#define RUST_KEYRING_TEST_LINK_ENTRY 6
#define RUST_KEYRING_TEST_LINK_RING_LOOKUP 7
#define RUST_KEYRING_TEST_LINK_KEY_LOOKUP 8
#define RUST_KEYRING_TEST_LINK_COMMIT 9
#define RUST_KEYRING_TEST_LINK_CLEANUP 10
#define RUST_KEYRING_TEST_UNLINK_ENTRY 11
#define RUST_KEYRING_TEST_UNLINK_RING_LOOKUP 12
#define RUST_KEYRING_TEST_UNLINK_KEY_LOOKUP 13
#define RUST_KEYRING_TEST_UNLINK_KEEP 14
#define RUST_KEYRING_TEST_UNLINK_COMMIT 15
#define RUST_KEYRING_TEST_UNLINK_CLEANUP 16
#define RUST_KEYRING_TEST_MOVE_ENTRY 17
#define RUST_KEYRING_TEST_MOVE_FLAGS 18
#define RUST_KEYRING_TEST_MOVE_KEY_LOOKUP 19
#define RUST_KEYRING_TEST_MOVE_FROM_LOOKUP 20
#define RUST_KEYRING_TEST_MOVE_TO_LOOKUP 21
#define RUST_KEYRING_TEST_MOVE_COMMIT 22
#define RUST_KEYRING_TEST_MOVE_CLEANUP 23
#define RUST_KEYRING_TEST_STAGE_COUNT 24

void rust_keyring_test_reset(void);
u32 rust_keyring_test_count(u32 stage);
u32 rust_keyring_test_failure_count(void);
void rust_keyring_test_fail_next(u32 stage);
int rust_keyring_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_KEYRING_LINK_STATE */

#endif /* _LINUX_KEYRING_LINK_STATE_RUST_H */
