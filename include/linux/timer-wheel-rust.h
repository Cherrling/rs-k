/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers for the native Rust timer wheel implementation.
 */

#ifndef _LINUX_TIMER_WHEEL_RUST_H
#define _LINUX_TIMER_WHEEL_RUST_H

#include <linux/types.h>
#include <linux/timer_types.h>

struct hlist_head;
struct hlist_node;
struct timer_base;

#ifdef CONFIG_RUST_TIMER_WHEEL

struct timer_wheel_lock {
	struct timer_base *base;
	unsigned long flags;
};

struct timer_wheel_hotplug_lock {
	struct timer_base *old_base;
	struct timer_base *new_base;
};

int __mod_timer(struct timer_list *timer, unsigned long expires,
		unsigned int options);
int __timer_delete(struct timer_list *timer, bool shutdown);
int __try_to_del_timer_sync(struct timer_list *timer, bool shutdown);
int __timer_delete_sync(struct timer_list *timer, bool shutdown);
void __run_timer_base(struct timer_base *base);

void rust_helper_timer_wheel_debug_assert_init(struct timer_list *timer);
struct hlist_node **
rust_helper_timer_wheel_entry_pprev(const struct timer_list *timer);
bool rust_helper_timer_wheel_warn_pending(void);
void rust_helper_timer_wheel_debug_init_on_stack(struct timer_list *timer);
void rust_helper_timer_wheel_init_common(struct timer_list *timer,
					 void (*func)(struct timer_list *),
					 unsigned int flags, const char *name,
					 struct lock_class_key *key);
void rust_helper_timer_wheel_debug_destroy_on_stack(struct timer_list *timer);

void rust_helper_timer_wheel_lock(struct timer_list *timer,
				  struct timer_wheel_lock *lock);
void rust_helper_timer_wheel_unlock(const struct timer_wheel_lock *lock);
void rust_helper_timer_wheel_switch_base(struct timer_wheel_lock *lock,
					 struct timer_base *new_base);

unsigned long rust_helper_timer_wheel_jiffies(void);
unsigned long rust_helper_timer_wheel_base_clk(const struct timer_base *base);
void rust_helper_timer_wheel_set_base_clk(struct timer_base *base,
					  unsigned long clk);
unsigned long
rust_helper_timer_wheel_base_next_expiry(const struct timer_base *base);
void rust_helper_timer_wheel_set_base_next_expiry(struct timer_base *base,
						  unsigned long next_expiry);
bool rust_helper_timer_wheel_base_recalc(const struct timer_base *base);
void rust_helper_timer_wheel_set_base_recalc(struct timer_base *base,
					     bool recalc);
bool rust_helper_timer_wheel_base_pending(const struct timer_base *base);
void rust_helper_timer_wheel_set_base_pending(struct timer_base *base,
					      bool pending);
int rust_helper_timer_wheel_base_cpu(const struct timer_base *base);
struct timer_list *
rust_helper_timer_wheel_base_running(const struct timer_base *base);
void rust_helper_timer_wheel_set_base_running(struct timer_base *base,
					      struct timer_list *timer);
struct timer_base *
rust_helper_timer_wheel_this_cpu_base(unsigned int timer_flags);
struct timer_base *rust_helper_timer_wheel_cpu_base(unsigned int timer_flags,
						    int cpu);
struct timer_base *rust_helper_timer_wheel_cpu_base_index(unsigned int cpu,
							  unsigned int index);
void rust_helper_timer_wheel_forward_warn(void);
void rust_helper_timer_wheel_debug_activate(struct timer_list *timer);

bool rust_helper_timer_wheel_bucket_singular(struct timer_base *base,
					     struct timer_list *timer,
					     unsigned int idx);
void rust_helper_timer_wheel_detach(struct timer_list *timer,
				    bool clear_pending);
void rust_helper_timer_wheel_link(struct timer_base *base,
				  struct timer_list *timer, unsigned int idx,
				  unsigned long bucket_expiry);
void rust_helper_timer_wheel_publish_first(struct timer_base *base,
					   struct timer_list *timer,
					   unsigned long bucket_expiry);
bool rust_helper_timer_wheel_clear_bucket(struct timer_base *base,
					  unsigned int idx);
void rust_helper_timer_wheel_move_bucket(struct timer_base *base,
					 unsigned int idx,
					 struct hlist_head *head);
unsigned long rust_helper_timer_wheel_next_bit(const struct timer_base *base,
					       unsigned long end,
					       unsigned long start);

void rust_helper_timer_wheel_run_lock(struct timer_base *base);
void rust_helper_timer_wheel_run_unlock(struct timer_base *base);
bool rust_helper_timer_wheel_expire_one(struct timer_base *base,
					struct hlist_head *head,
					unsigned long baseclk);
void rust_helper_timer_wheel_warn_empty(void);

void rust_helper_timer_wheel_sync_precheck(struct timer_list *timer);
void rust_helper_timer_wheel_wait_running(struct timer_list *timer);
void rust_helper_timer_wheel_cpu_relax(void);

void rust_helper_timer_wheel_reset_base(struct timer_base *base);
void rust_helper_timer_hp_begin(unsigned int cpu, int index,
				struct timer_wheel_hotplug_lock *lock);
void rust_helper_timer_hp_end(struct timer_wheel_hotplug_lock *lock);
bool rust_helper_timer_wheel_warn_old_running(struct timer_base *base);
void rust_helper_timer_wheel_migrate_bucket(struct timer_base *old_base,
					    struct timer_base *new_base,
					    unsigned int idx);

#ifdef CONFIG_KUNIT
unsigned int rust_timer_wheel_index(unsigned long expires, unsigned long clk,
				    unsigned long *bucket_expiry);
unsigned long rust_timer_wheel_round_jiffies(unsigned long j, int cpu,
					     bool force_up, unsigned long now);
bool rust_timer_wheel_same_bucket_select(unsigned long timer_expires,
					 unsigned long expires,
					 unsigned int options,
					 unsigned int old_idx,
					 unsigned int new_idx);
bool rust_timer_wheel_recalc_stop_select(unsigned int level, int pos,
					 unsigned long clk);
#endif

#endif /* CONFIG_RUST_TIMER_WHEEL */

#endif /* _LINUX_TIMER_WHEEL_RUST_H */
