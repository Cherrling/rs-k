/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust NAPI lifecycle.
 */

#ifndef _LINUX_NAPI_LIFECYCLE_RUST_H
#define _LINUX_NAPI_LIFECYCLE_RUST_H

#include <linux/netdevice.h>
#include <linux/types.h>

#define RUST_NAPI_TEST_FAIL_THREAD		1

#ifdef CONFIG_RUST_NAPI_LIFECYCLE

int __napi_poll(struct napi_struct *napi, bool *repoll);

void rust_helper_napi_assert_locked(const struct net_device *dev);
void rust_helper_napi_disable_context(const struct napi_struct *napi);
unsigned long rust_helper_napi_state_read(const struct napi_struct *napi);
bool rust_helper_napi_state_try_cmpxchg(struct napi_struct *napi,
					unsigned long *old,
					unsigned long new);
bool rust_helper_napi_test_and_set_bit(struct napi_struct *napi,
				       unsigned int bit);
bool rust_helper_napi_test_and_clear_bit(struct napi_struct *napi,
					 unsigned int bit);
void rust_helper_napi_set_bit(struct napi_struct *napi, unsigned int bit);
void rust_helper_napi_clear_bit(struct napi_struct *napi, unsigned int bit);
bool rust_helper_napi_test_bit(const struct napi_struct *napi,
			       unsigned int bit);

void rust_helper_napi_schedule_irq_save(struct napi_struct *napi);
void rust_helper_napi_schedule_irqoff(struct napi_struct *napi);
bool rust_helper_napi_gro_pending(const struct napi_struct *napi);
unsigned long
rust_helper_napi_gro_flush_timeout(const struct napi_struct *napi);
u32 rust_helper_napi_defer_hard_irqs(const struct napi_struct *napi);
void rust_helper_napi_gro_flush(struct napi_struct *napi, bool force);
bool rust_helper_napi_poll_list_empty(const struct napi_struct *napi);
void rust_helper_napi_poll_list_del(struct napi_struct *napi);
void rust_helper_napi_set_list_owner(struct napi_struct *napi, int owner);
void rust_helper_napi_timer_start(struct napi_struct *napi,
				  unsigned long timeout);

bool rust_helper_napi_warn_listed(struct napi_struct *napi);
void rust_helper_napi_init(struct napi_struct *napi, struct net_device *dev,
			   int (*poll)(struct napi_struct *, int), int weight);
void rust_helper_napi_warn_weight(const struct net_device *dev, int weight);
void rust_helper_napi_dev_list_add(struct net_device *dev,
				   struct napi_struct *napi);
void rust_helper_napi_set_defaults(struct napi_struct *napi);
void rust_helper_napi_get_frags_check(struct napi_struct *napi);
void rust_helper_napi_set_irq(struct napi_struct *napi, int irq);
bool rust_helper_napi_get_threaded_config(struct net_device *dev,
					  struct napi_struct *napi);
int rust_helper_napi_kthread_create(struct napi_struct *napi);
void rust_helper_napi_disable_threaded(struct net_device *dev);

void rust_helper_napi_sleep_disable_wait(void);
void rust_helper_napi_cancel_timer(struct napi_struct *napi);
bool rust_helper_napi_has_config(const struct napi_struct *napi);
void rust_helper_napi_save_config(struct napi_struct *napi);
void rust_helper_napi_hash_del(struct napi_struct *napi);
void rust_helper_napi_restore_config(struct napi_struct *napi);
void rust_helper_napi_hash_add(struct napi_struct *napi);
void rust_helper_napi_dev_lock(struct net_device *dev);
void rust_helper_napi_dev_unlock(struct net_device *dev);
void rust_helper_napi_assert_scheduled(unsigned long state);
void rust_helper_napi_warn_unscheduled(unsigned long state);
bool rust_helper_napi_dev_threaded_with_thread(const struct napi_struct *napi);

void rust_helper_napi_warn_missing_scheduled(const struct napi_struct *napi);
void rust_helper_napi_clear_notifier(struct napi_struct *napi);
void rust_helper_napi_clear_config(struct napi_struct *napi);
void rust_helper_napi_del_dev_list(struct napi_struct *napi);
void rust_helper_napi_free_frags(struct napi_struct *napi);
void rust_helper_napi_gro_cleanup(struct napi_struct *napi);
void rust_helper_napi_stop_thread(struct napi_struct *napi);

int rust_helper_napi_weight(const struct napi_struct *napi);
bool rust_helper_napi_scheduled(struct napi_struct *napi);
int rust_helper_napi_call_poll(struct napi_struct *napi);
void rust_helper_napi_warn_budget(const struct napi_struct *napi, int work,
				  int weight);
void rust_helper_napi_warn_rescheduled(const struct napi_struct *napi);

#ifdef CONFIG_NAPI_LIFECYCLE_KUNIT_TEST

bool rust_helper_napi_test_failure(unsigned int stage);
void rust_napi_test_fail_next(unsigned int stage);
void rust_napi_test_reset(void);
unsigned int rust_napi_test_failure_count(void);

#endif

#endif /* CONFIG_RUST_NAPI_LIFECYCLE */

#endif /* _LINUX_NAPI_LIFECYCLE_RUST_H */
