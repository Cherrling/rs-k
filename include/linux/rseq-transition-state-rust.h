/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_RSEQ_TRANSITION_STATE_RUST_H
#define _LINUX_RSEQ_TRANSITION_STATE_RUST_H

#include <linux/rseq.h>
#include <linux/types.h>

struct task_struct;

#ifdef CONFIG_RSEQ

long rseq_transition_operation(struct rseq __user *rseq, u32 rseq_len,
			       int flags, u32 sig);

#ifdef CONFIG_RUST_RSEQ_TRANSITION_STATE

struct rust_rseq_registration {
	struct rseq __user *usrptr;
	u32 len;
	u32 sig;
	u8 version;
};

long rseq_register(struct rseq __user *rseq, u32 rseq_len, int flags, u32 sig);
long rseq_unregister(struct rseq __user *rseq, u32 rseq_len, int flags,
		     u32 sig);
long rseq_reregister(struct rseq __user *rseq, u32 rseq_len, u32 sig);
bool rseq_length_valid(struct rseq __user *rseq, u32 rseq_len);

struct task_struct *rust_helper_rseq_current(void);
bool rust_helper_rseq_access_ok(const struct rseq __user *rseq, u32 rseq_len);
bool rust_helper_rseq_initialize_user(struct rseq __user *rseq,
				      u32 feature_flags, u8 version);
bool rust_helper_rseq_reset_ids(struct rseq __user *rseq);
void rust_helper_rseq_force_sigsegv(void);

void rust_helper_rseq_get_registration(struct rust_rseq_registration *reg);
void rust_helper_rseq_set_registration(const struct rust_rseq_registration *reg);
void rust_helper_rseq_set_version(struct task_struct *task, u8 version);
void rust_helper_rseq_reset(struct task_struct *task);
void rust_helper_rseq_force_update(void);

bool rust_helper_rseq_generic_irq_entry(void);
bool rust_helper_rseq_slice_extension_enabled(void);
void rust_helper_rseq_set_slice_enabled(struct task_struct *task, bool enabled);
unsigned int rust_helper_rseq_alloc_align(void);
unsigned int rust_helper_rseq_feature_size(void);

#ifdef CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST
#define RUST_RSEQ_TEST_DISPATCH 0
#define RUST_RSEQ_TEST_FLAGS 1
#define RUST_RSEQ_TEST_ACCESS 2
#define RUST_RSEQ_TEST_INITIALIZE 3
#define RUST_RSEQ_TEST_PUBLISH 4
#define RUST_RSEQ_TEST_LOOKUP 5
#define RUST_RSEQ_TEST_RESET_IDS 6
#define RUST_RSEQ_TEST_RESET 7
#define RUST_RSEQ_TEST_COMPLETE 8
#define RUST_RSEQ_TEST_STAGE_COUNT 9

void rust_rseq_transition_test_reset(void);
u32 rust_rseq_transition_test_count(u32 stage);
u32 rust_rseq_transition_test_failure_count(void);
void rust_rseq_transition_test_fail_next(u32 stage);
int rust_rseq_transition_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_RSEQ_TRANSITION_STATE */

#endif /* CONFIG_RSEQ */

#endif /* _LINUX_RSEQ_TRANSITION_STATE_RUST_H */
