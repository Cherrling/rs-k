/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CAPABILITY_TRANSITION_STATE_RUST_H
#define _LINUX_CAPABILITY_TRANSITION_STATE_RUST_H

#include <linux/capability.h>

struct cred;
struct file;
struct linux_binprm;

struct rust_capability_state {
	u64 effective;
	u64 permitted;
	u64 inheritable;
	u64 ambient;
	u64 bset;
	u32 securebits;
};

struct rust_capability_ids {
	u32 uid;
	u32 euid;
	u32 suid;
	u32 fsuid;
	u32 gid;
	u32 egid;
	u32 sgid;
	u32 fsgid;
};

struct rust_capability_file_caps {
	u32 magic_etc;
	u64 permitted;
	u64 inheritable;
};

#ifdef CONFIG_RUST_CAPABILITY_TRANSITION_STATE

void rust_helper_capability_state(const struct cred *cred,
				  struct rust_capability_state *state);
void rust_helper_capability_ids(const struct cred *cred,
				struct rust_capability_ids *ids);
void rust_helper_capability_set_sets(struct cred *cred, u64 effective,
				     u64 permitted, u64 inheritable,
				     u64 ambient);
void rust_helper_capability_set_bset(struct cred *cred, u64 bset);
void rust_helper_capability_set_securebits(struct cred *cred, u32 securebits);
void rust_helper_capability_set_ids(struct cred *cred,
				    const struct rust_capability_ids *ids);

u64 rust_helper_capability_value(const kernel_cap_t *cap);
u32 rust_helper_capability_root_uid(const struct cred *cred);
bool rust_helper_capability_in_group(u32 kgid);
bool rust_helper_capability_current_has_setpcap(void);
bool rust_helper_capability_ptracer_capable(const struct cred *cred);
bool rust_helper_capability_ns_capable_setuid(const struct cred *cred);

const struct cred *rust_helper_capability_current_cred(void);
struct cred *rust_helper_capability_prepare_creds(void);
int rust_helper_capability_commit_creds(struct cred *cred);
void rust_helper_capability_abort_creds(struct cred *cred);

int rust_helper_capability_file_caps(const struct linux_binprm *bprm,
				     const struct file *file,
				     struct rust_capability_file_caps *caps);
struct cred *rust_helper_capability_bprm_cred(const struct linux_binprm *bprm);
int rust_helper_capability_bprm_unsafe(const struct linux_binprm *bprm);
void rust_helper_capability_bprm_set_per_clear(struct linux_binprm *bprm);
void rust_helper_capability_bprm_set_secureexec(struct linux_binprm *bprm,
						bool secureexec);
void rust_helper_capability_warn_mixed(const struct linux_binprm *bprm);
int rust_helper_capability_audit(struct linux_binprm *bprm,
				 const struct cred *new,
				 const struct cred *old);
void rust_helper_capability_warn_invariant(void);

#ifdef CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST
#define RUST_CAPABILITY_TEST_CAPSET_ENTRY 0
#define RUST_CAPABILITY_TEST_CAPSET_CAPPED 1
#define RUST_CAPABILITY_TEST_CAPSET_INHERITABLE_PERMITTED 2
#define RUST_CAPABILITY_TEST_CAPSET_INHERITABLE_BOUND 3
#define RUST_CAPABILITY_TEST_CAPSET_PERMITTED 4
#define RUST_CAPABILITY_TEST_CAPSET_EFFECTIVE 5
#define RUST_CAPABILITY_TEST_CAPSET_AMBIENT 6
#define RUST_CAPABILITY_TEST_CAPSET_INVARIANT 7
#define RUST_CAPABILITY_TEST_FIX_SETUID_ENTRY 8
#define RUST_CAPABILITY_TEST_FIX_SETUID_UID 9
#define RUST_CAPABILITY_TEST_FIX_SETUID_FSUID 10
#define RUST_CAPABILITY_TEST_PRCTL_ENTRY 11
#define RUST_CAPABILITY_TEST_PRCTL_BOUNDING 12
#define RUST_CAPABILITY_TEST_PRCTL_SECUREBITS 13
#define RUST_CAPABILITY_TEST_PRCTL_KEEPCAPS 14
#define RUST_CAPABILITY_TEST_PRCTL_AMBIENT 15
#define RUST_CAPABILITY_TEST_BPRM_ENTRY 16
#define RUST_CAPABILITY_TEST_BPRM_OLD_INVARIANT 17
#define RUST_CAPABILITY_TEST_BPRM_FILE_CAPS 18
#define RUST_CAPABILITY_TEST_BPRM_ROOT 19
#define RUST_CAPABILITY_TEST_BPRM_PERSONALITY 20
#define RUST_CAPABILITY_TEST_BPRM_IDS 21
#define RUST_CAPABILITY_TEST_BPRM_PTRACE 22
#define RUST_CAPABILITY_TEST_BPRM_AMBIENT 23
#define RUST_CAPABILITY_TEST_BPRM_PERMITTED 24
#define RUST_CAPABILITY_TEST_BPRM_EFFECTIVE 25
#define RUST_CAPABILITY_TEST_BPRM_NEW_INVARIANT 26
#define RUST_CAPABILITY_TEST_BPRM_AUDIT 27
#define RUST_CAPABILITY_TEST_BPRM_SECUREBITS 28
#define RUST_CAPABILITY_TEST_BPRM_FINAL_INVARIANT 29
#define RUST_CAPABILITY_TEST_BPRM_SECUREEXEC 30
#define RUST_CAPABILITY_TEST_STAGE_COUNT 31

void rust_capability_test_reset(void);
u32 rust_capability_test_count(u32 stage);
u32 rust_capability_test_failure_count(void);
void rust_capability_test_fail_next(u32 stage);
int rust_capability_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_CAPABILITY_TRANSITION_STATE */

#endif /* _LINUX_CAPABILITY_TRANSITION_STATE_RUST_H */
