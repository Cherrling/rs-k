/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust signal queue state.
 */

#ifndef _LINUX_SIGNAL_QUEUE_STATE_RUST_H
#define _LINUX_SIGNAL_QUEUE_STATE_RUST_H

#include <linux/signal_types.h>
#include <linux/types.h>

#define RUST_SIGNAL_QUEUE_TEST_FAIL_INIT_PENDING 1

#ifdef CONFIG_RUST_SIGNAL_QUEUE_STATE

#ifndef MODULE

#ifndef __HAVE_ARCH_SIG_BITOPS
void sigaddset(sigset_t *set, int sig);
void sigdelset(sigset_t *set, int sig);
int sigismember(sigset_t *set, int sig);
#endif

#ifndef __HAVE_ARCH_SIG_SETOPS
int sigisemptyset(sigset_t *set);
void sigemptyset(sigset_t *set);
void sigfillset(sigset_t *set);
#endif

void init_sigpending(struct sigpending *pending);
int valid_signal(unsigned long sig);

#endif /* !MODULE */

void rust_helper_signal_queue_state_init_list(struct sigpending *pending);

#ifdef CONFIG_SIGNAL_QUEUE_STATE_KUNIT_TEST

bool rust_helper_signal_queue_state_test_failure(unsigned int stage);
void rust_signal_queue_state_test_fail_next(unsigned int stage);
void rust_signal_queue_state_test_reset(void);
unsigned int rust_signal_queue_state_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_SIGNAL_QUEUE_STATE */

#endif /* _LINUX_SIGNAL_QUEUE_STATE_RUST_H */
