/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_CLOCK_NOTIFIER_STATE_RUST_H
#define _LINUX_CLOCK_NOTIFIER_STATE_RUST_H

#include <linux/types.h>

struct clk;
struct clk_core;
struct clk_notifier;
struct device;
struct notifier_block;

#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE

int __clk_notify(struct clk_core *core, unsigned long msg,
		 unsigned long old_rate, unsigned long new_rate);

void rust_helper_clock_notifier_lock(void);
void rust_helper_clock_notifier_unlock(void);
struct clk_notifier *rust_helper_clock_notifier_list_first(void);
struct clk_notifier *
rust_helper_clock_notifier_list_next(struct clk_notifier *notifier);
void rust_helper_clock_notifier_list_add(struct clk_notifier *notifier);
void rust_helper_clock_notifier_list_del(struct clk_notifier *notifier);
void *rust_helper_clock_notifier_alloc(size_t size);
void rust_helper_clock_notifier_free(void *ptr);
void rust_helper_clock_notifier_init_head(struct clk_notifier *notifier);
int rust_helper_clock_notifier_register_chain(struct clk_notifier *notifier,
					      struct notifier_block *nb);
int rust_helper_clock_notifier_unregister_chain(struct clk_notifier *notifier,
						struct notifier_block *nb);
int rust_helper_clock_notifier_call_chain(struct clk_notifier *notifier,
					  unsigned long msg, void *data);
bool rust_helper_clock_notifier_head_empty(struct clk_notifier *notifier);
void rust_helper_clock_notifier_cleanup_head(struct clk_notifier *notifier);
bool rust_helper_clock_notifier_core_matches(struct clk_notifier *notifier,
					     struct clk_core *core);
unsigned int rust_helper_clock_notifier_count(struct clk *clk);
void rust_helper_clock_notifier_count_inc(struct clk *clk);
void rust_helper_clock_notifier_count_dec(struct clk *clk);
void *rust_helper_clock_notifier_devres_alloc(void);
void rust_helper_clock_notifier_devres_set(void *res, struct clk *clk,
					   struct notifier_block *nb);
void rust_helper_clock_notifier_devres_add(struct device *dev, void *res);
void rust_helper_clock_notifier_devres_free(void *res);

#endif /* CONFIG_RUST_CLOCK_NOTIFIER_STATE */

#ifdef CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST

#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_ENTRY 0
#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_MATCH 1
#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_ALLOC 2
#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_LINK 3
#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_CHAIN 4
#define RUST_CLOCK_NOTIFIER_STAGE_REGISTER_PUBLISHED 5
#define RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_ENTRY 6
#define RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_MATCH 7
#define RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_CHAIN 8
#define RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_FINAL 9
#define RUST_CLOCK_NOTIFIER_STAGE_DEVM_ENTRY 10
#define RUST_CLOCK_NOTIFIER_STAGE_DEVM_ALLOC 11
#define RUST_CLOCK_NOTIFIER_STAGE_DEVM_REGISTER 12
#define RUST_CLOCK_NOTIFIER_STAGE_DEVM_PUBLISHED 13
#define RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_ENTRY 14
#define RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_MATCH 15
#define RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_CALL 16

#define RUST_CLOCK_NOTIFIER_FAIL_REGISTER_ALLOC 0
#define RUST_CLOCK_NOTIFIER_FAIL_REGISTER_CHAIN 1
#define RUST_CLOCK_NOTIFIER_FAIL_UNREGISTER_CHAIN 2
#define RUST_CLOCK_NOTIFIER_FAIL_DEVM_ALLOC 3

void rust_clock_notifier_test_reset(void);
u32 rust_clock_notifier_test_count(u32 stage);
u32 rust_clock_notifier_test_failure_count(void);
void rust_clock_notifier_test_fail_next(u32 failure);
u32 rust_clock_notifier_test_notifier_count(struct clk *clk);

#endif /* CONFIG_CLOCK_NOTIFIER_STATE_KUNIT_TEST */

#endif /* _LINUX_CLOCK_NOTIFIER_STATE_RUST_H */
