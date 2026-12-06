/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helper ABI for native Rust BIO request state.
 */

#ifndef _LINUX_BIO_REQUEST_STATE_RUST_H
#define _LINUX_BIO_REQUEST_STATE_RUST_H

#include <linux/types.h>

struct bio;
struct bio_list;

#define RUST_BIO_REQUEST_STATE_TEST_FAIL_FLAGGED 1
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_SET_FLAG 2
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_CLEAR_FLAG 3
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_HAS_DATA 4
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_GET 5
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD 6
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD_HEAD 7
#define RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_POP 8

#define RUST_BIO_REQUEST_STATE_TEST_EVENT_BARRIER 1
#define RUST_BIO_REQUEST_STATE_TEST_EVENT_COUNT_INC 2

#ifdef CONFIG_RUST_BIO_REQUEST_STATE

#ifndef MODULE

bool bio_flagged(const struct bio *bio, unsigned int bit);
void bio_set_flag(struct bio *bio, unsigned int bit);
void bio_clear_flag(struct bio *bio, unsigned int bit);
bool bio_has_data(struct bio *bio);
void bio_get(struct bio *bio);
void bio_list_add(struct bio_list *list, struct bio *bio);
void bio_list_add_head(struct bio_list *list, struct bio *bio);
struct bio *bio_list_pop(struct bio_list *list);

#endif /* !MODULE */

void rust_helper_bio_request_state_smp_mb_before_atomic(void);
void rust_helper_bio_request_state_count_inc(struct bio *bio);
void rust_helper_bio_event(unsigned int event);

#ifdef CONFIG_BIO_REQUEST_STATE_KUNIT_TEST

bool rust_helper_bio_request_state_test_failure(unsigned int stage);
void rust_bio_request_state_test_fail_next(unsigned int stage);
void rust_bio_request_state_test_reset(void);
unsigned int rust_bio_request_state_test_failure_count(void);
unsigned int rust_bio_request_state_test_event_count(void);
unsigned int rust_bio_request_state_test_event(unsigned int index);

#endif

#endif /* CONFIG_RUST_BIO_REQUEST_STATE */

#endif /* _LINUX_BIO_REQUEST_STATE_RUST_H */
