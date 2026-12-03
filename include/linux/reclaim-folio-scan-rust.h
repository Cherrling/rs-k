/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_RECLAIM_FOLIO_SCAN_RUST_H
#define _LINUX_RECLAIM_FOLIO_SCAN_RUST_H

#include <linux/mm_types.h>
#include <linux/swap.h>
#include <linux/types.h>

struct folio;
struct lruvec;
struct scan_control;

#define RUST_RECLAIM_SCAN_MAX_SKIPPED		32768UL

#define RUST_RECLAIM_SCAN_TEST_TAIL		0
#define RUST_RECLAIM_SCAN_TEST_ZONE_SKIP	1
#define RUST_RECLAIM_SCAN_TEST_SCAN		2
#define RUST_RECLAIM_SCAN_TEST_LRU_SKIP	3
#define RUST_RECLAIM_SCAN_TEST_MAPPED_SKIP	4
#define RUST_RECLAIM_SCAN_TEST_TRY_GET		5
#define RUST_RECLAIM_SCAN_TEST_CLEAR_LRU	6
#define RUST_RECLAIM_SCAN_TEST_TAKEN		7
#define RUST_RECLAIM_SCAN_TEST_RESPLICE		8
#define RUST_RECLAIM_SCAN_TEST_TRACE		9
#define RUST_RECLAIM_SCAN_TEST_UPDATE		10
#define RUST_RECLAIM_SCAN_TEST_STAGE_COUNT	11

#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN
unsigned long isolate_lru_folios(unsigned long nr_to_scan,
		struct lruvec *lruvec, struct list_head *dst,
		unsigned long *nr_scanned, struct scan_control *sc,
		enum lru_list lru);
#endif

#ifdef CONFIG_RUST_RECLAIM_FOLIO_SCAN

struct list_head *rust_helper_reclaim_scan_lru_head(struct lruvec *lruvec,
						    enum lru_list lru);
struct folio *rust_helper_reclaim_scan_tail(struct list_head *head);
struct list_head *rust_helper_reclaim_scan_folio_lru(struct folio *folio);
void rust_helper_reclaim_scan_list_init(struct list_head *list);
bool rust_helper_reclaim_scan_list_empty(struct list_head *list);
void rust_helper_reclaim_scan_list_move(struct list_head *list,
					struct list_head *head);
void rust_helper_reclaim_scan_list_splice(struct list_head *list,
					  struct list_head *head);
void rust_helper_reclaim_scan_prefetch(struct folio *folio,
				       struct list_head *src);

unsigned long rust_helper_reclaim_scan_nr_pages(struct folio *folio);
int rust_helper_reclaim_scan_zonenum(struct folio *folio);
bool rust_helper_reclaim_scan_test_lru(struct folio *folio);
bool rust_helper_reclaim_scan_mapped(struct folio *folio);
bool rust_helper_reclaim_scan_try_get(struct folio *folio);
bool rust_helper_reclaim_scan_test_clear_lru(struct folio *folio);
void rust_helper_reclaim_scan_put(struct folio *folio);

bool rust_helper_reclaim_scan_may_unmap(struct scan_control *sc);
int rust_helper_reclaim_scan_reclaim_idx(struct scan_control *sc);
void rust_helper_reclaim_scan_update_lru_sizes(struct lruvec *lruvec,
		enum lru_list lru, unsigned long *nr_zone_taken);
void rust_helper_reclaim_scan_count_skip(int zid, unsigned long pages);
void rust_helper_reclaim_scan_trace(struct scan_control *sc, int lru,
		unsigned long nr_to_scan, unsigned long total_scan,
		unsigned long skipped, unsigned long nr_taken);

#ifdef CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST
int rust_helper_reclaim_scan_test_failure(unsigned int stage);
void rust_helper_reclaim_scan_test_fail_next(unsigned int stage);
void rust_helper_reclaim_scan_test_reset(void);
int rust_reclaim_scan_test_count(unsigned int stage);
int rust_reclaim_scan_test_failure_count(void);
void rust_reclaim_folio_scan_test_reset(void);
#endif

#endif /* CONFIG_RUST_RECLAIM_FOLIO_SCAN */

#ifdef CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST
unsigned long rust_reclaim_scan_test_isolate(struct folio *folio,
					     unsigned long nr_to_scan,
					     bool may_unmap, int reclaim_idx,
					     struct list_head *dst,
					     unsigned long *nr_scanned);
bool rust_reclaim_folio_scan_test_isolate_one(struct folio *folio);
void rust_reclaim_folio_scan_test_putback(struct folio *folio);
#endif

#endif /* _LINUX_RECLAIM_FOLIO_SCAN_RUST_H */
