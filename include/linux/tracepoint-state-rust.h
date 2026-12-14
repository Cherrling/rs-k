/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TRACEPOINT_STATE_RUST_H
#define _LINUX_TRACEPOINT_STATE_RUST_H

#include <linux/tracepoint.h>

#ifdef CONFIG_RUST_TRACEPOINT_STATE

#define RUST_TP_TRANSITION_SYNC_1_0_1 0
#define RUST_TP_TRANSITION_SYNC_N_2_1 1

void rust_helper_tracepoint_state_mutex_lock(void);
void rust_helper_tracepoint_state_mutex_unlock(void);
bool rust_helper_tracepoint_state_needs_reg(struct tracepoint *tp);
int rust_helper_tracepoint_state_reg(struct tracepoint *tp);
bool rust_helper_tracepoint_state_needs_unreg(struct tracepoint *tp);
void rust_helper_tracepoint_state_unreg(struct tracepoint *tp);
void rust_helper_tracepoint_state_rollback_reg(struct tracepoint *tp);
struct tracepoint_func *
rust_helper_tracepoint_state_get_funcs(struct tracepoint *tp);
void rust_helper_tracepoint_state_set_funcs(struct tracepoint *tp,
					    struct tracepoint_func *funcs);
struct tracepoint_func *
rust_helper_tracepoint_state_alloc_probes(unsigned int count);
void rust_helper_tracepoint_state_release_probes(struct tracepoint *tp,
						 struct tracepoint_func *old);
void *rust_helper_tracepoint_state_stub(void);
void rust_helper_tracepoint_state_set_stub(struct tracepoint_func *funcs,
					   unsigned int index);
void rust_helper_tracepoint_state_update_call(struct tracepoint *tp,
					      void *target);
void rust_helper_tracepoint_state_enable(struct tracepoint *tp);
void rust_helper_tracepoint_state_disable(struct tracepoint *tp);
void rust_helper_tracepoint_state_get_transition(unsigned int sync);
void rust_helper_tracepoint_state_sync_transition(unsigned int sync);
void rust_helper_tracepoint_state_warn(void);
tracepoint_ptr_t *rust_helper_tracepoint_state_iter_begin(void);
tracepoint_ptr_t *rust_helper_tracepoint_state_iter_end(void);
struct tracepoint *
rust_helper_tracepoint_state_iter_deref(tracepoint_ptr_t *iter);

#endif /* CONFIG_RUST_TRACEPOINT_STATE */

#ifdef CONFIG_TRACEPOINT_STATE_KUNIT_TEST

#define RUST_TRACEPOINT_TEST_FAIL_ADD_ALLOC 1
#define RUST_TRACEPOINT_TEST_FAIL_REMOVE_ALLOC 2

void rust_tracepoint_test_fail_next(unsigned int stage);
void rust_tracepoint_test_reset(void);
unsigned int rust_tracepoint_test_failure_count(void);

#endif /* CONFIG_TRACEPOINT_STATE_KUNIT_TEST */

#endif /* _LINUX_TRACEPOINT_STATE_RUST_H */
