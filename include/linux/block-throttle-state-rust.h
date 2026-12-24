/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Helpers for native Rust block-throttle state.
 */

#ifndef _LINUX_BLOCK_THROTTLE_STATE_RUST_H
#define _LINUX_BLOCK_THROTTLE_STATE_RUST_H

#include <linux/bio.h>
#include <linux/blkdev.h>
#include <linux/rcupdate.h>
#include <linux/timer.h>
#include <linux/types.h>
#include <linux/workqueue.h>

struct blkcg;
struct blkcg_gq;
struct blkg_policy_data;
struct blkg_rwstat;
struct blk_plug;
struct gendisk;
struct throtl_data;
struct throtl_grp;
struct throtl_qnode;
struct throtl_service_queue;

typedef void (*block_throttle_rcu_fn)(struct rcu_head *rcu);
typedef void (*block_throttle_timer_fn)(struct timer_list *timer);
typedef void (*block_throttle_walk_fn)(struct throtl_grp *tg, void *priv);

#ifdef CONFIG_RUST_BLOCK_THROTTLE_STATE

struct blkg_policy_data *throtl_pd_alloc(struct gendisk *disk,
					 struct blkcg *blkcg, gfp_t gfp);
void throtl_pd_init(struct blkg_policy_data *pd);
void throtl_pd_online(struct blkg_policy_data *pd);
void throtl_pd_offline(struct blkg_policy_data *pd);
void throtl_pd_free(struct blkg_policy_data *pd);
void tg_release(struct rcu_head *rcu);
void tg_update_carryover(struct throtl_grp *tg);
void tg_conf_updated(struct throtl_grp *tg, bool global);
int blk_throtl_init(struct gendisk *disk);
void throtl_pending_timer_fn(struct timer_list *t);
void blk_throtl_dispatch_work_fn(struct work_struct *work);

struct throtl_grp *rust_helper_block_throttle_alloc_group(gfp_t gfp, int node);
void rust_helper_block_throttle_free_group(struct throtl_grp *tg);
int rust_helper_block_throttle_rwstat_init(struct blkg_rwstat *stat, gfp_t gfp);
void rust_helper_block_throttle_rwstat_exit(struct blkg_rwstat *stat);
void rust_helper_block_throttle_service_queue_init(
	struct throtl_service_queue *sq, block_throttle_timer_fn timer_fn);
void rust_helper_block_throttle_qnode_init(struct throtl_qnode *qn,
					   struct throtl_grp *tg);
void rust_helper_block_throttle_rb_clear_node(struct throtl_grp *tg);

struct throtl_grp *
rust_helper_block_throttle_pd_to_tg(struct blkg_policy_data *pd);
struct throtl_grp *rust_helper_block_throttle_blkg_to_tg(struct blkcg_gq *blkg);
struct blkcg_gq *rust_helper_block_throttle_tg_to_blkg(struct throtl_grp *tg);
struct throtl_grp *
rust_helper_block_throttle_sq_to_tg(struct throtl_service_queue *sq);
struct throtl_data *
rust_helper_block_throttle_sq_to_td(struct throtl_service_queue *sq);
struct throtl_service_queue *
rust_helper_block_throttle_timer_to_sq(struct timer_list *timer);
struct throtl_data *
rust_helper_block_throttle_work_to_td(struct work_struct *work);
struct throtl_grp *rust_helper_block_throttle_rcu_to_tg(struct rcu_head *rcu);
bool rust_helper_block_throttle_dfl_enabled(void);
struct throtl_service_queue *
rust_helper_block_throttle_parent_service_queue(struct blkcg_gq *blkg);

struct throtl_data *rust_helper_block_throttle_alloc_data(int node);
void rust_helper_block_throttle_free_data(struct throtl_data *td);
void rust_helper_block_throttle_init_dispatch_work(struct throtl_data *td);
void rust_helper_block_throttle_cancel_dispatch_work(struct throtl_data *td);
void rust_helper_block_throttle_queue_dispatch_work(struct throtl_data *td);
unsigned int rust_helper_block_throttle_freeze_queue(struct request_queue *q);
void rust_helper_block_throttle_quiesce_queue(struct request_queue *q);
void rust_helper_block_throttle_unquiesce_queue(struct request_queue *q);
void rust_helper_block_throttle_unfreeze_queue(struct request_queue *q,
					       unsigned int memflags);
int rust_helper_block_throttle_activate_policy(struct gendisk *disk);
bool rust_helper_block_throttle_activated(struct request_queue *q);
void rust_helper_block_throttle_delete_pending_timer(
	struct throtl_service_queue *sq);
void rust_helper_block_throttle_mod_pending_timer(
	struct throtl_service_queue *sq, unsigned long expires);
void rust_helper_block_throttle_call_rcu(struct blkg_policy_data *pd,
					 block_throttle_rcu_fn callback);

void rust_helper_block_throttle_rb_insert_pending(
	struct throtl_grp *tg, struct throtl_service_queue *parent_sq);
struct throtl_grp *
rust_helper_block_throttle_rb_first_tg(struct throtl_service_queue *parent_sq);
void rust_helper_block_throttle_rb_erase_pending(
	struct throtl_grp *tg, struct throtl_service_queue *parent_sq);

void rust_helper_block_throttle_spin_lock_irq(struct request_queue *q);
void rust_helper_block_throttle_spin_unlock_irq(struct request_queue *q);
void rust_helper_block_throttle_rcu_read_lock(void);
void rust_helper_block_throttle_rcu_read_unlock(void);
void rust_helper_block_throttle_cpu_relax(void);
void rust_helper_block_throttle_walk_descendant_pre(struct blkcg_gq *root,
						    block_throttle_walk_fn fn,
						    void *priv);
void rust_helper_block_throttle_walk_descendant_post(struct blkcg_gq *root,
						     block_throttle_walk_fn fn,
						     void *priv);

bool rust_helper_block_throttle_list_empty(const struct list_head *list);
struct throtl_qnode *
rust_helper_block_throttle_list_first_qnode(const struct list_head *list);
void rust_helper_block_throttle_list_add_tail_qnode(struct list_head *list,
						    struct throtl_qnode *qn);
void rust_helper_block_throttle_list_del_init_qnode(struct throtl_qnode *qn);
void rust_helper_block_throttle_list_move_tail_qnode(struct throtl_qnode *qn,
						     struct list_head *list);
void rust_helper_block_throttle_bio_list_init(struct bio_list *list);
bool rust_helper_block_throttle_bio_list_empty(const struct bio_list *list);
struct bio *rust_helper_block_throttle_bio_list_peek(struct bio_list *list);
struct bio *rust_helper_block_throttle_bio_list_pop(struct bio_list *list);
void rust_helper_block_throttle_bio_list_add(struct bio_list *list,
					     struct bio *bio);
void rust_helper_block_throttle_blkg_get_tg(struct throtl_grp *tg);
void rust_helper_block_throttle_blkg_put_tg(struct throtl_grp *tg);

int rust_helper_block_throttle_bio_rw(const struct bio *bio);
unsigned int rust_helper_block_throttle_bio_data_size(const struct bio *bio);
struct request_queue *
rust_helper_block_throttle_bio_queue(const struct bio *bio);
bool rust_helper_block_throttle_bio_test_tg_bps_throttled(const struct bio *bio);
bool rust_helper_block_throttle_bio_test_bps_throttled(const struct bio *bio);
void rust_helper_block_throttle_bio_set_tg_bps_throttled(struct bio *bio);
void rust_helper_block_throttle_bio_set_bps_throttled(struct bio *bio);
void rust_helper_block_throttle_bio_clear_tg_bps_throttled(struct bio *bio);
bool rust_helper_block_throttle_bio_issue_as_root(struct bio *bio);
void rust_helper_block_throttle_bio_io_error(struct bio *bio);
void rust_helper_block_throttle_submit_bio(struct bio *bio);
void rust_helper_block_throttle_plug_start(struct blk_plug *plug);
void rust_helper_block_throttle_plug_finish(struct blk_plug *plug);

unsigned long rust_helper_block_throttle_jiffies_now(void);
bool rust_helper_block_throttle_time_after(unsigned long left,
					   unsigned long right);
bool rust_helper_block_throttle_time_before(unsigned long left,
					    unsigned long right);
bool rust_helper_block_throttle_time_in_range(unsigned long now,
					      unsigned long start,
					      unsigned long end);
unsigned long rust_helper_block_throttle_roundup(unsigned long value,
						 unsigned long slice);
unsigned long rust_helper_block_throttle_rounddown(unsigned long value,
						   unsigned long slice);
unsigned int rust_helper_block_throttle_ilog2_u64(u64 value);
u64 rust_helper_block_throttle_mul_div_u64(u64 left, u64 right, u64 divisor);
void rust_helper_block_throttle_warn_once(bool condition);
void rust_helper_block_throttle_bug_if(bool condition);

void rust_helper_block_throttle_log_schedule_timer(
	struct throtl_service_queue *sq, unsigned long expires);
void rust_helper_block_throttle_log_slice_new_credit(struct throtl_grp *tg,
						     bool rw,
						     unsigned long start);
void rust_helper_block_throttle_log_slice_new(struct throtl_grp *tg, bool rw);
void rust_helper_block_throttle_log_slice_extend(struct throtl_grp *tg,
						 bool rw);
void rust_helper_block_throttle_log_slice_trim(struct throtl_grp *tg, bool rw,
					       unsigned long time_elapsed,
					       long long bytes_trim,
					       int io_trim);
void rust_helper_block_throttle_log_carryover(struct throtl_grp *tg,
					      long long read_bytes,
					      long long write_bytes,
					      int read_ios, int write_ios);
void rust_helper_block_throttle_log_limit_change(struct throtl_grp *tg);
void rust_helper_block_throttle_log_bio_limited(struct throtl_service_queue *sq,
						struct throtl_grp *tg, bool rw,
						struct bio *bio);
void rust_helper_block_throttle_log_dispatch(struct throtl_service_queue *sq);
void rust_helper_block_throttle_log_dispatched(struct throtl_service_queue *sq,
					       int count);

#ifdef CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST

#define RUST_BLOCK_THROTTLE_TEST_PD_ALLOC 0
#define RUST_BLOCK_THROTTLE_TEST_PD_INIT 1
#define RUST_BLOCK_THROTTLE_TEST_PD_ONLINE 2
#define RUST_BLOCK_THROTTLE_TEST_PD_OFFLINE 3
#define RUST_BLOCK_THROTTLE_TEST_PD_FREE 4
#define RUST_BLOCK_THROTTLE_TEST_QUEUE_INIT 5
#define RUST_BLOCK_THROTTLE_TEST_QUEUE_EXIT 6
#define RUST_BLOCK_THROTTLE_TEST_CARRYOVER 7
#define RUST_BLOCK_THROTTLE_TEST_CONF_UPDATE 8
#define RUST_BLOCK_THROTTLE_TEST_BIO_ADMIT 9
#define RUST_BLOCK_THROTTLE_TEST_PENDING_TIMER 10
#define RUST_BLOCK_THROTTLE_TEST_DISPATCH_WORK 11
#define RUST_BLOCK_THROTTLE_TEST_CANCEL_BIOS 12

void rust_block_throttle_state_test_reset(void);
void rust_block_throttle_state_test_capture(bool enable);
unsigned int rust_block_throttle_state_test_count(unsigned int stage);
unsigned int rust_block_throttle_state_test_failure_count(void);
void rust_block_throttle_state_test_fail_next(unsigned int stage);
unsigned int rust_block_throttle_state_test_trace_count(void);
unsigned int rust_block_throttle_state_test_trace_at(unsigned int index);

#endif /* CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_BLOCK_THROTTLE_STATE */

#endif /* _LINUX_BLOCK_THROTTLE_STATE_RUST_H */
