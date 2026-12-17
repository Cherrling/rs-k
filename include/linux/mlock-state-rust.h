/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MLOCK_STATE_RUST_H
#define _LINUX_MLOCK_STATE_RUST_H

#include <linux/capability.h>
#include <linux/folio_batch.h>
#include <linux/mm_types.h>
#include <linux/sched/user.h>
#include <linux/types.h>

struct folio;
struct lruvec;
struct ucounts;

#ifdef CONFIG_RUST_MLOCK_STATE

enum {
	RUST_MLOCK_ENTRY_CAN_DO = 1,
	RUST_MLOCK_ENTRY_DRAIN_LOCAL = 2,
	RUST_MLOCK_ENTRY_DRAIN_REMOTE = 3,
	RUST_MLOCK_ENTRY_NEED_DRAIN = 4,
	RUST_MLOCK_ENTRY_MLOCK_FOLIO = 5,
	RUST_MLOCK_ENTRY_MLOCK_NEW_FOLIO = 6,
	RUST_MLOCK_ENTRY_MUNLOCK_FOLIO = 7,
	RUST_MLOCK_ENTRY_USER_LOCK = 8,
	RUST_MLOCK_ENTRY_USER_UNLOCK = 9,
	RUST_MLOCK_STAGE_ENTRY = 0,
	RUST_MLOCK_STAGE_PROGRESS = 1,
	RUST_MLOCK_STAGE_ROLLBACK = 2,
	RUST_MLOCK_STAGE_COMPLETE = 3,
};

bool can_do_mlock(void);
void mlock_drain_local(void);
void mlock_drain_remote(int cpu);
bool need_mlock_drain(int cpu);
void mlock_folio(struct folio *folio);
void mlock_new_folio(struct folio *folio);
void munlock_folio(struct folio *folio);
int user_shm_lock(size_t size, struct ucounts *ucounts);
void user_shm_unlock(size_t size, struct ucounts *ucounts);

unsigned long rust_helper_mlock_memlock_limit(void);
bool rust_helper_mlock_limit_is_unlimited(unsigned long limit);
bool rust_helper_mlock_capable_ipc_lock(void);
bool rust_helper_mlock_long_is_max(long value);
unsigned long rust_helper_mlock_page_size(void);
unsigned int rust_helper_mlock_page_shift(void);

void rust_helper_mlock_local_lock(void);
void rust_helper_mlock_local_unlock(void);
struct folio_batch *rust_helper_mlock_this_batch(void);
struct folio_batch *rust_helper_mlock_remote_batch(int cpu);
unsigned int rust_helper_mlock_batch_count(const struct folio_batch *fbatch);
bool rust_helper_mlock_batch_add(struct folio_batch *fbatch,
				 struct folio *tagged);
struct folio *rust_helper_mlock_batch_get(const struct folio_batch *fbatch,
					  unsigned int index);
void rust_helper_mlock_batch_replace(struct folio_batch *fbatch,
				     unsigned int index, struct folio *folio);
void rust_helper_mlock_batch_put(struct folio_batch *fbatch);
bool rust_helper_mlock_may_be_lru_cached(const struct folio *folio);
bool rust_helper_mlock_lru_cache_disabled(void);

bool rust_helper_mlock_test_clear_lru(struct folio *folio);
struct lruvec *rust_helper_mlock_relock_lru(struct folio *folio,
					    struct lruvec *lruvec);
bool rust_helper_mlock_evictable(struct folio *folio);
bool rust_helper_mlock_unevictable(const struct folio *folio);
void rust_helper_mlock_set_unevictable(struct folio *folio);
void rust_helper_mlock_clear_unevictable(struct folio *folio);
bool rust_helper_mlock_mlocked(const struct folio *folio);
void rust_helper_mlock_set_mlocked(struct folio *folio);
bool rust_helper_mlock_test_set_mlocked(struct folio *folio);
bool rust_helper_mlock_test_clear_mlocked(struct folio *folio);
int rust_helper_mlock_count(const struct folio *folio);
void rust_helper_mlock_set_count(struct folio *folio, int count);
void rust_helper_mlock_inc_count(struct folio *folio);
void rust_helper_mlock_clear_active(struct folio *folio);
void rust_helper_mlock_set_lru(struct folio *folio);
unsigned long rust_helper_mlock_nr_pages(const struct folio *folio);
void rust_helper_mlock_folio_get(struct folio *folio);
void rust_helper_mlock_lruvec_del(struct lruvec *lruvec, struct folio *folio);
void rust_helper_mlock_lruvec_add(struct lruvec *lruvec, struct folio *folio);
void rust_helper_mlock_lruvec_unlock_irq(struct lruvec *lruvec);
void rust_helper_mlock_zone_stat(struct folio *folio, long delta);
void rust_helper_mlock_count_rescued(unsigned long nr_pages);
void rust_helper_mlock_count_pulled(unsigned long nr_pages);
void rust_helper_mlock_count_mlocked(unsigned long nr_pages);
void rust_helper_mlock_count_munlocked(unsigned long nr_pages);
void rust_helper_mlock_count_stranded(unsigned long nr_pages);
void rust_helper_mlock_warn_online(int cpu);
void rust_helper_mlock_bug_on_new_lru(struct folio *folio);

void rust_helper_mlock_shm_lock(void);
void rust_helper_mlock_shm_unlock(void);
long rust_helper_mlock_ucounts_inc(struct ucounts *ucounts, long count);
void rust_helper_mlock_ucounts_dec(struct ucounts *ucounts, long count);
bool rust_helper_mlock_ucounts_get(struct ucounts *ucounts);
void rust_helper_mlock_ucounts_put(struct ucounts *ucounts);

#ifdef CONFIG_MLOCK_STATE_KUNIT_TEST

void rust_mlock_state_test_reset(void);
void rust_mlock_state_test_schedule_bypass(u32 count);
void rust_mlock_state_test_fail_next(u32 entry);
void rust_mlock_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_mlock_state_test_failures(void);
u32 rust_mlock_state_test_count(u32 entry, u32 stage);
s64 rust_mlock_state_test_run(u32 entry);
bool rust_mlock_state_test_policy(void);
bool rust_mlock_state_test_state_clear(void);

#endif /* CONFIG_MLOCK_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_MLOCK_STATE */

#endif /* _LINUX_MLOCK_STATE_RUST_H */
