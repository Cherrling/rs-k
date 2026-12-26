/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_BPF_PROG_REF_STATE_RUST_H
#define _LINUX_BPF_PROG_REF_STATE_RUST_H

#include <linux/bpf.h>
#include <linux/bpf-cgroup-defs.h>
#include <linux/filter.h>
#include <linux/fs.h>
#include <linux/rcupdate_trace.h>
#include <linux/workqueue.h>

#if defined(CONFIG_BPF_SYSCALL) && defined(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)

int bpf_prog_ref_state_test_publish_id(struct bpf_prog *prog);

static inline void bpf_prog_ref_state_test_drain_tasks_trace(void)
{
	rcu_barrier_tasks_trace();
}

#endif /* CONFIG_BPF_SYSCALL && CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST */

#ifdef CONFIG_RUST_BPF_PROG_REF_STATE

struct rust_bpf_prog_fd_handle {
	unsigned long word;
};

int rust_helper_bpf_prog_fd_get(u32 fd, struct rust_bpf_prog_fd_handle *handle);
void rust_helper_bpf_prog_fd_put(struct rust_bpf_prog_fd_handle *handle);
bool rust_helper_bpf_prog_fd_empty(const struct rust_bpf_prog_fd_handle *handle);
bool rust_helper_bpf_prog_file_is_prog(
	const struct rust_bpf_prog_fd_handle *handle);
struct bpf_prog *
rust_helper_bpf_prog_file_private(const struct rust_bpf_prog_fd_handle *handle);
struct bpf_prog *rust_helper_bpf_prog_from_error(long error);
bool rust_helper_bpf_prog_is_error(const struct bpf_prog *prog);

void rust_helper_bpf_prog_lock_idr(void);
void rust_helper_bpf_prog_unlock_idr(void);
struct bpf_prog *rust_helper_bpf_prog_idr_get_next(u32 *id);
struct bpf_prog *rust_helper_bpf_prog_idr_find(u32 id);

void rust_helper_bpf_prog_ref_add(struct bpf_prog *prog, s64 value);
s64 rust_helper_bpf_prog_ref_sub_return(struct bpf_prog *prog, s64 value);
void rust_helper_bpf_prog_ref_inc(struct bpf_prog *prog);
s64 rust_helper_bpf_prog_ref_fetch_add_unless(struct bpf_prog *prog, s64 value,
					      s64 unless);
bool rust_helper_bpf_prog_ref_dec_and_test(struct bpf_prog *prog);

struct bpf_prog_aux *rust_helper_bpf_prog_aux(const struct bpf_prog *prog);
struct bpf_prog *rust_helper_bpf_prog_aux_prog(const struct bpf_prog_aux *aux);
struct bpf_prog_aux *
rust_helper_bpf_prog_work_aux(const struct work_struct *work);
struct bpf_prog_aux *rust_helper_bpf_prog_rcu_aux(const struct rcu_head *rcu);
struct work_struct *rust_helper_bpf_prog_aux_work(struct bpf_prog_aux *aux);
enum bpf_prog_type rust_helper_bpf_prog_type(const struct bpf_prog *prog);
bool rust_helper_bpf_prog_is_offloaded(const struct bpf_prog_aux *aux);
bool rust_helper_bpf_prog_sleepable(const struct bpf_prog *prog);
bool rust_helper_bpf_prog_tramp_linked(const struct bpf_prog_aux *aux);
struct bpf_prog *rust_helper_bpf_prog_dst(const struct bpf_prog_aux *aux);
bool rust_helper_bpf_prog_in_hardirq(void);
void rust_helper_bpf_prog_warn(bool condition);

void rust_helper_bpf_prog_init_work(struct work_struct *work, work_func_t func);
bool rust_helper_bpf_prog_schedule_work(struct work_struct *work);
void rust_helper_bpf_prog_call_rcu(struct bpf_prog_aux *aux,
				   rcu_callback_t func);
void rust_helper_bpf_prog_call_rcu_tasks(struct bpf_prog_aux *aux,
					 rcu_callback_t func);
void rust_helper_bpf_prog_call_rcu_tasks_trace(struct bpf_prog_aux *aux,
					       rcu_callback_t func);

void rust_helper_bpf_prog_unload_perf(struct bpf_prog *prog);
void rust_helper_bpf_prog_audit_unload(struct bpf_prog *prog);
void rust_helper_bpf_prog_remove_id(struct bpf_prog *prog);
void rust_helper_bpf_prog_kallsyms_del_all(struct bpf_prog *prog);
void rust_helper_bpf_prog_btf_put(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_module_put(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_jited_linfo(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_linfo(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_kfunc_tab(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_ctx_arg(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_attach_btf_put(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_func_info(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_func_info_aux(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_user(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_security_free(struct bpf_prog *prog);

void rust_helper_bpf_prog_token_put(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_kfunc_btf_tab(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_stream_free(struct bpf_prog *prog);
int rust_helper_bpf_prog_cgroup_atype(const struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_cgroup_atype_put(int type);
void rust_helper_bpf_prog_free_used_maps(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_used_btfs(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_disassoc_struct_ops(struct bpf_prog *prog);
bool rust_helper_bpf_prog_is_dev_bound(const struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_dev_bound_destroy(struct bpf_prog *prog);
bool rust_helper_bpf_prog_has_callchain(const struct bpf_prog *prog);
void rust_helper_bpf_prog_put_callchain(void);
struct bpf_trampoline *
rust_helper_bpf_prog_dst_trampoline(const struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_trampoline_put(struct bpf_trampoline *tramp);
u32 rust_helper_bpf_prog_real_func_cnt(const struct bpf_prog_aux *aux);
struct bpf_prog *rust_helper_bpf_prog_func_at(const struct bpf_prog_aux *aux,
					      u32 index);
void rust_helper_bpf_prog_clear_poke_tab(struct bpf_prog *prog);
void rust_helper_bpf_prog_jit_free(struct bpf_prog *prog);
void rust_helper_bpf_prog_free_func_array(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_unlock_free(struct bpf_prog *prog);

bool rust_helper_bpf_prog_has_aux(const struct bpf_prog *prog);
void rust_helper_bpf_prog_destroy_aux_mutexes(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_poke_tab(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_aux(struct bpf_prog_aux *aux);
void rust_helper_bpf_prog_free_stats(struct bpf_prog *prog);
void rust_helper_bpf_prog_free_active(struct bpf_prog *prog);
void rust_helper_bpf_prog_vfree(struct bpf_prog *prog);

void bpf_prog_put_deferred(struct work_struct *work);
void __bpf_prog_put(struct bpf_prog *prog);
void __bpf_prog_put_noref(struct bpf_prog *prog, bool deferred);
void __bpf_prog_put_rcu(struct rcu_head *rcu);
void __bpf_prog_put_rcu_tasks(struct rcu_head *rcu);
void bpf_prog_free_deferred(struct work_struct *work);
void __bpf_prog_free(struct bpf_prog *prog);
int bpf_prog_release(struct inode *inode, struct file *file);

#ifdef CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST

enum bpf_prog_ref_state_test_stage {
	BPF_PROG_REF_STATE_TEST_ADD_ENTRY,
	BPF_PROG_REF_STATE_TEST_SUB_ENTRY,
	BPF_PROG_REF_STATE_TEST_INC_ENTRY,
	BPF_PROG_REF_STATE_TEST_INC_NOT_ZERO_ENTRY,
	BPF_PROG_REF_STATE_TEST_GET_TYPE_DEV_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_ENTRY,
	BPF_PROG_REF_STATE_TEST_FREE_ENTRY,
	BPF_PROG_REF_STATE_TEST_GET_ENTRY,
	BPF_PROG_REF_STATE_TEST_GET_OK_ENTRY,
	BPF_PROG_REF_STATE_TEST_GET_CURR_OR_NEXT_ENTRY,
	BPF_PROG_REF_STATE_TEST_BY_ID_ENTRY,
	BPF_PROG_REF_STATE_TEST_RELEASE_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_INNER_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_NOREF_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_RCU_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_RCU_TASKS_ENTRY,
	BPF_PROG_REF_STATE_TEST_PUT_DEFERRED_ENTRY,
	BPF_PROG_REF_STATE_TEST_FREE_DEFERRED_ENTRY,
	BPF_PROG_REF_STATE_TEST_CORE_FREE_ENTRY,
	BPF_PROG_REF_STATE_TEST_GET_FD_ROLLBACK,
	BPF_PROG_REF_STATE_TEST_GET_INC_ROLLBACK,
	BPF_PROG_REF_STATE_TEST_CURR_LOCK_ROLLBACK,
	BPF_PROG_REF_STATE_TEST_BY_ID_LOCK_ROLLBACK,
	BPF_PROG_REF_STATE_TEST_STAGE_COUNT,
};

void rust_bpf_prog_ref_state_test_reset(void);
u32 rust_bpf_prog_ref_state_test_count(u32 stage);
u32 rust_bpf_prog_ref_state_test_failure_count(void);
void rust_bpf_prog_ref_state_test_fail_next(u32 stage);
int rust_bpf_prog_ref_state_test_simulate_failure(u32 stage);

#endif /* CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_BPF_PROG_REF_STATE */

#endif /* _LINUX_BPF_PROG_REF_STATE_RUST_H */
