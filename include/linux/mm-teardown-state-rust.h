/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MM_TEARDOWN_STATE_RUST_H
#define _LINUX_MM_TEARDOWN_STATE_RUST_H

#include <linux/types.h>

struct mm_struct;

void __mmput(struct mm_struct *mm);

#ifdef CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST

#define RUST_MM_TEARDOWN_STATE_STAGE_ENTRY 1
#define RUST_MM_TEARDOWN_STATE_STAGE_COMPLETE 2

void rust_mm_teardown_state_test_reset(void);
void rust_mm_teardown_state_test_fail_next(u32 stage);
u32 rust_mm_teardown_state_test_failures(void);
u32 rust_mm_teardown_state_test_count(u32 stage);

#endif /* CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST */

#endif /* _LINUX_MM_TEARDOWN_STATE_RUST_H */
