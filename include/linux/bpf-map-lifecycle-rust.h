/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_BPF_MAP_LIFECYCLE_RUST_H
#define _LINUX_BPF_MAP_LIFECYCLE_RUST_H

#include <linux/bpf.h>
#include <linux/fs.h>
#include <linux/rcupdate_trace.h>
#include <linux/workqueue.h>

#if defined(CONFIG_BPF_SYSCALL) && \
	defined(CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST)

int bpf_map_lifecycle_state_test_publish_id(struct bpf_map *map);

static inline void bpf_map_lifecycle_state_test_drain_tasks_trace(void)
{
	rcu_barrier_tasks_trace();
}

#endif /* CONFIG_BPF_SYSCALL && CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST */

#ifdef CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE

struct rust_bpf_map_fd_handle {
	unsigned long word;
};

int rust_helper_bpf_map_lifecycle_fd_get(u32 fd,
					 struct rust_bpf_map_fd_handle *handle);
void rust_helper_bpf_map_lifecycle_fd_put(struct rust_bpf_map_fd_handle *handle);
bool rust_helper_bpf_map_lifecycle_fd_empty(
	const struct rust_bpf_map_fd_handle *handle);
bool rust_helper_bpf_map_lifecycle_file_is_map(
	const struct rust_bpf_map_fd_handle *handle);
struct bpf_map *rust_helper_bpf_map_lifecycle_file_private(
	const struct rust_bpf_map_fd_handle *handle);
struct bpf_map *rust_helper_bpf_map_lifecycle_from_error(long error);
bool rust_helper_bpf_map_lifecycle_is_error(const struct bpf_map *map);

void rust_helper_bpf_map_lifecycle_lock_idr(void);
void rust_helper_bpf_map_lifecycle_unlock_idr(void);
struct bpf_map *rust_helper_bpf_map_lifecycle_idr_get_next(u32 *id);
void rust_helper_bpf_map_lifecycle_remove_id(struct bpf_map *map);

void rust_helper_bpf_map_lifecycle_ref_inc(struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_user_inc(struct bpf_map *map);
s64 rust_helper_bpf_map_lifecycle_ref_fetch_add_unless(struct bpf_map *map,
						       s64 value, s64 unless);
bool rust_helper_bpf_map_lifecycle_ref_dec_and_test(struct bpf_map *map);
bool rust_helper_bpf_map_lifecycle_user_dec_and_test(struct bpf_map *map);
s64 rust_helper_bpf_map_lifecycle_sleepable_refcount(const struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_warn_once(bool condition);

struct bpf_map *
rust_helper_bpf_map_lifecycle_work_map(const struct work_struct *work);
struct bpf_map *
rust_helper_bpf_map_lifecycle_rcu_map(const struct rcu_head *rcu);
struct work_struct *rust_helper_bpf_map_lifecycle_map_work(struct bpf_map *map);
bool rust_helper_bpf_map_lifecycle_free_after_mult_rcu_gp(
	const struct bpf_map *map);
bool rust_helper_bpf_map_lifecycle_free_after_rcu_gp(const struct bpf_map *map);

bool rust_helper_bpf_map_lifecycle_has_release(const struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_release(struct bpf_map *map,
					   struct file *file);
bool rust_helper_bpf_map_lifecycle_has_release_uref(const struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_release_uref(struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_assert_rcu_read_lock_held(void);

void rust_helper_bpf_map_lifecycle_init_work(struct work_struct *work,
					     work_func_t func);
bool rust_helper_bpf_map_lifecycle_queue_work_system_dfl(
	struct work_struct *work);
void rust_helper_bpf_map_lifecycle_call_rcu(struct bpf_map *map,
					    rcu_callback_t func);
void rust_helper_bpf_map_lifecycle_call_rcu_tasks_trace(struct bpf_map *map,
							rcu_callback_t func);

void rust_helper_bpf_map_lifecycle_security_free(struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_memcg_release(struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_owner_free(struct bpf_map *map);
struct btf_record *
rust_helper_bpf_map_lifecycle_record(const struct bpf_map *map);
struct btf *rust_helper_bpf_map_lifecycle_btf(const struct bpf_map *map);
char *rust_helper_bpf_map_lifecycle_excl_prog_sha(const struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_free_excl_prog_sha(char *ptr);
void rust_helper_bpf_map_lifecycle_migrate_disable(void);
void rust_helper_bpf_map_lifecycle_migrate_enable(void);
void rust_helper_bpf_map_lifecycle_map_free_ops(struct bpf_map *map);
void rust_helper_bpf_map_lifecycle_free_record(struct btf_record *record);
void rust_helper_bpf_map_lifecycle_put_btf(struct btf *btf);

int bpf_map_release(struct inode *inode, struct file *file);
void bpf_map_free_deferred(struct work_struct *work);
void bpf_map_free_rcu_gp(struct rcu_head *rcu);
void bpf_map_free(struct bpf_map *map);

#ifdef CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST

enum bpf_map_lifecycle_state_test_stage {
	BPF_MAP_LIFECYCLE_STATE_TEST_PUT_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_PUT_WITH_UREF_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_RELEASE_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_FREE_DEFERRED_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_FREE_RCU_GP_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_FREE_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_INC_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_INC_WITH_UREF_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_WITH_UREF_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_INC_NOT_ZERO_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_INC_NOT_ZERO_INNER_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_CURR_OR_NEXT_ENTRY,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_FD_ROLLBACK,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_INC_ROLLBACK,
	BPF_MAP_LIFECYCLE_STATE_TEST_GET_UREF_ROLLBACK,
	BPF_MAP_LIFECYCLE_STATE_TEST_CURR_LOCK_ROLLBACK,
	BPF_MAP_LIFECYCLE_STATE_TEST_STAGE_COUNT,
};

void rust_bpf_map_lifecycle_test_reset(void);
u32 rust_bpf_map_lifecycle_test_count(u32 stage);
u32 rust_bpf_map_lifecycle_test_failure_count(void);
void rust_bpf_map_lifecycle_test_fail_next(u32 stage);
int rust_bpf_map_lifecycle_test_simulate_failure(u32 stage);

#endif /* CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE */

#endif /* _LINUX_BPF_MAP_LIFECYCLE_RUST_H */
