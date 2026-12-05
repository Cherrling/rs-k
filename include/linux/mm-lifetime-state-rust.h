/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MM_LIFETIME_STATE_RUST_H
#define _LINUX_MM_LIFETIME_STATE_RUST_H

#include <linux/types.h>

struct mm_struct;

#ifdef CONFIG_RUST_MM_LIFETIME_STATE

bool mm_flags_test(int flag, const struct mm_struct *mm);
bool mm_flags_test_and_set(int flag, struct mm_struct *mm);
bool mm_flags_test_and_clear(int flag, struct mm_struct *mm);
void mm_flags_set(int flag, struct mm_struct *mm);
void mm_flags_clear(int flag, struct mm_struct *mm);
void mm_flags_clear_all(struct mm_struct *mm);

#endif /* CONFIG_RUST_MM_LIFETIME_STATE */

#endif /* _LINUX_MM_LIFETIME_STATE_RUST_H */
